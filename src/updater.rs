//! The rolling GitHub release keeps the same tag and Cargo version across builds.
//! Windows follows `current`. Linux follows `linux-current`, which GitHub Actions
//! rebuilds from every push to the linux-support branch.
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::{OnceLock, mpsc},
    time::Duration,
};

const REPO: &str = "exe-sy01/tandem";
const TAG: &str = if cfg!(windows) { "current" } else { "linux-current" };
const EXE: &str = if cfg!(windows) { "Tandem.exe" } else { "tandem" };
/// Voice builds have their own download so updating never removes dictation.
const ASSET: &str = if cfg!(windows) {
    "Tandem.exe"
} else if cfg!(feature = "voice") {
    "tandem-linux-x86_64-voice"
} else {
    "tandem-linux-x86_64"
};
pub const SOURCE: &str = if cfg!(windows) {
    "GitHub · exe-sy01/tandem"
} else {
    "GitHub · exe-sy01/tandem · linux-support branch"
};
/// Asks a downloaded Linux build to load and exit, before it replaces this one.
#[cfg(target_os = "linux")]
pub const SELF_CHECK: &str = "--self-check";
const LIMIT: u64 = 150 * 1024 * 1024;

pub fn enabled() -> bool {
    !cfg!(any(debug_assertions, feature = "harness", test))
        && !crate::util::design_preview()
        && std::env::var_os("TANDEM_OFFLINE").is_none()
        && target().is_some()
}

/// The program an update replaces. Remembered from before the first swap, because
/// Linux reports the backup's path for a running program that was renamed.
fn target() -> Option<&'static Path> {
    static EXE_PATH: OnceLock<Option<PathBuf>> = OnceLock::new();
    EXE_PATH
        .get_or_init(|| std::env::current_exe().ok().filter(|p| replaceable(p)))
        .as_deref()
}

fn replaceable(exe: &Path) -> bool {
    if !exe.file_name().is_some_and(|n| n.eq_ignore_ascii_case(EXE)) {
        return false;
    }
    // Only x86-64 builds are published. A folder this user cannot write to, such as
    // /usr/bin, belongs to the package manager.
    #[cfg(target_os = "linux")]
    {
        use std::os::unix::ffi::OsStrExt;
        let Some(dir) = exe
            .parent()
            .and_then(|d| std::ffi::CString::new(d.as_os_str().as_bytes()).ok())
        else {
            return false;
        };
        // SAFETY: dir is a valid NUL-terminated string for the duration of the call.
        cfg!(target_arch = "x86_64") && unsafe { libc::access(dir.as_ptr(), libc::W_OK) } == 0
    }
    #[cfg(not(target_os = "linux"))]
    true
}

#[derive(Deserialize)]
struct Release {
    assets: Vec<Asset>,
    body: Option<String>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    size: u64,
    updated_at: String,
    digest: Option<String>,
    #[serde(skip)]
    notes: String,
}

impl Asset {
    fn hash(&self) -> Result<&str> {
        self.digest
            .as_deref()
            .and_then(|d| d.strip_prefix("sha256:"))
            .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
            .context("Missing GitHub SHA-256 digest")
    }

    fn newer(&self, built: i64, local: &str) -> Result<bool> {
        let uploaded = chrono::DateTime::parse_from_rfc3339(&self.updated_at)?.timestamp();
        Ok(uploaded > built && self.hash()? != local)
    }
}

#[derive(Default)]
enum State {
    #[default]
    Idle,
    Checking,
    Installing,
    Current,
    Available(Asset, String),
    Installed(String, PathBuf),
    Failed(String),
}

#[derive(Default)]
pub struct Updater {
    state: State,
    restart: bool,
    pending: Option<mpsc::Receiver<Result<State>>>,
}

impl Updater {
    pub fn status(&self) -> (&str, Option<&'static str>) {
        let check = Some("Check now");
        match &self.state {
            State::Idle => ("Check the current GitHub release", check),
            State::Checking => ("Checking GitHub…", None),
            State::Installing => ("Downloading and verifying…", None),
            State::Current => ("Tandem is up to date", check),
            State::Available(..) => ("An update is available", Some("Install update")),
            State::Installed(..) if self.restart => {
                ("Restarting when agents finish", Some("Restart later"))
            }
            State::Installed(..) => ("Update installed", Some("Restart now")),
            State::Failed(error) => (error, Some("Retry check")),
        }
    }

    pub fn release_notes(&self) -> Option<&str> {
        match &self.state {
            State::Available(asset, _) => Some(&asset.notes),
            State::Installed(notes, _) => Some(notes),
            _ => None,
        }
    }

    pub fn available(&self) -> bool {
        matches!(self.state, State::Available(..))
    }

    pub fn installed(&self) -> bool {
        matches!(self.state, State::Installed(..))
    }

    pub fn restart_pending(&self) -> bool {
        self.restart && self.installed()
    }

    pub fn toggle_restart(&mut self) {
        if self.installed() {
            self.restart = !self.restart;
        }
    }

    pub fn launch_update(&mut self) -> Result<()> {
        ensure!(self.restart_pending(), "No restart pending");
        self.restart = false;
        // The running image was renamed during installation. Use the verified
        // destination, never the backup or a re-resolved current_exe().
        if let State::Installed(_, exe) = &self.state {
            std::process::Command::new(exe)
                .arg("--after-update")
                .arg(std::process::id().to_string())
                .spawn()?;
        }
        Ok(())
    }

    pub fn start(&mut self, ctx: &egui::Context, install: bool) {
        if self.pending.is_some() || !enabled() {
            return;
        }
        // Only an explicit install from the release notes requests a restart.
        self.restart = install && self.available();
        let previous = std::mem::replace(
            &mut self.state,
            if install {
                State::Installing
            } else {
                State::Checking
            },
        );
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let result = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(anyhow::Error::from)
                .and_then(|rt| {
                    rt.block_on(update(
                        previous,
                        install,
                        target().context("Tandem cannot update itself here")?.to_owned(),
                        env!("TANDEM_BUILT").parse()?,
                    ))
                });
            let _ = tx.send(result);
            ctx.request_repaint();
        });
    }

    pub fn poll(&mut self) -> Option<(String, bool)> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(_) => Err(anyhow::anyhow!("Update worker stopped")),
        };
        self.pending = None;
        self.state = result.unwrap_or_else(|err| State::Failed(format!("Update failed · {err}")));
        match &self.state {
            State::Available(..) => Some((
                "Tandem update available in Settings → General".into(),
                false,
            )),
            State::Installed(..) if self.restart => Some((
                "Update installed. Tandem will restart when agents finish.".into(),
                false,
            )),
            State::Installed(..) => Some((
                "Update installed. Restart from Settings → General when ready.".into(),
                false,
            )),
            State::Failed(error) => Some((error.clone(), true)),
            _ => None,
        }
    }
}

/// The replacement must not load settings or open the store until the old
/// window has run its normal shutdown and released the local services.
#[cfg(target_os = "linux")]
pub fn wait_for_previous_instance() {
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--after-update") {
        return;
    }
    // The previous instance started this one, so this process gets a new parent
    // when it exits. Checking the PID instead could wait forever on a zombie.
    if let Some(pid) = args.next().and_then(|v| v.parse::<u32>().ok()) {
        while std::os::unix::process::parent_id() == pid {
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// The replacement must not load settings or open the store until the old
/// window has run its normal shutdown and released the local services.
#[cfg(windows)]
pub fn wait_for_previous_instance() {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    };
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() != Some("--after-update") {
        return;
    }
    if let Some(pid) = args.next().and_then(|v| v.parse::<u32>().ok())
        && pid != std::process::id()
    {
        // SAFETY: OpenProcess gives us an owned synchronization handle. If the
        // previous instance already exited, there is nothing left to wait for.
        unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if !process.is_null() {
                WaitForSingleObject(process, INFINITE);
                CloseHandle(process);
            }
        }
    }
}

fn fingerprint(path: &Path) -> Result<String> {
    let mut hash = Sha256::new();
    std::io::copy(&mut fs::File::open(path)?, &mut hash)?;
    Ok(format!("{:x}", hash.finalize()))
}

async fn update(
    previous: State,
    install: bool,
    exe: PathBuf,
    built: i64,
) -> Result<State> {
    let client = reqwest::Client::builder()
        .https_only(true)
        .user_agent("Tandem-Updater")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(120))
        .build()?;
    let (asset, local) = match previous {
        State::Available(asset, local) => (asset, local),
        _ => {
            let release = client
                .get(format!(
                    "https://api.github.com/repos/{REPO}/releases/tags/{TAG}"
                ))
                .timeout(Duration::from_secs(20))
                .send()
                .await?
                .error_for_status()?
                .json::<Release>()
                .await?;
            let mut asset = release
                .assets
                .into_iter()
                .find(|a| a.name == ASSET)
                .with_context(|| format!("No {ASSET} on the {TAG} release"))?;
            asset.notes = release
                .body
                .unwrap_or_default()
                .trim()
                .chars()
                .take(16000)
                .collect();
            let local = fingerprint(&exe)?;
            if !asset.newer(built, &local)? {
                return Ok(State::Current);
            }
            (asset, local)
        }
    };
    if !install {
        return Ok(State::Available(asset, local));
    }
    ensure!((1..=LIMIT).contains(&asset.size), "Invalid update size");
    let mut response = client
        .get(format!(
            "https://github.com/{REPO}/releases/download/{TAG}/{ASSET}"
        ))
        .send()
        .await?
        .error_for_status()?;
    let mut staged = tempfile::NamedTempFile::new_in(exe.parent().unwrap())?;
    let mut received = 0;
    while let Some(chunk) = response.chunk().await? {
        received += chunk.len() as u64;
        ensure!(received <= asset.size, "Update exceeds expected size");
        staged.write_all(&chunk)?;
    }
    replace(&exe, staged, &asset, &local, starts)?;
    Ok(State::Installed(asset.notes, exe))
}

/// Shared libraries differ between distributions. Keep the working build if the
/// new one cannot load here.
fn starts(_staged: &Path) -> Result<()> {
    #[cfg(target_os = "linux")]
    {
        let out = std::process::Command::new(_staged)
            .arg(SELF_CHECK)
            .stdin(std::process::Stdio::null())
            .output()
            .context("The new version cannot run on this system")?;
        ensure!(
            out.status.success(),
            "The new version cannot run on this system. {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    Ok(())
}

fn replace(
    exe: &Path,
    staged: tempfile::NamedTempFile,
    asset: &Asset,
    local: &str,
    check: fn(&Path) -> Result<()>,
) -> Result<()> {
    // Temporary files are private and not executable on Unix.
    #[cfg(unix)]
    staged
        .as_file()
        .set_permissions(fs::metadata(exe)?.permissions())?;
    staged.as_file().sync_all()?;
    let staged = staged.into_temp_path();
    ensure!(
        fs::metadata(&staged)?.len() == asset.size && fingerprint(&staged)? == asset.hash()?,
        "Download verification failed"
    );
    ensure!(
        fingerprint(exe)? == local,
        "Tandem changed during the update. Reopen it and try again"
    );
    check(&staged)?;
    // A running program can be renamed. Keep the old image for recovery. Windows
    // cannot overwrite a backup that is still running, so each one gets its own name.
    let backup = exe.with_file_name(if cfg!(windows) {
        format!("Tandem.old.{}.exe", uuid::Uuid::new_v4())
    } else {
        "tandem.old".into()
    });
    fs::rename(exe, &backup)
        .with_context(|| format!("Cannot rename {EXE}. Check folder permissions"))?;
    if let Err(err) = staged.persist_noclobber(exe) {
        if !exe.exists() {
            fs::rename(&backup, exe)
                .with_context(|| format!("Restore {EXE} from {}", backup.display()))?;
        }
        anyhow::bail!("Could not install update: {err}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restart_only_after_install_and_retry_launch_failure() {
        let mut u = Updater {
            state: State::Installing,
            restart: true,
            ..Default::default()
        };
        assert!(!u.restart_pending());
        let dir = tempfile::tempdir().unwrap();
        u.state = State::Installed(String::new(), dir.path().join("missing.exe"));
        assert!(u.restart_pending());
        u.toggle_restart();
        assert!(!u.restart_pending());
        u.toggle_restart();
        assert!(u.launch_update().is_err());
        assert!(!u.restart_pending());
        assert_eq!(u.status().1, Some("Restart now"));
    }

    fn fixture() -> Asset {
        Asset {
            name: ASSET.into(),
            size: 3,
            notes: String::new(),
            updated_at: "2026-12-15T18:32:05Z".into(),
            digest: Some(format!("sha256:{:x}", Sha256::digest(b"new"))),
        }
    }

    #[test]
    fn review_notes_and_report_update_failures() {
        let mut asset = fixture();
        asset.notes = "New compact layout".into();
        let mut updater = Updater {
            state: State::Available(asset, "hash".into()),
            ..Default::default()
        };
        assert_eq!(updater.release_notes(), Some("New compact layout"));
        assert_eq!(updater.status().1, Some("Install update"));
        let (tx, rx) = mpsc::channel();
        updater.pending = Some(rx);
        tx.send(Err(anyhow::anyhow!("test failure"))).unwrap();
        let (message, error) = updater.poll().unwrap();
        assert!(error && message.contains("test failure"));
        assert!(updater.release_notes().is_none());
        assert!(updater.poll().is_none());
    }

    #[test]
    fn rolling_release_requires_newer_upload_and_different_digest() -> Result<()> {
        let mut asset = fixture();
        assert!(asset.newer(0, "old")?);
        assert!(!asset.newer(i64::MAX, "old")?);
        assert!(!asset.newer(0, asset.hash()?)?);
        asset.digest = None;
        assert!(asset.newer(0, "old").is_err());
        Ok(())
    }

    #[test]
    fn verify_before_swap_and_keep_backup() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let exe = dir.path().join(EXE);
        fs::write(&exe, b"old")?;
        let local = fingerprint(&exe)?;
        for (data, expected) in [("bad", local.as_str()), ("ne", &local), ("new", "changed")] {
            let mut file = tempfile::NamedTempFile::new_in(dir.path())?;
            file.write_all(data.as_bytes())?;
            assert!(replace(&exe, file, &fixture(), expected, |_| Ok(())).is_err());
            assert_eq!(fs::read(&exe)?, b"old");
            assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        }
        let mut file = tempfile::NamedTempFile::new_in(dir.path())?;
        file.write_all(b"new")?;
        // A build that cannot start here must leave the working one in place.
        let mut broken = tempfile::NamedTempFile::new_in(dir.path())?;
        broken.write_all(b"new")?;
        assert!(replace(&exe, broken, &fixture(), &local, |_| anyhow::bail!("no")).is_err());
        assert_eq!(fs::read(&exe)?, b"old");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&exe, fs::Permissions::from_mode(0o755))?;
        }
        replace(&exe, file, &fixture(), &local, |_| Ok(()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&exe)?.permissions().mode() & 0o777, 0o755);
        }
        assert_eq!(fs::read(&exe)?, b"new");
        let backup = fs::read_dir(dir.path())?
            .flatten()
            .find(|e| e.path() != exe)
            .unwrap();
        assert_eq!(fs::read(backup.path())?, b"old");
        Ok(())
    }

    #[test]
    fn only_the_installed_program_is_replaceable() -> Result<()> {
        let dir = tempfile::tempdir()?;
        assert!(!replaceable(&dir.path().join("tandem-dev")));
        #[cfg(any(windows, target_arch = "x86_64"))]
        assert!(replaceable(&dir.path().join(EXE)));
        #[cfg(target_os = "linux")]
        assert!(!replaceable(Path::new("/missing/bin/tandem")));
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_build_that_cannot_start_is_refused() -> Result<()> {
        assert!(starts(Path::new("/bin/true")).is_ok());
        assert!(starts(Path::new("/bin/false")).is_err());
        assert!(starts(Path::new("/missing/tandem")).is_err());
        Ok(())
    }

    #[test]
    #[ignore = "downloads the public release into a temporary directory"]
    fn github_round_trip() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let exe = dir.path().join(EXE);
        fs::write(&exe, b"old")?;
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()?;
        let available = rt.block_on(update(State::Idle, false, exe.clone(), 0))?;
        assert!(matches!(available, State::Available(..)));
        assert!(matches!(
            rt.block_on(update(available, true, exe.clone(), 0))?,
            State::Installed(..)
        ));
        assert!(matches!(
            rt.block_on(update(State::Idle, true, exe, 0))?,
            State::Current
        ));
        Ok(())
    }
}
