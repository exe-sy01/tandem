//! MCP servers the user set up for one agent, offered to the others too, so every agent has the
//! same tools. Their settings, keys included, go only to the agent programs on this PC, as the
//! user's own config already does; Tandem never shows them.
use serde_json::{Map, Value, json};
use std::sync::atomic::{AtomicBool, Ordering};

/// Follows the setting; agents read it when they start a chat.
pub static ON: AtomicBool = AtomicBool::new(true);

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// Names Codex already has in its own config, which it keeps.
pub fn codex_has() -> Vec<String> {
    let p = dirs::home_dir().map(|h| h.join(".codex").join("config.toml"));
    let t = p.and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    t.lines()
        .filter_map(|l| l.trim().strip_prefix("[mcp_servers.")?.strip_suffix(']').map(|n| n.trim_matches('"').to_string()))
        .filter(|n| !n.contains('.'))
        .collect()
}

/// Servers from Claude's and Cursor's own config files: name, and the entry as written there.
pub fn servers() -> Vec<(String, Value)> {
    let mut out: Vec<(String, Value)> = vec![];
    let Some(home) = dirs::home_dir() else { return out };
    for p in [home.join(".claude.json"), home.join(".cursor").join("mcp.json")] {
        let v: Value = std::fs::read(&p).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        for (name, c) in v["mcpServers"].as_object().into_iter().flatten() {
            // The first file to name it wins, and Tandem's own bridge is added separately.
            // Unity's CLI does what a Unity MCP server does, for fewer tokens.
            let unity = name.to_ascii_lowercase().contains("unity") && crate::util::unity_cli().is_some();
            if name != "tandem" && !unity && valid_name(name) && !out.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) && c.is_object() {
                out.push((name.clone(), c.clone()));
            }
        }
    }
    out
}

fn valid_name(n: &str) -> bool {
    !n.is_empty() && n.len() < 64 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn pairs(m: &Value) -> Vec<Value> {
    m.as_object().into_iter().flatten().filter_map(|(k, v)| v.as_str().map(|v| json!({"name":k,"value":v}))).collect()
}
fn url(c: &Value) -> Option<&str> {
    c["url"].as_str().or(c["serverUrl"].as_str())
}

/// As an Agent Client Protocol session wants it.
pub fn to_acp(name: &str, c: &Value) -> Option<Value> {
    match url(c) {
        Some(u) => {
            let kind = if c["type"] == "sse" { "sse" } else { "http" };
            Some(json!({"type":kind,"name":name,"url":u,"headers":pairs(&c["headers"])}))
        }
        None => {
            let cmd = c["command"].as_str()?;
            let args: Vec<&str> = c["args"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
            Some(json!({"name":name,"command":cmd,"args":args,"env":pairs(&c["env"])}))
        }
    }
}

/// As a Codex config override wants it.
pub fn to_codex(c: &Value) -> Option<Value> {
    match url(c) {
        Some(u) => {
            let mut v = json!({"url":u});
            if let Some(h) = c["headers"].as_object().filter(|h| !h.is_empty()) {
                v["http_headers"] = Value::Object(h.clone());
            }
            Some(v)
        }
        None => {
            let mut v = Map::new();
            v.insert("command".into(), json!(c["command"].as_str()?));
            if let Some(a) = c["args"].as_array() {
                v.insert("args".into(), Value::Array(a.clone()));
            }
            if let Some(e) = c["env"].as_object().filter(|e| !e.is_empty()) {
                v.insert("env".into(), Value::Object(e.clone()));
            }
            Some(Value::Object(v))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn each_agent_gets_its_own_form() {
        let local = json!({"command":"node","args":["s.js"],"env":{"K":"v"}});
        let web = json!({"type":"http","url":"https://x/mcp","headers":{"Authorization":"t"}});
        assert_eq!(to_acp("a", &local).unwrap(), json!({"name":"a","command":"node","args":["s.js"],"env":[{"name":"K","value":"v"}]}));
        assert_eq!(to_acp("w", &web).unwrap()["headers"][0]["name"], "Authorization");
        assert_eq!(to_codex(&local).unwrap(), json!({"command":"node","args":["s.js"],"env":{"K":"v"}}));
        assert_eq!(to_codex(&web).unwrap(), json!({"url":"https://x/mcp","http_headers":{"Authorization":"t"}}));
        assert!(to_acp("x", &json!({})).is_none());
        assert!(!valid_name("a b") && valid_name("repowise-rpf9-explorer"));
    }
}
