//! #6372 A1 on the engine: a thing that grows by world timers, as a planter does (`sow` arms `sprout`, `sprout` arms
//! `leaf`), and whose `water` arms its growth steps with `keep_pending`. Sown and watered every 20 s, it sprouts 24 s
//! after sowing and is leafy 24 s later: watering never moves a pending step. The same entry without the key, the
//! replacing timers of before, is held at its first stage. The times are a planter's day as a second.
use super::*;
use worldd::acts::{Acts, Args, intent, library};

/// The test kind's growth stage (field 28): 0 bare, 1 seed, 2 sprout, 3 leafy.
fn stage(r: &Replica) -> Option<Value> {
    let t = r.tree();
    t.handle(vessel())
        .and_then(|h| t.node(h))
        .and_then(|n| n.fields().get(&28).cloned())
}

/// The planter's growth, a day a second. `KEEP` is replaced by the water timers' `keep_pending` (or nothing).
const GROWS: &str = r#"{ "format": "souls-entry/1", "kind": "test:vessel", "owner": "thing",
  "state": { "stage": { "n": 28, "type": "int", "unit": "count", "default": 0, "min": 0, "max": 3,
    "audience": { "rule": "everyone" } } },
  "forms": {
    "sow": { "who": "anyone", "starts": "act", "needs": [{ "need": "state", "field": "stage", "is": 0 }], "steps": [],
      "effects": [{ "change": "set", "field": "stage", "to": 1, "event": "sown" },
        { "change": "timer", "form": "sprout", "after_us": 24000000, "event": "sprout_due" }] },
    "water": { "who": "anyone", "starts": "act", "needs": [], "steps": [],
      "effects": [{ "change": "timer", "form": "sprout", "after_us": 24000000KEEP, "event": "sprout_due" },
        { "change": "timer", "form": "leaf", "after_us": 24000000KEEP, "event": "leaf_due" }] },
    "sprout": { "who": "world", "starts": "timer", "needs": [{ "need": "state", "field": "stage", "is": 1 }], "steps": [],
      "effects": [{ "change": "set", "field": "stage", "to": 2, "event": "sprouted" },
        { "change": "timer", "form": "leaf", "after_us": 24000000, "event": "leaf_due" }] },
    "leaf": { "who": "world", "starts": "timer", "needs": [{ "need": "state", "field": "stage", "is": 2 }], "steps": [],
      "effects": [{ "change": "set", "field": "stage", "to": 3, "event": "leafed" }] } } }"#;

/// Sows at 1 s, waters at 2, 21, 41 and 61 s (a planter's hours 0, 20, 40, 60), and reads the stage at 26 s and 50 s,
/// just after the sprout and leaf steps fall due when nothing moved them.
fn grow(keep: &str) -> (Option<Value>, Option<Value>) {
    let entry = parse(&GROWS.replace("KEEP", keep)).unwrap();
    let mut r = world();
    let mut b = bodies().expect("the bodies");
    let mut acts = Acts::new(
        Json::Obj(vec![(VESSEL.into(), entry)]),
        library().expect("the moves"),
        header(ground()),
        Scope([0x63; 16]),
    );
    let (mut now, mut tick, mut n) = (1_000_000_i64, 0u64, 0u64);
    b.begin(now);
    let mut seen = Vec::new();
    for (until, form) in [
        (1_000_000, Some("sow")),
        (2_000_000, Some("water")),
        (21_000_000, Some("water")),
        (26_000_000, None),
        (41_000_000, Some("water")),
        (50_000_000, None),
        (61_000_000, Some("water")),
        (62_000_000, None),
    ] {
        while now < until {
            now += 50_000;
            tick += 1;
            let _ = b.step(now);
            acts.tick(r.tree(), Some(&mut b), tick, now);
            let mut out = acts.out();
            for (k, e) in out.iter_mut().enumerate() {
                e.envelope.sequence = r.version() + k as u64;
            }
            if !out.is_empty() {
                let part = sim::commit::write(&mut r, &out).expect("the forms' entries commit");
                for e in &part.effects {
                    acts.forms.logged(e);
                }
            }
            let _ = acts.ended();
            acts.fired.clear();
        }
        let Some(form) = form else {
            seen.push(stage(&r));
            continue;
        };
        n += 1;
        let ask = intent(
            id(9200 + n),
            now + 60_000_000,
            Actor::Soul(w1()),
            form.as_bytes(),
        );
        let started = acts.start(
            r.tree(),
            Some(&mut b),
            w1(),
            &[(vessel(), form.to_owned())],
            &Args::default(),
            ask,
            tick,
            now,
        );
        assert!(
            matches!(started, Ok(sim::forms::Asked::Started(_))),
            "{form} at {now}: {started:?}"
        );
    }
    println!(
        "keep {keep:?}: stage at 26 s {:?}, at 50 s {:?}, pending {:?}",
        seen[0],
        seen[1],
        r.tree().timers().values().collect::<Vec<_>>()
    );
    (seen[0].clone(), seen[1].clone())
}

#[test]
fn i6372_a_thing_watered_every_20_s_sprouts_and_leafs_on_time() {
    assert_eq!(
        grow(r#", "keep_pending": true"#),
        (Some(Value::Uint(2)), Some(Value::Uint(3))),
        "sprout 24 s after sowing, leafy 24 s later"
    );
    assert_eq!(
        grow(""),
        (Some(Value::Uint(1)), Some(Value::Uint(1))),
        "replacing timers hold it at seed"
    );
}
