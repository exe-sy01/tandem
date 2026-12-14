//! Settings pages.
use super::chat::efforts;
use super::theme::{self, Theme};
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
    Defaults,
    Appearance,
    Fonts,
    Personality,
    Teamwork,
    Mcp,
    Skills,
    Phone,
    General,
}
const TABS: [(Tab, &str, &str); 10] = [
    (Tab::Accounts, ic::USER_CIRCLE, "Accounts"),
    (Tab::Defaults, ic::SLIDERS_HORIZONTAL, "New chat defaults"),
    (Tab::Appearance, ic::PALETTE, "Appearance"),
    (Tab::Fonts, ic::TEXT_AA, "Fonts"),
    (Tab::Personality, ic::SMILEY, "Personality"),
    (Tab::Teamwork, ic::CHATS, "Teamwork"),
    (Tab::Mcp, ic::PLUGS_CONNECTED, "MCP servers"),
    (Tab::Skills, ic::LIGHTNING, "Skills"),
    (Tab::Phone, ic::DEVICE_MOBILE, "Phone"),
    (Tab::General, ic::GEAR_SIX, "General"),
];

#[derive(Default)]
pub struct Prefs {
    pub tab: Tab,
    last: Option<Tab>,
    cli_details: Option<Agent>,
    api_provider: Option<Agent>,
    api_key: String,
    has_api_key: bool,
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
    pub run: Option<(String, String, Vec<String>)>,
    pub fonts_dirty: bool,
    pub replay_tour: bool,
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

impl Prefs {
    pub fn show(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, cwd: &str) {
        if self.last != Some(self.tab) {
            self.last = Some(self.tab);
            match self.tab {
                Tab::Mcp => e.refresh_mcp(cwd),
                Tab::Skills => e.refresh_skills(cwd),
                _ => {}
            }
        }
        Panel::top("settings-nav").show_separator_line(true).frame(Frame::new().fill(t.panel).inner_margin(Margin::symmetric(18,10))).show(ui,|ui|{
            ui.label(RichText::new("Settings").font(t.b(8.)));
            ui.add_space(5.);
            ui.horizontal_wrapped(|ui|{
                ui.spacing_mut().item_spacing=vec2(5.,4.);
                for (tab,g,label) in TABS {
                    if ui.selectable_label(self.tab==tab,format!("{g}  {label}")).clicked(){self.tab=tab;}
                }
            });
        });
        let before = ui.input(|i| !i.events.is_empty()).then(|| serde_json::to_string(&e.set).unwrap_or_default());
        let fonts_before = (e.set.ui_font.clone(), e.set.code_font.clone(), self.preview.clone());
        CentralPanel::default().frame(Frame::new()).show(ui, |ui| {
            ScrollArea::vertical().id_salt(("prefs", self.tab as u8)).auto_shrink([false, false]).show(ui, |ui| {
                Frame::new().inner_margin(Margin { left: 20, right: 28, top: 20, bottom: 28 }).show(ui, |ui| {
                    ui.set_max_width(780.0);
                    match self.tab {
                        Tab::Accounts => self.accounts(ui, t, e),
                        Tab::Defaults => defaults(ui, t, e),
                        Tab::Appearance => appearance(ui, t, e, &mut self.replay_tour),
                        Tab::Fonts => self.fonts(ui, t, e),
                        Tab::Personality => personality(ui, t, e),
                        Tab::Teamwork => teamwork(ui, t, e),
                        Tab::Mcp => self.mcp(ui, t, e, cwd),
                        Tab::Skills => self.skills(ui, t, e, cwd),
                        Tab::Phone => phone(ui, t, &mut e.set),
                        Tab::General => general(ui, t, e),
                    }
                });
            });
        });
        if fonts_before != (e.set.ui_font.clone(), e.set.code_font.clone(), self.preview.clone()) {
            self.fonts_dirty = true;
        }
        if before.is_some_and(|value| value != serde_json::to_string(&e.set).unwrap_or_default()) {
            e.set.save();
        }
    }

    fn accounts(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine) {
        title(ui, t, "Accounts", "Choose a direct API connection or a signed-in CLI for your team.");
        self.direct_api(ui, t, e);
        section(ui, t, "CLI connections");
        for a in Agent::ALL.into_iter().filter(|a| a.api().is_none()) {
            let acc = e.account[a.i()].clone();
            let exe = e.exe(a);
            let clis = e.clis[a.i()].clone();
            let used = clis.iter().find(|c| Some(&c.path) == exe.as_ref()).cloned();
            let on = !e.set.off.contains(&a) && (!a.connection() || e.set.enabled_connections.contains(&a));
            card(ui, t, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.5, t.agent(a));
                    let expanded = self.cli_details == Some(a);
                    if ui.add(Button::new(strong(format!("{}  {}",if expanded{ic::CARET_DOWN}else{ic::CARET_RIGHT},a.name()),t,1.)).frame(false)).on_hover_text("Connection details and sign-in").clicked() {
                        self.cli_details = if expanded {None} else {Some(a)};
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut want = on;
                        if toggle(ui, t, &mut want, &format!("{} in the team", a.name())).on_hover_text("In the team").changed() {
                            e.set.off.retain(|x| *x != a);
                            // Somebody has to be left to talk to.
                            if a.connection() {
                                e.set.enabled_connections.retain(|other| *other != a);
                                if want { e.set.enabled_connections.push(a); }
                            } else if !want && e.team().iter().any(|other| *other != a) {
                                e.set.off.push(a);
                            }
                            if want {
                                e.start(a);
                            }
                        }
                        ui.add_space(6.0);
                        let (g, l, c) = if util::design_preview() { (ic::CIRCLE_DASHED, "Sample connection".into(), t.muted) } else if !on {
                            (ic::CIRCLE_DASHED, "Off".into(), t.muted)
                        } else if acc.error == crate::acp::SIGNED_OUT {
                            (ic::CIRCLE_DASHED, "Not signed in".into(), t.muted)
                        } else if !acc.error.is_empty() {
                            (ic::WARNING_CIRCLE, acc.error.clone(), t.bad)
                        } else if a.connection() && exe.is_some() {
                            (ic::PLUGS_CONNECTED, "CLI available".into(), t.accent)
                        } else if acc.subscription {
                            (ic::CHECK_CIRCLE, format!("{} subscription", super::usage::plan_name(&acc.plan)), t.good)
                        } else if acc.signed_in {
                            (ic::WARNING, "Using an API key, not a subscription".into(), t.warn)
                        } else {
                            (ic::CIRCLE_DASHED, "Checking sign-in".into(), t.muted)
                        };
                        ui.label(txt(format!("{g}  {l}"), t, -1.0, c));
                    });
                });
                if self.cli_details != Some(a) {return;}
                let line = match (&used, &exe) {
                    _ if util::design_preview() => format!("{} · preview", a.program()),
                    (Some(c), _) => format!("Using {} {}", c.source, c.version),
                    (None, Some(p)) => p.to_string_lossy().to_string(),
                    _ => format!("{} was not found on this PC", a.program()),
                };
                ui.label(txt(line, t, -1.0, t.text)).on_hover_text(exe.as_ref().map_or(String::new(), |p| p.to_string_lossy().to_string()));
                ui.add_space(6.0);
                ui.horizontal(|ui| {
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
                            self.run = Some((format!("{} sign-in", a.name()), x.clone(), args));
                        }
                        // Desktop apps update their own copy.
                        if !a.connection() && used.as_ref().is_none_or(|c| !c.source.contains("desktop")) && plain(ui, t, "Update").clicked() {
                            self.run = Some((format!("{} update", a.name()), x, up));
                        }
                    }
                    if plain(ui, t, "Reconnect").clicked() {
                        e.start(a);
                    }
                });
                ui.add_space(6.0);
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
                let typing = ui.add(TextEdit::singleline(p).hint_text("Or a program path of your own").desired_width(f32::INFINITY));
                // Reconnecting ends a running turn, so only do it when the program really changed.
                let key = Id::unique(("cli-was", a.i()));
                if typing.gained_focus() {
                    ui.data_mut(|d| d.insert_temp(key, before.clone()));
                }
                let typed = typing.lost_focus() && ui.data(|d| d.get_temp::<String>(key)).is_some_and(|was| was != *p);
                if typed || (*p != before && !typing.has_focus() && !typing.lost_focus()) {
                    e.connect(a);
                }
            });
            ui.add_space(10.0);
        }
    }

    fn direct_api(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine) {
        let mut selected = self.api_provider.unwrap_or(Agent::OpenAI);
        section(ui, t, "Direct provider API");
        card(ui, t, |ui| {
            ui.set_width(ui.available_width());
            ComboBox::from_id_salt("api-provider").selected_text(selected.name()).show_ui(ui, |ui| {
                for p in crate::api::PROVIDERS { ui.selectable_value(&mut selected, p.agent, p.name); }
            });
            let p = selected.api().unwrap();
            if self.api_provider != Some(selected) {
                self.api_key.clear();
                self.api_provider = Some(selected);
                self.has_api_key = !util::design_preview() && crate::api::has_key(p);
                if self.has_api_key && e.models[selected.i()].is_empty() { e.connect(selected); }
            }
            ui.label(txt(p.base, t, -1.5, t.muted));
            let mut on = e.set.enabled_connections.contains(&selected);
            ui.horizontal(|ui| {
                if toggle(ui, t, &mut on, "Available in chat").changed() {
                    e.set.enabled_connections.retain(|a| *a != selected);
                    if on { e.set.enabled_connections.push(selected); }
                    e.set.save();
                }
                ui.label("Available in chat");
            });
            let mut tools = !e.set.api_text_only.contains(&selected);
            if ui.checkbox(&mut tools, "Send Tandem tools with requests").changed() {
                e.set.api_text_only.retain(|a| *a != selected);
                if !tools { e.set.api_text_only.push(selected); }
            }
            let demo = util::design_preview();
            if !demo && self.has_api_key { ui.label(txt("Key available", t, -1.0, t.good)); }
            if demo { ui.label(txt("Preview models · keys are entered in your regular workspace.", t, -1.0, t.muted)); }
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled(!demo, TextEdit::singleline(&mut self.api_key).password(true).hint_text(format!("API key or set {}", p.env)));
                if ui.add_enabled(!demo && !self.api_key.trim().is_empty(), Button::new("Save key")).clicked() {
                    match crate::api::save_key(p, self.api_key.trim()) {
                        Ok(()) => { self.api_key.clear(); self.has_api_key = true; e.toast("Key saved to Windows Credential Manager.", false); e.connect(selected); }
                        Err(err) => e.toast(err, true),
                    }
                }
                if ui.add_enabled(!demo, Button::new("Refresh models")).clicked() { e.connect(selected); }
                if ui.add_enabled(!demo, Button::new("Forget saved key")).clicked() {
                    match crate::api::remove_key(p) {
                        Ok(()) => { self.has_api_key = crate::api::has_key(p); e.models[selected.i()].clear(); e.toast("Saved key cleared.", false); }
                        Err(error) => e.toast(error,true),
                    }
                }
            });
            let cfg = e.set.defaults.of_mut(selected);
            ui.horizontal_wrapped(|ui| {
                ui.label("Default model");
                let models = &e.models[selected.i()];
                if !models.is_empty() {
                    ComboBox::from_id_salt(("api-model", selected)).selected_text(if cfg.model.is_empty() { "Select a model" } else { &cfg.model }).show_ui(ui, |ui| {
                        for m in models { ui.selectable_value(&mut cfg.model, m.id.clone(), &m.name); }
                    });
                }
                ui.add(TextEdit::singleline(&mut cfg.model).hint_text("Exact model ID").desired_width(195.0));
            });
        });
    }

    fn fonts(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine) {
        title(ui, t, "Fonts", "Pick from the fonts installed on this PC. Select one to preview it, then choose where to use it.");
        if self.fonts.lock().unwrap().is_none() {
            let f = self.fonts.clone();
            let c = ui.ctx().clone();
            *f.lock().unwrap() = Some(vec![]);
            std::thread::spawn(move || {
                let l = theme::families();
                *f.lock().unwrap() = Some(l);
                c.request_repaint();
            });
        }
        row(ui, t, "Interface text size", "", |ui| ui.add(Slider::new(&mut e.set.font_size, 11.0..=20.0).step_by(0.5)));
        row(ui, t, "Code text size", "", |ui| ui.add(Slider::new(&mut e.set.code_size, 10.0..=20.0).step_by(0.5)));
        row(ui, t, "In use", "", |ui| ui.label(txt(format!("{} for text, {} for code", e.set.ui_font, e.set.code_font), t, -1.0, t.muted)));
        if self.sample.is_empty() {
            self.sample = "The quick brown fox jumps over 13 lazy dogs".into();
        }
        if !self.preview.is_empty() {
            let pf = theme::preview();
            card(ui, t, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(strong(&self.preview, t, 0.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if plain(ui, t, "Use for code").clicked() {
                            e.set.code_font = self.preview.clone();
                        }
                        if primary(ui, t, "Use for text").clicked() {
                            e.set.ui_font = self.preview.clone();
                        }
                    });
                });
                ui.add_space(4.0);
                for s in [26.0, 18.0, 14.0] {
                    ui.add(Label::new(RichText::new(&self.sample).font(FontId::new(s, pf.clone()))).wrap());
                }
                ui.add(Label::new(RichText::new("fn main() { let x = 0O1lI; println!(\"{x:?}\"); } // => != <=").font(FontId::new(e.set.code_size, pf))).wrap());
                ui.add_space(4.0);
                ui.add(TextEdit::singleline(&mut self.sample).hint_text("Your own sample text").desired_width(f32::INFINITY));
            });
            ui.add_space(8.0);
        }
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut self.font_q).hint_text("Find a font").desired_width(260.0));
            toggle(ui, t, &mut self.mono_only, "Monospaced only");
            ui.label(txt("Monospaced only", t, -1.0, t.muted));
        });
        ui.add_space(4.0);
        let q = self.font_q.to_lowercase();
        let list: Vec<String> = self.fonts.lock().unwrap().iter().flatten().filter(|f| (!self.mono_only || f.1) && f.0.to_lowercase().contains(&q)).map(|f| f.0.clone()).collect();
        if list.is_empty() {
            ui.label(txt("No fonts to show yet", t, -1.0, t.muted));
        }
        ScrollArea::vertical().id_salt("fontlist").max_height(340.0).auto_shrink([false, true]).show_rows(ui, 28.0, list.len(), |ui, r| {
            for f in &list[r] {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
                if resp.hovered() || *f == self.preview {
                    ui.painter().rect_filled(rect, t.r_small(), t.raised);
                }
                let font = if *f == self.preview { FontId::new(t.size, theme::preview()) } else { t.f(0.0) };
                ui.painter().text(rect.left_center() + vec2(10.0, 0.0), Align2::LEFT_CENTER, f, font, t.text);
                let used = [(*f == e.set.ui_font, "text"), (*f == e.set.code_font, "code")].iter().filter(|x| x.0).map(|x| x.1).collect::<Vec<_>>().join(", ");
                ui.painter().text(rect.right_center() - vec2(10.0, 0.0), Align2::RIGHT_CENTER, used, t.f(-2.0), t.accent);
                if resp.clicked() {
                    self.preview = f.clone();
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
                ui.add_space(2.0);
            }
        }
        if let Some(r) = self.remove.clone() {
            let m = Modal::new(Id::unique("rm-mcp")).show(ui.ctx(), |ui| {
                ui.set_width(380.0);
                ui.label(strong(format!("Remove {} from {}?", r.name, r.agent.name()), t, 2.0));
                ui.add(Label::new(txt("This deletes its entry, including any keys saved with it, from the agent's own config. It can't be undone here.", t, -0.5, t.muted)).wrap());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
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
            });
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
            row(ui, t, "Name", "Letters, numbers, - and _", |ui| ui.add(TextEdit::singleline(&mut f.name).desired_width(280.0)));
            row(ui, t, "Connection", "", |ui| segmented(ui, t, "mcpk", &mut f.http, &[(false, "Local program", t.text), (true, "Web address", t.text)]));
            row(ui, t, if f.http { "URL" } else { "Program" }, if f.http { "" } else { "For example npx or C:/tools/server.exe" }, |ui| ui.add(TextEdit::singleline(&mut f.target).desired_width(280.0)));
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

    fn skills(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, cwd: &str) {
        if let Some((r, text, saved)) = &mut self.edit {
            let mut back = false;
            ui.horizontal(|ui| {
                back = icon(ui, t, ic::ARROW_LEFT, "Back to skills").clicked();
                ui.label(strong(&r.name, t, 2.0));
                if text != saved && primary(ui, t, "Save").clicked() {
                    match std::fs::write(&r.path, &*text) {
                        Ok(()) => *saved = text.clone(),
                        Err(x) => e.toasts.push((format!("Could not save: {x}"), true, std::time::Instant::now())),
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
        title(ui, t, "Skills", "Reusable instructions. Switching a Claude skill off here applies inside Tandem only; ChatGPT skills are switched in Codex itself. Grok and Cursor skills are always on.");
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut self.skill_q).hint_text("Find a skill").desired_width(240.0));
            if primary(ui, t, "New skill").clicked() {
                self.new_skill = Some((Agent::Claude, String::new(), String::new()));
            }
            if plain(ui, t, "Refresh").clicked() {
                e.refresh_skills(cwd);
            }
        });
        if let Some((a, name, desc)) = &mut self.new_skill {
            let (mut make, mut cancel) = (false, false);
            let who: Vec<(Agent, &str, Color32)> = e.team().into_iter().map(|a| (a, a.name(), t.agent(a))).collect();
            ui.add_space(6.0);
            card(ui, t, |ui| {
                ui.set_width(ui.available_width());
                row(ui, t, "For", "", |ui| segmented(ui, t, "nsk", a, &who));
                row(ui, t, "Name", "Lowercase words joined by -", |ui| ui.add(TextEdit::singleline(name).desired_width(280.0)));
                row(ui, t, "When to use it", "", |ui| ui.add(TextEdit::singleline(desc).desired_width(280.0)));
                ui.horizontal(|ui| {
                    let ok = !desc.trim().is_empty() && valid_name(name);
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
        for a in Agent::ALL {
            section(ui, t, a.name());
            let rows: Vec<SkillRow> = e.skills[a.i()].iter().filter(|r| r.name.to_lowercase().contains(&q) || r.desc.to_lowercase().contains(&q)).cloned().collect();
            if rows.is_empty() {
                ui.label(txt("None found", t, -1.0, t.muted));
            }
            for r in rows {
                card(ui, t, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(ui.available_width() - 150.0);
                            ui.horizontal(|ui| {
                                ui.label(strong(&r.name, t, 0.0));
                                ui.label(txt(&r.scope, t, -2.0, t.muted));
                            });
                            ui.add(Label::new(txt(util::one_line(&r.desc, 160), t, -2.0, t.muted)).wrap());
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
                            let lack: Vec<Agent> = e.team().into_iter().filter(|o| *o != a && !e.skills[o.i()].iter().any(|k| k.name == r.name)).collect();
                            if !lack.is_empty() {
                                let b = icon(ui, t, ic::COPY_SIMPLE, "Copy to another agent");
                                let mut to = None;
                                Popup::menu(&b).width(180.0).show(|ui| {
                                    ui.set_width(180.0);
                                    for o in &lack {
                                        if menu_item(ui, t, ic::COPY_SIMPLE, &format!("Copy to {}", o.name())) {
                                            to = Some(*o);
                                        }
                                    }
                                });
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
                ui.add_space(2.0);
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
    let dir = home.join([".claude/skills", ".codex/skills", ".grok/skills", ".cursor/skills"][a.i()]).join(slug);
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

fn title(ui: &mut Ui, t: &Theme, s: &str, hint: &str) {
    ui.label(RichText::new(s).font(t.b(6.0)));
    if !hint.is_empty() {
        ui.add(Label::new(txt(hint, t, -0.5, t.muted)).wrap());
    }
    ui.add_space(10.0);
}

fn pick<'a>(ui: &mut Ui, t: &Theme, id: impl std::hash::Hash + std::fmt::Debug, cur: &str, opts: impl Iterator<Item = (&'a str, &'a str, &'a str)>) -> Option<String> {
    let opts: Vec<_> = opts.collect();
    let label = opts.iter().find(|o| o.0 == cur).map_or(cur, |o| o.1).to_string();
    let _ = id;
    let r = ui.add(Button::new(txt(format!("{label}  {}", ic::CARET_DOWN), t, -0.5, t.text)).fill(t.raised).stroke(Stroke::new(1.0, t.line)));
    let mut out = None;
    Popup::menu(&r).width(300.0).show(|ui| {
        ui.set_width(300.0);
        ScrollArea::vertical().max_height(340.0).show(ui, |ui| {
            for o in &opts {
                if choice(ui, t, o.0 == cur, o.1, o.2, t.accent) {
                    out = Some(o.0.to_string());
                    ui.close();
                }
            }
        });
    });
    out
}

fn defaults(ui: &mut Ui, t: &Theme, e: &mut Engine) {
    title(ui, t, "New chat defaults", "Each chat can change these from its message box.");
    for a in Agent::ALL {
        section(ui, t, a.name());
        let models = e.models[a.i()].clone();
        let def = format!("{}, from your CLI settings", super::chat::default_label(e, a));
        let extra = e.set.more_models[a.i()].clone();
        let c = e.set.defaults.of_mut(a);
        row(ui, t, "Model", "", |ui| {
            let hints: Vec<String> = models.iter().map(|m| format!("{}\n{}", m.id, m.desc)).collect();
            let it = std::iter::once(("", "Default", def.as_str()))
                .chain(models.iter().zip(&hints).map(|(m, h)| (m.id.as_str(), m.name.as_str(), h.as_str())))
                .chain(extra.iter().map(|m| (m.as_str(), m.as_str(), "Added by you")));
            let cur = find_model(&models, &c.model).filter(|_| !c.model.is_empty()).map_or(c.model.clone(), |m| m.id.clone());
            if let Some(x) = pick(ui, t, ("m", a), &cur, it) {
                c.model = x;
            }
        });
        let ef = efforts(&models, &c.model);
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
    }
    section(ui, t, "Several together");
    let team = e.team();
    let d = &mut e.set.defaults;
    row(ui, t, "Send to", "", |ui| super::chat::targets(ui, t, &team, &mut d.target));
    row(ui, t, "Style", d.flow.hint(), |ui| {
        let options = Flow::ALL.map(|flow| (flow, flow.label(), t.text));
        segmented(ui, t, "df", &mut d.flow, &options)
    });
    let who: Vec<(Agent, &str, Color32)> = team.iter().map(|a| (*a, a.name(), t.agent(*a))).collect();
    row(ui, t, "Goes first", "", |ui| segmented(ui, t, "dl", &mut d.lead, &who));
    row(ui, t, "Rounds at most", "", |ui| ui.add(DragValue::new(&mut d.rounds).range(1..=12)));
}

fn appearance(ui: &mut Ui, t: &Theme, e: &mut Engine, replay_tour: &mut bool) {
    title(ui, t, "Appearance", "");
    let s = &mut e.set;
    section(ui, t, "Accent");
    super::design::accent_picker(ui, t, &mut s.accent);
    section(ui, t, "Workspace template");
    if plain(ui, t, "Take the style tour").clicked() { *replay_tour = true; }
    ui.horizontal_wrapped(|ui| {
        for layout in crate::layout::Template::ALL {
            if ui.selectable_label(s.layout == layout, layout.name()).on_hover_text(layout.description()).clicked() { layout.apply(s); }
        }
    });
    section(ui, t, "Layout");
    row(ui, t, "Interface scale", "", |ui| {
        // Scaling while dragging would move the slider under the pointer.
        let mut v = ui.data(|d| d.get_temp::<f32>(Id::unique("scale"))).unwrap_or(s.scale);
        let r = ui.add(Slider::new(&mut v, 0.8..=1.6).step_by(0.05));
        if r.drag_stopped() || (r.changed() && !r.dragged()) {
            s.scale = v;
        }
        ui.data_mut(|d| { if r.dragged() { d.insert_temp(Id::unique("scale"), v); } else { d.remove::<f32>(Id::unique("scale")); } });
    });
    row(ui, t, "Corner rounding", "", |ui| ui.add(Slider::new(&mut s.radius, 0.0..=16.0).step_by(1.0)));
    row(ui, t, "Chat width", "", |ui| ui.add(Slider::new(&mut s.chat_width, 560.0..=1400.0).step_by(20.0)));
    row(ui, t, "Compact spacing", "", |ui| toggle(ui, t, &mut s.compact, "Compact spacing"));
    row(ui, t, "Animations", "", |ui| toggle(ui, t, &mut s.animations, "Animations"));
}

fn personality(ui: &mut Ui, t: &Theme, e: &mut Engine) {
    title(ui, t, "Personality", "How each agent talks and thinks. Changes apply from its next message.");
    for a in Agent::ALL {
        section(ui, t, a.name());
        let p = e.set.persona_mut(a);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            for (n, d) in PERSONAS {
                let on = p.preset == n;
                let r = ui.add(Button::new(txt(n, t, -0.5, if on { t.on(t.agent(a)) } else { t.text })).fill(if on { t.agent(a) } else { t.raised }));
                let r = if d.is_empty() { r } else { r.on_hover_text(d) };
                if r.clicked() {
                    p.preset = n.into();
                }
            }
        });
        ui.add_space(4.0);
        ui.add(TextEdit::multiline(&mut p.custom).id_salt(("persona", a.i())).hint_text(format!("Anything else {} should always do", a.name())).desired_rows(4).desired_width(f32::INFINITY));
    }
    section(ui, t, "Shared rules");
    ui.add(TextEdit::multiline(&mut e.set.shared_rules).hint_text("Rules for every agent in every chat").desired_rows(5).desired_width(f32::INFINITY));
}

fn teamwork(ui: &mut Ui, t: &Theme, e: &mut Engine) {
    title(ui, t, "Teamwork", "How the agents work with each other.");
    let team = e.team();
    let s = &mut e.set;
    row(ui, t, "Share the conversation", "Each agent is told what you and the others said since its last turn", |ui| toggle(ui, t, &mut s.share_context, "Share the conversation"));
    row(ui, t, "Let them message each other", "They can ask, tell and @mention each other at any time. A message wakes an idle agent and reaches a busy one mid-task, except Cursor, which reads it when it finishes. Each keeps its own permissions", |ui| toggle(ui, t, &mut s.peer_tools, "Let them message each other"));
    row(ui, t, "Share tools between agents", "Every agent gets the MCP servers you set up for Claude or Cursor, and can use any agent's skills. Applies to chats started after the change", |ui| {
        if toggle(ui, t, &mut s.share_mcp, "Share tools between agents").changed() {
            crate::mcp_share::ON.store(s.share_mcp, std::sync::atomic::Ordering::Relaxed);
        }
    });
    row(ui, t, "Messages between them", "How many they can send each other for each message of yours. Stops runaway back-and-forth from using up your limits", |ui| ui.add(DragValue::new(&mut s.peer_limit).range(1..=60)));
    row(ui, t, "Let them use the browser", "They can read and click pages in the browser panel", |ui| toggle(ui, t, &mut s.browser_tools, "Let them use the browser"));
    section(ui, t, "What you prefer each one for");
    ui.label(txt("They hand work to each other based on this.", t, -1.0, t.muted));
    for a in team {
        let hint = ["For example: writing and fixing code", "For example: ideas, planning, second opinions", "For example: fast answers, what people say on X", "For example: quick edits, other models"][a.i()];
        ui.add_space(4.0);
        ui.label(RichText::new(a.name()).font(t.b(-0.5)).color(t.agent(a)));
        ui.add(TextEdit::singleline(&mut s.strengths[a.i()]).id_salt(("strength", a.i())).hint_text(hint).desired_width(f32::INFINITY));
    }
}

fn general(ui: &mut Ui, t: &Theme, e: &mut Engine) {
    title(ui, t, "General", "");
    let s = &mut e.set;
    section(ui, t, "Chat");
    row(ui, t, "Enter sends the message", "Off: Ctrl+Enter sends and Enter starts a new line", |ui| toggle(ui, t, &mut s.send_on_enter, "Enter sends the message"));
    row(ui, t, "Show thinking", "", |ui| toggle(ui, t, &mut s.show_thinking, "Show thinking"));
    row(ui, t, "Group tool use", "Steps in a row show as one line, such as Run ×2 · Read ×5. Click it to see each one", |ui| toggle(ui, t, &mut s.compact_tools, "Group tool use"));
    row(ui, t, "Open file edits in the chat", "", |ui| toggle(ui, t, &mut s.expand_tools, "Open file edits in the chat"));
    row(ui, t, "Flash the taskbar when done", "When a reply finishes or needs approval while you are elsewhere", |ui| toggle(ui, t, &mut s.notify, "Flash the taskbar when done"));
    section(ui, t, "Project");
    row(ui, t, "Let me undo an agent's changes", "Before each turn Tandem quietly saves the project's files, leaving out what .gitignore leaves out, so a turn can be undone. Saved for 14 days. Needs Git", |ui| toggle(ui, t, &mut s.undo, "Let me undo an agent's changes"));
    row(ui, t, "Projects folder", "Its subfolders are offered for new chats", |ui| {
        if plain(ui, t, "Browse").clicked()
            && let Some(p) = rfd::FileDialog::new().pick_folder()
        {
            s.projects_root = p.to_string_lossy().to_string();
        }
        ui.add(TextEdit::singleline(&mut s.projects_root).desired_width(240.0));
    });
    row(ui, t, "Terminal program", "", |ui| ui.add(TextEdit::singleline(&mut s.shell).desired_width(240.0)));
    section(ui, t, "Browser");
    row(ui, t, "Home page", "", |ui| ui.add(TextEdit::singleline(&mut s.home_url).desired_width(240.0)));
    row(ui, t, "Browser program", "Empty finds Chrome, Edge or Brave. Uses its own profile, separate from your usual one", |ui| ui.add(TextEdit::singleline(&mut s.chrome_path).desired_width(240.0)));
    section(ui, t, "Keyboard");
    for (k, d) in [("Ctrl N", "New chat"), ("Ctrl K", "Search chats"), ("Ctrl F", "Find in this chat"), ("Ctrl B", "Sidebar"), ("Ctrl J", "Terminal"), ("Ctrl E", "Side panel"), ("Ctrl 1 to 5", "Send to everyone, or to one agent"), ("Ctrl ,", "Settings"), ("Esc", "Stop the agents")] {
        row(ui, t, d, "", |ui| ui.label(RichText::new(k).font(t.mono()).color(t.muted)));
    }
    section(ui, t, "Data");
    row(ui, t, "Chats and settings", &util::data_dir().to_string_lossy(), |ui| {
        if plain(ui, t, "Open folder").clicked() {
            let _ = open::that(util::data_dir());
        }
    });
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
    row(ui, t, "Address", "Open it on the phone, or type it into the Tandem phone app. Windows may ask once whether to allow Tandem on private networks: allow it", |ui| {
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
