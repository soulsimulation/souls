//! A kind whose record declares `geometry.floors` and no `geometry.solids_mm` keeps a walk box from its bounds where
//! its floors do not cover them (#6000, found in #5916 part b): its deck is open, its walls are not walked through.
//! A kind that declares a stair and no boxes (a stair flight) is still walked by its ways and gets no box
//! (`buildsafe::stand_as_kinds`).

use std::collections::{BTreeMap, BTreeSet};

use replica::edit::{Edit, Op, Ref, Spot};
use replica::effects::Actor;
use replica::encode::{Name, Value};
use replica::ids::{Id, Scope};
use replica::pose::{Quat, Support, Vec3};
use replica::rules::json;
use replica::world_model::Audience;
use sim::ground::scene::F_SOLIDS;

/// The fields a thing of `record` is placed with.
fn placed(record: &str) -> BTreeMap<u64, Value> {
    let entries = json::parse(&format!(r#"{{"h6000:stage": {record}}}"#)).unwrap();
    let id = Id::new(Scope([0x60; 16]), 1).unwrap();
    let mut edit = Edit {
        intent: id,
        actor: Actor::Creator(id),
        planned: 0,
        ops: vec![Op::Place {
            name: 1,
            kind: Name::new("h6000:stage").unwrap(),
            parent: Ref::Node(id),
            at: Spot {
                slot: None,
                position: Vec3::new(0, 0, 0),
                orientation: Quat::IDENTITY,
                support: Support::None,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }],
        claim: None,
    };
    worldd::buildsafe::stand_as_kinds(
        &mut edit,
        &entries,
        &sim::structure::Structure::default(),
        &BTreeSet::new(),
    );
    match edit.ops.remove(0) {
        Op::Place { fields, .. } => fields,
        _ => unreachable!(),
    }
}

/// Field 12's rows, `[cx, cz, hx, hz, yaw, y0, y1]` mm.
fn rows(fields: &BTreeMap<u64, Value>) -> Vec<[i64; 7]> {
    let Some(Value::Array(rows)) = fields.get(&F_SOLIDS) else {
        return Vec::new();
    };
    rows.iter()
        .map(|r| {
            let Value::Array(r) = r else { panic!("a row") };
            let n: Vec<i64> = r
                .iter()
                .map(|v| match v {
                    Value::Uint(u) => *u as i64,
                    Value::Nint(n) => -1 - *n as i64,
                    _ => panic!("a whole number"),
                })
                .collect();
            n.try_into().unwrap()
        })
        .collect()
}

#[test]
fn a_kind_with_floors_and_no_solids_mm_keeps_its_walls() {
    // A stage 4 m by 3 m, 2.5 m high, as its bounds alone: one box.
    let bounds = r#"{"format": "souls-entry/1", "kind": "h6000:stage", "owner": "thing",
        "geometry": {"bounds_mm": [4000, 2500, 3000]}}"#;
    assert_eq!(rows(&placed(bounds)), vec![[0, 0, 2000, 1500, 0, 0, 2500]]);
    // The same stage with its deck top as a floor over z -900..1500: the 0.6 m strip behind it (its back wall, z
    // -1500..-900) stays a box of the full height, and the deck is left open to its floor.
    let floors = r#"{"format": "souls-entry/1", "kind": "h6000:stage", "owner": "thing",
        "geometry": {"bounds_mm": [4000, 2500, 3000],
                     "floors": [{"top_mm": 300, "size_mm": [4000, 2400], "at_mm": [0, 300]}]}}"#;
    assert_eq!(
        rows(&placed(floors)),
        vec![[0, -1200, 2000, 300, 0, 0, 2500]]
    );
}

#[test]
fn a_floor_in_the_middle_leaves_a_ring_of_boxes() {
    // A 1 m floor in the middle of a 3 m square: the box round it is the strips in front, behind and either side.
    let ring = r#"{"format": "souls-entry/1", "kind": "h6000:stage", "owner": "thing",
        "geometry": {"bounds_mm": [3000, 1000, 3000],
                     "floors": [{"top_mm": 900, "size_mm": [1000, 1000]}]}}"#;
    assert_eq!(
        rows(&placed(ring)),
        vec![
            [0, -1000, 1500, 500, 0, 0, 1000],
            [-1000, 0, 500, 500, 0, 0, 1000],
            [1000, 0, 500, 500, 0, 0, 1000],
            [0, 1000, 1500, 500, 0, 0, 1000],
        ]
    );
    // A floor over the whole outline (and past it) leaves no box.
    let whole = r#"{"format": "souls-entry/1", "kind": "h6000:stage", "owner": "thing",
        "geometry": {"bounds_mm": [3000, 1000, 3000],
                     "floors": [{"top_mm": 900, "size_mm": [4000, 4000]}]}}"#;
    assert!(!placed(whole).contains_key(&F_SOLIDS));
}

#[test]
fn a_stair_flight_with_no_solids_mm_is_still_walked_by_its_ways() {
    // `mars:test_stair_flight`'s geometry: a stair and its landing, no boxes of its own.
    let flight = r#"{"format": "souls-entry/1", "kind": "h6000:stage", "owner": "thing",
        "geometry": {"bounds_mm": [2500, 2010, 900],
                     "stairs": [{"from_mm": [-1250, 0], "to_mm": [1250, 0], "bottom_mm": 0, "top_mm": 2010,
                                 "width_mm": 900}],
                     "floors": [{"top_mm": 2010, "size_mm": [500, 900], "at_mm": [1500, 0]}]}}"#;
    assert!(!placed(flight).contains_key(&F_SOLIDS));
}
