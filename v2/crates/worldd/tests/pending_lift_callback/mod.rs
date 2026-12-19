//! Real pending GenericLift admission, member departure, and native callback interleaving.
use std::collections::{BTreeMap, BTreeSet};
use std::time::Duration;

use crate::answers::{self, Config};
use crate::bodies::Bodies;
use crate::checkers::Rules;
use import_eden::Import;
use replica::activity::ActivityKind;
use replica::apply::Replica;
use replica::bodies::{Class, Family, Resource};
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, schema_hash,
};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Hash, Id, Purpose, Scope, Version};
use replica::intents::{Intent, Target};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json::{Value as Json, parse};
use replica::tree::Rules as TreeRules;
use replica::world_model::{Audience, Kind};
use sim::links::Doors;
use sim::log::{Mem, recover};
use sim::walk::town::Town;

const LINEAGE: Scope = Scope([0xc2; 16]);
const PLACE: &str = "souls:place";
const WALKER: &str = "test:walker";
const PLANK: &str = "test:plank";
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

fn town() -> (Town, Id) {
    let w = testworld::generate(1, 0).expect("the test world");
    let Import {
        tree, rules, nodes, ..
    } = import_eden::load(&w.text).expect("the test world loads");
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/c2-town/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(nodes["world"].scope().0.to_vec())),
        (4, nodes["world"].to_value()),
        (5, Value::Uint(0)),
        (6, Value::Array(Vec::new())),
        (7, Value::Array(Vec::new())),
    ]));
    let header = Header::read(&encode(&v).unwrap()).unwrap();
    let next = tree.to_state().next;
    let ground = nodes["ground"];
    let town = Town::new(tree, ground, Doors::new(header, rules, next)).expect("the town");
    (town, ground)
}

fn ground() -> Id {
    town().1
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

fn plank() -> Id {
    id(5)
}

/// A third body, in no crew, 20 m from the plank: off the ground a lift of it cuts again.
fn w3() -> Id {
    id(3)
}

fn at3() -> Vec3 {
    Vec3::new(at2().x + 1_350_000, 0, at2().z - 20_000_000)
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

fn answer_in(frame: &[u8]) -> (u64, Result<Vec<u64>, String>) {
    let Value::Map(m) = decode(frame).unwrap().value else {
        panic!("a frame")
    };
    let Some(Value::Map(a)) = m.get(&2) else {
        panic!("an answer")
    };
    let Some(Value::Uint(sequence)) = a.get(&2) else {
        panic!("an answer's sequence: {a:?}")
    };
    let r = match (a.get(&3), a.get(&5)) {
        (Some(Value::Uint(1)), Some(Value::Array(e))) => Ok(e
            .iter()
            .map(|v| match v {
                Value::Uint(n) => *n,
                _ => panic!("an entry"),
            })
            .collect()),
        (Some(Value::Uint(2)), _) => match a.get(&4) {
            Some(Value::Text(t)) => Err(t.as_str().to_owned()),
            other => panic!("a refusal: {other:?}"),
        },
        other => panic!("an answer: {other:?}"),
    };
    (*sequence, r)
}

fn intent_bytes(
    soul: Id,
    sequence: u64,
    verb: &str,
    target: Option<Id>,
    parameters: BTreeMap<u64, Value>,
) -> Vec<u8> {
    let i = Intent {
        actor: Actor::Soul(soul),
        verb: name(verb),
        target: target.map(Target::Node),
        parameters,
        sequence,
        basis: Version {
            lineage: LINEAGE,
            zone: Id::new(LINEAGE, 0).unwrap(),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry: answers::now() + 60_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    encode(&i.to_value()).unwrap()
}

fn point(v: Vec3) -> BTreeMap<u64, Value> {
    let i =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    p(&[(1, Value::Array(vec![i(v.x), i(v.y), i(v.z)]))])
}

fn p(pairs: &[(u64, Value)]) -> BTreeMap<u64, Value> {
    pairs.iter().cloned().collect()
}

fn kinds() -> Vec<(&'static str, String)> {
    [PLACE, WALKER, PLANK, CARRY, OPEN_GROUND]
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
            (fullname(PLANK), k("thing", &[], &[], Some(2))),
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
fn world() -> Replica {
    let g = ground();
    world_of(vec![
        create(w1(), WALKER, g, at1()),
        create(w2(), WALKER, g, at2()),
        create(w3(), WALKER, g, at3()),
        create(
            plank(),
            PLANK,
            g,
            Vec3::new(at2().x + 1_350_000, 0, at2().z),
        ),
    ])
}
fn bodies() -> Result<Bodies, replica::effects::Refusal> {
    // The prepared map and canonical part must share the actual world's header.
    let replica = world();
    let ground = ground();
    let doors = Doors::new(
        replica.header().clone(),
        tree_rules(),
        replica.tree().to_state().next,
    );
    let town = Town::new(replica.tree().frozen(), ground, doors).expect("world town");
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let p1 = town.surfaces[&ground].place(w1(), frame, at1(), Quat::IDENTITY)?;
    let p2 = town.surfaces[&ground].place(w2(), frame, at2(), Quat::IDENTITY)?;
    let p3 = town.surfaces[&ground].place(w3(), frame, at3(), Quat::IDENTITY)?;
    let mut b = Bodies::new(town, 50_000)?;
    b.add_body(humanoid(), p1)?;
    b.add_body(humanoid(), p2)?;
    b.add_body(humanoid(), p3)?;
    Ok(b)
}
/// [`bodies`], with a place to sit on the plank, its stand point where the third body stands.
fn bodies_by_a_place() -> Result<Bodies, replica::effects::Refusal> {
    let mut b = bodies()?;
    let floor = b.town.ground;
    let place = replica::effects::fixture_bytes(include_str!(
        "../../../replica/fixtures/seats/chair.diag"
    ))?;
    b.add_place(sim::slots::PlaceAt {
        thing: plank(),
        place: replica::moves::Place::from_value(&decode(&place).unwrap().value)?,
        point: Vec3::new(at3().x, 450_000, at3().z - 300_000),
        facing: Quat::IDENTITY,
        floor,
        more: Vec::new(),
        turns: Vec::new(),
    })?;
    Ok(b)
}
fn replay(store: &Mem) -> Replica {
    let mut r = world();
    for record in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if !sim::recorder::is_input(&record) {
            r.apply(&Part::read(&record).unwrap()).unwrap();
        }
    }
    r
}
fn terminal(rx: &std::sync::mpsc::Receiver<Vec<u8>>) -> Result<Vec<u64>, String> {
    loop {
        let f = rx
            .recv_timeout(Duration::from_secs(5))
            .expect("terminal answer");
        if answers::progress_of(&f).is_none() {
            return answer_in(&f).1;
        }
    }
}
/// What happens while the lift's prepared map waits for its write.
#[derive(Clone, Copy, PartialEq)]
enum Meanwhile {
    Nothing,
    AMemberLeaves,
    /// #8725: the third body sits on the plank.
    ABodySits,
}
fn queued_lift(meanwhile: Meanwhile) {
    let store = Mem::with(Vec::new());
    let (prepared, ready) = std::sync::mpsc::channel();
    let (resume, released) = std::sync::mpsc::channel();
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.bodies = Some(Box::new(|_: &crate::bodies::Placed| bodies_by_a_place()));
    cfg.engine = Some((
        tree_rules(),
        vec![activity(CARRY, ["test:front", "test:back"])],
    ));
    cfg.part_checked = Some(Box::new(move |r, maps_prepared| {
        if r.step == crate::assembly::Step::GenericLift {
            prepared.send(maps_prepared).unwrap();
            released
                .recv_timeout(Duration::from_secs(5))
                .expect("callback released");
        }
    }));
    let entry=parse(r#"{"format":"souls-entry/1","kind":"test:plank","owner":"thing","geometry":{"bounds_mm":[2000,50,300]},"points":{
        "end_a":{"role":"grip","at_mm":[-1000,25,0]},
        "end_b":{"role":"grip","at_mm":[1000,25,0]}}}"#).unwrap();
    let rules = Rules {
        kinds: Json::Obj(vec![(PLANK.into(), entry)]).into(),
        moves: Json::Obj(Vec::new()),
    };
    let live = answers::start(world(), rules, store.clone(), cfg).unwrap();
    let mut sequences = BTreeMap::<Id, u64>::new();
    let mut ask = |soul, verb: &str, target, parameters| {
        let seq = sequences.entry(soul).or_default();
        *seq += 1;
        let (reply, rx) = std::sync::mpsc::channel();
        assert!(
            live.door()
                .arrive(intent_bytes(soul, *seq, verb, target, parameters), reply)
        );
        rx
    };
    let proposal = terminal(&ask(
        w1(),
        "activity:propose",
        Some(ground()),
        p(&[(1, Value::Text(name(&fullname(CARRY))))]),
    ))
    .unwrap();
    let carry = recover(&store.0.lock().unwrap().bytes)
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .flat_map(|r| Part::read(&r).unwrap().effects)
        .filter(|e| proposal.contains(&e.envelope.sequence))
        .find_map(|e| match e.body {
            Body::Changes(cs) => cs.into_iter().find_map(|c| match c.change {
                Change::Create { node, kind, .. } if kind.as_str() == fullname(CARRY) => Some(node),
                _ => None,
            }),
            _ => None,
        })
        .unwrap();
    for (body, role) in [(w1(), "test:front"), (w2(), "test:back")] {
        terminal(&ask(
            body,
            "activity:join",
            Some(carry),
            p(&[(1, Value::Text(name(role)))]),
        ))
        .unwrap();
    }
    terminal(&ask(w1(), "activity:start", Some(carry), BTreeMap::new())).unwrap();
    let before = replay(&store);
    let original = before
        .tree()
        .node(before.tree().handle(plank()).unwrap())
        .unwrap()
        .place();
    assert!(
        matches!(original.unwrap().support, Support::Surface {surface,..} if surface==ground())
    );
    let lift = ask(
        w1(),
        "carry:lift",
        Some(carry),
        p(&[(1, plank().to_value())]),
    );
    let prepared = ready
        .recv_timeout(Duration::from_secs(5))
        .unwrap_or_else(|e| {
            panic!(
                "native GenericLift callback {e:?}; answers {:?}",
                lift.try_iter().map(|f| decode(&f)).collect::<Vec<_>>()
            )
        });
    assert!(
        prepared,
        "actual prepared maps were admitted, not the off-surface fallback"
    );
    if meanwhile == Meanwhile::ABodySits {
        terminal(&ask(w3(), "eden:sit", Some(plank()), BTreeMap::new())).expect("the sit commits");
        resume.send(()).unwrap();
        let lifted = terminal(&lift);
        live.stop();
        let after = replay(&store);
        let load = after
            .tree()
            .node(after.tree().handle(plank()).unwrap())
            .unwrap();
        assert_eq!(lifted.unwrap_err(), "thing-in-use");
        assert_eq!(load.place(), original, "the plank stays where it is");
        return;
    }
    if meanwhile == Meanwhile::Nothing {
        resume.send(()).unwrap();
        terminal(&lift).expect("the same prepared map commits without a departure");
        live.stop();
        let after = replay(&store);
        let load = after
            .tree()
            .node(after.tree().handle(plank()).unwrap())
            .unwrap();
        assert_eq!((load.parent(), load.slot()), (Some(carry), Some(1)));
        assert!(
            lift.try_iter().all(|f| answers::progress_of(&f).is_some()),
            "one terminal lift answer"
        );
        return;
    }
    terminal(&ask(w2(), "activity:leave", Some(carry), BTreeMap::new()))
        .expect("pending member leaves");
    let pending = replay(&store);
    assert_eq!(
        pending
            .tree()
            .node(pending.tree().handle(plank()).unwrap())
            .unwrap()
            .place(),
        original
    );
    let membership = replica::activity::Node::from_fields(
        pending
            .tree()
            .node(pending.tree().handle(carry).unwrap())
            .unwrap()
            .fields(),
    )
    .unwrap();
    assert!(
        membership.members.iter().all(|m| m.body != w2()),
        "departure committed while callback was held"
    );
    resume.send(()).unwrap();
    assert_eq!(terminal(&lift).unwrap_err(), "carry.lift-cancelled");
    // An ordinary walk proves the departed actor's locomotion is free after the callback.
    terminal(&ask(
        w2(),
        "eden:walk",
        Some(ground()),
        point(Vec3::new(at2().x - 2_000_000, 0, at2().z)),
    ))
    .expect("departed actor walks");
    live.stop();
    assert!(
        lift.try_iter().all(|f| answers::progress_of(&f).is_some()),
        "one terminal lift answer"
    );
    assert!(
        ready.try_recv().is_err(),
        "cancelled lift never queues another admission"
    );
    // Inspect every committed part, not only the final state: cancellation never transfers
    // the ground load or publishes physical contacts, even transiently.
    let mut history = world();
    for record in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&record) {
            continue;
        }
        history.apply(&Part::read(&record).unwrap()).unwrap();
        let tree = history.tree();
        assert_eq!(
            tree.node(tree.handle(plank()).unwrap()).unwrap().place(),
            original
        );
        if let Some(activity) = tree.handle(carry).and_then(|h| tree.node(h)) {
            assert!(
                !activity
                    .fields()
                    .contains_key(&sim::activity::carry::grips::F_GRIPS)
            );
        }
    }
    let after = replay(&store);
    let tree = after.tree();
    assert_eq!(
        tree.node(tree.handle(plank()).unwrap()).unwrap().place(),
        original
    );
    let moved = tree
        .node(tree.handle(w2()).unwrap())
        .unwrap()
        .place()
        .unwrap();
    assert!(
        moved.position.x < at2().x - 1_000_000,
        "departed actor actually walked: {:?}",
        moved.position
    );
    assert!(matches!(moved.support,Support::Surface {surface,..} if surface==ground()));
    let holds = tree
        .node(tree.handle(carry).unwrap())
        .unwrap()
        .fields()
        .get(&sim::activity::carry::grips::F_GRIPS);
    assert!(
        holds.is_none(),
        "cancelled pending lift leaves no physical grips: {holds:?}"
    );
}

#[test]
fn queued_generic_lift_departure_cannot_commit_or_reinstall_grips() {
    queued_lift(Meanwhile::AMemberLeaves);
}
#[test]
fn queued_generic_lift_without_departure_commits_prepared_map() {
    queued_lift(Meanwhile::Nothing);
}
/// #8725: a crew's lift is asked at its write whether its load is still free. The sit that committed while its map was
/// prepared keeps the plank on the ground, and the crew is told who to ask; before, the map's guard refused it
/// `edit.in-use`.
#[test]
fn i8725_a_sit_while_a_crews_lift_is_prepared_keeps_the_load_down() {
    queued_lift(Meanwhile::ABodySits);
}

/// The single map checker has prepared a put. Cancel it and let a second put by
/// the same Soul on the same crew reach its commit before releasing the first.
#[test]
fn a_cancelled_puts_prepared_map_cannot_seat_or_displace_the_next_put() {
    use crate::assembly::Step;
    use replica::effects::TransferRec;
    use sim::activity::carry::grips;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::mpsc::channel;
    use std::time::Instant;

    // The pending lift fixture's plank, with a joining role as in closed_held_admission.
    // Only the catalog needs a post and plan. Both puts are to points on the ground.
    let plank_kind = parse(r#"{
      "format":"souls-entry/1","kind":"test:plank","owner":"thing",
      "state":{"hold_crew":{"n":28,"type":"int","unit":"count","default":2,"audience":{"rule":"everyone"}}},
      "links":{"joint":{"n":1,"from":"test:post","most":1,"most_per":1,"audience":{"rule":"everyone"}}},
      "points":{"end":{"role":"joint","connector":"end","mates":"seat","at_mm":[1000,25,0]},
        "end_a":{"role":"grip","at_mm":[-1000,25,0]},"end_b":{"role":"grip","at_mm":[1000,25,0]}},
      "geometry":{"bounds_mm":[2000,50,300]},"motion":{"how":"two_hands"}
    }"#).unwrap();
    let post = parse(r#"{
      "format":"souls-entry/1","kind":"test:post","owner":"thing",
      "state":{"hold_crew":{"n":28,"type":"int","unit":"count","default":2,"audience":{"rule":"everyone"}}},
      "points":{"seat":{"role":"joint","connector":"seat","mates":"end","at_mm":[0,25,0]}},
      "geometry":{"bounds_mm":[2000,600,1000]},"children":{"crew":{"kind":"test:carry","most":2}}
    }"#).unwrap();
    let bay = parse(
        r#"{"format":"souls-entry/1","kind":"test:bay","owner":"thing","slots":{
      "post":{"n":1,"admits":"thing","kinds":["test:post"],"most":1,"at_mm":[0,0,0]},
      "plank":{"n":2,"admits":"thing","kinds":["test:plank"],"most":1,"at_mm":[0,0,0]}}}"#,
    )
    .unwrap();
    let rules = Rules {
        kinds: Json::Obj(vec![
            (PLANK.into(), plank_kind),
            ("test:post".into(), post),
            ("test:bay".into(), bay),
        ])
        .into(),
        moves: Json::Obj(Vec::new()),
    };
    let store = Mem::with(Vec::new());
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.bodies = Some(Box::new(|_: &crate::bodies::Placed| bodies()));
    cfg.engine = Some((
        tree_rules(),
        vec![activity(CARRY, ["test:front", "test:back"])],
    ));
    let (prepared, ready) = channel();
    let (release, resume) = channel();
    let first = AtomicBool::new(true);
    cfg.test_part_checked(move |r, maps| {
        if r.step == Step::ExplicitPut && maps {
            prepared.send((r.activity, r.by.unwrap())).unwrap();
            if first.swap(false, Ordering::Relaxed) {
                resume
                    .recv_timeout(Duration::from_secs(30))
                    .expect("release old callback");
            }
        }
    });
    let live = answers::start(world(), rules, store.clone(), cfg).unwrap();
    let door = live.door();
    let send = |bytes| {
        let (reply, rx) = channel();
        assert!(door.arrive(bytes, reply));
        rx
    };
    let g = ground();
    let run = |who, seq, verb: &str, to, args| {
        terminal(&send(intent_bytes(who, seq, verb, Some(to), args))).unwrap()
    };
    let role = |n: &str| p(&[(1, Value::Text(name(n)))]);
    run(w1(), 1, "activity:propose", g, role(&fullname(CARRY)));
    let copy = replay(&store);
    let t = copy.tree();
    let crew = t
        .children(t.handle(g).unwrap())
        .unwrap()
        .iter()
        .filter_map(|h| t.node(*h))
        .find(|n| n.kind().as_str() == fullname(CARRY))
        .unwrap()
        .id();
    run(w1(), 2, "activity:join", crew, role("test:front"));
    run(w2(), 1, "activity:join", crew, role("test:back"));
    run(w1(), 3, "activity:start", crew, BTreeMap::new());
    run(w1(), 4, "part:take", crew, p(&[(1, plank().to_value())]));
    let put = |seq, at| {
        intent_bytes(
            w1(),
            seq,
            "part:put",
            Some(crew),
            p(&[(1, g.to_value()), (3, point(at)[&1].clone())]),
        )
    };
    let target = |dz| Vec3::new(at2().x + 1_350_000, 0, at2().z + dz);
    let original = put(5, target(150_000));
    let old = send(original.clone());
    let (activity, (old_id, actor)) =
        ready
            .recv_timeout(Duration::from_secs(10))
            .unwrap_or_else(|err| {
                panic!(
                    "original map {err:?}, response {:?}",
                    old.try_iter().map(|f| decode(&f)).collect::<Vec<_>>()
                )
            });
    assert_eq!((activity, actor), (crew, w1()));
    let mut cancel = Intent::read(&original).unwrap();
    cancel.sequence = 6;
    cancel.verb = name("souls:cancel");
    cancel.replaces = Some(5);
    cancel.target = None;
    cancel.parameters.clear();
    terminal(&send(encode(&cancel.to_value()).unwrap())).expect("cancel acknowledged");
    assert_eq!(terminal(&old).unwrap_err(), answers::STOPPED);

    // Wait for physical evidence in the durable log. No new job can yet be checked.
    let wait = |predicate: &dyn Fn(Vec3, &str) -> bool| {
        let until = Instant::now() + Duration::from_secs(10);
        loop {
            let r = replay(&store);
            assert_eq!(crate::assembly::in_slot(r.tree(), crew, 1), Some(plank()));
            let t = r.tree();
            let pose = t.node(t.handle(crew).unwrap()).unwrap().place().unwrap();
            let holds = crate::engine::holds_on(t, crew).unwrap();
            if predicate(pose.position, &holds.phase) {
                break;
            }
            assert!(
                Instant::now() < until,
                "expected physical state while first callback held"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
    };
    wait(&|at, phase| phase == grips::CARRY && at.y > 0 && at.z == at2().z);
    let next = target(-150_000);
    let replacement = send(put(7, next));
    // The crew stays at the exact last sample while the new check queues behind the old.
    wait(&|at, _| at == next);
    release.send(()).unwrap();
    let entries = terminal(&replacement).expect("the replacement alone seats");
    live.stop();
    let (activity, (new_id, actor)) = ready.try_recv().expect("replacement map prepared");
    assert_eq!((activity, actor), (crew, w1()));
    assert_ne!(old_id, new_id);
    assert!(
        ready
            .try_iter()
            .all(|event| event == (crew, (new_id, w1())))
    );
    let mut leaves = vec![];
    let mut fitted = vec![];
    for record in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&record) {
            continue;
        }
        for e in Part::read(&record).unwrap().effects {
            if let Body::Transfer(TransferRec::Leave { node, pose, .. }) = &e.body
                && *node == plank()
                && pose.frame.node == g
            {
                assert!(entries.contains(&e.envelope.sequence));
                leaves.push((e.envelope.cause, pose.position));
            }
            for ev in e.events.iter().flatten() {
                if ev.name.as_str() == "souls:carry-track"
                    && ev.fields.get(&2) == Some(&plank().to_value())
                    && ev.fields.get(&3) == Some(&Value::Text(name("souls:fitted")))
                {
                    fitted.push(e.envelope.cause);
                }
            }
        }
    }
    assert_eq!(leaves, [(Cause::Intent(new_id), next)]);
    assert_eq!(fitted, [Cause::Intent(new_id)]);
}
