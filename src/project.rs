use crate::model::{Agent, SessionCfg};
use crate::util;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Preset {
    pub title: String,
    pub brief: String,
    pub build: String,
    pub launch: String,
    pub checks: Vec<Check>,
    pub verify_before_review: bool,
    pub defaults: Option<SessionCfg>,
}

pub fn key(cwd: &str) -> String {
    let cwd = Path::new(cwd).canonicalize().unwrap_or_else(|_| PathBuf::from(cwd));
    let name = cwd.to_string_lossy();
    let name = name.strip_prefix(r"\\?\").unwrap_or(&name).replace('\\', "/");
    if cfg!(windows) { name.to_ascii_lowercase() } else { name }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Check {
    pub name: String,
    pub program: String,
    /// One argument per line. Arguments are passed directly to the process.
    pub arguments: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CheckRun {
    pub id: String,
    pub artifact: String,
    pub revision: String,
    pub check: Check,
    pub result: Option<CheckResult>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CheckResult {
    pub exit_code: Option<i32>,
    pub passed: bool,
    pub output: String,
    pub elapsed_ms: u64,
}

impl CheckResult {
    pub fn blocked(reason: impl Into<String>) -> Self {
        Self { exit_code: None, passed: false, output: reason.into(), elapsed_ms: 0 }
    }
}

pub fn verify(artifact: &crate::snap::ReviewArtifact, check: &Check) -> CheckResult {
    let started = Instant::now();
    let Some(git) = crate::snap::git() else { return CheckResult::blocked("Git is required to check a captured revision.") };
    let folder = util::data_dir().join("checkouts").join(uuid::Uuid::new_v4().simple().to_string());
    if let Err(error) = std::fs::create_dir_all(folder.parent().unwrap()) {
        return CheckResult::blocked(error.to_string());
    }
    let checkout = folder.to_string_lossy().into_owned();
    let git_cmd = |args: &[&str]| {
        let mut cmd = Command::new(&git);
        util::quiet(&mut cmd);
        for (key, _) in std::env::vars_os().filter(|(k, _)| k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_")) {
            cmd.env_remove(key);
        }
        cmd.args(["--git-dir", &artifact.git_dir, "-c", "core.hooksPath=/dev/null"]).args(args)
            .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        cmd.spawn().and_then(|p| util::wait_with_deadline(p, Instant::now() + crate::snap::REVIEW_BUDGET))
    };
    let added = git_cmd(&["worktree", "add", "--quiet", "--detach", &checkout, &artifact.revision]);
    let cwd = folder.canonicalize().ok().and_then(|root| {
        let cwd = folder.join(&artifact.check_subdirectory).canonicalize().ok()?;
        cwd.starts_with(root).then_some(cwd)
    });
    let result = match (added, cwd) {
        (Ok(output), Some(cwd)) if output.status.success() => {
            let mut command = Command::new(check.program.trim());
            util::own_group(&mut command);
            util::quiet(&mut command);
            command.args(check.arguments.lines().filter(|line| !line.is_empty())).current_dir(cwd).env_remove("CARGO_TARGET_DIR")
                .stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
            match command.spawn().and_then(|child| util::wait_with_deadline_limited(child, Instant::now() + Duration::from_secs(300), Some(32_000))) {
                Ok(output) => {
                    let text = String::from_utf8_lossy(&output.stdout);
                    let errors = String::from_utf8_lossy(&output.stderr);
                    CheckResult { exit_code: output.status.code(), passed: output.status.success(),
                        output: format!("{text}{errors}"), elapsed_ms: started.elapsed().as_millis() as u64 }
                }
                Err(error) => CheckResult::blocked(error.to_string()),
            }
        }
        (Ok(output), _) if output.status.success() => CheckResult::blocked("The check's working folder is unavailable in the pinned revision."),
        (Ok(output), _) => CheckResult::blocked(String::from_utf8_lossy(&output.stderr).into_owned()),
        (Err(error), _) => CheckResult::blocked(error.to_string()),
    };
    if folder.exists() {
        let _ = git_cmd(&["worktree", "remove", "--force", &checkout]);
    }
    result
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Artifact {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub author: Option<Agent>,
    pub created: i64,
    pub bytes: usize,
}

const SCREENSHOT_LIMIT: usize = 24 * 1024 * 1024;

pub(crate) fn read_screenshot(root: &Path, name: &str) -> Result<Vec<u8>, String> {
    let path = crate::api_files::resolve(root, name, false).map_err(|e| e.to_string())?;
    let ext = path.extension().and_then(|s| s.to_str()).unwrap_or_default().to_ascii_lowercase();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg") || !path.is_file() {
        return Err("Choose a PNG or JPEG screenshot file in this project.".into());
    }
    let file = crate::attachments::safe_open(&path).ok_or("Choose a readable image file without links.")?;
    let mut data = Vec::new();
    file.take(SCREENSHOT_LIMIT as u64 + 1).read_to_end(&mut data).map_err(|e| e.to_string())?;
    if data.len() > SCREENSHOT_LIMIT { return Err("Screenshots must be 24 MiB or smaller.".into()); }
    Ok(data)
}

impl Artifact {
    pub fn extension(kind: &str) -> Option<&'static str> {
        match kind {
            "markdown" => Some("md"),
            "text" => Some("txt"),
            "json" => Some("json"),
            "html" => Some("html"),
            "svg" => Some("svg"),
            "diagram" => Some("json"),
            "mermaid" => Some("mmd"),
            "png" => Some("png"),
            "jpeg" => Some("jpg"),
            _ => None,
        }
    }

    pub fn path(&self) -> PathBuf {
        util::data_dir().join("artifacts").join(format!("{}.{}", self.id, Self::extension(&self.kind).unwrap_or("txt")))
    }

    pub fn write(title: &str, kind: &str, author: Option<Agent>, content: &[u8]) -> Result<Self, String> {
        let title = util::one_line(title.trim(), 110);
        if title.is_empty() || Self::extension(kind).is_none() || content.is_empty() {
            return Err("Provide a title, supported format, and content.".into());
        }
        if matches!(kind, "png" | "jpeg") {
            if content.len() > SCREENSHOT_LIMIT { return Err("Screenshots must be 24 MiB or smaller.".into()); }
            let format = if kind == "png" { image::ImageFormat::Png } else { image::ImageFormat::Jpeg };
            let reader = || image::ImageReader::with_format(std::io::Cursor::new(content), format);
            let (w, h) = reader().into_dimensions().map_err(|e| e.to_string())?;
            if w == 0 || h == 0 || w.max(h) > 8192 || u64::from(w) * u64::from(h) > 16_000_000 {
                return Err("Images must fit within 16 megapixels and 8192 pixels per side.".into());
            }
            // Decode before publishing. A valid header alone cannot guarantee a working preview.
            let mut reader = reader();
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(192 * 1024 * 1024);
            reader.limits(limits);
            reader.decode().map_err(|e| format!("Unreadable screenshot. {e}"))?;
        } else {
            if content.len() > 1024 * 1024 { return Err("Text artifacts must be 1 MiB or smaller.".into()); }
            let text = std::str::from_utf8(content).map_err(|e| e.to_string())?;
            if kind == "json" { serde_json::from_str::<serde_json::Value>(text).map_err(|e| e.to_string())?; }
            if kind == "diagram" {
                let v = serde_json::from_str::<serde_json::Value>(text).map_err(|e| e.to_string())?;
                crate::diagram::Diagram::from_json(&v).ok_or("A diagram needs nodes: [{id, label}] and edges: [{from, to}].")?;
            }
            if kind == "mermaid" {
                crate::diagram::Diagram::from_mermaid(text).ok_or("Tandem draws Mermaid flowcharts: start with \"flowchart TD\" or \"flowchart LR\".")?;
            }
        }
        let artifact = Self { id: uuid::Uuid::new_v4().simple().to_string(), title, kind: kind.into(), author, created: util::now(), bytes: content.len() };
        let path = artifact.path();
        std::fs::create_dir_all(path.parent().unwrap()).and_then(|_| std::fs::write(&path, content)).map_err(|e| e.to_string())?;
        Ok(artifact)
    }
}
