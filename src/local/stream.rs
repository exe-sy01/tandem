use super::*;
use anyhow::bail;
use serde_json::json;

#[derive(Default)]
struct Reply {
    text: String,
    calls: Vec<Value>,
    finished: bool,
    tokens: usize,
}
impl Reply {
    fn event(&mut self, v: &Value, mut emit: impl FnMut(&str)) -> Result<()> {
        if let Some(e) = v["error"]["message"].as_str() {
            bail!("{}", crate::util::clip(e, 600))
        }
        let choice = &v["choices"][0];
        let delta = &choice["delta"];
        if let Some(text) = delta["content"].as_str().filter(|s| !s.is_empty()) {
            self.text.push_str(text);
            self.tokens += 1;
            emit(text);
        }
        for part in delta["tool_calls"].as_array().into_iter().flatten() {
            let i = part["index"].as_u64().context("Missing tool index")? as usize;
            ensure!(i <= self.calls.len() && i < 64, "Invalid tool index");
            if i == self.calls.len() {
                self.calls.push(json!({"type":"function","function":{}}));
            }
            let call = &mut self.calls[i];
            if let Some(id) = part["id"].as_str() {
                call["id"] = json!(id)
            }
            for key in ["name", "arguments"] {
                if let Some(piece) = part["function"][key].as_str() {
                    let old = call["function"][key].as_str().unwrap_or("");
                    call["function"][key] = json!(format!("{old}{piece}"));
                }
            }
        }
        if let Some(reason) = choice["finish_reason"].as_str() {
            ensure!(
                matches!(reason, "tool_calls" | "stop") || (reason == "length" && self.calls.is_empty()),
                "Local response was cut short. No partial tool calls were run."
            );
            self.finished = true;
        }
        Ok(())
    }
    fn finish(self) -> Result<Value> {
        ensure!(self.finished, "Local stream ended before the reply was complete.");
        let mut m = json!({"role":"assistant","content":self.text});
        if !self.calls.is_empty() {
            ensure!(
                self.calls
                    .iter()
                    .all(|c| c["id"].is_string() && c["function"]["arguments"].is_string()),
                "Incomplete local tool call"
            );
            m["tool_calls"] = json!(self.calls);
        }
        Ok(json!({"choices":[{"message":m}]}))
    }
}
pub async fn generate(
    client: &reqwest::Client,
    url: &str,
    key: &str,
    mut body: Value,
    mut emit: impl FnMut(&str),
) -> Result<Value> {
    body["stream"] = json!(true);
    body["model"] = json!("tandem");
    body["stream_options"] = json!({"include_usage":true});
    let mut res = client
        .post(format!("{url}/chat/completions"))
        .bearer_auth(key)
        .json(&body)
        .send()
        .await?;
    if !res.status().is_success() {
        let code = res.status();
        let v = res.json::<Value>().await.unwrap_or_default();
        bail!(
            "Local model {code} · {}",
            util::clip(
                v["error"]["message"]
                    .as_str()
                    .unwrap_or("Check the context size and model compatibility."),
                600
            )
        )
    }
    let mut buf = vec![];
    let mut total = 0;
    let mut reply = Reply::default();
    let mut first = None;
    let mut rate = None;
    while let Some(chunk) = res.chunk().await? {
        total += chunk.len();
        ensure!(total <= 32_000_000, "Local response too large");
        buf.extend_from_slice(&chunk);
        while let Some(end) = buf.iter().position(|c| *c == b'\n') {
            let line: Vec<_> = buf.drain(..=end).collect();
            let Some(data) = std::str::from_utf8(&line)?.trim().strip_prefix("data:") else {
                continue;
            };
            if data.trim() == "[DONE]" {
                let mut value=reply.finish()?;
                value["rate"]=json!(rate);
                return Ok(value);
            }
            let v: Value = serde_json::from_str(data)?;
            reply.event(&v, &mut emit)?;
            if reply.tokens > 0 {
                let elapsed = first.get_or_insert_with(Instant::now).elapsed().as_secs_f32();
                if let Some(r) = v["timings"]["predicted_per_second"].as_f64() {
                    rate = Some(r as f32)
                }
                if let Some((_, s)) = STATUS.lock().unwrap().as_mut() {
                    *s = if let Some(r) = rate {
                        format!("{r:.1} tokens/s")
                    } else if elapsed > 0.25 {
                        format!("~{:.1} chunks/s", (reply.tokens - 1) as f32 / elapsed)
                    } else {
                        "Generating…".into()
                    };
                }
            }
        }
    }
    reply.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fragmented_calls_require_complete_stream() {
        let mut r = Reply::default();
        for d in [
            json!({"index":0,"id":"abc","function":{"name":"project_read","arguments":"{\"path\":"}}),
            json!({"index":0,"function":{"arguments":"\"a\"}"}}),
        ] {
            r.event(&json!({"choices":[{"delta":{"tool_calls":[d]}}]}), |_| {})
                .unwrap();
        }
        assert!(
            r.event(&json!({"choices":[{"finish_reason":"length"}]}), |_| {})
                .is_err()
        );
        assert_eq!(r.calls[0]["function"]["arguments"], r#"{"path":"a"}"#);
        assert!(r.finish().is_err());
    }
}
