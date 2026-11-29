use crate::model::*;
use crate::util;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub struct Palette {
    pub dark: bool,
    pub bg: [u8; 3],
    pub panel: [u8; 3],
    pub raised: [u8; 3],
    pub line: [u8; 3],
    pub text: [u8; 3],
    pub muted: [u8; 3],
    pub accent: [u8; 3],
    pub claude: [u8; 3],
    pub codex: [u8; 3],
}

const fn h(x: u32) -> [u8; 3] {
    [(x >> 16) as u8, (x >> 8) as u8, x as u8]
}
#[allow(clippy::too_many_arguments)]
const fn pal(dark: bool, bg: u32, panel: u32, raised: u32, line: u32, text: u32, muted: u32, accent: u32, claude: u32, codex: u32) -> Palette {
    Palette { dark, bg: h(bg), panel: h(panel), raised: h(raised), line: h(line), text: h(text), muted: h(muted), accent: h(accent), claude: h(claude), codex: h(codex) }
}
pub const THEMES: [(&str, Palette); 8] = [
    ("Slate", pal(true, 0x14171C, 0x101318, 0x1D2128, 0x2A2F38, 0xE4E7EC, 0x8D95A3, 0x7C9CF5, 0xE08A63, 0x4FB99A)),
    ("Ink", pal(true, 0x0B0C0E, 0x070809, 0x15171A, 0x24272C, 0xECEDEE, 0x868B93, 0xA3B4D9, 0xE59A72, 0x5CC3A2)),
    ("Pine", pal(true, 0x121A18, 0x0E1513, 0x1A2522, 0x293733, 0xE1EAE5, 0x88998F, 0xD9B45B, 0xE28F68, 0x56C79C)),
    ("Plum", pal(true, 0x1A1620, 0x15111A, 0x251F2D, 0x372F42, 0xECE6F1, 0x9A8FA8, 0xC792EA, 0xEE9A72, 0x62C5A8)),
    ("Fjord", pal(true, 0x2B313C, 0x252A34, 0x353C49, 0x444D5C, 0xE8ECF2, 0xA0AABA, 0x88C0D0, 0xE39C7C, 0x8FCB9B)),
    ("Daylight", pal(false, 0xFFFFFF, 0xF5F6F8, 0xF0F2F5, 0xDEE2E8, 0x1B1F26, 0x667080, 0x3558C8, 0xB9552B, 0x13795B)),
    ("Linen", pal(false, 0xFAF8F4, 0xF2EFE8, 0xEBE7DE, 0xDAD4C7, 0x2A2620, 0x756D60, 0x8A5A1C, 0xB0502A, 0x1B7459)),
    ("Contrast", pal(true, 0x000000, 0x000000, 0x141414, 0x5A5A5A, 0xFFFFFF, 0xC4C4C4, 0xFFD54A, 0xFFA378, 0x6BE8BE)),
];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Personality {
    pub preset: String,
    pub custom: String,
}
impl Default for Personality {
    fn default() -> Self {
        Self { preset: "Default".into(), custom: String::new() }
    }
}
pub const PERSONAS: [(&str, &str); 7] = [
    ("Default", ""),
    ("Concise", "Lead with the answer. Keep replies short, with no preamble or recap."),
    ("Friendly", "Be warm and conversational, and explain things in plain language."),
    ("Mentor", "Teach as you go: say why you made each choice and what to learn from it."),
    ("Skeptic", "Challenge assumptions. Point out risks, edge cases and simpler alternatives before agreeing."),
    ("Architect", "Think in systems. Weigh trade-offs, interfaces and long-term maintenance first."),
    ("Pragmatist", "Prefer the smallest change that works today. Avoid speculative abstractions."),
];
impl Personality {
    pub fn text(&self) -> String {
        let p = PERSONAS.iter().find(|p| p.0 == self.preset).map(|p| p.1).unwrap_or("");
        [p, self.custom.trim()].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("\n")
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub custom: Option<Palette>,
    pub radius: f32,
    pub scale: f32,
    pub ui_font: String,
    pub code_font: String,
    pub font_size: f32,
    pub code_size: f32,
    pub chat_width: f32,
    pub compact: bool,
    pub animations: bool,

    pub defaults: SessionCfg,
    pub persona_claude: Personality,
    pub persona_codex: Personality,
    pub shared_rules: String,
    pub claude_path: String,
    pub codex_path: String,
    pub chrome_path: String,
    pub claude_skills_off: Vec<String>,

    pub peer_tools: bool,
    pub browser_tools: bool,
    pub max_peer_asks: u32,
    pub share_context: bool,

    pub projects_root: String,
    pub recent: Vec<String>,
    pub shell: String,
    pub send_on_enter: bool,
    pub notify: bool,
    pub show_thinking: bool,
    pub expand_tools: bool,
    pub home_url: String,

    pub last_session: String,
    pub dock: String,
    pub dock_open: bool,
    pub term_open: bool,
    pub side_open: bool,
    pub window: [f32; 2],
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "Slate".into(),
            custom: None,
            radius: 8.0,
            scale: 1.0,
            ui_font: "Segoe UI".into(),
            code_font: "Cascadia Mono".into(),
            font_size: 14.5,
            code_size: 13.0,
            chat_width: 820.0,
            compact: false,
            animations: true,
            defaults: SessionCfg::default(),
            persona_claude: Personality::default(),
            persona_codex: Personality::default(),
            shared_rules: String::new(),
            claude_path: String::new(),
            codex_path: String::new(),
            chrome_path: String::new(),
            claude_skills_off: vec![],
            peer_tools: true,
            browser_tools: true,
            max_peer_asks: 6,
            share_context: true,
            projects_root: String::new(),
            recent: vec![],
            shell: if cfg!(windows) { "powershell.exe".into() } else { "bash".into() },
            send_on_enter: true,
            notify: true,
            show_thinking: true,
            expand_tools: false,
            home_url: "https://www.google.com".into(),
            last_session: String::new(),
            dock: "files".into(),
            dock_open: true,
            term_open: false,
            side_open: true,
            window: [1440.0, 900.0],
        }
    }
}
impl Settings {
    fn path() -> std::path::PathBuf {
        util::data_dir().join("settings.json")
    }
    pub fn load() -> Self {
        let Ok(s) = std::fs::read_to_string(Self::path()) else { return Self::default() };
        serde_json::from_str(&s).unwrap_or_else(|_| {
            // Keep the unreadable file so nothing is silently lost.
            let _ = std::fs::copy(Self::path(), Self::path().with_extension("json.bad"));
            Self::default()
        })
    }
    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let tmp = Self::path().with_extension("tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(&tmp, Self::path());
            }
        }
    }
    pub fn palette(&self) -> Palette {
        if self.theme == "Custom"
            && let Some(p) = self.custom
        {
            return p;
        }
        THEMES.iter().find(|t| t.0 == self.theme).map(|t| t.1).unwrap_or(THEMES[0].1)
    }
    pub fn persona(&self, a: Agent) -> &Personality {
        match a {
            Agent::Claude => &self.persona_claude,
            Agent::Codex => &self.persona_codex,
        }
    }
    pub fn persona_mut(&mut self, a: Agent) -> &mut Personality {
        match a {
            Agent::Claude => &mut self.persona_claude,
            Agent::Codex => &mut self.persona_codex,
        }
    }
    pub fn add_recent(&mut self, p: &str) {
        self.recent.retain(|r| !r.eq_ignore_ascii_case(p));
        self.recent.insert(0, p.to_string());
        self.recent.truncate(12);
    }
}
