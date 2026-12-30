//! Provider artwork is local. Cache a white mask per scale and tint at paint time.
use super::*;

fn artwork(a: Agent) -> Option<&'static [u8]> {
    use Agent::*;
    Some(match a {
        Claude => include_bytes!("marks/claude.svg"),
        Codex | OpenAI => include_bytes!("marks/openai.svg"),
        Anthropic => include_bytes!("marks/anthropic.svg"),
        Grok => include_bytes!("marks/grok.svg"),
        Xai => include_bytes!("marks/xai.svg"),
        Cursor => include_bytes!("marks/cursor.svg"),
        Gemini | GeminiCli => include_bytes!("marks/gemini.svg"),
        OpenCode | OpenCode2 => include_bytes!("marks/opencode.svg"),
        Copilot => include_bytes!("marks/githubcopilot.svg"),
        Antigravity => include_bytes!("marks/antigravity.svg"),
        Kiro => include_bytes!("marks/kiro.svg"),
        Kimi => include_bytes!("marks/kimi.svg"),
        Vibe | Mistral => include_bytes!("marks/mistral.svg"),
        DeepSeek => include_bytes!("marks/deepseek.svg"),
        Groq => include_bytes!("marks/groq.svg"),
        OpenRouter => include_bytes!("marks/openrouter.svg"),
        Together => include_bytes!("marks/together.svg"),
        Fireworks => include_bytes!("marks/fireworks.svg"),
        CustomAcp | CustomApi | CustomApi2 | Local | JailbrokenAI => return None,
    })
}

fn raster(a: Agent, size: usize) -> Option<ColorImage> {
    use resvg::{tiny_skia, usvg};
    let tree = usvg::Tree::from_data(artwork(a)?, &usvg::Options::default()).ok()?;
    let mut pix = tiny_skia::Pixmap::new(size as u32, size as u32)?;
    let scale = size as f32 / tree.size().width().max(tree.size().height());
    let offset = (size as f32 - tree.size().width() * scale) * 0.5;
    let top = (size as f32 - tree.size().height() * scale) * 0.5;
    let transform = tiny_skia::Transform::from_row(scale, 0., 0., scale, offset, top);
    resvg::render(&tree, transform, &mut pix.as_mut());
    let pixels = pix
        .pixels()
        .iter()
        .map(|p| Color32::from_white_alpha(p.alpha()))
        .collect();
    Some(ColorImage::new([size, size], pixels))
}

pub(super) fn paint(ui: &Ui, a: Agent, center: Pos2, size: f32, color: Color32) {
    let rect = Rect::from_center_size(center, Vec2::splat(size));
    if !ui.is_rect_visible(rect) {
        return;
    }
    let pixels = (size * ui.ctx().pixels_per_point()).ceil().clamp(12., 128.) as usize;
    let key = Id::unique(("agent-logo", a, pixels));
    let texture = ui.data(|d| d.get_temp::<TextureHandle>(key)).or_else(|| {
        let image = raster(a, pixels)?;
        let tex = ui
            .ctx()
            .load_texture(a.name(), image, TextureOptions::LINEAR);
        ui.data_mut(|d| d.insert_temp(key, tex.clone()));
        Some(tex)
    });
    if let Some(tex) = texture {
        ui.painter().image(
            tex.id(),
            rect,
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            color,
        );
    } else {
        let text = match a {
            Agent::JailbrokenAI => ">^_<^",
            Agent::Local => ic::CPU,
            Agent::CustomApi => "A1",
            Agent::CustomApi2 => "A2",
            _ => ic::PLUGS_CONNECTED,
        };
        ui.painter().text(
            center,
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(if a == Agent::JailbrokenAI {
                size * 0.39
            } else {
                size * 0.78
            }),
            color,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bundled_marks_render_as_tintable_masks() {
        let mut count = 0;
        for a in Agent::ALL.into_iter().filter(|a| artwork(*a).is_some()) {
            let image = raster(a, 32).unwrap();
            let covered = image.pixels.iter().filter(|p| p.a() > 30).count();
            assert!((40..1024).contains(&covered), "{a:?}: {covered}");
            count += 1;
        }
        assert_eq!(count, 22);
    }
}
