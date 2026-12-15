//! Drives the official `claude` CLI over its streaming JSON protocol.
use crate::model::*;
use crate::util;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

pub struct Spawn<'a> {
    pub exe: &'a Path,
    pub cwd: &'a str,
    pub cfg: &'a AgentCfg,
    pub resume: Option<&'a str>,
    pub system: String,
    pub mcp: Option<Value>,
    pub skills_off: &'a [String],
}

pub struct Claude {
    child: Child,
    stdin: Arc<Mutex<ChildStdin>>,
    seq: u64,
    _mcp: Option<TempFile>,
}

/// The bridge config holds a per-run token, so it lives only as long as the process.
struct TempFile(std::path::PathBuf);
impl Drop for TempFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

impl Claude {
    pub fn spawn(s: Spawn, session: &str, run: u64, tx: Sender<Msg>) -> Result<Self, String> {
        let mut c = Command::new(s.exe);
        c.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json"]);
        c.args(["--verbose", "--include-partial-messages", "--replay-user-messages", "--permission-prompt-tool", "stdio"]);
        let talk = s.cfg.perm == "talk";
        c.args(["--permission-mode", if talk { "default" } else { &s.cfg.perm }]);
        // A conversation: Claude Code's own coding instructions and file tools give way to a plain chat.
        if talk {
            c.args(["--tools", "WebSearch,WebFetch"]);
        }
        if s.cfg.perm == "bypassPermissions" {
            c.arg("--allow-dangerously-skip-permissions");
        }
        if !s.cfg.model.is_empty() {
            c.args(["--model", &s.cfg.model]);
        }
        if !s.cfg.effort.is_empty() {
            c.args(["--effort", &s.cfg.effort]);
        }
        if let Some(r) = s.resume {
            c.args(["--resume", r]);
        }
        if !s.system.is_empty() {
            c.args([if talk { "--system-prompt" } else { "--append-system-prompt" }, &s.system]);
        }
        if s.cfg.skills != SkillMode::Provider {
            c.arg("--disable-slash-commands");
        } else if !s.skills_off.is_empty() {
            let m: serde_json::Map<String, Value> = s.skills_off.iter().map(|k| (k.clone(), json!("off"))).collect();
            c.args(["--settings", &json!({ "skillOverrides": m }).to_string()]);
        }
        let mut tmp = None;
        if let Some(m) = &s.mcp {
            let p = util::data_dir().join(format!("bridge-{}.json", uuid::Uuid::new_v4()));
            std::fs::write(&p, m.to_string()).map_err(|e| e.to_string())?;
            c.arg("--mcp-config").arg(&p);
            c.args(["--allowedTools", &crate::hub::PEER_TOOLS.map(|t| format!("mcp__tandem__{t}")).join(",")]);
            tmp = Some(TempFile(p));
        }
        util::quiet(&mut c);
        // Asking the other agent can take as long as a whole turn.
        c.env("MCP_TOOL_TIMEOUT", "3600000");
        let n = crate::engine::MAX_SUBAGENTS.to_string();
        c.env("CLAUDE_CODE_MAX_CONCURRENT_SUBAGENTS", &n).env("CLAUDE_CODE_WORKFLOW_MAX_CONCURRENT_AGENTS", &n);
        // Subagents do not start their own, so the limit is the total.
        c.env("CLAUDE_CODE_MAX_SUBAGENT_SPAWN_DEPTH", "1");
        c.env("CLAUDE_CODE_EMIT_SESSION_STATE_EVENTS", "1");
        // With --mcp-config, Claude waits for every configured server, dead ones too, before it
        // starts. Wait for ours only; the rest join as they connect.
        c.env("CLAUDE_CODE_MCP_STARTUP_WAIT_MS", "1");
        c.env("CLAUDE_CODE_MCP_PREWAIT_SERVERS", "tandem").env("CLAUDE_CODE_MCP_PREWAIT_SERVERS_MS", "5000");
        c.current_dir(s.cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = c.spawn().map_err(|e| format!("Could not start Claude: {e}"))?;
        util::adopt(&child);
        let stdin = Arc::new(Mutex::new(child.stdin.take().unwrap()));
        let out = child.stdout.take().unwrap();
        let mut err = child.stderr.take().unwrap();
        let tail = Arc::new(Mutex::new(String::new()));
        let t2 = tail.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while let Ok(n) = err.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let mut t = t2.lock().unwrap();
                t.push_str(&String::from_utf8_lossy(&buf[..n]));
                if t.len() > 4000 {
                    let cut = t.len() - 3000;
                    let cut = (cut..t.len()).find(|i| t.is_char_boundary(*i)).unwrap_or(0);
                    *t = t[cut..].to_string();
                }
            }
        });
        let (session, cwd) = (session.to_string(), s.cwd.to_string());
        std::thread::spawn(move || {
            let mut p = Parser::new(cwd);
            let send = |ev| tx.send(Msg::Agent { session: session.clone(), agent: Agent::Claude, run, ev }).is_ok();
            for line in BufReader::new(out).split(b'\n') {
                let Ok(line) = line else { break };
                let Ok(v) = serde_json::from_slice::<Value>(&line) else { continue };
                if let Some(l) = limits_from_event(&v) {
                    let _ = tx.send(Msg::Global(Global::Limits(Agent::Claude, l)));
                }
                let mut evs = vec![];
                p.feed(&v, &mut evs);
                for e in evs {
                    if !send(e) {
                        return;
                    }
                }
            }
            std::thread::sleep(std::time::Duration::from_millis(60));
            let t = tail.lock().unwrap().trim().to_string();
            send(Ev::Exited(Some(t).filter(|t| !t.is_empty())));
        });
        let mut me = Self { child, stdin, seq: 0, _mcp: tmp };
        me.control(json!({"subtype": "initialize"}));
        Ok(me)
    }

    fn write(&self, v: &Value) -> Result<(), String> {
        let mut s = self.stdin.lock().unwrap();
        writeln!(s, "{v}").and_then(|_| s.flush()).map_err(|e| e.to_string())
    }
    pub fn control(&mut self, req: Value) {
        self.seq += 1;
        let _ = self.write(&json!({"type":"control_request","request_id":format!("t{}", self.seq),"request":req}));
    }
    pub fn prompt(&self, text: &str, images: &[String]) -> Result<(), String> {
        let mut content = vec![];
        for p in images {
            if let Some((mime, data)) = load_image(p) {
                content.push(json!({"type":"image","source":{"type":"base64","media_type":mime,"data":data}}));
            }
        }
        content.push(json!({"type":"text","text":text}));
        self.write(&json!({"type":"user","message":{"role":"user","content":content},"parent_tool_use_id":null,"session_id":""}))
    }
    pub fn interrupt(&mut self, subagents: &[String]) {
        self.control(json!({"subtype":"interrupt"}));
        for id in subagents {
            self.control(json!({"subtype":"stop_task","task_id":id}));
        }
    }
    pub fn set_perm(&mut self, mode: &str) {
        self.control(json!({"subtype":"set_permission_mode","mode":mode}));
    }
    pub fn toggle_mcp(&mut self, name: &str, on: bool) {
        self.control(json!({"subtype":"mcp_toggle","serverName":name,"enabled":on}));
    }
    pub fn answer(&self, a: &Approval, d: &Decision) {
        let input = a.raw["input"].clone();
        let r = match d {
            Decision::Allow => json!({"behavior":"allow","updatedInput":input}),
            Decision::AllowSession => {
                let mut sug = a.raw["permission_suggestions"].as_array().cloned().unwrap_or_default();
                // "For this chat" must not write rules into the user's settings files.
                for s in &mut sug {
                    s["destination"] = json!("session");
                }
                json!({"behavior":"allow","updatedInput":input,"updatedPermissions":sug})
            }
            Decision::Deny => json!({"behavior":"deny","message":"The user declined this action."}),
            Decision::Answers(qs) => {
                let mut input = input;
                let ans: serde_json::Map<String, Value> =
                    qs.iter().map(|q| (q.text.clone(), json!(answer_labels(q).join(", ")))).collect();
                input["answers"] = Value::Object(ans);
                json!({"behavior":"allow","updatedInput":input})
            }
        };
        let _ = self.write(&json!({"type":"control_response","response":{"subtype":"success","request_id":a.req,"response":r}}));
    }
}
impl Drop for Claude {
    fn drop(&mut self) {
        util::kill_tree(&mut self.child);
    }
}

pub fn answer_labels(q: &Question) -> Vec<String> {
    let mut v: Vec<String> = q.picked.iter().filter_map(|i| q.options.get(*i)).map(|o| o.0.clone()).collect();
    if !q.other.trim().is_empty() {
        v.push(q.other.trim().to_string());
    }
    v
}

pub fn load_image(path: &str) -> Option<(&'static str, String)> {
    use base64::Engine;
    let ext = Path::new(path).extension()?.to_str()?.to_ascii_lowercase();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => return None,
    };
    let b = std::fs::read(path).ok().filter(|b| b.len() < 5_000_000)?;
    Some((mime, base64::engine::general_purpose::STANDARD.encode(b)))
}

pub struct Parser {
    cwd: String,
    msg: String,
    blocks: HashMap<u64, String>,
    streamed: HashSet<String>,
    ctx_max: u64,
    /// Subagents were used, so the turn lasts until Claude reports being idle.
    subagents: bool,
    /// This CLI reports its state.
    states: bool,
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

impl Parser {
    pub fn new(cwd: String) -> Self {
        Self { cwd, msg: String::new(), blocks: HashMap::new(), streamed: HashSet::new(), ctx_max: 0, subagents: false, states: false }
    }

    pub fn feed(&mut self, v: &Value, out: &mut Vec<Ev>) {
        let nested = v["parent_tool_use_id"].as_str();
        match s(v, "type") {
            "system" => match s(v, "subtype") {
                "init" => {
                    out.push(Ev::Ready {
                        resume: s(v, "session_id").into(),
                        model: s(v, "model").into(),
                        perm: v["permissionMode"].as_str().map(Into::into),
                    });
                    out.push(Ev::TurnStarted(String::new()));
                    if let Some(k) = v["apiKeySource"].as_str().filter(|k| *k != "none") {
                        out.push(Ev::Notice(format!("Claude is using an API key ({k}), not your subscription. Sign in again in Settings."), true));
                    }
                }
                "status" => {
                    if let Some(p) = v["permissionMode"].as_str() {
                        out.push(Ev::Perm(p.into()));
                    }
                }
                "session_state_changed" => {
                    self.states = true;
                    if s(v, "state") == "idle" && std::mem::take(&mut self.subagents) {
                        out.push(Ev::TurnDone { error: None });
                    }
                }
                "task_started" if s(v, "task_type") == "local_agent" => {
                    self.subagents = true;
                    out.push(Ev::Subagent(s(v, "task_id").into(), true));
                    if let Some(desc) = v["description"].as_str() {
                        out.push(Ev::HelperLabel(s(v, "task_id").into(),util::one_line(desc,90)));
                    }
                }
                "task_notification" => out.push(Ev::Subagent(s(v, "task_id").into(), false)),
                "compact_boundary" => out.push(Ev::Notice("Older context was summarised to make room.".into(), false)),
                _ => {}
            },
            "stream_event" if nested.is_none() => self.stream(&v["event"], out),
            "assistant" => {
                let m = &v["message"];
                let mid = s(m, "id");
                if nested.is_none() && s(m, "model").starts_with("claude") {
                    out.push(Ev::Served(s(m, "model").into()));
                }
                for (i, b) in m["content"].as_array().into_iter().flatten().enumerate() {
                    match s(b, "type") {
                        "tool_use" => {
                            let (name, input) = (s(b, "name"), &b["input"]);
                            let title = tool_title(name, input, &self.cwd);
                            if let Some(p) = nested {
                                out.push(Ev::ToolDelta { id: p.into(), text: format!("· {} {}\n", nice_name(name), title) });
                                continue;
                            }
                            if name == "TodoWrite" {
                                out.push(Ev::Todos(
                                    input["todos"].as_array().into_iter().flatten().map(|t| (s(t, "content").into(), s(t, "status").into())).collect(),
                                ));
                            }
                            out.push(Ev::ToolStart { id: s(b, "id").into(), name: nice_name(name), title, input: tool_input(name, input) });
                        }
                        // Streamed text was already delivered block by block.
                        "text" if nested.is_none() && !self.streamed.contains(mid) => {
                            out.push(Ev::TextDone { id: format!("{}:{i}:s", s(v, "uuid")), text: s(b, "text").into() });
                        }
                        _ => {}
                    }
                }
                let u = &m["usage"];
                let n = |k: &str| u[k].as_u64().unwrap_or(0);
                let used = n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens") + n("output_tokens");
                if nested.is_none() && used > 0 {
                    out.push(Ev::Context { used, max: self.ctx_max });
                }
            }
            "user" if v["isReplay"] == true => {
                let text = match &v["message"]["content"] {
                    Value::String(t) => t.clone(),
                    c => c.as_array().into_iter().flatten().filter_map(|b| b["text"].as_str()).collect::<Vec<_>>().join("\n"),
                };
                out.push(Ev::Read(text));
            }
            "user" if nested.is_none() => {
                for b in v["message"]["content"].as_array().into_iter().flatten() {
                    if s(b, "type") == "tool_result" {
                        let text = match &b["content"] {
                            Value::String(t) => t.clone(),
                            Value::Array(a) => a.iter().map(|x| if s(x, "type") == "text" { s(x, "text").to_string() } else { format!("[{}]", s(x, "type")) }).collect::<Vec<_>>().join("\n"),
                            _ => String::new(),
                        };
                        out.push(Ev::ToolEnd {
                            id: s(b, "tool_use_id").into(),
                            ok: !b["is_error"].as_bool().unwrap_or(false),
                            output: util::clip(&text, 20_000),
                            diffs: result_diffs(&v["tool_use_result"], &self.cwd),
                        });
                    }
                }
            }
            "result" => {
                let mut best = 0;
                for u in v["modelUsage"].as_object().into_iter().flat_map(|m| m.values()) {
                    let n = |k: &str| u[k].as_u64().unwrap_or(0);
                    if n("outputTokens") >= best {
                        best = n("outputTokens");
                        self.ctx_max = n("contextWindow");
                    }
                }
                // modelUsage is cumulative for the process; `usage` is this turn.
                let u = &v["usage"];
                let n = |k: &str| u[k].as_u64().unwrap_or(0);
                out.push(Ev::Spent {
                    model: v["modelUsage"].as_object().and_then(|m| m.keys().next().cloned()).unwrap_or_default(),
                    input: n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens"),
                    cached: n("cache_read_input_tokens"),
                    output: n("output_tokens"),
                });
                if self.ctx_max > 0 {
                    out.push(Ev::Context { used: 0, max: self.ctx_max });
                }
                let err = v["is_error"].as_bool().unwrap_or(false) || s(v, "subtype").starts_with("error");
                let msg = v["result"].as_str().filter(|t| !t.is_empty()).map(str::to_string).or_else(|| {
                    v["errors"].as_array().map(|a| a.iter().filter_map(|e| e.as_str()).collect::<Vec<_>>().join("\n"))
                });
                // Its subagents may still be working, and their results start it again.
                if !err && self.states && self.subagents {
                    return;
                }
                self.subagents = false;
                out.push(Ev::TurnDone { error: err.then(|| msg.filter(|m| !m.is_empty()).unwrap_or_else(|| "The turn failed.".into())) });
            }
            "control_request" => self.control(v, out),
            "control_cancel_request" => out.push(Ev::ApprovalGone(v["request_id"].clone())),
            "control_response" => {
                let r = &v["response"];
                if s(r, "subtype") == "error" {
                    out.push(Ev::Notice(s(r, "error").into(), true));
                }
                if let Some(m) = r["response"]["mode"].as_str() {
                    out.push(Ev::Perm(m.into()));
                }
            }
            _ => {}
        }
    }

    fn stream(&mut self, e: &Value, out: &mut Vec<Ev>) {
        let idx = e["index"].as_u64().unwrap_or(0);
        let id = format!("{}:{idx}", self.msg);
        match s(e, "type") {
            "message_start" => {
                self.msg = s(&e["message"], "id").into();
                if s(&e["message"], "model").starts_with("claude") {
                    out.push(Ev::Served(s(&e["message"], "model").into()));
                }
                self.streamed.insert(self.msg.clone());
                self.blocks.clear();
            }
            "content_block_start" if s(&e["content_block"], "type") == "text" => {
                self.blocks.insert(idx, s(&e["content_block"], "text").into());
            }
            "content_block_delta" => {
                let d = &e["delta"];
                match s(d, "type") {
                    "text_delta" => {
                        self.blocks.entry(idx).or_default().push_str(s(d, "text"));
                        out.push(Ev::TextDelta { id, text: s(d, "text").into() });
                    }
                    "thinking_delta" if !s(d, "thinking").is_empty() => {
                        out.push(Ev::ThinkDelta { id, text: s(d, "thinking").into() });
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                if let Some(t) = self.blocks.remove(&idx)
                    && !t.is_empty()
                {
                    out.push(Ev::TextDone { id, text: t });
                }
            }
            _ => {}
        }
    }

    fn control(&mut self, v: &Value, out: &mut Vec<Ev>) {
        let r = &v["request"];
        if s(r, "subtype") != "can_use_tool" {
            return;
        }
        let (name, input) = (s(r, "tool_name"), &r["input"]);
        let mut questions = vec![];
        if name == "AskUserQuestion" {
            for q in input["questions"].as_array().into_iter().flatten() {
                questions.push(Question {
                    id: s(q, "question").into(),
                    text: s(q, "question").into(),
                    options: q["options"].as_array().into_iter().flatten().map(|o| (s(o, "label").into(), s(o, "description").into())).collect(),
                    multi: q["multiSelect"].as_bool().unwrap_or(false),
                    picked: vec![],
                    other: String::new(),
                });
            }
        }
        let detail = match name {
            "ExitPlanMode" => s(input, "plan").to_string(),
            _ => tool_input(name, input),
        };
        out.push(Ev::Approval(Box::new(Approval {
            agent: Agent::Claude,
            req: v["request_id"].clone(),
            method: "can_use_tool".into(),
            title: if name == "ExitPlanMode" { "Start on this plan".into() } else { format!("{} {}", nice_name(name), tool_title(name, input, &self.cwd)) },
            detail,
            raw: r.clone(),
            questions,
        })));
    }
}

pub fn nice_name(n: &str) -> String {
    match n {
        "Bash" | "PowerShell" => "Run".into(),
        "Task" | "Agent" => "Subagent".into(),
        "WebFetch" => "Fetch".into(),
        "WebSearch" => "Search web".into(),
        "Glob" => "Find files".into(),
        "Grep" => "Search".into(),
        "MultiEdit" | "NotebookEdit" => "Edit".into(),
        "TodoWrite" => "Plan".into(),
        "AskUserQuestion" => "Question".into(),
        _ => match n.strip_prefix("mcp__").and_then(|r| r.split_once("__")) {
            Some((server, tool)) => format!("{server} · {}", tool.replace('_', " ")),
            None => n.to_string(),
        },
    }
}

pub fn tool_title(name: &str, i: &Value, cwd: &str) -> String {
    let t = match name {
        "Bash" | "PowerShell" => s(i, "command").to_string(),
        "Read" | "Write" | "Edit" | "MultiEdit" => util::rel(s(i, "file_path"), cwd),
        "NotebookEdit" => util::rel(s(i, "notebook_path"), cwd),
        "Grep" | "Glob" => s(i, "pattern").to_string(),
        "WebFetch" => s(i, "url").to_string(),
        "WebSearch" | "ToolSearch" => s(i, "query").to_string(),
        "Task" | "Agent" => s(i, "description").to_string(),
        "Skill" => s(i, "skill").to_string(),
        "TodoWrite" => format!("{} steps", i["todos"].as_array().map_or(0, |a| a.len())),
        _ => i.as_object().and_then(|o| o.values().find_map(|v| v.as_str())).unwrap_or("").to_string(),
    };
    util::one_line(&t, 160)
}

fn tool_input(name: &str, i: &Value) -> String {
    match name {
        "Bash" | "PowerShell" => s(i, "command").into(),
        "Write" => util::clip(s(i, "content"), 8000),
        "Edit" => {
            let pre = |c: char, t: &str| t.lines().map(|l| format!("{c}{l}\n")).collect::<String>();
            pre('-', s(i, "old_string")) + &pre('+', s(i, "new_string"))
        }
        "Read" | "Glob" | "Grep" | "TodoWrite" => String::new(),
        _ => util::clip(&serde_json::to_string_pretty(i).unwrap_or_default(), 8000),
    }
}

fn result_diffs(r: &Value, cwd: &str) -> Vec<FileDiff> {
    let Some(path) = r["filePath"].as_str() else { return vec![] };
    let hunks = r["structuredPatch"].as_array();
    let mut diff = String::new();
    for h in hunks.into_iter().flatten() {
        let n = |k: &str| h[k].as_u64().unwrap_or(0);
        diff += &format!("@@ -{},{} +{},{} @@\n", n("oldStart"), n("oldLines"), n("newStart"), n("newLines"));
        for l in h["lines"].as_array().into_iter().flatten().filter_map(|l| l.as_str()) {
            diff.push_str(l);
            diff.push('\n');
        }
    }
    let create = s(r, "type") == "create";
    if diff.is_empty() && create {
        let c = s(r, "content");
        diff = format!("@@ -0,0 +1,{} @@\n", c.lines().count());
        for l in c.lines() {
            diff.push('+');
            diff.push_str(l);
            diff.push('\n');
        }
    }
    if diff.is_empty() {
        return vec![];
    }
    vec![FileDiff { path: util::rel(path, cwd), kind: if create { "add" } else { "update" }.into(), diff }]
}

fn limit_label(k: &str) -> Option<&'static str> {
    Some(match k {
        "five_hour" => "5-hour window",
        "seven_day" => "Weekly, all models",
        "seven_day_opus" => "Weekly, Opus",
        "seven_day_sonnet" => "Weekly, Sonnet",
        _ => return None,
    })
}

fn limits_from_event(v: &Value) -> Option<Vec<LimitWindow>> {
    if s(v, "type") != "rate_limit_event" {
        return None;
    }
    let w: Vec<_> = v["rate_limit_info"]["unifiedWindows"]
        .as_object()?
        .iter()
        .filter_map(|(k, x)| Some(LimitWindow { label: limit_label(k)?.into(), used: x["utilization"].as_f64()? as f32 * 100.0, resets: x["resetsAt"].as_i64().unwrap_or(0) }))
        .collect();
    (!w.is_empty()).then_some(w)
}

fn limits_from_usage(v: &Value) -> Vec<LimitWindow> {
    v["rate_limits"]
        .as_object()
        .into_iter()
        .flatten()
        .filter_map(|(k, x)| {
            let resets = x["resets_at"].as_str().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map_or(0, |t| t.timestamp());
            Some(LimitWindow { label: limit_label(k)?.into(), used: x["utilization"].as_f64()? as f32, resets })
        })
        .collect()
}

/// The pinned id for a listed model, keeping the 1M-context variant.
fn exact_id(value: &str, resolved: &str) -> String {
    if resolved.is_empty() {
        value.into()
    } else if value.ends_with("[1m]") && !resolved.ends_with("[1m]") {
        format!("{resolved}[1m]")
    } else {
        resolved.into()
    }
}

/// A prompt-less process used for account facts: models, plan, limits, commands.
pub struct Info {
    child: Child,
    stdin: ChildStdin,
}
impl Info {
    pub fn spawn(exe: &Path, tx: Sender<Msg>) -> Result<Self, String> {
        let mut c = Command::new(exe);
        c.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose"]);
        c.args(["--no-session-persistence", "--strict-mcp-config", "--mcp-config", "{\"mcpServers\":{}}"]);
        c.args(["--settings", "{\"disableAllHooks\":true}"]);
        util::quiet(&mut c).current_dir(util::data_dir());
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = c.spawn().map_err(|e| e.to_string())?;
        util::adopt(&child);
        let stdin = child.stdin.take().unwrap();
        let out = child.stdout.take().unwrap();
        std::thread::spawn(move || {
            let g = |x| {
                let _ = tx.send(Msg::Global(x));
            };
            for line in BufReader::new(out).split(b'\n') {
                let Ok(line) = line else { break };
                let Ok(v) = serde_json::from_slice::<Value>(&line) else { continue };
                let r = &v["response"]["response"];
                if let (Some(id), Some(t)) = (s(&v["response"], "request_id").strip_prefix("title:"), r["title"].as_str()) {
                    g(Global::Title(id.into(), t.into()));
                }
                if let Some(ms) = r["models"].as_array() {
                    g(Global::Models(
                        Agent::Claude,
                        ms.iter()
                            .filter(|m| s(m, "value") != "default")
                            .map(|m| ModelInfo {
                                id: exact_id(s(m, "value"), s(m, "resolvedModel")),
                                alias: s(m, "value").into(),
                                // "Opus 5.5 · Best for..." names the version; displayName does not.
                                name: s(m, "description").split(" · ").next().filter(|n| n.contains(|c: char| c.is_ascii_digit())).unwrap_or(s(m, "displayName")).into(),
                                desc: s(m, "description").split_once(" · ").map_or(s(m, "description"), |x| x.1).into(),
                                efforts: m["supportedEffortLevels"].as_array().into_iter().flatten().filter_map(|e| e.as_str().map(Into::into)).collect(),
                            })
                            .collect(),
                    ));
                    let plan = s(&r["account"], "subscriptionType");
                    g(Global::Account(
                        Agent::Claude,
                        AccountInfo { plan: plan.into(), subscription: !plan.is_empty(), signed_in: !plan.is_empty(), error: String::new() },
                    ));
                    g(Global::Commands(
                        r["commands"].as_array().into_iter().flatten().map(|c| (s(c, "name").into(), util::one_line(s(c, "description"), 110))).collect(),
                    ));
                }
                // Only these two values: the rest of the settings can hold secrets.
                if r["effective"].is_object() {
                    g(Global::Default(Agent::Claude, s(&r["effective"], "model").into(), s(&r["effective"], "effortLevel").into()));
                }
                let l = limits_from_usage(r);
                if !l.is_empty() {
                    g(Global::Limits(Agent::Claude, l));
                }
            }
        });
        let mut me = Self { child, stdin };
        me.req("initialize");
        me.req("get_settings");
        me.req("get_usage");
        Ok(me)
    }
    pub fn req(&mut self, sub: &str) {
        let _ = writeln!(self.stdin, "{}", json!({"type":"control_request","request_id":sub,"request":{"subtype":sub}}));
        let _ = self.stdin.flush();
    }
    /// Have a small model name a chat.
    pub fn title(&mut self, session: &str, text: &str) {
        let r = json!({"subtype":"generate_session_title","description":text,"persist":false});
        let _ = writeln!(self.stdin, "{}", json!({"type":"control_request","request_id":format!("title:{session}"),"request":r}));
        let _ = self.stdin.flush();
    }
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }
}
impl Drop for Info {
    fn drop(&mut self) {
        util::kill_tree(&mut self.child);
    }
}

/// Configured servers. Environment and headers are never read out: they hold secrets.
pub fn mcp_rows(cwd: &str) -> Vec<McpRow> {
    let mut rows = vec![];
    let mut add = |m: &Value, managed: bool, status: &str| {
        for (name, c) in m.as_object().into_iter().flatten() {
            rows.push(McpRow { agent: Agent::Claude, name: name.clone(), target: mcp_target(c), enabled: true, status: status.into(), managed });
        }
    };
    if let Some(v) = dirs::home_dir().and_then(|h| std::fs::read(h.join(".claude.json")).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
        add(&v["mcpServers"], false, "");
        let want = cwd.replace('\\', "/");
        for (p, c) in v["projects"].as_object().into_iter().flatten() {
            if !want.is_empty() && p.replace('\\', "/").eq_ignore_ascii_case(&want) {
                add(&c["mcpServers"], false, "this project");
            }
        }
    }
    if let Some(v) = std::fs::read(Path::new(cwd).join(".mcp.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) {
        add(&v["mcpServers"], true, "project file");
    }
    rows
}

pub fn mcp_target(c: &Value) -> String {
    match c["url"].as_str() {
        Some(u) => u.split(['?', '#']).next().unwrap_or("").to_string(),
        None => util::base_name(s(c, "command")),
    }
}

pub fn skill_rows(cwd: &str, off: &[String]) -> Vec<SkillRow> {
    let mut rows = vec![];
    let mut roots = vec![];
    if let Some(h) = dirs::home_dir() {
        roots.push((h.join(".claude/skills"), "user"));
    }
    if !cwd.is_empty() {
        roots.push((Path::new(cwd).join(".claude/skills"), "project"));
    }
    for (root, scope) in roots {
        for e in std::fs::read_dir(root).into_iter().flatten().flatten() {
            let f = e.path().join("SKILL.md");
            let Ok(t) = std::fs::read_to_string(&f) else { continue };
            let (name, desc) = front_matter(&t);
            let name = if name.is_empty() { e.file_name().to_string_lossy().to_string() } else { name };
            rows.push(SkillRow { agent: Agent::Claude, enabled: !off.contains(&name), name, desc, path: f.to_string_lossy().to_string(), scope: scope.into() });
        }
    }
    rows.sort_by_key(|r| r.name.to_lowercase());
    rows
}

pub fn front_matter(t: &str) -> (String, String) {
    let (mut name, mut desc) = (String::new(), String::new());
    let mut lines = t.lines();
    if lines.next().map(str::trim) != Some("---") {
        return (name, desc);
    }
    let mut folding = false;
    for l in lines {
        if l.trim() == "---" {
            break;
        }
        let un = |x: &str| x.trim().trim_matches(['"', '\'']).to_string();
        if let Some(x) = l.strip_prefix("name:") {
            name = un(x);
            folding = false;
        } else if let Some(x) = l.strip_prefix("description:") {
            let x = un(x);
            folding = matches!(x.as_str(), ">" | "|" | ">-" | "|-" | "");
            if !folding {
                desc = x;
            }
        } else if folding && l.starts_with(' ') {
            desc = format!("{desc} {}", l.trim()).trim().to_string();
        } else {
            folding = false;
        }
    }
    (name, desc)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn run(p: &mut Parser, v: Value) -> Vec<Ev> {
        let mut o = vec![];
        p.feed(&v, &mut o);
        o
    }
    #[test]
    fn streamed_text_is_not_duplicated() {
        let mut p = Parser::new("C:/p".into());
        let se = |e: Value| json!({"type":"stream_event","event":e,"parent_tool_use_id":null});
        run(&mut p, se(json!({"type":"message_start","message":{"id":"m1"}})));
        run(&mut p, se(json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}})));
        run(&mut p, se(json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"O"}})));
        run(&mut p, se(json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"K"}})));
        let full = run(&mut p, json!({"type":"assistant","message":{"id":"m1","content":[{"type":"text","text":"OK"}]},"parent_tool_use_id":null}));
        assert!(!full.iter().any(|e| matches!(e, Ev::TextDone { .. })));
        let done = run(&mut p, se(json!({"type":"content_block_stop","index":0})));
        assert!(matches!(&done[0], Ev::TextDone { id, text } if id == "m1:0" && text == "OK"));
    }
    #[test]
    fn pinned_ids() {
        assert_eq!(exact_id("opus", "claude-opus-5-5"), "claude-opus-5-5");
        assert_eq!(exact_id("fable[1m]", "claude-fable-5-2"), "claude-fable-5-2[1m]");
        assert_eq!(exact_id("opus[1m]", "claude-opus-5[1m]"), "claude-opus-5[1m]");
    }
    #[test]
    fn unstreamed_text_still_shows() {
        let mut p = Parser::new(String::new());
        let o = run(&mut p, json!({"type":"assistant","uuid":"u","message":{"id":"x","content":[{"type":"text","text":"limit hit"}]},"parent_tool_use_id":null}));
        assert!(matches!(&o[0], Ev::TextDone { text, .. } if text == "limit hit"));
    }
    #[test]
    fn create_result_becomes_a_diff() {
        let d = result_diffs(&json!({"type":"create","filePath":"C:\\p\\a.txt","content":"x\ny","structuredPatch":[]}), "C:/p");
        assert_eq!(d[0].path, "a.txt");
        assert_eq!(d[0].counts(), (2, 0));
    }
    #[test]
    fn permission_request_and_question() {
        let mut p = Parser::new("C:/p".into());
        let o = run(&mut p, json!({"type":"control_request","request_id":"r","request":{"subtype":"can_use_tool","tool_name":"AskUserQuestion",
            "input":{"questions":[{"question":"Which?","header":"H","options":[{"label":"A","description":"a"}],"multiSelect":false}]}}}));
        let Ev::Approval(a) = &o[0] else { panic!() };
        assert_eq!(a.questions[0].options[0].0, "A");
    }
    #[test]
    fn limits_parse() {
        let l = limits_from_usage(&json!({"rate_limits":{"five_hour":{"utilization":6,"resets_at":"2026-11-29T10:39:59.5+00:00"},"seven_day":null,"amber_ladder":null}}));
        assert_eq!(l.len(), 1);
        assert_eq!(l[0].used, 6.0);
        assert!(l[0].resets > 1_700_000_000);
    }
    #[test]
    fn mcp_target_hides_secrets() {
        assert_eq!(mcp_target(&json!({"url":"https://x.dev/mcp?key=abc","headers":{"Authorization":"Bearer z"}})), "https://x.dev/mcp");
        assert_eq!(mcp_target(&json!({"command":"C:/bin/uvx.exe","args":["--token","abc"],"env":{"K":"v"}})), "uvx.exe");
    }
    #[test]
    fn folded_front_matter() {
        let (n, d) = front_matter("---\nname: x\ndescription: >-\n  one\n  two\nother: y\n---\nbody");
        assert_eq!((n.as_str(), d.as_str()), ("x", "one two"));
    }
}
