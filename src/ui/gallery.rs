use super::*;
#[path = "collect.rs"]
mod collect;
pub(super) use collect::supported;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
};

pub(super) fn request(ctx: &Context, file: Option<PathBuf>) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("open-local-media"), file));
    ctx.request_repaint();
}

fn decode(path: &Path) -> anyhow::Result<ColorImage> {
    use std::io::Read;
    let Some(file) = crate::attachments::safe_open(path) else {
        if path.is_symlink() || path.exists() {
            anyhow::bail!("Secure preview isn't available for this file (symbolic or hard link). Use Open externally instead.");
        }
        anyhow::bail!("This image is missing or unavailable.");
    };
    anyhow::ensure!(
        file.metadata()?.len() <= 128 * 1024 * 1024,
        "Image exceeds 128 MiB"
    );
    if path
        .extension()
        .is_some_and(|v| v.eq_ignore_ascii_case("svg"))
    {
        let mut data = vec![];
        file.take(8_000_001).read_to_end(&mut data)?;
        anyhow::ensure!(data.len() <= 8_000_000, "SVG exceeds 8 MB");
        return crate::svg::render(&data, 2400.).map_err(anyhow::Error::msg);
    }
    let mut r = image::ImageReader::new(std::io::BufReader::new(file)).with_guessed_format()?;
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(320 * 1024 * 1024);
    limits.max_image_width = Some(32768);
    limits.max_image_height = Some(32768);
    r.limits(limits);
    let mut decoder = r.into_decoder()?;
    use image::ImageDecoder;
    let orientation = decoder.orientation()?;
    let mut img = image::DynamicImage::from_decoder(decoder)?;
    img.apply_orientation(orientation);
    if img.width().max(img.height()) > 4096 {
        img = img.thumbnail(4096, 4096);
    }
    let pixels = img.into_rgba8();
    Ok(ColorImage::from_rgba_unmultiplied(
        [pixels.width() as usize, pixels.height() as usize],
        pixels.as_raw(),
    ))
}
enum View {
    Empty,
    Loading(mpsc::Receiver<anyhow::Result<ColorImage>>),
    Photo(TextureHandle),
    Player(Box<super::player::Player>),
    Error(String),
}
struct Window {
    session: String,
    files: collect::List,
    index: usize,
    view: View,
    zoom: f32,
    offset: Vec2,
    all: bool,
}
impl Window {
    fn select(&mut self, ctx: &Context, chrome: &str, index: usize) {
        self.index = index;
        self.zoom = 1.;
        self.offset = Vec2::ZERO;
        self.view = View::Empty;
        let Some(path) = self.files.paths.get(index).cloned() else {
            return;
        };
        if collect::image(&path) {
            let (tx, rx) = mpsc::channel();
            let ctx = ctx.clone();
            self.view = View::Loading(rx);
            std::thread::spawn(move || {
                let _ = tx.send(decode(&path));
                ctx.request_repaint();
            });
        } else {
            self.view = match super::player::Player::new(ctx, chrome, &path) {
                Ok(p) => View::Player(Box::new(p)),
                Err(e) => View::Error(e),
            };
        }
    }
    fn draw(&mut self, ui: &mut Ui, t: &Theme) {
        if let View::Loading(rx) = &self.view {
            match rx.try_recv() {
                Ok(Ok(img)) => {
                    self.view = View::Photo(ui.ctx().load_texture(
                        "media photo",
                        img,
                        TextureOptions::LINEAR,
                    ))
                }
                Ok(Err(e)) => self.view = View::Error(e.to_string()),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.view = View::Error("Image decoder stopped".into())
                }
                _ => {}
            }
        }
        match &mut self.view {
            View::Empty => {
                ui.centered_and_justified(|ui|ui.label("No images or videos in this chat yet. Open a local file to preview it here."));
            }
            View::Loading(_) => {
                ui.spinner();
            }
            View::Error(error) => {
                ui.label(txt(error.as_str(), t, 0., t.warn));
                if let Some(path) = self.files.paths.get(self.index)
                    && plain(ui, t, "Open externally").on_hover_text("Open with the operating system's default application.").clicked()
                {
                    let _ = open::that_detached(path);
                }
            }
            View::Player(p) => p.show(ui, t),
            View::Photo(tex) => {
                let (rect, r) = ui.allocate_exact_size(
                    ui.available_size().max(Vec2::splat(1.)),
                    Sense::click_and_drag(),
                );
                if r.dragged() {
                    self.offset += r.drag_delta();
                }
                if r.double_clicked() {
                    self.zoom = 1.;
                    self.offset = Vec2::ZERO;
                }
                if r.hovered()
                    && let Some(pos) = r.hover_pos()
                {
                    let wheel = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
                    let next = (self.zoom * (wheel / 150.).exp2()).clamp(0.1, 64.);
                    let v = pos - rect.center();
                    self.offset = v - (v - self.offset) * (next / self.zoom);
                    self.zoom = next;
                }
                let size = tex.size_vec2();
                let scale = (rect.width() / size.x).min(rect.height() / size.y) * self.zoom;
                let paint = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                paint.rect_filled(rect, t.r(), t.bg);
                paint.image(
                    tex.id(),
                    Rect::from_center_size(rect.center() + self.offset, size * scale),
                    Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                    Color32::WHITE,
                );
            }
        }
    }
}
#[derive(Default)]
pub(super) struct Gallery {
    window: Option<Window>,
    job: Option<mpsc::Receiver<(PathBuf, Result<String, String>)>>,
    result: Option<(PathBuf, String)>,
}
impl Gallery {
    pub fn active(&self) -> bool {
        self.window.is_some()
    }
    fn export(&mut self, ctx: &Context, e: &Engine, i: usize, all: bool) {
        let Some(folder) = rfd::FileDialog::new()
            .set_title("Choose where to create the Tandem Images folder")
            .pick_folder()
        else {
            return;
        };
        let folder = folder.join("Tandem Images");
        let mut list = collect::List::default();
        let mut loaded = std::collections::HashSet::new();
        for s in &e.sessions {
            if all || s.id == e.sessions[i].id {
                if s.loaded {
                    loaded.insert(s.id.clone());
                }
                list.add_chat(s);
            }
        }
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        self.result = None;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = (|| -> anyhow::Result<String> {
                if all {
                    list.add_saved(&util::data_dir().join("tandem.db"), &loaded)?;
                }
                collect::organise(list.paths, &folder)
            })()
            .map_err(|e| e.to_string());
            let _ = tx.send((folder, result));
            ctx.request_repaint();
        });
    }
    pub fn show(&mut self, ctx: &Context, t: &Theme, e: &mut Engine, si: Option<usize>) {
        if let Some(rx) = &self.job {
            match rx.try_recv() {
                Ok((folder, result)) => {
                    self.job = None;
                    match result {
                        Ok(msg) => {
                            e.toast(msg.clone(), false);
                            self.result = Some((folder, msg));
                        }
                        Err(msg) => e.toast(msg, true),
                    }
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.job = None;
                    e.toast("Image copying stopped", true);
                }
                _ => {}
            }
        }
        let request =
            ctx.data_mut(|d| d.remove_temp::<Option<PathBuf>>(Id::unique("open-local-media")));
        let Some(i) = si else {
            self.window = None;
            return;
        };
        let s = &e.sessions[i];
        if self.window.as_ref().is_some_and(|w| w.session != s.id) {
            self.window = None;
        }
        if let Some(file) = request {
            let mut files = collect::List::default();
            files.add_chat(s);
            if let Some(path) = &file {
                files.push(path.clone());
            }
            let index = file
                .and_then(|p| files.paths.iter().position(|v| v == &p))
                .unwrap_or_else(|| files.paths.len().saturating_sub(1));
            let mut w = Window {
                session: s.id.clone(),
                files,
                index,
                view: View::Empty,
                zoom: 1.,
                offset: Vec2::ZERO,
                all: false,
            };
            w.select(ctx, &e.set.chrome_path, index);
            self.window = Some(w);
        }
        let Some(w) = &mut self.window else {
            return;
        };
        let mut close = false;
        let mut export = None;
        let response=Modal::new(Id::unique("tandem-media")).frame(Frame::window(&ctx.global_style())).show(ctx,|ui|{
            let size=(ctx.content_rect().size()-vec2(64.,76.)).max(vec2(220.,190.));
            ui.set_width(size.x);ui.set_height(size.y);
            let count=w.files.paths.len();
            ui.horizontal_wrapped(|ui|{
                close=icon(ui,t,ic::X,"Close media (Esc)").clicked();
                ui.label(strong("Media",t,2.));
                if count>1{
                    if plain(ui,t,"Previous").clicked()||ui.input(|i|i.key_pressed(Key::ArrowLeft)){
                        w.select(ctx,&e.set.chrome_path,(w.index+count-1)%count);
                    }
                    ui.label(format!("{} / {count}",w.index+1));
                    if plain(ui,t,"Next").clicked()||ui.input(|i|i.key_pressed(Key::ArrowRight)){
                        w.select(ctx,&e.set.chrome_path,(w.index+1)%count);
                    }
                }
                if plain(ui,t,"Open file").clicked()&&let Some(p)=rfd::FileDialog::new().set_directory(&s.cwd)
                    .add_filter("Local media",&[&["png","jpg","jpeg","gif","webp","bmp","svg"][..],crate::media::EXTS].concat()).pick_file(){
                    w.files.push(p.clone());
                    if let Some(index)=w.files.paths.iter().position(|v|*v==p){w.select(ctx,&e.set.chrome_path,index);}
                }
                ui.separator();
                ComboBox::from_id_salt("copy scope").selected_text(if w.all{"All chats"}else{"This chat"}).show_choices(ui,|ui|{
                    ui.selectable_value(&mut w.all,false,"This chat");
                    ui.selectable_value(&mut w.all,true,"All chats");
                });
                if self.job.is_some(){ui.spinner();ui.label("Copying images…");}
                else if primary(ui,t,"Organise images").on_hover_text("Copy attached images and image artifacts into one Tandem Images folder. Originals stay in place.").clicked(){export=Some(w.all);}
                if let Some((folder,msg))=&self.result{
                    ui.label(txt(msg,t,-1.,t.muted));
                    if plain(ui,t,"Open folder").on_hover_text(msg).clicked(){let _=open::that_detached(folder);}
                }
            });
            ui.separator();
            if let Some(path)=w.files.paths.get(w.index).cloned(){
                ui.horizontal_wrapped(|ui|{
                    if icon(ui,t,ic::ARROW_CLOCKWISE,"Reload local file").clicked(){w.select(ctx,&e.set.chrome_path,w.index);}
                    if icon(ui,t,ic::FOLDER_OPEN,"Show containing folder").clicked()&&let Some(dir)=path.parent(){let _=open::that_detached(dir);}
                    if icon(ui,t,ic::ARROW_SQUARE_OUT,"Open externally in the default application").clicked(){let _=open::that_detached(&path);}
                    if icon(ui,t,ic::DOWNLOAD_SIMPLE,"Save a local copy").clicked()&&let Some(dest)=rfd::FileDialog::new().set_file_name(util::base_name(&path.to_string_lossy())).save_file(){
                        if dest.exists() && dest.canonicalize().ok()==path.canonicalize().ok(){return;}
                        if let Err(e)=fs::copy(&path,dest){w.view=View::Error(e.to_string());}
                    }
                    if matches!(w.view,View::Photo(_)){
                        if plain(ui,t,"Fit").clicked(){w.zoom=1.;w.offset=Vec2::ZERO;}
                        ui.label(txt("Scroll to zoom  ·  Drag to pan",t,-1.,t.muted));
                    }
                    ui.add(Label::new(path.file_name().unwrap_or_default().to_string_lossy().as_ref()).truncate()).on_hover_text(path.display().to_string());
                });
            }
            ui.add_space(4.);w.draw(ui,t);
        });
        if let Some(all) = export {
            self.export(ctx, e, i, all);
        }
        if close || response.should_close() {
            self.window = None;
        }
    }
}
