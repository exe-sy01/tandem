//! Shared movement. Everything here lands on the plain, still layout, so switching
//! animations off (or an idle window) shows exactly the same interface.
use super::theme::Theme;
use egui::layers::ShapeIdx;
use egui::*;
use std::f32::consts::{FRAC_PI_2, TAU};

#[derive(Clone, Copy)]
struct Spring {
    x: f32,
    v: f32,
    at: f64,
}

impl Spring {
    /// Exact critically damped step: no overshoot, and the result doesn't depend on frame rate.
    fn step(&mut self, target: f32, rate: f32, now: f64) -> bool {
        // After an idle spell the first frame would otherwise swallow the whole movement.
        let gap = (now - self.at) as f32;
        let dt = if gap > 0.1 { 1. / 60. } else { gap.max(0.) };
        self.at = now;
        let d = self.x - target;
        let c = self.v + rate * d;
        let decay = (-rate * dt).exp();
        self.x = target + (d + c * dt) * decay;
        self.v = (self.v - rate * c * dt) * decay;
        let moving = (self.x - target).abs() > 0.15 || self.v.abs() > 2.;
        if !moving {
            (self.x, self.v) = (target, 0.);
        }
        moving
    }
}

/// Follow a position in points.
pub fn spring(ui: &Ui, t: &Theme, id: Id, target: f32) -> f32 {
    if !t.anim { return target; }
    let now = ui.input(|i| i.time);
    let mut s = ui.data(|d| d.get_temp(id)).unwrap_or(Spring { x: target, v: 0., at: now });
    if s.step(target, 24., now) { ui.ctx().request_repaint(); }
    ui.data_mut(|d| d.insert_temp(id, s));
    s.x
}

/// One selection highlight that travels between rows. `origin` is the top of the scrolled
/// content: scrolling and folding move the highlight with its row instead of behind it.
pub fn glide(ui: &Ui, t: &Theme, id: Id, key: Id, row: Rect, origin: f32) -> Rect {
    #[derive(Clone, Copy)]
    struct Trail { key: Id, y: f32, offset: Spring }
    if !t.anim { return row; }
    let now = ui.input(|i| i.time);
    let y = row.top() - origin;
    let mut s = ui.data(|d| d.get_temp(id)).unwrap_or(Trail { key, y, offset: Spring { x: 0., v: 0., at: now } });
    if s.key != key {
        s.offset.x += s.y - y;
        s.key = key;
    }
    s.y = y;
    if s.offset.step(0., 24., now) { ui.ctx().request_repaint(); }
    ui.data_mut(|d| d.insert_temp(id, s));
    // Stretch along the direction of travel.
    let stretch = (s.offset.v.abs() * 0.006).min(9.);
    row.translate(vec2(0., s.offset.x)).expand2(vec2(-stretch * 0.25, stretch))
}

/// 0 to 1 since this element appeared. Elements with a higher `order` start a little later.
pub fn enter(ui: &Ui, t: &Theme, id: Id, order: usize) -> f32 {
    #[derive(Clone, Copy)]
    struct Seen { start: f64, pass: u64 }
    if !t.anim { return 1.; }
    let (now, pass) = (ui.input(|i| i.time), ui.ctx().cumulative_pass_nr());
    let mut s = ui.data(|d| d.get_temp(id)).unwrap_or(Seen { start: now, pass });
    // Hidden for a while means it is appearing again.
    if pass > s.pass + 3 { s.start = now; }
    s.pass = pass;
    ui.data_mut(|d| d.insert_temp(id, s));
    let k = ((now - s.start) as f32 - order as f32 * 0.045) / (t.duration * 1.9);
    if k < 1. { ui.ctx().request_repaint(); }
    ease(k)
}

pub fn ease(k: f32) -> f32 {
    1. - (1. - k.clamp(0., 1.)).powi(4)
}

pub fn mark(ui: &Ui) -> usize {
    let layer = ui.layer_id();
    ui.ctx().graphics_mut(|g| g.entry(layer).next_idx().0)
}

/// Shift what was painted since `from`. Layout and hit targets are already in their final place.
pub fn shift(ui: &Ui, from: usize, by: Vec2) {
    if by.length() < 0.05 { return; }
    let layer = ui.layer_id();
    ui.ctx().graphics_mut(|g| {
        let list = g.entry(layer);
        for i in from..list.next_idx().0 {
            list.mutate_shape(ShapeIdx(i), |s| s.shape.translate(by));
        }
    });
}

/// Fade and lift one element into place.
pub fn reveal<R>(ui: &mut Ui, k: f32, distance: f32, add: impl FnOnce(&mut Ui) -> R) -> R {
    if k >= 1. { return add(ui); }
    let from = mark(ui);
    let r = ui.scope(|ui| {
        ui.multiply_opacity(k);
        add(ui)
    }).inner;
    shift(ui, from, vec2(0., (1. - k) * distance));
    r
}

/// Outline points of a rounded rectangle, close enough together to carry a gradient.
fn outline(r: Rect, radius: f32, step: f32) -> Vec<Pos2> {
    let radius = radius.min(r.width() * 0.5).min(r.height() * 0.5).max(0.);
    let inner = r.shrink(radius);
    let mut out = vec![];
    for (corner, start) in [(inner.right_top(), -FRAC_PI_2), (inner.right_bottom(), 0.), (inner.left_bottom(), FRAC_PI_2), (inner.left_top(), 2. * FRAC_PI_2)] {
        let first = corner + Vec2::angled(start) * radius;
        if let Some(&last) = out.last() { along(&mut out, last, first, step); }
        for i in 0..=6 {
            out.push(corner + Vec2::angled(start + FRAC_PI_2 * i as f32 / 6.) * radius);
        }
    }
    let (last, first) = (out[out.len() - 1], out[0]);
    along(&mut out, last, first, step);
    out.dedup_by(|a, b| a.distance(*b) < 0.01);
    out
}
fn along(out: &mut Vec<Pos2>, a: Pos2, b: Pos2, step: f32) {
    let n = (a.distance(b) / step) as usize;
    out.extend((1..n).map(|i| a.lerp(b, i as f32 / n as f32)));
}

/// Light falling on the edge of a surface from one point.
pub fn rim(p: &Painter, r: Rect, radius: f32, light: Pos2, reach: f32, ink: Color32, width: f32) {
    if !p.clip_rect().intersects(r) || r.distance_to_pos(light) >= reach { return; }
    let stroke = epaint::PathStroke::new_uv(width, move |_, pos| {
        ink.gamma_multiply((1. - pos.distance(light) / reach).max(0.).powi(2))
    });
    p.add(epaint::PathShape { points: outline(r, radius, 7.), closed: true, fill: Color32::TRANSPARENT, stroke });
}

/// The pointer is a lamp: nearby edges catch its light.
pub fn catch(ui: &Ui, t: &Theme, r: Rect, radius: f32) {
    if !t.halo || !t.anim { return; }
    // Only a surface on the pointer's own layer is lit, so a dialog doesn't light the page below.
    let Some(light) = ui.input(|i| i.pointer.hover_pos()) else { return };
    if ui.ctx().layer_id_at(light).is_some_and(|l| l != ui.layer_id()) { return; }
    rim(ui.painter(), r.shrink(0.5), radius, light, 150., t.accent.gamma_multiply(0.55), 1.);
}

/// Two lights travelling round a surface while agents work.
pub fn orbit(ui: &Ui, t: &Theme, r: Rect, radius: f32, amount: f32) {
    if amount <= 0. || !ui.is_rect_visible(r) { return; }
    let (time, focused) = ui.input(|i| (i.time as f32, i.focused));
    let length = 2. * (r.width() + r.height());
    let head = if t.anim { (time * 190.) % length } else { r.width() * 0.5 };
    let reach = (r.width() * 0.3).clamp(12., 190.);
    for s in [head, (head + length * 0.5) % length] {
        rim(ui.painter(), r.shrink(0.5), radius, walk(r, s), reach, t.accent.gamma_multiply(amount), 1.6);
    }
    // Nobody sees it in the background, so don't spend frames there.
    if t.anim && focused { ui.ctx().request_repaint_after_secs(1. / 40.); }
}
fn walk(r: Rect, s: f32) -> Pos2 {
    let (w, h) = (r.width(), r.height());
    if s < w { pos2(r.left() + s, r.top()) }
    else if s < w + h { pos2(r.right(), r.top() + s - w) }
    else if s < 2. * w + h { pos2(r.right() - (s - w - h), r.bottom()) }
    else { pos2(r.left(), r.bottom() - (s - 2. * w - h)) }
}

/// A soft round light.
pub fn glow(p: &Painter, center: Pos2, radius: f32, ink: Color32) {
    let mut m = Mesh::default();
    const RINGS: usize = 7;
    const SIDES: usize = 40;
    m.colored_vertex(center, ink);
    for ring in 1..=RINGS {
        let k = ring as f32 / RINGS as f32;
        let c = ink.gamma_multiply((1. - k).powi(2));
        for side in 0..SIDES {
            m.colored_vertex(center + Vec2::angled(side as f32 / SIDES as f32 * TAU) * radius * k, c);
        }
    }
    let at = |ring: usize, side: usize| (1 + (ring - 1) * SIDES + side % SIDES) as u32;
    for side in 0..SIDES {
        m.add_triangle(0, at(1, side), at(1, side + 1));
        for ring in 1..RINGS {
            m.add_triangle(at(ring, side), at(ring + 1, side), at(ring + 1, side + 1));
            m.add_triangle(at(ring, side), at(ring + 1, side + 1), at(ring, side + 1));
        }
    }
    p.add(m);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn springs_settle_exactly_and_do_not_depend_on_frame_rate() {
        let run = |fps: f64, seconds: f64| {
            let mut s = Spring { x: 0., v: 0., at: 0. };
            let mut moving = true;
            for i in 1..=(fps * seconds) as usize { moving = s.step(100., 24., i as f64 / fps); }
            (s.x, moving)
        };
        assert!((run(60., 0.1).0 - run(240., 0.1).0).abs() < 0.5);
        assert_eq!(run(60., 1.), (100., false));
        assert!(run(60., 0.1).0 > 50. && run(60., 0.1).0 < 100.);
    }

    #[test]
    fn outlines_stay_on_the_edge() {
        let r = Rect::from_min_size(pos2(10., 20.), vec2(300., 80.));
        for radius in [0., 14., 400.] {
            let points = outline(r, radius, 7.);
            assert!(points.iter().all(|p| r.expand(0.01).contains(*p)));
            assert!(points.windows(2).all(|w| w[0].distance(w[1]) < 22.));
        }
        for i in 0..76 { assert!(r.distance_to_pos(walk(r, i as f32 * 10.)) < 0.01); }
    }
}
