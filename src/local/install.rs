//! Only fetch published runtimes and model data. Never install repository scripts.
use super::*;
use anyhow::{Context, Result, bail, ensure};
use sha2::{Digest, Sha256};
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Clone, Default, Debug)]
pub struct Status {
    pub message: String,
    pub detail: String,
    pub fraction: Option<f32>,
}
impl From<&str> for Status {
    fn from(message: &str) -> Self {
        Self {
            message: message.into(),
            ..Default::default()
        }
    }
}
pub type Progress = Arc<Mutex<Status>>;

fn phase(status: &Progress, step: u8, detail: &str, within_step: f32) {
    *status.lock().unwrap() = Status {
        message: format!("AirLLM and PyTorch  ·  Step {step} of 4"),
        detail: detail.into(),
        // Steps measure work completed, not elapsed time. Verification is the last step.
        fraction: Some((f32::from(step - 1) + within_step) / 4.0),
    };
}

pub type Cancel = Arc<AtomicBool>;
pub const BUILD: &str = "b13815";
pub fn binary(cpu: bool) -> PathBuf {
    root()
        .join(format!("llama-{BUILD}-{}", if cpu { "cpu" } else { "vulkan" }))
        .join(if cfg!(windows) {
            "llama-server.exe"
        } else {
            "llama-server"
        })
}
pub fn python() -> PathBuf {
    root().join("air-4.0.1").join(if cfg!(windows) {
        "Scripts/python.exe"
    } else {
        "bin/python"
    })
}
fn client() -> Result<reqwest::Client> {
    Ok(reqwest::Client::builder()
        .https_only(true)
        .user_agent("Tandem-local/1")
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(90))
        .build()?)
}
pub fn space(dir: &Path, need: u64) -> Result<()> {
    fs::create_dir_all(dir)?;
    let free = fs2::available_space(dir)?;
    ensure!(
        free >= need,
        "Need {} free here. Only {} available.",
        size(need),
        size(free)
    );
    Ok(())
}
async fn fetch(
    url: &str,
    path: &Path,
    expected: Option<&str>,
    bytes: u64,
    offset: u64,
    total: u64,
    status: &Progress,
    cancel: &Cancel,
) -> Result<()> {
    let mut res = client()?.get(url).send().await?.error_for_status()?;
    let mut file = fs::File::create_new(path)?;
    let mut hash = Sha256::new();
    let mut count = 0;
    while let Some(chunk) = res.chunk().await? {
        ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
        count += chunk.len() as u64;
        ensure!(count <= bytes, "Download exceeded expected size");
        hash.update(&chunk);
        file.write_all(&chunk)?;
        *status.lock().unwrap() = Status {
            message: format!("Downloading  ·  {} of {}", size(offset + count), size(total)),
            detail: String::new(),
            fraction: Some((offset + count) as f32 / total as f32),
        };
    }
    ensure!(count == bytes, "Incomplete download. Please retry.");
    if let Some(digest) = expected {
        ensure!(
            format!("{:x}", hash.finalize()) == digest,
            "Checksum mismatch. The file was discarded."
        );
    }
    file.sync_all()?;
    Ok(())
}

pub async fn llama(cpu: bool, status: Progress, cancel: Cancel) -> Result<()> {
    let (suffix, bytes, sha) = match (std::env::consts::OS, std::env::consts::ARCH, cpu) {
        ("windows", "x86_64", false) => (
            "win-vulkan-x64.zip",
            31229020,
            "c030a95651ca5daf5d8a56636f00d94f67fc97779bd26741fb53b320a956a07b",
        ),
        ("windows", "x86_64", true) => (
            "win-cpu-x64.zip",
            27823951,
            "2c92dcb51639d40a952dacadcb2b14f92a65e2521663626fe9dc83024a391f71",
        ),
        ("linux", "x86_64", false) => (
            "ubuntu-vulkan-x64.tar.gz",
            33069179,
            "715a5c621501890590ccc23770e27d3538c2d058800d3d6482eb9d7d74c041a4",
        ),
        ("linux", "x86_64", true) => (
            "ubuntu-x64.tar.gz",
            24880840,
            "db354ecef7315d0533835cd1c39cbd8ae2fece6976b3e6af6a8f0871075920ec",
        ),
        _ => bail!("Choose a llama-server binary for this platform under Advanced."),
    };
    if binary(cpu).is_file() {
        return Ok(());
    }
    space(&root(), 300_000_000)?;
    let stage = tempfile::tempdir_in(root())?;
    let url = format!("https://github.com/ggml-org/llama.cpp/releases/download/{BUILD}/llama-{BUILD}-bin-{suffix}");
    let archive = stage.path().join(suffix);
    fetch(&url, &archive, Some(sha), bytes, 0, bytes, &status, &cancel).await?;
    *status.lock().unwrap() = "Unpacking llama.cpp…".into();
    let unpack = stage.path().join("bin");
    fs::create_dir(&unpack)?;
    let out = util::quiet(&mut Command::new("tar"))
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(&unpack)
        .output()
        .context("Install tar or select llama-server under Advanced")?;
    ensure!(
        out.status.success(),
        "Could not extract llama.cpp. {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let dest = binary(cpu);
    let name = dest.file_name().unwrap();
    let found = std::iter::once(unpack.clone())
        .chain(fs::read_dir(&unpack)?.flatten().map(|e| e.path()))
        .find(|d| d.join(name).is_file())
        .context("Missing llama-server in release")?;
    fs::rename(found, dest.parent().unwrap())?;
    Ok(())
}

#[derive(Default)]
struct Pip {
    package: String,
    pending: Vec<String>,
    bytes: Option<(u64, u64)>,
}

impl Pip {
    fn line(&mut self, line: &str) {
        let line = line.trim();
        if let Some(names) = line.strip_prefix("Installing collected packages: ") {
            self.pending = names.split(", ").filter(|s| component(s)).map(str::to_owned).collect();
        } else if let Some(values) = line.strip_prefix("Progress ") {
            if let Some((a, b)) = values.split_once(" of ")
                && let (Ok(done), Ok(total)) = (a.parse(), b.parse())
                && done <= total
                && total > 0
            {
                self.bytes = Some((done, total));
            }
        } else if let Some(file) = line
            .strip_prefix("Downloading ")
            .or_else(|| line.strip_prefix("Using cached "))
        {
            // Don't display arbitrary pip output, which can include private registry URLs.
            self.package = file
                .split('-')
                .next()
                .filter(|s| component(s))
                .unwrap_or_default()
                .to_owned();
            self.bytes = None;
        }
    }

    fn update(&self, status: &Progress, site: &Path) {
        if self.pending.is_empty() {
            if !self.package.is_empty() {
                let mut detail = format!("Preparing packages  ·  {}", self.package);
                if let Some((done, total)) = self.bytes {
                    detail = format!("Downloading {}  ·  {} of {}", self.package, size(done), size(total));
                }
                phase(status, 2, &detail, 0.);
            }
            return;
        }
        // pip writes INSTALLER near the end of each wheel installation. Count only
        // the packages in this transaction, not unrelated packages in the venv.
        let installed: std::collections::HashSet<_> = fs::read_dir(site)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|entry| {
                let name = entry.file_name();
                let (package, _) = name.to_str()?.strip_suffix(".dist-info")?.split_once('-')?;
                entry.path().join("INSTALLER").is_file().then(|| normalized(package))
            })
            .collect();
        let mut remaining = self.pending.iter().filter(|s| !installed.contains(&normalized(s)));
        let first = remaining.next();
        let total = self.pending.len();
        let done = total - remaining.count() - usize::from(first.is_some());
        let action = first.map_or_else(
            || "Finishing installation".to_owned(),
            |name| format!("Installing {name}"),
        );
        phase(
            status,
            3,
            &format!("{action}  ·  {done} of {total} packages installed"),
            done as f32 / total as f32,
        );
    }
}

fn normalized(name: &str) -> String {
    name.to_ascii_lowercase().replace(['-', '.'], "_")
}

fn site_packages(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        return dir.join("Lib/site-packages");
    }
    fs::read_dir(dir.join("lib"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path().join("site-packages"))
        .find(|p| p.is_dir())
        .unwrap_or_else(|| dir.join("lib/site-packages"))
}

fn run(cmd: &mut Command, cancel: &Cancel, progress: Option<&Progress>) -> Result<()> {
    use std::io::{BufRead, BufReader};
    ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
    let log = tempfile::tempfile_in(root())?;
    let mut child = util::quiet(cmd)
        .stdout(if progress.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stderr(log.try_clone()?)
        .spawn()
        .context("Python 3 with venv and pip is required. Choose Python under Advanced.")?;
    util::adopt(&child);
    let mut monitor = child.stdout.take().zip(progress).map(|(out, status)| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).split(b'\n').map_while(|line| line.ok()) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        (status, rx, Pip::default(), site_packages(&root().join("air-4.0.1")))
    });
    loop {
        if let Some((status, rx, pip, site)) = &mut monitor {
            for line in rx.try_iter() {
                pip.line(&String::from_utf8_lossy(&line));
            }
            pip.update(status, site);
        }
        if let Some(exit) = child.try_wait()? {
            if !exit.success() {
                use std::io::{Read, Seek, SeekFrom};
                let mut f = log;
                f.seek(SeekFrom::Start(f.metadata()?.len().saturating_sub(1200)))?;
                let mut data = Vec::new();
                f.read_to_end(&mut data)?;
                bail!("Python setup failed. {}", String::from_utf8_lossy(&data));
            }
            return Ok(());
        }
        if cancel.load(Ordering::Relaxed) {
            util::kill_tree(&mut child);
            bail!("Cancelled")
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}
pub fn air(base: &str, status: Progress, cancel: Cancel) -> Result<()> {
    phase(&status, 1, "Creating private Python environment…", 0.);
    space(&root(), 3_000_000_000)?;
    let dir = root().join("air-4.0.1");
    let mut cmd = if base.is_empty() && cfg!(windows) {
        let mut c = Command::new("py");
        let version = if util::hidden(Command::new("py").args(["-3.12", "-V"]))
            .output()
            .is_ok_and(|o| o.status.success())
        {
            "-3.12"
        } else {
            "-3"
        };
        c.arg(version);
        c
    } else {
        Command::new(if base.is_empty() { "python3" } else { base })
    };
    run(cmd.args(["-m", "venv"]).arg(&dir), &cancel, None)?;
    phase(&status, 2, "Checking dependencies and preparing downloads…", 0.);
    // Older bundled pip versions do not support machine-readable byte counts.
    let raw = util::quiet(Command::new(python()).args(["-I", "-m", "pip", "install", "--help"]))
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).contains("raw]"));
    run(
        Command::new(python()).args([
            "-I",
            "-u",
            "-m",
            "pip",
            "install",
            "--progress-bar",
            if raw { "raw" } else { "off" },
            "--disable-pip-version-check",
            "airllm==4.0.1",
            "transformers==4.57.6",
        ]),
        &cancel,
        Some(&status),
    )?;
    phase(&status, 4, "Verifying AirLLM and PyTorch…", 0.);
    run(
        Command::new(python()).args(["-I", "-c", "import torch; from airllm import AutoModel"]),
        &cancel,
        None,
    )?;
    ensure!(!cancel.load(Ordering::Relaxed), "Cancelled");
    fs::write(dir.join("ready"), "4.0.1")?;
    phase(&status, 4, "Ready to load", 1.);
    Ok(())
}

#[derive(Clone, Debug)]
pub struct Package {
    pub repo: String,
    revision: String,
    files: Vec<(String, u64, Option<String>)>,
    pub air: bool,
}
impl Package {
    pub fn bytes(&self) -> u64 {
        self.files.iter().map(|f| f.1).sum()
    }
    pub fn name(&self) -> &str {
        if self.air { &self.repo } else { &self.files[0].0 }
    }
}
fn component(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 200
        && !s.starts_with('.')
        && !s.ends_with('.')
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}
pub async fn inspect(repo: &str, air: bool) -> Result<Vec<Package>> {
    ensure!(
        repo.split('/').count() == 2 && repo.split('/').all(component),
        "Enter a public Hugging Face repository such as Qwen/Qwen2.5-0.5B-Instruct-GGUF."
    );
    let data: Value = client()?
        .get(format!("https://huggingface.co/api/models/{repo}?blobs=true"))
        .send()
        .await?
        .error_for_status()?
        .json()
        .await?;
    let revision = data["sha"]
        .as_str()
        .filter(|s| s.len() == 40 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .context("Missing model revision")?;
    let mut package = Package {
        repo: repo.into(),
        revision: revision.into(),
        air,
        files: vec![],
    };
    let mut result = vec![];
    for entry in data["siblings"].as_array().context("No files listed")? {
        let name = entry["rfilename"].as_str().unwrap_or_default();
        if !component(name) {
            continue;
        }
        let ext = name.to_ascii_lowercase();
        if air {
            if !matches!(
                name,
                "config.json"
                    | "generation_config.json"
                    | "tokenizer.json"
                    | "tokenizer_config.json"
                    | "tokenizer.model"
                    | "special_tokens_map.json"
                    | "added_tokens.json"
                    | "vocab.json"
                    | "merges.txt"
                    | "chat_template.jinja"
                    | "model.safetensors.index.json"
                    | "model.safetensors"
            ) && !(name.starts_with("model-") && name.ends_with(".safetensors"))
            {
                continue;
            }
        } else if !ext.ends_with(".gguf") || ext.contains("-of-") || ext.contains("mmproj") {
            continue;
        }
        let bytes = entry["size"].as_u64().context("Unknown file size")?;
        let digest = entry["lfs"]["sha256"].as_str().map(str::to_owned);
        ensure!(
            bytes < 10_000_000_000_000 && (bytes < 100_000_000 || digest.is_some()),
            "Invalid metadata for {name}"
        );
        package.files.push((name.into(), bytes, digest));
        if !air {
            result.push(package.clone());
            package.files.clear();
        }
    }
    if air
        && package.files.iter().any(|f| f.0.ends_with(".safetensors"))
        && package.files.iter().any(|f| f.0 == "config.json")
    {
        result.push(package)
    }
    ensure!(
        !result.is_empty(),
        "No compatible files. Choose a single-file GGUF repository for llama.cpp or a safetensors checkpoint for AirLLM."
    );
    result.sort_by_key(|p| p.bytes());
    Ok(result)
}
pub async fn download(pkg: Package, folder: PathBuf, status: Progress, cancel: Cancel) -> Result<Model> {
    let total = pkg.bytes();
    space(&folder, total.saturating_mul(if pkg.air { 2 } else { 1 }))?;
    let stage = tempfile::tempdir_in(&folder)?;
    let mut done = 0;
    for (name, bytes, digest) in &pkg.files {
        let url = format!("https://huggingface.co/{}/resolve/{}/{name}", pkg.repo, pkg.revision);
        fetch(
            &url,
            &stage.path().join(name),
            digest.as_deref(),
            *bytes,
            done,
            total,
            &status,
            &cancel,
        )
        .await?;
        done += bytes;
    }
    let dir = folder.join(format!(
        "{}-{}",
        pkg.repo.replace('/', "--"),
        &uuid::Uuid::new_v4().simple().to_string()[..8]
    ));
    let source = if pkg.air {
        stage.path().to_owned()
    } else {
        stage.path().join(pkg.name())
    };
    let mut model = Model::import(&source, pkg.air)?;
    model.path = if pkg.air { dir.clone() } else { dir.join(pkg.name()) };
    if pkg.air {
        model.id = pkg.repo.clone();
    }
    fs::rename(stage.path(), dir)?;
    Ok(model)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pip_progress_tracks_real_packages_and_waits_for_verification() {
        let site = tempfile::tempdir().unwrap();
        let status = Progress::default();
        let mut pip = Pip::default();
        pip.line("  Downloading torch-2.16.0.whl (132 MB)");
        pip.line("Progress 60000000 of 132000000");
        pip.update(&status, site.path());
        let download = status.lock().unwrap().clone();
        assert_eq!(download.fraction, Some(0.25));
        assert!(download.detail.contains("60.0 MB of 132.0 MB"));
        pip.line("Using cached https://example.test/private");
        pip.line("Installing collected packages: huggingface-hub, torch, airllm");
        let mark = |name: &str| {
            let d = site.path().join(format!("{name}-1.0.dist-info"));
            fs::create_dir(&d).unwrap();
            fs::write(d.join("INSTALLER"), "pip").unwrap();
        };
        mark("pip");
        mark("HuggingFace_Hub");
        pip.update(&status, site.path());
        let installing = status.lock().unwrap().clone();
        assert!(installing.detail.contains("Installing torch"));
        assert!(installing.detail.contains("1 of 3"));
        assert!(installing.fraction.unwrap() > 0.5);
        mark("torch");
        mark("airllm");
        pip.update(&status, site.path());
        assert_eq!(status.lock().unwrap().fraction, Some(0.75));
        phase(&status, 4, "Verifying", 0.);
        assert_eq!(status.lock().unwrap().fraction, Some(0.75));
        phase(&status, 4, "Ready", 1.);
        assert_eq!(status.lock().unwrap().fraction, Some(1.));
    }

    #[test]
    fn cached_packages_and_old_pip_need_no_byte_count() {
        let mut pip = Pip::default();
        let status = Progress::default();
        pip.line("Using cached torch-2.16.0.whl (132 MB)");
        pip.line("Progress 0 of 0");
        pip.update(&status, Path::new(""));
        let snapshot = status.lock().unwrap().clone();
        assert!(snapshot.detail.contains("torch"));
        assert!(!snapshot.detail.contains("MB"));
        let cancel = Cancel::new(AtomicBool::new(true));
        let err = run(&mut Command::new("nonexistent-python"), &cancel, Some(&status)).unwrap_err();
        assert_eq!(err.to_string(), "Cancelled");
    }

    #[test]
    #[ignore = "Installs AirLLM and PyTorch in a fresh TANDEM_DATA directory"]
    fn real_air_install() {
        assert!(std::env::var_os("TANDEM_DATA").is_some() && !python().exists());
        let status = Progress::default();
        let report = status.clone();
        let install = std::thread::spawn(move || air("", status, Cancel::default()));
        let mut last = String::new();
        let mut packages = false;
        while !install.is_finished() {
            let state = report.lock().unwrap().clone();
            if state.detail != last {
                println!("{} · {}", state.message, state.detail);
                packages |= state.detail.contains("packages installed");
                last = state.detail;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        install.join().unwrap().unwrap();
        assert!(packages && root().join("air-4.0.1/ready").is_file());
        assert_eq!(report.lock().unwrap().fraction, Some(1.));
    }
}
