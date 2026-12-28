//! Navigation is one collapsible panel. Only the expanded view needs the chat index.
use super::*;
use crate::engine::Session;

struct Group {
    key: String,
    title: String,
    icon: &'static str,
    rows: Vec<usize>,
}

struct RowKey {
    id: String,
    title: String,
    cwd: String,
    updated: i64,
    archived: bool,
    pinned: bool,
    talk: bool,
}

impl RowKey {
    fn matches(&self, s: &Session) -> bool {
        self.updated == s.updated
            && self.archived == s.archived
            && self.pinned == s.pinned
            && self.talk == s.cfg.talk
            && self.id == s.id
            && self.title == s.title
            && self.cwd == s.cwd
    }
}

#[derive(Default)]
pub(super) struct ChatIndex {
    // Reuse the grouping and sort across repaints. Visual state (e.g. approvals,
    // unread, drafts and live status) is read from the session at paint time.
    keys: Vec<RowKey>,
    groups: Vec<Group>,
    projects: Vec<(String, usize)>,
    archived: usize,
    filter: (String, Option<String>, bool),
}

impl ChatIndex {
    fn update(&mut self, e: &Engine, search: &str, hits: &[String], project: &Option<String>, archived: bool) {
        if self.filter.0 == search
            && self.filter.1 == *project
            && self.filter.2 == archived
            && self.keys.len() == e.sessions.len()
            && self.keys.iter().zip(&e.sessions).all(|(k, s)| k.matches(s))
        {
            return;
        }
        self.keys = e
            .sessions
            .iter()
            .map(|s| RowKey {
                id: s.id.clone(),
                title: s.title.clone(),
                cwd: s.cwd.clone(),
                updated: s.updated,
                archived: s.archived,
                pinned: s.pinned,
                talk: s.cfg.talk,
            })
            .collect();
        self.regroup(search, hits, project, archived);
    }

    fn regroup(&mut self, search: &str, hits: &[String], project: &Option<String>, archived: bool) {
        self.filter = (search.to_owned(), project.clone(), archived);
        self.groups.clear();
        self.projects.clear();
        self.archived = 0;
        let q = search.trim().to_lowercase();
        let mut order: Vec<usize> = (0..self.keys.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(self.keys[i].updated));
        let mut seen = std::collections::HashSet::new();
        let mut positions = std::collections::HashMap::new();
        for i in order {
            let s = &self.keys[i];
            let path = guild::server_of(&s.cwd);
            if !s.archived && seen.insert(path.clone()) {
                self.projects.push((path.clone(), i));
            }
            if q.is_empty() {
                if project.as_ref().is_some_and(|p| p != &path) {
                    continue;
                }
                if s.archived {
                    self.archived += 1;
                    if !archived {
                        continue;
                    }
                }
            } else if !s.title.to_lowercase().contains(&q) && !s.cwd.to_lowercase().contains(&q) && !hits.contains(&s.id) {
                continue;
            }
            let (key, title, icon) = if s.archived {
                ("archived".to_owned(), "Archived".to_owned(), ic::ARCHIVE)
            } else if s.pinned {
                ("pinned".to_owned(), "Pinned".to_owned(), ic::PUSH_PIN)
            } else {
                (format!("folder:{path}"), util::place(&s.cwd), if s.talk { ic::CHATS } else { ic::FOLDER_SIMPLE })
            };
            let pos = *positions.entry(key.clone()).or_insert_with(|| {
                self.groups.push(Group { key, title, icon, rows: Vec::new() });
                self.groups.len() - 1
            });
            self.groups[pos].rows.push(i);
        }
        self.groups.sort_by_key(|g| match g.key.as_str() {
            "pinned" => 0,
            "archived" => 2,
            _ => 1,
        });
    }
}

/// The picker is short-lived. Directory discovery runs once per opening, never in the render loop.
#[derive(Default)]
pub(super) struct ProjectPicker {
    paths: Vec<(String, &'static str)>,
    scan: Option<std::sync::mpsc::Receiver<Vec<String>>>,
    started: bool,
    query: String,
    pub(super) matches: Vec<usize>,
}

impl ProjectPicker {
    pub(super) fn update(&mut self, ui: &Ui, set: &Settings, query: &str) -> bool {
        let first = !self.started;
        let mut changed = first || query != self.query;
        if first {
            self.started = true;
            self.paths = set.recent.iter().map(|p| (p.clone(), ic::CLOCK_COUNTER_CLOCKWISE)).collect();
            if !set.projects_root.is_empty() {
                let root = set.projects_root.clone();
                let ctx = ui.ctx().clone();
                let (tx, rx) = std::sync::mpsc::channel();
                self.scan = Some(rx);
                std::thread::spawn(move || {
                    let mut paths: Vec<_> = std::fs::read_dir(root)
                        .into_iter()
                        .flatten()
                        .flatten()
                        .filter(|x| x.file_type().is_ok_and(|f| f.is_dir()))
                        .map(|x| x.path().to_string_lossy().into_owned())
                        .collect();
                    paths.sort_by_cached_key(|p| p.to_lowercase());
                    let _ = tx.send(paths);
                    ctx.request_repaint();
                });
            }
        }
        if let Some(rx) = &self.scan
            && let Ok(paths) = rx.try_recv()
        {
            self.scan = None;
            for p in paths {
                if !set.recent.iter().any(|r| r.eq_ignore_ascii_case(&p)) {
                    self.paths.push((p, ic::FOLDER_SIMPLE));
                }
            }
            changed = true;
        }
        if changed {
            self.filter(query);
        }
        first
    }

    fn filter(&mut self, query: &str) {
        self.query = query.to_owned();
        let q = query.trim().trim_matches('"');
        let lower = q.to_lowercase();
        self.paths.retain(|(_, g)| *g != ic::FOLDER_OPEN);
        let absolute = std::path::Path::new(q).is_absolute();
        if absolute {
            self.paths.push((q.to_owned(), ic::FOLDER_OPEN));
        }
        self.matches.clear();
        if absolute {
            self.matches.push(self.paths.len() - 1);
        }
        self.matches.extend(self.paths.iter().enumerate().filter_map(|(i, (p, _))| {
            if absolute && p.eq_ignore_ascii_case(q) {
                return None;
            }
            (lower.is_empty() || p.to_lowercase().contains(&lower)).then_some(i)
        }));
    }

    pub(super) fn entry(&self, position: usize) -> (&str, &'static str) {
        let (path, glyph) = &self.paths[self.matches[position]];
        (path, glyph)
    }

    pub(super) fn scanning(&self) -> bool {
        self.scan.is_some()
    }
}

fn nav_button(ui: &mut Ui, t: &Theme, glyph: &str, label: &str, hint: &str, selected: bool, primary: bool) -> Response {
    let width = ui.available_width();
    let slim = width < 100.;
    let (rect, r) = ui.allocate_exact_size(vec2(width, if primary || slim { 38. } else { 34. }), Sense::click());
    let hover = anim(ui, t, r.id, r.hovered() || r.has_focus());
    let pressed = anim(ui, t, r.id.with("press"), r.is_pointer_button_down_on());
    let fill = if primary && t.outlined {
        theme::mix(t.button, t.hover(), hover)
    } else if primary {
        theme::mix(t.actions, Color32::WHITE, hover * 0.14)
    } else {
        let active = anim(ui, t, r.id.with("selected"), selected);
        theme::mix(theme::mix(t.panel, t.hover(), hover), t.active_nav, active)
    };
    let ink = if primary && t.outlined {
        t.actions
    } else if primary {
        t.on(fill)
    } else if selected {
        t.accent
    } else {
        theme::mix(t.muted, t.text, 0.48 + hover * 0.52)
    };
    let p = ui.painter();
    let center = rect.center();
    let face = rect.shrink(pressed * 1.35);
    if primary && t.outlined {
        p.rect(face, t.r_small(), fill, Stroke::new(1., theme::mix(t.line, t.muted, hover)), StrokeKind::Inside);
    } else {
        p.rect_filled(face, t.r(), fill);
    }
    if r.has_focus() {
        p.rect_stroke(rect.expand(1.5), t.r(), Stroke::new(2., t.focus), StrokeKind::Outside);
    }
    let x = if slim { center.x } else { rect.left() + 19. + if t.anim { 2. * (hover - pressed) } else { 0. } };
    p.text(pos2(x, center.y), Align2::CENTER_CENTER, glyph, FontId::proportional(18. - pressed), ink);
    if !slim {
        p.text(rect.left_center() + vec2(38., 0.), Align2::LEFT_CENTER, label, if primary { t.b(0.) } else { t.f(-0.5) }, ink);
        p.text(rect.right_center() - vec2(12., 0.), Align2::RIGHT_CENTER, hint, t.f(-2.), theme::mix(ink, fill, 0.28));
    }
    r.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));
    if slim { r.on_hover_text(label) } else { r }
}

impl App {
    pub(super) fn reveal_chats(&mut self, e: &mut Engine, search: bool) {
        self.page = Page::Chat;
        self.workflow = false;
        e.set.side_open = true;
        self.search_focus = search;
    }

    pub(super) fn navigation(&mut self, ui: &mut Ui, e: &mut Engine, expanded: bool, narrow: bool) {
        let t = self.t;
        ui.spacing_mut().item_spacing.y = 4.;
        let reveal = |e: &mut Engine| {
            if narrow {
                e.set.dock_open = false;
                e.set.plan_open = false;
            }
        };
        if expanded {
            ui.horizontal(|ui| {
                ui.add_space(4.);
                let (r, _) = ui.allocate_exact_size(Vec2::splat(29.), Sense::hover());
                brand(ui, r, t.accent);
                ui.label(strong("Tandem", &t, if t.compact { 1. } else { 4. }));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if icon(ui, &t, ic::SIDEBAR_SIMPLE, "Collapse sidebar (Ctrl+B)").clicked() {
                        e.set.side_open = false;
                    }
                });
            });
            ui.add_space(if t.compact { 4. } else { 12. });
        } else {
            ui.vertical_centered(|ui| {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(30.), Sense::click());
                brand(ui, r, t.accent);
                resp.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Back to chats"));
                if resp.on_hover_text("Back to chats").clicked() {
                    self.page = Page::Chat;
                }
            });
            ui.add_space(8.);
        }
        if nav_button(ui, &t, ic::PLUS, "New chat", "Ctrl+N", false, true).clicked() {
            self.new_open = true;
        }
        if !expanded {
            if nav_button(ui, &t, ic::SIDEBAR_SIMPLE, "Show chats (Ctrl+B)", "", false, false).clicked() {
                reveal(e);
                self.reveal_chats(e, false);
            }
            if nav_button(ui, &t, ic::MAGNIFYING_GLASS, "Search chats (Ctrl+K)", "", false, false).clicked() {
                reveal(e);
                self.reveal_chats(e, true);
            }
        }
        let tools_heading = expanded && !t.compact && ui.available_height() > 460.;
        Panel::bottom("nav-actions").show_separator_line(false).frame(Frame::new().inner_margin(Margin { top: 8, ..Margin::ZERO })).show(
            ui,
            |ui| {
                ui.separator();
                if tools_heading {
                    ui.add_space(4.);
                    ui.label(RichText::new("   TOOLS").font(t.b(-3.)).color(t.muted));
                }
                ui.add_space(4.);
                if nav_button(ui, &t, ic::STACK, "Workflow", "", self.workflow && expanded, false).clicked() {
                    self.workflow = !(self.workflow && expanded);
                    self.page = Page::Chat;
                    e.set.side_open = true;
                    reveal(e);
                }
                let mut top = None;
                let team = e.team();
                for a in &team {
                    for l in &e.limits[a.i()] {
                        if top.is_none_or(|(_, v)| l.used > v) {
                            top = Some((a.name(), l.used));
                        }
                    }
                }
                let hint = top.map_or_else(String::new, |(name, v)| {
                    if ui.available_width() > t.size * 15. && name.len() <= 9 { format!("{name}  {v:.0}%") } else { format!("{v:.0}%") }
                });
                let r = nav_button(ui, &t, ic::CHART_BAR, "Usage", &hint, self.page == Page::Usage, false);
                if r.clicked() {
                    self.page = if self.page == Page::Usage { Page::Chat } else { Page::Usage };
                    if self.page == Page::Usage {
                        e.refresh_usage();
                    }
                }
                if expanded {
                    r.on_hover_ui(|ui| {
                        ui.label(strong("Usage and limits", &t, 0.));
                        for a in team {
                            let usage = e.limits[a.i()].iter().map(|l| l.used).max_by(f32::total_cmp);
                            let text = usage.map_or_else(
                                || if !e.account[a.i()].error.is_empty() { "Offline".to_owned() } else { "No limit reported".to_owned() },
                                |v| format!("{v:.0}% used"),
                            );
                            ui.label(txt(format!("{}   {text}", a.name()), &t, -1., t.muted));
                        }
                    });
                }
                if nav_button(ui, &t, ic::GEAR_SIX, "Settings", "Ctrl+,", self.page == Page::Prefs, false).clicked() {
                    self.page = if self.page == Page::Prefs { Page::Chat } else { Page::Prefs };
                }
            },
        );
        if expanded {
            ui.add_space(4.);
            if self.workflow {
                self.workflow_sidebar(ui, e);
            } else {
                self.sidebar(ui, e);
            }
        }
    }

    fn sidebar(&mut self, ui: &mut Ui, e: &mut Engine) {
        let t = self.t;
        let id = Id::unique("chat-search");
        let focus = ui.memory(|m| m.has_focus(id));
        let k = anim(ui, &t, id, focus);
        let mut changed = false;
        Frame::new()
            .fill(theme::mix(t.panel, t.raised, 0.47 + k * 0.46))
            .stroke(Stroke::new(1., theme::mix(t.line, t.accent, k * 0.8)))
            .corner_radius(t.r())
            .inner_margin(Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.;
                    ui.label(txt(ic::MAGNIFYING_GLASS, &t, 2., theme::mix(t.muted, t.accent, k)));
                    let w = (ui.available_width() - (t.size * 3.6).max(46.)).max(30.);
                    let r = ui.add(
                        TextEdit::singleline(&mut self.search)
                            .id(id)
                            .hint_text("Search chats")
                            .font(t.f(-0.5))
                            .frame(Frame::NONE)
                            .align(Align2::LEFT_CENTER)
                            .min_size(vec2(0., ui.spacing().interact_size.y))
                            .desired_width(w),
                    );
                    if std::mem::take(&mut self.search_focus) {
                        r.request_focus();
                    }
                    changed = r.changed();
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if self.search.is_empty() {
                            ui.label(txt("Ctrl+K", &t, -2., t.muted));
                        } else if icon(ui, &t, ic::X, "Clear search").clicked() {
                            self.search.clear();
                            changed = true;
                        }
                    });
                });
            });
        if changed {
            self.hits = if self.search.trim().chars().count() > 1 { e.store.search(self.search.trim()) } else { Vec::new() };
        }
        self.index.update(e, &self.search, &self.hits, &self.server, self.show_archived);
        if self.server.is_some() && !self.index.projects.iter().any(|(key, _)| Some(key) == self.server.as_ref()) {
            self.server = None;
            self.index.update(e, &self.search, &self.hits, &None, self.show_archived);
        }
        ui.add_space(12.);
        let searching = !self.search.trim().is_empty();
        let mut pick = None;
        let mut act: Option<(usize, &str)> = None;
        if searching || self.index.projects.len() > 1 || self.server.is_some() {
            ui.horizontal(|ui| {
                ui.add_space(4.);
                ui.label(strong(if searching { "Search results" } else { "Chats" }, &t, 0.));
                if !searching {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let r = icon_on(ui, &t, ic::FUNNEL, "Filter by project", self.server.is_some());
                        Popup::menu(&r).show(|ui| menu_body(ui, 288., |ui| {
                            if menu_item(ui, &t, ic::CHATS, "All projects") {
                                self.server = None;
                            }
                            ui.separator();
                            for (key, i) in &self.index.projects {
                                let s = &e.sessions[*i];
                                if choice(ui, &t, self.server.as_ref() == Some(key), &util::place(&s.cwd), &s.cwd, t.accent) {
                                    self.server = Some(key.clone());
                                    if !self
                                        .cur
                                        .as_ref()
                                        .and_then(|id| e.idx(id))
                                        .is_some_and(|n| guild::server_of(&e.sessions[n].cwd) == *key)
                                    {
                                        pick = Some(s.id.clone());
                                    }
                                    ui.close();
                                }
                            }
                        }));
                    });
                }
            });
        }
        ScrollArea::vertical().id_salt("sessions").auto_shrink([false, false]).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = if t.halo { 2. } else { 4. };
            let origin = ui.cursor().top();
            let highlight = ui.painter().add(Shape::Noop);
            let mut selected = None;
            if self.index.groups.is_empty() && (!e.sessions.is_empty() || searching) {
                let (a, b) = if searching {
                    ("No matches", "Try a title, folder or message")
                } else {
                    ("No chats yet", "Create a chat to get started")
                };
                empty(ui, &t, ic::CHATS_CIRCLE, a, b);
            }
            for group in &self.index.groups {
                let key = ui.scope_id().with((&group.key, searching));
                let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), key,
                    searching || !e.set.collapsed_projects.contains(&group.key));
                let selected_group = group.rows.iter().any(|&i| self.cur.as_deref() == Some(&e.sessions[i].id));
                ui.add_space(4.);
                let (rect, r) = ui.allocate_exact_size(vec2(ui.available_width(), 30.), Sense::click());
                if r.clicked() {
                    state.toggle(ui);
                    if !searching {
                        if state.is_open() { e.set.collapsed_projects.remove(&group.key); }
                        else { e.set.collapsed_projects.insert(group.key.clone()); }
                        e.set.save();
                    }
                }
                if selected_group && !state.is_open() { ui.add_space(4.); }
                let open = state.openness(ui.ctx());
                if ui.is_rect_visible(rect) {
                    let ink = theme::mix(t.muted, t.text, anim(ui, &t, key, r.hovered() || r.has_focus()));
                    let center = rect.left_center();
                    let p = ui.painter();
                    p.text(center + vec2(16., 0.), Align2::CENTER_CENTER, group.icon, FontId::proportional(16.), ink);
                    clipped(ui, &group.title, center + vec2(31., 0.), rect.width() - 62., t.b(-1.5), ink);
                    let c = rect.right_center() - vec2(14., 0.);
                    let rot = emath::Rot2::from_angle(open * std::f32::consts::FRAC_PI_2);
                    p.line(vec![c + rot * vec2(-2., -4.), c + rot * vec2(2., 0.), c + rot * vec2(-2., 4.)], Stroke::new(1.3, ink));
                    focus_ring(ui, &t, &r);
                    r.widget_info(|| WidgetInfo::selected(Role::Button, true, state.is_open(), &group.title));
                    if group.key.starts_with("folder:") {
                        r.on_hover_text(&e.sessions[group.rows[0]].cwd);
                    }
                }
                state.show_body_unindented(ui, |ui| {
                    for &i in &group.rows {
                        let s = &e.sessions[i];
                        if let Some((id, name)) = &mut self.rename
                            && *id == s.id
                        {
                            let r = ui.add(TextEdit::singleline(name).desired_width(f32::INFINITY));
                            if !r.has_focus() && !r.lost_focus() {
                                r.request_focus();
                            }
                            if r.lost_focus() {
                                act = Some((i, "renamed"));
                            }
                            continue;
                        }
                        let on = self.cur.as_deref() == Some(&s.id) && self.page == Page::Chat;
                        let (rect, _) =
                            ui.allocate_exact_size(vec2(ui.available_width(), if t.compact { (t.row_height - 6.).max(26.) } else { t.row_height }), Sense::hover());
                        if on {
                            selected = Some((rect, Id::unique(("chat-row", &s.id))));
                            if t.nav_gap > 0. { ui.add_space(t.nav_gap); }
                        }
                        if !ui.is_rect_visible(rect) {
                            continue;
                        }
                        let r = ui.interact(rect, key.with(&s.id), Sense::click());
                        chat_row(ui, &t, s, &r, on);
                        focus_ring(ui, &t, &r);
                        r.widget_info(|| WidgetInfo::selected(Role::Button, true, on, &s.title));
                        if r.clicked() {
                            pick = Some(s.id.clone());
                        }
                        if r.double_clicked() {
                            act = Some((i, "rename"));
                        }
                        r.on_hover_ui(|ui| {
                            ui.set_max_width(340.);
                            ui.label(strong(&s.title, &t, 0.));
                            ui.label(txt(&s.cwd, &t, -2., t.muted));
                            if !s.preview.is_empty() {
                                ui.add(Label::new(txt(&s.preview, &t, -1., t.text)).wrap());
                            }
                        })
                        .context_menu(|ui| menu_body(ui, 240., |ui| {
                            for (g, l, k) in [
                                (ic::PENCIL_SIMPLE, "Rename", "rename"),
                                (ic::PUSH_PIN, if s.pinned { "Unpin" } else { "Pin" }, "pin"),
                                (ic::ARCHIVE, if s.archived { "Restore" } else { "Archive" }, "archive"),
                                (ic::EXPORT, "Export as Markdown", "export"),
                            ] {
                                if menu_item(ui, &t, g, l) {
                                    act = Some((i, k));
                                }
                            }
                            if menu_item_c(ui, &t, ic::TRASH, "Delete", t.bad) {
                                act = Some((i, "delete"));
                            }
                        }));
                    }
                });
            }
            if let Some((row, key)) = selected {
                let row = motion::glide(ui, &t, ui.scope_id().with("highlight"), key, row, origin);
                ui.painter().set(highlight, Shape::rect_filled(row, t.r_small(), t.active_nav));
            }
            let n = self.index.archived;
            if n > 0 && !searching {
                ui.add_space(8.);
                let l = if self.show_archived { "Hide archived".to_owned() } else { format!("Show archived ({n})") };
                if ui.add(Button::new(txt(l, &t, -2., t.muted)).fill(Color32::TRANSPARENT)).clicked() {
                    self.show_archived ^= true;
                }
            }
        });
        if let Some(p) = pick {
            self.select(e, &p);
        }
        if let Some((i, k)) = act {
            let id = e.sessions[i].id.clone();
            match k {
                "rename" => self.rename = Some((id, e.sessions[i].title.clone())),
                "renamed" => {
                    if let Some((_, n)) = self.rename.take()
                        && !n.trim().is_empty()
                    {
                        e.set_title(&id, &n);
                    }
                }
                "pin" => {
                    e.sessions[i].pinned ^= true;
                    e.mark(&id);
                }
                "archive" => {
                    e.sessions[i].archived ^= true;
                    if !e.sessions[i].archived && e.sessions[i].loaded { e.watch_project(i); }
                    e.mark(&id);
                }
                "export" => {
                    e.load(&id);
                    let name: String = e.sessions[i].title.chars().map(|c| if r#"\/:*?"<>|"#.contains(c) { '-' } else { c }).collect();
                    if let Some(p) = rfd::FileDialog::new().set_file_name(format!("{name}.md")).save_file() {
                        match std::fs::write(p, e.export(&id)) {
                            Ok(()) => e.toast("Chat exported", false),
                            Err(x) => e.toast(format!("Could not export: {x}"), true),
                        }
                    }
                }
                _ => self.confirm = Some(Confirm::Delete(id, e.sessions[i].title.clone())),
            }
        }
    }
}

pub(super) fn clipped(ui: &Ui, text: &str, at: Pos2, width: f32, font: FontId, color: Color32) {
    let mut job = text::LayoutJob::simple(text.replace(['\n', '\r'], " "), font, color, width.max(1.));
    job.wrap = text::TextWrapping::truncate_at_width(width.max(1.));
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(at - vec2(0., galley.size().y / 2.), galley, color);
}

fn chat_row(ui: &Ui, t: &Theme, s: &Session, r: &Response, on: bool) {
    let rect = r.rect;
    let p = ui.painter();
    let hover = anim(ui, t, r.id, r.hovered() || r.has_focus());
    let selected = anim(ui, t, r.id.with("active"), on);
    p.rect_filled(rect, t.r_small(), t.hover().gamma_multiply(hover * 0.85 * (1. - selected)));
    // The gutter only speaks up when a chat needs attention, so quiet chats stay plain text.
    let mark = rect.left_center() + vec2(17., 0.);
    if selected > 0. && !t.halo {
        let rail = Rect::from_center_size(rect.left_center() + vec2(2., 0.), vec2(2., rect.height() * 0.5 * selected));
        p.rect_filled(rail, 1., t.accent.gamma_multiply(selected));
    }
    let c = rect.right_center() - vec2(11., 0.);
    let busy = Agent::ALL.into_iter().filter(|a| s.busy(*a)).count();
    if !s.approvals.is_empty() || !s.work.session_proposals.is_empty() {
        p.text(mark, Align2::CENTER_CENTER, ic::HAND_PALM, FontId::proportional(15.), t.warn);
    } else if let Some(a) = Agent::ALL.into_iter().find(|a| s.busy(*a)) {
        dot(ui, t, mark, t.agent(a), true);
    } else if s.unread && !on {
        p.circle_filled(mark, 3.5, t.accent);
    } else if !s.draft.trim().is_empty() && !on {
        p.text(mark, Align2::CENTER_CENTER, ic::PENCIL_SIMPLE, FontId::proportional(13.), t.muted);
    }
    let note = if busy > 1 { format!("{busy} agents") } else { util::ago(s.updated) };
    let right = p.text(c, Align2::RIGHT_CENTER, note, t.f(-3.), t.muted).left();
    let x = rect.left() + 33.;
    let ink = if on || s.unread { t.text } else { theme::mix(t.muted, t.text, 0.56 + hover * 0.44) };
    clipped(ui, &s.title, pos2(x, c.y), right - x - 7., if on || s.unread { t.b(-0.5) } else { t.f(-0.5) }, ink);
}

pub(super) fn start_actions(ui: &mut Ui, t: &Theme) -> (Option<String>, bool) {
    let mut folder = None;
    let mut talk = false;
    let w = (ui.available_width() - 12.) / 2.;
    let small = w < 185. || t.size > 17.;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 12.;
        for (glyph, title, hint, project) in
            [(ic::FOLDER_SIMPLE, "Open folder", "Work on a project", true), (ic::CHATS, "Just talk", "Chat without files", false)]
        {
            let (rect, r) = ui.allocate_exact_size(vec2(w, if small { 56. } else { 72. }), Sense::click());
            let k = anim(ui, t, r.id, r.hovered() || r.has_focus());
            let ink = if project { t.accent } else { t.text };
            let fill = theme::mix(t.raised, t.accent, k * 0.08 + if project { 0.09 } else { 0. });
            let border = theme::mix(t.line, t.accent, if project { 0.36 + k * 0.64 } else { k * 0.65 });
            ui.painter().rect(rect, t.r(), fill, Stroke::new(1., border), StrokeKind::Inside);
            ui.painter().text(
                rect.left_center() + vec2(if small { 19. } else { 26. }, 0.),
                Align2::CENTER_CENTER,
                glyph,
                FontId::proportional(21. + k),
                ink,
            );
            motion::catch(ui, t, rect, t.radius);
            let x = if small { 36. } else { 49. };
            clipped(ui, title, rect.left_center() + vec2(x, if small { 0. } else { -10. }), w - x - 6., t.b(0.), ink);
            if !small {
                clipped(ui, hint, rect.left_center() + vec2(x, 10.), w - x - 6., t.f(-1.5), t.muted);
            }
            focus_ring(ui, t, &r);
            r.widget_info(|| WidgetInfo::labeled(Role::Button, true, title));
            if r.clicked() {
                if project {
                    folder = rfd::FileDialog::new().pick_folder().map(|p| p.to_string_lossy().into_owned());
                } else {
                    talk = true;
                }
            }
        }
    });
    (folder, talk)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_groups_keep_similar_names_distinct_and_search_is_global() {
        let mut index = ChatIndex::default();
        #[cfg(windows)]
        let cwds = ["D:/Team/Alpha", "E:/Other/Alpha", "d:\\team\\alpha\\", "D:/Team/Alpha", "E:/Other/Alpha"];
        #[cfg(not(windows))]
        let cwds = ["/work/team/Alpha", "/other/team/Alpha", "/work/team/Alpha/", "/work/team/Alpha", "/other/team/Alpha"];
        for (i, cwd) in cwds.iter().enumerate() {
            index.keys.push(RowKey {
                id: i.to_string(),
                cwd: (*cwd).into(),
                title: format!("Chat {i}"),
                updated: i as i64,
                pinned: i == 3,
                archived: i == 4,
                talk: false,
            });
        }
        index.regroup("", &[], &None, false);
        assert_eq!(index.projects.len(), 2);
        assert_eq!(index.groups.len(), 3);
        assert_eq!(index.groups[0].key, "pinned");
        assert_eq!(index.groups[1].rows, [2, 0]);
        assert_eq!(index.groups[2].rows, [1]);
        assert_eq!(index.archived, 1);
        let filter = Some(if cfg!(windows) { "d:/team/alpha" } else { "/work/team/Alpha" }.to_owned());
        index.regroup("", &[], &filter, true);
        assert_eq!(index.groups.len(), 2);
        assert_eq!(index.archived, 0);
        index.regroup("chat 4", &["1".to_owned()], &filter, false);
        assert_eq!(index.groups[0].rows, [1]);
        assert_eq!(index.groups[1].key, "archived");
    }

    #[test]
    fn picker_deduplicates_pasted_paths_and_clears_temporary_entries() {
        let mut picker = ProjectPicker::default();
        let p = std::env::temp_dir().join("Tandem").to_string_lossy().into_owned();
        picker.paths.push((p.clone(), ic::CLOCK_COUNTER_CLOCKWISE));
        picker.filter(&format!(" \"{p}\" "));
        assert_eq!(picker.matches.len(), 1);
        assert_eq!(picker.entry(0), (p.as_str(), ic::FOLDER_OPEN));
        picker.filter("tANdem");
        assert_eq!(picker.matches.len(), 1);
        assert_eq!(picker.entry(0), (p.as_str(), ic::CLOCK_COUNTER_CLOCKWISE));
        picker.filter("nothing matches this");
        assert!(picker.matches.is_empty());
    }
}
