//! Opt-in, read-only preview sources. At most one outstanding request per watcher.
use super::*;
use anyhow::{Context as _, Result, bail, ensure};
use std::{
    io::{Read, Write},
    net::TcpStream,
    path::Path,
    process::{Command, Stdio},
    sync::mpsc,
};

#[derive(Clone)]
pub(super) enum Source {
    Mcp(u16),
    Folder(PathBuf),
    Blend(PathBuf),
    Job(std::sync::Arc<tempfile::TempDir>),
}
#[derive(PartialEq, Clone)]
struct FileVersion(PathBuf, SystemTime, u64);
enum FrameData {
    Mesh(Scene),
    Image(String, ColorImage),
}
type Update = Result<Option<(Option<FileVersion>, FrameData)>>;
#[derive(Default)]
pub(super) struct Watch {
    lifetime: std::sync::Arc<()>,
    source: Option<Source>,
    pending: Option<mpsc::Receiver<Update>>,
    last: Option<FileVersion>,
    next: Option<Instant>,
    frames: VecDeque<(usize, String, TextureHandle)>,
    seq: usize,
    selected: Option<usize>,
    error: String,
    port: u16,
}

fn preview(path: &Path) -> Result<ColorImage> {
    let file =
        crate::attachments::safe_open(path).context("Preview must be a regular image file")?;
    ensure!(
        file.metadata()?.len() <= 64 * 1024 * 1024,
        "Image exceeds 64 MiB"
    );
    let mut reader =
        image::ImageReader::new(std::io::BufReader::new(file)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    limits.max_image_width = Some(16384);
    limits.max_image_height = Some(16384);
    reader.limits(limits);
    let img = reader.decode()?;
    let small = if img.width().max(img.height()) > 1440 {
        img.thumbnail(1440, 1440)
    } else {
        img
    };
    let pixels = small.into_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied(
        [pixels.width() as usize, pixels.height() as usize],
        pixels.as_raw(),
    ))
}
fn viewport(port: u16) -> Result<FrameData> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("viewport.png");
    let mut socket=TcpStream::connect_timeout(&([127,0,0,1],port).into(),Duration::from_millis(750))
        .context("No Blender MCP connection. Start the add-on in the Blender window with a 3D view, or choose a headless source.")?;
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    let request = serde_json::json!({"type":"get_viewport_screenshot","params":{"max_size":1280,"filepath":path,"format":"png"}});
    socket.write_all(request.to_string().as_bytes())?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut buf = vec![];
    let reply = loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        ensure!(
            !remaining.is_zero(),
            "Blender is busy. Waiting for a viewport."
        );
        socket.set_read_timeout(Some(remaining))?;
        let mut chunk = [0u8; 4096];
        let n = socket.read(&mut chunk)?;
        ensure!(n > 0, "Blender closed the preview connection");
        buf.extend_from_slice(&chunk[..n]);
        ensure!(buf.len() < 65536, "Unexpected Blender response");
        match serde_json::from_slice::<serde_json::Value>(&buf) {
            Ok(v) => break v,
            Err(e) if e.is_eof() => continue,
            Err(e) => return Err(e.into()),
        }
    };
    if reply["status"] != "success" || reply["result"]["success"] != true {
        bail!(
            "{}",
            reply["result"]["error"]
                .as_str()
                .or_else(|| reply["message"].as_str())
                .unwrap_or("Could not capture the Blender viewport")
        );
    }
    Ok(FrameData::Image("Blender MCP".into(), preview(&path)?))
}
#[cfg(not(windows))]
fn blender_exe() -> Result<PathBuf> {
    util::which("blender").context("Install Blender and add it to PATH to inspect saved files")
}
#[cfg(windows)]
fn blender_exe() -> Result<PathBuf> {
    let root = PathBuf::from(
        std::env::var_os("ProgramFiles").context("Blender needs a Windows installation")?,
    )
    .join("Blender Foundation");
    fs::read_dir(root)?
        .flatten()
        .map(|d| d.path().join("blender.exe"))
        .filter(|p| p.is_file())
        .max()
        .context("Install Blender under Program Files to inspect saved files")
}
fn export_script(dir: &Path) -> Result<PathBuf> {
    let script = dir.join("preview.py");
    fs::write(
        &script,
        include_str!("bridge.py")
            .replace("__TANDEM_ONESHOT__", "True")
            .replace("__TANDEM_FOLDER__", &serde_json::to_string(dir)?),
    )?;
    Ok(script)
}
fn job() -> Result<Source> {
    let dir = tempfile::tempdir()?;
    export_script(dir.path())?;
    Ok(Source::Job(std::sync::Arc::new(dir)))
}
pub(super) fn read_scene(path: &Path) -> Result<Scene> {
    let file = crate::attachments::safe_open(path).context("Waiting for a mesh preview")?;
    ensure!(
        file.metadata()?.len() <= 8_000_000,
        "Mesh preview exceeds 8 MB"
    );
    Ok(serde_json::from_reader(std::io::BufReader::new(
        file.take(8_000_000),
    ))?)
}
fn saved(path: &Path, cancelled: impl Fn() -> bool) -> Result<Scene> {
    ensure!(
        path.extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("blend"))
            && path.is_absolute(),
        "Select a .blend file"
    );
    let temp = tempfile::tempdir()?;
    let script = export_script(temp.path())?;
    ensure!(!cancelled(), "Stopped");
    let mut cmd = Command::new(blender_exe()?);
    // Own process group so cancellation stops wrapper scripts and child processes too.
    util::own_group(&mut cmd);
    let child = util::quiet(&mut cmd)
        .args([
            "--background",
            "--factory-startup",
            "--disable-autoexec",
            "--threads",
            "1",
        ])
        .arg(path)
        .args(["--python-exit-code", "1", "--python"])
        .arg(script)
        .current_dir(temp.path())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let result = util::wait_cancellable(
        child,
        Instant::now() + Duration::from_secs(75),
        Some(8192),
        cancelled,
    )?;
    ensure!(
        result.status.success(),
        "Blender could not read the file. Waiting for a complete save."
    );
    read_scene(&temp.path().join("scene.json"))
}
fn version(path: PathBuf) -> Option<FileVersion> {
    let m = path.symlink_metadata().ok()?;
    if !m.is_file() || m.len() == 0 {
        return None;
    }
    Some(FileVersion(path, m.modified().ok()?, m.len()))
}
fn latest(dir: &Path) -> Result<FileVersion> {
    fs::read_dir(dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| {
                matches!(
                    x.to_ascii_lowercase().to_str(),
                    Some("png" | "jpg" | "jpeg" | "webp")
                )
            })
        })
        .filter_map(version)
        .max_by(|a, b| a.1.cmp(&b.1).then(a.0.cmp(&b.0)))
        .context("Waiting for a PNG, JPEG or WebP render in this folder")
}
fn poll(source: &Source, previous: Option<FileVersion>, cancelled: impl Fn() -> bool) -> Update {
    let current = match source {
        Source::Mcp(port) => return Ok(Some((None, viewport(*port)?))),
        Source::Folder(dir) => latest(dir)?,
        Source::Job(dir) => match version(dir.path().join("scene.json")) {
            Some(v) => v,
            None => return Ok(None),
        },
        Source::Blend(p) => version(p.clone()).context("Waiting for a saved Blender file")?,
    };
    if previous.as_ref() == Some(&current) {
        return Ok(None);
    }
    let path = &current.0;
    let data = if matches!(source, Source::Blend(_)) {
        std::thread::sleep(Duration::from_millis(450));
        ensure!(
            version(path.clone()).as_ref() == Some(&current),
            "File is still being written"
        );
        FrameData::Mesh(saved(path, cancelled)?)
    } else if matches!(source, Source::Job(_)) {
        FrameData::Mesh(read_scene(path)?)
    } else {
        FrameData::Image(
            path.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            preview(path)?,
        )
    };
    ensure!(
        version(path.clone()).as_ref() == Some(&current),
        "File changed while reading. Retrying."
    );
    Ok(Some((Some(current), data)))
}
impl Watch {
    pub(super) fn controls(&mut self, ui: &mut Ui, t: &Theme, cwd: &str) -> Option<Source> {
        if self.port == 0 {
            self.port = 9876;
        }
        let mut start = None;
        ui.horizontal_wrapped(|ui|{
            if primary(ui,t,"Watch MCP viewport").clicked(){start=Some(Source::Mcp(self.port));}
            ui.label(txt("Port",t,-1.,t.muted));
            ui.add(DragValue::new(&mut self.port).range(1..=65535));
            if plain(ui,t,"Watch .blend file").on_hover_text("Open a trusted file in a separate background Blender process after each save. Auto-run scripts are disabled.").clicked()
                && let Some(path)=rfd::FileDialog::new().set_directory(cwd).add_filter("Blender",&["blend"]).pick_file(){
                start=Some(Source::Blend(path));
            }
            if plain(ui,t,"Watch render folder").clicked() && let Some(dir)=rfd::FileDialog::new().set_directory(cwd).pick_folder(){
                start=Some(Source::Folder(dir));
            }
            if !matches!(self.source,Some(Source::Job(_))) && plain(ui,t,"Headless checkpoints").clicked(){
                match job(){Ok(src)=>start=Some(src),Err(e)=>self.error=e.to_string()}
            }
            if self.source.is_some() && plain(ui,t,"Stop watching").clicked(){*self=Self{port:self.port,..Default::default()};}
        });
        if self.source.is_none() && !self.error.is_empty() {
            ui.label(txt(&self.error, t, 0., t.warn));
        }
        if let Some(source) = &start {
            *self = Self {
                source: Some(source.clone()),
                port: self.port,
                ..Default::default()
            };
        }
        start
    }
    pub(super) fn active(&self) -> bool {
        self.source.is_some()
    }
    pub(super) fn show(&mut self, ui: &mut Ui, t: &Theme) -> Option<Scene> {
        let source = self.source.as_ref()?;
        ui.ctx().request_repaint_after(Duration::from_secs(1));
        let mut scene = None;
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(value) => Some(value),
                Err(mpsc::TryRecvError::Empty) => None,
                Err(_) => Some(Err(anyhow::anyhow!("Preview worker stopped"))),
            };
            if let Some(result) = result {
                self.pending = None;
                self.error.clear();
                match result {
                    Err(e) => self.error = e.to_string(),
                    Ok(None) => {}
                    Ok(Some((version, frame))) => {
                        self.last = version;
                        match frame {
                            FrameData::Mesh(s) => scene = Some(s),
                            FrameData::Image(name, img) => {
                                self.seq += 1;
                                let label = format!("{}  ·  {}", stamp(util::now()), name);
                                let tex =
                                    ui.ctx().load_texture(&label, img, TextureOptions::LINEAR);
                                self.frames.push_back((self.seq, label, tex));
                                if self.frames.len() > 6 {
                                    self.frames.pop_front();
                                }
                            }
                        }
                    }
                }
                self.next = Some(
                    Instant::now() + Duration::from_secs(if self.error.is_empty() { 2 } else { 6 }),
                );
            }
        }
        if self.pending.is_none() && self.next.is_none_or(|at| Instant::now() >= at) {
            let (tx, rx) = mpsc::channel();
            self.pending = Some(rx);
            let src = source.clone();
            let prev = self.last.clone();
            let ctx = ui.ctx().clone();
            let token = std::sync::Arc::downgrade(&self.lifetime);
            std::thread::spawn(move || {
                let _ = tx.send(poll(&src, prev, || token.strong_count() == 0));
                ctx.request_repaint();
            });
        }
        let name = match source {
            Source::Mcp(p) => {
                if plain(ui, t, "Copy agent instructions").clicked() {
                    ui.ctx().copy_text(format!(
                        "For this task, use the visible Blender instance connected to Blender MCP on 127.0.0.1:{p} so I can watch in Tandem. Verify the intended scene first and preserve unrelated work. Split modeling into short operations so the viewport can refresh between steps. Ask before switching to a headless process or another instance."
                    ));
                }
                format!(
                    "Local Blender MCP  ·  127.0.0.1:{p}  ·  Paste the instructions into the agent’s chat to request visible modeling."
                )
            }
            Source::Blend(path) => format!("Reload on save  ·  {}", path.display()),
            Source::Folder(dir) => format!("Latest render  ·  {}", dir.display()),
            Source::Job(dir) => {
                if primary(ui, t, "Copy agent instructions").clicked() {
                    let script =
                        serde_json::to_string(&dir.path().join("preview.py").to_string_lossy())
                            .unwrap();
                    ui.ctx().copy_text(format!("For this local Blender job, share mesh previews with Tandem. Run this inside Blender Python after each major modeling step, before rendering and before finishing. Keep preview failures separate from job errors.\nimport runpy, os\ntry:\n    if os.path.isfile({script}):\n        runpy.run_path({script})\nexcept Exception as preview_error:\n    print('Tandem preview:', preview_error)"));
                }
                if self.last.is_none() {
                    "Paste the instructions into the agent’s chat before it starts the script. Keep this chat open while waiting for checkpoints.".into()
                } else {
                    "Headless mesh checkpoints  ·  Latest change received".into()
                }
            }
        };
        hint(ui, t, name);
        if !self.error.is_empty() {
            ui.label(txt(&self.error, t, 0., t.warn));
        }
        if let Some((last, _, _)) = self.frames.back() {
            if !self.frames.iter().any(|f| Some(f.0) == self.selected) {
                self.selected = None;
            }
            ui.horizontal_wrapped(|ui| {
                ui.selectable_value(&mut self.selected, None, "Latest");
                for (n, _, _) in &self.frames {
                    ui.selectable_value(&mut self.selected, Some(*n), format!("#{n}"));
                }
            });
            let (_, label, tex) = self
                .frames
                .iter()
                .find(|f| f.0 == self.selected.unwrap_or(*last))
                .unwrap();
            let size = tex.size_vec2();
            let scale = (ui.available_width() / size.x).min(510. / size.y).min(1.);
            ui.add(Image::new((tex.id(), size * scale)).corner_radius(t.r()));
            hint(ui, t, label);
        } else if self.pending.is_some() && self.error.is_empty() && self.last.is_none() {
            ui.horizontal(|ui| {
                ui.spinner();
                hint(ui, t, "Reading preview…");
            });
        }
        scene
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_retries_partial_frames_and_tracks_overwrites() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let src = Source::Folder(dir.path().to_owned());
        let path = dir.path().join("frame.png");
        fs::write(&path, b"unfinished")?;
        assert!(poll(&src, None, || false).is_err());
        image::RgbImage::new(8, 8).save(&path)?;
        let (version, _) = poll(&src, None, || false)?.unwrap();
        assert!(poll(&src, version.clone(), || false)?.is_none());
        image::RgbImage::new(100, 100).save(&path)?;
        assert!(poll(&src, version, || false)?.is_some());
        Ok(())
    }
    #[test]
    fn mcp_requests_only_a_screenshot_and_reads_fragmented_json() -> Result<()> {
        let server = std::net::TcpListener::bind("127.0.0.1:0")?;
        let port = server.local_addr()?.port();
        let thread = std::thread::spawn(move || -> Result<()> {
            let (mut conn, _) = server.accept()?;
            conn.set_read_timeout(Some(Duration::from_secs(3)))?;
            let request = serde_json::Deserializer::from_reader(&conn)
                .into_iter::<serde_json::Value>()
                .next()
                .unwrap()?;
            assert_eq!(request["type"], "get_viewport_screenshot");
            image::RgbImage::new(8, 8).save(request["params"]["filepath"].as_str().unwrap())?;
            conn.write_all(br#"{"status":"success","#)?;
            std::thread::sleep(Duration::from_millis(20));
            conn.write_all(br#""result":{"success":true}}"#)?;
            Ok(())
        });
        let result = viewport(port);
        thread.join().unwrap()?;
        assert!(matches!(result?,FrameData::Image(_,img) if img.size==[8,8]));
        Ok(())
    }
    #[test]
    #[ignore = "requires a local Blender installation"]
    fn real_blender_checkpoint_then_reload() -> Result<()> {
        let source = job()?;
        let Source::Job(dir) = &source else {
            unreachable!()
        };
        let scene = dir.path().join("sample.blend");
        let script = dir.path().join("preview.py");
        let code = format!(
            "import bpy,runpy; runpy.run_path({0}); bpy.ops.mesh.primitive_cube_add(); runpy.run_path({0}); bpy.ops.wm.save_as_mainfile(filepath={1})",
            serde_json::to_string(&script)?,
            serde_json::to_string(&scene)?
        );
        let child = util::quiet(&mut Command::new(blender_exe()?))
            .args([
                "-b",
                "--factory-startup",
                "--disable-autoexec",
                "--python-exit-code",
                "1",
                "--python-expr",
                &code,
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let output = util::wait_with_deadline(child, Instant::now() + Duration::from_secs(60))?;
        ensure!(
            output.status.success(),
            "{} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        // The job owns the temporary directory containing both files.
        for src in [&source, &Source::Blend(scene)] {
            let Some((_, FrameData::Mesh(mesh))) = poll(src, None, || false)? else {
                bail!("No mesh")
            };
            assert_eq!(mesh.objects.len(), 2);
        }
        Ok(())
    }
    #[test]
    #[ignore = "requires installed Blender"]
    fn automatic_headless() {
        use crate::timelapse::{configure, dir};
        let chat = uuid::Uuid::new_v4().to_string();
        let mut cmd = Command::new(blender_exe().unwrap());
        configure(&mut cmd, &chat);
        let res = cmd
            .args([
                "--background",
                "--factory-startup",
                "--disable-autoexec",
                "--python-exit-code",
                "1",
                "--python-expr",
                "import bpy\nfor n in range(6): bpy.ops.mesh.primitive_cube_add(location=(n,0,0))",
            ])
            .output()
            .unwrap();
        assert!(res.status.success());
        let take = fs::read_dir(dir(&chat).join("recordings"))
            .unwrap()
            .next()
            .unwrap()
            .unwrap()
            .path();
        assert!(fs::read_dir(take).unwrap().count() >= 5);
    }
}
