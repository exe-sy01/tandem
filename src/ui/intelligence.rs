use super::*;
use crate::graph::{self, Map};

#[derive(Default)]
pub(super) struct Explorer {
    query: String,
    selected: Option<usize>,
    revision: std::sync::Weak<Map>,
    history: Vec<usize>,
    impact: bool,
    pub file: Option<String>,
}

impl Explorer {
    /// A keyboard-navigable, one-hop view. The list below covers narrow windows
    /// and lets users follow links beyond the preview.
    fn diagram(&mut self, ui: &mut Ui, t: &Theme, map: &Map, i: usize) {
        if ui.available_width() < 400. {
            return;
        }
        let sides =
            [true, false].map(|incoming| map.neighbours(i, incoming).take(3).collect::<Vec<_>>());
        let rows = sides[0].len().max(sides[1].len());
        if rows == 0 {
            return;
        }
        let pitch = (t.size + 24.).max(40.);
        let (area, _) = ui.allocate_exact_size(
            vec2(ui.available_width(), pitch * rows as f32 + 8.),
            Sense::hover(),
        );
        let w = (area.width() - 72.) / 3.;
        let dims = vec2(w, pitch - 8.);
        let center = Rect::from_center_size(area.center(), dims);
        ui.place(
            center,
            Button::new(strong(&map.nodes[i].0, t, 0.))
                .fill(t.raised)
                .stroke(Stroke::new(1., t.accent))
                .truncate()
                .min_size(dims),
        )
        .on_hover_text(map.describe(i));
        for (side, items) in sides.iter().enumerate() {
            let incoming = side == 0;
            for (row, (j, edge)) in items.iter().enumerate() {
                let x = if incoming {
                    area.left() + w / 2.
                } else {
                    area.right() - w / 2.
                };
                let y = area.center().y + (row as f32 - (items.len() - 1) as f32 / 2.) * pitch;
                let rect = Rect::from_center_size(pos2(x, y), dims);
                let (a, b) = if incoming {
                    (rect.right_center(), center.left_center())
                } else {
                    (center.right_center(), rect.left_center())
                };
                let ink = if edge.3 { t.warn } else { t.muted };
                ui.painter().arrow(a, b - a, Stroke::new(1.25, ink));
                let kind = if edge.3 { "inferred" } else { "extracted" };
                let title = if edge.3 {
                    format!("≈ {}", map.nodes[*j].0)
                } else {
                    map.nodes[*j].0.clone()
                };
                if ui
                    .place(
                        rect,
                        Button::new(txt(title, t, -1., t.text))
                            .fill(t.panel)
                            .stroke(Stroke::new(1., t.line))
                            .truncate()
                            .min_size(dims),
                    )
                    .on_hover_text(format!("{} · {} ({kind})", map.describe(*j), edge.2))
                    .clicked()
                {
                    self.history.push(i);
                    self.selected = Some(*j);
                }
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui, t: &Theme, e: &mut Engine, i: usize) -> bool {
        let cwd = e.sessions[i].cwd.clone();
        ui.label(strong("Project Intelligence", t, 2.));
        if e.sessions[i].cfg.talk || util::is_talk_dir(&cwd) || util::design_preview() {
            ui.label("Open a project chat to map its code.");
            return false;
        }
        ui.label(txt(&cwd, t, -1., t.muted));
        let setup = e.graphs.status("");
        let busy = e.graphs.status(&cwd);
        let indexing = e.indexing.contains_key(&crate::snap::folder_key(&cwd));
        for phase in [setup.as_ref(), busy.as_ref()].into_iter().flatten() {
            ui.horizontal_wrapped(|ui| {
                ui.spinner();
                ui.label(phase);
            });
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(250));
        }
        if indexing {
            ui.label("Updating project paths…");
        }
        for key in ["", cwd.as_str()] {
            if let Some(msg) = e.graphs.errors.get(key) {
                ui.label(txt(msg, t, 0., t.bad));
            }
        }
        if !graph::ready() {
            ui.label("Graphify maps functions, files and dependencies locally. No model calls. Setup downloads the parsers and a private Python runtime if needed. Requires Python 3 or uv.");
            if setup.is_none() && primary(ui, t, "Install Graphify").clicked() {
                e.graphs.install();
            }
            if setup.is_some() && plain(ui, t, "Cancel setup").clicked() {
                e.graphs.stop("");
            }
            if !e.set.graph_limits.contains_key(&cwd) && graph::size(&cwd) == 0 {
                return false;
            }
        }
        let enabled = e.set.graph_limits.get(&cwd).copied();
        let mut on = enabled.is_some();
        if ui
            .add_enabled(
                graph::ready() || on,
                Checkbox::new(&mut on, "Map this project and refresh when files change"),
            )
            .changed()
        {
            if on {
                e.set.graph_limits.insert(cwd.clone(), 128);
                if !indexing {
                    e.index_folder(i, cwd.clone());
                }
            } else {
                e.set.graph_limits.remove(&cwd);
                e.graphs.stop(&cwd);
            }
            e.set.save();
        }
        let mut changed = false;
        let bytes = graph::size(&cwd);
        if on {
            let s = &mut e.sessions[i];
            changed = ui
                .checkbox(
                    &mut s.cfg.graph_context,
                    "Share relevant relationships with agents in this chat",
                )
                .changed();
            ui.label(txt(if s.cfg.separate{"Sharing is paused in separate copies."}else{"Sharing includes symbol names, paths and line numbers. Cloud providers can receive these. Text-only API connections are excluded."},t,-1.,t.muted));
        }
        let mut cap = enabled.unwrap_or(128);
        ui.horizontal_wrapped(|ui|{
            ui.label(format!("Map · {:.1} KiB",bytes as f64/1024.));
            if on{
                ui.label("Limit");
                ComboBox::from_id_salt("map-limit").selected_text(format!("{} MiB",cap)).show_choices(ui,|ui|{
                    for n in [1,8,32,64,128]{ui.selectable_value(&mut cap,n,format!("{n} MiB"));}
                });
                if Some(cap)!=enabled && enabled.is_some() && let Some(mb)=e.set.graph_limits.get_mut(&cwd){
                    *mb=cap;e.set.save();
                    e.graphs.refresh(&cwd,cap,false);
                }
                if !indexing && busy.is_none(){
                    if plain(ui,t,"Refresh").clicked(){e.index_folder(i,cwd.clone());}
                    if bytes>0 && plain(ui,t,"Rebuild").on_hover_text("Parse all indexed files again").clicked(){e.graphs.refresh(&cwd,cap,true);}
                }
            }
            if bytes>0 && plain(ui,t,"Clear map").on_hover_text("Turn off mapping and delete this project’s cached graph. Source files stay in place.").clicked(){
                e.set.graph_limits.remove(&cwd);e.set.save();e.graphs.clear(&cwd);
                e.sessions[i].cfg.graph_context=false;changed=true;
            }
        });
        let Some(map) = e.graphs.maps.get(&cwd) else {
            if on && busy.is_none() && !indexing {
                ui.label("Refresh to build the map. Project indexing requires Git.");
            }
            return changed;
        };
        if !self
            .revision
            .upgrade()
            .is_some_and(|m| Arc::ptr_eq(&m, map))
        {
            self.selected = None;
            self.history.clear();
            self.revision = Arc::downgrade(map);
        }
        ui.separator();
        ui.label(txt(
            format!(
                "{} files · {} nodes · {} connections · {} files parsed last refresh",
                map.files,
                map.nodes.len(),
                map.edges.len(),
                map.parsed
            ),
            t,
            -1.,
            t.muted,
        ));
        if map.nodes.is_empty() {
            ui.label("No supported indexed code found.");
            return changed;
        }
        if ui
            .add(
                TextEdit::singleline(&mut self.query)
                    .hint_text("Find a function, file or topic")
                    .desired_width(f32::INFINITY)
                    .char_limit(160),
            )
            .changed()
        {
            self.selected = None;
            self.history.clear();
        }
        let hits = if self.query.trim().is_empty() {
            (0..map.nodes.len().min(5)).collect()
        } else {
            map.search(&self.query, 8)
        };
        ui.horizontal_wrapped(|ui| {
            for &j in &hits {
                if ui
                    .selectable_label(self.selected == Some(j), &map.nodes[j].0)
                    .on_hover_text(map.describe(j))
                    .clicked()
                {
                    self.selected = Some(j);
                    self.history.clear();
                }
            }
        });
        let Some(i) = self.selected.or_else(|| hits.first().copied()) else {
            ui.label("No matching symbols. Try a single word or a full function name.");
            return changed;
        };
        ui.horizontal_wrapped(|ui| {
            if !self.history.is_empty() && plain(ui, t, "Back").clicked() {
                self.selected = self.history.pop();
            }
            ui.label(strong(&map.nodes[i].0, t, 1.));
            let node = &map.nodes[i];
            if ui
                .link(format!("{}:{}", node.1, node.2))
                .on_hover_text("Open in Tandem")
                .clicked()
                && crate::api_files::resolve(std::path::Path::new(&cwd), &node.1, false).is_ok()
            {
                self.file = Some(node.1.clone());
            }
        });
        self.diagram(ui, t, map, i);
        ui.horizontal_wrapped(|ui| {
            ui.selectable_value(&mut self.impact, false, "Dependencies");
            ui.selectable_value(&mut self.impact, true, "Impact");
        });
        let relations: Vec<_> = map.neighbours(i, self.impact).collect();
        ui.label(txt(
            if self.impact {
                format!(
                    "{} incoming links · Check these callers and dependants before editing.",
                    relations.len()
                )
            } else {
                format!(
                    "{} outgoing links · Select a connection to follow it.",
                    relations.len()
                )
            },
            t,
            -1.,
            t.muted,
        ));
        if relations.is_empty() {
            ui.label("No links in this direction. Dynamic calls can be missed.");
        }
        for (row, (j, edge)) in relations.iter().take(40).enumerate() {
            let node = &map.nodes[*j];
            let col = if edge.3 { t.warn } else { t.accent };
            ui.push_id(row, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(28., 32.), Sense::hover());
                    let start = rect.left_center() + vec2(4., 0.);
                    let end = rect.right_center() - vec2(4., 0.);
                    let stroke = Stroke::new(1.5, col);
                    ui.painter().line_segment(
                        [
                            pos2(start.x, rect.top() - 4.),
                            pos2(
                                start.x,
                                if row + 1 == relations.len().min(40) {
                                    start.y
                                } else {
                                    rect.bottom() + 4.
                                },
                            ),
                        ],
                        Stroke::new(1., t.line),
                    );
                    ui.painter().circle_filled(start, 3., col);
                    if self.impact {
                        ui.painter().arrow(end, start - end, stroke);
                    } else {
                        ui.painter().arrow(start, end - start, stroke);
                    }
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.;
                        let kind = if edge.3 {
                            format!("{} · inferred", edge.2)
                        } else {
                            edge.2.clone()
                        };
                        if ui.link(format!("{}   ·   {kind}", node.0)).clicked() {
                            self.history.push(i);
                            self.selected = Some(*j);
                        }
                        ui.label(txt(format!("{}:{}", node.1, node.2), t, -1., t.muted));
                    });
                });
            });
        }
        if relations.len() > 40 {
            ui.label("Showing the first 40 relationships.");
        }
        changed
    }
}
