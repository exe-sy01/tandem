use super::*;

impl App {
    pub(super) fn workspace_view(&mut self, root: &mut Ui, e: &mut Engine) {
        let ctx = root.ctx().clone();
        let t = self.t;
        let nav = if t.layout == Template::Folio {
            Panel::bottom("workspace-bottom-nav")
        } else {
            Panel::top("workspace-nav")
        };
        if t.layout == Template::Guild {
            self.guild_rail(root, e);
        } else {
            nav.exact_size(48.)
                .show_separator_line(true)
                .frame(Frame::new().fill(t.panel).inner_margin(Margin::symmetric(14, 5)))
                .show(root, |ui| self.workspace_nav(ui, e));
        }
        if t.layout == Template::Mosaic {
            self.board_rail(root, e);
        }
        let wide = root.available_width() >= 1020.;
        let mut side = e.set.side_open && self.page == Page::Chat && (wide || !e.set.dock_open);
        let initial = side;
        let side_panel = if t.layout == Template::Console {
            Panel::right("log-history")
        } else {
            Panel::left("side")
        };
        side_panel
            .resizable(true)
            .default_size(match t.layout { Template::Console => 218., Template::Guild => 236., _ => 244. })
            .size_range(180.0..=360.0)
            .frame(Frame::new().fill(t.panel).inner_margin(Margin::symmetric(12, 14)))
            .show_collapsible(root, &mut side, |ui| {
                contain(ui, |ui| {
                    if self.workflow {
                        self.workflow_sidebar(ui, e)
                    } else {
                        self.sidebar(ui, e)
                    }
                })
            });
        if initial && !side {
            e.set.side_open = false;
        }
        let si = self.cur.as_ref().and_then(|c| e.idx(c));
        let mut term = e.set.term_open;
        Panel::bottom("term")
            .resizable(true)
            .default_size(260.0)
            .size_range(120.0..=700.0)
            .frame(Frame::new().fill(t.panel).inner_margin(Margin {
                left: 8,
                right: 8,
                top: 4,
                bottom: 4,
            }))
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
            let widest = (root.available_width() - 400.).max(252.);
            let dock = if t.layout == Template::Bench {
                Panel::left("evidence-inspector")
            } else {
                Panel::right("dock")
            };
            // The plan sits on the right; the inspector takes its place while it is open.
            if t.layout == Template::Guild && e.set.plan_open && !e.set.dock_open && root.available_width() > 760. {
                Panel::right("plan")
                    .resizable(true)
                    .default_size(290.)
                    .size_range(230.0..=460.0)
                    .frame(Frame::new().fill(t.panel).inner_margin(Margin::symmetric(14, 12)))
                    .show(root, |ui| contain(ui, |ui| self.plan_panel(ui, e, si)));
            }
            let mut open = e.set.dock_open;
            let before = open;
            dock.resizable(true)
                .drag_to_open(false)
                .default_size(if t.layout == Template::Bench { 330. } else { 360. })
                .size_range(252.0..=widest)
                .frame(Frame::new().fill(t.panel).inner_margin(Margin::symmetric(12, 10)))
                .show_collapsible(root, &mut open, |ui| contain(ui, |ui| self.dock(ui, e, si)));
            if before != open {
                e.set.dock_open = open;
            }
            if !e.set.dock_open {
                self.browser.hide(e);
            }
        } else {
            self.browser.hide(e);
        }
        CentralPanel::default().frame(Frame::new().fill(t.bg)).show(root, |ui| {
            if let Some(start) = self.layout_changed {
                let ratio = (start.elapsed().as_secs_f32() / 0.19).min(1.);
                if t.anim && ratio < 1. {
                    ui.multiply_opacity(0.35 + 0.65 * (1. - (1. - ratio).powi(3)));
                    ctx.request_repaint();
                } else {
                    self.layout_changed = None;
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
                        ui.add_space(ui.available_height() * 0.3);
                        ui.vertical_centered(|ui| {
                            ui.label(RichText::new("Your AI agents, one workspace").font(t.b(9.0)));
                            ui.label(txt("Pick a project folder to start your first chat", &t, 0.0, t.muted));
                            ui.add_space(12.0);
                            if primary(ui, &t, "New chat").clicked() {
                                self.new_open = true;
                            }
                        });
                    }
                },
            }
        });
    }
}
