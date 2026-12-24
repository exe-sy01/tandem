//! Drives the official `codex app-server` over JSON-RPC. One process serves every session.
use crate::model::*;
use crate::util;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

/// What a reply belongs to.
#[derive(Clone, Debug, PartialEq)]
pub enum Tag {
    Init,
    Models,
    Config,
    Account,
    Limits,
    Daily,
    Skills,
    ThreadSkills { session: String, method: &'static str, params: Box<Value> },
    Thread(String),
    Turn(String),
    /// A message added to a running turn: session, and the text to send again if it was too late.
    Steer(String, Option<(Agent, String)>),
    UserSteer { session: String, id: String, text: String },
    Quiet,
    Report(String),
}

pub struct Codex {
    child: Child,
    stdin: ChildStdin,
    next: u64,
    pending: Arc<Mutex<HashMap<u64, Tag>>>,
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v[k].as_str().unwrap_or("")
}

impl Codex {
    pub fn spawn(exe: &Path, tx: Sender<Msg>) -> Result<Self, String> {
        let mut c = Command::new(exe);
        c.arg("app-server");
        util::quiet(&mut c).current_dir(util::data_dir());
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        let mut child = c.spawn().map_err(|e| format!("Could not start Codex: {e}"))?;
        util::adopt(&child);
        let stdin = child.stdin.take().unwrap();
        let out = child.stdout.take().unwrap();
        let pending: Arc<Mutex<HashMap<u64, Tag>>> = Default::default();
        let p2 = pending.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(out).split(b'\n') {
                let Ok(line) = line else { break };
                let Ok(v) = serde_json::from_slice::<Value>(&line) else { continue };
                if let Some(m) = v["method"].as_str() {
                    let thread = s(&v["params"], "threadId").to_string();
                    let mut evs = vec![];
                    if v.get("id").is_some() {
                        request(m, &v, &mut evs);
                    } else {
                        if m == "account/rateLimits/updated" {
                            let _ = tx.send(Msg::Global(Global::Limits(Agent::Codex, limits(&v["params"]["rateLimits"]))));
                        }
                        notification(m, &v["params"], &mut evs);
                    }
                    for ev in evs {
                        if tx.send(Msg::Thread { thread: thread.clone(), ev }).is_err() {
                            return;
                        }
                    }
                } else if let Some(id) = v["id"].as_u64() {
                    let Some(tag) = p2.lock().unwrap().remove(&id) else { continue };
                    let result = match v.get("error") {
                        Some(e) => Err(s(e, "message").to_string()),
                        None => Ok(v["result"].clone()),
                    };
                    if tx.send(Msg::CodexReply { tag, result }).is_err() {
                        return;
                    }
                }
            }
            let _ = tx.send(Msg::Global(Global::CodexDown("Codex stopped. It restarts with your next message.".into())));
        });
        let mut me = Self { child, stdin, next: 0, pending };
        me.call(
            Tag::Init,
            "initialize",
            json!({"clientInfo":{"name":"tandem","title":"Tandem","version":env!("CARGO_PKG_VERSION")},"capabilities":{"experimentalApi":true}}),
        );
        me.write(&json!({"method":"initialized"}));
        me.call(Tag::Config, "config/read", json!({}));
        me.call(Tag::Models, "model/list", json!({}));
        me.call(Tag::Account, "account/read", json!({}));
        me.refresh_usage();
        Ok(me)
    }
    fn write(&mut self, v: &Value) {
        let _ = writeln!(self.stdin, "{v}");
        let _ = self.stdin.flush();
    }
    pub fn call(&mut self, tag: Tag, method: &str, params: Value) {
        self.next += 1;
        self.pending.lock().unwrap().insert(self.next, tag);
        let m = json!({"id":self.next,"method":method,"params":params});
        self.write(&m);
    }
    pub fn refresh_usage(&mut self) {
        self.call(Tag::Limits, "account/rateLimits/read", Value::Null);
        self.call(Tag::Daily, "account/usage/read", Value::Null);
    }
    pub fn alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    pub fn open(&mut self, session: &str, resume: Option<&str>, cwd: &str, cfg: &AgentCfg, system: &str, mcp: Option<Value>) {
        let (approval, sandbox) = policy(&cfg.perm);
        let mut p = json!({"cwd":cwd,"approvalPolicy":approval,"sandbox":sandbox,"developerInstructions":system});
        // A conversation: its coding instructions give way to a plain chat.
        if cfg.perm == "talk" {
            p["baseInstructions"] = json!(system);
            p["developerInstructions"] = json!("");
        }
        if !cfg.model.is_empty() {
            p["model"] = json!(cfg.model);
        }
        p["config"] = json!({ "agents.max_concurrent_threads_per_session": crate::engine::MAX_SUBAGENTS, "agents.max_depth": 1 });
        if !matches!(cfg.perm.as_str(), "talk" | "team-plan")
            && let Some(paths) = crate::timelapse::scripts(session) {
            p["config"]["shell_environment_policy.set.BLENDER_SYSTEM_SCRIPTS"] = json!(paths.to_string_lossy());
        }
        if let Some(m) = mcp {
            p["config"]["mcp_servers.tandem"] = m;
        }
        // The servers set up for the other agents, so Codex has the same tools.
        if crate::mcp_share::on() && cfg.perm != "talk" {
            let has = crate::mcp_share::codex_has();
            for (name, c) in crate::mcp_share::servers() {
                if !has.iter().any(|h| h.eq_ignore_ascii_case(&name))
                    && let Some(v) = crate::mcp_share::to_codex(&c)
                {
                    p["config"][format!("mcp_servers.{name}")] = v;
                }
            }
        }
        let method = match resume {
            Some(id) => {
                p["threadId"] = json!(id);
                "thread/resume"
            }
            None => "thread/start",
        };
        if cfg.skills == SkillMode::Provider {
            self.call(Tag::Thread(session.into()), method, p);
        } else {
            // The UI catalogue may still be loading or belong to another project.
            self.call(Tag::ThreadSkills { session: session.into(), method, params: Box::new(p) },
                "skills/list", json!({"cwds":[cwd]}));
        }
    }

    pub fn turn(&mut self, session: &str, thread: &str, cwd: &str, cfg: &AgentCfg, text: &str, images: &[String]) {
        let (approval, sandbox) = policy(&cfg.perm);
        let sp = match sandbox {
            "read-only" => json!({"type":"readOnly"}),
            "workspace-write" => json!({"type":"workspaceWrite","networkAccess":true,"writableRoots":[cwd]}),
            _ => json!({"type":"dangerFullAccess"}),
        };
        let mut input = vec![json!({"type":"text","text":text})];
        input.extend(images.iter().map(|i| json!({"type":"localImage","path":i})));
        let mut p = json!({"threadId":thread,"input":input,"cwd":cwd,"approvalPolicy":approval,"sandboxPolicy":sp,"summary":"auto"});
        if !cfg.model.is_empty() {
            p["model"] = json!(cfg.model);
        }
        if !cfg.effort.is_empty() {
            p["effort"] = json!(cfg.effort);
        }
        self.call(Tag::Turn(session.into()), "turn/start", p);
    }
    /// Add a message to the running turn.
    pub fn steer(&mut self, tag: Tag, thread: &str, turn: &str, text: &str) {
        self.call(tag, "turn/steer", json!({"threadId":thread,"expectedTurnId":turn,"input":[{"type":"text","text":text}]}));
    }
    /// What the chat is called in Codex's own list.
    pub fn name(&mut self, thread: &str, name: &str) {
        self.call(Tag::Quiet, "thread/name/set", json!({"threadId":thread,"name":name}));
    }
    pub fn interrupt(&mut self, thread: &str, turn: &str) {
        self.call(Tag::Quiet, "turn/interrupt", json!({"threadId":thread,"turnId":turn}));
    }
    pub fn answer(&mut self, a: &Approval, d: &Decision) {
        let yes = !matches!(d, Decision::Deny);
        let session = matches!(d, Decision::AllowSession);
        let r = match a.method.as_str() {
            "item/tool/requestUserInput" => {
                let mut m = serde_json::Map::new();
                if let Decision::Answers(qs) = d {
                    for q in qs {
                        m.insert(q.id.clone(), json!({"answers": crate::claude::answer_labels(q)}));
                    }
                }
                json!({ "answers": m })
            }
            "mcpServer/elicitation/request" => {
                json!({"action": if yes { "accept" } else { "decline" }, "content": if yes { json!({}) } else { Value::Null }})
            }
            "item/permissions/requestApproval" => {
                if yes {
                    json!({"permissions": a.raw["permissions"], "scope": if session { "session" } else { "turn" }})
                } else {
                    json!({"permissions": {}})
                }
            }
            "execCommandApproval" | "applyPatchApproval" => {
                json!({"decision": if session { "approved_for_session" } else if yes { "approved" } else { "denied" }})
            }
            _ => json!({"decision": if session { "acceptForSession" } else if yes { "accept" } else { "decline" }}),
        };
        self.write(&json!({"id":a.req,"result":r}));
    }
    pub fn reject(&mut self, id: &Value, msg: &str) {
        self.write(&json!({"id":id,"error":{"code":-32601,"message":msg}}));
    }
}
impl Drop for Codex {
    fn drop(&mut self) {
        util::kill_tree(&mut self.child);
    }
}

pub fn policy(perm: &str) -> (&'static str, &'static str) {
    match perm {
        "read" => ("on-request", "read-only"),
        "team-plan" | "talk" => ("never", "read-only"),
        "ask" => ("untrusted", "workspace-write"),
        "full" => ("never", "danger-full-access"),
        _ => ("on-request", "workspace-write"),
    }
}

pub fn limits(r: &Value) -> Vec<LimitWindow> {
    ["primary", "secondary"]
        .iter()
        .filter_map(|k| {
            let w = &r[*k];
            let used = w["usedPercent"].as_f64()? as f32;
            let mins = w["windowDurationMins"].as_i64().unwrap_or(0);
            let label = match mins {
                0 => "Limit".to_string(),
                m if m % 10080 == 0 => "Weekly".into(),
                m if m % 60 == 0 => format!("{}-hour window", m / 60),
                m => format!("{m}-minute window"),
            };
            Some(LimitWindow { label, used, resets: w["resetsAt"].as_i64().unwrap_or(0) })
        })
        .collect()
}

pub fn models(r: &Value) -> Vec<ModelInfo> {
    r["data"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|m| !m["hidden"].as_bool().unwrap_or(false))
        .map(|m| ModelInfo {
            id: s(m, "model").into(),
            alias: s(m, "id").into(),
            name: s(m, "displayName").replace('-', " "),
            desc: s(m, "description").into(),
            efforts: m["supportedReasoningEfforts"].as_array().into_iter().flatten().map(|e| s(e, "reasoningEffort").into()).collect(),
        })
        .collect()
}

pub fn skills(r: &Value) -> Vec<SkillRow> {
    let mut rows: Vec<SkillRow> = r["data"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|e| e["skills"].as_array().cloned().unwrap_or_default())
        .map(|k| SkillRow {
            agent: Agent::Codex,
            name: s(&k, "name").into(),
            desc: s(&k, "description").into(),
            path: s(&k, "path").into(),
            scope: if s(&k, "scope") == "repo" { "project".into() } else { s(&k, "scope").into() },
            enabled: k["enabled"].as_bool().unwrap_or(true),
        })
        .collect();
    rows.sort_by_key(|r| r.name.to_lowercase());
    rows
}

fn diffs(changes: &Value) -> Vec<FileDiff> {
    changes
        .as_array()
        .into_iter()
        .flatten()
        .map(|c| {
            let kind = s(&c["kind"], "type");
            let raw = s(c, "diff");
            // Added and deleted files arrive as plain content.
            let diff = match kind {
                "add" | "delete" if !raw.starts_with("@@") => {
                    let (sign, n) = (if kind == "add" { '+' } else { '-' }, raw.lines().count());
                    let head = if kind == "add" { format!("@@ -0,0 +1,{n} @@\n") } else { format!("@@ -1,{n} +0,0 @@\n") };
                    head + &raw.lines().map(|l| format!("{sign}{l}\n")).collect::<String>()
                }
                _ => raw.lines().filter(|l| !l.starts_with("--- ") && !l.starts_with("+++ ")).map(|l| format!("{l}\n")).collect(),
            };
            FileDiff { path: s(c, "path").replace('\\', "/"), kind: kind.into(), diff }
        })
        .collect()
}

fn mcp_text(i: &Value) -> String {
    if let Some(m) = i["error"]["message"].as_str() {
        return m.into();
    }
    i["result"]["content"].as_array().into_iter().flatten().map(|c| c["text"].as_str().unwrap_or("[attachment]")).collect::<Vec<_>>().join("\n")
}

fn item_start(i: &Value, out: &mut Vec<Ev>) {
    let id = s(i, "id").to_string();
    let (name, title, input) = match s(i, "type") {
        "commandExecution" => ("Run".to_string(), shell_inner(s(i, "command")), s(i, "command").to_string()),
        "fileChange" => {
            let d = diffs(&i["changes"]);
            let t = d.iter().map(|d| util::base_name(&d.path)).collect::<Vec<_>>().join(", ");
            ("Edit".into(), t, String::new())
        }
        "mcpToolCall" => (
            format!("{} · {}", s(i, "server"), s(i, "tool").replace('_', " ")),
            i["arguments"].as_object().and_then(|o| o.values().find_map(|v| v.as_str())).unwrap_or("").into(),
            serde_json::to_string_pretty(&i["arguments"]).unwrap_or_default(),
        ),
        "webSearch" => ("Search web".into(), s(i, "query").into(), String::new()),
        "imageView" => ("View image".into(), s(i, "path").into(), String::new()),
        "imageGeneration" => ("Make image".into(), s(i, "revisedPrompt").into(), String::new()),
        "subAgentActivity" => {
            let on = match s(i, "kind") {
                "started" => true,
                "completed" | "interrupted" => false,
                _ => return,
            };
            return out.push(Ev::Subagent(s(i, "agentThreadId").into(), on));
        }
        "collabAgentToolCall" => {
            let n = match s(i, "tool") {
                "wait" => "Wait for subagents",
                "closeAgent" => "Close subagent",
                "listAgents" => "Check subagents",
                "interruptAgent" => "Stop subagent",
                _ => "Subagent",
            };
            (n.into(), s(i, "prompt").into(), String::new())
        }
        "dynamicToolCall" => (s(i, "tool").into(), String::new(), String::new()),
        "contextCompaction" => {
            out.push(Ev::Notice("Older context was summarised to make room.".into(), false));
            return;
        }
        _ => return,
    };
    out.push(Ev::ToolStart { id, name, title: util::one_line(&title, 160), input: util::clip(&input, 8000) });
}

/// `powershell -Command 'x'` is noise; show `x`.
fn shell_inner(c: &str) -> String {
    for k in [" -Command ", " -lc ", " -c "] {
        if let Some((_, r)) = c.split_once(k) {
            return r.trim().trim_matches(['"', '\'']).to_string();
        }
    }
    c.to_string()
}

fn item_done(i: &Value, out: &mut Vec<Ev>) {
    let id = s(i, "id").to_string();
    let status = s(i, "status");
    let ok = !matches!(status, "failed" | "declined");
    let end = |output: String, diffs| Ev::ToolEnd { id: id.clone(), output: util::clip(&output, 20_000), ok, diffs };
    match s(i, "type") {
        "agentMessage" => out.push(Ev::TextDone { id, text: s(i, "text").into() }),
        "plan" => out.push(Ev::TextDone { id, text: s(i, "text").into() }),
        "commandExecution" => {
            let code = i["exitCode"].as_i64();
            let mut o = s(i, "aggregatedOutput").to_string();
            if status == "declined" {
                o = "Declined".into();
            }
            out.push(Ev::ToolEnd { id, output: util::clip(&o, 20_000), ok: ok && code.unwrap_or(0) == 0, diffs: vec![] });
        }
        "fileChange" => out.push(end(if ok { String::new() } else { "Not applied".into() }, if ok { diffs(&i["changes"]) } else { vec![] })),
        "mcpToolCall" => out.push(end(mcp_text(i), vec![])),
        "collabAgentToolCall" => {
            if ok && matches!(s(i, "tool"), "spawnAgent" | "closeAgent" | "interruptAgent") {
                let running = s(i, "tool") == "spawnAgent";
                for id in i["receiverThreadIds"].as_array().into_iter().flatten().filter_map(|t| t.as_str()) {
                    out.push(Ev::Subagent(id.into(),running));
                    if running && let Some(prompt) = i["prompt"].as_str() {
                        out.push(Ev::HelperLabel(id.into(),util::one_line(prompt,90)));
                    }
                }
            }
            out.push(end(String::new(), vec![]));
        }
        "webSearch" | "imageView" | "dynamicToolCall" => out.push(end(String::new(), vec![])),
        "imageGeneration" => out.push(end(s(i, "savedPath").into(), vec![])),
        _ => {}
    }
}

fn notification(m: &str, p: &Value, out: &mut Vec<Ev>) {
    let id = s(p, "itemId").to_string();
    let delta = s(p, "delta").to_string();
    match m {
        "turn/started" => out.push(Ev::TurnStarted(s(&p["turn"], "id").into())),
        "turn/completed" => {
            let t = &p["turn"];
            out.push(Ev::TurnDone {
                error: (s(t, "status") == "failed").then(|| {
                    t["error"]["message"].as_str().unwrap_or("The turn failed.").to_string()
                }),
            });
        }
        "item/started" => item_start(&p["item"], out),
        "item/completed" => item_done(&p["item"], out),
        "item/agentMessage/delta" | "item/plan/delta" => out.push(Ev::TextDelta { id, text: delta }),
        "item/reasoning/summaryTextDelta" => out.push(Ev::ThinkDelta { id: format!("{id}:{}", p["summaryIndex"]), text: delta }),
        "item/commandExecution/outputDelta" | "item/fileChange/outputDelta" => out.push(Ev::ToolDelta { id, text: delta }),
        "item/mcpToolCall/progress" => out.push(Ev::ToolDelta { id, text: format!("{}\n", s(p, "message")) }),
        "turn/plan/updated" => out.push(Ev::Todos(
            p["plan"].as_array().into_iter().flatten().map(|x| (s(x, "step").into(), if s(x, "status") == "inProgress" { "in_progress".into() } else { s(x, "status").into() })).collect(),
        )),
        "thread/tokenUsage/updated" => {
            let u = &p["tokenUsage"];
            let n = |k: &str| u["last"][k].as_u64().unwrap_or(0);
            out.push(Ev::Context { used: n("totalTokens"), max: u["modelContextWindow"].as_u64().unwrap_or(0) });
            out.push(Ev::Spent { model: String::new(), input: n("inputTokens"), cached: n("cachedInputTokens"), output: n("outputTokens") });
        }
        "error" => {
            let retry = p["willRetry"].as_bool().unwrap_or(false);
            // A final error also arrives with turn/completed, so only show retries here.
            if retry {
                out.push(Ev::Notice(format!("{} Retrying…", s(&p["error"], "message")), false));
            }
        }
        "warning" | "guardianWarning" => out.push(Ev::Notice(s(p, "message").into(), false)),
        "serverRequest/resolved" => out.push(Ev::ApprovalGone(p["requestId"].clone())),
        "model/rerouted" => {
            out.push(Ev::Served(s(p, "toModel").into()));
            out.push(Ev::Notice(format!("{} was not available for this turn, so {} answered.", s(p, "fromModel"), s(p, "toModel")), false));
        }
        _ => {}
    }
}

fn request(m: &str, v: &Value, out: &mut Vec<Ev>) {
    let p = &v["params"];
    let mut a = Approval { agent: Agent::Codex, req: v["id"].clone(), method: m.into(), title: String::new(), detail: String::new(), raw: p.clone(), questions: vec![] };
    match m {
        "item/commandExecution/requestApproval" => {
            a.title = format!("Run {}", util::one_line(&shell_inner(s(p, "command")), 120));
            a.detail = [s(p, "reason"), s(p, "command")].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join("\n\n");
        }
        "item/fileChange/requestApproval" => {
            a.title = "Apply file changes".into();
            a.detail = [s(p, "reason"), s(p, "grantRoot")].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join("\n");
        }
        "item/permissions/requestApproval" => {
            a.title = "Use more permissions".into();
            a.detail = format!("{}\n{}", s(p, "reason"), serde_json::to_string_pretty(&p["permissions"]).unwrap_or_default());
        }
        "mcpServer/elicitation/request" => {
            a.title = format!("Answer {}", p["serverName"].as_str().unwrap_or("a tool server"));
            a.detail = [s(p, "message"), s(p, "url")].iter().filter(|x| !x.is_empty()).copied().collect::<Vec<_>>().join("\n");
        }
        "item/tool/requestUserInput" => {
            a.title = "Question".into();
            for q in p["questions"].as_array().into_iter().flatten() {
                a.questions.push(Question {
                    id: s(q, "id").into(),
                    text: s(q, "question").into(),
                    options: q["options"].as_array().into_iter().flatten().map(|o| (s(o, "label").into(), s(o, "description").into())).collect(),
                    multi: false,
                    picked: vec![],
                    other: String::new(),
                });
            }
        }
        "execCommandApproval" | "applyPatchApproval" => {
            a.title = "Allow this action".into();
            a.detail = serde_json::to_string_pretty(p).unwrap_or_default();
        }
        // Anything we cannot present to the user is refused by the engine.
        _ => a.title = String::new(),
    }
    out.push(Ev::Approval(Box::new(a)));
}

/// Configured servers, from the CLI's own listing. Environment is never read out.
pub fn mcp_rows(exe: &Path) -> Vec<McpRow> {
    let Ok(t) = util::run_capture(exe, &["mcp", "list", "--json"], None) else { return vec![] };
    let Ok(v) = serde_json::from_str::<Value>(&t) else { return vec![] };
    let bundled = ["codex_app", "cua_repl", "node_repl"];
    v.as_array()
        .into_iter()
        .flatten()
        .map(|m| {
            let tr = &m["transport"];
            McpRow {
                agent: Agent::Codex,
                name: s(m, "name").into(),
                target: crate::claude::mcp_target(tr),
                enabled: m["enabled"].as_bool().unwrap_or(true),
                status: s(m, "auth_status").replace('_', " "),
                managed: bundled.contains(&s(m, "name")),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn subagent_events_ignore_failed_spawns_and_handle_close() {
        let mut events = vec![];
        for (tool, status) in [("spawnAgent","failed"), ("spawnAgent","completed"), ("closeAgent","completed")] {
            item_done(&json!({"type":"collabAgentToolCall","tool":tool,"status":status,"receiverThreadIds":["child"]}), &mut events);
        }
        let states: Vec<_> = events.iter().filter_map(|ev| match ev {
            Ev::Subagent(_, on) => Some(*on), _ => None,
        }).collect();
        assert_eq!(states, [true, false]);
    }
    #[test]
    fn policies() {
        assert_eq!(policy("full"), ("never", "danger-full-access"));
        assert_eq!(policy("read").1, "read-only");
        // An unknown value must never mean unrestricted.
        assert_eq!(policy("???"), ("on-request", "workspace-write"));
    }
    #[test]
    fn added_file_content_becomes_a_diff() {
        let d = diffs(&json!([{"path":"a\\b.txt","kind":{"type":"add"},"diff":"x\ny\n"}]));
        assert_eq!(d[0].path, "a/b.txt");
        assert_eq!(d[0].counts(), (2, 0));
    }
    #[test]
    fn limit_labels() {
        let l = limits(&json!({"primary":{"usedPercent":45,"windowDurationMins":300,"resetsAt":5},"secondary":{"usedPercent":15,"windowDurationMins":10080,"resetsAt":6}}));
        assert_eq!((l[0].label.as_str(), l[1].label.as_str()), ("5-hour window", "Weekly"));
    }
    #[test]
    fn shell_wrapper_is_hidden() {
        assert_eq!(shell_inner("\"C:\\pwsh.exe\" -Command 'ls -la'"), "ls -la");
    }
    #[test]
    fn unknown_request_has_no_title() {
        let mut o = vec![];
        request("attestation/generate", &json!({"id":3,"params":{}}), &mut o);
        assert!(matches!(&o[0], Ev::Approval(a) if a.title.is_empty()));
    }
}
