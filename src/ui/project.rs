use crate::engine::Engine;
use crate::model::{Agent, Flow};
use crate::project::{Artifact, Check, Preset};
use crate::ui::{md, theme::{Theme, mix}, widgets::*};
use egui::*;
use std::collections::HashMap;
use std::sync::Arc;

#[derive(Default)]
struct Markdown;
impl egui::cache::ComputerMut<&str, Arc<Vec<md::Block>>> for Markdown {
    fn compute(&mut self, src: &str) -> Arc<Vec<md::Block>> { Arc::new(md::parse(src)) }
}

/// The chat and panel can show the same draft. Share parsing while either is visible.
fn markdown(ui: &mut Ui, t: &Theme, src: &str) {
    let blocks = ui.memory_mut(|m| m.caches.cache::<egui::cache::FrameCache<Arc<Vec<md::Block>>, Markdown>>().get(src).clone());
    md::show(ui, t, &blocks, t.text);
}

/// A full-width hit area with a stable identity even as the count changes.
pub(super) fn disclosure(ui: &mut Ui, t: &Theme, title: &str, count: Option<usize>, default_open: bool, body: impl FnOnce(&mut Ui)) {
    let id = ui.make_persistent_id(("details", title));
    let mut state = collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, default_open);
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), (t.size + 17.).max(30.)), Sense::click());
    if resp.clicked() { state.toggle(ui); }
    resp.widget_info(|| WidgetInfo::labeled(Role::DisclosureTriangle, true, title));
    ui.ctx().accesskit_node_builder(resp.id, |node| node.set_expanded(state.is_open()));
    let k = state.openness(ui.ctx());
    let h = anim(ui, t, id, resp.hovered() || resp.has_focus());
    let p = ui.painter();
    p.rect_filled(rect, t.r_small(), t.raised.gamma_multiply(h));
    let c = rect.right_center() - vec2(12., 0.);
    let dir = Vec2::angled(k * std::f32::consts::FRAC_PI_2);
    let tip = c + dir * 2.;
    let end = c - dir * 2.;
    let stroke = Stroke::new(1.4, mix(t.muted, t.text, h));
    p.line_segment([tip, end + dir.rot90() * 4.], stroke);
    p.line_segment([tip, end - dir.rot90() * 4.], stroke);
    let mut clip = rect;
    clip.max.x -= 25.;
    if let Some(n) = count {
        let r = p.text(clip.right_center(), Align2::RIGHT_CENTER, n, t.f(-1.5), t.muted);
        clip.max.x = r.left() - 4.;
    }
    p.with_clip_rect(clip.intersect(ui.clip_rect())).text(rect.left_center() + vec2(5., 0.), Align2::LEFT_CENTER, title, t.b(-0.5), t.text);
    state.show_body_unindented(ui, |ui| {
        ui.multiply_opacity(k);
        body(ui);
        ui.add_space(4.0);
    });
}

pub(super) fn artifact_icon(a: &Artifact) -> &'static str {
    match a.kind.as_str() {
        "mermaid" | "diagram" => ic::FLOW_ARROW,
        "png" | "jpeg" | "svg" => ic::IMAGE,
        _ => ic::FILE_TEXT,
    }
}

#[derive(Default)]
pub struct ProjectPanel {
    editor: Option<(String, Preset)>,
    folder: String,
    preset_key: String,
    preview: Option<(String, String, Option<TextureHandle>)>,
    approved: Option<(String, Result<String, String>)>,
    snapshot: String,
    review_key: Option<(String, u64)>,
    snapshots: Vec<(String, usize)>,
    skill_query: String,
    skills: Vec<crate::engine::SkillChoice>,
    skills_at: Option<std::time::Instant>,
    skills_session: String,
}

impl ProjectPanel {
    pub(super) fn approved_plan(&mut self, ui: &mut Ui, t: &Theme, artifact: &Artifact) {
        // Published artifacts are immutable. Keep only the most recently viewed plan.
        if self.approved.as_ref().is_none_or(|(id, _)| *id != artifact.id) {
            let text = std::fs::read_to_string(artifact.path()).map(|s| crate::util::clip(&s, 12_000)).map_err(|e| e.to_string());
            self.approved = Some((artifact.id.clone(), text));
        }
        match &self.approved {
            Some((_, Ok(text))) => markdown(ui, t, text),
            Some((_, Err(message))) => {
                ui.label(txt(message, t, -1., t.warn));
                if plain(ui, t, "Retry").clicked() { self.approved = None; }
            }
            None => {}
        }
    }

    pub fn show(&mut self, ui: &mut Ui, t: &Theme, engine: &mut Engine, i: usize) {
        let s = &engine.sessions[i];
        let id = s.id.clone();
        let cwd = &s.cwd;
        if self.folder != *cwd {
            self.skills_at = None;
            self.skill_query.clear();
            self.folder.clone_from(cwd);
            self.preset_key = crate::project::key(cwd);
        }
        let empty = Preset::default();
        let preset = engine.set.project_presets.get(&self.preset_key).unwrap_or(&empty);
        let name = if preset.title.is_empty() { crate::util::place(cwd) } else { preset.title.clone() };
        ui.horizontal(|ui| {
            let (mark, _) = ui.allocate_exact_size(Vec2::splat(34.), Sense::hover());
            ui.painter().rect_filled(mark, t.r(), t.tint(t.accent, 0.16));
            ui.painter().text(mark.center(), Align2::CENTER_CENTER, super::guild::initials(&name), t.b(-1.), t.accent);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.;
                ui.add(Label::new(strong(&name, t, 1.)).truncate()).on_hover_text(&name);
                let room = (ui.available_width() / (t.size * 0.53)).max(8.) as usize;
                let location = match cwd.char_indices().rev().nth(room) {
                    Some((pos, _)) if pos > 0 => format!("…{}", &cwd[pos..]),
                    _ => cwd.clone(),
                };
                ui.add(Label::new(txt(location, t, -1.5, t.muted)).truncate()).on_hover_text(cwd);
            });
        });
        ui.add_space(4.);
        if s.cfg.game_development && !s.cfg.talk {
            ui.horizontal_wrapped(|ui| {
                ui.label(strong("Game development", t, -0.5)).on_hover_text(crate::game_dev::DESCRIPTION);
                let helpers: usize = s.run.iter().map(|r| r.subs.len()).sum();
                ui.label(txt(format!("{helpers} helpers active"), t, -1., t.muted));
                ui.label(txt(if engine.set.browser_tools { "Web research on" } else { "Browser access off" },
                    t, -1., if engine.set.browser_tools { t.good } else { t.warn }));
            });
        }
        let mut run = None;
        let mut import = false;
        let mut toggle_index = false;
        let mut skill_change = None;
        if self.skills_session != id {
            self.skill_query.clear();
            self.skills_at = None;
            self.skills_session.clone_from(&id);
        }
        let progress = engine.indexing.get(&crate::snap::folder_key(cwd));
        let mut save_error = None;
        ui.horizontal_wrapped(|ui| {
            if plain(ui, t, "Edit preset").clicked() { self.editor = Some((id.clone(), preset.clone())); }
            if !s.cfg.talk {
                let action = if progress.is_some() { "Stop indexing" } else { "Index project" };
                toggle_index = plain(ui, t, action)
                    .on_hover_text("Refresh searchable file paths for agents and prepare Git checkpoints locally. Runs for up to 3 minutes. Large projects may use several GB of disk space.")
                    .clicked();
            }
            import = plain(ui, t, "Import evidence").clicked();
        });
        if let Some(progress) = progress {
            let left = crate::snap::index::WINDOW.saturating_sub(progress.started.elapsed()).as_secs();
            let count = progress.count();
            let status = if count == 0 { "Scanning files".to_owned() } else { format!("{count} searchable · Preparing Git cache") };
            ui.label(txt(format!("{status} · {}:{:02} left", left / 60, left % 60), t, -1., t.muted));
            ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
        }
        ui.add_space(4.);
        ui.separator();
        ScrollArea::vertical().id_salt(("project", &id)).auto_shrink([false, false]).show(ui, |ui| {
            if !preset.brief.is_empty() || !preset.build.is_empty() || !preset.launch.is_empty() {
                disclosure(ui, t, "Project brief", None, true, |ui| {
                    if !preset.brief.is_empty() { markdown(ui, t, &preset.brief); }
                    for (label, value) in [("Build", &preset.build), ("Launch", &preset.launch)] {
                        if !value.is_empty() {
                            ui.label(txt(label, t, -1., t.muted));
                            ui.add(Label::new(RichText::new(value).monospace()).wrap());
                        }
                    }
                });
                ui.separator();
            }
            if !s.cfg.talk {
                if self.skills_at.is_none_or(|at| at.elapsed().as_secs() >= 2) {
                    self.skills = engine.project_skill_choices(i, None, &self.skill_query);
                    self.skills_at = Some(std::time::Instant::now());
                }
                let enabled = self.skills.iter().filter(|x| x.enabled()).count();
                disclosure(ui, t, "Project skills", Some(enabled), true, |ui| {
                    ui.label(txt("Automatic mode loads up to 3 skills per task.", t, -1., t.muted));
                    for a in Agent::ALL {
                        let active = &s.cfg.of(a).active_skills;
                        if !active.is_empty() {
                            let names = active.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(" · ");
                            ui.add(Label::new(txt(format!("{}  {names}", a.name()), t, -1., t.agent(a))).truncate()).on_hover_text(names);
                        }
                    }
                    if ui.add(TextEdit::singleline(&mut self.skill_query).align(egui::Align2::LEFT_CENTER).hint_text("Search installed skills to add").desired_width(f32::INFINITY)).changed() {
                        self.skills_at = None;
                        ui.ctx().request_repaint();
                    }
                    if self.skills.is_empty() {
                        ui.label(txt(if self.skill_query.is_empty() { "Add a project brief or search for skills." } else { "No matching skills." }, t, -1., t.muted));
                    }
                    ScrollArea::vertical().id_salt(("skill-list", &id, &self.skill_query)).max_height(165.).auto_shrink([false, true])
                        .show_rows(ui, t.size + 10., self.skills.len(), |ui, range| {
                            for n in range {
                                let skill = &self.skills[n];
                                let row = &skill.row;
                                ui.push_id(&row.name, |ui| ui.horizontal(|ui| {
                                    let mut on = skill.enabled();
                                    if toggle(ui, t, &mut on, &row.name).on_hover_text("Enable or disable for this project").changed() {
                                        skill_change = Some((row.name.clone(), Some(on)));
                                    }
                                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                        if skill.choice.is_some() {
                                            if ui.button("Reset").on_hover_text("Restore automatic selection").clicked() {
                                                skill_change = Some((row.name.clone(), None));
                                            }
                                        } else {
                                            ui.label(txt(skill.reason, t, -2., t.muted));
                                        }
                                        ui.add(Label::new(txt(&row.name, t, -1., if on { t.text } else { t.muted })).truncate())
                                            .on_hover_text(format!("{} · {}\n{}", row.name, row.agent.name(), row.desc));
                                    });
                                }));
                            }
                        });
                });
                ui.separator();
            }
            let artifacts = &s.work.artifacts;
            disclosure(ui, t, "Artifacts", Some(artifacts.len()), true, |ui| {
                if artifacts.is_empty() {
                    ui.label(txt("Published files and imported evidence appear here.", t, -1., t.muted));
                }
                for a in artifacts.iter().rev() {
                    ui.push_id(&a.id, |ui| {
                        if let Err(err) = self.artifact(ui, t, a) { save_error = Some(err.to_string()); }
                    });
                }
            });
            ui.separator();
            disclosure(ui, t, "Verified checks", Some(s.work.checks.len()), !s.work.checks.is_empty(), |ui| {
                // Review events are appended to the transcript. Avoid deserializing every
                // snapshot on every repaint, and retain only what the picker displays.
                if self.review_key.as_ref().is_none_or(|(session, rev)| *session != id || *rev != s.grouping_revision) {
                    self.review_key = Some((id.clone(), s.grouping_revision));
                    self.snapshots = engine.review_artifacts(i).into_iter().map(|a| (a.id, a.files.len())).collect();
                }
                if self.snapshots.is_empty() {
                    ui.label(txt("Run Build & Review to create a snapshot for checks.", t, -1.0, t.muted));
                    return;
                }
                if !self.snapshots.iter().any(|(id, _)| *id == self.snapshot) { self.snapshot = self.snapshots[0].0.clone(); }
                ComboBox::from_id_salt(("review-snapshot", &id)).width(ui.available_width()).selected_text(format!("Snapshot {}", short(&self.snapshot)))
                    .show_choices(ui, |ui| for (id, files) in &self.snapshots { ui.selectable_value(&mut self.snapshot, id.clone(), format!("{} · {files} files", short(id))); });
                if preset.checks.is_empty() { ui.label(txt("Add a verification command in the project preset.", t, -1.0, t.muted)); }
                let running = s.work.checks.iter().any(|check| check.result.is_none());
                for (n, check) in preset.checks.iter().enumerate() {
                    if ui.add_enabled(!running && !check.program.trim().is_empty(), Button::new(format!("Run {}", check.name.trim()))).clicked() { run = Some(n); }
                }
                for check in s.work.checks.iter().rev().filter(|c| c.artifact == self.snapshot) {
                    let (status, color) = match &check.result {
                        Some(r) if r.passed => ("Passed", t.good),
                        Some(_) => ("Failed", t.bad),
                        None => ("Running", t.accent),
                    };
                    let title = txt(format!("{status} · {}", crate::util::one_line(&check.check.name, 24)), t, -1., color);
                    CollapsingHeader::new(title).id_salt(&check.id).show_unindented(ui, |ui| {
                        ui.label(txt(format!("Revision {}", short(&check.revision)), t, -1.0, t.muted));
                        if let Some(result) = &check.result {
                            ui.label(txt(format!("Exit code {} · {:.1}s", result.exit_code.map_or("unavailable".into(), |x| x.to_string()), result.elapsed_ms as f64 / 1000.0), t, -1.0, t.muted));
                            ui.add(Label::new(RichText::new(&result.output).monospace()).wrap());
                        }
                    });
                }
            });
        });
        if let Some((name, enabled)) = skill_change {
            engine.set_project_skill(i, &name, enabled);
            self.skills_at = None;
        }
        if toggle_index { engine.toggle_index(i); }
        if let Some(error) = save_error { engine.toast(error, true); }
        if let Some(n) = run { engine.run_verified_check(i, &self.snapshot, n); }
        if import {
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
        self.edit(ui.ctx(), t, engine, i, &id);
    }

    pub(super) fn artifact(&mut self, ui: &mut Ui, t: &Theme, a: &Artifact) -> std::io::Result<()> {
        let mut save = false;
        let ext = Artifact::extension(&a.kind).unwrap_or("txt");
        ui.horizontal(|ui| {
            let active = self.preview.as_ref().is_some_and(|p| p.0 == a.id);
            let space = ui.available_width() - 28. - ui.spacing().item_spacing.x;
            let (rect, response) = ui.allocate_exact_size(vec2(space.max(40.), t.size * 2. + 13.), Sense::click());
            let h = anim(ui, t, response.id, response.hovered() || response.has_focus() || active);
            let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            p.rect_filled(rect, t.r_small(), t.raised.gamma_multiply(h));
            p.text(rect.left_center() + vec2(14., 0.), Align2::CENTER_CENTER, artifact_icon(a), t.f(2.), mix(t.muted, t.accent, h));
            p.text(rect.min + vec2(30., 3.), Align2::LEFT_TOP, &a.title, t.f(-0.5), if active { t.accent } else { t.text });
            let info = format!("{} · {} · {} KB", a.author.map_or("You", Agent::name), ext.to_uppercase(), a.bytes.div_ceil(1024));
            p.text(rect.left_bottom() + vec2(30., -3.), Align2::LEFT_BOTTOM, info, t.f(-2.0), t.muted);
            focus_ring(ui, t, &response);
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, active, &a.title));
            if response.on_hover_text(&a.title).clicked() { self.load_preview(ui.ctx(), a); }
            save = icon(ui, t, ic::DOWNLOAD_SIMPLE, "Save as…").clicked();
        });
        if save && let Some(path) = rfd::FileDialog::new().set_file_name(format!("{}.{ext}", a.title)).save_file() {
            std::fs::copy(a.path(), path)?;
        }
        if let Some((_, content, image)) = self.preview.as_ref().filter(|p| p.0 == a.id) {
            if let Some(image) = image {
                let size = image.size_vec2();
                let scale = (ui.available_width() / size.x).min(1.0);
                if ui.add(Image::new((image.id(), size * scale)).sense(Sense::click())).on_hover_cursor(CursorIcon::ZoomIn).clicked(){super::gallery::request(ui.ctx(),Some(a.path()));}
            } else if a.kind == "markdown" {
                markdown(ui, t, content);
            } else {
                ScrollArea::both().max_height(320.0).show(ui, |ui| { ui.label(RichText::new(content).monospace()); });
            }
        }
        Ok(())
    }

    pub(super) fn load_preview(&mut self, ctx: &Context, a: &Artifact) {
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
                        let image = if image.width().max(image.height()) > 1440 { image.thumbnail(1440, 1440) } else { image }.into_rgba8();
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
        Window::new("Project preset").id(Id::unique(("project-preset", &session))).default_width(overlay_width(ctx, 552.)).resizable(true).open(&mut open).show(ctx, |ui| {
            ScrollArea::vertical().max_height((ctx.content_rect().height() - 156.).clamp(120., 540.)).show(ui, |ui| {
                ui.label("Project name");
                ui.add(TextEdit::singleline(&mut draft.title).align(egui::Align2::LEFT_CENTER).desired_width(f32::INFINITY));
                ui.label("Build command");
                ui.add(TextEdit::singleline(&mut draft.build).align(egui::Align2::LEFT_CENTER).font(t.mono()).desired_width(f32::INFINITY));
                ui.label("Launch command");
                ui.add(TextEdit::singleline(&mut draft.launch).align(egui::Align2::LEFT_CENTER).font(t.mono()).desired_width(f32::INFINITY));
                ui.label("Shared brief and approved decisions");
                ui.add(TextEdit::multiline(&mut draft.brief).desired_width(f32::INFINITY).desired_rows(4));
                section(ui, t, "Check commands");
                ui.label(txt("Commands run on a temporary checkout of the selected review revision.", t, -1.0, t.muted));
                ui.checkbox(&mut draft.verify_before_review, "Run these commands before reviewers start");
                let mut remove = None;
                for (n, check) in draft.checks.iter_mut().enumerate() {
                    ui.push_id(n, |ui| {
                        ui.horizontal(|ui| {
                            ui.add(TextEdit::singleline(&mut check.name).align(egui::Align2::LEFT_CENTER).hint_text("Check name").desired_width((ui.available_width() - 40.).max(80.)));
                            if icon(ui, t, ic::TRASH, "Remove check").clicked() { remove = Some(n); }
                        });
                        ui.add(TextEdit::singleline(&mut check.program).align(egui::Align2::LEFT_CENTER).hint_text("Program, for example cargo.exe").desired_width(f32::INFINITY));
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
    /// Run the approved plan as its tasks.
    Tasks,
}

/// Keep the same task details and approval choices in chat and in the plan panel.
pub(super) fn draft(ui: &mut Ui, t: &Theme, text: &str, tasks: &[crate::engine::PlanTask]) -> Option<PlanAct> {
    markdown(ui, t, text);
    if !tasks.is_empty() {
        disclosure(ui, t, "Tasks", Some(tasks.len()), true, |ui| {
            for task in tasks {
                let after = if task.after.is_empty() { String::new() } else { format!(" · after {}", task.after.join(", ")) };
                let owner = task.owner.map_or(String::new(), |a| format!(" · {}", a.name()));
                ui.add(Label::new(txt(format!("{}  {}{after}{owner}", task.id, task.title), t, -1., t.text)).wrap()).on_hover_text(&task.detail);
            }
        });
    }
    ui.add_space(8.);
    ui.horizontal_wrapped(|ui| {
        let mut act = None;
        if primary(ui, t, "Approve and build").clicked() { act = Some(PlanAct::Approve(true)); }
        if !tasks.is_empty() && plain(ui, t, &format!("Run as {} tasks", tasks.len()))
            .on_hover_text("Approve the plan and run independent tasks in parallel. Dependent tasks wait for their prerequisites.").clicked()
        {
            act = Some(PlanAct::Tasks);
        }
        if plain(ui, t, "Approve plan only").clicked() { act = Some(PlanAct::Approve(false)); }
        act
    }).inner
}

/// How many questions wait for the user, and whether a plan waits for approval.
pub fn waiting(s: &crate::engine::Session) -> (usize, bool) {
    match s.flow.as_ref().filter(|f| f.kind == Flow::Plan) {
        Some(f) => (f.plan.questions.iter().filter(|q| q.answer.is_none()).count(), !f.plan.draft.is_empty()),
        None => (0, false),
    }
}

pub(super) fn answers(ui: &mut Ui, t: &Theme, flow: &crate::engine::FlowRun, pending: usize) {
    let questions = &flow.plan.questions;
    let answered = questions.len() - pending;
    if answered > 0 {
        disclosure(ui, t, "Answered", Some(answered), false, |ui| {
            for q in questions {
                if let Some(answer) = &q.answer {
                    ui.label(txt(&q.question, t, -1.0, t.muted));
                    ui.label(txt(answer, t, -0.5, t.text));
                    ui.add_space(4.);
                }
            }
        });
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
    Frame::new().fill(t.tint(col, 0.045)).stroke(Stroke::new(1.0, t.tint(col, 0.25))).corner_radius(t.r()).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let head = if ready {
            format!("{}  Review the plan", ic::CHECK_CIRCLE)
        } else if pending > 0 {
            format!("{}  {} before planning", ic::QUESTION, if pending == 1 { "One question".to_string() } else { format!("{pending} questions") })
        } else {
            format!("{}  {} is drafting the plan", ic::CHECK_CIRCLE, flow.expect.name())
        };
        ui.label(RichText::new(head).font(t.b(1.0)).color(col));
        answers(ui, t, flow, pending);
        ui.add_space(4.0);
        for q in questions.iter().filter(|q| q.answer.is_none()) {
            ui.push_id(&q.id, |ui| {
                ui.horizontal_top(|ui| {
                    ui.add_space((q.depth as f32 * 16.0).min(48.0));
                    ui.vertical(|ui| {
                        ui.add_space(4.0);
                        ui.label(txt(q.agent.name(), t, -2.0, t.agent(q.agent)));
                        ui.add(Label::new(RichText::new(&q.question).font(t.b(1.0)).color(t.text)).wrap());
                        if let Some(parent) = q.parent.as_ref().and_then(|p| questions.iter().find(|x| &x.id == p)) {
                            ui.label(txt(format!("Follow-up to “{}”", crate::util::one_line(&parent.question, 90)), t, -2.0, t.muted));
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
                        ui.horizontal_wrapped(|ui| {
                            let draft = drafts.entry(q.id.clone()).or_default();
                            let room = ui.available_width();
                            let w = if room > 30. * t.size { room - 18. * t.size } else { (room - 7. * t.size).max(92.) };
                            let r = ui.add(TextEdit::singleline(draft).hint_text("Type your answer").desired_width(w).char_limit(3000));
                            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                            if (ui.add_enabled(!draft.trim().is_empty(), Button::new("Answer")).clicked() || enter) && !draft.trim().is_empty() {
                                act = Some(PlanAct::Answer(q.id.clone(), draft.clone()));
                            }
                            if plain(ui, t, "Let the team decide").clicked() {
                                act = Some(PlanAct::Answer(q.id.clone(), "Use your judgment and record the assumption in the plan.".into()));
                            }
                        });
                        ui.add_space(4.0);
                    });
                });
            });
        }
        if ready {
            ui.add_space(8.0);
            if let Some(next) = draft(ui, t, &flow.plan.draft, &flow.plan.tasks) { act = Some(next); }
            ui.label(txt("Reply in chat to request changes.", t, -1., t.muted));
        }
    });
    if let Some(PlanAct::Answer(id, _)) = &act {
        drafts.remove(id);
    }
    act
}
