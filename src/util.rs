use std::path::{Path, PathBuf};
use std::process::{Child, Command};

/// Prepare a background child: no console window, and no inherited API keys.
/// Both agents must authenticate through the user's own subscription login, so
/// every variable that could switch them to metered API billing is dropped.
pub fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    for (k, _) in std::env::vars_os() {
        let k = k.to_string_lossy().to_string();
        if is_billing_or_host_var(&k) {
            cmd.env_remove(&k);
        }
    }
    cmd
}

pub fn is_billing_or_host_var(k: &str) -> bool {
    let u = k.to_ascii_uppercase();
    if u == "CLAUDE_CONFIG_DIR" || u == "CODEX_HOME" {
        return false;
    }
    u.starts_with("ANTHROPIC_")
        || u.starts_with("CLAUDE_")
        || u == "CLAUDECODE"
        || u.starts_with("OPENAI_")
        || u == "CODEX_API_KEY"
        || u == "CODEX_ACCESS_TOKEN"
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

pub fn kill_tree(child: &mut Child) {
    #[cfg(windows)]
    {
        let _ = quiet(Command::new("taskkill").args(["/F", "/T", "/PID", &child.id().to_string()]))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
    let _ = child.kill();
    let _ = child.wait();
}

pub fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file())
}

pub fn find_claude(custom: &str) -> Option<PathBuf> {
    if !custom.trim().is_empty() {
        return Some(PathBuf::from(custom.trim())).filter(|p| p.is_file());
    }
    let exe = if cfg!(windows) { "claude.exe" } else { "claude" };
    let local = dirs::home_dir()?.join(".local/bin").join(exe);
    if local.is_file() {
        return Some(local);
    }
    which(exe)
}

pub fn find_codex(custom: &str) -> Option<PathBuf> {
    if !custom.trim().is_empty() {
        return Some(PathBuf::from(custom.trim())).filter(|p| p.is_file());
    }
    let exe = if cfg!(windows) { "codex.exe" } else { "codex" };
    if let Some(p) = which(exe) {
        return Some(p);
    }
    let p = dirs::data_local_dir()?.join("Programs/OpenAI/Codex/bin").join(exe);
    p.is_file().then_some(p)
}

pub fn find_chrome(custom: &str) -> Option<PathBuf> {
    if !custom.trim().is_empty() {
        return Some(PathBuf::from(custom.trim())).filter(|p| p.is_file());
    }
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

pub fn data_dir() -> PathBuf {
    let d = match std::env::var_os("TANDEM_DATA") {
        Some(d) => PathBuf::from(d),
        None => dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("Tandem"),
    };
    let _ = std::fs::create_dir_all(&d);
    d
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
        if head.eq_ignore_ascii_case(c) && tail.starts_with('/') {
            return tail[1..].to_string();
        }
    }
    p
}

pub fn base_name(p: &str) -> String {
    Path::new(p).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| p.to_string())
}

pub fn run_capture(exe: &Path, args: &[&str], cwd: Option<&Path>) -> Result<String, String> {
    let mut c = Command::new(exe);
    c.args(args);
    if let Some(d) = cwd {
        c.current_dir(d);
    }
    let out = quiet(&mut c).stdin(std::process::Stdio::null()).output().map_err(|e| e.to_string())?;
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
    fn rel_paths() {
        assert_eq!(rel(r"D:\a\b\c.rs", r"d:\a"), "b/c.rs");
        assert_eq!(rel(r"D:\ab\c.rs", r"D:\a"), "D:/ab/c.rs");
        assert_eq!(rel("x.rs", r"D:\a"), "x.rs");
    }
    #[test]
    fn billing_vars_are_stripped() {
        for k in ["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "CODEX_API_KEY", "CLAUDE_CODE_OAUTH_TOKEN", "CLAUDECODE"] {
            assert!(is_billing_or_host_var(k), "{k}");
        }
        for k in ["PATH", "CODEX_HOME", "CLAUDE_CONFIG_DIR", "USERPROFILE"] {
            assert!(!is_billing_or_host_var(k), "{k}");
        }
    }
    #[test]
    fn clipping_is_char_safe() {
        assert_eq!(clip("héllo", 3), "hé…");
        assert_eq!(clip("abc", 3), "abc");
    }
}
