//! Creator pose and removal safety for ordinary carried loads, extracted under #5849.
//! Uses actual Engine Lift and guarded native edits; no served transport is claimed.

use std::collections::BTreeMap;

use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, schema_hash,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Purpose, Scope};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json::{self, Value as Json};
use replica::tree::{Rules, Tree};
use replica::world_model::{Audience, Kind};
use sim::activity::Activities;
use sim::activity::carry::grips;
use sim::structure::Structure;
use worldd::assembly::Assembly;

const RAMP: &str = r#"{
 "format":"souls-entry/1", "kind":"test:ramp", "owner":"thing",
 "state":{"hold_crew":{"n":28,"type":"int","unit":"count","default":2,"audience":{"rule":"everyone"}}},
 "links":{"joint":{"n":1,"from":"test:post","most":1,"most_per":1,"audience":{"rule":"everyone"}}},
 "points":{
   "end":{"role":"joint","connector":"end","mates":"seat","at_mm":[1000,600,0]},
   "back":{"role":"grip","at_mm":[-1000,0,0]},
   "front":{"role":"grip","at_mm":[1000,600,0]}
 },
 "geometry":{"bounds_mm":[2000,600,1000]}, "motion":{"how":"two_hands"}
}"#;
const POST: &str = r#"{
 "format":"souls-entry/1", "kind":"test:post", "owner":"thing",
 "state":{"hold_crew":{"n":28,"type":"int","unit":"count","default":2,"audience":{"rule":"everyone"}}},
 "points":{"seat":{"role":"joint","connector":"seat","mates":"end","at_mm":[0,600,0]},
 "back":{"role":"grip","at_mm":[-1000,0,0]},"front":{"role":"grip","at_mm":[1000,0,0]}},
 "geometry":{"bounds_mm":[2000,600,1000]},"motion":{"how":"two_hands"},
 "children":{"crew":{"kind":"test:crew","most":2}}
}"#;

fn id(n: u64) -> Id {
    Id::new(Scope([0x52; 16]), n).unwrap()
}
fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}
fn full(s: &str) -> Name {
    name(&format!("{s}@1220{}", "52".repeat(32)))
}

fn entry(held: bool) -> Json {
    let mut e = json::parse(RAMP).unwrap();
    if held {
        let Json::Obj(fields) = &mut e else {
            unreachable!()
        };
        let (_, Json::Obj(g)) = fields.iter_mut().find(|(k, _)| k == "geometry").unwrap() else {
            unreachable!()
        };
        g.push((
            "held_mm".into(),
            Json::Arr([2100, 60, 120, 1000].map(Json::Int).to_vec()),
        ));
    }
    e
}

fn fixture_at(standing: bool) -> (Tree, Header, Rules, Assembly, Activities) {
    let header = Header::read(
        &encode(&Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"held-box-guard/1").to_bytes()),
            ),
            (2, Value::Bytes(schema_hash().to_bytes())),
            (3, Value::Bytes(id(1).scope().0.to_vec())),
            (4, id(1).to_value()),
            (5, Value::Uint(0)),
            (
                6,
                Value::Array(
                    [
                        "eden:ground",
                        "test:crew",
                        "test:ramp",
                        "test:walker",
                        "test:post",
                        "test:bay",
                    ]
                    .map(|s| Value::Text(full(s)))
                    .to_vec(),
                ),
            ),
            (7, Value::Array(vec![])),
        ])))
        .unwrap(),
    )
    .unwrap();
    let rules = Rules {
        souls: [id(10), id(11)].into(),
        kinds: BTreeMap::from([
            (
                full("test:post").as_str().into(),
                Kind {
                    owner: "thing".into(),
                    children: ["test:crew".into()].into(),
                    ..Kind::default()
                },
            ),
            (
                full("test:bay").as_str().into(),
                Kind {
                    owner: "thing".into(),
                    slots: BTreeMap::from([(1, ["test:post".into()].into())]),
                    ..Kind::default()
                },
            ),
            (
                full("test:walker").as_str().into(),
                Kind {
                    owner: "family".into(),
                    ..Kind::default()
                },
            ),
            (
                full("eden:ground").as_str().into(),
                Kind {
                    owner: "place".into(),
                    children: ["test:crew".into(), "thing".into(), "body".into()].into(),
                    ..Kind::default()
                },
            ),
            (
                full("test:crew").as_str().into(),
                Kind {
                    owner: "activity".into(),
                    slots: BTreeMap::from([(1, ["thing".into()].into())]),
                    ..Kind::default()
                },
            ),
            (
                full("test:ramp").as_str().into(),
                Kind {
                    owner: "thing".into(),
                    ..Kind::default()
                },
            ),
        ]),
        ..Rules::default()
    };
    let mut tree = Tree::start(id(1), full("eden:ground"));
    let changes = [
        (id(6), "test:bay"),
        (id(3), if standing { "test:post" } else { "test:ramp" }),
        (id(2), "test:crew"),
        (id(4), "test:walker"),
        (id(5), "test:walker"),
    ]
    .map(|(node, kind)| ChangeRec {
        change: Change::Create {
            node,
            kind: full(kind),
            pose: Pose {
                frame: Frame {
                    node: if standing && node == id(3) {
                        id(6)
                    } else if standing && node == id(2) {
                        id(3)
                    } else {
                        id(1)
                    },
                    slot: if standing && node == id(3) {
                        Some(1)
                    } else {
                        None
                    },
                },
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: if standing && node == id(3) {
                    Support::Slot
                } else {
                    Support::Surface {
                        surface: id(1),
                        height: 0,
                    }
                },
            },
            audience: Audience::Everyone,
            fields: if standing && node == id(2) {
                BTreeMap::from([
                    (1, Value::Uint(1)),
                    (2, Value::Uint(2)),
                    (3, Value::Uint(0)),
                    (4, Value::Array(vec![])),
                    (5, Value::Uint(2)),
                ])
            } else if node == id(6) {
                BTreeMap::from([(
                    13,
                    Value::Array(vec![Value::Array(vec![
                        Value::Uint(1),
                        Value::Uint(0),
                        Value::Uint(0),
                        Value::Uint(0),
                    ])]),
                )])
            } else {
                BTreeMap::new()
            },
        },
        rest: Rest::new(),
    });
    let effect = Effect {
        envelope: Envelope {
            sequence: 0,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: id(1),
        },
        body: Body::Changes(changes.to_vec()),
        events: None,
        rest: Rest::new(),
    };
    let part = Part::read(
        &encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (2, Value::Array(vec![effect.to_value()])),
        ])))
        .unwrap(),
    )
    .unwrap();
    tree.commit(&header, &part, &rules).unwrap();
    let entries = Json::Obj(vec![
        ("ramp".into(), entry(false)),
        ("post".into(), json::parse(POST).unwrap()),
    ]);
    let structure = Structure::from_entries(&entries);
    assert!(
        structure.is_part("test:ramp"),
        "the fixture is an assembly part"
    );
    assert!(
        structure.is_crew("test:crew"),
        "the fixture is an admitted crew"
    );
    let assembly = Assembly::new(header.clone(), rules.clone(), structure);
    let activities = Activities::new(header.clone(), rules.clone(), tree.next(), vec![]);
    (tree, header, rules, assembly, activities)
}

use replica::activity::ActivityKind;
use replica::bodies::{Class, Family, Resource};
use sim::controller::Controller;
use sim::slots::Slots;
use sim::walk::town::Town;
use std::sync::Arc;
use worldd::engine::{Act, Engine, Verb};

struct Commands {
    entries: Arc<Json>,
    tree: Tree,
    header: Header,
    rules: Rules,
    engine: Engine,
    controller: Controller,
    slots: Slots,
    town: Town,
    serial: u64,
    crew: Id,
}
impl Commands {
    fn new(held: bool) -> Self {
        Self::new_at(held, false)
    }
    fn new_at(held: bool, standing: bool) -> Self {
        let (tree, header, rules, _, _) = fixture_at(standing);
        let role = |r: &str| {
            Value::Map(BTreeMap::from([
                (1, Value::Text(name(r))),
                (2, Value::Text(name(&format!("{r}-place")))),
                (
                    3,
                    Value::Array(vec![Value::Map(BTreeMap::from([
                        (1, Value::Uint(1)),
                        (2, Value::Uint(2)),
                    ]))]),
                ),
            ]))
        };
        let kind = ActivityKind::from_value(&Value::Map(BTreeMap::from([
            (1, Value::Text(full("test:crew"))),
            (2, Value::Uint(1)),
            (3, Value::Array(vec![role("test:front"), role("test:back")])),
            (4, Value::Uint(600_000_000)),
            (5, Value::Uint(400_000)),
        ])))
        .unwrap();
        let entries = Arc::new(Json::Obj(vec![
            ("ramp".into(), entry(held)),
            ("post".into(), json::parse(POST).unwrap()),
            ("bay".into(), json::parse(r#"{"format":"souls-entry/1","kind":"test:bay","owner":"thing","slots":{"post":{"n":1,"admits":"thing","kinds":["test:post"],"most":1,"at_mm":[0,0,0]},"ramp":{"n":2,"admits":"thing","kinds":["test:ramp"],"most":1,"at_mm":[0,0,0]}}}"#).unwrap()),
        ]));
        assert!(
            !Structure::from_entries(&entries).kinds().0.is_empty(),
            "the synthetic bay enables assembly commands"
        );
        let engine = Engine::new(header.clone(), rules.clone(), vec![kind], Scope([0x53; 16]))
            .with_loads(&entries)
            .with_structure(&entries);
        let far = 10_000;
        let corners = vec![
            [-far, 0, -far],
            [far, 0, -far],
            [far, 0, far],
            [-far, 0, far],
        ];
        let surface = sim::mover::Surface::new(
            id(1),
            vec![sim::ground::Piece {
                outline: vec![corners.clone()],
                vertices: corners,
                triangles: vec![[0, 2, 1], [0, 3, 2]],
                ground: sim::gaits::Ground::Dry,
            }],
        );
        let family = Family {
            name: full("test:walker"),
            resources: vec![
                Resource {
                    name: name("test:left"),
                    class: Class::Manipulator,
                    slot: Some(1),
                },
                Resource {
                    name: name("test:right"),
                    class: Class::Manipulator,
                    slot: Some(2),
                },
            ],
        };
        let mut controller = Controller::new();
        for (body, x) in [(id(4), 1_350_000), (id(5), -1_350_000)] {
            controller
                .add(
                    family.clone(),
                    surface
                        .place(
                            body,
                            Frame {
                                node: id(1),
                                slot: None,
                            },
                            Vec3::new(x, 0, 0),
                            Quat::IDENTITY,
                        )
                        .unwrap(),
                )
                .unwrap();
        }
        let doors = sim::links::Doors::new(header.clone(), rules.clone(), tree.next());
        let town = Town::new(tree.frozen(), id(1), doors).unwrap();
        let mut w = Self {
            entries,
            tree,
            header,
            rules,
            engine,
            controller,
            slots: Slots::new(),
            town,
            serial: 100,
            crew: Id::new(Scope([0x53; 16]), 1).unwrap(),
        };
        w.run(
            0,
            Verb::Propose,
            if standing { id(3) } else { id(1) },
            BTreeMap::from([(1, Value::Text(full("test:crew")))]),
        )
        .unwrap();
        w.crew = w
            .tree
            .to_state()
            .nodes
            .iter()
            .find(|(i, n)| **i != id(2) && n.kind == full("test:crew"))
            .map(|(i, _)| *i)
            .unwrap();
        for (who, role) in [(0, "test:front"), (1, "test:back")] {
            w.run(
                who,
                Verb::Join,
                w.crew,
                BTreeMap::from([(1, Value::Text(name(role))), (2, Value::Uint(1))]),
            )
            .unwrap();
        }
        w.run(0, Verb::Start, w.crew, BTreeMap::new()).unwrap();
        if standing {
            // The joined pair replaces the persisted support used while the crew was being assembled.
            w.commit(vec![Effect {
                envelope: Envelope {
                    sequence: w.tree.next(),
                    at: 110_000,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node: id(2),
                },
                body: Body::Changes(vec![ChangeRec {
                    change: Change::Set {
                        node: id(2),
                        field: 5,
                        to: Value::Uint(0),
                        by: None,
                    },
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            }]);
        }
        w
    }
    fn run(
        &mut self,
        who: u64,
        verb: Verb,
        target: Id,
        params: BTreeMap<u64, Value>,
    ) -> Result<(), replica::effects::Refusal> {
        self.serial += 1;
        let act = Act {
            id: id(self.serial),
            soul: id(10 + who),
            body: id(4 + who),
            verb,
            target: Some(target),
            params,
        };
        let result = self.engine.act(
            &self.tree,
            &mut self.controller,
            &mut self.slots,
            &self.town,
            &act,
            self.serial as i64 * 1000,
        );
        self.flush();
        result
    }
    /// The engine's entries written; then its crews' lifts and landings, as the clock writes them with the walkers'
    /// maps (#7128).
    fn flush(&mut self) {
        let out = self.engine.out();
        self.commit(out);
        let (ready, refused) = self.engine.assembled();
        assert!(refused.is_empty(), "{refused:?}");
        for mut r in ready {
            // #7353: a landing judged off the clock is answered clear, as with no checker; the act held for it runs again.
            if r.step == worldd::assembly::Step::Probe {
                let at = self.serial as i64 * 1000;
                self.engine.probe_answered(&r, Some(Ok(())), at);
                continue;
            }
            assert!(
                matches!(
                    r.step,
                    worldd::assembly::Step::GenericLift | worldd::assembly::Step::GenericLanding
                ),
                "{:?}",
                r.step
            );
            let at = self.serial as i64 * 1000;
            worldd::engine::Engine::lift_from(&mut r.effects, at);
            self.commit(r.effects.clone());
            self.engine.part_written(&r, true, at, &self.tree);
            self.flush();
        }
    }
    fn commit(&mut self, out: Vec<Effect>) {
        if !out.is_empty() {
            let p = Part::read(
                &encode(&Value::Map(BTreeMap::from([
                    (1, Value::Bytes(self.header.hash().to_bytes())),
                    (2, Value::Array(out.iter().map(Effect::to_value).collect())),
                ])))
                .unwrap(),
            )
            .unwrap();
            self.tree.commit(&self.header, &p, &self.rules).unwrap();
        }
    }
    fn tick(&mut self, at: i64) {
        self.serial = at as u64 / 1000;
        self.engine.tick(
            &self.tree,
            &mut self.controller,
            &mut self.slots,
            &self.town,
            at,
        );
        self.flush();
    }
}

fn creator_edit(w: &Commands, ops: Vec<replica::edit::Op>) -> Result<(), replica::edit::Refused> {
    use replica::apply::Replica;
    use replica::edit::{Edit, World};
    use replica::ids::Minter;
    let mut live = Replica::restored(w.header.clone(), w.tree.frozen(), w.tree.next());
    let creator = id(99);
    let checked = replica::edit::check(
        Edit {
            claim: None,
            intent: id(98),
            actor: Actor::Creator(creator),
            planned: live.version(),
            ops,
        },
        &live,
        &World {
            creator,
            kinds: w.rules.kinds.clone(),
        },
    )?;
    let planned = sim::edit::plan_on(checked, &live, &sim::edit::safety::Known::of(&w.town))?;
    let bodies: Vec<_> = [id(4), id(5)]
        .into_iter()
        .map(|body| {
            let m = w.controller.body(body).unwrap();
            sim::edit::safety::Who {
                soul: if body == id(4) { id(10) } else { id(11) },
                body,
                pose: m.pose,
                has: sim::routes::ALL,
                crossing: None,
            }
        })
        .collect();
    let before = live.tree().to_state();
    let version = live.version();
    let result = sim::edit::commit_guarded(
        &mut live,
        &mut Minter::new(Scope([0x65; 16])),
        &planned,
        &bodies,
        300_000,
        &Structure::from_entries(&w.entries),
    );
    if result.is_err() {
        assert_eq!(live.tree().to_state(), before);
        assert_eq!(live.version(), version);
    }
    result.map(|_| ())
}

#[test]
fn a_creator_cannot_move_only_the_pose_of_an_actually_lifted_load() {
    use replica::edit::{Op, Ref, Spot};
    let mut w = Commands::new(false);
    w.run(
        0,
        Verb::Lift,
        w.crew,
        BTreeMap::from([(1, id(3).to_value())]),
    )
    .unwrap();
    w.tick(10_000_000);
    let part = w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap();
    assert_eq!((part.parent(), part.slot()), (Some(w.crew), Some(1)));
    let pose = part.place().unwrap();
    let holds = worldd::engine::holds_on(&w.tree, w.crew).unwrap();
    assert_eq!(holds.load, id(3));
    for body in [id(4), id(5)] {
        assert!(holds.holds.iter().any(|hold| hold.body == body));
    }
    let before = w.tree.to_state();
    // Keep the parent, slot, support, orientation and fields 12/152 unchanged. This is one ordinary creator Move.
    let result = creator_edit(
        &w,
        vec![Op::Move {
            node: Ref::Node(id(3)),
            at: Spot {
                slot: part.slot(),
                position: Vec3::new(pose.position.x + 500_000, pose.position.y, pose.position.z),
                orientation: pose.orientation,
                support: pose.support,
            },
        }],
    );
    assert_eq!(
        w.tree.to_state(),
        before,
        "the load and crew stay unchanged"
    );
    let why = result.expect_err("actual holders protect a pose-only creator Move");
    assert_eq!(why.name, "edit.in-use", "{why:?}");
}

fn lifted_for_pose_edit() -> Commands {
    let mut w = Commands::new(false);
    w.run(
        0,
        Verb::Lift,
        w.crew,
        BTreeMap::from([(1, id(3).to_value())]),
    )
    .unwrap();
    w.tick(10_000_000);
    let holds = worldd::engine::holds_on(&w.tree, w.crew).unwrap();
    assert_eq!(holds.load, id(3));
    for body in [id(4), id(5)] {
        assert!(holds.holds.iter().any(|h| h.body == body));
    }
    w
}

#[test]
fn a_creator_cannot_remove_an_actually_lifted_load_or_its_ancestor() {
    use replica::edit::{Op, Ref};
    let w = lifted_for_pose_edit();
    for node in [id(3), w.crew] {
        let why = creator_edit(
            &w,
            vec![Op::Remove {
                node: Ref::Node(node),
            }],
        )
        .expect_err("removing a physically held load must protect its actual holders");
        assert_eq!(why.name, "edit.in-use", "{node:?}: {why:?}");
    }
    let unheld = Commands::new(false);
    creator_edit(
        &unheld,
        vec![Op::Remove {
            node: Ref::Node(id(3)),
        }],
    )
    .expect("a creator may still remove an unheld load");
}

fn pose_spot(w: &Commands, node: Id) -> replica::edit::Spot {
    let n = w.tree.node(w.tree.handle(node).unwrap()).unwrap();
    let p = n.place().unwrap();
    replica::edit::Spot {
        slot: n.slot(),
        position: p.position,
        orientation: p.orientation,
        support: p.support,
    }
}

#[test]
fn creator_pose_guard_covers_turns_and_moved_ancestors() {
    use replica::edit::{Op, Ref};
    let w = lifted_for_pose_edit();
    for node in [id(3), w.crew] {
        for turn in [false, true] {
            let mut at = pose_spot(&w, node);
            if turn {
                at.orientation = Quat::from_yaw_mdeg(90_000).unwrap();
            } else {
                at.position.x += 500_000;
            }
            let why = creator_edit(
                &w,
                vec![Op::Move {
                    node: Ref::Node(node),
                    at,
                }],
            )
            .expect_err("moving a load or its ancestor changes its physical holds");
            assert_eq!(
                why.name, "edit.in-use",
                "node {node:?}, turn {turn}: {why:?}"
            );
        }
    }
}

#[test]
fn creator_pose_guard_uses_holds_before_same_batch_crew_clearing_or_slot_exit() {
    use replica::edit::{Op, Ref};
    let mut w = lifted_for_pose_edit();
    w.rules
        .kinds
        .get_mut(full("test:crew").as_str())
        .unwrap()
        .children
        .insert("thing".into());
    let mut moved = pose_spot(&w, id(3));
    moved.position.x += 500_000;
    let mut unslotted = pose_spot(&w, id(3));
    unslotted.slot = None;
    unslotted.support = Support::Surface {
        surface: id(1),
        height: 0,
    };
    for evade in [
        Op::Set {
            node: Ref::Node(w.crew),
            field: grips::F_GRIPS,
            to: Value::Array(vec![]),
        },
        Op::Move {
            node: Ref::Node(id(3)),
            at: unslotted,
        },
        Op::Remove {
            node: Ref::Node(w.crew),
        },
    ] {
        for first in [false, true] {
            let mut ops = vec![
                Op::Move {
                    node: Ref::Node(id(3)),
                    at: moved,
                },
                evade.clone(),
            ];
            if first {
                ops.reverse();
            }
            let why =
                creator_edit(&w, ops).expect_err("same-batch edits cannot erase actual holders");
            let expected = if first && matches!(evade, Op::Remove { .. }) {
                "edit.node-missing"
            } else {
                "edit.in-use"
            };
            assert_eq!(why.name, expected, "first {first}, {evade:?}: {why:?}");
        }
    }
}

#[test]
fn creator_pose_guard_preserves_exact_noops_unheld_and_unrelated_moves() {
    use replica::edit::{Op, Ref};
    let held = lifted_for_pose_edit();
    for node in [id(3), held.crew] {
        creator_edit(
            &held,
            vec![Op::Move {
                node: Ref::Node(node),
                at: pose_spot(&held, node),
            }],
        )
        .expect("an exact pose no-op preserves the physical holds");
    }
    for (w, node) in [(Commands::new(false), id(3)), (held, id(6))] {
        let mut at = pose_spot(&w, node);
        at.position.x += 500_000;
        creator_edit(
            &w,
            vec![Op::Move {
                node: Ref::Node(node),
                at,
            }],
        )
        .expect("an unheld load or an unrelated node may move");
    }
}

#[test]
fn creator_pose_guard_preserves_world_and_soul_movement_and_removal_authority() {
    let w = lifted_for_pose_edit();
    let bodies: Vec<_> = [id(4), id(5)]
        .into_iter()
        .map(|body| sim::edit::safety::Who {
            soul: if body == id(4) { id(10) } else { id(11) },
            body,
            pose: w.controller.body(body).unwrap().pose,
            has: sim::routes::ALL,
            crossing: None,
        })
        .collect();
    for node in [id(3), w.crew] {
        let n = w.tree.node(w.tree.handle(node).unwrap()).unwrap();
        let p = n.place().unwrap();
        for actor in [Actor::World, Actor::Soul(id(10)), Actor::Soul(id(11))] {
            for remove in [false, true] {
                let part = Part::of_effects(
                    w.header.hash().to_bytes(),
                    vec![Effect {
                        envelope: Envelope {
                            sequence: w.tree.next(),
                            at: 20_000_000,
                            cause: Cause::World,
                            actor,
                            audience: Audience::Everyone,
                            node,
                        },
                        body: Body::Changes(vec![ChangeRec {
                            change: if remove {
                                Change::Remove { node }
                            } else {
                                Change::Reparent {
                                    node,
                                    from: Frame {
                                        node: n.parent().unwrap(),
                                        slot: n.slot(),
                                    },
                                    pose: Pose {
                                        frame: Frame {
                                            node: n.parent().unwrap(),
                                            slot: n.slot(),
                                        },
                                        position: Vec3::new(
                                            p.position.x + 500_000,
                                            p.position.y,
                                            p.position.z,
                                        ),
                                        orientation: p.orientation,
                                        support: p.support,
                                    },
                                }
                            },
                            rest: Rest::new(),
                        }]),
                        events: None,
                        rest: Rest::new(),
                    }],
                )
                .unwrap();
                let guard = sim::edit::safety::guard(&w.tree, &w.header, None, &part).unwrap();
                assert!(
                    guard.judge(&bodies).is_empty(),
                    "{actor:?}, {node:?}, remove {remove}"
                );
            }
        }
    }
}
