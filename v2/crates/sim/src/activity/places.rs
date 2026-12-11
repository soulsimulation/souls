//! Members take their places when a group activity starts (0.135 G3). A role may say where its members stand, in
//! the activity's own frame ([`replica::activity::Role::stands`]: a point and a facing each, the k-th member the
//! k-th). When such an activity starts, its frame is set once from where its members stand: its origin their middle,
//! turned so the first member's place lies the way that member stands from the middle (so nobody crosses over).
//! Each member then walks to its place by an ordinary walk and turns to its facing (worldd's `Bodies::take_places`);
//! the activity's moves begin once every member has taken its place ([`super::Activities::placed`]).
//!
//! A role may instead stand its members in a shape sized by how many it has (#6481, [`replica::activity::Role::shape`]):
//! a ring, rows, a line or pairs, worked out by [`replica::arrange::around`] for the members it has now ([`in_shapes`]).
//! When one joins or leaves such an activity after it started, every member takes its place again, so the shape closes
//! up; the frame stays the one set at the start, but for a shape that closes up after a leave, which moves off bodies at
//! rest that are not its members (the leavers, standing where they stood) until its places keep their room from them
//! ([`clear_of`], #7111).

use std::collections::BTreeSet;

use replica::activity::Role;
use replica::effects::Refusal;
use replica::encode::Name;
use replica::kinds::sizes::Size;
use replica::pose::{Quat, Vec3};

type R<T> = Result<T, Refusal>;

/// The length of `(x, z)` on the ground, µm.
pub fn len(x: i64, z: i64) -> i64 {
    (i128::from(x).pow(2) + i128::from(z).pow(2)).isqrt() as i64
}

/// The yaw (millidegrees) that turns +x toward `(x, z)`, to the nearest millidegree: an integer search over T4's
/// rotation, as `carry::yaw_toward`, so no float.
pub fn yaw_of(x: i64, z: i64) -> R<i64> {
    let q = crate::activity::carry::yaw_toward([x, z])?;
    // The millidegree whose rotation is `q`: found by its effect on +x, searched in whole degrees then refined.
    let target = q.rotate(Vec3::new(1 << 20, 0, 0)).map_err(pose)?;
    let off = |m: i64| -> R<i128> {
        let v = Quat::from_yaw_mdeg(m)
            .map_err(pose)?
            .rotate(Vec3::new(1 << 20, 0, 0))
            .map_err(pose)?;
        Ok(i128::from(v.x - target.x).pow(2) + i128::from(v.z - target.z).pow(2))
    };
    let mut best = (0, i128::MAX);
    for d in 0..360 {
        let e = off(d * 1000)?;
        if e < best.1 {
            best = (d * 1000, e);
        }
    }
    let base = best.0;
    for m in base - 1000..=base + 1000 {
        let e = off(m)?;
        if e < best.1 {
            best = (m, e);
        }
    }
    Ok(best.0)
}

fn pose(e: replica::pose::PoseRefusal) -> Refusal {
    Refusal {
        name: "place-pose",
        detail: format!("{e:?}"),
    }
}

/// An activity's frame: its origin (µm, the ground's frame) and its turn (millidegrees of yaw).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    pub origin: Vec3,
    pub yaw: i64,
}

impl Frame {
    /// The frame for members standing at `at` whose first takes the place `first` (in the activity's frame): its
    /// origin their middle, turned so `first` lies the way that member stands from the middle.
    pub fn of(at: &[Vec3], first: Vec3) -> R<Frame> {
        let n = at.len().max(1) as i64;
        let sum = at.iter().fold((0i64, 0i64), |s, p| (s.0 + p.x, s.1 + p.z));
        let origin = Vec3::new(sum.0 / n, at.first().map_or(0, |p| p.y), sum.1 / n);
        let Some(a) = at.first() else {
            return Ok(Frame { origin, yaw: 0 });
        };
        let (ux, uz) = (a.x - origin.x, a.z - origin.z);
        if len(ux, uz) == 0 || len(first.x, first.z) == 0 {
            return Ok(Frame { origin, yaw: 0 });
        }
        Ok(Frame {
            origin,
            yaw: yaw_of(ux, uz)? - yaw_of(first.x, first.z)?,
        })
    }

    /// Where a place `p` with facing `yaw` (in the activity's frame) is: a point on the ground and a facing. A stand's
    /// `yaw` turns the frame's +z, the way the member looks, as a kind's stand point's does; a body's facing turns its
    /// +x to look there (the one rule, `crate::controller::facing_toward`; the page draws +x ahead), so a quarter turn
    /// less.
    pub fn place(&self, p: Vec3, yaw: i64) -> R<(Vec3, Quat)> {
        let q = Quat::from_yaw_mdeg(self.yaw).map_err(pose)?;
        let d = q.rotate(Vec3::new(p.x, 0, p.z)).map_err(pose)?;
        let at = Vec3::new(self.origin.x + d.x, self.origin.y, self.origin.z + d.z);
        let facing =
            Quat::from_yaw_mdeg((self.yaw + yaw - 90_000).rem_euclid(360_000)).map_err(pose)?;
        Ok((at, facing))
    }
}

/// Where each member of an activity whose members stand in pairs stands (#6491): the place of its pair's index and its
/// side in that pair ([`replica::activity::Node::pair_place`], [`replica::arrange::pair_places`]); none for one in no
/// pair.
pub fn in_pairs(
    node: &replica::activity::Node,
    a: &replica::arrange::Arrange,
) -> Vec<Option<(Vec3, i64)>> {
    node.members
        .iter()
        .map(|m| {
            let (k, side) = node.pair_place(m.body)?;
            Some(replica::arrange::pair_places(a, k)[side])
        })
        .collect()
}

/// The stands of the members of `members` that stand in a shape (#6481), in the order the activity holds them: each
/// member's own role's name and the role whose shape it stands in ([`replica::activity::ActivityKind::arranged`]),
/// none for a member that stands in none (then its stand here is none). The members of one shape stand in it in the
/// order the activity holds them, those of other roles first (a lead at a ring's first place), each the place of its
/// index among them in the shape [`replica::arrange::around`] works out for their count: so a leave moves every later
/// member up one place and leaves no gap, and a restart, holding the members in the same order, gives each the same.
///
/// `sizes` are the members' body sizes, in the same order (#7081; a member none is given for is a standard body): a
/// shape is spaced by its members' rooms ([`replica::arrange::around_sized`]), so each one's place can be granted.
pub fn in_shapes(
    members: &[(Option<&Name>, Option<&Role>)],
    sizes: &[Size],
) -> Vec<Option<(Vec3, i64)>> {
    let mut out = vec![None; members.len()];
    let mut seen = BTreeSet::new();
    for (_, s) in members {
        let Some(s) = s.filter(|s| seen.insert(s.name.clone())) else {
            continue;
        };
        let Some(shape) = s.shape else {
            continue;
        };
        let mut group: Vec<usize> = (0..members.len())
            .filter(|&i| members[i].1.is_some_and(|a| a.name == s.name))
            .collect();
        group.sort_by_key(|&i| (members[i].0 == Some(&s.name), i));
        // #6491: pairs stand pair by pair, two by two in this order, each pair's places its own whatever the count.
        // #7081: any other shape is spaced by its members' rooms.
        let all: Vec<(Vec3, i64)> = if shape.shape == replica::arrange::Shape::Pairs {
            (0..group.len())
                .map(|k| replica::arrange::pair_places(&shape, k / 2)[k % 2])
                .collect()
        } else {
            let of: Vec<Size> = group
                .iter()
                .map(|&i| sizes.get(i).copied().unwrap_or(Size::Standard))
                .collect();
            replica::arrange::around_sized(&shape, group.len() as u64, &of)
        };
        for (k, i) in group.into_iter().enumerate() {
            out[i] = all.get(k).copied();
        }
    }
    out
}

/// How far apart the shifts a shape that closes up is tried at, µm ([`clear_of`]).
const SHIFT_STEP: i64 = 100_000;
/// In how many ways round a shape that closes up is tried shifted ([`clear_of`]).
const SHIFT_WAYS: i64 = 32;

/// How far to shift a shape that closes up after a leave (#7111), µm on the ground (x, z): none when its places keep
/// their room ([`replica::arrange::room_um`]) from every body at rest that is not its member, else the least shift
/// that gives them it, tried 100 mm at a time in 32 ways round, out to the shape's reach from `middle` and the most
/// room beyond; none when no shift does (then a member whose place is kept is left off it, as before). A shift is
/// taken only when no fewer of the places can be stood on than unshifted: `stood` counts those of the places shifted
/// so that the ground holds and their members can reach (the world's own ground, never guessed here). `places` are the
/// members' places with their bodies' sizes; `still`, each body at rest that is not a member, where it stands and its
/// size. A leaver stays where it stood, on or beside the smaller shape's places: the shape moves off it, by its
/// members' ordinary walks, and nobody else is moved.
pub fn clear_of(
    places: &[(Vec3, Size)],
    still: &[(Vec3, Size)],
    middle: Vec3,
    mut stood: impl FnMut((i64, i64)) -> usize,
) -> (i64, i64) {
    let sq = |x: i64, z: i64| i128::from(x).pow(2) + i128::from(z).pow(2);
    let most = places
        .iter()
        .flat_map(|(_, a)| {
            still
                .iter()
                .map(move |(_, b)| replica::arrange::room_um(*a, *b))
        })
        .max()
        .unwrap_or(0);
    let reach = places
        .iter()
        .map(|(p, _)| len(p.x - middle.x, p.z - middle.z))
        .max()
        .unwrap_or(0);
    let bound = reach.saturating_add(most);
    // Only a body within the farthest shift, the shape's reach and its room of the middle can keep a place.
    let far = i128::from(bound.saturating_add(reach).saturating_add(most)).pow(2);
    let near: Vec<(Vec3, Size)> = still
        .iter()
        .filter(|(o, _)| sq(o.x - middle.x, o.z - middle.z) < far)
        .copied()
        .collect();
    let clear = |v: (i64, i64)| {
        places.iter().all(|(p, a)| {
            near.iter().all(|(o, b)| {
                sq(p.x + v.0 - o.x, p.z + v.1 - o.z)
                    >= i128::from(replica::arrange::room_um(*a, *b)).pow(2)
            })
        })
    };
    if near.is_empty() || clear((0, 0)) {
        return (0, 0);
    }
    let unshifted = stood((0, 0));
    let ways: Vec<Vec3> = (0..SHIFT_WAYS)
        .filter_map(|k| {
            Quat::from_yaw_mdeg(k * 360_000 / SHIFT_WAYS)
                .ok()?
                .rotate(Vec3::new(0, 0, 1_000_000))
                .ok()
        })
        .collect();
    let mut r = SHIFT_STEP;
    while r <= bound {
        for w in &ways {
            let v = (w.x * r / 1_000_000, w.z * r / 1_000_000);
            if clear(v) && stood(v) >= unshifted {
                return v;
            }
        }
        r += SHIFT_STEP;
    }
    (0, 0)
}

/// Where each member of a pair will stand once it has taken its place, before the pair starts (0.134 T1's accept
/// reads a touch's reach from there). `members` are in the order the activity will hold them, each with its role
/// and where it stands now (its node and position, `sim::index::place_of`; none when not known). The rule is
/// [`super::Activities::pending_places`]' for members none of whom holds a stand yet: the k-th member of a role takes
/// its role's k-th stand; the frame is set from where all of them stand, on one node, turned by the first member
/// given a stand; members in a shape (#6481) take theirs as [`in_shapes`] gives them, the shape the first of the
/// members' roles with one, spaced by `sizes`, the members' body sizes in the same order (#7081). A member keeps where it stands (none) when its role names no stand or none is left, when the
/// members are not all on one node, when the frame cannot be set, or when it stands farther from the middle than its
/// role's `within`.
pub fn ahead(
    members: &[(&Role, Option<(replica::ids::Id, Vec3)>)],
    sizes: &[Size],
) -> Vec<Option<Vec3>> {
    let shaped = members.iter().map(|m| m.0).find(|r| r.shape.is_some());
    let arranged: Vec<(Option<&Name>, Option<&Role>)> = members
        .iter()
        .map(|(r, _)| {
            let a = match (r.shape, r.stands.is_empty()) {
                (Some(_), _) => Some(*r),
                (None, true) => shaped,
                (None, false) => None,
            };
            (Some(&r.name), a)
        })
        .collect();
    let in_shape = in_shapes(&arranged, sizes);
    let mut stands = Vec::new();
    for (i, (role, _)) in members.iter().enumerate() {
        if arranged[i].1.is_some() {
            stands.push(in_shape[i]);
            continue;
        }
        let k = members[..i]
            .iter()
            .filter(|(r, _)| r.name == role.name)
            .count();
        stands.push(role.stands.get(k).copied());
    }
    let none = vec![None; members.len()];
    let Some(pos) = members.iter().map(|m| m.1).collect::<Option<Vec<_>>>() else {
        return none;
    };
    let Some(node) = pos.first().map(|p| p.0) else {
        return none;
    };
    if pos.iter().any(|p| p.0 != node) {
        return none;
    }
    let first = stands
        .iter()
        .find_map(|s| s.map(|s| s.0))
        .unwrap_or(Vec3::ZERO);
    let pts: Vec<Vec3> = pos.iter().map(|p| p.1).collect();
    let Ok(f) = Frame::of(&pts, first) else {
        return none;
    };
    members
        .iter()
        .zip(stands)
        .zip(pts)
        .map(|(((role, _), s), p)| {
            let (dx, dz) = (i128::from(p.x - f.origin.x), i128::from(p.z - f.origin.z));
            let near = role
                .within
                .is_none_or(|w| dx * dx + dz * dz <= i128::from(w).pow(2));
            let (at, yaw) = s.filter(|_| near)?;
            f.place(at, yaw).ok().map(|(p, _)| p)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const M: i64 = 1_000_000;

    /// Two members facing each other 0.6 m apart take hold hands' places, side by side 0.5 m apart, the first where
    /// it stood: no one crosses over.
    #[test]
    fn g3_the_frame_keeps_each_member_on_its_side() {
        let at = [Vec3::new(0, 0, 0), Vec3::new(600_000, 0, 0)];
        let first = Vec3::new(-250_000, 0, 0);
        let f = Frame::of(&at, first).unwrap();
        assert_eq!(f.origin, Vec3::new(300_000, 0, 0));
        let (p1, q1) = f.place(first, 0).unwrap();
        let (p2, q2) = f.place(Vec3::new(250_000, 0, 0), 0).unwrap();
        assert!(
            (p1.x - 50_000).abs() < 2_000 && p1.z.abs() < 2_000,
            "{p1:?}"
        );
        assert!(
            (p2.x - 550_000).abs() < 2_000 && p2.z.abs() < 2_000,
            "{p2:?}"
        );
        assert_eq!(q1, q2, "both face the same way");
        // Turned a quarter: the first member stands north of the middle.
        let at = [Vec3::new(0, 0, M), Vec3::new(0, 0, -M)];
        let f = Frame::of(&at, first).unwrap();
        let (p1, _) = f.place(first, 0).unwrap();
        assert!(
            p1.x.abs() < 2_000 && (p1.z - 250_000).abs() < 2_000,
            "{p1:?}"
        );
    }
}
