//! Ordinary field-12 posed geometry, extracted from the approved #5521/#5583 reader work.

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
            (
                6,
                Value::Array(vec![
                    Value::Text(name("test:load")),
                    Value::Text(name("eden:floor")),
                ]),
            ),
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

fn changes(tree: &mut Tree, changes: Vec<Change>) -> Part {
    let effects = changes
        .into_iter()
        .enumerate()
        .map(|(i, change)| {
            let node = match &change {
                Change::Set { node, .. } | Change::Reparent { node, .. } => *node,
                Change::Create { pose, .. } => pose.frame.node,
                Change::Link { ends, .. } => ends[0],
                _ => id(1),
            };
            Effect {
                envelope: Envelope {
                    sequence: tree.next() + i as u64,
                    at: 1,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node,
                },
                body: Body::Changes(vec![ChangeRec {
                    change,
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            }
        })
        .collect();
    let part = Part::of_effects(header().hash().to_bytes(), effects).unwrap();
    tree.apply(&header(), &part).unwrap();
    part
}

fn quarter_roll() -> Quat {
    let [w, _, y, _] = Quat::from_yaw_mdeg(90_000).unwrap().parts();
    Quat::new(w, 0, 0, y).unwrap()
}

struct CreatorGeometry {
    live: replica::apply::Replica,
    world: replica::edit::World,
    ground: Id,
    floor: Id,
    kind: Name,
}
impl CreatorGeometry {
    fn new() -> Self {
        let generated = testworld::generate(1, 0).unwrap();
        let imp = import_eden::load(&generated.text).unwrap();
        let root = imp.nodes["world"];
        let kind = Name::new(&imp.kinds["testworld-box@1"]).unwrap();
        let h = Header::read(
            &encode(&Value::Map(BTreeMap::from([
                (
                    1,
                    Value::Bytes(Hash::of(Purpose::Fixture, b"held-box-creator/1").to_bytes()),
                ),
                (2, Value::Bytes(schema_hash().to_bytes())),
                (3, Value::Bytes(root.scope().0.to_vec())),
                (4, root.to_value()),
                (5, Value::Uint(0)),
                (6, Value::Array(vec![Value::Text(kind.clone())])),
                (7, Value::Array(vec![])),
            ])))
            .unwrap(),
        )
        .unwrap();
        let next = imp.tree.next();
        Self {
            live: replica::apply::Replica::restored(h, imp.tree, next),
            world: replica::edit::World {
                creator: id(99),
                kinds: imp.rules.kinds,
            },
            ground: imp.nodes["ground"],
            floor: imp.nodes["building/floor-1"],
            kind,
        }
    }
    fn setup(&mut self, node: Id, pose: Pose, fields: BTreeMap<u64, Value>) {
        let effect = Effect {
            envelope: Envelope {
                sequence: self.live.version(),
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: pose.frame.node,
            },
            body: Body::Changes(vec![ChangeRec {
                change: Change::Create {
                    node,
                    kind: self.kind.clone(),
                    pose,
                    audience: Audience::Everyone,
                    fields,
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        };
        let part = Part::of_effects(self.live.header().hash().to_bytes(), vec![effect]).unwrap();
        let mut tree = self.live.tree().frozen();
        tree.apply(self.live.header(), &part).unwrap();
        let next = tree.next();
        self.live = replica::apply::Replica::restored(self.live.header().clone(), tree, next);
    }
    fn geometry(
        &mut self,
        set: bool,
        pose: Pose,
        field: u64,
        value: Value,
        bodies: &[sim::edit::safety::Who],
    ) -> Result<(), replica::edit::Refused> {
        use replica::edit::{Edit, Op, Ref, Spot};
        assert!(!bodies.is_empty());
        let op = if set {
            self.setup(id(80), pose, BTreeMap::new());
            Op::Set {
                node: Ref::Node(id(80)),
                field,
                to: value,
            }
        } else {
            Op::Place {
                name: 1,
                kind: self.kind.clone(),
                parent: Ref::Node(pose.frame.node),
                at: Spot {
                    slot: None,
                    position: pose.position,
                    orientation: pose.orientation,
                    support: pose.support,
                },
                audience: Audience::Everyone,
                fields: BTreeMap::from([(field, value)]),
            }
        };
        let map = sim::routes::Map::build(self.live.tree(), self.ground, &|_| 0).unwrap();
        for body in bodies.iter().filter(|b| b.pose.frame.slot.is_none()) {
            assert!(
                map.spot_near(body.pose.frame.node, body.pose.position, 20)
                    .is_some(),
                "body initially stands on legal ground"
            );
        }
        let before = self.live.tree().to_state();
        let version = self.live.version();
        let result = (|| {
            let checked = replica::edit::check(
                Edit {
                    claim: None,
                    intent: id(98),
                    actor: Actor::Creator(self.world.creator),
                    planned: version,
                    ops: vec![op],
                },
                &self.live,
                &self.world,
            )?;
            let planned = sim::edit::plan(checked, &self.live, Some(self.ground))?;
            sim::edit::commit_guarded(
                &mut self.live,
                &mut replica::ids::Minter::new(Scope([0x59; 16])),
                &planned,
                bodies,
                1,
                &sim::structure::Structure::default(),
            )
            .map(|_| ())
        })();
        if result.is_err() {
            assert_eq!(self.live.tree().to_state(), before);
            assert_eq!(self.live.version(), version);
        }
        result
    }
}
fn creator_pose(frame: Id, x: i64, y: i64, z: i64, turn: Quat) -> Pose {
    Pose {
        frame: Frame {
            node: frame,
            slot: None,
        },
        position: Vec3::new(x * MM, y * MM, z * MM),
        orientation: turn,
        support: Support::Surface {
            surface: frame,
            height: 0,
        },
    }
}
fn creator_body(pose: Pose) -> sim::edit::safety::Who {
    sim::edit::safety::Who {
        soul: id(90),
        body: id(91),
        pose,
        has: sim::routes::ALL,
        crossing: None,
        rise: None,
    }
}
fn creator_box(field: u64, offset: i64, half: i64) -> Value {
    if field == 12 {
        Value::Array(vec![row(&[
            0,
            0,
            750,
            half,
            0,
            -half + offset,
            half + offset,
        ])])
    } else {
        row(&[0, offset, 0, 750, 0, 0, 0, half, 0, 0, 0, half])
    }
}
#[test]
fn approved_tilted_field12_projection_preserves_standing_bodies() {
    check_creator_standing(12);
}
fn check_creator_standing(field: u64) {
    for set in [false, true] {
        for (offset, half, dx, expected) in [
            (0, 500, 0, Some("edit.would-bury")),
            (-1000, 500, -1000, Some("edit.would-bury")),
            (0, 2000, 1500, Some("edit.would-bury")),
            (0, 500, 2500, None),
        ] {
            let mut w = CreatorGeometry::new();
            let body = creator_body(creator_pose(w.ground, -5000, 0, -10000, Quat::IDENTITY));
            let pose = creator_pose(w.ground, -5000 + dx, 750, -10000, quarter_roll());
            let result = w.geometry(set, pose, field, creator_box(field, offset, half), &[body]);
            // Main admitted the offset/oversized field12 overlaps (pinned at a7033dcfe).
            // The approved eight-corner projection now exposes them to the existing burial check.
            assert_eq!(
                result.as_ref().err().map(|r| r.name),
                expected,
                "set={set} field={field} offset={offset} half={half} dx={dx}: {result:?}"
            );
        }
    }
}
#[test]
fn approved_tilted_field12_projection_preserves_slots_and_clear_exits() {
    check_creator_slotted(12);
}
fn check_creator_slotted(field: u64) {
    for set in [false, true] {
        for lying in [false, true] {
            for (block_exit, clear) in [(false, false), (true, false), (false, true), (true, true)]
            {
                let mut w = CreatorGeometry::new();
                let frame = if block_exit { w.floor } else { w.ground };
                let (x, y, z) = if block_exit {
                    (5000, 3000, -3000)
                } else {
                    (-5000, 0, -10000)
                };
                w.setup(
                    id(81),
                    creator_pose(frame, x, y, z, Quat::IDENTITY),
                    BTreeMap::from([
                        (13, Value::Array(vec![row(&[1, 0, 450, 0])])),
                        (
                            12,
                            Value::Array(vec![row(&[
                                0,
                                0,
                                if lying { 1000 } else { 250 },
                                250,
                                0,
                                0,
                                450,
                            ])]),
                        ),
                    ]),
                );
                let mut body = creator_body(creator_pose(frame, x, y, z, Quat::IDENTITY));
                body.pose = Pose {
                    frame: Frame {
                        node: id(81),
                        slot: Some(1),
                    },
                    position: Vec3::ZERO,
                    orientation: Quat::IDENTITY,
                    support: Support::Slot,
                };
                let pose = if clear && block_exit {
                    creator_pose(frame, -6000, 3750, 4000, quarter_roll())
                } else if clear {
                    creator_pose(frame, x + 2500, 750, z, quarter_roll())
                } else if block_exit {
                    creator_pose(frame, -2000, 3750, 0, quarter_roll())
                } else {
                    creator_pose(frame, x, 750, z, quarter_roll())
                };
                let result = w.geometry(set, pose, field, creator_box(field, 0, 600), &[body]);
                // Main refused the clear field12 exit fixture (pinned at a7033dcfe).
                // Its actual turned box leaves the exit clear; blocked exits still refuse.
                let expected = if clear {
                    None
                } else if block_exit {
                    Some("edit.would-cut-off")
                } else {
                    Some("edit.in-use")
                };
                assert_eq!(
                    result.as_ref().err().map(|r| r.name),
                    expected,
                    "set={set} field={field} lying={lying} exit={block_exit} clear={clear}: {result:?}"
                );
            }
        }
    }
}
#[test]
fn approved_tilted_slot_legs_do_not_add_a_synthetic_under_slot_box() {
    for (local, ancestor, expected) in [
        (Quat::IDENTITY, Quat::IDENTITY, 3),
        (Quat::from_yaw_mdeg(37_000).unwrap(), Quat::IDENTITY, 3),
        (quarter_roll(), Quat::IDENTITY, 2),
        (Quat::IDENTITY, quarter_roll(), 2),
    ] {
        let mut tree = fixture(local, ancestor, false, false);
        changes(
            &mut tree,
            vec![
                Change::Set {
                    node: id(3),
                    field: 12,
                    to: Value::Array(vec![
                        row(&[-300, -300, 50, 50, 0, 0, 700]),
                        row(&[300, 300, 50, 50, 0, 0, 700]),
                    ]),
                    by: None,
                },
                Change::Set {
                    node: id(3),
                    field: 13,
                    to: Value::Array(vec![row(&[1, 0, 700, 0])]),
                    by: None,
                },
            ],
        );
        assert_eq!(
            boxes(&tree).len(),
            expected,
            "local={local:?}, ancestor={ancestor:?}"
        );
        let in_parent = solids_under(
            &tree,
            tree.handle(id(3)).unwrap(),
            tree.handle(id(2)).unwrap(),
        )
        .unwrap();
        assert_eq!(
            in_parent.len(),
            if local == quarter_roll() { 2 } else { 3 },
            "the projection frame controls the synthetic box"
        );
    }
}

#[test]
fn ordinary_full_pose_projects_all_eight_corners_in_each_reader_frame() {
    let reverse = Quat::new(759_250_125, 0, 0, -759_250_125).unwrap();
    for (local, parent) in [
        (quarter_roll(), Quat::IDENTITY),
        (Quat::IDENTITY, quarter_roll()),
    ] {
        let tree = fixture(local, parent, false, true);
        let b = boxes(&tree);
        assert_eq!(b.len(), 1);
        assert_eq!((b[0].y0, b[0].y1), (900_000, 1_100_000));
        assert_eq!(b[0].ring.iter().map(|p| p[0]).min(), Some(-1_200_000));
        assert_eq!(b[0].ring.iter().map(|p| p[0]).max(), Some(0));
        assert_eq!(b[0].ring.iter().map(|p| p[1]).min(), Some(-150_000));
        assert_eq!(b[0].ring.iter().map(|p| p[1]).max(), Some(150_000));
    }
    let tree = fixture(reverse, quarter_roll(), false, true);
    let in_parent = solids_under(
        &tree,
        tree.handle(id(3)).unwrap(),
        tree.handle(id(2)).unwrap(),
    )
    .unwrap();
    assert_eq!((in_parent[0].y0, in_parent[0].y1), (-100_000, 100_000));
    assert_eq!(
        in_parent[0].ring.iter().map(|p| p[0]).max(),
        Some(1_200_000)
    );
    let world = boxes(&tree);
    assert_eq!((world[0].y0, world[0].y1), (1_000_000, 2_200_000));
}

#[test]
fn ordinary_level_yaw_keeps_exact_ring_order_and_height_band() {
    for yaw in [0, 37_000, 90_000] {
        let turn = Quat::from_yaw_mdeg(yaw).unwrap();
        let tree = fixture(turn, Quat::IDENTITY, false, true);
        let ring = [
            (-100_000, -150_000),
            (100_000, -150_000),
            (100_000, 150_000),
            (-100_000, 150_000),
        ]
        .map(|(x, z)| {
            let p = turn.rotate(Vec3::new(x, 0, z)).unwrap();
            [p.x, p.z]
        });
        assert_eq!(signature(&boxes(&tree)), vec![(ring, 1_000_000, 2_200_000)]);
    }
}

#[test]
fn ordinary_oblique_box_encloses_every_corner_with_an_odd_height_span() {
    let fields = BTreeMap::from([(
        F_SOLIDS,
        Value::Array(vec![row(&[123, -456, 1000, 500, 0, 51, 450])]),
    )]);
    for yaw in [0, 37_000, 90_000] {
        for roll in [60, 13_000, 38_380, 89_999, 90_000, 180_000] {
            let [w, _, y, _] = Quat::from_yaw_mdeg(roll).unwrap().parts();
            let turn = Quat::from_yaw_mdeg(yaw)
                .unwrap()
                .then(Quat::new(w, 0, 0, y).unwrap())
                .unwrap();
            let at = Vec3::new(3_000_000, 5_000_000, -7_000_000);
            let chosen = replica::kinds::solid::now(&fields, at, turn).unwrap();
            let b = &chosen[0];
            let origin = at
                .plus(turn.rotate(Vec3::new(123 * MM, 0, -456 * MM)).unwrap())
                .unwrap();
            let mut ys = Vec::new();
            for x in [-1000, 1000] {
                for y in [51, 450] {
                    for z in [-500, 500] {
                        let p = origin
                            .plus(turn.rotate(Vec3::new(x * MM, y * MM, z * MM)).unwrap())
                            .unwrap();
                        ys.push(p.y);
                        for edge in 0..4 {
                            let (a, q) = (b.ring[edge], b.ring[(edge + 1) % 4]);
                            let cross = i128::from(q[0] - a[0]) * i128::from(p.z - a[1])
                                - i128::from(q[1] - a[1]) * i128::from(p.x - a[0]);
                            assert!(cross >= 0, "yaw {yaw} roll {roll}: {p:?} outside {b:?}");
                        }
                    }
                }
            }
            assert_eq!(
                (b.y0, b.y1),
                (*ys.iter().min().unwrap(), *ys.iter().max().unwrap())
            );
        }
    }
}

#[test]
fn ordinary_tiny_composed_tilt_encloses_every_corner_without_changing_support_tilt() {
    let fields = BTreeMap::from([(
        F_SOLIDS,
        Value::Array(vec![row(&[123, -456, 1000, 500, 37_000, 51, 450])]),
    )]);
    let [w, _, y, _] = Quat::from_yaw_mdeg(1).unwrap().parts();
    let turn = Quat::new(w, 0, 0, y).unwrap();
    let composed = turn.then(Quat::from_yaw_mdeg(37_000).unwrap()).unwrap();
    assert!(!replica::kinds::solid::tilted(turn).unwrap());
    assert!(!replica::kinds::solid::tilted(composed).unwrap());
    let at = Vec3::new(3_000_000, 5_000_000, -7_000_000);
    let chosen = replica::kinds::solid::now(&fields, at, turn).unwrap();
    assert_eq!(chosen.len(), 1);
    let b = &chosen[0];
    let origin = at
        .plus(turn.rotate(Vec3::new(123 * MM, 0, -456 * MM)).unwrap())
        .unwrap();
    let mut ys = Vec::new();
    for x in [-1000, 1000] {
        for y in [51, 450] {
            for z in [-500, 500] {
                let p = origin
                    .plus(composed.rotate(Vec3::new(x * MM, y * MM, z * MM)).unwrap())
                    .unwrap();
                ys.push(p.y);
                for edge in 0..4 {
                    let (a, q) = (b.ring[edge], b.ring[(edge + 1) % 4]);
                    let cross = i128::from(q[0] - a[0]) * i128::from(p.z - a[1])
                        - i128::from(q[1] - a[1]) * i128::from(p.x - a[0]);
                    assert!(cross >= 0, "composed tiny tilt: {p:?} outside {b:?}");
                }
            }
        }
    }
    assert_eq!(
        (b.y0, b.y1),
        (*ys.iter().min().unwrap(), *ys.iter().max().unwrap())
    );
}

#[test]
fn ordinary_quarter_pitch_uses_projected_unit_z_ring_order_for_an_asymmetric_box() {
    let fields = BTreeMap::from([(
        F_SOLIDS,
        Value::Array(vec![row(&[0, 0, 1000, 500, 0, 51, 2450])]),
    )]);
    let chosen = replica::kinds::solid::now(&fields, Vec3::ZERO, quarter_roll()).unwrap();
    assert_eq!(chosen.len(), 1);
    // Own X is vertical. Main chooses the rotated metre Z basis, even though
    // this box's Y half-span projects farther than its Z half-span.
    assert_eq!(
        chosen[0].ring,
        [
            [-51_000, -500_000],
            [-51_000, 500_000],
            [-2_450_000, 500_000],
            [-2_450_000, -500_000],
        ]
    );
    assert_eq!((chosen[0].y0, chosen[0].y1), (-1_000_000, 1_000_000));
}
