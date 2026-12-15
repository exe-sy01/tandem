//! Snapshots of a project, so an agent's changes can be undone.
//!
//! Each project gets a hidden Git store of its own in Tandem's data folder. The project's own Git
//! repository, if it has one, is never touched. The project's .gitignore files apply, so build
//! output and dependencies are left out.
use crate::util;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

/// Folders that are rebuilt rather than written, and are often not ignored.
const SKIP: &[&str] = &["node_modules/", "target/", ".venv/", "venv/", "__pycache__/", "dist/", "build/", ".next/", "Library/", "Temp/", "obj/", "*.exe", "*.dll", "*.pdb"];

pub fn git() -> Option<PathBuf> {
    util::which(if cfg!(windows) { "git.exe" } else { "git" })
}

/// A chat can be opened directly in a build directory, outside the source repository.
pub fn is_build_cache(cwd: &str) -> bool {
    use std::io::Read;

    let path = Path::new(cwd);
    let tagged = std::fs::File::open(path.join("CACHEDIR.TAG")).is_ok_and(|file| {
        let mut signature = String::new();
        file.take(43).read_to_string(&mut signature).is_ok()
            && signature.starts_with("Signature: 8a477f597d28d172789f06886806bc55")
    });
    tagged || path.join(".rustc_info.json").is_file() && ["debug", "release"].iter().any(|profile| {
        path.join(profile).join(".fingerprint").is_dir() && path.join(profile).join("deps").is_dir()
    })
}

/// The store for one project folder.
pub fn store(cwd: &str) -> PathBuf {
    util::data_dir().join("snapshots").join(folder_key(cwd))
}

fn folder_key(cwd: &str) -> String {
    let key = cwd.replace('\\', "/").trim_end_matches('/').to_lowercase();
    // FNV-1a: stable across runs and versions, unlike the standard hasher.
    let h = key.bytes().fold(0xcbf29ce484222325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100000001b3));
    format!("{h:016x}")
}

struct Git {
    exe: PathBuf,
    dir: PathBuf,
    cwd: PathBuf,
    index: PathBuf,
    deadline: Option<Instant>,
}
impl Git {
    fn open(exe: &Path, cwd: &str, index: &str) -> Result<Self, String> {
        Self::open_in(exe, cwd, index, store(cwd), None)
    }

    fn open_in(exe: &Path, cwd: &str, index: &str, dir: PathBuf, deadline: Option<Instant>) -> Result<Self, String> {
        let g = Self { exe: exe.into(), dir: dir.clone(), cwd: cwd.into(), index: dir.join(format!("index-{index}")), deadline };
        if !dir.join("HEAD").is_file() || !dir.join("project.txt").is_file() {
            std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
            g.run(&["init", "--bare", "--quiet", &dir.to_string_lossy()], None)?;
            for (k, v) in [("core.autocrlf", "false"), ("core.safecrlf", "false"), ("core.quotepath", "false"), ("core.longpaths", "true"), ("gc.auto", "0"), ("core.fsmonitor", "false")] {
                g.run(&["config", k, v], None)?;
            }
            std::fs::create_dir_all(dir.join("info")).map_err(|e| e.to_string())?;
            std::fs::write(dir.join("info").join("exclude"), SKIP.join("\n") + "\n").map_err(|e| e.to_string())?;
            std::fs::write(dir.join("project.txt"), cwd).map_err(|e| e.to_string())?;
        }
        Ok(g)
    }

    fn run(&self, args: &[&str], input: Option<&[u8]>) -> Result<Vec<u8>, String> {
        const TIMEOUT: &str = "The Git checkpoint exceeded its time limit.";
        if self.deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(TIMEOUT.into());
        }
        let mut c = std::process::Command::new(&self.exe);
        util::quiet(&mut c);
        // The project's own repository settings and hooks must not come into it.
        for (k, _) in std::env::vars_os() {
            if k.to_string_lossy().to_ascii_uppercase().starts_with("GIT_") {
                c.env_remove(k);
            }
        }
        if args[0] != "init" {
            c.env("GIT_DIR", &self.dir).env("GIT_WORK_TREE", &self.cwd).env("GIT_INDEX_FILE", &self.index);
        }
        c.env("GIT_CONFIG_NOSYSTEM", "1").env("GIT_CONFIG_GLOBAL", if cfg!(windows) { "NUL" } else { "/dev/null" });
        c.env("GIT_AUTHOR_NAME", "Tandem").env("GIT_AUTHOR_EMAIL", "tandem@localhost").env("GIT_COMMITTER_NAME", "Tandem").env("GIT_COMMITTER_EMAIL", "tandem@localhost");
        c.args(["-c", "core.hooksPath=NUL"]).args(args).current_dir(&self.cwd);
        c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut ch = c.spawn().map_err(|e| e.to_string())?;
        if let (Some(i), Some(mut si)) = (input, ch.stdin.take()) {
            use std::io::Write;
            si.write_all(i).map_err(|e| e.to_string())?;
        }
        let o = match self.deadline {
            Some(deadline) => util::wait_with_deadline(ch, deadline),
            None => ch.wait_with_output(),
        }.map_err(|error| {
            if error.kind() == std::io::ErrorKind::TimedOut { TIMEOUT.to_owned() } else { error.to_string() }
        })?;
        if o.status.success() {
            Ok(o.stdout)
        } else {
            Err(util::one_line(&String::from_utf8_lossy(&o.stderr), 300))
        }
    }
    fn text(&self, args: &[&str]) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&self.run(args, None)?).trim().to_string())
    }
    /// Everything in the folder now, as a commit kept by a name of its own.
    fn take(&self, name: &str) -> Result<String, String> {
        // Files that cannot be read just now, such as locked ones, are left as they were.
        self.run(&["add", "--all", "--ignore-errors", "--", "."], None).or_else(|e| if e.contains("unable to") || e.contains("Permission denied") { Ok(vec![]) } else { Err(e) })?;
        let tree = self.text(&["write-tree"])?;
        let commit = self.text(&["commit-tree", &tree, "-m", name])?;
        self.run(&["update-ref", &format!("refs/tandem/{name}"), &commit], None)?;
        Ok(commit)
    }
    /// The file at a snapshot, or None if it was not there.
    fn blob(&self, commit: &str, path: &str) -> Option<Vec<u8>> {
        self.run(&["cat-file", "blob", &format!("{commit}:{path}")], None).ok()
    }
}


/// What changed between two snapshots: paths, relative to the project.
pub fn changed(exe: &Path, cwd: &str, pre: &str, post: &str) -> Result<Vec<String>, String> {
    let g = Git::open_in(exe, cwd, "diff", store(cwd), Some(Instant::now() + Duration::from_secs(3)))?;
    changed_in(&g, pre, post)
}

fn changed_in(g: &Git, pre: &str, post: &str) -> Result<Vec<String>, String> {
    let out = g.run(&["diff-tree", "-r", "-z", "--no-renames", "--name-only", pre, post], None)?;
    Ok(out.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect())
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ReviewBase {
    pub revision: String,
    pub root: String,
    tracked_repo: bool,
    #[serde(default)]
    subdirectory: String,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ReviewArtifact {
    #[serde(default)]
    pub check_subdirectory: String,
    pub id: String,
    pub base_revision: String,
    pub revision: String,
    pub git_dir: String,
    pub patch_path: String,
    pub files: Vec<String>,
}

fn review_tree(g: &Git, name: &str, tracked_repo: bool) -> Result<String, String> {
    g.run(&["add", "--all", "--", "."], None)?;
    if tracked_repo {
        // A tracked file remains part of a review even when it now matches an ignore rule.
        let tracked = crate::copies::tracked(&g.cwd)?;
        let mut paths = Vec::new();
        for path in tracked.into_iter().filter(|p| std::fs::symlink_metadata(g.cwd.join(p)).is_ok()) {
            paths.extend(path.as_bytes());
            paths.push(0);
        }
        if !paths.is_empty() {
            g.run(&["--literal-pathspecs", "add", "--force", "--pathspec-from-file=-", "--pathspec-file-nul"], Some(&paths))?;
        }
    }
    let tree = g.text(&["write-tree"])?;
    let revision = g.text(&["commit-tree", &tree, "-m", name])?;
    g.run(&["update-ref", &format!("refs/tandem/{name}"), &revision], None)?;
    Ok(revision)
}

fn review_base(exe: &Path, cwd: &str, id: &str) -> Result<ReviewBase, String> {
    let repo = crate::copies::owning_repo(cwd);
    let root = repo.as_deref().unwrap_or_else(|| Path::new(cwd)).to_string_lossy().into_owned();
    let index = format!("review-{id}");
    let g = Git::open_in(exe, &root, &index, review_store(&root), Some(Instant::now() + Duration::from_secs(30)))?;
    // A cleared index also keeps the review independent of checkpoints and earlier review runs.
    let revision = using_review_index(&g, || {
        g.run(&["read-tree", "--empty"], None)?;
        review_tree(&g, &format!("reviews/{id}-base"), repo.is_some())
    })?;
    let subdirectory = Path::new(cwd).canonicalize().ok().and_then(|cwd| {
        let root = Path::new(&root).canonicalize().ok()?;
        cwd.strip_prefix(root).ok().map(|path| path.to_string_lossy().into_owned())
    }).unwrap_or_default();
    Ok(ReviewBase { revision, root, tracked_repo: repo.is_some(), subdirectory })
}

fn review_artifact(exe: &Path, base: &ReviewBase, id: &str) -> Result<ReviewArtifact, String> {
    let folder = util::data_dir().join("reviews");
    let path = folder.join(format!("{id}.patch"));
    let manifest = folder.join(format!("{id}.json"));
    if let Ok(bytes) = std::fs::read(&manifest) {
        let artifact: ReviewArtifact = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        if artifact.id != id || artifact.base_revision != base.revision || Path::new(&artifact.patch_path) != path || !path.is_file() {
            return Err("The saved review snapshot is incomplete or for a different source baseline.".into());
        }
        return Ok(artifact);
    }
    let index = format!("review-{id}");
    let g = Git::open_in(exe, &base.root, &index, review_store(&base.root), Some(Instant::now() + Duration::from_secs(30)))?;
    let revision = using_review_index(&g, || {
        g.run(&["read-tree", &base.revision], None)?;
        review_tree(&g, &format!("reviews/{id}"), base.tracked_repo)
    })?;
    let files = changed_in(&g, &base.revision, &revision)?;
    let patch = g.run(&["diff", "--binary", "--full-index", "--no-renames", "--no-ext-diff", "--no-textconv", &base.revision, &revision], None)?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    std::fs::write(&path, patch).map_err(|e| e.to_string())?;
    let artifact = ReviewArtifact { id: id.into(), base_revision: base.revision.clone(), revision, git_dir: g.dir.to_string_lossy().into_owned(), patch_path: path.to_string_lossy().into_owned(), files, check_subdirectory: base.subdirectory.clone() };
    let bytes = serde_json::to_vec(&artifact).map_err(|e| e.to_string())?;
    let pending = manifest.with_extension("tmp");
    std::fs::write(&pending, bytes).and_then(|_| std::fs::rename(&pending, &manifest)).map_err(|e| e.to_string())?;
    Ok(artifact)
}

fn review_store(cwd: &str) -> PathBuf {
    util::data_dir().join("reviews").join("revisions").join(folder_key(cwd))
}

fn using_review_index<T>(g: &Git, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let result = work();
    let _ = std::fs::remove_file(&g.index);
    let _ = std::fs::remove_file(g.index.with_extension("lock"));
    result
}

pub struct Undone {
    pub restored: Vec<String>,
    /// Changed again since, so left alone, with why.
    pub kept: Vec<(String, String)>,
}

/// Put files back as they were at `pre`, but only those still as they were at `post`.
/// With `post` as None they go back whatever has happened since.
pub fn restore(exe: &Path, cwd: &str, pre: &str, post: Option<&str>, paths: &[String]) -> Result<Undone, String> {
    let g = Git::open(exe, cwd, "restore")?;
    let mut u = Undone { restored: vec![], kept: vec![] };
    for p in paths {
        let file = Path::new(cwd).join(p);
        let now = std::fs::read(&file).ok();
        if let Some(post) = post
            && now != g.blob(post, p)
        {
            u.kept.push((p.clone(), "changed again since".into()));
            continue;
        }
        let r = match g.blob(pre, p) {
            Some(b) => file.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&file, b)),
            None if now.is_some() => std::fs::remove_file(&file),
            None => Ok(()),
        };
        match r {
            Ok(()) => u.restored.push(p.clone()),
            Err(e) => u.kept.push((p.clone(), e.to_string())),
        }
    }
    Ok(u)
}

/// Snapshots older than this are let go.
pub fn prune(exe: &Path, days: i64) {
    let root = util::data_dir().join("snapshots");
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(days)).timestamp();
    let deadline = Instant::now() + Duration::from_secs(5);
    for e in std::fs::read_dir(&root).into_iter().flatten().flatten() {
        if Instant::now() >= deadline {
            break;
        }
        let Ok(cwd) = std::fs::read_to_string(e.path().join("project.txt")) else { continue };
        if !Path::new(&cwd).is_dir() {
            continue;
        }
        let Ok(g) = Git::open_in(exe, &cwd, "prune", e.path(), Some(deadline)) else { continue };
        let Ok(refs) = g.text(&["for-each-ref", "--format=%(refname) %(committerdate:unix)", "refs/tandem/"]) else { continue };
        let old: Vec<&str> = refs.lines().filter_map(|l| l.split_once(' ')).filter(|(_, t)| t.parse::<i64>().is_ok_and(|t| t < cutoff)).map(|(r, _)| r).collect();
        if old.is_empty() {
            continue;
        }
        let input: String = old.iter().map(|r| format!("delete {r}\n")).collect();
        let _ = g.run(&["update-ref", "--stdin"], Some(input.as_bytes()));
        let _ = g.run(&["gc", "--prune=now", "--quiet"], None);
    }
}

/// A request to the worker. Snapshots of one project must not run at once, so they go through it in turn.
pub enum Job {
    Take { cwd: String, name: String, deadline: Instant, reply: Box<dyn FnOnce(Result<String, String>) + Send> },
    Prune,
    ReviewBase { cwd: String, id: String, reply: Box<dyn FnOnce(Result<ReviewBase, String>) + Send> },
    ReviewArtifact { base: ReviewBase, id: String, reply: Box<dyn FnOnce(Result<ReviewArtifact, String>) + Send> },
}

pub fn worker() -> Option<Sender<Job>> {
    let exe = git()?;
    let (tx, rx): (Sender<Job>, Receiver<Job>) = channel();
    std::thread::spawn(move || {
        let mut prune_at: Option<Instant> = None;
        loop {
            let j = match prune_at {
                Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                    Ok(job) => job,
                    Err(RecvTimeoutError::Timeout) => {
                        prune_at = None;
                        prune(&exe, 14);
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                },
                None => match rx.recv() {
                    Ok(job) => job,
                    Err(_) => break,
                },
            };
            match j {
                Job::Take { cwd, name, deadline, reply } => {
                    let r = if Instant::now() >= deadline {
                        Err("The Git checkpoint expired before it could start.".into())
                    } else {
                        let index = format!("tandem-{}", std::process::id());
                        Git::open_in(&exe, &cwd, &index, store(&cwd), Some(deadline)).and_then(|g| {
                            let result = g.take(&name);
                            if Instant::now() >= deadline {
                                // The worker is the sole owner of this process-specific index.
                                let _ = std::fs::remove_file(g.dir.join(format!("index-{index}.lock")));
                            }
                            result
                        })
                    };
                    reply(r);
                }
                Job::Prune => prune_at = Some(Instant::now() + Duration::from_secs(30)),
                Job::ReviewBase { cwd, id, reply } => reply(review_base(&exe, &cwd, &id)),
                Job::ReviewArtifact { base, id, reply } => reply(review_artifact(&exe, &base, &id)),
            }
        }
    });
    Some(tx)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn review_patch_and_revision_stay_pinned_after_source_changes() {
        let Some(exe) = git() else { return };
        let dir = std::env::temp_dir().join(format!("tandem-review-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let cwd = dir.to_string_lossy().into_owned();
        let id = uuid::Uuid::new_v4().simple().to_string();
        let base_file = dir.join("builder.txt");
        std::fs::write(&base_file, "baseline\n").unwrap();
        let base = review_base(&exe, &cwd, &id).unwrap();
        std::fs::write(&base_file, "reviewed version\n").unwrap();
        std::fs::write(dir.join("new.txt"), "added\n").unwrap();
        let artifact = review_artifact(&exe, &base, &id).unwrap();
        std::fs::write(&base_file, "later edits\n").unwrap();
        let g = Git::open_in(&exe, &cwd, "verify", review_store(&cwd), None).unwrap();
        assert_eq!(artifact.files, ["builder.txt", "new.txt"]);
        assert_eq!(g.blob(&artifact.revision, "builder.txt").unwrap(), b"reviewed version\n");
        assert_eq!(review_artifact(&exe, &base, &id).unwrap().revision, artifact.revision);
        let patch = std::fs::read_to_string(&artifact.patch_path).unwrap();
        assert!(patch.contains("-baseline\n+reviewed version\n") && patch.contains("+added\n"));
        assert!(!patch.contains("later edits"));
        let check = if cfg!(windows) {
            crate::project::Check { name:"Verify exact file".into(),program:"powershell.exe".into(),
                arguments:"-NoProfile\n-Command\nif ((Get-Content -LiteralPath builder.txt) -ne 'reviewed version') { exit 4 }; Write-Output 'checked copy'".into() }
        } else {
            crate::project::Check { name:"Verify exact file".into(),program:"grep".into(), arguments:"-Fx\nreviewed version\nbuilder.txt".into() }
        };
        let result = crate::project::verify(&artifact, &check);
        assert!(result.passed, "{}", result.output);
        assert_eq!(std::fs::read_to_string(&base_file).unwrap(), "later edits\n");
        let _ = std::fs::remove_file(Path::new(&artifact.patch_path).with_extension("json"));
        let _ = std::fs::remove_file(artifact.patch_path);
        let _ = std::fs::remove_dir_all(review_store(&cwd));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn isolated_review_artifact_survives_removing_builder_worktree() {
        let Some(exe) = git() else { return };
        let id = uuid::Uuid::new_v4().simple().to_string();
        let dir = std::env::temp_dir().join(format!("tandem-review-{id}"));
        std::fs::create_dir_all(&dir).unwrap();
        let run = |args: &[&str]| {
            let out = std::process::Command::new(&exe).args(args).current_dir(&dir)
                .env("GIT_AUTHOR_NAME", "Tandem").env("GIT_AUTHOR_EMAIL", "tandem@localhost")
                .env("GIT_COMMITTER_NAME", "Tandem").env("GIT_COMMITTER_EMAIL", "tandem@localhost")
                .output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            out.stdout
        };
        run(&["init", "-q"]);
        std::fs::write(dir.join(".gitignore"), "tracked.bin\n").unwrap();
        std::fs::write(dir.join("tracked.bin"), [0, 1]).unwrap();
        run(&["add", "-f", ".gitignore", "tracked.bin"]);
        run(&["-c", "core.hooksPath=NUL", "commit", "-qm", "start"]);
        let root = dir.to_string_lossy();
        let build = crate::copies::create(&root, &id, crate::model::Agent::Claude).unwrap();
        let reviewer = crate::copies::create(&root, &id, crate::model::Agent::Codex).unwrap();
        let build_cwd = build.cwd();
        let base = review_base(&exe, &build_cwd, &id).unwrap();
        std::fs::write(Path::new(&build_cwd).join("tracked.bin"), [0, 2]).unwrap();
        let artifact = review_artifact(&exe, &base, &id).unwrap();
        assert_eq!(artifact.files, ["tracked.bin"]);
        assert_eq!(std::fs::read(Path::new(&reviewer.cwd()).join("tracked.bin")).unwrap(), [0, 1]);
        assert!(std::fs::read_to_string(&artifact.patch_path).unwrap().contains("GIT binary patch"));
        crate::copies::remove(&build).unwrap();
        crate::copies::remove(&reviewer).unwrap();
        assert_eq!(run(&["--git-dir", &artifact.git_dir, "show", &format!("{}:tracked.bin", artifact.revision)]), [0, 2]);
        let _ = std::fs::remove_file(Path::new(&artifact.patch_path).with_extension("json"));
        let _ = std::fs::remove_file(artifact.patch_path);
        let _ = std::fs::remove_dir_all(review_store(&base.root));
        let _ = std::fs::remove_dir_all(dir);
    }
    #[test]
    fn take_change_and_undo() {
        let Some(exe) = git() else { return };
        let d = std::env::temp_dir().join(format!("tandem-snap-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(d.join("src")).unwrap();
        let cwd = d.to_string_lossy().to_string();
        std::fs::write(d.join("a.txt"), "one\r\n").unwrap();
        std::fs::write(d.join("src/b.txt"), "b").unwrap();
        std::fs::create_dir_all(d.join("node_modules")).unwrap();
        std::fs::write(d.join("node_modules/x.js"), "x").unwrap();
        let g = Git::open(&exe, &cwd, "t").unwrap();
        let pre = g.take("pre").unwrap();
        std::fs::write(d.join("a.txt"), "two\r\n").unwrap();
        std::fs::write(d.join("c.txt"), "new").unwrap();
        std::fs::remove_file(d.join("src/b.txt")).unwrap();
        std::fs::write(d.join("node_modules/x.js"), "y").unwrap();
        let post = g.take("post").unwrap();
        let mut ch = changed(&exe, &cwd, &pre, &post).unwrap();
        ch.sort();
        assert_eq!(ch, ["a.txt", "c.txt", "src/b.txt"]);
        // Changed again by someone else: left alone.
        std::fs::write(d.join("c.txt"), "edited later").unwrap();
        let u = restore(&exe, &cwd, &pre, Some(&post), &ch).unwrap();
        assert_eq!(u.restored, ["a.txt", "src/b.txt"]);
        assert_eq!(u.kept[0].0, "c.txt");
        assert_eq!(std::fs::read(d.join("a.txt")).unwrap(), b"one\r\n");
        assert_eq!(std::fs::read_to_string(d.join("src/b.txt")).unwrap(), "b");
        // Without a later state to compare with, it goes back regardless.
        let u = restore(&exe, &cwd, &pre, None, &["c.txt".into()]).unwrap();
        assert_eq!(u.restored, ["c.txt"]);
        assert!(!d.join("c.txt").exists());
        let _ = std::fs::remove_dir_all(store(&cwd));
        let _ = std::fs::remove_dir_all(d);
    }
}
