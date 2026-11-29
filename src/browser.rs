//! Built-in browser: the installed Chrome running headless with its own profile, painted into
//! the app as live frames over the DevTools protocol. No webview is embedded.
use base64::Engine;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

pub enum Cmd {
    Open(String),
    Back,
    Forward,
    Reload,
    Resize(u32, u32, f32),
    Visible(bool),
    Mouse { kind: &'static str, x: f32, y: f32, button: &'static str, clicks: u32, mods: u32 },
    Wheel { x: f32, y: f32, dx: f32, dy: f32 },
    Text(String),
    Key { down: bool, key: String, code: String, vk: u32, mods: u32 },
    NewTab(String),
    SelectTab(String),
    CloseTab(String),
    Tool(String, Value, Sender<Value>),
}

#[derive(Default)]
pub struct View {
    pub url: String,
    pub title: String,
    pub loading: bool,
    pub frame: Option<(usize, usize, Vec<u8>)>,
    pub frame_no: u64,
    pub error: String,
    pub running: bool,
    pub tabs: Vec<(String, String)>,
    pub tab: String,
}

pub struct Browser {
    pub view: Arc<Mutex<View>>,
    tx: Sender<Cmd>,
}
impl Browser {
    pub fn start(chrome: PathBuf, home: String, wake: impl Fn() + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let view: Arc<Mutex<View>> = Default::default();
        let v2 = view.clone();
        std::thread::spawn(move || {
            let r = Worker::launch(chrome, v2.clone()).and_then(|mut w| w.run(rx, home, &wake));
            let mut v = v2.lock().unwrap();
            v.running = false;
            v.error = r.err().unwrap_or_else(|| "The browser closed.".into());
            drop(v);
            wake();
        });
        Self { view, tx }
    }
    pub fn send(&self, c: Cmd) -> bool {
        self.tx.send(c).is_ok()
    }
}

struct Worker {
    child: Child,
    ws: WebSocket<TcpStream>,
    view: Arc<Mutex<View>>,
    id: u64,
    session: String,
    target: String,
    sessions: HashMap<String, String>,
    console: Vec<String>,
    events: Vec<Value>,
    size: (u32, u32, f32),
    visible: bool,
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.ws.send(Message::text(json!({"id":999999,"method":"Browser.close"}).to_string()));
        std::thread::sleep(Duration::from_millis(150));
        crate::util::kill_tree(&mut self.child);
    }
}

impl Worker {
    fn launch(chrome: PathBuf, view: Arc<Mutex<View>>) -> Result<Self, String> {
        let profile = crate::util::data_dir().join("browser");
        let _ = std::fs::create_dir_all(&profile);
        let port_file = profile.join("DevToolsActivePort");
        let _ = std::fs::remove_file(&port_file);
        let mut c = Command::new(&chrome);
        c.args(["--headless=new", "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--hide-scrollbars=false", "--mute-audio=false"]);
        c.arg(format!("--user-data-dir={}", profile.display())).arg("about:blank");
        crate::util::quiet(&mut c).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let child = c.spawn().map_err(|e| format!("Could not start Chrome: {e}"))?;
        crate::util::adopt(&child);
        let t = Instant::now();
        let (port, path) = loop {
            if let Ok(s) = std::fs::read_to_string(&port_file)
                && let Some((p, path)) = s.trim().split_once('\n')
                && let Ok(p) = p.trim().parse::<u16>()
            {
                break (p, path.trim().to_string());
            }
            if t.elapsed() > Duration::from_secs(15) {
                let mut child = child;
                crate::util::kill_tree(&mut child);
                return Err("Chrome did not start. Close any other copy using the Tandem profile and try again.".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let sock = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
        let cfg = tungstenite::protocol::WebSocketConfig::default().max_message_size(None).max_frame_size(None);
        let (ws, _) = tungstenite::client::client_with_config(format!("ws://127.0.0.1:{port}{path}"), sock, Some(cfg)).map_err(|e| e.to_string())?;
        let _ = ws.get_ref().set_nodelay(true);
        let mut w = Self {
            child, ws, view, id: 0, session: String::new(), target: String::new(), sessions: HashMap::new(),
            console: vec![], events: vec![], size: (1024, 768, 1.0), visible: true,
        };
        let _ = w.call("Target.setDiscoverTargets", json!({"discover":true}), false);
        Ok(w)
    }

    fn raw(&mut self, method: &str, params: Value, page: bool) -> Result<u64, String> {
        self.id += 1;
        let mut m = json!({"id":self.id,"method":method,"params":params});
        if page {
            m["sessionId"] = json!(self.session);
        }
        self.ws.get_ref().set_read_timeout(None).ok();
        self.ws.send(Message::text(m.to_string())).map_err(|e| e.to_string())?;
        Ok(self.id)
    }

    /// Send and wait for the reply; events seen meanwhile are kept for the main loop.
    fn call(&mut self, method: &str, params: Value, page: bool) -> Result<Value, String> {
        let id = self.raw(method, params, page)?;
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(20) {
            let Some(v) = self.read(100)? else { continue };
            if v["id"].as_u64() == Some(id) {
                return match v.get("error") {
                    Some(e) => Err(e["message"].as_str().unwrap_or("failed").into()),
                    None => Ok(v["result"].clone()),
                };
            }
            if v["method"].is_string() {
                self.events.push(v);
            }
        }
        Err(format!("{method} timed out"))
    }

    fn read(&mut self, ms: u64) -> Result<Option<Value>, String> {
        self.ws.get_ref().set_read_timeout(Some(Duration::from_millis(ms))).ok();
        match self.ws.read() {
            Ok(Message::Text(t)) => Ok(serde_json::from_str(t.as_str()).ok()),
            Ok(Message::Close(_)) => Err("The browser closed.".into()),
            Ok(_) => Ok(None),
            Err(tungstenite::Error::Io(e)) if matches!(e.kind(), std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn attach(&mut self, target: &str) -> Result<(), String> {
        if !self.session.is_empty() {
            let _ = self.raw("Page.stopScreencast", json!({}), true);
        }
        let sid = match self.sessions.get(target) {
            Some(s) => s.clone(),
            None => {
                let r = self.call("Target.attachToTarget", json!({"targetId":target,"flatten":true}), false)?;
                r["sessionId"].as_str().ok_or("no session")?.to_string()
            }
        };
        let fresh = self.sessions.insert(target.into(), sid.clone()).is_none();
        self.session = sid;
        self.target = target.into();
        if fresh {
            for m in ["Page.enable", "Runtime.enable"] {
                self.call(m, json!({}), true)?;
            }
        }
        self.metrics()?;
        self.view.lock().unwrap().tab = target.into();
        self.refresh_nav();
        Ok(())
    }

    fn metrics(&mut self) -> Result<(), String> {
        let (w, h, s) = self.size;
        self.raw("Emulation.setDeviceMetricsOverride", json!({"width":w,"height":h,"deviceScaleFactor":s,"mobile":false}), true)?;
        let _ = self.raw("Page.stopScreencast", json!({}), true);
        if self.visible {
            self.raw(
                "Page.startScreencast",
                json!({"format":"jpeg","quality":85,"maxWidth":(w as f32*s) as u32,"maxHeight":(h as f32*s) as u32}),
                true,
            )?;
        }
        Ok(())
    }

    fn refresh_nav(&mut self) {
        if let Ok(r) = self.call("Page.getNavigationHistory", json!({}), true) {
            let i = r["currentIndex"].as_u64().unwrap_or(0) as usize;
            let e = &r["entries"][i];
            let mut v = self.view.lock().unwrap();
            v.url = e["url"].as_str().unwrap_or("").into();
            v.title = e["title"].as_str().unwrap_or("").into();
        }
    }

    fn history(&mut self, by: i64) -> Result<(), String> {
        let r = self.call("Page.getNavigationHistory", json!({}), true)?;
        let i = r["currentIndex"].as_i64().unwrap_or(0) + by;
        if i >= 0
            && let Some(e) = r["entries"].get(i as usize)
        {
            self.call("Page.navigateToHistoryEntry", json!({"entryId":e["id"]}), true)?;
        }
        Ok(())
    }

    fn navigate(&mut self, url: &str) -> Result<(), String> {
        let r = self.call("Page.navigate", json!({"url":normalize(url)}), true)?;
        if let Some(e) = r["errorText"].as_str().filter(|e| !e.is_empty() && *e != "net::ERR_ABORTED") {
            return Err(format!("Could not open the page: {e}"));
        }
        Ok(())
    }

    fn run(&mut self, rx: Receiver<Cmd>, home: String, wake: &dyn Fn()) -> Result<(), String> {
        let r = self.call("Target.getTargets", json!({}), false)?;
        let first = r["targetInfos"].as_array().and_then(|a| a.iter().find(|t| t["type"] == "page")).and_then(|t| t["targetId"].as_str()).map(String::from);
        let first = match first {
            Some(f) => f,
            None => self.call("Target.createTarget", json!({"url":"about:blank"}), false)?["targetId"].as_str().unwrap_or("").into(),
        };
        self.attach(&first)?;
        self.view.lock().unwrap().running = true;
        let mut started = false;
        loop {
            let mut busy = false;
            loop {
                match rx.try_recv() {
                    Ok(c) => {
                        busy = true;
                        started |= matches!(c, Cmd::Open(_) | Cmd::Tool(..) | Cmd::NewTab(_));
                        if let Err(e) = self.cmd(c) {
                            // A page that cannot be reached is not a dead browser.
                            self.view.lock().unwrap().error = e;
                            wake();
                        }
                    }
                    Err(std::sync::mpsc::TryRecvError::Empty) => break,
                    Err(_) => return Ok(()),
                }
            }
            if !started {
                started = true;
                let _ = self.navigate(&home);
            }
            for e in std::mem::take(&mut self.events) {
                self.event(e, wake)?;
            }
            if let Some(v) = self.read(if busy { 1 } else { 8 })?
                && v["method"].is_string()
            {
                self.event(v, wake)?;
            }
        }
    }

    fn event(&mut self, v: Value, wake: &dyn Fn()) -> Result<(), String> {
        let p = &v["params"];
        let here = v["sessionId"].as_str().is_none_or(|s| s == self.session);
        match v["method"].as_str().unwrap_or("") {
            "Page.screencastFrame" => {
                let sid = v["sessionId"].clone();
                self.id += 1;
                let m = json!({"id":self.id,"method":"Page.screencastFrameAck","params":{"sessionId":p["sessionId"]},"sessionId":sid});
                self.ws.send(Message::text(m.to_string())).map_err(|e| e.to_string())?;
                if here
                    && let Ok(b) = base64::engine::general_purpose::STANDARD.decode(p["data"].as_str().unwrap_or(""))
                    && let Ok(i) = image::load_from_memory_with_format(&b, image::ImageFormat::Jpeg)
                {
                    let i = i.to_rgba8();
                    let mut view = self.view.lock().unwrap();
                    view.frame = Some((i.width() as usize, i.height() as usize, i.into_raw()));
                    view.frame_no += 1;
                    drop(view);
                    wake();
                }
            }
            "Page.frameStartedLoading" if here => {
                self.view.lock().unwrap().loading = true;
                wake();
            }
            "Page.frameStoppedLoading" | "Page.frameNavigated" | "Page.navigatedWithinDocument" if here => {
                let top = p["frame"]["parentId"].is_null();
                if v["method"] == "Page.frameStoppedLoading" {
                    self.view.lock().unwrap().loading = false;
                }
                if top {
                    self.view.lock().unwrap().error.clear();
                    self.refresh_nav();
                }
                wake();
            }
            "Page.javascriptDialogOpening" => {
                // A blocking dialog would freeze the page; dismissing is the safe choice.
                self.console.push(format!("[dialog dismissed] {}", p["message"].as_str().unwrap_or("")));
                self.raw("Page.handleJavaScriptDialog", json!({"accept": p["type"] == "alert"}), true)?;
            }
            "Runtime.consoleAPICalled" if here => {
                let t: Vec<String> = p["args"].as_array().into_iter().flatten().map(|a| a["value"].as_str().map(String::from).or(a["description"].as_str().map(String::from)).unwrap_or_else(|| a["value"].to_string())).collect();
                self.console.push(format!("[{}] {}", p["type"].as_str().unwrap_or("log"), crate::util::clip(&t.join(" "), 500)));
            }
            "Runtime.exceptionThrown" if here => {
                let d = &p["exceptionDetails"];
                self.console.push(format!("[error] {}", d["exception"]["description"].as_str().or(d["text"].as_str()).unwrap_or("")));
            }
            "Target.targetCreated" | "Target.targetInfoChanged" => {
                let t = &p["targetInfo"];
                if t["type"] == "page" {
                    let (id, title) = (t["targetId"].as_str().unwrap_or("").to_string(), t["title"].as_str().unwrap_or("").to_string());
                    let opener = t["openerId"].as_str().is_some_and(|o| o == self.target);
                    let is_new = {
                        let mut view = self.view.lock().unwrap();
                        match view.tabs.iter_mut().find(|x| x.0 == id) {
                            Some(x) => {
                                x.1 = title;
                                false
                            }
                            None => {
                                view.tabs.push((id.clone(), title));
                                true
                            }
                        }
                    };
                    if is_new && opener && v["method"] == "Target.targetCreated" {
                        self.attach(&id)?;
                    }
                    wake();
                }
            }
            "Target.targetDestroyed" => {
                let id = p["targetId"].as_str().unwrap_or("").to_string();
                self.sessions.remove(&id);
                let next = {
                    let mut view = self.view.lock().unwrap();
                    view.tabs.retain(|t| t.0 != id);
                    view.tabs.last().map(|t| t.0.clone())
                };
                if id == self.target {
                    self.session.clear();
                    let n = match next {
                        Some(n) => n,
                        None => self.call("Target.createTarget", json!({"url":"about:blank"}), false)?["targetId"].as_str().unwrap_or("").into(),
                    };
                    self.attach(&n)?;
                }
                wake();
            }
            _ => {}
        }
        if self.console.len() > 300 {
            self.console.drain(..100);
        }
        Ok(())
    }

    fn cmd(&mut self, c: Cmd) -> Result<(), String> {
        match c {
            Cmd::Open(u) => {
                self.view.lock().unwrap().error.clear();
                self.navigate(&u)?;
            }
            Cmd::Back => self.history(-1)?,
            Cmd::Forward => self.history(1)?,
            Cmd::Reload => {
                self.raw("Page.reload", json!({}), true)?;
            }
            Cmd::Resize(w, h, s) => {
                if self.size != (w, h, s) {
                    self.size = (w, h, s);
                    self.metrics()?;
                }
            }
            Cmd::Visible(v) => {
                if v != self.visible {
                    self.visible = v;
                    self.metrics()?;
                }
            }
            Cmd::Mouse { kind, x, y, button, clicks, mods } => {
                let buttons = if button == "left" && kind != "mouseReleased" { 1 } else { 0 };
                self.raw("Input.dispatchMouseEvent", json!({"type":kind,"x":x,"y":y,"button":button,"buttons":buttons,"clickCount":clicks,"modifiers":mods}), true)?;
            }
            Cmd::Wheel { x, y, dx, dy } => {
                self.raw("Input.dispatchMouseEvent", json!({"type":"mouseWheel","x":x,"y":y,"deltaX":dx,"deltaY":dy}), true)?;
            }
            Cmd::Text(t) => {
                self.raw("Input.insertText", json!({"text":t}), true)?;
            }
            Cmd::Key { down, key, code, vk, mods } => {
                let mut p = json!({"type": if down {"rawKeyDown"} else {"keyUp"},"key":key,"code":code,"windowsVirtualKeyCode":vk,"modifiers":mods});
                if down && key == "Enter" {
                    p["type"] = json!("keyDown");
                    p["text"] = json!("\r");
                }
                self.raw("Input.dispatchKeyEvent", p, true)?;
            }
            Cmd::NewTab(u) => {
                let r = self.call("Target.createTarget", json!({"url":normalize(&u)}), false)?;
                let id = r["targetId"].as_str().unwrap_or("").to_string();
                self.attach(&id)?;
            }
            Cmd::SelectTab(id) => self.attach(&id)?,
            Cmd::CloseTab(id) => {
                self.call("Target.closeTarget", json!({"targetId":id}), false)?;
            }
            Cmd::Tool(name, args, reply) => {
                let r = self.tool(&name, &args);
                let _ = reply.send(r.unwrap_or_else(|e| json!({ "error": e })));
            }
        }
        Ok(())
    }

    fn eval(&mut self, js: &str) -> Result<Value, String> {
        let r = self.call("Runtime.evaluate", json!({"expression":js,"returnByValue":true,"awaitPromise":true}), true)?;
        if let Some(e) = r.get("exceptionDetails") {
            return Err(e["exception"]["description"].as_str().unwrap_or("script failed").into());
        }
        Ok(r["result"]["value"].clone())
    }

    fn settle(&mut self) {
        let t = Instant::now();
        std::thread::sleep(Duration::from_millis(250));
        while t.elapsed() < Duration::from_secs(10) {
            if self.eval("document.readyState").is_ok_and(|v| v == "complete") {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        self.refresh_nav();
    }

    fn page_text(&mut self) -> Result<Value, String> {
        let v = self.eval(READ_JS)?;
        Ok(json!({"text": v.as_str().unwrap_or("")}))
    }

    fn tool(&mut self, name: &str, a: &Value) -> Result<Value, String> {
        match name {
            "browser_open" => {
                self.navigate(a["url"].as_str().ok_or("url is required")?)?;
                self.settle();
                self.page_text()
            }
            "browser_read" => self.page_text(),
            "browser_click" => {
                let (x, y) = self.locate(a)?;
                for k in ["mousePressed", "mouseReleased"] {
                    self.cmd(Cmd::Mouse { kind: k, x, y, button: "left", clicks: 1, mods: 0 })?;
                }
                self.settle();
                self.page_text()
            }
            "browser_type" => {
                let (x, y) = self.locate(a)?;
                for k in ["mousePressed", "mouseReleased"] {
                    self.cmd(Cmd::Mouse { kind: k, x, y, button: "left", clicks: 3, mods: 0 })?;
                }
                self.cmd(Cmd::Text(a["text"].as_str().unwrap_or("").into()))?;
                if a["submit"].as_bool().unwrap_or(false) {
                    for down in [true, false] {
                        self.cmd(Cmd::Key { down, key: "Enter".into(), code: "Enter".into(), vk: 13, mods: 0 })?;
                    }
                }
                self.settle();
                self.page_text()
            }
            "browser_scroll" => {
                let dy = a["dy"].as_i64().unwrap_or(600);
                self.eval(&format!("window.scrollBy(0,{dy})"))?;
                self.page_text()
            }
            "browser_back" => {
                self.history(-1)?;
                self.settle();
                self.page_text()
            }
            "browser_screenshot" => {
                let r = self.call("Page.captureScreenshot", json!({"format":"jpeg","quality":75}), true)?;
                Ok(json!({"image": r["data"]}))
            }
            "browser_console" => Ok(json!({"text": if self.console.is_empty() { "No messages".to_string() } else { self.console.join("\n") }})),
            _ => Err("Unknown tool".into()),
        }
    }

    fn locate(&mut self, a: &Value) -> Result<(f32, f32), String> {
        let n = a["element"].as_u64().ok_or("element is required")?;
        let v = self.eval(&format!(
            "(()=>{{const e=(window.__tandem||[])[{n}];if(!e||!e.isConnected)return null;e.scrollIntoView({{block:'center',inline:'center'}});const r=e.getBoundingClientRect();return [r.x+r.width/2,r.y+r.height/2]}})()"
        ))?;
        match (v[0].as_f64(), v[1].as_f64()) {
            (Some(x), Some(y)) => Ok((x as f32, y as f32)),
            _ => Err("That element is gone. Call browser_read again.".into()),
        }
    }
}

const READ_JS: &str = r#"(()=>{
const vis=e=>{const r=e.getBoundingClientRect();const s=getComputedStyle(e);return r.width>1&&r.height>1&&s.visibility!=='hidden'&&s.display!=='none'};
const els=[...document.querySelectorAll('a[href],button,input,textarea,select,[role=button],[role=link],[role=tab],[role=checkbox],[role=menuitem],[contenteditable=true]')].filter(vis).slice(0,150);
window.__tandem=els;
const lab=e=>{const pw=e.type==='password';return (e.getAttribute('aria-label')||e.innerText||e.placeholder||(pw?'':e.value)||e.name||e.title||'').trim().replace(/\s+/g,' ').slice(0,80)};
const list=els.map((e,i)=>`[${i}] ${e.tagName.toLowerCase()}${e.type?':'+e.type:''} ${lab(e)}`).join('\n');
return `Title: ${document.title}\nURL: ${location.href}\n\n${(document.body?.innerText||'').slice(0,12000)}\n\nElements:\n${list}`})()"#;

pub fn normalize(u: &str) -> String {
    let u = u.trim();
    if u.is_empty() {
        return "about:blank".into();
    }
    let lower = u.to_ascii_lowercase();
    if ["http://", "https://", "file://", "about:", "chrome://"].iter().any(|s| lower.starts_with(s)) {
        return u.into();
    }
    let host = u.split(['/', '?', '#']).next().unwrap_or("");
    if host.starts_with("localhost") || host.starts_with("127.0.0.1") || host.starts_with("[::1]") {
        return format!("http://{u}");
    }
    if !u.contains(' ') && host.contains('.') && !host.ends_with('.') {
        return format!("https://{u}");
    }
    let q: String = u.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    format!("https://www.google.com/search?q={q}")
}

/// Is a dev server answering on this port?
pub fn port_open(port: u16) -> bool {
    let Ok(mut s) = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(80)) else { return false };
    let _ = s.set_read_timeout(Some(Duration::from_millis(300)));
    let _ = s.write_all(b"HEAD / HTTP/1.0\r\nHost: localhost\r\n\r\n");
    let mut b = [0u8; 5];
    s.read(&mut b).is_ok_and(|n| n >= 4 && &b[..4] == b"HTTP")
}

#[cfg(test)]
mod tests {
    use super::normalize;
    #[test]
    fn addresses() {
        assert_eq!(normalize("example.com/a"), "https://example.com/a");
        assert_eq!(normalize("localhost:5173"), "http://localhost:5173");
        assert_eq!(normalize("rust egui"), "https://www.google.com/search?q=rust%20egui");
        assert_eq!(normalize("https://x.y"), "https://x.y");
        assert_eq!(normalize("javascript:alert(1)"), "https://www.google.com/search?q=javascript%3Aalert%281%29");
    }
}
