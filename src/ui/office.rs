//! Playable view of the current chat. Only explicit sends reach the agent engine.
use super::*;
use crate::engine::{Session, State};
use crate::work::TaskState;
use std::collections::HashSet;

mod studio;
mod play;
pub(super) use play::Action;

#[derive(Default)]
pub(super) struct Office {
    pub open: bool,
    studio: studio::Studio,
    play: play::Play,
    seen: HashSet<String>,
    offer: Option<f64>,
    chosen: Option<Agent>,
    revision: Option<(u64, usize)>,
    last: [Option<usize>; N],
    tools: Vec<(Agent, usize)>,
    recent: Vec<usize>,
}

#[derive(PartialEq, Clone, Copy)]
enum Mode {
    Idle,
    Busy,
    Waiting,
    Attention,
}

impl Office {
    pub fn shutdown(&mut self) {
        self.studio.shutdown();
    }
    pub fn hide(&mut self) {
        self.studio = studio::Studio::default();
    }
    pub fn switch(&mut self) {
        self.hide();
        self.open = false;
        self.chosen = None;
        self.revision = None;
        self.play = play::Play::default();
        self.offer = None;
    }
    pub fn toggle(&mut self, id: &str) {
        self.open = !self.open;
        self.offer = None;
        self.seen.insert(id.into());
    }
    pub fn invitation(&mut self, ui: &Ui, t: &Theme, s: &Session, set: &mut Settings) {
        if !set.offer_office || !s.any_busy() || !s.approvals.is_empty() || project::waiting(s) != (0, false) {
            self.offer = None;
            return;
        }
        let now = ui.input(|i| i.time);
        if !self.seen.contains(&s.id) {
            self.seen.insert(s.id.clone());
            self.offer = Some(now + 12.);
        }
        let Some(end) = self.offer else { return };
        if end <= now {
            self.offer = None;
            return;
        }
        ui.ctx().request_repaint_after_secs((end - now) as f32);
        let top = ui.available_rect_before_wrap().right_top() + vec2(-12., 12.);
        let width = (ui.max_rect().width() - 56.).clamp(216., 290.);
        Area::new(Id::unique("office-invite")).order(Order::Foreground).pivot(Align2::RIGHT_TOP).fixed_pos(top).show(ui.ctx(), |ui| {
            Frame::popup(ui.style()).fill(t.raised).inner_margin(16).corner_radius(t.r()).show(ui, |ui| {
                ui.set_width(width);
                ui.label(strong("Want to watch your team work?", t, 1.));
                ui.add_space(3.);
                ui.label(txt("Watch agents share an office, visit teammates and take breaks.", t, -0.5, t.muted));
                ui.add_space(7.);
                ui.horizontal_wrapped(|ui| {
                    if primary(ui, t, "Watch live").clicked() {
                        self.toggle(&s.id);
                    }
                    if plain(ui, t, "Not now").clicked() {
                        self.offer = None;
                    }
                });
                ui.add_space(3.);
                if ui.link(txt("Don’t ask again", t, -1., t.muted)).clicked() {
                    set.offer_office = false;
                    set.save();
                    self.offer = None;
                }
            });
        });
    }

    // Rebuild the index only on structural changes. Read streaming state in place.
    fn index(&mut self, s: &Session) {
        let key = Some((s.grouping_revision, s.items.len()));
        if self.revision == key {
            return;
        }
        self.revision = key;
        self.last.fill(None);
        self.recent.clear();
        self.tools.clear();
        let mut counts = [0; N];
        for (n, it) in s.items.iter().enumerate().rev() {
            let Some(a) = it.author.agent() else { continue };
            self.last[a.i()].get_or_insert(n);
            if matches!(it.body, Body::Tool { state: ToolState::Running, .. }) {
                self.tools.push((a, n));
            }
            if !matches!(it.body, Body::Thinking { .. }) && counts[a.i()] < 5 {
                self.recent.push(n);
                counts[a.i()] += 1;
            }
        }
    }
    pub(super) fn roster(&self, s: &Session) -> Vec<Agent> {
        let mut here = [false; N];
        for a in Agent::ALL {
            here[a.i()] = self.play.invited(a) || s.cfg.target.includes(a) || s.busy(a) || self.last[a.i()].is_some();
        }
        for r in &s.run {
            if let Some(a) = r.asking {
                here[a.i()] = true;
            }
        }
        for &(at, from, to) in &s.handoffs {
            if at.elapsed().as_secs() < 12 {
                here[from.i()] = true;
                here[to.i()] = true;
            }
        }
        for p in &s.approvals {
            here[p.agent.i()] = true;
        }
        if let Some(f) = &s.flow {
            for a in &f.team {
                here[a.i()] = true;
            }
        }
        for p in s.work.active.iter().chain(&s.work.queue) {
            for a in p.outgoing.target.agents() {
                here[a.i()] = true;
            }
        }
        for task in &s.work.tasks {
            here[task.from.i()] = true;
            here[task.to.i()] = true;
        }
        Agent::ALL.into_iter().filter(|a| here[a.i()]).collect()
    }
    fn activity(&self, s: &Session, a: Agent) -> (Mode, String) {
        let r = &s.run[a.i()];
        if let Some(p) = s.approvals.iter().find(|p| p.agent == a) {
            return (Mode::Attention, if p.questions.is_empty() { "Needs approval" } else { "Needs an answer" }.into());
        }
        if let Some(other) = r.asking {
            return (Mode::Waiting, format!("Waiting for {}", other.name()));
        }
        let task = s.work.tasks.iter().rev().find(|x| x.to == a && !x.state.settled());
        if r.state == State::Idle {
            if let Some(task) = task {
                return (Mode::Waiting, format!("{} · {}", task.state.label(), util::one_line(&task.title, 60)));
            }
            if s.work.queue.iter().any(|q| q.outgoing.target.includes(a)) {
                return (Mode::Waiting, "Queued".into());
            }
            return (Mode::Idle, "Idle".into());
        }
        if r.state == State::Starting {
            return (Mode::Busy, "Starting".into());
        }
        for &(_, n) in self.tools.iter().filter(|(owner, _)| *owner == a) {
            let it = &s.items[n];
            if it.turn == r.turn_no
                && let Body::Tool { name, title, state: ToolState::Running, .. } = &it.body
            {
                return (Mode::Busy, format!("{}  {}", name, util::one_line(title, 60)));
            }
        }
        let action = if let Some((todo, _)) = s.todos[a.i()].iter().find(|x| x.1 == "in_progress") {
            util::one_line(todo, 80)
        } else if let Some(task) = task.filter(|x| x.state == TaskState::Running) {
            util::one_line(&task.title, 80)
        } else if let Some(it) = self.last[a.i()].map(|i| &s.items[i]).filter(|it| it.turn == r.turn_no && it.live) {
            if matches!(it.body, Body::Thinking { .. }) { "Thinking" } else { "Writing a reply" }.into()
        } else {
            "Working".into()
        };
        (Mode::Busy, action)
    }

    pub fn show(&mut self, ui: &mut Ui, t: &Theme, s: &mut Session, chrome: &str, enabled: &[Agent]) {
        self.index(s);
        self.handle_input(s, enabled);
        let team = self.roster(s);
        let active = team.iter().filter(|a| s.busy(**a)).count();
        if self.chosen.is_some_and(|a| !team.contains(&a)) {
            self.chosen = None;
        }
        let statuses: Vec<_> = team
            .iter()
            .map(|&a| {
                let (mode, label) = self.activity(s, a);
                (a, mode, label)
            })
            .collect();
        Frame::new().inner_margin(Margin::symmetric(14, 9)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(strong("Team office", t, 2.));
                if ui.available_width() > 410. {
                    ui.label(txt(format!("{active} active  ·  {} here", team.len()), t, -1., t.muted));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if plain(ui, t, "Back to chat").clicked() {
                        self.open = false;
                    }
                    if ui.available_width() > 175. && t.anim {
                        if plain(ui, t, "Overview").on_hover_text("Show the entire office").clicked() {
                            self.chosen = None;
                            self.studio.focus("overview");
                        }
                        if plain(ui, t, "Team").on_hover_text("Keep everyone in view").clicked() {
                            self.chosen = None;
                            self.studio.focus("team");
                        }
                    }
                });
            });
            ui.add_space(4.);
            self.controls(ui, t, s, enabled, &team);
            // Leave enough room for the status strip and at least one activity.
            let rows = (team.len() as f32 * 108. / ui.available_width().max(1.)).ceil().clamp(1., 3.);
            let h = (ui.available_height() - 87. - 29. * rows).clamp(156., 600.);
            if !t.anim {
                self.hide();
            }
            ScrollArea::vertical().id_salt(("office", &s.id)).auto_shrink([false, false]).show(ui, |ui| {
                self.studio.render(ui, t, chrome, h, active > 0, &self.play);
                self.studio.configure(s, &self.play);
                if self.studio.due() {
                    self.studio.sync(s, studio::agents(s, &statuses));
                }
                ui.add_space(3.);
                ui.horizontal_wrapped(|ui| {
                    for (a, mode, action) in &statuses {
                        let col = match mode {
                            Mode::Attention => t.warn,
                            Mode::Waiting => t.accent,
                            Mode::Busy => t.good,
                            Mode::Idle => t.muted,
                        };
                        let selected = self.chosen == Some(*a);
                        let name = a.name();
                        let r = &s.run[a.i()];
                        let extra = if !r.subs.is_empty() { format!(" +{}", r.subs.len()) } else { String::new() };
                        let mut label = format!("●  {name}{extra}");
                        if !t.anim || team.len() <= 3 && ui.available_width() > 240. {
                            label.push_str(&format!("  ·  {}", util::one_line(action, 26)));
                        }
                        let info = if let Some(start) = r.started.filter(|_| s.busy(*a)) {
                            let secs = start.elapsed().as_secs();
                            format!("{name}  ·  {}:{:02}\n{action}", secs / 60, secs % 60)
                        } else {
                            format!("{name}  ·  {action}")
                        };
                        let chip = ui.add(Button::new(txt(label, t, -1., col)).selected(selected).sense(Sense::click_and_drag())).on_hover_text(info);
                        chip.dnd_set_drag_payload(*a);
                        if chip.clicked() {
                            self.chosen = (!selected).then_some(*a);
                            self.studio.focus(&self.chosen.map_or("team".into(), |v| v.i().to_string()));
                        }
                    }
                });
                ui.add_space(4.);
                ui.horizontal_wrapped(|ui| {
                    ui.label(strong(self.chosen.map_or("Team activity", Agent::name), t, 0.5));
                    if let Some(a) = self.chosen {
                        let model = &s.run[a.i()].model_live;
                        if !model.is_empty() {
                            ui.label(txt(model, t, -1., t.muted));
                        }
                        if plain(ui, t, "All agents").clicked() {
                            self.chosen = None;
                            self.studio.focus("team");
                        }
                    }
                });
                if let Some(a) = self.chosen {
                    self.monitor(ui, t, s, a, enabled);
                    ui.label(txt(self.activity(s, a).1, t, 0., t.text));
                    for task in s.work.tasks.iter().rev().filter(|x| x.to == a || x.from == a).take(3) {
                        ui.label(txt(
                            format!(
                                "{} → {}   ·   {}   ·   {}",
                                task.from.name(),
                                task.to.name(),
                                task.state.label(),
                                util::one_line(&task.title, 72)
                            ),
                            t,
                            -1.,
                            t.muted,
                        ));
                    }
                }
                let mut count = 0;
                for &n in &self.recent {
                    let it = &s.items[n];
                    let Some(a) = it.author.agent() else { continue };
                    if self.chosen.is_some_and(|x| x != a) {
                        continue;
                    }
                    let desc = match &it.body {
                        Body::Tool { name, title, state, .. } => format!(
                            "{} · {name}  {}",
                            match state {
                                ToolState::Done => "Finished",
                                ToolState::Running => "Running",
                                ToolState::Failed => "Failed",
                            },
                            util::one_line(title, 80)
                        ),
                        Body::Artifact { title, .. } => format!("Published {}", util::one_line(title, 80)),
                        Body::Text { to: Some(target), .. } => format!("Messaged {}", target.label()),
                        Body::Text { .. } => if it.live { "Writing a reply" } else { "Replied in chat" }.into(),
                        Body::Notice { text, .. } => util::one_line(text, 90),
                        Body::Thinking { .. } => continue,
                    };
                    ui.horizontal(|ui| {
                        ui.label(txt(a.name(), t, -1., t.agent(a)));
                        ui.add(Label::new(txt(&desc, t, -1., t.muted)).truncate()).on_hover_text(desc);
                    });
                    count += 1;
                    if count == 5 {
                        break;
                    }
                }
                if count == 0 {
                    ui.label(txt("New activity will appear here.", t, -1., t.muted));
                }
            });
        });
    }
}
