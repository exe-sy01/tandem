//! Local office controls. Browser events can select or focus, never send work.
use super::*;
use crate::work::Furnishing;
use serde_json::json;

const DECOR: [&str; 7] = [
    "Plant", "Stool", "Lamp", "Rug", "Easel", "Bookcase", "Arcade",
];

pub(in crate::ui) enum Action {
    Talk(Agent),
    Send(Target, Flow, String),
}

#[derive(Default, PartialEq, Eq, Clone, Copy)]
enum Panel {
    #[default]
    None,
    Board,
    Meeting,
    Design,
}

#[derive(Default)]
pub(super) struct Play {
    pub walk: bool,
    pub revision: u64,
    pub meeting: u32,
    panel: Panel,
    action: Option<Action>,
    note: String,
    topic: String,
    recipient: Option<Agent>,
    kind: u8,
    rotation: u8,
    moving: Option<usize>,
    message: &'static str,
}

impl Play {
    pub fn invited(&self, a: Agent) -> bool {
        Target(self.meeting).includes(a)
    }
    pub fn designing(&self) -> bool {
        self.panel == Panel::Design
    }
    fn toggle(&mut self, panel: Panel) {
        self.panel = if self.panel == panel {
            Panel::None
        } else {
            panel
        };
        self.message = "";
        self.moving = None;
    }

    fn talk(&mut self, a: Agent, enabled: &[Agent]) {
        if enabled.contains(&a) {
            self.action = Some(Action::Talk(a));
            self.message = "Type below to talk. Send when ready.";
        } else {
            self.message = "Enable this agent in Accounts to talk.";
        }
    }

    fn send(&mut self, enabled: &[Agent], plan: bool) {
        let (target, mode, text) = if plan {
            (Target(self.meeting), Flow::Plan, &mut self.topic)
        } else {
            let Some(a) = self.recipient else { return };
            (a.target(), Flow::Chat, &mut self.note)
        };
        if target.0 == 0
            || target.0 & !Target::of(enabled).0 != 0
            || text.trim().is_empty()
            || plan && !target.many()
        {
            self.message = if plan {
                "Choose at least two enabled agents and enter a topic."
            } else {
                "Choose an enabled agent and enter a task."
            };
            return;
        }
        self.action = Some(Action::Send(target, mode, text.trim().into()));
        text.clear();
        self.message = if plan {
            "Shared planning requested. Follow progress below."
        } else {
            "Task submitted. Follow progress below."
        };
    }
}

impl Office {
    pub(in crate::ui) fn take_action(&mut self) -> Option<Action> {
        self.play.action.take()
    }

    pub(super) fn handle_input(&mut self, s: &mut Session, enabled: &[Agent]) {
        let Some(v) = self.studio.event.take() else {
            return;
        };
        let p = &mut self.play;
        p.message = "";
        match v[1].as_str().unwrap_or("") {
            "monitor" | "talk" => {
                let Some(a) = v[2]
                    .as_str()
                    .and_then(|id| id.parse::<usize>().ok())
                    .and_then(|i| Agent::ALL.get(i))
                    .copied()
                else {
                    return;
                };
                if !self.roster(s).contains(&a) {
                    return;
                }
                self.chosen = Some(a);
                if v[3].as_str().is_some_and(|id| id.contains('.')) {
                    self.play.message = "Helper selected. Messages go to its lead agent.";
                }
                if v[1] == "talk" {
                    self.play.talk(a, enabled);
                }
            }
            "invite" => {
                let Some(a) = v[2]
                    .as_str()
                    .and_then(|id| id.parse::<usize>().ok())
                    .and_then(|i| Agent::ALL.get(i))
                    .copied()
                else {
                    return;
                };
                if enabled.contains(&a) {
                    p.meeting |= a.target().0;
                    p.panel = Panel::Meeting;
                }
            }
            "board" => p.panel = Panel::Board,
            "clear" => self.chosen = None,
            "floor" => p.message = "Pick open floor inside a room.",
            "hint" => p.message = "Move closer to an agent or a whiteboard.",
            "place" if p.designing() => {
                let Ok([room, x, y]) = serde_json::from_value::<[u8; 3]>(json!([v[2], v[3], v[4]]))
                else {
                    return;
                };
                let item = Furnishing {
                    kind: p.kind,
                    room,
                    x,
                    y,
                    rotation: p.rotation,
                };
                match s.work.office.place(item, p.moving) {
                    Ok(()) => {
                        p.moving = None;
                        p.message = "Placed. Choose another tile or close Design.";
                        p.revision += 1;
                        s.office_changed();
                    }
                    Err(msg) => p.message = msg,
                }
            }
            _ => {}
        }
    }

    pub(super) fn controls(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        s: &mut Session,
        enabled: &[Agent],
        team: &[Agent],
    ) {
        let p = &mut self.play;
        ui.horizontal_wrapped(|ui| {
            if t.anim && ui.selectable_label(p.walk, "Walk").clicked() {
                p.walk = !p.walk;
                if p.designing() {
                    p.toggle(Panel::Design);
                }
                p.message = "";
                if !p.walk {
                    self.studio.focus("team");
                }
            }
            if ui
                .selectable_label(p.panel == Panel::Board, "Whiteboard")
                .clicked()
            {
                p.toggle(Panel::Board);
            }
            let meet = ui
                .selectable_label(
                    p.panel == Panel::Meeting,
                    format!("Meeting · {}", p.meeting.count_ones()),
                )
                .on_hover_text("Drag an agent here to invite them");
            if meet.clicked() {
                p.toggle(Panel::Meeting);
            }
            if let Some(a) = meet.dnd_release_payload::<Agent>()
                && enabled.contains(&a)
            {
                p.meeting |= a.target().0;
                p.panel = Panel::Meeting;
                p.message = "";
            }
            if t.anim {
                if ui.selectable_label(p.designing(), "Design").clicked() {
                    p.toggle(Panel::Design);
                }
                if plain(ui, t, "−").on_hover_text("Zoom out").clicked() {
                    self.studio.command(json!({"zoom":0.75}));
                }
                if plain(ui, t, "+").on_hover_text("Zoom in").clicked() {
                    self.studio.command(json!({"zoom":1.33}));
                }
                if p.walk && plain(ui, t, "Find me").clicked() {
                    self.studio.focus("me");
                }
            }
        });
        if p.panel != Panel::None {
            Frame::new().fill(t.panel).inner_margin(8).corner_radius(t.r()).show(ui,|ui|{
                ui.set_width(ui.available_width());
                ScrollArea::vertical().id_salt(("office-panel",p.panel as u8)).max_height((ui.available_height()*0.35).clamp(88.,212.)).show(ui,|ui|{
                    match p.panel {
                        Panel::Meeting => {
                            ui.horizontal_wrapped(|ui|{
                                if plain(ui,t,"Call everyone").on_hover_text("Invite every enabled agent in this chat").clicked() {
                                    p.meeting = Target::of(team).0 & Target::of(enabled).0;
                                    self.studio.focus("meeting");
                                }
                                if plain(ui,t,"Show room").clicked() { self.studio.focus("meeting"); }
                                if plain(ui,t,"Dismiss").on_hover_text("Return to desks. Running work continues.").clicked() {
                                    p.meeting=0;
                                    p.message="";
                                    self.studio.focus("team");
                                }
                                for &a in enabled {
                                    if ui.selectable_label(p.invited(a),txt(a.name(),t,-1.,t.agent(a))).clicked() {
                                        p.meeting ^= a.target().0;
                                        p.message="";
                                    }
                                }
                            });
                            ui.horizontal(|ui|{
                                ui.add(TextEdit::singleline(&mut p.topic).align(egui::Align2::LEFT_CENTER).hint_text("What should the team plan?").desired_width((ui.available_width()-118.).max(56.)));
                                if primary(ui,t,"Start plan").on_hover_text("Send the topic to the invited agents in Shared Plan mode").clicked() {
                                    p.send(enabled,true);
                                    if p.action.is_some() { self.studio.focus("meeting"); }
                                }
                            });
                            ui.label(txt("Drag agents into Planning or select above. Only Start plan sends the topic.",t,-1.5,t.muted));
                        }
                        Panel::Board => p.board(ui,t,s,enabled,self.chosen),
                        Panel::Design => p.design(ui,t,s,team),
                        Panel::None => {}
                    }
                });
            });
        } else if p.walk && t.anim {
            ui.label(txt("Click the floor or use WASD  ·  Shift to run  ·  E to talk  ·  Click a desk to inspect",t,-1.,t.muted));
        }
        if !p.message.is_empty() {
            ui.label(txt(p.message, t, -1., t.accent));
        }
    }

    pub(super) fn monitor(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        s: &Session,
        a: Agent,
        enabled: &[Agent],
    ) {
        ui.horizontal_wrapped(|ui| {
            if plain(ui, t, "Talk").clicked() {
                self.play.talk(a, enabled);
            }
            if plain(ui, t, "Assign task").clicked() {
                self.play.panel = Panel::Board;
                self.play.recipient = Some(a);
            }
            if enabled.contains(&a) && plain(ui, t, "Invite to meeting").clicked() {
                self.play.meeting |= a.target().0;
                self.play.panel = Panel::Meeting;
            }
        });
        let run = &s.run[a.i()];
        for (key, _) in &run.subs {
            let (id, name) = studio::identity(a, key);
            ui.horizontal(|ui| {
                if plain(ui, t, &name)
                    .on_hover_text("Follow this helper")
                    .clicked()
                {
                    self.studio.focus(&id);
                }
                let label = run
                    .helper_labels
                    .get(key)
                    .map(String::as_str)
                    .unwrap_or("Working");
                ui.add(
                    Label::new(txt(
                        format!("Helping {} · {label}", a.name()),
                        t,
                        -1.,
                        t.muted,
                    ))
                    .truncate(),
                )
                .on_hover_text(label);
            });
        }
        for &i in self
            .recent
            .iter()
            .filter(|&&i| s.items[i].author.agent() == Some(a))
            .take(3)
        {
            let it = &s.items[i];
            let (name, body) = match &it.body {
                Body::Text { text, .. } => ("Reply", text.as_str()),
                Body::Tool {
                    name,
                    output,
                    input,
                    ..
                } => (
                    name.as_str(),
                    if output.is_empty() {
                        input.as_str()
                    } else {
                        output.as_str()
                    },
                ),
                _ => continue,
            };
            if body.is_empty() {
                continue;
            }
            CollapsingHeader::new(txt(format!("Monitor  ·  {name}"), t, -1., t.accent))
                .id_salt(("office-output", &it.id))
                .show(ui, |ui| {
                    let start = body.ceil_char_boundary(body.len().saturating_sub(4096));
                    if start > 0 {
                        ui.label(txt("Latest output", t, -1., t.muted));
                    }
                    ui.add(
                        Label::new(RichText::new(&body[start..]).monospace())
                            .wrap()
                            .selectable(true),
                    );
                });
        }
    }
}

impl Play {
    fn board(
        &mut self,
        ui: &mut Ui,
        t: &Theme,
        s: &mut Session,
        enabled: &[Agent],
        chosen: Option<Agent>,
    ) {
        if self.recipient.is_none_or(|a| !enabled.contains(&a)) {
            self.recipient = chosen
                .filter(|a| enabled.contains(a))
                .or_else(|| enabled.first().copied());
        }
        ui.add(
            TextEdit::singleline(&mut self.note).align(egui::Align2::LEFT_CENTER)
                .char_limit(2000)
                .hint_text("Write a task or pin a note for later")
                .desired_width(f32::INFINITY),
        );
        ui.horizontal_wrapped(|ui| {
            ComboBox::from_id_salt("office-recipient")
                .selected_text(self.recipient.map_or("Choose agent", Agent::name))
                .show_choices(ui, |ui| {
                    for &a in enabled {
                        ui.selectable_value(&mut self.recipient, Some(a), a.name());
                    }
                });
            if plain(ui, t, "Pin note").clicked() && !self.note.trim().is_empty() {
                if s.work.office.cards.len() < 32 {
                    s.work.office.cards.push(std::mem::take(&mut self.note));
                    s.office_changed();
                    self.message = "";
                } else {
                    self.message = "Remove a note to free a board slot.";
                }
            }
            if primary(ui, t, "Send task").clicked() {
                self.send(enabled, false);
            }
        });
        let mut remove = None;
        for (i, note) in s.work.office.cards.iter().enumerate().rev() {
            ui.push_id(i, |ui| {
                ui.horizontal(|ui| {
                    if plain(ui, t, "Use")
                        .on_hover_text("Copy to the task field")
                        .clicked()
                    {
                        self.note = note.clone();
                    }
                    if plain(ui, t, "×").on_hover_text("Remove note").clicked() {
                        remove = Some(i);
                    }
                    ui.add(Label::new(txt(note, t, -0.5, t.text)).truncate())
                        .on_hover_text(note);
                })
            });
        }
        if let Some(i) = remove {
            s.work.office.cards.remove(i);
            s.office_changed();
        }
        for (status, q) in s
            .work
            .active
            .iter()
            .take(8)
            .map(|q| ("Running", q))
            .chain(s.work.queue.iter().take(8).map(|q| ("Queued", q)))
        {
            ui.label(txt(
                format!(
                    "{status} · {} · {}",
                    q.outgoing.target.label(),
                    util::one_line(
                        &q.outgoing.text[..q.outgoing.text.floor_char_boundary(320)],
                        80
                    )
                ),
                t,
                -1.,
                t.muted,
            ));
        }
        for task in s.work.tasks.iter().rev().take(8) {
            ui.label(txt(
                format!(
                    "{} · {} · {}",
                    task.state.label(),
                    task.to.name(),
                    util::one_line(&task.title, 80)
                ),
                t,
                -1.,
                t.muted,
            ));
        }
    }

    fn design(&mut self, ui: &mut Ui, t: &Theme, s: &mut Session, team: &[Agent]) {
        let data = &mut s.work.office;
        let mut changed = false;
        ui.horizontal_wrapped(|ui| {
            ui.label(strong(format!("{} coins", data.coins), t, 0.5));
            if plain(ui, t, "New look")
                .on_hover_text("Change your avatar")
                .clicked()
            {
                data.avatar = data.avatar.wrapping_add(1);
                self.walk = true;
                changed = true;
            }
            ComboBox::from_id_salt("appearance")
                .selected_text("Restyle agent")
                .show_choices(ui, |ui| {
                    for &a in team {
                        if ui.button(a.name()).clicked() {
                            data.looks.resize(N, 0);
                            data.looks[a.i()] = data.looks[a.i()].wrapping_add(1);
                            changed = true;
                            ui.close();
                        }
                    }
                });
            if data.rooms < 3
                && ui
                    .add_enabled(data.coins >= 40, Button::new("Add room · 40"))
                    .clicked()
            {
                data.coins -= 40;
                data.rooms += 1;
                self.message = "Room added. Use Overview to see the whole office.";
                changed = true;
            }
        });
        ui.horizontal_wrapped(|ui| {
            for (i, name) in DECOR.iter().enumerate() {
                if i >= 4 + usize::from(data.rooms) {
                    ui.add_enabled(false, Button::new(*name))
                        .on_hover_text(format!("Unlock with expansion {}", i - 3));
                    continue;
                }
                if ui
                    .selectable_label(self.moving.is_none() && self.kind == i as u8, *name)
                    .clicked()
                {
                    self.moving = None;
                    self.kind = i as u8;
                }
            }
            if plain(
                ui,
                t,
                &format!(
                    "Rotate · {}",
                    ["S", "W", "N", "E"][self.rotation as usize % 4]
                ),
            )
            .clicked()
            {
                self.rotation = (self.rotation + 1) % 4;
            }
            if !data.items.is_empty() {
                ComboBox::from_id_salt("move")
                    .selected_text(
                        self.moving
                            .map_or("Move…".to_owned(), |i| format!("Moving #{}", i + 1)),
                    )
                    .show_choices(ui, |ui| {
                        for (i, item) in data.items.iter().enumerate() {
                            let kind = DECOR.get(item.kind as usize).unwrap_or(&"Item");
                            if ui
                                .selectable_label(
                                    self.moving == Some(i),
                                    format!(
                                        "#{} {kind} · room {} ({}, {})",
                                        i + 1,
                                        item.room + 1,
                                        item.x,
                                        item.y
                                    ),
                                )
                                .clicked()
                            {
                                self.moving = Some(i);
                                self.rotation = item.rotation % 4;
                            }
                        }
                    });
                if let Some(i) = self.moving
                    && plain(ui, t, "Sell · +5").clicked()
                {
                    data.items.remove(i);
                    self.moving = None;
                    data.coins = data.coins.saturating_add(5);
                    changed = true;
                }
            }
        });
        ui.label(txt("Click open room floor to place for 10 coins. Moving is free. Each successful agent turn earns 5.",t,-1.,t.muted));
        if changed {
            self.revision += 1;
            s.office_changed();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invites_are_local_and_disabled_agents_cannot_receive_work() {
        let mut play = Play {
            meeting: Target::PAIR.0,
            topic: "Scope the change".into(),
            ..Default::default()
        };
        assert!(play.action.is_none());
        play.send(&[Agent::Claude], true);
        assert!(play.action.is_none());
        play.send(&Agent::ALL, true);
        assert!(
            matches!(play.action.take(),Some(Action::Send(Target::PAIR,Flow::Plan,text)) if text=="Scope the change")
        );
        play.send(&Agent::ALL, true);
        assert!(play.action.is_none());
        play.note = "Run tests".into();
        play.recipient = Some(Agent::Codex);
        play.send(&Agent::ALL, false);
        assert!(
            matches!(play.action,Some(Action::Send(target,Flow::Chat,_)) if target==Agent::Codex.target())
        );
    }

    #[test]
    fn local_furniture_budget_and_movement_survive_reload() {
        let mut office = crate::work::OfficeData::default();
        let item = Furnishing {
            kind: 1,
            room: 0,
            x: 3,
            y: 3,
            rotation: 0,
        };
        office.place(item.clone(), None).unwrap();
        assert!(office.place(item.clone(), None).is_err());
        office
            .place(
                Furnishing {
                    x: 4,
                    rotation: 1,
                    ..item.clone()
                },
                Some(0),
            )
            .unwrap();
        assert_eq!(office.coins, 90);
        assert_eq!(office.items.len(), 1);
        office.coins = 0;
        assert!(office.place(item, None).is_err());
        let saved = serde_json::to_string(&office).unwrap();
        let loaded: crate::work::OfficeData = serde_json::from_str(&saved).unwrap();
        assert_eq!(loaded.items[0].rotation, 1);
        assert_eq!(loaded.items[0].x, 4);
        let legacy: crate::work::WorkState = serde_json::from_str("{}").unwrap();
        assert_eq!(legacy.office.coins, 100);
    }
}
