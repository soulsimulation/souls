//! #7253: in a crowd, a Soul given a free seat is refused `out-of-reach`. A form's sit walks to its seat first (and,
//! since #7261, ends short of it in a crowd only where the sit still reaches), but a bare sit on a thing whose entry
//! declares no walk-then-sit form of its own (a seat used by its own act: a piano's stool, a swing, a boat's thwart)
//! was the move alone, made where the body stood: from farther than its reach it was refused `out-of-reach`, however
//! free the seat. In a crowd the near seats are claimed first, so Souls were given those, and refused each time. Now
//! such a sit from afar walks to its place's stand point first, as a form's sit does, then sits: never moved there.
//! Here the counter's places have stand points and no form of their own; a second Soul stands on the way to them.
use super::*;

#[test]
fn i7253_a_bare_sit_from_afar_walks_to_its_place_then_sits() {
    let run = lockstep();
    let (walk, sit) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
    let arrive = |who, tick, verb: &str, target, parameters, reply| {
        let bytes = intent_bytes(who, 1, verb, target, parameters);
        run.world
            .events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
    };
    // The second Soul stands on the first Soul's line to the counter's north place's stand point (1.6 m north of the
    // counter's middle), 0.8 m short of it.
    let stand = Vec3::new(bar_at().x + 300_000, 0, bar_at().z + 2_350_000);
    arrive(w2(), 1, "test:walk", Some(ground()), point(stand), walk.0);
    arrive(w1(), 200, "test:sit", Some(bar()), BTreeMap::new(), sit.0);
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo { tick: 1400, done })
        .unwrap();
    ran.recv().unwrap();
    let final_of = |rx: &std::sync::mpsc::Receiver<Vec<u8>>| {
        let ends: Vec<_> = rx
            .try_iter()
            .filter(|f| answers::progress_of(f).is_none())
            .collect();
        assert_eq!(ends.len(), 1, "one final answer");
        answer_in(&ends[0]).1
    };
    let (walked, sat) = (final_of(&walk.1), final_of(&sit.1));
    // Every body row of the log: how far the first Soul ever moved in one tick on the ground (a walk's step, never a
    // jump), and the nearest the two came while both stood on the ground.
    let log = run.store.0.lock().unwrap().bytes.clone();
    let (mut a, mut b, mut nearest, mut most) = (None::<Vec3>, None::<Vec3>, i64::MAX, 0_i64);
    let apart = |p: Vec3, q: Vec3| {
        (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt() as i64
    };
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                let on_ground = !matches!(pose.support, Support::Slot);
                if body == w1() {
                    if let (Some(was), true) = (a, on_ground) {
                        most = most.max(apart(was, pose.position));
                    }
                    a = on_ground.then_some(pose.position);
                }
                if body == w2() {
                    b = on_ground.then_some(pose.position);
                }
            }
        }
        if let (Some(p), Some(q)) = (a, b) {
            nearest = nearest.min(apart(p, q));
        }
    }
    let seated = parent(&run.replay(), w1());
    println!(
        "#7253 walk {walked:?}; sit {sat:?} in {seated:?}; nearest {nearest} um; most a row {most} um"
    );
    run.stop();
    walked.expect("the second Soul walked to its place");
    sat.expect("the first Soul's sit from 5 m off: walked to the place, then sat");
    assert_eq!(seated.0, Some(bar()), "in the counter's place");
    assert!(
        nearest >= 2 * skills::route::ROOM - 20_000,
        "kept two bodies' room from the standing Soul: {nearest} um"
    );
    assert!(
        most < 500_000,
        "walked there, never moved there: {most} um in one row"
    );
}
