//! E11d review: a world killed while a Soul climbs out of a seat restarts, and every body moves after. During a climb
//! out the body's pose is a floor pose off the floor (the seat's point, over water or its thing's own box); a
//! checkpoint keeps it so. A restart once refused that pose (`off-surface`), so no body started and every move was
//! refused: a frozen world. It now places the body where it was and lets it climb on by the climb's own rule (over
//! water or its own thing's boxes, never another cut); with no clean way it is left there, and the others start.

use std::collections::BTreeMap;

use import_eden::Import;
use replica::bodies::{Class, Family, Resource};
use replica::effects::{Actor, Header, schema_hash};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Purpose, Scope};
use replica::kinds::sizes::{Build, Size};
use replica::moves::Place;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use sim::links::Doors;
use sim::slots::PlaceAt;
use sim::walk::town::Town;
use worldd::bodies::{Ask, Asked, Bodies, Placed};

const TICK: i64 = 50_000;
const S: i64 = 1_000_000;

fn id(n: u64) -> Id {
    Id::new(Scope([0x3d; 16]), n).unwrap()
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
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/climb-restart/1").to_bytes()),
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

fn on(town: &Town, ground: Id, p: Vec3) -> bool {
    let frame = Frame {
        node: ground,
        slot: None,
    };
    town.surfaces[&ground]
        .place(id(99), frame, p, Quat::IDENTITY)
        .is_ok()
}

/// Killed over its own thing: it climbs on to the ground and both bodies walk.
#[test]
fn a_restart_mid_climb_out_starts_every_body_and_each_moves() {
    restart(true);
}

/// Killed inside a cut that is not its own thing's, where it may no longer stand (no clean way out, no seat): never
/// carried through the cut, and never moved to resolve the overlap (#7129): it stays where the log had it, an entry on
/// it says so (`souls:restarted`, `resume-overlap`, from and to the same), and its next walk is accepted and moves it,
/// as the other body's does.
#[test]
fn a_restart_places_a_body_where_it_may_no_longer_stand_says_so_and_it_walks() {
    restart(false);
}

/// The world's `souls:restarted` entries since the last take: (body, how, from, to), each on the body, changing nothing.
fn restarted(b: &mut Bodies) -> Vec<(Id, String, Vec3, Vec3)> {
    let point = |v: &Value| {
        let Value::Array(a) = v else {
            panic!("a point: {v:?}")
        };
        let n = |v: &Value| match v {
            Value::Uint(n) => i64::try_from(*n).unwrap(),
            Value::Nint(n) => -i64::try_from(*n).unwrap() - 1,
            _ => panic!("a coordinate: {v:?}"),
        };
        Vec3::new(n(&a[0]), n(&a[1]), n(&a[2]))
    };
    let mut out = Vec::new();
    for e in std::mem::take(&mut b.wind_log) {
        for ev in e.events.iter().flatten() {
            if ev.name.as_str() != "souls:restarted" {
                continue;
            }
            assert!(
                matches!(&e.body, replica::effects::Body::Changes(c) if c.is_empty()),
                "an event only: {e:?}"
            );
            let body = replica::effects::read_id(&ev.fields[&1]).unwrap();
            assert_eq!(
                e.envelope.node, body,
                "on the body, so its Soul's client reads it"
            );
            let Value::Bytes(how) = &ev.fields[&2] else {
                panic!("how: {:?}", ev.fields[&2])
            };
            out.push((
                body,
                String::from_utf8(how.clone()).unwrap(),
                point(&ev.fields[&4]),
                point(&ev.fields[&5]),
            ));
        }
    }
    out
}

fn restart(own: bool) {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    // A point off the open ground with ground 1 m east of it (a solid's or a building's cut), as a body mid-climb stands.
    let off = (0..400)
        .flat_map(|i| (0..400).map(move |j| Vec3::new(-40_000_000 + i * 200_000, 0, j * 200_000)))
        .find(|&p| !on(&town, ground, p) && on(&town, ground, Vec3::new(p.x + 1_000_000, 0, p.z)))
        .expect("a point off the ground beside it");
    let near = Vec3::new(off.x + 1_000_000, 0, off.z);
    let (climber, other) = (id(1), id(2));
    let placed = Placed::from([(
        climber,
        (
            Pose {
                frame,
                position: off,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: ground,
                    height: 0,
                },
            },
            None,
        ),
    )]);
    let first = |b| town.surfaces[&ground].place(b, frame, near, Quat::IDENTITY);
    let (c0, o0) = (first(climber).unwrap(), first(other).unwrap());
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    if own {
        // The body is over its seat's thing: a box from just west of it to the ground 1 m east.
        let thing = id(50);
        let place = Place {
            slot: 1,
            height: 450_000,
            stand: [0, 300_000],
        };
        b.add_place(PlaceAt {
            thing,
            place,
            point: Vec3::new(off.x, 450_000, off.z),
            facing: Quat::IDENTITY,
            floor: ground,
            more: Vec::new(),
            turns: Vec::new(),
        })
        .expect("its seat");
        let (x0, x1, z0, z1) = (off.x - 300_000, near.x, off.z - 300_000, off.z + 300_000);
        b.slots
            .footprint(thing, vec![[[x0, z0], [x1, z0], [x1, z1], [x0, z1]]]);
    }
    b.add_body_at(humanoid(), c0, &placed)
        .expect("a body off its floor starts");
    b.add_body_at(humanoid(), o0, &placed)
        .expect("the other starts");
    b.begin(0);
    let p = b.runner.controller.body(climber).unwrap().pose.position;
    if own {
        assert_eq!(
            (p.x, p.z),
            (off.x, off.z),
            "placed where the log had it, not moved"
        );
        assert!(
            b.runner.controller.carried(climber),
            "carried on to the floor"
        );
    } else {
        assert!(
            !b.runner.controller.carried(climber),
            "never carried through the cut"
        );
        assert_eq!((p.x, p.z), (off.x, off.z), "left where the log had it");
        assert_eq!(b.resumed, vec![(climber, "resume-overlap")]);
    }
    // The first tick writes what the restart did, on the body: never a silent move.
    b.step(TICK);
    let said = restarted(&mut b);
    let how = if own { "climb-out" } else { "resume-overlap" };
    assert_eq!(said.len(), 1, "{said:?}");
    let (who, named, from, to) = &said[0];
    assert_eq!((*who, named.as_str()), (climber, how));
    assert_eq!(
        (from.x, from.z),
        (off.x, off.z),
        "from where the log had it"
    );
    if !own {
        assert_eq!(*to, p, "to where it stands");
    }
    // It lands, never further in a tick than walking speed, and then both bodies walk.
    let mut now = TICK;
    let mut last = b.runner.controller.body(climber).unwrap().pose.position;
    while b.runner.controller.carried(climber) {
        now += TICK;
        assert!(now < 10 * S, "landed within 10 s");
        b.step(now);
        let q = b.runner.controller.body(climber).unwrap().pose.position;
        let d = ((q.x - last.x).pow(2) + (q.z - last.z).pow(2)).isqrt();
        assert!(
            d <= sim::gaits::WALK.speed * TICK / S + 1,
            "{d} µm in a tick"
        );
        last = q;
    }
    let landed = b.runner.controller.body(climber).unwrap().pose;
    assert!(matches!(landed.support, Support::Surface { .. }));
    assert!(
        !own || on_after(&b, ground, landed.position),
        "on the ground: {landed:?}"
    );
    for (n, body) in [(1, climber), (2, other)] {
        let from = b.runner.controller.body(body).unwrap().pose.position;
        let walk = Asked {
            body,
            actor: Actor::Soul(body),
            ask: Ask::Walk {
                node: ground,
                point: Some(Vec3::new(from.x + 1_000_000, 0, from.z)),
                gait: None,
            },
            fallbacks: Vec::new(),
        };
        let started = b.start(vec![(id(100 + n), walk)]);
        assert!(started.iter().all(|(_, r)| r.is_ok()), "{started:?}");
        let mut done = None;
        let start = now;
        while done.is_none() && now < start + 30 * S {
            now += TICK;
            done = b
                .step(now)
                .into_iter()
                .find(|(i, _)| *i == id(100 + n))
                .map(|(_, r)| r);
        }
        let to = b.runner.controller.body(body).unwrap().pose.position;
        println!("body {n}: {from:?} -> {to:?}: {done:?}");
        assert!(to != from, "body {n} moves after the restart: {done:?}");
    }
}

fn on_after(b: &Bodies, ground: Id, p: Vec3) -> bool {
    let frame = Frame {
        node: ground,
        slot: None,
    };
    b.town.surfaces[&ground]
        .place(id(99), frame, p, Quat::IDENTITY)
        .is_ok()
}

/// E11d: a body killed during a climb out, still over the seat's thing with no clean way on (no ground within 0.6 m
/// of it, no water, its thing's box only round its seat) is seated again in that seat, not left standing off the
/// floor where nothing moves it. Its next rise climbs out or is refused by name, and it is seated still if refused.
#[test]
fn a_restart_with_no_clean_way_on_seats_the_body_again_and_it_rises_by_name() {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let clear = |p: Vec3| {
        (-3..=3).all(|i| {
            (-3..=3).all(|j| {
                !on(
                    &town,
                    ground,
                    Vec3::new(p.x + i * 200_000, 0, p.z + j * 200_000),
                )
            })
        })
    };
    let off = (0..400)
        .flat_map(|i| (0..400).map(move |j| Vec3::new(-40_000_000 + i * 200_000, 0, j * 200_000)))
        .find(|&p| clear(p))
        .expect("a point with no ground within 0.6 m");
    let start = (0..400)
        .flat_map(|i| (0..400).map(move |j| Vec3::new(-40_000_000 + i * 200_000, 0, j * 200_000)))
        .find(|&p| on(&town, ground, p))
        .expect("ground");
    let body = id(1);
    let placed = Placed::from([(
        body,
        (
            Pose {
                frame,
                position: off,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: ground,
                    height: 0,
                },
            },
            None,
        ),
    )]);
    let first = town.surfaces[&ground]
        .place(body, frame, start, Quat::IDENTITY)
        .unwrap();
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    let thing = id(50);
    b.add_place(PlaceAt {
        thing,
        place: Place {
            slot: 1,
            height: 450_000,
            stand: [0, 300_000],
        },
        point: Vec3::new(off.x, 450_000, off.z),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
    })
    .expect("its seat");
    let (x0, x1, z0, z1) = (
        off.x - 100_000,
        off.x + 100_000,
        off.z - 100_000,
        off.z + 100_000,
    );
    b.slots
        .footprint(thing, vec![[[x0, z0], [x1, z0], [x1, z1], [x0, z1]]]);
    b.add_body_at(humanoid(), first, &placed)
        .expect("a body off its floor starts");
    b.begin(0);
    let p = b.runner.controller.body(body).unwrap().pose;
    assert_eq!(p.support, Support::Slot, "seated again: {p:?}");
    assert_eq!(p.frame.node, thing);
    assert_eq!(b.slots.held_by(body), Some(thing), "its seat held");
    assert!(
        !b.runner.controller.carried(body),
        "never carried through a cut"
    );
    // Its next rise: no clean way out, so refused by name, and it is seated still.
    let asked = Asked {
        body,
        actor: Actor::Soul(body),
        ask: Ask::Rise,
        fallbacks: Vec::new(),
    };
    let mut now = 0;
    let mut got = b.start(vec![(id(100), asked)]);
    for _ in 0..100 {
        if !got.is_empty() {
            break;
        }
        now += TICK;
        b.step(now);
        got = b.start(Vec::new());
    }
    got.remove(0).1.expect("the rise starts");
    let mut ended = Vec::new();
    while ended.is_empty() && now < 20 * S {
        now += TICK;
        ended = b.step(now);
    }
    println!("the rise after the restart: {ended:?}");
    let [(i, r)] = ended.as_slice() else {
        panic!("{ended:?}")
    };
    assert_eq!(*i, id(100));
    match r {
        Ok(()) => assert!(
            b.runner.controller.carried(body) || b.slots.held_by(body).is_none(),
            "climbed out"
        ),
        Err(e) => {
            assert!(e.contains("off-surface"), "refused by name: {e}");
            assert_eq!(b.slots.held_by(body), Some(thing), "seated still");
            assert_eq!(
                b.runner.controller.body(body).unwrap().pose.support,
                Support::Slot
            );
        }
    }
}

/// E11d after E16: a body killed early in a climb out of a bench's second place (200 mm west of its first), with no
/// clean way on, is seated again in that same place (`resume-seated`), never moved to the bench's lowest free one.
/// With that place taken by another body, it takes the bench's other free place, named `resume-seated-other`.
#[test]
fn a_restart_reseats_a_body_in_the_place_it_was_climbing_out_of() {
    for taken in [false, true] {
        let (town, ground) = town();
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let clear = |p: Vec3| {
            (-4..=3).all(|i| {
                (-3..=3).all(|j| {
                    !on(
                        &town,
                        ground,
                        Vec3::new(p.x + i * 200_000, 0, p.z + j * 200_000),
                    )
                })
            })
        };
        let off = (0..400)
            .flat_map(|i| {
                (0..400).map(move |j| Vec3::new(-40_000_000 + i * 200_000, 0, j * 200_000))
            })
            .find(|&p| clear(p))
            .expect("a point with no ground within 0.6 m");
        let start = (0..400)
            .flat_map(|i| {
                (0..400).map(move |j| Vec3::new(-40_000_000 + i * 200_000, 0, j * 200_000))
            })
            .find(|&p| on(&town, ground, p))
            .expect("ground");
        let second = Vec3::new(-200_000, 0, 0);
        let (body, sitter) = (id(1), id(2));
        let placed = Placed::from([(
            body,
            (
                Pose {
                    frame,
                    position: Vec3::new(off.x + second.x, 0, off.z),
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: ground,
                        height: 0,
                    },
                },
                None,
            ),
        )]);
        let first = |b| {
            town.surfaces[&ground]
                .place(b, frame, start, Quat::IDENTITY)
                .unwrap()
        };
        let (c0, s0) = (first(body), first(sitter));
        let mut b = Bodies::new(town, TICK).expect("the bodies");
        let bench = id(50);
        b.add_place(PlaceAt {
            thing: bench,
            place: Place {
                slot: 1,
                height: 100_000,
                stand: [0, 300_000],
            },
            point: Vec3::new(off.x, 450_000, off.z),
            facing: Quat::IDENTITY,
            floor: ground,
            more: vec![second],
            turns: Vec::new(),
        })
        .expect("the bench");
        let (x0, x1, z0, z1) = (
            off.x - 300_000,
            off.x + 100_000,
            off.z - 100_000,
            off.z + 100_000,
        );
        b.slots
            .footprint(bench, vec![[[x0, z0], [x1, z0], [x1, z1], [x0, z1]]]);
        if taken {
            b.add_body_at(humanoid(), s0, &Placed::new()).unwrap();
            b.slots
                .restore(
                    &mut b.runner.controller,
                    sitter,
                    (bench, Some(1)),
                    Some(second),
                    None,
                    sim::controller::Stance::Sit,
                    0,
                )
                .expect("the other body in the second place");
        }
        b.add_body_at(humanoid(), c0, &placed)
            .expect("a body off its floor starts");
        b.begin(0);
        let p = b.runner.controller.body(body).unwrap().pose;
        assert_eq!(p.support, Support::Slot, "seated again: {p:?}");
        let (want, name) = if taken {
            (Vec3::ZERO, "resume-seated-other")
        } else {
            (second, "resume-seated")
        };
        assert_eq!(p.position, want, "the place: {p:?}");
        assert_eq!(b.slots.spot_of(body), Some((bench, 1, u32::from(!taken))));
        assert_eq!(b.resumed, vec![(body, name)]);
    }
}

/// E11d review of #4551 (#4673's case): a body killed during a climb out with no clean way on, beside a seat that
/// moves with its cabin (N14) while that cabin is away from its own stop, is never seated into the away cabin (it would
/// ride off, a named jump): it stands at its floor's nearest legal point, `resume-placed`, and its next walk is
/// accepted, done and moves it, never seated in the cabin through the cabin's return.
#[test]
fn a_restart_beside_an_away_cabin_places_the_body_out_of_it_and_it_walks() {
    use sim::courses::{Course, Shape, Station};
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let clear = |p: Vec3| {
        (-3..=3).all(|i| {
            (-3..=3).all(|j| {
                !on(
                    &town,
                    ground,
                    Vec3::new(p.x + i * 200_000, 0, p.z + j * 200_000),
                )
            })
        })
    };
    let off = (0..400)
        .flat_map(|i| (0..400).map(move |j| Vec3::new(-40_000_000 + i * 200_000, 0, j * 200_000)))
        .find(|&p| clear(p))
        .expect("a point with no ground within 0.6 m");
    let start = (0..400)
        .flat_map(|i| (0..400).map(move |j| Vec3::new(-40_000_000 + i * 200_000, 0, j * 200_000)))
        .find(|&p| on(&town, ground, p))
        .expect("ground");
    let body = id(1);
    let placed = Placed::from([(
        body,
        (
            Pose {
                frame,
                position: off,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: ground,
                    height: 0,
                },
            },
            None,
        ),
    )]);
    let first = town.surfaces[&ground]
        .place(body, frame, start, Quat::IDENTITY)
        .unwrap();
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    let cabin = id(50);
    let seat = PlaceAt {
        thing: cabin,
        place: Place {
            slot: 1,
            height: 450_000,
            stand: [0, 300_000],
        },
        point: Vec3::new(off.x, 450_000, off.z),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
    };
    b.add_place(seat.clone()).expect("its seat");
    // Its cabin runs there and back between its own stop and one 3 m on, 10 s at each, at 1 m/s: 11 s in, it is
    // between the two, away from its own stop.
    let far = Vec3::new(off.x, 450_000, off.z + 3_000_000);
    let course = Course {
        stations: vec![
            Station {
                at: seat.point,
                dwell: 10 * S,
            },
            Station {
                at: far,
                dwell: 10 * S,
            },
        ],
        shape: Shape::ThereAndBack,
        speed: S,
        t0: 0,
        within: 30 * S,
    };
    let there = PlaceAt {
        turns: Vec::new(),
        point: far,
        ..seat.clone()
    };
    b.slots
        .run(
            cabin,
            1,
            &course,
            vec![(0, seat), (1, there)],
            &std::collections::BTreeSet::from([0]),
        )
        .expect("its run");
    let (x0, x1, z0, z1) = (
        off.x - 100_000,
        off.x + 100_000,
        off.z - 100_000,
        off.z + 100_000,
    );
    b.slots
        .footprint(cabin, vec![[[x0, z0], [x1, z0], [x1, z1], [x0, z1]]]);
    let mut now = 11 * S;
    assert!(!b.slots.at_own_stop(cabin, 1, now), "the cabin is away");
    b.add_body_at(humanoid(), first, &placed)
        .expect("a body off its floor starts");
    b.begin(now);
    let p = b.runner.controller.body(body).unwrap().pose;
    assert_eq!(b.slots.held_by(body), None, "not in the away cabin: {p:?}");
    assert!(
        matches!(p.support, Support::Surface { .. }),
        "on its floor: {p:?}"
    );
    assert!(
        on_after(&b, ground, p.position),
        "at a point it may stand on: {p:?}"
    );
    assert!(!b.runner.controller.carried(body), "never carried off");
    assert_eq!(b.resumed, vec![(body, "resume-placed")]);
    // Its next walk is accepted and done: to the nearest open ground (ground all round it for 1 m). Through the
    // cabin's return to its own stop (26 s) and on, it is never seated in the cabin.
    let open = |p: Vec3| {
        (-2..=2).all(|i| {
            (-2..=2).all(|j| {
                on(
                    &b.town,
                    ground,
                    Vec3::new(p.x + i * 500_000, 0, p.z + j * 500_000),
                )
            })
        })
    };
    let mut near: Vec<Vec3> = (-50..=50)
        .flat_map(|i| {
            (-50..=50).map(move |j| Vec3::new(off.x + i * 400_000, 0, off.z + j * 400_000))
        })
        .collect();
    near.sort_by_key(|p| ((p.x - off.x).pow(2) + (p.z - off.z).pow(2), p.x, p.z));
    let to = near
        .into_iter()
        .find(|&p| open(p))
        .expect("open ground within 20 m");
    let walk = Asked {
        body,
        actor: Actor::Soul(body),
        ask: Ask::Walk {
            node: ground,
            point: Some(to),
            gait: None,
        },
        fallbacks: Vec::new(),
    };
    let started = b.start(vec![(id(100), walk)]);
    println!("the walk after the restart: {started:?}");
    assert!(started.iter().all(|(_, r)| r.is_ok()), "{started:?}");
    let mut done = None;
    let until = now + 60 * S;
    while now < until {
        now += TICK;
        if let Some((_, r)) = b.step(now).into_iter().find(|(i, _)| *i == id(100)) {
            done.get_or_insert((now, r));
        }
        assert_eq!(b.slots.held_by(body), None, "never seated in the cabin");
        assert!(!b.runner.controller.carried(body), "never carried off");
    }
    println!("the walk's answer: {done:?}");
    let (_, r) = done.expect("the walk is answered");
    r.expect("the walk is done");
    let q = b.runner.controller.body(body).unwrap().pose.position;
    assert!(q != p.position, "it moved: {q:?}");
}

/// Walks `body` 1 m east of where it stands and steps until the walk ends: its answer, and whether it moved.
fn walk_east(
    b: &mut Bodies,
    ground: Id,
    body: Id,
    order: Id,
    now: &mut i64,
) -> (Result<(), String>, bool) {
    let from = b.runner.controller.body(body).unwrap().pose.position;
    let walk = Asked {
        body,
        actor: Actor::Soul(body),
        ask: Ask::Walk {
            node: ground,
            point: Some(Vec3::new(from.x + 1_000_000, 0, from.z)),
            gait: None,
        },
        fallbacks: Vec::new(),
    };
    let started = b.start(vec![(order, walk)]);
    assert!(
        started.iter().all(|(_, r)| r.is_ok()),
        "accepted: {started:?}"
    );
    let until = *now + 30 * S;
    while *now < until {
        *now += TICK;
        if let Some((_, r)) = b.step(*now).into_iter().find(|(i, _)| *i == order) {
            let to = b.runner.controller.body(body).unwrap().pose.position;
            return (r, to != from);
        }
    }
    panic!("the walk of {body:?} was not answered in 30 s");
}

/// #5695: a world killed while the world carried a Soul down from a raised standing slot (#5669: a stage's 940 mm, a
/// lectern's 100 mm) restarts with the body over its floor but above it. It is never set down there at once: placed
/// where the log had it, its height kept, it is carried on down to the floor under it (`climb-out`, said with the first
/// tick), no tick moving it more than a walk's 35 mm up or down or 70 mm sideways, and its next walk is done. Two
/// restarts from one log go the same, tick for tick.
#[test]
fn a_restart_mid_step_down_carries_the_body_down_at_a_walks_climb() {
    for above in [940_000, 500_000, 100_000] {
        let one = step_down_restart(above);
        assert!(one.len() > 2, "{above} µm: carried over ticks: {one:?}");
        assert_eq!(
            one,
            step_down_restart(above),
            "{above} µm: two restarts from one log go the same"
        );
    }
}

/// A restart of a body logged `above` µm over a point of the open ground: its position after each tick until it lands.
fn step_down_restart(above: i64) -> Vec<Vec3> {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let foot = (0..400)
        .flat_map(|i| (0..400).map(move |j| Vec3::new(-40_000_000 + i * 200_000, 0, j * 200_000)))
        .find(|&p| on(&town, ground, p) && on(&town, ground, Vec3::new(p.x + 1_000_000, 0, p.z)))
        .expect("a point on the ground with ground 1 m east");
    let body = id(1);
    let first = town.surfaces[&ground]
        .place(body, frame, foot, Quat::IDENTITY)
        .unwrap();
    let floor = first.pose.position;
    let high = Vec3::new(floor.x, floor.y + above, floor.z);
    let placed = Placed::from([(
        body,
        (
            Pose {
                frame,
                position: high,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: ground,
                    height: 0,
                },
            },
            None,
        ),
    )]);
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    b.add_body_at(humanoid(), first, &placed)
        .expect("a body above its floor starts");
    b.begin(0);
    let p = b.runner.controller.body(body).unwrap().pose.position;
    assert_eq!(p, high, "placed where the log had it, its height kept");
    assert!(b.runner.controller.carried(body), "carried on down");
    let mut trace = vec![p];
    let mut now = 0;
    while b.runner.controller.carried(body) {
        now += TICK;
        assert!(now < 10 * S, "landed within 10 s");
        b.step(now);
        trace.push(b.runner.controller.body(body).unwrap().pose.position);
    }
    let said = restarted(&mut b);
    assert_eq!(said.len(), 1, "{said:?}");
    let (who, how, from, to) = &said[0];
    assert_eq!((*who, how.as_str()), (body, "climb-out"));
    assert_eq!(
        (from.x, from.z),
        (high.x, high.z),
        "from where the log had it"
    );
    assert_eq!((to.x, to.z), (floor.x, floor.z), "to the floor under it");
    for w in trace.windows(2) {
        let (a, q) = (w[0], w[1]);
        let side = ((q.x - a.x).pow(2) + (q.z - a.z).pow(2)).isqrt();
        assert!(side <= 70_000, "{above} µm: {side} µm sideways in a tick");
        assert!(
            (q.y - a.y).abs() <= 35_000,
            "{above} µm: {} µm up or down in a tick",
            q.y - a.y
        );
    }
    let landed = b.runner.controller.body(body).unwrap().pose;
    assert_eq!(landed.position, floor, "on the floor under it");
    assert!(matches!(landed.support, Support::Surface { .. }));
    let (r, moved) = walk_east(&mut b, ground, body, id(100), &mut now);
    r.expect("its next walk is done");
    assert!(moved, "it walked");
    trace
}

/// #5993: a body logged over its floor but below it (the log written before its ground was corrected, as #5984 raised
/// dry ground beside water to the covers' tops) restarts standing on the floor, never left inside the ground, and an
/// entry on it names the lift (`resume-lifted`) with the height the log had and the one it stands at; its next walk is
/// done. Within a walk's climb in a tick (35 mm) it is set on the floor as a step would set it, with no entry.
#[test]
fn a_restart_names_a_body_lifted_onto_its_corrected_ground() {
    for below in [19_000_000, 2_000_000, 100_000, 20_000] {
        let (town, ground) = town();
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let foot = (0..400)
            .flat_map(|i| {
                (0..400).map(move |j| Vec3::new(-40_000_000 + i * 200_000, 0, j * 200_000))
            })
            .find(|&p| {
                on(&town, ground, p) && on(&town, ground, Vec3::new(p.x + 1_000_000, 0, p.z))
            })
            .expect("a point on the ground with ground 1 m east");
        let body = id(1);
        let first = town.surfaces[&ground]
            .place(body, frame, foot, Quat::IDENTITY)
            .unwrap();
        let floor = first.pose.position;
        let low = Vec3::new(floor.x, floor.y - below, floor.z);
        let placed = Placed::from([(
            body,
            (
                Pose {
                    frame,
                    position: low,
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: ground,
                        height: 0,
                    },
                },
                None,
            ),
        )]);
        let mut b = Bodies::new(town, TICK).expect("the bodies");
        b.add_body_at(humanoid(), first, &placed)
            .expect("a body below its floor starts");
        b.begin(0);
        let p = b.runner.controller.body(body).unwrap().pose.position;
        assert_eq!(p, floor, "{below} µm: standing on its floor");
        assert!(
            !b.runner.controller.carried(body),
            "{below} µm: not carried"
        );
        let mut now = TICK;
        b.step(now);
        let said = restarted(&mut b);
        if below <= sim::slots::RESUME_ABOVE {
            assert!(
                said.is_empty(),
                "{below} µm: within a step, no entry: {said:?}"
            );
        } else {
            assert_eq!(
                said,
                vec![(body, "resume-lifted".to_owned(), low, floor)],
                "{below} µm: the lift named, from the log's height to the floor's"
            );
        }
        let (r, moved) = walk_east(&mut b, ground, body, id(100), &mut now);
        r.expect("its next walk is done");
        assert!(moved, "{below} µm: it walked");
    }
}

/// Two bodies the log had at one point where neither may stand: neither is moved to resolve the overlap (#7129), each
/// is named and told where it stands (`resume-overlap`), and both walks are done.
#[test]
fn a_restart_leaves_two_bodies_logged_at_one_spot_where_they_were_and_both_walk() {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let off = (0..400)
        .flat_map(|i| (0..400).map(move |j| Vec3::new(-40_000_000 + i * 200_000, 0, j * 200_000)))
        .find(|&p| !on(&town, ground, p) && on(&town, ground, Vec3::new(p.x + 1_000_000, 0, p.z)))
        .expect("a point off the ground beside it");
    let near = Vec3::new(off.x + 1_000_000, 0, off.z);
    let logged = Pose {
        frame,
        position: off,
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: ground,
            height: 0,
        },
    };
    let (a, c) = (id(1), id(2));
    let placed = Placed::from([(a, (logged, None)), (c, (logged, None))]);
    let first = |n| {
        town.surfaces[&ground]
            .place(n, frame, near, Quat::IDENTITY)
            .unwrap()
    };
    let (a0, c0) = (first(a), first(c));
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    b.add_body_at(humanoid(), a0, &placed)
        .expect("the first starts");
    b.add_body_at(humanoid(), c0, &placed)
        .expect("the second starts");
    b.begin(0);
    assert_eq!(
        b.resumed,
        vec![(a, "resume-overlap"), (c, "resume-overlap")]
    );
    for body in [a, c] {
        let p = b.runner.controller.body(body).unwrap().pose.position;
        assert_eq!((p.x, p.z), (off.x, off.z), "left where the log had it");
    }
    b.step(TICK);
    assert_eq!(restarted(&mut b).len(), 2, "each told");
    let mut now = TICK;
    for (n, body) in [(1, a), (2, c)] {
        let (r, moved) = walk_east(&mut b, ground, body, id(100 + n), &mut now);
        r.expect("the walk is done");
        assert!(moved, "body {n} moved");
    }
}

/// #6376 A4, #7129: two medium bodies the log had at one point where neither may stand are left there, each named
/// (`resume-overlap`), and both walks are done.
#[test]
fn a_restart_leaves_two_medium_bodies_logged_at_one_spot_where_they_were_and_both_walk() {
    let (mut town, ground) = town();
    town.prepare_classes([Size::Medium]).unwrap();
    let medium = Build {
        size: Size::Medium,
        ..Build::STANDARD
    };
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let on_medium = |town: &Town, p: Vec3| {
        town.surfaces_for(Size::Medium).unwrap()[&ground]
            .place_built(id(99), frame, p, Quat::IDENTITY, medium)
            .is_ok()
    };
    let off = (0..400)
        .flat_map(|i| (0..400).map(move |j| Vec3::new(-40_000_000 + i * 200_000, 0, j * 200_000)))
        .find(|&p| !on_medium(&town, p) && on_medium(&town, Vec3::new(p.x + 1_000_000, 0, p.z)))
        .expect("a point off the ground beside it");
    let near = Vec3::new(off.x + 1_000_000, 0, off.z);
    let logged = Pose {
        frame,
        position: off,
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: ground,
            height: 0,
        },
    };
    let (a, c) = (id(1), id(2));
    let placed = Placed::from([(a, (logged, None)), (c, (logged, None))]);
    let first = |n| {
        town.surfaces_for(Size::Medium).unwrap()[&ground]
            .place_built(n, frame, near, Quat::IDENTITY, medium)
            .unwrap()
    };
    let (a0, c0) = (first(a), first(c));
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    b.add_body_at_built(humanoid(), a0, &placed, medium)
        .expect("the first starts");
    b.add_body_at_built(humanoid(), c0, &placed, medium)
        .expect("the second starts");
    b.begin(0);
    assert_eq!(
        b.resumed,
        vec![(a, "resume-overlap"), (c, "resume-overlap")]
    );
    for body in [a, c] {
        let p = b.runner.controller.body(body).unwrap().pose.position;
        assert_eq!((p.x, p.z), (off.x, off.z), "left where the log had it");
    }
    b.step(TICK);
    assert_eq!(restarted(&mut b).len(), 2, "each told");
    let mut now = TICK;
    for (n, body) in [(1, a), (2, c)] {
        let (r, moved) = walk_east(&mut b, ground, body, id(100 + n), &mut now);
        r.expect("the walk is done");
        assert!(moved, "body {n} moved");
    }
}

/// A body the log had seated in a seat that is gone at the restart stands at a point it may stand on, named
/// `resume-stood` with an entry on it, is logged as the log had it (its next row heals the log), and its next walk is
/// done.
#[test]
fn a_restart_with_a_seat_gone_stands_the_body_says_so_and_it_walks() {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let stand = (0..400)
        .flat_map(|i| (0..400).map(move |j| Vec3::new(-40_000_000 + i * 200_000, 0, j * 200_000)))
        .find(|&p| (0..=5).all(|k| on(&town, ground, Vec3::new(p.x + k * 200_000, 0, p.z))))
        .expect("open ground");
    let body = id(1);
    let gone = id(50);
    let seated = Pose {
        frame: Frame {
            node: gone,
            slot: Some(1),
        },
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: Support::Slot,
    };
    let placed = Placed::from([(body, (seated, Some(sim::controller::Stance::Sit)))]);
    let added = town.surfaces[&ground]
        .place(body, frame, stand, Quat::IDENTITY)
        .unwrap();
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    b.add_body_at(humanoid(), added, &placed)
        .expect("it starts");
    b.begin(0);
    let refused = b.seat_placed(&placed, &Default::default(), 0);
    assert_eq!(refused.len(), 1, "its seat is gone: {refused:?}");
    assert_eq!(b.resumed, vec![(body, "resume-stood")]);
    let p = b.runner.controller.body(body).unwrap().pose;
    assert!(
        on_after(&b, ground, p.position),
        "standing where it may: {p:?}"
    );
    b.step(TICK);
    let said = restarted(&mut b);
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!((said[0].0, said[0].1.as_str()), (body, "resume-stood"));
    assert!(
        b.moved().iter().any(|row| row.0 == body),
        "its row is written again"
    );
    let mut now = TICK;
    let (r, moved) = walk_east(&mut b, ground, body, id(100), &mut now);
    r.expect("the walk is done");
    assert!(moved, "it moved");
}

/// An open ground 20 m square holding Eden's bench seat at the origin and its table 3 m east (today's solids and slots,
/// the facts' rows): the ground under the bench's seats and the table's top is cut since the first-day tester's round
/// 2 (`sim::ground::scene`).
const BENCH_AND_TABLE: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [{"ref": "core-bench-seat@1", "hash": "ab", "name": "core:bench_seat", "form": "point"},
            {"ref": "core-table@1", "hash": "ac", "name": "core:table", "form": "point"}],
  "things": [
    {"id": "e_bench", "def": "core-bench-seat@1", "ref": "core-bench-seat@1", "parent": null,
     "pose": [0, 0, 0, 0], "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "bench",
     "solids": [[-600, 0, 15, 135, 0, 15, 405, 0, 0], [600, 0, 15, 135, 0, 15, 405, 0, 0]],
     "slots": [{"n": 1, "id": "seat-1", "kind": "seat", "at": [-350, 465, 0], "yaw": 0, "capacity": 1},
               {"n": 2, "id": "seat-2", "kind": "seat", "at": [350, 465, 0], "yaw": 0, "capacity": 1}]},
    {"id": "e_table", "def": "core-table@1", "ref": "core-table@1", "parent": null,
     "pose": [3000, 0, 0, 0], "world": [3000, 0, 0, 0], "scale_ppm": 1000000, "name": "table",
     "solids": [[-520, -320, 30, 30, 0, 0, 700, 0, 0], [520, -320, 30, 30, 0, 0, 700, 0, 0],
                [-520, 320, 30, 30, 0, 0, 700, 0, 0], [520, 320, 30, 30, 0, 0, 700, 0, 0]],
     "slots": [{"n": 1, "id": "top", "kind": "surface", "at": [0, 750, 0], "yaw": 0, "capacity": 12}]}
  ],
  "doors": [],
  "places": [{"id": "square.area", "of": "area", "kind": "square", "name": "the square",
              "polygon": [[-10000, -10000], [10000, -10000], [10000, 10000], [-10000, 10000]]}],
  "bake": {"things": 2},
  "byRef": {"core-bench-seat@1": 1, "core-table@1": 1}
}"#;

/// First-day tester, round 2: a body the log had standing where the ground under a bench's seats or a table's top is
/// now cut (in the bench's middle, under the table) is never stuck there after a restart. The bench's body climbs out
/// over the bench's own boxes (its footprint, which holds the box under its seats); the table's, under a thing with no
/// seat, is not moved to resolve the overlap (#7129): it stays, named (`resume-overlap`). Both then walk.
#[test]
fn a_restart_leaves_no_body_under_a_bench_or_a_table_stuck_and_they_walk() {
    let (town, nodes) = town_of(BENCH_AND_TABLE);
    let ground = nodes["ground"];
    let bench = nodes["e_bench"];
    restart_under(town, ground, bench);
}

/// A town of the facts `text` (an open ground and what stands on it), and its nodes by key.
fn town_of(text: &str) -> (Town, BTreeMap<String, Id>) {
    let Import {
        tree, rules, nodes, ..
    } = import_eden::load(text).expect("the facts load");
    let root = nodes["world"];
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/climb-restart/1").to_bytes()),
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
    (town, nodes)
}

/// A pen on the open ground: four walls round a 2 m square, no gap. Its inside is ground no walk from outside reaches:
/// `View::sealed` says so there and not outside, so a seat's stand point is never moved in (`places::register`).
const PEN: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [{"ref": "core-fence@1", "hash": "ad", "name": "core:fence", "form": "point"}],
  "things": [
    {"id": "e_pen", "def": "core-fence@1", "ref": "core-fence@1", "parent": null,
     "pose": [0, 0, 0, 0], "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "pen",
     "solids": [[0, -1500, 1600, 100, 0, 0, 1500, 0, 0], [0, 1500, 1600, 100, 0, 0, 1500, 0, 0],
                [-1500, 0, 100, 1600, 0, 0, 1500, 0, 0], [1500, 0, 100, 1600, 0, 0, 1500, 0, 0]]}
  ],
  "doors": [],
  "places": [{"id": "square.area", "of": "area", "kind": "square", "name": "the square",
              "polygon": [[-10000, -10000], [10000, -10000], [10000, 10000], [-10000, 10000]]}],
  "bake": {"things": 1},
  "byRef": {"core-fence@1": 1}
}"#;

/// A body the log had standing inside the walled pen (ground, but sealed off from the main ground) is never left
/// there at a restart, nor placed in another pocket: it is placed at the nearest point of the main ground, outside
/// the pen (`resume-placed`), and walks.
#[test]
fn a_restart_places_a_body_logged_in_a_sealed_pocket_outside_it_and_it_walks() {
    let (mut town, nodes) = town_of(PEN);
    let ground = nodes["ground"];
    town.set_entry(OUTSIDE);
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let body = id(1);
    let logged = Pose {
        frame,
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: ground,
            height: 0,
        },
    };
    let placed = Placed::from([(body, (logged, None))]);
    let added = town.surfaces[&ground]
        .place(body, frame, Vec3::new(4_000_000, 0, 0), Quat::IDENTITY)
        .unwrap();
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    b.add_body_at(humanoid(), added, &placed)
        .expect("it starts");
    b.begin(0);
    let p = b.runner.controller.body(body).unwrap().pose.position;
    println!("resumed {:?} at {p:?}", b.resumed);
    assert_eq!(b.resumed, vec![(body, "resume-placed")]);
    assert!(
        p.x.abs() > 1_600_000 || p.z.abs() > 1_600_000,
        "outside the pen: {p:?}"
    );
    assert!(on_after(&b, ground, p), "where it may stand: {p:?}");
    let mut now = 0;
    let (r, moved) = walk_east(&mut b, ground, body, id(100), &mut now);
    r.expect("the walk is done");
    assert!(moved, "it walks");
}

/// Where the pen's world has its entry, µm: outside the pen.
const OUTSIDE: Vec3 = Vec3 {
    x: 4_000_000,
    y: 0,
    z: 0,
};

/// The pen's inside is sealed off from the ground holding the world's entry, outside it is not; with the entry inside
/// the pen, the pen is the main ground and outside is sealed; with no entry known, nothing is.
#[test]
fn ground_sealed_off_from_the_main_ground_is_named_sealed() {
    let (mut town, nodes) = town_of(PEN);
    let ground = nodes["ground"];
    assert!(on(&town, ground, Vec3::ZERO), "the pen's inside is ground");
    assert!(on(&town, ground, OUTSIDE), "outside it too");
    let view = town.view();
    assert!(
        !view.sealed(ground, Vec3::ZERO) && !view.sealed(ground, OUTSIDE),
        "no entry known: nothing sealed"
    );
    town.set_entry(OUTSIDE);
    let view = town.view();
    assert!(
        view.sealed(ground, Vec3::ZERO),
        "the pen's inside is sealed off"
    );
    assert!(!view.sealed(ground, OUTSIDE), "outside it is not");
    town.set_entry(Vec3::ZERO);
    let view = town.view();
    assert!(
        !view.sealed(ground, Vec3::ZERO) && view.sealed(ground, OUTSIDE),
        "the entry's part is the main ground, whatever its size"
    );
}

/// Standard base64, for the terrain written in a test.
fn b64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            if k <= c.len() {
                s.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// A small island in a large sea: four 16 m terrain tiles under one sea at -0.2 m, the bed 1 m down everywhere but
/// the island (4 m to 8 m each way, at 0) in the first tile. The sea's ground spans four squares, the island's one.
fn island() -> String {
    let n = 16;
    let tile = |tx: i32, tz: i32| {
        let mut heights = Vec::new();
        for j in 0..=n {
            for i in 0..=n {
                let dry = tx == 0 && tz == 0 && (4..=8).contains(&i) && (4..=8).contains(&j);
                let h: i32 = if dry { 0 } else { -1_000 };
                heights.extend_from_slice(&h.to_le_bytes());
            }
        }
        format!(
            r#"{{"tx": {tx}, "tz": {tz}, "heights": "{}", "classes": "{}"}}"#,
            b64(&heights),
            b64(&vec![0u8; (n * n) as usize])
        )
    };
    let tiles = [tile(0, 0), tile(1, 0), tile(0, 1), tile(1, 1)].join(", ");
    // The sea in four parts round the island, so its outline leaves the island out.
    let sea = [
        (0, 0, 32_000, 3_000),
        (0, 9_000, 32_000, 32_000),
        (0, 3_000, 3_000, 9_000),
        (9_000, 3_000, 32_000, 9_000),
    ]
    .iter()
    .enumerate()
    .map(|(k, (x0, z0, x1, z1))| {
        format!(
            r#"{{"id": "sea{k}.water", "of": "water", "kind": "sea", "name": "sea",
              "polygon": [[{x0}, {z0}], [{x1}, {z0}], [{x1}, {z1}], [{x0}, {z1}]], "level": -200}}"#
        )
    })
    .collect::<Vec<_>>()
    .join(", ");
    format!(
        r#"{{"format": "souls/import-eden/1", "kinds": [], "things": [], "doors": [],
          "places": [{sea}],
          "bake": {{}}, "byRef": {{}}, "ground": {{"tileM": {n}, "tiles": [{tiles}]}}}}"#
    )
}

/// Reviewer, PR #4848: the main ground is the part holding the world's entry, never the part with the most pieces. On
/// a small island in a large sea (the sea's ground in more pieces than the island's), with the entry on the island, no
/// dry point is sealed: a restart leaves a body on the island where it stood.
#[test]
fn on_a_small_island_in_a_large_sea_no_dry_point_is_sealed() {
    let (mut town, nodes) = town_of(&island());
    let ground = nodes["ground"];
    let sea = Vec3::new(20_000_000, 0, 20_000_000);
    // The island's part is not the one with the most pieces: a rule by size would seal it.
    let parts = town.map.parts(sim::routes::HANDS);
    let size = |part: u32| parts.iter().filter(|&&q| q == part).count();
    let on_island = town
        .map
        .spot(ground, Vec3::new(6_000_000, 0, 6_000_000))
        .unwrap();
    let island_part = parts[on_island.piece as usize];
    assert!(
        parts.iter().any(|&q| size(q) > size(island_part)),
        "another part has more pieces than the island's ({})",
        size(island_part)
    );
    assert!(
        sim::mover::Floors::wet(&town, ground, sea),
        "the sea is water"
    );
    town.set_entry(Vec3::new(6_000_000, 0, 6_000_000));
    let mut dry = 0;
    for i in 0..=40 {
        for j in 0..=40 {
            let p = Vec3::new(4_000_000 + i * 100_000, 0, 4_000_000 + j * 100_000);
            if on(&town, ground, p) {
                dry += 1;
                assert!(
                    !sim::mover::Floors::sealed(&town, ground, p, Build::STANDARD),
                    "the island's ground at {p:?} is not sealed"
                );
            }
        }
    }
    assert!(dry > 100, "the island is ground: {dry} points");
    let body = id(1);
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let at = Vec3::new(6_000_000, 0, 6_000_000);
    let logged = Pose {
        frame,
        position: at,
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: ground,
            height: 0,
        },
    };
    let placed = Placed::from([(body, (logged, None))]);
    let added = town.surfaces[&ground]
        .place(body, frame, at, Quat::IDENTITY)
        .unwrap();
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    b.add_body_at(humanoid(), added, &placed)
        .expect("it starts");
    b.begin(0);
    assert_eq!(b.resumed, vec![], "it stands where it stood");
    let p = b.runner.controller.body(body).unwrap().pose.position;
    assert_eq!((p.x, p.z), (at.x, at.z));
}

/// The pen with a gap 620 mm wide in its east wall: wide enough for a small body (0.2 m, cut 260 mm each side), too
/// narrow for today's walking body (0.28 m, 340 mm each side).
const PEN_GAP: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [{"ref": "core-fence@1", "hash": "ad", "name": "core:fence", "form": "point"}],
  "things": [
    {"id": "e_pen", "def": "core-fence@1", "ref": "core-fence@1", "parent": null,
     "pose": [0, 0, 0, 0], "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "pen",
     "solids": [[0, -1500, 1600, 100, 0, 0, 1500, 0, 0], [0, 1500, 1600, 100, 0, 0, 1500, 0, 0],
                [-1500, 0, 100, 1600, 0, 0, 1500, 0, 0],
                [1500, 955, 100, 645, 0, 0, 1500, 0, 0], [1500, -955, 100, 645, 0, 0, 1500, 0, 0]]}
  ],
  "doors": [],
  "places": [{"id": "square.area", "of": "area", "kind": "square", "name": "the square",
              "polygon": [[-10000, -10000], [10000, -10000], [10000, 10000], [-10000, 10000]]}],
  "bake": {"things": 1},
  "byRef": {"core-fence@1": 1}
}"#;

/// Reviewer, PR #4848: whether ground is sealed is read on the map for the body's own size. Inside the gapped pen is
/// sealed off for today's walking body but not for a small one, which walks through the gap: a small body the log had
/// inside is left where it stood at a restart, never moved out as a standard body would be.
#[test]
fn a_small_body_on_ground_only_small_bodies_reach_is_not_moved() {
    let (mut town, nodes) = town_of(PEN_GAP);
    let ground = nodes["ground"];
    town.prepare_classes([Size::Small]).unwrap();
    town.set_entry(OUTSIDE);
    let small = Build {
        size: Size::Small,
        ..Build::STANDARD
    };
    assert!(
        sim::mover::Floors::sealed(&town, ground, Vec3::ZERO, Build::STANDARD),
        "sealed off for today's walking body"
    );
    assert!(
        !sim::mover::Floors::sealed(&town, ground, Vec3::ZERO, small),
        "not for a small body"
    );
    assert!(
        !town
            .view_for_size(Size::Small)
            .unwrap()
            .sealed(ground, Vec3::ZERO)
    );
    let body = id(1);
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let logged = Pose {
        frame,
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: ground,
            height: 0,
        },
    };
    let placed = Placed::from([(body, (logged, None))]);
    let added = town.surfaces_for(Size::Small).unwrap()[&ground]
        .place_built(body, frame, OUTSIDE, Quat::IDENTITY, small)
        .unwrap();
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    b.add_body_at_built(humanoid(), added, &placed, small)
        .expect("it starts");
    b.begin(0);
    assert_eq!(b.resumed, vec![], "it stands where it stood");
    let p = b.runner.controller.body(body).unwrap().pose.position;
    assert_eq!((p.x, p.z), (0, 0), "inside the pen still");
}

fn restart_under(town: Town, ground: Id, bench: Id) {
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let (in_bench, in_table) = (Vec3::ZERO, Vec3::new(3_000_000, 0, 0));
    assert!(!on(&town, ground, in_bench), "the bench's middle is cut");
    assert!(!on(&town, ground, in_table), "under the table is cut");
    let own = worldd::places::footprint(&town.tree, bench, ground);
    let clear = Vec3::new(0, 0, 3_000_000);
    let first = |b| town.surfaces[&ground].place(b, frame, clear, Quat::IDENTITY);
    let (a, c) = (id(1), id(2));
    let (a0, c0) = (first(a).unwrap(), first(c).unwrap());
    let logged = |p| {
        (
            Pose {
                frame,
                position: p,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: ground,
                    height: 0,
                },
            },
            None,
        )
    };
    let placed = Placed::from([(a, logged(in_bench)), (c, logged(in_table))]);
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    // The bench's seats, as `worldd serve` registers them: the seat's point and its stand point 455 mm in front.
    for (slot, x) in [(1, -350_000), (2, 350_000)] {
        b.add_place(PlaceAt {
            thing: bench,
            place: Place {
                slot,
                height: 465_000,
                stand: [0, 455_000],
            },
            point: Vec3::new(x, 465_000, 0),
            facing: Quat::IDENTITY,
            floor: ground,
            more: Vec::new(),
            turns: Vec::new(),
        })
        .expect("its seat");
    }
    b.slots.footprint(bench, own);
    b.add_body_at(humanoid(), a0, &placed)
        .expect("the bench's body starts");
    b.add_body_at(humanoid(), c0, &placed)
        .expect("the table's body starts");
    b.begin(0);
    println!("resumed: {:?}", b.resumed);
    let mut now = 0;
    while b.runner.controller.carried(a) || b.runner.controller.carried(c) {
        now += TICK;
        assert!(now < 10 * S, "landed within 10 s");
        b.step(now);
    }
    let said = restarted(&mut b);
    println!("restarted: {said:?}");
    let how = |who| said.iter().find(|s| s.0 == who).map(|s| s.1.clone());
    assert_eq!(
        how(a).as_deref(),
        Some("climb-out"),
        "out over the bench's own boxes"
    );
    assert_eq!(
        how(c).as_deref(),
        Some("resume-overlap"),
        "left under the table, named"
    );
    let under = b.runner.controller.body(c).unwrap().pose.position;
    assert_eq!(
        (under.x, under.z),
        (in_table.x, in_table.z),
        "never moved there"
    );
    for (n, body) in [(1, a), (2, c)] {
        let p = b.runner.controller.body(body).unwrap().pose.position;
        assert!(
            body == c || on_after(&b, ground, p),
            "body {n} stands where it may: {p:?}"
        );
        let (r, moved) = walk_east(&mut b, ground, body, id(100 + n), &mut now);
        println!("body {n}: from {p:?}: {r:?}");
        r.expect("the walk is done");
        assert!(moved, "body {n} moved");
    }
}

/// The pen of [`PEN_GAP`] with a box in the gap of its east wall (a thing with no seat, 1.2 to 1.8 m east, 0.5 m either
/// side of its middle, 1 m high), closing the gap: a body inside the box is nearer the pen's sealed inside than the
/// main ground outside, and leaves the box east through the gap, crossing no wall.
const PEN_AND_BOX: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [{"ref": "core-fence@1", "hash": "ad", "name": "core:fence", "form": "point"},
            {"ref": "core-box@1", "hash": "ae", "name": "core:box", "form": "point"}],
  "things": [
    {"id": "e_pen", "def": "core-fence@1", "ref": "core-fence@1", "parent": null,
     "pose": [0, 0, 0, 0], "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "pen",
     "solids": [[0, -1500, 1600, 100, 0, 0, 1500, 0, 0], [0, 1500, 1600, 100, 0, 0, 1500, 0, 0],
                [-1500, 0, 100, 1600, 0, 0, 1500, 0, 0],
                [1500, 955, 100, 645, 0, 0, 1500, 0, 0], [1500, -955, 100, 645, 0, 0, 1500, 0, 0]]},
    {"id": "e_box", "def": "core-box@1", "ref": "core-box@1", "parent": null,
     "pose": [1500, 0, 0, 0], "world": [1500, 0, 0, 0], "scale_ppm": 1000000, "name": "box",
     "solids": [[0, 0, 300, 500, 0, 0, 1000, 0, 0]]}
  ],
  "doors": [],
  "places": [{"id": "square.area", "of": "area", "kind": "square", "name": "the square",
              "polygon": [[-10000, -10000], [10000, -10000], [10000, 10000], [-10000, 10000]]}],
  "bake": {"things": 2},
  "byRef": {"core-fence@1": 1, "core-box@1": 1}
}"#;

/// The box of [`PEN_AND_BOX`] alone on the open ground, its middle at the origin (0.6 m either side east and west,
/// 0.5 m north and south).
const BOX: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [{"ref": "core-box@1", "hash": "ae", "name": "core:box", "form": "point"}],
  "things": [
    {"id": "e_box", "def": "core-box@1", "ref": "core-box@1", "parent": null,
     "pose": [0, 0, 0, 0], "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "box",
     "solids": [[0, 0, 600, 500, 0, 0, 1000, 0, 0]]}
  ],
  "doors": [],
  "places": [{"id": "square.area", "of": "area", "kind": "square", "name": "the square",
              "polygon": [[-10000, -10000], [10000, -10000], [10000, 10000], [-10000, 10000]]}],
  "bake": {"things": 1},
  "byRef": {"core-box@1": 1}
}"#;

/// The walk-outs the world has said since the restart (`souls:walk-out`, the ladder's last rung): (body, the point it
/// walks out to).
fn walk_outs(b: &Bodies) -> Vec<(Id, Vec3)> {
    let n = |v: &Value| match v {
        Value::Uint(n) => i64::try_from(*n).unwrap(),
        Value::Nint(n) => -i64::try_from(*n).unwrap() - 1,
        _ => panic!("a coordinate: {v:?}"),
    };
    b.wind_log
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == "souls:walk-out")
        .map(|ev| {
            let Value::Array(a) = &ev.fields[&5] else {
                panic!("a point: {:?}", ev.fields[&5])
            };
            (
                replica::effects::read_id(&ev.fields[&1]).unwrap(),
                Vec3::new(n(&a[0]), n(&a[1]), n(&a[2])),
            )
        })
        .collect()
}

/// Asks each `(body, order, point)` to walk on `ground` in one tick, and steps until every walk ends: their answers.
fn walk_all(
    b: &mut Bodies,
    ground: Id,
    walks: &[(Id, Id, Vec3)],
    now: &mut i64,
) -> BTreeMap<Id, Result<(), String>> {
    let asks = walks
        .iter()
        .map(|&(body, order, point)| {
            (
                order,
                Asked {
                    body,
                    actor: Actor::Soul(body),
                    ask: Ask::Walk {
                        node: ground,
                        point: Some(point),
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
    let mut out = BTreeMap::new();
    let until = *now + 30 * S;
    while out.len() < walks.len() {
        assert!(*now < until, "every walk answered in 30 s: {out:?}");
        *now += TICK;
        for (order, r) in b.step(*now) {
            out.insert(order, r);
        }
    }
    out
}

/// A body logged at `at` on `ground` of `town`, started (first added at `first`) and resumed by a restart.
fn resumed_at(town: Town, ground: Id, bodies: &[Id], at: Vec3, first: Vec3) -> Bodies {
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let logged = Pose {
        frame,
        position: at,
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: ground,
            height: 0,
        },
    };
    let placed: Placed = bodies.iter().map(|&n| (n, (logged, None))).collect();
    let added: Vec<_> = bodies
        .iter()
        .map(|&n| {
            town.surfaces[&ground]
                .place(n, frame, first, Quat::IDENTITY)
                .unwrap()
        })
        .collect();
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    for a in added {
        b.add_body_at(humanoid(), a, &placed).expect("it starts");
    }
    b.begin(0);
    b
}

/// #7145: a body a restart found inside a thing's boxes (`resume-overlap`, #7129) walks out when its own walk runs,
/// never into ground sealed off from the main ground. Inside the box in the gap of the pen's east wall the nearest
/// point it may stand on is in the pen, which no walk from the world's entry reaches; it walks out east instead,
/// through the gap (crossing no wall), onto the main ground, and its walk to the entry is done.
#[test]
fn a_walk_out_after_a_restart_never_ends_in_a_sealed_pocket() {
    let (mut town, nodes) = town_of(PEN_AND_BOX);
    let ground = nodes["ground"];
    town.set_entry(OUTSIDE);
    let inside_box = Vec3::new(1_300_000, 0, 0);
    assert!(!on(&town, ground, inside_box), "inside the box is cut");
    let (_, nearest) =
        sim::ground::exits::nearest(town.surfaces[&ground].pieces(), inside_box).unwrap();
    assert!(
        nearest.x < 1_400_000
            && sim::mover::Floors::sealed(&town, ground, nearest, Build::STANDARD),
        "the nearest point it may stand on is in the pen: {nearest:?}"
    );
    let body = id(1);
    let mut b = resumed_at(town, ground, &[body], inside_box, OUTSIDE);
    assert_eq!(b.resumed, vec![(body, "resume-overlap")]);
    let mut now = 0;
    let done = walk_all(&mut b, ground, &[(body, id(100), OUTSIDE)], &mut now);
    let outs = walk_outs(&b);
    println!("walk-outs {outs:?}; walks {done:?}");
    assert_eq!(outs.len(), 1, "it walked out once: {outs:?}");
    let to = outs[0].1;
    assert!(
        !sim::mover::Floors::sealed(&b.town, ground, to, Build::STANDARD) && to.x > 1_800_000,
        "out onto the main ground, east of the pen: {to:?}"
    );
    assert!(
        to.z.abs() < 310_000,
        "straight out through the gap, across no wall: {to:?}"
    );
    done[&id(100)]
        .clone()
        .expect("its walk to the entry is done");
    let p = b.runner.controller.body(body).unwrap().pose.position;
    assert!(on_after(&b, ground, p), "it stands where it may: {p:?}");
}

/// #7145: two bodies a restart found at one point inside a thing's boxes, whose walks start in one tick, never walk out
/// to one point: the second takes the nearest point at least the pair's least distance (`Size::apart_mm`) from where
/// the first is going, and both walks are done.
#[test]
fn two_walk_outs_in_one_tick_never_end_at_one_point() {
    let (mut town, nodes) = town_of(BOX);
    let ground = nodes["ground"];
    town.set_entry(Vec3::new(5_000_000, 0, 0));
    let inside = Vec3::new(300_000, 0, 0);
    assert!(!on(&town, ground, inside), "inside the box is cut");
    let (a, c) = (id(1), id(2));
    let mut b = resumed_at(town, ground, &[a, c], inside, Vec3::new(0, 0, 4_000_000));
    assert_eq!(
        b.resumed,
        vec![(a, "resume-overlap"), (c, "resume-overlap")]
    );
    let mut now = 0;
    let done = walk_all(
        &mut b,
        ground,
        &[
            (a, id(101), Vec3::new(3_000_000, 0, -1_500_000)),
            (c, id(102), Vec3::new(3_000_000, 0, 1_500_000)),
        ],
        &mut now,
    );
    let outs = walk_outs(&b);
    println!("walk-outs {outs:?}; walks {done:?}");
    let to = |who| {
        outs.iter()
            .find(|o| o.0 == who)
            .map(|o| o.1)
            .unwrap_or_else(|| panic!("{who:?} walked out: {outs:?}"))
    };
    let (ta, tc) = (to(a), to(c));
    let apart = Size::Standard.apart_mm(Size::Standard) * 1000;
    let d = ((i128::from(ta.x - tc.x).pow(2) + i128::from(ta.z - tc.z).pow(2)).isqrt()) as i64;
    assert!(
        d >= apart,
        "{d} µm apart, at least {apart}: {ta:?} and {tc:?}"
    );
    for (order, r) in done {
        r.unwrap_or_else(|e| panic!("walk {order:?}: {e}"));
    }
    for body in [a, c] {
        let p = b.runner.controller.body(body).unwrap().pose.position;
        assert!(on_after(&b, ground, p), "it stands where it may: {p:?}");
    }
}

/// #7145 review: a body already walked out and standing still counts as taken. The first body a restart found inside
/// the box walks out and its walk ends where it walked out to; the second, whose walk starts after, walks out at least
/// the pair's least distance from where the first stands, and its walk is done.
#[test]
fn a_walk_out_never_ends_on_a_body_that_walked_out_before() {
    let (mut town, nodes) = town_of(BOX);
    let ground = nodes["ground"];
    town.set_entry(Vec3::new(5_000_000, 0, 0));
    let inside = Vec3::new(300_000, 0, 0);
    let (a, c) = (id(1), id(2));
    let mut b = resumed_at(town, ground, &[a, c], inside, Vec3::new(0, 0, 4_000_000));
    assert_eq!(
        b.resumed,
        vec![(a, "resume-overlap"), (c, "resume-overlap")]
    );
    let mut now = 0;
    // The first walks to the nearest point out of the box (where its walk-out goes) and stays there.
    let (_, out) = sim::ground::exits::nearest(b.town.surfaces[&ground].pieces(), inside).unwrap();
    let done = walk_all(&mut b, ground, &[(a, id(101), out)], &mut now);
    done[&id(101)].clone().expect("the first walk is done");
    let pa = b.runner.controller.body(a).unwrap().pose.position;
    assert!(
        on_after(&b, ground, pa),
        "the first stands where it may: {pa:?}"
    );
    let done = walk_all(
        &mut b,
        ground,
        &[(c, id(102), Vec3::new(3_000_000, 0, 1_500_000))],
        &mut now,
    );
    let outs = walk_outs(&b);
    println!("first at {pa:?}; walk-outs {outs:?}; walks {done:?}");
    let tc = outs
        .iter()
        .find(|o| o.0 == c)
        .map(|o| o.1)
        .unwrap_or_else(|| panic!("the second walked out: {outs:?}"));
    let apart = Size::Standard.apart_mm(Size::Standard) * 1000;
    let d = ((i128::from(pa.x - tc.x).pow(2) + i128::from(pa.z - tc.z).pow(2)).isqrt()) as i64;
    assert!(
        d >= apart,
        "{d} µm from the first, at least {apart}: {tc:?}"
    );
    done[&id(102)].clone().expect("the second walk is done");
}

/// #8470: a restart whose log has a body standing in a place it cannot rise from (an older build's hand-in, which none
/// admits now, #8451: a lectern on a platform over a hole in the ground, its place's height saying 100 mm where it
/// stands 450 mm up, its ground cut down since, so no climb out lands within a step of it, and no ground within a
/// rise's bound of its stand point) is never handed back there to be held for good. Handed back, it is let out at once
/// along the straight way out over the platform's own box to the ground's nearest point, within a climb out's bound
/// (`resume-let-out`), carried there, its place let go, and its next walk is done. The same place with no box of its
/// own has no straight way out: it stays held there, named `resume-boxed-in`, its entry carrying the refusal
/// (`place-no-way-out`) in words.
#[test]
fn i8470_a_restart_lets_a_body_out_of_a_place_it_cannot_rise_from_and_it_walks() {
    let town_again = town;
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    // A hole with no ground within 1 m of its middle, on a grid of 0.2 m, and ground within 2.8 m of it.
    let clear = |p: Vec3| {
        (-5..=5).all(|i: i64| {
            (-5..=5).all(|j: i64| {
                i * i + j * j > 25
                    || !on(
                        &town,
                        ground,
                        Vec3::new(p.x + i * 200_000, 0, p.z + j * 200_000),
                    )
            })
        })
    };
    let pieces = town.surfaces[&ground].pieces();
    let (off, near) = (0..200)
        .flat_map(|i| (0..200).map(move |j| Vec3::new(-40_000_000 + i * 400_000, 0, j * 400_000)))
        .filter(|&p| clear(p))
        .find_map(|p| {
            let (_, q) = sim::ground::exits::nearest(pieces, p)?;
            let (dx, dz) = (q.x - p.x, q.z - p.z);
            (dx * dx + dz * dz < 2_800_000i64 * 2_800_000 && q.y.abs() < 50_000).then_some((p, q))
        })
        .expect("a hole 2 m across with ground within 2.8 m");
    let start = (0..400)
        .flat_map(|i| (0..400).map(move |j| Vec3::new(-40_000_000 + i * 200_000, 0, j * 200_000)))
        .find(|&p| on(&town, ground, p))
        .expect("ground");
    println!("#8470 the lectern over the hole at {off:?}, the ground's nearest point {near:?}");
    for own in [true, false] {
        let (town, _) = town_again();
        let body = id(1);
        let thing = id(50);
        // Facing the ground's nearest point, so the platform runs out to it.
        let (dx, dz) = ((near.x - off.x) as f64, (near.z - off.z) as f64);
        let len = (dx * dx + dz * dz).sqrt();
        let (ux, uz) = (dx / len, dz / len);
        let placed = Placed::from([(
            body,
            (
                Pose {
                    frame: Frame {
                        node: thing,
                        slot: Some(1),
                    },
                    position: Vec3::ZERO,
                    orientation: Quat::IDENTITY,
                    support: Support::Slot,
                },
                Some(sim::controller::Stance::Stand),
            ),
        )]);
        let first = town.surfaces[&ground]
            .place(body, frame, start, Quat::IDENTITY)
            .unwrap();
        let mut b = Bodies::new(town, TICK).expect("the bodies");
        b.add_body_at(humanoid(), first, &placed)
            .expect("it starts");
        b.add_place(PlaceAt {
            thing,
            place: Place {
                slot: 1,
                height: 100_000,
                stand: [0, 300_000],
            },
            point: Vec3::new(off.x, 450_000, off.z),
            facing: Quat::IDENTITY,
            floor: ground,
            more: Vec::new(),
            turns: Vec::new(),
        })
        .expect("its place");
        if own {
            // The platform: 0.5 m wide, from 0.25 m behind the lectern to 0.1 m short of the ground.
            let at = |t: f64, s: f64| {
                [
                    off.x + (ux * t - uz * s) as i64,
                    off.z + (uz * t + ux * s) as i64,
                ]
            };
            let (t0, t1) = (-250_000.0, len - 100_000.0);
            b.slots.footprint(
                thing,
                vec![[
                    at(t0, -250_000.0),
                    at(t1, -250_000.0),
                    at(t1, 250_000.0),
                    at(t0, 250_000.0),
                ]],
            );
        }
        let refused = b.seat_placed(&placed, &Default::default(), 0);
        assert!(
            refused.is_empty(),
            "handed back into its place: {refused:?}"
        );
        b.begin(0);
        let mut now = TICK;
        b.step(now);
        let why: Vec<Value> = b
            .wind_log
            .iter()
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| ev.name.as_str() == "souls:restarted")
            .filter_map(|ev| ev.fields.get(&7).cloned())
            .collect();
        let named = restarted(&mut b);
        println!("#8470 own box {own}: {named:?} {why:?}");
        assert_eq!(named.len(), 1, "one entry, with the first tick: {named:?}");
        if !own {
            let [Value::Bytes(w)] = why.as_slice() else {
                panic!("the refusal in words: {why:?}")
            };
            assert!(
                String::from_utf8_lossy(w).starts_with("place-no-way-out: "),
                "{why:?}"
            );
            assert_eq!(b.resumed, vec![(body, "resume-boxed-in")]);
            assert_eq!(b.slots.held_by(body), Some(thing), "held there");
            assert!(!b.runner.controller.carried(body), "never moved");
            continue;
        }
        assert!(why.is_empty(), "no words for a body let out: {why:?}");
        assert_eq!(b.resumed, vec![(body, "resume-let-out")]);
        assert_eq!(b.slots.held_by(body), None, "its place let go");
        let mut last = b.runner.controller.body(body).unwrap().pose.position;
        while b.runner.controller.carried(body) {
            now += TICK;
            assert!(now < 20 * S, "landed within 20 s");
            b.step(now);
            let p = b.runner.controller.body(body).unwrap().pose.position;
            let (dx, dz) = (i128::from(p.x - last.x), i128::from(p.z - last.z));
            assert!(
                dx * dx + dz * dz <= 100_000i128 * 100_000,
                "a walk's pace: {last:?} to {p:?}"
            );
            last = p;
        }
        let p = b.runner.controller.body(body).unwrap().pose;
        assert!(
            matches!(p.support, Support::Surface { .. }),
            "standing: {p:?}"
        );
        assert!(on_after(&b, ground, p.position), "on the ground: {p:?}");
        let (r, moved) = walk_east(&mut b, ground, body, id(101), &mut now);
        assert_eq!(r, Ok(()), "its next walk is done");
        assert!(moved, "and moves it");
    }
}
