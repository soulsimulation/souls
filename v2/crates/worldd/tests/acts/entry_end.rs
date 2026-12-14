//! #7911: what is held at a thing ends when the time of a notice tied to it does, on a served world (lockstep, 50 ms a
//! tick). A notice's entry says its `end` ends what is held at the thing its `place` link names. The hall world holds
//! two such notices, each tied by that link: one to the hall's lecture (its `listener` role, seated on a bench that is
//! not the lecture's own), one to a post whose `keeper` may let go only while it is open (a refused exit). The dance
//! floor is tied to nothing: a dancer there is an unrelated holder. Neither is a rack or a party.
//!
//! - A seated listener is told at its own node and let out by its role's own exit (`leave`, which rises): it stands
//!   where its seat lets it out, across a restart before the end; a dancer is left alone; the end acted on is written
//!   on the notice, and a listener who comes afterwards stays.
//! - A keeper whose exit is refused twice running is told why, by the refusal's name, once; it keeps its place (nothing invents a
//!   holder), and 60 s after the end the world writes the end and tells it again that it still holds.
//!
//! `cargo test -p worldd --test acts entry_end -- --nocapture`.
use super::*;
use replica::time::Micros;

/// Ticks a second.
const SECOND: i64 = 20;

/// The notices' `end` field.
const END: u64 = 29;

/// A notice whose `end` ends what is held at the thing its `place` link names; `set_end` writes it.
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

/// A post one Soul keeps; it lets go only while the post is open, and it is shut until somebody opens it.
pub(super) const HELD_POST_ENTRY: &str = r#"{
  "format": "souls-entry/1",
  "kind": "test:held_post",
  "owner": "thing",
  "state": { "open": { "n": 28, "type": "bool", "default": false, "audience": { "rule": "everyone" } } },
  "links": {
    "keeper": { "n": 1, "from": "body", "most": 1, "audience": { "rule": "everyone" } },
    "watcher": { "n": 2, "from": "body", "most": 4, "audience": { "rule": "everyone" } },
    "helper": { "n": 3, "from": "body", "most": 4, "audience": { "rule": "everyone" } }
  },
  "geometry": { "bounds_mm": [300, 1200, 300] },
  "roles": { "keeper": { "need": "optional" }, "watcher": { "need": "optional" }, "helper": { "need": "optional" } },
  "forms": {
    "take_hold": {
      "who": "anyone",
      "starts": "act",
      "needs": [{ "need": "unlinked", "link": "keeper" }],
      "steps": [],
      "effects": [{ "change": "link", "link": "keeper", "from": "actor", "event": "took_hold" }]
    },
    "let_go": {
      "who": { "link": "keeper" },
      "starts": "act",
      "needs": [{ "need": "state", "field": "open", "is": true }],
      "steps": [],
      "effects": [{ "change": "unlink", "link": "keeper", "from": "actor", "event": "let_go" }]
    },
    "open_up": {
      "who": "anyone",
      "starts": "act",
      "needs": [],
      "steps": [],
      "effects": [{ "change": "set", "field": "open", "to": true, "event": "opened" }]
    },
    "watch": {
      "who": "anyone",
      "starts": "act",
      "needs": [{ "need": "unlinked", "link": "watcher", "end": "actor" }],
      "steps": [],
      "effects": [{ "change": "link", "link": "watcher", "from": "actor", "event": "watching" }]
    },
    "stop_watching": {
      "who": { "link": "watcher" },
      "starts": "act",
      "needs": [],
      "steps": [{ "step": "wait", "us": 2000000 }],
      "effects": [{ "change": "unlink", "link": "watcher", "from": "actor", "event": "stopped_watching" }]
    },
    "help": {
      "who": "anyone",
      "starts": "act",
      "needs": [{ "need": "unlinked", "link": "helper", "end": "actor" }],
      "steps": [],
      "effects": [{ "change": "link", "link": "helper", "from": "actor", "event": "helping" }]
    },
    "stop_helping": {
      "who": { "link": "helper" },
      "starts": "act",
      "needs": [],
      "steps": [{ "step": "wait", "us": 2000000 }],
      "effects": [{ "change": "unlink", "link": "helper", "from": "actor", "event": "stopped_helping" }]
    }
  }
}"#;

/// The notice tied to the hall's lecture, 20 m east of the first walker.
pub(super) fn notice() -> Id {
    id(58)
}
pub(super) fn notice_at() -> Vec3 {
    Vec3::new(at1().x + 20_000_000, 0, at1().z)
}
/// The held post, 22 m east of the first walker.
pub(super) fn held_post() -> Id {
    id(59)
}
pub(super) fn held_post_at() -> Vec3 {
    Vec3::new(at1().x + 22_000_000, 0, at1().z + 2_000_000)
}
/// The notice tied to the held post.
pub(super) fn post_notice() -> Id {
    id(60)
}
pub(super) fn post_notice_at() -> Vec3 {
    Vec3::new(at1().x + 20_000_000, 0, at1().z + 4_000_000)
}
/// A notice tied to the ground: not a thing, so it ties nothing.
pub(super) fn ground_notice() -> Id {
    id(63)
}
pub(super) fn ground_notice_at() -> Vec3 {
    Vec3::new(at1().x + 20_000_000, 0, at1().z + 8_000_000)
}
/// Each notice's `place` link: its id, its type and its ends.
pub(super) fn links() -> Vec<(Id, &'static str, [Id; 2])> {
    vec![
        (id(61), "test:place", [notice(), hall_lecture()]),
        (id(62), "test:place", [post_notice(), held_post()]),
        (id(64), "test:place", [ground_notice(), ground()]),
    ]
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

/// The events `event` written at a body for `timed`'s end (field 5): `(body, thing, field 2, at)`.
fn at_bodies(store: &Mem, event: &str, timed: Id) -> Vec<(Id, Id, Value, Micros)> {
    logged(store)
        .into_iter()
        .flat_map(|e| {
            let (node, at) = (e.envelope.node, e.envelope.at);
            e.events
                .into_iter()
                .flatten()
                .filter(|ev| {
                    ev.name.as_str() == event && ev.fields.get(&5) == Some(&timed.to_value())
                })
                .map(move |ev| {
                    let thing = replica::effects::read_id(&ev.fields[&1]).unwrap();
                    (node, thing, ev.fields[&2].clone(), at)
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The bodies told their activity ended with `timed`'s time.
fn told(store: &Mem, timed: Id) -> Vec<(Id, Id, Value, Micros)> {
    at_bodies(store, "souls:activity-ended", timed)
        .into_iter()
        .filter(|t| t.2 == Value::Text(name("souls:entry-ended")))
        .collect()
}

/// The forms started under an intent `timed`'s end minted for one of `links`: `(body, how it ended)`.
fn exits(store: &Mem, timed: Id, links: &[Id]) -> Vec<(Id, Option<String>)> {
    let scopes: Vec<_> = links
        .iter()
        .map(|l| worldd::entry_ends::scope_of(timed, *l))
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

/// When each form started under an intent `timed`'s end minted for one of `links` began and ended (world µs).
fn spans(store: &Mem, timed: Id, links: &[Id]) -> Vec<(Micros, Option<Micros>)> {
    let scopes: Vec<_> = links
        .iter()
        .map(|l| worldd::entry_ends::scope_of(timed, *l))
        .collect();
    let mut out: Vec<(Id, Micros, Option<Micros>)> = Vec::new();
    for e in logged(store) {
        let Cause::Intent(intent) = e.envelope.cause else {
            continue;
        };
        if !scopes.contains(&intent.scope()) {
            continue;
        }
        for ev in e.events.iter().flatten() {
            match ev.name.as_str() {
                "souls:form-started" => out.push((intent, e.envelope.at, None)),
                "souls:form-ended" => {
                    if let Some(r) = out.iter_mut().find(|r| r.0 == intent) {
                        r.2 = Some(e.envelope.at);
                    }
                }
                _ => {}
            }
        }
    }
    out.into_iter().map(|(_, a, b)| (a, b)).collect()
}

/// `soul`'s link of `ty` on `thing`.
fn link_on(r: &Replica, thing: Id, ty: &str, soul: Id) -> Option<Id> {
    let t = r.tree();
    t.links_at(thing)
        .iter()
        .find_map(|e| (t.ty(e).as_str().ends_with(ty) && e.other == soul).then_some(e.link))
}

/// `node`'s field `n` on the replayed log.
fn field_of(r: &Replica, node: Id, n: u64) -> Option<Value> {
    let t = r.tree();
    t.handle(node)
        .and_then(|h| t.node(h))
        .and_then(|node| node.fields().get(&n).cloned())
}

/// `soul`'s `set_end` of `notice` at `end` (intent `n`), sent at the tick after `t` and run two seconds.
fn set_end(world: &answers::World, soul: Id, n: u64, notice: Id, end: Micros, t: i64) -> Ran {
    let post = intent_bytes(
        soul,
        n,
        "test:set_end",
        Some(notice),
        BTreeMap::from([(
            1,
            Value::Array(vec![Value::Array(vec![
                Value::Bytes(b"end".to_vec()),
                Value::Uint(end as u64),
            ])]),
        )]),
    );
    run_to(world, t + 2 * SECOND, Some((t + 1, post)))
}

#[test]
fn i7911_a_seated_listener_is_let_out_at_its_notices_end_across_a_restart_and_a_dancer_is_left_alone()
 {
    let (world, store, initial, _) = hall_world(
        "entry-end",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let attend = intent_bytes(
        w1(),
        1,
        "eden:attend",
        Some(hall_lecture()),
        seat(east_bench(), 1),
    );
    let (done, t, seated) = run_to(&world, 300, Some((1, attend)));
    assert!(matches!(done, Some(Ok(_))), "attended: {done:?}");
    assert_eq!(seated, vec![(w1(), east_bench())], "seated on the bench");
    let (done, t, _) = join_the_dance(&world, w2(), 1, t);
    assert!(matches!(done, Some(Ok(_))), "the second dances: {done:?}");
    let r = replay(&initial, &store);
    let listening = link_on(&r, hall_lecture(), "listener", w1()).expect("a listener");
    let dancing = link_on(&r, dance_floor(), "dancer", w2()).expect("a dancer");
    // The notice's end, ten seconds on.
    let end = at_tick(&store, t) + 10_000_000;
    let (done, t, _) = set_end(&world, w2(), 2, notice(), end, t);
    assert!(matches!(done, Some(Ok(_))), "the end is posted: {done:?}");
    let r = replay(&initial, &store);
    assert_eq!(field_of(&r, notice(), END), Some(Value::Uint(end as u64)));
    // The world restarts before the end.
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
    assert!(
        told(&store, notice()).is_empty(),
        "nothing ended before its time"
    );
    let mut t = now;
    let mut seated = Vec::new();
    while at_tick(&store, t) < end + 5_000_000 {
        (_, t, seated) = run_to(&world, t + SECOND, None);
    }
    let r = replay(&initial, &store);
    let told_now = told(&store, notice());
    let ran = exits(&store, notice(), &[listening, dancing]);
    println!("#7911 seated: end {end}; told {told_now:?}; exits {ran:?}; seated {seated:?}");
    assert!(
        told_now
            .iter()
            .any(|(b, th, _, at)| *b == w1() && *th == hall_lecture() && *at >= end),
        "the listener is told at its node"
    );
    assert!(
        r.tree().link(listening).is_none(),
        "the listener is released"
    );
    assert!(
        ran.iter()
            .any(|(b, how)| *b == w1() && how.as_deref().is_some_and(|h| h.contains("done"))),
        "let out by its own exit: {ran:?}"
    );
    assert!(
        seated.iter().all(|(b, _)| *b != w1()),
        "no longer seated: {seated:?}"
    );
    assert_eq!(
        parent(&r, w1()).0,
        Some(ground()),
        "standing where its seat let it out"
    );
    // The dance floor is tied to nothing: its dancer is not told and dances on.
    assert!(
        told_now.iter().all(|(b, ..)| *b != w2()),
        "the dancer is not told"
    );
    assert!(
        ran.iter().all(|(b, _)| *b != w2()),
        "the dancer is not let out"
    );
    assert!(r.tree().link(dancing).is_some(), "the dancer dances on");
    assert_eq!(
        field_of(&r, notice(), worldd::entry_ends::F_ENDED),
        Some(Value::Uint(end as u64)),
        "the end acted on is written"
    );
    // One who comes afterwards stays: the end is not acted on again.
    let attend = intent_bytes(
        w1(),
        2,
        "eden:attend",
        Some(hall_lecture()),
        seat(east_bench(), 1),
    );
    let (done, t, _) = run_to(&world, t + 300, Some((t + 1, attend)));
    assert!(matches!(done, Some(Ok(_))), "attends again: {done:?}");
    let (_, _, seated) = run_to(&world, t + 5 * SECOND, None);
    let r = replay(&initial, &store);
    assert_eq!(listeners(&r, hall_lecture()), 1, "the later listener stays");
    assert!(seated.contains(&(w1(), east_bench())), "{seated:?}");
    assert_eq!(
        told(&store, notice()).len(),
        told_now.len(),
        "told nothing more"
    );
    world.stop();
}

#[test]
fn i7911_a_refused_exit_is_told_by_name_and_the_end_is_written_after_a_minute_with_the_keeper_still_holding()
 {
    let (world, store, initial, _) = hall_world(
        "entry-end-refused",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let hold = intent_bytes(
        w1(),
        1,
        "test:take_hold",
        Some(held_post()),
        BTreeMap::new(),
    );
    let (done, t, _) = run_to(&world, 2 * SECOND, Some((1, hold)));
    assert!(matches!(done, Some(Ok(_))), "keeps the post: {done:?}");
    let r = replay(&initial, &store);
    let keeping = link_on(&r, held_post(), "keeper", w1()).expect("a keeper");
    let end = at_tick(&store, t) + 5_000_000;
    let (done, t, _) = set_end(&world, w2(), 1, post_notice(), end, t);
    assert!(matches!(done, Some(Ok(_))), "the end is posted: {done:?}");
    // Past the end: told, and told why it is not let out, by the refusal's name, once.
    let mut t = t;
    while at_tick(&store, t) < end + 10_000_000 {
        t = run_to(&world, t + SECOND, None).1;
    }
    let r = replay(&initial, &store);
    let refused = at_bodies(&store, "souls:not-released", post_notice());
    println!(
        "#7911 refused: end {end}; told {:?}; not released {refused:?}",
        told(&store, post_notice())
    );
    assert!(
        told(&store, post_notice())
            .iter()
            .any(|(b, th, ..)| *b == w1() && *th == held_post()),
        "the keeper is told"
    );
    assert_eq!(
        refused.len(),
        1,
        "told why once, though asked again: {refused:?}"
    );
    let (b, th, why, _) = &refused[0];
    assert_eq!((*b, *th), (w1(), held_post()));
    assert_ne!(
        why,
        &Value::Text(name("souls:still-held")),
        "the refusal's own name"
    );
    assert!(r.tree().link(keeping).is_some(), "it keeps its place");
    assert_eq!(
        field_of(&r, post_notice(), worldd::entry_ends::F_ENDED),
        None,
        "not yet written"
    );
    // A minute after the world first acted, the end is written and the keeper is told it still holds.
    while at_tick(&store, t) < end + 65_000_000 {
        t = run_to(&world, t + 5 * SECOND, None).1;
    }
    let r = replay(&initial, &store);
    let refused = at_bodies(&store, "souls:not-released", post_notice());
    println!("#7911 refused, a minute on: not released {refused:?}");
    assert_eq!(
        field_of(&r, post_notice(), worldd::entry_ends::F_ENDED),
        Some(Value::Uint(end as u64)),
        "the end is written"
    );
    assert_eq!(refused.len(), 2, "told again at the end's write");
    assert!(refused[1].3 >= end + 60_000_000, "a minute on");
    assert!(
        r.tree().link(keeping).is_some(),
        "nothing takes its role from it"
    );
    // Nothing more after the write.
    let (_, _, _) = run_to(&world, t + 10 * SECOND, None);
    assert_eq!(
        at_bodies(&store, "souls:not-released", post_notice()).len(),
        2
    );
    world.stop();
}

/// #8306: an exit refused once and let through when it is asked again, two seconds on, tells its Soul nothing but the
/// end: `souls:not-released` is for a member that is not let out.
#[test]
fn i8306_an_exit_refused_once_then_let_through_says_nothing_of_the_refusal() {
    let (world, store, initial, _) = hall_world(
        "entry-end-retry",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let ask = |soul, n, form: &str, t: i64| {
        let bytes = intent_bytes(soul, n, form, Some(held_post()), BTreeMap::new());
        run_to(&world, t + SECOND / 2, Some((t + 1, bytes)))
    };
    let (done, t, _) = ask(w1(), 1, "test:take_hold", 0);
    assert!(matches!(done, Some(Ok(_))), "keeps the post: {done:?}");
    let keeping =
        link_on(&replay(&initial, &store), held_post(), "keeper", w1()).expect("a keeper");
    let end = at_tick(&store, t) + 5_000_000;
    let (done, mut t, _) = set_end(&world, w2(), 2, post_notice(), end, t);
    assert!(matches!(done, Some(Ok(_))), "the end is posted: {done:?}");
    while at_tick(&store, t) < end + 500_000 {
        t = run_to(&world, t + 2, None).1;
    }
    let r = replay(&initial, &store);
    assert_eq!(told(&store, post_notice()).len(), 1, "the end is told");
    assert!(
        r.tree().link(keeping).is_some(),
        "the first ask was refused: the post is shut"
    );
    let (done, t, _) = ask(w2(), 3, "test:open_up", t);
    assert!(matches!(done, Some(Ok(_))), "opened: {done:?}");
    run_to(&world, t + 4 * SECOND, None);
    let r = replay(&initial, &store);
    assert!(r.tree().link(keeping).is_none(), "let out when asked again");
    let refused = at_bodies(&store, "souls:not-released", post_notice());
    assert!(refused.is_empty(), "told nothing of it: {refused:?}");
    world.stop();
}

#[test]
fn i7911_one_body_leaves_its_two_roles_one_after_the_other_and_a_notice_tied_to_the_ground_ends_nothing()
 {
    let (world, store, initial, _) = hall_world(
        "entry-end-two",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let watch = intent_bytes(w2(), 1, "test:watch", Some(held_post()), BTreeMap::new());
    let (done, t, _) = run_to(&world, 2 * SECOND, Some((1, watch)));
    assert!(matches!(done, Some(Ok(_))), "watches: {done:?}");
    let help = intent_bytes(w2(), 2, "test:help", Some(held_post()), BTreeMap::new());
    let (done, t, _) = run_to(&world, t + 2 * SECOND, Some((t + 1, help)));
    assert!(matches!(done, Some(Ok(_))), "helps too: {done:?}");
    let (done, t, _) = join_the_dance(&world, w1(), 1, t);
    assert!(matches!(done, Some(Ok(_))), "the other dances: {done:?}");
    let r = replay(&initial, &store);
    let watching = link_on(&r, held_post(), "watcher", w2()).expect("a watcher");
    let helping = link_on(&r, held_post(), "helper", w2()).expect("a helper");
    let dancing = link_on(&r, dance_floor(), "dancer", w1()).expect("a dancer");
    // Both ends at once: the post's, and the ground's, whose notice is tied to no thing.
    let end = at_tick(&store, t) + 5_000_000;
    let (done, t, _) = set_end(&world, w1(), 2, post_notice(), end, t);
    assert!(matches!(done, Some(Ok(_))), "the post's end: {done:?}");
    let (done, mut t, _) = set_end(&world, w1(), 3, ground_notice(), end, t);
    assert!(matches!(done, Some(Ok(_))), "the ground's end: {done:?}");
    while at_tick(&store, t) < end + 15_000_000 {
        t = run_to(&world, t + SECOND, None).1;
    }
    let r = replay(&initial, &store);
    let ran = spans(&store, post_notice(), &[watching, helping]);
    println!(
        "#7911 two roles: end {end}; exits {ran:?}; how {:?}",
        exits(&store, post_notice(), &[watching, helping])
    );
    assert_eq!(ran.len(), 2, "one exit for each role: {ran:?}");
    let (first, second) = (ran[0], ran[1]);
    assert!(
        first.1.is_some_and(|e| e <= second.0),
        "the second starts once the first has ended: {ran:?}"
    );
    assert!(second.1.is_some(), "and ends");
    assert!(
        at_bodies(&store, "souls:not-released", post_notice()).is_empty(),
        "neither was refused"
    );
    assert!(r.tree().link(watching).is_none() && r.tree().link(helping).is_none());
    assert_eq!(
        field_of(&r, post_notice(), worldd::entry_ends::F_ENDED),
        Some(Value::Uint(end as u64))
    );
    // The ground is no thing: its notice ends nothing, and the dancer on it dances on.
    assert!(
        told(&store, ground_notice()).is_empty(),
        "nobody is told by the ground's notice"
    );
    assert!(r.tree().link(dancing).is_some(), "the dancer dances on");
    assert_eq!(
        field_of(&r, ground_notice(), worldd::entry_ends::F_ENDED),
        None
    );
    world.stop();
}

/// #7943: a listener that rose off its seat and stands near the lecture (its link kept) is released at the notice's
/// end as a seated one is: told at its node, and let out by its role's own exit, which has nothing to rise from.
#[test]
fn i7943_a_listener_standing_near_is_released_at_its_notices_end() {
    let (world, store, initial, _) = hall_world(
        "entry-end-near",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let attend = intent_bytes(
        w1(),
        1,
        "eden:attend",
        Some(hall_lecture()),
        seat(east_bench(), 1),
    );
    let (done, t, _) = run_to(&world, 300, Some((1, attend)));
    assert!(matches!(done, Some(Ok(_))), "attended: {done:?}");
    let rise = intent_bytes(w1(), 2, "eden:rise", None, BTreeMap::new());
    let (risen, t, seated) = run_to(&world, t + 300, Some((t + 5, rise)));
    assert!(matches!(risen, Some(Ok(_))), "risen: {risen:?}");
    assert!(seated.is_empty(), "off its seat");
    let r = replay(&initial, &store);
    let listening = link_on(&r, hall_lecture(), "listener", w1()).expect("still a listener");
    let end = at_tick(&store, t) + 5_000_000;
    let (done, mut t, _) = set_end(&world, w2(), 3, notice(), end, t);
    assert!(matches!(done, Some(Ok(_))), "the end is posted: {done:?}");
    while at_tick(&store, t) < end + 5_000_000 {
        (_, t, _) = run_to(&world, t + SECOND, None);
    }
    let r = replay(&initial, &store);
    let told_now = told(&store, notice());
    let ran = exits(&store, notice(), &[listening]);
    println!("#7943 standing near at the end: told {told_now:?}; exits {ran:?}");
    assert!(
        told_now
            .iter()
            .any(|(b, th, ..)| *b == w1() && *th == hall_lecture()),
        "told at its node"
    );
    assert!(r.tree().link(listening).is_none(), "released");
    assert!(
        ran.iter()
            .any(|(b, how)| *b == w1() && how.as_deref().is_some_and(|h| h.contains("done"))),
        "let out by its own exit: {ran:?}"
    );
    world.stop();
}

/// #8306: a notice tied to Eden's dance floor (its own entry), with a DJ playing and a dancer: at the notice's end the
/// world lets both out by each role's own exit. The DJ's exit (`stop_playing`) is accepted while the music plays: a
/// leave is never refused because the thing is in use.
#[test]
fn i8306_a_dj_playing_and_a_dancer_are_both_let_out_at_the_end_of_a_notice_tied_to_the_floor() {
    let (world, store, initial, _) = hall_world_with(
        "entry-end-dance",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
        Some(false),
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let play = intent_bytes(
        w1(),
        1,
        "eden:play_the_deck",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, t, _) = run_to(&world, 900, Some((1, play)));
    assert!(matches!(done, Some(Ok(_))), "the DJ plays: {done:?}");
    let (done, t, _) = join_the_dance(&world, w2(), 1, t);
    assert!(matches!(done, Some(Ok(_))), "the second dances: {done:?}");
    let r = replay(&initial, &store);
    let djing = link_on(&r, dance_floor(), "dj", w1()).expect("a DJ");
    let dancing = link_on(&r, dance_floor(), "dancer", w2()).expect("a dancer");
    let end = at_tick(&store, t) + 5_000_000;
    let (done, t, _) = set_end(&world, w2(), 2, floor_notice(), end, t);
    assert!(matches!(done, Some(Ok(_))), "the end is posted: {done:?}");
    let mut t = t;
    while at_tick(&store, t) < end + 15_000_000 {
        t = run_to(&world, t + SECOND, None).1;
    }
    let r = replay(&initial, &store);
    let refused = at_bodies(&store, "souls:not-released", floor_notice());
    let ran = exits(&store, floor_notice(), &[djing, dancing]);
    println!(
        "#8306 dance: told {:?}; exits {ran:?}; not released {refused:?}",
        told(&store, floor_notice())
    );
    for b in [w1(), w2()] {
        assert!(
            told(&store, floor_notice())
                .iter()
                .any(|(x, th, ..)| *x == b && *th == dance_floor()),
            "each member is told"
        );
    }
    assert!(r.tree().link(dancing).is_none(), "the dancer is let out");
    assert!(refused.is_empty(), "no exit is refused: {refused:?}");
    assert!(r.tree().link(djing).is_none(), "the DJ is let out");
    // A client told of the end waits 3 s for this exit before it hands its agent a line that says to leave.
    let said = told(&store, floor_notice())[0].3;
    let out: Vec<_> = spans(&store, floor_notice(), &[djing, dancing])
        .into_iter()
        .map(|(_, ended)| ended.map(|at| at - said))
        .collect();
    println!("#8306 dance: out {out:?} us after they are told");
    assert!(
        out.len() == 2
            && out
                .iter()
                .all(|us| us.is_some_and(|us| us < 3_000_000)),
        "each is out within 3 s of being told: {out:?}"
    );
    assert_eq!(
        field_of(&r, floor_notice(), worldd::entry_ends::F_ENDED),
        Some(Value::Uint(end as u64)),
        "the end is written once nobody holds a role there"
    );
    world.stop();
}

/// #8306: a DJ's leave is accepted while another Soul uses the floor, from its deck or from no place at all, and the
/// music goes off with it. A DJ holds its role with no place when it also danced and then left with the dancer's leave:
/// its `stop_playing` holds nothing, so it is never refused `thing-reserved`. A DJ that steps off its deck by any other
/// act is the DJ no more from that tick, and the music stops.
#[test]
fn i8306_a_dj_leaves_from_its_deck_or_from_no_place_while_another_uses_the_floor() {
    let (world, store, initial, _) = hall_world_with(
        "dj-leave-busy",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
        Some(false),
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let ask = |soul, n, form: &str, t: i64, ticks: i64| {
        let on = (form != "eden:rise").then(dance_floor);
        let bytes = intent_bytes(soul, n, form, on, BTreeMap::new());
        run_to(&world, t + ticks, Some((t + 1, bytes)))
    };
    let holds = |role| link_on(&replay(&initial, &store), dance_floor(), role, w1()).is_some();
    let playing = || field_of(&replay(&initial, &store), dance_floor(), 28) == Some(Value::Uint(1));
    let placed = || parent(&replay(&initial, &store), w1()).0 == Some(dance_floor());
    // stepping off the deck by its own rise ends the DJ's role with its place, and the music
    let (done, t, _) = ask(w1(), 1, "eden:play_the_deck", 0, 900);
    assert!(matches!(done, Some(Ok(_))), "the DJ plays: {done:?}");
    assert!(holds("dj") && playing());
    let (done, mut t, _) = ask(w1(), 2, "eden:rise", t, 300);
    assert!(matches!(done, Some(Ok(_))), "stepped off: {done:?}");
    let (off, unlinked) = left_when(&initial, &store, w1(), dance_floor(), "dj");
    println!("#8306: stepped off at {off:?}, its role ended at {unlinked:?}");
    assert!(off.is_some() && off == unlinked, "in the same tick");
    assert!(!playing(), "no music with no DJ");
    let mut n = 3;
    let mut other = 1;
    // from the deck; then off it, its DJ's link kept: both roles held, whichever was taken first, the dancer's left
    for ways in [
        &["eden:play_the_deck"][..],
        &[
            "eden:play_the_deck",
            "eden:join_the_dance",
            "eden:leave_the_dance",
        ],
        &[
            "eden:join_the_dance",
            "eden:play_the_deck",
            "eden:leave_the_dance",
        ],
    ] {
        for form in ways {
            let (done, now, _) = ask(w1(), n, form, t, 900);
            assert!(matches!(done, Some(Ok(_))), "{form}: {done:?}");
            (n, t) = (n + 1, now);
        }
        assert!(holds("dj") && playing(), "{ways:?}: still the DJ");
        assert_eq!(placed(), ways.len() == 1, "{ways:?}: its place");
        // the second's join is under way: its run holds a place of the floor
        let (done, now, _) = ask(w2(), other, "eden:join_the_dance", t, SECOND);
        assert!(done.is_none(), "the join goes on: {done:?}");
        let (left, now, _) = ask(w1(), n, "eden:stop_playing", now, 2 * SECOND);
        println!("#8306: {ways:?}: the DJ leaves: {left:?}");
        assert!(matches!(left, Some(Ok(_))), "{ways:?}: accepted: {left:?}");
        assert!(
            !holds("dj") && !playing(),
            "{ways:?}: let out, the music off"
        );
        assert!(!placed(), "{ways:?}: off the floor");
        // the second finishes its turn and leaves
        let (_, now, _) = run_to(&world, now + 900, None);
        let (done, now, _) = ask(w2(), other + 1, "eden:leave_the_dance", now, 300);
        assert!(matches!(done, Some(Ok(_))), "the second leaves: {done:?}");
        (n, other, t) = (n + 1, other + 2, now);
    }
    world.stop();
}

/// #8315: a chess game in play ended by a notice tied to its table.
#[path = "chess_leave.rs"]
mod chess_leave;
