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
//!   geometry at any tick of the turn (naming where), or a carrier's arc would take its body into it (naming it), or
//!   a carrier's actual chord passes within [`LANDING_ROOM`] of a body outside the crew (#5851, naming both), or a
//!   member keeps no hold on the load (#5851). `part.grip-out-of-reach` when a retained contact would be more than
//!   [`GRIP_REACH`] from its carrier's feet on the plan at any previewed controller step of the turn (#5851).
//! - **Words.** `souls:carry-track` `souls:turn` with the turn's start and end.

use replica::effects::{Actor, Cause};
use replica::ids::Id;
use replica::pose::{Quat, Vec3};
use replica::time::Micros;
use replica::tree::Tree;
use replica::world_model::show;
use sim::activity::carry::{Carry, Fixed, GRIP_REACH, HOIST_TICK, outline};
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

/// Read-only admission for the exact movement the existing controller will return: where the body stands, then where
/// each previewed controller step leaves it.
fn check_track_support(
    c: &Controller,
    body: Id,
    track: &Track,
    town: &Town,
    dt: Micros,
    now: Micros,
) -> R<Vec<Vec3>> {
    let blocked = |why: &str| refusal("carry-turn-blocked", format!("{}: {why}", show(body)));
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
    let mut path = vec![moved.pose.position];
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
        if after.pose.frame != before.pose.frame || after.pose.support != before.pose.support {
            return Err(blocked("track changed frame or support"));
        }
        floor
            .check_level_chord(&footing, after.pose.position)
            .map_err(|r| blocked(r.name))?;
        path.push(after.pose.position);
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
    Ok(path)
}

/// Whether the plan segment from `a` to `b` comes strictly within `room` of `p`, exactly in integers. A distance too
/// large to square counts as near.
fn near_chord(a: Vec3, b: Vec3, p: Vec3, room: i64) -> bool {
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

/// `carry-turn-blocked` when a carrier's actual chord, `paths` (each carrier's previewed controller positions from
/// where it stands, [`check_track_support`]), passes within [`LANDING_ROOM`] of a body outside the crew on the crew's
/// `ground` (#5851): the room the controller keeps between a body it lands and one that stands. Every such body
/// counts where it is now, still, walking or carried.
fn check_turn_room(c: &Controller, ground: Id, paths: &[(Id, Vec<Vec3>)]) -> R<()> {
    for other in c.ids() {
        if paths.iter().any(|(b, _)| *b == other) {
            continue;
        }
        let (on, p) = stands(c, other)?;
        if on != ground {
            continue;
        }
        for (body, path) in paths {
            if let Some(w) = path
                .windows(2)
                .find(|w| near_chord(w[0], w[1], p, LANDING_ROOM))
            {
                return Err(refusal(
                    "carry-turn-blocked",
                    format!(
                        "{}'s way round the load, at ({}, {}) mm, passes within {} mm of {}; next: turn it once the \
                         way is clear, or carry it to open ground",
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

/// `carry-turn-blocked` when a carrier of `paths` keeps no hold on the load, and `part.grip-out-of-reach` when one of
/// its retained contacts would be more than [`GRIP_REACH`] from its feet on the plan at any previewed controller step
/// of the turn (#5851): the crew's node where the carry's own step puts it between its front and back at that step
/// ([`Carry::node_at`]), each carrier where its preview has it (`paths`, in crew order, front first, then back).
fn check_turn_contacts(
    tree: &Tree,
    carry: &Carry,
    activity: Id,
    paths: &[(Id, Vec<Vec3>)],
) -> R<()> {
    let blocked = |why: String| refusal("carry-turn-blocked", why);
    let pose = |e| refusal("part-pose", format!("{e:?}"));
    let holds = super::holds_on(tree, activity);
    let mut contacts = Vec::with_capacity(paths.len());
    for (body, _) in paths {
        let hold = holds
            .as_ref()
            .and_then(|h| h.holds.iter().find(|h| h.body == *body))
            .ok_or_else(|| {
                blocked(format!(
                    "{} keeps no hold on the load; next: take its grip, then turn",
                    show(*body)
                ))
            })?;
        contacts.push(hold.hands);
    }
    // The load's place in the crew's node, as `Engine::reaches` reads it.
    let load = holds
        .as_ref()
        .and_then(|h| tree.handle(h.load))
        .and_then(|n| tree.node(n))
        .filter(|n| n.parent() == Some(activity))
        .and_then(|n| n.place())
        .ok_or_else(|| blocked(format!("{} holds no load in its slot", show(activity))))?;
    let [(_, front), (_, back), ..] = paths else {
        return Err(blocked(format!(
            "{} has no front and back to turn it",
            show(activity)
        )));
    };
    let at = |path: &[Vec3], k: usize| {
        path.get(k)
            .or(path.last())
            .copied()
            .ok_or_else(|| blocked("a carrier's preview is empty".into()))
    };
    let steps = paths.iter().map(|(_, p)| p.len()).max().unwrap_or(0);
    for k in 0..steps {
        let node = carry.node_at(at(front, k)?, at(back, k)?)?;
        for ((body, path), hands) in paths.iter().zip(&contacts) {
            let feet = at(path, k)?;
            for hand in hands {
                let h = load.orientation.rotate(*hand).map_err(pose)?;
                let h = Vec3::new(
                    load.position.x + h.x,
                    load.position.y + h.y,
                    load.position.z + h.z,
                );
                let g = node.1.rotate(h).map_err(pose)?;
                let (dx, dz) = (
                    i128::from(node.0.x + g.x - feet.x),
                    i128::from(node.0.z + g.z - feet.z),
                );
                let off = (dx * dx + dz * dz).isqrt();
                if off > i128::from(GRIP_REACH) {
                    return Err(refusal(
                        "part.grip-out-of-reach",
                        format!(
                            "{} would stand {} mm from its grip at step {} of the turn; at most {} mm; next: take \
                             its grip again, then turn",
                            show(*body),
                            off / 1000,
                            k,
                            GRIP_REACH / 1000
                        ),
                    ));
                }
            }
        }
    }
    Ok(())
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
        if self.controller_tick.is_none_or(|tick| tick <= 0) {
            return Err(refusal(
                "carry-turn-duration",
                "the actual controller step duration must be known and positive",
            ));
        }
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
        let mut paths = Vec::new();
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
                line.push(p);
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
            let path =
                check_track_support(c, *body, &track, town, self.controller_tick.unwrap(), now)?;
            walks.push((*body, track));
            paths.push((*body, path));
        }
        // #5851: every carrier's actual chord against the bodies outside the crew, and the crew's retained contacts
        // at every step of it, before anything is installed.
        check_turn_room(c, ground, &paths)?;
        check_turn_contacts(tree, carry, activity, &paths)?;
        // Reserve enough installation identities before changing any carrier's movement.
        c.check_activity_track_capacity(walks.len())?;
        // A walk the front led is over: the world walks every carrier now.
        self.led.remove(&activity);
        for (body, track) in walks {
            if let Err(e) = c.carry_for_activity(body, activity, track) {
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
pub(crate) mod duration_tests {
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

    fn fixture(stranger: Option<Vec3>, reach: i64) -> (Engine, Tree, Controller, Act) {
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
            Vec3::new(1_500_000, 0, 0),
            Vec3::new(-1_500_000, 0, 0),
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
            .chain([(board, BOARD, Vec3::ZERO)])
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
            [20_000, 0, 20_000],
            [-20_000, 0, 20_000],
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
            c.add(
                humanoid(),
                floor.place(*b, pose(at).frame, at, Quat::IDENTITY).unwrap(),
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
                (Vec3::ZERO, Quat::IDENTITY),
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

    #[test]
    fn turn_missing_controller_duration_refuses_before_tracks() {
        refused_duration(None);
    }

    #[test]
    fn turn_zero_controller_duration_refuses_before_tracks() {
        refused_duration(Some(0));
    }

    #[test]
    fn turn_negative_controller_duration_refuses_before_tracks() {
        refused_duration(Some(-1));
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

    #[test]
    fn turn_clear_with_explicit_controller_duration_installs_tracks() {
        let (mut e, mut tree, mut c, act) = fixture(None, 400_000);
        e.controller_tick = Some(125_000);
        let town = town(&e, &tree, &act);
        e.turn_act(&mut tree, &mut c, &town, &act, 5_000_000)
            .expect("clear turn with actual duration");
        assert!(c.carried(act.body));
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

    fn town(e: &Engine, tree: &Tree, act: &Act) -> Town {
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
        let (mut e, mut tree, mut c, act) = fixture(None, 400_000);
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

    /// The Turn `act` on the fixture is refused `name` before anything is installed or said (#5851).
    fn refused_without_motion(
        (mut e, mut tree, mut c, act): (Engine, Tree, Controller, Act),
        name: &str,
    ) {
        e.controller_tick = Some(125_000);
        let town = town(&e, &tree, &act);
        let before = tree.to_state();
        let bodies: Vec<_> = c.bodies().copied().collect();
        let bases: Vec<_> = c.ids().map(|b| c.build_basis(b).unwrap()).collect();
        let stream = e.activities.stream.clone();
        let out = e.out.clone();
        let led = e.led.clone();
        let carry_track = e.carries[&act.target.unwrap()].track.clone();
        let result = e.turn_act(&mut tree, &mut c, &town, &act, 5_000_000);
        let carried: Vec<_> = c.ids().filter(|b| c.carried(*b)).collect();
        assert_eq!(
            result
                .map(|()| format!("admitted, carried bodies {carried:?}"))
                .expect_err("unsafe turn refused")
                .name,
            name
        );
        assert_eq!(
            tree.to_state(),
            before,
            "load, contacts and events stay unchanged"
        );
        assert_eq!(c.bodies().copied().collect::<Vec<_>>(), bodies);
        assert_eq!(
            c.ids()
                .map(|b| c.build_basis(b).unwrap())
                .collect::<Vec<_>>(),
            bases
        );
        assert!(carried.is_empty(), "no partial track installation");
        assert_eq!(e.activities.stream, stream);
        assert_eq!(e.out, out, "no success event");
        assert_eq!(e.led, led);
        assert_eq!(e.carries[&act.target.unwrap()].track, carry_track);
    }

    #[test]
    fn stranger_on_carrier_chord_refuses_before_tracks() {
        // On the front carrier's 1.5 m arc, 45 degrees into the quarter turn toward +z.
        refused_without_motion(
            fixture(Some(Vec3::new(1_060_660, 0, 1_060_660)), 400_000),
            "carry-turn-blocked",
        );
    }

    #[test]
    fn retained_contact_outside_boundary_refuses_before_tracks() {
        // Each carrier's retained contact is 700.001 mm from its feet on the plan.
        refused_without_motion(fixture(None, 700_001), "part.grip-out-of-reach");
    }

    #[test]
    fn missing_retained_contacts_refuses_before_tracks() {
        let (mut e, mut tree, c, act) = fixture(None, 400_000);
        let activity = act.target.unwrap();
        let mut holds = super::super::holds_on(&tree, activity).unwrap();
        holds.holds.clear();
        e.activities.next = tree.next();
        e.activities
            .carry_grips(
                &mut tree,
                activity,
                &holds,
                (5_000_000, Actor::World, Cause::World),
            )
            .unwrap();
        e.activities.stream.clear();
        assert!(
            super::super::holds_on(&tree, activity)
                .unwrap()
                .holds
                .is_empty()
        );
        refused_without_motion((e, tree, c, act), "carry-turn-blocked");
    }
}

#[cfg(test)]
mod admission_tests {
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

    fn fixture(stranger: Option<Vec3>, reach: i64) -> (Engine, Tree, Controller, Act) {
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
            Vec3::new(1_500_000, 0, 0),
            Vec3::new(-1_500_000, 0, 0),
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
            .chain([(board, BOARD, Vec3::ZERO)])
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
            [20_000, 0, 20_000],
            [-20_000, 0, 20_000],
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
            c.add(
                humanoid(),
                floor.place(*b, pose(at).frame, at, Quat::IDENTITY).unwrap(),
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
                (Vec3::ZERO, Quat::IDENTITY),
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
        // The fixture has already applied its lift and settled sample to this tree.
        // Do not replay those setup parts when the real engine next ticks.
        carry.log.parts.clear();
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

    fn flush(e: &mut Engine, tree: &mut Tree) {
        for mut effect in std::mem::take(&mut e.out) {
            effect.envelope.sequence = tree.next();
            tree.apply(
                &e.header,
                &Part::of_effects(e.header.hash().to_bytes(), vec![effect]).unwrap(),
            )
            .unwrap();
        }
    }

    #[test]
    fn nonfinal_leave_during_actual_turn_releases_walking_without_losing_support() {
        use crate::bodies::{Asked, Bodies};
        use sim::links::Doors;
        use sim::slots::Slots;
        use sim::walk::town::Town;
        let (mut e, mut tree, mut c, turn) = fixture(None, 400_000);
        const DT: Micros = 1_000;
        e.controller_tick = Some(DT);
        let activity = turn.target.unwrap();
        let ground = c.body(turn.body).unwrap().pose.frame.node;
        let town = Town::new(
            tree.frozen(),
            ground,
            Doors::new(e.header.clone(), e.rules.clone(), tree.next()),
        )
        .unwrap();
        let mut slots = Slots::new();
        e.activities.stream.clear();
        assert!(
            c.ids().all(|body| !c.carried(body)),
            "no fixture-installed track"
        );
        e.act(&tree, &mut c, &mut slots, &town, &turn, 5_000_000)
            .expect("actual clear Turn admitted");
        flush(&mut e, &mut tree);
        assert!(c.carried(turn.body));
        assert!(c.step(&town.surfaces, DT, 5_001_000).refused.is_empty());
        e.tick(&tree, &mut c, &mut slots, &town, 5_001_000);
        flush(&mut e, &mut tree);
        // Track's fields are private in BuildBasis; its existing debug snapshot lets this
        // diagnostic count the actual remaining vertices without a new controller API.
        let basis = format!("{:?}", c.build_basis(turn.body).unwrap());
        let line = basis
            .split("line: [")
            .nth(1)
            .unwrap()
            .split("], speed:")
            .next()
            .unwrap();
        let remaining = line.matches("Vec3 {").count();
        assert_eq!(remaining, 60, "preserve the actual admitted Turn witness");
        let before = c.body(turn.body).unwrap().pose;
        let on = &town.surfaces[&ground];
        let supported = on
            .place_built(
                turn.body,
                before.frame,
                before.position,
                before.orientation,
                c.build(turn.body).unwrap(),
            )
            .unwrap();
        assert_eq!(supported.pose, before, "current body is exactly supported");
        let holds = super::super::holds_on(&tree, activity).unwrap();
        assert_eq!(holds.holds.len(), 2);
        let partner = holds
            .holds
            .iter()
            .find(|h| h.body != turn.body)
            .unwrap()
            .body;
        let node = tree
            .node(tree.handle(activity).unwrap())
            .unwrap()
            .place()
            .unwrap();
        let reaches = e.reaches(&tree, &c, &slots, activity);
        assert_eq!(
            reaches.len(),
            2,
            "both current physical contacts are readable"
        );
        crate::assembly::out_of_reach(&reaches, (node.position, node.orientation)).unwrap();
        let load_before = tree.node(tree.handle(holds.load).unwrap()).unwrap().place();
        let leave = Act {
            id: mint_id(200),
            verb: super::super::Verb::Leave,
            params: BTreeMap::new(),
            ..turn.clone()
        };
        e.act(&tree, &mut c, &mut slots, &town, &leave, 5_001_001)
            .expect("nonfinal Leave accepted");
        flush(&mut e, &mut tree);
        assert_eq!(
            c.body(turn.body).unwrap().pose,
            before,
            "departure does not move or change support"
        );
        assert!(
            !e.activities
                .members(activity)
                .unwrap()
                .iter()
                .any(|m| m.body == turn.body)
        );
        let after_holds = super::super::holds_on(&tree, activity).unwrap();
        assert_eq!(after_holds.holds.len(), 1);
        assert_eq!(after_holds.holds[0].body, partner);
        assert_eq!(
            tree.node(tree.handle(holds.load).unwrap()).unwrap().place(),
            load_before,
            "load remains at its supported departure pose"
        );
        assert!(
            e.carries.get(&activity).is_some_and(Carry::lowering),
            "remaining holder supports safe lowering"
        );
        // The final real holder's Leave is pending while lowering. Its preflight
        // must not consume the track before membership actually departs.
        let remaining_soul = e.activities.members(activity).unwrap()[0].soul;
        let final_leave = Act {
            id: mint_id(202),
            body: partner,
            soul: remaining_soul,
            ..leave
        };
        let partner_before = *c.body(partner).unwrap();
        e.act(&tree, &mut c, &mut slots, &town, &final_leave, 5_001_002)
            .unwrap();
        flush(&mut e, &mut tree);
        assert!(
            c.carried(partner),
            "pending final Leave retains the holder's movement"
        );
        assert_eq!(c.body(partner).unwrap(), &partner_before);
        assert_eq!(e.activities.members(activity).unwrap().len(), 1);
        assert_eq!(
            super::super::holds_on(&tree, activity).unwrap().holds[0].body,
            partner
        );
        let was_carried = c.carried(turn.body);
        // Exercise the ordinary form's committed Walk path with the SAME controller,
        // including its current track and claims; never reconstruct the departing body.
        let goal = Vec3::new(before.position.x + 1_000_000, 0, before.position.z);
        let mut bodies = Bodies::new(town, DT).unwrap();
        bodies.runner.controller = c;
        bodies.runner.now = 5_001_001;
        let walk_id = mint_id(201);
        let started = bodies.start(vec![(
            walk_id,
            Asked {
                body: turn.body,
                actor: Actor::Soul(turn.soul),
                ask: replica::move_check::ask("walk", Some(ground), Some(Ok(goal)), None).unwrap(),
                fallbacks: vec![],
            },
        )]);
        assert_eq!(started.len(), 1);
        started[0].1.as_ref().expect("ordinary Walk starts");
        let mut done = None;
        for _ in 0..5_000 {
            let now = bodies.runner.now + DT;
            done = bodies
                .step(now)
                .into_iter()
                .find(|(id, _)| *id == walk_id)
                .map(|(_, r)| r);
            if done.is_some() {
                break;
            }
            std::thread::yield_now();
        }
        let after = bodies.runner.controller.body(turn.body).unwrap().pose;
        let walked = done == Some(Ok(()))
            && (after.position.x - goal.x).abs() <= skills::route::AT_SPOT
            && (after.position.z - goal.z).abs() <= skills::route::AT_SPOT;
        eprintln!(
            "real Turn departure: remaining_vertices={remaining}, still_carried={was_carried}, ordinary_walk={walked}, before={:?}, after={:?}",
            before.position, after.position
        );
        assert!(
            !was_carried && walked,
            "accepted nonfinal Leave must release its actual Turn track and allow ordinary Walk"
        );
    }
}
