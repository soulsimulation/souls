//! #7557: a walk held short by a crowd never rests inside another body's room. Three walkers sent to one point at
//! once with the walk alone (N7, no standing spots), on N2's test world's open ground: the first reaches the point,
//! the others are held near it as near as the crowd allows. When every walk has ended, no two stand nearer than the
//! distance two bodies keep apart at rest (`Size::apart_mm`, both radii): the walk's guard keeps that distance from a
//! body at rest near its goal, not two personal rooms (`skills::route::ROOM`).
//!
//! `cargo test -p sim --release --test rest_room -- --nocapture` prints where each stands.

mod common;

use common::{humanoid, id, route, stand, walk};
use replica::host::{F_SHORT, Progress};
use replica::kinds::sizes::{Build, Size};
use replica::pose::{Frame, Quat, Support, Vec3};
use sim::host::Runner;
use sim::walk::World;

const SPEED: i64 = 1_400_000;
const TICK: i64 = 50_000;

fn flat(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

#[test]
fn three_walkers_sent_to_one_point_at_once_rest_outside_each_others_room() {
    let apart = Size::Standard.apart_mm(Size::Standard) * 1000;
    let cases: [(&str, [[i64; 2]; 3]); 3] = [
        ("in a line", [[-3_000, 0], [-3_600, 0], [-4_200, 0]]),
        ("abreast", [[-3_000, -600], [-3_000, 0], [-3_000, 600]]),
        (
            "from three sides",
            [[-3_000, 0], [2_000, 2_000], [2_000, -2_000]],
        ),
    ];
    for (name, starts) in cases {
        let (mut t, _) = common::town(b"souls/7557-rest-room/1");
        let ground = t.ground;
        let target = Vec3::new(0, 0, 0);
        let mut c = Runner::new(TICK);
        for (k, s) in starts.iter().enumerate() {
            let b = stand(
                &t,
                id(k as u64 + 1),
                ground,
                Vec3::new(s[0] * 1000, 0, s[1] * 1000),
            );
            walk(&mut c, &mut t, b, SPEED, ground, target)
                .unwrap_or_else(|e| panic!("no plan: {}: {}", e.name, e.detail));
        }
        for _ in 0..600 {
            if c.runs.is_empty() {
                break;
            }
            c.tick(&mut t).unwrap();
        }
        assert!(c.runs.is_empty(), "{name}: every walk ends");
        let at: Vec<Vec3> = c.controller.bodies().map(|b| b.pose.position).collect();
        let mut least = i64::MAX;
        for a in 0..at.len() {
            for b in a + 1..at.len() {
                least = least.min(flat(at[a], at[b]));
            }
        }
        println!(
            "#7557 {name}: at {:?} mm, nearest pair {} mm",
            at.iter()
                .map(|p| (p.x / 1000, p.z / 1000))
                .collect::<Vec<_>>(),
            least / 1000
        );
        assert!(
            least >= apart - 10_000,
            "{name}: two bodies rest {} mm apart, within both radii ({} mm)",
            least / 1000,
            apart / 1000
        );
    }
}

/// Runs until every walk ends, at most `ticks`.
fn run(c: &mut Runner, t: &mut sim::walk::town::Town, ticks: usize) {
    for _ in 0..ticks {
        if c.runs.is_empty() {
            break;
        }
        c.tick(t).unwrap();
    }
}

/// Not a crowd: a large body sent 0.2 m beside a standard one at rest ends short where the two keep their distance at
/// rest (both classes' radii, 780 mm), not at the walk's two personal rooms; and a walker sent through a 0.7 m gap
/// between two bodies at rest passes through it as before: passing keeps the guard's two rooms, only standing keeps
/// the room at rest.
#[test]
fn a_large_body_stops_outside_a_standard_ones_room_and_a_walker_still_passes_a_narrow_gap() {
    let (mut t, _) = common::town(b"souls/7557-rest-room/2");
    let ground = t.ground;
    let mut c = Runner::new(TICK);
    let still = stand(&t, id(1), ground, Vec3::new(0, 0, 0));
    c.add_body(humanoid(), still).unwrap();
    t.prepare_classes([Size::Large]).expect("the large class");
    let built = Build {
        size: Size::Large,
        ..Build::STANDARD
    };
    let large = t.surfaces_for(Size::Large).expect("prepared")[&ground]
        .place_built(
            id(2),
            Frame {
                node: ground,
                slot: None,
            },
            Vec3::new(-3_000_000, 0, 0),
            Quat::IDENTITY,
            built,
        )
        .expect("a large body stands");
    let legs = t.plan(&large, ground, Vec3::new(-200_000, 0, 0)).unwrap();
    c.controller.add_built(humanoid(), large, built).unwrap();
    c.start(id(2), route(&legs, SPEED, TICK)).unwrap();
    run(&mut c, &mut t, 600);
    let at = c.controller.body(id(2)).unwrap().pose.position;
    let apart = Size::Large.apart_mm(Size::Standard) * 1000;
    let d = flat(at, Vec3::new(0, 0, 0));
    println!(
        "#7557 large beside standard: {} mm apart (both radii {} mm)",
        d / 1000,
        apart / 1000
    );
    assert!(
        matches!(c.ended.get(&id(2)), Some((_, Progress::Done))),
        "the walk is done: {:?}",
        c.ended.get(&id(2))
    );
    assert!(
        c.fields
            .get(&id(2))
            .is_some_and(|f| f.contains_key(&F_SHORT)),
        "it says it ended short"
    );
    assert!(
        d >= apart - 10_000,
        "it rests {} mm from the standard body, inside both radii",
        d / 1000
    );

    let (mut t, _) = common::town(b"souls/7557-rest-room/3");
    let ground = t.ground;
    let mut c = Runner::new(TICK);
    for (k, z) in [(1, -350_000), (2, 350_000)] {
        let b = stand(&t, id(k), ground, Vec3::new(0, 0, z));
        c.add_body(humanoid(), b).unwrap();
    }
    let w = stand(&t, id(3), ground, Vec3::new(-3_000_000, 0, 0));
    let goal = Vec3::new(3_000_000, 0, 0);
    walk(&mut c, &mut t, w, SPEED, ground, goal).unwrap();
    let mut ticks = 0;
    while !c.runs.is_empty() && ticks < 600 {
        c.tick(&mut t).unwrap();
        ticks += 1;
    }
    let at = c.controller.body(id(3)).unwrap().pose.position;
    println!(
        "#7557 through a 0.7 m gap: at ({}, {}) mm after {ticks} ticks",
        at.x / 1000,
        at.z / 1000
    );
    assert!(
        matches!(c.ended.get(&id(3)), Some((_, Progress::Done))),
        "the walk is done"
    );
    assert!(
        !c.fields
            .get(&id(3))
            .is_some_and(|f| f.contains_key(&F_SHORT)),
        "it went through, not short"
    );
    assert!(
        flat(at, goal) <= skills::route::AT_GOAL,
        "it reached the far side"
    );
}

/// No room to stand: a walker inside a ring of six bodies at rest 0.5 m round it, each within the room the two keep
/// at rest, and every way out between two of them narrower than the guard's rooms. It has no point outside every room
/// at rest to walk to, so it ends where it stands as near as the crowd allows (`F_SHORT`), as on main: no move at its
/// end, never a step through the ring.
#[test]
fn a_walker_with_no_room_to_stand_ends_short_where_it_stands() {
    let (mut t, _) = common::town(b"souls/7557-rest-room/4");
    let ground = t.ground;
    let mut c = Runner::new(TICK);
    // Six ways round, thousandths.
    let ring = [
        (1000, 0),
        (500, 866),
        (-500, 866),
        (-1000, 0),
        (-500, -866),
        (500, -866),
    ];
    for (k, (x, z)) in ring.into_iter().enumerate() {
        let b = stand(&t, id(k as u64 + 1), ground, Vec3::new(x * 500, 0, z * 500));
        c.add_body(humanoid(), b).unwrap();
    }
    let w = stand(&t, id(9), ground, Vec3::new(0, 0, 0));
    walk(&mut c, &mut t, w, SPEED, ground, Vec3::new(3_000_000, 0, 0)).unwrap();
    let mut before = Vec3::new(0, 0, 0);
    for _ in 0..600 {
        if c.runs.is_empty() {
            break;
        }
        before = c.controller.body(id(9)).unwrap().pose.position;
        c.tick(&mut t).unwrap();
    }
    let at = c.controller.body(id(9)).unwrap().pose.position;
    println!(
        "#7557 no room: {:?}, from ({}, {}) to ({}, {}) µm on its last tick",
        c.ended.get(&id(9)),
        before.x,
        before.z,
        at.x,
        at.z
    );
    assert!(
        matches!(c.ended.get(&id(9)), Some((_, Progress::Done))),
        "the walk is done"
    );
    assert!(
        c.fields
            .get(&id(9))
            .is_some_and(|f| f.contains_key(&F_SHORT)),
        "it says it ended short"
    );
    assert_eq!(
        (at.x, at.z),
        (before.x, before.z),
        "its end moves it nowhere"
    );
    assert!(
        flat(at, Vec3::new(0, 0, 0)) < 250_000,
        "it stayed inside the ring"
    );
}

/// A body held in a place (a seat, a bed) keeps its place's spacing, not its class's room at rest (`Host::apart`): a
/// walker sent to a point 0.2 m from a seated body walks to it, as before, and is done within its goal tolerance
/// inside what would be the room at rest, neither ending short nor walking out. The
/// same body standing there keeps its room at rest (both radii), and the walk ends short outside it.
#[test]
fn a_walker_is_not_kept_off_a_seated_body_by_its_room_at_rest() {
    let apart = Size::Standard.apart_mm(Size::Standard) * 1000;
    for seated in [true, false] {
        let (mut t, _) = common::town(b"souls/7557-rest-room/5");
        let ground = t.ground;
        let mut c = Runner::new(TICK);
        let mut b = stand(&t, id(1), ground, Vec3::new(0, 0, 0));
        if seated {
            b.pose.support = Support::Slot;
        }
        c.add_body(humanoid(), b).unwrap();
        let w = stand(&t, id(2), ground, Vec3::new(-3_000_000, 0, 0));
        let goal = Vec3::new(-200_000, 0, 0);
        walk(&mut c, &mut t, w, SPEED, ground, goal).unwrap();
        run(&mut c, &mut t, 600);
        let at = c.controller.body(id(2)).unwrap().pose.position;
        let short = c
            .fields
            .get(&id(2))
            .is_some_and(|f| f.contains_key(&F_SHORT));
        println!(
            "#7557 seated {seated}: {:?}, short {short}, {} mm from the body",
            c.ended.get(&id(2)),
            flat(at, Vec3::new(0, 0, 0)) / 1000
        );
        assert!(
            matches!(c.ended.get(&id(2)), Some((_, Progress::Done))),
            "the walk is done"
        );
        if seated {
            assert!(!short, "beside a seated body: not ended short");
            assert!(
                flat(at, goal) <= skills::route::AT_GOAL,
                "it reached its goal beside the seated body"
            );
            assert!(
                flat(at, Vec3::new(0, 0, 0)) < apart,
                "it is done inside what would be a standing body's room"
            );
        } else {
            assert!(short, "beside a standing body: ended short");
            assert!(
                flat(at, Vec3::new(0, 0, 0)) >= apart - 10_000,
                "outside the standing body's room at rest"
            );
        }
    }
}
