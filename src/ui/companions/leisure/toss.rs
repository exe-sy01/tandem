//! A released flick has three phases: free flight, a rolling bounce and recovery.
use super::*;
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy)]
pub(super) struct Toss {
    height: f32,
    direction: f32,
}

impl Lift {
    pub(in crate::ui::companions) fn launch(
        &mut self,
        now: f64,
        velocity: Vec2,
        screen: Rect,
        ledge: f32,
    ) -> Option<f32> {
        let speed = velocity.x.abs();
        if speed < 540. {
            return None;
        }
        let direction = velocity.x.signum();
        let power = ((speed - 540.) / 1600.).clamp(0., 1.);
        let height = (58. + power * 78. - velocity.y * 0.055)
            .clamp(44., 184.)
            .min((self.at.y.min(ledge) - screen.top() - 32.).max(0.));
        self.toss = Some(Toss { height, direction });
        self.released = Some(now);
        self.fall = (0.42 + power * 0.23 + (ledge - self.at.y).abs().sqrt() * 0.009).min(0.86);
        Some(self.at.x + direction * (speed * 0.39).min(screen.width()))
    }

    pub(in crate::ui::companions) fn flying(self) -> bool {
        self.toss.is_some()
    }

    pub(in crate::ui::companions) fn reaction(self, now: f64, x: f32, to: f32) -> Option<Reaction> {
        self.toss?;
        let age = (now - self.released?) as f32;
        let delay = ((x - self.at.x).abs() / 1100.).min(self.fall * 0.8);
        let time = age - delay;
        let impact = age - self.fall;
        if impact >= 0. && impact < 0.83 {
            return Some(Reaction::Cheer(impact));
        }
        if (0.0..0.42).contains(&time) {
            let below = (x - self.at.x) * (x - to) < 0.;
            return Some(Reaction::Startle(time, below));
        }
        None
    }
}

#[derive(Clone, Copy)]
pub(in crate::ui::companions) enum Reaction {
    Startle(f32, bool),
    Cheer(f32),
}
impl Reaction {
    pub(in crate::ui::companions) fn draw(self, mesh: &mut Mesh, rect: Rect, a: Agent, idle: bool) {
        let mut c = Canvas {
            mesh,
            origin: rect.min,
            coat: coat(a),
        };
        match self {
            Self::Startle(t, below) => {
                let wave = (PI * t / 0.42).sin();
                if idle {
                    for v in &mut c.mesh.vertices {
                        if below {
                            v.pos.y += (rect.bottom() - 2. - v.pos.y) * 0.42 * wave;
                        } else {
                            v.pos.y -= 7. * wave;
                        }
                    }
                    for side in [-1, 1] {
                        c.hand(22 + side * 8, 17 - (wave * 6.) as i32);
                    }
                }
                c.stamp(34, 5 - (wave * 3.) as i32, "yy/yy/yy/yy/../yy");
            }
            Self::Cheer(t) => {
                let beat = ((t * 3.6) % 1. * PI).sin();
                if idle {
                    for v in &mut c.mesh.vertices {
                        v.pos.y -= 4. * beat;
                    }
                    let offset = 2 + (beat * 5.) as i32;
                    c.hand(22 - offset, 17);
                    c.hand(22 + offset, 17);
                }
                if beat < 0.65 {
                    c.sparkle(34, 6);
                } else {
                    c.sparkle(10, 8);
                }
            }
        }
    }
}

impl Toss {
    pub(super) fn draw(self, lift: Lift, a: Agent, to: Pos2, age: f32, ppp: f32) -> Mesh {
        let u = (age / lift.fall).clamp(0., 1.);
        let impact = (age - lift.fall).max(0.);
        let roll = (impact / 0.44).min(1.);
        let eased = 1. - (1. - roll).powi(2);
        let distance = to.x - lift.at.x;
        let runout = distance.signum() * (distance.abs() * 0.26).min(68.);
        let x = lift.at.x + (distance - runout) * u + runout * eased;
        let y = lift.at.y + (to.y - lift.at.y) * u - 4. * self.height * u * (1. - u);
        let center = pos2(x, y);
        let mut mesh = scene(
            Rect::from_center_size(center, vec2(88., 50.)),
            ppp,
            a,
            Pose::Idle,
            0,
            false,
            false,
            false,
            0,
            false,
        );
        // Rotate about the sprite, keeping its lowest pixel on the ledge between bounces.
        let bounds = mesh.calc_bounds();
        let pivot = bounds.center();
        let (s, c) = (self.direction * TAU * (u + eased)).sin_cos();
        let bounce = (roll * TAU).sin().abs() * 17. * (1. - roll);
        let squash = (1. - impact / 0.09).max(0.) * if u >= 1. { 0.28 } else { 0. };
        let radius = 0.5 * (bounds.width() * s.abs() + bounds.height() * c.abs());
        let floor = y + 23. - bounce;
        for v in &mut mesh.vertices {
            let d = v.pos - pivot;
            v.pos = pos2(
                x + (c * d.x - s * d.y) * (1. + squash * 0.5),
                floor - (radius - s * d.x - c * d.y) * (1. - squash),
            );
        }
        let mut fx = Canvas {
            mesh: &mut mesh,
            origin: center - vec2(44., 25.),
            coat: coat(a),
        };
        if u < 1. {
            let dir = self.direction as i32;
            for j in 0..3 {
                let length = 3 + ((age * 30.) as i32 + j) % 4;
                fx.block(
                    22 - dir * (12 + j % 2 * 3) - length / 2,
                    10 + j * 3,
                    length,
                    1,
                    if j == 1 { WHITE } else { fx.coat },
                );
            }
        } else if roll < 1. {
            for side in [-1, 1] {
                fx.stamp(
                    21 + side * (8 + (roll * 8.) as i32),
                    21 - (roll * 4.) as i32,
                    ".ww/www",
                );
            }
        } else {
            let angle = (impact - 0.44) * 10.;
            for i in 0..3 {
                let phase = angle + TAU * i as f32 / 3.;
                fx.sparkle(
                    22 + (phase.cos() * 11.) as i32,
                    4 + (phase.sin() * 2.) as i32,
                );
            }
        }
        mesh
    }
}
