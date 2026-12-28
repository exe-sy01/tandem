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

/// Carries a mouse wheel's notches as one continuous movement: it gathers speed, coasts and
/// settles. Touchpads already do this themselves, so their events pass straight through.
#[derive(Default)]
pub struct Momentum {
    left: Vec2,
    speed: Vec2,
    at: f64,
    active: bool,
    modifiers: Modifiers,
}

impl Momentum {
    pub fn apply(&mut self, input: &mut RawInput, now: f64) -> bool {
        let mut last = None;
        input.events.retain(|e| {
            let Event::MouseWheel { unit, delta, modifiers, phase: TouchPhase::Move, .. } = e else { return true };
            let scale = match unit {
                MouseWheelUnit::Line => 48.,
                // Slow touchpad movement arrives in small steps.
                MouseWheelUnit::Point if delta.length() >= 24. => 1.,
                _ => return true,
            };
            if modifiers.command || modifiers.ctrl { return true; }
            let delta = *delta * scale;
            // Turning the wheel back takes effect at once.
            if delta.dot(self.left) < 0. { (self.left, self.speed) = (Vec2::ZERO, Vec2::ZERO); }
            self.left += delta;
            last = Some(*modifiers);
            false
        });
        let wheel = |delta, phase, modifiers| Event::MouseWheel {
            unit: MouseWheelUnit::Point, delta, phase, modifiers, source: MouseWheelSource::Unknown,
        };
        if let Some(m) = last { self.modifiers = m; }
        let modifiers = self.modifiers;
        let gap = (now - self.at) as f32;
        self.at = now;
        if self.left == Vec2::ZERO {
            if std::mem::take(&mut self.active) { input.events.push(wheel(Vec2::ZERO, TouchPhase::End, modifiers)); }
            return false;
        }
        let dt = if gap > 0.1 { 1. / 60. } else { gap.max(0.) };
        const RATE: f32 = 17.;
        // The same critically damped step as the interface springs, with rest at zero.
        let decay = (-RATE * dt).exp();
        let pull = self.speed + RATE * self.left;
        let mut next = (self.left + pull * dt) * decay;
        self.speed = (self.speed - RATE * pull * dt) * decay;
        if next.length() < 0.4 { next = Vec2::ZERO; self.speed = Vec2::ZERO; }
        if !std::mem::replace(&mut self.active, true) { input.events.push(wheel(Vec2::ZERO, TouchPhase::Start, modifiers)); }
        input.events.push(wheel(self.left - next, TouchPhase::Move, modifiers));
        self.left = next;
        true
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
    fn momentum_covers_the_whole_distance_smoothly_and_reverses_at_once() {
        let notch = |y| Event::MouseWheel {
            unit: MouseWheelUnit::Line, delta: vec2(0., y), modifiers: Modifiers::NONE,
            phase: TouchPhase::Move, source: MouseWheelSource::Unknown,
        };
        let ctx = Context::default();
        let mut m = Momentum::default();
        let mut time = 0.;
        let mut frame = |events: Vec<Event>| {
            time += 1. / 60.;
            let mut input = RawInput { time: Some(time), events, ..Default::default() };
            m.apply(&mut input, time);
            let mut moved = 0.;
            let mut o = ctx.run_ui(input, |ui| moved = ui.input(|i| i.smooth_scroll_delta().y));
            o.textures_delta.clear();
            moved
        };
        let steps: Vec<f32> = std::iter::once(frame(vec![notch(2.)])).chain((0..60).map(|_| frame(vec![]))).collect();
        assert!((steps.iter().sum::<f32>() - 96.).abs() < 0.5, "{steps:?}");
        let peak = steps.iter().copied().fold(0., f32::max);
        assert!(steps[0] < peak && peak < 24., "speeds up, then coasts: {steps:?}");
        assert_eq!(steps[60], 0.);
        frame(vec![notch(3.)]);
        assert!(frame(vec![notch(-1.)]) < 0.);
    }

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
