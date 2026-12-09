//! #7261: a form's walk keeps apart from the bodies near it, as a body's own walk does. Its walker was given no bodies
//! near it (the forms' geometry answered `Near` with none), so a Soul walking to a seat walked straight through a Soul
//! standing on its way. Here the second Soul walks to a place on the first's line to the sofa's nearer seat and stands
//! there; the first then asks to sit. Its walk goes round the standing Soul and it sits, and the two bodies are never
//! nearer than two bodies' room. On main the walk passed within a few centimetres of the standing Soul's middle.
use super::*;

/// Where the second Soul stands: on the first Soul's line to the sofa's nearer seat's stand point, 2.2 m short of it.
fn on_the_line() -> Vec3 {
    Vec3::new(-42_300_000, 0, 30_380_000)
}

/// Two bodies' room ([`skills::route::ROOM`] each), less what the mover's rounding and a slide may take.
const APART: i64 = 2 * skills::route::ROOM - 20_000;

#[test]
fn i7261_a_walk_to_a_seat_goes_round_a_soul_standing_on_its_line() {
    let run = lockstep();
    let (walk, sit) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
    let arrive = |who, tick, verb: &str, target, parameters, reply| {
        let bytes = intent_bytes(who, 1, verb, target, parameters);
        run.world
            .events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
    };
    arrive(
        w2(),
        1,
        "test:walk",
        Some(ground()),
        point(on_the_line()),
        walk.0,
    );
    // The second Soul stands on the line by tick 200 (10 s); then the first asks to sit.
    arrive(w1(), 200, "test:sit", Some(sofa()), BTreeMap::new(), sit.0);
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
    // The two bodies' places from every body row of the log, the nearest they came while both stood on the ground.
    let log = run.store.0.lock().unwrap().bytes.clone();
    let (mut a, mut b, mut nearest, mut stood) = (None, None, i64::MAX, None);
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                let on_ground = !matches!(pose.support, Support::Slot);
                if body == w1() {
                    a = on_ground.then_some(pose.position);
                }
                if body == w2() {
                    b = on_ground.then_some(pose.position);
                    stood = b.or(stood);
                }
            }
        }
        if let (Some(p), Some(q)) = (a, b) {
            nearest = nearest
                .min((i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt() as i64);
        }
    }
    let seated = parent(&run.replay(), w1());
    println!(
        "#7261 walk {walked:?} to {stood:?}; sit {sat:?} in {seated:?}; nearest the two came {nearest} um"
    );
    run.stop();
    // The place is on the first Soul's line from where it stands to the seat's stand point (`front_2`).
    let (from, to) = (
        at1(),
        Vec3::new(sofa_at().x + 500_000, 0, sofa_at().z + 740_000),
    );
    let (dx, dz) = (i128::from(to.x - from.x), i128::from(to.z - from.z));
    let off = (dx * i128::from(on_the_line().z - from.z)
        - dz * i128::from(on_the_line().x - from.x))
    .abs()
        / (dx * dx + dz * dz).isqrt();
    assert!(
        off < 50_000,
        "the place is on the first Soul's line to the seat: {off} um off it"
    );
    walked.expect("the second Soul walked onto the line");
    let stood = stood.expect("the second Soul stands");
    assert!(
        (i128::from(stood.x - on_the_line().x).pow(2)
            + i128::from(stood.z - on_the_line().z).pow(2))
        .isqrt()
            < 300_000,
        "the second Soul stands on the first's line: {stood:?}"
    );
    assert!(
        nearest >= APART,
        "the walk to the seat kept two bodies' room from the standing Soul: {nearest} um"
    );
    sat.expect("the first Soul sits");
    assert_eq!(seated.0, Some(sofa()), "in the sofa");
}
