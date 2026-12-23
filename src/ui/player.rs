use super::*;
use crate::browser::{Browser, Cmd};
use serde_json::{Value, json};
use std::path::Path;

pub(super) struct Player {
    pub session: String,
    browser: Browser,
    frame: Option<TextureHandle>,
    state: Value,
    volume: f32,
    repeat: bool,
    viewport: (u32, u32),
    started: std::time::Instant,
}

fn timestamp(t: f64) -> String {
    let seconds = t as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

impl Player {
    pub fn new(ctx: &Context, chrome: &str, session: &str, path: &Path) -> Result<Self, String> {
        let exe = util::find_chrome(chrome).ok_or("Install Chrome, Chromium, Brave or Edge to play media.")?;
        if !path.is_file() {
            return Err("Media file unavailable.".into());
        }
        let ctx = ctx.clone();
        let browser = Browser::media(exe, path.into(), move || ctx.request_repaint());
        Ok(Self {
            session: session.into(),
            browser,
            frame: None,
            state: Value::Null,
            volume: 0.65,
            repeat: false,
            viewport: (0, 0),
            started: std::time::Instant::now(),
        })
    }

    pub fn show(&mut self, ui: &mut Ui, t: &Theme) {
        let (image, error) = {
            let mut view = self.browser.view.lock().unwrap();
            if let Some(state) = view.office_events.drain(..).last() {
                self.state = state;
            }
            (view.frame.take(), view.error.clone())
        };
        if !error.is_empty() {
            ui.label(txt(error, t, 0., t.bad));
            return;
        }
        if self.state["error"].as_u64().unwrap_or_default() != 0 {
            ui.label(txt("Playback failed. Check the file or try WAV, MP3, MP4 or WebM with a supported codec.",t,0.,t.warn));
            return;
        }
        if self.state["ready"] != true {
            if self.started.elapsed().as_secs() > 18 {
                ui.label("Could not load media. Check the file and its codec.");
            } else {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Loading media…");
                });
            }
            return;
        }
        let width = ui.available_width();
        let playing = self.state["playing"] == true;
        let mut toggle = false;
        if self.state["video"] == true {
            let height = (width * 0.5625).min((ui.available_height() - 145.).max(60.));
            let size = vec2(width, height);
            let pixels = size * ui.ctx().pixels_per_point().min(2.);
            let viewport = (pixels.x as u32, pixels.y as u32);
            if self.viewport != viewport {
                self.viewport = viewport;
                self.browser.send(Cmd::Resize(viewport.0, viewport.1, 1.));
            }
            if let Some(img) = image {
                if let Some(tex) = &mut self.frame {
                    tex.set(img, TextureOptions::LINEAR);
                } else {
                    self.frame = Some(ui.ctx().load_texture("video", img, TextureOptions::LINEAR));
                }
            }
            if let Some(tex) = &self.frame {
                toggle = ui
                    .add(Image::new((tex.id(), size)).sense(Sense::click()))
                    .clicked();
            } else {
                ui.allocate_space(size);
            }
        }
        let length = self.state["length"].as_f64().unwrap_or_default();
        let mut pos = self.state["time"].as_f64().unwrap_or_default();
        ui.add_space(6.);
        ui.horizontal(|ui| {
            toggle |= primary(ui, t, if playing { "Pause" } else { "Play" }).clicked();
            if plain(ui, t, "Stop").clicked() {
                self.browser
                    .send(Cmd::Media(json!({"play":false,"seek":0})));
            }
            if ui.checkbox(&mut self.repeat, "Loop").changed() {
                self.browser.send(Cmd::Media(json!({"loop":self.repeat})));
            }
        });
        if toggle {
            self.browser.send(Cmd::Media(json!({"play":!playing})));
        }
        ui.spacing_mut().slider_width = width - 6.;
        if length > 0.
            && ui
                .add(Slider::new(&mut pos, 0.0..=length).show_value(false))
                .changed()
        {
            self.browser.send(Cmd::Media(json!({"seek":pos})));
        }
        ui.label(txt(
            format!("{} / {}", timestamp(pos), timestamp(length)),
            t,
            -1.,
            t.muted,
        ));
        ui.label(format!("Volume  {:.0}%", self.volume * 100.));
        if ui
            .add(Slider::new(&mut self.volume, 0.0..=1.0).show_value(false))
            .changed()
        {
            self.browser.send(Cmd::Media(json!({"volume":self.volume})));
        }
    }
}
