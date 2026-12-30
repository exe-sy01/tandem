use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::time::{Duration, Instant};

/// Prepare a background child: no console window, and no inherited API keys.
/// Every agent must authenticate through the user's own subscription login, so
/// every variable that could switch them to metered API billing is dropped.
pub fn quiet(cmd: &mut Command) -> &mut Command {
    hidden(cmd);
    for (k, _) in std::env::vars_os() {
        if is_billing_or_host_var(&k.to_string_lossy()) { cmd.env_remove(k); }
    }
    cmd
}

pub fn hidden(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

pub fn is_billing_or_host_var(k: &str) -> bool {
    let u = k.to_ascii_uppercase();
    if u == "CLAUDE_CONFIG_DIR" || u == "CODEX_HOME" || u == "GROK_HOME" {
        return false;
    }
    u.starts_with("ANTHROPIC_")
        || u.starts_with("CLAUDE_")
        || u == "CLAUDECODE"
        || u.starts_with("OPENAI_")
        || u == "CODEX_API_KEY"
        || u == "CODEX_ACCESS_TOKEN"
        || u.starts_with("XAI_")
        || u == "JAILBROKENAI_API_KEY"
        || u == "GEMINI_API_KEY"
        || u == "GOOGLE_API_KEY"
        || u.starts_with("GOOGLE_GENAI_")
        || u.starts_with("GROK_")
        || u.starts_with("CURSOR_API_")
        || u == "CURSOR_AUTH_TOKEN"
}

#[cfg(windows)]
mod job {
    use std::sync::OnceLock;
    use windows_sys::Win32::Foundation::HANDLE;
    use windows_sys::Win32::System::JobObjects::*;
    static JOB: OnceLock<usize> = OnceLock::new();

    /// Children join a kill-on-close job, so nothing outlives the app, even on a crash.
    pub fn adopt(handle: *mut std::ffi::c_void) {
        unsafe {
            let job = *JOB.get_or_init(|| {
                let j = CreateJobObjectW(std::ptr::null(), std::ptr::null());
                let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
                info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                SetInformationJobObject(
                    j,
                    JobObjectExtendedLimitInformation,
                    &info as *const _ as *const _,
                    std::mem::size_of_val(&info) as u32,
                );
                j as usize
            });
            AssignProcessToJobObject(job as HANDLE, handle as HANDLE);
        }
    }
}

pub fn adopt(child: &Child) {
    #[cfg(windows)]
    {
        use std::os::windows::io::AsRawHandle;
        job::adopt(child.as_raw_handle());
    }
    #[cfg(not(windows))]
    let _ = child;
}

/// Put a child process in its own process group on Unix so `kill_tree` can stop
/// the whole tree (for example `sh -c` or Chromium subprocesses).
pub fn own_group(cmd: &mut Command) -> &mut Command {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    cmd
}

pub fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        let _ = quiet(Command::new("taskkill").args(["/F", "/T", "/PID", &child.id().to_string()]))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let pid = child.id() as libc::pid_t;
        if pid > 0 {
            // Only signal a process group if this child is its own group leader.
            // SAFETY: getpgid/kill are plain POSIX calls with validated pid > 0.
            unsafe {
                if libc::getpgid(pid) == pid {
                    libc::kill(-pid, libc::SIGKILL);
                }
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Drain both pipes while the process runs, keeping the deadline even if a descendant holds a pipe open.
pub fn wait_with_deadline(child: Child, deadline: Instant) -> std::io::Result<std::process::Output> {
    wait_with_deadline_limited(child, deadline, None)
}

pub fn wait_with_deadline_limited(child: Child, deadline: Instant, limit: Option<usize>) -> std::io::Result<std::process::Output> {
    wait_cancellable(child, deadline, limit, || false)
}

pub fn wait_cancellable(mut child: Child, deadline: Instant, limit: Option<usize>, cancelled: impl Fn() -> bool) -> std::io::Result<std::process::Output> {
    use std::io::{Error, ErrorKind, Read};
    use std::sync::mpsc::{Receiver, RecvTimeoutError, sync_channel};

    fn drain_pipe(mut pipe: impl Read + Send + 'static, limit: Option<usize>) -> Receiver<std::io::Result<Vec<u8>>> {
        let (tx, rx) = sync_channel(1);
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let result = if let Some(limit) = limit {
                pipe.by_ref().take(limit as u64).read_to_end(&mut bytes)
                    .and_then(|_| std::io::copy(&mut pipe, &mut std::io::sink())).map(|rest| {
                        if rest > 0 { bytes.extend_from_slice(b"\n[output truncated]\n"); }
                        bytes
                    })
            } else {
                pipe.read_to_end(&mut bytes).map(|_| bytes)
            };
            let _ = tx.send(result);
        });
        rx
    }

    let stdout = drain_pipe(child.stdout.take().expect("stdout must be piped"), limit);
    let stderr = drain_pipe(child.stderr.take().expect("stderr must be piped"), limit);
    let status = loop {
        if cancelled() {
            kill_tree(&mut child);
            return Err(Error::new(ErrorKind::Interrupted, "Command cancelled"));
        }
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(15)),
            Ok(None) => {
                kill_tree(&mut child);
                return Err(Error::new(ErrorKind::TimedOut, "The program exceeded its time limit"));
            }
            Err(error) => {
                kill_tree(&mut child);
                return Err(error);
            }
        }
    };
    let read = |rx: Receiver<std::io::Result<Vec<u8>>>| {
        loop {
            if cancelled() { return Err(Error::new(ErrorKind::Interrupted, "Command cancelled")); }
            let wait = deadline.saturating_duration_since(Instant::now()).min(Duration::from_millis(100));
            match rx.recv_timeout(wait) {
                Ok(data) => return data,
                Err(RecvTimeoutError::Timeout) if Instant::now() < deadline => continue,
                Err(RecvTimeoutError::Timeout) => return Err(Error::new(ErrorKind::TimedOut, "The program did not close its output")),
                Err(RecvTimeoutError::Disconnected) => return Err(Error::new(ErrorKind::BrokenPipe, "Could not read program output")),
            }
        }
    };
    Ok(std::process::Output { status, stdout: read(stdout)?, stderr: read(stderr)? })
}

pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| is_executable(p))
}

fn is_executable(p: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(p) else { return false };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Normalize a path string for grouping/comparison: case-insensitive on Windows,
/// case-sensitive on Unix.
pub fn norm_path(s: &str) -> String {
    let p = s.replace('\\', "/");
    let trimmed = p.trim_end_matches('/');
    let out = if trimmed.is_empty() && !p.is_empty() { "/" } else { trimmed };
    if cfg!(windows) { out.to_lowercase() } else { out.to_string() }
}

/// Default interactive shell for new terminal tabs.
pub fn default_shell() -> String {
    #[cfg(windows)]
    {
        "powershell.exe".into()
    }
    #[cfg(not(windows))]
    {
        if let Some(shell) = std::env::var_os("SHELL") {
            let p = PathBuf::from(&shell);
            if p.is_absolute() && is_executable(&p) {
                return p.to_string_lossy().into_owned();
            }
        }
        if which("bash").is_some() { "bash".into() } else { "/bin/sh".into() }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Cli {
    pub path: PathBuf,
    pub version: String,
    /// Where it came from, in words.
    pub source: &'static str,
}

/// Folders of Store apps, which move with every update.
fn store_apps(prefix: &str) -> Vec<PathBuf> {
    if !cfg!(windows) {
        return vec![];
    }
    let key = r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    let out = run_capture_until(Path::new("reg.exe"), &["query", key], None, Some(Instant::now() + Duration::from_secs(5))).unwrap_or_default();
    out.lines()
        .filter_map(|l| l.trim().rsplit('\\').next())
        .filter(|n| n.starts_with(prefix))
        .map(|n| PathBuf::from(r"C:\Program Files\WindowsApps").join(n))
        .collect()
}

/// Folders on the PATH as Windows has it now. A running program keeps the one it started with,
/// so it misses anything installed since.
fn current_path() -> Vec<PathBuf> {
    if !cfg!(windows) { return vec![]; }
    [r"HKCU\Environment", r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Environment"].into_iter().flat_map(|key| {
        let out = run_capture_until(Path::new("reg.exe"), &["query", key, "/v", "Path"], None, Some(Instant::now() + Duration::from_secs(5))).unwrap_or_default();
        path_value(&out).split(';').filter(|d| !d.trim().is_empty()).map(|d| PathBuf::from(expand(d.trim()))).collect::<Vec<_>>()
    }).collect()
}
/// The value in "    Path    REG_EXPAND_SZ    C:\one;C:\two".
fn path_value(out: &str) -> &str {
    out.lines().find_map(|l| l.split_once("REG_EXPAND_SZ").or_else(|| l.split_once("REG_SZ"))).map_or("", |(_, v)| v.trim())
}
/// Fill in "%NAME%" from the environment.
fn expand(s: &str) -> String {
    let mut parts = s.split('%');
    let mut out = parts.next().unwrap_or_default().to_owned();
    while let Some(name) = parts.next() {
        match (std::env::var(name), parts.next()) {
            (Ok(v), Some(rest)) => { out += &v; out += rest; }
            (_, rest) => { out += "%"; out += name; if let Some(rest) = rest { out += "%"; out += rest; } }
        }
    }
    out
}
fn installed(name: &str) -> Option<PathBuf> {
    which(name).or_else(|| current_path().into_iter().map(|d| d.join(name)).find(|p| p.is_file()))
}

/// The file to run for an agent, where that is a single program.
fn program_file(a: crate::model::Agent) -> Option<String> {
    use crate::model::Agent;
    let name = match a {
        Agent::Claude => "claude", Agent::Codex => "codex", Agent::Grok => "grok",
        Agent::OpenCode | Agent::OpenCode2 => "opencode", Agent::Copilot => "copilot", Agent::Antigravity => "agy",
        Agent::Kiro => "kiro-cli", Agent::Vibe => "vibe-acp", Agent::Kimi => "kimi", _ => return None,
    };
    Some(if cfg!(windows) { format!("{name}.exe") } else { name.into() })
}
/// The program at a path the user gave: the file itself, or the folder it is in. Quotes are fine.
pub fn program_at(a: crate::model::Agent, typed: &str) -> Option<PathBuf> {
    let p = PathBuf::from(typed.trim().trim_matches('"'));
    if p.is_file() { return Some(p); }
    let name = program_file(a)?;
    [p.join(&name), p.join("bin").join(&name)].into_iter().find(|p| p.is_file())
}

fn candidates(a: crate::model::Agent) -> Vec<(PathBuf, &'static str)> {
    use crate::model::Agent;
    let mut v: Vec<(PathBuf, &'static str)> = vec![];
    let ext = |n: &str| if cfg!(windows) { format!("{n}.exe") } else { n.to_string() };
    match a {
        Agent::Claude => {
            let exe = ext("claude");
            if let Some(h) = dirs::home_dir() {
                v.push((h.join(".local").join("bin").join(&exe), "Claude Code"));
            }
            v.extend(installed(&exe).map(|p| (p, "Claude Code")));
            if cfg!(windows) {
                let mut roots: Vec<PathBuf> = dirs::data_dir().into_iter().map(|d| d.join("Claude").join("claude-code")).collect();
                if let Some(l) = dirs::data_local_dir() {
                    for e in std::fs::read_dir(l.join("Packages")).into_iter().flatten().flatten() {
                        if e.file_name().to_string_lossy().starts_with("Claude_") {
                            roots.push(e.path().join("LocalCache").join("Roaming").join("Claude").join("claude-code"));
                        }
                    }
                }
                for r in roots {
                    // <version>/claude.exe, or <version>/<build>/claude.exe
                    for e in std::fs::read_dir(r).into_iter().flatten().flatten() {
                        v.push((e.path().join(&exe), "Claude desktop app"));
                        for f in std::fs::read_dir(e.path()).into_iter().flatten().flatten() {
                            v.push((f.path().join(&exe), "Claude desktop app"));
                        }
                    }
                }
            }
        }
        Agent::Codex => {
            let exe = ext("codex");
            if let Some(l) = dirs::data_local_dir() {
                v.push((l.join("Programs").join("OpenAI").join("Codex").join("bin").join(&exe), "Codex CLI"));
            }
            v.extend(installed(&exe).map(|p| (p, "Codex CLI")));
            v.extend(store_apps("OpenAI.Codex_").into_iter().map(|p| (p.join("app").join("resources").join(&exe), "Codex desktop app")));
        }
        Agent::Grok => {
            let exe = ext("grok");
            if let Some(h) = dirs::home_dir() {
                v.push((h.join(".grok").join("bin").join(&exe), "Grok CLI"));
            }
            v.extend(installed(&exe).map(|p| (p, "Grok CLI")));
        }
        Agent::GeminiCli => {
            // Installed with npm: Node runs its script.
            if let Some(d) = dirs::data_dir() {
                v.push((d.join("npm").join("node_modules").join("@google").join("gemini-cli").join("bundle").join("gemini.js"), "Gemini CLI"));
            }
        }
        a if a.connection() => {
            let Some(exe) = program_file(a) else { return v };
            v.extend(installed(&exe).map(|p| (p, a.program())));
            // Google's installer puts it here, and adds it to the PATH only for new terminals.
            if a == Agent::Antigravity && let Some(l) = dirs::data_local_dir() {
                v.push((l.join("agy").join("bin").join(&exe), "Antigravity CLI"));
            }
            if a == Agent::Kimi && let Some(home) = dirs::home_dir() {
                v.push((home.join(".kimi-code").join("bin").join(&exe), "Kimi Code"));
            }
            if let Some(home) = dirs::home_dir() {
                v.push((home.join(".local/bin").join(&exe), a.program()));
            }
            if a.api_catalog() && let Some(root) = dirs::data_dir() {
                v.push((root.join("npm/node_modules/opencode-ai/bin").join(&exe), a.program()));
            }
        }
        _ if a != Agent::Cursor => {}
        _ => {
            v.extend(cursor_scripts().into_iter().map(|p| (p, "Cursor CLI")));
            if !cfg!(windows) {
                v.extend(which("cursor-agent").map(|p| (p, "Cursor CLI")));
            }
        }
    }
    v
}

/// Cursor keeps each version in a folder of its own: Node and a script.
fn cursor_scripts() -> Vec<PathBuf> {
    let Some(l) = dirs::data_local_dir() else { return vec![] };
    let mut v: Vec<PathBuf> = std::fs::read_dir(l.join("cursor-agent").join("versions")).into_iter().flatten().flatten().map(|e| e.path().join("index.js")).filter(|p| p.is_file()).collect();
    v.sort();
    v.reverse();
    v
}
/// The newest Cursor, for when an update removed the one in use.
pub fn cursor_newest() -> Option<PathBuf> {
    cursor_scripts().into_iter().next()
}

/// What to actually run for a program: itself, or the Node beside a script.
pub fn argv(p: &Path) -> (PathBuf, Vec<String>) {
    if p.extension().is_some_and(|e| e == "js") {
        let name = if cfg!(windows) { "node.exe" } else { "node" };
        // Cursor brings its own Node; npm programs use the one on the PATH.
        let beside = p.with_file_name(name);
        let node = if beside.is_file() { beside } else { which(name).unwrap_or(beside) };
        return (node, vec![p.to_string_lossy().to_string()]);
    }
    (p.to_path_buf(), vec![])
}
pub fn command(p: &Path) -> Command {
    let (exe, first) = argv(p);
    let mut c = Command::new(exe);
    c.args(first);
    c
}

/// Every installed copy, newest first. Runs each one briefly, so call it off the UI thread.
pub fn detect(a: crate::model::Agent) -> Vec<Cli> {
    let mut out: Vec<Cli> = vec![];
    let flat = |p: &Path| norm_path(&p.to_string_lossy());
    for (p, source) in candidates(a) {
        if !p.is_file() || out.iter().any(|c| flat(&c.path) == flat(&p)) {
            continue;
        }
        // Some standalone ACP entry points do not support a version command.
        if a == crate::model::Agent::Vibe {
            out.push(Cli {path:p, version:String::new(), source});
            continue;
        }
        // One that cannot be run from here is no use, however new it is.
        let Ok(s) = run_capture_until(&p, &["--version"], None, Some(Instant::now() + Duration::from_secs(4))) else { continue };
        if let Some(version) = s.split_whitespace().find(|w| w.starts_with(|c: char| c.is_ascii_digit())) {
            out.push(Cli { path: p, version: version.into(), source });
        }
    }
    out.sort_by_key(|c| std::cmp::Reverse(version_key(&c.version)));
    out
}

/// Sortable form of "0.171.0-alpha.13.2". A pre-release ranks just below its release.
pub fn version_key(v: &str) -> (Vec<u64>, u8, Vec<u64>) {
    let (core, pre) = v.split_once('-').map_or((v, None), |(c, p)| (c, Some(p)));
    let nums = |s: &str| s.split('.').filter_map(|x| x.parse().ok()).collect::<Vec<u64>>();
    (nums(core), pre.is_none() as u8, pre.map(nums).unwrap_or_default())
}

pub fn find_chrome(custom: &str) -> Option<PathBuf> {
    if !custom.trim().is_empty() {
        return Some(PathBuf::from(custom.trim())).filter(|p| is_executable(p));
    }
    #[cfg(windows)]
    {
        let mut c: Vec<PathBuf> = vec![];
        for v in ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"] {
            if let Some(b) = std::env::var_os(v) {
                let b = PathBuf::from(b);
                c.push(b.join("Google/Chrome/Application/chrome.exe"));
                c.push(b.join("Microsoft/Edge/Application/msedge.exe"));
                c.push(b.join("BraveSoftware/Brave-Browser/Application/brave.exe"));
                c.push(b.join("Chromium/Application/chrome.exe"));
            }
        }
        c.sort_by_key(|p| !p.ends_with("chrome.exe"));
        c.into_iter().find(|p| p.is_file()).or_else(|| which("google-chrome")).or_else(|| which("chromium"))
    }
    #[cfg(not(windows))]
    {
        const NAMES: &[&str] = &[
            "google-chrome",
            "google-chrome-stable",
            "chromium",
            "chromium-browser",
            "brave-browser",
            "brave",
            "microsoft-edge",
            "microsoft-edge-stable",
        ];
        NAMES.iter().find_map(|n| which(n))
    }
}

pub fn design_preview() -> bool {
    static PREVIEW: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *PREVIEW.get_or_init(|| std::env::args_os().any(|arg| arg == "--design-preview"))
}

fn use_isolated_data_root() -> bool {
    cfg!(windows) || cfg!(test) || design_preview() || std::env::var_os("TANDEM_DATA").is_some()
}

fn app_dir_name() -> &'static str {
    if cfg!(windows) { "Tandem" } else { "tandem" }
}

pub fn data_dir() -> PathBuf {
    // Tests never touch the user's own chats, settings or snapshots.
    #[cfg(test)]
    let default = || std::env::temp_dir().join("tandem-tests");
    #[cfg(not(test))]
    let default = || dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join(app_dir_name());
    let d = std::env::var_os("TANDEM_DATA").map(PathBuf::from).unwrap_or_else(default);
    let d = if design_preview() { d.join("design-preview") } else { d };
    let _ = std::fs::create_dir_all(&d);
    d
}

/// User configuration directory (`$XDG_CONFIG_HOME/tandem` on Linux).
/// Keeps everything under `data_dir()` on Windows, tests, Design Preview, or `TANDEM_DATA`.
pub fn config_dir() -> PathBuf {
    if use_isolated_data_root() {
        return data_dir();
    }
    let d = dirs::config_dir().unwrap_or_else(data_dir).join(app_dir_name());
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Disposable cache directory (`$XDG_CACHE_HOME/tandem` on Linux).
/// Keeps everything under `data_dir()` on Windows, tests, Design Preview, or `TANDEM_DATA`.
pub fn cache_dir() -> PathBuf {
    if use_isolated_data_root() {
        return data_dir();
    }
    let d = dirs::cache_dir().unwrap_or_else(data_dir).join(app_dir_name());
    let _ = std::fs::create_dir_all(&d);
    d
}

/// Runtime state/log directory (`$XDG_STATE_HOME/tandem` on Linux).
/// Keeps everything under `data_dir()` on Windows, tests, Design Preview, or `TANDEM_DATA`.
pub fn state_dir() -> PathBuf {
    if use_isolated_data_root() {
        return data_dir();
    }
    let d = dirs::state_dir().unwrap_or_else(data_dir).join(app_dir_name());
    let _ = std::fs::create_dir_all(&d);
    d
}

/// The folder conversations run in. It holds nothing, so there is nothing of the user's to touch.
pub fn talk_dir() -> String {
    let d = data_dir().join("talk");
    let _ = std::fs::create_dir_all(&d);
    d.to_string_lossy().to_string()
}
pub fn is_talk_dir(p: &str) -> bool {
    // Drawing a project name must not create or check directories on every frame.
    static TALK: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    norm_path(p) == *TALK.get_or_init(|| norm_path(&data_dir().join("talk").to_string_lossy()))
}
/// What a chat's folder is called in the sidebar and title bar.
pub fn place(cwd: &str) -> String {
    if is_talk_dir(cwd) { "Conversations".into() } else { base_name(cwd) }
}

pub fn now() -> i64 {
    chrono::Utc::now().timestamp()
}

pub fn ago(ts: i64) -> String {
    let d = (now() - ts).max(0);
    match d {
        0..=59 => "now".into(),
        60..=3599 => format!("{}m", d / 60),
        3600..=86399 => format!("{}h", d / 3600),
        86400..=604_799 => format!("{}d", d / 86400),
        _ => chrono::DateTime::from_timestamp(ts, 0)
            .map(|t| t.with_timezone(&chrono::Local).format("%d %b").to_string())
            .unwrap_or_default(),
    }
}

pub fn until(ts: i64) -> String {
    let d = ts - now();
    if d <= 0 {
        return "now".into();
    }
    let (days, h, m) = (d / 86400, d % 86400 / 3600, d % 3600 / 60);
    if days > 0 {
        format!("{days}d {h}h")
    } else if h > 0 {
        format!("{h}h {m}m")
    } else {
        format!("{}m", m.max(1))
    }
}

pub fn tokens(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=9_999 => format!("{:.1}k", n as f64 / 1e3),
        10_000..=999_999 => format!("{}k", n / 1000),
        1_000_000..=999_999_999 => format!("{:.1}M", n as f64 / 1e6),
        _ => format!("{:.2}B", n as f64 / 1e9),
    }
}

/// Cut to at most `max` characters without splitting one.
pub fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut o: String = s.chars().take(max.saturating_sub(1)).collect();
    o.push('…');
    o
}

pub fn one_line(s: &str, max: usize) -> String {
    clip(&s.split_whitespace().collect::<Vec<_>>().join(" "), max)
}

/// Show a path relative to the project when it lives inside it.
pub fn rel(path: &str, cwd: &str) -> String {
    let (p, c) = (path.replace('\\', "/"), cwd.replace('\\', "/"));
    let c = c.trim_end_matches('/');
    if !c.is_empty() && p.len() > c.len() && p.is_char_boundary(c.len()) {
        let (head, tail) = p.split_at(c.len());
        let matches = if cfg!(windows) { head.eq_ignore_ascii_case(c) } else { head == c };
        if matches && tail.starts_with('/') {
            return tail[1..].to_string();
        }
    }
    p
}

pub fn base_name(p: &str) -> String {
    Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| p.to_string())
}

pub fn run_capture(exe: &Path, args: &[&str], cwd: Option<&Path>) -> Result<String, String> {
    run_capture_until(exe, args, cwd, None)
}

fn run_capture_until(exe: &Path, args: &[&str], cwd: Option<&Path>, deadline: Option<Instant>) -> Result<String, String> {
    let mut c = command(exe);
    c.args(args);
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    quiet(&mut c).stdin(std::process::Stdio::null());
    let out = match deadline {
        Some(deadline) => c.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn()
            .and_then(|child| wait_with_deadline(child, deadline)),
        None => c.output(),
    }.map_err(|e| e.to_string())?;
    let s = String::from_utf8_lossy(&out.stdout).to_string();
    if out.status.success() {
        Ok(s)
    } else {
        let e = String::from_utf8_lossy(&out.stderr).trim().to_string();
        Err(if e.is_empty() { s } else { e })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_program_can_be_given_by_its_folder() {
        use crate::model::Agent;
        let dir = std::env::temp_dir().join(format!("tandem-program-{}", uuid::Uuid::new_v4()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let exe = bin.join(if cfg!(windows) { "kimi.exe" } else { "kimi" });
        assert_eq!(program_at(Agent::Kimi, &bin.to_string_lossy()), None);
        std::fs::write(&exe, "").unwrap();
        for typed in [exe.display().to_string(), format!("\"{}\"", exe.display()), format!(" {} ", bin.display()), dir.display().to_string()] {
            assert_eq!(program_at(Agent::Kimi, &typed).as_ref(), Some(&exe), "{typed}");
        }
        assert_eq!(program_at(Agent::CustomAcp, &bin.to_string_lossy()), None);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn registry_path_is_read_and_expanded() {
        let out = "\r\nHKEY_CURRENT_USER\\Environment\r\n    Path    REG_EXPAND_SZ    C:\\one;%TANDEM_NONE%\\x\r\n\r\n";
        assert_eq!(path_value(out), "C:\\one;%TANDEM_NONE%\\x");
        assert_eq!(expand("%TANDEM_NONE%\\x"), "%TANDEM_NONE%\\x");
        let path = std::env::var("PATH").unwrap();
        assert_eq!(expand("a%PATH%b"), format!("a{path}b"));
        if cfg!(windows) { assert!(!current_path().is_empty()); }
    }

    #[test]
    fn versions_rank() {
        let k = version_key;
        assert!(k("0.171.0-alpha.13.2") > k("0.145.0"));
        assert!(k("0.171.0") > k("0.171.0-alpha.13.2"));
        assert!(k("2.1.331") > k("2.1.261"));
        assert!(k("2.1.100") > k("2.1.99"));
    }
    #[test]
    fn rel_paths() {
        #[cfg(windows)]
        {
            assert_eq!(rel(r"D:\a\b\c.rs", r"d:\a"), "b/c.rs");
            assert_eq!(rel(r"D:\ab\c.rs", r"D:\a"), "D:/ab/c.rs");
            assert_eq!(rel("x.rs", r"D:\a"), "x.rs");
        }
        #[cfg(not(windows))]
        {
            assert_eq!(rel("/home/u/proj/src/lib.rs", "/home/u/proj"), "src/lib.rs");
            assert_eq!(rel("/home/u/Proj/src/lib.rs", "/home/u/proj"), "/home/u/Proj/src/lib.rs");
            assert_eq!(rel("/home/u/proj2/lib.rs", "/home/u/proj"), "/home/u/proj2/lib.rs");
            assert_eq!(rel("x.rs", "/home/u/proj"), "x.rs");
        }
    }
    #[cfg(unix)]
    #[test]
    fn unix_which_requires_executable_bit() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("fake-tool");
        std::fs::write(&file, "#!/bin/sh\n").unwrap();
        assert!(!is_executable(&file));
        let mut perms = std::fs::metadata(&file).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&file, perms).unwrap();
        assert!(is_executable(&file));
    }
    #[cfg(unix)]
    #[test]
    fn unix_norm_path_and_xdg_dirs_are_sane() {
        assert_eq!(norm_path("/tmp/App/"), "/tmp/App");
        assert_ne!(norm_path("/tmp/App"), norm_path("/tmp/app"));
        assert_eq!(norm_path("/"), "/");
        assert_eq!(config_dir(), data_dir());
        assert_eq!(cache_dir(), data_dir());
        assert_eq!(state_dir(), data_dir());
        assert!(!default_shell().is_empty());
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn kill_tree_stops_process_group_descendants() {
        use std::io::Read;
        let mut cmd = Command::new("/bin/sh");
        cmd.args(["-c", "sleep 30 & echo $!; wait"]).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null());
        own_group(&mut cmd);
        let mut child = cmd.spawn().unwrap();
        let mut out = String::new();
        let mut buf = [0u8; 64];
        let n = child.stdout.as_mut().unwrap().read(&mut buf).unwrap();
        out.push_str(&String::from_utf8_lossy(&buf[..n]));
        let descendant: i32 = out.trim().parse().unwrap();
        kill_tree(&mut child);
        std::thread::sleep(Duration::from_millis(100));
        // Signal 0 checks whether the process still exists.
        assert_eq!(unsafe { libc::kill(descendant, 0) }, -1);
    }
    #[test]
    fn billing_vars_are_stripped() {
        for k in ["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "CODEX_API_KEY", "CLAUDE_CODE_OAUTH_TOKEN", "CLAUDECODE", "XAI_API_KEY", "GROK_AUTH_PROVIDER_COMMAND", "CURSOR_API_KEY"] {
            assert!(is_billing_or_host_var(k), "{k}");
        }
        for k in ["PATH", "GROK_HOME", "CODEX_HOME", "CLAUDE_CONFIG_DIR", "USERPROFILE"] {
            assert!(!is_billing_or_host_var(k), "{k}");
        }
    }
    #[test]
    fn clipping_is_char_safe() {
        assert_eq!(clip("héllo", 3), "hé…");
        assert_eq!(clip("abc", 3), "abc");
    }
}

/// The Unity CLI, if it is installed. It is often an app alias, which is not a plain file.
pub fn unity_cli() -> Option<PathBuf> {
    let exe = if cfg!(windows) { "unity.exe" } else { "unity" };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if cfg!(windows) {
        dirs.extend(dirs::data_local_dir().map(|d| d.join("Microsoft").join("WindowsApps")));
    }
    dirs.extend(dirs::home_dir().map(|h| h.join(".local").join("bin")));
    dirs.into_iter().map(|d| d.join(&exe)).find(|p| p.symlink_metadata().is_ok())
}

/// A Unity project's folder and Editor version, if the folder is one (or holds one just inside).
pub fn unity_project(cwd: &str) -> Option<(PathBuf, String)> {
    let root = Path::new(cwd);
    let check = |p: &Path| {
        let v = std::fs::read_to_string(p.join("ProjectSettings").join("ProjectVersion.txt")).ok()?;
        p.join("Assets").is_dir().then_some(())?;
        let ver = v.lines().find_map(|l| l.strip_prefix("m_EditorVersion:")).unwrap_or("").trim().to_string();
        Some((p.to_path_buf(), ver))
    };
    check(root).or_else(|| {
        std::fs::read_dir(root).ok()?.flatten().filter(|e| e.path().is_dir()).take(40).find_map(|e| check(&e.path()))
    })
}
