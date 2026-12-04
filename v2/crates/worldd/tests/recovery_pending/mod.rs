//! Recovery admission held at the existing native GenericLift callback.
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

fn at1() -> Vec3 {
    Vec3::new(-40_000_000, 0, 30_000_000)
}

fn at2() -> Vec3 {
    Vec3::new(-42_400_000, 0, 30_000_000)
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
        create(
            plank(),
            PLANK,
            g,
            Vec3::new(at2().x + 1_200_000, 0, at2().z),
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
    let mut b = Bodies::new(town, 50_000)?;
    b.add_body(humanoid(), p1)?;
    b.add_body(humanoid(), p2)?;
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

fn rules() -> Rules {
    let entry = parse(r#"{"format":"souls-entry/1","kind":"test:plank","owner":"thing","geometry":{"bounds_mm":[2000,600,600]},"points":{
        "end_a":{"role":"grip","at_mm":[-1000,300,0]},
        "end_b":{"role":"grip","at_mm":[1000,300,0]}}}"#).unwrap();
    Rules {
        kinds: Json::Obj(vec![(PLANK.into(), entry)]).into(),
        moves: Json::Obj(Vec::new()),
    }
}
fn config() -> Config {
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.bodies = Some(Box::new(|_: &crate::bodies::Placed| bodies()));
    cfg.engine = Some((
        tree_rules(),
        vec![activity(CARRY, ["test:front", "test:back"])],
    ));
    cfg
}

#[test]
fn pending_recovery_departure_preserves_old_marker_and_remaining_actual_hold() {
    pending_recovery(false, false);
}

#[test]
fn pending_recovery_replay_keeps_the_original_request_authority() {
    pending_recovery(true, false);
}

#[test]
fn pending_recovery_queues_set_down_until_its_lift_settles() {
    pending_recovery(false, true);
}

fn pending_recovery(interrupt: bool, queue_down: bool) {
    let store = Mem::with(Vec::new());
    let (prepared, ready) = std::sync::mpsc::channel();
    let (resume, released) = std::sync::mpsc::channel();
    let mut cfg = config();
    let lifts = std::cell::Cell::new(0);
    cfg.test_part_checked(move |r, ok| {
        if r.step == crate::assembly::Step::GenericLift {
            lifts.set(lifts.get() + 1);
            if lifts.get() == 2 {
                prepared.send(ok).unwrap();
                released
                    .recv_timeout(Duration::from_secs(5))
                    .expect("recovery callback released");
            }
        }
    });
    let live = answers::start(world(), rules(), store.clone(), cfg).unwrap();
    let mut sequences = BTreeMap::<Id, u64>::new();
    let last_request = std::cell::RefCell::new(Vec::new());
    let mut ask = |soul, verb: &str, target, parameters| {
        let seq = sequences.entry(soul).or_default();
        *seq += 1;
        let (reply, rx) = std::sync::mpsc::channel();
        let bytes = intent_bytes(soul, *seq, verb, target, parameters);
        *last_request.borrow_mut() = bytes.clone();
        assert!(live.door().arrive(bytes, reply));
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
    terminal(&ask(
        w1(),
        "carry:lift",
        Some(carry),
        p(&[(1, plank().to_value())]),
    ))
    .unwrap();
    let down = terminal(&ask(w1(), "carry:set-down", Some(carry), BTreeMap::new())).unwrap_err();
    assert_eq!(down, "edit.would-bury", "real landing refusal");
    let before = replay(&store);
    let node = before
        .tree()
        .node(before.tree().handle(carry).unwrap())
        .unwrap();
    let marker = node.fields()[&156].clone();
    let pose = node.place();
    let load_pose = before
        .tree()
        .node(before.tree().handle(plank()).unwrap())
        .unwrap()
        .place();
    let holds = crate::engine::holds_on(before.tree(), carry).unwrap();
    let lift = ask(
        w1(),
        "carry:lift",
        Some(carry),
        p(&[(1, plank().to_value())]),
    );
    assert!(
        ready
            .recv_timeout(Duration::from_secs(5))
            .expect("native recovery preparation")
    );
    let prepared = replay(&store);
    let node = prepared
        .tree()
        .node(prepared.tree().handle(carry).unwrap())
        .unwrap();
    assert_eq!(
        node.fields()[&156],
        marker,
        "old authority remains until commit"
    );
    assert_eq!(node.place(), pose);
    assert_eq!(
        crate::engine::holds_on(prepared.tree(), carry).unwrap(),
        holds
    );
    if queue_down {
        let down = ask(w1(), "carry:set-down", Some(carry), BTreeMap::new());
        let until = std::time::Instant::now() + Duration::from_secs(5);
        loop {
            let accepted = recover(&store.0.lock().unwrap().bytes)
                .unwrap()
                .records
                .iter()
                .filter_map(|record| sim::recorder::read(record).ok())
                .flat_map(|(_, inputs)| inputs)
                .filter(|input| {
                    matches!(input, sim::recorder::Input::Intent { verb, .. }
                    if verb.as_str() == "carry:set-down")
                })
                .count();
            if accepted == 2 {
                break;
            }
            assert!(
                std::time::Instant::now() < until,
                "queued set-down accepted"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        resume.send(()).unwrap();
        terminal(&lift).expect("prepared recovery commits before queued set-down");
        assert_eq!(terminal(&down).unwrap_err(), "edit.would-bury");
        live.stop();
        let lifted = recover(&store.0.lock().unwrap().bytes)
            .unwrap()
            .records
            .iter()
            .filter(|record| !sim::recorder::is_input(record))
            .flat_map(|record| Part::read(record).unwrap().effects)
            .flat_map(|effect| effect.events.unwrap_or_default())
            .filter(|event| {
                event.name.as_str() == "souls:carry-track"
                    && event.fields.get(&1) == Some(&carry.to_value())
                    && event.fields.get(&3) == Some(&Value::Text(name("souls:lifted")))
            })
            .count();
        assert_eq!(
            lifted, 2,
            "the fresh recovery actually settles before queued set-down ends"
        );
        let after = replay(&store);
        let node = after
            .tree()
            .node(after.tree().handle(carry).unwrap())
            .unwrap();
        let Value::Array(marker) = &node.fields()[&156] else {
            panic!("landing refusal marker")
        };
        assert_eq!(
            marker[0],
            Value::Uint(1),
            "queued lowering owns the final refusal"
        );
        assert_eq!(
            node.place().unwrap().position.y,
            350_000,
            "queued set-down follows the completed lift down to the actual refusal sample"
        );
        assert_eq!(
            crate::engine::holds_on(after.tree(), carry).unwrap().holds,
            holds.holds
        );
        return;
    }
    if interrupt {
        // Snapshot the durable prefix while the checked candidate has not committed.
        let interrupted = Mem::with(store.0.lock().unwrap().bytes.clone());
        let exact_request = last_request.borrow().clone();
        let original_id = recover(&interrupted.0.lock().unwrap().bytes)
            .unwrap()
            .records
            .iter()
            .filter_map(|record| sim::recorder::read(record).ok())
            .flat_map(|(_, inputs)| inputs)
            .filter_map(|input| match input {
                sim::recorder::Input::Intent { id, .. } => Some(id),
                _ => None,
            })
            .next_back()
            .expect("original accepted intent");
        let request_sequence = Intent::read(&exact_request).unwrap().sequence;
        resume.send(()).unwrap();
        terminal(&lift).unwrap();
        live.stop();
        let restarted = answers::start(world(), rules(), interrupted.clone(), config()).unwrap();
        let (reply, rx) = std::sync::mpsc::channel();
        assert!(restarted.door().arrive(exact_request, reply));
        let outcome = terminal(&rx);
        restarted.stop();
        let rows: Vec<_> = recover(&interrupted.0.lock().unwrap().bytes)
            .unwrap()
            .records
            .iter()
            .filter(|record| !sim::recorder::is_input(record))
            .filter_map(|record| Part::read(record).ok())
            .filter_map(|part| match part.rest.get(&answers::ANSWERED) {
                Some(Value::Array(rows)) => Some(rows.clone()),
                _ => None,
            })
            .flatten()
            .filter_map(|row| match row {
                Value::Map(row)
                    if row.get(&2) == Some(&Value::Uint(request_sequence))
                        && row
                            .get(&3)
                            .and_then(|v| replica::effects::read_id(v).ok())
                            .is_some_and(|id| id.scope() == LINEAGE) =>
                {
                    Some(row)
                }
                _ => None,
            })
            .collect();
        assert_eq!(rows.len(), 1, "one terminal for the interrupted request");
        assert_eq!(
            rows[0].get(&3),
            Some(&original_id.to_value()),
            "replay must answer the original minted request"
        );
        assert_eq!(
            outcome,
            Err("act.interrupted".into()),
            "an accepted recovery request must retain its terminal identity without rerunning the action"
        );
        let after = replay(&interrupted);
        let node = after
            .tree()
            .node(after.tree().handle(carry).unwrap())
            .unwrap();
        assert_eq!(
            node.fields()[&156],
            marker,
            "replay cannot retire old authority"
        );
        assert_eq!(node.place(), pose);
        assert_eq!(crate::engine::holds_on(after.tree(), carry).unwrap(), holds);
        return;
    }
    terminal(&ask(w2(), "activity:leave", Some(carry), BTreeMap::new()))
        .expect("one actual holder leaves before commit");
    let cancelled = replay(&store);
    let node = cancelled
        .tree()
        .node(cancelled.tree().handle(carry).unwrap())
        .unwrap();
    assert_eq!(node.fields()[&156], marker);
    assert_eq!(node.place(), pose);
    let remaining = crate::engine::holds_on(cancelled.tree(), carry).unwrap();
    assert_eq!(
        remaining.holds,
        holds
            .holds
            .iter()
            .filter(|h| h.body == w1())
            .cloned()
            .collect::<Vec<_>>()
    );
    resume.send(()).unwrap();
    assert_eq!(terminal(&lift).unwrap_err(), "carry.lift-cancelled");
    live.stop();
    let after = replay(&store);
    let node = after
        .tree()
        .node(after.tree().handle(carry).unwrap())
        .unwrap();
    assert_eq!(
        node.fields()[&156],
        marker,
        "obsolete callback never retires old authority"
    );
    assert_eq!(node.place(), pose);
    assert_eq!(
        after
            .tree()
            .node(after.tree().handle(plank()).unwrap())
            .unwrap()
            .place(),
        load_pose
    );
    assert_eq!(
        crate::engine::holds_on(after.tree(), carry).unwrap(),
        remaining
    );
    assert!(
        lift.try_iter().all(|f| answers::progress_of(&f).is_some()),
        "exactly one terminal cancellation"
    );
}
