//! Cached software depth buffer for orbiting overlapping meshes in the player.
use super::*;
type Vertex = (Pos2, f32);

#[derive(Default)]
pub(super) struct Surface {
    cache: Option<(Arc<Scene>, Camera, Vec2, Rect, TextureHandle)>,
}
fn project(point: [f32; 3], orbit: Vec2) -> Vertex {
    let (sa, ca) = (orbit.x + 0.65).sin_cos();
    let (sb, cb) = (orbit.y + 0.55).sin_cos();
    let [x, y, z] = point;
    let d = sa * x + ca * y;
    (pos2(ca * x - sa * y, -sb * d - cb * z), cb * d - sb * z)
}
fn cross(a: Vec2, b: Vec2) -> f32 {
    a.x * b.y - a.y * b.x
}
fn triangle(
    img: &mut ColorImage,
    depth: &mut [f32],
    v: [Vertex; 3],
    color: Color32,
    budget: &mut usize,
) {
    let [(a, az), (b, bz), (c, cz)] = v;
    let ab = b - a;
    let ac = c - a;
    let det = cross(ab, ac);
    if det.abs() < 0.001 {
        return;
    }
    let min = a.min(b).min(c);
    let max = a.max(b).max(c);
    let [w, h] = img.size;
    let x0 = min.x as usize;
    let x1 = (max.x.ceil() as usize).min(w);
    let y0 = min.y as usize;
    let y1 = (max.y.ceil() as usize).min(h);
    let cost = x1.saturating_sub(x0) * y1.saturating_sub(y0);
    if cost > *budget {
        return;
    }
    *budget -= cost;
    let side = (ab * (cz - az) - ac * (bz - az)).length();
    let shade = 0.52 + 0.43 * det.abs() / det.hypot(side);
    let rgb = [color.r(), color.g(), color.b()].map(|v| (v as f32 * shade) as u8);
    let fill = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
    for y in y0..y1 {
        for x in x0..x1 {
            let ap = pos2(x as f32 + 0.5, y as f32 + 0.5) - a;
            let u = cross(ap, ac) / det;
            let v = cross(ab, ap) / det;
            if u >= 0. && v >= 0. && u + v <= 1.00001 {
                let z = az + (bz - az) * u + (cz - az) * v;
                let i = y * w + x;
                if z < depth[i] {
                    depth[i] = z;
                    img.pixels[i] = fill;
                }
            }
        }
    }
}
impl Surface {
    pub(super) fn draw(
        &mut self,
        ui: &Ui,
        t: &Theme,
        rect: Rect,
        mesh: &Arc<Scene>,
        camera: Camera,
        focus: Option<&str>,
        reference: &Scene,
    ) {
        let orbit = camera.orbit;
        let mut bounds = Rect::NOTHING;
        for obj in &reference.objects {
            if focus.is_some_and(|name| obj.name != name) {
                continue;
            }
            for &p in &obj.points {
                bounds.extend_with(project(p, orbit).0);
            }
        }
        if !bounds.is_finite() || mesh.objects.is_empty() {
            super::draw(ui, t, rect, mesh, camera, None);
            return;
        }
        if let Some((prev, cam, s, b, tex)) = &self.cache
            && Arc::ptr_eq(prev, mesh)
            && *cam == camera
            && *s == rect.size()
            && *b == bounds
        {
            paint(ui, t, rect, tex);
            return;
        }
        let ratio = 1.35_f32
            .min(1800. / rect.width())
            .min(1000. / rect.height());
        let w = (rect.width() * ratio).max(1.) as usize;
        let h = (rect.height() * ratio).max(1.) as usize;
        let size = vec2(w as f32, h as f32);
        let scale = camera.scale(size, bounds);
        let mut img = ColorImage::filled([w, h], Color32::TRANSPARENT);
        let mut depth = vec![f32::INFINITY; w * h];
        let mut budget = 24_000_000;
        for obj in &mesh.objects {
            let vertices = obj
                .points
                .iter()
                .map(|&pt| {
                    let (p, z) = project(pt, orbit);
                    (
                        pos2(w as f32 * 0.5, h as f32 * 0.5)
                            + camera.pan * size
                            + (p - bounds.center()) * scale,
                        z * scale,
                    )
                })
                .collect::<Vec<_>>();
            let color = obj
                .color
                .map_or(t.muted, |[r, g, b]| Color32::from_rgb(r, g, b));
            for face in &obj.faces {
                if face.len() < 3 || face.iter().any(|&i| i >= vertices.len()) {
                    continue;
                }
                for pair in face[1..].windows(2) {
                    triangle(
                        &mut img,
                        &mut depth,
                        [vertices[face[0]], vertices[pair[0]], vertices[pair[1]]],
                        color,
                        &mut budget,
                    );
                }
            }
        }
        let tex = ui
            .ctx()
            .load_texture("timelapse mesh", img, TextureOptions::LINEAR);
        paint(ui, t, rect, &tex);
        self.cache = Some((mesh.clone(), camera, rect.size(), bounds, tex));
    }
}
fn paint(ui: &Ui, t: &Theme, rect: Rect, tex: &TextureHandle) {
    ui.painter().rect_filled(rect, t.r(), t.raised);
    ui.painter().image(
        tex.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn closer_surface_survives_later_faces() {
        let mut img = ColorImage::filled([8, 8], Color32::TRANSPARENT);
        let mut depth = vec![f32::INFINITY; 64];
        let mut budget = 1000;
        for (z, color) in [(1., Color32::RED), (2., Color32::GREEN)] {
            triangle(
                &mut img,
                &mut depth,
                [(pos2(0., 0.), z), (pos2(7., 0.), z), (pos2(0., 7.), z)],
                color,
                &mut budget,
            );
        }
        assert!(img.pixels[9].r() > 0 && img.pixels[9].g() == 0);
    }
}
