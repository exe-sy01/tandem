//! Direct API file tools. The engine supplies the project root and live permissions.
use crate::model::FileDiff;
use anyhow::{Context, Result, ensure};
use serde_json::{Value, json};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

const LIMIT: usize = 512 * 1024;

pub fn tools(write: bool) -> Vec<Value> {
    let path =
        json!({"type":"string","description":"Project-relative path, using / between components"});
    let mut tools = vec![
        json!({"name":"project_list","description":"List one project directory. Use . for the root.",
            "inputSchema":{"type":"object","properties":{"path":path},"required":["path"]}}),
        json!({"name":"project_read","description":"Read UTF-8 project text, starting at a 1-based line. Follow next_line for more.",
            "inputSchema":{"type":"object","properties":{"path":path,"line":{"type":"integer","minimum":1}},"required":["path"]}}),
    ];
    if write {
        tools.push(json!({"name":"project_write","description":"Create a new UTF-8 file including parent directories, or edit one unique exact passage in an existing file. For edits supply old_text exactly as read and content as its replacement. Never overwrites an existing file without a match.",
            "inputSchema":{"type":"object","properties":{"path":path,"old_text":{"type":"string","minLength":1},"content":{"type":"string"}},"required":["path","content"]}}));
    }
    tools
}

pub(crate) fn allowed(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let base = lower.split('.').next().unwrap_or("");
    !name.is_empty()
        && name.len() <= 255
        && !name.ends_with(['.', ' '])
        && !name.contains([':', '/', '\\', '~', '?', '*', '"', '<', '>', '|'])
        && !name.chars().any(char::is_control)
        && !matches!(base, "con" | "prn" | "aux" | "nul" | "conin$" | "conout$")
        && !base
            .strip_prefix("com")
            .or_else(|| base.strip_prefix("lpt"))
            .is_some_and(|n| n.chars().count() == 1 && n.chars().all(char::is_numeric))
        && !matches!(
            lower.as_str(),
            ".git"
                | ".hg"
                | ".svn"
                | ".ssh"
                | ".aws"
                | ".npmrc"
                | ".netrc"
                | "id_rsa"
                | "id_ed25519"
        )
        && !lower.starts_with(".env")
        && !lower.ends_with(".pem")
        && !lower.ends_with(".key")
}

fn linked(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        meta.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        meta.is_symlink()
    }
}

pub(crate) fn resolve(root: &Path, name: &str, create: bool) -> Result<PathBuf> {
    ensure!(root.is_absolute() && root.is_dir(), "No project folder");
    let root = root.canonicalize()?;
    let mut path = root.clone();
    let parts: Vec<_> = name.split(['/', '\\']).collect();
    ensure!(
        parts.len() <= 64 && parts.iter().all(|p| allowed(p)),
        "Choose a normal relative project path without private files or parent traversal"
    );
    for (i, part) in parts.iter().enumerate() {
        path.push(part);
        let last = i + 1 == parts.len();
        match fs::symlink_metadata(&path) {
            Ok(meta) => {
                ensure!(
                    !linked(&meta) && (meta.is_dir() || last && meta.is_file()),
                    "Links and special files are unavailable"
                );
                ensure!(
                    path.canonicalize()?.starts_with(&root),
                    "Path leaves the project"
                );
            }
            Err(e) if create && e.kind() == std::io::ErrorKind::NotFound => {
                if !last {
                    fs::create_dir(&path)?;
                }
            }
            Err(e) => return Err(e.into()),
        }
    }
    Ok(path)
}

fn read(path: &Path) -> Result<String> {
    ensure!(path.is_file(), "Expected a regular file");
    let mut text = String::new();
    fs::File::open(path)?
        .take(LIMIT as u64 + 1)
        .read_to_string(&mut text)?;
    ensure!(
        text.len() <= LIMIT && !text.contains('\0'),
        "Use UTF-8 text files up to 512 KiB"
    );
    Ok(text)
}

pub fn execute(root: &Path, tool: &str, args: &Value, write: bool) -> Result<Value> {
    let name = args["path"].as_str().context("Missing path")?;
    if tool == "project_list" {
        let dir = if name == "." {
            root.to_owned()
        } else {
            resolve(root, name, false)?
        };
        ensure!(dir.is_absolute(), "No project folder");
        let mut items: Vec<_> = fs::read_dir(dir)?
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().into_string().ok()?;
                if !allowed(&name) {
                    return None;
                }
                let meta = fs::symlink_metadata(e.path()).ok()?;
                if linked(&meta) {
                    return None;
                }
                Some(if meta.is_dir() {
                    format!("{name}/")
                } else {
                    name
                })
            })
            .take(301)
            .collect();
        items.sort();
        let truncated = items.len() > 300;
        items.truncate(300);
        return Ok(json!({"entries":items,"truncated":truncated}));
    }
    if tool == "project_read" {
        let text = read(&resolve(root, name, false)?)?;
        let line = args["line"].as_u64().unwrap_or(1).max(1) as usize;
        let mut block = String::new();
        let mut next = None;
        for (i, part) in text.split_inclusive('\n').enumerate().skip(line - 1) {
            if block.len() + part.len() > 32000 {
                ensure!(!block.is_empty(), "Line exceeds the read limit");
                next = Some(i + 1);
                break;
            }
            block.push_str(part);
        }
        return Ok(json!({"content":block,"next_line":next}));
    }
    ensure!(
        tool == "project_write" && write,
        "Project write access is off"
    );
    let content = args["content"].as_str().context("Missing content")?;
    ensure!(
        content.len() <= LIMIT && !content.contains('\0'),
        "Use UTF-8 text up to 512 KiB"
    );
    let creating = args.get("old_text").is_none();
    let path = resolve(root, name, creating)?;
    let (before, after) = if creating {
        ensure!(
            !path.try_exists()?,
            "File exists. Read it and supply a unique old_text to edit it."
        );
        (String::new(), content.to_owned())
    } else {
        let old = args["old_text"]
            .as_str()
            .filter(|s| !s.is_empty())
            .context("Supply a nonempty old_text")?;
        let before = read(&path)?;
        ensure!(
            before.matches(old).count() == 1,
            "Expected one exact match. Read the current file and retry with a unique passage."
        );
        let after = before.replacen(old, content, 1);
        ensure!(after.len() <= LIMIT, "File would exceed 512 KiB");
        (before, after)
    };
    let mut staged = tempfile::NamedTempFile::new_in(path.parent().context("Missing parent")?)?;
    staged.write_all(after.as_bytes())?;
    if creating {
        staged.persist_noclobber(&path)?;
    } else {
        let perms = fs::metadata(&path)?.permissions();
        ensure!(!perms.readonly(), "File is read-only");
        staged.as_file().set_permissions(perms)?;
        ensure!(
            read(&resolve(root, name, false)?)? == before,
            "File changed while editing"
        );
        staged.persist(&path)?;
    }
    let diff = similar::TextDiff::configure()
        .timeout(std::time::Duration::from_millis(40))
        .diff_lines(&before, &after)
        .unified_diff()
        .context_radius(3)
        .missing_newline_hint(false)
        .to_string();
    let change = FileDiff {
        path: name.replace('\\', "/"),
        kind: if creating { "add" } else { "update" }.into(),
        diff,
    };
    Ok(json!({"saved":name,"bytes":after.len(),"_diff":change}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_paths_and_ambiguous_edits_are_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for path in [
            "../outside",
            "a/../../escape",
            "a\\..\\out",
            "/absolute",
            "C:\\outside",
            "file:stream",
            ".git/config",
            ".env.local",
            "aux.txt",
            "foo./bar",
        ] {
            assert!(
                execute(
                    root,
                    "project_write",
                    &json!({"path":path,"content":"x"}),
                    true
                )
                .is_err(),
                "{path}"
            );
        }
        fs::write(root.join("a"), "repeat repeat").unwrap();
        assert!(
            execute(
                root,
                "project_write",
                &json!({"path":"a","old_text":"repeat","content":"x"}),
                true
            )
            .is_err()
        );
        assert_eq!(read(&root.join("a")).unwrap(), "repeat repeat");
        assert_eq!(
            execute(root, "project_list", &json!({"path":"."}), false).unwrap()["entries"],
            json!(["a"])
        );
        assert!(!tools(false).iter().any(|v| v["name"] == "project_write"));
        assert!(tools(true).iter().any(|v| v["name"] == "project_write"));
    }

    #[test]
    fn legacy_permissions_and_read_only_round_trip() {
        use crate::model::{Agent, SessionCfg};
        let mut cfg = SessionCfg::default();
        cfg.of_mut(Agent::OpenAI).perm = "ask".into();
        cfg.of_mut(Agent::Gemini).perm = "read".into();
        let restored: SessionCfg =
            serde_json::from_value(serde_json::to_value(cfg).unwrap()).unwrap();
        assert_eq!(restored.of(Agent::OpenAI).perm, "write");
        assert_eq!(restored.of(Agent::Gemini).perm, "read");
        assert_eq!(restored.of(Agent::OpenCode).perm, "ask");
    }
}
