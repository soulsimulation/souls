//! A local way round an outsider's stationary carried material and its holders.
use super::{Carried, Controller, Moved, View, node_of};
use crate::ground::grow_box;
use replica::kinds::sizes::Size;
use replica::pose::Vec3;
use std::collections::BTreeSet;

type Point = [i64; 2];
type Quad = [Point; 4];

/// Extra clearance around a waypoint allows for rounding and for small diversions by the walk's passing guard.
const WAYPOINT_ROOM: i64 = 60;
const ROUTE_ROOM: i64 = 15;

pub(super) fn corner(
    controller: &Controller,
    town: &View<'_>,
    me: &Moved,
    carried: &[Carried],
    aim: Point,
) -> Option<Point> {
    let at = me.pose.position;
    let from = [at.x, at.z];
    if from == aim {
        return None;
    }
    let size = controller.build(me.id)?.size;
    let node = node_of(me);
    let body_band = |body: &Moved| {
        let y = body.pose.position.y;
        [y, y + body.height_mm * 1000]
    };
    let [low, high] = body_band(me);
    let overlaps = |[a, b]: [i64; 2]| a < high && b > low;
    let mut obstacles = Vec::new();
    let mut holders = BTreeSet::new();
    for load in carried {
        if load.node != node || load.velocity != Vec3::ZERO || load.carriers.contains(&me.id) {
            continue;
        }
        let Some((ring, band)) = load.outline else {
            continue;
        };
        if !load.carriers.iter().all(|&id| {
            controller
                .body(id)
                .is_some_and(|b| node_of(b) == node && b.linear == Vec3::ZERO)
        }) {
            continue;
        }
        if overlaps(band) {
            obstacles.push(Obstacle::material(ring, size));
        }
        holders.extend(load.carriers.iter().copied());
    }
    for id in holders {
        let (Some(other), Some(build)) = (controller.body(id), controller.build(id)) else {
            continue;
        };
        let Vec3 { x, z, .. } = other.pose.position;
        if overlaps(body_band(other)) {
            obstacles.push(Obstacle::holder([x, z], size, build.size));
        }
    }
    detour(from, aim, &obstacles, |a, b| {
        town.clear_level_from(me, a, b)
    })
}

enum Obstacle {
    Material {
        ring: Quad,
        room: Quad,
        corners: Quad,
    },
    Holder {
        at: Point,
        room: [Point; 8],
        corners: [Point; 8],
    },
}

impl Obstacle {
    fn material(ring: Quad, size: Size) -> Self {
        // The sweep needs one separating face for the entire step. Even a
        // diagonal outside the rounded footprint can switch faces mid-step.
        let grow = |extra| {
            let d = i128::from((size.radius_mm() + extra) * 1000);
            std::array::from_fn(|i| {
                let offset = |j: usize| {
                    let v = delta(ring[i], ring[j]);
                    let length = dot(v, v).isqrt().max(1);
                    v.map(|x| (i128::from(x) * d / length) as i64)
                };
                let u = offset((i + 1) % 4);
                let v = offset((i + 3) % 4);
                std::array::from_fn(|k| ring[i][k] + u[k] + v[k])
            })
        };
        Self::Material {
            ring,
            room: grow(ROUTE_ROOM),
            corners: grow(WAYPOINT_ROOM),
        }
    }

    fn holder([x, z]: Point, me: Size, other: Size) -> Self {
        // A tiny square grown by the pair's required spacing circumscribes the round body.
        let ring = [
            [x - 1, z - 1],
            [x + 1, z - 1],
            [x + 1, z + 1],
            [x - 1, z + 1],
        ];
        let grow = |extra| grow_box(&ring, me.apart_mm(other) + extra).expect("nonzero square");
        Self::Holder {
            at: [x, z],
            room: grow(ROUTE_ROOM),
            corners: grow(WAYPOINT_ROOM),
        }
    }

    fn clear(&self, a: Point, b: Point) -> bool {
        let d = delta(b, a);
        match self {
            Self::Material { ring, room, .. } => {
                // As in the stationary sweep, a walker already close to a
                // corner can leave when the entire load lies behind the step.
                outside_face(a, b, room)
                    || (a != b && ring.iter().all(|&p| dot(delta(a, p), d) >= 0))
            }
            Self::Holder { at, room, .. } => {
                outside_face(a, b, room)
                    || (a != b
                        && (dot(delta(a, *at), d) >= 0
                            || room.iter().all(|&p| side(a, b, p) >= 0)
                            || room.iter().all(|&p| side(a, b, p) <= 0)))
            }
        }
    }
}

fn delta(a: Point, b: Point) -> Point {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: Point, b: Point) -> i128 {
    i128::from(a[0]) * i128::from(b[0]) + i128::from(a[1]) * i128::from(b[1])
}

fn side(a: Point, b: Point, p: Point) -> i128 {
    let [x, z] = delta(b, a);
    dot([-z, x], delta(p, a))
}

fn outside_face(a: Point, b: Point, ring: &[Point]) -> bool {
    (0..ring.len()).any(|i| {
        let p = ring[i];
        let q = ring[(i + 1) % ring.len()];
        let inside = side(p, q, ring[(i + 2) % ring.len()]).signum();
        let outside = |r| side(p, q, r) * inside <= 0;
        inside != 0 && outside(a) && outside(b)
    })
}

/// A long straight walk can pass far from a corner yet change separating
/// faces. Offer the crossing of its diagonal as a waypoint on that walk,
/// subject to the same clearance and support tests as every other vertex.
fn crossing(a: Point, b: Point, p: Point, q: Point) -> Option<Point> {
    let (u, v) = (side(p, q, a), side(p, q, b));
    if u.signum() == v.signum() || u == 0 || v == 0 {
        return None;
    }
    let along = |i: usize| {
        let n = i128::from(b[i] - a[i]).checked_mul(u)?;
        Some(a[i] + i64::try_from(n / (u - v)).ok()?)
    };
    Some([along(0)?, along(1)?])
}

fn detour(
    from: Point,
    aim: Point,
    obstacles: &[Obstacle],
    supported: impl Fn(Point, Point) -> bool,
) -> Option<Point> {
    let clear = |a, b| obstacles.iter().all(|o| o.clear(a, b));
    if clear(from, aim) {
        return None;
    }
    let mut nodes = vec![from, aim];
    let mut offer = |p| {
        if p != from && p != aim && clear(p, p) {
            nodes.push(p);
        }
    };
    for obstacle in obstacles {
        match obstacle {
            Obstacle::Material { ring, corners, .. } => {
                for (&p, &q) in ring.iter().zip(corners) {
                    offer(q);
                    if let Some(r) = crossing(from, aim, p, q) {
                        offer(r);
                    }
                }
            }
            Obstacle::Holder { corners, .. } => corners.iter().copied().for_each(&mut offer),
        }
    }
    first_corner(&nodes, |a, b| clear(a, b) && supported(a, b))
}

/// First vertex of the shortest supported polyline, with the direct goal at index 1.
fn first_corner(nodes: &[Point], visible: impl Fn(Point, Point) -> bool) -> Option<Point> {
    let mut distance = vec![u128::MAX; nodes.len()];
    let mut visited = vec![false; nodes.len()];
    let mut first = vec![None; nodes.len()];
    distance[0] = 0;
    loop {
        let i = (0..nodes.len())
            .filter(|&k| !visited[k] && distance[k] != u128::MAX)
            .min_by_key(|&k| distance[k])?;
        if i == 1 {
            return first[i];
        }
        visited[i] = true;
        let a = nodes[i];
        for (j, &b) in nodes.iter().enumerate() {
            if visited[j] {
                continue;
            }
            let dx = i128::from(a[0] - b[0]);
            let dz = i128::from(a[1] - b[1]);
            let d = distance[i] + (dx * dx + dz * dz).isqrt() as u128;
            if d < distance[j] && visible(a, b) {
                distance[j] = d;
                first[j] = first[i].or(Some(b));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // The top right corner of a broad panel, away from either holder.
    const PANEL: Quad = [
        [0, 0],
        [0, -2_000_000],
        [-4_000_000, -2_000_000],
        [-4_000_000, 0],
    ];

    #[test]
    fn a_walk_changing_faces_takes_a_supported_square_corner() {
        let panel = Obstacle::material(PANEL, Size::Standard);
        let (a, b) = ([320_000, 140_000], [140_000, 320_000]);
        assert!(!panel.clear(a, b));
        assert!(!panel.clear([290_000, 170_000], [260_000, 200_000]));
        let obstacles = [panel];
        let corner = [340_000, 340_000];
        for (from, aim) in [(a, b), (b, a)] {
            let p = detour(from, aim, &obstacles, |_, _| true).unwrap();
            assert_eq!(p, corner);
            assert!(from[0].min(p[0]) >= 295_000 || from[1].min(p[1]) >= 295_000);
            assert!(aim[0].min(p[0]) >= 295_000 || aim[1].min(p[1]) >= 295_000);
            // No support around the far side or under the nearby corner.
            assert_eq!(detour(from, aim, &obstacles, |_, to| to == aim), None);
            assert_eq!(detour(from, aim, &obstacles, |_, to| to != aim), None);
        }
    }

    #[test]
    fn the_detour_follows_the_panels_own_axes() {
        let rotate = |[x, z]: Point| [(3 * x - 4 * z) / 5, (4 * x + 3 * z) / 5];
        let panel = Obstacle::material(PANEL.map(rotate), Size::Standard);
        let (a, b) = (rotate([320_000, 140_000]), rotate([140_000, 320_000]));
        assert_eq!(
            detour(a, b, &[panel], |_, _| true),
            Some(rotate([340_000, 340_000]))
        );
    }

    #[test]
    fn the_walk_can_leave_a_corner_inside_the_margin() {
        let panel = Obstacle::material(PANEL, Size::Standard);
        let start = [220_000, 220_000];
        let end = [220_000, 520_000];
        assert!(!panel.clear(start, start));
        assert!(panel.clear(start, end));
        assert!(!panel.clear(end, start));
        assert!(panel.clear([280_000, -100_000], [340_000, -100_000]));
        assert_eq!(detour(start, end, &[panel], |_, _| true), None);
    }

    #[test]
    fn a_distant_change_of_faces_stays_on_the_straight_walk() {
        let panel = Obstacle::material(PANEL, Size::Standard);
        let (a, b) = ([2_000_000, 0], [0, 2_000_000]);
        assert_eq!(
            detour(a, b, &[panel], |_, _| true),
            Some([1_000_000, 1_000_000])
        );
    }

    #[test]
    fn a_small_walker_or_holder_keeps_the_full_pair_spacing() {
        for (me, other) in [
            (Size::Small, Size::Small),
            (Size::Standard, Size::Small),
            (Size::Small, Size::Standard),
        ] {
            let holder = Obstacle::holder([0, 0], me, other);
            let (a, b) = ([-1_000_000, 520_000], [1_000_000, 520_000]);
            assert!(!holder.clear(a, b));
            assert!(holder.clear([-1_000_000, 580_000], [1_000_000, 580_000]));
            assert!(holder.clear([0, 560_000], [0, 580_000]));
            let p = detour(a, b, &[holder], |_, _| true).unwrap();
            assert!(p[1] > me.apart_mm(other) * 1000);
        }
    }

    /// #7773, the read of cut 2f: a crew's member the world's contacts say holds something keeps a holder's room from
    /// the spot tables' places ([`crate::walk::Mark::holds`]) whether or not a claim of its runs. One restored without
    /// its claims has none.
    #[test]
    fn i7773_a_holder_with_no_claim_is_marked_as_holding() {
        use crate::host::Runner;
        use crate::mover::Body;
        use replica::bodies::{Class, Family, Resource, SkillShape, Want};
        use replica::encode::Name;
        use replica::ids::{Id, Scope};
        use replica::pose::{Frame, Pose, Quat, Support, Vec3};
        let id = |n| Id::new(Scope([0x73; 16]), n).unwrap();
        let name = |n: &str| Name::new(n).unwrap();
        let family = Family {
            name: name("test:one-hand"),
            resources: vec![Resource {
                name: name("test:hand"),
                class: Class::Manipulator,
                slot: None,
            }],
        };
        let marked = |claimed: bool| {
            let mut r = Runner::new(50_000);
            let body = Body {
                height_mm: 1_700,
                id: id(1),
                pose: Pose {
                    frame: Frame {
                        node: id(2),
                        slot: None,
                    },
                    position: Vec3::ZERO,
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: id(2),
                        height: 0,
                    },
                },
                linear: Vec3::ZERO,
                piece: 0,
                tri: 0,
            };
            r.controller.add(family.clone(), body).unwrap();
            r.crews([id(1)].into());
            r.holders([id(1)].into());
            if claimed {
                let shape = SkillShape {
                    name: name("test:hold"),
                    claims: vec![Want::One(Class::Manipulator)],
                    blocks: Vec::new(),
                    cancelled_by: Vec::new(),
                };
                r.controller.claim(id(1), &shape).unwrap();
            }
            r.marks()[0].holds
        };
        assert!(marked(true), "with its claim");
        assert!(marked(false), "held by its contacts, with no claim");
    }
}
