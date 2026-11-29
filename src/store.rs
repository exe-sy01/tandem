use crate::model::*;
use anyhow::Result;
use rusqlite::{Connection, params};

pub struct Store {
    db: Connection,
}

pub struct Row {
    pub id: String,
    pub title: String,
    pub cwd: String,
    pub pinned: bool,
    pub archived: bool,
    pub created: i64,
    pub updated: i64,
    pub claude_id: Option<String>,
    pub codex_id: Option<String>,
    pub seen: [usize; 2],
    pub cfg: SessionCfg,
    pub preview: String,
}

impl Store {
    pub fn open(path: &std::path::Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS sessions(
               id TEXT PRIMARY KEY, title TEXT, cwd TEXT, pinned INT, archived INT, created INT, updated INT,
               claude_id TEXT, codex_id TEXT, seen0 INT, seen1 INT, cfg TEXT, preview TEXT);
             CREATE TABLE IF NOT EXISTS items(
               id TEXT PRIMARY KEY, session TEXT REFERENCES sessions(id) ON DELETE CASCADE, ord INT, json TEXT);
             CREATE INDEX IF NOT EXISTS items_by ON items(session, ord);
             CREATE TABLE IF NOT EXISTS spent(
               ts INT, agent TEXT, model TEXT, session TEXT, input INT, cached INT, output INT);",
        )?;
        Ok(Self { db })
    }

    pub fn sessions(&self) -> Result<Vec<Row>> {
        let mut q = self.db.prepare(
            "SELECT id,title,cwd,pinned,archived,created,updated,claude_id,codex_id,seen0,seen1,cfg,preview FROM sessions ORDER BY updated DESC",
        )?;
        let rows = q.query_map([], |r| {
            Ok(Row {
                id: r.get(0)?,
                title: r.get(1)?,
                cwd: r.get(2)?,
                pinned: r.get(3)?,
                archived: r.get(4)?,
                created: r.get(5)?,
                updated: r.get(6)?,
                claude_id: r.get(7)?,
                codex_id: r.get(8)?,
                seen: [r.get::<_, i64>(9)? as usize, r.get::<_, i64>(10)? as usize],
                cfg: serde_json::from_str(&r.get::<_, String>(11)?).unwrap_or_default(),
                preview: r.get(12)?,
            })
        })?;
        Ok(rows.filter_map(|r| r.ok()).collect())
    }

    pub fn save_session(&self, r: &Row) -> Result<()> {
        self.db.execute(
            "INSERT INTO sessions VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(id) DO UPDATE SET title=?2,cwd=?3,pinned=?4,archived=?5,updated=?7,claude_id=?8,codex_id=?9,seen0=?10,seen1=?11,cfg=?12,preview=?13",
            params![
                r.id, r.title, r.cwd, r.pinned, r.archived, r.created, r.updated, r.claude_id, r.codex_id,
                r.seen[0] as i64, r.seen[1] as i64, serde_json::to_string(&r.cfg)?, r.preview
            ],
        )?;
        Ok(())
    }

    pub fn items(&self, session: &str) -> Result<Vec<Item>> {
        let mut q = self.db.prepare("SELECT json FROM items WHERE session=?1 ORDER BY ord")?;
        let rows = q.query_map([session], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).filter_map(|s| serde_json::from_str(&s).ok()).collect())
    }

    pub fn save_items(&mut self, session: &str, items: &[(usize, &Item)]) -> Result<()> {
        let tx = self.db.transaction()?;
        {
            let mut q = tx.prepare_cached("INSERT INTO items VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET ord=?3,json=?4")?;
            for (ord, it) in items {
                q.execute(params![it.id, session, *ord as i64, serde_json::to_string(it)?])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    pub fn delete(&self, id: &str) -> Result<()> {
        self.db.execute("DELETE FROM sessions WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn spent(&self, agent: Agent, model: &str, session: &str, input: u64, cached: u64, output: u64) -> Result<()> {
        self.db.execute(
            "INSERT INTO spent VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![crate::util::now(), agent.name(), model, session, input as i64, cached as i64, output as i64],
        )?;
        Ok(())
    }

    /// Tokens per local day, oldest first: [claude, chatgpt].
    pub fn daily(&self, days: i64) -> Vec<[u64; 2]> {
        let mut out = vec![[0u64; 2]; days as usize];
        let today = chrono::Local::now().date_naive();
        let since = crate::util::now() - days * 86400;
        let Ok(mut q) = self.db.prepare("SELECT ts,agent,input+output FROM spent WHERE ts>=?1") else { return out };
        let Ok(rows) = q.query_map([since], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))) else { return out };
        for (ts, agent, n) in rows.flatten() {
            let Some(d) = chrono::DateTime::from_timestamp(ts, 0) else { continue };
            let off = (today - d.with_timezone(&chrono::Local).date_naive()).num_days();
            if off >= 0 && off < days {
                out[(days - 1 - off) as usize][if agent == "Claude" { 0 } else { 1 }] += n.max(0) as u64;
            }
        }
        out
    }

    /// Sessions whose messages contain the text.
    pub fn search(&self, text: &str) -> Vec<String> {
        let like = format!("%{}%", text.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let Ok(mut q) = self.db.prepare("SELECT DISTINCT session FROM items WHERE json LIKE ?1 ESCAPE '\\' LIMIT 200") else { return vec![] };
        q.query_map([like], |r| r.get(0)).map(|r| r.flatten().collect()).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip_and_cascade() {
        let p = std::env::temp_dir().join(format!("tandem-test-{}.db", uuid::Uuid::new_v4()));
        let mut s = Store::open(&p).unwrap();
        let mut r = Row {
            id: "a".into(), title: "T".into(), cwd: "C:/x".into(), pinned: false, archived: false, created: 1, updated: 2,
            claude_id: None, codex_id: Some("t1".into()), seen: [0, 1], cfg: SessionCfg::default(), preview: String::new(),
        };
        s.save_session(&r).unwrap();
        let mut it = Item::new(Author::User, Body::Text { text: "hello 100%".into(), to: None, files: vec![], peer: false });
        s.save_items("a", &[(0, &it)]).unwrap();
        it.body = Body::Text { text: "edited 100%".into(), to: None, files: vec![], peer: false };
        s.save_items("a", &[(0, &it)]).unwrap();
        // Re-saving the session must not cascade-delete its messages.
        r.title = "T2".into();
        s.save_session(&r).unwrap();
        assert_eq!(s.items("a").unwrap().len(), 1);
        assert_eq!(s.search("100%"), vec!["a".to_string()]);
        assert!(s.search("100x").is_empty());
        let rows = s.sessions().unwrap();
        assert_eq!((rows[0].title.as_str(), rows[0].codex_id.as_deref()), ("T2", Some("t1")));
        assert_eq!(rows[0].cfg.claude.perm, "auto");
        assert_eq!(rows[0].cfg.codex.perm, "full");
        s.delete("a").unwrap();
        assert!(s.items("a").unwrap().is_empty());
        drop(s);
        let _ = std::fs::remove_file(p);
    }
}
