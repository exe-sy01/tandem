use super::*;
#[path = "depth.rs"]
mod depth;
use std::{
    path::Path,
    sync::{Arc, mpsc},
};

#[derive(Default)]
pub(super) struct Player {
    surfaces: [depth::Surface; 2],
    reference: Option<Arc<Scene>>,
    root: Option<PathBuf>,
    manual: bool,
    paused: bool,
    selection: Option<PathBuf>,
    folder: PathBuf,
    takes: Vec<PathBuf>,
    frames: Vec<PathBuf>,
    full: bool,
    scan: Option<Instant>,
    index: usize,
    live: bool,
    playing: bool,
    speed: usize,
    next: Option<Instant>,
    frame: Option<(PathBuf, Arc<Scene>)>,
    before: Option<(usize, Arc<Scene>)>,
    pending: Option<mpsc::Receiver<(PathBuf, anyhow::Result<Scene>)>>,
    error: String,
    camera: Camera,
    focus: Option<String>,
}
fn list(root: &Path, dirs: bool) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Ok(entries) = fs::read_dir(root) {
        for e in entries.flatten() {
            let Ok(ty) = e.file_type() else { continue };
            let p = e.path();
            if (dirs && ty.is_dir())
                || (!dirs && ty.is_file() && p.extension().is_some_and(|v| v == "json"))
            {
                paths.push(p);
            }
        }
    }
    paths.sort();
    paths
}
fn title(path: &Path) -> String {
    let s = path.file_name().unwrap_or_default().to_string_lossy();
    s.rsplit_once('-').map_or(s.as_ref(), |v| v.0).to_string()
}
impl Player {
    fn refresh(&mut self, root: &Path) {
        self.scan = Some(Instant::now());
        self.paused = root.join("paused").exists();
        self.takes = list(&root.join("recordings"), true);
        if self
            .selection
            .as_ref()
            .is_some_and(|v| !self.takes.contains(v))
        {
            self.selection = None;
        }
        let folder = self
            .selection
            .as_ref()
            .or(self.takes.last())
            .cloned()
            .unwrap_or_default();
        if self.folder != folder {
            self.folder = folder;
            self.frame = None;
            self.reference = None;
            self.camera = Camera::default();
            self.focus = None;
            self.surfaces = Default::default();
            self.before = None;
            self.pending = None;
            self.playing = false;
            self.live = true;
            self.next = None;
            self.error.clear();
        }
        if self.folder.as_os_str().is_empty() {
            self.frames.clear();
            return;
        }
        self.full = self.folder.join("full").exists();
        self.frames = list(&self.folder, false);
        let end = self.frames.len().saturating_sub(1);
        self.index = if self.live { end } else { self.index.min(end) };
    }
    fn load(&mut self, ui: &Ui) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok((path, result)) => {
                    self.pending = None;
                    match result {
                        Ok(scene) => {
                            self.frame = Some((path, Arc::new(scene)));
                            self.error.clear();
                        }
                        Err(e) => self.error = e.to_string(),
                    }
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => {
                    self.pending = None;
                    self.error = "Preview worker stopped".into();
                }
            }
        }
        let path = &self.frames[self.index];
        if self.frame.as_ref().is_some_and(|v| v.0 == *path) || !self.error.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ui.ctx().clone();
        let path = path.clone();
        std::thread::spawn(move || {
            let scene = watch::read_scene(&path);
            let _ = tx.send((path, scene));
            ctx.request_repaint();
        });
    }
    fn stop(&mut self) {
        self.playing = false;
        self.live = false;
        self.next = None;
        self.error.clear();
        if self.selection.is_none() {
            self.selection = Some(self.folder.clone());
        }
    }
    pub(super) fn show(&mut self, ui: &mut Ui, t: &Theme, chat: &str) -> bool {
        let root = self
            .root
            .get_or_insert_with(|| {
                #[cfg(feature = "harness")]
                if util::design_preview()
                    && let Some(path) = hook("TANDEM_REPLAY")
                {
                    return PathBuf::from(path);
                }
                crate::timelapse::dir(chat)
            })
            .clone();
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        if self
            .scan
            .is_none_or(|v| v.elapsed() >= Duration::from_secs(1))
        {
            self.refresh(&root);
        }
        ui.horizontal_wrapped(|ui| {
            ui.label(strong("Timelapse", t, 1.));
            if plain(
                ui,
                t,
                if self.paused {
                    "Enable recording"
                } else {
                    "Pause recording"
                },
            )
            .clicked()
            {
                let marker = root.join("paused");
                let result = if self.paused {
                    fs::remove_file(marker)
                } else {
                    fs::create_dir_all(&root).and_then(|_| fs::write(marker, []))
                };
                if let Err(e) = result {
                    self.error = e.to_string();
                }
                self.scan = None;
            }
            if !self.takes.is_empty() {
                if plain(ui, t, "Recordings folder").clicked() {
                    let _ = open::that(root.join("recordings"));
                }
                ui.selectable_value(&mut self.manual, false, "Playback");
                ui.selectable_value(&mut self.manual, true, "Watch source");
                if !self.manual {
                    hint(
                        ui,
                        t,
                        "Scroll to zoom  ·  Drag to orbit  ·  Shift-drag to pan",
                    );
                }
            }
        });
        if self.paused {
            hint(ui, t, "Automatic recording paused for this chat.");
        }
        if self.takes.is_empty() {
            hint(
                ui,
                t,
                "New Blender jobs launched by agents record here automatically. Existing MCP windows need the agent’s recording helper.",
            );
        }
        if self.full {
            hint(
                ui,
                t,
                "Recording limit reached. Move old recordings out of the folder to free space for new jobs.",
            );
        }
        if !self.error.is_empty() {
            ui.label(txt(&self.error, t, 0., t.warn));
            if plain(ui, t, "Retry").clicked() {
                self.error.clear();
            }
        }
        if self.manual || self.takes.is_empty() {
            return false;
        }
        let old = self.selection.clone();
        ComboBox::from_id_salt("take")
            .selected_text(
                self.selection
                    .as_deref()
                    .map(title)
                    .unwrap_or_else(|| format!("Latest  ·  {}", title(&self.folder))),
            )
            .show_choices(ui, |ui| {
                ui.selectable_value(&mut self.selection, None, "Follow latest job");
                for path in self.takes.iter().rev() {
                    ui.selectable_value(&mut self.selection, Some(path.clone()), title(path));
                }
            });
        if old != self.selection {
            self.refresh(&root);
        }
        if self.frames.is_empty() {
            hint(ui, t, "Waiting for mesh updates…");
            return true;
        }
        let end = self.frames.len() - 1;
        let speeds = [1., 0.25, 0.5, 2., 4., 8., 16.];
        ui.horizontal_wrapped(|ui| {
            if primary(
                ui,
                t,
                if self.playing {
                    "Pause"
                } else if self.index == end {
                    "Replay"
                } else {
                    "Play"
                },
            )
            .clicked()
            {
                let start = !self.playing;
                self.stop();
                if start && self.index == end {
                    self.index = 0;
                }
                self.playing = start;
            }
            if plain(ui, t, "Previous").clicked() {
                self.stop();
                self.index = self.index.saturating_sub(1);
            }
            if plain(ui, t, "Next").clicked() {
                self.stop();
                self.index = (self.index + 1).min(end);
            }
            if plain(ui, t, "Live").clicked() {
                self.stop();
                self.live = true;
                self.index = end;
                self.selection = None;
                self.scan = None;
            }
            ComboBox::from_id_salt("speed")
                .selected_text(format!("{}×", speeds[self.speed]))
                .show_choices(ui, |ui| {
                    for (i, s) in speeds.iter().enumerate() {
                        if ui
                            .selectable_value(&mut self.speed, i, format!("{s}×"))
                            .changed()
                        {
                            self.next = None;
                        }
                    }
                });
            ui.label(format!("{} / {}", self.index + 1, end + 1));
        });
        ui.scope(|ui| {
            ui.spacing_mut().slider_width = (ui.available_width() - 12.).max(80.);
            if ui
                .add(Slider::new(&mut self.index, 0..=end).show_value(false))
                .changed()
            {
                self.stop();
            }
        });
        self.load(ui);
        let Some((path, scene)) = &self.frame else {
            return true;
        };
        let loaded = *path == self.frames[self.index];
        if loaded && self.index == end && self.focus.is_none() && !scene.objects.is_empty() {
            self.reference = Some(scene.clone());
        }
        if self.playing && loaded {
            let now = Instant::now();
            let due = *self
                .next
                .get_or_insert_with(|| now + Duration::from_secs_f64(0.5 / speeds[self.speed]));
            if now >= due {
                if self.index < end {
                    self.index += 1;
                } else {
                    self.playing = false;
                }
                self.next = None;
                ui.ctx().request_repaint();
            } else {
                ui.ctx().request_repaint_after(due - now);
            }
        }
        ui.horizontal_wrapped(|ui| {
            if plain(
                ui,
                t,
                if self.before.is_some() {
                    "End comparison"
                } else {
                    "Pin for comparison"
                },
            )
            .clicked()
                && loaded
            {
                self.before = if self.before.is_some() {
                    None
                } else {
                    Some((self.index, scene.clone()))
                };
            }
            if self.camera.controls(ui, t) {
                self.reference = Some(scene.clone());
                self.focus = None;
            }
            ComboBox::from_id_salt("focus mesh")
                .width(125.)
                .selected_text(self.focus.as_deref().unwrap_or("Frame object"))
                .show_choices(ui, |ui| {
                    for obj in &scene.objects {
                        if ui
                            .selectable_label(self.focus.as_ref() == Some(&obj.name), &obj.name)
                            .clicked()
                        {
                            self.reference = Some(scene.clone());
                            self.focus = Some(obj.name.clone());
                            self.camera.fit();
                        }
                    }
                });
            hint(
                ui,
                t,
                format!("{}  ·  {} meshes", scene.file, scene.objects.len()),
            );
        });
        let height = (ui.clip_rect().bottom() - ui.cursor().top() - 8.).clamp(210., 850.);
        ui.horizontal(|ui| {
            let width = if self.before.is_some() {
                (ui.available_width() - ui.spacing().item_spacing.x) * 0.5
            } else {
                ui.available_width()
            };
            let mut panel = |ui: &mut Ui, mesh: &Arc<Scene>, label: String, slot: usize| {
                let (rect, r) = ui.allocate_exact_size(vec2(width, height), Sense::drag());
                self.camera.interact(ui, &r);
                self.surfaces[slot].draw(
                    ui,
                    t,
                    rect,
                    mesh,
                    self.camera,
                    self.focus.as_deref(),
                    self.reference.as_deref().unwrap_or(mesh),
                );
                ui.painter().text(
                    rect.min + vec2(10., 8.),
                    Align2::LEFT_TOP,
                    label,
                    t.b(0.),
                    t.accent,
                );
            };
            if let Some((i, before)) = &self.before {
                panel(ui, before, format!("Pinned  ·  {}", i + 1), 1);
            }
            panel(
                ui,
                scene,
                if self.live {
                    "Latest".into()
                } else {
                    "Playback".into()
                },
                0,
            );
        });
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_stays_on_selected_job_until_live_is_requested() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();
        let job = root.join("recordings/001");
        fs::create_dir_all(&job).unwrap();
        for f in ["000002.json", "pending", "000001.json"] {
            fs::write(job.join(f), "{}").unwrap();
        }
        let mut player = Player::default();
        player.refresh(root);
        assert_eq!(player.index, 1);
        assert!(player.frames[0].ends_with("000001.json"));
        player.stop();
        player.index = 0;
        let newer = root.join("recordings/002");
        fs::create_dir(&newer).unwrap();
        fs::write(newer.join("000001.json"), "{}").unwrap();
        player.refresh(root);
        assert_eq!(player.folder, job);
        assert_eq!(player.index, 0);
        player.selection = None;
        player.refresh(root);
        assert_eq!(player.folder, newer);
        assert!(player.live);
    }
}
