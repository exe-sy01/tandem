use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Hash)]
pub enum Agent {
    Claude,
    Codex,
    Grok,
    Cursor,
    OpenCode,
    Copilot,
    Antigravity,
    Kiro,
    Vibe,
    Kimi,
    CustomAcp,
    OpenCode2,
    OpenAI,
    Anthropic,
    Gemini,
    Xai,
    DeepSeek,
    Mistral,
    Groq,
    OpenRouter,
    Together,
    Fireworks,
    GeminiCli,
    JailbrokenAI,
    CustomApi,
    CustomApi2,
    Local,
}
/// How many agents there are.
pub const N: usize = 27;
impl Agent {
    pub const ALL: [Agent; N] = [Agent::Claude, Agent::Codex, Agent::Grok, Agent::Cursor, Agent::OpenCode, Agent::Copilot, Agent::Antigravity, Agent::Kiro, Agent::Vibe, Agent::Kimi, Agent::CustomAcp, Agent::OpenCode2, Agent::OpenAI, Agent::Anthropic, Agent::Gemini, Agent::Xai, Agent::DeepSeek, Agent::Mistral, Agent::Groq, Agent::OpenRouter, Agent::Together, Agent::Fireworks, Agent::GeminiCli, Agent::JailbrokenAI, Agent::CustomApi, Agent::CustomApi2, Agent::Local];
    pub fn i(self) -> usize {
        self as usize
    }
    pub fn name(self) -> &'static str {
        match self {
            Agent::Claude => "Claude",
            Agent::Codex => "ChatGPT",
            Agent::Grok => "Grok",
            Agent::Cursor => "Cursor",
            Agent::OpenCode => "OpenCode",
            Agent::Copilot => "Copilot",
            Agent::Antigravity => "Antigravity",
            Agent::Kiro => "Kiro",
            Agent::Vibe => "Vibe",
            Agent::Kimi => "Kimi",
            Agent::CustomAcp => "Custom ACP",
            Agent::OpenCode2 => "OpenCode 2",
            Agent::GeminiCli => "Gemini CLI",
            api => api.api().expect("API connection").name,
        }
    }
    pub fn named(n: &str) -> Option<Agent> {
        let n = n.trim().trim_start_matches('@');
        Agent::ALL.into_iter().find(|a| a.name().eq_ignore_ascii_case(n)).or_else(|| n.eq_ignore_ascii_case("codex").then_some(Agent::Codex))
    }
    /// What has to be installed for it.
    pub fn program(self) -> &'static str {
        match self {
            Agent::Claude => "Claude Code",
            Agent::Codex => "Codex",
            Agent::Grok => "Grok CLI",
            Agent::Cursor => "Cursor CLI",
            other => other.name(),
        }
    }
    /// Driven over the Agent Client Protocol.
    pub fn is_acp(self) -> bool {
        self.api().is_none() && !matches!(self, Agent::Claude | Agent::Codex)
    }
    pub fn api(self) -> Option<&'static crate::api::Provider> {
        if self == Agent::Local { return Some(&crate::api::LOCAL); }
        crate::api::PROVIDERS.iter().find(|p| p.agent == self)
    }
    pub fn api_catalog(self) -> bool {
        matches!(self, Agent::OpenCode | Agent::OpenCode2)
    }
    pub fn connection(self) -> bool {
        self.i() >= Agent::OpenCode.i()
    }
    pub fn author(self) -> Author {
        match self {
            Agent::Claude => Author::Claude,
            Agent::Codex => Author::Codex,
            Agent::Grok => Author::Grok,
            Agent::Cursor => Author::Cursor,
            Agent::OpenCode => Author::OpenCode,
            Agent::Copilot => Author::Copilot,
            Agent::Antigravity => Author::Antigravity,
            Agent::Kiro => Author::Kiro,
            Agent::Vibe => Author::Vibe,
            Agent::Kimi => Author::Kimi,
            Agent::CustomAcp => Author::CustomAcp,
            Agent::OpenCode2 => Author::OpenCode2,
            Agent::OpenAI => Author::OpenAI,
            Agent::Anthropic => Author::Anthropic,
            Agent::Gemini => Author::Gemini,
            Agent::Xai => Author::Xai,
            Agent::DeepSeek => Author::DeepSeek,
            Agent::Mistral => Author::Mistral,
            Agent::Groq => Author::Groq,
            Agent::OpenRouter => Author::OpenRouter,
            Agent::Together => Author::Together,
            Agent::Fireworks => Author::Fireworks,
            Agent::GeminiCli => Author::GeminiCli,
            Agent::JailbrokenAI => Author::JailbrokenAI,
            Agent::CustomApi => Author::CustomApi,
            Agent::CustomApi2 => Author::CustomApi2,
            Agent::Local => Author::Local,

        }
    }
    pub fn target(self) -> Target {
        Target(1 << self.i())
    }
}
/// "Claude", "Claude and Grok", "Claude, ChatGPT and Grok".
pub fn join_names(l: &[Agent], last: &str) -> String {
    let n: Vec<&str> = l.iter().map(|a| a.name()).collect();
    match n.split_last() {
        Some((z, rest)) if !rest.is_empty() => format!("{} {last} {z}", rest.join(", ")),
        Some((z, _)) => z.to_string(),
        None => String::new(),
    }
}

/// One entry each, however many there were when it was saved: more agents may have been added since.
pub fn fill<'de, D: serde::Deserializer<'de>, T: Deserialize<'de> + Default, const M: usize>(d: D) -> Result<[T; M], D::Error> {
    let mut v = Vec::<T>::deserialize(d)?.into_iter();
    Ok(std::array::from_fn(|_| v.next().unwrap_or_default()))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Author {
    User,
    Claude,
    Codex,
    Grok,
    Cursor,
    OpenCode,
    Copilot,
    Antigravity,
    Kiro,
    Vibe,
    Kimi,
    CustomAcp,
    OpenCode2,
    OpenAI,
    Anthropic,
    Gemini,
    Xai,
    DeepSeek,
    Mistral,
    Groq,
    OpenRouter,
    Together,
    Fireworks,
    GeminiCli,
    JailbrokenAI,
    CustomApi,
    CustomApi2,
    Local,
    System,
}
impl Author {
    pub fn agent(self) -> Option<Agent> {
        Agent::ALL.into_iter().find(|a| a.author() == self)
    }
}

/// Which agents a message is for, one bit each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Target(pub u32);
impl Target {
    /// Claude and ChatGPT.
    pub const PAIR: Target = Target(0b11);
    pub fn of(l: &[Agent]) -> Target {
        Target(l.iter().fold(0, |t, a| t | 1 << a.i()))
    }
    pub fn includes(self, a: Agent) -> bool {
        self.0 & (1 << a.i()) != 0
    }
    pub fn agents(self) -> Vec<Agent> {
        Agent::ALL.into_iter().filter(|a| self.includes(*a)).collect()
    }
    pub fn many(self) -> bool {
        self.0.count_ones() > 1
    }
    pub fn label(self) -> String {
        join_names(&self.agents(), "and")
    }
    /// Add or remove one, but never leave nobody.
    pub fn toggled(self, a: Agent) -> Target {
        let t = Target(self.0 ^ (1 << a.i()));
        if t.0 == 0 { self } else { t }
    }
}
impl Default for Target {
    fn default() -> Self {
        Target::PAIR
    }
}
impl Serialize for Target {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        // Chats saved before there were more than two agents use these names.
        let t = if *self == Target::PAIR { "Both".to_string() } else { self.agents().iter().map(|a| format!("{a:?}")).collect::<Vec<_>>().join("+") };
        s.serialize_str(&t)
    }
}
impl<'de> Deserialize<'de> for Target {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let t = String::deserialize(d)?;
        let l: Vec<Agent> = t.split('+').filter_map(|n| Agent::ALL.into_iter().find(|a| format!("{a:?}") == n)).collect();
        Ok(if l.is_empty() { Target::PAIR } else { Target::of(&l) })
    }
}

/// How a message to several agents is played out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Flow {
    #[default]
    Parallel,
    Discuss,
    Review,
    Plan,
    /// A group chat: each answers the user in turn, seeing what the others said.
    Chat,
    /// Everyone answers at once without seeing the others, then the lead combines the answers.
    Merge,
    /// One works alone; the project's checks run on each snapshot until they pass.
    Fix,
}
impl Flow {
    pub const ALL: [Flow; 7] = [Flow::Chat, Flow::Parallel, Flow::Merge, Flow::Discuss, Flow::Review, Flow::Fix, Flow::Plan];
    pub fn label(self) -> &'static str {
        match self {
            Flow::Chat => "Chat",
            Flow::Parallel => "All at once",
            Flow::Discuss => "Discuss",
            Flow::Review => "Build & review",
            Flow::Plan => "Plan together",
            Flow::Merge => "Answer & combine",
            Flow::Fix => "Fix until green",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Flow::Chat => "Everyone answers you, one after another, and each sees what the others said",
            Flow::Parallel => "Everyone answers at the same time, without seeing each other's replies",
            Flow::Discuss => "They talk it through in turns until they agree",
            Flow::Review => "One builds, the others review, then the first fixes",
            Flow::Plan => "Everyone contributes and branches questions before you approve a plan",
            Flow::Merge => "Everyone answers at the same time without seeing the others, then the lead combines the answers into one",
            Flow::Fix => "One works alone; the project's checks run on each snapshot and failures go back until they all pass",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum ToolState {
    Running,
    Done,
    Failed,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct FileDiff {
    pub path: String,
    /// "add", "update" or "delete"
    pub kind: String,
    /// Unified diff body, hunks only.
    pub diff: String,
}
impl FileDiff {
    pub fn counts(&self) -> (usize, usize) {
        let mut n = (0, 0);
        for l in self.diff.lines() {
            if l.starts_with('+') && !l.starts_with("+++") {
                n.0 += 1;
            } else if l.starts_with('-') && !l.starts_with("---") {
                n.1 += 1;
            }
        }
        n
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Body {
    Text {
        text: String,
        #[serde(default)]
        to: Option<Target>,
        #[serde(default)]
        files: Vec<String>,
        /// Sent by one agent to another through the bridge.
        #[serde(default)]
        peer: bool,
    },
    Thinking {
        text: String,
    },
    Tool {
        call: String,
        name: String,
        title: String,
        input: String,
        output: String,
        state: ToolState,
        #[serde(default)]
        diffs: Vec<FileDiff>,
    },
    Notice {
        text: String,
        #[serde(default)]
        error: bool,
    },
    /// Something an agent published, shown where it was made.
    Artifact {
        id: String,
        title: String,
        kind: String,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Item {
    pub id: String,
    pub author: Author,
    pub ts: i64,
    pub body: Body,
    /// Which of the agent's turns this belongs to, for grouping.
    #[serde(default)]
    pub turn: u64,
    /// The model that wrote it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// Machine-readable details for a persisted review handoff or verdict notice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<serde_json::Value>,
    #[serde(default, skip_serializing_if="Option::is_none")]
    pub bot: Option<crate::grok_bots::Reply>,
    /// Successful skill loads for this reply, independent of the live skill list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub used_skills: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_usage: Option<crate::billing::Usage>,
    #[serde(skip)]
    pub live: bool,
    /// Bumped on every change, so views can cache by it.
    #[serde(skip)]
    pub rev: u32,
}
impl Item {
    pub fn new(author: Author, body: Body) -> Self {
        Self { id: uuid::Uuid::new_v4().to_string(), author, ts: crate::util::now(), body, turn: 0, model: String::new(), review: None, bot: None, api_usage: None, used_skills: vec![], live: false, rev: 0 }
    }

    /// Older transcripts may only have the completed tool event. Avoid inferring
    /// a load from a request, which could have failed or disabled a skill.
    pub fn recorded_skill(&self) -> Option<String> {
        let Body::Tool { name, title, output, state: ToolState::Done, .. } = &self.body else { return None };
        if name == "Skill" && self.author == Agent::Claude.author() && !title.trim().is_empty() {
            return Some(title.clone());
        }
        if !matches!(name.as_str(), "tandem · skill read" | "tandem · skill toggle") { return None; }
        let result: serde_json::Value = serde_json::from_str(output).ok()?;
        if result["active"] == false || !result["content"].is_string() { return None; }
        result["name"].as_str().filter(|s| !s.trim().is_empty()).map(str::to_owned)
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum SkillMode {
    #[default]
    Auto,
    Provider,
    Off,
}

/// Keep the display name with the activation so switching projects or refreshing
/// the catalogue cannot change what a running agent loaded.
#[derive(Clone, Debug, PartialEq)]
pub struct ActiveSkill {
    pub name: String,
    pub path: String,
    pub source: Agent,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct AgentCfg {
    pub context_window: u32,
    pub specialist: String,
    pub adaptive: bool,
    pub skills: SkillMode,
    /// Selected by this agent in this chat. Never persist in defaults or presets.
    #[serde(skip)]
    pub active_skills: Vec<ActiveSkill>,
    /// Empty means "whatever the CLI is configured to use".
    pub model: String,
    pub effort: String,
    pub perm: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionCfg {
    pub reference_folders: Vec<String>,
    pub routing: bool,
    pub recovery: bool,
    pub fallback: Option<Agent>,
    pub recall_notes: bool,
    pub retrieve_code: bool,
    pub graph_context: bool,
    pub claude: AgentCfg,
    pub codex: AgentCfg,
    pub grok: AgentCfg,
    pub cursor: AgentCfg,
    #[serde(deserialize_with = "connection_configs")]
    pub connections: [AgentCfg; N - 4],
    pub target: Target,
    pub flow: Flow,
    pub rounds: u32,
    pub lead: Agent,
    /// Messages kept in front of the agents, by item id.
    pub pinned: Vec<String>,
    /// Copied from another chat: an agent that has not answered here yet is given its history.
    pub forked: bool,
    /// Each agent works in a copy of the project of its own.
    pub separate: bool,
    pub copies: Vec<crate::copies::Copy>,
    /// A conversation, as in the agents' own chat apps, rather than work on code.
    pub talk: bool,
    pub game_development: bool,
}
fn connection_configs<'de, D: serde::Deserializer<'de>>(d: D) -> Result<[AgentCfg; N - 4], D::Error> {
    let mut configs: [AgentCfg; N - 4] = fill(d)?;
    // Older API chats only had the placeholder "ask" (workspace tools).
    for (agent, cfg) in Agent::ALL[4..].iter().zip(&mut configs) {
        if agent.api().is_some() && matches!(cfg.perm.as_str(), "" | "ask") {
            cfg.perm = if *agent == Agent::Local { "read" } else { "write" }.into();
        }
    }
    Ok(configs)
}
impl Default for SessionCfg {
    fn default() -> Self {
        Self {
            routing: false, reference_folders:vec![], recovery: false, fallback: None, recall_notes: false, retrieve_code: false, graph_context: false,
            claude: AgentCfg { perm: "auto".into(), ..Default::default() },
            codex: AgentCfg { perm: "full".into(), ..Default::default() },
            grok: AgentCfg { perm: "auto".into(), ..Default::default() },
            cursor: AgentCfg { perm: "auto".into(), model: "grok-4.7".into(), ..Default::default() },
            connections: std::array::from_fn(|i| AgentCfg { perm: if Agent::ALL[i+4] == Agent::Local { "read" } else if Agent::ALL[i+4].api().is_some() { "write" } else { "ask" }.into(), ..Default::default() }),
            target: Target::PAIR,
            flow: Flow::Chat,
            rounds: 3,
            lead: Agent::Claude,
            pinned: vec![],
            talk: false,
            game_development: false,
            forked: false,
            separate: false,
            copies: vec![],
        }
    }
}
impl SessionCfg {
    pub fn of(&self, a: Agent) -> &AgentCfg {
        match a {
            Agent::Claude => &self.claude,
            Agent::Codex => &self.codex,
            Agent::Grok => &self.grok,
            Agent::Cursor => &self.cursor,
            other => &self.connections[other.i() - 4],
        }
    }
    pub fn of_mut(&mut self, a: Agent) -> &mut AgentCfg {
        match a {
            Agent::Claude => &mut self.claude,
            Agent::Codex => &mut self.codex,
            Agent::Grok => &mut self.grok,
            Agent::Cursor => &mut self.cursor,
            other => &mut self.connections[other.i() - 4],
        }
    }
}

/// (id, label, what it means)
pub type Choice = (&'static str, &'static str, &'static str);
pub const CLAUDE_PERMS: [Choice; 5] = [
    ("plan", "Plan only", "Reads and plans, changes nothing"),
    ("default", "Ask", "Asks before edits and commands"),
    ("acceptEdits", "Accept edits", "Edits freely, asks before commands"),
    ("auto", "Auto", "Runs on its own; a safety check stops risky actions"),
    ("bypassPermissions", "Bypass all", "No checks at all"),
];
pub const CODEX_PERMS: [Choice; 4] = [
    ("read", "Read only", "Reads files; asks before anything else"),
    ("ask", "Ask", "Edits in the project; asks for anything untrusted"),
    ("auto", "Auto", "Edits and runs inside the project; asks to leave it"),
    ("full", "Full access", "No sandbox and no prompts, anywhere on this PC"),
];
pub const GROK_PERMS: [Choice; 4] = [
    ("plan", "Plan only", "Reads and plans, changes nothing"),
    ("ask", "Ask", "Asks before edits and commands"),
    ("auto", "Auto", "Runs on its own; a safety check asks about risky actions"),
    ("full", "Full access", "No prompts, anywhere on this PC"),
];
pub const CURSOR_PERMS: [Choice; 5] = [
    ("read", "Answer only", "Reads and answers, changes nothing"),
    ("plan", "Plan only", "Reads and plans, changes nothing"),
    ("ask", "Ask", "Asks before commands that are not on your Cursor allowlist"),
    ("auto", "Auto", "Runs on its own; a safety check asks about risky actions"),
    ("full", "Full access", "Runs everything without asking"),
];
pub const GEMINI_PERMS: [Choice; 4] = [
    ("plan", "Plan only", "Reads and plans, changes nothing"),
    ("ask", "Ask", "Asks before edits and commands"),
    ("auto", "Accept edits", "Edits freely, asks before commands"),
    ("full", "Full access", "No prompts at all"),
];
pub const ANTIGRAVITY_PERMS: [Choice; 5] = [
    ("plan", "Plan only", "Plans first, then asks before acting"),
    ("ask", "Ask", "Asks before edits and commands"),
    ("edits", "Accept edits", "Edits freely, asks before commands"),
    ("auto", "Auto", "Edits and runs safe commands; asks before anything irreversible"),
    ("full", "Never ask", "Approves every edit and command itself, including ones that cannot be undone"),
];
pub const KIMI_PERMS: [Choice; 4] = [
    ("plan", "Plan only", "Reads and plans, changes nothing"),
    ("ask", "Ask", "Asks before edits and commands"),
    ("auto", "Auto", "Edits and runs routine commands; can still ask about sensitive ones"),
    ("full", "Never ask", "Approves every edit and command itself, including sensitive ones"),
];
pub fn perms(a: Agent) -> &'static [Choice] {
    match a {
        Agent::Claude => &CLAUDE_PERMS,
        Agent::Codex => &CODEX_PERMS,
        Agent::Grok => &GROK_PERMS,
        Agent::Cursor => &CURSOR_PERMS,
        Agent::GeminiCli => &GEMINI_PERMS,
        Agent::Antigravity => &ANTIGRAVITY_PERMS,
        Agent::Kimi => &KIMI_PERMS,
        a if a.api().is_some() => &[
            ("write", "Read & write", "Read, create and edit text files in this project"),
            ("read", "Read only", "List and read files without editing them"),
        ],
        _ => &[("ask", "CLI permissions", "Use the provider CLI permission settings"), ("plan", "Plan only", "Require the CLI planning mode")],
    }
}
pub fn perm_label(a: Agent, id: &str) -> &'static str {
    perms(a).iter().find(|p| p.0 == id).map(|p| p.1).unwrap_or("Ask")
}

#[derive(Clone, Debug, Default)]
pub struct ModelInfo {
    /// Exact model, so a choice does not drift when an alias moves on.
    pub id: String,
    /// The CLI's own name for it, such as "opus".
    pub alias: String,
    pub name: String,
    pub desc: String,
    pub efforts: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LimitWindow {
    pub label: String,
    pub used: f32,
    pub resets: i64,
}

#[derive(Clone, Debug)]
pub struct Question {
    pub id: String,
    pub text: String,
    pub options: Vec<(String, String)>,
    pub multi: bool,
    pub picked: Vec<usize>,
    pub other: String,
}

#[derive(Clone, Debug)]
pub struct Approval {
    pub agent: Agent,
    /// Protocol request id, echoed back verbatim.
    pub req: serde_json::Value,
    pub method: String,
    pub title: String,
    pub detail: String,
    pub raw: serde_json::Value,
    pub questions: Vec<Question>,
}

#[derive(Clone, Debug)]
pub enum Decision {
    Allow,
    AllowSession,
    Deny,
    Answers(Vec<Question>),
}

/// What an agent process reports to the engine.
#[derive(Clone, Debug)]
pub enum Ev {
    Ready { resume: String, model: String, perm: Option<String> },
    TextDelta { id: String, text: String },
    TextDone { id: String, text: String },
    ThinkDelta { id: String, text: String },
    ToolStart { id: String, name: String, title: String, input: String },
    ToolDelta { id: String, text: String },
    ToolEnd { id: String, output: String, ok: bool, diffs: Vec<FileDiff> },
    Todos(Vec<(String, String)>),
    Approval(Box<Approval>),
    ApprovalGone(serde_json::Value),
    TurnStarted(String),
    TurnDone { error: Option<String> },
    Context { used: u64, max: u64 },
    ApiSpend(String, crate::billing::Usage),
    Spent { model: String, input: u64, cached: u64, output: u64 },
    Perm(String),
    /// The model actually answering.
    /// A subagent started (true) or ended.
    Subagent(String, bool),
    /// Optional short label for a live helper. Never forwarded to the conversation.
    HelperLabel(String, String),
    /// A message sent mid-turn has been read.
    Read(String),
    /// It could not be taken by that turn.
    Unread(String),
    Served(String),
    Notice(String, bool),
    Exited(Option<String>),
}

/// Account-level news, not tied to one session.
#[derive(Clone, Debug)]
pub enum Global {
    Models(Agent, Vec<ModelInfo>),
    ApiModels(Agent, String, Result<Vec<ModelInfo>, String>),
    Clis(Agent, Vec<crate::util::Cli>),
    /// Whether a direct API has a key for this base URL.
    ApiKey(Agent, String, bool),
    /// What "Default" means right now: model, effort.
    Default(Agent, String, String),
    Account(Agent, AccountInfo),
    Limits(Agent, Vec<LimitWindow>),
    Commands(Vec<(String, String)>),
    Mcp(Agent, Vec<McpRow>),
    Toast(String, bool),
    /// A title written for a chat: its id, the title.
    Title(String, String),
    CodexDown(String),
}

#[derive(Clone, Debug, Default)]
pub struct AccountInfo {
    pub plan: String,
    pub subscription: bool,
    pub signed_in: bool,
    pub error: String,
}

#[derive(Clone, Debug)]
pub struct McpRow {
    pub agent: Agent,
    pub name: String,
    pub target: String,
    pub enabled: bool,
    pub status: String,
    /// Came from a plugin or connector, so it is not ours to remove.
    pub managed: bool,
}

#[derive(Clone, Debug)]
pub struct SkillRow {
    pub agent: Agent,
    pub name: String,
    pub desc: String,
    pub path: String,
    pub scope: String,
    pub enabled: bool,
}

/// The project as it was before a turn, and after it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Checkpoint {
    pub agent: Agent,
    pub turn: u64,
    pub pre: String,
    #[serde(default)]
    pub post: Option<String>,
    /// What the turn changed, relative to the project.
    #[serde(default)]
    pub files: Vec<String>,
    #[serde(default)]
    pub undone: bool,
    /// The folder it was taken of, when not the chat's own.
    #[serde(default)]
    pub cwd: String,
}

pub struct SnapshotChanges {
    pub files: Vec<String>,
    pub shared: bool,
}

pub enum Msg {
    UserSkills([Vec<SkillRow>; 3]),
    History { id: String, result: Result<(Vec<Item>, Vec<Checkpoint>), String> },
    Bot(crate::grok_bots::Event),
    Indexed { key: String, started: std::time::Instant, result: Result<usize, String> },
    Agent { session: String, agent: Agent, run: u64, ev: Ev },
    /// Codex shares one process; the engine maps threads to sessions.
    Thread { thread: String, ev: Ev },
    CodexReply { tag: crate::codex::Tag, result: Result<serde_json::Value, String> },
    Global(Global),
    Hub(crate::hub::HubReq),
    MediaReady { request: crate::hub::HubReq, turn:u64, root:String, file:std::path::PathBuf },
    BrowserScreenshot { request: crate::hub::HubReq, turn: u64, data: Vec<u8> },
    ApiTool { run: u64, request: crate::hub::HubReq },
    /// A snapshot is ready: before a turn (`changes` is None) or after it.
    Snap { session: String, agent: Agent, turn: u64, cwd: String, result: Result<String, String>, changes: Option<SnapshotChanges> },
    ReviewBase { session: String, agent: Agent, turn: u64, id: String, result: Result<crate::snap::ReviewBase, String> },
    ReviewArtifact { session: String, agent: Agent, id: String, result: Result<crate::snap::ReviewArtifact, String> },
    CheckDone { session: String, id: String, result: crate::project::CheckResult },
    /// An agent's own copy of the project is ready.
    Copy { session: String, agent: Agent, result: Result<crate::copies::Copy, String> },
    /// What an agent changed in its copy.
    CopyChanges { session: String, agent: Agent, changes: Vec<crate::copies::Change> },
}

/// Model the user's choice refers to, by exact id or by the CLI's alias.
pub fn find_model<'a>(models: &'a [ModelInfo], id: &str) -> Option<&'a ModelInfo> {
    let bare = |x: &str| x.trim_end_matches("[1m]").to_string();
    models
        .iter()
        .find(|m| m.id == id)
        .or_else(|| models.iter().find(|m| m.alias == id))
        .or_else(|| models.iter().find(|m| bare(&m.id) == bare(id) || bare(&m.alias) == bare(id)))
}
/// Readable name, falling back to a tidied id for models not in the list.
pub fn model_name(models: &[ModelInfo], id: &str) -> String {
    if let Some(m) = find_model(models, id) {
        return m.name.clone();
    }
    let t = id.trim_end_matches("[1m]");
    if let Some(r) = t.strip_prefix("claude-") {
        // claude-opus-5-5 -> Opus 5.5
        let mut p = r.split('-');
        let fam = p.next().unwrap_or("");
        let ver: Vec<&str> = p.take_while(|x| x.len() < 4 && x.chars().all(|c| c.is_ascii_digit())).collect();
        if !fam.is_empty() && !ver.is_empty() && fam.chars().all(|c| c.is_ascii_alphabetic()) {
            return format!("{}{} {}", fam[..1].to_uppercase(), &fam[1..], ver.join("."));
        }
    }
    t.to_string()
}
/// A model id that is safe to pass on a command line.
pub fn valid_model(id: &str) -> bool {
    !id.is_empty() && id.len() < 100 && id.starts_with(|c: char| c.is_ascii_alphanumeric()) && id.chars().all(|c| c.is_ascii_alphanumeric() || "-_.:/[]".contains(c))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_lookup() {
        let m = vec![ModelInfo { id: "claude-fable-5-2[1m]".into(), alias: "fable[1m]".into(), name: "Fable 5.2".into(), ..Default::default() }];
        assert_eq!(model_name(&m, "fable[1m]"), "Fable 5.2");
        assert_eq!(model_name(&m, "claude-fable-5-2"), "Fable 5.2");
        assert_eq!(model_name(&m, "claude-opus-5-5"), "Opus 5.5");
        assert_eq!(model_name(&m, "claude-haiku-4-5-20251001"), "Haiku 4.5");
        assert_eq!(model_name(&m, "gpt-6.2-sol"), "gpt-6.2-sol");
    }
    #[test]
    fn targets_read_old_chats_and_round_trip() {
        let get = |t: &str| serde_json::from_str::<Target>(t).unwrap();
        assert_eq!(get("\"Both\""), Target::PAIR);
        assert_eq!(get("\"Codex\""), Agent::Codex.target());
        for t in [Target::PAIR, Agent::Grok.target(), Target::of(&[Agent::Claude, Agent::Cursor])] {
            assert_eq!(get(&serde_json::to_string(&t).unwrap()), t);
        }
        assert_eq!(Target::of(&Agent::ALL[..4]).label(), "Claude, ChatGPT, Grok and Cursor");
        assert_eq!(Agent::Grok.target().toggled(Agent::Grok), Agent::Grok.target());
        // Settings from before there were four.
        let c: SessionCfg = serde_json::from_str(r#"{"claude":{"perm":"plan"},"target":"Both"}"#).unwrap();
        assert_eq!((c.claude.perm.as_str(), c.grok.perm.as_str(), c.cursor.perm.as_str()), ("plan", "auto", "auto"));
    }
    #[test]
    fn chats_saved_with_fewer_agents_keep_their_settings() {
        let old: Vec<AgentCfg> = (0..18).map(|n| AgentCfg { model: format!("m{n}"), ..Default::default() }).collect();
        let c: SessionCfg = serde_json::from_value(serde_json::json!({"claude":{"perm":"plan"},"connections":old,"talk":true})).unwrap();
        assert_eq!((c.claude.perm.as_str(), c.connections[17].model.as_str(), c.talk), ("plan", "m17", true));
        assert_eq!(c.of(Agent::GeminiCli).model, "");
    }
    #[test]
    fn model_ids_cannot_be_flags() {
        assert!(valid_model("claude-fable-5-2[1m]") && valid_model("gpt-6.2-sol"));
        for x in ["", "--yolo", "a b", "x;y", "\"q"] {
            assert!(!valid_model(x), "{x}");
        }
    }
}
