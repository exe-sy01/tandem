use crate::engine::Engine;
use crate::model::{Agent, Flow};
use crate::project::{Artifact, Check, Preset};
use crate::ui::{md, theme::Theme, widgets::*};
use egui::*;
use std::collections::HashMap;

#[derive(Default)]
pub struct ProjectPanel {
    editor: Option<(String, Preset)>,
    preview: Option<(String, String, Option<TextureHandle>)>,
    snapshot: String,
    skill_query: String,
}

impl ProjectPanel {
    pub fn show(&mut self, ui: &mut Ui, t: &Theme, engine: &mut Engine, i: usize) {
        let s = &engine.sessions[i];
        let id = s.id.clone();
        let cwd = s.cwd.clone();
        let artifacts = s.work.artifacts.clone();
        let snapshots = engine.review_artifacts(i);
        let preset = engine.project_preset(&cwd).cloned().unwrap_or_default();
        let mut run = None;
        ui.horizontal_wrapped(|ui| {
            if primary(ui, t, "Edit preset").clicked() { self.editor = Some((id.clone(), preset.clone())); }
            if plain(ui, t, "Import evidence").clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("Evidence files", &["md","txt","json","html","svg","png","jpg","jpeg"]).pick_file() {
                    let title = path.file_stem().and_then(|x| x.to_str()).unwrap_or("Evidence");
                    let kind = match path.extension().and_then(|x| x.to_str()).unwrap_or("").to_ascii_lowercase().as_str() {
                        "md" => "markdown", "jpg" | "jpeg" => "jpeg", "png" => "png", "json" => "json", "html" => "html", "svg" => "svg", _ => "text",
                    };
                    let data = std::fs::metadata(&path).and_then(|meta| {
                        if meta.len() > 1024 * 1024 { return Err(std::io::Error::other("Evidence exceeds 1 MiB.")); }
                        std::fs::read(&path)
                    }).map_err(|e| e.to_string());
                    let result = data.and_then(|data| engine.publish_artifact(i, title, kind, None, &data));
                    if let Err(error) = result { engine.toast(error, true); }
                }
            }
        });
        if !preset.title.is_empty() { ui.label(strong(&preset.title, t, 1.0)); }
        ui.label(txt(&cwd, t, -2.0, t.muted));
        ScrollArea::vertical().id_salt(("project", &id)).show(ui, |ui| {
            if !preset.brief.is_empty() {
                section(ui, t, "Project brief");
                md::show(ui, t, &md::parse(&preset.brief), t.text);
            }
            if !preset.build.is_empty() { ui.label(txt(format!("Build  {}", preset.build), t, -1.0, t.muted)); }
            if !preset.launch.is_empty() { ui.label(txt(format!("Launch  {}", preset.launch), t, -1.0, t.muted)); }
            section(ui, t, "Verified checks");
            if snapshots.is_empty() {
                ui.label(txt("A Build & Review snapshot is required to run verified checks.", t, -1.0, t.muted));
            } else {
                if !snapshots.iter().any(|a| a.id == self.snapshot) { self.snapshot = snapshots[0].id.clone(); }
                ComboBox::from_id_salt(("review-snapshot", &id)).selected_text(format!("Snapshot {}", short(&self.snapshot)))
                    .show_ui(ui, |ui| for a in &snapshots { ui.selectable_value(&mut self.snapshot, a.id.clone(), format!("{} · {} files", short(&a.id), a.files.len())); });
                if preset.checks.is_empty() { ui.label(txt("Add a verification command in the project preset.", t, -1.0, t.muted)); }
                let running = engine.sessions[i].work.checks.iter().any(|check| check.result.is_none());
                for (n, check) in preset.checks.iter().enumerate() {
                    if ui.add_enabled(!running && !check.program.trim().is_empty(), Button::new(format!("Run {}", check.name.trim()))).clicked() { run = Some(n); }
                }
                for check in engine.sessions[i].work.checks.iter().rev().filter(|c| c.artifact == self.snapshot) {
                    let title = match &check.result {
                        Some(r) if r.passed => format!("Passed · {}", check.check.name),
                        Some(_) => format!("Failed · {}", check.check.name),
                        None => format!("Running · {}", check.check.name),
                    };
                    ui.collapsing(title, |ui| {
                        ui.label(txt(format!("Revision {}", short(&check.revision)), t, -1.0, t.muted));
                        if let Some(result) = &check.result {
                            ui.label(txt(format!("Exit code {} · {:.1}s", result.exit_code.map_or("unavailable".into(), |x| x.to_string()), result.elapsed_ms as f64 / 1000.0), t, -1.0, t.muted));
                            ui.label(RichText::new(&result.output).monospace());
                        }
                    });
                }
            }
            section(ui, t, "Artifacts");
            if artifacts.is_empty() { ui.label(txt("Published artifacts and imported evidence appear here.", t, -1.0, t.muted)); }
            for a in artifacts.iter().rev() {
                ui.horizontal_wrapped(|ui| {
                    if plain(ui, t, &a.title).clicked() { self.load_preview(ui.ctx(), a); }
                    ui.label(txt(a.author.map_or("User", Agent::name), t, -2.0, t.muted));
                    if plain(ui, t, "Save as").clicked()
                        && let Some(path) = rfd::FileDialog::new().set_file_name(format!("{}.{}", a.title, Artifact::extension(&a.kind).unwrap_or("txt"))).save_file()
                        && let Err(error) = std::fs::copy(a.path(), path) { engine.toast(error.to_string(), true); }
                });
                if let Some((preview_id, content, image)) = self.preview.as_ref().filter(|p| p.0 == a.id) {
                    ui.push_id(preview_id, |ui| {
                        if let Some(image) = image {
                            let size = image.size_vec2();
                            let scale = (ui.available_width() / size.x).min(1.0);
                            ui.add(Image::new((image.id(), size * scale)));
                        } else if a.kind == "markdown" {
                            md::show(ui, t, &md::parse(content), t.text);
                        } else {
                            ScrollArea::both().max_height(320.0).show(ui, |ui| { ui.label(RichText::new(content).monospace()); });
                        }
                    });
                }
            }
            section(ui, t, "Skills");
            ui.add(TextEdit::singleline(&mut self.skill_query).hint_text("Find skills for a task").desired_width(f32::INFINITY));
            if !self.skill_query.trim().is_empty() {
                let team = engine.team();
                let mut found = false;
                for agent in team {
                    for skill in engine.relevant_skills(i, agent, &self.skill_query, 5) {
                        found = true;
                        ui.label(strong(format!("{} · {}", skill.name, agent.name()), t, -1.0)).on_hover_text(&skill.path);
                        ui.label(txt(&skill.desc, t, -1.0, t.muted));
                    }
                }
                if !found { ui.label(txt("No matching enabled skills.", t, -1.0, t.muted)); }
            }
        });
        if let Some(n) = run { engine.run_verified_check(i, &self.snapshot, n); }
        self.edit(ui.ctx(), t, engine, i, &id);
    }

    fn load_preview(&mut self, ctx: &Context, a: &Artifact) {
        if self.preview.as_ref().is_some_and(|p| p.0 == a.id) { self.preview = None; return; }
        let data = std::fs::read(a.path());
        let mut content = String::new();
        let mut texture = None;
        match data {
            Ok(data) if a.kind == "svg" => match crate::svg::render(&data, 1600.0) {
                Ok(c) => texture = Some(ctx.load_texture(&a.id, c, TextureOptions::LINEAR)),
                Err(error) => content = error.to_string(),
            },
            Ok(data) if matches!(a.kind.as_str(), "png" | "jpeg") => {
                match image::load_from_memory(&data) {
                    Ok(image) => {
                        let image = image.to_rgba8();
                        texture = Some(ctx.load_texture(&a.id, ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw()), TextureOptions::LINEAR));
                    }
                    Err(error) => content = error.to_string(),
                }
            }
            Ok(data) => content = crate::util::clip(&String::from_utf8_lossy(&data), 20_000),
            Err(error) => content = error.to_string(),
        }
        self.preview = Some((a.id.clone(), content, texture));
    }

    fn edit(&mut self, ctx: &Context, t: &Theme, engine: &mut Engine, i: usize, id: &str) {
        let Some((session, draft)) = self.editor.as_mut().filter(|entry| entry.0 == id) else { return };
        let mut open = true;
        let mut save = None;
        Window::new("Project preset").id(Id::unique(("project-preset", &session))).default_width(550.0).resizable(true).open(&mut open).show(ctx, |ui| {
            ScrollArea::vertical().max_height(540.0).show(ui, |ui| {
                ui.label("Project name");
                ui.text_edit_singleline(&mut draft.title);
                ui.label("Build command");
                ui.text_edit_singleline(&mut draft.build);
                ui.label("Launch command");
                ui.text_edit_singleline(&mut draft.launch);
                ui.label("Shared brief and approved decisions");
                ui.add(TextEdit::multiline(&mut draft.brief).desired_width(f32::INFINITY).desired_rows(4));
                section(ui, t, "Check commands");
                ui.label(txt("Commands run on a temporary checkout of the selected review revision.", t, -1.0, t.muted));
                ui.checkbox(&mut draft.verify_before_review, "Run these commands before reviewers start");
                let mut remove = None;
                for (n, check) in draft.checks.iter_mut().enumerate() {
                    ui.push_id(n, |ui| {
                        ui.horizontal(|ui| {
                            ui.add(TextEdit::singleline(&mut check.name).hint_text("Check name"));
                            if plain(ui, t, "Remove").clicked() { remove = Some(n); }
                        });
                        ui.add(TextEdit::singleline(&mut check.program).hint_text("Program, for example cargo.exe").desired_width(f32::INFINITY));
                        ui.add(TextEdit::multiline(&mut check.arguments).hint_text("One argument per line").desired_rows(2).desired_width(f32::INFINITY));
                    });
                }
                if let Some(n) = remove { draft.checks.remove(n); }
                if draft.checks.len() < 12 && plain(ui, t, "Add check").clicked() {
                    draft.checks.push(Check { name: format!("Check {}", draft.checks.len() + 1), ..Default::default() });
                }
            });
            ui.horizontal_wrapped(|ui| {
                if primary(ui, t, "Save preset").clicked() { save = Some(false); }
                if plain(ui, t, "Save with this chat's agent defaults").clicked() { save = Some(true); }
            });
        });
        if let Some(defaults) = save {
            engine.save_project_preset(i, draft.clone(), defaults);
            self.editor = None;
        } else if !open {
            self.editor = None;
        }
    }
}

fn short(id: &str) -> &str { id.get(..8).unwrap_or(id) }

pub enum PlanAct {
    Answer(String, String),
    Approve(bool),
}

/// How many questions wait for the user, and whether a plan waits for approval.
pub fn waiting(s: &crate::engine::Session) -> (usize, bool) {
    match s.flow.as_ref().filter(|f| f.kind == Flow::Plan) {
        Some(f) => (f.plan.questions.iter().filter(|q| q.answer.is_none()).count(), !f.plan.draft.is_empty()),
        None => (0, false),
    }
}

/// The team's questions and the finished plan, as a card in the conversation itself.
pub fn plan_card(ui: &mut Ui, t: &Theme, s: &crate::engine::Session, drafts: &mut HashMap<String, String>) -> Option<PlanAct> {
    let Some(flow) = s.flow.as_ref().filter(|f| f.kind == Flow::Plan) else {
        drafts.clear();
        return None;
    };
    let questions = &flow.plan.questions;
    let ready = !flow.plan.draft.is_empty();
    if questions.is_empty() && !ready {
        return None;
    }
    let pending = questions.iter().filter(|q| q.answer.is_none()).count();
    let mut act = None;
    let col = t.accent;
    Frame::new().fill(t.tint(col, 0.07)).stroke(Stroke::new(1.0, t.tint(col, 0.45))).corner_radius(t.r()).inner_margin(Margin::symmetric(18, 14)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let head = if ready {
            format!("{}  The plan is ready for you", ic::CHECK_CIRCLE)
        } else if pending > 0 {
            format!("{}  {} for you before the plan is written", ic::QUESTION, if pending == 1 { "A question".to_string() } else { format!("{pending} questions") })
        } else {
            format!("{}  Thanks, {} is writing the plan", ic::CHECK_CIRCLE, flow.expect.name())
        };
        ui.label(RichText::new(head).font(t.b(2.0)).color(t.text));
        if pending > 0 {
            ui.label(txt("Answer what you can. Nobody starts planning until you have.", t, -1.0, t.muted));
        }
        ui.add_space(6.0);
        for q in questions {
            ui.push_id(&q.id, |ui| {
                ui.horizontal_top(|ui| {
                    ui.add_space((q.depth as f32 * 16.0).min(48.0));
                    ui.vertical(|ui| {
                        let Some(answer) = &q.answer else {
                            ui.add_space(6.0);
                            ui.label(txt(q.agent.name(), t, -2.0, t.agent(q.agent)));
                            ui.add(Label::new(RichText::new(&q.question).font(t.b(1.0)).color(t.text)).wrap());
                            if let Some(parent) = q.parent.as_ref().and_then(|p| questions.iter().find(|x| &x.id == p)) {
                                ui.label(txt(format!("Following up on: {}", crate::util::one_line(&parent.question, 90)), t, -2.0, t.muted));
                            }
                            ui.add_space(4.0);
                            if !q.options.is_empty() {
                                ui.horizontal_wrapped(|ui| {
                                    for o in &q.options {
                                        let b = Button::new(txt(o, t, -0.5, t.text)).fill(t.raised).stroke(Stroke::new(1.0, t.line)).corner_radius(CornerRadius::same(14));
                                        if ui.add(b).clicked() {
                                            act = Some(PlanAct::Answer(q.id.clone(), o.clone()));
                                        }
                                    }
                                });
                            }
                            ui.horizontal(|ui| {
                                let draft = drafts.entry(q.id.clone()).or_default();
                                let w = (ui.available_width() - 250.0).max(160.0);
                                let r = ui.add(TextEdit::singleline(draft).hint_text("Type your answer").desired_width(w).char_limit(3000));
                                let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                                if (ui.add_enabled(!draft.trim().is_empty(), Button::new("Answer")).clicked() || enter) && !draft.trim().is_empty() {
                                    act = Some(PlanAct::Answer(q.id.clone(), draft.clone()));
                                }
                                if plain(ui, t, "Let the team decide").clicked() {
                                    act = Some(PlanAct::Answer(q.id.clone(), "Use your judgment and record the assumption in the plan.".into()));
                                }
                            });
                            ui.add_space(6.0);
                            return;
                        };
                        // Answered: one quiet line.
                        ui.horizontal_wrapped(|ui| {
                            ui.label(txt(ic::CHECK, t, -1.0, t.good));
                            ui.label(txt(crate::util::one_line(&q.question, 110), t, -1.0, t.muted));
                            ui.label(txt(format!("— {}", crate::util::one_line(answer, 110)), t, -1.0, t.text));
                        });
                    });
                });
            });
        }
        if ready {
            ui.add_space(8.0);
            md::show(ui, t, &md::parse(&flow.plan.draft), t.text);
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if primary(ui, t, "Approve and build").clicked() {
                    act = Some(PlanAct::Approve(true));
                }
                if plain(ui, t, "Approve the plan only").clicked() {
                    act = Some(PlanAct::Approve(false));
                }
                ui.label(txt("Or reply below to change it.", t, -1.5, t.muted));
            });
        }
    });
    if let Some(PlanAct::Answer(id, _)) = &act {
        drafts.remove(id);
    }
    act
}
