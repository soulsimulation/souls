//! #7911: an activity at a timed thing's place ends when its time does, on a served world (lockstep, 50 ms a tick).
//! A notice stands on the hall world's ground; its entry says its `end` ends what is held where it stands (no
//! `place` link held: its parent, the ground). Both walkers join the dance on Eden's dance floor (its `dancer` role,
//! a link of its entry's own; not a rack, not a party), and the second posts the notice's end ten seconds on. The
//! world restarts before the end. At the end the world tells each dancer at its own node (`souls:activity-ended`, why
//! `souls:entry-ended`, the notice in field 5) and lets each out by its role's own exit (`leave_the_dance`), started
//! as the dancer's own Soul under an intent minted from the notice and its role link; then it writes the end it acted
//! on to the notice. A dancer who joins after that is not ended again.
//! `cargo test -p worldd --test acts entry_end -- --nocapture`.
use super::*;
use replica::time::Micros;

/// Ticks a second.
const SECOND: i64 = 20;

/// The notice's `end` field.
const END: u64 = 29;

/// A notice whose `end` ends what is held where it stands; `set_end` writes it.
pub(super) const NOTICE_ENTRY: &str = r#"{
  "format": "souls-entry/1",
  "kind": "test:timed_notice",
  "owner": "thing",
  "state": { "end": { "n": 29, "type": "duration", "default": 0, "ends": "place", "audience": { "rule": "everyone" } } },
  "links": { "place": { "n": 1, "from": "thing", "most": 1, "audience": { "rule": "everyone" } } },
  "geometry": { "bounds_mm": [600, 1000, 200] },
  "forms": {
    "set_end": {
      "who": "anyone",
      "starts": "act",
      "takes": { "end": { "type": "duration" } },
      "needs": [],
      "steps": [],
      "effects": [{ "change": "set", "field": "end", "to": { "arg": "end" }, "event": "end_set" }]
    }
  }
}"#;

pub(super) fn notice() -> Id {
    id(58)
}
/// 20 m east of the first walker, away from the rest.
pub(super) fn notice_at() -> Vec3 {
    Vec3::new(at1().x + 20_000_000, 0, at1().z)
}

/// The world time at tick `tick`, from the log's last record (lockstep: 50 ms a tick).
fn at_tick(store: &Mem, tick: i64) -> Micros {
    let mut base = None;
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        if let (Some(Value::Uint(k)), Some(e)) = (p.rest.get(&answers::TICK), p.effects.first()) {
            base = Some(e.envelope.at - *k as i64 * 50_000);
        }
    }
    base.expect("a record with entries") + tick * 50_000
}

/// Every effect in the log, in order.
fn logged(store: &Mem) -> Vec<Effect> {
    recover(&store.0.lock().unwrap().bytes)
        .unwrap()
        .records
        .into_iter()
        .filter(|rec| !sim::recorder::is_input(rec))
        .flat_map(|rec| Part::read(&rec).unwrap().effects)
        .collect()
}

/// The bodies told their activity ended with the notice's time: `(body, thing, at)`.
fn told(store: &Mem) -> Vec<(Id, Id, Micros)> {
    logged(store)
        .into_iter()
        .flat_map(|e| {
            let (node, at) = (e.envelope.node, e.envelope.at);
            e.events
                .into_iter()
                .flatten()
                .filter(|ev| {
                    ev.name.as_str() == "souls:activity-ended"
                        && ev.fields.get(&2) == Some(&Value::Text(name("souls:entry-ended")))
                        && ev.fields.get(&5) == Some(&notice().to_value())
                })
                .map(move |ev| {
                    let thing = replica::effects::read_id(&ev.fields[&1]).unwrap();
                    (node, thing, at)
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The forms started under an intent the notice's end minted for one of `links`: `(body, how it ended)`.
fn exits(store: &Mem, links: &[Id]) -> Vec<(Id, Option<String>)> {
    let scopes: Vec<_> = links
        .iter()
        .map(|l| worldd::entry_ends::scope_of(notice(), *l))
        .collect();
    let mut out: Vec<(Id, Id, Option<String>)> = Vec::new();
    for e in logged(store) {
        let Cause::Intent(intent) = e.envelope.cause else {
            continue;
        };
        if !scopes.contains(&intent.scope()) {
            continue;
        }
        for ev in e.events.iter().flatten() {
            match ev.name.as_str() {
                "souls:form-started" => out.push((
                    intent,
                    replica::effects::read_id(&ev.fields[&2]).unwrap(),
                    None,
                )),
                "souls:form-ended" => {
                    let how = match ev.fields.get(&3) {
                        Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                        _ => String::new(),
                    };
                    if let Some(r) = out.iter_mut().find(|r| r.0 == intent) {
                        r.2 = Some(how);
                    }
                }
                _ => {}
            }
        }
    }
    out.into_iter().map(|(_, b, how)| (b, how)).collect()
}

/// `soul`'s link of `ty` on the dance floor.
fn link_of(r: &Replica, ty: &str, soul: Id) -> Option<Id> {
    let t = r.tree();
    t.links_at(dance_floor())
        .iter()
        .find_map(|e| (t.ty(e).as_str().ends_with(ty) && e.other == soul).then_some(e.link))
}

/// The notice's field `n` on the replayed log.
fn notice_field(r: &Replica, n: u64) -> Option<Value> {
    let t = r.tree();
    t.handle(notice())
        .and_then(|h| t.node(h))
        .and_then(|node| node.fields().get(&n).cloned())
}

#[test]
fn i7911_the_dance_ends_with_the_notices_time_across_a_restart_and_a_later_dancer_stays() {
    let (world, store, initial, _) = hall_world(
        "entry-end",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let (done, t, _) = join_the_dance(&world, w1(), 1, 0);
    assert!(matches!(done, Some(Ok(_))), "the first dances: {done:?}");
    let (done, t, _) = join_the_dance(&world, w2(), 1, t);
    assert!(matches!(done, Some(Ok(_))), "the second dances: {done:?}");
    let r = replay(&initial, &store);
    let links = [
        link_of(&r, "dancer", w1()).expect("the first's dancer link"),
        link_of(&r, "dancer", w2()).expect("the second's dancer link"),
    ];
    // The notice's end, ten seconds on.
    let end = at_tick(&store, t) + 10_000_000;
    let post = intent_bytes(
        w2(),
        2,
        "test:set_end",
        Some(notice()),
        BTreeMap::from([(
            1,
            Value::Array(vec![Value::Array(vec![
                Value::Bytes(b"end".to_vec()),
                Value::Uint(end as u64),
            ])]),
        )]),
    );
    let (done, t, _) = run_to(&world, t + 2 * SECOND, Some((t + 1, post)));
    assert!(matches!(done, Some(Ok(_))), "the end is posted: {done:?}");
    let r = replay(&initial, &store);
    assert_eq!(notice_field(&r, END), Some(Value::Uint(end as u64)));
    assert!(told(&store).is_empty(), "nothing ended before its time");
    // A1: the world restarts before the end.
    let (_, t, _) = run_to(&world, t + 2 * SECOND, None);
    assert!(at_tick(&store, t) < end, "still before the end");
    world.stop();
    let (world, store, _, _) = hall_world(
        "entry-end",
        true,
        store,
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    let (_, now, _) = run_to(&world, 0, None);
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let r = replay(&initial, &store);
    assert!(
        links.iter().all(|l| r.tree().link(*l).is_some()),
        "both dance on after the restart"
    );
    // A2: past the end, both are told and let out by their own exits.
    let mut t = now;
    while at_tick(&store, t) < end + 5_000_000 {
        t = run_to(&world, t + SECOND, None).1;
    }
    let r = replay(&initial, &store);
    let told_now = told(&store);
    let ran = exits(&store, &links);
    println!("#7911 A2: end {end}; told {told_now:?}; exits {ran:?}");
    for (soul, link) in [w1(), w2()].into_iter().zip(links) {
        assert!(
            told_now
                .iter()
                .any(|(b, th, at)| *b == soul && *th == dance_floor() && *at >= end),
            "{soul:?} told at its node"
        );
        assert!(r.tree().link(link).is_none(), "{soul:?} released");
        assert!(
            ran.iter()
                .any(|(b, how)| *b == soul && how.as_deref().is_some_and(|h| h.contains("done"))),
            "{soul:?} let out by its own exit: {ran:?}"
        );
    }
    assert_eq!(dancers(&r), 0, "nobody dances");
    assert_eq!(
        notice_field(&r, worldd::entry_ends::F_ENDED),
        Some(Value::Uint(end as u64)),
        "the end acted on is written"
    );
    // A3: one who joins afterwards dances on: the end is not acted on again.
    let (done, t, _) = join_the_dance(&world, w1(), 2, t);
    assert!(matches!(done, Some(Ok(_))), "dances again: {done:?}");
    let (_, _, _) = run_to(&world, t + 5 * SECOND, None);
    let r = replay(&initial, &store);
    assert_eq!(dancers(&r), 1, "the later dancer stays");
    assert_eq!(told(&store).len(), told_now.len(), "told nothing more");
    world.stop();
}
