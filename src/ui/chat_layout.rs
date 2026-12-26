//! Shared geometry for the conversation. Each control reserves its hit target even while fading.
use super::*;

impl Chat {
    pub(super) fn masthead(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let gutter = if t.compact { 8 } else if ui.available_width() < 580.0 { 12 } else { 10 };
        Panel::top("conversation-heading")
            .exact_size(if t.compact { 40. } else { 56. })
            .show_separator_line(true)
            .frame(Frame::new().fill(t.header).inner_margin(Margin::symmetric(gutter, 0)))
            .show(ui, |ui| {
                // Lay out the tools first. Even an unbroken title cannot push them out of reach.
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = if t.compact || ui.available_width() < 325. { 1. } else { 4. };
                    let tools = ui.available_rect_before_wrap();
                    let rail = ui.painter().add(Shape::Noop);
                    let expanded = !e.set.tools_collapsed;
                    let amount = anim(ui,t,ui.scope_id().with("chat-tools"),expanded);
                    let overflow = ui.available_width() < 260.;
                    if overflow {
                        let button = icon(ui,t,ic::DOTS_THREE,"Chat tools");
                        Popup::menu(&button).show(|ui| {
                            ui.set_width(232.);
                            ui.horizontal(|ui| self.toolbar(ui,t,e,si));
                        });
                    } else {
                        if expanded {
                            ui.scope(|ui| {
                                ui.multiply_opacity(amount);
                                self.toolbar(ui,t,e,si);
                            });
                        }
                        let (glyph, tip) = if expanded { (ic::CARET_RIGHT,"Collapse chat tools") } else { (ic::CARET_LEFT,"Expand chat tools") };
                        if icon_on(ui,t,glyph,tip,!expanded).clicked() {
                            e.set.tools_collapsed = expanded;
                        }
                    }
                    if icon(ui,t,ic::IMAGE,"Media · View images and videos or organise images").clicked(){
                        crate::ui::gallery::request(ui.ctx(),None);
                    }
                    self.save_menu(ui, t, e, si);
                    if !t.compact {
                        let left = ui.available_rect_before_wrap().right();
                        let rect = Rect::from_min_max(pos2(left, tools.center().y - 18.), pos2(tools.right()+4., tools.center().y + 18.));
                        ui.painter().set(rail, Shape::rect_filled(rect, t.r(), t.rail));
                    }
                    ui.add_space(if t.compact { 3. } else { 8. });
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 9.0;
                        let s = &e.sessions[si];
                        let width = ui.available_width();
                        let tip = if self.project.1.is_some() { format!("{}\n{}", s.title, s.cwd) } else { s.title.clone() };
                        if !t.compact && width > 160. && t.size <= 18. && let Some(name) = &self.project.1 {
                            ui.allocate_ui_with_layout(vec2(width, 2.*t.size + 9.), Layout::top_down(Align::Min), |ui| {
                                ui.spacing_mut().item_spacing.y = 1.;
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

    fn save_menu(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let button = icon(ui, t, ic::BOOKMARK_SIMPLE, "Chat save states");
        Popup::menu(&button).width(345.).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(345.);
            let id = e.sessions[si].id.clone();
            ui.label(strong("Chat save states", t, 1.));
            ui.label(txt("Open a saved conversation as a new branch. Files stay as they are. Deleting this chat also deletes its saves.", t, -1., t.muted));
            let busy = e.sessions[si].any_busy();
            ui.horizontal(|ui| {
                ui.add(TextEdit::singleline(&mut self.save_name).desired_width(230.).hint_text("Name this point").char_limit(80));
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
            ScrollArea::vertical().max_height(265.).show(ui, |ui| {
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
            });
        });
    }

    fn toolbar(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let plan = e.set.plan_open && !e.set.dock_open;
        if icon_on(ui, t, ic::LIST_CHECKS, "Plan and team", plan).clicked() {
            e.set.dock_open = false;
            e.set.plan_open = !plan;
        }
        if icon_on(ui, t, ic::SQUARE_SPLIT_HORIZONTAL, "Project, files, changes and browser", e.set.dock_open).clicked() {
            e.set.dock_open ^= true;
        }
        if icon_on(ui, t, ic::TERMINAL_WINDOW, "Terminal", e.set.term_open).clicked() {
            e.set.term_open ^= true;
        }
        if icon_on(ui, t, ic::MAGNIFYING_GLASS, "Find in chat (Ctrl+F)", self.find.open).clicked() {
            self.find.open ^= true;
            self.find.focus = self.find.open;
        }
        if icon_on(ui, t, ic::EYE, "Watch agents work in the team office", self.office.open).clicked() {
            self.find.open = false;
            self.office.toggle(&e.sessions[si].id);
        }
        if !e.sessions[si].cfg.talk && !util::is_talk_dir(&e.sessions[si].cwd) {
            let r = if !t.compact && ui.available_width() > 470. {
                plain(ui,t,&format!("{}  Sessions",ic::GIT_BRANCH))
            } else { icon(ui,t,ic::GIT_BRANCH,"Sessions in this project") };
            Popup::menu(&r).width(300.).show(|ui| {
                ui.set_width(300.);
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
                ScrollArea::vertical().max_height(240.).show(ui,|ui| {
                    for (chat,parent) in e.linked_chats(si) {
                        let label = if parent { "Parent" } else if chat.any_busy() { "Working" } else { "Session" };
                        if ui.add(Label::new(txt(format!("{label}  ·  {}",chat.title),t,-0.5,t.accent)).wrap().sense(Sense::click())).clicked() {
                            self.opened=Some(chat.id.clone());
                            ui.close();
                        }
                    }
                });
            });
        }
        let studio = if !t.compact && ui.available_width() > 370. {
            ui.add(Button::new(txt(format!("{}  Studio", ic::SQUARE_SPLIT_HORIZONTAL), t, -0.5, t.accent))
                .selected(self.studio.open).corner_radius(t.r_small()))
        } else {
            icon_on(ui, t, ic::ROBOT, "Studio", self.studio.open)
        };
        if studio.on_hover_text("Agent activity, workflows and previews").clicked() {
            self.find.open = false;
            self.office.open = false;
            self.studio.open ^= true;
        }
    }

    pub(super) fn welcome(&self, ui: &mut Ui, t: &Theme, s: &crate::engine::Session) {
        let height = ui.available_height();
        let width = ui.available_width();
        if height < 62.0 {
            return;
        }
        let with_mark = height >= 150.0;
        let with_tips = height >= 240.0 && width >= 340.0;
        let estimate = 62.0 + if with_mark { 62.0 } else { 0.0 } + if with_tips { 36.0 } else { 0.0 };
        ui.add_space(((height - estimate) * 0.48).max(0.0));
        ui.vertical_centered(|ui| {
            if with_mark {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(42.0), Sense::hover());
                brand(ui, rect, t.accent);
                ui.add_space(10.0);
            }
            let title = if s.cfg.talk { "What’s on your mind?" } else { "What are we building?" };
            ui.label(strong(title, t, if width < 390.0 { 6.0 } else { 10.0 }));
            let prompt = if s.cfg.talk {
                "Talk through an idea without changing files.".to_string()
            } else {
                format!("Working in {}", self.project.1.as_deref().unwrap_or("Conversations"))
            };
            ui.add(Label::new(txt(prompt, t, 0.0, t.muted)).truncate()).on_hover_text(&s.cwd);
            if with_tips {
                ui.add_space(10.0);
                let mut job = text::LayoutJob::default();
                for (key, label) in [("@", "  mention a file      "), ("/", "  use a command")] {
                    job.append(key, 0.0, text::TextFormat::simple(t.b(-1.0), t.accent));
                    job.append(label, 0.0, text::TextFormat::simple(t.f(-1.0), t.muted));
                }
                ui.label(job);
            }
        });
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
    if live {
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
        let color = mix(t.muted, t.text, h).gamma_multiply(0.48 + 0.52 * shown);
        ui.painter().rect_filled(rect, t.r_small(), t.hover().gamma_multiply(h));
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, ic::DOTS_THREE, FontId::proportional(18.0), color);
    }
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Message actions"));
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
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{tip} · {label}")));
    resp.on_hover_text(format!("{tip}\n{label}"))
}
