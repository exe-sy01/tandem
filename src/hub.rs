//! The bridge that lets each agent reach the other and the built-in browser.
//!
//! Agents launch `tandem --mcp-bridge` as a stdio MCP server. It forwards tool calls to the
//! running app over a loopback socket, authenticated by a token made fresh on each launch.
use crate::model::*;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};

pub struct HubReq {
    pub session: String,
    pub agent: Agent,
    pub tool: String,
    pub args: Value,
    pub reply: Sender<Value>,
}

pub struct Hub {
    pub port: u16,
    pub token: String,
}

impl Hub {
    pub fn start(tx: Sender<Msg>) -> std::io::Result<Self> {
        let l = TcpListener::bind(("127.0.0.1", 0))?;
        let port = l.local_addr()?.port();
        let token = format!("{}{}", uuid::Uuid::new_v4().simple(), uuid::Uuid::new_v4().simple());
        let t2 = token.clone();
        std::thread::spawn(move || {
            for c in l.incoming().flatten() {
                let (tx, token) = (tx.clone(), t2.clone());
                std::thread::spawn(move || serve(c, tx, &token));
            }
        });
        Ok(Self { port, token })
    }

    /// Server entry for one agent in one session.
    pub fn entry(&self, session: &str, agent: Agent, peer: bool, browser: bool) -> Value {
        let exe = std::env::current_exe().map(|p| p.to_string_lossy().to_string()).unwrap_or_default();
        json!({
            "command": exe, "args": ["--mcp-bridge"],
            "env": {
                "TANDEM_PORT": self.port.to_string(), "TANDEM_TOKEN": self.token, "TANDEM_SESSION": session,
                "TANDEM_AGENT": agent.name(), "TANDEM_TOOLS": format!("{}{}", if peer {"p"} else {""}, if browser {"b"} else {""}),
            }
        })
    }
}

fn serve(mut c: TcpStream, tx: Sender<Msg>, token: &str) {
    let mut line = String::new();
    {
        let Ok(r) = c.try_clone() else { return };
        let _ = c.set_read_timeout(Some(std::time::Duration::from_secs(10)));
        if BufReader::new(r.take(2_000_000)).read_line(&mut line).is_err() {
            return;
        }
    }
    let Ok(v) = serde_json::from_str::<Value>(&line) else { return };
    if v["token"].as_str() != Some(token) {
        return;
    }
    let (rtx, rrx): (Sender<Value>, Receiver<Value>) = channel();
    let req = HubReq {
        session: v["session"].as_str().unwrap_or("").into(),
        agent: if v["agent"] == "Claude" { Agent::Claude } else { Agent::Codex },
        tool: v["tool"].as_str().unwrap_or("").into(),
        args: v["args"].clone(),
        reply: rtx,
    };
    if tx.send(Msg::Hub(req)).is_err() {
        return;
    }
    let out = rrx.recv().unwrap_or_else(|_| json!({"error":"Cancelled"}));
    let _ = writeln!(c, "{out}");
}

pub fn tools(which: &str) -> Vec<Value> {
    let t = |name: &str, desc: &str, props: Value, req: &[&str], ro: bool| {
        json!({"name":name,"description":desc,"inputSchema":{"type":"object","properties":props,"required":req},
               "annotations":{"readOnlyHint":ro,"destructiveHint":false}})
    };
    let mut v = vec![];
    if which.contains('p') {
        v.push(t("ask_partner", "Ask the other AI agent in this workspace and wait for its reply. Use it for a second opinion, a review, or to hand over a piece of work. Your partner sees the conversation so far.", json!({"message":{"type":"string"}}), &["message"], false));
        v.push(t("tell_partner", "Leave a note for the other AI agent. It is delivered with their next turn and does not wait for a reply.", json!({"message":{"type":"string"}}), &["message"], false));
        v.push(t("read_conversation", "Read recent messages in this shared session, from the user and both agents.", json!({"limit":{"type":"integer"}}), &[], true));
    }
    if which.contains('b') {
        v.push(t("browser_open", "Open a URL in the built-in browser the user is watching, and return the page text.", json!({"url":{"type":"string"}}), &["url"], false));
        v.push(t("browser_read", "Read the current page: title, URL, visible text, and numbered interactive elements.", json!({}), &[], true));
        v.push(t("browser_click", "Click an element by its number from browser_read.", json!({"element":{"type":"integer"}}), &["element"], false));
        v.push(t("browser_type", "Type into an element by its number from browser_read.", json!({"element":{"type":"integer"},"text":{"type":"string"},"submit":{"type":"boolean"}}), &["element","text"], false));
        v.push(t("browser_scroll", "Scroll the page by pixels. Positive is down.", json!({"dy":{"type":"integer"}}), &["dy"], false));
        v.push(t("browser_back", "Go back one page.", json!({}), &[], false));
        v.push(t("browser_screenshot", "Take a picture of the current page.", json!({}), &[], true));
        v.push(t("browser_console", "Read recent console messages from the current page.", json!({}), &[], true));
    }
    v
}

/// Entry point of `tandem --mcp-bridge`.
pub fn bridge_main() {
    let env = |k: &str| std::env::var(k).unwrap_or_default();
    let (port, token, session, agent, which) =
        (env("TANDEM_PORT"), env("TANDEM_TOKEN"), env("TANDEM_SESSION"), env("TANDEM_AGENT"), env("TANDEM_TOOLS"));
    let port: u16 = port.parse().unwrap_or(0);
    let out = Arc::new(Mutex::new(std::io::stdout()));
    let say = |out: &Arc<Mutex<std::io::Stdout>>, v: Value| {
        let mut o = out.lock().unwrap();
        let _ = writeln!(o, "{v}");
        let _ = o.flush();
    };
    for line in std::io::stdin().lock().lines() {
        let Ok(line) = line else { break };
        let Ok(v) = serde_json::from_str::<Value>(&line) else { continue };
        let id = v["id"].clone();
        if id.is_null() {
            continue;
        }
        match v["method"].as_str().unwrap_or("") {
            "initialize" => {
                let pv = v["params"]["protocolVersion"].as_str().unwrap_or("2025-06-18").to_string();
                say(&out, json!({"jsonrpc":"2.0","id":id,"result":{"protocolVersion":pv,"capabilities":{"tools":{}},
                    "serverInfo":{"name":"tandem","version":env!("CARGO_PKG_VERSION")}}}));
            }
            "ping" => say(&out, json!({"jsonrpc":"2.0","id":id,"result":{}})),
            "tools/list" => say(&out, json!({"jsonrpc":"2.0","id":id,"result":{"tools":tools(&which)}})),
            "tools/call" => {
                let (name, args) = (v["params"]["name"].as_str().unwrap_or("").to_string(), v["params"]["arguments"].clone());
                let known = tools(&which).iter().any(|t| t["name"] == name.as_str());
                let (out, token, session, agent) = (out.clone(), token.clone(), session.clone(), agent.clone());
                std::thread::spawn(move || {
                    let r = if known {
                        forward(port, json!({"token":token,"session":session,"agent":agent,"tool":name,"args":args}))
                    } else {
                        json!({"error":"Unknown tool"})
                    };
                    let mut content = vec![];
                    if let Some(i) = r["image"].as_str() {
                        content.push(json!({"type":"image","data":i,"mimeType":"image/jpeg"}));
                    }
                    let err = r["error"].as_str();
                    if let Some(t) = err.or(r["text"].as_str()) {
                        content.push(json!({"type":"text","text":t}));
                    }
                    let mut o = out.lock().unwrap();
                    let _ = writeln!(o, "{}", json!({"jsonrpc":"2.0","id":id,"result":{"content":content,"isError":err.is_some()}}));
                    let _ = o.flush();
                });
            }
            _ => say(&out, json!({"jsonrpc":"2.0","id":id,"error":{"code":-32601,"message":"Not supported"}})),
        }
    }
}

fn forward(port: u16, v: Value) -> Value {
    let go = || -> std::io::Result<Value> {
        let mut c = TcpStream::connect(("127.0.0.1", port))?;
        writeln!(c, "{v}")?;
        let mut l = String::new();
        BufReader::new(c).read_line(&mut l)?;
        Ok(serde_json::from_str(&l).unwrap_or_else(|_| json!({"error":"Tandem closed the connection"})))
    };
    go().unwrap_or_else(|_| json!({"error":"Tandem is not running"}))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn token_is_required_and_calls_round_trip() {
        let (tx, rx) = channel();
        let h = Hub::start(tx).unwrap();
        let bad = forward(h.port, json!({"token":"nope","session":"s","agent":"Claude","tool":"tell_partner","args":{}}));
        assert!(bad["error"].is_string());
        assert!(rx.try_recv().is_err());
        std::thread::spawn(move || {
            if let Ok(Msg::Hub(r)) = rx.recv() {
                assert_eq!((r.session.as_str(), r.agent), ("s", Agent::Codex));
                r.reply.send(json!({"text": r.args["message"]})).unwrap();
            }
        });
        let ok = forward(h.port, json!({"token":h.token,"session":"s","agent":"ChatGPT","tool":"tell_partner","args":{"message":"hi"}}));
        assert_eq!(ok["text"], "hi");
    }
    #[test]
    fn tools_follow_settings() {
        assert!(tools("").is_empty());
        assert!(tools("p").iter().all(|t| !t["name"].as_str().unwrap().starts_with("browser")));
    }
}
