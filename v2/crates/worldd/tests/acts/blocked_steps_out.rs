//! #7637: a form's walk the world ends `walk.blocked` (C21's stall watch, in `Acts::tick`) inside another body's room
//! steps back out of it. Here the second Soul stands on the sofa's first seat's stand point by an order of its own to
//! stay (so the stalled walk's make-way does not move it), and the first Soul asks to sit in that seat. Its walk stops
//! in passing room of the standing Soul, stalls and is ended `walk.blocked`; it then steps back out of the standing
//! Soul's room, at walking speed, written once as a step aside on it. On main it stayed in passing room, with no step.
use super::*;

/// The sofa's first seat's stand point (`front_1`), where the second Soul stands.
fn front_1() -> Vec3 {
    Vec3::new(sofa_at().x - 500_000, 0, sofa_at().z + 740_000)
}

/// The two Souls: the first 3 m south of the stand point, the second on it, staying by its own order.
fn standing_on_the_stand_point() -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    let mut b = bodies_on(
        town,
        ground,
        [
            (ground, Vec3::new(front_1().x, 0, front_1().z + 3_000_000)),
            (ground, front_1()),
        ],
    )?;
    b.runner.staying.insert(w2());
    Ok(b)
}

#[test]
fn i7637_a_form_walk_ended_blocked_inside_anothers_room_steps_back_out_once() {
    let apart = replica::kinds::sizes::Size::Standard
        .apart_mm(replica::kinds::sizes::Size::Standard)
        * 1000;
    let run = lockstep_with(standing_on_the_stand_point);
    let (tx, rx) = std::sync::mpsc::channel();
    let bytes = intent_bytes(w1(), 1, "test:sit_first", Some(sofa()), BTreeMap::new());
    run.world
        .events
        .send(answers::Event::ArrivalAt {
            tick: 1,
            bytes,
            reply: tx,
        })
        .unwrap();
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
        "the walk to the taken stand point ends blocked"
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
