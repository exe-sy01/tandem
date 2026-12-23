use crate::model::*;
use crate::util;
use serde::{Deserialize, Serialize};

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
    // Preserve notes written in previous versions of Design Preview.
    pub template_notes: std::collections::BTreeMap<String,String>,
    pub design_notes: String,
    pub demo_revision: u8,
    pub scale: f32,
    pub check_updates: bool,
    pub install_updates: bool,
    pub ui_font: String,
    pub code_font: String,
    pub font_size: f32,
    pub code_size: f32,
    pub chat_width: f32,
    pub compact: bool,
    pub tools_collapsed: bool,
    pub animations: bool,
    pub offer_office: bool,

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
    /// Direct API providers for which terminal commands are disabled.
    pub api_terminal_off: Vec<Agent>,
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
    #[serde(default)]
    pub project_skills: std::collections::HashMap<String, std::collections::BTreeMap<String, bool>>,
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
    pub plan_open: bool,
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
            template_notes: Default::default(),
            design_notes: String::new(),
            demo_revision: 0,
            scale: 1.0,
            check_updates: true,
            install_updates: false,
            ui_font: if cfg!(windows) { "Segoe UI".into() } else { String::new() },
            code_font: if cfg!(windows) { "Cascadia Mono".into() } else { String::new() },
            font_size: 14.5,
            code_size: 13.0,
            chat_width: 820.0,
            compact: false,
            tools_collapsed: false,
            animations: true,
            offer_office: true,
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
            api_terminal_off: vec![],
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
            project_skills: Default::default(),
            project_presets: Default::default(),
            recent: vec![],
            shell: util::default_shell(),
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
            plan_open: false,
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
        util::config_dir().join("settings.json")
    }
    fn load_from(config: &std::path::Path, legacy: &std::path::Path) -> Self {
        let chosen = if config.is_file() { config } else if legacy.is_file() { legacy } else { config };
        let Ok(s) = std::fs::read_to_string(chosen) else { return Self::default() };
        serde_json::from_str(&s).unwrap_or_else(|_| {
            // Keep the unreadable file so nothing is silently lost.
            let _ = std::fs::copy(chosen, chosen.with_extension("json.bad"));
            Self::default()
        })
    }
    pub fn load() -> Self {
        Self::load_from(&Self::path(), &util::data_dir().join("settings.json"))
    }
    pub fn save(&self) {
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let p = Self::path();
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let tmp = p.with_extension("tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(&tmp, p);
            }
        }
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
        let key = util::norm_path(p);
        self.recent.retain(|r| util::norm_path(r) != key);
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
        assert_eq!(s.more_models[1][0], "b");
        assert_eq!(serde_json::from_str::<Settings>(&serde_json::to_string(&s).unwrap()).unwrap().strengths, s.strengths);
    }

    #[test]
    fn legacy_styles_do_not_override_the_workspace_or_lose_preferences() {
        for layout in ["Guild", "Index", "Relay", "Mosaic", "Bench", "Console", "Folio"] {
            let s: Settings = serde_json::from_value(serde_json::json!({
                "layout": layout, "theme": "Ink", "accent": "Citrus", "custom": {},
                "template_notes": {"Guild":"feedback"}, "last_session": "abc", "style_tour_seen": false,
                "animations": false, "font_size": 17.0, "dock": "project", "side_open": false
            })).unwrap();
            let persisted = serde_json::to_value(&s).unwrap();
            for key in ["layout", "theme", "accent", "custom", "style_tour_seen"] {
                assert!(persisted.get(key).is_none());
            }
            assert_eq!(s.template_notes["Guild"], "feedback");
            assert_eq!(s.last_session, "abc");
            assert!(!s.animations && !s.side_open);
            assert_eq!(s.font_size, 17.0);
            assert_eq!(s.dock, "project");
        }
    }

    #[test]
    fn loads_legacy_settings_until_config_file_exists() {
        let dir = tempfile::tempdir().unwrap();
        let config = dir.path().join("config").join("settings.json");
        let legacy = dir.path().join("data").join("settings.json");
        std::fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        std::fs::write(&legacy, r#"{"last_session":"from-legacy"}"#).unwrap();
        assert_eq!(Settings::load_from(&config, &legacy).last_session, "from-legacy");

        std::fs::create_dir_all(config.parent().unwrap()).unwrap();
        std::fs::write(&config, r#"{"last_session":"from-config"}"#).unwrap();
        assert_eq!(Settings::load_from(&config, &legacy).last_session, "from-config");

        std::fs::write(&config, "{not valid json").unwrap();
        assert_eq!(Settings::load_from(&config, &legacy).last_session, "");
        assert!(config.with_extension("json.bad").is_file());
    }
}
