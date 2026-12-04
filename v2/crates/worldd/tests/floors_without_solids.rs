//! A HAZARD (#6000), shown as it stands today (#5916 part b finding 2), not a rule to keep: a kind whose record declares
//! `geometry.floors` and no `geometry.solids_mm` is placed with no walk box at all (`buildsafe::stand_as_kinds`, "a kind
//! that declares ways and no boxes of its own"). That suits a stair flight or a sheet, but a model's measured tops
//! written into a record that way would leave its walls, posts and rails walked through. When the hazard is fixed,
//! this test changes with it.

use std::collections::{BTreeMap, BTreeSet};

use replica::edit::{Edit, Op, Ref, Spot};
use replica::effects::Actor;
use replica::encode::Name;
use replica::ids::{Id, Scope};
use replica::pose::{Quat, Support, Vec3};
use replica::rules::json;
use replica::world_model::Audience;
use sim::ground::scene::F_SOLIDS;

/// The fields a thing of `record` is placed with.
fn placed(record: &str) -> BTreeMap<u64, replica::encode::Value> {
    let entries = json::parse(&format!(r#"{{"h5916:stage": {record}}}"#)).unwrap();
    let id = Id::new(Scope([0x59; 16]), 1).unwrap();
    let mut edit = Edit {
        intent: id,
        actor: Actor::Creator(id),
        planned: 0,
        ops: vec![Op::Place {
            name: 1,
            kind: Name::new("h5916:stage").unwrap(),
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

#[test]
fn hazard_a_kind_with_floors_and_no_solids_mm_is_placed_with_no_walk_box() {
    // A stage 4 m by 3 m, 2.5 m high (a back wall), as its bounds alone: walked round as one box.
    let bounds = r#"{"format": "souls-entry/1", "kind": "h5916:stage", "owner": "thing",
        "geometry": {"bounds_mm": [4000, 2500, 3000]}}"#;
    assert!(
        placed(bounds).contains_key(&F_SOLIDS),
        "the bounds give a box"
    );
    // The same stage with its measured deck top as a floor: no box at all, so its 2.5 m wall is walked through.
    let floors = r#"{"format": "souls-entry/1", "kind": "h5916:stage", "owner": "thing",
        "geometry": {"bounds_mm": [4000, 2500, 3000],
                     "floors": [{"top_mm": 300, "size_mm": [4000, 2400], "at_mm": [0, 300]}]}}"#;
    assert!(
        !placed(floors).contains_key(&F_SOLIDS),
        "HAZARD (#6000): floors without solids_mm drop the walk box; if this now fails, the hazard is fixed"
    );
}
