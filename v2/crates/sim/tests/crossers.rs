//! #6719: the bodies being carried across a link are out of the near index while they cross, and a walker still
//! sees them, through the frame each crosses in. On N2's test world a walker crosses the doorway into the building's
//! ground floor while a body stands on that floor, then that body crosses out while another stands on the open
//! ground outside. While each crosses: it is one of the controller's crossers and out of
//! the index, and the body standing on the other node sees it in its own frame, within a level of it. Once it lands
//! it is back in the index and no crosser. A crosser taken out of the world is no crosser.
mod common;

use common::{humanoid, id, stand, walk};
use replica::bodies::{Class, SkillShape, Want};
use replica::encode::Name;
use replica::host::Progress;
use replica::ids::Id;
use replica::pose::{Frame, Vec3};
use sim::host::Runner;
use sim::unstick::{Ladder, Rung};
use sim::walk::World;
use sim::walk::town::Town;

const SPEED: i64 = 1_400_000;
const TICK: i64 = 50_000;

/// `p` moved `by` µm toward `to`, on the plan.
fn toward(p: Vec3, to: Vec3, by: i64) -> Vec3 {
    let (dx, dz) = (to.x - p.x, to.z - p.z);
    let len = (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt() as i64;
    Vec3::new(p.x + dx * by / len, p.y, p.z + dz * by / len)
}

/// Point `p` of node `node`'s frame in `top`'s frame, up the tree's places.
fn up_to(tree: &replica::tree::Tree, top: Id, mut node: Id, mut p: Vec3) -> Vec3 {
    while node != top {
        let Some(n) = tree.handle(node).and_then(|h| tree.node(h)) else {
            break;
        };
        let (Some(place), Some(parent)) = (n.place(), n.parent()) else {
            break;
        };
        p = place
            .position
            .plus(place.orientation.rotate(p).unwrap())
            .unwrap();
        node = parent;
    }
    p
}

fn crossing(c: &Runner, who: Id) -> bool {
    c.controller.crossers().any(|b| b.id == who)
}

/// Ticks until `who` is carried across a link: then it is a crosser out of the index, and `sees` (standing on the
/// link's other side) has it near, in its own frame, within a level. Ticks on until it lands: back in the index, no
/// crosser.
fn crossed_and_seen(c: &mut Runner, t: &mut Town, who: Id, sees: Id) {
    let mut seen = 0;
    for tick in 0..600 {
        c.tick(t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        if c.controller.carrying(who).is_some() {
            assert!(crossing(c, who), "tick {tick}: a crosser while it crosses");
            assert!(
                c.controller.near().body(who).is_none(),
                "tick {tick}: out of the index while it crosses"
            );
            let me = c
                .controller
                .body(sees)
                .expect("the one standing")
                .pose
                .position;
            // (seen at any range: what is checked is the frames, not how far the walk skill looks)
            let near = c.near(sees, 50_000_000, t);
            let it = near.iter().find(|n| n.id == who).unwrap_or_else(|| {
                panic!("tick {tick}: the crosser is seen from the other side: {near:?}")
            });
            assert!(
                (it.position.y - me.y).abs() < skills::route::LEVEL,
                "tick {tick}: seen in the standing body's frame, a level of it: {:?} from {me:?}",
                it.position
            );
            seen += 1;
        } else if seen > 0 {
            assert!(!crossing(c, who), "landed: no crosser");
            assert!(
                c.controller.near().body(who).is_some(),
                "landed: back in the index"
            );
            println!("#6719 {who:?} seen across the link for {seen} ticks, then landed");
            return;
        }
    }
    panic!("{who:?} crossed and landed within 30 s (seen {seen} ticks)");
}

#[test]
fn i6719_a_body_crossing_a_link_is_seen_from_either_side_in_the_seers_frame() {
    let (mut t, nodes) = common::town(b"souls/crossers-test/1");
    let (ground, floor) = (nodes["ground"], nodes["building/floor-0"]);
    let inside = Vec3::new(0, 0, -3_000_000);
    let west_at = Vec3::new(-40_000_000, 0, 30_000_000);
    // The doorway on the way in from the west: its end on the ground, and its end on the floor (the floor's frame).
    let west = stand(&t, id(99), ground, west_at);
    let legs = t.plan(&west, floor, inside).expect("a way in");
    let k = legs
        .iter()
        .position(|l| l.link.is_some())
        .expect("a doorway");
    let (link, outer) = (legs[k].link, legs[k].to);
    let back = stand(&t, id(99), floor, inside);
    let legs = t.plan(&back, ground, west_at).expect("a way out");
    let inner = legs
        .iter()
        .find(|l| l.link == link)
        .expect("out through the same doorway")
        .to;
    // Straight out from the doorway, in the ground's frame.
    let inner_up = up_to(&t.tree, ground, floor, inner);
    let out = |m: i64| {
        toward(
            outer,
            Vec3::new(2 * outer.x - inner_up.x, 0, 2 * outer.z - inner_up.z),
            m,
        )
    };
    let at_x = |dx: i64| Vec3::new(inside.x + dx, inside.y, inside.z);
    let mut c = Runner::new(TICK);
    // In: a walker 4 m out from the doorway walks in; a body stands on the floor.
    c.add_body(humanoid(), stand(&t, id(2), floor, at_x(-1_000_000)))
        .expect("the one standing inside");
    let first = stand(&t, id(1), ground, out(4_000_000));
    walk(&mut c, &mut t, first, SPEED, floor, at_x(1_000_000)).expect("the walk in");
    crossed_and_seen(&mut c, &mut t, id(1), id(2));
    // Out: the body standing inside walks out; a body stands on the open ground 3 m out.
    c.add_body(humanoid(), stand(&t, id(3), ground, out(3_000_000)))
        .expect("the one standing outside");
    let b = *c.controller.body(id(2)).expect("the body inside");
    walk(&mut c, &mut t, b, SPEED, ground, out(5_000_000)).expect("the walk out");
    crossed_and_seen(&mut c, &mut t, id(2), id(3));
    // A crosser taken out of the world is no crosser: the first walks out again and is removed on the link.
    let b = *c.controller.body(id(1)).expect("the first walker");
    walk(&mut c, &mut t, b, SPEED, ground, out(6_000_000)).expect("the first walks out");
    for _ in 0..600 {
        c.tick(&mut t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        if c.controller.carrying(id(1)).is_some() {
            break;
        }
    }
    assert!(crossing(&c, id(1)), "carried out across the link");
    assert!(c.controller.remove(id(1)), "removed");
    assert!(!crossing(&c, id(1)), "a body removed is no crosser");
}

/// #7406: a walker on one walked surface is told truly where a body on another is when that body is seated or has
/// risen. Seated, its position is in its slot's frame; it is seen at its place's point on the floor (where the near
/// index holds it, #6995) brought into the walker's frame, not at the slot frame's origin carried by the floor's frame.
/// Risen, it is seen where it stands. On N2's test world: a body sits inside the building, on its ground floor, and a
/// walker stands on the open ground outside.
#[test]
fn i7406_a_seated_or_risen_body_across_a_frame_is_seen_where_it_is() {
    let (t, nodes) = common::town(b"souls/crossers-test/1");
    let (ground, floor) = (nodes["ground"], nodes["building/floor-0"]);
    let (seat, rise) = (
        Vec3::new(1_000_000, 0, -3_000_000),
        Vec3::new(-1_000_000, 0, -2_000_000),
    );
    let mut c = Runner::new(TICK);
    c.add_body(
        humanoid(),
        stand(&t, id(1), ground, Vec3::new(-40_000_000, 0, 30_000_000)),
    )
    .expect("the walker outside");
    c.add_body(humanoid(), stand(&t, id(2), floor, seat))
        .expect("the one inside");
    let legs = c
        .controller
        .claim(
            id(2),
            &SkillShape {
                name: Name::new("souls:seated").unwrap(),
                claims: vec![Want::All(Class::Locomotion)],
                blocks: vec![],
                cancelled_by: vec![],
            },
        )
        .expect("the legs");
    // Held in a chair's slot, 450 mm up in the slot's frame, and marked among the near at the seat on the floor.
    let chair = Frame {
        node: id(50),
        slot: Some(0),
    };
    c.controller
        .slot_in_at(id(2), legs, chair, Vec3::new(0, 450_000, 0), 0)
        .expect("seated");
    assert!(
        c.controller.mark_held(id(2), floor, [seat.x, seat.z]),
        "marked held"
    );
    let seen = |c: &Runner| {
        let near = c.near(id(1), 200_000_000, &t);
        let it = near
            .iter()
            .find(|n| n.id == id(2))
            .unwrap_or_else(|| panic!("the body inside is seen from outside: {near:?}"));
        (it.position.x, it.position.z)
    };
    let truly = |p: Vec3| {
        let q = up_to(&t.tree, ground, floor, p);
        (q.x, q.z)
    };
    let close =
        |a: (i64, i64), b: (i64, i64)| (a.0 - b.0).abs() <= 1_000 && (a.1 - b.1).abs() <= 1_000;
    let (sat, want) = (seen(&c), truly(seat));
    println!("#7406 seated: seen at {sat:?}, sits at {want:?} (the ground's frame, µm)");
    assert!(
        close(sat, want),
        "seen where it sits: {sat:?}, not {want:?}"
    );
    // Risen: stood at another point of the floor, seen there.
    c.controller
        .stand(id(2), legs, stand(&t, id(2), floor, rise), 0)
        .expect("stood");
    let (stood, want) = (seen(&c), truly(rise));
    println!("#7406 risen: seen at {stood:?}, stands at {want:?}");
    assert!(
        close(stood, want),
        "seen where it stands: {stood:?}, not {want:?}"
    );
}

/// #6719: two walk through one doorway from its two sides at once, on N2's test world: one from the open ground in,
/// one from the building's ground floor out, the one inside started 0.35 to 1.4 m further in, so it reaches the
/// doorway while the other is on it or just after. A
/// link's line is one track whatever its width, so carried along it from its two ends they would pass through each
/// other: the second waits its turn outside the mouth until the first is across
/// (the link is taken in turns while anyone is inside it). Their centres never come within 300 mm while
/// either walks (the crowd gate's bar 5), whichever reaches the doorway first.
#[test]
fn i6719_two_through_one_doorway_from_its_two_sides_never_meet_on_it() {
    let (mut t, nodes) = common::town(b"souls/crossers-test/1");
    let (ground, floor) = (nodes["ground"], nodes["building/floor-0"]);
    let inside = Vec3::new(0, 0, -3_000_000);
    let west_at = Vec3::new(-40_000_000, 0, 30_000_000);
    let west = stand(&t, id(99), ground, west_at);
    let legs = t.plan(&west, floor, inside).expect("a way in");
    let k = legs
        .iter()
        .position(|l| l.link.is_some())
        .expect("a doorway");
    let (link, outer) = (legs[k].link, legs[k].to);
    let back = stand(&t, id(99), floor, inside);
    let legs = t.plan(&back, ground, west_at).expect("a way out");
    let inner = legs
        .iter()
        .find(|l| l.link == link)
        .expect("out through the same doorway")
        .to;
    let inner_up = up_to(&t.tree, ground, floor, inner);
    let out = |m: i64| {
        toward(
            outer,
            Vec3::new(2 * outer.x - inner_up.x, 0, 2 * outer.z - inner_up.z),
            m,
        )
    };
    // In from the doorway toward the floor's middle, in the floor's frame.
    let into = |m: i64| toward(inner, inside, m);
    let mut closest = Vec::new();
    for lead in [350_000, 700_000, 1_050_000, 1_400_000] {
        let (mut t, _) = common::town(b"souls/crossers-test/1");
        let mut c = Runner::new(TICK);
        let a = stand(&t, id(1), ground, out(2_000_000));
        let b = stand(&t, id(2), floor, into(2_000_000 + lead));
        walk(&mut c, &mut t, a, SPEED, floor, into(3_000_000)).expect("the walk in");
        walk(&mut c, &mut t, b, SPEED, ground, out(3_000_000)).expect("the walk out");
        let at = |c: &Runner, t: &Town, who: Id| {
            let m = c.controller.body(who).expect("a walker");
            up_to(&t.tree, ground, m.pose.frame.node, m.pose.position)
        };
        let (mut was, mut near) = ((at(&c, &t, id(1)), at(&c, &t, id(2))), (i64::MAX, 0));
        for tick in 0..600 {
            c.tick(&mut t)
                .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
            let now = (at(&c, &t, id(1)), at(&c, &t, id(2)));
            let moving = now.0 != was.0 || now.1 != was.1;
            let d = (i128::from(now.0.x - now.1.x).pow(2) + i128::from(now.0.z - now.1.z).pow(2))
                .isqrt() as i64;
            if moving && d < near.0 {
                near = (d, tick);
            }
            was = now;
        }
        println!("#6719 doorway, the one inside {lead} µm further in: nearest {near:?} (µm, tick)");
        closest.push((lead, near));
    }
    assert!(
        closest.iter().all(|(_, (d, _))| *d >= 300_000),
        "two through one doorway from its two sides came within 300 mm: {closest:?}"
    );
}

/// #6719 review: a wide doorway is taken in turns while anyone is inside it, so a crossing let in under its turns is
/// held at its end while its landing is taken (#6263), now at any wide link. The hold has a bound: on N2's test world
/// two walk in through the doorway one behind the other, the second is carried while the first is inside, and a body
/// then comes to stand, for good, where the second lands (its goal). The second lands within `HOLD_MAX` ticks (on a
/// free spot along the end, or by the bound, its walk then ending by name, N10's `goal-unreachable`), out of every
/// body's room: carried by nothing, held by nothing, on a surface.
#[test]
fn i6719_a_crossing_let_in_under_a_wide_links_turns_is_never_held_for_good() {
    let (mut t, nodes) = common::town(b"souls/crossers-test/1");
    let (ground, floor) = (nodes["ground"], nodes["building/floor-0"]);
    let inside = Vec3::new(0, 0, -3_000_000);
    let west_at = Vec3::new(-40_000_000, 0, 30_000_000);
    let west = stand(&t, id(99), ground, west_at);
    let legs = t.plan(&west, floor, inside).expect("a way in");
    let leg = legs.iter().find(|l| l.link.is_some()).expect("a doorway");
    let (link, outer) = (leg.link.expect("its link"), leg.to);
    let back = stand(&t, id(99), floor, inside);
    let legs = t.plan(&back, ground, west_at).expect("a way out");
    let inner = legs
        .iter()
        .find(|l| l.link == Some(link))
        .expect("the same doorway")
        .to;
    let inner_up = up_to(&t.tree, ground, floor, inner);
    let out = |m: i64| {
        toward(
            outer,
            Vec3::new(2 * outer.x - inner_up.x, 0, 2 * outer.z - inner_up.z),
            m,
        )
    };
    let mut c = Runner::new(TICK);
    // The ladder steps a carry landed by the bound out of every body's room, as a world's does (#6263).
    let mut ladder = Ladder::new();
    let (first, second, blocker) = (id(1), id(2), id(3));
    let a = stand(&t, first, ground, out(1_000_000));
    let b = stand(&t, second, ground, out(1_700_000));
    let (goal_a, goal_b) = (toward(inner, inside, 3_000_000), inner);
    let legs = walk(&mut c, &mut t, a, SPEED, floor, goal_a).expect("the first walk in");
    ladder.add(first, first, SPEED, floor, goal_a, legs);
    let legs = walk(&mut c, &mut t, b, SPEED, floor, goal_b).expect("the second walk in");
    ladder.add(second, second, SPEED, floor, goal_b, legs);
    let mut in_turns = false;
    let lands = (0..1_200)
        .find_map(|_| {
            ladder.step(&mut c, &mut t).expect("a step");
            in_turns |= t
                .turns
                .as_ref()
                .is_some_and(|s| s.wide_in_turns.contains(&link));
            (c.controller.carrying(second) == Some(link))
                .then(|| c.controller.lands_at(second))
                .flatten()
        })
        .expect("the second is carried across the doorway");
    assert!(
        in_turns,
        "the doorway is taken in turns while the first is inside it"
    );
    c.add_body(humanoid(), stand(&t, blocker, lands.0, lands.1))
        .expect("a body");
    c.stay(blocker);
    let bound = i64::from(sim::controller::HOLD_MAX) + 40;
    let held = (0..bound).take_while(|_| {
        ladder.step(&mut c, &mut t).expect("a step");
        c.controller.carrying(second).is_some()
    });
    let held = held.count() as i64;
    let nearest_to = |c: &Runner| {
        let w = *c.controller.body(second).expect("the second");
        c.controller
            .bodies()
            .filter(|o| o.id != second && sim::walk::node_of(o) == sim::walk::node_of(&w))
            .map(|o| {
                let (p, q) = (o.pose.position, w.pose.position);
                (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt() as i64
            })
            .min()
    };
    // Where it lands: apart from every body, unless the bound set it down, which the ladder steps out of after.
    let landed = nearest_to(&c);
    // Then the ladder's own end: a walk held from its goal ends by name (N10) and is stepped out of every body's room.
    for _ in 0..100 {
        ladder.step(&mut c, &mut t).expect("a step");
    }
    let ended: Vec<String> = ladder
        .log
        .iter()
        .filter(|r| r.who == second)
        .filter_map(|r| match &r.rung {
            Rung::Ended { name, .. } => Some(name.to_string()),
            _ => None,
        })
        .collect();
    let w = *c.controller.body(second).expect("the second");
    let nearest = nearest_to(&c);
    println!(
        "#6719 review: held at the doorway's end {held} ticks (bound {}), landed {:?} mm from the nearest body, walk ended {ended:?}, then {:?} mm",
        sim::controller::HOLD_MAX,
        landed.map(|d| d / 1000),
        nearest.map(|d| d / 1000)
    );
    assert!(
        held < bound,
        "landed within HOLD_MAX ticks, never held for good"
    );
    assert!(!c.controller.held(second), "held by nothing");
    assert_eq!(
        sim::walk::node_of(&w),
        floor,
        "on the floor it was carried to"
    );
    assert!(
        matches!(w.pose.support, replica::pose::Support::Surface { .. }),
        "on a surface"
    );
    let room = 2 * sim::ground::HUMAN_RADIUS * 1000;
    assert!(
        landed.is_none_or(|d| d >= sim::host::LANDING_ROOM)
            || !ended.is_empty() && nearest.is_none_or(|d| d >= room),
        "landed out of every body's room, or set down by the bound and stepped out of it"
    );
}

/// #7664: two walk through one doorway from its two sides and reach its two ends together, on N2's test world (as in
/// #6719's test, the one inside started from 0.4 m nearer the doorway to 0.325 m further in). Both ask to cross in one
/// tick, or one in the tick the other is let in: the doorway's turns read the last tick, so they hold neither. One
/// begins its crossing; the other is held back (no crossing begins toward one coming), drops its ask and waits out of
/// the mouth, stepping back off the end it stands on (a gap of 0). Their centres never come within two rooms while
/// either moves, carried or walking. On main both were carried from the two ends at once and passed through each other
/// (1 to 51 mm); with the crossing held back alone, the one held stood on its end and the other landed 18 to 68 mm
/// from it.
#[test]
fn i7664_two_reaching_a_doorways_two_ends_together_keep_two_rooms_apart() {
    let (mut t, nodes) = common::town(b"souls/crossers-test/1");
    let (ground, floor) = (nodes["ground"], nodes["building/floor-0"]);
    let inside = Vec3::new(0, 0, -3_000_000);
    let west_at = Vec3::new(-40_000_000, 0, 30_000_000);
    let west = stand(&t, id(99), ground, west_at);
    let legs = t.plan(&west, floor, inside).expect("a way in");
    let k = legs
        .iter()
        .position(|l| l.link.is_some())
        .expect("a doorway");
    let (link, outer) = (legs[k].link, legs[k].to);
    let back = stand(&t, id(99), floor, inside);
    let legs = t.plan(&back, ground, west_at).expect("a way out");
    let inner = legs
        .iter()
        .find(|l| l.link == link)
        .expect("out through the same doorway")
        .to;
    let inner_up = up_to(&t.tree, ground, floor, inner);
    let out = |m: i64| {
        toward(
            outer,
            Vec3::new(2 * outer.x - inner_up.x, 0, 2 * outer.z - inner_up.z),
            m,
        )
    };
    let into = |m: i64| toward(inner, inside, m);
    let (mut nearest, mut ends) = (Vec::new(), Vec::new());
    for lead in [-400_000, -150_000, 0, 50_000, 175_000, 325_000] {
        let (mut t, _) = common::town(b"souls/crossers-test/1");
        let mut c = Runner::new(TICK);
        let a = stand(&t, id(1), ground, out(2_000_000));
        let b = stand(&t, id(2), floor, into(2_000_000 + lead));
        walk(&mut c, &mut t, a, SPEED, floor, into(3_000_000)).expect("the walk in");
        walk(&mut c, &mut t, b, SPEED, ground, out(3_000_000)).expect("the walk out");
        let at = |c: &Runner, t: &Town, who: Id| {
            let m = c.controller.body(who).expect("a walker");
            up_to(&t.tree, ground, m.pose.frame.node, m.pose.position)
        };
        let (mut was, mut near) = ((at(&c, &t, id(1)), at(&c, &t, id(2))), (i64::MAX, 0));
        for tick in 0..600 {
            c.tick(&mut t)
                .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
            let now = (at(&c, &t, id(1)), at(&c, &t, id(2)));
            let d = (i128::from(now.0.x - now.1.x).pow(2) + i128::from(now.0.z - now.1.z).pow(2))
                .isqrt() as i64;
            if (now.0 != was.0 || now.1 != was.1) && d < near.0 {
                near = (d, tick);
            }
            was = now;
        }
        println!("#7664 doorway, the one inside {lead} µm further in: nearest {near:?} (µm, tick)");
        nearest.push((lead, near));
        // Each walk arrives, or ends by a name the world publishes, within the ticks: a frozen walker fails.
        ends.push((
            lead,
            [id(1), id(2)].map(|w| c.ended.get(&w).map(|e| e.1.clone())),
        ));
    }
    assert!(
        ends.iter().all(|(_, e)| e
            .iter()
            .all(|p| matches!(p, Some(Progress::Done | Progress::Failed(_))))),
        "both walks arrive or end by name: {ends:?}"
    );
    assert!(
        nearest
            .iter()
            .all(|(_, (d, _))| *d >= 2 * skills::route::ROOM),
        "two reaching a doorway's two ends together came within two rooms: {nearest:?}"
    );
}

use replica::pose::Quat;
use replica::time::Micros;
use sim::controller::{Controller, Joint, LANDING_WAIT, Track};
use sim::ground::Piece;
use sim::mover::{Body as Moved, Surface};
use std::collections::BTreeMap;

fn crossing_floor() -> (Controller, BTreeMap<Id, Surface>, Id) {
    let floor = id(10);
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
        ground: sim::gaits::Ground::Dry,
    };

    (
        Controller::new(),
        BTreeMap::from([(floor, Surface::new(floor, vec![pc]))]),
        floor,
    )
}
struct Wall(Option<Id>);
impl Joint for Wall {
    fn crews(&mut self, _: Micros) -> Vec<(Id, Vec<Id>)> {
        Vec::new()
    }
    fn has_obstacles(&self) -> bool {
        self.0.is_some()
    }
    fn passes(&self, _: &Controller, step: [Moved; 2]) -> bool {
        self.0 != Some(step[0].id)
    }
    fn admit(
        &mut self,
        _: Id,
        _: Micros,
        _: &Controller,
        _: &dyn Fn(Id) -> Option<[Moved; 2]>,
    ) -> bool {
        unreachable!()
    }
}
#[test]
fn link8442_return_checks_each_bend_new_obstacles_and_the_departure() {
    let (mut c, floors, floor) = crossing_floor();
    let id = id(1);
    let body = floors[&floor]
        .place(
            id,
            Frame {
                node: floor,
                slot: None,
            },
            Vec3::ZERO,
            Quat::IDENTITY,
        )
        .unwrap();
    c.add(humanoid(), body).unwrap();
    let home = c.body(id).unwrap().pose;
    let walk = SkillShape {
        name: Name::new("souls:walk").unwrap(),
        claims: vec![Want::All(Class::Locomotion)],
        blocks: Vec::new(),
        cancelled_by: Vec::new(),
    };
    let driver = c.claim(id, &walk).unwrap();
    let bend = Vec3::new(1_040_000, 0, 0);
    let end = Vec3::new(bend.x, 0, 4_000_000);
    let track = Track {
        link: Some(Id::new(id.scope(), 3).unwrap()),
        line: vec![bend, end],
        speed: 2_000_000,
        to: floor,
        arrive: None,
        hold: true,
    };
    c.cross(id, driver, track.clone()).unwrap();
    let mut tick = 0;
    let mut step = |c: &mut Controller, floors: &BTreeMap<Id, Surface>, wall: bool| {
        tick += 50_000;
        let out = c.step_jointly(
            |_, _, _| Some(floors),
            50_000,
            tick,
            1,
            &mut Wall(wall.then_some(id)),
        );
        assert!(out.refused.is_empty(), "{:?}", out.refused);
        c.body(id).unwrap().pose.position
    };
    for _ in 0..23 {
        step(&mut c, &floors, false);
    }
    let stopped = step(&mut c, &floors, true);
    assert_eq!(stopped, Vec3::new(bend.x, 0, 1_260_000));
    c.release(id, driver).unwrap();
    assert!(c.lands_at(id) == Some((floor, home.position)));
    let obstacle = Id::new(id.scope(), 2).unwrap();
    let other = floors[&floor]
        .place(obstacle, home.frame, home.position, Quat::IDENTITY)
        .unwrap();
    c.add(c.claims(id).unwrap().family().clone(), other)
        .unwrap();
    let first = step(&mut c, &floors, false);
    assert_eq!(first.z, stopped.z - 100_000);
    for _ in 0..5 {
        assert_eq!(step(&mut c, &floors, true), first);
    }
    let lost = BTreeMap::from([(floor, Surface::new(floor, Vec::new()))]);
    assert_eq!(step(&mut c, &lost, false), first);
    let mut p = first;
    for _ in 0..100 {
        let q = step(&mut c, &floors, false);
        if p.z > 0 {
            assert_eq!(q.x, bend.x);
            assert!(q.z >= 0 && q.z < p.z && p.z - q.z <= 100_000);
        } else {
            assert_eq!(q.z, 0);
            assert!(q.x <= p.x && p.x - q.x <= 100_000 && q.x >= 560_000);
        }
        p = q;
    }
    assert!(p.x < bend.x && c.lands_at(id) == Some((floor, home.position)));
    // A follower starting into the same link must also see the returning walker.
    c.carry(obstacle, track).unwrap();
    for _ in 0..LANDING_WAIT + 2 {
        assert_eq!(step(&mut c, &floors, false), p);
        assert_eq!(c.body(obstacle).unwrap().pose, home);
    }
    assert!(c.crossing(obstacle).is_none());
    assert!(c.remove(obstacle));
    for _ in 0..10 {
        step(&mut c, &floors, false);
    }
    assert_eq!(c.body(id).unwrap().pose, home);
    assert!(c.crossing(id).is_none());
}

#[test]
fn link8442_a_faster_follower_keeps_clear_after_the_blockage_lifts() {
    let (mut c, floors, floor) = crossing_floor();
    let (lead, tail) = (id(1), id(2));
    for (body, x, speed, end) in [
        (lead, 600_000, SPEED, 6_000_000),
        (tail, 0, 4_000_000, 4_000_000),
    ] {
        let mover = floors[&floor]
            .place(
                body,
                Frame {
                    node: floor,
                    slot: None,
                },
                Vec3::new(x, 0, 0),
                Quat::IDENTITY,
            )
            .unwrap();
        c.add(humanoid(), mover).unwrap();
        c.carry(
            body,
            Track {
                link: Some(id(3)),
                line: vec![Vec3::new(end, 0, 0)],
                speed,
                to: floor,
                arrive: None,
                hold: true,
            },
        )
        .unwrap();
    }
    for tick in 1..=90 {
        let out = if tick == 1 {
            c.step_jointly(
                |_, _, _| Some(&floors),
                TICK,
                TICK,
                1,
                &mut Wall(Some(lead)),
            )
        } else {
            c.step(&floors, TICK, TICK * tick)
        };
        assert!(out.refused.is_empty());
        let x = |who| c.body(who).unwrap().pose.position.x;
        if tick == 1 {
            assert_eq!((x(lead), x(tail)), (600_000, 0));
        }
        assert!(
            x(lead) - x(tail) >= 560_000,
            "tick {tick} gap {}",
            x(lead) - x(tail)
        );
    }
    assert!(c.crossing(lead).is_none() && c.crossing(tail).is_none());
    assert_eq!(c.body(tail).unwrap().pose.position.x, 4_000_000);
}
