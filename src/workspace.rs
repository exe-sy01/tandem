use crate::engine::{Run, Session, State};
use crate::model::{Agent, Author, Body, Item, N, Target, ToolState};
use crate::util;
use serde_json::{Value, json};

fn author(author: Author) -> &'static str {
    match author {
        Author::User => "User",
        Author::System => "Tandem",
        agent => agent.agent().unwrap().name(),
    }
}

pub fn target_names(target: Target) -> Vec<&'static str> {
    target.agents().iter().map(|agent| agent.name()).collect()
}

pub fn state(run: &Run) -> &'static str {
    match run.state {
        State::Idle => "idle",
        State::Starting => "starting",
        State::Working if run.asking.is_some() => "waiting_for_teammate",
        State::Working => "working",
    }
}

pub fn changes(session: &Session) -> Value {
    let mut paths = std::collections::HashSet::new();
    let mut recent = Vec::new();
    for item in session.items.iter().rev() {
        let (Some(agent), Body::Tool { diffs, .. }) = (item.author.agent(), &item.body) else { continue };
        let cwd = session.cwd_of(agent);
        for diff in diffs {
            let path = util::rel(&diff.path, &cwd);
            if paths.insert((agent, path.replace('\\', "/").to_lowercase())) {
                recent.push(json!({"agent":agent.name(), "path":path, "kind":diff.kind, "item_id":item.id, "turn":item.turn}));
            }
            if recent.len() == 32 {
                return json!({"files":recent,"more":true});
            }
        }
    }
    json!({"files":recent,"more":false})
}

pub fn agents(session: &Session, availability: [&str; N]) -> Vec<Value> {
    Agent::ALL.iter().map(|&agent| {
        let run = &session.run[agent.i()];
        let config = session.cfg.of(agent);
        let model = if run.model_live.is_empty() { config.model.as_str() } else { run.model_live.as_str() };
        let current_tool = session.items.iter().rev().find_map(|item| {
            if item.author != agent.author() || item.turn != run.turn_no() { return None; }
            let Body::Tool { name, title, state: ToolState::Running, .. } = &item.body else { return None; };
            Some(json!({"name":name,"title":title,"item_id":item.id}))
        });
        json!({
            "agent":agent.name(), "availability":availability[agent.i()], "state":state(run),
            "cwd":session.cwd_of(agent), "model":model, "permissions":config.perm,
            "waiting_on_agent":run.asking.map(Agent::name), "active_tool":current_tool,
            "plan":session.todos[agent.i()].iter().filter(|(_, state)| state != "completed").take(8)
                .map(|(title, state)| json!({"title":title,"state":state})).collect::<Vec<_>>(),
        })
    }).collect()
}

fn message(item: &Item) -> Option<Value> {
    let mut value = match &item.body {
        Body::Text { text, to, files, peer } => {
            let text = crate::engine::clean_tags(text);
            let clipped = util::clip(&text, 3000);
            json!({"kind":"message","truncated":clipped != text,"text":clipped,
                "to":to.map(target_names),"files":files,"peer":peer})
        }
        Body::Notice { text, error } => {
            let clipped = util::clip(text, 3000);
            let mut value = json!({"kind":"notice","truncated":clipped != *text,"text":clipped,"error":error});
            if let Some(review) = &item.review {
                value["review"] = review.clone();
            }
            value
        }
        _ => return None,
    };
    value["id"] = json!(item.id);
    value["author"] = json!(author(item.author));
    value["timestamp"] = json!(item.ts);
    value["turn"] = json!(item.turn);
    Some(value)
}

/// The cursor stops before unfinished messages so later reads can still see them in order.
pub fn conversation(items: &[Item], after: Option<&str>, limit: usize) -> Result<Value, &'static str> {
    let end = items.iter().position(|item| item.live && matches!(item.body, Body::Text { .. } | Body::Notice { .. })).unwrap_or(items.len());
    let limit = limit.clamp(1, 50);
    let (messages, has_more) = if let Some(cursor) = after {
        let start = if cursor.is_empty() { 0 } else {
            items[..end].iter().position(|item| item.id == cursor).ok_or("The cursor is unavailable in this conversation. Omit after to read the latest messages or use an empty cursor to start at the beginning.")? + 1
        };
        let mut found = items[start..end].iter().filter_map(message);
        let messages = found.by_ref().take(limit).collect::<Vec<_>>();
        (messages, found.next().is_some())
    } else {
        let mut messages = items[..end].iter().rev().filter_map(message).take(limit).collect::<Vec<_>>();
        messages.reverse();
        (messages, false)
    };
    let cursor = messages.last().and_then(|item| item["id"].as_str()).or(after).unwrap_or("");
    Ok(json!({"cursor":cursor,"has_more":has_more,"streaming":end < items.len(),"messages":messages}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(text: &str) -> Item {
        Item::new(Author::System, Body::Notice { text:text.into(), error:false })
    }

    #[test]
    fn cursor_resumes_without_skipping_interleaved_stream() {
        let mut items = vec![note("first"), note("still streaming"), note("third")];
        items[1].live = true;
        let first = conversation(&items, None, 20).unwrap();
        assert_eq!(first["messages"].as_array().unwrap().len(), 1);
        assert_eq!(first["streaming"], true);
        items[1].live = false;
        let second = conversation(&items, first["cursor"].as_str(), 1).unwrap();
        assert_eq!(second["messages"][0]["id"], items[1].id);
        assert_eq!(second["has_more"], true);
        let third = conversation(&items, second["cursor"].as_str(), 20).unwrap();
        assert_eq!(third["messages"][0]["id"], items[2].id);
        assert_eq!(third["has_more"], false);
        assert!(conversation(&items, Some("another-chat"), 20).is_err());
    }

    #[test]
    fn conversation_keeps_persisted_review_details() {
        let mut item = note("Review complete");
        item.review = Some(json!({"artifact_id":"snapshot-1","verdict":"approve"}));
        let page = conversation(&[item], None, 20).unwrap();
        assert_eq!(page["messages"][0]["review"]["artifact_id"], "snapshot-1");
    }
}
