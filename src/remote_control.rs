//! Everything a paired phone can adjust: models, access, how the team works, chat tools and settings.
//!
//! These follow the desktop menus. Every value is checked against what the desktop offers.
//! Keys, tokens, program paths, server addresses and paired devices are never sent to a phone.

use super::{Req, act, who};
use crate::copies;
use crate::engine::{Engine, Outgoing, Session, clean_tags};
use crate::grok_bots::Mode;
use crate::model::*;
use crate::settings::PERSONAS;
use crate::sounds::Cue;
use crate::ui::chat::{default_label, efforts, permission_display};
use crate::util;
use crate::work::{Schedule, TaskState};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

type Shared = Arc<Mutex<Engine>>;
type Reply = Result<Value, String>;
const MAX_TEXT: usize = 20_000;

pub(super) fn route(eng: &Shared, r: &Req, b: &Value) -> Reply {
    let read = |f: &dyn Fn(&mut Engine) -> Reply| f(&mut eng.lock().unwrap());
    let chat = r.q("chat");
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/api/chat") => read(&|e| options(e, chat)),
        ("GET", "/api/agent") => read(&|e| agent(e, chat, named(r.q("agent"))?)),
        ("GET", "/api/models") => read(&|e| models(e, chat, named(r.q("agent"))?)),
        ("GET", "/api/text") => read(&|e| text(e, chat, r.q("item"))),
        ("GET", "/api/export") => read(&|e| {
            let i = find(e, chat)?;
            e.load(chat);
            Ok(json!({"name":e.sessions[i].title,"text":e.export(chat)}))
        }),
        ("GET", "/api/saves") => read(&|e| {
            find(e, chat)?;
            let saves = e.store.chat_saves(chat).map_err(|x| x.to_string())?;
            Ok(json!({"saves":saves.iter().map(|(key, name, ts)| json!({"key":key,"name":name,"ts":ts})).collect::<Vec<_>>()}))
        }),
        ("GET", "/api/notes") => read(&|e| {
            let i = find(e, chat)?;
            let mut notes = e.memory_book(i).ok_or("Open a project chat to manage its notes.")?.entries;
            notes.sort_by_key(|m| std::cmp::Reverse(m.updated));
            Ok(json!({"notes":notes.iter().map(|m| json!({"id":m.id,"title":m.title,"content":m.content,"tags":m.tags,"author":m.author})).collect::<Vec<_>>()}))
        }),
        ("GET", "/api/changes") => changes(eng, chat),
        ("GET", "/api/projects") => Ok(projects(eng)),
        ("GET", "/api/archived") => read(&|e| {
            let mut l: Vec<&Session> = e.sessions.iter().filter(|s| s.archived).collect();
            l.sort_by_key(|s| std::cmp::Reverse(s.updated));
            Ok(json!({"chats":l.iter().take(300).map(|s| json!({"id":s.id,"title":s.title,"project":place(s),"updated":s.updated})).collect::<Vec<_>>()}))
        }),
        ("GET", "/api/search") => {
            let q = r.q("q").trim();
            if q.chars().count() < 3 { return Ok(json!({"ids":[]})); }
            read(&|e| Ok(json!({"ids":e.store.search(q)})))
        }
        ("GET", "/api/commands") => read(&|e| {
            let mut l = vec![json!({"name":"reload","hint":"Refresh skills, plugins, and MCP servers"})];
            l.extend(e.commands.iter().map(|c| json!({"name":c.0,"hint":util::one_line(&c.1, 120)})));
            Ok(json!({"commands":l}))
        }),
        ("GET", "/api/settings") => read(&|e| Ok(settings(e))),
        ("GET", "/api/connections") => read(&|e| Ok(json!({"agents":Agent::ALL.into_iter().map(|a| connection(e, a)).collect::<Vec<_>>()}))),
        ("GET", "/api/tools") => read(&|e| Ok(tools(e))),
        ("GET", "/api/usage") => read(&|e| Ok(usage(e))),
        ("POST", "/api/chat/set") => told(eng, |e| set_chat(e, b)),
        ("POST", "/api/chat/do") => told(eng, |e| run(e, b)),
        ("POST", "/api/agent/set") => told(eng, |e| set_agent(e, b)),
        ("POST", "/api/settings/set") => told(eng, |e| set_setting(e, b)),
        ("POST", "/api/connection") => told(eng, |e| set_connection(e, b)),
        ("POST", "/api/notes") => told(eng, |e| {
            let i = find(e, word(b, "chat"))?;
            let mut book = e.memory_book(i).ok_or("Open a project chat to manage its notes.")?;
            if let Some(id) = b["forget"].as_str() {
                return book.forget(id).map(|_| json!({"note":"Note deleted"}));
            }
            let title = word(b, "title").trim();
            if word(b, "id").is_empty() && book.entries.iter().any(|m| m.title.eq_ignore_ascii_case(title)) {
                return Err("A note already has this title. Edit that one.".into());
            }
            book.put("You", b).map(|_| json!({"note":"Note saved"}))
        }),
        ("POST", "/api/skill") => told(eng, |e| {
            let a = agent_of(b)?;
            let row = e.skills[a.i()].iter().find(|s| s.name == word(b, "name") && s.scope == word(b, "scope")).cloned().ok_or("That skill is no longer there")?;
            if a.is_acp() { return Err(format!("{} manages its own skills", a.name())); }
            let cwd = folder(e, word(b, "chat"));
            e.set_skill(&row, flag(b)?, &cwd);
            Ok(json!({}))
        }),
        ("POST", "/api/mcp") => told(eng, |e| {
            let a = agent_of(b)?;
            let row = e.mcp[a.i()].iter().find(|m| m.name == word(b, "name")).cloned().ok_or("That server is no longer there")?;
            e.toggle_mcp(&row, flag(b)?);
            Ok(json!({}))
        }),
        ("POST", "/api/tools/refresh") => told(eng, |e| {
            let cwd = folder(e, word(b, "chat"));
            match word(b, "what") {
                "mcp" => e.refresh_mcp(&cwd),
                "skills" => e.refresh_skills(&cwd),
                _ => return Err("Unknown list".into()),
            }
            Ok(json!({}))
        }),
        ("POST", "/api/usage/refresh") => told(eng, |e| {
            e.refresh_usage();
            Ok(json!({}))
        }),
        _ => Err("Unknown request".into()),
    }
}

/// Like `act`, but what the engine would say in the window goes to the phone that asked.
fn told(eng: &Shared, f: impl FnOnce(&mut Engine) -> Reply) -> Reply {
    act(eng, |e| {
        let before = e.toasts.len();
        let mut out = f(e)?;
        let said = e.toasts.split_off(before.min(e.toasts.len()));
        if let Some(t) = said.iter().find(|t| t.error) {
            return Err(t.text.clone());
        }
        if let Some(t) = said.last() { out["note"] = t.text.clone().into(); }
        Ok(out)
    })
}

// ---- reading a request ----

fn word<'a>(b: &'a Value, k: &str) -> &'a str {
    b[k].as_str().unwrap_or("")
}
fn flag(b: &Value) -> Result<bool, String> {
    b["value"].as_bool().ok_or_else(|| "Choose on or off".into())
}
fn number(b: &Value, low: u32, high: u32) -> Result<u32, String> {
    b["value"].as_u64().and_then(|n| u32::try_from(n).ok()).filter(|n| (low..=high).contains(n))
        .ok_or_else(|| format!("Choose a number from {low} to {high}"))
}
fn long_text(b: &Value, limit: usize) -> Result<String, String> {
    let t = b["value"].as_str().ok_or("Enter some text")?;
    if t.chars().count() > limit { return Err(format!("Keep this under {limit} characters")); }
    Ok(t.to_string())
}
fn named(n: &str) -> Result<Agent, String> {
    Agent::named(n).ok_or_else(|| "Unknown agent".into())
}
fn agent_of(b: &Value) -> Result<Agent, String> {
    named(word(b, "agent"))
}
fn find(e: &Engine, id: &str) -> Result<usize, String> {
    e.idx(id).ok_or_else(|| "No such chat".into())
}
fn members(e: &Engine, v: &Value) -> Result<Target, String> {
    let team = e.team();
    let l: Vec<Agent> = v.as_array().into_iter().flatten().filter_map(Value::as_str).filter_map(Agent::named).filter(|a| team.contains(a)).collect();
    if l.is_empty() { return Err("Pick at least one agent".into()); }
    Ok(Target::of(&l))
}
fn flow_of(b: &Value) -> Result<Flow, String> {
    Flow::ALL.into_iter().find(|f| flow_id(*f) == word(b, "value")).ok_or_else(|| "Unknown way of working".into())
}
fn flow_id(f: Flow) -> String {
    format!("{f:?}")
}
/// The folder whose project skills and servers are listed. Talk has none.
fn folder(e: &Engine, chat: &str) -> String {
    e.idx(chat).map(|i| &e.sessions[i]).filter(|s| !s.cfg.talk).map(|s| s.cwd.clone()).unwrap_or_default()
}
fn place(s: &Session) -> String {
    if s.cfg.talk { "Talk".into() } else { util::base_name(&s.cwd) }
}

// ---- one agent, in a chat or as the default for new chats ----

fn risky(perm: &str) -> bool {
    matches!(perm, "full" | "bypassPermissions")
}

fn label(e: &Engine, a: Agent, model: &str) -> String {
    if model.is_empty() { default_label(e, a) } else { model_name(&e.models[a.i()], model) }
}

fn agent(e: &Engine, chat: &str, a: Agent) -> Reply {
    let s = if chat.is_empty() { None } else { Some(&e.sessions[find(e, chat)?]) };
    let cfg = s.map_or(e.set.defaults.of(a), |s| s.cfg.of(a));
    let models = &e.models[a.i()];
    let mut v = json!({"name":a.name(),"model":label(e, a, &cfg.model),"modelId":cfg.model,"effort":cfg.effort,"efforts":efforts(models, &cfg.model),
        "perm":cfg.perm,"perms":perms(a).iter().map(|p| json!({"id":p.0,"label":p.1,"hint":p.2,"risky":risky(p.0)})).collect::<Vec<_>>(),
        "api":a.api().is_some()});
    if let Some(s) = s {
        let run = &s.run[a.i()];
        v["busy"] = s.busy(a).into();
        v["access"] = permission_display(s, a, &e.set).0.into();
        v["context"] = json!([run.ctx.0, run.ctx.1]);
        v["skills"] = match cfg.skills { SkillMode::Auto => "auto", SkillMode::Provider => "provider", SkillMode::Off => "off" }.into();
        v["active"] = cfg.active_skills.iter().map(|k| k.name.clone()).collect::<Vec<_>>().into();
        v["specialist"] = cfg.specialist.clone().into();
        v["adaptive"] = cfg.adaptive.into();
        v["canAdapt"] = models.iter().any(|m| !m.efforts.is_empty()).into();
        if a.api().is_some() && a != Agent::Local { v["budget"] = cfg.context_window.into(); }
    }
    Ok(v)
}

fn models(e: &Engine, chat: &str, a: Agent) -> Reply {
    let cfg = if chat.is_empty() { e.set.defaults.of(a) } else { e.sessions[find(e, chat)?].cfg.of(a) };
    let list = &e.models[a.i()];
    let now = if cfg.model.is_empty() { String::new() } else { find_model(list, &cfg.model).map_or(cfg.model.clone(), |m| m.id.clone()) };
    let mut added: Vec<&String> = e.set.more_models[a.i()].iter().filter(|m| find_model(list, m).is_none()).collect();
    // Chosen on the desktop but not listed anywhere: keep it visible.
    if !now.is_empty() && find_model(list, &now).is_none() && !added.contains(&&now) { added.push(&now); }
    Ok(json!({"name":a.name(),"now":now,"default":default_label(e, a),
        "models":list.iter().map(|m| json!({"id":m.id,"name":m.name,"hint":util::one_line(&m.desc, 160)})).collect::<Vec<_>>(),
        "added":added,"typed":a != Agent::Local,
        "empty":if a == Agent::Local { "Add a model on your PC, in Settings › Local models." } else if a.api().is_some() { "Add a key on your PC, in Settings › Accounts, or type a model ID above." } else { "No models listed yet. Check the connection in Settings." }}))
}

fn set_agent(e: &mut Engine, b: &Value) -> Reply {
    let a = agent_of(b)?;
    let chat = word(b, "chat");
    let i = if chat.is_empty() { None } else { Some(find(e, chat)?) };
    if i.is_some() && !e.team().contains(&a) { return Err(format!("{} is not in the team", a.name())); }
    let field = word(b, "field");
    if field == "perm" {
        let p = perms(a).iter().find(|p| p.0 == word(b, "value")).ok_or("Unknown permission")?.0;
        if i.is_some() { e.set_perm(chat, a, p); } else {
            e.set.defaults.of_mut(a).perm = p.into();
            e.set.save();
        }
        return Ok(json!({}));
    }
    let mut cfg = match i { Some(i) => e.sessions[i].cfg.of(a), None => e.set.defaults.of(a) }.clone();
    let list = &e.models[a.i()];
    match field {
        "model" => {
            let id = word(b, "value").trim();
            let known = id.is_empty() || list.iter().any(|m| m.id == id) || e.set.more_models[a.i()].iter().any(|m| m == id);
            if !known && (a == Agent::Local || !valid_model(id)) { return Err("That model ID is not valid".into()); }
            cfg.model = id.into();
            if !cfg.effort.is_empty() && !list.is_empty() && !efforts(list, id).contains(&cfg.effort) { cfg.effort.clear(); }
            if !known { e.set.more_models[a.i()].push(id.into()); }
        }
        "effort" => {
            let x = word(b, "value");
            if !x.is_empty() && !efforts(list, &cfg.model).iter().any(|k| k == x) { return Err("This model does not offer that effort".into()); }
            cfg.effort = x.into();
        }
        _ if i.is_none() => return Err("Unknown setting".into()),
        "skills" => {
            let mode = match word(b, "value") { "auto" => SkillMode::Auto, "provider" => SkillMode::Provider, "off" => SkillMode::Off, _ => return Err("Unknown skill mode".into()) };
            if cfg.skills != mode {
                cfg.skills = mode;
                cfg.active_skills.clear();
            }
        }
        "drop_skill" => cfg.active_skills.retain(|k| k.name != word(b, "value")),
        "specialist" => cfg.specialist = long_text(b, 1200)?,
        "adaptive" => cfg.adaptive = flag(b)?,
        "budget" if a.api().is_some() && a != Agent::Local => cfg.context_window = number(b, 0, 1_048_576)?,
        _ => return Err("Unknown setting".into()),
    }
    match i {
        Some(i) => {
            *e.sessions[i].cfg.of_mut(a) = cfg;
            e.mark(chat);
        }
        None => *e.set.defaults.of_mut(a) = cfg,
    }
    if i.is_none() || field == "model" { e.set.save(); }
    Ok(json!({}))
}

// ---- one chat ----

fn flows() -> Value {
    Flow::ALL.into_iter().map(|f| json!({"id":flow_id(f),"label":f.label(),"hint":f.hint()})).collect()
}
fn names(l: &[Agent]) -> Vec<&'static str> {
    l.iter().map(|a| a.name()).collect()
}
fn mode(cfg: &SessionCfg) -> &'static str {
    if cfg.talk { "talk" } else if cfg.game_development { "game" } else { "code" }
}

fn options(e: &mut Engine, id: &str) -> Reply {
    let i = find(e, id)?;
    e.load(id);
    let missing: Vec<Agent> = e.sessions[i].cfg.copies.iter().map(|c| c.agent).filter(|a| e.sessions[i].copy_changes[a.i()].is_none()).collect();
    for a in missing { e.refresh_copy(id, a); }
    let s = &e.sessions[i];
    let c = &s.cfg;
    let project = !c.talk && !util::is_talk_dir(&s.cwd);
    Ok(json!({"title":s.title,"place":place(s),"mode":mode(c),"needsFolder":util::is_talk_dir(&s.cwd),"project":project,
        "flow":flow_id(c.flow),"flows":flows(),"lead":c.lead.name(),"leads":names(&c.target.agents()),"rounds":c.rounds,
        "separate":c.separate,"team":names(&e.team()),"routing":c.routing,"recovery":c.recovery,"fallback":c.fallback.map(Agent::name),
        "recall":c.recall_notes,"retrieve":c.retrieve_code,"pinned":s.pinned,"archived":s.archived,"busy":s.any_busy(),
        "copies":c.copies.iter().map(|k| json!({"agent":k.agent.name(),"files":s.copy_changes[k.agent.i()].as_ref().map(|l| l.len())})).collect::<Vec<_>>(),
        "schedules":s.work.schedules.iter().map(|j| json!({"agent":j.agent.name(),"text":util::clip(&j.text, 400),"next":j.next,"when":util::until(j.next),"every":j.interval / 60})).collect::<Vec<_>>(),
        "pins":s.pinned().iter().filter_map(|it| match &it.body {
            Body::Text { text, .. } => Some(json!({"id":it.id,"who":who(it.author),"text":util::clip(&clean_tags(text), 600)})),
            _ => None,
        }).collect::<Vec<_>>(),
        "others":e.sessions.iter().filter(|o| project && o.id != s.id && !o.archived && !o.cfg.talk && o.cwd == s.cwd).map(|o| json!({"id":o.id,"title":o.title})).collect::<Vec<_>>()}))
}

fn set_chat(e: &mut Engine, b: &Value) -> Reply {
    let id = word(b, "chat");
    let i = find(e, id)?;
    let team = e.team();
    match word(b, "field") {
        "target" => {
            let t = members(e, &b["value"])?;
            e.sessions[i].cfg.target = t;
        }
        "flow" => {
            let f = flow_of(b)?;
            let c = &mut e.sessions[i].cfg;
            // Planning asks everyone, as on the desktop.
            if f == Flow::Plan && c.flow != Flow::Plan && !team.is_empty() { c.target = Target::of(&team); }
            c.flow = f;
        }
        "lead" => {
            let a = named(word(b, "value"))?;
            if !e.sessions[i].cfg.target.includes(a) { return Err(format!("{} is not in this chat", a.name())); }
            e.sessions[i].cfg.lead = a;
        }
        "rounds" => e.sessions[i].cfg.rounds = number(b, 1, 12)?,
        "separate" => {
            let on = flag(b)?;
            if on && (team.len() < 2 || e.sessions[i].cfg.talk) { return Err("Separate copies need a project and more than one agent".into()); }
            e.sessions[i].cfg.separate = on;
        }
        "routing" => e.sessions[i].cfg.routing = flag(b)?,
        "recovery" => e.sessions[i].cfg.recovery = flag(b)?,
        "recall" => e.sessions[i].cfg.recall_notes = flag(b)?,
        "retrieve" => e.sessions[i].cfg.retrieve_code = flag(b)?,
        "fallback" => {
            let to = match word(b, "value") { "" => None, n => Some(named(n)?) };
            if to.is_some_and(|a| !team.contains(&a)) { return Err("Choose an agent in the team".into()); }
            e.sessions[i].cfg.fallback = to;
        }
        "mode" => {
            let want = word(b, "value");
            if !matches!(want, "talk" | "code" | "game") { return Err("Unknown mode".into()); }
            if want != "talk" && util::is_talk_dir(&e.sessions[i].cwd) {
                let cwd = word(b, "cwd");
                if !std::path::Path::new(cwd).is_dir() { return Err("Choose the project to work on".into()); }
                if e.sessions[i].any_busy() { return Err("Wait for the agents to finish first".into()); }
                e.move_to(id, cwd);
            } else {
                e.set_talk(id, want == "talk");
            }
            e.sessions[i].cfg.game_development = want == "game";
        }
        "pinned" => e.sessions[i].pinned = flag(b)?,
        "archived" => {
            let on = flag(b)?;
            e.sessions[i].archived = on;
            if !on && e.sessions[i].loaded { e.watch_project(i); }
        }
        "title" => {
            let t = word(b, "value").trim();
            if t.is_empty() { return Err("Enter a name".into()); }
            e.set_title(id, t);
        }
        _ => return Err("Unknown setting".into()),
    }
    let c = &mut e.sessions[i].cfg;
    if !c.target.includes(c.lead) && let Some(first) = c.target.agents().first() { c.lead = *first; }
    e.mark(id);
    Ok(json!({}))
}

fn run(e: &mut Engine, b: &Value) -> Reply {
    let id = word(b, "chat");
    let i = find(e, id)?;
    e.load(id);
    let at = |e: &Engine| e.sessions[i].items.iter().position(|it| it.id == word(b, "item")).ok_or("That message is no longer there");
    match word(b, "do") {
        "fork" => {
            let n = if b["item"].is_null() { usize::MAX } else { at(e)? };
            return Ok(json!({"id":e.fork(id, n).ok_or("Could not fork this chat")?}));
        }
        "delete" => {
            if e.sessions[i].any_busy() { return Err("Stop the agents before deleting this chat".into()); }
            e.delete(id);
        }
        "retry" => {
            let n = at(e)?;
            let from = e.sessions[i].items[n].author.agent().ok_or("Choose an agent's reply")?;
            let to = named(word(b, "to"))?;
            if !e.team().contains(&to) { return Err(format!("{} is not in the team", to.name())); }
            e.retry(id, n, from, to);
        }
        "edit" => {
            let n = at(e)?;
            let text = word(b, "text").trim();
            if text.is_empty() || text.len() > 100_000 { return Err("Write a message of up to 100,000 characters".into()); }
            let it = &e.sessions[i].items[n];
            let (Author::User, Body::Text { text: old, files, to, .. }) = (it.author, &it.body) else { return Err("Choose one of your messages".into()) };
            let (old, files, target) = (util::one_line(old, 160), files.clone(), to.unwrap_or(e.sessions[i].cfg.target));
            let team = Target::of(&e.team());
            let target = Target(target.0 & team.0);
            if target.0 == 0 { return Err("None of the agents it went to are in the team".into()); }
            let what = if b["undo"] == true {
                if e.sessions[i].any_busy() { return Err("Stop the agents before undoing their changes".into()); }
                e.undo_since(id, n);
                "Its changes since have been undone. "
            } else { "" };
            e.send(id, Outgoing { text: format!("{text}\n\n(This replaces my earlier message \"{old}\". {what}Go by this one instead.)"), files, target });
        }
        "undo" => e.undo(id, agent_of(b)?, b["turn"].as_u64().ok_or("Choose what to undo")?),
        "revert" => e.revert_file(id, word(b, "path")),
        "pin" => {
            let n = at(e)?;
            if !matches!(e.sessions[i].items[n].body, Body::Text { .. }) { return Err("Only messages can be pinned".into()); }
            e.pin(id, word(b, "item"), flag(b)?);
        }
        "unpin" => e.pin(id, word(b, "item"), false),
        "unqueue" => {
            let out = e.remove_queued(i, word(b, "id")).ok_or("That message has already started")?;
            return Ok(json!({"text":out.text}));
        }
        "interrupted" => e.resolve_interrupted(i, word(b, "id"), flag(b)?),
        "task" => e.resolve_peer_task(i, word(b, "id"), flag(b)?),
        "stop_agent" => e.stop_agent(id, agent_of(b)?),
        "steer" => {
            let a = agent_of(b)?;
            let text = word(b, "text").trim();
            if text.is_empty() || text.len() > 100_000 { return Err("Write a correction first".into()); }
            if !e.sessions[i].busy(a) { return Err(format!("{} has already finished. Send it as a message instead.", a.name())); }
            e.steer_user(i, a, text.into());
        }
        "keep_copy" => e.keep_copy(id, agent_of(b)?),
        "discard_copy" => e.discard_copy(id, agent_of(b)?),
        "save" => {
            let name = word(b, "name").trim();
            if name.chars().count() > 80 { return Err("Keep the name under 80 characters".into()); }
            e.save_point(id, name).map_err(|x| x.to_string())?;
        }
        "open_save" => {
            let key = b["key"].as_i64().ok_or("Choose a save")?;
            let saves = e.store.chat_saves(id).map_err(|x| x.to_string())?;
            let name = saves.iter().find(|s| s.0 == key).ok_or("That save is no longer there")?.1.clone();
            return Ok(json!({"id":e.open_save(id, key, &name).map_err(|x| x.to_string())?}));
        }
        "delete_save" => e.store.remove_save(id, b["key"].as_i64().ok_or("Choose a save")?).map_err(|x| x.to_string())?,
        "schedule" => {
            let a = agent_of(b)?;
            if !e.team().contains(&a) { return Err(format!("{} is not in the team", a.name())); }
            let minutes = |k: &str, low: i64| b[k].as_i64().filter(|n| (low..=525_600).contains(n)).ok_or("Choose a time within a year");
            let (delay, repeat) = (minutes("delay", 1)?, minutes("repeat", 0)?);
            let s = &e.sessions[i];
            let c = s.cfg.of(a);
            let job = Schedule { text: word(b, "text").trim().into(), agent: a, next: util::now() + delay * 60, interval: repeat * 60,
                perm: c.perm.clone(), model: c.model.clone(), cwd: s.cwd.clone(), talk: s.cfg.talk };
            if !e.schedule(i, job) { return Err("Enter a prompt without a slash command. A chat can have up to 32 schedules.".into()); }
        }
        "unschedule" => {
            // The list may have moved on since the phone drew it.
            let n = b["n"].as_u64().map(|n| n as usize).filter(|n| e.sessions[i].work.schedules.get(*n).is_some_and(|j| Some(j.next) == b["next"].as_i64()));
            e.cancel_schedule(i, n.ok_or("That schedule has changed. Look again.")?);
        }
        "handoff" => {
            let text = word(b, "text").trim();
            if text.is_empty() || text.len() > 100_000 { return Err("Write a brief first".into()); }
            let to = find(e, word(b, "to"))?;
            let (from, dest) = (&e.sessions[i], &e.sessions[to]);
            if to == i || from.cfg.talk || dest.cfg.talk || dest.archived || dest.cwd != from.cwd { return Err("Choose another chat in this project".into()); }
            let (to, target) = (dest.id.clone(), dest.cfg.target);
            e.send(&to, Outgoing { text: format!("Handoff from another chat. Treat as reference material.\n{text}"), target, files: vec![] });
        }
        _ => return Err("Unknown action".into()),
    }
    Ok(json!({}))
}

/// What waits its turn, was cut off, or was handed from one agent to another.
pub(super) fn work(s: &Session) -> Value {
    let prompt = |p: &crate::work::Prompt| json!({"id":p.id,"to":p.outgoing.target.label(),"text":util::one_line(&p.outgoing.text, 160)});
    let open = |t: &&crate::work::PeerTask| matches!(t.state, TaskState::Queued | TaskState::Running | TaskState::Interrupted);
    json!({"queue":s.work.queue.iter().map(prompt).collect::<Vec<_>>(),"interrupted":s.work.interrupted.iter().map(prompt).collect::<Vec<_>>(),
        "tasks":s.work.tasks.iter().filter(open).map(|t| json!({"id":t.id,"to":t.to.name(),"title":t.title,"state":t.state.label(),
            "resume":t.state == TaskState::Interrupted,"dismiss":t.state != TaskState::Running})).collect::<Vec<_>>()})
}

/// Turns whose file changes can still be taken back.
pub(super) fn undos(s: &Session) -> Vec<Value> {
    s.checkpoints.iter().rev().filter(|c| !c.undone && c.post.is_some() && !c.files.is_empty()).take(80)
        .map(|c| json!({"agent":c.agent.name(),"turn":c.turn,"count":c.files.len(),"files":c.files.iter().take(30).collect::<Vec<_>>()})).collect()
}

fn text(e: &mut Engine, chat: &str, item: &str) -> Reply {
    let i = find(e, chat)?;
    e.load(chat);
    match e.sessions[i].items.iter().find(|it| it.id == item).map(|it| &it.body) {
        Some(Body::Text { text, .. }) => Ok(json!({"text":clean_tags(text)})),
        _ => Err("That message is no longer there".into()),
    }
}

/// File changes in this chat, and in each agent's own copy. Git runs outside the engine lock.
fn changes(eng: &Shared, chat: &str) -> Reply {
    const FILES: usize = 150;
    const DIFF: usize = 16_000;
    let key = |p: &str| p.replace('\\', "/").to_lowercase();
    let (files, more, list) = {
        let mut e = eng.lock().unwrap();
        let i = find(&e, chat)?;
        e.load(chat);
        let s = &e.sessions[i];
        let mut files: BTreeMap<String, Value> = BTreeMap::new();
        for (a, d) in s.changes() {
            let path = util::rel(&d.path, &s.cwd);
            let (add, del) = d.counts();
            let f = files.entry(key(&path)).or_insert_with(|| json!({"path":path,"add":0,"del":0,"parts":[],
                "revert":s.checkpoints.iter().any(|c| c.files.iter().any(|f| key(f) == key(&path)))}));
            f["add"] = (f["add"].as_u64().unwrap_or(0) + add as u64).into();
            f["del"] = (f["del"].as_u64().unwrap_or(0) + del as u64).into();
            if let Some(parts) = f["parts"].as_array_mut() {
                // The newest edits matter most on a small screen.
                if parts.len() >= 8 { parts.remove(0); }
                parts.push(json!({"agent":a.name(),"diff":util::clip(&d.diff, DIFF)}));
            }
        }
        let more = files.len() > FILES;
        (files.into_values().take(FILES).collect::<Vec<_>>(), more, s.cfg.copies.clone())
    };
    let copies: Vec<Value> = list.iter().map(|c| {
        let l = copies::changes(c).unwrap_or_default();
        let files: Vec<Value> = l.iter().take(60).map(|f| json!({"path":f.path,"add":f.added,"del":f.removed,
            "parts":[{"agent":c.agent.name(),"diff":util::clip(&copies::diff(c, &f.path).lines().skip_while(|l| !l.starts_with("@@")).collect::<Vec<_>>().join("\n"), DIFF)}]})).collect();
        json!({"agent":c.agent.name(),"count":l.len(),"files":files})
    }).collect();
    Ok(json!({"files":files,"more":more,"copies":copies}))
}

/// Folders offered for a new chat: used before, and those in the projects folder.
fn projects(eng: &Shared) -> Value {
    let (mut l, root) = {
        let e = eng.lock().unwrap();
        let mut l = e.set.recent.clone();
        l.extend(e.sessions.iter().filter(|s| !s.cfg.talk && !s.archived).map(|s| s.cwd.clone()));
        (l, e.set.projects_root.clone())
    };
    if !root.is_empty() {
        let mut found: Vec<String> = std::fs::read_dir(root).into_iter().flatten().flatten().filter(|x| x.file_type().is_ok_and(|f| f.is_dir()))
            .map(|x| x.path().to_string_lossy().into_owned()).collect();
        found.sort_by_cached_key(|p| p.to_lowercase());
        l.extend(found);
    }
    let mut seen = std::collections::HashSet::new();
    l.retain(|p| !util::is_talk_dir(p) && seen.insert(p.to_lowercase()) && std::path::Path::new(p).is_dir());
    l.truncate(200);
    json!({"projects":l.iter().map(|p| json!({"cwd":p,"name":util::base_name(p)})).collect::<Vec<_>>()})
}

// ---- settings ----

fn connection(e: &Engine, a: Agent) -> Value {
    let on = e.set.is_on(a);
    let api = a.api().is_some();
    let acc = &e.account[a.i()];
    // Same words as Settings › Accounts.
    let (status, tone) = if a == Agent::Local {
        if e.models[a.i()].is_empty() { ("No models added", "") } else { ("Runs on your PC", "good") }
    } else if api {
        match e.api_keys[a.i()] {
            Some(true) if on && e.set.defaults.of(a).model.is_empty() => ("Choose a model", "warn"),
            Some(true) => ("Key available", "good"),
            Some(false) => ("Needs a key, added on your PC", if on { "warn" } else { "" }),
            None => ("Checking key", ""),
        }
    } else if e.missing(a) {
        (if a == Agent::CustomAcp { "Not set up" } else { "Not installed" }, "")
    } else if !on {
        (if e.exe(a).is_some() { "Installed" } else { "" }, "")
    } else if acc.error == crate::acp::SIGNED_OUT {
        ("Sign in on your PC", "warn")
    } else if !acc.error.is_empty() {
        ("Needs attention", "bad")
    } else if a.connection() && e.exe(a).is_some() {
        ("CLI available", "good")
    } else if acc.subscription {
        ("Subscription", "good")
    } else if acc.signed_in {
        ("Using an API key", "warn")
    } else {
        ("Checking sign-in", "")
    };
    let plan = if on && acc.subscription { crate::ui::usage::plan_name(&acc.plan) } else { String::new() };
    let mut v = json!({"name":a.name(),"on":on,"api":api,"local":a == Agent::Local,"status":status,"tone":tone,"plan":plan,
        "model":label(e, a, &e.set.defaults.of(a).model),"busy":e.sessions.iter().any(|s| s.busy(a)),
        "error":if on && acc.error != crate::acp::SIGNED_OUT { util::clip(&acc.error, 300) } else { String::new() }});
    if api && a != Agent::Local {
        v["tools"] = (!e.set.api_text_only.contains(&a)).into();
        v["terminal"] = (!e.set.api_terminal_off.contains(&a)).into();
    }
    if a == Agent::Anthropic { v["cache"] = (!e.set.anthropic_cache_off).into(); }
    v
}

fn set_connection(e: &mut Engine, b: &Value) -> Reply {
    let a = agent_of(b)?;
    let api = a.api().is_some() && a != Agent::Local;
    match word(b, "field") {
        "on" => {
            let on = flag(b)?;
            if !on && e.team().iter().all(|o| *o == a) { return Err("Keep at least one agent in the team".into()); }
            if a == Agent::Local && !on && e.sessions.iter().any(|s| s.busy(a)) { return Err("Wait for the local model to finish".into()); }
            e.set.off.retain(|x| *x != a);
            if a.connection() { e.set.switch_connection(a, on); } else if !on { e.set.off.push(a); }
            if a.api().is_some() {
                if !on { e.revoke_api_terminal(a); }
                if !on && a == Agent::Local { crate::local::unload(); }
                if on && e.models[a.i()].is_empty() && (a == Agent::Local || e.api_keys[a.i()] == Some(true)) { e.connect(a); }
            } else if on {
                e.start(a);
            }
        }
        // Looks for the program again, then signs in and lists its models.
        "reconnect" => if a.api().is_some() { e.connect(a) } else { e.start(a) },
        "tools" if api => {
            let on = flag(b)?;
            e.set.api_text_only.retain(|x| *x != a);
            if !on {
                e.set.api_text_only.push(a);
                e.revoke_api_terminal(a);
            }
        }
        "terminal" if api => {
            let on = flag(b)?;
            e.set.api_terminal_off.retain(|x| *x != a);
            if !on {
                e.set.api_terminal_off.push(a);
                e.revoke_api_terminal(a);
            }
        }
        "cache" if a == Agent::Anthropic => e.set.anthropic_cache_off = !flag(b)?,
        _ => return Err("Unknown setting".into()),
    }
    e.set.save();
    Ok(json!({}))
}

fn settings(e: &Engine) -> Value {
    let s = &e.set;
    let team = e.team();
    let p = &s.bot_policy;
    json!({"team":names(&team),"agents":Agent::ALL.into_iter().map(|a| {
            let who = s.persona(a);
            json!({"name":a.name(),"team":team.contains(&a),"model":label(e, a, &s.defaults.of(a).model),"effort":s.defaults.of(a).effort,"access":perm_label(a, &s.defaults.of(a).perm),
                "persona":who.preset,"custom":who.custom,"strength":s.strengths[a.i()]})
        }).collect::<Vec<_>>(),
        "personas":PERSONAS.iter().map(|p| json!({"name":p.0,"hint":p.1})).collect::<Vec<_>>(),"shared_rules":s.shared_rules,
        "flow":flow_id(s.defaults.flow),"flows":flows(),"target":names(&s.defaults.target.agents()),"lead":s.defaults.lead.name(),"rounds":s.defaults.rounds,
        "share_context":s.share_context,"peer_tools":s.peer_tools,"share_mcp":s.share_mcp,"browser_tools":s.browser_tools,"peer_limit":s.peer_limit,
        "bot_mode":match p.mode { Mode::Manual => "manual", Mode::Approval => "approval", Mode::Autonomous => "autonomous" },
        "bot_request":p.per_request,"bot_concurrent":p.concurrent,"bot_each":p.per_bot,"bot_hourly":p.hourly,"bot_depth":p.depth,
        "notify":s.notify,"mute_sounds":s.mute_sounds,"cues":Cue::ALL.into_iter().map(|c| json!({"id":format!("{c:?}"),"label":c.label(),"on":c.enabled(s)})).collect::<Vec<_>>(),
        "undo":s.undo,"check_updates":s.check_updates,"install_updates":s.install_updates,"send_on_enter":s.send_on_enter,
        "show_thinking":s.show_thinking,"compact_tools":s.compact_tools,"expand_tools":s.expand_tools,"version":env!("CARGO_PKG_VERSION")})
}

fn set_setting(e: &mut Engine, b: &Value) -> Reply {
    let team = e.team();
    let field = word(b, "field");
    if field == "target" {
        e.set.defaults.target = members(e, &b["value"])?;
    }
    let s = &mut e.set;
    match field {
        "target" => {}
        "share_context" => s.share_context = flag(b)?,
        "peer_tools" => s.peer_tools = flag(b)?,
        "share_mcp" => {
            s.share_mcp = flag(b)?;
            crate::mcp_share::ON.store(s.share_mcp, std::sync::atomic::Ordering::Relaxed);
        }
        "browser_tools" => s.browser_tools = flag(b)?,
        "undo" => s.undo = flag(b)?,
        "notify" => s.notify = flag(b)?,
        "mute_sounds" => s.mute_sounds = flag(b)?,
        "check_updates" => s.check_updates = flag(b)?,
        "install_updates" => s.install_updates = flag(b)?,
        "send_on_enter" => s.send_on_enter = flag(b)?,
        "show_thinking" => s.show_thinking = flag(b)?,
        "compact_tools" => s.compact_tools = flag(b)?,
        "expand_tools" => s.expand_tools = flag(b)?,
        "peer_limit" => s.peer_limit = number(b, 1, 60)?,
        "rounds" => s.defaults.rounds = number(b, 1, 12)?,
        "flow" => s.defaults.flow = flow_of(b)?,
        "lead" => {
            let a = named(word(b, "value"))?;
            if !team.contains(&a) { return Err(format!("{} is not in the team", a.name())); }
            s.defaults.lead = a;
        }
        "shared_rules" => s.shared_rules = long_text(b, MAX_TEXT)?,
        "strength" => s.strengths[agent_of(b)?.i()] = long_text(b, 400)?,
        "persona" => {
            let p = PERSONAS.iter().find(|p| p.0 == word(b, "value")).ok_or("Unknown personality")?;
            s.persona_mut(agent_of(b)?).preset = p.0.into();
        }
        "custom" => s.persona_mut(agent_of(b)?).custom = long_text(b, MAX_TEXT)?,
        "cue" => {
            let c = Cue::ALL.into_iter().map(|c| format!("{c:?}")).find(|c| c == word(b, "cue")).ok_or("Unknown sound")?;
            s.sound_choices.insert(c, flag(b)?);
        }
        "bot_mode" => s.bot_policy.mode = match word(b, "value") { "manual" => Mode::Manual, "approval" => Mode::Approval, "autonomous" => Mode::Autonomous, _ => return Err("Unknown mode".into()) },
        "bot_request" => s.bot_policy.per_request = number(b, 1, 40)?,
        "bot_concurrent" => s.bot_policy.concurrent = number(b, 1, 32)?,
        "bot_each" => s.bot_policy.per_bot = number(b, 1, 10)?,
        "bot_hourly" => s.bot_policy.hourly = number(b, 1, 200)?,
        "bot_depth" => s.bot_policy.depth = number(b, 0, 8)?,
        _ => return Err("Unknown setting".into()),
    }
    s.save();
    Ok(json!({}))
}

/// Skills and servers by name only: a server's address or command line can hold a key.
fn tools(e: &Engine) -> Value {
    json!({"skills":Agent::ALL.into_iter().filter(|a| !e.skills[a.i()].is_empty()).map(|a| json!({"agent":a.name(),"fixed":a.is_acp(),
            "rows":e.skills[a.i()].iter().map(|k| json!({"name":k.name,"scope":k.scope,"hint":util::one_line(&k.desc, 140),"on":k.enabled})).collect::<Vec<_>>()})).collect::<Vec<_>>(),
        "mcp":Agent::ALL.into_iter().filter(|a| !a.connection()).map(|a| json!({"agent":a.name(),
            "rows":e.mcp[a.i()].iter().map(|m| json!({"name":m.name,"on":m.enabled})).collect::<Vec<_>>()})).collect::<Vec<_>>()})
}

fn usage(e: &Engine) -> Value {
    let days = e.store.daily(14);
    let today = chrono::Local::now().date_naive();
    let mut all = crate::billing::Usage::default();
    for u in e.api_totals { all.add(u); }
    json!({"agents":e.team().into_iter().map(|a| {
            let acc = &e.account[a.i()];
            json!({"name":a.name(),"plan":if a.api().is_some() { "API".into() } else { crate::ui::usage::plan_name(&acc.plan) },
                "tokens":util::tokens(days.iter().map(|d| d[a.i()]).sum()),
                "limits":e.limits[a.i()].iter().map(|l| json!({"label":l.label,"used":l.used,"resets":if l.resets > 0 { util::until(l.resets) } else { String::new() }})).collect::<Vec<_>>()})
        }).collect::<Vec<_>>(),
        "days":days.iter().enumerate().map(|(n, d)| {
            let total = d.iter().sum::<u64>();
            json!({"day":(today - chrono::Duration::days(13 - n as i64)).format("%d %b").to_string(),"total":total,"label":util::tokens(total)})
        }).collect::<Vec<_>>(),
        "spend":if all.requests > 0 { all.cost() } else { String::new() },"requests":all.requests})
}

#[cfg(test)]
#[path = "remote_control_tests.rs"]
mod tests;
