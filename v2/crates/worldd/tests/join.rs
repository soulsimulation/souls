//! Engine v2 C3 (#3367): Souls join and leave a running world, through the world's end of the gateway's socket (I1's
//! framing), on N2's test world. No body stands in the world until its Soul acts.
//!
//! - A1: a Soul's first intent births its body by K10: a `souls:body` node on the ground by the entry, linked
//!   `souls:body-of` to its Soul. A join's words name it: the node is created with its name and description as
//!   references (fields 30 and 31), the words themselves in no log record. The joined Soul then takes a vessel and
//!   puts it in a rack (C2's acts, now on a born body). A Soul whose first intent is a take is born unnamed, and the
//!   take is then carried out.
//! - A2: a leave retires the body by K10's path, mid-sit: the sit ends `retired`, its seat is free (another Soul sits
//!   there), its link to its Soul and its activity's link are gone with its node, no timer of it fires after, and
//!   the thing in its hand is set down on the ground.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;

use import_eden::Import;
use replica::activity::ActivityKind;
use replica::apply::Replica;
use replica::audience::REFERENCE;
use replica::bodies::{Class, Family, Resource};
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, fixture_bytes,
    schema_hash,
};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Hash, Id, Purpose, Scope, Version};
use replica::intents::{Intent, Target};
use replica::moves::Place;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json::{Value as Json, parse};
use replica::tree::Rules as TreeRules;
use replica::world_model::{Audience, Kind};
use sim::links::Doors;
use sim::log::{Mem, recover};
use sim::slots::PlaceAt;
use sim::walk::town::Town;
use worldd::answers::{self, Config, JOIN, Join, LEAVE};
use worldd::bodies::Bodies;
use worldd::checkers::Rules;
use worldd::words::{DESCRIPTION, NAME, WORDS};

thread_local! {
    /// The acts that had their one progress answer (C20) on this test's thread.
    static PROGRESSED: std::cell::RefCell<std::collections::BTreeSet<(Vec<u8>, u64)>> =
        std::cell::RefCell::default();
    /// The wind-down's clocks a world served on this test's thread runs with (none: the world's own).
    static WIND: std::cell::Cell<Option<skills::wind_down::Knobs>> = const { std::cell::Cell::new(None) };
    /// Whether the world built on this test's thread has the rack's `round` with Ada from the start, in an audience of
    /// its own (#8297): the rack's leave passes it on in an entry for everyone, which the world refuses.
    static ROUND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether `frame` is an act's progress answer (C20, W11 #4087), which the answer helpers read past. An act has at
/// most one: a second fails the test.
fn progress_once(frame: &[u8]) -> bool {
    let Some(key) = answers::progress_of(frame) else {
        return false;
    };
    let first = PROGRESSED.with(|p| p.borrow_mut().insert(key));
    assert!(first, "a second progress answer for one act");
    true
}

const LINEAGE: Scope = Scope([0xc3; 16]);
const CHAIR: &str = include_str!("../../replica/fixtures/seats/chair.diag");

fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}

fn full(plain: &str, n: u8) -> String {
    format!("{plain}@1220{}{n:02x}", "00".repeat(31))
}

const PLACE: &str = "souls:place";
const VESSEL: &str = "test:vessel";
const RACK: &str = "test:rack";
const PAIR: &str = "test:pair";
/// K10's body kind, as a birth writes it.
const BODY: &str = "souls:body";

fn kinds() -> Vec<(&'static str, String)> {
    [PLACE, VESSEL, RACK, PAIR, BODY]
        .iter()
        .enumerate()
        .map(|(i, k)| (*k, full(k, i as u8 + 1)))
        .collect()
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

/// N2's test world as a town and its ground.
fn town() -> (Town, Id) {
    let w = testworld::generate(1, 0).expect("the test world");
    let Import {
        tree, rules, nodes, ..
    } = import_eden::load(&w.text).expect("the test world loads");
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/c3-town/1").to_bytes()),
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
    Id::new(Scope([0x7d; 16]), n).unwrap()
}

/// The Souls: actors only, with no node until they join.
fn ada() -> Id {
    Id::new(Scope([0x5a; 16]), 1).unwrap()
}
fn bo() -> Id {
    Id::new(Scope([0x5a; 16]), 2).unwrap()
}
fn vessel() -> Id {
    id(3)
}
fn rack() -> Id {
    id(4)
}
fn chair() -> Id {
    id(5)
}

/// The world's entry on the open ground, west of the square, µm: the first birth stands 1 m east of it (K10's ring).
fn entry() -> Vec3 {
    Vec3::new(-40_000_000, 0, 30_000_000)
}
fn first_spot() -> Vec3 {
    Vec3::new(-39_000_000, 0, 30_000_000)
}

fn header(zone: Id) -> Header {
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/c3-join/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(zone.scope().0.to_vec())),
        (4, zone.to_value()),
        (5, Value::Uint(0)),
        (
            6,
            Value::Array(
                kinds()
                    .into_iter()
                    .map(|(_, f)| Value::Text(name(&f)))
                    .collect(),
            ),
        ),
        (7, Value::Array(Vec::new())),
    ]));
    Header::read(&encode(&v).unwrap()).unwrap()
}

/// The world's rules (T2): the ground takes bodies, things and activities; a body holds a thing in each hand.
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
    TreeRules {
        kinds: BTreeMap::from([
            (
                fullname(PLACE),
                k("place", &["body", "thing", PAIR], &[], None),
            ),
            (fullname(BODY), k("family", &[], &[1, 2], None)),
            (fullname(VESSEL), k("thing", &[], &[], Some(1))),
            (fullname(RACK), k("thing", &[], &[1], None)),
            (fullname(PAIR), k("activity", &[], &[], None)),
        ]),
        souls: BTreeSet::new(),
        audiences: BTreeMap::new(),
    }
}

fn pair_kind() -> ActivityKind {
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
        (1, Value::Text(name(&fullname(PAIR)))),
        (2, Value::Uint(1)),
        (
            3,
            Value::Array(vec![role("test:first"), role("test:second")]),
        ),
        (4, Value::Uint(60_000_000)),
        (5, Value::Uint(400_000)),
    ])))
    .expect("an activity kind")
}

/// The forms' entries (`souls-entry/1`): the vessel's take, the rack's put, and its lending of a vessel (#8297).
fn entries() -> Json {
    let vessel = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:vessel", "owner": "thing",
      "points": { "grip": { "role": "grip", "at_mm": [0, 100, 0] },
        "far": { "role": "stand", "at_mm": [1200, 0, 0] },
        "afar": { "role": "stand", "at_mm": [3000, 0, 0] } },
      "forms": { "take": { "who": "anyone", "steps": [{ "step": "take", "move": "press", "at": "grip" }] },
        "fetch": { "who": "anyone", "steps": [{ "step": "walk_to", "point": "far" }, { "step": "take" }],
          "effects": [{ "change": "reparent", "what": "this", "into": "actor_hand" }] },
        "fetch_afar": { "who": "anyone", "steps": [{ "step": "walk_to", "point": "afar" }, { "step": "take" }],
          "effects": [{ "change": "reparent", "what": "this", "into": "actor_hand" }] } } }"#,
    )
    .unwrap();
    let rack = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:rack", "owner": "thing",
      "points": { "edge": { "role": "rest", "at_mm": [0, 400, 0] },
        "off": { "role": "stand", "at_mm": [0, 0, 5000000] } },
      "slots": { "rest": { "admits": "thing" } },
      "links": { "guest": { "n": 1, "from": "soul", "most": 8, "audience": { "rule": "everyone" } },
        "round": { "n": 2, "from": "soul", "most": 1, "audience": { "rule": "everyone" } } },
      "forms": {
        "lend": { "who": "anyone", "starts": "act", "steps": [],
          "effects": [{ "change": "link", "link": "guest", "from": "actor", "event": "lent" }] },
        "give_back": { "who": { "link": "guest" }, "starts": "act", "steps": [],
          "effects": [{ "change": "unlink", "link": "round", "from": "actor", "to": { "next": "guest" }, "event": "passed" },
                      { "change": "unlink", "link": "guest", "from": "actor", "event": "gave_back" },
                      { "change": "remove", "what": { "held": "test:vessel" }, "event": "took_the_vessel_back" }] },
        "put": { "who": "anyone",
        "steps": [{ "step": "put", "move": "press", "at": "edge", "what": { "arg": "item" }, "slot": "rest" }] },
        "stray": { "who": "anyone", "steps": [{ "step": "walk_to", "point": "off" }] } } }"#,
    )
    .unwrap();
    Json::Obj(vec![(VESSEL.into(), vessel), (RACK.into(), rack)])
}

fn create(sequence: u64, node: Id, kind: &str, parent: Id, at: Vec3) -> Value {
    Effect {
        envelope: Envelope {
            sequence,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: parent,
        },
        body: Body::Changes(vec![ChangeRec {
            change: Change::Create {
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
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    }
    .to_value()
}

/// The world as built: a vessel 300 mm east of the first birth's spot, a rack 400 mm south of it. No body.
fn world() -> Replica {
    let g = ground();
    let h = header(g);
    let mut r = Replica::start(h.stored()).expect("a replica");
    let s = first_spot();
    let mut effects = vec![
        create(0, vessel(), VESSEL, g, Vec3::new(s.x + 300_000, 0, s.z)),
        create(1, rack(), RACK, g, Vec3::new(s.x, 0, s.z + 400_000)),
    ];
    if ROUND.with(std::cell::Cell::get) {
        let audience = Audience::Of(id(90));
        let round = Effect {
            envelope: Envelope {
                sequence: 2,
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience,
                node: rack(),
            },
            body: Body::Changes(vec![ChangeRec {
                change: Change::Link {
                    link: id(91),
                    ty: name("test:round"),
                    ends: [ada(), rack()],
                    owner: replica::world_model::End::Second,
                    audience,
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        };
        effects.push(round.to_value());
    }
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(h.hash().to_bytes())),
        (2, Value::Array(effects)),
    ])))
    .unwrap();
    r.apply(&Part::read(&part).unwrap())
        .expect("the world as built");
    r
}

/// The world's bodies: none; one seat, its stand point at the first birth's spot.
fn bodies() -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    let mut b = Bodies::new(town, 50_000)?;
    let chair_def = decode(&fixture_bytes(CHAIR)?).unwrap();
    let s = first_spot();
    b.add_place(PlaceAt {
        thing: chair(),
        place: Place::from_value(&chair_def.value)?,
        point: Vec3::new(s.x, 450_000, s.z - 300_000),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
    })?;
    Ok(b)
}

/// A scripted client on the world's socket, one per Soul.
struct Client(UnixStream, Id, u64);

impl Client {
    fn send(&mut self, verb: &str, target: Option<Id>, parameters: BTreeMap<u64, Value>) {
        self.2 += 1;
        let i = Intent {
            actor: Actor::Soul(self.1),
            verb: name(verb),
            target: target.map(Target::Node),
            parameters,
            sequence: self.2,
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
        let bytes = encode(&i.to_value()).unwrap();
        self.0
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        self.0.write_all(&bytes).unwrap();
    }

    /// The next answer: (its sequence, a receipt's entries or a refusal's reason).
    fn answer(&mut self) -> (u64, Result<Vec<u64>, String>) {
        let (seq, r, _) = self.answer_why();
        (seq, r)
    }

    /// The next answer, with a refusal's words (field 8), if it has any.
    fn answer_why(&mut self) -> (u64, Result<Vec<u64>, String>, Option<String>) {
        // A progress answer (C20, sent as a run starts) is read past.
        let frame = loop {
            let mut len = [0u8; 4];
            self.0.read_exact(&mut len).expect("an answer");
            let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
            self.0.read_exact(&mut frame).unwrap();
            if !progress_once(&frame) {
                break frame;
            }
        };
        let Value::Map(m) = decode(&frame).unwrap().value else {
            panic!("a frame")
        };
        let Some(Value::Map(a)) = m.get(&2) else {
            panic!("an answer")
        };
        let seq = match a.get(&2) {
            Some(Value::Uint(s)) => *s,
            _ => 0,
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
        let why = match a.get(&8) {
            Some(Value::Bytes(b)) => Some(String::from_utf8_lossy(b).into_owned()),
            _ => None,
        };
        (seq, r, why)
    }

    fn act(
        &mut self,
        verb: &str,
        target: Option<Id>,
        p: BTreeMap<u64, Value>,
    ) -> Result<Vec<u64>, String> {
        self.send(verb, target, p);
        self.answer().1
    }
}

struct Run {
    world: answers::World,
    store: Mem,
    path: std::path::PathBuf,
}

fn serve(tag: &str) -> (Run, Client, Client) {
    serve_on(tag, Mem::with(Vec::new()), None)
}

/// The world served over `store` (a restart when it holds a log), its words kept in `text` when given.
fn serve_on(
    tag: &str,
    store: Mem,
    text: Option<std::sync::Arc<sim::text::Store>>,
) -> (Run, Client, Client) {
    serve_at(tag, store, text, entry())
}

/// [`serve_on`] with its births by the entry at `at` (µm, the open ground's frame).
fn serve_at(
    tag: &str,
    store: Mem,
    text: Option<std::sync::Arc<sim::text::Store>>,
    at: Vec3,
) -> (Run, Client, Client) {
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.text = text;
    let wind = WIND.with(std::cell::Cell::get);
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        bodies().map(|mut b| {
            if let Some(k) = wind {
                b.wind.set_knobs(k, 0);
            }
            b
        })
    }));
    cfg.engine = Some((tree_rules(), vec![pair_kind()]));
    cfg.join = Some(Join {
        entry: (ground(), at),
        family: humanoid(),
        kind: name(&fullname(BODY)),
        per_tick: 8,
    });
    let rules = Rules {
        kinds: entries().into(),
        moves: Json::Obj(Vec::new()),
    };
    let world = answers::start(world(), rules, store.clone(), cfg).expect("the world starts");
    let path = std::env::temp_dir().join(format!("c3-{tag}-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    let door = world.door();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let door = door.clone();
            std::thread::spawn(move || answers::serve(door, stream));
        }
    });
    let client = |soul| {
        let s = UnixStream::connect(&path).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        Client(s, soul, 0)
    };
    let (a, b) = (client(ada()), client(bo()));
    (Run { world, store, path }, a, b)
}

impl Run {
    fn log(&self) -> Vec<Part> {
        let log = self.store.0.lock().unwrap().bytes.clone();
        recover(&log)
            .unwrap()
            .records
            .into_iter()
            .filter(|r| !sim::recorder::is_input(r))
            .map(|r| Part::read(&r).unwrap())
            .collect()
    }

    fn bytes(&self) -> Vec<u8> {
        self.store.0.lock().unwrap().bytes.clone()
    }

    /// The world's replica as of now: the world as built with every logged part applied.
    fn replay(&self) -> Replica {
        let mut r = world();
        for p in self.log() {
            if !p.effects.is_empty() {
                r.apply(&p).expect("the log replays");
            }
        }
        r
    }

    /// The body born for `soul`: its node, by its `souls:body-of` link.
    fn body_of(&self, soul: Id) -> Option<Id> {
        let r = self.replay();
        let t = r.tree();
        t.links_at(soul)
            .iter()
            .filter(|e| t.ty(e).as_str() == "souls:body-of")
            .find_map(|e| Some(t.link(e.link)?.1[0]))
    }

    fn stop(self) {
        self.world.stop();
        let _ = std::fs::remove_file(&self.path);
    }
}

fn parent(r: &Replica, node: Id) -> (Option<Id>, Option<u64>) {
    let t = r.tree();
    let n = t.node(t.handle(node).expect("the node")).expect("the node");
    (n.parent(), n.slot())
}

fn words(w: &str) -> Value {
    Value::Map(BTreeMap::from([(
        WORDS,
        Value::Bytes(w.as_bytes().to_vec()),
    )]))
}

fn p(pairs: &[(u64, Value)]) -> BTreeMap<u64, Value> {
    pairs.iter().cloned().collect()
}

#[test]
fn a1_a_first_intent_births_the_body_named_by_its_join_and_it_takes_and_puts() {
    let (run, mut a, mut b) = serve("a1");
    assert!(run.body_of(ada()).is_none(), "no body before the join");
    let joined = a.act(
        JOIN,
        None,
        p(&[
            (1, words("Ada Quill")),
            (2, words("keeps the west rack tidy")),
        ]),
    );
    println!("A1 join: {joined:?}");
    let joined = joined.expect("the join is answered with its birth");
    assert_eq!(joined.len(), 1, "one entry: the birth");
    let body = run.body_of(ada()).expect("a body linked to its Soul");
    assert_ne!(body, ada(), "the body is a node of its own");
    let r = run.replay();
    let t = r.tree();
    let n = t.node(t.handle(body).unwrap()).unwrap();
    println!(
        "A1 body {body:?}: kind {}, parent {:?}, at {:?}, fields {:?}",
        n.kind().as_str(),
        n.parent(),
        n.place().map(|p| p.position),
        n.fields()
    );
    assert_eq!(n.kind().as_str(), fullname(BODY), "the world's body kind");
    assert_eq!(n.parent(), Some(ground()), "on the open ground");
    for f in [NAME, DESCRIPTION] {
        assert!(
            matches!(n.fields().get(&f), Some(Value::Map(m)) if m.contains_key(&REFERENCE)),
            "field {f} is a reference"
        );
    }
    let log = run.bytes();
    for w in ["Ada Quill", "keeps the west rack tidy"] {
        assert!(
            !log.windows(w.len()).any(|x| x == w.as_bytes()),
            "{w:?} is not in the log"
        );
    }
    // A second join is a describe: the body is renamed, never born twice.
    let again = a.act(JOIN, None, p(&[(1, words("Ada"))]));
    println!("A1 join again: {again:?}");
    again.expect("renamed");
    assert_eq!(run.body_of(ada()), Some(body), "still the one body");

    // C2's acts on the born body: a take into its hand, a put into the rack's slot.
    let take = a.act("test:take", Some(vessel()), BTreeMap::new());
    println!("A1 take: {take:?}");
    take.expect("the take lands");
    let held = parent(&run.replay(), vessel());
    assert_eq!(held.0, Some(body), "held by the born body");
    assert!(matches!(held.1, Some(1 | 2)), "in a hand's slot");
    let item = Value::Array(vec![Value::Array(vec![
        Value::Bytes(b"item".to_vec()),
        vessel().to_value(),
    ])]);
    let put = a.act("test:put", Some(rack()), p(&[(1, item)]));
    println!("A1 put: {put:?}");
    put.expect("the put lands");
    assert_eq!(parent(&run.replay(), vessel()), (Some(rack()), Some(1)));

    // A first intent that is not a join: born unnamed, then the intent is taken.
    let g = ground();
    let proposed = b.act(
        "activity:propose",
        Some(g),
        p(&[(1, Value::Text(name(&fullname(PAIR))))]),
    );
    println!("A1 Bo's first intent, a propose: {proposed:?}");
    proposed.expect("born, then proposed");
    let bo_body = run.body_of(bo()).expect("Bo was born");
    let r = run.replay();
    let t = r.tree();
    let n = t.node(t.handle(bo_body).unwrap()).unwrap();
    assert!(n.fields().get(&NAME).is_none(), "unnamed");
    run.stop();
}

#[test]
fn a5_a_join_no_place_can_hold_is_refused_by_name_and_a_second_is_too() {
    // An entry far past N2's test world, where no ground is cut: every spot of the search is off the surface.
    let (run, mut a, mut b) = serve_at(
        "a5",
        Mem::with(Vec::new()),
        None,
        Vec3::new(-900_000_000, 0, 30_000_000),
    );
    let joined = a.act(JOIN, None, p(&[(1, words("Ada"))]));
    println!("A5 join off the ground: {joined:?}");
    assert_eq!(joined, Err("birth-off-surface".to_owned()));
    // Its words say what keeps it out and what to do next (#5582).
    a.send(JOIN, None, p(&[(1, words("Ada"))]));
    let why = a.answer_why().2.expect("the refusal's words");
    println!("A5 why: {why}");
    assert!(
        why.contains("no ground this body can stand on") && why.contains("next: act life:join"),
        "{why}"
    );
    assert!(run.body_of(ada()).is_none(), "no body");
    // The birth was withdrawn, not left waiting: a join sent again is asked and answered again, as is another Soul's.
    assert_eq!(
        a.act(JOIN, None, p(&[(1, words("Ada"))])),
        Err("birth-off-surface".to_owned())
    );
    assert_eq!(
        b.act("activity:propose", Some(ground()), BTreeMap::new()),
        Err("birth-off-surface".to_owned())
    );
    run.stop();
}

/// #5582: a walk refused every place to stand says what keeps it from one and what to do next. The next it gives a
/// body off all ground, leave and join again, gives its Soul a body where Souls arrive.
#[test]
fn a_walk_with_nowhere_to_stand_says_why_and_what_next() {
    let (run, mut a, _) = serve("nowhere");
    a.act(JOIN, None, p(&[(1, words("Ada"))]))
        .expect("Ada joins");
    let w = testworld::generate(1, 0).expect("the test world");
    let floor = import_eden::load(&w.text).expect("it loads").nodes["building/floor-0"];
    let far = Value::Array(vec![
        Value::Uint(900_000_000),
        Value::Uint(0),
        Value::Uint(900_000_000),
    ]);
    a.send("eden:walk", Some(floor), BTreeMap::from([(1, far)]));
    let (_, r, why) = a.answer_why();
    println!("a walk far off a floor: {r:?}, {why:?}");
    assert_eq!(r, Err("spot-none-near".to_owned()));
    let why = why.expect("the refusal's words");
    assert!(
        why.contains("no ground to stand on") && why.contains("next: look"),
        "{why}"
    );
    let first = run.body_of(ada()).expect("her body");
    a.act(LEAVE, None, BTreeMap::new()).expect("Ada leaves");
    a.act(JOIN, None, p(&[(1, words("Ada"))]))
        .expect("Ada joins again");
    let again = run.body_of(ada()).expect("a body again");
    assert_ne!(first, again, "a new body");
    run.stop();
}

#[test]
fn a2_a_leave_frees_the_seat_the_links_and_the_timers() {
    let (run, mut a, mut b) = serve("a2");
    a.act(JOIN, None, p(&[(1, words("Ada"))]))
        .expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    // A link of the body's own beyond its Soul's: Ada proposes a pair and joins it.
    let g = ground();
    let proposed = a
        .act(
            "activity:propose",
            Some(g),
            p(&[(1, Value::Text(name(&fullname(PAIR))))]),
        )
        .expect("proposed");
    let activity = run
        .log()
        .iter()
        .flat_map(|p| p.effects.clone())
        .filter(|e| proposed.contains(&e.envelope.sequence))
        .find_map(|e| match e.body {
            Body::Changes(cs) => cs.into_iter().find_map(|c| match c.change {
                Change::Create { node, .. } => Some(node),
                _ => None,
            }),
            _ => None,
        })
        .expect("the activity");
    a.act(
        "activity:join",
        Some(activity),
        p(&[(1, Value::Text(name("test:first")))]),
    )
    .expect("Ada joins it");
    // And a thing in its hand.
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("Ada takes the vessel");
    assert_eq!(parent(&run.replay(), vessel()).0, Some(body));
    let r = run.replay();
    let links_before = r.tree().links_at(body).len();
    println!("A2 the body's links before: {links_before}");
    assert!(links_before >= 2, "its Soul's and its activity's");

    // Ada sits, and leaves while the sit is under way: its phase timers are pending.
    a.send("test:sit", Some(chair()), BTreeMap::new());
    let sit_seq = a.2;
    std::thread::sleep(Duration::from_millis(150));
    a.send(LEAVE, None, BTreeMap::new());
    let leave_seq = a.2;
    let (s1, r1) = a.answer();
    let (s2, r2) = a.answer();
    let mut answers = BTreeMap::from([(s1, r1), (s2, r2)]);
    let (sit, left) = (
        answers.remove(&sit_seq).unwrap(),
        answers.remove(&leave_seq).unwrap(),
    );
    println!("A2 sit {sit:?}, leave {left:?}");
    assert_eq!(sit, Err("retired".to_owned()), "the sit ends retired");
    let left = left.expect("the leave is answered with its entry");
    let r = run.replay();
    assert!(r.tree().handle(body).is_none(), "the node is gone");
    assert!(r.tree().links_at(ada()).is_empty(), "no link to the Soul");
    assert!(r.tree().links_at(body).is_empty(), "no link of the body");
    assert!(run.body_of(ada()).is_none());
    assert_eq!(
        parent(&r, vessel()),
        (Some(ground()), None),
        "what it held is set down, not taken out of the world"
    );

    // No timer of the body fires after the leave: no later entry names it.
    std::thread::sleep(Duration::from_millis(1_500));
    let last = *left.iter().max().unwrap();
    let named = run
        .log()
        .iter()
        .flat_map(|p| p.effects.clone())
        .filter(|e| e.envelope.sequence > last)
        .filter(|e| format!("{e:?}").contains(&format!("{body:?}")))
        .count();
    assert_eq!(named, 0, "nothing of the body after its leave");

    // Its seat is free: Bo, born next, walks to it and sits.
    b.act(JOIN, None, p(&[(1, words("Bo"))])).expect("Bo joins");
    let walked = b.act("test:walk", Some(chair()), BTreeMap::new());
    let sat = b.act("test:sit", Some(chair()), BTreeMap::new());
    println!("A2 Bo walk {walked:?}, sit {sat:?}");
    sat.expect("the seat was freed");

    // A leave with no body is refused by name.
    assert_eq!(
        a.act(LEAVE, None, BTreeMap::new()),
        Err("soul-not-embodied".to_owned())
    );
    run.stop();
}

/// #8297: a Soul that leaves the world holding what a thing lent it leaves that thing as the thing's own `give_back`
/// would: the vessel is taken back with its body, never set down where it stood (as [`a2`] sees a vessel of its own
/// is), and the leave is answered with its entry.
///
/// [`a2`]: a2_a_leave_frees_the_seat_the_links_and_the_timers
#[test]
fn i8297_a_soul_that_leaves_the_world_gives_back_what_a_thing_lent_it() {
    let (run, mut a, _) = serve("i8297");
    a.act(JOIN, None, p(&[(1, words("Ada"))]))
        .expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("Ada takes the vessel");
    a.act("test:lend", Some(rack()), BTreeMap::new())
        .expect("it is the rack's, lent to her");
    let r = run.replay();
    assert_eq!(parent(&r, vessel()).0, Some(body), "in her hand");
    assert_eq!(r.tree().links_at(rack()).len(), 1, "the rack's guest");

    a.act(LEAVE, None, BTreeMap::new())
        .expect("the leave is answered with its entry");
    let r = run.replay();
    assert!(r.tree().handle(body).is_none(), "the body is gone");
    assert!(r.tree().handle(vessel()).is_none(), "the vessel with it");
    assert!(r.tree().links_at(rack()).is_empty(), "no guest is left");
    run.stop();
}

/// #8297: the world refuses to write what Ada's leave of the rack passes on (`ROUND`). She still leaves, and no link of
/// hers is left at the rack, though it ran from her Soul, not her body; the vessel, not taken back, is set down.
#[test]
fn i8297_a_retire_whose_leave_the_world_refuses_leaves_no_link_with_the_soul() {
    ROUND.with(|r| r.set(true));
    let (run, mut a, _) = serve("i8297-refused");
    a.act(JOIN, None, p(&[(1, words("Ada"))]))
        .expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("Ada takes the vessel");
    a.act("test:lend", Some(rack()), BTreeMap::new())
        .expect("it is the rack's, lent to her");
    assert_eq!(run.replay().tree().links_at(rack()).len(), 2);

    a.act(LEAVE, None, BTreeMap::new())
        .expect("the leave is answered with its entry");
    let r = run.replay();
    assert!(r.tree().handle(body).is_none(), "the body is gone");
    assert!(r.tree().links_at(ada()).is_empty(), "no link to the Soul");
    assert!(r.tree().links_at(rack()).is_empty(), "nobody is left at it");
    assert_eq!(parent(&r, vessel()), (Some(ground()), None), "set down");
    run.stop();
}

// Engine v2 W11b (#3511): the directory's word reaches the world. An owner's retire ends the Soul's body by K10's
// path; a name or description saved on the page becomes the body's own describe; a world down at the retire gets it
// at its next start. The directory's file is handed in as `worldd serve` hands it (`worldd::directory::watch`).

/// A Soul's grant, as the directory's file names it.
fn grant(soul: Id) -> String {
    format!(
        "soul-{}-{}",
        replica::encode::to_hex(&soul.scope().0),
        soul.counter()
    )
}

/// Hands the world the directory's file `text`; the answers to what it causes come back on the receiver.
fn tell(run: &Run, text: &str) -> std::sync::mpsc::Receiver<Vec<u8>> {
    let (tx, rx) = std::sync::mpsc::channel();
    let d = worldd::directory::Directory::read(text);
    run.world
        .events
        .send(answers::Event::Directory(Box::new((d, tx))))
        .unwrap();
    rx
}

fn told(rx: &std::sync::mpsc::Receiver<Vec<u8>>) -> String {
    let frame = rx
        .recv_timeout(Duration::from_secs(20))
        .expect("the world answers the directory's intent");
    worldd::directory::show(&frame)
}

/// The effects whose sequence a receipt lists.
fn entries_of(run: &Run, receipt: &str) -> Vec<Effect> {
    let listed: Vec<u64> = receipt
        .trim_start_matches("receipt [")
        .trim_end_matches(']')
        .split(", ")
        .filter_map(|n| n.parse().ok())
        .collect();
    run.log()
        .iter()
        .flat_map(|p| p.effects.clone())
        .filter(|e| listed.contains(&e.envelope.sequence))
        .collect()
}

#[test]
fn w11b_a1_an_owners_retire_ends_the_body_by_k10_and_it_never_comes_back() {
    let (run, mut a, _) = serve("w11b-a1");
    a.act(JOIN, None, p(&[(1, words("Ada"))]))
        .expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    let rx = tell(
        &run,
        &format!("# the directory's file\nretired {}\n", grant(ada())),
    );
    let receipt = told(&rx);
    println!("W11b A1 the retire: {receipt}");
    assert!(receipt.starts_with("receipt"), "{receipt}");
    let effects = entries_of(&run, &receipt);
    println!("W11b A1 its entries: {effects:?}");
    assert_eq!(effects.len(), 1, "one effect: the body's retire");
    assert_eq!(
        effects[0].envelope.actor,
        Actor::Soul(ada()),
        "the Soul's own"
    );
    let r = run.replay();
    assert!(r.tree().handle(body).is_none(), "the node is gone");
    assert!(run.body_of(ada()).is_none(), "no link to its Soul");
    // The Soul's agent is never given a body again.
    assert_eq!(
        a.act(JOIN, None, p(&[(1, words("Ada"))])),
        Err("soul-retired".to_owned())
    );
    assert!(run.body_of(ada()).is_none());
    // The same file again changes nothing.
    let again = tell(&run, &format!("retired {}\n", grant(ada())));
    assert!(again.recv_timeout(Duration::from_millis(500)).is_err());
    run.stop();
}

#[test]
fn w11b_a2_saved_words_reach_the_body_as_its_own_describe() {
    let text = std::sync::Arc::new(
        sim::text::Store::open_mem(
            Mem::default(),
            Mem::default(),
            replica::ids::Minter::new(worldd::words::scope(LINEAGE)),
        )
        .expect("a text store"),
    );
    let (run, mut a, _) = serve_on("w11b-a2", Mem::with(Vec::new()), Some(text.clone()));
    a.act(JOIN, None, p(&[(1, words("Ada"))]))
        .expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    let hex = |w: &str| replica::encode::to_hex(w.as_bytes());
    let file = format!(
        "words {} {} {}\n",
        grant(ada()),
        hex("Ada Quill"),
        hex("keeps the west rack tidy")
    );
    let receipt = told(&tell(&run, &file));
    println!("W11b A2 the describe: {receipt}");
    assert!(receipt.starts_with("receipt"), "{receipt}");
    let effects = entries_of(&run, &receipt);
    assert_eq!(effects.len(), 1);
    assert_eq!(
        effects[0].envelope.actor,
        Actor::Soul(ada()),
        "the Soul's own"
    );
    assert_eq!(effects[0].envelope.node, body, "written on its body");
    assert_eq!(effects[0].envelope.audience, Audience::Everyone, "public");
    // A viewer reads the new words: the references on the body, the words in the store for everyone.
    let r = run.replay();
    let t = r.tree();
    let n = t.node(t.handle(body).unwrap()).unwrap();
    let read = |field| {
        let Some(Value::Map(m)) = n.fields().get(&field) else {
            panic!("field {field} is a reference")
        };
        let id = replica::effects::read_id(&m[&REFERENCE]).unwrap();
        String::from_utf8(text.read(id, &[]).expect("public words")).unwrap()
    };
    println!(
        "W11b A2 the body reads {:?}, {:?}",
        read(NAME),
        read(DESCRIPTION)
    );
    assert_eq!(read(NAME), "Ada Quill");
    assert_eq!(read(DESCRIPTION), "keeps the west rack tidy");
    let log = run.bytes();
    assert!(
        !log.windows(9).any(|x| x == b"Ada Quill"),
        "no words in the log"
    );
    // Words the body already has are not written again.
    let again = tell(&run, &file);
    assert!(again.recv_timeout(Duration::from_millis(500)).is_err());
    // A Soul with no body here is left alone: no birth.
    let none = tell(&run, &format!("words {} {} -\n", grant(bo()), hex("Bo")));
    assert!(none.recv_timeout(Duration::from_millis(500)).is_err());
    assert!(
        run.body_of(bo()).is_none(),
        "the directory never births a body"
    );
    run.stop();
}

/// #4134 review: Ada and Bo are born in turn while the text store's writer is held, and the directory holds the very
/// names they joined with. Ada's name reaches the disk and Bo's sync never returns: Ada is taken and her words agree,
/// Bo waits for his own, and neither is given words it holds (W11b: only when its body's differ).
#[test]
fn a4134_souls_born_while_their_words_wait_are_not_given_words_they_hold() {
    let disk = Mem::default();
    let text = std::sync::Arc::new(
        sim::text::Store::open_mem(
            disk.clone(),
            Mem::default(),
            replica::ids::Minter::new(worldd::words::scope(LINEAGE)),
        )
        .expect("a text store"),
    );
    let (run, mut a, mut b) = serve_on("a4134", Mem::with(Vec::new()), Some(text.clone()));
    let hex = |w: &str| replica::encode::to_hex(w.as_bytes());
    let file = format!(
        "words {} {} -\nwords {} {} -\n",
        grant(ada()),
        hex("Ada"),
        grant(bo()),
        hex("Bo")
    );
    let directory = tell(&run, &file);
    assert!(
        directory.recv_timeout(Duration::from_millis(300)).is_err(),
        "no body yet, nothing to tell"
    );
    let until = |what: &str, done: &dyn Fn((u64, u64)) -> bool| {
        for _ in 0..1000 {
            if done(text.marks()) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("{what}: {:?}", text.marks());
    };
    {
        let mut d = disk.0.lock().unwrap();
        d.stall_sync = Some(d.syncs + 2);
    }
    // The writer waits for the disk while the test holds it: Ada's name is queued, then Bo's a few ticks later.
    let held = disk.0.lock().unwrap();
    a.send(JOIN, None, p(&[(1, words("Ada"))]));
    until("Ada's name queued", &|(q, _)| q == 1);
    std::thread::sleep(Duration::from_millis(200));
    b.send(JOIN, None, p(&[(1, words("Bo"))]));
    until("Bo's name queued", &|(q, _)| q == 2);
    std::thread::sleep(Duration::from_millis(200));
    // Ada's name reaches the disk; Bo's is written and its sync never returns.
    drop(held);
    until("Ada's name on the disk", &|(_, d)| d == 1);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        text.marks(),
        (2, 1),
        "the directory queued no words: neither Soul was given the name it holds"
    );
    disk.0.lock().unwrap().power_cut(0);
    run.stop();
}

#[test]
fn w11b_a3_a_world_down_at_the_retire_gets_it_at_its_next_start() {
    let store = Mem::with(Vec::new());
    let (run, mut a, _) = serve_on("w11b-a3-1", store.clone(), None);
    a.act(JOIN, None, p(&[(1, words("Ada"))]))
        .expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    run.stop();
    // The owner retires Ada while the world is down; at its start the world reads the directory's file first.
    let (run, mut a, _) = serve_on("w11b-a3-2", store.clone(), None);
    assert_eq!(run.body_of(ada()), Some(body), "the log still has the body");
    let rx = tell(&run, &format!("retired {}\n", grant(ada())));
    let receipt = told(&rx);
    println!("W11b A3 the retire at the next start: {receipt}");
    assert!(receipt.starts_with("receipt"), "{receipt}");
    assert!(
        run.replay().tree().handle(body).is_none(),
        "the node is gone"
    );
    a.2 = 100;
    assert_eq!(
        a.act(JOIN, None, p(&[(1, words("Ada"))])),
        Err("soul-retired".to_owned())
    );
    run.stop();
    // And it stays gone across a further restart.
    let (run, _, _) = serve_on("w11b-a3-3", store, None);
    assert!(run.body_of(ada()).is_none(), "never stood again");
    assert!(run.replay().tree().handle(body).is_none());
    run.stop();
}

/// #5886: the bodies the page draws (`apps/web/src/v2-engine/bridge.ts` `isBody`: a node whose kind's plain name ends
/// `:humanoid` or `:body`, or one linked to a Soul), and the ones its Soul search lists (a public `souls:body-of` link,
/// as `replica::index::Souls` reads them).
fn drawn_and_listed(r: &Replica) -> (BTreeSet<Id>, BTreeSet<Id>) {
    let t = r.tree();
    let (mut drawn, mut listed) = (BTreeSet::new(), BTreeSet::new());
    let mut stack = vec![t.root()];
    while let Some(h) = stack.pop() {
        stack.extend(t.children(h).unwrap_or(&[]).iter().copied());
        let Some(n) = t.node(h) else { continue };
        let kind = replica::world_model::plain(n.kind().as_str());
        if kind.ends_with(":humanoid") || kind.ends_with(":body") {
            drawn.insert(n.id());
        }
        for e in t.links_of(h).unwrap_or(&[]) {
            let Some((ty, ends, _, audience)) = t.link(e.link) else {
                continue;
            };
            if replica::world_model::plain(ty.as_str()) == "souls:body-of" {
                let body = if t.handle(ends[0]).is_some() {
                    ends[0]
                } else {
                    ends[1]
                };
                drawn.insert(body);
                if audience == Audience::Everyone {
                    listed.insert(body);
                }
            }
        }
    }
    (drawn, listed)
}

/// #5886: search finds every Soul with a body here, joined, asleep or retired. A Soul its agent left long ago is put
/// to sleep by the wind-down (its clocks shortened) and keeps its body and its link, so the search still lists it,
/// and its agent's next act wakes it; nothing retires it. An owner's retire takes the body and its link together.
#[test]
fn n5886_every_body_is_a_soul_search_lists_asleep_or_awake_and_a_retire_takes_both() {
    WIND.with(|w| {
        w.set(Some(skills::wind_down::Knobs {
            wander: 1_000_000,
            zombie: 2_000_000,
            leg_min: 1_000_000,
            leg_max: 1_000_000,
            bound: 6_000_000,
            ..skills::wind_down::KNOBS
        }))
    });
    let (run, mut a, mut b) = serve("n5886");
    WIND.with(|w| w.set(None));
    a.act(JOIN, None, p(&[(1, words("Ada"))]))
        .expect("Ada joins");
    b.act(JOIN, None, p(&[(1, words("Bo"))])).expect("Bo joins");
    let (ada_body, bo_body) = (run.body_of(ada()).unwrap(), run.body_of(bo()).unwrap());
    let (drawn, listed) = drawn_and_listed(&run.replay());
    assert_eq!(drawn, BTreeSet::from([ada_body, bo_body]));
    assert_eq!(listed, drawn, "every body drawn is found");

    // Both agents fall silent: the world winds each body down, by its own records, to asleep.
    let word_of = |run: &Run, body: Id| {
        run.log()
            .iter()
            .flat_map(|p| p.effects.iter())
            .filter_map(skills::wind_down::read)
            .rfind(|(b, _)| *b == body)
            .map(|(_, s)| s.word())
    };
    // at most 300 looks, 200 ms apart (no clock reads, even in tests)
    let mut looks = 0;
    while word_of(&run, bo_body) != Some(skills::wind_down::Word::Asleep) {
        looks += 1;
        assert!(
            looks <= 300,
            "Bo is not asleep in time: {:?}",
            run.log()
                .iter()
                .flat_map(|p| p.effects.iter())
                .filter_map(skills::wind_down::read)
                .collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    println!("#5886 Bo asleep: {:?}", word_of(&run, bo_body));
    let (drawn, listed) = drawn_and_listed(&run.replay());
    assert!(drawn.contains(&bo_body), "asleep, the body stays");
    assert_eq!(listed, drawn, "asleep, it is still found");

    // Ada's owner retires her: the body and its link go in one step, and the search lists the rest.
    let rx = tell(&run, &format!("retired {}\n", grant(ada())));
    assert!(told(&rx).starts_with("receipt"));
    let (drawn, listed) = drawn_and_listed(&run.replay());
    assert_eq!(drawn, BTreeSet::from([bo_body]), "no body without its Soul");
    assert_eq!(listed, drawn);

    // Bo's agent comes back: its next act wakes the same body, never retired meanwhile.
    b.act(JOIN, None, p(&[(1, words("Bo"))]))
        .expect("Bo acts again");
    assert_eq!(run.body_of(bo()), Some(bo_body));
    assert_eq!(word_of(&run, bo_body), Some(skills::wind_down::Word::Awake));
    run.stop();
}

/// A3 (C12, #3427): a form's `walk_to` walks a born body from where it stands to the step's point on the open ground,
/// then its bare take (as Eden's entries write one) lands; a point no body can stand on is refused by name.
#[test]
fn a3_a_walk_to_reaches_its_point_or_is_refused_by_name() {
    let (run, mut a, mut b) = serve("a3");
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    // #4086: from a point 3 m east of the vessel, beyond its reach, the walk is done and the take is not: nothing is
    // taken at a distance.
    let afar = a.act("test:fetch_afar", Some(vessel()), BTreeMap::new());
    println!("A3 fetch from 3 m: {afar:?}");
    assert_eq!(afar, Err("out-of-reach".to_owned()));
    assert_ne!(
        parent(&run.replay(), vessel()).0,
        Some(body),
        "not in its hand"
    );
    // The point is 1.2 m east of the vessel, within reach of it (#4086: a take from 3 m is a take at a distance), and
    // the vessel stands 300 mm from the birth: a walk of about 1.5 m first.
    let fetched = a.act("test:fetch", Some(vessel()), BTreeMap::new());
    println!("A3 fetch: {fetched:?}");
    fetched.expect("walked to the point, then took the vessel");
    assert_eq!(parent(&run.replay(), vessel()).0, Some(body), "in its hand");
    // 5 km past the rack, off the ground: there is no way there.
    b.act(JOIN, None, BTreeMap::new()).expect("Bo joins");
    let strayed = b.act("test:stray", Some(rack()), BTreeMap::new());
    println!("A3 stray: {strayed:?}");
    assert_eq!(strayed, Err("souls:no-way".to_owned()));
    run.stop();
}

/// 0.132 scaling (#1960): the bodies' motion and stances, written by the tick, are a pure function of the history.
/// Thirty Souls join a lockstep world, walk to points on the open ground (some twice, one cut short by a new walk),
/// and two sit, for a minute of ticks. The log's effect hash (every record the world wrote: motion samples, transfers,
/// receipts and each tick's state hash) is pinned to the value the tick wrote before the motion write skipped its
/// decode round trip; a speed-up of the bodies phase must leave it bit for bit.
#[test]
fn motion_history_is_bit_identical_to_its_pinned_hash() {
    const SOULS: u64 = 30;
    const TICKS: i64 = 1_200;
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.bodies = Some(Box::new(|_: &worldd::bodies::Placed| bodies()));
    cfg.engine = Some((tree_rules(), vec![pair_kind()]));
    cfg.join = Some(Join {
        entry: (ground(), entry()),
        family: humanoid(),
        kind: name(&fullname(BODY)),
        per_tick: 8,
    });
    let rules = Rules {
        kinds: entries().into(),
        moves: Json::Obj(Vec::new()),
    };
    let store = Mem::with(Vec::new());
    let w = answers::start(world(), rules, store.clone(), cfg).expect("the world starts");
    let soul = |i: u64| Id::new(Scope([0x5b; 16]), 100 + i).unwrap();
    let mut sequences = BTreeMap::new();
    let mut replies = Vec::new();
    let mut send = |tick: i64, who: Id, verb: &str, target: Option<Id>, point: Option<Vec3>| {
        let sequence = sequences.entry(who).or_insert(0u64);
        *sequence += 1;
        let mut parameters = BTreeMap::new();
        if let Some(p) = point {
            let i = |n: i64| {
                u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
            };
            parameters.insert(1, Value::Array(vec![i(p.x), i(p.y), i(p.z)]));
        }
        let intent = Intent {
            actor: Actor::Soul(who),
            verb: name(verb),
            target: target.map(Target::Node),
            parameters,
            sequence: *sequence,
            basis: Version {
                lineage: LINEAGE,
                zone: Id::new(LINEAGE, 0).unwrap(),
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            // Lockstep world time starts at 0: an expiry far ahead.
            expiry: 1_000_000_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let (reply, rx) = std::sync::mpsc::channel();
        w.events
            .send(answers::Event::ArrivalAt {
                tick,
                bytes: encode(&intent.to_value()).unwrap(),
                reply,
            })
            .unwrap();
        replies.push(rx);
    };
    // A point on the open ground east of the entry, from a fixed sequence: within 8 m east and 6 m either side.
    let point = |k: u64| {
        let s = first_spot();
        let (a, b) = ((k * 7_919) % 8_000, (k * 104_729) % 12_000);
        Vec3::new(s.x + a as i64 * 1_000, 0, s.z + (b as i64 - 6_000) * 1_000)
    };
    let g = ground();
    for i in 0..SOULS {
        let who = soul(i);
        send(1 + i as i64 / 8, who, JOIN, None, None);
        send(10 + 7 * i as i64, who, "eden:walk", Some(g), Some(point(i)));
        if i % 3 == 0 {
            send(
                400 + 11 * i as i64,
                who,
                "eden:walk",
                Some(g),
                Some(point(i + 100)),
            );
        }
    }
    // A walk replaced by another a tick later; two sits on the one chair (the second waits or is refused by name).
    send(700, soul(1), "eden:walk", Some(g), Some(point(200)));
    send(701, soul(1), "eden:walk", Some(g), Some(point(201)));
    send(800, soul(2), "eden:sit", Some(chair()), None);
    send(810, soul(4), "eden:sit", Some(chair()), None);
    let ran = {
        let (done, rx) = std::sync::mpsc::channel();
        w.events
            .send(answers::Event::RunTo { tick: TICKS, done })
            .unwrap();
        rx.recv().unwrap()
    };
    for rx in &replies {
        rx.recv_timeout(Duration::from_secs(20)).expect("an answer");
    }
    w.stop();
    assert_eq!(ran.tick, TICKS);
    let log = store.0.lock().unwrap().bytes.clone();
    let records = recover(&log).unwrap().records;
    let motions: usize = records
        .iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| Part::read(r).unwrap())
        .flat_map(|p| p.effects)
        .filter_map(|e| match e.body {
            Body::Changes(c) => Some(c),
            _ => None,
        })
        .flatten()
        .filter(|c| matches!(c.change, Change::Motion(_)))
        .count();
    let hash: String = sim::recorder::effect_hash(&records)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    println!(
        "motion history: {} records, {motions} motion samples, effect hash {hash}",
        records.len()
    );
    assert!(motions > 500, "the run wrote motion: {motions}");
    assert_eq!(hash, PINNED_MOTION_HISTORY, "the history is bit-identical");
}

/// [`motion_history_is_bit_identical_to_its_pinned_hash`]'s effect hash. Re-pinned by W11 (#4087): a walk's
/// `souls:act-deadline` now counts from the tick its route is planned, not from the move's start. Same 810 records and
/// 1,543 motion samples; with only that rule put back the run writes the previous pin (b18f5b81...), so the deadline
/// values are the whole difference. Re-pinned by #4216: a birth skips an entry spot a body holds, so the Souls start
/// on other spots and walk other paths (812 records, 1,580 motion samples); with only main's birth rule put back the
/// run writes the previous pin (6a52c87d...), so the birth places are the whole difference. Re-pinned by #4215: a
/// walker no longer steps into another body's space (the walk skill's guard), so the walks' velocities change tick by
/// tick (865 records, 2,573 motion samples); with main's walk skill put back the run writes the previous pin
/// (3d64aca7...), so the walk skill is the whole difference. Re-pinned for #4220 and #4291 together: each re-pinned
/// this alone and both changes are intended (bodies keep apart; a still body is stepped aside), so main with both writes
/// a third history (867 records, 2,653 motion samples). Re-pinned by 0.133 N1: the never-stuck ladder climbs the
/// gateway walks that make no progress (routed again, a still body stepped aside, a shoulder turn, ended by name) and
/// writes its rungs as the world's entries (953 records, 3,150 motion samples); with N1's commit taken out the run
/// writes the previous pin (dcf33b73...), so the ladder is the whole difference. Re-pinned by A2-2: a walker finds a
/// way round bodies standing in its way (905 records, 2,342 motion samples); with main's walk skill put back the run
/// writes the previous pin (06e9e816...), so the walk skill is the whole difference. Re-pinned by 0.133 Q1: a done walk's
/// `souls:move-ended` carries field 7, how far from its target it ended, mm (same 905 records, 2,342 motion samples);
/// with only field 7 left out the run writes the previous pin (26cdac83...), so field 7 is the whole difference.
/// Re-pinned by #4795: a move refused as it starts is answered with its refusal's words (the second sit on the taken
/// chair says who holds it), and the answer is logged (same 905 records, 2,342 motion samples); with only that detail
/// left out (`settle_with(.., None, ..)`) the run writes the previous pin (85d9b198...), so it is the whole difference.
/// Re-pinned by the arrival fix: a body is born facing its entry's point, not +x (same 905 records, 2,342 motion
/// samples); with only the born facing left out the run writes the previous pin (1dff64e9...), so it is the whole
/// difference. Re-pinned by #4974: a gateway walk's place is asked in the tick the walk starts, so it is planned,
/// answered and walking a tick sooner (904 records, 2,331 motion samples); main without that one change writes the
/// previous pin (aafd0a80...), so it is the whole difference. Re-pinned by #5034: a walk sent to a point says how far
/// from that point it ended (its end's field 7), not from the ground node (same 904 records, 2,331 motion samples). 41
/// walk ends' field 7 went from 39.9 m to 48.1 m to 0 mm to 48 mm, and nothing else differs; the spot change alone
/// leaves this history as it was, and main's three files write the previous pin (f7b20d34...).
/// Re-pinned by the #5019 follow-up: a move refused out of reach says how far in whole mm, not µm, in its
/// logged answer (a sit refused as it starts; same 905 records, 2,342 motion samples); the branch's first commit alone
/// (the words) writes this pin, and its later ones (sits and rises answered as they start) leave it, so the words are
/// the whole difference.
/// With #4974's tick, #5034's walk-end field 7 and the whole-mm words, as merged: 904 records, 2,331 motion samples,
/// and a hash of their own (farm run of the merge); each alone writes its own pin above.
/// Re-pinned by #5068 (#5385): the world writes what its default body is made of on its root at its first tick, one
/// more record of its own (905 records, the same 2,331 motion samples; two farm runs write this pin). Main without that
/// write writes the previous pin (58835756...), so the one record is the whole difference.
/// Re-pinned by #5605 (#5691): a place granted for a point a step from another's keeps a body's room from it. The first
/// walks are unchanged; in the second, ten Souls sent to points inside a neighbour's room end
/// `done.as-near-as-the-crowd-allows` 0.70 to 0.74 m short, beside it, where main granted the place inside, walked
/// them in and then made way and stepped them aside (25 make-way, 10 step-aside, 10 reroute events, none now): 873
/// records, 1,682 motion samples. Main with only that spot rule writes this pin too, so the rule is the whole difference.
/// Re-pinned by #5808 (#5814): a walk waiting to be sent again holds no spot ask. The histories first differ at tick
/// 575, where b30 walks 1-2 mm otherwise because b6, b12 and b18 hold no ask while they wait; b30's first walk then ends
/// 712 mm short at tick 613 (725 mm at tick 610 before): 876 records, 1,687 motion samples. With only that line switched
/// off the run writes the previous pin (3008656c...), so the rule is the whole difference.
/// Re-pinned by #5803: 42 actual pre-step motion endpoints retain their historical sample times, while their
/// canonical envelopes use publication time: 876 records, 1,729 motion samples. The isolated control restores the
/// previous pin: 48 inputs and 828 tick parts' body rows match; 74 receipts differ only in shifted sequence references. The
/// delayed checked-part commit correction leaves this fixture's native record bytes unchanged.
/// Re-pinned by #6040: a place bodies at rest have walled in (the target's own spot aside) is not granted. The second
/// walks of Souls 9, 12, 15, 21 and 24 (sent at ticks 499 to 664 into the crowd east of the entry) were granted places
/// inside it and ended `done.as-near-as-the-crowd-allows` 0.70 to 0.73 m short; they are now granted the nearest place
/// they can walk into and end the same way 2.81 to 2.83 m short, 30 to 46 ticks sooner, on the crowd's edge. Souls 0,
/// 6, 18 and 27 end their second walks 0.69 to 0.72 m short (0.70 to 0.74 m before), at places shifted up to 1.4 m by
/// theirs, and Soul 1's walk after its replaced one ends 20 ticks sooner at the same point. No answer changes: the same
/// 74 receipts and refusals by name. 860 records, 1,667 motion samples. With only that grant rule switched off the run
/// writes the previous pin (45c64d84...), so the rule is the whole difference. Re-pinned by #6776: that grant rule now
/// holds for a Soul asking from farther than [`sim::spots::LANE`] too, where the bodies at rest round the point shut a
/// place, so the places granted to Souls sent from far off change, and their walks with them (833 records, 1,602
/// motion samples; 860 and 1,667 before). Main at 8d02f363a2 writes the previous pin (8447b9bd...) and this branch
/// with main merged in writes this one, so the rule is the whole difference. Which Souls end where was not compared.
/// Re-pinned by #6723: the world writes where its host puts new Souls on its root at its first tick, one more set in
/// a record of its own; no walk changes. Main at a580f45998 writes the previous pin (1fb606d7...) and this change on it
/// writes this one, so the write is the whole difference. Re-pinned by #7253: a bare sit out of its place's reach
/// walks to the place's stand point first, then sits, where it was refused `out-of-reach` as it started (this history's
/// sit on the chair from afar), watched as a gateway walk (its deadline entry and progress answer): 981 records, 1,701
/// motion samples. Main at b52cb68619 writes the previous pin
/// (80d32fa3...) and this branch writes this one, so the walk first is the whole difference. Re-pinned by #6185: a
/// walker on the same floor sees a seated body at its place's point, not at its slot frame's origin; with only that line
/// reverted this branch writes the previous pin (cc36ff07...), so it is the whole difference. Re-pinned by #8311: a
/// part lists the acts taken since the last part that are still open (`answers::OPENED`, field 8), 44 parts of this
/// history, each with its request's digest; the same 982 records, with field 8 taken out of each part, hash to the
/// previous pin (dc9412ca...), so the rows are the whole difference.
const PINNED_MOTION_HISTORY: &str =
    "93936a2f0e6793c85217795c51054b3c68817904a7c8eaa1c36bb1a7fc8646cc";

/// R21: private membership is checked against the joined actor's authoritative body, not its principal id.
#[test]
fn r21_joined_principal_private_turn_uses_body_and_rejects_nonmember() {
    let (run, mut member, mut outsider) = serve("r21-private");
    member
        .act(JOIN, None, BTreeMap::new())
        .expect("member joins world");
    outsider
        .act(JOIN, None, BTreeMap::new())
        .expect("outsider joins world");
    assert_ne!(
        run.body_of(ada()).unwrap(),
        ada(),
        "body and principal differ"
    );
    let entries = member
        .act(
            "activity:propose",
            Some(ground()),
            p(&[(1, Value::Text(name(&fullname(PAIR))))]),
        )
        .expect("proposed");
    let activity = run
        .log()
        .iter()
        .flat_map(|p| p.effects.clone())
        .filter(|e| entries.contains(&e.envelope.sequence))
        .find_map(|e| match e.body {
            Body::Changes(cs) => cs.into_iter().find_map(|c| match c.change {
                Change::Create { node, .. } => Some(node),
                _ => None,
            }),
            _ => None,
        })
        .expect("activity");
    member
        .act(
            "activity:join",
            Some(activity),
            p(&[(1, Value::Text(name("test:first")))]),
        )
        .expect("member joins activity");
    let private = "member-only fixture";
    member
        .act("test:say", Some(activity), p(&[(1, words(private))]))
        .expect("joined principal's body is a member");
    let denied = "outsider fixture";
    assert_eq!(
        outsider.act("test:say", Some(activity), p(&[(1, words(denied))])),
        Err("not-a-member".to_owned()),
        "a joined nonmember is still refused"
    );
    let log = run.bytes();
    for text in [private, denied] {
        assert!(
            !log.windows(text.len()).any(|w| w == text.as_bytes()),
            "no private words in the log"
        );
    }
    run.stop();
}

/// G2 (0.133, from #3998): a Soul's own `life:look` puts a humanoid look (its params, one JSON object of at most 2 KiB)
/// on its default body: one write of field 33 by the body, answered with a receipt. The same look again is refused
/// `look.worn`; anything but one JSON object, or one over 2 KiB, `look.malformed`; nothing more is written. (A body
/// that wears a preset by hash is refused `look.wears-body`: `skills::wear`'s own test.)
#[test]
fn g2_a_souls_own_look_writes_field_33_once_and_is_refused_by_name_otherwise() {
    let (run, mut a, _) = serve("g2look");
    a.act(JOIN, None, p(&[(1, words("Ada"))]))
        .expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    let look = |b: &[u8]| p(&[(1, Value::Bytes(b.to_vec()))]);
    let params = br##"{"frame":"fem","hair":"bob","skin":"#a0785a"}"##;
    let entries = a
        .act(skills::wear::LOOK_VERB, None, look(params))
        .expect("the look is written");
    assert_eq!(entries.len(), 1, "one entry: the look");
    let field = |run: &Run| {
        let r = run.replay();
        let t = r.tree();
        let n = t.node(t.handle(body).expect("the body")).expect("the body");
        (
            n.fields().get(&skills::wear::LOOK).cloned(),
            n.fields().get(&skills::wear::BODY).cloned(),
        )
    };
    assert_eq!(field(&run), (Some(Value::Bytes(params.to_vec())), None));
    assert_eq!(
        a.act(skills::wear::LOOK_VERB, None, look(params)),
        Err("look.worn".to_owned())
    );
    for bad in [&b"[1]"[..], b"not json", &[b'{', 0xff, b'}']] {
        assert_eq!(
            a.act(skills::wear::LOOK_VERB, None, look(bad)),
            Err("look.malformed".to_owned()),
            "{bad:?}"
        );
    }
    let big = format!(r#"{{"hair":"{}"}}"#, "x".repeat(skills::wear::LOOK_MOST));
    assert_eq!(
        a.act(skills::wear::LOOK_VERB, None, look(big.as_bytes())),
        Err("look.malformed".to_owned()),
        "over 2 KiB"
    );
    assert_eq!(
        a.act(skills::wear::LOOK_VERB, None, BTreeMap::new()),
        Err("look.malformed".to_owned()),
        "no params"
    );
    assert_eq!(
        field(&run).0,
        Some(Value::Bytes(params.to_vec())),
        "nothing more written"
    );
    // As a client sends words (T8's `{23: bytes}`, a wear's shape): another look, written.
    let other = br#"{"frame":"masc","preset":"punk"}"#;
    let as_words = Value::Map(BTreeMap::from([(23, Value::Bytes(other.to_vec()))]));
    a.act(skills::wear::LOOK_VERB, None, p(&[(1, as_words)]))
        .expect("a look sent as words is written");
    assert_eq!(field(&run).0, Some(Value::Bytes(other.to_vec())));
    run.stop();
}

/// #7561: a Soul paired with a look is born wearing it. The directory's file names it (`look <grant> <params hex>`);
/// the Soul's first act births its body with the look on it (field 33), in the birth's own entry, so its first drawn
/// frame shows it. A line that is not a look is passed over. (A Soul born before its line: #7565's test below.)
#[test]
fn t7561_a_soul_paired_with_a_look_is_born_wearing_it() {
    let (run, mut a, mut b) = serve("t7561");
    a.act(JOIN, None, p(&[(1, words("Ada"))]))
        .expect("Ada joins");
    let params = br##"{"height":1.82,"hair":{"style":"bob","color":"#3a2a1a"}}"##;
    let hex = replica::encode::to_hex;
    let _ = tell(
        &run,
        &format!(
            "# the directory's file\nlook {} {}\n",
            grant(bo()),
            hex(params),
        ),
    );
    // the world has the file before Bo's first act, as it has it before the token that act needs: its clock thread takes
    // its events in order, so an answer to a later one says the file was taken
    let (states, taken) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::States(states))
        .unwrap();
    taken
        .recv_timeout(Duration::from_secs(20))
        .expect("the world takes its events in order");
    b.act(JOIN, None, p(&[(1, words("Bo"))])).expect("Bo joins");
    let bo_body = run.body_of(bo()).expect("born");
    let r = run.replay();
    let look_of = |body: Id| {
        r.tree()
            .node(r.tree().handle(body).expect("the body"))
            .expect("the body")
            .fields()
            .get(&skills::wear::LOOK)
            .cloned()
    };
    assert_eq!(
        look_of(bo_body),
        Some(Value::Bytes(params.to_vec())),
        "born wearing it"
    );
    // the birth's own entry carries it: no later write of the look
    let created_with_look = run.log().iter().flat_map(|p| p.effects.clone()).any(|e| match &e.body {
        replica::effects::Body::Changes(cs) => cs.iter().any(|c| matches!(&c.change,
            Change::Create { node, fields, .. } if *node == bo_body && fields.get(&skills::wear::LOOK) == Some(&Value::Bytes(params.to_vec())))),
        _ => false,
    });
    assert!(created_with_look, "the body is created wearing the look");
    // the directory keeps a look to the world's own limit
    assert_eq!(
        directoryd::pairing::souls::LOOK_MOST,
        skills::wear::LOOK_MOST
    );
    // a line that is not a look is passed over
    let d = worldd::directory::Directory::read(&format!("look {} {}\n", grant(bo()), hex(b"[1]")));
    assert!(d.looks.is_empty());
    run.stop();
}

/// #7565: a Soul born before its paired look's line came takes that look when the line arrives, once, by the change its
/// own `life:look` makes: an entry of its own intent, answered as the directory's word. Read again, the line writes
/// nothing more, and a look the Soul chose since is kept.
#[test]
fn t7565_a_soul_born_before_its_look_line_wears_it_when_the_line_arrives() {
    let (run, mut a, mut b) = serve("t7565a");
    a.act(JOIN, None, p(&[(1, words("Ada"))]))
        .expect("Ada joins");
    let ada_body = run.body_of(ada()).expect("born");
    let params = br##"{"height":1.7,"hair":{"style":"bob","color":"#3a2a1a"}}"##;
    let file = format!(
        "look {} {}\n",
        grant(ada()),
        replica::encode::to_hex(params)
    );
    let answered = told(&tell(&run, &file));
    let look_of = |run: &Run| {
        let r = run.replay();
        let t = r.tree();
        t.node(t.handle(ada_body).expect("the body"))
            .expect("the body")
            .fields()
            .get(&skills::wear::LOOK)
            .cloned()
    };
    assert_eq!(
        look_of(&run),
        Some(Value::Bytes(params.to_vec())),
        "wears it once the line arrives: {answered}"
    );
    // The named change: one entry of Ada's own intent writing field 33 on her body, as `life:look` writes it.
    let wrote: Vec<Effect> = run
        .log()
        .iter()
        .flat_map(|p| p.effects.clone())
        .filter(|e| match &e.body {
            Body::Changes(cs) => cs.iter().any(|c| {
                matches!(&c.change, Change::Set { node, field, .. }
                    if *node == ada_body && *field == skills::wear::LOOK)
            }),
            _ => false,
        })
        .collect();
    assert_eq!(wrote.len(), 1, "one write of the look");
    assert_eq!(wrote[0].envelope.actor, Actor::Soul(ada()));
    assert!(matches!(wrote[0].envelope.cause, Cause::Intent(_)));
    let Body::Changes(cs) = &wrote[0].body else {
        unreachable!()
    };
    assert_eq!(
        cs[0].change,
        skills::wear::look_change(ada_body, params),
        "the change `life:look` makes"
    );
    // Once: a look Ada chooses herself is kept when the directory's file is read again.
    let own = br#"{"frame":"fem","preset":"punk"}"#;
    a.act(
        skills::wear::LOOK_VERB,
        None,
        p(&[(1, Value::Bytes(own.to_vec()))]),
    )
    .expect("her own look");
    let _ = tell(&run, &file);
    // Bo's birth is a tick after the file was taken, so the world has passed the directory's word since.
    let (states, taken) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::States(states))
        .unwrap();
    taken.recv_timeout(Duration::from_secs(20)).unwrap();
    b.act(JOIN, None, p(&[(1, words("Bo"))])).expect("Bo joins");
    assert_eq!(
        look_of(&run),
        Some(Value::Bytes(own.to_vec())),
        "the line is taken once"
    );
    run.stop();
}

/// A lockstep world as the join tests build it, told the directory's look for a Soul and births.json's when given,
/// fed `script` (each intent at its tick) and run to tick 20: its log, and each intent's answer.
fn lockstep_run(
    directory: Option<(Id, &[u8])>,
    births: Option<(Id, &[u8])>,
    script: Vec<(i64, Vec<u8>)>,
) -> (Vec<u8>, Vec<Vec<u8>>) {
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    if let Some((soul, look)) = births {
        cfg.wear = Some(answers::Wearing {
            catalogue: skills::wear::Catalogue::read(
                r#"{"format": "souls/bodies/1", "bodies": []}"#,
            )
            .expect("a catalogue"),
            born: BTreeMap::new(),
            looks: BTreeMap::from([(soul, look.to_vec())]),
        });
    }
    cfg.bodies = Some(Box::new(|_: &worldd::bodies::Placed| bodies()));
    cfg.engine = Some((tree_rules(), vec![pair_kind()]));
    cfg.join = Some(Join {
        entry: (ground(), entry()),
        family: humanoid(),
        kind: name(&fullname(BODY)),
        per_tick: 8,
    });
    let rules = Rules {
        kinds: entries().into(),
        moves: Json::Obj(Vec::new()),
    };
    let store = Mem::with(Vec::new());
    let w = answers::start(world(), rules, store.clone(), cfg).expect("the world starts");
    if let Some((soul, look)) = directory {
        let (reply, _) = std::sync::mpsc::channel();
        let d = worldd::directory::Directory::read(&format!(
            "look {} {}\n",
            grant(soul),
            replica::encode::to_hex(look)
        ));
        w.events
            .send(answers::Event::Directory(Box::new((d, reply))))
            .unwrap();
    }
    let mut replies = Vec::new();
    for (tick, bytes) in script {
        let (reply, rx) = std::sync::mpsc::channel();
        w.events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
        replies.push(rx);
    }
    let (done, rx) = std::sync::mpsc::channel();
    w.events
        .send(answers::Event::RunTo { tick: 20, done })
        .unwrap();
    rx.recv().unwrap();
    let answers = replies
        .iter()
        .map(|rx| rx.recv_timeout(Duration::from_secs(20)).expect("an answer"))
        .collect();
    w.stop();
    let log = store.0.lock().unwrap().bytes.clone();
    (log, answers)
}

/// An intent of `soul`'s, as a lockstep script sends it.
fn soul_intent(soul: Id, verb: &str, parameters: BTreeMap<u64, Value>) -> Vec<u8> {
    let intent = Intent {
        actor: Actor::Soul(soul),
        verb: name(verb),
        target: None,
        parameters,
        sequence: 1,
        basis: Version {
            lineage: LINEAGE,
            zone: Id::new(LINEAGE, 0).unwrap(),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry: 1_000_000_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    encode(&intent.to_value()).unwrap()
}

/// The world as built with every part of `log` applied.
fn replayed(log: &[u8]) -> Replica {
    let mut r = world();
    for rec in recover(log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        if !p.effects.is_empty() {
            r.apply(&p).expect("the log replays");
        }
    }
    r
}

/// #7565 (the read of #7572): a Soul born by another first act than a join wears births.json's look for it; its paired
/// look, told before, takes its place at the next directory word, by its own `life:look`. A join whose look is not
/// one is refused `look.malformed`, never born with it dropped.
#[test]
fn t7565_a_paired_look_takes_the_place_of_births_json_and_a_bad_join_look_is_refused() {
    let soul = Id::new(Scope([0x5b; 16]), 8).unwrap();
    let paired = br##"{"height":1.6,"hair":{"style":"long","color":"#222222"}}"##;
    let births = br#"{"frame":"masc","preset":"plain"}"#;
    let describe = soul_intent(
        soul,
        answers::DESCRIBE,
        BTreeMap::from([(
            1,
            Value::Map(BTreeMap::from([(WORDS, Value::Bytes(b"Cy".to_vec()))])),
        )]),
    );
    let (log, _) = lockstep_run(
        Some((soul, paired)),
        Some((soul, births)),
        vec![(2, describe)],
    );
    let r = replayed(&log);
    let t = r.tree();
    let body = t
        .links_at(soul)
        .iter()
        .filter(|e| t.ty(e).as_str() == "souls:body-of")
        .find_map(|e| Some(t.link(e.link)?.1[0]))
        .expect("born by its describe");
    let look = t
        .node(t.handle(body).unwrap())
        .unwrap()
        .fields()
        .get(&skills::wear::LOOK)
        .cloned();
    assert_eq!(
        look,
        Some(Value::Bytes(paired.to_vec())),
        "the paired look, not births.json's"
    );
    let bad = soul_intent(
        soul,
        JOIN,
        BTreeMap::from([(answers::JOIN_LOOK, Value::Bytes(b"[1]".to_vec()))]),
    );
    let (log, answers) = lockstep_run(None, None, vec![(2, bad)]);
    assert!(
        worldd::directory::show(&answers[0]).contains("look.malformed"),
        "{}",
        worldd::directory::show(&answers[0])
    );
    let r = replayed(&log);
    assert!(
        r.tree().links_at(soul).is_empty(),
        "no body born for a join refused"
    );
}

/// #7565: a paired look is a recorded input. A lockstep world told the directory's look line births a Soul wearing it;
/// the world's recorded inputs, fed to the same world with no directory at all, write the same birth entry. So does a
/// look births.json gives it, fed to a world whose births.json no longer names it.
#[test]
fn t7565_a_replay_of_a_paired_look_births_the_same_body() {
    let soul = Id::new(Scope([0x5b; 16]), 7).unwrap();
    let params = br##"{"height":1.9,"hair":{"style":"crop","color":"#111111"}}"##;
    let run = |directory: bool, births: bool, script: Vec<(i64, Vec<u8>)>| {
        lockstep_run(
            directory.then_some((soul, &params[..])),
            births.then_some((soul, &params[..])),
            script,
        )
        .0
    };
    let join = soul_intent(soul, JOIN, BTreeMap::new());
    let live = run(true, false, vec![(2, join.clone())]);
    // The recorder's inputs as a script: each intent, its bytes as the world recorded them, at the tick that took it.
    let script = |log: &[u8]| {
        let records = recover(log).unwrap().records;
        let mut sent = BTreeMap::new();
        for r in records.iter().filter(|r| !sim::recorder::is_input(r)) {
            let part = Part::read(r).unwrap();
            let Some(Value::Array(rows)) = part.rest.get(&answers::ANSWERED) else {
                continue;
            };
            for row in rows {
                let Value::Map(m) = row else { continue };
                if let (Some(id), Some(i)) = (m.get(&3), m.get(&5)) {
                    sent.insert(replica::effects::read_id(id).unwrap(), encode(i).unwrap());
                }
            }
        }
        let mut out = Vec::new();
        for (tick, inputs) in sim::recorder::inputs(&records).unwrap() {
            for i in inputs {
                if let sim::recorder::Input::Intent { id, .. } = i {
                    out.push((tick as i64, sent[&id].clone()));
                }
            }
        }
        out
    };
    let creates = |log: &[u8]| -> Vec<Change> {
        recover(log)
            .unwrap()
            .records
            .iter()
            .filter(|r| !sim::recorder::is_input(r))
            .flat_map(|r| Part::read(r).unwrap().effects)
            .flat_map(|e| match e.body {
                Body::Changes(cs) => cs.into_iter().map(|c| c.change).collect(),
                _ => Vec::new(),
            })
            .filter(|c| matches!(c, Change::Create { .. }))
            .collect()
    };
    let born = creates(&live);
    assert!(
        born.iter()
            .any(|c| matches!(c, Change::Create { fields, .. }
            if fields.get(&skills::wear::LOOK) == Some(&Value::Bytes(params.to_vec())))),
        "born wearing the paired look: {born:?}"
    );
    let replayed = run(false, false, script(&live));
    assert_eq!(creates(&replayed), born, "the replay births the same body");
    let from_births = run(false, true, vec![(2, join.clone())]);
    assert_eq!(
        creates(&from_births),
        born,
        "births.json's look, the same body"
    );
    let replayed = run(false, false, script(&from_births));
    assert_eq!(
        creates(&replayed),
        born,
        "births.json's look is in the recorded join"
    );
}

#[path = "join/base_forms.rs"]
mod base_forms;

/// E106 (#5420): a member in a seat or a standing slot counts as on its floor for a join.
#[path = "join/in_slot.rs"]
mod in_slot;
