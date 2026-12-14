use super::*;
use crate::layout::Accent;

pub(super) fn accent_picker(ui: &mut Ui, t: &Theme, accent: &mut Accent) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.;
        for a in Accent::ALL {
            let (rect, r) = ui.allocate_exact_size(vec2(24., 26.), Sense::click());
            let [red, green, blue] = a.rgb();
            let color = Color32::from_rgb(red, green, blue);
            let h = anim(ui, t, r.id, r.hovered() || r.has_focus());
            ui.painter().circle_filled(rect.center(), 6.5 + h * 1.5, color);
            if *accent == a || r.has_focus() {
                ui.painter().circle_stroke(rect.center(), 10.5, Stroke::new(1., if *accent == a { color } else { t.text }));
            }
            r.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, *accent == a, a.name()));
            if r.on_hover_text(a.name()).clicked() {
                *accent = a;
            }
        }
    });
}

fn mark(ui: &mut Ui, t: &Theme) {
    let (rect, _) = ui.allocate_exact_size(vec2(32., 26.), Sense::hover());
    let p = ui.painter();
    let c = rect.center();
    for x in [-4.5, 4.5] {
        p.line_segment([c + vec2(x - 3., 7.), c + vec2(x + 3., -7.)], Stroke::new(3.5, t.accent));
    }
}

fn glyph(layout: Template) -> &'static str {
    match layout {
        Template::Guild => ic::HASH,
        Template::Index => ic::SIDEBAR_SIMPLE,
        Template::Relay => ic::GIT_BRANCH,
        Template::Mosaic => ic::SQUARES_FOUR,
        Template::Bench => ic::SQUARE_SPLIT_HORIZONTAL,
        Template::Console => ic::TERMINAL_WINDOW,
        Template::Folio => ic::BOOK_OPEN,
    }
}

// Miniatures diagram the real positions of the navigation, message groups, inspector and input.
pub(super) fn miniature(p: &Painter, r: Rect, layout: Template, t: &Theme) {
    let at = |x: f32, y: f32| r.min + vec2(r.width() * x, r.height() * y);
    let block = |x, y, w, h, col, rad| {
        p.rect_filled(Rect::from_min_max(at(x, y), at(x + w, y + h)), rad, col);
    };
    let panel = Color32::from_gray(34);
    let surface = Color32::from_gray(47);
    let ink = Color32::from_gray(112);
    let soft = Color32::from_gray(76);
    let line = |x, y, w| block(x, y, w, 0.016, soft, 1.);
    let msg = |x: f32, y: f32, w: f32| {
        block(x, y, 0.016, 0.03, t.accent, 2.);
        block(x + 0.028, y, w * 0.26, 0.03, ink, 1.);
        line(x + 0.028, y + 0.055, w * 0.88);
        line(x + 0.028, y + 0.092, w * 0.61);
    };
    let side = |x, w| {
        block(x, 0.08, w, 0.87, panel, 2.);
        block(x + 0.024, 0.17, w * 0.65, 0.038, ink, 1.);
        for i in 0..5 {
            line(x + 0.024, 0.29 + i as f32 * 0.10, w * (0.5 + 0.13 * (i % 3) as f32));
        }
    };
    p.rect_filled(r, 5., Color32::from_gray(19));
    match layout {
        Template::Guild => {
            block(0.0, 0.0, 0.07, 1.0, Color32::from_gray(26), 0.);
            for i in 0..4 {
                p.circle_filled(at(0.035, 0.1 + i as f32 * 0.12), r.height() * 0.035, if i == 0 { t.accent } else { soft });
            }
            side(0.075, 0.2);
            for i in 0..3 {
                msg(0.31, 0.16 + i as f32 * 0.2, 0.4);
            }
            block(0.31, 0.84, 0.42, 0.07, surface, 2.);
            block(0.76, 0.08, 0.22, 0.87, panel, 2.);
            block(0.785, 0.15, 0.12, 0.03, t.accent, 1.);
            for i in 0..4 {
                line(0.785, 0.24 + i as f32 * 0.07, 0.15);
            }
        }
        Template::Index => {
            side(0.028, 0.23);
            block(0.31, 0.16, 0.34, 0.065, ink, 1.);
            for i in 0..3 {
                let y = 0.31 + i as f32 * 0.15;
                line(0.31, y, 0.63);
                block(0.31, y + 0.055, 0.09, 0.024, t.accent, 1.);
                line(0.45, y + 0.055, 0.38);
            }
            block(0.31, 0.82, 0.62, 0.10, surface, 3.);
        }
        Template::Relay => {
            block(0.035, 0.065, 0.93, 0.10, panel, 2.);
            block(0.21, 0.26, 0.005, 0.48, soft, 1.);
            for i in 0..3 {
                msg(0.204, 0.26 + i as f32 * 0.18, 0.61);
            }
            block(0.19, 0.84, 0.63, 0.09, surface, 8.);
        }
        Template::Mosaic => {
            block(0.025, 0.06, 0.068, 0.88, panel, 2.);
            for i in 0..4 {
                block(0.045, 0.15 + i as f32 * 0.13, 0.025, 0.045, if i == 0 { t.accent } else { ink }, 2.);
            }
            block(0.14, 0.16, 0.58, 0.045, ink, 1.);
            for i in 0..2 {
                let x = 0.14 + i as f32 * 0.40;
                block(x, 0.30, 0.36, 0.40, surface, 4.);
                msg(x + 0.023, 0.36, 0.30);
            }
            block(0.14, 0.82, 0.76, 0.095, panel, 3.);
        }
        Template::Bench => {
            side(0.03, 0.34);
            block(0.057, 0.55, 0.272, 0.25, surface, 3.);
            block(0.42, 0.15, 0.36, 0.045, ink, 1.);
            msg(0.42, 0.32, 0.46);
            msg(0.42, 0.54, 0.49);
            block(0.42, 0.80, 0.52, 0.11, surface, 2.);
        }
        Template::Console => {
            side(0.75, 0.22);
            block(0.035, 0.10, 0.66, 0.18, surface, 1.);
            block(0.055, 0.17, 0.035, 0.028, t.accent, 0.);
            for i in 0..6 {
                let y = 0.38 + i as f32 * 0.082;
                line(0.045, y, 0.11);
                line(0.20, y, 0.36 - 0.055 * (i % 3) as f32);
            }
        }
        Template::Folio => {
            block(0.235, 0.13, 0.47, 0.082, ink, 1.);
            line(0.2, 0.28, 0.61);
            for i in 0..2 {
                let y = 0.38 + i as f32 * 0.19;
                block(0.20, y, 0.09, 0.022, t.accent, 1.);
                line(0.34, y, 0.44);
                line(0.34, y + 0.048, 0.35);
            }
            block(0.22, 0.76, 0.55, 0.062, surface, 2.);
            block(0.03, 0.90, 0.94, 0.062, panel, 2.);
        }
    }
}

impl App {
    pub(super) fn gallery(&mut self, root: &mut Ui, e: &mut Engine) {
        let t = self.t;
        CentralPanel::default().frame(Frame::new().fill(t.bg)).show(root, |ui| {
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                let outer = ui.available_width();
                let pad = ((outer - 1160.) / 2.).max(22.);
                Frame::new().inner_margin(Margin::symmetric(pad.min(120.) as i8, 22)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        mark(ui, &t);
                        ui.label(strong("Tandem", &t, 1.));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if plain(ui, &t, "Return to workspace").clicked() {
                                self.design_open = false;
                                e.set.save();
                            }
                            if plain(ui, &t, "Style tour").clicked() {
                                self.tour = Some(style_tour::Tour::new(&e.set));
                            }
                        });
                    });
                    ui.add_space(18.);
                    ui.label(RichText::new("Workspace templates").font(t.b(19.)));
                    ui.horizontal_wrapped(|ui| {
                        ui.label(txt("Open a layout to try it with your conversation.", &t, 0., t.muted));
                        ui.separator();
                        ui.label(txt("Accent", &t, -1., t.muted));
                        accent_picker(ui, &t, &mut e.set.accent);
                    });
                    ui.add_space(10.);
                    let width = ui.available_width();
                    let cols = if width >= 930. {
                        3
                    } else if width >= 500. {
                        2
                    } else {
                        1
                    };
                    let gap = 12.;
                    let w = (width - gap * (cols - 1) as f32) / cols as f32;
                    let mut selected = None;
                    for row in Template::ALL.chunks(cols) {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = gap;
                            for &layout in row {
                                let h = (w * 0.32).clamp(70., 116.);
                                let (rect, r) = ui.allocate_exact_size(vec2(w, h + 81.), Sense::click());
                                let on = e.set.layout == layout;
                                let hover = anim(ui, &t, r.id, r.hovered() || r.has_focus());
                                let p = ui.painter();
                                p.rect_filled(rect, 10., theme::mix(t.raised, t.text, hover * 0.038));
                                p.rect_stroke(
                                    rect,
                                    10.,
                                    Stroke::new(1., if on { t.accent } else { theme::mix(t.line, t.muted, hover * 0.7) }),
                                    StrokeKind::Inside,
                                );
                                let art = Rect::from_min_size(rect.min + vec2(10., 10. - 2. * hover), vec2(w - 20., h));
                                miniature(p, art, layout, &t);
                                p.text(rect.min + vec2(15., h + 22.), Align2::LEFT_TOP, layout.name(), t.b(4.), t.text);
                                let desc = p.layout(layout.description().into(), t.f(-1.5), t.muted, w - 30.);
                                p.galley(rect.min + vec2(15., h + 47.), desc, t.muted);
                                p.text(
                                    rect.right_top() + vec2(-16., h + 24.),
                                    Align2::RIGHT_TOP,
                                    if on { ic::CHECK } else { ic::ARROW_UP_RIGHT },
                                    FontId::proportional(16.),
                                    if on { t.accent } else { t.muted },
                                );
                                r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, layout.name()));
                                if r.clicked() {
                                    selected = Some(layout);
                                }
                            }
                        });
                        ui.add_space(6.);
                    }
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.label(strong(format!("{} feedback", e.set.layout.name()), &t, 0.));
                        if plain(ui, &t, "Copy feedback").clicked() {
                            let mut text = format!("Tandem • {} • {} accent", e.set.layout.name(), e.set.accent.name());
                            for (name, note) in &e.set.template_notes {
                                if !note.trim().is_empty() {
                                    text.push_str(&format!("\n{name}: {note}"));
                                }
                            }
                            if !e.set.design_notes.trim().is_empty() {
                                text.push_str(&format!("\nEarlier notes: {}", e.set.design_notes));
                            }
                            ui.ctx().copy_text(text);
                            e.toast("Feedback copied", false);
                        }
                        ui.checkbox(&mut e.set.animations, "Motion");
                    });
                    let note = e.set.template_notes.entry(e.set.layout.name().to_string()).or_default();
                    ui.add(
                        TextEdit::multiline(note).desired_rows(2).desired_width(f32::INFINITY).hint_text("What should we keep, move or change?"),
                    );
                    if let Some(layout) = selected {
                        self.choose_template(e, layout);
                    }
                });
            });
        });
    }

    pub(super) fn choose_template(&mut self, e: &mut Engine, layout: Template) {
        layout.apply(&mut e.set);
        self.page = Page::Chat;
        self.workflow = false;
        self.design_open = false;
        self.layout_changed = Some(std::time::Instant::now());
        self.chat.reset_heights();
        e.set.save();
    }

    pub(super) fn cycle_template(&mut self, e: &mut Engine, delta: isize) {
        let variants = Template::ALL;
        let n = variants.iter().position(|l| *l == e.set.layout).unwrap_or(0);
        self.choose_template(e, variants[(n as isize + delta).rem_euclid(variants.len() as isize) as usize]);
    }

    pub(super) fn workspace_nav(&mut self, ui: &mut Ui, e: &mut Engine) {
        let t = self.t;
        let narrow = ui.available_width() < 810.;
        ui.horizontal_centered(|ui| {
            mark(ui, &t);
            if !narrow {
                ui.label(strong("Tandem", &t, 1.));
                ui.separator();
            }
            if plain(ui, &t, &format!("{}  {}  {}", glyph(e.set.layout), e.set.layout.name(), ic::CARET_DOWN))
                .on_hover_text("Compare workspace templates")
                .clicked()
            {
                self.design_open = true;
            }
            if util::design_preview() {
                for (delta, icon_name, tip) in
                    [(-1, ic::CARET_LEFT, "Previous template (Alt+Left)"), (1, ic::CARET_RIGHT, "Next template (Alt+Right)")]
                {
                    if icon(ui, &t, icon_name, tip).clicked() {
                        self.cycle_template(e, delta);
                    }
                }
            }
            if icon_on(ui, &t, ic::SIDEBAR_SIMPLE, "Conversations (Ctrl+B)", e.set.side_open).clicked() {
                e.set.side_open = !(e.set.side_open && self.page == Page::Chat && !self.workflow);
                self.page = Page::Chat;
                self.workflow = false;
                if narrow && e.set.side_open {
                    e.set.dock_open = false;
                }
            }
            if icon(ui, &t, ic::PLUS, "New conversation").clicked() {
                self.new_open = true;
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon_on(ui, &t, ic::GEAR_SIX, "Settings", self.page == Page::Prefs).clicked() {
                    self.page = if self.page == Page::Prefs { Page::Chat } else { Page::Prefs };
                }
                if icon_on(ui, &t, ic::TERMINAL_WINDOW, "Terminal", e.set.term_open).clicked() {
                    e.set.term_open ^= true;
                }
                if icon_on(ui, &t, ic::SQUARE_SPLIT_HORIZONTAL, "Inspector", e.set.dock_open && self.page == Page::Chat).clicked() {
                    self.page = Page::Chat;
                    e.set.dock_open ^= true;
                }
                if icon_on(ui, &t, ic::STACK, "Workflow", self.workflow && e.set.side_open).clicked() {
                    self.workflow = !(self.workflow && e.set.side_open);
                    e.set.side_open = self.workflow;
                    self.page = Page::Chat;
                    if narrow && e.set.side_open {
                        e.set.dock_open = false;
                    }
                }
                if !narrow {
                    let r = icon(ui, &t, ic::PALETTE, "Switch accent");
                    Popup::menu(&r).show(|ui| accent_picker(ui, &t, &mut e.set.accent));
                }
                if !narrow && plain(ui, &t, "Providers").clicked() {
                    self.page = Page::Prefs;
                    self.prefs.tab = prefs::Tab::Accounts;
                }
                if self.page != Page::Chat && plain(ui, &t, "Back to chat").clicked() {
                    self.page = Page::Chat;
                }
            });
        });
    }

    pub(super) fn board_rail(&mut self, root: &mut Ui, e: &mut Engine) {
        let t = self.t;
        Panel::left("board-rail")
            .resizable(false)
            .exact_size(54.)
            .frame(Frame::new().fill(t.panel).inner_margin(Margin::symmetric(9, 12)))
            .show(root, |ui| {
                ui.vertical_centered(|ui| {
                    for (g, label) in [
                        (ic::CHATS, "Chats"),
                        (ic::FOLDER_SIMPLE, "Files"),
                        (ic::GIT_BRANCH, "Changes"),
                        (ic::BOOK_OPEN, "Project"),
                        (ic::PLUGS_CONNECTED, "Providers"),
                    ] {
                        if icon(ui, &t, g, label).clicked() {
                            match label {
                                "Chats" => {
                                    self.page = Page::Chat;
                                    e.set.side_open ^= true;
                                }
                                "Providers" => {
                                    self.page = Page::Prefs;
                                    self.prefs.tab = prefs::Tab::Accounts;
                                }
                                dest => {
                                    self.page = Page::Chat;
                                    e.set.dock = dest.to_ascii_lowercase();
                                    e.set.dock_open = true;
                                }
                            }
                        }
                        ui.add_space(5.);
                    }
                });
            });
    }
}

pub(super) fn seed(e: &mut Engine) -> anyhow::Result<()> {
    let folder = util::data_dir().join("Workspace");
    std::fs::create_dir_all(&folder)?;
    let path = folder.to_string_lossy();
    Template::Index.apply(&mut e.set);
    e.set.dock_open = false;
    e.set.dock = "project".into();
    e.set.undo = false;
    e.set.off = vec![Agent::Grok, Agent::Cursor];
    for (title, user, claude, gpt) in [
        (
            "Provider connections",
            "How should I switch from a subscription to an API key?",
            "Keep the sign-in route visible beside the provider name. That lets you see which account a turn will use.",
            "The provider picker can fill in the endpoint. Each provider should remember its own model.",
        ),
        (
            "Review checklist",
            "What should a reviewer see before approving a build?",
            "Show the exact revision, the files that changed, and the commands that ran.",
            "Keep the verdict beside the evidence. A newer patch should ask for a fresh review.",
        ),
        (
            "Designing our workspace",
            "I want to see what the team is doing and still have room to read. How would you arrange this workspace?",
            "Give the conversation the most room. Keep project evidence one click away and let me hide the chat list when I need to focus.",
            "I’d put connections in the left rail. I should be able to switch providers and come straight back to the same draft.",
        ),
    ] {
        let id = e.create(&path);
        e.set_title(&id, title);
        let i = e.idx(&id).unwrap();
        for (author, text) in [(Author::User, user), (Author::Claude, claude), (Author::Codex, gpt)] {
            let s = &mut e.sessions[i];
            let pos = s.push(Item::new(
                author,
                Body::Text { text: text.into(), to: (author == Author::User).then_some(Target::PAIR), files: vec![], peer: false },
            ));
            if author != Author::User {
                s.items[pos].turn = if author == Author::Claude { 1 } else { 2 };
            }
        }
        e.set.last_session = id;
    }
    let i = e.idx(&e.set.last_session).unwrap();
    e.save_project_preset(
        i,
        crate::project::Preset {
            title: "Workspace design".into(),
            brief: "Compare six workspaces for reading, planning, and reviewing changes. Keep the provider picker and project evidence within reach.".into(),
            ..Default::default()
        },
        false,
    );
    e.publish_artifact(i,"Workspace brief","markdown",Some(Agent::Claude),b"# Workspace brief\n\n- Give the transcript room to breathe.\n- Keep sign-in and API billing routes visible.\n- Save layout feedback alongside the preview.").map_err(anyhow::Error::msg)?;
    e.toasts.clear();
    e.flush(true);
    e.set.save();
    Ok(())
}

pub(super) fn seed_review(e: &mut Engine) -> anyhow::Result<()> {
    let folder = util::data_dir().join("Workspace");
    std::fs::create_dir_all(&folder)?;
    let old = e.set.last_session.clone();
    let replace_selection = e.idx(&old).is_none_or(|i| e.sessions[i].title == "Designing our workspace");
    let id = e.create(&folder.to_string_lossy());
    e.set_title(&id, "Shipping the provider picker");
    let i = e.idx(&id).unwrap();
    let s = &mut e.sessions[i];
    let entries = [
        (
            Author::User,
            "Before we ship the provider picker, walk me through switching from a subscription to a direct API. What should I be able to see before I press Send?",
        ),
        (
            Author::Claude,
            "### Make the account visible\nKeep the provider and model together in the composer. I should be able to tell which account pays for the next message.\n\n- **Subscription** uses the CLI sign-in.\n- **Direct API** uses the key saved for that provider.\n\nKeep my draft in place while I switch.",
        ),
        (
            Author::Codex,
            "### Review the handoff\nI’d test one conversation across both routes. Select a provider, pick a model, then switch back. The draft and each provider’s model choice should survive.\n\nThe acceptance checklist is in **Project → Artifacts**.",
        ),
    ];
    let now = util::now();
    for (n, (author, text)) in entries.into_iter().enumerate() {
        let pos = s.push(Item::new(author, Body::Text { text: text.into(), to: (n == 0).then_some(Target::PAIR), files: vec![], peer: false }));
        s.items[pos].turn = n as u64;
        s.items[pos].ts = now - 180 + 60 * n as i64;
    }
    s.preview = "Review the account, model and draft before sending.".into();
    e.publish_artifact(i,"Provider switch acceptance checklist","markdown",Some(Agent::Codex),b"# Provider switch\n\n- Show the account and model in the composer.\n- Keep the current draft when switching.\n- Restore the model last selected for each provider.").map_err(anyhow::Error::msg)?;
    e.set.last_session = if replace_selection { id } else { old };
    e.set.demo_revision = 2;
    e.flush(true);
    e.set.save();
    Ok(())
}
