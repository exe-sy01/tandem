//! Copy chat images without changing attachments or replacing existing files.
use super::*;
use crate::engine::Session;
use std::{
    collections::HashSet,
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

pub(super) fn image(p: &Path) -> bool {
    engine::is_image(&p.to_string_lossy())
        || p.extension().is_some_and(|v| v.eq_ignore_ascii_case("svg"))
}
pub(crate) fn supported(p: &Path) -> bool {
    image(p) || crate::media::mime(p).is_some()
}

#[derive(Default)]
pub(super) struct List {
    seen: HashSet<PathBuf>,
    pub paths: Vec<PathBuf>,
}
impl List {
    pub fn push(&mut self, p: PathBuf) {
        if supported(&p) && self.seen.insert(p.clone()) {
            self.paths.push(p);
        }
    }
    fn item(&mut self, item: &Item, cwd: &str) {
        match &item.body {
            Body::Text { files, .. } => {
                for f in files {
                    self.push(Path::new(cwd).join(f));
                }
            }
            Body::Artifact { id, kind, .. } => {
                if let Some(ext) = crate::project::Artifact::extension(kind) {
                    self.push(
                        util::data_dir()
                            .join("artifacts")
                            .join(format!("{id}.{ext}")),
                    );
                }
            }
            _ => {}
        }
    }
    pub fn add_chat(&mut self, s: &Session) {
        for item in &s.items {
            self.item(item, &s.cwd);
        }
        for a in &s.work.artifacts {
            self.push(a.path());
        }
    }
    pub fn add_saved(&mut self, db: &Path, loaded: &HashSet<String>) -> anyhow::Result<()> {
        let conn =
            rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        let mut query=conn.prepare("SELECT s.id,s.cwd,i.json FROM items i JOIN sessions s ON s.id=i.session WHERE i.json LIKE '%\"files\":[\"%' OR i.json LIKE '%\"Artifact\":%'")?;
        let mut rows = query.query([])?;
        while let Some(row) = rows.next()? {
            if loaded.contains(&row.get::<_, String>(0)?) {
                continue;
            }
            if let Ok(item) = serde_json::from_str::<Item>(&row.get::<_, String>(2)?) {
                self.item(&item, &row.get::<_, String>(1)?);
            }
        }
        Ok(())
    }
}

fn identical(a: &Path, b: &Path) -> bool {
    let (Some(mut a), Some(mut b)) = (
        crate::attachments::safe_open(a),
        crate::attachments::safe_open(b),
    ) else {
        return false;
    };
    if a.metadata().ok().map(|m| m.len()) != b.metadata().ok().map(|m| m.len()) {
        return false;
    }
    let mut x = [0; 16384];
    let mut y = [0; 16384];
    loop {
        match a.read(&mut x) {
            Ok(0) => return matches!(b.read(&mut y[..1]), Ok(0)),
            Ok(n) if b.read_exact(&mut y[..n]).is_ok() && x[..n] == y[..n] => {}
            _ => return false,
        }
    }
}
fn copy_one(src: &Path, folder: &Path) -> io::Result<bool> {
    let mut input =
        crate::attachments::safe_open(src).ok_or_else(|| io::Error::other("Image unavailable"))?;
    let name = src
        .file_stem()
        .ok_or_else(|| io::Error::other("Missing filename"))?
        .to_string_lossy();
    let ext = src.extension().unwrap_or_default().to_string_lossy();
    for n in 1_u64.. {
        let dest = if n == 1 {
            folder.join(src.file_name().unwrap())
        } else {
            folder.join(format!("{name} ({n}).{ext}"))
        };
        if dest.symlink_metadata().is_ok() {
            if identical(src, &dest) {
                return Ok(false);
            }
            continue;
        }
        let mut tmp = tempfile::NamedTempFile::new_in(folder)?;
        let expected = input.metadata()?.len();
        if io::copy(&mut input, &mut tmp)? != expected {
            return Err(io::Error::other("Image changed during copy"));
        }
        tmp.persist_noclobber(dest)?;
        return Ok(true);
    }
    unreachable!()
}
pub(super) fn organise(paths: Vec<PathBuf>, folder: &Path) -> anyhow::Result<String> {
    fs::create_dir_all(folder)?;
    anyhow::ensure!(
        crate::attachments::safe_dir(folder),
        "Choose a regular folder"
    );
    let (mut copied, mut existing, mut skipped) = (0, 0, 0);
    for src in paths.iter().filter(|p| image(p)) {
        match copy_one(src, folder) {
            Ok(true) => copied += 1,
            Ok(false) => existing += 1,
            Err(_) => skipped += 1,
        }
    }
    Ok(format!(
        "{copied} copied  ·  {existing} already there  ·  {skipped} unavailable"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn saved_chats_resolve_relative_attachments_and_skip_loaded_rows() {
        let dir = tempfile::tempdir().unwrap();
        let db = dir.path().join("test.db");
        let c = rusqlite::Connection::open(&db).unwrap();
        c.execute_batch(
            "CREATE TABLE sessions(id TEXT,cwd TEXT);CREATE TABLE items(session TEXT,json TEXT);",
        )
        .unwrap();
        let item = Item::new(
            Author::User,
            Body::Text {
                text: String::new(),
                files: vec!["demo.png".into(), "demo.png".into(), "note.txt".into()],
                peer: false,
                to: None,
            },
        );
        c.execute(
            "INSERT INTO sessions VALUES('old',?1)",
            [dir.path().to_str().unwrap()],
        )
        .unwrap();
        c.execute(
            "INSERT INTO items VALUES('old',?1)",
            [serde_json::to_string(&item).unwrap()],
        )
        .unwrap();
        let mut list = List::default();
        list.add_saved(&db, &HashSet::from(["old".to_owned()]))
            .unwrap();
        assert!(list.paths.is_empty());
        list.add_saved(&db, &HashSet::new()).unwrap();
        assert_eq!(list.paths, vec![dir.path().join("demo.png")]);
    }
    #[test]
    fn gathers_images_without_overwrites_or_repeat_copies() {
        let d = tempfile::tempdir().unwrap();
        let out = d.path().join("images");
        let a = d.path().join("frame.png");
        let b = d.path().join("more/frame.png");
        fs::create_dir(b.parent().unwrap()).unwrap();
        fs::write(&a, b"one").unwrap();
        fs::write(&b, b"two").unwrap();
        let files = vec![
            a.clone(),
            b.clone(),
            d.path().join("movie.mp4"),
            d.path().join("missing.jpg"),
        ];
        assert_eq!(
            organise(files.clone(), &out).unwrap(),
            "2 copied  ·  0 already there  ·  1 unavailable"
        );
        assert!(organise(files, &out).unwrap().contains("2 already there"));
        assert_eq!(fs::read(out.join("frame.png")).unwrap(), b"one");
        assert_eq!(fs::read(out.join("frame (2).png")).unwrap(), b"two");
        assert!(a.exists() && b.exists());
        assert_eq!(fs::read_dir(out).unwrap().count(), 2);
    }
}
