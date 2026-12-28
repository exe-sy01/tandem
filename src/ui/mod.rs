pub mod chat;
pub mod dock;
mod design;
mod guild;
mod motion;
mod navigation;
mod scroll;
mod editor;
mod schemes;
mod preview;
mod marks;
mod notifications;
mod office;
mod player;
mod gallery;
mod studio;
pub mod md;
pub mod prefs;
mod project;
#[cfg(test)]
pub(crate) use project::ProjectPanel;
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
    font_pair: (String, String),
    style_dims: (f32, f32),
    last_view: Option<(Page, Option<String>)>,
    entered: Option<std::time::Instant>,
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
    gallery: gallery::Gallery,
    files: dock::Files,
    project: project::ProjectPanel,
    changes: dock::Changes,
    browser: dock::BrowserUi,
    terms: termview::Terms,
    prefs: prefs::Prefs,
    notices: notifications::Notices,
    closing: bool,
    momentum: scroll::Momentum,
    shot: Option<Shot>,
    chat_w: f32,
    showing_inspector: bool,
    workflow: bool,
    index: navigation::ChatIndex,
    picker: navigation::ProjectPicker,
    workflow_order: workflow::RecentOrder,
    /// Optional sidebar project filter.
    server: Option<String>,
}

/// Screenshot harness for checking the interface: TANDEM_SHOT=out.png, TANDEM_VIEW=page.
struct Shot {
    path: String,
    frames: u32,
    wait: u32,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, set: Settings) -> anyhow::Result<Self> {
        let ctx = cc.egui_ctx.clone();
        let c2 = ctx.clone();
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || c2.request_repaint());
        let (tx, rx) = std::sync::mpsc::channel();
        let mut set = set;
        schemes::upgrade_settings(&mut set);
        let t = Theme::new(&set);
        let font_pair = (set.ui_font.clone(), set.code_font.clone());
        theme::load_fonts(&ctx, &set.ui_font, &set.code_font, "");
        t.apply(&ctx, set.scale);
        let mut e = Engine::new(set, tx, wake.clone())?;
        if util::design_preview() && e.sessions.is_empty() { design::seed(&mut e)?; }
        if util::design_preview() {
            if e.set.demo_revision < 2 {design::seed_review(&mut e)?;}
            for (p, sample) in crate::api::PROVIDERS.iter().zip(["gpt-sample", "claude-sample", "gemini-sample", "grok-sample", "deepseek-sample", "mistral-sample", "groq-sample", "router-sample", "together-sample", "fireworks-sample", "jailbroken-sample", "custom-sample", "custom-2-sample"]) {
                e.models[p.agent.i()] = vec![ModelInfo { id:sample.into(),name:format!("{sample} (preview)"),..Default::default() }];
            }
        }
        let last = e.set.last_session.clone();
        let cur = e.idx(&last).map(|_| last).or_else(|| e.sessions.iter().find(|s| !s.archived).map(|s| s.id.clone()));
        if let Some(c) = &cur {
            e.open_chat(c);
            if let Some(i) = e.idx(c) {
                let cwd = e.sessions[i].cwd.clone();
                e.refresh_skills(&cwd);
            }
        }
        if !util::design_preview() && hook("TANDEM_OFFLINE").is_none() {
            #[cfg(any(windows, target_os = "linux"))]
            if e.set.check_updates && crate::updater::enabled() {
                e.updater.start(&ctx, e.set.install_updates);
            }
            for a in Agent::ALL {
                e.start(a);
            }
        }
        let eng = Arc::new(Mutex::new(e));
        engine::spawn(eng.clone(), rx, wake);
        let shot = hook("TANDEM_SHOT").map(|path| Shot { path, frames: 0, wait: hook("TANDEM_WAIT").and_then(|w| w.parse().ok()).unwrap_or(40) });
        let mut app = Self {
            eng, t, font_pair, style_dims: (0.,0.), last_view: None, entered: None, styled: false, cur, page: Page::Chat, search: String::new(), hits: vec![], search_focus: false,
            rename: None, confirm: None, new_open: false, new_q: String::new(), show_archived: false, chat: Default::default(), gallery: Default::default(),
            files: Default::default(), project: Default::default(), changes: Default::default(), browser: Default::default(), terms: Default::default(),
            prefs: Default::default(), notices: Default::default(), closing: false, momentum: Default::default(), shot, chat_w: 0.0, showing_inspector: false, workflow: false,
            index: Default::default(), picker: Default::default(),
            workflow_order: Default::default(),
            server: None,
        };
        match hook("TANDEM_VIEW").unwrap_or_default().as_str() {
            "changelog" => app.prefs.changelog = true,
            "git-hint" => {
                let mut e = app.eng.lock().unwrap();
                let cwd = e.sessions[0].cwd.clone();
                e.toasts.push(engine::Toast::checkpoint("The following paths are ignored by one of your .gitignore files: .vs Binaries DerivedDataCache Intermediate Saved hint: Use -f if you really want to add them. hint: Disable this message with git config set advice.addIgnoredFile false".into(),cwd));
            }
            "notices" => {
                app.prefs.command = Some(("Claude update".into(), "claude".into(), vec!["update".into()]));
                app.eng.lock().unwrap().toast("Project indexed · 240 searchable files",false);
            }
            "workflow" => app.workflow = true,
            "usage" => app.page = Page::Usage,
            "empty" => app.cur = Some(app.eng.lock().unwrap().create_talk()),
            "new" => app.new_open = true,
            "top" => app.chat.top = true,
            v if v.starts_with("prefs") => {
                app.page = Page::Prefs;
                use prefs::Tab::*;
                let i = v[5..].parse::<usize>().unwrap_or(0).min(13);
                app.prefs.tab = [Accounts, Defaults, Appearance, Fonts, Personality, Teamwork, Mcp, Skills, Phone, General, Addons, Editor, Alerts, Connections][i];
                app.prefs.preview = "Georgia".into();
                app.prefs.fonts_dirty = true;
            }
            _ => {}
        }
        #[cfg(feature="harness")]
        if util::design_preview() && let Some(index)=hook("TANDEM_SCHEME").and_then(|s|s.parse::<usize>().ok()) {
            let view=hook("TANDEM_SAMPLE").and_then(|s|s.parse().ok()).unwrap_or(0);
            app.prefs.editor.demo(&app.eng.lock().unwrap().set,index,view);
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
        #[cfg(feature = "harness")]
        if let (Some(at), Some(c)) = (hook("TANDEM_ASK"), &app.cur) {
            use crate::model::{Approval, Question};
            let mut e = app.eng.lock().unwrap();
            if let Some(i) = e.idx(c) {
                let q = |text: &str, opts: &[(&str, &str)], multi: bool, picked: Vec<usize>| Question {
                    id: text.into(), text: text.into(), multi, picked, other: String::new(),
                    options: opts.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
                };
                let mut questions = vec![
                    q("Which database should the save system use?", &[("SQLite (Recommended)", "One file next to the game, no server to run"), ("JSON files", "Simple and readable, but slower with many saves"), ("Cloud storage", "Saves follow the player, needs an account")], false, vec![0]),
                    q("Which platforms should it ship on first?", &[("Windows", ""), ("macOS", ""), ("Linux", ""), ("Steam Deck", "Needs controller-only menus")], true, vec![]),
                    q("Should old saves be migrated automatically?", &[("Yes, on first launch", "Back them up, then convert"), ("Ask the player", "Show a prompt with the choice")], false, vec![]),
                ];
                if at == "one" { questions.truncate(1); }
                e.sessions[i].approvals.push(Approval { agent: Agent::Claude, req: serde_json::json!(1), method: "test".into(), title: String::new(), detail: String::new(), raw: serde_json::Value::Null, questions });
                drop(e);
                if let Ok(n) = at.parse::<usize>() {
                    app.chat.test_question_page = Some(n);
                }
            }
        }
        #[cfg(feature = "harness")]
        if let Some(dir) = hook("TANDEM_BROWSE") {
            app.prefs.test_browse(&dir);
        }
        if let (Some(p), Some(c)) = (hook("TANDEM_ATTACH"), &app.cur) {
            let mut e = app.eng.lock().unwrap();
            if let Some(i) = e.idx(c) {
                e.sessions[i].attach.push(p);
            }
        }
        #[cfg(feature = "harness")]
        if util::design_preview() && let Some(view) = hook("TANDEM_OFFICE") && let Some(c) = &app.cur {
            let mut e = app.eng.lock().unwrap();
            if let Some(i) = e.idx(c) {
                let s = &mut e.sessions[i];
                s.run[0].state = engine::State::Working;
                s.run[0].started = Some(std::time::Instant::now());
                s.todos[0].push(("Checking the provider picker".into(), "in_progress".into()));
                s.run[1].state = engine::State::Working;
                s.run[1].asking = Some(Agent::Claude);
                s.handoff(Agent::Codex, Agent::Claude);
                if hook("TANDEM_STUDIO").is_some() {
                    s.run[1].asking = None;
                    s.run[1].subs.push(("preview-helper".into(), String::new()));
                    s.run[1].helper_labels.insert("preview-helper".into(), "Checking draft persistence".into());
                    s.todos[1].push(("Checking provider handoff".into(), "in_progress".into()));
                }
                if matches!(view.as_str(), "shared" | "many") {
                    s.work.active.push(crate::work::Prompt::new(engine::Outgoing {
                        target: Target::of(if view=="many" { &Agent::ALL } else { &Agent::ALL[..4] }),
                        text: "Office preview".into(), files: vec![],
                    }));
                }
            }
        }
        Ok(app)
    }

    fn select(&mut self, e: &mut Engine, id: &str) {
        e.open_chat(id);
        if let Some(i) = e.idx(id) {
            let cwd = e.sessions[i].cwd.clone();
            e.refresh_skills(&cwd);
            if self.server.as_ref().is_some_and(|k| *k != guild::server_of(&cwd)) {
                self.server = None;
            }
        }
        self.cur = Some(id.into());
        self.page = Page::Chat;
        e.set.last_session = id.into();
        e.set.save();
    }

    fn shortcuts(&mut self, ctx: &Context, e: &mut Engine) {
        let hit = |k: Key| ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, k));
        if hit(Key::N) {
            self.new_open = true;
        }
        if hit(Key::F) && self.page == Page::Chat && self.cur.is_some() {
            self.chat.find.open = true;
            self.chat.find.focus = true;
        }
        let narrow = ctx.content_rect().width() < theme::THREE_PANES;
        if hit(Key::K) {
            if narrow { e.set.dock_open=false; e.set.plan_open=false; }
            self.reveal_chats(e,true);
        }
        if hit(Key::B) {
            if self.page != Page::Chat || (narrow && (e.set.dock_open || e.set.plan_open)) {
                if narrow { e.set.dock_open=false; e.set.plan_open=false; }
                self.reveal_chats(e,false);
            } else {
                e.set.side_open = !e.set.side_open;
            }
        }
        if hit(Key::J) {
            e.set.term_open = !e.set.term_open;
        }
        if hit(Key::E) {
            self.page = Page::Chat;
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

    fn dock(&mut self, ui: &mut Ui, e: &mut Engine, si: usize) {
        let t = self.t;
        let mut d = match e.set.dock.as_str() {
            "changes" => 1,
            "browser" => 2,
            "project" => 3,
            _ => 0,
        };
        ui.horizontal(|ui| {
            ui.label(strong("Inspector", &t, 2.));
            ui.with_layout(Layout::right_to_left(Align::Center),|ui| {
                if icon(ui,&t,ic::X,"Close inspector (Ctrl+E)").clicked(){e.set.dock_open=false;}
            });
        });
        ui.add_space(4.);
        let tools = [("Files",ic::FOLDER_SIMPLE),("Changes",ic::GIT_BRANCH),("Browser",ic::GLOBE),("Project",ic::BOOK_OPEN)];
        let short = ui.available_width() < 6. + tools.iter().map(|(name,_)| ui.painter().layout_no_wrap((*name).into(),t.f(-1.),t.text).size().x + 22.).sum::<f32>();
        if short {
            ui.horizontal(|ui| {
                for (index, (name, glyph)) in tools.iter().enumerate() {
                    if icon_on(ui,&t,glyph,name,d==index).clicked(){d=index;}
                }
                ui.label(txt(tools[d].0,&t,-1.,t.muted));
            });
        } else {
            segmented(ui, &t, "dock", &mut d, &[(0, "Files", t.accent), (1, "Changes", t.accent), (2, "Browser", t.accent), (3, "Project", t.accent)]);
        }
        ui.add_space(4.0);
        let tool = ["files", "changes", "browser", "project"][d];
        if e.set.dock != tool { e.set.dock = tool.into(); }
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
        let cwd = e.sessions[si].cwd.clone();
        if !gallery::supported(std::path::Path::new(p)) {
            e.set.dock = "files".into();
            e.set.dock_open = true;
        }
        self.files.open_path(&cwd, p);
    }

    fn new_chat(&mut self, ctx: &Context, e: &mut Engine) {
        let t = self.t;
        let mut go: Option<String> = None;
        let mut talk = false;
        let style = Frame::window(&ctx.global_style());
        let m = Modal::new(Id::unique("new-chat")).frame(style).backdrop_color(Color32::from_black_alpha(148)).show(ctx, |ui| dialog_body(ui, 488., |ui| {
            ui.horizontal(|ui| {
                ui.label(strong("New chat", &t, 6.));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(ui, &t, ic::X, "Close").clicked() { ui.close(); }
                });
            });
            ui.add_space(8.);
            (go, talk) = navigation::start_actions(ui,&t);
            ui.add_space(8.);
            ui.label(strong("Projects",&t,0.));
            let r=ui.add(TextEdit::singleline(&mut self.new_q).align(egui::Align2::LEFT_CENTER).hint_text("Find a project or paste a folder path")
                .desired_width(f32::INFINITY).margin(Margin::symmetric(12,8)));
            if self.picker.update(ui, &e.set, &self.new_q) { r.request_focus(); }
            let list = &self.picker;
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !list.matches.is_empty() {
                go=Some(list.entry(0).0.to_owned());
            }
            let row_height = theme::snap(2. * t.size + 24.);
            let height = (ctx.content_rect().height()-296.).clamp(row_height,328.);
            if list.matches.is_empty() {
                let msg = if list.scanning() { "Looking for projects…" }
                    else if self.new_q.trim().is_empty() { "Recent folders will appear here." }
                    else { "No matching folders" };
                ui.add_space(4.);
                ui.label(txt(msg,&t,-1.,t.muted));
            } else {
                ui.spacing_mut().item_spacing.y=4.;
                ScrollArea::vertical().max_height(height).auto_shrink([false,true]).show_rows(ui, row_height, list.matches.len(), |ui,range| {
                    for pos in range {
                        let (path, glyph) = list.entry(pos);
                        let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(),row_height),Sense::click());
                        let k = anim(ui,&t,response.id,response.hovered() || response.has_focus());
                        ui.painter().rect_filled(rect,t.r(),t.hover().gamma_multiply(k));
                        ui.painter().text(rect.left_center()+vec2(18.,0.),Align2::CENTER_CENTER,glyph,FontId::proportional(18.),theme::mix(t.muted,t.accent,k));
                        navigation::clipped(ui,&util::base_name(path),rect.left_center()+vec2(40.,-row_height * 0.2),rect.width()-52.,t.b(-0.5),t.text);
                        navigation::clipped(ui,path,rect.left_center()+vec2(40.,row_height * 0.2),rect.width()-52.,t.f(-2.),t.muted);
                        focus_ring(ui, &t, &response);
                        response.widget_info(||WidgetInfo::labeled(Role::Button,true,path));
                        if response.on_hover_text(path).clicked() {go=Some(path.to_owned());}
                    }
                });
            }
        }));
        if talk || go.is_some() {
            if self.start_chat(e, go) {
                self.new_open=false;
            }
        } else if m.should_close() {
            self.new_open=false;
        }
        if !self.new_open {
            self.picker=Default::default();
            self.new_q.clear();
        }
    }

    fn start_chat(&mut self, e:&mut Engine, folder: Option<String>) -> bool {
        let id=match folder {
            Some(p) if std::path::Path::new(&p).is_dir() => e.create(&p),
            Some(_) => {
                e.toast("That folder could not be opened",true);
                return false;
            }
            None => e.create_talk(),
        };
        self.search.clear();
        self.hits.clear();
        self.workflow=false;
        self.chat.focus=true;
        self.select(e,&id);
        true
    }

    fn dialogs(&mut self, ctx: &Context, e: &mut Engine) {
        let t = self.t;
        let mut done = false;
        match &self.confirm {
            Some(Confirm::Delete(id, title)) => {
                let m = Modal::new(Id::unique("del")).frame(Frame::window(&ctx.global_style())).show(ctx, |ui| dialog_body(ui, 380., |ui| {
                    ui.label(strong(format!("Delete “{}”?", util::clip(title, 60)), &t, 2.0));
                    ui.add(Label::new(txt("The chat is removed from Tandem for good. Files the agents changed stay as they are.", &t, -0.5, t.muted)).wrap());
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if danger(ui, &t, "Delete").clicked() {
                            e.delete(id);
                            if self.cur.as_deref() == Some(id) {
                                self.cur = e.sessions.iter().find(|s| !s.archived).map(|s| s.id.clone());
                                if let Some(c) = &self.cur {
                                    e.open_chat(c);
                                }
                            }
                            done = true;
                        }
                        if plain(ui, &t, "Cancel").clicked() {
                            done = true;
                        }
                    });
                }));
                done |= m.should_close();
            }
            Some(Confirm::Close) => {
                let n = e.sessions.iter().filter(|s| s.any_busy()).count();
                let m = Modal::new(Id::unique("quit")).frame(Frame::window(&ctx.global_style())).show(ctx, |ui| dialog_body(ui, 380., |ui| {
                    ui.label(strong("Agents are still working", &t, 2.0));
                    ui.add(Label::new(txt(format!("Closing stops {n} running {}. The chats are saved and can be continued later.", if n == 1 { "chat" } else { "chats" }), &t, -0.5, t.muted)).wrap());
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        if danger(ui, &t, "Stop and close").clicked() {
                            self.closing = true;
                            ctx.send_viewport_cmd(ViewportCommand::Close);
                            done = true;
                        }
                        if plain(ui, &t, "Keep working").clicked() {
                            done = true;
                        }
                    });
                }));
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
        if self.prefs.changelog && !self.new_open && self.confirm.is_none() {
            self.prefs.changelog = notifications::changelog(ctx, &t, e);
        }
        if !self.prefs.changelog && !self.new_open && self.confirm.is_none() {
            self.notices.show(ctx, &t, e, &mut self.prefs);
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
    fn raw_input_hook(&mut self, ctx: &Context, input: &mut RawInput) {
        if !self.t.smooth {
            scroll::direct(input);
        } else {
            let now = input.time.unwrap_or_else(|| ctx.input(|i| i.time));
            if self.momentum.apply(input, now) { ctx.request_repaint(); }
        }
    }

    fn clear_color(&self, _visuals: &Visuals) -> [f32; 4] {
        self.t.bg.to_normalized_gamma_f32()
    }

    fn ui(&mut self, root: &mut Ui, frame: &mut eframe::Frame) {
        let ctx = root.ctx().clone();
        let arc = self.eng.clone();
        let mut g = arc.lock().unwrap();
        let e: &mut Engine = &mut g;
        #[cfg(any(windows, target_os = "linux"))]
        {
            if let Some((message, error)) = e.updater.poll() {
                e.toast(message, error);
            }
            if !self.closing && e.updater.restart_pending() && !e.sessions.iter().any(|s| s.any_busy()) {
                match e.updater.launch_update() {
                    Ok(()) => {
                        self.closing = true;
                        ctx.send_viewport_cmd(ViewportCommand::Close);
                        return;
                    }
                    Err(err) => e.toast(format!("Could not restart Tandem · {err}"), true),
                }
            }
        }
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
        let draft = self.prefs.editor.preview();
        let next = draft.map_or_else(|| Theme::new(&e.set), |(_, theme)| theme);
        let dims = (e.set.scale, next.chat_width);
        if self.t != next || self.style_dims != dims || !self.styled {
            self.style_dims = dims;
            self.styled = true;
            self.t = next;
            self.t.apply(&ctx, e.set.scale);
            theme::title_bar(frame, &self.t);
            self.chat.reset_heights();
        }
        let fonts = draft.map_or((&e.set.ui_font, &e.set.code_font), |(look, _)| (&look.ui_font, &look.code_font));
        if std::mem::take(&mut self.prefs.fonts_dirty) || self.font_pair.0 != *fonts.0 || self.font_pair.1 != *fonts.1 {
            self.font_pair = (fonts.0.clone(), fonts.1.clone());
            theme::load_fonts(&ctx, fonts.0, fonts.1, &self.prefs.preview);
            self.chat.reset_heights();
        }
        if self.prefs.editor.banner(root, &mut e.set, self.page == Page::Prefs && self.prefs.tab == prefs::Tab::Editor) {
            self.page = Page::Prefs;
            self.prefs.tab = prefs::Tab::Editor;
        }
        if !self.gallery.active() && !self.new_open && !self.prefs.changelog && self.confirm.is_none() {
            self.shortcuts(&ctx, e);
            if self.page == Page::Chat && !self.new_open { self.drops(&ctx, e); }
        }
        if let Some(d) = e.show.take() {
            e.set.dock = d;
            e.set.dock_open = true;
        }
        let attention = std::mem::take(&mut e.attention);
        let finished = std::mem::take(&mut e.completed_reply);
        if (attention || finished) && e.set.notify && !ctx.input(|i| i.viewport().focused.unwrap_or(true)) {
            ctx.send_viewport_cmd(ViewportCommand::RequestUserAttention(UserAttentionType::Informational));
        }
        if let Some(view) = self.prefs.editor.open_view.take() {
            self.page = match view {
                3 => Page::Usage,
                4 => { self.prefs.tab=prefs::Tab::Appearance; Page::Prefs }
                _ => {
                    self.chat.office.open=false;
                    self.chat.find.open=false;
                    self.chat.preview_studio=Some(view==1);
                    Page::Chat
                }
            };
        }
        scroll::update(&ctx, e.set.middle_scroll);
        self.workspace_view(root, e);
        scroll::paint(&ctx, &self.t);
        if let Some(path)=self.files.media.take(){gallery::request(&ctx,Some(path));}
        #[cfg(feature="harness")]
        if util::design_preview() && self.shot.as_ref().is_some_and(|s|s.frames==3) && let Some(path)=hook("TANDEM_MEDIA"){
            gallery::request(&ctx,Some(path.into()));
        }
        let active=if self.page==Page::Chat {self.cur.as_deref().and_then(|id|e.idx(id))}else{None};
        self.gallery.show(&ctx,&self.t,e,active);
        #[cfg(any(windows, all(unix, not(target_os = "macos"), feature = "voice")))]
        {
            let active = self.cur.as_deref().filter(|id| self.page == Page::Chat && e.idx(id).is_some());
            let result = e.voice.poll(active);
            if result.is_some() {
                ctx.request_repaint();
            }
            match result {
                Some(Ok(text)) if text.is_empty() => e.toast("Whisper is ready. Click the microphone to dictate.", false),
                Some(Ok(text)) => {
                    if let Some(i) = active.and_then(|id| e.idx(id)) {
                        let edit = Id::unique(("composer-text", &e.sessions[i].id));
                        let draft = &mut e.sessions[i].draft;
                        if !draft.is_empty() && !draft.ends_with(char::is_whitespace) {
                            draft.push(' ');
                        }
                        draft.push_str(&text);
                        if let Some(mut state) = TextEdit::load_state(&ctx, edit) {
                            let end = text::CCursor::new(draft.chars().count());
                            state.cursor.set_char_range(Some(text::CCursorRange::one(end)));
                            TextEdit::store_state(&ctx, edit, state);
                        }
                        self.chat.focus = true;
                    }
                }
                Some(Err(err)) => e.toast(format!("Dictation · {err:#}"), true),
                None => (),
            }
            if !matches!(e.voice.phase, crate::voice::Phase::Idle) {
                ctx.request_repaint_after(std::time::Duration::from_millis(100));
            }
        }
        if self.page != Page::Chat || self.cur.is_none() || !self.chat.office.open {
            self.chat.office.hide();
        }
        self.dialogs(&ctx, e);
        if let Some(cue) = e.sounds.take(&e.set) && !util::design_preview() && !cfg!(test) {
            cue.play();
        }
        if let Some(notifications::Command { title, exe, args, cwd }) = self.prefs.run.take() {
            e.set.term_open = true;
            let a: Vec<&str> = args.iter().map(String::as_str).collect();
            self.terms.open(&ctx, &exe, &a, &cwd, Some(&title));
        }
        if let Some(r) = ctx.input(|i| i.viewport().inner_rect)
            && r.width() > 400.0
        {
            e.set.window = [r.width(), r.height()];
        }
        if let Some(s) = &mut self.shot {
            if hook("TANDEM_WIDTHS").is_some() && s.frames % 30 == 5 {
                use std::io::Write;
                let w = |n: &str| PanelState::load(&ctx, root.scope_id().with(n)).map(|p| p.size());
                if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(util::state_dir().join("widths.txt")) {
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
        self.chat.office.shutdown();
        self.eng.lock().unwrap().shutdown();
    }
}

#[cfg(all(test, feature = "harness"))]
#[test]
fn workspace_interactions() {
    // Keep the test's database, worker threads, and offline flag in a private
    // process. The parent test suite may be running other engine tests.
    if std::env::var_os("TANDEM_TEST_UI_PROCESS").is_none() {
        let data = std::env::temp_dir().join(format!("tandem-ui-{}", uuid::Uuid::new_v4()));
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        for (key, _) in std::env::vars_os() {
            if key.to_string_lossy().starts_with("TANDEM_") {
                command.env_remove(key);
            }
        }
        let status = command.args(["--exact", "ui::workspace_interactions", "--nocapture"])
            .env("TANDEM_TEST_UI_PROCESS", "1")
            .env("TANDEM_DATA", &data)
            .env("TANDEM_OFFLINE", "1")
            .status().unwrap();
        std::fs::remove_dir_all(data).unwrap();
        assert!(status.success());
        return;
    }
    assert_eq!(hook("TANDEM_OFFLINE").as_deref(), Some("1"));
    assert!(!std::path::Path::new(&std::env::var_os("TANDEM_DATA").unwrap()).exists());
    let ctx = Context::default();
    let cc = eframe::CreationContext::_new_kittest(ctx.clone());
    let mut app = App::new(&cc, Settings::default()).unwrap();
    let frame = std::cell::RefCell::new(eframe::Frame::_new_kittest());
    let time = std::cell::Cell::new(0.);
    let draw = |app: &mut App, events| {
        time.set(time.get() + 1. / 60.);
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1050., 720.))),
            time: Some(time.get()),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut frame.borrow_mut()));
        // There is no GPU in this interaction test.
        output.textures_delta.clear();
    };
    for _ in 0..3 { draw(&mut app, vec![]); }
    let click = |app: &mut App, x, y| {
        let pos = pos2(x,y);
        draw(app,vec![Event::PointerMoved(pos)]);
        for pressed in [true,false] {
            draw(app,vec![Event::PointerButton {
                pos, pressed, button:PointerButton::Primary, modifiers:Modifiers::NONE,
            }]);
        }
        for _ in 0..16 { draw(app,vec![]); }
    };
    click(&mut app, 90., 78.);
    assert!(app.new_open);
    click(&mut app, 660., 320.);
    assert!(!app.new_open);
    let first = app.cur.clone().expect("Just talk created a chat");
    assert!(app.eng.lock().unwrap().sessions[0].cfg.talk);
    #[cfg(any(windows, all(unix, not(target_os = "macos"), feature = "voice")))]
    {
        let mut e = app.eng.lock().unwrap();
        e.sessions[0].draft = "Please".into();
        e.voice.mock_transcript(first.clone(), "review this.");
        drop(e);
        click(&mut app, 400., 40.);
        let mut e = app.eng.lock().unwrap();
        assert_eq!(e.sessions[0].draft, "Please review this.");
        assert!(!e.sessions[0].any_busy());
        e.sessions[0].draft.clear();
    }
    click(&mut app, 245., 28.);
    assert!(!app.eng.lock().unwrap().set.side_open);
    assert!(app.chat_w > 960.);
    click(&mut app, 28., 118.);
    assert!(app.eng.lock().unwrap().set.side_open);
    click(&mut app, 90., 78.);
    click(&mut app, 660., 320.);
    assert_ne!(app.cur.as_deref(), Some(first.as_str()));
    click(&mut app, 96., 245.);
    assert_eq!(app.cur.as_deref(), Some(first.as_str()));
    // The chat row opens the same action menu at the pointer in either density.
    let pos = pos2(96., 245.);
    for pressed in [true, false] {
        draw(&mut app, vec![Event::PointerButton {
            pos, pressed, button: PointerButton::Secondary, modifiers: Modifiers::NONE,
        }]);
    }
    for _ in 0..5 { draw(&mut app, vec![]); }
    let pin = ctx.data(|d| d.get_temp::<Pos2>(Id::unique(("test-target", "Pin")))).expect("chat context menu");
    click(&mut app, pin.x, pin.y);
    {
        let e = app.eng.lock().unwrap();
        assert!(e.sessions[e.idx(&first).unwrap()].pinned);
    }
    // An offer opens the office without changing the run, and the toolbar can reopen it.
    {
        let mut e = app.eng.lock().unwrap();
        let i = e.idx(&first).unwrap();
        let s = &mut e.sessions[i];
        s.run[Agent::Claude.i()].state = engine::State::Working;
        s.run[Agent::GeminiCli.i()].state = engine::State::Starting;
        s.run[Agent::Claude.i()].asking = Some(Agent::OpenRouter);
        let visible = app.chat.office.roster(s);
        assert!(visible.contains(&Agent::GeminiCli) && visible.contains(&Agent::OpenRouter));
        let old = s.cfg.target;
        s.cfg.target = Target::of(&Agent::ALL);
        assert_eq!(app.chat.office.roster(s), Agent::ALL);
        s.cfg.target = old;
    }
    click(&mut app, 400., 40.);
    let target = |label: &str| ctx.data(|d| d.get_temp::<Pos2>(Id::unique(("test-target", label))))
        .unwrap_or_else(|| panic!("Missing control: {label}"));
    let activate = |app: &mut App, label: &str| {
        // Layout can change between clicks when a preference changes.
        for _ in 0..3 { draw(app, vec![]); }
        let pos = target(label);
        click(app, pos.x, pos.y);
    };
    activate(&mut app, "Watch live");
    assert!(app.chat.office.open, "Watch live opens the office");
    activate(&mut app, "Back to chat");
    assert!(!app.chat.office.open);
    activate(&mut app, "More chat tools");
    activate(&mut app, "Team office");
    assert!(app.chat.office.open);
    activate(&mut app, "More chat tools");
    activate(&mut app, "Close team office");
    assert!(!app.chat.office.open);
    activate(&mut app, "Studio");
    assert!(app.chat.studio.open);
    assert!(!app.chat.office.open);
    activate(&mut app, "Studio");
    assert!(!app.chat.studio.open);
    {
        let mut e = app.eng.lock().unwrap();
        let i = e.idx(&first).unwrap();
        assert!(e.sessions[i].busy(Agent::Claude));
        e.sessions[i].run = Default::default();
    }
    {
        let mut e = app.eng.lock().unwrap();
        e.set.compact = true;
        e.set.tools_collapsed = true;
    }
    activate(&mut app, "More chat tools");
    activate(&mut app, "Save states");
    assert!(app.chat.more == chat::More::Saves, "pages open inside the same menu");
    activate(&mut app, "Chat tools");
    activate(&mut app, "Show toolbar");
    assert!(!app.eng.lock().unwrap().set.tools_collapsed);
    activate(&mut app, "More chat tools");
    activate(&mut app, "Hide toolbar");
    assert!(app.eng.lock().unwrap().set.tools_collapsed);
    {
        let mut e = app.eng.lock().unwrap();
        e.set.compact = false;
        e.set.tools_collapsed = false;
    }
    activate(&mut app, "Plan and team");
    assert!(app.eng.lock().unwrap().set.plan_open);
    assert!(app.chat_w < 500.);
    click(&mut app, 81., 690.);
    assert!(app.page == Page::Prefs);
    click(&mut app, 28., 28.);
    assert!(app.page == Page::Chat);
    {
        let mut e = app.eng.lock().unwrap();
        let i = e.idx(&first).unwrap();
        for n in 0..100 {
            e.sessions[i].items.push(Item::new(Author::User, Body::Text {
                text: format!("Message {n} {}", "wrapped text ".repeat(n % 11)),
                to: None, files: vec![], peer: false,
            }));
        }
    }
    let wheel = |delta| Event::MouseWheel {
        unit: MouseWheelUnit::Point, delta: vec2(0., delta), modifiers: Modifiers::NONE,
        phase: TouchPhase::Move, source: MouseWheelSource::Unknown,
    };
    for _ in 0..5 { draw(&mut app, vec![]); }
    let (rect, height, _) = app.chat.test_scroll.unwrap();
    assert!(height > 5000.);
    draw(&mut app, vec![Event::PointerMoved(rect.center())]);
    draw(&mut app, vec![wheel(750.)]);
    for _ in 0..60 { draw(&mut app, vec![]); }
    let bottom = height - rect.height();
    assert!(app.chat.test_scroll.unwrap().2 < bottom - 100.);
    let pos = rect.center_bottom() - vec2(0., 30.);
    draw(&mut app, vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        draw(&mut app, vec![Event::PointerButton { pos, pressed, button: PointerButton::Primary, modifiers: Modifiers::NONE }]);
    }
    for _ in 0..10 { draw(&mut app, vec![]); }
    let (_, after, offset) = app.chat.test_scroll.unwrap();
    assert!((after - height).abs() < 2. && (offset - bottom).abs() < 2., "{height} -> {after}, {offset} vs {bottom}");
    draw(&mut app, vec![Event::PointerMoved(rect.center()), wheel(60.)]);
    for _ in 0..30 { draw(&mut app, vec![]); }
    let moved = bottom - app.chat.test_scroll.unwrap().2;
    assert!((5.0..120.0).contains(&moved), "scrolled {moved} points");
    let middle = |pressed| Event::PointerButton {
        pos: rect.center(), pressed, button: PointerButton::Middle, modifiers: Modifiers::NONE,
    };
    draw(&mut app,vec![middle(true)]);
    draw(&mut app,vec![middle(false)]);
    draw(&mut app,vec![Event::PointerMoved(rect.center()-vec2(0.,150.))]);
    for _ in 0..50 {draw(&mut app,vec![]);}
    draw(&mut app,vec![middle(true)]);
    draw(&mut app,vec![middle(false)]);
    let saved = app.chat.test_scroll.unwrap().2;
    assert!(saved < bottom - 500., "middle mouse autoscroll should move the transcript");
    let current = app.cur.clone().unwrap();
    let other = app.eng.lock().unwrap().create_talk();
    app.cur = Some(other);
    draw(&mut app,vec![]);
    app.cur = Some(current);
    for _ in 0..5 { draw(&mut app,vec![]); }
    assert!((app.chat.test_scroll.unwrap().2 - saved).abs() < 3., "chat scroll should resume");
    {
        app.prefs.changelog = true;
        for _ in 0..4 { draw(&mut app, vec![]); }
        assert!(app.prefs.changelog);
        app.prefs.changelog = false;
        let cmd = if cfg!(windows) {
            ("cmd.exe".into(), vec!["/d".into(), "/c".into(), "echo".into(), "tandem-toast".into()])
        } else {
            ("/bin/sh".into(), vec!["-c".into(), "echo tandem-toast".into()])
        };
        app.prefs.command = Some(("Test command".into(), cmd.0, cmd.1));
        for _ in 0..5 { draw(&mut app, vec![]); }
        assert!(app.terms.tabs.is_empty());
        let pos = target("Run command");
        draw(&mut app, vec![Event::PointerMoved(pos)]);
        for pressed in [true,false] {
            draw(&mut app, vec![Event::PointerButton { pos, pressed, button:PointerButton::Primary, modifiers:Modifiers::NONE }]);
        }
        for _ in 0..5 { draw(&mut app, vec![]); }
        assert_eq!(app.terms.tabs.len(), 1, "{}", app.terms.error);
        assert_eq!(app.terms.tabs[0].title, "Test command");
        for _ in 0..100 {
            if *app.terms.tabs[0].dead.lock().unwrap() { break; }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(app.terms.tabs[0].parser.lock().unwrap().screen().contents().contains("tandem-toast"));
    }
    app.eng.lock().unwrap().shutdown();
}
