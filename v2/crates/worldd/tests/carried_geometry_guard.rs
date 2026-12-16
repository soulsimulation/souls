//! Ordinary carried-load creator safety, extracted from #5521 under #5735.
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
const SHORT: &str = r#"{
 "format":"souls-entry/1", "kind":"test:short", "owner":"thing",
 "state":{"hold_crew":{"n":28,"type":"int","unit":"count","default":2,"audience":{"rule":"everyone"}}},
 "points":{
   "back":{"role":"grip","at_mm":[-400,100,0]},
   "front":{"role":"grip","at_mm":[400,100,0]}
 },
 "geometry":{"bounds_mm":[800,200,200]}, "motion":{"how":"two_hands"}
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
                        "test:short",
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
        souls: [id(10), id(11), id(12), id(13)].into(),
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
                full("test:short").as_str().into(),
                Kind {
                    owner: "thing".into(),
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

fn plain_surface() -> sim::mover::Surface {
    let far = 10_000;
    let corners = vec![
        [-far, 0, -far],
        [far, 0, -far],
        [far, 0, far],
        [-far, 0, far],
    ];
    sim::mover::Surface::new(
        id(1),
        vec![sim::ground::Piece {
            outline: vec![corners.clone()],
            vertices: corners,
            triangles: vec![[0, 2, 1], [0, 3, 2]],
            ground: sim::gaits::Ground::Dry,
        }],
    )
}

struct Commands {
    entries: Arc<Json>,
    tree: Tree,
    header: Header,
    rules: Rules,
    engine: Engine,
    controller: Controller,
    slots: Slots,
    town: Town,
    lift_waits: usize,
    serial: u64,
    crew: Id,
}
impl Commands {
    fn stored_geometry(&mut self, field: u64, value: Value) {
        self.commit(vec![Effect {
            envelope: Envelope {
                sequence: self.tree.next(),
                at: 110_000,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: id(3),
            },
            body: Body::Changes(vec![ChangeRec {
                change: Change::Set {
                    node: id(3),
                    field,
                    to: value,
                    by: None,
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        }]);
    }
    fn new(held: bool) -> Self {
        Self::new_at(held, false)
    }
    fn new_at(held: bool, standing: bool) -> Self {
        Self::new_with_short(held, standing, false)
    }
    fn new_with_short(held: bool, standing: bool, short: bool) -> Self {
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
        let mut entries = vec![
            ("ramp".into(), entry(held)),
            ("post".into(), json::parse(POST).unwrap()),
            ("bay".into(), json::parse(r#"{"format":"souls-entry/1","kind":"test:bay","owner":"thing","slots":{"post":{"n":1,"admits":"thing","kinds":["test:post"],"most":1,"at_mm":[0,0,0]},"ramp":{"n":2,"admits":"thing","kinds":["test:ramp"],"most":1,"at_mm":[0,0,0]}}}"#).unwrap()),
        ];
        if short {
            entries.push(("short".into(), json::parse(SHORT).unwrap()));
        }
        let entries = Arc::new(Json::Obj(entries));
        assert!(
            !Structure::from_entries(&entries).kinds().0.is_empty(),
            "the synthetic bay enables assembly commands"
        );
        let engine = Engine::new(header.clone(), rules.clone(), vec![kind], Scope([0x53; 16]))
            .with_loads(&entries)
            .with_structure(&entries);
        let surface = plain_surface();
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
            lift_waits: 0,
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
            body: id(if who < 2 { 4 + who } else { 34 + who }),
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
        for event in out.iter().flat_map(|e| e.events.iter().flatten()) {
            if event.name.as_str() == "souls:carry-track"
                && event.fields.get(&3) == Some(&Value::Text(name("souls:lift-waiting")))
            {
                assert_eq!(event.fields[&6], Value::Text(name("souls:body-in-way")));
                self.lift_waits += 1;
            }
        }
        self.commit(out);
        let (ready, refused) = self.engine.assembled();
        assert!(refused.is_empty(), "{refused:?}");
        for mut r in ready {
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

fn geometry_value(field: u64) -> Value {
    if field == 12 {
        Value::Array(vec![Value::Array(
            [0, 0, 1000, 500, 0, 0, 600].map(Value::Uint).to_vec(),
        )])
    } else {
        Value::Array(
            [0, 0, 0, 1000, 0, 0, 0, 300, 0, 0, 0, 500]
                .map(Value::Uint)
                .to_vec(),
        )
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
                rise: None,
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
fn a_creator_cannot_change_geometry_of_an_actually_lifted_load() {
    use replica::edit::{Op, Ref};
    let mut outcomes = Vec::new();
    for field in [12, 152] {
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
        assert_eq!(
            (part.parent(), part.slot()),
            (Some(w.crew), Some(1)),
            "the public lift must finish before the edit"
        );
        let result = creator_edit(
            &w,
            vec![Op::Set {
                node: Ref::Node(id(3)),
                field,
                to: geometry_value(field),
            }],
        );
        outcomes.push((field, result.as_ref().err().map(|r| r.name)));
    }
    assert_eq!(
        outcomes,
        [(12, Some("edit.in-use")), (152, Some("edit.in-use"))],
        "actual lifted-load edit outcomes: {outcomes:?}"
    );
}

#[test]
fn lifted_geometry_guard_uses_pre_batch_holds_and_preserves_ordinary_edits() {
    use replica::edit::{Op, Ref, Spot};
    for field in [12, 152] {
        let mut w = Commands::new(false);
        w.run(
            0,
            Verb::Lift,
            w.crew,
            BTreeMap::from([(1, id(3).to_value())]),
        )
        .unwrap();
        w.tick(10_000_000);
        let pose = w
            .tree
            .node(w.tree.handle(id(3)).unwrap())
            .unwrap()
            .place()
            .unwrap();
        assert_eq!(
            w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap().slot(),
            Some(1)
        );
        w.rules
            .kinds
            .get_mut(full("test:crew").as_str())
            .unwrap()
            .children
            .insert("thing".into());
        let set = Op::Set {
            node: Ref::Node(id(3)),
            field,
            to: geometry_value(field),
        };
        for evade in [
            Op::Set {
                node: Ref::Node(w.crew),
                field: grips::F_GRIPS,
                to: Value::Array(vec![]),
            },
            Op::Move {
                node: Ref::Node(id(3)),
                at: Spot {
                    slot: None,
                    position: pose.position,
                    orientation: pose.orientation,
                    support: Support::Surface {
                        surface: id(1),
                        height: 0,
                    },
                },
            },
            Op::Remove {
                node: Ref::Node(w.crew),
            },
        ] {
            for first in [false, true] {
                let mut ops = vec![set.clone(), evade.clone()];
                if first {
                    ops.reverse();
                }
                let why = creator_edit(&w, ops)
                    .expect_err("pre-state holding bodies protect the carried geometry");
                // Removing the whole crew first also removes its load, so ordinary edit checking refuses earlier.
                let expected = if first && matches!(evade, Op::Remove { .. }) {
                    "edit.node-missing"
                } else {
                    "edit.in-use"
                };
                assert_eq!(
                    why.name, expected,
                    "field {field}, first {first}, {evade:?}: {why:?}"
                );
            }
        }
        // An ordinary world update is still allowed; the creator can retain that value and edit unrelated facts.
        w.stored_geometry(field, geometry_value(field));
        creator_edit(&w, vec![set]).unwrap();
        creator_edit(
            &w,
            vec![Op::Set {
                node: Ref::Node(id(3)),
                field: 90,
                to: Value::Uint(1),
            }],
        )
        .unwrap();
    }
}

#[test]
fn released_grip_history_is_not_a_current_holder_of_retained_slotted_geometry() {
    use replica::edit::{Op, Ref};
    let mut outcomes = Vec::new();
    for field in [12, 152] {
        let mut w = Commands::new(false);
        w.run(
            0,
            Verb::Lift,
            w.crew,
            BTreeMap::from([(1, id(3).to_value())]),
        )
        .unwrap();
        w.tick(10_000_000);
        let parent = w.tree.node(w.tree.handle(w.crew).unwrap()).unwrap();
        let mut holds = grips::Holds::read(parent.fields().get(&grips::F_GRIPS).unwrap()).unwrap();
        assert_eq!(holds.load, id(3));
        assert_eq!(holds.holds.len(), 2);
        holds.phase = grips::RELEASED.into();
        // A terminal lower error can retain the slotted child and these historical hand rows.
        w.commit(vec![Effect {
            envelope: Envelope {
                sequence: w.tree.next(),
                at: 10_000_001,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: w.crew,
            },
            body: Body::Changes(vec![ChangeRec {
                change: Change::Set {
                    node: w.crew,
                    field: grips::F_GRIPS,
                    to: Value::Map(holds.fields(w.crew).unwrap()),
                    by: None,
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        }]);
        let load = w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap();
        assert_eq!((load.parent(), load.slot()), (Some(w.crew), Some(1)));
        let result = creator_edit(
            &w,
            vec![Op::Set {
                node: Ref::Node(id(3)),
                field,
                to: geometry_value(field),
            }],
        );
        outcomes.push((field, result.as_ref().err().map(|r| r.name)));
    }
    assert_eq!(outcomes, [(12, None), (152, None)]);
}

/// #6501 point 4: a part placed within a tick (after the controller's tick judged the crew's step on the geometry
/// `Engine::joint` read, before the engine's tick) never has that step judged twice: the part reaches into the step's
/// swept band, yet the engine's tick writes the step the controller took (the same step, judged again with the part,
/// is refused). The controller's next tick reads the part (its ground's version moved on) and holds the crew.
#[test]
fn a_part_placed_within_a_tick_is_judged_once_by_the_next_tick_of_the_controller() {
    use sim::controller::Joint;
    let mut w = Commands::new(false);
    w.run(
        0,
        Verb::Lift,
        w.crew,
        BTreeMap::from([(1, id(3).to_value())]),
    )
    .unwrap();
    w.tick(10_000_000);
    let held_at = |w: &Commands| w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap().parent();
    assert_eq!(held_at(&w), Some(w.crew), "lifted");
    // The controller's tick at `at`: the crew's bodies `dz` south of where they stand, judged together with the load.
    let step = |w: &mut Commands, at: i64, dz: i64| -> bool {
        let moved: BTreeMap<Id, sim::mover::Body> = [id(4), id(5)]
            .into_iter()
            .map(|b| {
                let mut m = *w.controller.body(b).unwrap();
                m.pose.position.z += dz;
                (b, m)
            })
            .collect();
        let mut joint = w.engine.joint(&w.tree, &w.town.versions);
        let crews = joint.crews(at);
        assert_eq!(crews.len(), 1, "one crew");
        joint.admit(crews[0].0, at, &w.controller, &|b| {
            let old = *w.controller.body(b)?;
            Some([old, moved.get(&b).copied().unwrap_or(old)])
        })
    };
    let crew_z = |w: &Commands| {
        w.tree
            .node(w.tree.handle(w.crew).unwrap())
            .unwrap()
            .place()
            .unwrap()
            .position
            .z
    };
    let before = crew_z(&w);
    assert!(step(&mut w, 10_050_000, 100_000), "nothing in its way yet");
    // Within the same tick: a post 0.4 m wide, 2.4 m tall, across the way 0.05 m beyond the ramp's far side: inside
    // the band the step just admitted sweeps.
    let post = Change::Create {
        node: id(60),
        kind: full("test:post"),
        pose: Pose {
            frame: Frame {
                node: id(1),
                slot: None,
            },
            position: Vec3::new(0, 0, 575_000),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: id(1),
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::from([(
            sim::ground::scene::F_SOLIDS,
            Value::Array(vec![Value::Array(
                [0, 0, 200, 25, 0, 0, 2400].map(Value::Uint).to_vec(),
            )]),
        )]),
    };
    w.commit(vec![Effect {
        envelope: Envelope {
            sequence: w.tree.next(),
            at: 10_050_000,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: id(1),
        },
        body: Body::Changes(vec![ChangeRec {
            change: post,
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    }]);
    w.town.versions.bump([&id(1)]);
    w.tick(10_050_000);
    assert_eq!(held_at(&w), Some(w.crew), "still held");
    let after = crew_z(&w);
    assert!(
        after - before > 50_000,
        "the step taken is written, not judged again: {before} -> {after}"
    );
    assert!(
        !step(&mut w, 10_050_000, 100_000),
        "the same step, judged again with the post, is refused"
    );
    assert!(
        !step(&mut w, 10_100_000, 200_000),
        "the post is read: the crew is held"
    );
    w.tick(10_100_000);
    for k in 1..=60 {
        w.tick(10_100_000 + k * 50_000);
    }
    let ramp = w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap();
    let rest = ramp.place().unwrap().position;
    assert_eq!(ramp.parent(), Some(id(1)), "set down on the ground");
    assert!(
        rest.z < 150_000,
        "where the crew last had it, short of the post: {rest:?}"
    );
}

/// #8406: both ends of a single tick are clear. The two carriers and their lifted ramp must
/// commit together, even when only the middle of the load crosses the other body's path.
#[test]
fn a_loaded_step_checks_both_carriers_and_the_material_before_staging() {
    use replica::kinds::sizes::Size;
    for (x, dx, size, clear) in [
        (0, 0, Size::Standard, false),          // Only the load.
        (1_850_000, 0, Size::Standard, false),  // Front only.
        (-1_850_000, 0, Size::Standard, false), // Back only.
        (2_050_000, 0, Size::Large, false),
        (2_050_000, 0, Size::Standard, true),
        (2_350_000, -2_000_000, Size::Standard, false), // Simultaneous crossing.
    ] {
        loaded_crossing(x, dx, size, clear, false, None);
    }
}
#[test]
fn a_walker_cannot_step_into_a_carrier_or_load_that_has_to_stand() {
    for x in [0, 1_350_000, -1_350_000] {
        loaded_crossing(
            x,
            0,
            replica::kinds::sizes::Size::Standard,
            false,
            true,
            None,
        );
    }
}
#[test]
fn a_walker_near_a_corner_can_continue_away_from_the_held_load() {
    // A radius of 280 mm clears the corner by 31 mm although neither
    // face on its own can establish clearance. Also leave face contact.
    for (x, z) in [(1_220_000, 720_000), (0, 780_000)] {
        loaded_crossing(
            x,
            0,
            replica::kinds::sizes::Size::Standard,
            false,
            false,
            Some(z),
        );
    }
}
fn loaded_crossing(
    x: i64,
    dx: i64,
    size: replica::kinds::sizes::Size,
    clear: bool,
    into_start: bool,
    escape: Option<i64>,
) {
    use replica::kinds::sizes::Build;
    use sim::controller::Track;
    const DZ: i64 = 2_200_000;
    {
        let mut w = Commands::new(false);
        w.run(
            0,
            Verb::Lift,
            w.crew,
            BTreeMap::from([(1, id(3).to_value())]),
        )
        .unwrap();
        w.tick(10_000_000);
        let floor = id(1);
        let surfaces = BTreeMap::from([(floor, plain_surface())]);
        let outsider = id(88);
        let build = Build {
            size,
            ..Build::STANDARD
        };
        let at = Vec3::new(x, 0, escape.unwrap_or(DZ / 2));
        let other = surfaces[&floor]
            .place_built(
                outsider,
                Frame {
                    node: floor,
                    slot: None,
                },
                at,
                Quat::IDENTITY,
                build,
            )
            .unwrap();
        w.controller
            .add_built(
                Family {
                    name: full("test:walker"),
                    resources: vec![],
                },
                other,
                build,
            )
            .unwrap();
        let pair = [id(4), id(5)];
        let track = |a, b| Track {
            link: None,
            line: vec![a, b],
            speed: DZ,
            to: floor,
            arrive: None,
            hold: false,
        };
        if dx != 0 || into_start || escape.is_some() {
            w.controller
                .carry(
                    outsider,
                    track(
                        at,
                        Vec3::new(
                            x + dx,
                            0,
                            if into_start {
                                0
                            } else if escape.is_some() {
                                at.z + DZ
                            } else {
                                at.z
                            },
                        ),
                    ),
                )
                .unwrap();
        }
        for who in pair {
            let p = w.controller.body(who).unwrap().pose.position;
            w.controller
                .carry(who, track(p, Vec3::new(p.x, p.y, p.z + DZ)))
                .unwrap();
        }
        let before = pair.map(|id| w.controller.build_basis(id).unwrap());
        let crew_at = |w: &Commands| {
            w.tree
                .node(w.tree.handle(w.crew).unwrap())
                .unwrap()
                .place()
                .unwrap()
                .position
        };
        let start = crew_at(&w);
        let mut joint = w.engine.joint(&w.tree, &w.town.versions);
        let step = w.controller.step_jointly(
            |_, _, _| Some(&surfaces),
            1_000_000,
            11_000_000,
            1,
            &mut joint,
        );
        assert!(step.refused.is_empty(), "{:?}", step.refused);
        assert_eq!(
            w.controller.body(outsider).unwrap().pose.position,
            Vec3::new(x + dx, 0, at.z + if escape.is_some() { DZ } else { 0 })
        );
        for (who, old) in pair.into_iter().zip(before) {
            let now = w.controller.build_basis(who).unwrap();
            if clear {
                assert_eq!(now.moved.pose.position.z, old.moved.pose.position.z + DZ);
            } else {
                assert_eq!(
                    now, old,
                    "an obstructed step keeps the carrier, track and claims at x={x} dx={dx}"
                );
            }
        }
        w.tick(11_000_000);
        assert_eq!(
            crew_at(&w).z - start.z,
            if clear { DZ } else { 0 },
            "a rejected sample cannot leak into the write"
        );
        assert_eq!(
            w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap().parent(),
            Some(w.crew),
            "the actual grips stay"
        );
    }
}

/// A free leader keeps the exact issued input. A standing body across the material can cause
/// one bounded pass. Once that body moves, the same walk never chases the new position.
#[test]
fn a_loaded_step_steers_only_once_and_only_for_a_standing_obstruction() {
    use replica::pose::{ControllerInput, Mode};
    use sim::controller::{Joint, Track};
    let (leader, other, floor) = (id(4), id(88), id(1));
    let surfaces = BTreeMap::from([(floor, plain_surface())]);
    let input = Vec3::new(600_000, 0, 800_000);
    let steer = |w: &mut Commands, at| {
        let mut controls = [(
            leader,
            1,
            ControllerInput {
                velocity: input,
                mode: Mode::Surface,
            },
        )];
        let mut joint = w.engine.joint(&w.tree, &w.town.versions);
        joint.steer(&w.controller, &mut controls, at, &|_| Some(id(99)));
        assert_eq!(
            controls[0].2.velocity, input,
            "cannot steer a superseding order"
        );
        joint.steer(&w.controller, &mut controls, at, &|_| Some(id(90)));
        controls[0].2.velocity
    };
    for (z, moving) in [(-900_000, false), (900_000, false), (900_000, true)] {
        let mut w = Commands::new(false);
        w.run(
            0,
            Verb::Lift,
            w.crew,
            BTreeMap::from([(1, id(3).to_value())]),
        )
        .unwrap();
        w.tick(10_000_000);
        let at = Vec3::new(0, 0, z);
        let body = surfaces[&floor]
            .place(
                other,
                Frame {
                    node: floor,
                    slot: None,
                },
                at,
                Quat::IDENTITY,
            )
            .unwrap();
        w.controller
            .add(
                Family {
                    name: full("test:walker"),
                    resources: vec![],
                },
                body,
            )
            .unwrap();
        w.engine.walked(
            &w.tree,
            &mut w.controller,
            leader,
            id(90),
            10_000_000,
            true,
            Some((floor, Vec3::new(4_350_000, 0, 4_000_000))),
            None,
        );
        let redirected = steer(&mut w, 10_000_000);
        assert_eq!(w.controller.body(other).unwrap().pose.position, at);
        if z < 0 {
            assert_eq!(redirected, input);
            continue;
        }
        assert!(
            redirected.x > 0 && redirected.z < 0,
            "the crew walks lengthways first"
        );
        if moving {
            w.controller
                .carry(
                    other,
                    Track {
                        link: None,
                        line: vec![at, Vec3::new(100_000, 0, z)],
                        speed: 1_000_000,
                        to: floor,
                        arrive: None,
                        hold: false,
                    },
                )
                .unwrap();
            // The obstacle really moves, then stands again still near the load.
            for t in [10_050_000, 10_100_000, 10_150_000] {
                let mut joint = w.engine.joint(&w.tree, &w.town.versions);
                w.controller
                    .step_jointly(|_, _, _| Some(&surfaces), 50_000, t, 1, &mut joint);
                assert_eq!(
                    steer(&mut w, t),
                    input,
                    "a moving worker cancels the pass for this walk"
                );
            }
            assert_eq!(w.controller.body(other).unwrap().pose.position.x, 100_000);
        }
        assert_eq!(steer(&mut w, 19_000_000), input);
        assert_eq!(steer(&mut w, 20_000_000), input);
    }
}

/// #8406: a worker above the load stops a lift for longer than its whole duration.
/// Both the controller and the no-controller tick must resume from the last sample.
#[test]
fn a_lift_held_by_a_body_resumes_at_pace_then_releases_one_set_down() {
    use sim::controller::Joint;
    for joint in [false, true] {
        let mut w = Commands::new(false);
        w.run(
            0,
            Verb::Lift,
            w.crew,
            BTreeMap::from([(1, id(3).to_value())]),
        )
        .unwrap();
        let start = w.serial as i64 * 1000;
        let tick = |w: &mut Commands, n: i64| {
            let at = start + n * 50_000;
            let mut j = w.engine.joint(&w.tree, &w.town.versions);
            if joint {
                j.admit(w.crew, at, &w.controller, &|i| {
                    Some([*w.controller.body(i)?; 2])
                });
            }
            w.tick(at);
        };
        let height = |w: &Commands| {
            w.tree
                .node(w.tree.handle(w.crew).unwrap())
                .unwrap()
                .place()
                .unwrap()
                .position
                .y
        };
        tick(&mut w, 1);
        let y0 = height(&w);
        tick(&mut w, 2);
        let dy = height(&w) - y0;
        assert!(dy > 0);
        let mut other = *w.controller.body(id(4)).unwrap();
        other.id = id(88);
        other.pose.position = Vec3::new(0, 800_000, 0);
        w.controller
            .add(
                Family {
                    name: full("test:walker"),
                    resources: vec![],
                },
                other,
            )
            .unwrap();
        for n in 3..=30 {
            tick(&mut w, n);
        }
        let held = height(&w);
        w.run(0, Verb::SetDown, w.crew, BTreeMap::new()).unwrap();
        let intent = id(w.serial);
        for n in 31..=60 {
            tick(&mut w, n);
            assert_eq!(height(&w), held);
            assert!(w.engine.waits(intent));
            assert!(w.engine.reruns().is_empty());
        }
        assert!(w.controller.remove(id(88)));
        tick(&mut w, 61);
        assert!(
            (height(&w) - held - dy).abs() <= 1,
            "joint={joint}, held={held}, next={}, dy={dy}",
            height(&w)
        );
        assert!(w.engine.waits(intent));
        for n in 62..=85 {
            tick(&mut w, n);
        }
        let acts = w.engine.reruns();
        assert_eq!(acts.len(), 1);
        assert_eq!(acts[0].id, intent);
        w.engine
            .act(
                &w.tree,
                &mut w.controller,
                &mut w.slots,
                &w.town,
                &acts[0],
                start + 4_260_000,
            )
            .unwrap();
        w.flush();
        for n in 86..=112 {
            tick(&mut w, n);
        }
        assert_eq!(
            w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap().parent(),
            Some(id(1))
        );
        assert_eq!(w.lift_waits, 1);
        assert!(!w.engine.waits(intent));
        assert!(w.engine.reruns().is_empty());
    }
}

/// Two actual lifted loads share a tick. Both isolated steps fit; their relative motion
/// cannot be kept when the short crew's nearer foot approaches the long load's middle.
#[test]
fn simultaneous_loaded_crews_preserve_material_clearance_in_either_order() {
    use sim::activity::carry::{Load, outline_at};
    use sim::controller::{Joint, Track};
    use sim::mover::Body as Moved;

    const STEP: i64 = 15_000;
    let floor = id(1);
    let surfaces = BTreeMap::from([(floor, plain_surface())]);
    let radius = sim::ground::HUMAN_RADIUS * 1000;
    let long = Load::of(&entry(false)).unwrap();
    let short = Load::of(&json::parse(SHORT).unwrap()).unwrap();
    assert!(long.half_length > short.half_length);
    let a = [id(4), id(5)];
    let b = [id(36), id(37)];
    let short_part = id(8);
    let mut conflicts = Vec::new();
    for (reverse, move_a, move_b) in [
        (false, true, false),
        (false, false, true),
        (true, true, false),
        (true, false, true),
        (false, true, true),
        (true, true, true),
    ] {
        let mut w = Commands::new_with_short(false, false, true);
        let a_key = w.crew;
        w.run(
            0,
            Verb::Lift,
            a_key,
            BTreeMap::from([(1, id(3).to_value())]),
        )
        .unwrap();
        w.tick(10_000_000);
        let place_of = |w: &Commands, thing| {
            w.tree
                .node(w.tree.handle(thing).unwrap())
                .unwrap()
                .place()
                .unwrap()
        };
        let extent = |w: &Commands, carry, part, bare: &Load| {
            let crew = place_of(w, carry);
            let slot = place_of(w, part);
            assert_eq!(
                w.tree.node(w.tree.handle(part).unwrap()).unwrap().parent(),
                Some(carry),
                "the material is actually held"
            );
            let load = bare.held_at(slot.position, slot.orientation).unwrap();
            outline_at(&load, (crew.position, crew.orientation), 0).unwrap()
        };
        let (outline, band) = extent(&w, a_key, id(3), &long);
        assert!(band[0] < 1_800_000 && band[1] > 220_000);
        let edge = |outline: [[i64; 2]; 4]| {
            let z = outline.iter().map(|p| p[1]).max().unwrap();
            assert_eq!(outline.iter().filter(|p| p[1] == z).count(), 2);
            let x: Vec<_> = outline.iter().filter(|p| p[1] == z).map(|p| p[0]).collect();
            assert!(x[0].min(x[1]) < 0 && x[0].max(x[1]) > 0);
            z
        };
        let start_edge = edge(outline);
        let [back, front] = short.places();
        let centre = start_edge + 300_000 - back;
        let yaw = Quat::from_yaw_mdeg(-90_000).unwrap();
        let body_at = [centre + front, centre + back].map(|z| Vec3::new(0, 0, z));
        let create = |node, kind, position, orientation| ChangeRec {
            change: Change::Create {
                node,
                kind: full(kind),
                pose: Pose {
                    frame: Frame {
                        node: floor,
                        slot: None,
                    },
                    position,
                    orientation,
                    support: Support::Surface {
                        surface: floor,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
            rest: Rest::new(),
        };
        w.commit(vec![Effect {
            envelope: Envelope {
                sequence: w.tree.next(),
                at: 10_001_000,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: floor,
            },
            body: Body::Changes(vec![
                create(short_part, "test:short", Vec3::new(0, 0, centre), yaw),
                create(b[0], "test:walker", body_at[0], Quat::IDENTITY),
                create(b[1], "test:walker", body_at[1], Quat::IDENTITY),
            ]),
            events: None,
            rest: Rest::new(),
        }]);
        for (who, at) in b.into_iter().zip(body_at) {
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
            let placed = surfaces[&floor]
                .place(
                    who,
                    Frame {
                        node: floor,
                        slot: None,
                    },
                    at,
                    Quat::IDENTITY,
                )
                .unwrap();
            w.controller.add(family, placed).unwrap();
        }
        w.run(
            2,
            Verb::Propose,
            floor,
            BTreeMap::from([(1, Value::Text(full("test:crew")))]),
        )
        .unwrap();
        let b_key = w
            .tree
            .to_state()
            .nodes
            .iter()
            .find(|(id_, node)| **id_ != a_key && **id_ != id(2) && node.kind == full("test:crew"))
            .map(|(id_, _)| *id_)
            .expect("the second ordinary crew proposal");
        for (who, role) in [(2, "test:front"), (3, "test:back")] {
            w.run(
                who,
                Verb::Join,
                b_key,
                BTreeMap::from([(1, Value::Text(name(role))), (2, Value::Uint(1))]),
            )
            .unwrap();
        }
        w.run(2, Verb::Start, b_key, BTreeMap::new()).unwrap();
        w.run(
            2,
            Verb::Lift,
            b_key,
            BTreeMap::from([(1, short_part.to_value())]),
        )
        .unwrap();
        w.tick(20_000_000);
        let (before_short, _) = extent(&w, b_key, short_part, &short);
        assert_eq!(edge(extent(&w, a_key, id(3), &long).0), start_edge);
        let feet = a
            .into_iter()
            .chain(b)
            .map(|who| (who, w.controller.body(who).unwrap().pose.position))
            .collect::<BTreeMap<_, _>>();
        assert_eq!(feet[&b[1]].z - start_edge, 300_000);
        assert!(before_short.iter().all(|p| p[1] > feet[&b[1]].z));
        for (pair, delta) in [
            (a, STEP * i64::from(move_a)),
            (b, -STEP * i64::from(move_b)),
        ] {
            if delta == 0 {
                continue;
            }
            for who in pair {
                let from = feet[&who];
                w.controller
                    .carry(
                        who,
                        Track {
                            link: None,
                            line: vec![from, Vec3::new(from.x, from.y, from.z + delta)],
                            speed: STEP * 20,
                            to: floor,
                            arrive: None,
                            hold: false,
                        },
                    )
                    .unwrap();
            }
        }
        struct Order<J> {
            joint: J,
            first: Id,
            second: Id,
        }
        impl<J: Joint> Joint for Order<J> {
            fn crews(&mut self, at: i64) -> Vec<(Id, Vec<Id>)> {
                let mut crews = self.joint.crews(at);
                assert_eq!(crews.len(), 2, "ordinary lifts grounded two complete crews");
                crews.sort_by_key(|(key, _)| *key != self.first);
                assert_eq!([crews[0].0, crews[1].0], [self.first, self.second]);
                crews
            }
            fn admit(
                &mut self,
                key: Id,
                at: i64,
                controller: &Controller,
                path: &dyn Fn(Id) -> Option<[Moved; 2]>,
            ) -> bool {
                self.joint.admit(key, at, controller, path)
            }
        }
        let (first, second) = if reverse {
            (b_key, a_key)
        } else {
            (a_key, b_key)
        };
        let mut joint = Order {
            joint: w.engine.joint(&w.tree, &w.town.versions),
            first,
            second,
        };
        let step =
            w.controller
                .step_jointly(|_, _, _| Some(&surfaces), 50_000, 20_050_000, 1, &mut joint);
        assert!(step.refused.is_empty(), "{:?}", step.refused);
        w.tick(20_050_000);

        let change = |who| w.controller.body(who).unwrap().pose.position.z - feet[&who].z;
        let [da, db] = [change(a[0]), change(b[1])];
        assert_eq!(da, change(a[1]), "long crew kept together");
        assert_eq!(db, change(b[0]), "short crew kept together");
        assert!(da == 0 || (move_a && da == STEP));
        assert!(db == 0 || (move_b && db == -STEP));
        let end_edge = edge(extent(&w, a_key, id(3), &long).0);
        let (after_short, _) = extent(&w, b_key, short_part, &short);
        assert_eq!(
            end_edge - start_edge,
            da,
            "long material follows its admitted crew only"
        );
        assert_eq!(
            after_short,
            before_short.map(|[x, z]| [x, z + db]),
            "short material follows its admitted crew only"
        );
        let gap = feet[&b[1]].z + db - end_edge;
        println!(
            "crew pair reverse={reverse} long={move_a} short={move_b}: steps {da}/{db}, swept edge/foot gap {gap} um"
        );
        if move_a && move_b {
            if gap < radius {
                conflicts.push((reverse, gap));
            }
        } else {
            assert_eq!(
                (da, db),
                (STEP * i64::from(move_a), -STEP * i64::from(move_b))
            );
            assert_eq!(gap, 285_000, "either proposed step fits alone");
        }
    }
    assert!(
        conflicts.is_empty(),
        "accepted a joint material conflict: {conflicts:?}"
    );
}

#[test]
fn a_passing_body_cannot_cross_a_held_load_or_either_stationary_carrier_in_one_step() {
    use sim::controller::Track;
    let ground = id(1);
    let surfaces = BTreeMap::from([(ground, plain_surface())]);
    let passer = id(88);
    for (x, clear) in [
        (0, false),
        (1_350_000, false),
        (-1_350_000, false),
        (2_100_000, true),
    ] {
        let mut w = Commands::new(false);
        w.run(
            0,
            Verb::Lift,
            w.crew,
            BTreeMap::from([(1, id(3).to_value())]),
        )
        .unwrap();
        w.tick(10_000_000);
        let before = Vec3::new(x, 0, -1_100_000);
        let goal = Vec3::new(x, 0, 1_100_000);
        let other = surfaces[&ground]
            .place(
                passer,
                Frame {
                    node: ground,
                    slot: None,
                },
                before,
                Quat::IDENTITY,
            )
            .unwrap();
        w.controller
            .add(
                Family {
                    name: full("test:walker"),
                    resources: vec![],
                },
                other,
            )
            .unwrap();
        w.controller
            .carry(
                passer,
                Track {
                    link: None,
                    line: vec![before, goal],
                    speed: 2_200_000,
                    to: ground,
                    arrive: None,
                    hold: false,
                },
            )
            .unwrap();
        let pair = [id(4), id(5)];
        let stood = pair.map(|id| w.controller.body(id).unwrap().pose.position);
        let mut joint = w.engine.joint(&w.tree, &w.town.versions);
        let result = w.controller.step_jointly(
            |_, _, _| Some(&surfaces),
            1_000_000,
            11_000_000,
            1,
            &mut joint,
        );
        assert!(result.refused.is_empty());
        assert_eq!(
            w.controller.body(passer).unwrap().pose.position,
            if clear { goal } else { before }
        );
        assert_eq!(
            pair.map(|id| w.controller.body(id).unwrap().pose.position),
            stood
        );
        w.tick(11_000_000);
        assert_eq!(
            w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap().parent(),
            Some(w.crew)
        );
    }
}
