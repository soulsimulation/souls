//! `carry:turn` (#5067, Gene's "orienting"): a crew turns the load it carries about its middle, on open ground.
//!
//! - **The ask.** Any member asks, the crew's activity as the target, parameter 3 the load's heading wanted on the plan
//!   (`[x, z]`, from its back toward its front: the field a front's walk names its heading in). A carry on a lift's or
//!   a set-down's track, or broken off, is refused by name.
//! - **The turn.** The shorter way round, at most [`RATE`] a tick (30 degrees a second), so in whole ticks. Each
//!   carrier, the front, the back and every side, is walked by the world round the load's middle on its own arc, a
//!   point every tick, at the pace that has it there when the turn ends: they keep their places at their grips. The
//!   carry's own step puts the load between its front and its back each tick, so the load turns with them, one motion
//!   sample a tick, and goes on at its new heading.
//! - **Refused before anything moves** (`carry-turn-blocked`): when the load, as it is held, would meet fixed
//!   geometry at any tick of the turn (naming where), or a carrier's arc would take its body into it (naming it).
//! - **Refused until the way is clear** (`carry-turn-way-occupied`, #6502): when a carrier's way round, from where it
//!   stands, passes within [`LANDING_ROOM`] of a body outside the crew on the crew's ground, naming the carrier, the
//!   point and that body: still, walking or carried, a holder of a standing part included. Like
//!   `carry-turn-walking`, it is a wait: asked again once that body has moved away, the turn goes ahead. Bodies count
//!   where they are when the turn is asked; one that walks into the way after the turn has begun is not stopped by it.
//!   #8419 checks actual body sizes and the material sweep along the supported preview before the turn.
//! - **Measured, not refused** (#6502): the farthest any carrier's hand is from its feet on the plan as the turn
//!   begins, in the turn's log line, until one reach rule for hands is settled.
//! - **Refused before anything moves, off support** (`carry-turn-blocked`, #7758): when a carrier's own walk round
//!   the load, as its controller will step it tick by tick, would leave the surface it stands on, change its support,
//!   cross a step between two supported places, or not land exactly where its arc ends. Checked on a copy of the
//!   carrier, before any walk is installed. The world's step length must be known for that, or the turn is refused
//!   (`carry-turn-duration`).
//! - **Words.** `souls:carry-track` `souls:turn` with the turn's start and end.

use replica::effects::{Actor, Cause};
use replica::ids::Id;
use replica::pose::{Quat, Vec3};
use replica::time::Micros;
use replica::tree::Tree;
use replica::world_model::show;
use sim::activity::carry::{Fixed, HOIST_TICK, outline};
use sim::controller::{Controller, LANDING_ROOM, Track};
use sim::walk::town::Town;

use super::{Act, Engine, R, refusal, stands};

/// Half the side of the square a carrier's body takes on the plan, µm: its radius (0.28 m).
const BODY_HALF: i64 = 280_000;

/// How far a carried load turns in one tick at most, millidegrees: 30 degrees a second at 20 ticks a second.
pub const RATE: i64 = 1_500;

/// The yaw of `d` on the plan, millidegrees in `[0, 360000)`, as `Quat::from_yaw_mdeg` turns +x: the nearest whole
/// one, found by a search (no floating point).
fn yaw_of(d: [i64; 2]) -> R<i64> {
    let pose = |e| refusal("part-pose", format!("{e:?}"));
    let dot = |m: i64| -> R<i128> {
        let v = Quat::from_yaw_mdeg(m)
            .and_then(|q| q.rotate(Vec3::new(1 << 20, 0, 0)))
            .map_err(pose)?;
        Ok(i128::from(v.x) * i128::from(d[0]) + i128::from(v.z) * i128::from(d[1]))
    };
    let mut best = (0, i128::MIN);
    for step in [1_000, 10, 1] {
        let (lo, hi) = if step == 1_000 {
            (0, 359_999)
        } else {
            (best.0 - step * 100, best.0 + step * 100)
        };
        let mut m = lo;
        while m <= hi {
            let d = dot(m)?;
            if d > best.1 {
                best = (m, d);
            }
            m += step;
        }
    }
    Ok(best.0.rem_euclid(360_000))
}

/// `p` turned `mdeg` about `mid` on the plan.
fn turned(p: Vec3, mid: Vec3, mdeg: i64) -> R<Vec3> {
    let v = Quat::from_yaw_mdeg(mdeg)
        .and_then(|q| q.rotate(Vec3::new(p.x - mid.x, 0, p.z - mid.z)))
        .map_err(|e| refusal("part-pose", format!("{e:?}")))?;
    Ok(Vec3::new(mid.x + v.x, p.y, mid.z + v.z))
}

/// Whether the plan segment from `a` to `b` comes strictly within `room` of `p`, exactly in integers. A distance too
/// large to square counts as near.
pub(super) fn near_chord(a: Vec3, b: Vec3, p: Vec3, room: i64) -> bool {
    let d = |u: i64, v: i64| i128::from(u) - i128::from(v);
    let (dx, dz, px, pz) = (d(b.x, a.x), d(b.z, a.z), d(p.x, a.x), d(p.z, a.z));
    let room = i128::from(room);
    let sq = |x: i128, z: i128| x.checked_mul(x)?.checked_add(z.checked_mul(z)?);
    let near = || -> Option<bool> {
        let r2 = room.checked_mul(room)?;
        let len = sq(dx, dz)?;
        let t = px.checked_mul(dx)?.checked_add(pz.checked_mul(dz)?)?;
        Some(if len == 0 || t <= 0 {
            sq(px, pz)? < r2
        } else if t >= len {
            sq(px.checked_sub(dx)?, pz.checked_sub(dz)?)? < r2
        } else {
            // Its distance from the segment's line, squared, is cross^2 / len.
            let cross = px.checked_mul(dz)?.checked_sub(pz.checked_mul(dx)?)?;
            cross.checked_mul(cross)? < r2.checked_mul(len)?
        })
    };
    near().unwrap_or(true)
}

/// `carry-turn-way-occupied` when a carrier's way round the load, `paths` (each carrier's feet, then its arc a point a
/// tick), passes within [`LANDING_ROOM`] of a body outside the crew on the crew's `ground` (#6502): the room the
/// controller keeps between a body it lands and one that stands. Every such body counts where it is now, still, walking
/// or carried; a holder of a standing part too, so the crew never swings into it. A body outside the ways' bounds on
/// the plan, widened by the room, is passed over at once: no segment within them can come near it.
fn check_turn_room(c: &Controller, ground: Id, paths: &[(Id, Vec<Vec3>)]) -> R<()> {
    let points = paths.iter().flat_map(|(_, path)| path.iter());
    let (mut lo, mut hi) = ([i64::MAX; 2], [i64::MIN; 2]);
    for p in points {
        lo = [lo[0].min(p.x), lo[1].min(p.z)];
        hi = [hi[0].max(p.x), hi[1].max(p.z)];
    }
    let room = |v: i64, d: i64| v.saturating_add(d);
    let (lo, hi) = (
        [room(lo[0], -LANDING_ROOM), room(lo[1], -LANDING_ROOM)],
        [room(hi[0], LANDING_ROOM), room(hi[1], LANDING_ROOM)],
    );
    for other in c.ids() {
        if paths.iter().any(|(b, _)| *b == other) {
            continue;
        }
        let Ok((on, p)) = stands(c, other) else {
            continue;
        };
        if on != ground || p.x < lo[0] || p.x > hi[0] || p.z < lo[1] || p.z > hi[1] {
            continue;
        }
        for (body, path) in paths {
            if let Some(w) = path
                .windows(2)
                .find(|w| near_chord(w[0], w[1], p, LANDING_ROOM))
            {
                return Err(refusal(
                    "carry-turn-way-occupied",
                    format!(
                        "{}'s way round the load, at ({}, {}) mm, passes within {} mm of {}; next: turn it once the \
                         way is clear",
                        show(*body),
                        w[1].x / 1000,
                        w[1].z / 1000,
                        LANDING_ROOM / 1000,
                        show(other)
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// The farthest any of `members`' hands is from its feet on the plan as the turn begins, µm (#6502): each hold kept on
/// `activity`'s node ([`super::holds_on`]), its hands in the load's frame, the load where the crew's node holds it now.
/// None for a load whose kind keeps no holds.
fn reach_at_start(
    tree: &Tree,
    c: &Controller,
    activity: Id,
    node: (Vec3, Quat),
    members: &[Id],
) -> Option<i64> {
    let holds = super::holds_on(tree, activity)?;
    let load = tree
        .handle(holds.load)
        .and_then(|n| tree.node(n))
        .filter(|n| n.parent() == Some(activity))
        .and_then(|n| n.place())?;
    let mut most = None;
    for h in holds.holds.iter().filter(|h| members.contains(&h.body)) {
        let feet = c.body(h.body)?.pose.position;
        for hand in &h.hands {
            let o = load.orientation.rotate(*hand).ok()?;
            let o = Vec3::new(
                load.position.x + o.x,
                load.position.y + o.y,
                load.position.z + o.z,
            );
            let g = node.1.rotate(o).ok()?;
            let (dx, dz) = (
                i128::from(node.0.x + g.x - feet.x),
                i128::from(node.0.z + g.z - feet.z),
            );
            let off = i64::try_from((dx * dx + dz * dz).isqrt()).unwrap_or(i64::MAX);
            most = Some(most.map_or(off, |m: i64| m.max(off)));
        }
    }
    most
}

/// Whether `body`'s walk on `track` stays supported the whole way (#7758), refused `carry-turn-blocked` naming why if
/// not. A copy of the body walks the track in the controller's own steps of `dt` from `now`, so what is checked is
/// the movement the world will make: at each step it keeps its surface and support, makes progress, and crosses no
/// step between its two places (`check_level_chord`); at the end it stands exactly on the track's end, supported.
/// Nothing is changed.
pub(super) fn check_track_support(
    c: &Controller,
    body: Id,
    track: &Track,
    town: &Town,
    dt: Micros,
    now: Micros,
) -> R<Vec<sim::mover::Body>> {
    let blocked = |why: &str| {
        refusal(
            "carry-turn-blocked",
            format!(
                "{}: its way round the load leaves where it stands ({why}); next: carry it to open level ground, then \
                 turn it",
                show(body)
            ),
        )
    };
    if dt <= 0 || track.speed <= 0 {
        return Err(blocked("track needs a positive duration and speed"));
    }
    let moved = *c.body(body).ok_or_else(|| blocked("body is missing"))?;
    let build = c
        .build(body)
        .ok_or_else(|| blocked("body build is missing"))?;
    let surfaces = town
        .surfaces_for(build.size)
        .ok_or_else(|| blocked("the admitted body class has no prepared surfaces"))?;
    let floor = surfaces
        .get(&moved.pose.frame.node)
        .ok_or_else(|| blocked("the body's surface is missing"))?;
    let end = *track
        .line
        .last()
        .ok_or_else(|| blocked("track has no endpoint"))?;
    let family = c
        .claims(body)
        .ok_or_else(|| blocked("body claims are missing"))?
        .family()
        .clone();
    let mut preview = Controller::new();
    preview
        .add_built(family, moved, build)
        .map_err(|r| blocked(r.name))?;
    preview
        .carry_on(body, track.clone())
        .map_err(|r| blocked(r.name))?;
    let mut at = now;
    let mut trace = vec![moved];
    while preview.carried(body) {
        let before = *preview
            .body(body)
            .ok_or_else(|| blocked("preview body is missing"))?;
        // Track motion retains its old triangle until landing. Placement re-establishes
        // the current footing for the certificate, without changing the preview movement.
        let footing = floor
            .place_built(
                body,
                before.pose.frame,
                before.pose.position,
                before.pose.orientation,
                build,
            )
            .map_err(|r| blocked(r.name))?;
        if footing.pose != before.pose {
            return Err(blocked("the exact starting footing is no longer supported"));
        }
        let step = preview.step(surfaces, dt, at);
        if let Some((_, r)) = step.refused.first() {
            return Err(blocked(r.name));
        }
        let after = preview
            .body(body)
            .ok_or_else(|| blocked("preview body is missing"))?;
        trace.push(*after);
        if after.pose.frame != before.pose.frame || after.pose.support != before.pose.support {
            return Err(blocked("track changed frame or support"));
        }
        floor
            .check_level_chord(&footing, after.pose.position)
            .map_err(|r| blocked(r.name))?;
        if preview.carried(body) {
            if after.pose.position == before.pose.position {
                return Err(blocked("track makes no integer progress"));
            }
            at = at
                .checked_add(dt)
                .ok_or_else(|| blocked("preview time is out of range"))?;
        }
    }
    let after = preview
        .body(body)
        .ok_or_else(|| blocked("preview body is missing"))?;
    let landing = floor
        .place_built(body, after.pose.frame, end, after.pose.orientation, build)
        .map_err(|r| blocked(r.name))?;
    if after.pose.position != end || after.pose != landing.pose {
        return Err(blocked(
            "track did not land at its exact supported endpoint",
        ));
    }
    Ok(trace)
}

impl Engine {
    /// The act `carry:turn` on `tree`. See the module's notes.
    pub(super) fn turn_act(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        town: &Town,
        a: &Act,
        now: Micros,
    ) -> R<()> {
        let Some(dt) = self.controller_tick.filter(|tick| *tick > 0) else {
            return Err(refusal(
                "carry-turn-duration",
                "the world's step length is not known; next: ask again",
            ));
        };
        let activity = a
            .target
            .ok_or_else(|| refusal("carry-needs-an-activity", "a target node"))?;
        let members: Vec<Id> = self
            .activities
            .members(activity)
            .ok_or_else(|| refusal("activity-missing", show(activity)))?
            .iter()
            .map(|m| m.body)
            .collect();
        if !members.contains(&a.body) {
            return Err(refusal("not-a-member", show(a.body)));
        }
        let carry = self
            .carries
            .get(&activity)
            .ok_or_else(|| refusal("carry-not-lifted", show(activity)))?;
        if carry.lifting() {
            return Err(refusal("carry-lifting", show(activity)));
        }
        if carry.lowering() {
            return Err(refusal("carry-setting-down", show(activity)));
        }
        let want = match super::param_point(&a.params, 3, "carry-turn-heading")? {
            Some(v) if v.x != 0 || v.z != 0 => [v.x, v.z],
            _ => {
                return Err(refusal(
                    "carry-turn-heading",
                    "parameter 3: a heading [x, z]",
                ));
            }
        };
        let (front, back) = carry
            .ends()?
            .ok_or_else(|| refusal("carry-not-lifted", show(activity)))?;
        let mid = carry
            .track
            .last()
            .map(|(_, p, _)| *p)
            .ok_or_else(|| refusal("carry-not-lifted", show(activity)))?;
        let mid = Vec3::new(mid.x, 0, mid.z);
        let now_yaw = yaw_of([front[0] - back[0], front[1] - back[1]])?;
        let mut turn = (yaw_of(want)? - now_yaw).rem_euclid(360_000);
        if turn > 180_000 {
            turn -= 360_000;
        }
        let turn = turn.clamp(-179_000, 179_000);
        let mut ticks = (turn.abs() + RATE - 1) / RATE;
        if ticks == 0 {
            return Ok(());
        }
        // No carrier is walked round faster than a walk (review of #5268): a long load turns slower. Its arc is at most
        // its radius times the turn, in radians (π/180000 a millidegree, as 1745/10^8).
        let radius = members
            .iter()
            .filter_map(|b| stands(c, *b).ok())
            .map(|(_, f)| (i128::from(f.x - mid.x).pow(2) + i128::from(f.z - mid.z).pow(2)).isqrt())
            .max()
            .unwrap_or(0);
        let arc = radius * i128::from(turn.abs()) * 1745 / 100_000_000;
        let fastest = i128::from(crate::bodies::WALK) * i128::from(HOIST_TICK) / 1_000_000;
        ticks = ticks.max(i64::try_from((arc + fastest - 1) / fastest.max(1)).unwrap_or(ticks));
        let ground = carry.ground;
        // A crew still walking (its front's walk, a carrier's own) turns once it stands (review of #5268): the world
        // never walks a body round while its own walk would take it on after.
        if let Some(b) = members
            .iter()
            .find(|b| c.body(**b).is_some_and(|m| m.linear != Vec3::ZERO) || c.carried(**b))
        {
            return Err(refusal(
                "carry-turn-walking",
                format!(
                    "{} is walking; next: turn it once the crew stands",
                    show(*b)
                ),
            ));
        }
        // The load as it is held, at every tick of the turn, against its ground's fixed geometry.
        let fixed = Fixed::of(tree, ground).map_err(|e| refusal("carry-geometry", e))?;
        let (plan, band) = carry.load.as_held()?;
        let (f0, b0) = (
            Vec3::new(front[0], 0, front[1]),
            Vec3::new(back[0], 0, back[1]),
        );
        let start = fixed.hits(&outline(front, back, &plan));
        for k in 1..=ticks {
            let m = turn * k / ticks;
            let (f, b) = (turned(f0, mid, m)?, turned(b0, mid, m)?);
            let q = outline([f.x, f.z], [b.x, b.z], &plan);
            if let Some(hit) = fixed.hit_but(&q, band, &start) {
                return Err(refusal(
                    "carry-turn-blocked",
                    format!(
                        "turned {} degrees of {}, the load meets the box at ({}, {}) mm; next: carry it to open ground, \
                         then turn it",
                        m / 1000,
                        turn / 1000,
                        hit[0][0] / 1000,
                        hit[0][1] / 1000
                    ),
                ));
            }
        }
        // Each carrier's arc, a point a tick, over ground its body stands on.
        let span = ticks * HOIST_TICK;
        let mut walks = Vec::new();
        let mut previews = std::collections::BTreeMap::new();
        for body in &members {
            let (on, feet) = stands(c, *body)?;
            if on != ground || c.carried(*body) {
                return Err(refusal(
                    "carry-turn-blocked",
                    format!("{} does not stand on the crew's ground", show(*body)),
                ));
            }
            let mut line = Vec::new();
            let mut last = feet;
            let mut far = 0i128;
            for k in 1..=ticks {
                let p = turned(feet, mid, turn * k / ticks)?;
                // Its body's footprint against the ground's fixed geometry as the tree has it now: the load it carries
                // is not on the ground, though the walkers' map may still hold where it lay until it is rebuilt.
                let r = BODY_HALF;
                let foot = [
                    [p.x - r, p.z - r],
                    [p.x + r, p.z - r],
                    [p.x + r, p.z + r],
                    [p.x - r, p.z + r],
                ];
                if fixed.hit(&foot).is_some() {
                    return Err(refusal(
                        "carry-turn-blocked",
                        format!(
                            "{}'s way round the load, at ({}, {}) mm, meets something; next: carry it to open \
                             ground, then turn it",
                            show(*body),
                            p.x / 1000,
                            p.z / 1000
                        ),
                    ));
                }
                far += (i128::from(p.x - last.x).pow(2) + i128::from(p.z - last.z).pow(2)).isqrt();
                last = p;
                line.push(super::root_at(c, *body, p)?);
            }
            let speed = i64::try_from(far * 1_000_000 / i128::from(span))
                .unwrap_or(1)
                .max(1);
            let track = Track {
                link: None,
                line,
                speed,
                to: ground,
                arrive: None,
                hold: false,
            };
            previews.insert(*body, check_track_support(c, *body, &track, town, dt, now)?);
            walks.push((*body, super::root_at(c, *body, feet)?, track));
        }
        // #6502: each carrier's way round, from where it stands, against the bodies outside the crew, before anything
        // moves.
        let paths: Vec<(Id, Vec<Vec3>)> = walks
            .iter()
            .map(|(b, feet, track)| {
                (
                    *b,
                    std::iter::once(*feet)
                        .chain(track.line.iter().copied())
                        .collect(),
                )
            })
            .collect();
        check_turn_room(c, ground, &paths)?;
        // #8419: replay the supported steps in lockstep before installing the first one. A carrier
        // already at its endpoint stands there for the remaining steps.
        let [first, second, ..] = members.as_slice() else {
            return Err(refusal("carry-not-lifted", show(activity)));
        };
        let mut from = carry
            .track
            .last()
            .map(|(_, p, q)| (*p, *q))
            .ok_or_else(|| refusal("carry-not-lifted", show(activity)))?;
        for i in 1..previews.values().map(Vec::len).max().unwrap_or(0) {
            let path = |id| {
                if let Some(trace) = previews.get(&id) {
                    let at = |j: usize| trace[j.min(trace.len() - 1)];
                    Some([at(i - 1), at(i)])
                } else {
                    Some([*c.body(id)?; 2])
                }
            };
            let foot = |body| {
                path(body)
                    .and_then(|[_, b]| super::feet(&b))
                    .ok_or_else(|| refusal("body-unknown", show(body)))
            };
            let to = carry.node_at(foot(*first)?, foot(*second)?)?;
            if !super::carry_room::clear(
                tree,
                c,
                &path,
                carry,
                [*first, *second],
                Some(&[from, to]),
                (&self.loads, &self.grips),
            ) {
                return Err(refusal(
                    "carry-turn-way-occupied",
                    "a carrier or the load would meet a body; next: turn it once the way is clear",
                ));
            }
            from = to;
        }
        // #6502, measured before any turn refuses on it: the farthest hand from its feet as the turn begins.
        let reach = carry
            .track
            .last()
            .and_then(|(_, p, q)| reach_at_start(tree, c, activity, (*p, *q), &members));
        eprintln!(
            "worldd: {} turns {} degrees in {ticks} ticks; farthest hand from its feet at the start {}",
            show(activity),
            turn / 1000,
            reach.map_or_else(
                || "none (no holds)".to_owned(),
                |r| format!("{} mm", r / 1000)
            )
        );
        // A walk the front led is over: the world walks every carrier now.
        let joined = super::steps::member_parent(tree, activity).is_some();
        if joined {
            c.check_activity_track_capacity(walks.len())?;
        }
        self.led.remove(&activity);
        for (body, _, track) in walks {
            let installed = if joined {
                c.carry_for_activity(body, activity, track)
            } else {
                c.carry_on(body, track)
            };
            if let Err(e) = installed {
                eprintln!("worldd: {} was not walked round its load: {e}", show(body));
            }
        }
        let word = (now, Actor::Soul(a.soul), Cause::Intent(a.id));
        self.activities.next = tree.next();
        let load = self
            .carries
            .get(&activity)
            .map(|c| c.board)
            .unwrap_or(activity);
        if let Err(e) = self.activities.carry_track(
            tree,
            activity,
            load,
            "souls:turn",
            (now, now + span),
            None,
            word,
        ) {
            eprintln!("worldd: a turn's track was not said: {e}");
        }
        self.collect(Some((a.id, a.soul)));
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod support_tests {
    use super::*;
    use replica::activity::ActivityKind;
    use replica::bodies::{Class, Family, Resource};
    use replica::effects::{
        Body, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, schema_hash,
    };
    use replica::encode::{Name, Value, encode};
    use replica::ids::{Hash, Minter, Purpose, Scope};
    use replica::pose::{Frame, Pose, Support};
    use replica::world_model::{Audience, Kind};
    use sim::activity::{
        Ask,
        carry::{
            Carry,
            grips::{Hold, Holds},
        },
    };
    use sim::ground::Piece;
    use sim::mover::Surface;
    use std::collections::BTreeMap;

    const ACTIVITY: &str =
        "souls:carry@12200000000000000000000000000000000000000000000000000000000000000b91";
    const BOARD: &str =
        "souls:board@12200000000000000000000000000000000000000000000000000000000000000b92";
    const WALKER: &str =
        "souls:walker@12200000000000000000000000000000000000000000000000000000000000000b93";

    fn n(s: &str) -> Name {
        Name::new(s).expect("a name")
    }

    fn humanoid() -> Family {
        let r = |s: &str, class| Resource {
            name: n(s),
            class,
            slot: None,
        };
        Family {
            name: n("souls:humanoid"),
            resources: vec![
                r("souls:leg-left", Class::Locomotion),
                r("souls:leg-right", Class::Locomotion),
            ],
        }
    }

    /// The carry: two roles, front and back, each holding its body's legs.
    fn carry_kind() -> ActivityKind {
        let role = |r: &str| {
            Value::Map(BTreeMap::from([
                (1, Value::Text(n(r))),
                (2, Value::Text(n(&format!("{r}-place")))),
                (
                    3,
                    Value::Array(vec![Value::Map(BTreeMap::from([
                        (1, Value::Uint(1)),
                        (2, Value::Uint(1)),
                    ]))]),
                ),
            ]))
        };
        ActivityKind::from_value(&Value::Map(BTreeMap::from([
            (1, Value::Text(n(ACTIVITY))),
            (2, Value::Uint(1)),
            (
                3,
                Value::Array(vec![role("souls:carry-front"), role("souls:carry-back")]),
            ),
            (4, Value::Uint(60_000_000)),
            (5, Value::Uint(400_000)),
        ])))
        .expect("the carry kind")
    }

    fn header(root: Id) -> Header {
        let kinds = [ACTIVITY, BOARD, WALKER]
            .iter()
            .map(|k| Value::Text(n(k)))
            .collect();
        let v = Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"souls/b9-carry/1").to_bytes()),
            ),
            (2, Value::Bytes(schema_hash().to_bytes())),
            (3, Value::Bytes(root.scope().0.to_vec())),
            (4, root.to_value()),
            (5, Value::Uint(0)),
            (6, Value::Array(kinds)),
            (7, Value::Array(Vec::new())),
        ]));
        Header::read(&encode(&v).expect("bytes")).expect("a header")
    }

    fn part(header: &Header, effects: &[Effect]) -> Part {
        let v = Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (
                2,
                Value::Array(effects.iter().map(Effect::to_value).collect()),
            ),
        ]));
        Part::read(&encode(&v).expect("bytes")).expect("a part")
    }

    pub(in crate::engine) fn fixture(
        stranger: Option<Vec3>,
        reach: i64,
    ) -> (Engine, Tree, Controller, Act) {
        fixture_with_hover(stranger, reach, 0)
    }

    fn fixture_with_hover(
        stranger: Option<Vec3>,
        reach: i64,
        hover_mm: i64,
    ) -> (Engine, Tree, Controller, Act) {
        shifted_fixture(stranger, reach, hover_mm, 0)
    }

    fn shifted_fixture(
        stranger: Option<Vec3>,
        reach: i64,
        hover_mm: i64,
        z: i64,
    ) -> (Engine, Tree, Controller, Act) {
        let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let (mut tree, mut rules, ground, root) =
            (im.tree, im.rules, im.nodes["ground"], im.nodes["world"]);
        let mut mint = Minter::new(Scope([0x71; 16]));
        let bodies: Vec<_> = (0..3).map(|_| mint.mint().unwrap()).collect();
        let souls: Vec<_> = (0..3).map(|_| mint.mint().unwrap()).collect();
        let board = mint.mint().unwrap();
        let gk = tree
            .node(tree.handle(ground).unwrap())
            .unwrap()
            .kind()
            .as_str()
            .to_owned();
        rules
            .kinds
            .get_mut(&gk)
            .unwrap()
            .children
            .extend([ACTIVITY, BOARD, WALKER].map(|k| k.split('@').next().unwrap().to_owned()));
        let kind = |owner: &str| Kind {
            owner: owner.into(),
            children: Default::default(),
            slots: BTreeMap::new(),
            hands: None,
            fields: Default::default(),
        };
        let mut activity = kind("activity");
        activity
            .slots
            .insert(sim::activity::carry::SLOT, ["thing".to_owned()].into());
        rules.kinds.insert(ACTIVITY.into(), activity);
        rules.kinds.insert(BOARD.into(), kind("thing"));
        rules.kinds.insert(WALKER.into(), kind("family"));
        rules.souls.extend(souls.iter().copied());
        let header = header(root);
        let feet = [
            Vec3::new(1_500_000, 0, z),
            Vec3::new(-1_500_000, 0, z),
            stranger.unwrap_or(Vec3::new(8_000_000, 0, 0)),
        ];
        let pose = |at| Pose {
            frame: Frame {
                node: ground,
                slot: None,
            },
            position: at,
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: ground,
                height: 0,
            },
        };
        let creates = bodies
            .iter()
            .zip(feet)
            .map(|(b, at)| (*b, WALKER, at))
            .chain([(board, BOARD, Vec3::new(0, 0, z))])
            .map(|(node, kind, at)| ChangeRec {
                change: Change::Create {
                    node,
                    kind: n(kind),
                    pose: pose(at),
                    audience: Audience::Everyone,
                    fields: BTreeMap::new(),
                },
                rest: Rest::new(),
            })
            .collect();
        let e = Effect {
            envelope: Envelope {
                sequence: tree.next(),
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: ground,
            },
            body: Body::Changes(creates),
            events: None,
            rest: Rest::new(),
        };
        tree.commit(&header, &part(&header, &[e]), &rules).unwrap();
        let corners = vec![
            [-20_000, 0, -20_000],
            [20_000, 0, -20_000],
            [20_000, 0, 20_000 + i32::try_from(z / 1000).unwrap()],
            [-20_000, 0, 20_000 + i32::try_from(z / 1000).unwrap()],
        ];
        let floor = Surface::new(
            ground,
            vec![Piece {
                outline: vec![corners.clone()],
                vertices: corners,
                triangles: vec![[0, 2, 1], [0, 3, 2]],
                ground: sim::gaits::Ground::Dry,
            }],
        );
        let mut c = Controller::new();
        for (b, at) in bodies.iter().zip(feet) {
            use replica::kinds::sizes::Build;
            let build = Build {
                hover_mm: if *b == bodies[0] { hover_mm } else { 0 },
                ..Build::STANDARD
            };
            c.add_built(
                humanoid(),
                floor
                    .place_built(*b, pose(at).frame, at, Quat::IDENTITY, build)
                    .unwrap(),
                build,
            )
            .unwrap();
        }
        let mut engine = Engine::new(
            header.clone(),
            rules.clone(),
            vec![carry_kind()],
            Scope([0x72; 16]),
        );
        let ask = |who: usize, intent| Ask {
            soul: souls[who],
            intent,
            at: 0,
        };
        engine.activities.next = tree.next();
        let a = engine
            .activities
            .propose(
                &mut tree,
                &mut mint,
                ask(0, mint_id(100)),
                &n(ACTIVITY),
                ground,
            )
            .unwrap();
        for (who, role) in ["souls:carry-front", "souls:carry-back"].iter().enumerate() {
            engine
                .activities
                .join(
                    &mut tree,
                    &mut mint,
                    &mut c,
                    ask(who, mint_id(101 + who as u64)),
                    bodies[who],
                    a,
                    &n(role),
                    1,
                )
                .unwrap();
        }
        let mut carry = Carry::new(a, board, ground, Audience::Everyone, header, rules);
        carry
            .lift(
                &mut tree,
                0,
                feet[0],
                feet[1],
                (Vec3::new(0, 0, z), Quat::IDENTITY),
                mint.mint().unwrap(),
            )
            .unwrap();
        carry
            .step(&mut tree, 5_000_000, feet[0], feet[1], &Fixed::new(vec![]))
            .unwrap();
        let held = carry.load.held().unwrap();
        let holds = Holds {
            load: board,
            phase: sim::activity::carry::grips::CARRY.into(),
            since: 0,
            until: None,
            holds: bodies[..2]
                .iter()
                .zip([1, -1])
                .map(|(b, side)| {
                    let p = Vec3::new(side * (1_500_000 - reach), 0, 0);
                    assert_eq!(held.1, Quat::IDENTITY);
                    let p = p.minus(held.0).unwrap();
                    Hold {
                        body: *b,
                        grip: "end".into(),
                        at: p,
                        hands: [p, p],
                    }
                })
                .collect(),
        };
        engine.activities.next = tree.next();
        engine
            .activities
            .carry_grips(
                &mut tree,
                a,
                &holds,
                (5_000_000, Actor::World, Cause::World),
            )
            .unwrap();
        engine.carries.insert(a, carry);
        engine.out.clear();
        let act = Act {
            id: mint.mint().unwrap(),
            soul: souls[0],
            body: bodies[0],
            verb: super::super::Verb::Turn,
            target: Some(a),
            params: BTreeMap::from([(
                3,
                Value::Array(vec![Value::Uint(0), Value::Uint(0), Value::Uint(1_000_000)]),
            )]),
        };
        (engine, tree, c, act)
    }
    fn mint_id(n: u64) -> Id {
        Id::new(Scope([0x73; 16]), n).unwrap()
    }

    /// A turn with the world's step length unknown, zero or negative is refused by name before anything is changed.
    #[test]
    fn turn_without_a_positive_step_length_refuses_before_tracks() {
        for duration in [None, Some(0), Some(-1)] {
            refused_duration(duration);
        }
    }

    fn refused_duration(duration: Option<Micros>) {
        let (mut e, mut tree, mut c, act) = fixture(None, 400_000);
        e.controller_tick = duration;
        let town = town(&e, &tree, &act);
        let before = tree.to_state();
        let bodies: Vec<_> = c.bodies().copied().collect();
        let error = e
            .turn_act(&mut tree, &mut c, &town, &act, 5_000_000)
            .expect_err("Turn needs the actual positive controller duration");
        assert_eq!(error.name, "carry-turn-duration");
        assert_eq!(tree.to_state(), before);
        assert_eq!(c.bodies().copied().collect::<Vec<_>>(), bodies);
        assert!(c.ids().all(|b| !c.carried(b)));
        assert!(e.out.is_empty());
    }

    /// #8442. N2's front hall door, crossing from one real node to another.
    /// The two holders take the same supported step together through CarryJoint.
    /// The outsider uses an ordinary walk and the world's normal planner and ladder.
    #[derive(Clone, Copy, PartialEq, Eq, Debug)]
    enum Response8442 {
        Denied,
        Wait,
        Stop,
        Replace,
        Clear,
    }

    fn hall8442(entrance: bool, staged: bool, action: Response8442) {
        use crate::bodies::{Ask as MoveAsk, Asked, Bodies, Cut, WALK};
        use Response8442::*;
        const DT: i64 = 50_000;
        let crew_z = if entrance { 41_325_000 } else { 40_950_000 };
        let (mut e, mut tree, mut c, act) = shifted_fixture(None, 400_000, 0, crew_z);
        let key = act.target.unwrap();
        let ground = e.carries[&key].ground;
        let doors = sim::links::Doors::new(e.header.clone(), e.rules.clone(), tree.next());
        let t = Town::new(tree.frozen(), ground, doors).unwrap();
        let door = t
            .buildings
            .iter()
            .flat_map(|b| &b.links)
            .find(|l| l.ends[0].is_some_and(|x| x.floor == ground && x.middle().z == 41_459_000))
            .unwrap();
        let (link, hall) = (door.id, door.ends[1].unwrap().floor);
        let (from, at, to, end, alt) = if entrance {
            (ground, 40_865_000, hall, -17_000_000, 38_000_000)
        } else {
            (hall, -19_300_000, ground, 40_250_000, -17_000_000)
        };
        // Before the first tick use the actual town's admission and its triangles.
        let who = c
            .ids()
            .find(|&id| c.body(id).unwrap().pose.position.x == 8_000_000)
            .unwrap();
        c.remove(who);
        let holders = c.ids().collect::<Vec<_>>();
        assert_eq!(holders.len(), 2);
        for &id in &holders {
            let body = *c.body(id).unwrap();
            let placed = t.surfaces[&ground]
                .place(id, body.pose.frame, body.pose.position, Quat::IDENTITY)
                .unwrap();
            c.regrounded(id, Some(placed)).unwrap();
        }
        let mut b = Bodies::new(t, DT).unwrap();
        b.runner.controller = c;
        let start = Vec3::new(0, 0, at);
        let frame = Frame {
            node: from,
            slot: None,
        };
        let walker = b.town.surfaces[&from]
            .place(who, frame, start, Quat::IDENTITY)
            .unwrap();
        b.add_body(humanoid(), walker).unwrap();
        b.begin(6_000_000);
        let walk = |b: &mut Bodies, order, node, z| {
            let ask = Asked {
                body: who,
                actor: Actor::Soul(Id::new(who.scope(), 6).unwrap()),
                ask: MoveAsk::Walk {
                    node,
                    point: Some(Vec3::new(0, 0, z)),
                    gait: None,
                },
                fallbacks: vec![],
            };
            let result = b.start_committed(vec![(order, ask)]);
            assert_eq!(result.len(), 1);
            result[0].1.as_ref().unwrap();
        };
        let drive = |b: &mut Bodies, z| {
            for &id in &holders {
                let m = b.runner.controller.body(id).unwrap();
                let p = m.pose.position;
                let target = Vec3::new(p.x, p.y, z);
                b.town.surfaces[&ground]
                    .check_level_chord(m, target)
                    .unwrap();
                let leg = Track {
                    link: None,
                    line: vec![target],
                    speed: 900_000,
                    to: ground,
                    arrive: None,
                    hold: false,
                };
                b.runner.controller.carry(id, leg).unwrap();
            }
        };
        let (order, other, back) = (mint_id(80), mint_id(81), mint_id(82));
        walk(&mut b, order, to, end);
        if staged {
            // Explicit host-level first-step case. The ordinary reverse order
            // in the other entrance test stops before it asks for a crossing.
            let driver = b.runner.runs.iter().find(|r| r.body == who).unwrap().driver;
            let mut commands = sim::host::Staged::default();
            let speed = if action == Denied { 400_000 } else { WALK };
            commands.crossings.push((who, driver, link, speed));
            for i in 0..2 {
                let refused = sim::host::carry(
                    &commands,
                    &mut b.runner.controller,
                    &mut b.town,
                    6_000_000 + i * DT,
                );
                assert!(refused.is_empty(), "{refused:?}");
                if b.runner.controller.carrying(who) == Some(link) {
                    break;
                }
            }
            assert_eq!(b.runner.controller.carrying(who), Some(link));
        }
        let radius = b.runner.controller.build(who).unwrap().size.radius_mm() * 1000;
        let half = e.carries[&key].load.half.z;
        assert_eq!((radius, half), (280_000, 150_000));
        let mut before = crate::swing::into_frame(&tree, from, start, ground).unwrap();
        let (occupant, fresh) = (Id::new(who.scope(), 98000).unwrap(), mint_id(83));
        let mut home = start;
        if entrance {
            home.z -= if action == Denied { 550_000 } else { 400_000 };
        }
        let retry = if entrance { home.z } else { alt };
        let (mut entered, mut exited) = (0, 0);
        let (mut blocked, mut on_link) = (0, false);
        let mut replies = Vec::new();
        b.moved();
        for tick in 1..=450 {
            let now = 6_000_000 + tick * DT;
            b.runner
                .carrying(e.carried_loads(&tree, &b.runner.controller));
            b.runner.crews(e.crew_bodies(&tree));
            let mut joint = e.joint(&tree, &b.town.versions);
            let results = b.step_jointly(now, &mut joint);
            replies.extend(results);
            let load = e.carries.get_mut(&key).unwrap();
            load.write_staged(&mut tree, now).unwrap();
            let (_, centre, turn) = *load.track.last().unwrap();
            assert_eq!(turn, Quat::IDENTITY);
            let c = &b.runner.controller;
            let m = *c.body(who).unwrap();
            let p = crate::swing::into_frame(&tree, m.pose.frame.node, m.pose.position, ground)
                .unwrap();
            let progress = c.crossing(who);
            let sign = if entrance { -1 } else { 1 };
            // Fixed separating axis at every pair of adjacent samples,
            // including the crew's approach and withdrawal.
            let room = (p.z - centre.z) * sign - half;
            assert!(room >= radius, "tick={tick} room={room}");
            for &id in &holders {
                let h = c.body(id).unwrap().pose.position;
                assert_eq!(h.z, centre.z);
                assert!(h.x.abs() - p.x.abs() >= 2 * radius);
                assert_eq!(h.y, 0);
            }
            assert_eq!(p.y, 0);
            let d = p.minus(before).unwrap();
            assert!(
                d.z * d.z + d.x * d.x <= 70_002_i64.pow(2),
                "tick={tick} {before:?} -> {p:?}"
            );
            if let Some((id, _)) = progress {
                assert_eq!(id, link);
                assert_eq!(p.x, 0);
                assert!((40_865_000..=42_351_000).contains(&p.z));
                assert!(c.crossers().any(|o| o.id == who));
                if p == before {
                    blocked += 1;
                }
            } else {
                assert!(
                    matches!(m.pose.support,Support::Surface{surface,..} if surface == m.pose.frame.node)
                );
                let floor = &b.town.surfaces[&m.pose.frame.node];
                let at = floor
                    .place(who, m.pose.frame, m.pose.position, m.pose.orientation)
                    .unwrap();
                assert_eq!(at.pose.position, m.pose.position);
            }
            let rows = b.moved();
            if on_link && progress.is_none() {
                // Leaving the crossing needs a grounded row even on an
                // exact return to the last position recorded off the link.
                assert!(
                    rows.iter().any(|(id, pose, _, link, _)| *id == who
                        && *pose == m.pose
                        && link.is_none()),
                    "missing landing at tick {tick}"
                );
                exited += 1;
            }
            if !on_link && progress.is_some() {
                entered += 1;
                if !entrance && entered == 1 {
                    home = crate::swing::into_frame(&tree, ground, before, from).unwrap();
                    // Initially the landing was clear. Only now does the crew move.
                    assert!(p.z < 42_341_000 && p.z > 41_459_000);
                    assert!(centre.z + half + radius < 41_459_000);
                    drive(&mut b, 41_265_000);
                }
            }
            before = p;
            on_link = progress.is_some();
            if tick == 20 {
                if action == Denied || (staged && action == Stop) {
                    let gap = if action == Denied { 570_000 } else { 400_000 };
                    if entrance {
                        assert_eq!(p.z - home.z, gap);
                    }
                    let resident = b.town.surfaces[&from]
                        .place(occupant, frame, home, Quat::IDENTITY)
                        .unwrap();
                    b.add_body(humanoid(), resident).unwrap();
                }
                match action {
                    Stop => {
                        assert!(matches!(b.cancel(order), Some(Cut::Stopped)));
                    }
                    Denied => {
                        walk(&mut b, other, from, retry);
                        if !entrance {
                            drive(&mut b, 39_265_000);
                        }
                    }
                    Replace => walk(&mut b, other, from, alt),
                    Clear => {
                        assert!(blocked > 0);
                        drive(&mut b, 39_265_000);
                    }
                    Wait => {}
                }
            }
            if action == Stop && staged && tick == 21 {
                assert_eq!((p, on_link), (start, false));
            }
            if action == Denied {
                if (21..=190).contains(&tick) {
                    assert!(progress.is_some());
                    assert!((home.z - m.pose.position.z).abs() >= 2 * radius);
                }
                if tick == 100 {
                    walk(&mut b, back, from, retry);
                }
                if tick == 190 {
                    assert!(b.runner.controller.remove(occupant));
                }
                if tick == 220 {
                    assert!(!on_link);
                    walk(&mut b, fresh, from, alt);
                }
            }
            if tick == 120 && action == Clear {
                assert!(replies.contains(&(order, Ok(()))));
                walk(&mut b, back, from, alt);
            }
        }
        if !entrance {
            assert!(entered > 0);
        }
        assert!(!on_link, "blocked link still owns this body after 22.5 s");
        assert_eq!(entered, exited);
        assert!(b.moving(who).is_none());
        assert_eq!(b.runner.controller.body(who).unwrap().pose.frame.node, from);
        match action {
            Clear => {
                assert_eq!(replies, [(order, Ok(())), (back, Ok(()))]);
                assert_eq!(entered, 2);
            }
            Replace => {
                assert_eq!(
                    replies,
                    [(order, Err("claim-taken".into())), (other, Ok(()))]
                );
                let p = b.runner.controller.body(who).unwrap().pose.position;
                assert!((p.z - alt).abs() < 100_000);
            }
            Denied => assert_eq!(
                replies,
                [
                    (order, Err("claim-taken".into())),
                    (other, Err("goal-unreachable".into())),
                    (back, Err("goal-unreachable".into())),
                    (fresh, Ok(()))
                ]
            ),
            Stop => assert!(replies.is_empty()),
            Wait => assert_eq!(replies, [(order, Err("goal-unreachable".into()))]),
        }
    }
    #[test]
    fn link8442_occupied_target() {
        hall8442(true, true, Response8442::Denied);
    }
    #[test]
    fn link8442_occupied_source() {
        hall8442(false, false, Response8442::Denied);
    }
    #[test]
    fn link8442_approach() {
        hall8442(true, false, Response8442::Wait);
    }
    #[test]
    fn link8442_approach_retreat() {
        hall8442(true, false, Response8442::Replace);
    }
    #[test]
    fn link8442_first_step_stop() {
        hall8442(true, true, Response8442::Stop);
    }
    #[test]
    fn link8442_after_entry_wait() {
        hall8442(false, false, Response8442::Wait);
    }
    #[test]
    fn link8442_after_entry_stop() {
        hall8442(false, false, Response8442::Stop);
    }
    #[test]
    fn link8442_after_entry_replace() {
        hall8442(false, false, Response8442::Replace);
    }
    #[test]
    fn link8442_after_entry_clear_and_reverse() {
        hall8442(false, false, Response8442::Clear);
    }

    fn walk_driver(c: &mut Controller, start: Vec3) -> (Id, sim::controller::Driver) {
        use replica::bodies::{SkillShape, Want};
        let who = c
            .ids()
            .find(|&id| c.body(id).unwrap().pose.position == start)
            .unwrap();
        let driver = c
            .claim(
                who,
                &SkillShape {
                    name: n("souls:walk"),
                    claims: vec![Want::All(Class::Locomotion)],
                    blocks: vec![],
                    cancelled_by: vec![],
                },
            )
            .unwrap();
        (who, driver)
    }

    #[test]
    fn a_set_down_reserves_the_remaining_descent_after_the_first_sample() {
        descent(0);
    }
    #[test]
    fn a_release_aside_reserves_the_remaining_descent_before_the_turn_down() {
        descent(1_200_000);
    }

    fn descent(aside: i64) {
        use replica::pose::Mode;
        use sim::controller::Part as Control;
        let side = if aside == 0 { -1 } else { 1 };
        let start = Vec3::new(0, 0, aside + side * 435_000);
        let (mut e, mut tree, mut c, act) = fixture(Some(start), 400_000);
        let key = act.target.unwrap();
        let town = town(&e, &tree, &act);
        let (who, driver) = walk_driver(&mut c, start);
        use replica::kinds::sizes::Build;
        let short = Build {
            height_mm: 700,
            ..c.build(who).unwrap()
        };
        c.admit_height(who, short).unwrap();
        let held = e.carries.get_mut(&key).unwrap();
        // The held part's underside starts at 750 mm. A 700 mm body can
        // stand beneath it before lowering begins.
        held.load.half.y = 300_000;
        held.load.rest = 300_000;
        let t0 = 6_020_000;
        let ground = held.ground;
        if aside == 0 {
            let front = Vec3::new(1_500_000, 0, 0);
            let back = Vec3::new(-1_500_000, 0, 0);
            held.set_down(&tree, t0, ground, front, back, None, mint_id(300))
                .unwrap();
        } else {
            held.aside = Some([0, aside]);
            held.release(&tree, t0, ground, None, "souls:carry-blocked")
                .unwrap()
                .unwrap();
        }
        let t = t0 + 30_000;
        assert!(!held.lower(&mut tree, t, || unreachable!()).unwrap());
        let h = held.hoist.unwrap();
        let low = held.low(h.at).unwrap();
        assert!(low > short.height_mm * 1000);
        assert_eq!(h.to.0.z, aside);
        let edge = held.load.half.z + short.size.radius_mm() * 1000;
        assert!(side * (start.z - aside) > edge);
        let (_, band) = e.carried_loads(&tree, &c)[0].outline.unwrap();
        if aside == 0 {
            assert_eq!(low, 720_000);
            assert_eq!(band[0], h.floor);
        } else {
            use sim::controller::Joint;
            // Midway across, outside both endpoint footprints, the part
            // is still high. Only the shorter walker can go underneath it.
            assert!(band[0] > short.height_mm * 1000);
            let mut joint = e.joint(&tree, &town.versions);
            assert!(joint.crews(t + 50_000).is_empty());
            for (build, passes) in [(Build::STANDARD, false), (short, true)] {
                c.admit_height(who, build).unwrap();
                let step = [1_285_000, 1_255_000].map(|x| {
                    let mut m = *c.body(who).unwrap();
                    m.pose.position = Vec3::new(x, 0, aside / 2);
                    m
                });
                assert_eq!(joint.passes(&c, step), passes);
            }
        }
        let walk = |c: &mut Controller, e: &mut Engine, tree: &Tree, at, direction| {
            let v = Vec3::new(0, 0, direction * 600_000_i64);
            c.set(who, driver, Control::Velocity(v, Mode::Surface))
                .unwrap();
            let mut joint = e.joint(tree, &town.versions);
            let out = c.step_jointly(|_, _, _| Some(&town.surfaces), 50_000, at, 1, &mut joint);
            assert!(out.refused.is_empty());
            c.body(who).unwrap().pose.position
        };
        let at = t + 50_000;
        let entered = walk(&mut c, &mut e, &tree, at, -side);
        let held = e.carries.get_mut(&key).unwrap();
        assert!(!held.lower(&mut tree, at, || unreachable!()).unwrap());
        let next = held.low(held.hoist.unwrap().at).unwrap();
        if aside == 0 {
            assert!(next < short.height_mm * 1000);
        }
        assert_eq!(entered, start);
        let clear = walk(&mut c, &mut e, &tree, t + 100_000, side);
        assert!(side * (clear.z - start.z) > 0, "walker can go back out");
    }

    #[test]
    fn a_departed_side_cannot_cross_the_load_or_freeze_unrelated_walkers() {
        use replica::pose::Mode;
        use sim::controller::Part as Control;
        let mut results = Vec::new();
        for lowering in [false, true] {
            for near in [false, true] {
                let start = Vec3::new(if near { 0 } else { 3_000_000 }, 0, -435_000);
                let (mut e, tree, mut c, act) = fixture(Some(start), 400_000);
                let key = act.target.unwrap();
                let town = town(&e, &tree, &act);
                let (who, driver) = walk_driver(&mut c, start);
                let held = e.carries.get_mut(&key).unwrap();
                // A required side stays on the load's record across departure.
                // One is retired. The other may still walk after leaving.
                held.load.crew = 4;
                held.sides = vec![
                    (mint_id(301), [0, 600_000]),
                    (if near { who } else { mint_id(302) }, [0, -600_000]),
                ];
                let t = 6_000_000;
                if lowering {
                    held.release(&tree, t, held.ground, None, "souls:partner-left")
                        .unwrap()
                        .unwrap();
                } else {
                    e.kept.insert(key, ("souls:partner-left", None));
                }
                let v = Vec3::new(0, 0, 600_000);
                c.set(who, driver, Control::Velocity(v, Mode::Surface))
                    .unwrap();
                let mut joint = e.joint(&tree, &town.versions);
                let at = t + 50_000;
                let out = c.step_jointly(|_, _, _| Some(&town.surfaces), 50_000, at, 1, &mut joint);
                assert!(out.refused.is_empty());
                let after = c.body(who).unwrap().pose.position;
                results.push((
                    after.z - start.z,
                    e.carried_loads(&tree, &c)[0].carriers.len(),
                ));
            }
        }
        assert_eq!(results, [(30_000, 2), (0, 2), (30_000, 2), (0, 2)]);
    }

    #[test]
    fn a_walker_cannot_cross_a_waiting_load_when_no_crew_is_stepping() {
        for landing in [false, true] {
            for (x, clear) in [(0, false), (3_000_000, true)] {
                let at = Vec3::new(x, 0, -1_100_000);
                let goal = Vec3::new(x, 0, 1_100_000);
                let (mut e, mut tree, mut c, act) = fixture(Some(at), 400_000);
                let key = act.target.unwrap();
                let town = town(&e, &tree, &act);
                let who = c
                    .ids()
                    .find(|&id| c.body(id).unwrap().pose.position == at)
                    .unwrap();
                let ground = e.carries[&key].ground;
                if landing {
                    let mut held = e.carries.remove(&key).unwrap();
                    let (_, end) = held
                        .release(&tree, 6_000_000, ground, None, "souls:carry-blocked")
                        .unwrap()
                        .unwrap();
                    assert!(!held.lower(&mut tree, end - 1, || unreachable!()).unwrap());
                    e.activities.next = tree.next();
                    e.prepare_landing(&tree, key, held, end).unwrap();
                } else {
                    let held = e.carries.get_mut(&key).unwrap();
                    let (t, p, q) = *held.track.last().unwrap();
                    let mut earlier = p;
                    earlier.x -= 10_000;
                    held.track = vec![(t - 50_000, earlier, q), (t, p, q)];
                    let before = e.carried_loads(&tree, &c);
                    assert_eq!(before.len(), 1);
                    assert!(before[0].outline.is_some());
                    assert_ne!(before[0].velocity, Vec3::ZERO);
                    e.kept
                        .insert(key, ("souls:world-restarted", Some(((p, q), Some(0)))));
                    assert_eq!(e.carried_loads(&tree, &c)[0].velocity, Vec3::ZERO);
                    let held = e.carries.get_mut(&key).unwrap();
                    held.track.clear();
                    held.span = 0;
                    let after = e.carried_loads(&tree, &c);
                    assert_eq!(after.len(), 1);
                    assert_eq!(after[0].outline, before[0].outline);
                    assert_eq!(after[0].points, before[0].points);
                    assert_eq!(after[0].velocity, Vec3::ZERO);
                }
                c.carry(who, track(vec![at, goal], ground, 2_200_000))
                    .unwrap();
                let mut joint = e.joint(&tree, &town.versions);
                let out = c.step_jointly(
                    |_, _, _| Some(&town.surfaces),
                    1_000_000,
                    12_000_000,
                    1,
                    &mut joint,
                );
                assert!(out.refused.is_empty());
                assert_eq!(
                    c.body(who).unwrap().pose.position,
                    if clear { goal } else { at },
                    "landing={landing}, x={x}"
                );
            }
        }
    }

    #[test]
    fn a_second_crew_cannot_step_under_a_set_down_or_into_a_release_aside() {
        use sim::controller::Joint;
        for aside in [0, 1_200_000] {
            let start = Vec3::new(0, 0, aside + 435_000);
            let (mut e, mut tree, mut c, act) = fixture(Some(start), 400_000);
            let key = act.target.unwrap();
            let town = town(&e, &tree, &act);
            let who = c
                .ids()
                .find(|&id| c.body(id).unwrap().pose.position == start)
                .unwrap();
            let mut short = c.build(who).unwrap();
            short.height_mm = 700;
            c.admit_height(who, short).unwrap();
            let held = e.carries.get_mut(&key).unwrap();
            held.load.half.y = 300_000;
            held.load.rest = 300_000;
            let t0 = 6_020_000;
            let ground = held.ground;
            if aside == 0 {
                held.set_down(
                    &tree,
                    t0,
                    ground,
                    Vec3::new(1_500_000, 0, 0),
                    Vec3::new(-1_500_000, 0, 0),
                    None,
                    mint_id(300),
                )
                .unwrap();
            } else {
                held.aside = Some([0, aside]);
                held.release(&tree, t0, ground, None, "souls:carry-blocked")
                    .unwrap()
                    .unwrap();
            }
            let t = t0 + 30_000;
            assert!(!held.lower(&mut tree, t, || unreachable!()).unwrap());
            let h = held.hoist.unwrap();
            assert!(held.low(h.at).unwrap() > short.height_mm * 1000);
            assert_eq!(h.to.0.z, aside);
            let edge = held.load.half.z + short.size.radius_mm() * 1000;
            let mut joint = e.joint(&tree, &town.versions);
            assert!(joint.crews(t + 50_000).is_empty());
            let crosses = |from, z| {
                let path = |id| {
                    Some([from, z].map(|at| {
                        let mut m = *c.body(id).unwrap();
                        m.pose.position = Vec3::new(0, 0, at);
                        m
                    }))
                };
                super::super::carry_room::avoids(
                    &joint.loads,
                    mint_id(200),
                    &tree,
                    &c,
                    &path,
                    std::iter::once(who),
                )
            };
            // The next sample alone would allow both steps underneath.
            assert!(crosses(aside + edge + 35_000, aside + edge + 5_000));
            if aside > 0 {
                assert!(crosses(aside / 2, aside / 2 - 30_000));
            }
            assert!(!crosses(aside + edge + 5_000, aside + edge - 25_000));
        }
    }

    #[test]
    fn a_load_awaiting_landing_commit_only_blocks_a_nearby_crew() {
        use sim::controller::Joint;
        for (z, clear) in [(0, false), (5_000_000, true)] {
            let feet = Vec3::new(0, 0, z);
            let (mut e, mut tree, c, act) = fixture(Some(feet), 400_000);
            let key = act.target.unwrap();
            let town = town(&e, &tree, &act);
            let other = c
                .ids()
                .find(|&id| c.body(id).unwrap().pose.position == feet)
                .unwrap();
            // Lower on the live tree, then prepare the last transfer on its copy.
            let mut held = e.carries.remove(&key).unwrap();
            let ground = held.ground;
            let (_, end) = held
                .release(&tree, 6_000_000, ground, None, "souls:carry-blocked")
                .unwrap()
                .unwrap();
            assert!(!held.lower(&mut tree, end - 1, || unreachable!()).unwrap());
            e.activities.next = tree.next();
            e.prepare_landing(&tree, key, held, end).unwrap();
            assert!(e.carry_landings.contains_key(&key));
            let mut joint = e.joint(&tree, &town.versions);
            assert!(joint.crews(end).is_empty());
            assert_eq!(
                super::super::carry_room::avoids(
                    &joint.loads,
                    mint_id(200),
                    &tree,
                    &c,
                    &|id| Some([*c.body(id)?; 2]),
                    std::iter::once(other)
                ),
                clear
            );
        }
    }

    #[test]
    fn a_recovered_load_held_over_an_obstruction_only_blocks_a_nearby_crew() {
        use sim::controller::Joint;
        for (z, clear) in [(0, false), (5_000_000, true)] {
            let feet = Vec3::new(0, 0, z);
            let (mut e, tree, c, act) = fixture(Some(feet), 400_000);
            let key = act.target.unwrap();
            let town = town(&e, &tree, &act);
            let other = c
                .ids()
                .find(|&id| c.body(id).unwrap().pose.position == feet)
                .unwrap();
            // A restart keeps the loaded slot and a recovered pose, but no movement history.
            let held = e.carries.get_mut(&key).unwrap();
            let (_, p, q) = *held.track.last().unwrap();
            held.track.clear();
            assert!(held.hoist.is_none() && held.staged.is_none());
            e.kept
                .insert(key, ("souls:world-restarted", Some(((p, q), Some(0)))));
            let mut joint = e.joint(&tree, &town.versions);
            assert!(joint.crews(6_000_000).is_empty());
            assert_eq!(
                super::super::carry_room::avoids(
                    &joint.loads,
                    mint_id(200),
                    &tree,
                    &c,
                    &|id| Some([*c.body(id)?; 2]),
                    std::iter::once(other)
                ),
                clear
            );
        }
    }

    #[test]
    fn turn_refuses_body_and_material_passes_before_installing_tracks() {
        // Both are outside the old 315 mm arc guard. Only the load reaches the second one.
        for r in [1_360_000, 500_000] {
            let (mut e, mut tree, mut c, act) = fixture(Some(Vec3::new(r, 0, r)), 400_000);
            e.controller_tick = Some(125_000);
            let town = town(&e, &tree, &act);
            let before = tree.to_state();
            let bodies: Vec<_> = c.bodies().copied().collect();
            let error = e
                .turn_act(&mut tree, &mut c, &town, &act, 5_000_000)
                .expect_err("the turn is blocked before anyone starts");
            assert_eq!(error.name, "carry-turn-way-occupied");
            assert_eq!(tree.to_state(), before);
            assert_eq!(c.bodies().copied().collect::<Vec<_>>(), bodies);
            assert!(c.ids().all(|b| !c.carried(b)));
            assert!(e.out.is_empty());
        }
    }

    #[test]
    fn turn_clear_with_explicit_controller_duration_installs_tracks() {
        let (mut e, mut tree, mut c, act) = fixture(None, 400_000);
        e.controller_tick = Some(125_000);
        let town = town(&e, &tree, &act);
        e.turn_act(&mut tree, &mut c, &town, &act, 5_000_000)
            .expect("clear turn with actual duration");
        assert!(c.carried(act.body));
    }

    /// #7773, the read of cut 2h: a crew restored without its claims, its bodies in the world, is not refused a turn
    /// for want of them: the turn reads a body's family from the body itself. Only a body the controller does not have
    /// has none, and that one is refused before (`body is missing`).
    #[test]
    fn i7773_a_crew_that_holds_no_claims_turns_its_load() {
        let (mut e, mut tree, mut c, act) = fixture(None, 400_000);
        e.controller_tick = Some(125_000);
        let town = town(&e, &tree, &act);
        let crew: Vec<Id> = e
            .activities
            .members(act.target.unwrap())
            .unwrap()
            .iter()
            .map(|m| m.body)
            .collect();
        for &b in &crew {
            let held: Vec<_> = c.claims(b).unwrap().running().keys().copied().collect();
            println!("i7773: {} held {} claim(s)", show(b), held.len());
            for d in held {
                c.release(b, d).unwrap();
            }
            assert!(c.claims(b).unwrap().running().is_empty());
        }
        e.turn_act(&mut tree, &mut c, &town, &act, 5_000_000)
            .expect("a crew with no claims turns");
        assert!(crew.iter().all(|b| c.carried(*b)));
        let gone = mint_id(9_999);
        assert!(c.body(gone).is_none() && c.claims(gone).is_none());
        let track = track(vec![Vec3::new(1, 0, 1)], crew[0], 1_000);
        let r = check_track_support(&c, gone, &track, &town, 125_000, 0).unwrap_err();
        assert!(r.detail.contains("body is missing"), "{r:?}");
    }

    fn rectangle(x0: i32, z0: i32, x1: i32, z1: i32) -> Piece {
        let vertices = vec![[x0, 0, z0], [x1, 0, z0], [x1, 0, z1], [x0, 0, z1]];
        Piece {
            outline: vec![vertices.clone()],
            vertices,
            triangles: vec![[0, 2, 1], [0, 3, 2]],
            ground: sim::gaits::Ground::Dry,
        }
    }

    pub(in crate::engine) fn town(e: &Engine, tree: &Tree, act: &Act) -> Town {
        let ground = e.carries[&act.target.unwrap()].ground;
        let mut town = Town::new(
            tree.frozen(),
            ground,
            sim::links::Doors::new(e.header.clone(), e.rules.clone(), tree.next()),
        )
        .unwrap();
        town.surfaces.insert(
            ground,
            Surface::new(ground, vec![rectangle(-20_000, -20_000, 20_000, 20_000)]),
        );
        town
    }

    fn ridge(ground: Id, later: bool) -> Surface {
        // The preserved 009e witness: 10mm crest inside the first ~39mm Turn chord.
        let strips = if later {
            // Start strictly in the flat strip: the first carrier must complete its
            // positive-z preview before the second crosses the negative-z crest.
            vec![(-20_000, 0), (-39, 0), (-20, 10), (-1, 0), (20_000, 0)]
        } else {
            vec![(-20_000, 0), (0, 0), (20, 10), (39, 0), (20_000, 0)]
        };
        let vertices: Vec<_> = strips
            .iter()
            .flat_map(|&(z, y)| [[-20_000, y, z], [20_000, y, z]])
            .collect();
        let triangles = (0..strips.len() - 1)
            .flat_map(|i| {
                let a = (i * 2) as u32;
                [[a, a + 2, a + 1], [a + 1, a + 2, a + 3]]
            })
            .collect();
        Surface::new(
            ground,
            vec![Piece {
                outline: vec![vec![vertices[0], vertices[1], vertices[9], vertices[8]]],
                vertices,
                triangles,
                ground: sim::gaits::Ground::Dry,
            }],
        )
    }

    fn assert_atomic_support_refusal(later: bool) {
        let (mut e, mut tree, mut c, act) = fixture(None, 400_000);
        e.controller_tick = Some(50_000);
        let mut town = town(&e, &tree, &act);
        let ground = e.carries[&act.target.unwrap()].ground;
        town.surfaces.insert(ground, ridge(ground, later));
        let floor = &town.surfaces[&ground];
        let body = if later {
            e.activities.members(act.target.unwrap()).unwrap()[1].body
        } else {
            act.body
        };
        let moved = *c.body(body).unwrap();
        let z = if later { -20_000 } else { 20_000 };
        assert_eq!(
            floor
                .place(
                    body,
                    moved.pose.frame,
                    Vec3::new(moved.pose.position.x, 0, z),
                    Quat::IDENTITY
                )
                .unwrap()
                .pose
                .position
                .y,
            10_000,
            "actual Town has the preserved crest"
        );
        let end = turned(moved.pose.position, Vec3::ZERO, -RATE).unwrap();
        let footing = floor
            .place(body, moved.pose.frame, moved.pose.position, Quat::IDENTITY)
            .unwrap();
        let probe = Controller::probe(
            floor,
            &footing,
            replica::pose::ControllerInput {
                velocity: end.minus(moved.pose.position).unwrap(),
                mode: replica::pose::Mode::Surface,
            },
            1_000_000,
            5_000_000,
        )
        .unwrap();
        assert_eq!(
            probe.pose.position, end,
            "endpoint probe misses the interior ridge"
        );
        e.led.insert(
            act.target.unwrap(),
            super::super::Led {
                front: act.body,
                walk: act.id,
                turn: None,
                from: 0,
                goal: None,
                out: 0,
                out_from: 0,
            },
        );
        let before = tree.to_state();
        let bases: Vec<_> = c.ids().map(|b| c.build_basis(b).unwrap()).collect();
        let stream = e.activities.stream.clone();
        let out = e.out.clone();
        let led = e.led.clone();
        let carry_track = e.carries[&act.target.unwrap()].track.clone();
        let error = e
            .turn_act(&mut tree, &mut c, &town, &act, 5_000_000)
            .expect_err("actual carrier track crosses the ridge");
        assert_eq!(error.name, "carry-turn-blocked");
        assert!(
            error.detail.starts_with(&format!("{}:", show(body))),
            "{error:?}"
        );
        assert_eq!(tree.to_state(), before);
        assert_eq!(
            c.ids()
                .map(|b| c.build_basis(b).unwrap())
                .collect::<Vec<_>>(),
            bases
        );
        assert_eq!(e.activities.stream, stream);
        assert_eq!(e.out, out);
        assert_eq!(e.led, led);
        assert_eq!(e.carries[&act.target.unwrap()].track, carry_track);
    }

    #[test]
    fn support_ridge_between_supported_chord_endpoints_refuses_before_tracks() {
        assert_atomic_support_refusal(false);
    }

    #[test]
    fn support_later_carrier_ridge_keeps_all_live_state() {
        assert_atomic_support_refusal(true);
    }

    fn controller_on(c: &Controller, body: Id, floor: &Surface, at: Vec3) -> Controller {
        let mut preview = Controller::new();
        let old = c.body(body).unwrap();
        preview
            .add_built(
                c.claims(body).unwrap().family().clone(),
                floor
                    .place_built(
                        body,
                        old.pose.frame,
                        at,
                        old.pose.orientation,
                        c.build(body).unwrap(),
                    )
                    .unwrap(),
                c.build(body).unwrap(),
            )
            .unwrap();
        preview
    }

    fn track(line: Vec<Vec3>, ground: Id, speed: i64) -> Track {
        Track {
            link: None,
            line,
            speed,
            to: ground,
            arrive: None,
            hold: false,
        }
    }

    #[test]
    fn support_rounded_partial_controller_endpoint_is_certified() {
        let (e, tree, c, act) = fixture(None, 400_000);
        let mut town = town(&e, &tree, &act);
        let ground = c.body(act.body).unwrap().pose.frame.node;
        let vertices = vec![[0, 0, 0], [10_000, 0, 20_000], [10_000, 0, -10_000]];
        let floor = Surface::new(
            ground,
            vec![Piece {
                outline: vec![vertices.clone()],
                vertices,
                triangles: vec![[0, 1, 2]],
                ground: sim::gaits::Ground::Dry,
            }],
        );
        let c = controller_on(&c, act.body, &floor, Vec3::ZERO);
        let end = Vec3::new(1001, 0, 2002);
        floor
            .check_level_chord(c.body(act.body).unwrap(), end)
            .expect("the authored segment follows the supported z=2x boundary");
        town.surfaces.insert(ground, floor);
        let track = track(vec![end], ground, 8008);
        let mut actual = controller_on(&c, act.body, &town.surfaces[&ground], Vec3::ZERO);
        actual.carry_on(act.body, track.clone()).unwrap();
        assert!(actual.step(&town.surfaces, 125_000, 0).refused.is_empty());
        assert!(actual.carried(act.body), "a partial step");
        assert_eq!(
            actual.body(act.body).unwrap().pose.position,
            Vec3::new(447, 0, 895)
        );
        assert_eq!(
            check_track_support(&c, act.body, &track, &town, 125_000, 0)
                .expect_err("rounded endpoint lies 1um outside supported boundary")
                .name,
            "carry-turn-blocked"
        );
    }

    #[test]
    fn support_actual_tick_crossing_multiple_corners_checks_its_chord() {
        let (e, tree, c, act) = fixture(None, 400_000);
        let mut town = town(&e, &tree, &act);
        let ground = c.body(act.body).unwrap().pose.frame.node;
        // One connected, shared-edge mesh: each authored leg stays in its 2mm corridor.
        let vertices = vec![
            [-1, 0, -1],
            [19, 0, -1],
            [21, 0, -1],
            [21, 0, 1],
            [21, 0, 19],
            [41, 0, 19],
            [41, 0, 21],
            [21, 0, 21],
            [19, 0, 21],
            [19, 0, 19],
            [19, 0, 1],
            [-1, 0, 1],
        ];
        let floor = Surface::new(
            ground,
            vec![Piece {
                outline: vec![vertices.clone()],
                vertices,
                triangles: vec![
                    [0, 10, 1],
                    [0, 11, 10],
                    [1, 3, 2],
                    [1, 10, 3],
                    [10, 4, 3],
                    [10, 9, 4],
                    [9, 7, 4],
                    [9, 8, 7],
                    [4, 6, 5],
                    [4, 7, 6],
                ],
                ground: sim::gaits::Ground::Dry,
            }],
        );
        let c = controller_on(&c, act.body, &floor, Vec3::ZERO);
        let line = vec![
            Vec3::new(20_000, 0, 0),
            Vec3::new(20_000, 0, 20_000),
            Vec3::new(40_000, 0, 20_000),
        ];
        let mut from = Vec3::ZERO;
        for end in &line {
            let footing = floor
                .place(
                    act.body,
                    c.body(act.body).unwrap().pose.frame,
                    from,
                    Quat::IDENTITY,
                )
                .unwrap();
            floor
                .check_level_chord(&footing, *end)
                .expect("each authored segment is continuously supported");
            from = *end;
        }
        town.surfaces.insert(ground, floor);
        let track = track(line, ground, 480_000);
        let mut actual = controller_on(&c, act.body, &town.surfaces[&ground], Vec3::ZERO);
        actual.carry_on(act.body, track.clone()).unwrap();
        assert!(actual.step(&town.surfaces, 125_000, 0).refused.is_empty());
        assert!(
            !actual.carried(act.body),
            "real tick crossed both corners and landed"
        );
        assert_eq!(
            actual.body(act.body).unwrap().pose.position,
            Vec3::new(40_000, 0, 20_000)
        );
        assert_eq!(
            check_track_support(&c, act.body, &track, &town, 125_000, 0)
                .expect_err("actual integer chord cuts across unsupported space")
                .name,
            "carry-turn-blocked"
        );
    }

    #[test]
    fn support_clear_turn_executes_to_exact_supported_final_placement() {
        clear_turn(0);
    }

    #[test]
    fn support_clear_turn_keeps_the_floating_carrier_at_its_height_throughout() {
        clear_turn(1450);
    }

    fn clear_turn(hover_mm: i64) {
        let (mut e, mut tree, mut c, act) = fixture_with_hover(None, 400_000, hover_mm);
        assert_eq!(c.body(act.body).unwrap().pose.position.y, hover_mm * 1000);
        e.controller_tick = Some(125_000);
        let town = town(&e, &tree, &act);
        let initial: Vec<_> = e
            .activities
            .members(act.target.unwrap())
            .unwrap()
            .iter()
            .map(|m| *c.body(m.body).unwrap())
            .collect();
        e.turn_act(&mut tree, &mut c, &town, &act, 5_000_000)
            .unwrap();
        let mut now = 5_000_000;
        while initial.iter().any(|b| c.carried(b.id)) {
            assert!(c.step(&town.surfaces, 125_000, now).refused.is_empty());
            for before in &initial {
                let after = c.body(before.id).unwrap();
                assert_eq!(after.pose.position.y, before.pose.position.y);
                assert_eq!(after.pose.support, before.pose.support);
            }
            now += 125_000;
            assert!(now < 15_000_000, "finite quarter turn");
        }
        for before in initial {
            let after = c.body(before.id).unwrap();
            assert_eq!(
                after.pose.position,
                turned(before.pose.position, Vec3::ZERO, -90_000).unwrap()
            );
            assert_eq!(after.pose.frame, before.pose.frame);
            assert_eq!(after.pose.support, before.pose.support);
        }
    }
    #[test]
    fn support_zero_progress_refuses_finitely() {
        let (e, tree, c, act) = fixture(None, 400_000);
        let town = town(&e, &tree, &act);
        let moved = c.body(act.body).unwrap();
        let end = Vec3::new(moved.pose.position.x + 1_000, 0, moved.pose.position.z);
        let track = track(vec![end], moved.pose.frame.node, 1);
        assert_eq!(
            check_track_support(&c, act.body, &track, &town, 125_000, 0)
                .expect_err("rounded reach is zero and cannot complete this track")
                .name,
            "carry-turn-blocked"
        );
    }

    #[test]
    fn support_missing_admitted_size_bank_refuses() {
        let (e, tree, original, act) = fixture(None, 400_000);
        let town = town(&e, &tree, &act);
        let moved = *original.body(act.body).unwrap();
        let mut c = Controller::new();
        c.add_built(
            original.claims(act.body).unwrap().family().clone(),
            moved,
            replica::kinds::sizes::Build {
                size: replica::kinds::sizes::Size::Large,
                ..original.build(act.body).unwrap()
            },
        )
        .unwrap();
        let end = Vec3::new(moved.pose.position.x + 1_000, 0, moved.pose.position.z);
        let track = track(vec![end], moved.pose.frame.node, 1_000);
        assert_eq!(
            check_track_support(&c, act.body, &track, &town, 125_000, 0)
                .expect_err("a standard-class surface cannot certify the admitted large body")
                .name,
            "carry-turn-blocked"
        );
    }
}

#[cfg(test)]
mod room_tests {
    use super::*;

    /// #6502: `near_chord` measures a stranger against a segment of a carrier's way round, exactly: strictly within the
    /// room is near, at the room or beyond is not; past an end it measures to that end.
    #[test]
    fn a_body_near_a_carriers_way_round_is_near_and_one_at_the_room_is_not() {
        let (a, b) = (Vec3::new(0, 0, 0), Vec3::new(1_000_000, 0, 0));
        let r = LANDING_ROOM;
        assert!(near_chord(a, b, Vec3::new(500_000, 0, r - 1), r));
        assert!(!near_chord(a, b, Vec3::new(500_000, 0, r), r));
        assert!(near_chord(a, b, Vec3::new(-r + 1, 0, 0), r));
        assert!(!near_chord(a, b, Vec3::new(-r, 0, 0), r));
        assert!(near_chord(a, b, Vec3::new(1_000_000 + r - 1, 0, 0), r));
        assert!(!near_chord(a, b, Vec3::new(1_000_000, 0, r + 1), r));
        // A step of nothing measures to its point.
        assert!(near_chord(a, a, Vec3::new(0, 0, r - 1), r));
        assert!(!near_chord(a, a, Vec3::new(0, 0, r), r));
        // Far, but not too far to square, is not near; too far to square counts as near.
        assert!(!near_chord(a, b, Vec3::new(i64::MAX, 0, i64::MAX), r));
        let min = Vec3::new(i64::MIN, 0, i64::MIN);
        assert!(near_chord(min, min, Vec3::new(i64::MAX, 0, i64::MAX), r));
    }
}
