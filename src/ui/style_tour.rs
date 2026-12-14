use super::*;
use crate::layout::Accent;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Step {
    Layout,
    Appearance,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Choice {
    Skip,
    Apply,
}

pub(super) struct Tour {
    step: Step,
    layout: Template,
    accent: Accent,
    motion: bool,
}

impl Tour {
    pub(super) fn new(s: &Settings) -> Self {
        Self {
            step: Step::Layout,
            layout: s.layout,
            accent: s.accent,
            motion: s.animations,
        }
    }

    pub(super) fn first_run(s: &Settings) -> Option<Self> {
        (!s.style_tour_seen).then(|| Self::new(s))
    }

    pub(super) fn finish(&self, s: &mut Settings, choice: Choice) {
        if choice == Choice::Apply {
            if self.layout != s.layout {
                self.layout.apply(s);
            }
            s.accent = self.accent;
            s.animations = self.motion;
        }
        s.style_tour_seen = true;
    }

    pub(super) fn show(&mut self, root: &mut Ui, mut t: Theme) -> Option<Choice> {
        if root.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            return Some(Choice::Skip);
        }
        let [r, g, b] = self.accent.rgb();
        t.accent = Color32::from_rgb(r, g, b);
        t.anim = self.motion;
        let mut choice = None;
        let window_height = root.available_height();
        CentralPanel::default().frame(Frame::new().fill(t.bg).inner_margin(20)).show(root, |ui| {
            ScrollArea::vertical().id_salt(("style-tour", self.step as u8)).auto_shrink([false, false]).show(ui, |ui| {
                ui.add_space(((window_height - 550.) * 0.32).clamp(0., 110.));
                ui.vertical_centered(|ui| {
                    let width = ui.available_width().min(780.);
                    ui.allocate_ui_with_layout(vec2(width, 0.), Layout::top_down(Align::Min), |ui| {
                        ui.set_width(width);
                        ui.horizontal(|ui| {
                            let page = if self.step == Step::Layout { "1 of 2" } else { "2 of 2" };
                            ui.label(txt(format!("Workspace tour   /   {page}"), &t, 0., t.muted));
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if plain(ui, &t, "Skip tour").clicked() { choice = Some(Choice::Skip); }
                            });
                        });
                        ui.add_space(14.);
                        let title = if self.step == Step::Layout { "Choose your workspace style" } else { "Make it yours" };
                        ui.label(RichText::new(title).font(t.b(16.)));
                        ui.add_space(5.);
                        if self.step == Step::Layout {
                            ui.horizontal_wrapped(|ui| {
                                for layout in Template::ALL {
                                    ui.selectable_value(&mut self.layout, layout, layout.name());
                                }
                            });
                        } else {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(strong("Accent", &t, 0.));
                                super::design::accent_picker(ui, &t, &mut self.accent);
                                ui.label(txt(self.accent.name(), &t, -0.5, t.muted));
                                ui.separator();
                                ui.checkbox(&mut self.motion, "Animate transitions");
                            });
                        }
                        ui.add_space(10.);
                        let height = (width * 0.27).min(window_height * 0.30).clamp(90., 205.);
                        let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
                        super::design::miniature(ui.painter(), rect, self.layout, &t);
                        ui.painter().rect_stroke(rect, 5., Stroke::new(1., t.line), StrokeKind::Inside);
                        ui.add_space(8.);
                        ui.label(strong(self.layout.name(), &t, 4.));
                        let guide = match self.step {
                            Step::Layout => match self.layout {
                                Template::Guild => "Projects sit on the rail at the far left and their chats are listed like channels. The plan, the team and what they are working on stay on the right. Settings are behind the gear.",
                                Template::Index => "Pick a chat from the left sidebar. Timestamps in the margin help you find your place in a long conversation.",
                                Template::Relay => "Follow the handoffs down a single timeline. Choose an agent above the conversation to jump to their latest reply.",
                                Template::Mosaic => "Switch chats across the top. Compare independent replies side by side, or collapse a card to focus on one agent.",
                                Template::Bench => "Keep the discussion beside the project inspector. Open an artifact or review file changes while you read.",
                                Template::Console => "Write at the top, scan the compact message log below, and switch conversations from the right sidebar.",
                                Template::Folio => "Read in a narrow column with authors in the margin. Switch to large type above the conversation and find navigation at the bottom.",
                            },
                            Step::Appearance => "Open the style name in the navigation bar to switch layouts at any time. You can revisit this tour in Settings → Appearance.",
                        };
                        ui.label(txt(guide, &t, 0., t.muted));
                        ui.add_space(14.);
                        ui.separator();
                        ui.horizontal(|ui| {
                            if self.step == Step::Appearance && plain(ui, &t, "Back to styles").clicked() {
                                self.step = Step::Layout;
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| match self.step {
                                Step::Layout => {
                                    if primary(ui, &t, "Choose accent").clicked() { self.step = Step::Appearance; }
                                }
                                Step::Appearance => {
                                    if primary(ui, &t, "Enter workspace").clicked() { choice = Some(Choice::Apply); }
                                }
                            });
                        });
                    });
                });
            });
        });
        choice
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skipping_and_replaying_preserve_the_existing_workspace() {
        let mut s: Settings =
            serde_json::from_str(r#"{"layout":"Console","accent":"Rose","side_open":false,"dock_open":true}"#).unwrap();
        let mut tour = Tour::first_run(&s).unwrap();
        tour.layout = Template::Folio;
        tour.accent = Accent::Glacier;
        tour.motion = false;
        tour.finish(&mut s, Choice::Skip);
        assert_eq!((s.layout, s.accent, s.animations), (Template::Console, Accent::Rose, true));
        let mut reloaded: Settings = serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
        assert!(Tour::first_run(&reloaded).is_none());
        Tour::new(&reloaded).finish(&mut reloaded, Choice::Apply);
        assert!(!reloaded.side_open && reloaded.dock_open);
    }

    #[test]
    fn tour_buttons_work_at_the_minimum_window_size() {
        let s = Settings::default();
        let t = Theme::new(&s);
        let ctx = Context::default();
        theme::load_fonts(&ctx, &s, "");
        t.apply(&ctx, 1.);
        let mut tour = Tour::new(&s);
        let viewport = Rect::from_min_size(Pos2::ZERO, vec2(760., 480.));
        let mut frame = |events| {
            let mut result = None;
            let input = RawInput {
                screen_rect: Some(viewport),
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| result = tour.show(ui, t));
            output.textures_delta.clear();
            (result, output)
        };
        let mut click = |label: &str| {
            let (_, output) = frame(vec![]);
            let pos = output
                .shapes
                .iter()
                .find_map(|s| match &s.shape {
                    Shape::Text(text) if text.galley.text() == label => Some(text.visual_bounding_rect().center()),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("Missing {label}"));
            assert!(viewport.contains(pos), "{label} is outside the viewport");
            let button = |pressed| Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            };
            frame(vec![Event::PointerMoved(pos), button(true)]);
            frame(vec![button(false)]).0
        };
        for label in [
            "Folio",
            "Choose accent",
            "Animate transitions",
            "Back to styles",
            "Choose accent",
        ] {
            assert!(click(label).is_none());
        }
        assert!(click("Enter workspace") == Some(Choice::Apply));
        assert_eq!(tour.layout, Template::Folio);
        assert!(!tour.motion);
    }

    #[test]
    fn every_style_can_be_chosen_on_first_run_and_remembers_appearance() {
        for layout in Template::ALL {
            let mut s = Settings::default();
            let mut tour = Tour::first_run(&s).unwrap();
            tour.layout = layout;
            tour.accent = Accent::Glacier;
            tour.motion = false;
            tour.finish(&mut s, Choice::Apply);
            let restored: Settings = serde_json::from_value(serde_json::to_value(s).unwrap()).unwrap();
            assert_eq!(
                (restored.layout, restored.accent, restored.animations),
                (layout, Accent::Glacier, false)
            );
            assert!(Tour::first_run(&restored).is_none());
            assert_eq!(Tour::new(&restored).layout, layout);
        }
    }
}
