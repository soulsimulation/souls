//! #7686: a form's walk hemmed in, swinging about 0.35 m to and fro, is ended by C21's stall watch. The first Soul asks
//! to sit in the sofa 5 m west of it; Souls staying by their own orders stand round it 0.6 m off on every side but the
//! east, and the second Soul, staying too, stands 0.4 m west of it, in its way. Each swing gained more than the stall
//! watch's quarter metre on its corner and started its window again, though the body came no nearer its goal: on main
//! it swung for all 1,000 ticks (50 s) and the sit never answered. Progress is the best distance reached over the
//! window, so the walk ends `walk.blocked` within the watch's bound and the sit answers.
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
fn i7686_a_hemmed_in_walk_swinging_to_and_fro_is_ended_blocked_and_the_sit_answers() {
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
    let ends: Vec<_> = rx
        .try_iter()
        .filter(|f| answers::progress_of(f).is_none())
        .collect();
    // When the first Soul's form started and when its walk was ended blocked, world µs.
    let log = run.store.0.lock().unwrap().bytes.clone();
    let (mut started, mut blocked) = (None, Vec::new());
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        for e in &p.effects {
            for v in e.events.iter().flatten() {
                if e.envelope.node != w1() {
                    continue;
                }
                if v.name.as_str() == "souls:form-started" && started.is_none() {
                    started = Some(e.envelope.at);
                }
                if v.name.as_str() == worldd::acts::BLOCKED {
                    blocked.push(e.envelope.at);
                }
            }
        }
    }
    run.stop();
    println!(
        "#7686 started at {started:?}, blocked at {blocked:?}; answers {}",
        ends.len()
    );
    assert_eq!(ends.len(), 1, "the sit answers, once");
    let at = *blocked.first().expect("the walk ended walk.blocked by name");
    // The watch ends it a window after it last came nearer: within a few windows of the form's start, not the 50 s it
    // swung on main.
    let from = started.expect("the form started");
    let bound = 3 * sim::walk::stall::WINDOW;
    assert!(
        at - from <= bound,
        "ended {} µs after the form started, past the watch's bound {bound} µs",
        at - from
    );
}
