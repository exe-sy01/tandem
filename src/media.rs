use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

pub const EXTS: &[&str] = &[
    "mp3", "wav", "ogg", "oga", "opus", "m4a", "aac", "flac", "mp4", "m4v", "webm", "mov",
];
pub const LIMIT: u64 = 128 * 1024 * 1024;

pub fn mime(path: &Path) -> Option<&'static str> {
    Some(
        match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
            "mp3" => "audio/mpeg",
            "wav" => "audio/wav",
            "ogg" | "oga" | "opus" => "audio/ogg",
            "m4a" => "audio/mp4",
            "aac" => "audio/aac",
            "flac" => "audio/flac",
            "mp4" | "m4v" => "video/mp4",
            "webm" => "video/webm",
            "mov" => "video/quicktime",
            _ => return None,
        },
    )
}

pub fn managed(path: &str) -> Option<&'static str> {
    let p = Path::new(path);
    let id = p.file_stem()?.to_str()?.strip_prefix("media-")?;
    if id.len() != 32
        || !id.bytes().all(|c| c.is_ascii_hexdigit())
        || crate::util::data_dir()
            .join("attachments")
            .join(p.file_name()?)
            .as_os_str()
            != p.as_os_str()
    {
        return None;
    }
    mime(p)
}

pub fn snapshot(root: &Path, name: &str) -> Result<PathBuf, String> {
    let path = crate::api_files::resolve(root, name, false).map_err(|e| e.to_string())?;
    let kind =
        mime(&path).ok_or("Use a supported media extension such as WAV, MP3, MP4 or WebM.")?;
    let mut file = crate::attachments::safe_open(&path)
        .ok_or("Choose a regular media file in this project.")?;
    let size = file.metadata().map_err(|e| e.to_string())?.len();
    if size > LIMIT {
        return Err("Choose a clip up to 128 MiB.".into());
    }
    let mut h = [0u8; 12];
    file.read_exact(&mut h).map_err(|_| "Incomplete clip.")?;
    let valid = match kind {
        "audio/wav" => &h[..4] == b"RIFF" && &h[8..] == b"WAVE",
        "audio/flac" => &h[..4] == b"fLaC",
        "audio/ogg" => &h[..4] == b"OggS",
        "audio/mpeg" | "audio/aac" => &h[..3] == b"ID3" || (h[0] == 255 && h[1] & 224 == 224),
        "video/webm" => h[..4] == [26, 69, 223, 163],
        _ => &h[4..8] == b"ftyp",
    };
    if !valid {
        return Err("The media header does not match this file type.".into());
    }
    let dir = crate::util::data_dir().join("attachments");
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    if !crate::attachments::safe_dir(&dir) {
        return Err("Attachment directory unavailable.".into());
    }
    let dest = dir
        .join(format!("media-{}", uuid::Uuid::new_v4().simple()))
        .with_extension(path.extension().unwrap());
    let mut out = fs::File::create_new(&dest).map_err(|e| e.to_string())?;
    use std::io::Write;
    let result = out
        .write_all(&h)
        .and_then(|_| std::io::copy(&mut file.take(size - 12), &mut out));
    drop(out);
    if result.ok() != Some(size - 12) {
        let _ = fs::remove_file(&dest);
        return Err("Could not copy clip.".into());
    }
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn wav() -> Vec<u8> {
        let mut b = b"RIFF".to_vec();
        b.extend(32036u32.to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        b.extend([1, 0, 1, 0]);
        b.extend(8000u32.to_le_bytes());
        b.extend(8000u32.to_le_bytes());
        b.extend([1, 0, 8, 0]);
        b.extend(b"data");
        b.extend(32000u32.to_le_bytes());
        b.resize(32044, 128);
        b
    }
    #[test]
    fn sharing_is_scoped_and_keeps_a_copy() {
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("sample.wav");
        fs::write(&path, b"not a media file").unwrap();
        assert!(snapshot(d.path(), "sample.wav").is_err());
        fs::write(&path, wav()).unwrap();
        assert!(snapshot(d.path(), "../sample.wav").is_err());
        let copy = snapshot(d.path(), "sample.wav").unwrap();
        fs::remove_file(path).unwrap();
        assert_eq!(fs::read(&copy).unwrap(), wav());
        assert_eq!(managed(copy.to_str().unwrap()), Some("audio/wav"));
        fs::remove_file(copy).unwrap();
        assert!(
            crate::hub::tools("wg")
                .iter()
                .any(|t| t["name"] == "send_media")
        );
        assert!(
            !crate::hub::tools("wb")
                .iter()
                .any(|t| t["name"] == "send_media")
        );
    }

    #[test]
    #[ignore = "Requires local Chromium and TANDEM_VIDEO_FIXTURE"]
    fn playback() {
        use crate::browser::{Browser, Cmd};
        use serde_json::json;
        use std::time::{Duration, Instant};
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("a # 1.wav");
        fs::write(&path, wav()).unwrap();
        for (file, video) in [
            (path, false),
            (
                PathBuf::from(std::env::var("TANDEM_VIDEO_FIXTURE").unwrap()),
                true,
            ),
        ] {
            let b = Browser::media(crate::util::find_chrome("").unwrap(), file, || {});
            let wait = |playing: bool, min: f64| {
                let start = Instant::now();
                let mut last = json!(null);
                loop {
                    let mut v = b.view.lock().unwrap();
                    assert!(v.error.is_empty(), "{}", v.error);
                    v.frame.take();
                    while let Some(s) = v.media_events.pop_front() {
                        assert_eq!(s["error"], 0, "{s}");
                        last = s;
                    }
                    if last["ready"] == true
                        && last["playing"] == playing
                        && last["time"].as_f64().unwrap_or_default() >= min
                    {
                        assert_eq!(last["video"], video);
                        println!("{last} frames {}", v.frame_no);
                        break;
                    }
                    assert!(start.elapsed() < Duration::from_secs(18), "state {last}");
                    drop(v);
                    std::thread::sleep(Duration::from_millis(30));
                }
            };
            b.send(Cmd::Resize(480,270,1.));
            wait(false, 0.);
            b.send(Cmd::Media(json!({"volume":0.25,"loop":true,"play":true})));
            wait(true, 2.);
            b.send(Cmd::Media(json!({"seek":1.0,"play":false})));
            wait(false, 0.95);
            if video {
                assert!(b.view.lock().unwrap().frame_no > 4)
            }
            // Release the playback worker before the fixture directory is removed.
            let view = b.view.clone();
            drop(b);
            let start = Instant::now();
            while view.lock().unwrap().running {
                assert!(start.elapsed() < Duration::from_secs(5), "player did not close");
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }
}
