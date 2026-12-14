use super::*;
use crate::layout::Template;

/// The board places adjacent independent answers in lanes. Directed messages and user turns are boundaries.
pub(super) fn board_groups(items: &[Item]) -> Vec<Group> {
    let mut board = Vec::new();
    let mut lanes: Vec<(Agent, Vec<usize>)> = Vec::new();
    let flush = |lanes: &mut Vec<(Agent, Vec<usize>)>, board: &mut Vec<Group>| {
        if lanes.len() == 1 {
            let (a, ids) = lanes.pop().unwrap();
            board.push(Group::Turn(a, ids));
        } else if !lanes.is_empty() {
            board.push(Group::Many(std::mem::take(lanes)));
        }
    };
    for g in groups(items) {
        match g {
            Group::Turn(agent, ids)
                if ids.iter().all(|i| !matches!(items[*i].body, Body::Text { peer: true, .. } | Body::Text { to: Some(_), .. })) =>
            {
                if lanes.iter().any(|(a, _)| *a == agent) {
                    flush(&mut lanes, &mut board);
                }
                lanes.push((agent, ids));
            }
            group => {
                flush(&mut lanes, &mut board);
                board.push(group);
            }
        }
    }
    flush(&mut lanes, &mut board);
    board
}

fn time(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0).map(|v| v.with_timezone(&chrono::Local).format("%H:%M").to_string()).unwrap_or_default()
}

impl Chat {
    pub(super) fn masthead(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        if t.layout == Template::Guild {
            return self.channel_header(ui, t, e, si);
        }
        let s = &e.sessions[si];
        let mut dock = None;
        let compact = t.layout == Template::Console || ui.available_height() < 470.;
        let w = ui.available_width();
        let gutter = if t.layout == Template::Folio { ((w - t.layout.reading_width(e.set.chat_width)) / 2.).max(18.) } else { 22. };
        Panel::top("conversation-heading").show_separator_line(false).frame(Frame::new().fill(t.bg)).show(ui, |ui| {
            if t.layout == Template::Mosaic {
                ScrollArea::horizontal().id_salt("conversation-tabs").show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.add_space(14.);
                        for room in e.sessions.iter().filter(|s| !s.archived).take(8) {
                            if ui.selectable_label(room.id == s.id, util::one_line(&room.title, 30)).clicked() {
                                self.opened = Some(room.id.clone());
                            }
                        }
                    });
                });
            }
            ui.add_space(if compact { 4. } else { 8. });
            ui.horizontal_top(|ui| {
                ui.add_space(gutter - 8.);
                ui.vertical(|ui| {
                    ui.set_width((w - gutter - 20.).max(120.));
                    if !compact {
                        ui.horizontal(|ui| {
                            let project = util::place(&s.cwd);
                            let p =
                                ui.add(Label::new(txt(format!("{}  {}", ic::FOLDER_SIMPLE, project), t, -2., t.muted)).sense(Sense::click()));
                            if p.on_hover_text(&s.cwd).clicked() {
                                let _ = open::that(&s.cwd);
                            }
                            ui.label(txt("/", t, -2., t.muted));
                            ui.label(txt(s.cfg.flow.label(), t, -2., t.muted));
                        });
                    }
                    let font = match t.layout {
                        Template::Folio => FontId::new(if compact { 22. } else { 38. }, FontFamily::Name("editorial".into())),
                        Template::Console => FontId::monospace(t.size + 3.),
                        Template::Mosaic => t.b(12.),
                        _ => t.b(if compact { 3. } else { 5. }),
                    };
                    ui.add(Label::new(RichText::new(&s.title).font(font).color(t.text)).truncate()).on_hover_text(&s.title);
                    if !compact {
                        match t.layout {
                            Template::Relay => {
                                ui.horizontal_wrapped(|ui| {
                                    ui.label(txt("Jump to reply", t, -2., t.muted));
                                    for a in &e.team() {
                                        if let Some(n) =
                                            s.items.iter().rposition(|it| it.author == a.author() && matches!(it.body, Body::Text { .. }))
                                        {
                                            if plain(ui, t, a.name()).on_hover_text("Jump to this agent’s latest reply").clicked() {
                                                self.find.goto = Some(n);
                                                self.tries = 0;
                                                self.jump = false;
                                            }
                                        }
                                    }
                                });
                            }
                            Template::Bench => {
                                ui.horizontal(|ui| {
                                    let count = s.work.artifacts.len();
                                    let noun = if count == 1 { "artifact" } else { "artifacts" };
                                    if plain(ui, t, &format!("{}  {count} {noun}", ic::BOOK_OPEN)).clicked() {
                                        dock = Some("project");
                                    }
                                    if plain(ui, t, &format!("{}  Changes", ic::GIT_BRANCH)).clicked() {
                                        dock = Some("changes");
                                    }
                                });
                            }
                            Template::Folio => {
                                ui.horizontal(|ui| {
                                    ui.label(txt(
                                        format!("{} messages", s.items.iter().filter(|it| matches!(it.body, Body::Text { .. })).count()),
                                        t,
                                        -2.,
                                        t.muted,
                                    ));
                                    if ui.selectable_label(self.reading_large, "Aa  Large type").clicked() {
                                        self.reading_large ^= true;
                                        self.reset_heights();
                                    }
                                });
                            }
                            _ => {}
                        }
                    }
                });
            });
            ui.add_space(if compact { 4. } else { 6. });
            if matches!(t.layout, Template::Index | Template::Console | Template::Bench) {
                ui.separator();
            }
        });
        if let Some(dock) = dock {
            e.set.dock = dock.into();
            e.set.dock_open = true;
        }
    }

    /// One line, like a channel's: what it is, where, and the tools beside it.
    fn channel_header(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        Panel::top("channel-header").exact_size(48.).show_separator_line(true).frame(Frame::new().fill(t.bg).inner_margin(Margin::symmetric(16, 0))).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                let s = &e.sessions[si];
                ui.label(RichText::new(if s.cfg.talk { ic::CHAT_CIRCLE } else { ic::HASH }).size(20.).color(t.muted));
                ui.add(Label::new(RichText::new(&s.title).font(t.b(0.5)).color(t.text)).truncate()).on_hover_text(&s.title);
                let (r, _) = ui.allocate_exact_size(vec2(1., 22.), Sense::hover());
                ui.painter().rect_filled(r, 0., t.line);
                let place = util::place(&s.cwd);
                let topic = format!("{place} · {} · {}", if s.cfg.talk { "Talk" } else { "Code" }, s.cfg.flow.label());
                let w = (ui.available_width() - 190.).max(40.);
                ui.scope(|ui| {
                    ui.set_max_width(w);
                    ui.add(Label::new(txt(topic, t, -1.5, t.muted)).truncate()).on_hover_text(&s.cwd);
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon_on(ui, t, ic::LIST_CHECKS, "Plan", e.set.plan_open && !e.set.dock_open).clicked() {
                        if e.set.dock_open {
                            e.set.dock_open = false;
                            e.set.plan_open = true;
                        } else {
                            e.set.plan_open ^= true;
                        }
                    }
                    if icon_on(ui, t, ic::SQUARE_SPLIT_HORIZONTAL, "Files, changes and browser", e.set.dock_open).clicked() {
                        e.set.dock_open ^= true;
                    }
                    if icon_on(ui, t, ic::TERMINAL_WINDOW, "Terminal", e.set.term_open).clicked() {
                        e.set.term_open ^= true;
                    }
                    if icon_on(ui, t, ic::MAGNIFYING_GLASS, "Find in chat (Ctrl+F)", self.find.open).clicked() {
                        self.find.open ^= true;
                        self.find.focus = self.find.open;
                    }
                });
            });
        });
    }

    #[allow(clippy::too_many_arguments)]
    pub(super) fn styled_turn(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        s: &crate::engine::Session,
        a: Agent,
        v: &[usize],
        think: bool,
        expand: bool,
        compact: bool,
        acts: &mut Vec<Act>,
    ) {
        let entry = &s.items[v[0]];
        let mut draw = |ui: &mut Ui| self.turn(ui, t, s, a, v, think, expand, compact, acts);
        match t.layout {
            Template::Mosaic | Template::Bench => {
                let board = t.layout == Template::Mosaic;
                Frame::new()
                    .fill(if board { t.raised } else { t.panel })
                    .stroke(Stroke::new(1., t.line))
                    .corner_radius(if board { 14. } else { 5. })
                    .inner_margin(Margin::symmetric(if board { 18 } else { 12 }, if board { 17 } else { 10 }))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        draw(ui);
                    });
            }
            Template::Folio if ui.available_width() > 430. => {
                let width = ui.available_width();
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(90.);
                        ui.label(RichText::new(a.name()).font(FontId::new(17., FontFamily::Name("editorial".into()))));
                        ui.label(txt(time(entry.ts), t, -3., t.muted));
                    });
                    ui.vertical(|ui| {
                        ui.set_width(width - 104.);
                        draw(ui);
                    });
                });
            }
            Template::Relay => {
                let width = ui.available_width();
                let r = ui
                    .horizontal_top(|ui| {
                        ui.allocate_space(vec2(22., 1.));
                        ui.vertical(|ui| {
                            ui.set_width((width - 34.).max(80.));
                            draw(ui);
                        });
                    })
                    .response
                    .rect;
                let x = r.left() + 7.;
                ui.painter().line_segment([pos2(x, r.top() + 8.), pos2(x, r.bottom() + 12.)], Stroke::new(1., t.line));
                ui.painter().circle_filled(pos2(x, r.top() + 8.), 4., t.accent);
            }
            Template::Console => {
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new(time(entry.ts)).font(FontId::monospace(t.size - 2.)).color(t.muted));
                    ui.add_space(2.);
                    ui.vertical(draw);
                });
            }
            Template::Index if ui.available_width() > 540. => {
                ui.separator();
                let w = ui.available_width();
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(59.);
                        ui.label(RichText::new(time(entry.ts)).font(FontId::monospace(t.size - 2.)).color(t.muted));
                    });
                    ui.vertical(|ui| {
                        ui.set_width(w - 72.);
                        draw(ui);
                    });
                });
            }
            _ => {
                ui.separator();
                draw(ui);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn text(author: Author, turn: u64, peer: bool) -> Item {
        let mut it = Item::new(author, Body::Text { text: "reply".into(), to: None, files: vec![], peer });
        it.turn = turn;
        it
    }
    #[test]
    fn board_keeps_user_turns_and_directed_handoffs_in_order() {
        let items = [
            text(Author::User, 0, false),
            text(Author::Claude, 1, false),
            text(Author::Codex, 2, false),
            text(Author::Claude, 3, true),
            text(Author::Codex, 4, false),
            text(Author::User, 0, false),
        ];
        assert_eq!(
            board_groups(&items),
            vec![
                Group::One(0),
                Group::Many(vec![(Agent::Claude, vec![1]), (Agent::Codex, vec![2])]),
                Group::Turn(Agent::Claude, vec![3]),
                Group::Turn(Agent::Codex, vec![4]),
                Group::One(5)
            ]
        );
    }
}
