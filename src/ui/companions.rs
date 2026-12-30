//! Original pixel companions for the native chat composer.
use super::theme::Theme;
use crate::{
    engine::{HandoffKind, Session},
    model::*,
};
use egui::*;
mod leisure;
use leisure::Flight;

// Each row starts at the left edge. a = coat, w = cream, k = shade, e = blinking eye.
#[rustfmt::skip]
fn sprite(a: Agent) -> (&'static str, u32, &'static str) {
    match a {
        Agent::Claude => ("Fox", 0xff904b, ".k.....k./.kk...kk./.awaaawa./.aaaaaaa./waeaaaeaw/.wwakaww./..wwwww..w/..aawaa.wa/..aawaaaa/..kk.kk"),
        Agent::Codex => ("Robot", 0x55deb9, "....a/....k/.wwwwwww/wkkkkkkkw/wkakkkakw/wkakkkakw/.wwwwwww/...kkk/awwaaawwa/a.wkkkw.a/..aa.aa"),
        Agent::Grok => ("Bat", 0xb297ff, "...a...a/k..aa.aa..k/ka.aaaaa.ak/kaaaeaeaaak/kaaaaaaaaak/kakaawaakak/k..awwwa..k/....aaa/...k...k"),
        Agent::Cursor => ("Bunny", 0xf69fc4, ".ww...ww/.waw.waw/.waw.waw/.wwwwwww/wwwwwwwww/wwewwweww/wawwkwwaw/.wwwwwww/..waaaw.ww/.wwaaawww/.ww...ww"),
        Agent::OpenCode => ("Frog", 0x93d85c, ".aaa...aaa/awewa.awewa/awewaaaewa/.aaaaaaaaa/.aaakkkaaa/..awwwwwa/.aawwwwwaa/aakwwwwwkaa/aaa.....aaa"),
        Agent::Copilot => ("Penguin", 0x688de3, "...aaaa/..aaaaaa/.aawwwwaa/.awewwewa/.awwkkwwa/aawwwwwwaa/aawwwwwwaa/a.wwwwww.a/..awwwwa/..kk..kk"),
        Agent::Antigravity => ("Rocket", 0x86ceff, "....a/...aaa/..wwwww/..wwwww/.wwkkkww/.wwkweww/.wwkkkww/.awwwwwa/aawwwwwaa/a.kkkkk.a/...awa/....a"),
        Agent::Kiro => ("Ghost", 0xd9afff, "...wwww/..wwwwww/.wwwwwwww/.wwkwwkww/.wwkwwkww/wwawwwwaww/wwwwkkwwww/.wwwwwwww/.wwwaawww/.wa.ww.aw"),
        Agent::Vibe => ("Bee", 0xffc546, "...k...k/....k.k/.ww.aaa.ww/wwwaaaaawww/.waaeaaaeaw/..aaaaaaa/..kkkkkkk/...aaaaa/....kkk/.....k"),
        Agent::Kimi => ("Cat", 0x97b5eb, "..a.....a/..aa...aa/..aaaaaaa/..aeaaaea/..aawkwaa/...awwwa..a/...aawaa..a/..aaawaaa.a/..aaawaaaaa/..ww..ww"),
        Agent::CustomAcp => ("Mushroom", 0xff6a68, "...aaaaa/..awwaaaa/.aawwaaawa/waaaaaaaww/waawwaaaaa/.kkkkkkkk/..wwwwww/..wewwew/..wwwwww/..aa..aa"),
        Agent::OpenCode2 => ("Turtle", 0x5fd59f, "..aaaa/.awawwa...aa/aaawaawa.aea/aaaaaaaaaaaa/kwwwwwwwwak/.aa....aa"),
        Agent::OpenAI => ("Astronaut", 0x52cde3, "..wwwww/.wwaaaww/wwkkkkkww/wakwkkwka/wakkkkkka/.wwwwwww/...aaa/awwwkwwwa/w.wawaw.w/..ww.ww/..kk.kk"),
        Agent::Anthropic => ("Owl", 0xefab6c, ".a.....a/.aa...aa/.aaaaaaa/awwwawwwa/awewawewa/.wwakaww/aaawwwaaa/aawawawaa/.aawwwaa/..k...k"),
        Agent::Gemini => ("Star", 0xfadc70, ".....a/....aaa/....awa/aaaaaaaaaaa/.aawaaawaa/..aeaaaea/..aaawaaa/..aaaaaaa/.aaa...aaa/.a.......a"),
        Agent::Xai => ("Shark", 0x76a9db, "....a/....aa/a..aaaaaa/aaaaaaaaaa/aaaaaaaaeaa/aaawwwwwwww/a..wwkwwkw/....aa"),
        Agent::DeepSeek => ("Whale", 0x599cff, "....a.a/.....w/....aaaaaa/a..aaaaaaaa/aa.aaaaaweaa/aaaaaaaaaaaa/..aawwwwwww/...wwwwwww"),
        Agent::Mistral => ("Cactus", 0x79d687, "....aaa/...aaaaa/.a.aeaea/.a.aaaaa.a/.aaaaaaa.a/...aaaaaaa/...aaaaa/..wwwwwww/...kkkkk/...awawa"),
        Agent::Groq => ("Snail", 0xf29b80, "........e.e/..aaaa..a.a/.akkkka.aaa/akaawkaaawa/akakkka.aaa/.aakaaaaaa/wwwwwwwwwww"),
        Agent::OpenRouter => ("Octopus", 0xef89c0, "...aaaa/..awaaaa/.aaaaaaaa/.aeaaaaea/.aaawwaaa/..aaaaaa/aaaaaaaaaa/a.aa..aa.a/w.aw..wa.w"),
        Agent::Together => ("Duck", 0xffd362, ".....aaa/....aaaaa/....aaaea/a...aaaaakk/aa..aaaaa/aaaaaaaaa/.awwwaaa/..aaaaa/...k.k"),
        Agent::Fireworks => ("Dragon", 0xff7551, "....w..w/.a..aaaaa/.aa.aaaea/.kaaaaaaaak/.kaaaawww/a.aaawa/aa.aaww/.aaaaww/..aa.aa"),
        Agent::GeminiCli => ("Jellyfish", 0x78dfff, "...aaaaa/..awwaaaa/.aaaaaaaaa/.aaeaaaeaa/.aawwwwwaa/wwwwwwwwwww/..a..w..a/.a...w...a/..a.w...a/....w"),
        Agent::JailbrokenAI => ("Pirate", 0xff7466, "..kkwwwkk/..kkkwkkk/.kkkkkkkkk/aaaaaaaaaaa/..wwkkkww/..wewkkww/..wwwwwww/...wkwkw/..aaaaaaa/..kk...kk"),
        Agent::CustomApi => ("Sprout", 0xa9df65, ".aaa...aaa/..aaa.aaa/....aaa/.....a/...wwwww/..wwwwwww/..wewwwew/..wwakaww/...wwwww/...aa.aa"),
        Agent::Local => ("Chip", 0x69d4bd, "..k.k.k/..aaaaa/kawwwwwak/.aewwwea/kawwkwwak/.aaaaaaa/kakakakak/..a...a/..k...k"),
        Agent::CustomApi2 => ("Dog", 0xdca173, "..aaaaaaa/.kaaawaaak/kkaaawaaakk/kkaeawaeakk/kkawwwwwakk/..wwkkkww/...wwaww/...aaaaa..a/...aawaaaa/...ww.ww"),
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Pose {
    Idle,
    Thinking,
    Writing,
    Reading,
    Editing,
    Terminal,
    Web,
    Waiting,
    Approval,
    Working,
}

fn tool(name: &str) -> Pose {
    let name = name.to_ascii_lowercase();
    let has = |keys: &[&str]| keys.iter().any(|key| name.contains(key));
    if name == "run" {
        Pose::Terminal
    } else if has(&["web", "browser", "fetch", "url"]) {
        Pose::Web
    } else if has(&["edit", "write", "patch", "replace"]) {
        Pose::Editing
    } else if has(&["read", "search", "grep", "glob", "list"]) {
        Pose::Reading
    } else if has(&["exec", "bash", "command", "shell", "terminal"]) {
        Pose::Terminal
    } else {
        Pose::Working
    }
}

// Keep only the item indices needed for active companion poses.
#[derive(Default)]
pub(super) struct Activity {
    revision: Option<(u64, usize)>,
    last: [Option<usize>; N],
    tools: Vec<(Agent, usize)>,
}

impl Activity {
    fn index(&mut self, s: &Session) {
        let key = Some((s.grouping_revision, s.items.len()));
        if self.revision == key { return; }
        self.revision = key;
        self.last.fill(None);
        self.tools.clear();
        for (n, it) in s.items.iter().enumerate().rev() {
            let Some(a) = it.author.agent() else { continue };
            self.last[a.i()].get_or_insert(n);
            if matches!(it.body, Body::Tool { state: ToolState::Running, .. }) {
                self.tools.push((a, n));
            }
        }
    }

    fn current_body<'a>(&self, s: &'a Session, a: Agent) -> Option<&'a Body> {
        let turn = s.run[a.i()].turn_no();
        self.tools.iter().filter(|(owner, _)| *owner == a).map(|&(_, i)| &s.items[i])
            .find(|it| it.turn == turn && matches!(it.body, Body::Tool { state: ToolState::Running, .. }))
            .or_else(|| self.last[a.i()].map(|i| &s.items[i]).filter(|it| {
                it.turn == turn && (it.live || matches!(it.body, Body::Tool { .. })
                    && (0..=1).contains(&(crate::util::now() - it.ts)))
            }))
            .map(|it| &it.body)
    }
}

fn pose(s: &Session, a: Agent, activity: &Activity) -> Pose {
    if s.approvals.iter().any(|p| p.agent == a) {
        return Pose::Approval;
    }
    if s.run[a.i()].asking.is_some() {
        return Pose::Waiting;
    }
    if !s.busy(a) {
        return Pose::Idle;
    }
    match activity.current_body(s, a) {
        Some(Body::Tool { name, .. }) => tool(name),
        Some(Body::Text { .. }) => Pose::Writing,
        _ => Pose::Thinking,
    }
}

#[derive(Clone, Copy)]
struct Timing {
    busy: bool,
    idle_since: f64,
    hello_until: f64,
    walker: leisure::Walker,
    lift: Option<leisure::Lift>,
    rest_until: f64,
}

fn visual_order(ctx: &Context, session: &str, team: &[Agent]) -> Option<Vec<Agent>> {
    ctx.data(|d| d.get_temp::<Vec<Agent>>(Id::unique(("pixel-order", session))))
        .filter(|order| order.len() == team.len() && team.iter().all(|a| order.contains(a)))
}

pub(super) fn show(ui: &mut Ui, t: &Theme, s: &Session, team: &[Agent], activity: &mut Activity) {
    if team.is_empty() {
        return;
    }
    if s.any_busy() {
        activity.index(s)
    }
    let order = visual_order(ui.ctx(), &s.id, team);
    let team = order.as_deref().unwrap_or(team);
    let mut flights = Vec::new();
    if t.anim {
        for &(when, from, to, kind) in s.handoffs.iter().rev() {
            let age = when.elapsed().as_secs_f32();
            if age >= 2.6 {
                break;
            }
            if let Some(f) = Flight::new(team, from, to, age, kind)
                && !flights
                    .iter()
                    .any(|other: &Flight| other.from == f.from && other.to == f.to)
            {
                flights.push(f);
                if flights.len() == 4 {
                    break;
                }
            }
        }
    }
    strip(ui, t, team, &s.id, &flights, |a| {
        (
            pose(s, a, activity),
            s.busy(a),
            s.run[a.i()].subs.len(),
            s.cfg.of(a).model.as_str(),
        )
    });
}

fn strip<'a>(
    ui: &mut Ui,
    t: &Theme,
    team: &[Agent],
    session: &str,
    flights: &[Flight],
    status: impl Fn(Agent) -> (Pose, bool, usize, &'a str),
) {
    let available = ui.available_width();
    let width = available.max(108. * team.len() as f32 + 16.);
    let step = (width - 16.) / team.len() as f32;
    let range = (step - 88.) / 2.;
    let now = ui.input(|i| i.time);
    let draw = |ui: &mut Ui| {
        let (row, _) = ui.allocate_exact_size(vec2(width, 50.), Sense::hover());
        let origin = row.min + vec2(8., 0.);
        let stage_id = ui.make_persistent_id(("playground", session, team));
        let mut stage = ui
            .data(|d| d.get_temp::<leisure::Playground>(stage_id))
            .unwrap_or_else(|| leisure::Playground::new(now));
        let mut players = Vec::with_capacity(team.len());
        let mut ready = Vec::with_capacity(team.len());
        for (i, &a) in team.iter().enumerate() {
            let id = ui.make_persistent_id(("pixel", session, a));
            let state = status(a);
            let (action, busy, _, _) = state;
            let mut timing = ui.data(|d| d.get_temp(id)).unwrap_or(Timing {
                busy,
                idle_since: now,
                hello_until: 0.,
                walker: Default::default(),
                lift: None,
                rest_until: 0.,
            });
            if timing
                .lift
                .is_some_and(|l| l.done(now) || (!t.anim && l.released.is_some()))
            {
                timing.lift = None;
            }
            let delivering = flights.iter().any(|f| f.from == i || f.to == i);
            if (timing.busy && !busy) || delivering {
                timing.idle_since = now;
            }
            timing.busy = busy;
            let home = step * (i as f32 + 0.5);
            let visible = ui
                .clip_rect()
                .contains(pos2(origin.x + home, row.center().y));
            ready.push(
                t.anim
                    && visible
                    && timing.lift.is_none()
                    && now >= timing.rest_until
                    && !delivering
                    && !busy
                    && action == Pose::Idle
                    && now >= timing.hello_until
                    && now - timing.idle_since < 180.,
            );
            players.push((id, timing, state, home));
        }
        let thrown = players
            .iter()
            .filter_map(|(_, timing, _, _)| {
                timing
                    .lift
                    .filter(|l| l.flying())
                    .map(|l| (l, origin.x + timing.walker.x))
            })
            .max_by(|a, b| {
                a.0.released
                    .partial_cmp(&b.0.released)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
        if thrown.is_some() {
            ready.fill(false);
        }
        stage.update(now, &ready);
        let mut centers = Vec::with_capacity(team.len());
        for (i, (id, timing, _, home)) in players.iter_mut().enumerate() {
            let age = now - timing.idle_since;
            let target = if let Some(game) = stage.game.filter(|g| g.includes(i)) {
                Some(game.target(i, step))
            } else if ready[i] {
                let elapsed = age + (i % 4) as f64 * 1.5;
                let turn = (elapsed / 8.) as usize;
                let offset = [-0.84, 0.68, -0.31, 0.92, -0.65, 0.24][(turn + i * 3) % 6];
                ui.ctx()
                    .request_repaint_after_secs((8. - elapsed % 8.) as f32);
                Some(*home + range * offset)
            } else {
                None
            };
            timing.walker.advance(now, *home, range, target, t.anim);
            centers.push(timing.walker.x);
            ui.data_mut(|d| d.insert_temp(*id, *timing));
        }
        if let Some(game) = &mut stage.game {
            if !players[game.left].1.walker.walking && !players[game.left + 1].1.walker.walking {
                game.started.get_or_insert(now);
            }
            ui.ctx().request_repaint_after_secs(1. / 30.);
        } else if ready.windows(2).any(|pair| pair[0] && pair[1]) {
            ui.ctx()
                .request_repaint_after_secs((stage.next - now).max(0.) as f32);
        }
        ui.data_mut(|d| d.insert_temp(stage_id, stage));
        for (i, (id, mut timing, (action, busy, subs, model), _)) in players.into_iter().enumerate()
        {
            let a = team[i];
            let rect = Rect::from_min_size(origin + vec2(centers[i] - 44., 0.), vec2(88., 50.));
            if !ui.is_rect_visible(rect) && timing.lift.is_none() {
                continue;
            }
            let response = ui
                .interact(rect, id, Sense::click_and_drag())
                .on_hover_cursor(CursorIcon::Grab);
            let dragging = response.dragged_by(PointerButton::Primary);
            let releasing = timing.lift.is_some_and(|l| l.released.is_none()) && !dragging;
            if dragging || releasing {
                let pointer = ui.input(|i| i.pointer.interact_pos());
                if let Some(pos) = pointer {
                    let screen = ui.ctx().content_rect();
                    let center = screen.shrink2(vec2(26., 30.)).clamp(pos + vec2(0., 10.));
                    timing.lift = Some(leisure::Lift::held(center));
                }
                if let Some(lift) = timing.lift.as_mut() {
                    let mut destination = lift.at.x;
                    if releasing && t.anim && response.drag_stopped_by(PointerButton::Primary) {
                        let velocity = ui.input(|i| i.pointer.velocity());
                        if let Some(projected) =
                            lift.launch(now, velocity, ui.ctx().content_rect(), rect.center().y)
                        {
                            let visible = row.intersect(ui.clip_rect());
                            let margin = 44_f32.min(visible.width().max(0.) / 2.);
                            destination = projected
                                .max(visible.left() + margin)
                                .min(visible.right() - margin);
                        }
                    }
                    let slot =
                        (((destination - origin.x) / step).floor() as usize).min(team.len() - 1);
                    let home = (slot as f32 + 0.5) * step;
                    let x = (destination - origin.x).clamp(home - range, home + range);
                    if releasing {
                        if slot != i {
                            let mut order = team.to_vec();
                            order.swap(slot, i);
                            ui.data_mut(|d| {
                                d.insert_temp(Id::unique(("pixel-order", session)), order)
                            });
                        }
                        timing.walker.x = x;
                        timing.walker.walking = false;
                        timing.idle_since = now;
                        timing.rest_until = now + 3.;
                        if !lift.flying() {
                            lift.drop_at(now, rect.center().y);
                        }
                        ui.ctx().request_repaint();
                    } else {
                        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
                        let spot = pos2(origin.x + x, row.bottom() - 2.);
                        ui.painter().rect_filled(
                            Rect::from_center_size(spot, vec2(30., 3.)),
                            1.,
                            t.accent,
                        );
                    }
                }
                ui.data_mut(|d| d.insert_temp(id, timing));
            }
            if let Some(lift) = timing.lift {
                if lift.released.is_none() || t.anim {
                    let mesh =
                        lift.draw(a, rect.center(), now, ui.ctx().pixels_per_point(), t.anim);
                    ui.ctx()
                        .layer_painter(LayerId::new(Order::Foreground, id.with("lift")))
                        .add(Shape::mesh(mesh));
                    if t.anim {
                        ui.ctx().request_repaint_after_secs(if lift.flying() {
                            1. / 60.
                        } else {
                            1. / 30.
                        });
                    }
                    continue;
                }
            }
            let reacting = flights.iter().any(|f| f.reacting(i));
            if response.clicked() {
                timing.hello_until = now + 0.95;
                timing.idle_since = now;
                ui.data_mut(|d| d.insert_temp(id, timing));
            }
            let walking = timing.walker.walking;
            let game = stage.game.filter(|g| g.includes(i));
            if walking {
                ui.ctx().request_repaint_after_secs(1. / 30.);
            }
            let hello = now < timing.hello_until;
            let reaction = thrown.and_then(|(lift, to)| lift.reaction(now, rect.center().x, to));
            let sleep = t.anim
                && reaction.is_none()
                && action == Pose::Idle
                && !hello
                && !response.hovered()
                && now - timing.idle_since > 180.;
            let pastime = if ready[i] && !hello && !walking && game.is_none() {
                let (event, delay) = leisure::schedule(
                    now - timing.idle_since,
                    i,
                    (timing.idle_since as usize ^ id.value() as usize) % 16,
                );
                ui.ctx().request_repaint_after_secs(delay);
                event
            } else {
                None
            };
            let tick = if t.anim {
                (now * 8.) as usize + 7 * a.i()
            } else {
                0
            };
            let moving = t.anim && (hello || busy || response.hovered());
            if moving {
                ui.ctx().request_repaint_after_secs(0.125)
            } else if hello {
                ui.ctx()
                    .request_repaint_after_secs((timing.hello_until - now) as f32)
            } else if t.anim && !sleep {
                ui.ctx().request_repaint_after_secs(if tick % 40 == 39 {
                    0.125
                } else {
                    (39 - tick % 40) as f32 / 8.
                })
            }
            let name = sprite(a).0;
            let mut mesh = scene(
                rect,
                ui.ctx().pixels_per_point(),
                a,
                if reacting && action != Pose::Approval {
                    Pose::Idle
                } else {
                    action
                },
                tick,
                moving,
                hello,
                sleep,
                subs,
                t.anim,
            );
            if walking {
                timing.walker.stride(&mut mesh, rect, a);
            }
            if let Some((hobby, frame)) = pastime {
                leisure::play(&mut mesh, rect, a, hobby, frame)
            }
            if !reacting
                && !hello
                && let Some(event) = reaction
            {
                event.draw(&mut mesh, rect, a, action == Pose::Idle);
            }
            ui.painter().add(Shape::mesh(mesh));
            response.on_hover_ui(|ui| {
                ui.strong(format!("{} · {name}", a.name()));
                ui.small(if t.anim {
                    "Drag to pick up · Flick to throw · Click to say hello"
                } else {
                    "Drag to pick up · Click to say hello"
                });
                if !model.is_empty() {
                    ui.label(model);
                }
                ui.label(if walking {
                    "Walking".into()
                } else if let Some(g) = game {
                    format!(
                        "{} with {}",
                        g.sport.label(),
                        team[if i == g.left { i + 1 } else { i - 1 }].name()
                    )
                } else if sleep {
                    "Sleeping".into()
                } else if action == Pose::Approval {
                    "Needs your input".into()
                } else {
                    format!("{action:?}")
                });
                if subs > 0 {
                    ui.label(format!("Subagents · {subs}"));
                }
            });
        }
        if let Some(game) = stage.game.filter(|g| g.started.is_some()) {
            let mut overlay = Mesh::default();
            game.draw(&mut overlay, origin, team, &centers, now);
            ui.painter().add(Shape::mesh(overlay));
        }
        if !flights.is_empty() {
            let mut overlay = Mesh::default();
            for f in flights {
                f.draw(&mut overlay, origin, team, &centers);
            }
            ui.painter().add(Shape::mesh(overlay));
            ui.ctx().request_repaint_after_secs(1. / 24.);
        }
    };
    if width > available {
        ScrollArea::horizontal()
            .id_salt("pixel-team")
            .auto_shrink([false, true])
            .show(ui, draw);
    } else {
        draw(ui)
    }
    ui.add_space(-ui.spacing().item_spacing.y);
}

#[allow(clippy::too_many_arguments)]
fn scene(
    rect: Rect,
    ppp: f32,
    a: Agent,
    action: Pose,
    tick: usize,
    moving: bool,
    hello: bool,
    sleep: bool,
    subs: usize,
    animated: bool,
) -> Mesh {
    let (_, color, art) = sprite(a);
    let scale = 3.;
    let computer = matches!(
        action,
        Pose::Terminal | Pose::Editing | Pose::Web | Pose::Working
    );
    let shift = if computer {
        -17.
    } else if matches!(action, Pose::Waiting | Pose::Approval) {
        -7.
    } else {
        0.
    };
    let rise = match action {
        Pose::Reading => 12.,
        Pose::Idle | Pose::Waiting | Pose::Approval => 0.,
        _ => 7.,
    };
    let sway = if moving && action == Pose::Reading {
        [-2., 0., 2., 0.][tick / 5 % 4]
    } else if moving && computer {
        [0., 1., 2., 1.][tick / 3 % 4]
    } else {
        0.
    };
    let base = pos2(rect.center().x + shift + sway, rect.bottom() - 2. - rise);
    let lift = if moving {
        if hello {
            [0., 3., 5., 3.][tick % 4]
        } else {
            (tick / 2 % 2) as f32
        }
    } else {
        0.
    };
    let mut mesh = Mesh::default();
    let ink = Color32::from_rgb(32, 31, 49);
    let coat = Color32::from_rgb((color >> 16) as u8, (color >> 8) as u8, color as u8);
    let cream = Color32::from_rgb(255, 246, 220);

    let snap = |v: f32| (v * ppp).round() / ppp;
    let mut pixel = |x: f32, y: f32, w: f32, h: f32, c: Color32| {
        mesh.add_colored_rect(
            Rect::from_min_max(pos2(snap(x), snap(y)), pos2(snap(x + w), snap(y + h))),
            c,
        );
    };
    let blink = sleep || (animated && tick % 40 == 39);
    let height = art.split('/').count() as f32;
    let wide = art.split('/').map(str::len).max().unwrap() as f32;
    let sy = if sleep { scale * 0.8 } else { scale };
    let left = base.x - wide * scale / 2.;
    let top = (base.y - height * sy - lift).max(rect.top() + 1.);
    for outline in [true, false] {
        for (j, row) in art.split('/').enumerate() {
            for (k, b) in row.bytes().enumerate() {
                if b == b'.' {
                    continue;
                }
                let x = left + k as f32 * scale;
                let y = top + j as f32 * sy;
                if outline {
                    pixel(x - 1., y - 1., scale + 2., sy + 2., ink);
                    continue;
                }
                let c = match b {
                    b'a' => coat,
                    b'w' => cream,
                    _ => ink,
                };
                if blink && b == b'e' {
                    pixel(x, y, scale, sy, coat);
                    pixel(x, y + sy - 1., scale, 1., ink)
                } else {
                    pixel(x, y, scale, sy, c)
                }
            }
        }
    }
    act(action, tick, coat, |x, y, w, h, c| {
        pixel(
            rect.center().x + 2. * x as f32,
            rect.bottom() - 2. + 2. * y as f32,
            2. * w as f32,
            2. * h as f32,
            c,
        )
    });
    let mark = if hello {
        "aw.wa/aaaaa/aaaaa/.aaa/..a"
    } else if sleep {
        "aaaa/...a/..a/.a/aaaa"
    } else if action == Pose::Thinking {
        match tick % 6 {
            0 | 1 => "a",
            2 | 3 => "a.a",
            _ => "a.a.a",
        }
    } else {
        ""
    };
    let x = rect.right() - 16.;
    let y = rect.top() + 3. - lift.min(2.);
    for (j, row) in mark.split('/').enumerate() {
        for (k, b) in row.bytes().enumerate() {
            if b == b'.' {
                continue;
            }
            let c = match b {
                b'a' => {
                    if hello {
                        Color32::from_rgb(253, 98, 119)
                    } else {
                        coat
                    }
                }
                b'w' => cream,
                _ => ink,
            };
            let (x, y) = (x + k as f32 * 2., y + j as f32 * 2.);
            pixel(x - 0.5, y - 0.5, 3., 3., ink);
            pixel(x, y, 2., 2., c);
        }
    }
    for n in 0..subs.min(3) {
        let x = rect.left() + 1.;
        let y =
            rect.bottom() - 6. - n as f32 * 5. - if moving { ((tick + n) % 2) as f32 } else { 0. };
        pixel(x, y, 7., 4., coat);
        pixel(x + 1., y + 1., 1., 2., ink);
        pixel(x + 5., y + 1., 1., 2., ink);
    }

    mesh
}
// Coordinates are in two-point pixels relative to the centre of the ledge.
// Draw hands last, in front of the object they are touching.
fn act(action: Pose, tick: usize, coat: Color32, mut p: impl FnMut(i32, i32, i32, i32, Color32)) {
    let rgb = Color32::from_rgb;
    let ink = rgb(32, 31, 49);
    let rim = rgb(149, 158, 186);
    let paper = rgb(255, 244, 210);
    let blue = rgb(109, 180, 255);
    let mint = rgb(99, 233, 173);
    let gold = rgb(255, 195, 80);
    let red = rgb(255, 105, 115);
    let phase = (tick % 4) as i32;
    let mut hands = Vec::with_capacity(2);
    match action {
        Pose::Reading => {
            // Two covers, a folded spine and a leaf travelling right to left.
            p(-11, -7, 22, 7, ink);
            p(-10, -7, 20, 7, rgb(175, 72, 52));
            p(-9, -8, 8, 7, paper);
            p(1, -8, 8, 7, paper);
            p(-1, -7, 2, 7, gold);
            for x in [-8, 2] {
                for y in [-7, -5, -3] {
                    p(x, y, if y == -3 { 4 } else { 6 }, 1, rim);
                }
            }
            let page = (tick % 20) as i32;
            if page < 14 {
                p(
                    if page < 7 { -8 } else { 2 },
                    -7 + 2 * (page % 7 / 3),
                    5,
                    1,
                    blue,
                );
            } else {
                let edge = [8, 5, 2, -2, -5, -8][(page - 14) as usize];
                let rise = [1, 2, 3, 3, 2, 1][(page - 14) as usize];
                p(
                    edge.min(0),
                    -7 - rise,
                    edge.abs(),
                    6 + rise,
                    rgb(235, 212, 169),
                );
                p(edge, -7 - rise, 1, 6, paper);
            }
            hands.push((-10, -4));
            hands.push(if page >= 14 {
                ([9, 6, 3, 1, 4, 8][(page - 14) as usize], -6)
            } else {
                (10, -4)
            });
        }
        Pose::Thinking => {
            // Tap a pencil against a notepad, then lift it to the chin.
            p(-8, -4, 15, 4, ink);
            p(-7, -4, 13, 3, paper);
            p(-6, -3, 6, 1, rim);
            let x = [1, 2, 3, 4, 3, 2, 2, 2][tick / 2 % 8];
            let y = if tick % 16 >= 10 { -7 } else { -3 - phase % 2 };
            for i in 0..6 {
                p(
                    x + i,
                    y - i,
                    2,
                    2,
                    if i == 0 {
                        ink
                    } else if i == 5 {
                        red
                    } else {
                        gold
                    },
                )
            }
            hands.extend([(-7, -4), (x + 2, y - 1)]);
        }
        Pose::Waiting | Pose::Approval => {
            let y = -13 - [0, 1, 2, 1][tick / 3 % 4];
            p(7, y + 4, 1, -y - 5, gold);
            p(3, y, 9, 8, ink);
            p(
                4,
                y + 1,
                7,
                6,
                if action == Pose::Approval { red } else { blue },
            );
            if action == Pose::Approval {
                p(7, y + 1, 1, 3, paper);
                p(7, y + 5, 1, 1, paper);
            } else {
                p(6, y + 2, 3, 1, paper);
                p(7, y + 3, 1, 1, paper);
                p(6, y + 4, 3, 1, paper);
            }
            hands.push((7, y + 9));
        }
        Pose::Idle => return,
        _ => {
            let computer = action != Pose::Writing;
            let cx = if computer { -7 } else { 0 };
            if computer {
                // Monitor, stand and bezel.
                p(9, -5, 3, 4, rim);
                p(6, -2, 9, 2, rim);
                p(1, -18, 19, 14, ink);
                p(2, -17, 17, 12, rim);
                p(3, -16, 15, 10, ink);
                let progress = (tick % 12) as i32;
                match action {
                    Pose::Web => {
                        p(3, -16, 15, 10, paper);
                        p(3, -16, 15, 2, blue);
                        p(4, -16, 1, 1, red);
                        p(6, -16, 1, 1, gold);
                        for i in 0..8 {
                            let y = -14 + (i + progress / 2) % 8;
                            p(4, y, 4, 1, if i < 4 { mint } else { blue });
                            if i % 2 == 0 {
                                p(9, y, 7 - i % 3, 1, rim)
                            }
                        }
                        let x = 11 + progress / 3;
                        p(x, -11, 1, 3, ink);
                        p(x + 1, -10, 1, 1, ink);
                        p(x + 2, -9, 1, 1, ink);
                    }
                    Pose::Terminal => {
                        for y in [-15, -11] {
                            p(4, y, 1, 1, mint);
                            p(5, y + 1, 1, 1, mint);
                            p(4, y + 2, 1, 1, mint);
                        }
                        p(7, -14, 8, 1, paper);
                        p(7, -10, progress.min(8) + 1, 1, mint);
                        if phase < 2 {
                            p(8 + progress.min(8), -9, 1, 1, paper)
                        }
                    }
                    Pose::Editing => {
                        p(4, -15, 7, 1, blue);
                        p(6, -13, 10, 1, paper);
                        let removed = progress < 5;
                        p(4, -11, 1, 1, if removed { red } else { mint });
                        p(
                            6,
                            -11,
                            if removed {
                                10 - 2 * progress
                            } else {
                                progress - 4
                            },
                            1,
                            if removed { red } else { mint },
                        );
                        p(6, -9, 5, 1, gold);
                        p(4, -7, 3, 1, blue);
                    }
                    _ => {
                        p(5, -13, 11, 4, rim);
                        p(6, -12, 9, 2, ink);
                        p(6, -12, 1 + progress.min(8), 2, mint);
                    }
                }
            }
            // Alternate the pressing hand and depress the key underneath it.
            let offset = [0, 1, 0, -1][tick / 4 % 4];
            let left = cx - 4 + offset;
            let right = cx + 4 - offset;
            let mouse = action == Pose::Web;
            p(cx - 10, -5, 20, 5, ink);
            p(cx - 9, -5, 18, 4, rim);
            for col in 0..9 {
                let x = cx - 8 + col * 2;
                let down = !mouse
                    && ((phase == 0 && (x - left).abs() <= 1)
                        || (phase == 2 && (x - right).abs() <= 1));
                p(
                    x,
                    if down { -3 } else { -5 },
                    1,
                    1,
                    if down { coat } else { paper },
                );
                if col < 3 || col > 5 {
                    p(x, -3, 1, 1, paper)
                }
            }
            p(cx - 3, -3, 6, 1, paper);
            hands.push((left, if phase == 0 && !mouse { -5 } else { -7 }));
            if mouse {
                let x = 4 + phase / 2;
                p(x - 1, -3, 3, 3, rim);
                hands.push((x, -4));
            } else {
                hands.push((right, if phase == 2 { -5 } else { -7 }));
            }
        }
    }
    for (x, y) in hands {
        p(x - 2, y - 2, 5, 4, ink);
        p(x - 1, y - 1, 3, 2, coat);
        p(x - 1, y - 1, 1, 1, paper);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pickup_moves_across_lanes_then_lands_and_reorders_only_this_chat() {
        let ctx = Context::default();
        let team = [Agent::Claude, Agent::Codex];
        let t = Theme::new(&crate::settings::Settings::default());
        let frame = |time, events| {
            let mut state = None;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 400.))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    ui.add_space(260.);
                    let id = ui.make_persistent_id(("pixel", "carry", team[0]));
                    let order = visual_order(ui.ctx(), "carry", &team);
                    strip(
                        ui,
                        &t,
                        order.as_deref().unwrap_or(&team),
                        "carry",
                        &[],
                        |_| (Pose::Writing, true, 0, ""),
                    );
                    state = ui.data(|d| d.get_temp::<Timing>(id));
                },
            );
            output.textures_delta.clear();
            state.unwrap()
        };
        frame(0., vec![]);
        let button = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        let start = pos2(164., 285.);
        let end = pos2(520., 84.);
        frame(0.1, vec![Event::PointerMoved(start), button(start, true)]);
        let held = frame(0.2, vec![Event::PointerMoved(end)]);
        assert_eq!(held.lift.unwrap().at, end + vec2(0., 10.));
        let dropped = frame(0.35, vec![button(end, false)]);
        assert!(!dropped.lift.unwrap().flying());
        assert!(dropped.lift.unwrap().released.is_some());
        assert_eq!(dropped.hello_until, 0.);
        assert_eq!(
            visual_order(&ctx, "carry", &team).unwrap(),
            vec![team[1], team[0]]
        );
        assert!(visual_order(&ctx, "another", &team).is_none());
        let landed = frame(1.7, vec![]);
        assert!(landed.lift.is_none() && landed.walker.x > 450.);
        // A quick left flick releases in the right lane but lands in the left.
        let grab = pos2(520., 285.);
        frame(2., vec![Event::PointerMoved(grab), button(grab, true)]);
        frame(2.025, vec![Event::PointerMoved(pos2(495., 281.))]);
        frame(2.05, vec![Event::PointerMoved(pos2(450., 275.))]);
        let flick = frame(2.07, vec![button(pos2(412., 270.), false)]);
        assert!(flick.lift.unwrap().flying());
        assert!(flick.walker.x < 200.);
        assert_eq!(visual_order(&ctx, "carry", &team).unwrap(), team);
        let rested = frame(4., vec![]);
        assert!(rested.lift.is_none());
    }
    #[test]
    fn toss_reacts_and_rolls_inside_the_viewport() {
        use image::{
            Delay, Frame, Rgba, RgbaImage,
            codecs::gif::{GifEncoder, Repeat},
        };
        let mut gif = std::env::var_os("TANDEM_THROW_GIF").map(|path| {
            let mut g = GifEncoder::new(std::fs::File::create(path).unwrap());
            g.set_repeat(Repeat::Infinite).unwrap();
            g
        });
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(480., 220.));
        let landing = pos2(424., 188.);
        let mut lift = leisure::Lift::held(pos2(62., 168.));
        assert!(lift.launch(0., vec2(230., -180.), screen, 188.).is_none());
        assert!(lift.launch(0., vec2(1310., -360.), screen, 188.).unwrap() > landing.x);
        assert!(lift.reaction(0.3, 176., landing.x).is_some());
        assert!(lift.reaction(0.9, 300., landing.x).is_some());
        assert!(!lift.done(0.9) && lift.done(2.));
        for frame in 0..68 {
            let now = frame as f64 / 30. - 0.3;
            let mut mesh = Mesh::default();
            for (a, x) in [
                (Agent::Codex, 154.),
                (Agent::Cursor, 248.),
                (Agent::Antigravity, 335.),
            ] {
                let r = Rect::from_center_size(pos2(x, 188.), vec2(88., 50.));
                let mut body = scene(r, 1., a, Pose::Idle, 0, false, false, false, 0, true);
                if let Some(reaction) = lift.reaction(now, x, landing.x) {
                    reaction.draw(&mut body, r, a, true);
                }
                mesh.append(body);
            }
            let fox = if now < 0. {
                leisure::Lift::held(lift.at).draw(Agent::Claude, landing, now + 1., 1., true)
            } else if lift.done(now) {
                scene(
                    Rect::from_center_size(landing, vec2(88., 50.)),
                    1.,
                    Agent::Claude,
                    Pose::Idle,
                    0,
                    false,
                    false,
                    false,
                    0,
                    true,
                )
            } else {
                lift.draw(Agent::Claude, landing, now, 1., true)
            };
            assert!(
                fox.vertices.iter().all(|v| screen.contains(v.pos)),
                "frame {frame}"
            );
            mesh.append(fox);
            if let Some(g) = gif.as_mut() {
                let mut img = RgbaImage::from_pixel(960, 440, Rgba([27, 28, 34, 255]));
                for x in 0..960 {
                    for y in 422..425 {
                        img.put_pixel(x, y, Rgba([98, 103, 117, 255]));
                    }
                }
                // Rasterize both triangles of each pixel, including rotated ones.
                for tri in mesh.indices.chunks_exact(3) {
                    let pts = [0, 1, 2].map(|i| mesh.vertices[tri[i] as usize].pos * 2.);
                    let r = Rect::from_points(&pts);
                    for y in r.top().floor() as u32..r.bottom().ceil() as u32 {
                        for x in r.left().floor() as u32..r.right().ceil() as u32 {
                            let p = pos2(x as f32 + 0.5, y as f32 + 0.5);
                            let edge = [0, 1, 2]
                                .map(|i| (pts[(i + 1) % 3] - pts[i]).rot90().dot(p - pts[i]));
                            if edge.iter().all(|e| *e >= -0.001) || edge.iter().all(|e| *e <= 0.001)
                            {
                                img.put_pixel(
                                    x,
                                    y,
                                    Rgba(mesh.vertices[tri[0] as usize].color.to_array()),
                                );
                            }
                        }
                    }
                }
                g.encode_frame(Frame::from_parts(
                    img,
                    0,
                    0,
                    Delay::from_numer_denom_ms(33, 1),
                ))
                .unwrap();
            }
        }
    }
    #[test]
    fn dangling_and_landing_frames() {
        use image::{
            Delay, Frame, Rgba, RgbaImage,
            codecs::gif::{GifEncoder, Repeat},
        };
        let mut gif = std::env::var_os("TANDEM_LIFT_GIF").map(|path| {
            let mut g = GifEncoder::new(std::fs::File::create(path).unwrap());
            g.set_repeat(Repeat::Infinite).unwrap();
            g
        });
        let mut lift = leisure::Lift::held(pos2(50., 120.));
        let landing = pos2(190., 120.);
        for n in 0..90 {
            let now = n as f64 / 30.;
            if n < 55 {
                let u = (n as f32 / 54.).min(1.);
                lift.at = pos2(
                    50. + 140. * u,
                    120. - 80. * (u * 3.).min(1.) + 5. * (u * 9.).sin(),
                );
            } else if n == 55 {
                lift.drop_at(now, landing.y);
            }
            let mesh = if lift.done(now) {
                scene(
                    Rect::from_center_size(landing, vec2(88., 50.)),
                    1.,
                    Agent::Claude,
                    Pose::Idle,
                    n,
                    false,
                    false,
                    false,
                    0,
                    true,
                )
            } else {
                lift.draw(Agent::Claude, landing, now, 1., true)
            };
            assert!(
                mesh.vertices
                    .iter()
                    .all(|v| Rect::from_min_size(Pos2::ZERO, vec2(240., 150.)).contains(v.pos))
            );
            if let Some(g) = gif.as_mut() {
                let mut img = RgbaImage::from_pixel(480, 300, Rgba([27, 28, 34, 255]));
                for x in 0..480 {
                    for y in 287..290 {
                        img.put_pixel(x, y, Rgba([98, 103, 117, 255]));
                    }
                }
                for q in mesh.vertices.chunks_exact(4) {
                    let r = Rect::from_points(&q.iter().map(|v| v.pos).collect::<Vec<_>>());
                    for y in (r.top() * 2.).round() as u32..(r.bottom() * 2.).round() as u32 {
                        for x in (r.left() * 2.).round() as u32..(r.right() * 2.).round() as u32 {
                            img.put_pixel(x, y, Rgba(q[0].color.to_array()));
                        }
                    }
                }
                g.encode_frame(Frame::from_parts(
                    img,
                    0,
                    0,
                    Delay::from_numer_denom_ms(33, 1),
                ))
                .unwrap();
            }
        }
    }
    #[test]
    fn clicks_follow_walkers_and_a_handoff_interrupts_catch() {
        let ctx = Context::default();
        let team = [Agent::Claude, Agent::Codex];
        let t = Theme::new(&crate::settings::Settings::default());
        let frame = |time, events, flights: &[Flight]| {
            let mut state = None;
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(640., 200.))),
                    time: Some(time),
                    events,
                    ..Default::default()
                },
                |ui| {
                    let id = ui.make_persistent_id(("pixel", "walk", team[0]));
                    let stage = ui.make_persistent_id(("playground", "walk", &team[..]));
                    let origin = ui.cursor().min + vec2(8., 25.);
                    strip(ui, &t, &team, "walk", flights, |_| {
                        (Pose::Idle, false, 0, "")
                    });
                    state = Some(ui.data(|d| {
                        let timing = d.get_temp::<Timing>(id).unwrap();
                        (
                            origin + vec2(timing.walker.x, 0.),
                            timing.hello_until,
                            d.get_temp::<leisure::Playground>(stage).unwrap().game,
                        )
                    }));
                },
            );
            output.textures_delta.clear();
            state.unwrap()
        };
        let initial = frame(0., vec![], &[]).0;
        for n in 1..16 {
            frame(n as f64 / 10., vec![], &[]);
        }
        let pos = frame(1.6, vec![], &[]).0;
        assert!(initial.x - pos.x > 70.);
        let button = |pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(1.7, vec![Event::PointerMoved(pos), button(true)], &[]);
        assert!(frame(1.8, vec![button(false)], &[]).1 > 1.8);
        for n in 19..70 {
            frame(n as f64 / 10., vec![], &[]);
        }
        let (before, _, game) = frame(7., vec![], &[]);
        assert!(game.unwrap().started.is_some());
        let flight = Flight::new(&team, team[1], team[0], 0., HandoffKind::Message).unwrap();
        let (after, _, game) = frame(7.1, vec![], &[flight]);
        assert!(game.is_none());
        assert_eq!(before, after);
    }
    #[test]
    fn strip_stays_one_row_on_narrow_screens() {
        let ctx = Context::default();
        let t = Theme::new(&crate::settings::Settings::default());
        for (width, count) in [(220., N), (720., 4)] {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(width, 300.))),
                    ..Default::default()
                },
                |ui| {
                    let top = ui.cursor().top();
                    strip(ui, &t, &Agent::ALL[..count], "demo", &[], |_| {
                        (Pose::Writing, true, 3, "demo")
                    });
                    assert!(ui.cursor().top() - top <= 60.);
                    assert!(ui.min_rect().width() <= width + 1.);
                },
            );
            output.textures_delta.clear();
        }
    }
    #[test]
    fn scenes_move_inside_their_slots() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(88., 50.));
        for action in [
            Pose::Writing,
            Pose::Reading,
            Pose::Editing,
            Pose::Terminal,
            Pose::Web,
            Pose::Working,
            Pose::Thinking,
            Pose::Approval,
            Pose::Waiting,
        ] {
            for a in Agent::ALL {
                let frame =
                    |tick| scene(rect, 1., a, action, tick, true, false, false, 3, true).vertices;
                let first = frame(0);
                let mut changed = false;
                for tick in 1..21 {
                    let next = frame(tick);
                    assert!(
                        next.iter().all(|v| rect.contains(v.pos)),
                        "{a:?} {action:?} {tick}"
                    );
                    changed |= next != first;
                }
                assert!(changed);
            }
        }
    }

    // Optional local animation preview, rendered from the same pixel quads as chat.
    #[test]
    fn preview_scenes() {
        let Some(path) = std::env::var_os("TANDEM_COMPANION_GIF") else {
            return;
        };
        use image::{
            Delay, Frame, Rgba, RgbaImage,
            codecs::gif::{GifEncoder, Repeat},
        };
        let mut gif = GifEncoder::new(std::fs::File::create(path).unwrap());
        gif.set_repeat(Repeat::Infinite).unwrap();
        for tick in 0..96 {
            let mut img = RgbaImage::from_pixel(704, 300, Rgba([27, 28, 34, 255]));
            for i in 0..8 {
                let a = [
                    Agent::Claude,
                    Agent::Codex,
                    Agent::Cursor,
                    Agent::Antigravity,
                ][i % 4];
                let rect = Rect::from_min_size(
                    pos2((i % 4 * 88) as f32, (i / 4 * 50) as f32),
                    vec2(88., 50.),
                );
                let mut mesh = scene(rect, 1., a, Pose::Idle, tick, false, false, false, 0, true);
                leisure::play(
                    &mut mesh,
                    rect,
                    a,
                    leisure::ALL[(i + 8 * (tick / 24 % 2)) % 16],
                    tick % 24,
                );
                if i == 0 {
                    let team = [
                        Agent::Claude,
                        Agent::Codex,
                        Agent::Cursor,
                        Agent::Antigravity,
                    ];
                    let (from, to) = [(0, 2), (2, 1), (1, 3), (3, 0)][tick / 24];
                    let flight = Flight::new(
                        &team,
                        team[from],
                        team[to],
                        (tick % 24) as f32 / 8.,
                        [
                            HandoffKind::Message,
                            HandoffKind::Assignment,
                            HandoffKind::Message,
                            HandoffKind::Result,
                        ][tick / 24],
                    );
                    for (j, &agent) in team.iter().enumerate() {
                        let r = Rect::from_min_size(pos2(j as f32 * 88., 100.), vec2(88., 50.));
                        let work = if flight.is_some_and(|f| f.reacting(j)) {
                            Pose::Idle
                        } else {
                            [Pose::Writing, Pose::Terminal, Pose::Reading, Pose::Editing][j]
                        };
                        mesh.append(scene(r, 1., agent, work, tick, true, false, false, 0, true));
                    }
                    if let Some(f) = flight {
                        f.draw(&mut mesh, pos2(0., 100.), &team, &[44., 132., 220., 308.])
                    }
                }
                for quad in mesh.vertices.chunks_exact(4) {
                    let r = Rect::from_points(&quad.iter().map(|v| v.pos).collect::<Vec<_>>());
                    for y in (2. * r.top()) as u32..(2. * r.bottom()) as u32 {
                        for x in (2. * r.left()) as u32..(2. * r.right()) as u32 {
                            img.put_pixel(x, y, Rgba(quad[0].color.to_array()));
                        }
                    }
                }
            }
            gif.encode_frame(Frame::from_parts(
                img,
                0,
                0,
                Delay::from_numer_denom_ms(125, 1),
            ))
            .unwrap();
        }
    }
    #[test]
    fn roaming_and_games_yield_to_work() {
        let mut stage = leisure::Playground::new(0.);
        let mut walker = leisure::Walker::default();
        for n in 0..100 {
            walker.advance(n as f64 / 30., 150., 106., Some(360.), true);
            assert!((44.0..=256.).contains(&walker.x));
        }
        assert!(!walker.walking && walker.distance >= 105.);
        walker.advance(4., 150., 106., None, true);
        assert_eq!(walker.x, 256.);
        walker.advance(5., 150., 106., None, false);
        assert_eq!(walker.x, 150.);
        stage.update(4., &[true, true, true]);
        assert_eq!(stage.game.unwrap().sport, leisure::Sport::Catch);
        stage.update(5., &[false, true, true]);
        assert!(stage.game.is_none());
        stage.update(15., &[false, true, true]);
        assert_eq!(stage.game.unwrap().left, 1);
        stage.update(16., &[false, false, false]);
        assert!(stage.game.is_none());
    }
    #[test]
    fn pairs_walk_and_play() {
        use image::{
            Delay, Frame, Rgba, RgbaImage,
            codecs::gif::{GifEncoder, Repeat},
        };
        let mut gif = std::env::var_os("TANDEM_PLAY_GIF").map(|path| {
            let mut g = GifEncoder::new(std::fs::File::create(path).unwrap());
            g.set_repeat(Repeat::Infinite).unwrap();
            g
        });
        let team = [
            Agent::Claude,
            Agent::Codex,
            Agent::Cursor,
            Agent::Antigravity,
        ];
        let mut walkers = [leisure::Walker::default(); 8];
        for tick in 0..144 {
            let now = tick as f64 / 20.;
            let mut all = Mesh::default();
            for (row, sport) in [
                leisure::Sport::Catch,
                leisure::Sport::Football,
                leisure::Sport::Frisbee,
                leisure::Sport::Volleyball,
            ]
            .into_iter()
            .enumerate()
            {
                let origin = pos2((row % 2 * 320) as f32, (row / 2 * 50) as f32);
                let agents = &team[row % 2 * 2..row % 2 * 2 + 2];
                let game = leisure::Game {
                    left: 0,
                    sport,
                    started: (now >= 1.1 && now < 6.1).then_some(1.1),
                };
                let mut centers = [0.; 2];
                for (i, &a) in agents.iter().enumerate() {
                    let w = &mut walkers[row * 2 + i];
                    let home = 80. + i as f32 * 160.;
                    let far = if i == 0 { 44. } else { 276. };
                    if tick == 0 {
                        w.advance(-1., home, 36., None, true);
                        w.x = far
                    }
                    w.advance(
                        now,
                        home,
                        36.,
                        Some(if now < 6.1 { game.target(i, 160.) } else { far }),
                        true,
                    );
                    centers[i] = w.x;
                    let rect = Rect::from_min_size(origin + vec2(w.x - 44., 0.), vec2(88., 50.));
                    let mut mesh =
                        scene(rect, 1., a, Pose::Idle, tick, false, false, false, 0, true);
                    if w.walking {
                        w.stride(&mut mesh, rect, a);
                    }
                    all.append(mesh);
                }
                game.draw(&mut all, origin, agents, &centers, now);
            }
            assert!(
                all.vertices
                    .iter()
                    .all(|v| Rect::from_min_size(Pos2::ZERO, vec2(640., 100.)).contains(v.pos))
            );
            if let Some(g) = gif.as_mut() {
                let mut img = RgbaImage::from_pixel(640, 100, Rgba([27, 28, 34, 255]));
                for quad in all.vertices.chunks_exact(4) {
                    let r = Rect::from_points(&quad.iter().map(|v| v.pos).collect::<Vec<_>>());
                    for y in r.top().round() as u32..r.bottom().round() as u32 {
                        for x in r.left().round() as u32..r.right().round() as u32 {
                            img.put_pixel(x, y, Rgba(quad[0].color.to_array()));
                        }
                    }
                }
                g.encode_frame(Frame::from_parts(
                    img,
                    0,
                    0,
                    Delay::from_numer_denom_ms(50, 1),
                ))
                .unwrap();
            }
        }
    }
    #[test]
    fn pastimes_rotate_and_fit() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(88., 50.));
        for a in Agent::ALL {
            let mut seen = Vec::new();
            for n in 0..16 {
                let (h, _) =
                    leisure::schedule(2. + (a.i() * 3 % 10) as f64 + n as f64 * 10., a.i(), 9)
                        .0
                        .unwrap();
                assert!(!seen.contains(&h));
                seen.push(h);
                for frame in 0..24 {
                    let mut mesh =
                        scene(rect, 1., a, Pose::Idle, frame, false, false, false, 0, true);
                    leisure::play(&mut mesh, rect, a, h, frame);
                    assert!(
                        mesh.vertices.iter().all(|v| rect.contains(v.pos)),
                        "{a:?} {h:?} {frame}"
                    );
                }
            }
        }
    }
    #[test]
    fn handoffs_use_visible_team_order_and_expire() {
        let team = [Agent::Cursor, Agent::Codex, Agent::Claude];
        let flight = |a, b, age| Flight::new(&team, a, b, age, HandoffKind::Message);
        assert!(flight(Agent::Claude, Agent::Grok, 0.).is_none());
        assert!(flight(team[0], team[0], 0.).is_none());
        assert!(flight(team[0], team[2], 2.6).is_none());
        for (a, b) in [(0, 2), (2, 0)] {
            for n in 0..26 {
                let f = flight(team[a], team[b], n as f32 / 10.).unwrap();
                assert_eq!((f.from, f.to), (a, b));
                assert!(!f.reacting(1));
                let mut m = Mesh::default();
                f.draw(&mut m, Pos2::ZERO, &team, &[44., 132., 220.]);
                assert!(!m.vertices.is_empty());
                assert!(
                    m.vertices
                        .iter()
                        .all(|v| Rect::from_min_size(Pos2::ZERO, vec2(264., 50.)).contains(v.pos))
                );
            }
        }
    }
    #[test]
    fn unique_silhouettes() {
        let mut silhouettes = std::collections::HashSet::new();
        for a in Agent::ALL {
            let (_, _, art) = sprite(a);
            assert!(art.split('/').count() <= 12 && art.split('/').all(|r| r.len() <= 12));
            assert!(art.bytes().all(|b| b".awke/".contains(&b)));
            assert!(
                silhouettes.insert(art.replace(['w', 'k', 'e'], "a")),
                "{a:?}"
            );
        }
    }
    #[test]
    fn tools_have_distinct_poses() {
        for (name, expected) in [
            ("Bash", Pose::Terminal),
            ("Run", Pose::Terminal),
            ("apply_patch", Pose::Editing),
            ("Read", Pose::Reading),
            ("web_search", Pose::Web),
            ("custom", Pose::Working),
        ] {
            assert_eq!(tool(name), expected);
        }
    }
}
