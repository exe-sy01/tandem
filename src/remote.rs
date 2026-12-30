//! Control from a phone on the same network.
//!
//! Off until the user switches it on. A phone pairs once with a six-digit code shown in
//! Tandem and gets a long random key; every other request must carry that key. Only
//! addresses on the local network are answered.

use crate::engine::{Engine, Outgoing};
use crate::model::*;
use crate::util;
use serde_json::{Value, json};
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::io::{Read, Write};
use std::net::{IpAddr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[path = "remote_images.rs"]
mod images;
#[path = "remote_control.rs"]
mod control;

const APP: &str = include_str!("remote_app.html");
/// The settings and chat tools of the same page.
const CONTROL: &str = include_str!("remote_control.js");
/// A pairing code lasts this long.
const CODE_LIFE: Duration = Duration::from_secs(300);
const MAX_BODY: usize = 256 * 1024;

pub struct Pairing {
    pub code: String,
    pub made: Instant,
    tries: u32,
}

struct Server {
    port: u16,
    stop: Arc<AtomicBool>,
}

static SERVER: Mutex<Option<Server>> = Mutex::new(None);
static PAIR: Mutex<Option<Pairing>> = Mutex::new(None);
/// Why the server is not listening, when it should be.
static PROBLEM: Mutex<String> = Mutex::new(String::new());

/// Start or stop the server to match the settings. Cheap; called every frame.
pub fn sync(eng: &Arc<Mutex<Engine>>, on: bool, port: u16) {
    let mut s = SERVER.lock().unwrap();
    let running = s.as_ref().map(|x| x.port);
    if on && running == Some(port) {
        return;
    }
    if let Some(old) = s.take() {
        old.stop.store(true, Ordering::Relaxed);
    }
    if !on {
        PROBLEM.lock().unwrap().clear();
        *PAIR.lock().unwrap() = None;
        return;
    }
    let stop = Arc::new(AtomicBool::new(false));
    match TcpListener::bind(("0.0.0.0", port)) {
        Ok(l) => {
            PROBLEM.lock().unwrap().clear();
            let _ = l.set_nonblocking(true);
            let (eng, flag) = (eng.clone(), stop.clone());
            std::thread::spawn(move || serve(l, eng, flag));
        }
        Err(e) => *PROBLEM.lock().unwrap() = format!("Could not listen on port {port}: {e}"),
    }
    // Remembered even on failure, so a busy port is not retried sixty times a second.
    *s = Some(Server { port, stop });
}

pub fn problem() -> String {
    PROBLEM.lock().unwrap().clone()
}

/// A fresh code for pairing a phone, replacing any earlier one.
pub fn new_code() -> String {
    let n = u128::from_le_bytes(*uuid::Uuid::new_v4().as_bytes());
    let code = format!("{:06}", n % 1_000_000);
    *PAIR.lock().unwrap() = Some(Pairing { code: code.clone(), made: Instant::now(), tries: 0 });
    code
}

/// The code on show and the seconds it has left.
pub fn code() -> Option<(String, u64)> {
    let mut p = PAIR.lock().unwrap();
    match p.as_ref() {
        Some(x) if x.made.elapsed() < CODE_LIFE => Some((x.code.clone(), (CODE_LIFE - x.made.elapsed()).as_secs())),
        Some(_) => {
            *p = None;
            None
        }
        None => None,
    }
}

pub fn cancel_code() {
    *PAIR.lock().unwrap() = None;
}

/// This PC's address on the local network, as phones would reach it.
pub fn local_ip() -> Option<IpAddr> {
    // Connecting a UDP socket sends nothing; it only picks the outgoing interface.
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.168.255.255:9").or_else(|_| s.connect("10.255.255.255:9")).ok()?;
    let ip = s.local_addr().ok()?.ip();
    (!ip.is_unspecified()).then_some(ip)
}

/// Home and office networks, VPN meshes such as Tailscale, and this PC itself.
fn nearby(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let o = v.octets();
            v.is_private() || v.is_loopback() || v.is_link_local() || (o[0] == 100 && (64..128).contains(&o[1]))
        }
        IpAddr::V6(v) => {
            if let Some(v4) = v.to_ipv4_mapped() {
                return nearby(IpAddr::V4(v4));
            }
            let s = v.segments()[0];
            v.is_loopback() || (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80
        }
    }
}

fn serve(l: TcpListener, eng: Arc<Mutex<Engine>>, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::Relaxed) {
        match l.accept() {
            Ok((sock, peer)) => {
                if !nearby(peer.ip()) {
                    continue;
                }
                let eng = eng.clone();
                std::thread::spawn(move || {
                    let _ = sock.set_nonblocking(false);
                    let _ = sock.set_read_timeout(Some(Duration::from_secs(15)));
                    let _ = sock.set_write_timeout(Some(Duration::from_secs(15)));
                    handle(sock, peer, &eng);
                });
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => std::thread::sleep(Duration::from_millis(80)),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

struct Req {
    method: String,
    path: String,
    query: Vec<(String, String)>,
    auth: String,
    body: Vec<u8>,
}
impl Req {
    fn q(&self, k: &str) -> &str {
        self.query.iter().find(|(a, _)| a == k).map(|(_, v)| v.as_str()).unwrap_or("")
    }
}

fn paired(eng: &Arc<Mutex<Engine>>, auth: &str) -> bool {
    !auth.is_empty() && eng.lock().unwrap().set.remote_devices.iter().any(|d| same(&d.token, auth))
}

fn read_req(sock: &mut TcpStream, eng: &Arc<Mutex<Engine>>) -> Option<Req> {
    let mut buf = Vec::with_capacity(2048);
    let mut tmp = [0u8; 4096];
    let head_end = loop {
        let n = sock.read(&mut tmp).ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&tmp[..n]);
        if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break p;
        }
        if buf.len() > 16 * 1024 {
            return None;
        }
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?.to_string();
    let target = first.next()?.to_string();
    let (mut len, mut auth) = (0usize, String::new());
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { continue };
        let v = v.trim();
        if k.eq_ignore_ascii_case("content-length") {
            len = v.parse().ok()?;
        } else if k.eq_ignore_ascii_case("authorization") {
            auth = v.strip_prefix("Bearer ").unwrap_or("").trim().to_string();
        }
    }
    // Authenticate before accepting a large image payload. Keep the normal cap on every other route.
    if len > MAX_BODY {
        if method != "POST" || target != "/api/send" || len > 17 * 1024 * 1024 {
            json_reply(sock, "413 Payload Too Large", &json!({"error":"Message too large. Send fewer or smaller images."}));
            return None;
        }
        if !paired(eng, &auth) {
            json_reply(sock, "401 Unauthorized", &json!({"error":"pair"}));
            return None;
        }
    }
    let mut body = buf[head_end + 4..].to_vec();
    while body.len() < len {
        let n = sock.read(&mut tmp).ok()?;
        if n == 0 {
            return None;
        }
        body.extend_from_slice(&tmp[..n]);
    }
    body.truncate(len);
    let (path, qs) = target.split_once('?').unwrap_or((&target, ""));
    let query = qs.split('&').filter_map(|kv| kv.split_once('=')).map(|(k, v)| (decode(k), decode(v))).collect();
    Some(Req { method, path: path.to_string(), query, auth, body })
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut o = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => o.push(b' '),
            b'%' if i + 2 < b.len() => {
                match u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                    Ok(v) => {
                        o.push(v);
                        i += 2;
                    }
                    Err(_) => o.push(b'%'),
                }
            }
            c => o.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&o).to_string()
}

fn respond(sock: &mut TcpStream, status: &str, kind: &str, body: &[u8]) {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = sock.write_all(head.as_bytes());
    let _ = sock.write_all(body);
    let _ = sock.flush();
}

fn json_reply(sock: &mut TcpStream, status: &str, v: &Value) {
    respond(sock, status, "application/json; charset=utf-8", v.to_string().as_bytes());
}

fn same(a: &str, b: &str) -> bool {
    // Every byte is compared, so timing gives nothing away.
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

fn handle(mut sock: TcpStream, _peer: SocketAddr, eng: &Arc<Mutex<Engine>>) {
    let Some(r) = read_req(&mut sock, eng) else { return };
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => return respond(&mut sock, "200 OK", "text/html; charset=utf-8", APP.as_bytes()),
        ("GET", "/control.js") => return respond(&mut sock, "200 OK", "text/javascript; charset=utf-8", CONTROL.as_bytes()),
        ("GET", "/manifest.json") => {
            let m = json!({"name":"Tandem","short_name":"Tandem","display":"standalone","background_color":"#000000","theme_color":"#000000","start_url":"/","icons":[{"src":"/icon.png","sizes":"180x180","type":"image/png"}]});
            return respond(&mut sock, "200 OK", "application/manifest+json", m.to_string().as_bytes());
        }
        ("GET", "/fonts/inter.ttf") => return respond(&mut sock, "200 OK", "font/ttf", include_bytes!("../assets/fonts/Inter.ttf")),
        ("GET", "/fonts/commit.ttf") => return respond(&mut sock, "200 OK", "font/ttf", include_bytes!("../assets/fonts/CommitMono.ttf")),
        ("GET", "/icon.png") | ("GET", "/apple-touch-icon.png") => return respond(&mut sock, "200 OK", "image/png", &icon_png(180)),
        ("POST", "/api/pair") => return pair(&mut sock, &r, eng),
        _ => {}
    }
    if !r.path.starts_with("/api/") {
        return respond(&mut sock, "404 Not Found", "text/plain", b"Not found");
    }
    if !paired(eng, &r.auth) {
        return json_reply(&mut sock, "401 Unauthorized", &json!({"error":"pair"}));
    }
    let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let out = match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/api/state") => Ok(state(eng, r.q("v"), r.q("chat"), r.q("wait") == "1")),
        ("GET", "/api/media") => return serve_media(&mut sock,eng,&r),
        ("GET", "/api/image") => return serve_image(&mut sock, eng, &r),
        ("POST", "/api/send") => {
            // Validate and decode on the request thread, outside the desktop engine lock.
            images::save(&body["images"]).and_then(|files| {
                let result = act(eng, |e| send(e, &body, &files));
                if result.is_err() {
                    for path in &files { let _ = std::fs::remove_file(path); }
                }
                result
            })
        }
        ("POST", "/api/stop") => act(eng, |e| {
            e.stop(body["chat"].as_str().unwrap_or(""));
            Ok(json!({}))
        }),
        ("POST", "/api/session/decide") => act(eng, |e| {
            let i = e.idx(body["chat"].as_str().unwrap_or("")).ok_or("No such chat")?;
            let start = body["start"].as_bool().ok_or("Choose approve or dismiss")?;
            let id = e.decide_session(i, body["id"].as_str().unwrap_or(""), start)?;
            Ok(json!({"session":id}))
        }),
        ("POST", "/api/approve") => act(eng, |e| approve(e, &body)),
        ("POST", "/api/plan/answer") => act(eng, |e| {
            let i = e.idx(body["chat"].as_str().unwrap_or("")).ok_or("No such chat")?;
            e.plan_answer(i, body["id"].as_str().unwrap_or(""), body["answer"].as_str().unwrap_or(""));
            Ok(json!({}))
        }),
        ("POST", "/api/plan/approve") => act(eng, |e| {
            let i = e.idx(body["chat"].as_str().unwrap_or("")).ok_or("No such chat")?;
            if body["tasks"].as_bool() == Some(true) {
                e.approve_plan_tasks(i);
            } else {
                e.approve_plan(i, body["build"].as_bool().unwrap_or(true));
            }
            Ok(json!({}))
        }),
        ("POST", "/api/new") => act(eng, |e| {
            let cwd = body["cwd"].as_str().unwrap_or("");
            let id = if body["talk"].as_bool() == Some(true) || cwd.is_empty() {
                e.create_talk()
            } else {
                if !std::path::Path::new(cwd).is_dir() {
                    return Err("That project folder no longer exists".into());
                }
                e.create(cwd)
            };
            Ok(json!({"id":id}))
        }),
        _ => control::route(eng, &r, &body),
    };
    match out {
        Ok(v) => json_reply(&mut sock, "200 OK", &v),
        Err(m) => json_reply(&mut sock, "400 Bad Request", &json!({"error":m})),
    }
}

/// Change something, then let the window catch up.
fn act(eng: &Arc<Mutex<Engine>>, f: impl FnOnce(&mut Engine) -> Result<Value, String>) -> Result<Value, String> {
    let mut e = eng.lock().unwrap();
    let r = f(&mut e);
    e.flush(true);
    let wake = e.wake.clone();
    drop(e);
    wake();
    r
}

fn pair(sock: &mut TcpStream, r: &Req, eng: &Arc<Mutex<Engine>>) {
    let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let given = body["code"].as_str().unwrap_or("").trim().to_string();
    let name = util::one_line(body["name"].as_str().unwrap_or("Phone"), 40);
    let ok = {
        let mut p = PAIR.lock().unwrap();
        match p.as_mut() {
            Some(x) if x.made.elapsed() < CODE_LIFE => {
                if same(&x.code, &given) {
                    *p = None;
                    true
                } else {
                    x.tries += 1;
                    // Guessing is cut short; the user can show a new code.
                    if x.tries >= 5 {
                        *p = None;
                    }
                    false
                }
            }
            _ => false,
        }
    };
    if !ok {
        std::thread::sleep(Duration::from_millis(600));
        return json_reply(sock, "403 Forbidden", &json!({"error":"That code is wrong or has expired. Show a new one in Tandem: Settings, Phone."}));
    }
    let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
    let mut e = eng.lock().unwrap();
    let name = if name.is_empty() { "Phone".to_string() } else { name };
    e.set.remote_devices.push(crate::settings::RemoteDevice { name: name.clone(), token: token.clone(), added: util::now() });
    e.set.save();
    e.toast(format!("{name} can now control Tandem"), false);
    let wake = e.wake.clone();
    drop(e);
    wake();
    json_reply(sock, "200 OK", &json!({"token":token}));
}

/// Changes whenever anything a phone shows changes.
fn stamp(e: &Engine, chat: &str) -> u64 {
    let mut h = DefaultHasher::new();
    e.sessions.iter().filter(|s| s.archived).count().hash(&mut h);
    e.team().len().hash(&mut h);
    for s in e.sessions.iter().filter(|s| !s.archived) {
        s.id.hash(&mut h);
        s.title.hash(&mut h);
        s.updated.hash(&mut h);
        s.unread.hash(&mut h);
        s.pinned.hash(&mut h);
        s.items.len().hash(&mut h);
        s.approvals.len().hash(&mut h);
        for p in &s.work.session_proposals { p.id.hash(&mut h); }
        for a in Agent::ALL {
            s.busy(a).hash(&mut h);
        }
        if let Some(f) = &s.flow {
            f.plan.questions.iter().filter(|q| q.answer.is_none()).count().hash(&mut h);
            f.plan.draft.len().hash(&mut h);
        }
        if s.id == chat {
            for it in s.items.iter().rev().take(12) {
                it.rev.hash(&mut h);
                it.live.hash(&mut h);
            }
            s.cfg.target.0.hash(&mut h);
            for p in s.work.queue.iter().chain(&s.work.interrupted) { p.id.hash(&mut h); }
            s.work.interrupted.len().hash(&mut h);
            for t in &s.work.tasks { t.state.label().hash(&mut h); }
            s.cfg.flow.label().hash(&mut h);
            (s.cfg.talk, s.cfg.game_development, s.cfg.separate).hash(&mut h);
            s.cfg.pinned.hash(&mut h);
            for c in &s.checkpoints { (c.undone, c.post.is_some()).hash(&mut h); }
            for a in e.team() {
                let cfg = s.cfg.of(a);
                cfg.model.hash(&mut h);
                cfg.effort.hash(&mut h);
                cfg.perm.hash(&mut h);
                s.run[a.i()].model_live.hash(&mut h);
                s.run[a.i()].ctx.hash(&mut h);
                s.run[a.i()].perm_live.hash(&mut h);
                for skill in &cfg.active_skills { skill.name.hash(&mut h); }
            }
        }
    }
    h.finish()
}

fn state(eng: &Arc<Mutex<Engine>>, v: &str, chat: &str, wait: bool) -> Value {
    let until = Instant::now() + Duration::from_secs(25);
    loop {
        {
            let mut e = eng.lock().unwrap();
            let now = stamp(&e, chat);
            if !wait || v != now.to_string() || Instant::now() >= until {
                if !chat.is_empty() {
                    e.open_chat(chat);
                }
                return json!({"v": now.to_string(), "chats": chats(&e), "chat": detail(&e, chat), "projects": projects(&e), "archived": e.sessions.iter().filter(|s| s.archived).count()});
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn waiting(s: &crate::engine::Session) -> bool {
    !s.work.session_proposals.is_empty() || !s.approvals.is_empty() || s.flow.as_ref().is_some_and(|f| f.kind == Flow::Plan && (f.plan.questions.iter().any(|q| q.answer.is_none()) || !f.plan.draft.is_empty()))
}

fn chats(e: &Engine) -> Value {
    let mut l: Vec<&crate::engine::Session> = e.sessions.iter().filter(|s| !s.archived).collect();
    l.sort_by_key(|s| std::cmp::Reverse((s.pinned, s.updated)));
    Value::Array(
        l.iter()
            .take(200)
            .map(|s| {
                json!({"id":s.id,"title":s.title,"project":if s.cfg.talk { "Talk".into() } else { util::base_name(&s.cwd) },
                "updated":s.updated,"busy":s.any_busy(),"unread":s.unread,"waiting":waiting(s),"pinned":s.pinned,"preview":util::one_line(&s.preview, 120)})
            })
            .collect(),
    )
}

fn projects(e: &Engine) -> Value {
    let mut seen = vec![];
    for s in &e.sessions {
        if !s.cfg.talk && !s.archived && !seen.contains(&s.cwd) && std::path::Path::new(&s.cwd).is_dir() {
            seen.push(s.cwd.clone());
        }
    }
    Value::Array(seen.into_iter().take(30).map(|c| json!({"cwd":c,"name":util::base_name(&c)})).collect())
}

fn who(a: Author) -> String {
    match a {
        Author::User => "You".into(),
        Author::System => "Tandem".into(),
        other => other.agent().map(|x| x.name().to_string()).unwrap_or_default(),
    }
}

fn item(it: &Item, cwd: &str) -> Option<Value> {
    let base = |kind: &str| json!({"id":it.id,"who":who(it.author),"kind":kind,"ts":it.ts,"live":it.live});
    let mut v = match &it.body {
        Body::Text { text, files, peer, to } => {
            let mut v = base("text");
            v["text"] = util::clip(text, 8000).into();
            // The page fetches the rest before copying or editing it.
            v["cut"] = (text.chars().count() > 8000).into();
            let mut pictures = vec![];
            let mut other = vec![];
            for (n, path) in files.iter().enumerate() {
                if it.author == Author::User && images::attachment_name(path) {
                    pictures.push(n);
                } else if it.author.agent().is_some() && let Some(mime)=crate::media::managed(path) {
                    v["media"]=json!({"index":n,"video":mime.starts_with("video/")});
                } else { other.push(util::base_name(path)); }
            }
            v["images"] = pictures.into();
            v["files"] = other.into();
            v["peer"] = (*peer).into();
            if let Some(t) = to {
                v["to"] = t.label().into();
            }
            v
        }
        Body::Thinking { .. } => return None,
        Body::Tool { title, name, state, diffs, .. } => {
            let mut v = base("tool");
            v["title"] = util::one_line(if title.is_empty() { name } else { title }, 140).into();
            v["state"] = match state {
                ToolState::Running => "running",
                ToolState::Done => "done",
                ToolState::Failed => "failed",
            }
            .into();
            v["diffs"] = diffs
                .iter()
                .map(|d| {
                    let (a, r) = d.counts();
                    json!({"path":util::rel(&d.path, cwd),"add":a,"del":r})
                })
                .collect::<Vec<_>>()
                .into();
            v
        }
        Body::Notice { text, error } => {
            let mut v = base("notice");
            v["text"] = util::clip(text, 2000).into();
            v["error"] = (*error).into();
            v
        }
        Body::Artifact { title, kind, .. } => {
            let mut v = base("artifact");
            v["title"] = title.clone().into();
            v["text"] = kind.clone().into();
            if matches!(kind.as_str(), "png" | "jpeg") { v["images"] = json!([0]); }
            v
        }
    };
    v["model"] = it.model.clone().into();
    v["turn"] = it.turn.into();
    if !it.used_skills.is_empty() { v["skills"] = json!(it.used_skills); }
    Some(v)
}

fn approval_key(p: &Approval) -> String {
    format!("{:?}:{}", p.agent, p.req)
}

fn detail(e: &Engine, id: &str) -> Value {
    let Some(i) = e.idx(id) else { return Value::Null };
    let s = &e.sessions[i];
    let team = e.team();
    let items: Vec<Value> = s.items.iter().rev().filter_map(|it| item(it, &s.cwd)).take(160).collect::<Vec<_>>().into_iter().rev().collect();
    let approvals: Vec<Value> = s
        .approvals
        .iter()
        .map(|p| {
            json!({"key":approval_key(p),"agent":p.agent.name(),"title":p.title,"detail":util::clip(&p.detail, 3000),
            "questions":p.questions.iter().map(|q| json!({"id":q.id,"text":q.text,"multi":q.multi,"options":q.options.iter().map(|o| json!({"label":o.0,"hint":o.1})).collect::<Vec<_>>()})).collect::<Vec<_>>()})
        })
        .collect();
    let plan = s.flow.as_ref().filter(|f| f.kind == Flow::Plan).map(|f| {
        json!({"questions":f.plan.questions.iter().map(|q| json!({"id":q.id,"agent":q.agent.name(),"question":q.question,"options":q.options,"answer":q.answer})).collect::<Vec<_>>(),
        "tasks":f.plan.tasks.len(),"draft":util::clip(&f.plan.draft, 20000),"writer":f.expect.name()})
    });
    let agents: Vec<Value> = team
        .iter()
        .map(|&a| {
            let cfg = s.cfg.of(a);
            let run = &s.run[a.i()];
            let id = if s.busy(a) && !run.model_live.is_empty() { &run.model_live } else { &cfg.model };
            let model = if id.is_empty() { crate::ui::chat::default_label(e, a) } else { model_name(&e.models[a.i()], id) };
            let (access, _, _) = crate::ui::chat::permission_display(s, a, &e.set);
            json!({"name":a.name(),"on":s.cfg.target.includes(a),"busy":s.busy(a),"perm":cfg.perm,
                "access":access,"model":model,"effort":cfg.effort,"context":run.ctx,
                "skills":cfg.active_skills.iter().map(|s| &s.name).collect::<Vec<_>>()})
        })
        .collect();
    json!({"id":s.id,"title":s.title,"project":if s.cfg.talk { "Talk".into() } else { util::base_name(&s.cwd) },"flow":s.cfg.flow.label(),
        "game":s.cfg.game_development && !s.cfg.talk,
        "projectChat":!s.cfg.talk && !util::is_talk_dir(&s.cwd),"separate":s.cfg.separate,
        "proposals":s.work.session_proposals.iter().map(|p| json!({"id":p.id,"agent":p.agent.name(),"title":p.title,"task":p.task,
            "access":perm_label(p.agent,&s.cfg.of(p.agent).perm)})).collect::<Vec<_>>(),
        "linked":e.linked_chats(i).map(|(c,parent)|json!({"id":c.id,"title":c.title,"parent":parent,"busy":c.any_busy()})).collect::<Vec<_>>(),
        "agents":agents,"busy":s.any_busy(),"queued":s.work.queue.len(),"work":control::work(s),"undos":control::undos(s),"pins":s.cfg.pinned,"items":items,"approvals":approvals,"plan":plan,"more":s.items.len() > 160})
}

// Only resolve images already attached to an item in this chat. Never take a file path
// from a phone or open arbitrary project files referenced in conversation text.
fn image_path(it: &Item, index: usize) -> Option<std::path::PathBuf> {
    match &it.body {
        Body::Artifact { id, kind, .. } if index == 0 && matches!(kind.as_str(), "png" | "jpeg")
            && id.len() == 32 && id.bytes().all(|c| c.is_ascii_hexdigit()) => {
                let ext = crate::project::Artifact::extension(kind)?;
                Some(util::data_dir().join("artifacts").join(format!("{id}.{ext}")))
            }
        Body::Text { files, .. } if it.author == Author::User => {
            let path = files.get(index)?;
            images::attachment_path(path).then(|| path.into())
        }
        _ => None,
    }
}

fn serve_media(sock:&mut TcpStream,eng:&Arc<Mutex<Engine>>,req:&Req) {
    let missing=|sock:&mut TcpStream|respond(sock,"404 Not Found","text/plain",b"Media unavailable");
    let path=(|| {
        let e=eng.lock().unwrap();
        let s=e.sessions.iter().find(|s|s.id==req.q("chat") && s.cfg.game_development && !s.cfg.talk)?;
        let it=s.items.iter().find(|it|it.id==req.q("item") && it.author.agent().is_some())?;
        let Body::Text{files,..}=&it.body else{return None};
        files.get(req.q("n").parse::<usize>().ok()?).cloned()
    })();
    let Some(path)=path else{return missing(sock)};
    let Some(mime)=crate::media::managed(&path) else{return missing(sock)};
    let Some(file)=crate::attachments::safe_open(std::path::Path::new(&path)) else{return missing(sock)};
    let Ok(size)=file.metadata().map(|m|m.len()) else{return missing(sock)};
    if size>crate::media::LIMIT{return missing(sock)}
    if write!(sock,"HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {size}\r\nCache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n").is_ok() {
        let _=std::io::copy(&mut file.take(size),sock);
    }
}

fn serve_image(sock: &mut TcpStream, eng: &Arc<Mutex<Engine>>, req: &Req) {
    let missing = |sock: &mut TcpStream| respond(sock, "404 Not Found", "text/plain", b"Image unavailable");
    let Ok(index) = req.q("n").parse::<usize>() else { return missing(sock) };
    let item = {
        let e = eng.lock().unwrap();
        e.sessions.iter().find(|s| s.id == req.q("chat"))
            .and_then(|s| s.items.iter().find(|it| it.id == req.q("item"))).cloned()
    };
    let Some(path) = item.as_ref().and_then(|it| image_path(it, index)) else { return missing(sock) };
    let Some(file) = crate::attachments::safe_open(&path) else { return missing(sock) };
    let mut bytes = vec![];
    let limit = 24 * 1024 * 1024;
    if file.take(limit + 1).read_to_end(&mut bytes).is_err() || bytes.len() as u64 > limit { return missing(sock); }
    let Ok(kind @ (image::ImageFormat::Png | image::ImageFormat::Jpeg)) = image::guess_format(&bytes) else { return missing(sock) };
    if req.q("preview") == "1" && bytes.len() > 256 * 1024 {
        let mut reader = image::ImageReader::with_format(std::io::Cursor::new(&bytes), kind);
        let mut limits = image::Limits::default();
        limits.max_alloc = Some(192 * 1024 * 1024);
        reader.limits(limits);
        if let Ok(img) = reader.decode() {
            let mut preview = vec![];
            let small = img.thumbnail(960, 960).into_rgb8();
            if image::codecs::jpeg::JpegEncoder::new_with_quality(&mut preview, 88).encode_image(&small).is_ok() {
                return respond(sock, "200 OK", "image/jpeg", &preview);
            }
        }
    }
    respond(sock, "200 OK", kind.to_mime_type(), &bytes);
}

fn send(e: &mut Engine, b: &Value, files: &[String]) -> Result<Value, String> {
    let id = b["chat"].as_str().unwrap_or("").to_string();
    let text = b["text"].as_str().unwrap_or("").trim().to_string();
    if text.is_empty() && files.is_empty() { return Err("Write a message or attach an image first".into()); }
    let text = if text.is_empty() { "See the attached files.".to_owned() } else { text };
    if text.len() > 100_000 {
        return Err("That message is too long".into());
    }
    let i = e.idx(&id).ok_or("No such chat")?;
    let team = e.team();
    let target = if let Some(l) = b["agents"].as_array() {
        let pick: Vec<Agent> = l.iter().filter_map(Value::as_str).filter_map(Agent::named).filter(|a| team.contains(a)).collect();
        if pick.is_empty() {
            return Err("Pick at least one agent".into());
        }
        Target::of(&pick)
    } else { e.sessions[i].cfg.target };
    if b["new_session"] == true {
        let session = e.send_separately(i,Outgoing {text,files:files.to_vec(),target})?;
        return Ok(json!({"session":session}));
    }
    e.sessions[i].cfg.target=target;
    e.mark(&id);
    if target.agents().is_empty() { return Err("Pick at least one agent".into()); }
    e.send(&id, Outgoing { text, files: files.to_vec(), target });
    Ok(json!({}))
}

fn approve(e: &mut Engine, b: &Value) -> Result<Value, String> {
    let id = b["chat"].as_str().unwrap_or("");
    let i = e.idx(id).ok_or("No such chat")?;
    let key = b["key"].as_str().unwrap_or("");
    let n = e.sessions[i].approvals.iter().position(|p| approval_key(p) == key).ok_or("That request was already answered")?;
    let d = match b["decision"].as_str().unwrap_or("") {
        "allow" => Decision::Allow,
        "session" => Decision::AllowSession,
        "deny" => Decision::Deny,
        "answers" => {
            let mut qs = e.sessions[i].approvals[n].questions.clone();
            let given = b["answers"].as_array().cloned().unwrap_or_default();
            for (q, a) in qs.iter_mut().zip(given.iter()) {
                q.picked = a["picked"].as_array().into_iter().flatten().filter_map(Value::as_u64).map(|x| x as usize).filter(|x| *x < q.options.len()).collect();
                q.other = util::clip(a["other"].as_str().unwrap_or(""), 4000);
            }
            Decision::Answers(qs)
        }
        _ => return Err("Unknown decision".into()),
    };
    e.decide(id, n, d);
    Ok(json!({}))
}

/// Leave room for the rounded corners of home screen icons.
fn icon_png(n: u32) -> Vec<u8> {
    let mark = crate::ui::widgets::brand_pixels((n * 3 / 4).max(1));
    let bg = crate::ui::theme::BACKGROUND.to_array();
    let mut img = image::RgbaImage::from_pixel(n, n, image::Rgba(bg));
    let offset = i64::from(n / 8);
    image::imageops::overlay(&mut img, &mark, offset, offset);
    let mut out = std::io::Cursor::new(vec![]);
    let _ = img.write_to(&mut out, image::ImageFormat::Png);
    out.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn game_media_reaches_only_the_paired_chat() {
        use crate::engine::State;
        use crate::hub::HubReq;
        let (mut e, rx, chat) = crate::engine::tests::engine();
        e.set.remote_devices.push(crate::settings::RemoteDevice { name:"Fixture".into(), token:"media-device".into(), added:0 });
        let agent=Agent::Claude;
        e.sessions[0].run[agent.i()].state=State::Working;
        let path=std::path::Path::new(&e.sessions[0].cwd).join("sound.wav");
        let sample=b"RIFF\x24\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x40\x1f\x00\x00\x01\x00\x08\x00data\x00\x00\x00\x00";
        std::fs::write(&path,sample).unwrap();
        let share=|e:&mut Engine| {
            let (reply,result)=std::sync::mpsc::channel();
            e.handle(Msg::Hub(HubReq{session:chat.clone(),agent,reply,tool:"send_media".into(),
                args:json!({"title":"Sound effect","path":"sound.wav"})}));
            result
        };
        assert!(share(&mut e).try_recv().unwrap()["error"].is_string());
        e.sessions[0].cfg.game_development=true;
        let result=share(&mut e);
        e.handle(rx.recv_timeout(Duration::from_secs(5)).unwrap());
        assert_eq!(result.try_recv().unwrap()["structured"]["shared"],true);
        std::fs::remove_file(path).unwrap();
        let state=detail(&e,&chat);
        let clip=&state["items"][0];
        assert_eq!(clip["media"]["video"],false);
        assert!(!state.to_string().contains("media-"));
        let Body::Text{files,..}=&e.sessions[0].items[0].body else {panic!()};
        let copy=files[0].clone();
        let eng=Arc::new(Mutex::new(e));
        let fetch=|session:&str,token:&str|{
            let listener=TcpListener::bind("127.0.0.1:0").unwrap();
            let mut client=TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let (socket,addr)=listener.accept().unwrap();
            let item=clip["id"].as_str().unwrap();
            write!(client,"GET /api/media?chat={session}&item={item}&n=0 HTTP/1.1\r\nAuthorization: Bearer {token}\r\n\r\n").unwrap();
            handle(socket,addr,&eng);
            let mut reply=vec![];
            client.read_to_end(&mut reply).unwrap();
            reply
        };
        assert!(fetch(&chat,"bad").starts_with(b"HTTP/1.1 401"));
        assert!(fetch("other","media-device").starts_with(b"HTTP/1.1 404"));
        assert!(fetch(&chat,"media-device").ends_with(sample));
        eng.lock().unwrap().sessions[0].cfg.game_development=false;
        assert!(fetch(&chat,"media-device").starts_with(b"HTTP/1.1 404"));
        std::fs::remove_file(copy).unwrap();
    }

    #[test]
    fn paired_phone_upload_and_screenshot_round_trip() {
        use base64::{Engine as _, engine::general_purpose::STANDARD};
        use std::net::Shutdown;
        let (mut e, _rx, chat) = crate::engine::tests::engine();
        e.set.remote_devices.push(crate::settings::RemoteDevice { name: "Fixture".into(), token: "test-device".into(), added: 0 });
        let agent = Agent::Claude;
        // Keep the model occupied so the uploaded request stays in the durable queue.
        e.sessions[0].run[agent.i()].state = crate::engine::State::Working;
        let eng = Arc::new(Mutex::new(e));
        let request = |path: &str, token: &str, payload: &str| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let mut client = TcpStream::connect(listener.local_addr().unwrap()).unwrap();
            let (socket, addr) = listener.accept().unwrap();
            let engine = eng.clone();
            let handler = std::thread::spawn(move || handle(socket, addr, &engine));
            let method = if payload.is_empty() { "GET" } else { "POST" };
            write!(client, "{method} {path} HTTP/1.1\r\nAuthorization: Bearer {token}\r\nContent-Length: {}\r\n\r\n{payload}", payload.len()).unwrap();
            client.shutdown(Shutdown::Write).unwrap();
            let mut reply = Vec::new();
            client.read_to_end(&mut reply).unwrap();
            handler.join().unwrap();
            reply
        };
        let mut png = std::io::Cursor::new(vec![]);
        image::RgbImage::from_fn(640, 480, |x,y| image::Rgb([(x*y) as u8, (x^y) as u8, (x+y) as u8]))
            .write_to(&mut png, image::ImageFormat::Png).unwrap();
        let png = png.into_inner();
        let payload = json!({"chat":chat,"agents":[agent.name()],"images":[STANDARD.encode(&png)]}).to_string();
        assert!(payload.len() > MAX_BODY);
        let received = request("/api/send", "test-device", &payload);
        assert!(received.starts_with(b"HTTP/1.1 200"), "{}", String::from_utf8_lossy(&received));
        let (files, item, artifact, picture) = {
            let mut e = eng.lock().unwrap();
            let out = e.sessions[0].work.queue.front().unwrap().outgoing.clone();
            assert_eq!(out.target, agent.target());
            let blocks = crate::attachments::blocks(&out.files, crate::attachments::Format::Anthropic).unwrap();
            assert_eq!(blocks[0]["source"]["data"], STANDARD.encode(&png));
            let user = Item::new(Author::User, Body::Text { text: out.text, to:Some(out.target), files:out.files.clone(), peer:false });
            let item = user.id.clone();
            e.sessions[0].push(user);
            e.publish_screenshot(0, agent, "Rendered view", &png).unwrap();
            let view = detail(&e, &chat);
            assert_eq!(view["items"][0]["images"], json!([0]));
            assert_eq!(view["items"][1]["images"], json!([0]));
            assert!(!view.to_string().contains("phone-"));
            (out.files, item, e.sessions[0].work.artifacts[0].path(), e.sessions[0].items[1].id.clone())
        };
        for id in [item, picture] {
            let route = format!("/api/image?chat={chat}&item={id}&n=0");
            assert!(request(&route, "unpaired", "").starts_with(b"HTTP/1.1 401"));
            assert!(request(&route.replace(&format!("chat={chat}"), "chat=other"), "test-device", "").starts_with(b"HTTP/1.1 404"));
            assert!(request(&route.replace("n=0", "n=1"), "test-device", "").starts_with(b"HTTP/1.1 404"));
            assert!(request(&route, "test-device", "").ends_with(&png));
            let preview = request(&format!("{route}&preview=1"), "test-device", "");
            assert!(preview.starts_with(b"HTTP/1.1 200"));
        }
        std::fs::remove_file(&files[0]).unwrap();
        std::fs::remove_file(artifact).unwrap();
    }

    #[test]
    fn only_the_local_network_is_answered() {
        for ok in ["192.168.1.4", "10.0.0.2", "172.16.5.5", "127.0.0.1", "100.101.1.1", "fe80::1", "fd00::5", "::ffff:192.168.1.9"] {
            assert!(nearby(ok.parse().unwrap()), "{ok}");
        }
        for bad in ["8.8.8.8", "100.200.1.1", "2001:4860::1", "::ffff:1.1.1.1"] {
            assert!(!nearby(bad.parse().unwrap()), "{bad}");
        }
    }
    #[test]
    fn query_strings_are_decoded() {
        assert_eq!(decode("a%20b+c%2F"), "a b c/");
        assert_eq!(decode("%zz%"), "%zz%");
    }
    #[test]
    fn codes_are_six_digits() {
        let c = new_code();
        assert_eq!(c.len(), 6);
        assert!(c.chars().all(|x| x.is_ascii_digit()));
        assert_eq!(code().unwrap().0, c);
        cancel_code();
        assert!(code().is_none());
    }
    #[test]
    fn icon_is_a_png() {
        assert!(icon_png(32).starts_with(&[0x89, b'P', b'N', b'G']));
    }
}
