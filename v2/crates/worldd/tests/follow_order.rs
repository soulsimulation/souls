//! #7183: a Soul's own standing `souls:follow` on another body, on N2's test world with the real town, planner and
//! controller. The world, not the agent, keeps the follower on its leader: along the leader's trail on one floor, by a
//! planned walk through a doorway when the leader stands on another, and it stops by name where it cannot go on.
//!
//! `cargo test -p worldd --test follow_order -- --nocapture` prints each case's numbers.
use std::collections::BTreeMap;

use replica::bodies::{Class, Family, Resource};
use replica::effects::{Actor, Header, schema_hash};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Purpose, Scope};
use replica::intents::{Intent, Target};
use replica::kinds::sizes::{Build, Size};
use replica::pose::{Frame, Quat, Vec3};
use sim::links::Doors;
use sim::walk::town::Town;
use worldd::bodies::{Ask, Asked, Bodies};
use worldd::follow_walks::Walks;

const TICK: i64 = 50_000;
const M: i64 = 1_000_000;

fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}
fn id(n: u64) -> Id {
    Id::new(Scope([0x71; 16]), n).unwrap()
}
fn family() -> Family {
    let r = |n: &str, class| Resource {
        name: name(n),
        class,
        slot: None,
    };
    Family {
        name: name("souls:humanoid"),
        resources: vec![
            r("souls:leg-left", Class::Locomotion),
            r("souls:leg-right", Class::Locomotion),
            Resource {
                slot: Some(1),
                ..r("souls:hand-left", Class::Manipulator)
            },
            Resource {
                slot: Some(2),
                ..r("souls:hand-right", Class::Manipulator)
            },
        ],
    }
}

/// N2's test world: its town, the open ground and the hall's floor (the hall's front door, 2.4 m, shut, at world
/// (0, 41.85 m); its floor's frame is centred at world (0, 62 m)).
fn town() -> (Town, Id, Id) {
    let generated = testworld::generate(1, 0).unwrap();
    let im = import_eden::load(&generated.text).unwrap();
    let (root, ground, hall) = (
        im.nodes["world"],
        im.nodes["ground"],
        im.nodes["hall/floor-0"],
    );
    let header = Header::read(
        &encode(&Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"souls/7183/1").to_bytes()),
            ),
            (2, Value::Bytes(schema_hash().to_bytes())),
            (3, Value::Bytes(root.scope().0.to_vec())),
            (4, root.to_value()),
            (5, Value::Uint(0)),
            (6, Value::Array(vec![])),
            (7, Value::Array(vec![])),
        ])))
        .unwrap(),
    )
    .unwrap();
    let next = im.tree.to_state().next;
    (
        Town::new(im.tree, ground, Doors::new(header, im.rules, next)).unwrap(),
        ground,
        hall,
    )
}

/// A world with a leader (body 1, today's walking size) and a follower (body 2, of `size`) standing where given, each
/// on the hall's floor or the open ground.
fn world(leader: (bool, Vec3), follower: (bool, Vec3), size: Size) -> (Bodies, Id, Id) {
    let (mut town, ground, hall) = town();
    town.prepare_classes([size]).unwrap();
    let at = |on_hall: bool, p: Vec3, n: u64, size: Size| {
        let node = if on_hall { hall } else { ground };
        town.surfaces_for(size).unwrap()[&node]
            .place(id(n), Frame { node, slot: None }, p, Quat::IDENTITY)
            .unwrap()
    };
    let l = at(leader.0, leader.1, 1, Size::Standard);
    let f = at(follower.0, follower.1, 2, size);
    let mut b = Bodies::new(town, TICK).unwrap();
    b.add_body(family(), l).unwrap();
    b.add_body_built(
        family(),
        f,
        Build {
            size,
            ..Build::STANDARD
        },
    )
    .unwrap();
    (b, ground, hall)
}

fn follow(parameters: BTreeMap<u64, Value>) -> Intent {
    Intent {
        actor: Actor::Soul(id(2)),
        verb: name("souls:follow"),
        target: Some(Target::Node(id(1))),
        parameters,
        sequence: 1,
        basis: Value::Array(vec![
            Value::Bytes(vec![0; 16]),
            id(2).to_value(),
            Value::Uint(0),
            Value::Uint(0),
        ]),
        expiry: 600_000_000,
        resources: vec![],
        fallbacks: vec![],
        replaces: None,
        body: Some(id(2)),
        reflex: false,
    }
}

fn walk(b: &mut Bodies, n: u64, node: Id, to: Vec3) {
    let r = b.start(vec![(
        id(n),
        Asked {
            body: id(1),
            actor: Actor::Soul(id(1)),
            ask: Ask::Walk {
                node,
                point: Some(to),
                gait: None,
            },
            fallbacks: vec![],
        },
    )]);
    assert!(r.iter().all(|(_, r)| r.is_ok()), "{r:?}");
}

/// One tick as the served loop runs it: the asks started, the bodies stepped, then the follows kept.
fn tick(b: &mut Bodies, walks: &mut Walks, now: &mut i64, next: &mut u64) {
    *now += TICK;
    let started = b.start(Vec::new());
    assert!(started.iter().all(|(_, r)| r.is_ok()), "{started:?}");
    let ended = b.step(*now);
    walks.ended(&ended);
    walks.keep(
        b,
        || {
            *next += 1;
            Some(id(*next))
        },
        *now,
    );
}

fn at(b: &Bodies, body: Id) -> (Id, Vec3) {
    b.pose(body).unwrap()
}
fn apart(a: Vec3, c: Vec3) -> i64 {
    (i128::from(a.x - c.x).pow(2) + i128::from(a.z - c.z).pow(2)).isqrt() as i64
}
fn ended(b: &Bodies) -> Option<String> {
    b.orders.log.iter().find_map(|e| {
        e.events
            .iter()
            .flatten()
            .find_map(sim::orders::end_reason)
            .map(str::to_owned)
    })
}

/// A gap under the walking clearance is refused by name, and nothing starts.
#[test]
fn a_gap_under_the_walking_clearance_is_refused() {
    let (mut b, _, _) = world(
        (false, Vec3::new(0, 0, 10 * M)),
        (false, Vec3::new(0, 0, 8 * M)),
        Size::Standard,
    );
    let near = BTreeMap::from([(1, Value::Uint(200_000))]);
    let r = worldd::orders::accept(&mut b, &follow(near), id(2), id(100), 0);
    assert_eq!(r.map_err(|r| r.name), Err("order-parameter-bad"));
    assert!(b.orders.open(id(2)).is_none());
}

/// The re-aim along the trail. The follower starts 7 m behind; the leader walks a route with two turns (8 m east,
/// 8 m south, 8 m east) and stops. The follower catches up faster than the leader walks (above 2 m/s in some tick),
/// is then within 3 m of the leader at every tick while it walks (the band's bound, 2.5 m along the trail, plus the
/// turns' corners cut), never moves more than a run's 0.2 m in a tick (walked, never placed), and once the leader
/// stops, closes to the gap (1.2 m) and stands there.
#[test]
fn a_follower_catches_up_keeps_its_gap_over_turns_and_stops_with_its_leader() {
    let (mut b, ground, _) = world(
        (false, Vec3::new(0, 0, 10 * M)),
        (false, Vec3::new(0, 0, 3 * M)),
        Size::Standard,
    );
    let mut walks = Walks::default();
    let (mut now, mut next) = (0, 1_000);
    worldd::orders::accept(&mut b, &follow(BTreeMap::new()), id(2), id(100), now).unwrap();
    let route = [(8 * M, 10 * M), (8 * M, 2 * M), (16 * M, 2 * M)];
    let (mut leg, mut fastest, mut worst, mut step) = (0, 0_i64, 0_i64, 0_i64);
    let mut caught = None;
    walk(&mut b, 11, ground, Vec3::new(route[0].0, 0, route[0].1));
    let mut was = at(&b, id(2)).1;
    while now < 60_000_000 {
        tick(&mut b, &mut walks, &mut now, &mut next);
        let (l, f) = (at(&b, id(1)).1, at(&b, id(2)).1);
        let moved = apart(was, f);
        was = f;
        step = step.max(moved);
        fastest = fastest.max(moved * M / TICK);
        let d = apart(l, f);
        if caught.is_none() && d <= 2_500_000 {
            caught = Some(now);
        }
        if caught.is_some() && b.moving(id(1)).is_some() {
            worst = worst.max(d);
        }
        if b.moving(id(1)).is_none() {
            leg += 1;
            if leg >= route.len() {
                break;
            }
            walk(
                &mut b,
                11 + leg as u64,
                ground,
                Vec3::new(route[leg].0, 0, route[leg].1),
            );
        }
    }
    assert_eq!(ended(&b), None, "the follow goes on");
    let caught = caught.expect("caught up");
    println!(
        "caught up at {} ms at up to {} mm/s; then within {} mm of the leader; at most {} mm a tick",
        caught / 1000,
        fastest / 1000,
        worst / 1000,
        step / 1000
    );
    assert!(
        fastest > 2_000_000,
        "caught up faster than a walk: {fastest} µm/s"
    );
    assert!(worst <= 3_000_000, "kept within its bound: {worst} µm");
    assert!(step <= 200_000, "walked, never placed: {step} µm in a tick");
    // The leader stopped: the follower closes to its gap and stands.
    for _ in 0..60 {
        tick(&mut b, &mut walks, &mut now, &mut next);
    }
    let f0 = at(&b, id(2)).1;
    for _ in 0..20 {
        tick(&mut b, &mut walks, &mut now, &mut next);
    }
    let (l, f) = (at(&b, id(1)).1, at(&b, id(2)).1);
    println!(
        "stopped: {} mm from the leader, {} mm moved in the last second",
        apart(l, f) / 1000,
        apart(f0, f) / 1000
    );
    assert!(apart(f0, f) <= 20_000, "it stands");
    assert!(
        (sim::orders::GAP_LEAST..=1_500_000).contains(&apart(l, f)),
        "at its gap: {} µm",
        apart(l, f)
    );
    assert!(b.orders.open(id(2)).is_some(), "still following");
}

/// A doorway. The leader walks from the open ground into the hall through its front door (shut; it opens it). As the
/// leader stands on the hall's floor, the follower's follow pauses and the world walks it after the leader by the
/// town's route, through the same doorway; on the floor the trail takes over again. It ends on the hall's floor within
/// 3 m of its leader, its order open and running, never having moved more than 0.2 m in a tick on one node.
#[test]
fn a_follower_goes_through_a_doorway_after_its_leader() {
    let (mut b, _, hall) = world(
        (false, Vec3::new(2 * M, 0, 36 * M)),
        (false, Vec3::new(2 * M, 0, 33 * M)),
        Size::Standard,
    );
    let mut walks = Walks::default();
    let (mut now, mut next) = (0, 1_000);
    worldd::orders::accept(&mut b, &follow(BTreeMap::new()), id(2), id(100), now).unwrap();
    walk(&mut b, 11, hall, Vec3::new(5 * M, 0, -14 * M));
    let (mut paused, mut step) = (false, 0_i64);
    let mut was = at(&b, id(2));
    while now < 60_000_000 {
        tick(&mut b, &mut walks, &mut now, &mut next);
        paused |= b.orders.paused(id(2));
        let f = at(&b, id(2));
        if f.0 == was.0 {
            step = step.max(apart(was.1, f.1));
        }
        was = f;
        if b.moving(id(1)).is_none()
            && f.0 == hall
            && !b.orders.paused(id(2))
            && b.moving(id(2)).is_none()
        {
            break;
        }
    }
    for _ in 0..40 {
        tick(&mut b, &mut walks, &mut now, &mut next);
    }
    let (l, f) = (at(&b, id(1)), at(&b, id(2)));
    println!(
        "through the doorway by {} ms: paused for the walk {paused}; {} mm from the leader on the hall's floor; at most {} mm a tick",
        now / 1000,
        apart(l.1, f.1) / 1000,
        step / 1000
    );
    assert_eq!(ended(&b), None, "the follow goes on");
    assert!(paused, "the world walked it through");
    assert_eq!(l.0, hall);
    assert_eq!(f.0, hall, "the follower is on the hall's floor");
    assert!(!b.orders.paused(id(2)), "the trail again");
    assert!(
        apart(l.1, f.1) <= 3_000_000,
        "near its leader: {} µm",
        apart(l.1, f.1)
    );
    assert!(step <= 200_000, "walked, never placed: {step} µm in a tick");
}

/// A way the follower cannot take. The leader is in the hall; the follower, outside, is a giant (2.6 m across), and
/// every doorway into the hall is narrower (2.4 m at most). Its walk after the leader is refused (no place for its
/// body near the leader, `souls:spot-none-free`): the follow ends by that reason, the follower stands where it was, its
/// legs free, while the leader walks on inside.
#[test]
fn a_follower_stops_by_name_at_a_way_it_cannot_take() {
    let (mut b, _, hall) = world(
        (true, Vec3::new(5 * M, 0, -14 * M)),
        (false, Vec3::new(2 * M, 0, 30 * M)),
        Size::Giant,
    );
    let mut walks = Walks::default();
    let (mut now, mut next) = (0, 1_000);
    worldd::orders::accept(&mut b, &follow(BTreeMap::new()), id(2), id(100), now).unwrap();
    let l0 = at(&b, id(1)).1;
    walk(&mut b, 11, hall, Vec3::new(5 * M, 0, -4 * M));
    while now < 60_000_000 && ended(&b).is_none() {
        tick(&mut b, &mut walks, &mut now, &mut next);
    }
    let why = ended(&b).expect("the follow ended");
    let stood = at(&b, id(2)).1;
    for _ in 0..40 {
        tick(&mut b, &mut walks, &mut now, &mut next);
    }
    let (l, f) = (at(&b, id(1)), at(&b, id(2)));
    println!(
        "ended `{why}` at {} ms; the follower then moved {} mm; the leader walked {} mm",
        now / 1000,
        apart(stood, f.1) / 1000,
        apart(l0, l.1) / 1000
    );
    assert_eq!(
        why, "souls:spot-none-free",
        "no place for its body near the leader"
    );
    assert!(b.orders.open(id(2)).is_none());
    assert!(
        b.runner
            .controller
            .claims(id(2))
            .unwrap()
            .running()
            .is_empty(),
        "its legs are free"
    );
    assert_ne!(f.0, hall, "it stayed outside");
    assert!(apart(stood, f.1) <= 50_000, "it stands where it stopped");
    assert!(apart(l0, l.1) >= 2_000_000, "the leader walked on");
}

/// Runs the doorway case until the world is walking the follower after its leader; returns the world's walk.
fn walking_after(b: &mut Bodies, walks: &mut Walks, now: &mut i64, next: &mut u64, hall: Id) -> Id {
    walk(b, 11, hall, Vec3::new(5 * M, 0, -14 * M));
    while *now < 30_000_000 {
        tick(b, walks, now, next);
        if b.orders.paused(id(2))
            && let Some(w) = b.moving(id(2))
        {
            return w;
        }
    }
    panic!("never walked after its leader");
}

/// While the world walks the follower after its leader, the follower's own walk ends the follow `souls:order-displaced`
/// and goes on as its own: the world's walk never takes its legs back.
#[test]
fn a_follower_walking_after_its_leader_that_walks_on_its_own_stops_following() {
    let (mut b, ground, hall) = world(
        (false, Vec3::new(2 * M, 0, 36 * M)),
        (false, Vec3::new(2 * M, 0, 33 * M)),
        Size::Standard,
    );
    let mut walks = Walks::default();
    let (mut now, mut next) = (0, 1_000);
    worldd::orders::accept(&mut b, &follow(BTreeMap::new()), id(2), id(100), now).unwrap();
    let theirs = walking_after(&mut b, &mut walks, &mut now, &mut next, hall);
    let own = b.start(vec![(
        id(50),
        Asked {
            body: id(2),
            actor: Actor::Soul(id(2)),
            ask: Ask::Walk {
                node: ground,
                point: Some(Vec3::new(10 * M, 0, 30 * M)),
                gait: None,
            },
            fallbacks: vec![],
        },
    )]);
    assert!(own.iter().all(|(_, r)| r.is_ok()), "{own:?}");
    for _ in 0..10 {
        tick(&mut b, &mut walks, &mut now, &mut next);
    }
    assert_eq!(ended(&b).as_deref(), Some(sim::orders::DISPLACED));
    assert!(b.orders.open(id(2)).is_none());
    assert_eq!(
        b.moving(id(2)),
        Some(id(50)),
        "its own walk goes on, not the world's {theirs:?}"
    );
}

/// A `stop` (a cancel of the order) while the world walks the follower after its leader ends the follow
/// `souls:order-cancelled` and stops the world's walk where the follower is.
#[test]
fn a_follow_cancelled_while_walking_after_its_leader_stops_the_walk() {
    let (mut b, _, hall) = world(
        (false, Vec3::new(2 * M, 0, 36 * M)),
        (false, Vec3::new(2 * M, 0, 33 * M)),
        Size::Standard,
    );
    let mut walks = Walks::default();
    let (mut now, mut next) = (0, 1_000);
    worldd::orders::accept(&mut b, &follow(BTreeMap::new()), id(2), id(100), now).unwrap();
    walking_after(&mut b, &mut walks, &mut now, &mut next, hall);
    let mut cancel = follow(BTreeMap::new());
    cancel.verb = name("souls:cancel");
    cancel.target = None;
    cancel.sequence = 2;
    cancel.replaces = Some(1);
    worldd::orders::accept(&mut b, &cancel, id(2), id(101), now).unwrap();
    for _ in 0..4 {
        tick(&mut b, &mut walks, &mut now, &mut next);
    }
    assert_eq!(ended(&b).as_deref(), Some(sim::orders::CANCELLED));
    assert_eq!(b.moving(id(2)), None, "the world's walk stopped");
    let f0 = at(&b, id(2)).1;
    for _ in 0..20 {
        tick(&mut b, &mut walks, &mut now, &mut next);
    }
    assert!(apart(f0, at(&b, id(2)).1) <= 20_000, "it stands");
}

/// A leader that goes in through the hall's door, out again and back in, before its follower has caught it up: each
/// walk after it reaches the node it was sent to, so none counts against the follow, and the follow stays open through
/// every crossing (a walk ended short of its node with no reason is what is bounded, not a leader that keeps going).
#[test]
fn a_follower_stays_on_a_leader_that_crosses_one_doorway_after_another() {
    let (mut b, ground, hall) = world(
        (false, Vec3::new(2 * M, 0, 36 * M)),
        (false, Vec3::new(2 * M, 0, 33 * M)),
        Size::Standard,
    );
    let mut walks = Walks::default();
    let (mut now, mut next) = (0, 1_000);
    worldd::orders::accept(&mut b, &follow(BTreeMap::new()), id(2), id(100), now).unwrap();
    let legs = [
        (hall, Vec3::new(0, 0, -12 * M)),
        (ground, Vec3::new(-3 * M, 0, 36 * M)),
        (hall, Vec3::new(2 * M, 0, -10 * M)),
        (ground, Vec3::new(3 * M, 0, 34 * M)),
    ];
    let (mut leg, mut theirs) = (0, std::collections::BTreeSet::new());
    let mut crossed = 0;
    let mut was = at(&b, id(1)).0;
    while now < 240_000_000 {
        if b.moving(id(1)).is_none() && leg < legs.len() {
            walk(&mut b, 20 + leg as u64, legs[leg].0, legs[leg].1);
            leg += 1;
        }
        tick(&mut b, &mut walks, &mut now, &mut next);
        assert_eq!(ended(&b), None, "the follow goes on at {} ms", now / 1000);
        if b.orders.paused(id(2))
            && let Some(w) = b.moving(id(2))
        {
            theirs.insert(w);
        }
        let l = at(&b, id(1)).0;
        crossed += usize::from(l != was);
        was = l;
        if leg == legs.len()
            && b.moving(id(1)).is_none()
            && at(&b, id(2)).0 == l
            && !b.orders.paused(id(2))
            && b.moving(id(2)).is_none()
        {
            break;
        }
    }
    for _ in 0..40 {
        tick(&mut b, &mut walks, &mut now, &mut next);
    }
    let (l, f) = (at(&b, id(1)), at(&b, id(2)));
    println!(
        "after {crossed} crossings by {} ms: {} walks after the leader; {} mm from it",
        now / 1000,
        theirs.len(),
        apart(l.1, f.1) / 1000
    );
    assert_eq!(ended(&b), None, "the follow goes on");
    assert!(
        crossed >= 4,
        "the leader crossed the doorway {crossed} times"
    );
    assert!(
        theirs.len() >= 2,
        "walked after it more than once: {theirs:?}"
    );
    assert_eq!((l.0, f.0), (ground, ground));
    assert!(!b.orders.paused(id(2)), "the trail again");
    assert!(
        apart(l.1, f.1) <= 3_000_000,
        "near its leader: {} µm",
        apart(l.1, f.1)
    );
}
