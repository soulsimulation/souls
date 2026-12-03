//! #5521's first closed gate, using a synthetic ramp. No library entry is changed.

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
use sim::activity::carry::{Carry, Fixed, Load, grips};
use sim::structure::Structure;
use worldd::assembly::{Assembly, Crew, Stood};

const MM: i64 = 1000;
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

fn fixture() -> (Tree, Header, Rules, Assembly, Activities) {
    fixture_at(false)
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

fn take(held: bool) -> Result<(worldd::assembly::Taken, (Vec3, Quat)), replica::effects::Refusal> {
    let (tree, _, _, mut assembly, activities) = fixture();
    let e = entry(held);
    assembly.held_boxes =
        worldd::assembly::held_box_kinds(&Json::Obj(vec![("ramp".into(), e.clone())]));
    let load = Load::of(&e).unwrap();
    let grips = grips::grips_of(&e).unwrap();
    let stood = |n, x| Stood {
        body: id(n),
        feet: Vec3::new(x, 0, 0),
        reach: 2_060_000,
    };
    let crew = Crew {
        load: &load,
        grips: &grips,
        front: stood(4, 1_350_000),
        back: stood(5, -1_350_000),
        sides: &[],
    };
    let before = tree.to_state();
    let answer = assembly.take_check(
        &tree,
        &activities,
        id(2),
        id(3),
        (crew.front.feet, crew.back.feet),
        id(1),
        false,
        2_060_000,
        Some(&crew),
    );
    assert_eq!(tree.to_state(), before, "admission writes nothing");
    answer
}

#[test]
fn legacy_ramp_without_a_held_box_keeps_its_take() {
    let (taken, slot) = take(false).unwrap();
    assert_eq!(slot, (Vec3::ZERO, Quat::IDENTITY));
    assert_eq!(taken.from, (Vec3::ZERO, Quat::IDENTITY));
    assert_eq!(taken.to, (Vec3::new(0, 1050 * MM, 0), Quat::IDENTITY));
}

#[test]
fn a_held_box_take_is_closed_before_any_motion_is_admitted() {
    let result = take(true);
    assert_eq!(
        result.as_ref().err().map(|r| r.name),
        Some("part.way-unproven"),
        "held_mm must not silently use an unchecked axis-aligned take"
    );
}

#[test]
fn a_preexisting_level_carry_can_still_run_set_down() {
    // A newly closed take must not strand a carry already in the world. This exercises the real
    // set-down mechanism through its final transfer, rather than merely recognizing a command name.
    let (mut tree, header, rules, _, _) = fixture();
    let load = Load::of(&entry(false)).unwrap();
    let mut carry = Carry::new(id(2), id(3), id(1), Audience::Everyone, header, rules);
    carry.load = load;
    let (front, back) = (Vec3::new(1_350_000, 0, 0), Vec3::new(-1_350_000, 0, 0));
    // Establish the old, level carry with today's lift before asking the fallback to finish it.
    let (_, lifted) = carry
        .lift(
            &mut tree,
            0,
            front,
            back,
            (Vec3::ZERO, Quat::IDENTITY),
            id(20),
        )
        .unwrap();
    carry
        .step(&mut tree, lifted, front, back, &Fixed::new(vec![]))
        .unwrap();
    // The entry gains held_mm while this already-level carry exists. Its actual pose must win.
    carry.load = Load::of(&entry(true)).unwrap();
    let (_, rested) = carry
        .set_down(&tree, lifted + 1, id(1), front, back, None, id(21))
        .unwrap();
    assert!(carry.lower(&mut tree, rested, || Ok(id(22))).unwrap());
    let load = tree.node(tree.handle(id(3)).unwrap()).unwrap();
    assert_eq!(load.parent(), Some(id(1)));
    assert_eq!(load.slot(), None);
    let pose = load.place().unwrap();
    assert_eq!(
        (pose.position, pose.orientation),
        (Vec3::ZERO, Quat::IDENTITY)
    );
    assert!(!carry.lowering());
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
    fn stored_held_box(&mut self, value: Value) {
        self.stored_geometry(152, value);
    }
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
    fn flush(&mut self) {
        let out = self.engine.out();
        self.commit(out);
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

#[test]
fn public_refused_take_and_lift_offer_a_leave_that_releases_the_crew() {
    for verb in [
        Verb::Take,
        Verb::Lift,
        Verb::Raise,
        Verb::Lower,
        Verb::Unseat,
    ] {
        let mut w = Commands::new(true);
        let before = w.tree.to_state();
        let why = w
            .run(0, verb, w.crew, BTreeMap::from([(1, id(3).to_value())]))
            .unwrap_err();
        assert_eq!(why.name, "part.way-unproven");
        assert!(why.detail.contains("next: activity:leave"), "{why:?}");
        assert_eq!(
            w.tree.to_state(),
            before,
            "the refused command writes nothing"
        );
        assert_eq!(
            w.run(0, Verb::SetDown, w.crew, BTreeMap::new())
                .expect_err("an unloaded crew has no pretend set-down")
                .name,
            "not-carried"
        );
        for who in [0, 1] {
            w.run(who, Verb::Leave, w.crew, BTreeMap::new()).unwrap();
        }
        assert!(w.tree.handle(w.crew).is_none(), "both carriers have left");
        let part = w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap();
        assert_eq!((part.parent(), part.slot()), (Some(id(1)), None));
        assert_eq!(part.place().unwrap().position, Vec3::ZERO);
    }
}

#[test]
fn public_stored_held_geometry_closes_new_tracks_without_an_entry_flag() {
    for value in [
        Value::Array(
            [0, 0, 0, 1000, 0, 0, 0, 300, 0, 0, 0, 500]
                .map(Value::Uint)
                .to_vec(),
        ),
        Value::Array(vec![]),
    ] {
        for verb in [
            Verb::Take,
            Verb::Lift,
            Verb::Raise,
            Verb::Lower,
            Verb::Unseat,
        ] {
            let mut w = Commands::new(false);
            w.stored_held_box(value.clone());
            let before = w.tree.to_state();
            let result = w.run(0, verb, w.crew, BTreeMap::from([(1, id(3).to_value())]));
            let why = result
                .expect_err("stored geometry closes the track independently of the kind entry");
            assert_eq!(why.name, "part.way-unproven");
            assert!(why.detail.contains("next: activity:leave"));
            assert_eq!(w.tree.to_state(), before);
            for who in [0, 1] {
                w.run(who, Verb::Leave, w.crew, BTreeMap::new()).unwrap();
            }
            let part = w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap();
            assert_eq!((part.parent(), part.slot()), (Some(id(1)), None));
            assert!(w.tree.handle(w.crew).is_none());
        }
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
fn a_creator_cannot_change_held_geometry_while_a_crew_supports_the_standing_part() {
    use replica::edit::{Op, Ref};
    for field in [12, 152] {
        let w = Commands::new_at(false, true);
        let why = creator_edit(
            &w,
            vec![Op::Set {
                node: Ref::Node(id(3)),
                field,
                to: geometry_value(field),
            }],
        )
        .expect_err("both representations protect the supporting crew");
        assert_eq!(why.name, "edit.in-use", "field {field}: {why:?}");
    }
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

#[test]
fn creator_placement_into_an_empty_activity_or_body_slot_has_geometry_parity() {
    use replica::edit::{Op, Ref, Spot};
    for body_slot in [false, true] {
        let mut outcomes = Vec::new();
        for field in [12, 152] {
            let mut w = Commands::new(false);
            // The body's two real manipulators exist in the controller; explicitly admit things to its fixture kind.
            if body_slot {
                w.rules
                    .kinds
                    .get_mut(full("test:walker").as_str())
                    .unwrap()
                    .slots
                    .insert(1, ["thing".into()].into());
            }
            let result = creator_edit(
                &w,
                vec![Op::Place {
                    name: 1,
                    kind: full("test:ramp"),
                    parent: Ref::Node(if body_slot { id(4) } else { w.crew }),
                    at: Spot {
                        slot: Some(1),
                        position: Vec3::ZERO,
                        orientation: Quat::IDENTITY,
                        support: Support::Slot,
                    },
                    audience: Audience::Everyone,
                    fields: BTreeMap::from([(field, geometry_value(field))]),
                }],
            );
            outcomes.push((
                field,
                result.as_ref().err().map(|r| (r.name, r.detail.clone())),
            ));
        }
        assert_eq!(
            outcomes[0].1, outcomes[1].1,
            "body slot {body_slot}: {outcomes:?}"
        );
        eprintln!(
            "empty {} slot creator Place12/152: {outcomes:?}",
            if body_slot { "body" } else { "activity" }
        );
    }
}

#[test]
fn a_creator_cannot_evade_geometry_in_use_by_removing_the_crew_in_the_same_batch() {
    use replica::edit::{Op, Ref};
    for field in [12, 152] {
        for remove_first in [false, true] {
            let w = Commands::new_at(false, true);
            let mut ops = vec![
                Op::Set {
                    node: Ref::Node(id(3)),
                    field,
                    to: geometry_value(field),
                },
                Op::Remove {
                    node: Ref::Node(w.crew),
                },
            ];
            if remove_first {
                ops.reverse();
            }
            let why = creator_edit(&w, ops).expect_err("pre-edit holders still protect their part");
            assert_eq!(
                why.name, "edit.in-use",
                "field {field}, remove first {remove_first}: {why:?}"
            );
        }
    }
}

#[test]
fn creator_geometry_guard_preserves_unchanged_unrelated_and_unheld_edits() {
    use replica::edit::{Op, Ref};
    for field in [12, 152] {
        let mut w = Commands::new_at(false, true);
        w.commit(vec![Effect {
            envelope: Envelope {
                sequence: w.tree.next(),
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
                    to: geometry_value(field),
                    by: None,
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        }]);
        creator_edit(
            &w,
            vec![Op::Set {
                node: Ref::Node(id(3)),
                field,
                to: geometry_value(field),
            }],
        )
        .unwrap();
        creator_edit(
            &w,
            vec![Op::Set {
                node: Ref::Node(id(3)),
                field: 90,
                to: Value::Uint(1),
            }],
        )
        .unwrap();
        let unheld = Commands::new(false);
        creator_edit(
            &unheld,
            vec![Op::Set {
                node: Ref::Node(id(3)),
                field,
                to: geometry_value(field),
            }],
        )
        .unwrap();
    }
}

#[test]
fn creator_rows_cannot_change_standing_geometry_under_a_supporting_crew() {
    use replica::edit::{Op, Ref};
    let mut w = Commands::new_at(false, true);
    w.stored_geometry(12, geometry_value(12));
    let Value::Array(mut rows) = geometry_value(12) else {
        unreachable!()
    };
    let Value::Array(row) = &mut rows[0] else {
        unreachable!()
    };
    row[6] = Value::Uint(700);
    let why = creator_edit(
        &w,
        vec![Op::Rows {
            node: Ref::Node(id(3)),
            field: 12,
            rows,
        }],
    )
    .expect_err("Rows lowers to the same guarded geometry Set");
    assert_eq!(why.name, "edit.in-use", "{why:?}");
}

#[test]
fn the_geometry_in_use_rule_preserves_existing_world_and_soul_writes() {
    let w = Commands::new_at(false, true);
    let structure = Structure::from_entries(&w.entries);
    for actor in [Actor::World, Actor::Soul(id(10))] {
        for field in [12, 152] {
            let effect = Effect {
                envelope: Envelope {
                    sequence: w.tree.next(),
                    at: 300_000,
                    cause: Cause::World,
                    actor,
                    audience: Audience::Everyone,
                    node: id(3),
                },
                body: Body::Changes(vec![ChangeRec {
                    change: Change::Set {
                        node: id(3),
                        field,
                        to: geometry_value(field),
                        by: None,
                    },
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            };
            structure
                .check(&w.tree, &[effect])
                .expect("ordinary engine field writes retain their existing admission");
        }
    }
}

#[test]
fn public_preexisting_level_carry_offers_set_down_and_finishes_on_the_ground() {
    let mut w = Commands::new(false);
    w.run(
        0,
        Verb::Lift,
        w.crew,
        BTreeMap::from([(1, id(3).to_value())]),
    )
    .unwrap();
    w.tick(10_000_000);
    assert_eq!(
        w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap().parent(),
        Some(w.crew)
    );
    // The entry is replaced while a real level carry exists. No held motion is newly admitted.
    let entries = Arc::new(Json::Obj(vec![("ramp".into(), entry(true))]));
    w.engine = w.engine.with_loads(&entries);
    for verb in [Verb::Turn, Verb::Put] {
        let before = w.tree.to_state();
        let why = w.run(0, verb, w.crew, BTreeMap::new()).unwrap_err();
        assert_eq!(why.name, "part.way-unproven");
        assert!(why.detail.contains("next: carry:set-down"), "{why:?}");
        assert_eq!(w.tree.to_state(), before);
    }
    w.run(0, Verb::SetDown, w.crew, BTreeMap::new()).unwrap();
    w.tick(20_000_000);
    let part = w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap();
    assert_eq!((part.parent(), part.slot()), (Some(id(1)), None));
    assert_eq!(
        (
            part.place().unwrap().position,
            part.place().unwrap().orientation
        ),
        (Vec3::ZERO, Quat::IDENTITY)
    );
    for who in [0, 1] {
        w.run(who, Verb::Leave, w.crew, BTreeMap::new()).unwrap();
    }
    assert!(w.tree.handle(w.crew).is_none());
}

#[test]
fn public_standing_holder_keeps_its_existing_release_when_entry_gains_a_held_box() {
    let mut w = Commands::new_at(false, true);
    let before = w.tree.to_state();
    let why = w.run(0, Verb::Leave, w.crew, BTreeMap::new()).unwrap_err();
    assert!(
        matches!(why.name, "support.holders" | "support.none"),
        "{why:?}"
    );
    assert_eq!(w.tree.to_state(), before);
    let entries = post_entry_with_held_box(&w.entries);
    w.engine = w.engine.with_loads(&entries).with_structure(&entries);
    let why = w
        .run(
            0,
            Verb::Take,
            w.crew,
            BTreeMap::from([(1, id(3).to_value())]),
        )
        .unwrap_err();
    assert_eq!(why.name, "part.way-unproven");
    assert!(why.detail.contains("next: part:unseat"), "{why:?}");
    w.run(
        0,
        Verb::Unseat,
        w.crew,
        BTreeMap::from([(1, id(3).to_value())]),
    )
    .expect("a standing holder retains its existing escape, since Leave is refused");
    let (ready, refused) = w.engine.assembled();
    assert!(refused.is_empty());
    assert_eq!(ready.len(), 1);
    for r in ready {
        w.commit(r.effects.clone());
        w.engine.part_written(&r, true, 200_000, &w.tree);
        w.flush();
    }
    w.tick(10_000_000);
    w.run(0, Verb::SetDown, w.crew, BTreeMap::new()).unwrap();
    w.tick(20_000_000);
    let part = w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap();
    assert_eq!((part.parent(), part.slot()), (Some(id(1)), None));
    for who in [0, 1] {
        w.run(who, Verb::Leave, w.crew, BTreeMap::new()).unwrap();
    }
    assert!(w.tree.handle(w.crew).is_none());
}

fn post_entry_with_held_box(original: &Json) -> Arc<Json> {
    let mut post = json::parse(POST).unwrap();
    let Json::Obj(p) = &mut post else {
        unreachable!()
    };
    let (_, Json::Obj(g)) = p.iter_mut().find(|(k, _)| k == "geometry").unwrap() else {
        unreachable!()
    };
    g.push((
        "held_mm".into(),
        Json::Arr([2100, 60, 120, 1000].map(Json::Int).to_vec()),
    ));
    let mut entries = original.clone();
    let Json::Obj(es) = &mut entries else {
        unreachable!()
    };
    es.iter_mut().find(|(k, _)| k == "post").unwrap().1 = post;
    Arc::new(entries)
}

#[test]
fn public_standing_held_box_does_not_inherit_the_legacy_unseat_exception() {
    let mut w = Commands::new_at(false, true);
    let entries = post_entry_with_held_box(&w.entries);
    w.engine = w.engine.with_loads(&entries).with_structure(&entries);
    w.commit(vec![Effect {
        envelope: Envelope {
            sequence: w.tree.next(),
            at: 110_000,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: id(3),
        },
        body: Body::Changes(vec![ChangeRec {
            change: Change::Set {
                node: id(3),
                field: 152,
                to: Value::Array(
                    [0, 0, 0, 1000, 0, 0, 0, 300, 0, 0, 0, 500]
                        .into_iter()
                        .map(Value::Uint)
                        .collect(),
                ),
                by: None,
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    }]);
    let before = w.tree.to_state();
    let result = w.run(
        0,
        Verb::Unseat,
        w.crew,
        BTreeMap::from([(1, id(3).to_value())]),
    );
    let why = result.expect_err("a stored held box requires its own proven take sweep");
    assert_eq!(why.name, "part.way-unproven");
    assert!(
        !why.detail.contains("next: activity:leave"),
        "Leave cannot release this support: {why:?}"
    );
    assert_eq!(w.tree.to_state(), before);
    assert!(w.engine.assembled().0.is_empty());
}

#[test]
fn malformed_custom_held_geometry_cannot_bypass_the_closed_guard() {
    let mut w = Commands::new(false);
    let mut ramp = entry(true);
    let Json::Obj(fields) = &mut ramp else {
        unreachable!()
    };
    let (_, Json::Obj(geometry)) = fields.iter_mut().find(|(k, _)| k == "geometry").unwrap() else {
        unreachable!()
    };
    geometry.iter_mut().find(|(k, _)| k == "held_mm").unwrap().1 = Json::Null;
    let entries = Arc::new(Json::Obj(vec![("ramp".into(), ramp)]));
    w.engine = w.engine.with_loads(&entries);
    let before = w.tree.to_state();
    let why = w
        .run(
            0,
            Verb::Lift,
            w.crew,
            BTreeMap::from([(1, id(3).to_value())]),
        )
        .unwrap_err();
    assert_eq!(why.name, "part.way-unproven");
    assert_eq!(w.tree.to_state(), before);
    for who in [0, 1] {
        w.run(who, Verb::Leave, w.crew, BTreeMap::new()).unwrap();
    }
}

#[test]
fn public_walk_goal_does_not_classify_a_held_only_obstacle_as_ground_cover() {
    use replica::move_check::Ask;
    use worldd::bodies::{Asked, Bodies};
    let goals: Vec<_> = [false, true]
        .into_iter()
        .map(|with_empty_standing_field| {
            let mut w = Commands::new(false);
            let signed = |n: i64| {
                if n >= 0 {
                    Value::Uint(n as u64)
                } else {
                    Value::Nint((-1 - n) as u64)
                }
            };
            let row = |a: &[i64]| Value::Array(a.iter().copied().map(signed).collect());
            let [qw, _, qy, _] = Quat::from_yaw_mdeg(90_000).unwrap().parts();
            let mut changes = vec![
                Change::Set {
                    node: id(3),
                    field: 11,
                    to: Value::Array(vec![
                        row(&[-2000, -2000]),
                        row(&[2000, -2000]),
                        row(&[2000, 2000]),
                        row(&[-2000, 2000]),
                    ]),
                    by: None,
                },
                Change::Set {
                    node: id(3),
                    field: 152,
                    to: row(&[0, 0, 0, 1000, 0, 0, 0, 300, 0, 0, 0, 500]),
                    by: None,
                },
                Change::Reparent {
                    node: id(3),
                    from: Frame {
                        node: id(1),
                        slot: None,
                    },
                    pose: Pose {
                        frame: Frame {
                            node: id(1),
                            slot: None,
                        },
                        position: Vec3::new(0, 1_000_000, 0),
                        orientation: Quat::new(qw, 0, 0, qy).unwrap(),
                        support: Support::Surface {
                            surface: id(1),
                            height: 0,
                        },
                    },
                },
            ];
            if with_empty_standing_field {
                changes.push(Change::Set {
                    node: id(3),
                    field: 12,
                    to: Value::Array(vec![]),
                    by: None,
                });
            }
            w.commit(vec![Effect {
                envelope: Envelope {
                    sequence: w.tree.next(),
                    at: 200_000,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node: id(3),
                },
                body: Body::Changes(
                    changes
                        .into_iter()
                        .map(|change| ChangeRec {
                            change,
                            rest: Rest::new(),
                        })
                        .collect(),
                ),
                events: None,
                rest: Rest::new(),
            }]);
            let doors = sim::links::Doors::new(w.header.clone(), w.rules.clone(), w.tree.next());
            let town = Town::new(w.tree.frozen(), id(1), doors).unwrap();
            let mut bodies = Bodies::new(town, 50_000).unwrap();
            bodies
                .add_body(
                    Family {
                        name: full("test:walker"),
                        resources: vec![Resource {
                            name: name("test:legs"),
                            class: Class::Locomotion,
                            slot: None,
                        }],
                    },
                    *w.controller.body(id(4)).unwrap(),
                )
                .unwrap();
            let result = bodies.start(vec![(
                id(300),
                Asked {
                    body: id(4),
                    actor: Actor::World,
                    ask: Ask::Walk {
                        node: id(3),
                        point: None,
                        gait: None,
                    },
                    fallbacks: vec![],
                },
            )]);
            assert!(result.iter().all(|(_, r)| r.is_ok()), "{result:?}");
            let target = bodies.runner.asks[&id(4)].0;
            (target.node, target.point())
        })
        .collect();
    assert_eq!(
        goals[0], goals[1],
        "field 12's absence cannot turn the same held obstacle into a ground place"
    );
}

#[test]
fn held_geometry_survives_archive_base_and_record_restore() {
    use archive::{Archiver, Base, fetch, restore};
    use directoryd::directory::store::Memory;
    use replica::ids::Version;
    use sim::checkpoint::{Blobs, Checkpoints};
    let (mut tree, header, _, _, _) = fixture();
    let [w, _, y, _] = Quat::from_yaw_mdeg(90_000).unwrap().parts();
    let roll = Quat::new(w, 0, 0, y).unwrap();
    let pose = |orientation| Pose {
        frame: Frame {
            node: id(1),
            slot: None,
        },
        position: Vec3::new(0, 1_000_000, 0),
        orientation,
        support: Support::Surface {
            surface: id(1),
            height: 0,
        },
    };
    let part = |tree: &Tree, at, changes: Vec<Change>| {
        Part::of_effects(
            header.hash().to_bytes(),
            vec![Effect {
                envelope: Envelope {
                    sequence: tree.next(),
                    at,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node: id(3),
                },
                body: Body::Changes(
                    changes
                        .into_iter()
                        .map(|change| ChangeRec {
                            change,
                            rest: Rest::new(),
                        })
                        .collect(),
                ),
                events: None,
                rest: Rest::new(),
            }],
        )
        .unwrap()
    };
    let held = geometry_value(152);
    let first = part(
        &tree,
        1,
        vec![
            Change::Set {
                node: id(3),
                field: 12,
                to: geometry_value(12),
                by: None,
            },
            Change::Set {
                node: id(3),
                field: 152,
                to: held.clone(),
                by: None,
            },
            Change::Reparent {
                node: id(3),
                from: Frame {
                    node: id(1),
                    slot: None,
                },
                pose: pose(roll),
            },
        ],
    );
    tree.apply(&header, &first).unwrap();
    let chosen = |tree: &Tree| {
        sim::ground::scene::solids_under(tree, tree.handle(id(3)).unwrap(), tree.root()).unwrap()
    };
    let tilted = chosen(&tree);
    assert_eq!((tilted[0].y0, tilted[0].y1), (0, 2_000_000));
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../.local")
        .join(format!("held-box-archive-{}", std::process::id()));
    let mut checkpoints = Checkpoints::open(&dir, 1, Blobs::default()).unwrap();
    let version = Version {
        lineage: header.lineage,
        zone: header.zone,
        epoch: header.epoch,
        sequence: tree.next(),
    };
    checkpoints
        .take(&mut tree, version, 0, b"synthetic-archive-seed")
        .unwrap();
    checkpoints.wait().unwrap();
    let base = Base::read(
        header.stored(),
        &std::fs::read(dir.join("ckpt-00000000000000000000")).unwrap(),
    )
    .unwrap();
    let base_tree = base.tree().unwrap();
    assert_eq!(chosen(&base_tree), tilted);
    assert_eq!(
        base_tree
            .node(base_tree.handle(id(3)).unwrap())
            .unwrap()
            .fields()
            .get(&152),
        Some(&held)
    );
    let store = Memory::default();
    let prefix = "worlds/held-box-test/";
    let mut archiver = Archiver::open_based(&store, prefix, &base).unwrap();
    let level = part(
        &tree,
        60_000_000,
        vec![Change::Reparent {
            node: id(3),
            from: Frame {
                node: id(1),
                slot: None,
            },
            pose: pose(Quat::IDENTITY),
        }],
    );
    tree.apply(&header, &level).unwrap();
    archiver.push(0, level.stored().to_vec()).unwrap();
    archiver.flush().unwrap();
    let fetched = fetch(&store, prefix).unwrap();
    assert!(fetched.base.is_some());
    assert!(!fetched.segments.is_empty());
    let mut restored = restore(&fetched).unwrap();
    assert_eq!(
        restored
            .node(restored.handle(id(3)).unwrap())
            .unwrap()
            .fields()
            .get(&152),
        Some(&held)
    );
    assert_eq!(chosen(&restored), chosen(&tree));
    assert_eq!(
        (chosen(&restored)[0].y0, chosen(&restored)[0].y1),
        (1_000_000, 1_600_000)
    );
    assert_ne!(chosen(&restored), tilted);
    let restored_seal = restored.seal().unwrap();
    assert_eq!(restored_seal.hashes(), tree.seal().unwrap().hashes());
    // Export the exact records held by the native Copy. The adapter transports its roots/record API to JS;
    // exportOf and allFields are the production daemon functions, with no reimplementation of export.
    for (mut source, turn) in [(base_tree, roll), (restored, Quat::IDENTITY)] {
        use replica::encode::to_hex;
        use replica::sync::{Copy, Records, Served};
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut records = Records::default();
        let checkpoint = sim::checkpoint::read_bytes(&base.checkpoint).unwrap();
        records.extend(checkpoint.blobs.records());
        if turn == Quat::IDENTITY {
            records.keep(&restored_seal);
        }
        records.keep(&source.seal().unwrap());
        let mut copy = Copy::default();
        copy.sync(
            &[id(1)],
            &mut Served {
                tree: &source,
                records: &records,
            },
        )
        .unwrap();
        let mut input = format!(
            "{}\n{}\n",
            to_hex(&copy.roots()[&id(1)]),
            turn.parts()
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" ")
        );
        for hash in copy.reach().unwrap() {
            input.push_str(&format!(
                "{} {}\n",
                to_hex(&hash),
                to_hex(copy.record(&hash).unwrap())
            ));
        }
        let script = r#"
import fs from 'node:fs';
import assert from 'node:assert/strict';
import { exportOf, importOf } from './client/src/creator/genesis.mjs';
import { cloneFile } from './client/src/creator/things.mjs';
const lines = fs.readFileSync(0, 'utf8').trim().split('\n');
const root = lines.shift(), turn = lines.shift().split(' ').map(Number);
const records = new Map(lines.map(line => { const [hash, hex] = line.split(' '); return [hash, Buffer.from(hex,'hex')]; }));
const copy = { roots: () => JSON.stringify({root}), record: hash => records.get(hash) };
const file = exportOf(copy);
const load = file.nodes.find(n => n.id.endsWith('-3'));
assert.ok(load);
assert.deepEqual(load.fields[152], [0,0,0,1000,0,0,0,300,0,0,0,500]);
assert.deepEqual(load.pose.orientation, turn);
assert.deepEqual(load.pose.at, [0,1000000,0]);
const cloned = cloneFile(file.nodes, load.id, {at:[4,0]});
const placed = importOf(cloned.file, file).next();
assert.equal(placed.length, 1);
assert.equal(placed[0].op, 'place');
assert.deepEqual(placed[0].fields[152], load.fields[152]);
assert.deepEqual(placed[0].orientation, turn);
"#;
        let mut node = Command::new("node")
            .args(["--input-type=module", "-e", script])
            .current_dir(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        node.stdin
            .take()
            .unwrap()
            .write_all(input.as_bytes())
            .unwrap();
        let out = node.wait_with_output().unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    drop(archiver);
    drop(checkpoints);
    std::fs::remove_dir_all(dir).unwrap();
}
