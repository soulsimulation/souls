//! Carrying together (Engine v2 B9, #2741): two Souls carry one long thing, in the simplest form that passes a door.
//! It is E23's moving group (`v2/docs/moving-group.md`, `replica::group`), used and not defined again: the carry is a
//! joint activity (B5), its node is the group's node, the board rides it and the two carriers are linked to it.
//!
//! - **The group** ([`group`]): the activity's node whose frame moves; the board its rider, at the frame's origin in
//!   its slot [`SLOT`], so it is in nobody's hand slot; the carriers its walkers, linked by B5's join, at the
//!   fixture's places (+1.35 m in front, which leads, and −1.35 m behind). Its outline is the fixture's rigid
//!   3.3 m by 0.56 m and its leave rule is stop and set down.
//! - **The leader walks an ordinary route; the follower keeps to its trail.** Each carrier walks its own route (N7's
//!   walk), the follower from [`SPAN`] behind to [`SPAN`] short of the leader's goal, so on a route that is straight
//!   through the door the two keep to one line. The activity owns the frame's motion (T4, `Owner::Mover`): each tick
//!   [`Carry::step`] writes one motion sample of its node, centred between the carriers and turned to face from the
//!   follower to the leader. That sample is the board's track in the log.
//! - **The sweep before the lift** ([`sweep`]): the board is moved along the whole planned route (on the open
//!   ground's plan, from the follower's start), the follower [`SPAN`] behind the leader on the trail, and at every
//!   [`SWEEP_STEP`] the board's outline is checked against fixed geometry ([`Fixed`]). A clip refuses the carry
//!   before the lift as `carry-board-clips`, naming where; nothing is written.
//! - **Fixed geometry** ([`Fixed`]): the boxes above open ground and on the lowest floor of each building,
//!   on the open ground's plan. Walkers and loads each check the height span they occupy.
//! - **Lift and set down are short tracks** (#5067, [`Hoist`]): one change of parent each (T1's leave and arrive under
//!   one transfer id) where the load already is, and a track of the node, one motion sample a tick, with the load in
//!   its slot all the while. A lift ([`Carry::lift`]) puts the load in the slot with the node's first sample where the
//!   held load lies exactly as it lay ([`Load::lying`]); the node then goes up into its carriers' hands, its position
//!   in a straight line and its turn blended ([`between`]), toward where they have the frame at each tick. A set-down
//!   ([`Carry::set_down`], [`Carry::lower`]) takes the node straight down from its last sample until the held load is
//!   where it rests, then puts it at rest on the node it is in (the floor both carriers stand on, or the open ground),
//!   in that node's frame. Each takes [`hoist_time`] of its rise: 0.6 s to 1.2 s in whole ticks. worldd's engine says
//!   each track's start and end (`souls:carry-track`, `Activities::carry_track`).
//!
//! - **A load from its own entry (0.135 C2).** A load whose kind has an entry is carried as the entry states it
//!   ([`Load::of`]): its longest side is carried lengthways, its width on the plan is the larger of its other two
//!   sides, its two outermost grips along its length are where its carriers hold it, each carrier standing [`REACH`]
//!   beyond its grip, and its `carry_crew` (else its `hold_crew`, 0.135 C6) is how many must carry it. Before the
//!   lift ([`Load::check`]) a crew smaller than that is refused `carry-crew-too-small`, a carrier more than
//!   [`GRIP_REACH`] from its grip
//!   `carry-grip-out-of-reach`, and, when the lift names where the front goes, a load whose outline would meet fixed
//!   geometry on the straight way there ([`sweep_load`]) and on every way that turns it (0.135 R2, below)
//!   `carry-load-blocked`; nothing is written. A load whose kind
//!   has no entry is B9's 2 m board, as before.
//!
//! - **Held lengthwise (0.135 C4).** The carry's +x runs from the back carrier to the front, so a load is held in the
//!   carry's slot turned so its longest side runs along it ([`Load::turn`]: a quarter turn about y for a beam whose
//!   length is its z; an upright, whose length is its y, laid flat), its middle at the slot's origin ([`Load::held`]);
//!   set down, it lies the same way, its middle between the carriers and its lowest side on the floor
//!   ([`Load::resting`]). B9's board, whose length is its x, is held as before.
//! - **A carry that breaks off sets its load down where it is (0.135 C3).** A partner's leave, carriers drifted more
//!   than [`STRETCH`] from their span at the lift (one stopped, or its connection is gone, while the other walked
//!   on), and a restart (a carry is not stored, so the load found riding is set down at the first tick) each set
//!   the load down at its last sample, at rest on the ground, on a set-down's track ([`Carry::release`]: a lift's
//!   broken off goes back along its track to where the load lay); the world says why
//!   (`souls:carry-set-down`, worldd's engine).
//!
//! - **Carriers at every grip (0.135 C5).** The front and the back are the carry's ends as above; each member after
//!   them is a side carrier, beside one of the load's grips between its ends ([`Load::inner`]; its places, from the back
//!   toward the front, alternating sides: [`Load::side_places`]), the sides paired with those grips in order along
//!   the load ([`pair_sides`], E202, #7604). More members than grips is refused
//!   `carry-crew-too-large`, and each side is checked at its grip by name ([`Load::check_sides`]). The frame's pose is
//!   still the front's and the back's: each side walks its own way, and one that drifts more than [`STRETCH`] from
//!   its place at the lift ([`Carry::sides`]) breaks the carry off. A side's leave with the load's crew left goes on,
//!   its place empty (worldd's engine, `souls:carrier-left`); below the crew it is set down.
//!
//! - **Every step checked (0.135 C7).** The lift's sweep covers only a named destination's straight way; while the
//!   load is carried, each [`Carry::step`] first checks the way from its last sample ([`way`]): the load's outline
//!   between its carriers at every [`SWEEP_STEP`] of either end, as it is held ([`Load::as_held`]: its bounds turned
//!   by [`Load::turn`], at carrying height), against its ground's fixed geometry, each box with its height above its
//!   floor ([`Fixed::heights`]: a load passes over a beam seated low in a bay, not one at its own height). A step into it
//!   is refused `carry-load-blocked` and nothing is written; worldd's engine then sets the load down at its last
//!   sample (`souls:carry-blocked`), so it is never moved through a wall nor moved anywhere else, and its carriers are
//!   free; stopped over a low box it was carried over, it is set down on top of it ([`rest_top`]). Every box above a
//!   step is read, however high (a lintel, a beam seated high); B9's checks still read only those a walking body meets
//!   ([`Fixed::hit`], [`Fixed::within`]). What the load met where the carry began (a part taken from beside the parts
//!   of its bay) does not count until it is clear of it ([`Carry::began_in`], [`step_way`]), so it can be carried out
//!   from there and not back through it; the load itself, as it is carried (its own outline on the plan where its node
//!   is written, a take's track included, and the heights it spans as carried), may leave such a box or slide along
//!   it, never go deeper into it than it began ([`no_deeper`], #5733): not at all for a taken part, held where it rested
//!   ([`DRIFT_SLACK`], #6152), and by its carriers' drift for one held at their middle ([`CENTRED_SLACK`]).
//!
//! - **A way that turns (0.135 R2, #2814).** When the straight way to a lift's destination clips, [`turn`] searches
//!   the load's poses for a way that turns it (through a door narrower than its length, say), each move checked by
//!   [`way`]; no way is refused `carry-load-blocked` before the lift, a search past its small budget
//!   `carry-unproven`. The sweep and the search run off the world's clock: worldd's engine asks a lift's way
//!   ([`Load::way_to`]) of a thread of its own, and answers the lift when the way comes back. The way is kept
//!   on the carry ([`Carry::way`]) and said to its audience at the lift (`souls:carry-way`, worldd's engine): its
//!   carriers walk it pose by pose, each tick checked as above.
//!
//! Not here, proposed as tasks: carriers that swing about their grips (a corner between 1.2 m corridors); stairs;
//! turning with three carriers or more; a sweep that counts the sides' bodies; a blocked
//! set-down; walking on after a restart; the gathering walk to the ends (the carriers start at their places); moving
//! the group's node to the floor's frame as one transfer when it crosses the door (E23 rule 9: it stays a child of the
//! open ground, whose frame holds the building).

pub mod grips;
pub mod raise;
#[cfg(test)]
mod tests;
pub mod turn;

use std::collections::{BTreeMap, BTreeSet};

use replica::effects::{Body as EffectBody, Change, ChangeRec, Header, Refusal, Rest, TransferRec};
use replica::group::{Belonging, Group, Leave, Member, Outline};
use replica::ids::Id;
use replica::pose::{Frame, HandOff, Owner, Pose, Quat, Support, Vec3};
use replica::rules::json::Value as Json;
use replica::time::Micros;
use replica::tree::{Handle, Tree};
use replica::world_model::{Audience, plain};

use crate::ground::scene::{FLOOR, GROUND, Scene, Terrain, Xz, carried, xform_to};
use crate::ground::{BODY_HIGH, BODY_LOW};
use crate::slots::hands::{Entry, Log};

type R<T> = Result<T, Refusal>;

fn refuse<T>(name: &'static str, detail: impl Into<String>) -> R<T> {
    Err(Refusal {
        name,
        detail: detail.into(),
    })
}

/// Half the board's length, µm: a 2 m board.
pub const HALF_LENGTH: i64 = 1_000_000;
/// Half the board's width, µm.
pub const HALF_WIDTH: i64 = 150_000;
/// From a carrier's centre to its end of the board, µm: the fixture's places at ±1.35 m.
pub const REACH: i64 = 350_000;
/// Between the two carriers' centres, µm.
pub const SPAN: i64 = 2 * (HALF_LENGTH + REACH);
/// The board's height above its carriers' feet while carried, µm (#5067: 1.05 m, where a standing body holds a load
/// up to 0.3 m in front of it without bending its knees, so a carrier a few centimetres off its place still stands
/// upright; at 0.9 m no hold let it).
pub const HEIGHT: i64 = 1_050_000;
/// The nearest a carrier's place is to its end grip along a low load, µm, and how far beyond the load's end it is
/// then at least ([`Load::reach`]).
pub const REACH_NEAR: i64 = 250_000;
/// How high above its carriers' feet a load that stands as it is held is lifted, µm (#5067): its foot. A standing frame
/// is lifted clear of the ground and walked, never raised to [`HEIGHT`] (its foot a metre up, its top over three).
pub const STAND_LIFT: i64 = 150_000;
/// The least a carried load's lowest side is above its carriers' feet, µm (E210, #5462, E103 D4).
pub const LOW_CLEAR: i64 = 50_000;
/// The highest a load carried by its grips may reach above its carriers' feet, µm (E210, E103 D4): a doorway's clear
/// height. A load whose top would be higher is carried with its node at [`HEIGHT`], as before.
pub const TOP_CLEAR: i64 = 2_100_000;
/// How far beyond a low load's end its end carrier stands at least, µm (E202, #5424, the coordinator's refinement of
/// E103 D2): a body's radius and the clearance kept beyond it ([`crate::ground::HUMAN_RADIUS`],
/// [`crate::ground::MARGIN`]), 0.34 m, so its whole footprint is clear of the part's outline ([`Load::reach`]).
pub const END_CLEAR: i64 = (crate::ground::HUMAN_RADIUS + crate::ground::MARGIN) * 1000;
/// The sweep's step along the route, µm.
pub const SWEEP_STEP: i64 = 50_000;
/// The activity kind's slot the board rides in.
pub const SLOT: u64 = 1;
/// A crew's goal (#5373, T3 of #5269), a field of its activity node: `[bay id, slot number]`, the slot its load is
/// carried to, set by its opener (`carry:goal`, worldd's engine) and set to `[]` when a part is seated there or the
/// load is set down. Only on the node, so it goes with its crew. Not 7: a crew's node is a child of its ground, where 7
/// is a door's link (`crate::ground::scene::F_OPEN_DOOR_LINK`), read on every child; 148 is the next free after
/// `structure::F_WAITS` (147, #5374).
pub const F_GOAL: u64 = 148;
/// A crew's load (#5412, T3b of #5269), a field of its activity node beside [`F_GOAL`]: `[load id]`, the load its goal
/// names (`carry:goal` parameter 3) while the crew holds none and was opened on none, written in the same commit as
/// the goal; `[]` once the goal is cleared, or once the crew holds anything. A crew's `ready` and its goal's slot are
/// judged against its load: the part it holds, else the load it was opened on, else this field. Only on the node, so
/// it survives a restart with its goal. 149: 8 is a window's width (`crate::setdown::F_WIDTH`), 148 the goal.
pub const F_LOAD: u64 = 149;
/// A crew's load set down by the world, not by its crew (#5665), a field of its activity node: `[load id, why]`, the
/// load and the set-down's reason (`souls:world-restarted`), written with the set-down a restart begins; `[]` once the
/// crew holds anything again. A walk that still names the crew is refused with it, never walked as its Soul's own. Only
/// on the node, so it survives another restart and goes with its crew. 151: 150 is `structure::F_BRACED`.
pub const F_SET_DOWN: u64 = 151;
/// A part's origin (#5453, task 1 of the take-down), a field of the part's own node: `[pose]`, where it lay or stood
/// before a crew first took it up from rest (its support and the slot of it it was in, if any, its position and turn
/// there), as [`Pose::to_value`] writes a pose; `[]` once it is laid back there. Written in the same part as the take
/// or lift that takes it up from rest, when it has none ([`origin_taken`]), so a part set down on the way and taken
/// again keeps its first; set to `[]` in the same part as the put or set-down that lays it back at it
/// ([`origin_laid`]), so a part laid home is plain stock again. A part taken out of an assembly's place records
/// nothing. Only on the part's node, so it goes with the part. 161: 160 is `structure::F_KEEPS`.
pub const F_ORIGIN: u64 = 161;
/// How near a part laid on its origin's support is on the plan to its origin's point, µm, to be laid back at it
/// ([`origin_laid`]): a put at that point lays it there; a crew's set-down rests it between its carriers.
pub const ORIGIN_NEAR: i64 = 100_000;

/// `part`'s origin ([`F_ORIGIN`]) as `tree` holds it; None when it has none.
pub fn origin(tree: &Tree, part: Id) -> Option<Pose> {
    let n = tree.node(tree.handle(part)?)?;
    match n.fields().get(&F_ORIGIN)? {
        replica::encode::Value::Array(v) if v.len() == 1 => Pose::from_value(&v[0]).ok(),
        _ => None,
    }
}

/// The change that records where `part` lies or stands in `tree` now as its origin ([`F_ORIGIN`]), for the take or
/// lift that takes it up from rest; None when it has an origin already or is nowhere. The caller asks it only for a
/// part that is not in an assembly's place.
pub fn origin_taken(tree: &Tree, part: Id) -> Option<Change> {
    if origin(tree, part).is_some() {
        return None;
    }
    let n = tree.node(tree.handle(part)?)?;
    let at = n.place()?;
    let pose = Pose {
        frame: Frame {
            node: n.parent()?,
            slot: n.slot(),
        },
        position: at.position,
        orientation: at.orientation,
        support: at.support,
    };
    Some(Change::Set {
        node: part,
        field: F_ORIGIN,
        to: replica::encode::Value::Array(vec![pose.to_value()]),
        by: None,
    })
}

/// The change that clears `part`'s origin ([`F_ORIGIN`] to `[]`) when it is laid in frame `to` at `position` turned
/// `orientation` there, at its origin: the same node and slot, the same way up (its up within about 10° of its
/// origin's: a standing part laid down where it stood is not back; its yaw is not read), and in no slot within
/// [`ORIGIN_NEAR`] of its point on the plan. None when it has no origin or is laid elsewhere.
pub fn origin_laid(
    tree: &Tree,
    part: Id,
    to: Frame,
    position: Vec3,
    orientation: Quat,
) -> Option<Change> {
    let o = origin(tree, part)?;
    if o.frame != to {
        return None;
    }
    let up = |q: Quat| q.rotate(Vec3::new(0, 1 << 20, 0)).ok();
    let (a, b) = (up(o.orientation)?, up(orientation)?);
    let dot = i128::from(a.x) * i128::from(b.x)
        + i128::from(a.y) * i128::from(b.y)
        + i128::from(a.z) * i128::from(b.z);
    // cos 10° is 0.985 of the product of the two lengths, each 2^20.
    if dot * 1000 < 985 * (1i128 << 40) {
        return None;
    }
    let (dx, dz) = (
        i128::from(position.x - o.position.x),
        i128::from(position.z - o.position.z),
    );
    if to.slot.is_none() && dx * dx + dz * dz > i128::from(ORIGIN_NEAR).pow(2) {
        return None;
    }
    Some(Change::Set {
        node: part,
        field: F_ORIGIN,
        to: replica::encode::Value::Array(Vec::new()),
        by: None,
    })
}
/// How far off its load's side a side carrier's place is, µm (0.135 C5; #5067): 0.11 m more than the room a body's
/// ground keeps from a part at its height (`crate::ground`: its radius, 0.28 m, and 0.06 m), so a side carrier who
/// walks a few centimetres off its place still stands on ground when the part is seated beside it (at [`REACH`],
/// 0.35 m, a rack beam seated at hip height left a side carrier 10 mm of ground), and 0.25 m inside [`GRIP_REACH`].
pub const SIDE_REACH: i64 = 450_000;
/// The farthest a carrier may stand from its grip on the plan at the lift, µm: a touch's reach (0.134).
pub const GRIP_REACH: i64 = 700_000;
/// How many grips a load has between its ends, at most, that carriers take (0.135 C5): a crew of six, less its front
/// and its back.
pub const INNER: usize = 4;
/// The world's tick, µs (20 a second): a lift's or a set-down's track lasts whole ticks (#5067).
pub const HOIST_TICK: Micros = 50_000;
/// How fast a crew raises or lowers a load, µm a second (#5067): from the floor to carrying height in about a second.
pub const HOIST_PACE: i64 = 1_000_000;
/// The fewest and the most ticks a lift's or a set-down's track lasts (#5067): 0.6 s to 1.2 s, what a crew can do.
pub const HOIST_LEAST: i64 = 12;
pub const HOIST_MOST: i64 = 24;

/// How long a lift or a set-down that raises or lowers the carry's node `rise` µm takes (#5067): at [`HOIST_PACE`],
/// in whole ticks, from [`HOIST_LEAST`] to [`HOIST_MOST`].
pub fn hoist_time(rise: i64) -> Micros {
    let us = i128::from(rise.unsigned_abs()) * 1_000_000 / i128::from(HOIST_PACE);
    let tick = i128::from(HOIST_TICK);
    let ticks = i64::try_from((us + tick - 1) / tick).unwrap_or(HOIST_MOST);
    ticks.clamp(HOIST_LEAST, HOIST_MOST) * HOIST_TICK
}

/// Which track a carry's node is on (#5067, [`Hoist`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// Raised from where its load lay into its carriers' hands, at carrying height between them.
    Lift,
    /// Lowered by its crew (`carry:set-down`) to rest where they stand.
    SetDown,
    /// Lowered as the carry broke off, the world's word why (`souls:partner-left`, `souls:carriers-apart`,
    /// `souls:carry-blocked`, `souls:world-restarted`): from carrying height to rest under it, or, a lift broken off,
    /// back along its track to where its load lay.
    Release(&'static str),
}

/// Only admitted time advances a lift. Keep its original times for event and release
/// history, even when several controller ticks precede one write.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LiftClock {
    last: Option<Micros>,
    paused: Micros,
    waiting: bool,
    announced: bool,
}

/// A lift's or a set-down's track (#5067): the carry's node goes from `from` at `t0` to `to` at `t1` (the open ground's
/// frame, µm), written as one motion sample a tick ([`Carry::step`], [`Carry::lower`]), its position in a straight
/// line and its turn between the two. A lift's `to` is where its carriers have the node at each tick, so a crew that
/// walks as it lifts takes the load with it. The load rides the node's slot all the while, so it has one motion owner.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hoist {
    pub clock: LiftClock,
    pub phase: Phase,
    pub t0: Micros,
    pub t1: Micros,
    pub from: (Vec3, Quat),
    pub to: (Vec3, Quat),
    /// The node's last sample.
    pub at: (Vec3, Quat),
    /// Where the load lies, on which node, its position and turn in that node's frame: a lift's where it lay at `t0`
    /// (a lift broken off sets it back there), a set-down's where it comes to rest at `t1`.
    pub rest: (Id, Vec3, Quat),
    /// The intent and Soul a set-down's entries are written for; none for the world's.
    pub by: Option<(Id, Id)>,
    /// The transfer id a crew's set-down was given when asked, for the load's change of parent at its end.
    pub transfer: Option<Id>,
    /// The lowest the held load goes on the track, y µm (the open ground's frame): the lower of its lowest corner at
    /// the track's two ends. A sample whose blended turn would take a corner lower is raised to it ([`Carry::floored`]),
    /// so a standing frame laid flat as it is lifted never swings through the floor.
    pub floor: i64,
}

/// The inverse turn of `q` in its one byte form (a half turn, whose w is zero, is its own inverse).
fn inverse(q: Quat) -> R<Quat> {
    let [w, x, y, z] = q.parts();
    if w == 0 {
        return Ok(q);
    }
    Quat::new(w, -x, -y, -z).map_err(pose_refusal)
}

/// The turn `n / d` of the way from `a` to `b` (#5067): the two blended and scaled back to unit length (rule 4's one
/// byte form), the shorter way round. Integers only; on the rare blend whose form a reader would refuse, the nearer end.
fn blend(a: Quat, b: Quat, n: i128, d: i128) -> R<Quat> {
    if a == b || n <= 0 {
        return Ok(a);
    }
    if n >= d {
        return Ok(b);
    }
    let (pa, mut pb) = (a.parts(), b.parts());
    let dot: i128 = (0..4).map(|i| i128::from(pa[i]) * i128::from(pb[i])).sum();
    if dot < 0 {
        pb = pb.map(|v| -v);
    }
    let raw: [i128; 4] =
        std::array::from_fn(|i| i128::from(pa[i]) * (d - n) + i128::from(pb[i]) * n);
    let root = raw.iter().map(|v| v * v).sum::<i128>().isqrt();
    if root == 0 {
        return Ok(if 2 * n < d { a } else { b });
    }
    let unit = i128::from(replica::pose::UNIT);
    let mut q = raw.map(|v| {
        let s = v * unit;
        (2 * s + s.signum() * root) / (2 * root)
    });
    if q.iter().find(|v| **v != 0).is_some_and(|v| *v < 0) {
        q = q.map(|v| -v);
    }
    let part = |v: i128| i64::try_from(v).unwrap_or(0);
    Ok(
        Quat::new(part(q[0]), part(q[1]), part(q[2]), part(q[3])).unwrap_or(if 2 * n < d {
            a
        } else {
            b
        }),
    )
}

/// The pose `at` of the way from `from` at `t0` to `to` at `t1` (#5067): its position in a straight line, its turn
/// blended ([`blend`]); `from` before `t0`, `to` from `t1`.
pub fn between(
    from: (Vec3, Quat),
    to: (Vec3, Quat),
    (t0, t1): (Micros, Micros),
    at: Micros,
) -> R<(Vec3, Quat)> {
    if at >= t1 {
        return Ok(to);
    }
    if at <= t0 {
        return Ok(from);
    }
    let (n, d) = (i128::from(at - t0), i128::from(t1 - t0));
    let l = |a: i64, b: i64| a + i64::try_from(i128::from(b - a) * n / d).unwrap_or(0);
    let p = Vec3::new(
        l(from.0.x, to.0.x),
        l(from.0.y, to.0.y),
        l(from.0.z, to.0.z),
    );
    Ok((p, blend(from.1, to.1, n, d)?))
}

/// [`between`] for a set-down's track whose end is not straight below its start (#7270: a load set down aside): across
/// first at its start's height, then straight down, each leg its share of the time by its length; else [`between`].
pub fn across_then_down(
    from: (Vec3, Quat),
    to: (Vec3, Quat),
    (t0, t1): (Micros, Micros),
    at: Micros,
) -> R<(Vec3, Quat)> {
    let (a, b) = (from.0, to.0);
    let across = (i128::from(b.x - a.x).pow(2) + i128::from(b.z - a.z).pow(2)).isqrt();
    if across == 0 {
        return between(from, to, (t0, t1), at);
    }
    let down = i128::from((a.y - b.y).abs());
    let tm = t0 + i64::try_from(i128::from(t1 - t0) * across / (across + down)).unwrap_or(0);
    let over = (Vec3::new(b.x, a.y, b.z), from.1);
    if at <= tm {
        between(from, over, (t0, tm), at)
    } else {
        between(over, to, (tm, t1), at)
    }
}

/// A load as its kind's entry states it (0.135 C2), µm along and across the carry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Load {
    /// Half its longest side, carried lengthways.
    pub half_length: i64,
    /// Half its width on the plan while carried: the larger of its other two sides.
    pub half_width: i64,
    /// Its two outermost grips along its length, from its middle: the back's, then the front's.
    pub grips: [i64; 2],
    /// The grips between those, from the back toward the front (0.135 C5): each a side carrier's, beside it. A crew
    /// of six has four sides, so a load with more keeps its first four.
    pub inner: [Option<i64>; INNER],
    /// How many must carry it (`state.carry_crew`'s default, else `state.hold_crew`'s, 0.135 C6; two when it says
    /// neither).
    pub crew: u64,
    /// The turn from its own frame to the carry's (0.135 C4): its longest side along the carry's +x, from the back
    /// carrier to the front; a load whose length lies flat keeps its up, one whose length stands is laid flat.
    pub turn: Quat,
    /// The middle of its bounds in its own frame, µm: held at the carry's slot, set down between its carriers.
    pub middle: Vec3,
    /// Half its side that stands upright once turned, µm: how high its middle rests when it is set down.
    pub rest: i64,
    /// The end of its long axis in its own frame, from its middle, µm (half its length along that axis, +).
    pub long: Vec3,
    /// Half its bounds in its own frame, µm (0.135 C7: what it takes up as it is held, whichever way it is turned).
    pub half: Vec3,
    /// How high above its carriers' feet its carry's node is while it is held, µm (#5067: the carry's own height;
    /// E210, #5462: its grips at [`Load::grip`], [`Load::carried_at`]), or [`STAND_LIFT`] for a load that stands as it is
    /// held ([`Load::held_at`]).
    pub carried: i64,
    /// How far above its carry's node its middle is as it is held, µm: none for a load held by its middle
    /// ([`Load::held`]); a part taken where its origin is ([`Load::held_at`]) has its middle that far above it.
    pub above: i64,
    /// The middle of its two end grips ([`Load::grips`]) from its middle, in its own frame, µm (E210): how far its
    /// grips are above its middle as it is held is this turned as it is held.
    pub grip_mid: Vec3,
    /// Mean hand height of the crew's two ends above their supporting surface, µm.
    pub grip: i64,
}

/// Whether an entry states a load (#7136): it says how many carry it (`state.carry_crew`), or how many hold it
/// (`state.hold_crew`, the crew [`Load::of`] falls back on) and names a grip point, or gives a grip lying hand offsets
/// (`hand_offsets_mm`). Grip points alone do not: a thing held in one hand, a barrow's handles or a chest's drawer
/// pulls are grips and no load; nor does a crew that holds a part with no grip where it is seated. An entry that
/// states no load is left out by [`Load::stated`] when it does not read as one.
pub fn states_load(entry: &Json) -> bool {
    let crew = |field: &str| entry.get("state").and_then(|s| s.get(field)).is_some();
    let points = entry.get("points").and_then(Json::obj).unwrap_or(&[]);
    crew("carry_crew")
        || (crew("hold_crew")
            && points
                .iter()
                .any(|(_, p)| p.get("role").and_then(Json::str) == Some("grip")))
        || points
            .iter()
            .any(|(_, p)| p.get("hand_offsets_mm").is_some())
}

impl Load {
    /// Choose a height on a copy of the kind's load, before checking reach or starting a track.
    /// Walkers of every size keep the same hand height. Stature still limits reach independently.
    pub fn for_ends(mut self, ends: [replica::kinds::sizes::Build; 2]) -> R<Self> {
        let mut sum = 0_i128;
        for end in ends {
            let h = if end.hover_mm == 0 {
                HEIGHT
            } else {
                let mm = end.grip_mm.unwrap_or(end.hover_mm.saturating_sub(300));
                let Some(h) = mm.checked_mul(1000).filter(|h| *h > 0) else {
                    return refuse(
                        "carry-grip-out-of-reach",
                        "a floating grip must be above the floor",
                    );
                };
                h
            };
            sum += i128::from(h);
        }
        self.grip = (sum / 2) as i64;
        self.carried = self.carried_at()?;
        Ok(self)
    }

    /// B9's 2 m board, held at its ends: a load whose kind has no entry.
    pub fn board() -> Load {
        Load {
            half_length: HALF_LENGTH,
            half_width: HALF_WIDTH,
            grips: [-HALF_LENGTH, HALF_LENGTH],
            inner: [None; INNER],
            crew: 2,
            turn: Quat::IDENTITY,
            middle: Vec3::ZERO,
            rest: 0,
            long: Vec3::new(HALF_LENGTH, 0, 0),
            half: Vec3::new(HALF_LENGTH, 0, HALF_WIDTH),
            carried: HEIGHT,
            above: 0,
            grip: HEIGHT,
            grip_mid: Vec3::ZERO,
        }
    }

    /// Its long axis on the plan, lying turned `o` (µm, from its middle to the + end of its length); none when that
    /// axis stands more than half upright (a standing frame: its carriers take it along the line they stand on).
    pub fn lies_along(&self, o: Quat) -> R<Option<Xz>> {
        let v = o.rotate(self.long).map_err(pose_refusal)?;
        Ok((2 * len([v.x, v.z]) >= self.half_length).then_some([v.x, v.z]))
    }

    /// The load lifted the other way round, its + end behind (0.135 C4): its grips swapped, and a half turn more so it
    /// does not swing round as it is lifted.
    pub fn reversed(&self) -> R<Load> {
        let half = Quat::from_yaw_mdeg(180_000).map_err(pose_refusal)?;
        let mut inner = [None; INNER];
        for (k, g) in self.inner.iter().flatten().rev().enumerate() {
            inner[k] = Some(-g);
        }
        Ok(Load {
            grips: [-self.grips[1], -self.grips[0]],
            inner,
            turn: half.then(self.turn).map_err(pose_refusal)?,
            ..*self
        })
    }

    /// Where the load is held in the carry's slot (0.135 C4): its middle at the slot's origin, its long axis between
    /// the carriers. Its position and orientation in the carry's frame.
    pub fn held(&self) -> R<(Vec3, Quat)> {
        let m = self.turn.rotate(self.middle).map_err(pose_refusal)?;
        Ok((Vec3::new(-m.x, -m.y, -m.z), self.turn))
    }

    /// The load held at `position` turned `turn` in its crew's slot instead of as [`Load::held`] has it (a frame taken
    /// standing from its stand), its [`Load::rest`] the half of it that stands upright so turned: set down, it rests on
    /// its lowest side on the floor, not its middle (which would sink a standing frame half its height into the ground).
    /// Its middle is [`Load::above`] its carry's node there. One that stands so held (its long axis more than half
    /// upright, [`Load::lies_along`]) is carried [`STAND_LIFT`] above its carriers' feet, any other by its grips
    /// ([`Load::carried_at`]).
    pub fn held_at(&self, position: Vec3, turn: Quat) -> R<Load> {
        let mut l = Load { turn, ..*self };
        l.rest = l.held_half()?.y;
        l.above = position.y + turn.rotate(self.middle).map_err(pose_refusal)?.y;
        l.carried = if self.lies_along(turn)?.is_none() {
            STAND_LIFT
        } else {
            l.carried_at()?
        };
        Ok(l)
    }

    /// Height of the carry node above the carriers' feet (#5462). Subtract the turned grips' mean
    /// height above the middle from the chosen [`Load::grip`], allowing [`LOW_CLEAR`] under the load.
    /// A slot at the underside also raises the grips by [`Load::above`] (51 mm on a beam). If that
    /// would put the top above [`TOP_CLEAR`], try the same grip height measured from the middle,
    /// correcting for the slot offset. Keep the [`HEIGHT`] fallback for grips too low to fit.
    pub fn carried_at(&self) -> R<i64> {
        let g = self.turn.rotate(self.grip_mid).map_err(pose_refusal)?.y;
        let e = self.held_half()?.y;
        let node = (i128::from(self.grip) - i128::from(g))
            .max(i128::from(LOW_CLEAR) + i128::from(e) - i128::from(self.above));
        if node + i128::from(self.above) + i128::from(e) <= i128::from(TOP_CLEAR) {
            return Ok(node as i64);
        }
        // An off-centre slot may raise a load twice. If the same grip height
        // fits with its middle over the node, place the material there and
        // express that height back in this slot's frame.
        let centre =
            (i128::from(self.grip) - i128::from(g)).max(i128::from(LOW_CLEAR) + i128::from(e));
        if centre + i128::from(e) <= i128::from(TOP_CLEAR) {
            return i64::try_from(centre - i128::from(self.above)).map_err(|_| Refusal {
                name: "carry-grip-out-of-reach",
                detail: "the height of the held part is outside its frame".into(),
            });
        }
        Ok(HEIGHT)
    }

    /// Where the load rests when set down (0.135 C4): its middle over `c` (on the floor, in the floor's frame, µm)
    /// and its long axis along `q`'s +x. Its position and orientation in the floor's frame.
    pub fn resting(&self, c: Vec3, q: Quat) -> R<(Vec3, Quat)> {
        let o = q.then(self.turn).map_err(pose_refusal)?;
        let m = o.rotate(self.middle).map_err(pose_refusal)?;
        Ok((Vec3::new(c.x - m.x, c.y + self.rest - m.y, c.z - m.z), o))
    }

    /// The pose of the carry's node with the load held in its slot ([`Load::held`]) exactly where it lies at `lay` (its
    /// position and turn in the node's frame): its middle, turned so the held load keeps its turn (#5067: where a
    /// lift's track starts).
    pub fn lying(&self, lay: (Vec3, Quat)) -> R<(Vec3, Quat)> {
        let m = lay.1.rotate(self.middle).map_err(pose_refusal)?;
        let q = lay.1.then(inverse(self.turn)?).map_err(pose_refusal)?;
        Ok((Vec3::new(lay.0.x + m.x, lay.0.y + m.y, lay.0.z + m.z), q))
    }

    /// The load an entry states, read once at a world's start (#7136): `None` for an entry that states none ([`states_load`]),
    /// its load, or why the load it states does not read, so a world never starts carrying a kind it cannot read.
    pub fn stated(entry: &Json) -> Result<Option<Load>, String> {
        match Load::of(entry) {
            Ok(load) => Ok(Some(load)),
            Err(why) if states_load(entry) => Err(why),
            Err(_) => Ok(None),
        }
    }

    /// A load from its kind's entry (`souls-entry/1`): `geometry.bounds_mm`, the `grip` points and
    /// `state.carry_crew` (else `state.hold_crew`). An entry with no bounds, or fewer than two grips apart along its length, is not a load.
    pub fn of(entry: &Json) -> Result<Load, String> {
        let bounds: Vec<i64> = entry
            .get("geometry")
            .and_then(|g| g.get("bounds_mm"))
            .and_then(Json::arr)
            .ok_or("a load states geometry.bounds_mm")?
            .iter()
            .map(|v| match v {
                Json::Int(n) => i64::try_from(*n).map_err(|_| "geometry.bounds_mm: a side in mm"),
                _ => Err("geometry.bounds_mm: a side in mm"),
            })
            .collect::<Result<_, _>>()?;
        let [w, h, d] = bounds[..] else {
            return Err("geometry.bounds_mm are three sides".into());
        };
        let sides = [w, h, d];
        let axis = (0..3).max_by_key(|i| (sides[*i], 3 - *i)).unwrap_or(2);
        let across = (0..3)
            .filter(|i| *i != axis)
            .map(|i| sides[i])
            .max()
            .unwrap_or(0);
        // The entry's frame: x and z centred, y from the floor up (entry-format.md, section 5).
        let middle = if axis == 1 { h / 2 } else { 0 };
        // Each grip along its length from its middle, and its point in its own frame (µm), in order along it.
        let mut points: Vec<(i64, Vec3)> = entry
            .get("points")
            .and_then(Json::obj)
            .unwrap_or(&[])
            .iter()
            .filter(|(_, p)| p.get("role").and_then(Json::str) == Some("grip"))
            .filter_map(|(_, p)| {
                let at = p.get("at_mm").and_then(Json::arr)?;
                let c = |k: usize| match at.get(k)? {
                    Json::Int(n) => i64::try_from(*n).ok(),
                    _ => None,
                };
                let at = [c(0)?, c(1)?, c(2)?];
                Some((
                    (at[axis] - middle) * 1000,
                    Vec3::new(at[0] * 1000, at[1] * 1000, at[2] * 1000),
                ))
            })
            .collect();
        points.sort_by_key(|(a, _)| *a);
        let along: Vec<i64> = points.iter().map(|(a, _)| *a).collect();
        let (Some(&(back, b_at)), Some(&(front, f_at))) = (points.first(), points.last()) else {
            return Err("a load names its grip points (points with role grip and at_mm)".into());
        };
        if front <= back {
            return Err("a load's grip points are apart along its longest side".into());
        }
        let mut inner = [None; INNER];
        let between = &along[1..along.len() - 1];
        for (k, g) in between.iter().take(INNER).enumerate() {
            inner[k] = Some(*g);
        }
        // 0.135 C6: how many carry it is its own field, so a part one holds standing can take four to carry.
        let count = |field| {
            entry
                .get("state")
                .and_then(|s| s.get(field))
                .and_then(|c| c.get("default"))
        };
        let crew = match count("carry_crew").or_else(|| count("hold_crew")) {
            Some(Json::Int(n)) => u64::try_from(*n)
                .map_err(|_| "state.carry_crew (else state.hold_crew) is a count")?,
            _ => 2,
        };
        // Its longest side onto the carry's +x (0.135 C4): x stays; z by a quarter turn about y; y laid flat, by the
        // turn that takes y to x, x to z and z to y, so its wider side lies across as `half_width` has it.
        let (turn, up) = match axis {
            0 => (Ok(Quat::IDENTITY), h),
            1 => (Quat::new(1 << 29, -(1 << 29), -(1 << 29), -(1 << 29)), d),
            _ => (Quat::from_yaw_mdeg(90_000), h),
        };
        let mut load = Load {
            half_length: sides[axis] * 500,
            half_width: across * 500,
            grips: [back, front],
            inner,
            crew,
            turn: turn.map_err(|e| format!("a load's turn: {e:?}"))?,
            middle: Vec3::new(0, h * 500, 0),
            rest: up * 500,
            long: match axis {
                0 => Vec3::new(w * 500, 0, 0),
                1 => Vec3::new(0, h * 500, 0),
                _ => Vec3::new(0, 0, d * 500),
            },
            half: Vec3::new(w * 500, h * 500, d * 500),
            carried: HEIGHT,
            above: 0,
            // E210: the middle of its end grips from its middle (`middle` below), µm.
            grip: HEIGHT,
            grip_mid: Vec3::new(
                (b_at.x + f_at.x) / 2,
                (b_at.y + f_at.y) / 2 - h * 500,
                (b_at.z + f_at.z) / 2,
            ),
        };
        load.carried = load
            .carried_at()
            .map_err(|e| format!("a load's height: {e:?}"))?;
        Ok(load)
    }

    /// What it takes up as it is held turned [`Load::turn`] (0.135 C7), about its middle at the carry's slot: half its
    /// extent along the carry (x), up (y) and across (z), µm, the bounds of its turned corners.
    pub fn held_half(&self) -> R<Vec3> {
        let h = self.half;
        let mut e = Vec3::ZERO;
        for k in 0..8 {
            let s = |b: i64, v: i64| if k & b == 0 { v } else { -v };
            let c = self
                .turn
                .rotate(Vec3::new(s(1, h.x), s(2, h.y), s(4, h.z)))
                .map_err(pose_refusal)?;
            e = Vec3::new(e.x.max(c.x.abs()), e.y.max(c.y.abs()), e.z.max(c.z.abs()));
        }
        Ok(e)
    }

    /// At recovery use the recorded carry node above its verified floor for both support
    /// and collision checks, even when the carry never reached its cruising height.
    pub fn at_height(mut self, node_y: i64, floor: i64) -> Self {
        self.carried = node_y - floor;
        self
    }

    /// Its outline as it is held, as a load to draw on the plan ([`outline`]), and the heights it spans, µm above its
    /// carriers' feet: its middle [`Load::above`] its node at [`Load::carried`] (0.135 C7).
    pub fn as_held(&self) -> R<(Load, [i64; 2])> {
        let e = self.held_half()?;
        let plan = Load {
            half_length: e.x,
            half_width: e.z,
            ..*self
        };
        let middle = self.carried + self.above;
        Ok((plan, [middle - e.y, middle + e.y]))
    }

    /// Where a carrier at the grip `along` its length (µm from its middle) holds it: the middle of its two hands, each
    /// [`grips::HAND_HALF`] from the grip and kept within its length, as [`grips::assign`] places them (#5067). A grip
    /// nearer its end than a hand's width is held that much nearer its middle (a timber bundle's end grip, 0.1 m), so
    /// the lift's checks and a seating's measure a carrier's reach to the same place.
    pub fn hold_along(&self, along: i64) -> i64 {
        let h = self.half_length;
        ((along - grips::HAND_HALF).clamp(-h, h) + (along + grips::HAND_HALF).clamp(-h, h)) / 2
    }

    /// How far beyond its end grip each end carrier stands, µm, the back's then the front's (#5067; E202, #5424: each
    /// end by itself). [`REACH`] for a load that blocks a walking body where it is set down (a body's ground keeps
    /// 0.34 m from it: nearer, its own carriers would stand on none). For one too low to block (a beam, a rail, a
    /// cloth, a frame laid flat): as near as [`REACH_NEAR`], so its far hand is 0.35 m ahead of it and it stands
    /// upright, but never nearer that end of the load than [`END_CLEAR`] beyond it, so no part of its body stands on
    /// the load's outline (the load is not carried through its carrier, nor taken from on top of it: a lying frame's
    /// grips are 0.13 m and 0.32 m in from its ends). B9's board, of no entry, keeps [`REACH`].
    pub fn reach(&self) -> [i64; 2] {
        let low = self.rest > 0 && 2 * self.rest <= crate::ground::BODY_LOW * 1000;
        if !low {
            return [REACH; 2];
        }
        let end = |over: i64| (over + END_CLEAR).max(REACH_NEAR);
        [
            end(self.half_length + self.grips[0]),
            end(self.half_length - self.grips[1]),
        ]
    }

    /// Where its back and front carriers stand along the carry, from its middle: [`Load::reach`] beyond each grip.
    pub fn places(&self) -> [i64; 2] {
        let [b, f] = self.reach();
        [self.grips[0] - b, self.grips[1] + f]
    }

    /// How many carriers it takes at most (0.135 C5): one at each grip.
    pub fn most(&self) -> usize {
        2 + self.inner.iter().flatten().count()
    }

    /// Where its side carriers stand (0.135 C5), in join order: each beside its grip between the ends, from the back
    /// toward the front, [`SIDE_REACH`] off its side, the first on its + side, then alternating. Each `[along, across]`
    /// from its middle, µm, in the carry's frame: along its +x, from the back toward the front, and across its +z.
    pub fn side_places(&self) -> Vec<[i64; 2]> {
        let off = self.half_width + SIDE_REACH;
        self.inner
            .iter()
            .flatten()
            .enumerate()
            .map(|(k, g)| [*g, if k % 2 == 0 { off } else { -off }])
            .collect()
    }

    /// A place on the plan `[along, across]` from the load's middle at `middle` (µm), along its axis `a` (from the back
    /// toward the front) and across it (+ to `a`'s left: `[-a.z, a.x]`): where a refusal says to stand (E202).
    pub fn stand_at(middle: Xz, a: Xz, [along, across]: [i64; 2]) -> Xz {
        let (l, u) = (len(a), scale(a, along, len(a)));
        let n = scale([-a[1], a[0]], across, l);
        [middle[0] + u[0] + n[0], middle[1] + u[1] + n[1]]
    }

    /// Whether it is held the other way round ([`Load::reversed`]): its own + end at the carry's back.
    fn turned_round(&self) -> bool {
        self.turn.rotate(self.long).is_ok_and(|v| v.x < 0)
    }

    /// Its grips between its ends ([`Load::inner`], µm along the carry from its middle) in its own order, from its own
    /// − end (E202, #5424: `side 1` first, whichever way round it is held).
    pub fn inner_own(&self) -> Vec<i64> {
        let mut v: Vec<i64> = self.inner.iter().flatten().copied().collect();
        if self.turned_round() {
            v.reverse();
        }
        v
    }

    /// The name of its grip `k` in its own order (0 its own − end's, its last its own + end's) in `names` (its kind's
    /// grips in that order, [`grips::grips_of`]); `its grip` when its kind names none there.
    fn grip_name(names: &[grips::Grip], k: usize) -> &str {
        names.get(k).map_or("its grip", |g| g.name.as_str())
    }

    /// The checks before the lift of its side carriers (0.135 C5), after [`Load::check`]'s: `crew` carriers, more than
    /// its grips refused `carry-crew-too-large`; and each side carrier in `sides` (in join order, where it stands on the
    /// open ground's plan, µm) within [`GRIP_REACH`] of where it holds the load ([`Load::hold_along`] its grip, at the
    /// load's edge as it is held on the side it stands: [`grips::assign`]'s contact, #5067), or refused
    /// `carry-grip-out-of-reach`, naming it, its grip (by its point name in `names`, its kind's grips in its own order)
    /// and where to stand: beside that grip, [`SIDE_REACH`] off the load's side it is on. The sides hold the grips between
    /// the ends in order along the load ([`pair_sides`], E202, #7604). The load's middle at `middle`,
    /// its grips along `axis` (the front's and the back's line when none), from the back at `back` toward the front at
    /// `front`.
    #[allow(clippy::too_many_arguments)]
    pub fn check_sides(
        &self,
        crew: usize,
        front: Xz,
        back: Xz,
        middle: Xz,
        axis: Option<Xz>,
        sides: &[(Id, Xz)],
        names: &[grips::Grip],
    ) -> R<()> {
        if crew > self.most() {
            return refuse(
                "carry-crew-too-large",
                format!("{crew} carrying; it has {} grips", self.most()),
            );
        }
        let a = axis.unwrap_or([front[0] - back[0], front[1] - back[1]]);
        let l = len(a);
        // Its edge as it is held: half what it takes up across the carry, not the larger of its other two sides (a
        // beam's 51 mm, not its 102 mm height).
        let across = self.held_half()?.z;
        let own = self.inner_own();
        // Paired as `grips::assign` pairs them at the lift (one rule, the same measure): each grip where it will be held,
        // the load's middle between the front and the back, and each side along their line from their middle
        // (`Carry::place_of`'s along).
        let line = [front[0] - back[0], front[1] - back[1]];
        let mid = [(front[0] + back[0]) / 2, (front[1] + back[1]) / 2];
        let along_of = |at: Xz| {
            let d = [at[0] - mid[0], at[1] - mid[1]];
            let dot =
                i128::from(line[0]) * i128::from(d[0]) + i128::from(line[1]) * i128::from(d[1]);
            i64::try_from(dot / i128::from(len(line).max(1))).unwrap_or(0)
        };
        let stood: Vec<i64> = sides.iter().map(|(_, at)| along_of(*at)).collect();
        for ((who, at), k) in sides.iter().zip(pair_sides(&own, &stood)) {
            let Some(k) = k else { continue };
            let along = own[k];
            let u = scale(a, self.hold_along(along), l);
            let grip = [middle[0] + u[0], middle[1] + u[1]];
            // Its edge on the carrier's side: across the axis by half the load's extent that way.
            let d = [at[0] - grip[0], at[1] - grip[1]];
            let plus =
                i128::from(a[0]) * i128::from(d[1]) - i128::from(a[1]) * i128::from(d[0]) > 0;
            let sign = if plus { 1 } else { -1 };
            let n = scale([-a[1], a[0]], across, l);
            let edge = [grip[0] + sign * n[0], grip[1] + sign * n[1]];
            let off = len([at[0] - edge[0], at[1] - edge[1]]);
            if off > GRIP_REACH {
                let to = Load::stand_at(middle, a, [along, sign * (self.half_width + SIDE_REACH)]);
                return refuse(
                    "carry-grip-out-of-reach",
                    format!(
                        "the side carrier {} stands {} mm from {}, its grip between its ends in order along the load, at ({}, {}) \
                         mm; at most {} mm; next: stand at ({}, {}) mm",
                        replica::world_model::show(*who),
                        off / 1000,
                        Load::grip_name(names, k + 1),
                        edge[0] / 1000,
                        edge[1] / 1000,
                        GRIP_REACH / 1000,
                        to[0] / 1000,
                        to[1] / 1000,
                    ),
                );
            }
        }
        Ok(())
    }

    /// The checks before the lift (see the module's notes): `crew` carriers, the front at `front` and the back at
    /// `back`, the load's middle at `middle` (each the open ground's plan, µm), its grips along `axis` on the plan from
    /// the back toward the front ([`Load::lies_along`]; the carriers' own line when it stands); and, if the lift names
    /// one, the front's destination `to` and the fixed geometry on the way, straight or turning (0.135 R2).
    /// `carry-crew-too-small`, `carry-grip-out-of-reach`, `carry-load-blocked`, `carry-unproven`. A way that turns it,
    /// when the straight way clips: where its carriers stand at each pose ([`turn::turn_way`]).
    pub fn check(
        &self,
        crew: usize,
        front: Xz,
        back: Xz,
        middle: Xz,
        axis: Option<Xz>,
        to: Option<(Xz, &Fixed)>,
    ) -> R<Option<Vec<turn::Ends>>> {
        self.check_lift(crew, front, back, middle, axis, &[])?;
        match to {
            Some((to, fixed)) => self.way_to(fixed, front, back, to),
            None => Ok(None),
        }
    }

    /// [`Load::check`] but the way: its crew and its grips, each end carrier within [`GRIP_REACH`] of where it holds
    /// the load ([`Load::hold_along`] its grip). worldd's engine has the way ([`Load::way_to`]) found off the clock and
    /// answers the lift when it comes back.
    pub fn check_lift(
        &self,
        crew: usize,
        front: Xz,
        back: Xz,
        middle: Xz,
        axis: Option<Xz>,
        names: &[grips::Grip],
    ) -> R<()> {
        if (crew as u64) < self.crew {
            return refuse(
                "carry-crew-too-small",
                format!("{crew} carrying; it takes {}", self.crew),
            );
        }
        let d = [front[0] - back[0], front[1] - back[1]];
        // 0.135 C4: the grips lie along the load's own long axis, so carriers beside it are not at its grips. #5067:
        // each is measured to where it holds the load (`Load::hold_along`), as its hold is said and a seating checks it.
        let a = axis.unwrap_or(d);
        // E202: each end's grip by its point name, its own − end's first; held the other way round, the front holds it.
        let last = names.len().saturating_sub(1);
        let (fk, bk) = if self.turned_round() {
            (0, last)
        } else {
            (last, 0)
        };
        let [b_at, f_at] = self.places();
        // #8446: a crew of two at a lying load's two opposed side holds is measured to those contacts, where its
        // hands will be said to be, and told to stand beside them.
        let side = match axis {
            Some(_) if crew == 2 => self.side_holds(names)?,
            _ => None,
        };
        for (who, at, along, k, place) in [
            ("front", front, self.hold_along(self.grips[1]), fk, f_at),
            ("back", back, self.hold_along(self.grips[0]), bk, b_at),
        ] {
            let grip = match side {
                Some(pair) => Load::stand_at(middle, a, pair[k]),
                None => {
                    let u = scale(a, along, len(a));
                    [middle[0] + u[0], middle[1] + u[1]]
                }
            };
            let off = len([at[0] - grip[0], at[1] - grip[1]]);
            if off > GRIP_REACH {
                let station = match side {
                    Some(pair) => self.beside(pair[k])?,
                    None => [place, 0],
                };
                let p = Load::stand_at(middle, a, station);
                return refuse(
                    "carry-grip-out-of-reach",
                    format!(
                        "the {who} stands {} mm from {} at ({}, {}) mm; at most {} mm; next: stand at ({}, {}) mm",
                        off / 1000,
                        Load::grip_name(names, k),
                        grip[0] / 1000,
                        grip[1] / 1000,
                        GRIP_REACH / 1000,
                        p[0] / 1000,
                        p[1] / 1000,
                    ),
                );
            }
        }
        Ok(())
    }

    /// A pair of authored holds on opposite sides, measured in the level load frame.
    fn lateral_pair(&self, names: &[grips::Grip]) -> R<Option<[Xz; 2]>> {
        let [a, b] = names else { return Ok(None) };
        if a.hand_offsets.is_none() || b.hand_offsets.is_none() {
            return Ok(None);
        }
        let plan = |g: &grips::Grip| -> R<Xz> {
            let p = self
                .turn
                .rotate(g.at.minus(self.middle).map_err(pose_refusal)?)
                .map_err(pose_refusal)?;
            Ok([p.x, p.z])
        };
        let (a, b) = (plan(a)?, plan(b)?);
        Ok((a[1].signum() * b[1].signum() < 0).then_some([a, b]))
    }

    /// Whether two explicit grip pairs approach the load from opposite sides.
    pub fn has_side_pair(&self, names: &[grips::Grip]) -> R<bool> {
        self.lateral_pair(names).map(|v| v.is_some())
    }

    /// The two opposed side holds a crew of two lifts it by where it lies (#8446): each hold's contact, the middle of
    /// its two authored hands, `[along, across]` from the load's middle in the level load frame as it is held (µm), in
    /// its kind's own order (`names`, [`grips::grips_of`]). None unless its kind states exactly two holds, both with
    /// authored hands, on opposite sides of its long axis, and the load's middle lies inside its four hand points on
    /// the plan by [`SIDE_SUPPORT`]: two holds at one end, or in a line that passes beside its middle, do not bear it
    /// level, and such a load is lifted by its ends or not at all.
    pub fn side_holds(&self, names: &[grips::Grip]) -> R<Option<[Xz; 2]>> {
        let Some(pair) = self.lateral_pair(names)? else {
            return Ok(None);
        };
        let mut hands: Vec<Xz> = Vec::with_capacity(4);
        for g in names {
            for o in g.hand_offsets.into_iter().flatten() {
                let at =
                    g.at.plus(o)
                        .and_then(|p| p.minus(self.middle))
                        .map_err(pose_refusal)?;
                let p = self.turn.rotate(at).map_err(pose_refusal)?;
                hands.push([p.x, p.z]);
            }
        }
        Ok(inside_by(&hands, SIDE_SUPPORT).then_some(pair))
    }

    /// Where a carrier stands for the side hold whose contact is `hold` (`[along, across]` from the load's middle,
    /// [`Load::side_holds`]): beside it, [`SIDE_REACH`] off the load's side the hold is on.
    pub fn beside(&self, hold: Xz) -> R<Xz> {
        Ok([
            hold[0],
            hold[1].signum() * (self.held_half()?.z + SIDE_REACH),
        ])
    }

    /// Where its two carriers stand for its side holds ([`Load::side_holds`], none when it has none), the back's then
    /// the front's, on the plan (µm): the load's middle at `middle`, its long axis along `axis` from the back toward
    /// the front. What a refusal of a side lift says next (#8446).
    pub fn side_stations(&self, names: &[grips::Grip], middle: Xz, axis: Xz) -> R<Option<[Xz; 2]>> {
        let Some(pair) = self.side_holds(names)? else {
            return Ok(None);
        };
        let (fk, bk) = if self.turned_round() { (0, 1) } else { (1, 0) };
        Ok(Some([
            Load::stand_at(middle, axis, self.beside(pair[bk])?),
            Load::stand_at(middle, axis, self.beside(pair[fk])?),
        ]))
    }

    /// The way for its front from `front` to `to`, its back at `back` (the open ground's plan, µm), past `fixed`:
    /// none when the straight way is clear, else one that turns it (0.135 R2, [`turn::turn_way`]: where its carriers
    /// stand at each pose), or `carry-load-blocked` or `carry-unproven`. A sweep and a search, so worldd runs it off
    /// the clock.
    pub fn way_to(&self, fixed: &Fixed, front: Xz, back: Xz, to: Xz) -> R<Option<Vec<turn::Ends>>> {
        let span = len([front[0] - back[0], front[1] - back[1]]);
        if sweep_load(&[back, front, to], fixed, self, span).is_ok() {
            return Ok(None);
        }
        turn::turn_way(self, fixed, front, back, to, turn::BUDGET).map(Some)
    }
}

/// The carry as E23's group (`v2/docs/moving-group.md`, the `carried-load` fixture with this carry's ids): the board
/// rides `activity`'s node, `leader` walks in front and steers, `follower` walks behind.
pub fn group(activity: Id, board: Id, leader: Id, follower: Id) -> Group {
    let walker = |node, x, steers| Member {
        node,
        belongs: Belonging::Walker {
            place: Vec3::new(x, 0, 0),
        },
        steers,
    };
    Group {
        node: activity,
        track: false,
        members: vec![
            Member {
                node: board,
                belongs: Belonging::Rider,
                steers: false,
            },
            walker(leader, HALF_LENGTH + REACH, true),
            walker(follower, -(HALF_LENGTH + REACH), false),
        ],
        outline: Outline::Rigid {
            half_length: HALF_LENGTH + REACH + 300_000,
            half_width: 280_000,
        },
        leave: Some(Leave::StopAndSetDown),
    }
}

/// A four-cornered outline on the open ground's plan, µm.
pub type Quad = [Xz; 4];

fn len(d: Xz) -> i64 {
    (i128::from(d[0]).pow(2) + i128::from(d[1]).pow(2)).isqrt() as i64
}

/// Which grip between its ends each side carrier of a load holds (E202, #5424, #7604): the sides in order along the
/// load with the grips in order along it (on a line, the nearest pairings never cross), the pairing whose farthest side
/// stands least far from its grip, and of those the one least far in sum. A crew standing off the load's middle by more
/// than half a grip's pitch has each side one grip along, never one side left with the far grip; and no side is sent
/// farther than another order would send it, the reach each is checked by. On a tie a side takes the grip earlier
/// along `grips`' measure. `grips`: where each of those grips lies along the load, in its own order (from its own −
/// end: `side 1` first); `sides`: where each side carrier stands along it, from the same origin, in join order. Each
/// side's grip as its index in `grips`; with more sides than grips, the sides the pairing leaves out hold none.
/// [`Load::check_sides`] and [`grips::assign`] both pair by it, so the lift checks the hold it says.
pub fn pair_sides(grips: &[i64], sides: &[i64]) -> Vec<Option<usize>> {
    let mut g: Vec<usize> = (0..grips.len()).collect();
    g.sort_by_key(|k| (grips[*k], *k));
    let mut s: Vec<usize> = (0..sides.len()).collect();
    s.sort_by_key(|k| (sides[*k], *k));
    let (n, m) = (s.len(), g.len());
    let apart = |i: usize, j: usize| (i128::from(sides[s[i]]) - i128::from(grips[g[j]])).abs();
    // `table[i][j]`: the least over the pairings of sides `s[i..]` with grips `g[j..]` (every side held while the
    // grips last) of what `take` makes of a pair and the rest's least; none where no pairing is allowed.
    let least = |take: &dyn Fn(i128, i128) -> Option<i128>| {
        let mut table = vec![vec![Some(0_i128); m + 1]; n + 1];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                let paired = table[i + 1][j + 1].and_then(|rest| take(apart(i, j), rest));
                let skipped = if n - i < m - j {
                    table[i][j + 1]
                } else if n - i > m - j {
                    table[i + 1][j]
                } else {
                    None
                };
                table[i][j] = match (paired, skipped) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                };
            }
        }
        table
    };
    // The farthest any side must stand from its grip, then the least sum within it.
    let farthest = least(&|d, rest| Some(d.max(rest)))[0][0].unwrap_or(0);
    let sum = least(&|d, rest| (d <= farthest).then_some(d + rest));
    let mut out = vec![None; n];
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        let d = apart(i, j);
        let paired = sum[i + 1][j + 1]
            .filter(|_| d <= farthest)
            .map(|rest| d + rest);
        if paired.is_some() && paired == sum[i][j] {
            out[s[i]] = Some(g[j]);
            (i, j) = (i + 1, j + 1);
        } else if n - i < m - j {
            j += 1;
        } else {
            i += 1;
        }
    }
    out
}

fn scale(d: Xz, by: i64, of: i64) -> Xz {
    [
        (i128::from(d[0]) * i128::from(by) / i128::from(of.max(1))) as i64,
        (i128::from(d[1]) * i128::from(by) / i128::from(of.max(1))) as i64,
    ]
}

/// The board between a leader standing at `front` and a follower at `back`: centred between them, along the line
/// from one to the other.
pub fn board(front: Xz, back: Xz) -> Quad {
    outline(front, back, &Load::board())
}

/// `load`'s outline between a leader at `front` and a follower at `back`, centred between them, along the line from
/// one to the other.
pub fn outline(front: Xz, back: Xz, load: &Load) -> Quad {
    let c = [(front[0] + back[0]) / 2, (front[1] + back[1]) / 2];
    let d = [front[0] - back[0], front[1] - back[1]];
    let l = len(d);
    let u = scale(d, load.half_length, l);
    let n = scale([-d[1], d[0]], load.half_width, l);
    [
        [c[0] + u[0] + n[0], c[1] + u[1] + n[1]],
        [c[0] + u[0] - n[0], c[1] + u[1] - n[1]],
        [c[0] - u[0] - n[0], c[1] - u[1] - n[1]],
        [c[0] - u[0] + n[0], c[1] - u[1] + n[1]],
    ]
}

/// How far inside its four hand points a load's middle must lie on the plan for two opposed side holds to bear it
/// level ([`Load::side_holds`], #8446), µm.
pub const SIDE_SUPPORT: i64 = 50_000;

/// Whether the origin lies inside the convex outline round `points` on the plan, at least `margin` from each of its
/// edges (µm). Fewer than three points apart, or all in one line, enclose nothing.
fn inside_by(points: &[Xz], margin: i64) -> bool {
    let cross = |o: Xz, a: Xz, b: Xz| {
        i128::from(a[0] - o[0]) * i128::from(b[1] - o[1])
            - i128::from(a[1] - o[1]) * i128::from(b[0] - o[0])
    };
    let mut sorted = points.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    if sorted.len() < 3 {
        return false;
    }
    // The outline round them, counter-clockwise (a monotone chain).
    let mut hull: Vec<Xz> = Vec::with_capacity(2 * sorted.len());
    for pass in 0..2 {
        let start = hull.len();
        let row: Vec<Xz> = match pass {
            0 => sorted.clone(),
            _ => sorted.iter().rev().copied().collect(),
        };
        for p in row {
            while hull.len() >= start + 2
                && cross(hull[hull.len() - 2], hull[hull.len() - 1], p) <= 0
            {
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
    }
    if hull.len() < 3 {
        return false;
    }
    (0..hull.len()).all(|i| {
        let (p, r) = (hull[i], hull[(i + 1) % hull.len()]);
        // The origin's distance inside this edge, times the edge's length.
        let inside = cross(p, r, [0, 0]);
        let edge = len([r[0] - p[0], r[1] - p[1]]);
        inside >= i128::from(margin) * i128::from(edge)
    })
}

/// Whether two convex outlines overlap (separating axes on every edge of both); touching is not overlapping.
pub fn overlap(a: &Quad, b: &Quad) -> bool {
    for q in [a, b] {
        for i in 0..4 {
            let (p, r) = (q[i], q[(i + 1) % 4]);
            let axis = [i128::from(p[1] - r[1]), i128::from(r[0] - p[0])];
            let proj = |s: &Quad| {
                s.iter().fold((i128::MAX, i128::MIN), |(lo, hi), v| {
                    let d = axis[0] * i128::from(v[0]) + axis[1] * i128::from(v[1]);
                    (lo.min(d), hi.max(d))
                })
            };
            let ((a0, a1), (b0, b1)) = (proj(a), proj(b));
            if a1 <= b0 || b1 <= a0 {
                return false;
            }
        }
    }
    true
}

fn bounds(q: &Quad) -> [i64; 4] {
    q.iter()
        .fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |b, v| {
            [
                b[0].min(v[0]),
                b[1].min(v[1]),
                b[2].max(v[0]),
                b[3].max(v[1]),
            ]
        })
}

/// Cells of the index, µm.
const CELL: i64 = 4_000_000;

/// Preserve the surface used for body-height and overhead boxes. Only a box that
/// was below every such span needs a new reference height. A nearby higher floor
/// must never turn an existing lintel into a low support.
fn floor_band(y0: i64, y1: i64, levels: impl Iterator<Item = i64> + Clone) -> Option<[i64; 2]> {
    let above = |clearance| {
        levels
            .clone()
            .filter(|&y| y1 > y + clearance && y <= y0 + BODY_LOW * 1000)
            .max()
    };
    let floor = levels
        .clone()
        .find(|&y| y1 > y + BODY_LOW * 1000 && y0 < y + BODY_HIGH * 1000)
        .or_else(|| above(BODY_LOW * 1000))
        .or_else(|| above(0))?;
    Some([y0 - floor, y1 - floor])
}

/// The fixed geometry a carried board must not overlap, on its ground's plan (µm), indexed by 4 m cells: on the open
/// ground, the boxes above it and on the lowest floor of each building on it; on a floor, the boxes of its building
/// that rise above it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fixed {
    pub quads: Vec<Quad>,
    /// Each outline's height span above the floor or ground under it, µm (0.135 C7: a load carried over a low box
    /// passes it).
    pub heights: Vec<[i64; 2]>,
    /// On a floor: the height in its frame (its building's, the same on every storey) its boxes are measured from, its
    /// own surface's; a reader standing at another height takes them from there ([`Fixed::seen_from`], #8766). None on
    /// the open ground, where each box is measured from the ground under it.
    level: Option<i64>,
    /// On a floor: its building's boxes that do not rise above [`Fixed::level`] (a storey below, a footing), each with
    /// its span from that level. No reader at that level meets them; one standing lower may.
    under: Vec<(Quad, [i64; 2])>,
    cells: BTreeMap<(i64, i64), Vec<u32>>,
}

impl Fixed {
    /// The fixed geometry of `ground`, the one reading every check of a carry takes (#8766: its steps and turns, its
    /// set-down, the place beside, a lay-down). The open ground's: the boxes above it, each measured from the ground
    /// under it, and those on the lowest floor of each building standing on it. A floor's: its building's boxes, each
    /// measured from the floor's own surface, never from the building's origin, so on any storey a box is as high as
    /// it stands over that storey, and one that stands on another is not on this one. Readers whose carriers stand at
    /// another height of that building (a stair, the next storey) take it from there ([`Fixed::seen_from`]).
    pub fn of(tree: &Tree, ground: Id) -> Result<Fixed, String> {
        let gh = tree.handle(ground).ok_or("no such ground")?;
        // A node that is neither an open ground nor a floor has no ground of its own, so nothing on it is cut out of
        // a walk: it has no fixed geometry (0.135 C7: a carry over it is not stopped for want of a scene).
        let kind = plain(tree.node(gh).ok_or("no such ground")?.kind().as_str()).to_owned();
        if kind != GROUND && kind != FLOOR {
            return Ok(Fixed::new(Vec::new()));
        }
        let scene = Scene::of(tree, ground)?;
        if kind == FLOOR {
            // A floor's own surfaces come first in its scene (the treads up to a low one after them).
            let level = scene.surfaces.first().map_or(0, |s| s.y);
            let boxes = scene
                .solids
                .iter()
                .map(|s| (s.ring, [s.y0 - level, s.y1 - level]));
            return Ok(Fixed::on_floor(boxes, level));
        }
        // On the open ground a box is read against the ground's height under it (its terrain's, raised or sloped).
        let t = scene.terrain.as_ref();
        let mut quads: Vec<Quad> = Vec::new();
        let mut heights = Vec::new();
        for s in &scene.solids {
            let c = s
                .ring
                .iter()
                .fold([0, 0], |a, p| [a[0] + p[0] / 4, a[1] + p[1] / 4]);
            let g = Terrain::ground(t, c[0], c[1], s.y0);
            // A load can hang below a walking step or extend above the workers.
            if s.y1 > g {
                quads.push(s.ring);
                heights.push([s.y0 - g, s.y1 - g]);
            }
        }
        // The lowest floor of each building: by parent, the floor whose frame stands lowest on the ground.
        let mut lowest: BTreeMap<Handle, (i64, Handle)> = BTreeMap::new();
        let mut stack = vec![gh];
        while let Some(h) = stack.pop() {
            let kids = tree.children(h).ok_or("a node that is gone")?;
            for &c in kids.iter() {
                // A thing being carried is nowhere on the ground: neither it nor a floor it holds is fixed geometry,
                // its own carriers' included (racks T9).
                if carried(tree, c) {
                    continue;
                }
                let n = tree.node(c).ok_or("a node that is gone")?;
                if plain(n.kind().as_str()) == FLOOR {
                    let y = xform_to(tree, c, gh)?.pos.y;
                    let e = lowest.entry(h).or_insert((y, c));
                    if y < e.0 {
                        *e = (y, c);
                    }
                } else {
                    stack.push(c);
                }
            }
        }
        for &(_, h) in lowest.values() {
            let id = tree.node(h).ok_or("a node that is gone")?.id();
            let x = xform_to(tree, h, gh)?;
            // Ground cover (a footpath, a lawn) is walked as the open ground and has no scene of its own.
            let Ok(s) = Scene::of(tree, id) else {
                continue;
            };
            for b in &s.solids {
                let Some(band) = floor_band(b.y0, b.y1, s.surfaces.iter().map(|f| f.y)) else {
                    continue;
                };
                heights.push(band);
                let mut q = [[0; 2]; 4];
                for (k, v) in b.ring.iter().enumerate() {
                    let p = x.point(Vec3::new(v[0], 0, v[1]))?;
                    q[k] = [p.x, p.z];
                }
                quads.push(q);
            }
        }
        Ok(Fixed::with_heights(quads, heights))
    }

    /// The boxes of a floor whose own surface is `level` up in its frame, each with its span from there: those that
    /// rise above it are its outlines, the rest are kept for a reader standing lower ([`Fixed::seen_from`]).
    fn on_floor(boxes: impl Iterator<Item = (Quad, [i64; 2])>, level: i64) -> Fixed {
        let (over, under): (Vec<_>, Vec<_>) = boxes.partition(|(_, h)| h[1] > 0);
        let (quads, heights) = over.into_iter().unzip();
        Fixed {
            level: Some(level),
            under,
            ..Fixed::with_heights(quads, heights)
        }
    }

    /// The height its boxes are measured from, when it is a floor's: the floor's own surface in its building's frame.
    pub fn level(&self) -> Option<i64> {
        self.level
    }

    /// This geometry as carriers whose floor is `floor` up in its ground's frame meet it (their feet's height, µm): a
    /// floor's boxes each as high as it stands over their feet, and one that does not rise above them is none; so a
    /// crew that has walked up a stair of its building, or onto its next storey, reads the boxes there and not those
    /// it left below (#8766). Itself at its own level, and on the open ground, whose boxes follow the ground under
    /// them.
    pub fn seen_from(&self, floor: i64) -> std::borrow::Cow<'_, Fixed> {
        use std::borrow::Cow;
        match self.level {
            Some(level) if level != floor => {
                let d = level - floor;
                let all = (self.quads.iter().copied().zip(self.heights.iter().copied()))
                    .chain(self.under.iter().copied())
                    .map(|(q, [lo, hi])| (q, [lo.saturating_add(d), hi.saturating_add(d)]));
                Cow::Owned(Fixed::on_floor(all, floor))
            }
            _ => Cow::Borrowed(self),
        }
    }

    /// This geometry with more outlines on its ground, each with its height span measured as its own are (from the
    /// floor's own surface on a floor, [`Fixed::level`]): they are read from another height with them.
    pub fn with(&self, quads: &[Quad], heights: &[[i64; 2]]) -> Fixed {
        let mut q = self.quads.clone();
        let mut h = self.heights.clone();
        q.extend_from_slice(quads);
        h.extend_from_slice(heights);
        Fixed {
            level: self.level,
            under: self.under.clone(),
            ..Fixed::with_heights(q, h)
        }
    }

    /// Outlines of any height.
    pub fn new(quads: Vec<Quad>) -> Fixed {
        let heights = vec![[i64::MIN, i64::MAX]; quads.len()];
        Fixed::with_heights(quads, heights)
    }

    /// Outlines, each with its height span above its floor (µm).
    pub fn with_heights(quads: Vec<Quad>, heights: Vec<[i64; 2]>) -> Fixed {
        let mut cells: BTreeMap<(i64, i64), Vec<u32>> = BTreeMap::new();
        for (k, q) in quads.iter().enumerate() {
            let b = bounds(q);
            for i in b[0].div_euclid(CELL)..=b[2].div_euclid(CELL) {
                for j in b[1].div_euclid(CELL)..=b[3].div_euclid(CELL) {
                    cells.entry((i, j)).or_default().push(k as u32);
                }
            }
        }
        Fixed {
            quads,
            heights,
            level: None,
            under: Vec::new(),
            cells,
        }
    }

    /// The first fixed outline `q` overlaps that a walking body meets (a height span within [`BODY_LOW`] to
    /// [`BODY_HIGH`] of its floor), if any.
    pub fn hit(&self, q: &Quad) -> Option<&Quad> {
        self.hit_but(q, [BODY_LOW * 1000, BODY_HIGH * 1000], &[])
    }

    /// The first fixed outline `q` overlaps whose height span meets `band` (µm above the floor)
    /// and that is not one of `but`, if any (0.135 C7).
    pub fn hit_but(&self, q: &Quad, band: [i64; 2], but: &[Quad]) -> Option<&Quad> {
        let b = bounds(q);
        for i in b[0].div_euclid(CELL)..=b[2].div_euclid(CELL) {
            for j in b[1].div_euclid(CELL)..=b[3].div_euclid(CELL) {
                for &k in self.cells.get(&(i, j)).into_iter().flatten() {
                    let f = &self.quads[k as usize];
                    let [lo, hi] = self.heights[k as usize];
                    let meets = lo < band[1] && hi > band[0];
                    if meets && overlap(q, f) && !but.contains(f) {
                        return Some(f);
                    }
                }
            }
        }
        None
    }

    /// Every fixed outline `q` overlaps, each once.
    pub fn hits(&self, q: &Quad) -> Vec<Quad> {
        let mut out: Vec<Quad> = Vec::new();
        for k in self.near(bounds(q)) {
            let f = &self.quads[k];
            if overlap(q, f) && !out.contains(f) {
                out.push(*f);
            }
        }
        out
    }

    /// The indices of the outlines indexed in the cells that meet the box `b`, each once.
    fn near(&self, b: [i64; 4]) -> BTreeSet<usize> {
        let mut seen = BTreeSet::new();
        for i in b[0].div_euclid(CELL)..=b[2].div_euclid(CELL) {
            for j in b[1].div_euclid(CELL)..=b[3].div_euclid(CELL) {
                seen.extend(
                    self.cells
                        .get(&(i, j))
                        .into_iter()
                        .flatten()
                        .map(|k| *k as usize),
                );
            }
        }
        seen
    }

    /// The fixed outlines a walking body meets that meet the box `b` (`[x0, z0, x1, z1]`, µm), each once: for
    /// drawing, and B9's checks.
    pub fn within(&self, b: [i64; 4]) -> Vec<&Quad> {
        let body = |k: &usize| {
            let [lo, hi] = self.heights[*k];
            lo < BODY_HIGH * 1000 && hi > BODY_LOW * 1000
        };
        self.near(b)
            .into_iter()
            .filter(body)
            .map(|k| &self.quads[k])
            .collect()
    }
}

/// The point `along` µm from the start of the polyline `path` (its end beyond it).
fn at(path: &[Xz], along: i64) -> Xz {
    let mut left = along;
    for w in path.windows(2) {
        let l = len([w[1][0] - w[0][0], w[1][1] - w[0][1]]);
        if left <= l {
            let d = scale([w[1][0] - w[0][0], w[1][1] - w[0][1]], left, l);
            return [w[0][0] + d[0], w[0][1] + d[1]];
        }
        left -= l;
    }
    *path.last().unwrap_or(&[0, 0])
}

/// Where the follower is on the trail when the leader is `along` µm from its start: the point behind it, on the
/// path, [`SPAN`] away (to within a millimetre).
fn trail(path: &[Xz], along: i64, span: i64) -> Xz {
    let lead = at(path, along);
    let (mut lo, mut hi) = (0, along);
    while hi - lo > 1_000 {
        let mid = (lo + hi) / 2;
        let p = at(path, mid);
        if len([lead[0] - p[0], lead[1] - p[1]]) > span {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at(path, lo)
}

/// Sweeps the board along `path` (the open ground's plan, µm), the follower starting at its first point and the leader
/// [`SPAN`] along it, the leader walking on to its end and the follower keeping to its trail. Refused before the lift
/// as `carry-board-clips` at the first pose whose board overlaps fixed geometry: how far along, and where.
pub fn sweep(path: &[Xz], fixed: &Fixed) -> R<u64> {
    sweep_load(path, fixed, &Load::board(), SPAN)
}

/// [`sweep`] for `load`, its carriers `span` µm apart (0.135 C2).
pub fn sweep_load(path: &[Xz], fixed: &Fixed, load: &Load, span: i64) -> R<u64> {
    let total: i64 = path
        .windows(2)
        .map(|w| len([w[1][0] - w[0][0], w[1][1] - w[0][1]]))
        .sum();
    if total < span {
        return refuse("carry-route-too-short", format!("{total} µm"));
    }
    let mut poses = 0;
    let mut along = span;
    loop {
        let lead = at(path, along);
        let q = outline(lead, trail(path, along, span), load);
        if let Some(f) = fixed.hit(&q) {
            return refuse(
                "carry-board-clips",
                format!(
                    "{} mm along the route, the board between ({}, {}) and ({}, {}) mm meets the box at ({}, {}) mm",
                    (along - span) / 1000,
                    q[0][0] / 1000,
                    q[0][1] / 1000,
                    q[2][0] / 1000,
                    q[2][1] / 1000,
                    f[0][0] / 1000,
                    f[0][1] / 1000
                ),
            );
        }
        poses += 1;
        if along >= total {
            return Ok(poses);
        }
        along = (along + SWEEP_STEP).min(total);
    }
}

/// Whether `load` may be carried from carriers at `from` to carriers at `to` (each `(front, back)` on the open ground's
/// plan, µm) without meeting fixed geometry (0.135 C7): its outline between them at every [`SWEEP_STEP`] of either
/// end on the way, both ends moving together, clear of `fixed` but the outlines in `but` and those wholly above or
/// below it, as it is held ([`Load::as_held`]); else `carry-load-blocked`, naming where.
pub fn way(fixed: &Fixed, load: &Load, from: (Xz, Xz), to: (Xz, Xz), but: &[Quad]) -> R<()> {
    let (load, band) = load.as_held()?;
    let moved = |a: Xz, b: Xz| len([b[0] - a[0], b[1] - a[1]]);
    let far = moved(from.0, to.0).max(moved(from.1, to.1));
    let n = far.div_euclid(SWEEP_STEP) + 1;
    let between = |a: Xz, b: Xz, k: i64| {
        let d = scale([b[0] - a[0], b[1] - a[1]], k, n);
        [a[0] + d[0], a[1] + d[1]]
    };
    for k in 1..=n {
        let q = outline(between(from.0, to.0, k), between(from.1, to.1, k), &load);
        if let Some(f) = fixed.hit_but(&q, band, but) {
            return refuse(
                "carry-load-blocked",
                format!(
                    "the load between ({}, {}) and ({}, {}) mm meets the box at ({}, {}) mm",
                    q[0][0] / 1000,
                    q[0][1] / 1000,
                    q[2][0] / 1000,
                    q[2][1] / 1000,
                    f[0][0] / 1000,
                    f[0][1] / 1000
                ),
            );
        }
    }
    Ok(())
}

/// The outline on the plan of `load`'s own material with its carry's node at `(p, q)` (its position and turn on its
/// ground, µm), when it lies level there and is turned only about the vertical (the node's turn, and that turn with
/// the load's own on it, are both yaws): the rectangle of its length and width as the two turns leave it on its
/// ground, about its middle over the node. A yaw-held load keeps its original rectangle: bounding it in the crew
/// frame first and then turning that box would enlarge the occupied material when the two representations
/// counter-rotate (a load held from opposite sides, off its ends, lies across its carriers' line). None for a node or
/// a load turned off level, whose outline each reader bounds.
fn level_outline(load: &Load, (p, q): (Vec3, Quat)) -> R<Option<Quad>> {
    let material = q.then(load.turn).map_err(pose_refusal)?;
    let [_, qx, _, qz] = q.parts();
    let [_, mx, _, mz] = material.parts();
    if qx != 0 || qz != 0 || mx != 0 || mz != 0 {
        return Ok(None);
    }
    let corner = |x: i64, z: i64| -> R<Xz> {
        let v = material
            .rotate(Vec3::new(x * load.half.x, 0, z * load.half.z))
            .map_err(pose_refusal)?;
        let v = p.plus(v).map_err(pose_refusal)?;
        Ok([v.x, v.z])
    };
    Ok(Some([
        corner(1, 1)?,
        corner(1, -1)?,
        corner(-1, -1)?,
        corner(-1, 1)?,
    ]))
}

/// The outline on the plan of `load` at rest under its carry's node at `(p, q)` (its position and turn on its
/// ground, µm: a set-down rests its middle under the node, turned as it is held, [`Load::resting`]): the material
/// that a box under it can bear up ([`rest_top`], #8569). A load lying level, turned only about the vertical, has
/// its own rectangle on its ground, the one [`outline_at`] takes it to occupy, whichever way its carriers' line runs
/// under it; one turned off level keeps the bounds of its turned corners along the node's turn ([`Load::as_held`]).
pub fn resting_outline(load: &Load, (p, q): (Vec3, Quat)) -> R<Quad> {
    if let Some(own) = level_outline(load, (p, q))? {
        return Ok(own);
    }
    let (plan, _) = load.as_held()?;
    let d = q.rotate(Vec3::new(1 << 20, 0, 0)).map_err(pose_refusal)?;
    let h = scale([d.x, d.z], 1_000_000, len([d.x, d.z]));
    let (front, back) = ([p.x + h[0], p.z + h[1]], [p.x - h[0], p.z - h[1]]);
    Ok(outline(front, back, &plan))
}

/// `load`'s outline on the plan with its carry's node at `node` (its position and turn on its ground, µm), and the
/// heights it spans above `floor` (its carriers' feet, µm in the ground's frame): what it takes up as it is held
/// about its middle, on a set-in's track as on a carry. Yaw-held material uses its composed orientation directly;
/// tilted material retains the conservative held-frame bounds ([`Load::held_half`]).
pub fn outline_at(load: &Load, (p, q): (Vec3, Quat), floor: i64) -> R<(Quad, [i64; 2])> {
    if let Some(own) = level_outline(load, (p, q))? {
        let middle = p.y + load.above - floor;
        return Ok((own, [middle - load.half.y, middle + load.half.y]));
    }
    let e = load.held_half()?;
    let u = q.rotate(Vec3::new(1 << 20, 0, 0)).map_err(pose_refusal)?;
    if u.x == 0 && u.z == 0 {
        return refuse(
            "part-pose",
            "a load held on end has no outline along the ground",
        );
    }
    let plan = Load {
        half_length: e.x,
        half_width: e.z,
        ..*load
    };
    let middle = p.y + load.above - floor;
    Ok((
        outline([p.x + u.x, p.z + u.z], [p.x - u.x, p.z - u.z], &plan),
        [middle - e.y, middle + e.y],
    ))
}

/// Whether `load` may rise from where it lies, its carry's node at `from`, straight up to `to` (its place on the
/// plan and its turn kept, [`Carry::straight_up`]; both on its ground, µm) past `fixed`, read as its carriers at
/// `floor` meet it (their feet's height, [`Fixed::seen_from`]): its own outline, every height it passes from its
/// lowest side at rest to its top as it is held, against every box, low ones too. A box is judged by its heights,
/// never by its outline: whatever reaches into the heights above the load's top at rest stops it, and one that only
/// stands within its heights at rest (one it lies against) it may leave, as a carry's first step may
/// ([`Carry::began_in`]); one it only touches (what it rests on) it does not meet. `fixed` is read without the load
/// itself, whose own box is not in its way. Else `carry-load-blocked`, naming the box (#8446: the whole rise is
/// judged before the load changes hands).
pub fn rise_way(
    fixed: &Fixed,
    load: &Load,
    from: (Vec3, Quat),
    to: (Vec3, Quat),
    floor: i64,
) -> R<()> {
    let (q, rest) = outline_at(load, from, floor)?;
    let (_, top) = outline_at(load, to, floor)?;
    let band = [rest[0].min(top[0]), rest[1].max(top[1])];
    let stops = |k: &usize| {
        let [lo, hi] = fixed.heights[*k];
        let over = rest[1] < band[1] && lo < band[1] && hi > rest[1];
        let under = hi <= rest[0] && hi > band[0];
        (over || under) && overlap(&q, &fixed.quads[*k])
    };
    match fixed.near(bounds(&q)).into_iter().find(stops) {
        Some(k) => refuse(
            "carry-load-blocked",
            format!(
                "lifted straight up from {} mm to {} mm above its carriers' floor, the load meets the box at ({}, {}) \
                 mm; next: clear what is over it",
                band[0] / 1000,
                band[1] / 1000,
                fixed.quads[k][0][0] / 1000,
                fixed.quads[k][0][1] / 1000
            ),
        ),
        None => Ok(()),
    }
}

/// Whether `load` may go from its node at `from` to its node at `to` (position in a straight line, turn blended, as
/// [`between`] has it) without meeting fixed geometry: its outline at every [`SWEEP_STEP`] of the way, at the height
/// it has there, against every box of `fixed` it does not pass over or under; touching is not meeting (a part slides
/// on the top of the one it will rest on). Else `part.way-blocked`, naming where and what.
pub fn node_way(
    fixed: &Fixed,
    load: &Load,
    floor: i64,
    from: (Vec3, Quat),
    to: (Vec3, Quat),
) -> R<()> {
    let d = |a: i64, b: i64| i128::from(a - b).pow(2);
    let far = (d(from.0.x, to.0.x) + d(from.0.y, to.0.y) + d(from.0.z, to.0.z)).isqrt();
    // A turn moves its ends: counted as a quarter circle of its half length at most.
    let swing = if from.1 == to.1 {
        0
    } else {
        i128::from(load.half_length) * 2
    };
    let n = i64::try_from((far + swing) / i128::from(SWEEP_STEP) + 1).unwrap_or(i64::MAX);
    for k in 0..=n {
        let at = between(from, to, (0, n), k)?;
        let (q, band) = outline_at(load, at, floor)?;
        if let Some(f) = fixed.hit_but(&q, band, &[]) {
            return refuse(
                "part.way-blocked",
                format!(
                    "at ({}, {}) mm, {} mm up, it meets the box at ({}, {}) mm",
                    at.0.x / 1000,
                    at.0.z / 1000,
                    band[0] / 1000,
                    f[0][0] / 1000,
                    f[0][1] / 1000
                ),
            );
        }
    }
    Ok(())
}

/// How far a load's underside may be from the top of a box and still rest on it, µm: within a millimetre (a joist on
/// the beam it slides over, [`node_bears`]); a load that far into a box from above is on it, not in it ([`depth_in`]).
pub const RESTS_ON: i64 = 1_000;

/// Whether `load`, its carry's node at `node`, rests on a fixed box: one under its outline whose top is where its
/// underside is, within [`RESTS_ON`] (a joist on the beam it slides over).
pub fn node_bears(fixed: &Fixed, load: &Load, floor: i64, node: (Vec3, Quat)) -> R<bool> {
    let (q, band) = outline_at(load, node, floor)?;
    Ok(fixed.near(bounds(&q)).into_iter().any(|k| {
        let [lo, hi] = fixed.heights[k];
        lo < hi && (hi - band[0]).abs() <= RESTS_ON && overlap(&q, &fixed.quads[k])
    }))
}

/// One step of a carry (0.135 C7): [`way`] from carriers at `from` to `to`, passing the outlines in `but`, which then
/// keeps only those the load still meets at `to`: what it began in is passed only until it is clear of it, and never
/// gone deeper into ([`no_deeper`], [`Carry::step`]).
pub fn step_way(
    fixed: &Fixed,
    load: &Load,
    from: (Xz, Xz),
    to: (Xz, Xz),
    but: &mut Vec<Quad>,
) -> R<()> {
    way(fixed, load, from, to, but)?;
    let (plan, _) = load.as_held()?;
    let now = fixed.hits(&outline(to.0, to.1, &plan));
    but.retain(|q| now.contains(q));
    Ok(())
}

/// How deep `load` is in the fixed box `f`, its carry's node at `node` (µm), in three dimensions: how far it would
/// have to move to be clear of it, the least, across any edge of the box or of the load on the plan, of how far the
/// load's own outline there (the corners of its bounds turned as it is held, about its middle over the node, which its
/// held outline bounds, [`outline_at`]) must go either way along it to clear the box, and up, how far the heights the
/// load spans as it is carried ([`Load::as_held`], the heights [`way`] reads) must go up or down to clear the box's,
/// less [`RESTS_ON`] (a load on a box's top is on it, not in it); 0 when they are apart or touch. A box that runs
/// through the load is as deep as the way out is far, not as the load is thick. The deepest of the boxes of `fixed`
/// with that outline (#5733).
pub fn depth_in(fixed: &Fixed, load: &Load, (p, q): (Vec3, Quat), f: &Quad) -> R<i64> {
    let (_, band) = load.as_held()?;
    let o = q.then(load.turn).map_err(pose_refusal)?;
    let h = load.half;
    let mut points = [[0; 2]; 8];
    for (k, c) in points.iter_mut().enumerate() {
        let s = |b: usize, v: i64| if k & b == 0 { v } else { -v };
        let v = o
            .rotate(Vec3::new(s(1, h.x), s(2, h.y), s(4, h.z)))
            .map_err(pose_refusal)?;
        *c = [p.x + v.x, p.z + v.z];
    }
    // Its outline's edges lie along its three sides as turned, seen from above; the box's along its own.
    let mut axes = Vec::with_capacity(7);
    for v in [
        Vec3::new(h.x, 0, 0),
        Vec3::new(0, h.y, 0),
        Vec3::new(0, 0, h.z),
    ] {
        let d = o.rotate(v).map_err(pose_refusal)?;
        axes.push([-i128::from(d.z), i128::from(d.x)]);
    }
    for i in 0..4 {
        let (a, b) = (f[i], f[(i + 1) % 4]);
        axes.push([i128::from(a[1] - b[1]), i128::from(b[0] - a[0])]);
    }
    let mut deepest = 0;
    for k in fixed.near(bounds(f)) {
        let [lo, hi] = fixed.heights[k];
        if fixed.quads[k] != *f || lo >= band[1] || hi <= band[0] {
            continue;
        }
        // Up: how far the load must go up or down to clear the box, but what a load resting on its top (or a box on the
        // load's) has; a box with no heights given spans all of them.
        let up = band[1].saturating_sub(lo).min(hi.saturating_sub(band[0])) - RESTS_ON;
        let mut least = i128::from(up.max(0));
        for a in &axes {
            let l = (a[0] * a[0] + a[1] * a[1]).isqrt();
            if l == 0 {
                continue;
            }
            let shadow = |s: &[Xz]| {
                s.iter().fold((i128::MAX, i128::MIN), |(lo, hi), v| {
                    let d = a[0] * i128::from(v[0]) + a[1] * i128::from(v[1]);
                    (lo.min(d), hi.max(d))
                })
            };
            let ((a0, a1), (b0, b1)) = (shadow(&points), shadow(f));
            least = least.min((a1 - b0).min(b1 - a0).max(0) / l);
        }
        deepest = deepest.max(i64::try_from(least).unwrap_or(i64::MAX));
    }
    Ok(deepest)
}

/// How much deeper than it began a taken load may go into a box it began in, µm: none. A take keeps its part where it
/// rested (it goes straight up and its carriers reach) and holds it there off them (#6152, [`Carry::held`]), so it
/// moves only by its carriers' common motion. Measured from the depth the carry began at, never step by step.
pub const DRIFT_SLACK: i64 = 0;

/// How much deeper than it began a load its carriers hold at their middle may go (a lift's, an unseat's: no
/// [`Carry::held`]), µm: it follows their middle, so their drift of a few millimetres moves it (#5733).
pub const CENTRED_SLACK: i64 = 5_000;

/// Whether `load`, its carry's node going from `was` to `now` as it is written (a lift's track included: where the
/// load is on the plan, not where its carriers have it; up, the heights it spans as it is carried), never goes deeper
/// into a box it began in (#5733): `began`, each box with how deep the load was in it when the carry began
/// ([`depth_in`]), at every [`SWEEP_STEP`] of the way no deeper than that and `slack` ([`Carry::slack`]). It may leave
/// the box or slide along it. Else `carry-load-blocked`, naming where. Returns how deep it is in each at `now`.
pub fn no_deeper(
    fixed: &Fixed,
    load: &Load,
    was: (Vec3, Quat),
    now: (Vec3, Quat),
    began: &[(Quad, i64)],
    slack: i64,
) -> R<Vec<i64>> {
    let mut most: Vec<i64> = began.iter().map(|b| b.1).collect();
    if began.is_empty() {
        return Ok(most);
    }
    let d = |a: i64, b: i64| i128::from(a - b).pow(2);
    let far = (d(was.0.x, now.0.x) + d(was.0.y, now.0.y) + d(was.0.z, now.0.z)).isqrt();
    let swing = if was.1 == now.1 {
        0
    } else {
        i128::from(load.half_length) * 2
    };
    let n = i64::try_from((far + swing) / i128::from(SWEEP_STEP) + 1).unwrap_or(i64::MAX);
    for k in 1..=n {
        let at = between(was, now, (0, n), k)?;
        for ((f, first), most) in began.iter().zip(most.iter_mut()) {
            let deep = depth_in(fixed, load, at, f)?;
            if deep > first.saturating_add(slack) {
                return refuse(
                    "carry-load-blocked",
                    format!(
                        "at ({}, {}) mm the load would go {deep} µm into the box at ({}, {}) mm it began in, deeper \
                         than its {first} µm and {slack} µm",
                        at.0.x / 1000,
                        at.0.z / 1000,
                        f[0][0] / 1000,
                        f[0][1] / 1000,
                    ),
                );
            }
            *most = deep;
        }
    }
    Ok(most)
}

/// How far above its carriers' floor `load` comes to rest when set down under its carry's node at `at` (its position
/// and turn on its ground, µm), turned as it is held (0.135 C7): on the top of the highest fixed box under the
/// material resting there ([`resting_outline`], #8569: never the wider rectangle along its carriers' line, whose
/// corners hold no material when the load lies across that line) that lies below it as it is carried (one it was
/// carried over) and is not one of `own` (the load's own boxes, when it is not carried but seated), else on the floor.
pub fn rest_top(fixed: &Fixed, load: &Load, at: (Vec3, Quat), own: &[Quad]) -> R<i64> {
    let (_, band) = load.as_held()?;
    let q = resting_outline(load, at)?;
    let mut top = 0;
    for k in fixed.near(bounds(&q)) {
        let [lo, hi] = fixed.heights[k];
        let f = &fixed.quads[k];
        if hi > top && hi <= band[0] && lo < hi && !own.contains(f) && overlap(&q, f) {
            top = hi;
        }
    }
    Ok(top)
}

/// The yaw that turns +x toward `d` (x and z), to the nearest millidegree: whole-number search on T4's integer
/// rotation, so no float and no platform trigonometry.
pub fn yaw_toward(d: Xz) -> R<Quat> {
    let r = |mdeg: i64| -> R<(Quat, i128, i128)> {
        let q = Quat::from_yaw_mdeg(mdeg).map_err(pose_refusal)?;
        let v = q.rotate(Vec3::new(1 << 20, 0, 0)).map_err(pose_refusal)?;
        let dot = i128::from(v.x) * i128::from(d[0]) + i128::from(v.z) * i128::from(d[1]);
        let cross = i128::from(v.x) * i128::from(d[1]) - i128::from(v.z) * i128::from(d[0]);
        Ok((q, dot, cross))
    };
    // The quarter nearest, then halving: within 90 degrees of it the cross product changes sign once.
    let mut best = (0, i128::MIN);
    for m in [0, 90_000, 180_000, 270_000] {
        let (_, dot, _) = r(m)?;
        if dot > best.1 {
            best = (m, dot);
        }
    }
    let (_, _, c0) = r(best.0)?;
    let (mut lo, mut hi) = (best.0, best.0);
    if c0 != 0 {
        // Which way the yaw grows the cross product, found by a small turn.
        let (_, _, c1) = r(best.0 + 1_000)?;
        let up = (c1 - c0).signum() == -c0.signum();
        if up {
            hi = best.0 + 90_000;
        } else {
            lo = best.0 - 90_000;
        }
        while hi - lo > 1 {
            let mid = (lo + hi) / 2;
            let (_, _, c) = r(mid)?;
            if c == 0 {
                lo = mid;
                break;
            }
            if (c.signum() == c0.signum()) == up {
                lo = mid;
            } else {
                hi = mid;
            }
        }
    }
    Ok(r(lo)?.0)
}

fn pose_refusal(e: replica::pose::PoseRefusal) -> Refusal {
    Refusal {
        name: "carry-pose",
        detail: format!("{e:?}"),
    }
}

/// The carry's writer: the activity's node, the board and the world's log they are written to (B4's part writer, so
/// each change is all or none and checked by T2 at commit).
pub struct Carry {
    pub activity: Id,
    pub board: Id,
    pub ground: Id,
    pub audience: Audience,
    pub log: Log,
    /// The carry's frame at each sample of the activity's node (at, where its carriers hold it at carrying height in the
    /// open ground's frame, µm, and its turn, [`Carry::node_at`]): the board's track. While the node is on a lift's or a
    /// set-down's track ([`Carry::hoist`]) the sample written is the hoist's, and this is still where its carriers have
    /// the frame.
    pub track: Vec<(Micros, Vec3, Quat)>,
    /// How far apart its carriers stood at the lift, µm on the plan (0.135 C3).
    pub span: i64,
    /// What it carries, as its kind's entry states it (B9's board when it has none): how it is held and set down
    /// (0.135 C4).
    pub load: Load,
    /// Its side carriers, beside it between the front and the back (0.135 C5): each body and where it stood at the
    /// lift, `[along, across]` in the carry's frame, µm ([`Carry::place_of`]). Each walks its own way; one that drifts
    /// more than [`STRETCH`] from its place breaks the carry off, as its ends do.
    pub sides: Vec<(Id, [i64; 2])>,
    /// The fixed outlines its load already met where the carry began (0.135 C7: a part taken from beside the parts of
    /// its bay), read at its first step and kept only while it still meets them ([`step_way`]): the way is checked
    /// against every other. None before its first step.
    pub began_in: Option<Vec<Quad>>,
    /// How deep the load itself was in each of [`Carry::began_in`]'s boxes when the carry began, in its order, µm
    /// ([`depth_in`], #5733): it may leave one or slide along it, never go deeper than that and its slack
    /// ([`Carry::slack`], [`no_deeper`]).
    pub began_deep: Vec<i64>,
    /// Where a step of its was last refused, and how far above its carriers' floor its load comes to rest there, µm
    /// (0.135 C7: a carry stopped over a low box sets its load on top of it, [`rest_top`]): the point on that floor
    /// under its node and the node's turn, on its ground. It says nothing of any other place (#8741).
    pub stopped: Option<((Vec3, Quat), i64)>,
    /// The way its carriers walk it when the lift found one that turns it (0.135 R2, [`turn::turn_way`]): where they
    /// stand at each pose, `(front, back)` on the open ground's plan, µm, said to its audience at the lift
    /// (`souls:carry-way`). Empty for a straight way.
    pub way: Vec<turn::Ends>,
    /// The lift's or the set-down's track the node is on, if any (#5067).
    pub hoist: Option<Hoist>,
    /// Whether a lift's track broken off goes back to where the load lay ([`Hoist::rest`]). Not for a part taken out
    /// of a slot or a stand ([`Carry::take_up`]): it was unjoined as it was taken, so set back there it would hang;
    /// it goes straight down from where it is, to rest on the ground.
    pub back: bool,
    /// Where the node is held off its carriers' pose (#6152): its position from their middle at its carrying height
    /// and its turn from their line's, both in their frame, µm. Set at a take, where its part rested (it goes straight
    /// up from there and its carriers reach), and kept through every step and the set-down, so carriers that drift move
    /// it only by their common motion and it is never re-centred on them ([`Carry::node_at`]). None: the node between
    /// them (a lift's, an unseat's).
    pub held: Option<(Vec3, Quat)>,
    /// Whether it was lifted by its side holds, across the line between its carriers ([`Carry::lift_as`] with `kept`,
    /// #8446): chosen at the lift and kept, never read off the angle it is held at ([`Carry::held_across`]).
    pub across: bool,
    /// How far aside of straight down its next break-off sets the load down, on the plan, µm (#7270: a carrier gone
    /// from the world, its load set down on the nearest clear ground, [`Carry::clear_aside`]). Taken by that
    /// break-off's track: the node goes down and across to it together.
    pub aside: Option<Xz>,
    /// A step its carriers have taken with it whose sample is not written yet (#6300, [`Carry::stage`]).
    pub staged: Option<Staged>,
}

/// A carry's step checked and taken with its carriers' own, before its sample is written (#6300): the controller may
/// tick more than once before the world writes, and each of its ticks moves the crew and the load together or not at
/// all. Where its carriers have the frame, the node's sample there (a lift's is its track's), and the lift's track it
/// was on before the first such step, for the one that ends it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Staged {
    pub node: (Vec3, Quat),
    pub sample: (Vec3, Quat),
    pub lift: Option<Hoist>,
}

/// How far the carriers may drift from their span at the lift before the carry breaks off, µm (0.135 C3): a partner
/// who stops (or whose connection is gone) while the other walks on.
pub const STRETCH: i64 = 1_000_000;

fn sample(node: Id, at: Micros, frame: Id, position: Vec3, orientation: Quat) -> Change {
    Change::Motion(HandOff {
        node,
        at,
        from: Owner::Mover,
        to: Owner::Mover,
        pose: Pose {
            frame: Frame {
                node: frame,
                slot: None,
            },
            position,
            orientation,
            support: Support::Surface {
                surface: frame,
                height: 0,
            },
        },
        linear: Vec3::ZERO,
        angular: Vec3::ZERO,
    })
}

impl Carry {
    pub fn new(
        activity: Id,
        board: Id,
        ground: Id,
        audience: Audience,
        header: Header,
        rules: replica::tree::Rules,
    ) -> Carry {
        Carry {
            activity,
            board,
            ground,
            audience,
            log: Log::new(header, rules, 0),
            track: Vec::new(),
            span: 0,
            load: Load::board(),
            sides: Vec::new(),
            began_in: None,
            began_deep: Vec::new(),
            stopped: None,
            way: Vec::new(),
            hoist: None,
            back: true,
            held: None,
            across: false,
            staged: None,
            aside: None,
        }
    }

    /// A copy of the carry with an empty log of its own, at its log's next sequence: a set-down planned on it, on a copy
    /// of the tree, writes nothing of the carry's (#7353: its landing judged before the load goes down).
    pub fn planning_copy(&self) -> Carry {
        Carry {
            activity: self.activity,
            board: self.board,
            ground: self.ground,
            audience: self.audience,
            log: Log::new(
                self.log.header.clone(),
                self.log.rules.clone(),
                self.log.next,
            ),
            track: self.track.clone(),
            span: self.span,
            load: self.load,
            sides: self.sides.clone(),
            began_in: self.began_in.clone(),
            began_deep: self.began_deep.clone(),
            stopped: self.stopped,
            way: self.way.clone(),
            hoist: self.hoist,
            back: self.back,
            held: self.held,
            across: self.across,
            aside: self.aside,
            staged: self.staged,
        }
    }

    /// The lowest corner of the held load with the node at `(p, q)`, y µm (#5067): its middle is [`Load::above`] the
    /// node's origin.
    pub fn low(&self, (p, q): (Vec3, Quat)) -> R<i64> {
        let o = q.then(self.load.turn).map_err(pose_refusal)?;
        let h = self.load.half;
        let mut e = 0;
        for k in 0..8 {
            let s = |b: i64, v: i64| if k & b == 0 { v } else { -v };
            let c = o
                .rotate(Vec3::new(s(1, h.x), s(2, h.y), s(4, h.z)))
                .map_err(pose_refusal)?;
            e = e.max(-c.y);
        }
        Ok(p.y + self.load.above - e)
    }

    /// The node's pose `(p, q)` raised, if need be, so the held load's lowest corner is no lower than `floor` (#5067).
    pub fn floored(&self, floor: i64, (p, q): (Vec3, Quat)) -> R<(Vec3, Quat)> {
        let low = self.low((p, q))?;
        Ok((Vec3::new(p.x, p.y + (floor - low).max(0), p.z), q))
    }

    /// Whether the node is on a lift's track (#5067).
    pub fn lifting(&self) -> bool {
        self.hoist.is_some_and(|h| h.phase == Phase::Lift)
    }

    /// Whether the node is on a set-down's track, the crew's or a release's (#5067): the load goes down to rest and
    /// leaves the crew's slot at its end ([`Carry::lower`]).
    pub fn lowering(&self) -> bool {
        self.hoist.is_some_and(|h| h.phase != Phase::Lift)
    }

    /// Where a carrier at `at` stands in the frame of a carry between `front` and `back` (0.135 C5): `[along,
    /// across]` from the frame's middle, µm, along its +x (from the back toward the front) and across its +z.
    pub fn place_of(front: Vec3, back: Vec3, at: Vec3) -> [i64; 2] {
        let d = [front.x - back.x, front.z - back.z];
        let l = i128::from(len(d).max(1));
        let p = [
            i128::from(at.x - (front.x + back.x) / 2),
            i128::from(at.z - (front.z + back.z) / 2),
        ];
        let (dx, dz) = (i128::from(d[0]), i128::from(d[1]));
        [
            ((p[0] * dx + p[1] * dz) / l) as i64,
            ((p[1] * dx - p[0] * dz) / l) as i64,
        ]
    }

    /// The first side carrier, of those standing at `at` (each body's place on the open ground, µm), that has drifted
    /// more than [`STRETCH`] from its place at the lift, with carriers at `front` and `back` (0.135 C5); a side with no
    /// place in `at` is not counted here.
    pub fn side_apart(&self, front: Vec3, back: Vec3, at: &BTreeMap<Id, Vec3>) -> Option<Id> {
        self.sides.iter().find_map(|(who, was)| {
            let now = Carry::place_of(front, back, *at.get(who)?);
            (len([now[0] - was[0], now[1] - was[1]]) > STRETCH).then_some(*who)
        })
    }

    /// Whether carriers at `front` and `back` have drifted more than [`STRETCH`] from their span at the lift: the
    /// carry has broken off (0.135 C3).
    pub fn stretched(&self, front: Vec3, back: Vec3) -> bool {
        let d = len([front.x - back.x, front.z - back.z]);
        (d - self.span).abs() > STRETCH
    }

    /// The carry broke off (0.135 C3) at `at`, the world's word `why`: its load is set down where the carry last had
    /// it, on a set-down's track (#5067, [`Phase::Release`]) from where the node is now, never dropped. Carried, it goes
    /// straight down to rest on `node` under its last sample (or under `here`, the frame's pose, when it has none: a
    /// carry found riding after a restart, `here`'s second its carriers' floor when known); on a lift's track, back along
    /// it to where it lay. Already on a set-down's track, it keeps to it. Returns the track's times when one begins.
    pub fn release(
        &mut self,
        tree: &Tree,
        at: Micros,
        node: Id,
        here: Option<((Vec3, Quat), Option<i64>)>,
        why: &'static str,
    ) -> R<Option<(Micros, Micros)>> {
        match self.hoist {
            Some(h) if h.phase != Phase::Lift => return Ok(None),
            Some(h) if !self.back => {
                // Straight down from where the node is on its track, to rest under it on its carriers' floor (the
                // track's end is between them at the carry's own height: #5067, 0.15 m for a load held standing).
                let Some((under, _)) = self.release_under(here) else {
                    return refuse("carry-set-down-nowhere", "no floor under the lift");
                };
                let floor = under.y;
                self.hoist = None;
                return self
                    .lower_from(
                        tree,
                        at,
                        node,
                        h.at,
                        h.at.0.y - floor,
                        (under, h.at.1),
                        Phase::Release(why),
                        None,
                    )
                    .map(Some);
            }
            Some(h) => {
                let (to, rest) = (h.from, h.rest);
                let t1 = at + hoist_time(h.at.0.y - to.0.y);
                self.hoist = Some(Hoist {
                    clock: LiftClock::default(),
                    phase: Phase::Release(why),
                    t0: at,
                    t1,
                    from: h.at,
                    to,
                    at: h.at,
                    rest,
                    by: None,
                    transfer: None,
                    floor: h.floor,
                });
                return Ok(Some((at, t1)));
            }
            None => {}
        }
        let (Some((under, _)), Some(from)) = (
            self.release_under(here),
            self.track
                .last()
                .map(|&(_, c, q)| (c, q))
                .or(here.map(|h| h.0)),
        ) else {
            return refuse("carry-set-down-nowhere", "no sample of the carry");
        };
        let height = from.0.y - under.y;
        self.lower_from(
            tree,
            at,
            node,
            from,
            height,
            (under, from.1),
            Phase::Release(why),
            None,
        )
        .map(Some)
    }

    /// Sets the board down at once where the carry last had it (its last sample, or `here`, the frame's pose, when it
    /// has none), at rest on `node`, under the transfer id `transfer`: one change of parent, no track. For a part a lone
    /// holder lays down beside its bay, or a retiring last holder's (0.135 A2), which no crew carries; a carry that
    /// breaks off goes down on a track ([`Carry::release`]).
    pub fn set_down_here(
        &mut self,
        tree: &mut Tree,
        at: Micros,
        node: Id,
        here: Option<(Vec3, Quat)>,
        transfer: Id,
    ) -> R<()> {
        let Some((c, q)) = self.track.last().map(|t| (t.1, t.2)).or(here) else {
            return refuse("carry-set-down-nowhere", "no sample of the carry");
        };
        let c = Vec3::new(c.x, c.y - self.load.carried, c.z);
        let c = Vec3::new(c.x, c.y + self.rests_on(tree, node, c, q)?, c.z);
        let (position, orientation) = self.load.resting(c, q)?;
        let entries = self.put_entries(tree, node, position, orientation, transfer)?;
        self.write(tree, at, entries)
    }

    /// Leaves the board where the carry holds it now (its last sample, or `here`), on `node` and out of the crew, under
    /// the transfer id `transfer` (#7270: a load whose carrier is gone, with no clear ground to set it down on): one
    /// change of parent, no track, nothing under it.
    pub fn leave_held(
        &mut self,
        tree: &mut Tree,
        at: Micros,
        node: Id,
        here: Option<(Vec3, Quat)>,
        transfer: Id,
    ) -> R<()> {
        let Some((c, q)) = self.track.last().map(|t| (t.1, t.2)).or(here) else {
            return refuse("carry-set-down-nowhere", "no sample of the carry");
        };
        // Where it would rest were what is under it this high: its middle `above` the node, `rest` over that.
        let c = Vec3::new(c.x, c.y + self.load.above - self.load.rest, c.z);
        let (position, orientation) = self.load.resting(c, q)?;
        let entries = self.put_entries(tree, node, position, orientation, transfer)?;
        self.write(tree, at, entries)
    }

    /// Starts a set-down's track (#5067) at `at` from the node's pose `from` (the open ground's frame), `height` above
    /// its carriers' floor: the node keeps its turn and goes straight down until the held load is where it rests on
    /// `node`, its middle over `rest`'s point on the floor turned `rest`'s turn (in `node`'s frame, [`Carry::rests_on`],
    /// [`Load::resting`]). Returns the track's times.
    #[allow(clippy::too_many_arguments)]
    fn lower_from(
        &mut self,
        tree: &Tree,
        at: Micros,
        node: Id,
        from: (Vec3, Quat),
        height: i64,
        rest: (Vec3, Quat),
        phase: Phase,
        by: Option<(Id, Id)>,
    ) -> R<(Micros, Micros)> {
        if tree.handle(node).is_none() {
            return refuse("carry-set-down-nowhere", replica::world_model::show(node));
        }
        // #7270: a break-off set down aside goes down and across to it together.
        let [dx, dz] = match phase {
            Phase::Release(_) => self.aside.take().unwrap_or([0, 0]),
            _ => [0, 0],
        };
        let (c, q) = rest;
        let c = Vec3::new(c.x + dx, c.y, c.z + dz);
        let up = self.rests_on(tree, node, c, q)?;
        let (position, orientation) = self.load.resting(Vec3::new(c.x, c.y + up, c.z), q)?;
        // The node comes down until the load's middle, `above` it, is `rest` over what it rests on.
        let drop = height + self.load.above - up - self.load.rest;
        let to = (
            Vec3::new(from.0.x + dx, from.0.y - drop, from.0.z + dz),
            from.1,
        );
        let across =
            i64::try_from((i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt()).unwrap_or(0);
        let t1 = at + hoist_time(drop + across);
        let floor = self.low(from)?.min(self.low(to)?);
        self.hoist = Some(Hoist {
            clock: LiftClock::default(),
            phase,
            t0: at,
            t1,
            from,
            to,
            at: from,
            rest: (node, position, orientation),
            by,
            transfer: None,
            floor,
        });
        Ok((at, t1))
    }

    /// One tick `at` of a set-down's track (#5067): the node's sample on it; at its end, the node's last sample and the
    /// load's change of parent to where it rests, under the transfer id `transfer` (asked only then: `transfer` is
    /// called once). Returns whether the track has ended, the load set down.
    pub fn lower(
        &mut self,
        tree: &mut Tree,
        at: Micros,
        transfer: impl FnOnce() -> R<Id>,
    ) -> R<bool> {
        let Some(h) = self
            .hoist
            .filter(|h| h.phase != Phase::Lift && (at > h.t0 || at >= h.t1))
        else {
            return Ok(false);
        };
        let (p, q) = self.floored(h.floor, across_then_down(h.from, h.to, (h.t0, h.t1), at)?)?;
        let mut entries = vec![(
            self.activity,
            self.audience,
            EffectBody::Changes(vec![ChangeRec {
                change: sample(self.activity, at, self.ground, p, q),
                rest: Rest::new(),
            }]),
        )];
        let done = at >= h.t1;
        if done {
            let (node, position, orientation) = h.rest;
            let t = match h.transfer {
                Some(t) => t,
                None => transfer()?,
            };
            entries.extend(self.put_entries(tree, node, position, orientation, t)?);
        }
        self.write(tree, at, entries)?;
        if let Some(k) = self.hoist.as_mut() {
            k.at = (p, q);
        }
        if done {
            self.hoist = None;
        }
        Ok(done)
    }

    fn write(&mut self, tree: &mut Tree, at: Micros, entries: Vec<Entry>) -> R<()> {
        self.log.next = tree.next();
        self.log.write(tree, at, entries)
    }

    /// The frame's pose for carriers at `front` and `back` (µm, the open ground's frame), at [`HEIGHT`].
    pub fn pose(front: Vec3, back: Vec3) -> R<(Vec3, Quat)> {
        Carry::pose_at(front, back, HEIGHT)
    }

    /// The frame's pose for carriers at `front` and `back` (µm, the open ground's frame), `height` above their feet
    /// (#5067: a carry's own, [`Load::carried`]).
    pub fn pose_at(front: Vec3, back: Vec3, height: i64) -> R<(Vec3, Quat)> {
        let c = Vec3::new(
            (front.x + back.x) / 2,
            (front.y + back.y) / 2 + height,
            (front.z + back.z) / 2,
        );
        Ok((c, yaw_toward([front.x - back.x, front.z - back.z])?))
    }

    /// The node's pose with its carriers at `front` and `back` (µm, the open ground's frame, #6152): their pose at its
    /// carrying height ([`Carry::pose_at`]) and the offset it is held at ([`Carry::held`]).
    pub fn node_at(&self, front: Vec3, back: Vec3) -> R<(Vec3, Quat)> {
        self.held_off(Carry::pose_at(front, back, self.load.carried)?)
    }

    /// A carrier's place `p` from its carriers' middle (`[along, across]` in their frame, µm: the front half the span
    /// ahead, the back half behind, a side where it stood) in the frame of the node they hold off that middle
    /// ([`Carry::held`], #7579): where it stood from the part at the take, so a put keeps it there, whichever class it
    /// is. On the plan: its height left at 0.
    pub fn place_from_node(&self, p: [i64; 2]) -> R<Vec3> {
        let Some((d, t)) = self.held else {
            return Ok(Vec3::new(p[0], 0, p[1]));
        };
        let o = inverse(t)?
            .rotate(Vec3::new(p[0] - d.x, 0, p[1] - d.z))
            .map_err(pose_refusal)?;
        Ok(Vec3::new(o.x, 0, o.z))
    }

    /// Carriers' pose `(c, q)` with the node's offset ([`Carry::held`]) on it.
    fn held_off(&self, (c, q): (Vec3, Quat)) -> R<(Vec3, Quat)> {
        let Some((d, t)) = self.held else {
            return Ok((c, q));
        };
        let v = q.rotate(d).map_err(pose_refusal)?;
        let o = q.then(t).map_err(pose_refusal)?;
        Ok((Vec3::new(c.x + v.x, c.y + v.y, c.z + v.z), o))
    }

    /// Holds the node at `node` off its carriers' pose `carriers` from now on (#6152, [`Carry::held`]).
    fn hold_at(&mut self, carriers: (Vec3, Quat), node: (Vec3, Quat)) -> R<()> {
        let back = inverse(carriers.1)?;
        let (c, p) = (carriers.0, node.0);
        let d = back
            .rotate(Vec3::new(p.x - c.x, p.y - c.y, p.z - c.z))
            .map_err(pose_refusal)?;
        self.held = Some((d, back.then(node.1).map_err(pose_refusal)?));
        Ok(())
    }

    /// Where a take takes its node from `from`, where its part rests (turned as its carriers' line is, the part in its
    /// slot turned as it lies), with its carriers' pose `to` at its carrying height (#6152): straight up, its place on
    /// the plan and its turn kept, at their height.
    pub fn straight_up(from: (Vec3, Quat), to: (Vec3, Quat)) -> (Vec3, Quat) {
        (Vec3::new(from.0.x, to.0.y, from.0.z), from.1)
    }

    /// How much deeper than it began its load may go into a box it began in, µm ([`no_deeper`]): [`DRIFT_SLACK`] for
    /// one it holds where it was taken ([`Carry::held`]), [`CENTRED_SLACK`] for one it holds at its carriers' middle.
    pub fn slack(&self) -> i64 {
        match self.held {
            Some(_) => DRIFT_SLACK,
            None => CENTRED_SLACK,
        }
    }

    /// The ends of its held outline with its node at `(c, q)` on the plan, µm: its span apart along the node's turn,
    /// about the node, as [`outline`] and [`way`] read a carry's ends.
    fn ends_at(&self, (c, q): (Vec3, Quat)) -> R<(Xz, Xz)> {
        let d = q.rotate(Vec3::new(1 << 20, 0, 0)).map_err(pose_refusal)?;
        let h = scale([d.x, d.z], self.span / 2, len([d.x, d.z]));
        Ok(([c.x + h[0], c.z + h[1]], [c.x - h[0], c.z - h[1]]))
    }

    /// The ends of its held outline ([`Carry::ends`]) with its carriers standing at `front` and `back` on the plan
    /// (µm, #6152): about the node they hold off their middle, not about their middle.
    pub fn held_ends(&self, (front, back): (Xz, Xz)) -> R<(Xz, Xz)> {
        let v = |p: Xz| Vec3::new(p[0], 0, p[1]);
        self.ends_at(self.held_off(Carry::pose_at(v(front), v(back), 0)?)?)
    }

    /// Lifts the board (#5067: a lift's track, not a jump): the board's change of parent to the frame's slot, under
    /// the transfer id `transfer`, with the frame's first sample where the held board is exactly where it lies at `lay`
    /// (its position and turn on the open ground, [`Load::lying`]), in one part. From there the node is on a lift's
    /// track ([`Hoist`], [`Carry::step`]) up into its carriers' hands, between them at carrying height, for
    /// [`hoist_time`] of the rise. Returns the track's times.
    pub fn lift(
        &mut self,
        tree: &mut Tree,
        at: Micros,
        front: Vec3,
        back: Vec3,
        lay: (Vec3, Quat),
        transfer: Id,
    ) -> R<(Micros, Micros)> {
        self.lift_as(tree, at, front, back, lay, transfer, false)
    }

    /// Whether it was lifted by its side holds ([`Carry::lift_as`] with `kept`), whatever the angle between it and its
    /// carriers' line. A take's node is not, however far off that line its part lay.
    pub fn held_across(&self) -> bool {
        self.across
    }

    /// [`Carry::lift`] with the choice of where the node goes stated (#8446): `kept` false brings it to its carriers'
    /// middle, turned to their line, as [`Carry::lift`] does. `kept` true is for a load whose carriers stand beside
    /// it, across it from each other (two opposed side holds, [`Load::side_holds`]): the node keeps the load's own
    /// place on the plan and its own turn, goes straight up to carrying height ([`Carry::straight_up`]) and is held
    /// there off its carriers from then on ([`Carry::held`], as a take's is), so every step, the set-down and a
    /// break-off read the load's own outline at the node's turn. The caller decides which, in one place.
    #[allow(clippy::too_many_arguments)]
    pub fn lift_as(
        &mut self,
        tree: &mut Tree,
        at: Micros,
        front: Vec3,
        back: Vec3,
        lay: (Vec3, Quat),
        transfer: Id,
        kept: bool,
    ) -> R<(Micros, Micros)> {
        // #6152: a lift still takes its load into its carriers' middle (a take goes straight up, `Carry::take_up`): a
        // loose load held off a crew's middle left a passer-by's walk round it stuck in `carry_served`'s passer test.
        let hands = Carry::pose_at(front, back, self.load.carried)?;
        let (position, orientation) = self.load.held()?;
        let from = self.load.lying(lay)?;
        // #8446: by its side holds it goes straight up from where it lies, held there off its carriers.
        let (c, q) = match kept {
            true => Carry::straight_up(from, hands),
            false => hands,
        };
        let leave = TransferRec::Leave {
            transfer,
            node: self.board,
            lineage: self.log.header.lineage,
            zone: self.log.header.zone,
            pose: Pose {
                frame: Frame {
                    node: self.activity,
                    slot: Some(SLOT),
                },
                position,
                orientation,
                support: Support::Slot,
            },
        };
        let mut entries = vec![(
            self.activity,
            self.audience,
            EffectBody::Changes(vec![ChangeRec {
                change: sample(self.activity, at, self.ground, from.0, from.1),
                rest: Rest::new(),
            }]),
        )];
        // #5453: a load lifted from rest records where it lay, once.
        if let Some(change) = origin_taken(tree, self.board) {
            entries.push((
                self.board,
                self.audience,
                EffectBody::Changes(vec![ChangeRec {
                    change,
                    rest: Rest::new(),
                }]),
            ));
        }
        entries.extend([
            (self.board, self.audience, EffectBody::Transfer(leave)),
            (
                self.activity,
                self.audience,
                EffectBody::Transfer(TransferRec::Arrive {
                    transfer,
                    carried: Vec::new(),
                }),
            ),
        ]);
        self.write(tree, at, entries)?;
        // Held only once the lift is written, so a refused one leaves no offset behind.
        if kept {
            self.hold_at(hands, (c, q))?;
        }
        self.across = kept;
        self.track.push((at, c, q));
        self.span = len([front.x - back.x, front.z - back.z]);
        let t1 = at + hoist_time(c.y - from.0.y);
        let floor = self.low(from)?.min(self.low((c, q))?);
        self.hoist = Some(Hoist {
            clock: LiftClock::default(),
            phase: Phase::Lift,
            t0: at,
            t1,
            from,
            to: (c, q),
            at: from,
            rest: (self.ground, lay.0, lay.1),
            by: None,
            transfer: None,
            floor,
        });
        Ok((at, t1))
    }

    /// A take's track (#5067): the crew's node, set where its part was as it was taken (`from`: the part in its slot is
    /// exactly where it was, so its change of parent moved nothing), goes into its carriers' hands, their pose at its
    /// carrying height `to`, as a lift's does ([`Hoist`], [`Carry::step`]): one motion sample a tick, never in one
    /// step. It goes straight up from where it rests, however far that is from their middle: they reach, and it is held
    /// there off them from now on (#6152, [`Carry::held`]); but when `centred` (an unseat: a part taken out of a bay's
    /// slot comes out of it, the way a set-in goes back; or a take whose carriers do not all reach it straight up), it
    /// comes to their middle and is held there, as a lift's load is. The world chooses once, at the take. `span`: between its carriers at the take. `rest`: the ground the part was on and its place there,
    /// where a take broken off sets it back when it rested on that ground ([`Carry::back`]); one taken out of a slot or
    /// a stand goes straight down instead. It takes [`hoist_time`] of how far it goes. Returns the track's times.
    pub fn take_up(
        &mut self,
        at: Micros,
        from: (Vec3, Quat),
        to: (Vec3, Quat),
        span: i64,
        rest: (Id, Vec3, Quat),
        centred: bool,
    ) -> R<(Micros, Micros)> {
        // #6152: straight up from where it rests, its carriers reaching; held there off them from now on (a centred
        // take at their middle). Held only once the take is sure, so a refused one leaves no offset behind.
        let hands = to;
        let to = match centred {
            true => to,
            false => Carry::straight_up(from, to),
        };
        let d = |a: i64, b: i64| i128::from(a - b).pow(2);
        let far = (d(to.0.x, from.0.x) + d(to.0.y, from.0.y) + d(to.0.z, from.0.z)).isqrt();
        let t1 = at + hoist_time(i64::try_from(far).unwrap_or(i64::MAX));
        let floor = self.low(from)?.min(self.low(to)?);
        self.held = None;
        self.across = false;
        if !centred {
            self.hold_at(hands, to)?;
        }
        self.track.push((at, to.0, to.1));
        self.span = span;
        self.hoist = Some(Hoist {
            clock: LiftClock::default(),
            phase: Phase::Lift,
            t0: at,
            t1,
            from,
            to,
            at: from,
            rest,
            by: None,
            transfer: None,
            floor,
        });
        Ok((at, t1))
    }

    /// One sample of the carry's node at `p` turned `q` on its ground (#5067: a raise's track, [`raise`]), written as a
    /// step's is. Its track's last sample is this one.
    pub fn turn_to(&mut self, tree: &mut Tree, at: Micros, p: Vec3, q: Quat) -> R<()> {
        let e = (
            self.activity,
            self.audience,
            EffectBody::Changes(vec![ChangeRec {
                change: sample(self.activity, at, self.ground, p, q),
                rest: Rest::new(),
            }]),
        );
        self.write(tree, at, vec![e])?;
        match self.track.last_mut() {
            Some(last) => *last = (at, p, q),
            None => self.track.push((at, p, q)),
        }
        Ok(())
    }

    /// Puts the board at rest on `node` at `position` turned `orientation` (in its frame) at once, under the transfer id
    /// `transfer` (#5067: a part a lowering has laid down, already there): one change of parent, nothing moves.
    pub fn rest_at(
        &mut self,
        tree: &mut Tree,
        at: Micros,
        node: Id,
        position: Vec3,
        orientation: Quat,
        transfer: Id,
    ) -> R<()> {
        let entries = self.put_entries(tree, node, position, orientation, transfer)?;
        self.write(tree, at, entries)
    }

    /// The ends of its held outline at its last sample, `(front, back)` on the open ground's plan, µm: its span apart
    /// along the sample's turn, about the node (#6152: where its carriers stood, but for the offset it is held at,
    /// [`Carry::held_ends`]). None before its first.
    pub fn ends(&self) -> R<Option<(Xz, Xz)>> {
        let Some((c, q)) = self.last() else {
            return Ok(None);
        };
        self.ends_at((c, q)).map(Some)
    }

    /// Where its carriers last had the frame: its staged step's ([`Carry::stage`]), else its last sample's.
    fn last(&self) -> Option<(Vec3, Quat)> {
        self.staged
            .map(|s| s.node)
            .or_else(|| self.track.last().map(|t| (t.1, t.2)))
    }

    /// One tick of the carry: the frame's sample where its carriers at `front` and `back` hold it (µm, the open
    /// ground's frame, [`Carry::node_at`]). The way from its
    /// last sample is checked first against `fixed`, the fixed geometry of its ground (0.135 C7, [`way`]): a step
    /// that would take the load into it is refused `carry-load-blocked` and nothing is written, so the load stays at
    /// its last sample. On a lift's track (#5067) the sample written is the lift's toward that frame, no corner of the
    /// load below the track's floor ([`Hoist::floor`]); the way is checked all the same. The check and the write are
    /// [`Carry::stage`] and [`Carry::write_staged`], apart where its carriers' own steps wait on the check (#6300). A
    /// write refused leaves the carry as when they were one: its track and lift's track as before the step, and what
    /// it began in as the check left it (read at its first step, kept from there; [`Carry::began_in`]).
    pub fn step(
        &mut self,
        tree: &mut Tree,
        at: Micros,
        front: Vec3,
        back: Vec3,
        fixed: &Fixed,
    ) -> R<()> {
        let was = (self.began_in.clone(), self.began_deep.clone(), self.hoist);
        let began = self.stage_from(at, front, back, fixed)?;
        let written = self.write_staged(tree, at);
        if written.is_err() {
            self.track.pop();
            self.hoist = was.2;
            (self.began_in, self.began_deep) = match began {
                Some((boxes, deep)) => (Some(boxes), deep),
                None => (was.0, was.1),
            };
        }
        written
    }

    /// A body stopped this step. Record only the time since the preceding decision,
    /// including any staged but unwritten step. Never change the load or its return path.
    pub fn hold_lift(&mut self, at: Micros) {
        if let Some(h) = self.hoist.as_mut().filter(|h| h.phase == Phase::Lift) {
            let last = h.clock.last.unwrap_or(h.t0);
            if at > last {
                h.clock.paused += at - last;
                h.clock.last = Some(at);
            }
            h.clock.waiting = true;
        }
    }

    /// One notice per uninterrupted wait, with the original start of the lift.
    pub fn lift_wait(&mut self) -> Option<Micros> {
        let h = self.hoist.as_mut()?;
        if !h.clock.waiting || h.clock.announced {
            return None;
        }
        h.clock.announced = true;
        Some(h.t0)
    }

    /// The actual load samples for a possible tick, including an offset grip and any lift under way.
    /// The live body check reads the same samples as staging, without changing the track or lift.
    pub fn step_samples(&self, at: Micros, node: (Vec3, Quat)) -> R<[(Vec3, Quat); 2]> {
        let lift = self.hoist.filter(|h| h.phase == Phase::Lift);
        let next = match lift {
            Some(h) => self.floored(
                h.floor,
                between(h.from, node, (h.t0, h.t1), at - h.clock.paused)?,
            )?,
            None => node,
        };
        let was = lift.map(|h| h.at).or_else(|| self.last()).unwrap_or(next);
        Ok([was, next])
    }

    /// The check of one step, and the step taken when it passes (#6300): with its carriers at `front` and `back` at
    /// `at`, the way from where they last had the frame (its staged step, else its last sample) against `fixed`,
    /// exactly as [`Carry::step`] says. Passed, the step is the carry's: what it began in and its lift's track are as
    /// after it, and its sample waits to be written ([`Carry::write_staged`], [`Carry::staged`]). Refused, nothing is
    /// taken, and it rests on what it was carried over when set down from there ([`Carry::stopped`]).
    pub fn stage(&mut self, at: Micros, front: Vec3, back: Vec3, fixed: &Fixed) -> R<()> {
        self.stage_from(at, front, back, fixed).map(|_| ())
    }

    /// [`Carry::stage`], and what it began in and how deep when this step is the first to read them (`None` when an
    /// earlier step did): a write refused after it keeps those, as [`Carry::step`] always has.
    fn stage_from(
        &mut self,
        at: Micros,
        front: Vec3,
        back: Vec3,
        fixed: &Fixed,
    ) -> R<Option<(Vec<Quad>, Vec<i64>)>> {
        if self.lowering() {
            return refuse("carry-setting-down", "the load is on its way down");
        }
        // #8766: its ground's boxes as they stand over its carriers' feet now (between them, when they stand on two
        // floors), whichever floor of its building they have walked to.
        let fixed = fixed.seen_from((front.y + back.y) / 2);
        let fixed = &*fixed;
        // #6152: the node held off its carriers as it was at the take, never re-centred on them.
        let (c, q) = self.node_at(front, back)?;
        let to = self.ends_at((c, q))?;
        // Where its carriers last had the node ([`Carry::ends`] reads its ends there), else where they have it now.
        let here = self.last().unwrap_or((c, q));
        let from = self.ends_at(here)?;
        let (plan, _) = self.load.as_held()?;
        // #5067: on a lift's track the node's sample is the lift's, toward where its carriers have the frame now.
        let lift = self.hoist.filter(|h| h.phase == Phase::Lift);
        let [was, (p, o)] = self.step_samples(at, (c, q))?;
        let mut first = None;
        if self.began_in.is_none() {
            let boxes = fixed.hits(&outline(from.0, from.1, &plan));
            let mut deep = Vec::with_capacity(boxes.len());
            for f in &boxes {
                deep.push(depth_in(fixed, &self.load, was, f)?);
            }
            first = Some((boxes.clone(), deep.clone()));
            (self.began_in, self.began_deep) = (Some(boxes), deep);
        }
        let boxes = self.began_in.clone().unwrap_or_default();
        let began: Vec<(Quad, i64)> = boxes
            .iter()
            .copied()
            .zip(self.began_deep.iter().copied())
            .collect();
        let mut but = boxes;
        let checked = step_way(fixed, &self.load, from, to, &mut but)
            .and_then(|()| no_deeper(fixed, &self.load, was, (p, o), &began, self.slack()));
        if let Err(r) = checked {
            // Set down where it stopped, it rests on what its material was carried over (0.135 C7, #8569).
            let up = rest_top(fixed, &self.load, here, &[])?;
            let (c, q) = here;
            let under = Vec3::new(c.x, c.y - self.load.carried, c.z);
            self.stopped = Some(((under, q), up));
            return Err(r);
        }
        // Each box it still meets keeps the depth it began at (its slack is from there, never from the last step).
        let (kept, deep): (Vec<Quad>, Vec<i64>) = began
            .iter()
            .filter(|(f, _)| but.contains(f))
            .copied()
            .unzip();
        (self.began_in, self.began_deep) = (Some(kept), deep);
        // The lift's track as it was before the first step not yet written: the write that ends it says so once.
        let begun = self.staged.map_or(lift, |s| s.lift);
        if let Some(h) = lift {
            self.hoist = (at - h.clock.paused < h.t1).then_some(Hoist {
                clock: LiftClock {
                    last: Some(at),
                    paused: h.clock.paused,
                    ..LiftClock::default()
                },
                to: (c, q),
                at: (p, o),
                ..h
            });
        }
        self.staged = Some(Staged {
            node: (c, q),
            sample: (p, o),
            lift: begun,
        });
        Ok(first)
    }

    /// Writes the sample of its staged step ([`Carry::stage`]) at `at`, the node where that step has it, and counts
    /// it in the board's track; nothing when no step waits. The step was taken with its carriers' own, so it is in
    /// the track whether or not its entry is written; a refused write is returned.
    pub fn write_staged(&mut self, tree: &mut Tree, at: Micros) -> R<()> {
        let Some(Staged {
            node: (c, q),
            sample: (p, o),
            ..
        }) = self.staged.take()
        else {
            return Ok(());
        };
        self.track.push((at, c, q));
        let e = (
            self.activity,
            self.audience,
            EffectBody::Changes(vec![ChangeRec {
                change: sample(self.activity, at, self.ground, p, o),
                rest: Rest::new(),
            }]),
        );
        self.write(tree, at, vec![e])
    }

    /// Sets the board down at rest on `node`, the node both carriers stand on, between them where they stand
    /// (`front` and `back` in that node's frame, µm), for `by`'s intent and Soul (#5067: a set-down's track, not a
    /// jump): the node goes straight down from its last sample until the held board is where it rests; at the track's
    /// end ([`Carry::lower`]) the board's change of parent, under the transfer id `transfer`. Refused `carry-lifting`
    /// while its lift's track runs and `carry-setting-down` while it is already on its way down. Returns the track's
    /// times.
    #[allow(clippy::too_many_arguments)]
    pub fn set_down(
        &mut self,
        tree: &Tree,
        at: Micros,
        node: Id,
        front: Vec3,
        back: Vec3,
        by: Option<(Id, Id)>,
        transfer: Id,
    ) -> R<(Micros, Micros)> {
        match self.hoist.map(|h| h.phase) {
            Some(Phase::Lift) => return refuse("carry-lifting", "the load is on its way up"),
            Some(_) => return refuse("carry-setting-down", "the load is on its way down"),
            None => {}
        }
        // #6152: to rest under the node held off its carriers (in `node`'s frame), not under their middle.
        let (c, q) = self.node_at(front, back)?;
        let from = self.track.last().map_or((c, q), |t| (t.1, t.2));
        let height = self.load.carried;
        let floor = Vec3::new(c.x, c.y - height, c.z);
        let times =
            self.lower_from(tree, at, node, from, height, (floor, q), Phase::SetDown, by)?;
        if let Some(h) = self.hoist.as_mut() {
            h.transfer = Some(transfer);
        }
        Ok(times)
    }

    /// The load's outline on the plan where a set-down by carriers at `front` and `back` (the open ground's frame, µm)
    /// rests it, as [`Carry::set_down`] does: its middle under the node held off its carriers, turned as it is held
    /// (#7129: what a set-down must find clear of every body that does not hold it). A load lying level has its own
    /// rectangle; one turned off level, the box on the plan round its corners.
    pub fn landing(&self, front: Vec3, back: Vec3) -> R<Quad> {
        self.outline(self.node_at(front, back)?)
    }

    /// The load's outline on the plan where breaking the carry off now would rest it, as [`Carry::release`] lowers it:
    /// straight down from its last sample, or from where its lift's track has the node (#7250: a leave that breaks a
    /// carry off must find it clear of every body that does not hold it, as an asked set-down must; #7259: every
    /// break-off). With no sample, from `here`, the node's pose as [`Carry::release`] is given it (a carry found riding
    /// after a restart). None when it keeps a track already (on its way down, or back along its lift to where it lay) or
    /// has no sample and no `here`.
    pub fn release_landing(&self, here: Option<(Vec3, Quat)>) -> R<Option<Quad>> {
        let from = match self.hoist {
            Some(h) if h.phase == Phase::Lift && !self.back => Some(h.at),
            Some(_) => None,
            None => self.track.last().map(|t| (t.1, t.2)).or(here),
        };
        from.map(|p| self.outline(p)).transpose()
    }

    /// Where breaking the carry off now would set its load down, before any step aside ([`Carry::release`]): the point
    /// on its carriers' floor under the node, and the node's turn. Under its last sample, at the carry's height above
    /// that floor; with none, under `here` (the frame's pose, its second the carriers' floor when known); on a lift's
    /// track, under where the node is, on the floor its last sample or its track's end has. None when it is on a
    /// set-down's track already, goes back along its lift, or has no sample and no `here`.
    fn release_under(&self, here: Option<((Vec3, Quat), Option<i64>)>) -> Option<(Vec3, Quat)> {
        match self.hoist {
            Some(h) if h.phase == Phase::Lift && !self.back => {
                let floor = match (self.track.last(), here) {
                    (Some(&(_, c, _)), _) => c.y - self.load.carried,
                    (None, Some((_, Some(f)))) => f,
                    _ => h.to.0.y - self.load.carried,
                };
                Some((Vec3::new(h.at.0.x, floor, h.at.0.z), h.at.1))
            }
            Some(_) => None,
            None => {
                let (from, height) = match (self.track.last(), here) {
                    (Some(&(_, c, q)), _) => ((c, q), self.load.carried),
                    (None, Some((p, floor))) => (p, floor.map_or(self.load.carried, |f| p.0.y - f)),
                    (None, None) => return None,
                };
                Some((Vec3::new(from.0.x, from.0.y - height, from.0.z), from.1))
            }
        }
    }

    /// The nearest place beside where breaking the carry off now would rest its load ([`Carry::release_landing`]) where
    /// it may rest (#7270; `rests`, given its outline there and the heights it spans resting there, judges the bodies
    /// about it, its carriers too, as its landing will for burying and contact), reached straight across at the height
    /// it is held, each 100 mm of the way meeting no body (`bodies`, those standing inside an outline) but those
    /// already under it and no fixed box of `fixed` at that height ([`Fixed::hit_but`], as a carry is judged, 0.135
    /// C7; a box lower than that is one it then comes down onto, as any release does): searched outward from there in
    /// rings 100 mm apart, sixteen ways round each, out to the load's own length, the offset on the plan, µm. None
    /// when no such place is that near, or the landing has no outline.
    ///
    /// Not judged here: whether its landing would cut a body off (`edit.would-cut-off`), which only the landing's own
    /// guard judges, off the clock (#7353): the caller asks it of each place in turn ([`Carry::clear_asides`]) before
    /// the load goes down, and the load is held meanwhile.
    pub fn clear_aside(
        &self,
        here: Option<((Vec3, Quat), Option<i64>)>,
        fixed: &Fixed,
        bodies: impl Fn(&Quad) -> BTreeSet<Id>,
        rests: impl Fn(&Quad, [i64; 2]) -> bool,
    ) -> R<Option<Xz>> {
        Ok(self
            .clear_asides(here, fixed, bodies, rests, 1)?
            .first()
            .copied())
    }

    /// The first `most` places beside of [`Carry::clear_aside`], nearest first (#7353: each judged in turn by its
    /// landing's own guard, off the clock, before the load goes down).
    pub fn clear_asides(
        &self,
        here: Option<((Vec3, Quat), Option<i64>)>,
        fixed: &Fixed,
        bodies: impl Fn(&Quad) -> BTreeSet<Id>,
        rests: impl Fn(&Quad, [i64; 2]) -> bool,
        most: usize,
    ) -> R<Vec<Xz>> {
        let (Some(landing), Some((under, turn))) = (
            self.release_landing(here.map(|h| h.0))?,
            self.release_under(here),
        ) else {
            return Ok(Vec::new());
        };
        // #8766: its ground's boxes as they stand over its carriers' floor, as its landing reads them.
        let fixed = fixed.seen_from(under.y);
        let fixed = &*fixed;
        // The heights it spans resting `d` aside, as [`Carry::lower_from`] sets it there: from its carriers' floor, or
        // the top of a low box of `fixed` under it ([`rest_top`]), up its upright side. As [`Carry::rests_on`] on its
        // ground: `fixed` is that ground's, and a held load is carried, never among its boxes, so none are its own.
        let resting = |d: Xz| -> R<[i64; 2]> {
            let c = Vec3::new(under.x + d[0], under.y, under.z + d[1]);
            let low = under.y + self.up_on(fixed, &[], c, turn)?;
            Ok([low, low + 2 * self.load.rest])
        };
        // Sixteen ways round, ppm of a unit step (cos, sin of k * 22.5 degrees).
        const ROUND: [[i64; 2]; 16] = [
            [1_000_000, 0],
            [923_880, 382_683],
            [707_107, 707_107],
            [382_683, 923_880],
            [0, 1_000_000],
            [-382_683, 923_880],
            [-707_107, 707_107],
            [-923_880, 382_683],
            [-1_000_000, 0],
            [-923_880, -382_683],
            [-707_107, -707_107],
            [-382_683, -923_880],
            [0, -1_000_000],
            [382_683, -923_880],
            [707_107, -707_107],
            [923_880, -382_683],
        ];
        const RING: i64 = 100_000;
        let far = 2 * self.load.half.x.max(self.load.half.z).max(self.load.half.y);
        let mut found = Vec::new();
        let shifted = |d: [i64; 2]| landing.map(|p| [p[0] + d[0], p[1] + d[1]]);
        let (_, band) = self.load.as_held()?;
        let first = bodies(&landing);
        let free = |q: &Quad| fixed.hit_but(q, band, &[]).is_none() && bodies(q).is_subset(&first);
        let mut r = RING;
        while r <= far {
            for [cx, sz] in ROUND {
                let d = [r * cx / 1_000_000, r * sz / 1_000_000];
                let way = (1..=r / RING).all(|k| {
                    let s = RING * k;
                    free(&shifted([s * cx / 1_000_000, s * sz / 1_000_000]))
                });
                if way && rests(&shifted(d), resting(d)?) {
                    found.push(d);
                    if found.len() >= most {
                        return Ok(found);
                    }
                }
            }
            r += RING;
        }
        Ok(found)
    }

    /// The outline on the plan of the load resting under its node held at `(c, q)` ([`Carry::landing`]).
    fn outline(&self, (c, q): (Vec3, Quat)) -> R<Quad> {
        let o = q.then(self.load.turn).map_err(pose_refusal)?;
        let h = self.load.half;
        let corner = |x: i64, y: i64, z: i64| -> R<Xz> {
            let v = o
                .rotate(Vec3::new(x * h.x, y * h.y, z * h.z))
                .map_err(pose_refusal)?;
            Ok([c.x + v.x, c.z + v.z])
        };
        let [_, ox, _, oz] = o.parts();
        if ox == 0 && oz == 0 {
            return Ok([
                corner(1, 0, 1)?,
                corner(1, 0, -1)?,
                corner(-1, 0, -1)?,
                corner(-1, 0, 1)?,
            ]);
        }
        let mut b = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
        for k in 0..8 {
            let s = |bit: i64| if k & bit == 0 { 1 } else { -1 };
            let p = corner(s(1), s(2), s(4))?;
            b = [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ];
        }
        Ok([[b[0], b[1]], [b[2], b[1]], [b[2], b[3]], [b[0], b[3]]])
    }

    /// How far above the floor at `c` its load comes to rest, set down there turned `q` on `node` (0.135 C7, every
    /// set-down: the crew's, and a carry broken off as its partner leaves, its carriers drift apart, the world
    /// restarts or a step is blocked): on the top of a low box under it ([`rest_top`], the fixed geometry of `node`
    /// read now, whichever its carriers walked to, #8741), else on the floor. When that geometry cannot be read, what
    /// the step refused at this very place found ([`Carry::stopped`]); refused elsewhere or never, nothing is known but
    /// the floor its carriers stand on.
    pub fn rests_on(&self, tree: &Tree, node: Id, c: Vec3, q: Quat) -> R<i64> {
        let Ok(fixed) = Fixed::of(tree, node) else {
            let here = self
                .stopped
                .filter(|(at, _)| node == self.ground && *at == (c, q));
            return Ok(here.map_or(0, |(_, up)| up));
        };
        // A part laid down from its bay's slot is fixed geometry itself until it is moved: its own boxes do not count.
        let own: Vec<Quad> = match (tree.handle(self.board), tree.handle(node)) {
            (Some(b), Some(g)) => crate::ground::scene::solids_under(tree, b, g)
                .map(|v| v.into_iter().map(|s| s.ring).collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        self.up_on(&fixed.seen_from(c.y), &own, c, q)
    }

    /// How far above the floor at `c` its load comes to rest turned `q` among `fixed`'s boxes but `own`
    /// ([`Carry::rests_on`]): on the top of a low box under it ([`rest_top`]), else on the floor.
    fn up_on(&self, fixed: &Fixed, own: &[Quad], c: Vec3, q: Quat) -> R<i64> {
        rest_top(fixed, &self.load, (c, q), own)
    }

    /// The board's leave and its arrival at rest on `node`, at `position` turned `orientation` in its frame, under
    /// `transfer`.
    fn put_entries(
        &self,
        tree: &Tree,
        node: Id,
        position: Vec3,
        orientation: Quat,
        transfer: Id,
    ) -> R<Vec<Entry>> {
        if tree.handle(node).is_none() {
            return refuse("carry-set-down-nowhere", replica::world_model::show(node));
        }
        let leave = TransferRec::Leave {
            transfer,
            node: self.board,
            lineage: self.log.header.lineage,
            zone: self.log.header.zone,
            pose: Pose {
                frame: Frame { node, slot: None },
                position,
                orientation,
                support: Support::Surface {
                    surface: node,
                    height: 0,
                },
            },
        };
        let mut out = Vec::new();
        // #5453: a load laid back where it came from is plain stock again.
        let laid = Frame { node, slot: None };
        if let Some(change) = origin_laid(tree, self.board, laid, position, orientation) {
            out.push((
                self.board,
                self.audience,
                EffectBody::Changes(vec![ChangeRec {
                    change,
                    rest: Rest::new(),
                }]),
            ));
        }
        out.extend([
            (self.board, self.audience, EffectBody::Transfer(leave)),
            (
                node,
                self.audience,
                EffectBody::Transfer(TransferRec::Arrive {
                    transfer,
                    carried: Vec::new(),
                }),
            ),
        ]);
        Ok(out)
    }
}
