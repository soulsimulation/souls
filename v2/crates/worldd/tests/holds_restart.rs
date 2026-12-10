//! #7373: a world killed while a body climbs a line of holds (up into its place, or down out of it) restarts with the
//! body on the holds. The restart finds it on the line where the log had it and carries it down each hold below it to
//! the foot, never straight down through the thing, never set down at once; its `souls:restarted` entry
//! (`resume-holds`) carries the line and each limb's contact on the way, so the page draws it on the holds.

use std::collections::BTreeMap;

use import_eden::Import;
use replica::bodies::{Class, Family, Resource};
use replica::effects::{Actor, Header, schema_hash};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Purpose, Scope};
use replica::moves::Place;
use replica::pose::{Frame, Quat, Support, Vec3};
use sim::links::Doors;
use sim::slots::PlaceAt;
use sim::walk::town::Town;
use worldd::bodies::{Ask, Asked, Bodies, Placed};

const TICK: i64 = 50_000;
/// A standing place 1.55 m up (a stepladder's top), its stand point 0.7 m out along +z.
const TOP: i64 = 1_550_000;
const STAND: i64 = 700_000;
/// Its three holds at 350, 750 and 1150 mm, leaning back toward it: offsets from its point, µm.
const HOLDS: [[i64; 3]; 3] = [
    [0, 350_000 - TOP, 290_000],
    [0, 750_000 - TOP, 215_000],
    [0, 1_150_000 - TOP, 145_000],
];

fn id(n: u64) -> Id {
    Id::new(Scope([0x3d; 16]), n).unwrap()
}

fn body() -> Id {
    id(1)
}

fn ladder() -> Id {
    id(2)
}

fn point() -> Vec3 {
    Vec3::new(-38_000_000, TOP, 30_000_000)
}

fn humanoid() -> Family {
    let r = |n: &str, class| Resource {
        name: Name::new(n).unwrap(),
        class,
        slot: None,
    };
    Family {
        name: Name::new("souls:humanoid").unwrap(),
        resources: vec![
            r("souls:leg-left", Class::Locomotion),
            r("souls:leg-right", Class::Locomotion),
            r("souls:hand-left", Class::Manipulator),
            r("souls:hand-right", Class::Manipulator),
        ],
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
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/holds-restart/1").to_bytes()),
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

/// A world as a start builds it (K18c): the body added where `placed` last had it (else at the ladder's stand point),
/// then the place and its line of holds, then the body seated again if the log had it there.
fn world(placed: &Placed, at: i64) -> (Bodies, Id) {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let foot = Vec3::new(point().x, 0, point().z + STAND);
    let first = town.surfaces[&ground]
        .place(body(), frame, foot, Quat::IDENTITY)
        .expect("the foot");
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    b.add_body_at(humanoid(), first, placed)
        .expect("the body starts");
    b.add_place(PlaceAt {
        thing: ladder(),
        place: Place {
            slot: 1,
            height: TOP,
            stand: [0, STAND],
        },
        point: point(),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
    })
    .expect("the place");
    let holds = HOLDS.iter().map(|h| Vec3::new(h[0], h[1], h[2])).collect();
    b.slots.set_holds(ladder(), 1, holds);
    let refused = b.seat_placed(placed, &Default::default(), at);
    assert!(refused.is_empty(), "{refused:?}");
    b.begin(at);
    (b, ground)
}

/// The line a body on the ladder keeps to: the foot, each hold, the place.
fn line() -> Vec<Vec3> {
    let p = point();
    std::iter::once(Vec3::new(p.x, 0, p.z + STAND))
        .chain(
            HOLDS
                .iter()
                .map(|h| Vec3::new(p.x + h[0], p.y + h[1], p.z + h[2])),
        )
        .chain(std::iter::once(p))
        .collect()
}

/// How far `q` is from the nearest point of the line through `pts`, µm.
fn off_line(pts: &[Vec3], q: Vec3) -> i128 {
    pts.windows(2)
        .map(|s| {
            let (a, b) = (s[0], s[1]);
            let u = [b.x - a.x, b.y - a.y, b.z - a.z].map(i128::from);
            let v = [q.x - a.x, q.y - a.y, q.z - a.z].map(i128::from);
            let uu = u.iter().map(|x| x * x).sum::<i128>().max(1);
            let t = (u.iter().zip(&v).map(|(x, y)| x * y).sum::<i128>()).clamp(0, uu);
            (0..3)
                .map(|i| (v[i] - u[i] * t / uu).pow(2))
                .sum::<i128>()
                .isqrt()
        })
        .min()
        .unwrap_or(i128::MAX)
}

fn ask(b: &mut Bodies, n: u64, ask: Ask, now: &mut i64) {
    let asked = Asked {
        body: body(),
        actor: Actor::Soul(body()),
        ask,
        fallbacks: Vec::new(),
    };
    let mut got = b.start(vec![(id(100 + n), asked)]);
    for _ in 0..100 {
        if !got.is_empty() {
            break;
        }
        *now += TICK;
        b.step(*now);
        got = b.start(Vec::new());
    }
    got.remove(0).1.expect("started");
}

fn until_ended(b: &mut Bodies, n: u64, now: &mut i64) {
    for _ in 0..600 {
        *now += TICK;
        if let Some((_, r)) = b.step(*now).into_iter().find(|(i, _)| *i == id(100 + n)) {
            assert_eq!(r, Ok(()), "intent {n}");
            return;
        }
    }
    panic!("intent {n} never ended")
}

/// The world's `souls:restarted` entries: how, and the line of holds (field 6) if any.
fn restarted(b: &mut Bodies) -> Vec<(String, Option<Value>)> {
    let mut out = Vec::new();
    for e in std::mem::take(&mut b.wind_log) {
        for ev in e.events.iter().flatten() {
            if ev.name.as_str() != "souls:restarted" {
                continue;
            }
            let Value::Bytes(how) = &ev.fields[&2] else {
                panic!("how")
            };
            out.push((
                String::from_utf8(how.clone()).unwrap(),
                ev.fields.get(&6).cloned(),
            ));
        }
    }
    out
}

/// Climbs the ladder (up, or up then down again) and kills the world `ticks` into that climb: what its log has.
fn killed_mid_climb(down: bool, ticks: usize) -> (Placed, i64) {
    let (mut b, _) = world(&Placed::new(), 0);
    let mut now = 4 * TICK;
    b.step(now);
    ask(&mut b, 1, Ask::Sit { thing: ladder() }, &mut now);
    if down {
        until_ended(&mut b, 1, &mut now);
        ask(&mut b, 2, Ask::Rise, &mut now);
    }
    for _ in 0..ticks {
        now += TICK;
        b.step(now);
    }
    let p = b.runner.controller.body(body()).unwrap().pose;
    println!(
        "killed {} the ladder at {p:?}",
        if down { "down" } else { "up" }
    );
    (b.placed(), now)
}

fn restarts_on_the_holds(down: bool, ticks: usize) {
    let (placed, at) = killed_mid_climb(down, ticks);
    let (logged, _) = placed[&body()];
    println!("logged {logged:?}");
    let line = line();
    let (mut b, ground) = world(&placed, at);
    let mut now = at;
    let mut first = true;
    loop {
        let p = b.runner.controller.body(body()).unwrap().pose;
        assert_eq!(p.frame.node, ground, "on the ground's frame: {p:?}");
        let off = off_line(&line, p.position);
        assert!(off <= 2_000, "{off} µm off the holds at {now}: {p:?}");
        if !first && !b.runner.controller.carried(body()) {
            break;
        }
        now += TICK;
        b.step(now);
        if first {
            let said = restarted(&mut b);
            println!("restart said {said:?}");
            assert_eq!(said.len(), 1, "{said:?}");
            assert_eq!(said[0].0, "resume-holds");
            let Some(Value::Map(h)) = &said[0].1 else {
                panic!("the line of holds published: {said:?}")
            };
            let Value::Array(contacts) = &h[&3] else {
                panic!("contacts")
            };
            assert!(!contacts.is_empty(), "each limb's contact");
            first = false;
        }
        assert!(now < at + 20_000_000, "landed within 20 s");
    }
    let p = b.runner.controller.body(body()).unwrap().pose;
    assert!(
        matches!(p.support, Support::Surface { .. }),
        "standing: {p:?}"
    );
    assert!(p.position.y.abs() <= 5_000, "on the ground: {p:?}");
}

/// Killed early on the way up (stepping off the floor) and half way up: carried back down the holds below it to the
/// foot.
#[test]
fn a_restart_mid_climb_up_brings_the_body_down_the_holds() {
    restarts_on_the_holds(false, 20);
    restarts_on_the_holds(false, 45);
}

/// Killed half way down: carried on down the holds below it to the foot.
#[test]
fn a_restart_mid_climb_down_brings_the_body_down_the_holds() {
    restarts_on_the_holds(true, 20);
}
