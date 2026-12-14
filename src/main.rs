#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod acp;
mod api;
mod browser;
mod claude;
mod copies;
mod diagram;
mod codex;
mod engine;
mod hub;
mod model;
mod mcp_share;
mod layout;
mod project;
mod remote;
mod settings;
mod snap;
mod store;
mod svg;
mod talk;
mod term;
mod work;
mod ui;
mod util;
mod workspace;

fn main() -> eframe::Result {
    if std::env::args().any(|a| a == "--mcp-bridge") {
        hub::bridge_main();
        return Ok(());
    }
    let set = settings::Settings::load();
    // Scanning installed fonts takes a moment, and startup needs it.
    let warm = std::thread::spawn(|| {
        ui::theme::db();
    });
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(if util::design_preview() { "Tandem · Design preview" } else { "Tandem" })
            .with_icon(icon())
            .with_inner_size(set.window)
            .with_min_inner_size([760.0, 480.0]),
        centered: true,
        // OpenGL: AMD drivers keep a core busy while idle under Vulkan and DirectX 12.
        renderer: eframe::Renderer::Glow,
        // eframe paints synchronously inside Windows size events. Waiting for a second
        // display interval here can hold up the next drag event; DWM presents the window.
        #[cfg(windows)]
        glow_options: eframe::egui_glow::GlowConfiguration { vsync: false, ..Default::default() },
        ..Default::default()
    };
    let _ = warm.join();
    eframe::run_native("Tandem", opts, Box::new(move |cc| Ok(Box::new(ui::App::new(cc, set)?))))
}

/// Two overlapping discs, one per agent.
fn icon() -> egui::IconData {
    let n = 64usize;
    let mut rgba = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let d = |cx: f32| ((x as f32 - cx).powi(2) + (y as f32 - 32.0).powi(2)).sqrt();
            let a = |r: f32| (21.0 - r + 0.5).clamp(0.0, 1.0);
            let (l, r) = (a(d(22.0)), a(d(42.0)));
            let k = r * 0.9;
            let mix = |p: f32, q: f32| p * (1.0 - k) + q * k;
            let (cr, cg, cb) = if l > 0.0 { (mix(211.0, 23.0), mix(112.0, 159.0), mix(63.0, 168.0)) } else { (23.0, 159.0, 168.0) };
            let i = (y * n + x) * 4;
            rgba[i..i + 4].copy_from_slice(&[cr as u8, cg as u8, cb as u8, (l.max(r) * 255.0) as u8]);
        }
    }
    egui::IconData { rgba, width: n as u32, height: n as u32 }
}
