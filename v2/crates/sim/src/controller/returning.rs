//! A link stopped by occupied material still owns the walker's support.
//! Retreat follows only the prefix already walked, back to the original floor.
use super::*;
use replica::tree::Tree;
use std::sync::Arc;

#[derive(Clone)]
pub(super) struct Trip {
    pub(super) driver: Option<Driver>,
    start: Pose,
    line: Arc<[Vec3]>,
    pub(super) wait: u32,
    pub(super) returning: bool,
    guarded: bool,
    waiting: Option<Id>,
}

impl Trip {
    pub(super) fn new(body: &Moved, track: &Track) -> Box<Self> {
        Box::new(Self {
            driver: None,
            start: body.pose,
            line: track.line.clone().into(),
            wait: 0,
            returning: false,
            guarded: false,
            waiting: None,
        })
    }
}

impl Slot {
    pub(super) fn returning(&self) -> bool {
        self.trip.as_ref().is_some_and(|trip| trip.returning)
    }

    /// A stopped or replaced walk must not resume in the old direction when the load moves.
    pub(super) fn release_crossing(&mut self) {
        if self
            .trip
            .as_ref()
            .is_some_and(|trip| trip.wait != 0 && trip.driver.is_some())
        {
            self.return_along_link();
        }
    }

    pub(super) fn blocked_link(&mut self, id: Id, out: &mut Gave) {
        let Some(trip) = self.trip.as_mut().filter(|t| !t.returning) else {
            return;
        };
        // A faster follower can catch up again after the obstruction disappears.
        trip.guarded = true;
        trip.wait += 1;
        let driver = trip.driver;
        let pending = trip.wait < LANDING_WAIT;
        let owned = driver.is_none_or(|d| self.steers(d).is_ok());
        if pending && owned {
            return;
        }
        self.return_along_link();
        if owned && driver.is_some() {
            out.refused.push((
                id,
                Refusal {
                    name: "goal-unreachable",
                    detail: "the crossing is blocked and the body will return when clear".into(),
                },
            ));
        }
    }

    fn return_along_link(&mut self) {
        let (Some(trip), Some(track)) = (&mut self.trip, &mut self.track) else {
            return;
        };
        if trip.returning {
            return;
        }
        trip.returning = true;
        trip.wait = 0;
        let used = trip.line.len() - track.line.len();
        track.line = trip.line[..used]
            .iter()
            .rev()
            .copied()
            .chain([trip.start.position])
            .collect();
        self.track_len = line_len(self.moved.pose.position, &track.line);
        track.to = trip.start.frame.node;
        track.arrive = None;
        // Landing alternatives and the old bounded landing apply only in the original direction.
        track.hold = false;
        self.lands = Some(self.ground);
        self.back = None;
        self.held = false;
        self.ends.clear();
        self.along = None;
        self.landing = 0;
    }

    pub(super) fn can_land_back(
        &self,
        surfaces: Option<&BTreeMap<Id, Surface>>,
        dt: Micros,
    ) -> bool {
        let Some(trip) = &self.trip else { return false };
        let p = trip.start;
        let id = self.moved.id;
        let Some(floor) = surfaces.and_then(|m| m.get(&p.frame.node)) else {
            return false;
        };
        floor
            .place_built(id, p.frame, p.position, p.orientation, self.build)
            .is_ok_and(|b| b.pose == p)
            && self.track.clone().is_some_and(|mut t| {
                t.step_line(self.moved.pose.position, dt, true)
                    .is_ok_and(|end| floor.check_headroom(&self.moved, end).is_ok())
            })
    }
}

impl Controller {
    pub(crate) fn returning(&self, body: Id) -> bool {
        self.get(body).is_some_and(Slot::returning)
    }

    pub(super) fn guarded_link(&self, id: Id) -> bool {
        self.get(id)
            .and_then(|s| s.trip.as_ref())
            .is_some_and(|t| t.guarded)
    }

    /// A new destination waits for a supported starting point. Bound each order's
    /// own wait while the physical return stays blocked. A step resets the clock.
    pub(crate) fn return_timed_out(&mut self, body: Id, order: Id) -> bool {
        let Some(t) = self
            .bodies
            .get_mut(&body)
            .and_then(|s| s.trip.as_mut())
            .filter(|t| t.returning)
        else {
            return false;
        };
        if t.waiting.replace(order) != Some(order) {
            t.wait = 0;
        }
        t.wait += 1;
        t.wait == LANDING_WAIT
    }

    /// A blocked crosser is still there. In particular a following walker must
    /// not run into it. Compare both intended paths, and allow either to stand.
    pub(super) fn reserve_crossings(
        &self,
        tree: Option<&Tree>,
        paths: &mut BTreeMap<Id, [Moved; 2]>,
        blocked: &mut Vec<Id>,
    ) {
        let mut pending: BTreeSet<_> = self
            .crossing
            .iter()
            .copied()
            .filter(|id| self.guarded_link(*id) || blocked.contains(id))
            .collect();
        while let Some(id) = pending.pop_first() {
            let Some(a) = self.get(id) else { continue };
            let stood = [a.moved; 2];
            for other in self.ids().filter(|&who| who != id) {
                let Some(b) = self.get(other) else { continue };
                if let Some(&step) = paths.get(&other)
                    && b.glide.is_none()
                    && step[0].pose != step[1].pose
                    && apart(tree, a, stood, b, step) == Some(false)
                {
                    paths.remove(&other);
                    blocked.push(other);
                    if b.trip.is_some() {
                        pending.insert(other);
                    }
                }
                // Before its first step a checked return only restores the current support.
                if let Some(&step) = paths.get(&id)
                    && (a.track_started
                        || !a.returning()
                        || step[0].pose.position != step[1].pose.position
                        || step[0].pose.frame != step[1].pose.frame)
                    && (apart(tree, a, step, b, [b.moved; 2]) != Some(true)
                        || paths
                            .get(&other)
                            .is_some_and(|&path| apart(tree, a, step, b, path) != Some(true)))
                {
                    paths.remove(&id);
                    blocked.push(id);
                }
            }
        }
    }
}

fn point(tree: Option<&Tree>, node: Id, pose: Pose) -> Option<Vec3> {
    use crate::ground::scene::{slot_point, xform_to};
    let Frame { node: from, slot } = pose.frame;
    let mut at = pose.position;
    if let Some(slot) = slot {
        at = at
            .plus(slot_point(tree?, tree?.handle(from)?, slot)?)
            .ok()?;
    }
    if from == node {
        return Some(at);
    }
    let tree = tree?;
    let transform = |id| xform_to(tree, tree.handle(id)?, tree.root()).ok();
    let world = transform(from)?.point(at).ok()?;
    let frame = transform(node)?;
    frame.rot.unrotate(world.minus(frame.pos).ok()?).ok()
}

/// Project the two upright paths onto their common horizontal plane. Check
/// the closest point of the relative chord using only bounded integer products.
fn apart(
    tree: Option<&Tree>,
    a: &Slot,
    first: [Moved; 2],
    b: &Slot,
    second: [Moved; 2],
) -> Option<bool> {
    let node = a.moved.pose.frame.node;
    let relative = |i: usize| {
        point(tree, node, second[i].pose)?
            .minus(point(tree, node, first[i].pose)?)
            .ok()
    };
    let (p, q) = (relative(0)?, relative(1)?);
    if p.y.min(q.y) >= a.build.height_mm * 1000 || p.y.max(q.y) <= -b.build.height_mm * 1000 {
        return Some(true);
    }
    let extra = |s: &Slot| {
        if s.moved.pose.frame.slot.is_some() || s.input.stance == Stance::Lie {
            s.build.height_mm
        } else {
            0
        }
    };
    let room = (a.build.size.apart_mm(b.build.size) + extra(a) + extra(b)) * 1000;
    if p.x.min(q.x) >= room
        || p.x.max(q.x) <= -room
        || p.z.min(q.z) >= room
        || p.z.max(q.z) <= -room
    {
        return Some(true);
    }
    let (x, z) = (i128::from(p.x), i128::from(p.z));
    let (u, v) = (i128::from(q.x), i128::from(q.z));
    let (dx, dz) = (u - x, v - z);
    let square = |x: i128, z: i128| x.checked_mul(x)?.checked_add(z.checked_mul(z)?);
    let len = square(dx, dz)?;
    let dot = x.checked_mul(dx)?.checked_add(z.checked_mul(dz)?)?;
    let r2 = i128::from(room).pow(2);
    Some(if dot >= 0 {
        // An existing overlap may open. Do not land a return still inside it.
        let at = first[1].pose.position;
        let landing = first[0].pose.position != at
            && a.trip
                .as_ref()
                .is_some_and(|t| t.returning && at == t.start.position);
        square(x, z)? >= r2
            || ((x, z) != (u, v)
                && (!landing || square(u, v)? >= r2)
                && p.y < a.build.height_mm * 1000
                && p.y > -b.build.height_mm * 1000)
    } else if dot <= -len {
        square(u, v)? >= r2
    } else {
        let cross = x.checked_mul(dz)?.checked_sub(z.checked_mul(dx)?)?;
        cross.checked_mul(cross)? >= r2.checked_mul(len)?
    })
}
