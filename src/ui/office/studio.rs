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
    selected: String,
    pressed: bool,
    sent_at: Option<Instant>,
    checks: Option<Instant>,
    restart_at: Option<Instant>,
    restarts: u8,
    healthy_since: Option<Instant>,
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
        self.selected.clear();
        self.pressed = false;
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

    pub fn focus(&self, id: &str) {
        if let Some(browser) = &self.browser {
            browser.send(Cmd::Office(json!({"view":id})));
        }
    }

    pub fn due(&self) -> bool {
        self.checks.is_none_or(|last| last.elapsed() >= Duration::from_millis(200))
    }

    pub fn render(&mut self, ui: &mut Ui, t: &Theme, chrome: &str, chosen: &mut Option<Agent>, height: f32) {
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
                self.browser = Some(Browser::office(exe));
                self.checks = None;
            } else {
                self.error = Some("Choose a Chrome, Edge or Brave executable in Settings to see the office.".into());
            }
        }
        if let Some(browser) = &self.browser {
            let (frame, error, title, running) = {
                let mut v = browser.view.lock().unwrap();
                (v.frame.take(), v.error.clone(), v.title.clone(), v.running)
            };
            if !error.is_empty() {
                if !running && self.reconnect(Instant::now()) {
                    ui.ctx().request_repaint();
                    return;
                }
                self.error = Some(error);
            }
            if title != self.selected {
                self.selected = title;
                if let Ok(i) = self.selected.parse::<usize>() {
                    *chosen = Agent::ALL.get(i).copied();
                } else if self.selected.is_empty() {
                    *chosen = None;
                }
            }
            if let Some((w, h, data)) = frame {
                if self.healthy_since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_secs(30) {
                    self.restarts = 0;
                }
                let img = ColorImage::from_rgba_unmultiplied([w, h], &data);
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
        ui.ctx().request_repaint_after_secs(1. / 18.);
        let size = vec2(ui.available_width(), height);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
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
                for event in &i.events {
                    let (kind, pos, clicks) = match event {
                        Event::PointerButton { pos, button: PointerButton::Primary, pressed: true, .. } if over => {
                            self.pressed = true;
                            ("mousePressed", *pos, 1)
                        }
                        Event::PointerButton { pos, button: PointerButton::Primary, pressed: false, .. } if self.pressed => {
                            self.pressed = false;
                            ("mouseReleased", *pos, 1)
                        }
                        Event::PointerMoved(pos) => ("mouseMoved", *pos, 0),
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
        for (n, (key, _)) in s.run[a.i()].subs.iter().enumerate() {
            use std::hash::{Hash, Hasher};
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            key.hash(&mut hash);
            rows.push(json!({"name":format!("{} · {}",a.name(),n+1),"id":format!("{id}.{}",hash.finish()),
                "parent":id,"status":"working","label":"Helping","kind":"other"}));
        }
    }
    rows
}
