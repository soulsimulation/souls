//! #5521: a stored held box is chosen at the thing's actual world turn. Synthetic geometry only.

use std::collections::BTreeMap;

use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, schema_hash,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Purpose, Scope};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::tree::Tree;
use replica::world_model::Audience;
use sim::ground::scene::{F_SOLIDS, Solid, solids_under};

// Reserved by the approved design; literal until the production field is introduced.
const F_HELD_BOX: u64 = 152;
const MM: i64 = 1000;

fn id(n: u64) -> Id {
    Id::new(Scope([0x55; 16]), n).unwrap()
}
fn name(s: &str) -> Name {
    Name::new(&format!("{s}@1220{}", "55".repeat(32))).unwrap()
}
fn integer(n: i64) -> Value {
    if n >= 0 {
        Value::Uint(n as u64)
    } else {
        Value::Nint((-1 - n) as u64)
    }
}
fn row(ns: &[i64]) -> Value {
    Value::Array(ns.iter().copied().map(integer).collect())
}

fn header() -> Header {
    Header::read(
        &encode(&Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"held-box-readers/1").to_bytes()),
            ),
            (2, Value::Bytes(schema_hash().to_bytes())),
            (3, Value::Bytes(id(1).scope().0.to_vec())),
            (4, id(1).to_value()),
            (5, Value::Uint(0)),
            (6, Value::Array(vec![Value::Text(name("test:load"))])),
            (7, Value::Array(vec![])),
        ])))
        .unwrap(),
    )
    .unwrap()
}

fn fixture(local: Quat, parent_turn: Quat, held: bool, upright: bool) -> Tree {
    let h = header();
    let mut tree = Tree::start(id(1), name("test:ground"));
    let mut fields = BTreeMap::new();
    if upright {
        fields.insert(
            F_SOLIDS,
            Value::Array(vec![row(&[0, 0, 100, 150, 0, 0, 1200])]),
        );
    }
    if held {
        // Centre, then half axes: a 2000 × 600 × 1000 mm box centred on its origin.
        fields.insert(
            F_HELD_BOX,
            row(&[0, 0, 0, 1000, 0, 0, 0, 300, 0, 0, 0, 500]),
        );
    }
    let create = |node, parent, position, orientation, fields| ChangeRec {
        change: Change::Create {
            node,
            kind: name("test:load"),
            pose: Pose {
                frame: Frame {
                    node: parent,
                    slot: None,
                },
                position,
                orientation,
                support: Support::Surface {
                    surface: parent,
                    height: position.y,
                },
            },
            audience: Audience::Everyone,
            fields,
        },
        rest: Rest::new(),
    };
    let effect = Effect {
        envelope: Envelope {
            sequence: 0,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: id(1),
        },
        body: Body::Changes(vec![
            create(
                id(2),
                id(1),
                Vec3::new(0, 1000 * MM, 0),
                parent_turn,
                BTreeMap::new(),
            ),
            create(id(3), id(2), Vec3::ZERO, local, fields),
        ]),
        events: None,
        rest: Rest::new(),
    };
    let p = Part::read(
        &encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(h.hash().to_bytes())),
            (2, Value::Array(vec![effect.to_value()])),
        ])))
        .unwrap(),
    )
    .unwrap();
    tree.apply(&h, &p).unwrap();
    tree
}

fn boxes(tree: &Tree) -> Vec<Solid> {
    solids_under(
        tree,
        tree.handle(id(3)).unwrap(),
        tree.handle(id(1)).unwrap(),
    )
    .unwrap()
}

fn signature(boxes: &[Solid]) -> Vec<([[i64; 2]; 4], i64, i64)> {
    boxes.iter().map(|b| (b.ring, b.y0, b.y1)).collect()
}

#[test]
fn level_and_yaw_only_loads_keep_their_field_12_bytes() {
    for yaw in [0, 37_000, 90_000] {
        let q = Quat::from_yaw_mdeg(yaw).unwrap();
        let before = boxes(&fixture(q, Quat::IDENTITY, false, true));
        let with_held = boxes(&fixture(q, Quat::IDENTITY, true, true));
        assert_eq!(signature(&before), signature(&with_held), "yaw {yaw}");
        assert_eq!((before[0].y0, before[0].y1), (1_000_000, 2_200_000));
    }
}

fn quarter_roll() -> Quat {
    let [w, _, y, _] = Quat::from_yaw_mdeg(90_000).unwrap().parts();
    Quat::new(w, 0, 0, y).unwrap()
}

fn check_lying(tree: &Tree, yaw: i64) {
    let got = boxes(tree);
    assert_eq!(got.len(), 1, "the tilted held box replaces the upright box");
    // A 90° roll makes the 2000 mm length vertical and the 600 mm thickness horizontal.
    assert_eq!(
        (got[0].y0, got[0].y1),
        (0, 2_000_000),
        "held box's actual vertical band"
    );
    let turn = Quat::from_yaw_mdeg(yaw).unwrap();
    let expected: Vec<_> = [(-300, -500), (300, -500), (300, 500), (-300, 500)]
        .map(|(x, z)| turn.rotate(Vec3::new(x * MM, 0, z * MM)).unwrap())
        .into_iter()
        .map(|p| [p.x, p.z])
        .collect();
    for point in expected {
        assert!(
            got[0].ring.contains(&point),
            "missing held-box corner {point:?}: {:?}",
            got[0].ring
        );
    }
}

#[test]
fn a_tilted_load_uses_its_held_box_at_each_yaw() {
    for yaw in [0, 37_000, 90_000] {
        let q = Quat::from_yaw_mdeg(yaw)
            .unwrap()
            .then(quarter_roll())
            .unwrap();
        check_lying(&fixture(q, Quat::IDENTITY, true, true), yaw);
    }
}

#[test]
fn a_parent_turn_also_selects_the_held_box() {
    check_lying(&fixture(Quat::IDENTITY, quarter_roll(), true, true), 0);
}

#[test]
fn a_tilted_held_box_blocks_even_without_field_12() {
    check_lying(&fixture(quarter_roll(), Quat::IDENTITY, true, false), 0);
}

#[test]
fn selecting_a_walk_goal_uses_the_same_held_footprint() {
    let tree = fixture(quarter_roll(), Quat::IDENTITY, true, true);
    // From 1 m east, the nearest edge is x=300 mm: a 700 mm gap, not the upright box's edge.
    let gap = replica::select::gap(&tree, id(3), id(1), Vec3::new(1_000_000, 0, 0)).unwrap();
    assert_eq!(
        gap, 700_000,
        "walk goals use the held box selected by actual turn"
    );
}

#[test]
fn tilt_is_one_world_pose_test_and_preserves_exact_yaw() {
    use replica::kinds::solid::tilted;
    for yaw in [0, 37_000, 90_000, 180_000, 270_000] {
        let turn = Quat::from_yaw_mdeg(yaw).unwrap();
        let bytes = turn.parts();
        assert!(!tilted(turn).unwrap());
        assert_eq!(turn.parts(), bytes);
        assert!(tilted(turn.then(quarter_roll()).unwrap()).unwrap());
    }
    // The threshold is 1/1024 of a unit, not a rounded millimetre or a kind-name special case.
    for (mdeg, expected) in [(50, false), (60, true), (180_000, true)] {
        let [w, _, y, _] = Quat::from_yaw_mdeg(mdeg).unwrap().parts();
        assert_eq!(tilted(Quat::new(w, 0, 0, y).unwrap()).unwrap(), expected);
        assert_eq!(tilted(Quat::new(w, y, 0, 0).unwrap()).unwrap(), expected);
    }
}
