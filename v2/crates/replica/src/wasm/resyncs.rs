//! #8471: [`edit_check`] keeps what it read of the copy's records by their hashes, and the kinds text it last read.
//! These checks change the copy between checks, by syncing it again from a small hand-made world, and compare each
//! verdict with the same check on a fresh copy of the same copy, which has read nothing before. Exported
//! only with the `vectors` feature; `v2/tools/ci.sh`'s `edit-check-resyncs` step runs it in Node.

use super::{WasmCopy, edit_check, id_text};
use crate::effects::Refusal;
use crate::encode::{Name, Value, encode};
use crate::ids::{Hash, Id, Purpose, Scope};
use crate::kinds::defined;
use crate::sync::Source;
use crate::world_model::parse_kinds;
use std::collections::{BTreeMap, BTreeSet};
use wasm_bindgen::prelude::wasm_bindgen;

/// A node of the hand-made world: its kind's full name, its parent, its fields, and the fields kept in records of
/// their own (big fields, key 0).
struct Node {
    kind: String,
    parent: Option<u64>,
    fields: BTreeMap<u64, Value>,
    big: BTreeMap<u64, Value>,
}

/// A world's nodes, sealed into records the way the copy reads them, with some records withheld.
#[derive(Default)]
struct World {
    nodes: BTreeMap<u64, Node>,
    records: BTreeMap<Vec<u8>, Vec<u8>>,
    root: Option<Vec<u8>>,
    withheld: BTreeSet<Vec<u8>>,
}

fn id(n: u64) -> Id {
    Id::new(Scope([0x5e; 16]), n).expect("a counter in range")
}

fn text(t: &str) -> Value {
    Value::Text(Name::new(t).expect("a name"))
}

impl World {
    fn put(&mut self, n: u64, kind: &str, parent: Option<u64>) {
        let node = Node {
            kind: kind.to_owned(),
            parent,
            fields: BTreeMap::new(),
            big: BTreeMap::new(),
        };
        self.nodes.insert(n, node);
    }

    fn keep(&mut self, record: Value) -> Vec<u8> {
        let bytes = encode(&record).expect("a record");
        let hash = Hash::of(Purpose::StatePrivate, &bytes).to_bytes();
        self.records.insert(hash.clone(), bytes);
        hash
    }

    /// Each node's record, children first, from the root down.
    fn seal(&mut self) {
        let root = self
            .nodes
            .iter()
            .find(|(_, x)| x.parent.is_none())
            .map(|(n, _)| *n);
        self.root = root.map(|r| self.sealed(r));
    }

    fn sealed(&mut self, n: u64) -> Vec<u8> {
        let below: Vec<u64> = self
            .nodes
            .iter()
            .filter(|(_, x)| x.parent == Some(n))
            .map(|(c, _)| *c)
            .collect();
        let children: Vec<Value> = below
            .into_iter()
            .map(|c| Value::Bytes(self.sealed(c)))
            .collect();
        let (kind, parent, fields, big) = {
            let x = &self.nodes[&n];
            (x.kind.clone(), x.parent, x.fields.clone(), x.big.clone())
        };
        let mut m = BTreeMap::from([
            (1, id(n).to_value()),
            (2, text(&kind)),
            (6, Value::Map(fields)),
        ]);
        if let Some(p) = parent {
            m.insert(3, id(p).to_value());
        }
        if !children.is_empty() {
            m.insert(10, Value::Array(children));
        }
        if !big.is_empty() {
            let bigs = big
                .into_iter()
                .map(|(f, v)| {
                    let h = self.keep(Value::Map(BTreeMap::from([(
                        6,
                        Value::Map(BTreeMap::from([(f, v)])),
                    )])));
                    Value::Array(vec![Value::Uint(f), Value::Bytes(h)])
                })
                .collect();
            m.insert(0, Value::Array(bigs));
        }
        self.keep(Value::Map(m))
    }

    /// The hash of the record that holds big field `field` of node `n`, as last sealed.
    fn big_record(&self, n: u64, field: u64) -> Vec<u8> {
        let v = self.nodes[&n].big[&field].clone();
        let bytes = encode(&Value::Map(BTreeMap::from([(
            6,
            Value::Map(BTreeMap::from([(field, v)])),
        )])))
        .expect("a record");
        Hash::of(Purpose::StatePrivate, &bytes).to_bytes()
    }

    /// The copy, synced again from the world as it is now.
    fn sync(&self, copy: &mut WasmCopy) {
        copy.copy.sync(&[id(0)], &mut Served(self)).expect("a sync");
    }
}

struct Served<'a>(&'a World);

impl Source for Served<'_> {
    fn hashes(&mut self, ids: &[Id]) -> Result<Vec<Option<Hash>>, Refusal> {
        let root = self.0.root.as_ref().expect("sealed");
        let bytes = &self.0.records[root];
        Ok(ids
            .iter()
            .map(|_| Some(Hash::of(Purpose::StatePrivate, bytes)))
            .collect())
    }

    fn records(&mut self, hashes: &[Vec<u8>]) -> Result<Vec<Vec<u8>>, Refusal> {
        Ok(hashes
            .iter()
            .map(|h| match self.0.withheld.contains(h) {
                true => Vec::new(),
                false => self.0.records.get(h).cloned().unwrap_or_default(),
            })
            .collect())
    }
}

/// One line for each check, `<stage> <batch> <kinds> <verdict's code> <same|DIFFERENT> <ok|WRONG: wanted ..>`: the
/// code is the long-lived copy's, `same` when a fresh copy's verdict is byte-identical, `ok` when it is the one the
/// stage expects.
#[wasm_bindgen(js_name = editCheckResyncs)]
pub fn edit_check_resyncs() -> String {
    let k1 = "{1: \"t:room\", 2: \"place\", 11: [\"t:box\"]}\n{1: \"t:box\", 2: \"thing\"}\n";
    let k2 = "{1: \"t:room\", 2: \"place\", 11: [\"t:box\"]}\n{1: \"t:lid\", 2: \"thing\"}\n";
    let pinned = parse_kinds(k1).expect("kinds text");
    let full = |plain: &str| {
        let at = format!("{plain}@");
        pinned
            .keys()
            .find(|k| k.starts_with(&at))
            .expect("pinned")
            .clone()
    };
    let (room, boxed) = (full("t:room"), full("t:box"));
    let own = format!("t:own@1220{}", "cd".repeat(32));
    let mut w = World::default();
    w.put(0, &room, None);
    // 1: a thing with a field of rows; 2 holds 3; 4 defines `own`, whose entry is a big field; 5 is an `own`.
    w.put(1, &boxed, Some(0));
    let rows = Value::Array(vec![Value::Array(vec![Value::Uint(1), Value::Uint(2)])]);
    w.nodes.get_mut(&1).expect("put").fields.insert(25, rows);
    w.put(2, &boxed, Some(0));
    w.put(3, &boxed, Some(2));
    w.put(4, &defined::kind().0, Some(0));
    let d = w.nodes.get_mut(&4).expect("put");
    d.fields.insert(defined::NAME, text(&own));
    d.big.insert(defined::ENTRY, Value::Bytes(vec![0xa0; 200]));
    w.put(5, &own, Some(0));
    w.seal();
    let (one, three, four, zero) = (
        id_text(id(1)),
        id_text(id(3)),
        id_text(id(4)),
        id_text(id(0)),
    );
    let batches: Vec<(&str, String)> = vec![
        (
            "rows-on-1",
            format!(r#"[{{"op":"rows","node":"{one}","field":25,"rows":[[3,4]]}}]"#),
        ),
        (
            "set-on-1",
            format!(r#"[{{"op":"set","node":"{one}","field":4,"value":7}}]"#),
        ),
        (
            "remove-2-then-set-3",
            format!(
                r#"[{{"op":"remove","node":"{}"}},{{"op":"set","node":"{three}","field":4,"value":7}}]"#,
                id_text(id(2))
            ),
        ),
        (
            "remove-the-definition",
            format!(r#"[{{"op":"remove","node":"{four}"}}]"#),
        ),
        (
            "place-a-box",
            format!(
                r#"[{{"op":"place","name":1,"kind":"{boxed}","in":"{zero}","at":[1000,0,1000],"fields":{{}}}}]"#
            ),
        ),
    ];
    let mut live = WasmCopy::default();
    let mut out = String::new();
    let code = |v: &str| {
        let at = v.find(r#""code":""#).map(|i| i + 8);
        at.and_then(|i| v[i..].split('"').next())
            .unwrap_or("ok")
            .to_owned()
    };
    let mut checks = |stage: &str,
                      w: &World,
                      live: &mut WasmCopy,
                      kinds: &[(&str, &str)],
                      want: &[(&str, &str)]| {
        w.sync(live);
        // Each check again on a fresh copy of the same copy, which has read nothing before.
        let fresh = |live: &WasmCopy, b: &str, k: &str| {
            let new = WasmCopy {
                copy: live.copy.clone(),
                ..WasmCopy::default()
            };
            edit_check(&new, b, k)
        };
        for (name, kinds_text) in kinds {
            for (batch, b) in &batches {
                let (got, again) = (edit_check(live, b, kinds_text), fresh(live, b, kinds_text));
                let wanted = want
                    .iter()
                    .find(|(n, _)| n == batch)
                    .map_or("ok", |(_, c)| *c);
                let wanted = if *name == "k2" && *batch == "place-a-box" {
                    "edit.kind-unknown"
                } else {
                    wanted
                };
                let c = code(&got);
                out.push_str(&format!(
                    "{stage} {batch} {name} {c} {} {}\n",
                    if got == again { "same" } else { "DIFFERENT" },
                    if c == wanted {
                        "ok".to_owned()
                    } else {
                        format!("WRONG: wanted {wanted}")
                    }
                ));
            }
        }
    };
    let all: &[(&str, &str)] = &[("none", ""), ("k1", k1), ("k2", k2), ("k1", k1)];
    let removed = [("remove-2-then-set-3", "edit.node-missing")];
    // The definition's entry is withheld at the first sync: it is no definition yet, so removing it leaves no thing
    // without its kind.
    w.withheld.insert(w.big_record(4, defined::ENTRY));
    checks("entry-withheld", &w, &mut live, all, &removed);
    // It arrives at the next sync, under the same hash, named by a new node with the same big field: the definition's
    // own record is as it was, and the thing of its kind is left, so the remove is refused.
    w.withheld.clear();
    w.put(6, &boxed, Some(0));
    let entry = w.nodes[&4].big[&defined::ENTRY].clone();
    w.nodes
        .get_mut(&6)
        .expect("put")
        .big
        .insert(defined::ENTRY, entry);
    w.seal();
    let in_use = [removed[0], ("remove-the-definition", "kind.in-use")];
    checks("entry-arrived", &w, &mut live, all, &in_use);
    // 1's record is replaced (its field of rows is now a number), under a new hash, as are its ancestors'.
    w.nodes
        .get_mut(&1)
        .expect("put")
        .fields
        .insert(25, Value::Uint(7));
    w.seal();
    let replaced = [in_use[0], in_use[1], ("rows-on-1", "edit.rows")];
    checks("record-replaced", &w, &mut live, all, &replaced);
    // 1 is removed: a batch that names it names a node that is not here.
    w.nodes.remove(&1);
    w.seal();
    let gone = [
        in_use[0],
        in_use[1],
        ("rows-on-1", "edit.node-missing"),
        ("set-on-1", "edit.node-missing"),
    ];
    checks("node-removed", &w, &mut live, all, &gone);
    out
}
