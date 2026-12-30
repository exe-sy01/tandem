//! The phone's settings and chat tools, asked for over HTTP as a phone does.
use super::super::*;
use crate::engine::State;
use std::net::Shutdown;

const KEY: &str = "secret-value-never-shown";

fn fixture() -> (Arc<Mutex<Engine>>, String) {
    let (mut e, _rx, chat) = crate::engine::tests::engine();
    e.set.remote_devices.push(crate::settings::RemoteDevice { name: "Fixture".into(), token: "control-device".into(), added: 0 });
    let model = |id: &str, name: &str, efforts: &[&str]| ModelInfo { id: id.into(), name: name.into(), desc: "Sample model".into(), efforts: efforts.iter().map(|x| x.to_string()).collect(), ..Default::default() };
    e.models[Agent::Claude.i()] = vec![model("large", "Large", &["low", "high"]), model("small", "Small", &["low"])];
    e.models[Agent::Codex.i()] = vec![model("wide", "Wide", &["medium"])];
    e.mcp[Agent::Claude.i()] = vec![McpRow { agent: Agent::Claude, name: "files".into(), target: format!("https://example.test/?key={KEY}"), enabled: true, status: KEY.into(), managed: false }];
    e.skills[Agent::Claude.i()] = (0..300).map(|n| SkillRow { agent: Agent::Claude, name: format!("skill-{n}"), desc: "Sample skill".into(), path: "Z:/none/SKILL.md".into(), scope: "user".into(), enabled: n % 2 == 0 }).collect();
    (Arc::new(Mutex::new(e)), chat)
}

fn ask(eng: &Arc<Mutex<Engine>>, token: &str, path: &str, body: Option<Value>) -> (u16, Value) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
    let (socket, addr) = listener.accept().unwrap();
    let engine = eng.clone();
    let handler = std::thread::spawn(move || handle(socket, addr, &engine));
    let payload = body.as_ref().map(Value::to_string).unwrap_or_default();
    let method = if body.is_some() { "POST" } else { "GET" };
    write!(client, "{method} {path} HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{payload}", payload.len()).unwrap();
    client.shutdown(Shutdown::Write).unwrap();
    let mut reply = String::new();
    client.read_to_string(&mut reply).unwrap();
    handler.join().unwrap();
    let (head, body) = reply.split_once("\r\n\r\n").unwrap();
    (head.split(' ').nth(1).unwrap().parse().unwrap(), serde_json::from_str(body).unwrap_or(Value::Null))
}
fn get(eng: &Arc<Mutex<Engine>>, path: &str) -> (u16, Value) { ask(eng, "control-device", path, None) }
fn post(eng: &Arc<Mutex<Engine>>, path: &str, body: Value) -> (u16, Value) { ask(eng, "control-device", path, Some(body)) }

#[test]
fn every_control_needs_a_paired_phone() {
    let (eng, chat) = fixture();
    let before = eng.lock().unwrap().sessions[0].title.clone();
    for path in ["chat", "agent", "models", "text", "export", "saves", "notes", "changes", "projects", "archived", "search", "commands", "settings", "connections", "tools", "usage"] {
        assert_eq!(ask(&eng, "wrong", &format!("/api/{path}?chat={chat}"), None).0, 401, "{path}");
    }
    for path in ["chat/set", "chat/do", "agent/set", "settings/set", "connection", "notes", "skill", "mcp", "tools/refresh", "usage/refresh"] {
        assert_eq!(ask(&eng, "wrong", &format!("/api/{path}"), Some(json!({"chat":chat,"field":"title","value":"Changed"}))).0, 401, "{path}");
    }
    assert_eq!(eng.lock().unwrap().sessions[0].title, before);
}

#[test]
fn model_effort_and_access_follow_the_desktop_rules() {
    let (eng, chat) = fixture();
    let set = |agent: &str, field: &str, value: Value| post(&eng, "/api/agent/set", json!({"chat":chat,"agent":agent,"field":field,"value":value})).0;
    assert_eq!(set("Claude", "model", json!("large")), 200);
    assert_eq!(set("Claude", "effort", json!("high")), 200);
    assert_eq!(set("Claude", "effort", json!("extreme")), 400);
    // The smaller model has no high effort, so that choice goes back to the default.
    assert_eq!(set("Claude", "model", json!("small")), 200);
    {
        let e = eng.lock().unwrap();
        assert_eq!((e.sessions[0].cfg.of(Agent::Claude).model.as_str(), e.sessions[0].cfg.of(Agent::Claude).effort.as_str()), ("small", ""));
        assert_ne!(e.set.defaults.of(Agent::Claude).model, "small", "one chat must not change the defaults");
    }
    assert_eq!(set("Claude", "model", json!("typed-by-hand")), 200);
    assert_eq!(set("Claude", "model", json!("not a model; id")), 400);
    let list = get(&eng, &format!("/api/models?chat={chat}&agent=Claude")).1;
    assert_eq!((list["now"].as_str(), list["added"][0].as_str()), (Some("typed-by-hand"), Some("typed-by-hand")));
    for p in perms(Agent::Claude) { assert_eq!(set("Claude", "perm", json!(p.0)), 200); }
    assert_eq!(set("Claude", "perm", json!("everything")), 400);
    assert_eq!(set("Nobody", "model", json!("large")), 400);
    assert_eq!(set("Grok", "model", json!("large")), 400, "not in the team");
    // Without a chat, the same request sets what new chats start with.
    assert_eq!(post(&eng, "/api/agent/set", json!({"agent":"Claude","field":"model","value":"large"})).0, 200);
    let e = eng.lock().unwrap();
    assert_eq!(e.set.defaults.of(Agent::Claude).model, "large");
    assert_eq!(e.sessions[0].cfg.of(Agent::Claude).model, "typed-by-hand");
}

#[test]
fn team_and_chat_choices_are_checked() {
    let (eng, chat) = fixture();
    let set = |field: &str, value: Value| post(&eng, "/api/chat/set", json!({"chat":chat,"field":field,"value":value})).0;
    assert_eq!(set("target", json!([])), 400);
    assert_eq!(set("target", json!(["Grok"])), 400);
    assert_eq!(set("target", json!(["Claude"])), 200);
    assert_eq!(set("lead", json!(Agent::Codex.name())), 400);
    assert_eq!(set("flow", json!("Nonsense")), 400);
    assert_eq!(set("flow", json!("Plan")), 200);
    {
        let e = eng.lock().unwrap();
        assert_eq!(e.sessions[0].cfg.target.agents(), e.team(), "planning asks everyone");
    }
    assert_eq!(set("rounds", json!(13)), 400);
    assert_eq!(set("rounds", json!(4)), 200);
    assert_eq!(set("title", json!("  ")), 400);
    assert_eq!(set("title", json!("Renamed")), 200);
    assert_eq!(set("mode", json!("game")), 200);
    assert_eq!(set("archived", json!(true)), 200);
    assert_eq!(get(&eng, "/api/archived").1["chats"][0]["title"], "Renamed");
    assert_eq!(set("archived", json!(false)), 200);
    let now = get(&eng, &format!("/api/chat?chat={chat}")).1;
    assert_eq!((now["mode"].as_str(), now["rounds"].as_u64(), now["title"].as_str()), (Some("game"), Some(4), Some("Renamed")));
    assert_eq!(get(&eng, "/api/chat?chat=other").0, 400);
}

#[test]
fn chat_actions_reach_the_engine() {
    let (eng, chat) = fixture();
    let (mine, reply) = {
        let mut e = eng.lock().unwrap();
        let text = |t: &str| Body::Text { text: t.into(), to: None, files: vec![], peer: false };
        let mine = Item::new(Author::User, text("A question"));
        let mut reply = Item::new(Agent::Claude.author(), text(&"long ".repeat(3000)));
        reply.turn = 7;
        let ids = (mine.id.clone(), reply.id.clone());
        e.sessions[0].items = vec![mine, reply];
        e.sessions[0].checkpoints.push(Checkpoint { agent: Agent::Claude, turn: 7, pre: "a".into(), post: Some("b".into()), files: vec!["src/a.rs".into()], undone: false, cwd: String::new() });
        ids
    };
    let act = |body: Value| {
        let mut b = body;
        b["chat"] = chat.clone().into();
        post(&eng, "/api/chat/do", b)
    };
    let state = get(&eng, &format!("/api/state?chat={chat}")).1;
    assert_eq!(state["chat"]["items"][1]["cut"], true);
    assert_eq!((state["chat"]["undos"][0]["turn"].as_u64(), state["chat"]["items"][1]["turn"].as_u64()), (Some(7), Some(7)));
    assert_eq!(get(&eng, &format!("/api/text?chat={chat}&item={reply}")).1["text"].as_str().unwrap().trim().len(), 14_999);

    assert_eq!(act(json!({"do":"pin","item":reply,"value":true})).0, 200);
    assert_eq!(get(&eng, &format!("/api/chat?chat={chat}")).1["pins"][0]["id"], reply.as_str());
    assert_eq!(act(json!({"do":"pin","item":"gone","value":true})).0, 400);
    assert_eq!(act(json!({"do":"retry","item":mine,"to":"Claude"})).0, 400, "only a reply can be asked again");
    assert_eq!(act(json!({"do":"steer","agent":"Claude","text":"Stop"})).0, 400, "nobody is working");
    assert_eq!(act(json!({"do":"unschedule","n":0,"next":1})).0, 400);
    assert_eq!(act(json!({"do":"explode"})).0, 400);

    let job = json!({"do":"schedule","agent":"Claude","text":"Check the build","delay":30,"repeat":0});
    assert_eq!(act(job.clone()).0, 200);
    let mut bad = job;
    bad["delay"] = json!(0);
    assert_eq!(act(bad).0, 400);
    let next = get(&eng, &format!("/api/chat?chat={chat}")).1["schedules"][0]["next"].clone();
    assert_eq!(act(json!({"do":"unschedule","n":0,"next":0})).0, 400, "a stale list must not cancel another prompt");
    assert_eq!(act(json!({"do":"unschedule","n":0,"next":next})).0, 200);

    let fork = act(json!({"do":"fork","item":mine})).1["id"].as_str().unwrap().to_string();
    assert_ne!(fork, chat);
    eng.lock().unwrap().sessions.iter_mut().find(|s| s.id == chat).unwrap().run[Agent::Claude.i()].state = State::Working;
    assert_eq!(act(json!({"do":"delete"})).0, 400, "a working chat stays");
    assert_eq!(post(&eng, "/api/chat/do", json!({"chat":fork,"do":"delete"})).0, 200);
    let e = eng.lock().unwrap();
    assert!(e.idx(&fork).is_none() && e.idx(&chat).is_some());
}

#[test]
fn settings_change_safely_and_keep_secrets_on_the_pc() {
    let (eng, chat) = fixture();
    let set = |b: Value| post(&eng, "/api/settings/set", b).0;
    assert_eq!(set(json!({"field":"peer_limit","value":12})), 200);
    assert_eq!(set(json!({"field":"peer_limit","value":61})), 400);
    assert_eq!(set(json!({"field":"bot_hourly","value":201})), 400);
    assert_eq!(set(json!({"field":"strength","agent":"Claude","value":"Reviews"})), 200);
    assert_eq!(set(json!({"field":"strength","agent":"Claude","value":"x".repeat(401)})), 400);
    assert_eq!(set(json!({"field":"persona","agent":"Claude","value":"No such"})), 400);
    assert_eq!(set(json!({"field":"notify","value":"yes"})), 400);
    for field in ["remote_on", "remote_devices", "claude_path", "projects_root"] {
        assert_eq!(set(json!({"field":field,"value":true})), 400, "{field} stays on the PC");
    }
    // An invalid value leaves the switch as it was.
    eng.lock().unwrap().set.api_text_only.push(Agent::Anthropic);
    let link = |b: Value| post(&eng, "/api/connection", b).0;
    assert_eq!(link(json!({"agent":Agent::Anthropic.name(),"field":"tools","value":"?"})), 400);
    assert!(eng.lock().unwrap().set.api_text_only.contains(&Agent::Anthropic));
    assert_eq!(link(json!({"agent":Agent::Codex.name(),"field":"on","value":false})), 200);
    assert_eq!(link(json!({"agent":"Claude","field":"on","value":false})), 400, "someone has to be left");
    assert_eq!(eng.lock().unwrap().team(), vec![Agent::Claude]);

    let tools = get(&eng, "/api/tools").1;
    assert_eq!(tools["skills"][0]["rows"].as_array().unwrap().len(), 300);
    for path in ["settings", "connections", "tools", "usage", "commands", "state"] {
        let (code, v) = get(&eng, &format!("/api/{path}?chat={chat}"));
        assert_eq!(code, 200, "{path}");
        let text = v.to_string();
        assert!(!text.contains(KEY) && !text.contains("control-device") && !text.contains("Z:/none"), "{path}");
    }
}

/// `cargo test --features harness phone_fixture -- --ignored`, with TANDEM_PHONE_PORT set.
/// Sample data on this computer only, with no agents behind it. Stops after ten minutes.
#[test]
#[ignore = "Serves the phone page with sample data for a browser"]
fn phone_fixture() {
    let port: u16 = std::env::var("TANDEM_PHONE_PORT").expect("set TANDEM_PHONE_PORT").parse().unwrap();
    let (eng, _chat) = fixture();
    {
        let mut e = eng.lock().unwrap();
        for a in [Agent::Claude, Agent::Codex] {
            e.account[a.i()] = AccountInfo { plan: "Max".into(), subscription: true, signed_in: true, error: String::new() };
            e.limits[a.i()] = vec![LimitWindow { label: "Session".into(), used: 42., resets: util::now() + 7200 }, LimitWindow { label: "Weekly".into(), used: 91., resets: util::now() + 200_000 }];
        }
        let text = |t: &str| Body::Text { text: t.into(), to: None, files: vec![], peer: false };
        let s = &mut e.sessions[0];
        s.title = "Tidy the settings page".into();
        s.updated = util::now();
        s.cfg.target = Target::of(&[Agent::Claude]);
        s.run[Agent::Claude.i()].ctx = (62_000, 200_000);
        s.items.push(Item::new(Author::User, text("Can you tidy the settings page?")));
        let mut it = Item::new(Agent::Claude.author(), text("Done. I grouped the switches and removed two duplicates.\n\n- **Settings** now has four groups\n- Tests pass"));
        it.turn = 1;
        s.items.push(it);
        s.checkpoints.push(Checkpoint { agent: Agent::Claude, turn: 1, pre: "a".into(), post: Some("b".into()), files: vec!["src/settings.rs".into(), "src/ui.rs".into()], undone: false, cwd: String::new() });
        s.run[Agent::Codex.i()].state = State::Working;
        for t in ["Sort the import list", "An older idea"] {
            let id = e.create_talk();
            e.set_title(&id, t);
        }
        e.sessions.iter_mut().find(|s| s.title == "An older idea").unwrap().archived = true;
    }
    let l = TcpListener::bind(("127.0.0.1", port)).unwrap();
    l.set_nonblocking(true).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let flag = stop.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(600));
        flag.store(true, Ordering::Relaxed);
    });
    serve(l, eng, stop);
}
