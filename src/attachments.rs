//! Image blocks for providers that accept inline image bytes. Codex uses localImage.
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{ImageFormat, ImageReader, codecs::jpeg::JpegEncoder, imageops::FilterType};
use serde_json::{Value, json};
use std::{fs, io::Cursor, path::Path};

#[derive(Clone, Copy)]
pub enum Format { Anthropic, Acp, ChatCompletions, Responses }

/// Build the whole list before sending. An unreadable attachment must never
/// silently turn a visual request into a text-only prompt.
pub fn blocks(paths: &[String], format: Format) -> Result<Vec<Value>, String> {
    paths.iter().map(|path| {
        let (mime, bytes) = prepare(path)
            .map_err(|e| format!("Message not sent. Could not prepare image {}: {e}", crate::util::base_name(path)))?;
        let data = STANDARD.encode(bytes);
        Ok(match format {
            Format::Anthropic => json!({"type":"image","source":{"type":"base64","media_type":mime,"data":data}}),
            Format::Acp => json!({"type":"image","mimeType":mime,"data":data}),
            Format::ChatCompletions => json!({"type":"image_url","image_url":{"url":format!("data:{mime};base64,{data}")}}),
            Format::Responses => json!({"type":"input_image","image_url":format!("data:{mime};base64,{data}")}),
        })
    }).collect()
}

pub(crate) fn prepare(path: &str) -> anyhow::Result<(&'static str, Vec<u8>)> {
    let bytes = std::fs::read(path)?;
    let format = image::guess_format(&bytes)?;
    let mut reader = ImageReader::with_format(Cursor::new(&bytes), format);
    let mut limits = image::Limits::default();
    limits.max_alloc = Some(256 * 1024 * 1024);
    reader.limits(limits);
    let decoded = reader.decode()?;
    let longest = decoded.width().max(decoded.height());
    if bytes.len() < 5_000_000 && longest <= 8000
        && matches!(format, ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::Gif | ImageFormat::WebP) {
        return Ok((format.to_mime_type(), bytes));
    }

    // Keep the original on disk. Try full resolution first so UI labels stay
    // readable. A smaller transmission copy also leaves room for base64.
    let rgb = if decoded.color().has_alpha() {
        let mut pixels = decoded.to_rgba8();
        for pixel in pixels.pixels_mut() {
            let alpha = pixel[3] as u16;
            if alpha < 255 {
                for c in &mut pixel.0[..3] {
                    *c = (255 - ((255 - *c as u16) * alpha + 127) / 255) as u8;
                }
            }
        }
        image::DynamicImage::ImageRgba8(pixels).into_rgb8()
    } else {
        decoded.into_rgb8()
    };
    let mut rgb = image::DynamicImage::ImageRgb8(rgb);
    for (side, quality) in [(8000, 92), (4096, 86), (3072, 84), (2048, 82), (1280, 80)] {
        if rgb.width().max(rgb.height()) > side {
            rgb = rgb.resize(side, side, FilterType::Triangle);
        }
        let mut jpeg = Vec::new();
        JpegEncoder::new_with_quality(&mut jpeg, quality).encode_image(&rgb)?;
        if jpeg.len() <= 3_700_000 { return Ok(("image/jpeg", jpeg)); }
    }
    anyhow::bail!("Image remains too large. Crop it or send a smaller copy.")
}

pub(crate) fn safe_dir(dir: &Path) -> bool {
    let Ok(meta) = dir.symlink_metadata() else { return false };
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        if meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 { return false; }
    }
    meta.is_dir()
}

/// The caller must first authorize the project or chat path. Read from
/// the returned handle so the final link check and the read use the same file.
pub(crate) fn safe_open(path: &Path) -> Option<fs::File> {
    if !safe_dir(path.parent()?) || !path.symlink_metadata().ok()?.is_file() {
        return None;
    }
    #[cfg(windows)]
    {
        use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
        use windows_sys::Win32::Storage::FileSystem::*;
        let file = fs::OpenOptions::new().read(true).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT).open(path).ok()?;
        let mut info = BY_HANDLE_FILE_INFORMATION::default();
        // SAFETY: file owns a live handle and info is valid writable storage for that handle's metadata.
        let ok = unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) };
        (ok != 0 && info.nNumberOfLinks == 1 && info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT | FILE_ATTRIBUTE_DIRECTORY) == 0)
            .then_some(file)
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let file = fs::File::open(path).ok()?;
        let meta = file.metadata().ok()?;
        let entry = path.symlink_metadata().ok()?;
        (meta.is_file() && meta.nlink() == 1 && meta.dev() == entry.dev() && meta.ino() == entry.ino()).then_some(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn inline_formats_preserve_small_images_and_fail_the_whole_message_on_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("screenshot.png");
        image::RgbImage::new(32, 17).save(&path).unwrap();
        let original = std::fs::read(&path).unwrap();
        let file = path.to_string_lossy().into_owned();
        let files = vec![file.clone()];
        let data = STANDARD.encode(original);
        assert_eq!(blocks(&files, Format::Anthropic).unwrap()[0]["source"]["data"], data);
        assert_eq!(blocks(&files, Format::Acp).unwrap()[0]["data"], data);
        assert_eq!(blocks(&files, Format::ChatCompletions).unwrap()[0]["image_url"]["url"], format!("data:image/png;base64,{data}"));
        assert_eq!(blocks(&files, Format::Responses).unwrap()[0]["image_url"], format!("data:image/png;base64,{data}"));
        let broken = dir.path().join("broken.png");
        std::fs::write(&broken, b"not a PNG").unwrap();
        for format in [Format::Anthropic, Format::Acp, Format::ChatCompletions, Format::Responses] {
            let error = blocks(&[file.clone(), broken.to_string_lossy().into_owned()], format).unwrap_err();
            assert!(error.contains("broken.png") && error.contains("not sent"));
        }
        std::fs::remove_file(path).unwrap();
        assert!(blocks(&files, Format::Anthropic).is_err());
    }

    #[test]
    fn oversized_screenshot_is_sent_at_original_aspect_ratio() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("large.png");
        let mut state = 1234u32;
        let rgb = image::RgbImage::from_fn(2000, 1000, |_, _| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            let [_, r, g, b] = state.to_le_bytes();
            image::Rgb([r,g,b])
        });
        rgb.save(&path).unwrap();
        let source = std::fs::read(&path).unwrap();
        assert!(source.len() >= 5_000_000);
        let payload = blocks(&[path.to_string_lossy().into_owned()], Format::Anthropic).unwrap();
        assert_eq!(payload[0]["source"]["media_type"], "image/jpeg");
        let data = payload[0]["source"]["data"].as_str().unwrap();
        assert!(data.len() < 5_000_000);
        let image = image::load_from_memory(&STANDARD.decode(data).unwrap()).unwrap();
        assert_eq!((image.width(), image.height()), (2000, 1000));
        assert_eq!(source, std::fs::read(path).unwrap());
    }

    #[test]
    #[ignore = "set TANDEM_IMAGE_PROBE to verify a local screenshot without contacting a provider"]
    fn local_screenshot_payload() {
        let path = std::env::var("TANDEM_IMAGE_PROBE").unwrap();
        let message = blocks(&[path], Format::Anthropic).unwrap();
        let data = message[0]["source"]["data"].as_str().unwrap();
        let decoded = STANDARD.decode(data).unwrap();
        let image = image::load_from_memory(&decoded).unwrap();
        println!("{}x{}, {} bytes, {} base64 characters", image.width(), image.height(), decoded.len(), data.len());
        assert!(decoded.len() < 5_000_000);
    }
}
