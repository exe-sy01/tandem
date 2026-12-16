//! Project indexing. Publish names before hashing content so browsing
//! remains available even if warming a large project's private index times out.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use serde_json::{Value, json};
use notify::{EventKind, RecursiveMode, Watcher};
use std::collections::BTreeSet;

#[derive(Default)]
struct Pending {
    paths: BTreeSet<String>,
    full: bool,
    first: Option<Instant>,
    last: Option<Instant>,
}

impl Pending {
    fn record(&mut self, path: Option<String>) {
        let now = Instant::now();
        self.first.get_or_insert(now);
        self.last = Some(now);
        if self.full { return; }
        if let Some(path) = path && self.paths.len() < 128 {
            self.paths.insert(path);
        } else {
            self.full = true;
            self.paths.clear();
        }
    }
}

pub struct Watch {
    pub cwd: String,
    _handle: notify::RecommendedWatcher,
    pending: Arc<Mutex<Pending>>,
}

impl Watch {
    pub fn open(cwd: &str) -> notify::Result<Self> {
        let root = PathBuf::from(cwd);
        let pending = Arc::new(Mutex::new(Pending::default()));
        let changes = pending.clone();
        let mut ue = unreal(&root);
        let mut handle = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            let Ok(event) = event else { return changes.lock().unwrap().record(None) };
            if event.need_rescan() { return changes.lock().unwrap().record(None); }
            if matches!(event.kind, EventKind::Access(_)) { return; }
            for path in event.paths {
                let Ok(rel) = path.strip_prefix(&root) else { continue };
                let name = rel.to_string_lossy().replace('\\', "/");
                if name.is_empty() || name.split('/').any(|part| part.eq_ignore_ascii_case(".git")) { continue; }
                // Directory timestamps also change when children are saved.
                if matches!(event.kind, EventKind::Modify(notify::event::ModifyKind::Any)) && path.is_dir() { continue; }
                if name.split('/').any(|part| SKIP.iter().any(|skip|
                    skip.strip_suffix('/').is_some_and(|dir| dir == part))) { continue; }
                if ue && name.split('/').enumerate().any(|(i, part)| {
                    (i == 0 || name.starts_with("Plugins/")) && UNREAL_OUTPUTS.contains(&part)
                }) { continue; }
                let project = rel.extension().is_some_and(|ext| ext.eq_ignore_ascii_case("uproject"));
                if project { ue = unreal(&root); }
                let rules = project || rel.file_name().is_some_and(|n| n == ".gitignore");
                changes.lock().unwrap().record((!rules).then_some(name));
            }
        })?;
        handle.watch(Path::new(cwd), RecursiveMode::Recursive)?;
        Ok(Self { cwd: cwd.into(), _handle: handle, pending })
    }

    // Empty batch means reconcile everything (ignore rules or lost events).
    pub fn ready(&self) -> Option<Vec<String>> {
        let mut pending = self.pending.lock().unwrap();
        if pending.last?.elapsed() < Duration::from_millis(650)
            && pending.first?.elapsed() < Duration::from_secs(4) { return None; }
        let pending = std::mem::take(&mut *pending);
        Some(pending.paths.into_iter().collect())
    }
}


pub const WINDOW: Duration = Duration::from_secs(180);

pub struct Progress {
    pub automatic: bool,
    pub cwd: String,
    pub started: Instant,
    count: Arc<AtomicUsize>,
    owner: Arc<()>,
}

impl Progress {
    pub fn count(&self) -> usize { self.count.load(Ordering::Relaxed) }
}

pub struct Request {
    changes: Vec<String>,
    pub(super) cwd: String,
    started: Instant,
    count: Arc<AtomicUsize>,
    owner: Weak<()>,
    tx: Sender<crate::model::Msg>,
}

pub fn start(cwd: String, tx: Sender<crate::model::Msg>) -> (Progress, Job) {
    let progress = Progress {
        automatic: false, cwd: cwd.clone(), started: Instant::now(), count: Arc::default(), owner: Arc::new(()),
    };
    let request = Request {
        changes: Vec::new(), cwd, started: progress.started, count: progress.count.clone(),
        owner: Arc::downgrade(&progress.owner), tx,
    };
    (progress, Job::Index(request))
}

pub fn automatic(cwd: String, tx: Sender<crate::model::Msg>, changes: Vec<String>) -> (Progress, Job) {
    let (mut progress, mut job) = start(cwd, tx);
    progress.automatic = true;
    if let Job::Index(request) = &mut job { request.changes = changes; }
    (progress, job)
}

fn catalog(cwd: &str) -> PathBuf {
    util::data_dir().join("indexes").join(folder_key(cwd))
}

impl Request {
    pub(super) fn run(self, exe: &Path) {
        let result = self.build(exe);
        let _ = self.tx.send(crate::model::Msg::Indexed {
            key: folder_key(&self.cwd), started: self.started, result,
        });
    }

    fn build(&self, exe: &Path) -> Result<usize, String> {
        let deadline = self.started + WINDOW;
        if self.owner.strong_count() == 0 || Instant::now() >= deadline {
            return Err("Indexing expired before it could start.".into());
        }
        let id = uuid::Uuid::new_v4().simple().to_string();
        let mut g = Git::open_in(exe, &self.cwd, &id, review_store(&self.cwd), Some(deadline))?;
        g.owner = Some(self.owner.clone());
        using_index(&g, || {
            // The temporary index is empty, independent of both the user's Git
            // index and any partial cache from earlier indexing attempts.
            let file = catalog(&self.cwd);
            let old = std::fs::read(&file).ok();
            let partial = !self.changes.is_empty() && old.is_some() && g.cache().is_file()
                && self.changes.iter().map(|p| p.len() + 3).sum::<usize>() < 12000;
            let mut args = vec!["--literal-pathspecs", "ls-files", "--others", "--exclude-standard", "-z"];
            let excluded: Vec<_> = UNREAL_OUTPUTS.iter().flat_map(|d| [
                format!("--exclude=/{d}/"), format!("--exclude=/Plugins/**/{d}/"),
            ]).collect();
            if g.unreal { args.extend(excluded.iter().map(String::as_str)); }
            if partial {
                args.push("--");
                args.extend(self.changes.iter().map(String::as_str));
            }
            let paths = g.run(&args, None)?;
            let mut names = Vec::new();
            let mut count = 0;
            for path in paths.split(|&b| b == 0) {
                let Ok(name) = std::str::from_utf8(path) else { continue };
                if name.split('/').all(crate::api_files::allowed) {
                    names.extend_from_slice(path);
                    names.push(0);
                    count += 1;
                }
            }
            if partial {
                let previous = old.as_deref().unwrap();
                let mut merged: BTreeSet<&[u8]> = previous.split(|&b| b == 0).filter(|p| !p.is_empty()).collect();
                let mut removed = BTreeSet::new();
                for path in &self.changes {
                    if merged.remove(path.as_bytes()) { removed.insert(path.as_bytes()); }
                    let prefix = format!("{path}/");
                    let descendants: Vec<_> = merged.range::<[u8], _>((std::ops::Bound::Included(prefix.as_bytes()), std::ops::Bound::Unbounded))
                        .take_while(|p| p.starts_with(prefix.as_bytes())).copied().collect();
                    for child in descendants { merged.remove(child); removed.insert(child); }
                }
                for path in names.split(|&b| b == 0).filter(|p| !p.is_empty()) {
                    merged.insert(path);
                    removed.remove(path);
                }
                if names.is_empty() && removed.is_empty() { return Ok(merged.len()); }
                std::fs::copy(g.cache(), &g.index).map_err(|e| e.to_string())?;
                if !removed.is_empty() {
                    let mut input = Vec::new();
                    for path in removed { input.extend_from_slice(path); input.push(0); }
                    g.run(&["update-index", "--force-remove", "-z", "--stdin"], Some(&input))?;
                }
                if !names.is_empty() {
                    g.run(&["update-index", "--add", "--replace", "-z", "--stdin"], Some(&names))?;
                }
                publish_if_changed(&g)?;
                count = merged.len();
                let mut updated = Vec::with_capacity(previous.len());
                for path in merged { updated.extend_from_slice(path); updated.push(0); }
                names = updated;
            }
            if self.owner.strong_count() == 0 || Instant::now() >= deadline {
                return Err("Indexing stopped before the file list was saved.".into());
            }
            if old.as_deref() != Some(names.as_slice()) {
                let tmp = file.with_extension(&id);
                std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
                if let Err(e) = std::fs::write(&tmp, &names).and_then(|_| std::fs::rename(&tmp, file)) {
                    let _ = std::fs::remove_file(tmp);
                    return Err(e.to_string());
                }
            }
            self.count.store(count, Ordering::Relaxed);
            if partial { return Ok(count); }

            // Save completed batches. A later run skips those paths, then does
            // a normal refresh to pick up edits, deletes and changed ignores.
            if std::fs::copy(g.cache(), &g.index).is_err() {
                g.run(&["read-tree", "--empty"], None)?;
            }
            let cached = g.run(&["ls-files", "-z"], None).or_else(|_| {
                let _ = std::fs::remove_file(&g.index);
                g.run(&["read-tree", "--empty"], None)
            })?;
            let known: std::collections::HashSet<_> = cached.split(|&b| b == 0).collect();
            let new: Vec<_> = names.split(|&b| b == 0).filter(|p| !p.is_empty() && !known.contains(p)).collect();
            for batch in new.chunks(1024) {
                let mut input = Vec::new();
                for path in batch {
                    input.extend_from_slice(path);
                    input.push(0);
                }
                g.run(&["update-index", "--add", "--replace", "-z", "--stdin"], Some(&input))?;
                g.publish_index()?;
                std::fs::copy(g.cache(), &g.index).map_err(|e| e.to_string())?;
            }
            g.stage(true)?;
            g.run(&["write-tree"], None)?;
            publish_if_changed(&g)?;
            Ok(count)
        })
    }
}

// A reopened project or duplicate notification can produce the exact same
// index. Keep both the original file and its timestamp in that case.
fn publish_if_changed(g: &Git) -> Result<(), String> {
    let new = std::fs::read(&g.index).map_err(|e| e.to_string())?;
    if std::fs::read(g.cache()).is_ok_and(|old| old == new) { return Ok(()); }
    g.publish_index()
}

pub fn available(cwd: &str) -> bool { catalog(cwd).is_file() }

pub fn search(cwd: &str, args: &Value) -> Result<Value, String> {
    let bytes = std::fs::read(catalog(cwd)).map_err(|_| "No saved index for this folder. Use Index project in the Project panel.")?;
    let query = args["query"].as_str().unwrap_or("").replace('\\', "/").to_lowercase();
    let offset = args["offset"].as_u64().unwrap_or(0) as usize;
    let mut matches = bytes.split(|&b| b == 0)
        .filter_map(|p| std::str::from_utf8(p).ok())
        .filter(|p| !p.is_empty() && p.to_lowercase().contains(&query)).skip(offset);
    let paths: Vec<_> = matches.by_ref().take(40).collect();
    let next = matches.next().map(|_| offset + paths.len());
    Ok(json!({"paths": paths, "next_offset": next, "note":"Saved paths only. Verify live files before use."}))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_is_scoped_paginated_and_refreshable() {
        let Some(exe) = git() else { return };
        let dir = std::env::temp_dir().join(format!("tandem-paths-{}", uuid::Uuid::new_v4()));
        let cwd = dir.to_string_lossy().into_owned();
        for folder in ["Saved", "Plugins/A/Intermediate", "Source"] {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            std::fs::write(dir.join(folder).join("Game.cpp"), "data").unwrap();
        }
        for name in ["Game.uproject", ".env", "hidden.key", "ignored"] {
            std::fs::write(dir.join(name), "data").unwrap();
        }
        std::fs::write(dir.join(".gitignore"), "ignored\n").unwrap();
        for n in 0..42 { std::fs::write(dir.join(format!("Source/test{n}.rs")), "test").unwrap(); }
        let (tx, _) = channel();
        let (progress, Job::Index(mut request)) = start(cwd.clone(), tx) else { unreachable!() };
        assert_eq!(request.build(&exe).unwrap(), 45);
        assert_eq!(progress.count(), 45);
        assert_eq!(search(&cwd, &json!({"query":"CPP"})).unwrap()["paths"], json!(["Source/Game.cpp"]));
        assert_eq!(search(&cwd, &json!({"query":".rs"})).unwrap()["next_offset"], 40);
        assert_eq!(search(&cwd, &json!({"query":".rs","offset":40})).unwrap()["paths"].as_array().unwrap().len(), 2);
        assert!(search(&format!("{cwd}/Source"), &json!({})).is_err());
        std::fs::remove_file(dir.join("Source/Game.cpp")).unwrap();
        assert_eq!(request.build(&exe).unwrap(), 44);
        assert_eq!(search(&cwd, &json!({"query":"cpp"})).unwrap()["paths"], json!([]));
        request.started = Instant::now() - WINDOW;
        assert!(request.build(&exe).is_err());
        request.started = Instant::now();
        drop(progress);
        assert!(request.build(&exe).is_err());
        let _ = std::fs::remove_file(catalog(&cwd));
        let _ = std::fs::remove_dir_all(store(&cwd));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    #[ignore = "set TANDEM_REVIEW_PROBE to manually index a project"]
    fn live_manual_index() {
        let cwd = std::env::var("TANDEM_REVIEW_PROBE").unwrap();
        let (tx, _) = channel();
        let (progress, Job::Index(request)) = start(cwd.clone(), tx) else { unreachable!() };
        let count = request.build(&git().unwrap()).unwrap();
        println!("{} paths in {:?}", count, progress.started.elapsed());
        assert!(search(&cwd, &json!({})).unwrap()["paths"].as_array().unwrap().len() > 0);
    }
}
