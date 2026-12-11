//! #7761: a two-grip crate lift prepares, aborts, and retries without losing canonical support.
use replica::activity::ActivityKind;
use replica::apply::Replica;
use replica::bodies::{Class, Family, Resource};
use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest};
use replica::encode::{Name, Value};
use replica::ids::{Id, Scope};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json::{Value as Json, parse};
use replica::tree::Rules as TreeRules;
use replica::world_model::{Audience, Kind};
use sim::links::Doors;
use sim::walk::town::Town;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use worldd::bodies::Bodies;
use worldd::engine::{Act, Engine, Verb};

const PLACE: &str = "souls:place";
const WALKER: &str = "test:walker";
const CRATE: &str = "test:load";
const CARRY: &str = "test:carry";
const OPEN_GROUND: &str = "eden:ground";
fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}

fn full(plain: &str, n: u8) -> String {
    format!("{plain}@1220{}{n:02x}", "00".repeat(31))
}

fn fullname(plain: &str) -> String {
    kinds().into_iter().find(|(p, _)| *p == plain).unwrap().1
}

fn humanoid() -> Family {
    let r = |n: &str, class, slot| Resource {
        name: name(n),
        class,
        slot,
    };
    Family {
        name: name("souls:humanoid"),
        resources: vec![
            r("souls:leg-left", Class::Locomotion, None),
            r("souls:leg-right", Class::Locomotion, None),
            r("souls:hand-left", Class::Manipulator, Some(1)),
            r("souls:hand-right", Class::Manipulator, Some(2)),
            r("souls:voice", Class::Voice, None),
        ],
    }
}

fn ground() -> Id {
    import_eden::load(&testworld::generate(1, 0).unwrap().text)
        .unwrap()
        .nodes["ground"]
}
fn id(n: u64) -> Id {
    Id::new(Scope([0x7c; 16]), n).unwrap()
}

fn w1() -> Id {
    id(1)
}

fn w2() -> Id {
    id(2)
}

fn crate_id() -> Id {
    id(5)
}

fn at1() -> Vec3 {
    Vec3::new(-40_000_000, 0, 30_000_000)
}

fn at2() -> Vec3 {
    Vec3::new(-42_700_000, 0, 30_000_000)
}

fn activity(kind: &str, roles: [&str; 2]) -> ActivityKind {
    let role = |r: &str| {
        Value::Map(BTreeMap::from([
            (1, Value::Text(name(r))),
            (2, Value::Text(name(&format!("{r}-place")))),
            (
                3,
                Value::Array(vec![Value::Map(BTreeMap::from([
                    (1, Value::Uint(2)),
                    (2, Value::Uint(4)),
                ]))]),
            ),
        ]))
    };
    ActivityKind::from_value(&Value::Map(BTreeMap::from([
        (1, Value::Text(name(&fullname(kind)))),
        (2, Value::Uint(1)),
        (3, Value::Array(roles.iter().map(|r| role(r)).collect())),
        (4, Value::Uint(60_000_000)),
        (5, Value::Uint(400_000)),
    ])))
    .expect("an activity kind")
}

fn create(node: Id, kind: &str, parent: Id, at: Vec3) -> (Id, Change) {
    (
        parent,
        Change::Create {
            node,
            kind: name(&fullname(kind)),
            pose: Pose {
                frame: Frame {
                    node: parent,
                    slot: None,
                },
                position: at,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: parent,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        },
    )
}

fn world_of(changes: Vec<(Id, Change)>) -> Replica {
    let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
    let h = import_eden::header(im.nodes["world"], &tree_rules()).unwrap();
    let mut r = Replica::start(h.stored()).unwrap();
    let mut effects = im.effects;
    for (node, change) in changes {
        effects.push(Effect {
            envelope: Envelope {
                sequence: effects.len() as u64,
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
        });
    }
    r.apply(&Part::of_effects(h.hash().to_bytes(), effects).unwrap())
        .unwrap();
    r
}

fn kinds() -> Vec<(&'static str, String)> {
    [PLACE, WALKER, CRATE, CARRY, OPEN_GROUND]
        .iter()
        .enumerate()
        .map(|(i, k)| (*k, full(k, i as u8 + 1)))
        .collect()
}
fn tree_rules() -> TreeRules {
    let k = |owner: &str, children: &[&str], slots: &[u64], hands| Kind {
        owner: owner.into(),
        children: children.iter().map(|c| (*c).to_owned()).collect(),
        slots: slots
            .iter()
            .map(|s| (*s, BTreeSet::from(["thing".to_owned()])))
            .collect(),
        hands,
        fields: Default::default(),
    };
    let mut rules = TreeRules {
        kinds: BTreeMap::from([
            (
                fullname(PLACE),
                k("place", &["body", "thing", CARRY], &[], None),
            ),
            (
                fullname(OPEN_GROUND),
                k("place", &["body", "thing", CARRY], &[], None),
            ),
            (fullname(WALKER), k("family", &[], &[1, 2], None)),
            (fullname(CRATE), k("thing", &[], &[], Some(2))),
            (fullname(CARRY), k("activity", &[], &[1], None)),
        ]),
        souls: [w1(), w2()].into(),
        audiences: BTreeMap::new(),
    };
    let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
    let ground_kind = im
        .tree
        .node(im.tree.handle(im.nodes["ground"]).unwrap())
        .unwrap()
        .kind()
        .as_str()
        .to_owned();
    rules.kinds.extend(im.rules.kinds);
    rules
        .kinds
        .get_mut(&ground_kind)
        .unwrap()
        .children
        .insert(CARRY.into());
    rules
}
fn entry() -> Json {
    parse(
        r#"{"format":"souls-entry/1","kind":"test:load","owner":"thing",
      "geometry":{"bounds_mm":[2000,1600,300]},
      "points":{"left":{"role":"grip","at_mm":[-1000,800,0]},
                "right":{"role":"grip","at_mm":[1000,800,0]}}}"#,
    )
    .unwrap()
}

struct Case {
    world: Replica,
    bodies: Bodies,
    engine: Engine,
    crew: Id,
    next: u64,
}
impl Case {
    fn new(obstacle: bool) -> Self {
        let g = ground();
        let at = Vec3::new(at2().x + 1_350_000, 0, at2().z);
        let mut changes = vec![
            create(w1(), WALKER, g, at1()),
            create(w2(), WALKER, g, at2()),
            create(crate_id(), CRATE, g, at),
        ];
        if obstacle {
            // Exactly coincident geometry from an unrelated node must survive target exclusion.
            changes.push(create(id(6), CRATE, g, at));
        }
        let mut world = world_of(changes);
        let mut engine = Engine::new(
            world.header().clone(),
            tree_rules(),
            vec![activity(CARRY, ["test:front", "test:back"])],
            Scope([0xd3; 16]),
        )
        .with_loads(&Arc::new(Json::Obj(vec![(CRATE.into(), entry())])));
        let effects = engine.resting_geometry(world.tree(), 0).unwrap();
        apply(&mut world, effects);
        let town = Town::new(
            world.tree().frozen(),
            g,
            Doors::new(world.header().clone(), tree_rules(), world.version()),
        )
        .unwrap();
        let frame = Frame {
            node: g,
            slot: None,
        };
        let p1 = town.surfaces[&g]
            .place(w1(), frame, at1(), Quat::IDENTITY)
            .unwrap();
        let p2 = town.surfaces[&g]
            .place(w2(), frame, at2(), Quat::IDENTITY)
            .unwrap();
        let mut bodies = Bodies::new(town, 50_000).unwrap();
        bodies.add_body(humanoid(), p1).unwrap();
        bodies.add_body(humanoid(), p2).unwrap();
        engine
            .restore(
                world.tree(),
                &mut bodies.runner.controller,
                &mut bodies.slots,
            )
            .unwrap();
        let mut c = Self {
            world,
            bodies,
            engine,
            crew: id(0),
            next: 100,
        };
        let proposed = c.act(
            w1(),
            Verb::Propose,
            Some(g),
            BTreeMap::from([(1, Value::Text(name(&fullname(CARRY))))]),
        );
        c.run(&proposed).unwrap();
        let effects = c.engine.out();
        c.crew = effects
            .iter()
            .find_map(|e| match &e.body {
                Body::Changes(cs) => cs.iter().find_map(|r| match &r.change {
                    Change::Create { node, kind, .. } if kind.as_str() == fullname(CARRY) => {
                        Some(*node)
                    }
                    _ => None,
                }),
                _ => None,
            })
            .unwrap();
        apply(&mut c.world, effects);
        for (body, role) in [(w1(), "test:front"), (w2(), "test:back")] {
            let act = c.act(
                body,
                Verb::Join,
                Some(c.crew),
                BTreeMap::from([(1, Value::Text(name(role)))]),
            );
            c.run(&act).unwrap();
            c.commit();
        }
        let act = c.act(w1(), Verb::Start, Some(c.crew), BTreeMap::new());
        c.run(&act).unwrap();
        c.commit();
        c
    }
    fn act(
        &mut self,
        body: Id,
        verb: Verb,
        target: Option<Id>,
        params: BTreeMap<u64, Value>,
    ) -> Act {
        self.next += 1;
        Act {
            id: id(self.next),
            soul: body,
            body,
            verb,
            target,
            params,
        }
    }
    fn run(&mut self, a: &Act) -> Result<(), replica::effects::Refusal> {
        self.engine.act(
            self.world.tree(),
            &mut self.bodies.runner.controller,
            &mut self.bodies.slots,
            &self.bodies.town,
            a,
            1_000_000,
        )
    }
    fn body_records(&self) -> [(Pose, Value); 2] {
        [w1(), w2()].map(|body| {
            (
                self.bodies.runner.controller.body(body).unwrap().pose,
                self.bodies
                    .runner
                    .controller
                    .input(body)
                    .unwrap()
                    .record(0, body),
            )
        })
    }
    fn commit(&mut self) {
        apply(&mut self.world, self.engine.out());
    }
    fn lift(&mut self) -> Act {
        let to = Vec3::new(at1().x + 3_000_000, 0, at1().z);
        let number = |n: i64| {
            if n >= 0 {
                Value::Uint(n as u64)
            } else {
                Value::Nint((-n - 1) as u64)
            }
        };
        self.act(
            w1(),
            Verb::Lift,
            Some(self.crew),
            BTreeMap::from([
                (1, crate_id().to_value()),
                (
                    2,
                    Value::Array(vec![number(to.x), number(to.y), number(to.z)]),
                ),
            ]),
        )
    }
}
fn apply(world: &mut Replica, mut effects: Vec<Effect>) {
    if effects.is_empty() {
        return;
    }
    for (i, e) in effects.iter_mut().enumerate() {
        e.envelope.sequence = world.version() + i as u64;
    }
    world
        .apply(&Part::of_effects(world.header().hash().to_bytes(), effects).unwrap())
        .unwrap();
}

#[test]
fn destination_lift_with_recorded_solids_prepares_without_its_own_obstacle() {
    let mut c = Case::new(false);
    let before = c.world.tree().to_state();
    let body_records = c.body_records();
    let version = c.world.version();
    let act = c.lift();
    c.run(&act).unwrap();
    assert_eq!(
        c.world.tree().to_state(),
        before,
        "preparation never changes canonical state"
    );
    assert_eq!(c.world.version(), version);
    assert_eq!(
        c.body_records(),
        body_records,
        "preparation/refusal leaves physical bodies unchanged"
    );
    assert!(
        c.engine.out().is_empty(),
        "preparation publishes no transfer or track"
    );
    let asks = c.engine.ways_asked();
    assert_eq!(asks.len(), 1);
    let ask = asks.into_iter().next().unwrap();
    let result = ask.search();
    assert!(
        result.is_ok(),
        "clear destination is blocked by its own resting solids: {result:?}"
    );
    let retry = c.engine.way_back(ask, result).unwrap();
    c.run(&retry).unwrap();
    assert_eq!(c.world.tree().to_state(), before);
    assert_eq!(c.world.version(), version);
    assert_eq!(c.body_records(), body_records);
    assert!(c.engine.out().is_empty());
    let (mut ready, refused) = c.engine.assembled();
    assert!(refused.is_empty());
    assert_eq!(ready.len(), 1);
    let ready = ready.pop().unwrap();
    assert_eq!(ready.step, worldd::assembly::Step::GenericLift);
    assert_eq!(ready.answer_intent(), Some(act.id));
    c.engine.ready_current(&ready).unwrap();
    // This engine-level fixture drives the paired completion explicitly; the served
    // B2/callback fixtures separately exercise the asynchronous map transaction.
    apply(&mut c.world, ready.effects.clone());
    c.engine
        .part_written(&ready, true, 1_000_000, c.world.tree());
    c.commit();
    let node = c
        .world
        .tree()
        .node(c.world.tree().handle(crate_id()).unwrap())
        .unwrap();
    assert_eq!(node.parent(), Some(c.crew));
    assert_eq!(node.slot(), Some(sim::activity::carry::SLOT));
    for tick in 21..=60 {
        c.engine.tick(
            c.world.tree(),
            &mut c.bodies.runner.controller,
            &mut c.bodies.slots,
            &c.bodies.town,
            tick * 50_000,
        );
        c.commit();
    }
    let node = c
        .world
        .tree()
        .node(c.world.tree().handle(crate_id()).unwrap())
        .unwrap();
    assert_eq!(
        node.parent(),
        Some(c.crew),
        "the physical lift completes held"
    );
    assert_eq!(node.slot(), Some(sim::activity::carry::SLOT));
    let crew = c
        .world
        .tree()
        .node(c.world.tree().handle(c.crew).unwrap())
        .unwrap();
    let expected = sim::activity::carry::Carry::pose_at(
        at1(),
        at2(),
        sim::activity::carry::Load::of(&entry()).unwrap().carried,
    )
    .unwrap();
    assert_eq!(
        crew.place().unwrap().position,
        expected.0,
        "the lift reaches its held height"
    );
    assert_eq!(crew.place().unwrap().orientation, expected.1);
}

#[test]
fn destination_lift_keeps_coincident_unrelated_obstacles_and_refuses_atomically() {
    let mut c = Case::new(true);
    let before = c.world.tree().to_state();
    let body_records = c.body_records();
    let version = c.world.version();
    let act = c.lift();
    c.run(&act).unwrap();
    assert_eq!(c.world.tree().to_state(), before);
    assert!(c.engine.out().is_empty());
    let ask = c.engine.ways_asked().pop().unwrap();
    let result = ask.search();
    let refusal = result.as_ref().unwrap_err();
    assert_eq!(refusal.name, "carry-load-blocked");
    assert!(refusal.detail.contains("where it is lifted"), "{refusal:?}");
    let retry = c.engine.way_back(ask, result).unwrap();
    assert_eq!(c.run(&retry).unwrap_err().name, "carry-load-blocked");
    assert!(c.engine.out().is_empty());
    assert_eq!(
        c.world.tree().to_state(),
        before,
        "refusal preserves load, supports and contacts"
    );
    assert_eq!(c.world.version(), version);
    assert_eq!(
        c.body_records(),
        body_records,
        "preparation/refusal leaves physical bodies unchanged"
    );
}

#[test]
fn pending_destination_lift_departure_cancels_without_stale_carry_reinstall() {
    let mut c = Case::new(false);
    let before = {
        let load = c
            .world
            .tree()
            .node(c.world.tree().handle(crate_id()).unwrap())
            .unwrap();
        (load.parent(), load.slot(), load.place())
    };
    let act = c.lift();
    c.run(&act).unwrap();
    let ask = c.engine.ways_asked().pop().unwrap();
    let result = ask.search();
    let retry = c.engine.way_back(ask, result).unwrap();
    c.run(&retry).unwrap();
    let ready = c.engine.assembled().0.pop().unwrap();
    c.engine.ready_current(&ready).unwrap();
    assert!(c.engine.waits(act.id));
    assert!(c.engine.out().is_empty());
    let queued = c.lift();
    c.run(&queued).unwrap();
    assert!(c.engine.waits(queued.id));
    let leave = c.act(w1(), Verb::Leave, Some(c.crew), BTreeMap::new());
    c.run(&leave).unwrap();
    c.commit();
    assert!(
        c.bodies
            .runner
            .controller
            .claims(w1())
            .unwrap()
            .running()
            .is_empty()
    );
    assert_eq!(
        c.engine.ready_current(&ready).unwrap_err().name,
        "carry.lift-cancelled"
    );
    assert!(!c.engine.waits(act.id));
    assert!(
        !c.engine.waits(queued.id),
        "cancelling its admission releases the queued command"
    );
    let reruns = c.engine.reruns();
    assert_eq!(reruns.len(), 1);
    assert_eq!(reruns[0].id, queued.id);
    assert!(!c.engine.retry(ready.clone(), 1_100_000, c.world.tree()));
    c.engine
        .part_written(&ready, false, 1_100_000, c.world.tree());
    for tick in 23..=60 {
        c.engine.tick(
            c.world.tree(),
            &mut c.bodies.runner.controller,
            &mut c.bodies.slots,
            &c.bodies.town,
            tick * 50_000,
        );
        c.commit();
    }
    assert!(c.engine.assembled().0.is_empty());
    let after = c
        .world
        .tree()
        .node(c.world.tree().handle(crate_id()).unwrap())
        .unwrap();
    assert_eq!(after.parent(), before.0);
    assert_eq!(after.slot(), before.1);
    assert_eq!(after.place(), before.2);
    assert!(
        worldd::engine::holds_on(c.world.tree(), c.crew)
            .is_none_or(|h| h.phase == sim::activity::carry::grips::RELEASED
                || h.holds.iter().all(|hold| hold.body != w1()))
    );
}

#[test]
fn refused_pending_destination_lift_keeps_canonical_support_and_emits_no_transfer() {
    let mut c = Case::new(false);
    let before = c.world.tree().to_state();
    let version = c.world.version();
    let bodies = c.body_records();
    let act = c.lift();
    c.run(&act).unwrap();
    let ask = c.engine.ways_asked().pop().unwrap();
    let result = ask.search();
    let retry = c.engine.way_back(ask, result).unwrap();
    c.run(&retry).unwrap();
    let ready = c.engine.assembled().0.pop().unwrap();
    c.engine
        .part_written(&ready, false, 1_100_000, c.world.tree());
    assert!(!c.engine.waits(act.id));
    assert!(c.engine.out().is_empty());
    assert_eq!(c.world.tree().to_state(), before);
    assert_eq!(c.world.version(), version);
    assert_eq!(c.body_records(), bodies);
    for tick in 23..=60 {
        c.engine.tick(
            c.world.tree(),
            &mut c.bodies.runner.controller,
            &mut c.bodies.slots,
            &c.bodies.town,
            tick * 50_000,
        );
        c.commit();
    }
    assert!(c.engine.assembled().0.is_empty());
    let load = c
        .world
        .tree()
        .node(c.world.tree().handle(crate_id()).unwrap())
        .unwrap();
    assert_eq!(load.parent(), Some(ground()));
    assert_eq!(load.slot(), None);
}

#[test]
fn cancelled_lift_callback_preserves_a_replacement_pending_request() {
    let mut c = Case::new(false);
    let old = c.lift();
    c.run(&old).unwrap();
    let ask = c.engine.ways_asked().pop().unwrap();
    let result = ask.search();
    let retry = c.engine.way_back(ask, result).unwrap();
    c.run(&retry).unwrap();
    let old_ready = c.engine.assembled().0.pop().unwrap();
    let leave = c.act(w1(), Verb::Leave, Some(c.crew), BTreeMap::new());
    c.run(&leave).unwrap();
    c.commit();
    let join = c.act(
        w1(),
        Verb::Join,
        Some(c.crew),
        BTreeMap::from([(1, Value::Text(name("test:front")))]),
    );
    c.run(&join).unwrap();
    c.commit();
    let replacement = c.lift();
    c.run(&replacement).unwrap();
    let ask = c.engine.ways_asked().pop().unwrap();
    let result = ask.search();
    let retry = c.engine.way_back(ask, result).unwrap();
    c.run(&retry).unwrap();
    let current = c.engine.assembled().0.pop().unwrap();
    assert_ne!(old_ready.by, current.by);
    c.engine.ready_current(&current).unwrap();
    assert_eq!(
        c.engine.ready_current(&old_ready).unwrap_err().name,
        "carry.lift-cancelled"
    );
    c.engine
        .part_written(&old_ready, false, 1_100_000, c.world.tree());
    assert!(
        c.engine.waits(replacement.id),
        "the old callback must not discard the replacement request"
    );
    c.engine.ready_current(&current).unwrap();
    apply(&mut c.world, current.effects.clone());
    c.engine
        .part_written(&current, true, 1_100_000, c.world.tree());
    c.commit();
    assert!(!c.engine.waits(replacement.id));
    let load = c
        .world
        .tree()
        .node(c.world.tree().handle(crate_id()).unwrap())
        .unwrap();
    assert_eq!(
        (load.parent(), load.slot()),
        (Some(c.crew), Some(sim::activity::carry::SLOT)),
        "the fresh request commits after the stale callback without losing support"
    );
}
