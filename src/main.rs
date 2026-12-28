#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod acp;
mod api;
mod billing;
mod api_files;
mod attachments;
mod media;
mod browser;
mod catalog;
mod claude;
mod copies;
mod diagram;
mod codex;
mod engine;
mod game_dev;
mod hub;
mod grok_bots;
mod model;
mod mcp_share;
mod project;
mod remote;
mod services;
mod settings;
mod sounds;
mod snap;
mod store;
mod svg;
mod talk;
mod term;
mod timelapse;
mod work;
mod ui;
mod util;
#[cfg(any(windows, target_os = "linux"))]
mod updater;
#[cfg(any(windows, all(unix, not(target_os = "macos"), feature = "voice")))]
mod voice;
mod workspace;

fn main() -> eframe::Result {
    if std::env::args().any(|a| a == "--mcp-bridge") {
        hub::bridge_main();
        return Ok(());
    }
    #[cfg(target_os = "linux")]
    if std::env::args().nth(1).as_deref() == Some(updater::SELF_CHECK) {
        // Getting here proves this build loads on this system.
        return Ok(());
    }
    #[cfg(any(windows, target_os = "linux"))]
    updater::wait_for_previous_instance();
    let set = settings::Settings::load();
    // Scanning installed fonts takes a moment, and startup needs it.
    let warm = std::thread::spawn(|| {
        ui::theme::db();
    });
    let opts = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("tandem")
            .with_title(if util::design_preview() { "Tandem · Design preview" } else { "Tandem" })
            .with_icon(icon())
            // The saved viewport is in zoomed points. Native creation precedes
            // Theme::apply, so convert back to window points before applying zoom.
            .with_inner_size(set.window.map(|points| points * set.scale))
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

fn icon() -> egui::IconData {
    egui::IconData { rgba: ui::widgets::brand_pixels(64).into_raw(), width: 64, height: 64 }
}
