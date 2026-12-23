use crate::model::Agent;
use crate::settings::Settings;
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Vec2};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub bg: Color32,
    pub panel: Color32,
    pub raised: Color32,
    pub line: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    pub claude: Color32,
    pub codex: Color32,
    pub grok: Color32,
    pub cursor: Color32,
    pub good: Color32,
    pub bad: Color32,
    pub warn: Color32,
    pub radius: f32,
    pub size: f32,
    pub code_size: f32,
    pub anim: bool,
    pub gap: f32,
    pub compact: bool,
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}
pub const ACCENT: Color32 = rgb(0xB4A6FF);
pub const BACKGROUND: Color32 = rgb(0x14151B);

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

impl Theme {
    pub fn new(s: &Settings) -> Self {
        Self {
            bg: BACKGROUND,
            panel: rgb(0x101116),
            raised: rgb(0x202129),
            line: rgb(0x33353F),
            text: rgb(0xF1F1F6),
            muted: rgb(0xA1A4B5),
            accent: ACCENT,
            claude: rgb(0xF4AE8A),
            codex: rgb(0x80DCC6),
            grok: rgb(0xA4BFFF),
            cursor: rgb(0xEBA5CF),
            good: rgb(0x77D6AA),
            bad: rgb(0xFF8F98),
            warn: rgb(0xF1C478),
            compact: s.compact,
            radius: if s.compact { 7. } else { 11. },
            size: s.font_size,
            code_size: s.code_size,
            anim: s.animations,
            gap: if s.compact { 4.0 } else { 8.0 },
        }
    }
    pub fn agent(&self, a: Agent) -> Color32 {
        match a {
            Agent::Claude => self.claude,
            Agent::Codex => self.codex,
            Agent::Grok => self.grok,
            Agent::Cursor => self.cursor,
            Agent::GeminiCli => rgb(0x86B4FF),
            a if a.api().is_some() => self.accent,
            // An agent added later than this list falls back to the accent, rather than crashing.
            other => [self.accent, self.good, self.warn, self.grok, self.claude, self.codex, self.muted, self.codex].get(other.i() - 4).copied().unwrap_or(self.accent),
        }
    }
    pub fn r(&self) -> CornerRadius {
        CornerRadius::same(self.radius as u8)
    }
    pub fn r_small(&self) -> CornerRadius {
        CornerRadius::same((self.radius * 0.7) as u8)
    }
    pub fn hover(&self) -> Color32 {
        mix(self.raised, self.text, 0.06)
    }
    /// Text that stays readable on a filled colour.
    pub fn on(&self, fill: Color32) -> Color32 {
        let l = 0.299 * fill.r() as f32 + 0.587 * fill.g() as f32 + 0.114 * fill.b() as f32;
        if l > 140.0 { Color32::from_rgb(16, 18, 22) } else { Color32::WHITE }
    }
    pub fn tint(&self, col: Color32, t: f32) -> Color32 {
        mix(self.bg, col, t)
    }
    pub fn mono(&self) -> FontId {
        FontId::new(self.code_size, FontFamily::Monospace)
    }
    pub fn f(&self, d: f32) -> FontId {
        FontId::new(self.size + d, FontFamily::Proportional)
    }
    pub fn b(&self, d: f32) -> FontId {
        FontId::new(self.size + d, bold())
    }

    pub fn apply(&self, ctx: &egui::Context, scale: f32) {
        ctx.set_theme(egui::Theme::Dark);
        if (ctx.zoom_factor() - scale).abs() > 0.001 {
            ctx.set_zoom_factor(scale);
        }
        let t = *self;
        ctx.all_styles_mut(move |s| {
            let v = &mut s.visuals;
            v.dark_mode = true;
            v.override_text_color = Some(t.text);
            v.weak_text_color = Some(t.muted);
            v.panel_fill = t.bg;
            v.window_fill = mix(t.bg, t.raised, 0.55);
            v.extreme_bg_color = t.panel;
            v.text_edit_bg_color = Some(mix(t.raised, t.text, 0.035));
            v.faint_bg_color = t.raised;
            v.code_bg_color = t.raised;
            v.hyperlink_color = t.accent;
            v.warn_fg_color = t.warn;
            v.error_fg_color = t.bad;
            v.window_stroke = Stroke::new(1.0, t.line);
            v.window_corner_radius = CornerRadius::same((t.radius + 2.0) as u8);
            v.menu_corner_radius = t.r();
            v.popup_shadow = Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(100) };
            v.window_shadow = v.popup_shadow;
            v.selection.bg_fill = mix(t.bg, t.accent, 0.33);
            v.selection.stroke = Stroke::new(1.0, t.text);
            v.striped = false;
            v.slider_trailing_fill = true;
            v.text_cursor.stroke = Stroke::new(1.6, t.accent);
            v.interact_cursor = Some(egui::CursorIcon::PointingHand);
            let w = &mut v.widgets;
            for (x, fill, weak, line, text) in [
                (&mut w.noninteractive, t.bg, t.bg, t.line, t.text),
                (&mut w.inactive, t.raised, t.raised, Color32::TRANSPARENT, t.text),
                (&mut w.hovered, t.hover(), t.hover(), t.line, t.text),
                (&mut w.active, mix(t.raised, t.text, 0.12), mix(t.raised, t.text, 0.12), t.line, t.text),
                (&mut w.open, t.hover(), t.hover(), t.line, t.text),
            ] {
                x.bg_fill = fill;
                x.weak_bg_fill = weak;
                x.bg_stroke = Stroke::new(1.0, line);
                x.fg_stroke = Stroke::new(1.0, text);
                x.corner_radius = t.r_small();
                x.expansion = 0.0;
            }
            s.spacing.item_spacing = Vec2::new(8.0, 6.0);
            s.spacing.button_padding = Vec2::new(10.0, 5.0);
            s.spacing.menu_margin = Margin::same(7);
            s.spacing.window_margin = Margin::same(16);
            s.spacing.interact_size.y = 26.0;
            s.spacing.scroll = egui::style::ScrollStyle { floating: true, bar_width: 8.0, ..egui::style::ScrollStyle::thin() };
            s.animation_time = if t.anim { 0.175 } else { 0.0 };
            s.scroll_animation = if t.anim { egui::style::ScrollAnimation::duration(0.17) } else { egui::style::ScrollAnimation::none() };
            s.interaction.tooltip_delay = 0.35;
            s.text_styles = BTreeMap::from([
                (TextStyle::Small, t.f(-2.5)),
                (TextStyle::Body, t.f(0.0)),
                (TextStyle::Button, t.f(-0.5)),
                (TextStyle::Heading, t.b(6.0)),
                (TextStyle::Monospace, t.mono()),
            ]);
        });
    }
}

pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}
pub fn preview() -> FontFamily {
    FontFamily::Name("preview".into())
}

static DB: OnceLock<fontdb::Database> = OnceLock::new();
/// Installed fonts. The first call scans the system, so warm it up off the UI thread.
pub fn db() -> &'static fontdb::Database {
    DB.get_or_init(|| {
        let mut d = fontdb::Database::new();
        d.load_system_fonts();
        d
    })
}
pub fn families() -> Vec<(String, bool)> {
    let mut m: BTreeMap<String, bool> = BTreeMap::new();
    for f in db().faces() {
        if let Some((n, _)) = f.families.first()
            && !n.starts_with(['.', '@'])
        {
            *m.entry(n.clone()).or_default() |= f.monospaced;
        }
    }
    m.into_iter().collect()
}
fn face(name: &str, weight: u16) -> Option<FontData> {
    let q = fontdb::Query { families: &[fontdb::Family::Name(name)], weight: fontdb::Weight(weight), ..Default::default() };
    let id = db().query(&q)?;
    db().with_face_data(id, |d, i| {
        let mut f = FontData::from_owned(d.to_vec());
        f.index = i;
        // A variable font holds every weight in one file, so the weight must be asked for.
        if let Some(ax) = f.variation_axes().iter().find(|a| a.tag == egui::epaint::text::Tag::new(b"wght")) {
            let w = (weight as f32).clamp(ax.range.min, ax.range.max);
            f.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", w)]);
        }
        f
    })
}

pub fn load_fonts(ctx: &egui::Context, s: &Settings, preview_name: &str) {
    let mut d = FontDefinitions::default();
    d.font_data.insert("phosphor".into(), Arc::new(FontData::from_static(egui_phosphor::Variant::Regular.font_bytes())));
    let icons = vec!["phosphor".to_string()];
    let base: Vec<String> = d.families[&FontFamily::Proportional].clone();
    let mono_base = d.families[&FontFamily::Monospace].clone();
    let mut put = |key: &str, name: &str, w: u16| -> Option<String> {
        let f = face(name, w)?;
        d.font_data.insert(key.into(), Arc::new(f));
        Some(key.to_string())
    };
    let first_of = |key: &str, name: &str, names: &[&str], w: u16, put: &mut dyn FnMut(&str, &str, u16) -> Option<String>| -> Option<String> {
        if !name.is_empty() {
            return put(key, name, w);
        }
        names.iter().find_map(|candidate| put(key, candidate, w))
    };
    let ui_fallbacks: &[&str] = if cfg!(windows) {
        &[]
    } else {
        &["Inter", "Noto Sans", "Cantarell", "Liberation Sans", "DejaVu Sans"]
    };
    let mono_fallbacks: &[&str] = if cfg!(windows) {
        &[]
    } else {
        &["JetBrains Mono", "Fira Code", "Noto Sans Mono", "Liberation Mono", "DejaVu Sans Mono"]
    };
    let ui = first_of("ui", &s.ui_font, ui_fallbacks, 400, &mut put);
    let uib = first_of("ui-b", &s.ui_font, ui_fallbacks, 600, &mut put);
    let code = first_of("code", &s.code_font, mono_fallbacks, 400, &mut put);
    let pv = if preview_name.is_empty() { None } else { put("pv", preview_name, 400) };
    // Symbols and scripts the chosen font lacks.
    let fall_names: &[(&str, &str)] = if cfg!(windows) {
        &[("fb1", "Segoe UI Symbol"), ("fb2", "Microsoft YaHei"), ("fb3", "Malgun Gothic")]
    } else {
        &[
            ("fb1", "Noto Sans Symbols 2"),
            ("fb2", "Noto Sans CJK SC"),
            ("fb3", "Noto Sans CJK KR"),
            ("fb4", "Noto Sans CJK JP"),
            ("fb5", "DejaVu Sans"),
        ]
    };
    let fall: Vec<String> = fall_names.iter().filter_map(|(k, n)| put(k, n, 400)).collect();
    let chain = |first: Option<String>, rest: &[String]| -> Vec<String> {
        // The icon font blanks plain letters, so a text font must come first.
        let mut v: Vec<String> = first.into_iter().collect();
        if v.is_empty() {
            v.extend(rest.first().cloned());
        }
        for n in icons.iter().chain(rest.iter()).chain(fall.iter()) {
            if !v.contains(n) {
                v.push(n.clone());
            }
        }
        v
    };
    let prop = chain(ui.clone(), &base);
    let b = chain(uib.or(ui), &base);
    let mono = chain(code, &mono_base);
    let pvc = chain(pv, &base);
    d.families.insert(FontFamily::Proportional, prop);
    d.families.insert(bold(), b);
    d.families.insert(FontFamily::Monospace, mono);
    d.families.insert(preview(), pvc);
    ctx.set_fonts(d);
}

/// Match the Windows title bar to the theme.
pub fn title_bar(frame: &eframe::Frame, t: &Theme) {
    #[cfg(windows)]
    {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(h) = frame.window_handle()
            && let RawWindowHandle::Win32(w) = h.as_raw()
        {
            use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
            let rgb = |c: Color32| c.r() as u32 | (c.g() as u32) << 8 | (c.b() as u32) << 16;
            let set = |attr: u32, v: u32| unsafe {
                DwmSetWindowAttribute(w.hwnd.get() as *mut _, attr, &v as *const u32 as *const _, 4);
            };
            set(20, 1);
            // Match the chat header and keep Windows snap and caption controls.
            let header = if t.compact { t.panel } else { t.bg };
            set(35, rgb(header));
            set(36, rgb(t.text));
            set(34, rgb(mix(t.line, t.accent, 0.32)));
        }
    }
    #[cfg(not(windows))]
    let _ = (frame, t);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn motion_switch_controls_panels_and_scrolling() {
        let ctx=egui::Context::default();
        for animations in [true,false,true] {
            let t=Theme::new(&Settings {animations,..Default::default()});
            t.apply(&ctx,1.);
            let style=ctx.global_style();
            assert_eq!(style.animation_time>0.,animations);
            assert_eq!(style.scroll_animation.duration.max>0.,animations);
        }
    }
}
