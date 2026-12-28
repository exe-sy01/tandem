use super::theme::{Theme, mix};
use egui::*;
pub use egui_phosphor::regular as ic;

/// Two interlocking links. The window, phone icon and UI use the same artwork.
pub fn brand_pixels(n: u32) -> image::RgbaImage {
    use resvg::{tiny_skia, usvg};
    const MARK: &[u8] = br##"<svg xmlns="http://www.w3.org/2000/svg" width="80" height="80" viewBox="0 0 80 80">
        <g fill="none" stroke-width="10" stroke-linecap="round" transform="rotate(-32 40 40)">
            <path stroke="#929292" d="M46 56 H61 A16 16 0 0 0 61 24 H43 A16 16 0 0 0 27 40"/>
            <path stroke="#f5f5f5" d="M34 24 H19 A16 16 0 0 0 19 56 H37 A16 16 0 0 0 53 40"/>
        </g>
    </svg>"##;
    let tree = usvg::Tree::from_data(MARK, &usvg::Options::default()).expect("built-in mark");
    let mut pix = tiny_skia::Pixmap::new(n, n).unwrap();
    let scale = n as f32 / 80.;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pix.as_mut());
    let mut rgba = image::RgbaImage::new(n, n);
    for (pixel, src) in rgba.pixels_mut().zip(pix.pixels()) {
        let c = src.demultiply();
        *pixel = image::Rgba([c.red(), c.green(), c.blue(), c.alpha()]);
    }
    rgba
}

pub fn brand(ui: &Ui, rect: Rect, accent: Color32) {
    // Rasterize once per physical size. Sampling the large icon at 29 pt
    // skips antialiasing on the thin diagonal links.
    let ppp = ui.ctx().pixels_per_point();
    let n = (rect.width() * ppp).round().max(1.) as u32;
    let key = Id::unique(("tandem-mark", n));
    let mark = ui.data(|d| d.get_temp::<TextureHandle>(key)).unwrap_or_else(|| {
        let pixels = brand_pixels(n);
        let image = ColorImage::from_rgba_unmultiplied([n as usize; 2], &pixels);
        let mark = ui.ctx().load_texture("tandem", image, TextureOptions::LINEAR);
        ui.data_mut(|d| d.insert_temp(key, mark.clone()));
        mark
    });
    let origin = pos2((rect.min.x*ppp).round()/ppp, (rect.min.y*ppp).round()/ppp);
    let rect = Rect::from_min_size(origin, Vec2::splat(n as f32/ppp));
    let tint = if ui.visuals().dark_mode { Color32::WHITE } else { accent };
    ui.painter().image(mark.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), tint);
}

pub fn txt(s: impl Into<String>, t: &Theme, d: f32, c: Color32) -> RichText {
    RichText::new(s).font(t.f(d)).color(c)
}
pub fn strong(s: impl Into<String>, t: &Theme, d: f32) -> RichText {
    RichText::new(s).font(t.b(d)).color(if t.outlined && d >= 1. { t.accent } else { t.text })
}

/// Square icon button with a tooltip that doubles as its accessible name.
pub fn icon(ui: &mut Ui, t: &Theme, glyph: &str, tip: &str) -> Response {
    icon_on(ui, t, glyph, tip, false)
}
pub fn icon_on(ui: &mut Ui, t: &Theme, glyph: &str, tip: &str, on: bool) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let h = anim(ui, t, resp.id, resp.hovered() || resp.has_focus());
        let down = anim(ui, t, resp.id.with("pressed"), resp.is_pointer_button_down_on());
        let active = anim(ui, t, resp.id.with("active"), on);
        let fill = mix(t.hover(), t.accent, active).gamma_multiply(h.max(active));
        let face = rect.shrink(if t.anim { 1.4 * down } else { 0. });
        ui.painter().rect_filled(face, t.r_small(), fill);
        if h > 0. && !resp.has_focus() {
            ui.painter().rect_stroke(face, t.r_small(), Stroke::new(1., t.line.gamma_multiply(h)), StrokeKind::Inside);
        }
        if resp.has_focus() {
            ui.painter().rect_stroke(rect, t.r_small(), Stroke::new(2.0, t.focus), StrokeKind::Inside);
        }
        let col = if !ui.is_enabled() { t.muted.gamma_multiply(0.5) } else { mix(mix(t.muted, t.text, h), t.on(t.accent), active) };
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, glyph, FontId::proportional(if t.anim { 17.0 + h - 2. * down } else { 17.0 }), col);
    }
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), tip));
    #[cfg(all(test, feature = "harness"))]
    record_target(&resp, tip);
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

fn action(ui: &mut Ui, t: &Theme, label: &str, fill: Option<Color32>) -> Response {
    // Use the native button for focus, wrapping, accessibility and disabled state.
    let id = ui.next_auto_id();
    let previous = ui.read_response(id);
    let hot = previous.as_ref().is_some_and(|r| r.hovered() || r.has_focus());
    let down = previous.as_ref().is_some_and(|r| r.is_pointer_button_down_on());
    let h = anim(ui, t, id, hot);
    let k = anim(ui, t, id.with("down"), down);
    let (font, ink, face, line) = if let Some(color) = fill.filter(|_| t.outlined) {
        (t.b(0.), color, mix(mix(t.button, t.hover(), h), t.text, 0.12 * k), Stroke::new(1., mix(t.line, t.muted, h)))
    } else if let Some(color) = fill {
        let face = mix(mix(color, Color32::WHITE, 0.13*h), t.bg, 0.14*k);
        (t.b(-0.5), t.on(face), face, Stroke::NONE)
    } else {
        let face = mix(t.button, t.hover(), h);
        (t.f(-0.5), t.text, mix(face,t.panel,k*0.32), Stroke::new(1., mix(t.line,t.muted,0.44*h)))
    };
    let line = if previous.as_ref().is_some_and(|r| r.has_focus()) {Stroke::new(2., if fill.is_some() { ink } else { t.focus })} else {line};
    let response = ui.add(Button::new(RichText::new(label).font(font).color(ink)).fill(face).stroke(line).corner_radius(t.r_small()));
    #[cfg(all(test, feature = "harness"))]
    record_target(&response, label);
    response
}

// Exercise the actual pointer targets even when font metrics or density move a control.
#[cfg(all(test, feature = "harness"))]
pub(crate) fn record_target(response: &Response, label: &str) {
    let rect = response.interact_rect;
    if rect.is_positive() && response.enabled() {
        response.ctx.data_mut(|data| data.insert_temp(Id::unique(("test-target", label)), rect.center()));
    }
}

pub fn primary(ui: &mut Ui, t: &Theme, label: &str) -> Response {
    action(ui, t, label, Some(t.actions))
}
pub fn danger(ui: &mut Ui, t: &Theme, label: &str) -> Response {
    action(ui, t, label, Some(t.bad))
}
pub fn plain(ui: &mut Ui, t: &Theme, label: &str) -> Response {
    action(ui, t, label, None)
}

/// A row of exclusive choices sharing one track.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, t: &Theme, id: &str, cur: &mut T, opts: &[(T, &str, Color32)]) -> bool {
    if opts.is_empty() { return false; }
    let mut changed = false;
    let font = t.f(-1.0);
    let widths: Vec<f32> = opts.iter().map(|o| ui.painter().layout_no_wrap(o.1.into(), font.clone(), t.text).size().x + 24.0).collect();
    let total: f32 = widths.iter().sum::<f32>() + 8.0;
    if total > ui.available_width() || t.size > 17. {
        return ui.push_id(id, |ui| ui.horizontal_wrapped(|ui| {
            for (value, name, _) in opts {
                changed |= ui.selectable_value(cur, *value, *name).changed();
            }
            changed
        }).inner).inner;
    }
    let (rect, _) = ui.allocate_exact_size(vec2(total, 28.0), Sense::hover());
    ui.painter().rect_filled(rect, t.r_small(), t.panel);
    let mut x = rect.left() + 4.0;
    let sel = opts.iter().position(|o| o.0 == *cur).unwrap_or(0);
    let sx = x + widths[..sel].iter().sum::<f32>();
    let base = ui.scope_id().with(id);
    // Animated relative to the track, so moving the whole control does not drag the pill behind.
    let ax = rect.left() + super::motion::spring(ui, t, base.with("x"), sx - rect.left());
    let aw = super::motion::spring(ui, t, base.with("w"), widths[sel]);
    let pill = Rect::from_min_size(pos2(ax, rect.top() + 4.0), vec2(aw, 20.0));
    ui.painter().rect_filled(pill.intersect(rect), CornerRadius::same((t.radius * 0.55) as u8), t.hover());
    for (i, o) in opts.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(widths[i], 28.0));
        let resp = ui.interact(r, base.with(i), Sense::click());
        resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), i == sel, o.1));
        let k = anim(ui,t,resp.id,resp.hovered() || resp.has_focus());
        let col = if i == sel { super::theme::readable(o.2, t.hover()) } else { mix(t.muted, t.text, k) };
        if resp.has_focus() {
            ui.painter().rect_stroke(r, t.r_small(), Stroke::new(2., t.focus), StrokeKind::Inside);
        }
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
    let (hit, mut resp) = ui.allocate_exact_size(vec2(40., 28.), Sense::click());
    let rect = hit.shrink2(vec2(0., 4.));
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    resp.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *on, name));
    let k = anim(ui, t, resp.id, *on);
    ui.painter().rect_filled(rect, CornerRadius::same(10), mix(t.line, t.accent, k));
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, k);
    ui.painter().circle_filled(pos2(x, rect.center().y), 7.0, if k > 0.5 { t.on(t.accent) } else { t.text });
    if resp.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), CornerRadius::same(12), Stroke::new(2.0, t.focus), StrokeKind::Outside);
    }
    resp
}

pub fn bar(ui: &mut Ui, t: &Theme, frac: f32, col: Color32, w: f32, h: f32) {
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
    let r = CornerRadius::same((h / 2.0) as u8);
    ui.painter().rect_filled(rect, r, t.line);
    let col = if frac >= 0.9 { t.bad } else if frac >= 0.75 { t.warn } else { col };
    let mut f = rect;
    let grown = super::motion::enter(ui, t, resp.id.with("grow"), 0);
    f.set_width((rect.width() * frac.clamp(0.0, 1.0) * grown).max(if frac > 0.0 { h } else { 0.0 }));
    ui.painter().rect_filled(f, r, col);
}

pub fn card<R>(ui: &mut Ui, t: &Theme, add: impl FnOnce(&mut Ui) -> R) -> R {
    let r = Frame::new().fill(t.raised).stroke(Stroke::new(1.,t.line)).corner_radius(t.r()).inner_margin(Margin::symmetric(16, 12)).show(ui, add);
    super::motion::catch(ui, t, r.response.rect, t.radius);
    r.inner
}

/// Two-part settings row: what it is on the left, its control on the right.
pub fn row<R>(ui: &mut Ui, t: &Theme, title: &str, hint: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    let lead = |ui: &mut Ui| {
        ui.label(txt(title, t, 0.0, t.text));
        if !hint.is_empty() {
            ui.label(txt(hint, t, -1.5, t.muted));
        }
    };
    let w = ui.available_width();
    let r = if w < super::theme::MEDIUM.max(t.size * 40.) {
        lead(ui);
        ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), add).inner).inner
    } else {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width((w - ui.spacing().item_spacing.x) * 0.5);
                lead(ui);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), add).inner
        }).inner
    };
    // A hairline under every setting ties the control on the right to its label.
    ui.add_space(4.0);
    let y = ui.cursor().top();
    ui.painter().hline(ui.max_rect().left()..=ui.max_rect().left() + w, y, Stroke::new(1., t.line.gamma_multiply(0.6)));
    ui.add_space(8.0);
    r
}

/// Keep the screen edge clear of the frame, including at high interface zoom.
pub fn overlay_width(ctx: &Context, preferred: f32) -> f32 {
    preferred.min((ctx.content_rect().width() - 64.).max(1.))
}

pub fn dialog_body(ui: &mut Ui, preferred: f32, add: impl FnOnce(&mut Ui)) {
    let width = overlay_width(ui.ctx(), preferred);
    let height = (ui.ctx().content_rect().height() - 64.).max(1.);
    ui.set_width(width);
    ui.set_max_height(height);
    ScrollArea::vertical().id_salt("dialog-body").max_height(height)
        .auto_shrink([false, true]).show(ui, |ui| {
            ui.set_width(width);
            add(ui);
        });
}

fn list_style(ui: &mut Ui) {
    // egui overrides button padding for menus and forces Extend in combo lists.
    ui.spacing_mut().button_padding = vec2(8., 4.);
    ui.spacing_mut().item_spacing = vec2(8., 4.);
    ui.style_mut().wrap_mode = Some(TextWrapMode::Wrap);
    let focus = ui.visuals().selection.stroke.color;
    ui.visuals_mut().widgets.hovered.bg_stroke = Stroke::new(2., focus);
}

/// Shared by pointer menus, toolbar popovers and their keyboard equivalents.
pub fn menu_body(ui: &mut Ui, preferred: f32, add: impl FnOnce(&mut Ui)) {
    list_style(ui);
    dialog_body(ui, preferred, add);
}

pub trait Dropdown {
    fn show_choices<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>>;
}

impl Dropdown for ComboBox<'_> {
    fn show_choices<R>(self, ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> InnerResponse<Option<R>> {
        let height = (ui.ctx().content_rect().height() - 64.).clamp(1., 384.);
        self.truncate().height(height).show_ui(ui, |ui| {
            list_style(ui);
            let width = overlay_width(ui.ctx(), ui.available_width().max(224.));
            ui.set_width(width);
            add(ui)
        })
    }
}

pub fn focus_ring(ui: &Ui, t: &Theme, response: &Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(response.rect, t.r_small(), Stroke::new(2., t.focus), StrokeKind::Inside);
        if response.gained_focus() {
            response.scroll_to_me(None);
        }
    }
}

pub fn menu_item(ui: &mut Ui, t: &Theme, glyph: &str, label: &str) -> bool {
    menu_item_c(ui, t, glyph, label, t.text)
}
pub fn menu_item_c(ui: &mut Ui, t: &Theme, glyph: &str, label: &str, col: Color32) -> bool {
    let clicked = menu_row(ui, t, glyph, label, col);
    if clicked { ui.close(); }
    clicked
}
/// A menu command that leaves the menu open, for moving to another page inside it.
pub fn menu_row(ui: &mut Ui, t: &Theme, glyph: &str, label: &str, col: Color32) -> bool {
    let width = ui.available_width();
    let ink = super::theme::readable(col, ui.visuals().window_fill());
    let text = ui.painter().layout(label.into(), t.f(0.), ink, (width - 44.).max(1.));
    let height = (text.size().y + 8.).max(ui.spacing().interact_size.y);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let h = anim(ui, t, resp.id, resp.hovered() || resp.has_focus());
    ui.painter().rect_filled(rect, t.r_small(), t.hover().gamma_multiply(h));
    focus_ring(ui, t, &resp);
    let center = rect.left_center();
    ui.painter().text(center + vec2(16. + if t.anim { 2. * h } else { 0. }, 0.), Align2::CENTER_CENTER, glyph,
        FontId::proportional(16.), if col == t.text { mix(t.muted, ink, h) } else { ink });
    ui.painter().galley(center + vec2(32., -text.size().y * 0.5), text, ink);
    #[cfg(all(test, feature = "harness"))]
    record_target(&resp, label);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), label));
    resp.clicked()
}

/// Selectable choice with a description, for popups.
pub fn choice(ui: &mut Ui, t: &Theme, on: bool, title: &str, hint: &str, col: Color32) -> bool {
    let w = ui.available_width();
    let tg = ui.painter().layout(title.into(), t.f(-0.5), t.text, (w - 40.).max(1.));
    let hg = ui.painter().layout(hint.into(), t.f(-2.5), t.muted, (w - 40.).max(1.));
    let h = 16.0 + tg.size().y + if hint.is_empty() { 0.0 } else { hg.size().y + 4.0 };
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let h = anim(ui, t, resp.id, resp.hovered() || resp.has_focus());
    if h > 0. {
        ui.painter().rect_filled(rect, t.r_small(), t.hover().gamma_multiply(h));
    }
    focus_ring(ui, t, &resp);
    if on {
        ui.painter().text(rect.left_center() + vec2(14.0, 0.0), Align2::CENTER_CENTER, ic::CHECK, FontId::proportional(14.0), col);
    }
    ui.painter().galley(rect.min + vec2(32.0, 8.0), tg.clone(), t.text);
    if !hint.is_empty() {
        ui.painter().galley(rect.min + vec2(32.0, 12.0 + tg.size().y), hg, t.muted);
    }
    resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, ui.is_enabled(), on, title));
    resp.clicked()
}

/// A large, numbered answer to a question an agent asks: a bordered row that wraps its text.
pub fn answer_option(ui: &mut Ui, t: &Theme, n: usize, on: bool, multi: bool, title: &str, hint: &str, col: Color32) -> bool {
    let w = ui.available_width();
    let text_w = (w - 64.0).max(80.0);
    let tg = ui.painter().layout(title.into(), t.f(0.5), t.text, text_w);
    let hg = (!hint.is_empty()).then(|| ui.painter().layout(hint.into(), t.f(-1.5), t.muted, text_w));
    let h = (24.0 + tg.size().y + hg.as_ref().map_or(0.0, |g| g.size().y + 4.0)).max(48.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    let lit = resp.hovered() || resp.has_focus();
    let h = anim(ui, t, resp.id, lit);
    let k = anim(ui, t, resp.id.with("picked"), on);
    let fill = mix(mix(t.raised, t.hover(), h), mix(t.raised, col, 0.14), k);
    let edge = mix(t.line, col, k.max(h * 0.45));
    ui.painter().rect(rect, t.r_small(), fill, Stroke::new(if resp.has_focus() { 2. } else if on { 1.5 } else { 1.0 }, if resp.has_focus() { t.focus } else { edge }), StrokeKind::Inside);
    // The number badge, or a tick once picked.
    let badge = rect.left_top() + vec2(24.0, 12.0 + tg.size().y.min(24.0) / 2.0 + 0.5);
    if multi {
        let b = Rect::from_center_size(badge, vec2(18.0, 18.0));
        ui.painter().rect(b, 4.0, if on { col } else { Color32::TRANSPARENT }, Stroke::new(1.2, if on { col } else { t.muted }), StrokeKind::Inside);
        if on {
            ui.painter().text(badge, Align2::CENTER_CENTER, ic::CHECK, FontId::proportional(12.0), t.bg);
        }
    } else {
        ui.painter().circle(badge, 11.0, if on { col } else { t.hover() }, Stroke::NONE);
        let mark = if on { ic::CHECK.to_string() } else { (n + 1).to_string() };
        ui.painter().text(badge, Align2::CENTER_CENTER, mark, FontId::proportional(12.0), if on { t.bg } else { t.muted });
    }
    ui.painter().galley(rect.min + vec2(48.0, 12.0), tg.clone(), t.text);
    if let Some(hg) = hg {
        ui.painter().galley(rect.min + vec2(48.0, 16.0 + tg.size().y), hg, t.muted);
    }
    resp.widget_info(|| WidgetInfo::selected(if multi { Role::CheckBox } else { Role::RadioButton }, ui.is_enabled(), on, title));
    resp.clicked()
}

pub fn section(ui: &mut Ui, t: &Theme, title: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(title).font(t.b(1.0)).color(t.text));
    ui.add_space(4.0);
}

/// Pulsing dot for work in progress; still when animations are off.
pub fn dot(ui: &Ui, t: &Theme, p: Pos2, col: Color32, live: bool) {
    let mut r = 3.5;
    if live && t.anim && ui.clip_rect().expand(7.).contains(p) {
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

#[cfg(test)]
mod menu_tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn dropdown_can_select_a_wrapped_option_near_the_screen_edge() {
        let ctx = Context::default();
        let t = Theme::new(&Settings { font_size: 20., ..Default::default() });
        t.apply(&ctx, 1.);
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(420., 300.));
        let mut selected = false;
        let mut draw = |events| {
            let mut anchor = Rect::NOTHING;
            let mut option = Rect::NOTHING;
            let input = RawInput { screen_rect: Some(screen), events, ..Default::default() };
            let mut output = ctx.run_ui(input, |ui| {
                ui.add_space(212.);
                ui.horizontal(|ui| {
                    ui.add_space(260.);
                    anchor = ComboBox::from_id_salt("test-picker")
                        .width(120.).selected_text("Model").show_choices(ui, |ui| {
                            option = ui.selectable_value(&mut selected, true,
                                "A model name long enough to require multiple lines").rect;
                        }).response.rect;
                });
            });
            output.textures_delta.clear();
            (anchor, option)
        };
        let press = |pos, pressed| vec![Event::PointerMoved(pos), Event::PointerButton {
            pos, pressed, button: PointerButton::Primary, modifiers: Modifiers::NONE,
        }];
        let button = draw(vec![]).0.center();
        draw(press(button, true));
        draw(press(button, false));
        for _ in 0..4 { draw(vec![]); }
        let option = draw(vec![]).1;
        assert!(option.height() > 28. && screen.expand(1.).contains_rect(option), "{option:?}");
        draw(press(option.center(), true));
        draw(press(option.center(), false));
        assert!(selected);
    }

    #[test]
    fn overlays_fit_and_wrap_at_large_text_sizes() {
        for (width, height, size) in [(360., 320., 20.), (760., 480., 14.), (1280., 720., 18.)] {
            let ctx = Context::default();
            let t = Theme::new(&Settings { font_size: size, ..Default::default() });
            t.apply(&ctx, 1.);
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(width, height));
            let mut bounds = Rect::NOTHING;
            let mut row = Rect::NOTHING;
            for _ in 0..4 {
                let input = RawInput { screen_rect: Some(screen), ..Default::default() };
                let mut output = ctx.run_ui(input, |ui| {
                    let button = ui.button("Actions");
                    let menu = Popup::menu(&button).open(true).show(|ui| {
                        menu_body(ui, 264., |ui| {
                            assert_eq!(ui.spacing().button_padding, vec2(8., 4.));
                            let start = ui.cursor().top();
                            menu_item(ui, &t, ">", "Revert changes in a file with a very long project name");
                            row = ui.min_rect();
                            assert!(row.bottom() - start > 28.);
                            for i in 0..32 { menu_item(ui, &t, ">", &format!("Agent {i}")); }
                        });
                    }).unwrap();
                    bounds = menu.response.rect;
                });
                output.textures_delta.clear();
            }
            assert!(screen.expand(1.).contains_rect(bounds), "{bounds:?} outside {screen:?}");
            assert!(row.width() <= 265., "{row:?}");
        }
    }
}
