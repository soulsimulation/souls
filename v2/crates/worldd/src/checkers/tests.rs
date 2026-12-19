//! I3 (#2686): each `aN_` test is one acceptance box (A1 and A2 are the `commit-cost` bench).

use super::toggles::{World, rules, toggle};
use super::{Act, Candidate, check, start};
use replica::effects::{Actor, Cause};
use replica::encode::Value as Cbor;
use replica::ids::Id;
use replica::read::Read;
use sim::commit::{Outcome, commit, mark_clock_thread};
use sim::frozen::Publisher;
use std::sync::Arc;

fn lit(w: &World, toggle: Id) -> u64 {
    match w.replica.node(toggle) {
        Some(Cbor::Map(m)) => match m.get(&6) {
            Some(Cbor::Map(f)) => match f.get(&1) {
                Some(Cbor::Uint(n)) => *n,
                other => panic!("lit is {other:?}"),
            },
            other => panic!("fields are {other:?}"),
        },
        other => panic!("the toggle is {other:?}"),
    }
}

fn switch_on(id: u64, body: Id, toggles: &[Id]) -> Act {
    Act {
        id,
        cause: Cause::World,
        actor: Actor::World,
        body,
        candidates: toggles
            .iter()
            .map(|l| Candidate {
                this: *l,
                form: "switch_on".into(),
            })
            .collect(),
        recheck: None,
        spot: None,
    }
}

/// Checks run on checker threads against the frozen copy; the clock thread (this test's, marked) only commits. A
/// check on it would panic in this debug build, failing the test.
#[test]
fn a3_checks_run_off_the_clock_thread() {
    mark_clock_thread();
    let mut w = World::build(2, 5, 3);
    let publisher = Arc::new(Publisher::new(&w.replica));
    let (acts, checked) = start(2, Arc::clone(&publisher), Arc::new(rules()));
    let pairs = w.pairs.clone();
    for (i, (b, l)) in pairs.iter().enumerate() {
        acts.send(toggle(i as u64, *b, *l))
            .expect("a checker takes it");
    }
    for _ in 0..pairs.len() {
        let (_, checks) = checked.recv().expect("checked");
        match commit(&mut w.replica, &checks, 0) {
            Outcome::Applied { rank, part } => {
                assert_eq!(rank, 0, "switch_on holds on an unlit toggle");
                publisher.publish(vec![part]);
            }
            other => panic!("not applied: {other:?}"),
        }
    }
    assert!(pairs.iter().all(|(_, l)| lit(&w, *l) == 1));
    // A second round on the newer copy: switch_off is the candidate that holds now.
    let copy = publisher.wait_for(w.replica.version(), std::time::Duration::from_secs(30));
    assert_eq!(copy.version(), w.replica.version());
    for (i, (b, l)) in pairs.iter().enumerate() {
        acts.send(toggle(100 + i as u64, *b, *l))
            .expect("a checker takes it");
    }
    for _ in 0..pairs.len() {
        let (_, checks) = checked.recv().expect("checked");
        assert!(matches!(
            commit(&mut w.replica, &checks, 0),
            Outcome::Applied { rank: 1, .. }
        ));
    }
    assert!(pairs.iter().all(|(_, l)| lit(&w, *l) == 0));
}

#[test]
#[cfg(debug_assertions)] // the guard is a debug_assert: a release build never panics (as worldd/tests/tick.rs)
#[should_panic(expected = "ran on the clock thread")]
fn a3_a_check_on_the_clock_thread_fails() {
    let w = World::build(1, 1, 0);
    mark_clock_thread();
    let (b, l) = w.pairs[0];
    check(&w.replica, &rules(), &toggle(0, b, l));
}

/// The first candidate's lamp changes after its check: it is not applied and the next candidate is.
#[test]
fn a4_a_changed_read_takes_the_next_candidate() {
    let mut w = World::build(1, 2, 0);
    let ((b, a), (_, next)) = (w.pairs[0], w.pairs[1]);
    let copy = w.replica.frozen();
    let checks = check(&copy, &rules(), &switch_on(1, b, &[a, next]));
    assert!(
        checks
            .candidates
            .iter()
            .all(|c| c.verdict == sim::commit::Verdict::Yes)
    );
    w.dim(a, 500);
    match commit(&mut w.replica, &checks, 0) {
        Outcome::Applied { rank, .. } => assert_eq!(rank, 1),
        other => panic!("{other:?}"),
    }
    assert_eq!((lit(&w, a), lit(&w, next)), (0, 1));
}

/// The only candidate's lamp changes after its check: one re-check on a newer copy; changed again, refused.
#[test]
fn a4_a_changed_read_rechecks_once_then_refuses() {
    let mut w = World::build(1, 1, 0);
    let (b, a) = w.pairs[0];
    let mut act = switch_on(1, b, &[a]);
    let checks = check(&w.replica.frozen(), &rules(), &act);
    w.dim(a, 500);
    let version = match commit(&mut w.replica, &checks, 0) {
        Outcome::Recheck { version } => version,
        other => panic!("{other:?}"),
    };
    act.recheck = Some(version);
    let copy = w.replica.frozen();
    assert!(copy.version() >= version);
    let rechecked = check(&copy, &rules(), &act);
    assert!(rechecked.rechecked);
    // Unchanged since the re-check, it would apply; changed again, it is refused.
    w.dim(a, 600);
    match commit(&mut w.replica, &rechecked, 0) {
        Outcome::Refused { reason } => assert_eq!(reason, "stale"),
        other => panic!("{other:?}"),
    }
    assert_eq!(lit(&w, a), 0);
    let fresh = check(&w.replica.frozen(), &rules(), &act);
    assert!(matches!(
        commit(&mut w.replica, &fresh, 0),
        Outcome::Applied { rank: 0, .. }
    ));
    assert_eq!(lit(&w, a), 1);
}

/// The read set holds each node the check read, with the stamp it had on the copy.
#[test]
fn the_read_set_is_the_thing_and_the_body() {
    let mut w = World::build(1, 2, 0);
    w.dim(w.pairs[0].1, 1);
    let (b, a) = w.pairs[0];
    let checks = check(&w.replica, &rules(), &toggle(0, b, a));
    for c in &checks.candidates {
        assert_eq!(
            c.reads,
            vec![(a, w.replica.stamp(a)), (b, w.replica.stamp(b))]
        );
    }
}

#[test]
/// #3911's finding: a text field reads its words' reference once written and null once cleared, never `{}` for both.
fn a_text_field_reads_its_reference_once_written_and_null_once_cleared() {
    use replica::encode::{Name, Value as Cbor};
    use replica::rules::json::{Value as J, parse};
    use std::collections::BTreeMap;
    let entry = parse(
        r#"{"kind": "test:board", "state": {"words": {"n": 3, "type": "text", "default": null}, "count": {"n": 4, "type": "int", "default": 0}}}"#,
    )
    .unwrap();
    let words = Id::new(replica::ids::Scope([0xab; 16]), 9).unwrap();
    let record = |text: Cbor| {
        Cbor::Map(BTreeMap::from([
            (2, Cbor::Text(Name::new("test:board").unwrap())),
            (
                6,
                Cbor::Map(BTreeMap::from([(3, text), (4, Cbor::Uint(2))])),
            ),
        ]))
    };
    let written = super::thing(
        &record(Cbor::Map(BTreeMap::from([(
            replica::audience::REFERENCE,
            words.to_value(),
        )]))),
        &entry,
    );
    let cleared = super::thing(&record(Cbor::Map(BTreeMap::new())), &entry);
    let f = |t: &J, k: &str| t.get("fields").and_then(|f| f.get(k)).cloned();
    assert_eq!(
        f(&written, "words"),
        Some(J::s(&replica::world_model::show(words)))
    );
    assert_eq!(f(&cleared, "words"), Some(J::Null));
    assert_eq!(f(&written, "count"), Some(J::Int(2)));
}

/// The id of the act whose check panics.
pub(super) const PANICS: u64 = u64::MAX;

/// #8788: an act whose check panics is answered all the same, with no candidate, so it is refused; and the one thread
/// goes on to the next.
#[test]
fn an_act_whose_check_panics_is_answered_and_the_checker_goes_on() {
    let w = World::build(1, 1, 0);
    let (body, thing) = w.pairs[0];
    let publisher = Arc::new(Publisher::new(&w.replica));
    let (acts, checked) = start(1, publisher, Arc::new(rules()));
    for id in [PANICS, 1] {
        acts.send(toggle(id, body, thing)).unwrap();
    }
    let next = || {
        let long = std::time::Duration::from_secs(30);
        checked.recv_timeout(long).unwrap().1
    };
    let (broken, good) = (next(), next());
    assert_eq!((broken.act, broken.candidates.len()), (PANICS, 0));
    assert_eq!((good.act, good.candidates.len()), (1, 2));
}
