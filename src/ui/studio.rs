//! Studio is a projection of this chat. It never starts a second model session.
use super::*;
use engine::Session;
use std::collections::HashMap;
mod blender;
mod sessions;
mod bots;

#[derive(Default, Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Tab {
    #[default]
    Live,
    Sessions,
    Bots,
    Workflow,
    Design,
    Plan,
    Blender,
    Terminal,
    Review,
}
const TABS: [Tab; 9] = [
    Tab::Live,
    Tab::Sessions,
    Tab::Bots,
    Tab::Workflow,
    Tab::Design,
    Tab::Plan,
    Tab::Blender,
    Tab::Terminal,
    Tab::Review,
];

#[derive(Default)]
pub(super) struct Studio {
    pub open: bool,
    tab: Tab,
    transition: Option<(Tab, f64)>,
    lead: Option<Agent>,
    helper: Option<String>,
    compare: [Option<String>; 2],
    panels: [project::ProjectPanel; 2],
    feedback: String,
    blender: blender::Preview,
    bots: bots::Panel,
    sessions: sessions::Peers,
}
fn hint(ui: &mut Ui, t: &Theme, s: impl Into<String>) {
    ui.label(txt(s, t, -1., t.muted));
}
fn heading(ui: &mut Ui, t: &Theme, s: &str) {
    ui.label(strong(s, t, 7.));
    ui.add_space(4.);
}
fn stamp(ts: i64) -> String {
    chrono::DateTime::from_timestamp(ts, 0)
        .map(|d| {
            d.with_timezone(&chrono::Local)
                .format("%H:%M:%S")
                .to_string()
        })
        .unwrap_or_default()
}
fn event(it: &Item) -> Option<String> {
    match &it.body {
        Body::Tool {
            name, title, state, ..
        } => Some(format!(
            "{state:?}  ·  {name}  {}",
            util::one_line(title, 110)
        )),
        Body::Notice { text, .. } => Some(util::one_line(text, 110)),
        Body::Artifact { title, .. } => Some(format!("Published  ·  {title}")),
        Body::Text {
            peer: true, text, ..
        } => Some(format!("Handoff  ·  {}", util::one_line(text, 92))),
        Body::Text { .. } => Some(
            if it.author == Author::User {
                "Message sent"
            } else {
                "Message in chat"
            }
            .into(),
        ),
        Body::Thinking { .. } => None,
    }
}
fn agent_label(s: &Session, a: Agent) -> String {
    let r = &s.run[a.i()];
    if s.approvals.iter().any(|p| p.agent == a) {
        return "Needs your approval".into();
    }
    if let Some(other) = r.asking {
        return format!("Waiting for {}", other.name());
    }
    if s.busy(a) {
        if let Some(x) = s.todos[a.i()].iter().find(|x| x.1 == "in_progress") {
            return util::one_line(&x.0, 85);
        }
        if let Some(it) = s.items.iter().rev().take(120).find(|it| {
            it.author == a.author()
                && matches!(
                    it.body,
                    Body::Tool {
                        state: ToolState::Running,
                        ..
                    }
                )
        }) {
            return event(it).unwrap_or_default();
        }
        return "Working".into();
    }
    "Idle".into()
}
fn activity_row(
    ui: &mut Ui,
    t: &Theme,
    selected: bool,
    agent: Agent,
    color: Color32,
    name: &str,
    detail: &str,
) -> bool {
    let (rect, r) = ui.allocate_exact_size(
        vec2(ui.available_width(), t.size * 2. + 27.),
        Sense::click(),
    );
    let h = anim(ui, t, r.id, r.hovered() || r.has_focus() || selected);
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    p.rect_filled(rect, t.r(), t.tint(t.accent, 0.14).gamma_multiply(h));
    let center = rect.left_center() + vec2(25., 0.);
    super::marks::paint(ui, agent, center, 20., color);
    p.text(
        rect.min + vec2(51., 8.),
        Align2::LEFT_TOP,
        name,
        t.b(0.),
        color,
    );
    p.text(
        rect.left_bottom() + vec2(51., -8.),
        Align2::LEFT_BOTTOM,
        detail,
        t.f(-1.),
        t.muted,
    );
    focus_ring(ui, t, &r);
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, format!("{name} · {detail}")));
    r.on_hover_text(detail).clicked()
}
impl Studio {
    pub fn switch(&mut self) {
        *self = Self::default();
        #[cfg(feature = "harness")]
        if util::design_preview()
            && let Some(v) = hook("TANDEM_STUDIO")
        {
            self.open = true;
            self.tab = TABS
                .into_iter()
                .find(|x| format!("{x:?}").eq_ignore_ascii_case(&v))
                .unwrap_or_default();
        }
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        e: &mut Engine,
        i: usize,
        answers: &mut HashMap<String, String>,
    ) {
        let pad = theme::page_margin(ui.available_width());
        Frame::new()
            .inner_margin(Margin::symmetric(pad, 8))
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    for tab in TABS {
                        let active = tab == self.tab;
                        let label = if tab == Tab::Bots { "Grok Bots".into() } else { format!("{tab:?}") };
                        let font = t.b(-1.);
                        let width = ui.painter().layout_no_wrap(label.clone(), font.clone(), t.text).size().x + 20.;
                        let (rect, r) = ui.allocate_exact_size(vec2(width, 32.), Sense::click());
                        let k = anim(ui, t, r.id.with("tab"), active);
                        let h = anim(ui, t, r.id, r.hovered() || r.has_focus());
                        ui.painter().rect_filled(rect, t.r_small(), t.hover().gamma_multiply(h));
                        ui.painter().text(rect.center(), Align2::CENTER_CENTER, &label, font, theme::mix(t.muted,t.text,k.max(h)));
                        if k > 0. {
                            let line = Rect::from_center_size(rect.center_bottom(), vec2((width - 16.) * k, 2.));
                            ui.painter().rect_filled(line, 1., t.accent);
                        }
                        focus_ring(ui, t, &r);
                        r.widget_info(|| WidgetInfo::selected(Role::Button, true, active, &label));
                        if r.clicked() {
                            self.tab = tab;
                        }
                    }
                    let left = ui.available_rect_before_wrap().width();
                    if left > 140. {
                        ui.add_space(left - 130.);
                    }
                    if plain(ui, t, "Back to chat").clicked() {
                        self.open = false;
                    }
                });
                ui.separator();
                let s = &e.sessions[i];
                let key = Id::unique(("studio", &s.id, self.tab));
                ScrollArea::vertical()
                    .id_salt(key)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if t.anim {
                            let now = ui.input(|i| i.time);
                            if self.transition.is_none_or(|(tab, _)| tab != self.tab) {
                                self.transition = Some((self.tab, now));
                            }
                            if let Some((_, start)) = self.transition {
                                let progress = ((now - start) as f32 / t.duration).clamp(0., 1.);
                                if progress < 1. {
                                    ui.multiply_opacity(1. - 0.55 * (1. - progress).powi(3));
                                    ui.ctx().request_repaint();
                                }
                            }
                        }
                        ui.add_space(12.);
                        ui.push_id(key, |ui| {
                            ui.set_width(ui.available_width().min(ui.clip_rect().width()));
                            match self.tab {
                                Tab::Live => self.live(ui, t, &e.sessions[i]),
                                Tab::Bots => self.bots.show(ui, t, e, i),
                                Tab::Sessions => self.sessions.show(ui, t, e, i),
                                Tab::Workflow => self.workflow(ui, t, &e.sessions[i]),
                                Tab::Terminal => self.terminal(ui, t, e, i),
                                Tab::Review => self.review(ui, t, e, i),
                                Tab::Plan => self.plan(ui, t, e, i, answers),
                                Tab::Design => self.design(ui, t, e, i),
                                Tab::Blender => self.blender.show(ui, t, &e.sessions[i]),
                            }
                        });
                    });
            });
    }
    fn live(&mut self, ui: &mut Ui, t: &Theme, s: &Session) {
        heading(ui, t, "Team activity");
        let mut leads = s.cfg.target.agents();
        for a in Agent::ALL {
            if (s.busy(a)
                || !s.run[a.i()].subs.is_empty()
                || s.items
                    .iter()
                    .rev()
                    .take(100)
                    .any(|it| it.author == a.author()))
                && !leads.contains(&a)
            {
                leads.push(a)
            }
        }
        leads.sort_by_key(|a| !s.busy(*a));
        if !self.lead.is_some_and(|a| leads.contains(&a)) {
            self.lead = None;
            self.helper = None;
        }
        let count: usize = leads.iter().map(|a| s.run[a.i()].subs.len()).sum();
        hint(
            ui,
            t,
            format!(
                "{} working   ·   {} active subagents   ·   {} queued",
                leads.iter().filter(|a| s.busy(**a)).count(),
                count,
                s.work.queue.len()
            ),
        );
        ui.add_space(16.);
        let wide = ui.available_width() >= theme::EXPANDED;
        let width = ui.available_width();
        let body = |ui: &mut Ui, this: &mut Self| {
            for &a in &leads {
                let active = this.lead.or(leads.first().copied()) == Some(a);
                let run = &s.run[a.i()];
                if active
                    && this
                        .helper
                        .as_ref()
                        .is_some_and(|h| !run.subs.iter().any(|x| &x.0 == h))
                {
                    this.helper = None;
                }
                if activity_row(
                    ui,
                    t,
                    active && this.helper.is_none(),
                    a,
                    t.agent(a),
                    a.name(),
                    &agent_label(s, a),
                ) {
                    this.lead = Some(a);
                    this.helper = None;
                }
                for (idx, (key, _)) in run.subs.iter().enumerate() {
                    ui.indent((a.i(), key), |ui| {
                        let label = run
                            .helper_labels
                            .get(key)
                            .map(String::as_str)
                            .unwrap_or("Active · no task label reported");
                        if activity_row(
                            ui,
                            t,
                            active && this.helper.as_ref() == Some(key),
                            a,
                            t.agent(a),
                            &format!("{}  /  Subagent {}", a.name(), idx + 1),
                            label,
                        ) {
                            this.lead = Some(a);
                            this.helper = Some(key.clone());
                        }
                    });
                }
            }
        };
        if wide {
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    vec2(width - 324., 0.),
                    Layout::top_down(Align::Min),
                    |ui| {
                        body(ui, self);
                        Self::feed(ui, t, s);
                    },
                );
                ui.add_space(8.);
                ui.vertical(|ui| self.inspector(ui, t, s, &leads));
            });
        } else {
            body(ui, self);
            self.inspector(ui, t, s, &leads);
            Self::feed(ui, t, s);
        }
    }
    fn feed(ui: &mut Ui, t: &Theme, s: &Session) {
        ui.add_space(12.);
        ui.separator();
        ui.add_space(8.);
        ui.label(strong("Recent activity", t, 2.));
        if s.items.is_empty() {
            hint(ui, t, "Send a message below to begin.");
        }
        for (it, msg) in s
            .items
            .iter()
            .rev()
            .filter_map(|it| event(it).map(|m| (it, m)))
            .take(40)
        {
            ui.horizontal(|ui| {
                let a = it.author.agent();
                ui.spacing_mut().item_spacing.x = 12.;
                ui.label(txt(stamp(it.ts), t, -2., t.muted).monospace());
                ui.label(txt(
                    a.map_or(
                        if it.author == Author::User {
                            "You"
                        } else {
                            "Tandem"
                        },
                        Agent::name,
                    ),
                    t,
                    -1.,
                    a.map_or(t.accent, |x| t.agent(x)),
                ));
                ui.add(Label::new(txt(&msg, t, -1., t.text)).truncate())
                    .on_hover_text(&msg);
            });
        }
    }
    fn inspector(&mut self, ui: &mut Ui, t: &Theme, s: &Session, leads: &[Agent]) {
        let Some(a) = self.lead.or(leads.first().copied()) else {
            return;
        };
        let r = &s.run[a.i()];
        card(ui, t, |ui| {
            ui.set_width(ui.available_width());
            ui.label(txt(a.name(), t, 1., t.agent(a)));
            if let Some(item) = s
                .items
                .iter()
                .rev()
                .take(500)
                .find(|x| x.author == a.author() && matches!(x.body, Body::Text { .. }))
                && let Body::Text { text, .. } = &item.body
                && !s.busy(a)
            {
                hint(ui, t, util::one_line(&util::clip(text, 240), 180));
            }
            if let Some(id) = &self.helper {
                ui.label(strong("Subagent", t, 2.));
                hint(
                    ui,
                    t,
                    r.helper_labels
                        .get(id)
                        .map(String::as_str)
                        .unwrap_or("Active · no task label reported"),
                );
                ui.separator();
                hint(ui, t, "Provider ID");
                ui.label(id);
                if plain(ui, t, "Show parent").clicked() {
                    self.helper = None;
                }
                return;
            }
            ui.label(strong(agent_label(s, a), t, 1.));
            if !r.model_live.is_empty() {
                hint(ui, t, &r.model_live);
            }
            if let Some(task) = s
                .work
                .tasks
                .iter()
                .rev()
                .find(|x| x.to == a && !x.state.settled())
            {
                ui.separator();
                ui.label(strong(&task.title, t, 0.));
                hint(ui, t, util::clip(&task.message, 480));
            }
            for (step, state) in &s.todos[a.i()] {
                if state == "in_progress" && s.busy(a) {
                    continue;
                }
                hint(ui, t, format!("{}  ·  {step}", state.replace('_', " ")));
            }
            ui.separator();
            if let Some(it) = s
                .items
                .iter()
                .rev()
                .take(500)
                .find(|x| x.author == a.author() && matches!(x.body, Body::Tool { .. }))
            {
                hint(ui, t, "Latest tool");
                ui.label(event(it).unwrap_or_default());
            }
            hint(ui, t, format!("{} active subagents", r.subs.len()));
            ui.add_space(8.);
            if primary(ui, t, "View terminal").clicked() {
                self.tab = Tab::Terminal;
            }
            if plain(ui, t, "View workflow").clicked() {
                self.tab = Tab::Workflow;
            }
        });
    }
    fn workflow(&mut self, ui: &mut Ui, t: &Theme, s: &Session) {
        heading(ui, t, "Workflow");
        if let Some(f) = &s.flow {
            ui.label(strong(
                format!("{:?}  ·  Step {}  ·  {}", f.kind, f.step, f.expect.name()),
                t,
                1.,
            ));
            hint(ui, t, util::clip(&f.task, 700));
        }
        for (label, list) in [
            ("Active", s.work.active.as_slice()),
            ("Interrupted", s.work.interrupted.as_slice()),
        ] {
            for p in list {
                ui.label(format!(
                    "{label}  ·  {}  ·  {}",
                    p.outgoing.target.label(),
                    util::one_line(&p.outgoing.text, 140)
                ));
            }
        }
        for p in &s.work.queue {
            hint(
                ui,
                t,
                format!(
                    "Queued  ·  {}  ·  {}",
                    p.outgoing.target.label(),
                    util::one_line(&p.outgoing.text, 140)
                ),
            );
        }
        dependency_map(ui, t, s);
        let tasks = &s.work.tasks;
        if tasks.is_empty() {
            hint(
                ui,
                t,
                "Delegated tasks and their dependencies appear here. Use Plan to split a project into tasks.",
            );
            if plain(ui, t, "Open plan").clicked() {
                self.tab = Tab::Plan;
            }
        }
        for task in tasks.iter().rev() {
            let deps = task
                .after
                .iter()
                .map(|id| {
                    tasks
                        .iter()
                        .find(|x| x.id == *id)
                        .map_or(id.as_str(), |x| x.title.as_str())
                })
                .collect::<Vec<_>>();
            ui.push_id(&task.id, |ui| {
                if !deps.is_empty() {
                    hint(ui, t, format!("After  →  {}", deps.join("  +  ")));
                }
                project::disclosure(
                    ui,
                    t,
                    &format!(
                        "{}  →  {}    ·    {}    ·    {}",
                        task.from.name(),
                        task.to.name(),
                        task.title,
                        task.state.label()
                    ),
                    None,
                    !task.state.settled(),
                    |ui| {
                        ui.label(&task.message);
                        if !task.result.is_empty() {
                            ui.label(strong("Result", t, 0.));
                            ui.label(&task.result);
                        }
                        hint(
                            ui,
                            t,
                            format!("{}   ·   {}", task.id, util::ago(task.updated)),
                        );
                    },
                );
            });
        }
        if !s.handoffs.is_empty() {
            ui.separator();
            ui.label(strong("Recent handoffs", t, 1.));
            for (_, a, b, _) in s.handoffs.iter().rev().take(12) {
                ui.label(format!("{}  →  {}", a.name(), b.name()));
            }
        }
    }
    fn plan(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        e: &mut Engine,
        i: usize,
        answers: &mut HashMap<String, String>,
    ) {
        heading(ui, t, "Shared plan");
        let s = &e.sessions[i];
        if let Some(f) = s.flow.as_ref().filter(|f| f.kind == Flow::Plan) {
            if !f.plan.tasks.is_empty() {
                project::disclosure(ui, t, "Dependency map", None, true, |ui| {
                    let data = serde_json::json!({
                        "direction":if ui.available_width()>680.{"LR"}else{"TB"},
                        "nodes": f.plan.tasks.iter().map(|task|serde_json::json!({"id":task.id,"label":format!("{} · {}\n{}",task.id,task.owner.map_or("Team",Agent::name),task.title)})).collect::<Vec<_>>(),
                        "edges":f.plan.tasks.iter().flat_map(|task|task.after.iter().map(move |from|serde_json::json!({"from":from,"to":task.id}))).collect::<Vec<_>>()
                    });
                    if let Some(d) = crate::diagram::Diagram::from_json(&data) {
                        crate::diagram::show(ui, t, &d);
                    }
                });
                project::disclosure(
                    ui,
                    t,
                    "Step details",
                    Some(f.plan.tasks.len()),
                    false,
                    |ui| {
                        for step in &f.plan.tasks {
                            ui.label(strong(format!("{}   {}", step.id, step.title), t, 0.));
                            ui.label(&step.detail);
                            hint(
                                ui,
                                t,
                                format!(
                                    "Owner  ·  {}     Depends on  ·  {}",
                                    step.owner.map_or("Unassigned", Agent::name),
                                    if step.after.is_empty() {
                                        "None".into()
                                    } else {
                                        step.after.join(", ")
                                    }
                                ),
                            );
                        }
                    },
                );
            }
            if f.plan.draft.is_empty() {
                hint(
                    ui,
                    t,
                    format!("{} is coordinating the plan.", f.expect.name()),
                );
            }
            if e.set.plan_open && !e.set.dock_open && !f.plan.draft.is_empty() {
                hint(
                    ui,
                    t,
                    "Review and approve the draft in the open Plan panel.",
                );
                return;
            }
            match project::plan_card(ui, t, s, answers) {
                Some(project::PlanAct::Answer(q, text)) => e.plan_answer(i, &q, &text),
                Some(project::PlanAct::Approve(build)) => e.approve_plan(i, build),
                Some(project::PlanAct::Tasks) => e.approve_plan_tasks(i),
                None => {}
            }
            return;
        }
        if let Some(a) = s
            .work
            .artifacts
            .iter()
            .rev()
            .find(|a| a.title == "Approved plan")
        {
            self.panels[0].approved_plan(ui, t, a);
        }
        hint(
            ui,
            t,
            "Use the composer to plan with your selected team. Review questions, steps and owners before starting work.",
        );
        if s.cfg.flow == Flow::Plan {
            hint(ui, t, "Plan mode is selected.");
        } else if !s.cfg.target.many() {
            hint(
                ui,
                t,
                "Select at least two agents in the composer to plan together.",
            );
        } else if primary(ui, t, "Select plan mode").clicked() {
            let s = &mut e.sessions[i];
            s.cfg.flow = Flow::Plan;

            e.mark(&e.sessions[i].id.clone());
        }
    }
    fn design(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, i: usize) {
        heading(ui, t, "Compare designs");
        let list = &e.sessions[i].work.artifacts;
        if list.is_empty() {
            hint(
                ui,
                t,
                "Ask your team to publish two design options as PNG, SVG or Markdown artifacts. Choose a version here before requesting changes.",
            );
            return;
        }
        let n = if list.len() > 1 { 2 } else { 1 };
        let wide = ui.available_width() >= theme::EXPANDED && n == 2;
        let mut slot = |ui: &mut Ui, j: usize| {
            ui.push_id(j, |ui| {
                let id = &mut self.compare[j];
                let old = id.clone();
                if !list.iter().any(|a| Some(&a.id) == id.as_ref()) {
                    *id = Some(list[list.len() - 1 - j].id.clone());
                }
                ComboBox::from_id_salt("revision")
                    .width(ui.available_width() - 10.)
                    .selected_text(if j == 0 {
                        "Choose design A"
                    } else {
                        "Choose design B"
                    })
                    .show_choices(ui, |ui| {
                        for (k, a) in list.iter().enumerate().rev() {
                            ui.selectable_value(
                                id,
                                Some(a.id.clone()),
                                format!("#{}   {}", k + 1, a.title),
                            );
                        }
                    });
                if let Some(a) = list.iter().find(|a| Some(&a.id) == id.as_ref()) {
                    if *id != old {
                        self.panels[j].load_preview(ui.ctx(), a);
                    }
                    if let Err(err) = self.panels[j].artifact(ui, t, a) {
                        hint(ui, t, err.to_string());
                    }
                    if plain(ui, t, "Reference in draft").clicked() {
                        self.feedback
                            .push_str(&format!("{} (artifact {})\n", a.title, a.id));
                    }
                }
            });
        };
        if wide {
            ui.columns(2, |cols| {
                slot(&mut cols[0], 0);
                slot(&mut cols[1], 1);
            });
        } else {
            for j in 0..n {
                slot(ui, j);
            }
        }
        ui.separator();
        ui.add(
            TextEdit::multiline(&mut self.feedback)
                .desired_width(f32::INFINITY)
                .desired_rows(3)
                .hint_text("What should the team keep or change?"),
        );
        if !self.feedback.trim().is_empty() && primary(ui, t, "Add feedback to composer").clicked()
        {
            let s = &mut e.sessions[i];
            if !s.draft.is_empty() {
                s.draft.push('\n');
            }
            s.draft.push_str(&std::mem::take(&mut self.feedback));
            e.mark(&e.sessions[i].id.clone());
        }
    }
    fn terminal(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, i: usize) {
        heading(ui, t, "Agent terminal");
        hint(
            ui,
            t,
            "Reported commands and output from this chat. Your interactive shell opens separately below.",
        );
        if plain(
            ui,
            t,
            if e.set.term_open {
                "Hide shell"
            } else {
                "Open shell   Ctrl+J"
            },
        )
        .clicked()
        {
            e.set.term_open ^= true;
        }
        let s = &e.sessions[i];
        let mut count = 0;
        for it in s.items.iter().rev() {
            let Body::Tool {
                name,
                title,
                input,
                output,
                state,
                ..
            } = &it.body
            else {
                continue;
            };
            if !is_command(name) {
                continue;
            }
            count += 1;
            ui.push_id(&it.id, |ui| {
                let header = format!(
                    "{}   {}   ·   {state:?}   ·   {}",
                    stamp(it.ts),
                    it.author.agent().map_or("Agent", Agent::name),
                    util::one_line(title, 80)
                );
                project::disclosure(ui, t, &header, None, count == 1, |ui| {
                    ui.monospace(if input.is_empty() { title } else { input });
                    ui.separator();
                    if output.is_empty() {
                        hint(ui, t, "No output reported.");
                    } else {
                        ScrollArea::both()
                            .max_height(320.)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                ui.monospace(output);
                            });
                    }
                });
            });
            if count >= 100 {
                hint(ui, t, "Showing the last 100 commands.");
                break;
            }
        }
        if count == 0 {
            hint(ui, t, "No agent commands reported in this chat.");
        }
    }
    fn review(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, i: usize) {
        heading(ui, t, "Review");
        ui.horizontal_wrapped(|ui| {
            for (k, name) in [
                ("changes", "Open changes"),
                ("project", "Project checks and artifacts"),
            ] {
                if plain(ui, t, name).clicked() {
                    e.set.dock_open = true;
                    e.set.plan_open = false;
                    e.set.dock = k.into();
                }
            }
        });
        let s = &e.sessions[i];
        for c in s.work.checks.iter().rev() {
            let status = c
                .result
                .as_ref()
                .map_or("Running", |r| if r.passed { "Passed" } else { "Failed" });
            ui.push_id(&c.id, |ui| {
                project::disclosure(
                    ui,
                    t,
                    &format!("{status}   ·   {}   ·   {}", c.check.name, c.revision),
                    None,
                    false,
                    |ui| {
                        if let Some(r) = &c.result {
                            hint(
                                ui,
                                t,
                                format!("{} ms    Exit {:?}", r.elapsed_ms, r.exit_code),
                            );
                            ui.monospace(&r.output);
                        }
                    },
                )
            });
        }
        if s.work.checks.is_empty() {
            hint(ui, t, "No project checks recorded.");
        }
        for it in s
            .items
            .iter()
            .rev()
            .filter(|it| it.review.is_some())
            .take(15)
        {
            if let Body::Notice { text, .. } = &it.body {
                ui.label(text);
            }
        }
        for it in s
            .items
            .iter()
            .rev()
            .filter(|x| matches!(&x.body,Body::Tool{diffs,..} if !diffs.is_empty()))
            .take(50)
        {
            if let Body::Tool { diffs, .. } = &it.body {
                for (j, d) in diffs.iter().enumerate() {
                    let (add, del) = d.counts();
                    ui.push_id((&it.id, j), |ui| {
                        project::disclosure(
                            ui,
                            t,
                            &format!("{}    +{add}   -{del}", d.path),
                            None,
                            false,
                            |ui| dock::diff_view(ui, t, &d.diff, &it.id, 320.),
                        )
                    });
                }
            }
        }
    }
}
fn dependency_map(ui: &mut Ui, t: &Theme, s: &Session) {
    use crate::diagram::{Diagram, Edge, Node, NodeShape};
    let mut d = Diagram {
        across: ui.available_width() > 680.,
        ..Default::default()
    };
    let board = s
        .work
        .tasks
        .iter()
        .rev()
        .find_map(|task| task.board.as_deref());
    let tasks: Vec<_> = s
        .work
        .tasks
        .iter()
        .filter(|task| task.board.as_deref() == board)
        .rev()
        .take(50)
        .collect();
    let node = |id: String, label: String| Node {
        id,
        label,
        shape: NodeShape::Round,
        group: None,
    };
    let edge = |from, to| Edge {
        from,
        to,
        label: String::new(),
        arrow: true,
        dashed: false,
    };
    for task in tasks.iter().rev() {
        d.nodes.push(node(
            task.id.clone(),
            format!(
                "{} · {}\n{}",
                task.to.name(),
                task.state.label(),
                util::clip(&task.title, 52)
            ),
        ));
    }
    for (to, task) in tasks.iter().rev().enumerate() {
        for after in &task.after {
            if let Some(from) = d.nodes.iter().position(|n| n.id == *after) {
                d.edges.push(edge(from, to));
            }
        }
    }
    if d.nodes.is_empty() {
        for a in Agent::ALL.into_iter().filter(|a| s.busy(*a)) {
            let parent = d.nodes.len();
            d.nodes.push(node(
                a.name().into(),
                format!("{}\n{}", a.name(), agent_label(s, a)),
            ));
            let r = &s.run[a.i()];
            for (id, _) in &r.subs {
                if d.nodes.len() >= 56 {
                    break;
                }
                d.edges.push(edge(parent, d.nodes.len()));
                d.nodes.push(node(
                    id.clone(),
                    r.helper_labels
                        .get(id)
                        .cloned()
                        .unwrap_or_else(|| "Subagent".into()),
                ));
            }
        }
    }
    if !d.nodes.is_empty() {
        project::disclosure(
            ui,
            t,
            if board.is_some() {
                "Latest plan dependencies"
            } else if tasks.is_empty() {
                "Active team"
            } else {
                "Delegated tasks"
            },
            Some(d.nodes.len()),
            true,
            |ui| crate::diagram::show(ui, t, &d),
        );
    }
}
fn is_command(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "run"
            | "bash"
            | "powershell"
            | "project_terminal"
            | "shell"
            | "terminal"
            | "exec_command"
            | "commandexecution"
    )
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn activity_filters_private_content_and_tracks_tools() {
        let it = Item::new(
            Author::Codex,
            Body::Thinking {
                text: "hidden".into(),
            },
        );
        assert!(event(&it).is_none());
        let tool = Item::new(
            Author::Claude,
            Body::Tool {
                call: "id".into(),
                name: "Run".into(),
                title: "cargo test".into(),
                input: "sensitive".into(),
                output: "large output".into(),
                state: ToolState::Failed,
                diffs: vec![],
            },
        );
        assert_eq!(event(&tool).unwrap(), "Failed  ·  Run  cargo test");
        assert!(is_command("Bash") && is_command("Run") && is_command("project_terminal"));
        assert!(!is_command("Read"));
    }

    #[test]
    fn changing_sessions_clears_studio_selection() {
        let mut studio = Studio {
            open: true,
            lead: Some(Agent::Claude),
            helper: Some("abc".into()),
            feedback: "draft".into(),
            ..Default::default()
        };
        studio.switch();
        assert!(
            !studio.open
                && studio.helper.is_none()
                && studio.lead.is_none()
                && studio.feedback.is_empty()
        );
    }
}
