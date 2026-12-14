//! The Guild layout: projects on a rail at the far left, their chats as channels, the plan on the right.
use super::*;

/// Which project a chat belongs to on the rail.
pub(super) fn server_of(cwd: &str) -> String {
    cwd.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    match words.as_slice() {
        [] => "?".into(),
        [one] => one.chars().take(2).collect::<String>(),
        [a, b, ..] => format!("{}{}", a.chars().next().unwrap_or(' '), b.chars().next().unwrap_or(' ')),
    }
    .to_uppercase()
}

impl App {
    pub(super) fn guild_rail(&mut self, root: &mut Ui, e: &mut Engine) {
        let t = self.t;
        let rail = theme::mix(t.panel, Color32::BLACK, 0.35);
        // Projects, most recently used first.
        let mut servers: Vec<(String, String, i64, bool, bool)> = vec![];
        for s in e.sessions.iter().filter(|s| !s.archived) {
            let k = server_of(&s.cwd);
            let (unread, busy) = (s.unread, s.any_busy());
            match servers.iter_mut().find(|x| x.0 == k) {
                Some(x) => {
                    x.2 = x.2.max(s.updated);
                    x.3 |= unread;
                    x.4 |= busy;
                }
                None => servers.push((k, util::place(&s.cwd), s.updated, unread, busy)),
            }
        }
        servers.sort_by_key(|x| std::cmp::Reverse(x.2));
        Panel::left("guild-rail").resizable(false).exact_size(68.).show_separator_line(false).frame(Frame::new().fill(rail).inner_margin(Margin::symmetric(0, 10))).show(root, |ui| {
            ui.vertical_centered(|ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                let mut pick: Option<Option<String>> = None;
                if self.rail_button(ui, &t, &ic::HOUSE.to_string(), "All chats", self.server.is_none(), false, false, true) {
                    pick = Some(None);
                }
                let (r, _) = ui.allocate_exact_size(vec2(32.0, 2.0), Sense::hover());
                ui.painter().rect_filled(r, 1.0, t.line);
                ScrollArea::vertical().id_salt("guild-servers").max_height(ui.available_height() - 150.0).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        for (k, name, _, unread, busy) in &servers {
                            let on = self.server.as_deref() == Some(k.as_str());
                            let label = if util::is_talk_dir(k) { ic::CHATS_CIRCLE.to_string() } else { initials(name) };
                            if self.rail_button(ui, &t, &label, name, on, *unread, *busy, util::is_talk_dir(k)) {
                                pick = Some(Some(k.clone()));
                            }
                        }
                        if self.rail_button(ui, &t, &ic::PLUS.to_string(), "New chat", false, false, false, true) {
                            self.new_open = true;
                        }
                    });
                });
                if let Some(p) = pick {
                    self.server = p;
                    self.page = Page::Chat;
                    e.set.side_open = true;
                    // Go to the newest chat of that project if the open one is elsewhere.
                    if let Some(k) = &self.server
                        && !self.cur.as_ref().and_then(|c| e.idx(c)).is_some_and(|i| server_of(&e.sessions[i].cwd) == *k)
                        && let Some(s) = e.sessions.iter().filter(|s| !s.archived && server_of(&s.cwd) == *k).max_by_key(|s| s.updated)
                    {
                        let id = s.id.clone();
                        self.select(e, &id);
                    }
                }
                ui.with_layout(Layout::bottom_up(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.y = 6.0;
                    if self.rail_button(ui, &t, &ic::GEAR_SIX.to_string(), "Settings", self.page == Page::Prefs, false, false, true) {
                        self.page = if self.page == Page::Prefs { Page::Chat } else { Page::Prefs };
                    }
                    if self.rail_button(ui, &t, &ic::CHART_BAR.to_string(), "Usage and limits", self.page == Page::Usage, false, false, true) {
                        self.page = if self.page == Page::Usage { Page::Chat } else { Page::Usage };
                        e.refresh_usage();
                    }
                    if self.rail_button(ui, &t, &ic::STACK.to_string(), "Workflow", self.workflow, false, false, true) {
                        self.workflow ^= true;
                        e.set.side_open = true;
                        self.page = Page::Chat;
                    }
                    if self.rail_button(ui, &t, &ic::SQUARES_FOUR.to_string(), "Layouts", false, false, false, true) {
                        self.design_open = true;
                    }
                });
            });
        });
    }

    /// A round button that squares off when it is the one open, with a marker beside it.
    #[allow(clippy::too_many_arguments)]
    fn rail_button(&self, ui: &mut Ui, t: &Theme, label: &str, tip: &str, on: bool, unread: bool, busy: bool, glyph: bool) -> bool {
        let (rect, r) = ui.allocate_exact_size(vec2(68.0, 46.0), Sense::click());
        let h = anim(ui, t, r.id, on || r.hovered());
        let c = Rect::from_center_size(rect.center(), vec2(44.0, 44.0));
        let radius = 22.0 - 8.0 * h;
        let fill = if on { t.accent } else { theme::mix(t.raised, t.accent, 0.25 * h) };
        ui.painter().rect_filled(c, CornerRadius::same(radius as u8), fill);
        let ink = if on { t.bg } else { t.text };
        let font = if glyph { FontId::proportional(20.0) } else { t.b(-1.0) };
        ui.painter().text(c.center(), Align2::CENTER_CENTER, label, font, ink);
        // The marker: tall when open, short when hovered, a dot when something is new.
        let mh = if on { 36.0 } else if r.hovered() { 18.0 } else if unread { 8.0 } else { 0.0 };
        if mh > 0.0 {
            ui.painter().rect_filled(Rect::from_center_size(pos2(rect.left() + 2.0, rect.center().y), vec2(6.0, mh)), 3.0, t.text);
        }
        if busy {
            let p = c.right_bottom() - vec2(5.0, 5.0);
            ui.painter().circle_filled(p, 6.5, theme::mix(t.panel, Color32::BLACK, 0.35));
            dot(ui, t, p, t.good, true);
        }
        r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, tip));
        r.on_hover_text(tip).clicked()
    }

    /// On the right: the plan, what the team is doing, who is in it, and what they made.
    pub(super) fn plan_panel(&mut self, ui: &mut Ui, e: &mut Engine, si: usize) {
        let t = self.t;
        let mut approve = None;
        let mut start_plan = false;
        let mut open_file = None;
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{}  Plan", ic::LIST_CHECKS)).font(t.b(1.0)).color(t.text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(ui, &t, ic::X, "Hide the plan").clicked() {
                    e.set.plan_open = false;
                }
            });
        });
        ui.add_space(8.0);
        ScrollArea::vertical().id_salt("plan-panel").auto_shrink([false, false]).show(ui, |ui| {
            let s = &e.sessions[si];
            let heading = |ui: &mut Ui, text: &str| {
                ui.add_space(12.0);
                ui.label(RichText::new(text.to_uppercase()).font(t.b(-3.0)).color(t.muted));
                ui.add_space(2.0);
            };
            // The plan itself.
            let (waiting, ready) = project::waiting(s);
            let approved = s.work.artifacts.iter().rev().find(|a| a.title == "Approved plan").cloned();
            match s.flow.as_ref().filter(|f| f.kind == Flow::Plan) {
                Some(f) if ready => {
                    ui.label(txt(format!("{} Ready for your approval", ic::CHECK_CIRCLE), &t, -1.0, t.accent));
                    md::show(ui, &t, &md::parse(&f.plan.draft), t.text);
                    ui.horizontal_wrapped(|ui| {
                        if primary(ui, &t, "Approve and build").clicked() {
                            approve = Some(true);
                        }
                        if plain(ui, &t, "Plan only").clicked() {
                            approve = Some(false);
                        }
                    });
                }
                Some(f) => {
                    if waiting > 0 {
                        let r = Frame::new().fill(t.tint(t.accent, 0.14)).corner_radius(t.r()).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(RichText::new(format!("{}  {waiting} waiting for your answer", ic::QUESTION)).font(t.b(-1.0)).color(t.accent));
                            ui.label(txt("In the chat, below the latest replies", &t, -2.0, t.muted));
                        });
                        if r.response.interact(Sense::click()).on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.chat.jump = true;
                        }
                    } else {
                        ui.label(txt(format!("{} is working on the plan", f.expect.name()), &t, -1.0, t.muted));
                    }
                    for q in f.plan.questions.iter().filter(|q| q.answer.is_some()) {
                        ui.horizontal_wrapped(|ui| {
                            ui.label(txt(ic::CHECK, &t, -2.0, t.good));
                            ui.label(txt(util::one_line(&q.question, 60), &t, -2.0, t.muted));
                            ui.label(txt(util::one_line(q.answer.as_deref().unwrap_or(""), 60), &t, -2.0, t.text));
                        });
                    }
                }
                None => match &approved {
                    Some(a) => {
                        let text = std::fs::read_to_string(a.path()).unwrap_or_default();
                        md::show(ui, &t, &md::parse(&util::clip(&text, 12_000)), t.text);
                    }
                    None => {
                        ui.label(txt("No plan yet. Talk it through, then plan together: everyone asks their questions first, then they write one plan for you to approve.", &t, -1.0, t.muted));
                        ui.add_space(4.0);
                        if plain(ui, &t, &format!("{}  Plan together", ic::LIST_CHECKS)).clicked() {
                            start_plan = true;
                        }
                    }
                },
            }
            // What they are doing right now.
            let doing: Vec<Agent> = Agent::ALL.into_iter().filter(|a| s.busy(*a) && !s.todos[a.i()].is_empty()).collect();
            if !doing.is_empty() {
                heading(ui, "In progress");
                for a in doing {
                    let l = &s.todos[a.i()];
                    let done = l.iter().filter(|x| x.1 == "completed").count();
                    ui.label(txt(format!("{} · {done}/{}", a.name(), l.len()), &t, -2.0, t.agent(a)));
                    for (x, st) in l {
                        let g = match st.as_str() {
                            "completed" => ic::CHECK_CIRCLE,
                            "in_progress" => ic::CIRCLE_HALF,
                            _ => ic::CIRCLE,
                        };
                        ui.add(Label::new(txt(format!("{g}  {x}"), &t, -1.5, if st == "completed" { t.muted } else { t.text })).wrap());
                    }
                }
            }
            // Who is here.
            let team: Vec<Agent> = s.cfg.target.agents();
            heading(ui, &format!("Team — {}", team.len()));
            for a in &team {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(30.0, 30.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 14.0, t.tint(t.agent(*a), 0.25));
                    ui.painter().text(r.center(), Align2::CENTER_CENTER, initials(a.name()), t.b(-3.0), t.agent(*a));
                    let busy = s.busy(*a);
                    let offline = !e.account[a.i()].error.is_empty();
                    let p = r.right_bottom() - vec2(4.0, 4.0);
                    ui.painter().circle_filled(p, 5.5, t.panel);
                    if busy {
                        dot(ui, &t, p, t.agent(*a), true);
                    } else {
                        ui.painter().circle_filled(p, 3.8, if offline { t.muted } else { t.good });
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(txt(a.name(), &t, -1.0, if offline { t.muted } else { t.text }));
                        let what = if busy {
                            "replying…".to_string()
                        } else if offline {
                            "offline".to_string()
                        } else {
                            let m = &s.cfg.of(*a).model;
                            if m.is_empty() { "ready".into() } else { m.clone() }
                        };
                        ui.label(txt(what, &t, -3.0, t.muted));
                    });
                });
            }
            // What they made.
            if !s.work.artifacts.is_empty() {
                heading(ui, "Artifacts");
                for a in s.work.artifacts.iter().rev().take(12) {
                    let g = match a.kind.as_str() {
                        "mermaid" | "diagram" => ic::FLOW_ARROW,
                        "png" | "jpeg" | "svg" => ic::IMAGE,
                        _ => ic::FILE_TEXT,
                    };
                    let r = ui.add(Label::new(txt(format!("{g}  {}", a.title), &t, -1.5, t.text)).truncate().sense(Sense::click()));
                    if r.on_hover_text(a.author.map_or("You", Agent::name)).clicked() {
                        open_file = Some(a.path());
                    }
                }
            }
        });
        if let Some(b) = approve {
            e.approve_plan(si, b);
        }
        if start_plan {
            let team = e.team();
            let s = &mut e.sessions[si];
            s.cfg.flow = Flow::Plan;
            if !team.is_empty() {
                s.cfg.target = Target::of(&team);
            }
            let id = s.id.clone();
            e.mark(&id);
            self.chat.focus = true;
            e.toast("Plan together is on. Say what you want to build.", false);
        }
        if let Some(p) = open_file {
            let _ = open::that(p);
        }
    }
}
