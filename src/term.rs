//! Terminal tabs: a real pseudo-console behind a VT100 screen.
use portable_pty::{CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::num::NonZeroU16;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub struct Term {
    pub title: String,
    pub parser: Arc<Mutex<vt100::Parser>>,
    pub dead: Arc<Mutex<bool>>,
    writer: Arc<Mutex<Box<dyn Write + Send>>>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn portable_pty::Child + Send + Sync>,
    pub size: (u16, u16),
    next_resize: Option<Instant>,
    pub scroll: usize,
    pub sel: Option<((u16, u16), (u16, u16))>,
}

fn nz(n: u16) -> NonZeroU16 {
    NonZeroU16::new(n.max(1)).unwrap()
}

impl Term {
    pub fn open(shell: &str, args: &[&str], cwd: &str, title: &str, wake: impl Fn() + Send + 'static) -> Result<Self, String> {
        let (rows, cols) = (24, 100);
        let pair = native_pty_system()
            .openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })
            .map_err(|e| e.to_string())?;
        let mut parts = shell.split_whitespace();
        // A path with spaces is one program, not a program and its arguments.
        let mut c = if std::path::Path::new(shell).is_file() {
            CommandBuilder::new(shell)
        } else {
            let mut c = CommandBuilder::new(parts.next().unwrap_or(if cfg!(windows) { "powershell.exe" } else { "sh" }));
            c.args(parts);
            c
        };
        c.args(args);
        if shell.to_ascii_lowercase().contains("powershell") || shell.to_ascii_lowercase().contains("pwsh") {
            c.arg("-NoLogo");
        }
        for (k, _) in std::env::vars() {
            if crate::util::is_billing_or_host_var(&k) {
                c.env_remove(&k);
            }
        }
        c.env("TERM", "xterm-256color");
        let home = dirs::home_dir();
        let home_str = home.as_ref().and_then(|h| h.to_str());
        let target = if !cwd.is_empty() && std::path::Path::new(cwd).is_dir() {
            Some(cwd)
        } else if cwd.is_empty() {
            None
        } else {
            home_str
        };
        if let Some(dir) = target {
            c.cwd(dir);
        }
        let child = pair.slave.spawn_command(c).map_err(|e| e.to_string())?;
        let mut reader = pair.master.try_clone_reader().map_err(|e| e.to_string())?;
        let writer = Arc::new(Mutex::new(pair.master.take_writer().map_err(|e| e.to_string())?));
        let w2 = writer.clone();
        let parser = Arc::new(Mutex::new(vt100::Parser::new(nz(rows), nz(cols), 5000)));
        let dead = Arc::new(Mutex::new(false));
        let (p2, d2) = (parser.clone(), dead.clone());
        std::thread::spawn(move || {
            let mut buf = [0u8; 16384];
            while let Ok(n) = reader.read(&mut buf) {
                if n == 0 {
                    break;
                }
                let (row, col) = {
                    let mut p = p2.lock().unwrap();
                    p.process(&buf[..n]);
                    p.screen().cursor_position()
                };
                // Programs (and ConPTY itself, at startup) wait for answers to these queries.
                let has = |q: &[u8]| buf[..n].windows(q.len()).any(|w| w == q);
                let mut answer = String::new();
                if has(b"[6n") {
                    answer += &format!("[{};{}R", row + 1, col + 1);
                }
                if has(b"[c") || has(b"[0c") {
                    answer += "[?1;2c";
                }
                if !answer.is_empty() {
                    let mut w = w2.lock().unwrap();
                    let _ = w.write_all(answer.as_bytes());
                    let _ = w.flush();
                }
                wake();
            }
            *d2.lock().unwrap() = true;
            wake();
        });
        Ok(Self { title: title.into(), parser, dead, writer, master: pair.master, child, size: (rows, cols), next_resize: None, scroll: 0, sel: None })
    }
    pub fn write(&mut self, b: &[u8]) {
        self.scroll = 0;
        let mut w = self.writer.lock().unwrap();
        let _ = w.write_all(b);
        let _ = w.flush();
    }
    /// ConPTY reflows synchronously. Coalesce intermediate sizes and wake for the last one.
    pub fn resize(&mut self, rows: u16, cols: u16) -> Option<Duration> {
        if (rows, cols) == self.size || rows <= 1 || cols <= 4 {
            return None;
        }
        let now = Instant::now();
        if let Some(delay) = self.next_resize.and_then(|deadline| deadline.checked_duration_since(now)) {
            return Some(delay);
        }
        if self.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 }).is_ok() {
            self.parser.lock().unwrap().screen_mut().set_size(nz(rows), nz(cols));
            self.size = (rows, cols);
        }
        self.next_resize = Some(Instant::now() + Duration::from_millis(50));
        None
    }
    pub fn paste(&mut self, t: &str) {
        let bracketed = self.parser.lock().unwrap().screen().bracketed_paste();
        let t = t.replace("\r\n", "\r").replace('\n', "\r").replace('\x1b', "");
        if bracketed {
            self.write(format!("\x1b[200~{t}\x1b[201~").as_bytes());
        } else {
            self.write(t.as_bytes());
        }
    }
    /// What is on screen, for handing to an agent.
    pub fn visible_text(&self) -> String {
        self.parser.lock().unwrap().screen().contents().trim_end().to_string()
    }
    pub fn selected_text(&self) -> Option<String> {
        let ((r1, c1), (r2, c2)) = ordered(self.sel?);
        let p = self.parser.lock().unwrap();
        let t = p.screen().contents_between(r1, c1, r2, c2 + 1);
        (!t.is_empty()).then_some(t)
    }
}
pub fn ordered(s: ((u16, u16), (u16, u16))) -> ((u16, u16), (u16, u16)) {
    if s.0 <= s.1 { s } else { (s.1, s.0) }
}
impl Drop for Term {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rapid_resizes_apply_the_latest_grid_to_the_parser_and_console() {
        let shell = if cfg!(windows) { "cmd.exe" } else { "/bin/sh" };
        let mut term = Term::open(shell, &[], ".", "resize test", || {}).unwrap();
        term.next_resize = Some(Instant::now() + Duration::from_secs(5));
        assert!(term.resize(30, 110).is_some());
        assert!(term.resize(36, 120).is_some());
        assert_eq!(term.size, (24, 100));
        term.next_resize = None;
        assert!(term.resize(36, 120).is_none());
        assert_eq!(term.size, (36, 120));
        assert_eq!(term.parser.lock().unwrap().screen().size(), (nz(36), nz(120)));
        let actual = term.master.get_size().unwrap();
        assert_eq!((actual.rows, actual.cols), (36, 120));
    }

    #[test]
    fn runs_a_command() {
        let (shell, cmd) = if cfg!(windows) {
            ("cmd.exe", &b"echo tan^dem-ok\r"[..])
        } else {
            ("/bin/sh", &b"printf 'tan%s-ok\\n' dem\r"[..])
        };
        let mut t = Term::open(shell, &[], ".", "t", || {}).unwrap();
        t.write(cmd);
        for _ in 0..80 {
            std::thread::sleep(std::time::Duration::from_millis(100));
            if t.visible_text().contains("tandem-ok") {
                return;
            }
        }
        panic!("no output: {}", t.visible_text());
    }
}
