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

const APP: &str = include_str!("remote_app.html");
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

fn read_req(sock: &mut TcpStream) -> Option<Req> {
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
    if len > MAX_BODY {
        return None;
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
    let Some(r) = read_req(&mut sock) else { return };
    match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/") | ("GET", "/index.html") => return respond(&mut sock, "200 OK", "text/html; charset=utf-8", APP.as_bytes()),
        ("GET", "/manifest.json") => {
            let m = json!({"name":"Tandem","short_name":"Tandem","display":"standalone","background_color":"#151515","theme_color":"#151515","start_url":"/","icons":[{"src":"/icon.png","sizes":"180x180","type":"image/png"}]});
            return respond(&mut sock, "200 OK", "application/manifest+json", m.to_string().as_bytes());
        }
        ("GET", "/icon.png") | ("GET", "/apple-touch-icon.png") => return respond(&mut sock, "200 OK", "image/png", &icon_png(180)),
        ("POST", "/api/pair") => return pair(&mut sock, &r, eng),
        _ => {}
    }
    if !r.path.starts_with("/api/") {
        return respond(&mut sock, "404 Not Found", "text/plain", b"Not found");
    }
    let device = {
        let e = eng.lock().unwrap();
        e.set.remote_devices.iter().find(|d| !r.auth.is_empty() && same(&d.token, &r.auth)).map(|d| d.name.clone())
    };
    if device.is_none() {
        return json_reply(&mut sock, "401 Unauthorized", &json!({"error":"pair"}));
    }
    let body: Value = serde_json::from_slice(&r.body).unwrap_or(Value::Null);
    let out = match (r.method.as_str(), r.path.as_str()) {
        ("GET", "/api/state") => Ok(state(eng, r.q("v"), r.q("chat"), r.q("wait") == "1")),
        ("POST", "/api/send") => act(eng, |e| send(e, &body)),
        ("POST", "/api/stop") => act(eng, |e| {
            e.stop(body["chat"].as_str().unwrap_or(""));
            Ok(json!({}))
        }),
        ("POST", "/api/approve") => act(eng, |e| approve(e, &body)),
        ("POST", "/api/plan/answer") => act(eng, |e| {
            let i = e.idx(body["chat"].as_str().unwrap_or("")).ok_or("No such chat")?;
            e.plan_answer(i, body["id"].as_str().unwrap_or(""), body["answer"].as_str().unwrap_or(""));
            Ok(json!({}))
        }),
        ("POST", "/api/plan/approve") => act(eng, |e| {
            let i = e.idx(body["chat"].as_str().unwrap_or("")).ok_or("No such chat")?;
            e.approve_plan(i, body["build"].as_bool().unwrap_or(true));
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
        _ => Err("Unknown request".to_string()),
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
    for s in e.sessions.iter().filter(|s| !s.archived) {
        s.id.hash(&mut h);
        s.title.hash(&mut h);
        s.updated.hash(&mut h);
        s.unread.hash(&mut h);
        s.items.len().hash(&mut h);
        s.approvals.len().hash(&mut h);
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
                    e.load(chat);
                }
                return json!({"v": now.to_string(), "chats": chats(&e), "chat": detail(&e, chat), "projects": projects(&e)});
            }
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

fn waiting(s: &crate::engine::Session) -> bool {
    !s.approvals.is_empty() || s.flow.as_ref().is_some_and(|f| f.kind == Flow::Plan && (f.plan.questions.iter().any(|q| q.answer.is_none()) || !f.plan.draft.is_empty()))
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
            v["files"] = files.iter().map(|f| util::base_name(f)).collect::<Vec<_>>().into();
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
            v
        }
    };
    v["model"] = it.model.clone().into();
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
        "draft":util::clip(&f.plan.draft, 20000),"writer":f.expect.name()})
    });
    let agents: Vec<Value> = team
        .iter()
        .map(|a| json!({"name":a.name(),"on":s.cfg.target.includes(*a),"busy":s.busy(*a),"perm":s.cfg.of(*a).perm}))
        .collect();
    json!({"id":s.id,"title":s.title,"project":if s.cfg.talk { "Talk".into() } else { util::base_name(&s.cwd) },"flow":s.cfg.flow.label(),
        "agents":agents,"busy":s.any_busy(),"queued":s.work.queue.len(),"items":items,"approvals":approvals,"plan":plan,"more":s.items.len() > 160})
}

fn send(e: &mut Engine, b: &Value) -> Result<Value, String> {
    let id = b["chat"].as_str().unwrap_or("").to_string();
    let text = b["text"].as_str().unwrap_or("").trim().to_string();
    if text.is_empty() {
        return Err("Write a message first".into());
    }
    if text.len() > 100_000 {
        return Err("That message is too long".into());
    }
    let i = e.idx(&id).ok_or("No such chat")?;
    let team = e.team();
    if let Some(l) = b["agents"].as_array() {
        let pick: Vec<Agent> = l.iter().filter_map(Value::as_str).filter_map(Agent::named).filter(|a| team.contains(a)).collect();
        if pick.is_empty() {
            return Err("Pick at least one agent".into());
        }
        let s = &mut e.sessions[i];
        s.cfg.target = Target::of(&pick);
        e.mark(&id);
    }
    let target = e.sessions[i].cfg.target;
    e.send(&id, Outgoing { text, files: vec![], target });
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

/// Tandem's two discs, at any size.
fn icon_png(n: u32) -> Vec<u8> {
    // A margin all round, as home screens round the corners off.
    let k = 84.0 / n as f32;
    let mut img = image::RgbaImage::new(n, n);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let (fx, fy) = (x as f32 * k - 10.0, y as f32 * k - 10.0);
        let d = |cx: f32| ((fx - cx).powi(2) + (fy - 32.0).powi(2)).sqrt();
        let a = |r: f32| ((21.0 - r) / k + 0.5).clamp(0.0, 1.0);
        let (l, r) = (a(d(22.0)), a(d(42.0)));
        let m = r * 0.9;
        let mix = |p: f32, q: f32| p * (1.0 - m) + q * m;
        let (cr, cg, cb) = if l > 0.0 { (mix(211.0, 23.0), mix(112.0, 159.0), mix(63.0, 168.0)) } else { (23.0, 159.0, 168.0) };
        let cov = l.max(r);
        // Opaque, on Tandem's dark background, as home screens expect.
        let bg = 21.0;
        let o = |c: f32| (c * cov + bg * (1.0 - cov)) as u8;
        *p = image::Rgba([o(cr), o(cg), o(cb), 255]);
    }
    let mut out = std::io::Cursor::new(vec![]);
    let _ = img.write_to(&mut out, image::ImageFormat::Png);
    out.into_inner()
}

#[cfg(test)]
mod tests {
    use super::*;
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
