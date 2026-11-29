use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Hash)]
pub enum Agent {
    Claude,
    Codex,
}
impl Agent {
    pub const ALL: [Agent; 2] = [Agent::Claude, Agent::Codex];
    pub fn i(self) -> usize {
        self as usize
    }
    pub fn other(self) -> Agent {
        match self {
            Agent::Claude => Agent::Codex,
            Agent::Codex => Agent::Claude,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Agent::Claude => "Claude",
            Agent::Codex => "ChatGPT",
        }
    }
    pub fn author(self) -> Author {
        match self {
            Agent::Claude => Author::Claude,
            Agent::Codex => Author::Codex,
        }
    }
    pub fn target(self) -> Target {
        match self {
            Agent::Claude => Target::Claude,
            Agent::Codex => Target::Codex,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Author {
    User,
    Claude,
    Codex,
    System,
}
impl Author {
    pub fn agent(self) -> Option<Agent> {
        match self {
            Author::Claude => Some(Agent::Claude),
            Author::Codex => Some(Agent::Codex),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Target {
    #[default]
    Both,
    Claude,
    Codex,
}
impl Target {
    pub fn includes(self, a: Agent) -> bool {
        matches!((self, a), (Target::Both, _) | (Target::Claude, Agent::Claude) | (Target::Codex, Agent::Codex))
    }
    pub fn label(self) -> &'static str {
        match self {
            Target::Both => "Both",
            Target::Claude => "Claude",
            Target::Codex => "ChatGPT",
        }
    }
}

/// How a message to both agents is played out.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, Default)]
pub enum Flow {
    #[default]
    Parallel,
    Discuss,
    Review,
}
impl Flow {
    pub const ALL: [Flow; 3] = [Flow::Parallel, Flow::Discuss, Flow::Review];
    pub fn label(self) -> &'static str {
        match self {
            Flow::Parallel => "Side by side",
            Flow::Discuss => "Discuss",
            Flow::Review => "Build & review",
        }
    }
    pub fn hint(self) -> &'static str {
        match self {
            Flow::Parallel => "Both answer at the same time, independently",
            Flow::Discuss => "They talk it through in turns until they agree",
            Flow::Review => "One builds, the other reviews, then the first fixes",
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
        /// Sent by one agent to the other through the bridge.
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
    #[serde(skip)]
    pub live: bool,
    /// Bumped on every change, so views can cache by it.
    #[serde(skip)]
    pub rev: u32,
}
impl Item {
    pub fn new(author: Author, body: Body) -> Self {
        Self { id: uuid::Uuid::new_v4().to_string(), author, ts: crate::util::now(), body, turn: 0, live: false, rev: 0 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Default)]
#[serde(default)]
pub struct AgentCfg {
    /// Empty means "whatever the CLI is configured to use".
    pub model: String,
    pub effort: String,
    pub perm: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionCfg {
    pub claude: AgentCfg,
    pub codex: AgentCfg,
    pub target: Target,
    pub flow: Flow,
    pub rounds: u32,
    pub lead: Agent,
}
impl Default for SessionCfg {
    fn default() -> Self {
        Self {
            claude: AgentCfg { perm: "auto".into(), ..Default::default() },
            codex: AgentCfg { perm: "full".into(), ..Default::default() },
            target: Target::Both,
            flow: Flow::Parallel,
            rounds: 3,
            lead: Agent::Claude,
        }
    }
}
impl SessionCfg {
    pub fn of(&self, a: Agent) -> &AgentCfg {
        match a {
            Agent::Claude => &self.claude,
            Agent::Codex => &self.codex,
        }
    }
    pub fn of_mut(&mut self, a: Agent) -> &mut AgentCfg {
        match a {
            Agent::Claude => &mut self.claude,
            Agent::Codex => &mut self.codex,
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
pub fn perms(a: Agent) -> &'static [Choice] {
    match a {
        Agent::Claude => &CLAUDE_PERMS,
        Agent::Codex => &CODEX_PERMS,
    }
}
pub fn perm_label(a: Agent, id: &str) -> &'static str {
    perms(a).iter().find(|p| p.0 == id).map(|p| p.1).unwrap_or("Ask")
}

#[derive(Clone, Debug, Default)]
pub struct ModelInfo {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub efforts: Vec<String>,
    pub auto_ok: bool,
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
    pub header: String,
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
    Spent { model: String, input: u64, cached: u64, output: u64 },
    Perm(String),
    Notice(String, bool),
    Exited(Option<String>),
}

/// Account-level news, not tied to one session.
#[derive(Clone, Debug)]
pub enum Global {
    Models(Agent, Vec<ModelInfo>),
    Account(Agent, AccountInfo),
    Limits(Agent, Vec<LimitWindow>),
    Commands(Vec<(String, String)>),
    Daily(Vec<(String, u64)>),
    Mcp(Agent, Vec<McpRow>),
    Skills(Agent, Vec<SkillRow>),
    Toast(String, bool),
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

pub enum Msg {
    Agent { session: String, agent: Agent, run: u64, ev: Ev },
    /// Codex shares one process; the engine maps threads to sessions.
    Thread { thread: String, ev: Ev },
    CodexReply { tag: crate::codex::Tag, result: Result<serde_json::Value, String> },
    Global(Global),
    Hub(crate::hub::HubReq),
}
