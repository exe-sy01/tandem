//! Only remove app-owned stores. Active work, queued resumes and pending
//! checks are persisted before dispatch, including while a chat is unloaded.
use super::*;
use std::collections::HashSet;
use std::fs;

fn real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        #[cfg(windows)]
        {
            use std::os::windows::fs::MetadataExt;
            if m.file_attributes() & 0x400 != 0 {
                return false;
            }
        }
        m.is_dir()
    })
}
fn entries(root: &Path) -> Vec<PathBuf> {
    if !real_dir(root) {
        return vec![];
    }
    fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .collect()
}
fn active(data: &Path) -> anyhow::Result<(HashSet<String>, bool)> {
    let db = rusqlite::Connection::open_with_flags(
        data.join("tandem.db"),
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;
    let mut sql = db.prepare("select json from work_state")?;
    let mut busy = false;
    let mut ids = HashSet::new();
    for row in sql.query_map([], |r| r.get::<_, String>(0))? {
        let work: crate::work::WorkState = serde_json::from_str(&row?)?;
        anyhow::ensure!(
            !work.checks.iter().any(|c| c.result.is_none()),
            "Wait for the current review checks to finish."
        );
        for p in work
            .active
            .iter()
            .chain(&work.interrupted)
            .chain(&work.queue)
        {
            ids.insert(p.id.replace('-', ""));
            busy |= p.flow.is_some()
                || matches!(
                    p.mode,
                    Some(crate::model::Flow::Review | crate::model::Flow::Fix)
                );
        }
        busy |= !work.active.is_empty();
    }
    Ok((ids, busy))
}
pub(super) fn finished(data: &Path) -> anyhow::Result<usize> {
    let reviews = data.join("reviews");
    if !real_dir(&reviews) {
        return Ok(0);
    }
    let jobs = entries(&reviews.join("runs"));
    let (keep, _) = active(data)?;
    let mut count = 0;
    for path in jobs {
        let Some(id) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !undo::valid(id)
            || keep.contains(id)
            || !real_dir(&path)
            || !path.join("tandem-review").is_file()
        {
            continue;
        }
        fs::remove_dir_all(path)?;
        count += 1;
    }
    Ok(count)
}

/// Explicit migration cleanup for old releases. Never trust a path in a manifest.
pub fn legacy() -> anyhow::Result<usize> {
    clear_legacy(&util::data_dir())
}
fn clear_legacy(data: &Path) -> anyhow::Result<usize> {
    let reviews = data.join("reviews");
    let (_, busy) = active(data)?;
    anyhow::ensure!(
        !busy,
        "Finish or dismiss pending work before clearing old snapshots."
    );
    let mut roots = vec![data.join("snapshots")];
    if real_dir(&reviews) {
        roots.push(reviews.join("revisions"))
    }
    let mut count = 0;
    for root in roots {
        for dir in entries(&root) {
            if !real_dir(&dir)
                || !dir.join("HEAD").is_file()
                || !real_dir(&dir.join("objects"))
                || dir.join("worktrees").exists()
            {
                continue;
            }
            let Ok(cwd) = fs::read_to_string(dir.join("project.txt")) else {
                continue;
            };
            if dir.file_name().and_then(|v| v.to_str()) != Some(&folder_key(&cwd)) {
                continue;
            }
            fs::remove_dir_all(dir)?;
            count += 1
        }
    }
    for path in entries(&reviews) {
        if path.extension().and_then(|s| s.to_str()) != Some("json") {
            continue;
        }
        let Some(id) = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| undo::valid(s))
        else {
            continue;
        };
        let Some(a) = fs::read(&path)
            .ok()
            .and_then(|v| serde_json::from_slice::<ReviewArtifact>(&v).ok())
        else {
            continue;
        };
        let patch = path.with_extension("patch");
        if a.id != id || Path::new(&a.patch_path) != patch {
            continue;
        }
        if patch.is_file() {
            fs::remove_file(patch)?
        }
        fs::remove_file(path)?;
        count += 1;
    }
    Ok(count)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_store_cleanup_is_scoped_and_blocks_active_work() {
        let temp = tempfile::tempdir().unwrap();
        let data = temp.path();
        let store = crate::store::Store::open(&data.join("tandem.db")).unwrap();
        let source = data.join("original");
        fs::create_dir(&source).unwrap();
        let cwd = source.to_str().unwrap();
        let keep = data.join("snapshots/unrelated");
        let managed = data.join("snapshots").join(folder_key(cwd));
        for d in [&keep, &managed] {
            fs::create_dir_all(d.join("objects")).unwrap();
            fs::write(d.join("project.txt"), cwd).unwrap();
            fs::write(d.join("HEAD"), "").unwrap();
        }
        let mut work = crate::work::WorkState::default();
        work.active
            .push(crate::work::Prompt::new(crate::work::Outgoing {
                text: "active".into(),
                target: crate::model::Target::PAIR,
                files: vec![],
            }));
        store
            .db
            .execute("insert into sessions(id) values ('test')", [])
            .unwrap();
        store
            .db
            .execute(
                "insert into work_state values ('test',?1)",
                [serde_json::to_string(&work).unwrap()],
            )
            .unwrap();
        assert!(clear_legacy(data).is_err());
        assert!(managed.is_dir());
        store.db.execute("delete from work_state", []).unwrap();
        assert_eq!(clear_legacy(data).unwrap(), 1);
        assert!(source.is_dir() && keep.is_dir() && !managed.exists());
    }
    #[test]
    fn release_only_finished_owned_review_directories() {
        let tmp = tempfile::tempdir().unwrap();
        let data = tmp.path();
        let store = crate::store::Store::open(&data.join("tandem.db")).unwrap();
        let mut state = crate::work::WorkState::default();
        let p = crate::work::Prompt::new(crate::work::Outgoing {
            text: "ok".into(),
            target: crate::model::Target::PAIR,
            files: vec![],
        });
        let root = data.join("reviews/runs");
        let active = root.join(p.id.replace('-', ""));
        let done = root.join("a".repeat(32));
        let unknown = root.join("b".repeat(32));
        for path in [&active, &done, &unknown] {
            fs::create_dir_all(path).unwrap();
        }
        for path in [&active, &done] {
            fs::write(path.join("tandem-review"), "").unwrap();
        }
        state.interrupted.push(p);
        store
            .db
            .execute("insert into sessions(id) values ('test')", [])
            .unwrap();
        store
            .db
            .execute(
                "insert into work_state values ('test',?1)",
                [serde_json::to_string(&state).unwrap()],
            )
            .unwrap();
        assert_eq!(finished(data).unwrap(), 1);
        assert!(active.exists() && unknown.exists() && !done.exists());
        store.db.execute("delete from work_state", []).unwrap();
        assert_eq!(finished(data).unwrap(), 1);
        assert!(!active.exists());
    }
}
