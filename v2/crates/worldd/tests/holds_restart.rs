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
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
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

/// Where the ladder stands on the open ground: its place is 1.55 m above this.
fn open() -> Vec3 {
    Vec3::new(-38_000_000, 0, 30_000_000)
}

fn point(base: Vec3) -> Vec3 {
    Vec3::new(base.x, TOP, base.z)
}

fn foot(base: Vec3) -> Vec3 {
    Vec3::new(base.x, 0, base.z + STAND)
}

/// `p` (on the ladder's own axes, +z out to its foot) turned by `facing` and set over `base`.
fn turned(base: Vec3, facing: Quat, p: Vec3) -> Vec3 {
    let d = facing.rotate(p).expect("a turn");
    Vec3::new(base.x + d.x, d.y, base.z + d.z)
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
    world_with(placed, at, open(), Quat::IDENTITY, &[])
}

/// [`world`] with the ladder over `base` facing `facing`, and the bodies `others` standing where each is given.
fn world_with(
    placed: &Placed,
    at: i64,
    base: Vec3,
    facing: Quat,
    others: &[(Id, Vec3)],
) -> (Bodies, Id) {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    // At the foot of the ladder over the open ground; a body the log has is placed where it had it instead.
    let first = town.surfaces[&ground]
        .place(body(), frame, foot(open()), Quat::IDENTITY)
        .expect("the foot");
    let more: Vec<_> = others
        .iter()
        .map(|&(o, p)| {
            town.surfaces[&ground]
                .place(o, frame, p, Quat::IDENTITY)
                .expect("the other body")
        })
        .collect();
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    b.add_body_at(humanoid(), first, placed)
        .expect("the body starts");
    for m in more {
        b.add_body_at(humanoid(), m, &Placed::new())
            .expect("the other starts");
    }
    b.add_place(PlaceAt {
        thing: ladder(),
        place: Place {
            slot: 1,
            height: TOP,
            stand: [0, STAND],
        },
        point: point(base),
        facing,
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

/// The line a body on the ladder over `base` keeps to: the foot, each hold, the place.
fn line(base: Vec3) -> Vec<Vec3> {
    line_facing(base, Quat::IDENTITY)
}

fn line_facing(base: Vec3, facing: Quat) -> Vec<Vec3> {
    let p = point(base);
    std::iter::once(turned(base, facing, Vec3::new(0, 0, STAND)))
        .chain(
            HOLDS
                .iter()
                .map(|h| turned(base, facing, Vec3::new(h[0], TOP + h[1], h[2]))),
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
    ask_by(b, body(), n, ask, now)
}

fn ask_by(b: &mut Bodies, who: Id, n: u64, ask: Ask, now: &mut i64) {
    let asked = Asked {
        body: who,
        actor: Actor::Soul(who),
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
    let line = line(open());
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

/// Another body, standing a little out from the ladder's foot.
fn other() -> Id {
    id(3)
}

/// Horizontal distance between two points, µm.
fn across(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

/// The least distance two standard bodies keep (`Size::apart_mm`), µm.
const APART: i64 =
    replica::kinds::sizes::Size::Standard.apart_mm(replica::kinds::sizes::Size::Standard) * 1000;

/// #7478: killed half way up while another body stands at the ladder's foot. The restart never brings it down into
/// that body: it holds on the lowest hold clear of it, says so by name with the line and its contacts (legs on that
/// hold), and comes down the holds once the other has walked off. At no tick is it off the holds or within the pair's
/// least distance of the other.
#[test]
fn a_restart_with_the_foot_taken_holds_on_a_hold_and_comes_down_once_it_is_clear() {
    let (placed, at) = killed_mid_climb(false, 45);
    let base = open();
    let there = Vec3::new(base.x, 0, base.z + STAND + 250_000);
    let (mut b, ground) = world_with(&placed, at, base, Quat::IDENTITY, &[(other(), there)]);
    let line = line(base);
    let mut now = at;
    // On the holds (checked here down to the lowest; below it, against where it lands, once it has) and never in
    // the other's room.
    let check = |b: &Bodies, now: i64| {
        let c = &b.runner.controller;
        let p = c.body(body()).unwrap().pose;
        let q = c.body(other()).unwrap().pose.position;
        assert_eq!(p.frame.node, ground);
        if p.position.y >= line[1].y - 1_000 {
            let off = off_line(&line[1..], p.position);
            assert!(off <= 2_000, "{off} µm off the holds at {now}: {p:?}");
        }
        let d = across(p.position, q);
        assert!(
            d >= APART,
            "{d} µm from the other body at {now}: {p:?} {q:?}"
        );
        p.position
    };
    check(&b, now);
    now += TICK;
    b.step(now);
    let said = restarted(&mut b);
    println!("restart said {said:?}");
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, "holds-foot-taken", "named");
    let Some(Value::Map(h)) = &said[0].1 else {
        panic!("the line of holds published: {said:?}")
    };
    let Value::Array(contacts) = &h[&3] else {
        panic!("contacts")
    };
    let last_leg = |leg: &str| {
        contacts.iter().rev().find_map(|c| match c {
            Value::Array(a) if a[1] == Value::Text(Name::new(leg).unwrap()) => {
                Some(a.get(2).cloned())
            }
            _ => None,
        })
    };
    assert_eq!(
        last_leg("souls:leg-left"),
        Some(Some(Value::Uint(0))),
        "on the lowest hold"
    );
    assert_eq!(
        last_leg("souls:leg-right"),
        Some(Some(Value::Uint(0))),
        "on the lowest hold"
    );
    // Held there while the other stands at the foot.
    for _ in 0..80 {
        now += TICK;
        b.step(now);
        check(&b, now);
    }
    let held = b.runner.controller.body(body()).unwrap().pose.position;
    assert!(
        across(held, line[1]) <= 1_000 && (held.y - line[1].y).abs() <= 1_000,
        "held on the lowest hold: {held:?}"
    );
    assert!(b.on_holds.contains(&body()));
    // The other walks off; the climber comes down the holds, never into it.
    let away = Vec3::new(there.x, 0, there.z + 3_000_000);
    ask_by(
        &mut b,
        other(),
        9,
        Ask::Walk {
            node: ground,
            point: Some(away),
            gait: None,
        },
        &mut now,
    );
    let mut said = Vec::new();
    let mut way = Vec::new();
    loop {
        now += TICK;
        b.step(now);
        let p = check(&b, now);
        way.push(p);
        said.extend(restarted(&mut b));
        if said.iter().any(|(h, _)| h == "resume-holds") && !b.runner.controller.carried(body()) {
            assert!(p.y.abs() <= 5_000, "on the ground: {p:?}");
            break;
        }
        assert!(
            now < at + 30_000_000,
            "came down within 30 s: {p:?} {said:?}"
        );
    }
    // From the lowest hold straight to where it landed: its rise point at the foot (the stand point, or a step out
    // along the way out from it).
    let landed = *way.last().unwrap();
    assert!(
        across(landed, line[0]) <= 300_000,
        "at the foot: {landed:?}"
    );
    for p in &way {
        let off = off_line(&[line[1], landed], *p).min(off_line(&line[1..], *p));
        assert!(off <= 2_000, "{off} µm off the holds coming down: {p:?}");
    }
    assert!(!b.on_holds.contains(&body()));
}

/// #7478: killed half way up a ladder whose foot is cut away (a thing set down there since: no floor to stand on). The
/// restart never brings it down into the cut: it holds on the line, named `holds-foot-blocked`, and stays on the holds.
#[test]
fn a_restart_with_the_foot_blocked_holds_on_the_line_and_names_why() {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let on = |p: Vec3| {
        town.surfaces[&ground]
            .place(id(99), frame, p, Quat::IDENTITY)
            .is_ok()
    };
    // A ladder over open ground whose holds stand on it and whose foot, and all round it within a step, is cut: tried
    // facing each of four ways.
    let facings: Vec<Quat> = (0..4)
        .map(|k| Quat::from_yaw_mdeg(k * 90_000).expect("a turn"))
        .collect();
    let cut = |q: Vec3| {
        (-6..=6).all(|i| (-6..=6).all(|k| !on(Vec3::new(q.x + i * 50_000, 0, q.z + k * 50_000))))
    };
    let (base, facing) = (0..800)
        .flat_map(|i| (0..400).map(move |j| Vec3::new(-40_000_000 + i * 100_000, 0, j * 200_000)))
        .filter(|&q| !on(q))
        .flat_map(|q| facings.iter().map(move |f| (q, *f)))
        .map(|(q, f)| {
            let d = turned(Vec3::ZERO, f, Vec3::new(0, 0, STAND));
            (Vec3::new(q.x - d.x, 0, q.z - d.z), f)
        })
        .find(|&(p, f)| {
            [0, 145_000, 290_000]
                .iter()
                .all(|&z| on(turned(p, f, Vec3::new(0, 0, z))))
                && cut(turned(p, f, Vec3::new(0, 0, STAND)))
        })
        .expect("ground with a cut a ladder's length out");
    drop(town);
    let line = line_facing(base, facing);
    let hold = line[2];
    let placed = Placed::from([(
        body(),
        (
            Pose {
                frame,
                position: hold,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: ground,
                    height: 0,
                },
            },
            None,
        ),
    )]);
    let (mut b, _) = world_with(&placed, 0, base, facing, &[]);
    let mut now = 0;
    now += TICK;
    b.step(now);
    let said = restarted(&mut b);
    println!("restart said {said:?}");
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, "holds-foot-blocked", "named");
    assert!(
        matches!(&said[0].1, Some(Value::Map(_))),
        "the line and its contacts"
    );
    for _ in 0..100 {
        now += TICK;
        b.step(now);
        let p = b.runner.controller.body(body()).unwrap().pose.position;
        let off = off_line(&line, p);
        assert!(off <= 2_000, "{off} µm off the holds at {now}: {p:?}");
        assert!(
            p.y >= line[1].y - 5_000,
            "never below the lowest hold: {p:?}"
        );
    }
    assert!(
        b.on_holds.contains(&body()),
        "still held, waiting for the foot"
    );
}

/// #7478: killed half way up with another body standing under the ladder, nearer every hold and the place than the
/// pair's least distance: no point of the line is clear of it, so the restart never moves the climber nearer it. It
/// holds where it is, named, its contacts published, until the foot is clear.
#[test]
fn a_restart_with_no_point_of_the_line_clear_holds_where_it_is() {
    let (placed, at) = killed_mid_climb(false, 45);
    let (logged, _) = placed[&body()];
    let base = open();
    let under = Vec3::new(base.x, 0, base.z + 400_000);
    let (mut b, _) = world_with(&placed, at, base, Quat::IDENTITY, &[(other(), under)]);
    let mut now = at + TICK;
    b.step(now);
    let said = restarted(&mut b);
    println!("restart said {said:?}");
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].0, "holds-foot-taken", "named");
    assert!(
        matches!(&said[0].1, Some(Value::Map(_))),
        "the line and its contacts"
    );
    for _ in 0..40 {
        now += TICK;
        b.step(now);
        let p = b.runner.controller.body(body()).unwrap().pose.position;
        assert!(
            across(p, logged.position) <= 1_000 && (p.y - logged.position.y).abs() <= 1_000,
            "held where it was: {p:?}"
        );
    }
    assert!(b.on_holds.contains(&body()));
}
