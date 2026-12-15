//! Project memory: short notes the agents keep about a project, shared by every agent and every chat
//! in that folder. A decision, a convention, a command that worked, a trap to avoid: whatever the
//! next session should not have to find out again. Each turn sees only the titles; an agent reads
//! a note in full with memory_recall when it needs it, so the notes cost little until they are used.
use crate::util;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::path::PathBuf;

pub const MAX_ENTRIES: usize = 200;
const MAX_TITLE: usize = 120;
const MAX_CONTENT: usize = 8_000;
const MAX_TAGS: usize = 6;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Memory {
    pub id: String,
    pub title: String,
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
    /// The agent that last wrote it.
    pub author: String,
    pub created: i64,
    pub updated: i64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct File {
    project: String,
    entries: Vec<Memory>,
}

/// One project's notes, as stored on disk.
pub struct Book {
    path: PathBuf,
    project: String,
    pub entries: Vec<Memory>,
}

/// What a save did.
#[derive(Debug, PartialEq, Eq)]
pub enum Saved {
    Added,
    Updated,
}

/// FNV-1a: the same file name for the same project in every build.
fn hash(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| (h ^ b as u64).wrapping_mul(0x0100_0000_01b3))
}

fn words(text: &str) -> HashSet<String> {
    const COMMON: &[&str] = &["the", "and", "for", "with", "that", "this", "from", "into", "are", "was", "how", "what", "when", "use", "not"];
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() >= 3).map(str::to_lowercase)
        .filter(|w| !COMMON.contains(&w.as_str())).collect()
}

impl Book {
    /// The notes for a project, keyed as `crate::project::key` gives it.
    pub fn open(project: &str) -> Self {
        let path = util::data_dir().join("memory").join(format!("{:016x}.json", hash(project)));
        Self::at(path, project)
    }

    pub fn at(path: PathBuf, project: &str) -> Self {
        let file: File = std::fs::read(&path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        // A different project with the same hash starts empty rather than reading another's notes.
        let entries = if file.project == project { file.entries } else { vec![] };
        Self { path, project: project.into(), entries }
    }

    fn save(&self) -> Result<(), String> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        let body = serde_json::to_vec_pretty(&File { project: self.project.clone(), entries: self.entries.clone() }).map_err(|e| e.to_string())?;
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, body).map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, &self.path).map_err(|e| e.to_string())
    }

    /// Add a note, or replace one: by `id`, or else the one with the same title.
    pub fn put(&mut self, author: &str, args: &Value) -> Result<(Memory, Saved), String> {
        let title = args["title"].as_str().unwrap_or("").trim();
        let content = args["content"].as_str().unwrap_or("").trim();
        if title.is_empty() || content.is_empty() {
            return Err("A memory needs a title and content.".into());
        }
        if title.len() > MAX_TITLE || content.len() > MAX_CONTENT {
            return Err(format!("Keep the title under {MAX_TITLE} bytes and the content under {MAX_CONTENT}. Save one fact per memory."));
        }
        let tags: Vec<String> = args["tags"].as_array().into_iter().flatten().filter_map(Value::as_str)
            .map(|t| util::clip(t.trim(), 40).to_lowercase()).filter(|t| !t.is_empty()).take(MAX_TAGS).collect();
        let now = util::now();
        let found = match args["id"].as_str().filter(|id| !id.is_empty()) {
            Some(id) => Some(self.entries.iter().position(|m| m.id == id).ok_or("No memory has that ID. Omit id to add a new one.")?),
            None => self.entries.iter().position(|m| m.title.eq_ignore_ascii_case(title)),
        };
        let (memory, saved) = match found {
            Some(n) => {
                let m = &mut self.entries[n];
                (m.title, m.content, m.tags, m.author, m.updated) = (title.into(), content.into(), tags, author.into(), now);
                (m.clone(), Saved::Updated)
            }
            None => {
                if self.entries.len() >= MAX_ENTRIES {
                    return Err(format!("This project already has {MAX_ENTRIES} memories. Forget or merge old ones first."));
                }
                let m = Memory { id: uuid::Uuid::new_v4().simple().to_string()[..12].into(), title: title.into(), content: content.into(), tags, author: author.into(), created: now, updated: now };
                self.entries.push(m.clone());
                (m, Saved::Added)
            }
        };
        self.save()?;
        Ok((memory, saved))
    }

    pub fn forget(&mut self, id: &str) -> Result<Memory, String> {
        let n = self.entries.iter().position(|m| m.id == id).ok_or("No memory has that ID.")?;
        let gone = self.entries.remove(n);
        if let Err(e) = self.save() {
            self.entries.insert(n, gone);
            return Err(e);
        }
        Ok(gone)
    }

    /// The best matches for a query, newest first among equals. No query gives the newest.
    pub fn recall(&self, query: &str, limit: usize) -> Vec<&Memory> {
        let q = words(query);
        let mut scored: Vec<(usize, &Memory)> = self.entries.iter().filter_map(|m| {
            if q.is_empty() { return Some((0, m)); }
            let title = words(&m.title).intersection(&q).count();
            let tags = m.tags.iter().filter(|t| q.contains(t.as_str()) || words(t).intersection(&q).next().is_some()).count();
            let body = words(&m.content).intersection(&q).count();
            let score = 3 * title + 2 * tags + body.min(5);
            (score > 0).then_some((score, m))
        }).collect();
        scored.sort_by(|(a, x), (b, y)| b.cmp(a).then(y.updated.cmp(&x.updated)));
        scored.into_iter().take(limit).map(|(_, m)| m).collect()
    }

    /// The titles to show at the start of a turn: those that fit the prompt first, then the newest.
    pub fn index(&self, prompt: &str, budget: usize) -> String {
        if self.entries.is_empty() { return String::new(); }
        let mut order: Vec<&Memory> = self.recall(prompt, 12);
        let mut newest: Vec<&Memory> = self.entries.iter().collect();
        newest.sort_by(|a, b| b.updated.cmp(&a.updated));
        for m in newest {
            if !order.iter().any(|o| o.id == m.id) { order.push(m); }
        }
        let mut text = String::new();
        let mut shown = 0;
        for m in &order {
            let tags = if m.tags.is_empty() { String::new() } else { format!(" [{}]", m.tags.join(", ")) };
            let line = format!("- {} · {}{tags}\n", m.id, m.title);
            if text.len() + line.len() > budget { break; }
            text += &line;
            shown += 1;
        }
        let more = self.entries.len() - shown;
        if more > 0 { text += &format!("- …and {more} more; search them with memory_recall.\n"); }
        text
    }
}

pub fn to_json(m: &Memory) -> Value {
    json!({"id":m.id,"title":m.title,"content":m.content,"tags":m.tags,"author":m.author,"updated_at":m.updated})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> Book {
        let path = std::env::temp_dir().join(format!("tandem-mem-{}", uuid::Uuid::new_v4())).join("m.json");
        Book::at(path, "d:/proj")
    }

    #[test]
    fn saves_updates_by_title_and_persists() {
        let mut b = book();
        let (m, how) = b.put("Claude", &json!({"title":"Build command","content":"Run .\\build.ps1 test","tags":["Build"]})).unwrap();
        assert_eq!((how, m.tags.clone()), (Saved::Added, vec!["build".to_string()]));
        let (m2, how) = b.put("ChatGPT", &json!({"title":"build COMMAND","content":"Use .\\build.ps1 test, never cargo test directly"})).unwrap();
        assert_eq!((how, m2.id.clone(), m2.author.as_str()), (Saved::Updated, m.id.clone(), "ChatGPT"));
        let again = Book::at(b.path.clone(), "d:/proj");
        assert_eq!(again.entries.len(), 1);
        assert!(again.entries[0].content.contains("never cargo test"));
        // Another project that happens to share the file reads nothing.
        assert!(Book::at(b.path.clone(), "d:/other").entries.is_empty());
    }

    #[test]
    fn rejects_bad_input_and_unknown_ids() {
        let mut b = book();
        assert!(b.put("Claude", &json!({"title":"","content":"x"})).is_err());
        assert!(b.put("Claude", &json!({"title":"t","content":"x".repeat(MAX_CONTENT + 1)})).is_err());
        assert!(b.put("Claude", &json!({"id":"nope","title":"t","content":"x"})).is_err());
        assert!(b.forget("nope").is_err());
        for n in 0..MAX_ENTRIES {
            b.entries.push(Memory { id: n.to_string(), title: format!("t{n}"), content: "c".into(), tags: vec![], author: "a".into(), created: 0, updated: 0 });
        }
        assert!(b.put("Claude", &json!({"title":"one more","content":"x"})).is_err());
        assert!(b.put("Claude", &json!({"title":"T7","content":"updated is still fine"})).is_ok());
    }

    #[test]
    fn recall_ranks_titles_over_tags_over_content() {
        let mut b = book();
        let (a, _) = b.put("Claude", &json!({"title":"Snapshot timeouts","content":"Undo checkpoints skip build caches."})).unwrap();
        let (c, _) = b.put("Claude", &json!({"title":"Release steps","content":"Install renames the old exe.","tags":["snapshot"]})).unwrap();
        let (d, _) = b.put("Claude", &json!({"title":"Misc","content":"A snapshot is a git commit in the review store."})).unwrap();
        let ids: Vec<&str> = b.recall("why do snapshot checkpoints time out", 5).iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec![a.id.as_str(), c.id.as_str(), d.id.as_str()]);
        assert!(b.recall("unrelated words entirely", 5).is_empty());
        assert_eq!(b.recall("", 2).len(), 2);
        let gone = b.forget(&c.id).unwrap();
        assert_eq!(gone.title, "Release steps");
        assert_eq!(b.entries.len(), 2);
    }

    #[test]
    fn index_puts_relevant_titles_first_and_stays_in_budget() {
        let mut b = book();
        for n in 0..30 {
            b.put("Claude", &json!({"title":format!("Note number {n}"),"content":"filler"})).unwrap();
        }
        b.put("Claude", &json!({"title":"Shader compile flags","content":"Use -O2."})).unwrap();
        let index = b.index("fix the shader build", 400);
        assert!(index.lines().next().unwrap().contains("Shader compile flags"), "{index}");
        assert!(index.len() < 480 && index.contains("more; search them with memory_recall"), "{index}");
        assert!(book().index("anything", 400).is_empty());
    }
}
