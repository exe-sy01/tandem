//! SVG pictures, drawn into images Tandem can show.
use resvg::{tiny_skia, usvg};
use std::sync::{Arc, OnceLock};

fn fonts() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    })
    .clone()
}

/// Drawn at a size that stays sharp, at most `max` pixels on its longer side.
pub fn render(data: &[u8], max: f32) -> Result<egui::ColorImage, String> {
    let opt = usvg::Options { fontdb: fonts(), ..Default::default() };
    let tree = usvg::Tree::from_data(data, &opt).map_err(|e| e.to_string())?;
    let size = tree.size();
    let (w, h) = (size.width(), size.height());
    if w <= 0.0 || h <= 0.0 {
        return Err("The picture has no size.".into());
    }
    // Small pictures are drawn twice as big, so they stay crisp on screen.
    let scale = (max / w.max(h)).min(2.0);
    let (pw, ph) = ((w * scale).ceil().max(1.0) as u32, (h * scale).ceil().max(1.0) as u32);
    let mut pixmap = tiny_skia::Pixmap::new(pw, ph).ok_or("The picture is too large.")?;
    resvg::render(&tree, tiny_skia::Transform::from_scale(scale, scale), &mut pixmap.as_mut());
    Ok(egui::ColorImage::from_rgba_premultiplied([pw as usize, ph as usize], pixmap.data()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn draws_a_picture() {
        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"><rect width="40" height="20" fill="red"/></svg>"#;
        let img = super::render(svg, 800.0).unwrap();
        assert_eq!(img.size, [80, 40]);
        assert_eq!(img.pixels[0], egui::Color32::from_rgb(255, 0, 0));
        assert!(super::render(b"not svg", 800.0).is_err());
    }
}
