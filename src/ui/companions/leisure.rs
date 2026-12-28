//! Small interludes on the composer ledge. All coordinates are two-point pixels.
use super::*;
mod toss;

/// Pointer positions are in viewport coordinates so a held companion can
/// leave the scroll area without being clipped by the composer.
#[derive(Clone, Copy)]
pub(super) struct Lift {
    pub at: Pos2,
    pub released: Option<f64>,
    fall: f32,
    toss: Option<toss::Toss>,
}
impl Lift {
    pub fn held(at: Pos2) -> Self {
        Self {
            at,
            released: None,
            fall: 0.,
            toss: None,
        }
    }
    pub fn drop_at(&mut self, now: f64, ledge: f32) {
        self.released = Some(now);
        self.fall = (0.12 + (ledge - self.at.y).abs().sqrt() * 0.012).min(0.46);
    }
    pub fn done(self, now: f64) -> bool {
        self.released.is_some_and(|start| {
            now - start > self.fall as f64 + if self.flying() { 0.92 } else { 0.62 }
        })
    }
    pub fn draw(self, a: Agent, to: Pos2, now: f64, ppp: f32, animated: bool) -> Mesh {
        let age = self.released.map_or(0., |start| (now - start) as f32);
        if let Some(toss) = self.toss {
            return toss.draw(self, a, to, age, ppp);
        }
        let landed = self.released.is_some() && age >= self.fall;
        let impact = (age - self.fall).max(0.);
        let u = if self.released.is_none() {
            0.
        } else {
            (age / self.fall).min(1.)
        };
        let mut center = pos2(
            self.at.x + (to.x - self.at.x) * u,
            self.at.y + (to.y - self.at.y) * u * u,
        );
        let tick = if animated { (now * 14.) as usize } else { 0 };
        let swing = [0, 1, 2, 1, 0, -1, -2, -1][tick % 8];
        if landed {
            center.y -= if (0.09..0.35).contains(&impact) {
                ((impact - 0.09) / 0.26 * std::f32::consts::PI).sin() * 7.
            } else {
                0.
            };
        } else {
            center.x += swing as f32;
        }
        let rect = Rect::from_center_size(center, vec2(88., 50.));
        let mut mesh = scene(
            rect,
            ppp,
            a,
            Pose::Idle,
            tick,
            false,
            false,
            false,
            0,
            false,
        );
        if landed {
            let squash = (1. - impact / 0.12).max(0.);
            for v in &mut mesh.vertices {
                v.pos.y += (rect.bottom() - 2. - v.pos.y) * 0.32 * squash;
                v.pos.x += (v.pos.x - center.x) * 0.17 * squash;
            }
        } else {
            for v in &mut mesh.vertices {
                v.pos.y -= 7.;
            }
        }
        let mut c = Canvas {
            mesh: &mut mesh,
            origin: rect.min,
            coat: coat(a),
        };
        if !landed {
            for side in [-1, 1] {
                let len = 5 + side * swing;
                let hip = 22 + side * 3;
                c.block(hip - 1, 19, 2, len, DARK);
                c.block(hip, 19, 1, len, c.coat);
                c.stamp(hip - 2 + side, 18 + len, ".aa./kaak/kkkk");
                c.hand(22 + side * 8, 14 + side * swing);
            }
            c.stamp(32, 3, "yy/yy/yy/../yy");
        } else {
            if impact < 0.22 {
                let x = (impact * 28.) as i32;
                for side in [-1, 1] {
                    c.stamp(21 + side * (8 + x), 21 - x / 2, ".ww/www");
                }
            } else {
                let rise = ((impact - 0.22) * 12.) as i32;
                if self.fall > 0.27 {
                    c.sparkle(10, 9 - rise);
                    c.sparkle(33, 7 + rise);
                    c.hand(14, 16 + rise);
                    c.hand(30, 16 + rise);
                } else {
                    c.stamp(31, 7 - rise, "pw.pp/ppppp/ppppp/.ppp./..p..");
                }
            }
        }
        mesh
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Pastime {
    Tea,
    Butterfly,
    Ball,
    Dance,
    Water,
    Game,
    Weights,
    Bubbles,
    Camera,
    Paint,
    Fish,
    Snack,
    Kite,
    Drum,
    Magic,
    Stargaze,
}
use Pastime::*;
pub(super) const ALL: [Pastime; 16] = [
    Tea, Butterfly, Ball, Dance, Water, Game, Weights, Bubbles, Camera, Paint, Fish, Snack, Kite,
    Drum, Magic, Stargaze,
];

/// Give each companion its own start time and walk the entire collection before repeating.
pub(super) fn schedule(age: f64, slot: usize, seed: usize) -> (Option<(Pastime, usize)>, f32) {
    let elapsed = age - 2. - (slot * 3 % 10) as f64;
    if elapsed < 0. {
        return (None, -elapsed as f32);
    }
    let beat = elapsed % 10.;
    if beat >= 3. {
        return (None, (10. - beat) as f32);
    }
    let index = (seed + slot * 5 + (elapsed / 10.) as usize * 7) % ALL.len();
    (Some((ALL[index], (beat * 8.) as usize)), 0.125)
}

struct Canvas<'a> {
    mesh: &'a mut Mesh,
    origin: Pos2,
    coat: Color32,
}
const DARK: Color32 = Color32::from_rgb(36, 33, 53);
const WHITE: Color32 = Color32::from_rgb(255, 247, 221);
const PINK: Color32 = Color32::from_rgb(255, 125, 149);
const GOLD: Color32 = Color32::from_rgb(255, 196, 78);
const LEAF: Color32 = Color32::from_rgb(110, 226, 148);
const SKY: Color32 = Color32::from_rgb(109, 199, 255);
impl Canvas<'_> {
    fn block(&mut self, x: i32, y: i32, w: i32, h: i32, color: Color32) {
        self.mesh.add_colored_rect(
            Rect::from_min_size(
                self.origin + vec2(x as f32 * 2., y as f32 * 2.),
                vec2(w as f32 * 2., h as f32 * 2.),
            ),
            color,
        );
    }
    fn stamp(&mut self, x: i32, y: i32, art: &str) {
        for (j, row) in art.split('/').enumerate() {
            for (i, b) in row.bytes().enumerate() {
                let c = match b {
                    b'k' => DARK,
                    b'w' => WHITE,
                    b'p' => PINK,
                    b'y' => GOLD,
                    b'g' => LEAF,
                    b'b' => SKY,
                    b'a' => self.coat,
                    _ => continue,
                };
                self.block(x + i as i32, y + j as i32, 1, 1, c);
            }
        }
    }
    fn hand(&mut self, x: i32, y: i32) {
        self.stamp(x - 2, y - 2, ".kkk./kwaak/kaaak/.kkk.")
    }
    fn sparkle(&mut self, x: i32, y: i32) {
        self.stamp(x - 1, y - 1, ".w./wyw/.w.")
    }
}

fn coat(a: Agent) -> Color32 {
    let c = sprite(a).1;
    Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
}

pub(super) fn play(mesh: &mut Mesh, rect: Rect, a: Agent, hobby: Pastime, tick: usize) {
    let t = tick as i32;
    let pulse = [0, 1, 2, 1][tick / 2 % 4];
    let bounce = [0, 3, 6, 8, 9, 8, 6, 3][tick % 8];
    let dir = if t % 8 < 4 { -1 } else { 1 };
    let (dx, dy) = match hobby {
        Dance => (dir * 2, -pulse * 2),
        Game | Drum | Weights => (0, -pulse),
        Butterfly | Fish | Kite => (pulse - 1, 0),
        Ball => (0, -bounce / 3),
        _ => (0, 0),
    };
    for v in &mut mesh.vertices {
        v.pos += vec2(2. * dx as f32, 2. * dy as f32)
    }
    let mut c = Canvas {
        mesh,
        origin: rect.min,
        coat: coat(a),
    };
    match hobby {
        Tea => {
            let sip = if (7..16).contains(&t) { 4 } else { 0 };
            let x = 26 - sip;
            let y = 18 - sip;
            c.stamp(x, y, "yyyyyy./wwwwwww/wwwww.w/wwwwwww/.www...");
            c.hand(x, y + 3);
            for i in 0..3 {
                c.block(
                    x + 2 + (i + t / 2) % 2,
                    y - 2 - (i + t / 2) % 3 * 2,
                    1,
                    1,
                    WHITE,
                )
            }
        }
        Butterfly => {
            let x = 30 + pulse * 2;
            let y = 4 + (t - 12).abs() / 2;
            c.stamp(
                x,
                y,
                if t % 2 == 0 {
                    "p..p/pyyp/.pp."
                } else {
                    "p...p/ppkpp/.pkp./.y.y."
                },
            );
            c.hand(29, 14 + pulse);
        }
        Ball => {
            let x = 31 + t % 8;
            c.stamp(x, 20 - bounce, ".yy./ywyy/pyyp/.pp.");
            c.hand(29, 16 - bounce / 2);
        }
        Dance => {
            for side in [-1, 1] {
                c.hand(22 + dx + side * 8, 14 + side * dir * 4 - dy / 2)
            }
            c.stamp(3, 9 - t % 7, "..bbb/..b../bbb../bb...");
            c.stamp(36, 10 - (t + 3) % 7, "..pp/..p./ppp./pp..");
        }
        Water => {
            c.stamp(34, 20, "pppppp/.pyyp./.pppp.");
            let h = (t / 3).min(6);
            c.block(36, 20 - h, 1, 1 + h, LEAF);
            if h > 1 {
                c.stamp(33, 19 - h, "gg.ggg/.gggg.")
            }
            if h >= 5 {
                c.stamp(35, 16 - h, ".p./pyp/.p.")
            }
            c.stamp(26, 12 + pulse, ".bbb.../bbbbb.b/bbbbbb./.bbb...");
            c.hand(26, 16 + pulse);
            c.block(33 + t % 2, 16 + t % 4, 1, 2, SKY);
        }
        Game => {
            c.stamp(15,17,".kkkkkkkkkkkk./kbbbbbbbbbbbbk/kbkwkbbbbbybbk/kbwwwbbbpbbbbk/kbkwkbbbbbbbbk/kkkkk....kkkkk");
            c.hand(16, 21 + t % 2);
            c.hand(27, 22 - t % 2);
            if t % 8 < 4 {
                c.sparkle(33, 11 - pulse)
            }
        }
        Weights => {
            for side in [-1, 1] {
                let x = 22 + side * 10;
                let y = 14 + side * (pulse - 1) * 5;
                c.stamp(x - 4, y - 2, "bb.....bb/bbwwwwwbb/bb.....bb");
                c.hand(x, y + 1);
            }
        }
        Bubbles => {
            c.stamp(29, 12, ".www./w...w/w...w/.www./..y../..y..");
            c.hand(31, 19);
            for n in [0, 6] {
                let r = (t + n) % 12;
                c.stamp(33 + r / 2, 12 - r, ".bb./bw.b/b..b/.bb.")
            }
        }
        Camera => {
            c.stamp(
                16,
                15,
                "..yyy......./bbbbbbbbbbbb/bkkkwwwwkkkb/bkkwkaawkkkb/bkkkwwwwkkkb/bbbbbbbbbbbb",
            );
            c.hand(15, 19);
            c.hand(28, 19);
            if t % 12 < 3 {
                c.sparkle(29, 12);
                c.sparkle(32, 9)
            }
        }
        Paint => {
            c.stamp(30,10,"....y..../wwwwwwwww/wwwwwwwww/wwwwwwwww/wwwwwwwww/wwwwwwwww/wwwwwwwww/wwwwwwwww/yyyyyyyyy/..y...y../.y.....y./.y.....y./y.......y");
            for i in 0..=t.min(17) {
                c.block(
                    31 + i % 6,
                    12 + i / 6 * 2,
                    1,
                    1,
                    [PINK, GOLD, SKY][(i / 6) as usize],
                )
            }
            c.block(29 + t % 6, 13 + t / 6 * 2, 3, 1, GOLD);
            c.hand(28 + t % 6, 15 + t / 6 * 2);
        }
        Fish => {
            c.block(28, 22, 14, 2, SKY);
            for i in 0..9 {
                c.block(27 + i, 16 - i, 1, 2, GOLD)
            }
            c.hand(28, 17);
            let y = if t < 13 { 20 + pulse / 2 } else { 20 - bounce };
            c.block(36, 8, 1, y - 8, WHITE);
            c.stamp(33, y, ".yyy..y/ykyyyyy/.yyy..y");
        }
        Snack => {
            let x = 27 - pulse * 2;
            c.stamp(
                x,
                15,
                if t < 8 {
                    ".yyyy./yykyyy/ykyyky/yyyyyy/.ykyy."
                } else if t < 16 {
                    "...yy./...yyy/.yyyky/yyyyyy/.ykyy."
                } else {
                    "...yy./..yyky/.ykyy."
                },
            );
            c.hand(x + 3, 20);
            c.block(x - 1, 19 + t % 4, 1, 1, GOLD);
        }
        Kite => {
            for i in 0..10 {
                c.block(28 + i, 17 - i, 1, 1, WHITE)
            }
            c.stamp(
                34,
                1 + pulse,
                "...p.../..ppp../.pppyp./pppyyyy/.bbyyy./..bby../...b...",
            );
            c.hand(28, 18);
        }
        Drum => {
            c.stamp(14,17,".wwwwwwwwwwwwww./yyyyyyyyyyyyyyyy/ppwwppppppppwwpp/ppwwppppppppwwpp/ppwwppppppppwwpp/yyyyyyyyyyyyyyyy");
            for side in [-1, 1] {
                let y = 13 + side * (pulse - 1) * 3;
                for i in 0..5 {
                    c.block(22 + side * (3 + i), y - i / 2, 1, 2, GOLD)
                }
                c.hand(22 + side * 8, y - 2);
            }
        }
        Magic => {
            c.stamp(
                28,
                17,
                "bbbbbbbbbb/.kkkkkkkk./.pppppppp./.kkkkkkkk./..kkkkkk..",
            );
            if t > 7 {
                c.stamp(30, 11 - pulse, "ww..ww/wp..pw/wwwwww/wkwwkw/wwppww/wwwwww")
            }
            c.sparkle(36 + pulse, 8 + t % 4);
            c.hand(28, 17 - pulse);
        }
        Stargaze => {
            for i in 0..4 {
                c.block(
                    25 + 3 * i,
                    14 - i * 2,
                    4,
                    3,
                    if i % 2 == 0 { GOLD } else { SKY },
                )
            }
            c.hand(29, 16);
            c.sparkle(37 + pulse, 3);
            c.sparkle(31, 4 + t % 3);
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Flight {
    pub from: usize,
    pub to: usize,
    pub age: f32,
    kind: HandoffKind,
}
impl Flight {
    pub fn new(
        team: &[Agent],
        from: Agent,
        to: Agent,
        age: f32,
        kind: HandoffKind,
    ) -> Option<Self> {
        if from == to || !(0.0..2.6).contains(&age) {
            return None;
        }
        Some(Self {
            from: team.iter().position(|a| *a == from)?,
            to: team.iter().position(|a| *a == to)?,
            age,
            kind,
        })
    }
    pub fn reacting(self, i: usize) -> bool {
        (self.from == i && self.age < 0.85) || (self.to == i && self.age > 1.12)
    }
    pub fn draw(self, mesh: &mut Mesh, origin: Pos2, team: &[Agent], centers: &[f32]) {
        let sign = if self.from < self.to { 1 } else { -1 };
        let x = |i: usize| (centers[i] / 2.).round() as i32;
        let start = x(self.from) + sign * 9;
        let end = x(self.to) - sign * 9;
        let mut c = Canvas {
            mesh,
            origin,
            coat: coat(team[self.from]),
        };
        if self.age < 0.85 {
            c.hand(start, if self.age < 0.30 { 16 } else { 11 });
            if self.age > 0.35 {
                c.sparkle(start + sign * 4, 8)
            }
        }
        if self.age < 1.6 {
            let u = ((self.age - 0.3) / 1.3).clamp(0., 1.);
            let at = |v: f32| {
                (
                    (start as f32 + (end - start) as f32 * v).round() as i32,
                    (13. - 40. * v * (1. - v)).round() as i32,
                )
            };
            let (px, py) = at(u);
            for n in 1..4 {
                if u > 0.06 * n as f32 {
                    let (tx, ty) = at(u - 0.06 * n as f32);
                    c.block(tx, ty, 1, 1, c.coat)
                }
            }
            c.stamp(
                px - 4,
                py - 2,
                if self.kind == HandoffKind::Assignment {
                    "yyy....../yyyyyyyyy/ywwwwwwwy/yyyyyyyyy/yyyyyyyyy"
                } else if self.kind == HandoffKind::Result {
                    "wwwwwww/wwwwwgw/wgwwgww/wwggwww/wwwwwww"
                } else if sign == 1 {
                    "ww......./.wwwww.../..wwwwwww/.aabbb.../..b......"
                } else {
                    ".......ww/...wwwww./wwwwwww../...bbbaa./......b.."
                },
            );
        }
        c.coat = coat(team[self.to]);
        if self.age > 1.12 && self.age < 1.65 {
            c.hand(end, 14)
        }
        if self.age >= 1.6 {
            let mid = x(self.to);
            if self.kind == HandoffKind::Result {
                let lift = (self.age * 6.) as i32 % 3;
                c.hand(mid - 9, 12 - lift);
                c.hand(mid + 9, 12 - lift);
                c.sparkle(mid - 13, 7 + lift);
                c.sparkle(mid + 13, 8 - lift);
                c.stamp(
                    mid - 4,
                    17,
                    "yyyyyyyyy/.yyyyyyy./..yyyyy../...yyy.../....y..../..yyyyy..",
                );
                return;
            }
            c.stamp(mid-6,16,"wwwwwwwwwwww/wbbbbbbbbbbw/wwwwwwwwwwww/wbbbbbbbwwww/wwwwwwwwwwww/wbbbbbbbbbbw/wwwwwwwwwwww");
            c.hand(mid - 6, 20);
            c.hand(mid + 6, 20);
            if self.age > 2.0 {
                c.stamp(mid + 9, 5, "....g/...gg/g.gg./ggg../.g...")
            }
        }
    }
}

// Positions live in the row's coordinate system. Each neighbour keeps enough
// space for an 88-point workstation if work starts halfway through a game.
#[derive(Clone, Copy, Default)]
pub(super) struct Walker {
    pub x: f32,
    pub distance: f32,
    pub direction: i32,
    pub walking: bool,
    last: Option<f64>,
}
impl Walker {
    pub fn advance(&mut self, now: f64, home: f32, range: f32, target: Option<f32>, animate: bool) {
        let dt = self
            .last
            .map_or(0., |last| (now - last).clamp(0., 0.1) as f32);
        if self.last.is_none() || !animate {
            self.x = home;
        }
        self.last = Some(now);
        self.x = self.x.clamp(home - range, home + range);
        let goal = target.unwrap_or(self.x).clamp(home - range, home + range);
        let delta = goal - self.x;
        let step = delta.clamp(-dt * 86., dt * 86.);
        self.x += step;
        self.distance += step.abs();
        self.walking = animate && (goal - self.x).abs() > 0.5;
        if self.walking {
            self.direction = if delta < 0. { -1 } else { 1 };
        }
    }
    pub fn stride(self, mesh: &mut Mesh, rect: Rect, a: Agent) {
        let frame = (self.distance / 4.) as usize % 8;
        let swing = [0, 1, 2, 1, 0, -1, -2, -1][frame];
        let lift = [0, 1, 2, 1][frame % 4];
        let mut c = Canvas {
            mesh,
            origin: rect.min,
            coat: coat(a),
        };
        for v in &mut c.mesh.vertices {
            v.pos.y -= 2. + lift as f32;
            if self.direction < 0 {
                v.pos.x = 2. * rect.center().x - v.pos.x
            }
        }
        for side in [-1, 1] {
            let foot = 22 + side * (3 + swing);
            let y = if (frame < 4) == (side < 0) {
                22 - lift / 2
            } else {
                22
            };
            c.stamp(foot - 2, y, "kaak/kaaa");
            c.hand(22 + side * 6 - swing, 19 - lift / 2 + side * swing / 2);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Sport {
    Catch,
    Football,
    Frisbee,
    Volleyball,
}
impl Sport {
    pub fn label(self) -> &'static str {
        match self {
            Self::Catch => "Playing catch",
            Self::Football => "Playing football",
            Self::Frisbee => "Throwing a frisbee",
            Self::Volleyball => "Playing volleyball",
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Game {
    pub left: usize,
    pub sport: Sport,
    pub started: Option<f64>,
}
impl Game {
    pub fn includes(self, i: usize) -> bool {
        i == self.left || i == self.left + 1
    }
    pub fn target(self, i: usize, step: f32) -> f32 {
        let gap = match self.sport {
            Sport::Football => 176.,
            Sport::Catch => 132.,
            Sport::Frisbee => 196.,
            Sport::Volleyball => 148.,
        };
        step * (self.left + 1) as f32 + if i == self.left { -gap / 2. } else { gap / 2. }
    }
    pub fn draw(self, mesh: &mut Mesh, origin: Pos2, team: &[Agent], centers: &[f32], now: f64) {
        let Some(started) = self.started else { return };
        let time = (now - started) as f32;
        let pass = time / 1.25;
        let phase = pass.fract();
        let u = ((phase - 0.12) / 0.8).clamp(0., 1.);
        let progress = if pass as usize % 2 == 0 { u } else { 1. - u };
        let mut c = Canvas {
            mesh,
            origin,
            coat: coat(team[self.left]),
        };
        let left = (centers[self.left] / 2.).round() as i32 + 9;
        let right = (centers[self.left + 1] / 2.).round() as i32 - 9;
        let arc = 4. * u * (1. - u);
        let x = left + ((right - left) as f32 * progress).round() as i32;
        for (side, hand, agent) in [(1, left, self.left), (-1, right, self.left + 1)] {
            c.coat = coat(team[agent]);
            let near = (x - hand).abs() < 5;
            match self.sport {
                Sport::Football => {
                    let kick = if near { 3 } else { 0 };
                    c.stamp(
                        hand - 2 - side * (4 - kick),
                        21 - kick / 3,
                        ".aa./kaak/kkkk",
                    );
                    c.hand(hand - side * 3, if near { 14 } else { 18 });
                }
                Sport::Volleyball => {
                    let y = if near { 10 } else { 15 };
                    c.hand(hand - side * 4, y + 1);
                    c.hand(hand, y);
                }
                _ => c.hand(hand, if near { 16 } else { 18 }),
            }
        }
        let y = match self.sport {
            Sport::Catch => 13. - 10. * arc,
            Sport::Football => 21. - 2. * (u * std::f32::consts::TAU).sin().abs(),
            Sport::Frisbee => 13. - 4. * arc,
            Sport::Volleyball => 8. - 5. * arc,
        };
        let y = y.round() as i32;
        let art = match self.sport {
            Sport::Catch => ".yyy./ywppy/ypppy/yppyy/.yyy.",
            Sport::Football if (time * 10.) as i32 % 2 == 0 => ".www./wwkkw/wkkww/wwwwk/.kkw.",
            Sport::Football => ".wkw./kwwww/wwkkw/wwkkw/.www.",
            Sport::Frisbee => ".bbbbbbb./bwwwwwwwb/.bbbbbbb.",
            Sport::Volleyball => ".yyy./ywwby/ywbby/ybbwy/.yyy.",
        };
        c.stamp(
            x - if self.sport == Sport::Frisbee { 4 } else { 2 },
            y - 2,
            art,
        );
        if self.sport == Sport::Volleyball {
            let mid = (left + right) / 2;
            c.block(mid, 13, 1, 11, WHITE);
            c.block(mid - 1, 13, 3, 1, GOLD);
        }
        if phase > 0.92 {
            c.sparkle(x + 4, y - 3)
        }
    }
}

/// Only pair visible neighbours. A busy or sleeping teammate cancels the
/// match immediately, and the next match rotates to another eligible pair.
#[derive(Clone, Copy)]
pub(super) struct Playground {
    pub game: Option<Game>,
    pub next: f64,
    round: usize,
    cursor: usize,
}
impl Playground {
    pub fn new(now: f64) -> Self {
        Self {
            game: None,
            next: now + 4.,
            round: 0,
            cursor: 0,
        }
    }
    pub fn update(&mut self, now: f64, ready: &[bool]) {
        let eligible = |i: usize| ready.get(i) == Some(&true) && ready.get(i + 1) == Some(&true);
        if let Some(game) = self.game {
            if !eligible(game.left) || game.started.is_some_and(|at| now - at >= 5.) {
                self.game = None;
                self.next = now + 10.;
            }
        } else if now >= self.next {
            let count = ready.len().saturating_sub(1);
            if let Some(i) = (0..count)
                .map(|n| (self.cursor + n) % count)
                .find(|&i| eligible(i))
            {
                let sport = [
                    Sport::Catch,
                    Sport::Football,
                    Sport::Frisbee,
                    Sport::Volleyball,
                ][self.round % 4];
                self.game = Some(Game {
                    left: i,
                    sport,
                    started: None,
                });
                self.cursor = i + 1;
                self.round += 1;
            } else {
                self.next = now + 3.
            }
        }
    }
}
