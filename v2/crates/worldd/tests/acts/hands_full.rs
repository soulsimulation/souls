//! #8800: a carrier needs the hands its grip takes. A crew's lift with a carrier whose hands are full is refused
//! `hands-full`, naming the carrier, what it holds and the way out; a grip of one hand leaves the other for what it
//! holds. The other way round, nothing is taken up with a hand that is on the crew's load. Both are asked again where
//! they are written, so of a take and a lift that cross, one is refused. A world that had both (a carrier holding a
//! thing and the load) starts again: the load is set down, the thing stays in its hand.
use super::*;
use replica::world_model::show;

/// The entries, the plank's two grips taking one hand each when `one_hand`: both hand points at the grip itself.
fn plank_grips(one_hand: bool) -> Json {
    let Json::Obj(mut kinds) = entries() else {
        unreachable!("entries")
    };
    if one_hand {
        let plank = parse(
            r#"{ "format": "souls-entry/1", "kind": "test:plank", "owner": "thing",
          "points": {
            "end_a": { "role": "grip", "at_mm": [-1000, 25, 0], "hand_offsets_mm": [[0, 0, 0], [0, 0, 0]] },
            "end_b": { "role": "grip", "at_mm": [1000, 25, 0], "hand_offsets_mm": [[0, 0, 0], [0, 0, 0]] } },
          "geometry": { "bounds_mm": [2000, 50, 300] } }"#,
        )
        .unwrap();
        kinds.iter_mut().find(|(k, _)| k == PLANK).unwrap().1 = plank;
    }
    Json::Obj(kinds)
}

fn config() -> Config {
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.bodies = Some(Box::new(|_: &worldd::bodies::Placed| bodies()));
    cfg.engine = Some((
        tree_rules(),
        vec![activity(CARRY, ["test:front", "test:back"])],
    ));
    cfg
}

fn served(tag: &str, one_hand: bool, store: Mem) -> (Run, Client, Client) {
    serve_world(tag, world(), plank_grips(one_hand), config(), store)
}

fn role(r: &str) -> BTreeMap<u64, Value> {
    p(&[(1, Value::Text(name(r)))])
}

/// The two Souls' crew, started at the plank, nothing lifted.
fn crew(run: &Run, a: &mut Client, b: &mut Client) -> Id {
    let kind = p(&[(1, Value::Text(name(&fullname(CARRY))))]);
    let proposed = a
        .act("activity:propose", Some(ground()), kind)
        .expect("proposed");
    let carry = run.created(&proposed, CARRY);
    a.act("activity:join", Some(carry), role("test:front"))
        .expect("the front joins");
    b.act("activity:join", Some(carry), role("test:back"))
        .expect("the back joins");
    a.act("activity:start", Some(carry), BTreeMap::new())
        .expect("started");
    carry
}

fn the_plank() -> BTreeMap<u64, Value> {
    p(&[(1, plank().to_value())])
}

fn in_hand_of(r: &Replica, body: Id, thing: Id) -> bool {
    let (node, slot) = parent(r, thing);
    node == Some(body) && slot.is_some()
}

/// The case of #8656: the crew's lift, asked by either, while one of them holds something its grip needs the hand of.
/// Refused by name and nothing moves; once it has put the thing down the lift goes through. While they carry, neither
/// takes anything up; set down, they do again.
#[test]
fn i8800_a_lift_waits_for_a_carriers_hands_and_a_load_keeps_them() {
    let (run, mut a, mut b) = served("i8800-full", false, Mem::with(Vec::new()));
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("a takes the vessel");
    let carry = crew(&run, &mut a, &mut b);
    // Asked by b, whose own hands are free: the refusal says whose are not.
    let lift = b.act("carry:lift", Some(carry), the_plank());
    let detail = b.detail().unwrap_or_default();
    println!("#8800 lift, a holding the vessel: {lift:?} {detail:?}");
    assert_eq!(lift, Err("hands-full".to_owned()));
    for said in [show(w1()), show(vessel()), show(plank())] {
        assert!(detail.contains(&said), "names {said}: {detail}");
    }
    assert!(detail.contains("next:"), "and the way out: {detail}");
    let r = run.replay();
    assert_eq!(parent(&r, plank()).0, Some(ground()), "nothing is lifted");
    assert!(in_hand_of(&r, w1(), vessel()), "nor put down for it");

    let item = Value::Array(vec![Value::Array(vec![
        Value::Bytes(b"item".to_vec()),
        vessel().to_value(),
    ])]);
    a.act("test:put", Some(rack()), p(&[(1, item)]))
        .expect("a puts the vessel in the rack");
    a.act("carry:lift", Some(carry), the_plank())
        .expect("both have both hands free: lifted");
    assert_eq!(parent(&run.replay(), plank()), (Some(carry), Some(1)));

    let took = a.act("test:take", Some(near_can()), BTreeMap::new());
    let detail = a.detail().unwrap_or_default();
    println!("#8800 a take while carrying: {took:?} {detail:?}");
    assert_eq!(took, Err("hands-full".to_owned()));
    assert!(
        detail.contains(&show(plank())) && detail.contains("next: carry:set-down"),
        "names the load and the way out: {detail}"
    );
    let r = run.replay();
    assert_eq!(parent(&r, near_can()).0, Some(ground()), "not taken");
    assert_eq!(parent(&r, plank()).0, Some(carry), "and still carried");

    b.act("carry:set-down", Some(carry), BTreeMap::new())
        .expect("set down");
    a.act("test:take", Some(near_can()), BTreeMap::new())
        .expect("set down, a's hands are its own again");
    run.stop();
}

/// A grip that takes one hand leaves the other to the carrier: a lift with one hand full goes through, and so does a
/// take with the hand left over while the load is held. Two things and the load are one too many.
#[test]
fn i8800_a_grip_of_one_hand_leaves_the_other() {
    let (run, mut a, mut b) = served("i8800-one", true, Mem::with(Vec::new()));
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("a takes the vessel");
    let carry = crew(&run, &mut a, &mut b);
    a.act("carry:lift", Some(carry), the_plank())
        .expect("one hand full, the grip needs the other: lifted");
    let r = run.replay();
    assert_eq!(parent(&r, plank()), (Some(carry), Some(1)));
    assert!(in_hand_of(&r, w1(), vessel()), "a holds both");
    let third = a.act("test:take", Some(mars_can()), BTreeMap::new());
    println!("#8800 a third thing: {third:?} {:?}", a.detail());
    third.expect_err("no hand is left for it");
    assert_eq!(parent(&run.replay(), mars_can()).0, Some(ground()));
    run.stop();

    let (run, mut a, mut b) = served("i8800-left", true, Mem::with(Vec::new()));
    let carry = crew(&run, &mut a, &mut b);
    a.act("carry:lift", Some(carry), the_plank())
        .expect("lifted");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the hand off the load takes the vessel");
    let r = run.replay();
    assert!(in_hand_of(&r, w1(), vessel()));
    assert_eq!(parent(&r, plank()).0, Some(carry), "and the load stays up");
    run.stop();
}

/// An old world, where a carrier holds a thing and the load at once, starts again by the rule: the load is set down as
/// after any restart, the thing stays in its hand, and the next lift is refused until it is put down. The old world is
/// one whose plank took a hand of each; started again, its grips take two.
#[test]
fn i8800_a_world_where_a_carrier_holds_both_sets_the_load_down_and_goes_on() {
    let store = Mem::with(Vec::new());
    let (run, mut a, mut b) = served("i8800-old", true, store.clone());
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("a takes the vessel");
    let carry = crew(&run, &mut a, &mut b);
    a.act("carry:lift", Some(carry), the_plank())
        .expect("lifted");
    let asked = b.2;
    run.stop();

    let (run, _, mut b) = served("i8800-new", false, store);
    b.2 = asked;
    let end = std::time::Instant::now() + Duration::from_secs(20);
    while parent(&run.replay(), plank()).0 != Some(ground()) {
        assert!(std::time::Instant::now() < end, "the load was set down");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(in_hand_of(&run.replay(), w1(), vessel()), "still in hand");
    let lift = b.act("carry:lift", Some(carry), the_plank());
    println!("#8800 after the restart: {lift:?} {:?}", b.detail());
    assert_eq!(lift, Err("hands-full".to_owned()));
    assert!(b.detail().is_some_and(|d| d.contains(&show(vessel()))));
    run.stop();
}

/// What became of a's take of the vessel and b's lift, and where each thing ended.
struct Crossed {
    take: Result<Vec<u64>, String>,
    lift: Option<Result<Vec<u64>, String>>,
    held: bool,
    carried: bool,
}

/// In lockstep: the crew is started by tick 3, a takes the vessel from tick [`TAKE_AT`], b asks the lift at `lift_at`
/// (never when none). Also the first tick after which the vessel is in a's hand.
fn crossed(lift_at: Option<i64>) -> (Crossed, Option<i64>) {
    let run = lockstep();
    let mut sequence = BTreeMap::<Id, u64>::new();
    let mut ask = |tick, soul: Id, verb: &str, target, parameters| {
        let s = sequence.entry(soul).or_default();
        *s += 1;
        let (reply, rx) = std::sync::mpsc::channel();
        let bytes = intent_bytes(soul, *s, verb, Some(target), parameters);
        run.world
            .events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
        rx
    };
    let run_to = |tick| {
        let (done, ran) = std::sync::mpsc::channel();
        run.world
            .events
            .send(answers::Event::RunTo { tick, done })
            .unwrap();
        ran.recv().expect("the clock ran");
    };
    let answered = |rx: &std::sync::mpsc::Receiver<Vec<u8>>| {
        rx.try_iter()
            .find(|f| answers::progress_of(f).is_none())
            .map(|f| answer_in(&f).1)
            .expect("a final answer")
    };
    let kind = p(&[(1, Value::Text(name(&fullname(CARRY))))]);
    let proposed = ask(1, w1(), "activity:propose", ground(), kind);
    run_to(1);
    let carry = run.created(&answered(&proposed).expect("proposed"), CARRY);
    let steps = [
        ask(2, w1(), "activity:join", carry, role("test:front")),
        ask(2, w2(), "activity:join", carry, role("test:back")),
        ask(3, w1(), "activity:start", carry, BTreeMap::new()),
    ];
    run_to(3);
    for rx in &steps {
        answered(rx).expect("the crew stands at the plank");
    }
    let take = ask(TAKE_AT, w1(), "test:take", vessel(), BTreeMap::new());
    let lift = lift_at.map(|at| ask(at, w2(), "carry:lift", carry, the_plank()));
    let mut in_hand = None;
    for tick in TAKE_AT..TAKE_AT + 40 {
        run_to(tick);
        if in_hand.is_none() && in_hand_of(&run.replay(), w1(), vessel()) {
            in_hand = Some(tick);
        }
    }
    let r = run.replay();
    let out = Crossed {
        take: answered(&take),
        lift: lift.as_ref().map(answered),
        held: in_hand_of(&r, w1(), vessel()),
        carried: parent(&r, plank()).0 == Some(carry),
    };
    run.world.stop();
    (out, in_hand)
}

/// The tick a's take arrives at.
const TAKE_AT: i64 = 5;

/// Whichever tick the lift is asked in beside a's take, a never ends with both: whichever is written first stands and
/// the other is refused `hands-full`. The take reaches the vessel ticks after it is asked, and the lift is written a
/// tick after its check, so the ticks before the take is written are the ones where only the second question, at the
/// write, finds it: both ways round.
#[test]
fn i8800_a_take_and_a_lift_that_cross_never_both_land() {
    let (alone, written) = crossed(None);
    alone.take.expect("the take alone");
    let written = written.expect("written");
    let (mut lifts, mut takes) = (0, 0);
    for lift_at in TAKE_AT - 1..=written + 2 {
        let (c, at) = crossed(Some(lift_at));
        let lift = c.lift.expect("asked");
        println!(
            "#8800 take written at {written} alone; lift at {lift_at}: {lift:?}; take {:?} at {at:?}",
            c.take
        );
        assert!(
            c.held != c.carried,
            "lift at {lift_at}: one of them, never both: held {} carried {}",
            c.held,
            c.carried
        );
        assert_eq!((c.take.is_ok(), lift.is_ok()), (c.held, c.carried));
        let refused = if c.held { lift } else { c.take };
        assert_eq!(refused, Err("hands-full".to_owned()), "lift at {lift_at}");
        if c.held && lift_at <= written {
            lifts += 1;
        }
        if c.carried {
            takes += 1;
        }
    }
    println!(
        "#8800 crossed: {lifts} lifts checked before the take was written, {takes} takes refused"
    );
    assert!(lifts > 0, "a lift refused at its write");
    assert!(takes > 0, "a take refused by the load");
}
