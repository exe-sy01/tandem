//! Request budgeting for stateless model connections. Never mutate the stored transcript.
use crate::model::*;
use serde_json::{Value, json};
use std::collections::HashSet;

#[derive(Clone, Copy, Debug, Default)]
pub struct Meter {
    pub used: usize,
    pub window: usize,
    pub skipped: usize,
    pub shortened: usize,
}

// Conservative approximation for text/code. Non-ASCII text often costs more per character.
pub fn tokens(s: &str) -> usize {
    if s.is_ascii() {
        return s.len().div_ceil(3);
    }
    let ascii = s.bytes().filter(u8::is_ascii).count();
    ascii.div_ceil(3) + (s.len() - ascii).div_ceil(2)
}
pub fn window(local: Option<u32>, override_size: u32) -> usize {
    local
        .unwrap_or(if override_size == 0 {
            16384
        } else {
            override_size
        })
        .clamp(2048, 1_048_576) as usize
}
pub fn reserve(window: usize) -> usize {
    (window / 4).min(4096)
}

pub fn words(s: &str) -> HashSet<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .filter(|w| (3..=64).contains(&w.len()))
        .map(str::to_lowercase)
        .filter(|w| {
            !matches!(
                w.as_str(),
                "this"
                    | "that"
                    | "with"
                    | "and"
                    | "the"
                    | "you"
                    | "can"
                    | "for"
                    | "from"
                    | "please"
                    | "what"
                    | "how"
                    | "are"
                    | "use"
                    | "our"
                    | "have"
                    | "would"
                    | "should"
                    | "your"
                    | "need"
                    | "want"
            )
        })
        .take(64)
        .collect()
}

pub fn excerpt(s: &str, budget: usize) -> String {
    if tokens(s) <= budget {
        return s.into();
    }
    if budget < 16 {
        return String::new();
    }
    let bytes = (budget - 8) * if s.is_ascii() { 3 } else { 2 };
    let a = s.floor_char_boundary(bytes / 2);
    let b = s.ceil_char_boundary(s.len() - bytes / 2);
    format!("{}\n[… shortened …]\n{}", &s[..a], &s[b..])
}

pub struct History<'a> {
    pub items: &'a [Item],
    pub agent: Agent,
    pub share: bool,
    pub skip: Option<&'a str>,
    pub pins: &'a [String],
    pub query: &'a str,
}
impl History<'_> {
    pub fn select(&self, budget: usize) -> (Vec<Value>, usize, usize) {
        let q = words(self.query);
        let mut candidates = Vec::new();
        let mut full = 0;
        for (i, item) in self.items.iter().enumerate().rev() {
            if item.live || Some(item.id.as_str()) == self.skip || self.pins.contains(&item.id) {
                continue;
            }
            let Body::Text { text, to, .. } = &item.body else {
                continue;
            };
            if !self.share
                && item.author != self.agent.author()
                && !(item.author == Author::User && to.is_none_or(|t| t.includes(self.agent)))
            {
                continue;
            }
            if text.trim().is_empty() {
                continue;
            }
            full += 1;
            if candidates.len() >= 1024 {
                continue;
            }
            let cost = tokens(text) + 16;
            candidates.push((i, text, item.author, cost));
        }
        // Preserve chronological ordering on the wire. Under pressure, give recent
        // messages first choice, then retrieve older relevant decisions and requests.
        let pressure = candidates.iter().map(|v| v.3).sum::<usize>() > budget;
        let mut ranked = Vec::new();
        for (age, (i, text, author, cost)) in candidates.into_iter().enumerate() {
            let score = if !pressure || age < 3 {
                1000 - age.min(999)
            } else {
                let sample = &text[..text.floor_char_boundary(text.len().min(3000))];
                let matches = words(sample).intersection(&q).count();
                64 / (age + 1) + matches * 20 + usize::from(author == Author::User) * 4
            };
            ranked.push((score, i, text, author, cost))
        }
        ranked.sort_by_key(|v| std::cmp::Reverse(v.0));
        let mut left = budget;
        let mut selected = vec![];
        let mut shortened = 0;
        for (_, i, text, author, cost) in ranked {
            if left < 20 {
                break;
            }
            let cap = if pressure {
                left.min((budget / 5).max(96))
            } else {
                left
            };
            if cost > cap && cap < 72 {
                continue;
            }
            let mut value = excerpt(text, cap - 16);
            if value.is_empty() {
                continue;
            }
            if value.len() < text.len() {
                shortened += 1
            }
            let role = if author == self.agent.author() {
                "assistant"
            } else {
                "user"
            };
            if role == "user"
                && let Some(other) = author.agent()
            {
                value = format!("[{}] {value}", other.name());
            }
            left = left.saturating_sub(tokens(&value) + 8);
            selected.push((i, json!({"role":role,"content":value})))
        }
        selected.sort_by_key(|v| v.0);
        let skipped = full - selected.len();
        (
            selected.into_iter().map(|(_, v)| v).collect(),
            skipped,
            shortened,
        )
    }
}

pub fn effort(query: &str, supported: &[String]) -> Option<String> {
    let q = query.to_lowercase();
    let choices = if q.len() > 800
        || [
            "debug",
            "architect",
            "refactor",
            "review",
            "implement",
            "investigate",
            "optimise",
            "optimize",
        ]
        .iter()
        .any(|w| q.contains(w))
    {
        ["high", "xhigh", "medium"]
    } else if q.len() < 100 {
        ["low", "minimal", "medium"]
    } else {
        ["medium", "high", "low"]
    };
    choices
        .into_iter()
        .find(|v| supported.iter().any(|s| s == v))
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(author: Author, text: &str) -> Item {
        Item::new(
            author,
            Body::Text {
                text: text.into(),
                to: None,
                files: vec![],
                peer: false,
            },
        )
    }
    #[test]
    fn selects_relevant_old_turn_and_latest_without_reordering() {
        let mut items = vec![item(Author::User, "Keep gazebo green")];
        for _ in 0..24 {
            items.push(item(Agent::Local.author(), &"background ".repeat(35)))
        }
        items.push(item(Author::User, "new request"));
        let h = History {
            items: &items,
            agent: Agent::Local,
            share: false,
            skip: None,
            pins: &[],
            query: "gazebo",
        };
        let (v, lost, _) = h.select(610);
        assert!(lost > 0);
        assert_eq!(v[0]["content"], "Keep gazebo green");
        assert_eq!(v.last().unwrap()["content"], "new request");
        assert_eq!(h.select(32000).0.len(), items.len());
    }
    #[test]
    fn privacy_pins_and_current_request() {
        let mut items = vec![
            item(Author::User, "pinned"),
            item(Agent::Claude.author(), "private"),
            item(Author::User, "now"),
            item(Author::User, "live"),
            item(Author::User, "private request"),
        ];
        items[3].live = true;
        if let Body::Text { to, .. } = &mut items[4].body {
            *to = Some(Agent::Claude.target())
        }
        let pins = [items[0].id.clone()];
        let mut h = History {
            items: &items,
            agent: Agent::Local,
            share: false,
            skip: Some(&items[2].id),
            pins: &pins,
            query: "private",
        };
        assert!(h.select(500).0.is_empty());
        h.share = true;
        assert_eq!(h.select(500).0.len(), 2);
    }
    #[test]
    fn unicode_and_large_context() {
        let s = format!("START{}END", "🦀".repeat(8000));
        let out = excerpt(&s, 100);
        assert!(tokens(&out) <= 100 && out.starts_with("START") && out.ends_with("END"));
        assert_eq!(excerpt(&s, 32000), s);
        assert_eq!(window(Some(8192), 65536), 8192);
        assert_eq!(window(None, 65536), 65536);
    }
}
