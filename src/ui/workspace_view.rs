use super::*;

impl App {
    pub(super) fn workspace_view(&mut self, root: &mut Ui, e: &mut Engine) {
        let ctx = root.ctx().clone();
        let t = self.t;
        let narrow = root.available_width() < theme::THREE_PANES;
        let max_side = (root.available_width() - 380.).clamp(224., 360.);
        let inspector = e.set.plan_open || e.set.dock_open;
        let mut side = self.page == Page::Chat && e.set.side_open && !(narrow && inspector && self.cur.is_some());
        let initial = side;
        let slim = Panel::left("compact-nav")
            .exact_size(56.)
            .show_separator_line(!t.halo)
            .resizable(false)
            .frame(Frame::new().fill(t.panel).inner_margin(Margin::symmetric(8, 12)));
        let full = Panel::left(if t.compact { "compact-side" } else { "side" })
            .show_separator_line(!t.halo)
            .resizable(true)
            .default_size(if t.compact { 230. } else { 274. })
            .size_range(224.0..=max_side)
            .frame(Frame::new().fill(t.panel).inner_margin(if t.compact { Margin::same(8) } else { Margin::same(12) }));
        Panel::show_switched(root, &mut side, slim, full, |ui, expanded| {
            contain(ui, |ui| self.navigation(ui, e, expanded, narrow));
        });
        if initial != side {
            if side {
                self.page = Page::Chat;
                if narrow {
                    e.set.dock_open = false;
                    e.set.plan_open = false;
                }
            }
            e.set.side_open = side;
        }
        let si = self.cur.as_ref().and_then(|c| e.idx(c));
        let mut term = e.set.term_open;
        Panel::bottom("term")
            .resizable(true)
            .default_size(260.0)
            .size_range(120.0..=(root.available_height() - 300.).clamp(120., 700.))
            .frame(Frame::new().fill(t.panel).inner_margin(Margin { left: 8, right: 8, top: 4, bottom: 4 }))
            .show_collapsible(root, &mut term, |ui| {
                if contain(ui, |ui| self.terms.show(ui, &t, e, si)) {
                    e.set.term_open = false;
                }
            });
        if !term {
            e.set.term_open = false;
        }
        if self.page == Page::Chat
            && let Some(si) = si
        {
            let widest = (root.available_width() - 385.).clamp(270., 840.);
            let mut open = e.set.dock_open || e.set.plan_open;
            let before = open;
            if open {
                self.showing_inspector = e.set.dock_open;
            }
            // One sliding surface means switching tools never briefly squeezes
            // the transcript between two independently moving panels.
            Panel::right("dock")
                .show_separator_line(!t.halo)
                .resizable(true)
                .drag_to_open(false)
                .default_size(348.)
                .size_range(270.0..=widest)
                .frame(Frame::new().fill(t.inspector).inner_margin(Margin::symmetric(16, 12)))
                .show_collapsible(root, &mut open, |ui| {
                    contain(ui, |ui| {
                        if !before && self.showing_inspector && e.set.dock == "browser" {
                            // Never reopen a hidden browser during its closing transition.
                            return;
                        }
                        if self.showing_inspector {
                            self.dock(ui, e, si);
                        } else {
                            self.plan_panel(ui, e, si);
                        }
                    })
                });
            if before && !open {
                e.set.dock_open = false;
                e.set.plan_open = false;
            }
            if !e.set.dock_open {
                self.browser.hide(e);
            }
        } else {
            self.browser.hide(e);
        }
        // Keep the narrow layout edge-to-edge and reserve the same inset across pages.
        let inset = !narrow && !t.compact && (t.halo || self.page != Page::Prefs);
        schemes::brighten(&ctx, &t, si.is_some_and(|i| e.sessions[i].any_busy()));
        let sheet = root.available_rect_before_wrap().shrink(8.);
        let canvas = if inset {
            root.painter().rect_filled(root.available_rect_before_wrap(), 0., t.panel);
            Frame::new().fill(t.bg).stroke(Stroke::new(t.border, t.line))
                .corner_radius(t.r()).outer_margin(Margin::same(8)).inner_margin(Margin::same(4))
        } else { Frame::new().fill(t.bg) };
        CentralPanel::default().frame(canvas).show(root, |ui| {
            let from = motion::mark(ui);
            let mut lift = 0.;
            schemes::backdrop(ui, &t, ui.available_rect_before_wrap());
            if self.last_view.as_ref().is_none_or(|(page, id)| *page != self.page || id != &self.cur) {
                self.last_view = Some((self.page, self.cur.clone()));
                self.entered = Some(std::time::Instant::now());
            }
            if let Some(start) = self.entered {
                let elapsed = start.elapsed().as_secs_f32();
                let length = t.duration * 1.6;
                if t.anim && elapsed < length {
                    let k = motion::ease(elapsed / length);
                    ui.multiply_opacity(0.25 + 0.75 * k);
                    lift = 10. * (1. - k);
                    ctx.request_repaint();
                } else {
                    self.entered = None;
                }
            }
            self.chat_w = ui.available_width();
            match self.page {
                Page::Usage => usage::show(ui, &t, e),
                Page::Prefs => {
                    let cwd = si.map(|i| e.sessions[i].cwd.clone()).unwrap_or_default();
                    self.prefs.show(ui, &t, e, &cwd);
                }
                Page::Chat => match self.cur.clone().filter(|c| e.idx(c).is_some()) {
                    Some(id) => {
                        let mut open = None;
                        self.chat.show(ui, &t, e, &id, &mut open);
                        if let Some(f) = self.chat.opened.take() {
                            self.select(e, &f);
                        }
                        if let (Some(p), Some(i)) = (open, e.idx(&id)) {
                            self.open_file(e, i, &p);
                        }
                    }
                    None => {
                        let h = ui.available_height();
                        let w = ui.available_width();
                        ui.add_space(((h - 226.) * 0.45).max(8.));
                        ui.vertical_centered(|ui| {
                            if h > 235. {
                                let (r, _) = ui.allocate_exact_size(Vec2::splat(60.), Sense::hover());
                                brand(ui, r, t.accent);
                                ui.add_space(8.);
                            }
                            ui.label(strong("Welcome to Tandem", &t, if w > 450. { 13. } else { 8. }));
                            ui.label(txt("Start a project or talk through an idea with your team.", &t, 0., t.muted));
                            ui.add_space(16.);
                            let width = (w - 36.).min(478.);
                            ui.allocate_ui_with_layout(vec2(width, 72.), Layout::top_down(Align::Min), |ui| {
                                let (folder, talk) = navigation::start_actions(ui, &t);
                                if folder.is_some() || talk {
                                    self.start_chat(e, folder);
                                }
                            });
                            if !e.set.recent.is_empty() && plain(ui, &t, "Recent projects").clicked() {
                                self.new_open = true;
                            }
                        });
                    }
                },
            }
            motion::shift(ui, from, vec2(0., lift));
        });
        if inset { motion::catch(root, &t, sheet, t.radius); }
    }
}
