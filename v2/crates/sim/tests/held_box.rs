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
    for held in [false, true] {
        let tree = fixture(quarter_roll(), Quat::IDENTITY, held, true);
        let down = setdown(
            &tree,
            sim::setdown::What::Make(name("test:load")),
            replica::kinds::place::Word::On,
            &[],
        );
        let parent = sim::ground::scene::xform_to(
            &tree,
            tree.handle(down.chosen.parent).unwrap(),
            tree.root(),
        )
        .unwrap();
        let at = parent.point(down.chosen.pose.position).unwrap();
        assert_eq!(down.chosen.surface, id(3));
        assert_eq!(
            at.y,
            if held { 2_000_000 } else { 1_100_000 },
            "actual horizontal face: held={held}"
        );
        if held {
            assert!(at.x.abs() <= 250_000 && at.z.abs() <= 450_000);
        } else {
            assert!(
                (-1_150_000..=-50_000).contains(&at.x) && at.z.abs() <= 100_000,
                "the 100 mm square fits wholly on the actual face: {at:?}"
            );
        }
    }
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
fn selected_held_geometry_and_errors_take_priority_over_authored_outline() {
    for (turn, valid) in [
        (quarter_roll(), true),
        (quarter_roll(), false),
        (Quat::IDENTITY, false),
    ] {
        let mut tree = fixture(turn, Quat::IDENTITY, true, true);
        if !valid {
            changes(
                &mut tree,
                vec![Change::Set {
                    node: id(3),
                    field: F_HELD_BOX,
                    to: row(&[1]),
                    by: None,
                }],
            );
        }
        let read = |tree: &Tree| {
            let gap = replica::select::gap(tree, id(3), id(1), Vec3::new(1_000_000, 0, 0))
                .map_err(|e| (e.name, e.detail));
            let points = [
                replica::select::Spot::Front(id(3)),
                replica::select::Spot::Behind(id(3)),
            ]
            .map(|spot| {
                replica::select::resolve(tree, &spot, None, &|_, _| false)
                    .map(|r| match r.answer {
                        replica::select::Answer::Point { at } => at,
                        _ => panic!("point"),
                    })
                    .map_err(|e| (e.name, e.detail))
            });
            (gap, points)
        };
        let before = read(&tree);
        if valid {
            assert_eq!(before.0, Ok(700_000));
            assert!(before.1.iter().all(Result::is_ok));
        } else {
            assert!(
                before
                    .0
                    .as_ref()
                    .unwrap_err()
                    .1
                    .contains("held-box.invalid")
            );
            assert!(
                before
                    .1
                    .iter()
                    .all(|r| r.as_ref().unwrap_err().1.contains("held-box.invalid"))
            );
        }
        changes(
            &mut tree,
            vec![Change::Set {
                node: id(3),
                field: replica::select::F_OUTLINE,
                to: Value::Array(vec![
                    row(&[-9000, -9000]),
                    row(&[9000, -9000]),
                    row(&[9000, 9000]),
                    row(&[-9000, 9000]),
                ]),
                by: None,
            }],
        );
        assert_eq!(
            read(&tree),
            before,
            "an authored outline cannot replace selected geometry or hide invalid152"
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
            for spot in [
                replica::select::Spot::Front(id(3)),
                replica::select::Spot::Behind(id(3)),
            ] {
                let error =
                    replica::select::resolve(&tree, &spot, None, &|_, _| false).unwrap_err();
                assert!(error.detail.contains("held-box.invalid:"), "{error:?}");
            }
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
    for held in [false, true] {
        for sill in [false, true] {
            let mut tree = fixture(turn, Quat::IDENTITY, held, true);
            if sill {
                add_sill(&mut tree);
            }
            let result = setdown_result(
                &tree,
                sim::setdown::What::Make(name("test:load")),
                replica::kinds::place::Word::On,
                &[],
            );
            assert!(
                matches!(result, Err(ref e) if e.name == "setdown.no-surface"),
                "an oblique box has no horizontal face and cannot fall through to sill metadata: held={held} sill={sill} {result:?}"
            );
        }
    }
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
fn creator_tilted_geometry_set_and_place_preserve_standing_bodies() {
    check_creator_standing(152);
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
fn creator_tilted_geometry_preserves_seated_and_lying_bodies_and_their_exit() {
    check_creator_slotted(152);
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
fn creator_malformed_tilted_held_geometry_is_refused_atomically() {
    for set in [false, true] {
        let mut w = CreatorGeometry::new();
        let body = creator_body(creator_pose(w.ground, -5000, 0, -10000, Quat::IDENTITY));
        let pose = creator_pose(w.ground, -2500, 750, -10000, quarter_roll());
        let why = w.geometry(set, pose, 152, row(&[1]), &[body]).unwrap_err();
        assert!(why.detail.contains("held-box.invalid"), "{why:?}");
        // Both formats are rejected through the creator boundary, with their own parser's reason.
        let mut legacy = CreatorGeometry::new();
        let body = creator_body(creator_pose(
            legacy.ground,
            -5000,
            0,
            -10000,
            Quat::IDENTITY,
        ));
        let pose = creator_pose(legacy.ground, -2500, 750, -10000, quarter_roll());
        let why = legacy
            .geometry(set, pose, 12, Value::Array(vec![row(&[1])]), &[body])
            .unwrap_err();
        assert_eq!(why.name, "edit.unchecked");
        assert!(why.detail.contains("a solid is"), "{why:?}");
    }
}

#[test]
fn actual_creator_clone_import_keeps_held_geometry_and_obeys_explicit_yaw() {
    // Invoke the production creator planner on synthetic content in its export format.
    let script = r#"
import assert from 'node:assert/strict';
import { cloneFile } from './client/src/creator/things.mjs';
import { importOf } from './client/src/creator/genesis.mjs';
const held = [0,0,0,1000,0,0,0,300,0,0,0,500];
const upright = [[0,0,100,150,0,0,1200]];
for (const mode of ['keep', 'yaw', 'malformed']) {
  const value = mode === 'malformed' ? [1] : held;
  const nodes = [
    { id:'g', kind:'test:ground@1', parent:null, fields:{} },
    { id:'p', kind:'test:load@1', parent:'g', fields:{12:upright,152:value},
      pose:{at:[0,1000000,0],orientation:[759250125,0,0,759250125],support:{which:1,node:'g',height:0}} },
  ];
  const made = cloneFile(nodes, 'p', {at:[2,0], ...(mode === 'yaw' ? {yaw:0} : {})});
  assert.notEqual(made.ok, false);
  const plan = importOf(made.file, {nodes});
  const ops = plan.next();
  assert.equal(ops.length, 1);
  const op = ops[0];
  assert.equal(op.op, 'place');
  assert.deepEqual(op.fields[12], upright);
  assert.deepEqual(op.fields[152], value);
  assert.deepEqual(op.atUm, [2000000,1000000,0]);
  assert.deepEqual(op.orientation, mode === 'yaw' ? [1073741824,0,0,0] : nodes[1].pose.orientation);
  console.log([...op.orientation, ...op.atUm, ...op.fields[152]].join(' '));
}
"#;
    let out = std::process::Command::new("node")
        .args(["--input-type=module", "-e", script])
        .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let lines = String::from_utf8(out.stdout).unwrap();
    assert_eq!(lines.lines().count(), 3);
    for (case, line) in lines.lines().enumerate() {
        let ns: Vec<i64> = line
            .split_whitespace()
            .map(|n| n.parse().unwrap())
            .collect();
        let turn = Quat::new(ns[0], ns[1], ns[2], ns[3]).unwrap();
        let value = row(&ns[7..]);
        if case == 2 {
            let mut w = CreatorGeometry::new();
            let body = creator_body(creator_pose(w.ground, -5000, 0, -10000, Quat::IDENTITY));
            let pose = creator_pose(w.ground, ns[4] / MM, ns[5] / MM, ns[6] / MM, turn);
            let why = w.geometry(false, pose, 152, value, &[body]).unwrap_err();
            assert!(why.detail.contains("held-box.invalid"), "{why:?}");
            continue;
        }
        let mut tree = fixture(turn, Quat::IDENTITY, false, true);
        changes(
            &mut tree,
            vec![
                Change::Set {
                    node: id(3),
                    field: 152,
                    to: value,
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
                            slot: None,
                        },
                        // The fixture's level parent is one metre up; preserve the planner's world pose.
                        position: Vec3::new(ns[4], ns[5] - 1_000_000, ns[6]),
                        orientation: turn,
                        support: Support::Surface {
                            surface: id(2),
                            height: 0,
                        },
                    },
                },
            ],
        );
        let solid = boxes(&tree).remove(0);
        let span = |axis| {
            solid.ring.iter().map(|p| p[axis]).max().unwrap()
                - solid.ring.iter().map(|p| p[axis]).min().unwrap()
        };
        assert_eq!(
            (span(0), span(1)),
            if case == 0 {
                (600_000, 1_000_000)
            } else {
                (200_000, 300_000)
            }
        );
        assert_eq!(
            (solid.y0, solid.y1),
            if case == 0 {
                (0, 2_000_000)
            } else {
                (1_000_000, 2_200_000)
            }
        );
    }
}

#[test]
fn creator_geometry_recut_updates_a_siblings_conditional_floor_headroom() {
    use replica::edit::{Edit, Op, Ref, Spot};
    use replica::world_model::End;
    use sim::ground::scene::{F_WHILE_JOINED, Scene};
    use sim::links::Doors;
    use sim::walk::town::Town;

    for (field, case) in [12, 152].into_iter().flat_map(|field| {
        [
            "set",
            "nested-set",
            "move",
            "container-move",
            "set-move",
            "move-set",
            "turn",
            "clear",
            "unchanged",
            "unrelated",
        ]
        .map(|case| (field, case))
    }) {
        let nested = matches!(
            case,
            "nested-set" | "container-move" | "set-move" | "move-set"
        );
        let blocked = !matches!(case, "clear" | "unchanged" | "unrelated");
        let mut w = CreatorGeometry::new();
        let building = w
            .live
            .tree()
            .node(w.live.tree().handle(w.floor).unwrap())
            .unwrap()
            .parent()
            .unwrap();
        let ground_kind = w
            .live
            .tree()
            .node(w.live.tree().handle(w.ground).unwrap())
            .unwrap()
            .kind()
            .clone();
        // A synthetic joined support at the floor's height, outside its plan. The sibling obstacle is not
        // that support, so changing its box only changes headroom, not the floor's join condition.
        w.world
            .kinds
            .get_mut(ground_kind.as_str())
            .unwrap()
            .slots
            .insert(1, ["thing".into()].into());
        let mut brace = creator_pose(w.ground, -10000, 3000, -10000, Quat::IDENTITY);
        brace.frame.slot = Some(1);
        brace.support = Support::Slot;
        w.setup(
            id(81),
            brace,
            BTreeMap::from([(12, Value::Array(vec![row(&[0, 0, 50, 50, 0, 0, 100])]))]),
        );
        let value = |low: bool| {
            if field == 12 {
                Value::Array(vec![row(&[
                    0,
                    0,
                    500,
                    500,
                    0,
                    if low { -2100 } else { -100 },
                    if low { -1900 } else { 100 },
                ])])
            } else {
                row(&[
                    if low { -2000 } else { 0 },
                    0,
                    0,
                    100,
                    0,
                    0,
                    0,
                    500,
                    0,
                    0,
                    0,
                    500,
                ])
            }
        };
        let turn = if (field == 12) != (case == "turn") {
            Quat::IDENTITY
        } else {
            quarter_roll()
        };
        let building_at = sim::ground::scene::xform_to(
            w.live.tree(),
            w.live.tree().handle(building).unwrap(),
            w.live.tree().handle(w.ground).unwrap(),
        )
        .unwrap();
        let parent = if nested {
            w.setup(
                id(83),
                creator_pose(w.ground, 0, 0, 0, Quat::IDENTITY),
                BTreeMap::new(),
            );
            id(83)
        } else {
            w.ground
        };
        let mut obstacle = creator_pose(parent, 0, 0, 0, turn);
        obstacle.position = building_at
            .point(Vec3::new(5_000_000, 6_000_000, -3_000_000))
            .unwrap();
        let mut fields = BTreeMap::from([(field, value(case == "turn"))]);
        if case == "turn" {
            // Both orientations have authoritative geometry; the turn changes which stored box is read.
            fields.insert(
                if field == 12 { 152 } else { 12 },
                if field == 12 {
                    row(&[0, 0, 0, 100, 0, 0, 0, 500, 0, 0, 0, 500])
                } else {
                    Value::Array(vec![row(&[0, 0, 500, 500, 0, -100, 100])])
                },
            );
        }
        w.setup(id(80), obstacle, fields);
        let header = w.live.header().clone();
        let seed = Part::of_effects(
            header.hash().to_bytes(),
            [
                (
                    w.ground,
                    Change::Set {
                        node: w.ground,
                        field: 13,
                        to: Value::Array(vec![row(&[1, 0, 0, 0])]),
                        by: None,
                    },
                ),
                (
                    w.floor,
                    Change::Set {
                        node: w.floor,
                        field: F_WHILE_JOINED,
                        to: Value::Uint(1),
                        by: None,
                    },
                ),
                (
                    building,
                    Change::Link {
                        link: id(82),
                        ty: name("test:join"),
                        ends: [building, id(81)],
                        owner: End::First,
                        audience: Audience::Everyone,
                    },
                ),
            ]
            .into_iter()
            .enumerate()
            .map(|(k, (node, change))| Effect {
                envelope: Envelope {
                    sequence: w.live.version() + k as u64,
                    at: 0,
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
            })
            .collect(),
        )
        .unwrap();
        let mut before = w.live.tree().frozen();
        before.apply(&header, &seed).unwrap();
        let next = before.next();
        w.live = replica::apply::Replica::restored(header.clone(), before.frozen(), next);
        assert!(
            sim::ground::scene::braced(&before, before.handle(w.floor).unwrap()),
            "field {field}: joined floor starts with headroom"
        );
        let mut town = Town::new(
            before,
            w.ground,
            Doors::new(
                header.clone(),
                replica::tree::Rules {
                    kinds: w.world.kinds.clone(),
                    ..Default::default()
                },
                next,
            ),
        )
        .unwrap();
        let at = Vec3::new(5_000_000, 3_000_000, -3_000_000);
        assert!(
            town.map.spot_near(w.floor, at, 20).is_some(),
            "field {field}: floor initially walkable"
        );
        let op = match case {
            "move" | "container-move" | "turn" => {
                let mut pose = if case == "container-move" {
                    creator_pose(w.ground, 0, 0, 0, Quat::IDENTITY)
                } else {
                    obstacle
                };
                if case == "turn" {
                    pose.orientation = if field == 12 {
                        Quat::IDENTITY
                    } else {
                        quarter_roll()
                    };
                } else {
                    pose.position.y -= 2_000_000;
                }
                Op::Move {
                    node: Ref::Node(if case == "container-move" {
                        id(83)
                    } else {
                        id(80)
                    }),
                    at: Spot {
                        slot: None,
                        position: pose.position,
                        orientation: pose.orientation,
                        support: pose.support,
                    },
                }
            }
            "unrelated" => Op::Set {
                node: Ref::Node(id(80)),
                field: 90,
                to: Value::Uint(1),
            },
            _ => {
                let mut to = value(blocked);
                if case == "clear" {
                    // A real geometry edit above the headroom, with no change in walkability.
                    if let Value::Array(ref mut values) = to {
                        if field == 152 {
                            values[3] = Value::Uint(200);
                        } else if let Value::Array(ref mut solid) = values[0] {
                            solid[2] = Value::Uint(600);
                        }
                    }
                }
                Op::Set {
                    node: Ref::Node(id(80)),
                    field,
                    to,
                }
            }
        };
        let ops = if matches!(case, "set-move" | "move-set") {
            let pose = creator_pose(w.ground, 0, -100, 0, Quat::IDENTITY);
            let moved = Op::Move {
                node: Ref::Node(id(83)),
                at: Spot {
                    slot: None,
                    position: pose.position,
                    orientation: pose.orientation,
                    support: pose.support,
                },
            };
            if case == "set-move" {
                vec![op, moved]
            } else {
                vec![moved, op]
            }
        } else {
            vec![op]
        };
        let checked = replica::edit::check(
            Edit {
                claim: None,
                intent: id(98),
                actor: Actor::Creator(w.world.creator),
                planned: w.live.version(),
                ops,
            },
            &w.live,
            &w.world,
        )
        .unwrap();
        let planned = sim::edit::plan(checked, &w.live, Some(w.ground)).unwrap();
        let committed = sim::edit::commit(
            &mut w.live,
            &mut replica::ids::Minter::new(Scope([0x61; 16])),
            &planned,
            &[],
            1,
        )
        .unwrap();
        if blocked {
            assert_eq!(
                Scene::of(w.live.tree(), w.floor).unwrap_err(),
                "a floor with no surfaces",
                "field {field} {case}: authoritative headroom"
            );
        } else {
            assert!(
                Scene::of(w.live.tree(), w.floor).is_ok(),
                "field {field} {case}"
            );
        }
        let fresh = sim::routes::Map::build(w.live.tree(), w.ground, &|_| 0).unwrap();
        let fresh_stand = fresh.spot_near(w.floor, at, 20).is_some();
        assert_eq!(fresh_stand, !blocked, "field {field} {case}: fresh map");
        let rebuilt = Town::rebuild(
            town.tree.frozen(),
            &header,
            w.ground,
            &town.versions,
            &town.basis(),
            &committed.part,
        )
        .unwrap();
        assert!(
            !rebuilt.whole(),
            "field {field} {case}: rebuild stays local"
        );
        let changed = sim::ground::changed(&town.tree, &committed.part);
        assert_eq!(
            changed.iter().filter(|&&node| node == building).count(),
            usize::from(!matches!(case, "unchanged" | "unrelated")),
            "field {field} {case}: conditional dependency is deduplicated and unchanged edits do not add it"
        );
        town.install(rebuilt, &committed.part).unwrap();
        assert_eq!(
            town.map.spot_near(w.floor, at, 20).is_some(),
            fresh_stand,
            "field {field} {case}: cached map agrees with fresh scene"
        );
    }
}

#[test]
fn sibling_headroom_reparent_cannot_cross_into_a_new_container() {
    let mut tree = fixture(Quat::IDENTITY, Quat::IDENTITY, true, true);
    let before = tree.to_state();
    let next = tree.next();
    let edits = [
        Change::Create {
            node: id(9),
            kind: name("test:load"),
            pose: creator_pose(id(1), 0, 0, 0, Quat::IDENTITY),
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        },
        Change::Reparent {
            node: id(3),
            from: Frame {
                node: id(2),
                slot: None,
            },
            pose: creator_pose(id(9), 0, 0, 0, Quat::IDENTITY),
        },
    ];
    let part = Part::of_effects(
        header().hash().to_bytes(),
        edits
            .into_iter()
            .enumerate()
            .map(|(i, change)| Effect {
                envelope: Envelope {
                    sequence: next + i as u64,
                    at: 1,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node: if i == 0 { id(1) } else { id(3) },
                },
                body: Body::Changes(vec![ChangeRec {
                    change,
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            })
            .collect(),
    )
    .unwrap();
    let refused = tree.apply(&header(), &part).unwrap_err();
    assert_eq!(refused.name, "crosses-nodes");
    assert_eq!(
        tree.to_state(),
        before,
        "refused batch is atomic, including the new container"
    );
    assert_eq!(tree.next(), next);
}

// Main observations are preserved at a7033dcfe. The approved projection changes the three box observations
// and ordinary tilted shape gap, ground placement, obstacle feet, supporting faces and joined height.
// Front/Behind and the no-box sill remain historical pins, not general acceptance.
#[test]
fn approved_projection_updates_boxes_shape_gap_and_ground_placement() {
    use replica::kinds::place::Word;
    use replica::select::{Answer, Spot};
    use sim::setdown::What;
    let mut got: Vec<(&str, String)> = Vec::new();
    let mut record = |case, value: String| got.push((case, value));
    let turn = quarter_roll();
    let tree = fixture(turn, Quat::IDENTITY, false, true);
    record("solid", format!("{:?}", signature(&boxes(&tree))));
    let mut under = tree.frozen();
    changes(
        &mut under,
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
    record("under-slots", format!("{:?}", signature(&boxes(&under))));
    let opposing = fixture(
        Quat::new(759_250_125, 0, 0, -759_250_125).unwrap(),
        turn,
        true,
        true,
    );
    record(
        "level-world-tilted-reader",
        format!(
            "{:?}",
            signature(
                &solids_under(
                    &opposing,
                    opposing.handle(id(3)).unwrap(),
                    opposing.handle(id(2)).unwrap(),
                )
                .unwrap()
            )
        ),
    );
    let mut outlined = tree.frozen();
    changes(
        &mut outlined,
        vec![Change::Set {
            node: id(3),
            field: replica::select::F_OUTLINE,
            to: Value::Array(vec![
                row(&[-800, -900]),
                row(&[800, -900]),
                row(&[800, 900]),
                row(&[-800, 900]),
            ]),
            by: None,
        }],
    );
    for (case, spot) in [
        ("front", Spot::Front(id(3))),
        ("behind", Spot::Behind(id(3))),
    ] {
        let result = replica::select::resolve(&outlined, &spot, None, &|_, _| false)
            .map(|r| match r.answer {
                Answer::Point { at } => at,
                _ => panic!("point"),
            })
            .map_err(|e| (e.name, e.detail));
        record(case, format!("{result:?}"));
    }
    record(
        "outline-gap",
        format!(
            "{:?}",
            replica::select::gap(&outlined, id(3), id(1), Vec3::new(-2_000_000, 0, 0),)
                .map_err(|e| (e.name, e.detail))
        ),
    );
    let chosen = |tree: &Tree, what, word| {
        setdown_result(tree, what, word, &[])
            .map(|r| {
                (
                    r.chosen.pose.position,
                    r.chosen.pose.orientation.parts(),
                    r.chosen.ring,
                    r.chosen.k,
                )
            })
            .map_err(|e| (e.name, e.detail))
    };
    record(
        "ground",
        format!(
            "{:?}",
            chosen(&held_tree(turn, false), What::Held(id(3)), Word::Here)
        ),
    );
    record(
        "top",
        format!(
            "{:?}",
            chosen(&tree, What::Make(name("test:load")), Word::On)
        ),
    );
    let mut sill = fixture(turn, Quat::IDENTITY, false, false);
    changes(
        &mut sill,
        vec![
            Change::Set {
                node: id(3),
                field: sim::setdown::F_WIDTH,
                to: integer(1000),
                by: None,
            },
            Change::Set {
                node: id(3),
                field: sim::setdown::F_SILL,
                to: integer(600),
                by: None,
            },
        ],
    );
    record(
        "sill",
        format!(
            "{:?}",
            chosen(&sill, What::Make(name("test:load")), Word::On)
        ),
    );
    let [w, _, y, _] = Quat::from_yaw_mdeg(30_000).unwrap().parts();
    let mut ordered = fixture(Quat::new(w, 0, 0, y).unwrap(), Quat::IDENTITY, false, true);
    changes(
        &mut ordered,
        vec![Change::Set {
            node: id(3),
            field: 12,
            to: Value::Array(vec![
                row(&[-2000, 0, 500, 500, 0, 0, 1000]),
                row(&[2000, 0, 500, 500, 0, 0, 900]),
            ]),
            by: None,
        }],
    );
    record(
        "top-order",
        format!(
            "{:?}",
            chosen(&ordered, What::Make(name("test:load")), Word::On)
        ),
    );
    let mut obstacle = tree.frozen();
    changes(
        &mut obstacle,
        vec![Change::Reparent {
            node: id(2),
            from: Frame {
                node: id(1),
                slot: None,
            },
            pose: Pose {
                frame: Frame {
                    node: id(1),
                    slot: None,
                },
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: id(1),
                    height: 0,
                },
            },
        }],
    );
    changes(
        &mut obstacle,
        vec![Change::Create {
            node: id(7),
            kind: name("test:load"),
            pose: Pose {
                frame: Frame {
                    node: id(1),
                    slot: None,
                },
                position: Vec3::new(500_000, 0, 0),
                orientation: turn,
                support: Support::Surface {
                    surface: id(1),
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::from([(12, Value::Array(vec![row(&[0, 0, 100, 150, 0, 0, 1200])]))]),
        }],
    );
    record(
        "obstacle",
        format!(
            "{:?}",
            chosen(&obstacle, What::Make(name("test:load")), Word::Here)
        ),
    );
    // Keep the slotted support outside the floor plan, separating join-height selection from headroom.
    let mut joined = fixture(Quat::IDENTITY, Quat::IDENTITY, false, false);
    let create =
        |node, parent, slot: Option<u64>, position: Vec3, orientation, fields| Change::Create {
            node,
            kind: name("test:load"),
            pose: Pose {
                frame: Frame { node: parent, slot },
                position,
                orientation,
                support: if slot.is_some() {
                    Support::Slot
                } else {
                    Support::Surface {
                        surface: parent,
                        height: position.y,
                    }
                },
            },
            audience: Audience::Everyone,
            fields,
        };
    changes(
        &mut joined,
        vec![
            Change::Set {
                node: id(2),
                field: 13,
                to: Value::Array(vec![row(&[1, 0, 0, 0])]),
                by: None,
            },
            create(
                id(4),
                id(3),
                None,
                Vec3::ZERO,
                Quat::IDENTITY,
                BTreeMap::from([
                    (sim::ground::scene::F_WHILE_JOINED, integer(1)),
                    (
                        14,
                        Value::Array(vec![Value::Array(vec![
                            integer(0),
                            Value::Array(vec![
                                row(&[-500, -500]),
                                row(&[500, -500]),
                                row(&[500, 500]),
                                row(&[-500, 500]),
                            ]),
                        ])]),
                    ),
                ]),
            ),
            create(
                id(5),
                id(2),
                Some(1),
                Vec3::new(5_000_000, 400_000, 0),
                turn,
                BTreeMap::from([(12, Value::Array(vec![row(&[0, 0, 100, 150, 0, 0, 1200])]))]),
            ),
            Change::Link {
                link: id(6),
                ty: name("test:join"),
                ends: [id(3), id(5)],
                owner: replica::world_model::End::First,
                audience: Audience::Everyone,
            },
        ],
    );
    record(
        "joined",
        format!(
            "{}",
            sim::ground::scene::braced(&joined, joined.handle(id(4)).unwrap())
        ),
    );
    for (case, value) in &got {
        println!("LEGACY {case} {value:?}");
    }
    let expected: Vec<(&str, &str)> = vec![
        (
            "solid",
            "[([[0, -150000], [0, 150000], [-1200000, 150000], [-1200000, -150000]], 900000, 1100000)]",
        ),
        (
            "under-slots",
            "[([[0, -250000], [-700000, -250000], [-700000, -350000], [0, -350000]], 650000, 750000), ([[0, 350000], [-700000, 350000], [-700000, 250000], [0, 250000]], 1250000, 1350000)]",
        ),
        (
            "level-world-tilted-reader",
            "[([[1200000, -150000], [1200000, 150000], [0, 150000], [0, -150000]], -100000, 100000)]",
        ),
        ("front", "Ok([0, 750000])"),
        ("behind", "Ok([0, -750000])"),
        ("outline-gap", "Ok(800000)"),
        (
            "ground",
            "Ok((Vec3 { x: -86603, y: 100000, z: -50000 }, [759250125, 0, 0, 759250125], 1, 4))",
        ),
        (
            "top",
            "Ok((Vec3 { x: 100000, y: 600000, z: 0 }, [759250125, 0, 0, -759250125], 0, 0))",
        ),
        (
            "sill",
            "Ok((Vec3 { x: 600000, y: 600000, z: 0 }, [1073741824, 0, 0, 0], 0, 0))",
        ),
        (
            "top-order",
            "Err((\"setdown.no-surface\", \"55:3 has no top\"))",
        ),
        (
            "obstacle",
            "Ok((Vec3 { x: 0, y: 0, z: 200000 }, [1073741824, 0, 0, 0], 2, 0))",
        ),
        ("joined", "false"),
    ];
    assert_eq!(
        got.iter()
            .map(|(case, value)| (*case, value.as_str()))
            .collect::<Vec<_>>(),
        expected
    );
}

// The approved #5583 projection is measured in the composed reader frame, independently of held selection.
#[test]
fn approved_ordinary_field12_projects_eight_corners_in_the_reader_frame() {
    let fields = BTreeMap::from([(
        12,
        Value::Array(vec![row(&[200, -300, 100, 150, 0, -400, 800])]),
    )]);
    let at = Vec3::new(7_000_000, 11_000_000, 13_000_000);
    for world in [Quat::IDENTITY, quarter_roll()] {
        let boxes = replica::kinds::solid::in_frame(&fields, at, quarter_roll(), world).unwrap();
        assert_eq!(boxes.len(), 1);
        let b = &boxes[0];
        assert_eq!((b.y0, b.y1), (11_100_000, 11_300_000));
        assert_eq!(b.ring.iter().map(|p| p[0]).min(), Some(6_200_000));
        assert_eq!(b.ring.iter().map(|p| p[0]).max(), Some(7_400_000));
        assert_eq!(b.ring.iter().map(|p| p[1]).min(), Some(12_550_000));
        assert_eq!(b.ring.iter().map(|p| p[1]).max(), Some(12_850_000));
    }
    // Level readers retain the exact old ring order and band, even with a tilted actual world frame.
    let level =
        replica::kinds::solid::in_frame(&fields, at, Quat::IDENTITY, quarter_roll()).unwrap();
    assert_eq!(
        level[0],
        replica::kinds::solid::Solid {
            ring: [
                [7_100_000, 12_550_000],
                [7_300_000, 12_550_000],
                [7_300_000, 12_850_000],
                [7_100_000, 12_850_000]
            ],
            y0: 10_600_000,
            y1: 11_800_000,
        }
    );
    // Two opposing ancestor/local turns are level in the world but tilted in the parent's reader frame.
    let tree = fixture(
        Quat::new(759_250_125, 0, 0, -759_250_125).unwrap(),
        quarter_roll(),
        false,
        true,
    );
    let b = solids_under(
        &tree,
        tree.handle(id(3)).unwrap(),
        tree.handle(id(2)).unwrap(),
    )
    .unwrap();
    assert_eq!((b[0].y0, b[0].y1), (-100_000, 100_000));
    assert_eq!(b[0].ring.iter().map(|p| p[0]).max(), Some(1_200_000));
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
fn ordinary_tilted_selection_uses_projected_boxes_for_gaps_and_goals() {
    use replica::select::{Anchor, Answer, Spot};
    for (local, parent, tilted) in [
        (quarter_roll(), Quat::IDENTITY, true),
        (Quat::IDENTITY, quarter_roll(), true),
        (Quat::IDENTITY, Quat::IDENTITY, false),
        (Quat::from_yaw_mdeg(90_000).unwrap(), Quat::IDENTITY, false),
    ] {
        for outline in [false, true] {
            let mut tree = fixture(local, parent, false, true);
            if outline {
                changes(
                    &mut tree,
                    vec![Change::Set {
                        node: id(3),
                        field: replica::select::F_OUTLINE,
                        to: Value::Array(vec![
                            row(&[-800, -900]),
                            row(&[800, -900]),
                            row(&[800, 900]),
                            row(&[-800, 900]),
                        ]),
                        by: None,
                    }],
                );
            }
            let left = if tilted {
                -1_200_000
            } else if outline {
                if local == Quat::IDENTITY {
                    -800_000
                } else {
                    -900_000
                }
            } else if local == Quat::IDENTITY {
                -100_000
            } else {
                -150_000
            };
            let read_point = |spot| {
                let resolved =
                    replica::select::resolve(&tree, &spot, Some([-2_000_000, 0]), &|_, _| false)
                        .unwrap();
                let Answer::Point { at } = resolved.answer else {
                    panic!("point");
                };
                at
            };
            assert_eq!(
                replica::select::gap(&tree, id(3), id(1), Vec3::new(-2_000_000, 0, 0)).unwrap(),
                left + 2_000_000,
                "local={local:?} parent={parent:?} outline={outline}"
            );
            assert_eq!(
                read_point(Spot::Middle(id(3))),
                [if tilted { -600_000 } else { 0 }, 0]
            );
            assert_eq!(
                read_point(Spot::By {
                    node: id(3),
                    toward: Anchor::Me
                }),
                [left - 600_000, 0]
            );
            if tilted {
                assert_eq!(
                    replica::select::gap(&tree, id(3), id(1), Vec3::new(-600_000, 0, 0)).unwrap(),
                    0,
                    "inside the actual turned box"
                );
            }
        }
    }
}

#[test]
fn tilted_selection_without_boxes_keeps_its_authored_shape_fallback() {
    use replica::select::{Answer, Spot};
    let mut tree = fixture(quarter_roll(), Quat::IDENTITY, false, false);
    changes(
        &mut tree,
        vec![Change::Set {
            node: id(3),
            field: replica::select::F_OUTLINE,
            to: Value::Array(vec![
                row(&[-800, -900]),
                row(&[800, -900]),
                row(&[800, 900]),
                row(&[-800, 900]),
            ]),
            by: None,
        }],
    );
    let read = |tree: &Tree| {
        let gap = replica::select::gap(tree, id(3), id(1), Vec3::new(-2_000_000, 0, 0)).unwrap();
        let Answer::Point { at } =
            replica::select::resolve(tree, &Spot::Middle(id(3)), None, &|_, _| false)
                .unwrap()
                .answer
        else {
            panic!("point");
        };
        let along_z = replica::select::gap(tree, id(3), id(1), Vec3::new(0, 0, 2_000_000)).unwrap();
        (gap, at, along_z)
    };
    assert_eq!(read(&tree), (2_000_000, [0, 0], 1_100_000));
    changes(
        &mut tree,
        vec![Change::Set {
            node: id(3),
            field: 12,
            to: Value::Array(vec![]),
            by: None,
        }],
    );
    assert_eq!(read(&tree), (2_000_000, [0, 0], 1_100_000));
}

#[test]
fn ordinary_tilted_set_down_places_its_actual_bottom_on_the_ground() {
    use replica::kinds::place::Word;
    for yaw in [0, 37_000, 90_000] {
        let turn = Quat::from_yaw_mdeg(yaw)
            .unwrap()
            .then(quarter_roll())
            .unwrap();
        for ancestor in [false, true] {
            let mut tree = held_tree(if ancestor { Quat::IDENTITY } else { turn }, false);
            if ancestor {
                changes(
                    &mut tree,
                    vec![Change::Reparent {
                        node: id(2),
                        from: Frame {
                            node: id(1),
                            slot: None,
                        },
                        pose: creator_pose(id(1), 0, 1000, 0, turn),
                    }],
                );
            }
            let before = tree.to_state();
            let down = setdown(&tree, sim::setdown::What::Held(id(3)), Word::Here, &[]);
            assert_eq!((down.chosen.parent, down.chosen.surface), (id(1), id(1)));
            assert_eq!(
                down.chosen.pose.orientation, turn,
                "yaw={yaw} ancestor={ancestor}"
            );
            let n = tree.node(tree.handle(id(3)).unwrap()).unwrap();
            assert!(!n.fields().contains_key(&F_HELD_BOX));
            let boxes = replica::kinds::solid::now(
                n.fields(),
                down.chosen.pose.position,
                down.chosen.pose.orientation,
            )
            .unwrap();
            assert_eq!(
                boxes.iter().map(|b| b.y0).min(),
                Some(0),
                "actual bottom on the flat chosen surface: yaw={yaw} ancestor={ancestor}"
            );
            assert_eq!(
                down.chosen.pose.position.y, 100_000,
                "the turned half-width lifts the node by 100 mm"
            );
            assert_eq!(
                tree.to_state(),
                before,
                "planning writes neither poses nor held data"
            );
        }
    }
}

#[test]
fn ordinary_set_down_uses_the_level_destination_not_the_current_tilt() {
    use replica::kinds::place::{Facing, Word};
    let plans: Vec<_> = [Quat::IDENTITY, quarter_roll()]
        .into_iter()
        .map(|current| {
            let mut tree = held_tree(current, false);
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
                &[],
                Facing::Toward(id(1)),
                [500, 500],
            )
            .unwrap()
        })
        .collect();
    assert!(!replica::kinds::solid::tilted(plans[1].chosen.pose.orientation).unwrap());
    assert_eq!(
        plans[0].chosen.pose.position.y, 0,
        "the level authored-origin behavior stays unchanged"
    );
    assert_eq!(plans[0].chosen, plans[1].chosen);
    assert_eq!(plans[0].entries, plans[1].entries);
}

fn ordinary_obstacle_tree(turn: Quat, fields: BTreeMap<u64, Value>, position: [i64; 3]) -> Tree {
    let mut tree = held_tree(Quat::IDENTITY, false);
    changes(
        &mut tree,
        vec![
            Change::Set {
                node: id(3),
                field: F_SOLIDS,
                to: Value::Array(vec![row(&[0, 0, 50, 50, 0, 0, 100])]),
                by: None,
            },
            Change::Create {
                node: id(7),
                kind: name("test:load"),
                pose: creator_pose(id(1), position[0], position[1], position[2], turn),
                audience: Audience::Everyone,
                fields,
            },
        ],
    );
    tree
}

#[test]
fn set_down_avoids_an_ordinary_tilted_obstacles_actual_footprint() {
    use replica::kinds::{place::Word, solid};
    for turn in [Quat::IDENTITY, quarter_roll()] {
        let tree = ordinary_obstacle_tree(
            turn,
            BTreeMap::from([(
                F_SOLIDS,
                Value::Array(vec![row(&[0, 0, 100, 150, 0, 0, 1200])]),
            )]),
            [500, 0, 0],
        );
        let before = tree.to_state();
        let down = setdown(&tree, sim::setdown::What::Held(id(3)), Word::Here, &[]);
        assert_eq!((down.chosen.parent, down.chosen.surface), (id(1), id(1)));
        let item = tree.node(tree.handle(id(3)).unwrap()).unwrap();
        let obstacle = tree.node(tree.handle(id(7)).unwrap()).unwrap();
        let placed = solid::now(
            item.fields(),
            down.chosen.pose.position,
            down.chosen.pose.orientation,
        )
        .unwrap();
        let fixed = solid::now(obstacle.fields(), Vec3::new(500_000, 0, 0), turn).unwrap();
        assert_eq!(
            placed.iter().map(|b| b.y0).min(),
            Some(0),
            "supported on the chosen flat ground"
        );
        for a in &placed {
            for b in &fixed {
                let separated = (0..2).any(|axis| {
                    a.ring.iter().map(|p| p[axis]).max().unwrap()
                        <= b.ring.iter().map(|p| p[axis]).min().unwrap()
                        || b.ring.iter().map(|p| p[axis]).max().unwrap()
                            <= a.ring.iter().map(|p| p[axis]).min().unwrap()
                });
                assert!(
                    separated,
                    "actual box footprints overlap: turn={turn:?} chosen={:?} placed={a:?} obstacle={b:?}",
                    down.chosen.pose.position
                );
            }
        }
        if turn == Quat::IDENTITY {
            assert_eq!(
                down.chosen.pose.position,
                Vec3::new(0, 0, 100_000),
                "unchanged level choice"
            );
        }
        assert_eq!(tree.to_state(), before);
    }
}

#[test]
fn set_down_obstacles_keep_empty_box_outline_fallback_and_reject_malformed_held_data() {
    use replica::kinds::place::Word;
    let baseline = setdown(
        &held_tree(Quat::IDENTITY, false),
        sim::setdown::What::Held(id(3)),
        Word::Here,
        &[],
    );
    for turn in [Quat::IDENTITY, quarter_roll()] {
        let plans: Vec<_> = [
            BTreeMap::new(),
            BTreeMap::from([(F_SOLIDS, Value::Array(vec![]))]),
        ]
        .into_iter()
        .map(|fields| {
            let tree = ordinary_obstacle_tree(turn, fields, [0, 0, 100]);
            setdown(&tree, sim::setdown::What::Held(id(3)), Word::Here, &[])
        })
        .collect();
        assert_eq!(plans[0].chosen, plans[1].chosen);
        assert_eq!(plans[0].entries, plans[1].entries);
        assert_ne!(
            plans[0].chosen.pose.position, baseline.chosen.pose.position,
            "kind outline blocks the otherwise first choice"
        );
        let tree = ordinary_obstacle_tree(
            turn,
            BTreeMap::from([(F_HELD_BOX, Value::Array(vec![]))]),
            [0, 0, 100],
        );
        let result = setdown_result(&tree, sim::setdown::What::Held(id(3)), Word::Here, &[]);
        assert!(
            matches!(result, Err(ref e) if e.detail.contains("held-box.invalid")),
            "malformed obstacle must be refused before fallback: {result:?}"
        );
    }
}

fn add_sill(tree: &mut Tree) {
    changes(
        tree,
        vec![
            Change::Set {
                node: id(3),
                field: sim::setdown::F_WIDTH,
                to: integer(1000),
                by: None,
            },
            Change::Set {
                node: id(3),
                field: sim::setdown::F_SILL,
                to: integer(600),
                by: None,
            },
        ],
    );
}

#[test]
fn ordinary_top_orders_actual_world_faces_and_keeps_level_row_order() {
    use replica::kinds::place::Word;
    for turn in [Quat::IDENTITY, quarter_roll()] {
        let mut tree = fixture(turn, Quat::IDENTITY, false, true);
        changes(
            &mut tree,
            vec![Change::Set {
                node: id(3),
                field: F_SOLIDS,
                to: Value::Array(vec![
                    row(&[-2000, 0, 500, 500, 0, 0, 1000]),
                    row(&[2000, 0, 500, 500, 0, 0, 900]),
                ]),
                by: None,
            }],
        );
        let down = setdown(
            &tree,
            sim::setdown::What::Make(name("test:load")),
            Word::On,
            &[],
        );
        let parent = sim::ground::scene::xform_to(
            &tree,
            tree.handle(down.chosen.parent).unwrap(),
            tree.root(),
        )
        .unwrap();
        let at = parent.point(down.chosen.pose.position).unwrap();
        assert_eq!(down.chosen.surface, id(3));
        assert_eq!((down.chosen.ring, down.chosen.k), (0, 0));
        if turn == Quat::IDENTITY {
            assert_eq!(
                at,
                Vec3::new(-2_000_000, 2_000_000, 0),
                "level retains the first row's higher authored top"
            );
        } else {
            assert_eq!(
                at,
                Vec3::new(-450_000, 3_500_000, 0),
                "after rolling, the second row has the highest actual fitting face"
            );
            assert!((-850_000..=-50_000).contains(&at.x) && at.z.abs() <= 450_000);
        }
    }
}

#[test]
fn ordinary_top_keeps_absent_and_empty_sill_fallback_but_validates_held_data() {
    use replica::kinds::place::Word;
    for turn in [Quat::IDENTITY, quarter_roll()] {
        let mut missing = fixture(turn, Quat::IDENTITY, false, false);
        add_sill(&mut missing);
        let mut empty = missing.frozen();
        changes(
            &mut empty,
            vec![Change::Set {
                node: id(3),
                field: F_SOLIDS,
                to: Value::Array(vec![]),
                by: None,
            }],
        );
        let plans: Vec<_> = [&missing, &empty]
            .into_iter()
            .map(|tree| {
                setdown(
                    tree,
                    sim::setdown::What::Make(name("test:load")),
                    Word::On,
                    &[],
                )
            })
            .collect();
        assert_eq!(plans[0].chosen, plans[1].chosen);
        assert_eq!(plans[0].entries, plans[1].entries);
        assert_eq!(
            plans[0].chosen.pose.position,
            if turn == Quat::IDENTITY {
                Vec3::new(0, 600_000, 0)
            } else {
                Vec3::new(600_000, 600_000, 0)
            },
            "historical sill pose"
        );
        assert_eq!((plans[0].chosen.ring, plans[0].chosen.k), (0, 0));
        for mut tree in [missing, empty] {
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
                Word::On,
                &[],
            );
            assert!(
                matches!(result, Err(ref e) if e.detail.contains("held-box.invalid")),
                "validate malformed152 before sill fallback: {result:?}"
            );
        }
    }
}

fn joined_height_tree(
    parent_turn: Quat,
    part_turn: Quat,
    height: i64,
    held: bool,
    boxed: bool,
) -> Tree {
    let mut tree = fixture(Quat::IDENTITY, parent_turn, false, false);
    let mut fields = BTreeMap::from([(
        F_SOLIDS,
        Value::Array(vec![row(&[0, 0, 100, 150, 0, 0, 1200])]),
    )]);
    if !boxed {
        fields.remove(&F_SOLIDS);
    }
    if held {
        fields.insert(
            F_HELD_BOX,
            row(&[0, 0, 0, 1000, 0, 0, 0, 300, 0, 0, 0, 500]),
        );
    }
    changes(
        &mut tree,
        vec![
            Change::Set {
                node: id(2),
                field: 13,
                to: Value::Array(vec![row(&[1, 0, 0, 0])]),
                by: None,
            },
            Change::Create {
                node: id(4),
                kind: name("test:load"),
                pose: creator_pose(id(3), 0, 0, 0, Quat::IDENTITY),
                audience: Audience::Everyone,
                fields: BTreeMap::from([
                    (sim::ground::scene::F_WHILE_JOINED, integer(1)),
                    (
                        14,
                        Value::Array(vec![Value::Array(vec![
                            integer(0),
                            Value::Array(vec![
                                row(&[-500, -500]),
                                row(&[500, -500]),
                                row(&[500, 500]),
                                row(&[-500, 500]),
                            ]),
                        ])]),
                    ),
                ]),
            },
            Change::Create {
                node: id(5),
                kind: name("test:load"),
                pose: Pose {
                    frame: Frame {
                        node: id(2),
                        slot: Some(1),
                    },
                    position: Vec3::new(5_000_000, height * MM, 0),
                    orientation: part_turn,
                    support: Support::Slot,
                },
                audience: Audience::Everyone,
                fields,
            },
            Change::Link {
                link: id(6),
                ty: name("test:join"),
                ends: [id(3), id(5)],
                owner: replica::world_model::End::First,
                audience: Audience::Everyone,
            },
        ],
    );
    tree
}

#[test]
fn joined_ordinary_tilted_height_uses_the_parent_frame_band() {
    for (turn, height, expected) in [
        (Quat::IDENTITY, 400, true),
        (Quat::IDENTITY, 601, false),
        (quarter_roll(), 0, true),
        (quarter_roll(), 400, false),
    ] {
        let tree = joined_height_tree(Quat::IDENTITY, turn, height, false, true);
        let n = tree.node(tree.handle(id(5)).unwrap()).unwrap();
        let boxes = replica::kinds::solid::in_frame(
            n.fields(),
            Vec3::new(5_000_000, height * MM, 0),
            turn,
            turn,
        )
        .unwrap();
        if turn == quarter_roll() {
            assert_eq!(
                (boxes[0].y0, boxes[0].y1),
                ((height - 100) * MM, (height + 100) * MM)
            );
        }
        assert_eq!(
            sim::ground::scene::braced(&tree, tree.handle(id(4)).unwrap()),
            expected,
            "height={height} turn={turn:?}: linked sibling lies outside headroom plan"
        );
    }
}

#[test]
fn joined_height_projects_in_the_common_parent_but_selects_held_in_world() {
    let inverse = Quat::new(759_250_125, 0, 0, -759_250_125).unwrap();
    for (local, height, selected, expected) in [
        (Quat::IDENTITY, 0, true, true),
        (Quat::IDENTITY, 400, true, false),
        (inverse, 400, false, false),
    ] {
        let tree = joined_height_tree(quarter_roll(), local, height, true, true);
        let part = tree.handle(id(5)).unwrap();
        let world = sim::ground::scene::xform_to(&tree, part, tree.root()).unwrap();
        let parent =
            sim::ground::scene::xform_to(&tree, part, tree.handle(id(2)).unwrap()).unwrap();
        let n = tree.node(part).unwrap();
        assert_eq!(
            replica::kinds::solid::uses_held(n.fields(), world.rot).unwrap(),
            selected
        );
        let boxes =
            replica::kinds::solid::in_frame(n.fields(), parent.pos, parent.rot, world.rot).unwrap();
        assert_eq!(boxes.iter().any(|b| b.y0 <= 0 && 0 <= b.y1), expected);
        assert_eq!(
            sim::ground::scene::braced(&tree, tree.handle(id(4)).unwrap()),
            expected,
            "join height belongs to the common parent, not world y: local={local:?} height={height}"
        );
    }
}

#[test]
fn joined_empty_ordinary_boxes_keep_exact_origin_and_malformed_held_boxes_fail_closed() {
    for turn in [Quat::IDENTITY, quarter_roll()] {
        for height in [0, 1] {
            for empty in [false, true] {
                let mut tree = joined_height_tree(Quat::IDENTITY, turn, height, false, false);
                if empty {
                    changes(
                        &mut tree,
                        vec![Change::Set {
                            node: id(5),
                            field: F_SOLIDS,
                            to: Value::Array(vec![]),
                            by: None,
                        }],
                    );
                }
                assert_eq!(
                    sim::ground::scene::braced(&tree, tree.handle(id(4)).unwrap()),
                    height == 0,
                    "no-box exact-origin rule: turn={turn:?} height={height} empty={empty}"
                );
                changes(
                    &mut tree,
                    vec![Change::Set {
                        node: id(5),
                        field: F_HELD_BOX,
                        to: Value::Array(vec![]),
                        by: None,
                    }],
                );
                assert!(
                    !sim::ground::scene::braced(&tree, tree.handle(id(4)).unwrap()),
                    "malformed152 does not fall through to exact-origin rule"
                );
            }
        }
    }
}
