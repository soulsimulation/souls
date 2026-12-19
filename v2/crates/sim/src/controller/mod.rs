//! The controller (Engine v2 B1, #2680): the only way a body is moved or posed. It holds every body's mover state
//! (N6's `mover::Body`) privately, so nothing else can move one, and it is the one caller of the mover.
//!
//! - **Claims, one driver per resource.** A driver is a claim on a body's resources, made with T9's own rules
//!   (`replica::bodies`, `v2/docs/bodies.md` rules 2 to 4): a second driver asking for a held resource is refused by
//!   T9's name (`resource-held`, `resource-blocked`), and the first driver's input stands. So a body can walk, carry
//!   and talk at once, each under its own driver. A driver is a skill, through the host (`crate::host::hand_on`), or a
//!   script (`v2/tools/body-script`).
//! - **One input type for every family** ([`Input`]): a velocity in three dimensions in the frame's axes and a
//!   movement mode (T4's `ControllerInput`), a facing, a stance, and one move per resource. Velocity, facing, mode
//!   and stance belong to the body's locomotion resources: only the driver holding all of them sets them. A move
//!   belongs to the resource it names. A family differs in how it answers: a body with no hands has no hand move.
//!   Anything else is refused as `resource-not-held` or `resource-missing`.
//! - **Neutral.** A resource no driver holds gets the neutral input: standing still, hands down (no move). Facing
//!   is kept. A neutral input never moves a body: its velocity is zero.
//! - **Logged when it changes.** A body's input enters the log only when it differs from the last one logged, so a
//!   body walking a straight line adds no record ([`Logged`]). The log holds inputs, not motion: the mover's motion
//!   samples are its own output.
//! - **In a slot (B3).** [`Controller::slot_in`] hands a body from its surface into a slot and [`Controller::stand`]
//!   back, for the driver holding its legs. A body in a slot is kept apart from those the tick steps, so it costs a
//!   tick nothing; it is visited only to log an input that changed.
//!
//! - **Carried across a link** (T9b #3120). A link names the move that crosses it (T4); the world turns a skill's
//!   `Host::cross` into a [`Track`] (`crate::host::carry`), and the controller carries the body along it, at most its
//!   speed times the tick, then stands it on the far node's surface. Velocity inputs wait meanwhile.
//! - **Gaze and voice** (B11 #2742). Where a body looks ([`Gaze`]: a node, a point or ahead) is part of its input,
//!   set by the driver holding its gaze resources and logged when it changes. Its voice carries one utterance at a
//!   time ([`Line`], [`Controller::say`]): a new one replaces the one under way or waits behind it, by the intent's
//!   `replace`, and each lasts its length, one timer. A tick lists the utterances it started ([`Stepped::said`]); the
//!   world resolves their hearers and writes them (`crate::speech`).
//! - **A dry run** ([`Controller::probe`]): what one step would do to a copy of a body, moving nothing. The world's
//!   geometry answers use it (is a straight walk clear?), so the mover has no caller but this module.
//!
//! - **The world's own carry** ([`Controller::carry`], T9c #3127): the world carries a body by its own rule, with no
//!   driver: N10's walk-out to the nearest legal point, at the body's speed, collision off. It is a [`Track`] with no
//!   link, stepped like a crossing.
//! - **Its ground** (#3225). Each body stands on dry ground, wading ground or water (`crate::gaits::Ground`); the
//!   step's surfaces are chosen by it ([`Controller::step_on_selected`]), so a body on one ground never walks onto
//!   another. Only a crossing changes it: a carry lands on dry ground unless the world named the ground it lands on
//!   ([`Controller::lands_on`], a shore). Off dry ground, the velocity asked is cut to that ground's gait
//!   (`crate::gaits::WADE`, `crate::gaits::SWIM`), whatever drives it.
//! - **Standing still is not stepped.** A body with no velocity asked, none of its own and no track is left as it is:
//!   the mover would leave it so.
//!
//! Not here: moves themselves and cancel rules (B2), gateway intents (lane I), drawing (lane V), and the transfer
//! records of a crossing (N6's `mover::cross`).

mod returning;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::gaits::Ground;
use crate::index::Index;
use crate::mover::{Body as Moved, Surface};
use replica::bodies::{Body as Claims, Class, Family, SkillShape};
use replica::effects::Refusal;
use replica::encode::{Name, Value};
use replica::ids::Id;
use replica::kinds::sizes::{Build, Size};
use replica::pose::{ControllerInput, Frame, HandOff, Mode, Owner, Pose, Quat, Support, Vec3};
use replica::time::Micros;

type R<T> = Result<T, Refusal>;

/// Why an act prepared off the clock is refused `edit.body-stale` at its commit (#8744), one sentence a cause, each with
/// the next step. An act may be checked against bodies anywhere in the world (every body of a size other than the
/// standard one), so no sentence says one is near, nor which body it is. This one: a body it was checked against is gone.
pub const BODY_LEFT: &str =
    "a body the act was checked against left the world while the act was prepared; next: ask again";
/// One came to where the act is checked against it, moved, or changed its size, its stance or its act.
pub const BODY_MOVED: &str = "a body the act is checked against came, moved, or changed its size, stance or act while \
                              the act was prepared; next: ask again";
/// One is where it was prepared, but the ground there does not hold it as it did: the ground differs, its height on it,
/// or the room over it.
pub const GROUND_CHANGED: &str = "a body the act is checked against no longer stands or fits on its ground as it did \
                                  when the act was prepared; next: ask again";

fn refuse<T>(name: &'static str, detail: impl Into<String>) -> R<T> {
    Err(Refusal {
        name,
        detail: detail.into(),
    })
}

/// A driver: the number of its claim on a body (T9's instance number), unique in the controller.
pub type Driver = u64;

/// How the body holds itself. Record numbers 1 stand, 2 sit, 3 lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stance {
    Stand,
    Sit,
    Lie,
}

/// Where a body looks: a node, a point in its frame (µm), or ahead. Record `{1: 1 ahead | 2 node | 3 point, 2: node or
/// [x, y, z]}`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gaze {
    Ahead,
    Node(Id),
    Point(Vec3),
}

impl Gaze {
    fn record(&self) -> Value {
        let (n, at) = match self {
            Gaze::Ahead => return Value::Map(BTreeMap::from([(1, Value::Uint(1))])),
            Gaze::Node(id) => (2, id.to_value()),
            Gaze::Point(p) => (3, Value::Array(vec![int(p.x), int(p.y), int(p.z)])),
        };
        Value::Map(BTreeMap::from([(1, Value::Uint(n)), (2, at)]))
    }
}

/// One utterance for a voice to carry: the reference its words are kept under, how long it lasts (from its words,
/// `replica::speech::length_of`), whether it replaces the one under way or waits behind it, and its reach (E13).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub words: Id,
    pub length: Micros,
    pub replace: bool,
    pub reach: replica::speech::Reach,
}

/// A body's voice: the utterance under way, until when, and those waiting, in order.
#[derive(Clone, Debug, Default)]
struct Voice {
    now: Option<(Line, Micros)>,
    waiting: VecDeque<Line>,
}

/// What a body is driven by: the same type for every family.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Input {
    /// µm a second, in the axes of the frame the body is in (T4 rule 11).
    pub velocity: Vec3,
    pub mode: Mode,
    /// The body's orientation in its frame.
    pub facing: Quat,
    pub stance: Stance,
    /// Where it looks: the gaze resources.
    pub gaze: Gaze,
    /// One move per resource, by resource name; a resource with none is at rest (B2 says what a move is).
    pub moves: BTreeMap<Name, Name>,
}

impl Input {
    /// The neutral input, facing `facing`: standing still, hands down.
    pub fn neutral(facing: Quat) -> Input {
        Input {
            velocity: Vec3::ZERO,
            mode: Mode::Surface,
            facing,
            stance: Stance::Stand,
            gaze: Gaze::Ahead,
            moves: BTreeMap::new(),
        }
    }

    /// The log record of this input for `body` at `at`: `{1: at, 2: body, 3: [vx, vy, vz], 4: [w, x, y, z],
    /// 5: mode, 6: stance, 7: [[resource, move], ...], 8: gaze}`, 7 left out when no resource has a move and 8 when it
    /// looks ahead.
    pub fn record(&self, at: Micros, body: Id) -> Value {
        let ints = |v: &[i64]| Value::Array(v.iter().map(|n| int(*n)).collect());
        let v = self.velocity;
        let mut m = BTreeMap::from([
            (1, int(at)),
            (2, body.to_value()),
            (3, ints(&[v.x, v.y, v.z])),
            (4, ints(&self.facing.parts())),
            (
                5,
                Value::Uint(match self.mode {
                    Mode::Surface => 1,
                }),
            ),
            (
                6,
                Value::Uint(match self.stance {
                    Stance::Stand => 1,
                    Stance::Sit => 2,
                    Stance::Lie => 3,
                }),
            ),
        ]);
        if !self.moves.is_empty() {
            let moves = self
                .moves
                .iter()
                .map(|(r, mv)| Value::Array(vec![Value::Text(r.clone()), Value::Text(mv.clone())]))
                .collect();
            m.insert(7, Value::Array(moves));
        }
        if self.gaze != Gaze::Ahead {
            m.insert(8, self.gaze.record());
        }
        Value::Map(m)
    }

    /// The bytes of [`Input::record`] (T0's encoding), written straight from the input: the same bytes as
    /// `encode(&self.record(at, body))`, without building the record a body a tick (#3213).
    pub fn bytes(&self, at: Micros, body: Id) -> Vec<u8> {
        // A gaze other than ahead (field 8, gaze and voice) is rare: the general encoder writes that record.
        if self.gaze != Gaze::Ahead
            && let Ok(bytes) = replica::encode::encode(&self.record(at, body))
        {
            return bytes;
        }
        let mut out = Vec::with_capacity(96);
        head(&mut out, 5, if self.moves.is_empty() { 6 } else { 7 });
        head(&mut out, 0, 1);
        int_bytes(&mut out, at);
        head(&mut out, 0, 2);
        head(&mut out, 4, 2);
        head(&mut out, 2, 16);
        out.extend_from_slice(&body.scope().0);
        head(&mut out, 0, body.counter());
        head(&mut out, 0, 3);
        head(&mut out, 4, 3);
        let v = self.velocity;
        for n in [v.x, v.y, v.z] {
            int_bytes(&mut out, n);
        }
        head(&mut out, 0, 4);
        head(&mut out, 4, 4);
        for n in self.facing.parts() {
            int_bytes(&mut out, n);
        }
        head(&mut out, 0, 5);
        head(
            &mut out,
            0,
            match self.mode {
                Mode::Surface => 1,
            },
        );
        head(&mut out, 0, 6);
        head(
            &mut out,
            0,
            match self.stance {
                Stance::Stand => 1,
                Stance::Sit => 2,
                Stance::Lie => 3,
            },
        );
        if !self.moves.is_empty() {
            head(&mut out, 0, 7);
            head(&mut out, 4, self.moves.len() as u64);
            for (r, mv) in &self.moves {
                head(&mut out, 4, 2);
                for t in [r.as_str(), mv.as_str()] {
                    head(&mut out, 3, t.len() as u64);
                    out.extend_from_slice(t.as_bytes());
                }
            }
        }
        out
    }
}

/// T0's head of an item: major type `major`, argument `arg`, in the shortest form (as `replica::encode` writes it).
fn head(out: &mut Vec<u8>, major: u8, arg: u64) {
    let m = major << 5;
    if arg < 24 {
        out.push(m | arg as u8);
    } else if let Ok(a) = u8::try_from(arg) {
        out.extend([m | 24, a]);
    } else if let Ok(a) = u16::try_from(arg) {
        out.push(m | 25);
        out.extend(a.to_be_bytes());
    } else if let Ok(a) = u32::try_from(arg) {
        out.push(m | 26);
        out.extend(a.to_be_bytes());
    } else {
        out.push(m | 27);
        out.extend(arg.to_be_bytes());
    }
}

/// An integer as [`int`] makes it, written.
fn int_bytes(out: &mut Vec<u8>, n: i64) {
    match u64::try_from(n) {
        Ok(u) => head(out, 0, u),
        Err(_) => head(out, 1, n.unsigned_abs() - 1),
    }
}

fn int(n: i64) -> Value {
    match u64::try_from(n) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(n.unsigned_abs() - 1),
    }
}

/// A body standing this near what it would turn to face, µm, keeps its facing: it is on it ([`facing_toward`]).
pub const FACE_NEAR: i64 = 100_000;

/// The facing (its +x turned on the level) of a body standing at `at` that faces `to`, both in its frame, µm; none
/// within [`FACE_NEAR`] of it. The one rule for a body turning to what it came to (0.135): a walk's end at a thing or
/// another Soul (worldd's `Bodies::face`) and a form's walk to its stand point (`crate::forms`).
pub fn facing_toward(at: Vec3, to: Vec3) -> Option<Quat> {
    let d = [to.x - at.x, to.z - at.z];
    if i128::from(d[0]).pow(2) + i128::from(d[1]).pow(2) <= i128::from(FACE_NEAR).pow(2) {
        return None;
    }
    crate::activity::carry::yaw_toward(d).ok()
}

/// One part of an input, set by the driver that holds its resources.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// Velocity and mode: the locomotion resources.
    Velocity(Vec3, Mode),
    /// Facing: the locomotion resources.
    Facing(Quat),
    /// Stance: the locomotion resources.
    Stance(Stance),
    /// A move for the named resource, or none (at rest).
    Move(Name, Option<Name>),
    /// Where it looks: the gaze resources.
    Gaze(Gaze),
}

/// An input record in the log: when, whose, and its bytes (T0's encoding of [`Input::record`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Logged {
    pub at: Micros,
    pub body: Id,
    pub bytes: Vec<u8>,
}

/// What one tick of the controller did: the mover's motion samples, and the bodies whose step was refused (each
/// refused alone; the others stepped).
#[derive(Debug, Default)]
pub struct Stepped {
    pub samples: Vec<HandOff>,
    pub refused: Vec<(Id, Refusal)>,
    /// The utterances started this tick, in body order, with when each ends: the world resolves their hearers and
    /// writes them (`crate::speech`).
    pub said: Vec<(Id, Line, Micros)>,
}

/// A spot along a link's end a crossing may land on instead of its track's end (#6263, #7549): where the body stands,
/// in the frame of the node it lands on, and the same point as the track's line ends at it, in the line's frame. They
/// differ only for a crossing that lands at a point of its own ([`Track::arrive`]) on another floor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EndSpot {
    pub stand: Vec3,
    pub line: Vec3,
}

/// A carry across a link by its move (T9b #3120), or by the world's own rule (N10's walk-out): a line to follow at a
/// speed, then standing on a node's surface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Track {
    /// The link crossed; none for the world's own carry.
    pub link: Option<Id>,
    /// The points left to follow, µm, in the frame of the node the body stands on when it begins.
    pub line: Vec<Vec3>,
    /// µm a second.
    pub speed: i64,
    /// The node it stands on at the end.
    pub to: Id,
    /// Where on `to` it stands (that node's frame) when the line is in another frame; else the line's last point.
    pub arrive: Option<Vec3>,
    /// Whether the carry waits at its end, for at most [`LANDING_WAIT`] ticks, while another body stands where it
    /// lands (#4215): a link not taken in turns, whose far end nobody keeps clear, and one taken in turns (#6263), which
    /// [`Controller::hold_along`] holds for good instead.
    pub hold: bool,
}

/// A short straight move of a body's root by a time, with no driver (P4d, 28 Nov): a sit onto its seat over its
/// start-up, a step off a seat, a sit cut short back to where it began. The world carries it from where it is when the
/// glide begins to `to` (the frame it stands in), eased: at a fraction `u` of the time from `from_at` to `by`, `u² (3 -
/// 2u)` of the way (it starts and stops without a jerk, and the page plays its clip straight over it). It is at `to`
/// from the step that reaches `by`. With `land`, it is then stood on that node's surface, as a track's end stands it;
/// without, it stays there, still the world's, until the body is handed into a slot or another glide replaces it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glide {
    pub to: Vec3,
    pub from_at: Micros,
    pub by: Micros,
    pub land: Option<Id>,
}

impl Glide {
    /// Where the glide has the body after the step that ends at `t`, from `from` through each of `via`'s points to `to`
    /// (#7373): `from` and `via` and `to` as one line, the body as far along it as [`Glide::at`] would have it along a
    /// straight line of that length; [`Glide::at`] itself when `via` is empty.
    pub fn along(&self, from: Vec3, via: &[Vec3], t: Micros) -> Vec3 {
        if via.is_empty() {
            return self.at(from, t);
        }
        let mut pts = Vec::with_capacity(via.len() + 2);
        pts.push(from);
        pts.extend_from_slice(via);
        pts.push(self.to);
        let lens: Vec<i64> = pts
            .windows(2)
            .map(|w| i64::try_from(dist2(w[0], w[1]).isqrt()).unwrap_or(i64::MAX))
            .collect();
        let total: i64 = lens.iter().fold(0i64, |a, b| a.saturating_add(*b));
        // How far along: a straight glide of the line's length from 0, read on its x.
        let straight = Glide {
            to: Vec3::new(total, 0, 0),
            ..*self
        };
        let mut left = straight.at(Vec3::ZERO, t).x;
        for (w, &len) in pts.windows(2).zip(&lens) {
            if left <= len {
                let f = |a: i64, b: i64| {
                    a + i64::try_from(i128::from(b - a) * i128::from(left) / i128::from(len.max(1)))
                        .unwrap_or(0)
                };
                return Vec3::new(f(w[0].x, w[1].x), f(w[0].y, w[1].y), f(w[0].z, w[1].z));
            }
            left -= len;
        }
        self.to
    }

    /// Where the glide has the body after the step that ends at `t`, from `from`: `from + (to - from) * (3k²n - 2k³) /
    /// n³` on each axis, `k` the time since `from_at` and `n` the glide's length, in whole µs, rounded toward zero;
    /// exactly `to` once `k >= n` (and for a glide of no length).
    fn at(&self, from: Vec3, t: Micros) -> Vec3 {
        let mut n = i128::from(self.by.saturating_sub(self.from_at));
        let mut k = i128::from(t.saturating_sub(self.from_at)).max(0);
        if n <= 0 || k >= n {
            return self.to;
        }
        // A glide of more than 2^30 µs (18 minutes; none the world makes) is timed coarser so n³ stays in range.
        let shift = (128 - n.leading_zeros()).saturating_sub(30);
        (n, k) = ((n >> shift).max(1), k >> shift);
        // k < n here, so the eased part k²(3n - 2k) is within [0, n³].
        let s = k * k * (3 * n - 2 * k);
        let n3 = n * n * n;
        let part = |a: i64, b: i64| {
            let d = i128::from(b) - i128::from(a);
            // Exact while d·s fits; else by a 30-bit fraction of the way.
            let off = d
                .checked_mul(s)
                .map_or_else(|| (d * ((s << 30) / n3)) >> 30, |ds| ds / n3);
            (i128::from(a) + off) as i64
        };
        Vec3::new(
            part(from.x, self.to.x),
            part(from.y, self.to.y),
            part(from.z, self.to.z),
        )
    }
}

/// How long a line is from `from` through each of `line`'s points, µm.
fn line_len(from: Vec3, line: &[Vec3]) -> i64 {
    let mut at = from;
    let mut len = 0i128;
    for &p in line {
        len += dist2(at, p).isqrt();
        at = p;
    }
    i64::try_from(len).unwrap_or(i64::MAX)
}

fn dist2(a: Vec3, b: Vec3) -> i128 {
    let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
    d(a.x, b.x) + d(a.y, b.y) + d(a.z, b.z)
}

fn landing(surfaces: &BTreeMap<Id, Surface>, node: Id, body: &Moved, at: Vec3) -> R<Moved> {
    let Some(on) = surfaces.get(&node) else {
        return refuse("no-surface", replica::world_model::show(node));
    };
    on.land(body, at)
}

impl Track {
    /// Lands it on `spot` instead: its line ends there and, when it has a point of its own to stand on, that is there too,
    /// the same place in each one's frame, so the last stretch of the line leads to where it stands (#7549).
    pub fn land_on(&mut self, spot: EndSpot) {
        if let Some(e) = self.line.last_mut() {
            *e = spot.line;
        }
        if let Some(e) = self.arrive.as_mut() {
            *e = spot.stand;
        }
    }

    /// One tick's position along the remaining line, using the controller's exact integer
    /// steps. Consumes reached points, without changing a body or admitting its landing.
    /// Admission may step a cloned track to check the positions the controller will execute.
    pub fn step_position(&mut self, from: Vec3, dt: Micros) -> R<Vec3> {
        self.step_line(from, dt, false)
    }

    fn step_line(&mut self, from: Vec3, dt: Micros, stop_at_turn: bool) -> R<Vec3> {
        if dt <= 0 {
            return refuse("tick-not-positive", format!("{dt} µs"));
        }
        let mut reach = i128::from(self.speed) * i128::from(dt) / 1_000_000;
        let mut p = from;
        while let Some(&next) = self.line.first() {
            let d = dist2(p, next).isqrt();
            if d <= reach {
                reach -= d;
                p = next;
                self.line.remove(0);
                if stop_at_turn && p != from {
                    break;
                }
                continue;
            }
            let part = |a: i64, b: i64| a + (i128::from(b - a) * reach / d) as i64;
            p = Vec3::new(part(p.x, next.x), part(p.y, next.y), part(p.z, next.z));
            break;
        }
        Ok(p)
    }

    /// One tick along the line, at most speed times `dt`: `true` once the body stands on `to`'s surface.
    fn advance(
        &mut self,
        body: &mut Moved,
        surfaces: &BTreeMap<Id, Surface>,
        dt: Micros,
        returning: bool,
    ) -> R<bool> {
        // Check the actual destination before consuming even the first
        // waypoint. The line and the landing can be in different frames.
        let end = self
            .arrive
            .or_else(|| self.line.last().copied())
            .unwrap_or(body.pose.position);
        let mut landed = landing(surfaces, self.to, body, end)?;
        let p = self.step_line(body.pose.position, dt, returning)?;
        let old = body.pose.position;
        let v = |a: i64, b: i64| ((i128::from(b - a) * 1_000_000) / i128::from(dt)) as i64;
        body.linear = Vec3::new(v(old.x, p.x), v(old.y, p.y), v(old.z, p.z));
        body.pose.position = p;
        if !self.line.is_empty() {
            return Ok(false);
        }
        landed.linear = body.linear;
        *body = landed;
        Ok(true)
    }
}

#[derive(Clone)]
struct Slot {
    build: Build,
    claims: Claims,
    moved: Moved,
    input: Input,
    logged: Option<Input>,
    /// Whether the input may differ from the one logged: set by every change, so an unchanged body costs no compare.
    touched: bool,
    track: Option<Track>,
    /// A recut in mid-crossing must not strand the body off its support.
    track_started: bool,
    trip: Option<Box<returning::Trip>>,
    /// The activity that installed the current stance track; ordinary replacements are unowned.
    track_activity: Option<Id>,
    /// Identity of this activity-owned installation, including identical replacements.
    track_generation: u64,
    /// How long its track's line was, µm, from where the body stood when it began (FOR-FABLE 8): how far along a link
    /// it is ([`Controller::crossing`]).
    track_len: i64,
    /// Ticks its carry has stood at the last point of its track, held while another body stands where it lands (#4215).
    landing: u32,
    /// A carry taken in turns (#6263): held at its end while its landing is taken, for at most [`HOLD_MAX`]; the
    /// other spots along the link's end it may land on instead ([`Controller::hold_along`]).
    along: Option<Vec<EndSpot>>,
    /// A crossing of an ordinary link (#7549): the spots along its link's end it lands on instead, the first free, when
    /// a body stands where it lands ([`Controller::land_along`]).
    ends: Vec<EndSpot>,
    /// Held at its track's end in the last step, a carry taken in turns whose landing is taken ([`Controller::held`]).
    held: bool,
    /// A carry taken in turns: the node it began on and its way back there, the line's points the other way and the
    /// point it began at ([`Controller::set_down`]).
    back: Option<(Id, Vec<Vec3>)>,
    voice: Voice,
    /// The ground it stands on (#3225), and the one its carry lands it on when the world named it.
    ground: Ground,
    lands: Option<Ground>,
    /// The glide under way, and where the body was when it began ([`Controller::glide`]).
    glide: Option<(Glide, Vec3)>,
    /// The points the glide passes through on its way to its end, in order (#7373: a line of holds climbed,
    /// [`Controller::glide_along`]); empty for a straight glide.
    glide_via: Vec<Vec3>,
    /// Where the world's carry of it out of a place it held lands it ([`Controller::carry_out`], #8584): the node and
    /// the point. It counts only while its track still lands there.
    out_to: Option<(Id, Vec3)>,
}

/// Immutable admission basis. Resource claims, input and crossing state are checked again before a change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildBasis {
    pub moved: Moved,
    pub build: Build,
    claims: Claims,
    input: Input,
    track: Option<Track>,
    gliding: bool,
    /// Where the world's own move under way lands it on dry ground, as [`Controller::dry_landings`] names it: the node
    /// and the point. A glide that lands (a step off a seat), or its carry out of a place it held
    /// ([`Controller::carry_out`]: a step down from a place it stood in, a climb out, #8584). None for a body the world
    /// is not moving so, or gliding to land nowhere.
    lands_dry: Option<(Id, Vec3)>,
}

impl BuildBasis {
    /// Where the world's own move under way lands this body on dry ground (#8572, #8584): the node and the point. Such a
    /// body stands on no triangle while it moves (a step off a seat, a step down from a place it stood in and a climb
    /// out all start inside the clearance round their thing), and is placed on that node's surface, as it is then,
    /// when it lands. So an edit places it at its landing, never at its point under way
    /// ([`crate::walk::town::RebindSurfaces::place`]).
    pub fn lands_dry(&self) -> Option<(Id, Vec3)> {
        self.lands_dry
    }
}

/// A captured admission basis and one opaque off-clock target-triangle certificate.
#[derive(Clone, Debug)]
pub struct PreparedRebind {
    pub before: BuildBasis,
    pub triangle: crate::mover::RebindTriangle,
}

/// A certificate's outcome (B12b): the rebinds to commit, or every guard held and a body only walked on.
#[derive(Debug)]
pub enum Certified {
    Ready(Vec<(BuildBasis, Moved)>),
    WalkedOn,
}

/// A checked same-surface cancellation, consumed only after the activity accepts departure.
pub struct TrackCancel {
    activity: Id,
    generation: u64,
    placed: Moved,
}

/// Bodies that move one thing together (#6300: a crew carrying a load): a tick moves all of a crew's bodies and
/// what they hold, or none of them. The controller steps a copy of each of a crew's bodies exactly as the tick would
/// (its own track, glide or mover step, [`Controller::step_jointly`]) and asks before any of them is kept.
pub trait Joint {
    /// The crews of the tick that ends at `at`: each by its key, with its bodies. A body named by two crews is the
    /// first's.
    fn crews(&mut self, at: Micros) -> Vec<(Id, Vec<Id>)>;
    /// An active leader can take a short way round a body with its crew before the walk
    /// input goes through the usual driver check, logging, mover and atomic admission.
    fn steer(
        &mut self,
        _: &Controller,
        _: &mut [(Id, Driver, ControllerInput)],
        _: Micros,
        _: &dyn Fn(Id) -> Option<Id>,
    ) {
    }
    /// A load can occupy space even when none of its crew is stepping.
    fn has_obstacles(&self) -> bool {
        false
    }
    /// Probe a non-member after the mover has applied the actual surface and track constraints.
    /// A crew may still have to stand, so an outsider must clear the currently occupied material.
    fn passes(&self, _: &Controller, _: [Moved; 2]) -> bool {
        true
    }
    /// Admit the entire crew and its load or stand them where they were. `path` gives both ends of this
    /// tick, including other walkers' proposed motion, prior crews' actual motion, and waiting crews at rest.
    /// The controller supplies the admitted builds and all bodies, including those in seats.
    fn admit(
        &mut self,
        key: Id,
        at: Micros,
        controller: &Controller,
        path: &dyn Fn(Id) -> Option<[Moved; 2]>,
    ) -> bool;
}

/// No crews: every body steps on its own ([`Controller::step_on_selected`]).
pub struct Alone;

impl Joint for Alone {
    fn crews(&mut self, _: Micros) -> Vec<(Id, Vec<Id>)> {
        Vec::new()
    }

    fn admit(
        &mut self,
        _: Id,
        _: Micros,
        _: &Controller,
        _: &dyn Fn(Id) -> Option<[Moved; 2]>,
    ) -> bool {
        true
    }
}

/// Every body's claims, input and mover state; the only way any of them is moved or posed.
#[derive(Default)]
pub struct Controller {
    /// Monotonic activity-track installation identity; never reused after body removal.
    track_generation: u64,
    bodies: BTreeMap<Id, Slot>,
    /// Bodies in a slot (a seat, B3): no mover, so a tick never visits them, unless their input changed (`woken`).
    rested: BTreeMap<Id, Slot>,
    woken: BTreeSet<Id>,
    /// The last driver number given.
    drivers: Driver,
    log: Vec<Logged>,
    /// The input log is not kept ([`Controller::forget_log`]).
    unlogged: bool,
    /// Where each body not being carried across a link stands, kept as the bodies move: "who is near" (N16). A body
    /// the world carries by its own rule (N10's walk-out) stays on its node, and in the index.
    near: Index,
    /// The bodies being carried across a link now, out of `near` while they cross (#6719: a walker still sees them,
    /// through their frames, [`Controller::crossers`]).
    crossing: BTreeSet<Id>,
    /// Carries taken in turns that ran out [`HOLD_MAX`], and ordinary crossings that ran out [`LANDING_WAIT`] with no
    /// free spot (#7549), landed on their track's end (#6263), each with its speed:
    /// stepped out of any body's room once they stand ([`Controller::landed_by_bound`]); the runner drops those left
    /// at its next tick.
    bounded: BTreeMap<Id, i64>,
}

/// Moves `body` from one of the controller's maps to the other, at rest in `pose`, for the driver steering it.
fn hand(
    from: &mut BTreeMap<Id, Slot>,
    to: &mut BTreeMap<Id, Slot>,
    body: Id,
    driver: Driver,
    at: Micros,
    pose: Pose,
) -> R<HandOff> {
    let into_slot = pose.support == Support::Slot;
    let Some(s) = from.get(&body) else {
        let not = if into_slot {
            "support-not-surface"
        } else {
            "support-not-slot"
        };
        return refuse(not, replica::world_model::show(body));
    };
    s.steers(driver)?;
    let Some(mut s) = from.remove(&body) else {
        unreachable!("found above")
    };
    s.moved.pose = pose;
    s.moved.linear = Vec3::ZERO;
    s.touched = true;
    s.glide = None;
    to.insert(body, s);
    let (from, to) = if into_slot {
        (Owner::Mover, Owner::Slot)
    } else {
        (Owner::Slot, Owner::Mover)
    };
    Ok(HandOff {
        node: body,
        at,
        from,
        to,
        pose,
        linear: Vec3::ZERO,
        angular: Vec3::ZERO,
    })
}

impl Slot {
    /// The voice's utterance ends when its time is up, and the next waiting one starts (B11), listed in `said`.
    fn speak(&mut self, id: Id, at: Micros, said: &mut Vec<(Id, Line, Micros)>) {
        if self.voice.now.as_ref().is_some_and(|(_, ends)| *ends <= at) {
            self.voice.now = None;
        }
        if self.voice.now.is_none()
            && let Some(line) = self.voice.waiting.pop_front()
        {
            let ends = at.saturating_add(line.length);
            said.push((id, line.clone(), ends));
            self.voice.now = Some((line, ends));
        }
    }

    /// Logs the input if it changed since it was last logged. A record of fixed shape and depth: written straight
    /// (`Input::bytes`), it cannot be refused.
    fn log(&mut self, id: Id, at: Micros, log: &mut Vec<Logged>) {
        if self.touched && self.logged.as_ref() != Some(&self.input) {
            log.push(Logged {
                at,
                body: id,
                bytes: self.input.bytes(at, id),
            });
            self.logged = Some(self.input.clone());
        }
        self.touched = false;
    }

    /// The parts `held` covered go back to neutral: locomotion to standing still, each resource's move to none.
    fn neutral(&mut self, held: &[Name]) {
        self.touched = true;
        let family = self.claims.family();
        let locomotion = family
            .resources
            .iter()
            .any(|r| r.class == Class::Locomotion && held.contains(&r.name));
        if locomotion {
            let facing = self.input.facing;
            let gaze = self.input.gaze;
            let moves = std::mem::take(&mut self.input.moves);
            self.input = Input {
                moves,
                gaze,
                ..Input::neutral(facing)
            };
        }
        if Self::covers(family, Class::Gaze, held) {
            self.input.gaze = Gaze::Ahead;
        }
        if Self::covers(family, Class::Voice, held) {
            self.voice = Voice::default();
        }
        if locomotion {
            self.release_crossing();
        }
        for r in held {
            self.input.moves.remove(r);
        }
    }

    /// Whether `held` names a resource of `class`.
    fn covers(family: &Family, class: Class, held: &[Name]) -> bool {
        family
            .resources
            .iter()
            .any(|r| r.class == class && held.contains(&r.name))
    }

    /// Whether `driver` holds a resource of `class` (`resource-missing` when the body has none).
    fn holds(&self, driver: Driver, class: Class) -> R<()> {
        let family = self.claims.family();
        let mut of = family
            .resources
            .iter()
            .filter(|r| r.class == class)
            .peekable();
        if of.peek().is_none() {
            return refuse(
                "resource-missing",
                format!("{} has no {class:?}", family.name.as_str()),
            );
        }
        if of.any(|r| self.claims.holder(&r.name) == Some(driver)) {
            return Ok(());
        }
        refuse(
            "resource-not-held",
            format!("{class:?} is not held by driver {driver}"),
        )
    }

    /// Whether `driver` holds every locomotion resource of the body.
    fn steers(&self, driver: Driver) -> R<()> {
        let family = self.claims.family();
        let mut legs = family
            .resources
            .iter()
            .filter(|r| r.class == Class::Locomotion)
            .peekable();
        if legs.peek().is_none() {
            return refuse(
                "resource-missing",
                format!("{} has no locomotion", family.name.as_str()),
            );
        }
        for r in legs {
            if self.claims.holder(&r.name) != Some(driver) {
                return refuse(
                    "resource-not-held",
                    format!("{} is not held by driver {driver}", r.name.as_str()),
                );
            }
        }
        Ok(())
    }
}

impl Controller {
    pub fn new() -> Controller {
        Controller::default()
    }

    /// Keeps no input log from now on (#2803): [`Controller::log`] stays empty. A served world keeps its inputs in its
    /// own log (K12) and never reads this one, which would otherwise grow with every changed input for the world's
    /// life; the tests and tools that read it keep it.
    pub fn forget_log(&mut self) {
        self.unlogged = true;
        self.log = Vec::new();
    }

    /// No bodies yet, kept in `near` (N16: `Index::fixed()` turns splitting off).
    pub fn with_index(near: Index) -> Controller {
        Controller {
            near,
            ..Controller::default()
        }
    }

    /// Adds a body of `family`, standing as the mover placed it, with the neutral input facing as it faces.
    pub fn add(&mut self, family: Family, moved: Moved) -> R<()> {
        self.add_built(family, moved, Build::STANDARD)
    }

    /// Adds an already admitted body, using the surfaces prepared for this exact class.
    pub fn add_built(&mut self, family: Family, moved: Moved, build: Build) -> R<()> {
        if self.get(moved.id).is_some() {
            return refuse("body-duplicate", replica::world_model::show(moved.id));
        }
        let moved = moved.with_height(build.height_mm);
        let input = Input::neutral(moved.pose.orientation);
        self.near.put_moved(&moved);
        self.bodies.insert(
            moved.id,
            Slot {
                build,
                claims: Claims::new(family),
                moved,
                input,
                logged: None,
                touched: true,
                track: None,
                track_activity: None,
                track_generation: 0,
                track_len: 0,
                track_started: false,
                trip: None,
                landing: 0,
                along: None,
                ends: Vec::new(),
                held: false,
                back: None,
                voice: Voice::default(),
                ground: Ground::Dry,
                lands: None,
                glide: None,
                glide_via: Vec::new(),
                out_to: None,
            },
        );
        Ok(())
    }

    /// Takes `body` out, its claims, input and place among the near with it (a retirement, K10 #2673).
    pub fn remove(&mut self, body: Id) -> bool {
        self.woken.remove(&body);
        self.near.remove_body(body);
        self.crossing.remove(&body);
        let was = self
            .bodies
            .remove(&body)
            .or_else(|| self.rested.remove(&body));
        was.is_some()
    }

    fn slot(&mut self, body: Id) -> R<&mut Slot> {
        if let Some(s) = self.rested.get_mut(&body) {
            self.woken.insert(body);
            return Ok(s);
        }
        match self.bodies.get_mut(&body) {
            Some(s) => Ok(s),
            None => refuse("body-unknown", replica::world_model::show(body)),
        }
    }

    fn get(&self, body: Id) -> Option<&Slot> {
        self.bodies.get(&body).or_else(|| self.rested.get(&body))
    }

    /// The body as the mover last left it, or as it sits in its slot.
    pub fn body(&self, body: Id) -> Option<&Moved> {
        self.get(body).map(|s| &s.moved)
    }

    /// The names of `body`'s family's resources of `class`, in its order (#7373: its legs and its hands, each a limb a
    /// line of holds' contacts name).
    pub fn limbs(&self, body: Id, class: Class) -> Vec<Name> {
        self.get(body).map_or_else(Vec::new, |s| {
            s.claims
                .family()
                .resources
                .iter()
                .filter(|r| r.class == class)
                .map(|r| r.name.clone())
                .collect()
        })
    }

    /// The admitted build, retained separately from the mover's position.
    pub fn build(&self, body: Id) -> Option<Build> {
        self.get(body).map(|s| s.build)
    }

    /// Whether `body` may take `build` where only its height differs from the admitted one (#7427, a look's height):
    /// its class and hover, so its surfaces and its place, stay, and nothing moves. Refused `body-unknown` for a body
    /// not here and `body-change-class` for any other change, which goes through [`Controller::commit_build`].
    pub fn check_height(&self, body: Id, build: Build) -> R<()> {
        let Some(s) = self.get(body) else {
            return refuse("body-unknown", "no such body");
        };
        if (s.build.size, s.build.hover_mm, s.build.grip_mm)
            != (build.size, build.hover_mm, build.grip_mm)
        {
            return refuse(
                "body-change-class",
                "a height change keeps the class, hover and grip",
            );
        }
        Ok(())
    }

    /// Admits `build` checked by [`Controller::check_height`].
    pub fn admit_height(&mut self, body: Id, build: Build) -> R<()> {
        self.check_height(body, build)?;
        let s = match self.bodies.get_mut(&body) {
            Some(s) => s,
            None => self.rested.get_mut(&body).expect("checked body"),
        };
        s.moved.height_mm = build.height_mm;
        s.build = build;
        Ok(())
    }

    /// A bounded snapshot for an off-clock supported-size check.
    pub fn build_basis(&self, body: Id) -> Option<BuildBasis> {
        let s = self.get(body)?;
        Some(BuildBasis {
            moved: s.moved,
            build: s.build,
            claims: s.claims.clone(),
            input: s.input.clone(),
            track: s.track.clone(),
            gliding: s.glide.is_some(),
            lands_dry: match (&s.glide, &s.track) {
                (Some((g, _)), _) => g.land.map(|node| (node, g.to)),
                (None, Some(t)) if t.link.is_none() => s.out_to.filter(|&o| {
                    Some(o)
                        == t.arrive
                            .or_else(|| t.line.last().copied())
                            .map(|p| (t.to, p))
                }),
                _ => None,
            }
            .filter(|_| s.stands_on() == Ground::Dry),
        })
    }

    /// Lookup-only validation; a refused or stale change has not touched any actor state.
    pub fn check_build(&self, basis: &BuildBasis) -> R<()> {
        if self.build_basis(basis.moved.id).as_ref() != Some(basis) {
            return refuse(
                "body-change-stale",
                "the body, claims, input or class changed",
            );
        }
        if basis.track.is_some() || basis.gliding || basis.moved.pose.support == Support::Slot {
            return refuse("body-change-in-use", "the occupied support is in use");
        }
        Ok(())
    }

    /// Pairs the existing recorded write with a checked surface rebind, never a movement path.
    pub fn commit_build<T>(
        &mut self,
        basis: &BuildBasis,
        moved: Moved,
        build: Build,
        commit: impl FnOnce() -> R<T>,
    ) -> R<T> {
        self.check_build(basis)?;
        if moved.id != basis.moved.id
            || moved.pose.frame != basis.moved.pose.frame
            || moved.pose.position.x != basis.moved.pose.position.x
            || moved.pose.position.z != basis.moved.pose.position.z
            || moved
                .pose
                .position
                .y
                .checked_sub(basis.moved.pose.position.y)
                != build
                    .hover_mm
                    .checked_sub(basis.build.hover_mm)
                    .and_then(|h| h.checked_mul(1000))
            || moved.pose.orientation != basis.moved.pose.orientation
            || moved.linear != basis.moved.linear
        {
            return refuse("body-change-moved", "a body change cannot move the actor");
        }
        let value = commit()?;
        let s = self
            .bodies
            .get_mut(&moved.id)
            .expect("validated surface-owned body");
        s.moved = moved.with_height(build.height_mm);
        s.build = build;
        s.touched = true;
        Ok(value)
    }

    /// Validates every precomputed topology rebind without searching or mutating the live actor.
    /// Validates unchanged admission state, then certifies the current point without moving it.
    pub fn certify_rebinds(&self, prepared: &[PreparedRebind]) -> R<Vec<(BuildBasis, Moved)>> {
        match self.certify_or_walked(prepared)? {
            Certified::Ready(out) => Ok(out),
            Certified::WalkedOn => refuse("edit.body-stale", BODY_MOVED),
        }
    }

    /// As `certify_rebinds`, but tells apart (B12b) the one case where every guard holds and a body's current point
    /// has only walked out of its prepared triangle: the caller may place the same bodies again off the clock.
    pub fn certify_or_walked(&self, prepared: &[PreparedRebind]) -> R<Certified> {
        let mut out = Vec::with_capacity(prepared.len());
        let mut walked = false;
        let mut seen = BTreeSet::new();
        for target in prepared {
            let before = &target.before;
            let Some(current) = self.build_basis(before.moved.id) else {
                return refuse("edit.body-stale", BODY_LEFT);
            };
            // #8572, #8584: a body the world still moves (a glide, or its own carry along a track) to the landing it was
            // prepared at stands on no triangle: it is placed on the surface as it is then when it lands, and the commit
            // checks that landing (`Town::check_landings`). One that has landed since is certified at its landing,
            // where it was prepared. A carry's line shortens as it goes, so its landing is what is compared.
            let moving = current.gliding || current.track.is_some();
            let landing = before.lands_dry.is_some() && current.lands_dry == before.lands_dry;
            let landed = before.lands_dry.is_some() && !moving;
            if current.build != before.build
                || current.claims != before.claims
                || (current.track != before.track && !landing && !landed)
                || (moving && !landing)
                || current.moved.pose.frame != before.moved.pose.frame
                || current.moved.pose.support != before.moved.pose.support
                || !self.bodies.contains_key(&before.moved.id)
                || !seen.insert(before.moved.id)
            {
                return refuse("edit.body-stale", BODY_MOVED);
            }
            if moving {
                continue;
            }
            match target.triangle.rebind(&current.moved) {
                Some(after) => out.push((current, after)),
                None if !target.triangle.contains(&current.moved) => walked = true,
                None => {
                    return Err(Refusal {
                        name: "edit.body-stale",
                        detail: GROUND_CHANGED.into(),
                    });
                }
            }
        }
        if walked {
            return Ok(Certified::WalkedOn);
        }
        self.check_rebinds(&out)?;
        Ok(Certified::Ready(out))
    }

    pub fn check_rebinds(&self, prepared: &[(BuildBasis, Moved)]) -> R<()> {
        let mut seen = BTreeSet::new();
        for (before, after) in prepared {
            if !seen.insert(before.moved.id)
                || !self.bodies.contains_key(&before.moved.id)
                || self.build_basis(before.moved.id).as_ref() != Some(before)
                || after.id != before.moved.id
                || after.pose != before.moved.pose
                || after.linear != before.moved.linear
            {
                return refuse("edit.body-stale", BODY_MOVED);
            }
        }
        Ok(())
    }
    pub fn commit_rebinds<T>(
        &mut self,
        prepared: &[(BuildBasis, Moved)],
        commit: impl FnOnce() -> R<T>,
    ) -> R<T> {
        self.check_rebinds(prepared)?;
        let value = commit()?;
        for (before, after) in prepared {
            let slot = self
                .bodies
                .get_mut(&before.moved.id)
                .expect("validated surface-owned actor");
            slot.moved.piece = after.piece;
            slot.moved.tri = after.tri;
        }
        Ok(value)
    }

    /// The body's input now.
    pub fn input(&self, body: Id) -> Option<&Input> {
        self.get(body).map(|s| &s.input)
    }

    /// The body's claims (T9's view: who holds what).
    pub fn claims(&self, body: Id) -> Option<&Claims> {
        self.get(body).map(|s| &s.claims)
    }

    /// Hands `body` from its surface into `frame`, a slot, at `at`, for the driver holding all its locomotion
    /// (`resource-not-held`): its motion's owner becomes the slot (T4 rule 10), it is at the slot's point, and a tick
    /// no longer steps it. `support-not-surface` when it is in a slot already.
    pub fn slot_in(&mut self, body: Id, driver: Driver, frame: Frame, at: Micros) -> R<HandOff> {
        self.slot_in_at(body, driver, frame, Vec3::ZERO, at)
    }

    /// [`Controller::slot_in`] at `position` in the slot's frame, µm: the body's own place in a slot that holds several
    /// bodies (E16: a tent's two sleepers).
    pub fn slot_in_at(
        &mut self,
        body: Id,
        driver: Driver,
        frame: Frame,
        position: Vec3,
        at: Micros,
    ) -> R<HandOff> {
        self.slot_in_turned(body, driver, frame, position, Quat::IDENTITY, at)
    }

    /// [`Controller::slot_in_at`] held turned by `turn` from the slot's front (#6774): a place of an arrangement that
    /// faces its own way (rows toward a stage, pairs each other).
    pub fn slot_in_turned(
        &mut self,
        body: Id,
        driver: Driver,
        frame: Frame,
        position: Vec3,
        turn: Quat,
        at: Micros,
    ) -> R<HandOff> {
        let pose = Pose {
            frame,
            position,
            orientation: turn,
            support: Support::Slot,
        };
        let h = hand(&mut self.bodies, &mut self.rested, body, driver, at, pose)?;
        self.woken.insert(body);
        Ok(h)
    }

    /// Enters `body`, held in a slot, among the near at `at` (x, z, µm) on `node`: where it is held on the floor its
    /// seat stands on, so who is near sees it there and not where it last stood (#6995). False, and nothing marked, when
    /// it is not held in a slot.
    pub fn mark_held(&mut self, body: Id, node: Id, at: [i64; 2]) -> bool {
        let held = self
            .rested
            .get(&body)
            .or_else(|| self.bodies.get(&body))
            .is_some_and(|s| s.moved.pose.support == Support::Slot);
        if !held {
            return false;
        }
        self.near.put_body(body, node, at);
        true
    }

    /// Hands `body`, held in a slot, over into `frame`, another slot, at `position` in its frame turned by `turn`, for
    /// the driver holding all its locomotion (#7265: a passenger moving to the helm of the boat it sits in). It never
    /// touches a surface on the way: its motion's owner stays a slot. The caller first glides it, in the frame of the
    /// slot it is in ([`Controller::glide`]: a body in a slot with a glide is stepped along it each tick until it
    /// arrives), to where it is handed over. `support-not-slot` when it is in no slot.
    pub fn slot_over(
        &mut self,
        body: Id,
        driver: Driver,
        frame: Frame,
        position: Vec3,
        turn: Quat,
        at: Micros,
    ) -> R<HandOff> {
        let Some(s) = self
            .rested
            .get_mut(&body)
            .filter(|s| s.moved.pose.support == Support::Slot)
        else {
            return refuse("support-not-slot", replica::world_model::show(body));
        };
        s.steers(driver)?;
        let pose = Pose {
            frame,
            position,
            orientation: turn,
            support: Support::Slot,
        };
        s.moved.pose = pose;
        s.moved.linear = Vec3::ZERO;
        s.touched = true;
        s.glide = None;
        self.woken.insert(body);
        Ok(HandOff {
            node: body,
            at,
            from: Owner::Slot,
            to: Owner::Slot,
            pose,
            linear: Vec3::ZERO,
            angular: Vec3::ZERO,
        })
    }

    /// The reverse of [`Controller::slot_in`]: hands `body` from its slot to `placed`, a surface's placement of it (its
    /// seat's stand point), at rest. `support-not-slot` when it is in no slot.
    pub fn stand(&mut self, body: Id, driver: Driver, placed: Moved, at: Micros) -> R<HandOff> {
        let h = hand(
            &mut self.rested,
            &mut self.bodies,
            body,
            driver,
            at,
            placed.pose,
        )?;
        self.woken.remove(&body);
        if let Some(s) = self.bodies.get_mut(&body) {
            s.moved = placed.with_height(s.build.height_mm);
            s.ground = Ground::Dry;
        }
        // Among the near where it now stands, at once (#6718), not where it was held in the slot (#6995's mark):
        // another handed out of its seat this tick sees it there, a body stood still takes no step that would enter
        // it, and who is near (a walk's guard, a rise's landing) must see it here.
        self.near.put_moved(&placed);
        Ok(h)
    }

    /// The input log, in order.
    pub fn log(&self) -> &[Logged] {
        &self.log
    }

    /// A new driver on `body`, claiming what `shape` claims, all or none (T9 rule 4). A resource another driver
    /// holds is refused by T9's name unless that driver gives way; a driver that gives way ends, and the parts it
    /// held go back to neutral.
    pub fn claim(&mut self, body: Id, shape: &SkillShape) -> R<Driver> {
        let n = self.drivers + 1;
        let s = self.slot(body)?;
        let before = s.claims.running().clone();
        let started = s.claims.start(n, shape)?;
        for c in started.cancelled {
            if let Some(i) = before.get(&c) {
                s.neutral(&i.holds);
            }
        }
        self.drivers = n;
        Ok(n)
    }

    /// Ends `driver` on `body`: it releases all it holds, and those parts go back to neutral.
    pub fn release(&mut self, body: Id, driver: Driver) -> R<()> {
        let s = self.slot(body)?;
        let held = s.claims.end(driver);
        s.neutral(&held);
        Ok(())
    }

    /// What one step of `input` for `dt` would do to a copy of `body` on `surface`: a dry run that moves nothing.
    pub fn probe(
        surface: &Surface,
        body: &Moved,
        input: ControllerInput,
        dt: Micros,
        at: Micros,
    ) -> R<Moved> {
        let mut b = *body;
        surface.step(&mut b, input, dt, at)?;
        Ok(b)
    }

    /// Carries `body` along `track` from the next step, if `driver` holds its locomotion; its velocity input goes to
    /// still. `crossing-under-way` when it is already carried.
    pub fn cross(&mut self, body: Id, driver: Driver, track: Track) -> R<()> {
        self.slot(body)?.steers(driver)?;
        self.carry(body, track)?;
        if let Some(trip) = &mut self.slot(body)?.trip {
            trip.driver = Some(driver);
        }
        Ok(())
    }

    /// The world turns `body` to `facing` by its own rule, with no driver (#5067: a carrier faces where it holds its
    /// load while it carries, whatever drives its legs). Its facing input only: its velocity and stance stay its
    /// driver's, and the mover turns it as it turns to any facing input.
    pub fn face(&mut self, body: Id, facing: Quat) -> R<()> {
        let s = self.slot(body)?;
        if s.input.facing != facing {
            s.input.facing = facing;
            s.touched = true;
        }
        Ok(())
    }

    /// The world carries `body` along `track` from the next step by its own rule, with no driver (N10's walk-out);
    /// its velocity input goes to still. `crossing-under-way` when it is already carried.
    pub fn carry(&mut self, body: Id, track: Track) -> R<()> {
        let s = self.slot(body)?;
        if s.track.is_some() || s.glide.is_some() {
            return refuse("crossing-under-way", replica::world_model::show(body));
        }
        s.input.velocity = Vec3::ZERO;
        s.touched = true;
        let across = track.link.is_some();
        s.trip = track.link.map(|_| returning::Trip::new(&s.moved, &track));
        s.track_len = line_len(s.moved.pose.position, &track.line);
        s.track = Some(track);
        s.track_started = false;
        s.track_activity = None;
        s.out_to = None;
        if across {
            self.near.remove_body(body);
            self.crossing.insert(body);
        }
        Ok(())
    }

    /// The world's own carry of `body` out of a place it held, onto its floor (#8584): a step down from a place it stood
    /// in, a climb out. As [`Controller::carry`]; while it is carried to where `track` lands, an edit near it judges it
    /// there ([`BuildBasis::lands_dry`]), as a glide off a seat is (#8572), not at its point under way, which starts
    /// inside the clearance round the thing it leaves.
    pub fn carry_out(&mut self, body: Id, track: Track) -> R<()> {
        let lands = track
            .link
            .is_none()
            .then(|| {
                track
                    .arrive
                    .or_else(|| track.line.last().copied())
                    .map(|p| (track.to, p))
            })
            .flatten();
        self.carry(body, track)?;
        self.slot(body)?.out_to = lands;
        Ok(())
    }

    /// Carries `body` along `track` in place of the world's own carry under way (a restart's, no link) or a glide that
    /// lands nowhere (a body held on a hold, #7478), or as [`Controller::carry`] does when neither is (#7373: a restart
    /// that finds the body on a line of holds carries it down the holds, not straight down). `crossing-under-way` while
    /// it crosses a link or glides to land.
    pub fn recarry(&mut self, body: Id, track: Track) -> R<()> {
        self.unheld(body)?;
        self.carry(body, track)
    }

    /// Glides `body` through `via` to `g` ([`Controller::glide_along`]) in place of the world's own carry or held glide
    /// under way, as [`Controller::recarry`] replaces them (#7478: a restart holds a body on a line of holds while the
    /// foot is taken).
    pub fn reglide(&mut self, body: Id, g: Glide, via: Vec<Vec3>) -> R<()> {
        self.unheld(body)?;
        self.glide_along(body, g, via)
    }

    /// Ends the world's own carry (no link) or a glide that lands nowhere under way of `body`, where it is.
    fn unheld(&mut self, body: Id) -> R<()> {
        let s = self.slot(body)?;
        if s.glide.as_ref().is_some_and(|(g, _)| g.land.is_some())
            || s.track.as_ref().is_some_and(|t| t.link.is_some())
        {
            return refuse("crossing-under-way", replica::world_model::show(body));
        }
        s.track = None;
        s.out_to = None;
        s.glide = None;
        s.glide_via = Vec::new();
        Ok(())
    }

    /// Holds the carry under way of `body`, a crossing taken in turns, at its track's end while a body stands or
    /// another carry lands within [`LANDING_ROOM`] of where it lands, for up to [`HOLD_MAX`] ticks, not only
    /// [`LANDING_WAIT`]: at its end it lands on the first of `along` that is free instead, if any (#6263).
    /// `crossing-not-under-way` when not carried.
    pub fn hold_along(&mut self, body: Id, along: Vec<EndSpot>) -> R<()> {
        let s = self.slot(body)?;
        let Some(t) = s.track.as_ref() else {
            return refuse("crossing-not-under-way", replica::world_model::show(body));
        };
        // Called as the carry begins: where the body stands now is where its way back ends.
        if t.arrive.is_none() {
            let mut line: Vec<Vec3> = t.line.iter().rev().skip(1).copied().collect();
            line.push(s.moved.pose.position);
            s.back = Some((crate::walk::node_of(&s.moved), line));
        }
        s.along = Some(along);
        Ok(())
    }

    /// The spots along its link's end the crossing under way of `body`, an ordinary link's, lands on instead, the first
    /// free, when a body stands where it lands (#7549): at once if one is free, else after [`LANDING_WAIT`]; with none
    /// free by then it lands on its track's end and is stepped out of any body's room ([`Controller::landed_by_bound`]).
    /// `crossing-not-under-way` when not carried.
    pub fn land_along(&mut self, body: Id, ends: Vec<EndSpot>) -> R<()> {
        let s = self.slot(body)?;
        if s.track.is_none() {
            return refuse("crossing-not-under-way", replica::world_model::show(body));
        }
        s.ends = ends;
        Ok(())
    }

    /// Whether the carry of `body`, taken in turns, was held at its track's end in the last step, its landing taken
    /// ([`Controller::hold_along`]): the ladder's to climb as any walker held (#6263).
    pub fn held(&self, body: Id) -> bool {
        self.bodies.get(&body).is_some_and(|s| s.held)
    }

    /// The carries taken in turns that ran out [`HOLD_MAX`], and the ordinary crossings that ran out [`LANDING_WAIT`]
    /// with no free spot (#7549), that now stand where they landed, each with its speed, taken from the list: to be
    /// stepped out of any body's room (#6263, #5711).
    pub fn landed_by_bound(&mut self) -> Vec<(Id, i64)> {
        let stand: Vec<(Id, i64)> = self
            .bounded
            .iter()
            .filter(|(id, _)| self.bodies.get(id).is_none_or(|s| s.track.is_none()))
            .map(|(&id, &v)| (id, v))
            .collect();
        for (id, _) in &stand {
            self.bounded.remove(id);
        }
        stand
    }

    /// Ends the held carry of `body` (#6263: the ladder's last rung for a carry held). Where no other body stands
    /// within [`LANDING_ROOM`] of the point it began at, it is carried back along its line the other way, to the node
    /// it began on, held at that end as the carry was, for at most [`HOLD_MAX`] (a carry back, true). Else its hold
    /// runs out now: it lands on its track's end at the next step and is stepped out of any body's room (false).
    /// Never set down mid-link; never moved but by the carry. `crossing-not-under-way` when not carried.
    pub fn set_down(&mut self, body: Id) -> R<bool> {
        let free = |node: Id, at: Vec3| {
            !self
                .near
                .bodies_within(node, [at.x, at.z], LANDING_ROOM)
                .iter()
                .any(|&(o, _)| o != body)
        };
        let back = self.get(body).and_then(|s| s.back.clone());
        let back = back.filter(|(node, line)| line.last().is_some_and(|&p| free(*node, p)));
        let s = self.slot(body)?;
        let at = s.moved.pose.position;
        let Some(t) = s.track.as_mut() else {
            return refuse("crossing-not-under-way", replica::world_model::show(body));
        };
        let Some((node, line)) = back else {
            s.landing = HOLD_MAX;
            return Ok(false);
        };
        // The landing ladder owns this reversal. Never reverse it a second time.
        s.trip = None;
        t.to = node;
        t.line = line;
        t.hold = true;
        s.track_len = line_len(at, &t.line);
        s.along = Some(Vec::new());
        s.landing = 0;
        s.held = false;
        s.back = None;
        s.lands = None;
        Ok(true)
    }

    /// [`Controller::carry`], taking the place of a track of the world's own the body is already on (none across a
    /// link): it goes on from where it is (#5067: a carrier walking beside a part whose set-in is stopped turns back
    /// with it). `crossing-under-way` when it is being carried across a link.
    pub fn carry_on(&mut self, body: Id, track: Track) -> R<()> {
        let s = self.slot(body)?;
        if s.track.as_ref().is_some_and(|t| t.link.is_some())
            || track.link.is_some()
            || s.glide.is_some()
        {
            return refuse("crossing-under-way", replica::world_model::show(body));
        }
        s.input.velocity = Vec3::ZERO;
        s.touched = true;
        s.landing = 0;
        s.track_len = line_len(s.moved.pose.position, &track.line);
        s.track = Some(track);
        s.track_started = false;
        s.track_activity = None;
        s.out_to = None;
        Ok(())
    }

    /// Checks installation identities for a batch before any of its tracks are installed.
    pub fn check_activity_track_capacity(&self, count: usize) -> R<()> {
        if u64::try_from(count)
            .ok()
            .and_then(|n| self.track_generation.checked_add(n))
            .is_none()
        {
            return refuse(
                "track-generation-exhausted",
                "activity track installation identity exhausted",
            );
        }
        Ok(())
    }

    /// Installs a stance movement owned by this activity, replacing only an ordinary world track.
    pub fn carry_for_activity(&mut self, body: Id, activity: Id, track: Track) -> R<()> {
        let generation = self
            .track_generation
            .checked_add(1)
            .ok_or_else(|| Refusal {
                name: "track-generation-exhausted",
                detail: replica::world_model::show(body),
            })?;
        self.carry_on(body, track)?;
        let s = self.slot(body)?;
        s.track_activity = Some(activity);
        s.track_generation = generation;
        self.track_generation = generation;
        Ok(())
    }

    /// Prevalidates a nonempty same-surface activity track before holds or membership change.
    /// An unrelated track is untouched.
    pub fn prepare_activity_track_cancel(
        &self,
        body: Id,
        activity: Id,
        surfaces: &BTreeMap<Id, Surface>,
    ) -> R<Option<TrackCancel>> {
        let Some(s) = self
            .get(body)
            .filter(|s| s.track_activity == Some(activity))
        else {
            return Ok(None);
        };
        let Some(track) = &s.track else {
            return Ok(None);
        };
        let on = surfaces.get(&track.to).ok_or_else(|| Refusal {
            name: "no-surface",
            detail: replica::world_model::show(track.to),
        })?;
        Ok(self
            .check_track_cancel(body, track, on)?
            .map(|placed| TrackCancel {
                activity,
                generation: s.track_generation,
                placed,
            }))
    }

    /// Consumes a checked departure without moving the body or changing its current input.
    pub fn cancel_activity_track(&mut self, checked: TrackCancel) {
        let body = checked.placed.id;
        if self.get(body).is_some_and(|s| {
            s.track_activity == Some(checked.activity)
                && s.track_generation == checked.generation
                && s.moved.pose == checked.placed.pose
        }) {
            self.end_track(body, checked.placed);
        }
    }

    /// Ends only this exact, one- or two-segment world track on the body's current surface. False means ownership
    /// is no longer current; pose, support and any newer input remain unchanged in either case.
    /// The caller supplies the body's actual current ground surface and retains authority over this track.
    /// Equality cannot distinguish identical replacement generations: ownership must be exclusive at the caller.
    pub fn cancel_owned_track(&mut self, body: Id, expected: &Track, on: &Surface) -> R<bool> {
        if expected.line.len() > 2 {
            return refuse(
                "track-cancel-invalid",
                "expected a short same-surface world track",
            );
        }
        let Some(placed) = self.check_track_cancel(body, expected, on)? else {
            return Ok(false);
        };
        self.end_track(body, placed);
        Ok(true)
    }

    fn check_track_cancel(&self, body: Id, expected: &Track, on: &Surface) -> R<Option<Moved>> {
        if expected.link.is_some()
            || expected.arrive.is_some()
            || expected.line.is_empty()
            || expected.hold
            || expected.speed <= 0
        {
            return refuse(
                "track-cancel-invalid",
                "expected a nonempty same-surface world track",
            );
        }
        let Some(s) = self.get(body) else {
            return Ok(None);
        };
        if s.glide.is_some() || s.track.as_ref() != Some(expected) {
            return Ok(None);
        }
        if s.moved.pose.frame.node != expected.to
            || s.moved.pose.frame.slot.is_some()
            || !matches!(s.moved.pose.support, Support::Surface { surface, .. } if surface == expected.to)
        {
            return refuse(
                "track-cancel-invalid",
                "the owned track is not on the current surface",
            );
        }
        let pose = s.moved.pose;
        let placed = on.place_built(body, pose.frame, pose.position, pose.orientation, s.build)?;
        if placed.pose != pose {
            return refuse(
                "track-cancel-invalid",
                "current ground does not preserve the exact supported pose",
            );
        }
        Ok(Some(placed))
    }

    fn end_track(&mut self, body: Id, placed: Moved) {
        let s = self.slot(body).expect("checked body");
        s.moved.piece = placed.piece;
        s.moved.tri = placed.tri;
        s.track = None;
        s.out_to = None;
        s.track_activity = None;
        s.track_len = 0;
        s.landing = 0;
    }

    /// The world glides `body` by its own rule, with no driver ([`Glide`]): from where it is now, which the glide keeps
    /// as its beginning; its velocity input goes to still. A glide under way is replaced, the new one beginning where
    /// the body is. `crossing-under-way` while it is carried along a track.
    pub fn glide(&mut self, body: Id, g: Glide) -> R<()> {
        let s = self.slot(body)?;
        if s.track.is_some() {
            return refuse("crossing-under-way", replica::world_model::show(body));
        }
        s.input.velocity = Vec3::ZERO;
        s.touched = true;
        s.glide = Some((g, s.moved.pose.position));
        s.glide_via = Vec::new();
        Ok(())
    }

    /// [`Controller::glide`] through `via`'s points in order before its end (#7373: a line of holds climbed): eased as a
    /// straight glide is, over the whole line's length, so it passes each point and never cuts a corner between them.
    pub fn glide_along(&mut self, body: Id, g: Glide, via: Vec<Vec3>) -> R<()> {
        self.glide(body, g)?;
        self.slot(body)?.glide_via = via;
        Ok(())
    }

    /// Where the world is gliding `body` to ([`Controller::glide`]), while it glides.
    pub fn gliding_to(&self, body: Id) -> Option<Vec3> {
        let s = self.bodies.get(&body).or_else(|| self.rested.get(&body))?;
        s.glide.as_ref().map(|(g, _)| g.to)
    }

    /// Where the world itself is moving bodies onto a floor, by node (#6718): each glide that lands (a step off a seat)
    /// to its end, and each carry of the world's own (a climb out, a step down: no link) to its end. A body stepping
    /// off its seat still stands where it sat and one climbing out is on its way, so one choosing where to stand keeps
    /// its room from where they are going. A glide into a seat lands nowhere: it is not one.
    pub fn landings(&self) -> impl Iterator<Item = (Id, Id, Vec3)> + '_ {
        self.bodies.iter().filter_map(|(id, s)| {
            if let Some((g, _)) = &s.glide {
                return g.land.map(|node| (*id, node, g.to));
            }
            let t = s.track.as_ref().filter(|t| t.link.is_none())?;
            Some((*id, t.to, t.arrive.or_else(|| t.line.last().copied())?))
        })
    }

    /// Actual destinations now, including replacements since the last step.
    pub(crate) fn dry_landings(&self, ground: Id) -> impl Iterator<Item = (Size, Vec3, i64)> + '_ {
        self.bodies.values().filter_map(move |s| {
            let (to, p) = if let Some((g, _)) = s.glide {
                (g.land?, g.to)
            } else {
                let t = s.track.as_ref()?;
                (t.to, t.arrive.or_else(|| t.line.last().copied())?)
            };
            (to == ground && s.stands_on() == Ground::Dry)
                .then(|| (s.build.size, p, s.moved.extent()))
        })
    }

    /// The world's own rule when `body`'s node's ground was rebuilt (G3, #2760): it stands as `placed`, found again on
    /// the new ground where it stood (`moved` when that is anywhere else: never a move), or, standing on none
    /// (`None`), stands still until it is walked out.
    pub fn regrounded(&mut self, body: Id, placed: Option<Moved>) -> R<()> {
        let s = self.slot(body)?;
        match placed {
            Some(m) if m.pose.position != s.moved.pose.position => {
                return refuse("moved", replica::world_model::show(body));
            }
            Some(m) => s.moved = m.with_height(s.build.height_mm),
            None => (s.input.velocity, s.moved.linear) = (Vec3::ZERO, Vec3::ZERO),
        }
        s.touched = true;
        Ok(())
    }

    /// `body` as the mover last left it, and the link it is being carried across, if any: [`Controller::body`] and
    /// [`Controller::carrying`] in one lookup.
    pub fn seen(&self, body: Id) -> Option<(&Moved, Option<Id>)> {
        let s = self.bodies.get(&body)?;
        Some((&s.moved, s.track.as_ref().and_then(|t| t.link)))
    }

    /// Whether another body is being carried across `track`'s link the other way (#6719, #7664): its carry lands on another
    /// node than `track`'s, or on the same node more than [`LANDING_ROOM`] from where `track` lands. A link's line is
    /// one track whatever its width, so two carried along it from its two ends would pass through each other: a
    /// crossing waits rather than meet one coming. None for the world's own carry, which crosses no link.
    pub fn oncoming(&self, body: Id, track: &Track) -> bool {
        let Some(link) = track.link else {
            return false;
        };
        let lands = |t: &Track| t.arrive.or_else(|| t.line.last().copied());
        let room = i128::from(LANDING_ROOM).pow(2);
        // Every carry under way, those begun earlier this tick too (#7664: not yet among the crossers, nor marked for the
        // link's turns, which read the last tick).
        self.bodies
            .iter()
            .filter(|(id, _)| **id != body)
            .any(|(_, s)| {
                s.track.as_ref().is_some_and(|t| {
                    t.link == Some(link)
                        && (t.to != track.to
                            || match (lands(t), lands(track)) {
                                (Some(p), Some(q)) => {
                                    i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)
                                        > room
                                }
                                _ => false,
                            })
                })
            })
    }

    /// Whether a body other than `body` and those in `leaving`, not carried, stands within `room` (x and z) of where
    /// `track` lands it (#4215): a crossing waits rather than land one body on another.
    pub fn landing_taken(
        &self,
        body: Id,
        track: &Track,
        room: i64,
        leaving: &BTreeSet<Id>,
    ) -> bool {
        let Some(at) = track.arrive.or_else(|| track.line.last().copied()) else {
            return false;
        };
        let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
        self.bodies.iter().any(|(id, s)| {
            let p = s.moved.pose.position;
            *id != body
                && !leaving.contains(id)
                && s.track.is_none()
                && crate::walk::node_of(&s.moved) == track.to
                && d(p.x, at.x) + d(p.z, at.z) < i128::from(room) * i128::from(room)
        })
    }

    /// The ground the carry under way lands `body` on (#3225: a shore crossing's far ground); without it, dry.
    /// `crossing-not-under-way` when it is not carried.
    pub fn lands_on(&mut self, body: Id, ground: Ground) -> R<()> {
        let s = self.slot(body)?;
        if s.track.is_none() {
            return refuse("crossing-not-under-way", replica::world_model::show(body));
        }
        s.lands = Some(ground);
        Ok(())
    }

    /// The ground `body` stands on (#3225); dry for a body it does not hold.
    pub fn ground(&self, body: Id) -> Ground {
        self.get(body).map_or(Ground::Dry, |s| s.ground)
    }

    /// Every body off dry ground, with its ground (#3225).
    pub fn grounds(&self) -> BTreeMap<Id, Ground> {
        self.bodies
            .iter()
            .chain(&self.rested)
            .filter(|(_, s)| s.ground != Ground::Dry)
            .map(|(id, s)| (*id, s.ground))
            .collect()
    }

    /// The link `body` is being carried across and how far along it it is, in millionths of its track's line from
    /// where it began (FOR-FABLE 8): what its row in the tick's record says while it is on a stair or a ladder.
    pub fn crossing(&self, body: Id) -> Option<(Id, u32)> {
        let s = self.bodies.get(&body)?;
        let t = s.track.as_ref()?;
        let link = t.link?;
        let left = i128::from(line_len(s.moved.pose.position, &t.line));
        let all = i128::from(s.track_len.max(1));
        let along = ((all - left).clamp(0, all) * 1_000_000 / all) as u32;
        Some((link, along))
    }

    /// The link `body` is being carried across, if any.
    pub fn carrying(&self, body: Id) -> Option<Id> {
        self.bodies.get(&body)?.track.as_ref().and_then(|t| t.link)
    }

    /// Where a carried `body` lands: the node and point its track or glide ends at (#5711).
    pub fn lands_at(&self, body: Id) -> Option<(Id, Vec3)> {
        let s = self.bodies.get(&body)?;
        match (&s.track, &s.glide) {
            (Some(t), _) => Some((t.to, t.arrive.or_else(|| t.line.last().copied())?)),
            (None, Some((g, _))) => Some((g.land.unwrap_or(s.moved.pose.frame.node), g.to)),
            (None, None) => None,
        }
    }

    /// When the glide carrying `body` sets it down, if one carries it (#6951); where is [`Controller::lands_at`].
    pub fn glide_ends(&self, body: Id) -> Option<Micros> {
        self.bodies.get(&body)?.glide.map(|(g, _)| g.by)
    }

    /// Whether the current track still belongs to this activity. Completion and
    /// replacement release ownership, including replacement by an ordinary world track.
    pub fn on_activity_track(&self, body: Id, activity: Id) -> bool {
        self.activity_track_generation(body, activity).is_some()
    }

    /// Each installation is distinct, even a replacement by the same activity on the same route.
    pub fn activity_track_generation(&self, body: Id, activity: Id) -> Option<u64> {
        let slot = self.get(body)?;
        (slot.track.is_some() && slot.track_activity == Some(activity))
            .then_some(slot.track_generation)
    }

    /// The points left of the track `body` is carried along, if any (a step aside's guard, #6196).
    pub fn track_line(&self, body: Id) -> Option<&[Vec3]> {
        Some(&self.bodies.get(&body)?.track.as_ref()?.line)
    }

    /// Whether `body` is being carried, across a link or by the world's own rule (a track or a glide).
    pub fn carried(&self, body: Id) -> bool {
        self.bodies
            .get(&body)
            .is_some_and(|s| s.track.is_some() || s.glide.is_some())
    }

    /// The spatial index of the bodies not being carried across a link, as the mover last left them (N16).
    pub fn near(&self) -> &Index {
        &self.near
    }

    /// The bodies being carried across a link now, in id order (#6719): out of [`Controller::near`] while they cross,
    /// each where the mover last left it in the frame it crosses in.
    pub fn crossers(&self) -> impl Iterator<Item = &Moved> {
        self.crossing.iter().filter_map(|id| self.body(*id))
    }

    /// The bodies as the mover last left them, in id order.
    pub fn bodies(&self) -> impl Iterator<Item = &Moved> {
        self.bodies.values().map(|s| &s.moved)
    }

    /// Every body the controller holds, each once: those it steps and those resting in a slot (seated, lying, rising).
    pub fn ids(&self) -> impl Iterator<Item = Id> + '_ {
        self.bodies.keys().chain(self.rested.keys()).copied()
    }

    /// Sets one part of `body`'s input, if `driver` holds its resources (`resource-not-held`, `resource-missing`).
    pub fn set(&mut self, body: Id, driver: Driver, part: Part) -> R<()> {
        let s = self.slot(body)?;
        s.touched = true;
        match part {
            Part::Velocity(v, mode) => {
                s.steers(driver)?;
                s.input.velocity = v;
                s.input.mode = mode;
            }
            Part::Facing(q) => {
                s.steers(driver)?;
                s.input.facing = q;
            }
            Part::Stance(st) => {
                s.steers(driver)?;
                s.input.stance = st;
            }
            Part::Move(r, mv) => {
                let family = s.claims.family();
                if !family.resources.iter().any(|x| x.name == r) {
                    return refuse(
                        "resource-missing",
                        format!("{} has no {}", family.name.as_str(), r.as_str()),
                    );
                }
                if s.claims.holder(&r) != Some(driver) {
                    return refuse(
                        "resource-not-held",
                        format!("{} is not held by driver {driver}", r.as_str()),
                    );
                }
                match mv {
                    Some(mv) => s.input.moves.insert(r, mv),
                    None => s.input.moves.remove(&r),
                };
            }
            Part::Gaze(g) => {
                s.holds(driver, Class::Gaze)?;
                s.input.gaze = g;
            }
        }
        Ok(())
    }

    /// Sets each control's velocity and mode, as [`Controller::set`] with [`Part::Velocity`] does one at a time, and
    /// returns the refusals with their bodies, in order. Controls in body id order (as a tick stages them) are matched
    /// along the bodies in one walk, not looked up each (#3213); any other order is set one at a time.
    pub fn set_velocities(
        &mut self,
        controls: &[(Id, Driver, ControllerInput)],
    ) -> Vec<(Id, Refusal)> {
        self.set_velocities_on(controls, 1)
    }

    /// [`Controller::set_velocities`] on `threads` threads (N17b, #3255): controls in body id order are cut into runs
    /// that never split one body's, each run matched along its own bodies, and the refusals joined in order.
    pub fn set_velocities_on(
        &mut self,
        controls: &[(Id, Driver, ControllerInput)],
        threads: usize,
    ) -> Vec<(Id, Refusal)> {
        let mut refused = Vec::new();
        if !controls.is_sorted_by_key(|c| c.0) {
            for &(body, driver, input) in controls {
                if let Err(r) = self.set(body, driver, Part::Velocity(input.velocity, input.mode)) {
                    refused.push((body, r));
                }
            }
            return refused;
        }
        let mut slots: Vec<(Id, &mut Slot)> =
            self.bodies.iter_mut().map(|(&id, s)| (id, s)).collect();
        // Runs of controls, each starting at a new body, and the bodies from its first on.
        let mut cuts = vec![0];
        let mut i = BODIES;
        while i < controls.len() {
            while i < controls.len() && controls[i].0 == controls[i - 1].0 {
                i += 1;
            }
            if i < controls.len() {
                cuts.push(i);
            }
            i += BODIES;
        }
        let mut runs = Vec::with_capacity(cuts.len());
        let mut rest: &mut [(Id, &mut Slot)] = &mut slots;
        for (k, &c) in cuts.iter().enumerate() {
            let end = cuts.get(k + 1).copied().unwrap_or(controls.len());
            // This run's bodies: those before the next run's first.
            let n = cuts.get(k + 1).map_or(rest.len(), |&n| {
                rest.partition_point(|(id, _)| *id < controls[n].0)
            });
            let (mine, more) = std::mem::take(&mut rest).split_at_mut(n);
            rest = more;
            runs.push((&controls[c..end], mine));
        }
        for r in crate::par::map_mut(&mut runs, threads, 1, |(controls, slots)| {
            let mut refused = Vec::new();
            let mut slots = slots.iter_mut().peekable();
            for &(body, driver, input) in controls.iter() {
                while slots.next_if(|(id, _)| *id < body).is_some() {}
                let set = match slots.peek_mut() {
                    Some((id, s)) if *id == body => s.steers(driver).map(|()| {
                        s.input.velocity = input.velocity;
                        s.input.mode = input.mode;
                        s.touched = true;
                    }),
                    _ => refuse("body-unknown", replica::world_model::show(body)),
                };
                if let Err(r) = set {
                    refused.push((body, r));
                }
            }
            refused
        }) {
            refused.extend(r);
        }
        refused
    }

    /// Gives `body`'s voice an utterance, if `driver` holds a voice resource: with `replace` it ends the one under way
    /// and any waiting, and starts on the next step; else it waits behind them.
    pub fn say(&mut self, body: Id, driver: Driver, line: Line) -> R<()> {
        let s = self.slot(body)?;
        s.holds(driver, Class::Voice)?;
        if line.length <= 0 {
            return refuse("utterance-empty", format!("{} µs", line.length));
        }
        if line.replace {
            s.voice = Voice::default();
        }
        s.voice.waiting.push_back(line);
        Ok(())
    }

    /// The utterance `body`'s voice carries now, and when it ends.
    pub fn saying(&self, body: Id) -> Option<&(Line, Micros)> {
        self.get(body)?.voice.now.as_ref()
    }

    /// One tick: each body on a surface, in id order, has its input logged if it changed, takes its facing, and is
    /// stepped by the mover of the surface it stands on. A body in a slot is visited only when its input changed, to
    /// log it. A body refused here is listed and stays where it was; the others go on.
    pub fn step(&mut self, surfaces: &BTreeMap<Id, Surface>, dt: Micros, at: Micros) -> Stepped {
        self.step_on(surfaces, dt, at, 1)
    }

    /// [`Controller::step`] with the bodies on surfaces stepped on `threads` threads (N17b, #3255): each body's step
    /// reads only itself and the surfaces, and what each gives (its log record, its sample, its refusal, its new place
    /// in "who is near") is joined in body order, so the tick is the same at any thread count.
    pub fn step_on(
        &mut self,
        surfaces: &BTreeMap<Id, Surface>,
        dt: Micros,
        at: Micros,
        threads: usize,
    ) -> Stepped {
        self.step_on_selected(|_, _, _| Some(surfaces), dt, at, threads)
    }

    /// The same controller step, selecting each body's exact admitted-class surface bank for the ground it stands on
    /// (#3225), or, while carried, the ground its carry lands it on.
    pub fn step_on_selected<'a>(
        &mut self,
        surfaces: impl Fn(Id, Size, Ground) -> Option<&'a BTreeMap<Id, Surface>> + Sync,
        dt: Micros,
        at: Micros,
        threads: usize,
    ) -> Stepped {
        self.step_jointly(surfaces, dt, at, threads, &mut Alone)
    }

    /// [`Controller::step_on_selected`] with `joint`'s crews (#6300): each crew's bodies are stepped first, on copies,
    /// by the one step every body takes here, and kept only when `joint` admits them together; a crew it refuses
    /// stands this tick where it stood (its tracks, glides and mover state as they were; its voices and input records
    /// go on). Every other body steps as ever, and what the tick gives is joined in body order all the same. With no
    /// crew (every world's tick but a carry's), none of this runs: no copy, no map, no lock.
    pub fn step_jointly<'a>(
        &mut self,
        surfaces: impl Fn(Id, Size, Ground) -> Option<&'a BTreeMap<Id, Surface>> + Sync,
        dt: Micros,
        at: Micros,
        threads: usize,
        joint: &mut dyn Joint,
    ) -> Stepped {
        self.step_in(surfaces, dt, at, threads, joint, None)
    }

    pub(crate) fn step_in<'a>(
        &mut self,
        surfaces: impl Fn(Id, Size, Ground) -> Option<&'a BTreeMap<Id, Surface>> + Sync,
        dt: Micros,
        at: Micros,
        threads: usize,
        joint: &mut dyn Joint,
        tree: Option<&replica::tree::Tree>,
    ) -> Stepped {
        let mut out = Stepped::default();
        for id in std::mem::take(&mut self.woken) {
            if let Some(s) = self.rested.get_mut(&id) {
                // A body moving over between places of its thing glides in its slot's frame (#7265), visited each tick
                // until it arrives.
                if let Some((g, from)) = s.glide {
                    s.moved.pose.position = g.at(from, at);
                    s.touched = true;
                    match at >= g.by {
                        true => s.glide = None,
                        false => {
                            self.woken.insert(id);
                        }
                    }
                }
                s.speak(id, at, &mut out.said);
                if s.voice.now.is_some() || !s.voice.waiting.is_empty() {
                    // A seated body's voice still carries or waits: visited again next tick (B11 in a slot).
                    self.woken.insert(id);
                }
                s.log(id, at, &mut self.log);
            }
        }
        if self.unlogged {
            self.log.clear();
        }
        // A carry about to land waits at its track's end while another body stands where it would land, for at most
        // LANDING_WAIT ticks (#4215): never one body set down on another while it can be helped, never held for good.
        // An ordinary link's crossing (#7549) lands on a free spot along its link's end instead, if one is free; with
        // none by LANDING_WAIT, it lands on its track's end and is stepped out of any body's room (`landed_by_bound`).
        // A carry taken in turns (`along`, #6263) is held instead while a body stands or another carry lands within
        // LANDING_ROOM; at its end it lands on a free spot along the link's end if any. After HOLD_MAX ticks held,
        // whatever its order, it lands on its track's end and is stepped out of any body's room (`landed_by_bound`).
        let mut hold: BTreeSet<Id> = BTreeSet::new();
        let mut bound: Vec<(Id, i64)> = Vec::new();
        let mut landings: Vec<(Id, Id, Vec3)> = self
            .bodies
            .iter()
            .filter_map(|(id, s)| {
                let t = s.track.as_ref()?;
                Some((*id, t.to, t.arrive.or_else(|| t.line.last().copied())?))
            })
            .collect();
        let mut respot: Vec<(Id, EndSpot)> = Vec::new();
        for (id, s) in &self.bodies {
            let Some(t) = s.track.as_ref().filter(|t| t.hold) else {
                continue;
            };
            // An ordinary link's crossing (#7549) waits LANDING_WAIT at most, then lands.
            let last = s.along.is_none() && s.landing >= LANDING_WAIT;
            if s.landing >= HOLD_MAX {
                bound.push((*id, t.speed));
                continue;
            }
            let reach = i128::from(t.speed) * i128::from(dt) / 1_000_000;
            let mut left = 0i128;
            let mut from = s.moved.pose.position;
            for &q in &t.line {
                left += dist2(from, q).isqrt();
                from = q;
            }
            let Some(at) = t.arrive.or_else(|| t.line.last().copied()) else {
                continue;
            };
            let room = i128::from(LANDING_ROOM) * i128::from(LANDING_ROOM);
            let stands = |q: Vec3| {
                self.near
                    .bodies_within(t.to, [q.x, q.z], LANDING_ROOM)
                    .iter()
                    .any(|(o, _)| o != id)
            };
            let lands = |q: Vec3, landings: &[(Id, Id, Vec3)]| {
                landings.iter().any(|&(o, n, p)| {
                    o != *id
                        && n == t.to
                        && dist2(Vec3::new(p.x, 0, p.z), Vec3::new(q.x, 0, q.z)) < room
                })
            };
            let taken = |q: Vec3, landings: &[(Id, Id, Vec3)]| {
                stands(q) || (s.along.is_some() && lands(q, landings))
            };
            // #7708: a spot it moves its landing to is clear of every body's room there (both radii, as
            // `Size::room_mm` keeps them), not only of LANDING_ROOM: it never lands beside a body inside its room. A
            // seated body is near too (`mark_held`): its size is read where it rests.
            let mine = s.build.size;
            let roomy = |end: &EndSpot| {
                let q = end.stand;
                let at = if t.arrive.is_some() { q } else { end.line };
                if surfaces(*id, mine, s.stands_on())
                    .is_none_or(|on| landing(on, t.to, &s.moved, at).is_err())
                {
                    return false;
                }
                let far = mine.room_mm(Size::Giant) * 1000;
                !self
                    .near
                    .bodies_within(t.to, [q.x, q.z], far)
                    .iter()
                    .any(|&(o, d)| {
                        o != *id
                            && d < mine
                                .room_mm(self.get(o).map_or(Size::Standard, |b| b.build.size))
                                * 1000
                    })
            };
            if left <= reach && taken(at, &landings) {
                // Taken in turns: the first spot along the end no body's room takes in and no carry lands on. An
                // ordinary link's crossing (#7549): the same, of the spots along its end ([`Controller::land_along`]).
                let spot = match &s.along {
                    Some(along) => along
                        .iter()
                        .copied()
                        .find(|q| roomy(q) && !taken(q.stand, &landings)),
                    None => s
                        .ends
                        .iter()
                        .copied()
                        .find(|q| roomy(q) && !lands(q.stand, &landings)),
                };
                match spot {
                    Some(q) => {
                        respot.push((*id, q));
                        landings.retain(|&(o, _, _)| o != *id);
                        landings.push((*id, t.to, q.stand));
                    }
                    // Its wait spent with none free, it lands on its track's end now and is stepped out of any body's
                    // room once it stands, as a hold taken in turns past HOLD_MAX is.
                    None if last => bound.push((*id, t.speed)),
                    None => {
                        hold.insert(*id);
                    }
                }
            }
        }
        self.bounded.extend(bound);
        for (id, q) in respot {
            if let Some(t) = self.bodies.get_mut(&id).and_then(|s| s.track.as_mut()) {
                t.land_on(q);
            }
        }
        for (id, s) in self.bodies.iter_mut() {
            s.held = s.along.is_some() && hold.contains(id);
            if hold.contains(id) {
                s.landing += 1;
            } else if s.track.is_none() {
                s.landing = 0;
                s.along = None;
                s.ends = Vec::new();
                s.back = None;
            }
        }
        let hold = &hold;
        // One body's step of this tick, into what it gives: the same for a crew's copy and for every other body.
        let step_body = |id: Id, s: &mut Slot, o: &mut Gave| {
            match surfaces(id, s.build.size, s.stands_on()) {
                on if s.returning() && !s.can_land_back(on, dt) => {
                    s.stand_held(id, at, o);
                }
                Some(_) if hold.contains(&id) => {
                    // Held at its track's end: it stands there, still carried, out of "who is near".
                    s.stand_held(id, at, o);
                }
                Some(on) => {
                    let put = s.step_one(id, on, dt, at, o);
                    o.put.push(put);
                }
                None => {
                    o.refused.push((
                        id,
                        Refusal {
                            name: "body-class-unprepared",
                            detail: "the admitted class has no prepared surfaces".into(),
                        },
                    ));
                    o.put.push(false);
                }
            }
        };
        // #6300: each crew's bodies stepped on copies, and kept together or not at all. What each gave waits for its
        // place in body order. No crew or obstacle, no map: every body steps in its run as on its own.
        let crews = joint.crews(at);
        let joined = (!crews.is_empty()
            || joint.has_obstacles()
            || self.crossing.iter().any(|&id| self.guarded_link(id)))
        .then(|| std::sync::Mutex::new(self.step_crews(crews, joint, &step_body, at, tree)));
        let mut slots: Vec<(Id, &mut Slot)> =
            self.bodies.iter_mut().map(|(&id, s)| (id, s)).collect();
        let step_run = |run: &mut [(Id, &mut Slot)]| {
            let mut o = Gave::default();
            let Some(joined) = &joined else {
                for (id, s) in run.iter_mut() {
                    step_body(*id, s, &mut o);
                }
                return o;
            };
            for (id, s) in run.iter_mut() {
                let own = joined
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .remove(id);
                match own {
                    Some(own) => o.join(own),
                    None => step_body(*id, s, &mut o),
                }
            }
            o
        };
        let mut runs: Vec<&mut [(Id, &mut Slot)]> = slots.chunks_mut(BODIES).collect();
        let gave = crate::par::map_mut(&mut runs, threads, 1, |run| step_run(run));
        drop(runs);
        drop(slots);
        let mut put = Vec::with_capacity(self.bodies.len());
        out.samples
            .reserve(gave.iter().map(|g| g.samples.len()).sum::<usize>());
        if !self.unlogged {
            self.log
                .reserve(gave.iter().map(|g| g.log.len()).sum::<usize>());
        }
        for g in gave {
            out.said.extend(g.said);
            if !self.unlogged {
                self.log.extend(g.log);
            }
            out.samples.extend(g.samples);
            out.refused.extend(g.refused);
            put.extend(g.put);
        }
        self.near.put_moved_sorted(
            self.bodies
                .values()
                .zip(put)
                .filter(|(_, put)| *put)
                .map(|(s, _)| &s.moved),
        );
        // Those whose crossing ended are back among the near.
        let bodies = &self.bodies;
        self.crossing.retain(|id| {
            bodies
                .get(id)
                .is_some_and(|s| s.track.as_ref().is_some_and(|t| t.link.is_some()))
        });
        out
    }
}

impl Controller {
    /// Each of `crews`' bodies stepped by `step_body` on a copy, and kept when `joint` admits its crew, else stood
    /// where it was (#6300, [`Controller::step_jointly`]): what each gave, by body.
    fn step_crews(
        &mut self,
        crews: Vec<(Id, Vec<Id>)>,
        joint: &mut dyn Joint,
        step_body: &dyn Fn(Id, &mut Slot, &mut Gave),
        at: Micros,
        tree: Option<&replica::tree::Tree>,
    ) -> BTreeMap<Id, Gave> {
        let mut joined: BTreeMap<Id, Gave> = BTreeMap::new();
        // Probe only moving non-crew bodies on copies. Retain the ordinary output order.
        // A later crew sees earlier crews' admitted paths, and can still stand if its own step conflicts.
        let members: BTreeSet<_> = crews
            .iter()
            .flat_map(|(_, ids)| ids.iter().copied())
            .collect();
        let mut paths = BTreeMap::new();
        let mut blocked = Vec::new();
        for (&id, slot) in &self.bodies {
            if !members.contains(&id)
                && (slot.track.is_some()
                    || slot.glide.is_some()
                    || slot.input.velocity != Vec3::ZERO
                    || slot.moved.linear != Vec3::ZERO)
            {
                let mut copy = slot.clone();
                step_body(id, &mut copy, &mut Gave::default());
                let step = [slot.moved, copy.moved];
                // A glide belongs to its slot's absolute clock. Holding a sample
                // here would skip part of its path before the scheduled handoff.
                // Keep its actual proposal visible to crews admitting their walks.
                if slot.glide.is_some()
                    || slot.moved.pose == copy.moved.pose
                    || joint.passes(self, step)
                {
                    paths.insert(id, step);
                } else {
                    blocked.push(id);
                }
            }
        }
        self.reserve_crossings(tree, &mut paths, &mut blocked);
        // The step was tried on a copy. Stand at the original supported point and
        // retain the order. No rejected sample reaches the index or the log.
        for id in blocked {
            if let Some(slot) = self.bodies.get_mut(&id) {
                let mut out = Gave::default();
                slot.stand_held(id, at, &mut out);
                slot.blocked_link(id, &mut out);
                joined.insert(id, out);
            }
        }
        for (key, crew) in crews {
            let mut tried: Vec<(Id, Slot, Gave)> = Vec::new();
            for id in crew {
                if joined.contains_key(&id) || tried.iter().any(|t| t.0 == id) {
                    continue;
                }
                let Some(s) = self.bodies.get(&id) else {
                    continue;
                };
                let (mut copy, mut o) = (s.clone(), Gave::default());
                step_body(id, &mut copy, &mut o);
                tried.push((id, copy, o));
            }
            if tried.is_empty() {
                continue;
            }
            let path = |id: Id| {
                if let Some(pair) = paths.get(&id) {
                    return Some(*pair);
                }
                let old = *self.body(id)?;
                let next = tried.iter().find(|t| t.0 == id).map_or(old, |t| t.1.moved);
                Some([old, next])
            };
            let admitted = joint.admit(key, at, self, &path);
            for (id, copy, mut o) in tried {
                let Some(s) = self.bodies.get_mut(&id) else {
                    continue;
                };
                if admitted {
                    paths.insert(id, [s.moved, copy.moved]);
                    *s = copy;
                } else {
                    o = Gave::default();
                    s.stand_held(id, at, &mut o);
                }
                joined.insert(id, o);
            }
        }
        joined
    }
}

/// `v` cut to the gait of `ground` across the ground (x and z, #3225): as asked on dry ground, else no faster than
/// wading's or swimming's speed.
pub(crate) fn gait_cut(v: Vec3, ground: Ground) -> Vec3 {
    let most = match ground {
        Ground::Dry => return v,
        Ground::Wading => crate::gaits::WADE.speed,
        Ground::Water => crate::gaits::SWIM.speed,
    };
    let len = (i128::from(v.x).pow(2) + i128::from(v.z).pow(2)).isqrt();
    if len <= i128::from(most) {
        return v;
    }
    let cut = |c: i64| (i128::from(c) * i128::from(most) / len) as i64;
    Vec3::new(cut(v.x), v.y, cut(v.z))
}

/// A carry waits at its track's end while another body stands within this of where it lands, µm: two personal radii
/// and slack, as the walk skill keeps them apart (`skills::route`, `ROOM` and `SLACK`, #4215).
pub const LANDING_ROOM: i64 = 315_000;
/// The most ticks a carry waits at its track's end for a body standing where it lands (2 s at 20 ticks a second).
pub const LANDING_WAIT: u32 = 40;
/// The most ticks a carry taken in turns is held at its track's end (#6263), whatever its order: 16 s at 20 ticks a
/// second, the ladder's END (15 s, whose clock starts as the hold does) and a second, so that the ladder's last rung,
/// a carry back where the point it began at is free, comes first where it can. Then it lands on its track's end, a
/// point on the surface, and is stepped out of any body's room ([`Controller::landed_by_bound`]).
pub const HOLD_MAX: u32 = 320;

/// The most bodies one thread steps at a time in [`Controller::step_on`].
const BODIES: usize = 256;

/// What stepping a run of bodies gave, in body order, and whether each takes its new place in "who is near".
#[derive(Default)]
struct Gave {
    said: Vec<(Id, Line, Micros)>,
    log: Vec<Logged>,
    samples: Vec<HandOff>,
    refused: Vec<(Id, Refusal)>,
    put: Vec<bool>,
}

impl Gave {
    /// What one body gave on its own, after what the bodies before it gave.
    fn join(&mut self, own: Gave) {
        self.said.extend(own.said);
        self.log.extend(own.log);
        self.samples.extend(own.samples);
        self.refused.extend(own.refused);
        self.put.extend(own.put);
    }
}

impl Slot {
    /// A tick it stands through where it is, held (at its track's end while a body is in its landing's way, or with
    /// its crew, #6300): its voice and its input's record go on, it moves at no speed, and it is not put again in "who
    /// is near".
    fn stand_held(&mut self, id: Id, at: Micros, o: &mut Gave) {
        self.speak(id, at, &mut o.said);
        self.log(id, at, &mut o.log);
        self.moved.linear = Vec3::ZERO;
        o.put.push(false);
    }

    /// The ground whose surfaces it steps on: its own, or, while carried, the one its carry lands it on.
    fn stands_on(&self) -> Ground {
        match self.track {
            Some(_) => self.lands.unwrap_or(Ground::Dry),
            None => self.ground,
        }
    }

    /// One step of the glide `g` begun at `from` ([`Glide`]): the body to where the glide has it at `at`, the time this
    /// step brings it to (the runner steps the controller with its tick's end), moving at the step's displacement over
    /// `dt`; at its end, landed on `g.land`'s surface as a track's end lands it, or
    /// held at `to` with no land. A refused landing prevents departure or pauses a glide under way.
    #[allow(clippy::too_many_arguments)]
    fn glide_one(
        &mut self,
        id: Id,
        g: Glide,
        from: Vec3,
        surfaces: &BTreeMap<Id, Surface>,
        dt: Micros,
        at: Micros,
        o: &mut Gave,
    ) {
        if dt <= 0 {
            self.glide = None;
            o.refused.push((
                id,
                Refusal {
                    name: "tick-not-positive",
                    detail: format!("{dt} µs"),
                },
            ));
            return;
        }
        let landed = match g
            .land
            .map(|floor| landing(surfaces, floor, &self.moved, g.to))
            .transpose()
        {
            Ok(b) => b,
            Err(r) => {
                if self.moved.pose.position == from {
                    self.glide = None;
                } else if let Some((g, _)) = &mut self.glide {
                    g.from_at = g.from_at.saturating_add(dt);
                    g.by = g.by.saturating_add(dt);
                }
                o.refused.push((id, r));
                return;
            }
        };
        let end = at;
        let p = g.along(from, &self.glide_via, end);
        let old = self.moved.pose.position;
        let v = |a: i64, b: i64| ((i128::from(b - a) * 1_000_000) / i128::from(dt)) as i64;
        self.moved.linear = Vec3::new(v(old.x, p.x), v(old.y, p.y), v(old.z, p.z));
        self.moved.pose.position = p;
        if let Some(mut b) = landed.filter(|_| end >= g.by) {
            self.glide = None;
            b.linear = self.moved.linear;
            self.moved = b;
            self.input.velocity = Vec3::ZERO;
            self.touched = true;
        }
        self.moved.pose.orientation = self.input.facing;
    }

    /// One body's step on its surface, as [`Controller::step`] gives it; whether it takes its new place in "who is
    /// near".
    fn step_one(
        &mut self,
        id: Id,
        surfaces: &BTreeMap<Id, Surface>,
        dt: Micros,
        at: Micros,
        o: &mut Gave,
    ) -> bool {
        self.speak(id, at, &mut o.said);
        self.log(id, at, &mut o.log);
        if let Some((g, from)) = self.glide {
            self.glide_one(id, g, from, surfaces, dt, at, o);
            return true;
        }
        if let Some(t) = self.track.as_mut() {
            let returning = self.trip.as_ref().is_some_and(|r| r.returning);
            let result = t.advance(&mut self.moved, surfaces, dt, returning);
            if result.is_ok() {
                self.moved.pose.orientation = self.input.facing;
            }
            match result {
                Ok(true) => {
                    self.trip = None;
                    self.track = None;
                    self.out_to = None;
                    self.track_activity = None;
                    self.ground = self.lands.take().unwrap_or(Ground::Dry);
                    self.input.velocity = Vec3::ZERO;
                    // A changed input: logged at the next step (B2's `touched`).
                    self.touched = true;
                }
                Ok(false) => {
                    self.track_started = true;
                    if let Some(trip) = self.trip.as_mut() {
                        trip.wait = 0;
                    }
                }
                Err(r) => {
                    if !self.track_started {
                        self.trip = None;
                        self.track = None;
                        self.out_to = None;
                        self.track_activity = None;
                        self.lands = None;
                    }
                    o.refused.push((id, r));
                }
            }
            return self.track.as_ref().is_none_or(|t| t.link.is_none());
        }
        self.moved.pose.orientation = self.input.facing;
        // Standing still with no velocity asked: the mover would leave it as it is.
        if self.input.velocity == Vec3::ZERO && self.moved.linear == Vec3::ZERO {
            return false;
        }
        let Support::Surface { surface, .. } = self.moved.pose.support else {
            o.refused.push((
                id,
                Refusal {
                    name: "support-not-surface",
                    detail: replica::world_model::show(id),
                },
            ));
            return false;
        };
        let Some(on) = surfaces.get(&surface) else {
            o.refused.push((
                id,
                Refusal {
                    name: "no-surface",
                    detail: replica::world_model::show(surface),
                },
            ));
            return false;
        };
        let input = ControllerInput {
            velocity: gait_cut(self.input.velocity, self.ground),
            mode: self.input.mode,
        };
        match on.step(&mut self.moved, input, dt, at) {
            Ok(Some(h)) => o.samples.push(h),
            Ok(None) => {}
            Err(r) => o.refused.push((id, r)),
        }
        true
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use replica::encode::encode;
    use replica::ids::Scope;

    /// #3213: the input log's bytes written straight are T0's encoding of its record, for every shape of input.
    #[test]
    fn bytes_are_the_records_encoding() {
        let body = Id::new(Scope([0x9b; 16]), 70_000).expect("an id");
        let name = |n: &str| Name::new(n).expect("a name");
        let mut inputs = vec![Input::neutral(Quat::IDENTITY)];
        for (v, stance) in [
            (Vec3::new(1_400_000, 0, -23), Stance::Sit),
            (Vec3::new(-1, 24, -70_000_000_000), Stance::Lie),
            (Vec3::new(255, -256, 65_536), Stance::Stand),
        ] {
            let mut i = Input::neutral(Quat::IDENTITY);
            (i.velocity, i.stance) = (v, stance);
            inputs.push(i);
        }
        let mut held = Input::neutral(Quat::IDENTITY);
        held.moves
            .insert(name("souls:hand-left"), name("souls:wave"));
        held.moves
            .insert(name("souls:hand-right"), name("souls:hold"));
        inputs.push(held);
        for gaze in [
            Gaze::Point(Vec3::new(3_000_000, 1_600_000, 0)),
            Gaze::Node(body),
        ] {
            let mut i = Input::neutral(Quat::IDENTITY);
            i.gaze = gaze;
            inputs.push(i);
        }
        for at in [0, 23, 50_000, -7, 1 << 40] {
            for i in &inputs {
                let want = encode(&i.record(at, body)).expect("encodes");
                assert_eq!(i.bytes(at, body), want, "{i:?} at {at}");
            }
        }
    }
}

#[cfg(test)]
mod class_tests {
    use super::*;
    use crate::ground::Piece;
    use replica::bodies::{Class, Resource, Want};
    use replica::ids::Scope;
    fn fixture() -> (Id, Family, Surface) {
        let id = Id::new(Scope([0x65; 16]), 1).unwrap();
        let family = Family {
            name: Name::new("souls:humanoid").unwrap(),
            resources: vec![Resource {
                name: Name::new("souls:legs").unwrap(),
                class: Class::Locomotion,
                slot: None,
            }],
        };
        let pc = Piece {
            outline: vec![vec![
                [-10000, 0, -10000],
                [10000, 0, -10000],
                [10000, 0, 10000],
                [-10000, 0, 10000],
            ]],
            vertices: vec![
                [-10000, 0, -10000],
                [10000, 0, -10000],
                [10000, 0, 10000],
                [-10000, 0, 10000],
            ],
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            ground: crate::gaits::Ground::Dry,
        };
        (id, family, Surface::new(id, vec![pc]))
    }
    #[test]
    fn admitted_hover_survives_the_first_and_following_controller_ticks() {
        let (id, family, surface) = fixture();
        let build = Build {
            size: Size::Large,
            hover_mm: 900,
            ..Build::STANDARD
        };
        let body = surface
            .place_built(
                id,
                Frame {
                    node: id,
                    slot: None,
                },
                Vec3::ZERO,
                Quat::IDENTITY,
                build,
            )
            .unwrap();
        let mut c = Controller::new();
        c.add_built(family, body, build).unwrap();
        let shape = SkillShape {
            name: Name::new("souls:walk").unwrap(),
            claims: vec![Want::All(Class::Locomotion)],
            blocks: Vec::new(),
            cancelled_by: Vec::new(),
        };
        let driver = c.claim(id, &shape).unwrap();
        c.set(
            id,
            driver,
            Part::Velocity(Vec3::new(1_000, 0, 0), Mode::Surface),
        )
        .unwrap();
        let floors = BTreeMap::from([(id, surface)]);
        let mut previous_x = 0;
        for at in [50_000, 100_000] {
            let out = c.step_on_selected(
                |_, size, _| (size == Size::Large).then_some(&floors),
                50_000,
                at,
                1,
            );
            assert!(out.refused.is_empty());
            assert!(!out.samples.is_empty());
            assert!(c.body(id).unwrap().pose.position.x > previous_x);
            previous_x = c.body(id).unwrap().pose.position.x;
            assert_eq!(c.body(id).unwrap().pose.position.y, 900_000);
            assert_eq!(c.body(id).unwrap().pose.support, build.support(id));
        }
    }
    #[test]
    fn current_point_certificate_keeps_motion_and_refuses_changed_admission_atomically() {
        let (id, family, surface) = fixture();
        let pc = surface.pieces()[0].clone();
        let mut far = pc.clone();
        for v in &mut far.vertices {
            v[0] -= 100_000;
        }
        for ring in &mut far.outline {
            for v in ring {
                v[0] -= 100_000;
            }
        }
        let old = Surface::new(id, vec![far, pc]);
        let moved = old
            .place(
                id,
                Frame {
                    node: id,
                    slot: None,
                },
                Vec3::new(1_000_000, 0, -1_000_000),
                Quat::IDENTITY,
            )
            .unwrap();
        assert_eq!(moved.piece, 1);
        let mut c = Controller::new();
        c.add(family, moved).unwrap();
        let shape = SkillShape {
            name: Name::new("souls:walk").unwrap(),
            claims: vec![Want::All(Class::Locomotion)],
            blocks: vec![],
            cancelled_by: vec![],
        };
        let driver = c.claim(id, &shape).unwrap();
        c.set(
            id,
            driver,
            Part::Velocity(Vec3::new(1_000, 0, 0), Mode::Surface),
        )
        .unwrap();
        let target = PreparedRebind {
            before: c.build_basis(id).unwrap(),
            triangle: surface.rebind_triangle(0, moved.tri, 0).unwrap(),
        };
        c.set(
            id,
            driver,
            Part::Velocity(Vec3::new(2_000, 0, 0), Mode::Surface),
        )
        .unwrap();
        c.set(
            id,
            driver,
            Part::Facing(Quat::from_yaw_mdeg(30_000).unwrap()),
        )
        .unwrap();
        assert_eq!(
            c.check_build(&target.before).unwrap_err().name,
            "body-change-stale"
        );
        let out = c.step(&BTreeMap::from([(id, old)]), 50_000, 50_000);
        assert!(out.refused.is_empty());
        let current = c.build_basis(id).unwrap();
        assert_ne!(
            current.moved.pose.position,
            target.before.moved.pose.position
        );
        assert_ne!(current.input.velocity, target.before.input.velocity);
        assert_ne!(current.input.facing, target.before.input.facing);
        let certified = c.certify_rebinds(std::slice::from_ref(&target)).unwrap();
        assert_eq!(certified[0].0, current);
        assert_eq!(certified[0].1.pose, current.moved.pose);
        assert_eq!(certified[0].1.linear, current.moved.linear);
        c.set(
            id,
            driver,
            Part::Velocity(Vec3::new(3_000, 0, 0), Mode::Surface),
        )
        .unwrap();
        let drifted = c.build_basis(id).unwrap();
        assert_eq!(
            c.check_rebinds(&certified).unwrap_err().name,
            "edit.body-stale"
        );
        assert_eq!(c.build_basis(id).unwrap(), drifted);
        c.set(
            id,
            driver,
            Part::Velocity(current.input.velocity, current.input.mode),
        )
        .unwrap();
        assert_eq!(c.build_basis(id).unwrap(), current);
        assert_eq!(
            c.commit_rebinds(&certified, || Err::<(), _>(Refusal {
                name: "paired-refusal",
                detail: String::new()
            }))
            .unwrap_err()
            .name,
            "paired-refusal"
        );
        assert_eq!(c.build_basis(id).unwrap(), current);
        c.commit_rebinds(&certified, || Ok(())).unwrap();
        let mut rebound = current.clone();
        rebound.moved.piece = 0;
        assert_eq!(c.build_basis(id).unwrap(), rebound);
        assert_eq!(c.input(id), Some(&current.input));
        assert_eq!(current.moved.piece, 1);
        assert_eq!(certified[0].1.piece, 0);
        for change in 0..7 {
            let slot = c.bodies.get_mut(&id).unwrap();
            match change {
                0 => slot.moved.pose.position.x = 100_000_000,
                1 => slot.moved.pose.position.y += 1,
                2 => slot.build.size = replica::kinds::sizes::Size::Large,
                3 => slot.moved.pose.frame.slot = Some(1),
                4 => slot.moved.pose.support = Support::Slot,
                5 => {
                    slot.track = Some(Track {
                        link: None,
                        line: vec![],
                        speed: 1,
                        to: id,
                        arrive: None,
                        hold: false,
                    })
                }
                _ => slot.moved.pose.frame.node = Id::new(Scope([0x66; 16]), 2).unwrap(),
            }
            let changed = c.build_basis(id).unwrap();
            let stale = c
                .certify_rebinds(std::slice::from_ref(&target))
                .unwrap_err();
            assert_eq!(stale.name, "edit.body-stale", "case {change}");
            // #8744: raised off its ground where it stands, the ground is what differs; every other case is the body.
            let said = if change == 1 {
                GROUND_CHANGED
            } else {
                BODY_MOVED
            };
            assert_eq!(stale.detail, said, "case {change}");
            assert_eq!(c.build_basis(id).unwrap(), changed);
            let slot = c.bodies.get_mut(&id).unwrap();
            slot.moved = current.moved;
            slot.build = current.build;
            slot.input = current.input.clone();
            slot.track = current.track.clone();
        }
        c.claim(
            id,
            &SkillShape {
                name: Name::new("souls:observe").unwrap(),
                claims: vec![],
                blocks: vec![],
                cancelled_by: vec![],
            },
        )
        .unwrap();
        let changed = c.build_basis(id).unwrap();
        assert_ne!(changed.claims, current.claims);
        let gone = Controller::new()
            .certify_rebinds(std::slice::from_ref(&target))
            .unwrap_err();
        assert_eq!(
            (gone.name, gone.detail.as_str()),
            ("edit.body-stale", BODY_LEFT)
        );
        assert_eq!(
            c.certify_rebinds(&[target]).unwrap_err().name,
            "edit.body-stale"
        );
        assert_eq!(c.build_basis(id).unwrap(), changed);
        for said in [BODY_LEFT, BODY_MOVED, GROUND_CHANGED] {
            assert!(said.ends_with("; next: ask again"), "{said}");
        }
    }

    #[test]
    fn a_body_that_walked_out_of_its_prepared_triangle_is_placed_again_on_the_kept_surfaces() {
        let (id, family, surface) = fixture();
        let frame = Frame {
            node: id,
            slot: None,
        };
        let moved = surface
            .place(id, frame, Vec3::new(-50_000, 0, 0), Quat::IDENTITY)
            .unwrap();
        let mut c = Controller::new();
        c.add(family, moved).unwrap();
        let shape = SkillShape {
            name: Name::new("souls:walk").unwrap(),
            claims: vec![Want::All(Class::Locomotion)],
            blocks: Vec::new(),
            cancelled_by: Vec::new(),
        };
        let driver = c.claim(id, &shape).unwrap();
        c.set(
            id,
            driver,
            Part::Velocity(Vec3::new(1_000_000, 0, 0), Mode::Surface),
        )
        .unwrap();
        let before = c.build_basis(id).unwrap();
        let kept = crate::walk::town::RebindSurfaces(BTreeMap::from([(
            (before.build.size, id),
            (surface.clone(), 0),
        )]));
        let prepared = kept.place(std::slice::from_ref(&before)).unwrap();
        assert!(matches!(
            c.certify_or_walked(&prepared).unwrap(),
            Certified::Ready(_)
        ));
        let surfaces = BTreeMap::from([(id, surface)]);
        let mut at = 0;
        while prepared[0].triangle.contains(c.body(id).unwrap()) {
            at += 50_000;
            assert!(at < 100_000_000, "the body never left its triangle");
            assert!(c.step(&surfaces, 50_000, at).refused.is_empty());
        }
        let current = c.build_basis(id).unwrap();
        assert_ne!(current.moved.tri, before.moved.tri);
        // The old certificate refuses, by its existing name; the distinct outcome only says the body walked on.
        assert!(matches!(
            c.certify_or_walked(&prepared).unwrap(),
            Certified::WalkedOn
        ));
        assert_eq!(
            c.certify_rebinds(&prepared).unwrap_err().name,
            "edit.body-stale"
        );
        assert_eq!(c.build_basis(id).unwrap(), current);
        // Placed again, as it stands now, on the same kept surfaces: no rebuild, map or search.
        let again = kept.place(std::slice::from_ref(&current)).unwrap();
        let Certified::Ready(certified) = c.certify_or_walked(&again).unwrap() else {
            panic!("the reprepared certificate holds");
        };
        c.commit_rebinds(&certified, || Ok(())).unwrap();
        let mut expected = current.clone();
        expected.moved.piece = certified[0].1.piece;
        expected.moved.tri = certified[0].1.tri;
        assert_eq!(c.build_basis(id).unwrap(), expected);
        assert_eq!(c.input(id), Some(&current.input));
        assert_eq!(c.body(id).unwrap().pose, current.moved.pose);
        assert_eq!(c.body(id).unwrap().linear, current.moved.linear);
        let x = c.body(id).unwrap().pose.position.x;
        assert!(c.step(&surfaces, 50_000, at + 50_000).refused.is_empty());
        assert!(c.body(id).unwrap().pose.position.x > x);
        // A changed admission still refuses by its existing name, never as walked on.
        c.bodies.get_mut(&id).unwrap().moved.pose.position.y += 1;
        assert_eq!(
            c.certify_or_walked(&again).unwrap_err().name,
            "edit.body-stale"
        );
    }

    #[test]
    fn prepared_topology_rebind_preserves_active_state_and_moves_on_the_next_tick() {
        let (id, family, surface) = fixture();
        let pc = surface.pieces()[0].clone();
        let mut far = pc.clone();
        for v in &mut far.vertices {
            v[0] -= 100_000;
        }
        for ring in &mut far.outline {
            for v in ring {
                v[0] -= 100_000;
            }
        }
        let old = Surface::new(id, vec![far, pc]);
        let frame = Frame {
            node: id,
            slot: None,
        };
        let moved = old.place(id, frame, Vec3::ZERO, Quat::IDENTITY).unwrap();
        assert_eq!(moved.piece, 1);
        let mut c = Controller::new();
        c.add(family, moved).unwrap();
        let shape = SkillShape {
            name: Name::new("souls:walk").unwrap(),
            claims: vec![Want::All(Class::Locomotion)],
            blocks: Vec::new(),
            cancelled_by: Vec::new(),
        };
        let driver = c.claim(id, &shape).unwrap();
        c.set(
            id,
            driver,
            Part::Velocity(Vec3::new(1_000, 0, 0), Mode::Surface),
        )
        .unwrap();
        let before = c.build_basis(id).unwrap();
        let mut after = surface
            .place(id, frame, Vec3::ZERO, Quat::IDENTITY)
            .unwrap();
        after.linear = moved.linear;
        assert_eq!(after.piece, 0);
        let prepared = vec![(before.clone(), after)];
        assert_eq!(
            c.commit_rebinds(&prepared, || Err::<(), _>(Refusal {
                name: "paired-refusal",
                detail: String::new()
            }))
            .unwrap_err()
            .name,
            "paired-refusal"
        );
        assert_eq!(c.build_basis(id).unwrap(), before);
        c.set(
            id,
            driver,
            Part::Velocity(Vec3::new(2_000, 0, 0), Mode::Surface),
        )
        .unwrap();
        let changed = c.build_basis(id).unwrap();
        assert_eq!(
            c.commit_rebinds(&prepared, || Ok(())).unwrap_err().name,
            "edit.body-stale"
        );
        assert_eq!(c.build_basis(id).unwrap(), changed);
        let current = vec![(changed.clone(), after)];
        c.commit_rebinds(&current, || Ok(())).unwrap();
        let mut expected = changed;
        expected.moved.piece = after.piece;
        expected.moved.tri = after.tri;
        assert_eq!(c.build_basis(id).unwrap(), expected);
        let out = c.step(&BTreeMap::from([(id, surface)]), 50_000, 50_000);
        assert!(out.refused.is_empty());
        assert!(!out.samples.is_empty());
        assert!(c.body(id).unwrap().pose.position.x > 0);
        c.slot_in(
            id,
            driver,
            Frame {
                node: id,
                slot: Some(1),
            },
            100_000,
        )
        .unwrap();
        let slot = c.build_basis(id).unwrap();
        let called = std::cell::Cell::new(false);
        assert_eq!(
            c.commit_rebinds(&[(slot.clone(), slot.moved)], || {
                called.set(true);
                Ok(())
            })
            .unwrap_err()
            .name,
            "edit.body-stale"
        );
        assert!(!called.get());
        assert_eq!(c.build_basis(id).unwrap(), slot);
    }

    /// #7427: a height change keeps the body where it is; a class or hover change is refused by name.
    #[test]
    fn a_height_is_admitted_alone_and_a_class_change_is_refused() {
        let (id, family, surface) = fixture();
        let frame = Frame {
            node: id,
            slot: None,
        };
        let moved = surface
            .place(id, frame, Vec3::ZERO, Quat::IDENTITY)
            .unwrap();
        let mut c = Controller::new();
        c.add(family, moved).unwrap();
        let short = Build {
            height_mm: 1_500,
            ..Build::STANDARD
        };
        c.admit_height(id, short).unwrap();
        assert_eq!(c.build(id), Some(short));
        assert_eq!(c.body(id).unwrap().height_mm, short.height_mm);
        assert_eq!(c.body(id).map(|b| b.pose), Some(moved.pose));
        for other in [
            Build {
                size: Size::Small,
                ..short
            },
            Build {
                hover_mm: 10,
                ..short
            },
            Build {
                grip_mm: Some(900),
                ..short
            },
        ] {
            let e = c.admit_height(id, other).unwrap_err();
            assert_eq!(e.name, "body-change-class");
        }
        assert_eq!(c.build(id), Some(short));
        let nobody = Id::new(id.scope(), 99).unwrap();
        assert_eq!(
            c.admit_height(nobody, short).unwrap_err().name,
            "body-unknown"
        );
    }

    #[test]
    fn refused_and_stale_build_commits_preserve_all_controller_state() {
        let (id, family, surface) = fixture();
        let moved = surface
            .place(
                id,
                Frame {
                    node: id,
                    slot: None,
                },
                Vec3::ZERO,
                Quat::IDENTITY,
            )
            .unwrap();
        let mut c = Controller::new();
        c.add(family, moved).unwrap();
        let basis = c.build_basis(id).unwrap();
        let small = Build {
            size: Size::Small,
            ..Build::STANDARD
        };
        let refusal = c
            .commit_build(&basis, moved, small, || {
                Err::<(), _>(Refusal {
                    name: "paired-refusal",
                    detail: String::new(),
                })
            })
            .unwrap_err();
        assert_eq!(refusal.name, "paired-refusal");
        assert_eq!(c.build_basis(id).unwrap(), basis);
        let shape = SkillShape {
            name: Name::new("souls:walk").unwrap(),
            claims: vec![Want::All(Class::Locomotion)],
            blocks: Vec::new(),
            cancelled_by: Vec::new(),
        };
        let driver = c.claim(id, &shape).unwrap();
        c.set(
            id,
            driver,
            Part::Velocity(Vec3::new(1000, 0, 0), Mode::Surface),
        )
        .unwrap();
        let current = c.build_basis(id).unwrap();
        let called = std::cell::Cell::new(false);
        assert_eq!(
            c.commit_build(&basis, moved, small, || {
                called.set(true);
                Ok(())
            })
            .unwrap_err()
            .name,
            "body-change-stale"
        );
        assert!(!called.get());
        assert_eq!(c.build_basis(id).unwrap(), current);
    }

    /// A body on the fixture's floor at `x` µm, its legs claimed by a walk, and the floors to step it on (P4d).
    fn gliding() -> (Id, Controller, BTreeMap<Id, Surface>) {
        let (id, family, surface) = fixture();
        let body = surface
            .place(
                id,
                Frame {
                    node: id,
                    slot: None,
                },
                Vec3::ZERO,
                Quat::IDENTITY,
            )
            .unwrap();
        let mut c = Controller::new();
        c.add(family, body).unwrap();
        (id, c, BTreeMap::from([(id, surface)]))
    }

    /// Steps `c` from `from` to `to` (µs) a 50 ms tick at a time, each step's body position and orientation kept.
    fn glide_ticks(
        c: &mut Controller,
        id: Id,
        floors: &BTreeMap<Id, Surface>,
        from: Micros,
        to: Micros,
    ) -> Vec<(Micros, Vec3, Quat)> {
        let mut out = Vec::new();
        let mut at = from;
        while at < to {
            // Stepped as the runner steps it: with the time the step brings the bodies to.
            let stepped = c.step(floors, 50_000, at + 50_000);
            assert!(stepped.refused.is_empty(), "{:?}", stepped.refused);
            let b = c.body(id).unwrap();
            out.push((at + 50_000, b.pose.position, b.pose.orientation));
            at += 50_000;
        }
        out
    }

    const GLIDE_TO: Vec3 = Vec3 {
        x: 0,
        y: 0,
        z: 554_000,
    };

    #[test]
    fn an_outsider_glide_keeps_its_clock_and_the_crew_sees_its_path() {
        struct Watch {
            glide: Id,
            crew: Id,
            seen: Vec<[Vec3; 2]>,
        }
        impl Joint for Watch {
            fn crews(&mut self, _: Micros) -> Vec<(Id, Vec<Id>)> {
                vec![(self.crew, vec![self.crew])]
            }
            fn passes(&self, _: &Controller, _: [Moved; 2]) -> bool {
                false
            }
            fn admit(
                &mut self,
                _: Id,
                _: Micros,
                _: &Controller,
                path: &dyn Fn(Id) -> Option<[Moved; 2]>,
            ) -> bool {
                self.seen
                    .push(path(self.glide).unwrap().map(|b| b.pose.position));
                true
            }
        }
        let (id, mut c, floors) = gliding();
        let crew = Id::new(id.scope(), 2).unwrap();
        let other = floors[&id]
            .place(
                crew,
                c.body(id).unwrap().pose.frame,
                Vec3::new(3_000_000, 0, 0),
                Quat::IDENTITY,
            )
            .unwrap();
        c.add(c.claims(id).unwrap().family().clone(), other)
            .unwrap();
        let mut watch = Watch {
            glide: id,
            crew,
            seen: vec![],
        };
        let glide = Glide {
            to: GLIDE_TO,
            from_at: 0,
            by: 600_000,
            land: None,
        };
        let via = [Vec3::new(60_000, 0, 250_000)];
        c.glide_along(id, glide, via.to_vec()).unwrap();
        let mut prev = Vec3::ZERO;
        for tick in 1..=12 {
            let at = tick * 50_000;
            let out = c.step_jointly(|_, _, _| Some(&floors), 50_000, at, 1, &mut watch);
            assert!(out.refused.is_empty());
            let expected = glide.along(Vec3::ZERO, &via, at);
            assert_eq!(c.body(id).unwrap().pose.position, expected, "at {at}");
            assert_eq!(watch.seen.last(), Some(&[prev, expected]));
            prev = expected;
        }
        assert_eq!(prev, GLIDE_TO);
        assert!(c.carried(id));
    }

    /// (a) A glide of 554 mm over 600 ms moves the body at most 70 mm in any one 50 ms step (the eased curve's peak
    /// is 1.5 times the mean, 69.25 mm), only ever toward its end, and is exactly at it after the step at 550 ms.
    #[test]
    fn a_glide_is_eased_bounded_and_ends_exactly_at_its_point() {
        let (id, mut c, floors) = gliding();
        c.glide(
            id,
            Glide {
                to: GLIDE_TO,
                from_at: 0,
                by: 600_000,
                land: None,
            },
        )
        .unwrap();
        let ticks = glide_ticks(&mut c, id, &floors, 0, 800_000);
        let mut was = Vec3::ZERO;
        for (t, p, _) in &ticks {
            let d = p.z - was.z;
            assert!((0..=70_000).contains(&d), "a step of {d} µm to {t}");
            assert_eq!((p.x, p.y), (0, 0));
            was = *p;
        }
        assert_eq!(ticks[11].0, 550_000 + 50_000, "the step at 550 ms");
        assert_eq!(
            ticks[11].1, GLIDE_TO,
            "at its point after the step at 550 ms"
        );
        assert_ne!(ticks[10].1, GLIDE_TO, "not before");
        assert!(
            ticks[12..].iter().all(|(_, p, _)| *p == GLIDE_TO),
            "held there"
        );
        assert!(c.carried(id), "with no land, still the world's");
        assert_eq!(
            c.body(id).unwrap().linear,
            Vec3::ZERO,
            "standing still at its point"
        );
    }

    /// (b) With a land it is stood on that floor at its end and no longer carried; with none it stays carried at `to`.
    #[test]
    fn a_glide_with_a_land_stands_the_body_and_one_without_holds_it() {
        let (id, mut c, floors) = gliding();
        c.glide(
            id,
            Glide {
                to: GLIDE_TO,
                from_at: 0,
                by: 600_000,
                land: Some(id),
            },
        )
        .unwrap();
        glide_ticks(&mut c, id, &floors, 0, 600_000);
        assert!(!c.carried(id), "landed");
        let b = *c.body(id).unwrap();
        let placed = floors[&id]
            .place(
                id,
                Frame {
                    node: id,
                    slot: None,
                },
                GLIDE_TO,
                Quat::IDENTITY,
            )
            .unwrap();
        assert_eq!(b.pose, placed.pose, "stood as the floor places it");
        assert_eq!((b.piece, b.tri), (placed.piece, placed.tri));
        assert_eq!(c.input(id).unwrap().velocity, Vec3::ZERO);

        let (id, mut c, floors) = gliding();
        c.glide(
            id,
            Glide {
                to: GLIDE_TO,
                from_at: 0,
                by: 600_000,
                land: None,
            },
        )
        .unwrap();
        glide_ticks(&mut c, id, &floors, 0, 1_000_000);
        assert!(c.carried(id), "no land: still carried");
        assert_eq!(c.body(id).unwrap().pose.position, GLIDE_TO);
    }

    /// (c) A glide asked while one is under way replaces it, beginning where the body is.
    #[test]
    fn a_replacing_glide_begins_where_the_body_is() {
        let (id, mut c, floors) = gliding();
        c.glide(
            id,
            Glide {
                to: GLIDE_TO,
                from_at: 0,
                by: 600_000,
                land: None,
            },
        )
        .unwrap();
        let ticks = glide_ticks(&mut c, id, &floors, 0, 200_000);
        let mid = ticks.last().unwrap().1;
        assert!(mid.z > 0 && mid.z < GLIDE_TO.z, "part way: {mid:?}");
        c.glide(
            id,
            Glide {
                to: Vec3::ZERO,
                from_at: 200_000,
                by: 400_000,
                land: Some(id),
            },
        )
        .unwrap();
        let back = glide_ticks(&mut c, id, &floors, 200_000, 400_000);
        let mut was = mid;
        for (_, p, _) in &back {
            assert!(
                p.z <= was.z && was.z - p.z <= mid.z,
                "back from {mid:?}: {p:?}"
            );
            was = *p;
        }
        assert_eq!(back.last().unwrap().1, Vec3::ZERO);
        assert!(!c.carried(id));
    }

    fn owned_track(id: Id) -> Track {
        Track {
            link: None,
            line: vec![GLIDE_TO],
            speed: 100_000,
            to: id,
            arrive: None,
            hold: false,
        }
    }

    type TrackState = (
        Moved,
        Input,
        Option<Track>,
        Option<(Glide, Vec3)>,
        i64,
        u32,
        bool,
    );

    fn track_state(c: &Controller, id: Id) -> TrackState {
        let s = c.get(id).unwrap();
        (
            s.moved,
            s.input.clone(),
            s.track.clone(),
            s.glide,
            s.track_len,
            s.landing,
            s.touched,
        )
    }

    #[test]
    fn activity_track_ownership_survives_only_owned_replacements() {
        let (id, mut c, floors) = gliding();
        let other = Id::new(Scope([0x66; 16]), 2).unwrap();
        let original = owned_track(id);
        assert!(
            c.prepare_activity_track_cancel(id, id, &floors)
                .unwrap()
                .is_none()
        );
        for replacement in [
            original.clone(),
            Track {
                speed: original.speed + 1,
                ..original.clone()
            },
        ] {
            c.carry_for_activity(id, id, original.clone()).unwrap();
            let checked = c
                .prepare_activity_track_cancel(id, id, &floors)
                .unwrap()
                .unwrap();
            c.carry_on(id, replacement).unwrap();
            c.cancel_activity_track(checked);
            assert!(c.carried(id));
            assert!(
                c.prepare_activity_track_cancel(id, id, &floors)
                    .unwrap()
                    .is_none()
            );
        }
        c.carry_for_activity(id, id, original.clone()).unwrap();
        assert!(
            c.prepare_activity_track_cancel(id, other, &floors)
                .unwrap()
                .is_none()
        );
        assert!(c.carry(id, original.clone()).is_err());
        assert!(
            c.carry_on(
                id,
                Track {
                    link: Some(id),
                    ..original.clone()
                }
            )
            .is_err()
        );
        let _prepared = c
            .prepare_activity_track_cancel(id, id, &floors)
            .unwrap()
            .unwrap();
        let before = track_state(&c, id);
        // A refused/deferred departure does not consume its preflight.
        assert_eq!(track_state(&c, id), before);
        assert_eq!(c.get(id).unwrap().track_activity, Some(id));
        c.carry_for_activity(id, other, original.clone()).unwrap();
        assert!(
            c.prepare_activity_track_cancel(id, id, &floors)
                .unwrap()
                .is_none()
        );
        let checked = c
            .prepare_activity_track_cancel(id, other, &floors)
            .unwrap()
            .unwrap();
        c.cancel_activity_track(checked);
        assert!(!c.carried(id));
        assert_eq!(c.get(id).unwrap().track_activity, None);
        c.carry(id, original).unwrap();
        assert_eq!(c.get(id).unwrap().track_activity, None);
    }

    #[test]
    fn activity_track_cancellation_covers_two_segments_and_current_same_activity_track() {
        let (id, mut c, floors) = gliding();
        let original = owned_track(id);
        c.carry_for_activity(id, id, original.clone()).unwrap();
        c.carry_for_activity(
            id,
            id,
            Track {
                line: vec![Vec3::new(10_000, 0, 0), GLIDE_TO],
                ..original
            },
        )
        .unwrap();
        assert!(c.step(&floors, 50_000, 50_000).refused.is_empty());
        let before = track_state(&c, id);
        let checked = c
            .prepare_activity_track_cancel(id, id, &floors)
            .unwrap()
            .unwrap();
        c.cancel_activity_track(checked);
        assert_eq!(c.body(id).unwrap(), &before.0);
        assert_eq!(c.input(id).unwrap(), &before.1);
        assert!(!c.carried(id));
    }

    #[test]
    fn activity_multipoint_cancel_keeps_exact_supported_pose() {
        let (id, mut c, floors) = gliding();
        let mut track = owned_track(id);
        track.line = (1..=60).map(|k| Vec3::new(0, 0, k * 10_000)).collect();
        c.carry_for_activity(id, id, track).unwrap();
        assert!(c.step(&floors, 1_000, 1_000).refused.is_empty());
        let before = track_state(&c, id);
        let placed = floors[&id]
            .place_built(
                id,
                before.0.pose.frame,
                before.0.pose.position,
                before.0.pose.orientation,
                c.build(id).unwrap(),
            )
            .unwrap();
        assert_eq!(placed.pose, before.0.pose);
        assert_ne!(
            placed.tri, before.0.tri,
            "exercise the actual triangle seam"
        );
        // The earlier full-body assertion incorrectly retained the stale triangle.
        // Cancellation refreshes its surface certificate while preserving every physical field.
        let expected = Moved {
            piece: placed.piece,
            tri: placed.tri,
            ..before.0
        };
        let checked = c
            .prepare_activity_track_cancel(id, id, &floors)
            .unwrap()
            .unwrap();
        c.cancel_activity_track(checked);
        assert!(!c.carried(id));
        assert_eq!(c.body(id).unwrap(), &expected);
        assert_eq!(c.input(id).unwrap(), &before.1);
    }

    #[test]
    fn activity_cancel_does_not_consume_new_same_activity_installation() {
        for changed in [false, true] {
            let (id, mut c, floors) = gliding();
            let original = owned_track(id);
            c.carry_for_activity(id, id, original.clone()).unwrap();
            let stale = c
                .prepare_activity_track_cancel(id, id, &floors)
                .unwrap()
                .unwrap();
            let replacement = Track {
                speed: original.speed + i64::from(changed),
                ..original
            };
            c.carry_for_activity(id, id, replacement).unwrap();
            let before = track_state(&c, id);
            c.cancel_activity_track(stale);
            assert!(c.carried(id), "a newer installation keeps ownership");
            assert_eq!(track_state(&c, id), before);
            let current = c
                .prepare_activity_track_cancel(id, id, &floors)
                .unwrap()
                .unwrap();
            c.cancel_activity_track(current);
            assert!(!c.carried(id));
        }
    }

    #[test]
    fn activity_multipoint_cancel_preserves_support_and_applicability_guards() {
        let original = |id| Track {
            line: (1..=60).map(|k| Vec3::new(0, 0, k * 10_000)).collect(),
            ..owned_track(id)
        };
        for variant in 0..8 {
            let (id, mut c, floors) = gliding();
            let mut track = original(id);
            match variant {
                0 => track.arrive = Some(GLIDE_TO),
                1 => track.line.clear(),
                2 => track.hold = true,
                3 => track.speed = 0,
                _ => {}
            }
            c.carry_for_activity(id, id, track).unwrap();
            match variant {
                4 => c.slot(id).unwrap().moved.pose.support = Support::None,
                5 => c.slot(id).unwrap().moved.pose.frame.slot = Some(1),
                6 => c.slot(id).unwrap().build.hover_mm = 1,
                _ => {}
            }
            let before = track_state(&c, id);
            let absent = BTreeMap::new();
            assert!(
                c.prepare_activity_track_cancel(
                    id,
                    id,
                    if variant == 7 { &absent } else { &floors }
                )
                .is_err(),
                "guard {variant}"
            );
            assert_eq!(track_state(&c, id), before);
        }
    }

    #[test]
    fn activity_cancel_token_does_not_survive_body_removal() {
        let (id, mut c, floors) = gliding();
        let track = owned_track(id);
        c.carry_for_activity(id, id, track.clone()).unwrap();
        let stale = c
            .prepare_activity_track_cancel(id, id, &floors)
            .unwrap()
            .unwrap();
        let moved = *c.body(id).unwrap();
        let family = c.claims(id).unwrap().family().clone();
        assert!(c.remove(id));
        c.add(family, moved).unwrap();
        c.carry_for_activity(id, id, track).unwrap();
        let before = track_state(&c, id);
        c.cancel_activity_track(stale);
        assert_eq!(track_state(&c, id), before);
        assert!(c.carried(id));
    }

    #[test]
    fn activity_track_generation_exhaustion_refuses_before_mutation() {
        let (id, mut c, _) = gliding();
        c.carry_for_activity(id, id, owned_track(id)).unwrap();
        c.track_generation = u64::MAX - 1;
        let before = track_state(&c, id);
        assert!(c.check_activity_track_capacity(1).is_ok());
        assert_eq!(
            c.check_activity_track_capacity(2).unwrap_err().name,
            "track-generation-exhausted"
        );
        assert_eq!(track_state(&c, id), before);
        c.track_generation = u64::MAX;
        assert_eq!(
            c.carry_for_activity(id, id, owned_track(id))
                .unwrap_err()
                .name,
            "track-generation-exhausted"
        );
        assert_eq!(track_state(&c, id), before);
    }

    #[test]
    fn activity_track_completion_failure_and_removal_clear_ownership() {
        let (id, mut c, floors) = gliding();
        for fail in [false, true] {
            c.carry_for_activity(id, id, owned_track(id)).unwrap();
            let absent = BTreeMap::new();
            let result = c.step(if fail { &absent } else { &floors }, 20_000_000, 20_000_000);
            assert_eq!(result.refused.is_empty(), !fail);
            assert!(!c.carried(id));
            assert_eq!(c.get(id).unwrap().track_activity, None);
        }
        c.carry_for_activity(id, id, owned_track(id)).unwrap();
        let moved = *c.body(id).unwrap();
        assert!(c.remove(id));
        let (_, family, _) = fixture();
        c.add(family, moved).unwrap();
        assert_eq!(c.get(id).unwrap().track_activity, None);
        assert!(
            c.prepare_activity_track_cancel(id, id, &floors)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn owned_track_cancellation_keeps_pose_support_and_new_input_for_the_first_walk_tick() {
        let (id, mut c, floors) = gliding();
        let expected = owned_track(id);
        c.carry_on(id, expected.clone()).unwrap();
        assert!(c.step(&floors, 50_000, 50_000).refused.is_empty());
        let before = *c.body(id).unwrap();
        assert!(before.pose.position.z > 0);
        let driver = c
            .claim(
                id,
                &SkillShape {
                    name: Name::new("souls:walk").unwrap(),
                    claims: vec![Want::All(Class::Locomotion)],
                    blocks: vec![],
                    cancelled_by: vec![],
                },
            )
            .unwrap();
        c.set(
            id,
            driver,
            Part::Velocity(Vec3::new(1000, 0, 0), Mode::Surface),
        )
        .unwrap();
        let input = c.input(id).unwrap().clone();
        assert!(c.cancel_owned_track(id, &expected, &floors[&id]).unwrap());
        assert_eq!(
            c.body(id).unwrap().pose,
            before.pose,
            "cancellation moves nothing and preserves physical support"
        );
        assert_eq!(c.body(id).unwrap().linear, before.linear);
        assert_eq!(
            *c.input(id).unwrap(),
            input,
            "new ordinary input stays intact"
        );
        assert!(!c.carried(id));
        assert!(c.step(&floors, 50_000, 100_000).refused.is_empty());
        let after = c.body(id).unwrap();
        assert!(
            after.pose.position.x > before.pose.position.x,
            "the first ordinary tick moves independently"
        );
        assert_eq!(
            after.pose.position.z, before.pose.position.z,
            "the old track does not advance"
        );
        assert_eq!(after.pose.support, before.pose.support);
        assert!(
            !c.cancel_owned_track(id, &expected, &floors[&id]).unwrap(),
            "completion is idempotent"
        );
    }

    #[test]
    fn owned_track_cancellation_across_a_piece_seam_allows_the_first_walk_tick() {
        let (id, family, _) = fixture();
        let pieces = [0, 16_000].map(|x| {
            let vertices = vec![
                [x, 0, -8_000],
                [x + 16_000, 0, -8_000],
                [x + 16_000, 0, 8_000],
                [x, 0, 8_000],
            ];
            Piece {
                outline: vec![vertices.clone()],
                vertices,
                triangles: vec![[0, 1, 2], [0, 2, 3]],
                ground: crate::gaits::Ground::Dry,
            }
        });
        let surface = Surface::new(id, pieces.into());
        let body = surface
            .place(
                id,
                Frame {
                    node: id,
                    slot: None,
                },
                Vec3::new(15_990_000, 0, 0),
                Quat::IDENTITY,
            )
            .unwrap();
        assert_eq!(body.piece, 0);
        let mut c = Controller::new();
        c.add(family, body).unwrap();
        let expected = Track {
            line: vec![Vec3::new(16_090_000, 0, 0)],
            speed: 400_000,
            ..owned_track(id)
        };
        c.carry_on(id, expected.clone()).unwrap();
        let floors = BTreeMap::from([(id, surface)]);
        assert!(c.step(&floors, 50_000, 50_000).refused.is_empty());
        let before = *c.body(id).unwrap();
        assert_eq!(before.pose.position.x, 16_010_000);
        assert_eq!(
            before.piece, 0,
            "the unfinished track retains its initial topology"
        );
        let driver = c
            .claim(
                id,
                &SkillShape {
                    name: Name::new("souls:walk").unwrap(),
                    claims: vec![Want::All(Class::Locomotion)],
                    blocks: vec![],
                    cancelled_by: vec![],
                },
            )
            .unwrap();
        c.set(
            id,
            driver,
            Part::Velocity(Vec3::new(1000, 0, 0), Mode::Surface),
        )
        .unwrap();
        assert!(c.cancel_owned_track(id, &expected, &floors[&id]).unwrap());
        assert_eq!(c.body(id).unwrap().pose, before.pose);
        assert!(c.step(&floors, 50_000, 100_000).refused.is_empty());
        assert!(
            c.body(id).unwrap().pose.position.x > before.pose.position.x,
            "the first ordinary tick must cross the already passed piece seam"
        );
    }

    #[test]
    fn owned_track_cancellation_never_cancels_a_replacement_or_glide() {
        let (id, mut c, floors) = gliding();
        let expected = owned_track(id);
        for replacement in [
            Track {
                speed: expected.speed + 1,
                ..expected.clone()
            },
            Track {
                line: vec![Vec3::ZERO],
                ..expected.clone()
            },
            Track {
                to: Id::new(Scope([0x66; 16]), 2).unwrap(),
                ..expected.clone()
            },
        ] {
            c.carry_on(id, replacement).unwrap();
            // A newer owner may already have changed support and ordinary input. Check identity first.
            let slot = c.slot(id).unwrap();
            slot.moved.pose.support = Support::None;
            slot.input.velocity = Vec3::new(1000, 0, 0);
            let before = track_state(&c, id);
            assert!(!c.cancel_owned_track(id, &expected, &floors[&id]).unwrap());
            assert_eq!(track_state(&c, id), before);
        }
        let (id, mut c, floors) = gliding();
        assert!(!c.cancel_owned_track(id, &expected, &floors[&id]).unwrap());
        c.glide(
            id,
            Glide {
                to: GLIDE_TO,
                from_at: 0,
                by: 600_000,
                land: None,
            },
        )
        .unwrap();
        let before = track_state(&c, id);
        assert!(!c.cancel_owned_track(id, &expected, &floors[&id]).unwrap());
        assert_eq!(track_state(&c, id), before);
    }

    #[test]
    fn owned_track_cancellation_refuses_invalid_expected_forms_without_mutation() {
        let (id, mut c, floors) = gliding();
        let expected = owned_track(id);
        c.carry_on(id, expected.clone()).unwrap();
        for invalid in [
            Track {
                link: Some(id),
                ..expected.clone()
            },
            Track {
                arrive: Some(GLIDE_TO),
                ..expected.clone()
            },
            Track {
                line: vec![],
                ..expected.clone()
            },
            Track {
                line: vec![Vec3::ZERO, GLIDE_TO, Vec3::ZERO],
                ..expected.clone()
            },
            Track {
                hold: true,
                ..expected.clone()
            },
            Track {
                speed: 0,
                ..expected.clone()
            },
        ] {
            let before = track_state(&c, id);
            assert_eq!(
                c.cancel_owned_track(id, &invalid, &floors[&id])
                    .unwrap_err()
                    .name,
                "track-cancel-invalid"
            );
            assert_eq!(track_state(&c, id), before);
        }
        let cross_frame = Track {
            to: Id::new(Scope([0x66; 16]), 2).unwrap(),
            ..expected
        };
        c.carry_on(id, cross_frame.clone()).unwrap();
        let before = track_state(&c, id);
        assert_eq!(
            c.cancel_owned_track(id, &cross_frame, &floors[&id])
                .unwrap_err()
                .name,
            "track-cancel-invalid"
        );
        assert_eq!(track_state(&c, id), before);

        let (id, mut c, floors) = gliding();
        let expected = owned_track(id);
        c.carry_on(id, expected.clone()).unwrap();
        c.slot(id).unwrap().moved.pose.support = Support::None;
        let before = track_state(&c, id);
        assert_eq!(
            c.cancel_owned_track(id, &expected, &floors[&id])
                .unwrap_err()
                .name,
            "track-cancel-invalid"
        );
        assert_eq!(track_state(&c, id), before);
    }

    #[test]
    fn owned_track_cancellation_refuses_wrong_ground_without_snapping_or_losing_input() {
        let (id, mut c, floors) = gliding();
        let expected = owned_track(id);
        c.carry_on(id, expected.clone()).unwrap();
        c.slot(id).unwrap().input.velocity = Vec3::new(1000, 0, 0);
        let mut raised = floors[&id].pieces()[0].clone();
        for vertex in &mut raised.vertices {
            vertex[1] += 1;
        }
        for ring in &mut raised.outline {
            for vertex in ring {
                vertex[1] += 1;
            }
        }
        let other = Id::new(Scope([0x66; 16]), 2).unwrap();
        for on in [
            Surface::new(id, vec![]),
            Surface::new(other, floors[&id].pieces().iter().cloned().collect()),
            Surface::new(id, vec![raised]),
        ] {
            let before = track_state(&c, id);
            assert!(c.cancel_owned_track(id, &expected, &on).is_err());
            assert_eq!(track_state(&c, id), before);
        }
        c.slot(id).unwrap().build.hover_mm = 1;
        let before = track_state(&c, id);
        assert!(c.cancel_owned_track(id, &expected, &floors[&id]).is_err());
        assert_eq!(
            track_state(&c, id),
            before,
            "current build must preserve support too"
        );
    }

    /// (d) A track is refused while a glide is under way, and a glide while a track is.
    #[test]
    fn a_carry_is_refused_while_a_body_glides() {
        let (id, mut c, _) = gliding();
        let g = Glide {
            to: GLIDE_TO,
            from_at: 0,
            by: 600_000,
            land: None,
        };
        c.glide(id, g).unwrap();
        let track = Track {
            link: None,
            line: vec![GLIDE_TO],
            speed: 1_000_000,
            to: id,
            arrive: None,
            hold: false,
        };
        assert_eq!(
            c.carry(id, track.clone()).unwrap_err().name,
            "crossing-under-way"
        );
        assert_eq!(
            c.carry_on(id, track.clone()).unwrap_err().name,
            "crossing-under-way"
        );
        let (id, mut c, _) = gliding();
        c.carry(id, track).unwrap();
        assert_eq!(c.glide(id, g).unwrap_err().name, "crossing-under-way");
    }

    /// (e) Two runs of the same glide give byte-equal poses at every step.
    #[test]
    fn a_glide_is_the_same_every_run() {
        let run = || {
            let (id, mut c, floors) = gliding();
            c.glide(
                id,
                Glide {
                    to: Vec3::new(-123_457, 0, 554_321),
                    from_at: 25_000,
                    by: 625_000,
                    land: Some(id),
                },
            )
            .unwrap();
            glide_ticks(&mut c, id, &floors, 0, 800_000)
                .into_iter()
                .map(|(t, p, q)| format!("{t} {p:?} {q:?}"))
                .collect::<Vec<_>>()
        };
        assert_eq!(run(), run());
    }
}
