//! Images for paired phones. Uploads carry only image bytes, never filesystem paths.
use crate::attachments::{safe_dir, safe_open};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use image::{ImageDecoder, ImageFormat, ImageReader};
use serde_json::Value;
use std::{fs, io::{Cursor, Write}, path::Path};

const MAX_FILE: usize = 4 * 1024 * 1024;
const MAX_TOTAL: usize = 12 * 1024 * 1024;
const INVALID: &str = "Choose a valid PNG or JPEG, up to 4096 pixels per side and 16 megapixels.";

fn validate(bytes: &[u8]) -> Result<&'static str, &'static str> {
    let format = image::guess_format(bytes).map_err(|_| INVALID)?;
    let ext = match format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        _ => return Err(INVALID),
    };
    let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(192 * 1024 * 1024);
    reader.limits(limits);
    let decoder = reader.into_decoder().map_err(|_| INVALID)?;
    let (w, h) = decoder.dimensions();
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > 16_000_000 {
        return Err(INVALID);
    }
    // Check the pixel stream as well as the header before attaching the original.
    image::DynamicImage::from_decoder(decoder).map_err(|_| INVALID)?;
    Ok(ext)
}

pub(super) fn save(images: &Value) -> Result<Vec<String>, String> {
    save_in(images, &crate::util::data_dir().join("attachments"))
}

fn save_in(images: &Value, dir: &Path) -> Result<Vec<String>, String> {
    let images = match images {
        Value::Null => return Ok(vec![]),
        Value::Array(v) if v.is_empty() => return Ok(vec![]),
        Value::Array(v) => v,
        _ => return Err("Expected a list of images.".into()),
    };
    const STORAGE: &str = "Could not save the image on this computer.";
    fs::create_dir_all(dir).map_err(|_| STORAGE)?;
    if !safe_dir(dir) {
        return Err(STORAGE.into());
    }
    let mut files = Vec::new();
    let mut total = 0;
    let result = images.iter().try_for_each(|value| -> Result<(), &'static str> {
        const LARGE: &str = "Each image must be 4 MiB or smaller.";
        let encoded = value.as_str().ok_or(INVALID)?;
        if encoded.len() > MAX_FILE.div_ceil(3) * 4 {
            return Err(LARGE);
        }
        let bytes = STANDARD.decode(encoded).map_err(|_| INVALID)?;
        if bytes.len() > MAX_FILE {
            return Err(LARGE);
        }
        total += bytes.len();
        if total > MAX_TOTAL {
            return Err("Attach up to 12 MiB of images in one message.");
        }
        let ext = validate(&bytes)?;
        let name = format!("phone-{}.{ext}", uuid::Uuid::new_v4().simple());
        let path = dir.join(name).into_os_string().into_string().map_err(|_| STORAGE)?;
        let mut file = fs::File::create_new(&path).map_err(|_| STORAGE)?;
        files.push(path);
        file.write_all(&bytes).map_err(|_| STORAGE)
    });
    if let Err(error) = result {
        for path in files {
            let _ = fs::remove_file(path);
        }
        return Err(error.into());
    }
    Ok(files)
}

/// Cheap metadata filter for polling. Authorization and file checks happen at retrieval.
pub(super) fn attachment_name(path: &str) -> bool {
    let Some(name) = Path::new(path).file_name().and_then(|s| s.to_str()) else { return false };
    let id = match name.split_once('.') {
        Some((stem, "png")) => stem.strip_prefix("phone-").or_else(|| stem.strip_prefix("pasted-")),
        Some((stem, "jpg")) => stem.strip_prefix("phone-"),
        _ => None,
    };
    id.is_some_and(|id| id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()))
}

pub(super) fn attachment_path(path: &str) -> bool {
    if !attachment_name(path) { return false; }
    let path = Path::new(path);
    let dir = crate::util::data_dir().join("attachments");
    path.file_name().is_some_and(|name| dir.join(name).as_os_str() == path.as_os_str()) && safe_open(path).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(format: ImageFormat, width: u32) -> Vec<u8> {
        let mut out = Cursor::new(Vec::new());
        image::RgbImage::new(width, 8).write_to(&mut out, format).unwrap();
        out.into_inner()
    }

    #[test]
    fn uploads_are_unique_and_only_app_attachments_can_be_retrieved() {
        let png = sample(ImageFormat::Png, 32);
        let jpg = sample(ImageFormat::Jpeg, 41);
        let files = save(&json!([STANDARD.encode(&png), STANDARD.encode(&jpg), STANDARD.encode(&png)])).unwrap();
        assert_eq!(files.len(), 3);
        assert_ne!(files[0], files[2]);
        assert!(files[0].ends_with(".png") && files[1].ends_with(".jpg"));
        assert_eq!(fs::read(&files[0]).unwrap(), png);
        assert_eq!(fs::read(&files[1]).unwrap(), jpg);
        for path in files {
            assert!(attachment_path(&path));
            let name = crate::util::base_name(&path);
            assert!(attachment_name(&name));
            assert!(!attachment_path(&name));
            assert!(!attachment_path(&path.replace(&name, &format!("./{name}"))));
            fs::remove_file(&path).unwrap();
            assert!(!attachment_path(&path));
        }
        assert!(attachment_name("pasted-0123456789abcdef0123456789abcdef.png"));
        assert!(!attachment_name("pasted-0123456789abcdef0123456789abcdef.jpg"));
        assert!(!attachment_name("phone-../bad.jpg"));
        assert!(!attachment_name("phone-0123456789abcdef0123456789abcdef.png.exe"));
    }

    #[test]
    fn phone_uploads_preserve_more_than_four_images_in_order() {
        let dir = tempfile::tempdir().unwrap();
        let inputs: Vec<_> = (1..=12).map(|width| sample(ImageFormat::Png, width)).collect();
        let images = json!(inputs.iter().map(|png| STANDARD.encode(png)).collect::<Vec<_>>());
        let files = save_in(&images, dir.path()).unwrap();
        assert_eq!(files.len(), inputs.len());
        for (path, bytes) in files.iter().zip(inputs) {
            assert_eq!(fs::read(path).unwrap(), bytes);
        }
    }

    #[test]
    fn invalid_phone_uploads_leave_no_partial_files() {
        let dir = tempfile::tempdir().unwrap();
        let save = |v| save_in(&v, dir.path());
        assert!(save(Value::Null).unwrap().is_empty() && save(json!([])).unwrap().is_empty());
        assert!(save(json!({"path": "private.png"})).is_err());
        let png = sample(ImageFormat::Png, 32);
        let valid = STANDARD.encode(&png);
        assert!(save(json!(valid)).is_err());
        for bad in [
            json!(null), json!("%%%"), json!(STANDARD.encode(&png[..png.len() / 2])),
            json!(STANDARD.encode(sample(ImageFormat::Bmp, 8))),
            json!(STANDARD.encode(sample(ImageFormat::Png, 4097))),
            json!(STANDARD.encode(vec![0_u8; MAX_FILE + 1])),
        ] {
            assert!(save(json!([valid, valid, valid, valid, valid, bad])).is_err());
            assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        }
    }

    #[test]
    fn hard_links_cannot_be_served_as_images() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("private.txt");
        let dst = dir.path().join("phone-0123456789abcdef0123456789abcdef.jpg");
        fs::write(&src, b"private").unwrap();
        fs::hard_link(src, &dst).unwrap();
        assert!(safe_open(&dst).is_none());
    }
}
