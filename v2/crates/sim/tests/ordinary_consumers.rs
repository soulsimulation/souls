//! Ordinary selection and placement consumers of the shared posed field-12 geometry.

use std::collections::BTreeMap;

use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, schema_hash,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Purpose, Scope};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::tree::Tree;
use replica::world_model::Audience;
use sim::ground::scene::F_SOLIDS;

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
    bodies: &[(Vec3, replica::kinds::sizes::Size)],
) -> sim::setdown::SetDown {
    setdown_result(tree, what, word, bodies).unwrap()
}

fn setdown_result(
    tree: &Tree,
    what: sim::setdown::What,
    word: replica::kinds::place::Word,
    bodies: &[(Vec3, replica::kinds::sizes::Size)],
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
    bodies: &[(Vec3, replica::kinds::sizes::Size)],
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
        reach: None,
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

fn quarter_roll() -> Quat {
    let [w, _, y, _] = Quat::from_yaw_mdeg(90_000).unwrap().parts();
    Quat::new(w, 0, 0, y).unwrap()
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
fn set_down_obstacles_keep_empty_box_outline_fallback() {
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
    }
}
