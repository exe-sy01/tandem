//! Project indexing stores relative paths only. Content is read on demand.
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

pub(crate) fn catalog(cwd: &str) -> PathBuf {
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
        let scratch=tempfile::tempdir().map_err(|e|e.to_string())?;
        let mut g = Git::open_in(exe, &self.cwd, &id, scratch.path().into(), Some(deadline))?;
        g.owner = Some(self.owner.clone());
        using_index(&g, || {
            // The temporary index is empty, independent of both the user's Git
            // index and any partial cache from earlier indexing attempts.
            let file = catalog(&self.cwd);
            let old = std::fs::read(&file).ok();
            let partial = !self.changes.is_empty() && old.is_some()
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
            Ok(count)
        })
    }
}

pub fn available(cwd:&str)->bool{catalog(cwd).is_file()}

/// Rank the saved path catalogue; never walk the working tree during dispatch.
/// Bound catalogue and source reads independently of project size.
pub fn related(cwd:&str, prompt:&str)->String {
    use std::io::Read;
    let q=crate::context::words(prompt);
    if q.is_empty(){return String::new()}
    let Ok(file)=std::fs::File::open(catalog(cwd)) else{return String::new()};
    let mut bytes=vec![];
    if file.take(2*1024*1024).read_to_end(&mut bytes).is_err(){return String::new()}
    let mut ranked=std::collections::BinaryHeap::new();
    for name in bytes.split_inclusive(|&b|b==0).filter_map(|b|std::str::from_utf8(b.strip_suffix(&[0])?).ok()) {
        let path=std::path::Path::new(name);
        if !matches!(path.extension().and_then(|s|s.to_str()),Some("rs"|"py"|"cpp"|"h"|"hpp"|"c"|"cs"|"ts"|"tsx"|"js"|"jsx"|"lua"|"go"|"java"|"swift"|"gd"|"kt")) {continue}
        let stem=path.file_stem().unwrap_or_default().to_string_lossy().to_lowercase();
        let score=q.iter().filter(|w|stem.contains(w.as_str())).count()+usize::from(q.contains(&stem))*3;
        if score>0 {ranked.push((score,name))}
    }
    let mut out=String::new();
    for (_,name) in ranked.into_sorted_vec().into_iter().rev().take(3){
        let Ok(path)=crate::api_files::resolve(std::path::Path::new(cwd),name,false) else{continue};
        let Ok(file)=std::fs::File::open(path) else{continue};
        let mut bytes=vec![];
        if file.take(65536).read_to_end(&mut bytes).is_err() || bytes.contains(&0){continue}
        let src=String::from_utf8_lossy(&bytes);
        let lines=src.lines().collect::<Vec<_>>();
        let Some((n,_))=lines.iter().enumerate().filter(|(_,l)|l.len()<500)
            .map(|(n,l)|(n,crate::context::words(l).intersection(&q).count()))
            .filter(|(_,score)|*score>0).max_by_key(|(_,score)|*score) else{continue};
        let start=n.saturating_sub(2);
        let excerpt=lines[start..(n+4).min(lines.len())].join("\n");
        out+=&format!("{}:{}\n{}\n",crate::util::clip(name,200),start+1,crate::context::excerpt(&excerpt,160));
    }
    out
}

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
        std::fs::write(dir.join("Source/Game.cpp"),"void Game::spawn() {}").unwrap();
        assert!(related(&cwd,"Game spawn").contains("void Game::spawn"));
        assert!(related(&cwd,"unrelated").is_empty());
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
