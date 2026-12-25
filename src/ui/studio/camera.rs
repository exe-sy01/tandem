use super::*;

#[derive(Default, Clone, Copy, PartialEq)]
pub(super) struct Camera {
    pub orbit: Vec2,
    // Base-two stops relative to the fitted model.
    stops: f32,
    // Offset in viewport fractions, shared between comparison panes.
    pub pan: Vec2,
}
impl Camera {
    pub fn scale(self, size: Vec2, bounds: Rect) -> f32 {
        (size.x / bounds.width().max(0.00001)).min(size.y / bounds.height().max(0.00001))
            * 0.95
            * self.stops.exp2()
    }
    fn zoom(&mut self, delta: f32, anchor: Vec2) {
        let next = (self.stops + delta).clamp(-4., 7.);
        self.pan = anchor + (self.pan - anchor) * (next - self.stops).exp2();
        self.stops = next;
    }
    pub fn fit(&mut self) {
        self.stops = 0.;
        self.pan = Vec2::ZERO;
    }
    pub fn controls(&mut self, ui: &mut Ui, t: &Theme) -> bool {
        let fit = plain(ui, t, "Fit to model")
            .on_hover_text("Center the current model and keep the viewing angle")
            .clicked();
        if fit {
            self.fit();
        }
        let reset = plain(ui, t, "Reset view").clicked();
        if reset {
            *self = Self::default();
        }
        if plain(ui, t, "−").clicked() {
            self.zoom(-0.5, Vec2::ZERO);
        }
        ui.label(format!("{:.0}%", 100. * self.stops.exp2()));
        if plain(ui, t, "+").clicked() {
            self.zoom(0.5, Vec2::ZERO);
        }
        fit || reset
    }
    pub fn interact(&mut self, ui: &Ui, r: &Response) {
        let size = r.rect.size().max(Vec2::splat(1.));
        if r.contains_pointer() { crate::ui::scroll::cancel(ui.ctx()); }
        if r.dragged_by(PointerButton::Middle)
            || r.dragged_by(PointerButton::Secondary)
            || (r.dragged() && ui.input(|i| i.modifiers.shift))
        {
            self.pan += r.drag_delta() / size;
        } else if r.dragged() {
            self.orbit += r.drag_delta() * 0.01;
        }
        if r.hovered()
            && let Some(pos) = r.hover_pos()
        {
            let delta = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
            if delta != 0. {
                self.zoom(delta / 150., (pos - r.rect.center()) / size);
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zoom_preserves_cursor_and_fit_preserves_orbit() {
        let mut c = Camera {
            orbit: vec2(1., 2.),
            ..Default::default()
        };
        let anchor = vec2(0.2, -0.3);
        c.zoom(10., anchor);
        assert_eq!(c.stops.exp2(), 128.);
        assert!((anchor * 128. + c.pan - anchor).length() < 1e-5);
        c.fit();
        assert_eq!(c.orbit, vec2(1., 2.));
        assert_eq!(c.pan, Vec2::ZERO);
        let size = vec2(800., 400.);
        for extent in [vec2(20., 300.), vec2(90., 10.)] {
            let scaled = extent * c.scale(size, Rect::from_min_size(Pos2::ZERO, extent));
            assert!(((scaled / size).max_elem() - 0.95).abs() < 0.00001);
        }
    }
}
