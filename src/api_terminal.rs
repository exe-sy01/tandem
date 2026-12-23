//! Direct API commands are never exposed on the shared MCP bridge.
use super::*;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

const NAME: &str = "project_terminal";
const SHELL: &str = if cfg!(windows) {
    "Windows PowerShell"
} else {
    "sh"
};

pub(super) fn tool() -> Value {
    json!({
        "name": NAME,
        "description": format!("Run one noninteractive {SHELL} command in the current project to build, test or inspect changes. Each command starts a fresh shell. Returns exit_code, stdout and stderr. Do not run background services or request credentials."),
        "inputSchema":{"type":"object","properties":{
            "command":{"type":"string","minLength":1,"maxLength":3000},
            "timeout_seconds":{"type":"integer","minimum":1,"maximum":1800,"default":600}
        },"required":["command"],"additionalProperties":false}
    })
}

#[derive(PartialEq, Eq, Clone)]
struct Scope {
    chat: String,
    root: PathBuf,
    model: String,
}

struct Pending {
    id: Value,
    scope: Scope,
    run: u64,
    command: String,
    timeout: Duration,
    reply: Sender<Value>,
}

#[derive(Default)]
pub(super) struct Terminal {
    trusted: Option<Scope>,
    pending: Option<Pending>,
    cancel: Option<Arc<AtomicBool>>,
}

impl Terminal {
    pub(super) fn finish(&mut self, revoke: bool) {
        if revoke {
            self.trusted = None;
        }
        if let Some(cancel) = self.cancel.take() {
            cancel.store(true, Ordering::Release);
        }
        if let Some(p) = self.pending.take() {
            let _ = p.reply.send(json!({"error":"Terminal request cancelled"}));
        }
    }

    fn start(&mut self, pending: Pending) {
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel = Some(cancel.clone());
        std::thread::spawn(move || {
            let result = run_for_chat(
                &pending.scope.chat,
                &pending.scope.root,
                &pending.command,
                pending.timeout,
                &cancel,
            )
            .unwrap_or_else(|err| json!({"error":err.to_string()}));
            let _ = pending.reply.send(result);
        });
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.finish(true);
    }
}

impl Session {
    pub(super) fn revoke_terminal(&mut self, agent: Agent) {
        let terminal = &mut self.run[agent.i()].terminal;
        if terminal.pending.is_some() {
            self.approvals
                .retain(|p| p.agent != agent || p.method != NAME);
        }
        terminal.finish(true);
    }
}

impl Engine {
    pub fn revoke_api_terminal(&mut self, agent: Agent) {
        for session in &mut self.sessions {
            session.revoke_terminal(agent);
        }
    }

    fn terminal_scope(&self, i: usize, agent: Agent) -> Option<Scope> {
        let s = &self.sessions[i];
        let run = &s.run[agent.i()];
        if agent.api().is_none()
            || !s.busy(agent)
            || run.stopping
            || !s.api_writable(agent)
            || util::design_preview()
            || self.set.api_terminal_off.contains(&agent)
            || self.set.api_text_only.contains(&agent)
            || !self.set.enabled_connections.contains(&agent)
        {
            return None;
        }
        let root = run.api_root.as_ref()?;
        if std::fs::canonicalize(s.cwd_of(agent)).ok()?.as_path() != root {
            return None;
        }
        Some(Scope {
            chat: s.id.clone(),
            root: root.clone(),
            model: run.model_live.clone(),
        })
    }

    pub(super) fn request_terminal(&mut self, i: usize, request: HubReq) {
        let a = request.agent;
        let Some(scope) = self.terminal_scope(i, a) else {
            let _ = request
                .reply
                .send(json!({"error":"Terminal access is off or this turn is read-only"}));
            return;
        };
        let cmd = request.args["command"].as_str().unwrap_or("").trim();
        if cmd.is_empty() || cmd.chars().count() > 3000 || cmd.contains('\0') {
            let _ = request
                .reply
                .send(json!({"error":"Supply a command of 1 to 3000 characters"}));
            return;
        }
        let seconds = request.args["timeout_seconds"]
            .as_u64()
            .unwrap_or(600)
            .clamp(1, 1800);
        let r = &mut self.sessions[i].run[a.i()];
        let term = &mut r.terminal;
        if term.pending.is_some() {
            let _ = request
                .reply
                .send(json!({"error":"A command is already awaiting approval"}));
            return;
        }
        let pending = Pending {
            id: json!(uuid::Uuid::new_v4().to_string()),
            scope,
            run: r.run,
            command: cmd.to_string(),
            timeout: Duration::from_secs(seconds),
            reply: request.reply,
        };
        if term.trusted.as_ref() == Some(&pending.scope) {
            term.start(pending);
            return;
        }
        term.trusted = None;
        let approval = Approval {
            agent: a,
            req: pending.id.clone(),
            method: NAME.into(),
            title: format!(
                "Run {SHELL} in {} · {seconds}s limit. Commands run as you, can access other folders and return output to the provider.",
                pending.scope.root.display()
            ),
            detail: pending.command.clone(),
            raw: Value::Null,
            questions: vec![],
        };
        term.pending = Some(pending);
        self.event(i, a, Ev::Approval(Box::new(approval)));
    }

    pub(super) fn answer_terminal(&mut self, i: usize, approval: &Approval, decision: &Decision) {
        let agent = approval.agent;
        let scope = self.terminal_scope(i, agent);
        let r = &mut self.sessions[i].run[agent.i()];
        let term = &mut r.terminal;
        if !term.pending.as_ref().is_some_and(|p| p.id == approval.req) {
            return;
        }
        let Some(pending) = term.pending.take() else {
            return;
        };
        if scope.as_ref() != Some(&pending.scope)
            || r.run != pending.run
            || !matches!(decision, Decision::Allow | Decision::AllowSession)
        {
            let _ = pending.reply.send(json!({"error":"Command denied or access changed. Do not retry without user direction."}));
            return;
        }
        if matches!(decision, Decision::AllowSession) {
            term.trusted = Some(pending.scope.clone());
        }
        term.start(pending);
    }
}

#[cfg(test)]
fn run(root: &Path, command: &str, timeout: Duration, cancel: &AtomicBool) -> std::io::Result<Value> {
    run_for_chat("test", root, command, timeout, cancel)
}

fn run_for_chat(
    chat: &str,
    root: &Path,
    command: &str,
    timeout: Duration,
    cancel: &AtomicBool,
) -> std::io::Result<Value> {
    #[cfg(windows)]
    let mut cmd = {
        let exe =
            PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()))
                .join("System32/WindowsPowerShell/v1.0/powershell.exe");
        let mut cmd = Command::new(exe);
        cmd.args(["-NoLogo", "-NoProfile", "-NonInteractive", "-Command"]);
        cmd.arg(format!("[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)\n{command}\nif (!$?) {{ if ($LASTEXITCODE) {{ exit $LASTEXITCODE }} else {{ exit 1 }} }}"));
        cmd
    };
    #[cfg(not(windows))]
    let mut cmd = {
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", command]);
        cmd
    };
    crate::timelapse::configure(&mut cmd, chat);
    util::own_group(&mut cmd);
    util::quiet(&mut cmd)
        .current_dir(root)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for (key, _) in std::env::vars_os() {
        let name = key.to_string_lossy().to_ascii_uppercase();
        if [
            "TOKEN",
            "PASSWORD",
            "SECRET",
            "API_KEY",
            "PRIVATE_KEY",
            "CREDENTIAL",
        ]
        .iter()
        .any(|k| name.contains(k))
        {
            cmd.env_remove(key);
        }
    }
    if cancel.load(Ordering::Acquire) || root.canonicalize()? != root {
        return Err(std::io::Error::other("Command cancelled or project moved"));
    }
    let start = Instant::now();
    let child = cmd.spawn()?;
    util::adopt(&child);
    let output = util::wait_cancellable(child, start + timeout, Some(16000), || {
        cancel.load(Ordering::Acquire)
    })?;
    let mut reply = json!({
        "exit_code":output.status.code(),
        "stdout":String::from_utf8_lossy(&output.stdout),
        "stderr":String::from_utf8_lossy(&output.stderr),
        "elapsed_ms":start.elapsed().as_millis()
    });
    if !output.status.success() {
        reply["error"] = json!(format!("Command failed with {}", output.status));
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminal_builds_and_tests_a_project() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        std::fs::create_dir(root.join("src")).unwrap();
        std::fs::write(
            root.join("Cargo.toml"),
            "[package]\nname='terminal_fixture'\nversion='0.1.0'\nedition='2024'\n",
        )
        .unwrap();
        std::fs::write(
            root.join("src/lib.rs"),
            "#[test] fn adds() { assert_eq!(1+2,3); }",
        )
        .unwrap();
        for action in ["build", "test"] {
            let command = format!("cargo {action} --offline --target-dir out");
            let result = run(
                &root,
                &command,
                Duration::from_secs(90),
                &AtomicBool::new(false),
            )
            .unwrap();
            assert_eq!(result["exit_code"], 0, "{result}");
            if action == "test" {
                assert!(
                    result["stdout"].as_str().unwrap().contains("1 passed"),
                    "{result}"
                );
            }
        }
    }

    #[test]
    fn command_timeout_and_cancellation() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let sleep = if cfg!(windows) {
            "Start-Sleep -Seconds 20"
        } else {
            "sleep 20"
        };
        let error = run(
            &root,
            sleep,
            Duration::from_millis(400),
            &AtomicBool::new(false),
        )
        .unwrap_err();
        assert_eq!(error.kind(), std::io::ErrorKind::TimedOut);
        let cancel = Arc::new(AtomicBool::new(false));
        let flag = cancel.clone();
        let worker = std::thread::spawn(move || run(&root, sleep, Duration::from_secs(30), &flag));
        std::thread::sleep(Duration::from_millis(600));
        cancel.store(true, Ordering::Release);
        assert_eq!(
            worker.join().unwrap().unwrap_err().kind(),
            std::io::ErrorKind::Interrupted
        );
    }
}
