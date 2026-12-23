//! Local push-to-talk dictation. No agent or MCP process has access to the microphone.
use anyhow::{Context, Result, ensure};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::PathBuf,
    sync::{Arc, Mutex, mpsc},
    time::Duration,
};
use whisper_rs::{FullParams, SamplingStrategy, WhisperContext};

const MODEL: &str = "ggml-base.bin";
const SIZE: usize = 147951465;
const HASH: &str = "60ed5bc3dd14eea856493d334349b405782ddcaf0028d4b5df4088345fba2efe";
pub const LIMIT: usize = 120;

fn path() -> PathBuf {
    crate::util::data_dir().join(MODEL)
}

fn verify(bytes: &[u8]) -> Result<()> {
    ensure!(
        bytes.len() == SIZE && format!("{:x}", Sha256::digest(bytes)) == HASH,
        "Whisper model damaged. Download it again in Add-ons."
    );
    Ok(())
}

fn download(progress: &mpsc::Sender<Event>) -> Result<()> {
    let url = format!("https://huggingface.co/ggerganov/whisper.cpp/resolve/main/{MODEL}");
    let mut data = Vec::with_capacity(SIZE);
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?
        .block_on(async {
            let mut response = reqwest::Client::builder()
                .timeout(Duration::from_secs(600))
                .build()?
                .get(url)
                .send()
                .await?
                .error_for_status()?;
            let mut percent = 0;
            while let Some(chunk) = response.chunk().await? {
                ensure!(
                    data.len() + chunk.len() <= SIZE,
                    "Unexpected Whisper model size"
                );
                data.extend_from_slice(&chunk);
                let n = data.len() * 100 / SIZE;
                if n != percent {
                    percent = n;
                    progress.send(Event::Progress(n))?;
                }
            }
            Ok::<_, anyhow::Error>(())
        })?;
    verify(&data)?;
    let dest = path();
    let tmp = dest.with_extension(uuid::Uuid::new_v4().to_string());
    if let Err(err) = fs::write(&tmp, data).and_then(|_| fs::rename(&tmp, dest)) {
        let _ = fs::remove_file(tmp);
        return Err(err.into());
    }
    Ok(())
}

fn stream<T: cpal::SizedSample + cpal::Sample>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    samples: Arc<Mutex<Vec<f32>>>,
    errors: mpsc::Sender<cpal::StreamError>,
) -> Result<cpal::Stream>
where
    f32: cpal::FromSample<T>,
{
    let channels = config.channels as usize;
    let cap = config.sample_rate.0 as usize * LIMIT;
    Ok(device.build_input_stream(
        config,
        move |input: &[T], _| {
            let mut buf = samples.lock().unwrap();
            let remaining = cap - buf.len();
            buf.extend(input.chunks_exact(channels).take(remaining).map(|frame| {
                frame.iter().map(|x| x.to_sample::<f32>()).sum::<f32>() / channels as f32
            }));
        },
        move |err| {
            let _ = errors.send(err);
        },
        None,
    )?)
}

fn record(events: &mpsc::Sender<Event>, stop: mpsc::Receiver<()>) -> Result<Vec<f32>> {
    let device = cpal::default_host()
        .default_input_device()
        .context("No default microphone found")?;
    let supported = device.default_input_config()?;
    let config = supported.config();
    let rate = config.sample_rate.0 as usize;
    let samples = Arc::new(Mutex::new(Vec::with_capacity(rate * LIMIT)));
    let (tx, errors) = mpsc::channel();
    let mic = match supported.sample_format() {
        cpal::SampleFormat::F32 => stream::<f32>(&device, &config, samples.clone(), tx),
        cpal::SampleFormat::I16 => stream::<i16>(&device, &config, samples.clone(), tx),
        cpal::SampleFormat::U16 => stream::<u16>(&device, &config, samples.clone(), tx),
        fmt => anyhow::bail!("Unsupported microphone format {fmt}"),
    }?;
    mic.play()?;
    events.send(Event::Listening)?;
    let start = std::time::Instant::now();
    while start.elapsed().as_secs() < LIMIT as u64 {
        match stop.recv_timeout(Duration::from_millis(50)) {
            Ok(()) => break,
            Err(mpsc::RecvTimeoutError::Disconnected) => anyhow::bail!("Cancelled"),
            Err(_) => (),
        }
        if let Ok(err) = errors.try_recv() {
            return Err(err.into());
        }
    }
    drop(mic);
    events.send(Event::Processing)?;
    let audio = samples.lock().unwrap();
    Ok(resample(&audio, rate))
}

// Average each input interval before decimating to Whisper's 16 kHz mono format.
fn resample(audio: &[f32], rate: usize) -> Vec<f32> {
    (0..audio.len() * 16000 / rate)
        .map(|i| {
            let start = i * rate / 16000;
            let end = ((i + 1) * rate / 16000).max(start + 1);
            audio[start..end].iter().sum::<f32>() / (end - start) as f32
        })
        .collect()
}

fn transcribe(mut audio: Vec<f32>) -> Result<String> {
    ensure!(
        audio.len() >= 4800 && audio.iter().any(|v| v.abs() > 0.003),
        "No speech detected. Check your microphone and try again."
    );
    audio.resize(audio.len().max(17600), 0.);
    let bytes = fs::read(path()).context("Download Whisper in Add-ons")?;
    verify(&bytes)?;
    whisper_rs::install_logging_hooks();
    let model = WhisperContext::new_from_buffer_with_params(&bytes, Default::default())?;
    drop(bytes);
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(None);
    params.set_n_threads(
        std::thread::available_parallelism().map_or(2, |n| n.get().clamp(1, 4)) as i32,
    );
    params.set_print_progress(false);
    params.set_print_realtime(false);
    params.set_print_timestamps(false);
    params.set_print_special(false);
    let mut state = model.create_state()?;
    state.full(params, &audio)?;
    let mut result = String::new();
    for segment in state.as_iter().filter(|s| s.no_speech_probability() < 0.8) {
        result.push_str(&segment.to_str_lossy()?);
    }
    ensure!(
        !result.trim().is_empty(),
        "No speech detected. Please try again."
    );
    Ok(result.trim().to_owned())
}

enum Event {
    Progress(usize),
    Listening,
    Processing,
    Done(Result<String>),
}

#[derive(Default)]
pub enum Phase {
    #[default]
    Idle,
    Downloading(usize),
    Starting,
    Listening(std::time::Instant),
    Processing,
}

#[derive(Default)]
pub struct Voice {
    pub phase: Phase,
    ready: Option<bool>,
    session: Option<String>,
    events: Option<mpsc::Receiver<Event>>,
    stop: Option<mpsc::Sender<()>>,
}

impl Voice {
    #[cfg(all(test, feature = "harness"))]
    pub fn mock_transcript(&mut self, session: String, text: &str) {
        let (tx, rx) = mpsc::channel();
        tx.send(Event::Done(Ok(text.to_owned()))).unwrap();
        self.session = Some(session);
        self.events = Some(rx);
    }

    pub fn ready(&mut self) -> bool {
        *self
            .ready
            .get_or_insert_with(|| fs::metadata(path()).is_ok_and(|m| m.len() == SIZE as u64))
    }

    pub fn start(&mut self, session: Option<String>) {
        if self.events.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.events = Some(rx);
        self.session = session;
        if self.session.is_none() {
            self.phase = Phase::Downloading(0);
            std::thread::spawn(move || {
                let result = download(&tx).map(|_| String::new());
                let _ = tx.send(Event::Done(result));
            });
        } else {
            self.phase = Phase::Starting;
            let (stop, signal) = mpsc::channel();
            self.stop = Some(stop);
            std::thread::spawn(move || {
                let hint = if cfg!(windows) {
                    "Check the default microphone and Windows microphone permissions"
                } else {
                    "Check your default microphone (PipeWire/PulseAudio/ALSA)"
                };
                let result = record(&tx, signal)
                    .context(hint)
                    .and_then(transcribe);
                let _ = tx.send(Event::Done(result));
            });
        }
    }

    pub fn finish(&mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
            self.phase = Phase::Processing;
        }
    }

    pub fn cancel(&mut self) {
        self.stop = None;
        self.events = None;
        self.session = None;
        self.phase = Phase::Idle;
    }

    pub fn poll(&mut self, active: Option<&str>) -> Option<Result<String>> {
        if self.session.is_some() && self.session.as_deref() != active {
            self.cancel();
        }
        loop {
            match self.events.as_ref()?.try_recv() {
                Ok(Event::Progress(n)) => self.phase = Phase::Downloading(n),
                Ok(Event::Listening) if self.stop.is_some() => {
                    self.phase = Phase::Listening(std::time::Instant::now())
                }
                Ok(Event::Listening) => (),
                Ok(Event::Processing) => self.phase = Phase::Processing,
                Err(mpsc::TryRecvError::Empty) => return None,
                Err(_) => {
                    self.cancel();
                    return Some(Err(anyhow::anyhow!("Voice worker stopped")));
                }
                Ok(Event::Done(r)) => {
                    if self.session.is_none() {
                        self.ready = None;
                    }
                    self.cancel();
                    return Some(r);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn silence_and_resampling() {
        assert_eq!(resample(&[0., 1., 2., 3., 4., 5.], 48000), vec![1., 4.]);
        assert_eq!(resample(&vec![0.; 44100], 44100).len(), 16000);
        assert!(transcribe(vec![0.; 16000]).is_err());
    }

    #[test]
    fn changing_chat_discards_even_a_finished_result() {
        let (tx, rx) = mpsc::channel();
        tx.send(Event::Done(Ok("private".into()))).unwrap();
        let mut voice = Voice {
            session: Some("first".into()),
            events: Some(rx),
            ..Default::default()
        };
        assert!(voice.poll(Some("second")).is_none());
        assert!(voice.events.is_none());
    }

    #[test]
    #[ignore = "Downloads the model and transcribes a local synthetic 16 kHz mono PCM WAV"]
    fn audio_smoke() -> Result<()> {
        let (tx, _rx) = mpsc::channel();
        if !path().exists() {
            download(&tx)?;
        }
        let wav = fs::read(std::env::var("TANDEM_TEST_WAV")?)?;
        let offset = wav.windows(4).position(|v| v == b"data").unwrap() + 8;
        let audio = wav[offset..]
            .chunks_exact(2)
            .map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.)
            .collect();
        let text = transcribe(audio)?;
        println!("{text}");
        assert!(text.to_lowercase().contains("microphone"));
        Ok(())
    }
}
