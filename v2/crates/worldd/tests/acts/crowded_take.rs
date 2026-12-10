//! #7497: a take's approach held off by a crowd at rest round its thing. A Soul's `pick_up` of a cup from the crowded
//! side of a long table stayed `running` for over a minute, with no progress and no word. Here a can lies 2.2 m south
//! of the first walker, ringed 1.75 m round by 19 bodies standing still (none of them walking), too close together for
//! a body to pass between them, so held outside the ring it is out of the can's reach. The first walker asks to take the can: its approach walks to the can's place and is
//! held outside the ring by the bodies nearer it. Its run must end, done or by name, within a bounded time.
use super::*;

/// How far out the ring stands round the can, µm: a body held outside it is beyond a hand's reach of the can (its
/// half size and 1.5 m).
const OUT: i64 = 1_750_000;
/// The bodies in the ring: 0.58 m apart, too close for a walker to pass between two (two bodies' room each side).
const RING: u64 = 19;

/// The ring round the can, the second walker first, standing still.
fn ring() -> Vec<(Id, Vec3)> {
    let can = south(2_200_000);
    (0..RING)
        .map(|k| {
            let a = std::f64::consts::TAU * k as f64 / RING as f64;
            let (dx, dz) = ((a.sin() * OUT as f64) as i64, (a.cos() * OUT as f64) as i64);
            let who = if k == 0 { w2() } else { id(100 + k) };
            (who, Vec3::new(can.x + dx, 0, can.z + dz))
        })
        .collect()
}

/// The first walker where it stands, and the ring round the can.
fn crowded() -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let mut placed = vec![town.surfaces[&ground].place(w1(), frame, at1(), Quat::IDENTITY)?];
    for (who, at) in ring() {
        placed.push(town.surfaces[&ground].place(who, frame, at, Quat::IDENTITY)?);
    }
    let mut b = Bodies::new(town, 50_000)?;
    for p in placed {
        b.add_body(humanoid(), p)?;
    }
    Ok(b)
}

/// The most a take held off by a crowd may run, ticks of 50 ms: 10 s.
const BOUND: i64 = 200;

#[test]
fn i7497_a_take_held_off_by_a_crowd_round_its_thing_ends_within_a_bound() {
    let run = lockstep_with(crowded);
    let (tx, rx) = std::sync::mpsc::channel();
    let bytes = intent_bytes(w1(), 1, "test:take", Some(beyond_can()), BTreeMap::new());
    run.world
        .events
        .send(answers::Event::ArrivalAt {
            tick: 1,
            bytes,
            reply: tx,
        })
        .unwrap();
    // The world run on a second at a time until the take's final answer, for at most 70 s.
    let (mut ended, mut progress) = (None, 0);
    for tick in (20..=1400).step_by(20) {
        let (done, ran) = std::sync::mpsc::channel();
        run.world
            .events
            .send(answers::Event::RunTo { tick, done })
            .unwrap();
        ran.recv().unwrap();
        let frames: Vec<_> = rx.try_iter().collect();
        progress += frames
            .iter()
            .filter(|f| answers::progress_of(f).is_some())
            .count();
        if let Some(f) = frames.iter().find(|f| answers::progress_of(f).is_none()) {
            ended = Some((tick, answer_in(f).1));
            break;
        }
    }
    let r = run.replay();
    let (body, can) = (at(&r, w1()), at(&r, beyond_can()));
    let gap = (i128::from(body.x - can.x).pow(2) + i128::from(body.z - can.z).pow(2)).isqrt();
    println!(
        "#7497 the take ended {ended:?} after {progress} progress answers; the body {gap} um from the can; the can's parent {:?}",
        parent(&r, beyond_can())
    );
    run.stop();
    let (tick, answer) = ended.expect("the take ended within 70 s");
    assert!(
        tick <= BOUND,
        "the take ran {tick} ticks ({answer:?}), more than {BOUND}: a Soul held by a crowd is stuck"
    );
    match answer {
        Ok(_) => assert_eq!(parent(&r, beyond_can()).0, Some(w1()), "taken: in the hand"),
        Err(name) => assert!(!name.is_empty(), "ended by name"),
    }
}
