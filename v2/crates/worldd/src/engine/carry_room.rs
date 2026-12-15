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
    fn reserve(&mut self, rise: i64) -> Option<()> {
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
    fn new(load: &Load, (position, turn): Sample, [(p, a), (q, b)]: [Sample; 2]) -> Option<Self> {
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
        let cos: i128 = a
            .parts()
            .into_iter()
            .zip(b.parts())
            .map(|(u, v)| i128::from(u) * i128::from(v))
            .sum();
        let norm = i128::from(UNIT).pow(2) + NORM_TOLERANCE;
        let swing = if a == b {
            0
        } else {
            (radius * (norm - cos.abs() + 16 * i128::from(UNIT)) + norm - 1) / norm
        };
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
            axes,
            descent: None,
        })
    }

    /// Project the outsider's full upright cylinder, relative to the moving centre. Separating on
    /// one fixed axis throughout the tick is sufficient. An uncertain sweep is held.
    fn clear(&self, outsider: Path) -> bool {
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

pub(super) fn clear(
    tree: &Tree,
    controller: &Controller,
    path: &dyn Fn(Id) -> Option<[Body; 2]>,
    carry: &Carry,
    ends: [Id; 2],
    sample: Option<&[Sample; 2]>,
) -> bool {
    among(
        controller.ids(),
        tree,
        controller,
        path,
        carry,
        ends,
        sample,
    )
}

pub(super) fn among(
    others: impl Iterator<Item = Id>,
    tree: &Tree,
    controller: &Controller,
    path: &dyn Fn(Id) -> Option<[Body; 2]>,
    carry: &Carry,
    ends: [Id; 2],
    sample: Option<&[Sample; 2]>,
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
            Some(sweep)
        }
        None => None,
    };
    // A suspended load keeps its outline until transfer. A side listed on
    // that load may have retired in the meantime. Only live bodies occupy
    // room, including those now resting or seated. Keep missing paths for
    // live bodies as refusals.
    for id in others.filter(|id| controller.body(*id).is_some()) {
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
