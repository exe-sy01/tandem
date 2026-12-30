//! Read-only, per-project local Graphify maps. All Python and disk work runs off the UI thread.
use crate::{api_files, context, util};
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

const MIB: usize = 1024 * 1024;
const VERSION: &str = "graphifyy==0.9.138";

#[derive(Deserialize, Debug)]
pub struct Node(pub String, pub String, pub usize);
#[derive(Deserialize, Debug)]
pub struct Edge(pub usize, pub usize, pub String, pub bool);
#[derive(Deserialize, Default, Debug)]
pub struct Map {
    pub files: usize,
    pub parsed: usize,
    pub nodes: Vec<Node>,
    pub edges: Vec<Edge>,
    #[serde(skip)]
    pub bytes: u64,
    #[serde(skip)]
    links: Vec<Vec<usize>>,
    #[serde(skip)]
    terms: HashMap<String, Vec<(usize, u32)>>,
}

impl Map {
    fn prepare(&mut self, allowed: &HashSet<&str>) -> Result<()> {
        self.terms.clear();
        self.links = vec![vec![]; self.nodes.len()];
        for (i, Node(label, path, _)) in self.nodes.iter().enumerate() {
            ensure!(
                allowed.contains(path.as_str()),
                "Graph contains an unindexed path"
            );
            let stem = Path::new(path)
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy();
            let mut terms = HashMap::new();
            for t in context::words(&stem) {
                terms.insert(t, 2);
            }
            let split = label
                .chars()
                .flat_map(|c| {
                    if c.is_uppercase() {
                        [Some(' '), Some(c)]
                    } else {
                        [None, Some(c)]
                    }
                })
                .flatten()
                .collect::<String>();
            for t in context::words(&split)
                .into_iter()
                .chain(context::words(label))
            {
                terms.insert(t, 6);
            }
            terms.insert(
                label
                    .trim_matches(|c: char| !c.is_alphanumeric())
                    .to_lowercase(),
                12,
            );
            for (term, weight) in terms {
                self.terms.entry(term).or_default().push((i, weight));
            }
        }
        for (k, Edge(a, b, _, _)) in self.edges.iter().enumerate() {
            ensure!(
                *a < self.nodes.len() && *b < self.nodes.len(),
                "Invalid graph relationship"
            );
            self.links[*a].push(k);
            self.links[*b].push(k);
        }
        for row in &mut self.links {
            row.sort_by_key(|&k| {
                let e = &self.edges[k];
                (
                    !matches!(e.2.as_str(), "calls" | "uses" | "imports" | "inherits"),
                    e.3,
                )
            });
        }
        Ok(())
    }
    pub fn search(&self, q: &str, n: usize) -> Vec<usize> {
        let mut scores = HashMap::<usize, u32>::new();
        let mut terms = context::words(q);
        for word in q.split(|c: char| !c.is_alphanumeric() && c != '_').take(64) {
            if word.contains('_') || (q.trim() == word && !word.is_empty()) {
                terms.insert(word.to_lowercase());
            }
        }
        for word in terms {
            if let Some(list) = self.terms.get(&word) {
                let bonus = if list.len() <= 8 { 4 } else { 1 };
                for &(i, w) in list {
                    *scores.entry(i).or_default() += w * bonus;
                }
            }
        }
        let mut result: Vec<_> = scores.into_iter().collect();
        result.sort_unstable_by_key(|&(i, s)| (std::cmp::Reverse((s, self.links[i].len())), i));
        result.into_iter().take(n).map(|(i, _)| i).collect()
    }
    pub fn neighbours(&self, i: usize, incoming: bool) -> impl Iterator<Item = (usize, &Edge)> {
        self.links[i].iter().filter_map(move |&k| {
            let e = &self.edges[k];
            ((e.1 == i) == incoming).then_some((if incoming { e.0 } else { e.1 }, e))
        })
    }
    pub fn describe(&self, i: usize) -> String {
        let Node(label, path, line) = &self.nodes[i];
        format!("{label} ({path}:{line})")
    }
    pub fn query(&self, q: &str, impact: bool, budget: usize) -> String {
        let mut text = String::new();
        let mut seen = HashSet::new();
        for i in self.search(q, 4) {
            text.push_str(&format!("{}\n", self.describe(i)));
            for incoming in [true, false] {
                if impact && !incoming {
                    continue;
                }
                for (j, e) in self
                    .neighbours(i, incoming)
                    .take(if impact { 10 } else { 3 })
                {
                    if !seen.insert((e.0, e.1, &e.2)) {
                        continue;
                    }
                    let arrow = if incoming { "<−" } else { "−>" };
                    let confidence = if e.3 { " (inferred)" } else { "" };
                    text.push_str(&format!(
                        " {arrow} {}{confidence} {}\n",
                        e.2,
                        self.describe(j)
                    ));
                }
            }
            if context::tokens(&text) >= budget {
                break;
            }
        }
        context::excerpt(&text, budget)
    }
}

fn home() -> PathBuf {
    util::data_dir().join("intelligence")
}
fn runtime() -> PathBuf {
    home().join("runtime-0.9.138")
}
fn python() -> PathBuf {
    runtime().join(if cfg!(windows) {
        "Scripts/python.exe"
    } else {
        "bin/python"
    })
}
fn file(cwd: &str) -> PathBuf {
    home().join(format!(
        "{:x}.gz",
        Sha256::digest(crate::project::key(cwd).as_bytes())
    ))
}
pub fn size(cwd: &str) -> u64 {
    fs::metadata(file(cwd)).map_or(0, |m| m.len())
}
pub fn ready() -> bool {
    python().is_file() && runtime().join("ready").is_file()
}

fn prune(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        // The exclusive process lock prevents pruning a live job. Clean up
        // interrupted workers only inside Tandem's private scratch namespace.
        if entry.file_type().is_ok_and(|t| t.is_dir())
            && entry
                .file_name()
                .to_str()
                .and_then(|n| n.strip_prefix("job-"))
                .is_some_and(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()))
            && path.join(".tandem-scratch").is_file()
        {
            let _ = fs::remove_dir_all(&path);
            continue;
        }
        if !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        if path.extension().is_some_and(|ext| ext == "gz")
            && path
                .file_stem()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.len() == 64 && n.bytes().all(|b| b.is_ascii_hexdigit()))
            && entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|m| m.elapsed().ok())
                .is_some_and(|d| d.as_secs() > 30 * 86400)
        {
            let _ = fs::remove_file(path);
        }
    }
}

#[derive(Default)]
struct Control {
    stop: AtomicBool,
    phase: Mutex<String>,
}
impl Control {
    fn phase(&self, msg: &str) {
        *self.phase.lock().unwrap() = msg.into();
    }
    fn cancelled(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }
    fn run(&self, cmd: &mut Command, scratch: &Path, limit: usize) -> Result<Vec<u8>> {
        ensure!(!self.cancelled(), "Stopped");
        let child = util::quiet(cmd)
            .current_dir(scratch)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        util::adopt(&child);
        let result = util::wait_cancellable(
            child,
            Instant::now() + Duration::from_secs(600),
            Some(limit),
            || self.cancelled(),
        )?;
        if !result.status.success() {
            let stderr = String::from_utf8_lossy(&result.stderr);
            let msg = stderr
                .lines()
                .rev()
                .find(|s| !s.trim().is_empty())
                .unwrap_or("Graphify stopped unexpectedly");
            anyhow::bail!("{}", util::clip(msg, 350))
        }
        Ok(result.stdout)
    }
    fn install(&self, scratch: &Path) -> Result<()> {
        self.phase("Preparing Graphify installer…");
        let name = if cfg!(windows) { "uv.exe" } else { "uv" };
        let uv = if let Some(uv) = util::which(name).filter(|p| p.is_absolute()) {
            uv
        } else {
            let dest = scratch.join(name);
            let base = if cfg!(windows) {
                "python.exe"
            } else {
                "python3"
            };
            let host = util::which(base)
                .or_else(|| util::which("py.exe"))
                .context("Install Python 3 or uv, then retry setup.")?;
            self.run(
                Command::new(host)
                    .args(["-I", "-X", "utf8", "-c", include_str!("graph_setup.py")])
                    .arg(&dest),
                scratch,
                65536,
            )
            .context("Could not prepare uv. Check Python 3 or install uv.")?;
            dest
        };
        let mut tool = Command::new(&uv);
        tool.args(["--no-config", "--no-cache"])
            .env("UV_PYTHON_INSTALL_DIR", home().join("python"));
        self.phase("Creating an isolated Python environment…");
        self.run(
            tool.args(["venv", "--allow-existing", "--python", ">=3.11.5,<3.15"])
                .arg(runtime()),
            scratch,
            65536,
        )?;
        self.phase("Installing Graphify and language parsers…");
        self.run(
            Command::new(uv)
                .args(["--no-config", "--no-cache", "pip", "install", "--python"])
                .arg(python())
                .arg(VERSION),
            scratch,
            65536,
        )?;
        self.phase("Verifying Graphify…");
        self.run(
            Command::new(python()).args(["-I", "-c", "import graphify.extract"]),
            scratch,
            65536,
        )?;
        fs::write(runtime().join("ready"), VERSION)?;
        Ok(())
    }
}

fn source(path: &str) -> bool {
    let p = path.to_ascii_lowercase();
    if p.split('/').any(|part| {
        part.starts_with('.')
            || matches!(
                part,
                "vendor"
                    | "thirdparty"
                    | "third_party"
                    | "node_modules"
                    | "dist"
                    | "build"
                    | "intermediate"
                    | "binaries"
                    | "target"
                    | "generated"
                    | "obj"
                    | "venv"
                    | "graphify-out"
            )
    }) || p.contains(".min.")
        || p.contains(".generated.")
    {
        return false;
    }
    matches!(
        p.rsplit_once('.').map(|(_, ext)| ext),
        Some(
            "rs" | "c"
                | "h"
                | "cc"
                | "cpp"
                | "hpp"
                | "cs"
                | "go"
                | "lua"
                | "py"
                | "js"
                | "jsx"
                | "ts"
                | "tsx"
                | "mjs"
                | "java"
                | "kt"
                | "rb"
                | "php"
                | "swift"
                | "scala"
                | "zig"
                | "gd"
        )
    )
}

fn build(c: &Control, cwd: &str, scratch: &Path, limit: usize, force: bool) -> Result<Map> {
    c.phase("Checking indexed sources…");
    let root = Path::new(cwd);
    let real = root.canonicalize()?;
    ensure!(
        real.parent().is_some()
            && !util::data_dir().canonicalize()?.starts_with(&real)
            && !util::is_talk_dir(cwd),
        "Choose a project source folder"
    );
    let catalog = crate::snap::index::catalog(cwd);
    ensure!(
        catalog.metadata()?.len() <= 32 * MIB as u64,
        "Index too large. Choose a smaller project folder."
    );
    let bytes = fs::read(catalog)?;
    let mut paths = Vec::new();
    let mut total = 0;
    for b in bytes.split(|&b| b == 0) {
        ensure!(!c.cancelled(), "Stopped");
        let Ok(name) = std::str::from_utf8(b) else {
            continue;
        };
        if !source(name) {
            continue;
        }
        let Ok(p) = api_files::resolve(root, name, false) else {
            continue;
        };
        let Ok(m) = p.metadata() else { continue };
        if !m.is_file() || m.len() > 2 * MIB as u64 {
            continue;
        }
        total += m.len();
        ensure!(
            total <= 128 * MIB as u64 && paths.len() < 20000,
            "Over 20,000 files or 128 MiB of code. Choose a smaller project folder."
        );
        paths.push(name);
    }
    let manifest = scratch.join("paths.json");
    fs::write(&manifest, serde_json::to_vec(&paths)?)?;
    let saved = file(cwd);
    c.phase(&format!(
        "Mapping relationships across {} files…",
        paths.len()
    ));
    let out = c.run(
        Command::new(python())
            .args(["-I", "-B", "-X", "utf8", "-c", include_str!("graph_map.py")])
            .arg(root)
            .arg(manifest)
            .arg(&saved)
            .arg(limit.to_string())
            .arg(if force { "rebuild" } else { "refresh" }),
        scratch,
        64 * MIB,
    )?;
    let mut map: Map = serde_json::from_slice(&out).context("Could not read Graphify results")?;
    map.prepare(&paths.into_iter().collect())?;
    ensure!(!c.cancelled(), "Stopped");
    let tmp = scratch.join("new.gz");
    if tmp.is_file() {
        ensure!(
            tmp.metadata()?.len() <= limit as u64,
            "Graph exceeds storage budget"
        );
        fs::rename(tmp, &saved)?;
    } else {
        fs::OpenOptions::new()
            .write(true)
            .open(&saved)?
            .set_modified(std::time::SystemTime::now())?;
    }
    map.bytes = saved.metadata()?.len();
    Ok(map)
}

#[derive(Clone, Copy)]
enum Action {
    Install,
    Refresh(usize, bool),
    Clear,
    Prune,
}
struct Task {
    cwd: String,
    control: Arc<Control>,
    handle: JoinHandle<Result<Option<Map>>>,
}
#[derive(Default)]
pub struct Manager {
    running: Option<Task>,
    queue: VecDeque<(String, Action)>,
    pub maps: HashMap<String, Arc<Map>>,
    pub errors: HashMap<String, String>,
}
impl Drop for Manager {
    fn drop(&mut self) {
        if let Some(t) = &self.running {
            t.control.stop.store(true, Ordering::Relaxed)
        }
    }
}
impl Manager {
    pub fn start() -> Self {
        let mut m = Self::default();
        if home().is_dir() && !util::design_preview() {
            m.queue.push_back((String::new(), Action::Prune));
        }
        m
    }
    pub fn install(&mut self) {
        self.errors.remove("");
        self.queue.push_front((String::new(), Action::Install));
    }
    pub fn refresh(&mut self, cwd: &str, mb: u32, force: bool) {
        self.errors.remove(cwd);
        let limit = mb.clamp(1, 128) as usize * MIB;
        if let Some((_, Action::Refresh(cap, rebuild))) =
            self.queue.iter_mut().find(|(p, _)| p == cwd)
        {
            *cap = limit;
            *rebuild |= force;
        } else {
            self.queue
                .push_back((cwd.to_owned(), Action::Refresh(limit, force)));
        }
    }
    pub fn stop(&mut self, cwd: &str) {
        self.queue.retain(|(p, _)| p != cwd);
        if let Some(t) = self.running.as_ref().filter(|t| t.cwd == cwd) {
            t.control.stop.store(true, Ordering::Relaxed);
        }
        self.maps.remove(cwd);
        self.errors.remove(cwd);
    }
    pub fn clear(&mut self, cwd: &str) {
        self.stop(cwd);
        self.queue.push_front((cwd.to_owned(), Action::Clear));
    }
    pub fn status(&self, cwd: &str) -> Option<String> {
        if let Some(t) = self.running.as_ref().filter(|t| t.cwd == cwd) {
            return Some(t.control.phase.lock().unwrap().clone());
        }
        self.queue
            .iter()
            .any(|(p, _)| p == cwd)
            .then(|| "Queued…".into())
    }
    pub fn tick(&mut self) {
        if self
            .running
            .as_ref()
            .is_some_and(|t| t.handle.is_finished())
        {
            let t = self.running.take().unwrap();
            let result = t
                .handle
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Graph worker stopped")));
            if !t.control.cancelled() {
                match result {
                    Ok(Some(map)) => {
                        self.errors.remove(&t.cwd);
                        self.maps.insert(t.cwd, Arc::new(map));
                    }
                    Ok(None) => {
                        self.errors.remove(&t.cwd);
                    }
                    Err(e) => {
                        self.maps.remove(&t.cwd);
                        self.errors.insert(t.cwd, format!("{e:#}"));
                    }
                }
            }
        }
        if self.running.is_some() {
            return;
        }
        let Some((cwd, action)) = self.queue.pop_front() else {
            return;
        };
        let control = Arc::new(Control::default());
        let c = control.clone();
        let project = cwd.clone();
        let handle = std::thread::spawn(move || {
            let dir = home();
            fs::create_dir_all(&dir)?;
            let lock = fs::OpenOptions::new()
                .create(true)
                .truncate(false)
                .write(true)
                .open(dir.join("worker.lock"))?;
            fs2::FileExt::try_lock_exclusive(&lock)
                .context("Graphify is busy in another Tandem instance. Retry shortly.")?;
            if matches!(action, Action::Prune) {
                prune(&dir);
                return Ok(None);
            }
            let scratch = tempfile::Builder::new()
                .prefix(&format!("job-{}", uuid::Uuid::new_v4().simple()))
                .rand_bytes(0)
                .tempdir_in(&dir)?;
            fs::write(scratch.path().join(".tandem-scratch"), b"")?;
            match action {
                Action::Install => c.install(scratch.path())?,
                Action::Prune => unreachable!(),
                Action::Clear => {
                    let path = file(&project);
                    if path.is_file() {
                        fs::remove_file(path)?;
                    }
                }
                Action::Refresh(limit, force) => {
                    ensure!(ready(), "Install Graphify from Project Intelligence.");
                    if size(&project) > limit as u64 {
                        fs::remove_file(file(&project))?;
                    }
                    return build(&c, &project, scratch.path(), limit, force).map(Some);
                }
            }
            Ok(None)
        });
        self.running = Some(Task {
            cwd,
            control,
            handle,
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn fixture() -> Map {
        let mut m = Map {
            files: 2,
            parsed: 2,
            nodes: vec![
                Node("send_turn()".into(), "chat.rs".into(), 13),
                Node("load_graph()".into(), "graph.rs".into(), 7),
                Node("read_cache()".into(), "graph.rs".into(), 31),
            ],
            edges: vec![
                Edge(0, 1, "calls".into(), true),
                Edge(1, 2, "calls".into(), false),
            ],
            ..Default::default()
        };
        m.prepare(&HashSet::from(["chat.rs", "graph.rs"])).unwrap();
        m
    }
    #[test]
    fn focused_queries_and_direction() {
        let map = fixture();
        assert_eq!(map.search("trace load_graph", 1), [1]);
        assert_eq!(map.neighbours(1, true).next().unwrap().0, 0);
        let text = map.query("load_graph", true, 300);
        assert!(text.contains("inferred") && text.contains("chat.rs:13"));
        assert!(map.query("no_match_here", false, 128).is_empty());
        assert!(context::tokens(&map.query("read_cache", false, 48)) <= 48);
        assert!(map.query("load_graph", false, 512).contains("read_cache()"));
    }
    #[test]
    fn filter_and_scope() {
        assert!(source("src/mod.rs") && source("games/World.cpp"));
        for p in [
            ".env.rs",
            "build/out.rs",
            "src/.private/key.py",
            "vendor/x.cpp",
            "out.exe",
            "script.min.js",
            "node_modules/foo/index.ts",
        ] {
            assert!(!source(p));
        }
        let mut m = fixture();
        assert!(m.prepare(&HashSet::from(["chat.rs"])).is_err());
        m.edges.push(Edge(1, 20, "calls".into(), false));
        assert!(m.prepare(&HashSet::from(["chat.rs", "graph.rs"])).is_err());
    }
    #[test]
    fn prune_only_old_owned_maps() {
        let tmp = tempfile::tempdir().unwrap();
        let expired = tmp.path().join(format!("{}.gz", "b".repeat(64)));
        let keep = tmp.path().join("notes.gz");
        for f in [&expired, &keep] {
            fs::File::create(f)
                .unwrap()
                .set_modified(std::time::SystemTime::now() - Duration::from_secs(32 * 86400))
                .unwrap();
        }
        let fresh = tmp.path().join(format!("{}.gz", "c".repeat(64)));
        fs::write(&fresh, "new").unwrap();
        prune(tmp.path());
        assert!(!expired.exists() && fresh.exists() && keep.exists());
    }
    #[test]
    fn updates_coalesce_and_clear_cancels_refresh() {
        let mut mgr = Manager::default();
        mgr.refresh("A", 128, false);
        mgr.refresh("A", 8, false);
        mgr.refresh("B", 64, false);
        assert_eq!(mgr.queue.len(), 2);
        assert!(matches!(mgr.queue.front(),Some((_,Action::Refresh(n,false))) if *n==8*MIB));
        mgr.clear("A");
        assert!(matches!(mgr.queue.front(), Some((_, Action::Clear))));
        assert_eq!(mgr.queue.len(), 2);
    }
    #[test]
    #[ignore = "Installs Graphify in an isolated TANDEM_DATA and exercises real local extraction"]
    fn live_graph() {
        assert!(std::env::var_os("TANDEM_DATA").is_some());
        let tmp = tempfile::tempdir().unwrap();
        let cwd = tmp.path().to_str().unwrap();
        let catalog = crate::snap::index::catalog(cwd);
        fs::create_dir_all(catalog.parent().unwrap()).unwrap();
        fs::write(&catalog, b"main.rs\0other.rs\0vendor/bad.rs\0").unwrap();
        let src = tmp.path().join("main.rs");
        fs::write(&src, "fn caller() { helper(); }\nfn helper() {}\n").unwrap();
        fs::write(tmp.path().join("other.rs"), "fn unrelated() {}").unwrap();
        let mut mgr = Manager::default();
        let drain = |m: &mut Manager| {
            let start = Instant::now();
            while !m.queue.is_empty() || m.running.is_some() {
                m.tick();
                assert!(start.elapsed().as_secs() < 650);
                std::thread::sleep(Duration::from_millis(50));
            }
            assert!(m.errors.is_empty(), "{:?}", m.errors);
        };
        if !ready() {
            mgr.install();
            drain(&mut mgr);
        }
        mgr.refresh(cwd, 1, false);
        drain(&mut mgr);
        let m = &mgr.maps[cwd];
        assert_eq!(m.files, 2);
        assert_eq!(m.parsed, 2);
        assert!(m.query("helper", true, 256).contains("caller"));
        assert!(m.bytes > 0 && m.bytes <= MIB as u64);
        mgr.refresh(cwd, 1, false);
        drain(&mut mgr);
        assert_eq!(mgr.maps[cwd].parsed, 0);
        fs::write(&src, "fn updated() {}").unwrap();
        mgr.refresh(cwd, 1, false);
        drain(&mut mgr);
        assert_eq!(mgr.maps[cwd].parsed, 1);
        assert!(mgr.maps[cwd].search("helper", 5).is_empty());
        assert!(!mgr.maps[cwd].search("updated", 5).is_empty());
        fs::remove_file(&src).unwrap();
        mgr.refresh(cwd, 1, false);
        drain(&mut mgr);
        assert_eq!(mgr.maps[cwd].files, 1);
        assert!(mgr.maps[cwd].search("updated", 5).is_empty());
        mgr.clear(cwd);
        drain(&mut mgr);
        assert!(
            size(cwd) == 0
                && !mgr.maps.contains_key(cwd)
                && !tmp.path().join("graphify-out").exists()
        );
        fs::remove_file(catalog).unwrap();
    }
}
