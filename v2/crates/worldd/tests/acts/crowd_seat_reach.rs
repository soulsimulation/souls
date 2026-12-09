//! #7253: in a crowd, a walk to a free seat ends short of its stand point and the sit is refused `out-of-reach`.
use super::*;

thread_local! {
    /// Bodies at rest round the seat, each where it stands, and whether it stays (never stepped aside).
    static OTHERS: std::cell::RefCell<Vec<(Vec3, bool)>> = const { std::cell::RefCell::new(Vec::new()) };
    /// Where the first Soul starts.
    static START: std::cell::Cell<Option<Vec3>> = const { std::cell::Cell::new(None) };
}

fn crowded() -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let others: Vec<(Vec3, bool)> = OTHERS.with(|o| o.borrow().clone());
    let mut placed = Vec::new();
    for (k, (at, stays)) in others.iter().enumerate() {
        let who = id(90 + k as u64);
        placed.push((
            who,
            town.surfaces[&ground].place(who, frame, *at, Quat::IDENTITY)?,
            *stays,
        ));
    }
    let mut b = bodies_on(
        town,
        ground,
        [
            (ground, START.with(|s| s.get()).unwrap_or_else(at1)),
            (ground, at2()),
        ],
    )?;
    for (who, p, stays) in placed {
        b.add_body(humanoid(), p)?;
        if stays {
            b.runner.staying.insert(who);
        }
    }
    Ok(b)
}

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
    let run = lockstep_with(crowded);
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
                let seat = Vec3::new(sofa_at().x + 500_000, 0, sofa_at().z + 100_000);
                if body == w1()
                    && (i128::from(pose.position.x - seat.x).pow(2)
                        + i128::from(pose.position.z - seat.z).pow(2))
                    .isqrt()
                        > 250_000
                {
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
    let off = |dx: i64, dz: i64| Vec3::new(front.x + dx, 0, front.z + dz);
    let far = Vec3::new(-30_000_000, 0, 20_000_000);
    for (name, start, stays, others) in [
        ("front, none", off(0, 4_000_000), false, vec![]),
        (
            "front, one on the point",
            off(0, 4_000_000),
            false,
            vec![off(0, 0)],
        ),
        (
            "front, one on the point, staying",
            off(0, 4_000_000),
            true,
            vec![off(0, 0)],
        ),
        (
            "front-east, one on the point, staying",
            off(2_000_000, 3_000_000),
            true,
            vec![off(0, 0)],
        ),
        (
            "front, one 0.2 m in front, staying",
            off(0, 4_000_000),
            true,
            vec![off(0, 200_000)],
        ),
        (
            "front, two flanking 0.3 m, staying",
            off(0, 4_000_000),
            true,
            vec![off(300_000, 150_000), off(-300_000, 150_000)],
        ),
    ] {
        START.with(|s| s.set(Some(start)));
        OTHERS.with(|o| *o.borrow_mut() = others.iter().map(|p| (*p, stays)).collect());
        let (sat, a, _, seated) = sit_by(far);
        println!(
            "#7253 crowd {name}: sit {sat:?}, first last stood at {a:?}, seated {:?}",
            seated.0.is_some()
        );
    }
}
