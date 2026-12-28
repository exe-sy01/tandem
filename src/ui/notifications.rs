//! Only explicit local actions can launch a terminal. Notification text and
//! GitHub release notes are display data, never shell input.
use super::*;
use std::time::Instant;

#[derive(Clone, Debug, PartialEq, Hash)]
pub(super) struct Command {
    pub title: String,
    pub exe: String,
    pub args: Vec<String>,
    pub cwd: String,
}

impl Command {
    pub fn home((title, exe, args): (String, String, Vec<String>)) -> Self {
        let cwd = dirs::home_dir()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Self {
            title,
            exe,
            args,
            cwd,
        }
    }

    fn checkpoint(cwd: String) -> Option<Self> {
        let exe = crate::snap::git()?.to_string_lossy().into_owned();
        let store = crate::snap::store(&cwd);
        // Undo uses an isolated repository even when the project has no .git.
        // The traditional config syntax also works on Git versions before 2.45.
        let args = vec![
            format!("--git-dir={}", store.display()),
            "config".into(),
            "--local".into(),
            "advice.addIgnoredFile".into(),
            "false".into(),
        ];
        Some(Self {
            title: "Git checkpoint settings".into(),
            exe,
            args,
            cwd,
        })
    }
}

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

fn opacity(left: f32, fade: f32) -> f32 {
    if fade == 0. { return 1.; }
    let f = (left / fade).clamp(0., 1.);
    f * f * (3. - 2. * f)
}

impl Notice {
    fn card(&self, ui: &mut Ui, t: &Theme, prefs: &mut prefs::Prefs) -> InnerResponse<bool> {
        let (color, glyph, label) = if self.error {
            (t.critical(t.raised),ic::WARNING_CIRCLE,crate::sounds::source(&self.text).unwrap_or("Attention"))
        } else if self.command.is_some() {
            (t.accent, ic::TERMINAL_WINDOW, "Review command")
        } else {
            (t.good, ic::CHECK_CIRCLE, "Tandem")
        };
        Frame::popup(ui.style())
            .fill(t.raised)
            .stroke(Stroke::new(1., t.tint(color, 0.4)))
            .inner_margin(Margin::symmetric(12, 8))
            .show(ui, |ui| {
                let mut close = false;
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.label(RichText::new(glyph).size(17.).color(color));
                    ui.label(strong(label, t, -0.5).color(color));
                    if self.count > 1 {
                        ui.label(txt(format!("×{}", self.count), t, -1., t.muted));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = icon(ui, t, ic::X, "Dismiss").clicked();
                    });
                });
                ui.add(Label::new(txt(&self.text, t, -0.5, if self.error {color} else {t.text})).wrap());
                if let Some(Command { exe, args, cwd, .. }) = &self.command {
                    if self.error {
                        ui.add(Label::new(txt(format!("Run in {cwd}"), t, -1., t.text)).wrap());
                        ui.add(
                            Label::new(txt(
                                "Only hides Git’s hint for this project’s Tandem checkpoints.",
                                t,
                                -1.,
                                t.muted,
                            ))
                            .wrap(),
                        );
                    }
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
                    let preview =
                        || Label::new(RichText::new(&line).monospace().color(t.accent)).wrap();
                    if !self.error {
                        ui.add(preview());
                    }
                    ui.horizontal_wrapped(|ui| {
                        if primary(ui, t, "Run command").clicked() {
                            prefs.run = self.command.clone();
                            close = true;
                        }
                        if plain(ui, t, "Copy").clicked() {
                            ui.ctx().copy_text(line.clone());
                        }
                    });
                    if self.error {
                        ui.add(preview());
                    }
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
        use crate::sounds::Cue;
        for toast in e.toasts.drain(..) {
            e.sounds.push(if toast.error {Cue::error(&toast.text,false)}
                else if toast.text.starts_with("Tandem update") || toast.text.starts_with("Update installed") {Cue::Update}
                else {Cue::Info});
            let command = toast.git_project.and_then(Command::checkpoint);
            self.push(toast.text, toast.error, command);
        }
        if let Some(cmd) = prefs.command.take() {
            e.sounds.push(Cue::Review);
            self.push(cmd.0.clone(), false, Some(Command::home(cmd)));
        }
        if self.0.is_empty() {
            return;
        }
        let screen = ctx.content_rect();
        let width = (screen.width() - 32.).clamp(140., 380.);
        let top = if t.compact { 48. } else { 64. };
        // A command may use the whole window, so its buttons stay in view.
        let height = if self.0.iter().any(|n| n.command.is_some()) {
            screen.height() - top - 16.
        } else {
            screen.height() * 0.55
        }
        .max(120.);
        let mut remove = None;
        Area::new(Id::unique("toasts"))
            .anchor(Align2::RIGHT_TOP, vec2(-16., top))
            .order(Order::Foreground)
            .movable(false)
            .fade_in(false)
            .show(ctx, |ui| {
                ui.set_width(width);
                // The area remembers its last size, which would keep it from growing.
                ui.set_max_height(height);
                ui.spacing_mut().item_spacing.y = 4.;
                ScrollArea::vertical()
                    .max_height(height)
                    .show(ui, |ui| {
                        for (i, n) in self.0.iter_mut().enumerate() {
                            let left = engine::TOAST_LIFETIME.as_secs_f32()
                                - n.since.elapsed().as_secs_f32();
                            let fade = if t.anim { 0.4 } else { 0. };
                            let close = ui
                                .push_id(n.id, |ui| {
                                    ui.multiply_opacity(opacity(left, fade));
                                    n.card(ui, t, prefs).inner
                                })
                                .inner;
                            if close {
                                remove = Some(i);
                            }
                            if left <= fade {
                                ctx.request_repaint();
                            } else {
                                ctx.request_repaint_after_secs(left - fade);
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
            .retain(|n| n.since.elapsed() < engine::TOAST_LIFETIME);
        if before != self.0.len() {
            ctx.request_repaint();
        }
    }
}

pub(super) fn changelog(ctx: &Context, t: &Theme, #[cfg_attr(not(any(windows, target_os = "linux")), allow(unused_variables))] e: &mut Engine) -> bool {
    let mut close = false;
    let id = Id::unique("changelog");
    let modal = Modal::new(id)
        .area(Modal::default_area(id).fade_in(false))
        .frame(
            Frame::window(&ctx.global_style())
                .inner_margin(16)
                .corner_radius(t.r()),
        )
        .show(ctx, |ui| {
            ui.set_width(crate::ui::widgets::overlay_width(ctx, 560.));
            ui.horizontal(|ui| {
                ui.label(strong("Changelog", t, 5.));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = icon(ui, t, ic::X, "Close changelog").clicked();
                });
            });
            ScrollArea::vertical()
                .max_height((ctx.content_rect().height() - 148.).clamp(100., 480.))
                .show(ui, |ui| {
                    #[cfg(any(windows, target_os = "linux"))]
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
                        let notes = if notes.is_empty() {
                            "No release notes were published for this update."
                        } else {
                            notes
                        };
                        ui.push_id("release-notes", |ui| md::show(ui, t, &md::parse(notes), t.text));
                        ui.separator();
                    }
                    #[cfg(any(windows, target_os = "linux"))]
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
            #[cfg(any(windows, target_os = "linux"))]
            if e.updater.available() {
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    if primary(ui, t, "Download and restart").clicked() {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_second_fade_respects_motion_setting() {
        assert_eq!(engine::TOAST_LIFETIME.as_secs_f32(), 5.);
        assert_eq!(opacity(4.,0.4),1.);
        assert_eq!(opacity(0.2,0.4),0.5);
        assert_eq!(opacity(0.,0.4),0.);
        assert_eq!(opacity(0.2,0.),1.);
    }

    #[test]
    fn command_buttons_are_visible_after_a_shorter_notice() {
        let (mut e, _rx, _) = crate::engine::tests::engine();
        let t = Theme::new(&e.set);
        let ctx = Context::default();
        theme::load_fonts(&ctx, "Inter", "Commit Mono", "");
        t.apply(&ctx, 1.);
        let (mut notices, mut prefs) = (Notices::default(), prefs::Prefs::default());
        let mut draw = |notices: &mut Notices, height: f32| {
            let input = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(760., height))),
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| notices.show(ui.ctx(), &t, &mut e, &mut prefs));
            out.textures_delta.clear();
            out.shapes
        };
        for height in [900., 480.] {
            notices.push("Saved".into(), false, None);
            for _ in 0..4 { draw(&mut notices, height); }
            let command = Command {
                title: "Playwright setup".into(),
                exe: "claude".into(),
                args: "mcp add --scope user playwright -- npx -y @playwright/mcp@latest --browser chrome --user-data-dir /home/someone/.local/share/tandem/browser"
                    .split(' ').map(Into::into).collect(),
                cwd: String::new(),
            };
            notices.push("Playwright setup".into(), false, Some(command));
            let mut shapes = vec![];
            for _ in 0..4 { shapes = draw(&mut notices, height); }
            for label in ["Run command", "Copy"] {
                let (clip, text) = shapes.iter().find_map(|s| match &s.shape {
                    egui::Shape::Text(x) if x.galley.text() == label => Some((s.clip_rect, x.visual_bounding_rect())),
                    _ => None,
                }).unwrap_or_else(|| panic!("{label} is not drawn at height {height}"));
                assert!(clip.contains_rect(text), "{label} is cut off at height {height}: {text:?} in {clip:?}");
            }
            notices.0.clear();
        }
    }

    #[test]
    fn git_hint_runs_in_original_project_and_only_changes_tandem_config() {
        let Some(git) = crate::snap::git() else {
            return;
        };
        let project = tempfile::Builder::new()
            .prefix("Tandem project ")
            .tempdir()
            .unwrap();
        let cwd = project.path().to_string_lossy().into_owned();
        let store = crate::snap::store(&cwd);
        let run = |args: &[&str]| {
            let out = std::process::Command::new(&git)
                .current_dir(project.path())
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success(), "{:?}", out.stderr);
            String::from_utf8(out.stdout).unwrap()
        };
        run(&["init", "-q"]);
        run(&["init", "--bare", "-q", store.to_str().unwrap()]);
        let original = std::fs::read(project.path().join(".git/config")).unwrap();
        let hint = "hint: git config set advice.addIgnoredFile false && echo unrelated";
        let toast = engine::Toast::checkpoint(hint.into(), cwd.clone());
        let action = toast.git_project.and_then(Command::checkpoint).unwrap();
        assert_eq!(action.cwd, cwd);
        assert!(!action.args.join(" ").contains("unrelated"));
        assert!(engine::Toast::new(hint.into(), true).git_project.is_none());
        assert!(
            engine::Toast::checkpoint("timeout".into(), cwd)
                .git_project
                .is_none()
        );
        let args: Vec<_> = action.args.iter().map(String::as_str).collect();
        let term =
            crate::term::Term::open(&action.exe, &args, &action.cwd, &action.title, || {}).unwrap();
        for _ in 0..250 {
            if *term.dead.lock().unwrap() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert_eq!(
            run(&[
                &action.args[0],
                "config",
                "--local",
                "--get",
                "advice.addIgnoredFile"
            ])
            .trim(),
            "false"
        );
        assert_eq!(
            std::fs::read(project.path().join(".git/config")).unwrap(),
            original
        );
        std::fs::remove_dir_all(store).unwrap();
    }
}
