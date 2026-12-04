//! #5897: another Soul's copy shows a member in its place while the member's turn runs. Soul 1 dances in the circle
//! (one standing slot of two places): its one act walks it to its place, hands it in and links it `dancer`, then it
//! dances there for 4 s. Every 100 ms the test reads the world's log (when the world applied the effect) and syncs a
//! copy through the world's sync door, as another Soul's client does (when that copy shows it), until the act's
//! answer comes (when the turn ended).
//!
//! `cargo test -p worldd --test acts mid_turn_copy -- --nocapture`.
use super::*;

use std::sync::mpsc::channel;
use std::time::Instant;

use replica::sync::{self, Copy, wire};

/// A whole sync by frames alone (R5b, as `tests/sync.rs` has it): the place's hashes, then every record not held.
fn synced(door: &answers::Door, copy: &mut Copy) {
    let mut ask = |m: BTreeMap<u64, Value>| {
        let (reply, rx) = channel();
        assert!(door.arrive(encode(&Value::Map(m)).unwrap(), reply));
        match decode(
            &rx.recv_timeout(Duration::from_secs(20))
                .expect("a sync answer"),
        )
        .unwrap()
        .value
        {
            Value::Map(m) => m,
            _ => panic!("a map"),
        }
    };
    let a = ask(BTreeMap::from([
        (wire::ASK, Value::Uint(1)),
        (wire::IDS, Value::Array(vec![])),
    ]));
    let (ids, hashes) = sync::read_hashes(&a).expect("hashes");
    let mut d = copy.compare(&ids, hashes);
    loop {
        let asked = copy.ask(&mut d, wire::RECORDS_MOST);
        if asked.is_empty() {
            copy.finish(d).expect("the sync finishes");
            return;
        }
        let hs = asked.iter().cloned().map(Value::Bytes).collect();
        let a = ask(BTreeMap::from([
            (wire::ASK, Value::Uint(2)),
            (wire::RECORDS, Value::Array(hs)),
        ]));
        copy.take(&mut d, &asked, sync::read_records(&a).expect("records"))
            .expect("the records match their hashes");
    }
}

/// The copy's record of `node`, walked from its roots by children's hashes (field 10), as the client's rows are.
fn record_of(copy: &Copy, node: Id) -> Option<BTreeMap<u64, Value>> {
    let mut todo: Vec<Vec<u8>> = copy.roots().values().cloned().collect();
    while let Some(h) = todo.pop() {
        let Some(Value::Map(m)) = copy.record(&h).map(|b| decode(b).unwrap().value) else {
            continue;
        };
        if m.get(&1) == Some(&node.to_value()) {
            return Some(m);
        }
        if let Some(Value::Array(cs)) = m.get(&10) {
            todo.extend(cs.iter().filter_map(|c| match c {
                Value::Bytes(b) => Some(b.clone()),
                _ => None,
            }));
        }
    }
    None
}

/// Whether the copy shows `body` in `thing` and linked `dancer` there (the thing's own links, field 9).
fn shown(copy: &Copy, thing: Id, body: Id) -> bool {
    let in_it = record_of(copy, body).and_then(|m| m.get(&3).cloned()) == Some(thing.to_value());
    let linked = record_of(copy, thing)
        .and_then(|m| m.get(&9).cloned())
        .is_some_and(|links| format!("{links:?}").contains("dancer"));
    in_it && linked
}

/// Whether the log, as the world wrote it, holds `body` in `thing` and linked `dancer` there.
fn logged(run: &Run, thing: Id, body: Id) -> bool {
    let r = run.replay();
    let linked = r
        .tree()
        .links_at(thing)
        .iter()
        .any(|e| r.tree().ty(e).as_str().ends_with("dancer"));
    linked && parent(&r, body).0 == Some(thing)
}

#[test]
#[allow(clippy::disallowed_methods)] // a real world on the real clock: the stages are timed in real time
fn i5897_another_copy_shows_a_dancer_in_its_place_before_its_turn_ends() {
    let (run, mut a, _b) = serve("i5897");
    let door = run.world.door();
    let place = p(&[(
        1,
        Value::Array(vec![Value::Array(vec![
            Value::Bytes(b"place".to_vec()),
            Value::Bytes(b"circle".to_vec()),
        ])]),
    )]);
    let mut copy = Copy::default();
    synced(&door, &mut copy);
    assert!(!shown(&copy, circle(), w1()), "nobody dances yet");
    let t0 = Instant::now();
    a.send("test:dance", Some(circle()), place);
    let (ended_tx, ended_rx) = channel();
    let waiter = std::thread::spawn(move || {
        let answer = a.answer();
        ended_tx.send(Instant::now()).unwrap();
        answer
    });
    let (mut applied, mut copied) = (None, None);
    let ended = loop {
        if let Ok(t) = ended_rx.try_recv() {
            break t;
        }
        if applied.is_none() && logged(&run, circle(), w1()) {
            applied = Some(Instant::now());
        }
        synced(&door, &mut copy);
        if copied.is_none() && shown(&copy, circle(), w1()) {
            copied = Some(Instant::now());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let answer = waiter.join().unwrap();
    let ms = |t: Option<Instant>| t.map(|t| t.duration_since(t0).as_millis());
    println!(
        "#5897 dance: {answer:?}; the world applied it at {:?} ms, another copy showed it at {:?} ms, the turn ended \
         at {} ms",
        ms(applied),
        ms(copied),
        ended.duration_since(t0).as_millis()
    );
    answer.expect("the dance is done");
    let applied = applied.expect("the world applied the effect before the turn ended");
    let copied = copied.expect("another copy showed the dancer in its place before its turn ended");
    assert!(
        ended.duration_since(copied) >= Duration::from_secs(2),
        "shown well before the turn ended (its 4 s dance)"
    );
    assert!(
        copied.duration_since(applied) <= Duration::from_secs(1),
        "the copy shows it within a sync of the world applying it"
    );
    run.stop();
}
