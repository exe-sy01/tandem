//! Built-in browser: the installed Chrome running headless with its own profile, painted into
//! the app as live frames over the DevTools protocol. No webview is embedded.
use base64::Engine;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tungstenite::{Message, WebSocket};

pub enum Cmd {
    Open(String),
    Office(Value),
    Media(Value),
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
    Tool(String, Value, String, Sender<Value>),
}

#[derive(Default)]
pub struct View {
    pub url: String,
    pub title: String,
    pub loading: bool,
    pub frame: Option<egui::ColorImage>,
    pub frame_no: u64,
    pub office_events: std::collections::VecDeque<Value>,
    pub error: String,
    pub running: bool,
    pub tabs: Vec<(String, String)>,
    pub tab: String,
}

pub struct Browser {
    pub view: Arc<Mutex<View>>,
    tx: Sender<Cmd>,
    worker: std::thread::JoinHandle<()>,
}

// A pending Windows receive can surface as ERROR_IO_PENDING instead of a
// socket timeout. Keep the same decoder (and its partial frame). Never
// resubmit a command or acknowledgement when its write outcome is unknown.
fn read_frame<S: std::io::Read + std::io::Write>(ws: &mut WebSocket<S>) -> tungstenite::Result<Message> {
    for delay in [1, 2, 4, 8, 16] {
        match ws.read() {
            Err(tungstenite::Error::Io(e)) if cfg!(windows) && e.raw_os_error() == Some(997) => {
                std::thread::sleep(Duration::from_millis(delay));
            }
            result => return result,
        }
    }
    ws.read()
}

impl Browser {
    pub fn start(chrome: PathBuf, home: String, wake: impl Fn() + Send + 'static) -> Self {
        Self::spawn(chrome, home, false, None, wake)
    }
    pub fn office(chrome: PathBuf, wake: impl Fn() + Send + 'static) -> Self {
        Self::spawn(chrome, "about:blank".into(), true, None, wake)
    }
    pub fn media(chrome: PathBuf, file: PathBuf, wake: impl Fn() + Send + 'static) -> Self {
        Self::spawn(chrome, "about:blank".into(), true, Some(file), wake)
    }
    fn spawn(chrome: PathBuf, home: String, office: bool, media: Option<PathBuf>, wake: impl Fn() + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let view: Arc<Mutex<View>> = Default::default();
        let v2 = view.clone();
        let worker = std::thread::spawn(move || {
            let r = (|| {
                let (profile, _lease) = if office {
                    let (path, lease) = office_profile().map_err(|e| e.to_string())?;
                    (path, Some(lease))
                } else {
                    (crate::util::data_dir().join("browser"), None)
                };
                let mut worker = Worker::launch(chrome, v2.clone(), profile, office, media)?;
                worker.run(rx, home, &wake)
            })();
            let mut v = v2.lock().unwrap();
            v.running = false;
            v.error = r.err().unwrap_or_else(|| "The browser closed.".into());
            drop(v);
            wake();
        });
        Self { view, tx, worker }
    }
    // Give the isolated renderer time to exit before Windows closes the job. Ordinary
    // view switches just drop the sender and never block the UI thread.
    pub fn close_on_exit(self) {
        drop(self.tx);
        let until = Instant::now() + Duration::from_millis(650);
        while !self.worker.is_finished() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    pub fn send(&self, c: Cmd) -> bool {
        self.tx.send(c).is_ok()
    }
}

// Use a stable, isolated cache even if Windows exits while Chromium still
// holds files. Concurrent views must never connect to each other's sessions.
fn office_profile() -> std::io::Result<(PathBuf, std::fs::File)> {
    let root = crate::util::cache_dir().join("office-cache");
    std::fs::create_dir_all(&root)?;
    for slot in 0..8 {
        let file = std::fs::File::options().write(true).create(true).truncate(false).open(root.join(format!("{slot}.lock")))?;
        match file.try_lock() {
            Ok(()) => return Ok((root.join(slot.to_string()), file)),
            Err(std::fs::TryLockError::WouldBlock) => continue,
            Err(std::fs::TryLockError::Error(e)) => return Err(e),
        }
    }
    Err(std::io::Error::other("All office views are in use"))
}

struct Worker {
    child: Child,
    ws: WebSocket<TcpStream>,
    view: Arc<Mutex<View>>,
    id: u64,
    session: String,
    target: String,
    sessions: HashMap<String, String>,
    worlds: HashMap<String, i64>,
    latest: HashMap<String, (String, String)>,
    waits: Vec<WaitRequest>,
    console: Vec<String>,
    events: Vec<Value>,
    size: (u32, u32, f32),
    visible: bool,
    office: bool,
    media: Option<PathBuf>,
    interactive: bool,
}

struct BrowserError {
    status: &'static str,
    message: String,
}

impl BrowserError {
    fn new(status: &'static str, message: impl Into<String>) -> Self {
        Self { status, message: message.into() }
    }

    fn reply(self, tab: &str) -> Value {
        json!({"error":self.message, "structured":{"status":self.status, "tab_id":tab}})
    }
}

impl From<String> for BrowserError {
    fn from(message: String) -> Self {
        Self::new("browser_error", message)
    }
}

struct WaitRequest {
    tab: String,
    caller: String,
    filter: Value,
    deadline: Instant,
    next_poll: Instant,
    reply: Sender<Value>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.ws.send(Message::text(json!({"id":999999,"method":"Browser.close"}).to_string()));
        // Allow the office to flush its profile and exit before escalating.
        if self.office {
            for _ in 0..40 {
                if let Ok(Some(_)) = self.child.try_wait() { return; }
                std::thread::sleep(Duration::from_millis(20));
            }
        } else {
            std::thread::sleep(Duration::from_millis(150));
        }
        crate::util::kill_tree(&mut self.child);
    }
}

impl Worker {
    fn launch(chrome: PathBuf, view: Arc<Mutex<View>>, profile: PathBuf, office: bool, media: Option<PathBuf>) -> Result<Self, String> {
        let _ = std::fs::create_dir_all(&profile);
        let port_file = profile.join("DevToolsActivePort");
        let _ = std::fs::remove_file(&port_file);
        let mut c = Command::new(&chrome);
        c.args(["--headless=new", "--remote-debugging-port=0", "--no-first-run", "--no-default-browser-check", "--hide-scrollbars=false"]);
        #[cfg(target_os = "linux")]
        c.arg("--disable-dev-shm-usage");
        if media.is_none() { c.arg("--mute-audio=false"); }
        if office {
            c.args(["--incognito", "--disable-background-networking", "--disable-extensions", "--disable-component-update", "--disable-sync"]);
        }
        c.arg(format!("--user-data-dir={}", profile.display())).arg("about:blank");
        crate::util::own_group(&mut c);
        crate::util::quiet(&mut c).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        let mut child = c.spawn().map_err(|e| format!("Could not start Chrome: {e}"))?;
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
                crate::util::kill_tree(&mut child);
                return Err("Chrome did not start. Close any other copy using the Tandem profile and try again.".into());
            }
            std::thread::sleep(Duration::from_millis(50));
        };
        let connect = || {
            let sock = TcpStream::connect(("127.0.0.1", port)).map_err(|e| e.to_string())?;
            let cfg = tungstenite::protocol::WebSocketConfig::default().max_message_size(None).max_frame_size(None);
            tungstenite::client::client_with_config(format!("ws://127.0.0.1:{port}{path}"), sock, Some(cfg)).map_err(|e| e.to_string())
        };
        let (ws, _) = connect().inspect_err(|_| {
            // No Worker exists yet to close the process on a failed handshake.
            crate::util::kill_tree(&mut child);
        })?;
        let _ = ws.get_ref().set_nodelay(true);
        let _ = ws.get_ref().set_write_timeout(Some(Duration::from_secs(3)));
        let mut w = Self {
            child, ws, view, id: 0, session: String::new(), target: String::new(), sessions: HashMap::new(),
            worlds: HashMap::new(), latest: HashMap::new(), waits: vec![],
            console: vec![], events: vec![], size: (1024, 768, 1.0), visible: true, office, media, interactive: false,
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
        self.call_before(method, params, page, Instant::now() + Duration::from_secs(20))
    }

    fn call_before(&mut self, method: &str, params: Value, page: bool, deadline: Instant) -> Result<Value, String> {
        if Instant::now() >= deadline {
            return Err(format!("{method} timed out"));
        }
        let id = self.raw(method, params, page)?;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(format!("{method} timed out"));
            }
            let Some(v) = self.read((left.as_millis() as u64).clamp(1, 100))? else { continue };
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
    }

    fn read(&mut self, ms: u64) -> Result<Option<Value>, String> {
        self.ws.get_ref().set_read_timeout(Some(Duration::from_millis(ms))).ok();
        match read_frame(&mut self.ws) {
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
        if self.office {
            self.call("Runtime.addBinding", json!({"name":"tandemEvent"}), true)?;
            if let Some(path) = self.media.clone() {
                self.interactive = true;
                // Only a File object crosses into this isolated blank page. Never navigate to project content.
                self.office_eval(include_str!("media.js"))?;
                let doc = self.call("DOM.getDocument", json!({}), true)?;
                let input = self.call("DOM.querySelector", json!({"nodeId":doc["root"]["nodeId"],"selector":"input"}), true)?;
                self.call("DOM.setFileInputFiles", json!({"nodeId":input["nodeId"],"files":[path]}), true)?;
                self.office_eval("window.loadClip()")?;
            } else {
                self.call("Network.enable", json!({}), true)?;
                self.call("Network.setBlockedURLs", json!({"urls":["*"]}), true)?;
                let source = concat!("/* ", include_str!("../assets/habblaud/LICENSE"), " */\n", include_str!("../assets/habblaud/office.min.js"));
                self.office_eval(source)?;
            }
        }
        let mut started = self.office;
        loop {
            let mut busy = false;
            for _ in 0..16 {
                match rx.try_recv() {
                    Ok(c) => {
                        busy = true;
                        started |= matches!(c, Cmd::Open(_) | Cmd::Tool(..) | Cmd::NewTab(_));
                        if let Err(e) = self.cmd(c) {
                            if self.office {
                                return Err(e);
                            }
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
            self.poll_wait();
            if let Some(v) = self.read(if busy { 1 } else if self.office && !self.interactive { 24 } else { 8 })?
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
            "Runtime.bindingCalled" if self.office && here && p["name"] == "tandemEvent" => {
                if let Some(payload) = p["payload"].as_str().filter(|x|x.len()<256)
                    && let Ok(event) = serde_json::from_str::<Value>(payload)
                {
                    let mut v = self.view.lock().unwrap();
                    if v.office_events.len() >= 16 { v.office_events.pop_front(); }
                    v.office_events.push_back(event);
                    drop(v);
                    wake();
                }
            }
            "Page.screencastFrame" => {
                let sid = v["sessionId"].clone();
                self.id += 1;
                let m = json!({"id":self.id,"method":"Page.screencastFrameAck","params":{"sessionId":p["sessionId"]},"sessionId":sid});
                self.ws.send(Message::text(m.to_string())).map_err(|e| e.to_string())?;
                // Always acknowledge Chromium. Skip expensive decoding while the
                // office UI still has a frame waiting for its next paint.
                if here
                    && (!self.office || self.view.lock().unwrap().frame.is_none())
                    && let Ok(b) = base64::engine::general_purpose::STANDARD.decode(p["data"].as_str().unwrap_or(""))
                    && let Ok(i) = image::load_from_memory_with_format(&b, image::ImageFormat::Jpeg)
                {
                    // JPEG is opaque. Convert directly on the worker without an
                    // intermediate RGBA copy or holding the UI lock.
                    let rgb = i.into_rgb8();
                    let frame = egui::ColorImage::from_rgb([rgb.width() as usize, rgb.height() as usize], &rgb);
                    let mut view = self.view.lock().unwrap();
                    view.frame = Some(frame);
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
                if self.office {
                    self.view.lock().unwrap().error = crate::util::clip(d["exception"]["description"].as_str().unwrap_or("Office rendering failed"), 180);
                    wake();
                }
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
                self.worlds.remove(&id);
                self.latest.retain(|_, (tab, _)| *tab != id);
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

    fn office_eval(&mut self, source: &str) -> Result<(), String> {
        let result = self.call("Runtime.evaluate", json!({"expression":source}), true)?;
        if let Some(e) = result.get("exceptionDetails") {
            return Err(crate::util::clip(e["exception"]["description"].as_str().unwrap_or("Office failed to load"), 180));
        }
        Ok(())
    }

    fn cmd(&mut self, c: Cmd) -> Result<(), String> {
        match c {
            Cmd::Media(data) => {
                if self.media.is_some() {
                    let result = self.call("Runtime.evaluate", json!({"expression":format!("window.clipControl({data})"),"userGesture":true}),true)?;
                    if result.get("exceptionDetails").is_some() { return Err("Playback control failed.".into()); }
                }
            }
            Cmd::Office(data) => {
                if self.office {
                    if let Some(fps) = data["fps"].as_u64() {
                        self.interactive = fps >= 30;
                    }
                    self.office_eval(&format!("window.tandemOffice({data})"))?;
                }
            }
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
            Cmd::Tool(name, args, caller, reply) => {
                if name == "browser_wait" {
                    if let Err(e) = self.wait_for(&args, caller, reply.clone()) {
                        let _ = reply.send(e.reply(&self.target));
                    }
                } else {
                    let r = self.tool(&name, &args, &caller);
                    let _ = reply.send(r.unwrap_or_else(|e| e.reply(&self.target)));
                }
            }
        }
        Ok(())
    }

    fn world(&mut self, deadline: Instant) -> Result<i64, String> {
        if let Some(id) = self.worlds.get(&self.target) {
            return Ok(*id);
        }
        let tree = self.call_before("Page.getFrameTree", json!({}), true, deadline)?;
        let frame = tree["frameTree"]["frame"]["id"].as_str().ok_or("No main frame")?;
        let world = self.call_before("Page.createIsolatedWorld", json!({
            "frameId":frame, "worldName":"Tandem browser tools"
        }), true, deadline)?;
        let id = world["executionContextId"].as_i64().ok_or("No browser tool context")?;
        self.worlds.insert(self.target.clone(), id);
        Ok(id)
    }

    fn evaluate(&mut self, js: &str, context: i64, deadline: Instant) -> Result<Value, String> {
        let r = self.call_before("Runtime.evaluate", json!({
            "expression":js, "contextId":context, "returnByValue":true,
            "timeout":deadline.saturating_duration_since(Instant::now()).as_millis().max(1)
        }), true, deadline)?;
        if let Some(e) = r.get("exceptionDetails") {
            return Err(e["exception"]["description"].as_str().unwrap_or("script failed").into());
        }
        Ok(r["result"]["value"].clone())
    }

    fn eval(&mut self, js: &str, deadline: Instant) -> Result<Value, String> {
        let id = self.world(deadline)?;
        match self.evaluate(js, id, deadline) {
            Err(e) if e.to_ascii_lowercase().contains("context") => {
                self.worlds.remove(&self.target);
                let id = self.world(deadline)?;
                self.evaluate(js, id, deadline)
            }
            outcome => outcome,
        }
    }

    fn check_tab(&self, expected: Option<&str>) -> Result<(), BrowserError> {
        if expected.is_some_and(|tab| tab != self.target) {
            return Err(BrowserError::new("tab_changed", "The active tab changed. Use browser_tabs and select the intended tab."));
        }
        Ok(())
    }

    fn snapshot(&mut self, caller: &str, full: bool, filter: &Value, deadline: Instant) -> Result<Option<Value>, BrowserError> {
        let id = uuid::Uuid::new_v4().simple().to_string();
        let options = json!({
            "id":id, "tab":self.target, "filter":filter,
            "elementLimit":if full { 150 } else { 12 },
            "textLimit":if full { 8000 } else { 1000 }
        });
        let page = self.eval(&format!("(options => {{{DOM_HELPERS}{SNAPSHOT_JS}}})({options})"), deadline)?;
        if page.is_null() {
            return Ok(None);
        }
        self.latest.insert(caller.into(), (self.target.clone(), id));
        Ok(Some(snapshot_reply(page, full)))
    }

    fn page(&mut self, caller: &str, full: bool) -> Result<Value, BrowserError> {
        self.snapshot(caller, full, &Value::Null, Instant::now() + Duration::from_secs(3))?
            .ok_or_else(|| BrowserError::new("page_unavailable", "The page has no snapshot yet. Call browser_read again."))
    }

    fn after_action(&mut self, caller: &str) -> Value {
        self.page(caller, false).unwrap_or_else(|_| json!({
            "text":"The action ran. Call browser_read or browser_wait to see the new page.",
            "structured":{"status":"action_performed", "tab_id":self.target}
        }))
    }

    fn tool_click_at(&mut self, x: f32, y: f32, count: u32) -> Result<(), BrowserError> {
        let deadline = Instant::now() + Duration::from_secs(3);
        for (kind, buttons) in [("mousePressed", 1), ("mouseReleased", 0)] {
            self.call_before("Input.dispatchMouseEvent", json!({
                "type":kind, "x":x, "y":y, "button":"left", "buttons":buttons, "clickCount":count
            }), true, deadline)?;
        }
        Ok(())
    }

    fn wait_for(&mut self, a: &Value, caller: String, reply: Sender<Value>) -> Result<(), BrowserError> {
        self.check_tab(a["tab_id"].as_str())?;
        let role = a["role"].as_str().unwrap_or("").trim();
        let label = a["label"].as_str().unwrap_or("").trim();
        if role.is_empty() && label.is_empty() {
            return Err(BrowserError::new("invalid_input", "Set at least one of role or label."));
        }
        if self.waits.len() >= 8 {
            return Err(BrowserError::new("browser_busy", "Too many browser waits are running. Try again after one finishes."));
        }
        let timeout = Duration::from_millis(a["timeout_ms"].as_u64().unwrap_or(3000).clamp(100, 10_000));
        let now = Instant::now();
        self.waits.push(WaitRequest {
            tab:self.target.clone(), caller, filter:json!({"role":role, "label":label, "exact":a["exact"].as_bool().unwrap_or(true)}),
            deadline:now + timeout, next_poll:now, reply,
        });
        Ok(())
    }

    fn poll_wait(&mut self) {
        let now = Instant::now();
        let Some(index) = self.waits.iter().position(|w| w.next_poll <= now || w.tab != self.target || w.deadline <= now) else {
            return;
        };
        let mut wait = self.waits.remove(index);
        let result = if let Err(e) = self.check_tab(Some(&wait.tab)) {
            e.reply(&self.target)
        } else if now >= wait.deadline {
            BrowserError::new("timeout", "No visible element matched before the browser wait expired.").reply(&wait.tab)
        } else {
            let poll_until = wait.deadline.min(now + Duration::from_millis(200));
            match self.snapshot(&wait.caller, false, &wait.filter, poll_until) {
                Ok(Some(page)) => page,
                _ => {
                    wait.next_poll = Instant::now() + Duration::from_millis(100);
                    self.waits.push(wait);
                    return;
                }
            }
        };
        let _ = wait.reply.send(result);
    }

    fn tool(&mut self, name: &str, a: &Value, caller: &str) -> Result<Value, BrowserError> {
        if name != "browser_select_tab" {
            self.check_tab(a["tab_id"].as_str())?;
        }
        match name {
            "browser_tabs" => {
                let r = self.call("Target.getTargets", json!({}), false)?;
                let tabs: Vec<Value> = r["targetInfos"].as_array().into_iter().flatten()
                    .filter(|t| t["type"] == "page")
                    .map(|t| json!({"tab_id":t["targetId"], "title":t["title"], "url":t["url"], "active":t["targetId"] == self.target}))
                    .collect();
                let summary = tabs.iter().map(|t| format!("{} {} {} {}", if t["active"] == true {"*"} else {"-"},
                    t["tab_id"].as_str().unwrap_or(""), t["title"].as_str().unwrap_or(""), t["url"].as_str().unwrap_or(""))).collect::<Vec<_>>().join("\n");
                Ok(json!({"text":summary, "structured":{"status":"ok", "tab_id":self.target, "tabs":tabs}}))
            }
            "browser_select_tab" => {
                let tab = a["tab_id"].as_str().filter(|tab| !tab.is_empty())
                    .ok_or_else(|| BrowserError::new("invalid_input", "Set tab_id from browser_tabs."))?;
                if self.target != tab {
                    self.attach(tab).map_err(|e| BrowserError::new("tab_unavailable", e))?;
                }
                Ok(self.after_action(caller))
            }
            "browser_game_search" => {
                let url = crate::game_dev::search_url(a).map_err(|e| BrowserError::new("invalid_input", e))?;
                self.navigate(&url).map_err(|e| BrowserError::new("navigation_failed", e))?;
                Ok(self.after_action(caller))
            }
            "browser_open" => {
                let url = a["url"].as_str().ok_or_else(|| BrowserError::new("invalid_input", "url is required."))?;
                self.navigate(url).map_err(|e| BrowserError::new("navigation_failed", e))?;
                Ok(self.after_action(caller))
            }
            "browser_read" => self.page(caller, true),
            "browser_click" => {
                let (x, y) = self.locate(a, caller, false)?;
                self.tool_click_at(x, y, 1)?;
                Ok(self.after_action(caller))
            }
            "browser_type" => {
                let t = a["text"].as_str().ok_or_else(|| BrowserError::new("invalid_input", "text is required."))?;
                let (x, y) = self.locate(a, caller, true)?;
                self.tool_click_at(x, y, 3)?;
                let deadline = Instant::now() + Duration::from_secs(3);
                self.call_before("Input.insertText", json!({"text":t}), true, deadline)?;
                if a["submit"].as_bool().unwrap_or(false) {
                    for (kind, text) in [("keyDown", "\r"), ("keyUp", "")] {
                        self.call_before("Input.dispatchKeyEvent", json!({
                            "type":kind, "key":"Enter", "code":"Enter", "windowsVirtualKeyCode":13, "text":text
                        }), true, deadline)?;
                    }
                }
                Ok(self.after_action(caller))
            }
            "browser_scroll" => {
                let dy = a["dy"].as_i64().unwrap_or(600);
                self.eval(&format!("window.scrollBy({{top:{dy}, behavior:'instant'}})"), Instant::now() + Duration::from_secs(3))?;
                Ok(self.after_action(caller))
            }
            "browser_back" => {
                self.history(-1).map_err(|e| BrowserError::new("navigation_failed", e))?;
                Ok(self.after_action(caller))
            }
            "browser_screenshot" => {
                let r = self.call("Page.captureScreenshot", json!({"format":"jpeg","quality":75}), true)?;
                Ok(json!({"image":r["data"], "structured":{"status":"ok", "tab_id":self.target}}))
            }
            "browser_console" => Ok(json!({"text": if self.console.is_empty() { "No messages".to_string() } else { self.console.join("\n") }})),
            _ => Err(BrowserError::new("unknown_tool", "Unknown browser tool.")),
        }
    }

    fn locate(&mut self, a: &Value, caller: &str, typing: bool) -> Result<(f32, f32), BrowserError> {
        let stale = || BrowserError::new("stale_element", "That element reference expired or changed. Call browser_read or browser_wait again.");
        let (tab, id, index) = if let Some(reference) = a["element_ref"].as_str() {
            element_ref(reference).ok_or_else(|| BrowserError::new("invalid_input", "Use an element_ref returned by browser_read or browser_wait."))?
        } else {
            let index = a["element"].as_u64().ok_or_else(|| BrowserError::new("invalid_input", "element_ref or element is required."))?;
            let (tab, id) = self.latest.get(caller).ok_or_else(stale)?;
            (tab.as_str(), id.as_str(), index)
        };
        self.check_tab(Some(tab))?;
        let options = json!({"id":id, "index":index, "typing":typing});
        let v = self.eval(&format!("(options => {{{DOM_HELPERS}{LOCATE_JS}}})({options})"), Instant::now() + Duration::from_secs(3))?;
        match (v["x"].as_f64(), v["y"].as_f64()) {
            (Some(x), Some(y)) => Ok((x as f32, y as f32)),
            _ if v["status"] == "blocked" => Err(BrowserError::new("blocked_element",
                v["reason"].as_str().unwrap_or("The element is not interactable."))),
            _ => Err(stale()),
        }
    }
}

fn element_ref(value: &str) -> Option<(&str, &str, u64)> {
    let mut parts = value.split('/');
    let (tab, id, index) = (parts.next()?, parts.next()?, parts.next()?.parse().ok()?);
    if tab.is_empty() || id.is_empty() || parts.next().is_some() {
        return None;
    }
    Some((tab, id, index))
}

fn snapshot_reply(mut page: Value, full: bool) -> Value {
    let text = page["page_text"].as_str().unwrap_or("");
    let mut summary = format!(
        "{}\n{}\nTab: {}\nSnapshot: {}\n\n{}",
        page["title"].as_str().unwrap_or(""), page["url"].as_str().unwrap_or(""),
        page["tab_id"].as_str().unwrap_or(""), page["snapshot_id"].as_str().unwrap_or(""), text,
    );
    if let Some(elements) = page["elements"].as_array().filter(|list| !list.is_empty()) {
        summary.push_str("\n\nElements (element_ref = tab/snapshot/index):");
        for element in elements {
            summary.push_str(&format!("\n[{}] {} {}{}",
                element["index"], element["role"].as_str().unwrap_or(""), element["label"].as_str().unwrap_or(""),
                if element["disabled"] == true { " (disabled)" } else { "" },
            ));
        }
    }
    if page["text_truncated"] == true || page["elements_truncated"] == true {
        summary.push_str(if full { "\nSnapshot truncated. Use browser_wait to find another element." }
            else { "\nUpdate truncated. Use browser_read for more detail." });
    }
    page["status"] = json!("ok");
    page["view"] = json!(if full {"snapshot"} else {"update"});
    json!({"text":summary, "structured":page})
}

// References are stored in a DevTools isolated world. Page scripts cannot replace them.
const DOM_HELPERS: &str = r#"
const clip = (text, size) => text.slice(0, size).replace(/[\uD800-\uDBFF]$/, '');
const clean = text => clip(text.trim().replace(/\s+/g, ' '), 120);
const roleOf = e => {
    const role = e.getAttribute('role')?.trim().split(/\s+/)[0];
    if (role) return role;
    switch (e.localName) {
        case 'a': return 'link';
        case 'button': case 'summary': return 'button';
        case 'textarea': return 'textbox';
        case 'select': return e.multiple || e.size > 1 ? 'listbox' : 'combobox';
        case 'img': return 'img';
        case 'h1': case 'h2': case 'h3': case 'h4': case 'h5': case 'h6': return 'heading';
        case 'input':
            if (['checkbox','radio'].includes(e.type)) return e.type;
            if (e.type === 'search') return 'searchbox';
            if (['submit','reset','button','image','file'].includes(e.type)) return 'button';
            if (e.type === 'range') return 'slider';
            if (e.type === 'number') return 'spinbutton';
            return 'textbox';
        default: return e.isContentEditable ? 'textbox' : e.localName;
    }
};
const labelOf = e => {
    const labelled = (e.getAttribute('aria-labelledby') || '').split(/\s+/)
        .map(id => document.getElementById(id)?.innerText || '').join(' ').trim();
    const labels = Array.from(e.labels || [], label => label.innerText).join(' ').trim();
    const buttonValue = e.localName === 'input' && ['button','submit','reset'].includes(e.type) ? e.value : '';
    return clean(labelled || e.getAttribute('aria-label') || labels || (e.isContentEditable ? '' : e.innerText) ||
        e.getAttribute('alt') || e.getAttribute('placeholder') || e.getAttribute('title') || buttonValue || e.getAttribute('name') || '');
};
const visible = e => e.isConnected && !e.closest('[inert],[aria-hidden="true"]') &&
    (e.checkVisibility?.({visibilityProperty:true, opacityProperty:true, contentVisibilityAuto:true}) ?? !!e.getClientRects().length);
const disabled = e => e.matches(':disabled') || !!e.closest('[aria-disabled="true"]');
const inViewport = e => {
    const r = e.getBoundingClientRect();
    return r.bottom > 0 && r.right > 0 && r.top < innerHeight && r.left < innerWidth;
};
"#;

const SNAPSHOT_JS: &str = r#"
const {id, tab, filter, elementLimit, textLimit} = options;
const interactive = 'a[href],button,input:not([type=hidden]),textarea,select,summary,[tabindex],[contenteditable=true],' +
    '[role=button],[role=link],[role=tab],[role=checkbox],[role=radio],[role=menuitem],[role=combobox],[role=switch]';
const selector = filter ? interactive + ',[role],h1,h2,h3,h4,h5,h6,dialog,main,img' : interactive;
const entries = [];
for (const e of document.querySelectorAll(selector)) {
    if (!visible(e)) continue;
    const role = roleOf(e);
    if (filter?.role && role.toLowerCase() !== filter.role.toLowerCase()) continue;
    const label = labelOf(e);
    if (filter?.label) {
        const expected = filter.label.toLowerCase();
        const actual = label.toLowerCase();
        if (filter.exact ? actual !== expected : !actual.includes(expected)) continue;
    }
    entries.push({e, role, label, in_viewport:inViewport(e)});
    if ((filter || elementLimit > 12) && entries.length > elementLimit) break;
}
if (filter && !entries.length) return null;
if (elementLimit === 12 && !filter) entries.sort((a,b) => Number(b.in_viewport) - Number(a.in_viewport));
const kept = entries.slice(0, elementLimit);
const refs = globalThis.tandemSnapshots ??= new Map();
refs.set(id, {url:location.href, entries:kept});
if (refs.size > 16) refs.delete(refs.keys().next().value);
const text = document.body?.innerText || '';
return {
    tab_id:tab, snapshot_id:id, url:location.href, title:clip(document.title, 250),
    ready_state:document.readyState, page_text:clip(text,textLimit),
    text_truncated:text.length > textLimit, elements_truncated:entries.length > elementLimit,
    elements:kept.map(({e, role, label, in_viewport}, index) => ({
        ref:tab + '/' + id + '/' + index, index, role, label, in_viewport, disabled:disabled(e),
        ...(e.matches('input[type=checkbox],input[type=radio]') ? {checked:e.checked} : {}),
    }))
};
"#;

const LOCATE_JS: &str = r#"
const snap = globalThis.tandemSnapshots?.get(options.id);
const entry = snap?.entries[options.index];
const e = entry?.e;
if (!e || snap.url !== location.href || !visible(e) || roleOf(e) !== entry.role || labelOf(e) !== entry.label) {
    return {status:'stale'};
}
if (disabled(e)) return {status:'blocked', reason:'The element is disabled.'};
if (options.typing && (!((e.localName === 'input' && ['text','email','search','tel','url','number','password'].includes(e.type)) ||
    e.localName === 'textarea' || e.isContentEditable) || e.readOnly)) {
    return {status:'blocked', reason:'The element does not accept text.'};
}
e.scrollIntoView({block:'center',inline:'center',behavior:'instant'});
const rect = e.getBoundingClientRect();
const x = (Math.max(0, rect.left) + Math.min(innerWidth, rect.right)) / 2;
const y = (Math.max(0, rect.top) + Math.min(innerHeight, rect.bottom)) / 2;
const hit = document.elementFromPoint(x,y);
if (!hit || !e.contains(hit)) return {status:'blocked', reason:'The element is covered or outside the viewport.'};
return {x,y};
"#;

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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires an installed Chromium browser"]
    fn office_sleeps_and_resumes_without_relaunching() {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let browser = Browser::office(crate::util::find_chrome("").expect("Chromium"), move || { let _ = tx.try_send(()); });
        browser.send(Cmd::Resize(1080, 480, 1.));
        browser.send(Cmd::Office(json!({
            "agents":[{"id":"0","name":"Test","status":"working","kind":"think","label":"Thinking"}],
            "visits":[], "fps":10, "walk":true,
            "layout":{"rooms":1,"items":[{"room":0,"kind":1,"x":2,"y":3,"rotation":1}],
                "meeting":1,"avatar":1,"looks":[1]}
        })));
        let sample = |ms| {
            let until = Instant::now() + Duration::from_millis(ms);
            let mut count = 0;
            while Instant::now() < until {
                let _ = rx.recv_timeout(Duration::from_millis(12));
                let mut v = browser.view.lock().unwrap();
                assert!(v.error.is_empty(), "{}", v.error);
                if v.frame.take().is_some_and(|frame| frame.size == [1080, 480]) {
                    count += 1;
                }
            }
            count
        };
        let start = Instant::now();
        while sample(200) == 0 {
            assert!(start.elapsed() < Duration::from_secs(15), "no office frame");
        }
        browser.send(Cmd::Office(json!({"artist":true,"fps":60})));
        for kind in ["mousePressed", "mouseReleased"] {
            browser.send(Cmd::Mouse {kind,x:1.,y:1.,button:"left",clicks:1,mods:0});
        }
        sample(900);
        let event=browser.view.lock().unwrap().office_events.pop_front();
        assert_eq!(event.unwrap()[1],"floor");
        browser.send(Cmd::Office(json!({"artist":false,"intent":{"dx":0,"dy":1,"run":false}})));
        for fps in [60, 30, 5, 4] {
            if fps == 30 {
                browser.send(Cmd::Office(json!({"walk":false,"view":"overview"})));
                sample(800);
            }
            // Keep the agent seated. Removing it triggers a walk to the exit.
            browser.send(Cmd::Office(json!({"fps":fps})));
            sample(200);
            let frames = sample(1000);
            eprintln!("office cap {fps}: {frames} frames in one second");
            assert!(frames > 0 && frames <= fps + 2);
            if fps == 60 { assert!(frames > 18, "interaction still at the old cap"); }
        }
        sample(2000);
        assert_eq!(sample(700), 0, "renderer kept running without a heartbeat");
        browser.send(Cmd::Office(json!({"fps":10, "view":"overview"})));
        assert!(sample(1200) > 0);
        browser.send(Cmd::Office(json!({"fps":0})));
        sample(400);
        assert_eq!(sample(700), 0);
        browser.close_on_exit();
    }

    #[cfg(windows)]
    #[test]
    fn pending_receive_preserves_partial_office_frame() {
        use std::io::{self, Read, Write};
        struct Stream(u8);
        impl Read for Stream {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                self.0 += 1;
                match self.0 {
                    1 => (&b"\x81\x05he"[..]).read(buf),
                    2 | 3 => Err(io::Error::from_raw_os_error(997)),
                    4 => (&b"llo"[..]).read(buf),
                    _ => Err(io::ErrorKind::ConnectionReset.into()),
                }
            }
        }
        impl Write for Stream {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> { panic!("unexpected write") }
            fn flush(&mut self) -> io::Result<()> { Ok(()) }
        }
        let mut ws = WebSocket::from_raw_socket(Stream(0), tungstenite::protocol::Role::Client, None);
        assert_eq!(read_frame(&mut ws).unwrap(), Message::text("hello"));
        assert!(matches!(read_frame(&mut ws), Err(tungstenite::Error::Io(e)) if e.kind() == io::ErrorKind::ConnectionReset));
    }

    #[test]
    fn addresses() {
        assert_eq!(normalize("example.com/a"), "https://example.com/a");
        assert_eq!(normalize("localhost:5173"), "http://localhost:5173");
        assert_eq!(normalize("rust egui"), "https://www.google.com/search?q=rust%20egui");
        assert_eq!(normalize("https://x.y"), "https://x.y");
        assert_eq!(normalize("javascript:alert(1)"), "https://www.google.com/search?q=javascript%3Aalert%281%29");
    }

    #[test]
    fn element_reference_requires_tab_snapshot_and_index() {
        assert_eq!(element_ref("tab/snapshot/12"), Some(("tab", "snapshot", 12)));
        for invalid in ["12", "tab//12", "/snapshot/12", "tab/snapshot/-1", "tab/snapshot/12/extra"] {
            assert!(element_ref(invalid).is_none(), "{invalid}");
        }
    }

    #[test]
    #[ignore = "requires an installed Chromium browser"]
    fn browser_snapshots_actions_and_waits_on_a_local_fixture() {
        let chrome = crate::util::find_chrome("").expect("test requires a Chromium browser");
        let dir = std::env::temp_dir().join(format!("tandem-browser-test-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let local_page = dir.join("fixture.html");
        let html = r#"<!doctype html><title>Browser fixture</title>
            <button id="first" onclick="statusBox.textContent='Clicked first'">First</button>
            <button onclick="document.getElementById('first').remove(); setTimeout(() => {
                const b = document.createElement('button'); b.textContent = 'Delayed button'; document.body.prepend(b);
            }, 350)">Replace</button>
            <label for="message">Message</label><input id="message" type="text">
            <p role="status" id="status-box">Waiting</p>
            <script>const statusBox = document.getElementById('status-box');</script>"#;
        std::fs::write(&local_page, format!("{html}<p>{}</p>", "Body text ".repeat(500))).unwrap();
        let local_url = format!("file:///{}", local_page.to_string_lossy().replace('\\', "/").replace(' ', "%20"));
        let (tx, rx) = channel();
        let profile = dir.join("profile");
        let browser = std::thread::spawn(move || {
            let mut worker = Worker::launch(chrome, Default::default(), profile, false, None).unwrap();
            worker.run(rx, "about:blank".into(), &|| {}).unwrap();
        });
        let request = |name: &str, args: Value, caller: &str| {
            let (reply, result) = channel();
            assert!(tx.send(Cmd::Tool(name.into(), args, caller.into(), reply)).is_ok());
            result
        };
        let call = |name: &str, args: Value, caller: &str| {
            request(name, args, caller).recv_timeout(Duration::from_secs(12)).unwrap()
        };
        let opened = call("browser_open", json!({"url":local_url}), "first");
        assert_eq!(opened["structured"]["view"], "update", "{opened}");
        let ready = call("browser_wait", json!({"role":"button","label":"First"}), "first");
        assert_eq!(ready["structured"]["elements"][0]["label"], "First", "{ready}");
        let initial = call("browser_read", json!({}), "first");
        let page = &initial["structured"];
        assert_eq!(page["view"], "snapshot", "{initial}");
        assert!(page["page_text"].as_str().unwrap().len() > 1000);
        let first = page["elements"][0]["ref"].as_str().unwrap();
        let replace = page["elements"][1]["ref"].as_str().unwrap();
        let refresh = call("browser_read", json!({}), "second");
        assert_ne!(page["snapshot_id"], refresh["structured"]["snapshot_id"]);
        let clicked = call("browser_click", json!({"element_ref":first}), "first");
        assert_eq!(clicked["structured"]["view"], "update", "{clicked}");
        assert!(clicked["structured"]["page_text"].as_str().unwrap().contains("Clicked first"), "{clicked}");
        assert_eq!(clicked["structured"]["text_truncated"], true);
        // A second agent's legacy element index still refers to that agent's last snapshot.
        let typed = call("browser_type", json!({"element":2,"text":"hello"}), "second");
        assert_eq!(typed["structured"]["status"], "ok", "{typed}");
        let _ = call("browser_click", json!({"element_ref":replace}), "first");
        let gone = call("browser_click", json!({"element_ref":first}), "first");
        assert_eq!(gone["structured"]["status"], "stale_element", "{gone}");
        let waiting = request("browser_wait", json!({"role":"button","label":"does not exist","timeout_ms":1500}), "first");
        let found = call("browser_wait", json!({"role":"button","label":"delayed","exact":false}), "second");
        assert_eq!(found["structured"]["elements"][0]["label"], "Delayed button", "{found}");
        assert!(waiting.try_recv().is_err(), "A different caller can keep using the browser during a wait");
        assert_eq!(waiting.recv_timeout(Duration::from_secs(4)).unwrap()["structured"]["status"], "timeout");
        let new_ref = found["structured"]["elements"][0]["ref"].as_str().unwrap();
        let original_tab = page["tab_id"].as_str().unwrap();
        assert!(tx.send(Cmd::NewTab("about:blank".into())).is_ok());
        let tabs = call("browser_tabs", json!({}), "first");
        assert_eq!(tabs["structured"]["tabs"].as_array().unwrap().len(), 2, "{tabs}");
        let wrong_tab = call("browser_click", json!({"element_ref":new_ref}), "second");
        assert_eq!(wrong_tab["structured"]["status"], "tab_changed", "{wrong_tab}");
        let chosen = call("browser_select_tab", json!({"tab_id":original_tab}), "first");
        assert_eq!(chosen["structured"]["tab_id"], original_tab, "{chosen}");
        let _ = call("browser_open", json!({"url":"about:blank"}), "first");
        let new_page = call("browser_click", json!({"element_ref":new_ref}), "second");
        assert_eq!(new_page["structured"]["status"], "stale_element", "{new_page}");
        drop(tx);
        browser.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
