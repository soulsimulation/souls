//! A standing holder keeps both hands on the part while rounding its end.
//! Check the actual supported steps again as the world takes them.
use super::ByRevision;
use super::{Engine, carry_room, fixed_seated, holds_on, root_at, stance_reaches, stands, turning};
use replica::ids::Id;
use replica::kinds::sizes::Build;
use replica::pose::{Quat, Vec3};
use replica::time::Micros;
use replica::tree::Tree;
use sim::activity::carry::{Fixed, grips};
use sim::controller::{Controller, Track};
use sim::ground::scene::{Xform, slot_point, xform_to};
use sim::mover::Body;
use sim::walk::town::Town;
use std::collections::BTreeMap;

fn inverse(x: Xform, p: Vec3) -> Option<Vec3> {
    let [w, i, j, k] = x.rot.parts();
    let inv = Quat::new(w, -i, -j, -k)
        .or_else(|_| Quat::new(-w, i, j, k))
        .ok()?;
    inv.rotate(p.minus(x.pos).ok()?).ok()
}

fn part_pose(tree: &Tree, part: Id, ground: Id) -> Option<Xform> {
    xform_to(tree, tree.handle(part)?, tree.handle(ground)?).ok()
}

/// The root's actual step, enclosed by a rectangle. Keep the walking cutoff
/// previously applied while collecting the boxes. Loads use their own height
/// span and can meet material below this step.
fn clear(fixed: &Fixed, build: Build, a: Vec3, b: Vec3) -> bool {
    let r = build.size.radius_mm() * 1000;
    let (l, h) = (a.x.min(b.x) - r, a.x.max(b.x) + r);
    let (n, f) = (a.z.min(b.z) - r, a.z.max(b.z) + r);
    let band = [
        build.hover_mm.max(sim::ground::BODY_LOW) * 1000,
        (build.hover_mm + build.height_mm) * 1000,
    ];
    fixed
        .hit_but(&[[l, n], [h, n], [h, f], [l, f]], band, &[])
        .is_none()
}

/// One holder's own swept body, including the other holders and workers outside its activity.
fn body_clear(
    tree: &Tree,
    ground: Id,
    c: &Controller,
    path: &dyn Fn(Id) -> Option<[Body; 2]>,
    id: Id,
) -> bool {
    let Some(p) = carry_room::body_path(tree, ground, c, path, id) else {
        return false;
    };
    c.ids().all(|b| {
        b == id
            || carry_room::body_path(tree, ground, c, path, b)
                .is_some_and(|q| carry_room::apart(p, q))
    })
}

/// The controller alone moves the holder. Keep the supported trace for comparison
/// at admission, including when a controller tick goes across the bend.
pub(super) struct Stance {
    activity: Id,
    part: Id,
    grip: grips::Hold,
    build: Build,
    pub(super) ground: Id,
    pose: Xform,
    version: u64,
    face: Vec3,
    trace: Vec<Vec3>,
    stopped: bool,
    generation: u64,
}

impl Stance {
    pub(super) fn check_ground(&mut self, v: &sim::ground::Versions) {
        self.stopped |= self.version != v.of(self.ground);
    }

    fn current(&self, tree: &Tree, c: &Controller) -> bool {
        c.build(self.grip.body) == Some(self.build)
            && part_pose(tree, self.part, self.ground)
                .is_some_and(|x| x.pos == self.pose.pos && x.rot == self.pose.rot)
            && holds_on(tree, self.activity).is_some_and(|h| {
                h.phase == grips::HELD && h.load == self.part && h.holds.contains(&self.grip)
            })
    }

    pub(super) fn arrived(&self) -> bool {
        self.trace.len() == 1
    }

    pub(super) fn installed(&self, c: &Controller) -> bool {
        c.activity_track_generation(self.grip.body, self.activity) == Some(self.generation)
            && c.track_line(self.grip.body).and_then(|l| l.last()) == self.trace.first()
    }

    pub(super) fn admit(
        &mut self,
        tree: &Tree,
        c: &Controller,
        walls: Option<&Fixed>,
        loads: &BTreeMap<Id, (Id, Option<carry_room::Sweep>)>,
        path: &dyn Fn(Id) -> Option<[Body; 2]>,
    ) -> bool {
        let b = self.grip.body;
        if !self.installed(c) {
            return true;
        }
        let matches = path(b).is_some_and(|[a, z]| {
            let mut trace = self.trace.iter().rev();
            a.pose.frame == z.pose.frame
                && a.pose.frame.node == self.ground
                && a.pose.support == z.pose.support
                && trace.next() == Some(&a.pose.position)
                && trace.next() == Some(&z.pose.position)
                && walls.is_some_and(|f| clear(f, self.build, a.pose.position, z.pose.position))
        });
        if self.stopped
            || !matches
            || !self.current(tree, c)
            || !body_clear(tree, self.ground, c, path, b)
            || !carry_room::avoids(loads, b, tree, c, path, std::iter::once(b))
        {
            self.stopped = true;
            return false;
        }
        self.trace.pop();
        true
    }

    fn keep(&mut self, tree: &Tree, c: &mut Controller, town: &Town) -> bool {
        let b = self.grip.body;
        if !self.installed(c) {
            if !c.carried(b)
                && self.arrived()
                && self.current(tree, c)
                && c.body(b).is_some_and(|m| m.pose.position == self.trace[0])
                && let Ok((_, at)) = stands(c, b)
                && let Some(f) = sim::controller::facing_toward(at, self.face)
            {
                let _ = c.face(b, f);
            }
            return false;
        }
        if !self.stopped && self.current(tree, c) {
            return true;
        }
        // No retry or ownership transfer. Cancel only the track still ours and
        // keep the exact current footing. An unrelated replacement is untouched.
        self.stopped = true;
        if let Some(floors) = c.build(b).and_then(|v| town.surfaces_for(v.size))
            && let Ok(Some(cancel)) = c.prepare_activity_track_cancel(b, self.activity, floors)
        {
            c.cancel_activity_track(cancel);
        }
        self.installed(c)
    }
}

/// Check an authorized holder on the same controller and class surfaces as
/// a turn. Try the direct way, then rounding the end. There is no reroute
/// once installed, and no change to the part or to any other worker.
struct Approach<'a> {
    side: Side,
    tree: &'a Tree,
    town: &'a Town,
    dt: Micros,
    now: Micros,
    activity: Id,
    part: Id,
}

impl Approach<'_> {
    fn preview(&self, c: &Controller, grip: grips::Hold, walls: &Fixed) -> Option<(Track, Stance)> {
        let body = grip.body;
        let build = c.build(body)?;
        let (ground, feet) = stands(c, body).ok()?;
        let x = part_pose(self.tree, self.part, ground)?;
        let (at, face) = grips::stance_for(&grip, build.size)?;
        let local = inverse(x, feet)?;
        let flat = |p: Vec3| x.point(p).ok().map(|p| Vec3::new(p.x, feet.y, p.z));
        let (to, face, round) = (flat(at)?, flat(face)?, flat(Vec3::new(at.x, 0, local.z))?);
        let [Ok(a), Ok(b)] = grip.hands.map(|p| x.point(p)) else {
            return None;
        };
        if [a, b]
            .iter()
            .any(|p| p.y - feet.y > sim::slots::standing_reach(build))
        {
            return None;
        }
        let preview = |line: Vec<Vec3>| {
            if !stance_reaches(feet, &line, [a, b]) {
                return None;
            }
            let line = line
                .into_iter()
                .map(|p| root_at(c, body, p).ok())
                .collect::<Option<Vec<_>>>()?;
            let track = Track {
                link: None,
                line,
                speed: crate::assembly::SET_IN_PACE,
                to: ground,
                arrive: None,
                hold: false,
            };
            let trace =
                turning::check_track_support(c, body, &track, self.town, self.dt, self.now).ok()?;
            for w in trace.windows(2) {
                let path = |id| {
                    if id == body {
                        Some([w[0], w[1]])
                    } else {
                        Some([*c.body(id)?; 2])
                    }
                };
                if !stance_reaches(w[1].pose.position, &[], [a, b])
                    || !clear(walls, build, w[0].pose.position, w[1].pose.position)
                    || !body_clear(self.tree, ground, c, &path, body)
                {
                    return None;
                }
            }
            Some((
                track,
                trace.into_iter().rev().map(|m| m.pose.position).collect(),
            ))
        };
        let (track, trace) = if self.side.out != 0 {
            let r = build.size.radius_mm() * 1000;
            let contact = grip.hands[0].x;
            let margin = (contact - at.x).abs().max(r);
            let z = self.side.middle + self.side.out * (self.side.half + margin);
            let inner = contact.signum() * (contact.abs() - r).max(margin);
            if contact == 0 || inner.abs() >= at.x.abs() {
                return None;
            }
            let bend = flat(Vec3::new(at.x, 0, z))?;
            if self.side.outside {
                if feet == bend {
                    return None;
                }
                preview(vec![bend]).or_else(|| preview(vec![round, bend]))?
            } else {
                let end = flat(Vec3::new(inner, 0, z))?;
                let inside = self.side.inset(contact, inner, build).and_then(flat);
                if inside.unwrap_or(end) == feet {
                    return None;
                }
                let follow = |target: Option<Vec3>| {
                    let line = |mut via: Vec<Vec3>| {
                        via.extend(target);
                        preview(via)
                    };
                    if feet == end {
                        return target.and_then(|p| preview(vec![p]));
                    }
                    // A switch to the other face must go back around the end.
                    line(vec![bend, end]).or_else(|| line(vec![round, bend, end]))
                };
                inside
                    .and_then(|v| follow(Some(v)))
                    .or_else(|| follow(None))?
            }
        } else {
            preview(vec![to]).or_else(|| preview(vec![round, to]))?
        };
        let stance = Stance {
            activity: self.activity,
            part: self.part,
            grip,
            build,
            ground,
            pose: x,
            version: self.town.versions.of(ground),
            face,
            trace,
            stopped: false,
            generation: 0,
        };
        Some((track, stance))
    }
}

#[derive(Clone, Copy)]
struct Side {
    outside: bool,
    x: i64,
    carrier: Option<replica::kinds::sizes::Size>,
    middle: i64,
    half: i64,
    out: i64,
}

impl Side {
    /// Leave room for the incoming end carrier between the holder and
    /// the connection. For loose stock, plan for a peer of the same size.
    /// Admission still checks every real body and both hands on each step.
    fn inset(self, contact: i64, inner: i64, build: Build) -> Option<Vec3> {
        let radius = build.size.radius_mm() * 1000;
        let gap = build.size.apart_mm(self.carrier.unwrap_or(build.size)) * 1000;
        let limit = self.x * contact.signum() - gap;
        if limit >= inner.abs() || limit <= radius {
            return None;
        }
        // On this face, intersect the strip clear of the part with the
        // reach circle around the contact. Keep space for a second holder
        // at the opposite end. Aim inside both intervals, away from tangency.
        let near = self.half + radius;
        let reach = i128::from(sim::activity::carry::GRIP_REACH).pow(2);
        let span = |d: i64| {
            (reach - i128::from(d).pow(2))
                .checked_isqrt()
                .and_then(|s| i64::try_from(s).ok())
        };
        let pair = build.size.apart_mm(build.size) * 500;
        let min = pair.max(contact.abs() - span(self.middle + self.out * near)?);
        if min >= limit {
            return None;
        }
        let x = (min + limit) / 2;
        let far = span(contact.abs() - x)? - self.out * self.middle;
        if far <= near {
            return None;
        }
        Some(Vec3::new(
            contact.signum() * x,
            0,
            self.middle + self.out * ((near + far) / 2),
        ))
    }
}

impl Engine {
    fn incoming(
        &self,
        t: &Tree,
        part: Id,
        ground: Id,
        initial: bool,
    ) -> Option<(Side, Option<Id>)> {
        let id = t.handle(part)?;
        let node = t.node(id)?;
        let load = self.loads.for_kind(node.kind().as_str())?;
        let (middle, half) = (load.middle.z, load.half.z);
        let mut side = Side {
            outside: false,
            x: 0,
            carrier: None,
            middle,
            half,
            out: 0,
        };
        let Some(slot) = node.slot() else {
            return Some((side, None));
        };
        let site = node.parent()?;
        let parent = t.handle(site)?;
        let x = xform_to(t, id, parent).ok()?;
        let frame = part_pose(t, site, ground)?;
        let asm = self.asm.as_ref()?;
        let plan = t.node(parent)?;
        let kind = plan.kind().as_str();
        let connections = |n| asm.structure().plan_joins(kind, n);
        let joins = connections(slot);
        // An overhead connection still needs room for the workers beneath it.
        // A support on the far end can itself carry a continuation.
        // Keep the end stances when either support needs both faces.
        let depth = |n| inverse(x, slot_point(t, parent, n)?).map(|p| p.z);
        // Only the nearest compatible approach selects a side. All candidates
        // still pass the controller preview, with their actual grips and body.
        let mut best = None;
        let mut dist = i128::MAX;
        for n in joins {
            let point = slot_point(t, parent, n)?;
            let local = inverse(x, point)?;
            let dz = local.z - middle;
            if dz.abs() <= half {
                continue;
            }
            let aim = frame.point(point).ok()?;
            let mut check = |thing: Id, p: Vec3, range: i64| {
                let d = (i128::from(p.x) - i128::from(aim.x)).pow(2)
                    + (i128::from(p.z) - i128::from(aim.z)).pow(2);
                if d <= dist
                    && d < i128::from(range).pow(2)
                    && asm
                        .goal_admits(t, &self.rules, site, n, Some(thing))
                        .is_ok()
                {
                    // Equidistant stock at opposing connections supplies no safe side.
                    if d == dist {
                        if side.out != -dz.signum() {
                            side.out = 0;
                            best = None;
                        }
                        return;
                    }
                    dist = d;
                    best = Some(thing);
                    side.out = -dz.signum();
                    side.x = local.x;
                }
            };
            for c in self.carries.values().filter(|c| c.ground == ground) {
                // Let a moving load come within its length plus two grips'
                // reach. A crew already lowering is leaving the approach.
                if !c.lowering()
                    && let Some((_, at, _)) = c.track.last()
                {
                    check(
                        c.board,
                        *at,
                        2 * (c.load.half_length + sim::activity::carry::GRIP_REACH),
                    )
                }
            }
            // Loose material within a pair of reaches can lift in place.
            // Read it once, when the support is first held.
            if initial {
                for &child in t.children(t.handle(ground)?)?.iter() {
                    let stock = t.node(child)?;
                    if stock.slot().is_some()
                        || self.loads.for_kind(stock.kind().as_str()).is_none()
                    {
                        continue;
                    }
                    if let Some(at) = part_pose(t, stock.id(), ground) {
                        check(stock.id(), at.pos, 2 * sim::activity::carry::GRIP_REACH)
                    }
                }
            }
        }
        if best.is_some() {
            let supports = connections(slot)
                .into_iter()
                .flat_map(&connections)
                .chain([slot]);
            for support in supports {
                if support != slot
                    && !self
                        .rules
                        .kinds
                        .get(kind)?
                        .slots
                        .get(&support)?
                        .iter()
                        .any(|k| asm.structure().stands(k))
                {
                    continue;
                }
                let centre = depth(support)?;
                let mut sign = 0;
                for linked in connections(support) {
                    let delta = depth(linked)? - centre;
                    if delta.abs() <= half {
                        continue;
                    }
                    if sign != 0 && sign != delta.signum() {
                        // Leave the opposite connection free as well. A carrier
                        // can pass when we stay beyond the end of the support.
                        side.outside = true;
                        return Some((side, best));
                    }
                    sign = delta.signum();
                }
            }
        }
        Some((side, best))
    }

    pub(super) fn stance_walks(
        &mut self,
        live: &Tree,
        c: &mut Controller,
        town: &Town,
        now: Micros,
    ) {
        self.stance_face.retain(|_, s| s.keep(live, c, town));
        let mut pending = std::mem::take(&mut self.stances);
        let initial = pending.clone();
        if !self.carries.is_empty() {
            pending.extend(self.activities.ids());
        }
        let mut released = std::collections::BTreeSet::new();
        // Keep the stance until the transfer or its return has finished.
        // A shared support needs its end free again for the next approach.
        self.approaching.retain(|activity, (p, outside)| {
            if self.carries.values().any(|c| c.board == *p)
                || live
                    .handle(*p)
                    .and_then(|h| live.node(h)?.parent())
                    .is_some_and(|crew| self.asm.as_ref().is_some_and(|a| a.busy(crew)))
            {
                return true;
            }
            if *outside
                && live
                    .handle(*p)
                    .is_some_and(|h| live.node(h).is_some_and(|n| n.slot().is_some()))
            {
                pending.insert(*activity);
                released.insert(*activity);
            }
            false
        });
        let Some(dt) = self.controller_tick else {
            return;
        };
        let mut fixed = BTreeMap::new();
        for activity in pending {
            let Some(h) = holds_on(live, activity).filter(|h| h.phase == grips::HELD) else {
                continue;
            };
            if self.half_width(live, h.load).is_none() {
                continue;
            };
            let Some(members) = self.activities.members(activity) else {
                continue;
            };
            let Some(ground) = h
                .holds
                .first()
                .and_then(|g| stands(c, g.body).ok())
                .map(|a| a.0)
            else {
                continue;
            };
            let fresh = initial.contains(&activity);
            if !fresh
                && (self.approaching.contains_key(&activity)
                    || h.holds
                        .iter()
                        .any(|g| self.stance_face.contains_key(&g.body)))
            {
                continue;
            }
            let Some((mut side, best)) = self.incoming(live, h.load, ground, fresh) else {
                continue;
            };
            if let Some(p) = best {
                self.approaching.insert(activity, (p, side.outside));
                side.carrier = self
                    .carries
                    .iter()
                    .find(|(_, load)| load.board == p)
                    .and_then(|(id, _)| self.activities.members(*id))
                    .into_iter()
                    .flatten()
                    .filter_map(|m| c.build(m.body).map(|b| b.size))
                    .max_by_key(|s| s.radius_mm());
            } else if !fresh && !released.contains(&activity) {
                continue;
            }
            let approach = Approach {
                side,
                tree: live,
                town,
                dt,
                now,
                activity,
                part: h.load,
            };
            for grip in h.holds {
                let body = grip.body;
                if c.carried(body) || !members.iter().any(|m| m.body == body) {
                    continue;
                }
                let Ok((ground, _)) = stands(c, body) else {
                    continue;
                };
                let Ok((walls, _)) = fixed
                    .entry(ground)
                    .or_insert_with(|| fixed_seated(live, &self.loads, ground))
                else {
                    continue;
                };
                if let Some((track, mut stance)) = approach.preview(c, grip, walls)
                    && c.carry_for_activity(body, activity, track).is_ok()
                    && let Some(generation) = c.activity_track_generation(body, activity)
                {
                    stance.generation = generation;
                    self.stance_face.insert(body, stance);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::turning::support_tests::{fixture, town};
    use super::*;

    #[test]
    fn inset_needs_space_for_both_workers_on_either_face() {
        use replica::kinds::sizes::Size;
        for sign in [-1, 1] {
            let x = sign * 850_000;
            let hand = sign * 900_000;
            let inner = sign * 620_000;
            for out in [-1, 1] {
                let mut side = Side {
                    outside: false,
                    x,
                    carrier: Some(Size::Standard),
                    middle: 0,
                    half: 50_000,
                    out,
                };
                for size in [Size::Small, Size::Standard] {
                    let build = Build {
                        size,
                        ..Build::STANDARD
                    };
                    let p = side.inset(hand, inner, build).unwrap();
                    assert!(out * p.z > side.half + size.radius_mm() * 1000);
                    assert!(sign * (x - p.x) > size.apart_mm(Size::Standard) * 1000);
                    assert!(2 * p.x.abs() >= size.apart_mm(size) * 1000);
                    assert!(
                        (hand - p.x).pow(2) + p.z.pow(2) <= sim::activity::carry::GRIP_REACH.pow(2)
                    );
                }
                side.carrier = Some(Size::Medium);
                assert!(side.inset(hand, inner, Build::STANDARD).is_none());
                side.carrier = Some(Size::Standard);
                side.half = 300_000;
                assert!(side.inset(hand, inner, Build::STANDARD).is_none());
            }
        }
    }

    #[test]
    fn a_low_strip_blocks_the_load_before_it_blocks_a_step() {
        let [a, b] = [-310_000, 310_000].map(|x| Vec3::new(x, 0, 0));
        let strip = [
            [-1_000, -40_000],
            [1_000, -40_000],
            [1_000, 40_000],
            [-1_000, 40_000],
        ];
        let step = sim::ground::BODY_LOW * 1000;
        for top in [102_000, step, step + 1] {
            let fixed = Fixed::with_heights(vec![strip], vec![[0, top]]);
            assert!(fixed.hit_but(&strip, [60_000, 2_040_000], &[]).is_some());
            assert_eq!(clear(&fixed, Build::STANDARD, a, b), top <= step);
            assert!(clear(
                &fixed,
                Build {
                    hover_mm: 300,
                    ..Build::STANDARD
                },
                a,
                b
            ));
        }
    }

    #[test]
    fn material_across_the_middle_blocks_an_otherwise_clear_stance() {
        let fixed = Fixed::with_heights(
            vec![[
                [-1_000, -40_000],
                [1_000, -40_000],
                [1_000, 40_000],
                [-1_000, 40_000],
            ]],
            vec![[1_500_000, 1_600_000]],
        );
        let [a, b] = [-310_000, 310_000].map(|x| Vec3::new(x, 0, 0));
        for p in [a, b] {
            assert!(clear(&fixed, Build::STANDARD, p, p));
        }
        assert!(!clear(&fixed, Build::STANDARD, a, b));
        assert!(clear(
            &fixed,
            Build {
                height_mm: 1400,
                ..Build::STANDARD
            },
            a,
            b
        ));
    }

    #[test]
    fn two_clear_ticks_can_have_an_unsafe_body_chord() {
        let (_, tree, c, act) = fixture(Some(Vec3::new(1_470_000, 0, 559_500)), 400_000);
        let b = act.body;
        let ground = c.body(b).unwrap().pose.frame.node;
        let path = |id| {
            let m = *c.body(id)?;
            let mut n = m;
            if id == b {
                n.pose.position.z += 20_000;
            }
            if m.pose.position.z == 559_500 {
                n.pose.position.x += 60_000;
                n.pose.position.z += 20_000;
            }
            Some([m, n])
        };
        for k in 0..2 {
            assert!(body_clear(
                &tree,
                ground,
                &c,
                &|id| Some([path(id)?[k]; 2]),
                b
            ));
        }
        assert!(!body_clear(&tree, ground, &c, &path, b));
    }

    #[test]
    fn an_interrupted_stance_ends_only_the_owned_track_at_real_support() {
        use replica::effects::{Actor, Cause};
        enum Stop {
            ChangedMap,
            Replacement,
            Reinstalled,
            SetDown,
            Leave,
        }
        for stop in [
            Stop::ChangedMap,
            Stop::Replacement,
            Stop::Reinstalled,
            Stop::SetDown,
            Stop::Leave,
        ] {
            let (mut e, mut tree, mut c, act) = fixture(None, 400_000);
            let activity = act.target.unwrap();
            let mut town = town(&e, &tree, &act);
            let b = act.body;
            let before = c.body(b).unwrap().pose;
            let ground = before.frame.node;
            let transfer = Id::new(replica::ids::Scope([19; 16]), 1).unwrap();
            e.carries
                .remove(&activity)
                .unwrap()
                .set_down_here(&mut tree, 5_000_000, ground, None, transfer)
                .unwrap();
            let mut h = holds_on(&tree, activity).unwrap();
            h.phase = grips::HELD.into();
            e.activities.next = tree.next();
            e.activities
                .carry_grips(
                    &mut tree,
                    activity,
                    &h,
                    (5_000_000, Actor::World, Cause::World),
                )
                .unwrap();
            let mut to = before.position;
            to.z += 300_000;
            let track = Track {
                link: None,
                line: vec![to],
                speed: crate::assembly::SET_IN_PACE,
                to: ground,
                arrive: None,
                hold: false,
            };
            let trace =
                turning::check_track_support(&c, b, &track, &town, 50_000, 5_000_000).unwrap();
            let mut s = Stance {
                activity,
                part: h.load,
                grip: h.of(b).unwrap().clone(),
                build: c.build(b).unwrap(),
                ground,
                pose: part_pose(&tree, h.load, ground).unwrap(),
                version: town.versions.of(ground),
                face: Vec3::ZERO,
                trace: trace.iter().rev().map(|m| m.pose.position).collect(),
                stopped: false,
                generation: 0,
            };
            c.carry_for_activity(b, activity, track.clone()).unwrap();
            s.generation = c.activity_track_generation(b, activity).unwrap();
            let path = |id| {
                if id == b {
                    Some([trace[0], trace[1]])
                } else {
                    Some([*c.body(id)?; 2])
                }
            };
            assert!(s.admit(
                &tree,
                &c,
                Some(&Fixed::new(Vec::new())),
                &BTreeMap::new(),
                &path
            ));
            c.step(&town.surfaces, 50_000, 5_000_000);
            let stopped = c.body(b).unwrap().pose;
            assert_ne!(stopped.position, before.position);
            let replace = matches!(stop, Stop::Replacement | Stop::Reinstalled);
            if matches!(stop, Stop::Reinstalled) {
                c.carry_for_activity(b, activity, track).unwrap();
            } else if replace {
                c.carry_on(b, track).unwrap();
            }
            if matches!(stop, Stop::Leave) {
                h.holds.retain(|g| g.body != b);
                e.activities.next = tree.next();
                e.activities
                    .carry_grips(
                        &mut tree,
                        activity,
                        &h,
                        (5_050_000, Actor::World, Cause::World),
                    )
                    .unwrap();
                assert!(!s.current(&tree, &c));
            } else if matches!(stop, Stop::SetDown) {
                let [a, z] = [trace[1], trace[2]];
                let pos = stopped.position;
                let x = pos.x;
                let edge = pos.z + s.build.size.radius_mm() * 1000 + 1_000;
                let fixed = Fixed::new(vec![[
                    [x - 1_000, edge],
                    [x + 1_000, edge],
                    [x + 1_000, edge + 1_000],
                    [x - 1_000, edge + 1_000],
                ]]);
                assert!(clear(&fixed, s.build, pos, pos));
                let path = |id| {
                    if id == b {
                        Some([a, z])
                    } else {
                        Some([*c.body(id)?; 2])
                    }
                };
                assert!(!s.admit(&tree, &c, Some(&fixed), &BTreeMap::new(), &path));
            } else {
                town.versions.bump([&ground]);
                s.check_ground(&town.versions);
            }
            if !matches!(stop, Stop::Leave) {
                assert!(s.stopped);
            }
            assert!(!s.keep(&tree, &mut c, &town));
            assert_eq!(c.carried(b), replace);
            assert_eq!(c.body(b).unwrap().pose, stopped);
            assert_eq!(stopped.support, before.support);
        }
    }
}
