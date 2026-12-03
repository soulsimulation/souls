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

struct Flat;
impl sim::spots::Ground for Flat {
    fn stand(&self, _: Id, p: Vec3) -> Option<(Vec3, Vec3)> {
        let p = Vec3::new(p.x, 0, p.z);
        Some((p, p))
    }
    fn passage(&self, _: Id, _: Vec3) -> bool {
        false
    }
    fn walk(&mut self, _: Id, a: Vec3, _: Id, b: Vec3) -> Option<i64> {
        Some(sim::spots::flat(a, b))
    }
}

fn setdown(
    tree: &Tree,
    what: sim::setdown::What,
    word: replica::kinds::place::Word,
    bodies: &[Vec3],
) -> sim::setdown::SetDown {
    setdown_result(tree, what, word, bodies).unwrap()
}

fn setdown_result(
    tree: &Tree,
    what: sim::setdown::What,
    word: replica::kinds::place::Word,
    bodies: &[Vec3],
) -> Result<sim::setdown::SetDown, replica::effects::Refusal> {
    setdown_with(
        tree,
        what,
        word,
        bodies,
        replica::kinds::place::Facing::AsItWas,
        [50, 50],
    )
}

fn setdown_with(
    tree: &Tree,
    what: sim::setdown::What,
    word: replica::kinds::place::Word,
    bodies: &[Vec3],
    facing: replica::kinds::place::Facing,
    clear: [i64; 2],
) -> Result<sim::setdown::SetDown, replica::effects::Refusal> {
    use replica::kinds::place::Outlines;
    use replica::tree::Rules;
    use replica::world_model::Kind;
    let rules = Rules {
        kinds: BTreeMap::from([
            (
                name("test:ground").as_str().into(),
                Kind {
                    owner: "place".into(),
                    children: ["thing".into()].into(),
                    ..Kind::default()
                },
            ),
            (
                name("test:load").as_str().into(),
                Kind {
                    owner: "thing".into(),
                    children: ["thing".into()].into(),
                    ..Kind::default()
                },
            ),
        ]),
        ..Rules::default()
    };
    let h = header();
    let mut mint = replica::ids::Minter::new(Scope([0x57; 16]));
    let mut flat = Flat;
    // Deliberately too small for the tilted stored box: the chosen geometry must override this kind outline.
    let outline = |_: &Name| {
        Some(Outlines {
            clear,
            walk: Some([clear[0], 100, clear[1]]),
            front: true,
        })
    };
    let mut world = sim::setdown::World {
        tree,
        rules: &rules,
        ground: &mut flat,
        outlines: &outline,
        header: &h,
        mint: &mut mint,
    };
    let ask = sim::setdown::Ask {
        soul: id(9),
        body: id(2),
        what,
        word,
        anchor: Some(id(3)),
        facing,
        bodies,
    };
    sim::setdown::plan(&mut world, &ask, 2)
}

fn held_tree(turn: Quat, held: bool) -> Tree {
    let mut tree = fixture(turn, Quat::IDENTITY, held, true);
    changes(
        &mut tree,
        vec![
            Change::Set {
                node: id(1),
                field: 14,
                to: Value::Array(vec![]),
                by: None,
            },
            Change::Set {
                node: id(2),
                field: 13,
                to: Value::Array(vec![row(&[1, 0, 0, 0])]),
                by: None,
            },
            Change::Reparent {
                node: id(3),
                from: Frame {
                    node: id(2),
                    slot: None,
                },
                pose: Pose {
                    frame: Frame {
                        node: id(2),
                        slot: Some(1),
                    },
                    position: Vec3::ZERO,
                    orientation: turn,
                    support: Support::Slot,
                },
            },
        ],
    );
    tree
}

#[test]
fn a_single_holder_sets_the_tilted_box_on_its_lowest_side_clear_of_a_body() {
    let tree = held_tree(quarter_roll(), true);
    let body = Vec3::new(600_000, 0, 0);
    let down = setdown(
        &tree,
        sim::setdown::What::Held(id(3)),
        replica::kinds::place::Word::Here,
        &[body],
    );
    assert_eq!(down.chosen.parent, id(1));
    assert_ne!(
        down.chosen.ring, 0,
        "the actual held footprint rules out the occupied first candidate"
    );
    let n = tree.node(tree.handle(id(3)).unwrap()).unwrap();
    let b = replica::kinds::solid::now(
        n.fields(),
        down.chosen.pose.position,
        down.chosen.pose.orientation,
    )
    .unwrap();
    assert_eq!(b[0].y0, 0, "the lowest side rests on the chosen ground");
    let clear = (sim::ground::HUMAN_RADIUS + sim::ground::MARGIN) * 1000;
    let lo = [
        b[0].ring.iter().map(|p| p[0]).min().unwrap(),
        b[0].ring.iter().map(|p| p[1]).min().unwrap(),
    ];
    let hi = [
        b[0].ring.iter().map(|p| p[0]).max().unwrap(),
        b[0].ring.iter().map(|p| p[1]).max().unwrap(),
    ];
    assert!(
        body.x <= lo[0] - clear
            || body.x >= hi[0] + clear
            || body.z <= lo[1] - clear
            || body.z >= hi[1] + clear
    );
}

#[test]
fn a_set_down_reads_the_tilted_anchors_chosen_top() {
    let tree = fixture(quarter_roll(), Quat::IDENTITY, true, true);
    let down = setdown(
        &tree,
        sim::setdown::What::Make(name("test:load")),
        replica::kinds::place::Word::On,
        &[],
    );
    let parent =
        sim::ground::scene::xform_to(&tree, tree.handle(down.chosen.parent).unwrap(), tree.root())
            .unwrap();
    let at = parent.point(down.chosen.pose.position).unwrap();
    assert_eq!(
        at.y, 2_000_000,
        "the held box's top, not the upright field12 height"
    );
    assert!(at.x.abs() <= 250_000 && at.z.abs() <= 450_000);
}

#[test]
fn held_ways_follow_the_actual_world_turn_and_leave_old_ways_alone() {
    for (local, parent, held, stands) in [
        (Quat::IDENTITY, Quat::IDENTITY, true, true),
        (quarter_roll(), Quat::IDENTITY, true, false),
        (Quat::IDENTITY, quarter_roll(), true, false),
        (quarter_roll(), Quat::IDENTITY, false, true),
    ] {
        let mut tree = fixture(local, parent, held, true);
        let surface = Value::Array(vec![
            integer(2500),
            Value::Array(vec![
                row(&[-2000, -2000]),
                row(&[2000, -2000]),
                row(&[2000, 2000]),
                row(&[-2000, 2000]),
            ]),
        ]);
        changes(
            &mut tree,
            vec![Change::Create {
                node: id(4),
                kind: name("eden:floor"),
                pose: Pose {
                    frame: Frame {
                        node: id(3),
                        slot: None,
                    },
                    position: Vec3::ZERO,
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: id(3),
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::from([(14, Value::Array(vec![surface]))]),
            }],
        );
        assert_eq!(
            sim::ground::scene::ways_stand(&tree, id(3)).unwrap(),
            stands
        );
        assert_eq!(
            sim::ground::scene::Scene::of(&tree, id(4))
                .is_ok_and(|scene| !scene.surfaces.is_empty()),
            stands
        );
        assert_eq!(
            !sim::links::Building::read(&tree, id(3))
                .unwrap()
                .floors
                .is_empty(),
            stands
        );
    }
}

#[test]
fn changing_or_turning_a_held_box_requests_a_ground_recut() {
    let mut tree = fixture(quarter_roll(), Quat::IDENTITY, false, false);
    let before = tree.frozen();
    let part = changes(
        &mut tree,
        vec![Change::Set {
            node: id(3),
            field: F_HELD_BOX,
            to: row(&[0, 0, 0, 1000, 0, 0, 0, 300, 0, 0, 0, 500]),
            by: None,
        }],
    );
    assert!(sim::ground::changed(&before, &part).contains(&id(3)));
    let before = tree.frozen();
    let part = changes(
        &mut tree,
        vec![Change::Reparent {
            node: id(3),
            from: Frame {
                node: id(2),
                slot: None,
            },
            pose: Pose {
                frame: Frame {
                    node: id(2),
                    slot: None,
                },
                position: Vec3::new(1000, 0, 0),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: id(2),
                    height: 0,
                },
            },
        }],
    );
    assert!(sim::ground::changed(&before, &part).contains(&id(3)));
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
    for (spot, sign) in [
        (replica::select::Spot::Front(id(3)), 1),
        (replica::select::Spot::Behind(id(3)), -1),
    ] {
        let resolved = replica::select::resolve(&tree, &spot, None, &|_, _| false).unwrap();
        let replica::select::Answer::Point { at } = resolved.answer else {
            panic!("point");
        };
        assert_eq!(at[0], 0);
        assert!(
            sign * at[1] > 500_000,
            "front/behind is outside the chosen held box: {at:?}"
        );
    }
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

#[test]
fn a_tilted_field_12_box_uses_all_eight_corners_without_held_data() {
    let got = boxes(&fixture(quarter_roll(), Quat::IDENTITY, false, true));
    assert_eq!(got.len(), 1);
    assert_eq!((got[0].y0, got[0].y1), (900_000, 1_100_000));
    for p in [
        [-1_200_000, -150_000],
        [0, -150_000],
        [0, 150_000],
        [-1_200_000, 150_000],
    ] {
        assert!(got[0].ring.contains(&p), "{:?}", got[0].ring);
    }
}

#[test]
fn malformed_held_data_is_refused_at_level_and_tilted_poses() {
    use replica::kinds::solid::now;
    for bad in [
        Value::Uint(0),
        id(9).to_value(),
        row(&[0; 11]),
        row(&[1_000_000_001; 12]),
    ] {
        for turn in [Quat::IDENTITY, quarter_roll()] {
            let error = now(
                &BTreeMap::from([(F_HELD_BOX, bad.clone())]),
                Vec3::ZERO,
                turn,
            )
            .unwrap_err();
            assert!(error.starts_with("held-box.invalid:"), "{error}");
            let mut tree = held_tree(turn, true);
            changes(
                &mut tree,
                vec![Change::Set {
                    node: id(3),
                    field: F_HELD_BOX,
                    to: bad.clone(),
                    by: None,
                }],
            );
            let error = replica::select::gap(&tree, id(3), id(1), Vec3::ZERO).unwrap_err();
            assert!(error.detail.contains("held-box.invalid:"), "{error:?}");
            let error = setdown_result(
                &tree,
                sim::setdown::What::Held(id(3)),
                replica::kinds::place::Word::Here,
                &[],
            )
            .unwrap_err();
            assert!(error.detail.contains("held-box.invalid:"), "{error:?}");
        }
    }
}

#[test]
fn an_oblique_box_encloses_every_corner_about_its_real_origin() {
    use replica::kinds::solid::now;
    let fields = BTreeMap::from([(
        F_HELD_BOX,
        row(&[123, 250, -456, 1000, 0, 0, 0, 200, 0, 0, 0, 500]),
    )]);
    for yaw in [0, 37_000, 90_000] {
        for roll in [60, 13_000, 38_380, 89_999, 90_000, 180_000] {
            let [w, _, y, _] = Quat::from_yaw_mdeg(roll).unwrap().parts();
            let turn = Quat::from_yaw_mdeg(yaw)
                .unwrap()
                .then(Quat::new(w, 0, 0, y).unwrap())
                .unwrap();
            let at = Vec3::new(3_000_000, 5_000_000, -7_000_000);
            let chosen = now(&fields, at, turn).unwrap();
            let b = &chosen[0];
            let mut ys = Vec::new();
            for x in [-877, 1123] {
                for y in [50, 450] {
                    for z in [-956, 44] {
                        let p = at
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
fn held_selection_uses_world_turn_when_read_in_a_tilted_parent_frame() {
    let tree = fixture(Quat::IDENTITY, quarter_roll(), true, true);
    let boxes = solids_under(
        &tree,
        tree.handle(id(3)).unwrap(),
        tree.handle(id(2)).unwrap(),
    )
    .unwrap();
    assert_eq!(
        boxes,
        vec![Solid {
            ring: [
                [-1_000_000, -500_000],
                [1_000_000, -500_000],
                [1_000_000, 500_000],
                [-1_000_000, 500_000]
            ],
            y0: -300_000,
            y1: 300_000,
        }]
    );
    // Opposing local/ancestor turns compose to level: field 12 wins even in the tilted reader frame.
    let tree = fixture(
        Quat::new(759_250_125, 0, 0, -759_250_125).unwrap(),
        quarter_roll(),
        true,
        true,
    );
    let boxes = solids_under(
        &tree,
        tree.handle(id(3)).unwrap(),
        tree.handle(id(2)).unwrap(),
    )
    .unwrap();
    let expected = replica::kinds::solid::in_frame(
        tree.node(tree.handle(id(3)).unwrap()).unwrap().fields(),
        Vec3::ZERO,
        Quat::new(759_250_125, 0, 0, -759_250_125).unwrap(),
        Quat::IDENTITY,
    )
    .unwrap();
    assert_eq!(boxes, expected);
    assert_eq!(boxes[0].y0, -100_000);
    assert_eq!(boxes[0].y1, 100_000);
}

#[test]
fn prospective_landing_uses_the_destination_world_turn() {
    let frame = Frame {
        node: id(1),
        slot: None,
    };
    for current in [Quat::IDENTITY, quarter_roll()] {
        let tree = fixture(current, Quat::IDENTITY, true, true);
        for (destination, cut) in [(Quat::IDENTITY, false), (quarter_roll(), true)] {
            // At x=250 mm only the held box reaches this body. Current pose cannot select the landing box.
            assert_eq!(
                sim::ground::scene::cut_at(
                    &tree,
                    id(1),
                    id(3),
                    frame,
                    Vec3::new(0, 1_000_000, 0),
                    destination,
                    0,
                    Vec3::new(250_000, 0, 0)
                )
                .unwrap(),
                cut
            );
        }
    }
}

#[test]
fn transferring_a_held_only_obstacle_requests_a_ground_recut() {
    let tree = fixture(quarter_roll(), Quat::IDENTITY, true, false);
    let effect = Effect {
        envelope: Envelope {
            sequence: tree.next(),
            at: 1,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: id(3),
        },
        body: Body::Transfer(replica::effects::TransferRec::Leave {
            transfer: id(9),
            node: id(3),
            lineage: id(1).scope(),
            zone: id(1),
            pose: Pose {
                frame: Frame {
                    node: id(1),
                    slot: None,
                },
                position: Vec3::ZERO,
                orientation: quarter_roll(),
                support: Support::Surface {
                    surface: id(1),
                    height: 0,
                },
            },
        }),
        events: None,
        rest: Rest::new(),
    };
    let part = Part::of_effects(header().hash().to_bytes(), vec![effect]).unwrap();
    assert!(sim::ground::changed(&tree, &part).contains(&id(3)));
}

#[test]
fn an_oblique_collision_envelope_is_not_a_horizontal_supporting_face() {
    let [w, _, y, _] = Quat::from_yaw_mdeg(30_000).unwrap().parts();
    let turn = Quat::new(w, 0, 0, y).unwrap();
    let tree = fixture(turn, Quat::IDENTITY, true, true);
    let result = setdown_result(
        &tree,
        sim::setdown::What::Make(name("test:load")),
        replica::kinds::place::Word::On,
        &[],
    );
    assert!(
        matches!(result, Err(ref e) if e.name == "setdown.no-surface"),
        "a 30-degree box has no horizontal top face; its envelope must not support a floating load: {result:?}"
    );
}

#[test]
fn a_level_anchor_cannot_hide_malformed_held_geometry_in_its_own_footprint() {
    let mut tree = fixture(Quat::IDENTITY, Quat::IDENTITY, true, true);
    changes(
        &mut tree,
        vec![Change::Set {
            node: id(3),
            field: F_HELD_BOX,
            to: Value::Array(vec![]),
            by: None,
        }],
    );
    let result = setdown_result(
        &tree,
        sim::setdown::What::Make(name("test:load")),
        replica::kinds::place::Word::On,
        &[],
    );
    assert!(
        matches!(result, Err(ref e) if e.detail.contains("held-box.invalid")),
        "the support anchor must be validated even when its own footprint is skipped: {result:?}"
    );
}

#[test]
fn a_level_set_down_preserves_the_authored_outline_and_height_with_held_data() {
    use replica::kinds::place::{Facing, Word};
    for yaw in [0, 37_000, 90_000] {
        let q = Quat::from_yaw_mdeg(yaw).unwrap();
        let plans: Vec<_> = [false, true]
            .into_iter()
            .map(|held| {
                let mut tree = held_tree(q, held);
                changes(
                    &mut tree,
                    vec![Change::Set {
                        node: id(3),
                        field: F_SOLIDS,
                        to: Value::Array(vec![row(&[0, 0, 100, 150, 0, 100, 1200])]),
                        by: None,
                    }],
                );
                setdown_with(
                    &tree,
                    sim::setdown::What::Held(id(3)),
                    Word::Here,
                    &[Vec3::new(600_000, 0, 0)],
                    Facing::AsItWas,
                    [500, 500],
                )
                .unwrap()
            })
            .collect();
        assert_eq!(plans[0].chosen, plans[1].chosen, "yaw {yaw}");
        assert_eq!(plans[0].entries, plans[1].entries, "yaw {yaw}");
        assert_eq!(plans[0].walk, plans[1].walk);
    }
}

#[test]
fn a_level_destination_does_not_reuse_the_current_tilted_outline() {
    use replica::kinds::place::{Facing, Word};
    let plans: Vec<_> = [Quat::IDENTITY, quarter_roll()]
        .into_iter()
        .map(|q| {
            let mut tree = held_tree(q, true);
            changes(
                &mut tree,
                vec![Change::Set {
                    node: id(3),
                    field: F_SOLIDS,
                    to: Value::Array(vec![row(&[0, 0, 100, 150, 0, 100, 1200])]),
                    by: None,
                }],
            );
            setdown_with(
                &tree,
                sim::setdown::What::Held(id(3)),
                Word::Here,
                &[Vec3::new(600_000, 0, 0)],
                Facing::Toward(id(1)),
                [500, 500],
            )
            .unwrap()
        })
        .collect();
    assert!(!replica::kinds::solid::tilted(plans[1].chosen.pose.orientation).unwrap());
    assert_eq!(plans[0].chosen, plans[1].chosen);
    assert_eq!(plans[0].entries, plans[1].entries);
}

#[test]
fn held_geometry_survives_checkpoint_restore_and_a_world_fork() {
    use replica::ids::Version;
    use sim::checkpoint::{Blobs, Checkpoints, fork, restore};
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../.local")
        .join(format!("held-box-persistence-{}", std::process::id()));
    let parent = dir.join("parent");
    let child = dir.join("child");
    let mut tree = fixture(quarter_roll(), Quat::IDENTITY, true, true);
    let expected = tree
        .node(tree.handle(id(3)).unwrap())
        .unwrap()
        .fields()
        .clone();
    let chosen = boxes(&tree);
    let mut checkpoints = Checkpoints::open(&parent, 1, Blobs::default()).unwrap();
    let version = Version {
        lineage: id(1).scope(),
        zone: id(1),
        epoch: 1,
        sequence: tree.next(),
    };
    checkpoints
        .take(&mut tree, version, 0, b"synthetic-seed")
        .unwrap();
    checkpoints.wait().unwrap();
    let hashes = tree.seal().unwrap().hashes();
    let mut restored = restore(&parent).unwrap().unwrap();
    assert!(restored.rejected.is_empty());
    assert_eq!(restored.tree.seal().unwrap().hashes(), hashes);
    assert_eq!(
        restored
            .tree
            .node(restored.tree.handle(id(3)).unwrap())
            .unwrap()
            .fields(),
        &expected
    );
    assert_eq!(boxes(&restored.tree), chosen);
    let forked = fork::fork(
        &parent,
        &child,
        fork::Request {
            through: id(99),
            scope: Scope([0x66; 16]),
            seed: b"synthetic-fork-seed".to_vec(),
            real_us: 0,
            build: Hash::of(Purpose::Fixture, b"held-box-fork").to_bytes(),
            every: 1,
        },
    )
    .unwrap();
    forked.checkpoints.wait().unwrap();
    assert_eq!(
        forked
            .tree
            .node(forked.tree.handle(id(3)).unwrap())
            .unwrap()
            .fields(),
        &expected
    );
    assert_eq!(boxes(&forked.tree), chosen);
    drop(forked);
    drop(checkpoints);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn held_geometry_undo_restores_existing_bytes_and_refuses_an_unset_inverse() {
    use replica::apply::Replica;
    use replica::edit::{Edit, Op, Ref, World};
    use replica::ids::Minter;
    use replica::world_model::Kind;
    use sim::edit::undo::History;

    for existing in [false, true] {
        let tree = fixture(Quat::IDENTITY, Quat::IDENTITY, existing, true);
        let original = tree
            .node(tree.handle(id(3)).unwrap())
            .unwrap()
            .fields()
            .get(&F_HELD_BOX)
            .cloned();
        let mut live = Replica::restored(header(), tree, 1);
        let world = World {
            creator: id(99),
            kinds: BTreeMap::from([(
                name("test:load").as_str().to_owned(),
                Kind {
                    owner: "thing".into(),
                    children: ["thing".into()].into(),
                    slots: BTreeMap::new(),
                    hands: None,
                    fields: BTreeMap::new(),
                },
            )]),
        };
        let actor = Actor::Creator(world.creator);
        let replacement = row(&[0, 0, 0, 800, 0, 0, 0, 200, 0, 0, 0, 400]);
        let checked = replica::edit::check(
            Edit {
                claim: None,
                intent: id(98),
                actor,
                planned: live.version(),
                ops: vec![Op::Set {
                    node: Ref::Node(id(3)),
                    field: F_HELD_BOX,
                    to: replacement.clone(),
                }],
            },
            &live,
            &world,
        )
        .unwrap();
        let planned = sim::edit::plan(checked, &live, None).unwrap();
        let mut history = History::with_limit(1_000_000);
        history
            .edit(
                &mut live,
                &mut Minter::new(Scope([0x56; 16])),
                &planned,
                &[],
                1,
                None,
            )
            .unwrap();
        let changed = live.tree().to_state();
        let version = live.version();
        let depth = history.depth();
        let result = history.undo(&mut live, &world, actor, 2, &mut |_, _| Ok(()));
        if existing {
            result.unwrap();
            assert_eq!(
                live.tree()
                    .node(live.tree().handle(id(3)).unwrap())
                    .unwrap()
                    .fields()
                    .get(&F_HELD_BOX),
                original.as_ref()
            );
            history
                .redo(&mut live, &world, actor, 3, &mut |_, _| Ok(()))
                .unwrap();
            assert_eq!(
                live.tree()
                    .node(live.tree().handle(id(3)).unwrap())
                    .unwrap()
                    .fields()
                    .get(&F_HELD_BOX),
                Some(&replacement)
            );
        } else {
            assert_eq!(result.err().unwrap().name, "undo.no-inverse");
            assert_eq!(live.tree().to_state(), changed);
            assert_eq!(live.version(), version);
            assert_eq!(history.depth(), depth);
        }
    }
}

#[test]
fn held_geometry_survives_an_actual_recovered_refresh_job() {
    use replica::world_model::{parse_kinds, parse_world};
    use sim::refresh::{Job, Writer};
    let old = r#"{1: "test:load", 2: "thing", 3: {1: {1: "worn", 2: "bool", 3: 0, 4: "public"}}}"#;
    let new = r#"{1: "test:load", 2: "thing", 3: {2: {1: "fresh", 2: "bool", 3: 1, 4: "public"}}}"#;
    let plan = sim::refresh::plan(old, new).unwrap();
    let kinds = parse_kinds(&format!(
        "{{1: \"test:ground\", 2: \"place\", 11: [\"thing\"]}}\n{old}"
    ))
    .unwrap();
    let world = parse_world(
        &kinds,
        r#"{1: [], 2: {}, 3: [
        {1: 1, 2: "test:ground"},
        {1: 2, 2: "test:load", 3: 1, 6: {1: 0, 152: [0,0,0,1000,0,0,0,300,0,0,0,500]}}
    ], 4: []}"#,
    )
    .unwrap();
    let (mut tree, mut rules) = Tree::load(&world).unwrap();
    rules.kinds.extend(plan.kinds.admits());
    let root = tree.root();
    let root_id = tree.node(root).unwrap().id();
    let load = tree.children(root).unwrap()[0];
    let load_id = tree.node(load).unwrap().id();
    let before = tree
        .node(load)
        .unwrap()
        .fields()
        .get(&F_HELD_BOX)
        .unwrap()
        .clone();
    let h = Header::read(
        &encode(&Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"held-box-refresh/1").to_bytes()),
            ),
            (2, Value::Bytes(schema_hash().to_bytes())),
            (3, Value::Bytes(root_id.scope().0.to_vec())),
            (4, root_id.to_value()),
            (5, Value::Uint(0)),
            (
                6,
                Value::Array(
                    [&plan.from, &plan.to, &plan.job]
                        .into_iter()
                        .map(|n| Value::Text(n.clone()))
                        .collect(),
                ),
            ),
            (7, Value::Array(vec![])),
        ])))
        .unwrap(),
    )
    .unwrap();
    let mut next = tree.next();
    let mut parts = Vec::new();
    Job::start(
        &mut Writer {
            tree: &mut tree,
            header: &h,
            rules: &rules,
            next: &mut next,
            at: 0,
            parts: &mut parts,
        },
        &plan,
        Id::new(root_id.scope(), 100).unwrap(),
        root_id,
        Actor::World,
    )
    .unwrap();
    let mut recovered = Job::recover(&tree);
    assert_eq!(recovered.len(), 1);
    let result = recovered[0]
        .slice(
            &mut Writer {
                tree: &mut tree,
                header: &h,
                rules: &rules,
                next: &mut next,
                at: 1,
                parts: &mut parts,
            },
            1,
        )
        .unwrap();
    assert_eq!(result.refreshed, 1);
    assert!(result.done);
    let node = tree.node(tree.handle(load_id).unwrap()).unwrap();
    assert_eq!(node.kind(), &plan.to);
    assert_eq!(node.fields().get(&F_HELD_BOX), Some(&before));
    assert!(!node.fields().contains_key(&1));
    assert_eq!(node.fields().get(&2), Some(&Value::Uint(1)));
}
