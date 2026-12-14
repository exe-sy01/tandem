pub mod chat;
pub mod dock;
mod design;
mod guild;
mod style_tour;
pub mod md;
pub mod prefs;
mod project;
pub mod termview;
pub mod theme;
pub mod usage;
pub mod widgets;
mod workflow;
mod workspace_view;

use crate::engine::{self, Engine};
use crate::model::*;
use crate::settings::Settings;
use crate::util;
use egui::*;
use std::sync::{Arc, Mutex};
use theme::Theme;
use crate::layout::Template;
use widgets::*;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Chat,
    Usage,
    Prefs,
}

enum Confirm {
    Delete(String, String),
    Close,
}

/// Test hooks, compiled to nothing unless built with `--features harness`.
fn hook(k: &str) -> Option<String> {
    if cfg!(feature = "harness") { std::env::var(k).ok() } else { None }
}

pub struct App {
    eng: Arc<Mutex<Engine>>,
    t: Theme,
    style_dims: (f32, f32),
    layout_changed: Option<std::time::Instant>,
    styled: bool,
    cur: Option<String>,
    page: Page,
    search: String,
    hits: Vec<String>,
    search_focus: bool,
    rename: Option<(String, String)>,
    confirm: Option<Confirm>,
    new_open: bool,
    new_q: String,
    show_archived: bool,
    chat: chat::Chat,
    files: dock::Files,
    project: project::ProjectPanel,
    changes: dock::Changes,
    browser: dock::BrowserUi,
    terms: termview::Terms,
    prefs: prefs::Prefs,
    closing: bool,
    shot: Option<Shot>,
    chat_w: f32,
    workflow: bool,
    design_open: bool,
    tour: Option<style_tour::Tour>,
    workflow_order: workflow::RecentOrder,
    /// The project picked on the Guild rail; None shows every chat.
    server: Option<String>,
}

/// Screenshot harness for checking the interface: TANDEM_SHOT=out.png, TANDEM_VIEW=page.
struct Shot {
    path: String,
    frames: u32,
    wait: u32,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, mut set: Settings) -> anyhow::Result<Self> {
        let ctx = cc.egui_ctx.clone();
        // Switch to the Guild layout once; after that, whatever the user picks stays.
        if !set.guild_applied && hook("TANDEM_TEMPLATE").is_none() {
            Template::Guild.apply(&mut set);
            set.guild_applied = true;
            set.save();
        }
        let c2 = ctx.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || c2.request_repaint());
        let (tx, rx) = std::sync::mpsc::channel();
        let t = Theme::new(&set);
        theme::load_fonts(&ctx, &set, "");
        t.apply(&ctx, set.scale);
        let mut e = Engine::new(set, tx, wake.clone())?;
        if util::design_preview() && e.sessions.is_empty() { design::seed(&mut e)?; }
        if util::design_preview() {
            if e.set.demo_revision < 2 {design::seed_review(&mut e)?;}
            for (p, sample) in crate::api::PROVIDERS.iter().zip(["gpt-sample", "claude-sample", "gemini-sample", "grok-sample", "deepseek-sample", "mistral-sample", "groq-sample", "router-sample", "together-sample", "fireworks-sample"]) {
                e.models[p.agent.i()] = vec![ModelInfo { id:sample.into(),name:format!("{sample} (preview)"),..Default::default() }];
            }
        }
        if let Some(name) = hook("TANDEM_TEMPLATE") {
            if let Some(layout) = Template::ALL.into_iter().find(|l| l.name() == name) { layout.apply(&mut e.set); }
        }
        let last = e.set.last_session.clone();
        let cur = e.idx(&last).map(|_| last).or_else(|| e.sessions.iter().find(|s| !s.archived).map(|s| s.id.clone()));
        if let Some(c) = &cur {
            e.load(c);
            if let Some(i) = e.idx(c) {
                let cwd = e.sessions[i].cwd.clone();
                e.refresh_skills(&cwd);
            }
        }
        if !util::design_preview() && hook("TANDEM_OFFLINE").is_none() {
            for a in Agent::ALL {
                e.start(a);
            }
        }
        let tour = style_tour::Tour::first_run(&e.set).filter(|_| hook("TANDEM_VIEW").is_none());
        let eng = Arc::new(Mutex::new(e));
        engine::spawn(eng.clone(), rx, wake);
        let shot = hook("TANDEM_SHOT").map(|path| Shot { path, frames: 0, wait: hook("TANDEM_WAIT").and_then(|w| w.parse().ok()).unwrap_or(40) });
        let mut app = Self {
            eng, t, style_dims: (0.,0.), layout_changed: None, styled: false, cur, page: Page::Chat, search: String::new(), hits: vec![], search_focus: false,
            rename: None, confirm: None, new_open: false, new_q: String::new(), show_archived: false, chat: Default::default(),
            files: Default::default(), project: Default::default(), changes: Default::default(), browser: Default::default(), terms: Default::default(),
            prefs: Default::default(), closing: false, shot, chat_w: 0.0, workflow: false, design_open: util::design_preview() && hook("TANDEM_VIEW").is_none(),
            tour,
            workflow_order: Default::default(),
            server: None,
        };
        match hook("TANDEM_VIEW").unwrap_or_default().as_str() {
            "gallery" => app.design_open=true,
            "usage" => app.page = Page::Usage,
            "new" => app.new_open = true,
            "top" => app.chat.top = true,
            v if v.starts_with("prefs") => {
                app.page = Page::Prefs;
                use prefs::Tab::*;
                let i = v[5..].parse::<usize>().unwrap_or(0).min(9);
                app.prefs.tab = [Accounts, Defaults, Appearance, Fonts, Personality, Teamwork, Mcp, Skills, Phone, General][i];
                app.prefs.preview = "Georgia".into();
                app.prefs.fonts_dirty = true;
            }
            _ => {}
        }
        if let Some(q) = hook("TANDEM_FIND") {
            app.chat.test_find(&q);
        }
        if let (Some(_), Some(c)) = (hook("TANDEM_EDIT"), &app.cur) {
            let e = app.eng.lock().unwrap();
            if let Some(i) = e.idx(c) {
                let n = e.sessions[i].items.iter().rposition(|x| x.author == Author::User).unwrap_or(0);
                drop(e);
                app.chat.test_edit(n);
            }
        }
        #[cfg(feature = "harness")]
        if let (Some(p), Some(c)) = (hook("TANDEM_PLAN"), &app.cur) {
            let mut e = app.eng.lock().unwrap();
            if let Some(i) = e.idx(c) {
                e.test_plan(i, p == "ready");
            }
        }
        if let (Some(p), Some(c)) = (hook("TANDEM_ATTACH"), &app.cur) {
            let mut e = app.eng.lock().unwrap();
            if let Some(i) = e.idx(c) {
                e.sessions[i].attach.push(p);
            }
        }
        Ok(app)
    }

    fn select(&mut self, e: &mut Engine, id: &str) {
        e.load(id);
        if let Some(i) = e.idx(id) {
            let cwd = e.sessions[i].cwd.clone();
            e.refresh_skills(&cwd);
        }
        self.cur = Some(id.into());
        self.page = Page::Chat;
        e.set.last_session = id.into();
        e.set.save();
    }

    fn shortcuts(&mut self, ctx: &Context, e: &mut Engine) {
        if util::design_preview() {
            for (key,delta) in [(Key::ArrowLeft,-1),(Key::ArrowRight,1)] {
                if ctx.input_mut(|i|i.consume_key(Modifiers::ALT,key)){self.cycle_template(e,delta);}
            }
        }
        let hit = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, k));
        if hit(Key::N) {
            self.new_open = true;
        }
        if hit(Key::F) && self.page == Page::Chat && self.cur.is_some() {
            self.chat.find.open = true;
            self.chat.find.focus = true;
        }
        if hit(Key::K) {
            self.page=Page::Chat; self.workflow=false;
            if ctx.content_rect().width()<1020. { e.set.dock_open=false; }
            e.set.side_open = true;
            self.search_focus = true;
        }
        if hit(Key::B) {
            self.page=Page::Chat;
            e.set.side_open = !e.set.side_open;
            if ctx.content_rect().width()<1020. && e.set.side_open {e.set.dock_open=false;}
        }
        if hit(Key::J) {
            e.set.term_open = !e.set.term_open;
        }
        if hit(Key::E) {
            e.set.dock_open = !e.set.dock_open;
        }
        if hit(Key::Comma) {
            self.page = if self.page == Page::Prefs { Page::Chat } else { Page::Prefs };
        }
        let team = e.team();
        let keys = [Key::Num2, Key::Num3, Key::Num4, Key::Num5];
        let picks: Vec<(Key, Target)> = std::iter::once((Key::Num1, Target::of(&team))).chain(keys.into_iter().zip(team.iter().map(|a| a.target()))).collect();
        for (k, tg) in picks {
            if hit(k)
                && let Some(i) = self.cur.as_ref().and_then(|c| e.idx(c))
            {
                e.sessions[i].cfg.target = tg;
                let id = e.sessions[i].id.clone();
                e.mark(&id);
            }
        }
    }

    fn sidebar(&mut self, ui: &mut Ui, e: &mut Engine) {
        let t = self.t;
        let guild = t.layout == Template::Guild;
        if guild {
            let name = match &self.server {
                Some(k) => e.sessions.iter().find(|s| guild::server_of(&s.cwd) == *k).map_or("Chats".to_string(), |s| util::place(&s.cwd)),
                None => "All chats".into(),
            };
            ui.add_space(2.0);
            ui.add(Label::new(RichText::new(name).font(t.b(1.0)).color(t.text)).truncate());
            ui.add_space(8.0);
        } else {
            ui.add_space(6.0);
            ui.label(RichText::new(if t.layout == Template::Console {"Session history"} else {"Conversations"}).font(if t.layout == Template::Console {t.mono()} else {t.b(5.0)}));
            ui.add_space(10.0);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let w = ui.available_width() - 32.0;
            let r = ui.add(TextEdit::singleline(&mut self.search).id(Id::unique("search")).hint_text("Search chats").desired_width(w).margin(Margin::symmetric(8, 5)));
            if std::mem::take(&mut self.search_focus) {
                r.request_focus();
            }
            if r.changed() {
                self.hits = if self.search.trim().len() > 1 { e.store.search(self.search.trim()) } else { vec![] };
            }
            if icon(ui, &t, ic::SIDEBAR_SIMPLE, "Hide sidebar (Ctrl+B)").clicked() {
                e.set.side_open = false;
            }
        });
        ui.add_space(4.0);
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
        let h = anim(ui, &t, r.id, r.hovered());
        ui.painter().rect_filled(rect, t.r_small(), theme::mix(t.raised, t.accent, 0.10 + h * 0.10));
        ui.painter().text(rect.left_center() + vec2(18.0, 0.0), Align2::CENTER_CENTER, ic::PLUS, FontId::proportional(16.0), t.accent);
        ui.painter().text(rect.left_center() + vec2(34.0, 0.0), Align2::LEFT_CENTER, "New chat", t.b(-0.5), t.text);
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, "New chat"));
        if r.clicked() {
            self.new_open = true;
        }
        ui.add_space(4.0);
        Panel::bottom("side-foot").show_separator_line(false).frame(Frame::new().inner_margin(Margin { top: 8, ..Margin::ZERO })).show(ui, |ui| self.footer(ui, e));
        let q = self.search.trim().to_lowercase();
        let mut groups: Vec<(String, Vec<usize>)> = vec![];
        let mut order: Vec<usize> = (0..e.sessions.len()).collect();
        order.sort_by_key(|i| std::cmp::Reverse(e.sessions[*i].updated));
        for i in order {
            let s = &e.sessions[i];
            let found = q.is_empty() || s.title.to_lowercase().contains(&q) || s.cwd.to_lowercase().contains(&q) || self.hits.contains(&s.id);
            if !found || (s.archived && !self.show_archived && q.is_empty()) {
                continue;
            }
            if guild && q.is_empty() && self.server.as_ref().is_some_and(|k| guild::server_of(&s.cwd) != *k) {
                continue;
            }
            let g = if s.archived {
                "Archived".to_string()
            } else if s.pinned {
                "Pinned".into()
            } else if guild && self.server.is_some() {
                if s.cfg.talk { "Conversations".into() } else { "Chats".into() }
            } else {
                util::place(&s.cwd)
            };
            match groups.iter_mut().find(|x| x.0 == g) {
                Some(x) => x.1.push(i),
                None => groups.push((g, vec![i])),
            }
        }
        groups.sort_by_key(|g| if g.0 == "Pinned" { 0 } else if g.0 == "Archived" { 2 } else { 1 });
        let mut pick = None;
        let mut act: Option<(usize, &str)> = None;
        ScrollArea::vertical().id_salt("sessions").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 1.0;
            if groups.is_empty() {
                let (a, b) = if q.is_empty() { ("No chats yet", "Start one with New chat") } else { ("No matches", "Titles, folders and messages are searched") };
                empty(ui, &t, ic::CHATS_CIRCLE, a, b);
            }
            for (g, l) in &groups {
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    if guild {
                        ui.add(Label::new(RichText::new(g.to_uppercase()).font(t.b(-3.5)).color(t.muted)).truncate());
                    } else {
                        ui.add(Label::new(txt(g, &t, -2.0, t.muted)).truncate());
                    }
                });
                for i in l {
                    let s = &e.sessions[*i];
                    if let Some((id, name)) = &mut self.rename
                        && *id == s.id
                    {
                        let r = ui.add(TextEdit::singleline(name).desired_width(f32::INFINITY));
                        if !r.has_focus() && !r.lost_focus() {
                            r.request_focus();
                        }
                        if r.lost_focus() {
                            act = Some((*i, "renamed"));
                        }
                        continue;
                    }
                    let on = self.cur.as_deref() == Some(&s.id) && self.page == Page::Chat;
                    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let h = anim(ui, &t, r.id, on || r.hovered() || r.has_focus());
                    ui.painter().rect_filled(rect, t.r_small(), if on { t.raised } else { t.raised.gamma_multiply(h * 0.7) });
                    let y = rect.center().y;
                    let mut right = rect.right() - 10.0;
                    let busy: Vec<Agent> = Agent::ALL.into_iter().filter(|a| s.busy(*a)).collect();
                    if !s.approvals.is_empty() {
                        ui.painter().text(pos2(right - 5.0, y), Align2::CENTER_CENTER, ic::HAND_PALM, FontId::proportional(15.0), t.warn);
                        right -= 20.0;
                    } else if !busy.is_empty() {
                        for a in busy {
                            dot(ui, &t, pos2(right - 4.0, y), t.agent(a), true);
                            right -= 12.0;
                        }
                    } else if s.unread && !on {
                        ui.painter().circle_filled(pos2(right - 4.0, y), 3.5, t.accent);
                        right -= 14.0;
                    } else {
                        let g = ui.painter().text(pos2(right, y), Align2::RIGHT_CENTER, util::ago(s.updated), t.f(-3.0), t.muted);
                        right = g.left() - 4.0;
                    }
                    let clip = Rect::from_min_max(rect.min, pos2(right - 4.0, rect.bottom())).intersect(ui.clip_rect());
                    let ink = if on || s.unread { t.text } else { theme::mix(t.text, t.muted, 0.35) };
                    let mut x = rect.left() + 10.0;
                    if guild {
                        // Like a channel: what kind it is, then its name.
                        let g = if s.cfg.talk { ic::CHAT_CIRCLE } else { ic::HASH };
                        ui.painter().text(pos2(x + 6.0, y), Align2::CENTER_CENTER, g, FontId::proportional(15.0), t.muted);
                        x += 20.0;
                    }
                    let font = if guild && s.unread && !on { t.b(-0.5) } else { t.f(-0.5) };
                    ui.painter().with_clip_rect(clip).text(pos2(x, y), Align2::LEFT_CENTER, &s.title, font, ink);
                    r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &s.title));
                    if r.clicked() {
                        pick = Some(s.id.clone());
                    }
                    if r.double_clicked() {
                        act = Some((*i, "rename"));
                    }
                    r.on_hover_ui(|ui| {
                        ui.label(strong(&s.title, &t, 0.0));
                        ui.label(txt(&s.cwd, &t, -2.0, t.muted));
                        if !s.preview.is_empty() {
                            ui.add(Label::new(txt(&s.preview, &t, -1.0, t.text)).wrap());
                        }
                    })
                    .context_menu(|ui| {
                        for (g, l, k) in [
                            (ic::PENCIL_SIMPLE, "Rename", "rename"),
                            (ic::PUSH_PIN, if s.pinned { "Unpin" } else { "Pin" }, "pin"),
                            (ic::ARCHIVE, if s.archived { "Restore" } else { "Archive" }, "archive"),
                            (ic::EXPORT, "Export as Markdown", "export"),
                        ] {
                            if menu_item(ui, &t, g, l) {
                                act = Some((*i, k));
                            }
                        }
                        if menu_item_c(ui, &t, ic::TRASH, "Delete", t.bad) {
                            act = Some((*i, "delete"));
                        }
                    });
                }
            }
            let n = e.sessions.iter().filter(|s| s.archived).count();
            if n > 0 && q.is_empty() {
                ui.add_space(10.0);
                let l = if self.show_archived { "Hide archived".to_string() } else { format!("Show archived ({n})") };
                if ui.add(Button::new(txt(l, &t, -2.0, t.muted)).fill(Color32::TRANSPARENT)).clicked() {
                    self.show_archived = !self.show_archived;
                }
            }
        });
        if let Some(p) = pick {
            self.select(e, &p);
        }
        if let Some((i, k)) = act {
            let id = e.sessions[i].id.clone();
            match k {
                "rename" => self.rename = Some((id, e.sessions[i].title.clone())),
                "renamed" => {
                    if let Some((_, n)) = self.rename.take()
                        && !n.trim().is_empty()
                    {
                        e.set_title(&id, &n);
                    }
                }
                "pin" => {
                    e.sessions[i].pinned ^= true;
                    e.mark(&id);
                }
                "archive" => {
                    e.sessions[i].archived ^= true;
                    e.mark(&id);
                }
                "export" => {
                    e.load(&id);
                    let name: String = e.sessions[i].title.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).collect();
                    if let Some(p) = rfd::FileDialog::new().set_file_name(format!("{name}.md")).save_file() {
                        match std::fs::write(p, e.export(&id)) {
                            Ok(()) => e.toast("Chat exported", false),
                            Err(x) => e.toast(format!("Could not export: {x}"), true),
                        }
                    }
                }
                _ => self.confirm = Some(Confirm::Delete(id, e.sessions[i].title.clone())),
            }
        }
    }

    fn footer(&mut self, ui: &mut Ui, e: &mut Engine) {
        let t = self.t;
        let team = e.team();
        // The rail already has usage and settings.
        let guild = t.layout == Template::Guild;
        if guild && team.len() > 4 {
            return;
        }
        if team.len() > 4 {
            if menu_item_c(ui,&t,ic::USERS_THREE,&format!("{} agents · Usage",team.len()),t.text) { self.page = Page::Usage; e.refresh_usage(); }
            if menu_item_c(ui,&t,ic::GEAR_SIX,"Settings",t.text) { self.page = Page::Prefs; }
            return;
        }
        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 10.0 + 20.0 * team.len() as f32), Sense::click());
        let h = anim(ui, &t, r.id, r.hovered());
        ui.painter().rect_filled(rect, t.r_small(), t.raised.gamma_multiply(h));
        for (n, a) in team.into_iter().enumerate() {
            let y = rect.top() + 15.0 + n as f32 * 20.0;
            ui.painter().text(pos2(rect.left() + 10.0, y), Align2::LEFT_CENTER, a.name(), t.f(-2.0), t.muted);
            // The tightest window is the one that will stop you first.
            let top = e.limits[a.i()].iter().max_by(|a, b| a.used.total_cmp(&b.used));
            let acc = &e.account[a.i()];
            let none = if !acc.error.is_empty() { "offline" } else if a == Agent::Cursor && acc.signed_in { "on" } else { "…" };
            let label = top.map_or(none.to_string(), |l| format!("{:.0}%", l.used));
            ui.painter().text(pos2(rect.right() - 10.0, y), Align2::RIGHT_CENTER, label, t.f(-2.0), t.muted);
            let track = Rect::from_min_max(pos2(rect.left() + 74.0, y - 2.5), pos2(rect.right() - 48.0, y + 2.5));
            if top.is_some() || a != Agent::Cursor {
                ui.painter().rect_filled(track, 2.5, t.line);
            }
            if let Some(l) = top {
                let mut f = track;
                f.set_width(track.width() * (l.used / 100.0).clamp(0.02, 1.0));
                ui.painter().rect_filled(f, 2.5, if l.used >= 90.0 { t.bad } else if l.used >= 75.0 { t.warn } else { t.agent(a) });
            }
        }
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Usage and limits"));
        let r = r.on_hover_text("Usage and limits");
        if r.clicked() {
            self.page = if self.page == Page::Usage { Page::Chat } else { Page::Usage };
            e.refresh_usage();
        }
        if !guild && menu_item_c(ui, &t, ic::GEAR_SIX, "Settings", if self.page == Page::Prefs { t.accent } else { t.text }) {
            self.page = if self.page == Page::Prefs { Page::Chat } else { Page::Prefs };
        }
    }

    fn dock(&mut self, ui: &mut Ui, e: &mut Engine, si: usize) {
        let t = self.t;
        let mut d = match e.set.dock.as_str() {
            "changes" => 1,
            "browser" => 2,
            "project" => 3,
            _ => 0,
        };
        ui.horizontal(|ui| {
            ui.label(strong(if t.layout == Template::Bench {"Evidence desk"} else {"Inspector"}, &t, 3.));
            ui.with_layout(Layout::right_to_left(Align::Center),|ui| {
                if icon(ui,&t,ic::X,"Close inspector (Ctrl+E)").clicked(){e.set.dock_open=false;}
            });
        });
        ui.add_space(5.);
        ui.horizontal(|ui| {
            segmented(ui, &t, "dock", &mut d, &[(0, "Files", t.text), (1, "Changes", t.text), (2, "Browser", t.text), (3, "Project", t.text)]);

        });
        ui.add_space(6.0);
        e.set.dock = ["files", "changes", "browser", "project"][d].into();
        let mut open = None;
        match d {
            1 => self.changes.show(ui, &t, e, si, &mut open),
            2 => self.browser.show(ui, &t, e),
            3 => self.project.show(ui, &t, e, si),
            _ => self.files.show(ui, &t, e, si),
        }
        if d != 2 {
            self.browser.hide(e);
        }
        if let Some(p) = open {
            self.open_file(e, si, &p);
        }
    }

    fn open_file(&mut self, e: &mut Engine, si: usize, p: &str) {
        e.set.dock = "files".into();
        e.set.dock_open = true;
        let cwd = e.sessions[si].cwd.clone();
        self.files.open_path(&cwd, p);
    }

    fn new_chat(&mut self, ctx: &Context, e: &mut Engine) {
        let t = self.t;
        let mut go: Option<String> = None;
        let mut talk = false;
        let m = Modal::new(Id::unique("new-chat")).backdrop_color(Color32::from_black_alpha(120)).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.horizontal(|ui| {
                ui.label(strong("Choose a project", &t, 3.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(ui, &t, ic::X, "Close").clicked() {
                        ui.close();
                    }
                    if primary(ui, &t, "Browse folders").clicked()
                        && let Some(p) = rfd::FileDialog::new().pick_folder()
                    {
                        go = Some(p.to_string_lossy().to_string());
                    }
                    if plain(ui, &t, &format!("{}  Just talk", ic::CHATS)).on_hover_text("A conversation with all your agents, in no project. Good for thinking a project through before building it").clicked() {
                        talk = true;
                    }
                });
            });
            ui.add_space(4.0);
            let r = ui.add(TextEdit::singleline(&mut self.new_q).hint_text("Find a project, or paste a folder path").desired_width(f32::INFINITY).margin(Margin::symmetric(8, 6)));
            if !r.has_focus() && !r.lost_focus() {
                r.request_focus();
            }
            let q = self.new_q.trim().trim_matches('"').to_string();
            let ql = q.to_lowercase();
            let mut list: Vec<(String, &str)> = e.set.recent.iter().map(|r| (r.clone(), ic::CLOCK_COUNTER_CLOCKWISE)).collect();
            if !e.set.projects_root.is_empty() {
                let mut subs: Vec<String> = std::fs::read_dir(&e.set.projects_root).into_iter().flatten().flatten().filter(|x| x.file_type().is_ok_and(|f| f.is_dir())).map(|x| x.path().to_string_lossy().to_string()).collect();
                subs.sort_by_key(|s| s.to_lowercase());
                for s in subs {
                    if !list.iter().any(|l| l.0.eq_ignore_ascii_case(&s)) {
                        list.push((s, ic::FOLDER));
                    }
                }
            }
            list.retain(|l| ql.is_empty() || l.0.to_lowercase().contains(&ql));
            if std::path::Path::new(&q).is_absolute() && std::path::Path::new(&q).is_dir() {
                list.retain(|l| !l.0.eq_ignore_ascii_case(&q));
                list.insert(0, (q.clone(), ic::FOLDER_OPEN));
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                go = list.first().map(|l| l.0.clone());
            }
            ui.add_space(4.0);
            ScrollArea::vertical().max_height(360.0).auto_shrink([false, true]).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                if list.is_empty() {
                    ui.add_space(12.0);
                    ui.label(txt("Browse to a folder to begin. Set a projects folder in Settings to list yours here.", &t, -1.0, t.muted));
                    ui.add_space(12.0);
                }
                for (p, g) in &list {
                    let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 42.0), Sense::click());
                    if r.hovered() || r.has_focus() {
                        ui.painter().rect_filled(rect, t.r_small(), t.hover());
                    }
                    let pn = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                    pn.text(rect.left_center() + vec2(18.0, 0.0), Align2::CENTER_CENTER, g, FontId::proportional(17.0), t.muted);
                    pn.text(rect.left_center() + vec2(38.0, -9.0), Align2::LEFT_CENTER, util::base_name(p), t.f(-0.5), t.text);
                    pn.text(rect.left_center() + vec2(38.0, 9.0), Align2::LEFT_CENTER, p, t.f(-3.0), t.muted);
                    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, p));
                    if r.clicked() {
                        go = Some(p.clone());
                    }
                }
            });
        });
        if talk {
            let id = e.create_talk();
            self.select(e, &id);
            self.new_open = false;
            self.new_q.clear();
        }
        if let Some(p) = go {
            if std::path::Path::new(&p).is_dir() {
                let id = e.create(&p);
                self.select(e, &id);
            } else {
                e.toast("That folder no longer exists", true);
            }
            self.new_open = false;
            self.new_q.clear();
        } else if m.should_close() {
            self.new_open = false;
        }
    }

    fn dialogs(&mut self, ctx: &Context, e: &mut Engine) {
        let t = self.t;
        let mut done = false;
        match &self.confirm {
            Some(Confirm::Delete(id, title)) => {
                let m = Modal::new(Id::unique("del")).show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.label(strong(format!("Delete “{}”?", util::clip(title, 60)), &t, 2.0));
                    ui.add(Label::new(txt("The chat is removed from Tandem for good. Files the agents changed stay as they are.", &t, -0.5, t.muted)).wrap());
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if danger(ui, &t, "Delete").clicked() {
                            e.delete(id);
                            if self.cur.as_deref() == Some(id) {
                                self.cur = e.sessions.iter().find(|s| !s.archived).map(|s| s.id.clone());
                                if let Some(c) = &self.cur {
                                    e.load(c);
                                }
                            }
                            done = true;
                        }
                        if plain(ui, &t, "Cancel").clicked() {
                            done = true;
                        }
                    });
                });
                done |= m.should_close();
            }
            Some(Confirm::Close) => {
                let n = e.sessions.iter().filter(|s| s.any_busy()).count();
                let m = Modal::new(Id::unique("quit")).show(ctx, |ui| {
                    ui.set_width(380.0);
                    ui.label(strong("Agents are still working", &t, 2.0));
                    ui.add(Label::new(txt(format!("Closing stops {n} running {}. The chats are saved and can be continued later.", if n == 1 { "chat" } else { "chats" }), &t, -0.5, t.muted)).wrap());
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if danger(ui, &t, "Stop and close").clicked() {
                            self.closing = true;
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                            done = true;
                        }
                        if plain(ui, &t, "Keep working").clicked() {
                            done = true;
                        }
                    });
                });
                done |= m.should_close();
            }
            None => {}
        }
        if done {
            self.confirm = None;
        }
        if self.new_open {
            self.new_chat(ctx, e);
        }
        if !e.toasts.is_empty() {
            Area::new(Id::unique("toasts")).anchor(Align2::RIGHT_TOP, vec2(-16.0, 56.0)).order(Order::Foreground).show(ctx, |ui| {
                let mut rm = None;
                for (n, (m, err, at)) in e.toasts.iter().enumerate() {
                    let k = (at.elapsed().as_secs_f32() / 0.18).min(1.0);
                    ui.set_opacity(if t.anim { k } else { 1.0 });
                    if k < 1.0 {
                        ctx.request_repaint();
                    }
                    let col = if *err { t.bad } else { t.good };
                    let r = Frame::popup(ui.style()).fill(t.raised).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
                        ui.horizontal_top(|ui| {
                            ui.label(RichText::new(if *err { ic::WARNING_CIRCLE } else { ic::CHECK_CIRCLE }).size(16.0).color(col));
                            ui.set_max_width(340.0);
                            ui.add(Label::new(txt(m, &t, -0.5, t.text)).wrap());
                        });
                    });
                    if r.response.interact(Sense::click()).clicked() {
                        rm = Some(n);
                    }
                    ui.add_space(4.0);
                }
                if let Some(n) = rm {
                    e.toasts.remove(n);
                }
            });
        }
    }

    fn drops(&mut self, ctx: &Context, e: &mut Engine) {
        let Some(i) = self.cur.as_ref().and_then(|c| e.idx(c)) else { return };
        let (files, over, images) = ctx.input(|i| {
            (
                i.raw.dropped_files.iter().map(|f| f.path().to_string_lossy().to_string()).collect::<Vec<_>>(),
                !i.raw.hovered_files.is_empty(),
                i.events.iter().filter_map(|e| if let Event::PasteImage(p) = e { Some(p.clone()) } else { None }).collect::<Vec<_>>(),
            )
        });
        e.sessions[i].attach.extend(files);
        for img in images {
            let dir = util::data_dir().join("attachments");
            let _ = std::fs::create_dir_all(&dir);
            let p = dir.join(format!("pasted-{}.png", uuid::Uuid::new_v4().simple()));
            let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
            match image::save_buffer(&p, &raw, img.size[0] as u32, img.size[1] as u32, image::ColorType::Rgba8) {
                Ok(()) => e.sessions[i].attach.push(p.to_string_lossy().to_string()),
                Err(x) => e.toast(format!("Could not paste the image: {x}"), true),
            }
        }
        if over {
            let t = self.t;
            let p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("drop")));
            let r = ctx.content_rect();
            p.rect_filled(r, 0.0, t.bg.gamma_multiply(0.85));
            p.text(r.center(), Align2::CENTER_CENTER, format!("{}  Drop to attach", ic::PAPERCLIP), t.b(6.0), t.text);
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _visuals: &Visuals) -> [f32; 4] {
        self.t.bg.to_normalized_gamma_f32()
    }

    fn ui(&mut self, root: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        let arc = self.eng.clone();
        let mut g = arc.lock().unwrap();
        let e: &mut Engine = &mut g;
        crate::remote::sync(&arc, e.set.remote_on && !util::design_preview(), e.set.remote_port);
        #[cfg(windows)]
        if let Some(request) = workflow::native::take(frame, &ctx) {
            self.open_workflow(e, request);
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.closing {
            if e.sessions.iter().any(|s| s.any_busy()) && self.shot.is_none() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.confirm = Some(Confirm::Close);
            }
        }
        let next = Theme::new(&e.set);
        let dims = (e.set.scale, e.set.chat_width);
        if self.t != next || self.style_dims != dims || !self.styled {
            if self.t.layout != next.layout { self.layout_changed = Some(std::time::Instant::now()); }
            self.style_dims = dims;
            self.styled = true;
            self.t = next;
            self.t.apply(&ctx, e.set.scale);
            theme::title_bar(frame, &self.t);
            self.chat.reset_heights();
        }
        if std::mem::take(&mut self.prefs.fonts_dirty) {
            theme::load_fonts(&ctx, &e.set, &self.prefs.preview);
            self.chat.reset_heights();
        }
        if self.tour.is_none() {
            self.shortcuts(&ctx, e);
            self.drops(&ctx, e);
        }
        if let Some(d) = e.show.take() {
            e.set.dock = d;
            e.set.dock_open = true;
        }
        if std::mem::take(&mut e.attention) && e.set.notify && !ctx.input(|i| i.viewport().focused.unwrap_or(true)) {
            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(UserAttentionType::Informational));
        }
        if let Some(tour) = &mut self.tour {
            self.browser.hide(e);
            if let Some(choice) = tour.show(root, self.t) {
                tour.finish(&mut e.set, choice);
                e.set.save();
                self.tour = None;
                if choice == style_tour::Choice::Apply {
                    self.design_open = false;
                    self.page = Page::Chat;
                    self.workflow = false;
                    self.chat.reset_heights();
                }
            }
        } else if self.design_open {
            self.gallery(root, e);
            self.browser.hide(e);
        } else {
            self.workspace_view(root, e);
            if std::mem::take(&mut self.prefs.replay_tour) {
                self.tour = Some(style_tour::Tour::new(&e.set));
            }
        }
        if let Some((title, exe, args)) = self.prefs.run.take() {
            e.set.term_open = true;
            let a: Vec<&str> = args.iter().map(String::as_str).collect();
            let home = dirs::home_dir().unwrap_or_default().to_string_lossy().to_string();
            self.terms.open(&ctx, &exe, &a, &home, Some(&title));
        }
        self.dialogs(&ctx, e);
        if let Some(r) = ctx.input(|i| i.viewport().inner_rect)
            && r.width() > 400.0
        {
            e.set.window = [r.width(), r.height()];
        }
        if let Some(s) = &mut self.shot {
            if hook("TANDEM_WIDTHS").is_some() && s.frames % 30 == 5 {
                use std::io::Write;
                let w = |n: &str| PanelState::load(&ctx, root.scope_id().with(n)).map(|p| p.size());
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(util::data_dir().join("widths.txt")) {
                    let _ = writeln!(f, "{} side={:?} dock={:?} central={:?}", s.frames, w("side"), w("dock"), self.chat_w);
                }
            }
            s.frames += 1;
            ctx.request_repaint_after_secs(0.05);
            if s.frames == 60
                && let (Some(m), Some(id)) = (hook("TANDEM_SEND"), self.cur.clone())
                && let Some(i) = e.idx(&id)
            {
                let target = e.sessions[i].cfg.target;
                e.send(&id, engine::Outgoing { text: m, files: vec![], target });
            }
            if hook("TANDEM_STOP").is_some() && let Some(id) = self.cur.clone()
                && e.sessions.iter().any(|x| x.id == id && (Agent::ALL.iter().filter(|a| x.busy(**a)).all(|a| x.run[a.i()].state == engine::State::Working && x.run[a.i()].started.is_some_and(|w| w.elapsed().as_secs() > 12)) && x.any_busy() || x.run.iter().any(|r| r.subs.len() > 1 && r.started.is_some_and(|w| w.elapsed().as_secs() > 12))))
            {
                e.stop(&id);
            }
            // Undo the last turn that changed something, once everyone is done.
            if hook("TANDEM_UNDO").is_some()
                && let Some(i) = self.cur.as_ref().and_then(|c| e.idx(c))
                && !e.sessions[i].any_busy()
                && let Some(c) = e.sessions[i].checkpoints.iter().rev().find(|c| c.post.is_some() && !c.files.is_empty() && !c.undone).cloned()
            {
                let id = e.sessions[i].id.clone();
                e.undo(&id, c.agent, c.turn);
            }
            if let Some(who) = hook("TANDEM_KEEP")
                && let (Some(i), Some(a)) = (self.cur.as_ref().and_then(|c| e.idx(c)), Agent::named(&who))
                && !e.sessions[i].any_busy()
                && e.sessions[i].copy_changes[a.i()].as_ref().is_some_and(|c| !c.is_empty())
            {
                let id = e.sessions[i].id.clone();
                e.keep_copy(&id, a);
                e.sessions[i].copy_changes[a.i()] = Some(vec![]);
            }
            // Let running agents finish, unless one is waiting for an approval.
            let working = e.sessions.iter().any(|x| x.any_busy() && x.approvals.is_empty());
            if working && s.frames >= s.wait && hook("TANDEM_BUSY").is_none() {
                s.wait = s.frames + 30;
            }
            if s.frames == s.wait {
                let p = s.path.clone();
                let c = ctx.clone();
                ctx.request_screenshot(move |img| {
                    let raw: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                    let _ = image::save_buffer(p, &raw, img.size[0] as u32, img.size[1] as u32, image::ColorType::Rgba8);
                    c.send_viewport_cmd(ViewportCommand::Close);
                });
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.eng.lock().unwrap().shutdown();
    }
}
