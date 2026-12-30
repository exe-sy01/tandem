//! A turn owns a private staging area. Export only the changed blobs, never
//! the full repository, to the bounded undo store.
use super::*;
use std::collections::HashSet;
use std::fs;

pub struct Scratch {
    id: String,
    dir: tempfile::TempDir,
}
impl Scratch {
    pub fn new() -> Result<Arc<Self>, String> {
        let dir = tempfile::Builder::new()
            .prefix("tandem-turn-")
            .tempdir()
            .map_err(|e| e.to_string())?;
        Ok(Arc::new(Self {
            id: uuid::Uuid::new_v4().simple().to_string(),
            dir,
        }))
    }
    pub fn take(
        &self,
        exe: &Path,
        cwd: &str,
        before: bool,
        deadline: Instant,
    ) -> Result<String, String> {
        let g = Git::open_in(exe, cwd, "turn", self.dir.path().into(), Some(deadline))?;
        let label = if before { "before" } else { "after" };
        let mut args = vec!["ls-files", "--others", "--exclude-standard", "-z"];
        let excluded: Vec<_> = UNREAL_OUTPUTS
            .iter()
            .flat_map(|d| {
                [
                    format!("--exclude=/{d}/"),
                    format!("--exclude=/Plugins/**/{d}/"),
                ]
            })
            .collect();
        if g.unreal {
            args.extend(excluded.iter().map(String::as_str));
        }
        let paths = g.run(&args, None)?;
        let mut input = Vec::new();
        let mut skip = String::new();
        let mut total = 0u64;
        for p in paths.split(|&b| b == 0).filter(|v| !v.is_empty()) {
            let Ok(path) = std::str::from_utf8(p) else {
                continue;
            };
            if !path.split('/').all(crate::api_files::allowed) {
                continue;
            }
            let meta = fs::symlink_metadata(g.cwd.join(path)).map_err(|e| e.to_string())?;
            if !meta.is_file() {
                continue;
            }
            // A file crossing the size limit must never be mistaken for a creation.
            if meta.len() > 8 * 1024 * 1024 {
                skip.push_str(path);
                skip.push('\n');
                continue;
            }
            total += meta.len();
            if total > 512 * 1024 * 1024 {
                return Err("Undo capture exceeded 512 MiB. Ignore generated folders or use a smaller source folder.".into());
            }
            input.extend_from_slice(p);
            input.push(0);
        }
        if before {
            fs::write(g.dir.join("skipped"), &skip).map_err(|e| e.to_string())?;
        }
        g.run(&["read-tree", "--empty"], None)?;
        if !input.is_empty() {
            g.run(
                &["update-index", "--add", "--replace", "-z", "--stdin"],
                Some(&input),
            )?;
        }
        let tree = g.text(&["write-tree"])?;
        g.run(
            &["update-ref", &format!("refs/tandem/{label}"), &tree],
            None,
        )?;
        fs::remove_file(&g.index).map_err(|e| e.to_string())?;
        let key = format!("delta:{}", self.id);
        if before {
            return Ok(key);
        }
        let pre = "refs/tandem/before";
        let post = "refs/tandem/after";
        let skipped = fs::read_to_string(g.dir.join("skipped")).map_err(|e| e.to_string())? + &skip;
        let omitted: HashSet<_> = skipped.lines().collect();
        let paths: HashSet<_> = changed_in(&g, pre, post)?
            .into_iter()
            .filter(|p| !omitted.contains(p.as_str()))
            .collect();
        if paths.is_empty() {
            return Ok("empty".into());
        }
        let commits = [
            g.sparse_commit(pre, &paths)?,
            g.sparse_commit(post, &paths)?,
        ];
        let root = util::data_dir().join("undo");
        fs::create_dir_all(&root).map_err(|e| e.to_string())?;
        let dest = tempfile::tempdir_in(&root).map_err(|e| e.to_string())?;
        let target = Git::open_in(exe, cwd, "read", dest.path().into(), Some(deadline))?;
        // Git finalises its temporary pack with a rename from the source
        // object store. Export on that volume, then copy into the unpublished
        // destination so a separate data drive works too.
        let export = tempfile::tempdir_in(&g.dir).map_err(|e| e.to_string())?;
        let prefix = export.path().join("pack");
        g.run(
            &[
                "pack-objects",
                "--quiet",
                "--revs",
                &prefix.to_string_lossy(),
            ],
            Some(format!("{}\n{}\n", commits[0], commits[1]).as_bytes()),
        )?;
        for entry in fs::read_dir(export.path()).map_err(|e| e.to_string())? {
            let entry = entry.map_err(|e| e.to_string())?;
            fs::copy(entry.path(), target.dir.join("objects/pack").join(entry.file_name()))
                .map_err(|e| e.to_string())?;
        }
        for (name, sha) in [(pre, &commits[0]), (post, &commits[1])] {
            target.run(&["update-ref", name, sha], None)?;
        }
        let bytes = pack_size(dest.path());
        if bytes > 64 * 1024 * 1024 {
            return Err("Changed files exceed the 64 MiB undo limit for one turn.".into());
        }
        fs::rename(dest.path(), root.join(&self.id)).map_err(|e| e.to_string())?;
        prune();
        Ok(key)
    }
}
impl Git {
    fn sparse_commit(&self, revision: &str, files: &HashSet<String>) -> Result<String, String> {
        let entries = self.run(&["ls-tree", "-rz", revision], None)?;
        let mut index = vec![];
        for row in entries.split(|&b| b == 0) {
            let Some(pos) = row.iter().position(|&b| b == b'\t') else {
                continue;
            };
            if std::str::from_utf8(&row[pos + 1..]).is_ok_and(|p| files.contains(p)) {
                index.extend_from_slice(row);
                index.push(0);
            }
        }
        self.run(&["read-tree", "--empty"], None)?;
        if !index.is_empty() {
            self.run(&["update-index", "-z", "--index-info"], Some(&index))?;
        }
        let tree = self.text(&["write-tree"])?;
        self.text(&["commit-tree", &tree, "-m", "Tandem undo"])
    }
}
fn pack_size(dir: &Path) -> u64 {
    fs::read_dir(dir.join("objects/pack"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|f| f.metadata().ok())
        .map(|m| m.len())
        .sum()
}
pub(super) fn valid(id: &str) -> bool {
    id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit())
}
pub(super) fn open(exe: &Path, cwd: &str, key: &str) -> Result<Git, String> {
    let dir = if let Some(id) = key.strip_prefix("delta:").filter(|s| valid(s)) {
        util::data_dir().join("undo").join(id)
    } else {
        store(cwd)
    };
    if !dir.join("HEAD").is_file()
        || fs::read_to_string(dir.join("project.txt"))
            .map_or(true, |p| folder_key(&p) != folder_key(cwd))
    {
        return Err("This undo record has expired or is unavailable.".into());
    }
    Git::open_in(
        exe,
        cwd,
        "read",
        dir,
        Some(Instant::now() + Duration::from_secs(30)),
    )
}
pub(super) fn prune() {
    let root = util::data_dir().join("undo");
    let mut dirs = vec![];
    for entry in fs::read_dir(root).into_iter().flatten().flatten() {
        let path = entry.path();
        if !valid(&entry.file_name().to_string_lossy())
            || !entry.file_type().is_ok_and(|t| t.is_dir())
            || !path.join("refs/tandem/before").is_file()
            || !path.join("project.txt").is_file()
        {
            continue;
        }
        if let Ok(time) = entry.metadata().and_then(|m| m.modified()) {
            dirs.push((time, path))
        }
    }
    dirs.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    let mut bytes = 0;
    for (n, (time, path)) in dirs.into_iter().enumerate() {
        bytes += pack_size(&path);
        if n >= 500
            || bytes > 512 * 1024 * 1024
            || time.elapsed().is_ok_and(|d| d.as_secs() > 14 * 86400)
        {
            let _ = fs::remove_dir_all(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exported_undo_has_only_changes_and_expires_safely() {
        let Some(exe) = git() else { return };
        let project = tempfile::tempdir().unwrap();
        let cwd = project.path().to_str().unwrap();
        let scratch = Scratch::new().unwrap();
        let stage = scratch.dir.path().to_owned();
        let path = project.path().join("main.rs");
        fs::write(&path, "before").unwrap();
        fs::write(project.path().join("large.bin"), vec![5u8; 2 * 1024 * 1024]).unwrap();
        fs::write(project.path().join("deleted"), "bring back").unwrap();
        let deadline = Instant::now() + Duration::from_secs(45);
        let key = scratch.take(&exe, cwd, true, deadline).unwrap();
        fs::write(&path, "after").unwrap();
        fs::remove_file(project.path().join("deleted")).unwrap();
        fs::write(project.path().join("added"), "new").unwrap();
        let post = scratch.take(&exe, cwd, false, deadline).unwrap();
        drop(scratch);
        assert!(!stage.exists());
        let g = open(&exe, cwd, &key).unwrap();
        assert_eq!(
            g.text(&["ls-tree", "-r", "--name-only", "refs/tandem/before"])
                .unwrap(),
            "deleted\nmain.rs"
        );
        assert_eq!(
            g.text(&["ls-tree", "-r", "--name-only", "refs/tandem/after"])
                .unwrap(),
            "added\nmain.rs"
        );
        let changes = changed(&exe, cwd, &key, &post).unwrap();
        fs::write(&path, "edited later").unwrap();
        let result = restore(&exe, cwd, &key, Some(&post), &changes).unwrap();
        assert_eq!(result.kept.len(), 1);
        assert_eq!(
            fs::read_to_string(project.path().join("deleted")).unwrap(),
            "bring back"
        );
        assert!(!project.path().join("added").exists());
        fs::remove_dir_all(&g.dir).unwrap();
        assert!(restore(&exe, cwd, &key, None, &["main.rs".to_owned()]).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "edited later");
        assert!(!g.dir.exists());
    }
    #[test]
    fn unchanged_turn_retains_nothing() {
        let Some(exe) = git() else { return };
        let project = tempfile::tempdir().unwrap();
        let cwd = project.path().to_str().unwrap();
        let scratch = Scratch::new().unwrap();
        let deadline = Instant::now() + Duration::from_secs(30);
        let key = scratch.take(&exe, cwd, true, deadline).unwrap();
        assert_eq!(scratch.take(&exe, cwd, false, deadline).unwrap(), "empty");
        assert!(open(&exe, cwd, &key).is_err());
    }
}
