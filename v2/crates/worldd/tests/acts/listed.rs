//! #8276: an act sent as a list of named alternatives goes on to the next when the walk to the one it started ends
//! `walk.blocked` before anything of it was done, and fails only when all have. The first Soul is hemmed in on every
//! side but the east ([`hemmed_in_swing`]): the sofa and a rack west of it are out of its reach, a rack beside it is
//! not. Before, the act ended `walk.blocked` at the first, the others untried.
use super::hemmed_in_swing::hemmed_in;
use super::*;
use replica::intents::Fallback;

/// A rack 5 m west by the sofa, its stand point the sofa's, and one 4 m east, in the open.
fn west_rack() -> Id {
    id(71)
}
pub(super) fn east_rack() -> Id {
    id(72)
}

pub(super) fn racks() -> Replica {
    let at = |dx: i64, dz: i64| Vec3::new(at1().x + dx, 0, at1().z + dz);
    let mut changes = built();
    changes.push(create(
        west_rack(),
        RACK,
        ground(),
        at(-5_500_000, 1_170_000),
    ));
    changes.push(create(east_rack(), RACK, ground(), at(4_000_000, 400_000)));
    world_of(zone_place(), changes)
}

/// The tick the walk to the sofa ends blocked in, when sent at tick 1 (5.6 s of world time).
const BLOCKED_AT: i64 = 112;

/// The first Soul's stop of its act `sequence`.
fn stop(sequence: u64, of: u64) -> Vec<u8> {
    let i = Intent {
        actor: Actor::Soul(w1()),
        verb: name("souls:cancel"),
        target: None,
        parameters: BTreeMap::new(),
        sequence,
        basis: Version {
            lineage: LINEAGE,
            zone: Id::new(LINEAGE, 0).unwrap(),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry: far(),
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: Some(of),
        body: None,
        reflex: false,
    };
    encode(&i.to_value()).unwrap()
}

/// The first Soul's act of `ranks`, best first.
pub(super) fn listed(sequence: u64, ranks: &[(&str, Id)], expiry: i64) -> Vec<u8> {
    let bytes = intent_bytes(
        w1(),
        sequence,
        ranks[0].0,
        Some(ranks[0].1),
        BTreeMap::new(),
    );
    let mut i = Intent::read(&bytes).unwrap();
    i.expiry = expiry;
    i.fallbacks = ranks[1..]
        .iter()
        .map(|(verb, t)| Fallback {
            verb: name(verb),
            target: Some(Target::Node(*t)),
            parameters: BTreeMap::new(),
            resources: Vec::new(),
        })
        .collect();
    encode(&i.to_value()).unwrap()
}

/// An expiry in the second alternative's walk, world time (lockstep counts from 0): the first's is ended blocked at
/// 5.6 s, the second's would be at 12.35 s.
const EXPIRY: i64 = 8_000_000;

pub(super) fn far() -> i64 {
    answers::now() + 600_000_000
}

pub(super) type Frames = std::sync::mpsc::Receiver<Vec<u8>>;
/// An act's count of progress answers, its final answer and that answer's words.
pub(super) type Ended = (usize, Result<(), String>, String);
/// What each form run was done at, and how each ended.
pub(super) type Runs = (Vec<Id>, Vec<String>);

pub(super) fn arrive(run: &Run, tick: i64, bytes: Vec<u8>) -> Frames {
    let (reply, rx) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::ArrivalAt { tick, bytes, reply })
        .unwrap();
    rx
}

pub(super) fn run_to(run: &Run, tick: i64) {
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo { tick, done })
        .unwrap();
    ran.recv().unwrap();
}

/// How many progress answers the act had, its one final answer, and that answer's words.
pub(super) fn ended(rx: &Frames) -> Ended {
    let (progress, ends): (Vec<_>, Vec<_>) = rx
        .try_iter()
        .partition(|f| answers::progress_of(f).is_some());
    assert_eq!(ends.len(), 1, "one final answer");
    let Value::Map(m) = decode(&ends[0]).unwrap().value else {
        panic!("a frame")
    };
    let words = match m.get(&2) {
        Some(Value::Map(a)) => match a.get(&8) {
            Some(Value::Bytes(b)) => String::from_utf8(b.clone()).unwrap(),
            _ => String::new(),
        },
        _ => String::new(),
    };
    (progress.len(), answer_in(&ends[0]).1.map(|_| ()), words)
}

/// Every form run of the first Soul in the log, in order: the thing it was done at when it started, and how each ended.
pub(super) fn runs(store: &Mem) -> Runs {
    let log = store.0.lock().unwrap().bytes.clone();
    let (mut at, mut how) = (Vec::new(), Vec::new());
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in &Part::read(&rec).unwrap().effects {
            for v in e.events.iter().flatten() {
                match v.name.as_str() {
                    "souls:form-started" => {
                        at.extend(e.changes().iter().find_map(|c| match &c.change {
                            Change::Link { ends, .. } if ends[0] == w1() => Some(ends[1]),
                            _ => None,
                        }))
                    }
                    // A world form's own run, on its thing (the rack's `fade`), is not the Soul's.
                    "souls:form-ended" if v.fields.get(&2) != Some(&w1().to_value()) => {}
                    "souls:form-ended" => match v.fields.get(&3) {
                        Some(Value::Bytes(b)) => how.push(String::from_utf8(b.clone()).unwrap()),
                        other => panic!("an ending: {other:?}"),
                    },
                    _ => {}
                }
            }
        }
    }
    (at, how)
}

/// The first Soul's list `ranks`, sent alone to a fresh world: its answer, and its runs.
fn sent(ranks: &[(&str, Id)]) -> (Ended, Runs) {
    let run = lockstep_on(racks(), hemmed_in);
    let rx = arrive(&run, 1, listed(1, ranks, far()));
    run_to(&run, 1_500);
    let out = (ended(&rx), runs(&run.store));
    run.stop();
    println!("#8276 {out:?}");
    out
}

#[test]
fn i8276_a_sit_whose_walk_is_blocked_goes_on_to_the_next_alternative() {
    let ((progress, answer, _), (at, how)) =
        sent(&[("test:sit_first", sofa()), ("test:ring_by_hand", rack())]);
    assert_eq!(answer, Ok(()), "the act is done, by its second alternative");
    assert_eq!(at, [sofa(), rack()]);
    assert_eq!(how, ["souls:walk.blocked", "souls:done"]);
    assert_eq!(progress, 2, "each run's deadline is told as it starts");
}

#[test]
fn i8276_so_does_an_act_that_is_no_sit_past_one_refused_at_its_start() {
    let ((_, answer, _), (at, how)) = sent(&[
        ("test:ring_by_hand", west_rack()),
        ("test:ring_holding", rack()),
        ("test:ring_by_hand", east_rack()),
    ]);
    assert_eq!(answer, Ok(()));
    assert_eq!(
        at,
        [west_rack(), east_rack()],
        "the one it cannot start is passed over"
    );
    assert_eq!(how, ["souls:walk.blocked", "souls:done"]);
}

#[test]
fn i8276_all_failed_is_refused_by_the_firsts_reason_naming_each_other_and_its_own() {
    let ((_, answer, words), (at, _)) = sent(&[
        ("test:sit_first", sofa()),
        ("test:ring_holding", rack()),
        ("test:ring_by_hand", west_rack()),
    ]);
    assert_eq!(answer, Err(worldd::acts::BLOCKED.to_owned()));
    assert_eq!(at, [sofa(), west_rack()]);
    let show = replica::world_model::show;
    assert!(
        words.ends_with(&format!(
            "; then tried ring_holding {}: not_holding_kind, ring_by_hand {}: walk.blocked",
            show(rack()),
            show(west_rack())
        )),
        "{words}"
    );
    // The last refused as it was to start: the same.
    let ((_, answer, words), (at, _)) =
        sent(&[("test:sit_first", sofa()), ("test:ring_holding", rack())]);
    assert_eq!(answer, Err(worldd::acts::BLOCKED.to_owned()));
    assert_eq!(at, [sofa()]);
    let tail = format!(
        "; then tried ring_holding {}: not_holding_kind",
        show(rack())
    );
    assert!(words.ends_with(&tail), "{words}");
}

#[test]
fn i8276_a_walk_blocked_after_a_step_of_the_form_ends_the_act_there() {
    let ((_, answer, words), (at, _)) =
        sent(&[("test:edge_round", rack()), ("test:ring_by_hand", rack())]);
    assert_eq!(answer, Err(worldd::acts::BLOCKED.to_owned()));
    assert_eq!(at, [rack()], "its move was made: no other is tried");
    assert!(!words.contains("then tried"), "{words}");
}

#[test]
fn i8276_the_souls_own_newer_act_ends_the_list_and_none_of_it_goes_on() {
    let run = lockstep_on(racks(), hemmed_in);
    let first = arrive(
        &run,
        1,
        listed(
            1,
            &[
                ("test:sit_first", sofa()),
                ("test:ring_by_hand", east_rack()),
            ],
            far(),
        ),
    );
    let second = arrive(&run, 20, listed(2, &[("test:ring_by_hand", rack())], far()));
    run_to(&run, 1_500);
    assert_eq!(ended(&first).1, Err("left".to_owned()));
    assert_eq!(ended(&second).1, Ok(()));
    assert_eq!(runs(&run.store).0, [sofa(), rack()]);
    run.stop();
}

#[test]
fn i8276_the_acts_expiry_bounds_the_whole_list() {
    let run = lockstep_on(racks(), hemmed_in);
    let ranks = [
        ("test:sit_first", sofa()),
        ("test:ring_by_hand", west_rack()),
    ];
    let rx = arrive(&run, 1, listed(1, &ranks, EXPIRY));
    run_to(&run, 400);
    let (_, answer, _) = ended(&rx);
    assert_eq!(answer, Err("act.timed-out".to_owned()));
    assert_eq!(
        runs(&run.store).0,
        [sofa(), west_rack()],
        "in the second's walk"
    );
    run.stop();
}

/// A replay of the same arrivals takes the same next alternative at the same tick; a world started again while the
/// second is under way has lost the open act (never logged), and the list sent again begins from its first.
#[test]
fn i8276_a_replay_takes_the_same_next_one_and_a_restart_begins_the_list_again() {
    let ranks = [
        ("test:sit_first", sofa()),
        ("test:ring_by_hand", east_rack()),
    ];
    let bytes = listed(1, &ranks, far());
    let entries = || {
        let run = lockstep_on(racks(), hemmed_in);
        let rx = arrive(&run, 1, bytes.clone());
        run_to(&run, 1_500);
        assert_eq!(ended(&rx).1, Ok(()));
        let start = run.store.0.lock().unwrap().bytes.clone();
        let mut out = Vec::new();
        let mut zero = None;
        for rec in recover(&start).unwrap().records {
            if sim::recorder::is_input(&rec) {
                continue;
            }
            for e in &Part::read(&rec).unwrap().effects {
                let zero = *zero.get_or_insert(e.envelope.at);
                let names: Vec<_> = e
                    .events
                    .iter()
                    .flatten()
                    .map(|v| v.name.as_str().to_owned())
                    .collect();
                out.push((e.envelope.sequence, e.envelope.at - zero, names));
            }
        }
        run.stop();
        out
    };
    assert_eq!(entries(), entries(), "the same arrivals, the same entries");

    let store = Mem::with(Vec::new());
    let run = lockstep_from(racks(), hemmed_in, store.clone());
    let rx = arrive(&run, 1, bytes.clone());
    let mut tick = 1;
    while runs(&store).0.len() < 2 {
        tick += 10;
        assert!(tick < 1_500, "the second alternative starts");
        run_to(&run, tick);
    }
    assert!(
        rx.try_iter().all(|f| answers::progress_of(&f).is_some()),
        "still open"
    );
    run.world.stop();
    let run = lockstep_from(racks(), hemmed_in, store.clone());
    let rx = arrive(&run, tick + 5, bytes.clone());
    run_to(&run, tick + 1_500);
    let (_, answer, _) = ended(&rx);
    let (at, how) = runs(&store);
    println!("#8276 restart at tick {tick}: {answer:?} {at:?} {how:?}");
    assert_eq!(answer, Ok(()));
    assert_eq!(
        at[..3],
        [sofa(), east_rack(), sofa()],
        "from its first again"
    );
    run.stop();
}

/// The Soul's own walk, sent as the first walk ends blocked (the tick before, that tick or the next), goes on: the list
/// gives way to it and is not tried further, never taking the legs from it.
#[test]
fn i8276_a_walk_sent_as_the_first_is_blocked_is_never_taken_over_by_the_list() {
    for tick in BLOCKED_AT - 1..=BLOCKED_AT + 1 {
        let run = lockstep_on(racks(), hemmed_in);
        let ranks = [("test:sit_first", sofa()), ("test:ring_by_hand", rack())];
        let first = arrive(&run, 1, listed(1, &ranks, far()));
        let east = point(Vec3::new(at1().x + 3_000_000, 0, at1().z));
        let walk = arrive(
            &run,
            tick,
            intent_bytes(w1(), 2, "test:walk", Some(ground()), east),
        );
        run_to(&run, 1_000);
        let (list, walked) = (ended(&first).1, ended(&walk).1);
        let (at, how) = runs(&run.store);
        println!("#8276 walk at tick {tick}: list {list:?}, walk {walked:?}, runs {at:?} {how:?}");
        if tick >= BLOCKED_AT {
            assert_eq!(
                how,
                ["souls:walk.blocked"],
                "the first walk was blocked before the walk at {tick}"
            );
        }
        assert_eq!(walked, Ok(()), "the walk sent at tick {tick} is done");
        assert!(list.is_err(), "the list is not done");
        assert_eq!(at, [sofa()], "no other alternative started");
        run.stop();
    }
}

/// A stop in the tick between one alternative and the next ends the list there; one during the second's walk leaves it.
#[test]
fn i8276_a_stop_ends_the_list_in_the_gap_and_in_the_second_walk() {
    for (tick, started) in [(BLOCKED_AT + 1, 1), (BLOCKED_AT + 20, 2)] {
        let run = lockstep_on(racks(), hemmed_in);
        let ranks = [
            ("test:sit_first", sofa()),
            ("test:ring_by_hand", east_rack()),
        ];
        let first = arrive(&run, 1, listed(1, &ranks, far()));
        let stopped = arrive(&run, tick, stop(2, 1));
        run_to(&run, 1_000);
        let (list, (at, how)) = (ended(&first).1, runs(&run.store));
        println!("#8276 stop at tick {tick}: list {list:?}, runs {at:?} {how:?}");
        assert_eq!(list, Err(worldd::answers::STOPPED.to_owned()));
        assert_eq!(ended(&stopped).1, Ok(()));
        assert_eq!(at.len(), started, "stopped at tick {tick}");
        assert_eq!(
            how[0], "souls:walk.blocked",
            "the first had ended before the stop"
        );
        run.stop();
    }
}

/// A world stopped in the tick between the first's blocked walk and the second's start has lost the open act: sent
/// again, the list begins from its first.
#[test]
fn i8276_a_restart_in_the_gap_begins_the_list_again() {
    let ranks = [
        ("test:sit_first", sofa()),
        ("test:ring_by_hand", east_rack()),
    ];
    let bytes = listed(1, &ranks, far());
    let store = Mem::with(Vec::new());
    let run = lockstep_from(racks(), hemmed_in, store.clone());
    let _open = arrive(&run, 1, bytes.clone());
    let mut tick = BLOCKED_AT - 10;
    run_to(&run, tick);
    while runs(&store).1.is_empty() {
        tick += 1;
        run_to(&run, tick);
    }
    assert_eq!(
        runs(&store),
        (vec![sofa()], vec!["souls:walk.blocked".to_owned()]),
        "in the gap"
    );
    run.world.stop();
    let run = lockstep_from(racks(), hemmed_in, store.clone());
    let rx = arrive(&run, tick + 5, bytes);
    run_to(&run, tick + 1_500);
    assert_eq!(ended(&rx).1, Ok(()));
    assert_eq!(
        runs(&store).0,
        [sofa(), sofa(), east_rack()],
        "from its first again"
    );
    run.stop();
}

/// The Soul's own act by another door as the first walk ends blocked, at that tick or the next (as the second would
/// start): a standing order (its follow of the second Soul, taken at once and never open) and an engine act answered
/// at once (its join of an activity the second Soul proposed). Each ends the list: nothing more of it starts.
#[test]
fn i8276_an_order_or_a_join_at_the_blocked_tick_or_the_next_ends_the_list() {
    for tick in [BLOCKED_AT, BLOCKED_AT + 1] {
        for door in ["follow", "join"] {
            let run = lockstep_on(racks(), hemmed_in);
            let ranks = [("test:sit_first", sofa()), ("test:ring_by_hand", rack())];
            let first = arrive(&run, 1, listed(1, &ranks, far()));
            let other = match door {
                "follow" => {
                    // An order ends at a world time within its longest: a minute after it is sent.
                    let bytes = intent_bytes(w1(), 2, "souls:follow", Some(w2()), BTreeMap::new());
                    let mut i = Intent::read(&bytes).unwrap();
                    i.expiry = tick * 50_000 + 60_000_000;
                    arrive(&run, tick, encode(&i.to_value()).unwrap())
                }
                _ => {
                    let kind = (1, Value::Text(name(&fullname(PAIR))));
                    let proposed = arrive(
                        &run,
                        2,
                        intent_bytes(w2(), 1, "activity:propose", Some(ground()), p(&[kind])),
                    );
                    run_to(&run, 10);
                    let entries = proposed
                        .try_iter()
                        .find_map(|f| answers::progress_of(&f).is_none().then(|| answer_in(&f).1))
                        .expect("an answer")
                        .expect("proposed");
                    let act = run.created(&entries, PAIR);
                    let role = (1, Value::Text(name("test:first")));
                    arrive(
                        &run,
                        tick,
                        intent_bytes(w1(), 2, "activity:join", Some(act), p(&[role])),
                    )
                }
            };
            run_to(&run, 1_000);
            let (list, (at, how)) = (ended(&first).1, runs(&run.store));
            let answered: Vec<_> = other
                .try_iter()
                .filter(|f| answers::progress_of(f).is_none())
                .map(|f| answer_in(&f).1)
                .collect();
            println!(
                "#8276 {door} at tick {tick}: list {list:?}, {door} {answered:?}, runs {at:?} {how:?}"
            );
            assert!(
                answered
                    .iter()
                    .all(|a| !matches!(a, Err(r) if r.starts_with("order-"))),
                "{door} taken: {answered:?}"
            );
            assert!(list.is_err(), "{door} at {tick}: the list is not done");
            assert_eq!(
                at,
                [sofa()],
                "{door} at {tick}: no other alternative started"
            );
            // An order at the blocked tick is taken before the walk ends, and takes the legs from it; any later, the
            // walk had ended blocked.
            let first_end = if door == "follow" && tick == BLOCKED_AT {
                "souls:claim-taken"
            } else {
                "souls:walk.blocked"
            };
            assert_eq!(how, [first_end], "{door} at {tick}");
            run.stop();
        }
    }
}
