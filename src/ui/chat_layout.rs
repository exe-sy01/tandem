//! Shared geometry for the conversation. Each control reserves its hit target even while fading.
use super::*;

impl Chat {
    pub(super) fn masthead(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let gutter = if t.compact { 8 } else { theme::page_margin(ui.available_width()) };
        Panel::top("conversation-heading")
            .exact_size(if t.compact { 40. } else { 56. })
            .show_separator_line(!t.halo)
            .frame(Frame::new().fill(if t.halo { Color32::TRANSPARENT } else { t.header }).inner_margin(Margin::symmetric(gutter, 0)))
            .show(ui, |ui| {
                // Lay out the tools first. Even an unbroken title cannot push them out of reach.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    let tools = ui.available_rect_before_wrap();
                    let rail = ui.painter().add(Shape::Noop);
                    let expanded = !e.set.tools_collapsed;
                    let amount = anim(ui,t,ui.scope_id().with("chat-tools"),expanded);
                    // Daily tools stay in view. Everything else has a name in one menu.
                    let shown = expanded && ui.available_width() >= 320.;
                    self.more_menu(ui, t, e, si, shown);
                    if shown {
                        ui.scope(|ui| {
                            ui.multiply_opacity(amount);
                            self.toolbar(ui,t,e);
                        });
                    }
                    if !t.compact {
                        let left = ui.available_rect_before_wrap().right();
                        let rect = Rect::from_min_max(pos2(left, tools.center().y - 18.), pos2(tools.right()+4., tools.center().y + 18.));
                        ui.painter().set(rail, Shape::rect_filled(rect, t.r(), t.rail));
                    }
                    ui.add_space(if t.compact { 4. } else { 8. });
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let s = &e.sessions[si];
                        let width = ui.available_width();
                        let tip = if self.project.1.is_some() { format!("{}\n{}", s.title, s.cwd) } else { s.title.clone() };
                        if !t.compact && width > 160. && t.size <= 18. && let Some(name) = &self.project.1 {
                            ui.allocate_ui_with_layout(vec2(width, 2.*t.size + 9.), Layout::top_down(Align::Min), |ui| {
                                ui.spacing_mut().item_spacing.y = 4.;
                                let place = format!("{}  {name}", ic::FOLDER_SIMPLE);
                                let r = ui.add(Label::new(txt(place, t, -2.5, t.muted)).truncate().sense(Sense::click()));
                                if r.on_hover_cursor(CursorIcon::PointingHand).on_hover_text(&s.cwd).clicked() {
                                    let _ = open::that(&s.cwd);
                                }
                                ui.add(Label::new(strong(&s.title, t, 1.)).truncate()).on_hover_text(tip);
                            });
                        } else if width > 12. {
                            ui.add(Label::new(strong(&s.title, t, 0.)).truncate()).on_hover_text(tip);
                        }
                    });
                });
            });
    }

    fn more_menu(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, shown: bool) {
        let button = icon(ui, t, ic::DOTS_THREE, "More chat tools");
        let popup = Popup::menu(&button).close_behavior(PopupCloseBehavior::CloseOnClickOutside);
        if !popup.is_open() { self.more = More::List; }
        let page = self.more;
        #[cfg(feature = "harness")]
        let popup = if crate::ui::hook("TANDEM_MORE").is_some() { popup.open(true) } else { popup };
        popup.show(|ui| menu_body(ui, if page == More::List { 256. } else { 368. }, |ui| {
            if page != More::List && menu_row(ui, t, ic::CARET_LEFT, "Chat tools", t.text) { self.more = More::List; }
            match page {
                More::Saves => self.saves(ui, t, e, si),
                More::Sessions => self.sessions(ui, t, e, si),
                More::List => {
                    if !shown {
                        if menu_item(ui, t, ic::ROBOT, "Studio") { self.show_studio(); }
                        if menu_item(ui, t, ic::MAGNIFYING_GLASS, "Find in chat") { self.find.open = true; self.find.focus = true; }
                        if menu_item(ui, t, ic::TERMINAL_WINDOW, "Terminal") { e.set.term_open ^= true; }
                        if menu_item(ui, t, ic::SIDEBAR_SIMPLE, "Inspector") { e.set.dock_open ^= true; }
                        if menu_item(ui, t, ic::LIST_CHECKS, "Plan and team") {
                            e.set.plan_open = !e.set.plan_open || e.set.dock_open;
                            e.set.dock_open = false;
                        }
                        ui.separator();
                    }
                    if menu_item(ui, t, ic::EYE, if self.office.open { "Close team office" } else { "Team office" }) {
                        self.find.open = false;
                        self.office.toggle(&e.sessions[si].id);
                    }
                    if !e.sessions[si].cfg.talk && !util::is_talk_dir(&e.sessions[si].cwd)
                        && menu_row(ui, t, ic::GIT_BRANCH, "Sessions in this project", t.text) { self.more = More::Sessions; }
                    if menu_row(ui, t, ic::BOOKMARK_SIMPLE, "Save states", t.text) { self.more = More::Saves; }
                    if menu_item(ui, t, ic::IMAGE, "Images and videos") { crate::ui::gallery::request(ui.ctx(), None); }
                    ui.separator();
                    let collapsed = e.set.tools_collapsed;
                    if menu_item(ui, t, if collapsed { ic::PUSH_PIN } else { ic::EYE_SLASH }, if collapsed { "Show toolbar" } else { "Hide toolbar" }) {
                        e.set.tools_collapsed = !collapsed;
                    }
                }
            }
        }));
    }

    fn show_studio(&mut self) {
        self.find.open = false;
        self.office.open = false;
        self.studio.open ^= true;
    }

    fn saves(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
            let id = e.sessions[si].id.clone();
            ui.label(strong("Save states", t, 1.));
            ui.label(txt("Open a saved conversation as a new branch. Files stay as they are. Deleting this chat also deletes its saves.", t, -1., t.muted));
            let busy = e.sessions[si].any_busy();
            ui.horizontal_wrapped(|ui| {
                ui.add(TextEdit::singleline(&mut self.save_name).align(egui::Align2::LEFT_CENTER).desired_width((ui.available_width() - 96.).max(80.)).hint_text("Name this point").char_limit(80));
                if ui.add_enabled_ui(!busy && !self.save_name.trim().is_empty(), |ui| primary(ui, t, "Save")).inner.clicked() {
                    match e.save_point(&id, &self.save_name) {
                        Ok(()) => { self.save_name.clear(); e.toast("Chat saved", false); }
                        Err(err) => e.toast(err.to_string(), true),
                    }
                }
            });
            if busy { ui.label(txt("Save when the agents finish.", t, -1., t.muted)); }
            ui.separator();
            let saves = match e.store.chat_saves(&id) {
                Ok(list) => list,
                Err(err) => { ui.label(err.to_string()); return; }
            };
            if saves.is_empty() { ui.label(txt("No saves yet", t, -1., t.muted)); }
            for (key, name, ts) in saves {
                ui.push_id(key, |ui| {
                    ui.add(Label::new(strong(&name, t, 0.)).wrap());
                    ui.horizontal(|ui| {
                        ui.label(txt(util::ago(ts), t, -1., t.muted));
                        if self.deleting_save == Some(key) {
                            if danger(ui, t, "Delete save").clicked() {
                                if let Err(err) = e.store.remove_save(&id, key) { e.toast(err.to_string(), true); }
                                self.deleting_save = None;
                            }
                            if plain(ui, t, "Cancel").clicked() { self.deleting_save = None; }
                        } else {
                            if plain(ui, t, "Open branch").clicked() {
                                match e.open_save(&id, key, &name) {
                                    Ok(new) => { self.opened = Some(new); ui.close(); }
                                    Err(err) => e.toast(err.to_string(), true),
                                }
                            }
                            if icon(ui, t, ic::TRASH, "Delete save").clicked() { self.deleting_save = Some(key); }
                        }
                    });
                });
            }
    }

    fn toolbar(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine) {
        let plan = e.set.plan_open && !e.set.dock_open;
        if icon_on(ui, t, ic::LIST_CHECKS, "Plan and team", plan).clicked() {
            e.set.dock_open = false;
            e.set.plan_open = !plan;
        }
        if icon_on(ui, t, ic::FOLDER_OPEN, "Project, files, changes and browser", e.set.dock_open).clicked() {
            e.set.dock_open ^= true;
        }
        if icon_on(ui, t, ic::TERMINAL_WINDOW, "Terminal", e.set.term_open).clicked() {
            e.set.term_open ^= true;
        }
        if icon_on(ui, t, ic::MAGNIFYING_GLASS, "Find in chat (Ctrl+F)", self.find.open).clicked() {
            self.find.open ^= true;
            self.find.focus = self.find.open;
        }
        let studio = if !t.compact && ui.available_width() > 370. {
            ui.add(Button::new(txt(format!("{}  Studio", ic::ROBOT), t, -0.5, t.accent))
                .selected(self.studio.open).corner_radius(t.r_small()))
        } else {
            icon_on(ui, t, ic::ROBOT, "Studio", self.studio.open)
        };
        #[cfg(all(test, feature = "harness"))]
        record_target(&studio, "Studio");
        if studio.on_hover_text("Agent activity, workflows and previews").clicked() {
            self.show_studio();
        }
    }

    fn sessions(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
                let s = &e.sessions[si];
                let ready = self.editing.is_none() && (!s.draft.trim().is_empty() || !s.attach.is_empty());
                ui.label(strong("Separate task", t, 0.));
                ui.label(txt("Write a task in the composer, then send it to a fresh chat in this project. Only your draft and attachments carry over.",t,-1.,t.muted));
                if ui.add_enabled_ui(ready, |ui| primary(ui,t,"Send in new session")).inner.clicked() {
                    let text = if s.draft.trim().is_empty() { "See the attached files." } else { s.draft.trim() };
                    let out = Outgoing { text:text.into(), files:s.attach.clone(), target:s.cfg.target };
                    match e.send_separately(si,out) {
                        Ok(id) => {
                            e.sessions[si].draft.clear();
                            e.sessions[si].attach.clear();
                            self.opened=Some(id);
                        }
                        Err(err) => e.toast(err,true),
                    }
                }
                for (chat,parent) in e.linked_chats(si) {
                    let label = if parent { "Parent" } else if chat.any_busy() { "Working" } else { "Session" };
                    if ui.add(Label::new(txt(format!("{label}  ·  {}",chat.title),t,-0.5,t.accent)).wrap().sense(Sense::click())).clicked() {
                        self.opened=Some(chat.id.clone());
                        ui.close();
                    }
                }
    }

    /// Returns a starting point the user picked for the composer.
    pub(super) fn welcome(&self, ui: &mut Ui, t: &Theme, s: &crate::engine::Session) -> Option<&'static str> {
        use crate::ui::motion;
        let mut start = None;
        let height = ui.available_height();
        let width = ui.available_width();
        if height < 62.0 {
            return None;
        }
        let id = Id::unique(("welcome", &s.id));
        let with_mark = height >= 150.0;
        let with_tips = height >= 240.0 && width >= 340.0;
        let with_starts = height >= 330.0 && width >= 560.0 && t.size <= 17. && s.draft.trim().is_empty();
        let estimate = 62.0 + if with_mark { 62.0 } else { 0.0 } + if with_tips { 36.0 } else { 0.0 } + if with_starts { 116.0 } else { 0.0 };
        ui.add_space(((height - estimate) * 0.48).max(0.0));
        ui.vertical_centered(|ui| {
            if with_mark {
                let k = motion::enter(ui, t, id.with(0), 0);
                motion::reveal(ui, k, 14., |ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                    if t.halo { motion::glow(ui.painter(), rect.center(), 40. + 110. * k, t.accent.gamma_multiply(0.09 * k)); }
                    brand(ui, rect, t.accent);
                });
                ui.add_space(8.0);
            }
            let k = motion::enter(ui, t, id.with(1), 1);
            motion::reveal(ui, k, 14., |ui| {
            let title = if s.cfg.talk { "What’s on your mind?" } else { "What are we building?" };
            ui.label(strong(title, t, if width < 390.0 { 6.0 } else { 10.0 }));
            let prompt = if s.cfg.talk {
                "Talk through an idea without changing files.".to_string()
            } else {
                format!("Working in {}", self.project.1.as_deref().unwrap_or("Conversations"))
            };
            ui.add(Label::new(txt(prompt, t, 0.0, t.muted)).truncate()).on_hover_text(&s.cwd);
            });
            if with_starts {
                ui.add_space(20.0);
                let starts: [(&str, &str, &str); 4] = if s.cfg.talk {
                    [(ic::LIGHTBULB, "Think it through", "Help me think through an idea: "), (ic::SCALES, "Compare options", "Compare these options and recommend one: "),
                     (ic::PENCIL_SIMPLE, "Improve my writing", "Improve this text and explain what you changed: "), (ic::GRADUATION_CAP, "Explain something", "Explain this to me simply: ")]
                } else {
                    [(ic::COMPASS, "Explain this project", "Explain how this project is organised and where to start."), (ic::BUG, "Find a bug", "Something is wrong. Find the cause and fix it: "),
                     (ic::LIST_CHECKS, "Plan a feature", "Plan this feature before changing anything: "), (ic::GIT_DIFF, "Review my changes", "Review my uncommitted changes and list problems by importance.")]
                };
                let w = (width - 48.).min(520.);
                ui.allocate_ui_with_layout(vec2(w, 96.), Layout::top_down(Align::Min), |ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(8.);
                    for (row, pair) in starts.chunks(2).enumerate() {
                        ui.horizontal_top(|ui| for (column, (glyph, label, text)) in pair.iter().enumerate() {
                            let n = row * 2 + column;
                            let k = motion::enter(ui, t, id.with(("start", n)), n + 2);
                            motion::reveal(ui, k, 14., |ui| {
                                let (rect, r) = ui.allocate_exact_size(vec2((w - 8.) * 0.5, 44.), Sense::click());
                                let h = anim(ui, t, r.id, r.hovered() || r.has_focus());
                                ui.painter().rect(rect, t.r(), mix(t.raised, t.hover(), h), Stroke::new(1., mix(t.line, t.muted, h * 0.5)), StrokeKind::Inside);
                                ui.painter().text(rect.left_center() + vec2(22., 0.), Align2::CENTER_CENTER, *glyph, FontId::proportional(17.), mix(t.muted, t.text, h));
                                crate::ui::navigation::clipped(ui, label, rect.left_center() + vec2(42., 0.), rect.width() - 52., t.f(-0.5), t.text);
                                motion::catch(ui, t, rect, t.radius);
                                focus_ring(ui, t, &r);
                                r.widget_info(|| WidgetInfo::labeled(Role::Button, true, *label));
                                if r.clicked() { start = Some(*text); }
                            });
                        });
                    }
                });
                ui.add_space(4.);
            }
            if with_tips {
                ui.add_space(8.0);
                let mut job = text::LayoutJob::default();
                for (key, label) in [("@", "  mention a file      "), ("/", "  use a command")] {
                    job.append(key, 0.0, text::TextFormat::simple(t.b(-1.0), t.accent));
                    job.append(label, 0.0, text::TextFormat::simple(t.f(-1.0), t.muted));
                }
                ui.label(job);
            }
        });
        start
    }

    /// A single jump target, independent of the measured heights of the transcript rows.
    pub(super) fn latest(&mut self, ui: &mut Ui, t: &Theme, area: egui::scroll_area::ScrollAreaOutput<()>) {
        let remaining = area.content_size.y - area.inner_rect.height() - area.state.clamped_offset().y;
        let show = remaining > 100.0 && area.inner_rect.height() > 100.0 && !self.top;
        let id = area.id.with("latest");
        let k = anim(ui, t, id, show);
        if k <= 0.0 {
            return;
        }
        let center = area.inner_rect.center_bottom() - vec2(0.0, 22.0 + 8.0 * k);
        let rect = Rect::from_center_size(center, Vec2::splat(32.0));
        let r = ui.interact(rect, id, Sense::click());
        let hover = anim(ui, t, id.with("hover"), r.hovered() || r.has_focus());
        let fill = mix(t.raised, t.hover(), hover).gamma_multiply(k);
        let border = mix(t.line, t.accent, hover).gamma_multiply(k);
        ui.painter().circle(center, 16.0, fill, Stroke::new(1.0, border));
        ui.painter().text(center, Align2::CENTER_CENTER, ic::ARROW_DOWN, FontId::proportional(17.0), t.text.gamma_multiply(k));
        r.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Jump to latest"));
        if r.on_hover_text("Jump to latest").clicked() {
            self.jump = true;
            self.find.goto = None;
        }
    }
}

pub(crate) fn avatar(ui: &mut Ui, t: &Theme, a: Agent, live: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let col = t.agent(a);
    ui.painter().rect_filled(rect, t.r_small(), t.tint(col, 0.13));
    crate::ui::marks::paint(ui, a, rect.center(), 19., col);
    if live && t.halo {
        crate::ui::motion::orbit(ui, t, rect.expand(2.), t.radius * 0.7 + 2., 0.9);
    } else if live {
        let p = rect.right_bottom() - vec2(2.0, 2.0);
        ui.painter().circle_filled(p, 5.0, t.bg);
        dot(ui, t, p, col, true);
    }
}

pub(super) fn actions(ui: &mut Ui, t: &Theme, key: &str, hovered: bool) -> Response {
    let (_, rect) = ui.allocate_space(Vec2::splat(24.0));
    let resp = ui.interact(rect, ui.make_persistent_id(("message-actions", key)), Sense::click());
    if ui.is_rect_visible(rect) {
        let hot = resp.hovered() || resp.has_focus() || Popup::menu(&resp).is_open();
        let h = anim(ui, t, resp.id, hot);
        let shown = anim(ui, t, resp.id.with("visible"), hovered || hot);
        let color = mix(t.muted, t.text, h).gamma_multiply(0.76 + 0.24 * shown);
        ui.painter().rect_filled(rect, t.r_small(), t.hover().gamma_multiply(h));
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, ic::DOTS_THREE, FontId::proportional(18.0), color);
    }
    focus_ring(ui, t, &resp);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), "Message actions"));
    resp.on_hover_text("Message actions")
}

/// Show the compact glyph alone when the label would crowd the send controls.
pub(super) fn picker(ui: &mut Ui, t: &Theme, glyph: &str, label: &str, tip: &str, max_width: f32) -> Response {
    let galley = ui.painter().layout_no_wrap(label.into(), t.f(-1.0), t.text);
    let full_width = galley.size().x + 50.0;
    let compact = full_width > max_width;
    let width = if compact { 30.0 } else { full_width };
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 30.0), Sense::click());
    let open = Popup::menu(&resp).is_open();
    let h = anim(ui, t, resp.id, resp.hovered() || resp.has_focus() || open);
    let col = mix(t.muted, t.text, h);
    let p = ui.painter();
    p.rect_filled(rect, t.r_small(), t.hover().gamma_multiply(h));
    p.text(rect.left_center() + vec2(15.0, 0.0), Align2::CENTER_CENTER, glyph, FontId::proportional(16.0), if open { t.accent } else { col });
    if !compact {
        p.galley(rect.left_center() + vec2(28.0, -galley.size().y * 0.5), galley, t.text);
        p.text(rect.right_center() - vec2(11.0, 0.0), Align2::CENTER_CENTER, ic::CARET_DOWN, FontId::proportional(11.0), col);
    }
    focus_ring(ui, t, &resp);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, ui.is_enabled(), format!("{tip} · {label}")));
    resp.on_hover_text(format!("{tip}\n{label}"))
}
