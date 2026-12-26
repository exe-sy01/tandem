use crate::model::*;
use crate::work::WorkState;
use anyhow::Result;
use rusqlite::{Connection, Transaction, params};

pub struct Store {
    pub(crate) db: Connection,
}

pub struct Row {
    pub id: String,
    pub title: String,
    pub cwd: String,
    pub pinned: bool,
    pub archived: bool,
    pub created: i64,
    pub updated: i64,
    /// Each agent's own saved session.
    pub ids: [Option<String>; N],
    pub seen: [usize; N],
    pub cfg: SessionCfg,
    pub preview: String,
    pub work: Option<WorkState>,
}

impl Store {
    pub fn open(path: &std::path::Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS sessions(
               id TEXT PRIMARY KEY, title TEXT, cwd TEXT, pinned INT, archived INT, created INT, updated INT,
               claude_id TEXT, codex_id TEXT, seen0 INT, seen1 INT, cfg TEXT, preview TEXT);
             CREATE TABLE IF NOT EXISTS bot_routes(id TEXT PRIMARY KEY, name TEXT UNIQUE COLLATE NOCASE, role TEXT, callback TEXT);
             CREATE TABLE IF NOT EXISTS bot_jobs(id TEXT PRIMARY KEY, session TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
               route TEXT, name TEXT, sender TEXT, task TEXT, state TEXT, result TEXT, updated INTEGER, token TEXT UNIQUE, expires INTEGER);
             CREATE TABLE IF NOT EXISTS bot_delegations(
               job TEXT PRIMARY KEY REFERENCES bot_jobs(id) ON DELETE CASCADE,
               request TEXT NOT NULL, parent TEXT, depth INTEGER NOT NULL, started INTEGER);
             CREATE INDEX IF NOT EXISTS bot_budget ON bot_delegations(started);
             CREATE INDEX IF NOT EXISTS bot_request ON bot_delegations(request);
             CREATE INDEX IF NOT EXISTS bot_chat ON bot_jobs(session);
             CREATE TABLE IF NOT EXISTS items(
               id TEXT PRIMARY KEY, session TEXT REFERENCES sessions(id) ON DELETE CASCADE, ord INT, json TEXT);
             CREATE INDEX IF NOT EXISTS items_by ON items(session, ord);
             CREATE TABLE IF NOT EXISTS api_cost(
               agent TEXT, raw INT, hits INT, writes INT, output INT, nano_usd INT, unpriced INT,
               saved INT, compared INT, reported INT);
             CREATE TABLE IF NOT EXISTS anthropic_cost(
               id INTEGER PRIMARY KEY, raw INT, hits INT, writes INT, output INT, nano_usd INT, unpriced INT);
             CREATE TABLE IF NOT EXISTS spent(
               ts INT, agent TEXT, model TEXT, session TEXT, input INT, cached INT, output INT);
             CREATE TABLE IF NOT EXISTS chat_saves(
               id INTEGER PRIMARY KEY, session TEXT NOT NULL REFERENCES sessions(id) ON DELETE CASCADE,
               name TEXT NOT NULL, created INT NOT NULL, snapshot TEXT NOT NULL);
             CREATE INDEX IF NOT EXISTS saves_by_chat ON chat_saves(session,id);
             CREATE TABLE IF NOT EXISTS checkpoints(
               session TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE, json TEXT);
             CREATE TABLE IF NOT EXISTS members(
               session TEXT REFERENCES sessions(id) ON DELETE CASCADE, agent TEXT, id TEXT, seen INT, PRIMARY KEY(session, agent));
             CREATE TABLE IF NOT EXISTS work_state(
               session TEXT PRIMARY KEY REFERENCES sessions(id) ON DELETE CASCADE, json TEXT NOT NULL);",
        )?;
        Ok(Self { db })
    }

    pub fn sessions(&self) -> Result<Vec<Row>> {
        let mut q = self.db.prepare(
            "SELECT id,title,cwd,pinned,archived,created,updated,claude_id,codex_id,seen0,seen1,cfg,preview,work_state.json
             FROM sessions LEFT JOIN work_state ON sessions.id=work_state.session ORDER BY updated DESC",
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
                ids: { let mut v = [const { None }; N]; v[0] = r.get(7)?; v[1] = r.get(8)?; v },
                seen: { let mut v = [0; N]; v[0] = r.get::<_, i64>(9)? as usize; v[1] = r.get::<_, i64>(10)? as usize; v },
                cfg: serde_json::from_str(&r.get::<_, String>(11)?).unwrap_or_default(),
                preview: r.get(12)?,
                work: r.get::<_, Option<String>>(13)?.and_then(|json| serde_json::from_str(&json).ok()),
            })
        })?;
        let mut rows: Vec<Row> = rows.filter_map(|r| r.ok()).collect();
        let mut q = self.db.prepare("SELECT session,agent,id,seen FROM members")?;
        let more = q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, i64>(3)?)))?;
        for (s, a, id, seen) in more.flatten() {
            if let (Some(r), Some(a)) = (rows.iter_mut().find(|r| r.id == s), Agent::named(&a)) {
                (r.ids[a.i()], r.seen[a.i()]) = (id, seen as usize);
            }
        }
        Ok(rows)
    }

    pub fn save_session(&self, r: &Row) -> Result<()> {
        self.save_session_and_items(r, &[])
    }

    pub fn save_session_and_items(&self, r: &Row, items: &[(usize, &Item)]) -> Result<()> {
        self.save_rows(r, items, None)
    }

    // Consume an approved proposal in the same transaction as the new session and its queue.
    pub fn save_rows(&self, r: &Row, items: &[(usize, &Item)], parent: Option<&Row>) -> Result<()> {
        let tx = self.db.unchecked_transaction()?;
        if let Some(parent) = parent { Self::write_row(&tx, parent)?; }
        Self::write_row(&tx, r)?;
        Self::write_items(&tx, &r.id, items)?;
        tx.commit()?;
        Ok(())
    }

    fn write_row(tx: &Transaction<'_>, r: &Row) -> Result<()> {
        tx.execute(
            "INSERT INTO sessions VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
             ON CONFLICT(id) DO UPDATE SET title=?2,cwd=?3,pinned=?4,archived=?5,updated=?7,claude_id=?8,codex_id=?9,seen0=?10,seen1=?11,cfg=?12,preview=?13",
            params![
                r.id, r.title, r.cwd, r.pinned, r.archived, r.created, r.updated, r.ids[0], r.ids[1],
                r.seen[0] as i64, r.seen[1] as i64, serde_json::to_string(&r.cfg)?, r.preview
            ],
        )?;
        for a in Agent::ALL.into_iter().skip(2).filter(|a| r.ids[a.i()].is_some() || r.seen[a.i()] > 0) {
            tx.execute(
                "INSERT INTO members VALUES(?1,?2,?3,?4) ON CONFLICT(session,agent) DO UPDATE SET id=?3,seen=?4",
                params![r.id, a.name(), r.ids[a.i()], r.seen[a.i()] as i64],
            )?;
        }
        if let Some(work) = &r.work {
            tx.execute(
                "INSERT INTO work_state VALUES(?1,?2) ON CONFLICT(session) DO UPDATE SET json=?2",
                params![r.id, serde_json::to_string(work)?],
            )?;
        }
        Ok(())
    }

    pub fn items(&self, session: &str) -> Result<Vec<Item>> {
        let mut q = self.db.prepare("SELECT json FROM items WHERE session=?1 ORDER BY ord")?;
        let rows = q.query_map([session], |r| r.get::<_, String>(0))?;
        Ok(rows.filter_map(|r| r.ok()).filter_map(|s| serde_json::from_str(&s).ok()).collect())
    }

    pub fn save_items(&mut self, session: &str, items: &[(usize, &Item)]) -> Result<()> {
        let tx = self.db.transaction()?;
        Self::write_items(&tx, session, items)?;
        tx.commit()?;
        Ok(())
    }

    fn write_items(tx: &Transaction<'_>, session: &str, items: &[(usize, &Item)]) -> Result<()> {
        if !items.is_empty() {
            let mut q = tx.prepare_cached("INSERT INTO items VALUES(?1,?2,?3,?4) ON CONFLICT(id) DO UPDATE SET ord=?3,json=?4")?;
            for (ord, it) in items {
                q.execute(params![it.id, session, *ord as i64, serde_json::to_string(it)?])?;
            }
        }
        Ok(())
    }

    pub fn checkpoints(&self, session: &str) -> Vec<Checkpoint> {
        let j: Option<String> = self.db.query_row("SELECT json FROM checkpoints WHERE session=?1", [session], |r| r.get(0)).ok();
        j.and_then(|j| serde_json::from_str(&j).ok()).unwrap_or_default()
    }
    pub fn save_checkpoints(&self, session: &str, c: &[Checkpoint]) -> Result<()> {
        self.db.execute("INSERT INTO checkpoints VALUES(?1,?2) ON CONFLICT(session) DO UPDATE SET json=?2", params![session, serde_json::to_string(c)?])?;
        Ok(())
    }

    pub fn save_chat(&self, id: &str, name: &str, snapshot: &str) -> Result<()> {
        self.db.execute("INSERT INTO chat_saves(session,name,created,snapshot) VALUES (?1,?2,?3,?4)",
            params![id, name, crate::util::now(), snapshot])?;
        Ok(())
    }

    pub fn chat_saves(&self, id: &str) -> Result<Vec<(i64, String, i64)>> {
        let mut stmt = self.db.prepare("SELECT id,name,created FROM chat_saves WHERE session=?1 ORDER BY id DESC")?;
        let rows = stmt.query_map([id], |r| Ok((r.get(0)?,r.get(1)?,r.get(2)?)))?;
        Ok(rows.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn snapshot(&self, chat: &str, key: i64) -> Result<String> {
        Ok(self.db.query_row("SELECT snapshot FROM chat_saves WHERE session=?1 AND id=?2",
            params![chat,key], |r| r.get(0))?)
    }

    pub fn remove_save(&self, chat: &str, key: i64) -> Result<()> {
        self.db.execute("DELETE FROM chat_saves WHERE session=?1 AND id=?2", params![chat,key])?;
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

    pub fn record_api(&mut self, agent:Agent, model: &str, session: &str, u: crate::billing::Usage) -> Result<()> {
        let tx = self.db.transaction()?;
        tx.execute("INSERT INTO spent VALUES(?1,?2,?3,?4,?5,?6,?7)",
            params![crate::util::now(), agent.name(), model, session, i64::try_from(u.prompt())?, i64::try_from(u.read)?, i64::try_from(u.output)?])?;
        tx.execute("INSERT INTO api_cost(agent,raw,hits,writes,output,nano_usd,unpriced,saved,compared,reported)
            VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10)",
            params![agent.name(),i64::try_from(u.input)?, i64::try_from(u.read)?, i64::try_from(u.write)?,
                i64::try_from(u.output)?, i64::try_from(u.nano_usd)?, i64::try_from(u.unpriced)?,
                u.saved,i64::try_from(u.compared)?,i64::try_from(u.reported)?])?;
        tx.commit()?;
        Ok(())
    }

    pub fn api_totals(&self) -> Result<[crate::billing::Usage; N]> {
        // Earlier builds stored Anthropic charges without a model or a cache TTL.
        // Keep that spend in credit calculations without inventing historical savings.
        let mut totals = [crate::billing::Usage::default(); N];
        let mut q = self.db.prepare("SELECT agent,sum(raw),sum(hits),sum(writes),sum(output),sum(nano_usd),
            sum(unpriced),count(*),sum(saved),sum(compared),sum(reported) FROM (
            SELECT agent,raw,hits,writes,output,nano_usd,unpriced,saved,compared,reported FROM api_cost
            UNION ALL SELECT ?1,raw,hits,writes,output,nano_usd,unpriced,0,0,0 FROM anthropic_cost
            ) GROUP BY agent")?;
        let mut rows = q.query([Agent::Anthropic.name()])?;
        while let Some(r) = rows.next()? {
            let Some(agent) = Agent::named(&r.get::<_,String>(0)?) else { continue };
            let sum = |i:usize| r.get::<_,i64>(i).map(|n| n as u64);
            totals[agent.i()] = crate::billing::Usage {
                input:sum(1)?,read:sum(2)?,write:sum(3)?,output:sum(4)?,nano_usd:sum(5)?,
                unpriced:sum(6)?,requests:sum(7)?,saved:r.get(8)?,compared:sum(9)?,reported:sum(10)?
            };
        }
        Ok(totals)
    }

    /// Tokens per local day, oldest first, for each agent.
    pub fn daily(&self, days: i64) -> Vec<[u64; N]> {
        let mut out = vec![[0u64; N]; days as usize];
        let today = chrono::Local::now().date_naive();
        let since = crate::util::now() - days * 86400;
        let Ok(mut q) = self.db.prepare("SELECT ts,agent,input+output FROM spent WHERE ts>=?1") else { return out };
        let Ok(rows) = q.query_map([since], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?))) else { return out };
        for (ts, agent, n) in rows.flatten() {
            let Some(a) = Agent::named(&agent) else { continue };
            let Some(d) = chrono::DateTime::from_timestamp(ts, 0) else { continue };
            let off = (today - d.with_timezone(&chrono::Local).date_naive()).num_days();
            if off >= 0 && off < days {
                out[(days - 1 - off) as usize][a.i()] += n.max(0) as u64;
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
    fn provider_charges_survive_reopen_without_changing_legacy_credits() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("api.db");
        let mut s=Store::open(&path).unwrap();
        s.db.execute("INSERT INTO anthropic_cost(raw,hits,writes,output,nano_usd,unpriced) VALUES(10,20,30,40,500,0)",[]).unwrap();
        let mut u=crate::billing::Usage {requests:1, nano_usd:300, saved:-50, compared:1,..Default::default()};
        s.record_api(Agent::Anthropic,"claude","s",u).unwrap();
        u.saved=100;
        s.record_api(Agent::OpenAI,"gpt","s",u).unwrap();
        drop(s);
        let totals=Store::open(&path).unwrap().api_totals().unwrap();
        let a=totals[Agent::Anthropic.i()];
        assert_eq!((a.nano_usd,a.requests,a.compared,a.saved),(800,2,1,-50));
        assert_eq!(totals[Agent::OpenAI.i()],u);
        assert!(a.savings().contains("partial"));
        let old:crate::billing::Usage=serde_json::from_str(r#"{"requests":1,"nano_usd":500}"#).unwrap();
        assert_eq!(old.compared,0);
    }

    #[test]
    fn round_trip_and_cascade() {
        let p = std::env::temp_dir().join(format!("tandem-test-{}.db", uuid::Uuid::new_v4()));
        let mut s = Store::open(&p).unwrap();
        let mut r = Row {
            id: "a".into(), title: "T".into(), cwd: "C:/x".into(), pinned: false, archived: false, created: 1, updated: 2,
            ids: std::array::from_fn(|n| match n { 1 => Some("t1".into()), 2 => Some("g1".into()), _ => None }), seen: std::array::from_fn(|n| match n { 1 => 1, 2 => 5, _ => 0 }), cfg: SessionCfg::default(), preview: String::new(),
            work: None,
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
        assert_eq!((rows[0].title.as_str(), rows[0].ids[1].as_deref()), ("T2", Some("t1")));
        assert_eq!((rows[0].ids[2].as_deref(), &rows[0].seen[..4]), (Some("g1"), &[0, 1, 5, 0][..]));
        assert_eq!(rows[0].cfg.claude.perm, "auto");
        assert_eq!(rows[0].cfg.codex.perm, "full");
        s.delete("a").unwrap();
        assert!(s.items("a").unwrap().is_empty());
        drop(s);
        let _ = std::fs::remove_file(p);
    }
}
