//! The opt-in that gives an activity's members their steps: test copies of an entry opt in before a shipped
//! entry does.
use super::*;

fn obj(v: &mut json::Value) -> &mut Vec<(String, json::Value)> {
    match v {
        json::Value::Obj(o) => o,
        _ => panic!("an object"),
    }
}
pub(super) fn set(v: &mut json::Value, key: &str, value: json::Value) {
    let o = obj(v);
    if let Some((_, old)) = o.iter_mut().find(|(k, _)| k == key) {
        *old = value;
    } else {
        o.push((key.into(), value));
    }
}

/// The entry opt-in is hashed state, like crew sizes. Test copies opt in before the shipped entry changes.
pub(super) fn work(e: &mut json::Value, mode: &str) {
    let field = json::parse(&format!(r#"{{"n":61,"type":"enum","values":["none","assembly","moves"],"default":"{mode}","audience":{{"rule":"everyone"}}}}"#)).unwrap();
    if e.get("state").is_none() {
        set(e, "state", json::Value::Obj(Vec::new()));
    }
    let state = &mut obj(e).iter_mut().find(|(k, _)| k == "state").unwrap().1;
    set(state, "member_steps", field);
}

/// Stop the test clock on the first admission tick, before a child can take the stock.
/// The parent marker, both joins and start commit together.
pub(super) fn at_child(w: &Seeded, parent: Id, seconds: u64) -> Id {
    use replica::effects::{Body, Change};
    use worldd::engine::steps::F_MEMBER_ACTIVITY;

    let from = world_tick(w);
    loop {
        if let Some(id) = logged(w).iter().flat_map(|p| &p.effects).find_map(|e| {
            let Body::Changes(cs) = &e.body else {
                return None;
            };
            cs.iter().find_map(|c| match &c.change {
                Change::Set {
                    node, field, to, ..
                } if *field == F_MEMBER_ACTIVITY && *to == parent.to_value() => Some(*node),
                _ => None,
            })
        }) {
            return id;
        }
        assert!(world_since(w, from) < Duration::from_secs(seconds));
        pass(w, Duration::from_micros(TICK_US as u64));
    }
}

pub(super) fn tracks(
    w: &Seeded,
    part: Id,
    by: (Actor, replica::effects::Cause),
) -> (Vec<String>, Id) {
    let mut phases = Vec::new();
    let mut last = None;
    for e in logged(w).iter().flat_map(|p| &p.effects) {
        for v in e.events.iter().flatten() {
            if v.name.as_str() != "souls:carry-track" || v.fields[&2] != part.to_value() {
                continue;
            }
            let Value::Text(n) = &v.fields[&3] else {
                panic!()
            };
            let word = n.as_str().strip_prefix("souls:").unwrap();
            if matches!(
                word,
                "lift" | "set-down" | "raise" | "raised" | "fit" | "fitted"
            ) {
                assert_eq!((e.envelope.actor, e.envelope.cause), by);
                let id = replica::effects::read_id(&v.fields[&1]).unwrap();
                if last.is_some() && word != "raise" {
                    assert_eq!(last, Some(id));
                }
                last = Some(id);
                phases.push(n.as_str().to_owned());
            }
        }
    }
    (phases, last.unwrap())
}
