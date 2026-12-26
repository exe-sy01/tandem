use super::*;
use crate::settings::{Look, Palette};

pub const PATTERNS: [&str; 11] = [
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
];

// Canvas, sidebar, surfaces, type, secondary type, highlight, contrast, third accent.
const SETS: [(&str, [u32; 8], u8); 10] = [
    (
        "Polar Current",
        [
            0x081828, 0x05101e, 0x122c41, 0xe7fcff, 0x99bbce, 0x51f7d4, 0x89afff, 0xf7c785,
        ],
        16,
    ),
    (
        "Voltage",
        [
            0x12113e, 0x0b0828, 0x24225b, 0xf2f4ff, 0xbbbcef, 0xe0ff36, 0x65d5ff, 0xff90db,
        ],
        4,
    ),
    (
        "Blood Orange",
        [
            0x241111, 0x180c0f, 0x3a1c1a, 0xfff5e9, 0xe2b4a1, 0xff8552, 0xffcb55, 0xff89ac,
        ],
        19,
    ),
    (
        "Moss & Brass",
        [
            0x111e19, 0x08150f, 0x20362b, 0xf3f3db, 0xb6c9ab, 0xffcd70, 0x81edaa, 0xb6dfff,
        ],
        8,
    ),
    (
        "Risograph",
        [
            0xfff4dc, 0xf3dfbd, 0xfffbed, 0x272038, 0x66566a, 0x4030bb, 0xbd3041, 0x006d68,
        ],
        3,
    ),
    (
        "Ultraviolet",
        [
            0x1a0c30, 0x100720, 0x321948, 0xfff3ff, 0xd2afe5, 0xff76cd, 0xb7a2ff, 0x67e9f8,
        ],
        15,
    ),
    (
        "Lagoon",
        [
            0xe1faf7, 0xc0e9e7, 0xf7fffe, 0x062e3b, 0x365d69, 0x005ac0, 0x007267, 0x99325e,
        ],
        20,
    ),
    (
        "Carbon Racing",
        [
            0x131517, 0x080a0c, 0x25292f, 0xf3f6fa, 0xadb5c0, 0xff585e, 0xffc645, 0xa8d6ff,
        ],
        2,
    ),
    (
        "Event Horizon",
        [
            0x0c0e1a, 0x070811, 0x1c2037, 0xf1efff, 0xb0b6d4, 0xc4a2ff, 0xff9986, 0x85f9ff,
        ],
        12,
    ),
    (
        "Orchid Press",
        [
            0xffedf6, 0xf3d5eb, 0xfff9fc, 0x371431, 0x714469, 0x981363, 0x5f39a3, 0x14605f,
        ],
        10,
    ),
];
fn unpack(n: u32) -> [u8; 3] {
    let [_, r, g, b] = n.to_be_bytes();
    [r, g, b]
}
fn blend(a: [u8; 3], b: [u8; 3], k: f32) -> [u8; 3] {
    std::array::from_fn(|i| (a[i] as f32 * (1. - k) + b[i] as f32 * k).round() as u8)
}
pub(super) fn palette(index: usize, rotation: usize, tint: u8) -> Palette {
    if index == 0 {
        return Palette::default();
    }
    let (_, colors, radius) = SETS[index - 1];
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
        radius,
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
    p.radius = 3 + seed[3] % 17;
    p.background = 1 + seed[4] % 10;
    p.intensity = 4 + seed[5] % 8;
    p.spacing = 6 + seed[7] % 5;
    look.palette = p;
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
            .width(175.)
            .height(385.)
            .show_ui(ui, |ui| {
                for (name, p) in builtins() {
                    ui.horizontal(|ui| {
                        dots(ui, p);
                        if ui.selectable_label(active == *name, *name).clicked() {
                            look.palette = p.clone();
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
        if primary(ui, t, &format!("{}  Randomise", ic::SHUFFLE)).clicked() {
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
                10 => line(11. * x + 7. * y).max(line(11. * x - 7. * y)) * (0.3 + 0.7 * y),
                _ => 0.,
            };
            pixels.push(Color32::from_white_alpha((255. * a) as u8));
        }
    }
    ColorImage::new([w, h], pixels)
}
pub fn backdrop(ui: &Ui, t: &Theme, rect: Rect) {
    if t.background == 0 || t.intensity == 0 || !ui.is_rect_visible(rect) {
        return;
    }
    let id = Id::unique(("motif", t.background));
    let texture = ui
        .data(|d| d.get_temp::<TextureHandle>(id))
        .unwrap_or_else(|| {
            let handle = ui
                .ctx()
                .load_texture("motif", mask(t.background), TextureOptions::LINEAR);
            ui.data_mut(|d| d.insert_temp(id, handle.clone()));
            handle
        });
    ui.painter().image(
        texture.id(),
        rect,
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        t.pattern_color.gamma_multiply(t.intensity as f32 / 100.),
    );
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn collection_and_shuffle_keep_preferences() {
        assert_eq!(builtins().len(), 11);
        for (i, (_, p)) in builtins().iter().enumerate() {
            assert_eq!(p.background as usize, i);
            if i > 0 {
                assert!(mask(i as u8).pixels.iter().any(|p| p.a() > 20));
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
