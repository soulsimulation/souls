//! #8311: an act still open when its world stops, its effect already in the log, is sent again by its client after the
//! restart. It is the same act: its effect is not done a second time, and it gets the receipt it would have had. The
//! act rings the rack east of the first Soul by hand ([`super::listed`]'s world): its effect lands at the press's
//! contact, and the act is answered only when the press has ended, so the world is stopped in between.
use super::hemmed_in_swing::hemmed_in;
use super::listed::{Frames, arrive, east_rack, ended, far, listed, racks, run_to};
use super::*;

/// Each effect entry of the first Soul's in the log (an effect's entries carry its key, `souls:effect`): the intent it
/// was caused by, and the names of its events. The rack's own timer form is the world's, not the Soul's.
fn effects(store: &Mem) -> Effects {
    let log = store.0.lock().unwrap().bytes.clone();
    let mut out = Vec::new();
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in &Part::read(&rec).unwrap().effects {
            let names: Vec<String> = e
                .events
                .iter()
                .flatten()
                .map(|v| v.name.as_str().to_owned())
                .collect();
            if let (true, Actor::Soul(_), replica::effects::Cause::Intent(i)) = (
                names.iter().any(|n| n == "souls:effect"),
                e.envelope.actor,
                e.envelope.cause,
            ) {
                out.push((i, names));
            }
        }
    }
    out
}

/// The first Soul's effect entries: each one's intent, and its events' names.
type Effects = Vec<(Id, Vec<String>)>;

/// Sends `bytes` at tick 1, runs until its effect is in the log and stops the world there, with the act unanswered;
/// then starts it again on the same log and sends the same bytes again. The act's answer after the restart, the
/// Soul's effect entries in the log at the stop, and those at the end.
fn stopped_after_the_effect(bytes: Vec<u8>) -> (Result<(), String>, Effects, Effects) {
    let store = Mem::with(Vec::new());
    let run = lockstep_from(racks(), hemmed_in, store.clone());
    let open: Frames = arrive(&run, 1, bytes.clone());
    let mut tick = 1;
    while effects(&store).is_empty() {
        tick += 1;
        assert!(tick < 1_500, "the effect lands");
        run_to(&run, tick);
    }
    assert!(
        open.try_iter().all(|f| answers::progress_of(&f).is_some()),
        "the act is still open when its world stops"
    );
    let before = effects(&store);
    run.world.stop();
    let run = lockstep_from(racks(), hemmed_in, store.clone());
    let rx = arrive(&run, tick + 5, bytes);
    run_to(&run, tick + 1_500);
    let (_, answer, words) = ended(&rx);
    let all = effects(&store);
    println!("#8311 stopped at tick {tick}: {answer:?} {words:?} {all:?}");
    run.stop();
    (answer, before, all)
}

#[test]
fn i8311_a_single_act_sent_again_after_a_restart_is_not_done_twice_and_gets_its_receipt() {
    let bytes = intent_bytes(
        w1(),
        1,
        "test:ring_by_hand",
        Some(east_rack()),
        BTreeMap::new(),
    );
    let (answer, before, all) = stopped_after_the_effect(bytes);
    assert_eq!(all, before, "its effect is done once, never again: {all:?}");
    assert_eq!(answer, Ok(()), "the receipt it would have had");
}

#[test]
fn i8311_a_list_sent_again_after_a_restart_is_not_done_twice_and_gets_its_receipt() {
    let ranks = [
        ("test:sit_first", sofa()),
        ("test:ring_by_hand", east_rack()),
    ];
    let (answer, before, all) = stopped_after_the_effect(listed(1, &ranks, far()));
    assert_eq!(all, before, "its effect is done once, never again: {all:?}");
    assert_eq!(answer, Ok(()), "the receipt it would have had");
}

/// Not the case the issue names: stopped during the act's walk, before its effect. Sent again, it runs under its id
/// and its effect is done once, then; sent a third time, it has the answer it was given.
#[test]
fn i8311_an_act_stopped_before_its_effect_runs_again_once_and_a_later_resend_has_its_answer() {
    let bytes = intent_bytes(
        w1(),
        1,
        "test:ring_by_hand",
        Some(east_rack()),
        BTreeMap::new(),
    );
    let store = Mem::with(Vec::new());
    let run = lockstep_from(racks(), hemmed_in, store.clone());
    let _open = arrive(&run, 1, bytes.clone());
    run_to(&run, 10);
    assert!(effects(&store).is_empty(), "stopped before its effect");
    run.world.stop();
    let run = lockstep_from(racks(), hemmed_in, store.clone());
    let rx = arrive(&run, 15, bytes.clone());
    run_to(&run, 1_500);
    assert_eq!(ended(&rx).1, Ok(()));
    let all = effects(&store);
    let ids: BTreeSet<Id> = all.iter().map(|(i, _)| *i).collect();
    assert_eq!(ids.len(), 1, "one act's effect: {all:?}");
    assert_eq!(
        ids.first().map(|i| i.counter()),
        Some(1),
        "under the id it had"
    );
    let again = arrive(&run, 1_501, bytes);
    run_to(&run, 1_510);
    assert_eq!(ended(&again).1, Ok(()), "its kept answer");
    assert_eq!(effects(&store), all, "and nothing more done");
    run.stop();
}

/// A different request under the open act's key and sequence after the restart (a client that restarted with the
/// world and numbered its next act from its last answered one) never takes the old act's id: it is refused
/// `intent-key-reused`, as a form's is, and nothing more is done. The other request is a walk, which has no digest
/// check of its own.
#[test]
fn i8311_another_request_under_the_same_sequence_after_a_restart_is_refused_and_takes_no_id() {
    let bytes = intent_bytes(
        w1(),
        1,
        "test:ring_by_hand",
        Some(east_rack()),
        BTreeMap::new(),
    );
    let store = Mem::with(Vec::new());
    let run = lockstep_from(racks(), hemmed_in, store.clone());
    let _open = arrive(&run, 1, bytes);
    let mut tick = 1;
    while effects(&store).is_empty() {
        tick += 1;
        assert!(tick < 1_500, "the effect lands");
        run_to(&run, tick);
    }
    let before = effects(&store);
    run.world.stop();
    let run = lockstep_from(racks(), hemmed_in, store.clone());
    // A walk: no form's digest check stands behind it.
    let v =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    let point = Value::Array(vec![v(at1().x + 2_000_000), v(0), v(at1().z)]);
    let other = intent_bytes(
        w1(),
        1,
        "eden:walk",
        Some(ground()),
        BTreeMap::from([(1, point)]),
    );
    let rx = arrive(&run, tick + 5, other);
    run_to(&run, tick + 100);
    let (_, answer, _) = ended(&rx);
    println!("#8311 another request: {answer:?}");
    assert!(
        matches!(&answer, Err(r) if r.contains("intent-key-reused")),
        "refused by name: {answer:?}"
    );
    assert_eq!(effects(&store), before, "nothing more done");
    run.stop();
}
