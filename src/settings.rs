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

#[derive(Clone, serde::Serialize, serde::Deserialize, PartialEq)]
#[serde(default)]
pub struct Palette {
    pub bg: [u8; 3],
    pub panel: [u8; 3],
    pub raised: [u8; 3],
    pub line: [u8; 3],
    pub text: [u8; 3],
    pub muted: [u8; 3],
    pub accent: [u8; 3],
    pub good: [u8; 3],
    pub bad: [u8; 3],
    pub warn: [u8; 3],
    pub bubble: [u8; 3],
    pub thinking: [u8; 3],
    pub command: [u8; 3],
    pub peer: [u8; 3],
    pub header: Option<[u8;3]>,
    pub inspector: Option<[u8;3]>,
    pub composer: Option<[u8;3]>,
    pub field: Option<[u8;3]>,
    pub button: Option<[u8;3]>,
    pub hover_fill: Option<[u8;3]>,
    pub selection: Option<[u8;3]>,
    pub link: Option<[u8;3]>,
    pub focus: Option<[u8;3]>,
    pub caret: Option<[u8;3]>,
    pub popup: Option<[u8;3]>,
    pub terminal: Option<[u8;3]>,
    pub terminal_text: Option<[u8;3]>,
    pub agent_text: Option<[u8;3]>,
    pub user_text: Option<[u8;3]>,
    pub thinking_ink: Option<[u8;3]>,
    pub command_ink: Option<[u8;3]>,
    pub peer_ink: Option<[u8;3]>,
    pub rail: Option<[u8;3]>,
    pub active_nav: Option<[u8;3]>,
    pub inline_code: Option<[u8;3]>,
    pub code_ink: Option<[u8;3]>,
    pub scrollbar: Option<[u8;3]>,
    pub actions: Option<[u8;3]>,
    pub ansi: [Option<[u8;3]>;16],
    pub syntax: u8,
    pub code_block: Option<[u8;3]>,
    pub scroll_width: u8,
    pub shadow: u8,
    pub background: u8,
    pub intensity: u8,
    pub pattern_color: Option<[u8;3]>,
    pub duration: u16,
    pub row_height: u8,
    pub bubble_width: u8,
    pub nav_gap: u8,
    pub border: u8,
    #[serde(deserialize_with = "each")]
    pub agents: [Option<[u8; 3]>; N],
    pub outlined: bool,
    /// Lit edges, a travelling work light and gliding selections.
    pub halo: bool,
    pub radius: u8,
    pub spacing: u8,
}

impl Palette {
    /// A graphite shell around one lifted sheet. Light is the only accent, so every
    /// colour here is a neutral grey and depth comes from the steps between them.
    pub fn halo() -> Self {
        let grey = |v: u8| Some([v; 3]);
        Self {
            bg: [18; 3], panel: [9; 3], raised: [27; 3],
            line: [43; 3], text: [236; 3], muted: [152; 3],
            accent: [255; 3], actions: grey(255),
            good: [206; 3], bad: [255; 3], warn: [232; 3],
            bubble: [36; 3], thinking: [18; 3], command: [18; 3], peer: [23; 3],
            composer: grey(27), field: grey(24), button: grey(31), popup: grey(26),
            inspector: grey(9), hover_fill: grey(40), active_nav: grey(33), selection: grey(74),
            terminal: grey(9), code_block: grey(12), inline_code: grey(36), code_ink: grey(228),
            agent_text: grey(222), user_text: grey(242), rail: grey(18),
            thinking_ink: grey(160), command_ink: grey(206), peer_ink: grey(176),
            link: grey(255), scrollbar: grey(118), pattern_color: grey(255),
            // Neighbouring agents sit far apart in lightness so charts stay readable.
            agents: std::array::from_fn(|i| grey([246, 152, 204, 134, 180, 226, 142][i % 7])),
            halo: true, syntax: 253, radius: 14, shadow: 40, background: 11, intensity: 5,
            duration: 210, nav_gap: 0, scroll_width: 6,
            ..Self::default()
        }
    }

    /// Resend keeps the shared metrics and changes only paint, corners and motion.
    pub fn resend() -> Self {
        let iris = [0x92, 0x81, 0xf7];
        Self {
            bg: [0; 3], panel: [0; 3], raised: [0; 3],
            line: [0x29, 0x2d, 0x30], text: [0xf0; 3], muted: [0xa1, 0xa4, 0xa5],
            accent: [255; 3], actions: Some([255; 3]),
            good: [0x3a, 0xd3, 0x89], bad: [0xff, 0x95, 0x92], warn: [255, 196, 112],
            bubble: [0; 3], thinking: [0; 3], command: [0; 3], peer: [0; 3],
            code_ink: Some(iris), command_ink: Some(iris), link: Some([0xba,0xa7,0xff]),
            hover_fill: Some([24; 3]), active_nav: Some([24; 3]), selection: Some([58; 3]),
            agents: [Some([240; 3]); N], syntax: 254, outlined: true,
            radius: 16, shadow: 0, duration: 150, intensity: 0,
            ..Self::default()
        }
    }
}

impl Palette {
    /// Synthwave arcade: deep violet night, neon magenta and cyan, a perspective
    /// grid floor and the quickest transitions of the built-in themes.
    pub fn arcade() -> Self {
        let magenta = [0xff, 0x3d, 0xf0];
        let cyan = [0x35, 0xf0, 0xff];
        let violet = [0x8a, 0x5f, 0xff];
        Self {
            bg: [0x0b, 0x07, 0x16], panel: [0x06, 0x03, 0x10], raised: [0x1a, 0x10, 0x30],
            line: [0x2c, 0x1f, 0x52], text: [0xf5, 0xf0, 0xff], muted: [0x9c, 0x90, 0xc4],
            accent: magenta, actions: Some(magenta),
            good: [0x52, 0xff, 0xa8], bad: [0xff, 0x5c, 0x8a], warn: [0xff, 0xd1, 0x66],
            bubble: [0x1d, 0x12, 0x38], thinking: [0x0e, 0x08, 0x1e], command: [0x08, 0x05, 0x12], peer: [0x15, 0x0c, 0x27],
            composer: Some([0x17, 0x0e, 0x2b]), field: Some([0x14, 0x0c, 0x26]), button: Some([0x21, 0x14, 0x3e]),
            popup: Some([0x12, 0x0a, 0x24]), hover_fill: Some([0x27, 0x19, 0x48]), active_nav: Some([0x23, 0x13, 0x45]),
            selection: Some([0x4c, 0x20, 0x70]), link: Some(cyan), focus: Some(cyan), caret: Some(magenta),
            terminal: Some([0x06, 0x04, 0x0e]), code_block: Some([0x0f, 0x09, 0x1f]), inline_code: Some([0x25, 0x17, 0x44]),
            code_ink: Some([0xec, 0xe6, 0xff]), agent_text: Some([0xf1, 0xeb, 0xff]), user_text: Some([0xff, 0xfb, 0xff]),
            rail: Some([0x08, 0x05, 0x14]), scrollbar: Some([0x8d, 0x7f, 0xb8]),
            thinking_ink: Some([0xbd, 0x93, 0xea]), command_ink: Some(cyan), peer_ink: Some([0xdb, 0x93, 0xc9]),
            pattern_color: Some(violet),
            agents: std::array::from_fn(|i| Some([magenta, cyan, [0xff, 0xf3, 0x6b], violet, [0xff, 0x8a, 0x5c], [0x6b, 0xff, 0xd1], [0xd0, 0x9b, 0xff]][i % 7])),
            halo: true, radius: 8, shadow: 32, background: 12, intensity: 14,
            duration: 130, nav_gap: 0, scroll_width: 6,
            ..Self::default()
        }
    }

    /// Fireside embers: warm charcoal, amber light, slow generous motion.
    pub fn ember() -> Self {
        let amber = [0xff, 0x9e, 0x45];
        Self {
            bg: [0x17, 0x0d, 0x07], panel: [0x0e, 0x07, 0x04], raised: [0x26, 0x15, 0x0c],
            line: [0x3d, 0x27, 0x16], text: [0xff, 0xf1, 0xe4], muted: [0xd0, 0xa1, 0x84],
            accent: amber, actions: Some(amber),
            good: [0x8b, 0xe8, 0x9e], bad: [0xff, 0x6f, 0x6f], warn: [0xff, 0xd1, 0x66],
            bubble: [0x2b, 0x19, 0x0e], thinking: [0x1d, 0x10, 0x08], command: [0x12, 0x0a, 0x06], peer: [0x21, 0x13, 0x0a],
            composer: Some([0x2a, 0x18, 0x0e]), field: Some([0x24, 0x14, 0x0b]), button: Some([0x30, 0x1c, 0x10]),
            popup: Some([0x24, 0x14, 0x0b]), hover_fill: Some([0x3a, 0x23, 0x13]), active_nav: Some([0x38, 0x20, 0x10]),
            selection: Some([0x6e, 0x3c, 0x14]), link: Some([0xff, 0xb8, 0x62]), focus: Some(amber), caret: Some(amber),
            terminal: Some([0x0c, 0x06, 0x03]), code_block: Some([0x18, 0x0e, 0x08]), inline_code: Some([0x33, 0x1e, 0x11]),
            code_ink: Some([0xff, 0xea, 0xd6]), agent_text: Some([0xff, 0xf0, 0xe0]), user_text: Some([0xff, 0xf7, 0xee]),
            rail: Some([0x0e, 0x07, 0x04]), scrollbar: Some([0xb0, 0x7e, 0x5e]),
            thinking_ink: Some([0xe8, 0xb0, 0x83]), command_ink: Some([0xff, 0xc9, 0x8a]), peer_ink: Some([0xe8, 0x9a, 0x74]),
            pattern_color: Some(amber),
            agents: std::array::from_fn(|i| Some([amber, [0xff, 0xd1, 0x66], [0xff, 0x6f, 0x6f], [0xff, 0xe8, 0xd1], [0xe2, 0x7a, 0x4f], [0x8b, 0xe8, 0x9e], [0xd9, 0x8a, 0xa5]][i % 7])),
            halo: true, radius: 12, shadow: 36, background: 13, intensity: 12,
            duration: 300, nav_gap: 0, scroll_width: 7,
            ..Self::default()
        }
    }

    /// Deep water: blue-black canvas, teal light, calm medium motion.
    pub fn abyss() -> Self {
        let teal = [0x3e, 0xe6, 0xd8];
        let sky = [0x6f, 0xd3, 0xff];
        Self {
            bg: [0x03, 0x16, 0x1b], panel: [0x02, 0x10, 0x14], raised: [0x0a, 0x2b, 0x33],
            line: [0x16, 0x44, 0x4e], text: [0xe8, 0xfc, 0xff], muted: [0x93, 0xbc, 0xc7],
            accent: teal, actions: Some(teal),
            good: [0x7d, 0xff, 0xb0], bad: [0xff, 0x7a, 0x8a], warn: [0xff, 0xe0, 0x8a],
            bubble: [0x0c, 0x31, 0x3b], thinking: [0x06, 0x20, 0x28], command: [0x04, 0x16, 0x1b], peer: [0x08, 0x26, 0x30],
            composer: Some([0x0b, 0x30, 0x3a]), field: Some([0x09, 0x2b, 0x34]), button: Some([0x10, 0x3a, 0x45]),
            popup: Some([0x0a, 0x2c, 0x36]), hover_fill: Some([0x14, 0x46, 0x52]), active_nav: Some([0x10, 0x40, 0x4c]),
            selection: Some([0x10, 0x5c, 0x62]), link: Some(sky), focus: Some(sky), caret: Some(teal),
            terminal: Some([0x02, 0x0e, 0x12]), code_block: Some([0x05, 0x1e, 0x25]), inline_code: Some([0x14, 0x42, 0x4c]),
            code_ink: Some([0xdc, 0xf7, 0xff]), agent_text: Some([0xe6, 0xfa, 0xff]), user_text: Some([0xf2, 0xff, 0xff]),
            rail: Some([0x02, 0x12, 0x16]), scrollbar: Some([0x6f, 0x9d, 0xaa]),
            thinking_ink: Some([0x8a, 0xd9, 0xe8]), command_ink: Some(sky), peer_ink: Some([0x9a, 0xd8, 0xc8]),
            pattern_color: Some([0x2f, 0xb8, 0xc9]),
            agents: std::array::from_fn(|i| Some([teal, sky, [0x9e, 0xff, 0x9e], [0xd1, 0xf7, 0xff], [0x5c, 0xb8, 0xff], [0x63, 0xe0, 0xa8], [0xc0, 0x9a, 0xff]][i % 7])),
            halo: true, radius: 16, shadow: 40, background: 14, intensity: 12,
            duration: 200, nav_gap: 0, scroll_width: 7,
            ..Self::default()
        }
    }

    /// Violet night sky: soft purple nebula light with a band of stars.
    pub fn nebula() -> Self {
        let lilac = [0xb9, 0x8c, 0xff];
        let pink = [0xff, 0x7a, 0xd9];
        Self {
            bg: [0x0e, 0x07, 0x19], panel: [0x08, 0x04, 0x10], raised: [0x1d, 0x11, 0x36],
            line: [0x35, 0x21, 0x5c], text: [0xf4, 0xed, 0xff], muted: [0xa8, 0x98, 0xcf],
            accent: lilac, actions: Some(lilac),
            good: [0x8a, 0xff, 0xd1], bad: [0xff, 0x7a, 0x9a], warn: [0xff, 0xe0, 0x8a],
            bubble: [0x23, 0x14, 0x45], thinking: [0x15, 0x0b, 0x27], command: [0x0d, 0x07, 0x18], peer: [0x1b, 0x0f, 0x31],
            composer: Some([0x22, 0x14, 0x42]), field: Some([0x1c, 0x10, 0x38]), button: Some([0x29, 0x18, 0x4e]),
            popup: Some([0x20, 0x12, 0x3e]), hover_fill: Some([0x31, 0x1d, 0x5c]), active_nav: Some([0x2d, 0x1a, 0x55]),
            selection: Some([0x46, 0x28, 0x7e]), link: Some(pink), focus: Some(pink), caret: Some(lilac),
            terminal: Some([0x09, 0x05, 0x12]), code_block: Some([0x14, 0x0b, 0x26]), inline_code: Some([0x2e, 0x1b, 0x52]),
            code_ink: Some([0xef, 0xe9, 0xff]), agent_text: Some([0xf0, 0xea, 0xff]), user_text: Some([0xfa, 0xf6, 0xff]),
            rail: Some([0x0a, 0x05, 0x14]), scrollbar: Some([0x9a, 0x88, 0xc4]),
            thinking_ink: Some([0xc9, 0xa8, 0xf2]), command_ink: Some(pink), peer_ink: Some([0xd8, 0x9e, 0xc8]),
            pattern_color: Some([0x8a, 0x6c, 0xff]),
            agents: std::array::from_fn(|i| Some([lilac, pink, [0x7a, 0xe8, 0xff], [0xff, 0xd1, 0xf1], [0x8f, 0xff, 0xd9], [0xd0, 0xc1, 0xff], [0xff, 0xa8, 0x8a]][i % 7])),
            halo: true, radius: 18, shadow: 44, background: 15, intensity: 12,
            duration: 260, nav_gap: 0, scroll_width: 7,
            ..Self::default()
        }
    }

    /// Green phosphor terminal: near-black screen, single green ink, hard
    /// corners, instant transitions and a scanline backdrop. No lit edges.
    pub fn phosphor() -> Self {
        let green = [0x53, 0xff, 0x7a];
        Self {
            bg: [0x04, 0x07, 0x04], panel: [0x02, 0x04, 0x02], raised: [0x0b, 0x12, 0x0b],
            line: [0x1d, 0x2b, 0x1d], text: [0xd3, 0xf5, 0xd6], muted: [0x87, 0xa8, 0x8a],
            accent: green, actions: Some(green),
            good: green, bad: [0xff, 0x6f, 0x6f], warn: [0xd9, 0xff, 0x5e],
            bubble: [0x0e, 0x1a, 0x0f], thinking: [0x08, 0x12, 0x08], command: [0x05, 0x0b, 0x06], peer: [0x0c, 0x16, 0x0c],
            composer: Some([0x0d, 0x19, 0x0e]), field: Some([0x0a, 0x14, 0x0b]), button: Some([0x11, 0x20, 0x12]),
            popup: Some([0x0d, 0x17, 0x0e]), hover_fill: Some([0x17, 0x28, 0x18]), active_nav: Some([0x14, 0x26, 0x15]),
            selection: Some([0x14, 0x3a, 0x1c]), link: Some([0x9d, 0xff, 0xb0]), focus: Some(green), caret: Some(green),
            terminal: Some([0x02, 0x0a, 0x03]), code_block: Some([0x06, 0x10, 0x07]), inline_code: Some([0x12, 0x21, 0x12]),
            code_ink: Some([0xca, 0xff, 0xcd]), agent_text: Some([0xcf, 0xf5, 0xd2]), user_text: Some([0xe8, 0xff, 0xea]),
            rail: Some([0x03, 0x06, 0x03]), scrollbar: Some([0x6f, 0x8f, 0x72]),
            thinking_ink: Some([0x8f, 0xc9, 0x95]), command_ink: Some([0x9d, 0xff, 0xb0]), peer_ink: Some([0xa8, 0xd8, 0xac]),
            pattern_color: Some([0x3d, 0xdc, 0x64]),
            agents: std::array::from_fn(|i| Some([green, [0xb4, 0xff, 0xc4], [0x2e, 0xd9, 0x5e], [0xe8, 0xff, 0x9e], [0x7d, 0xff, 0xd9], [0xd1, 0xff, 0xd8], [0x9e, 0xe8, 0x6f]][i % 7])),
            radius: 2, shadow: 8, background: 16, intensity: 12,
            duration: 110, scroll_width: 6,
            ..Self::default()
        }
    }
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            bg: [21; 3],
            panel: [13; 3],
            raised: [38; 3],
            line: [64; 3],
            text: [243; 3],
            muted: [184; 3],
            accent: [248; 3],
            good: [215; 3],
            bad: [255; 3],
            warn: [230; 3],
            bubble: [57; 3],
            thinking: [34; 3],
            command: [13; 3],
            peer: [31; 3],
            header: None,
            inspector: None,
            composer: None,
            field: None,
            button: None,
            hover_fill: None,
            selection: None,
            link: None,
            focus: None,
            caret: None,
            popup: None,
            terminal: None,
            terminal_text: None,
            agent_text: None,
            user_text: None,
            thinking_ink: None,
            command_ink: None,
            peer_ink: None,
            rail: None,
            active_nav: None,
            inline_code: None,
            code_ink: None,
            scrollbar: None,
            actions: None,
            ansi: [None;16], syntax: 0, code_block: None, scroll_width: 8, shadow: 20,
            background: 0, intensity: 8, pattern_color: None,
            duration: 175, row_height: 36, bubble_width: 82, nav_gap: 8, border: 1,
            agents: [None; N],
            outlined: false,
            halo: false,
            radius: 12,
            spacing: 8,
        }
    }
}

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Look {
    pub palette: Palette,
    pub ui_font: String,
    pub code_font: String,
    pub font_size: f32,
    pub code_size: f32,
    pub chat_width: f32,
    pub compact: bool,
    pub animations: bool,
    pub smooth_scroll: bool,
}
impl Default for Look {
    fn default() -> Self { Self::from_settings(&Settings::default()) }
}
impl Look {
    pub fn from_settings(s: &Settings) -> Self {
        Self { palette: s.palette.clone(), ui_font: s.ui_font.clone(), code_font: s.code_font.clone(),
            font_size: s.font_size, code_size: s.code_size, chat_width: s.chat_width,
            compact: s.compact, animations: s.animations, smooth_scroll: s.smooth_scroll }
    }
    pub fn apply(&self, s: &mut Settings) {
        s.palette.clone_from(&self.palette);
        s.ui_font.clone_from(&self.ui_font);
        s.code_font.clone_from(&self.code_font);
        s.font_size = self.font_size.clamp(11.,20.);
        s.code_size = self.code_size.clamp(10.,20.);
        s.chat_width = self.chat_width.clamp(560.,1400.);
        s.compact = self.compact;
        s.animations = self.animations;
        s.smooth_scroll = self.smooth_scroll;
    }
}

#[derive(Default, Clone, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ReadingState {
    pub offset: Option<f32>,
    pub expanded: std::collections::HashSet<String>,
    pub pins_open: bool,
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
    pub pixel_companions: bool,
    pub animations: bool,
    pub smooth_scroll: bool,
    pub middle_scroll: bool,
    pub bot_tunnel: bool,
    pub bot_policy: crate::grok_bots::Policy,
    pub mute_sounds: bool,
    pub sound_choices: std::collections::BTreeMap<String,bool>,
    pub attention_sound: bool,
    pub completion_sound: bool,
    pub palette: Palette,
    #[serde(default)]
    pub default_theme_revision: u8,
    pub themes: std::collections::BTreeMap<String, Look>,
    pub reading: std::collections::HashMap<String, ReadingState>,
    pub collapsed_projects: std::collections::HashSet<String>,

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
    /// Connections already switched on when found, or set by the user. Finding them again changes nothing.
    pub known_connections: Vec<Agent>,
    pub local: crate::local::Config,
    pub api_text_only: Vec<Agent>,
    pub custom_api_urls: [String; 2],
    /// Direct API providers for which terminal commands are disabled.
    pub anthropic_cache_off: bool,
    pub anthropic_credits: Option<crate::billing::Credits>,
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
    pub graph_limits: std::collections::HashMap<String, u32>,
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
            ui_font: "Inter".into(),
            code_font: "Commit Mono".into(),
            font_size: 14.0,
            code_size: 13.0,
            chat_width: 820.0,
            compact: false,
            tools_collapsed: false,
            animations: true,
            pixel_companions: true,
            smooth_scroll: true,
            middle_scroll: true,
            bot_tunnel: true,
            bot_policy: Default::default(),
            mute_sounds: false, sound_choices: Default::default(),
            attention_sound: true,
            completion_sound: false,
            palette: Palette::resend(),
            default_theme_revision: 2,
            themes: Default::default(),
            reading: Default::default(),
            collapsed_projects: Default::default(),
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
            known_connections: vec![],
            local: Default::default(),
            api_text_only: vec![],
            custom_api_urls: Default::default(),
            anthropic_cache_off: false,
            anthropic_credits: None,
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
            graph_limits: Default::default(),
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
    /// Whether the user can chat with it.
    pub fn is_on(&self, a: Agent) -> bool {
        !self.off.contains(&a) && (!a.connection() || self.enabled_connections.contains(&a))
    }
    /// The user's own choice for a connection, which detection then leaves alone.
    pub fn switch_connection(&mut self, a: Agent, on: bool) {
        self.enabled_connections.retain(|x| *x != a);
        if on { self.enabled_connections.push(a); }
        if !self.known_connections.contains(&a) { self.known_connections.push(a); }
    }
    /// Switch on a connection the first time it is found. True when that changed something.
    pub fn found_connection(&mut self, a: Agent) -> bool {
        // OpenCode 2 runs the same program as OpenCode, and Custom ACP is whatever the user makes it.
        if !a.connection() || matches!(a, Agent::OpenCode2 | Agent::CustomAcp) || self.known_connections.contains(&a) { return false; }
        self.known_connections.push(a);
        if !self.enabled_connections.contains(&a) { self.enabled_connections.push(a); }
        true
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
