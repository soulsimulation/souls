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
