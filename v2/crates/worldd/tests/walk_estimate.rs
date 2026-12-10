//! #6621: a walk's progress answer says how long the walk is expected to take (its route at its gait, with none of
//! the deadline's margin), beside its deadline. On the kit's world (`worldd gateway-link --testworld`: N2's test world,
//! its Soul and three chairs, `worldd::testbodies`), three walks of different lengths each end within 20% of the time
//! the world expected, by the world's own clock (the log's entries), while their deadlines are far longer.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::sync::mpsc::channel;
use std::time::Duration;

use replica::bodies::{Class, Family, Resource};
use replica::effects::{Actor, Cause, Part, read_id};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Intent, Target};
use replica::pose::{Frame, Quat, Vec3};
use sim::log::{Mem, recover};
use worldd::answers::{self, ACT_DEADLINE, Config, MOVE_ENDED};
use worldd::checkers::toggles;
use worldd::testbodies;

const LINEAGE: Scope = Scope([0x62; 16]);

fn send(stream: &mut UnixStream, sequence: u64, target: Id) {
    let i = Intent {
        actor: Actor::Soul(testbodies::body()),
        verb: Name::new("eden:walk").unwrap(),
        target: Some(Target::Node(target)),
        parameters: BTreeMap::new(),
        sequence,
        basis: Version {
            lineage: LINEAGE,
            zone: Id::new(LINEAGE, 0).unwrap(),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry: answers::now() + 120_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&i.to_value()).unwrap();
    stream
        .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    stream.write_all(&bytes).unwrap();
}

/// The next answer frame's fields.
fn next(stream: &mut UnixStream) -> BTreeMap<u64, Value> {
    let mut len = [0u8; 4];
    stream.read_exact(&mut len).expect("an answer");
    let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
    stream.read_exact(&mut frame).unwrap();
    let Value::Map(m) = decode(&frame).unwrap().value else {
        panic!("a frame")
    };
    let Some(Value::Map(a)) = m.get(&2) else {
        panic!("an answer")
    };
    a.clone()
}

#[test]
fn a_walks_expected_time_is_within_a_fifth_of_the_walk_and_its_deadline_is_longer() {
    let store = Mem::with(Vec::new());
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.tick = Duration::from_millis(50);
    cfg.bodies = Some(Box::new(|_: &worldd::bodies::Placed| testbodies::bodies()));
    let world = answers::start(
        toggles::World::build(0, 0, 0).replica,
        toggles::rules(),
        store.clone(),
        cfg,
    )
    .expect("the world starts");
    let path = std::env::temp_dir().join(format!("walk-estimate-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    let door = world.door();
    let (ready, accepted) = channel();
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        ready.send(()).unwrap();
        answers::serve(door, stream);
    });
    let mut stream = UnixStream::connect(&path).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(90)))
        .unwrap();
    accepted.recv().unwrap();

    // From the start west of the square: to the chair in the square, back to the chair at its west edge, then to the
    // west chair. Each walk's progress answer: µs left until its deadline (5) and µs expected (6).
    let chairs: BTreeMap<&str, Id> = testbodies::chairs()
        .into_iter()
        .map(|c| (c.0, c.1))
        .collect();
    let ways = [
        "the chair in the square",
        "the chair at the square's west edge",
        "the west chair",
    ];
    let mut told = BTreeMap::new();
    for (k, way) in ways.iter().enumerate() {
        send(&mut stream, k as u64 + 1, chairs[way]);
        let progress = next(&mut stream);
        assert_eq!(
            progress.get(&3),
            Some(&Value::Uint(3)),
            "{way}: accepted first"
        );
        let (Some(Value::Uint(left)), Some(Value::Uint(expected))) = (
            progress.get(&answers::LEFT),
            progress.get(&answers::EXPECTED),
        ) else {
            panic!(
                "{way}: a walk's progress answer has its deadline and its expected time: {progress:?}"
            )
        };
        let id = read_id(&progress[&4]).unwrap();
        let end = next(&mut stream);
        assert_eq!(end.get(&3), Some(&Value::Uint(1)), "{way}: done: {end:?}");
        told.insert(id, (*way, *left, *expected));
    }
    world.stop();
    let _ = std::fs::remove_file(&path);

    // The walk's own time, by the world's clock: from its deadline's entry (written as its route is planned, when
    // the progress answer goes) to its move's end.
    let bytes = store.0.lock().unwrap().bytes.clone();
    let (mut planned, mut ended) = (BTreeMap::new(), BTreeMap::new());
    for r in recover(&bytes).unwrap().records {
        if sim::recorder::is_input(&r) {
            continue;
        }
        for e in Part::read(&r).unwrap().effects {
            let Cause::Intent(id) = e.envelope.cause else {
                continue;
            };
            for ev in e.events.unwrap_or_default() {
                match ev.name.as_str() {
                    ACT_DEADLINE => {
                        planned.insert(id, e.envelope.at);
                    }
                    MOVE_ENDED => {
                        ended.insert(id, e.envelope.at);
                    }
                    _ => {}
                }
            }
        }
    }
    let mut lengths = Vec::new();
    for (id, (way, left, expected)) in &told {
        let walked = u64::try_from(ended[id] - planned[id]).unwrap();
        println!(
            "{way}: walked {:.1} s, expected {:.1} s, deadline {:.1} s",
            walked as f64 / 1e6,
            *expected as f64 / 1e6,
            *left as f64 / 1e6
        );
        assert!(
            expected.abs_diff(walked) * 5 <= walked,
            "{way}: expected {expected} µs is within a fifth of the {walked} µs walked"
        );
        assert!(left > expected, "{way}: the deadline keeps its margin");
        lengths.push(walked);
    }
    lengths.sort_unstable();
    lengths.dedup_by(|a, b| a.abs_diff(*b) * 10 < *b);
    assert_eq!(
        lengths.len(),
        3,
        "three walks of different lengths: {lengths:?}"
    );
}

/// The expected time (a walk's progress answer, field 6) of a walk from the kit's start to the west chair, µs, with
/// a body standing still at each of `still` (µm on the ground).
fn expected_to_the_west_chair(still: &[Vec3]) -> u64 {
    let (still, n) = (still.to_vec(), still.len());
    let store = Mem::with(Vec::new());
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.tick = Duration::from_millis(50);
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        let mut b = testbodies::bodies()?;
        let (_, ground) = testbodies::town()?;
        let leg = |n: &str| Resource {
            name: Name::new(n).unwrap(),
            class: Class::Locomotion,
            slot: None,
        };
        for (k, p) in still.iter().enumerate() {
            let id = Id::new(Scope([7; 16]), 9_100 + k as u64).unwrap();
            let at = b.town.surfaces[&ground].place(
                id,
                Frame {
                    node: ground,
                    slot: None,
                },
                *p,
                Quat::IDENTITY,
            )?;
            let family = Family {
                name: Name::new("souls:humanoid").unwrap(),
                resources: vec![leg("souls:leg-left"), leg("souls:leg-right")],
            };
            b.add_body(family, at)?;
        }
        Ok(b)
    }));
    let world = answers::start(
        toggles::World::build(0, 0, 0).replica,
        toggles::rules(),
        store,
        cfg,
    )
    .expect("the world starts");
    let path = std::env::temp_dir().join(format!(
        "walk-estimate-still-{}-{}.sock",
        std::process::id(),
        n
    ));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    let door = world.door();
    let (ready, accepted) = channel();
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        ready.send(()).unwrap();
        answers::serve(door, stream);
    });
    let mut stream = UnixStream::connect(&path).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(90)))
        .unwrap();
    accepted.recv().unwrap();
    let chair = testbodies::chairs()
        .into_iter()
        .find(|c| c.0 == "the west chair")
        .unwrap()
        .1;
    send(&mut stream, 1, chair);
    let progress = next(&mut stream);
    world.stop();
    let _ = std::fs::remove_file(&path);
    assert_eq!(
        progress.get(&3),
        Some(&Value::Uint(3)),
        "accepted: {progress:?}"
    );
    match progress.get(&answers::EXPECTED) {
        Some(Value::Uint(e)) => *e,
        _ => panic!("a walk's progress answer has its expected time: {progress:?}"),
    }
}

/// #7352: bodies standing still on a walk's way at its grant make the time it is told (field 6, through the walk's
/// own step at its grant) longer than the same walk alone; bodies standing clear of the way change nothing.
#[test]
fn a_walk_past_bodies_standing_on_its_way_is_told_a_longer_time_than_alone() {
    let on = |x: i64| Vec3::new(x, 0, 30_000_000 + (x + 40_000_000) * 300 / 4_000);
    let alone = expected_to_the_west_chair(&[]);
    let clear = expected_to_the_west_chair(&[Vec3::new(-38_000_000, 0, 33_000_000)]);
    let past = expected_to_the_west_chair(&[on(-39_000_000), on(-38_000_000), on(-37_000_000)]);
    println!("alone {alone} µs, one clear of the way {clear} µs, three on it {past} µs");
    assert_eq!(clear, alone, "a body clear of the way changes nothing");
    assert!(
        past > alone,
        "three bodies standing on the way: told {past} µs, alone {alone} µs"
    );
}
