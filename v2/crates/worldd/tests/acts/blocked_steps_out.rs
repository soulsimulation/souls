//! #7637: a form's walk the world ends `walk.blocked` (C21's stall watch, in `Acts::tick`) inside another body's room
//! steps back out of it. Here the first Soul asks to sit in the sofa's first seat while the second Soul walks to that
//! seat's stand point from the west, as far off: the two meet there walking, each in the other's way, and neither is
//! stepped aside (the second is in a walk of its own). The first Soul's walk stalls and is ended `walk.blocked` in
//! passing room of the second; it then steps back out of the second Soul's room, at walking speed, written once as a
//! step aside on it. On main it stayed in passing room, with no step.
use super::*;

/// The sofa's first seat's stand point (`front_1`).
fn front_1() -> Vec3 {
    Vec3::new(sofa_at().x - 500_000, 0, sofa_at().z + 740_000)
}

/// The two Souls 3 m from the stand point: the first south of it, the second west.
fn either_side() -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    bodies_on(
        town,
        ground,
        [
            (ground, Vec3::new(front_1().x, 0, front_1().z + 3_000_000)),
            (ground, Vec3::new(front_1().x - 3_000_000, 0, front_1().z)),
        ],
    )
}

#[test]
fn i7637_a_form_walk_ended_blocked_inside_anothers_room_steps_back_out_once() {
    let apart = replica::kinds::sizes::Size::Standard
        .apart_mm(replica::kinds::sizes::Size::Standard)
        * 1000;
    let run = lockstep_with(either_side);
    let (tx, rx) = std::sync::mpsc::channel();
    let (walk, _walked) = std::sync::mpsc::channel();
    for (bytes, reply) in [
        (
            intent_bytes(w1(), 1, "test:sit_first", Some(sofa()), BTreeMap::new()),
            tx,
        ),
        (
            intent_bytes(w2(), 1, "test:walk", Some(ground()), point(front_1())),
            walk,
        ),
    ] {
        run.world
            .events
            .send(answers::Event::ArrivalAt {
                tick: 1,
                bytes,
                reply,
            })
            .unwrap();
    }
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo { tick: 1000, done })
        .unwrap();
    ran.recv().unwrap();
    let ends: Vec<_> = rx
        .try_iter()
        .filter(|f| answers::progress_of(f).is_none())
        .collect();
    assert_eq!(ends.len(), 1, "one final answer");
    let sat = answer_in(&ends[0]).1;
    // Every body row of the log (the most the first Soul moved in a tick, the two Souls' last places) and every step
    // aside written on the first Soul.
    let log = run.store.0.lock().unwrap().bytes.clone();
    let (mut a, mut b, mut most, mut asides) = (None::<Vec3>, None::<Vec3>, 0_i64, Vec::new());
    let gap = |p: Vec3, q: Vec3| {
        (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt() as i64
    };
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        for e in &p.effects {
            for v in e.events.iter().flatten() {
                if v.name.as_str() == "souls:step-aside" && e.envelope.node == w1() {
                    asides.push(e.envelope.at);
                }
            }
        }
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if body == w1() {
                    if let Some(was) = a {
                        most = most.max(gap(was, pose.position));
                    }
                    a = Some(pose.position);
                }
                if body == w2() {
                    b = Some(pose.position);
                }
            }
        }
    }
    run.stop();
    let (a, b) = (a.expect("the first Soul"), b.expect("the second Soul"));
    let d = gap(a, b);
    println!(
        "#7637 sit {sat:?}; the two {d} um apart; step asides at {asides:?}; most a row {most} um"
    );
    assert_eq!(
        sat,
        Err(worldd::acts::BLOCKED.to_owned()),
        "the walk, met by the other on its way, ends blocked"
    );
    assert!(
        gap(b, front_1()) < 50_000,
        "the second Soul stayed on the stand point"
    );
    assert_eq!(asides.len(), 1, "one step aside written on the first Soul");
    assert!(
        d >= apart,
        "it rests out of the other's room: {d} um, both radii {apart} um"
    );
    assert!(
        most <= sim::gaits::WALK.speed * 50_000 / 1_000_000 + 1_000,
        "moved {most} um in a tick: no faster than it walks"
    );
}
