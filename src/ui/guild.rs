//! Project identity and the optional plan panel.
use super::*;

/// Normalize the folder for grouping and filtering chats.
pub(super) fn server_of(cwd: &str) -> String {
    cwd.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

pub(super) fn initials(name: &str) -> String {
    let words: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    match words.as_slice() {
        [] => "?".into(),
        [one] => one.chars().take(2).collect::<String>(),
        [a, b, ..] => format!("{}{}", a.chars().next().unwrap_or(' '), b.chars().next().unwrap_or(' ')),
    }
    .to_uppercase()
}

impl App {
    /// Keep decisions visible above live work and reference material.
    pub(super) fn plan_panel(&mut self, ui: &mut Ui, e: &mut Engine, si: usize) {
        let t = self.t;
        let mut approve = None;
        let mut start_plan = false;
        let mut open_file = None;
        ui.horizontal(|ui| {
            ui.label(strong("Plan", &t, 2.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if icon(ui, &t, ic::X, "Hide the plan").clicked() {
                    e.set.plan_open = false;
                }
            });
        });
        ui.separator();
        ui.add_space(4.0);
        ScrollArea::vertical().id_salt(("plan-panel", &e.sessions[si].id)).auto_shrink([false, false]).show(ui, |ui| {
            let s = &e.sessions[si];
            let (waiting, ready) = project::waiting(s);
            let approved = s.work.artifacts.iter().rev().find(|a| a.title == "Approved plan");
            match s.flow.as_ref().filter(|f| f.kind == Flow::Plan) {
                Some(f) if ready => {
                    ui.label(txt(format!("{}  Ready for approval", ic::CHECK_CIRCLE), &t, -0.5, t.accent));
                    approve = project::draft(ui, &t, &f.plan.draft, &f.plan.tasks);
                    ui.label(txt("Reply in chat to request changes.", &t, -1., t.muted));
                    project::answers(ui, &t, f, waiting);
                }
                Some(f) => {
                    if waiting > 0 {
                        let noun = if waiting == 1 { "question" } else { "questions" };
                        let label = format!("{}  Answer {waiting} {noun} in chat", ic::CHAT_CIRCLE_TEXT);
                        if primary(ui, &t, &label).clicked() {
                            self.chat.jump = true;
                        }
                    } else {
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(14.), Sense::hover());
                            dot(ui, &t, r.center(), t.agent(f.expect), true);
                            ui.label(txt(format!("{} is drafting the plan", f.expect.name()), &t, -0.5, t.text));
                        });
                    }
                    project::answers(ui, &t, f, waiting);
                }
                None => match approved {
                    Some(a) => {
                        ui.label(txt(format!("{}  Approved", ic::CHECK_CIRCLE), &t, -0.5, t.good));
                        self.project.approved_plan(ui, &t, a);
                    }
                    None => {
                        ui.label(strong("Start a shared plan", &t, 0.5));
                        ui.label(txt("Your team will ask questions in chat and draft a plan for you to approve.", &t, -0.5, t.muted));
                        ui.add_space(3.0);
                        start_plan = primary(ui, &t, &format!("{}  Plan together", ic::LIST_CHECKS)).clicked();
                    }
                },
            }
            ui.add_space(10.0);
            for a in Agent::ALL.into_iter().filter(|a| s.busy(*a) && !s.todos[a.i()].is_empty()) {
                let list = &s.todos[a.i()];
                let done = list.iter().filter(|x| x.1 == "completed").count();
                ui.label(txt(format!("{}  ·  {done} of {} complete", a.name(), list.len()), &t, -1.0, t.agent(a)));
                let progress = done as f32 / list.len() as f32;
                let frac = if t.anim { ui.ctx().animate_value_with_time(ui.make_persistent_id(("progress", a.i())), progress, 0.18) } else { progress };
                let (mut track, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.), Sense::hover());
                ui.painter().rect_filled(track, 2., t.line);
                track.set_width(track.width() * frac);
                ui.painter().rect_filled(track, 2., t.agent(a));
                for (x, st) in list {
                    let (g, col) = match st.as_str() {
                        "completed" => (ic::CHECK_CIRCLE, t.muted),
                        "in_progress" => (ic::CIRCLE_HALF, t.text),
                        _ => (ic::CIRCLE, t.muted),
                    };
                    ui.add(Label::new(txt(format!("{g}  {x}"), &t, -1.0, col)).wrap());
                }
                ui.add_space(6.0);
            }
            ui.separator();
            let team = s.cfg.target.agents();
            project::disclosure(ui, &t, "Team", Some(team.len()), true, |ui| {
                for a in &team {
                    ui.horizontal(|ui| {
                        let busy = s.busy(*a);
                        let offline = !e.account[a.i()].error.is_empty();
                        chat::avatar(ui, &t, *a, busy);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add(Label::new(strong(a.name(), &t, -0.5)).truncate());
                            let what = if busy {
                                "Replying…"
                            } else if offline {
                                "Offline"
                            } else {
                                let m = &s.cfg.of(*a).model;
                                if m.is_empty() { "Ready" } else { m.as_str() }
                            };
                            ui.add(Label::new(txt(what, &t, -2.0, t.muted)).truncate()).on_hover_text(what);
                        });
                    });
                }
            });
            if !s.work.artifacts.is_empty() {
                project::disclosure(ui, &t, "Artifacts", Some(s.work.artifacts.len()), true, |ui| {
                    for a in s.work.artifacts.iter().rev() {
                        let g = project::artifact_icon(a);
                        let r = ui.add(Label::new(txt(format!("{g}  {}", a.title), &t, -0.5, t.text)).truncate().sense(Sense::click()));
                        if r.on_hover_text(format!("{} · {}", a.title, a.author.map_or("You", Agent::name))).clicked() {
                            open_file = Some(a.path());
                        }
                    }
                });
            }
        });
        match approve {
            Some(project::PlanAct::Tasks) => { e.approve_plan_tasks(si); }
            Some(project::PlanAct::Approve(build)) => { e.approve_plan(si, build); }
            _ => {}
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
            if super::gallery::supported(&p){super::gallery::request(ui.ctx(),Some(p));}else{let _=open::that(p);}
        }
    }
}
