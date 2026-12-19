//! Ordinary horizontal support faces; collision envelopes are not supporting surfaces.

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

fn quarter_roll() -> Quat {
    let [w, _, y, _] = Quat::from_yaw_mdeg(90_000).unwrap().parts();
    Quat::new(w, 0, 0, y).unwrap()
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
fn ordinary_quarter_roll_uses_its_actual_horizontal_top() {
    {
        let held = false;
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
fn ordinary_oblique_box_has_no_support_face_even_with_a_sill() {
    let [w, _, y, _] = Quat::from_yaw_mdeg(30_000).unwrap().parts();
    let turn = Quat::new(w, 0, 0, y).unwrap();
    {
        let held = false;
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
fn ordinary_top_keeps_absent_and_empty_sill_fallback() {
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
    }
}
