//! #5521: legacy tilt-changing loads through the real command and recovery boundaries.
//! Each lifecycle trace is pinned whole, entry hash first. Take/Put separately pins the approved projection-derived
//! advice. An ordinary lift and landing are written through `Engine::assembled`, as an assembly's commits are (#7128).
//! No geometry projections are included: all effects and the final stored state are retained unchanged.
//! Lifecycle carriers are stationary; Take/Put steps carriers on the fixture surface.
//! Controller trajectories and daemon/client behavior are not traced.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use replica::activity::ActivityKind;
use replica::bodies::{Class, Family, Resource};
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, schema_hash,
};
use replica::encode::{Name, Value, encode, to_hex};
use replica::ids::{Hash, Id, Purpose, Scope, Version, sha256};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json::{self, Value as Json};
use replica::tree::{Rules, Tree};
use replica::world_model::{Audience, Kind};
use sim::activity::carry::Load;
use sim::checkpoint::{Blobs, Checkpoints, replay, restore};
use sim::controller::Controller;
use sim::slots::Slots;
use sim::walk::town::Town;
use worldd::engine::{Act, Engine, Verb};

const ENTRY: &str = include_str!("../../../../content/kinds/construction/rack_upright.json");
const BEAM: &str = include_str!("../../../../content/kinds/construction/rack_beam.json");
const BEAM_SHA: &str = "9318e23b2526064cc0c2ba3bca6f2e0fd1bc2f8dfa1796935ad2b8913664e7d2";
const ENTRY_SHA: &str = "be08bdc215118992ca598f569981741402b4633ae04a8aeb0da94bffd37cf900";
// Pinned on main with the entries as they are (#7126). Main 30a18b27 recorded these traces with the 29 Nov entries
// (rack_upright and rack_upright_12ft at b0e51597, timber_bent at 0bf31d8f): today's code, given those entries, still
// writes them byte for byte (e0eb061b, 73c8a3b7, 61da40e4, 8de68166). With today's entries only the entry hash at the
// trace's head differs (31 or 32 bytes from byte 4). This pins emitted command/recovery output, not ground
// projections or served-client behavior.
// #7128 moves every trace: a lift is prepared for the tick after its act and written then, with the walkers' maps, and
// a landing is written as its own part; times move by that tick and entries' sequences change. The physical checks
// above (tracks, release, final state) are unchanged and pass. Before it: 912de397 (rack_upright), 9d0addec (12ft),
// 61da40e4 (6m), c6825535 (timber_bent).
// #7755 moves the uprights' traces: their grips name both hands' offsets (`hand_offsets_mm`), so the entry hash and
// the hands each carrier is said to hold change. #7792 adds the load's origin to a lift or take from rest, and keeps
// to the take/put trace's assembly facts. The combined pins retain every physical/contact assertion. Without those
// origin/keeps writes, the traces match main's pins: 1f33da75 (rack_upright), 4e8244b4 (12ft), a603cccc (6m),
// 960a2957 (timber_bent), dabe0885 (take/put).
// #5583 adds the web to each recorded pair of posts and changes the two entry digests.
// The two lift traces grow by 96 bytes each, the take/put by 24. All other bytes match.
const MAIN_TRACE_SHA: &str = "bc9c7ea8f9a8506f4f41b3aa0ec7b90fefdee1d8f5924a40da53b4db4fe6a1fd";

struct Entry {
    label: &'static str,
    bytes: &'static str,
    sha: &'static str,
    expected_trace_sha: &'static str,
}
const UPRIGHT: Entry = Entry {
    label: "rack_upright",
    bytes: ENTRY,
    sha: ENTRY_SHA,
    expected_trace_sha: MAIN_TRACE_SHA,
};
// The 29 Nov main hashes remain below as provenance; no physical expectation changed.
const REMAINING: [Entry; 3] = [
    Entry {
        label: "rack_upright_12ft",
        bytes: include_str!("../../../../content/kinds/construction/rack_upright_12ft.json"),
        sha: "d27e85c2fcd21029252a01cd68cfcde7f82f2b6db04f869d4e69f971b30748ad",
        // Main trace with the 29 Nov entry: 73c8a3b764576afbacc6ccc294b1d0cb0fed1d461eab3be079b856a3b5e8a249
        // #7765 adds member_stand_mm. Only the entry digest changed (was 4141ae8c, trace 74221b4a).
        // #8141 adds member_raise_foot_mm (was 586208b1, trace 5bf3de84).
        // #6496 changes hold_crew and the card. Only the 32-byte entry digest differs from trace 6d488374.
        expected_trace_sha: "6d96a63d966c5b9a331cb154ae3c6a41f5fb5148a2844795dd2e1a3fa634c231",
    },
    Entry {
        label: "rack_upright_6m",
        bytes: include_str!("../../../../content/kinds/construction/rack_upright_6m.json"),
        sha: "4a6812ffb18e8117435ee8c7a8053f10a544f67b4f379b8b111fc8f86428d2dd",
        // Its entry is unchanged since 29 Nov: main's trace then, 61da40e475f9dfad67878ac572013a6f88a429a961c258c2c04c12812f983642.
        expected_trace_sha: "8601895fd3b05167bea313e52953ca48f18fee5b3c633d268dd264d73eb906b6",
    },
    Entry {
        label: "timber_bent",
        bytes: include_str!("../../../../content/kinds/carpentry/timber_bent.json"),
        sha: "fa03782760b4f84880228f3b42af30d873b8539a3fd03bcac1df5f0c06c9ba2c",
        // Main trace with the 29 Nov entry: 8de681667d1796c5865465a5b6379d19d723b487de2af3eb907e15e8d66eece4
        expected_trace_sha: "30f3df5169c76199a795c64121604893b44299f1e0e5d0bbe9ccb1d7a24e3801",
    },
];

fn roles(crew: u64) -> Vec<String> {
    assert!(crew >= 2);
    let mut roles = vec!["test:front".into(), "test:back".into()];
    roles.extend((2..crew).map(|n| format!("test:side-{}", n - 1)));
    roles
}

fn places(load: &Load) -> Vec<Vec3> {
    let [back, front] = load.places();
    let mut places = vec![Vec3::new(front, 0, 0), Vec3::new(back, 0, 0)];
    places.extend(
        load.side_places()
            .into_iter()
            .take(load.crew as usize - 2)
            .map(|[x, z]| Vec3::new(x, 0, z)),
    );
    assert_eq!(
        places.len(),
        load.crew as usize,
        "every required carrier has a real Load place"
    );
    places
}

fn id(n: u64) -> Id {
    Id::new(Scope([0x65; 16]), n).unwrap()
}
fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}
fn full(s: &str) -> Name {
    name(&format!("{s}@1220{}", "65".repeat(32)))
}
fn label(s: &str) -> Value {
    // Refusal details can contain spaces or Unicode; retain their exact UTF-8 bytes.
    Name::new(s)
        .map(Value::Text)
        .unwrap_or_else(|| Value::Bytes(s.as_bytes().to_vec()))
}

fn crew_kind(crew: u64, kind: &str) -> ActivityKind {
    let role = |r: &str| {
        Value::Map(BTreeMap::from([
            (1, label(r)),
            (2, label(&format!("{r}-place"))),
            (
                3,
                Value::Array(vec![Value::Map(BTreeMap::from([
                    (1, Value::Uint(1)),
                    (2, Value::Uint(2)),
                ]))]),
            ),
        ]))
    };
    ActivityKind::from_value(&Value::Map(BTreeMap::from([
        (1, Value::Text(full(kind))),
        (2, Value::Uint(1)),
        (
            3,
            Value::Array(roles(crew).iter().map(|r| role(r)).collect()),
        ),
        (4, Value::Uint(600_000_000)),
        (5, Value::Uint(400_000)),
    ])))
    .unwrap()
}

fn surface() -> sim::mover::Surface {
    let corners = vec![
        [-10000, 0, -10000],
        [10000, 0, -10000],
        [10000, 0, 10000],
        [-10000, 0, 10000],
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

fn controller(load: &Load, walking: bool) -> Controller {
    let surface = surface();
    let mut family = Family {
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
    if walking {
        family.resources.push(Resource {
            name: name("test:legs"),
            class: Class::Locomotion,
            slot: None,
        });
    }
    let mut c = Controller::new();
    for (who, place) in places(load).into_iter().enumerate() {
        let body = id(4 + who as u64);
        c.add(
            family.clone(),
            surface
                .place(
                    body,
                    Frame {
                        node: id(1),
                        slot: None,
                    },
                    place,
                    Quat::IDENTITY,
                )
                .unwrap(),
        )
        .unwrap();
    }
    c
}

struct World {
    tree: Tree,
    header: Header,
    rules: Rules,
    engine: Engine,
    controller: Controller,
    slots: Slots,
    town: Town,
    crew: Id,
    serial: u64,
    now: i64,
    entries: Arc<Json>,
    load: Load,
    trace: Vec<Value>,
    records: Vec<Vec<u8>>,
    assembly: bool,
    crew_name: &'static str,
    pending: Vec<Act>,
    submitted: BTreeMap<Id, Value>,
    replayed: Vec<(Id, Option<String>)>,
}
impl World {
    fn new(spec: &Entry) -> Self {
        Self::configured(spec, false)
    }
    fn configured(spec: &Entry, assembly: bool) -> Self {
        Self::setup(spec, assembly, false)
    }
    fn setup(spec: &Entry, assembly: bool, joined: bool) -> Self {
        let crew_name = if assembly {
            "mars:carry_activity"
        } else {
            "test:crew"
        };
        assert_eq!(
            to_hex(&sha256(spec.bytes.as_bytes())),
            spec.sha,
            "the exact unmodified library revision"
        );
        let entry = json::parse(spec.bytes).unwrap();
        let kind = entry.get("kind").and_then(Json::str).unwrap();
        assert!(entry.get("geometry").unwrap().get("held_mm").is_none());
        let load = Load::of(&entry).unwrap();
        assert_ne!(
            load.turn.rotate(Vec3::new(0, 1_000_000, 0)).unwrap().y,
            1_000_000,
            "this legacy lift changes tilt"
        );
        let mut entries = vec![("upright".into(), entry.clone())];
        if assembly {
            assert_eq!(spec.label, UPRIGHT.label, "the first minimal assembly case");
            assert_eq!(to_hex(&sha256(BEAM.as_bytes())), BEAM_SHA);
            entries.push(("beam".into(), json::parse(BEAM).unwrap()));
            entries.push(("site".into(), json::parse(r#"{
                "format":"souls-entry/1", "kind":"test:site", "owner":"thing",
                "slots": {
                    "upright":{"n":1,"admits":"thing","kinds":["mars:rack_upright"],"most":1,"at_mm":[0,0,0]},
                    "beam":{"n":2,"admits":"thing","kinds":["mars:rack_beam"],"most":1,"at_mm":[0,0,0]}
                }
            }"#).unwrap()));
        }
        if joined {
            entries.push((
                "mars:carry".into(),
                json::parse(r#"{"state":{"member_steps":{"default":"assembly"}}}"#).unwrap(),
            ));
        }
        let entries = Arc::new(Json::Obj(entries));
        let mut header_kinds = vec!["eden:ground", crew_name, kind, "test:walker"];
        if assembly {
            header_kinds.push("test:site");
        }
        let header = Header::read(
            &encode(&Value::Map(BTreeMap::from([
                (
                    1,
                    Value::Bytes(Hash::of(Purpose::Fixture, b"legacy-tilt-5521/1").to_bytes()),
                ),
                (2, Value::Bytes(schema_hash().to_bytes())),
                (3, Value::Bytes(id(1).scope().0.to_vec())),
                (4, id(1).to_value()),
                (5, Value::Uint(0)),
                (
                    6,
                    Value::Array(
                        header_kinds
                            .into_iter()
                            .map(|s| Value::Text(full(s)))
                            .collect(),
                    ),
                ),
                (7, Value::Array(vec![])),
            ])))
            .unwrap(),
        )
        .unwrap();
        let mut rules = Rules {
            souls: (0..load.crew).map(|who| id(10 + who)).collect(),
            kinds: BTreeMap::from([
                (
                    full("eden:ground").as_str().into(),
                    Kind {
                        owner: "place".into(),
                        children: [crew_name.into(), "thing".into(), "body".into()].into(),
                        ..Kind::default()
                    },
                ),
                (
                    full(crew_name).as_str().into(),
                    Kind {
                        owner: "activity".into(),
                        slots: BTreeMap::from([(1, ["thing".into()].into())]),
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
                    full(kind).as_str().into(),
                    Kind {
                        owner: "thing".into(),
                        ..Kind::default()
                    },
                ),
            ]),
            ..Rules::default()
        };
        if assembly {
            rules
                .kinds
                .get_mut(full(kind).as_str())
                .unwrap()
                .children
                .insert(crew_name.into());
            rules.kinds.insert(
                full("test:site").as_str().into(),
                Kind {
                    owner: "thing".into(),
                    slots: BTreeMap::from([
                        (1, ["thing".into()].into()),
                        (2, ["thing".into()].into()),
                    ]),
                    ..Kind::default()
                },
            );
            if joined {
                let site = rules.kinds.get_mut(full("test:site").as_str()).unwrap();
                site.children.insert(crew_name.into());
                site.slots.get_mut(&1).unwrap().insert(kind.into());
            }
            let structure = sim::structure::Structure::from_entries(&entries);
            assert!(
                structure.is_bay("test:site")
                    && structure.is_part(kind)
                    && structure.is_crew(crew_name)
            );
        }
        let mut tree = Tree::start(id(1), full("eden:ground"));
        let mut nodes = vec![(id(3), kind, Vec3::ZERO)];
        nodes.extend(
            places(&load)
                .into_iter()
                .enumerate()
                .map(|(who, place)| (id(4 + who as u64), "test:walker", place)),
        );
        let lying = load.resting(Vec3::ZERO, Quat::IDENTITY).unwrap();
        if assembly {
            nodes.push((id(20), "test:site", Vec3::ZERO));
            nodes.push((
                id(21),
                "test:site",
                Vec3::new(lying.0.x + 250_000, lying.0.y, lying.0.z),
            ));
        }
        let seed = Part::of_effects(
            header.hash().to_bytes(),
            vec![Effect {
                envelope: Envelope {
                    sequence: 0,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node: id(1),
                },
                body: Body::Changes(
                    nodes
                        .into_iter()
                        .map(|(node, kind, position)| ChangeRec {
                            change: Change::Create {
                                node,
                                kind: full(kind),
                                pose: Pose {
                                    frame: Frame {
                                        node: id(1),
                                        slot: None,
                                    },
                                    position: if assembly && node == id(3) {
                                        lying.0
                                    } else {
                                        position
                                    },
                                    orientation: if assembly && (node == id(3) || node == id(21)) {
                                        lying.1
                                    } else {
                                        Quat::IDENTITY
                                    },
                                    support: Support::Surface {
                                        surface: id(1),
                                        height: 0,
                                    },
                                },
                                audience: Audience::Everyone,
                                fields: if node == id(3) {
                                    BTreeMap::from([(
                                        12,
                                        replica::kinds::defined::solids_of(&entry).unwrap(),
                                    )])
                                } else if node == id(20) || node == id(21) {
                                    BTreeMap::from([(
                                        13,
                                        Value::Array(vec![
                                            Value::Array(vec![
                                                Value::Uint(1),
                                                Value::Uint(0),
                                                Value::Uint(0),
                                                Value::Uint(0),
                                            ]),
                                            Value::Array(vec![
                                                Value::Uint(2),
                                                Value::Uint(0),
                                                Value::Uint(0),
                                                Value::Uint(0),
                                            ]),
                                        ]),
                                    )])
                                } else {
                                    BTreeMap::new()
                                },
                            },
                            rest: Rest::new(),
                        })
                        .collect(),
                ),
                events: None,
                rest: Rest::new(),
            }],
        )
        .unwrap();
        tree.commit(&header, &seed, &rules).unwrap();
        let town = Town::new(
            tree.frozen(),
            id(1),
            sim::links::Doors::new(header.clone(), rules.clone(), tree.next()),
        )
        .unwrap();
        let mut engine = Engine::new(
            header.clone(),
            rules.clone(),
            vec![crew_kind(load.crew, crew_name)],
            Scope([0x66; 16]),
        )
        .with_loads(&entries);
        if assembly {
            engine = engine.with_structure(&entries);
        }
        let mut w = Self {
            tree,
            header,
            rules,
            engine,
            controller: controller(&load, joined),
            slots: Slots::new(),
            town,
            crew: id(99),
            serial: 100,
            now: 0,
            entries,
            load,
            trace: vec![label("seed"), seed.to_value()],
            records: vec![],
            assembly,
            crew_name,
            pending: vec![],
            submitted: BTreeMap::new(),
            replayed: vec![],
        };
        w.act(
            0,
            Verb::Propose,
            if joined { id(20) } else { id(1) },
            BTreeMap::from([(1, Value::Text(full(crew_name)))]),
            "propose",
        )
        .unwrap();
        w.crew = w
            .tree
            .to_state()
            .nodes
            .iter()
            .find(|(_, n)| n.kind == full(crew_name))
            .map(|(id, _)| *id)
            .unwrap();
        for (who, role) in roles(w.load.crew).iter().enumerate() {
            w.act(
                who as u64,
                Verb::Join,
                w.crew,
                BTreeMap::from([(1, label(role)), (2, Value::Uint(1))]),
                "join",
            )
            .unwrap();
        }
        if joined {
            return w;
        }
        w.act(0, Verb::Start, w.crew, BTreeMap::new(), "start")
            .unwrap();
        w
    }
    fn flush(&mut self) {
        self.drain();
        for _ in 0..20 {
            let (ready, refused) = self.engine.assembled();
            assert!(refused.is_empty(), "assembly commit refused: {refused:?}");
            if ready.is_empty() {
                return;
            }
            for r in ready {
                self.engine.ready_current(&r).unwrap();
                // Assembly keeps its existing support check; an ordinary lift and landing are written with the
                // walkers' maps as an assembly's commits are (#7128).
                if self.assembly {
                    sim::structure::Structure::from_entries(&self.entries)
                        .check(&self.tree, &r.effects)
                        .unwrap();
                } else {
                    assert!(
                        matches!(
                            r.step,
                            worldd::assembly::Step::GenericLift
                                | worldd::assembly::Step::GenericLanding
                        ),
                        "{:?}",
                        r.step
                    );
                }
                let part =
                    Part::of_effects(self.header.hash().to_bytes(), r.effects.clone()).unwrap();
                self.tree.commit(&self.header, &part, &self.rules).unwrap();
                self.trace.push(part.to_value());
                self.records.push(encode(&part.to_value()).unwrap());
                self.engine.part_written(&r, true, self.now, &self.tree);
                self.drain();
            }
        }
        panic!("assembly callback did not quiesce");
    }
    fn drain(&mut self) {
        let out = self.engine.out();
        if !out.is_empty() {
            let part = Part::of_effects(self.header.hash().to_bytes(), out).unwrap();
            self.tree.commit(&self.header, &part, &self.rules).unwrap();
            self.trace.push(part.to_value());
            self.records.push(encode(&part.to_value()).unwrap());
        }
        let answered = self.engine.answered();
        if !answered.is_empty() {
            self.trace.push(Value::Array(vec![
                label("answered"),
                Value::Array(answered.into_iter().map(|id| id.to_value()).collect()),
            ]));
        }
        let reruns = self.engine.reruns();
        if self.assembly {
            self.pending.extend(reruns);
        } else {
            assert!(
                reruns.is_empty(),
                "this fixture has no deferred command to replay"
            );
        }
    }
    fn act(
        &mut self,
        who: u64,
        verb: Verb,
        target: Id,
        params: BTreeMap<u64, Value>,
        what: &str,
    ) -> Result<(), replica::effects::Refusal> {
        self.serial += 1;
        let at = self.serial as i64 * 1000;
        assert!(at > self.now, "command time must advance");
        self.now = at;
        let act = Act {
            id: id(self.serial),
            soul: id(10 + who),
            body: id(4 + who),
            verb,
            target: Some(target),
            params,
        };
        self.submitted.insert(act.id, act_value(&act));
        let got = self.engine.act(
            &self.tree,
            &mut self.controller,
            &mut self.slots,
            &self.town,
            &act,
            at,
        );
        self.trace.push(Value::Array(vec![
            label(what),
            match &got {
                Ok(()) => label("ok"),
                Err(r) => Value::Array(vec![label(r.name), label(&r.detail)]),
            },
        ]));
        self.flush();
        got
    }
    fn tick(&mut self, at: i64) {
        assert!(at > self.now, "tick time must advance");
        let elapsed = at - self.now;
        self.now = at;
        if self.assembly {
            let stepped = self
                .controller
                .step(&BTreeMap::from([(id(1), surface())]), elapsed, at);
            assert!(
                stepped.refused.is_empty(),
                "controller step refused: {:?}",
                stepped.refused
            );
        }
        self.serial = at as u64 / 1000;
        for act in std::mem::take(&mut self.pending) {
            let value = act_value(&act);
            assert_eq!(
                self.submitted.get(&act.id),
                Some(&value),
                "deferred act retains identity, authority, verb and parameters"
            );
            self.trace.push(Value::Array(vec![label("rerun"), value]));
            let got = self.engine.act(
                &self.tree,
                &mut self.controller,
                &mut self.slots,
                &self.town,
                &act,
                at,
            );
            self.trace.push(Value::Array(vec![
                label("rerun-result"),
                match &got {
                    Ok(()) => label("ok"),
                    Err(r) => Value::Array(vec![label(r.name), label(&r.detail)]),
                },
            ]));
            self.replayed
                .push((act.id, got.err().map(|r| r.name.to_owned())));
            self.flush();
        }
        self.engine.tick(
            &self.tree,
            &mut self.controller,
            &mut self.slots,
            &self.town,
            at,
        );
        self.flush();
    }
    fn checkpoint(&mut self, dir: &Path) {
        let mut cps = Checkpoints::open(dir, 1, Blobs::default()).unwrap();
        let version = Version {
            lineage: id(1).scope(),
            zone: id(1),
            epoch: 1,
            sequence: self.tree.next(),
        };
        cps.take(
            &mut self.tree,
            version,
            self.records.len() as u64,
            b"fixed-test-seed",
        )
        .unwrap();
        cps.wait().unwrap();
    }
    fn restart(&mut self, dir: &Path, log_from: Option<usize>) {
        let original = self.tree.to_state();
        let restored = restore(dir).unwrap().unwrap();
        assert!(restored.rejected.is_empty());
        self.tree = restored.tree;
        if let Some(from) = log_from {
            // Reopen the real disk log, validating its record framing/hash chain before replay.
            let log_path = dir.join("world.log");
            let (mut log, initial) =
                sim::log::Log::open(sim::log::FileStore::open(&log_path).unwrap(), 1).unwrap();
            assert!(initial.records.is_empty());
            let mut last = 0;
            for bytes in &self.records {
                last = log.append(bytes.clone()).unwrap();
            }
            log.wait_durable(last + 1).unwrap();
            drop(log.close());
            let (log, recovered) =
                sim::log::Log::open(sim::log::FileStore::open(&log_path).unwrap(), 1).unwrap();
            assert_eq!(
                recovered.records, self.records,
                "durable log records survive reopening byte for byte"
            );
            let count = replay(
                &mut self.tree,
                &self.header,
                &recovered.records,
                from as u64,
            )
            .unwrap();
            drop(log.close());
            assert!(
                count > 0,
                "the lift and samples must actually replay from the log"
            );
        }
        assert_eq!(
            self.tree.to_state(),
            original,
            "recovery preserves the entire stored world"
        );
        self.controller = controller(&self.load, false);
        self.slots = Slots::new();
        // A fixed fresh allocation scope after restart; identical on both builds, with no ID normalization.
        let mut engine = Engine::new(
            self.header.clone(),
            self.rules.clone(),
            vec![crew_kind(self.load.crew, self.crew_name)],
            Scope([0x67; 16]),
        )
        .with_loads(&self.entries);
        if self.assembly {
            engine = engine.with_structure(&self.entries);
        }
        self.engine = engine;
        self.engine
            .restore(&self.tree, &mut self.controller, &mut self.slots)
            .unwrap();
        self.flush();
    }
    fn finish(&mut self) {
        // Keep the accepted upright's schedule, advancing the window for longer tracks.
        let start = (self.now / 1_000_000 + 1) * 1_000_000;
        for at in (start..=start + 4_000_000).step_by(50_000) {
            self.tick(at);
        }
        let n = self.tree.node(self.tree.handle(id(3)).unwrap()).unwrap();
        assert_eq!(
            (n.parent(), n.slot()),
            (Some(id(1)), None),
            "released to ordinary ground"
        );
        assert!(
            matches!(n.place().unwrap().support, Support::Surface { surface, .. } if surface == id(1))
        );
        assert!(!n.fields().contains_key(&152));
        assert!(
            !self
                .tree
                .to_state()
                .nodes
                .values()
                .any(|n| n.fields.contains_key(&153))
        );
        self.trace.push(label("final-state"));
        self.trace.push(self.tree.to_state().to_value());
    }
}

#[test]
fn one_legacy_upright_matches_main_through_commands_and_recovery() {
    compare(&UPRIGHT);
}

#[test]
fn remaining_legacy_tilt_loads_match_main_through_commands_and_recovery() {
    for spec in &REMAINING {
        compare(spec);
    }
}

#[test]
fn legacy_upright_take_put_keeps_the_approved_projected_ground_advice() {
    let mut w = World::configured(&UPRIGHT, true);
    let before = w.tree.to_state();
    let refusal = w
        .act(
            0,
            Verb::Put,
            w.crew,
            BTreeMap::from([(1, id(20).to_value()), (2, Value::Uint(1))]),
            "put-before-take",
        )
        .unwrap_err();
    assert_eq!(refusal.name, "part.not-held");
    assert_eq!(w.tree.to_state(), before);
    w.act(
        0,
        Verb::Take,
        w.crew,
        BTreeMap::from([(1, id(3).to_value())]),
        "take",
    )
    .unwrap();
    w.act(
        0,
        Verb::Put,
        w.crew,
        BTreeMap::from([(1, id(20).to_value()), (2, Value::Uint(1))]),
        "put-during-take",
    )
    .unwrap();
    for at in (200_000..=2_000_000).step_by(50_000) {
        w.tick(at);
    }
    assert_eq!(w.replayed.len(), 1);
    assert_eq!(w.replayed[0].1.as_deref(), Some("part.grip-out-of-reach"));
    // The approved field12 projection makes the lying upright 0..76 mm high, rather than the old
    // planar 38..2476 mm band. Existing admission advice can therefore find this nearby ground place. #7755: the
    // upright authors its pair of hands, so the refusal names the farther one (100 mm beyond the grip's middle).
    let expected_refusal = Value::Array(vec![
        label("rerun-result"),
        Value::Array(vec![
            label("part.grip-out-of-reach"),
            label(
                "65:4 would stand 1659 mm from its grip, 2307 mm below it; at most 700 mm and 2060 mm; admitted with the crew's node at x=-50 z=-50 mm",
            ),
        ]),
    ]);
    assert_eq!(
        w.trace
            .iter()
            .filter(|v| matches!(v, Value::Array(a) if a.first() == Some(&label("rerun-result"))))
            .collect::<Vec<_>>(),
        vec![&expected_refusal],
    );
    w.act(
        0,
        Verb::Put,
        w.crew,
        BTreeMap::from([(1, id(21).to_value()), (2, Value::Uint(1))]),
        "put-to-lying-place",
    )
    .unwrap();
    for at in (2_050_000..=10_000_000).step_by(50_000) {
        w.tick(at);
    }
    let n = w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap();
    assert_eq!((n.parent(), n.slot()), (Some(id(21)), Some(1)));
    assert!(w.pending.is_empty());
    assert_eq!(n.place().unwrap().support, Support::Slot);
    assert_eq!(
        w.tree
            .node(w.tree.handle(w.crew).unwrap())
            .unwrap()
            .parent(),
        Some(id(3)),
        "the real crew remains supporting the seated load"
    );
    let phases: Vec<_> = w
        .records
        .iter()
        .flat_map(|b| Part::read(b).unwrap().effects)
        .flat_map(|e| e.events.unwrap_or_default())
        .filter(|e| e.name.as_str() == "souls:carry-track")
        .filter_map(|e| e.fields.get(&3).cloned())
        .collect();
    assert!(
        phases.contains(&label("souls:fit")) && phases.contains(&label("souls:fitted")),
        "a real completed set-in track: {phases:?}"
    );
    w.trace.push(w.tree.to_state().to_value());
    let bytes = encode(&Value::Array(w.trace)).unwrap();
    check_trace(
        &Entry {
            label: "rack_upright_take_put",
            bytes: ENTRY,
            sha: ENTRY_SHA,
            // Main before the approved projection: 651a910b7aba304f2a1e8e4986d18197fc473ffff7cfc3fa0f35b92cfc7550c1.
            // #7755 names the farther hand (1659 mm); the advised place is unchanged. #7792 adds origin and keeps.
            // No output is normalized; the physical and advice assertions above are unchanged.
            expected_trace_sha: "60ea300c6659569f7ece4efb9dd4f60268e9b2cf6e5f9808f0d7a665f4253b27",
        },
        bytes,
    );
}

fn working_crew() -> (World, Id) {
    let mut w = World::setup(&UPRIGHT, true, true);
    let mut b = worldd::bodies::Bodies::new(w.town.copy().unwrap(), 50_000).unwrap();
    std::mem::swap(&mut b.runner.controller, &mut w.controller);
    let mut walks = vec![];
    w.engine.member_builds(
        &w.tree,
        &[],
        &mut b,
        w.now,
        &mut walks,
        &mut BTreeMap::new(),
        |_, _| false,
        &Default::default(),
    );
    std::mem::swap(&mut b.runner.controller, &mut w.controller);
    w.flush();
    assert!(walks.is_empty(), "{walks:?}");
    let parent = w.crew;
    let state = w.tree.to_state();
    let field = worldd::engine::steps::F_MEMBER_ACTIVITY;
    w.crew = *state
        .nodes
        .iter()
        .find(|(_, n)| n.fields.get(&field) == Some(&parent.to_value()))
        .unwrap()
        .0;
    (w, parent)
}

fn track(point: Vec3, hold: bool) -> sim::controller::Track {
    sim::controller::Track {
        link: None,
        line: vec![point],
        to: id(1),
        arrive: None,
        speed: 2_000_000,
        hold,
    }
}

#[test]
fn working_crew_releases_an_idle_member_even_if_a_partner_has_an_unrelated_track() {
    let (mut w, parent) = working_crew();
    w.controller
        .carry_on(id(5), track(Vec3::ZERO, true))
        .unwrap();
    w.act(0, Verb::Leave, parent, BTreeMap::new(), "leave")
        .unwrap();
    assert!(w.controller.carried(id(5)));
    assert!(!w.engine.waits(id(w.serial)));
    for a in [w.crew, parent] {
        let n = w.tree.node(w.tree.handle(a).unwrap()).unwrap();
        let m = replica::activity::Node::from_fields(n.fields()).unwrap();
        assert_eq!(m.members.len(), 1);
        assert_eq!(m.members[0].body, id(5));
    }
}

fn act_value(act: &Act) -> Value {
    Value::Array(vec![
        act.id.to_value(),
        act.soul.to_value(),
        act.body.to_value(),
        label(&format!("{:?}", act.verb)),
        act.target
            .map(|v| v.to_value())
            .unwrap_or(Value::Array(vec![])),
        Value::Map(act.params.clone()),
    ])
}

fn artifact(base: std::ffi::OsString, spec: &Entry) -> std::path::PathBuf {
    if spec.label == UPRIGHT.label {
        base.into()
    } else {
        let mut path = base;
        path.push(format!(".{}", spec.label));
        path.into()
    }
}

fn compare(spec: &Entry) {
    let scratch = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../.local")
        .join(format!(
            "legacy-tilt-5521-{}-{}",
            std::process::id(),
            spec.label
        ));
    // The repository's `.local` may not exist yet (a fresh CI checkout); the run's own folder must be new.
    std::fs::create_dir_all(scratch.parent().unwrap()).unwrap();
    std::fs::create_dir(&scratch).unwrap();
    let mut traces = vec![Value::Bytes(sha256(spec.bytes.as_bytes()).to_vec())];
    for case in ["set-down", "leave", "checkpoint-restart", "log-restart"] {
        let mut w = World::new(spec);
        let dir = scratch.join(case);
        let from = w.records.len();
        if case == "log-restart" {
            w.checkpoint(&dir);
        }
        w.act(
            0,
            Verb::Lift,
            w.crew,
            BTreeMap::from([(1, id(3).to_value())]),
            "lift",
        )
        .unwrap();
        let (t0, t1) = w
            .records
            .iter()
            .flat_map(|bytes| Part::read(bytes).unwrap().effects)
            .flat_map(|effect| effect.events.unwrap_or_default())
            .find_map(|event| {
                if event.name.as_str() != "souls:carry-track"
                    || event.fields.get(&3) != Some(&label("souls:lift"))
                {
                    return None;
                }
                match (event.fields.get(&4), event.fields.get(&5)) {
                    (Some(Value::Uint(t0)), Some(Value::Uint(t1))) => {
                        Some((*t0 as i64, *t1 as i64))
                    }
                    _ => None,
                }
            })
            .expect("the admitted lift publishes its real track interval");
        assert!(t1 > t0 + 4_000, "a real lift interval");
        if case == "set-down" {
            println!(
                "{} crew={} lift={t0}..{t1} places={:?}",
                spec.label,
                w.load.crew,
                places(&w.load)
            );
        }
        // #7128: the lift is prepared for the tick after its act, when the world writes it with the walkers' maps.
        if spec.label == UPRIGHT.label {
            assert_eq!((t0, t1), (155_000, 755_000));
        }
        for at in [t0 + (t1 - t0) / 4, t0 + (t1 - t0) / 2] {
            w.tick(at);
        }
        assert_eq!(
            w.tree.node(w.tree.handle(id(3)).unwrap()).unwrap().parent(),
            Some(w.crew)
        );
        // Carry slots deliberately have no fixed ground point. Compose the recorded crew and rider turns,
        // exactly as the existing served hoist fixture does, without asking the ground projection reader.
        let crew_turn = w
            .tree
            .node(w.tree.handle(w.crew).unwrap())
            .unwrap()
            .place()
            .unwrap()
            .orientation;
        let held_turn = w
            .tree
            .node(w.tree.handle(id(3)).unwrap())
            .unwrap()
            .place()
            .unwrap()
            .orientation;
        let turn = crew_turn.then(held_turn).unwrap();
        assert_ne!(
            turn.rotate(Vec3::new(0, 1_000_000, 0)).unwrap().y,
            1_000_000,
            "{case}: observed a real tilt change before interruption"
        );
        let before_refusal = w.tree.to_state();
        let refused = w
            .act(
                0,
                Verb::Lift,
                w.crew,
                BTreeMap::from([(1, id(99).to_value())]),
                "lift-another-load",
            )
            .expect_err("a crew already carrying cannot lift another load");
        assert_eq!(refused.name, "carry-lifted");
        assert_eq!(
            w.tree.to_state(),
            before_refusal,
            "refused second lift changes no stored fact"
        );
        match case {
            "set-down" => {
                for at in (t0 + (t1 - t0) / 2 + 50_000..=t1 + 200_000).step_by(50_000) {
                    w.tick(at);
                }
                w.act(0, Verb::SetDown, w.crew, BTreeMap::new(), "set-down")
                    .unwrap();
            }
            "leave" => {
                w.act(1, Verb::Leave, w.crew, BTreeMap::new(), "leave")
                    .unwrap();
            }
            "checkpoint-restart" => {
                w.checkpoint(&dir);
                w.restart(&dir, None);
            }
            "log-restart" => {
                w.restart(&dir, Some(from));
            }
            _ => unreachable!(),
        }
        w.finish();
        let events: Vec<_> = w
            .records
            .iter()
            .flat_map(|bytes| Part::read(bytes).unwrap().effects)
            .flat_map(|effect| effect.events.unwrap_or_default())
            .filter(|event| {
                event.name.as_str() == "souls:carry-track"
                    && event.fields.get(&1) == Some(&w.crew.to_value())
            })
            .collect();
        let phase = |name: &str| {
            events
                .iter()
                .any(|event| event.fields.get(&3) == Some(&label(name)))
        };
        assert!(
            phase("souls:lift") && phase("souls:released"),
            "{case}: a real lift and completed release"
        );
        assert_eq!(
            phase("souls:lifted"),
            case == "set-down",
            "interrupted tracks never finish lifting"
        );
        if case != "set-down" {
            let why = if case == "leave" {
                "souls:partner-left"
            } else {
                "souls:world-restarted"
            };
            assert!(
                events.iter().any(
                    |event| event.fields.get(&3) == Some(&label("souls:set-down"))
                        && event.fields.get(&6) == Some(&label(why))
                ),
                "{case}: actual named release cause"
            );
        }
        traces.push(Value::Array(vec![label(case), Value::Array(w.trace)]));
    }
    check_trace(spec, encode(&Value::Array(traces)).unwrap());
    std::fs::remove_dir_all(scratch).unwrap();
}

fn check_trace(spec: &Entry, bytes: Vec<u8>) {
    if let Some(path) = std::env::var_os("LEGACY_TRACE_OUT") {
        use std::io::Write;
        let mut out = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(artifact(path, spec))
            .unwrap();
        out.write_all(&bytes).unwrap();
    }
    let digest = to_hex(&sha256(&bytes));
    if let Some(expected) = std::env::var_os("LEGACY_EXPECTED_TRACE") {
        let expected = std::fs::read(artifact(expected, spec)).unwrap();
        assert!(
            bytes == expected,
            "canonical trace differs: candidate {digest}, baseline {}; first different byte {:?}",
            to_hex(&sha256(&expected)),
            bytes.iter().zip(&expected).position(|(a, b)| a != b)
        );
    }
    assert_eq!(
        digest, spec.expected_trace_sha,
        "canonical command/recovery trace matches its documented expected bytes"
    );
    println!(
        "legacy-tilt-5521 {} trace={} bytes={} entry={}",
        spec.label,
        to_hex(&sha256(&bytes)),
        bytes.len(),
        spec.sha
    );
}
#[test]
fn working_crew_admits_only_the_joined_walk_at_the_supported_approach() {
    approach(Verb::Goal);
    approach(Verb::Leave);
}

fn approach(verb: Verb) {
    use replica::intents::{Intent, Target};
    use skills::close::FollowArrival::{Exact, Ordinary};
    let (mut w, parent) = working_crew();
    let part = BTreeMap::from([(1, id(3).to_value())]);
    w.act(0, Verb::Take, w.crew, part, "take").unwrap();
    for at in (200_000..=2_000_000).step_by(50_000) {
        w.tick(at);
    }
    let destination = |site| BTreeMap::from([(1, id(site).to_value()), (2, Value::Uint(1))]);
    let answer = w
        .act(0, Verb::Put, w.crew, destination(20), "put")
        .unwrap_err();
    assert!(answer.detail.contains("x=-50 z=-50 mm"), "{answer:?}");
    let first = id(4);
    let crew = w.tree.node(w.tree.handle(w.crew).unwrap()).unwrap();
    let pos = crew.place().unwrap().position;
    let front = w.controller.body(first).unwrap().pose.position;
    let goal = Vec3::new(front.x - 50_000 - pos.x, 0, front.z - 50_000 - pos.z);
    let join = id(102); // The first join in the fixture, immediately after the proposal.
    w.engine.walked(
        &w.tree,
        &mut w.controller,
        first,
        join,
        w.now,
        true,
        Some((id(1), goal)),
        None,
    );
    let k = w.engine.carry_follows()[0];
    let exact = |w: &mut World, k| {
        w.engine
            .member_follow_arrival(&w.tree, &w.controller, &mut w.town, &k, w.now)
    };
    assert!(!exact(&mut w, k));
    w.controller.carry_on(first, track(goal, false)).unwrap();
    for i in 1..=5 {
        w.controller.step(
            &BTreeMap::from([(id(1), surface())]),
            50_000,
            w.now + i * 50_000,
        );
    }
    assert_eq!(w.controller.body(first).unwrap().pose.position, goal);
    assert!(exact(&mut w, k));
    let mut other = k;
    other.led.walk = id(334);
    assert!(!exact(&mut w, other));
    let mut b = worldd::bodies::Bodies::new(w.town.copy().unwrap(), 50_000).unwrap();
    std::mem::swap(&mut b.runner.controller, &mut w.controller);
    let mut i = Intent {
        actor: Actor::Soul(k.soul),
        verb: name("souls:follow"),
        target: Some(Target::Node(first)),
        parameters: BTreeMap::from([(
            4,
            Value::Array(vec![Value::Nint(1_399_999), Value::Uint(0)]),
        )]),
        sequence: 0,
        basis: Value::Uint(0),
        expiry: 12_000_000,
        resources: vec![],
        fallbacks: vec![],
        replaces: None,
        body: None,
        reflex: false,
    };
    worldd::orders::accept(&mut b, &i, k.walker, id(900), w.now).unwrap();
    i.replaces = Some(0);
    worldd::orders::accept_with_arrival(&mut b, &i, k.walker, id(901), w.now, true).unwrap();
    assert_eq!(b.orders.follow_arrival(k.walker), Exact { tick: 50_000 });
    std::mem::swap(&mut b.runner.controller, &mut w.controller);
    // A stranger stands in the cut. The parent leave is held in this tick's
    // outbox. No committed row or change of grip can explain the downgrade.
    let frame = w.controller.body(first).unwrap().pose.frame;
    let intruder = surface()
        .place(id(80), frame, Vec3::ZERO, Quat::IDENTITY)
        .unwrap();
    let family = Family {
        name: full("test:walker"),
        resources: vec![],
    };
    w.controller.add(family, intruder).unwrap();
    let (target, params) = if verb == Verb::Goal {
        (w.crew, destination(21))
    } else {
        (parent, BTreeMap::new())
    };
    let change = Act {
        id: id(999),
        soul: id(10),
        body: first,
        verb,
        target: Some(target),
        params,
    };
    assert!(exact(&mut w, k));
    let c = &mut w.controller;
    w.engine
        .act(&w.tree, c, &mut w.slots, &w.town, &change, w.now)
        .unwrap();
    assert_eq!(w.engine.waits(change.id), verb == Verb::Leave);
    assert_eq!(w.engine.carry_follows(), [k]);
    assert!(!exact(&mut w, k));
    // Both a changed goal and an outstanding parent departure stop exact
    // approach. Neither changes who owns the existing follower's input.
    assert_eq!(
        w.engine.follower_join(&w.tree, k.walker, k.soul),
        Some((w.crew, id(103)))
    );
    assert_eq!(w.engine.follower_join(&w.tree, k.walker, change.soul), None);
    std::mem::swap(&mut b.runner.controller, &mut w.controller);
    worldd::orders::accept(&mut b, &i, k.walker, id(902), w.now).unwrap();
    assert_eq!(b.orders.follow_arrival(k.walker), Ordinary);
}

#[test]
fn working_crew_stops_only_the_joined_walk_and_names_the_obstruction() {
    let (mut w, parent) = working_crew();
    w.act(
        0,
        Verb::Take,
        w.crew,
        BTreeMap::from([(1, id(3).to_value())]),
        "take",
    )
    .unwrap();
    for at in (200_000..=2_000_000).step_by(50_000) {
        w.tick(at);
    }
    let mut b = worldd::bodies::Bodies::new(w.town.copy().unwrap(), 50_000).unwrap();
    std::mem::swap(&mut b.runner.controller, &mut w.controller);
    let (crew, front, join) = (w.crew, id(4), id(102));
    let key = (crew, front);
    let goal = Vec3::new(3_000_000, 0, 0);
    let walk = [(crew, front, id(10), id(1), goal, Quat::IDENTITY)];
    let start = |b: &mut worldd::bodies::Bodies, intent| {
        assert_eq!(
            b.take_places_by(&walk, &BTreeMap::from([(key, intent)])).1,
            [key]
        );
        assert_eq!(b.moving(front), Some(intent));
    };
    start(&mut b, join);
    w.engine.walked(
        &w.tree,
        &mut b.runner.controller,
        front,
        join,
        w.now,
        true,
        Some((id(1), goal)),
        Some([0, 1_000_000]),
    );
    let walking = b.place_walks();
    let (mut todo, mut joins) = (vec![], BTreeMap::new());
    w.engine.member_builds(
        &w.tree,
        &[],
        &mut b,
        w.now,
        &mut todo,
        &mut joins,
        |_, _| false,
        &walking,
    );
    let face = sim::activity::carry::yaw_toward([0, 1_000_000]).unwrap();
    assert_eq!(todo, [(crew, front, id(10), id(1), goal, face)]);
    b.runner.overflow.insert(front);
    assert_eq!(b.take_places_by(&todo, &joins).1, [key], "retry");
    b.runner.overflow.remove(&front);
    let why = replica::effects::Refusal {
        name: worldd::answers::CREW_HELD_UP,
        detail: "blocked at the post".into(),
    };
    for (other, walk) in [(parent, join), (crew, id(333))] {
        w.engine
            .stop_member_walk(&w.tree, &mut b, other, walk, why.clone(), w.now);
        assert_eq!(b.moving(front), Some(join));
        assert_eq!(w.engine.carry_follows().len(), 1);
        assert!(w.engine.out().is_empty());
    }
    w.engine
        .stop_member_walk(&w.tree, &mut b, crew, join, why.clone(), w.now);
    assert_eq!(b.moving(front), None);
    assert!(b.place_walks().is_empty());
    assert!(w.engine.carry_follows().is_empty());
    let effects = w.engine.out();
    let waits: Vec<_> = effects
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .filter(|v| v.name.as_str() == "souls:member-waiting")
        .collect();
    assert_eq!(waits.len(), 1);
    assert_eq!(waits[0].fields[&1], crew.to_value());
    assert_eq!(
        waits[0].fields[&2],
        Value::Bytes(why.name.as_bytes().to_vec())
    );
    assert_eq!(
        waits[0].fields[&3],
        Value::Bytes(why.detail.as_bytes().to_vec())
    );
    start(&mut b, id(334));
    w.engine
        .stop_member_walk(&w.tree, &mut b, crew, join, why, w.now);
    assert_eq!(b.moving(front), Some(id(334)));
    assert!(w.engine.out().is_empty());
}
