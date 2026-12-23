//! Only explicit local actions can launch a terminal. Notification text and
//! GitHub release notes are display data, never shell input.
use super::*;
use std::time::Instant;

type Command = (String, String, Vec<String>);

struct Notice {
    text: String,
    error: bool,
    command: Option<Command>,
    id: Id,
    since: Instant,
    count: usize,
}

#[derive(Default)]
pub(super) struct Notices(Vec<Notice>);

impl Notice {
    fn card(&self, ui: &mut Ui, t: &Theme, prefs: &mut prefs::Prefs) -> InnerResponse<bool> {
        let (color, glyph, label) = if self.command.is_some() {
            (t.accent, ic::TERMINAL_WINDOW, "Review command")
        } else if self.error {
            (t.bad, ic::WARNING_CIRCLE, "Attention")
        } else {
            (t.good, ic::CHECK_CIRCLE, "Tandem")
        };
        Frame::popup(ui.style())
            .fill(t.raised)
            .stroke(Stroke::new(1., t.tint(color, 0.4)))
            .inner_margin(Margin::symmetric(12, 9))
            .show(ui, |ui| {
                let mut close = false;
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(glyph).size(17.).color(color));
                    ui.label(strong(label, t, -0.5));
                    if self.count > 1 {
                        ui.label(txt(format!("×{}", self.count), t, -1., t.muted));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = icon(ui, t, ic::X, "Dismiss").clicked();
                    });
                });
                ui.add(Label::new(txt(&self.text, t, -0.5, t.text)).wrap());
                if let Some((_, exe, args)) = &self.command {
                    let line = std::iter::once(exe)
                        .chain(args)
                        .map(|s| {
                            if s.is_empty() || s.contains(char::is_whitespace) {
                                format!("\"{s}\"")
                            } else {
                                s.clone()
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(" ");
                    ui.add(Label::new(RichText::new(&line).monospace().color(t.accent)).wrap());
                    ui.horizontal_wrapped(|ui| {
                        if primary(ui, t, "Run command").clicked() {
                            prefs.run = self.command.clone();
                            close = true;
                        }
                        if plain(ui, t, "Copy").clicked() {
                            ui.ctx().copy_text(line);
                        }
                    });
                }
                close
            })
    }
}

impl Notices {
    fn push(&mut self, text: String, error: bool, command: Option<Command>) {
        let old = self
            .0
            .iter()
            .position(|n| n.text == text && n.error == error && n.command == command);
        let count = old.map_or(1, |i| self.0.remove(i).count + 1);
        self.0.insert(
            0,
            Notice {
                id: Id::unique(("notice", &text, &command, error)),
                text,
                error,
                command,
                since: Instant::now(),
                count,
            },
        );
        if self.0.len() > 32 {
            let oldest = self
                .0
                .iter()
                .rposition(|n| n.command.is_none())
                .unwrap_or(32);
            self.0.remove(oldest);
        }
    }

    pub fn show(&mut self, ctx: &Context, t: &Theme, e: &mut Engine, prefs: &mut prefs::Prefs) {
        for (text, error, _) in e.toasts.drain(..) {
            self.push(text, error, None);
        }
        if let Some(cmd) = prefs.command.take() {
            self.push(cmd.0.clone(), false, Some(cmd));
        }
        if self.0.is_empty() {
            return;
        }
        let screen = ctx.content_rect();
        let width = (screen.width() - 32.).clamp(140., 380.);
        let mut remove = None;
        Area::new(Id::unique("toasts"))
            .anchor(
                Align2::RIGHT_TOP,
                vec2(-14., if t.compact { 46. } else { 62. }),
            )
            .order(Order::Foreground)
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 5.;
                ScrollArea::vertical()
                    .max_height((screen.height() * 0.55).max(120.))
                    .show(ui, |ui| {
                        for (i, n) in self.0.iter_mut().enumerate() {
                            let lifetime = engine::toast_lifetime(n.error).as_secs_f32();
                            let age = n.since.elapsed().as_secs_f32();
                            let left = lifetime - age;
                            let command = n.command.is_some();
                            let card = ui
                                .push_id(n.id, |ui| {
                                    if t.anim && !command {
                                        ui.multiply_opacity((left / 0.18).clamp(0., 1.));
                                    }
                                    n.card(ui, t, prefs)
                                })
                                .inner;
                            if card.inner {
                                remove = Some(i);
                            }
                            let card = card.response;
                            if !command && card.contains_pointer() {
                                n.since = Instant::now();
                                ctx.request_repaint_after_secs(lifetime);
                            } else if !command {
                                if t.anim && left <= 0.18 {
                                    ctx.request_repaint();
                                } else {
                                    ctx.request_repaint_after_secs(
                                        (left - if t.anim { 0.18 } else { 0. }).max(0.),
                                    );
                                }
                            }
                        }
                    });
            });
        if let Some(i) = remove {
            self.0.remove(i);
            ctx.request_repaint();
        }
        let before = self.0.len();
        self.0
            .retain(|n| n.command.is_some() || n.since.elapsed() < engine::toast_lifetime(n.error));
        if before != self.0.len() {
            ctx.request_repaint();
        }
    }
}

pub(super) fn changelog(ctx: &Context, t: &Theme, #[cfg_attr(not(windows), allow(unused_variables))] e: &mut Engine) -> bool {
    let mut close = false;
    let id = Id::unique("changelog");
    let modal = Modal::new(id)
        .area(Modal::default_area(id).fade_in(false))
        .frame(
            Frame::window(&ctx.global_style())
                .inner_margin(18)
                .corner_radius(t.r()),
        )
        .show(ctx, |ui| {
            ui.set_width((ctx.content_rect().width() - 70.).clamp(200., 560.));
            ui.horizontal(|ui| {
                ui.label(strong("Changelog", t, 5.));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = icon(ui, t, ic::X, "Close changelog").clicked();
                });
            });
            ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 148.).clamp(100., 480.))
                .show(ui, |ui| {
                    #[cfg(windows)]
                    if let Some(notes) = e.updater.release_notes() {
                        section(
                            ui,
                            t,
                            if e.updater.available() {
                                "Available update"
                            } else {
                                "Installed update · restart pending"
                            },
                        );
                        ui.add(
                            Label::new(txt(
                                if notes.is_empty() {
                                    "No release notes were published for this update."
                                } else {
                                    notes
                                },
                                t,
                                0.,
                                t.text,
                            ))
                            .wrap(),
                        );
                        ui.separator();
                    }
                    #[cfg(windows)]
                    if e.updater.release_notes().is_some() {
                        section(ui, t, "Running version");
                    }
                    md::show(
                        ui,
                        t,
                        &md::parse(include_str!("../../CHANGELOG.md")),
                        t.text,
                    );
                });
            #[cfg(windows)]
            if e.updater.available() {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if primary(ui, t, "Download and install").clicked() {
                        e.updater.start(ctx, true);
                        close = true;
                    }
                    if plain(ui, t, "Later").clicked() {
                        close = true;
                    }
                });
            }
        });
    !close && !modal.should_close()
}
