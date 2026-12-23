//! A copy of the project for each agent, so they can work on the same thing without getting in
//! each other's way. Each copy is a Git worktree on a branch of its own, started from the project
//! as it is, uncommitted changes included. The user keeps the version they like.
use crate::model::Agent;
use crate::util;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Copy {
    pub agent: Agent,
    /// The repository's top folder, and the copy's.
    pub root: String,
    pub path: String,
    /// The chat's folder, relative to the repository.
    pub sub: String,
    /// What the copy started from.
    pub base: String,
    pub branch: String,
}
impl Copy {
    /// Where the agent works: the chat's folder within its copy.
    pub fn cwd(&self) -> String {
        let p = Path::new(&self.path);
        if self.sub.is_empty() { p.to_string_lossy().into() } else { p.join(&self.sub).to_string_lossy().into() }
    }
}

/// A changed file: "A", "M" or "D", the path from the repository's top, lines added and removed.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub status: String,
    pub path: String,
    pub added: usize,
    pub removed: usize,
}

fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    git_index(dir, args, None, None).map(|out| String::from_utf8_lossy(&out).trim_end().into())
}

fn git_index(dir: &Path, args: &[&str], index: Option<&Path>, input: Option<&[u8]>) -> Result<Vec<u8>, String> {
    let exe = crate::snap::git().ok_or("Git is not installed")?;
    let mut c = std::process::Command::new(exe);
    util::quiet(&mut c);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
            c.env_remove(k);
        }
    }
    // The project's hooks are not run for Tandem's own bookkeeping.
    c.args(["-c", if cfg!(windows) { "core.hooksPath=NUL" } else { "core.hooksPath=/dev/null" }, "-c", "core.quotepath=false"]).args(args).current_dir(dir);
    c.env("GIT_AUTHOR_NAME", "Tandem").env("GIT_AUTHOR_EMAIL", "tandem@localhost").env("GIT_COMMITTER_NAME", "Tandem").env("GIT_COMMITTER_EMAIL", "tandem@localhost");
    if let Some(index) = index {
        c.env("GIT_INDEX_FILE", index);
    }
    use std::io::Write;
    use std::process::Stdio;
    c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = c.spawn().map_err(|e| e.to_string())?;
    if let (Some(input), Some(mut stdin)) = (input, child.stdin.take()) {
        stdin.write_all(input).map_err(|e| e.to_string())?;
    }
    let o = child.wait_with_output().map_err(|e| e.to_string())?;
    if o.status.success() {
        Ok(o.stdout)
    } else {
        Err(util::one_line(&String::from_utf8_lossy(&o.stderr), 300))
    }
}
/// Is the file as it was at `commit`, as Git sees it (line endings converted the way it converts them)?
fn unchanged(root: &Path, commit: &str, path: &str) -> bool {
    let then = git(root, &["rev-parse", "--verify", "--quiet", &format!("{commit}:{path}")]).ok().filter(|s| !s.is_empty());
    let file = root.join(path);
    match (then, file.is_file()) {
        (None, exists) => !exists,
        (Some(_), false) => false,
        (Some(h), true) => git(root, &["hash-object", "--path", path, "--", &file.to_string_lossy()]).is_ok_and(|now| now == h),
    }
}

/// The repository a folder is in, if any.
pub fn repo(cwd: &str) -> Option<PathBuf> {
    git(Path::new(cwd), &["rev-parse", "--show-toplevel"]).ok().map(PathBuf::from).filter(|p| p.is_dir())
}

/// The repository a folder belongs to, if it keeps any of the folder's files. An empty or
/// unrelated repository in a parent folder, such as one around a whole folder of projects,
/// does not make the folder part of it.
pub fn owning_repo(cwd: &str) -> Option<PathBuf> {
    repo(cwd).filter(|_| git(Path::new(cwd), &["ls-files", "--error-unmatch", "--", "."]).is_ok())
}

pub(crate) fn tracked(dir: &Path) -> Result<Vec<String>, String> {
    let files = git_index(dir, &["ls-files", "--cached", "-z"], None, None)?;
    Ok(files.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect())
}

/// Make the copy for one agent in one chat.
pub fn create(cwd: &str, chat: &str, a: Agent) -> Result<Copy, String> {
    let root = repo(cwd).ok_or("Separate copies need the project to be a Git repository")?;
    let top = root.to_string_lossy().replace('\\', "/");
    let sub = util::rel(cwd, &top);
    let sub = if sub.replace('\\', "/").eq_ignore_ascii_case(&cwd.replace('\\', "/")) { String::new() } else { sub };
    // Uncommitted changes come along; without any, the latest commit.
    let base = match git(&root, &["stash", "create", "Tandem copy"])? {
        s if !s.is_empty() => s,
        _ => git(&root, &["rev-parse", "HEAD"]).map_err(|_| "Separate copies need at least one commit in the repository".to_string())?,
    };
    let short: String = chat.chars().filter(|c| c.is_ascii_alphanumeric()).take(8).collect();
    let name = a.name().to_lowercase().replace(' ', "-");
    let path = util::data_dir().join("copies").join(&short).join(&name);
    let branch = format!("tandem/{short}-{name}");
    if path.exists() {
        let _ = git(&root, &["worktree", "remove", "--force", &path.to_string_lossy()]);
        let _ = std::fs::remove_dir_all(&path);
    }
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    git(&root, &["worktree", "add", "--force", "-B", &branch, &path.to_string_lossy(), &base])?;
    Ok(Copy { agent: a, root: root.to_string_lossy().into(), path: path.to_string_lossy().into(), sub, base, branch })
}

/// What the agent changed in its copy.
pub fn changes(c: &Copy) -> Result<Vec<Change>, String> {
    let dir = Path::new(&c.path);
    // New files count too, so everything is staged in the copy's own index first.
    git(dir, &["add", "--all", "--ignore-errors", "--", "."]).or_else(|e| if e.contains("unable to") { Ok(String::new()) } else { Err(e) })?;
    let names = git(dir, &["diff", "--cached", "--no-renames", "--name-status", &c.base])?;
    let nums = git(dir, &["diff", "--cached", "--no-renames", "--numstat", &c.base])?;
    let mut out: Vec<Change> = names
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .map(|(s, p)| Change { status: s.chars().next().unwrap_or('M').to_string(), path: p.into(), added: 0, removed: 0 })
        .collect();
    for l in nums.lines() {
        let mut f = l.splitn(3, '\t');
        let (a, r, p) = (f.next().unwrap_or(""), f.next().unwrap_or(""), f.next().unwrap_or(""));
        if let Some(c) = out.iter_mut().find(|c| c.path == p) {
            (c.added, c.removed) = (a.parse().unwrap_or(0), r.parse().unwrap_or(0));
        }
    }
    Ok(out)
}

/// The unified diff of one file in the copy against where it started.
pub fn diff(c: &Copy, path: &str) -> String {
    git(Path::new(&c.path), &["diff", "--cached", "--no-renames", &c.base, "--", path]).unwrap_or_default()
}

pub struct Applied {
    pub done: Vec<String>,
    /// Changed in the user's own folder since the copy was made, so left alone.
    pub kept: Vec<String>,
}

/// Bring the copy's changes into the user's folder. A file the user changed meanwhile is left alone.
pub fn apply(c: &Copy, files: &[Change]) -> Result<Applied, String> {
    let (root, wt) = (Path::new(&c.root), Path::new(&c.path));
    let mut r = Applied { done: vec![], kept: vec![] };
    for f in files {
        let mine = root.join(&f.path);
        if !unchanged(root, &c.base, &f.path) {
            // A retry can encounter a file already written before the baseline was saved.
            let already_applied = if f.status == "D" {
                mine.symlink_metadata().is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
            } else {
                std::fs::read(&mine).is_ok_and(|mine| std::fs::read(wt.join(&f.path)).is_ok_and(|theirs| mine == theirs))
            };
            if already_applied {
                r.done.push(f.path.clone());
            } else {
                r.kept.push(f.path.clone());
            }
            continue;
        }
        let res = if f.status == "D" {
            std::fs::remove_file(&mine)
        } else {
            std::fs::read(wt.join(&f.path)).and_then(|b| mine.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&mine, b)))
        };
        match res {
            Ok(()) => r.done.push(f.path.clone()),
            Err(_) => r.kept.push(f.path.clone()),
        }
    }
    Ok(r)
}

/// Move the baseline forward for the applied files. Changes in conflict stay pending.
pub fn advance(c: &Copy, applied: &[String]) -> Result<String, String> {
    if applied.is_empty() {
        return Ok(c.base.clone());
    }
    let dir = Path::new(&c.path);
    // Start from the last baseline and apply only the version staged by `changes`.
    let staged = git_index(dir, &["ls-files", "--stage", "-z"], None, None)?;
    let by_path: std::collections::HashMap<_, _> = staged.split(|b| *b == 0).filter_map(|entry| {
        let tab = entry.iter().position(|b| *b == b'\t')?;
        Some((&entry[tab + 1..], entry))
    }).collect();
    let deleted = format!("0 {}\t", "0".repeat(c.base.len()));
    let mut changes = Vec::new();
    for path in applied {
        if let Some(entry) = by_path.get(path.as_bytes()) {
            changes.extend_from_slice(entry);
        } else {
            changes.extend_from_slice(deleted.as_bytes());
            changes.extend_from_slice(path.as_bytes());
        }
        changes.push(0);
    }
    let index = std::env::temp_dir().join(format!("tandem-index-{}", uuid::Uuid::new_v4()));
    let result = (|| {
        let run = |args: &[&str], input| -> Result<String, String> {
            let out = git_index(dir, args, Some(&index), input)?;
            Ok(String::from_utf8_lossy(&out).trim_end().into())
        };
        run(&["read-tree", &c.base], None)?;
        run(&["update-index", "-z", "--index-info"], Some(changes.as_slice()))?;
        let tree = run(&["write-tree"], None)?;
        let base = run(&["commit-tree", &tree, "-p", &c.base, "-m", "Kept by the user in Tandem"], None)?;
        git(dir, &["update-ref", &baseline_ref(c), &base])?;
        Ok(base)
    })();
    let _ = std::fs::remove_file(index);
    result
}

fn baseline_ref(c: &Copy) -> String {
    format!("refs/tandem/copies/{}", c.branch)
}

/// Delete the copy and its branch.
pub fn remove(c: &Copy) -> Result<(), String> {
    let root = Path::new(&c.root);
    let r = git(root, &["worktree", "remove", "--force", &c.path]);
    let _ = std::fs::remove_dir_all(&c.path);
    let _ = git(root, &["worktree", "prune"]);
    let _ = git(root, &["branch", "-D", &c.branch]);
    let _ = git(root, &["update-ref", "-d", &baseline_ref(c)]);
    r.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn an_empty_parent_repository_does_not_own_a_project() {
        if crate::snap::git().is_none() {
            return;
        }
        let d = std::env::temp_dir().join(format!("tandem-own-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(d.join("game")).unwrap();
        std::fs::write(d.join("game/a.txt"), "one\n").unwrap();
        git(&d, &["init", "-q"]).unwrap();
        let game = d.join("game").to_string_lossy().to_string();
        assert!(repo(&game).is_some());
        assert!(owning_repo(&game).is_none());
        git(&d, &["add", "game/a.txt"]).unwrap();
        assert!(owning_repo(&game).is_some());
        let _ = std::fs::remove_dir_all(&d);
    }
    #[test]
    fn copy_change_apply_and_remove() {
        if crate::snap::git().is_none() {
            return;
        }
        let d = std::env::temp_dir().join(format!("tandem-copy-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(d.join("app")).unwrap();
        let g = |args: &[&str]| git(&d, args).unwrap();
        g(&["init", "-q"]);
        std::fs::write(d.join("app/a.txt"), "one\n").unwrap();
        std::fs::write(d.join("app/b.txt"), "b\n").unwrap();
        g(&["add", "."]);
        g(&["commit", "-qm", "start"]);
        // Uncommitted work is in the copy too.
        std::fs::write(d.join("app/a.txt"), "one\ntwo\n").unwrap();
        let cwd = d.join("app").to_string_lossy().to_string();
        let c = create(&cwd, "chat-1234-5678", Agent::Cursor).unwrap();
        assert_eq!(c.sub, "app");
        let w = PathBuf::from(c.cwd());
        // Line endings are as the user's Git writes them.
        assert_eq!(std::fs::read_to_string(w.join("a.txt")).unwrap().replace('\r', ""), "one\ntwo\n");
        std::fs::write(w.join("a.txt"), "one\ntwo\nthree\n").unwrap();
        std::fs::write(w.join("new.txt"), "n\n").unwrap();
        std::fs::remove_file(w.join("b.txt")).unwrap();
        let mut ch = changes(&c).unwrap();
        ch.sort_by(|x, y| x.path.cmp(&y.path));
        let s: Vec<(&str, &str, usize)> = ch.iter().map(|x| (x.status.as_str(), x.path.as_str(), x.added)).collect();
        assert_eq!(s, [("M", "app/a.txt", 1), ("D", "app/b.txt", 0), ("A", "app/new.txt", 1)]);
        assert!(diff(&c, "app/a.txt").contains("+three"));
        // The user changed one meanwhile: that one is left alone.
        std::fs::write(d.join("app/b.txt"), "mine\n").unwrap();
        let r = apply(&c, &ch).unwrap();
        assert_eq!((r.done.len(), r.kept.clone()), (2, vec!["app/b.txt".to_string()]));
        assert_eq!(std::fs::read_to_string(d.join("app/a.txt")).unwrap().replace('\r', ""), "one\ntwo\nthree\n");
        assert_eq!(std::fs::read_to_string(d.join("app/new.txt")).unwrap(), "n\n");
        // Only the applied files become the baseline. The unresolved change can be retried.
        let c = Copy { base: advance(&c, &r.done).unwrap(), ..c };
        let pending = changes(&c).unwrap();
        assert_eq!(pending.iter().map(|x| x.path.as_str()).collect::<Vec<_>>(), ["app/b.txt"]);
        assert_eq!(apply(&c, &pending).unwrap().kept, ["app/b.txt"]);
        std::fs::write(d.join("app/b.txt"), "b\n").unwrap();
        let applied = apply(&c, &pending).unwrap();
        assert_eq!(applied.done, ["app/b.txt"]);
        let c = Copy { base: advance(&c, &applied.done).unwrap(), ..c };
        assert!(changes(&c).unwrap().is_empty());
        remove(&c).unwrap();
        assert!(!Path::new(&c.path).exists() && g(&["branch", "--list", &c.branch]).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }
}
