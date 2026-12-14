use crate::model::Agent;
use crate::settings::{Palette, Settings};
use egui::{Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Margin, Shadow, Stroke, TextStyle, Vec2};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub layout: crate::layout::Template,
    pub dark: bool,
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
}

fn c(x: [u8; 3]) -> Color32 {
    Color32::from_rgb(x[0], x[1], x[2])
}
pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

impl Theme {
    pub fn new(s: &Settings) -> Self {
        let p: Palette = s.palette();
        let (good, bad, warn) = if p.dark { ([0x5F, 0xC3, 0x8A], [0xEB, 0x6F, 0x6F], [0xE0, 0xB0, 0x55]) } else { ([0x1B, 0x7F, 0x4B], [0xC0, 0x35, 0x35], [0x94, 0x62, 0x00]) };
        Self {
            layout: s.layout,
            dark: p.dark,
            bg: c(p.bg),
            panel: c(p.panel),
            raised: c(p.raised),
            line: c(p.line),
            text: c(p.text),
            muted: c(p.muted),
            accent: c(p.accent),
            claude: c(p.claude),
            codex: c(p.codex),
            grok: c(p.grok),
            cursor: c(p.cursor),
            good: c(good),
            bad: c(bad),
            warn: c(warn),
            radius: match s.layout { crate::layout::Template::Console => 2.0, crate::layout::Template::Mosaic => s.radius + 5.0, _ => s.radius },
            size: s.font_size,
            code_size: s.code_size,
            anim: s.animations,
            gap: if s.compact || s.layout == crate::layout::Template::Console { 4.0 } else { 8.0 },
        }
    }
    pub fn agent(&self, a: Agent) -> Color32 {
        match a {
            Agent::Claude => self.claude,
            Agent::Codex => self.codex,
            Agent::Grok => self.grok,
            Agent::Cursor => self.cursor,
            // Google's blue, between ChatGPT's teal and Grok's violet.
            Agent::GeminiCli => if self.dark { Color32::from_rgb(0x5B, 0x8D, 0xEF) } else { Color32::from_rgb(0x2F, 0x5F, 0xC8) },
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
        ctx.set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
        if (ctx.zoom_factor() - scale).abs() > 0.001 {
            ctx.set_zoom_factor(scale);
        }
        let t = *self;
        ctx.all_styles_mut(move |s| {
            let v = &mut s.visuals;
            v.dark_mode = t.dark;
            v.override_text_color = Some(t.text);
            v.weak_text_color = Some(t.muted);
            v.panel_fill = t.bg;
            v.window_fill = t.raised;
            v.extreme_bg_color = t.panel;
            v.text_edit_bg_color = Some(mix(t.raised, t.text, 0.03));
            v.faint_bg_color = t.raised;
            v.code_bg_color = t.raised;
            v.hyperlink_color = t.accent;
            v.warn_fg_color = t.warn;
            v.error_fg_color = t.bad;
            v.window_stroke = Stroke::new(1.0, t.line);
            v.window_corner_radius = CornerRadius::same((t.radius + 2.0) as u8);
            v.menu_corner_radius = t.r();
            v.popup_shadow = Shadow { offset: [0, 6], blur: 20, spread: 0, color: Color32::from_black_alpha(if t.dark { 110 } else { 36 }) };
            v.window_shadow = v.popup_shadow;
            v.selection.bg_fill = mix(t.bg, t.accent, if t.dark { 0.42 } else { 0.28 });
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
            s.spacing.menu_margin = Margin::same(6);
            s.spacing.interact_size.y = 26.0;
            s.spacing.scroll = egui::style::ScrollStyle { floating: true, bar_width: 8.0, ..egui::style::ScrollStyle::thin() };
            s.animation_time = if t.anim { 0.18 } else { 0.0 };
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
    let ui = put("ui", &s.ui_font, 400);
    let uib = put("ui-b", &s.ui_font, 600);
    let code = put("code", &s.code_font, 400);
    let serif = put("editorial", "Georgia", 400);
    let pv = if preview_name.is_empty() { None } else { put("pv", preview_name, 400) };
    // Symbols and scripts the chosen font lacks.
    let fall: Vec<String> = [("fb1", "Segoe UI Symbol"), ("fb2", "Microsoft YaHei"), ("fb3", "Malgun Gothic")].iter().filter_map(|(k, n)| put(k, n, 400)).collect();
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
    d.families.insert(FontFamily::Name("editorial".into()), chain(serif, &base));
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
            set(20, t.dark as u32);
            set(35, rgb(t.panel));
            set(36, rgb(t.muted));
            set(34, rgb(t.line));
        }
    }
    #[cfg(not(windows))]
    let _ = (frame, t);
}
