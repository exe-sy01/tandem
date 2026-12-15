//! The office owns a dedicated renderer only while visible. Its commands never
//! go through the agent-facing browser or the user's regular Chrome profile.
use super::*;
use crate::browser::{Browser, Cmd};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Studio {
    browser: Option<Browser>,
    texture: Option<TextureHandle>,
    error: Option<String>,
    size: (u32, u32),
    last: Vec<Value>,
    pub(super) event: Option<Value>,
    config: Option<(u64, u32, bool, bool)>,
    intent: (i8, i8, bool),
    pressed: bool,
    boost_until: Option<Instant>,
    pacing: Option<(u8, Instant)>,
    sent_at: Option<Instant>,
    checks: Option<Instant>,
    restart_at: Option<Instant>,
    restarts: u8,
    healthy_since: Option<Instant>,
}

fn frame_cap(visible: bool, focused: bool, interacting: bool, working: bool) -> u8 {
    match (visible, focused, interacting, working) {
        (false, ..) => 0,
        (_, false, ..) => 4,
        (_, _, true, _) => 60,
        (_, _, _, true) => 30,
        _ => 5,
    }
}

impl Studio {
    // Only restart the private renderer. Restore the current roster and
    // viewport, without replaying visits or touching the conversation.
    fn reconnect(&mut self, now: Instant) -> bool {
        if self.restarts >= 2 {
            return false;
        }
        self.browser = None;
        self.size = (0, 0);
        self.last.clear();
        self.config = None;
        self.intent = (0,0,false);
        self.pressed = false;
        self.pacing = None;
        self.checks = None;
        self.healthy_since = None;
        self.restarts += 1;
        self.restart_at = Some(now + Duration::from_millis(350 * u64::from(self.restarts)));
        true
    }

    pub fn shutdown(&mut self) {
        if let Some(browser) = self.browser.take() {
            browser.close_on_exit();
        }
    }

    pub fn focus(&mut self, id: &str) {
        self.boost_until = Some(Instant::now() + Duration::from_secs(1));
        if let Some(browser) = &self.browser {
            browser.send(Cmd::Office(json!({"view":id})));
        }
    }

    pub fn command(&mut self, data: Value) {
        self.boost_until = Some(Instant::now() + Duration::from_secs(1));
        if let Some(b) = &self.browser {
            b.send(Cmd::Office(data));
        }
    }

    pub fn configure(&mut self, s: &Session, play: &play::Play) {
        let Some(b) = &self.browser else { return };
        let key = (play.revision, play.meeting, play.walk, play.designing());
        if self.config == Some(key) { return; }
        let office = &s.work.office;
        b.send(Cmd::Office(json!({
            "walk":play.walk, "artist":play.designing(),
            "layout":{"looks":office.looks,"avatar":office.avatar,"items":office.items,
                "rooms":office.rooms,"meeting":play.meeting}
        })));
        self.last.clear();
        self.checks = None;
        self.config = Some(key);
    }

    pub fn due(&self) -> bool {
        self.browser.is_some() && !matches!(self.pacing, Some((0, _))) && self.checks.is_none_or(|last| last.elapsed() >= Duration::from_millis(200))
    }

    pub fn render(&mut self, ui: &mut Ui, t: &Theme, chrome: &str, height: f32, working: bool, play: &play::Play) {
        if !t.anim || cfg!(test) {
            if !cfg!(test) {
                ui.label(txt("Turn on animations in Appearance to see the shared office.", t, -1., t.muted));
            }
            return;
        }
        if let Some(at) = self.restart_at {
            if let Some(delay) = at.checked_duration_since(Instant::now()) {
                ui.ctx().request_repaint_after(delay);
                ui.label(txt("Reconnecting to the office…", t, -1., t.muted));
                return;
            }
            self.restart_at = None;
        }
        if self.browser.is_none() && self.error.is_none() {
            if let Some(exe) = util::find_chrome(chrome) {
                let ctx = ui.ctx().clone();
                self.browser = Some(Browser::office(exe, move || ctx.request_repaint()));
                self.checks = None;
            } else {
                self.error = Some("Choose a Chrome, Edge or Brave executable in Settings to see the office.".into());
            }
        }
        if let Some(browser) = &self.browser {
            let (frame, error, event, running) = {
                let mut v = browser.view.lock().unwrap();
                (v.frame.take(), v.error.clone(), v.office_events.pop_front(), v.running)
            };
            if !error.is_empty() {
                if !running && self.reconnect(Instant::now()) {
                    ui.ctx().request_repaint();
                    return;
                }
                self.error = Some(error);
            }
            if event.is_some() {
                self.event = event;
                ui.ctx().request_repaint();
            }
            if let Some(img) = frame {
                if self.healthy_since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(30) {
                    self.restarts = 0;
                }
                match &mut self.texture {
                    Some(x) => x.set(img, TextureOptions::LINEAR),
                    None => self.texture = Some(ui.ctx().load_texture("team-office", img, TextureOptions::LINEAR)),
                }
            }
        }
        if let Some(error) = &self.error {
            self.browser = None;
            ui.label(txt(format!("Office unavailable · {error}"), t, -1., t.warn));
            if plain(ui, t, "Retry").clicked() {
                *self = Self::default();
            }
            return;
        }
        let Some(b) = &self.browser else { return };
        let size = vec2(ui.available_width(), height);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
        let now = Instant::now();
        let (focused, minimized) = ui.input(|i| (i.focused, i.viewport().minimized == Some(true)));
        let visible = ui.is_rect_visible(rect) && !minimized;
        if play.walk && (response.clicked() || self.config.is_some_and(|(_,_,walk,_)| !walk)) {
            response.request_focus();
        }
        let keyboard = play.walk && visible && focused && response.has_focus();
        let intent = if keyboard {
            ui.input(|i| {
                if i.modifiers.command || i.modifiers.alt { return (0,0,false); }
                let down = |k| i8::from(i.key_down(k));
                (down(Key::D)-down(Key::A), down(Key::S)-down(Key::W), i.modifiers.shift)
            })
        } else { (0,0,false) };
        if intent != self.intent {
            self.intent = intent;
            b.send(Cmd::Office(json!({"intent":{"dx":intent.0,"dy":intent.1,"run":intent.2}})));
        }
        if keyboard && ui.input(|i| i.key_pressed(Key::E) && !i.modifiers.command && !i.modifiers.alt) {
            b.send(Cmd::Office(json!({"interact":true})));
        }
        if response.is_pointer_button_down_on() || self.pressed || intent.0 != 0 || intent.1 != 0 {
            self.boost_until = Some(now + Duration::from_secs(1));
        }
        let fps = frame_cap(visible, focused, self.boost_until.is_some_and(|end| now < end), working);
        if self.pacing.is_none_or(|(old, at)| old != fps || (fps > 0 && at.elapsed() >= Duration::from_secs(1))) {
            b.send(Cmd::Office(json!({"fps":fps})));
            self.pacing = Some((fps, now));
        }
        if fps > 0 {
            // Frames wake egui directly. This is only a fallback heartbeat
            // for a stationary canvas where Chromium sends no new frames.
            ui.ctx().request_repaint_after_secs(0.5);
        } else if !self.pressed {
            return;
        }
        let viewport = (size.x.max(100.) as u32, height as u32);
        if viewport != self.size && !ui.input(|i| i.pointer.primary_down()) {
            self.size = viewport;
            b.send(Cmd::Resize(viewport.0, viewport.1, 1.));
        }
        if let Some(tex) = &self.texture {
            ui.painter().image(tex.id(), rect, Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)), Color32::WHITE);
        } else {
            ui.painter().rect_filled(rect, t.r(), t.panel);
            ui.painter().text(rect.center(), Align2::CENTER_CENTER, "Opening the office…", t.f(0.), t.muted);
        }
        if response.hovered() || self.pressed {
            let over = response.hovered();
            ui.input(|i| {
                // Only the last move before each button transition matters.
                let mut events = i.events.iter().peekable();
                while let Some(event) = events.next() {
                    if matches!(event, Event::PointerMoved(_)) && matches!(events.peek(), Some(Event::PointerMoved(_))) {
                        continue;
                    }
                    let (kind, pos, clicks) = match event {
                        Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, .. } if over => {
                            self.pressed = true;
                            ("mousePressed", *pos, 1)
                        }
                        Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, .. } if self.pressed => {
                            self.pressed = false;
                            ("mouseReleased", *pos, 1)
                        }
                        Event::PointerMoved(pos) if self.pressed => ("mouseMoved", *pos, 0),
                        _ => continue,
                    };
                    let q = pos - rect.min;
                    b.send(Cmd::Mouse {
                        kind,
                        x: q.x,
                        y: q.y,
                        button: if self.pressed || clicks > 0 { "left" } else { "none" },
                        clicks,
                        mods: 0,
                    });
                }
            });
        }
    }

    pub fn sync(&mut self, s: &Session, agents: Vec<Value>) {
        self.checks = Some(Instant::now());
        let Some(b) = &self.browser else { return };
        let visits = visits(s, self.sent_at);
        self.sent_at = Some(Instant::now());
        if agents == self.last && visits.is_empty() {
            return;
        }
        b.send(Cmd::Office(json!({"agents":agents,"visits":visits})));
        self.last = agents;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_are_stable_and_scoped_to_their_lead() {
        let a = identity(Agent::Claude,"private-thread-id");
        assert!(!a.0.contains("private"));
        assert_ne!(a.0,identity(Agent::Codex,"private-thread-id").0);
        assert_ne!(a.0,identity(Agent::Claude,"other").0);
        assert_eq!(a,identity(Agent::Claude,"private-thread-id"));
    }

    #[test]
    fn activity_budget_prioritizes_visibility_and_input() {
        assert_eq!(frame_cap(false, true, true, true), 0);
        assert_eq!(frame_cap(true, false, true, true), 4);
        assert_eq!(frame_cap(true, true, false, false), 5);
        assert_eq!(frame_cap(true, true, false, true), 30);
        assert_eq!(frame_cap(true, true, true, false), 60);
    }

    #[test]
    fn renderer_recovery_resends_state_once_and_bounds_retries() {
        let now = Instant::now();
        let mut studio = Studio {
            size: (800, 400),
            last: vec![json!({"id":"0"})],
            sent_at: Some(now),
            ..Default::default()
        };
        assert!(studio.reconnect(now));
        assert_eq!(studio.size, (0, 0));
        assert!(studio.last.is_empty());
        assert_eq!(studio.sent_at, Some(now));
        assert!(studio.reconnect(now));
        assert!(!studio.reconnect(now));
    }
}

// Never replay a saved conversation. Keep a short look-back for people who
// clicked Watch live just after a handoff.
fn visits(s: &Session, since: Option<Instant>) -> Vec<[String; 2]> {
    s.handoffs
        .iter()
        .filter(|(at, _, _)| at.elapsed() < Duration::from_secs(8) && since.is_none_or(|last| *at > last))
        .map(|(_, from, to)| [from.i().to_string(), to.i().to_string()])
        .collect()
}

pub(super) fn agents(s: &Session, status: &[(Agent, Mode, String)]) -> Vec<Value> {
    let mut rows = vec![];
    for (a, mode, label) in status {
        let id = a.i().to_string();
        let (state, kind) = match mode {
            Mode::Attention => ("waiting", "ask"),
            Mode::Waiting if s.run[a.i()].asking.is_some() => ("working", "communicate"),
            Mode::Waiting => ("working", "wait"),
            Mode::Idle => ("idle", "done"),
            Mode::Busy => (
                "working",
                match label.split_whitespace().next().unwrap_or("") {
                    "Thinking" => "think",
                    "Writing" => "respond",
                    "Run" => "run",
                    "Edit" | "Write" => "edit",
                    "Read" => "read",
                    _ => "other",
                },
            ),
        };
        rows.push(json!({"name":a.name(),"id":id,"status":state,"kind":kind,"label":util::one_line(label,46)}));
        let r = &s.run[a.i()];
        for (key, _) in &r.subs {
            let (helper, name) = identity(*a, key);
            let label = r.helper_labels.get(key).map(String::as_str).unwrap_or("Helping");
            let kind = match label.split_whitespace().next() {
                Some("Run") => "run", Some("Read") => "read", Some("Edit" | "Write") => "edit", _ => "other",
            };
            rows.push(json!({"name":name,"id":helper,"parent":id,"status":"working","label":util::one_line(label,46),"kind":kind}));
        }
    }
    rows
}

// Never expose provider thread IDs. Sibling completion must not renumber a helper.
pub(super) fn identity(parent: Agent, key: &str) -> (String, String) {
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    key.hash(&mut hash);
    let code = hash.finish();
    (format!("{}.{code}",parent.i()),format!("{} · {:03X}",parent.name(),code & 0xfff))
}
