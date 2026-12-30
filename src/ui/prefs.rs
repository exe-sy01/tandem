//! Settings pages.
use super::chat::efforts;
use super::theme::{self, Theme, mix};
use super::widgets::*;
use crate::engine::Engine;
use crate::model::*;
use crate::settings::PERSONAS;
use crate::util;
use egui::*;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum Tab {
    #[default]
    Accounts,
    Local,
    Connections,
    Defaults,
    Appearance,
    Fonts,
    Personality,
    Teamwork,
    Mcp,
    Skills,
    Addons,
    Phone,
    General,
    Editor,
    Alerts,
}
const TABS: [(Tab, &str, &str); 15] = [
    (Tab::Accounts, ic::USER_CIRCLE, "Accounts"),
    (Tab::Local, ic::CPU, "Local models"),
    (Tab::Connections, ic::PLUGS_CONNECTED, "Connections"),
    (Tab::General, ic::GEAR_SIX, "General"),
    (Tab::Appearance, ic::DESKTOP, "Appearance"),
    (Tab::Editor, ic::PALETTE, "Theme editor"),
    (Tab::Alerts, ic::BELL, "Notifications"),
    (Tab::Fonts, ic::TEXT_AA, "Fonts"),
    (Tab::Phone, ic::DEVICE_MOBILE, "Phone"),
    (Tab::Defaults, ic::SLIDERS_HORIZONTAL, "Chat defaults"),
    (Tab::Personality, ic::SMILEY, "Personality"),
    (Tab::Teamwork, ic::CHATS, "Teamwork"),
    (Tab::Mcp, ic::PLUGS_CONNECTED, "MCP servers"),
    (Tab::Skills, ic::LIGHTNING, "Skills"),
    (Tab::Addons, ic::STOREFRONT, "Add-ons"),
];

#[derive(Default)]
pub struct Prefs {
    pub(super) editor: super::editor::Editor,
    search: String,
    pub changelog: bool,
    pub command: Option<(String, String, Vec<String>)>,
    pub tab: Tab,
    pub(super) local: local::Page,
    last: Option<Tab>,
    entered: Option<f64>,
    pub(super) show_api: bool,
    selected_agent: Option<Agent>,
    cli_details: Option<Agent>,
    api_provider: Option<Agent>,
    api_key: String,
    api_url: String,
    /// The provider whose settings are open.
    api_details: Option<Agent>,
    fonts: Arc<Mutex<Option<Vec<(String, bool)>>>>,
    font_q: String,
    mono_only: bool,
    pub preview: String,
    sample: String,
    add: AddMcp,
    remove: Option<McpRow>,
    skill_q: String,
    edit: Option<(SkillRow, String, String)>,
    new_skill: Option<(Agent, String, String)>,
    /// A command the app should run in a terminal tab: (title, exe, args).
    pub(super) run: Option<super::notifications::Command>,
    pub fonts_dirty: bool,
    addons: Addons,
}

/// Skills fetched from a GitHub link, waiting for the user to pick and install them.
#[derive(Default)]
struct Addons {
    services: ServiceBrowser,
    category: Category,
    search: String,
    link: String,
    job: Option<(String, Arc<Mutex<Option<Result<Vec<crate::catalog::Found>, String>>>>)>,
    found: Option<(String, Vec<crate::catalog::Found>, Vec<bool>)>,
    err: String,
    to: Option<Target>,
    /// The skill shown in full in the browse window, and its filter.
    sel: usize,
    preview_files: Option<(usize, String)>,
    filter: String,
    installing: Option<Arc<Mutex<Option<(String, bool)>>>>,
}

#[derive(Default, Clone, Copy, PartialEq)]
enum Category {
    #[default]
    General,
    Animation,
    GameStudio,
    Services,
    Tools,
}

#[derive(Default)]
struct ServiceBrowser {
    query: String,
    pending: Option<std::sync::mpsc::Receiver<Result<crate::services::Results, String>>>,
    result: Option<Result<crate::services::Results, String>>,
}

impl ServiceBrowser {
    fn show(&mut self, ui: &mut Ui, t: &Theme) {
        ui.horizontal_wrapped(|ui| {
            ui.hyperlink_to("Public APIs", "https://github.com/public-apis/public-apis");
            ui.hyperlink_to("Free for Dev", "https://github.com/ripienaar/free-for-dev");
        });
        ui.label(txt("Agents can search these directories on demand. Check provider terms and free limits before use.", t, -1.5, t.muted));
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                reply => {
                    self.result = Some(reply.unwrap_or_else(|_| Err("Search interrupted".into())));
                    self.pending = None;
                }
            }
        }
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            let field = ui.add_enabled(self.pending.is_none(), TextEdit::singleline(&mut self.query).align(egui::Align2::LEFT_CENTER)
                .hint_text("Try weather no key, maps or PostgreSQL").desired_width(300.0));
            if field.changed() { self.result = None; }
            if self.pending.is_some() {
                ui.label("Searching…");
            } else if plain(ui, t, "Search").clicked() || (field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))) {
                let (tx, rx) = std::sync::mpsc::channel();
                let query = self.query.clone();
                let ctx = ui.ctx().clone();
                self.pending = Some(rx);
                self.result = None;
                std::thread::spawn(move || {
                    let _ = tx.send(crate::services::search(&query, "all", 12));
                    ctx.request_repaint();
                });
            }
        });
        match &self.result {
            None => {}
            Some(Err(msg)) => { ui.label(txt(msg, t, -1.0, t.bad)); }
            Some(Ok(data)) => {
                for warning in &data.warnings { ui.label(txt(warning, t, -1.0, t.muted)); }
                if data.matches.is_empty() { ui.label("No matches. Try a broader keyword."); }
                for entry in &data.matches {
                    ui.add_space(4.0);
                    card(ui, t, |ui| {
                        ui.set_width(ui.available_width());
                        ui.hyperlink_to(strong(&entry.name, t, 0.0), &entry.url);
                        let auth = entry.auth.as_ref().map(|a| format!(" · Auth {a}")).unwrap_or_default();
                        ui.label(txt(format!("{} · {}{auth}", entry.source, entry.category), t, -2.0, t.muted));
                        ui.add(Label::new(txt(&entry.description, t, -1.0, t.text)).wrap());
                    });
                }
            }
        }
    }
}

struct AddMcp {
    open: bool,
    name: String,
    http: bool,
    target: String,
    args: String,
    env: String,
    to: Target,
    err: String,
}
impl Default for AddMcp {
    fn default() -> Self {
        Self { open: false, name: String::new(), http: false, target: String::new(), args: String::new(), env: String::new(), to: Target::PAIR, err: String::new() }
    }
}

fn matches_page(tab: Tab, label: &str, query: &str) -> bool {
    if query.trim().is_empty() { return true; }
    let words = match tab {
        Tab::Editor => "colors colours theme preview custom import export palette typography radius border agent background pattern randomise",
        Tab::Appearance => "theme randomise layout motion animations scrolling smooth wheel middle click scale compact width pixel companions characters pets",
        Tab::Alerts => "alert audio sound effects flash taskbar attention approval notification completion",
        Tab::General => "update changelog enter thinking commands project terminal shell chat backup",
        Tab::Connections => "grok bots bridge cloudflare tunnel automatic reports connection callback",
        Tab::Local => "llama.cpp airllm models gguf gpu vram hugging face download offline",
        Tab::Accounts => "api keys url login providers connection models",
        Tab::Defaults => "model effort default permissions",
        Tab::Fonts => "typeface size code text",
        Tab::Phone => "remote mobile",
        Tab::Teamwork => "agents shared context",
        Tab::Mcp => "tools server",
        Tab::Addons => "extensions plugins",
        Tab::Skills => "extensions",
        Tab::Personality => "instructions persona",
    };
    format!("{label} {words}").to_lowercase().contains(&query.trim().to_lowercase())
}

impl Prefs {
    fn navigation(&mut self, ui: &mut Ui, t: &Theme) {
        let width = (t.size * 13.5).clamp(196.0, 248.0);
        if ui.available_width() < width + theme::MEDIUM {
            Panel::top("settings-compact").show_separator_line(true)
                .frame(Frame::new().fill(t.panel).inner_margin(Margin::symmetric(16, 8))).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(strong("Settings", t, 2.0));
                        let (_, glyph, label) = TABS.iter().find(|x| x.0 == self.tab).unwrap();
                        ComboBox::from_id_salt("settings-menu").width((ui.available_width() - 4.0).min(width))
                            .selected_text(format!("{glyph}  {label}")).show_choices(ui, |ui| {
                                ui.add(TextEdit::singleline(&mut self.search).align(egui::Align2::LEFT_CENTER).hint_text("Find settings"));
                                for (tab, g, label) in TABS {
                                    if !matches_page(tab,label,&self.search) { continue; }
                                    ui.selectable_value(&mut self.tab, tab, format!("{g}  {label}"));
                                }
                            });
                    });
                });
            return;
        }
        Panel::left("settings-nav").exact_size(width).resizable(false).show_separator_line(!t.halo)
            .frame(Frame::new().fill(if t.halo { Color32::TRANSPARENT } else { t.panel }).inner_margin(Margin::symmetric(12, 24))).show(ui, |ui| {
                ScrollArea::vertical().id_salt("settings-sections").auto_shrink([false, false]).show(ui, |ui| {
                    let origin = ui.cursor().top();
                    let highlight = ui.painter().add(Shape::Noop);
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.label(strong("  Settings", t, 6.0));
                    ui.add_space(8.);
                    ui.add(TextEdit::singleline(&mut self.search).align(egui::Align2::LEFT_CENTER).hint_text("Find settings").desired_width(f32::INFINITY));
                    if !self.search.is_empty() {
                        if plain(ui, t, "Clear search").clicked() { self.search.clear(); }
                        if !TABS.iter().any(|(tab,_,name)| matches_page(*tab,name,&self.search)) {
                            ui.label(txt("No matching pages", t, -1., t.muted));
                        }
                    }
                    for (tab, g, label) in TABS {
                        if !matches_page(tab,label,&self.search) { continue; }
                        let group = match tab {
                            Tab::Accounts => Some("Workspace"),
                            Tab::Appearance => Some("Personalisation"),
                            Tab::Phone => Some("Devices"),
                            Tab::Defaults => Some("Agents"),
                            Tab::Mcp => Some("Extensions"),
                            _ => None,
                        };
                        if let Some(group) = group && self.search.is_empty() {
                            ui.add_space(16.0);
                            ui.label(RichText::new(format!("   {}", group.to_uppercase())).font(t.b(-2.5)).color(t.muted));
                            ui.add_space(4.0);
                        }
                        let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), t.size + 22.0), Sense::click());
                        if r.clicked() { self.tab = tab; }
                        let on = self.tab == tab;
                        let hot = anim(ui, t, r.id, r.hovered() || r.has_focus());
                        let active = anim(ui, t, r.id.with("selected"), on);
                        if on {
                            let row = super::motion::glide(ui, t, ui.scope_id().with("highlight"), Id::unique(("settings-page", label)), rect, origin);
                            ui.painter().set(highlight, Shape::rect_filled(row, t.r_small(), if t.halo { t.active_nav } else { mix(t.panel, t.accent, 0.14) }));
                        }
                        let ink = mix(mix(t.muted, t.text, hot), t.accent, active);
                        ui.painter().rect_filled(rect, t.r_small(), t.raised.gamma_multiply(hot * (1. - active)));
                        ui.painter().text(rect.left_center() + vec2(20.0, 0.0), Align2::CENTER_CENTER, g, t.f(2.0), ink);
                        ui.painter().text(rect.left_center() + vec2(39.0, 0.0), Align2::LEFT_CENTER, label, t.b(-0.5), ink);
                        focus_ring(ui, t, &r);
                        r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, label));
                    }
                });
            });
    }

    pub fn show(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, cwd: &str) {
        self.navigation(ui, t);
        if self.last != Some(self.tab) {
            self.entered = (t.anim && self.last.is_some()).then(|| ui.input(|i| i.time));
            self.last = Some(self.tab);
            match self.tab {
                Tab::Mcp => e.refresh_mcp(cwd),
                Tab::Skills => e.refresh_skills(cwd),
                Tab::Addons => {
                    e.refresh_skills(cwd);
                    e.refresh_mcp(cwd);
                }
                _ => {}
            }
        }
        // Hover motion alone never edits preferences. Avoid serialising the full settings
        // document on pointer movement and each animated frame.
        let editing = ui.input(|i| i.pointer.any_down() || i.pointer.any_released()
            || i.events.iter().any(|ev| !matches!(ev, Event::PointerMoved(_) | Event::MouseMoved(_))));
        let before = editing.then(|| serde_json::to_string(&e.set).unwrap_or_default());
        let look_before = (editing && self.editor.preview().is_some() && matches!(self.tab,Tab::Appearance|Tab::Fonts))
            .then(||crate::settings::Look::from_settings(&e.set));
        let fonts_before = (e.set.ui_font.clone(), e.set.code_font.clone(), self.preview.clone());
        CentralPanel::default().frame(Frame::new()).show(ui, |ui| {
            if let Some(entered) = self.entered {
                let progress = (ui.input(|i| i.time) - entered) as f32 / t.duration;
                if t.anim && progress < 1.0 {
                    ui.multiply_opacity(1.0 - 0.55 * (1.0 - progress).powi(3));
                    ui.ctx().request_repaint();
                } else {
                    self.entered = None;
                }
            }
            if self.tab == Tab::Editor {
                self.editor.show(ui,t,&mut e.set);
                return;
            }
            ScrollArea::vertical().id_salt(("prefs", self.tab as u8)).auto_shrink([false, false]).show(ui, |ui| {
                let pad = theme::page_margin(ui.available_width()).max(theme::snap((ui.available_width() - 820.) * 0.5).clamp(0., 124.) as i8);
                Frame::new().inner_margin(Margin::symmetric(pad, 24)).show(ui, |ui| {
                    ui.set_width(ui.available_width().min(820.0));
                    match self.tab {
                        Tab::Connections => {
                            title(ui,t,"Connections","Grok Bot Bridge");
                            if toggle(ui,t,&mut e.set.bot_tunnel,"Automatic Cloudflare Quick Tunnel").changed(){e.sync_bot_bridge();}
                            ui.label("Applies to all existing and new bots without a custom callback. Cloudflare relays reports to this PC while Tandem is open. Only the dedicated reporting endpoint is exposed.");
                            ui.add_space(8.);
                            let state=e.bot_listener.bridge.state();
                            let label=if !e.set.bot_tunnel{"Off"}else if state.message.is_empty(){"Waiting for a bot"}else{&state.message};
                            ui.colored_label(if state.url.is_some(){t.good}else{t.muted},label);
                            if let Some(err)=&e.bot_listener.error{ui.colored_label(t.bad,err);}
                            if e.set.bot_tunnel && plain(ui,t,"Test connection").clicked(){e.sync_bot_bridge();e.bot_listener.bridge.check();}
                            ui.label("Tests the HTTPS return path without contacting a bot. Temporary URLs change after a restart. Earlier tasks may finish only in Grok Bot.");
                            ui.hyperlink_to("Cloudflare Quick Tunnel details","https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/");
                        }
                        Tab::Local => self.local.show(ui,t,e),
                        Tab::Accounts => self.accounts(ui, t, e),
                        Tab::Defaults => defaults(ui, t, e, &mut self.selected_agent),
                        Tab::Appearance => appearance(ui, t, e, &mut self.editor),
                        Tab::Editor => unreachable!(),
                        Tab::Alerts => alerts(ui,t,&mut e.set),
                        Tab::Fonts => self.fonts(ui, t, e),
                        Tab::Personality => personality(ui, t, e, &mut self.selected_agent),
                        Tab::Teamwork => teamwork(ui, t, e),
                        Tab::Mcp => self.mcp(ui, t, e, cwd),
                        Tab::Skills => self.skills(ui, t, e, cwd),
                        Tab::Addons => self.addons(ui, t, e, cwd),
                        Tab::Phone => phone(ui, t, &mut e.set),
                        Tab::General => general(ui, t, e, &mut self.changelog),
                    }
                });
            });
        });
        if let Some(look) = look_before { self.editor.sync(&look,&e.set); }
        if fonts_before != (e.set.ui_font.clone(), e.set.code_font.clone(), self.preview.clone()) {
            self.fonts_dirty = true;
        }
        if before.is_some_and(|value| value != serde_json::to_string(&e.set).unwrap_or_default()) {
            e.set.save();
        }
    }

    fn accounts(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine) {
        title(ui, t, "Accounts", "Choose which agents you can chat with. Open a connection to sign in or change its settings.");
        let short = ui.available_width() < t.size * 22.0;
        segmented(ui, t, "account-source", &mut self.show_api, &[
            (false, if short { "CLI" } else { "CLI connections" }, t.accent),
            (true, if short { "Direct API" } else { "Direct provider API" }, t.accent)
        ]);
        if self.show_api {
            self.direct_api(ui, t, e);
            return;
        }
        let (on, rest): (Vec<Agent>, Vec<Agent>) = Agent::ALL.into_iter().filter(|a| a.api().is_none())
            .partition(|a| e.set.is_on(*a) && !e.missing(*a));
        for (heading, list) in [("Enabled", &on), ("Available", &rest)] {
            group(ui, t, heading, list, |ui, a| self.cli(ui, t, e, a));
        }
        if rest.iter().any(|a| e.missing(*a)) {
            ui.add_space(4.0);
            if plain(ui, t, "Look again").on_hover_text("Find programs installed since Tandem started").clicked() {
                for a in rest { if e.missing(a) { e.start(a); } }
            }
        }
    }

    fn cli(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, a: Agent) {
        let on = e.set.is_on(a);
        let acc = &e.account[a.i()];
        let (status, color) = if util::design_preview() {
            (if on { "Preview".into() } else { String::new() }, t.muted)
        } else if e.missing(a) {
            (if a == Agent::CustomAcp { "Not set up" } else { "Not installed" }.into(), t.muted)
        } else if !on {
            (if e.exe(a).is_some() { "Installed".into() } else { String::new() }, t.muted)
        } else if acc.error == crate::acp::SIGNED_OUT {
            ("Sign in".into(), t.warn)
        } else if !acc.error.is_empty() {
            ("Needs attention".into(), t.critical(t.raised))
        } else if a.connection() && e.exe(a).is_some() {
            ("CLI available".into(), t.accent)
        } else if acc.subscription {
            (format!("{} subscription", super::usage::plan_name(&acc.plan)), t.good)
        } else if acc.signed_in {
            ("Using an API key".into(), t.warn)
        } else {
            ("Checking sign-in".into(), t.muted)
        };
        let hint = if acc.error.is_empty() || !on { "Connection details and sign-in".to_owned() } else { acc.error.clone() };
        ui.horizontal(|ui| {
            let expanded = self.cli_details == Some(a);
            let r = account_row(ui, t, a, on, expanded, &status, color);
            if r.on_hover_text(hint).clicked() {
                self.cli_details = (!expanded).then_some(a);
            }
            let mut want = on;
            if toggle(ui, t, &mut want, &format!("{} in the team", a.name())).on_hover_text("Available in chat").changed() {
                e.set.off.retain(|x| *x != a);
                if a.connection() {
                    e.set.switch_connection(a, want);
                } else if !want && e.team().iter().any(|other| *other != a) {
                    e.set.off.push(a);
                }
                if want { e.start(a); }
            }
        });
        let mut details = collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), ui.scope_id().with("details"), false);
        details.set_open(self.cli_details == Some(a));
        details.show_body_unindented(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            Frame::new().inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                let exe = e.exe(a);
                let clis = e.clis[a.i()].clone();
                let used = clis.iter().find(|c| Some(&c.path) == exe.as_ref());
                let error = &e.account[a.i()].error;
                if !error.is_empty() && error != crate::acp::SIGNED_OUT {
                    ui.add(Label::new(txt(error, t, -1.0, t.critical(t.raised))).wrap());
                }
                let line = match (&used, &exe) {
                    _ if util::design_preview() => format!("{} · preview", a.program()),
                    (Some(c), _) => format!("Using {} {}", c.source, c.version),
                    (None, Some(p)) => p.to_string_lossy().to_string(),
                    _ if !e.set.path_of(a).is_empty() => format!("{} was not found at the path below", a.program()),
                    _ => format!("{} was not found on this PC", a.program()),
                };
                ui.label(txt(line, t, -1.0, t.text)).on_hover_text(exe.as_ref().map_or(String::new(), |p| p.to_string_lossy().to_string()));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    if let Some(x) = exe {
                        let login: &[&str] = match a {
                            Agent::Claude | Agent::OpenCode | Agent::OpenCode2 => &["auth", "login"],
                            Agent::Antigravity => &["acp", "--login"],
                            // Its first start asks how to sign in: choose Google.
                            Agent::GeminiCli => &[],
                            _ => &["login"],
                        };
                        let (x, first) = util::argv(&x);
                        let x = x.to_string_lossy().to_string();
                        let with = |l: &[&str]| first.iter().cloned().chain(l.iter().map(|x| x.to_string())).collect::<Vec<String>>();
                        let (args, up) = (with(login), with(&["update"]));
                        if !matches!(a, Agent::Vibe | Agent::CustomAcp) && plain(ui, t, if a.api_catalog() { "Connect provider" } else { "Sign in" }).clicked() {
                            self.run = Some(super::notifications::Command::home((format!("{} sign-in", a.name()), x.clone(), args)));
                        }
                        // Desktop apps update their own copy.
                        if !a.connection() && used.as_ref().is_none_or(|c| !c.source.contains("desktop")) && plain(ui, t, "Update").clicked() {
                            self.command = Some((format!("{} update", a.name()), x, up));
                        }
                    }
                    if plain(ui, t, "Reconnect").clicked() {
                        e.start(a);
                    }
                });
                ui.add_space(4.0);
                if a.api_catalog() {
                    ui.label(txt("Connect an API provider, reconnect to refresh its models, then choose provider/model in the chat.", t, -1.0, t.muted));
                } else if a == Agent::Vibe {
                    ui.label(txt("Finish setup in the interactive vibe CLI, then reconnect here.", t, -1.0, t.muted));
                } else if a == Agent::CustomAcp {
                    ui.label(txt("Use a signed-in CLI that supports ACP over standard input and output.", t, -1.0, t.muted));
                    ui.add(TextEdit::multiline(&mut e.set.custom_acp_args).hint_text("Startup arguments, one per line").desired_rows(2));
                }
                let p = e.set.path_mut(a);
                let before = p.clone();
                let paths: Vec<(String, String)> = clis.iter().map(|c| (c.path.to_string_lossy().to_string(), format!("{} {}", c.source, c.version))).collect();
                row(ui, t, "Program", "Newer programs offer newer models", |ui| {
                    let it = std::iter::once(("", "Newest installed", "Picked each time Tandem starts")).chain(paths.iter().map(|(p, l)| (p.as_str(), l.as_str(), p.as_str())));
                    if let Some(x) = pick(ui, t, ("cli", a), p, it) {
                        *p = x;
                    }
                });
                let typing = ui.add(TextEdit::singleline(p).hint_text("Or the path of a program or its folder").desired_width(f32::INFINITY));
                // Reconnecting ends a running turn, so only do it when the program really changed.
                let key = Id::unique(("cli-was", a.i()));
                if typing.gained_focus() {
                    ui.data_mut(|d| d.insert_temp(key, before.clone()));
                }
                let typed = typing.lost_focus() && ui.data(|d| d.get_temp::<String>(key)).is_some_and(|was| was != *p);
                if typed || (*p != before && !typing.has_focus() && !typing.lost_focus()) {
                    if e.exe(a).is_some() { e.set.found_connection(a); }
                    e.connect(a);
                }
            });
        });
    }

    fn direct_api(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine) {
        let (on, rest): (Vec<Agent>, Vec<Agent>) = crate::api::PROVIDERS.iter().map(|p| p.agent)
            .partition(|a| e.set.is_on(*a) && e.api_keys[a.i()] != Some(false));
        for (heading, list) in [("Enabled", &on), ("Available", &rest)] {
            group(ui, t, heading, list, |ui, a| self.api_row(ui, t, e, a));
        }
    }

    fn api_row(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, a: Agent) {
        let on = e.set.is_on(a);
        let (status, color) = match e.api_keys[a.i()] {
            _ if util::design_preview() => (if on { "Preview" } else { "" }, t.muted),
            Some(true) if on && e.set.defaults.of(a).model.is_empty() => ("Choose a model", t.warn),
            Some(true) => ("Key available", if on { t.good } else { t.muted }),
            Some(false) if on => ("Needs a key", t.warn),
            None if on => ("Checking key", t.muted),
            _ => ("", t.muted),
        };
        let expanded = self.api_details == Some(a);
        ui.horizontal(|ui| {
            if account_row(ui, t, a, on, expanded, status, color).on_hover_text("Key, model and permissions").clicked() {
                self.api_details = (!expanded).then_some(a);
            }
            let mut want = on;
            if toggle(ui, t, &mut want, &format!("{} in the team", a.name())).on_hover_text("Available in chat").changed() {
                e.set.switch_connection(a, want);
                if !want { e.revoke_api_terminal(a); }
            }
        });
        if self.api_details == Some(a) {
            self.api_settings(ui, t, e, a);
        }
    }

    fn api_settings(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, selected: Agent) {
        Frame::new().inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let provider = selected.api().unwrap().configured(&e.set);
            let p = &provider;
            if self.api_provider != Some(selected) {
                self.api_key.clear();
                self.api_provider = Some(selected);
                self.api_url = p.base.to_string();
                let found = !util::design_preview() && crate::api::has_key(p);
                e.api_key(selected, found);
                if found && e.models[selected.i()].is_empty() { e.connect(selected); }
            }
            if let Some(slot) = p.slot() {
                ui.label(strong("OpenAI-compatible base URL", t, 0.0));
                ui.add(TextEdit::singleline(&mut self.api_url).align(egui::Align2::LEFT_CENTER).desired_width(f32::INFINITY)
                    .hint_text("https://example.com/v1"));
                ui.label(txt("Include the API prefix. Tandem adds /models and /chat/completions. Keys are separate for each URL.", t, -1.5, t.muted));
                if self.api_url != p.base || p.base.is_empty() {
                    if !p.base.is_empty() {
                        ui.label(txt(format!("Current URL  ·  {}", p.base), t, -1., t.muted));
                        ui.label(txt("Changing the URL redirects future messages in chats using this slot, including shared history. Use another slot to keep them separate.", t, -1., t.warn));
                    }
                    let busy = e.sessions.iter().any(|s| s.busy(selected));
                    if busy { ui.label(txt("Wait for active requests to finish before changing this URL.", t, -1., t.warn)); }
                    ui.horizontal_wrapped(|ui| {
                        if ui.add_enabled_ui(!busy, |ui| primary(ui, t, "Save URL")).inner.clicked() {
                            match crate::api::normalize_base(&self.api_url) {
                                Ok(base) => {
                                    if base != p.base {
                                        e.revoke_api_terminal(selected);
                                        e.models[selected.i()].clear();
                                        e.set.defaults.of_mut(selected).model.clear();
                                        e.set.custom_api_urls[slot] = base.clone();
                                        self.api_key.clear();
                                        let saved = p.configured(&e.set);
                                        let found = !util::design_preview() && crate::api::has_key(&saved);
                                        e.api_key(selected, found);
                                        if found { e.connect(selected); }
                                    }
                                    self.api_url = base;
                                    e.toast("Endpoint saved.", false);
                                }
                                Err(err) => e.toast(err, true),
                            }
                        }
                        if !p.base.is_empty() && plain(ui, t, "Cancel").clicked() {
                            self.api_url = p.base.to_string();
                        }
                    });
                    return;
                }
            } else {
                ui.label(txt(p.base.as_ref(), t, -1.5, t.muted));
            }
            ui.add_space(4.0);
            if selected == Agent::Anthropic {
                let mut cache = !e.set.anthropic_cache_off;
                row(ui,t,"Prompt caching","Reuse matching prompts for five minutes. Writes cost more and reads cost less. See Usage for estimates.",|ui| {
                    if toggle(ui,t,&mut cache,"Prompt caching").changed() { e.set.anthropic_cache_off = !cache; }
                });
            }
            let mut tools = !e.set.api_text_only.contains(&selected);
            row(ui, t, "Send Tandem tools with requests", "Turn off for text-only models.", |ui| {
                if toggle(ui, t, &mut tools, "Send Tandem tools with requests").changed() {
                    e.set.api_text_only.retain(|a| *a != selected);
                    if !tools { e.set.api_text_only.push(selected); }
                }
            });
            let cfg = e.set.defaults.of_mut(selected);
            let mut write = cfg.perm == "write";
            row(ui, t, "Project write access", "Default for new chats. Allows creating and editing project text files in Code mode.", |ui| {
                if ui.add_enabled_ui(tools, |ui| toggle(ui, t, &mut write, "Project write access")).inner.changed() {
                    cfg.perm = if write { "write" } else { "read" }.into();
                }
            });
            let mut terminal = !e.set.api_terminal_off.contains(&selected);
            row(ui, t, "Terminal access", "For writable Code chats. Approve commands once or for the chat. Commands run as you and output goes to this provider.", |ui| {
                if toggle(ui, t, &mut terminal, "Terminal access").changed() {
                    e.set.api_terminal_off.retain(|a| *a != selected);
                    if !terminal { e.set.api_terminal_off.push(selected); }
                }
            });
            if !tools || !e.set.is_on(selected) || !terminal {
                e.revoke_api_terminal(selected);
            }
            ui.separator();
            let demo = util::design_preview();
            ui.horizontal_wrapped(|ui| {
                ui.label(strong("API key", t, 0.0));
                if !demo && e.api_keys[selected.i()] == Some(true) { ui.label(txt(format!("{}  Key available", ic::CHECK_CIRCLE), t, -1.0, t.good)); }
                if demo { ui.label(txt("Keys can be entered in your regular workspace.", t, -1.0, t.muted)); }
            });
            ui.add_enabled(!demo, TextEdit::singleline(&mut self.api_key).align(egui::Align2::LEFT_CENTER).password(true)
                .hint_text(if p.slot().is_some() { "Paste a key for this URL".into() } else { format!("Paste an API key or set {}", p.env) }).desired_width(f32::INFINITY));
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled_ui(!demo && !self.api_key.trim().is_empty(), |ui| primary(ui, t, "Save key")).inner.clicked() {
                    match crate::api::save_key(p, self.api_key.trim()) {
                        Ok(()) => {
                            self.api_key.clear();
                            e.api_key(selected, true);
                            let where_saved = if cfg!(windows) {
                                "Key saved to Windows Credential Manager."
                            } else {
                                "Key saved to Secret Service keyring."
                            };
                            e.toast(where_saved, false);
                            e.connect(selected);
                        }
                        Err(err) => e.toast(err, true),
                    }
                }
                if ui.add_enabled(!demo, Button::new(txt("Forget saved key", t, -0.5, t.bad))).clicked() {
                    match crate::api::remove_key(p) {
                        Ok(()) => { let left = crate::api::has_key(p); e.api_key(selected, left); e.models[selected.i()].clear(); e.toast("Saved key cleared.", false); }
                        Err(error) => e.toast(error,true),
                    }
                }
            });
            ui.add_space(4.0);
            ui.separator();
            ui.horizontal_wrapped(|ui| {
                ui.label(strong("Default model", t, 0.0));
                if ui.add_enabled(!demo, Button::new(format!("{}  Refresh models", ic::ARROW_CLOCKWISE))).clicked() { e.connect(selected); }
            });
            let cfg = e.set.defaults.of_mut(selected);
            ui.horizontal_wrapped(|ui| {
                let models = &e.models[selected.i()];
                if !models.is_empty() {
                    ComboBox::from_id_salt(("api-model", selected)).width(ui.available_width().min(280.0)).truncate()
                        .selected_text(if cfg.model.is_empty() { "Select a model" } else { &cfg.model }).show_choices(ui, |ui| {
                        for m in models { ui.selectable_value(&mut cfg.model, m.id.clone(), &m.name); }
                    });
                }
                ui.add(TextEdit::singleline(&mut cfg.model).align(egui::Align2::LEFT_CENTER).hint_text("Exact model ID").desired_width(195.0));
            });
        });
    }

    fn fonts(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine) {
        title(ui, t, "Fonts", "Preview bundled and installed typefaces for text or code.");
        ui.collapsing("Bundled font licences", |ui| {
            ui.label(include_str!("../../assets/fonts/Inter-OFL.txt"));
            ui.label(include_str!("../../assets/fonts/CommitMono-OFL.txt"));
        });
        if self.fonts.lock().unwrap().is_none() {
            self.sample = "The quick brown fox jumps over 13 lazy dogs".into();
            let f = self.fonts.clone();
            let c = ui.ctx().clone();
            *f.lock().unwrap() = Some(vec![]);
            std::thread::spawn(move || {
                let l = theme::families();
                *f.lock().unwrap() = Some(l);
                c.request_repaint();
            });
        }
        row(ui, t, "Interface text", &e.set.ui_font, |ui| ui.add(Slider::new(&mut e.set.font_size, 11.0..=20.0).step_by(0.5).suffix(" pt")));
        row(ui, t, "Code", &e.set.code_font, |ui| ui.add(Slider::new(&mut e.set.code_size, 10.0..=20.0).step_by(0.5).suffix(" pt")));
        let previewing = !self.preview.is_empty();
        card(ui, t, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                if previewing {
                    ui.label(strong(&self.preview, t, 0.0));
                    if primary(ui, t, "Use for text").clicked() { e.set.ui_font = self.preview.clone(); }
                    if plain(ui, t, "Use for code").clicked() { e.set.code_font = self.preview.clone(); }
                    if icon(ui, t, ic::X, "Show current fonts").clicked() { self.preview.clear(); }
                } else {
                    ui.label(strong("Current fonts", t, 0.0));
                }
            });
            let face = if previewing { theme::preview() } else { FontFamily::Proportional };
            let code = if previewing { theme::preview() } else { FontFamily::Monospace };
            for size in [e.set.font_size + 7.0, e.set.font_size] {
                ui.add(Label::new(RichText::new(&self.sample).font(FontId::new(size, face.clone()))).wrap());
            }
            ui.add(Label::new(RichText::new("fn main() { let id = \"0O1lI\"; println!(\"{id}\"); } // => != <=").font(FontId::new(e.set.code_size, code)).color(t.accent)).wrap());
            ui.add_space(4.0);
            ui.add(TextEdit::singleline(&mut self.sample).align(egui::Align2::LEFT_CENTER).hint_text("Your own sample text").desired_width(f32::INFINITY));
        });
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            ui.add(TextEdit::singleline(&mut self.font_q).align(egui::Align2::LEFT_CENTER).hint_text("Find a font").desired_width(260.0));
            ui.checkbox(&mut self.mono_only, "Monospaced only");
        });
        ui.add_space(4.0);
        let q = self.font_q.to_lowercase();
        let families = self.fonts.lock().unwrap();
        let list: Vec<&str> = families.iter().flatten().filter(|f| (!self.mono_only || f.1) && (q.is_empty() || f.0.to_lowercase().contains(&q))).map(|f| f.0.as_str()).collect();
        if list.is_empty() {
            ui.label(txt(if families.as_ref().is_none_or(Vec::is_empty) { "Loading fonts…" } else { "No matching fonts" }, t, -1.0, t.muted));
        }
        ScrollArea::vertical().id_salt("fontlist").max_height(340.0).auto_shrink([false, true]).show_rows(ui, 28.0, list.len(), |ui, r| {
            for &f in &list[r] {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                let active = f == self.preview;
                let k = anim(ui, t, resp.id, resp.hovered() || resp.has_focus() || active);
                if k > 0.0 { ui.painter().rect_filled(rect, t.r_small(), mix(t.bg, t.raised, k)); }
                let font = if active { FontId::new(t.size, theme::preview()) } else { t.f(0.0) };
                ui.painter().text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, f, font, t.text);
                let used = [(f == e.set.ui_font, "text"), (f == e.set.code_font, "code")].iter().filter(|x| x.0).map(|x| x.1).collect::<Vec<_>>().join(", ");
                ui.painter().text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, used, t.f(-2.0), t.accent);
                focus_ring(ui, t, &resp);
                resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, active, f));
                if resp.clicked() {
                    self.preview = f.to_string();
                }
            }
        });
    }

    fn mcp(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, cwd: &str) {
        title(ui, t, "MCP servers", "Tools each agent can use. Keys and headers stay in the agents' own config files and are never shown here.");
        ui.horizontal(|ui| {
            if primary(ui, t, "Add server").clicked() {
                self.add = AddMcp { open: true, ..Default::default() };
            }
            if plain(ui, t, "Refresh").clicked() {
                e.refresh_mcp(cwd);
            }
        });
        if self.add.open {
            ui.add_space(8.0);
            self.add_mcp(ui, t, e);
        }
        for a in Agent::ALL.into_iter().filter(|a| !a.connection()) {
            section(ui, t, a.name());
            let rows = e.mcp[a.i()].clone();
            if rows.is_empty() {
                ui.label(txt("None configured", t, -1.0, t.muted));
            }
            for r in rows {
                card(ui, t, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width() - 190.0);
                            ui.label(strong(&r.name, t, 0.0));
                            let s = if r.status.is_empty() { r.target.clone() } else { format!("{} · {}", r.target, r.status) };
                            ui.add(Label::new(txt(s, t, -2.0, t.muted)).truncate());
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut on = r.enabled;
                            if toggle(ui, t, &mut on, &format!("{} on for {}", r.name, a.name())).changed() {
                                e.toggle_mcp(&r, on);
                            }
                            if !r.managed && icon(ui, t, ic::TRASH, "Remove").clicked() {
                                self.remove = Some(r.clone());
                            }
                        });
                    });
                });
                ui.add_space(4.0);
            }
        }
        if let Some(r) = self.remove.clone() {
            let m = Modal::new(Id::unique("rm-mcp")).frame(Frame::window(&ui.ctx().global_style())).show(ui.ctx(), |ui| dialog_body(ui, 380., |ui| {
                ui.label(strong(format!("Remove {} from {}?", r.name, r.agent.name()), t, 2.0));
                ui.add(Label::new(txt("This deletes its entry, including any keys saved with it, from the agent's own config. It can't be undone here.", t, -0.5, t.muted)).wrap());
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if danger(ui, t, "Remove").clicked() {
                        if r.agent == Agent::Cursor {
                            match crate::acp::cursor_mcp(&r.name, None) {
                                Ok(()) => e.toast(format!("Removed {}", r.name), false),
                                Err(x) => e.toast(x, true),
                            }
                            e.refresh_mcp(cwd);
                        } else {
                            e.mcp_cli(r.agent, vec!["mcp".into(), "remove".into(), r.name.clone()], format!("Removed {}", r.name));
                        }
                        self.remove = None;
                    }
                    if plain(ui, t, "Cancel").clicked() {
                        self.remove = None;
                    }
                });
            }));
            if m.should_close() {
                self.remove = None;
            }
        }
    }

    fn add_mcp(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine) {
        let team = e.team();
        let f = &mut self.add;
        let mut submit = false;
        card(ui, t, |ui| {
            ui.set_width(ui.available_width());
            row(ui, t, "Name", "Letters, numbers, - and _", |ui| ui.add(TextEdit::singleline(&mut f.name).align(egui::Align2::LEFT_CENTER).desired_width(280.0)));
            row(ui, t, "Connection", "", |ui| segmented(ui, t, "mcpk", &mut f.http, &[(false, "Local program", t.text), (true, "Web address", t.text)]));
            row(ui, t, if f.http { "URL" } else { "Program" }, if f.http { "" } else { "For example npx or C:/tools/server.exe" }, |ui| ui.add(TextEdit::singleline(&mut f.target).align(egui::Align2::LEFT_CENTER).desired_width(280.0)));
            if !f.http {
                row(ui, t, "Arguments", "One per line", |ui| ui.add(TextEdit::multiline(&mut f.args).desired_rows(2).desired_width(280.0)));
                row(ui, t, "Environment", "NAME=value, one per line", |ui| ui.add(TextEdit::multiline(&mut f.env).desired_rows(2).desired_width(280.0)));
            }
            row(ui, t, "Add to", "", |ui| {
                for a in team.iter().rev().filter(|a| !a.connection()) {
                    let mut on = f.to.includes(*a);
                    if toggle(ui, t, &mut on, &format!("Add to {}", a.name())).changed() {
                        f.to.0 ^= a.target().0;
                    }
                    ui.label(txt(a.name(), t, -1.0, t.text));
                }
            });
            if !f.err.is_empty() {
                ui.label(txt(&f.err, t, -1.0, t.bad));
            }
            ui.horizontal(|ui| {
                submit = primary(ui, t, "Add").clicked();
                if plain(ui, t, "Cancel").clicked() {
                    f.open = false;
                }
            });
        });
        if !submit {
            return;
        }
        f.err = check_mcp(&f.name, f.http, &f.target, f.to.0 != 0).unwrap_or_default();
        if !f.err.is_empty() {
            return;
        }
        let lines = |s: &str| s.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect::<Vec<_>>();
        let (args, env) = (lines(&f.args), lines(&f.env));
        for a in Agent::ALL {
            if !f.to.includes(a) {
                continue;
            }
            if a == Agent::Cursor {
                let r = crate::acp::cursor_mcp(&f.name, Some(cursor_entry(f.http, f.target.trim(), &args, &env)));
                match r {
                    Ok(()) => e.toast(format!("Added {} to Cursor", f.name), false),
                    Err(x) => e.toast(x, true),
                }
                e.refresh_mcp("");
                continue;
            }
            e.mcp_cli(a, mcp_args(a, &f.name, f.http, f.target.trim(), &args, &env), format!("Added {} to {}", f.name, a.name()));
        }
        f.open = false;
    }

    fn addons(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, cwd: &str) {
        use crate::catalog;
        title(ui, t, "Add-ons", "Browse skills, services and tools for your agents.");
        ui.horizontal_wrapped(|ui| {
            for (category, label) in [(Category::General, "General"), (Category::Animation, "Animation"), (Category::GameStudio, "Game Studio"), (Category::Services, "APIs & services"), (Category::Tools, "Tools & voice")] {
                if ui.selectable_value(&mut self.addons.category, category, label).changed() {
                    self.addons.search.clear();
                }
            }
        });
        ui.add_space(8.0);
        let team = e.team();
        let skill_agents: Vec<Agent> = team.iter().copied().filter(|a| a.i() < 4).collect();
        let sources = match self.addons.category {
            Category::General => catalog::SKILLS,
            Category::Animation => catalog::ANIMATION,
            Category::GameStudio => catalog::GAME_STUDIO,
            Category::Services => {
                self.browse_window(ui, t, e, cwd, &skill_agents);
                self.addons.services.show(ui, t);
                return;
            }
            Category::Tools => {
                self.browse_window(ui, t, e, cwd, &skill_agents);
                self.addon_tools(ui, t, e);
                return;
            }
        };
        if self.addons.category != Category::General {
            ui.add(Label::new(txt("Browse opens skills from GitHub. Tandem guides install instructions only. Engines, libraries and MCP servers need separate setup.", t, -1.5, t.muted)).wrap());
        }
        ui.add_space(4.0);
        ui.add(TextEdit::singleline(&mut self.addons.search).align(egui::Align2::LEFT_CENTER).hint_text("Search this category").desired_width(360.0));
        let mut start = None;
        ui.horizontal_wrapped(|ui| {
            let r = ui.add(TextEdit::singleline(&mut self.addons.link).align(egui::Align2::LEFT_CENTER).hint_text("Or paste a GitHub link to a skill or a collection").desired_width(360.0));
            let go = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if (plain(ui, t, "Look").clicked() || go) && !self.addons.link.trim().is_empty() {
                start = Some(self.addons.link.trim().to_string());
            }
            ui.hyperlink_to(txt(format!("More on ClaudeMod {}", ic::ARROW_SQUARE_OUT), t, -1.5, t.accent), catalog::DIRECTORY);
        });
        // A fetch in progress, then what it found.
        if let Some((link, job)) = &self.addons.job {
            let done = job.lock().unwrap().take();
            match done {
                None => {
                    ui.horizontal(|ui| {
                        if t.anim { ui.spinner(); }
                        ui.label(txt(format!("Downloading {}", link.trim_start_matches("https://github.com/")), t, -1.0, t.muted));
                    });
                    ui.ctx().request_repaint_after(std::time::Duration::from_millis(200));
                }
                Some(r) => {
                    let link = link.clone();
                    self.addons.job = None;
                    match r {
                        Ok(v) => {
                            let n = v.len();
                            self.addons.found = Some((link, v, vec![n == 1; n]));
                            self.addons.err.clear();
                        }
                        Err(x) => self.addons.err = x,
                    }
                }
            }
        }
        if !self.addons.err.is_empty() {
            ui.label(txt(&self.addons.err, t, -1.0, t.bad));
        }
        self.browse_window(ui, t, e, cwd, &skill_agents);
        ui.add_space(8.0);
        let q = self.addons.search.trim().to_lowercase();
        let mut matches = sources.iter().filter(|s| q.is_empty() || [s.title, s.about, s.repo].iter().any(|v| v.to_lowercase().contains(&q))).peekable();
        if matches.peek().is_none() {
            ui.label(txt("No matches in this category", t, -1.0, t.muted));
        }
        for s in matches {
            card(ui, t, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 144.0);
                        ui.label(strong(s.title, t, 0.0));
                        ui.add(Label::new(txt(s.about, t, -1.5, t.muted)).wrap());
                        ui.hyperlink_to(txt(format!("{} {}", ic::GITHUB_LOGO, s.repo.trim_start_matches("https://github.com/")), t, -2.0, t.accent), s.repo);
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let busy = self.addons.job.is_some();
                        ui.add_enabled_ui(!busy, |ui| {
                            if plain(ui, t, if s.guide.is_some() { "Tandem guide" } else { "Browse" }).clicked() {
                                if let Some(guide) = s.preview() {
                                    self.addons.err.clear();
                                    self.addons.found = Some((s.repo.into(), vec![guide], vec![true]));
                                    ui.ctx().request_repaint();
                                } else {
                                    start = Some(s.repo.to_string());
                                }
                            }
                        });
                    });
                });
            });
            ui.add_space(4.0);
        }
        if let Some(link) = start.filter(|_| self.addons.job.is_none()) {
            let slot = Arc::new(Mutex::new(None));
            let (s2, l2, ctx) = (slot.clone(), link.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let r = catalog::fetch(&l2);
                *s2.lock().unwrap() = Some(r);
                ctx.request_repaint();
            });
            self.addons.job = Some((link, slot));
            self.addons.found = None;
            self.addons.err.clear();
            self.addons.sel = 0;
        }
    }

    fn addon_tools(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine) {
        use crate::catalog::MCP;
        let mcp_agents: Vec<Agent> = e.team().into_iter().filter(|a| !a.connection()).collect();
        #[cfg(any(windows, all(unix, not(target_os = "macos"), feature = "voice")))]
        {
            section(ui, t, "VoiceMode · Local dictation");
            card(ui, t, |ui| {
                ui.label(txt("Click the microphone in any chat to dictate into your draft. Whisper runs on this PC. Audio stays in memory and you decide when to send.", t, -1.5, t.muted));
                ui.horizontal_wrapped(|ui| {
                    let ready = e.voice.ready();
                    if let crate::voice::Phase::Downloading(percent) = e.voice.phase {
                        ui.label(txt(format!("Downloading Whisper · {percent}%"), t, -1.0, t.accent));
                    } else {
                        if ready {
                            ui.label(txt(format!("{}  Whisper installed", ic::CHECK), t, -1.0, t.good));
                        }
                        if plain(ui, t, if ready { "Reinstall (148 MB)" } else { "Set up (148 MB)" }).clicked() {
                            e.voice.start(None);
                        }
                    }
                    ui.hyperlink_to("VoiceMode inspiration", "https://github.com/mbailey/voicemode");
                });
            });
        }
        section(ui, t, "Tools (MCP servers)");
        for m in MCP {
            let have: Vec<Agent> = mcp_agents.iter().copied().filter(|a| e.mcp[a.i()].iter().any(|r| r.name.eq_ignore_ascii_case(m.name))).collect();
            card(ui, t, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width() - 200.0);
                        ui.horizontal(|ui| {
                            ui.label(strong(m.title, t, 0.0));
                            if !have.is_empty() {
                                let who: Vec<&str> = have.iter().map(|a| a.name()).collect();
                                ui.label(txt(format!("{} added for {}", ic::CHECK, who.join(", ")), t, -2.0, t.good));
                            }
                        });
                        ui.add(Label::new(txt(m.about, t, -1.5, t.muted)).wrap());
                        ui.hyperlink_to(txt(format!("{} Source", ic::GITHUB_LOGO), t, -2.0, t.accent), m.link);
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let lacking = have.len() < mcp_agents.len();
                        if lacking && primary(ui, t, "Add…").on_hover_text("Opens the Add server form, filled in, for you to check").clicked() {
                            let (exe, args) = m.launch();
                            let to = mcp_agents.iter().filter(|a| !have.contains(a)).fold(Target(0), |acc, a| Target(acc.0 | a.target().0));
                            self.add = AddMcp {
                                open: true,
                                name: m.name.into(),
                                http: false,
                                target: exe,
                                args: args.join("\n"),
                                env: m.env.iter().map(|k| format!("{k}=")).collect::<Vec<_>>().join("\n"),
                                to,
                                err: if m.env.is_empty() { String::new() } else { format!("Add your key after {}= before adding it", m.env[0]) },
                            };
                            self.tab = Tab::Mcp;
                        }
                        if let Some((exe, args)) = m.setup_cmd() {
                            if plain(ui, t, "Set up").on_hover_text("Runs the one-time setup in a terminal tab").clicked() {
                                self.command = Some((format!("{} setup", m.title), exe, args));
                            }
                        }
                    });
                });
            });
            ui.add_space(4.0);
        }

    }

    /// Opens the browse window on a folder of skills, for screenshots.
    #[cfg(feature = "harness")]
    pub fn test_browse(&mut self, dir: &str) {
        let v = crate::catalog::scan(std::path::Path::new(dir));
        let n = v.len();
        let mut picked = vec![false; n];
        picked.iter_mut().take(3).for_each(|p| *p = true);
        self.addons.found = Some((format!("https://github.com/example/{}", n), v, picked));
        self.addons.sel = 1.min(n.saturating_sub(1));
    }

    /// The skills found in a collection, in a large window: the list on the left, the
    /// selected skill's instructions on the right, and the install choices underneath.
    fn browse_window(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, cwd: &str, skill_agents: &[Agent]) {
        // An install running in the background reports back here.
        if let Some(slot) = &self.addons.installing {
            let done = slot.lock().unwrap().take();
            match done {
                Some((msg, bad)) => {
                    self.addons.installing = None;
                    e.toast(msg, bad);
                    e.refresh_skills(cwd);
                }
                None => ui.ctx().request_repaint_after(std::time::Duration::from_millis(150)),
            }
        }
        let Addons { found: Some((link, found, picked)), to, filter, sel, preview_files, installing, .. } = &mut self.addons else { return };
        let to = to.get_or_insert_with(|| Target::of(skill_agents));
        let screen = ui.ctx().content_rect();
        let (w, h) = ((screen.width() * 0.86).clamp(560.0, 1240.0), (screen.height() * 0.86).clamp(420.0, 900.0));
        let have: Vec<std::collections::HashSet<&str>> = skill_agents.iter().map(|x| e.skills[x.i()].iter().map(|k| k.name.as_str()).collect()).collect();
        let (mut close, mut install) = (false, false);
        let q = filter.to_lowercase();
        let shown: Vec<usize> = found.iter().enumerate().filter(|(_, f)| q.is_empty() || f.name.to_lowercase().contains(&q) || f.desc.to_lowercase().contains(&q)).map(|(n, _)| n).collect();
        if *sel >= found.len() {
            *sel = 0;
        }
        let m = Modal::new(Id::unique("addon-browse")).frame(Frame::window(&ui.ctx().global_style())).show(ui.ctx(), |ui| dialog_body(ui, w, |ui| {
            let wide = ui.available_width() >= theme::EXPANDED;
            // Header.
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(ic::LIGHTNING).size(20.0).color(t.accent));
                ui.label(strong(link.trim_start_matches("https://github.com/"), t, 4.0));
                ui.label(txt(format!("{} skill{}", found.len(), if found.len() == 1 { "" } else { "s" }), t, -0.5, t.muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(ui, t, ic::X, "Close").clicked() {
                        close = true;
                    }
                    ui.hyperlink_to(txt(format!("{} Open on GitHub", ic::ARROW_SQUARE_OUT), t, -1.0, t.accent), link.as_str());
                });
            });
            ui.add_space(8.0);
            // Toolbar.
            ui.horizontal_wrapped(|ui| {
                ui.add(TextEdit::singleline(filter).hint_text(format!("{}  Filter skills", ic::MAGNIFYING_GLASS)).desired_width(ui.available_width().min(300.)));
                let all = !shown.is_empty() && shown.iter().all(|n| picked[*n]);
                if plain(ui, t, if all { "Pick none" } else { "Pick all" }).clicked() {
                    for n in &shown {
                        picked[*n] = !all;
                    }
                }
                let n = picked.iter().filter(|p| **p).count();
                ui.label(txt(format!("{n} picked"), t, -1.0, if n > 0 { t.text } else { t.muted }));
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.with_layout(Layout::top_down(Align::Min), |ui| {
                    let body_h = if wide { (h - 240.).max(200.) } else { (h * 0.42).max(184.) };
                    let list_w = if wide { (ui.available_width() - 16.) * 0.5 } else { ui.available_width() };
                    ui.with_layout(if wide { Layout::left_to_right(Align::Min) } else { Layout::top_down(Align::Min) }, |ui| {
                        // The list, laying out only the rows on screen.
                        ui.allocate_ui_with_layout(vec2(list_w, if wide { body_h } else { body_h.min((shown.len().max(1) as f32) * (t.size * 2. + 48.)) }), Layout::top_down(Align::Min), |ui| {
                            let row_height = theme::snap(t.size * 2. + 36.);
                            ScrollArea::vertical().id_salt("addon-list").auto_shrink([false, !wide]).max_height(body_h).show_rows(ui, row_height, shown.len(), |ui, range| {
                                for &n in &shown[range] {
                                    let f = &found[n];
                                    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), row_height), Sense::click());
                                    let chosen = *sel == n;
                                    let fill = if chosen { mix(t.raised, t.accent, 0.12) } else if resp.hovered() { t.hover() } else { t.raised };
                                    ui.painter().rect(rect, t.r_small(), fill, Stroke::new(1.0, if chosen { mix(t.line, t.accent, 0.7) } else { t.line }), StrokeKind::Inside);
                                    focus_ring(ui, t, &resp);
                                    resp.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, &f.name));
                                    if resp.clicked() {
                                        *sel = n;
                                    }
                                    let mut c = ui.new_child(UiBuilder::new().max_rect(rect.shrink2(vec2(12.0, 8.0))).layout(Layout::left_to_right(Align::Center)));
                                    toggle(&mut c, t, &mut picked[n], &format!("Install {}", f.name));
                                    c.add_space(4.0);
                                    c.vertical(|ui| {
                                        ui.horizontal(|ui| {
                                            ui.add(Label::new(strong(&f.name, t, -0.5)).truncate().selectable(false));
                                            let who: Vec<&str> = skill_agents.iter().zip(&have).filter(|(_, s)| s.contains(f.name.as_str())).map(|(x, _)| x.name()).collect();
                                            if !who.is_empty() {
                                                ui.label(txt(format!("{} {}", ic::CHECK, who.join(", ")), t, -3.0, t.good)).on_hover_text("Already installed for these agents");
                                            }
                                        });
                                        ui.add(Label::new(txt(util::one_line(&f.desc, 140), t, -2.5, t.muted)).truncate().selectable(false));
                                    });
                                }
                            });
                        });
                        // The selected skill in full.
                        ui.allocate_ui_with_layout(vec2(ui.available_width(), body_h), Layout::top_down(Align::Min), |ui| {
                            if let Some(f) = found.get(*sel) {
                                ui.horizontal(|ui| {
                                    ui.add(Label::new(strong(&f.name, t, 3.0)).truncate()).on_hover_text(&f.name);
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        let mut on = picked[*sel];
                                        toggle(ui, t, &mut on, &format!("Install {}", f.name));
                                        picked[*sel] = on;
                                        ui.label(txt("Install", t, -1.0, t.muted));
                                    });
                                });
                                if !f.desc.is_empty() {
                                    ui.add(Label::new(txt(&f.desc, t, -0.5, t.muted)).wrap());
                                }
                                if preview_files.as_ref().is_none_or(|(index, _)| *index != *sel) {
                                    let files = f.dir.as_ref().and_then(|dir| std::fs::read_dir(dir).ok()).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect::<Vec<_>>().join(", ")).unwrap_or_else(|| "SKILL.md · Tandem guide".into());
                                    *preview_files = Some((*sel, format!("{} {files}", ic::FOLDER)));
                                }
                                if let Some((_, files)) = preview_files.as_ref() {
                                    ui.add(Label::new(txt(files, t, -2.0, t.muted)).truncate()).on_hover_text(files);
                                }
                                ui.add_space(4.0);
                                Frame::new().fill(t.bg).corner_radius(t.r_small()).inner_margin(Margin::same(12)).show(ui, |ui| {
                                    ScrollArea::vertical().id_salt(("addon-preview", *sel)).auto_shrink([false, false]).max_height((ui.available_height() - 8.).max(80.)).show(ui, |ui| {
                                        ui.add(Label::new(RichText::new(&f.body).font(t.mono()).color(t.text)).wrap());
                                    });
                                });
                            }
                        });
                    });
                });
                ui.label(txt("Skills are instructions the agents follow, and some include scripts they run. Read them, and install only from authors you trust.", t, -2.5, t.muted));
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(txt("Install for", t, -0.5, t.muted));
                    for x in skill_agents {
                        let mut on = to.includes(*x);
                        if toggle(ui, t, &mut on, &format!("Install for {}", x.name())).changed() {
                            to.0 ^= x.target().0;
                        }
                        ui.label(txt(x.name(), t, -0.5, t.text));
                        ui.add_space(4.0);
                    }
                    ui.horizontal(|ui| {
                        let n = picked.iter().filter(|p| **p).count();
                        if installing.is_some() {
                            ui.label(txt("Installing…", t, -0.5, t.muted));
                            if t.anim { ui.spinner(); }
                        } else {
                            ui.add_enabled_ui(n > 0 && to.0 != 0, |ui| {
                                install = primary(ui, t, &format!("Install {n} skill{}", if n == 1 { "" } else { "s" })).clicked();
                            });
                        }
                    });
                });
                ui.add_space(4.0);
                ui.separator();
            });
        }));
        if install && installing.is_none() {
            let jobs: Vec<_> = found.iter().zip(picked.iter()).filter(|(_, p)| **p).flat_map(|(f, _)| to.agents().into_iter().filter(|x| skill_agents.contains(x)).map(move |x| (x, f.name.clone(), f.dir.clone(), f.dir.is_none().then(|| f.body.clone())))).collect();
            let slot = Arc::new(Mutex::new(None));
            let (s2, ctx) = (slot.clone(), ui.ctx().clone());
            std::thread::spawn(move || {
                let (mut ok, mut there) = (0, 0);
                let mut failed = vec![];
                for (x, name, dir, body) in jobs {
                    match write_skill(x, &name, body.as_deref().unwrap_or_default(), dir.as_deref()) {
                        Ok(_) => ok += 1,
                        Err(m) if m.ends_with("already exists") => there += 1,
                        Err(m) => failed.push(m),
                    }
                }
                let mut msg = format!("Installed {ok} skill cop{}", if ok == 1 { "y" } else { "ies" });
                if there > 0 {
                    msg += &format!(", {there} already there");
                }
                if let Some(f) = failed.first() {
                    msg += &format!(", {} failed: {f}", failed.len());
                }
                *s2.lock().unwrap() = Some((msg, ok == 0 && there == 0));
                ctx.request_repaint();
            });
            *installing = Some(slot);
        }
        if close || m.should_close() {
            filter.clear();
            *sel = 0;
            *preview_files = None;
            self.addons.found = None;
        }
    }

    fn skills(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, cwd: &str) {
        if let Some((r, text, saved)) = &mut self.edit {
            let mut back = false;
            ui.horizontal(|ui| {
                back = icon(ui, t, ic::ARROW_LEFT, "Back to skills").clicked();
                ui.label(strong(&r.name, t, 2.0));
                if text != saved && primary(ui, t, "Save").clicked() {
                    match std::fs::write(&r.path, &*text) {
                        Ok(()) => *saved = text.clone(),
                        Err(x) => e.toasts.push(crate::engine::Toast::new(format!("Could not save: {x}"), true)),
                    }
                }
            });
            ui.label(txt(&r.path, t, -2.0, t.muted));
            ui.add(TextEdit::multiline(text).code_editor().desired_width(f32::INFINITY).desired_rows(28));
            if back {
                self.edit = None;
                e.refresh_skills(cwd);
            }
            return;
        }
        title(ui, t, "Skills", "Claude switches apply in Tandem. ChatGPT switches also update Codex. Grok and Cursor skills stay on.");
        ui.horizontal_wrapped(|ui| {
            ui.add(TextEdit::singleline(&mut self.skill_q).align(egui::Align2::LEFT_CENTER).hint_text("Find a skill").desired_width(240.0));
            if plain(ui, t, "Browse skills").clicked() {
                self.addons.category = Category::General;
                self.tab = Tab::Addons;
            }
            let agent = e.team().into_iter().find(|a| a.i() < 4);
            if ui.add_enabled_ui(agent.is_some(), |ui| primary(ui, t, "New skill")).inner
                .on_disabled_hover_text("Connect Claude, ChatGPT, Grok or Cursor to add a skill.").clicked()
            {
                self.new_skill = agent.map(|a| (a, String::new(), String::new()));
            }
            if plain(ui, t, "Refresh").clicked() {
                e.refresh_skills(cwd);
            }
        });
        if let Some((a, name, desc)) = &mut self.new_skill {
            let (mut make, mut cancel) = (false, false);
            let who: Vec<(Agent, &str, Color32)> = e.team().into_iter().filter(|a| a.i() < 4).map(|a| (a, a.name(), t.agent(a))).collect();
            ui.add_space(4.0);
            card(ui, t, |ui| {
                ui.set_width(ui.available_width());
                if !who.is_empty() {
                    row(ui, t, "For", "", |ui| segmented(ui, t, "nsk", a, &who));
                }
                row(ui, t, "Name", "Lowercase words joined by -", |ui| ui.add(TextEdit::singleline(name).desired_width(280.0)));
                row(ui, t, "When to use it", "", |ui| ui.add(TextEdit::singleline(desc).desired_width(280.0)));
                ui.horizontal(|ui| {
                    let ok = who.iter().any(|(agent, _, _)| *agent == *a) && !desc.trim().is_empty() && valid_name(name);
                    ui.add_enabled_ui(ok, |ui| make = primary(ui, t, "Create").clicked());
                    cancel = plain(ui, t, "Cancel").clicked();
                });
            });
            if make {
                let body = format!("---\nname: {name}\ndescription: {}\n---\n\n# {name}\n\nWrite the instructions here.\n", serde_json::to_string(desc.trim()).unwrap_or_default());
                match write_skill(*a, name, &body, None) {
                    Ok(p) => {
                        self.edit = Some((SkillRow { agent: *a, name: name.clone(), desc: desc.clone(), path: p, scope: "user".into(), enabled: true }, body.clone(), body));
                        self.new_skill = None;
                        return;
                    }
                    Err(x) => e.toast(x, true),
                }
            }
            if cancel {
                self.new_skill = None;
            }
        }
        let q = self.skill_q.to_lowercase();
        // Lists can run to hundreds of skills, so only the rows on screen are laid out, and
        // which agents already have a skill is worked out once per frame.
        let team = e.team();
        let names: Vec<std::collections::HashSet<String>> = Agent::ALL.iter().map(|a| e.skills[a.i()].iter().map(|k| k.name.clone()).collect()).collect();
        let row_height = (t.size * 2.8 + 30.0).max(70.0);
        for a in Agent::ALL {
            let shown: Vec<usize> = e.skills[a.i()].iter().enumerate().filter(|(_, r)| q.is_empty() || r.name.to_lowercase().contains(&q) || r.desc.to_lowercase().contains(&q)).map(|(n, _)| n).collect();
            if shown.is_empty() && e.skills[a.i()].is_empty() && (a.i() >= 4 || !team.contains(&a)) {
                continue;
            }
            section(ui, t, &format!("{}  ·  {}", a.name(), shown.len()));
            if shown.is_empty() {
                ui.label(txt("None found", t, -1.0, t.muted));
            }
            for n in shown {
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), row_height), Sense::hover());
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                let Some(r) = e.skills[a.i()].get(n).cloned() else { continue };
                let lack: Vec<Agent> = team.iter().copied().filter(|o| *o != a && o.i() < 4 && !names[o.i()].contains(&r.name)).collect();
                let mut child = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(rect.min, vec2(rect.width(), row_height - 4.0))).layout(Layout::top_down(Align::Min)));
                let ui = &mut child;
                Frame::new().fill(t.raised).stroke(Stroke::new(1., t.line)).corner_radius(t.r()).inner_margin(Margin::symmetric(16, 8)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_height(row_height - 4.0 - 22.0);
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width() - 150.0);
                            let name = if r.scope.is_empty() { r.name.clone() } else { format!("{}  ·  {}", r.name, r.scope) };
                            ui.add(Label::new(strong(&name, t, 0.0)).truncate()).on_hover_text(&name);
                            ui.add(Label::new(txt(util::one_line(&r.desc, 200), t, -2.0, t.muted)).truncate()).on_hover_text(&r.desc);
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut on = r.enabled;
                            if !a.is_acp() && toggle(ui, t, &mut on, &format!("{} on", r.name)).changed() {
                                e.set_skill(&r, on, cwd);
                            }
                            if icon(ui, t, ic::PENCIL_SIMPLE, "Edit").clicked()
                                && let Ok(x) = std::fs::read_to_string(&r.path)
                            {
                                self.edit = Some((r.clone(), x.clone(), x));
                            }
                            if !lack.is_empty() {
                                let b = icon(ui, t, ic::COPY_SIMPLE, "Copy to another agent");
                                let mut to = None;
                                Popup::menu(&b).show(|ui| menu_body(ui, 256., |ui| {
                                    for o in &lack {
                                        if menu_item(ui, t, ic::COPY_SIMPLE, &format!("Copy to {}", o.name())) {
                                            to = Some(*o);
                                        }
                                    }
                                }));
                                if let Some(o) = to {
                                    let dir = std::path::Path::new(&r.path).parent().map(|p| p.to_path_buf());
                                    match write_skill(o, &r.name, "", dir.as_deref()) {
                                        Ok(_) => e.toast(format!("Copied {} to {}", r.name, o.name()), false),
                                        Err(x) => e.toast(x, true),
                                    }
                                    e.refresh_skills(cwd);
                                }
                            }
                        });
                    });
                });
            }
        }
    }
}

pub fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.len() < 64 && !n.starts_with(['-', '.']) && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}
fn check_mcp(name: &str, http: bool, target: &str, any: bool) -> Option<String> {
    let t = target.trim();
    if !valid_name(name) {
        Some("Use letters, numbers, - and _ for the name".into())
    } else if http && !(t.starts_with("https://") || t.starts_with("http://localhost") || t.starts_with("http://127.0.0.1")) {
        Some("Enter an https:// address (http is allowed for localhost)".into())
    } else if t.is_empty() || t.starts_with('-') {
        Some("Enter the program to run".into())
    } else if !any {
        Some("Choose at least one agent".into())
    } else {
        None
    }
}
fn mcp_args(a: Agent, name: &str, http: bool, target: &str, args: &[String], env: &[String]) -> Vec<String> {
    let mut v: Vec<String> = vec!["mcp".into(), "add".into()];
    // Grok's command line follows Claude's.
    let claude = a != Agent::Codex;
    if claude {
        v.extend(["--scope".into(), "user".into()]);
    }
    if http {
        if claude {
            v.extend(["--transport".into(), "http".into(), name.into(), target.into()]);
        } else {
            v.extend([name.into(), "--url".into(), target.into()]);
        }
        return v;
    }
    v.push(name.into());
    for x in env {
        v.extend([if claude { "-e".into() } else { "--env".into() }, x.clone()]);
    }
    v.extend(["--".into(), target.into()]);
    v.extend(args.iter().cloned());
    v
}

fn cursor_entry(http: bool, target: &str, args: &[String], env: &[String]) -> serde_json::Value {
    if http {
        return serde_json::json!({"url":target});
    }
    let env: serde_json::Map<String, serde_json::Value> = env.iter().filter_map(|x| x.split_once('=')).map(|(k, v)| (k.trim().into(), v.into())).collect();
    serde_json::json!({"command":target,"args":args,"env":env})
}

fn write_skill(a: Agent, name: &str, body: &str, copy_from: Option<&std::path::Path>) -> Result<String, String> {
    let home = dirs::home_dir().ok_or("No home folder")?;
    let slug: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' }).collect();
    let folder = [".claude/skills", ".codex/skills", ".grok/skills", ".cursor/skills"].get(a.i()).ok_or(format!("{} has no skills folder", a.name()))?;
    let dir = home.join(folder).join(slug);
    if dir.exists() {
        return Err(format!("{} already exists", dir.display()));
    }
    let go = || -> std::io::Result<()> {
        match copy_from {
            Some(src) => copy_dir(src, &dir, 0),
            None => {
                std::fs::create_dir_all(&dir)?;
                std::fs::write(dir.join("SKILL.md"), body)
            }
        }
    };
    go().map_err(|e| e.to_string())?;
    Ok(dir.join("SKILL.md").to_string_lossy().to_string())
}
fn copy_dir(a: &std::path::Path, b: &std::path::Path, depth: u32) -> std::io::Result<()> {
    if depth > 8 {
        return Ok(());
    }
    std::fs::create_dir_all(b)?;
    for e in std::fs::read_dir(a)?.flatten() {
        let ft = e.file_type()?;
        // Links could point anywhere, so only real files are copied.
        if ft.is_dir() && e.file_name() != ".git" {
            copy_dir(&e.path(), &b.join(e.file_name()), depth + 1)?;
        } else if ft.is_file() {
            std::fs::copy(e.path(), b.join(e.file_name()))?;
        }
    }
    Ok(())
}

mod local;

fn title(ui: &mut Ui, t: &Theme, s: &str, hint: &str) {
    ui.label(RichText::new(s).font(t.b(9.0)));
    if !hint.is_empty() {
        ui.add(Label::new(txt(hint, t, -0.5, t.muted)).wrap());
    }
    ui.add_space(8.0);
}

fn pick<'a>(ui: &mut Ui, t: &Theme, id: impl std::hash::Hash + std::fmt::Debug, cur: &str, opts: impl Iterator<Item = (&'a str, &'a str, &'a str)>) -> Option<String> {
    let opts: Vec<_> = opts.collect();
    let label = opts.iter().find(|o| o.0 == cur).map_or(cur, |o| o.1).to_string();
    let r = ui.push_id(id, |ui| {
        ui.add(Button::new(txt(format!("{label}  {}", ic::CARET_DOWN), t, -0.5, t.text))
            .truncate().fill(t.raised).stroke(Stroke::new(1.0, t.line)))
    }).inner;
    let mut out = None;
    Popup::menu(&r).show(|ui| menu_body(ui, 304., |ui| {
        for o in &opts {
            if choice(ui, t, o.0 == cur, o.1, o.2, t.accent) {
                out = Some(o.0.to_string());
                ui.close();
            }
        }
    }));
    out
}

/// Keep every agent configurable, but avoid laying out dozens of full forms at once.
fn agent_picker(ui: &mut Ui, t: &Theme, e: &Engine, selected: &mut Option<Agent>) -> Agent {
    let team = e.team();
    let a = selected.get_or_insert_with(|| team.first().copied().unwrap_or(Agent::Claude));
    ui.horizontal(|ui| {
        ui.label(strong("Agent", t, 0.0));
        ComboBox::from_id_salt("agent-preferences").width(210.0).selected_text(a.name()).show_choices(ui, |ui| {
            for (in_team, label) in [(true, "Your team"), (false, "Other agents")] {
                let mut choices = Agent::ALL.into_iter().filter(|a| team.contains(a) == in_team).peekable();
                if choices.peek().is_none() { continue; }
                ui.label(txt(label, t, -1.5, t.muted));
                for who in choices {
                    ui.selectable_value(a, who, who.name());
                }
            }
        });
    });
    ui.add_space(8.0);
    *a
}

fn defaults(ui: &mut Ui, t: &Theme, e: &mut Engine, selected: &mut Option<Agent>) {
    title(ui, t, "Chat defaults", "Choose the starting settings for each agent. You can override them in a chat.");
    let a = agent_picker(ui, t, e, selected);
    ui.push_id(a, |ui| {
        let models = &e.models[a.i()];
        let def = if a == Agent::Local { "Choose a model in Local models or the composer.".into() } else if a.api().is_some() { "Choose a model in Accounts or in the composer.".into() } else { format!("{}, from your CLI settings", super::chat::default_label(e, a)) };
        let extra = &e.set.more_models[a.i()];
        let c = e.set.defaults.of_mut(a);
        row(ui, t, "Model", "", |ui| {
            let hints: Vec<String> = models.iter().map(|m| format!("{}\n{}", m.id, m.desc)).collect();
            let it = std::iter::once(("", if a.api().is_some() { "Select a model" } else { "Default" }, def.as_str()))
                .chain(models.iter().zip(&hints).map(|(m, h)| (m.id.as_str(), m.name.as_str(), h.as_str())))
                .chain(extra.iter().map(|m| (m.as_str(), m.as_str(), "Added by you")));
            let cur = find_model(models, &c.model).filter(|_| !c.model.is_empty()).map_or(c.model.clone(), |m| m.id.clone());
            if let Some(x) = pick(ui, t, ("m", a), &cur, it) {
                c.model = x;
            }
        });
        let ef = efforts(models, &c.model);
        if !c.effort.is_empty() && !models.is_empty() && !ef.contains(&c.effort) {
            c.effort.clear();
        }
        row(ui, t, "Effort", "Higher thinks longer and uses more of your limit", |ui| {
            let it = std::iter::once(("", "Default", "")).chain(ef.iter().map(|x| (x.as_str(), x.as_str(), "")));
            if let Some(x) = pick(ui, t, ("e", a), &c.effort, it) {
                c.effort = x;
            }
        });
        let hint = perms(a).iter().find(|p| p.0 == c.perm).map_or("", |p| p.2);
        row(ui, t, "Permission", hint, |ui| {
            if let Some(x) = pick(ui, t, ("p", a), &c.perm, perms(a).iter().copied()) {
                c.perm = x;
            }
        });
    });
    section(ui, t, "Team defaults");
    let team = e.team();
    let d = &mut e.set.defaults;
    row(ui, t, "Send to", "", |ui| super::chat::targets(ui, t, &team, &mut d.target));
    row(ui, t, "Workflow", d.flow.hint(), |ui| {
        ComboBox::from_id_salt("default-workflow").selected_text(d.flow.label()).show_choices(ui, |ui| {
            for flow in Flow::ALL {
                ui.selectable_value(&mut d.flow, flow, flow.label()).on_hover_text(flow.hint());
            }
        });
    });
    row(ui, t, "Goes first", "", |ui| {
        ComboBox::from_id_salt("default-lead").selected_text(d.lead.name()).show_choices(ui, |ui| {
            for a in team {
                ui.selectable_value(&mut d.lead, a, a.name());
            }
        });
    });
    row(ui, t, "Rounds at most", "", |ui| ui.add(DragValue::new(&mut d.rounds).range(1..=12)));
}

fn alerts(ui:&mut Ui,t:&Theme,s:&mut crate::settings::Settings) {
    use crate::sounds::Cue;
    title(ui,t,"Notifications","Short sounds generated locally. Muting leaves your individual choices intact.");
    card(ui,t,|ui|{
        ui.set_width(ui.available_width());
        row(ui,t,"Mute all sounds","Includes sound previews.",|ui|toggle(ui,t,&mut s.mute_sounds,"Mute all sounds"));
        row(ui,t,"Flash the taskbar","When Tandem is in the background.",|ui|toggle(ui,t,&mut s.notify,"Flash the taskbar"));
    });
    for cue in Cue::ALL {
        match cue {
            Cue::Provider=>section(ui,t,"Errors"),
            Cue::Approval=>section(ui,t,"Requests and decisions"),
            Cue::Update=>section(ui,t,"Activity"),
            _=>{}
        }
        ui.push_id(cue as usize,|ui|{
            ui.horizontal(|ui|{
                ui.label(txt(cue.label(),t,0.,t.text));
                ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                    let mut on=cue.enabled(s);
                    if toggle(ui,t,&mut on,cue.label()).changed() {
                        s.sound_choices.insert(format!("{cue:?}"),on);
                    }
                    if ui.add_enabled_ui(!s.mute_sounds,|ui|plain(ui,t,"Preview")).inner.clicked(){cue.play();}
                });
            });
        });
    }
}

fn appearance(ui: &mut Ui, t: &Theme, e: &mut Engine, editor: &mut super::editor::Editor) {
    title(ui, t, "Appearance", "Adjust the workspace for your screen and reading comfort.");
    let s = &mut e.set;
    section(ui,t,"Theme");
    editor.selector(ui,t,s);
    ui.label(txt("Preview a theme here, then apply or discard it. Fine-tune the result in Theme editor.",t,-1.,t.muted));
    section(ui, t, "Workspace");
    row(ui, t, "Layout", "Compact uses a smaller sidebar, header and composer.", |ui| {
        if segmented(ui,t,"workspace-layout",&mut s.compact,&[(false,"Standard",t.accent),(true,"Compact",t.accent)]) {
            s.tools_collapsed = s.compact;
        }
    });
    row(ui,t,"Collapse chat toolbar","Keep only the chat menu. You can also change this from the menu itself.",|ui| toggle(ui,t,&mut s.tools_collapsed,"Collapse chat toolbar"));
    section(ui, t, "Size and spacing");
    row(ui, t, "Interface scale", "Resize text, icons and controls together.", |ui| {
        // Scaling while dragging would move the slider under the pointer.
        let mut v = ui.data(|d| d.get_temp::<f32>(Id::unique("scale"))).unwrap_or(s.scale * 100.0);
        let r = ui.add(Slider::new(&mut v, 80.0..=160.0).step_by(5.0).fixed_decimals(0).suffix("%"));
        if r.drag_stopped() || (r.changed() && !r.dragged()) {
            s.scale = v / 100.0;
        }
        ui.data_mut(|d| { if r.dragged() { d.insert_temp(Id::unique("scale"), v); } else { d.remove::<f32>(Id::unique("scale")); } });
    });
    row(ui, t, "Chat width", "Limit the line length on wider screens.", |ui| ui.add(Slider::new(&mut s.chat_width, 560.0..=1400.0).step_by(20.0).suffix(" pt")));
    section(ui, t, "Motion and scrolling");
    row(ui,t,"Middle-click scrolling","Click the wheel and move up or down. Click again or press Esc to stop.",|ui| toggle(ui,t,&mut s.middle_scroll,"Middle-click scrolling"));
    row(ui,t,"Smooth scrolling","Ease wheel movement and jumps independently of interface animations.",|ui| toggle(ui,t,&mut s.smooth_scroll,"Smooth scrolling"));
    row(ui, t, "Animations", "Smooth transitions between views and controls.", |ui| toggle(ui, t, &mut s.animations, "Animations"));
    row(ui, t, "Pixel companions", "Show each enabled agent and its activity above the message box.", |ui| toggle(ui, t, &mut s.pixel_companions, "Pixel companions"));
}

fn personality(ui: &mut Ui, t: &Theme, e: &mut Engine, selected: &mut Option<Agent>) {
    title(ui, t, "Personality", "How each agent talks and thinks. Changes apply from its next message.");
    let a = agent_picker(ui, t, e, selected);
    ui.push_id(a, |ui| {
        let p = e.set.persona_mut(a);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for (n, d) in PERSONAS {
                let on = p.preset == n;
                let r = ui.add(Button::new(txt(n, t, -0.5, if on { t.accent } else { t.text })).fill(if on { t.tint(t.accent, 0.15) } else { t.raised }));
                let r = if d.is_empty() { r } else { r.on_hover_text(d) };
                if r.clicked() {
                    p.preset = n.into();
                }
            }
        });
        ui.add_space(4.0);
        ui.add(TextEdit::multiline(&mut p.custom).id_salt(("persona", a.i())).hint_text(format!("Anything else {} should always do", a.name())).desired_rows(4).desired_width(f32::INFINITY));
    });
    section(ui, t, "Shared rules");
    ui.add(TextEdit::multiline(&mut e.set.shared_rules).hint_text("Rules for every agent in every chat").desired_rows(5).desired_width(f32::INFINITY));
}

fn teamwork(ui: &mut Ui, t: &Theme, e: &mut Engine) {
    title(ui, t, "Teamwork", "Choose how the agents work together and what they can share.");
    let team = e.team();
    let s = &mut e.set;
    row(ui, t, "Share the conversation", "Each agent receives the messages since its last turn.", |ui| toggle(ui, t, &mut s.share_context, "Share the conversation"));
    row(ui, t, "Agent messages", "Agents can message and @mention each other within their own permissions. Messages wake idle agents. Cursor reads them after its current turn.", |ui| toggle(ui, t, &mut s.peer_tools, "Agent messages"));
    row(ui, t, "Share tools between agents", "In new chats, agents can use Claude and Cursor’s MCP servers and any agent’s skills.", |ui| {
        if toggle(ui, t, &mut s.share_mcp, "Share tools between agents").changed() {
            crate::mcp_share::ON.store(s.share_mcp, std::sync::atomic::Ordering::Relaxed);
        }
    });
    row(ui, t, "Message limit", "Maximum messages agents can send each other for each message you send.", |ui| ui.add(DragValue::new(&mut s.peer_limit).range(1..=60)));
    row(ui, t, "Browser access", "Agents can read and click pages in the browser panel.", |ui| toggle(ui, t, &mut s.browser_tools, "Browser access"));
    section(ui,t,"Grok Bot delegation");
    {
        use crate::grok_bots::Mode;
        let p=&mut s.bot_policy;
        ui.horizontal_wrapped(|ui|{
            for (mode,name) in [(Mode::Manual,"Manual"),(Mode::Approval,"Approval"),(Mode::Autonomous,"Autonomous")]{
                ui.selectable_value(&mut p.mode,mode,name);
            }
        });
        let note=if !s.peer_tools{"Agent messages are off. Only you can send tasks."}else{match p.mode{
            Mode::Manual=>"You assign cloud tasks. Agents can check status.",
            Mode::Approval=>"Review agent requests in Studio → Grok Bots before sending.",
            Mode::Autonomous=>"Agents send tasks and follow-ups to your cloud bots without asking. Task text leaves this PC and uses your shared plan. You can stop tracking in Studio."
        }};
        ui.label(txt(note,t,-1.,t.muted));
        ui.add_enabled_ui(p.mode==Mode::Autonomous,|ui|{
            row(ui,t,"Per user message","Shared by agents in this chat, including follow-ups.",|ui|ui.add(DragValue::new(&mut p.per_request).range(1..=40)));
            row(ui,t,"Concurrent tasks","Across chats. Close stale tracking in Studio to release a slot.",|ui|ui.add(DragValue::new(&mut p.concurrent).range(1..=32)));
            row(ui,t,"Concurrent per bot","Automatic routing favours available specialists and rotates equally busy bots.",|ui|ui.add(DragValue::new(&mut p.per_bot).range(1..=10)));
            row(ui,t,"Per hour","Automatic sends across all chats over the last 60 minutes.",|ui|ui.add(DragValue::new(&mut p.hourly).range(1..=200)));
        });
        row(ui,t,"Follow-up depth","Maximum linked questions after the initial assignment. Zero disables follow-ups.",|ui|ui.add(DragValue::new(&mut p.depth).range(0..=8)));
        if plain(ui,t,"Reset delegation limits").clicked(){
            *p=crate::grok_bots::Policy{mode:p.mode,..Default::default()};
        }
    }
    section(ui, t, "Agent strengths");
    ui.label(txt("Agents use these notes to decide who takes each task.", t, -1.0, t.muted));
    for a in team {
        // Only the first agents have a suggestion; any other agent on the team gets a general one.
        let hint = ["For example: writing and fixing code", "For example: ideas, planning, second opinions", "For example: fast answers, what people say on X", "For example: quick edits, other models"].get(a.i()).copied().unwrap_or("For example: what it does best");
        ui.add_space(4.0);
        ui.label(RichText::new(a.name()).font(t.b(-0.5)).color(t.agent(a)));
        ui.add(TextEdit::singleline(&mut s.strengths[a.i()]).align(egui::Align2::LEFT_CENTER).id_salt(("strength", a.i())).hint_text(hint).desired_width(f32::INFINITY));
    }
}

fn general(ui: &mut Ui, t: &Theme, e: &mut Engine, changelog: &mut bool) {
    title(ui, t, "General", "");
    let s = &mut e.set;
    #[cfg(any(windows, target_os = "linux"))]
    if crate::updater::enabled() {
        section(ui, t, "Updates");
        row(ui, t, "Check on startup", crate::updater::SOURCE, |ui| toggle(ui, t, &mut s.check_updates, "Check on startup"));
        if s.check_updates {
            row(ui, t, "Install automatically", "Updates take effect next time you open Tandem", |ui| toggle(ui, t, &mut s.install_updates, "Install automatically"));
        }
        let (status, action) = e.updater.status();
        let clicked = row(ui, t, if cfg!(windows) { "Windows app" } else { "Linux app" }, status, |ui| {
            action.is_some_and(|label| plain(ui, t, label).clicked())
        });
        if clicked {
            if e.updater.installed() {
                e.updater.toggle_restart();
                ui.ctx().request_repaint();
            } else if e.updater.available() {
                *changelog = true;
            } else {
                e.updater.start(ui.ctx(), false);
            }
        }
    }
    row(ui,t,"What’s new","Recent changes to Tandem",|ui| {
        if plain(ui,t,"Changelog").clicked() { *changelog = true; }
    });
    section(ui, t, "Chat");
    row(ui, t, "Enter sends the message", "Off: Ctrl+Enter sends and Enter starts a new line", |ui| toggle(ui, t, &mut s.send_on_enter, "Enter sends the message"));
    row(ui, t, "Show thinking", "", |ui| toggle(ui, t, &mut s.show_thinking, "Show thinking"));
    row(ui, t, "Group tool use", "Steps in a row show as one line, such as Run ×2 · Read ×5. Click it to see each one", |ui| toggle(ui, t, &mut s.compact_tools, "Group tool use"));
    row(ui, t, "Open file edits in the chat", "", |ui| toggle(ui, t, &mut s.expand_tools, "Open file edits in the chat"));

    section(ui, t, "Project");
    row(ui, t, "Let me undo an agent's changes", "Keep only changed files for up to 14 days or 512 MiB total. Excludes ignored files and files over 8 MiB. Needs Git.", |ui| toggle(ui, t, &mut s.undo, "Let me undo an agent's changes"));
    ui.collapsing("Clean up older versions",|ui|{
        ui.label("Permanently remove old full-project snapshots, review patches and revisions. Old undo and rerun actions will expire. Close older copies of Tandem first. Chats, projects, models and new undo records stay in place.");
        let key=ui.scope_id().with("legacy-cleanup");
        let state=ui.data(|d|d.get_temp::<Arc<Mutex<String>>>(key)).unwrap_or_default();
        let status=state.lock().unwrap().clone();
        if status=="Cleaning…" {ui.ctx().request_repaint_after_secs(0.5);}
        if !status.is_empty(){ui.label(&status);}
        if ui.add_enabled(status!="Cleaning…" && !util::design_preview(),Button::new("Delete old snapshots and reviews")).clicked(){
            *state.lock().unwrap()="Cleaning…".into();
            ui.data_mut(|d|d.insert_temp(key,state.clone()));
            std::thread::spawn(move||{
                *state.lock().unwrap()=match crate::snap::cleanup::legacy(){
                    Ok(n)=>format!("Removed {n} old stores and review bundles."),
                    Err(e)=>e.to_string(),
                };
            });
        }
    });
    row(ui, t, "Projects folder", "Its subfolders are offered for new chats", |ui| {
        if plain(ui, t, "Browse").clicked()
            && let Some(p) = rfd::FileDialog::new().pick_folder()
        {
            s.projects_root = p.to_string_lossy().to_string();
        }
        ui.add(TextEdit::singleline(&mut s.projects_root).align(egui::Align2::LEFT_CENTER).desired_width(240.0));
    });
    row(ui, t, "Terminal program", "", |ui| ui.add(TextEdit::singleline(&mut s.shell).align(egui::Align2::LEFT_CENTER).desired_width(240.0)));
    section(ui, t, "Browser");
    row(ui, t, "Home page", "", |ui| ui.add(TextEdit::singleline(&mut s.home_url).align(egui::Align2::LEFT_CENTER).desired_width(240.0)));
    row(ui, t, "Browser program", "Empty finds Chrome, Edge or Brave. Uses its own profile, separate from your usual one", |ui| ui.add(TextEdit::singleline(&mut s.chrome_path).align(egui::Align2::LEFT_CENTER).desired_width(240.0)));
    section(ui, t, "Keyboard");
    for (k, d) in [("Ctrl N", "New chat"), ("Ctrl K", "Search chats"), ("Ctrl F", "Find in this chat"), ("Ctrl B", "Sidebar"), ("Ctrl J", "Terminal"), ("Ctrl E", "Side panel"), ("Ctrl 1 to 5", "Send to everyone, or to one agent"), ("Ctrl ,", "Settings"), ("Esc", "Stop the agents")] {
        row(ui, t, d, "", |ui| ui.label(RichText::new(k).font(t.mono()).color(t.muted)));
    }
    section(ui, t, "Data");
    row(ui, t, if util::config_dir() == util::data_dir() { "Chats and settings" } else { "Chats and data" }, &util::data_dir().to_string_lossy(), |ui| {
        if plain(ui, t, "Open folder").clicked() {
            let _ = open::that(util::data_dir());
        }
    });
    if util::config_dir() != util::data_dir() {
        row(ui, t, "Settings", &util::config_dir().to_string_lossy(), |ui| {
            if plain(ui, t, "Open folder").clicked() {
                let _ = open::that(util::config_dir());
            }
        });
        row(ui, t, "Cache", &util::cache_dir().to_string_lossy(), |ui| {
            if plain(ui, t, "Open folder").clicked() {
                let _ = open::that(util::cache_dir());
            }
        });
    }
    ui.label(txt(format!("Tandem {}", env!("CARGO_PKG_VERSION")), t, -1.5, t.muted));
}

/// Control from a phone on the same network.
fn phone(ui: &mut Ui, t: &Theme, s: &mut crate::settings::Settings) {
    title(ui, t, "Phone", "Use Tandem from your phone while you are away from your desk, on the same Wi-Fi");
    let was = s.remote_on;
    row(ui, t, "Control Tandem from your phone", "Phones on the same Wi-Fi can read your chats, send messages and answer approvals, once paired with a code", |ui| toggle(ui, t, &mut s.remote_on, "Control Tandem from your phone"));
    if was != s.remote_on {
        s.save();
    }
    if !s.remote_on {
        return;
    }
    let problem = crate::remote::problem();
    let addr = match crate::remote::local_ip() {
        Some(ip) => format!("http://{ip}:{}", s.remote_port),
        None => "Not connected to a network".into(),
    };
    let address_hint = if cfg!(windows) {
        "Open it on the phone, or type it into the Tandem phone app. Windows may ask once whether to allow Tandem on private networks: allow it"
    } else {
        "Open it on the phone, or type it into the Tandem phone app. Allow this port in your firewall on your local network if needed"
    };
    row(ui, t, "Address", address_hint, |ui| {
        if plain(ui, t, "Copy").clicked() {
            ui.ctx().copy_text(addr.clone());
        }
        ui.label(RichText::new(&addr).font(t.mono()).color(t.text));
    });
    if !problem.is_empty() {
        ui.label(txt(&problem, t, -1.0, t.bad));
    }
    row(ui, t, "Port", "Change it if another program already uses this one", |ui| {
        let mut p = s.remote_port;
        if ui.add(DragValue::new(&mut p).range(1024..=65535)).changed() {
            s.remote_port = p;
            s.save();
        }
    });
    match crate::remote::code() {
        Some((code, left)) => {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
            row(ui, t, "Pairing code", &format!("Enter it on the phone. It works once, for {}:{:02} more", left / 60, left % 60), |ui| {
                if plain(ui, t, "Cancel").clicked() {
                    crate::remote::cancel_code();
                }
                ui.label(RichText::new(format!("{} {}", &code[..3], &code[3..])).font(FontId::monospace(26.0)).color(t.accent));
            });
        }
        None => {
            row(ui, t, "Pair a phone", "Shows a code to enter on the phone", |ui| {
                if primary(ui, t, "Show a pairing code").clicked() {
                    crate::remote::new_code();
                }
            });
        }
    }
    let mut remove = None;
    for (n, d) in s.remote_devices.iter().enumerate() {
        let when = chrono::DateTime::from_timestamp(d.added, 0).map(|x| x.with_timezone(&chrono::Local).format("Paired %e %b %Y").to_string()).unwrap_or_default();
        row(ui, t, &d.name, &when, |ui| {
            if plain(ui, t, "Remove").clicked() {
                remove = Some(n);
            }
        });
    }
    if let Some(n) = remove {
        s.remote_devices.remove(n);
        s.save();
    }
}

/// A titled card listing connections, or nothing when there are none.
fn group(ui: &mut Ui, t: &Theme, heading: &str, list: &[Agent], mut each: impl FnMut(&mut Ui, Agent)) {
    if list.is_empty() { return; }
    section(ui, t, heading);
    Frame::new().fill(t.raised).corner_radius(t.r()).inner_margin(Margin::symmetric(12, 4)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 4.0;
        for a in list {
            ui.push_id(a, |ui| each(ui, *a));
        }
    });
}

/// The clickable part of a connection's row, with room left for its switch.
fn account_row(ui: &mut Ui, t: &Theme, a: Agent, on: bool, expanded: bool, status: &str, color: Color32) -> Response {
    let w = (ui.available_width() - 56.0).max(80.0);
    let stacked = w < t.size * 22.0;
    let height = if stacked { t.size * 2.0 + 24.0 } else { t.size + 26.0 };
    let (rect, r) = ui.allocate_exact_size(vec2(w, height), Sense::click());
    let h = anim(ui, t, r.id, r.hovered() || r.has_focus() || expanded);
    let pos = rect.left_center();
    let p = ui.painter_at(rect);
    p.rect_filled(rect, t.r_small(), mix(t.raised, t.hover(), h));
    p.text(pos + vec2(14.0, 0.0), Align2::CENTER_CENTER, if expanded { ic::CARET_DOWN } else { ic::CARET_RIGHT }, t.f(-2.0), t.muted);
    super::marks::paint(ui, a, pos + vec2(34., 0.), 17., if on { t.agent(a) } else { mix(t.muted, t.raised, 0.42) });
    let offset = if stacked && !status.is_empty() { 0.63 * t.size } else { 0.0 };
    p.text(pos + vec2(48.0, -offset), Align2::LEFT_CENTER, a.name(), t.b(0.0), if on { t.text } else { mix(t.text, t.muted, 0.4) });
    if stacked {
        p.text(pos + vec2(48.0, offset), Align2::LEFT_CENTER, status, t.f(-1.0), color);
    } else {
        p.text(rect.right_center() - vec2(8.0, 0.0), Align2::RIGHT_CENTER, status, t.f(-1.0), color);
    }
    focus_ring(ui, t, &r);
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, expanded, format!("{} · {}", a.name(), if on { status } else { "Off" })));
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_cannot_be_flags_or_paths() {
        for n in ["", "-x", "../a", "a b", "a/b", ".x"] {
            assert!(!valid_name(n), "{n}");
        }
        assert!(valid_name("my-server_2"));
    }
    #[test]
    fn mcp_commands() {
        let a = mcp_args(Agent::Claude, "x", false, "npx", &["-y".into(), "p".into()], &["K=v".into()]);
        assert_eq!(a.join(" "), "mcp add --scope user x -e K=v -- npx -y p");
        let b = mcp_args(Agent::Codex, "x", true, "https://a", &[], &[]);
        assert_eq!(b.join(" "), "mcp add x --url https://a");
        let g = mcp_args(Agent::Grok, "x", true, "https://a", &[], &[]);
        assert_eq!(g.join(" "), "mcp add --scope user --transport http x https://a");
        assert_eq!(cursor_entry(false, "npx", &["-y".into()], &["K=v=w".into()]).to_string(), r#"{"command":"npx","args":["-y"],"env":{"K":"v=w"}}"#);
        assert!(check_mcp("x", true, "http://evil", true).is_some());
        assert!(check_mcp("x", true, "https://ok", true).is_none());
    }
}
