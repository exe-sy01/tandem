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
    pub outlined: bool,
    pub halo: bool,
    pub radius: f32,
    pub bubble: Color32,
    pub thinking: Color32,
    pub command: Color32,
    pub peer: Color32,
    agents: [Option<Color32>; crate::model::N],
    pub smooth: bool,
    pub chat_width: f32,
    pub row_height: f32,
    pub bubble_width: f32,
    pub nav_gap: f32,
    pub border: f32,
    pub ansi: [Option<Color32>;16],
    pub syntax: u8,
    pub code_block: Color32,
    pub scroll_width: f32,
    pub shadow: u8,
    pub background: u8,
    pub intensity: u8,
    pub pattern_color: Color32,
    pub duration: f32,
    pub header: Color32,
    pub inspector: Color32,
    pub composer: Color32,
    pub field: Color32,
    pub button: Color32,
    pub hover_fill: Color32,
    pub selection: Color32,
    pub link: Color32,
    pub focus: Color32,
    pub caret: Color32,
    pub popup: Color32,
    pub terminal: Color32,
    pub terminal_text: Color32,
    pub agent_text: Color32,
    pub user_text: Color32,
    pub thinking_ink: Color32,
    pub command_ink: Color32,
    pub peer_ink: Color32,
    pub rail: Color32,
    pub active_nav: Color32,
    pub inline_code: Color32,
    pub code_ink: Color32,
    pub scrollbar: Color32,
    pub actions: Color32,
    pub size: f32,
    pub code_size: f32,
    pub anim: bool,
    pub gap: f32,
    pub compact: bool,
}

pub const BACKGROUND: Color32 = Color32::BLACK;

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

pub const THREE_PANES: f32 = 1050.;
pub const MEDIUM: f32 = 600.;
pub const EXPANDED: f32 = 840.;

pub fn snap(value: f32) -> f32 {
    (value / 4.).round() * 4.
}

pub fn page_margin(width: f32) -> i8 {
    if width < MEDIUM { 12 } else if width < EXPANDED { 16 } else { 24 }
}

// Cache the sRGB transfer function for per-frame palette resolution.
fn luminance(c: Color32) -> f32 {
    static LUT: OnceLock<[f32; 256]> = OnceLock::new();
    let linear = LUT.get_or_init(|| std::array::from_fn(|i| {
        let x = i as f32 / 255.;
        if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    }));
    0.2126 * linear[c.r() as usize] + 0.7152 * linear[c.g() as usize] + 0.0722 * linear[c.b() as usize]
}

pub fn contrast(a: Color32, b: Color32) -> f32 {
    let (a,b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub fn readable(ink: Color32, surface: Color32) -> Color32 {
    if contrast(ink, surface) >= 4.5 { return ink; }
    let end = if luminance(surface) > 0.179 { Color32::BLACK } else { Color32::WHITE };
    (1..=16).map(|i| mix(ink, end, i as f32 / 16.))
        .find(|c| contrast(*c, surface) >= 4.5).unwrap_or(end)
}

impl Theme {
    pub fn new(s: &Settings) -> Self {
        let p = &s.palette;
        let color = |[r,g,b]: [u8;3]| Color32::from_rgb(r,g,b);
        let density = if s.compact { 0.5 } else { 1. };
        let mut t = Self {
            bg: color(p.bg),
            panel: color(p.panel),
            raised: color(p.raised),
            line: color(p.line),
            text: color(p.text),
            muted: color(p.muted),
            accent: color(p.accent),
            good: color(p.good),
            bad: color(p.bad),
            warn: color(p.warn),
            bubble: color(p.bubble),
            thinking: color(p.thinking),
            command: color(p.command),
            peer: color(p.peer),
            agents: p.agents.map(|c| c.map(color)),
            claude: color(p.agents[Agent::Claude.i()].unwrap_or([238;3])),
            codex: color(p.agents[Agent::Codex.i()].unwrap_or([209;3])),
            grok: color(p.agents[Agent::Grok.i()].unwrap_or([191;3])),
            cursor: color(p.agents[Agent::Cursor.i()].unwrap_or([222;3])),
            smooth: s.smooth_scroll,
            chat_width: s.chat_width,
            row_height: snap(p.row_height.clamp(32,52) as f32).max(snap(s.font_size + 16.)),
            bubble_width: p.bubble_width.clamp(55,100) as f32 / 100.,
            nav_gap: snap(p.nav_gap.min(20) as f32 * density),
            border: p.border.min(3) as f32,
            ansi: p.ansi.map(|v| v.map(color)),
            syntax: p.syntax,
            code_block: color(p.code_block.unwrap_or(p.panel)),
            scroll_width: p.scroll_width.clamp(4,18) as f32,
            shadow: p.shadow.min(48),
            background: p.background.min(11),
            intensity: p.intensity.min(25),
            pattern_color: color(p.pattern_color.unwrap_or(p.accent)),
            duration: p.duration.clamp(60,500) as f32 / 1000.,
            header: color(p.header.unwrap_or(p.bg)),
            inspector: color(p.inspector.unwrap_or(p.panel)),
            composer: color(p.composer.unwrap_or(p.raised)),
            field: color(p.field.unwrap_or(p.raised)),
            button: color(p.button.unwrap_or(p.raised)),
            hover_fill: p.hover_fill.map(color).unwrap_or_else(|| mix(color(p.raised),color(p.text),0.06)),
            selection: p.selection.map(color).unwrap_or_else(|| mix(color(p.bg),color(p.accent),0.33)),
            link: color(p.link.unwrap_or(p.accent)),
            focus: color(p.focus.unwrap_or(p.accent)),
            caret: color(p.caret.unwrap_or(p.accent)),
            popup: color(p.popup.unwrap_or(p.raised)),
            terminal: color(p.terminal.unwrap_or(p.panel)),
            terminal_text: color(p.terminal_text.unwrap_or(p.text)),
            agent_text: color(p.agent_text.unwrap_or(p.text)),
            user_text: color(p.user_text.unwrap_or(p.text)),
            thinking_ink: color(p.thinking_ink.unwrap_or(p.accent)),
            command_ink: color(p.command_ink.unwrap_or(p.text)),
            peer_ink: color(p.peer_ink.unwrap_or(p.muted)),
            rail: color(p.rail.unwrap_or(p.panel)),
            active_nav: p.active_nav.map(color).unwrap_or_else(|| mix(color(p.bg),color(p.accent),0.145)),
            inline_code: color(p.inline_code.unwrap_or(p.raised)),
            code_ink: color(p.code_ink.unwrap_or(p.text)),
            scrollbar: color(p.scrollbar.unwrap_or(p.muted)),
            actions: color(p.actions.unwrap_or(p.accent)),
            compact: s.compact,
            outlined: p.outlined,
            halo: p.halo,
            radius: p.radius.min(24) as f32 * if s.compact && !p.outlined { 0.65 } else { 1. },
            size: s.font_size,
            code_size: s.code_size,
            anim: s.animations,
            gap: snap(p.spacing.clamp(4, 16) as f32 * density).max(4.),
        };
        t.text = readable(t.text, t.bg);
        t.muted = readable(t.muted, t.raised);
        t.scrollbar = readable(t.scrollbar, t.panel);
        t.link = readable(t.link, t.bg);
        t.accent = readable(t.accent, t.raised);
        t.focus = readable(t.focus, t.raised);
        t.agent_text = readable(t.agent_text, t.bg);
        t.user_text = readable(t.user_text, t.bubble);
        t.peer_ink = readable(t.peer_ink, t.peer);
        t.command_ink = readable(t.command_ink, t.command);
        t.thinking_ink = readable(t.thinking_ink, t.thinking);
        t.code_ink = readable(t.code_ink, t.inline_code);
        t.terminal_text = readable(t.terminal_text, t.terminal);
        t
    }
    pub fn agent(&self, a: Agent) -> Color32 {
        if let Some(c) = self.agents[a.i()] { return c; }
        match a {
            Agent::Claude => self.claude,
            Agent::Codex => self.codex,
            Agent::Grok => self.grok,
            Agent::Cursor => self.cursor,
            Agent::GeminiCli => Color32::from_gray(203),
            a if a.api().is_some() => self.accent,
            // An agent added later than this list falls back to the accent, rather than crashing.
            other => [self.accent, self.good, self.warn, self.grok, self.claude, self.codex, self.muted, self.codex].get(other.i() - 4).copied().unwrap_or(self.accent),
        }
    }
    pub fn r(&self) -> CornerRadius {
        CornerRadius::same(self.radius as u8)
    }
    pub fn r_small(&self) -> CornerRadius {
        CornerRadius::same(if self.outlined { self.radius.min(6.) as u8 } else { (self.radius * 0.7) as u8 })
    }
    /// Critical diagnostics stay red even when the editable status color isn't.
    pub fn critical(&self, surface: Color32) -> Color32 {
        let red = if luminance(surface) > 0.179 {
            Color32::from_rgb(168, 10, 32)
        } else { Color32::from_rgb(255, 114, 124) };
        readable(red, surface)
    }
    pub fn hover(&self) -> Color32 {
        self.hover_fill
    }
    /// Text that stays readable on a filled colour.
    pub fn on(&self, fill: Color32) -> Color32 {
        if luminance(fill) > 0.179 { Color32::BLACK } else { Color32::WHITE }
    }
    pub fn tint(&self, col: Color32, t: f32) -> Color32 {
        mix(self.bg, col, t)
    }
    pub fn mono(&self) -> FontId {
        FontId::new(self.code_size, FontFamily::Monospace)
    }
    fn type_size(&self, delta: f32) -> f32 {
        let step = if delta <= -2. { -2. } else if delta < -0.5 { -1. }
            else if delta < 1. { 0. } else if delta < 3. { 2. }
            else if delta < 5. { 4. } else if delta < 8. { 6. } else { delta.round() };
        (self.size + step).max(12.)
    }
    pub fn f(&self, d: f32) -> FontId {
        FontId::new(self.type_size(d), FontFamily::Proportional)
    }
    pub fn b(&self, d: f32) -> FontId {
        FontId::new(self.type_size(d), bold())
    }

    pub fn apply(&self, ctx: &egui::Context, scale: f32) {
        ctx.set_theme(egui::Theme::Dark);
        if (ctx.zoom_factor() - scale).abs() > 0.001 {
            ctx.set_zoom_factor(scale);
        }
        let t = *self;
        ctx.all_styles_mut(move |s| {
            let v = &mut s.visuals;
            v.dark_mode = luminance(t.bg) < 0.3;
            v.override_text_color = Some(t.text);
            v.weak_text_color = Some(t.muted);
            v.panel_fill = t.bg;
            v.window_fill = t.popup;
            v.extreme_bg_color = t.panel;
            v.text_edit_bg_color = Some(t.field);
            v.faint_bg_color = t.raised;
            v.code_bg_color = t.raised;
            v.hyperlink_color = t.link;
            v.warn_fg_color = t.warn;
            v.error_fg_color = t.critical(t.bg);
            v.window_stroke = Stroke::new(t.border, t.line);
            v.window_corner_radius = t.r();
            v.menu_corner_radius = t.r();
            v.popup_shadow = Shadow { offset: [0, 6], blur: t.shadow, spread: 0, color: Color32::from_black_alpha(if t.shadow == 0 {0} else {100}) };
            v.window_shadow = v.popup_shadow;
            v.selection.bg_fill = t.selection;
            v.selection.stroke = Stroke::new(1.0, t.text);
            v.striped = false;
            v.slider_trailing_fill = true;
            v.text_cursor.stroke = Stroke::new(1.6, t.caret);
            v.interact_cursor = Some(egui::CursorIcon::PointingHand);
            let w = &mut v.widgets;
            for (x, fill, weak, line, text) in [
                (&mut w.noninteractive, t.bg, t.bg, t.line, t.text),
                (&mut w.inactive, t.button, t.button, if t.outlined || t.halo { t.line } else { Color32::TRANSPARENT }, t.scrollbar),
                (&mut w.hovered, t.hover(), t.hover(), t.focus, t.text),
                (&mut w.active, mix(t.raised, t.text, 0.12), mix(t.raised, t.text, 0.12), t.line, t.text),
                (&mut w.open, t.hover(), t.hover(), t.focus, t.text),
            ] {
                x.bg_fill = fill;
                x.weak_bg_fill = weak;
                x.bg_stroke = Stroke::new(t.border, line);
                x.fg_stroke = Stroke::new(1.0, text);
                x.corner_radius = t.r_small();
                x.expansion = 0.0;
            }
            // The slider rail uses this fill. On a black canvas the button colour hid it.
            v.widgets.inactive.bg_fill = mix(t.line, t.text, 0.08);
            s.spacing.slider_width = 150.;
            s.spacing.slider_rail_height = 4.;
            s.spacing.item_spacing = Vec2::splat(if t.compact { 4. } else { 8. });
            s.spacing.button_padding = Vec2::new(if t.compact { 8. } else { 12. }, 4.);
            s.spacing.menu_margin = Margin::same(8);
            s.spacing.combo_height = 384.;
            s.spacing.tooltip_width = 320.;
            s.spacing.window_margin = Margin::same(16);
            s.spacing.interact_size.y = if t.compact { 24. } else { 28. };
            s.spacing.scroll = egui::style::ScrollStyle { foreground_color: true, floating: true, bar_width: t.scroll_width, dormant_handle_opacity: if t.halo { 0.35 } else { 1. }, ..egui::style::ScrollStyle::thin() };
            s.animation_time = if t.anim { t.duration } else { 0.0 };
            s.scroll_animation = if t.smooth { egui::style::ScrollAnimation::duration(t.duration) } else { egui::style::ScrollAnimation::none() };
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
        d.load_font_data(include_bytes!("../../assets/fonts/Inter.ttf").to_vec());
        d.load_font_data(include_bytes!("../../assets/fonts/CommitMono.ttf").to_vec());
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
            *m.entry(if n=="CommitMono" { "Commit Mono".into() } else { n.clone() }).or_default() |= f.monospaced;
        }
    }
    m.into_iter().collect()
}
/// Text fonts such as Inter keep their own symbols in the private use area, on the same
/// code points as the icon font. The text font comes first in the chain, so its symbols
/// would replace the icons. Empty those ranges in the character map.
fn drop_private_use(d: &mut [u8], index: usize) -> Option<()> {
    const PUA: std::ops::RangeInclusive<u32> = 0xE000..=0xF8FF;
    fn u16_at(d: &[u8], i: usize) -> Option<usize> { Some(u16::from_be_bytes(d.get(i..i + 2)?.try_into().ok()?) as usize) }
    fn u32_at(d: &[u8], i: usize) -> Option<usize> { Some(u32::from_be_bytes(d.get(i..i + 4)?.try_into().ok()?) as usize) }
    let base = if d.get(..4)? == b"ttcf" { u32_at(d, 12 + index * 4)? } else { 0 };
    let cmap = (0..u16_at(d, base + 4)?).map(|n| base + 12 + n * 16)
        .find(|at| d.get(*at..at + 4) == Some(b"cmap")).and_then(|at| u32_at(d, at + 8))?;
    for n in 0..u16_at(d, cmap + 2)? {
        let table = cmap + u32_at(d, cmap + 8 + n * 8)?;
        // A range whose start lies past its end never matches a lookup.
        match u16_at(d, table)? {
            4 => {
                let size = u16_at(d, table + 6)?;
                for i in (0..size).step_by(2) {
                    let (end, start) = (table + 14 + i, table + 16 + size + i);
                    let last = u16_at(d, end)?;
                    if PUA.contains(&(u16_at(d, start)? as u32)) && PUA.contains(&(last as u32)) {
                        d.get_mut(start..start + 2)?.copy_from_slice(&(last as u16 + 1).to_be_bytes());
                    }
                }
            }
            12 => for i in 0..u32_at(d, table + 12)? {
                let group = table + 16 + i * 12;
                let last = u32_at(d, group + 4)? as u32;
                if PUA.contains(&(u32_at(d, group)? as u32)) && PUA.contains(&last) {
                    d.get_mut(group..group + 4)?.copy_from_slice(&(last + 1).to_be_bytes());
                }
            },
            _ => {}
        }
    }
    Some(())
}
fn face(name: &str, weight: u16) -> Option<FontData> {
    let name = if name == "Commit Mono" { "CommitMono" } else { name };
    let q = fontdb::Query { families: &[fontdb::Family::Name(name)], weight: fontdb::Weight(weight), ..Default::default() };
    let id = db().query(&q)?;
    db().with_face_data(id, |d, i| {
        let mut data = d.to_vec();
        drop_private_use(&mut data, i as usize);
        let mut f = FontData::from_owned(data);
        f.index = i;
        // A variable font holds every weight in one file, so the weight must be asked for.
        if let Some(ax) = f.variation_axes().iter().find(|a| a.tag == egui::epaint::text::Tag::new(b"wght")) {
            let w = (weight as f32).clamp(ax.range.min, ax.range.max);
            f.tweak.coords = egui::epaint::text::VariationCoords::new([(b"wght", w)]);
        }
        f
    })
}

pub fn load_fonts(ctx: &egui::Context, ui_font: &str, code_font: &str, preview_name: &str) {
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
    let ui = first_of("ui", ui_font, ui_fallbacks, 400, &mut put);
    let uib = first_of("ui-b", ui_font, ui_fallbacks, 600, &mut put);
    let code = first_of("code", code_font, mono_fallbacks, 400, &mut put);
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
            let header = t.header;
            let header = if t.halo { t.panel } else { header };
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
    fn layout_boundaries_and_legacy_density() {
        assert_eq!([599.,600.,839.,840.].map(page_margin), [12,16,16,24]);
        for compact in [false,true] {
            let mut s = Settings {compact,..Default::default()};
            for n in 0..=25 {
                s.palette.spacing = n;
                s.palette.nav_gap = n;
                s.palette.row_height = n+28;
                let t = Theme::new(&s);
                assert!(t.gap >= 4.);
                for v in [t.gap,t.nav_gap,t.row_height] { assert_eq!(v % 4.,0.); }
            }
        }
    }

    #[test]
    fn motion_switch_controls_panels_and_scrolling() {
        let ctx=egui::Context::default();
        for animations in [true,false,true] {
            let t=Theme::new(&Settings {animations, smooth_scroll: !animations,..Default::default()});
            t.apply(&ctx,1.);
            let style=ctx.global_style();
            assert_eq!(style.animation_time>0.,animations);
            assert_eq!(style.scroll_animation.duration.max>0.,!animations);
        }
    }
}

#[test]
fn icons_win_over_symbols_inside_text_fonts() {
    use egui_phosphor::regular as ic;
    let icons = [ic::FOLDER_SIMPLE, ic::GEAR_SIX, ic::CHART_BAR, ic::DOTS_THREE, ic::ARROW_UP, ic::CARET_DOWN, ic::EYE, ic::GIT_BRANCH];
    // Each icon must look the same whichever text font is in front of it.
    let shapes = |font: &str| {
        let ctx = egui::Context::default();
        load_fonts(&ctx, font, "Commit Mono", "");
        let mut out = vec![];
        let mut o = ctx.run_ui(Default::default(), |ui| {
            for family in [FontFamily::Proportional, bold(), FontFamily::Monospace] {
                for icon in icons {
                    let g = ui.painter().layout_no_wrap(icon.into(), FontId::new(32., family.clone()), Color32::WHITE);
                    let glyph = &g.rows[0].glyphs[0];
                    out.push((glyph.uv_rect.size.x.round() as i32, glyph.uv_rect.size.y.round() as i32));
                }
            }
        });
        o.textures_delta.clear();
        out
    };
    let expected = shapes("A font that is not installed");
    assert!(expected.iter().all(|s| s.0 > 0));
    assert_eq!(shapes("Inter"), expected);
}

#[test]
fn resend_fonts_are_available() {
    assert!(face("Inter", 400).is_some());
    assert!(face("Commit Mono", 400).is_some());
}
