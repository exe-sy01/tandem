//! Usage and limits.
use super::theme::Theme;
use super::widgets::*;
use crate::engine::Engine;
use crate::model::*;
use crate::util;
use egui::*;

pub fn show(ui: &mut Ui, t: &Theme, e: &mut Engine) {
    ScrollArea::vertical().id_salt("usage").auto_shrink([false, false]).show(ui, |ui| {
        let w = ui.available_width().min(1000.0);
        let pad = ((ui.available_width() - w) / 2.0).max(24.0);
        Frame::new().inner_margin(Margin { left: pad as i8, right: pad.min(100.0) as i8, top: 20, bottom: 24 }).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Usage and limits").font(t.b(6.0)));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if plain(ui, t, "Refresh").clicked() {
                        e.refresh_usage();
                    }
                });
            });
            ui.add_space(10.0);
            let gap = 14.0;
            let half = (ui.available_width() - gap) / 2.0;
            let team = e.team();
            for (n, line) in team.chunks(2).enumerate() {
                if n > 0 {
                    ui.add_space(gap);
                }
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = gap;
                    for a in line {
                        ui.vertical(|ui| {
                            ui.set_width(half);
                            limits(ui, t, e, *a, half);
                        });
                    }
                });
            }
            ui.add_space(18.0);
            let days = e.store.daily(14);
            section(ui, t, "Tokens through Tandem, last 14 days");
            let today = chrono::Local::now().date_naive();
            let bars: Vec<Bar> = days
                .iter()
                .enumerate()
                .map(|(i, d)| Bar { label: (today - chrono::Duration::days(13 - i as i64)).format("%d %b").to_string(), parts: d.to_vec() })
                .collect();
            let series: Vec<(&str, Color32)> = Agent::ALL.into_iter().map(|a| (a.name(), t.agent(a))).collect();
            chart(ui, t, "tandem", &bars, &series, "Nothing sent yet. Counts include cached input.");
            if !e.daily.is_empty() {
                ui.add_space(18.0);
                section(ui, t, "ChatGPT tokens across all Codex apps, last 30 days");
                let get = |d: &str| e.daily.iter().find(|x| x.0 == d).map_or(0, |x| x.1);
                let bars: Vec<Bar> = (0..30)
                    .map(|i| {
                        let d = today - chrono::Duration::days(29 - i);
                        Bar { label: d.format("%d %b").to_string(), parts: vec![get(&d.format("%Y-%m-%d").to_string())] }
                    })
                    .collect();
                chart(ui, t, "codex", &bars, &[("ChatGPT", t.codex)], "No Codex activity in this period");
            }
            ui.add_space(18.0);
            section(ui, t, "Context in open chats");
            let mut any = false;
            for s in &e.sessions {
                for a in Agent::ALL {
                    let (u, m) = s.run[a.i()].ctx;
                    if m == 0 {
                        continue;
                    }
                    any = true;
                    ui.horizontal(|ui| {
                        bar(ui, t, u as f32 / m as f32, t.agent(a), 140.0, 6.0);
                        ui.label(txt(format!("{} of {}", util::tokens(u), util::tokens(m)), t, -1.5, t.muted));
                        ui.add(Label::new(txt(format!("{} · {}", a.name(), s.title), t, -1.0, t.text)).truncate());
                    });
                }
            }
            if !any {
                ui.label(txt("Shown once an agent has replied in this run of Tandem", t, -1.0, t.muted));
            }
        });
    });
}

fn limits(ui: &mut Ui, t: &Theme, e: &Engine, a: Agent, w: f32) {
    Frame::new().fill(t.raised).corner_radius(t.r()).inner_margin(Margin::symmetric(16, 14)).show(ui, |ui| {
        ui.set_width(w - 32.0);
        ui.set_min_height(150.0);
        let acc = &e.account[a.i()];
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(10.0, 18.0), Sense::hover());
            ui.painter().circle_filled(r.center(), 4.5, t.agent(a));
            ui.label(strong(a.name(), t, 1.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let plan = if acc.plan.is_empty() { "Connecting".to_string() } else { plan_name(&acc.plan) };
                ui.label(txt(plan, t, -1.0, t.muted));
            });
        });
        if !acc.error.is_empty() {
            ui.add(Label::new(txt(&acc.error, t, -1.0, t.bad)).wrap());
            return;
        }
        let l = &e.limits[a.i()];
        if l.is_empty() {
            ui.add_space(8.0);
            let w = if a.api().is_some() { "API usage is billed by this provider. Token totals appear below when returned by the model." } else if a.connection() { "This CLI manages its own account limits." } else if a == Agent::Cursor && acc.signed_in {
                "Cursor doesn't share its limits or token counts with other apps. See them on cursor.com."
            } else if a == Agent::Grok && acc.signed_in {
                "Grok hasn't reported its limits"
            } else {
                "Waiting for limits"
            };
            ui.add(Label::new(txt(w, t, -1.0, t.muted)).wrap());
        }
        for x in l {
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(txt(&x.label, t, -1.0, t.text));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if x.used >= 75.0 {
                        ui.label(txt(ic::WARNING, t, 0.0, if x.used >= 90.0 { t.bad } else { t.warn }));
                    }
                    ui.label(strong(format!("{:.0}% used", x.used), t, -1.0));
                });
            });
            let full = ui.available_width();
            bar(ui, t, x.used / 100.0, t.agent(a), full, 8.0);
            if x.resets > 0 {
                let when = chrono::DateTime::from_timestamp(x.resets, 0).map(|d| d.with_timezone(&chrono::Local).format("%a %H:%M").to_string()).unwrap_or_default();
                ui.label(txt(format!("Resets in {} ({when})", util::until(x.resets)), t, -2.0, t.muted));
            }
        }
    });
}

pub fn plan_name(p: &str) -> String {
    let p = p.replace('_', " ");
    let mut c = p.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

struct Bar {
    label: String,
    parts: Vec<u64>,
}

fn nice_max(v: u64) -> u64 {
    let mut m = 1u64;
    while m * 10 <= v {
        m *= 10;
    }
    for k in [1, 2, 5, 10] {
        if m * k >= v {
            return m * k;
        }
    }
    v
}

fn chart(ui: &mut Ui, t: &Theme, id: &str, bars: &[Bar], series: &[(&str, Color32)], none: &str) {
    let max = bars.iter().map(|b| b.parts.iter().sum::<u64>()).max().unwrap_or(0);
    if max == 0 {
        ui.label(txt(none, t, -1.0, t.muted));
        return;
    }
    if series.len() > 1 {
        ui.horizontal(|ui| {
            // Those with nothing to show keep their place and colour, but need no key.
            for (n, c) in series.iter().enumerate().filter(|(k, _)| bars.iter().any(|b| b.parts[*k] > 0)).map(|x| x.1) {
                let (r, _) = ui.allocate_exact_size(vec2(10.0, 14.0), Sense::hover());
                ui.painter().rect_filled(Rect::from_center_size(r.center(), Vec2::splat(9.0)), 2.0, *c);
                ui.label(txt(*n, t, -1.5, t.muted));
                ui.add_space(6.0);
            }
        });
    }
    let top = nice_max(max);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 180.0), Sense::hover());
    let plot = Rect::from_min_max(rect.min + vec2(44.0, 6.0), rect.max - vec2(4.0, 22.0));
    let p = ui.painter();
    for k in 0..=2 {
        let y = egui::lerp(plot.bottom()..=plot.top(), k as f32 / 2.0);
        p.hline(plot.x_range(), y, Stroke::new(1.0, t.line));
        p.text(pos2(plot.left() - 6.0, y), Align2::RIGHT_CENTER, util::tokens(top * k / 2), t.f(-3.0), t.muted);
    }
    let step = plot.width() / bars.len() as f32;
    let bw = (step * 0.62).min(28.0);
    let every = (bars.len() as f32 / (plot.width() / 64.0)).ceil().max(1.0) as usize;
    for (i, b) in bars.iter().enumerate() {
        let cx = plot.left() + step * (i as f32 + 0.5);
        let hit = Rect::from_min_max(pos2(cx - step / 2.0, plot.top()), pos2(cx + step / 2.0, plot.bottom()));
        let resp = ui.interact(hit, ui.scope_id().with((id, i)), Sense::hover());
        if resp.hovered() {
            ui.painter().rect_filled(hit, 3.0, t.raised);
        }
        let mut y = plot.bottom();
        let last = b.parts.iter().rposition(|v| *v > 0);
        for (k, v) in b.parts.iter().enumerate() {
            if *v == 0 {
                continue;
            }
            let h = (*v as f32 / top as f32 * plot.height()).max(2.0);
            let r = Rect::from_min_max(pos2(cx - bw / 2.0, y - h), pos2(cx + bw / 2.0, y));
            // Only the data end is rounded; it stays square on the baseline.
            let cr = if last == Some(k) { CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 } } else { CornerRadius::ZERO };
            ui.painter().rect_filled(r, cr, series[k].1);
            y -= h + 2.0;
        }
        if i % every == 0 {
            ui.painter().text(pos2(cx, plot.bottom() + 12.0), Align2::CENTER_CENTER, &b.label, t.f(-3.0), t.muted);
        }
        resp.on_hover_ui_at_pointer(|ui| {
            ui.label(strong(&b.label, t, -1.0));
            for (k, v) in b.parts.iter().enumerate().filter(|x| *x.1 > 0) {
                ui.label(txt(format!("{}: {}", series[k].0, util::tokens(*v)), t, -1.0, t.text));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::nice_max;
    #[test]
    fn axis_tops() {
        assert_eq!(nice_max(1), 1);
        assert_eq!(nice_max(17), 20);
        assert_eq!(nice_max(131_456_271), 200_000_000);
        assert_eq!(nice_max(999), 1000);
    }
}
