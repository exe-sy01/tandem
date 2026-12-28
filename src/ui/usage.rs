//! Usage and limits.
use super::theme::{self, Theme, mix};
use super::widgets::*;
use crate::engine::Engine;
use crate::model::*;
use crate::util;
use egui::*;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Hovering a chart and animating the workspace should not rescan the usage table.
/// An explicit refresh always gets a fresh snapshot, even within this short window.
fn history(ui: &Ui, e: &Engine, refresh: bool) -> Arc<Vec<[u64; N]>> {
    let id = ui.scope_id().with("usage-days");
    if !refresh && let Some((at, days)) = ui.data(|d| d.get_temp::<(Instant, Arc<Vec<[u64; N]>>)>(id))
        && at.elapsed() < Duration::from_secs(2)
    {
        return days;
    }
    let days = Arc::new(if util::design_preview() {
        // Preview data never touches the database or a live connection.
        [(4, 3), (2, 5), (11, 2), (8, 7), (5, 4), (2, 0), (0, 1),
         (6, 4), (3, 9), (9, 8), (6, 2), (7, 6), (1, 3), (8, 3)]
            .into_iter().map(|(claude, codex)| {
                let mut row = [0; N];
                row[Agent::Claude.i()] = claude * 10_000;
                row[Agent::Codex.i()] = codex * 10_000;
                row
            }).collect()
    } else {
        e.store.daily(14)
    });
    ui.data_mut(|d| d.insert_temp(id, (Instant::now(), days.clone())));
    days
}

pub fn show(ui: &mut Ui, t: &Theme, e: &mut Engine) {
    ScrollArea::vertical().id_salt("usage").auto_shrink([false, false]).show(ui, |ui| {
        let pad = theme::page_margin(ui.available_width()) as f32;
        let width = (ui.available_width() - pad * 2.0).clamp(160.0, 1000.0);
        let left = (ui.available_width() - width) * 0.5;
        ui.horizontal_top(|ui| {
            ui.add_space(left);
            ui.vertical(|ui| {
                ui.set_width(width);
                ui.add_space(24.0);
                dashboard(ui, t, e);
                ui.add_space(24.0);
            });
        });
    });
}

fn api_panel(ui: &mut Ui, t: &Theme, e: &mut Engine, team: &[Agent]) {
    use crate::billing::{Credits,Usage};
    let preview = util::design_preview();
    let mut totals = e.api_totals;
    if preview {
        totals[Agent::Anthropic.i()] = Usage { input:42000,read:326000,write:58000,output:23000,requests:32,
            nano_usd:786300000,saved:836700000,compared:32,..Default::default() };
        totals[Agent::OpenAI.i()] = Usage { input:12000,read:48000,output:12000,requests:8,
            nano_usd:222000000,saved:108000000,compared:8,..Default::default() };
    }
    let mut all = Usage::default();
    for u in totals { all.add(u); }
    let claude = totals[Agent::Anthropic.i()].requests > 0 || e.set.anthropic_credits.is_some() || team.contains(&Agent::Anthropic);
    if all.requests == 0 && !claude && !team.iter().any(|a| a.api().is_some()) { return; }
    section(ui,t,"API costs · USD");
    card(ui,t,|ui| {
        ui.set_width(ui.available_width());
        if all.requests > 0 {
            ui.horizontal_wrapped(|ui| {
                ui.label(strong(format!("Spend  {}",all.cost()),t,3.));
                let color = if all.saved < 0 {t.warn} else if all.saved > 0 {t.good} else {t.muted};
                ui.label(txt(all.savings(),t,1.,color));
            });
            ui.add(Label::new(txt(format!("Since tracking began · {} of {} requests compared with uncached pricing, including write premiums. ~ marks estimated spend.",all.compared,all.requests),t,-1.,t.muted)).wrap());
            if all.unpriced > 0 {
                ui.label(txt(format!("{} requests excluded from spend due to missing pricing or usage.",all.unpriced),t,-1.,t.warn));
            }
            for p in crate::api::PROVIDERS {
                let u = totals[p.agent.i()];
                if u.requests==0 {continue;}
                ui.separator();
                ui.horizontal_wrapped(|ui| {
                    ui.label(strong(p.name,t,0.));
                    ui.label(txt(u.cost(),t,0.,t.text));
                    ui.label(txt(u.savings(),t,-1.,if u.saved < 0 { t.warn } else { t.muted }));
                });
                ui.add(Label::new(txt(u.detail(),t,-1.,t.muted)).wrap())
                    .on_hover_text(format!("{} provider-reported charges · {} estimates · {} unpriced", u.reported,u.requests-u.reported-u.unpriced,u.unpriced));
            }
        } else { ui.label(txt("API costs will appear after the first request.",t,0.,t.muted)); }
        if !claude { return; }
        let u = totals[Agent::Anthropic.i()];
        ui.separator();
        ui.label(strong("Anthropic credits",t,0.));
        let credits = if preview { Some(Credits {usd:20.,at_cost:0,unknown:0}) } else { e.set.anthropic_credits };
        let label = match credits.map(|c| c.remaining(u)) {
            Some(Some(d)) => format!("Estimated credits left  ${d:.2}"),
            Some(None) => "Credits unknown · update your balance".into(),
            None => "Set a balance to estimate remaining credits".into(),
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(strong(label,t,0.));
            ui.hyperlink_to("Claude Billing", "https://platform.claude.com/spending/billing");
            ui.hyperlink_to("Pricing", "https://platform.claude.com/docs/en/about-claude/pricing");
        });
        ui.add(Label::new(txt("Local estimate only. Enter your current USD balance again after other spending, top-ups, credit expiry or switching accounts.",t,-1.,t.muted)).wrap());
        if preview { return; }
        let id = ui.scope_id().with("anthropic-balance");
        let mut draft = ui.data(|d| d.get_temp::<String>(id)).unwrap_or_default();
        ui.horizontal_wrapped(|ui| {
            ui.add(TextEdit::singleline(&mut draft).align(egui::Align2::LEFT_CENTER).desired_width(132.).hint_text("Balance in USD"));
            let amount = draft.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v >= 0.);
            if ui.add_enabled_ui(amount.is_some(),|ui| plain(ui,t,"Set balance")).inner.clicked()
                && let Some(usd) = amount {
                e.set.anthropic_credits = Some(Credits { usd, at_cost:u.nano_usd,unknown:u.unpriced });
                e.set.save();
                draft.clear();
            }
            if credits.is_some() && plain(ui,t,"Clear").clicked() { e.set.anthropic_credits = None; e.set.save(); draft.clear(); }
        });
        ui.data_mut(|d| d.insert_temp(id,draft));
    });
}

fn dashboard(ui: &mut Ui, t: &Theme, e: &mut Engine) {
    let mut refresh = false;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Usage and limits").font(t.b(9.0)));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if util::design_preview() {
                ui.label(txt("Sample data", t, -1.0, t.accent));
            } else if plain(ui, t, &format!("{}  Refresh", ic::ARROW_CLOCKWISE)).clicked() {
                refresh = true;
                e.refresh_usage();
            }
        });
    });
    ui.add_space(12.0);
    let days = history(ui, e, refresh);
    let today = chrono::Local::now().date_naive();
    let bars: Vec<Bar> = days
        .iter()
        .enumerate()
        .map(|(i, d)| Bar { label: (today - chrono::Duration::days(13 - i as i64)).format("%d %b").to_string(), parts: d.to_vec() })
        .collect();
    let series: Vec<(&str, Color32)> = Agent::ALL.into_iter().map(|a| (a.name(), t.agent(a))).collect();
    chart(ui, t, "Tandem", &bars, &series, "Send a message to start tracking tokens, including cached input.");
    let team = e.team();
    api_panel(ui,t,e,&team);
    section(ui, t, "Account limits");
    let gap = 12.0;
    if team.is_empty() {
        ui.label(txt("Connect an agent in Settings to see its limits.", t, -1.0, t.muted));
    }
    let cols = if team.len() > 1 && ui.available_width() >= (t.size * 42.0).max(theme::EXPANDED) { 2 } else { 1 };
    let w = (ui.available_width() + gap) / cols as f32 - gap;
    for (n, line) in team.chunks(cols).enumerate() {
        if n > 0 {
            ui.add_space(4.0);
        }
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            for a in line {
                ui.vertical(|ui| {
                    ui.set_width(w);
                    limits(ui, t, e, *a, w);
                });
            }
        });
    }
    if !e.daily.is_empty() {
        ui.add_space(16.0);
        let get = |d: &str| e.daily.iter().find(|x| x.0 == d).map_or(0, |x| x.1);
        let bars: Vec<Bar> = (0..30)
            .map(|i| {
                let d = today - chrono::Duration::days(29 - i);
                Bar { label: d.format("%d %b").to_string(), parts: vec![get(&d.format("%Y-%m-%d").to_string())] }
            })
            .collect();
        chart(ui, t, "ChatGPT across all Codex apps", &bars, &[("ChatGPT", t.codex)], "No Codex activity in this period.");
    }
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
                let width = (ui.available_width() * 0.2).min(140.0);
                bar(ui, t, u as f32 / m as f32, t.agent(a), width, 6.0);
                ui.label(txt(format!("{} of {}", util::tokens(u), util::tokens(m)), t, -1.5, t.muted));
                ui.add(Label::new(txt(format!("{} · {}", a.name(), s.title), t, -1.0, t.text)).truncate()).on_hover_text(&s.title);
            });
        }
    }
    if !any {
        ui.label(txt("Context usage appears after an agent replies in this session.", t, -1.0, t.muted));
    }
}

fn limits(ui: &mut Ui, t: &Theme, e: &Engine, a: Agent, w: f32) {
    Frame::new().fill(t.raised).corner_radius(t.r()).inner_margin(Margin::symmetric(16, 12)).show(ui, |ui| {
        ui.set_width(w - 32.0);
        let sample;
        let l = if util::design_preview() && matches!(a, Agent::Claude | Agent::Codex) {
            let (session, week) = if a == Agent::Claude { (46., 28.) } else { (68., 45.) };
            sample = [
                LimitWindow { label: "Session".into(), used: session, resets: 0 },
                LimitWindow { label: "Weekly".into(), used: week, resets: 0 },
            ];
            sample.as_slice()
        } else {
            e.limits[a.i()].as_slice()
        };
        ui.set_min_height(if l.is_empty() { 62.0 } else { 130.0 });
        let acc = &e.account[a.i()];
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(19.0, 19.0), Sense::hover());
            super::marks::paint(ui, a, r.center(), 18., t.agent(a));
            ui.label(strong(a.name(), t, 1.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let plan = if util::design_preview() { "Preview".to_owned() } else if a.api().is_some() { "API".to_owned() } else { plan_name(&acc.plan) };
                ui.add(Label::new(txt(plan, t, -1.0, t.muted)).truncate());
            });
        });
        if !acc.error.is_empty() {
            ui.add(Label::new(txt(&acc.error, t, -1.0, t.bad)).wrap());
            return;
        }
        if l.is_empty() {
            let w = if util::design_preview() { "Connect an account in your workspace to see its limits." } else if a.api().is_some() { "The provider bills API usage. Totals include tokens reported by the model." } else if a.connection() { "This CLI manages its own account limits." } else if a == Agent::Cursor && acc.signed_in {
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
    while m <= v / 10 {
        m *= 10;
    }
    for k in [1, 2, 5, 10] {
        if m.saturating_mul(k) >= v {
            return m.saturating_mul(k);
        }
    }
    v
}

fn chart(ui: &mut Ui, t: &Theme, source: &str, bars: &[Bar], series: &[(&str, Color32)], none: &str) {
    Frame::new().fill(t.raised).corner_radius(t.r()).inner_margin(Margin::symmetric(16, 16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        let total = bars.iter().flat_map(|b| &b.parts).sum::<u64>();
        ui.horizontal_wrapped(|ui| {
            ui.label(strong(format!("{} tokens", util::tokens(total)), t, 6.0));
            ui.label(txt(format!("{source}  ·  Last {} days", bars.len()), t, -0.5, t.muted));
        });
        ui.add_space(4.0);
        plot(ui, t, source, bars, series, none);
    });
}

fn plot(ui: &mut Ui, t: &Theme, id: &str, bars: &[Bar], series: &[(&str, Color32)], none: &str) {
    let max = bars.iter().map(|b| b.parts.iter().sum::<u64>()).max().unwrap_or(0);
    if max == 0 {
        ui.label(txt(none, t, -1.0, t.muted));
        return;
    }
    if series.len() > 1 {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            for (k, (name, color)) in series.iter().enumerate() {
                let total = bars.iter().map(|b| b.parts[k]).sum::<u64>();
                if total > 0 {
                    ui.label(txt(format!("●  {name}  {}", util::tokens(total)), t, -1.0, *color))
                        .on_hover_text(format!("{total} tokens including cached input"));
                }
            }
        });
    }
    let top = nice_max(max);
    ui.add_space(4.0);
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 174.0), Sense::hover());
    let plot = Rect::from_min_max(rect.min + vec2(3.4 * t.size, 8.0), rect.max - vec2(8.0, t.size + 12.0));
    let p = ui.painter();
    for (k, value) in [0, top / 2, top].into_iter().enumerate() {
        if k == 1 && value == 0 { continue; }
        let y = egui::lerp(plot.bottom()..=plot.top(), k as f32 / 2.0);
        p.hline(plot.x_range(), y, Stroke::new(1.0, t.line));
        p.text(pos2(plot.left() - 8.0, y), Align2::RIGHT_CENTER, util::tokens(value), t.f(-2.0), t.muted);
    }
    let step = plot.width() / bars.len() as f32;
    let bw = (step * 0.58).min(34.0);
    let every = ((t.size * 4.0) / step).ceil().max(1.0) as usize;
    for (i, b) in bars.iter().enumerate() {
        let cx = plot.left() + step * (i as f32 + 0.5);
        let hit = Rect::from_min_max(pos2(cx - step / 2.0, plot.top()), pos2(cx + step / 2.0, plot.bottom()));
        let resp = ui.interact(hit, ui.scope_id().with((id, i)), Sense::hover());
        let h = anim(ui, t, resp.id, resp.hovered());
        if h > 0.0 { ui.painter().rect_filled(hit, 5.0, t.hover().gamma_multiply(h)); }
        let grown = super::motion::enter(ui, t, ui.scope_id().with((id, i, "grow")), i.min(20));
        let mut y = plot.bottom();
        let last = b.parts.iter().rposition(|v| *v > 0);
        for (k, v) in b.parts.iter().enumerate() {
            if *v == 0 {
                continue;
            }
            // Preserve the height of the day's total even when many agents contributed.
            let height = *v as f32 / top as f32 * plot.height() * grown;
            let r = Rect::from_min_max(pos2(cx - bw / 2.0, y - height), pos2(cx + bw / 2.0, y));
            // Only the data end is rounded; it stays square on the baseline.
            let cr = if last == Some(k) { CornerRadius { nw: 4, ne: 4, sw: 0, se: 0 } } else { CornerRadius::ZERO };
            ui.painter().rect_filled(r, cr, mix(series[k].1, t.text, 0.18 * h));
            y -= height;
        }
        if i % every == 0 {
            let x = cx.min(rect.right() - t.size * 1.5);
            ui.painter().text(pos2(x, plot.bottom() + 15.0), Align2::CENTER_CENTER, &b.label, t.f(-2.0), t.muted);
        }
        resp.on_hover_ui_at_pointer(|ui| {
            ui.label(strong(format!("{}  ·  {} tokens", b.label, util::tokens(b.parts.iter().sum())), t, -1.0));
            for (k, v) in b.parts.iter().enumerate().filter(|x| *x.1 > 0) {
                ui.label(txt(format!("{}  {}", series[k].0, util::tokens(*v)), t, -1.0, series[k].1));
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
        assert_eq!(nice_max(u64::MAX), u64::MAX);
    }
}
