//! A path or area thing placed along its line or over its outline (`god place eden:footpath --path …`) gets no walk box
//! from its kind's bounds (#6732): its node stands at the frame's origin and its shape is its line or outline in the
//! world's frame, so a bounds box stood at the world's origin and buried a Soul standing there, however far away the
//! path ran (`edit.would-bury`). The same kind placed at a point keeps its box, so it still buries what it lands on
//! (`buildsafe::stand_as_kinds`).

use std::collections::{BTreeMap, BTreeSet};

use replica::edit::{Edit, Op, Ref, Spot};
use replica::effects::Actor;
use replica::encode::{Name, Value};
use replica::ids::{Id, Scope};
use replica::pose::{Quat, Support, Vec3};
use replica::rules::json;
use replica::world_model::Audience;
use sim::ground::scene::{F_LINE, F_LINE_WIDTH, F_OUTLINE, F_SOLIDS};

/// A path's kind as its record has it: a place 4 m by 4 m, 100 mm high (`content/kinds/places/footpath.json`'s
/// bounds), and a thing kind with bounds (a hedge's).
const PATH: &str = r#"{"format": "souls-entry/1", "kind": "h6732:path", "owner": "place",
    "geometry": {"bounds_mm": [4000, 100, 4000]}}"#;
const HEDGE: &str = r#"{"format": "souls-entry/1", "kind": "h6732:path", "owner": "thing",
    "geometry": {"bounds_mm": [3000, 1200, 800]}}"#;

/// The fields a thing of `record` placed at the origin with `fields` is given.
fn placed(record: &str, fields: BTreeMap<u64, Value>) -> BTreeMap<u64, Value> {
    let entries = json::parse(&format!(r#"{{"h6732:path": {record}}}"#)).unwrap();
    let id = Id::new(Scope([0x67; 16]), 1).unwrap();
    let mut edit = Edit {
        intent: id,
        actor: Actor::Creator(id),
        planned: 0,
        ops: vec![Op::Place {
            name: 1,
            kind: Name::new("h6732:path").unwrap(),
            parent: Ref::Node(id),
            at: Spot {
                slot: None,
                position: Vec3::new(0, 0, 0),
                orientation: Quat::IDENTITY,
                support: Support::None,
            },
            audience: Audience::Everyone,
            fields,
        }],
        claim: None,
    };
    worldd::buildsafe::stand_as_kinds(
        &mut edit,
        &entries,
        &sim::structure::Structure::default(),
        &BTreeSet::new(),
    )
    .unwrap();
    match edit.ops.remove(0) {
        Op::Place { fields, .. } => fields,
        _ => unreachable!(),
    }
}

/// Points, whole mm, as the client writes a line or an outline.
fn ring(points: &[[i64; 2]]) -> Value {
    Value::Array(
        points
            .iter()
            .map(|p| Value::Array(p.iter().map(|&v| int(v)).collect()))
            .collect(),
    )
}

fn int(v: i64) -> Value {
    if v < 0 {
        Value::Nint((-1 - v) as u64)
    } else {
        Value::Uint(v as u64)
    }
}

#[test]
fn a_path_along_its_line_gets_no_box_at_the_origin() {
    // `god place eden:footpath --path '[[100,100],[130,100]]' --width 2`: 100 m from the origin, where a Soul stands.
    let line = BTreeMap::from([
        (F_LINE, ring(&[[100_000, 100_000], [130_000, 100_000]])),
        (F_LINE_WIDTH, Value::Uint(2_000)),
        (
            F_OUTLINE,
            ring(&[
                [100_000, 99_000],
                [130_000, 99_000],
                [130_000, 101_000],
                [100_000, 101_000],
            ]),
        ),
    ]);
    for record in [PATH, HEDGE] {
        assert!(
            !placed(record, line.clone()).contains_key(&F_SOLIDS),
            "{record}"
        );
    }
    // An area (`--rect`, `--area`): its outline alone.
    let area = BTreeMap::from([(
        F_OUTLINE,
        ring(&[[100_000, 100_000], [106_000, 100_000], [106_000, 106_000]]),
    )]);
    assert!(!placed(HEDGE, area).contains_key(&F_SOLIDS));
}

#[test]
fn the_same_kind_placed_at_a_point_keeps_its_box() {
    // A thing at a point is its bounds where it stands: a Soul there is still buried (`edit.would-bury`).
    assert!(placed(HEDGE, BTreeMap::new()).contains_key(&F_SOLIDS));
}
