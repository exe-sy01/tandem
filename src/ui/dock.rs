//! Right-hand panels: files, changes and the browser.
use super::theme::{Theme, mix};
use super::widgets::*;
use crate::browser::Cmd;
use crate::engine::Engine;
use crate::model::*;
use crate::util;
use egui::*;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

// ---- diff ----

struct DiffRow<'a> {
    text: &'a str,
    mark: Option<char>,
    nums: (usize, usize),
}

// Keep fixed-height row virtualization. A continuation borrows its source
// line's colour, but only the first visual row advances the hunk counters.
fn diff_rows(diff: &str, width: Option<f32>, mut advance: impl FnMut(char) -> f32) -> Vec<DiffRow<'_>> {
    let mut rows = Vec::new();
    let (mut a, mut b) = (0usize, 0usize);
    for line in diff.lines() {
        let mark = line.chars().next();
        let mut nums = if let Some(r) = line.strip_prefix("@@") {
            let g = |c: char| r.split(c).nth(1).and_then(|x| x.split([',', ' ']).next()).and_then(|x| x.parse().ok()).unwrap_or(1);
            a = g('-');
            b = g('+');
            (0, 0)
        } else {
            let old = mark != Some('+');
            let new = mark != Some('-');
            let nums = (if old { a } else { 0 }, if new { b } else { 0 });
            if old { a = a.saturating_add(1); }
            if new { b = b.saturating_add(1); }
            nums
        };
        let mut start = 0;
        if let Some(limit) = width {
            let mut x = 0.;
            for (i, c) in line.char_indices() {
                let w = advance(c);
                if i > start && x + w > limit {
                    rows.push(DiffRow { text: &line[start..i], mark, nums });
                    nums = (0, 0);
                    start = i;
                    x = 0.;
                }
                x += w;
            }
        }
        rows.push(DiffRow { text: &line[start..], mark, nums });
    }
    rows
}

pub fn diff_view(ui: &mut Ui, t: &Theme, diff: &str, salt: &str, max_h: f32) {
    show_diff(ui, t, diff, salt, max_h, true);
}

fn show_diff(ui: &mut Ui, t: &Theme, diff: &str, salt: &str, max_h: f32, wrap: bool) {
    Frame::new().fill(t.panel).stroke(Stroke::new(1.0, t.line)).corner_radius(t.r_small()).inner_margin(Margin::symmetric(0, 4)).show(ui, |ui| {
        let font = FontId::new(t.code_size - 0.5, FontFamily::Monospace);
        let rh = ui.fonts_mut(|f| f.row_height(&font)) + 2.0;
        let w = ui.available_width();
        ui.spacing_mut().item_spacing.y = 0.0;
        let gutter = if wrap && w < 220. { 6. } else { 76. };
        let expanded = (wrap && diff.contains('\t')).then(|| diff.replace('\t', "    "));
        let rows = ui.fonts_mut(|f| {
            let mut ascii = [None; 128];
            diff_rows(expanded.as_deref().unwrap_or(diff), wrap.then_some(w - gutter - 14.), |c| {
                if c.is_ascii() {
                    *ascii[c as usize].get_or_insert_with(|| f.glyph_width(&font, c))
                } else {
                    f.glyph_width(&font, c)
                }
            })
        });
        let (area, width) = if wrap {
            (ScrollArea::vertical(), w)
        } else {
            let cw = ui.fonts_mut(|f| f.glyph_width(&font, '0'));
            let longest = rows.iter().map(|r| r.text.chars().count()).max().unwrap_or(0).min(400) as f32 * cw + 90.0;
            (ScrollArea::both(), longest.max(w))
        };
        area.id_salt(("diff", salt)).max_height(max_h).auto_shrink([false, true]).show_rows(ui, rh, rows.len(), |ui, range| {
            for i in range {
                let (rect, _) = ui.allocate_exact_size(vec2(width, rh), Sense::hover());
                let row = &rows[i];
                let (bg, col) = match row.mark {
                    Some('+') => (mix(t.panel, t.good, 0.14), t.text),
                    Some('-') => (mix(t.panel, t.bad, 0.14), t.text),
                    Some('@') => (t.raised, t.muted),
                    _ => (Color32::TRANSPARENT, t.muted),
                };
                let p = ui.painter();
                p.rect_filled(rect, 0.0, bg);
                let (x, y) = row.nums;
                let nf = FontId::new(t.code_size - 2.0, FontFamily::Monospace);
                for (n, dx) in [(x, 34.0), (y, 66.0)] {
                    if n > 0 && dx < gutter {
                        p.text(pos2(rect.left() + dx, rect.center().y), Align2::RIGHT_CENTER, n, nf.clone(), t.muted.gamma_multiply(0.7));
                    }
                }
                let text = if wrap { row.text.to_owned() } else { row.text.replace('\t', "    ").chars().take(400).collect() };
                p.text(pos2(rect.left() + gutter, rect.center().y), Align2::LEFT_CENTER, text, font.clone(), col);
            }
        });
    });
}

// ---- files ----

struct Directory {
    read_at: Instant,
    entries: Arc<[(PathBuf, String, bool)]>,
    error: Option<String>,
}

type SearchSlot = Arc<Mutex<Option<Vec<PathBuf>>>>;

#[derive(Default)]
pub struct Files {
    root: String,
    cache: HashMap<PathBuf, Directory>,
    open: HashSet<PathBuf>,
    pub file: Option<OpenFile>,
    pub(super) player: Option<super::player::Player>,
    filter: String,
    found: Arc<[PathBuf]>,
    search_after: Option<Instant>,
    searching: Option<SearchSlot>,
}
pub struct OpenFile {
    pub path: PathBuf,
    text: String,
    saved: String,
    note: String,
    mtime: Option<std::time::SystemTime>,
    checked: Instant,
}

impl Files {
    fn set_root(&mut self, cwd: &str) {
        if self.root != cwd {
            self.root = cwd.into();
            self.player=None;
            self.cache.clear();
            self.open.clear();
            self.filter.clear();
            self.reset_search();
            if self.file.as_ref().is_none_or(|f| f.text == f.saved) {
                self.file = None;
            }
        }
    }

    fn reset_search(&mut self) {
        self.searching = None;
        self.found = Arc::default();
        self.search_after = (self.filter.len() > 1).then(|| Instant::now() + Duration::from_millis(130));
    }

    /// Give each query its own result slot. Changing project or typing again drops
    /// the slot, so an older walk stops and can never publish stale matches.
    fn search(&mut self, ctx: &Context) {
        if let Some(at) = self.search_after {
            if at > Instant::now() {
                ctx.request_repaint_after(at.saturating_duration_since(Instant::now()));
                return;
            }
            self.search_after = None;
            let slot = Arc::downgrade(self.searching.insert(Arc::default()));
            let (cwd, query, ctx) = (self.root.clone(), self.filter.to_lowercase(), ctx.clone());
            std::thread::spawn(move || {
                let paths = ignore::WalkBuilder::new(cwd)
                    .max_depth(Some(12))
                    .build()
                    .take_while(|_| slot.strong_count() != 0)
                    .flatten()
                    .take(30_000)
                    .filter(|x| x.file_type().is_some_and(|f| f.is_file()) && x.file_name().to_string_lossy().to_lowercase().contains(&query))
                    .take(100)
                    .map(|x| x.into_path())
                    .collect();
                if let Some(slot) = slot.upgrade() {
                    *slot.lock().unwrap() = Some(paths);
                    ctx.request_repaint();
                }
            });
        }
        if let Some(paths) = self.searching.as_ref().and_then(|slot| slot.lock().unwrap().take()) {
            self.found = paths.into();
            self.searching = None;
        }
    }

    pub fn open_path(&mut self, cwd: &str, p: &str) {
        if !cwd.is_empty() { self.set_root(cwd); }
        let p = p.trim().trim_start_matches("file:///");
        // "src/a.rs:12" is a place in a file.
        let p = match p.rsplit_once(':') {
            Some((h, n)) if h.len() > 1 && n.chars().all(|c| c.is_ascii_digit()) => h,
            _ => p,
        };
        let path = if Path::new(p).is_absolute() { PathBuf::from(p) } else { Path::new(cwd).join(p) };
        if let Some(f) = self.file.as_mut().filter(|f| f.text != f.saved) {
            if f.path != path { f.note = "Save or discard your edits first".into(); }
            return;
        }
        self.player=None;
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let (text, note) = match std::fs::metadata(&path) {
            Err(e) => (String::new(), format!("Could not open this file: {e}")),
            Ok(_) if crate::media::mime(&path).is_some() => (String::new(),String::new()),
            Ok(m) if m.len() > 1_500_000 => (String::new(), format!("Too large to show here ({} KB)", m.len() / 1024)),
            Ok(_) => match std::fs::read(&path).map(String::from_utf8) {
                Ok(Ok(t)) => (t, String::new()),
                Ok(Err(_)) => (String::new(), "This is not a text file".into()),
                Err(e) => (String::new(), e.to_string()),
            },
        };
        self.file = Some(OpenFile { path, saved: text.clone(), text, note, mtime, checked: Instant::now() });
    }

    pub fn show(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let cwd = e.sessions[si].cwd.clone();
        self.set_root(&cwd);
        if self.file.is_some() {
            self.viewer(ui, t, e, si);
            return;
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if e.sessions[si].cfg.game_development && !e.sessions[si].cfg.talk &&
                    plain(ui,t,"▶ Media").on_hover_text("Open audio or video in Tandem").clicked()
                    && let Some(path)=rfd::FileDialog::new().set_directory(&cwd).add_filter("Audio and video",crate::media::EXTS).pick_file() {
                    self.open_path(&cwd,&path.to_string_lossy());
                }
                if icon(ui, t, ic::FOLDER_OPEN, if cfg!(windows) { "Open in Explorer" } else { "Open in file manager" }).clicked() {
                    let _ = open::that(&cwd);
                }
                if icon(ui, t, ic::ARROW_CLOCKWISE, "Refresh files").clicked() {
                    self.cache.clear();
                    self.reset_search();
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(strong(util::place(&cwd), t, 0.)).truncate()).on_hover_text(&cwd);
                });
            });
        });
        ui.horizontal(|ui| {
            let clear = !self.filter.is_empty();
            let w = ui.available_width() - if clear { 28. + ui.spacing().item_spacing.x } else { 0. };
            let edit = ui.add(TextEdit::singleline(&mut self.filter).hint_text("Find a file").desired_width(w.max(40.)));
            if edit.changed() { self.reset_search(); }
            if clear && icon(ui, t, ic::X, "Clear search").clicked() {
                self.filter.clear();
                self.reset_search();
                edit.request_focus();
            }
        });
        self.search(ui.ctx());
        ui.add_space(4.0);
        ScrollArea::vertical().id_salt(("tree", &cwd, self.filter.len() > 1)).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if self.filter.len() > 1 {
                let found = self.found.clone();
                if self.search_after.is_some() || self.searching.is_some() {
                    ui.label(txt("Searching…", t, -1., t.muted));
                    return;
                }
                if found.is_empty() {
                    empty(ui, t, ic::MAGNIFYING_GLASS, "No matching files", "Ignored files are not searched");
                }
                for p in found.iter() {
                    self.entry(ui, t, e, si, p, &util::rel(&p.to_string_lossy(), &cwd), false, 0);
                }
            } else {
                if self.filter.len() == 1 { ui.label(txt("Type another character to search", t, -1., t.muted)); }
                self.dir(ui, t, e, si, Path::new(&cwd), 0);
            }
        });
    }

    fn dir(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, d: &Path, depth: usize) {
        let stale = self.cache.get(d).is_none_or(|c| c.read_at.elapsed() >= Duration::from_secs(3));
        if stale {
            let entries = std::fs::read_dir(d);
            let error = entries.as_ref().err().map(ToString::to_string);
            let mut v: Vec<_> = entries
                .into_iter()
                .flatten()
                .flatten()
                .map(|x| (x.path(), x.file_name().to_string_lossy().to_string(), x.file_type().is_ok_and(|f| f.is_dir())))
                .filter(|x| x.1 != ".git")
                .collect();
            v.sort_by_cached_key(|x| (!x.2, x.1.to_lowercase()));
            v.truncate(1500);
            self.cache.insert(d.into(), Directory { read_at: Instant::now(), entries: v.into(), error });
            ui.ctx().request_repaint_after_secs(3.2);
        }
        let directory = &self.cache[d];
        if let Some(error) = &directory.error {
            ui.add(Label::new(txt(error, t, -1., t.warn)).wrap());
            return;
        }
        if depth == 0 && directory.entries.is_empty() {
            empty(ui, t, ic::FOLDER_OPEN, "This folder is empty", "New project files will appear here.");
            return;
        }
        let list = directory.entries.clone();
        for (p, n, is_dir) in list.iter() {
            self.entry(ui, t, e, si, p, n, *is_dir, depth);
            if *is_dir && self.open.contains(p) && depth < 24 {
                self.dir(ui, t, e, si, p, depth + 1);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn entry(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, p: &Path, label: &str, is_dir: bool, depth: usize) {
        let (name, dir) = label.rsplit_once('/').map_or((label, ""), |(dir, name)| (name, dir));
        let height = if dir.is_empty() { t.size + 10. + t.gap * 0.5 } else { t.size * 2. + 15. };
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let h = anim(ui, t, resp.id, resp.hovered() || resp.has_focus());
        ui.painter().rect_filled(rect, t.r_small(), t.raised.gamma_multiply(h));
        let x = rect.left() + 5.0 + (depth as f32 * 14.0).min(rect.width() * 0.45);
        let open = self.open.contains(p);
        let dim = matches!(label, "node_modules" | "target" | "dist" | "build" | ".venv" | "__pycache__" | "obj" | "bin") || label.starts_with('.');
        let col = if dim { t.muted } else { t.text };
        if is_dir {
            let k = anim(ui, t, ui.make_persistent_id(p), open);
            let c = pos2(x + 4., rect.center().y);
            let dir = Vec2::angled(k * std::f32::consts::FRAC_PI_2);
            for sign in [-1., 1.] {
                ui.painter().line_segment([c + dir * 1.6, c - dir * 1.6 + dir.rot90() * sign * 3.2], Stroke::new(1.2, t.muted));
            }
        }
        let g = if is_dir { if open { ic::FOLDER_OPEN } else { ic::FOLDER } } else { file_icon(label) };
        ui.painter().text(pos2(x + 18.0, rect.center().y), Align2::CENTER_CENTER, g, FontId::proportional(15.0), if is_dir { t.accent.gamma_multiply(0.8) } else { t.muted });
        let p_label = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let y = if dir.is_empty() { rect.center().y } else { rect.center().y - t.size * 0.6 };
        p_label.text(pos2(x + 32.0, y), Align2::LEFT_CENTER, name, t.f(-0.5), col);
        if !dir.is_empty() {
            p_label.text(pos2(x + 32.0, rect.center().y + t.size * 0.6), Align2::LEFT_CENTER, dir, t.f(-2.0), t.muted);
        }
        resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, label));
        if resp.clicked() {
            if is_dir {
                if !self.open.remove(p) {
                    self.open.insert(p.into());
                }
            } else {
                self.open_path("", &p.to_string_lossy());
            }
        }
        resp.on_hover_text(label).context_menu(|ui| {
            let ps = p.to_string_lossy().to_string();
            if menu_item(ui, t, ic::AT, "Mention in chat") {
                let s = &mut e.sessions[si];
                s.draft = format!("{}@{} ", s.draft, util::rel(&ps, &s.cwd));
            }
            if !is_dir && menu_item(ui, t, ic::PAPERCLIP, "Attach to message") {
                e.sessions[si].attach.push(ps.clone());
            }
            if menu_item(ui, t, ic::COPY, "Copy path") {
                ui.ctx().copy_text(ps.clone());
            }
            if menu_item(ui, t, ic::ARROW_SQUARE_OUT, "Open with default app") {
                let _ = open::that_detached(&ps);
            }
            #[cfg(windows)]
            if menu_item(ui, t, ic::FOLDER_OPEN, "Show in Explorer") {
                let _ = std::process::Command::new("explorer.exe").arg(format!("/select,{ps}")).spawn();
            }
            #[cfg(not(windows))]
            if menu_item(ui, t, ic::FOLDER_OPEN, "Show in file manager") {
                let target = if is_dir { p } else { p.parent().unwrap_or(p) };
                let _ = open::that_detached(target);
            }
        });
    }

    fn viewer(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let cwd = e.sessions[si].cwd.clone();
        let f = self.file.as_mut().unwrap();
        if crate::media::mime(&f.path).is_some() {
            let mut back=false;
            ui.horizontal(|ui| {
                back=icon(ui,t,ic::ARROW_LEFT,"Back to files").clicked();
                if icon(ui,t,ic::ARROW_CLOCKWISE,"Reload media").clicked() {self.player=None;}
                ui.add(Label::new(strong(util::base_name(&f.path.to_string_lossy()),t,0.)).truncate()).on_hover_text(f.path.display().to_string());
            });
            if back {self.file=None;self.player=None;return;}
            let s=&e.sessions[si];
            if !s.cfg.game_development || s.cfg.talk {
                ui.label("Switch to Game development to preview audio or video.");return;
            }
            if self.player.is_none() {
                match super::player::Player::new(ui.ctx(),&e.set.chrome_path,&s.id,&f.path) {
                    Ok(p)=>self.player=Some(p),
                    Err(error)=>{ui.label(txt(error,t,0.,t.warn));return;}
                }
            }
            ui.add_space(8.);
            self.player.as_mut().unwrap().show(ui,t);
            return;
        }
        // Follow edits the agents make, unless the user has unsaved changes.
        if f.checked.elapsed().as_millis() > 1200 {
            f.checked = Instant::now();
            let m = std::fs::metadata(&f.path).and_then(|m| m.modified()).ok();
            if m != f.mtime && f.note.is_empty() {
                if f.text == f.saved {
                    if let Ok(x) = std::fs::read_to_string(&f.path) {
                        f.text = x.clone();
                        f.saved = x;
                        f.mtime = m;
                    }
                } else {
                    f.note = "This file changed on disk since you opened it".into();
                }
            }
            ui.ctx().request_repaint_after_secs(1.3);
        }
        let dirty = f.text != f.saved;
        let mut close = false;
        let mut save = dirty && ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::S));
        ui.horizontal(|ui| {
            if icon(ui, t, ic::ARROW_LEFT, if dirty { "Discard edits and go back" } else { "Back to files" }).clicked() {
                close = true;
            }
            let name = util::rel(&f.path.to_string_lossy(), &cwd);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if dirty {
                    save |= primary(ui, t, "Save").clicked();
                }
                if icon(ui, t, ic::AT, "Mention in chat").clicked() {
                    let s = &mut e.sessions[si];
                    s.draft = format!("{}@{name} ", s.draft);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.add(Label::new(strong(format!("{}{}", if dirty { "• " } else { "" }, name), t, -1.0)).truncate());
                });
            });
        });
        if !f.note.is_empty() {
            ui.horizontal(|ui| {
                ui.label(txt(&f.note, t, -1.0, t.warn));
                if dirty && ui.small_button("Keep my version").clicked() {
                    f.note.clear();
                    f.mtime = std::fs::metadata(&f.path).and_then(|m| m.modified()).ok();
                }
            });
        }
        if save {
            match std::fs::write(&f.path, &f.text) {
                Ok(()) => {
                    f.saved = f.text.clone();
                    f.note.clear();
                    f.mtime = std::fs::metadata(&f.path).and_then(|m| m.modified()).ok();
                }
                Err(x) => f.note = format!("Could not save: {x}"),
            }
        }
        let lang = f.path.extension().map(|x| x.to_string_lossy().to_string()).unwrap_or_default();
        let readable = !f.text.is_empty() || f.note.is_empty();
        if readable {
            ScrollArea::both().id_salt("code").auto_shrink([false, false]).show(ui, |ui| {
                let th = *t;
                let mut lay = move |ui: &Ui, b: &dyn TextBuffer, _w: f32| {
                    let j = super::md::highlight(ui, &th, &lang, b.as_str());
                    ui.fonts_mut(|f| f.layout_job(j))
                };
                ui.add(
                    TextEdit::multiline(&mut f.text)
                        .code_editor()
                        .frame(Frame::NONE)
                        .background_color(Color32::TRANSPARENT)
                        .desired_width(f32::INFINITY)
                        .layouter(&mut lay),
                );
            });
        }
        if close {
            self.file = None;
        }
    }
}

fn file_icon(n: &str) -> &'static str {
    match n.rsplit('.').next().unwrap_or("") {
        "rs" | "js" | "ts" | "tsx" | "jsx" | "py" | "cs" | "java" | "cpp" | "c" | "h" | "go" | "lua" | "html" | "css" | "kt" => ic::FILE_CODE,
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "ico" => ic::FILE_IMAGE,
        "md" | "txt" => ic::FILE_TEXT,
        "zip" | "7z" | "rar" | "jar" => ic::FILE_ZIP,
        "json" | "toml" | "yaml" | "yml" | "ini" | "cfg" => ic::GEAR_SIX,
        _ => ic::FILE,
    }
}

// ---- changes ----

#[derive(Default)]
pub struct Changes {
    git: bool,
    sel: Option<String>,
    state: Arc<Mutex<GitState>>,
    asked: Option<(String, Instant)>,
    chat: Arc<DiffTable>,
    revisions: Vec<(String, u32)>,
}
type DiffTable = BTreeMap<String, Change>;

#[derive(Default)]
struct Change {
    who: Vec<Agent>,
    kind: String,
    diff: String,
    counts: (usize, usize),
}

impl Change {
    fn append(&mut self, agent: Option<Agent>, change: &FileDiff) {
        if let Some(a) = agent && !self.who.contains(&a) { self.who.push(a); }
        self.kind.clone_from(&change.kind);
        self.diff.push_str(&change.diff);
        if !self.diff.is_empty() && !self.diff.ends_with('\n') { self.diff.push('\n'); }
        let (added, removed) = change.counts();
        self.counts.0 += added;
        self.counts.1 += removed;
    }
}

#[derive(Default)]
struct GitState {
    repo: bool,
    branch: String,
    files: Arc<DiffTable>,
    busy: bool,
}

impl Changes {
    pub fn show(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, open_file: &mut Option<String>) {
        let s = &e.sessions[si];
        ui.horizontal(|ui| {
            if segmented(ui, t, "chg", &mut self.git, &[(false, "This chat", t.text), (true, "Git", t.text)]) {
                self.sel = None;
            }
        });
        let files = if self.git {
            if self.asked.as_ref().is_some_and(|(c, _)| *c != s.cwd) {
                // A previous project's worker may still be in flight.
                self.state = Arc::default();
                self.asked = None;
                self.sel = None;
            }
            if self.asked.as_ref().is_none_or(|(_, at)| at.elapsed().as_secs() >= 4) && !self.state.lock().unwrap().busy {
                let cwd = s.cwd.clone();
                self.asked = Some((cwd.clone(), Instant::now()));
                self.state.lock().unwrap().busy = true;
                let (st, cx) = (self.state.clone(), ui.ctx().clone());
                std::thread::spawn(move || {
                    let g = git_state(&cwd);
                    *st.lock().unwrap() = g;
                    cx.request_repaint();
                });
            }
            ui.ctx().request_repaint_after_secs(4.2);
            let st = self.state.lock().unwrap();
            if !st.repo {
                if st.busy {
                    ui.label(txt("Checking Git changes…", t, -1., t.muted));
                } else {
                    empty(ui, t, ic::GIT_BRANCH, "No Git repository", "See This chat for agent edits");
                }
                return;
            }
            ui.add(Label::new(txt(format!("{}  {}", ic::GIT_BRANCH, st.branch), t, -1., t.muted)).truncate()).on_hover_text(&st.branch);
            st.files.clone()
        } else {
            // Tool completions bump the item's revision. Hover animations and streamed
            // text should never concatenate and recount all diffs in the transcript.
            let revisions = std::iter::once((&s.id, 0)).chain(s.items.iter().filter_map(|it| {
                matches!(&it.body, Body::Tool { diffs, .. } if !diffs.is_empty()).then_some((&it.id, it.rev))
            }));
            if self.revisions.iter().map(|(id, rev)| (id, *rev)).ne(revisions.clone()) {
                if self.revisions.first().is_none_or(|(id, _)| *id != s.id) { self.sel = None; }
                self.revisions = revisions.map(|(id, rev)| (id.clone(), rev)).collect();
                let mut files = DiffTable::new();
                for (a, d) in s.changes() {
                    files.entry(util::rel(&d.path, &s.cwd)).or_default().append(Some(a), d);
                }
                self.chat = Arc::new(files);
            }
            self.chat.clone()
        };
        if files.is_empty() {
            let hint = if self.git { "Your working tree matches the last commit" } else { "Edits made by the agents appear here" };
            empty(ui, t, ic::GIT_DIFF, "No changes yet", hint);
            return;
        }
        let total = files.values().fold((0, 0), |a, f| (a.0 + f.counts.0, a.1 + f.counts.1));
        ui.horizontal(|ui| {
            ui.label(txt(format!("{} file{}", files.len(), if files.len() == 1 { "" } else { "s" }), t, -1.5, t.muted));
            ui.label(txt(format!("+{}", total.0), t, -1.5, t.good));
            ui.label(txt(format!("-{}", total.1), t, -1.5, t.bad));
        });
        ui.separator();
        let mut revert: Option<String> = None;
        ScrollArea::vertical().id_salt(("changes", &s.id, self.git)).auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.;
            for (p, Change { who, kind, diff, counts: c }) in files.iter() {
                let open = self.sel.as_deref() == Some(p);
                let (dir, name) = p.rsplit_once('/').unwrap_or(("", p));
                let height = if dir.is_empty() { t.size + 16. } else { t.size * 2. + 15. };
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());
                if !open && !ui.is_rect_visible(rect) { continue; }
                let h = anim(ui, t, resp.id, resp.hovered() || resp.has_focus() || open);
                ui.painter().rect_filled(rect, t.r_small(), t.raised.gamma_multiply(h));
                let y = rect.center().y;
                let (g, col) = match kind.as_str() {
                    "add" => (ic::FILE_PLUS, t.good),
                    "delete" => (ic::FILE_MINUS, t.bad),
                    _ => (ic::FILE_DASHED, t.muted),
                };
                ui.painter().text(pos2(rect.left() + 14.0, y), Align2::CENTER_CENTER, g, FontId::proportional(15.0), col);
                let r = ui.painter().text(pos2(rect.right() - 8.0, y), Align2::RIGHT_CENTER, format!("-{}", c.1), t.f(-2.0), t.bad);
                let r = ui.painter().text(pos2(r.left() - 5.0, y), Align2::RIGHT_CENTER, format!("+{}", c.0), t.f(-2.0), t.good);
                let mut x = r.left() - 10.0;
                for a in who {
                    ui.painter().circle_filled(pos2(x, y), 3.5, t.agent(*a));
                    x -= 10.0;
                }
                let clip = Rect::from_min_max(rect.min, pos2(x - 4.0, rect.bottom())).intersect(ui.clip_rect());
                let labels = ui.painter().with_clip_rect(clip);
                let offset = if dir.is_empty() { 0. } else { t.size * 0.6 };
                labels.text(pos2(rect.left() + 28., y - offset), Align2::LEFT_CENTER, name, t.f(-0.5), if open { t.accent } else { t.text });
                if !dir.is_empty() { labels.text(pos2(rect.left() + 28., y + offset), Align2::LEFT_CENTER, dir, t.f(-2.), t.muted); }
                resp.widget_info(|| WidgetInfo::labeled(Role::DisclosureTriangle, true, p));
                ui.ctx().accesskit_node_builder(resp.id, |node| node.set_expanded(open));
                if resp.clicked() {
                    self.sel = if open { None } else { Some(p.clone()) };
                }
                resp.on_hover_text(p).context_menu(|ui| {
                    if menu_item(ui, t, ic::FILE_TEXT, "Open file") {
                        *open_file = Some(p.clone());
                    }
                    if menu_item(ui, t, ic::COPY, "Copy diff") {
                        ui.ctx().copy_text(diff.clone());
                    }
                    if !who.is_empty() && menu_item(ui, t, ic::ARROW_COUNTER_CLOCKWISE, "Revert to before this chat") {
                        revert = Some(p.clone());
                    }
                });
                if open {
                    show_diff(ui, t, diff, p, 520.0, false);
                    ui.add_space(4.0);
                }
            }
        });
        if let Some(p) = revert {
            let id = e.sessions[si].id.clone();
            e.revert_file(&id, &p);
        }
    }
}

fn git_state(cwd: &str) -> GitState {
    let mut g = GitState::default();
    let Some(git) = util::which(if cfg!(windows) { "git.exe" } else { "git" }) else { return g };
    let dir = Path::new(cwd);
    let run = |a: &[&str]| util::run_capture(&git, a, Some(dir));
    let Ok(b) = run(&["rev-parse", "--abbrev-ref", "HEAD"]).or_else(|_| run(&["symbolic-ref", "--short", "HEAD"])) else { return g };
    g.repo = true;
    g.branch = b.trim().to_string();
    let d = run(&["-c", "core.quotepath=off", "diff", "HEAD", "--no-color", "--no-ext-diff", "--relative", "-U3"]).unwrap_or_default();
    let mut files = DiffTable::new();
    let mut cur: Option<FileDiff> = None;
    for l in d.lines() {
        if let Some(r) = l.strip_prefix("diff --git ") {
            if let Some(file) = cur.take() { files.entry(file.path.clone()).or_default().append(None, &file); }
            cur = Some(FileDiff { path: r.rsplit_once(" b/").map_or(r, |x| x.1).to_string(), kind: "update".into(), diff: String::new() });
        } else if let Some(c) = &mut cur {
            if l.starts_with("new file") {
                c.kind = "add".into();
            } else if l.starts_with("deleted file") {
                c.kind = "delete".into();
            } else if !c.diff.is_empty() || l.starts_with("@@") {
                c.diff.push_str(l);
                c.diff.push('\n');
            }
        }
        if files.len() > 400 {
            break;
        }
    }
    if let Some(file) = cur { files.entry(file.path.clone()).or_default().append(None, &file); }
    let un = run(&["-c", "core.quotepath=off", "ls-files", "--others", "--exclude-standard"]).unwrap_or_default();
    for p in un.lines().take(200) {
        let body = std::fs::metadata(dir.join(p)).ok().filter(|m| m.len() < 200_000).and_then(|_| std::fs::read_to_string(dir.join(p)).ok()).unwrap_or_default();
        let diff = format!("@@ -0,0 +1,{} @@\n{}", body.lines().count(), body.lines().map(|l| format!("+{l}\n")).collect::<String>());
        files.entry(p.into()).or_default().append(None, &FileDiff { path:p.into(), kind:"add".into(), diff });
    }
    g.files = Arc::new(files);
    g
}

// ---- browser ----

#[derive(Default)]
pub struct BrowserUi {
    tex: Option<TextureHandle>,
    frame_no: u64,
    addr: String,
    last_url: String,
    visible: bool,
    focused: bool,
    viewport: Option<(u32, u32, f32)>,
}

impl BrowserUi {
    /// Stop painting frames nobody can see.
    pub fn hide(&mut self, e: &Engine) {
        if self.visible
            && let Some(b) = &e.browser
        {
            b.send(Cmd::Visible(false));
        }
        self.visible = false;
        self.focused = false;
        self.viewport = None;
    }

    pub fn show(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine) {
        if e.browser.is_none() {
            if let Err(x) = e.open_browser() {
                empty(ui, t, ic::BROWSER, "No browser found", &x);
                return;
            }
            self.visible = true;
        }
        let home = e.set.home_url.clone();
        let Some(b) = &e.browser else { return };
        if !self.visible {
            b.send(Cmd::Visible(true));
            self.visible = true;
        }
        let (url, loading, err, running, tabs, tab) = {
            let v = b.view.lock().unwrap();
            (v.url.clone(), v.loading, v.error.clone(), v.running, v.tabs.clone(), v.tab.clone())
        };
        if url != self.last_url {
            self.last_url = url.clone();
            self.addr = if url == "about:blank" { String::new() } else { url.clone() };
        }
        let mut restart = false;
        let compact = ui.available_width() < (t.size * 24.).max(340.);
        let mut address = |ui: &mut Ui, width: f32| {
            let r = ui.add(TextEdit::singleline(&mut self.addr).id(Id::unique("addr")).hint_text("Search or enter a URL").desired_width(width));
            if r.gained_focus() { self.focused = false; }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                b.send(Cmd::Open(self.addr.clone()));
                self.focused = true;
            }
        };
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (g, tip, c) in [(ic::ARROW_LEFT, "Back", Cmd::Back), (ic::ARROW_RIGHT, "Forward", Cmd::Forward), (if loading { ic::CIRCLE_NOTCH } else { ic::ARROW_CLOCKWISE }, "Reload", Cmd::Reload)] {
                if icon(ui, t, g, tip).clicked() {
                    b.send(c);
                }
            }
            if !compact { address(ui, ui.available_width() - 66.); }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(ui, t, ic::ARROW_SQUARE_OUT, "Open in default browser").clicked() && (url.starts_with("http://") || url.starts_with("https://")) {
                    let _ = open::that_detached(&url);
                }
                if icon(ui, t, ic::PLUS, "New tab").clicked() {
                    b.send(Cmd::NewTab(home));
                }
            });
        });
        if compact { address(ui, f32::INFINITY); }
        if tabs.len() > 1 {
            ScrollArea::horizontal().id_salt("btabs").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (id, title) in &tabs {
                        let on = *id == tab;
                        let name = if title.is_empty() { "New tab" } else { title };
                        let button = Button::new(txt(util::clip(name, 22), t, -1., if on { t.accent } else { t.muted }))
                            .fill(if on { t.tint(t.accent, 0.12) } else { Color32::TRANSPARENT });
                        if ui.add(button).on_hover_text(name).clicked() && !on {
                            b.send(Cmd::SelectTab(id.clone()));
                        }
                        if on && icon(ui, t, ic::X, "Close tab").clicked() {
                            b.send(Cmd::CloseTab(id.clone()));
                        }
                    }
                });
            });
        }
        if !err.is_empty() {
            ui.horizontal(|ui| {
                ui.add(Label::new(txt(&err, t, -1.0, t.warn)).wrap());
                if !running && plain(ui, t, "Start again").clicked() {
                    restart = true;
                }
            });
        }
        let size = ui.available_size();
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let scale = ui.ctx().pixels_per_point();
        let viewport = (size.x as u32, size.y as u32, scale);
        if self.viewport != Some(viewport) && size.x > 80.0 && size.y > 80.0 && !ui.input(|i| i.pointer.any_down()) {
            self.viewport = Some(viewport);
            b.send(Cmd::Resize(viewport.0, viewport.1, scale));
        }
        {
            let mut v = b.view.lock().unwrap();
            if v.frame_no != self.frame_no
                && let Some(img) = v.frame.take()
            {
                self.frame_no = v.frame_no;
                match &mut self.tex {
                    Some(x) => x.set(img, TextureOptions::LINEAR),
                    None => self.tex = Some(ui.ctx().load_texture("browser", img, TextureOptions::LINEAR)),
                }
            }
        }
        ui.painter().rect_filled(rect, t.r_small(), t.panel);
        if let Some(x) = &self.tex {
            let ts = x.size_vec2() / scale;
            // Until a resize lands, keep the page's proportions.
            let k = (rect.width() / ts.x).min(1.0);
            let r = Rect::from_min_size(rect.min, ts * k);
            ui.painter().with_clip_rect(rect).image(x.id(), r, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)), Color32::WHITE);
        } else {
            let hint = if running { "Loading page…" } else { "Waiting for browser" };
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, hint, t.f(-1.), t.muted);
            if running && err.is_empty() {
                dot(ui, t, rect.center() - vec2(0., 22.), t.accent, true);
            }
        }
        if resp.clicked() || resp.drag_started() {
            self.focused = true;
            resp.request_focus();
            ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true }));
        }
        if resp.clicked_elsewhere() {
            self.focused = false;
        }
        self.input(ui, rect, &resp, b);
        if restart {
            e.browser = None;
            self.tex = None;
            self.viewport = None;
            self.frame_no = 0;
        }
    }

    fn input(&mut self, ui: &Ui, rect: Rect, resp: &Response, b: &crate::browser::Browser) {
        let evs = ui.input(|i| i.events.clone());
        let mods = ui.input(|i| i.modifiers);
        let bits = mods.alt as u32 | (mods.ctrl as u32) << 1 | (mods.shift as u32) << 3;
        let over = resp.contains_pointer();
        for ev in evs {
            match ev {
                Event::PointerMoved(p) if over || resp.dragged() => {
                    let q = p - rect.min;
                    let down = ui.input(|i| i.pointer.primary_down());
                    b.send(Cmd::Mouse { kind: "mouseMoved", x: q.x, y: q.y, button: if down { "left" } else { "none" }, clicks: 0, mods: bits });
                }
                Event::PointerButton { pos, button, pressed, .. } if over || (!pressed && self.focused) => {
                    let q = pos - rect.min;
                    let bt = match button {
                        PointerButton::Primary => "left",
                        PointerButton::Middle => "middle",
                        PointerButton::Secondary => "right",
                        PointerButton::Extra1 => {
                            if pressed {
                                b.send(Cmd::Back);
                            }
                            continue;
                        }
                        _ => {
                            if pressed {
                                b.send(Cmd::Forward);
                            }
                            continue;
                        }
                    };
                    let clicks = if ui.input(|i| i.pointer.button_triple_clicked(PointerButton::Primary)) { 3 } else if ui.input(|i| i.pointer.button_double_clicked(PointerButton::Primary)) { 2 } else { 1 };
                    b.send(Cmd::Mouse { kind: if pressed { "mousePressed" } else { "mouseReleased" }, x: q.x, y: q.y, button: bt, clicks, mods: bits });
                }
                Event::MouseWheel { unit, delta, .. } if over => {
                    let k = match unit {
                        MouseWheelUnit::Point => 1.0,
                        MouseWheelUnit::Line => 50.0,
                        MouseWheelUnit::Page => rect.height(),
                    };
                    if let Some(p) = resp.hover_pos() {
                        let q = p - rect.min;
                        b.send(Cmd::Wheel { x: q.x, y: q.y, dx: -delta.x * k, dy: -delta.y * k });
                    }
                }
                Event::Text(s) | Event::Paste(s) if self.focused => {
                    b.send(Cmd::Text(s));
                }
                Event::Copy if self.focused => key(b, "c", "KeyC", 67, 2),
                Event::Cut if self.focused => key(b, "x", "KeyX", 88, 2),
                Event::Key { key: k, pressed, modifiers, .. } if self.focused => {
                    if let Some((name, vk)) = special(k) {
                        b.send(Cmd::Key { down: pressed, key: name.into(), code: name.into(), vk, mods: bits });
                    } else if modifiers.ctrl && !modifiers.alt {
                        let n = k.name();
                        if n.len() == 1 && !matches!(n, "C" | "X" | "V") {
                            let vk = n.as_bytes()[0] as u32;
                            b.send(Cmd::Key { down: pressed, key: n.to_lowercase(), code: format!("Key{n}"), vk, mods: bits });
                        }
                    }
                }
                _ => {}
            }
        }
    }
}

fn key(b: &crate::browser::Browser, k: &str, code: &str, vk: u32, mods: u32) {
    for down in [true, false] {
        b.send(Cmd::Key { down, key: k.into(), code: code.into(), vk, mods });
    }
}

fn special(k: Key) -> Option<(&'static str, u32)> {
    Some(match k {
        Key::Enter => ("Enter", 13),
        Key::Backspace => ("Backspace", 8),
        Key::Tab => ("Tab", 9),
        Key::Escape => ("Escape", 27),
        Key::Delete => ("Delete", 46),
        Key::ArrowLeft => ("ArrowLeft", 37),
        Key::ArrowUp => ("ArrowUp", 38),
        Key::ArrowRight => ("ArrowRight", 39),
        Key::ArrowDown => ("ArrowDown", 40),
        Key::Home => ("Home", 36),
        Key::End => ("End", 35),
        Key::PageUp => ("PageUp", 33),
        Key::PageDown => ("PageDown", 34),
        Key::F5 => ("F5", 116),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_diff_wraps_without_truncating_or_renumbering_continuations() {
        let added = format!("+{}界", "abc".repeat(175));
        let diff = format!("@@ -19,2 +7,2 @@\n-removed\n{added}\n last");
        let rows = diff_rows(&diff, Some(6.), |c| if c.is_ascii() { 1. } else { 2. });
        let add: Vec<_> = rows.iter().filter(|r| r.mark == Some('+')).collect();
        assert_eq!(add.iter().map(|r| r.text).collect::<String>(), added);
        assert!(add.iter().all(|r| r.text.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum::<usize>() <= 6));
        assert_eq!(add[0].nums, (0, 7));
        assert!(add[1..].iter().all(|r| r.nums == (0, 0)));
        assert_eq!(rows.last().unwrap().nums, (20, 8));
        assert_eq!(diff_rows(&diff, None, |_| unreachable!()).len(), 4);
    }

    #[test]
    fn switching_projects_detaches_search_and_keeps_unsaved_edits() {
        let mut files = Files::default();
        files.set_root("first");
        files.filter = "mod".into();
        files.found = vec![PathBuf::from("first/mod.rs")].into();
        let pending = Arc::downgrade(files.searching.insert(Arc::default()));
        files.file = Some(OpenFile {
            path: "first/mod.rs".into(), text: "in progress".into(), saved: String::new(),
            note: String::new(), mtime: None, checked: Instant::now(),
        });
        files.set_root("second");
        assert!(pending.upgrade().is_none());
        assert!(files.search_after.is_none() && files.filter.is_empty() && files.found.is_empty());
        assert_eq!(files.file.unwrap().text, "in progress");
    }

    #[test]
    fn diff_summary_keeps_counts_and_distinct_contributors() {
        let mut summary = Change::default();
        for (a, diff) in [(Agent::Claude, "+a"), (Agent::Claude, "-a\n+b\n"), (Agent::Codex, "+c")] {
            summary.append(Some(a), &FileDiff { path: "file".into(), kind: "update".into(), diff: diff.into() });
        }
        assert_eq!(summary.who, [Agent::Claude, Agent::Codex]);
        assert_eq!(summary.counts, (3, 1));
        assert_eq!(summary.diff, "+a\n-a\n+b\n+c\n");
    }
}
