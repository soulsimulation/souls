//! Once round a held point (#7374): the legs of a move that goes round its contact (`replica::moves::Round`). The
//! hand keeps hold of the point; this skill takes the body round it, a step a tick, by the controller's inputs alone,
//! so the world's mover decides each step as it decides a walk's: support, walls, forbidden ground and other bodies'
//! room all hold, and nothing is placed.
//!
//! - **Where it goes round.** The world gives the point, from the body's feet on the level, at the instant of
//!   contact (`sim::forms`). The body goes round it at the distance it stood, with the point on the round's side as
//!   it goes (the side rule of `sim::moves::Reach::side`), at the speed that takes it once round in the round's length.
//! - **On the circle.** Each step is along the circle's tangent where the body stands, plus a pull back to the
//!   circle for whatever the mover took off it.
//! - **Done** once the body has gone a whole turn round the point, measured from where it stood each tick.
//! - **Blocked.** When the mover takes the body less than a quarter of the way asked for [`STUCK`] steps running (a
//!   wall, an edge, someone in the way), it ends `round-blocked`, the body where it stood. Off the circle by more than
//!   [`DRIFT`] (pushed away from what the hand holds), it ends `out-of-reach`.
//!
//! Integers only, as every skill (K14).

use replica::bodies::{Class, SkillShape, Want};
use replica::encode::Name;
use replica::host::{Host, Progress, Skill};
use replica::moves::Turn;
use replica::pose::{ControllerInput, Mode, Vec3};
use replica::time::Micros;

/// A whole turn, µrad.
pub const TURN: i64 = 6_283_185;
/// Steps running that went less than a quarter of the way asked before the round ends `round-blocked`.
pub const STUCK: u32 = 4;
/// How far off its circle the body may be taken before the round ends `out-of-reach`, µm.
pub const DRIFT: i64 = 200_000;
/// The nearest a body goes round a point, µm: nearer, it stands on it.
pub const NEAREST: i64 = 100_000;

/// The legs of one round (see the module).
pub struct Round {
    /// From the body's feet to the point, on the level (x, z), µm, at contact.
    pub offset: [i64; 2],
    pub side: Turn,
    /// Once round, µs.
    pub length: Micros,
    centre: Option<[i64; 2]>,
    radius: i64,
    speed: i64,
    last: Option<([i64; 2], Micros)>,
    swept: i64,
    stuck: u32,
}

impl Round {
    pub fn new(offset: [i64; 2], side: Turn, length: Micros) -> Round {
        Round {
            offset,
            side,
            length,
            centre: None,
            radius: 0,
            speed: 0,
            last: None,
            swept: 0,
            stuck: 0,
        }
    }

    /// How far round it has gone, µrad.
    pub fn swept(&self) -> i64 {
        self.swept
    }
}

fn name(t: &str) -> Name {
    Name::new(t).unwrap_or_else(|| unreachable!("a fixed name"))
}

fn len(d: [i64; 2]) -> i64 {
    let n = i128::from(d[0]).pow(2) + i128::from(d[1]).pow(2);
    i64::try_from(n.isqrt()).unwrap_or(i64::MAX)
}

fn stand(host: &mut dyn Host) {
    host.control(ControllerInput {
        velocity: Vec3::ZERO,
        mode: Mode::Surface,
    });
}

impl Skill for Round {
    fn shape(&self) -> SkillShape {
        SkillShape {
            name: name("souls:round"),
            claims: vec![Want::All(Class::Locomotion)],
            blocks: Vec::new(),
            cancelled_by: vec![Class::Locomotion],
        }
    }

    fn step(&mut self, host: &mut dyn Host) -> Progress {
        let body = host.body();
        let Some(me) = host.read(body) else {
            return Progress::Failed(name("souls:body-gone"));
        };
        let (p, now) = ([me.position.x, me.position.z], host.now());
        let c = match self.centre {
            Some(c) => c,
            None => {
                let c = [p[0] + self.offset[0], p[1] + self.offset[1]];
                self.radius = len(self.offset);
                if self.radius < NEAREST || self.length <= 0 {
                    stand(host);
                    return Progress::Failed(name("round-blocked"));
                }
                // Once round in its length: 2πr µm in `length` µs.
                self.speed = i64::try_from(
                    i128::from(self.radius) * i128::from(TURN) / i128::from(self.length),
                )
                .unwrap_or(i64::MAX);
                self.centre = Some(c);
                c
            }
        };
        let d = [p[0] - c[0], p[1] - c[1]];
        let r = len(d);
        if (r - self.radius).abs() > DRIFT || r == 0 {
            stand(host);
            return Progress::Failed(name("out-of-reach"));
        }
        // Going along `sign * (-d.z, d.x)`, the point lies on the right for +1 and the left for -1 (cross > 0 is the right).
        let sign: i64 = match self.side {
            Turn::Left => -1,
            Turn::Right => 1,
        };
        if let Some((q, then)) = self.last {
            let a = [q[0] - c[0], q[1] - c[1]];
            let cross = i128::from(a[0]) * i128::from(d[1]) - i128::from(a[1]) * i128::from(d[0]);
            let under = i128::from(len(a)) * i128::from(r);
            if under > 0 {
                let turned = i64::try_from(cross * 1_000_000 / under).unwrap_or(0);
                self.swept += turned * sign;
            }
            let moved = len([p[0] - q[0], p[1] - q[1]]);
            let asked = i64::try_from(
                i128::from(self.speed) * i128::from(now.saturating_sub(then)) / 1_000_000,
            )
            .unwrap_or(i64::MAX);
            self.stuck = if asked > 0 && moved * 4 < asked {
                self.stuck + 1
            } else {
                0
            };
            if self.stuck >= STUCK {
                stand(host);
                return Progress::Failed(name("round-blocked"));
            }
        }
        if self.swept >= TURN {
            stand(host);
            return Progress::Done;
        }
        self.last = Some((p, now));
        // Along the tangent, and back toward the circle by what it is off, in a quarter of a second.
        let pull = (self.radius - r) * 4;
        let v = |t: i64, u: i64| {
            i64::try_from(
                (i128::from(self.speed) * i128::from(t) + i128::from(pull) * i128::from(u))
                    / i128::from(r),
            )
            .unwrap_or(0)
        };
        host.control(ControllerInput {
            velocity: Vec3 {
                x: v(-sign * d[1], d[0]),
                y: 0,
                z: v(sign * d[0], d[1]),
            },
            mode: Mode::Surface,
        });
        Progress::Going
    }
}
