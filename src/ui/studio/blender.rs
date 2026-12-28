#[path = "camera.rs"]
mod camera;
use super::*;
use camera::Camera;
#[path = "playback.rs"]
mod playback;
#[path = "watch.rs"]
mod watch;
use serde::Deserialize;
use std::{
    collections::VecDeque,
    fs,
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

#[derive(Deserialize)]
struct Object {
    color: Option<[u8; 3]>,
    name: String,
    points: Vec<[f32; 3]>,
    faces: Vec<Vec<usize>>,
    bounds: bool,
}
#[derive(Deserialize)]
struct Scene {
    scene: String,
    file: String,
    objects: Vec<Object>,
}
struct Link {
    folder: PathBuf,
    modified: Option<SystemTime>,
    last: Option<Instant>,
    status: String,
}
impl Drop for Link {
    fn drop(&mut self) {
        for name in ["active", "pending", "scene.json", "heartbeat"] {
            let _ = fs::remove_file(self.folder.join(name));
        }
        let _ = fs::remove_dir(&self.folder);
    }
}
impl Link {
    fn new() -> std::io::Result<Self> {
        let folder = util::data_dir().join(format!("studio-{}", uuid::Uuid::new_v4()));
        fs::create_dir(&folder)?;
        fs::write(folder.join("active"), [])?;
        Ok(Self {
            folder,
            modified: None,
            last: None,
            status: "Waiting for Blender".into(),
        })
    }
    fn command(&self) -> String {
        let path = serde_json::to_string(&self.folder.to_string_lossy()).unwrap();
        let src = include_str!("bridge.py")
            .replace("__TANDEM_ONESHOT__", "False")
            .replace("__TANDEM_FOLDER__", &path);
        format!("exec({}, {{}})", serde_json::to_string(&src).unwrap())
    }
    fn poll(&mut self) -> std::io::Result<Option<Scene>> {
        if self
            .last
            .is_some_and(|t| t.elapsed() < Duration::from_secs(1))
        {
            return Ok(None);
        }
        self.last = Some(Instant::now());
        fs::write(self.folder.join("active"), [])?;
        let age = fs::metadata(self.folder.join("heartbeat"))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|m| m.elapsed().ok());
        self.status = match age {
            Some(d) if d.as_secs() < 6 => "Connected".into(),
            Some(d) => format!("Disconnected · last signal {}s ago", d.as_secs()),
            None => "Waiting for Blender".into(),
        };
        let path = self.folder.join("scene.json");
        if !path.exists() {
            return Ok(None);
        }
        let meta = fs::metadata(&path)?;
        let time = meta.modified()?;
        if self.modified == Some(time) {
            return Ok(None);
        }
        if meta.len() > 8_000_000 {
            return Err(std::io::Error::other("Preview exceeds 8 MB"));
        }
        let s: Scene = serde_json::from_slice(&fs::read(path)?)?;
        self.modified = Some(time);
        Ok(Some(s))
    }
}
#[derive(Default)]
pub(super) struct Preview {
    player: playback::Player,
    watch: watch::Watch,
    link: Option<Link>,
    history: VecDeque<(usize, Scene)>,
    seq: usize,
    pinned: Option<usize>,
    camera: Camera,
    selected: Option<String>,
    error: String,
}
impl Preview {
    pub(super) fn show(&mut self, ui: &mut Ui, t: &Theme, session: &Session) {
        if self.player.show(ui, t, &session.id) {
            return;
        }
        heading(ui, t, "Blender preview");
        if let Some(item) = session.items.iter().rev().take(200).find(|it| {
            matches!(&it.body,Body::Tool{name,title,..} if name.to_ascii_lowercase().contains("blender") || title.to_ascii_lowercase().contains("blender"))
        }) {
            hint(ui,t,format!("Recent tool  ·  {}  ·  {}",stamp(item.ts),event(item).unwrap_or_default()));
        }
        let watching = self.watch.active();
        if self.watch.controls(ui, t, &session.cwd).is_some() || (watching && !self.watch.active())
        {
            self.link = None;
            self.history.clear();
            self.seq = 0;
            self.pinned = None;
            self.selected = None;
            self.error.clear();
        }
        if !self.watch.active() && self.link.is_none() {
            hint(
                ui,
                t,
                "MCP shows the add-on’s 3D view. For background jobs, follow a trusted .blend file on save or the newest PNG, JPEG or WebP in a render folder.",
            );
        }
        ui.add_space(8.);
        #[cfg(feature = "harness")]
        if self.seq == 0
            && util::design_preview()
            && let Some(file) = hook("TANDEM_SCENE")
            && let Ok(data) = fs::read(file)
            && let Ok(scene) = serde_json::from_slice(&data)
        {
            self.seq = 1;
            self.history.push_back((1, scene));
        }
        if self.watch.active() {
            if let Some(scene) = self.watch.show(ui, t) {
                self.seq += 1;
                self.history.push_back((self.seq, scene));
                if self.history.len() > 6 {
                    self.history.pop_front();
                }
            }
            if self.history.is_empty() {
                return;
            }
        } else if let Some(link) = &mut self.link {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
            match link.poll() {
                Ok(Some(scene)) => {
                    self.error.clear();
                    self.seq += 1;
                    self.history.push_back((self.seq, scene));
                    if self.history.len() > 6 {
                        self.history.pop_front();
                    }
                }
                Err(err) => self.error = err.to_string(),
                _ => {}
            }
            let mut stop = false;
            ui.horizontal_wrapped(|ui| {
                hint(ui, t, &link.status);
                if plain(ui, t, "Copy connection again").clicked() {
                    ui.ctx().copy_text(link.command());
                }
                stop = plain(ui, t, "Disconnect").clicked();
            });
            if stop {
                self.link = None;
            } else if !link.status.starts_with("Connected") {
                hint(
                    ui,
                    t,
                    "In Blender, press Shift+F4 for the Python Console, paste the copied command and press Enter. Shift+F5 returns to the viewport.",
                );
            }
        } else {
            hint(
                ui,
                t,
                "Read visible meshes from your current scene into this chat’s local preview. No scene edits or model uploads.",
            );
            if primary(ui, t, "Copy Blender connection").clicked() {
                match Link::new() {
                    Ok(link) => {
                        ui.ctx().copy_text(link.command());
                        self.link = Some(link);
                        self.history.clear();
                        self.pinned = None;
                        self.error.clear();
                        self.selected = None;
                    }
                    Err(err) => self.error = err.to_string(),
                }
            }
        }
        if !self.error.is_empty() {
            ui.label(txt(&self.error, t, 0., t.warn));
        }
        if self.history.is_empty() {
            ui.add_space(12.);
            card(ui, t, |ui| {
                ui.label(strong("Connect the scene", t, 2.));
                ui.label("1. Copy the connection above and open the intended Blender scene.");
                ui.label("2. Press Shift+F4, paste into the Python Console and press Enter.");
                ui.label("3. Press Shift+F5 to return to modelling. Keep this tab visible.");
                hint(
                    ui,
                    t,
                    "After 12 seconds away, copy the connection again. The bridge stops on scene changes or file reload. Up to 64 visible meshes are shown. Dense meshes use bounding boxes.",
                );
            });
            return;
        }
        if !self.history.iter().any(|(n, _)| Some(*n) == self.pinned) {
            self.pinned = None;
        }
        let (number, scene) = self
            .history
            .iter()
            .find(|(n, _)| Some(*n) == self.pinned)
            .unwrap_or_else(|| self.history.back().unwrap());
        hint(
            ui,
            t,
            format!(
                "{}  /  {}    ·    {} meshes    ·    Snapshot {}",
                scene.file,
                scene.scene,
                scene.objects.len(),
                number
            ),
        );
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.pinned, None, "Latest");
            for (n, _) in &self.history {
                ui.selectable_value(&mut self.pinned, Some(*n), format!("#{n}"));
            }
            self.camera.controls(ui, t);
        });
        let wide = ui.available_width() >= crate::ui::theme::EXPANDED;
        let height = (ui.clip_rect().bottom() - ui.cursor().top() - if wide { 8. } else { 56. }).clamp(160., 850.);
        ui.horizontal_top(|ui| {
            let w = (ui.available_width() - if wide { 232. + ui.spacing().item_spacing.x } else { 0. }).max(80.);
            let (rect, resp) = ui.allocate_exact_size(vec2(w, height), Sense::drag());
            self.camera.interact(ui, &resp);
            draw(ui, t, rect, scene, self.camera, self.selected.as_deref());
            if wide {
                ui.vertical(|ui| {
                    ui.label(strong("Scene objects", t, 1.));
                    ScrollArea::vertical()
                        .id_salt("objects")
                        .max_height(rect.height() - 30.)
                        .show(ui, |ui| {
                            for obj in &scene.objects {
                                let on = self.selected.as_ref() == Some(&obj.name);
                                let label = if obj.bounds {
                                    format!("{} · bounds", obj.name)
                                } else {
                                    obj.name.clone()
                                };
                                if ui.add(Button::selectable(on, label).truncate()).clicked() {
                                    self.selected = (!on).then(|| obj.name.clone());
                                }
                            }
                        });
                });
            }
        });
        if !wide {
            ComboBox::from_id_salt("scene-object")
                .width(ui.available_width())
                .selected_text(self.selected.as_deref().unwrap_or("All scene objects"))
                .show_choices(ui, |ui| {
                    ui.selectable_value(&mut self.selected, None, "All scene objects");
                    for obj in &scene.objects {
                        ui.selectable_value(&mut self.selected, Some(obj.name.clone()), &obj.name);
                    }
                });
        }
        hint(
            ui,
            t,
            "Scroll to zoom  ·  Drag to orbit  ·  Shift-drag to pan  ·  Dense meshes use bounding boxes",
        );
    }
}
// A lightweight orthographic preview. Paint far faces first and shade by their normal.
fn draw(ui: &Ui, t: &Theme, rect: Rect, scene: &Scene, camera: Camera, selected: Option<&str>) {
    let p = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
    p.rect_filled(rect, t.r(), t.raised);
    let orbit = camera.orbit;
    let (sa, ca) = (orbit.x + 0.65).sin_cos();
    let (sb, cb) = (orbit.y + 0.55).sin_cos();
    let mut bounds = Rect::NOTHING;
    let mut faces = vec![];
    for obj in &scene.objects {
        let verts = obj
            .points
            .iter()
            .map(|&[x, y, z]| {
                let d = sa * x + ca * y;
                let pt = pos2(ca * x - sa * y, -sb * d - cb * z);
                bounds.extend_with(pt);
                (pt, cb * d - sb * z)
            })
            .collect::<Vec<_>>();
        for f in &obj.faces {
            if f.len() < 3 || f.iter().any(|&k| k >= verts.len()) {
                continue;
            }
            let depth = f.iter().map(|&k| verts[k].1).sum::<f32>() / f.len() as f32;
            let pts = f.iter().map(|&k| verts[k].0).collect::<Vec<_>>();
            let a = pts[1] - pts[0];
            let b = pts[2] - pts[0];
            let normal = (a.x * b.y - a.y * b.x).abs();
            let side = (a * (verts[f[2]].1 - verts[f[0]].1) - b * (verts[f[1]].1 - verts[f[0]].1))
                .length();
            let c = if selected == Some(obj.name.as_str()) {
                t.accent
            } else if let Some([r, g, b]) = obj.color {
                Color32::from_rgb(r, g, b)
            } else {
                t.muted
            };
            faces.push((
                depth,
                pts,
                theme::mix(
                    t.line,
                    c,
                    0.28 + 0.72 * normal / normal.hypot(side).max(1e-10),
                ),
            ));
        }
    }
    if faces.is_empty() {
        p.text(
            rect.center(),
            Align2::CENTER_CENTER,
            "No visible mesh faces",
            t.f(0.),
            t.muted,
        );
        return;
    }
    let scale = camera.scale(rect.size(), bounds);
    faces.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    for (_, mut pts, color) in faces {
        for pt in &mut pts {
            *pt = rect.center() + camera.pan * rect.size() + (*pt - bounds.center()) * scale;
        }
        p.add(Shape::convex_polygon(pts, color, Stroke::new(0.4, t.line)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn connection_reads_only_new_snapshots_and_cleans_up() {
        let mut link = Link::new().unwrap();
        let path = link.folder.clone();
        assert!(!link.command().contains("__TANDEM_FOLDER__"));
        fs::write(
            path.join("scene.json"),
            r#"{"scene":"Scene","file":"test","objects":[]}"#,
        )
        .unwrap();
        assert_eq!(link.poll().unwrap().unwrap().scene, "Scene");
        link.last = None;
        assert!(link.poll().unwrap().is_none());
        drop(link);
        assert!(!path.exists());
    }
}
