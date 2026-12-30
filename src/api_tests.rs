use super::*;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

// Exercise every wire format over HTTP, including the next request after a real Tandem tool result.
fn exchange(agent: Agent, game: bool, cache: bool) {
    let anthropic = agent == Agent::Anthropic;
    let responses = agent == Agent::OpenAI;
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", server.local_addr().unwrap());
    let endpoint = if agent == Agent::CustomApi {
        let mut settings = crate::settings::Settings::default();
        settings.custom_api_urls[0] = format!("{base}/gateway/v1/");
        agent.api().unwrap().configured(&settings)
    } else {
        Provider { agent, name: "Fixture", base: base.into(), env: "TANDEM_FIXTURE" }
    };
    let worker = std::thread::spawn(move || {
        let helpers = if game { 2 } else { 0 };
        for n in 0..2 + helpers {
            let (mut socket, _) = server.accept().unwrap();
            socket.set_read_timeout(Some(Duration::from_secs(8))).unwrap();
            let mut reader = BufReader::new(&socket);
            let mut start = String::new();
            reader.read_line(&mut start).unwrap();
            assert!(start.contains(if anthropic { "POST /messages " } else if responses { "POST /responses " } else if agent == Agent::CustomApi {
                "POST /gateway/v1/chat/completions "
            } else { "POST /chat/completions " }));
            let mut headers = String::new();
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line.trim().is_empty() {
                    break;
                }
                headers.push_str(&line.to_lowercase());
            }
            if anthropic {
                assert!(headers.contains("x-api-key: fixture-token") && headers.contains("anthropic-version:"));
            } else {
                assert!(headers.contains("authorization: bearer fixture-token"));
            }
            let size = headers.lines().find_map(|h| h.strip_prefix("content-length: ")).unwrap().trim().parse().unwrap();
            let mut data = vec![0; size];
            reader.read_exact(&mut data).unwrap();
            let body: Value = serde_json::from_slice(&data).unwrap();
            assert_eq!(body["model"], "fixture-model");
            assert_eq!(body["cache_control"]["type"].as_str(), (anthropic && cache).then_some("ephemeral"));
            let msg = body[if responses { "input" } else { "messages" }].as_array().unwrap().last().unwrap();
            if responses {
                assert_eq!(body["store"], false);
                assert!(body.get("messages").is_none() && body.get("reasoning_effort").is_none());
            }
            if n < helpers {
                assert!(body.get("tools").is_none());
                assert!(msg["content"].as_str().unwrap().contains("Improve the lighting"));
                let response = if anthropic {
                    json!({"content":[{"type":"text","text":"helper finding"}]})
                } else if responses {
                    json!({"status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"helper finding"}]}]})
                } else {
                    json!({"choices":[{"message":{"role":"assistant","content":"helper finding"}}]})
                }.to_string();
                write!(socket,"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{response}",response.len()).unwrap();
                continue;
            }
            let step = n - helpers;
            if step == 0 {
                let text = msg["content"].as_str().unwrap();
                assert!(text.ends_with("hello"));
                assert_eq!(text.matches("helper finding").count(), helpers);
            }
            let response = match (anthropic, step) {
                (true, 0) => {
                    if cache {
                        assert_eq!(body["system"][0]["text"],"system");
                        assert_eq!(body["system"][0]["cache_control"]["type"],"ephemeral");
                    } else {
                        assert_eq!(body["system"],"system");
                    }
                    assert_eq!(body["tools"][0]["name"], "workspace_status");
                    json!({"content":[{"type":"tool_use","name":"workspace_status","id":"call-1","input":{}}]})
                }
                (false, 0) if responses => {
                    assert_eq!(body["instructions"],"system");
                    assert_eq!(body["tools"][0]["type"],"function");
                    assert_eq!(body["tools"][0]["name"],"workspace_status");
                    assert_eq!(body["tools"][0]["strict"],false);
                    assert!(body["tools"][0]["parameters"].is_object());
                    json!({"status":"completed","error":null,"output":[
                        {"type":"reasoning","id":"rs-1","summary":[],"encrypted_content":"sealed"},
                        {"type":"function_call","id":"fc-1","call_id":"call-1","name":"workspace_status","arguments":"{}"}]})
                }
                (false, _) if responses => {
                    let input = body["input"].as_array().unwrap();
                    let kinds: Vec<_> = input.iter().map(|i| i["type"].as_str().unwrap_or("message")).collect();
                    assert_eq!(kinds, ["message", "reasoning", "function_call", "function_call_output"]);
                    assert_eq!(input[1]["encrypted_content"],"sealed");
                    assert_eq!(msg["call_id"],"call-1");
                    assert!(msg["output"].as_str().unwrap().contains("ready"));
                    json!({"status":"completed","output":[{"type":"message","role":"assistant","content":[{"type":"output_text","text":"fixture response"}]}]})
                }
                (false, 0) => {
                    assert_eq!(body["messages"][0]["role"],"system");
                    assert_eq!(body["tools"][0]["function"]["name"],"workspace_status");
                    json!({"choices":[{"message":{"role":"assistant","tool_calls":[{"id":"call-1","type":"function","function":{"name":"workspace_status","arguments":"{}"}}]}}]})
                }
                (true, _) => {
                    assert_eq!(msg["content"][0]["tool_use_id"],"call-1");
                    assert!(msg["content"][0]["content"].as_str().unwrap().contains("ready"));
                    json!({"content":[{"type":"text","text":"fixture response"}]})
                }
                (false, _) => {
                    assert_eq!(msg["tool_call_id"],"call-1");
                    assert!(msg["content"].as_str().unwrap().contains("ready"));
                    json!({"choices":[{"message":{"role":"assistant","content":"fixture response"}}]})
                }
            }.to_string();
            write!(
                socket,
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{response}",
                response.len()
            )
            .unwrap();
        }
    });
    let (tx, rx) = mpsc::channel();
    let tool = crate::hub::tools("w").into_iter().find(|t| t["name"] == "workspace_status").unwrap();
    let turn = Turn { window: 16384,
        cache, provider: endpoint,
        model: "fixture-model".into(),
        system: "system".into(),
        history: vec![], game_briefs: if game { crate::game_dev::briefs("Improve the lighting") } else { vec![] },
        prompt: "hello".into(),
        images: vec![],
        tools: if game { vec![tool, analysis_tool()] } else { vec![tool] },
        session: "test".into(),
        run: 7,
        tx,
    };
    let task = runtime().spawn(async move { turn.run_http("fixture-token").await });
    loop {
        match rx.recv_timeout(Duration::from_secs(12)).unwrap() {
            Msg::ApiTool { run, request } => {
                assert_eq!(run, 7);
                assert_eq!(request.agent, agent);
                assert_eq!(request.tool, "workspace_status");
                request.reply.send(json!({"state":"ready"})).unwrap();
            }
            Msg::Agent { ev: Ev::TextDone { text, .. }, .. } => {
                assert_eq!(text, "fixture response");
                break;
            }
            _ => {}
        }
    }
    runtime().block_on(task).unwrap().unwrap();
    worker.join().unwrap();
}

#[test]
fn openai_uses_responses_so_tools_work_with_reasoning() {
    exchange(Agent::OpenAI, false, true);
    // A custom connection to OpenAI needs it too. Other compatible servers may not offer it.
    let mut custom = Agent::CustomApi.api().unwrap().clone();
    custom.base = "https://api.openai.com/v1".into();
    assert!(custom.wire() == Wire::Responses);
    for provider in PROVIDERS.iter().filter(|p| !matches!(p.agent, Agent::OpenAI | Agent::Anthropic)) {
        assert!(provider.wire() == Wire::Chat, "{}", provider.name);
    }
}

#[test]
fn responses_report_refusals_failures_and_cut_off_replies() {
    let read = |v: Value| parse_reply(&v, Wire::Responses);
    let message = |part: Value| json!({"type":"message","content":[part]});
    let (text, calls, _) = read(json!({"output":[message(json!({"type":"refusal","refusal":"No"}))]})).unwrap();
    assert!(text == "No" && calls.is_empty());
    assert_eq!(read(json!({"status":"failed","error":{"message":"Server trouble"},"output":[]})).unwrap_err(), "Server trouble");
    let call = json!({"type":"function_call","call_id":"c","name":"project_write","arguments":"{\"path\":"});
    let cut = |output: Value| json!({"status":"incomplete","incomplete_details":{"reason":"max_output_tokens"},"output":output});
    assert!(read(cut(json!([call]))).unwrap_err().contains("max_output_tokens"));
    let (text, calls, _) = read(cut(json!([message(json!({"type":"output_text","text":"Half"})), call]))).unwrap();
    assert!(text == "Half" && calls.is_empty(), "a cut-off tool call must not run");
}

#[test]
fn direct_chat_completions_calls_workspace_tool() {
    exchange(Agent::CustomApi, false, true);
    exchange(Agent::JailbrokenAI, false, true);
}
#[test]
fn direct_anthropic_messages_calls_workspace_tool() {
    exchange(Agent::Anthropic, false, true);
    exchange(Agent::Anthropic, false, false);
}

#[test]
fn game_mode_sends_both_analyses_to_the_lead() {
    exchange(Agent::OpenAI, true, true);
    exchange(Agent::Anthropic, true, true);
}

#[test]
fn ten_parallel_helpers_are_scoped_counted_and_bounded() {
    for agent in [Agent::OpenAI, Agent::Anthropic] {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", server.local_addr().unwrap());
        let provider = Provider { agent, name: "fixture", base: base.into(), env: "TEST" };
        let (tx, rx) = mpsc::channel();
        let turn = Turn { window: 16384,
            cache: true, provider, model: "fixture".into(), system: "parent only".into(), history: vec![], game_briefs: vec![],
            prompt: "parent only".into(), images: vec![], tools: vec![analysis_tool()], session: "s".into(), run: 7, tx,
        };
        assert_eq!(analysis_tool()["inputSchema"]["properties"]["briefs"]["maxItems"], 10);
        let worker = std::thread::spawn(move || {
            // Return nothing until all ten requests arrive. Sequential calls cannot pass.
            let mut pending = vec![];
            for _ in 0..10 {
                let (socket, _) = server.accept().unwrap();
                socket.set_read_timeout(Some(Duration::from_secs(6))).unwrap();
                let mut reader = BufReader::new(&socket);
                let mut size = 0;
                loop {
                    let mut line = String::new();
                    assert!(reader.read_line(&mut line).unwrap() > 0);
                    if line.trim().is_empty() { break; }
                    if let Some(len) = line.to_lowercase().strip_prefix("content-length: ") {
                        size = len.trim().parse().unwrap();
                    }
                }
                let mut bytes = vec![0; size];
                reader.read_exact(&mut bytes).unwrap();
                let body: Value = serde_json::from_slice(&bytes).unwrap();
                assert!(body.get("tools").is_none() && !body.to_string().contains("parent only"));
                let brief = &body[if agent == Agent::OpenAI { "input" } else { "messages" }].as_array().unwrap().last().unwrap()["content"];
                let mut response = if agent == Agent::Anthropic {
                    json!({"content":[{"type":"text","text":brief}]})
                } else {
                    json!({"output":[{"type":"message","content":[{"type":"output_text","text":brief}]}]})
                };
                response["usage"] = json!({"input_tokens":12,"output_tokens":3});
                pending.push((socket, response.to_string()));
            }
            for (mut socket, response) in pending.into_iter().rev() {
                write!(socket,"HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{response}",response.len()).unwrap();
            }
        });
        runtime().block_on(async {
            let client = client().unwrap();
            let mut left = crate::engine::MAX_SUBAGENTS;
            let invalid = json!({"briefs":vec!["too many";11]});
            assert!(turn.analyze(&client,"fixture",&invalid,&mut left).await["error"].is_string());
            let args = json!({"briefs":(0..10).map(|i| format!("part {i}")).collect::<Vec<_>>()});
            let results = tokio::time::timeout(Duration::from_secs(10), turn.analyze(&client,"fixture",&args,&mut left)).await.unwrap();
            for i in 0..10 { assert_eq!(results["results"][i]["result"], args["briefs"][i]); }
            assert_eq!(left, 0);
            assert!(turn.analyze(&client,"fixture",&json!({"briefs":["extra"]}),&mut left).await["error"].is_string());
        });
        worker.join().unwrap();
        let (mut active, mut peak, mut usage) = (0, 0, 0);
        for msg in rx.try_iter() {
            match msg {
                Msg::Agent {ev: Ev::Subagent(_, on), ..} => {
                    active += if on {1} else {-1};
                    peak = peak.max(active);
                }
                Msg::Agent {ev: Ev::ApiSpend(_, u), ..} if u.input == 12 && u.output == 3 => usage += 1,
                _ => {}
            }
        }
        assert_eq!((active, peak, usage), (0, 10, 10));
    }
}

#[cfg(windows)]
#[test]
fn vault_round_trip_uses_a_separate_credential() {
    let id = format!("Test/{}", uuid::Uuid::new_v4());
    vault::write(&id, "synthetic-test-value").unwrap();
    let value = vault::read(&id);
    vault::remove(&id).unwrap();
    assert_eq!(value.as_deref(), Some("synthetic-test-value"));
    assert!(vault::read(&id).is_none());
}

#[test]
fn custom_urls_validate_and_separate_destinations() {
    assert_eq!(normalize_base(" https://EXAMPLE.org:443/custom/v1/// ").unwrap(), "https://example.org/custom/v1");
    for local in ["http://localhost:8080/v1", "http://127.0.0.1:5000", "http://[::1]/v1"] {
        assert_eq!(normalize_base(local).unwrap(), local);
    }
    for bad in ["", "file:///test", "http://example.org", "https://user:key@example.org", "https://example.org/?token=x",
        "https://example.org/#test", "https://example.org/v1/chat/completions/", "https://example.org/v1/models"] {
        assert!(normalize_base(bad).is_err(), "{bad}");
    }
    let mut settings = crate::settings::Settings::default();
    let custom = Agent::CustomApi.api().unwrap();
    assert!(custom.configured(&settings).base.is_empty());
    settings.custom_api_urls = ["https://example.org/v1".into(), "https://example.org/v1".into()];
    let original = custom.configured(&settings);
    settings.custom_api_urls[0] = "https://example.org/v2".into();
    assert_eq!(original.base, "https://example.org/v1");
    assert_eq!(custom.configured(&settings).base, "https://example.org/v2");
    assert_eq!(Agent::JailbrokenAI.api().unwrap().configured(&settings).base, "https://jailbrokenai.net/v1");
    #[cfg(windows)]
    {
        assert_ne!(original.credential().unwrap(), custom.configured(&settings).credential().unwrap());
        assert_ne!(original.credential().unwrap(), Agent::CustomApi2.api().unwrap().configured(&settings).credential().unwrap());
        assert_eq!(Agent::OpenAI.api().unwrap().credential().unwrap(), "OPENAI_API_KEY");
    }
}

#[test]
fn routes_are_distinct_and_new_targets_round_trip() {
    for provider in PROVIDERS {
        assert!(provider.slot().is_some() || provider.base.starts_with("https://"));
        assert_eq!(Agent::named(provider.name), Some(provider.agent));
        assert_eq!(provider.agent.author().agent(), Some(provider.agent));
        let t = provider.agent.target();
        assert_eq!(serde_json::from_str::<Target>(&serde_json::to_string(&t).unwrap()).unwrap(), t);
    }
}
