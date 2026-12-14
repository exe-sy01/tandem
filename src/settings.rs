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
    /// Custom themes saved before these existed do not have them.
    #[serde(default = "grok_col")]
    pub grok: [u8; 3],
    #[serde(default = "cursor_col")]
    pub cursor: [u8; 3],
}
fn grok_col() -> [u8; 3] {
    h(0x8F74E8)
}
fn cursor_col() -> [u8; 3] {
    h(0xD0568F)
}

const fn h(x: u32) -> [u8; 3] {
    [(x >> 16) as u8, (x >> 8) as u8, x as u8]
}
#[allow(clippy::too_many_arguments)]
const fn pal(dark: bool, bg: u32, panel: u32, raised: u32, line: u32, text: u32, muted: u32, accent: u32, claude: u32, codex: u32) -> Palette {
    Palette { dark, bg: h(bg), panel: h(panel), raised: h(raised), line: h(line), text: h(text), muted: h(muted), accent: h(accent), claude: h(claude), codex: h(codex), grok: h(if dark { 0x8F74E8 } else { 0x6B48C8 }), cursor: h(if dark { 0xD0568F } else { 0xA23B78 }) }
}
#[derive(Clone, Serialize, Deserialize, Default, PartialEq, Debug)]
#[serde(default)]
pub struct RemoteDevice {
    pub name: String,
    pub token: String,
    pub added: i64,
}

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

/// One entry per agent, however many there were when it was saved.
pub(crate) fn each<'de, D: serde::Deserializer<'de>, T: Deserialize<'de> + Default>(d: D) -> Result<[T; N], D::Error> {
    let mut v = Vec::<T>::deserialize(d)?.into_iter();
    Ok(std::array::from_fn(|_| v.next().unwrap_or_default()))
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub theme: String,
    pub studio: bool,
    pub layout: crate::layout::Template,
    pub accent: crate::layout::Accent,
    pub template_notes: std::collections::BTreeMap<String,String>,
    pub design_notes: String,
    pub demo_revision: u8,
    pub style_tour_seen: bool,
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
    pub persona_grok: Personality,
    pub persona_cursor: Personality,
    pub shared_rules: String,
    pub claude_path: String,
    pub codex_path: String,
    pub grok_path: String,
    pub cursor_path: String,
    #[serde(deserialize_with = "crate::model::fill")]
    pub connection_paths: [String; N - 4],
    #[serde(deserialize_with = "crate::model::fill")]
    pub connection_personas: [Personality; N - 4],
    pub enabled_connections: Vec<Agent>,
    pub api_text_only: Vec<Agent>,
    /// One argument per line, for an additional stdio ACP provider.
    pub custom_acp_args: String,
    /// Agents the user does not want in the team.
    pub off: Vec<Agent>,
    pub chrome_path: String,
    pub claude_skills_off: Vec<String>,
    /// Extra model ids the user typed in, per agent.
    #[serde(deserialize_with = "each")]
    pub more_models: [Vec<String>; N],

    pub peer_tools: bool,
    /// Give every agent the MCP servers set up for any of them.
    pub share_mcp: bool,
    pub browser_tools: bool,
    /// Messages the agents may send each other per user message.
    pub peer_limit: u32,
    /// What the user prefers each agent for.
    #[serde(deserialize_with = "each")]
    pub strengths: [String; N],
    pub share_context: bool,

    pub projects_root: String,
    pub project_presets: std::collections::HashMap<String, crate::project::Preset>,
    pub recent: Vec<String>,
    pub shell: String,
    pub send_on_enter: bool,
    pub notify: bool,
    pub show_thinking: bool,
    pub expand_tools: bool,
    /// Steps that follow each other show as one line.
    pub compact_tools: bool,
    /// Save the project before each turn, so it can be undone.
    pub undo: bool,
    pub home_url: String,

    pub last_session: String,
    pub dock: String,
    pub dock_open: bool,
    /// The plan panel, on the right of the Guild layout.
    pub plan_open: bool,
    /// The Guild layout has been switched to once; after that the user's choice stands.
    pub guild_applied: bool,
    /// Phones on the local network may control Tandem.
    pub remote_on: bool,
    pub remote_port: u16,
    /// Phones that have paired, each with its own key.
    pub remote_devices: Vec<RemoteDevice>,
    pub term_open: bool,
    pub side_open: bool,
    pub window: [f32; 2],
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "Slate".into(),
            studio: false,
            layout: Default::default(),
            accent: Default::default(),
            template_notes: Default::default(),
            design_notes: String::new(),
            demo_revision: 0,
            style_tour_seen: false,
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
            persona_grok: Personality::default(),
            persona_cursor: Personality::default(),
            shared_rules: String::new(),
            claude_path: String::new(),
            codex_path: String::new(),
            grok_path: String::new(),
            cursor_path: String::new(),
            connection_paths: Default::default(),
            connection_personas: Default::default(),
            enabled_connections: vec![],
            api_text_only: vec![],
            custom_acp_args: String::new(),
            off: vec![],
            chrome_path: String::new(),
            claude_skills_off: vec![],
            more_models: Default::default(),
            peer_tools: true,
            share_mcp: true,
            browser_tools: true,
            peer_limit: 16,
            strengths: Default::default(),
            share_context: true,
            projects_root: String::new(),
            project_presets: Default::default(),
            recent: vec![],
            shell: if cfg!(windows) { "powershell.exe".into() } else { "bash".into() },
            send_on_enter: true,
            notify: true,
            show_thinking: true,
            expand_tools: false,
            compact_tools: true,
            undo: true,
            home_url: "https://www.google.com".into(),
            last_session: String::new(),
            dock: "files".into(),
            dock_open: false,
            plan_open: true,
            guild_applied: false,
            remote_on: false,
            remote_port: 7878,
            remote_devices: vec![],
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
        let mut p = pal(true, 0x151515, 0x101010, 0x222222, 0x383838, 0xEEEEEE, 0xABABAB, 0, 0xDADADA, 0xBDBDBD);
        p.accent = self.accent.rgb();
        p.grok = h(0xD2D2D2);
        p.cursor = h(0xC4C4C4);
        p
    }
    pub fn persona(&self, a: Agent) -> &Personality {
        match a {
            Agent::Claude => &self.persona_claude,
            Agent::Codex => &self.persona_codex,
            Agent::Grok => &self.persona_grok,
            Agent::Cursor => &self.persona_cursor,
            other => &self.connection_personas[other.i() - 4],
        }
    }
    pub fn persona_mut(&mut self, a: Agent) -> &mut Personality {
        match a {
            Agent::Claude => &mut self.persona_claude,
            Agent::Codex => &mut self.persona_codex,
            Agent::Grok => &mut self.persona_grok,
            Agent::Cursor => &mut self.persona_cursor,
            other => &mut self.connection_personas[other.i() - 4],
        }
    }
    pub fn path_of(&self, a: Agent) -> &str {
        match a {
            Agent::Claude => &self.claude_path,
            Agent::Codex => &self.codex_path,
            Agent::Grok => &self.grok_path,
            Agent::Cursor => &self.cursor_path,
            other => &self.connection_paths[other.i() - 4],
        }
        .trim()
    }
    pub fn path_mut(&mut self, a: Agent) -> &mut String {
        match a {
            Agent::Claude => &mut self.claude_path,
            Agent::Codex => &mut self.codex_path,
            Agent::Grok => &mut self.grok_path,
            Agent::Cursor => &mut self.cursor_path,
            other => &mut self.connection_paths[other.i() - 4],
        }
    }
    pub fn add_recent(&mut self, p: &str) {
        self.recent.retain(|r| !r.eq_ignore_ascii_case(p));
        self.recent.insert(0, p.to_string());
        self.recent.truncate(12);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_from_before_there_were_four_agents_load() {
        let s: Settings = serde_json::from_str(r#"{"more_models":[["a"],["b"]],"strengths":["code","ideas"],"theme":"Ink"}"#).unwrap();
        assert_eq!(&s.strengths[..2], ["code", "ideas"]);
        assert!(s.strengths[2..].iter().all(String::is_empty));
        assert_eq!((s.more_models[1][0].as_str(), s.theme.as_str()), ("b", "Ink"));
        assert_eq!(serde_json::from_str::<Settings>(&serde_json::to_string(&s).unwrap()).unwrap().strengths, s.strengths);
        let mut p = serde_json::to_value(s.palette()).unwrap();
        p.as_object_mut().unwrap().remove("grok");
        assert_eq!(serde_json::from_value::<Palette>(p).unwrap().grok, grok_col());
    }
}
