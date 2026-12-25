use super::*;
use egui::{PointerButton::Middle, TouchPhase};

// Wheel deltas in an explicit gesture bypass egui's exponential wheel filter.
// Keep device scaling, horizontal scrolling and pinch zoom in egui.
pub fn direct(input: &mut RawInput) {
    if let Some(at) = input.events.iter().position(|e| matches!(e,
        Event::MouseWheel { phase: TouchPhase::Move, modifiers, .. } if !modifiers.command && !modifiers.ctrl
    )) {
        let mut start = input.events[at].clone();
        if let Event::MouseWheel { phase, delta, .. } = &mut start {
            *phase = TouchPhase::Start;
            *delta = Vec2::ZERO;
        }
        input.events.insert(at, start);
    }
}

#[derive(Clone, Copy)]
struct Anchor {
    origin: Pos2,
    dragged: bool,
}

fn anchor_id() -> Id {
    Id::unique("auto-scroll-origin")
}

pub fn cancel(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<Anchor>(anchor_id()));
}

pub fn update(ctx: &Context, enabled: bool) {
    let mut anchor = ctx.data(|d| d.get_temp::<Anchor>(anchor_id()));
    let Some(p) = ctx.input(|i| i.pointer.hover_pos().filter(|_| i.focused)) else {
        cancel(ctx);
        return;
    };
    if !enabled
        || (anchor.is_some()
            && ctx.input(|i| {
                i.pointer.any_pressed()
                    || i.key_pressed(Key::Escape)
                    || i.events
                        .iter()
                        .any(|e| matches!(e, Event::MouseWheel { .. }))
            }))
    {
        cancel(ctx);
        return;
    }
    if ctx.input(|i| i.pointer.button_pressed(Middle)) {
        anchor = Some(Anchor {
            origin: p,
            dragged: false,
        });
    }
    let Some(mut a) = anchor else {
        return;
    };
    let dy = p.y - a.origin.y;
    if ctx.input(|i| i.pointer.button_down(Middle)) && dy.abs() > 9. {
        a.dragged = true;
    }
    if a.dragged && ctx.input(|i| i.pointer.button_released(Middle)) {
        cancel(ctx);
        return;
    }
    ctx.data_mut(|d| d.insert_temp(anchor_id(), a));
    let speed = ((dy.abs() - 8.).max(0.) * 9.).min(2400.);
    if speed > 0. {
        ctx.input_mut(|i| i.smooth_scroll_delta.y = -dy.signum() * speed * i.stable_dt.min(0.04));
        ctx.request_repaint();
    }
}

pub fn paint(ctx: &Context, t: &Theme) {
    if let Some(a) = ctx.data(|d| d.get_temp::<Anchor>(anchor_id())) {
        let p = ctx.layer_painter(LayerId::new(Order::Tooltip, anchor_id()));
        p.circle(a.origin, 14., t.panel, Stroke::new(1., t.accent));
        p.text(
            a.origin,
            Align2::CENTER_CENTER,
            ic::ARROWS_VERTICAL,
            t.f(2.),
            t.text,
        );
        ctx.set_cursor_icon(CursorIcon::ResizeVertical);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direct_wheel_delivers_full_delta_in_one_pass() {
        let ctx = Context::default();
        let mut input = RawInput::default();
        input.events.push(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0., 75.),
            modifiers: Modifiers::NONE,
            phase: TouchPhase::Move,
            source: MouseWheelSource::Unknown,
        });
        direct(&mut input);
        for (input, expected) in [(input, 75.), (RawInput::default(), 0.)] {
            let mut output = ctx.run_ui(input, |ui| {
                assert_eq!(ui.input(|i| i.smooth_scroll_delta().y), expected)
            });
            output.textures_delta.clear();
        }
    }
}
