//! #7637: a form's walk the world ends `walk.blocked` (C21's stall watch, in `Acts::tick`) inside another body's room
//! steps back out of it. Here the first Soul asks to sit in the sofa 5 m west of it, but Souls staying by their own
//! orders stand round it 0.6 m off on every side but the east, and the second Soul, staying too, stands 0.4 m west of
//! it: inside its room, in its way. Nobody on its line may be stepped aside, so its walk stalls and is ended
//! `walk.blocked`; it then steps back out of the second Soul's room, east, at walking speed, written once as a step
//! aside on it. On main it stayed where it stood, inside that room.
use super::*;

/// The first Soul's start, and the second Soul's place 0.4 m west of it.
fn start() -> Vec3 {
    at1()
}
fn second() -> Vec3 {
    Vec3::new(start().x - 400_000, 0, start().z)
}

/// The two Souls, and four more 0.6 m round the first, north, north-west, south-west and south: all staying by their
/// own orders, as the second is.
fn hemmed_in() -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let mut round = Vec::new();
    for (k, (dx, dz)) in [
        (0, 600_000),
        (-424_264, 424_264),
        (-424_264, -424_264),
        (0, -600_000),
    ]
    .into_iter()
    .enumerate()
    {
        let who = id(60 + k as u64);
        let at = Vec3::new(start().x + dx, 0, start().z + dz);
        round.push((
            who,
            town.surfaces[&ground].place(who, frame, at, Quat::IDENTITY)?,
        ));
    }
    let mut b = bodies_on(town, ground, [(ground, start()), (ground, second())])?;
    for (who, placed) in round {
        b.add_body(humanoid(), placed)?;
        b.runner.staying.insert(who);
    }
    b.runner.staying.insert(w2());
    Ok(b)
}

#[test]
fn i7637_a_form_walk_ended_blocked_inside_anothers_room_steps_back_out_once() {
    let apart = replica::kinds::sizes::Size::Standard
        .apart_mm(replica::kinds::sizes::Size::Standard)
        * 1000;
    let run = lockstep_with(hemmed_in);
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
    let frames: Vec<_> = rx.try_iter().collect();
    println!(
        "#7637 frames: {:?}",
        frames.iter().map(|f| answers::progress_of(f)).collect::<Vec<_>>()
    );
    let ends: Vec<_> = frames
        .into_iter()
        .filter(|f| answers::progress_of(f).is_none())
        .collect();
    {
        let log = run.store.0.lock().unwrap().bytes.clone();
        let mut k = 0;
        for rec in recover(&log).unwrap().records {
            if sim::recorder::is_input(&rec) {
                continue;
            }
            let p = Part::read(&rec).unwrap();
            for e in &p.effects {
                for v in e.events.iter().flatten() {
                    println!("#7637 event {} {} on {:?}", e.envelope.at, v.name.as_str(), e.envelope.node == w1());
                }
            }
            if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
                k += 1;
                if k % 20 == 0 {
                    for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                        if body == w1() {
                            println!("#7637 w1 {k} {:?} {:?}", pose.position, pose.support);
                        }
                    }
                }
            }
        }
    }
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
                if matches!(pose.support, Support::Slot) {
                    continue;
                }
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
    assert!(gap(b, second()) < 50_000, "the second Soul stayed");
    let d = gap(a, b);
    println!(
        "#7637 sit {sat:?}; the two {d} um apart; step asides at {asides:?}; most a row {most} um"
    );
    assert_eq!(
        sat,
        Err(worldd::acts::BLOCKED.to_owned()),
        "the walk, hemmed in, ends blocked"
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
