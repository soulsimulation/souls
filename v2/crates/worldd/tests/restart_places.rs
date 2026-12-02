//! #5617: after a restart, a Soul sent to a point where another Soul stands must not end on top of it.
//!
//! A walk to a point asks the spot tables for a standing place near it (N9), and a body that arrived keeps its place
//! while its order lasts (`sim::host::Runner::asks` and `granted`), so the next body sent there is given a place beside
//! it, a body's room away. A restart builds the bodies again from where the log had them
//! (`Bodies::add_body_at`, as `worldd serve` does), and this test reads, test-only, the places the runner holds
//! (`runner.granted`) before and after it. It is the served restart's own body path, run in this process on N2's test
//! world, without a planner (the spot tables are the same code). The served test is `edit_served::restart_overlap`.
//!
//! Rule, set before any run: once every walk is answered and the bodies are at rest, no two bodies' centres are closer
//! than two body radii (`sim::ground::HUMAN_RADIUS`, 560 mm); and afterwards each body walks 3 m to a free point of
//! its own, answered done, at least 900 mm from where it stood.

use std::collections::BTreeMap;

use import_eden::Import;
use replica::bodies::{Class, Family, Resource};
use replica::effects::{Actor, Header, schema_hash};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Purpose, Scope};
use replica::pose::{Frame, Quat, Vec3};
use sim::ground::HUMAN_RADIUS;
use sim::links::Doors;
use sim::walk::town::Town;
use worldd::bodies::{Ask, Asked, Bodies, Placed};

const TICK: i64 = 50_000;
const S: i64 = 1_000_000;
const M: i64 = 1_000_000;
/// Two bodies' radii, µm: closer than this, two bodies overlap.
const WIDTH: i64 = 2 * HUMAN_RADIUS * 1000;

fn id(n: u64) -> Id {
    Id::new(Scope([0x56; 16]), n).unwrap()
}

fn humanoid() -> Family {
    let r = |n: &str| Resource {
        name: Name::new(n).unwrap(),
        class: Class::Locomotion,
        slot: None,
    };
    Family {
        name: Name::new("souls:humanoid").unwrap(),
        resources: vec![r("souls:leg-left"), r("souls:leg-right")],
    }
}

/// N2's test world as a town, and its ground.
fn town() -> (Town, Id) {
    let w = testworld::generate(1, 0).expect("the test world");
    let Import {
        tree, rules, nodes, ..
    } = import_eden::load(&w.text).expect("the test world loads");
    let root = nodes["world"];
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/restart-places/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(root.scope().0.to_vec())),
        (4, root.to_value()),
        (5, Value::Uint(0)),
        (6, Value::Array(Vec::new())),
        (7, Value::Array(Vec::new())),
    ]));
    let header = Header::read(&encode(&v).unwrap()).unwrap();
    let next = tree.to_state().next;
    let ground = nodes["ground"];
    let town = Town::new(tree, ground, Doors::new(header, rules, next)).expect("the town");
    (town, ground)
}

/// A point of the open ground with every point within 6 m of it, on a 1 m grid, ground a body may stand on.
fn open_point(town: &Town, ground: Id) -> Vec3 {
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let on = |x: i64, z: i64| {
        town.surfaces[&ground]
            .place(id(999), frame, Vec3::new(x, 0, z), Quat::IDENTITY)
            .is_ok()
    };
    for i in -40..40 {
        for j in -40..40 {
            let (x, z) = (i * 5 * M, j * 5 * M);
            if (-6..=6).all(|a| (-6..=6).all(|b| on(x + a * M, z + b * M))) {
                return Vec3::new(x, 0, z);
            }
        }
    }
    panic!("no open ground in the test world")
}

fn gap(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

fn at(b: &Bodies, body: Id) -> Vec3 {
    b.runner.controller.body(body).unwrap().pose.position
}

/// Sends each of `walks` (body, point) at once, each its own order, and steps until every one is answered: the
/// answers, in order.
fn walk_all(
    b: &mut Bodies,
    ground: Id,
    walks: &[(Id, Vec3)],
    order: &mut u64,
    now: &mut i64,
) -> Vec<Result<(), String>> {
    let orders: Vec<Id> = walks
        .iter()
        .map(|_| {
            *order += 1;
            id(1000 + *order)
        })
        .collect();
    let asks = walks
        .iter()
        .zip(&orders)
        .map(|(&(body, p), &o)| {
            (
                o,
                Asked {
                    body,
                    actor: Actor::Soul(body),
                    ask: Ask::Walk {
                        node: ground,
                        point: Some(p),
                        gait: None,
                    },
                    fallbacks: Vec::new(),
                },
            )
        })
        .collect();
    let started = b.start(asks);
    assert!(
        started.iter().all(|(_, r)| r.is_ok()),
        "accepted: {started:?}"
    );
    let mut out: BTreeMap<Id, Result<(), String>> = BTreeMap::new();
    let until = *now + 60 * S;
    while out.len() < orders.len() {
        assert!(*now < until, "every walk answered within 60 s: {out:?}");
        *now += TICK;
        for (i, r) in b.step(*now) {
            if orders.contains(&i) {
                out.insert(i, r);
            }
        }
    }
    // At rest: a second at walking speed past the last answer, nobody sent.
    for _ in 0..20 {
        *now += TICK;
        b.step(*now);
    }
    orders.iter().map(|o| out.remove(o).unwrap()).collect()
}

/// The closest pair among `bodies`: the gap and the pair.
fn closest(b: &Bodies, bodies: &[(Id, &str)]) -> (i64, String) {
    let mut best = (i64::MAX, String::new());
    for (i, (x, nx)) in bodies.iter().enumerate() {
        for (y, ny) in &bodies[i + 1..] {
            let d = gap(at(b, *x), at(b, *y));
            if d < best.0 {
                best = (d, format!("{nx}-{ny}"));
            }
        }
    }
    best
}

fn granted(b: &Bodies, bodies: &[(Id, &str)], p: Vec3) -> String {
    bodies
        .iter()
        .map(|(x, n)| match b.runner.granted.get(x) {
            Some(g) => format!("{n}: {} mm from the point", gap(*g, p) / 1000),
            None => format!("{n}: none"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// One and several Souls sent, after a restart, to a point where a Soul stands; and before it, the same, as a control.
#[test]
fn a_soul_sent_after_a_restart_to_a_point_where_another_stands_keeps_a_bodys_room() {
    let (t, ground) = town();
    let p = open_point(&t, ground);
    let frame = Frame {
        node: ground,
        slot: None,
    };
    // A stands on the point first; B is sent there before the restart; C, then D and E together, after it.
    let names = ["A", "B", "C", "D", "E"];
    let souls: Vec<(Id, &str)> = (1..=5).map(|n| (id(n), names[n as usize - 1])).collect();
    let start = |k: i64| Vec3::new(p.x - 4 * M + 2 * k * M, 0, p.z - 5 * M);
    let first: Vec<_> = souls
        .iter()
        .enumerate()
        .map(|(k, (s, _))| {
            t.surfaces[&ground]
                .place(*s, frame, start(k as i64), Quat::IDENTITY)
                .unwrap()
        })
        .collect();
    let mut b = Bodies::new(t, TICK).expect("the bodies");
    for m in &first {
        b.add_body_at(humanoid(), *m, &Placed::new()).unwrap();
    }
    b.begin(0);
    let (mut order, mut now) = (0, 0);
    let (a, bb, c, d, e) = (souls[0].0, souls[1].0, souls[2].0, souls[3].0, souls[4].0);
    let r = walk_all(&mut b, ground, &[(a, p)], &mut order, &mut now);
    println!(
        "A to the point: {r:?}, {} mm off it",
        gap(at(&b, a), p) / 1000
    );
    assert!(
        r[0].is_ok() && gap(at(&b, a), p) <= 50_000,
        "A on the point"
    );
    let r = walk_all(&mut b, ground, &[(bb, p)], &mut order, &mut now);
    let before = closest(&b, &souls[..2]);
    println!(
        "before the restart, B sent to the point: {r:?}; granted {}; closest pair {} mm ({})",
        granted(&b, &souls[..2], p),
        before.0 / 1000,
        before.1
    );

    // The restart: every body as the log has it, built again (`worldd serve`'s path, `add_body_at`).
    let placed: Placed = b.placed();
    let (t2, _) = town();
    let again: Vec<_> = souls
        .iter()
        .map(|(s, _)| {
            let q = placed
                .get(s)
                .map_or_else(|| b.runner.controller.body(*s).unwrap().pose, |x| x.0);
            t2.surfaces[&ground]
                .place(*s, frame, q.position, Quat::IDENTITY)
                .unwrap()
        })
        .collect();
    let mut b = Bodies::new(t2, TICK).expect("the bodies again");
    for m in &again {
        b.add_body_at(humanoid(), *m, &placed).unwrap();
    }
    b.begin(now);
    println!("after the restart, granted {}", granted(&b, &souls[..2], p));
    let r = walk_all(&mut b, ground, &[(c, p)], &mut order, &mut now);
    let one = closest(&b, &souls[..3]);
    println!(
        "after the restart, C sent to the point: {r:?}; granted {}; C {} mm from A; closest pair {} mm ({})",
        granted(&b, &souls[..3], p),
        gap(at(&b, c), at(&b, a)) / 1000,
        one.0 / 1000,
        one.1
    );
    let r = walk_all(&mut b, ground, &[(d, p), (e, p)], &mut order, &mut now);
    let several = closest(&b, &souls);
    println!(
        "after the restart, D and E sent together: {r:?}; granted {}; closest pair {} mm ({})",
        granted(&b, &souls, p),
        several.0 / 1000,
        several.1
    );
    // Each walks away to a point of its own, 3 m out from the point, 72 degrees apart.
    let away: Vec<(Id, Vec3)> = souls
        .iter()
        .enumerate()
        .map(|(k, (s, _))| {
            let turn = [
                (3000, 0),
                (927, 2853),
                (-2427, 1763),
                (-2427, -1763),
                (927, -2853),
            ][k];
            (*s, Vec3::new(p.x + turn.0 * 1000, 0, p.z + turn.1 * 1000))
        })
        .collect();
    let from: Vec<Vec3> = souls.iter().map(|(s, _)| at(&b, *s)).collect();
    let r = walk_all(&mut b, ground, &away, &mut order, &mut now);
    let mut stuck = Vec::new();
    for (k, (s, n)) in souls.iter().enumerate() {
        let (moved, off) = (gap(at(&b, *s), from[k]), gap(at(&b, *s), away[k].1));
        println!(
            "{n} walks away: {:?}, moved {} mm, {} mm off its point",
            r[k],
            moved / 1000,
            off / 1000
        );
        if r[k].is_err() || moved < 900_000 {
            stuck.push(*n);
        }
    }
    assert!(stuck.is_empty(), "every Soul walks away: {stuck:?}");
    assert!(before.0 >= WIDTH, "before the restart: {before:?}");
    assert!(
        one.0 >= WIDTH && several.0 >= WIDTH,
        "after the restart, no two bodies closer than two radii ({WIDTH} µm): one sent {one:?}, several {several:?}"
    );
}

/// With no restart: a body standing on the point that never held a place there (it was put there and never walked),
/// then X sent to the point, then Y. X is given the point and ends short of it beside Z (`done`, its place let go): Z
/// never held a place, so it keeps none (left open on #5617: a crew's carrier is such a body too). Before #5617's fix Y
/// was then given X's lost place and overlapped X; now X keeps a holder's room, and Y keeps its room from both.
#[test]
fn a_walk_that_ended_short_is_never_stood_on() {
    let (t, ground) = town();
    let p = open_point(&t, ground);
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let souls: Vec<(Id, &str)> = vec![(id(1), "Z"), (id(2), "X"), (id(3), "Y")];
    let starts = [
        p,
        Vec3::new(p.x - 3 * M, 0, p.z - 5 * M),
        Vec3::new(p.x + 3 * M, 0, p.z - 5 * M),
    ];
    let mut b = Bodies::new(t, TICK).expect("the bodies");
    for ((s, _), q) in souls.iter().zip(starts) {
        let m = b.town.surfaces[&ground]
            .place(*s, frame, q, Quat::IDENTITY)
            .unwrap();
        b.add_body_at(humanoid(), m, &Placed::new()).unwrap();
    }
    b.begin(0);
    let (mut order, mut now) = (0, 0);
    let (x, y) = (souls[1].0, souls[2].0);
    let rx = walk_all(&mut b, ground, &[(x, p)], &mut order, &mut now);
    let ry = walk_all(&mut b, ground, &[(y, p)], &mut order, &mut now);
    let pair = closest(&b, &souls);
    let by_y = gap(at(&b, y), at(&b, x)).min(gap(at(&b, y), at(&b, souls[0].0)));
    println!(
        "no restart: X to the point {rx:?}, Y {ry:?}; granted {}; closest pair {} mm ({}); Y {} mm from the nearest",
        granted(&b, &souls, p),
        pair.0 / 1000,
        pair.1,
        by_y / 1000
    );
    let away: Vec<(Id, Vec3)> = souls
        .iter()
        .enumerate()
        .map(|(k, (s, _))| {
            (
                *s,
                Vec3::new(p.x - 3 * M + 3 * M * k as i64, 0, p.z + 3 * M),
            )
        })
        .collect();
    let from: Vec<Vec3> = souls.iter().map(|(s, _)| at(&b, *s)).collect();
    let r = walk_all(&mut b, ground, &away, &mut order, &mut now);
    for (k, (s, n)) in souls.iter().enumerate() {
        let moved = gap(at(&b, *s), from[k]);
        println!("{n} walks away: {:?}, moved {} mm", r[k], moved / 1000);
        assert!(r[k].is_ok() && moved >= 900_000, "{n} walks away");
    }
    assert!(
        by_y >= WIDTH,
        "Y no closer than two radii to X or Z: {by_y} µm"
    );
}
