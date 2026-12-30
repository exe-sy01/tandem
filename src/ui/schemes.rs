use super::*;
use crate::settings::{Look, Palette};

pub const PATTERNS: [&str; 17] = [
    "None",
    "Aurora",
    "Blueprint",
    "Solar rings",
    "Contours",
    "Halftone",
    "Prism",
    "Waves",
    "Crosshatch",
    "Constellation",
    "Lattice",
    "Spotlight",
    "Neon grid",
    "Embers",
    "Currents",
    "Starfall",
    "Scanlines",
];

// Canvas, sidebar, surfaces, type, secondary type, highlight, contrast, third accent.
const SETS: [(&str, [u32; 8]); 10] = [
    (
        "Polar Current",
        [
            0x081828, 0x05101e, 0x122c41, 0xe7fcff, 0x99bbce, 0x51f7d4, 0x89afff, 0xf7c785,
        ],
    ),
    (
        "Voltage",
        [
            0x12113e, 0x0b0828, 0x24225b, 0xf2f4ff, 0xbbbcef, 0xe0ff36, 0x65d5ff, 0xff90db,
        ],
    ),
    (
        "Blood Orange",
        [
            0x241111, 0x180c0f, 0x3a1c1a, 0xfff5e9, 0xe2b4a1, 0xff8552, 0xffcb55, 0xff89ac,
        ],
    ),
    (
        "Moss & Brass",
        [
            0x111e19, 0x08150f, 0x20362b, 0xf3f3db, 0xb6c9ab, 0xffcd70, 0x81edaa, 0xb6dfff,
        ],
    ),
    (
        "Risograph",
        [
            0xfff4dc, 0xf3dfbd, 0xfffbed, 0x272038, 0x66566a, 0x4030bb, 0xbd3041, 0x006d68,
        ],
    ),
    (
        "Ultraviolet",
        [
            0x1a0c30, 0x100720, 0x321948, 0xfff3ff, 0xd2afe5, 0xff76cd, 0xb7a2ff, 0x67e9f8,
        ],
    ),
    (
        "Lagoon",
        [
            0xe1faf7, 0xc0e9e7, 0xf7fffe, 0x062e3b, 0x365d69, 0x005ac0, 0x007267, 0x99325e,
        ],
    ),
    (
        "Carbon Racing",
        [
            0x131517, 0x080a0c, 0x25292f, 0xf3f6fa, 0xadb5c0, 0xff585e, 0xffc645, 0xa8d6ff,
        ],
    ),
    (
        "Event Horizon",
        [
            0x0c0e1a, 0x070811, 0x1c2037, 0xf1efff, 0xb0b6d4, 0xc4a2ff, 0xff9986, 0x85f9ff,
        ],
    ),
    (
        "Orchid Press",
        [
            0xffedf6, 0xf3d5eb, 0xfff9fc, 0x371431, 0x714469, 0x981363, 0x5f39a3, 0x14605f,
        ],
    ),
];
fn unpack(n: u32) -> [u8; 3] {
    let [_, r, g, b] = n.to_be_bytes();
    [r, g, b]
}
fn blend(a: [u8; 3], b: [u8; 3], k: f32) -> [u8; 3] {
    std::array::from_fn(|i| (a[i] as f32 * (1. - k) + b[i] as f32 * k).round() as u8)
}
pub(super) const RESEND: usize = SETS.len() + 1;
pub(super) const HALO: usize = RESEND + 1;
pub(super) const ARCADE: usize = HALO + 1;
pub(super) const EMBER: usize = ARCADE + 1;
pub(super) const ABYSS: usize = EMBER + 1;
pub(super) const NEBULA: usize = ABYSS + 1;
pub(super) const PHOSPHOR: usize = NEBULA + 1;

pub(super) fn palette(index: usize, rotation: usize, tint: u8) -> Palette {
    if index == RESEND { return Palette::resend(); }
    if index == HALO { return Palette::halo(); }
    if index == ARCADE { return Palette::arcade(); }
    if index == EMBER { return Palette::ember(); }
    if index == ABYSS { return Palette::abyss(); }
    if index == NEBULA { return Palette::nebula(); }
    if index == PHOSPHOR { return Palette::phosphor(); }
    if index == 0 {
        return Palette::default();
    }
    let (_, colors) = SETS[index - 1];
    let [bg, panel, raised, text, muted, a, b, c] = colors.map(unpack);
    let light = bg[1] > 128;
    let colors = [a, b, c];
    let accents: [_; 3] = std::array::from_fn(|i| {
        blend(
            colors[(rotation + i) % 3],
            colors[(rotation + i + 1) % 3],
            tint as f32 / 255.,
        )
    });
    let [accent, secondary, third] = accents;
    Palette {
        bg,
        panel,
        raised,
        text,
        muted,
        accent,
        line: blend(raised, muted, 0.34),
        bubble: blend(raised, accent, 0.16),
        thinking: blend(bg, secondary, 0.09),
        command: panel,
        peer: blend(bg, third, 0.09),
        bad: unpack(if light { 0xab1026 } else { 0xff7b81 }),
        good: unpack(if light { 0x00664b } else { 0x74efb1 }),
        warn: unpack(if light { 0x854400 } else { 0xffce69 }),
        thinking_ink: Some(secondary),
        command_ink: Some(accent),
        peer_ink: Some(third),
        agents: std::array::from_fn(|i| {
            Some([secondary, accent, third, blend(accent, third, 0.4)][i % 4])
        }),
        background: index as u8,
        intensity: if light { 6 } else { 9 },
        pattern_color: Some(secondary),
        header: Some(blend(panel, bg, 0.56)),
        active_nav: Some(blend(panel, accent, 0.20)),
        field: Some(blend(raised, muted, 0.10)),
        code_block: Some(if light { [246, 244, 246] } else { panel }),
        syntax: if light {
            md::syntax_names()
                .position(|n| n.contains("light"))
                .map_or(255, |i| i as u8 + 1)
        } else {
            0
        },
        ..Default::default()
    }
}

pub fn randomise(look: &mut Look) {
    let seed = *uuid::Uuid::new_v4().as_bytes();
    let mut p = palette(
        1 + seed[0] as usize % 10,
        seed[1] as usize % 3,
        seed[2] % 88,
    );
    p.background = 1 + seed[4] % 10;
    p.intensity = 4 + seed[5] % 8;
    look.palette = p;
}

/// Upgrade only unmodified factory presets. Saved custom looks keep their overrides.
pub(super) fn upgrade(p: &mut Palette) {
    let legacy_radii = [11, 16, 4, 19, 8, 3, 15, 20, 2, 12, 10];
    for (i, (_, current)) in builtins().iter().take(legacy_radii.len()).enumerate() {
        let mut old = current.clone();
        old.nav_gap = 7;
        old.radius = legacy_radii[i];
        if i == 0 {
            old.muted = [171; 3];
            old.line = [54; 3];
            old.raised = [34; 3];
            old.accent = [234; 3];
        }
        if *p == old {
            *p = current.clone();
            break;
        }
    }
}

/// Move people on the former factory default to the current one, once per revision.
/// Their look stays in Saved themes, and a later choice of an older theme sticks.
pub(super) fn upgrade_settings(s: &mut Settings) {
    upgrade(&mut s.palette);
    let from = std::mem::replace(&mut s.default_theme_revision, 2);
    let resend = Palette::resend();
    // Reshaped corners still count as the Resend default. Other edits are a custom look.
    let old = match from {
        0 if s.palette == Palette::default() => "Previous Monochrome",
        0 | 1 if Palette { radius: resend.radius, ..s.palette.clone() } == resend => "Previous Resend",
        _ => return,
    };
    let previous = Look::from_settings(s);
    if !s.themes.values().any(|look| *look == previous) {
        let mut name = old.to_owned();
        for i in 2.. {
            if !s.themes.contains_key(&name) { break; }
            name = format!("{old} {i}");
        }
        s.themes.insert(name, previous);
    }
    s.palette = Palette::halo();
    s.ui_font = "Inter".into();
    s.code_font = "Commit Mono".into();
}

fn builtins() -> &'static Vec<(&'static str, Palette)> {
    static LIST: std::sync::OnceLock<Vec<(&str, Palette)>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| {
        std::iter::once(("Monochrome", Palette::default()))
            .chain(
                SETS.iter()
                    .enumerate()
                    .map(|(i, set)| (set.0, palette(i + 1, 0, 0))),
            )
            .chain([
                ("Resend", Palette::resend()),
                ("Halo", Palette::halo()),
                ("Arcade", Palette::arcade()),
                ("Ember", Palette::ember()),
                ("Abyss", Palette::abyss()),
                ("Nebula", Palette::nebula()),
                ("Phosphor", Palette::phosphor()),
            ])
            .collect()
    })
}
fn dots(ui: &mut Ui, p: &Palette) {
    let (r, _) = ui.allocate_exact_size(vec2(51., 18.), Sense::hover());
    for (i, [r1, g, b]) in [p.panel, p.accent, p.agents[0].unwrap_or(p.text)]
        .into_iter()
        .enumerate()
    {
        ui.painter().circle(
            r.left_center() + vec2(8. + i as f32 * 16., 0.),
            6.,
            Color32::from_rgb(r1, g, b),
            Stroke::new(0.5, Color32::GRAY),
        );
    }
}
pub fn chooser(ui: &mut Ui, t: &Theme, look: &mut Look, s: &Settings) {
    let active = builtins()
        .iter()
        .find(|(_, p)| p == &look.palette)
        .map(|(name, _)| *name)
        .or_else(|| {
            s.themes
                .iter()
                .find(|(_, l)| *l == look)
                .map(|(n, _)| n.as_str())
        })
        .unwrap_or("Custom");
    ui.horizontal_wrapped(|ui| {
        dots(ui, &look.palette);
        ComboBox::from_id_salt("scheme-picker")
            .selected_text(active)
            .width(176.)
            .show_choices(ui, |ui| {
                let themes = builtins();
                for (name, p) in themes[RESEND..].iter().rev().chain(&themes[..RESEND]) {
                    ui.horizontal(|ui| {
                        dots(ui, p);
                        if ui.selectable_label(active == *name, *name).clicked() {
                            look.palette = p.clone();
                            if matches!(*name, "Resend" | "Halo") {
                                look.ui_font = "Inter".into();
                                look.code_font = "Commit Mono".into();
                            }
                            ui.close();
                        }
                    });
                }
                if !s.themes.is_empty() {
                    ui.separator();
                    ui.label("Saved themes");
                }
                for (name, l) in &s.themes {
                    ui.horizontal(|ui| {
                        dots(ui, &l.palette);
                        if ui.selectable_label(active == name, name).clicked() {
                            *look = l.clone();
                            ui.close();
                        }
                    });
                }
            });
        if plain(ui, t, &format!("{}  Randomise", ic::SHUFFLE)).clicked() {
            randomise(look);
        }
    });
}

// One neutral alpha mask per motif. Theme and intensity changes only re-tint it.
fn mask(kind: u8) -> ColorImage {
    let (w, h) = (640, 400);
    let mut pixels = Vec::with_capacity(w * h);
    for j in 0..h {
        for i in 0..w {
            let x = i as f32 / w as f32;
            let y = j as f32 / h as f32;
            let ring = ((x - 0.86).powi(2) * 2.56 + (y - 0.24).powi(2)).sqrt();
            let line = |v: f32| (1. - (v - v.round()).abs() * 14.).max(0.);
            let cell = |f: f32| ((f - f.round()).abs() * 8.).min(1.);
            let a = match kind {
                1 => {
                    (1. - (y - 0.29 - 0.19 * (x * 6.3).sin()).abs() * 3.)
                        .max(0.)
                        .powi(2)
                        * (0.35 + 0.65 * x)
                }
                2 => line(x * 24.).max(line(y * 15.)) * (0.4 + 0.6 * x),
                3 => line(ring * 14.) * (1. - ring).max(0.),
                4 => {
                    line(12. * y + 1.1 * (x * 8. + y * 4.).sin() + 0.8 * (x * 15. - y * 5.).cos())
                        * (0.45 + 0.55 * y)
                }
                5 => (1. - cell(x * 48.).hypot(cell(y * 30.)) * 0.78).max(0.) * (0.5 + x * 0.5),
                6 => {
                    ((x + y * 0.62) * 5.).fract()
                        * ((x - y * 0.62) * 5.).rem_euclid(1.)
                        * (0.4 + x * 0.6)
                }
                7 => line(16. * y + 0.55 * (x * 12. + y * 4.).sin()) * y,
                8 => line(32. * x + 20. * y).max(line(32. * x - 20. * y) * 0.45) * 0.66,
                9 => {
                    let hash =
                        (i as u32).wrapping_mul(2654435761) ^ (j as u32).wrapping_mul(2246822519);
                    if hash % 251 == 0 {
                        1.
                    } else {
                        0.35 * (1. - ring).max(0.).powi(3)
                    }
                }
                // A slatted sun melting into a perspective grid floor.
                12 => {
                    let sun = ((x - 0.5).powi(2) + (y - 0.28).powi(2) * 1.4).sqrt();
                    let melt = (1. - (y - 0.40).max(0.) * 8.).max(0.);
                    let disc = (1. - sun / 0.19).max(0.) * (0.25 + 0.75 * line(y * 18.)) * melt;
                    let horizon = 0.40f32;
                    let mut grid = 0f32;
                    if y > horizon {
                        let t = ((y - horizon) / (1. - horizon)).min(1.);
                        for k in -7..=7 {
                            let xv = 0.5 + k as f32 / 7. * (0.04 + 1.5 * t * t);
                            grid = grid
                                .max((1. - (x - xv).abs() * 90. / (0.3 + t)).max(0.) * (0.15 + 0.85 * t));
                        }
                        for n in 1..=9 {
                            let yh = horizon + (1. - horizon) * (n as f32 / 9.).powf(2.4);
                            grid = grid.max((1. - (y - yh).abs() * 160.).max(0.) * (0.2 + 0.8 * t));
                        }
                    }
                    grid.max(disc) * (0.7 + 0.3 * x)
                }
                // Sparks rising off a warm floor.
                13 => {
                    let gx = (i / 9) as u32;
                    let gy = (j / 9) as u32;
                    let h = gx.wrapping_mul(2654435761) ^ gy.wrapping_mul(2246822519);
                    let ember = if h % 89 < 8 {
                        let cx = (gx * 9 + (h >> 8) % 9) as f32 + 0.5;
                        let cy = (gy * 9 + (h >> 16) % 9) as f32 + 0.5;
                        let d = ((i as f32 - cx).powi(2) + (j as f32 - cy).powi(2)).sqrt();
                        let r = 1.8 + (h % 3) as f32 * 1.4;
                        (1. - d / r).max(0.) * (0.35 + 0.65 * (1. - y)) * 1.3
                    } else {
                        0.
                    };
                    (ember + (1. - y).powi(2) * 0.34).min(1.)
                }
                // Five slow streams of water.
                14 => {
                    let mut a = 0f32;
                    for k in 0..5 {
                        let yy = 0.14 + k as f32 * 0.18
                            + 0.05 * (x * 5.2 + k as f32 * 1.9).sin()
                            + 0.022 * (x * 11.3 - k as f32 * 1.1).sin();
                        a += (1. - (y - yy).abs() * 55.).max(0.) * (0.6 - k as f32 * 0.07);
                    }
                    (a * (0.55 + 0.45 * x)).min(1.)
                }
                // A cloudy band of stars falling diagonally.
                15 => {
                    let band_d = (x * 0.72 + 0.15 - y).abs();
                    let band = (-band_d * band_d * 42.).exp();
                    let coarse = ((i / 26) as u32).wrapping_mul(2654435761)
                        ^ ((j / 26) as u32).wrapping_mul(2246822519);
                    let cloud = band * (0.2 + 0.8 * ((coarse >> 8) % 1000) as f32 / 1000.);
                    let sx = (i / 5) as u32;
                    let sy = (j / 5) as u32;
                    let sh = sx.wrapping_mul(2654435761) ^ sy.wrapping_mul(2246822519);
                    let star = if sh % 47 < 3 {
                        let cx = (sx * 5 + (sh >> 8) % 5) as f32 + 0.5;
                        let cy = (sy * 5 + (sh >> 16) % 5) as f32 + 0.5;
                        let d = ((i as f32 - cx).powi(2) + (j as f32 - cy).powi(2)).sqrt();
                        let r = 1.2 + (sh % 3) as f32;
                        (1. - d / r).max(0.).powf(0.6)
                    } else {
                        0.
                    };
                    (cloud * 0.7 + star * (0.55 + 0.45 * band.max(0.5))).min(1.)
                }
                // A CRT sheet: scanlines, a faint aperture grille and a lit centre.
                16 => {
                    let vignette = (1. - ((x - 0.5).powi(2) * 1.6 + (y - 0.5).powi(2) * 2.4)).max(0.);
                    let scan = 0.55 + 0.45 * (y * std::f32::consts::TAU * 55.).cos();
                    let grille = 0.94 + 0.06 * (x * std::f32::consts::TAU * 90.).cos();
                    (0.10 + 0.5 * vignette) * scan * grille
                }
                // A lamp above the sheet. The grain keeps such a dark gradient free of bands.
                11 => {
                    let grain = (i as u32).wrapping_mul(2654435761) ^ (j as u32).wrapping_mul(2246822519).rotate_left(13);
                    let far = ((x - 0.5) * 1.35).hypot(y * 1.1);
                    let lit = (1. - far).max(0.).powf(1.8);
                    (lit + ((grain >> 16) % 64) as f32 / 64. * 0.16 * lit.sqrt()).min(1.)
                }
                10 => line(11. * x + 7. * y).max(line(11. * x - 7. * y)) * (0.3 + 0.7 * y),
                _ => 0.,
            };
            pixels.push(Color32::from_white_alpha((255. * a) as u8));
        }
    }
    ColorImage::new([w, h], pixels)
}
fn working_id() -> Id { Id::unique("workspace-light") }
/// How far the room has brightened because agents are working, from 0 to 1.
fn working(ctx: &Context) -> f32 { ctx.data(|d| d.get_temp(working_id())).unwrap_or(0.) }
pub fn brighten(ctx: &Context, t: &Theme, busy: bool) {
    let amount = if t.halo { ctx.animate_bool_with_time(working_id(), busy, if t.anim { 1.2 } else { 0. }) } else { 0. };
    ctx.data_mut(|d| d.insert_temp(working_id(), amount));
}
pub fn backdrop(ui: &Ui, t: &Theme, rect: Rect) {
    if t.background == 0 || t.intensity == 0 || !ui.is_rect_visible(rect) {
        return;
    }
    let id = Id::unique(("motif", t.background));
    let texture = ui
        .data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let handle = ui.ctx().load_texture(
                "motif",
                mask(t.background),
                TextureOptions {
                    wrap_mode: TextureWrapMode::MirroredRepeat,
                    ..TextureOptions::LINEAR
                },
            );
            ui.data_mut(|d| d.insert_temp(id, handle.clone()));
            handle
        });
    // While agents work, the motif drifts almost imperceptibly. Mirrored wrapping
    // hides the seam, and the busy-state repaint loop already pays for the frames,
    // so an idle window stays perfectly still at no extra cost.
    let mut uv = Rect::from_min_max(Pos2::ZERO, pos2(1., 1.));
    if t.anim && working(ui.ctx()) > 0. {
        let time = ui.input(|i| i.time) as f32;
        uv = uv.translate(vec2(time * 0.006, time * 0.0035));
    }
    ui.painter().image(
        texture.id(),
        rect,
        uv,
        t.pattern_color.gamma_multiply(t.intensity as f32 / 100. * (1. + working(ui.ctx()))),
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn factory_upgrade_preserves_custom_palettes() {
        let mut old = palette(1, 0, 0);
        old.radius = 16;
        old.nav_gap = 7;
        let mut custom = old.clone();
        custom.text = [245; 3];
        let saved = custom.clone();
        upgrade(&mut old);
        upgrade(&mut custom);
        assert!(old == palette(1, 0, 0));
        assert!(custom == saved);
    }

    #[test]
    fn shared_layout_and_contrast() {
        let mut s = Settings::default();
        let base = Theme::new(&s);
        for (name, p) in builtins() {
            s.palette = p.clone();
            let t = Theme::new(&s);
            // Halo's travelling highlight replaces the extra gap below the selection.
            assert_eq!((t.gap,if t.halo {base.nav_gap} else {t.nav_gap},t.row_height,t.size,t.code_size),
                       (base.gap,base.nav_gap,base.row_height,base.size,base.code_size));
            for (ink, surface) in [(t.text,t.bg),(t.muted,t.panel),(t.muted,t.raised),
                (t.text,t.field),(t.text,t.active_nav),(t.text,t.selection),(t.text,t.hover()),
                (t.link,t.bg),(t.accent,t.raised),(t.agent_text,t.bg),(t.user_text,t.bubble),
                (t.peer_ink,t.peer),(t.command_ink,t.command),(t.thinking_ink,t.thinking),
                (t.code_ink,t.inline_code),(t.terminal_text,t.terminal),(t.on(t.actions),t.actions),
                (t.on(t.bad),t.bad),(t.critical(t.bg),t.bg)] {
                assert!(theme::contrast(ink,surface) >= 4.5, "{name}: {ink:?} on {surface:?}");
            }
        }
    }

    #[test]
    fn collection_and_shuffle_keep_preferences() {
        assert_eq!(builtins().len(), 18);
        for (i, (_, p)) in builtins().iter().enumerate() {
            assert_eq!(p.background as usize, match i {
                RESEND => 0,
                HALO => 11,
                ARCADE..=PHOSPHOR => i - 1,
                _ => i,
            });
            if p.background > 0 {
                assert!(mask(p.background).pixels.iter().any(|p| p.a() > 20));
            }
            let mut settings = Settings::default();
            settings.palette = p.clone();
            let t = Theme::new(&settings);
            assert!(t.critical(t.bg).r() > t.critical(t.bg).g() + 80);
        }
        let mut look = Look::default();
        let original = look.clone();
        randomise(&mut look);
        assert_ne!(look.palette.background, 0);
        look.palette = original.palette.clone();
        assert!(look == original);
    }
}

#[test]
fn default_migration_is_one_time_and_preserves_custom_looks() {
    let mut s: Settings = serde_json::from_str(r#"{"palette":{},"ui_font":"Segoe UI"}"#).unwrap();
    assert_eq!(s.default_theme_revision, 0);
    let old = Look::from_settings(&s);
    upgrade_settings(&mut s);
    assert!(s.palette == Palette::halo());
    assert!(s.themes["Previous Monochrome"] == old);
    s.palette = Palette::default();
    upgrade_settings(&mut s);
    assert!(s.palette == Palette::default());
    s.palette.radius = 19;
    s.default_theme_revision = 0;
    upgrade_settings(&mut s);
    assert_eq!(s.palette.radius, 19);
    // Resend users move once, including with reshaped corners, and keep a way back.
    s.palette = Palette { radius: 0, ..Palette::resend() };
    s.default_theme_revision = 1;
    let old = Look::from_settings(&s);
    upgrade_settings(&mut s);
    assert!(s.palette == Palette::halo() && s.themes["Previous Resend"] == old);
    s.palette = Palette::resend();
    upgrade_settings(&mut s);
    assert!(s.palette == Palette::resend());
    // Recoloured Resend is somebody's own theme.
    s.palette.accent = [1, 2, 3];
    s.default_theme_revision = 1;
    let mine = s.palette.clone();
    upgrade_settings(&mut s);
    assert!(s.palette == mine);
}
