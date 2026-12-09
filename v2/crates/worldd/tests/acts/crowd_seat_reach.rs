//! #7253: in a crowd, a walk to a free seat ends short of its stand point and the sit is refused `out-of-reach`.
use super::*;

/// One Soul walks to `stand` and stands there; then the first asks to sit on the sofa (its nearer seat, seat 2, whose
/// stand point is `front_2`). Returns the sit's answer, where the first Soul's walk ended (the last place it stood on
/// the ground), and where the other stood.
fn sit_by(
    stand: Vec3,
) -> (
    Result<Vec<u64>, String>,
    Option<Vec3>,
    Option<Vec3>,
    (Option<Id>, Option<u64>),
) {
    let run = lockstep();
    let (walk, sit) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
    let arrive = |who, tick, verb: &str, target, parameters, reply| {
        let bytes = intent_bytes(who, 1, verb, target, parameters);
        run.world
            .events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
    };
    arrive(w2(), 1, "test:walk", Some(ground()), point(stand), walk.0);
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
    let (_, sat) = (final_of(&walk.1), final_of(&sit.1));
    let log = run.store.0.lock().unwrap().bytes.clone();
    let (mut a, mut b) = (None, None);
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if matches!(pose.support, Support::Slot) {
                    continue;
                }
                if body == w1() {
                    a = Some(pose.position);
                }
                if body == w2() {
                    b = Some(pose.position);
                }
            }
        }
    }
    let seated = parent(&run.replay(), w1());
    run.stop();
    (sat, a, b, seated)
}

#[test]
fn i7253_probe() {
    let front = Vec3::new(sofa_at().x + 500_000, 0, sofa_at().z + 740_000);
    for (name, dx, dz) in [
        ("on the stand point", 0, 0),
        ("0.35 m east of it", 350_000, 0),
        ("0.35 m in front", 0, 350_000),
        ("0.35 m east, 0.2 in front", 350_000, 200_000),
        ("0.5 m east", 500_000, 0),
    ] {
        let at = Vec3::new(front.x + dx, 0, front.z + dz);
        let (sat, a, b, seated) = sit_by(at);
        println!(
            "#7253 other {name}: sit {sat:?}, first ended at {a:?}, other at {b:?}, seated {seated:?}"
        );
    }
}
