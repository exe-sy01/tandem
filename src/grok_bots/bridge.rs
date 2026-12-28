//! Temporary HTTPS route for the dedicated Grok Bot report receiver only.
use crate::{api, util};
use anyhow::{Result, anyhow, ensure};
use std::{
    io::{BufRead, BufReader},
    process::{Command, Stdio},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

#[derive(Default, Clone)]
pub struct Status {
    pub url: Option<String>,
    pub message: String,
    pub generation: u32,
}
#[derive(Default)]
pub struct Bridge {
    status: Arc<Mutex<Status>>,
    control: Option<mpsc::Sender<Action>>,
}
enum Action {
    Check,
    Stop,
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.stop()
    }
}
impl Bridge {
    pub fn state(&self) -> Status {
        self.status.lock().unwrap().clone()
    }
    pub fn stop(&mut self) {
        if let Some(tx) = self.control.take() {
            let _ = tx.send(Action::Stop);
        }
        self.status = Default::default();
    }
    pub fn check(&self) {
        if self.control.is_some() {
            self.status.lock().unwrap().message = "Testing return path…".into();
        }
        if let Some(tx) = &self.control {
            let _ = tx.send(Action::Check);
        }
    }
    pub fn start(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        if self.control.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.control = Some(tx);
        let status = self.status.clone();
        status.lock().unwrap().message = "Starting Cloudflare…".into();
        std::thread::spawn(move || {
            let mut generation = 0;
            let update = |url, message: String, generation| {
                *status.lock().unwrap() = Status {
                    url,
                    message,
                    generation,
                };
                wake();
            };
            let mut delay = 5;
            loop {
                let start = Instant::now();
                let run = (|| -> Result<()> {
                    let exe = binary()?;
                    if matches!(
                        rx.try_recv(),
                        Ok(Action::Stop) | Err(mpsc::TryRecvError::Disconnected)
                    ) {
                        return Ok(());
                    }
                    let mut cmd = Command::new(&exe);
                    util::quiet(&mut cmd);
                    cmd.current_dir(exe.parent().unwrap())
                        .args([
                            "tunnel",
                            "--no-autoupdate",
                            "--protocol",
                            "http2",
                            "--metrics",
                            "127.0.0.1:0",
                            "--url",
                            "http://127.0.0.1:47863",
                        ])
                        .stdin(Stdio::null())
                        .stdout(Stdio::null())
                        .stderr(Stdio::piped());
                    // Do not inherit any named tunnel settings from the desktop.
                    for (key, _) in std::env::vars_os() {
                        if key.to_string_lossy().starts_with("TUNNEL_") {
                            cmd.env_remove(key);
                        }
                    }
                    let mut child = cmd
                        .spawn()
                        .map_err(|_| anyhow!("Unable to launch cloudflared"))?;
                    util::adopt(&child);
                    let pipe = child.stderr.take().unwrap();
                    let (found, urls) = mpsc::sync_channel(1);
                    std::thread::spawn(move || {
                        for line in BufReader::new(pipe).lines().map_while(Result::ok) {
                            if let Some(url) = address(&line) {
                                let _ = found.try_send(url);
                            }
                        }
                    });
                    let mut endpoint = None;
                    let mut due = Instant::now() + Duration::from_secs(6);
                    let mut misses = 0;
                    let result = loop {
                        let check = match rx.recv_timeout(Duration::from_millis(300)) {
                            Err(mpsc::RecvTimeoutError::Timeout) => false,
                            Ok(Action::Check) => true,
                            _ => break Ok(()),
                        };
                        if !matches!(child.try_wait(), Ok(None)) {
                            break Err(anyhow!("Cloudflare disconnected"));
                        }
                        if endpoint.is_none() {
                            if let Ok(url) = urls.try_recv() {
                                endpoint = Some(url);
                                due = Instant::now() + Duration::from_secs(6);
                                generation += 1;
                                update(None, "Verifying return path…".into(), generation)
                            } else if start.elapsed() > Duration::from_secs(75) {
                                break Err(anyhow!("No tunnel address"));
                            }
                        }
                        if let Some(url) = &endpoint
                            && (check || Instant::now() >= due)
                        {
                            let test = api::runtime().block_on(probe(url));
                            let ok = test.is_ok();
                            misses = if ok { 0 } else { misses + 1 };
                            if ok {
                                update(
                                    Some(url.clone()),
                                    "Online · HTTPS verified".into(),
                                    generation,
                                )
                            } else {
                                update(
                                    None,
                                    format!("Checking Cloudflare · {}", test.unwrap_err()),
                                    generation,
                                );
                                // DNS propagation can take longer than a minute. Avoid discarding a healthy tunnel too early.
                                if misses >= 30 {
                                    break Err(anyhow!("Return path unavailable"));
                                }
                            }
                            due = Instant::now() + Duration::from_secs(if ok { 60 } else { 4 });
                        }
                    };
                    let _ = child.kill();
                    let _ = child.wait();
                    result
                })();
                let Err(err) = run else { return };
                if start.elapsed() > Duration::from_secs(120) {
                    delay = 5
                }
                update(None, format!("{err} · retrying in {delay}s"), generation);
                match rx.recv_timeout(Duration::from_secs(delay)) {
                    Ok(Action::Check) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                    _ => break,
                }
                delay = (delay * 2).min(120);
            }
        });
    }
}
fn address(line: &str) -> Option<String> {
    let (_, part) = line.split_once("https://")?;
    let (label, _) = part.split_once(".trycloudflare.com")?;
    // Cloudflare also assigns regional names like <random>.z1.trycloudflare.com.
    if label.len() > 230
        || label.split('.').any(|part| {
            part.is_empty()
                || part.len() > 63
                || part.starts_with('-')
                || part.ends_with('-')
                || !part
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
    {
        return None;
    }
    Some(format!("https://{label}.trycloudflare.com{}", super::PATH))
}
// Only resolve the host printed by our own Quick Tunnel. TLS still authenticates the original name.
pub(super) async fn check_client(url: &str) -> Result<reqwest::Client> {
    ensure!(
        address(url).as_deref() == Some(url),
        "Unexpected tunnel host"
    );
    let parsed = reqwest::Url::parse(url)?;
    let host = parsed.host_str().ok_or(anyhow!("No tunnel hostname"))?;
    let build = || {
        reqwest::Client::builder()
            .https_only(true)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(Duration::from_secs(7))
    };
    let local =
        tokio::time::timeout(Duration::from_secs(2), tokio::net::lookup_host((host, 443))).await;
    if matches!(local, Ok(Ok(_))) {
        return Ok(build().build()?);
    }
    let answer: serde_json::Value = build()
        .build()?
        .get("https://cloudflare-dns.com/dns-query")
        .query(&[("type", "A"), ("name", host)])
        .header("Accept", "application/dns-json")
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|_| anyhow!("DNS lookup unavailable"))?
        .json()
        .await
        .map_err(|_| anyhow!("Invalid DNS response"))?;
    let addresses: Vec<std::net::SocketAddr> = answer["Answer"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|r| r["type"] == 1)
        .filter_map(|r| r["data"].as_str()?.parse::<std::net::Ipv4Addr>().ok())
        .filter(|a| {
            !a.is_private() && !a.is_loopback() && !a.is_link_local() && !a.is_unspecified()
        })
        .map(|a| std::net::SocketAddr::new(a.into(), 443))
        .collect();
    ensure!(!addresses.is_empty(), "Waiting for Cloudflare DNS");
    Ok(build().resolve_to_addrs(host, &addresses).build()?)
}
async fn probe(url: &str) -> Result<()> {
    let client = check_client(url).await?;
    let nonce = uuid::Uuid::new_v4().to_string();
    let r = client
        .post(url)
        .header("x-tandem-check", &nonce)
        .body("check")
        .send()
        .await
        .map_err(|err| anyhow!("{}", err.without_url()))?;
    ensure!(
        r.status().as_u16() == 204
            && r.headers()
                .get("x-tandem-check")
                .is_some_and(|v| v == nonce.as_str()),
        "HTTP {} · no matching response",
        r.status()
    );
    Ok(())
}
#[cfg(windows)]
fn binary() -> Result<std::path::PathBuf> {
    use sha2::{Digest, Sha256};
    use std::io::Write;
    let dir = util::data_dir().join("bridge");
    std::fs::create_dir_all(&dir)?;
    let path = dir.join("cloudflared-2026.12.2.exe");
    let valid = |data: &[u8]| {
        format!("{:x}", Sha256::digest(data))
            == "6957105acaf646bd45a85f651057bde93738a7124dc41d6324f8abfe530a7264"
    };
    if !path.exists() {
        let bytes=api::runtime().block_on(async{
 let client=reqwest::Client::builder().https_only(true).timeout(Duration::from_secs(120)).build()?;
 client.get("https://github.com/cloudflare/cloudflared/releases/download/2026.12.2/cloudflared-windows-amd64.exe").send().await?.error_for_status()?.bytes().await
 }).map_err(|_|anyhow!("Cloudflare download failed"))?;
        ensure!(valid(&bytes), "Cloudflare download checksum mismatch");
        let mut tmp = tempfile::NamedTempFile::new_in(&dir)?;
        tmp.write_all(&bytes)?;
        tmp.persist_noclobber(&path)?;
    }
    ensure!(
        valid(&std::fs::read(&path)?),
        "Cloudflare helper checksum mismatch"
    );
    Ok(path)
}
/// Linux uses the installed cloudflared, so the distribution keeps it verified and updated.
#[cfg(not(windows))]
fn binary() -> Result<std::path::PathBuf> {
    util::which("cloudflared")
        .ok_or_else(|| anyhow!("Install cloudflared and add it to PATH to use the automatic bridge"))
}

#[test]
fn only_recognise_quick_tunnel() {
    assert_eq!(
        address(" INF | https://a-b-12.trycloudflare.com |").unwrap(),
        "https://a-b-12.trycloudflare.com/tandem/grok-report"
    );
    assert!(address("https://a-b-12.z1.trycloudflare.com").is_some());
    assert!(address("https://example.com/.trycloudflare.com").is_none());
}
