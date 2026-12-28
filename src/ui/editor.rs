//! Theme drafts stay independent of settings, including when the app autosaves.
use super::*;
use crate::settings::{Look, Palette};

#[derive(Default)]
pub(super) struct Editor {
    draft: Option<(Look, Theme)>,
    undo: Vec<Look>,
    redo: Vec<Look>,
    dragging: bool,
    tab: usize,
    name: String,
    status: String,
    fonts: Vec<(String, bool)>,
    pub open_view: Option<usize>,
    view: usize,
    changes: Vec<String>,
}

fn render_theme(look: &Look) -> Theme {
    let mut s = Settings::default();
    look.apply(&mut s);
    Theme::new(&s)
}

fn imported(path: &std::path::Path) -> anyhow::Result<Look> {
    anyhow::ensure!(path.metadata()?.len() < 256 * 1024, "Theme exceeds 256 KB");
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(path)?)?;
    anyhow::ensure!(
        json.get("palette").is_some_and(|p| p.is_object()),
        "Choose a Tandem theme JSON file"
    );
    let look: Look = serde_json::from_value(json)?;
    let mut s = Settings::default();
    look.apply(&mut s);
    Ok(Look::from_settings(&s))
}

fn rgb(c: Color32) -> [u8; 3] {
    [c.r(), c.g(), c.b()]
}
fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02X}{g:02X}{b:02X}")
}
fn parse_hex(value: &str) -> Option<[u8; 3]> {
    let s = value.trim().trim_start_matches('#');
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some([0, 2, 4].map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()))
}

fn swatch(ui: &mut Ui, t: &Theme, name: &str, value: &mut [u8; 3], changed: bool) -> bool {
    ui.push_id(name, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            if let Some(a) = Agent::named(name) {
                let (r, _) = ui.allocate_exact_size(Vec2::splat(19.), Sense::hover());
                super::marks::paint(ui, a, r.center(), 18., t.agent(a));
            }
            let mut color = Color32::from_rgb(value[0], value[1], value[2]);
            let (rect, response) = ui.allocate_exact_size(vec2(40., 28.), Sense::click());
            let border = if response.hovered() || response.has_focus() { t.focus } else { t.muted };
            ui.painter().rect(rect, t.r_small(), color, Stroke::new(1., border), StrokeKind::Inside);
            focus_ring(ui, t, &response);
            let label = format!("Edit {name} colour · {}", hex(*value));
            response.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), &label));
            let response = response.on_hover_text(label);
            Popup::menu(&response).close_behavior(PopupCloseBehavior::CloseOnClickOutside)
                .show(|ui| menu_body(ui, 304., |ui| {
                    ui.label(strong(name, t, 0.));
                    ui.spacing_mut().slider_width = ui.available_width().min(288.);
                    if color_picker::color_picker_color32(ui, &mut color, color_picker::Alpha::Opaque) {
                        *value = rgb(color);
                    }
                }));
            let id = ui.make_persistent_id("hex");
            let mut text = ui
                .data(|d| d.get_temp::<String>(id))
                .unwrap_or_else(|| hex(*value));
            let r = ui.add(
                TextEdit::singleline(&mut text)
                    .id(id)
                    .font(t.mono())
                    .desired_width(t.code_size * 5.5 + 20.)
                    .char_limit(7),
            );
            if r.changed()
                && let Some(v) = parse_hex(&text)
            {
                *value = v;
            }
            let focused = r.has_focus();
            ui.data_mut(|d| {
                if focused {
                    d.insert_temp(id, text);
                } else {
                    d.remove::<String>(id)
                }
            });
            ui.add_space(4.);
            let w = (ui.available_width() - 36.).max(1.);
            ui.allocate_ui_with_layout(vec2(w, 28.), Layout::left_to_right(Align::Center), |ui| {
                ui.add(Label::new(txt(name, t, -0.5, t.text)).truncate())
                    .on_hover_text(name);
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let reset = ui
                    .add_enabled_ui(changed, |ui| {
                        icon(ui, t, ic::ARROW_COUNTER_CLOCKWISE, "Restore default")
                    })
                    .inner
                    .clicked();

                reset
            })
            .inner
        })
        .inner
    })
    .inner
}
fn solid(ui: &mut Ui, t: &Theme, label: &str, v: &mut [u8; 3], default: [u8; 3]) {
    if swatch(ui, t, label, v, *v != default) {
        *v = default;
    }
}
fn optional(ui: &mut Ui, t: &Theme, label: &str, v: &mut Option<[u8; 3]>, inherited: Color32) {
    let before = v.unwrap_or_else(|| rgb(inherited));
    let mut color = before;
    if swatch(ui, t, label, &mut color, v.is_some()) {
        *v = None;
    } else if before != color {
        *v = Some(color);
    }
}

impl Editor {
    pub fn preview(&self) -> Option<(&Look, Theme)> {
        self.draft.as_ref().map(|(l, t)| (l, *t))
    }
    fn clear(&mut self) {
        self.draft = None;
        self.changes.clear();
        self.undo.clear();
        self.redo.clear();
        self.dragging = false;
    }
    pub fn banner(&mut self, root: &mut Ui, s: &mut Settings, editing: bool) -> bool {
        let Some((draft, _)) = &self.draft else {
            return false;
        };
        let mut back = false;
        let mut close = false;
        // Fixed contrast so even an unreadable draft can be undone.
        Panel::top("theme-preview")
            .frame(
                Frame::new()
                    .fill(Color32::from_gray(28))
                    .inner_margin(Margin::symmetric(12, 4)),
            )
            .show(root, |ui| {
                ui.visuals_mut().clone_from(&Visuals::dark());
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Live preview").strong().color(Color32::WHITE));
                    ui.menu_button(format!("{} changes", self.changes.len()), |ui| menu_body(ui, 320., |ui| {
                        for change in &self.changes {
                            ui.label(change);
                        }
                    }));
                    if !editing && ui.button("Theme editor").clicked() {
                        back = true;
                    }
                    ui.menu_button("View in app", |ui| menu_body(ui, 200., |ui| {
                        for (i, label) in preview::VIEWS.iter().enumerate() {
                            if i == 2 {
                                continue;
                            } // Never start a shell for a theme preview.
                            if ui.button(*label).clicked() {
                                self.open_view = Some(i);
                                ui.close();
                            }
                        }
                    }));
                    if ui.button("Discard").clicked() {
                        close = true;
                    }
                    if ui
                        .add(
                            Button::new(RichText::new("Apply theme").color(Color32::BLACK))
                                .fill(Color32::WHITE),
                        )
                        .clicked()
                    {
                        draft.apply(s);
                        s.save();
                        close = true;
                    }
                });
            });
        if close {
            self.clear();
            root.ctx().request_repaint();
        }
        back
    }

    pub fn selector(&mut self, ui: &mut Ui, t: &Theme, s: &Settings) {
        let before = self
            .preview()
            .map(|(l, _)| l.clone())
            .unwrap_or_else(|| Look::from_settings(s));
        let mut look = before.clone();
        schemes::chooser(ui, t, &mut look, s);
        if before != look {
            if self.undo.len() >= 64 {
                self.undo.remove(0);
            }
            self.undo.push(before);
            self.redo.clear();
            self.stage(look, s);
            ui.ctx().request_repaint();
        }
    }

    #[cfg(feature = "harness")]
    pub fn demo(&mut self, s: &Settings, scheme: usize, view: usize) {
        let mut look = Look::from_settings(s);
        look.palette = schemes::palette(scheme.min(schemes::HALO), 0, 0);
        self.view = view.min(preview::VIEWS.len() - 1);
        self.stage(look, s);
    }

    // Layout and font edits made outside this page while previewing must
    // also be reflected in the draft before Apply.
    pub fn sync(&mut self, before: &Look, s: &Settings) {
        let Some((draft, _)) = &self.draft else {
            return;
        };
        let after = Look::from_settings(s);
        if before == &after {
            return;
        }
        let mut draft = draft.clone();
        macro_rules! sync {($($field:ident),*)=>{$(if before.$field!=after.$field { draft.$field=after.$field; })*};}
        sync!(
            compact,
            chat_width,
            animations,
            smooth_scroll,
            ui_font,
            code_font,
            font_size,
            code_size
        );
        self.stage(draft, s);
    }

    fn stage(&mut self, look: Look, s: &Settings) {
        let theme = render_theme(&look);
        self.changes = changes(&Look::from_settings(s), &look);
        self.draft = Some((look, theme));
    }

    pub fn show(&mut self, ui: &mut Ui, t: &Theme, s: &mut Settings) {
        let available = ui.available_size();
        if available.x >= theme::EXPANDED.max(t.size * 60.) {
            Panel::right("preview-pane").exact_size(available.x*0.50).resizable(false)
                .frame(Frame::new().fill(t.panel).inner_margin(16)).show(ui,|ui|{
                    preview::sample(ui,t,&mut self.view);
                    ui.add_space(12.);
                    ui.label(txt("Switch views to check each surface. Use View in app to inspect a draft at full size.",t,-1.,t.muted));
                    ui.separator();
                    ui.label(strong("Error preview",t,0.));
                    ui.label(txt("API error  ·  Rate limit reached",t,-1.,t.critical(t.panel)));
                    ui.label(txt("Critical alerts always use red, independently of your status palette.",t,-1.,t.muted));
                });
        } else if available.y > 490. {
            Panel::top("preview-top")
                .exact_size((available.y * 0.39).min(350.))
                .resizable(false)
                .frame(Frame::new().fill(t.panel).inner_margin(8))
                .show(ui, |ui| preview::sample(ui, t, &mut self.view));
        }
        CentralPanel::default()
            .frame(Frame::new().inner_margin(16))
            .show(ui, |ui| {
                if available.y <= 490. && available.x < 940. {
                    ui.collapsing("Workspace preview", |ui| {
                        ui.set_max_height(180.);
                        preview::sample(ui, t, &mut self.view);
                    });
                }
                self.controls(ui, t, s);
            });
    }
    fn controls(&mut self, ui: &mut Ui, t: &Theme, s: &mut Settings) {
        let mut look = self
            .preview()
            .map(|(l, _)| l.clone())
            .unwrap_or_else(|| Look::from_settings(s));
        let before = look.clone();
        let mut history = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(strong("Theme editor", t, 7.));
            if ui
                .add_enabled_ui(!self.undo.is_empty(), |ui| plain(ui, t, "Undo"))
                .inner
                .clicked()
            {
                self.redo.push(look.clone());
                look = self.undo.pop().unwrap();
                history = true;
            }
            if ui
                .add_enabled_ui(!self.redo.is_empty(), |ui| plain(ui, t, "Redo"))
                .inner
                .clicked()
            {
                self.undo.push(look.clone());
                look = self.redo.pop().unwrap();
                history = true;
            }
            if plain(ui, t, "Monochrome").clicked() {
                look.palette = Palette::default();
            }
        });
        schemes::chooser(ui, t, &mut look, s);
        ui.add_space(4.);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.;
            ui.spacing_mut().button_padding.x = 4.;
            for (i, label) in [
                "Colors",
                "Agents",
                "Layout",
                "Type",
                "Motion",
                "Library",
                "Code",
                "Background",
            ]
            .iter()
            .enumerate()
            {
                ui.selectable_value(&mut self.tab, i, *label);
            }
        });
        ui.separator();
        ScrollArea::vertical()
            .id_salt(("theme-edit", self.tab))
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let p = &mut look.palette;
                match self.tab {
                    0 => {
                        let defaults = if p.halo { Palette::halo() } else if p.outlined { Palette::resend() } else { Palette::default() };
                        section(ui, t, "Workspace");
                        ui.columns(if ui.available_width() >= theme::MEDIUM.max(t.size * 40.) { 2 } else { 1 }, |cols| {
                            let n = cols.len();
                            solid(&mut cols[0 % n], t, "Canvas", &mut p.bg, defaults.bg);
                            solid(&mut cols[1 % n], t, "Sidebar", &mut p.panel, defaults.panel);
                            optional(&mut cols[2 % n], t, "Header", &mut p.header, t.header);
                            optional(
                                &mut cols[3 % n],
                                t,
                                "Inspector",
                                &mut p.inspector,
                                t.inspector,
                            );
                            solid(&mut cols[4 % n], t, "Cards", &mut p.raised, defaults.raised);
                            optional(&mut cols[5 % n], t, "Menus", &mut p.popup, t.popup);
                            optional(&mut cols[6 % n], t, "Toolbar", &mut p.rail, t.rail);
                            optional(
                                &mut cols[7 % n],
                                t,
                                "Active chat",
                                &mut p.active_nav,
                                t.active_nav,
                            );
                        });
                        section(ui, t, "Text and status");
                        ui.columns(if ui.available_width() >= theme::MEDIUM.max(t.size * 40.) { 2 } else { 1 }, |cols| {
                            let n = cols.len();
                            solid(&mut cols[0 % n], t, "Text", &mut p.text, defaults.text);
                            solid(
                                &mut cols[1 % n],
                                t,
                                "Secondary",
                                &mut p.muted,
                                defaults.muted,
                            );
                            solid(
                                &mut cols[2 % n],
                                t,
                                "Accent",
                                &mut p.accent,
                                defaults.accent,
                            );
                            optional(&mut cols[3 % n], t, "Links", &mut p.link, t.link);
                            solid(&mut cols[4 % n], t, "Success", &mut p.good, defaults.good);
                            solid(&mut cols[5 % n], t, "Warning", &mut p.warn, defaults.warn);
                            solid(&mut cols[6 % n], t, "Error", &mut p.bad, defaults.bad);
                            solid(&mut cols[7 % n], t, "Borders", &mut p.line, defaults.line);
                        });
                        section(ui, t, "Conversation");
                        ui.columns(if ui.available_width() >= theme::MEDIUM.max(t.size * 40.) { 2 } else { 1 }, |cols| {
                            let n = cols.len();
                            solid(
                                &mut cols[0 % n],
                                t,
                                "Your messages",
                                &mut p.bubble,
                                defaults.bubble,
                            );
                            optional(
                                &mut cols[1 % n],
                                t,
                                "Your text",
                                &mut p.user_text,
                                t.user_text,
                            );
                            optional(
                                &mut cols[2 % n],
                                t,
                                "Replies",
                                &mut p.agent_text,
                                t.agent_text,
                            );
                            optional(&mut cols[3 % n], t, "Composer", &mut p.composer, t.composer);
                            solid(
                                &mut cols[4 % n],
                                t,
                                "Thinking",
                                &mut p.thinking,
                                defaults.thinking,
                            );
                            optional(
                                &mut cols[5 % n],
                                t,
                                "Thinking label",
                                &mut p.thinking_ink,
                                t.thinking_ink,
                            );
                            solid(
                                &mut cols[6 % n],
                                t,
                                "Commands",
                                &mut p.command,
                                defaults.command,
                            );
                            optional(
                                &mut cols[7 % n],
                                t,
                                "Command label",
                                &mut p.command_ink,
                                t.command_ink,
                            );
                            solid(&mut cols[8 % n], t, "Handoffs", &mut p.peer, defaults.peer);
                            optional(
                                &mut cols[9 % n],
                                t,
                                "Handoff label",
                                &mut p.peer_ink,
                                t.peer_ink,
                            );
                        });
                        section(ui, t, "Controls");
                        ui.columns(if ui.available_width() >= theme::MEDIUM.max(t.size * 40.) { 2 } else { 1 }, |cols| {
                            let n = cols.len();
                            optional(
                                &mut cols[0 % n],
                                t,
                                "Primary actions",
                                &mut p.actions,
                                t.actions,
                            );
                            optional(&mut cols[1 % n], t, "Buttons", &mut p.button, t.button);
                            optional(
                                &mut cols[2 % n],
                                t,
                                "Hover",
                                &mut p.hover_fill,
                                t.hover_fill,
                            );
                            optional(&mut cols[3 % n], t, "Inputs", &mut p.field, t.field);
                            optional(
                                &mut cols[4 % n],
                                t,
                                "Selection",
                                &mut p.selection,
                                t.selection,
                            );
                            optional(&mut cols[5 % n], t, "Focus", &mut p.focus, t.focus);
                            optional(&mut cols[6 % n], t, "Cursor", &mut p.caret, t.caret);
                            optional(
                                &mut cols[7 % n],
                                t,
                                "Scrollbar",
                                &mut p.scrollbar,
                                t.scrollbar,
                            );
                        });
                        section(ui, t, "Code and terminal");
                        ui.columns(if ui.available_width() >= theme::MEDIUM.max(t.size * 40.) { 2 } else { 1 }, |cols| {
                            let n = cols.len();
                            optional(
                                &mut cols[0 % n],
                                t,
                                "Inline code",
                                &mut p.inline_code,
                                t.inline_code,
                            );
                            optional(
                                &mut cols[1 % n],
                                t,
                                "Code text",
                                &mut p.code_ink,
                                t.code_ink,
                            );
                            optional(&mut cols[2 % n], t, "Terminal", &mut p.terminal, t.terminal);
                            optional(
                                &mut cols[3 % n],
                                t,
                                "Terminal text",
                                &mut p.terminal_text,
                                t.terminal_text,
                            );
                        });
                    }
                    1 => {
                        section(ui, t, "Agent colors");
                        ui.columns(if ui.available_width() >= theme::MEDIUM.max(t.size * 40.) { 2 } else { 1 }, |cols| {
                            let n = cols.len();
                            for a in Agent::ALL {
                                optional(
                                    &mut cols[a.i() % n],
                                    t,
                                    a.name(),
                                    &mut p.agents[a.i()],
                                    t.agent(a),
                                );
                            }
                        });
                    }
                    2 => {
                        section(ui, t, "Geometry");
                        row(
                            ui,
                            t,
                            "Compact layout",
                            "Use a shorter header and tighter controls.",
                            |ui| toggle(ui, t, &mut look.compact, "Compact layout"),
                        );
                        row(ui, t, "Outlined actions", "Draw a border around primary actions and use the action colour for text.",
                            |ui| toggle(ui, t, &mut p.outlined, "Outlined actions"));
                        row(ui, t, "Living light", "Edges catch light from the pointer, and the message box glows while agents work.",
                            |ui| toggle(ui, t, &mut p.halo, "Living light"));
                        for (label, v, range) in [
                            ("Corner radius", &mut p.radius, 0..=24),
                            ("Scrollbar width", &mut p.scroll_width, 4..=18),
                            ("Shadow blur", &mut p.shadow, 0..=48),
                            ("Border width", &mut p.border, 0..=3),
                            ("Conversation spacing", &mut p.spacing, 4..=16),
                            ("Chat list row height", &mut p.row_height, 32..=52),
                            ("Gap below selection", &mut p.nav_gap, 0..=20),
                        ] {
                            row(ui, t, label, "", |ui| {
                                let step = if matches!(label, "Conversation spacing" | "Chat list row height" | "Gap below selection") { 4. } else { 1. };
                                ui.add(Slider::new(v, range).step_by(step).suffix(" pt"))
                            });
                        }
                        row(
                            ui,
                            t,
                            "Message width",
                            "Maximum share of the transcript.",
                            |ui| ui.add(Slider::new(&mut p.bubble_width, 55..=100).suffix("%")),
                        );
                        row(ui, t, "Chat width", "", |ui| {
                            ui.add(
                                Slider::new(&mut look.chat_width, 560.0..=1400.0)
                                    .step_by(10.)
                                    .suffix(" pt"),
                            )
                        });
                    }
                    3 => {
                        section(ui, t, "Typography");
                        if self.fonts.is_empty() {
                            self.fonts = theme::families();
                        }
                        for (label, font, size, min) in [
                            ("Interface", &mut look.ui_font, &mut look.font_size, 11.),
                            ("Code", &mut look.code_font, &mut look.code_size, 10.),
                        ] {
                            row(ui, t, label, "", |ui| {
                                ComboBox::from_id_salt(label)
                                    .selected_text(&*font)
                                    .width(205.)
                                    .show_choices(ui, |ui| {
                                        for (family, _) in &self.fonts {
                                            ui.selectable_value(font, family.clone(), family);
                                        }
                                    })
                            });
                            row(ui, t, "Size", "", |ui| {
                                ui.add(Slider::new(size, min..=20.).step_by(0.5).suffix(" pt"))
                            });
                        }
                    }
                    4 => {
                        section(ui, t, "Transitions");
                        row(ui, t, "Interface animations", "", |ui| {
                            toggle(ui, t, &mut look.animations, "Interface animations")
                        });
                        row(ui, t, "Smooth scrolling", "", |ui| {
                            toggle(ui, t, &mut look.smooth_scroll, "Smooth scrolling")
                        });
                        row(
                            ui,
                            t,
                            "Transition duration",
                            "Controls, panels and scrolling.",
                            |ui| ui.add(Slider::new(&mut p.duration, 60..=500).suffix(" ms")),
                        );
                    }
                    7 => {
                        section(ui, t, "Backdrop");
                        ui.label(txt(
                            "Add texture behind your work. Choose None for a flat canvas.",
                            t,
                            -1.,
                            t.muted,
                        ));
                        ui.horizontal_wrapped(|ui| {
                            for (i, label) in schemes::PATTERNS.iter().enumerate() {
                                ui.selectable_value(&mut p.background, i as u8, *label);
                            }
                        });
                        ui.add_space(8.);
                        optional(ui, t, "Pattern tint", &mut p.pattern_color, t.pattern_color);
                        row(ui, t, "Intensity", "", |ui| {
                            ui.add(Slider::new(&mut p.intensity, 0..=25).suffix("%"))
                        });
                    }
                    6 => {
                        section(ui, t, "Syntax highlighting");
                        let names: Vec<_> = md::syntax_names().collect();
                        let title = if p.syntax == 254 {
                            "Resend"
                        } else if p.syntax == 253 {
                            "Halo"
                        } else if p.syntax == 255 {
                            "Plain text"
                        } else if p.syntax == 0 {
                            "Default"
                        } else {
                            names
                                .get(p.syntax as usize - 1)
                                .map_or("Default", |n| n.as_str())
                        };
                        ComboBox::from_id_salt("syntax")
                            .selected_text(title)
                            .show_choices(ui, |ui| {
                                ui.selectable_value(&mut p.syntax, 0, "Default");
                                ui.selectable_value(&mut p.syntax, 253, "Halo");
                                ui.selectable_value(&mut p.syntax, 254, "Resend");
                                ui.selectable_value(&mut p.syntax, 255, "Plain text");
                                for (i, name) in names.iter().enumerate() {
                                    ui.selectable_value(
                                        &mut p.syntax,
                                        (i + 1) as u8,
                                        name.as_str(),
                                    );
                                }
                            });
                        optional(ui, t, "Code background", &mut p.code_block, t.code_block);
                        md::code(ui, t, "rust", "fn main() { let count = 42; }");
                        section(ui, t, "Terminal palette");
                        let labels = [
                            "Black", "Red", "Green", "Yellow", "Blue", "Magenta", "Cyan", "White",
                        ];
                        ui.columns(if ui.available_width() >= theme::MEDIUM.max(t.size * 40.) { 2 } else { 1 }, |cols| {
                            let n = cols.len();
                            for i in 0..8 {
                                for j in 0..2 {
                                    let index = i + 8 * j;
                                    let label = format!(
                                        "{}{}",
                                        if j == 1 { "Bright " } else { "" },
                                        labels[i]
                                    );
                                    let color =
                                        termview::color(vt100::Color::Idx(index as u8), t, true);
                                    optional(
                                        &mut cols[j % n],
                                        t,
                                        &label,
                                        &mut p.ansi[index],
                                        color,
                                    );
                                }
                            }
                        });
                    }
                    _ => {
                        section(ui, t, "Local themes");
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                TextEdit::singleline(&mut self.name).align(egui::Align2::LEFT_CENTER)
                                    .hint_text("Name this theme")
                                    .char_limit(60)
                                    .desired_width(175.),
                            );
                            let name = self.name.trim();
                            let save = if s.themes.contains_key(name) {
                                "Update saved theme"
                            } else {
                                "Save as"
                            };
                            if ui
                                .add_enabled_ui(!name.is_empty(), |ui| primary(ui, t, save))
                                .inner
                                .clicked()
                            {
                                s.themes.insert(name.to_owned(), look.clone());
                                self.status = "Saved locally".into();
                            }
                            if plain(ui, t, "Import").clicked()
                                && let Some(path) = rfd::FileDialog::new()
                                    .add_filter("Theme", &["json"])
                                    .pick_file()
                            {
                                match imported(&path) {
                                    Ok(new) => {
                                        look = new;
                                        self.status = "Imported to preview".into();
                                    }
                                    Err(err) => self.status = err.to_string(),
                                }
                            }
                            if plain(ui, t, "Export").clicked()
                                && let Some(path) = rfd::FileDialog::new()
                                    .set_file_name("Tandem-theme.json")
                                    .save_file()
                            {
                                self.status = match std::fs::write(
                                    path,
                                    serde_json::to_vec_pretty(&look).unwrap(),
                                ) {
                                    Ok(()) => "Theme exported".into(),
                                    Err(err) => err.to_string(),
                                };
                            }
                        });
                        if !self.status.is_empty() {
                            ui.label(txt(&self.status, t, -1., t.muted));
                        }
                        let mut remove = None;
                        for (name, profile) in &s.themes {
                            row(ui, t, name, "", |ui| {
                                if icon(ui, t, ic::TRASH, "Remove saved theme").clicked() {
                                    remove = Some(name.clone());
                                }
                                if plain(ui, t, "Preview").clicked() {
                                    look = profile.clone();
                                    self.name = name.clone();
                                }
                            });
                        }
                        if let Some(name) = remove {
                            s.themes.remove(&name);
                        }
                    }
                }
            });
        let dragging = ui.input(|i| i.pointer.primary_down());
        if look != before {
            if !history {
                if !self.dragging {
                    if self.undo.len() >= 64 {
                        self.undo.remove(0);
                    }
                    self.undo.push(before);
                }
                self.redo.clear();
            }
            self.stage(look, s);
            self.dragging = dragging;
            ui.ctx().request_repaint();
        }
        if !dragging {
            self.dragging = false;
        }
    }
}

fn changes(current: &Look, draft: &Look) -> Vec<String> {
    use serde_json::Value;
    fn label(v: &Value) -> String {
        match v {
            Value::Array(_) => serde_json::from_value::<[u8; 3]>(v.clone())
                .map(hex)
                .unwrap_or_default(),
            Value::Null => "Auto".into(),
            Value::String(s) => s.clone(),
            _ => v.to_string(),
        }
    }
    fn compare(name: &str, a: &Value, b: &Value, out: &mut Vec<String>) {
        if a == b {
            return;
        }
        if let Value::Object(fields) = b {
            for (k, v) in fields {
                compare(k, &a[k], v, out);
            }
        } else if matches!(name, "agents" | "ansi") {
            for (i, v) in b.as_array().unwrap().iter().enumerate() {
                let title = if name == "agents" {
                    Agent::ALL[i].name().to_owned()
                } else {
                    format!("ANSI {i}")
                };
                compare(&title, &a[i], v, out);
            }
        } else {
            out.push(format!(
                "{}   {} → {}",
                name.replace('_', " "),
                label(a),
                label(b)
            ));
        }
    }
    let mut out = vec![];
    compare(
        "",
        &serde_json::to_value(current).unwrap(),
        &serde_json::to_value(draft).unwrap(),
        &mut out,
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preview_is_separate_and_theme_round_trips() {
        let mut settings = Settings::default();
        let old = Look::from_settings(&settings);
        let mut draft = old.clone();
        draft.palette.agents[Agent::Claude.i()] = Some([3, 4, 5]);
        draft.palette.accent = [1, 2, 3];
        draft.palette.ansi[3] = Some([10, 11, 12]);
        draft.code_size = 17.;
        assert_eq!(changes(&old, &draft).len(), 4);
        let live = render_theme(&draft);
        assert_eq!(rgb(live.agent(Agent::Claude)), [3, 4, 5]);
        assert!(Look::from_settings(&settings) == old);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.json");
        std::fs::write(&path, serde_json::to_vec(&draft).unwrap()).unwrap();
        let loaded = imported(&path).unwrap();
        loaded.apply(&mut settings);
        assert!(Theme::new(&settings) == live);
        assert_eq!(parse_hex("#aabbCC"), Some([170, 187, 204]));
        assert_eq!(parse_hex("12"), None);
    }
}
