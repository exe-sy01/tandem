use super::theme::{Theme, mix};
use egui::*;
pub use egui_phosphor::regular as ic;

pub fn txt(s: impl Into<String>, t: &Theme, d: f32, c: Color32) -> RichText {
    RichText::new(s).font(t.f(d)).color(c)
}
pub fn strong(s: impl Into<String>, t: &Theme, d: f32) -> RichText {
    RichText::new(s).font(t.b(d)).color(t.text)
}

/// Square icon button with a tooltip that doubles as its accessible name.
pub fn icon(ui: &mut Ui, t: &Theme, glyph: &str, tip: &str) -> Response {
    icon_on(ui, t, glyph, tip, false)
}
pub fn icon_on(ui: &mut Ui, t: &Theme, glyph: &str, tip: &str, on: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let h = anim(ui, t, resp.id, resp.hovered() || resp.has_focus());
        let fill = if on { t.hover() } else { t.hover().gamma_multiply(h) };
        ui.painter().rect_filled(rect, t.r_small(), fill);
        if resp.has_focus() {
            ui.painter().rect_stroke(rect, t.r_small(), Stroke::new(1.0, t.accent), StrokeKind::Inside);
        }
        let col = if !ui.is_enabled() { t.muted.gamma_multiply(0.5) } else if on { t.accent } else { mix(t.muted, t.text, h) };
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, FontId::proportional(17.0), col);
    }
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, tip));
    resp.on_hover_text(tip)
}

/// Lay out a panel's contents without letting them affect the panel's size. A row even a pixel
/// too wide would otherwise widen a resizable panel on every frame.
pub fn contain<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let rect = ui.available_rect_before_wrap();
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect).layout(Layout::top_down(Align::Min)));
    child.set_clip_rect(rect.expand(4.0).intersect(ui.clip_rect()));
    let r = add(&mut child);
    ui.allocate_rect(rect, Sense::hover());
    r
}

pub fn anim(ui: &Ui, t: &Theme, id: Id, on: bool) -> f32 {
    if t.anim { ui.ctx().animate_bool_responsive(id.with("a"), on) } else { on as u8 as f32 }
}

pub fn primary(ui: &mut Ui, t: &Theme, label: &str) -> Response {
    ui.add(Button::new(RichText::new(label).font(t.b(-0.5)).color(t.on(t.accent))).fill(t.accent).corner_radius(t.r_small()))
}
pub fn danger(ui: &mut Ui, t: &Theme, label: &str) -> Response {
    ui.add(Button::new(RichText::new(label).font(t.b(-0.5)).color(t.on(t.bad))).fill(t.bad).corner_radius(t.r_small()))
}
pub fn plain(ui: &mut Ui, t: &Theme, label: &str) -> Response {
    ui.add(Button::new(txt(label, t, -0.5, t.text)).fill(t.raised).stroke(Stroke::new(1.0, t.line)).corner_radius(t.r_small()))
}

/// A row of exclusive choices sharing one track.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, t: &Theme, id: &str, cur: &mut T, opts: &[(T, &str, Color32)]) -> bool {
    let mut changed = false;
    let font = t.f(-1.0);
    let widths: Vec<f32> = opts.iter().map(|o| ui.painter().layout_no_wrap(o.1.into(), font.clone(), t.text).size().x + 22.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 6.0;
    let (rect, _) = ui.allocate_exact_size(vec2(total, 28.0), Sense::hover());
    ui.painter().rect_filled(rect, t.r_small(), t.panel);
    let mut x = rect.left() + 3.0;
    let sel = opts.iter().position(|o| o.0 == *cur).unwrap_or(0);
    let sx = x + widths[..sel].iter().sum::<f32>();
    let base = ui.scope_id().with(id);
    let time = if t.anim { 0.16 } else { 0.0 };
    // Animated relative to the track, so moving the whole control does not drag the pill behind.
    let ax = rect.left() + ui.ctx().animate_value_with_time(base.with("x"), sx - rect.left(), time);
    let aw = ui.ctx().animate_value_with_time(base.with("w"), widths[sel], time);
    let pill = Rect::from_min_size(pos2(ax, rect.top() + 3.0), vec2(aw, 22.0));
    ui.painter().rect_filled(pill.intersect(rect), CornerRadius::same((t.radius * 0.55) as u8), t.hover());
    for (i, o) in opts.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(widths[i], 28.0));
        let resp = ui.interact(r, base.with(i), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, i == sel, o.1));
        let col = if i == sel { o.2 } else if resp.hovered() { t.text } else { t.muted };
        ui.painter().text(r.center(), Align2::CENTER_CENTER, o.1, font.clone(), col);
        if resp.clicked() && i != sel {
            *cur = o.0;
            changed = true;
        }
        x += widths[i];
    }
    changed
}

pub fn toggle(ui: &mut Ui, t: &Theme, on: &mut bool, name: &str) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(vec2(36.0, 20.0), Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, true, *on, name));
    let k = anim(ui, t, resp.id, *on);
    ui.painter().rect_filled(rect, CornerRadius::same(10), mix(t.line, t.accent, k));
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, k);
    ui.painter().circle_filled(pos2(x, rect.center().y), 7.0, if k > 0.5 { t.on(t.accent) } else { t.text });
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::same(12), Stroke::new(1.0, t.accent), StrokeKind::Outside);
    }
    resp
}

pub fn bar(ui: &mut Ui, t: &Theme, frac: f32, col: Color32, w: f32, h: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let r = CornerRadius::same((h / 2.0) as u8);
    ui.painter().rect_filled(rect, r, t.line);
    let col = if frac >= 0.9 { t.bad } else if frac >= 0.75 { t.warn } else { col };
    let mut f = rect;
    f.set_width((rect.width() * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { h } else { 0.0 }));
    ui.painter().rect_filled(f, r, col);
}

pub fn card<R>(ui: &mut Ui, t: &Theme, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new().fill(t.raised).stroke(Stroke::new(1.,t.line)).corner_radius(t.r()).inner_margin(Margin::symmetric(16, 13)).show(ui, add).inner
}

/// Two-part settings row: what it is on the left, its control on the right.
pub fn row<R>(ui: &mut Ui, t: &Theme, title: &str, hint: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let r = ui
        .horizontal(|ui| {
            let w = ui.available_width();
            ui.vertical(|ui| {
                ui.set_width((w * 0.5).min(w - 120.0).max(80.0));
                ui.label(txt(title, t, 0.0, t.text));
                if !hint.is_empty() {
                    ui.label(txt(hint, t, -1.5, t.muted));
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), add).inner
        })
        .inner;
    ui.add_space(6.0);
    r
}

pub fn menu_item(ui: &mut Ui, t: &Theme, glyph: &str, label: &str) -> bool {
    menu_item_c(ui, t, glyph, label, t.text)
}
pub fn menu_item_c(ui: &mut Ui, t: &Theme, glyph: &str, label: &str, col: Color32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width().max(150.0), 28.0), Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, t.r_small(), t.hover());
    }
    ui.painter().text(rect.left_center() + vec2(16.0, 0.0), Align2::CENTER_CENTER, glyph, FontId::proportional(15.0), if col == t.text { t.muted } else { col });
    ui.painter().text(rect.left_center() + vec2(32.0, 0.0), Align2::LEFT_CENTER, label, t.f(-0.5), col);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
    if resp.clicked() {
        ui.close();
        return true;
    }
    false
}

/// Selectable choice with a description, for popups.
pub fn choice(ui: &mut Ui, t: &Theme, on: bool, title: &str, hint: &str, col: Color32) -> bool {
    let w = ui.available_width();
    let tg = ui.painter().layout_no_wrap(title.into(), t.f(-0.5), t.text);
    let hg = ui.painter().layout(hint.into(), t.f(-2.5), t.muted, w - 40.0);
    let h = 12.0 + tg.size().y + if hint.is_empty() { 0.0 } else { hg.size().y + 1.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if resp.hovered() || resp.has_focus() {
        ui.painter().rect_filled(rect, t.r_small(), t.hover());
    }
    if on {
        ui.painter().text(rect.left_center() + vec2(14.0, 0.0), Align2::CENTER_CENTER, ic::CHECK, FontId::proportional(14.0), col);
    }
    ui.painter().galley(rect.min + vec2(30.0, 6.0), tg.clone(), t.text);
    if !hint.is_empty() {
        ui.painter().galley(rect.min + vec2(30.0, 7.0 + tg.size().y), hg, t.muted);
    }
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, title));
    resp.clicked()
}

pub fn section(ui: &mut Ui, t: &Theme, title: &str) {
    ui.add_space(10.0);
    ui.label(RichText::new(title).font(t.b(1.0)).color(t.text));
    ui.add_space(4.0);
}

/// Pulsing dot for work in progress; still when animations are off.
pub fn dot(ui: &Ui, t: &Theme, p: Pos2, col: Color32, live: bool) {
    let mut r = 3.5;
    if live && t.anim {
        let k = (ui.input(|i| i.time) * 4.0).sin() as f32 * 0.5 + 0.5;
        r = 2.8 + k * 1.4;
        ui.painter().circle_filled(p, r + 2.5, col.gamma_multiply(0.18 * k));
        ui.ctx().request_repaint_after_secs(1.0 / 30.0);
    }
    ui.painter().circle_filled(p, r, col);
}

pub fn empty(ui: &mut Ui, t: &Theme, glyph: &str, title: &str, hint: &str) {
    ui.vertical_centered(|ui| {
        ui.add_space(36.0);
        ui.label(RichText::new(glyph).size(28.0).color(t.muted));
        ui.add_space(4.0);
        ui.label(strong(title, t, 0.0));
        ui.label(txt(hint, t, -1.0, t.muted));
    });
}
