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
                    (sim::structure::F_KEPT, Value::Uint(2)),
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
    /// The crew's kind, for an engine built again at a restart ([`Commands::restart`]).
    kind: ActivityKind,
    controller: Controller,
    slots: Slots,
    town: Town,
    serial: u64,
    crew: Id,
    /// The engine's takes and seatings, not yet written (the clock writes them with the walkers' maps).
    parts: Vec<worldd::assembly::Ready>,
    /// The leaves asked through [`Commands::run`], by intent: their open requests, whose answers a kept row is written
    /// with, as the clock writes it.
    leaves: BTreeMap<Id, (Id, Id, Id)>,
}
/// The two walkers' bodies, standing either side of the bay, as a world starts or restarts with them.
fn walkers() -> Controller {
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
    controller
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
        let engine = Engine::new(
            header.clone(),
            rules.clone(),
            vec![kind.clone()],
            Scope([0x53; 16]),
        )
        .with_loads(&entries)
        .with_structure(&entries);
        let controller = walkers();
        let doors = sim::links::Doors::new(header.clone(), rules.clone(), tree.next());
        let town = Town::new(tree.frozen(), id(1), doors).unwrap();
        let mut w = Self {
            entries,
            tree,
            header,
            rules,
            engine,
            kind,
            controller,
            slots: Slots::new(),
            town,
            serial: 100,
            crew: Id::new(Scope([0x53; 16]), 1).unwrap(),
            parts: Vec::new(),
            leaves: BTreeMap::new(),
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
                        field: sim::structure::F_KEPT,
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
        if verb == Verb::Leave {
            self.leaves.insert(act.id, (act.soul, act.body, target));
        }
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
    /// maps (#7128). Its takes and seatings are kept for the test to write ([`Commands::assembled`]).
    fn flush(&mut self) {
        let out = self.engine.out();
        self.commit(out);
        let (ready, refused) = self.engine.assembled();
        assert!(refused.is_empty(), "{refused:?}");
        for r in ready {
            if matches!(
                r.step,
                worldd::assembly::Step::GenericLift | worldd::assembly::Step::GenericLanding
            ) {
                self.commit(r.effects.clone());
                let at = self.serial as i64 * 1000;
                self.engine.part_written(&r, true, at, &self.tree);
                self.flush();
            } else {
                self.parts.push(r);
            }
        }
    }
    /// The world restarted from its tree: the walkers' bodies where they stand, an engine built again and restored,
    /// the steps prepared and not written lost.
    fn restart(&mut self) {
        self.controller = walkers();
        self.slots = Slots::new();
        self.engine = Engine::new(
            self.header.clone(),
            self.rules.clone(),
            vec![self.kind.clone()],
            Scope([0x54; 16]),
        )
        .with_loads(&self.entries)
        .with_structure(&self.entries);
        self.engine
            .restore(&self.tree, &mut self.controller, &mut self.slots)
            .unwrap();
        self.parts.clear();
        self.flush();
    }
    fn assembled(&mut self) -> Vec<worldd::assembly::Ready> {
        self.flush();
        std::mem::take(&mut self.parts)
    }
    fn commit(&mut self, mut out: Vec<Effect>) {
        // A kept leave's row with its request's answer, as the clock writes it; a leave this harness did not ask is
        // written as it is.
        let _ = worldd::engine::steps::append_member_leave_answers(&mut out, |intent| {
            let &(soul, body, crew) = self.leaves.get(&intent)?;
            let scope = Scope([0x10; 16]);
            Some(worldd::engine::steps::PendingLeaveAnswer {
                intent,
                body,
                key: vec![1],
                request: replica::intents::Intent {
                    actor: Actor::Soul(soul),
                    verb: Name::new("activity:leave").unwrap(),
                    target: Some(replica::intents::Target::Node(crew)),
                    parameters: BTreeMap::new(),
                    sequence: intent.counter(),
                    basis: replica::ids::Version {
                        lineage: scope,
                        zone: Id::new(scope, 0).unwrap(),
                        epoch: 1,
                        sequence: 0,
                    }
                    .to_value(),
                    expiry: 1_000_000_000,
                    resources: Vec::new(),
                    fallbacks: Vec::new(),
                    replaces: None,
                    body: None,
                    reflex: false,
                },
            })
        });
        // Numbered from the tree's next, as the clock numbers a tick's entries (several acts' entries in one part).
        for (k, e) in out.iter_mut().enumerate() {
            e.envelope.sequence = self.tree.next() + k as u64;
        }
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
    // (A standing holder's leave is kept and lays the part down first: `a_standing_holders_leave_is_kept_...`.)
    let mut w = Commands::new_at(false, true);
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
    .expect("a standing holder retains its existing release");
    let ready = w.assembled();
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
    assert!(w.assembled().is_empty());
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

fn creator_edit(
    w: &mut Commands,
    ops: Vec<replica::edit::Op>,
) -> Result<(), replica::edit::Refused> {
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
    } else {
        w.tree = live.tree().frozen();
    }
    result.map(|_| ())
}

#[test]
fn creator_cannot_add_stored_geometry_that_blocks_a_standing_holders_release() {
    use replica::edit::{Op, Ref};
    let mut w = Commands::new_at(false, true);
    let before = w.tree.to_state();
    let value = Value::Array(
        [0, 0, 0, 1000, 0, 0, 0, 300, 0, 0, 0, 500]
            .map(Value::Uint)
            .to_vec(),
    );
    let result = creator_edit(
        &mut w,
        vec![Op::Set {
            node: Ref::Node(id(3)),
            field: 152,
            to: value.clone(),
        }],
    );
    if result.is_ok() {
        assert_eq!(
            w.tree
                .node(w.tree.handle(id(3)).unwrap())
                .unwrap()
                .fields()
                .get(&152),
            Some(&value),
            "the guarded creator edit really committed"
        );
        let edited = w.tree.to_state();
        let unseat = w
            .run(
                0,
                Verb::Unseat,
                w.crew,
                BTreeMap::from([(1, id(3).to_value())]),
            )
            .expect_err("the new stored-geometry guard blocks the existing release");
        assert_eq!(unseat.name, "part.way-unproven");
        assert!(!unseat.detail.contains("next: activity:leave"));
        assert_eq!(w.tree.to_state(), edited);
        panic!("creator Set152 committed on a standing held part; Unseat={unseat:?}");
    }
    let why = result.unwrap_err();
    assert_eq!(why.name, "edit.in-use", "{why:?}");
    assert_eq!(
        w.tree.to_state(),
        before,
        "the part and supporting crew stay unchanged"
    );
    w.run(
        0,
        Verb::Unseat,
        w.crew,
        BTreeMap::from([(1, id(3).to_value())]),
    )
    .expect("the rejected creator edit leaves the ordinary release available");
    let ready = w.assembled();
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
    assert!(!part.fields().contains_key(&152));
    for who in [0, 1] {
        w.run(who, Verb::Leave, w.crew, BTreeMap::new()).unwrap();
    }
    assert!(w.tree.handle(w.crew).is_none());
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

#[test]
fn a_creator_cannot_change_held_geometry_while_a_crew_supports_the_standing_part() {
    use replica::edit::{Op, Ref};
    for field in [12, 152] {
        let mut w = Commands::new_at(false, true);
        let why = creator_edit(
            &mut w,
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
fn a_creator_cannot_evade_geometry_in_use_by_removing_the_crew_in_the_same_batch() {
    use replica::edit::{Op, Ref};
    for field in [12, 152] {
        for remove_first in [false, true] {
            let mut w = Commands::new_at(false, true);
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
            let why =
                creator_edit(&mut w, ops).expect_err("pre-edit holders still protect their part");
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
            &mut w,
            vec![Op::Set {
                node: Ref::Node(id(3)),
                field,
                to: geometry_value(field),
            }],
        )
        .unwrap();
        creator_edit(
            &mut w,
            vec![Op::Set {
                node: Ref::Node(id(3)),
                field: 90,
                to: Value::Uint(1),
            }],
        )
        .unwrap();
        let mut unheld = Commands::new(false);
        creator_edit(
            &mut unheld,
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
        &mut w,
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

/// #7136: a load whose grips do not read (here the front grip's lying hand offsets are not centered) never stops the
/// engine and is never carried as a load with no grips: its kind is kept unread, and its lift and its take are refused
/// `entry.unread`, with the kind, what does not read and why, and nothing moves.
#[test]
fn a_load_whose_grips_do_not_read_is_refused_by_name_not_carried() {
    let mut w = Commands::new(false);
    let mut ramp = entry(false);
    let Json::Obj(fields) = &mut ramp else {
        unreachable!()
    };
    let (_, Json::Obj(points)) = fields.iter_mut().find(|(k, _)| k == "points").unwrap() else {
        unreachable!()
    };
    let (_, Json::Obj(front)) = points.iter_mut().find(|(k, _)| k == "front").unwrap() else {
        unreachable!()
    };
    front.push((
        "hand_offsets_mm".into(),
        json::parse("[[0, 0, 150], [0, 0, -140]]").unwrap(),
    ));
    let entries = Arc::new(Json::Obj(vec![("ramp".into(), ramp)]));
    w.engine = w.engine.with_loads(&entries);
    for verb in [Verb::Lift, Verb::Take] {
        let before = w.tree.to_state();
        let why = w
            .run(0, verb, w.crew, BTreeMap::from([(1, id(3).to_value())]))
            .unwrap_err();
        assert_eq!(why.name, "entry.unread", "{verb:?}: {why:?}");
        for said in [
            "kind test:ramp",
            "its grips do not read",
            "grip front: hand_offsets_mm",
        ] {
            assert!(why.detail.contains(said), "{said}: {why:?}");
        }
        assert_eq!(w.tree.to_state(), before);
    }
}

/// The kept leaves `crew`'s node names, by intent (`worldd::engine::steps::F_PARKED_LEAVES`).
fn kept_on(w: &Commands, crew: Id) -> Vec<Id> {
    let Some(Value::Array(top)) = w
        .tree
        .handle(crew)
        .and_then(|h| w.tree.node(h))
        .and_then(|n| {
            n.fields()
                .get(&worldd::engine::steps::F_PARKED_LEAVES)
                .cloned()
        })
    else {
        return Vec::new();
    };
    let Value::Array(rows) = &top[1] else {
        panic!("kept rows")
    };
    rows.iter()
        .map(|r| match r {
            Value::Array(pair) => match &pair[0] {
                Value::Array(ids) => replica::effects::read_id(&ids[0]).unwrap(),
                _ => panic!("kept ids"),
            },
            _ => panic!("kept row"),
        })
        .collect()
}

/// The bodies the crew's node names as its members.
fn members(w: &Commands) -> Vec<Id> {
    let Some(Value::Array(ms)) = w
        .tree
        .handle(w.crew)
        .and_then(|h| w.tree.node(h))
        .and_then(|n| n.fields().get(&replica::activity::F_MEMBERS).cloned())
    else {
        return Vec::new();
    };
    ms.iter()
        .filter_map(|m| match m {
            Value::Array(m) => replica::effects::read_id(&m[1]).ok(),
            _ => None,
        })
        .collect()
}

/// The fifth order on a holder, on a synthetic post in a synthetic bay (no rack): one of the two Souls holding the
/// post up asks to leave. B18 would leave it held by too few, so the leave is not refused: it is kept on the crew's
/// node, the leaver still holding (no holder invented), and its safe step is taken under it: the crew takes the post
/// out of the bay, as its unseat would. That step's commit is not the leave's answer. Asked again once the crew holds
/// the post off the ground's slot, the leave goes through: the post is set down on the ground and the row cleared.
#[test]
fn a_standing_holders_leave_is_kept_and_its_part_taken_down_first() {
    let mut w = Commands::new_at(false, true);
    let leave = id(w.serial + 1);
    w.run(0, Verb::Leave, w.crew, BTreeMap::new())
        .expect("a holder's leave is accepted");
    assert_eq!(kept_on(&w, w.crew), vec![leave], "kept on the crew's node");
    assert!(w.engine.waits(leave), "held, not answered");
    assert_eq!(members(&w), vec![id(4), id(5)], "the leaver still holds");
    let ready = w.assembled();
    assert_eq!(ready.len(), 1, "one safe step: the crew's unseat");
    assert_eq!(ready[0].answer_intent(), Some(leave), "under the leave");
    // Asked again while its step waits for its commit: it waits.
    let again: Vec<_> = w.engine.reruns();
    assert_eq!(again.iter().map(|a| a.id).collect::<Vec<_>>(), vec![leave]);
    let at = w.serial as i64 * 1000;
    w.engine
        .act(
            &w.tree,
            &mut w.controller,
            &mut w.slots,
            &w.town,
            &again[0],
            at,
        )
        .unwrap();
    w.flush();
    assert!(
        w.assembled().is_empty(),
        "no second step while the first waits"
    );
    for r in ready {
        w.commit(r.effects.clone());
        w.engine.part_written(&r, true, 200_000, &w.tree);
        w.flush();
    }
    w.tick(10_000_000);
    // Asked again: the post rides the crew, out of the bay; the leave goes through and the post comes down.
    let again: Vec<_> = w.engine.reruns();
    assert_eq!(again.iter().map(|a| a.id).collect::<Vec<_>>(), vec![leave]);
    w.engine
        .act(
            &w.tree,
            &mut w.controller,
            &mut w.slots,
            &w.town,
            &again[0],
            10_100_000,
        )
        .expect("the leave goes through");
    w.flush();
    w.tick(20_000_000);
    assert!(!members(&w).contains(&id(4)), "the leaver has left");
    assert!(kept_on(&w, w.crew).is_empty(), "its row is cleared");
    assert!(!w.engine.waits(leave));
    let part = w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap();
    assert_eq!(part.parent(), Some(id(1)), "the post rests on the ground");
}

/// A holder's kept leave whose safe step is refused at its commit (B18 there, say): the commit is not the leave's
/// answer. The world says why once on the crew, as for a refused preparation; asked again, its step is prepared and
/// refused again at its commit, and nothing is said again. Once a step is written, what was said is taken back (an
/// empty reason).
#[test]
fn a_holders_kept_leave_whose_step_is_refused_at_its_commit_says_so_once() {
    let mut w = Commands::new_at(false, true);
    let leave = id(w.serial + 1);
    w.run(0, Verb::Leave, w.crew, BTreeMap::new()).unwrap();
    let why = replica::effects::Refusal {
        name: "support.none",
        detail: "the post would stand unheld".into(),
    };
    for round in 0..2 {
        let ready = w.assembled();
        assert_eq!(ready.len(), 1, "its step, round {round}");
        assert_eq!(ready[0].answer_intent(), Some(leave));
        // As the clock does it: the commit told, then the refusal said where the intent is a kept leave's.
        w.engine.part_written(&ready[0], false, 150_000, &w.tree);
        let said = w
            .engine
            .kept_step_done(&w.tree, leave, Some(&why), 150_000)
            .expect("a kept leave's step");
        let expected: Vec<String> = if round == 0 {
            vec!["support.none".into()]
        } else {
            Vec::new()
        };
        assert_eq!(waiting_words(&said), expected, "said once, round {round}");
        w.commit(said);
        assert_eq!(kept_on(&w, w.crew), vec![leave], "still kept");
        assert!(w.engine.waits(leave), "not answered");
        assert_eq!(members(&w), vec![id(4), id(5)], "both still hold it");
        // Asked again: its step is prepared again.
        let again: Vec<_> = w.engine.reruns();
        assert_eq!(again.iter().map(|a| a.id).collect::<Vec<_>>(), vec![leave]);
        let at = (w.serial as i64 + round + 1) * 1000;
        w.engine
            .act(
                &w.tree,
                &mut w.controller,
                &mut w.slots,
                &w.town,
                &again[0],
                at,
            )
            .unwrap();
        let out = w.engine.out();
        assert!(waiting_words(&out).is_empty(), "prepared: nothing said");
        w.commit(out);
    }
    // Written at last: what was said is taken back.
    let ready = w.assembled();
    assert_eq!(ready.len(), 1);
    w.commit(ready[0].effects.clone());
    let kept = w.engine.member_leave_pending(&w.tree, leave);
    assert!(kept, "kept until its commit is told");
    w.engine.part_written(&ready[0], true, 200_000, &w.tree);
    let said = w
        .engine
        .kept_step_done(&w.tree, leave, None, 200_000)
        .expect("a kept leave's step");
    assert_eq!(
        waiting_words(&said),
        vec![String::new()],
        "it waits no more"
    );
    w.commit(said);
}

/// A restart while a holder's leave waits on its step, prepared and not written: the leave is kept on the crew's node,
/// so the world built again holds it and asks it again. Exactly one step goes out; once written, the leave goes
/// through, the post comes down to rest and the row is cleared, both holding until then.
#[test]
fn a_holders_kept_leave_is_asked_again_after_a_restart_and_its_part_taken_down_once() {
    let mut w = Commands::new_at(false, true);
    let leave = id(w.serial + 1);
    w.run(0, Verb::Leave, w.crew, BTreeMap::new()).unwrap();
    let lost = w.assembled();
    assert_eq!(lost.len(), 1, "its step prepared, then lost at the restart");
    w.restart();
    assert_eq!(kept_on(&w, w.crew), vec![leave], "kept across the restart");
    assert!(w.engine.waits(leave), "held again, not answered");
    assert_eq!(members(&w), vec![id(4), id(5)], "both still hold it");
    let again: Vec<_> = w.engine.reruns();
    assert_eq!(again.iter().map(|a| a.id).collect::<Vec<_>>(), vec![leave]);
    let at = w.serial as i64 * 1000 + 50_000;
    w.engine
        .act(
            &w.tree,
            &mut w.controller,
            &mut w.slots,
            &w.town,
            &again[0],
            at,
        )
        .unwrap();
    let ready = w.assembled();
    assert_eq!(ready.len(), 1, "exactly one step");
    assert_eq!(ready[0].answer_intent(), Some(leave), "under the leave");
    // Asked again while it waits for its commit: no second step.
    let again: Vec<_> = w.engine.reruns();
    assert_eq!(again.iter().map(|a| a.id).collect::<Vec<_>>(), vec![leave]);
    w.engine
        .act(
            &w.tree,
            &mut w.controller,
            &mut w.slots,
            &w.town,
            &again[0],
            at + 1000,
        )
        .unwrap();
    assert!(w.assembled().is_empty(), "no second step");
    assert_eq!(
        members(&w),
        vec![id(4), id(5)],
        "both hold it until it rests"
    );
    for r in ready {
        w.commit(r.effects.clone());
        w.engine.part_written(&r, true, at + 2000, &w.tree);
        w.flush();
    }
    w.tick(10_000_000);
    let again: Vec<_> = w.engine.reruns();
    assert_eq!(again.iter().map(|a| a.id).collect::<Vec<_>>(), vec![leave]);
    w.engine
        .act(
            &w.tree,
            &mut w.controller,
            &mut w.slots,
            &w.town,
            &again[0],
            10_100_000,
        )
        .expect("the leave goes through");
    w.flush();
    w.tick(20_000_000);
    assert!(!members(&w).contains(&id(4)), "the leaver has left");
    assert!(kept_on(&w, w.crew).is_empty(), "its row is cleared");
    assert!(!w.engine.waits(leave));
    let part = w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap();
    assert_eq!(part.parent(), Some(id(1)), "the post rests on the ground");
}

/// A holder's kept leave whose safe step is refused (here the post's held geometry is unproven, `part.way-unproven`)
/// waits, the world saying why once; the post stays where it stands, both still holding it. Its Soul's cancel ends it
/// (`Engine::kept_leave_ended`): the row is cleared and it stays a member.
#[test]
fn a_holders_kept_leave_whose_step_is_refused_waits_and_its_cancel_keeps_it_holding() {
    let mut w = Commands::new_at(false, true);
    let entries = post_entry_with_held_box(&w.entries);
    w.engine = w.engine.with_loads(&entries).with_structure(&entries);
    w.stored_held_box(Value::Array(
        [0, 0, 0, 1000, 0, 0, 0, 300, 0, 0, 0, 500]
            .map(Value::Uint)
            .to_vec(),
    ));
    w.serial += 1;
    let leave = id(w.serial);
    let act = Act {
        id: leave,
        soul: id(10),
        body: id(4),
        verb: Verb::Leave,
        target: Some(w.crew),
        params: BTreeMap::new(),
    };
    let at = w.serial as i64 * 1000;
    w.engine
        .act(&w.tree, &mut w.controller, &mut w.slots, &w.town, &act, at)
        .expect("a holder's leave is accepted");
    let out = w.engine.out();
    assert_eq!(
        waiting_words(&out),
        vec!["part.way-unproven".to_owned()],
        "said why, once"
    );
    w.commit(out);
    assert_eq!(kept_on(&w, w.crew), vec![leave]);
    assert!(w.assembled().is_empty(), "its step is refused: nothing out");
    for t in 1..=3 {
        let again: Vec<_> = w.engine.reruns();
        assert_eq!(again.len(), 1, "asked again each tick");
        let at = (w.serial as i64 + t) * 1000;
        w.engine
            .act(
                &w.tree,
                &mut w.controller,
                &mut w.slots,
                &w.town,
                &again[0],
                at,
            )
            .unwrap();
        let out = w.engine.out();
        assert!(waiting_words(&out).is_empty(), "not said again");
        w.commit(out);
        w.flush();
    }
    let part = w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap();
    assert_eq!(part.parent(), Some(id(6)), "the post stands in its bay");
    assert_eq!(members(&w), vec![id(4), id(5)], "both still hold it");
    // Its Soul cancels it: the row goes with the answer, and it stays, holding.
    let cleared = w.engine.kept_leave_ended(&w.tree, leave, 30_000_000);
    w.commit(cleared);
    assert!(kept_on(&w, w.crew).is_empty());
    assert!(!w.engine.waits(leave));
    assert!(w.engine.reruns().is_empty(), "never asked again");
    assert_eq!(members(&w), vec![id(4), id(5)]);
}

/// The reasons of the `souls:member-waiting` words in `effects`.
fn waiting_words(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == "souls:member-waiting")
        .filter_map(|ev| match ev.fields.get(&2) {
            Some(Value::Bytes(b)) => Some(String::from_utf8_lossy(b).into_owned()),
            _ => None,
        })
        .collect()
}
