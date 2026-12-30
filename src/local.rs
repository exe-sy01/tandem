//! Local inference is serialized so two chats cannot evict each other's model.
use crate::{model::ModelInfo, util};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
pub mod install;
pub mod performance;
mod stream;
pub use stream::generate;

pub fn root() -> PathBuf {
    util::data_dir().join("local")
}
pub fn size(bytes: u64) -> String {
    if bytes < 1_000_000_000 {
        format!("{:.1} MB", bytes as f64 / 1e6)
    } else {
        format!("{:.2} GB", bytes as f64 / 1e9)
    }
}

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Model {
    pub id: String,
    pub path: PathBuf,
    pub air: bool,
    pub bytes: u64,
}
impl Model {
    pub fn import(path: &Path, air: bool) -> Result<Self> {
        let path = std::path::absolute(path)?;
        let bytes = if air {
            ensure!(
                path.join("config.json").is_file()
                    && (path.join("model.safetensors").is_file()
                        || path.join("model.safetensors.index.json").is_file()),
                "Choose a Hugging Face folder with config.json and safetensors weights."
            );
            fs::read_dir(&path)?
                .flatten()
                .filter(|e| e.path().extension().is_some_and(|x| x == "safetensors"))
                .filter_map(|e| e.metadata().ok())
                .map(|m| m.len())
                .sum()
        } else {
            use std::io::Read;
            let mut file = fs::File::open(&path)?;
            let mut head = [0; 4];
            file.read_exact(&mut head)?;
            ensure!(&head == b"GGUF", "Choose a GGUF model for llama.cpp.");
            file.metadata()?.len()
        };
        ensure!(bytes > 0, "No weights found");
        let id = path
            .file_name()
            .context("Missing model name")?
            .to_string_lossy()
            .into_owned();
        Ok(Self { id, path, air, bytes })
    }
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub library: Vec<Model>,
    pub folder: PathBuf,
    pub air: bool,
    pub cpu: bool,
    pub server: String,
    pub python: String,
    pub air_python: String,
    pub context: u32,
    pub idle_minutes: u32,
    pub threads: u32,
    pub layers: i32,
    pub tools: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            library: vec![],
            folder: PathBuf::new(),
            air: false,
            cpu: false,
            server: String::new(),
            python: String::new(),
            air_python: String::new(),
            context: 8192,
            idle_minutes: 0, threads: 0, layers: -1,
            tools: false,
        }
    }
}
impl Config {
    pub fn dir(&self) -> PathBuf {
        if self.folder.as_os_str().is_empty() {
            root().join("models")
        } else {
            self.folder.clone()
        }
    }
    pub fn program(&self, air: bool) -> PathBuf {
        match air {
            true if !self.air_python.is_empty() => PathBuf::from(&self.air_python),
            true => install::python(),
            false if !self.server.is_empty() => PathBuf::from(&self.server),
            false => install::binary(self.cpu),
        }
    }
    pub fn ready(&self, air: bool) -> bool {
        self.program(air).is_file() && (!air || !self.air_python.is_empty() || root().join("air-4.0.1/ready").is_file())
    }
    pub fn add(&mut self, mut model: Model) -> String {
        if let Some(m) = self.library.iter().find(|m| m.path == model.path) {
            return m.id.clone();
        }
        let stem = model.id.clone();
        let mut n = 2;
        while self.library.iter().any(|m| m.id == model.id) {
            model.id = format!("{stem} ({n})");
            n += 1;
        }
        let id = model.id.clone();
        self.library.push(model);
        id
    }
    pub fn list(&self) -> Vec<ModelInfo> {
        self.library
            .iter()
            .map(|m| ModelInfo {
                id: m.id.clone(),
                name: m.id.clone(),
                desc: format!("{} · {}", if m.air { "AirLLM" } else { "llama.cpp" }, size(m.bytes)),
                ..Default::default()
            })
            .collect()
    }
    pub fn tools_for(&self, id: &str) -> bool {
        self.tools && self.library.iter().any(|m| m.id == id && !m.air)
    }
    pub fn spec(&self, id: &str) -> Result<Spec, String> {
        let model = self
            .library
            .iter()
            .find(|m| m.id == id)
            .ok_or("Choose an installed model in Settings › Local models or the composer.")?;
        if !self.ready(model.air) {
            return Err(format!(
                "Install {} in Settings › Local models.",
                if model.air { "AirLLM" } else { "llama.cpp" }
            ));
        }
        Ok(Spec {
            model: model.clone(),
            program: self.program(model.air),
            context: self.context.clamp(2048, 131072),
            threads:self.threads.min(256), layers:self.layers.clamp(-1,999),
            cpu: self.cpu,
        })
    }
}
#[derive(Clone, PartialEq)]
pub struct Spec {
    model: Model,
    program: PathBuf,
    context: u32,
    threads:u32, layers:i32,
    cpu: bool,
}
struct Server {
    last_used:Instant,
    spec: Spec,
    child: Child,
    url: String,
    key: String,
    log: fs::File,
    _auth: tempfile::NamedTempFile,
}
impl Drop for Server {
    fn drop(&mut self) {
        if self.spec.model.air && matches!(self.child.try_wait(), Ok(None)) {
            // Windows virtual environments may put a launcher in front of Python.
            util::kill_tree(&mut self.child);
        } else {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        *STATUS.lock().unwrap() = None;
    }
}
pub struct Connection {
    pub url: String,
    pub key: String,
    pub completed: bool,
    lease: tokio::sync::MutexGuard<'static, Option<Server>>,
}
impl Drop for Connection {
    fn drop(&mut self) {
        // A stopped AirLLM request may still be computing its first token.
        if let Some(s)=self.lease.as_mut(){s.last_used=Instant::now();}
        if !self.completed && self.lease.as_ref().is_some_and(|s| s.spec.model.air) {
            self.lease.take();
        }
    }
}
static SERVER: tokio::sync::Mutex<Option<Server>> = tokio::sync::Mutex::const_new(None);
static STATUS: Mutex<Option<(String, String)>> = Mutex::new(None);
pub fn status() -> Option<(String, String)> {
    if let Ok(mut s) = SERVER.try_lock()
        && s.as_mut().is_some_and(|s| s.child.try_wait().ok().flatten().is_some())
    {
        s.take();
    }
    STATUS.lock().unwrap().clone()
}
pub fn release_idle(minutes:u32){
    if minutes>0 && let Ok(mut slot)=SERVER.try_lock()
        && slot.as_ref().is_some_and(|s|s.last_used.elapsed().as_secs()>=u64::from(minutes)*60){
        slot.take();
    }
}
pub fn unload() -> bool {
    if let Ok(mut s) = SERVER.try_lock() {
        s.take();
        true
    } else {
        false
    }
}
pub fn http() -> Result<reqwest::Client, reqwest::Error> {
    reqwest::Client::builder()
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .connect_timeout(Duration::from_secs(3))
        .timeout(Duration::from_secs(7200))
        .build()
}
fn launch(spec: Spec) -> Result<Server> {
    use std::io::Write;
    ensure!(
        spec.model.path.exists(),
        "Model is missing. Import it again in Local models."
    );
    fs::create_dir_all(root())?;
    let port = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port()
        .to_string();
    let key = uuid::Uuid::new_v4().simple().to_string();
    let mut auth = tempfile::NamedTempFile::new_in(root())?;
    writeln!(auth, "{key}")?;
    let mut cmd = Command::new(&spec.program);
    let ctx = spec.context.to_string();
    let layers=spec.layers.to_string();
    if spec.model.air {
        cmd.args(["-I", "-u", "-c", include_str!("local/air.py")])
            .arg(&spec.model.path)
            .arg(&port)
            .arg(&ctx)
            .arg(auth.path())
            .env("HF_HUB_OFFLINE", "1")
            .env("HF_HUB_DISABLE_TELEMETRY", "1");
    } else {
        cmd.args(["--host", "127.0.0.1", "--port", &port, "--api-key-file"])
            .arg(auth.path())
            .arg("--model")
            .arg(&spec.model.path)
            .args([
                "--alias",
                "tandem",
                "--ctx-size",
                &ctx,
                "--parallel",
                "1",
                "--jinja",
                "--no-webui",
                "--no-warmup",
                "--n-gpu-layers",
                if spec.cpu { "0" } else if spec.layers<0 {"auto"} else { &layers },
            ]);
        if spec.threads>0 {cmd.arg("--threads").arg(spec.threads.to_string());}
        #[cfg(target_os = "linux")]
        if let Some(parent) = spec.program.parent() {
            cmd.env(
                "LD_LIBRARY_PATH",
                std::env::join_paths(
                    std::iter::once(parent.to_owned()).chain(
                        std::env::split_paths(&std::env::var_os("LD_LIBRARY_PATH").unwrap_or_default())
                            .filter(|p| !p.as_os_str().is_empty()),
                    ),
                )?,
            );
        }
    }
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::process::CommandExt;
        // Only signal-safe operations between fork and exec.
        unsafe {
            cmd.pre_exec(|| {
                if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL) == 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            });
        }
    }
    let log = tempfile::tempfile_in(root())?;
    let child = util::quiet(&mut cmd)
        .current_dir(root())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(log.try_clone()?)
        .spawn()
        .context("Could not launch the local runtime")?;
    util::adopt(&child);
    *STATUS.lock().unwrap() = Some((spec.model.id.clone(), "Loading…".into()));
    Ok(Server {
        last_used:Instant::now(),
        spec,
        child,
        url: format!("http://127.0.0.1:{port}/v1"),
        key,
        log,
        _auth: auth,
    })
}
pub async fn connect(spec: Spec) -> Result<Connection> {
    let mut slot = SERVER.lock().await;
    if !slot
        .as_mut()
        .is_some_and(|s| s.spec == spec && matches!(s.child.try_wait(), Ok(None)))
    {
        slot.take();
        let mut server = launch(spec)?;
        let client = http()?;
        let started = Instant::now();
        loop {
            if server.child.try_wait()?.is_some() {
                use std::io::{Read, Seek, SeekFrom};
                server
                    .log
                    .seek(SeekFrom::Start(server.log.metadata()?.len().saturating_sub(1000)))?;
                let mut bytes = vec![];
                server.log.read_to_end(&mut bytes)?;
                anyhow::bail!(
                    "Runtime exited during loading. {}",
                    String::from_utf8_lossy(&bytes).replace(&server.key, "[redacted]")
                )
            }
            if let Ok(r) = client
                .get(format!("{}/models", server.url))
                .bearer_auth(&server.key)
                .timeout(Duration::from_secs(2))
                .send()
                .await
                && r.status().is_success()
                && let Ok(v) = r.json::<Value>().await
                && v["data"][0]["id"] == "tandem"
            {
                break;
            }
            ensure!(
                started.elapsed().as_secs() < if server.spec.model.air { 7200 } else { 600 },
                "Local model took too long to load."
            );
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        *STATUS.lock().unwrap() = Some((server.spec.model.id.clone(), "Ready".into()));
        *slot = Some(server);
    }
    let server = slot.as_ref().unwrap();
    Ok(Connection {
        url: server.url.clone(),
        key: server.key.clone(),
        completed: true,
        lease: slot,
    })
}

#[cfg(test)]
mod tests;
