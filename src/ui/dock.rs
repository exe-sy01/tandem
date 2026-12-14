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
use std::time::Instant;

// ---- diff ----

pub fn diff_view(ui: &mut Ui, t: &Theme, diff: &str, salt: &str, max_h: f32) {
    Frame::new().fill(t.panel).stroke(Stroke::new(1.0, t.line)).corner_radius(t.r_small()).inner_margin(Margin::symmetric(0, 4)).show(ui, |ui| {
        let lines: Vec<&str> = diff.lines().collect();
        let font = FontId::new(t.code_size - 0.5, FontFamily::Monospace);
        let rh = ui.fonts_mut(|f| f.row_height(&font)) + 2.0;
        // Line numbers have to be counted from the start of each hunk.
        let mut nums = Vec::with_capacity(lines.len());
        let (mut a, mut b) = (0usize, 0usize);
        for l in &lines {
            if let Some(r) = l.strip_prefix("@@") {
                let g = |c: char| r.split(c).nth(1).and_then(|x| x.split([',', ' ']).next()).and_then(|x| x.parse().ok()).unwrap_or(1);
                a = g('-');
                b = g('+');
                nums.push((0, 0));
            } else if l.starts_with('+') {
                nums.push((0, b));
                b += 1;
            } else if l.starts_with('-') {
                nums.push((a, 0));
                a += 1;
            } else {
                nums.push((a, b));
                a += 1;
                b += 1;
            }
        }
        let w = ui.available_width();
        ui.spacing_mut().item_spacing.y = 0.0;
        let cw = ui.fonts_mut(|f| f.glyph_width(&font, '0'));
        let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0).min(400) as f32 * cw + 90.0;
        ScrollArea::both().id_salt(("diff", salt)).max_height(max_h).auto_shrink([false, true]).show_rows(ui, rh, lines.len(), |ui, range| {
            for i in range {
                let (rect, _) = ui.allocate_exact_size(vec2(longest.max(w), rh), Sense::hover());
                let l = lines[i];
                let (bg, col) = match l.chars().next() {
                    Some('+') => (mix(t.panel, t.good, 0.14), t.text),
                    Some('-') => (mix(t.panel, t.bad, 0.14), t.text),
                    Some('@') => (t.raised, t.muted),
                    _ => (Color32::TRANSPARENT, t.muted),
                };
                let p = ui.painter();
                p.rect_filled(rect, 0.0, bg);
                let (x, y) = nums[i];
                let nf = FontId::new(t.code_size - 2.0, FontFamily::Monospace);
                for (n, dx) in [(x, 34.0), (y, 66.0)] {
                    if n > 0 {
                        p.text(pos2(rect.left() + dx, rect.center().y), Align2::RIGHT_CENTER, n, nf.clone(), t.muted.gamma_multiply(0.7));
                    }
                }
                let text: String = l.replace('\t', "    ").chars().take(400).collect();
                p.text(pos2(rect.left() + 76.0, rect.center().y), Align2::LEFT_CENTER, text, font.clone(), col);
            }
        });
    });
}

// ---- files ----

#[derive(Default)]
pub struct Files {
    root: String,
    cache: HashMap<PathBuf, (Instant, Vec<(String, bool)>)>,
    open: HashSet<PathBuf>,
    pub file: Option<OpenFile>,
    filter: String,
    found: Vec<PathBuf>,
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
    pub fn open_path(&mut self, cwd: &str, p: &str) {
        let p = p.trim().trim_start_matches("file:///");
        // "src/a.rs:12" is a place in a file.
        let p = match p.rsplit_once(':') {
            Some((h, n)) if h.len() > 1 && n.chars().all(|c| c.is_ascii_digit()) => h,
            _ => p,
        };
        let path = if Path::new(p).is_absolute() { PathBuf::from(p) } else { Path::new(cwd).join(p) };
        if self.file.as_ref().is_some_and(|f| f.text != f.saved && f.path != path) {
            let f = self.file.as_mut().unwrap();
            f.note = "Save or discard your edits first".into();
            return;
        }
        let mtime = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        let (text, note) = match std::fs::metadata(&path) {
            Err(e) => (String::new(), format!("Could not open this file: {e}")),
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
        if self.root != cwd {
            self.root = cwd.clone();
            self.cache.clear();
            self.open.clear();
            if self.file.as_ref().is_none_or(|f| f.text == f.saved) {
                self.file = None;
            }
        }
        if self.file.is_some() {
            self.viewer(ui, t, e, si);
            return;
        }
        ui.horizontal(|ui| {
            let w = ui.available_width() - 2.0 * (28.0 + ui.spacing().item_spacing.x);
            if ui.add(TextEdit::singleline(&mut self.filter).hint_text("Find a file").desired_width(w)).changed() {
                self.found.clear();
                if self.filter.len() > 1 {
                    let q = self.filter.to_lowercase();
                    self.found = ignore::WalkBuilder::new(&cwd)
                        .max_depth(Some(12))
                        .build()
                        .flatten()
                        .take(30_000)
                        .filter(|x| x.file_type().is_some_and(|f| f.is_file()) && x.file_name().to_string_lossy().to_lowercase().contains(&q))
                        .take(100)
                        .map(|x| x.into_path())
                        .collect();
                }
            }
            if icon(ui, t, ic::ARROW_CLOCKWISE, "Refresh").clicked() {
                self.cache.clear();
            }
            if icon(ui, t, ic::FOLDER_OPEN, "Open in Explorer").clicked() {
                let _ = open::that(&cwd);
            }
        });
        ui.add_space(4.0);
        ScrollArea::vertical().id_salt("tree").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if self.filter.len() > 1 {
                let found = self.found.clone();
                if found.is_empty() {
                    empty(ui, t, ic::MAGNIFYING_GLASS, "No matching files", "Ignored files are not searched");
                }
                for p in found {
                    self.entry(ui, t, e, si, &p, &util::rel(&p.to_string_lossy(), &cwd), false, 0);
                }
            } else {
                self.dir(ui, t, e, si, Path::new(&cwd), 0);
            }
        });
    }

    fn dir(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, d: &Path, depth: usize) {
        let stale = self.cache.get(d).is_none_or(|c| c.0.elapsed().as_secs() > 3);
        if stale {
            let mut v: Vec<(String, bool)> = std::fs::read_dir(d)
                .into_iter()
                .flatten()
                .flatten()
                .map(|x| (x.file_name().to_string_lossy().to_string(), x.file_type().is_ok_and(|f| f.is_dir())))
                .filter(|x| x.0 != ".git")
                .collect();
            v.sort_by_key(|x| (!x.1, x.0.to_lowercase()));
            v.truncate(1500);
            self.cache.insert(d.into(), (Instant::now(), v));
            ui.ctx().request_repaint_after_secs(3.2);
        }
        let list = self.cache[d].1.clone();
        for (n, is_dir) in list {
            let p = d.join(&n);
            self.entry(ui, t, e, si, &p, &n, is_dir, depth);
            if is_dir && self.open.contains(&p) && depth < 24 {
                self.dir(ui, t, e, si, &p, depth + 1);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn entry(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, p: &Path, label: &str, is_dir: bool, depth: usize) {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 25.0), Sense::click());
        if !ui.is_rect_visible(rect) {
            return;
        }
        let h = anim(ui, t, resp.id, resp.hovered() || resp.has_focus());
        ui.painter().rect_filled(rect, t.r_small(), t.raised.gamma_multiply(h));
        let x = rect.left() + 6.0 + depth as f32 * 14.0;
        let open = self.open.contains(p);
        let dim = matches!(label, "node_modules" | "target" | "dist" | "build" | ".venv" | "__pycache__" | "obj" | "bin") || label.starts_with('.');
        let col = if dim { t.muted.gamma_multiply(0.75) } else { t.text };
        if is_dir {
            ui.painter().text(pos2(x + 4.0, rect.center().y), Align2::CENTER_CENTER, if open { ic::CARET_DOWN } else { ic::CARET_RIGHT }, FontId::proportional(11.0), t.muted);
        }
        let g = if is_dir { if open { ic::FOLDER_OPEN } else { ic::FOLDER } } else { file_icon(label) };
        ui.painter().text(pos2(x + 18.0, rect.center().y), Align2::CENTER_CENTER, g, FontId::proportional(15.0), if is_dir { t.accent.gamma_multiply(0.8) } else { t.muted });
        ui.painter().with_clip_rect(rect.intersect(ui.clip_rect())).text(pos2(x + 30.0, rect.center().y), Align2::LEFT_CENTER, label, t.f(-1.0), col);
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
        let ps = p.to_string_lossy().to_string();
        resp.context_menu(|ui| {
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
        });
    }

    fn viewer(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let cwd = e.sessions[si].cwd.clone();
        let f = self.file.as_mut().unwrap();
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
}
#[derive(Default)]
struct GitState {
    repo: bool,
    branch: String,
    files: Vec<(String, String, String)>,
    busy: bool,
}

impl Changes {
    pub fn show(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, open_file: &mut Option<String>) {
        let cwd = e.sessions[si].cwd.clone();
        let due = self.asked.as_ref().is_none_or(|(c, at)| *c != cwd || at.elapsed().as_secs() > 4);
        if due && !self.state.lock().unwrap().busy {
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
        ui.horizontal(|ui| {
            segmented(ui, t, "chg", &mut self.git, &[(false, "This chat", t.text), (true, "Git", t.text)]);
            let st = self.state.lock().unwrap();
            if self.git && st.repo {
                ui.label(txt(format!("{} {}", ic::GIT_BRANCH, st.branch), t, -1.5, t.muted));
            }
        });
        ui.add_space(6.0);
        // path -> (agents, diff text)
        let mut files: BTreeMap<String, (Vec<Agent>, String, String)> = BTreeMap::new();
        if self.git {
            let st = self.state.lock().unwrap();
            if !st.repo {
                drop(st);
                empty(ui, t, ic::GIT_BRANCH, "Not a Git project", "Changes made by the agents are under This chat");
                return;
            }
            for (p, k, d) in &st.files {
                files.insert(p.clone(), (vec![], k.clone(), d.clone()));
            }
        } else {
            for (a, d) in e.sessions[si].changes() {
                let f = files.entry(util::rel(&d.path, &e.sessions[si].cwd)).or_default();
                if !f.0.contains(&a) {
                    f.0.push(a);
                }
                f.1 = d.kind.clone();
                f.2.push_str(&d.diff);
                if !f.2.ends_with('\n') {
                    f.2.push('\n');
                }
            }
        }
        if files.is_empty() {
            let hint = if self.git { "Your working tree matches the last commit" } else { "Edits made by the agents appear here" };
            empty(ui, t, ic::GIT_DIFF, "No changes yet", hint);
            return;
        }
        let total = files.values().map(|f| FileDiff { path: String::new(), kind: String::new(), diff: f.2.clone() }.counts()).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
        ui.horizontal(|ui| {
            ui.label(txt(format!("{} file{}", files.len(), if files.len() == 1 { "" } else { "s" }), t, -1.5, t.muted));
            ui.label(txt(format!("+{}", total.0), t, -1.5, t.good));
            ui.label(txt(format!("-{}", total.1), t, -1.5, t.bad));
        });
        let mut revert: Option<String> = None;
        let revert = &mut revert;
        ScrollArea::vertical().id_salt("changes").auto_shrink([false, false]).show(ui, |ui| {
            for (p, (who, kind, diff)) in &files {
                let open = self.sel.as_deref() == Some(p);
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                let h = anim(ui, t, resp.id, resp.hovered() || open);
                ui.painter().rect_filled(rect, t.r_small(), t.raised.gamma_multiply(h));
                let y = rect.center().y;
                let (g, col) = match kind.as_str() {
                    "add" => (ic::FILE_PLUS, t.good),
                    "delete" => (ic::FILE_MINUS, t.bad),
                    _ => (ic::FILE_DASHED, t.muted),
                };
                ui.painter().text(pos2(rect.left() + 14.0, y), Align2::CENTER_CENTER, g, FontId::proportional(15.0), col);
                let c = FileDiff { path: String::new(), kind: String::new(), diff: diff.clone() }.counts();
                let r = ui.painter().text(pos2(rect.right() - 8.0, y), Align2::RIGHT_CENTER, format!("-{}", c.1), t.f(-2.0), t.bad);
                let r = ui.painter().text(pos2(r.left() - 5.0, y), Align2::RIGHT_CENTER, format!("+{}", c.0), t.f(-2.0), t.good);
                let mut x = r.left() - 10.0;
                for a in who {
                    ui.painter().circle_filled(pos2(x, y), 3.5, t.agent(*a));
                    x -= 10.0;
                }
                let clip = Rect::from_min_max(rect.min, pos2(x - 4.0, rect.bottom())).intersect(ui.clip_rect());
                let (dir, name) = p.rsplit_once('/').unwrap_or(("", p));
                let nr = ui.painter().with_clip_rect(clip).text(pos2(rect.left() + 28.0, y), Align2::LEFT_CENTER, name, t.f(-1.0), t.text);
                ui.painter().with_clip_rect(clip).text(pos2(nr.right() + 8.0, y), Align2::LEFT_CENTER, dir, t.f(-2.0), t.muted);
                resp.widget_info(|| WidgetInfo::labeled(Role::DisclosureTriangle, true, p));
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
                        *revert = Some(p.clone());
                    }
                });
                if open {
                    diff_view(ui, t, diff, p, 520.0);
                    ui.add_space(4.0);
                }
            }
        });
        if let Some(p) = revert.take() {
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
    let mut cur: Option<(String, String, String)> = None;
    for l in d.lines() {
        if let Some(r) = l.strip_prefix("diff --git ") {
            g.files.extend(cur.take());
            cur = Some((r.rsplit_once(" b/").map_or(r, |x| x.1).to_string(), "update".into(), String::new()));
        } else if let Some(c) = &mut cur {
            if l.starts_with("new file") {
                c.1 = "add".into();
            } else if l.starts_with("deleted file") {
                c.1 = "delete".into();
            } else if !c.2.is_empty() || l.starts_with("@@") {
                c.2.push_str(l);
                c.2.push('\n');
            }
        }
        if g.files.len() > 400 {
            break;
        }
    }
    g.files.extend(cur);
    let un = run(&["-c", "core.quotepath=off", "ls-files", "--others", "--exclude-standard"]).unwrap_or_default();
    for p in un.lines().take(200) {
        let body = std::fs::metadata(dir.join(p)).ok().filter(|m| m.len() < 200_000).and_then(|_| std::fs::read_to_string(dir.join(p)).ok()).unwrap_or_default();
        let diff = format!("@@ -0,0 +1,{} @@\n{}", body.lines().count(), body.lines().map(|l| format!("+{l}\n")).collect::<String>());
        g.files.push((p.into(), "add".into(), diff));
    }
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
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (g, tip, c) in [(ic::ARROW_LEFT, "Back", Cmd::Back), (ic::ARROW_RIGHT, "Forward", Cmd::Forward), (if loading { ic::CIRCLE_NOTCH } else { ic::ARROW_CLOCKWISE }, "Reload", Cmd::Reload)] {
                if icon(ui, t, g, tip).clicked() {
                    b.send(c);
                }
            }
            let w = ui.available_width() - 64.0;
            let r = ui.add(TextEdit::singleline(&mut self.addr).id(Id::unique("addr")).hint_text("Search or enter an address").desired_width(w));
            if r.gained_focus() {
                self.focused = false;
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                b.send(Cmd::Open(self.addr.clone()));
                self.focused = true;
            }
            if icon(ui, t, ic::PLUS, "New tab").clicked() {
                b.send(Cmd::NewTab(home));
            }
            if icon(ui, t, ic::ARROW_SQUARE_OUT, "Open in Chrome").clicked() && (url.starts_with("http://") || url.starts_with("https://")) {
                let _ = open::that_detached(&url);
            }
        });
        if tabs.len() > 1 {
            ScrollArea::horizontal().id_salt("btabs").show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (id, title) in &tabs {
                        let on = *id == tab;
                        let name = if title.is_empty() { "New tab" } else { title };
                        if ui.add(Button::new(txt(util::clip(name, 22), t, -1.5, if on { t.text } else { t.muted })).fill(if on { t.hover() } else { Color32::TRANSPARENT })).clicked() && !on {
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
        if size.x > 80.0 && size.y > 80.0 && !ui.input(|i| i.pointer.any_down()) {
            b.send(Cmd::Resize(size.x as u32, size.y as u32, scale));
        }
        {
            let mut v = b.view.lock().unwrap();
            if v.frame_no != self.frame_no
                && let Some((w, h, px)) = v.frame.take()
            {
                self.frame_no = v.frame_no;
                let img = ColorImage::from_rgba_unmultiplied([w, h], &px);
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
            ui.put(Rect::from_center_size(rect.center(), Vec2::splat(24.0)), Spinner::new().color(t.muted));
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
