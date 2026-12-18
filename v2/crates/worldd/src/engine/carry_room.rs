//! #8406: judge the crew's actual proposed steps and the load between its samples, before either is committed.
use super::turning::near_chord;
use replica::ids::Id;
use replica::kinds::sizes::Size;
use replica::pose::{NORM_TOLERANCE, Quat, UNIT, Vec3};
use replica::tree::Tree;
use sim::activity::carry::{Carry, Load};
use sim::controller::Controller;
use sim::mover::Body;

type Sample = (Vec3, Quat);

#[derive(Clone, Copy)]
pub(super) struct Path {
    feet: [Vec3; 2],
    size: Size,
    height: i64,
    // A lying or slotted body's root need not be its middle. As in assembly::others,
    // reserve its full length in every horizontal direction from that root.
    length: i64,
}

/// A body's root already includes its support offset. Use the actual slot and frame, including
/// for a seated worker or one on an adjoining floor whose local coordinates are unrelated.
fn point(tree: &Tree, ground: Id, m: Body) -> Option<Vec3> {
    let frame = m.pose.frame;
    let mut p = m.pose.position;
    if let Some(slot) = frame.slot {
        p = p
            .plus(sim::ground::scene::slot_point(
                tree,
                tree.handle(frame.node)?,
                slot,
            )?)
            .ok()?;
    }
    if frame.node == ground {
        Some(p)
    } else {
        crate::swing::into_frame(tree, frame.node, p, ground)
    }
}

fn dot(a: Vec3, b: Vec3) -> i128 {
    i128::from(a.x) * i128::from(b.x)
        + i128::from(a.y) * i128::from(b.y)
        + i128::from(a.z) * i128::from(b.z)
}

pub(super) fn apart(a: Path, b: Path) -> bool {
    let relative = |i: usize| b.feet[i].minus(a.feet[i]).ok();
    let (Some(p), Some(q)) = (relative(0), relative(1)) else {
        return false;
    };
    if p.y.min(q.y) >= a.height || p.y.max(q.y) <= -b.height {
        return true;
    }
    let Some(room) = (a.size.apart_mm(b.size) * 1000)
        .checked_add(a.length)
        .and_then(|n| n.checked_add(b.length))
    else {
        return false;
    };
    // A legacy overlap can open up or stand still, never close further along the chord.
    if p.y < a.height
        && p.y > -b.height
        && p.x.unsigned_abs() < room as u64
        && p.z.unsigned_abs() < room as u64
        && near_chord(p, p, Vec3::ZERO, room)
    {
        let u = Vec3::new(p.x, 0, p.z);
        return dot(u, q) >= dot(u, u);
    }
    !near_chord(p, q, Vec3::ZERO, room)
}

pub(super) struct Sweep {
    centres: [Vec3; 2],
    still: Option<[Vec3; 3]>,
    axes: Vec<(Vec3, i128)>,
    // A release aside crosses at its old height before it descends.
    descent: Option<Box<Sweep>>,
}

impl Sweep {
    pub(super) fn held(tree: &Tree, carry: &Carry, samples: [Sample; 2]) -> Option<Self> {
        let node = tree.node(tree.handle(carry.board)?)?;
        if node.parent() != Some(carry.activity) {
            return None;
        }
        let slot = node.place()?;
        let at = |line| Self::new(&carry.load, (slot.position, slot.orientation), line);
        let Some(h) = carry.hoist.filter(|_| carry.lowering()) else {
            return at(samples);
        };
        // Lowering advances on the world's clock, outside crew admission. A
        // walker ending under a high sample could be hit by the next sample.
        // Reserve both remaining legs of across_then_down, separately so a
        // short body beneath the high crossing can still walk clear.
        let over = (Vec3::new(h.to.0.x, h.at.0.y, h.to.0.z), h.at.1);
        let mut down = at([over, h.to])?;
        // Reversing a tilted lift can raise intermediate samples to keep the
        // lowest corner on or above the floor. Twice the sum of the half
        // extents bounds the correction between any two turns.
        let half = carry.load.half;
        let correction = if h.from.1 == h.to.1 {
            0
        } else {
            2 * (half.x + half.y + half.z)
        };
        down.reserve(correction)?;
        if over == h.at {
            return Some(down);
        }
        let mut across = at([h.at, over])?;
        across.reserve(0)?;
        across.descent = Some(Box::new(down));
        Some(across)
    }

    /// Cover every sample of this leg for the entire pedestrian step.
    /// A synchronous sweep alone would compare only matching times.
    pub(super) fn reserve(&mut self, rise: i64) -> Option<()> {
        let [a, b] = self.centres;
        let d = b.minus(a).ok()?;
        let mid = a.plus(Vec3::new(d.x / 2, d.y / 2, d.z / 2)).ok()?;
        let (u, v) = (a.minus(mid).ok()?, b.minus(mid).ok()?);
        for (axis, extent) in &mut self.axes {
            *extent += dot(*axis, u).abs().max(dot(*axis, v).abs())
                + i128::from(axis.y).abs() * i128::from(rise);
        }
        self.centres = [mid; 2];
        Some(())
    }

    /// Bound the rotating material over the whole tick. A corner at radius R moving through angle t
    /// leaves the chord by at most R*(1-cos(t/2)). The absolute dot of the two unit quaternions gives
    /// that cosine on the short arc. Round out for the admitted norm band and integer projections.
    pub(super) fn new(
        load: &Load,
        (position, turn): Sample,
        [(p, a), (q, b)]: [Sample; 2],
    ) -> Option<Self> {
        // A tilted part can be held by its foot. Its centre swings about
        // the crew origin along with every corner of the material.
        let offset = position.plus(turn.rotate(load.middle).ok()?).ok()?;
        if [offset.x, offset.y, offset.z]
            .into_iter()
            .any(|n| n.unsigned_abs() > 1 << 50)
        {
            return None;
        }
        let centre = |p: Vec3, q: Quat| p.plus(q.rotate(offset).ok()?).ok();
        let centres = [centre(p, a)?, centre(q, b)?];
        let h = load.half;
        // Keep the corner radius, norm products and even full-range translations in i128.
        if [h.x, h.y, h.z]
            .into_iter()
            .any(|n| !(0..=1 << 50).contains(&n))
        {
            return None;
        }
        let radius = dot(h, h).isqrt() + dot(offset, offset).isqrt() + 2;
        let swing = arc_excess(a, b, radius);
        let sides = |frame: Quat| {
            let o = frame.then(turn).ok()?;
            Some([
                o.rotate(Vec3::new(h.x, 0, 0)).ok()?,
                o.rotate(Vec3::new(0, h.y, 0)).ok()?,
                o.rotate(Vec3::new(0, 0, h.z)).ok()?,
            ])
        };
        let (first, last) = (sides(a)?, sides(b)?);
        let basis = [
            Vec3::new(UNIT, 0, 0),
            Vec3::new(0, UNIT, 0),
            Vec3::new(0, 0, UNIT),
        ];
        let mut axes = Vec::new();
        for u in basis.into_iter().chain(first).chain(last) {
            if u == Vec3::ZERO {
                continue;
            }
            let extent = |s: [Vec3; 3]| s.into_iter().map(|v| dot(u, v).abs()).sum::<i128>();
            let pad = (dot(u, u).isqrt() + 1) * (swing + 4);
            axes.push((u, extent(first).max(extent(last)) + pad));
        }
        Some(Self {
            centres,
            still: (a == b && p == q).then_some(first),
            axes,
            descent: None,
        })
    }

    /// For a stationary load, the whole box can lie behind the
    /// walker even when no single face separates a rounded corner.
    /// If every point is behind the plane normal to this step, its
    /// distance from the walker cannot decrease anywhere on the step.
    pub(super) fn opens(&self, p: Path) -> bool {
        let Some(sides) = self.still else {
            return false;
        };
        let Ok(d) = p.feet[1].minus(p.feet[0]) else {
            return false;
        };
        let Ok(r) = p.feet[0].minus(self.centres[0]) else {
            return false;
        };
        if d.y != 0 || d == Vec3::ZERO || self.descent.is_some() {
            return false;
        }
        dot(r, d) >= sides.iter().map(|v| dot(*v, d).abs()).sum::<i128>()
    }

    /// Check a crossing against both the material and each carrier at rest.
    /// Moving crews subsequently check their joint sweeps against the admitted steps.
    pub(super) fn passes(
        &self,
        tree: &Tree,
        ground: Id,
        c: &Controller,
        step: [Body; 2],
        mut crew: impl Iterator<Item = Id> + Clone,
    ) -> bool {
        let me = step[0].id;
        if crew.clone().any(|id| id == me) {
            return true;
        }
        let path = |id| {
            if id == me {
                Some(step)
            } else {
                Some([*c.body(id)?; 2])
            }
        };
        let Some(walker) = body_path(tree, ground, c, &path, me) else {
            return false;
        };
        (self.clear(walker) || self.opens(walker))
            && crew.all(|id| {
                body_path(tree, ground, c, &path, id).is_some_and(|other| apart(walker, other))
            })
    }

    /// Project the outsider's full upright cylinder, relative to the moving centre. Separating on
    /// one fixed axis throughout the tick is sufficient. An uncertain sweep is held.
    pub(super) fn clear(&self, outsider: Path) -> bool {
        if self.descent.as_ref().is_some_and(|s| !s.clear(outsider)) {
            return false;
        }
        let relative = |i: usize| outsider.feet[i].minus(self.centres[i]).ok();
        let (Some(p), Some(q)) = (relative(0), relative(1)) else {
            return false;
        };
        self.axes.iter().any(|&(u, extent)| {
            let (a, b) = (dot(p, u), dot(q, u));
            let span = i128::from(u.y) * i128::from(outsider.height);
            let flat = Vec3::new(u.x, 0, u.z);
            let breadth = (dot(flat, flat).isqrt() + 1)
                * (i128::from(outsider.size.radius_mm() * 1000) + i128::from(outsider.length));
            a.min(b) + span.min(0) >= extent + breadth
                || a.max(b) + span.max(0) <= -extent - breadth
        })
    }
}

/// Other crews may move only outside the material already swept in this tick
/// and the material still at rest. A held step leaves the original sweep intact.
pub(super) fn avoids(
    loads: &std::collections::BTreeMap<Id, (Id, Option<Sweep>)>,
    key: Id,
    tree: &Tree,
    controller: &Controller,
    path: &dyn Fn(Id) -> Option<[Body; 2]>,
    mut ids: impl Iterator<Item = Id>,
) -> bool {
    ids.all(|id| {
        loads.iter().all(|(&other, (ground, load))| {
            key == other
                || load.as_ref().is_some_and(|sweep| {
                    body_path(tree, *ground, controller, path, id)
                        .is_some_and(|body| sweep.clear(body))
                })
        })
    })
}

pub(super) fn body_path(
    tree: &Tree,
    ground: Id,
    controller: &Controller,
    path: &dyn Fn(Id) -> Option<[Body; 2]>,
    id: Id,
) -> Option<Path> {
    let [from, to] = path(id)?;
    let build = controller.build(id)?;
    let height = build.height_mm.checked_mul(1000)?;
    let long = from.pose.frame.slot.is_some()
        || to.pose.frame.slot.is_some()
        || controller.input(id)?.stance == sim::controller::Stance::Lie;
    Some(Path {
        feet: [point(tree, ground, from)?, point(tree, ground, to)?],
        size: build.size,
        height,
        length: if long { height } else { 0 },
    })
}

/// Advisory clearance for a joined worker and a translating crew on one ground.
pub(super) fn walk_clearance(
    tree: &Tree,
    c: &Controller,
    carry: &Carry,
    samples: [Sample; 2],
    crew: &[(Id, Vec3)],
    travel: Vec3,
    (walker, feet): (Id, [Vec3; 2]),
) -> Option<bool> {
    let body = |id, feet| {
        let from = c.body(id)?;
        let build = c.build(id)?;
        let stance = c.input(id)?.stance;
        (from.pose.frame.node == carry.ground && from.pose.frame.slot.is_none()).then(|| Path {
            feet,
            size: build.size,
            height: build.height_mm * 1000,
            length: if stance == sim::controller::Stance::Lie {
                build.height_mm * 1000
            } else {
                0
            },
        })
    };
    let walking = body(walker, feet)?;
    let material = Sweep::held(tree, carry, samples)?;
    for &(id, at) in crew {
        let target = at.plus(travel).ok()?;
        if !apart(body(id, [at, target])?, walking) {
            return Some(false);
        }
    }
    Some(material.clear(walking))
}

type Entries<'a> = (
    &'a std::collections::BTreeMap<String, Load>,
    &'a std::collections::BTreeMap<String, Vec<sim::activity::carry::grips::Grip>>,
);

// Like the material sweep, allow for the arc between the two samples. Relative
// translation is linear, so a bound at both ends covers the whole chord.
fn arc_excess(a: Quat, b: Quat, radius: i128) -> i128 {
    if a == b {
        return 0;
    }
    let cos: i128 = a
        .parts()
        .into_iter()
        .zip(b.parts())
        .map(|(u, v)| i128::from(u) * i128::from(v))
        .sum();
    let norm = i128::from(UNIT).pow(2) + NORM_TOLERANCE;
    (radius * (norm - cos.abs() + 16 * i128::from(UNIT)) + norm - 1) / norm
}

fn contact_clear(
    sweep: &Sweep,
    path: Path,
    support: [Vec3; 2],
    height: i64,
    hands: [Vec3; 2],
    samples: [Sample; 2],
) -> Option<bool> {
    use sim::activity::carry::GRIP_REACH;
    if !sweep.clear(path) {
        return Some(false);
    }
    for hand in hands {
        if [hand.x, hand.y, hand.z]
            .into_iter()
            .any(|v| v.unsigned_abs() > 1 << 50)
        {
            return None;
        }
        let radius = dot(hand, hand).isqrt() + 1;
        let pad = arc_excess(samples[0].1, samples[1].1, radius)
            + if samples[0].1 == samples[1].1 { 0 } else { 4 };
        let available = i128::from(GRIP_REACH) - pad;
        for ((p, q), feet) in samples.into_iter().zip(support) {
            let d = p.plus(q.rotate(hand).ok()?).ok()?.minus(feet).ok()?;
            let v = Vec3::new(d.x, 0, d.z);
            if i128::from(v.x).abs() > available
                || i128::from(v.z).abs() > available
                || dot(v, v) > available * available
                || i128::from(d.y) + pad > i128::from(height)
            {
                return Some(false);
            }
        }
    }
    Some(true)
}

// Only the pair with two explicitly opposed contacts uses this lift. Read
// the entry in its own frame and the actual assigned hands in the held frame.
fn side_contacts(
    tree: &Tree,
    stance: impl Fn(Id) -> Option<([Vec3; 2], i64)>,
    carry: &Carry,
    entries: Entries<'_>,
    crew: &[(Id, Path)],
    sweep: &Sweep,
    samples: [Sample; 2],
) -> Option<bool> {
    use super::ByRevision;
    let n = tree.node(tree.handle(carry.board)?)?;
    let kind = n.kind().as_str();
    let Some(grips) = entries.1.for_kind(kind) else {
        return Some(true);
    };
    if grips.len() != 2 || grips.iter().any(|g| g.hand_offsets.is_none()) {
        return Some(true);
    }
    let load = entries.0.for_kind(kind)?;
    let inside = n.place()?;
    // A standing take uses the edges at hand height instead of the
    // authored offsets for a load held along its length.
    if !load.has_side_pair(grips).ok()? || load.lies_along(inside.orientation).ok()?.is_none() {
        return Some(true);
    }
    let holds = super::holds_on(tree, carry.activity)?;
    if holds.load != carry.board || crew.len() != 2 {
        return Some(false);
    }
    let local = |p| {
        inside
            .position
            .plus(inside.orientation.rotate(p).ok()?)
            .ok()
    };
    for &(id, path) in crew {
        let hold = holds.of(id)?;
        if !crate::assembly::authored_hands(grips, hold) {
            return Some(false);
        }
        let (support, reach) = stance(id)?;
        let hands = [local(hold.hands[0])?, local(hold.hands[1])?];
        if !contact_clear(sweep, path, support, reach, hands, samples)? {
            return Some(false);
        }
    }
    Some(true)
}

pub(super) fn clear(
    tree: &Tree,
    controller: &Controller,
    path: &dyn Fn(Id) -> Option<[Body; 2]>,
    carry: &Carry,
    ends: [Id; 2],
    sample: Option<&[Sample; 2]>,
    entries: Entries<'_>,
) -> bool {
    let body = |id| body_path(tree, carry.ground, controller, path, id);
    let mut crew = Vec::new();
    for id in ends.into_iter().chain(carry.sides.iter().map(|s| s.0)) {
        let Some(p) = body(id) else { return false };
        crew.push((id, p));
    }
    let load = match sample {
        Some(s) => {
            let Some(sweep) = Sweep::held(tree, carry, *s) else {
                return false;
            };
            // Judge reach from the supporting surface in the crew frame.
            // Collision tests use the actual root, including any hover.
            let stance = |id| {
                let at = |mut m: Body| {
                    m.pose.position = super::feet(&m)?;
                    point(tree, carry.ground, m)
                };
                let [a, b] = path(id)?;
                Some((
                    [at(a)?, at(b)?],
                    sim::slots::standing_reach(controller.build(id)?),
                ))
            };
            if side_contacts(tree, stance, carry, entries, &crew, &sweep, *s) != Some(true) {
                return false;
            }
            Some(sweep)
        }
        None => None,
    };
    for id in controller.ids() {
        if crew.iter().any(|(who, _)| *who == id) {
            continue;
        }
        let Some(other) = body(id) else { return false };
        if crew.iter().any(|(_, p)| !apart(*p, other))
            || load.as_ref().is_some_and(|s| !s.clear(other))
        {
            return false;
        }
    }
    true
}

/// For a plain walk that would bring the long side through a standing body, take the crew
/// lengthways past it first. These are directions for a walker's input, never positions to install.
/// One bounded attempt per walk. A moving obstacle or a timeout gives control back to the walk.
pub(super) struct Pass {
    pub walk: Id,
    other: Id,
    at: Vec3,
    corners: Vec<Vec3>,
    until: i64,
}

impl Pass {
    pub fn new(c: &Controller, carry: &Carry, led: super::Led, back: Id, now: i64) -> Option<Self> {
        let goal = led.goal?;
        let f = c.body(led.front)?.pose.position;
        let k = c.body(back)?.pose.position;
        let mid = Vec3::new((f.x + k.x) / 2, f.y, (f.z + k.z) / 2);
        let delta = goal.minus(f).ok()?;
        let [go, cross] = Carry::place_of(f, k, mid.plus(delta).ok()?);
        let (plan, band) = carry.load.as_held().ok()?;
        let width = c.build(led.front)?.size;
        // Allow a fifth of a second of travel for the trailing end to follow the change of direction.
        let margin = super::CREW_PACE / 5;
        for other in c.ids() {
            if other == led.front || other == back || carry.sides.iter().any(|x| x.0 == other) {
                continue;
            }
            let m = c.body(other)?;
            let p = m.pose.position;
            let build = c.build(other)?;
            if m.pose.frame.node != carry.ground
                || m.pose.frame.slot.is_some()
                || m.linear != Vec3::ZERO
                || i128::from(p.y) >= i128::from(f.y) + i128::from(band[1])
                || i128::from(p.y) + i128::from(build.height_mm) * 1000
                    <= i128::from(f.y) + i128::from(band[0])
            {
                continue;
            }
            let [along, side] = Carry::place_of(f, k, p);
            let room = width
                .apart_mm(build.size)
                .max(c.build(back)?.size.apart_mm(build.size))
                * 1000;
            let r = build.size.radius_mm() * 1000;
            let edge = (plan.half_width + r).max(room) + margin;
            if side == 0
                || side.signum() != cross.signum()
                || side.abs() > edge
                || cross.abs() < side.abs() + edge
                || along.abs() > plan.half_length + r
            {
                continue;
            }
            // If the end has already passed by the time the side reaches the obstacle, keep the straight walk.
            let before = (side.abs() - plan.half_width - r).max(0);
            if i128::from(go.abs()) * i128::from(before)
                > i128::from(cross.abs()) * i128::from(along * go.signum() + plan.half_length + r)
            {
                continue;
            }
            let to = along
                + (go - along).signum()
                    * ((super::apart(f, k) / 2 + room).max(plan.half_length + r) + margin);
            if go == along {
                continue;
            }
            let corner = |x| {
                let [u, v] = super::on_plan([to, x], [f.x - k.x, f.z - k.z]);
                f.plus(Vec3::new(u, 0, v)).ok()
            };
            let n = side.signum() * edge;
            return Some(Self {
                walk: led.walk,
                other,
                at: p,
                corners: vec![corner(side + n)?, corner(side - n)?],
                until: now.saturating_add(8_000_000),
            });
        }
        None
    }

    pub fn velocity(&mut self, c: &Controller, who: Id, input: Vec3, now: i64) -> Option<Vec3> {
        if now >= self.until
            || c.body(self.other)
                .is_none_or(|m| m.pose.position != self.at || m.linear != Vec3::ZERO)
        {
            self.corners.clear();
        }
        let f = c.body(who)?.pose.position;
        let pace = super::apart(input, Vec3::ZERO);
        while let Some(p) = self.corners.last() {
            if super::apart(f, *p) > 100_000 {
                let d = super::apart(f, *p).saturating_add(1);
                let component = |n: i64| (i128::from(n) * i128::from(pace) / i128::from(d)) as i64;
                return Some(Vec3::new(component(p.x - f.x), 0, component(p.z - f.z)));
            }
            self.corners.pop();
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(p: Vec3, q: Vec3) -> Path {
        Path {
            feet: [p, q],
            size: Size::Standard,
            height: 1_750_000,
            length: 0,
        }
    }

    #[test]
    fn opposite_side_holds_need_room_and_both_hands_through_each_step() {
        let load = Load {
            half: Vec3::new(1_300_000, 990_000, 450_000),
            middle: Vec3::ZERO,
            ..Load::board()
        };
        let p = (Vec3::new(0, 1_050_000, 0), Quat::IDENTITY);
        let origin = (Vec3::ZERO, Quat::IDENTITY);
        let samples = [p, p];
        let sweep = Sweep::new(&load, origin, samples).unwrap();
        for sign in [-1, 1] {
            let at = |x, z| Vec3::new(sign * x, 0, sign * z);
            let hands = [at(770_000, 431_000), at(1_130_000, 431_000)];
            let feet = at(950_000, 915_000);
            let allowed = |path, height, hands| {
                contact_clear(&sweep, path, path.feet, height, hands, samples).unwrap()
            };
            let reach = 2_000_000;
            let clear = path(feet, at(970_000, 935_000));
            assert!(allowed(clear, reach, hands));
            assert!(!allowed(clear, 1_049_999, hands));
            // A floating root clears the material but cannot add its hover to reach.
            let root = Vec3::new(feet.x, 1_450_000, feet.z);
            let high = [(Vec3::new(0, 2_100_000, 0), p.1); 2];
            let raised = Sweep::new(&load, origin, high).unwrap();
            let floating = path(root, root);
            assert!(raised.clear(floating));
            let check = |floor| contact_clear(&raised, floating, floor, 2_060_000, hands, high);
            assert_eq!(check([feet; 2]), Some(false));
            let on = Vec3::new(feet.x, 40_000, feet.z);
            assert_eq!(check([on, feet]), Some(false));
            assert_eq!(check([on; 2]), Some(true));
            // Growing the separation by half a metre puts just the far hand beyond reach.
            let lag = path(feet, at(1_130_000, 1_088_000));
            assert!(allowed(lag, reach, [hands[1]; 2]));
            assert!(!allowed(lag, reach, hands));
            assert!(!allowed(lag, reach, [hands[1], hands[0]]));
            // Closing up by 800 mm instead takes the body inside the load.
            let close = path(feet, at(662_000, 637_000));
            assert!(!allowed(close, reach, hands));
            let turn = Quat::from_yaw_mdeg(sign * 2_000).unwrap();
            let samples = [p, (p.0, turn)];
            let arc = Sweep::new(&load, origin, samples).unwrap();
            let step = path(feet, turn.rotate(feet).unwrap());
            assert_eq!(
                contact_clear(&arc, step, step.feet, reach, hands, samples),
                Some(true)
            );
        }
    }

    #[test]
    fn body_chords_keep_contact_allow_escape_and_respect_different_elevations() {
        let along = path(Vec3::ZERO, Vec3::new(1_000_000, 0, 0));
        let point = |x, y, z| path(Vec3::new(x, y, z), Vec3::new(x, y, z));
        assert!(apart(along, point(500_000, 0, 560_000)));
        assert!(!apart(along, point(500_000, 0, 559_999)));
        assert!(apart(along, point(500_000, 1_750_000, 0)));
        assert!(!apart(along, point(500_000, 1_749_999, 0)));
        assert!(apart(along, point(-300_000, 0, 0)));
        assert!(!apart(along, point(300_000, 0, 0)));
    }

    #[test]
    fn a_turn_sweeps_the_corner_but_can_pass_above_a_shorter_body() {
        let p = Vec3::new(0, 1_000_000, 0);
        let a = (p, Quat::IDENTITY);
        let b = (p, Quat::from_yaw_mdeg(90_000).unwrap());
        let q = Vec3::new(660_000, 0, -660_000);
        let mut other = path(q, q);
        let sweep =
            |samples| Sweep::new(&Load::board(), (Vec3::ZERO, Quat::IDENTITY), samples).unwrap();
        assert!(sweep([a, a]).clear(other));
        assert!(sweep([b, b]).clear(other));
        assert!(!sweep([a, b]).clear(other));
        other.height = 600_000;
        assert!(sweep([a, b]).clear(other));
    }

    #[test]
    fn an_upright_load_can_turn_about_its_foot_instead_of_its_middle() {
        // A 1.4 m part tilted 24 degrees, with its foot in the crew slot.
        let tilt = Quat::new(1_050_277_989, 223_243_478, 0, 0).unwrap();
        let half = Vec3::new(50_000, 700_000, 50_000);
        let middle = Vec3::new(0, half.y, 0);
        let load = Load {
            half,
            middle,
            turn: tilt,
            above: tilt.rotate(middle).unwrap().y,
            ..Load::board()
        };
        let a = (Vec3::new(0, 150_000, 0), Quat::IDENTITY);
        let b = (a.0, Quat::from_yaw_mdeg(30_000).unwrap());
        let sweep = Sweep::new(&load, (Vec3::ZERO, tilt), [a, b]).unwrap();
        let bystander = Vec3::new(400_000, 0, 693_000);
        assert!(!sweep.clear(path(bystander, bystander)));
        let away = Vec3::new(1_200_000, 0, 693_000);
        assert!(sweep.clear(path(away, away)));
    }

    #[test]
    fn a_body_at_full_length_needs_room_for_both_carrier_and_load() {
        let upright = path(Vec3::ZERO, Vec3::ZERO);
        let long = Path {
            length: upright.height,
            ..upright
        };
        let at = |z| Vec3::new(0, 0, z);
        let across = |z| path(at(3_000_000), at(z));
        assert!(apart(upright, across(1_500_000)));
        assert!(!apart(long, across(2_309_999)));
        assert!(apart(long, across(2_310_000)));
        let sample = (Vec3::new(0, 1_000_000, 1_500_000), Quat::IDENTITY);
        let load = Load::board();
        let sweep = Sweep::new(&load, load.held().unwrap(), [sample; 2]).unwrap();
        assert!(sweep.clear(upright));
        assert!(!sweep.clear(long));
        let height = i64::MAX / 1000 * 1000;
        let tall = Path {
            height,
            length: height,
            ..upright
        };
        assert!(!apart(tall, across(3_000_000)));
        assert!(!sweep.clear(tall));
    }
}
