//! The conversation: transcript, approvals and composer.
use super::dock::diff_view;
use super::md;
use super::theme::{self, Theme, bold, mix};
use super::widgets::*;
use crate::engine::{AGREED, APPROVED, Engine, Outgoing, State, clean_tags};
use crate::model::*;
#[path="chat_layout.rs"]
mod layout;
#[path="assist.rs"]
mod assist;
pub(super) use layout::avatar;
use crate::util;
use crate::work::TaskState;
use egui::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Default)]
pub struct Chat {
    assist: assist::Panel,
    #[cfg(all(test, feature = "harness"))]
    pub(super) test_scroll: Option<(Rect, f32, f32)>,
    activity: super::companions::Activity,
    pub(super) preview_studio: Option<bool>,
    pub(super) studio: super::studio::Studio,
    // Offscreen rows provide scroll estimates. Visible rows always measure at the current width.
    heights: HashMap<String, (f32, u64)>,
    md: HashMap<String, (u32, Arc<Vec<md::Block>>)>,
    open: HashSet<String>,
    epoch: u64,
    session: String,
    restore_offset: Option<f32>,
    save_name: String,
    pub(super) more: More,
    deleting_save: Option<i64>,
    // The talk directory check can create directories. Do it only when the path changes.
    project: (String, Option<String>),
    pub focus: bool,
    pub jump: bool,
    /// Test hook: start at the beginning of the chat.
    pub top: bool,
    /// Harness: open the next question card on this page.
    #[cfg(feature = "harness")]
    pub test_question_page: Option<usize>,
    files: Arc<std::sync::Mutex<(String, Vec<String>)>>,
    pick: usize,
    names: [Vec<ModelInfo>; N],
    team: Vec<Agent>,
    /// Undo waiting for the user to confirm: agent, turn.
    undo: Option<(Agent, u64)>,
    /// A message being edited to send again: its place, and whether to undo what came after.
    editing: Option<(usize, bool)>,
    pub find: Find,
    pins_open: bool,
    model_controls: bool,
    grouped: Option<(u64, usize, Arc<Vec<Group>>)>,
    /// Start an entrance only for newly appended turns, never for each streamed token.
    arriving: Option<(usize, f64)>,
    /// Small pictures of attached images, by path.
    thumbs: HashMap<String, Option<TextureHandle>>,
    /// A chat just made by forking, for the app to open.
    pub opened: Option<String>,
    pending_edit: Option<usize>,
    /// A copy waiting to be discarded, once the user confirms.
    discard: Option<Agent>,
    copy_diffs: HashMap<String, String>,
    /// Copies already asked about, so the question is not repeated every frame.
    asked: HashSet<(String, Agent)>,
    plan_answers: HashMap<String, String>,
    /// Published artifacts, ready to draw.
    arts: HashMap<String, Art>,
    /// Questions waiting last frame, to bring a new one into view.
    asked_before: usize,
    /// Frames spent bringing a found message into view.
    tries: u32,
}

/// The open page of the chat tools menu.
#[derive(Clone, Copy, Default, PartialEq)]
pub(super) enum More {
    #[default]
    List,
    Saves,
    Sessions,
}

#[derive(Default)]
pub struct Find {
    pub open: bool,
    pub focus: bool,
    q: String,
    hits: Vec<usize>,
    cur: usize,
    /// Bring this item into view.
    goto: Option<usize>,
}

enum Act {
    Link(String),
    Toggle(String),
    OpenFile(String),
    Stop(Agent),
    Undo(Agent, u64),
    Pin(String, bool),
    Fork(usize),
    SessionDecision(String, bool),
    Handoff(String),
    Edit(usize),
    /// The first item of the reply, who gave it, and who to ask now.
    Retry(usize, Agent, Agent),
    Plan(super::project::PlanAct),
}

enum Art {
    Diagram(crate::diagram::Diagram),
    Md(Arc<Vec<md::Block>>),
    Image(TextureHandle),
    Text(String),
    Browser,
    Missing,
}

#[derive(Clone, PartialEq, Debug)]
enum Group {
    One(usize),
    Receipt([usize;2]),
    Turn(Agent, Vec<usize>),
}

/// Keep parallel replies together within each exchange. A user correction
/// can begin a new exchange without changing the provider's turn number.
fn groups(items: &[Item]) -> Vec<Group> {
    let mut out: Vec<Group> = vec![];
    let mut at: HashMap<(Agent, u64), usize> = HashMap::new();
    for (i, it) in items.iter().enumerate() {
        let Some(a) = it.author.agent() else {
            at.clear();
            if i>0 && matches!(out.last(),Some(Group::One(_))) && correction_pair(&items[i-1],it) {
                out.pop();
                out.push(Group::Receipt([i-1,i]));
            } else {
                out.push(Group::One(i));
            }
            continue;
        };
        let key=(a,it.turn);
        let index=*at.entry(key).or_insert_with(|| {
            // After a handoff the speaker can continue directly underneath.
            if !matches!(out.last(),Some(Group::Turn(prev,v)) if *prev==a && items[v[0]].turn==it.turn) {
                out.push(Group::Turn(a,vec![]));
            }
            out.len()-1
        });
        if let Group::Turn(_,v)=&mut out[index] {v.push(i);}
        if matches!(&it.body, Body::Text { to: Some(_), .. } | Body::Text { peer: true, .. }) {
            at.clear();
        }
    }
    out
}

fn correction_pair(first:&Item,second:&Item)->bool {
    if first.author!=Author::System || second.author!=Author::System {return false;}
    let (Body::Notice{text:sent,error:false},Body::Notice{text:accepted,error:false})=(&first.body,&second.body) else{return false;};
    if let Some(name)=sent.strip_prefix("Sent the correction to ").and_then(|v|v.strip_suffix("'s current turn.")){
        return accepted.strip_suffix(" accepted the correction.")==Some(name);
    }
    sent=="Waiting for ChatGPT to accept the correction." && accepted=="ChatGPT accepted the correction in its running turn."
}

impl Chat {
    /// Test hooks.
    pub fn test_find(&mut self, q: &str) {
        (self.find.open, self.find.q) = (true, q.into());
    }
    pub fn test_edit(&mut self, n: usize) {
        self.pending_edit = Some(n);
    }
    pub fn reset_heights(&mut self) {
        self.epoch += 1;
    }

    pub fn show(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, id: &str, open_file: &mut Option<String>) {
        let Some(si) = e.idx(id) else { return };
        if !e.sessions[si].loaded {
            if e.sessions[si].loading {
                ui.spinner();
            } else if ui.button("Retry loading chat").clicked() {
                e.request_chat(id);
            }
            return;
        }
        if self.session != id {
            self.session = id.into();
            self.activity = Default::default();
            self.studio.switch();
            if self.heights.len() > 32_000 { self.heights.clear(); }
            self.grouped = None;
            self.arriving = None;
            #[cfg(feature = "harness")]
            if super::hook("TANDEM_POPUP").is_some() {
                self.model_controls = true;
            }
            self.undo = None;
            self.editing = None;
            self.discard = None;
            self.asked_before = 0;
            self.find.goto = None;
            self.find.hits.clear();
            self.tries = 0;
            self.md.clear();
            self.arts.clear();
            self.thumbs.clear();
            self.focus = true;
            let view = e.set.reading.get(id);
            self.restore_offset = view.and_then(|v| v.offset);
            self.open = view.map(|v| v.expanded.clone()).unwrap_or_default();
            self.pins_open = view.is_some_and(|v| v.pins_open);
            self.save_name.clear();
            self.deleting_save = None;
            self.jump = self.restore_offset.is_none();
            self.index(&e.sessions[si].cwd);
        }
        if let Some(open)=self.preview_studio.take(){self.studio.open=open;}
        e.sessions[si].unread = false;
        let cwd = &e.sessions[si].cwd;
        if self.project.0 != *cwd {
            self.project = (cwd.clone(), (!util::is_talk_dir(cwd)).then(|| util::base_name(cwd)));
        }
        self.team = e.team();
        self.masthead(ui, t, e, si);
        self.assist.show(ui.ctx(),t,e,si);
        if let Some(path)=self.assist.take_file(){*open_file=Some(path);self.assist.open=false;}
        if self.opened.is_some() { return; }
        let inset = if t.compact { 8 } else { theme::page_margin(ui.available_width()) };
        let room = ui.available_height();
        Panel::bottom("composer")
            .show_separator_line(false)
            .frame(Frame::new().fill(if t.halo { Color32::TRANSPARENT } else { t.bg }).inner_margin(Margin { left: inset, right: inset, top: 4, bottom: inset }))
            .show(ui, |ui| self.composer(ui, t, e, si, room));
        if self.find.open {
            self.studio.open = false;
        }
        if self.studio.open {
            self.studio.show(ui, t, e, si, &mut self.plan_answers);
            return;
        }
        self.find_bar(ui, t, e, si);
        self.pins_bar(ui, t, e, si);
        self.transcript(ui, t, e, si, open_file);
        self.confirm_undo(ui, t, e, si);
    }

    fn transcript(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, open_file: &mut Option<String>) {
        let mut acts: Vec<Act> = self.pending_edit.take().map(Act::Edit).into_iter().collect();
        let (think, expand, compact, cw) = (e.set.show_thinking, e.set.expand_tools, e.set.compact_tools, t.chat_width);
        for a in Agent::ALL {
            if self.names[a.i()].len() != e.models[a.i()].len() {
                self.names[a.i()] = e.models[a.i()].clone();
            }
        }
        let s = &e.sessions[si];
        let size = s.items.len();
        if !self.grouped.as_ref().is_some_and(|(rev, len, _)| (*rev, *len) == (s.grouping_revision, size)) {
            if t.anim && let Some((_, old, _)) = &self.grouped && *old < size {
                self.arriving = Some((*old, ui.input(|i| i.time)));
            }
            self.grouped = Some((s.grouping_revision, size, Arc::new(groups(&s.items))));
        }
        let plan_panel = e.set.plan_open && !e.set.dock_open;
        let plan_in_chat = !plan_panel || super::project::waiting(s).0 > 0;
        if size == 0 && !s.any_busy() && s.flow.is_none() && s.work.session_proposals.is_empty() {
            if let Some(start) = self.welcome(ui, t, s) {
                e.sessions[si].draft = start.into();
                self.focus = true;
            }
            return;
        }
        let gs = self.grouped.as_ref().unwrap().2.clone();
        let mut latest=[None;N];
        for group in gs.iter().rev() {
            if let Group::Turn(a,v)=group { latest[a.i()].get_or_insert(v[0]); }
        }
        let arrival = self.arriving.and_then(|(index, start)| {
            let progress = ((ui.input(|i| i.time) - start) / f64::from(t.duration * 1.9)).clamp(0., 1.) as f32;
            (t.anim && progress < 1.).then_some((index, super::motion::ease(progress)))
        });
        if arrival.is_none() {
            self.arriving = None;
        }
        let salt = ("chat", &s.id);
        let jump = !self.top && std::mem::take(&mut self.jump);
        let mut area = ScrollArea::vertical().id_salt(salt).auto_shrink([false, false]).stick_to_bottom(jump || !self.find.open);
        if self.top {
            area = area.vertical_scroll_offset(0.0);
        } else if let Some(y) = self.restore_offset.take().filter(|_| !jump) {
            area = area.vertical_scroll_offset(y).stick_to_bottom(false);
        } else if jump {
            // Fresh state starts pinned to the measured end and drops any old scroll
            // momentum. An oversized offset rubber-bands and corrupts row measurements.
            scroll_area::State::default().store(ui.ctx(), ui.make_persistent_id(IdSalt::new(salt)));
            ui.ctx().request_discard("Lay out the transcript at its measured bottom");
        }
        // Centre on the space the message box uses. The scroll area gets a little narrower
        // when its bar appears, which would push the conversation sideways.
        let outer = ui.available_width();
        let mut correction = 0.;
        let scrolled = area.show(ui, |ui| {
            let full = ui.available_width();
            let w = (outer - if outer < 580.0 { 24.0 } else { 44.0 }).min(cw).max(1.);
            let gutter = ((outer - w) / 2.0).max(0.0);
            ui.add_space(theme::snap(t.gap * 2.5));
            let mut skipped = 0.;
            let spacing = ui.spacing().item_spacing.y;
            let viewport = ui.clip_rect().expand(400.).y_range();
            for g in gs.iter() {
                let idx: &[usize] = match g {
                    Group::One(i) => std::slice::from_ref(i),
                    Group::Receipt(pair) => pair,
                    Group::Turn(_, v) => v,
                };
                let key = &s.items[idx[0]].id;
                let live = idx.iter().any(|i| s.items[*i].live) || idx.last().is_some_and(|l| *l + 1 >= s.items.len());
                let target = self.find.goto.is_some_and(|g| idx.contains(&g));
                let found = self.find.open && self.find.hits.get(self.find.cur).is_some_and(|h| idx.contains(h));
                let rev = idx.iter().map(|i| s.items[*i].rev as u64 + 1).sum::<u64>() + (self.epoch << 32);
                let top = ui.cursor().top() + skipped;
                let cached = self.heights.get(key).copied();
                // A cold chat has no measured heights. Reserve space for unseen
                // groups, then measure them just before they scroll into view.
                let lazy = gs.len() > 128;
                let estimate = cached.map_or(match g {
                    Group::Turn(..) => 160.,
                    Group::One(_) => 72.,
                    Group::Receipt(_) => 32.,
                }, |(h, _)| h);
                let above = top + estimate <= ui.clip_rect().top();
                if !live && !target && (lazy || cached.is_some_and(|(_, hr)| hr == rev))
                    && !viewport.intersects(Rangef::new(top, top + estimate))
                {
                    skipped += estimate + spacing;
                    continue;
                }
                // The final group is always live, so it also flushes the last gap.
                if skipped > 0. {
                    ui.allocate_space(vec2(full, skipped - spacing));
                    skipped = 0.;
                }
                let r = ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(gutter);
                    ui.push_id(key, |ui| ui.vertical(|ui| {
                        ui.set_width(w);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        let from = super::motion::mark(ui);
                        let mut lift = 0.;
                        if let Some((first, k)) = arrival && idx[0] >= first && top <= ui.clip_rect().bottom() {
                            ui.multiply_opacity(k);
                            lift = 16. * (1. - k);
                            ui.ctx().request_repaint();
                        }
                        match g {
                            Group::One(i) => self.user(ui, t, s, *i, &mut acts),
                            Group::Receipt([first,last]) => {
                                if let (Body::Notice{text:sent,..},Body::Notice{text:accepted,..})=(&s.items[*first].body,&s.items[*last].body){
                                    ui.spacing_mut().interact_size.y = t.size + 2.;
                                    ui.horizontal(|ui| ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        ui.label(txt(format!("{}  {accepted}", ic::CHECK), t, -2., t.muted)).on_hover_text(sent);
                                    }));
                                }
                            }
                            Group::Turn(a, v) => self.turn(ui, t, s, *a, v, latest[a.i()]==Some(v[0]), think, expand, compact, &mut acts),
                        }
                        let receipt=matches!(g,Group::One(i) if s.items[*i].author==Author::User && s.items.get(*i+1).is_some_and(|it|it.author==Author::System));
                        if !receipt {
                            let notice = matches!(g, Group::Receipt(_))
                                || matches!(g, Group::One(i) if s.items[*i].author == Author::System);
                            ui.add_space(if notice { t.gap } else { theme::snap(t.gap * 2.5) });
                        }
                        super::motion::shift(ui, from, vec2(0., lift));
                    }));
                });
                let actual = r.response.rect.height();
                if lazy && above && !jump && !self.top && self.find.goto.is_none() {
                    correction += actual - estimate;
                }
                self.heights.insert(key.clone(), (actual, rev));
                if found {
                    let l = r.response.rect.left() + gutter;
                    let b = Rect::from_x_y_ranges(l - 8.0..=l + w + 8.0, r.response.rect.y_range()).expand2(vec2(0.0, 4.0));
                    ui.painter().rect_stroke(b, t.r(), Stroke::new(1.5, t.accent.gamma_multiply(0.8)), StrokeKind::Outside);
                }
                // The first pass only measures, so nothing is where it will be yet.
                // Heights above it settle as they are drawn, so keep at it until it is in view.
                if target && r.response.rect.height() > 0.0 && !ui.is_sizing_pass() {
                    self.jump = false;
                    self.tries += 1;
                    if ui.clip_rect().contains(r.response.rect.center()) || self.tries > 60 {
                        self.find.goto = None;
                        self.tries = 0;
                    } else {
                        ui.scroll_to_rect(r.response.rect, Some(Align::Center));
                    }
                    ui.ctx().request_repaint();
                }
            }
            // Keep the visible message stationary as estimates above it settle.
            if correction.abs() > 0.5 {
                ui.scroll_with_delta_animation(vec2(0., -correction), egui::style::ScrollAnimation::none());
                ui.ctx().request_discard("Anchor newly measured transcript rows");
            }
            // Work that has not produced anything yet.
            for a in Agent::ALL {
                let r = &s.run[a.i()];
                if r.state == State::Idle || s.items.iter().rev().any(|x| x.author == a.author() && x.turn == r.turn_no()) {
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.add_space(gutter);
                    self.header(ui, t, s, a, true);
                    if icon(ui, t, ic::STOP, &format!("Stop {}", a.name())).clicked() {
                        acts.push(Act::Stop(a));
                    }
                });
                ui.add_space(8.0);
            }
            // Pending questions belong in chat. Once the inspector shows the draft,
            // keep just one set of approval buttons on screen.
            if plan_in_chat && s.flow.as_ref().is_some_and(|f| f.kind == Flow::Plan) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(gutter);
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        if let Some(a) = super::project::plan_card(ui, t, s, &mut self.plan_answers) {
                            acts.push(Act::Plan(a));
                        }
                    });
                });
            } else {
                self.plan_answers.clear();
            }
            for p in &s.work.session_proposals {
                ui.push_id(&p.id, |ui| ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x=0.;
                    ui.add_space(gutter);
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        Frame::new().fill(t.panel).corner_radius(t.r()).inner_margin(12.).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.label(txt(format!("{} suggests a new session",p.agent.name()),t,-1.,t.agent(p.agent)));
                            ui.add(Label::new(strong(&p.title,t,1.)).wrap());
                            ui.add(Label::new(&p.task).wrap().selectable(true));
                            ui.label(txt(format!("{}  ·  {}  ·  {}", util::base_name(&p.project), perm_label(p.agent,&s.cfg.of(p.agent).perm),
                                if s.cfg.separate { "New working copy" } else { "Shared project files" }),t,-1.,t.muted));
                            ui.horizontal_wrapped(|ui| {
                                ui.spacing_mut().item_spacing.x=8.;
                                if primary(ui,t,"Approve and start").clicked() { acts.push(Act::SessionDecision(p.id.clone(),true)); }
                                if plain(ui,t,"Send to existing chat…").clicked(){acts.push(Act::Handoff(p.task.clone()));}
                                if plain(ui,t,"Dismiss").clicked() { acts.push(Act::SessionDecision(p.id.clone(),false)); }
                            });
                        });
                    });
                }));
            }
            ui.add_space(8.0);
        });
        #[cfg(all(test, feature = "harness"))]
        {
            self.test_scroll = Some((scrolled.inner_rect, scrolled.content_size.y, scrolled.state.unclamped_offset().y));
        }
        if !self.find.open && !self.top {
            let offset = scrolled.state.clamped_offset().y;
            let remaining = scrolled.content_size.y - scrolled.inner_rect.height() - offset;
            let view = e.set.reading.entry(s.id.clone()).or_default();
            view.offset = (remaining > 3.).then_some(offset);
            view.pins_open = self.pins_open;
        }
        self.latest(ui, t, scrolled);
        for a in acts {
            match a {
                Act::Toggle(id) => {
                    if !self.open.remove(&id) {
                        self.open.insert(id);
                    }
                    e.set.reading.entry(self.session.clone()).or_default().expanded.clone_from(&self.open);
                    // Clicked rows are visible and measured again next frame.
                    ui.ctx().request_repaint();
                }
                Act::OpenFile(p) => *open_file = Some(p),
                Act::Undo(a, turn) => self.undo = Some((a, turn)),
                Act::Pin(item, on) => {
                    let id = e.sessions[si].id.clone();
                    e.pin(&id, &item, on);
                    self.epoch += 1;
                }
                Act::Handoff(text)=>self.assist.prepare_handoff(&self.session,&text),
                Act::SessionDecision(id,start) => match e.decide_session(si,&id,start) {
                    Ok(Some(child)) => self.opened=Some(child),
                    Ok(None) => (),
                    Err(error) => e.toast(error,true),
                },
                Act::Fork(n) => {
                    let id = e.sessions[si].id.clone();
                    self.opened = e.fork(&id, n);
                }
                Act::Edit(n) => {
                    let s = &mut e.sessions[si];
                    if let Body::Text { text, files, to, .. } = &s.items[n].body {
                        s.draft = text.clone();
                        s.attach = files.clone();
                        if let Some(to) = to {
                            s.cfg.target = *to;
                        }
                        let after = s.checkpoints.iter().any(|c| !c.undone && !c.files.is_empty() && s.items.iter().skip(n + 1).any(|x| x.author == c.agent.author() && x.turn == c.turn));
                        self.editing = Some((n, after));
                        self.focus = true;
                    }
                }
                Act::Retry(first, a, to) => {
                    let id = e.sessions[si].id.clone();
                    e.retry(&id, first, a, to);
                    self.jump = true;
                }
                Act::Stop(a) => {
                    let id = e.sessions[si].id.clone();
                    e.stop_agent(&id, a);
                }
                Act::Plan(super::project::PlanAct::Answer(q, text)) => e.plan_answer(si, &q, &text),
                Act::Plan(super::project::PlanAct::Approve(build)) => e.approve_plan(si, build),
                Act::Plan(super::project::PlanAct::Tasks) => e.approve_plan_tasks(si),
                Act::Link(l) => {
                    let local = l.starts_with("file:///") || !l.contains("://") && !l.starts_with("mailto:");
                    if local {
                        *open_file = Some(l.split('#').next().unwrap_or(&l).to_string());
                    } else if l.starts_with("http://") || l.starts_with("https://") {
                        e.show = Some("browser".into());
                        if let Ok(b) = e.open_browser() {
                            b.send(crate::browser::Cmd::Open(l));
                        }
                    }
                }
            }
        }
    }

    fn confirm_undo(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let Some((a, turn)) = self.undo else { return };
        let s = &e.sessions[si];
        let Some(c) = s.checkpoints.iter().find(|c| c.agent == a && c.turn == turn).cloned() else {
            self.undo = None;
            return;
        };
        let (id, busy) = (s.id.clone(), s.busy(a));
        let mut go = false;
        let m = Modal::new(Id::unique("undo-turn")).frame(Frame::window(&ui.ctx().global_style())).show(ui.ctx(), |ui| dialog_body(ui, 440., |ui| {
            ui.label(strong(format!("Undo {}'s changes?", a.name()), t, 2.0));
            ui.add(Label::new(txt("These go back to how they were before that turn. A file someone changed again since is left as it is.", t, -0.5, t.muted)).wrap());
            ui.add_space(4.0);
            ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                for f in &c.files {
                    ui.label(RichText::new(f).font(t.mono()).color(t.text));
                }
            });
            if busy {
                ui.label(txt(format!("Stop {} first.", a.name()), t, -0.5, t.warn));
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(!busy, |ui| go = danger(ui, t, "Undo").clicked());
                if plain(ui, t, "Cancel").clicked() {
                    self.undo = None;
                }
            });
        }));
        if go {
            e.undo(&id, a, turn);
            self.undo = None;
            self.epoch += 1;
        }
        if m.should_close() {
            self.undo = None;
        }
    }

    /// A small picture of an image file, made once.
    fn thumb(&mut self, ctx: &Context, path: &str) -> Option<TextureHandle> {
        if !crate::engine::is_image(path) {
            return None;
        }
        self.thumbs
            .entry(path.to_string())
            .or_insert_with(|| {
                let b = std::fs::read(path).ok().filter(|b| b.len() < 30_000_000)?;
                let img = image::load_from_memory(&b).ok()?.thumbnail(320, 192).to_rgba8();
                let c = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                Some(ctx.load_texture(format!("thumb {path}"), c, TextureOptions::LINEAR))
            })
            .clone()
    }

    fn find_bar(&mut self, ui: &mut Ui, t: &Theme, e: &Engine, si: usize) {
        if !self.find.open {
            return;
        }
        let s = &e.sessions[si];
        let q = self.find.q.to_lowercase();
        let think = e.set.show_thinking;
        let hits: Vec<usize> = if q.trim().is_empty() {
            vec![]
        } else {
            s.items
                .iter()
                .enumerate()
                .filter(|(_, it)| match &it.body {
                    Body::Text { text, .. } | Body::Notice { text, .. } => text.to_lowercase().contains(&q),
                    Body::Thinking { text } => think && text.to_lowercase().contains(&q),
                    Body::Tool { name, title, .. } | Body::Artifact { kind: name, title, .. } => name.to_lowercase().contains(&q) || title.to_lowercase().contains(&q),
                })
                .map(|x| x.0)
                .collect()
        };
        let changed = hits != self.find.hits;
        self.find.hits = hits;
        if changed {
            // The newest match first: that is usually what is being looked for.
            self.find.cur = self.find.hits.len().saturating_sub(1);
            self.find.goto = self.find.hits.last().copied();
        }
        let n = self.find.hits.len();
        Panel::top("find").show_separator_line(false).frame(Frame::new().fill(t.bg).inner_margin(Margin { left: 20, right: 20, top: 8, bottom: 4 })).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.label(txt(ic::MAGNIFYING_GLASS, t, 0.0, t.muted));
                let width = (ui.available_width() - 215.0).clamp(68.0, 340.0);
                let r = ui.add(TextEdit::singleline(&mut self.find.q).align(egui::Align2::LEFT_CENTER).id(Id::unique("find-in-chat")).hint_text("Find in chat").desired_width(width));
                if std::mem::take(&mut self.find.focus) {
                    r.request_focus();
                }
                let (mut next, mut prev) = (false, false);
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    if ui.input(|i| i.modifiers.shift) { prev = true } else { next = true }
                    r.request_focus();
                }
                let label = if n == 0 { if q.trim().is_empty() { String::new() } else { "No matches".into() } } else { format!("{} of {n}", self.find.cur + 1) };
                ui.label(txt(label, t, -1.5, t.muted));
                prev |= icon(ui, t, ic::CARET_UP, "Previous (Shift+Enter)").clicked();
                next |= icon(ui, t, ic::CARET_DOWN, "Next (Enter)").clicked();
                if n > 0 && (next || prev) {
                    self.find.cur = if next { (self.find.cur + 1) % n } else { (self.find.cur + n - 1) % n };
                    self.find.goto = Some(self.find.hits[self.find.cur]);
                }
                if icon(ui, t, ic::X, "Close (Esc)").clicked() || (r.has_focus() && ui.input(|i| i.key_pressed(Key::Escape))) {
                    self.find = Find::default();
                }
            });
        });
    }

    fn pins_bar(&mut self, ui: &mut Ui, t: &Theme, e: &Engine, si: usize) {
        let s = &e.sessions[si];
        if s.cfg.pinned.is_empty() {
            return;
        }
        let pins: Vec<(usize, &Item)> = s.items.iter().enumerate().filter(|(_, it)| s.cfg.pinned.contains(&it.id)).collect();
        if pins.is_empty() {
            return;
        }
        let mut go = None;
        Panel::top("pins").show_separator_line(false).frame(Frame::new().fill(t.bg).inner_margin(Margin { left: 20, right: 20, top: 4, bottom: 4 })).show(ui, |ui| {
            let r = ui.add(Button::new(txt(format!("{} {} pinned  {}", ic::PUSH_PIN, pins.len(), if self.pins_open { ic::CARET_UP } else { ic::CARET_DOWN }), t, -1.5, t.accent)).fill(Color32::TRANSPARENT));
            if r.on_hover_text("The agents are given these with every message").clicked() {
                self.pins_open ^= true;
            }
            if self.pins_open {
                for (n, it) in &pins {
                    let who = it.author.agent().map_or("You", |a| a.name());
                    let text = if let Body::Text { text, .. } = &it.body { util::one_line(&clean_tags(text), 140) } else { String::new() };
                    let r = ui.add(Label::new(txt(format!("{who}: {text}"), t, -1.5, t.text)).truncate().sense(Sense::click()));
                    if r.on_hover_text("Show it in the chat").clicked() {
                        go = Some(*n);
                    }
                }
            }
        });
        if go.is_some() {
            self.find.goto = go;
        }
    }

    fn blocks(&mut self, it: &Item, text: &str) -> Arc<Vec<md::Block>> {
        match self.md.get(&it.id) {
            Some((r, b)) if *r == it.rev => b.clone(),
            _ => {
                let b = Arc::new(md::parse(&clean_tags(text)));
                self.md.insert(it.id.clone(), (it.rev, b.clone()));
                b
            }
        }
    }

    fn user(&mut self, ui: &mut Ui, t: &Theme, s: &crate::engine::Session, n: usize, acts: &mut Vec<Act>) {
        let (it, cwd) = (&s.items[n], &s.cwd);
        if let (Some(bot), Body::Notice {text,..})=(&it.bot,&it.body) {
            let (label,color)=match bot.status.as_str(){
                "done"=>("Completed",t.good),"failed"=>("Failed",t.bad),_=>("Working",t.accent)
            };
            ui.push_id(&it.id,|ui|{
                ui.horizontal_wrapped(|ui|{
                    let (r,_)=ui.allocate_exact_size(vec2(23.,23.),Sense::hover());
                    super::marks::paint(ui,Agent::Grok,r.center(),21.,t.grok);
                    ui.label(strong(&bot.name,t,1.));
                    ui.label(txt("Grok Bot",t,-1.,t.muted));
                    ui.label(txt(label,t,-1.,color));
                    ui.label(txt(util::ago(it.ts),t,-2.,t.muted));
                    if icon(ui,t,ic::COPY,"Copy reply").clicked(){ui.ctx().copy_text(text.clone())}
                });
                let count=bot.history.len().saturating_sub(usize::from(bot.status=="working"));
                if count>0 {
                    CollapsingHeader::new(txt(format!("Progress · {count}"),t,-1.,t.muted)).id_salt("history").show(ui,|ui|{
                        for (ts,line) in bot.history.iter().take(count){
                            ui.label(txt(format!("{}   {line}",util::ago(*ts)),t,-1.,t.muted));
                        }
                    });
                }
                ui.add(Label::new(txt(text,t,0.,if bot.status=="failed"{t.bad}else{t.text})).wrap().selectable(true));
                for (id,title,kind) in &bot.artifacts{self.artifact(ui,t,id,title,kind);}
                for warning in &bot.warnings{ui.colored_label(t.bad,warning);}
                ui.add_space(8.);
            });
            return
        }
        let pinned = s.cfg.pinned.contains(&it.id);
        match &it.body {
            Body::Text { text, to, files, .. } => {
                let width=ui.available_width();
                let limit=if width<380. {width*0.95} else {width*t.bubble_width};
                let bubble=if files.is_empty() && text.len()<650 {
                    let measured=ui.painter().layout_no_wrap(text.clone(),t.f(0.5),t.text).size().x;
                    (measured+36.).min(limit)
                }else{limit};
                let card = ui.horizontal_top(|ui|{
                    ui.spacing_mut().item_spacing.x=0.;
                    ui.add_space(width-bubble);
                    ui.vertical(|ui|{
                        ui.set_width(bubble);
                        ui.spacing_mut().item_spacing.x=8.;
                        Frame::new()
                    .fill(t.bubble)
                    .stroke(if t.halo {Stroke::NONE} else {Stroke::new(1.,if t.outlined {t.line} else {mix(t.line,t.accent,0.28)})})
                    
                    .corner_radius(if t.outlined {t.r()} else {CornerRadius{se:if t.halo {6} else {4},..CornerRadius::same((t.radius+5.) as u8)}})
                    .inner_margin(Margin { left: 16, right: 16, top: 10, bottom: 12 })
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.add(Label::new(RichText::new(text).color(t.user_text).font(t.f(0.5)).line_height(Some((t.size * 1.5).round()))).wrap().selectable(true));
                        if !files.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                for f in files {
                                    match self.thumb(ui.ctx(), f) {
                                        Some(tex) => {
                                            if ui.add(Image::new(&tex).max_size(vec2(ui.max_rect().width(), 96.0)).corner_radius(t.r_small()).sense(Sense::click())).on_hover_text(util::rel(f, cwd)).clicked() {
                                                super::gallery::request(ui.ctx(),Some(f.into()));
                                            }
                                        }
                                        None if super::gallery::supported(std::path::Path::new(f)) => {
                                            if plain(ui,t,&util::base_name(f)).clicked(){super::gallery::request(ui.ctx(),Some(f.into()));}
                                        }
                                        None => {
                                            ui.label(txt(format!("{} {}", ic::PAPERCLIP, util::rel(f, cwd)), t, -2.0, t.muted));
                                        }
                                    }
                                }
                            });
                        }
                    });
                    });
                });
                // Position and shape already say who wrote it, so the details sit quietly below.
                let more = ui.horizontal(|ui| {
                    ui.spacing_mut().interact_size.y = 24.;
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let hover = ui.rect_contains_pointer(card.response.rect.expand2(vec2(0., 28.)));
                        let more = layout::actions(ui, t, &it.id, hover);
                        ui.label(txt(util::ago(it.ts), t, -2.0, t.muted));
                        if pinned {
                            ui.label(txt(ic::PUSH_PIN, t, -1.0, t.accent)).on_hover_text("Shared with the agents on every message");
                        }
                        let who = to.unwrap_or_default().label();
                        ui.add(Label::new(txt(format!("To {who}"), t, -2., t.muted)).truncate()).on_hover_text(who);
                        more
                    }).inner
                }).inner;
                let mut commands = |ui: &mut Ui| menu_body(ui, 240., |ui| {
                    if menu_item(ui, t, ic::COPY, "Copy message") {
                        ui.ctx().copy_text(text.clone());
                    }
                    if menu_item(ui, t, ic::PENCIL_SIMPLE, "Edit and send again") {
                        acts.push(Act::Edit(n));
                    }
                    if menu_item(ui, t, ic::PUSH_PIN, if pinned { "Unpin" } else { "Pin for the agents" }) {
                        acts.push(Act::Pin(it.id.clone(), !pinned));
                    }
                    if menu_item(ui, t, ic::GIT_BRANCH, "Fork chat from here") {
                        acts.push(Act::Fork(n));
                    }
                });
                Popup::menu(&more).show(&mut commands);
                card.response.container_context_menu(commands);
            }
            Body::Notice { text, error } => self.notice(ui, t, text, *error, false),
            _ => {}
        }
    }

    fn notice(&self, ui: &mut Ui, t: &Theme, text: &str, error: bool, api: bool) {
        let col = if error { t.critical(t.bg) } else { t.muted };
        let source = crate::sounds::source(text).or(api.then_some("API request"));
        let message = if error && let Some(source)=source {format!("{source}  ·  {text}")}else{text.to_owned()};
        ui.horizontal_top(|ui| {
            ui.label(RichText::new(if error { ic::WARNING_CIRCLE } else { ic::INFO }).size(15.0).color(col));
            ui.add(Label::new(txt(message, t, -1.0, col)).wrap().selectable(true));
        });
    }

    fn header(&self, ui: &mut Ui, t: &Theme, s: &crate::engine::Session, a: Agent, live: bool) {
        ui.horizontal(|ui| {
            avatar(ui, t, a, live);
            ui.label(RichText::new(a.name()).font(t.b(0.5)).color(if t.halo { t.text } else { t.agent(a) }));
            if live {
                let run = &s.run[a.i()];
                let w = if let Some(o) = run.asking {
                    format!("waiting for {}", o.name())
                } else if run.state == State::Starting {
                    "starting".into()
                } else {
                    "working".into()
                };
                let secs = run.started.map_or(0, |x| x.elapsed().as_secs());
                let time = if secs >= 60 { format!("{}m {:02}s", secs / 60, secs % 60) } else { format!("{secs}s") };
                let detail = format!("{w} · {time}");
                ui.add(Label::new(txt(&detail, t, -1.5, t.muted)).truncate()).on_hover_text(detail);
                ui.ctx().request_repaint_after_secs(1.0);
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn turn(&mut self, ui: &mut Ui, t: &Theme, s: &crate::engine::Session, a: Agent, v: &[usize], latest: bool, think: bool, expand: bool, compact: bool, acts: &mut Vec<Act>) {
        ui.spacing_mut().item_spacing.y = if t.compact { 4.0 } else { 8.0 };
        let ongoing = s.busy(a) && s.items[v[0]].turn == s.run[a.i()].turn_no();
        let live=ongoing && latest;
        let entry = &s.items[v[0]];
        let hover = ui.response().container_hovered();
        let heading = ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let more = layout::actions(ui, t, &entry.id, hover);
                if live && icon(ui, t, ic::STOP, &format!("Stop {}", a.name())).clicked() {
                    acts.push(Act::Stop(a));
                }
                let turn = entry.turn;
                if let Some(c) = s.checkpoints.iter().find(|c| c.agent == a && c.turn == turn && c.post.is_some() && !c.files.is_empty()).filter(|_| !ongoing) {
                    if c.undone {
                        ui.label(txt(format!("{} Undone", ic::ARROW_COUNTER_CLOCKWISE), t, -2.0, t.muted));
                    } else {
                        let n = c.files.len();
                        let r = ui.add(Button::new(txt(format!("{} Undo", ic::ARROW_COUNTER_CLOCKWISE), t, -2.0, t.muted)).fill(Color32::TRANSPARENT));
                        if r.on_hover_text(format!("Put back the {n} file{} {} changed in this turn", if n == 1 { "" } else { "s" }, a.name())).clicked() {
                            acts.push(Act::Undo(a, turn));
                        }
                    }
                }
                if !live && ui.available_width() > 240.0 {
                    ui.label(txt(util::ago(entry.ts), t, -2.0, t.muted));
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    self.header(ui, t, s, a, live);
                    // Show the actual responding model when available.
                    if ui.available_width() > 60.0 && let Some(m) = v.iter().rev().map(|i| &s.items[*i].model).find(|m| !m.is_empty()) {
                        ui.add(Label::new(txt(model_name(&self.names[a.i()], m), t, -1.5, t.muted)).truncate()).on_hover_text(m);
                    }
                });
                more
            }).inner
        });
        if a == Agent::Local && live {
            if let Some((_, state)) = crate::local::status() {
                ui.label(txt(state, t, -1.5, t.muted));
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(300));
            }
        } else if a.api().is_some() {
            let usage = if live { Some(s.run[a.i()].api_usage) } else { v.iter().rev().find_map(|i| s.items[*i].api_usage) };
            if let Some(u) = usage.filter(|u| u.requests > 0) {
                let mut line = format!("{} · {} tokens · {} cached", u.cost(), util::tokens(u.prompt()+u.output),util::tokens(u.read));
                if u.read > 0 || u.write > 0 { line.push_str(&format!(" · {}",u.savings())); }
                ui.add(Label::new(txt(line,t,-1.5,t.muted)).wrap())
                    .on_hover_text(format!("USD including helpers and tool rounds. ~ marks a standard-rate estimate. Savings include cache write premiums.\n{}",u.detail()));
            }
        }
        let said = v.iter().rev().find(|i| matches!(s.items[**i].body, Body::Text { peer: false, .. })).map(|i| s.items[*i].id.clone());
        let pinned = said.as_ref().is_some_and(|x| s.cfg.pinned.contains(x));
        let mut commands = |ui: &mut Ui| menu_body(ui, 264., |ui| {
            if menu_item(ui, t, ic::COPY, "Copy reply") {
                let full = v.iter().filter_map(|i| match &s.items[*i].body {
                    Body::Text { text, .. } => Some(clean_tags(text)),
                    _ => None,
                }).collect::<Vec<_>>().join("\n\n");
                ui.ctx().copy_text(full);
            }
            if let Some(x) = &said
                && menu_item(ui, t, ic::PUSH_PIN, if pinned { "Unpin" } else { "Pin for the agents" })
            {
                acts.push(Act::Pin(x.clone(), !pinned));
            }
            if !ongoing {
                if menu_item(ui, t, ic::ARROW_CLOCKWISE, &format!("Ask {} again", a.name())) {
                    acts.push(Act::Retry(v[0], a, a));
                }
                for o in self.team.iter().copied().filter(|o| *o != a) {
                    if menu_item(ui, t, ic::ARROW_BEND_UP_RIGHT, &format!("Ask {} instead", o.name())) {
                        acts.push(Act::Retry(v[0], a, o));
                    }
                }
            }
            if menu_item(ui, t, ic::GIT_BRANCH, "Fork chat from here") {
                acts.push(Act::Fork(*v.last().unwrap()));
            }
        });
        Popup::menu(&heading.inner).show(&mut commands);
        heading.response.container_context_menu(commands);
        if pinned {
            ui.label(txt(format!("{} Pinned", ic::PUSH_PIN), t, -2.0, t.accent)).on_hover_text("The agents are given it with every message");
        }
        let inset=if ui.available_width()>400.{36}else{12};
        let body=Frame::new().inner_margin(Margin{left:inset,..Default::default()}).show(ui,|ui|{
        ui.set_width(ui.available_width());
        for g in steps(&s.items, v, think, expand, compact) {
            if g.len() == 1 {
                self.item(ui, t, &s.items[g[0]], a, think, expand, live && v.last() == g.first(), acts);
                continue;
            }
            let id = format!("steps {}", s.items[g[0]].id);
            let open = self.open.contains(&id);
            let (summary,counts)=used(&s.items,&g);
            let thinking=matches!(s.items[g[0]].body,Body::Thinking{..});
            let commands=g.iter().all(|i|matches!(&s.items[*i].body,Body::Tool{name,..} if name=="Run"));
            let running=g.iter().any(|i|matches!(s.items[*i].body,Body::Tool{state:ToolState::Running,..}));
            let failed=g.iter().filter(|i|matches!(s.items[**i].body,Body::Tool{state:ToolState::Failed,..})).count();
            let (glyph,label,detail)=if thinking {
                (ic::BRAIN,"Thinking".to_string(),format!("{} entries",g.len()))
            } else if commands {
                let detail=if failed>0 {format!("{failed} failed")}else if running {"Running".into()}else{"Completed".into()};
                (ic::TERMINAL,format!("{} commands",g.len()),detail)
            } else {
                (ic::STACK,format!("{} actions",g.len()),summary)
            };
            let state=if running{Some(ToolState::Running)}else if failed>0{Some(ToolState::Failed)}else{None};
            if fold(ui,t,&id,glyph,&label,&detail,open,state,counts){
                acts.push(Act::Toggle(id));
            }
            if open {
                indent(ui,t,|ui|{
                    for &i in &g {
                        if let Body::Thinking{text}=&s.items[i].body{
                            ui.add(Label::new(txt(text.trim(),t,-1.,t.muted)).wrap().selectable(true));
                        }else{
                            self.item(ui,t,&s.items[i],a,think,expand,false,acts);
                        }
                    }
                });
            }
        }
        if !ongoing {
            let names = reply_skills(&s.items, v);
            if !names.is_empty() {
                let mut line = text::LayoutJob::default();
                line.append(&format!("{}  Skills used   ", ic::LIGHTNING), 0.0, text::TextFormat::simple(t.f(-1.5), t.agent(a)));
                line.append(&names.join("  ·  "), 0.0, text::TextFormat::simple(t.f(-1.5), t.muted));
                ui.add(Label::new(line).wrap());
            }
        }
        });
        let rect=body.response.rect;
        if inset>12 && rect.height()>4. && !t.halo {
            ui.painter().vline(rect.left()+13.,rect.y_range(),Stroke::new(1.5,mix(t.bg,t.agent(a),0.25)));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn item(&mut self, ui: &mut Ui, t: &Theme, it: &Item, a: Agent, think: bool, expand: bool, streaming: bool, acts: &mut Vec<Act>) {
        match &it.body {
            Body::Text { text, to, peer, files } => {
                if *peer {
                    let to = to.unwrap_or_default().label();
                    Frame::new().fill(t.peer).corner_radius(t.r()).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(txt(format!("{}  {}  →  {to}", ic::CHATS, a.name()), t, -1.0, t.peer_ink));
                        let b = self.blocks(it, text);
                        if let Some(md::Click::Link(l)) = md::show(ui, t, &b, t.agent_text) {
                            acts.push(Act::Link(l));
                        }
                    });
                    return;
                }
                let b = self.blocks(it, text);
                if let Some(md::Click::Link(l)) = ui.push_id(&it.id, |ui| md::show_reply(ui, t, &b, t.agent_text, streaming && t.anim)).inner {
                    acts.push(Act::Link(l));
                }
                for path in files.iter().filter(|f|super::gallery::supported(std::path::Path::new(f))) {
                    if crate::media::mime(std::path::Path::new(path)).is_none(){
                        if plain(ui,t,&format!("View image  ·  {}",util::base_name(path))).clicked(){ acts.push(Act::OpenFile(path.clone())); }
                        continue;
                    }
                    let label=if crate::media::mime(std::path::Path::new(path)).unwrap().starts_with("audio") { "▶ Preview audio" } else { "▶ Preview video" };
                    if primary(ui,t,label).clicked() { acts.push(Act::OpenFile(path.clone())); }
                }
                if let Some(to) = to {
                    ui.label(txt(format!("{} Sent to {}", ic::CHATS, to.label()), t, -2.0, t.muted));
                }
                for (tag, label) in [(AGREED, "Agrees"), (APPROVED, "Approved")] {
                    if text.contains(tag) {
                        ui.label(RichText::new(format!("{} {label}", ic::CHECK_CIRCLE)).font(t.f(-1.5)).color(t.good));
                    }
                }
            }
            Body::Thinking { text } => {
                if !think || text.trim().is_empty() {
                    return;
                }
                let open = self.open.contains(&it.id);
                let label = "Thinking";
                let first = if it.live { "In progress" } else if open { "" } else { "Show details" };
                if fold(ui, t, &it.id, ic::BRAIN, label, first, open, None, None) {
                    acts.push(Act::Toggle(it.id.clone()));
                }
                if open {
                    indent(ui, t, |ui| {
                        ui.add(Label::new(txt(text.trim(), t, -1.0, t.muted)).wrap().selectable(true));
                    });
                }
            }
            // The message itself is shown, so its tool call would repeat it.
            b if shown_as_message(b) => {}
            Body::Tool { name, title, input, output, state, diffs, .. } => {
                let open = self.open.contains(&it.id) != (expand && !diffs.is_empty());
                let counts = diffs.iter().map(|d| d.counts()).fold((0, 0), |x, y| (x.0 + y.0, x.1 + y.1));
                let c = (!diffs.is_empty()).then_some(counts);
                let label=if name=="Run" {"Command"}else{name};
                if fold(ui, t, &it.id, tool_icon(name), label, title, open, Some(*state), c) {
                    acts.push(Act::Toggle(it.id.clone()));
                }
                if open {
                    indent(ui, t, |ui| {
                        for d in diffs {
                            ui.horizontal(|ui| {
                                if ui.add(Label::new(RichText::new(&d.path).font(t.mono()).color(t.accent)).wrap().sense(Sense::click())).on_hover_text("Open file").clicked() {
                                    acts.push(Act::OpenFile(d.path.clone()));
                                }
                            });
                            ui.push_id(&d.path, |ui| diff_view(ui, t, &d.diff, &it.id, 320.0));
                        }
                        if diffs.is_empty() && (name=="Run" || !input.is_empty() && input != title) {
                            pre(ui, t, if input.is_empty(){title}else{input}, ("in", &it.id), 180.0, t.text);
                        }
                        if !output.trim().is_empty() {
                            pre(ui, t, output.trim_end(), ("out", &it.id), 260.0, if *state == ToolState::Failed { t.bad } else { t.muted });
                        }
                    });
                }
            }
            Body::Notice { text, error } => self.notice(ui, t, text, *error, a.api().is_some()),
            Body::Artifact { id, title, kind } => self.artifact(ui, t, id, title, kind),
        }
    }

    /// Something an agent made, shown in full where it was made.
    fn artifact(&mut self, ui: &mut Ui, t: &Theme, id: &str, title: &str, kind: &str) {
        let path = util::data_dir().join("artifacts").join(format!("{id}.{}", crate::project::Artifact::extension(kind).unwrap_or("txt")));
        let view = self.arts.entry(id.to_string()).or_insert_with(|| {
            let Ok(data) = std::fs::read(&path) else { return Art::Missing };
            let text = || String::from_utf8_lossy(&data).to_string();
            match kind {
                "mermaid" => crate::diagram::Diagram::from_mermaid(&text()).map_or(Art::Text(text()), Art::Diagram),
                "diagram" => serde_json::from_slice(&data).ok().and_then(|v| crate::diagram::Diagram::from_json(&v)).map_or(Art::Text(text()), Art::Diagram),
                "markdown" => Art::Md(Arc::new(md::parse(&text()))),
                "png" | "jpeg" => image::load_from_memory(&data).map_or(Art::Missing, |img| {
                    // Bound GPU memory for large captures. Opening or saving uses the original.
                    let img = if img.width().max(img.height()) > 1440 { img.thumbnail(1440, 1440) } else { img }.into_rgba8();
                    let c = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
                    Art::Image(ui.ctx().load_texture(format!("artifact {id}"), c, TextureOptions::LINEAR))
                }),
                "svg" => crate::svg::render(&data, 1600.0).map_or(Art::Browser, |c| Art::Image(ui.ctx().load_texture(format!("artifact {id}"), c, TextureOptions::LINEAR))),
                "html" => Art::Browser,
                _ => Art::Text(util::clip(&text(), 20_000)),
            }
        });
        let glyph = match kind {
            "mermaid" | "diagram" => ic::FLOW_ARROW,
            "png" | "jpeg" | "svg" => ic::IMAGE,
            "html" => ic::BROWSER,
            _ => ic::FILE_TEXT,
        };
        ui.add_space(4.0);
        Frame::new().fill(t.panel).stroke(Stroke::new(1.0, t.line)).corner_radius(t.r()).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(glyph).size(16.0).color(t.accent));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(ui, t, ic::DOWNLOAD_SIMPLE, "Save as").clicked()
                        && let Some(to) = rfd::FileDialog::new().set_file_name(format!("{}.{}", title, path.extension().and_then(|x| x.to_str()).unwrap_or("txt"))).save_file()
                    {
                        let _ = std::fs::copy(&path, to);
                    }
                    if icon(ui, t, ic::ARROW_SQUARE_OUT, "Open").clicked() {
                        if super::gallery::supported(&path){super::gallery::request(ui.ctx(),Some(path.clone()));}
                        else {let _=open::that(&path);}
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(Label::new(RichText::new(title).font(t.b(0.0)).color(t.text)).truncate()).on_hover_text(title);
                    });
                });
            });
            ui.add_space(4.0);
            match view {
                Art::Diagram(d) => crate::diagram::show(ui, t, d),
                Art::Md(b) => {
                    let b = b.clone();
                    md::show(ui, t, &b, t.text);
                }
                Art::Image(tex) => {
                    let size = tex.size_vec2();
                    let scale = (ui.available_width() / size.x).min(1.0);
                    let image = Image::new((tex.id(), size * scale)).corner_radius(t.r_small());
                    if matches!(kind, "png" | "jpeg" | "svg") {
                        if ui.add(image.sense(Sense::click())).on_hover_cursor(CursorIcon::ZoomIn).on_hover_text("Open full image").clicked() {
                            super::gallery::request(ui.ctx(),Some(path.clone()));
                        }
                    } else { ui.add(image); }
                }
                Art::Text(s) => {
                    ScrollArea::vertical().id_salt(("artifact", id)).max_height(240.0).show(ui, |ui| {
                        ui.label(RichText::new(s.as_str()).font(t.mono()).color(t.text));
                    });
                }
                Art::Browser => {
                    if plain(ui, t, &format!("{}  Open it in your browser", ic::BROWSER)).clicked() {
                        let _ = open::that(&path);
                    }
                }
                Art::Missing => {
                    ui.label(txt("This file is no longer there.", t, -1.0, t.muted));
                }
            }
        });
        ui.add_space(4.0);
    }

    // ---- composer ----

    fn index(&self, cwd: &str) {
        let (f, cwd) = (self.files.clone(), cwd.to_string());
        std::thread::spawn(move || {
            let mut v = vec![];
            for e in ignore::WalkBuilder::new(&cwd).hidden(true).max_depth(Some(12)).build().flatten() {
                if e.file_type().is_some_and(|t| t.is_file()) {
                    v.push(util::rel(&e.path().to_string_lossy(), &cwd));
                }
                if v.len() >= 20_000 {
                    break;
                }
            }
            *f.lock().unwrap() = (cwd, v);
        });
    }

    fn composer(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, room: f32) {
        let full = ui.available_width();
        let w = full.min(t.chat_width);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space((full - w) / 2.0);
            ui.vertical(|ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing.x = 8.0;
                self.approvals(ui, t, e, si, room);
                self.waiting(ui, t, e, si);
                self.queue(ui, t, e, si);
                self.copies(ui, t, e, si);
                self.status(ui, t, e, si);
                active_skills(ui, t, &e.sessions[si].cfg, &e.sessions[si].id);
                self.input(ui, t, e, si);
            });
        });
    }

    /// Says plainly when the team is waiting on the user, and takes them there.
    fn waiting(&mut self, ui: &mut Ui, t: &Theme, e: &Engine, si: usize) {
        let (n, ready) = super::project::waiting(&e.sessions[si]);
        if n > self.asked_before {
            self.jump = true;
        }
        self.asked_before = n;
        if (n == 0 && !ready) || (e.set.plan_open && !e.set.dock_open) {
            return;
        }
        let what = if n > 0 {
            format!("{}  {} waiting for your answer", ic::QUESTION, if n == 1 { "A question is".to_string() } else { format!("{n} questions are") })
        } else {
            format!("{}  The plan is ready for your approval", ic::CHECK_CIRCLE)
        };
        let col = t.accent;
        let r = Frame::new().fill(t.tint(col, 0.14)).corner_radius(t.r()).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(what).font(t.b(-0.5)).color(col));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(txt(format!("Show {}", ic::ARROW_UP), t, -1.5, col));
                });
            });
        });
        if r.response.interact(Sense::click()).on_hover_cursor(CursorIcon::PointingHand).clicked() {
            self.jump = true;
            self.studio.open = false;
        }
        ui.add_space(4.0);
    }

    /// Who is working, in one quiet line.
    fn status(&self, ui: &mut Ui, t: &Theme, e: &Engine, si: usize) {
        let s = &e.sessions[si];
        let busy: Vec<Agent> = Agent::ALL.into_iter().filter(|a| s.busy(*a)).collect();
        if busy.is_empty() {
            return;
        }
        let detail = |a: Agent| {
            let run = &s.run[a.i()];
            let secs = run.started.map_or(0, |x| x.elapsed().as_secs());
            if s.approvals.iter().any(|p| p.agent == a) {
                "needs your approval".to_string()
            } else if s.saving_baseline(a) {
                format!("saving review baseline · {secs}s")
            } else if let Some(o) = run.asking {
                format!("waiting for {}", o.name())
            } else if let Some(now) = s.todos[a.i()].iter().find(|x| x.1 == "in_progress") {
                util::one_line(&now.0, 48)
            } else if secs >= 60 {
                format!("{}m {:02}s", secs / 60, secs % 60)
            } else {
                format!("{secs}s")
            }
        };
        let r = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let (rect, _) = ui.allocate_exact_size(vec2(12.0, 16.0), Sense::hover());
            dot(ui, t, rect.center(), t.accent, true);
            let waits = busy.iter().any(|a| s.cfg.target.includes(*a));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if waits {
                    let message = "Your next message will wait";
                    let label = if ui.available_width() > 460.0 { message } else { "Will queue" };
                    ui.label(txt(format!("{}  {label}", ic::CLOCK), t, -1.5, t.muted)).on_hover_text(message);
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let label = if busy.len() == 1 {
                        format!("{}  ·  {}", busy[0].name(), detail(busy[0]))
                    } else if busy.len() == 2 && ui.available_width() > 420.0 {
                        format!("{}  {}     ·     {}  {}", busy[0].name(), detail(busy[0]), busy[1].name(), detail(busy[1]))
                    } else {
                        format!("{} agents working  ·  {}", busy.len(), join_names(&busy, "and"))
                    };
                    let helpers: usize = busy.iter().map(|a| s.run[a.i()].subs.len()).sum();
                    if helpers > 0 {
                        ui.label(txt(format!("{} {helpers}", ic::ROBOT), t, -1.0, t.accent)).on_hover_text("Subagents working");
                    }
                    ui.add(Label::new(txt(label, t, -1.0, t.text)).truncate());
                });
            });
        });
        // The full lists, for whoever wants them.
        r.response.on_hover_ui(|ui| {
            for a in &busy {
                let l = &s.todos[a.i()];
                let subs = s.run[a.i()].subs.len();
                ui.label(strong(format!("{}  ·  {}{}", a.name(), detail(*a), if subs > 0 { format!(" · {subs}/{} subagents", crate::engine::MAX_SUBAGENTS) } else { String::new() }), t, -1.0));
                for (x, st) in l {
                    let g = match st.as_str() {
                        "completed" => ic::CHECK_CIRCLE,
                        "in_progress" => ic::CIRCLE_HALF,
                        _ => ic::CIRCLE,
                    };
                    ui.label(txt(format!("{g} {x}"), t, -1.0, if st == "completed" { t.muted } else { t.text }));
                }
            }
        });
        ui.add_space(4.0);
        ui.ctx().request_repaint_after_secs(1.0);
    }

    fn queue(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let s = &e.sessions[si];
        let line = s.flow.as_ref().and_then(|f| match f.kind {
            // Who is replying shows in the status line; this says who comes after.
            Flow::Chat => {
                let after: Vec<Agent> = f.team.iter().skip(f.step as usize + 1).copied().collect();
                (!after.is_empty()).then(|| format!("{} will reply after", join_names(&after, "and")))
            }
            Flow::Plan => {
                let (asked, ready) = super::project::waiting(s);
                (asked == 0 && !ready).then(|| format!("Planning together · {} is up", f.expect.name()))
            }
            Flow::Fix => Some(format!("Fix until green: cycle {} of up to {}, {} working", (f.step + 1).min(f.max), f.max, f.expect.name())),
            _ => Some(format!("{}: turn {} of up to {}, {} next to finish", f.kind.label(), f.step + 1, f.max, f.expect.name())),
        });
        if let Some(line) = line {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add_space(4.0);
                ui.label(RichText::new(ic::ARROWS_LEFT_RIGHT).size(13.0).color(t.muted));
                ui.add(Label::new(txt(&line, t, -1.5, t.muted)).truncate()).on_hover_text(line);
            });
            ui.add_space(4.0);
        }
        let (mut queued, mut interrupted, mut task_action) = (None, None, None);
        for p in &s.work.queue {
            let q = &p.outgoing;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(ic::CLOCK).size(15.0).color(t.muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(ui, t, ic::X, "Remove from queue").clicked() {
                        queued = Some((p.id.clone(), false));
                    }
                    if icon(ui, t, ic::PENCIL_SIMPLE, "Edit: take it back into the message box").clicked() {
                        queued = Some((p.id.clone(), true));
                    }
                    ui.add(Label::new(txt(format!("Next, to {}: {}", q.target.label(), util::one_line(&q.text, 80)), t, -1.5, t.muted)).truncate());
                });
            });
        }
        for p in &s.work.interrupted {
            let q = &p.outgoing;
            ui.horizontal(|ui| {
                ui.label(RichText::new(ic::CLOCK).size(15.0).color(t.accent));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(ui, t, ic::X, "Dismiss interrupted request").clicked() {
                        interrupted = Some((p.id.clone(), false));
                    }
                    if plain(ui, t, "Resume").clicked() {
                        interrupted = Some((p.id.clone(), true));
                    }
                    ui.add(Label::new(txt(format!("Interrupted, to {}: {}", q.target.label(), util::one_line(&q.text, 80)), t, -1.5, t.muted)).truncate());
                });
            });
        }
        if !s.work.tasks.is_empty() {
            let interrupted_tasks = s.work.tasks.iter().filter(|task| task.state == TaskState::Interrupted).count();
            let heading = if interrupted_tasks == 0 { "Tasks".to_string() } else { format!("Tasks ({interrupted_tasks} interrupted)") };
            CollapsingHeader::new(heading).id_salt("delegated_tasks").default_open(interrupted_tasks > 0).show(ui, |ui| {
                let active = s.work.tasks.iter().filter(|task| matches!(task.state, TaskState::Queued | TaskState::Running | TaskState::Interrupted));
                let recent = s.work.tasks.iter().rev().filter(|task| !matches!(task.state, TaskState::Queued | TaskState::Running | TaskState::Interrupted)).take(5);
                for task in active.chain(recent) {
                    ui.horizontal(|ui| {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if matches!(task.state, TaskState::Queued | TaskState::Interrupted)
                                && icon(ui, t, ic::X, "Dismiss delegated task").clicked()
                            {
                                task_action = Some((task.id.clone(), false));
                            }
                            if task.state == TaskState::Interrupted && plain(ui, t, "Resume").clicked() {
                                task_action = Some((task.id.clone(), true));
                            }
                            let waits = task.state == TaskState::Queued && task.after.iter().any(|d| s.work.tasks.iter().any(|x| &x.id == d && x.state != TaskState::Completed));
                            let label = format!("{} · {} · {}", if waits { "Waiting" } else { task.state.label() }, task.to.name(), task.title);
                            let detail = if task.result.is_empty() { &task.message } else { &task.result };
                            ui.add(Label::new(txt(label, t, -1.5, t.muted)).truncate()).on_hover_text(detail);
                        });
                    });
                }
            });
        }
        if let Some((id, resume)) = interrupted {
            e.resolve_interrupted(si, &id, resume);
        }
        if let Some((id, resume)) = task_action {
            e.resolve_peer_task(si, &id, resume);
        }
        // Back into the box, keeping anything already typed there.
        if let Some((id, edit)) = queued
            && let Some(q) = e.remove_queued(si, &id)
            && edit
        {
            let s = &mut e.sessions[si];
            s.draft = if s.draft.trim().is_empty() { q.text } else { format!("{}\n\n{}", q.text, s.draft) };
            s.attach.splice(0..0, q.files);
            s.cfg.target = q.target;
            self.focus = true;
        }
    }

    /// Each agent's own copy: what it changed, and what to do with it.
    fn copies(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let s = &e.sessions[si];
        let id = s.id.clone();
        let list = s.cfg.copies.clone();
        let mut want = vec![];
        let (mut keep, mut review) = (None, None);
        for c in &list {
            let a = c.agent;
            let ch = s.copy_changes[a.i()].clone();
            if ch.is_none() {
                want.push(a);
            }
            let ch = ch.unwrap_or_default();
            let (plus, minus) = ch.iter().fold((0, 0), |x, c| (x.0 + c.added, x.1 + c.removed));
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(RichText::new(ic::GIT_FORK).size(15.0).color(t.agent(a)));
                let what = if ch.is_empty() { "nothing new".to_string() } else { format!("{} file{}", ch.len(), if ch.len() == 1 { "" } else { "s" }) };
                ui.label(txt(format!("{}'s copy · {what}", a.name()), t, -1.5, t.text)).on_hover_text(c.cwd());
                if !ch.is_empty() {
                    ui.label(txt(format!("+{plus}"), t, -1.5, t.good));
                    ui.label(txt(format!("-{minus}"), t, -1.5, t.bad));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(ui, t, ic::TRASH, &format!("Discard {}'s copy", a.name())).clicked() {
                        self.discard = Some(a);
                    }
                    if !ch.is_empty() {
                        if plain(ui, t, "Keep this version").on_hover_text(format!("Copy {}'s changes into your folder. A file you changed meanwhile is left alone", a.name())).clicked() {
                            keep = Some(a);
                        }
                        let r = plain(ui, t, "Review");
                        if r.clicked() {
                            review = Some(a);
                        }
                        Popup::menu(&r).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| menu_body(ui, 560., |ui| {
                            ui.label(strong(format!("{}'s changes", a.name()), t, 0.0));
                            for f in &ch {
                                let k = format!("{}{}", f.status, f.path);
                                ui.label(RichText::new(format!("{}  {}  +{} -{}", f.status, f.path, f.added, f.removed)).font(t.mono()).color(t.text));
                                let d = self.copy_diffs.entry(k).or_insert_with(|| crate::copies::diff(c, &f.path)).clone();
                                let body: String = d.lines().skip_while(|l| !l.starts_with("@@")).map(|l| format!("{l}\n")).collect();
                                if !body.is_empty() {
                                    diff_view(ui, t, &body, &f.path, 260.0);
                                }
                            }
                        }));
                    }
                });
            });
            ui.add_space(4.0);
        }
        if review.is_some() {
            self.copy_diffs.clear();
        }
        for a in want {
            if self.asked.insert((id.clone(), a)) {
                e.refresh_copy(&id, a);
            }
        }
        if let Some(a) = keep {
            e.keep_copy(&id, a);
            self.copy_diffs.clear();
        }
        if let Some(a) = self.discard {
            let mut go = false;
            let m = Modal::new(Id::unique("discard-copy")).frame(Frame::window(&ui.ctx().global_style())).show(ui.ctx(), |ui| dialog_body(ui, 400., |ui| {
                ui.label(strong(format!("Discard {}'s copy?", a.name()), t, 2.0));
                ui.add(Label::new(txt("Its folder and what it changed there are deleted. Your own folder is not touched. This can't be undone.", t, -0.5, t.muted)).wrap());
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    go = danger(ui, t, "Discard").clicked();
                    if plain(ui, t, "Cancel").clicked() {
                        self.discard = None;
                    }
                });
            }));
            if go {
                e.discard_copy(&id, a);
                self.discard = None;
                self.asked.remove(&(id.clone(), a));
            }
            if m.should_close() {
                self.discard = None;
            }
        }
    }

    fn approvals(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, room: f32) {
        let id = e.sessions[si].id.clone();
        let mut decided = None;
        let n_all = e.sessions[si].approvals.len();
        // One at a time: each is a decision of its own.
        if let Some(p) = e.sessions[si].approvals.first_mut() {
            let col = t.agent(p.agent);
            let tight = room < 640.0;
            let margin = if tight { Margin::symmetric(12, 12) } else { Margin::symmetric(16, 16) };
            Frame::new().fill(t.raised).stroke(Stroke::new(1.0, mix(t.line, col, 0.5))).corner_radius(t.r()).inner_margin(margin).show(ui, |ui| {
                ui.set_width(ui.available_width());
                let lead = |ui: &mut Ui, glyph: &str, verb: &str| {
                    ui.label(RichText::new(glyph).size(17.0).color(col));
                    ui.label(strong(format!("{} {verb}", p.agent.name()), t, 0.0));
                    if n_all > 1 && ui.available_width() > 220.0 {
                        ui.label(txt(format!("{} more waiting", n_all - 1), t, -2.0, t.muted));
                    }
                };
                if p.questions.is_empty() {
                    ui.horizontal(|ui| lead(ui, ic::SHIELD_CHECK, "wants to"));
                    ui.add(Label::new(txt(&p.title, t, 0.0, t.text)).wrap());
                    if !p.detail.trim().is_empty() && p.detail.trim() != p.title.trim() {
                        pre(ui, t, p.detail.trim(), ("appr", &id), 200.0, t.muted);
                    }
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        if primary(ui, t, "Allow once").clicked() {
                            decided = Some(Decision::Allow);
                        }
                        let can_session = p.agent == Agent::Codex && !p.method.contains("elicitation")
                            || p.agent.api().is_some() && p.method == "project_terminal"
                            || p.raw["permission_suggestions"].as_array().is_some_and(|a| !a.is_empty());
                        if can_session && plain(ui, t, "Allow for this chat").clicked() {
                            decided = Some(Decision::AllowSession);
                        }
                        if plain(ui, t, "Deny").clicked() {
                            decided = Some(Decision::Deny);
                        }
                    });
                } else {
                    // One question on display at a time; picking an answer moves on to the next,
                    // and the arrows go back to change one before the answers are sent.
                    let total = p.questions.len();
                    let page_id = Id::unique(("question-page", &id, p.req.to_string()));
                    #[allow(unused_mut)]
                    let mut start = ui.data(|d| d.get_temp::<usize>(page_id));
                    #[cfg(feature = "harness")]
                    if let Some(n) = self.test_question_page.take() {
                        start = Some(n);
                    }
                    let mut at = start.unwrap_or(0).min(total - 1);
                    let answered = |q: &crate::model::Question| !q.picked.is_empty() || !q.other.trim().is_empty();
                    let other_id = Id::unique(("question-other", &id, p.req.to_string(), at));
                    let typing = ui.memory(|m| m.focused().is_some());
                    let mut go = None::<usize>;
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        lead(ui, ic::QUESTION, "asks");
                        if total > 1 {
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.add_enabled_ui(at + 1 < total, |ui| {
                                    if icon(ui, t, ic::CARET_RIGHT, "Next question").clicked() {
                                        go = Some(at + 1);
                                    }
                                });
                                ui.label(txt(format!("{} of {}", at + 1, total), t, -1.0, t.muted));
                                ui.add_enabled_ui(at > 0, |ui| {
                                    if icon(ui, t, ic::CARET_LEFT, "Previous question").clicked() {
                                        go = Some(at - 1);
                                    }
                                });
                                if ui.available_width() > 32.0 + 28.0 * total as f32 {
                                    for (n, question) in p.questions.iter().enumerate().rev() {
                                        let k = anim(ui, t, page_id.with(n), n == at);
                                        let start = if answered(question) { mix(t.muted, col, 0.4) } else { t.line };
                                        let (r, resp) = ui.allocate_exact_size(vec2(24., 24.), Sense::click());
                                        ui.painter().rect_filled(r.shrink2(vec2(8. - 6. * k, 8.)), 4.0, mix(start, col, k));
                                        focus_ring(ui, t, &resp);
                                        let title = format!("Question {}", n + 1);
                                        resp.widget_info(|| WidgetInfo::selected(Role::Button, true, n == at, &title));
                                        if resp.on_hover_text(title).clicked() {
                                            go = Some(n);
                                        }
                                    }
                                }
                            });
                        }
                    });
                    ui.add_space(if tight { 0.0 } else { 8.0 });
                    let q = &mut p.questions[at];
                    ui.add(Label::new(strong(&q.text, t, 2.5)).wrap());
                    if q.multi {
                        ui.label(txt("Pick any that apply", t, -1.5, t.muted));
                    }
                    ui.add_space(if tight { 4.0 } else { 8.0 });
                    // The bottom panel initially measures from its previous height. Reserve a
                    // viewport from the window height so it can grow on the very first question.
                    let max_answers = (room - 352.0).clamp(80.0, 420.0);
                    ScrollArea::vertical().id_salt(page_id.with(at)).max_height(max_answers).min_scrolled_height(max_answers).show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 8.0;
                        let opts = &q.options;
                        // Number keys pick an answer while nothing else has the keyboard.
                        let key = if typing { None } else {
                            const KEYS: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
                            KEYS.iter().take(opts.len()).position(|k| ui.input_mut(|i| i.consume_key(Modifiers::NONE, *k)))
                        };
                        let mut option = |ui: &mut Ui, n: usize| {
                            let (l, d) = &opts[n];
                            let on = q.picked.contains(&n);
                            if ui.push_id((at, n), |ui| answer_option(ui, t, n, on, q.multi, l, d, col)).inner || key == Some(n) {
                                if q.multi {
                                    if on { q.picked.retain(|x| *x != n) } else { q.picked.push(n) }
                                } else {
                                    q.picked = vec![n];
                                    q.other.clear();
                                    if at + 1 < total {
                                        go = Some(at + 1);
                                    }
                                }
                            }
                        };
                        let pairs = q.multi && opts.len() >= 4 && ui.available_width() > 405.0
                            && opts.iter().all(|(title, hint)| title.chars().count() < 16 && hint.chars().count() < 56);
                        if pairs {
                            for start in (0..opts.len()).step_by(2) {
                                ui.columns(2, |cols| {
                                    option(&mut cols[0], start);
                                    if start + 1 < opts.len() {
                                        option(&mut cols[1], start + 1);
                                    }
                                });
                            }
                        } else {
                            for n in 0..opts.len() {
                                option(ui, n);
                            }
                        }
                        let r = ui.add(TextEdit::singleline(&mut q.other).align(egui::Align2::LEFT_CENTER).id(other_id).hint_text("Something else…").font(t.f(0.5)).margin(Margin::symmetric(12, 8)).desired_width(f32::INFINITY));
                        if r.changed() && !q.other.trim().is_empty() && !q.multi {
                            q.picked.clear();
                        }
                        if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !q.other.trim().is_empty() && at + 1 < total {
                            go = Some(at + 1);
                        }
                    });
                    if !typing && total > 1 {
                        if at > 0 && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowLeft)) {
                            go = Some(at - 1);
                        }
                        if at + 1 < total && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowRight)) {
                            go = Some(at + 1);
                        }
                    }
                    let this_done = answered(&p.questions[at]);
                    ui.add_space(if tight { 4.0 } else { 8.0 });
                    ui.horizontal(|ui| {
                        if at + 1 < total {
                            ui.add_enabled_ui(this_done, |ui| {
                                if primary(ui, t, "Next").clicked() {
                                    go = Some(at + 1);
                                }
                            });
                        } else {
                            let ready = p.questions.iter().all(answered);
                            ui.add_enabled_ui(ready, |ui| {
                                let label = if total > 1 { "Send answers" } else { "Send answer" };
                                if primary(ui, t, label).clicked() {
                                    decided = Some(Decision::Answers(p.questions.clone()));
                                }
                            });
                            if !ready {
                                if let Some(n) = p.questions.iter().position(|q| !answered(q)) {
                                    ui.label(txt(format!("Question {} still needs an answer", n + 1), t, -1.5, t.muted));
                                }
                            }
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if plain(ui, t, "Skip").on_hover_text("Answer none of these").clicked() {
                                decided = Some(Decision::Deny);
                            }
                        });
                    });
                    if let Some(n) = go {
                        at = n.min(total - 1);
                    }
                    ui.data_mut(|d| d.insert_temp(page_id, at));
                }
            });
            ui.add_space(8.0);
        }
        if let Some(d) = decided {
            e.decide(&id, 0, d);
        }
    }

    fn input(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let id = e.sessions[si].id.clone();
        let edit_id = Id::unique(("composer-text", &id));
        if e.set.pixel_companions && !self.studio.open {
            super::companions::show(ui, t, &e.sessions[si], &self.team, &mut self.activity);
        }
        self.suggest(ui, t, e, si, edit_id);
        let (on_enter, busy) = (e.set.send_on_enter, e.sessions[si].any_busy());
        let (mut send, mut cancel_edit) = (false, false);
        let mut steer = None;
        let focused = ui.memory(|m| m.has_focus(edit_id));
        if focused {
            // Plain Enter sends; Shift+Enter starts a new line (or the reverse, by preference).
            send = ui.input_mut(|i| {
                if on_enter {
                    !i.modifiers.shift && i.consume_key(Modifiers::NONE, Key::Enter)
                } else {
                    i.consume_key(Modifiers::COMMAND, Key::Enter)
                }
            });
        }
        let focus = anim(ui, t, edit_id.with("focus"), focused);
        let border = mix(t.line, t.focus, if t.halo { 0.2 } else { 0.48 } * focus);
        let card = Frame::new()
            .fill(t.composer)
            .shadow(if t.halo { Shadow { offset: [0, 10], blur: 34, spread: 0, color: Color32::from_black_alpha(110) } } else { Shadow::NONE })
            .stroke(Stroke::new(t.border, border))
            .corner_radius(if t.outlined {t.radius as u8} else {(t.radius + 6.0) as u8})
            .inner_margin(Margin { left: 12, right: 8, top: 12, bottom: 8 }).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if let Some((_, undo)) = &mut self.editing {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let narrow = ui.available_width() < 480.0;
                        let label = if narrow { "Editing" } else { "Editing message" };
                        ui.label(txt(format!("{}  {label}", ic::PENCIL_SIMPLE), t, -1.5, t.accent));
                        ui.add_space(4.0);
                        let tip = "Undo changes the agents made since this message";
                        toggle(ui, t, undo, tip).on_hover_text(tip);
                        let short = if narrow { "Undo later edits" } else { "Undo later file changes" };
                        ui.label(txt(short, t, -1.5, t.muted)).on_hover_text(tip);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if icon(ui, t, ic::X, "Stop editing").clicked() {
                                cancel_edit = true;
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
                if !e.sessions[si].attach.is_empty() {
                    let mut rm = None;
                    let list = e.sessions[si].attach.clone();
                    ui.horizontal_wrapped(|ui| {
                        for (n, f) in list.iter().enumerate() {
                            let thumb = self.thumb(ui.ctx(), f);
                            let r = match thumb {
                                Some(tex) => {
                                    let r = ui.add(Image::new(&tex).max_height(56.0).corner_radius(t.r_small()).sense(Sense::click()));
                                    ui.painter().circle_filled(r.rect.right_top() + vec2(-8.0, 8.0), 8.0, t.bg.gamma_multiply(0.85));
                                    ui.painter().text(r.rect.right_top() + vec2(-8.0, 8.0), Align2::CENTER_CENTER, ic::X, FontId::proportional(11.0), t.text);
                                    r
                                }
                                None => ui.add(Button::new(txt(format!("{} {}  {}", ic::FILE, util::base_name(f), ic::X), t, -2.0, t.text)).fill(t.hover())),
                            };
                            let media=super::gallery::supported(std::path::Path::new(f));
                            let preview=crate::engine::is_image(f) && self.thumbs.get(f).is_some_and(Option::is_some);
                            let remove_corner=r.hover_pos().is_some_and(|p|p.x>=r.rect.right()-18. && p.y<=r.rect.top()+18.);
                            if preview && !remove_corner {
                                if r.on_hover_text("View image in Tandem").clicked(){super::gallery::request(ui.ctx(),Some(f.into()));}
                            } else if r.on_hover_text(format!("{}\nClick to remove", util::base_name(f))).clicked() {
                                rm = Some(n);
                            }
                            if media && !preview && icon(ui,t,ic::EYE,"Preview in Tandem").clicked(){
                                super::gallery::request(ui.ctx(),Some(f.into()));
                            }
                        }
                    });
                    if let Some(n) = rm {
                        e.sessions[si].attach.remove(n);
                    }
                }
                let s = &mut e.sessions[si];
                let count = s.cfg.target.0.count_ones();
                #[cfg(any(windows, all(unix, not(target_os = "macos"), feature = "voice")))]
                {
                    use crate::voice::Phase;
                    let status = match e.voice.phase {
                        Phase::Idle => None,
                        Phase::Downloading(n) => Some(format!("Downloading Whisper · {n}%")),
                        Phase::Starting => Some("Starting microphone…".into()),
                        Phase::Listening(start) => {
                            let sec = start.elapsed().as_secs();
                            Some(format!("Listening · {}:{:02} / 2:00", sec / 60, sec % 60))
                        }
                        Phase::Processing => Some("Transcribing locally…".into()),
                    };
                    if let Some(status) = status {
                        ui.horizontal(|ui| {
                            ui.label(txt(status, t, -1.0, t.accent));
                            if icon(ui, t, ic::X, "Cancel dictation").clicked() {
                                e.voice.cancel();
                            }
                        });
                    }
                }
                let who = if count > 2 { format!("{count} agents") } else { s.cfg.target.label() };
                let hint = if s.cfg.talk { format!("Talk with {who}…") } else { format!("Message {who}…") };
                let draft_height = (ui.ctx().content_rect().height() * 0.22).clamp(80.0, 220.0);
                ScrollArea::vertical().id_salt("composer-scroll").max_height(draft_height).show(ui, |ui| {
                    let start = (t.anim && focused).then(|| {
                        let layer = ui.layer_id();
                        ui.ctx().graphics_mut(|g| g.entry(layer).next_idx().0)
                    });
                    let r = ui.add(
                        TextEdit::multiline(&mut s.draft)
                            .id(edit_id)
                            .frame(Frame::NONE)
                            .background_color(Color32::TRANSPARENT)
                            .hint_text(txt(hint, t, 0.0, t.muted))
                            .desired_rows(if t.compact { 1 } else { 2 })
                            .desired_width(f32::INFINITY),
                    );
                    if let Some(first) = start && r.has_focus() {
                        ease_caret(ui, t, &r, first);
                    }
                    if std::mem::take(&mut self.focus) {
                        r.request_focus();
                    }
                });
                ui.add_space(4.0);
                // Reserve the action end first, then adapt the pickers to the remaining space.
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 34.0), Layout::right_to_left(Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    let s = &e.sessions[si];
                    let can = !s.draft.trim().is_empty() || !s.attach.is_empty();
                    let recipients = s.cfg.target.agents();
                    let mut tip = "Models, skills, permissions and connections".to_owned();
                    let mut elevated = false;
                    for &agent in &recipients {
                        let (permission, risky, _) = permission_display(s, agent, &e.set);
                        elevated |= risky;
                        tip.push('\n');
                        tip.push_str(agent.name());
                        tip.push_str(" · ");
                        tip.push_str(permission);
                    }
                    let steer_to = recipients.first().copied().filter(|a| {
                        can && s.attach.is_empty() && !s.cfg.target.many() && self.editing.is_none() && s.busy(*a)
                    });
                    if busy && !can {
                        if round(ui, t, ic::STOP, "Stop everyone (Esc)", t.bad).clicked() {
                            e.stop(&id);
                        }
                    } else {
                        let tip = if busy { "Send when they finish" } else if on_enter { "Send (Enter)" } else { "Send (Ctrl+Enter)" };
                        ui.add_enabled_ui(can, |ui| send |= round(ui, t, ic::ARROW_UP, tip, t.accent).clicked());
                        if busy && icon(ui, t, ic::STOP, "Stop everyone (Esc)").clicked() {
                            e.stop(&id);
                        }
                        if let Some(a) = steer_to {
                            let tip = "Send the draft as a correction to the current turn";
                            let r = if ui.available_width() > 385.0 { plain(ui, t, "Steer").on_hover_text(tip) } else { icon(ui, t, ic::ARROW_BEND_UP_RIGHT, tip) };
                            if r.clicked() {
                                steer = Some(a);
                            }
                        }
                    }
                    #[cfg(any(windows, all(unix, not(target_os = "macos"), feature = "voice")))]
                    {
                        use crate::voice::Phase;
                        match e.voice.phase {
                            Phase::Idle => {
                                let ready = e.voice.ready();
                                let tip = if ready { "Dictate locally · click again to transcribe" } else { "Download Whisper for local dictation (148 MB)" };
                                if icon(ui, t, ic::MICROPHONE, tip).clicked() {
                                    e.voice.start(ready.then(|| id.clone()));
                                }
                            }
                            Phase::Listening(_) => {
                                if round(ui, t, ic::MICROPHONE, "Finish dictation and add to draft", t.bad).clicked() {
                                    e.voice.finish();
                                }
                            }
                            _ => { ui.spinner(); }
                        }
                    }
                    let sliders = icon_on(ui, t, ic::SLIDERS_HORIZONTAL, &tip, self.model_controls);
                    if elevated && !self.model_controls {
                        let p = sliders.rect.right_top() + vec2(-5.0, 5.0);
                        ui.painter().circle(p, 3.5, t.warn, Stroke::new(1.5, t.raised));
                    }
                    if sliders.clicked() {
                        self.model_controls ^= true;
                    }
                    if let [a] = recipients.as_slice()
                        && a.api().is_some() && !e.sessions[si].cfg.talk
                    {
                        let text_only = text_only(&e.sessions[si], *a, &e.set);
                        let locked = e.sessions[si].api_read_only_turn(*a) || text_only;
                        let write = !locked && e.sessions[si].cfg.of(*a).perm == "write";
                        let label = if text_only { "Text only" } else if write { "Read & write" } else { "Read only" };
                        let button = ui.add_enabled_ui(!locked, |ui| {
                            if ui.available_width() > 410.0 {
                                ui.selectable_label(write, label)
                            } else {
                                icon_on(ui, t, if write { ic::PENCIL_SIMPLE } else { ic::EYE }, label, write)
                            }
                        }).inner;
                        if button.on_disabled_hover_text("File edits require a tool-enabled model outside planning and review.")
                            .on_hover_text(if write { "Turn off project edits for this chat now" } else { "Allow project edits in this chat from the next request" }).clicked() {
                            e.set_perm(&id, *a, if write { "read" } else { "write" });
                        }
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.spacing_mut().item_spacing.x = 4.0;
                        let s = &mut e.sessions[si];
                        if icon(ui, t, ic::PAPERCLIP, "Attach files").clicked()
                            && let Some(f) = rfd::FileDialog::new().set_directory(&s.cwd).pick_files()
                        {
                            s.attach.extend(f.into_iter().map(|p| p.to_string_lossy().to_string()));
                        }
                        #[derive(Clone, Copy, PartialEq)]
                        enum Mode { Talk, Code, Game }
                        let current = if s.cfg.talk { Mode::Talk } else if s.cfg.game_development { Mode::Game } else { Mode::Code };
                        let mut mode = current;
                        if ui.available_width() > 505.0 {
                            segmented(ui, t, "project-mode", &mut mode, &[
                                (Mode::Talk, "Talk", t.text), (Mode::Code, "Code", t.text), (Mode::Game, "Game development", t.accent),
                            ]);
                        } else {
                            let (g, title) = match mode {
                                Mode::Talk => (ic::CHAT_CIRCLE, "Talk"), Mode::Code => (ic::CODE, "Code"),
                                Mode::Game => (ic::GAME_CONTROLLER, "Game dev"),
                            };
                            let r = layout::picker(ui, t, g, title, "Mode", ui.available_width() - 74.0);
                            Popup::menu(&r).show(|ui| menu_body(ui, 288., |ui| {
                                if choice(ui, t, mode == Mode::Talk, "Talk", "Discuss without changing files", t.accent) { mode = Mode::Talk; }
                                if choice(ui, t, mode == Mode::Code, "Code", "Work in the project", t.accent) { mode = Mode::Code; }
                                if choice(ui, t, mode == Mode::Game, "Game development", "Parallel helpers, references, docs and assets", t.accent) { mode = Mode::Game; }
                            }));
                        }
                        if mode != current {
                            if mode != Mode::Talk && self.project.1.is_none() {
                                let Some(p) = rfd::FileDialog::new().set_title("Choose the project to work on").pick_folder() else { return };
                                e.move_to(&id, &p.to_string_lossy());
                                if e.sessions[si].cfg.talk { return; }
                                self.index(&e.sessions[si].cwd);
                            } else {
                                e.set_talk(&id, mode == Mode::Talk);
                            }
                            e.sessions[si].cfg.game_development = mode == Mode::Game;
                            if mode == Mode::Game { e.toast(crate::game_dev::DESCRIPTION, false); }
                            e.mark(&id);
                        }
                        if !self.team.is_empty() {
                            let limit = ui.available_width() - 36.0;
                            if target_menu(ui, t, &self.team, &mut e.sessions[si].cfg.target, limit) {
                                e.mark(&id);
                            }
                            self.flow_menu(ui, t, e, si);
                        }
                    });
                });
                let target = e.sessions[si].cfg.target;
                let mut tuning = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), ui.make_persistent_id(("model-tuning", &id)), false);
                tuning.set_open(self.model_controls);
                tuning.show_body_unindented(ui, |ui| {
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        for a in self.team.iter().copied().filter(|a| target.includes(*a)) {
                            agent_chip(ui, t, e, si, a);
                        }
                        if self.team.len() > 1 && !e.sessions[si].cfg.talk {
                            let s = &mut e.sessions[si];
                            let tip = "Give each agent a separate Git working copy, then keep the changes you prefer";
                            let label = "Separate copies";
                            let width = ui.painter().layout_no_wrap(label.into(), t.f(-1.5), t.text).size().x + 46.0;
                            let before = s.cfg.separate;
                            ui.allocate_ui_with_layout(vec2(width, 28.0), Layout::left_to_right(Align::Center), |ui| {
                                toggle(ui, t, &mut s.cfg.separate, label).on_hover_text(tip);
                                if ui.add(Label::new(txt(label, t, -1.5, t.text)).sense(Sense::click())).on_hover_text(tip).clicked() {
                                    s.cfg.separate ^= true;
                                }
                            });
                            if before != s.cfg.separate {
                                e.mark(&id);
                            }
                        }
                        let mut selected = None;
                        let active = e.sessions[si].cfg.target.agents();
                        let api = active.first().copied().filter(|a| active.len() == 1 && a.api().is_some());
                        ComboBox::from_id_salt(("direct-provider", &id)).selected_text(api.map_or("API provider", Agent::name)).show_choices(ui, |ui| {
                            for p in crate::api::PROVIDERS {
                                if ui.selectable_label(e.sessions[si].cfg.target == p.agent.target(),p.name).clicked() { selected = Some(p.agent); }
                            }
                        });
                        if let Some(a) = selected {
                            self.model_controls = true;
                            if !e.set.enabled_connections.contains(&a) { e.set.enabled_connections.push(a); e.set.save(); }
                            e.sessions[si].cfg.target = a.target();
                            if e.models[a.i()].is_empty() && !util::design_preview() { e.connect(a); }
                            e.mark(&id);
                        }
                    });
                });
            });
        let working = anim(ui, t, edit_id.with("working"), busy);
        if t.halo {
            let radius = t.radius + 6.;
            super::motion::orbit(ui, t, card.response.rect, radius, working);
            super::motion::catch(ui, t, card.response.rect, radius);
        }
        if focused && busy && ui.input(|i| i.key_pressed(Key::Escape)) {
            e.stop(&id);
        }
        if cancel_edit {
            self.editing = None;
            let s = &mut e.sessions[si];
            s.draft.clear();
            s.attach.clear();
        }
        let s = &mut e.sessions[si];
        if let Some(agent) = steer {
            let text = std::mem::take(&mut s.draft);
            e.steer_user(si, agent, text);
            self.focus = true;
            self.jump = true;
            return;
        }
        if send && (!s.draft.trim().is_empty() || !s.attach.is_empty()) {
            let text = std::mem::take(&mut s.draft).trim().to_string();
            let mut text = if text.is_empty() { "See the attached files.".into() } else { text };
            if let Some((n, undo)) = self.editing.take() {
                let old = match &s.items.get(n).map(|x| &x.body) {
                    Some(Body::Text { text, .. }) => util::one_line(text, 160),
                    _ => String::new(),
                };
                if undo {
                    e.undo_since(&id, n);
                }
                let what = if undo { "Its changes since have been undone. " } else { "" };
                text = format!("{text}\n\n(This replaces my earlier message \"{old}\". {what}Go by this one instead.)");
            }
            let s = &mut e.sessions[si];
            let out = Outgoing { text, files: std::mem::take(&mut s.attach), target: s.cfg.target };
            e.send(&id, out);
            self.focus = true;
            self.jump = true;
        }
    }

    fn flow_menu(&self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let id = e.sessions[si].id.clone();
        let s = &mut e.sessions[si];
        let g = match s.cfg.flow {
            Flow::Chat => ic::CHAT_CIRCLE,
            Flow::Parallel => ic::COLUMNS,
            Flow::Discuss => ic::CHATS,
            Flow::Review => ic::GIT_PULL_REQUEST,
            Flow::Plan => ic::LIST_CHECKS,
            Flow::Merge => ic::GIT_MERGE,
            Flow::Fix => ic::WRENCH,
        };
        let r = layout::picker(ui, t, g, s.cfg.flow.label(), "How the team replies", ui.available_width());
        let mut ch = false;
        Popup::menu(&r).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| menu_body(ui, 320., |ui| {
            for f in Flow::ALL {
                if choice(ui, t, s.cfg.flow == f, f.label(), f.hint(), t.accent) {
                    if f == Flow::Plan && s.cfg.flow != Flow::Plan && !self.team.is_empty() {
                        s.cfg.target = Target::of(&self.team);
                    }
                    s.cfg.flow = f;
                    ch = true;
                }
            }
            if s.cfg.flow != Flow::Parallel {
                ui.separator();
                row(ui, t, match s.cfg.flow { Flow::Discuss => "Speaks first", Flow::Plan => "Combines the plan", Flow::Merge => "Combines the answers", Flow::Fix => "Works", _ => "Builds" }, "", |ui| {
                    let who = s.cfg.target.agents();
                    if !who.contains(&s.cfg.lead) && let Some(first) = who.first() {
                        s.cfg.lead = *first;
                        ch = true;
                    }
                    ComboBox::from_id_salt("lead").selected_text(s.cfg.lead.name()).show_choices(ui, |ui| {
                        for a in who {
                            ch |= ui.selectable_value(&mut s.cfg.lead, a, a.name()).changed();
                        }
                    });
                });
                if !matches!(s.cfg.flow, Flow::Plan | Flow::Merge) { row(ui, t, if s.cfg.flow == Flow::Fix { "Cycles at most" } else { "Rounds at most" }, "", |ui| {
                    ch |= ui.add(DragValue::new(&mut s.cfg.rounds).range(1..=12)).changed();
                }); }
            }
        }));
        if ch {
            e.mark(&id);
        }
    }

    /// Completions for /commands and @files.
    fn suggest(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, edit: Id) {
        if !ui.memory(|m| m.has_focus(edit)) {
            return;
        }
        let draft = &e.sessions[si].draft;
        let mut opts: Vec<(String, String)> = vec![];
        let mut start = 0;
        if let Some(q) = draft.strip_prefix('/')
            && !q.contains([' ', '\n'])
        {
            let q = q.to_lowercase();
            opts = e.commands.iter().filter(|c| c.0.to_lowercase().contains(&q)).take(7).map(|c| (format!("/{} ", c.0), c.1.clone())).collect();
            if "reload".contains(&q) { opts.insert(0, ("/reload ".into(), "Refresh skills, plugins, and MCP servers".into())); }
        } else if let Some(at) = draft.rfind('@')
            && (at == 0 || draft[..at].ends_with(char::is_whitespace))
            && !draft[at..].contains(char::is_whitespace)
        {
            let q = draft[at + 1..].to_lowercase();
            start = at;
            let f = self.files.lock().unwrap();
            let mut hits: Vec<&String> = f.1.iter().filter(|p| p.to_lowercase().contains(&q)).take(400).collect();
            hits.sort_by_key(|p| (!util::base_name(p).to_lowercase().starts_with(&q), p.len()));
            opts = hits.into_iter().take(7).map(|p| (format!("@{p} "), String::new())).collect();
        }
        if opts.is_empty() {
            self.pick = 0;
            return;
        }
        self.pick = self.pick.min(opts.len() - 1);
        let mut take = None;
        ui.input_mut(|i| {
            if i.consume_key(Modifiers::NONE, Key::ArrowDown) {
                self.pick = (self.pick + 1) % opts.len();
            }
            if i.consume_key(Modifiers::NONE, Key::ArrowUp) {
                self.pick = (self.pick + opts.len() - 1) % opts.len();
            }
            if i.consume_key(Modifiers::NONE, Key::Tab) || i.consume_key(Modifiers::NONE, Key::Enter) {
                take = Some(self.pick);
            }
        });
        Frame::new().fill(t.raised).stroke(Stroke::new(1.0, t.line)).corner_radius(t.r()).inner_margin(Margin::same(4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            for (n, (l, d)) in opts.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), (t.code_size + 12.).max(28.)), Sense::click());
                if n == self.pick || resp.hovered() || resp.has_focus() {
                    ui.painter().rect_filled(rect, t.r_small(), t.hover());
                }
                focus_ring(ui, t, &resp);
                resp.widget_info(|| WidgetInfo::selected(Role::Button, true, n == self.pick, format!("{l} {d}")));
                let p = ui.painter().with_clip_rect(rect);
                let r = p.text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, l.trim(), FontId::new(t.code_size, FontFamily::Monospace), t.text);
                p.text(pos2(r.right() + 12.0, rect.center().y), Align2::LEFT_CENTER, d, t.f(-2.0), t.muted);
                if resp.clicked() {
                    take = Some(n);
                }
            }
        });
        ui.add_space(4.0);
        if let Some(n) = take {
            let s = &mut e.sessions[si];
            s.draft.truncate(start);
            s.draft.push_str(&opts[n].0);
            if let Some(mut st) = TextEdit::load_state(ui.ctx(), edit) {
                let c = text::CCursor::new(s.draft.chars().count());
                st.cursor.set_char_range(Some(text::CCursorRange::one(c)));
                TextEdit::store_state(ui.ctx(), edit, st);
            }
            ui.memory_mut(|m| m.request_focus(edit));
        }
    }
}

fn round(ui: &mut Ui, t: &Theme, g: &str, tip: &str, col: Color32) -> Response {
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::click());
    let on = ui.is_enabled();
    let h = anim(ui, t, resp.id, resp.hovered() || resp.has_focus());
    let k = anim(ui, t, resp.id.with("available"), on);
    let quiet = if t.halo { t.button } else { mix(t.line, col, 0.28) };
    let fill = mix(quiet, mix(col, t.text, 0.14 * h), k);
    let radius = 16.0 + h - if resp.is_pointer_button_down_on() { 1.5 } else { 0.0 };
    let ink = if t.outlined {
        let down = anim(ui, t, resp.id.with("press"), resp.is_pointer_button_down_on());
        let inset = if t.anim { 2. - h + 2. * down } else { 1. };
        ui.painter().rect(r.shrink(inset), t.r_small(), mix(t.button, t.hover(), h.max(k * 0.6)),
            Stroke::new(1., mix(t.line, t.muted, h.max(k * 0.5))), StrokeKind::Inside);
        mix(t.muted, col, k)
    } else {
        ui.painter().circle_filled(r.center(), radius, fill);
        mix(if t.halo { t.muted } else { t.text }, t.on(col), k)
    };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, g, FontId::proportional(18.0), ink);
    focus_ring(ui, t, &resp);
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, on, tip));
    resp.on_hover_text(tip)
}

/// Keep the same recipient picker in settings and in the composer.
pub fn targets(ui: &mut Ui, t: &Theme, team: &[Agent], cur: &mut Target) -> bool {
    target_menu(ui, t, team, cur, ui.available_width())
}

fn target_menu(ui: &mut Ui, t: &Theme, team: &[Agent], cur: &mut Target, max_width: f32) -> bool {
    if team.is_empty() {
        ui.label(txt("No agents enabled", t, -1.0, t.muted));
        return false;
    }
    let before = *cur;
    let all = Target::of(team);
    let here = Target(cur.0 & all.0);
    if here.0 != 0 {
        *cur = here;
    }
    let n = cur.0.count_ones();
    let names = cur.label();
    let summary = (n > 2 || n == 2 && max_width <= 220.0).then(|| format!("{n} agents"));
    let label = summary.as_deref().unwrap_or(&names);
    let tip = if summary.is_some() { format!("Send to {names}") } else { "Send to".into() };
    let r = layout::picker(ui, t, ic::USERS, label, &tip, max_width);
    Popup::menu(&r).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| menu_body(ui, 256., |ui| {
        if team.len() > 1 {
            if choice(ui, t, *cur == all, "Everyone", "", t.accent) {
                *cur = all;
                ui.close();
            }
            ui.separator();
        }
        for &a in team {
            ui.horizontal(|ui| {
                let mut enabled = cur.includes(a);
                ui.visuals_mut().widgets.inactive.bg_stroke = Stroke::new(1.0, mix(t.muted, t.line, 0.5));
                if ui.checkbox(&mut enabled, a.name()).changed() {
                    *cur = cur.toggled(a);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button("Only").on_hover_text(format!("Send to {} alone", a.name())).clicked() {
                        *cur = a.target();
                        ui.close();
                    }
                });
            });
        }
    }));
    *cur != before
}

fn text_only(session: &crate::engine::Session, a: Agent, settings: &crate::settings::Settings) -> bool {
    let configured = &session.cfg.of(a).model;
    let model = if configured.is_empty() { &settings.defaults.of(a).model } else { configured };
    settings.api_text_only.contains(&a) || (a == Agent::Local && !settings.local.tools_for(model))
}

/// Keep the collapsed warning and expanded chip in sync, including actual fallback mode.
pub(crate) fn permission_display(session: &crate::engine::Session, a: Agent, settings: &crate::settings::Settings) -> (&'static str, bool, bool) {
    if a.api().is_some() && !session.cfg.talk {
        if text_only(session, a, settings) { return ("Text only", false, false); }
        if session.api_read_only_turn(a) { return ("Read only", false, false); }
    }
    let cfg = session.cfg.of(a);
    let live = &session.run[a.i()].perm_live;
    let fallback = a == Agent::Claude && cfg.perm == "auto" && !live.is_empty() && live != "auto";
    let label = if session.cfg.talk { "Talk only" } else if fallback { "Ask (Auto unavailable here)" } else { perm_label(a, &cfg.perm) };
    let risky = !session.cfg.talk && matches!(cfg.perm.as_str(), "full" | "bypassPermissions");
    (label, risky, fallback)
}

/// Model, effort and permission for one agent.
/// The same load can appear on both a tool event and the final text.
fn reply_skills<'a>(items: &'a [Item], group: &[usize]) -> Vec<&'a str> {
    let mut names = Vec::new();
    for name in group.iter().flat_map(|&i| &items[i].used_skills) {
        if !names.iter().any(|s: &&str| s.eq_ignore_ascii_case(name)) {
            names.push(name.as_str());
        }
    }
    names
}

/// Follow the agent that loaded each skill, including teammates outside the current target.
fn active_skills(ui: &mut Ui, t: &Theme, cfg: &SessionCfg, session: &str) {
    let mut agents = Agent::ALL.into_iter().filter(|&a| !cfg.of(a).active_skills.is_empty()).peekable();
    if agents.peek().is_none() { return; }
    let count:usize=agents.clone().map(|a|cfg.of(a).active_skills.len()).sum();
    if count>3 {
        let id=ui.make_persistent_id(("skill-list",session));
        let mut expanded=ui.data(|d|d.get_temp::<bool>(id).unwrap_or(false));
        let mut line=text::LayoutJob::default();
        let arrow=if expanded {ic::CARET_DOWN}else{ic::CARET_RIGHT};
        line.append(&format!("{arrow}  Active skills   "),0.,text::TextFormat::simple(t.f(-1.5),t.muted));
        for a in agents.clone(){
            line.append(&format!("{}  {}     ",a.name(),cfg.of(a).active_skills.len()),0.,text::TextFormat::simple(t.b(-1.5),t.agent(a)));
        }
        if ui.add(Label::new(line).truncate().sense(Sense::click())).on_hover_cursor(CursorIcon::PointingHand)
            .on_hover_text("Show or hide active skills for each agent").clicked(){
            expanded=!expanded;
            ui.data_mut(|d|d.insert_temp(id,expanded));
        }
        if !expanded {return;}
    }
    ScrollArea::vertical().id_salt(("active-skills", session)).max_height(76.0).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        for agent in agents {
            let skills = &cfg.of(agent).active_skills;
            let mut line = text::LayoutJob::default();
            line.append(&format!("{}  {}   ", ic::LIGHTNING, agent.name()), 0.0, text::TextFormat::simple(t.f(-1.5), t.agent(agent)));
            for (n, skill) in skills.iter().rev().enumerate() {
                if n > 0 {
                    line.append("  ·  ", 0.0, text::TextFormat::simple(t.f(-1.5), t.muted));
                }
                line.append(&skill.name, 0.0, text::TextFormat::simple(t.f(-1.5), t.text));
            }
            ui.add(Label::new(line).wrap()).on_hover_ui(|ui| {
                ui.label(strong(format!("{} · Active skills", agent.name()), t, -1.0));
                for skill in skills.iter().rev() {
                    ui.label(txt(format!("{}   ·   from {}", skill.name, skill.source.name()), t, -1.0, t.muted));
                }
            });
        }
    });
    ui.add_space(4.0);
}

fn agent_chip(ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, a: Agent) {
    let id = e.sessions[si].id.clone();
    let cfg = e.sessions[si].cfg.of(a).clone();
    let models = &e.models[a.i()];
    let run = &e.sessions[si].run[a.i()];
    let def = default_label(e, a);
    let name = if cfg.model.is_empty() { def.clone() } else { model_name(models, &cfg.model) };
    let effort = if cfg.effort.is_empty() { String::new() } else { format!(" · {}", cfg.effort) };
    let ctx = run.ctx;
    let (perm, risky, fell_back) = permission_display(&e.sessions[si], a, &e.set);
    let label = format!("{name}{effort} · {perm}");
    let mut job = text::LayoutJob::default();
    let f = |c| text::TextFormat::simple(t.f(-2.0), c);
    job.append(&format!("{}  ", a.name()), 0.0, text::TextFormat::simple(t.b(-2.0), t.agent(a)));
    job.append(&format!("{name}{effort}  "), 0.0, if t.outlined { text::TextFormat::simple(FontId::monospace(t.code_size.min(t.size)), t.code_ink) } else { f(t.muted) });
    job.append(if risky { ic::SHIELD_WARNING } else { ic::SHIELD }, 0.0, f(if risky || fell_back { t.warn } else { t.muted }));
    job.append(&format!(" {perm} "), 0.0, f(if fell_back { t.warn } else { t.muted }));
    if ctx.1>0{
        let percent=ctx.0.saturating_mul(100)/ctx.1;
        job.append(&format!("{}{}% ",if a.api().is_some(){"~"}else{""},percent),0.,f(if percent>=85{t.warn}else{t.muted}));
    }
    job.append(ic::CARET_DOWN, 0.0, if t.outlined { text::TextFormat::simple(FontId::monospace(t.code_size.min(t.size)), t.code_ink) } else { f(t.muted) });
    let r = ui.add(Button::new(job).fill(t.panel).min_size(vec2(0.0, 28.0))).on_hover_text(&label);
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{} settings: {label}", a.name())));
    let mut perm_new = None;
    let mut added = None;
    let extra = &e.set.more_models[a.i()];
    let mut new = cfg.clone();
    let pop = Popup::menu(&r);
    let pop = if super::hook("TANDEM_POPUP").is_some_and(|x| x == a.name()) { pop.open(true) } else { pop };
    pop.close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| menu_body(ui, 640., |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(a.name()).font(t.b(0.0)).color(t.agent(a)));
            if ctx.1 > 0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(txt(format!("{} of {} context", util::tokens(ctx.0), util::tokens(ctx.1)), t, -2.0, t.muted));
                    bar(ui, t, ctx.0 as f32 / ctx.1 as f32, t.agent(a), 80.0, 5.0);
                });
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.label(txt("Skills", t, -1.5, t.muted));
            for (mode, label, tip) in [
                (SkillMode::Auto, "Automatic", "Load project skills for each task and search for more when needed"),
                (SkillMode::Provider, "Provider defaults", "Use the provider’s normal skills and Tandem suggestions"),
                (SkillMode::Off, "Off", "Block Tandem skill discovery and loading for this model"),
            ] {
                if ui.selectable_label(new.skills == mode, label).on_hover_text(tip).clicked() && new.skills != mode {
                    new.skills = mode;
                    new.active_skills.clear();
                }
            }
        });
        if a == Agent::Claude && new.skills != SkillMode::Provider {
            ui.label(txt("Claude’s native slash commands require Provider defaults.", t, -2.0, t.muted));
        } else if a.is_acp() {
            ui.label(txt("This controls Tandem skills. The connected CLI manages its own skills.", t, -2.0, t.muted));
        }
        if !new.active_skills.is_empty() {
            ui.horizontal_wrapped(|ui| {
                ui.label(txt("Active", t, -2.0, t.muted));
                new.active_skills.retain(|skill| {
                    !ui.button(format!("{}  {}", skill.name, ic::X)).on_hover_text("Remove from active skills").clicked()
                });
            });
        }
        ui.add_space(4.0);
        let width = ui.available_width();
        let paired = width >= theme::MEDIUM && width >= t.size * 40.;
        let column = if paired { (width - 16.) * 0.5 } else { width };
        let layout = if paired { Layout::left_to_right(Align::Min) } else { Layout::top_down(Align::Min) };
        ui.with_layout(layout, |ui| {
            ui.spacing_mut().item_spacing = vec2(16., 16.);
            ui.vertical(|ui| {
                ui.set_width(column);
                ui.spacing_mut().item_spacing = vec2(8., 4.);
                ui.label(txt("Model", t, -2.0, t.muted));
                ui.spacing_mut().item_spacing.y = 0.0;
                let now = find_model(models, &new.model).filter(|_| !new.model.is_empty()).map(|m| m.id.clone());
                for m in models {
                    let r = ui.scope(|ui| choice(ui, t, now.as_deref() == Some(&m.id), &m.name, &m.id, t.agent(a)));
                    r.response.on_hover_text(&m.desc);
                    if r.inner {
                        new.model = m.id.clone();
                    }
                }
                if models.is_empty() {
                    let empty = if util::design_preview() {
                        "Preview only · No live connection"
                    } else if a == Agent::Local {
                        "Add a model in Settings › Local models."
                    } else if a.api().is_some() {
                        "Add a key and refresh models in Accounts, or enter a model below."
                    } else {
                        "Connecting…"
                    };
                    ui.label(txt(empty, t, -1.0, t.muted));
                }
                for m in extra.iter().filter(|m| find_model(models, m).is_none()) {
                    if choice(ui, t, new.model == *m, m, "Added by you", t.agent(a)) {
                        new.model = m.clone();
                    }
                }
                let d = if a == Agent::Local { format!("{def}, from Local models") } else if a.api().is_some() { format!("{def}, from Accounts") } else if def == "Default model" { "From your CLI settings".to_string() } else { format!("{def}, from your CLI settings") };
                if choice(ui, t, new.model.is_empty(), "Default", &d, t.agent(a)) {
                    new.model.clear();
                }
                if a == Agent::Local { return; }
                let key = Id::unique(("more-model", a.i()));
                let mut typed = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_default();
                let r = ui.add(TextEdit::singleline(&mut typed).align(egui::Align2::LEFT_CENTER).id(key.with("edit")).hint_text("Other model id").desired_width(f32::INFINITY)).on_hover_text("Type an exact model id and press Enter");
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && valid_model(typed.trim()) {
                    added = Some(typed.trim().to_string());
                    typed.clear();
                }
                ui.data_mut(|d| d.insert_temp(key, typed));
            });
            ui.vertical(|ui| {
                ui.set_width(column);
                ui.spacing_mut().item_spacing = vec2(8., 4.);
                ui.label(txt("Effort", t, -2.0, t.muted));
                let efforts = efforts(models, &new.model);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    ui.spacing_mut().button_padding = vec2(8.0, 4.0);
                    for x in std::iter::once(String::new()).chain(efforts.iter().cloned()) {
                        let on = new.effort == x;
                        let l = if x.is_empty() { "default" } else { &x };
                        if ui.add(Button::new(txt(l, t, -1.5, if on { t.on(t.agent(a)) } else { t.text })).fill(if on { t.agent(a) } else { t.hover() })).clicked() {
                            new.effort = x;
                        }
                    }
                });
                if !models.is_empty() && !new.effort.is_empty() && !efforts.contains(&new.effort) {
                    new.effort.clear();
                }
                ui.add_space(4.0);
                ui.label(txt("Permission", t, -2.0, t.muted));
                for p in perms(a) {
                    if choice(ui, t, cfg.perm == p.0, p.1, p.2, if matches!(p.0, "full" | "bypassPermissions") { t.warn } else { t.agent(a) }) {
                        perm_new = Some(p.0);
                    }
                }
            });
        });
    }));
    if let Some(m) = added {
        let l = &mut e.set.more_models[a.i()];
        if !l.contains(&m) {
            l.push(m.clone());
            e.set.save();
        }
        new.model = m;
    }
    if new != cfg {
        *e.sessions[si].cfg.of_mut(a) = new;
        e.mark(&id);
    }
    if let Some(p) = perm_new {
        e.set_perm(&id, a, p);
    }
}

pub fn efforts(models: &[ModelInfo], id: &str) -> Vec<String> {
    if let Some(m) = find_model(models, id).filter(|_| !id.is_empty()) {
        return m.efforts.clone();
    }
    // Default, or a model the list does not know: offer every level.
    let mut v: Vec<String> = vec![];
    for x in models.iter().flat_map(|m| &m.efforts) {
        if !v.contains(x) {
            v.push(x.clone());
        }
    }
    v
}

/// What "Default" means right now, by name.
pub fn default_label(e: &Engine, a: Agent) -> String {
    if a.api().is_some() {
        let m = &e.set.defaults.of(a).model;
        return if m.is_empty() { format!("{} · Choose model",a.name()) } else { m.clone() };
    }
    let d = &e.default_model[a.i()].0;
    if d.is_empty() { "Default model".into() } else { model_name(&e.models[a.i()], d) }
}

/// The message itself is shown, so its tool call would repeat it.
fn shown_as_message(b: &Body) -> bool {
    matches!(b, Body::Tool { name, state, .. } if matches!(name.as_str(), "tandem · ask partner" | "tandem · tell partner") && *state != ToolState::Failed)
}
/// A turn in pieces. Steps that follow each other make one piece, so a long job stays short on screen.
fn steps(items: &[Item], v: &[usize], think: bool, expand: bool, compact: bool) -> Vec<Vec<usize>> {
    let mut out: Vec<Vec<usize>> = vec![];
    let mut run = None;
    for i in v {
        let b = &items[*i].body;
        if shown_as_message(b) || matches!(b, Body::Thinking { text } if !think || text.trim().is_empty()) {
            continue;
        }
        // Edits the user wants open stay on their own.
        let step = match b {
            Body::Thinking { .. } if compact => Some(true),
            Body::Tool { diffs, .. } if compact && (diffs.is_empty() || !expand) => Some(false),
            _ => None,
        };
        match out.last_mut() {
            Some(g) if step.is_some() && step == run => g.push(*i),
            _ => out.push(vec![*i]),
        }
        run = step;
    }
    out
}
/// "Read ×5 · Run ×2", with the lines added and removed.
fn used(items: &[Item], g: &[usize]) -> (String, Option<(usize, usize)>) {
    let mut n: Vec<(&str, usize)> = vec![];
    let (mut failed, mut lines, mut edited) = (0, (0, 0), false);
    for i in g {
        match &items[*i].body {
            Body::Tool { name, state, diffs, .. } => {
                let k = name.split(" · ").next().unwrap_or(name);
                match n.iter_mut().find(|x| x.0 == k) {
                    Some(x) => x.1 += 1,
                    None => n.push((k, 1)),
                }
                failed += (*state == ToolState::Failed) as usize;
                for d in diffs {
                    let c = d.counts();
                    lines = (lines.0 + c.0, lines.1 + c.1);
                    edited = true;
                }
            }
            _ => {}
        }
    }
    // The most used first; a stable sort keeps the rest in order.
    n.sort_by_key(|x| std::cmp::Reverse(x.1));
    let mut l: Vec<String> = n.iter().map(|(k, c)| if *c > 1 { format!("{k} ×{c}") } else { k.to_string() }).collect();
    if failed > 0 {
        l.push(format!("{failed} failed"));
    }
    (l.join(" · "), edited.then_some(lines))
}

fn tool_icon(n: &str) -> &'static str {
    match n {
        "Run" => ic::TERMINAL,
        "Edit" | "Write" => ic::PENCIL_SIMPLE,
        "Read" => ic::FILE_TEXT,
        "Search" | "Find files" => ic::MAGNIFYING_GLASS,
        "Search web" | "Fetch" => ic::GLOBE,
        "Subagent" => ic::ROBOT,
        "Plan" => ic::LIST_CHECKS,
        "Question" => ic::QUESTION,
        "View image" | "Make image" => ic::IMAGE,
        _ if n.contains("browser") => ic::BROWSER,
        _ if n.starts_with("tandem") => ic::CHATS,
        _ => ic::WRENCH,
    }
}

#[allow(clippy::too_many_arguments)]
fn fold(ui: &mut Ui, t: &Theme, id: &str, g: &str, name: &str, title: &str, open: bool, state: Option<ToolState>, counts: Option<(usize, usize)>) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), if t.compact {30.} else {35.}), Sense::hover());
    let resp = ui.interact(rect, Id::unique(("fold", id)), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(Role::DisclosureTriangle, true, open, format!("{name} {title}")));
    if !ui.is_rect_visible(rect) {
        return resp.clicked();
    }
    let h = anim(ui, t, resp.id, resp.hovered() || resp.has_focus());
    let k = anim(ui, t, resp.id.with("open"), open);
    let thinking = g == ic::BRAIN;
    let command = g == ic::TERMINAL;
    let tone = if thinking { t.thinking_ink } else if command { t.command_ink } else { t.grok };
    let tone = if state == Some(ToolState::Failed) {t.bad} else {tone};
    let base = if command { t.command } else if thinking { t.thinking } else { t.bg };
    let edge = if state == Some(ToolState::Failed) { 0.42 } else if thinking { 0. } else { 0.16 };
    ui.painter().rect(rect, t.r_small(), mix(base, tone, 0.045*h),
        Stroke::new(1., mix(base, tone, edge + 0.15*h)), StrokeKind::Inside);
    let y = rect.center().y;
    let icon_pos = pos2(rect.left() + 18.0, y);
    ui.painter().text(icon_pos, Align2::CENTER_CENTER, g, FontId::proportional(16.0), tone);
    let mut right = rect.right() - 31.0;
    if state==Some(ToolState::Running){
        dot(ui,t,pos2(right-4.,y),tone,true);
        right-=18.;
    } else if state==Some(ToolState::Failed) && !matches!(g,ic::STACK) && !name.ends_with(" commands") {
        right=ui.painter().text(pos2(right,y),Align2::RIGHT_CENTER,"Failed",t.b(-2.),t.bad).left()-8.;
    }
    let center = pos2(rect.right() - 14.0, y);
    let direction = Vec2::angled(k * std::f32::consts::FRAC_PI_2);
    let tip = center + direction * 2.0;
    let base = center - direction * 1.5;
    let stroke = Stroke::new(1.5, mix(t.muted, t.accent, h.max(k)));
    for sign in [-1.0, 1.0] {
        ui.painter().line_segment([base + direction.rot90() * (sign * 3.5), tip], stroke);
    }
    if let Some((p, m)) = counts {
        let r = ui.painter().text(pos2(right, y), Align2::RIGHT_CENTER, format!("-{m}"), t.f(-2.0), t.bad);
        let r = ui.painter().text(pos2(r.left() - 5.0, y), Align2::RIGHT_CENTER, format!("+{p}"), t.f(-2.0), t.good);
        right = r.left() - 8.0;
    }
    let clip = Rect::from_min_max(rect.min, pos2(right, rect.bottom())).intersect(ui.clip_rect());
    let p = ui.painter().with_clip_rect(clip);
    let n = p.text(pos2(rect.left() + 34.0, y), Align2::LEFT_CENTER, name, FontId::new(t.size - 1.0, bold()), tone);
    let x = n.right() + 8.0;
    if right > x {
        let p = ui.painter().with_clip_rect(Rect::from_min_max(pos2(x, rect.top()), pos2(right, rect.bottom())).intersect(ui.clip_rect()));
        let font=if name=="Command" {FontId::new(t.code_size-0.5,FontFamily::Monospace)}else{t.f(-1.5)};
        let job=text::LayoutJob::simple_singleline(util::one_line(title,200),font,t.muted);
        let mut job=job;
        job.wrap.max_width=right-x;
        job.wrap.max_rows=1;
        job.wrap.break_anywhere=true;
        let galley=ui.fonts_mut(|f|f.layout_job(job));
        p.galley(pos2(x,y-galley.size().y*0.5),galley,t.muted);
    }
    resp.clicked()
}

fn indent(ui: &mut Ui, t: &Theme, add: impl FnOnce(&mut Ui)) {
    let r = ui
        .horizontal_top(|ui| {
            ui.add_space(24.0);
            ui.vertical(add);
        })
        .response
        .rect;
    ui.painter().vline(r.left() + 8.0, r.y_range(), Stroke::new(1.0, t.line));
}

const OUTPUT_PAGE: usize = 16 * 1024;

// Bound layout even for minified files with no line breaks.
fn output_pages(mut s: &str) -> Vec<&str> {
    let mut pages = Vec::new();
    while s.len() > OUTPUT_PAGE {
        let end = s.floor_char_boundary(OUTPUT_PAGE);
        let cut = s[..end].rfind('\n').filter(|&i| i >= OUTPUT_PAGE / 2).map_or(end, |i| i + 1);
        pages.push(&s[..cut]);
        s = &s[cut..];
    }
    pages.push(s);
    pages
}

fn pre(ui: &mut Ui, t: &Theme, s: &str, salt: impl std::hash::Hash + std::fmt::Debug, h: f32, col: Color32) {
    Frame::new().fill(t.panel).corner_radius(t.r_small()).inner_margin(Margin::symmetric(8, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let mut page = 0;
        let mut text = s;
        if s.len() > OUTPUT_PAGE {
            let id = ui.make_persistent_id(("output_page", &salt));
            let pages = output_pages(s);
            page = ui.data(|d| d.get_temp::<usize>(id)).unwrap_or(0).min(pages.len()-1);
            ui.horizontal_wrapped(|ui| {
                if ui.add_enabled(page > 0, Button::new("Previous")).clicked() { page -= 1; }
                ui.label(format!("{} / {}", page + 1, pages.len()));
                if ui.add_enabled(page + 1 < pages.len(), Button::new("Next")).clicked() { page += 1; }
                if ui.button("Copy all").clicked() { ui.ctx().copy_text(s.to_owned()); }
            });
            ui.data_mut(|d| d.insert_temp(id, page));
            text = pages[page];
        }
        ScrollArea::vertical().id_salt((salt, page)).max_height(h).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(Label::new(RichText::new(text).font(FontId::new(t.code_size - 0.5, FontFamily::Monospace)).color(col)).wrap().selectable(true));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_outputs_preserve_every_byte_across_pages() {
        let s = format!("{}\n{}{}", "a".repeat(14000), "界".repeat(17000), "🚀".repeat(8000));
        let pages = output_pages(&s);
        assert!(pages[0].ends_with('\n'));
        assert!(pages.iter().all(|p| p.len() <= OUTPUT_PAGE));
        assert_eq!(pages.concat(), s);
    }

    #[test]
    fn long_chat_only_measures_nearby_rows() {
        let (mut e, _, id) = crate::engine::tests::engine();
        let ctx = Context::default();
        let theme = Theme::new(&e.set);
        let mut chat = Chat { session: id, jump: true, ..Default::default() };
        for _ in 0..21520 {
            e.sessions[0].items.push(Item::new(Author::User, Body::Text {
                text: "Example message".into(), to: None, files: vec![], peer: false,
            }));
        }
        let tool = Item::new(Agent::Codex.author(), Body::Tool {
            call: "id".into(), name: "Read".into(), title: "Large file".into(),
            input: String::new(), output: "abcd".repeat(310000),
            state: ToolState::Done, diffs: vec![],
        });
        let key = tool.id.clone();
        e.sessions[0].items.push(tool);
        for frame in 0..5 {
            if frame == 3 { chat.open.insert(key.clone()); }
            let start = std::time::Instant::now();
            let input = RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000.,720.))), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| chat.transcript(ui, &theme, &mut e, 0, &mut None));
            out.textures_delta.clear();
            eprintln!("frame {frame} in {:?}, {} rows measured so far", start.elapsed(), chat.heights.len());
            assert!(chat.heights.len() < 100);
        }
        assert!(chat.heights[&key].0 > 200.);
    }

    #[test]
    fn active_skills_follow_the_user_of_each_skill_and_disappear_when_disabled() {
        let ctx = Context::default();
        let theme = Theme::new(&crate::settings::Settings::default());
        let render = |cfg: &SessionCfg| {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                ui.set_width(340.);
                active_skills(ui, &theme, cfg, "chat");
            });
            output.textures_delta.clear();
            output.shapes.into_iter().filter_map(|s| match s.shape {
                Shape::Text(t) => Some(t.galley.text().to_owned()),
                _ => None,
            }).collect::<Vec<_>>()
        };
        let mut cfg = SessionCfg::default();
        cfg.target = Agent::Claude.target();
        assert!(render(&cfg).is_empty());
        for (a, name) in [(Agent::Claude, "review"), (Agent::Codex, "rust"), (Agent::Codex, "test")] {
            cfg.of_mut(a).active_skills.push(ActiveSkill { name: name.into(), path: format!("hidden/{name}"), source: Agent::Claude });
        }
        let lines = render(&cfg);
        assert!(lines.iter().any(|s| s.contains("Claude") && s.contains("review")));
        assert!(lines.iter().any(|s| s.contains("ChatGPT") && s.contains("test  ·  rust")));
        assert!(!lines.iter().any(|s| s.contains("hidden")));
        cfg.codex.active_skills.clear();
        assert!(render(&cfg).iter().all(|s| !s.contains("ChatGPT")));
        cfg.claude.active_skills.clear();
        assert!(render(&cfg).is_empty());
    }

    fn it(a: Author, turn: u64) -> Item {
        let mut i = Item::new(a, Body::Thinking { text: "x".into() });
        i.turn = turn;
        i
    }
    #[test]
    fn reply_skills_are_unique_and_only_include_confirmed_loads() {
        let mut tool = Item::new(Agent::Codex.author(), Body::Tool {
            call: "id".into(), name: "tandem · skill toggle".into(), title: "sample".into(),
            input: String::new(), output: r#"{"name":"sample","active":true,"content":"instructions"}"#.into(),
            state: ToolState::Done, diffs: vec![],
        });
        tool.used_skills.push(tool.recorded_skill().unwrap());
        let mut reply = it(Agent::Codex.author(), 1);
        reply.used_skills = vec!["Sample".into(), "review".into()];
        assert_eq!(reply_skills(&[tool.clone(), reply], &[0, 1]), ["sample", "review"]);
        if let Body::Tool { state, .. } = &mut tool.body { *state = ToolState::Failed; }
        assert!(tool.recorded_skill().is_none());
        if let Body::Tool { state, output, .. } = &mut tool.body {
            *state = ToolState::Done;
            *output = r#"{"name":"sample","active":false}"#.into();
        }
        assert!(tool.recorded_skill().is_none());
    }
    #[test]
    fn mid_turn_followup_separates_both_parallel_replies() {
        let mut follow=it(Author::User,0);
        follow.body=Body::Text{text:"Also ACES tone mapping".into(),to:Some(Agent::Claude.target()),peer:false,files:vec![]};
        let notice=|text:&str|Item::new(Author::System,Body::Notice{text:text.into(),error:false});
        let items=vec![it(Author::Claude,5),it(Author::Codex,6),follow,
            notice("Sent the correction to Claude's current turn."),notice("Claude accepted the correction."),
            it(Author::Claude,5),it(Author::Codex,6),it(Author::Claude,5)];
        assert_eq!(groups(&items),vec![Group::Turn(Agent::Claude,vec![0]),Group::Turn(Agent::Codex,vec![1]),
            Group::One(2),Group::Receipt([3,4]),Group::Turn(Agent::Claude,vec![5,7]),Group::Turn(Agent::Codex,vec![6])]);
        assert_eq!(groups(&[items[0].clone(),items[2].clone(),items[5].clone()]),vec![Group::Turn(Agent::Claude,vec![0]),Group::One(1),Group::Turn(Agent::Claude,vec![2])]);
        assert!(!correction_pair(&items[3],&notice("Cursor accepted the correction.")));
    }
    #[test]
    fn interleaved_turns_keep_each_author_together() {
        let v = vec![it(Author::User, 0), it(Author::Codex, 2), it(Author::Claude, 1), it(Author::Codex, 2), it(Author::Claude, 1)];
        assert_eq!(groups(&v), vec![Group::One(0), Group::Turn(Agent::Codex, vec![1, 3]), Group::Turn(Agent::Claude, vec![2, 4])]);
    }
    #[test]
    fn parallel_answers_keep_first_appearance_order() {
        let v = vec![it(Author::User, 0), it(Author::Codex, 1), it(Author::Claude, 1)];
        assert_eq!(groups(&v), vec![Group::One(0), Group::Turn(Agent::Codex, vec![1]), Group::Turn(Agent::Claude, vec![2])]);
        let v = vec![it(Author::User, 0), it(Author::Cursor, 1), it(Author::Claude, 1), it(Author::Grok, 1), it(Author::Claude, 2)];
        assert_eq!(groups(&v), vec![
            Group::One(0), Group::Turn(Agent::Cursor, vec![1]), Group::Turn(Agent::Claude, vec![2]),
            Group::Turn(Agent::Grok, vec![3]), Group::Turn(Agent::Claude, vec![4]),
        ]);
    }
    #[test]
    fn partner_answer_sits_between_question_and_rest() {
        let mut q = it(Author::Claude, 1);
        q.body = Body::Text { text: "q".into(), to: None, files: vec![], peer: true };
        let v = vec![q, it(Author::Codex, 2), it(Author::Claude, 1)];
        assert_eq!(groups(&v), vec![Group::Turn(Agent::Claude, vec![0]), Group::Turn(Agent::Codex, vec![1]), Group::Turn(Agent::Claude, vec![2])]);
    }
    #[test]
    fn steps_fold_into_one_piece_until_something_is_said() {
        let tool = |n: &str, st: ToolState, d: &str| {
            let diffs = if d.is_empty() { vec![] } else { vec![FileDiff { path: "a".into(), kind: "update".into(), diff: d.into() }] };
            Item::new(Author::Cursor, Body::Tool { call: "c".into(), name: n.into(), title: String::new(), input: String::new(), output: String::new(), state: st, diffs })
        };
        let say = Item::new(Author::Cursor, Body::Text { text: "hi".into(), to: None, files: vec![], peer: false });
        use ToolState::*;
        let v = vec![it(Author::Cursor, 1), tool("Run", Done, ""), tool("tandem · ask partner", Done, ""), tool("Read", Done, ""), tool("Run", Failed, ""), tool("Edit", Done, "+a\n-b\n+c\n"), say, tool("unity · build", Done, "")];
        let all: Vec<usize> = (0..v.len()).collect();
        let g = steps(&v, &all, true, false, true);
        assert_eq!(g, vec![vec![0], vec![1, 3, 4, 5], vec![6], vec![7]]);
        assert_eq!(used(&v, &g[1]), ("Run ×2 · Read · Edit · 1 failed".into(), Some((2, 1))));
        assert_eq!(steps(&v, &all, false, false, true)[0], [1, 3, 4, 5]);
        assert_eq!(steps(&v, &all, true, true, true)[..3], [vec![0],vec![1, 3, 4], vec![5]]);
        assert!(steps(&v, &all, true, false, false).iter().all(|g| g.len() == 1));
    }
    #[test]
    fn taking_turns_stays_in_order() {
        let v = vec![it(Author::User, 0), it(Author::Claude, 1), it(Author::Claude, 1), it(Author::Codex, 2), it(Author::Claude, 3)];
        assert_eq!(groups(&v), vec![Group::One(0), Group::Turn(Agent::Claude, vec![1, 2]), Group::Turn(Agent::Codex, vec![3]), Group::Turn(Agent::Claude, vec![4])]);
    }
}

// Only move the painted caret. The editor retains native IME, selection and hit testing.
#[derive(Clone, Copy)]
struct CaretMotion {
    from: Pos2,
    target: Pos2,
    since: f64,
}

impl CaretMotion {
    fn at(self, now: f64, duration: f32) -> Pos2 {
        let progress = ((now - self.since) as f32 / duration).clamp(0., 1.);
        self.from.lerp(self.target, emath::easing::cubic_out(progress))
    }

    fn update(&mut self, target: Pos2, changed: bool, now: f64, duration: f32, size: f32) -> Pos2 {
        if target != self.target {
            let delta = target - self.target;
            let nearby = changed && delta.y.abs() < 1. && delta.x.abs() <= size * 2.;
            self.from = if nearby { self.at(now, duration) } else { target };
            self.target = target;
            self.since = now;
        }
        self.at(now, duration)
    }
}

fn ease_caret(ui: &Ui, t: &Theme, r: &Response, first: usize) {
    let layer = ui.layer_id();
    let id = r.id.with("caret-motion");
    let now = ui.input(|i| i.time);
    let stroke = ui.visuals().text_cursor.stroke;
    let mut state = ui.data(|d| d.get_temp::<CaretMotion>(id));
    let mut moving = false;
    let changed = r.changed();
    ui.ctx().graphics_mut(|g| {
        let list = g.entry(layer);
        for i in (first..list.next_idx().0).rev() {
            let mut found = false;
            list.mutate_shape(egui::layers::ShapeIdx(i), |shape| {
                if let Shape::LineSegment { points, stroke: line } = &mut shape.shape
                    && *line == stroke && points[0].x == points[1].x {
                    let target = points[0];
                    let caret = state.get_or_insert(CaretMotion { from: target, target, since: now });
                    let pos = caret.update(target, changed, now, t.duration.min(0.15), t.size);
                    if (pos.x - target.x).abs() > 0.1 {
                        points[0].x = pos.x;
                        points[1].x = pos.x;
                        moving = true;
                    }
                    found = true;
                }
            });
            if found { break; }
        }
    });
    if let Some(state) = state { ui.data_mut(|d| d.insert_temp(id, state)); }
    if moving { ui.ctx().request_repaint(); }
}

#[test]
fn typing_retargets_without_jumps_and_navigation_snaps() {
    let mut caret = CaretMotion { from: Pos2::ZERO, target: Pos2::ZERO, since: 0. };
    let mut step = |x, y, typed, time| caret.update(pos2(x,y), typed, time, 0.15, 14.);
    step(10., 0., true, 1.);
    let mid = step(10., 0., false, 1.05);
    assert!(mid.x > 0. && mid.x < 10.);
    assert_eq!(step(20., 0., true, 1.05), mid);
    assert_eq!(step(20., 0., false, 1.3), pos2(20.,0.));
    assert_eq!(step(0., 18., true, 1.31), pos2(0.,18.));
    assert_eq!(step(8., 18., false, 1.32), pos2(8.,18.));
}

#[test]
fn real_editor_types_immediately_while_caret_moves() {
    let ctx = Context::default();
    let t = Theme::new(&crate::settings::Settings::default());
    t.apply(&ctx, 1.);
    let id = Id::unique("test-caret");
    let mut draft = String::new();
    let mut frame = |time, events| {
        let mut output = ctx.run_ui(RawInput { time: Some(time), events, ..Default::default() }, |ui| {
            ui.memory_mut(|m| m.request_focus(id));
            let layer = ui.layer_id();
            let first = ui.ctx().graphics_mut(|g| g.entry(layer).next_idx().0);
            let r = ui.add(TextEdit::multiline(&mut draft).id(id).frame(Frame::NONE));
            ease_caret(ui, &t, &r, first);
        });
        output.textures_delta.clear();
        (draft.clone(), ctx.data(|d| d.get_temp::<CaretMotion>(id.with("caret-motion"))))
    };
    frame(0., vec![]);
    let (_, initial) = frame(0.01, vec![]);
    let (text, motion) = frame(0.02, vec![Event::Text("a".into())]);
    assert_eq!(text, "a");
    let motion = motion.expect("the native caret was painted");
    assert_eq!(motion.from, initial.unwrap().target);
    assert!(motion.target.x > motion.from.x);
}
