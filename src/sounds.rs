//! Short, locally synthesized interface sounds. Events are coalesced per UI pass.
use crate::settings::Settings;
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cue {
    Provider,
    Failure,
    Approval,
    Question,
    Session,
    Plan,
    Task,
    Review,
    Update,
    Artifact,
    Reply,
    Tool,
    Helper,
    Correction,
    Info,
}
use Cue::*;

impl Cue {
    // Priority order also prevents simultaneous sounds from stacking.
    pub const ALL: [Self; 15] = [
        Provider, Failure, Approval, Question, Session, Plan, Task, Review, Update, Artifact,
        Reply, Tool, Helper, Correction, Info,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Provider => "API and connection errors",
            Failure => "Other errors",
            Approval => "Permission request",
            Question => "Planning question",
            Session => "Session request",
            Plan => "Plan ready",
            Task => "Delegated task complete",
            Review => "Command to review",
            Update => "Update available or installed",
            Artifact => "Artifact saved",
            Reply => "Reply complete",
            Tool => "Tool failed",
            Helper => "Subagent finished",
            Correction => "Correction accepted",
            Info => "Other notifications",
        }
    }
    pub fn enabled(self, s: &Settings) -> bool {
        s.sound_choices
            .get(&format!("{self:?}"))
            .copied()
            .unwrap_or(match self {
                Approval | Question | Session | Plan | Review | Provider | Failure => {
                    s.attention_sound
                }
                Reply => s.completion_sound,
                _ => false,
            })
    }
    pub fn error(message: &str, api: bool) -> Self {
        if api || source(message).is_some() {
            Provider
        } else {
            Failure
        }
    }

    // Fundamental, sweep in Hz/s, decay length, second resonance, delayed echo.
    fn voice(self) -> (f32, f32, f32, f32, f32) {
        match self {
            Provider => (465., -770., 0.39, 1.49, 0.148),
            Failure => (306., -470., 0.30, 1.73, 0.095),
            Approval => (790., 265., 0.28, 2.02, 0.123),
            Question => (552., 1570., 0.32, 1.98, 0.),
            Session => (615., -400., 0.22, 2.32, 0.105),
            Plan => (660., 360., 0.42, 2.50, 0.082),
            Task => (810., -590., 0.235, 1.54, 0.07),
            Review => (475., 985., 0.27, 2.33, 0.114),
            Update => (577., 670., 0.38, 2.64, 0.176),
            Artifact => (1010., -1560., 0.20, 2.06, 0.),
            Reply => (680., -320., 0.265, 1.50, 0.),
            Tool => (245., -750., 0.16, 2.83, 0.),
            Helper => (900., 415., 0.16, 2.15, 0.),
            Correction => (805., -1750., 0.12, 1.98, 0.),
            Info => (526., 0., 0.18, 2.01, 0.),
        }
    }
    fn render(self) -> Vec<u8> {
        const HZ: u32 = 44100;
        let (base, slope, duration, ratio, echo) = self.voice();
        let n = ((duration + echo) * HZ as f32).ceil() as u32;
        let bytes = n * 2;
        let mut wav = Vec::with_capacity(44 + bytes as usize);
        wav.extend(b"RIFF");
        wav.extend((36 + bytes).to_le_bytes());
        wav.extend(b"WAVEfmt ");
        wav.extend(16u32.to_le_bytes());
        wav.extend([1, 0, 1, 0]);
        wav.extend(HZ.to_le_bytes());
        wav.extend((HZ * 2).to_le_bytes());
        wav.extend([2, 0, 16, 0]);
        wav.extend(b"data");
        wav.extend(bytes.to_le_bytes());
        let strike = |time: f32, pitch: f32| {
            if !(0.0..duration).contains(&time) {
                return 0.;
            }
            let u = time / duration;
            let envelope = (time * 240.).min(1.) * (1. - u).powi(3);
            let phase = std::f32::consts::TAU * pitch * time * (base + 0.5 * slope * time);
            envelope * (phase.sin() + 0.26 * (phase * ratio).sin() * (1. - u))
        };
        for frame in 0..n {
            let t = frame as f32 / HZ as f32;
            let repeat = if echo == 0. {
                0.
            } else {
                0.68 * strike(t - echo, if slope < 0. { 0.84 } else { 1.17 })
            };
            wav.extend(((9500. * (strike(t, 1.) + repeat)) as i16).to_le_bytes());
        }
        wav
    }

    pub fn play(self) {
        #[cfg(windows)]
        {
            use windows_sys::Win32::Media::Audio::{
                PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT,
            };
            static WAV: [OnceLock<Vec<u8>>; Cue::ALL.len()] =
                [const { OnceLock::new() }; Cue::ALL.len()];
            let data = WAV[self as usize].get_or_init(|| self.render());
            // SND_MEMORY reads RIFF bytes. The static buffer outlives async playback.
            unsafe {
                PlaySoundW(
                    data.as_ptr().cast(),
                    std::ptr::null_mut(),
                    SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
                );
            }
        }
        #[cfg(unix)]
        {
            use std::io::Write;
            // Render once per cue and cache the WAV in a temporary file.
            static WAV: [OnceLock<Option<std::path::PathBuf>>; Cue::ALL.len()] =
                [const { OnceLock::new() }; Cue::ALL.len()];
            let Some(path) = WAV[self as usize]
                .get_or_init(|| {
                    let path = std::env::temp_dir().join(format!(
                        "tandem-cue-{}-{}.wav",
                        std::process::id(),
                        self as usize
                    ));
                    std::fs::File::create(&path)
                        .and_then(|mut f| f.write_all(&self.render()))
                        .ok()
                        .map(|_| path)
                })
                .as_ref()
            else {
                return;
            };
            // First available player: PipeWire, PulseAudio, ALSA, or afplay on macOS.
            static PLAYER: OnceLock<Option<&'static str>> = OnceLock::new();
            let Some(player) = PLAYER
                .get_or_init(|| {
                    ["pw-play", "paplay", "aplay", "afplay"]
                        .into_iter()
                        .find(|p| crate::util::which(p).is_some())
                })
                .as_ref()
            else {
                return;
            };
            let mut cmd = std::process::Command::new(player);
            if *player == "aplay" {
                cmd.arg("-q");
            }
            cmd.arg(path)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null());
            if let Ok(mut child) = cmd.spawn() {
                // Reap the player when it exits so zombies do not accumulate.
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
            }
        }
    }
}

pub fn source(text: &str) -> Option<&'static str> {
    let message = text.to_ascii_lowercase();
    let has = |items: &[&str]| items.iter().any(|s| message.contains(s));
    if has(&[
        "unauthorized",
        "invalid api key",
        "authentication",
        "api_key",
        "401 ",
        "http 403",
        "invalid key",
    ]) {
        Some("API authentication")
    } else if has(&[
        "rate limit",
        "rate_limit",
        "429 ",
        "quota",
        "billing",
        "insufficient credit",
        "out of credits",
    ]) {
        Some("Provider limit")
    } else if has(&[
        "connection refused",
        "network error",
        "dns error",
        "connection reset",
        "error sending request",
        "timed out connecting",
    ]) {
        Some("Connection error")
    } else if has(&[
        "api error",
        "api request",
        "http 5",
        "http 4",
        "bad gateway",
        "service unavailable",
        "provider returned",
        "endpoint returned",
    ]) {
        Some("API error")
    } else {
        None
    }
}

#[derive(Default)]
pub struct Queue(u16);
impl Queue {
    pub fn push(&mut self, c: Cue) {
        self.0 |= 1 << (c as usize);
    }
    pub fn take(&mut self, s: &Settings) -> Option<Cue> {
        let bits = std::mem::take(&mut self.0);
        if bits == 0 || s.mute_sounds {
            return None;
        }
        Cue::ALL
            .into_iter()
            .find(|c| bits & (1 << (*c as usize)) != 0 && c.enabled(s))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distinct_bounded_pcm_and_mute() {
        let mut sounds = std::collections::HashSet::new();
        let mut s = Settings::default();
        let mut q = Queue::default();
        for c in Cue::ALL {
            let wav = c.render();
            assert_eq!(&wav[..4], b"RIFF");
            assert_eq!(
                u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize,
                wav.len() - 44
            );
            assert!(wav.len() < 60000 && wav[44..].iter().any(|b| *b != 0));
            assert!(sounds.insert(wav));
            s.sound_choices.insert(format!("{c:?}"), true);
            q.push(c);
            assert_eq!(q.take(&s), Some(c));
            s.sound_choices.insert(format!("{c:?}"), false);
            q.push(c);
            assert_eq!(q.take(&s), None);
        }
        s.sound_choices.clear();
        q.push(Approval);
        q.push(Provider);
        assert_eq!(q.take(&s), Some(Provider));
        s.mute_sounds = true;
        q.push(Failure);
        assert_eq!(q.take(&s), None);
        s.mute_sounds = false;
        assert_eq!(q.take(&s), None);
        assert_eq!(source("HTTP 429 rate limit"), Some("Provider limit"));
        assert_eq!(source("could not save local changes"), None);
    }
}
