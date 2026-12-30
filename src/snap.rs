//! Snapshots of a project, so an agent's changes can be undone.
//!
//! Undo stages a private temporary tree and retains only changes. The project's own Git
//! repository, if it has one, is never touched. The project's .gitignore files apply, so build
//! output and dependencies are left out.
use crate::util;
#[path = "project_index.rs"]
pub mod index;
#[path="undo.rs"]
mod undo;
#[path="cleanup.rs"]
pub mod cleanup;
pub use undo::Scratch;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, Weak};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

/// Folders that are rebuilt rather than written, and are often not ignored.
const SKIP: &[&str] = &["node_modules/", "target/", ".venv/", "venv/", "__pycache__/", "dist/", "build/", ".next/", "Library/", "Temp/", "obj/", "*.exe", "*.dll", "*.pdb"];

// A cold source capture can include tens of thousands of binary assets.
pub const REVIEW_BUDGET: Duration = Duration::from_secs(15 * 60);
const UNREAL_OUTPUTS: &[&str] = &["Saved", "Intermediate", "DerivedDataCache", "Binaries", ".vs"];

fn unreal(root: &Path) -> bool {
    std::fs::read_dir(root).into_iter().flatten().flatten().any(|e| {
        e.path().extension().is_some_and(|ext| ext.eq_ignore_ascii_case("uproject"))
    })
}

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
    let normal = util::data_dir().join("snapshots").join(folder_key(cwd));
    let legacy = legacy_review_store(cwd);
    // Keep references to older stores resolvable until the user clears them.
    if !normal.exists() && legacy.join("HEAD").is_file() { legacy } else { normal }
}

pub(crate) fn folder_key(cwd: &str) -> String {
    let key = util::norm_path(cwd);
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
    unreal: bool,
    owner: Option<Weak<()>>,
}
impl Git {
    #[cfg(test)]
    fn open(exe: &Path, cwd: &str, index: &str) -> Result<Self, String> {
        Self::open_in(exe, cwd, index, store(cwd), None)
    }

    fn open_in(exe: &Path, cwd: &str, index: &str, dir: PathBuf, deadline: Option<Instant>) -> Result<Self, String> {
        let g = Self { exe: exe.into(), dir: dir.clone(), cwd: cwd.into(), index: dir.join(format!("index-{index}")), deadline, owner: None, unreal: unreal(Path::new(cwd)) };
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
        if self.owner.as_ref().is_some_and(|w| w.strong_count() == 0) {
            return Err("Checkpoint cancelled.".into());
        }
        let timeout = || format!("Git checkpoint timed out at git {} in {}.", args.iter().find(|a| !a.starts_with('-')).unwrap_or(&"command"), self.cwd.display());
        if self.deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            return Err(timeout());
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
        c.args(["-c", if cfg!(windows) { "core.hooksPath=NUL" } else { "core.hooksPath=/dev/null" }, "-c", if self.unreal { "core.looseCompression=0" } else { "core.looseCompression=1" }]).args(args).current_dir(&self.cwd);
        c.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() }).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut ch = c.spawn().map_err(|e| e.to_string())?;
        // Drain output and observe cancellation even when Git is reading a
        // large list of paths slowly on stdin.
        let writer = input.zip(ch.stdin.take()).map(|(bytes, mut stdin)| {
            use std::io::Write;
            let bytes = bytes.to_vec();
            std::thread::spawn(move || stdin.write_all(&bytes))
        });
        let o = match self.deadline {
            Some(deadline) => util::wait_cancellable(ch, deadline, None, || self.owner.as_ref().is_some_and(|w| w.strong_count() == 0)),
            None => ch.wait_with_output(),
        }.map_err(|error| {
            if error.kind() == std::io::ErrorKind::TimedOut { timeout() } else { error.to_string() }
        })?;
        if o.status.success() {
            if let Some(writer) = writer {
                writer.join().map_err(|_| "Git input failed")?.map_err(|e| e.to_string())?;
            }
            Ok(o.stdout)
        } else {
            Err(util::one_line(&String::from_utf8_lossy(&o.stderr), 300))
        }
    }
    fn text(&self, args: &[&str]) -> Result<String, String> {
        Ok(String::from_utf8_lossy(&self.run(args, None)?).trim().to_string())
    }
    fn cache(&self) -> PathBuf {
        self.dir.join(if self.unreal { "index-unreal-v1" } else { "index-source-v1" })
    }

    // Each job owns its index. Reuse Git's file stats, never a previous job's
    // change list. Re-evaluate ignore rules before staging additions and deletions.
    fn stage(&self, review: bool) -> Result<(), String> {
        let cache = self.cache();
        if std::fs::copy(&cache, &self.index).is_ok() {
            match self.run(&["ls-files", "--cached", "--ignored", "--exclude-standard", "-z"], None) {
                Ok(paths) if !paths.is_empty() => {
                    self.run(&["update-index", "--force-remove", "-z", "--stdin"], Some(&paths))?;
                }
                Ok(_) => {}
                Err(_) => {
                    let _ = std::fs::remove_file(&self.index);
                    self.run(&["read-tree", "--empty"], None)?;
                }
            }
        } else {
            let _ = std::fs::remove_file(&self.index);
            self.run(&["read-tree", "--empty"], None)?;
        }
        let mut args = vec!["add", "--all"];
        if !review { args.push("--ignore-errors"); }
        args.extend(["--", "."]);
        // A content folder can legitimately be called Saved or Binaries.
        // A literal directory prefix makes git add treat an ignored directory
        // as explicitly requested even in a negative pathspec. Match the same
        // first character as a glob so Git leaves ignored directories alone.
        let exclusions: Vec<_> = UNREAL_OUTPUTS.iter().flat_map(|d| {
            let (first, rest) = d.split_at(1);
            [
                format!(":(exclude,glob)[{first}]{rest}/**"),
                format!(":(exclude,glob)[P]lugins/**/{d}/**"),
            ]
        }).collect();
        if self.unreal { args.extend(exclusions.iter().map(String::as_str)); }
        match self.run(&args, None) {
            Err(e) if !review && (e.contains("unable to index file") || e.contains("Permission denied")) => Ok(()),
            result => result.map(|_| ()),
        }
    }

    fn publish_index(&self) -> Result<(), String> {
        std::fs::rename(&self.index, self.cache()).map_err(|e| e.to_string())
    }

    /// Everything in the folder now, as a commit kept by a name of its own.
    #[cfg(test)]
    fn take(&self, name: &str) -> Result<String, String> {
        // Files that cannot be read just now, such as locked ones, are left as they were.
        self.stage(false)?;
        let tree = self.text(&["write-tree"])?;
        let commit = self.text(&["commit-tree", &tree, "-m", name])?;
        self.run(&["update-ref", &format!("refs/tandem/{name}"), &commit], None)?;
        let _ = self.publish_index();
        Ok(commit)
    }
    // Missing and unreadable are different. A broken store must never look like
    // a file that the agent created and can therefore delete on undo.
    fn checked_blob(&self, revision:&str, path:&str)->Result<Option<Vec<u8>>,String>{
        let row=self.run(&["--literal-pathspecs","ls-tree","-z",revision,"--",path],None)?;
        if row.is_empty(){return Ok(None)}
        let header=row.split(|b|*b==b'\t').next().unwrap_or_default();
        let header=std::str::from_utf8(header).map_err(|e|e.to_string())?;
        if !header.starts_with("100") || !header.contains(" blob "){return Err("Undo expected a regular file.".into())}
        self.run(&["cat-file","blob",&format!("{revision}:{path}")],None).map(Some)
    }

    /// The file at a snapshot, or None if it was not there.
    #[cfg(test)]
    fn blob(&self, commit: &str, path: &str) -> Option<Vec<u8>> {
        self.run(&["cat-file", "blob", &format!("{commit}:{path}")], None).ok()
    }
}


/// What changed between two snapshots: paths, relative to the project.
pub fn changed(exe: &Path, cwd: &str, pre: &str, post: &str) -> Result<Vec<String>, String> {
    if post=="empty"{return Ok(vec![])}
    let g = undo::open(exe,cwd,pre)?;
    if pre.starts_with("delta:"){changed_in(&g,"refs/tandem/before","refs/tandem/after")}else{changed_in(&g, pre, post)}
}

fn changed_in(g: &Git, pre: &str, post: &str) -> Result<Vec<String>, String> {
    let out = g.run(&["diff-tree", "-r", "-z", "--no-renames", "--name-only", pre, post], None)?;
    Ok(out.split(|b| *b == 0).filter(|p| !p.is_empty()).map(|p| String::from_utf8_lossy(p).into_owned()).collect())
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct ReviewBase {
    #[serde(default)]
    batch:String,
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
    g.stage(true)?;
    let mut forced = false;
    if tracked_repo {
        // A tracked file remains part of a review even when it now matches an ignore rule.
        let tracked = crate::copies::tracked(&g.cwd)?;
        let staged = g.run(&["ls-files", "-z"], None)?;
        let present: std::collections::HashSet<_> = staged.split(|b| *b == 0).collect();
        let mut paths = Vec::new();
        for path in tracked.into_iter().filter(|p| !present.contains(p.as_bytes()) && std::fs::symlink_metadata(g.cwd.join(p)).is_ok()) {
            paths.extend(path.as_bytes());
            paths.push(0);
        }
        if !paths.is_empty() {
            // Keep review-only files out of the reusable undo index. Force-read
            // them on every review, even inside a generated directory.
            let pending = g.index.with_extension("cache");
            if std::fs::copy(&g.index, &pending).is_ok() {
                let _ = std::fs::rename(&pending, g.cache());
            }
            let _ = std::fs::remove_file(pending);
            forced = true;
            g.run(&["update-index", "--add", "--replace", "-z", "--stdin"], Some(&paths))?;
        }
    }
    let tree = g.text(&["write-tree"])?;
    let revision = g.text(&["commit-tree", &tree, "-m", name])?;
    g.run(&["update-ref", &format!("refs/tandem/{name}"), &revision], None)?;
    if !forced { let _ = g.publish_index(); }
    Ok(revision)
}

fn review_base(owner: Option<Weak<()>>, exe: &Path, cwd: &str, id: &str) -> Result<ReviewBase, String> {
    let repo = crate::copies::owning_repo(cwd);
    let root = repo.as_deref().unwrap_or_else(|| Path::new(cwd)).to_string_lossy().into_owned();
    let index = format!("review-{id}");
    if !undo::valid(id){return Err("Invalid review identifier".into())}
    let folder=util::data_dir().join("reviews/runs").join(id);
    std::fs::create_dir_all(&folder).and_then(|_|std::fs::write(folder.join("tandem-review"),b"1")).map_err(|e|e.to_string())?;
    let mut g = Git::open_in(exe, &root, &index, folder.join("git"), Some(Instant::now() + REVIEW_BUDGET))?;
    g.owner = owner;
    let revision = using_index(&g, || {
        review_tree(&g, &format!("reviews/{id}-base"), repo.is_some())
    })?;
    let subdirectory = Path::new(cwd).canonicalize().ok().and_then(|cwd| {
        let root = Path::new(&root).canonicalize().ok()?;
        cwd.strip_prefix(root).ok().map(|path| path.to_string_lossy().into_owned())
    }).unwrap_or_default();
    Ok(ReviewBase { batch:id.to_owned(), revision, root, tracked_repo: repo.is_some(), subdirectory })
}

fn review_artifact(owner: Option<Weak<()>>, exe: &Path, base: &ReviewBase, id: &str) -> Result<ReviewArtifact, String> {
    if !undo::valid(id){return Err("Invalid review identifier".into())}
    let folder=if base.batch.is_empty(){util::data_dir().join("reviews")}
        else if undo::valid(&base.batch){util::data_dir().join("reviews/runs").join(&base.batch)}
        else{return Err("Invalid review batch".into())};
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
    let mut g = Git::open_in(exe, &base.root, &index, if base.batch.is_empty(){review_store(&base.root)}else{folder.join("git")}, Some(Instant::now() + REVIEW_BUDGET))?;
    g.owner = owner;
    let revision = using_index(&g, || {
        review_tree(&g, &format!("reviews/{id}"), base.tracked_repo)
    })?;
    let files = changed_in(&g, &base.revision, &revision)?;
    g.run(&["diff", &format!("--output={}",path.display()), "--binary", "--full-index", "--no-renames", "--no-ext-diff", "--no-textconv", &base.revision, &revision], None)?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let artifact = ReviewArtifact { id: id.into(), base_revision: base.revision.clone(), revision, git_dir: g.dir.to_string_lossy().into_owned(), patch_path: path.to_string_lossy().into_owned(), files, check_subdirectory: base.subdirectory.clone() };
    let bytes = serde_json::to_vec(&artifact).map_err(|e| e.to_string())?;
    let pending = manifest.with_extension("tmp");
    std::fs::write(&pending, bytes).and_then(|_| std::fs::rename(&pending, &manifest)).map_err(|e| e.to_string())?;
    Ok(artifact)
}

fn review_store(cwd: &str) -> PathBuf {
    let legacy = legacy_review_store(cwd);
    if legacy.join("HEAD").is_file() { legacy } else { store(cwd) }
}

fn legacy_review_store(cwd: &str) -> PathBuf {
    util::data_dir().join("reviews").join("revisions").join(folder_key(cwd))
}

fn using_index<T>(g: &Git, work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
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
    let g = undo::open(exe,cwd,pre)?;
    let (pre,post)=if pre.starts_with("delta:"){("refs/tandem/before",post.map(|_|"refs/tandem/after"))}else{(pre,post)};
    for revision in [Some(pre),post].into_iter().flatten(){
        g.run(&["cat-file","-e",&format!("{revision}^{{tree}}")],None)
            .map_err(|_|"This snapshot has expired. No files were changed.")?;
    }
    let mut u = Undone { restored: vec![], kept: vec![] };
    for p in paths {
        let file=crate::api_files::resolve(Path::new(cwd),p,true).map_err(|e|e.to_string())?;
        let now = match std::fs::read(&file){
            Ok(data)=>Some(data), Err(e) if e.kind()==std::io::ErrorKind::NotFound=>None, Err(e)=>return Err(e.to_string())
        };
        if let Some(post) = post
            && now != g.checked_blob(post,p)?
        {
            u.kept.push((p.clone(), "changed again since".into()));
            continue;
        }
        let before=g.checked_blob(pre,p)?;
        if before.is_none() && pre=="refs/tandem/before" && g.checked_blob("refs/tandem/after",p)?.is_none(){
            return Err("No saved version of this path in this undo record.".into())
        }
        let r = match before {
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

/// Clean up completed review batches and compact undo, then expire legacy refs.
pub fn prune(exe: &Path, days: i64) {
    undo::prune();
    let _=cleanup::finished(&util::data_dir());
    let data = util::data_dir();
    let roots = [data.join("snapshots"), data.join("reviews/revisions")];
    let cutoff = (chrono::Utc::now() - chrono::Duration::days(days)).timestamp();
    let deadline = Instant::now() + Duration::from_secs(5);
    for e in roots.into_iter().filter_map(|root| std::fs::read_dir(root).ok()).flatten().flatten() {
        if Instant::now() >= deadline {
            break;
        }
        let Ok(cwd) = std::fs::read_to_string(e.path().join("project.txt")) else { continue };
        if !Path::new(&cwd).is_dir() {
            continue;
        }
        let Ok(mut g) = Git::open_in(exe, &cwd, "prune", e.path(), Some(deadline)) else { continue };
        // Git must keep the objects referenced by the incremental index.
        g.index = g.cache();
        let Ok(refs) = g.text(&["for-each-ref", "--format=%(refname) %(committerdate:unix)", "refs/tandem/"]) else { continue };
        let old: Vec<&str> = refs.lines().filter_map(|l| l.split_once(' ')).filter(|(r, t)| !r.starts_with("refs/tandem/reviews/") && t.parse::<i64>().is_ok_and(|t| t < cutoff)).map(|(r, _)| r).collect();
        if old.is_empty() {
            continue;
        }
        let input: String = old.iter().map(|r| format!("delete {r}\n")).collect();
        let _ = g.run(&["update-ref", "--stdin"], Some(input.as_bytes()));
        let _ = g.run(&["gc", "--quiet"], None);
    }
}

/// A request to the worker. Snapshots of one project must not run at once, so they go through it in turn.
pub enum Job {
    Index(index::Request),
    Take { cwd: String, scratch:Arc<Scratch>, before:bool, deadline: Instant, reply: Box<dyn FnOnce(Result<String, String>) + Send> },
    Prune,
    ReviewBase { owner: Weak<()>, cwd: String, id: String, reply: Box<dyn FnOnce(Result<ReviewBase, String>) + Send> },
    ReviewArtifact { owner: Weak<()>, base: ReviewBase, id: String, reply: Box<dyn FnOnce(Result<ReviewArtifact, String>) + Send> },
}

pub fn worker() -> Option<Sender<Job>> {
    let exe = git()?;
    let (tx, rx): (Sender<Job>, Receiver<Job>) = channel();
    std::thread::spawn(move || {
        // Only serialize jobs sharing a project. A large first capture must
        // never use up another project's pre-turn deadline.
        let queues = Arc::new(Mutex::new(HashMap::<String, VecDeque<Job>>::new()));
        let mut prune_at: Option<Instant> = None;
        loop {
            let j = match prune_at {
                Some(at) => match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
                    Ok(job) => job,
                    Err(RecvTimeoutError::Timeout) => {
                        if queues.lock().unwrap().is_empty() {
                            prune_at = None;
                            prune(&exe, 14);
                        } else {
                            prune_at = Some(Instant::now() + Duration::from_secs(2));
                        }
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                },
                None => match rx.recv() {
                    Ok(job) => job,
                    Err(_) => break,
                },
            };
            let key = match &j {
                Job::Prune => {
                    prune_at.get_or_insert_with(||Instant::now() + Duration::from_secs(2));
                    continue;
                }
                Job::Index(request) => folder_key(&request.cwd),
                Job::ReviewArtifact { base, .. } => folder_key(&base.root),
                Job::ReviewBase { cwd, .. } => crate::copies::owning_repo(cwd)
                    .map_or_else(|| folder_key(cwd), |root| folder_key(&root.to_string_lossy())),
                Job::Take { cwd, .. } => folder_key(cwd),
            };
            {
                let mut all = queues.lock().unwrap();
                if let Some(queue) = all.get_mut(&key) {
                    queue.push_back(j);
                    continue;
                }
                all.insert(key.clone(), VecDeque::from([j]));
            }
            let (queues, exe) = (Arc::clone(&queues), exe.clone());
            std::thread::spawn(move || loop {
                let job = {
                    let mut all = queues.lock().unwrap();
                    let Some(job) = all.get_mut(&key).and_then(VecDeque::pop_front) else {
                        all.remove(&key);
                        break;
                    };
                    job
                };
                match job {
                    Job::Index(request) => request.run(&exe),
                    Job::Take { cwd, scratch, before, deadline, reply } => {
                        let result = if Instant::now() >= deadline {
                            Err(format!("The Git checkpoint for {cwd} expired in the queue."))
                        } else {
                            scratch.take(&exe,&cwd,before,deadline)
                        };
                        reply(result);
                    }
                    Job::ReviewBase { owner, cwd, id, reply } => reply(review_base(Some(owner), &exe, &cwd, &id)),
                    Job::ReviewArtifact { owner, base, id, reply } => reply(review_artifact(Some(owner), &exe, &base, &id)),
                    Job::Prune => unreachable!(),
                }
            });
        }
    });
    Some(tx)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_busy_project_only_queues_its_own_jobs() {
        let Some(worker) = worker() else { return };
        let dir = std::env::temp_dir().join(format!("tandem-queue-{}", uuid::Uuid::new_v4()));
        let project = |name: &str| {
            let path = dir.join(name);
            std::fs::create_dir_all(&path).unwrap();
            path.to_string_lossy().into_owned()
        };
        let (a, b) = (project("a"), project("b"));
        let (tx, rx) = channel();
        let (release, hold) = channel();
        for (cwd, name, gate) in [(&a, "first", Some(hold)), (&a, "second", None), (&b, "other", None)] {
            let tx = tx.clone();
            worker.send(Job::Take {
                cwd: cwd.clone(), scratch:Scratch::new().unwrap(), before:true, deadline: Instant::now() + Duration::from_secs(30),
                reply: Box::new(move |result| {
                    result.unwrap();
                    tx.send(name).unwrap();
                    if let Some(gate) = gate { gate.recv_timeout(Duration::from_secs(20)).unwrap(); }
                }),
            }).unwrap();
        }
        let next = || rx.recv_timeout(Duration::from_secs(10)).unwrap();
        let mut first = [next(), next()];
        first.sort();
        assert_eq!(first, ["first", "other"]);
        release.send(()).unwrap();
        assert_eq!(next(), "second");
        for cwd in [a, b] { let _ = std::fs::remove_dir_all(store(&cwd)); }
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unreal_cache_refreshes_assets_deletions_and_ignores() {
        let Some(exe) = git() else { return };
        let id = uuid::Uuid::new_v4().simple().to_string();
        let dir = std::env::temp_dir().join(format!("tandem-ue-{id}"));
        for folder in ["Content", "Saved", "Plugins/Test/Intermediate", "DerivedDataCache", "Binaries"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            std::fs::write(dir.join(folder).join("A.uasset"), [0, 1]).unwrap();
        }
        let cwd = dir.to_string_lossy();
        std::fs::write(dir.join("Game.uproject"), "{}").unwrap();
        std::fs::create_dir_all(dir.join("Content/Saved")).unwrap();
        std::fs::write(dir.join("Content/Saved/Map.umap"), [0, 9]).unwrap();
        std::fs::write(dir.join("old"), "delete").unwrap();
        std::fs::write(dir.join("scratch"), "ignore later").unwrap();
        let g = Git::open(&exe, &cwd, "ue").unwrap();
        let pre = g.take("pre").unwrap();
        assert_eq!(g.text(&["ls-tree", "-r", "--name-only", &pre]).unwrap(), "Content/A.uasset\nContent/Saved/Map.umap\nGame.uproject\nold\nscratch");
        std::fs::remove_file(dir.join("old")).unwrap();
        std::fs::write(dir.join(".gitignore"), "scratch\n/Saved/\n/DerivedDataCache/\n/Binaries/\n/Plugins/\n").unwrap();
        std::fs::write(dir.join("Content/A.uasset"), [0, 2]).unwrap();
        let revision=review_tree(&g,&id,false).unwrap();
        assert_eq!(changed_in(&g, &pre, &revision).unwrap(), [".gitignore", "Content/A.uasset", "old", "scratch"]);
        std::fs::write(g.cache(), "broken").unwrap();
        let post = g.take("post").unwrap();
        assert!(changed_in(&g, &revision, &post).unwrap().is_empty());
        let _ = std::fs::remove_dir_all(g.dir);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    #[ignore = "set TANDEM_REVIEW_PROBE to a local project to time real captures"]
    fn live_review_capture() {
        let exe = git().unwrap();
        let cwd = std::env::var("TANDEM_REVIEW_PROBE").unwrap();
        let id = uuid::Uuid::new_v4().simple().to_string();
        let start = Instant::now();
        let base = review_base(None, &exe, &cwd, &id).unwrap();
        println!("baseline {:?} {}", start.elapsed(), base.root);
        let start = Instant::now();
        let artifact = review_artifact(None, &exe, &base, &id).unwrap();
        println!("handoff {:?} {} changes", start.elapsed(), artifact.files.len());
        let g = Git::open(&exe, &base.root, &id).unwrap();
        let start = Instant::now();
        g.take(&id).unwrap();
        println!("undo {:?}", start.elapsed());
        g.run(&["update-ref", "-d", &format!("refs/tandem/{id}")], None).unwrap();
        let review = Git::open_in(&exe, &base.root, &id, PathBuf::from(&artifact.git_dir), None).unwrap();
        for suffix in ["", "-base"] {
            review.run(&["update-ref", "-d", &format!("refs/tandem/reviews/{id}{suffix}")], None).unwrap();
        }
        std::fs::remove_file(Path::new(&artifact.patch_path).with_extension("json")).unwrap();
        std::fs::remove_file(artifact.patch_path).unwrap();
    }
    #[test]
    fn review_patch_and_revision_stay_pinned_after_source_changes() {
        let Some(exe) = git() else { return };
        let dir = std::env::temp_dir().join(format!("tandem-review-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let cwd = dir.to_string_lossy().into_owned();
        let id = uuid::Uuid::new_v4().simple().to_string();
        let base_file = dir.join("builder.txt");
        std::fs::write(&base_file, "baseline\n").unwrap();
        let base = review_base(None, &exe, &cwd, &id).unwrap();
        std::fs::write(&base_file, "reviewed version\n").unwrap();
        std::fs::write(dir.join("new.txt"), "added\n").unwrap();
        let artifact = review_artifact(None, &exe, &base, &id).unwrap();
        std::fs::write(&base_file, "later edits\n").unwrap();
        let g = Git::open_in(&exe, &cwd, "verify", PathBuf::from(&artifact.git_dir), None).unwrap();
        assert_eq!(artifact.files, ["builder.txt", "new.txt"]);
        assert_eq!(g.blob(&artifact.revision, "builder.txt").unwrap(), b"reviewed version\n");
        assert_eq!(review_artifact(None, &exe, &base, &id).unwrap().revision, artifact.revision);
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
        let _ = std::fs::remove_dir_all(util::data_dir().join("reviews/runs").join(id));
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
        run(&["-c", if cfg!(windows) { "core.hooksPath=NUL" } else { "core.hooksPath=/dev/null" }, "commit", "-qm", "start"]);
        let root = dir.to_string_lossy();
        let build = crate::copies::create(&root, &id, crate::model::Agent::Claude).unwrap();
        let reviewer = crate::copies::create(&root, &id, crate::model::Agent::Codex).unwrap();
        let build_cwd = build.cwd();
        let base = review_base(None, &exe, &build_cwd, &id).unwrap();
        std::fs::write(Path::new(&build_cwd).join("tracked.bin"), [0, 2]).unwrap();
        let artifact = review_artifact(None, &exe, &base, &id).unwrap();
        assert_eq!(artifact.files, ["tracked.bin"]);
        assert_eq!(std::fs::read(Path::new(&reviewer.cwd()).join("tracked.bin")).unwrap(), [0, 1]);
        assert!(std::fs::read_to_string(&artifact.patch_path).unwrap().contains("GIT binary patch"));
        crate::copies::remove(&build).unwrap();
        crate::copies::remove(&reviewer).unwrap();
        assert_eq!(run(&["--git-dir", &artifact.git_dir, "show", &format!("{}:tracked.bin", artifact.revision)]), [0, 2]);
        let _ = std::fs::remove_file(Path::new(&artifact.patch_path).with_extension("json"));
        let _ = std::fs::remove_file(artifact.patch_path);
        let _ = std::fs::remove_dir_all(util::data_dir().join("reviews/runs").join(id));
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
