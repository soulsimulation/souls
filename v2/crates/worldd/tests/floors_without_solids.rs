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
    placing(record).unwrap()
}

/// [`placed`], or the place's refusal.
fn placing(record: &str) -> Result<BTreeMap<u64, Value>, replica::edit::Refused> {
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
    )?;
    match edit.ops.remove(0) {
        Op::Place { fields, .. } => Ok(fields),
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

#[test]
fn a_load_lower_than_a_step_keeps_its_bounds_box() {
    // #6022: a beam 102 mm high, carried by two at its grips. Its kind gives no walk outline (it is walked over where
    // it lies), so it gets its bounds box, which the ground judges where it rests: seated at a body's height in a bay,
    // walkers go round it.
    let beam = r#"{"format": "souls-entry/1", "kind": "h6000:stage", "owner": "thing",
        "points": {"a": {"role": "grip", "at_mm": [0, 51, -1000]}, "b": {"role": "grip", "at_mm": [0, 51, 1000]}},
        "geometry": {"bounds_mm": [51, 102, 2743]}}"#;
    assert_eq!(rows(&placed(beam)), vec![[0, 0, 25, 1371, 0, 0, 102]]);
    // Bounds it cannot read refuse the place by name, never a place with no box.
    let unread = r#"{"format": "souls-entry/1", "kind": "h6000:stage", "owner": "thing",
        "points": {"a": {"role": "grip", "at_mm": [0, 51, -1000]}, "b": {"role": "grip", "at_mm": [0, 51, 1000]}},
        "geometry": {"bounds_mm": [51, 102, 1000001]}}"#;
    let refused = placing(unread).unwrap_err();
    assert_eq!((refused.name, refused.op), ("part.geometry", Some(0)));
}

#[test]
fn a_carried_stair_flight_rests_with_no_box_at_start_up_too() {
    // #7101: the rule a placement reads is the one a world's start-up and a creator's load read
    // (`buildsafe::rests_unboxed`). A stair flight two carry by its grips is a load, and its bounds box would stand over
    // its own stair (in the deck bay's served world, a walker beside the flight stopped short of it); a beam lying
    // under a step keeps its box, unless it is placed along a line.
    let entry = |geometry: &str| {
        json::parse(&format!(
            r#"{{"format": "souls-entry/1", "kind": "h7101:load", "owner": "thing",
                "points": {{"a": {{"role": "grip", "at_mm": [-1000, 51, 0]}}, "b": {{"role": "grip", "at_mm": [1000, 51, 0]}}}},
                "geometry": {geometry}}}"#
        ))
        .unwrap()
    };
    let flight = entry(
        r#"{"bounds_mm": [2500, 2010, 900],
            "stairs": [{"from_mm": [-1250, 0], "to_mm": [1250, 0], "bottom_mm": 0, "top_mm": 2010, "width_mm": 900}]}"#,
    );
    let beam = entry(r#"{"bounds_mm": [2743, 102, 51]}"#);
    assert!(
        sim::activity::carry::Load::of(&flight).is_ok(),
        "the flight is a load"
    );
    let none = sim::structure::Structure::default();
    let (bare, lined) = (
        BTreeMap::new(),
        BTreeMap::from([(sim::ground::scene::F_LINE, Value::Array(Vec::new()))]),
    );
    assert!(worldd::buildsafe::rests_unboxed(&flight, &bare, &none));
    assert!(!worldd::buildsafe::rests_unboxed(&beam, &bare, &none));
    assert!(worldd::buildsafe::rests_unboxed(&beam, &lined, &none));
}
