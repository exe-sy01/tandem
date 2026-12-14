//! The conversation: transcript, approvals and composer.
use super::dock::diff_view;
use super::md;
use super::theme::{Theme, bold, mix};
use super::widgets::*;
use crate::engine::{AGREED, APPROVED, Engine, Outgoing, State, clean_tags};
use crate::model::*;
use crate::layout::Template;
#[path="chat_layout.rs"]
mod layout;
use crate::util;
use crate::work::TaskState;
use egui::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

#[derive(Default)]
pub struct Chat {
    // Offscreen rows provide scroll estimates. Visible rows always measure at the current width.
    heights: HashMap<String, (f32, u64)>,
    md: HashMap<String, (u32, Arc<Vec<md::Block>>)>,
    open: HashSet<String>,
    epoch: u64,
    session: String,
    pub focus: bool,
    pub jump: bool,
    /// Test hook: start at the beginning of the chat.
    pub top: bool,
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
    grouped: Option<(u64,usize,bool,Arc<Vec<Group>>)>,
    folded_cards: HashSet<String>,
    reading_large: bool,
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
    Turn(Agent, Vec<usize>),
    Many(Vec<(Agent, Vec<usize>)>),
}

/// Each agent's turn is one block. Turns that ran at the same time sit side by side.
fn groups(items: &[Item]) -> Vec<Group> {
    let mut out: Vec<Group> = vec![];
    let mut at: HashMap<(Agent, u64), usize> = HashMap::new();
    let mut k = 0;
    for (i, it) in items.iter().enumerate() {
        match it.author.agent() {
            Some(a) => {
                match at.get(&(a, it.turn)) {
                Some(g) => {
                    if let Group::Turn(_, v) = &mut out[*g] {
                        v.push(i);
                    }
                }
                None => {
                    at.insert((a, it.turn), out.len());
                    out.push(Group::Turn(a, vec![i]));
                }
                }
                // What anyone says after a message between them belongs below it.
                if matches!(&it.body, Body::Text { to: Some(_), .. } | Body::Text { peer: true, .. }) {
                    at.clear();
                }
            }
            None => out.push(Group::One(i)),
        }
    }
    let mut merged = vec![];
    while k < out.len() {
        let together = |x: &Vec<usize>, y: &Vec<usize>| {
            items[x[0]].turn == items[y[0]].turn && items[x[0]].turn > 0 || y[0] < *x.last().unwrap() && (*y.last().unwrap() > *x.last().unwrap() || y.len() > 1)
        };
        let mut side: Vec<(Agent, Vec<usize>)> = vec![];
        while let Some(Group::Turn(a, y)) = out.get(k + side.len()) {
            if !side.is_empty() && (side.iter().any(|x| x.0 == *a) || !side.iter().any(|x| together(&x.1, y))) {
                break;
            }
            side.push((*a, y.clone()));
        }
        if side.len() > 1 {
            k += side.len();
            side.sort_by_key(|x| x.0.i());
            merged.push(Group::Many(side));
            continue;
        }
        merged.push(out[k].clone());
        k += 1;
    }
    merged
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
        if self.session != id {
            self.session = id.into();
            self.heights.clear();
            self.grouped = None;
            self.folded_cards.clear();
            self.md.clear();
            self.focus = true;
            self.jump = true;
            self.index(&e.sessions[si].cwd);
        }
        e.sessions[si].unread = false;
        self.masthead(ui,t,e,si);
        let composer = if t.layout == Template::Console {Panel::top("command-entry")} else {Panel::bottom("composer")};
        let bottom = composer.show_separator_line(false).frame(Frame::new().fill(t.bg).inner_margin(Margin { left: 20, right: 20, top: 4, bottom: 16 }));
        bottom.show(ui, |ui| self.composer(ui, t, e, si));
        self.find_bar(ui, t, e, si);
        self.pins_bar(ui, t, e, si);
        let mut reading = *t;
        if t.layout == Template::Folio && self.reading_large { reading.size += 3.; }
        self.transcript(ui, &reading, e, si, open_file);
        self.confirm_undo(ui, t, e, si);
    }

    fn transcript(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, open_file: &mut Option<String>) {
        let mut acts: Vec<Act> = self.pending_edit.take().map(Act::Edit).into_iter().collect();
        let (think, expand, compact, cw) = (e.set.show_thinking, e.set.expand_tools, e.set.compact_tools, t.layout.reading_width(e.set.chat_width));
        for a in Agent::ALL {
            if self.names[a.i()].len() != e.models[a.i()].len() {
                self.names[a.i()] = e.models[a.i()].clone();
            }
        }
        let team = e.team();
        self.team = team.clone();
        let s = &e.sessions[si];
        if s.items.is_empty() {
            let h = ui.available_height();
            ui.add_space((h * 0.3).max(10.0));
            ui.vertical_centered(|ui| {
                ui.horizontal(|ui| {
                    let w = ui.available_width();
                    ui.add_space(w / 2.0 - 16.0);
                    let (r, _) = ui.allocate_exact_size(vec2(32.0, 20.0), Sense::hover());
                    let n = team.len() as f32;
                    for (k, a) in team.iter().enumerate() {
                        ui.painter().circle_filled(r.center() + vec2((k as f32 - (n - 1.0) / 2.0) * 12.0, 0.0), 9.0, t.agent(*a).gamma_multiply(if k == 0 { 1.0 } else { 0.85 }));
                    }
                });
                ui.add_space(8.0);
                if s.cfg.talk {
                    ui.label(RichText::new("What's on your mind?").font(t.b(7.0)));
                    ui.label(txt("Talk it through with everyone. Switch to Code when you are ready to build.", t, -1.0, t.muted));
                } else {
                    ui.label(RichText::new("What are we working on?").font(t.b(7.0)));
                    ui.label(txt(&s.cwd, t, -1.0, t.muted));
                }
            });
            return;
        }
        let mut area = ScrollArea::vertical().id_salt(("chat", &s.id)).auto_shrink([false, false]).stick_to_bottom(!self.find.open);
        if self.top {
            area = area.vertical_scroll_offset(0.0);
        } else if std::mem::take(&mut self.jump) {
            area = area.vertical_scroll_offset(1e9);
        }
        area.show(ui, |ui| {
            let full = ui.available_width();
            let board = t.layout == Template::Mosaic;
            let size = s.items.len();
            if !self.grouped.as_ref().is_some_and(|(rev,len,b,_)| (*rev,*len,*b) == (s.grouping_revision,size,board)) {
                let groups = if board {layout::board_groups(&s.items)} else {groups(&s.items)};
                self.grouped = Some((s.grouping_revision,size,board,Arc::new(groups)));
            }
            let gs = self.grouped.as_ref().unwrap().3.clone();
            ui.add_space(14.0);
            for g in gs.iter() {
                // As many side by side as stay readable, the rest below them.
                // Replies read one under another, like a group chat; only the board sets them side by side.
                let n = if let Group::Many(v) = g { v.len() } else { 1 };
                let cols = if t.layout != Template::Mosaic { 1 } else { n.min(((full - 40.0) / 310.) as usize).max(1) };
                let cols = if n == 4 && cols == 3 { 2 } else { cols };
                let wide = cols > 1;
                let w = if wide { (full - 40.0).min(cw * 0.95 * cols as f32) } else { (full - 40.0).min(cw) };
                let (key, idx): (&str, std::borrow::Cow<'_, [usize]>) = match g {
                    Group::One(i) => (&s.items[*i].id, std::slice::from_ref(i).into()),
                    Group::Turn(_, v) => (&s.items[v[0]].id, v.as_slice().into()),
                    Group::Many(v) => {
                        let all: Vec<usize> = v.iter().flat_map(|x| x.1.iter().copied()).collect();
                        (&s.items[*all.iter().min().unwrap()].id, all.into())
                    }
                };
                let live = idx.iter().any(|i| s.items[*i].live) || idx.last().is_some_and(|l| *l + 1 >= s.items.len());
                let target = self.find.goto.is_some_and(|g| idx.contains(&g));
                let found = self.find.open && self.find.hits.get(self.find.cur).is_some_and(|h| idx.contains(h));
                let rev = idx.iter().map(|i| s.items[*i].rev as u64 + 1).sum::<u64>() + (self.epoch << 32);
                let top = ui.cursor().top();
                if let Some((h, hr)) = self.heights.get(key)
                    && *hr == rev
                    && !live
                    && !target
                    && !ui.clip_rect().expand(400.0).y_range().intersects(Rangef::new(top, top + h))
                {
                    ui.allocate_space(vec2(full, *h));
                    continue;
                }
                let key = key.to_string();
                let r = ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(((full - w) / 2.0).max(0.0));
                    ui.vertical(|ui| {
                        ui.set_width(w);
                        ui.spacing_mut().item_spacing.x = 8.0;
                        match g {
                            Group::One(i) => self.user(ui, t, s, *i, &mut acts),
                            Group::Turn(a, v) => self.styled_turn(ui, t, s, *a, v, think, expand, compact, &mut acts),
                            Group::Many(all) if cols == 1 => {
                                let mut all = all.clone();
                                all.sort_by_key(|x| x.1[0]);
                                for (r, (ag, v)) in all.iter().enumerate() {
                                    if r > 0 {
                                        ui.add_space(t.gap * 2.2);
                                    }
                                    self.styled_turn(ui, t, s, *ag, v, think, expand, compact, &mut acts);
                                }
                            }
                            Group::Many(all) => {
                                let each = (w - 28.0 * (cols - 1) as f32) / cols as f32;
                                for (r, line) in all.chunks(cols).enumerate() {
                                    if r > 0 {
                                        ui.add_space(t.gap * 2.0);
                                    }
                                    ui.horizontal_top(|ui| {
                                        ui.spacing_mut().item_spacing.x = 0.0;
                                        for (n, (ag, v)) in line.iter().enumerate() {
                                            if n > 0 {
                                                ui.add_space(28.0);
                                            }
                                            ui.vertical(|ui| {
                                                ui.set_width(each);
                                                ui.spacing_mut().item_spacing.x = 8.0;
                                                self.styled_turn(ui, t, s, *ag, v, think, expand, compact, &mut acts);
                                            });
                                        }
                                    });
                                }
                            }
                        }
                        ui.add_space(t.gap * 2.2);
                    });
                });
                self.heights.insert(key, (r.response.rect.height(), rev));
                if found {
                    let l = r.response.rect.left() + ((full - w) / 2.0).max(0.0);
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
            // Work that has not produced anything yet.
            for a in Agent::ALL {
                let r = &s.run[a.i()];
                if r.state == State::Idle || s.items.iter().rev().any(|x| x.author == a.author() && x.turn == r.turn_no()) {
                    continue;
                }
                ui.horizontal(|ui| {
                    ui.add_space(((full - (full - 40.0).min(cw)) / 2.0).max(0.0));
                    self.header(ui, t, s, a, true);
                    if icon(ui, t, ic::STOP, &format!("Stop {}", a.name())).clicked() {
                        acts.push(Act::Stop(a));
                    }
                });
                ui.add_space(8.0);
            }
            let w = (full - 40.0).min(cw);
            ui.horizontal(|ui| {
                ui.add_space(((full - w) / 2.0).max(0.0));
                ui.vertical(|ui| {
                    ui.set_width(w);
                    if let Some(a) = super::project::plan_card(ui, t, s, &mut self.plan_answers) {
                        acts.push(Act::Plan(a));
                    }
                });
            });
            ui.add_space(8.0);
        });
        for a in acts {
            match a {
                Act::Toggle(id) => {
                    if !self.open.remove(&id) {
                        self.open.insert(id);
                    }
                    self.epoch += 1;
                }
                Act::OpenFile(p) => *open_file = Some(p),
                Act::Undo(a, turn) => self.undo = Some((a, turn)),
                Act::Pin(item, on) => {
                    let id = e.sessions[si].id.clone();
                    e.pin(&id, &item, on);
                    self.epoch += 1;
                }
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
                Act::Link(l) => {
                    let local = !l.contains("://") && !l.starts_with("mailto:");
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
        let m = Modal::new(Id::unique("undo-turn")).show(ui.ctx(), |ui| {
            ui.set_width(440.0);
            ui.label(strong(format!("Undo {}'s changes?", a.name()), t, 2.0));
            ui.add(Label::new(txt("These go back to how they were before that turn. A file someone changed again since is left as it is.", t, -0.5, t.muted)).wrap());
            ui.add_space(6.0);
            ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                for f in &c.files {
                    ui.label(RichText::new(f).font(t.mono()).color(t.text));
                }
            });
            if busy {
                ui.label(txt(format!("Stop {} first.", a.name()), t, -0.5, t.warn));
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!busy, |ui| go = danger(ui, t, "Undo").clicked());
                if plain(ui, t, "Cancel").clicked() {
                    self.undo = None;
                }
            });
        });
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
                let r = ui.add(TextEdit::singleline(&mut self.find.q).id(Id::unique("find-in-chat")).hint_text("Find in this chat").desired_width(260.0));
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
        let pins: Vec<(usize, &Item)> = s.items.iter().enumerate().filter(|(_, it)| s.cfg.pinned.contains(&it.id)).collect();
        if pins.is_empty() {
            return;
        }
        let mut go = None;
        Panel::top("pins").show_separator_line(false).frame(Frame::new().fill(t.bg).inner_margin(Margin { left: 20, right: 20, top: 6, bottom: 4 })).show(ui, |ui| {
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
        let pinned = s.cfg.pinned.contains(&it.id);
        match &it.body {
            Body::Text { text, to, files, .. } => {
                let resp = Frame::new()
                    .fill(if matches!(t.layout, Template::Folio | Template::Relay) {t.bg} else {t.raised})
                    .stroke(if t.layout == Template::Index { Stroke::new(1.,t.line) } else { Stroke::NONE })
                    .corner_radius(if t.layout == Template::Relay {CornerRadius::same(18)} else {t.r()})
                    .inner_margin(Margin::symmetric(14, 10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.label(strong("You", t, -1.0));
                            let to = to.unwrap_or_default();
                            let col = if to.many() { t.muted } else { to.agents().first().map_or(t.muted, |a| t.agent(*a)) };
                            ui.label(txt(format!("to {}", to.label()), t, -2.0, col));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.label(txt(util::ago(it.ts), t, -2.5, t.muted));
                                if pinned {
                                    ui.label(txt(ic::PUSH_PIN, t, -1.0, t.accent)).on_hover_text("Pinned: the agents are given it with every message");
                                }
                            });
                        });
                        let font = match t.layout {
                            Template::Folio => FontId::new(t.size+3.,FontFamily::Name("editorial".into())),
                            Template::Console => t.mono(), _ => t.f(0.5)
                        };
                        ui.add(Label::new(RichText::new(text).font(font).line_height(Some((t.size * 1.57).round()))).wrap().selectable(true));
                        if !files.is_empty() {
                            ui.horizontal_wrapped(|ui| {
                                for f in files {
                                    match self.thumb(ui.ctx(), f) {
                                        Some(tex) => {
                                            ui.add(Image::new(&tex).max_height(96.0).corner_radius(t.r_small())).on_hover_text(util::rel(f, cwd));
                                        }
                                        None => {
                                            ui.label(txt(format!("{} {}", ic::PAPERCLIP, util::rel(f, cwd)), t, -2.0, t.muted));
                                        }
                                    }
                                }
                            });
                        }
                    })
                    .response;
                resp.context_menu(|ui| {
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
            }
            Body::Notice { text, error } => self.notice(ui, t, text, *error),
            _ => {}
        }
    }

    fn notice(&self, ui: &mut Ui, t: &Theme, text: &str, error: bool) {
        let col = if error { t.bad } else { t.muted };
        ui.horizontal_top(|ui| {
            ui.label(RichText::new(if error { ic::WARNING_CIRCLE } else { ic::INFO }).size(15.0).color(col));
            ui.add(Label::new(txt(text, t, -1.0, col)).wrap().selectable(true));
        });
    }

    fn header(&self, ui: &mut Ui, t: &Theme, s: &crate::engine::Session, a: Agent, live: bool) {
        ui.horizontal(|ui| {
            if t.layout != Template::Folio || live || ui.available_width() < 430. {
                let mark = match a { Agent::Claude => ic::ASTERISK, Agent::Codex => ic::HEXAGON, _ => ic::CIRCLE };
                if live {
                    let (r,_) = ui.allocate_exact_size(vec2(14.,18.), Sense::hover());
                    dot(ui,t,r.center(),t.accent,true);
                } else if t.layout != Template::Relay { ui.label(txt(mark,t,0.,t.muted)); }
                let font = if t.layout == Template::Console { t.mono() } else { t.b(0.) };
                ui.label(RichText::new(a.name()).font(font).color(t.text));
            }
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
                ui.label(txt(format!("{w} · {}", if secs >= 60 { format!("{}m {:02}s", secs / 60, secs % 60) } else { format!("{secs}s") }), t, -2.0, t.muted));
                ui.ctx().request_repaint_after_secs(1.0);
            }
        });
    }

    #[allow(clippy::too_many_arguments)]
    fn turn(&mut self, ui: &mut Ui, t: &Theme, s: &crate::engine::Session, a: Agent, v: &[usize], think: bool, expand: bool, compact: bool, acts: &mut Vec<Act>) {
        ui.spacing_mut().item_spacing.y = if t.gap < 6.0 { 4.0 } else { 6.0 };
        let live = s.busy(a) && s.items[v[0]].turn == s.run[a.i()].turn_no();
        let resp = ui
            .horizontal(|ui| {
                self.header(ui, t, s, a, live);
                if t.layout == Template::Mosaic {
                    let key = &s.items[v[0]].id;
                    let closed = self.folded_cards.contains(key);
                    if icon(ui,t,if closed {ic::CARET_DOWN} else {ic::CARET_UP},if closed {"Expand reply"} else {"Collapse reply"}).clicked() {
                        if closed {self.folded_cards.remove(key);} else {self.folded_cards.insert(key.clone());}
                        self.reset_heights();
                    }
                }
                // The model that answered, not the one that was asked for.
                if let Some(m) = v.iter().rev().map(|i| &s.items[*i].model).find(|m| !m.is_empty()) {
                    ui.label(txt(model_name(&self.names[a.i()], m), t, -2.0, t.muted)).on_hover_text(m);
                }
                if live && icon(ui, t, ic::STOP, &format!("Stop {}", a.name())).clicked() {
                    acts.push(Act::Stop(a));
                }
                let turn = s.items[v[0]].turn;
                if let Some(c) = s.checkpoints.iter().find(|c| c.agent == a && c.turn == turn && c.post.is_some() && !c.files.is_empty()).filter(|_| !live) {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if c.undone {
                            ui.label(txt(format!("{} Undone", ic::ARROW_COUNTER_CLOCKWISE), t, -2.0, t.muted));
                        } else {
                            let n = c.files.len();
                            let r = ui.add(Button::new(txt(format!("{} Undo", ic::ARROW_COUNTER_CLOCKWISE), t, -2.0, t.muted)).fill(Color32::TRANSPARENT));
                            if r.on_hover_text(format!("Put back the {n} file{} {} changed in this turn", if n == 1 { "" } else { "s" }, a.name())).clicked() {
                                acts.push(Act::Undo(a, turn));
                            }
                        }
                    });
                }
            })
            .response;

        let said = v.iter().rev().find(|i| matches!(s.items[**i].body, Body::Text { peer: false, .. })).map(|i| s.items[*i].id.clone());
        let pinned = said.as_ref().is_some_and(|x| s.cfg.pinned.contains(x));
        resp.interact(Sense::click()).on_hover_cursor(CursorIcon::Default).context_menu(|ui| {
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
            if !live {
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
        if pinned {
            ui.label(txt(format!("{} Pinned", ic::PUSH_PIN), t, -2.0, t.accent)).on_hover_text("The agents are given it with every message");
        }
        if t.layout == Template::Mosaic && self.folded_cards.contains(&s.items[v[0]].id) {return;}
        for g in steps(&s.items, v, think, expand, compact) {
            if g.len() == 1 {
                self.item(ui, t, &s.items[g[0]], a, think, expand, acts);
                continue;
            }
            let id = format!("steps {}", s.items[g[0]].id);
            let open = self.open.contains(&id);
            let now = live && g.last() == v.last();
            let (title, counts) = used(&s.items, &g);
            let mut tools = g.iter().filter_map(|i| if let Body::Tool { name, title, .. } = &s.items[*i].body { Some((name, title)) } else { None });
            let (ic, name, title) = match (tools.next(), tools.next()) {
                // Just the one, so there is room to say what it was.
                (Some((n, what)), None) => (tool_icon(n), n.as_str(), what),
                (None, _) => (ic::BRAIN, "Thought it through", &String::new()),
                _ => (ic::STACK, "Used", &title),
            };
            if fold(ui, t, &id, ic, name, title, open, now.then_some(ToolState::Running), counts) {
                acts.push(Act::Toggle(id));
            }
            if open {
                indent(ui, t, |ui| {
                    for i in &g {
                        self.item(ui, t, &s.items[*i], a, think, expand, acts);
                    }
                });
            } else if now {
                // What it is doing this moment.
                let running = g.iter().rev().filter(|i| matches!(&s.items[**i].body, Body::Tool { state: ToolState::Running, .. })).take(3);
                let mut show: Vec<usize> = running.copied().collect();
                show.reverse();
                if show.is_empty() {
                    show.extend(g.last());
                }
                for i in show {
                    self.item(ui, t, &s.items[i], a, think, expand, acts);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn item(&mut self, ui: &mut Ui, t: &Theme, it: &Item, a: Agent, think: bool, expand: bool, acts: &mut Vec<Act>) {
        match &it.body {
            Body::Text { text, to, peer, .. } => {
                if *peer {
                    let to = to.unwrap_or_default().label();
                    Frame::new().fill(t.tint(t.agent(a), 0.08)).corner_radius(t.r()).inner_margin(Margin::symmetric(12, 8)).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(txt(format!("{} to {to}", ic::CHATS), t, -2.0, t.muted));
                        let b = self.blocks(it, text);
                        if let Some(md::Click::Link(l)) = md::show(ui, t, &b, t.text) {
                            acts.push(Act::Link(l));
                        }
                    });
                    return;
                }
                let b = self.blocks(it, text);
                if let Some(md::Click::Link(l)) = ui.push_id(&it.id, |ui| md::show(ui, t, &b, t.text)).inner {
                    acts.push(Act::Link(l));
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
                let label = if it.live { "Thinking" } else { "Thought it through" };
                let first = text.trim().lines().next().unwrap_or("").replace("**", "");
                if fold(ui, t, &it.id, ic::BRAIN, label, &first, open, None, None) {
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
                if fold(ui, t, &it.id, tool_icon(name), name, title, open, Some(*state), c) {
                    acts.push(Act::Toggle(it.id.clone()));
                }
                if open {
                    indent(ui, t, |ui| {
                        for d in diffs {
                            ui.horizontal(|ui| {
                                if ui.add(Label::new(RichText::new(&d.path).font(t.mono()).color(t.accent)).sense(Sense::click())).on_hover_text("Open file").clicked() {
                                    acts.push(Act::OpenFile(d.path.clone()));
                                }
                            });
                            diff_view(ui, t, &d.diff, &it.id, 320.0);
                        }
                        if diffs.is_empty() && !input.is_empty() && input != title {
                            pre(ui, t, input, ("in", &it.id), 180.0, t.text);
                        }
                        if !output.trim().is_empty() {
                            pre(ui, t, output.trim_end(), ("out", &it.id), 260.0, if *state == ToolState::Failed { t.bad } else { t.muted });
                        }
                    });
                }
            }
            Body::Notice { text, error } => self.notice(ui, t, text, *error),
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
                    let img = img.to_rgba8();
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
        Frame::new().fill(t.panel).stroke(Stroke::new(1.0, t.line)).corner_radius(t.r()).inner_margin(Margin::symmetric(14, 10)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(glyph).size(16.0).color(t.accent));
                ui.add(Label::new(RichText::new(title).font(t.b(0.0)).color(t.text)).truncate());
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(ui, t, ic::DOWNLOAD_SIMPLE, "Save as").clicked()
                        && let Some(to) = rfd::FileDialog::new().set_file_name(format!("{}.{}", title, path.extension().and_then(|x| x.to_str()).unwrap_or("txt"))).save_file()
                    {
                        let _ = std::fs::copy(&path, to);
                    }
                    if icon(ui, t, ic::ARROW_SQUARE_OUT, "Open").clicked() {
                        let _ = open::that(&path);
                    }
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
                    ui.add(Image::new((tex.id(), size * scale)).corner_radius(t.r_small()));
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

    fn composer(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let full = ui.available_width();
        let w = full.min(t.layout.reading_width(e.set.chat_width) + 40.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.add_space((full - w) / 2.0);
            ui.vertical(|ui| {
                ui.set_width(w);
                ui.spacing_mut().item_spacing.x = 8.0;
                self.approvals(ui, t, e, si);
                self.waiting(ui, t, e, si);
                self.queue(ui, t, e, si);
                self.copies(ui, t, e, si);
                self.status(ui, t, e, si);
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
        if n == 0 && !ready {
            return;
        }
        let what = if n > 0 {
            format!("{}  {} waiting for your answer", ic::QUESTION, if n == 1 { "A question is".to_string() } else { format!("{n} questions are") })
        } else {
            format!("{}  The plan is ready for your approval", ic::CHECK_CIRCLE)
        };
        let col = t.accent;
        let r = Frame::new().fill(t.tint(col, 0.14)).corner_radius(t.r()).inner_margin(Margin::symmetric(12, 7)).show(ui, |ui| {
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
        }
        ui.add_space(6.0);
    }

    /// Who is working, in one quiet line.
    fn status(&self, ui: &mut Ui, t: &Theme, e: &Engine, si: usize) {
        let s = &e.sessions[si];
        let busy: Vec<Agent> = Agent::ALL.into_iter().filter(|a| s.busy(*a)).collect();
        if busy.is_empty() {
            return;
        }
        let r = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.add_space(4.0);
            for (k, a) in busy.iter().enumerate() {
                let r = &s.run[a.i()];
                if k > 0 {
                    ui.label(txt("·", t, -1.5, t.muted));
                }
                let (rect, _) = ui.allocate_exact_size(vec2(10.0, 16.0), Sense::hover());
                dot(ui, t, rect.center(), t.agent(*a), true);
                ui.label(txt(a.name(), t, -1.5, t.text));
                let secs = r.started.map_or(0, |x| x.elapsed().as_secs());
                let what = if s.approvals.iter().any(|p| p.agent == *a) {
                    "needs your approval".to_string()
                } else if let Some(o) = r.asking {
                    format!("waiting for {}", o.name())
                } else if let Some(now) = s.todos[a.i()].iter().find(|x| x.1 == "in_progress") {
                    util::one_line(&now.0, 40)
                } else if secs >= 60 {
                    format!("{}m {:02}s", secs / 60, secs % 60)
                } else {
                    format!("{secs}s")
                };
                ui.label(txt(what, t, -1.5, t.muted));
            }
            if busy.iter().any(|a| s.cfg.target.includes(*a)) {
                ui.label(txt("· your next message will wait", t, -1.5, t.muted));
            }
        });
        // The full lists, for whoever wants them.
        r.response.on_hover_ui(|ui| {
            for a in &busy {
                let l = &s.todos[a.i()];
                let subs = s.run[a.i()].subs.len();
                ui.label(strong(format!("{}{}", a.name(), if subs > 0 { format!(" · {subs} helpers") } else { String::new() }), t, -1.0));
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
            _ => Some(format!("{}: turn {} of up to {}, {} next to finish", f.kind.label(), f.step + 1, f.max, f.expect.name())),
        });
        if let Some(line) = line {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.add_space(4.0);
                ui.label(RichText::new(ic::ARROWS_LEFT_RIGHT).size(13.0).color(t.muted));
                ui.label(txt(line, t, -1.5, t.muted));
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
            let heading = if interrupted_tasks == 0 { "Delegated tasks".to_string() } else { format!("Delegated tasks ({interrupted_tasks} interrupted)") };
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
                            let label = format!("{} · {} · {}", task.state.label(), task.to.name(), task.title);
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
                        Popup::menu(&r).width(560.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                            ui.set_width(560.0);
                            ui.label(strong(format!("{}'s changes", a.name()), t, 0.0));
                            ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                                for f in &ch {
                                    let k = format!("{}{}", f.status, f.path);
                                    ui.label(RichText::new(format!("{}  {}  +{} -{}", f.status, f.path, f.added, f.removed)).font(t.mono()).color(t.text));
                                    let d = self.copy_diffs.entry(k).or_insert_with(|| crate::copies::diff(c, &f.path)).clone();
                                    let body: String = d.lines().skip_while(|l| !l.starts_with("@@")).map(|l| format!("{l}\n")).collect();
                                    if !body.is_empty() {
                                        diff_view(ui, t, &body, &f.path, 260.0);
                                    }
                                }
                            });
                        });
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
            let m = Modal::new(Id::unique("discard-copy")).show(ui.ctx(), |ui| {
                ui.set_width(400.0);
                ui.label(strong(format!("Discard {}'s copy?", a.name()), t, 2.0));
                ui.add(Label::new(txt("Its folder and what it changed there are deleted. Your own folder is not touched. This can't be undone.", t, -0.5, t.muted)).wrap());
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    go = danger(ui, t, "Discard").clicked();
                    if plain(ui, t, "Cancel").clicked() {
                        self.discard = None;
                    }
                });
            });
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

    fn approvals(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize) {
        let id = e.sessions[si].id.clone();
        let mut decided = None;
        let n_all = e.sessions[si].approvals.len();
        // One at a time: each is a decision of its own.
        if let Some(p) = e.sessions[si].approvals.first_mut() {
            let col = t.agent(p.agent);
            Frame::new().fill(t.raised).stroke(Stroke::new(1.0, mix(t.line, col, 0.6))).corner_radius(t.r()).inner_margin(Margin::symmetric(14, 12)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if p.questions.is_empty() { ic::SHIELD_CHECK } else { ic::QUESTION }).size(16.0).color(col));
                    let lead = if p.questions.is_empty() { format!("{} wants to", p.agent.name()) } else { format!("{} asks", p.agent.name()) };
                    ui.label(strong(lead, t, 0.0));
                    if n_all > 1 {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| ui.label(txt(format!("{} more waiting", n_all - 1), t, -2.0, t.muted)));
                    }
                });
                if p.questions.is_empty() {
                    ui.add(Label::new(txt(&p.title, t, 0.0, t.text)).wrap());
                    if !p.detail.trim().is_empty() && p.detail.trim() != p.title.trim() {
                        pre(ui, t, p.detail.trim(), ("appr", &id), 200.0, t.muted);
                    }
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        if primary(ui, t, "Allow once").clicked() {
                            decided = Some(Decision::Allow);
                        }
                        let can_session = p.agent == Agent::Codex && !p.method.contains("elicitation") || p.raw["permission_suggestions"].as_array().is_some_and(|a| !a.is_empty());
                        if can_session && plain(ui, t, "Allow for this chat").clicked() {
                            decided = Some(Decision::AllowSession);
                        }
                        if plain(ui, t, "Deny").clicked() {
                            decided = Some(Decision::Deny);
                        }
                    });
                } else {
                    ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for (qn, q) in p.questions.iter_mut().enumerate() {
                            ui.add_space(4.0);
                            ui.add(Label::new(txt(&q.text, t, 0.0, t.text)).wrap());
                            for (n, (l, d)) in q.options.clone().iter().enumerate() {
                                let on = q.picked.contains(&n);
                                if ui.push_id((qn, n), |ui| choice(ui, t, on, l, d, col)).inner {
                                    if q.multi {
                                        if on { q.picked.retain(|x| *x != n) } else { q.picked.push(n) }
                                    } else {
                                        q.picked = vec![n];
                                    }
                                }
                            }
                            ui.add(TextEdit::singleline(&mut q.other).id_salt(("other", qn)).hint_text("Something else").desired_width(f32::INFINITY));
                        }
                    });
                    let ready = p.questions.iter().all(|q| !q.picked.is_empty() || !q.other.trim().is_empty());
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(ready, |ui| {
                            if primary(ui, t, "Send answer").clicked() {
                                decided = Some(Decision::Answers(p.questions.clone()));
                            }
                        });
                        if plain(ui, t, "Skip").clicked() {
                            decided = Some(Decision::Deny);
                        }
                    });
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
        self.suggest(ui, t, e, si, edit_id);
        let (on_enter, busy) = (e.set.send_on_enter, e.sessions[si].any_busy());
        let team = e.team();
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
        let border = if focused { mix(t.line, t.accent, 0.6) } else { t.line };
        Frame::new().fill(if t.layout==Template::Console {t.panel} else {t.raised}).stroke(Stroke::new(1.0, border)).corner_radius(CornerRadius::same(match t.layout {Template::Relay=>22, Template::Console=>2, Template::Folio=>6, _=>(t.radius+3.) as u8})).inner_margin(Margin { left: 12, right: 10, top: 10, bottom: 8 }).show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some((_, undo)) = &mut self.editing {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    ui.label(txt(format!("{} Editing a message to send it again", ic::PENCIL_SIMPLE), t, -1.5, t.accent));
                    ui.add_space(6.0);
                    toggle(ui, t, undo, "Undo the agents' changes made since");
                    ui.label(txt("Undo the agents' changes made since", t, -1.5, t.muted));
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
                        if r.on_hover_text(format!("{}\nClick to remove", util::base_name(f))).clicked() {
                            rm = Some(n);
                        }
                    }
                });
                if let Some(n) = rm {
                    e.sessions[si].attach.remove(n);
                }
            }
            let s = &mut e.sessions[si];
            let hint = if util::design_preview() {
                "Add a design note…".into()
            } else if s.cfg.talk {
                format!("Talk with {}", s.cfg.target.label())
            } else {
                format!("Message {}", s.cfg.target.label())
            };
            ScrollArea::vertical().id_salt("composer-scroll").max_height(220.0).show(ui, |ui| {
                let r = ui.add(
                    TextEdit::multiline(&mut s.draft)
                        .id(edit_id)
                        .frame(Frame::NONE)
                        .background_color(Color32::TRANSPARENT)
                        .hint_text(txt(hint, t, 0.0, t.muted))
                        .desired_rows(if t.layout==Template::Console {1} else {2})
                        .desired_width(f32::INFINITY),
                );
                if std::mem::take(&mut self.focus) {
                    r.request_focus();
                }
            });
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let mut mode = e.sessions[si].cfg.talk;
                if segmented(ui, t, "talk-or-code", &mut mode, &[(true, "Talk", t.text), (false, "Code", t.text)]) {
                    // A conversation that never had a project needs one to work on code.
                    if !mode && util::is_talk_dir(&e.sessions[si].cwd) {
                        if let Some(p) = rfd::FileDialog::new().set_title("Choose the project to work on").pick_folder() {
                            e.move_to(&id, &p.to_string_lossy());
                        }
                    } else {
                        e.set_talk(&id, mode);
                    }
                    e.mark(&id);
                }
                let s = &mut e.sessions[si];
                if icon(ui, t, ic::PAPERCLIP, "Attach files").clicked()
                    && let Some(f) = rfd::FileDialog::new().set_directory(&s.cwd).pick_files()
                {
                    s.attach.extend(f.into_iter().map(|p| p.to_string_lossy().to_string()));
                }
                let mut tg = s.cfg.target;
                if targets(ui, t, &team, &mut tg) {
                    s.cfg.target = tg;
                    e.mark(&id);
                }
                if !team.is_empty() {
                    self.flow_menu(ui, t, e, si);
                }
                if icon_on(ui,t,ic::SLIDERS_HORIZONTAL,"Model and connection controls",self.model_controls).clicked() {self.model_controls ^= true;}
                if team.len() > 1 && self.model_controls && !e.sessions[si].cfg.talk {
                    let s = &mut e.sessions[si];
                    let on = s.cfg.separate;
                    let r = ui.add(Button::new(txt(format!("{}  Separate copies", ic::GIT_FORK), t, -1.0, if on { t.accent } else { t.muted })).fill(if on { t.hover() } else { Color32::TRANSPARENT }));
                    let tip = "Each agent works in a copy of the project of its own, so they cannot get in each other's way. You keep the version you prefer. Needs a Git repository";
                    if r.on_hover_text(tip).clicked() {
                        s.cfg.separate = !on;
                        e.mark(&id);
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let s = &e.sessions[si];
                    let can = !s.draft.trim().is_empty() || !s.attach.is_empty();
                    if can && s.attach.is_empty() && !s.cfg.target.many() && self.editing.is_none()
                        && let Some(agent) = s.cfg.target.agents().first().copied().filter(|a| s.busy(*a))
                        && plain(ui, t, "Steer").on_hover_text("Send the draft as a correction to this agent's current turn").clicked()
                    {
                        steer = Some(agent);
                    }
                    if busy && !can {
                        if round(ui, t, ic::STOP, "Stop everyone (Esc)", t.bad).clicked() {
                            e.stop(&id);
                        }
                    } else {
                        let tip = if busy { "Send when they finish" } else { "Send" };
                        ui.add_enabled_ui(can, |ui| send |= round(ui, t, ic::ARROW_UP, tip, t.accent).clicked());
                        if busy && icon(ui, t, ic::STOP, "Stop everyone (Esc)").clicked() {
                            e.stop(&id);
                        }
                    }
                });
            });
            let target=e.sessions[si].cfg.target;
            let mut tuning=egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(),ui.make_persistent_id(("model-tuning",&id)),false);
            tuning.set_open(self.model_controls);
            tuning.show_body_unindented(ui,|ui|{ui.horizontal_wrapped(|ui|{
                for a in team.iter().copied().filter(|a| target.includes(*a)) {agent_chip(ui,t,e,si,a);}
                let mut selected = None;
                let active = e.sessions[si].cfg.target.agents();
                let api = active.first().copied().filter(|a| active.len() == 1 && a.api().is_some());
                ComboBox::from_id_salt(("direct-provider", &id)).selected_text(api.map_or("API provider", Agent::name)).show_ui(ui, |ui| {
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
            });});
        });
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
        let team = e.team();
        let s = &mut e.sessions[si];
        let g = match s.cfg.flow {
            Flow::Chat => ic::CHAT_CIRCLE,
            Flow::Parallel => ic::COLUMNS,
            Flow::Discuss => ic::CHATS,
            Flow::Review => ic::GIT_PULL_REQUEST,
            Flow::Plan => ic::CHATS,
        };
        let r = ui.add(Button::new(txt(format!("{g}  {}  {}", s.cfg.flow.label(), ic::CARET_DOWN), t, -1.0, t.muted)).fill(Color32::TRANSPARENT));
        let mut ch = false;
        Popup::menu(&r).width(310.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(310.0);
            for f in Flow::ALL {
                if choice(ui, t, s.cfg.flow == f, f.label(), f.hint(), t.accent) {
                    if f == Flow::Plan && s.cfg.flow != Flow::Plan && !team.is_empty() { s.cfg.target = Target::of(&team); }
                    s.cfg.flow = f;
                    ch = true;
                }
            }
            if s.cfg.flow != Flow::Parallel {
                ui.separator();
                row(ui, t, match s.cfg.flow { Flow::Discuss => "Speaks first", Flow::Plan => "Combines the plan", _ => "Builds" }, "", |ui| {
                    let who = s.cfg.target.agents();
                    let opts: Vec<(Agent, &str, Color32)> = who.iter().map(|a| (*a, a.name(), t.agent(*a))).collect();
                    if !who.contains(&s.cfg.lead) {
                        s.cfg.lead = who[0];
                    }
                    ch |= segmented(ui, t, "lead", &mut s.cfg.lead, &opts);
                });
                if s.cfg.flow != Flow::Plan { row(ui, t, "Rounds at most", "", |ui| {
                    ch |= ui.add(DragValue::new(&mut s.cfg.rounds).range(1..=12)).changed();
                }); }
            }
        });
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
        Frame::new().fill(t.raised).stroke(Stroke::new(1.0, t.line)).corner_radius(t.r()).inner_margin(Margin::same(6)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            for (n, (l, d)) in opts.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
                if n == self.pick || resp.hovered() {
                    ui.painter().rect_filled(rect, t.r_small(), t.hover());
                }
                let p = ui.painter().with_clip_rect(rect);
                let r = p.text(rect.left_center() + vec2(8.0, 0.0), Align2::LEFT_CENTER, l.trim(), FontId::new(t.code_size, FontFamily::Monospace), t.text);
                p.text(pos2(r.right() + 12.0, rect.center().y), Align2::LEFT_CENTER, d, t.f(-2.0), t.muted);
                if resp.clicked() {
                    take = Some(n);
                }
            }
        });
        ui.add_space(6.0);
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
    let (r, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let on = ui.is_enabled();
    let fill = if !on { t.line } else if resp.hovered() { mix(col, t.text, 0.15) } else { col };
    ui.painter().circle_filled(r.center(), 15.0, fill);
    ui.painter().text(r.center(), Align2::CENTER_CENTER, g, FontId::proportional(16.0), if on { t.on(col) } else { t.muted });
    resp.widget_info(|| WidgetInfo::labeled(Role::Button, on, tip));
    resp.on_hover_text(tip)
}

/// Who a message goes to. A click picks one; the menu and Ctrl+click pick several.
pub fn targets(ui: &mut Ui, t: &Theme, team: &[Agent], cur: &mut Target) -> bool {
    let before = *cur;
    let all = Target::of(team);
    let mut opts: Vec<(Target, &str, Color32)> = team.iter().map(|a| (a.target(), a.name(), t.agent(*a))).collect();
    if team.len() > 1 {
        opts.insert(0, (all, if team.len() == 2 { "Both" } else { "All" }, t.text));
    }
    if team.len() > 4 || team.len() > 2 && ui.available_width() < 540. {
        let names = cur.agents();
        let label = if names.len() == 1 { names[0].name().to_owned() } else { format!("{} agents", names.len()) };
        ComboBox::from_id_salt("team-targets").selected_text(label).show_ui(ui, |ui| {
            if ui.selectable_label(*cur == all,"Everyone").clicked() { *cur = all; }
            for &a in team {
                ui.horizontal(|ui| {
                    let mut enabled = cur.includes(a);
                    if ui.checkbox(&mut enabled,a.name()).changed() { *cur = cur.toggled(a); }
                    if ui.small_button("Only").clicked() { *cur = a.target(); ui.close(); }
                });
            }
        });
        return *cur != before;
    }
    let font = t.f(-1.0);
    let widths: Vec<f32> = opts.iter().map(|o| ui.painter().layout_no_wrap(o.1.into(), font.clone(), t.text).size().x + 20.0).collect();
    let (rect, _) = ui.allocate_exact_size(vec2(widths.iter().sum::<f32>() + 6.0, 28.0), Sense::hover());
    ui.painter().rect_filled(rect, t.r_small(), t.panel);
    let mut x = rect.left() + 3.0;
    for (i, o) in opts.iter().enumerate() {
        let r = Rect::from_min_size(pos2(x, rect.top()), vec2(widths[i], 28.0));
        x += widths[i];
        let resp = ui.interact(r, ui.scope_id().with(("target", i)), Sense::click());
        let on = if o.0.many() { *cur == o.0 } else { cur.includes(o.0.agents()[0]) && (*cur != all || team.len() == 1) };
        let h = anim(ui, t, resp.id, on);
        ui.painter().rect_filled(r.shrink2(vec2(1.0, 3.0)), CornerRadius::same((t.radius * 0.55) as u8), t.hover().gamma_multiply(h));
        ui.painter().text(r.center(), Align2::CENTER_CENTER, o.1, font.clone(), if on { o.2 } else if resp.hovered() { t.text } else { t.muted });
        resp.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, on, o.1));
        if resp.clicked() {
            *cur = if ui.input(|i| i.modifiers.command) && !o.0.many() { cur.toggled(o.0.agents()[0]) } else { o.0 };
        }
        resp.on_hover_text(if o.0.many() { "Send to everyone" } else { "Send to just this one. Ctrl+click adds or removes one" });
    }
    if team.len() > 2 {
        let r = icon(ui, t, ic::USERS_THREE, "Choose several");
        Popup::menu(&r).width(210.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
            ui.set_width(210.0);
            for a in team {
                if choice(ui, t, cur.includes(*a), a.name(), "", t.agent(*a)) {
                    *cur = cur.toggled(*a);
                }
            }
        });
    }
    // One chosen earlier may have been switched off since.
    let here = Target(cur.0 & all.0);
    if here.0 != 0 {
        *cur = here;
    }
    *cur != before
}

/// Model, effort and permission for one agent.
fn agent_chip(ui: &mut Ui, t: &Theme, e: &mut Engine, si: usize, a: Agent) {
    let id = e.sessions[si].id.clone();
    let cfg = e.sessions[si].cfg.of(a).clone();
    let models = e.models[a.i()].clone();
    let run = &e.sessions[si].run[a.i()];
    let def = default_label(e, a);
    let name = if cfg.model.is_empty() { def.clone() } else { model_name(&models, &cfg.model) };
    let effort = if cfg.effort.is_empty() { String::new() } else { format!(" · {}", cfg.effort) };
    let ctx = run.ctx;
    // Auto is not offered by every model; show what is really in force.
    let fell_back = a == Agent::Claude && cfg.perm == "auto" && !run.perm_live.is_empty() && run.perm_live != "auto";
    let talk = e.sessions[si].cfg.talk;
    let perm = if talk { "Talk only" } else if fell_back { "Ask (Auto unavailable here)" } else { perm_label(a, &cfg.perm) };
    let risky = !talk && matches!(cfg.perm.as_str(), "full" | "bypassPermissions");
    let label = format!("{name}{effort} · {perm}");
    let mut job = text::LayoutJob::default();
    let f = |c| text::TextFormat::simple(t.f(-2.0), c);
    job.append("●  ", 0.0, text::TextFormat::simple(t.f(-4.0), t.agent(a)));
    job.append(&format!("{name}{effort}  "), 0.0, f(t.muted));
    job.append(if risky { ic::SHIELD_WARNING } else { ic::SHIELD }, 0.0, f(if risky || fell_back { t.warn } else { t.muted }));
    job.append(&format!(" {perm} "), 0.0, f(if fell_back { t.warn } else { t.muted }));
    job.append(ic::CARET_DOWN, 0.0, f(t.muted));
    let r = ui.add(Button::new(job).fill(Color32::TRANSPARENT).min_size(vec2(0.0, 24.0)));
    r.widget_info(|| WidgetInfo::labeled(Role::Button, true, format!("{} settings: {label}", a.name())));
    let mut perm_new = None;
    let mut added = None;
    let extra = e.set.more_models[a.i()].clone();
    let mut new = cfg.clone();
    let pop = Popup::menu(&r);
    let pop = if super::hook("TANDEM_POPUP").is_some_and(|x| x == a.name()) { pop.open(true) } else { pop };
    pop.width(560.0).close_behavior(PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        ui.set_width(560.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(a.name()).font(t.b(0.0)).color(t.agent(a)));
            if ctx.1 > 0 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(txt(format!("{} of {} context", util::tokens(ctx.0), util::tokens(ctx.1)), t, -2.0, t.muted));
                    bar(ui, t, ctx.0 as f32 / ctx.1 as f32, t.agent(a), 80.0, 5.0);
                });
            }
        });
        ui.add_space(4.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(270.0);
                ui.label(txt("Model", t, -2.0, t.muted));
                ScrollArea::vertical().id_salt("m").max_height(360.0).show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let now = find_model(&models, &new.model).filter(|_| !new.model.is_empty()).map(|m| m.id.clone());
                    for m in &models {
                        let r = ui.scope(|ui| choice(ui, t, now.as_deref() == Some(&m.id), &m.name, &m.id, t.agent(a)));
                        r.response.on_hover_text(&m.desc);
                        if r.inner {
                            new.model = m.id.clone();
                        }
                    }
                    if models.is_empty() {
                        ui.label(txt(if a.api().is_some() { "Add a key and refresh models in Accounts, or enter a model below." } else { "Connecting…" }, t, -1.0, t.muted));
                    }
                    for m in extra.iter().filter(|m| find_model(&models, m).is_none()) {
                        if choice(ui, t, new.model == *m, m, "Added by you", t.agent(a)) {
                            new.model = m.clone();
                        }
                    }
                    let d = if a.api().is_some() { format!("{def}, from Accounts") } else if def == "Default model" { "From your CLI settings".to_string() } else { format!("{def}, from your CLI settings") };
                    if choice(ui, t, new.model.is_empty(), "Default", &d, t.agent(a)) {
                        new.model.clear();
                    }
                });
                let key = Id::unique(("more-model", a.i()));
                let mut typed = ui.data(|d| d.get_temp::<String>(key)).unwrap_or_default();
                let r = ui.add(TextEdit::singleline(&mut typed).id(key.with("edit")).hint_text("Other model id").desired_width(250.0)).on_hover_text("Type an exact model id and press Enter");
                if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && valid_model(typed.trim()) {
                    added = Some(typed.trim().to_string());
                    typed.clear();
                }
                ui.data_mut(|d| d.insert_temp(key, typed));
            });
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.set_width(262.0);
                ui.label(txt("Effort", t, -2.0, t.muted));
                let efforts = efforts(&models, &new.model);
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
                ui.add_space(6.0);
                ui.label(txt("Permission", t, -2.0, t.muted));
                for p in perms(a) {
                    if choice(ui, t, cfg.perm == p.0, p.1, p.2, if matches!(p.0, "full" | "bypassPermissions") { t.warn } else { t.agent(a) }) {
                        perm_new = Some(p.0);
                    }
                }
            });
        });
    });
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
    let mut run = false;
    for i in v {
        let b = &items[*i].body;
        if shown_as_message(b) || matches!(b, Body::Thinking { text } if !think || text.trim().is_empty()) {
            continue;
        }
        // Edits the user wants open stay on their own.
        let step = match b {
            Body::Thinking { .. } => compact,
            Body::Tool { diffs, .. } => compact && (diffs.is_empty() || !expand),
            _ => false,
        };
        match out.last_mut() {
            Some(g) if step && run => g.push(*i),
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
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::hover());
    let resp = ui.interact(rect, Id::unique(("fold", id)), Sense::click());
    let h = anim(ui, t, resp.id, resp.hovered());
    ui.painter().rect_filled(rect.expand2(vec2(6.0, 0.0)), t.r_small(), t.raised.gamma_multiply(h));
    let y = rect.center().y;
    match state {
        Some(ToolState::Running) => {
            let r = Rect::from_center_size(pos2(rect.left() + 8.0, y), Vec2::splat(13.0));
            Spinner::new().color(t.muted).paint_at(ui, r);
        }
        _ => {
            let col = if state == Some(ToolState::Failed) { t.bad } else { t.muted };
            ui.painter().text(pos2(rect.left() + 8.0, y), Align2::CENTER_CENTER, g, FontId::proportional(15.0), col);
        }
    }
    let n = ui.painter().text(pos2(rect.left() + 24.0, y), Align2::LEFT_CENTER, name, FontId::new(t.size - 1.0, bold()), t.text);
    let mut right = rect.right() - 18.0;
    ui.painter().text(pos2(rect.right() - 6.0, y), Align2::CENTER_CENTER, if open { ic::CARET_DOWN } else { ic::CARET_RIGHT }, FontId::proportional(12.0), t.muted.gamma_multiply(0.4 + 0.6 * h));
    if let Some((p, m)) = counts {
        let r = ui.painter().text(pos2(right, y), Align2::RIGHT_CENTER, format!("-{m}"), t.f(-2.0), t.bad);
        let r = ui.painter().text(pos2(r.left() - 5.0, y), Align2::RIGHT_CENTER, format!("+{p}"), t.f(-2.0), t.good);
        right = r.left() - 8.0;
    }
    let x = n.right() + 8.0;
    if right > x {
        let p = ui.painter().with_clip_rect(Rect::from_min_max(pos2(x, rect.top()), pos2(right, rect.bottom())).intersect(ui.clip_rect()));
        p.text(pos2(x, y), Align2::LEFT_CENTER, title, FontId::new(t.code_size - 0.5, FontFamily::Monospace), t.muted);
    }
    resp.widget_info(|| WidgetInfo::labeled(Role::DisclosureTriangle, true, format!("{name} {title}")));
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

fn pre(ui: &mut Ui, t: &Theme, s: &str, salt: impl std::hash::Hash + std::fmt::Debug, h: f32, col: Color32) {
    Frame::new().fill(t.panel).corner_radius(t.r_small()).inner_margin(Margin::symmetric(10, 8)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ScrollArea::vertical().id_salt(salt).max_height(h).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.add(Label::new(RichText::new(s).font(FontId::new(t.code_size - 0.5, FontFamily::Monospace)).color(col)).wrap().selectable(true));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    fn it(a: Author, turn: u64) -> Item {
        let mut i = Item::new(a, Body::Thinking { text: "x".into() });
        i.turn = turn;
        i
    }
    #[test]
    fn interleaved_turns_pair_up() {
        let v = vec![it(Author::User, 0), it(Author::Codex, 2), it(Author::Claude, 1), it(Author::Codex, 2), it(Author::Claude, 1)];
        assert_eq!(groups(&v), vec![Group::One(0), Group::Many(vec![(Agent::Claude, vec![2, 4]), (Agent::Codex, vec![1, 3])])]);
    }
    #[test]
    fn answers_to_one_message_pair_even_when_short() {
        let v = vec![it(Author::User, 0), it(Author::Codex, 1), it(Author::Claude, 1)];
        assert_eq!(groups(&v), vec![Group::One(0), Group::Many(vec![(Agent::Claude, vec![2]), (Agent::Codex, vec![1])])]);
        let v = vec![it(Author::User, 0), it(Author::Cursor, 1), it(Author::Claude, 1), it(Author::Grok, 1), it(Author::Claude, 2)];
        let side = Group::Many(vec![(Agent::Claude, vec![2]), (Agent::Grok, vec![3]), (Agent::Cursor, vec![1])]);
        assert_eq!(groups(&v), vec![Group::One(0), side, Group::Turn(Agent::Claude, vec![4])]);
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
        assert_eq!(g, vec![vec![0, 1, 3, 4, 5], vec![6], vec![7]]);
        assert_eq!(used(&v, &g[0]), ("Run ×2 · Read · Edit · 1 failed".into(), Some((2, 1))));
        assert_eq!(steps(&v, &all, false, false, true)[0], [1, 3, 4, 5]);
        assert_eq!(steps(&v, &all, true, true, true)[..2], [vec![0, 1, 3, 4], vec![5]]);
        assert!(steps(&v, &all, true, false, false).iter().all(|g| g.len() == 1));
    }
    #[test]
    fn taking_turns_stays_in_order() {
        let v = vec![it(Author::User, 0), it(Author::Claude, 1), it(Author::Claude, 1), it(Author::Codex, 2), it(Author::Claude, 3)];
        assert_eq!(groups(&v), vec![Group::One(0), Group::Turn(Agent::Claude, vec![1, 2]), Group::Turn(Agent::Codex, vec![3]), Group::Turn(Agent::Claude, vec![4])]);
    }
}
