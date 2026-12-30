//! Drives agents that speak the Agent Client Protocol: Grok (`grok agent stdio`) and Cursor (`agent acp`).
//! One process serves one chat.
use crate::claude::{answer_labels, front_matter, mcp_target};
use crate::hub::PEER_TOOLS;
use crate::model::*;
use crate::util;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

pub const SIGNED_OUT: &str = "Not signed in";

/// What a reply belongs to.
#[derive(Clone, PartialEq, Debug)]
enum Tag {
    Init,
    Auth,
    Open { load: bool },
    /// The mode has to be in force before the message goes out.
    Mode,
    Effort,
    Model(String),
    Prompt,
    Steer(String),
    Quiet,
}

pub struct Spawn<'a> {
    pub agent: Agent,
    pub args: &'a str,
    pub exe: &'a Path,
    pub cwd: &'a str,
    pub cfg: &'a AgentCfg,
    pub resume: Option<&'a str>,
    pub system: String,
    pub mcp: Option<Value>,
}

/// Shared by the engine, which sends, and the reader, which answers the agent.
struct Link {
    stdin: ChildStdin,
    next: u64,
    pending: HashMap<u64, Tag>,
    session: String,
    /// The message to send once the session is open.
    waiting: Option<Vec<Value>>,
    selected_model: String,
    configuring: bool,
    startup_error: Option<String>,
    /// Sent with the first message, for agents without a place for instructions.
    intro: String,
    open: Value,
    resume: String,
    mode: Option<&'static str>,
    /// The effort to set once the session is open, for agents that cannot start with it.
    effort: String,
    /// Reports that a turn is under way.
    started: Box<dyn Fn() + Send>,
}
impl Link {
    fn write(&mut self, v: &Value) -> Result<(), String> {
        writeln!(self.stdin, "{v}").and_then(|_| self.stdin.flush()).map_err(|e| e.to_string())
    }
    fn call(&mut self, tag: Tag, method: &str, params: Value) -> Result<(), String> {
        self.next += 1;
        self.pending.insert(self.next, tag);
        let m = json!({"jsonrpc":"2.0","id":self.next,"method":method,"params":params});
        self.write(&m)
    }
    fn notify(&mut self, method: &str, params: Value) {
        let _ = self.write(&json!({"jsonrpc":"2.0","method":method,"params":params}));
    }
    fn start_session(&mut self) -> Result<(), String> {
        let mut p = self.open.clone();
        if self.resume.is_empty() {
            return self.call(Tag::Open { load: false }, "session/new", p);
        }
        p["sessionId"] = json!(self.resume);
        self.call(Tag::Open { load: true }, "session/load", p)
    }
    /// Set what has to be set, and then send the waiting message.
    fn begin(&mut self) -> Result<(), String> {
        match self.mode {
            Some(m) => self.call(Tag::Mode, "session/set_mode", json!({"sessionId":self.session,"modeId":m})),
            None => self.send_waiting(),
        }
    }
    fn send_waiting(&mut self) -> Result<(), String> {
        let Some(mut blocks) = self.waiting.take() else { return Ok(()) };
        let intro = std::mem::take(&mut self.intro);
        if !intro.is_empty() {
            // After the message, as the agent names the chat by what comes first.
            blocks.push(json!({"type":"text","text":format!("\n\n<workspace_instructions>\n{intro}\n</workspace_instructions>")}));
        }
        self.call(Tag::Prompt, "session/prompt", json!({"sessionId":self.session,"prompt":blocks}))?;
        (self.started)();
        Ok(())
    }
}

pub struct Acp {
    child: Child,
    link: Arc<Mutex<Link>>,
    agent: Agent,
}
impl Drop for Acp {
    fn drop(&mut self) {
        util::kill_tree(&mut self.child);
    }
}

fn base(a: Agent, exe: &Path) -> Command {
    let mut c = util::command(exe);
    if a.connection() { util::hidden(&mut c); } else { util::quiet(&mut c); }
    if a == Agent::Grok {
        // Overlay for this process only; the user's own config is left alone.
        let n = crate::engine::MAX_SUBAGENTS;
        c.env("GROK_CONFIG", json!({"subagents":{"max_concurrent":n,"max_depth":1}}).to_string());
        c.env("GROK_DISABLE_AUTOUPDATER", "1");
    } else {
        // Signing in is started from Settings, never by a chat.
        c.env("NO_OPEN_BROWSER", "1");
    }
    c
}
fn hello(a: Agent) -> Value {
    json!({
        "protocolVersion": 1,
        "clientCapabilities": {"fs":{"readTextFile":false,"writeTextFile":false},"terminal":false,"_meta":{"parameterizedModelPicker":a == Agent::Cursor}},
        "clientInfo": {"name":"tandem","title":"Tandem","version":env!("CARGO_PKG_VERSION")},
        "_meta": {"clientIdentifier":"tandem"}
    })
}
/// Where Cursor keeps its settings for one chat.
pub fn cursor_home(chat: &str) -> std::path::PathBuf {
    util::data_dir().join("cursor").join(chat)
}
/// Cursor saves the model in use as its new default. A copy of its settings for each chat leaves
/// the user's own alone, and lets two chats use different models.
fn copy_cursor_settings(home: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(home)?;
    let own = std::env::var_os("CURSOR_CONFIG_DIR").map(std::path::PathBuf::from).or_else(|| dirs::home_dir().map(|h| h.join(".cursor")));
    match own.map(|d| d.join("cli-config.json")).filter(|p| p.is_file()) {
        Some(p) => std::fs::copy(p, home.join("cli-config.json")).map(|_| ()),
        None => Ok(()),
    }
}
/// Command line for one chat.
pub fn chat_args(a: Agent, cfg: &AgentCfg) -> Vec<String> {
    let mut v: Vec<String> = vec![];
    let model = Some(cfg.model.clone()).filter(|m| valid_model(m));
    match a {
        Agent::Grok => {
            v.extend(["agent".into(), "--no-leader".into()]);
            if let Some(m) = model {
                v.extend(["-m".into(), m]);
            }
            if !cfg.effort.is_empty() && cfg.effort.chars().all(|c| c.is_ascii_alphanumeric()) {
                v.extend(["--reasoning-effort".into(), cfg.effort.clone()]);
            }
            v.push("stdio".into());
        }
        Agent::Copilot => v.extend(["--acp".into(), "--stdio".into()]),
        Agent::GeminiCli => {
            v.push("--acp".into());
            if let Some(m) = model {
                v.extend(["-m".into(), m]);
            }
            let mode = match cfg.perm.as_str() {
                "plan" | "talk" => "plan",
                "auto" => "auto_edit",
                "full" => "yolo",
                _ => "default",
            };
            v.extend(["--approval-mode".into(), mode.into()]);
        }
        Agent::Vibe | Agent::CustomAcp => {}
        // Never ask: every tool request is approved without a prompt.
        Agent::Antigravity => {
            v.push("acp".into());
            if cfg.perm == "full" {
                v.push("--dangerously-skip-permissions".into());
            }
        }
        a if a.connection() => v.push("acp".into()),
        _ => {
            if let Some(m) = model {
                v.extend(["--model".into(), m]);
            }
            match cfg.perm.as_str() {
                "auto" => v.push("--auto-review".into()),
                "full" => v.push("--force".into()),
                _ => {}
            }
            v.push("acp".into());
        }
    }
    v
}
/// The mode a message must run in. Cursor remembers the last one, so it is always spelled out.
fn mode(a: Agent, perm: &str) -> Option<&'static str> {
    match (a, perm) {
        (_, "plan") => Some("plan"),
        (Agent::Cursor, "read" | "talk") => Some("ask"),
        // Antigravity remembers the mode too.
        (Agent::Antigravity, "edits") => Some("accept-edits"),
        (Agent::Antigravity, "auto" | "full") => Some("auto"),
        (Agent::Antigravity, _) => Some("default"),
        // Kimi's "yolo" still asks about sensitive actions; its "auto" never asks.
        (Agent::Kimi, "auto") => Some("yolo"),
        (Agent::Kimi, "full") => Some("auto"),
        (Agent::Kimi, _) => Some("default"),
        (Agent::Cursor, _) => Some("agent"),
        _ => None,
    }
}

impl Acp {
    pub fn spawn(sp: Spawn, chat: &str, run: u64, tx: Sender<Msg>) -> Result<Self, String> {
        let a = sp.agent;
        let mut c = base(a, sp.exe);
        if !matches!(sp.cfg.perm.as_str(), "talk" | "plan") { crate::timelapse::configure(&mut c, chat); }
        c.args(chat_args(a, sp.cfg)).current_dir(sp.cwd);
        if a == Agent::GeminiCli && sp.cfg.perm == "talk" {
            let p = util::data_dir().join(format!("gemini-talk-{}.md", chat.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>()));
            std::fs::write(&p, &sp.system).map_err(|e| e.to_string())?;
            c.env("GEMINI_SYSTEM_MD", p);
        }
        if a == Agent::CustomAcp { c.args(sp.args.lines().map(str::trim).filter(|s| !s.is_empty())); }
        if a == Agent::Cursor {
            let home = cursor_home(chat);
            copy_cursor_settings(&home).map_err(|e| format!("Could not prepare Cursor's settings: {e}"))?;
            c.env("CURSOR_CONFIG_DIR", home);
        }
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = c.spawn().map_err(|e| format!("Could not start {}: {e}", a.program()))?;
        util::adopt(&child);
        let mut servers: Vec<Value> = sp
            .mcp
            .iter()
            .map(|m| {
                let env: Vec<Value> = m["env"].as_object().into_iter().flatten().map(|(k, v)| json!({"name":k,"value":v})).collect();
                json!({"name":"tandem","command":m["command"],"args":m["args"],"env":env})
            })
            .collect();
        if crate::mcp_share::on() && sp.cfg.perm != "talk" {
            servers.extend(crate::mcp_share::servers().iter().filter_map(|(n, c)| crate::mcp_share::to_acp(n, c)));
        }
        let mut open = json!({"cwd":sp.cwd,"mcpServers":servers});
        if a == Agent::Grok {
            open["_meta"] = json!({"rules":sp.system,"yoloMode":sp.cfg.perm == "full","autoMode":sp.cfg.perm == "auto","clientIdentifier":"tandem"});
            if sp.cfg.perm == "talk" {
                open["_meta"]["systemPromptOverride"] = json!(sp.system);
            }
        }
        let mut link = Link {
            stdin: child.stdin.take().unwrap(),
            next: 0,
            pending: HashMap::new(),
            session: String::new(),
            waiting: None,
            selected_model: if a.connection() { sp.cfg.model.clone() } else { String::new() },
            configuring: true,
            startup_error: None,
            intro: if a == Agent::Grok { String::new() } else { sp.system },
            open,
            resume: sp.resume.unwrap_or("").into(),
            mode: mode(a, &sp.cfg.perm),
            effort: if a == Agent::Cursor { sp.cfg.effort.clone() } else { String::new() },
            started: {
                let (tx, session) = (tx.clone(), chat.to_string());
                Box::new(move || {
                    let _ = tx.send(Msg::Agent { session: session.clone(), agent: a, run, ev: Ev::TurnStarted(String::new()) });
                })
            },
        };
        link.call(Tag::Init, "initialize", hello(a))?;
        let link = Arc::new(Mutex::new(link));
        let err: Arc<Mutex<String>> = Default::default();
        let (out, e, e2) = (child.stdout.take().unwrap(), child.stderr.take().unwrap(), err.clone());
        std::thread::spawn(move || {
            for l in BufReader::new(e).split(b'\n').map_while(Result::ok) {
                let mut t = e2.lock().unwrap();
                t.push_str(&String::from_utf8_lossy(&l));
                t.push('\n');
                let cut = t.len().saturating_sub(4000);
                let cut = (cut..=t.len()).find(|n| t.is_char_boundary(*n)).unwrap_or(0);
                t.drain(..cut);
            }
        });
        let (l2, chat, cwd) = (link.clone(), chat.to_string(), sp.cwd.to_string());
        std::thread::spawn(move || {
            let send = |ev: Ev| tx.send(Msg::Agent { session: chat.clone(), agent: a, run, ev }).is_ok();
            let mut p = Parser::new(a, cwd);
            for line in BufReader::new(out).split(b'\n') {
                let Ok(line) = line else { break };
                let Ok(v) = serde_json::from_slice::<Value>(&line) else { continue };
                #[cfg(feature = "harness")]
                if let Some(p) = std::env::var_os("TANDEM_TRACE")
                    && let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(p)
                {
                    let _ = writeln!(f, "{v}");
                }
                let mut evs = vec![];
                if a.connection() && v["result"].get("sessionId").is_some() {
                    let rows = connection_models(&v["result"]);
                    if !rows.is_empty() { let _ = tx.send(Msg::Global(Global::Models(a, rows))); }
                }
                handle(&l2, &mut p, &v, &mut evs);
                for ev in evs {
                    if !send(ev) {
                        return;
                    }
                }
            }
            let t = err.lock().unwrap().trim().to_string();
            send(Ev::Exited((!t.is_empty()).then_some(t)));
        });
        Ok(Self { child, link, agent: a })
    }

    pub fn prompt(&mut self, text: &str, images: &[String]) -> Result<(), String> {
        let mut blocks = vec![json!({"type":"text","text":text})];
        blocks.extend(crate::attachments::blocks(images, crate::attachments::Format::Acp)?);
        let mut l = self.link.lock().unwrap();
        if let Some(error) = &l.startup_error { return Err(error.clone()); }
        l.waiting = Some(blocks);
        // Otherwise it goes out when the session opens.
        if l.session.is_empty() || l.configuring { Ok(()) } else { l.begin() }
    }
    /// Add a message to the running turn. Only Grok can take one.
    pub fn steer(&mut self, text: &str) -> bool {
        let mut l = self.link.lock().unwrap();
        if self.agent != Agent::Grok || l.session.is_empty() {
            return false;
        }
        let p = json!({"sessionId":l.session,"text":text,"interjectionId":uuid::Uuid::new_v4().to_string()});
        l.call(Tag::Steer(text.into()), "_x.ai/interject", p).is_ok()
    }
    /// False when there is no session yet to stop.
    pub fn cancel(&mut self) -> bool {
        let mut l = self.link.lock().unwrap();
        if l.session.is_empty() || l.waiting.is_some() {
            return false;
        }
        let p = json!({"sessionId":l.session,"_meta":{"cancelSubagents":true}});
        l.notify("session/cancel", p);
        true
    }
    /// Tighten or loosen a running Grok session. Cursor applies it from the next message.
    pub fn set_perm(&mut self, perm: &str) {
        if self.agent == Agent::Grok {
            let p = json!({"clientIdentifier":"tandem","yoloMode":perm == "full","autoMode":perm == "auto"});
            self.link.lock().unwrap().notify("_x.ai/yolo_mode_changed", p);
        }
    }
    /// What the chat is called in the agent's own list.
    pub fn name(&mut self, title: &str) {
        let mut l = self.link.lock().unwrap();
        if self.agent == Agent::Grok && !l.session.is_empty() {
            let p = json!({"sessionId":l.session,"title":title});
            let _ = l.call(Tag::Quiet, "_x.ai/session/rename", p);
        }
    }
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
    pub fn answer(&mut self, p: &Approval, d: &Decision) {
        let r = reply(p, d);
        let _ = self.link.lock().unwrap().write(&json!({"jsonrpc":"2.0","id":p.req,"result":r}));
    }
}

fn reply(p: &Approval, d: &Decision) -> Value {
    let yes = !matches!(d, Decision::Deny);
    match p.method.trim_start_matches('_') {
        "x.ai/ask_user_question" => {
            let Decision::Answers(qs) = d else { return json!({"outcome":"cancelled"}) };
            let (mut answers, mut notes) = (serde_json::Map::new(), serde_json::Map::new());
            for q in qs {
                let mut l: Vec<String> = q.picked.iter().filter_map(|i| q.options.get(*i)).map(|o| o.0.clone()).collect();
                if !q.other.trim().is_empty() {
                    l.push("Other".into());
                    notes.insert(q.id.clone(), json!({"notes":q.other.trim()}));
                }
                answers.insert(q.id.clone(), json!(l));
            }
            json!({"outcome":"accepted","answers":answers,"annotations":notes})
        }
        "x.ai/exit_plan_mode" => json!({"outcome": if yes { "approved" } else { "cancelled" }}),
        "cursor/ask_question" => {
            let Decision::Answers(qs) = d else { return json!({"outcome":{"outcome":"skipped"}}) };
            let raw = p.raw["questions"].as_array().cloned().unwrap_or_default();
            let answers: Vec<Value> = qs
                .iter()
                .map(|q| {
                    let opts = raw.iter().find(|r| s(r, "id") == q.id).and_then(|r| r["options"].as_array()).cloned().unwrap_or_default();
                    let ids: Vec<&str> = q.picked.iter().filter_map(|i| opts.get(*i)).map(|o| s(o, "id")).collect();
                    json!({"questionId":q.id,"selectedOptionIds":ids})
                })
                .collect();
            // It only takes listed options, so anything typed goes along as the reason.
            let typed: Vec<String> = qs.iter().filter(|q| !q.other.trim().is_empty()).map(|q| format!("{}: {}", q.text, answer_labels(q).join(", "))).collect();
            if typed.is_empty() { json!({"outcome":{"outcome":"answered","answers":answers}}) } else { json!({"outcome":{"outcome":"skipped","reason":typed.join("\n")}}) }
        }
        "cursor/create_plan" => {
            if yes { json!({"outcome":{"outcome":"accepted"}}) } else { json!({"outcome":{"outcome":"rejected"}}) }
        }
        _ => {
            // A question asked as a permission: its options are the answers.
            if let Decision::Answers(qs) = d
                && let Some(o) = qs.first().and_then(|q| q.picked.first()).and_then(|n| p.raw["options"].get(*n))
            {
                return json!({"outcome":{"outcome":"selected","optionId":o["optionId"]}});
            }
            pick(&p.raw["options"], if yes { "allow_once" } else { "reject_once" })
        }
    }
}
/// The option of one kind. Never a lasting one: those are saved in the agent's own config.
fn pick(options: &Value, kind: &str) -> Value {
    match options.as_array().into_iter().flatten().find(|o| s(o, "kind") == kind) {
        Some(o) => json!({"outcome":{"outcome":"selected","optionId":o["optionId"]}}),
        None => json!({"outcome":{"outcome":"cancelled"}}),
    }
}

/// Messages to the other agents need no approval: whoever acts on one does so with their own permissions.
fn is_peer(call: &Value) -> bool {
    // Only a tool call can be one, whatever a command or a file says about itself.
    if !matches!(s(call, "kind"), "" | "other") {
        return false;
    }
    let i = &call["rawInput"];
    let first = |ks: &[&str]| ks.iter().find_map(|k| i[*k].as_str()).unwrap_or("").to_string();
    let tool = first(&["tool_name", "toolName", "name"]);
    let server = first(&["server_name", "serverName", "server", "providerIdentifier"]);
    PEER_TOOLS.iter().any(|t| tool == format!("tandem__{t}") || tool == format!("mcp__tandem__{t}") || (server == "tandem" && tool == *t))
}

fn handle(link: &Arc<Mutex<Link>>, p: &mut Parser, v: &Value, out: &mut Vec<Ev>) {
    let id = &v["id"];
    if let Some(m) = v["method"].as_str() {
        let pr = &v["params"];
        if id.is_null() {
            // Until a session is open nothing matches, which also drops the past replayed while one reopens.
            let session = link.lock().unwrap().session.clone();
            p.notification(m, pr, &session, out);
            return;
        }
        if m == "session/request_permission" && is_peer(&p.full(&pr["toolCall"])) {
            let r = pick(&pr["options"], "allow_once");
            let _ = link.lock().unwrap().write(&json!({"jsonrpc":"2.0","id":id,"result":r}));
            return;
        }
        match p.request(m, id, pr) {
            Some(a) => {
                p.flush(out);
                out.push(Ev::Approval(Box::new(a)));
            }
            None => {
                let _ = link.lock().unwrap().write(&json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Method not found"}}));
            }
        }
        return;
    }
    let Some(n) = id.as_u64() else { return };
    let mut l = link.lock().unwrap();
    let Some(tag) = l.pending.remove(&n) else { return };
    let r = &v["result"];
    let err = v.get("error").map(|e| {
        let (m, d) = (s(e, "message"), e["data"].as_str().or(e["data"]["message"].as_str()).unwrap_or(""));
        if d.is_empty() || d == m { m.to_string() } else { format!("{m}: {d}") }
    });
    let agent = p.agent;
    let fail = |out: &mut Vec<Ev>, e: String| out.push(Ev::TurnDone { error: Some(friendly(agent, &e)) });
    let sent = match (tag, err) {
        (Tag::Init, None) => {
            p.ctx_max = r["_meta"]["modelState"]["availableModels"][0]["_meta"]["totalContextTokens"].as_u64().unwrap_or(0);
            p.contexts = contexts(&r["_meta"]["modelState"]);
            match (p.agent, sign_in(r)) {
                (Agent::Grok, Err(e)) => {
                    fail(out, e);
                    Ok(())
                }
                (Agent::Grok, Ok(m)) => l.call(Tag::Auth, "authenticate", json!({"methodId":m,"_meta":{"headless":true}})),
                // Only the Google account sign-in: its other ways are API keys, billed apart from the plan.
                (Agent::GeminiCli, _) if !gemini_signed_in() => {
                    fail(out, "Gemini CLI is not signed in with Google. Sign in under Settings › Accounts.".into());
                    Ok(())
                }
                (Agent::GeminiCli, _) => l.call(Tag::Auth, "authenticate", json!({"methodId":"oauth-personal"})),
                _ => l.start_session(),
            }
        }
        (Tag::Auth, None) => l.start_session(),
        (Tag::Open { load }, None) => {
            l.session = if load { l.resume.clone() } else { s(r, "sessionId").into() };
            let model_option = r["configOptions"].as_array().into_iter().flatten().find(|o| o["category"] == "model" || o["id"] == "model");
            let model = model_option.and_then(|o| o["currentValue"].as_str()).unwrap_or(s(&r["models"], "currentModelId")).to_string();
            p.model(&model, out);
            out.push(Ev::Ready { resume: l.session.clone(), model, perm: None });
            let effort = std::mem::take(&mut l.effort);
            let option = effort_option(&r["configOptions"]).filter(|_| !effort.is_empty());
            let set = match option {
                Some(o) => {
                    let p = json!({"sessionId":l.session,"configId":o["id"],"value":effort});
                    l.call(Tag::Effort, "session/set_config_option", p)
                }
                None => Ok(()),
            };
            let want = l.selected_model.clone();
            if !want.is_empty() && want != model_option.and_then(|o| o["currentValue"].as_str()).unwrap_or(s(&r["models"], "currentModelId")) {
                let id = l.session.clone();
                if let Some(opt) = model_option {
                    l.call(Tag::Model(want.clone()), "session/set_config_option", json!({"sessionId":id,"configId":opt["id"],"value":want}))
                } else {
                    l.call(Tag::Model(want.clone()), "session/set_model", json!({"sessionId":id,"modelId":want}))
                }
            } else {
                l.configuring = false;
                set.and_then(|_| l.begin())
            }
        }
        // It is gone, or cannot be read: the engine starts a new one and replays the chat.
        (Tag::Open { load: true }, Some(e)) if !e.to_lowercase().contains("auth") => {
            out.push(Ev::Exited(Some(format!("No conversation found ({e})"))));
            Ok(())
        }
        (Tag::Model(name), None) => {
            l.configuring = false;
            p.model(&name, out);
            l.begin()
        }
        (Tag::Model(name), Some(e)) => {
            l.waiting = None;
            let error = format!("Could not select {name}: {e}");
            l.startup_error = Some(error.clone());
            fail(out, error);
            Ok(())
        }
        (Tag::Mode, None) => l.send_waiting(),
        // Reading and planning only must not turn into more than that.
        (Tag::Mode, Some(e)) => {
            l.waiting = None;
            fail(out, format!("The permission could not be set, so nothing was sent: {e}"));
            Ok(())
        }
        (Tag::Prompt, None) => {
            p.flush(out);
            p.spent(r, out);
            let why = s(r, "stopReason");
            let error = match why {
                "refusal" => Some(format!("{} declined to continue.", p.agent.name())),
                "max_tokens" => Some("The reply reached the length limit.".into()),
                "max_turn_requests" => Some("The turn reached its step limit.".into()),
                _ => None,
            };
            out.push(Ev::TurnDone { error });
            Ok(())
        }
        (Tag::Prompt, Some(e)) => {
            p.flush(out);
            fail(out, e);
            Ok(())
        }
        (Tag::Effort, Some(e)) => {
            out.push(Ev::Notice(format!("The effort could not be set: {e}"), true));
            Ok(())
        }
        (Tag::Steer(t), None) => {
            out.push(Ev::Read(t));
            Ok(())
        }
        (Tag::Steer(t), Some(_)) => {
            out.push(Ev::Unread(t));
            Ok(())
        }
        (Tag::Init | Tag::Auth | Tag::Open { .. }, Some(e)) => {
            l.startup_error = Some(e.clone());
            fail(out, e);
            Ok(())
        }
        _ => Ok(()),
    };
    if let Err(e) = sent {
        fail(out, e);
    }
}

/// Gemini CLI keeps its Google sign-in here once the user has signed in.
pub fn gemini_signed_in() -> bool {
    dirs::home_dir().is_some_and(|h| h.join(".gemini").join("oauth_creds.json").is_file())
}

/// How this Grok is signed in, as the method to use. Only a subscription will do.
fn sign_in(init: &Value) -> Result<String, String> {
    match init["_meta"]["defaultAuthMethodId"].as_str() {
        None => Err("Grok is not signed in. Sign in under Settings › Accounts.".into()),
        Some(m) if m.contains("api_key") => Err("Grok is using an API key, not your subscription. Sign in under Settings › Accounts.".into()),
        Some(m) => Ok(m.into()),
    }
}
fn friendly(a: Agent, e: &str) -> String {
    let l = e.to_lowercase();
    if l.contains("authentication required") || l.contains("not logged in") || l.contains("unauthenticated") {
        return format!("{} is not signed in. Sign in under Settings › Accounts.", a.name());
    }
    util::clip(e, 600)
}
fn contexts(state: &Value) -> HashMap<String, u64> {
    state["availableModels"].as_array().into_iter().flatten().filter_map(|m| Some((s(m, "modelId").to_string(), m["_meta"]["totalContextTokens"].as_u64()?))).collect()
}

#[derive(Default, Clone)]
struct Call {
    /// Everything said about it so far.
    raw: Value,
    name: String,
    title: String,
    input: String,
    output: String,
    diffs: Vec<FileDiff>,
    ended: bool,
}

struct Parser {
    agent: Agent,
    cwd: String,
    /// Call ids can repeat from one process to the next.
    tag: String,
    seq: u64,
    text: String,
    thinking: bool,
    calls: HashMap<String, Call>,
    contexts: HashMap<String, u64>,
    ctx_max: u64,
    ctx: u64,
}

impl Parser {
    fn new(agent: Agent, cwd: String) -> Self {
        Self { agent, cwd, tag: util::clip(&uuid::Uuid::new_v4().simple().to_string(), 9), seq: 0, text: String::new(), thinking: false, calls: HashMap::new(), contexts: HashMap::new(), ctx_max: 0, ctx: 0 }
    }
    fn id(&self) -> String {
        format!("a{}", self.seq)
    }
    /// The running piece of text or thinking is complete.
    fn flush(&mut self, out: &mut Vec<Ev>) {
        if !self.text.is_empty() {
            out.push(Ev::TextDone { id: self.id(), text: std::mem::take(&mut self.text) });
            self.seq += 1;
        } else if self.thinking {
            self.seq += 1;
        }
        self.thinking = false;
    }
    fn model(&mut self, m: &str, out: &mut Vec<Ev>) {
        if let Some(n) = self.contexts.get(m) {
            self.ctx_max = *n;
        }
        if !m.is_empty() {
            out.push(Ev::Served(m.into()));
        }
    }

    fn notification(&mut self, m: &str, p: &Value, session: &str, out: &mut Vec<Ev>) {
        let m = m.trim_start_matches('_');
        let u = &p["update"];
        match m {
            // Subagents report under a session of their own; the main one says what they did.
            "session/update" if !session.is_empty() && s(p, "sessionId") == session && p["_meta"]["isReplay"] != true => {
                self.update(u, out);
                if let Some(n) = p["_meta"]["totalTokens"].as_u64().filter(|n| *n > 0 && *n != self.ctx) {
                    self.ctx = n;
                    out.push(Ev::Context { used: n, max: self.ctx_max });
                }
            }
            "x.ai/session/update" | "x.ai/session_notification" if s(p, "sessionId") == session => match s(u, "sessionUpdate") {
                "subagent_spawned" => {
                    out.push(Ev::Subagent(s(u, "subagent_id").into(), true));
                    if let Some(desc) = u["description"].as_str().or_else(||u["name"].as_str()) {
                        out.push(Ev::HelperLabel(s(u, "subagent_id").into(),util::one_line(desc,90)));
                    }
                }
                "subagent_finished" => out.push(Ev::Subagent(s(u, "subagent_id").into(), false)),
                "served_model" | "model_changed" | "model_auto_switched" => {
                    let id = ["model", "model_id", "new_model_id"].iter().find_map(|k| u[*k].as_str()).unwrap_or("").to_string();
                    self.model(&id, out);
                }
                "retry_state" if s(u, "type") == "retrying" => out.push(Ev::Notice(format!("{} is retrying", self.agent.name()), false)),
                _ => {}
            },
            "cursor/update_todos" => {
                let l = p["todos"].as_array().into_iter().flatten().map(|t| (s(t, "content").into(), s(t, "status").into())).collect();
                out.push(Ev::Todos(l));
            }
            _ => {}
        }
    }

    fn update(&mut self, u: &Value, out: &mut Vec<Ev>) {
        let chunk = u["content"]["text"].as_str().unwrap_or("");
        match s(u, "sessionUpdate") {
            "agent_message_chunk" if !chunk.is_empty() => {
                if self.thinking {
                    self.flush(out);
                }
                self.text.push_str(chunk);
                out.push(Ev::TextDelta { id: self.id(), text: chunk.into() });
            }
            "agent_thought_chunk" if !chunk.is_empty() => {
                if !self.text.is_empty() {
                    self.flush(out);
                }
                self.thinking = true;
                out.push(Ev::ThinkDelta { id: self.id(), text: chunk.into() });
            }
            "tool_call" | "tool_call_update" => {
                self.flush(out);
                self.call(u, out);
            }
            "plan" => {
                let l = u["entries"].as_array().into_iter().flatten().map(|t| (s(t, "content").into(), s(t, "status").into())).collect();
                out.push(Ev::Todos(l));
            }
            "usage_update" => {
                let n = |k: &str| u[k].as_u64().unwrap_or(0);
                out.push(Ev::Context { used: n("used"), max: n("size") });
            }
            _ => {}
        }
    }

    /// A call with what was said about it earlier: updates and approvals carry only part.
    fn full(&self, u: &Value) -> Value {
        let mut v = self.calls.get(s(u, "toolCallId")).map(|c| c.raw.clone()).filter(Value::is_object).unwrap_or_else(|| json!({}));
        for k in ["kind", "title", "rawInput", "locations"] {
            let x = &u[k];
            let empty = x.is_null() || x.as_object().is_some_and(|o| o.is_empty()) || x.as_array().is_some_and(|a| a.is_empty());
            // What kind of call it is was settled when it started.
            if !empty && (k != "kind" || v[k].is_null()) {
                v[k] = x.clone();
            }
        }
        v
    }
    fn call(&mut self, u: &Value, out: &mut Vec<Ev>) {
        let id = s(u, "toolCallId").to_string();
        if id.is_empty() {
            return;
        }
        let new = !self.calls.contains_key(&id);
        let mut c = self.calls.get(&id).cloned().unwrap_or_default();
        if c.ended {
            return;
        }
        let before = (c.name.clone(), c.title.clone(), c.input.clone());
        c.raw = self.full(u);
        let (name, title, input) = describe(&c.raw, &self.cwd);
        if !name.is_empty() && (c.name.is_empty() || name != "Tool") {
            c.name = name;
        }
        if !title.is_empty() {
            c.title = title;
        }
        if !input.is_empty() {
            c.input = input;
        }
        for x in u["content"].as_array().into_iter().flatten() {
            match s(x, "type") {
                "diff" => {
                    let d = diff(x, &self.cwd);
                    c.diffs.retain(|o| o.path != d.path);
                    c.diffs.push(d);
                }
                "content" if x["content"]["text"].is_string() => c.output = util::clip(s(&x["content"], "text"), 60_000),
                _ => {}
            }
        }
        if let Some(t) = raw_output(&u["rawOutput"]).filter(|_| c.output.is_empty()) {
            c.output = t;
        }
        if c.name.is_empty() {
            c.name = "Tool".into();
        }
        if new || before != (c.name.clone(), c.title.clone(), c.input.clone()) {
            out.push(Ev::ToolStart { id: format!("{}{id}", self.tag), name: c.name.clone(), title: c.title.clone(), input: c.input.clone() });
        }
        // Cursor reports a refused call as a finished one.
        let st = if u["rawOutput"]["permissionDenied"] == true { "failed" } else { s(u, "status") };
        if matches!(st, "completed" | "failed") {
            c.ended = true;
            out.push(Ev::ToolEnd { id: format!("{}{id}", self.tag), output: c.output.clone(), ok: st == "completed", diffs: c.diffs.clone() });
        }
        self.calls.insert(id, c);
    }

    fn request(&self, m: &str, id: &Value, p: &Value) -> Option<Approval> {
        let mut a = Approval { agent: self.agent, req: id.clone(), method: m.into(), title: String::new(), detail: String::new(), raw: p.clone(), questions: vec![] };
        let question = |id: &str, text: &str, opts: Vec<(String, String)>, multi: bool| Question { id: id.into(), text: text.into(), options: opts, multi, picked: vec![], other: String::new() };
        match m.trim_start_matches('_') {
            "session/request_permission" => {
                let c = &p["toolCall"];
                let whole = self.full(c);
                let opts = p["options"].as_array().cloned().unwrap_or_default();
                // Cursor can ask a question this way: several answers rather than allow and reject.
                if opts.iter().filter(|o| s(o, "kind") == "allow_once").count() > 1 {
                    let text = c["content"][0]["content"]["text"].as_str().unwrap_or(s(c, "title"));
                    a.questions = vec![question("q", text, opts.iter().filter(|o| s(o, "kind") == "allow_once").map(|o| (s(o, "name").into(), String::new())).collect(), false)];
                    a.title = text.into();
                    return Some(a);
                }
                let (name, title, input) = describe(&whole, &self.cwd);
                let name = if name.is_empty() || name == "Tool" { "Use a tool:".to_string() } else { name };
                a.title = format!("{name} {title}").trim().to_string();
                a.detail = input;
                for x in c["content"].as_array().into_iter().flatten() {
                    match s(x, "type") {
                        "diff" => a.detail = diff(x, &self.cwd).diff,
                        "content" if a.detail.is_empty() => a.detail = s(&x["content"], "text").into(),
                        _ => {}
                    }
                }
                a.detail = util::clip(&a.detail, 8000);
            }
            "x.ai/ask_user_question" => {
                for q in p["questions"].as_array().into_iter().flatten() {
                    let opts = q["options"].as_array().into_iter().flatten().map(|o| (s(o, "label").into(), s(o, "description").into())).collect();
                    let multi = q["multiSelect"].as_bool().or(q["multi_select"].as_bool()).unwrap_or(false);
                    a.questions.push(question(s(q, "question"), s(q, "question"), opts, multi));
                }
                a.title = "Question".into();
            }
            "cursor/ask_question" => {
                for q in p["questions"].as_array().into_iter().flatten() {
                    let opts = q["options"].as_array().into_iter().flatten().map(|o| (s(o, "label").into(), String::new())).collect();
                    a.questions.push(question(s(q, "id"), s(q, "prompt"), opts, q["allowMultiple"].as_bool().unwrap_or(false)));
                }
                a.title = "Question".into();
            }
            "x.ai/exit_plan_mode" => {
                a.title = "Start on this plan".into();
                a.detail = s(p, "planContent").into();
            }
            "cursor/create_plan" => {
                a.title = "Start on this plan".into();
                a.detail = s(p, "plan").into();
            }
            _ => return None,
        }
        (a.questions.iter().all(|q| !q.options.is_empty()) || a.questions.is_empty()).then_some(a)
    }

    fn spent(&mut self, r: &Value, out: &mut Vec<Ev>) {
        let m = &r["_meta"];
        let u = if m["usage"].is_object() { &m["usage"] } else { &r["usage"] };
        let n = |ks: &[&str]| ks.iter().find_map(|k| u[*k].as_u64()).unwrap_or(0);
        let (input, output) = (n(&["inputTokens", "input_tokens"]), n(&["outputTokens", "output_tokens"]));
        if input + output > 0 {
            let model = u["modelUsage"].as_object().and_then(|o| o.keys().next().cloned()).unwrap_or_default();
            out.push(Ev::Spent { model, input, cached: n(&["cachedReadTokens", "cacheReadInputTokens", "cached_read_tokens"]), output });
        }
        if let Some(t) = m["totalTokens"].as_u64().filter(|t| *t > 0) {
            out.push(Ev::Context { used: t, max: self.ctx_max });
        }
        self.calls.clear();
    }
}

/// What a tool call is, in the words the chat uses: name, title, input.
fn describe(u: &Value, cwd: &str) -> (String, String, String) {
    let i = &u["rawInput"];
    let title = s(u, "title").trim().trim_matches('`').to_string();
    let tool = ["tool_name", "toolName"].iter().find_map(|k| i[*k].as_str()).unwrap_or("");
    // A tool from an MCP server, by its full name or by server and name.
    let full = tool.trim_start_matches("mcp__").split_once("__");
    if let Some((server, t)) = full.or_else(|| i["providerIdentifier"].as_str().filter(|_| !tool.is_empty()).map(|p| (p, tool))) {
        let args = ["tool_input", "arguments", "args"].iter().map(|k| &i[*k]).find(|v| v.is_object()).unwrap_or(i);
        let first = args["message"].as_str().or_else(|| args.as_object().and_then(|o| o.values().find_map(|v| v.as_str()))).unwrap_or("").to_string();
        return (format!("{server} · {}", t.replace('_', " ")), first, util::clip(&serde_json::to_string_pretty(args).unwrap_or_default(), 8000));
    }
    let path = u["locations"][0]["path"].as_str().or_else(|| ["path", "file_path", "filePath", "target_file"].iter().find_map(|k| i[*k].as_str())).map(|p| util::rel(p, cwd));
    let get = |ks: &[&str]| ks.iter().find_map(|k| i[*k].as_str()).map(str::to_string);
    let pretty = || if i.is_object() && i.as_object().is_some_and(|o| !o.is_empty()) { util::clip(&serde_json::to_string_pretty(i).unwrap_or_default(), 8000) } else { String::new() };
    match s(u, "kind") {
        "execute" => {
            let c = get(&["command", "cmd"]).unwrap_or(title);
            ("Run".into(), util::one_line(&c, 300), c)
        }
        "read" => ("Read".into(), path.unwrap_or(title), String::new()),
        "edit" => ("Edit".into(), path.unwrap_or(title), String::new()),
        "delete" => ("Delete".into(), path.unwrap_or(title), String::new()),
        "move" => ("Move".into(), path.unwrap_or(title), String::new()),
        "search" => ("Search".into(), get(&["pattern", "query", "glob_pattern", "globPattern"]).unwrap_or(title), String::new()),
        "fetch" => {
            let q = get(&["query", "search_term", "searchTerm"]);
            (if q.is_some() { "Search web" } else { "Fetch" }.into(), q.or_else(|| get(&["url"])).unwrap_or(title), String::new())
        }
        "" => (String::new(), title, pretty()),
        _ if i["subagent_type"].is_string() || i["subagentType"].is_string() => ("Subagent".into(), get(&["description"]).unwrap_or(title), get(&["prompt"]).unwrap_or_default()),
        _ => ("Tool".into(), title, pretty()),
    }
}

fn raw_output(v: &Value) -> Option<String> {
    let t = match v {
        Value::Null => return None,
        Value::String(t) => t.clone(),
        _ => ["output", "stdout", "content", "text", "error", "message"].iter().find_map(|k| v[*k].as_str()).map(str::to_string).unwrap_or_else(|| serde_json::to_string_pretty(v).unwrap_or_default()),
    };
    (!t.trim().is_empty()).then(|| util::clip(&t, 60_000))
}

fn diff(x: &Value, cwd: &str) -> FileDiff {
    let (mut old, mut new) = (x["oldText"].as_str(), s(x, "newText"));
    // Cursor can leave the header lines of a patch in both.
    if let Some(o) = old.filter(|o| o.starts_with("-- ") && new.starts_with("++ ")) {
        let (head, body) = o.split_once('\n').unwrap_or((o, ""));
        old = (!head.ends_with("/dev/null")).then_some(body);
        new = new.split_once('\n').map_or("", |x| x.1);
    }
    let d = similar::TextDiff::from_lines(old.unwrap_or(""), new);
    let mut body = d.unified_diff().context_radius(3).missing_newline_hint(false).to_string();
    if !body.is_empty() && !body.ends_with('\n') {
        body.push('\n');
    }
    FileDiff { path: util::rel(s(x, "path"), cwd), kind: if old.is_none() { "add" } else { "update" }.into(), diff: body }
}

// ---- account ----

/// Find out who is signed in, the models and the limits, then stop. Sends nothing to a model.
pub fn probe(a: Agent, exe: &Path, tx: &Sender<Msg>) {
    let g = |x| {
        let _ = tx.send(Msg::Global(x));
    };
    let fail = |e: &str| g(Global::Account(a, AccountInfo { error: e.into(), ..Default::default() }));
    if a == Agent::Antigravity {
        // Listing the models needs the Google sign-in, so it answers both.
        let out = util::run_capture(exe, &["models"], None);
        let rows: Vec<ModelInfo> = out
            .as_deref()
            .unwrap_or("")
            .lines()
            .filter_map(|l| l.split_once('\t'))
            .filter(|(id, _)| valid_model(id.trim()))
            .map(|(id, name)| ModelInfo { id: id.trim().into(), alias: id.trim().into(), name: name.trim().into(), ..Default::default() })
            .collect();
        let ok = !rows.is_empty();
        if ok {
            g(Global::Default(a, rows[0].id.clone(), String::new()));
            g(Global::Models(a, rows));
        }
        return g(Global::Account(a, AccountInfo { plan: if ok { "Google account".into() } else { String::new() }, subscription: ok, signed_in: ok, error: if ok { String::new() } else { SIGNED_OUT.into() } }));
    }
    if a == Agent::GeminiCli {
        let ok = gemini_signed_in();
        return g(Global::Account(a, AccountInfo { plan: if ok { "Google account".into() } else { String::new() }, subscription: ok, signed_in: ok, error: if ok { String::new() } else { SIGNED_OUT.into() } }));
    }
    if a.connection() {
        if a.api_catalog() {
            let mut cmd = util::command(exe);
            util::hidden(&mut cmd).arg("models");
            cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
            if let Ok(child) = cmd.spawn()
                && let Ok(out) = util::wait_with_deadline_limited(child, Instant::now() + Duration::from_secs(20), Some(2_000_000))
                && out.status.success() {
                let rows = String::from_utf8_lossy(&out.stdout).lines().map(str::trim).filter(|m| m.contains('/') && valid_model(m))
                    .map(|m| ModelInfo { id: m.into(), name: m.into(), ..Default::default() }).collect();
                g(Global::Models(a, rows));
            }
        }
        return;
    }
    let mut plan = String::new();
    if a == Agent::Cursor {
        // Asking over the protocol would start a browser sign-in.
        let st: Value = util::run_capture(exe, &["status", "--format", "json"], None).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        if st["isAuthenticated"] != true {
            return fail(SIGNED_OUT);
        }
        // The plan only: the rest is personal.
        let ab: Value = util::run_capture(exe, &["about", "--format", "json"], None).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        plan = s(&ab, "subscriptionTier").into();
        g(Global::Default(a, s(&ab, "model").into(), String::new()));
    }
    let mut c = base(a, exe);
    c.args(if a == Agent::Grok { &["agent", "--no-leader", "stdio"][..] } else { &["acp"][..] }).current_dir(util::data_dir());
    c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = match c.spawn() {
        Ok(c) => c,
        Err(e) => return fail(&format!("Could not start {}: {e}", a.program())),
    };
    util::adopt(&child);
    let mut stdin = child.stdin.take().unwrap();
    let out = child.stdout.take().unwrap();
    let (vtx, vrx) = channel::<Value>();
    std::thread::spawn(move || {
        for l in BufReader::new(out.take(40_000_000)).split(b'\n').map_while(Result::ok) {
            if let Ok(v) = serde_json::from_slice(&l)
                && vtx.send(v).is_err()
            {
                break;
            }
        }
    });
    let mut ask = |id: u64, m: &str, p: Value| ask(&mut stdin, &vrx, id, m, p);
    let r = (|| -> Result<(), String> {
        let init = ask(1, "initialize", hello(a))?;
        if a == Agent::Cursor {
            let v = ask(2, "cursor/list_available_models", json!({})).or_else(|_| ask(3, "_cursor/list_available_models", json!({})))?;
            g(Global::Models(a, cursor_models(&v)));
            g(Global::Account(a, AccountInfo { plan: if plan.is_empty() { "Cursor".into() } else { plan.clone() }, subscription: true, signed_in: true, error: String::new() }));
            return Ok(());
        }
        g(Global::Models(a, grok_models(&init["_meta"]["modelState"])));
        g(Global::Default(a, s(&init["_meta"]["modelState"], "currentModelId").into(), String::new()));
        let m = match init["_meta"]["defaultAuthMethodId"].as_str() {
            None => return Err(SIGNED_OUT.into()),
            Some(m) => m,
        };
        if m.contains("api_key") {
            g(Global::Account(a, AccountInfo { plan: "API key".into(), subscription: false, signed_in: true, error: String::new() }));
            return Ok(());
        }
        ask(2, "authenticate", json!({"methodId":m,"_meta":{"headless":true}}))?;
        let b = ask(3, "_x.ai/billing", json!({})).unwrap_or_default();
        let b = if b["result"].is_object() { &b["result"] } else { &b };
        let tier = b["subscription_tier"].as_str().or(b["subscriptionTier"].as_str()).unwrap_or("");
        g(Global::Account(a, AccountInfo { plan: if tier.is_empty() { "Grok".into() } else { tier.into() }, subscription: true, signed_in: true, error: String::new() }));
        let l = grok_limits(b);
        if !l.is_empty() {
            g(Global::Limits(a, l));
        }
        Ok(())
    })();
    util::kill_tree(&mut child);
    if let Err(e) = r {
        fail(&util::clip(&e, 200));
    }
}
fn ask(stdin: &mut ChildStdin, rx: &Receiver<Value>, id: u64, m: &str, p: Value) -> Result<Value, String> {
    let until = Instant::now() + Duration::from_secs(30);
    writeln!(stdin, "{}", json!({"jsonrpc":"2.0","id":id,"method":m,"params":p})).and_then(|_| stdin.flush()).map_err(|e| e.to_string())?;
    loop {
        let left = until.checked_duration_since(Instant::now()).ok_or("It did not answer")?;
        let v = rx.recv_timeout(left).map_err(|_| "It did not answer".to_string())?;
        if v["id"].as_u64() == Some(id) && v.get("method").is_none() {
            return match v.get("error") {
                Some(e) => Err(s(e, "message").to_string()),
                None => Ok(v["result"].clone()),
            };
        }
    }
}

fn connection_models(result: &Value) -> Vec<ModelInfo> {
    fn collect(options: &Value, rows: &mut Vec<ModelInfo>) {
        for o in options.as_array().into_iter().flatten() {
            if o["options"].is_array() { collect(&o["options"], rows); }
            else if let Some(id) = o["value"].as_str().or(o["modelId"].as_str()) {
                rows.push(ModelInfo { id:id.into(), name:o["name"].as_str().unwrap_or(id).into(), desc:s(o, "description").into(), ..Default::default() });
            }
        }
    }
    let mut rows = vec![];
    let option = result["configOptions"].as_array().into_iter().flatten().find(|o| o["category"] == "model" || o["id"] == "model");
    if let Some(o) = option { collect(&o["options"], &mut rows); }
    if rows.is_empty() { collect(&result["models"]["availableModels"], &mut rows); }
    rows
}

fn grok_models(state: &Value) -> Vec<ModelInfo> {
    state["availableModels"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|m| ModelInfo {
            id: s(m, "modelId").into(),
            alias: s(m, "modelId").into(),
            name: s(m, "name").into(),
            desc: s(m, "description").into(),
            // Listed strongest first; everywhere else it is weakest first.
            efforts: m["_meta"]["reasoningEfforts"].as_array().into_iter().flatten().rev().map(|e| s(e, "id").into()).collect(),
        })
        .collect()
}
/// The option that sets effort. Some models also have a thinking switch, which is not a level.
fn effort_option(options: &Value) -> Option<&Value> {
    options.as_array()?.iter().find(|o| s(o, "category") == "thought_level" && s(o, "id") != "thinking")
}
fn cursor_models(v: &Value) -> Vec<ModelInfo> {
    v["models"]
        .as_array()
        .into_iter()
        .flatten()
        // "Auto", which is what Default means.
        .filter(|m| s(m, "value") != "default")
        .map(|m| {
            let e = effort_option(&m["configOptions"]);
            let efforts: Vec<String> = e.and_then(|e| e["options"].as_array()).into_iter().flatten().map(|o| s(o, "value").to_string()).collect();
            ModelInfo { id: s(m, "value").into(), alias: s(m, "value").into(), name: s(m, "name").into(), desc: String::new(), efforts }
        })
        .collect()
}
fn grok_limits(b: &Value) -> Vec<LimitWindow> {
    let c = &b["config"];
    let period = &c["currentPeriod"];
    let cents = |k: &str| c[k]["val"].as_f64();
    let used = c["creditUsagePercent"].as_f64().or_else(|| Some(cents("used")? / cents("monthlyLimit").filter(|m| *m > 0.0)? * 100.0));
    let Some(used) = used else { return vec![] };
    let kind = s(period, "type");
    let label = if kind.contains("WEEK") { "Weekly" } else { "Monthly" };
    let end = period["end"].as_str().or(c["billingPeriodEnd"].as_str()).and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map_or(0, |t| t.timestamp());
    vec![LimitWindow { label: label.into(), used: used as f32, resets: end }]
}

// ---- servers and skills ----

/// Configured servers. Environment and headers are never read out: they hold secrets.
pub fn mcp_rows(a: Agent, exe: &Path, cwd: &str) -> Vec<McpRow> {
    if a == Agent::Grok {
        let v: Value = util::run_capture(exe, &["mcp", "list", "--json"], None).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        return v
            .as_array()
            .into_iter()
            .flatten()
            .map(|m| {
                let src = s(m, "source");
                McpRow { agent: a, name: s(m, "name").into(), target: mcp_target(m), enabled: m["enabled"].as_bool().unwrap_or(true), status: src.into(), managed: false }
            })
            .collect();
    }
    let mut rows = vec![];
    let mut add = |p: std::path::PathBuf, managed: bool| {
        let v: Value = std::fs::read(p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        for (name, c) in v["mcpServers"].as_object().into_iter().flatten() {
            rows.push(McpRow { agent: a, name: name.clone(), target: mcp_target(c), enabled: true, status: if managed { "project file".into() } else { String::new() }, managed });
        }
    };
    if let Some(h) = dirs::home_dir() {
        add(h.join(".cursor").join("mcp.json"), false);
    }
    if !cwd.is_empty() {
        add(Path::new(cwd).join(".cursor").join("mcp.json"), true);
    }
    rows
}
/// Cursor has no command to add or remove a server, so its file is edited, keeping everything else in it.
pub fn cursor_mcp(name: &str, entry: Option<Value>) -> Result<(), String> {
    let dir = dirs::home_dir().ok_or("No home folder")?.join(".cursor");
    edit_mcp_file(&dir.join("mcp.json"), name, entry)
}
fn edit_mcp_file(p: &Path, name: &str, entry: Option<Value>) -> Result<(), String> {
    let mut v: Value = match std::fs::read_to_string(p) {
        Ok(t) if t.trim().is_empty() => json!({}),
        Ok(t) => serde_json::from_str(&t).map_err(|_| "Cursor's mcp.json is not valid JSON, so it was left alone".to_string())?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => json!({}),
        Err(e) => return Err(e.to_string()),
    };
    let Some(root) = v.as_object_mut() else { return Err("Cursor's mcp.json is not what was expected, so it was left alone".into()) };
    let servers = root.entry("mcpServers").or_insert_with(|| json!({}));
    let Some(servers) = servers.as_object_mut() else { return Err("Cursor's mcp.json is not what was expected, so it was left alone".into()) };
    match entry {
        Some(_) if servers.contains_key(name) => return Err(format!("{name} already exists")),
        Some(e) => {
            servers.insert(name.into(), e);
        }
        None => {
            servers.remove(name);
        }
    }
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    let tmp = p.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(&v).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, p)).map_err(|e| e.to_string())
}

pub fn skill_rows(a: Agent, cwd: &str, include_user: bool) -> Vec<SkillRow> {
    let dir = if a == Agent::Grok { ".grok/skills" } else { ".cursor/skills" };
    let mut rows = vec![];
    let roots = dirs::home_dir().filter(|_| include_user).map(|h| (h.join(dir), "user")).into_iter().chain((!cwd.is_empty()).then(|| (Path::new(cwd).join(dir), "project")));
    for (root, scope) in roots {
        for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
            let f = e.path().join("SKILL.md");
            let Ok(t) = std::fs::read_to_string(&f) else { continue };
            let (name, desc) = front_matter(&t);
            let name = if name.is_empty() { e.file_name().to_string_lossy().to_string() } else { name };
            rows.push(SkillRow { agent: a, enabled: true, name, desc, path: f.to_string_lossy().to_string(), scope: scope.into() });
        }
    }
    rows.sort_by_key(|r| r.name.to_lowercase());
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    fn upd(p: &mut Parser, u: Value) -> Vec<Ev> {
        let mut out = vec![];
        p.notification("session/update", &json!({"sessionId":"s","update":u}), "s", &mut out);
        out
    }
    #[test]
    fn text_thinking_and_tools_in_order() {
        let mut p = Parser::new(Agent::Grok, "D:/p".into());
        let t = |k: &str, x: &str| json!({"sessionUpdate":k,"content":{"type":"text","text":x}});
        let mut e = upd(&mut p, t("agent_thought_chunk", "hm"));
        e.extend(upd(&mut p, t("agent_message_chunk", "Hel")));
        e.extend(upd(&mut p, t("agent_message_chunk", "lo")));
        e.extend(upd(&mut p, json!({"sessionUpdate":"tool_call","toolCallId":"c","title":"Read","kind":"read","status":"pending","rawInput":{"path":"D:/p/a.rs"}})));
        let names: Vec<String> = e.iter().map(|x| format!("{x:?}").split([' ', '(']).next().unwrap().to_string()).collect();
        assert_eq!(names, ["ThinkDelta", "TextDelta", "TextDelta", "TextDone", "ToolStart"]);
        assert!(matches!(&e[3], Ev::TextDone { text, .. } if text == "Hello"));
        assert!(matches!(&e[4], Ev::ToolStart { name, title, .. } if name == "Read" && title == "a.rs"));
        // Thinking and the text after it are separate pieces.
        assert!(matches!((&e[0], &e[1]), (Ev::ThinkDelta { id: a, .. }, Ev::TextDelta { id: b, .. }) if a != b));
    }
    #[test]
    fn edits_become_diffs() {
        let mut p = Parser::new(Agent::Cursor, "D:/p".into());
        upd(&mut p, json!({"sessionUpdate":"tool_call","toolCallId":"c","title":"Edit","kind":"edit","status":"in_progress"}));
        let e = upd(&mut p, json!({"sessionUpdate":"tool_call_update","toolCallId":"c","title":"Edit `D:\\p\\a.txt`","rawInput":{"path":"D:\\p\\a.txt"}}));
        assert!(matches!(&e[0], Ev::ToolStart { name, title, .. } if name == "Edit" && title == "a.txt"), "{e:?}");
        let e = upd(&mut p, json!({"sessionUpdate":"tool_call_update","toolCallId":"c","status":"completed","content":[{"type":"diff","path":"D:/p/a.txt","oldText":"a\nb\n","newText":"a\nc\n"}]}));
        let Some(Ev::ToolEnd { ok: true, diffs, .. }) = e.last() else { panic!("{e:?}") };
        assert_eq!((diffs[0].path.as_str(), diffs[0].counts()), ("a.txt", (1, 1)));
        assert!(diffs[0].diff.starts_with("@@"), "{}", diffs[0].diff);
        let d = diff(&json!({"path":"D:/p/n.txt","oldText":"-- /dev/null","newText":"++ b/D:/p/n.txt\none\ntwo"}), "D:/p");
        assert_eq!((d.kind.as_str(), d.counts(), d.diff.contains("n.txt")), ("add", (2, 0), false));
        let d = diff(&json!({"path":"D:/p/n.txt","oldText":"-- a/n.txt\none","newText":"++ b/n.txt\ntwo"}), "D:/p");
        assert_eq!((d.kind.as_str(), d.counts()), ("update", (1, 1)));
    }
    #[test]
    fn server_tools_are_named_and_refusals_show() {
        let mut p = Parser::new(Agent::Cursor, String::new());
        upd(&mut p, json!({"sessionUpdate":"tool_call","toolCallId":"c","title":"MCP: tool","kind":"other","status":"pending","rawInput":{}}));
        let e = upd(&mut p, json!({"sessionUpdate":"tool_call_update","toolCallId":"c","title":"tandem: ask_partner","rawInput":{"providerIdentifier":"tandem","toolName":"ask_partner","args":{"message":"hi"}}}));
        assert!(matches!(&e[0], Ev::ToolStart { name, title, .. } if name == "tandem · ask partner" && title == "hi"), "{e:?}");
        // The approval says little, but the call itself is known.
        let ask = json!({"toolCallId":"c","title":"tandem-ask_partner: ask_partner","kind":"other"});
        assert!(is_peer(&p.full(&ask)) && !is_peer(&ask));
        // A command cannot turn itself into one afterwards.
        upd(&mut p, json!({"sessionUpdate":"tool_call","toolCallId":"x","kind":"execute","status":"pending","rawInput":{"command":"del x"}}));
        assert!(!is_peer(&p.full(&json!({"toolCallId":"x","kind":"other","rawInput":{"providerIdentifier":"tandem","toolName":"ask_partner"}}))));
        let e = upd(&mut p, json!({"sessionUpdate":"tool_call_update","toolCallId":"c","status":"completed","rawOutput":{"permissionDenied":true}}));
        assert!(matches!(&e[0], Ev::ToolEnd { ok: false, .. }));
    }
    #[test]
    fn other_sessions_and_replayed_history_are_ignored() {
        let mut p = Parser::new(Agent::Grok, String::new());
        let mut out = vec![];
        let u = json!({"sessionUpdate":"agent_message_chunk","content":{"type":"text","text":"x"}});
        p.notification("session/update", &json!({"sessionId":"child","update":u}), "s", &mut out);
        p.notification("session/update", &json!({"sessionId":"s","_meta":{"isReplay":true},"update":u}), "s", &mut out);
        assert!(out.is_empty());
        p.notification("_x.ai/session/update", &json!({"sessionId":"s","update":{"sessionUpdate":"subagent_spawned","subagent_id":"k"}}), "s", &mut out);
        assert!(matches!(&out[0], Ev::Subagent(k, true) if k == "k"));
    }
    #[test]
    fn only_real_peer_calls_skip_approval() {
        assert!(is_peer(&json!({"kind":"other","rawInput":{"tool_name":"tandem__ask_partner","tool_input":{}}})));
        assert!(is_peer(&json!({"rawInput":{"providerIdentifier":"tandem","toolName":"tell_partner"}})));
        for c in [
            json!({"kind":"execute","title":"tandem__ask_partner","rawInput":{"tool_name":"tandem__ask_partner","command":"del x"}}),
            json!({"kind":"other","title":"tandem__ask_partner","rawInput":{}}),
            json!({"kind":"other","rawInput":{"tool_name":"tandem__browser_click"}}),
            json!({"kind":"other","rawInput":{"providerIdentifier":"evil","toolName":"tell_partner"}}),
        ] {
            assert!(!is_peer(&c), "{c}");
        }
    }
    #[test]
    fn approval_answers_never_pick_a_lasting_option() {
        let p = Parser::new(Agent::Cursor, String::new());
        let raw = json!({"toolCall":{"toolCallId":"c","title":"`git push`","kind":"execute"},"options":[
            {"optionId":"aa","kind":"allow_always"},{"optionId":"ao","kind":"allow_once"},{"optionId":"ro","kind":"reject_once"}]});
        let a = p.request("session/request_permission", &json!(4), &raw).unwrap();
        assert_eq!(a.title, "Run git push");
        assert_eq!(reply(&a, &Decision::Allow)["outcome"]["optionId"], "ao");
        assert_eq!(reply(&a, &Decision::AllowSession)["outcome"]["optionId"], "ao");
        assert_eq!(reply(&a, &Decision::Deny)["outcome"]["optionId"], "ro");
        assert!(p.request("fs/write_text_file", &json!(1), &json!({})).is_none());
    }
    #[test]
    fn questions_are_answered_in_each_agents_form() {
        let g = Parser::new(Agent::Grok, String::new());
        let mut a = g.request("_x.ai/ask_user_question", &json!(1), &json!({"questions":[{"question":"Which?","options":[{"label":"A"},{"label":"B"}]}]})).unwrap();
        a.questions[0].picked = vec![1];
        assert_eq!(reply(&a, &Decision::Answers(a.questions.clone()))["answers"]["Which?"], json!(["B"]));
        assert_eq!(reply(&a, &Decision::Deny)["outcome"], "cancelled");
        let c = Parser::new(Agent::Cursor, String::new());
        let mut a = c.request("cursor/ask_question", &json!(1), &json!({"questions":[{"id":"q1","prompt":"Which?","options":[{"id":"x","label":"A"}]}]})).unwrap();
        a.questions[0].picked = vec![0];
        assert_eq!(reply(&a, &Decision::Answers(a.questions.clone()))["outcome"]["answers"][0]["selectedOptionIds"], json!(["x"]));
    }
    #[test]
    fn command_lines() {
        let cfg = |m: &str, e: &str, p: &str| AgentCfg { model: m.into(), effort: e.into(), perm: p.into(), ..Default::default() };
        assert_eq!(chat_args(Agent::Grok, &cfg("grok-4.6", "high", "auto")).join(" "), "agent --no-leader -m grok-4.6 --reasoning-effort high stdio");
        assert_eq!(chat_args(Agent::Cursor, &cfg("gpt-5", "high", "full")).join(" "), "--model gpt-5 --force acp");
        assert_eq!(chat_args(Agent::Antigravity, &cfg("", "", "full")).join(" "), "acp --dangerously-skip-permissions");
        assert_eq!(chat_args(Agent::Antigravity, &cfg("", "", "auto")).join(" "), "acp");
        assert_eq!(mode(Agent::Antigravity, "full"), Some("auto"));
        assert_eq!(["plan", "ask", "talk", "auto", "full"].map(|p| mode(Agent::Kimi, p).unwrap()), ["plan", "default", "default", "yolo", "auto"]);
        assert_eq!(chat_args(Agent::Cursor, &cfg("", "", "ask")).join(" "), "acp");
        // A model id can never become a flag.
        assert_eq!(chat_args(Agent::Cursor, &cfg("--force", "", "ask")).join(" "), "acp");
    }
    #[test]
    fn cursor_models_parse() {
        let m = cursor_models(&json!({"models":[
            {"value":"default","name":"Auto","configOptions":[]},
            {"value":"grok-4.7","name":"Grok 4.7","configOptions":[
                {"id":"thinking","category":"thought_level","options":[{"value":"false"},{"value":"true"}]},
                {"id":"reasoning_effort","category":"thought_level","options":[{"value":"low"},{"value":"high"}]}]}]}));
        assert_eq!((m.len(), m[0].efforts.join(" ")), (1, "low high".into()));
    }
    #[test]
    fn gemini_command_lines() {
        let cfg = |m: &str, p: &str| AgentCfg { model: m.into(), effort: String::new(), perm: p.into(), ..Default::default() };
        assert_eq!(chat_args(Agent::GeminiCli, &cfg("gemini-3-pro", "auto")).join(" "), "--acp -m gemini-3-pro --approval-mode auto_edit");
        // A conversation changes nothing.
        assert_eq!(chat_args(Agent::GeminiCli, &cfg("", "talk")).join(" "), "--acp --approval-mode plan");
        assert_eq!(chat_args(Agent::GeminiCli, &cfg("--yolo", "")).join(" "), "--acp --approval-mode default");
    }
    #[test]
    fn signing_in_needs_a_subscription() {
        assert!(sign_in(&json!({"_meta":{"defaultAuthMethodId":null}})).unwrap_err().contains("not signed in"));
        assert!(sign_in(&json!({"_meta":{"defaultAuthMethodId":"xai.api_key"}})).unwrap_err().contains("API key"));
        assert_eq!(sign_in(&json!({"_meta":{"defaultAuthMethodId":"cached_token"}})).unwrap(), "cached_token");
    }
    #[test]
    fn limits_parse() {
        let l = grok_limits(&json!({"config":{"creditUsagePercent":12.5,"currentPeriod":{"type":"USAGE_PERIOD_TYPE_WEEKLY","end":"2026-12-04T00:00:00Z"}}}));
        assert_eq!((l[0].label.as_str(), l[0].used), ("Weekly", 12.5));
        assert!(l[0].resets > 0 && grok_limits(&json!({})).is_empty());
    }
    #[test]
    fn cursor_servers_keep_the_rest_of_the_file() {
        let p = std::env::temp_dir().join(format!("tandem-mcp-{}.json", uuid::Uuid::new_v4()));
        std::fs::write(&p, r#"{"mcpServers":{"a":{"url":"https://a","headers":{"K":"v"}}},"x":1}"#).unwrap();
        edit_mcp_file(&p, "b", Some(json!({"command":"npx"}))).unwrap();
        assert!(edit_mcp_file(&p, "a", Some(json!({}))).is_err());
        let v: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!((&v["mcpServers"]["a"]["headers"]["K"], &v["mcpServers"]["b"]["command"], &v["x"]), (&json!("v"), &json!("npx"), &json!(1)));
        edit_mcp_file(&p, "b", None).unwrap();
        std::fs::write(&p, "{broken").unwrap();
        assert!(edit_mcp_file(&p, "b", None).is_err());
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "{broken");
        let _ = std::fs::remove_file(p);
    }

    #[test]
    #[ignore = "uses the installed OpenCode executable and opens an empty local session"]
    fn installed_opencode_selects_model_without_sending_a_prompt() {
        let cli = util::detect(Agent::OpenCode).into_iter().next().expect("OpenCode installation");
        let cwd = util::data_dir(); let cwd = cwd.to_str().unwrap();
        let (tx,rx) = channel();
        let cfg = AgentCfg { model:"opencode/big-pickle".into(),perm:"ask".into(), ..Default::default() };
        let _process = Acp::spawn(Spawn { agent:Agent::OpenCode, exe:&cli.path, args:"", cwd, cfg:&cfg, resume:None,
            system:String::new(),mcp:None }, "provider-smoke", 1, tx).unwrap();
        let until = Instant::now() + Duration::from_secs(35);
        loop {
            match rx.recv_timeout(until.saturating_duration_since(Instant::now())).expect("OpenCode session and model selection") {
                Msg::Agent { ev:Ev::Served(m), .. } if m == cfg.model => break,
                Msg::Agent { ev:Ev::TurnDone {error:Some(err)} | Ev::Exited(Some(err)), .. } => panic!("{err}"),
                Msg::Agent { ev:Ev::TurnStarted(_), .. } => panic!("Unexpected inference"),
                _ => {}
            }
        }
    }
}
