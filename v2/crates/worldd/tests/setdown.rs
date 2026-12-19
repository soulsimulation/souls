//! Engine v2 E4's caller (#3604): an agent puts its held thing down through E4's legal placement, through the world's
//! end of the gateway's socket (I1's framing), on N2's test world with born bodies (C3), as `join.rs` serves it.
//!
//! - A1: a Soul takes a forever-policy vessel (B4), walks 2 m holding it, and sets it down (`hands:set-down`, `here`):
//!   one receipt, the same vessel on the open ground near the body (not under it), its hand free, one parent at
//!   every position of the log, no loose timer; a restart from the log keeps it where it was put.
//! - A2: a set-down by a Soul that does not hold the thing, a second set-down of a thing already down, a repeated
//!   intent, an `on` with no surface and an intent expired before its commit are each refused by name and leave the
//!   thing where it was; a two-handed crate fills both hands while held and frees both when set down.
//! - #4120: a take right after a make reaches the made thing at its slot's point, and a take right after a set-down
//!   reaches the thing where it was put: reach reads the world's tree as committed, not the town's, which no take,
//!   make or plain set-down reaches.
//! - #4113: a thing made through a Make form into its entry's declared output slot has the bench as parent, that slot,
//!   Slot support and no offset, so its frame is the slot's point, not the bench's origin; the same after a restart.
//! - #6575: things made at a body's feet, checked off the clock (`worldd::setdown::check_makes`): two and four flat
//!   pieces each take their own place, clear of the body by its own class's cut; a body with no clear place round it
//!   is refused `setdown.no-room`, and a kind walkers go round `effect-not-built`, with nothing returned.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;

use import_eden::Import;
use replica::activity::ActivityKind;
use replica::apply::Replica;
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
use worldd::answers::{self, Config, JOIN, Join};
use worldd::bodies::Bodies;
use worldd::checkers::Rules;

thread_local! {
    /// The acts that had their one progress answer (C20) on this test's thread.
    static PROGRESSED: std::cell::RefCell<std::collections::BTreeSet<(Vec<u8>, u64)>> =
        std::cell::RefCell::default();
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

thread_local! {
    /// The words of the last refusal answered on this test's thread.
    static REFUSED: std::cell::RefCell<String> = std::cell::RefCell::default();
}

const LINEAGE: Scope = Scope([0xd4; 16]);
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
/// A two-handed thing (B4 section 18: `hands` 2).
const CRATE: &str = "test:crate";
/// A bench whose `make` makes a vessel into its slot, 2.5 m from its origin (#4120).
const BENCH: &str = "test:bench";
/// #7820 A2: a second kind walkers go round, taken by a form, not a crate.
const CHEST: &str = "test:chest";
/// K10's body kind, as a birth writes it.
const BODY: &str = "souls:body";
/// #6520: two families whose forms make things where the body stands, with the kinds they make (their entries are
/// the library's own, `content/kinds`).
const LOAF: &str = "eden:loaf";
const LOAF_HALF: &str = "eden:loaf_half";
const LOAF_QUARTER: &str = "eden:loaf_quarter";
const SHEET: &str = "eden:cutting_sheet";
const PAPER_HALF: &str = "eden:paper_half";
const PAPER_QUARTER: &str = "eden:paper_quarter";
const PAPER_THREE_QUARTER: &str = "eden:paper_three_quarter";

fn kinds() -> Vec<(&'static str, String)> {
    [
        PLACE,
        VESSEL,
        RACK,
        PAIR,
        BODY,
        CRATE,
        BENCH,
        LOAF,
        LOAF_HALF,
        LOAF_QUARTER,
        SHEET,
        PAPER_HALF,
        PAPER_QUARTER,
        PAPER_THREE_QUARTER,
        CHEST,
    ]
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

/// The bodies' town: the world `built` builds (its things, its header and rules), as a world builds it from its replica,
/// so a part the world writes installs on it (G3).
fn world_town_on(built: fn() -> Replica) -> (Town, Id) {
    let r = built();
    let ground = ground();
    let doors = Doors::new(r.header().clone(), tree_rules(), r.tree().to_state().next);
    let town = Town::new(r.tree().frozen(), ground, doors).expect("the town");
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
fn crate_() -> Id {
    id(6)
}
fn bench() -> Id {
    id(7)
}
fn chest() -> Id {
    id(8)
}

/// The world's entry on the open ground, west of the square, µm: the first birth stands 1 m east of it (K10's ring).
fn entry() -> Vec3 {
    Vec3::new(-40_000_000, 0, 30_000_000)
}
fn first_spot() -> Vec3 {
    Vec3::new(-39_000_000, 0, 30_000_000)
}

/// The world's rules (T2): the ground takes bodies, things and activities; a body holds a thing in each hand.
fn tree_rules() -> TreeRules {
    let mut rules = import_eden::load(&testworld::generate(1, 0).unwrap().text)
        .unwrap()
        .rules;
    let ground_kind = {
        let (town, g) = town();
        let t = &town.tree;
        t.node(t.handle(g).unwrap())
            .unwrap()
            .kind()
            .as_str()
            .to_owned()
    };
    if let Some(k) = rules.kinds.get_mut(&ground_kind) {
        k.children
            .extend(["body", "thing", PAIR].map(str::to_owned));
    }
    rules.kinds.extend(ours());
    rules
}

fn ours() -> BTreeMap<String, Kind> {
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
    {
        BTreeMap::from([
            (
                fullname(PLACE),
                k("place", &["body", "thing", PAIR], &[], None),
            ),
            (fullname(BODY), k("family", &[], &[1, 2], None)),
            (fullname(VESSEL), k("thing", &[], &[], Some(1))),
            (fullname(RACK), k("thing", &[], &[1], None)),
            (fullname(PAIR), k("activity", &[], &[], None)),
            (fullname(CRATE), k("thing", &[], &[], Some(2))),
            (fullname(BENCH), k("thing", &[], &[1], None)),
            (fullname(LOAF), k("thing", &[], &[], Some(1))),
            (fullname(LOAF_HALF), k("thing", &[], &[], Some(1))),
            (fullname(LOAF_QUARTER), k("thing", &[], &[], Some(1))),
            (fullname(SHEET), k("thing", &[], &[], Some(1))),
            (fullname(PAPER_HALF), k("thing", &[], &[], Some(1))),
            (fullname(PAPER_QUARTER), k("thing", &[], &[], Some(1))),
            (fullname(PAPER_THREE_QUARTER), k("thing", &[], &[], Some(1))),
            (fullname(CHEST), k("thing", &[], &[], Some(2))),
        ])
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

/// The forms' entries (`souls-entry/1`): the vessel's take and the rack's put.
fn entries() -> Json {
    let vessel = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:vessel", "owner": "thing", "loose": { "ever": true },
      "points": { "grip": { "role": "grip", "at_mm": [0, 100, 0] },
        "far": { "role": "stand", "at_mm": [3000, 0, 0] } },
      "forms": { "take": { "who": "anyone", "steps": [{ "step": "take", "move": "press", "at": "grip" }] },
        "fetch": { "who": "anyone", "steps": [{ "step": "walk_to", "point": "far" }, { "step": "take" }],
          "effects": [{ "change": "reparent", "what": "this", "into": "actor_hand" }] } } }"#,
    )
    .unwrap();
    let rack = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:rack", "owner": "thing",
      "points": { "edge": { "role": "rest", "at_mm": [0, 400, 0] },
        "off": { "role": "stand", "at_mm": [0, 0, 5000000] } },
      "slots": { "rest": { "admits": "thing" } },
      "forms": { "put": { "who": "anyone",
        "steps": [{ "step": "put", "move": "press", "at": "edge", "what": { "arg": "item" }, "slot": "rest" }] },
        "stray": { "who": "anyone", "steps": [{ "step": "walk_to", "point": "off" }] } } }"#,
    )
    .unwrap();
    // #7246: the rack also carries the body family's own `put`, a put that names a place, not a slot.
    let mut rack = rack;
    if let Json::Obj(o) = &mut rack
        && let Some((_, Json::Obj(forms))) = o.iter_mut().find(|(k, _)| k == "forms")
    {
        forms.push(("place".into(), family_put()));
    }
    let crate_ = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:crate", "owner": "thing",
      "points": { "grip": { "role": "grip", "at_mm": [0, 100, 0] } },
      "forms": { "take": { "who": "anyone", "steps": [{ "step": "take", "move": "press", "at": "grip" }] } } }"#,
    )
    .unwrap();
    let library = |text: &str| parse(text).expect("a library entry");
    Json::Obj(vec![
        (VESSEL.into(), vessel),
        (RACK.into(), rack),
        (CRATE.into(), crate_),
        (BENCH.into(), bench_entry()),
        (
            CHEST.into(),
            parse(
                r#"{ "format": "souls-entry/1", "kind": "test:chest", "owner": "thing",
      "points": { "handle": { "role": "grip", "at_mm": [0, 300, 0] } },
      "forms": { "lift": { "who": "anyone", "steps": [{ "step": "take", "move": "press", "at": "handle" }] } } }"#,
            )
            .unwrap(),
        ),
        (
            LOAF.into(),
            library(include_str!("../../../../content/kinds/food/loaf.json")),
        ),
        (
            LOAF_HALF.into(),
            library(include_str!(
                "../../../../content/kinds/food/loaf_half.json"
            )),
        ),
        (
            LOAF_QUARTER.into(),
            library(include_str!(
                "../../../../content/kinds/food/loaf_quarter.json"
            )),
        ),
        (
            SHEET.into(),
            library(include_str!(
                "../../../../content/kinds/paper_cutting/cutting_sheet.json"
            )),
        ),
        (
            PAPER_HALF.into(),
            library(include_str!(
                "../../../../content/kinds/paper_cutting/paper_half.json"
            )),
        ),
        (
            PAPER_QUARTER.into(),
            library(include_str!(
                "../../../../content/kinds/paper_cutting/paper_quarter.json"
            )),
        ),
        (
            PAPER_THREE_QUARTER.into(),
            library(include_str!(
                "../../../../content/kinds/paper_cutting/paper_three_quarter.json"
            )),
        ),
    ])
}

/// The body family's own `put` (`content/kinds/body/humanoid.json`): `thing`, a placement `at` and an `anchor`.
fn family_put() -> Json {
    parse(include_str!("../../../../content/kinds/body/humanoid.json"))
        .expect("the family entry")
        .get("forms")
        .and_then(|f| f.get("put"))
        .cloned()
        .expect("the family's put")
}

/// The bench's entry (#4120): its one slot 2.5 m west of its origin, 900 mm up; its `make` makes a vessel there.
fn bench_entry() -> Json {
    parse(
        &r#"{ "format": "souls-entry/1", "kind": "test:bench", "owner": "thing",
      "slots": { "out": { "admits": "thing", "at_mm": [-2500, 900, 0] } },
      "forms": { "make": { "who": "anyone", "steps": [],
        "effects": [{ "change": "create", "kind": "VESSEL", "into": "out", "event": "made" }] } } }"#
            .replace("VESSEL", &fullname(VESSEL)),
    )
    .unwrap()
}

/// Where the bench stands: 2.5 m east and 600 mm north of the first birth's spot, so its slot's point is 600 mm north
/// of that spot, within a press's reach of a body standing there, and its origin is not.
fn bench_at() -> Vec3 {
    let s = first_spot();
    Vec3::new(s.x + 2_500_000, 0, s.z - 600_000)
}

fn create(sequence: u64, node: Id, kind: &str, parent: Id, at: Vec3) -> Value {
    create_with(sequence, node, kind, parent, at, BTreeMap::new())
}

/// #7820 A2: the chest's two boxes (N1's solids, mm): a body 700 by 400 mm and 500 mm high, and a lid on it, so
/// walkers go round it where it is set down; it stands 2.5 m north-west of the first birth, off every other test's way.
fn chest_boxes() -> BTreeMap<u64, Value> {
    let row = |r: [u64; 7]| Value::Array(r.map(Value::Uint).to_vec());
    BTreeMap::from([(
        sim::ground::scene::F_SOLIDS,
        Value::Array(vec![
            row([0, 0, 350, 200, 0, 0, 500]),
            row([0, 0, 350, 200, 0, 500, 600]),
        ]),
    )])
}

/// The crate's one box (N1's solids, mm): 600 mm square, 800 mm high, so walkers go round it where it is set down.
fn crate_box() -> BTreeMap<u64, Value> {
    let row = [0u64, 0, 300, 300, 0, 0, 800].map(Value::Uint).to_vec();
    BTreeMap::from([(
        sim::ground::scene::F_SOLIDS,
        Value::Array(vec![Value::Array(row)]),
    )])
}

fn create_with(
    sequence: u64,
    node: Id,
    kind: &str,
    parent: Id,
    at: Vec3,
    fields: BTreeMap<u64, Value>,
) -> Value {
    create_in(sequence, node, kind, (parent, None), at, fields)
}

/// [`create_with`] in slot `slot` of `parent` (supported by the slot), or on it.
fn create_in(
    sequence: u64,
    node: Id,
    kind: &str,
    (parent, slot): (Id, Option<u64>),
    at: Vec3,
    fields: BTreeMap<u64, Value>,
) -> Value {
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
                    frame: Frame { node: parent, slot },
                    position: at,
                    orientation: Quat::IDENTITY,
                    support: match slot {
                        Some(_) => Support::Slot,
                        None => Support::Surface {
                            surface: parent,
                            height: 0,
                        },
                    },
                },
                audience: Audience::Everyone,
                fields,
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    }
    .to_value()
}

/// The world as built: a vessel 300 mm east of the first birth's spot, a rack 400 mm south of it, a boxed crate 700 mm
/// west, a bench whose slot is 600 mm north of it ([`bench_at`]). No body.
fn world() -> Replica {
    world_with(&tree_rules())
}

/// [`world`], its header pinning `rules`' kinds.
fn world_with(rules: &TreeRules) -> Replica {
    // N2's test world as imported (its open ground and buildings), so the edit checker's town has ground to plan on;
    // its header pins the imported kinds and this test's.
    let im = import_eden::load(&testworld::generate(1, 0).expect("the test world").text)
        .expect("the test world loads");
    let h = import_eden::header(im.nodes["world"], rules).expect("a header");
    let mut r = Replica::start(h.stored()).expect("a replica");
    let g = ground();
    let s = first_spot();
    let mut effects: Vec<Value> = im.effects.iter().map(Effect::to_value).collect();
    let next = effects.len() as u64;
    effects.extend([
        create(next, vessel(), VESSEL, g, Vec3::new(s.x + 300_000, 0, s.z)),
        create(next + 1, rack(), RACK, g, Vec3::new(s.x, 0, s.z + 400_000)),
        create_with(
            next + 2,
            crate_(),
            CRATE,
            g,
            // Clear of the first two spots of the birth ring with its box (a body's 280 mm radius), and within a
            // press's reach of the first.
            Vec3::new(s.x - 700_000, 0, s.z),
            crate_box(),
        ),
        // Its slot's point in its field 13, as a world gives a placed thing of its entry.
        create_with(
            next + 3,
            bench(),
            BENCH,
            g,
            bench_at(),
            BTreeMap::from([(
                sim::ground::scene::F_SLOTS,
                replica::kinds::defined::slots_of(&bench_entry()).expect("the bench's slot"),
            )]),
        ),
    ]);
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(h.hash().to_bytes())),
        (2, Value::Array(effects)),
    ])))
    .unwrap();
    r.apply(&Part::read(&part).unwrap())
        .expect("the world as built");
    r
}

/// The bodies of a world on its `town` and the planner's copy of it: none; one seat, its stand point at the first birth's spot.
fn bodies_on(
    (town, planner, ground): (Town, Town, Id),
) -> Result<Bodies, replica::effects::Refusal> {
    let mut b = Bodies::with_planner(town, planner, 50_000)?;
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
        self.send_until(verb, target, parameters, answers::now() + 60_000_000);
    }

    fn send_until(
        &mut self,
        verb: &str,
        target: Option<Id>,
        parameters: BTreeMap<u64, Value>,
        expiry: i64,
    ) {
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
            expiry,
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
                Some(Value::Text(t)) => {
                    // The refusal's words (field 8), for reading.
                    if let Some(Value::Bytes(d)) = a.get(&8) {
                        let d = String::from_utf8_lossy(d).into_owned();
                        println!("refused {}: {d}", t.as_str());
                        REFUSED.with(|r| *r.borrow_mut() = d);
                    }
                    Err(t.as_str().to_owned())
                }
                other => panic!("a refusal: {other:?}"),
            },
            other => panic!("an answer: {other:?}"),
        };
        (seq, r)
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
    /// The world as built, which the log is replayed on.
    built: fn() -> Replica,
    #[cfg(debug_assertions)]
    maps: std::sync::mpsc::Receiver<sim::mover::Surface>,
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
    serve_built(tag, store, text, world, false)
}

/// The one body of the catalogue a medium-bodied Soul is born in (#6520).
const MEDIUM_BODY: &str = "4444444444444444444444444444444444444444444444444444444444444444";

/// [`serve_on`] on the world `built` builds; with `medium`, Ada is born in a medium body (#6520).
fn serve_built(
    tag: &str,
    store: Mem,
    text: Option<std::sync::Arc<sim::text::Store>>,
    built: fn() -> Replica,
    medium: bool,
) -> (Run, Client, Client) {
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.text = text;
    #[cfg(debug_assertions)]
    let (map_tx, maps) = std::sync::mpsc::channel();
    #[cfg(debug_assertions)]
    cfg.test_form_committed(move |b| {
        let _ = map_tx.send(b.town.surfaces[&b.town.ground].clone());
    });
    // A medium body's ground is prepared here, before the clock starts: never a route search on its thread.
    let (mut town, on) = world_town_on(built);
    if medium {
        town.prepare_classes([replica::kinds::sizes::Size::Medium])
            .expect("a medium body's ground");
    }
    let planner = town.copy().expect("the planner's town");
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        bodies_on((town, planner, on))
    }));
    if medium {
        let hash = MEDIUM_BODY;
        let catalogue = skills::wear::Catalogue::read(&format!(
            r#"{{"format": "souls/bodies/1", "bodies": [
              {{"preset": "broad-walker", "hash": "{hash}", "size": "medium", "height": 1800}}]}}"#
        ))
        .expect("a catalogue");
        cfg.wear = Some(answers::Wearing {
            catalogue,
            born: BTreeMap::from([(ada(), skills::wear::hash_of(hash).expect("a hash"))]),
            looks: BTreeMap::new(),
        });
    }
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
    let world = answers::start(built(), rules, store.clone(), cfg).expect("the world starts");
    let path = std::env::temp_dir().join(format!("e4c-{tag}-{}.sock", std::process::id()));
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
    (
        Run {
            world,
            store,
            path,
            built,
            #[cfg(debug_assertions)]
            maps,
        },
        a,
        b,
    )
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
        let mut r = (self.built)();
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

fn p(pairs: &[(u64, Value)]) -> BTreeMap<u64, Value> {
    pairs.iter().cloned().collect()
}

const SET_DOWN: &str = "hands:set-down";

fn word(w: &str) -> BTreeMap<u64, Value> {
    p(&[(1, Value::Text(name(&format!("place:{w}"))))])
}

/// Where `node` stands on the open ground (µm), its parent and slot.
fn at(r: &Replica, node: Id) -> (Option<Id>, Option<u64>, Vec3) {
    let t = r.tree();
    let n = t.node(t.handle(node).expect("the node")).expect("the node");
    (n.parent(), n.slot(), n.place().expect("placed").position)
}

/// Each position of the log at which `node` has a parent: after each part, the number of parents it has (a transfer
/// in flight between a leave and its arrive counts none, and the two are in one part).
fn parents_through(run: &Run, node: Id) -> Vec<usize> {
    let mut r = world();
    let mut out = Vec::new();
    for part in run.log() {
        if part.effects.is_empty() {
            continue;
        }
        r.apply(&part).expect("the log replays");
        let t = r.tree();
        out.push(
            t.handle(node)
                .and_then(|h| t.node(h))
                .and_then(|n| n.parent())
                .map_or(0, |_| 1),
        );
    }
    out
}

/// The free hands of `body` on `r`, by B4's accounting (a two-handed thing counts both).
fn free(r: &Replica, body: Id) -> usize {
    sim::slots::hands::free_hands(
        r.tree(),
        &tree_rules(),
        body,
        &sim::slots::hands::hands(&humanoid()),
    )
    .len()
}

fn walk_to(c: &mut Client, x: i64, z: i64) {
    let v =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    let walked = c.act(
        "eden:walk",
        Some(ground()),
        p(&[(1, Value::Array(vec![v(x), v(0), v(z)]))]),
    );
    println!("walk to {x},{z}: {walked:?}");
    walked.expect("walked");
}

#[test]
fn a1_take_walk_and_set_down_one_receipt_one_parent_kept_across_a_restart() {
    let (run, mut a, _b) = serve("a1");
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the take lands");
    let held = at(&run.replay(), vessel());
    assert_eq!(held.0, Some(body), "held by the body");
    assert!(matches!(held.1, Some(1 | 2)), "in a hand's slot");
    assert_eq!(free(&run.replay(), body), 1, "one hand holds it");
    // Walk 2 m east holding it.
    let s = first_spot();
    walk_to(&mut a, s.x + 2_000_000, s.z);
    assert_eq!(
        at(&run.replay(), vessel()).0,
        Some(body),
        "still in the hand"
    );
    let down = a.act(SET_DOWN, Some(vessel()), word("here"));
    println!("A1 set down: {down:?}");
    let entries = down.expect("set down: one receipt");
    let r = run.replay();
    let (parent, slot, pos) = at(&r, vessel());
    println!("A1 vessel on {parent:?} slot {slot:?} at {pos:?}; receipt entries {entries:?}");
    assert_eq!(parent, Some(ground()), "on the open ground");
    assert_eq!(slot, None, "in no slot");
    assert_eq!(free(&r, body), 2, "the hand is free");
    let d = ((pos.x - (s.x + 2_000_000)).pow(2) + (pos.z - s.z).pow(2)).isqrt();
    println!("A1 distance from where the body stands: {d} um");
    assert!(d < 1_500_000, "near the body where it walked to: {d} um");
    assert!(d > 200_000, "not under the body: {d} um");
    assert_eq!(entries.len(), 2, "one transfer: its leave and its arrive");
    let n = r.tree().node(r.tree().handle(vessel()).unwrap()).unwrap();
    assert!(
        matches!(n.place().unwrap().support, Support::Surface { surface, .. } if surface == ground()),
        "supported by the ground"
    );
    let parents = parents_through(&run, vessel());
    assert!(
        parents.iter().all(|&n| n == 1),
        "one parent throughout: {parents:?}"
    );
    let timers = r
        .tree()
        .timers()
        .values()
        .filter(|t| t.node == vessel())
        .count();
    assert_eq!(timers, 0, "a forever thing gets no loose timer");
    // A restart from the log: the vessel is where it was put.
    let bytes = run.bytes();
    run.stop();
    let (again, mut a2, _b2) = serve_on("a1-restart", Mem::with(bytes), None);
    let r2 = again.replay();
    assert_eq!(
        at(&r2, vessel()),
        (parent, slot, pos),
        "kept across the restart"
    );
    // The restarted world still answers the Soul: a second set-down of what is already down is refused.
    // (A fresh sequence: the restarted world keeps the Soul's answered ones.)
    a2.2 = 100;
    let twice = a2.act(SET_DOWN, Some(vessel()), word("here"));
    println!("A1 after restart, again: {twice:?}");
    assert_eq!(twice, Err("not-held".to_owned()));
    again.stop();
}

#[test]
fn a2_refusals_leave_the_thing_held_and_two_hands_are_counted() {
    let (run, mut a, mut b) = serve("a2");
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    b.act(JOIN, None, BTreeMap::new()).expect("Bo joins");
    let body = run.body_of(ada()).expect("born");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the take lands");
    let held = at(&run.replay(), vessel());
    // Wrong holder: Bo does not hold it.
    let wrong = b.act(SET_DOWN, Some(vessel()), word("here"));
    println!("A2 wrong holder: {wrong:?}");
    assert_eq!(wrong, Err("not-held".to_owned()));
    assert_eq!(at(&run.replay(), vessel()), held, "still in Ada's hand");
    // On a thing with no top to rest on.
    let on = a.act(SET_DOWN, Some(vessel()), {
        let mut m = word("on");
        m.insert(2, rack().to_value());
        m
    });
    println!("A2 on the rack: {on:?}");
    assert!(
        on.as_ref().is_err_and(|r| r.starts_with("setdown.")),
        "refused by E4's name: {on:?}"
    );
    assert_eq!(at(&run.replay(), vessel()), held, "still in the hand");
    // An unknown word.
    let bad = a.act(SET_DOWN, Some(vessel()), word("under"));
    assert_eq!(bad, Err("setdown.unknown-word".to_owned()));
    // Expired before it could be committed: nothing is transferred.
    a.send_until(SET_DOWN, Some(vessel()), word("here"), answers::now() - 1);
    let late = a.answer().1;
    println!("A2 expired: {late:?}");
    assert_eq!(late, Err("intent.expired".to_owned()));
    assert_eq!(at(&run.replay(), vessel()), held, "still in the hand");
    // Set down, then the same intent again (its kept answer, nothing written twice), and a fresh one for a thing no
    // longer held.
    a.act(SET_DOWN, Some(vessel()), word("here"))
        .expect("set down");
    let down = at(&run.replay(), vessel());
    a.2 -= 1;
    let stale = a.act(SET_DOWN, Some(vessel()), word("here"));
    println!("A2 the same sequence again: {stale:?}");
    assert!(stale.is_ok(), "a repeat gets its kept answer: {stale:?}");
    let again = a.act(SET_DOWN, Some(vessel()), word("here"));
    println!("A2 a fresh one: {again:?}");
    assert_eq!(again, Err("not-held".to_owned()));
    assert_eq!(at(&run.replay(), vessel()), down, "moved once");
    // A two-handed crate: both hands while held, both free once set down.
    assert_eq!(free(&run.replay(), body), 2);
    a.act("test:take", Some(crate_()), BTreeMap::new())
        .expect("the crate is taken");
    assert_eq!(
        free(&run.replay(), body),
        0,
        "a two-handed thing fills both"
    );
    let put = a.act(SET_DOWN, Some(crate_()), word("here"));
    println!("A2 crate set down: {put:?}");
    put.expect("set down");
    let r = run.replay();
    assert_eq!(at(&r, crate_()).0, Some(ground()));
    assert_eq!(free(&r, body), 2, "both hands free");
    run.stop();
}

/// #8798: the point the last refusal names to walk to, µm.
fn named_point() -> (i64, i64) {
    let words = REFUSED.with(|r| r.borrow().clone());
    let at = words
        .split("stand at (")
        .nth(1)
        .and_then(|w| w.split(')').next())
        .unwrap_or_else(|| panic!("a point to walk to: {words}"));
    let mut mm = at.split(", ").map(|n| n.parse::<i64>().expect("whole mm"));
    (mm.next().unwrap() * 1000, mm.next().unwrap() * 1000)
}

/// #8798: a thing put down by a Soul 15 m from the place its words name jumped there. Each word that names a place is
/// refused `out-of-reach` and the thing stays in the hand; from the point the refusal names the same words are done,
/// the thing within a form's reach of the body (1.5 m); a body's own `put` is refused as the set-down is. The same
/// for a two-handed crate, and the log gives the same place after a restart.
#[test]
fn i8798_a_thing_is_put_down_only_within_reach() {
    let (run, mut a, _b) = serve("i8798");
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the take lands");
    let held = at(&run.replay(), vessel());
    assert_eq!(held.0, Some(body), "held by the body");
    let s = first_spot();
    let far = (s.x, s.z + 15_000_000);
    walk_to(&mut a, far.0, far.1);
    let by = |w: &str, anchor: Id| {
        let mut m = word(w);
        m.insert(2, anchor.to_value());
        m
    };
    // The crate has no front; `in_front_of` and `behind` are asked of a table in the planner's own test.
    for w in ["next_to", "against", "in", "on"] {
        let down = a.act(SET_DOWN, Some(vessel()), by(w, crate_()));
        println!("#8798 {w}, from 15 m: {down:?}");
        assert_eq!(down, Err("out-of-reach".to_owned()), "{w}");
        assert_eq!(at(&run.replay(), vessel()), held, "{w}: still in the hand");
        named_point();
    }
    let text = |w: &str| Value::Bytes(w.as_bytes().to_vec());
    let put = a.act(
        "test:place",
        Some(rack()),
        named(&[
            ("thing", vessel().to_value()),
            ("at", text("next_to")),
            ("anchor", crate_().to_value()),
        ]),
    );
    assert_eq!(put, Err("out-of-reach".to_owned()), "a body's own put");
    assert_eq!(at(&run.replay(), vessel()), held, "still in the hand");
    // From the point named, the same words.
    let (x, z) = named_point();
    walk_to(&mut a, x, z);
    a.act(SET_DOWN, Some(vessel()), by("next_to", crate_()))
        .expect("put down from the point named");
    let down = at(&run.replay(), vessel());
    assert_eq!(down.0, Some(ground()), "on the open ground");
    let me = track(&run, body).last().copied().expect("where it stands");
    let d = ((down.2.x - me.x).pow(2) + (down.2.z - me.z).pow(2)).isqrt();
    println!("#8798 put down {d} um from the body");
    assert!(d <= 1_500_000, "within its reach: {d} um");
    // A thing of another shape: the crate, from 15 m.
    a.act("test:take", Some(crate_()), BTreeMap::new())
        .expect("the crate is taken");
    walk_to(&mut a, far.0, far.1);
    let far_crate = a.act(SET_DOWN, Some(crate_()), by("next_to", rack()));
    assert_eq!(far_crate, Err("out-of-reach".to_owned()), "a crate");
    assert_eq!(at(&run.replay(), crate_()).0, Some(body), "still held");
    let bytes = run.bytes();
    run.stop();
    let (again, _a2, _b2) = serve_on("i8798-restart", Mem::with(bytes), None);
    assert_eq!(
        at(&again.replay(), vessel()),
        down,
        "the log gives the same"
    );
    assert_eq!(at(&again.replay(), crate_()).0, Some(body), "still held");
    again.stop();
}

/// [`world_chair`], its chair listing its seat's point, as a chair a creator places does.
fn world_dining() -> Replica {
    dining(Some([1, 0, 450, 0]))
}

/// [`world_dining`], the seat's point 400 mm and 300 mm from the middle of its chair (#8813).
fn world_wide_seat() -> Replica {
    dining(Some([1, 400, 450, 300]))
}

/// [`world_dining`], its chair listing its seat's point when `listed`; else nothing does, as its entry here gives none.
fn world_chair(listed: bool) -> Replica {
    dining(listed.then_some([1, 0, 450, 0]))
}

/// #8798: [`world`] with a chair where the first birth's seat is, a table 1 m north of it and another 8 m north. The
/// chair's one slot is `slot` (`[n, x, y, z]`, mm), or it lists none.
fn dining(slot: Option<[u64; 4]>) -> Replica {
    let mut r = world();
    let s = first_spot();
    let v = r.version();
    let seat = Vec3::new(s.x, 0, s.z - 300_000);
    // The seat's point: a body sits in slot 1, 450 mm up.
    let slot: BTreeMap<u64, Value> = slot
        .map(|s| Value::Array(vec![Value::Array(s.map(Value::Uint).to_vec())]))
        .map(|rows| (sim::ground::scene::F_SLOTS, rows))
        .into_iter()
        .collect();
    let table = |n: u64, node: u64, out: i64| {
        let at = Vec3::new(seat.x, 0, seat.z - out);
        create_with(v + n, id(node), RACK, ground(), at, crate_box())
    };
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(r.header().hash().to_bytes())),
        (
            2,
            Value::Array(vec![
                create_with(v, chair(), RACK, ground(), seat, slot),
                table(1, 31, 1_000_000),
                table(2, 32, 8_000_000),
            ]),
        ),
    ])))
    .unwrap();
    r.apply(&Part::read(&part).unwrap())
        .expect("the chair and the tables");
    r
}

/// #8798: a seated Soul puts a thing on the table in front of it, and not on one across the room.
#[test]
fn i8798_a_seated_soul_reaches_the_table_in_front_and_not_one_across_the_room() {
    let (run, mut a, _b) = serve_built(
        "i8798-seat",
        Mem::with(Vec::new()),
        None,
        world_dining,
        false,
    );
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the take lands");
    let held = at(&run.replay(), vessel());
    assert_eq!(held.0, Some(body), "held by the body");
    let sat = a.act("eden:sit", Some(chair()), BTreeMap::new());
    println!("#8798 sit: {sat:?}; now {:?}", at(&run.replay(), body));
    sat.expect("Ada sits");
    let on = |table: u64| {
        let mut m = word("on");
        m.insert(2, id(table).to_value());
        m
    };
    let across = a.act(SET_DOWN, Some(vessel()), on(32));
    assert_eq!(across, Err("out-of-reach".to_owned()), "across the room");
    assert_eq!(at(&run.replay(), vessel()), held, "still in the hand");
    a.act(SET_DOWN, Some(vessel()), on(31))
        .expect("put on the table in front");
    let r = run.replay();
    let (parent, _, p) = at(&r, vessel());
    println!("#8798 from the seat: on {parent:?} at {p:?}");
    assert_ne!(parent, Some(body), "out of the hand");
    assert_eq!(p.y, 800_000, "on the table's top");
    run.stop();
}

/// #8827: a Soul held in a place that neither its thing nor its thing's entry gives a point for (this world registers the
/// place itself) is told in words that its place is not known and to stand up first, and keeps the thing in its hand.
#[test]
fn i8827_a_soul_whose_place_nothing_gives_is_told_to_stand_up_first() {
    let built = || world_chair(false);
    let (run, mut a, _b) = serve_built("i8827-seat", Mem::with(Vec::new()), None, built, false);
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the take lands");
    let held = at(&run.replay(), vessel());
    a.act("eden:sit", Some(chair()), BTreeMap::new())
        .expect("Ada sits");
    let down = a.act(SET_DOWN, Some(vessel()), word("here"));
    assert_eq!(down, Err("setdown.frame".to_owned()));
    let words = REFUSED.with(|w| w.borrow().clone());
    assert!(words.contains("stand up, then ask again"), "{words}");
    assert_eq!(at(&run.replay(), vessel()), held, "still in the hand");
    run.stop();
}

/// #8798: [`world`] with a low sheet 8 m square round the first birth, 10 mm high: walked over, but no thing is set
/// down on the ground it covers.
fn world_covered() -> Replica {
    let mut r = world();
    let sheet = [0u64, 0, 4_000, 4_000, 0, 0, 10].map(Value::Uint).to_vec();
    let fields = BTreeMap::from([(
        sim::ground::scene::F_SOLIDS,
        Value::Array(vec![Value::Array(sheet)]),
    )]);
    let sheet = create_with(r.version(), id(33), RACK, ground(), first_spot(), fields);
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(r.header().hash().to_bytes())),
        (2, Value::Array(vec![sheet])),
    ])))
    .unwrap();
    r.apply(&Part::read(&part).unwrap()).expect("the sheet");
    r
}

/// #8798: where no thing can be set down, a Soul's own set-down is refused, a restart leaves the thing in its hand, and
/// its leave still ends, the thing where it stood: the world's own set-down is never judged by the room or the reach.
#[test]
fn i8798_a_restart_and_a_leave_where_there_is_no_room_end_as_before() {
    let (run, mut a, _b) = serve_built(
        "i8798-room",
        Mem::with(Vec::new()),
        None,
        world_covered,
        false,
    );
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the take lands");
    let held = at(&run.replay(), vessel());
    assert_eq!(held.0, Some(body), "held by the body");
    let down = a.act(SET_DOWN, Some(vessel()), word("here"));
    assert_eq!(down, Err("setdown.no-room".to_owned()), "no room");
    let (bytes, asked) = (run.bytes(), a.2);
    run.stop();
    let (run, mut a, _b) =
        serve_built("i8798-room-2", Mem::with(bytes), None, world_covered, false);
    a.2 = asked;
    assert_eq!(at(&run.replay(), vessel()), held, "still in the hand");
    let me = track(&run, body)
        .last()
        .copied()
        .unwrap_or_else(|| at(&run.replay(), body).2);
    a.act(worldd::answers::LEAVE, None, BTreeMap::new())
        .expect("Ada leaves");
    assert_eq!(run.body_of(ada()), None, "gone");
    let (parent, slot, p) = at(&run.replay(), vessel());
    println!("#8798 left at {me:?}, the thing on {parent:?} at {p:?}");
    assert_eq!((parent, slot), (Some(ground()), None), "on the ground");
    assert_eq!((p.x, p.z), (me.x, me.z), "where it stood");
    run.stop();
}

/// Where `node` is, µm in the root's frame, by the one function that knows a body's place.
fn in_root(r: &Replica, node: Id) -> Vec3 {
    let (parent, slot, p) = at(r, node);
    let frame = Frame {
        node: parent.expect("a parent"),
        slot,
    };
    sim::setdown::body_in_root(r.tree(), frame, p, &|_, _| None, 0).expect("in the tree")
}

/// Ada's body ends, by her own leave or, `retired`, by her owner's word in the directory's file (W11b).
fn gone(run: &Run, a: &mut Client, retired: bool) {
    if retired {
        let (tx, rx) = std::sync::mpsc::channel();
        let soul = format!(
            "soul-{}-{}",
            replica::encode::to_hex(&ada().scope().0),
            ada().counter()
        );
        let d = worldd::directory::Directory::read(&format!("retired {soul}\n"));
        run.world
            .events
            .send(answers::Event::Directory(Box::new((d, tx))))
            .unwrap();
        let frame = rx.recv_timeout(Duration::from_secs(20)).expect("answered");
        let said = worldd::directory::show(&frame);
        assert!(said.starts_with("receipt"), "{said}");
    } else {
        a.send(worldd::answers::LEAVE, None, BTreeMap::new());
        let asked = a.2;
        // A walk it was making is answered too, `retired`, before it or after it.
        let left = loop {
            let (n, r) = a.answer();
            if n == asked {
                break r;
            }
            assert_eq!(r, Err("retired".to_owned()), "the walk ends with her");
        };
        left.expect("a leave is never refused for what she holds");
    }
    assert_eq!(run.body_of(ada()), None, "gone");
}

/// #8813: what a Soul holds as its body ends lies where the body is at that tick: for one in a seat, at the seat's
/// point and not at the middle of the thing it sits on. By its leave, by its owner's retire, and by a leave after a
/// restart; and a restart after the leave has it where the leave put it.
fn leaves_from_a_seat(tag: &str, retired: bool, restarted: bool) {
    let built = |tag: &str, store| serve_built(tag, store, None, world_wide_seat, false);
    let (mut run, mut a, mut b) = built(&format!("i8813-{tag}"), Mem::with(Vec::new()));
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the take lands");
    a.act("eden:sit", Some(chair()), BTreeMap::new())
        .expect("Ada sits");
    if restarted {
        let (bytes, asked) = (run.bytes(), a.2);
        run.stop();
        (run, a, b) = built("i8813-restart-2", Mem::with(bytes));
        a.2 = asked;
    }
    let _ = &b;
    let r = run.replay();
    assert_eq!(at(&r, body).0, Some(chair()), "{tag}: she sits");
    assert_eq!(at(&r, vessel()).0, Some(body), "{tag}: in her hand");
    let sat = in_root(&r, body);
    gone(&run, &mut a, retired);
    let r = run.replay();
    let lies = in_root(&r, vessel());
    println!("#8813 {tag}: she sat at {sat:?}, the thing at {lies:?}");
    assert_eq!(at(&r, vessel()).1, None, "{tag}: in no slot");
    assert_eq!(lies, sat, "{tag}: where she sat, at the seat's height");
    let bytes = run.bytes();
    run.stop();
    let (again, _a, _b) = built(&format!("i8813-{tag}-after"), Mem::with(bytes));
    assert_eq!(in_root(&again.replay(), vessel()), lies, "{tag}: kept");
    again.stop();
}

#[test]
fn i8813_a_seated_soul_that_leaves_puts_what_it_holds_where_it_sits() {
    leaves_from_a_seat("leave", false, false);
}

#[test]
fn i8813_a_seated_soul_its_owner_retires_puts_what_it_holds_where_it_sits() {
    leaves_from_a_seat("retire", true, false);
}

#[test]
fn i8813_a_seated_soul_that_leaves_after_a_restart_puts_what_it_holds_where_it_sits() {
    leaves_from_a_seat("restart", false, true);
}

/// #8813: the same in the middle of a walk: the thing lies where the body was last, not where its walk began.
fn leaves_in_a_walk(retired: bool) {
    let (run, mut a, _b) = serve(&format!("i8813-walk-{retired}"));
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the take lands");
    let s = first_spot();
    let v =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    let to = Value::Array([s.x, 0, s.z + 15_000_000].map(v).to_vec());
    a.send("eden:walk", Some(ground()), p(&[(1, to)]));
    // Under way: at most 600 looks, 50 ms apart, until she is 1 m on.
    let on = |run: &Run| {
        track(run, body)
            .last()
            .is_some_and(|p| p.z - s.z > 1_000_000)
    };
    assert!(
        (0..600).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            on(&run)
        }),
        "she walks"
    );
    gone(&run, &mut a, retired);
    let me = track(&run, body).last().copied().expect("where she was");
    let (parent, slot, lies) = at(&run.replay(), vessel());
    println!("#8813 retired {retired}: last at {me:?}, the thing at {lies:?}");
    assert!(me.z - s.z < 14_000_000, "in the middle of it");
    assert_eq!((parent, slot), (Some(ground()), None), "on the ground");
    assert_eq!((lies.x, lies.z), (me.x, me.z), "where she was");
    run.stop();
}

#[test]
fn i8813_a_soul_that_leaves_in_the_middle_of_a_walk_puts_what_it_holds_where_it_is() {
    leaves_in_a_walk(false);
}

#[test]
fn i8813_a_soul_its_owner_retires_in_the_middle_of_a_walk_puts_what_it_holds_where_it_is() {
    leaves_in_a_walk(true);
}

/// #8813: the same on the way upstairs: the thing lies at the height the body was at, not on the floor below it.
#[test]
fn i8813_a_soul_that_leaves_on_a_stair_puts_what_it_holds_at_its_height() {
    let im = import_eden::load(&testworld::generate(1, 0).expect("the test world").text)
        .expect("the test world loads");
    let above = im.nodes["building/floor-1"];
    let (run, mut a, _b) = serve("i8813-stair");
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the take lands");
    let to = Value::Array(vec![
        Value::Nint(5_000_000 - 1),
        Value::Uint(3_000_000),
        Value::Uint(3_000_000),
    ]);
    a.send("eden:walk", Some(above), p(&[(1, to)]));
    // At most 1,200 looks, 50 ms apart, until she is 1 m up.
    let up = |run: &Run| {
        poses(run, body)
            .last()
            .copied()
            .filter(|p| p.position.y > 1_000_000)
    };
    assert!(
        (0..1_200).any(|_| {
            std::thread::sleep(Duration::from_millis(50));
            up(&run).is_some()
        }),
        "she climbs; last at {:?}",
        poses(&run, body).last()
    );
    gone(&run, &mut a, false);
    let me = poses(&run, body).last().copied().expect("where she was");
    let (parent, slot, lies) = at(&run.replay(), vessel());
    println!("#8813 stair: last at {me:?}, the thing on {parent:?} at {lies:?}");
    assert_ne!(me.frame.node, ground(), "in the building");
    assert_eq!((parent, slot), (Some(me.frame.node), None), "on her floor");
    assert_eq!(lies, me.position, "where she was, at her height");
    run.stop();
}

/// `[[name, value], ...]`: a form's arguments by name.
fn named(pairs: &[(&str, Value)]) -> BTreeMap<u64, Value> {
    let a = pairs
        .iter()
        .map(|(k, v)| Value::Array(vec![Value::Bytes(k.as_bytes().to_vec()), v.clone()]))
        .collect();
    BTreeMap::from([(1, Value::Array(a))])
}

/// #7246: a form whose put names a place, not a slot (the body family's `put thing=<id> at=<placement>`), is done as
/// the set-down it describes, one receipt; it was refused `step-malformed`. A word not in the list is refused by
/// E4's name and the thing stays in the hand.
#[test]
fn i7246_a_put_that_names_a_place_is_done_as_a_set_down() {
    let (run, mut a, _b) = serve("i7246");
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the take lands");
    let held = at(&run.replay(), vessel());
    assert_eq!(held.0, Some(body), "held by the body");
    let word = |w: &str| Value::Bytes(w.as_bytes().to_vec());
    let bad = a.act(
        "test:place",
        Some(rack()),
        named(&[("thing", vessel().to_value()), ("at", word("under"))]),
    );
    println!("#7246 an unknown word: {bad:?}");
    assert_eq!(bad, Err("setdown.unknown-word".to_owned()));
    assert_eq!(at(&run.replay(), vessel()), held, "still in the hand");
    let put = a.act(
        "test:place",
        Some(rack()),
        named(&[("thing", vessel().to_value()), ("at", word("here"))]),
    );
    println!("#7246 put here: {put:?}");
    let entries = put.expect("put down: one receipt");
    assert_eq!(entries.len(), 2, "one transfer: its leave and its arrive");
    let r = run.replay();
    assert_eq!(at(&r, vessel()).0, Some(ground()), "on the open ground");
    assert_eq!(at(&r, vessel()).1, None, "in no slot");
    assert_eq!(free(&r, body), 2, "the hand is free");
    run.stop();
}

/// Each position `body` was logged at, in order, on the open ground, µm.
fn track(run: &Run, body: Id) -> Vec<Vec3> {
    poses(run, body).iter().map(|p| p.position).collect()
}

/// Each pose `body` was logged at, in order (the tick parts' moved bodies, K18).
fn poses(run: &Run, body: Id) -> Vec<replica::pose::Pose> {
    run.log()
        .iter()
        .filter_map(|p| match p.rest.get(&answers::BODIES) {
            Some(Value::Array(rows)) => Some(rows.clone()),
            _ => None,
        })
        .flatten()
        .filter_map(|r| worldd::bodies::read_row(&r))
        .filter(|(b, _, _)| *b == body)
        .map(|(_, pose, _)| pose)
        .collect()
}

/// The walker-map follow-up of #3604: a thing walkers go round, set down across a route, reaches the walkers' town
/// and the planner's copy in the same commit (the edits' prepared maps, `Bodies::commit_map`), so the next walk
/// across it goes round it, never through it. Before, only the edit checker's town took it and Bo walked straight
/// through the crate.
#[test]
fn a_crate_set_down_across_a_route_is_walked_round() {
    let (run, mut a, mut b) = serve("walk-round");
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    b.act(JOIN, None, BTreeMap::new()).expect("Bo joins");
    let bo_body = run.body_of(bo()).expect("Bo is born");
    a.act("test:take", Some(crate_()), BTreeMap::new())
        .expect("the crate is taken");
    // Ada carries it 4 m east and sets it down there; then steps 3 m north, out of the way.
    let s = first_spot();
    walk_to(&mut a, s.x + 4_000_000, s.z);
    a.act(SET_DOWN, Some(crate_()), word("here"))
        .expect("set down: one receipt");
    let (parent, _, c) = at(&run.replay(), crate_());
    assert_eq!(parent, Some(ground()), "the crate is on the open ground");
    walk_to(&mut a, s.x + 4_000_000, s.z + 3_000_000);
    // Bo goes to 3 m west of the crate, then walks to 3 m east of it: the straight line runs through its middle.
    walk_to(&mut b, c.x - 3_000_000, c.z);
    let from = track(&run, bo_body).len();
    walk_to(&mut b, c.x + 3_000_000, c.z);
    let path = &track(&run, bo_body)[from..];
    let nearest = path
        .iter()
        .map(|p| ((p.x - c.x).pow(2) + (p.z - c.z).pow(2)).isqrt())
        .min()
        .expect("Bo moved");
    let end = path.last().expect("Bo moved");
    println!(
        "walk round: crate at {c:?}; Bo walked {} samples, nearest {nearest} um to its middle, ended at {end:?}",
        path.len()
    );
    assert!(
        nearest > 300_000,
        "Bo's walk went round the crate's box, not through it: nearest {nearest} um"
    );
    assert!(
        (end.x - (c.x + 3_000_000)).abs() < 500_000,
        "Bo got across: {end:?}"
    );
    run.stop();
}

/// #7820 A1: a thing walkers go round, set down and then taken again by a form's take, leaves the walk map as it was
/// before it was set down: the take commits through the walkers' prepared maps, as the set-down did, so the ground it
/// stood on is cut again without it. Bo's straight walk through where it stood goes straight, and ends on that spot.
#[test]
fn i7820_a_crate_set_down_and_taken_again_leaves_no_cut() {
    let (run, mut a, mut b) = serve("i7820-crate");
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    b.act(JOIN, None, BTreeMap::new()).expect("Bo joins");
    let bo_body = run.body_of(bo()).expect("Bo is born");
    a.act("test:take", Some(crate_()), BTreeMap::new())
        .expect("the crate is taken");
    let s = first_spot();
    walk_to(&mut a, s.x + 4_000_000, s.z);
    a.act(SET_DOWN, Some(crate_()), word("here"))
        .expect("set down: one receipt");
    let (parent, _, c) = at(&run.replay(), crate_());
    assert_eq!(parent, Some(ground()), "the crate is on the open ground");
    // Ada takes it again with the crate's own form, and carries it 3 m north, out of the way.
    a.act("test:take", Some(crate_()), BTreeMap::new())
        .expect("the crate is taken again");
    let ada_body = run.body_of(ada()).expect("Ada is born");
    assert_eq!(at(&run.replay(), crate_()).0, Some(ada_body), "held by Ada");
    #[cfg(debug_assertions)]
    same_walk_map(&run);
    walk_to(&mut a, c.x, c.z + 3_000_000);
    walked_straight_through(&run, &mut b, bo_body, c, "the crate");
    run.stop();
}

/// The live installed surface after the first take and after set-down/retake is identical, piece for piece.
/// Ignore empty recycled storage slots and sort piece order: every outline, vertex, triangle and material matches.
#[cfg(debug_assertions)]
fn same_walk_map(run: &Run) {
    let fingerprint = |surface: sim::mover::Surface| {
        let mut pieces: Vec<_> = surface
            .pieces()
            .iter()
            .filter(|p| !p.triangles.is_empty())
            .map(|p| format!("{p:?}"))
            .collect();
        pieces.sort();
        pieces
    };
    let before = fingerprint(
        run.maps
            .recv_timeout(Duration::from_secs(1))
            .expect("first take map"),
    );
    let after = fingerprint(
        run.maps
            .recv_timeout(Duration::from_secs(1))
            .expect("retake map"),
    );
    assert!(
        after == before,
        "the installed walk geometry is exactly as before the set-down"
    );
    assert!(run.maps.try_recv().is_err(), "exactly two form map commits");
}

/// Bo walks from 3 m west of `c` to 3 m east of it, then onto `c` itself: the first walk passes within 150 mm of `c`
/// (its line runs straight through), and the second ends on it, so no cut is left where `what` stood.
fn walked_straight_through(run: &Run, b: &mut Client, bo_body: Id, c: Vec3, what: &str) {
    walk_to(b, c.x - 3_000_000, c.z);
    let from = track(run, bo_body).len();
    walk_to(b, c.x + 3_000_000, c.z);
    let path = &track(run, bo_body)[from..];
    let nearest = path
        .iter()
        .map(|p| ((p.x - c.x).pow(2) + (p.z - c.z).pow(2)).isqrt())
        .min()
        .expect("Bo moved");
    let end = *path.last().expect("Bo moved");
    walk_to(b, c.x, c.z);
    let on = *track(run, bo_body).last().expect("Bo moved");
    let off = ((on.x - c.x).pow(2) + (on.z - c.z).pow(2)).isqrt();
    println!(
        "#7820 where {what} stood ({c:?}): Bo's walk across passed {nearest} um from it and ended at {end:?}; \
         the walk onto it ended {off} um from it"
    );
    assert!(
        nearest < 150_000,
        "Bo's walk went straight through where {what} stood: nearest {nearest} um"
    );
    assert!(
        (end.x - (c.x + 3_000_000)).abs() < 500_000,
        "Bo got across: {end:?}"
    );
    assert!(off < 150_000, "Bo stands where {what} stood: {off} um off");
}

/// [`world`] with the chest (#7820 A2) on the open ground, 2.5 m north-west of the first birth.
fn world_chest() -> Replica {
    let mut r = world();
    let s = first_spot();
    let at = Vec3::new(s.x - 2_500_000, 0, s.z - 2_500_000);
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(r.header().hash().to_bytes())),
        (
            2,
            Value::Array(vec![create_with(
                r.version(),
                chest(),
                CHEST,
                ground(),
                at,
                chest_boxes(),
            )]),
        ),
    ])))
    .unwrap();
    r.apply(&Part::read(&part).unwrap())
        .expect("the chest placed");
    r
}

/// #7820 A2: as A1, on a second kind walkers go round (a chest of two boxes, taken by its own `lift` form): set down
/// and lifted again, it leaves no cut where it stood.
#[test]
fn i7820_a_chest_set_down_and_lifted_again_leaves_no_cut() {
    let (run, mut a, mut b) = serve_built(
        "i7820-chest",
        Mem::with(Vec::new()),
        None,
        world_chest,
        false,
    );
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    b.act(JOIN, None, BTreeMap::new()).expect("Bo joins");
    let bo_body = run.body_of(bo()).expect("Bo is born");
    let ada_body = run.body_of(ada()).expect("Ada is born");
    a.act("test:lift", Some(chest()), BTreeMap::new())
        .expect("the chest is lifted");
    assert_eq!(at(&run.replay(), chest()).0, Some(ada_body), "held by Ada");
    let s = first_spot();
    walk_to(&mut a, s.x + 4_000_000, s.z);
    a.act(SET_DOWN, Some(chest()), word("here"))
        .expect("set down: one receipt");
    let (parent, _, c) = at(&run.replay(), chest());
    assert_eq!(parent, Some(ground()), "the chest is on the open ground");
    a.act("test:lift", Some(chest()), BTreeMap::new())
        .expect("the chest is lifted again");
    assert_eq!(at(&run.replay(), chest()).0, Some(ada_body), "held by Ada");
    #[cfg(debug_assertions)]
    same_walk_map(&run);
    walk_to(&mut a, c.x, c.z + 3_000_000);
    walked_straight_through(&run, &mut b, bo_body, c, "the chest");
    run.stop();
}

/// #8001: a seated assembly, 6 m east and 3.5 m south of the first birth ([`seated_at`]): a frame with no box of its
/// own and one slot 900 mm south of its origin (+z), holding a wall 3 m long east to west, 200 mm thick and 800 mm
/// high in it; and a plank 2.4 m long, 200 mm wide and 100 mm high lying 3 m east and 3 m south of the birth, to be
/// taken (a crate's kind: two hands, its `take`).
fn world_seated() -> Replica {
    let mut r = world();
    let q = seated_at();
    let s = first_spot();
    let solids = |row: [u64; 7]| {
        BTreeMap::from([(
            sim::ground::scene::F_SOLIDS,
            Value::Array(vec![Value::Array(row.map(Value::Uint).to_vec())]),
        )])
    };
    let frame = BTreeMap::from([(
        sim::ground::scene::F_SLOTS,
        Value::Array(vec![Value::Array(
            [1u64, 0, 0, 900].map(Value::Uint).to_vec(),
        )]),
    )]);
    let v = r.version();
    let wall = create_in(
        v + 1,
        seated_wall(),
        CHEST,
        (seated_frame(), Some(1)),
        Vec3::ZERO,
        solids([0, 0, 1500, 100, 0, 0, 800]),
    );
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(r.header().hash().to_bytes())),
        (
            2,
            Value::Array(vec![
                create_with(v, seated_frame(), RACK, ground(), q, frame),
                wall,
                create_with(
                    v + 2,
                    plank(),
                    CRATE,
                    ground(),
                    Vec3::new(s.x + 3_000_000, 0, s.z + 3_000_000),
                    solids([0, 0, 1200, 100, 0, 0, 100]),
                ),
            ]),
        ),
    ])))
    .unwrap();
    r.apply(&Part::read(&part).unwrap())
        .expect("the seated assembly and the plank");
    r
}

fn seated_at() -> Vec3 {
    let s = first_spot();
    Vec3::new(s.x + 6_000_000, 0, s.z + 3_500_000)
}
fn seated_frame() -> Id {
    id(9)
}
fn seated_wall() -> Id {
    id(10)
}
fn plank() -> Id {
    id(11)
}

/// #8001: a long thing set down beside a seated assembly lands clear of the part seated in it, not refused
/// `edit.overlaps-thing`: the set-down's chooser meets what stands in a slot that has a point, as the rule judges it.
/// Ada takes the plank, walks east to 800 mm north of the wall and sets it down `here`: it lies north to south as she
/// holds it, so most places near her would lay its 2.4 m through the wall.
#[test]
fn i8001_a_long_thing_set_down_beside_a_seated_assembly_lands_clear() {
    let (run, mut a, _b) = serve_built(
        "i8001-seated",
        Mem::with(Vec::new()),
        None,
        world_seated,
        false,
    );
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    let ada_body = run.body_of(ada()).expect("Ada is born");
    let s = first_spot();
    walk_to(&mut a, s.x + 3_000_000, s.z + 3_500_000);
    a.act("test:take", Some(plank()), BTreeMap::new())
        .expect("the plank is taken");
    assert_eq!(at(&run.replay(), plank()).0, Some(ada_body), "held by Ada");
    let q = seated_at();
    walk_to(&mut a, q.x, q.z);
    let put = a.act(SET_DOWN, Some(plank()), word("here"));
    println!("#8001 set down beside the seated wall: {put:?}");
    put.expect("set down clear of the wall, not refused");
    let r = run.replay();
    let (parent, _, p) = at(&r, plank());
    assert_eq!(parent, Some(ground()), "the plank is on the open ground");
    let t = r.tree();
    let g = t.handle(ground()).unwrap();
    let boxes = |id: Id| {
        let h = t.handle(id).unwrap();
        let x = sim::ground::scene::xform_to(t, h, g).unwrap();
        replica::kinds::solid::now(t.node(h).unwrap().fields(), x.pos, x.rot).unwrap()
    };
    let span = |b: &replica::kinds::solid::Solid, k: usize| {
        let v = b.ring.iter().map(|p| p[k]);
        (v.clone().min().unwrap(), v.max().unwrap())
    };
    for pb in boxes(plank()) {
        for wb in boxes(seated_wall()) {
            let (px, wx) = (span(&pb, 0), span(&wb, 0));
            let (pz, wz) = (span(&pb, 1), span(&wb, 1));
            println!("#8001 plank at {p:?}: x {px:?} z {pz:?}; wall x {wx:?} z {wz:?}");
            let apart = px.1 <= wx.0 + 10_000
                || wx.1 <= px.0 + 10_000
                || pz.1 <= wz.0 + 10_000
                || wz.1 <= pz.0 + 10_000;
            assert!(
                apart,
                "the plank at {p:?} ({px:?}, {pz:?}) stands clear of the wall ({wx:?}, {wz:?})"
            );
        }
    }
    run.stop();
}

/// The thing in the bench's slot.
fn made_on_bench(r: &Replica) -> Option<Id> {
    let t = r.tree();
    t.children(t.handle(bench())?)?
        .iter()
        .filter_map(|&c| t.node(c))
        .find(|n| n.slot() == Some(1))
        .map(|n| n.id())
}

/// #4120: a take right after a make reaches the made thing where it is, at its slot's point 600 mm from the body, not
/// at the bench's origin 2.5 m away: the made thing is in the world's tree the tick after, never in the town's.
#[test]
fn i4120_a_take_right_after_a_make_reaches_the_thing_at_its_slot() {
    let (run, mut a, _b) = serve("i4120m");
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    let made = a.act("test:make", Some(bench()), BTreeMap::new());
    println!("#4120 make: {made:?}");
    made.expect("the make lands");
    let made = made_on_bench(&run.replay()).expect("a thing in the bench's slot");
    let taken = a.act("test:take", Some(made), BTreeMap::new());
    println!("#4120 take right after the make: {taken:?}");
    // Taken from where the body was born, 600 mm from the slot's point: not after a walk to the bench's origin.
    let s = first_spot();
    let moved = track(&run, body)
        .iter()
        .map(|p| ((p.x - s.x).pow(2) + (p.z - s.z).pow(2)).isqrt())
        .max()
        .unwrap_or(0);
    println!("#4120 the body moved at most {moved} um from where it was born");
    taken.expect("taken from the slot, in reach");
    assert_eq!(at(&run.replay(), made).0, Some(body), "held by the body");
    assert!(moved < 300_000, "taken where it stood: moved {moved} um");
    run.stop();
}

/// #4120: a take right after a set-down reaches the thing where it was put, not where the world started it 1.7 m away
/// (the town's tree, built at start, which no take or set-down of a thing walkers do not go round reaches).
#[test]
fn i4120_a_take_right_after_a_set_down_reaches_the_thing_where_it_was_put() {
    let (run, mut a, _b) = serve("i4120s");
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    let body = run.body_of(ada()).expect("born");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the take lands");
    let s = first_spot();
    walk_to(&mut a, s.x + 2_000_000, s.z);
    a.act(SET_DOWN, Some(vessel()), word("here"))
        .expect("set down");
    let (parent, _, put) = at(&run.replay(), vessel());
    assert_eq!(parent, Some(ground()), "on the open ground");
    let from_start = ((put.x - (s.x + 300_000)).pow(2) + (put.z - s.z).pow(2)).isqrt();
    let from_body = ((put.x - (s.x + 2_000_000)).pow(2) + (put.z - s.z).pow(2)).isqrt();
    println!("#4120 set down {from_body} um from the body, {from_start} um from where it started");
    assert!(
        from_start > 1_000_000,
        "put down away from where it started: {from_start} um"
    );
    let again = a.act("test:take", Some(vessel()), BTreeMap::new());
    println!("#4120 take right after the set-down: {again:?}");
    again.expect("taken where it was put");
    assert_eq!(at(&run.replay(), vessel()).0, Some(body), "held again");
    run.stop();
}

/// Where the made thing stands on the open ground (µm): its frame resolved through its parent's slot point.
fn made_frame(r: &Replica, made: Id) -> Vec3 {
    let t = r.tree();
    let x = sim::ground::scene::xform_to(
        t,
        t.handle(made).expect("made"),
        t.handle(ground()).expect("ground"),
    )
    .expect("resolved to the ground");
    x.pos
}

/// #4113: a thing made through a Make form into the entry's declared output slot is the slot's, in the world's record:
/// parent the bench, the declared slot, Slot support, no offset, so its frame is the slot's point (2.5 m west and
/// 900 mm up from the bench's origin), not the bench's origin. The same after a restart from the log, which is what a
/// fresh viewer is served.
#[test]
fn i4113_a_made_thing_stands_on_its_declared_output_slot() {
    let (run, mut a, _b) = serve("i4113");
    a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
    a.act("test:make", Some(bench()), BTreeMap::new())
        .expect("the make lands");
    let r = run.replay();
    let made = made_on_bench(&r).expect("a thing in the bench's slot");
    // The entry's declared output slot: its number and point, as the bench's field 13 carries them.
    let rows = replica::kinds::defined::slots_of(&bench_entry()).expect("the bench's slot");
    let Value::Array(rows) = rows else {
        panic!("slot rows")
    };
    let Value::Array(out) = &rows[0] else {
        panic!("one slot row")
    };
    let Value::Uint(out_slot) = out[0] else {
        panic!("the slot's number")
    };
    let declared = bench_at().plus(Vec3::new(-2_500_000, 900_000, 0)).unwrap();
    let check = |r: &Replica, when: &str| {
        let t = r.tree();
        let n = t.node(t.handle(made).expect("made")).expect("made");
        let place = n.place().expect("placed");
        assert_eq!(n.parent(), Some(bench()), "{when}: the bench is its parent");
        assert_eq!(
            n.slot(),
            Some(out_slot),
            "{when}: in the declared output slot"
        );
        assert!(
            matches!(place.support, Support::Slot),
            "{when}: held by the slot: {:?}",
            place.support
        );
        assert_eq!(
            place.position,
            Vec3::ZERO,
            "{when}: no offset from the slot's point"
        );
        let frame = made_frame(r, made);
        println!(
            "#4113 {when}: made at {frame:?}; slot point {declared:?}; bench origin {:?}",
            bench_at()
        );
        assert_eq!(
            frame, declared,
            "{when}: its frame is the declared slot's point"
        );
        assert_ne!(frame, bench_at(), "{when}: not the bench's origin");
    };
    check(&r, "served");
    let bytes = run.bytes();
    run.stop();
    let (again, _a2, _b2) = serve_on("i4113-restart", Mem::with(bytes), None);
    check(&again.replay(), "after a restart");
    again.stop();
}

/// #6575: the world's half of a form's `create` into `here`.
mod makes {
    use super::*;
    use replica::effects::Refusal;
    use replica::ids::Minter;
    use replica::kinds::Kinds;
    use replica::kinds::sizes::Size;
    use sim::edit::safety::Who;
    use worldd::setdown::{CheckedMakes, MakeAsk, check_makes};

    /// The kinds a form makes: three flat (a mat, a sheet of paper, a loaf's piece, as #6520's forms make), one walkers
    /// go round, and one with no geometry.
    const MAKES: [(&str, &str); 7] = [
        (
            "mat",
            "{1: \"test:mat\", 2: \"thing\", 7: {1: [600, 20, 400]}}",
        ),
        (
            "paper",
            "{1: \"test:paper\", 2: \"thing\", 7: {1: [210, 50, 300]}}",
        ),
        (
            "loaf",
            "{1: \"test:loaf_piece\", 2: \"thing\", 7: {1: [120, 140, 80]}}",
        ),
        (
            "stool",
            "{1: \"test:stool\", 2: \"thing\", 7: {1: [400, 450, 400]}}",
        ),
        ("bare", "{1: \"test:bare\", 2: \"thing\"}"),
        // N3's lowest blocking height, 220 mm (`FLAT`): walked over just below it, gone round from it
        (
            "below",
            "{1: \"test:below\", 2: \"thing\", 7: {1: [300, 219, 300]}}",
        ),
        (
            "at_flat",
            "{1: \"test:at_flat\", 2: \"thing\", 7: {1: [300, 220, 300]}}",
        ),
    ];

    /// Where the maker stands: open ground 4 m south of the first birth's spot, clear of the world's things.
    fn spot() -> Vec3 {
        let s = first_spot();
        Vec3::new(s.x, 0, s.z + 4_000_000)
    }

    fn maker() -> Id {
        id(20)
    }

    struct Here {
        copy: Replica,
        town: Town,
        rules: TreeRules,
        kinds: Kinds,
        names: BTreeMap<&'static str, Name>,
        mint: Minter,
    }

    /// A low sheet 8 m square under the maker: no place within the planner's 3 m rings is free.
    const WHOLE: [[i64; 4]; 1] = [[0, 0, 4000, 4000]];
    /// The same sheet with one window 700 by 500 mm, 1.2 m east of the maker: one mat (600 by 400) fits, a second
    /// nowhere.
    const WINDOW: [[i64; 4]; 4] = [
        [-1575, 0, 2425, 4000],
        [2775, 0, 1225, 4000],
        [1200, -2125, 350, 1875],
        [1200, 2125, 350, 1875],
    ];

    /// A whole number of mm as the solids field holds it.
    fn mm(v: i64) -> Value {
        if v >= 0 {
            Value::Uint(v as u64)
        } else {
            Value::Nint((-1 - v) as u64)
        }
    }

    /// The world as built, the maker's body at [`spot`], and a sheet round it of `cover`'s boxes (`[cx, cz, hx, hz]`,
    /// mm from the maker, 10 mm high: walked over, but no piece may overlap one).
    fn here(cover: &[[i64; 4]]) -> Here {
        let mut kinds = Kinds::default();
        let loaded = kinds.load(&MAKES);
        assert_eq!(loaded.len(), MAKES.len(), "{:?}", kinds.refused());
        // The world's header pins the kinds it makes, as a world's pins its forms' kinds.
        let mut rules = tree_rules();
        for k in &loaded {
            rules.kinds.insert(
                k.as_str().to_owned(),
                Kind {
                    owner: "thing".into(),
                    children: BTreeSet::new(),
                    slots: BTreeMap::new(),
                    hands: Some(1),
                    fields: Default::default(),
                },
            );
        }
        let mut copy = world_with(&rules);
        let g = ground();
        let next = copy.tree().to_state().next;
        let mut effects = vec![create(next, maker(), BODY, g, spot())];
        if !cover.is_empty() {
            let rows = cover
                .iter()
                .map(|[cx, cz, hx, hz]| {
                    Value::Array([*cx, *cz, *hx, *hz, 0, 0, 10].map(mm).to_vec())
                })
                .collect();
            effects.push(create_with(
                next + 1,
                id(21),
                RACK,
                g,
                spot(),
                BTreeMap::from([(sim::ground::scene::F_SOLIDS, Value::Array(rows))]),
            ));
        }
        let part = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(copy.header().hash().to_bytes())),
            (2, Value::Array(effects)),
        ])))
        .unwrap();
        copy.apply(&Part::read(&part).unwrap())
            .expect("the maker stands");
        let doors = Doors::new(
            copy.header().clone(),
            rules.clone(),
            copy.tree().to_state().next,
        );
        let town = Town::new(copy.tree().frozen(), g, doors).expect("the town");
        let names = MAKES.iter().map(|(k, _)| *k).zip(loaded).collect();
        Here {
            copy,
            town,
            rules,
            kinds,
            names,
            mint: Minter::new(Scope([0x6b; 16])),
        }
    }

    impl Here {
        fn who(&self) -> Who {
            Who {
                soul: ada(),
                body: maker(),
                pose: Pose {
                    frame: Frame {
                        node: ground(),
                        slot: None,
                    },
                    position: spot(),
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: ground(),
                        height: 0,
                    },
                },
                has: sim::routes::HANDS,
                crossing: None,
                rise: None,
            }
        }

        fn make(&mut self, what: &[&str], size: Size) -> Result<CheckedMakes, Refusal> {
            self.make_at(what, size, None)
        }

        /// A make with the maker where the controller has it (`pose`), its entry in the bodies judged left as built.
        fn make_at(
            &mut self,
            what: &[&str],
            size: Size,
            pose: Option<Pose>,
        ) -> Result<CheckedMakes, Refusal> {
            let a = MakeAsk {
                id: id(99),
                soul: ada(),
                body: maker(),
                pose,
                kinds: what.iter().map(|k| self.names[k].clone()).collect(),
                planned: 0,
                at: 1_000_000,
            };
            let bodies = [self.who()];
            let classes = BTreeMap::from([(maker(), size)]);
            check_makes(
                &a,
                &self.copy,
                &Json::Null,
                Some(&mut self.town),
                &self.rules,
                &self.kinds,
                &mut self.mint,
                &bodies,
                &classes,
                Vec::new(),
            )
        }

        /// Each made thing's footprint on the ground's plane, µm (its kind's outline round its place).
        fn feet(&self, c: &CheckedMakes) -> Vec<[[i64; 2]; 4]> {
            c.made
                .iter()
                .map(|m| {
                    assert_eq!(m.parent, ground(), "made on the body's ground");
                    assert_eq!(m.pose.orientation, Quat::IDENTITY, "as the body faces");
                    let o = self
                        .kinds
                        .get(m.kind.as_str())
                        .unwrap()
                        .geometry
                        .unwrap()
                        .outlines();
                    let (p, h) = (m.pose.position, o.clear.map(|v| v * 1000));
                    [
                        [p.x - h[0], p.z - h[1]],
                        [p.x + h[0], p.z - h[1]],
                        [p.x + h[0], p.z + h[1]],
                        [p.x - h[0], p.z + h[1]],
                    ]
                })
                .collect()
        }
    }

    /// No two footprints overlap, and each leaves the maker on its class's ground (#6320's `keeps_clear`: the cut its
    /// class's map makes round the piece does not reach the body's middle).
    fn apart(feet: &[[[i64; 2]; 4]], size: Size) {
        apart_from(feet, size, spot());
    }

    /// [`apart`], the maker standing at `s`.
    fn apart_from(feet: &[[[i64; 2]; 4]], size: Size, s: Vec3) {
        for (i, a) in feet.iter().enumerate() {
            for b in &feet[i + 1..] {
                let meets = a[0][0] < b[2][0]
                    && b[0][0] < a[2][0]
                    && a[0][1] < b[2][1]
                    && b[0][1] < a[2][1];
                assert!(!meets, "two pieces on one spot: {a:?} {b:?}");
            }
            assert!(
                !sim::ground::cut_round(a, [s.x, s.z], size.radius_mm()),
                "a piece within the {size:?} maker's cut: {a:?}"
            );
        }
    }

    /// The vessel in the maker's hand, and a rack 1.5 m from it, to the micrometre.
    fn holding() -> Here {
        let s = spot();
        let at = Vec3::new(s.x + 900_000, 0, s.z + 1_200_000);
        holding_by(at, BTreeMap::new())
    }

    /// [`holding`], the rack at `at` with `fields`.
    fn holding_by(at: Vec3, fields: BTreeMap<u64, Value>) -> Here {
        let mut h = here(&[]);
        let header = h.copy.header().clone();
        let hand = Frame {
            node: maker(),
            slot: Some(1),
        };
        let t = h.mint.mint().unwrap();
        let taken = sim::slots::hands::transfer(&header, vessel(), Audience::Everyone, hand, t);
        let next = h.copy.tree().next();
        let part = sim::setdown::part(&header, next, 1, maker(), Cause::World, taken.to_vec())
            .expect("the take");
        h.copy.apply(&part).expect("in its hand");
        let rack = create_with(h.copy.tree().next(), id(22), RACK, ground(), at, fields);
        let part = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (2, Value::Array(vec![rack])),
        ])))
        .unwrap();
        h.copy.apply(&Part::read(&part).unwrap()).expect("the rack");
        h
    }

    impl Here {
        /// The maker held in the rack's first place, in the tree as where it is judged.
        fn seated(&mut self) -> Who {
            let mut who = self.who();
            who.pose.frame = Frame {
                node: id(22),
                slot: Some(1),
            };
            who.pose.position = Vec3::ZERO;
            who.pose.support = Support::Slot;
            let header = self.copy.header().clone();
            let (n, next) = (self.mint.mint().unwrap(), self.copy.tree().next());
            let everyone = Audience::Everyone;
            let sat = sim::slots::hands::transfer(&header, maker(), everyone, who.pose.frame, n);
            let part = sim::setdown::part(&header, next, 1, maker(), Cause::World, sat.to_vec())
                .expect("the seating");
            self.copy.apply(&part).expect("in its seat");
            who
        }

        /// The maker's set-down of the vessel where `word` and the rack say, checked with the maker `dx` µm west.
        fn put(
            &mut self,
            word: replica::kinds::place::Word,
            dx: i64,
        ) -> Result<worldd::setdown::Checked, Refusal> {
            self.put_among(word, dx, &[])
        }

        /// [`Here::put`], with `others` the other bodies there.
        fn put_among(
            &mut self,
            word: replica::kinds::place::Word,
            dx: i64,
            others: &[Who],
        ) -> Result<worldd::setdown::Checked, Refusal> {
            let mut who = self.who();
            who.pose.position.x -= dx;
            self.put_from(word, who, others, &Json::Null)
        }

        /// [`Here::put_among`], the maker where `who` has it, the world's entries `entries`.
        fn put_from(
            &mut self,
            word: replica::kinds::place::Word,
            mut who: Who,
            others: &[Who],
            entries: &Json,
        ) -> Result<worldd::setdown::Checked, Refusal> {
            let ask = worldd::setdown::Ask {
                id: id(99),
                soul: ada(),
                body: maker(),
                thing: vessel(),
                word,
                anchor: Some(id(22)),
                facing: replica::kinds::place::Facing::AsItWas,
                planned: 0,
                at: 1_000_000,
            };
            // The world names a body's Soul by the body itself (`worldd::buildsafe`).
            who.soul = maker();
            worldd::setdown::check(
                &ask,
                &self.copy,
                entries,
                Some(&mut self.town),
                &self.rules,
                &mut self.mint,
                &[&[who], others].concat(),
                &BTreeMap::new(),
                Vec::new(),
            )
        }
    }

    /// #8827: who sat when a place was chosen and has left it since is told to walk nearer, never to stand at the point
    /// its seat holds it at, where the seat stands. Who stood is told where it stood, as before.
    #[test]
    fn i8827_who_sat_is_never_sent_back_to_the_seat_as_a_place_to_stand() {
        let here = replica::kinds::place::Word::Here;
        let entries = parse(
            r#"{ "test:rack": { "points": { "by": { "at_mm": [0, 0, 600] } },
              "slots": { "spot": { "admits": "body", "at_mm": [0, 450, 0], "stand": "by" } } } }"#,
        )
        .unwrap();
        let s = spot();
        for sits in [true, false] {
            let mut h = holding_by(s, BTreeMap::new());
            let mut who = h.who();
            if sits {
                who = h.seated();
            }
            let c = h.put_from(here, who, &[], &entries);
            let c = c.unwrap_or_else(|r| panic!("{}: {}", r.name, r.detail));
            let off = Vec3::new(s.x + 4_000_000, 0, s.z);
            let r = worldd::setdown::near(h.copy.tree(), &c, off).expect_err("it left");
            println!("#8827 sat {sits}: {}", r.detail);
            assert_eq!(r.detail.contains("next: walk nearer"), sits, "{}", r.detail);
            assert_eq!(r.detail.contains("next: stand at ("), !sits, "{}", r.detail);
        }
    }

    /// #8827: the shipped big wheel stands 3 minutes at each of its 16 stops, 14 of them with the gondola out of reach of
    /// the platform. From the two where riders get off, and no other, a rider puts a thing down; up the wheel, the
    /// refusal says where one gets off. Refused too while it turns.
    #[test]
    fn i8827_a_rider_sets_a_thing_down_only_at_the_stops_where_one_gets_off() {
        use sim::courses::rides::seat_runs;
        let here = replica::kinds::place::Word::Here;
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../content/kinds/rides/big_wheel.json"
        );
        let wheel = std::fs::read_to_string(file).unwrap();
        let entries = parse(&format!(r#"{{ "test:rack": {wheel} }}"#)).unwrap();
        let s = spot();
        // The wheel where it stands, its first gondola's run as the world makes it, `t0` its clock.
        let run = |t0: i64| {
            let at = Vec3::new(0, 1_500_000, 0);
            let place = sim::slots::PlaceAt {
                thing: id(22),
                place: replica::moves::Place {
                    slot: 1,
                    height: at.y,
                    stand: [-2_000_000, 2_400_000],
                },
                point: at,
                facing: Quat::IDENTITY,
                floor: ground(),
                more: Vec::new(),
                turns: Vec::new(),
            };
            let entry = entries.get("test:rack").unwrap();
            let one = BTreeMap::from([(1, place)]);
            let runs = seat_runs(entry, &one, &|p| Some(p), &|_, _| Some(0), t0);
            runs.into_iter().next().expect("the gondola's run")
        };
        let table = run(0).course.load().unwrap();
        let stops: Vec<i64> = table
            .legs
            .iter()
            .filter(|l| l.stop.is_some())
            .map(|l| l.start + 1_000_000)
            .collect();
        assert_eq!(stops.len(), 16);
        let gets_off: Vec<usize> = run(0).stops.iter().map(|(i, _)| *i).collect();
        assert_eq!(gets_off.len(), 2, "the two by the platform");
        // Its rider's set-down `t` into the wheel's lap, which the ask makes at world time 1 s.
        let put = |t: i64| {
            let course = run(1_000_000 - t).course.to_value();
            let seats = Value::Map(BTreeMap::from([(1, course)]));
            let fields = BTreeMap::from([(replica::schedule::F_SEAT_COURSES, seats)]);
            let mut h = holding_by(s, fields);
            let who = h.seated();
            h.put_from(here, who, &[], &entries)
        };
        let off = format!("by ({}, {}) mm", s.x / 1000 - 2_000, s.z / 1000 + 2_400);
        for (i, t) in stops.iter().enumerate() {
            let up = table.at(*t).unwrap().0.y / 1000;
            let got = put(*t).map(|_| ()).map_err(|r| (r.name, r.detail));
            println!("#8827 stop {i}, {up} mm up: {got:?}");
            match got {
                Ok(()) => assert!(gets_off.contains(&i), "stop {i}, {up} mm up"),
                Err((name, why)) => {
                    assert!(!gets_off.contains(&i), "stop {i}: {why}");
                    assert_eq!(name, "setdown.frame");
                    assert!(why.contains(&off), "{why}");
                }
            }
        }
        // Between two stops, the second of them by the platform too.
        let turning = stops[0] - 1_000_000 + sim::courses::rides::SEAT_STOP + 1_000_000;
        assert_ne!(table.at(turning).unwrap().1, Vec3::ZERO);
        let r = put(turning).map(|_| ()).expect_err("it turns");
        assert_eq!(r.name, "setdown.frame", "{}", r.detail);
    }

    /// #8827: a body held in a place that neither its thing nor the thing's entry gives a point for is kept clear of at
    /// the thing's own place, as before. The rack stands where the vessel would go, with nobody in it and then with
    /// somebody in a place it says nothing of.
    #[test]
    fn i8827_a_body_whose_place_nothing_gives_is_kept_clear_of_where_its_thing_is() {
        let here = replica::kinds::place::Word::Here;
        let lies = |h: &mut Here, others: &[Who]| {
            let c = h.put_among(here, 0, others);
            let c = c.unwrap_or_else(|r| panic!("{}: {}", r.name, r.detail));
            let q = c.outline[0];
            [0, 1].map(|k| q.iter().map(|p| p[k]).sum::<i64>() / 4)
        };
        let free = lies(&mut holding(), &[]);
        let at = Vec3::new(free[0], 0, free[1]);
        let mut h = holding_by(at, BTreeMap::new());
        let off = |p: [i64; 2]| (p[0] - at.x).abs().max((p[1] - at.z).abs());
        let alone = lies(&mut h, &[]);
        let mut who = h.who();
        (who.soul, who.body) = (id(98), id(98));
        who.pose.frame = Frame {
            node: id(22),
            slot: Some(9),
        };
        who.pose.position = Vec3::ZERO;
        who.pose.support = Support::Slot;
        let beside = lies(&mut h, &[who]);
        println!(
            "#8827 alone {} um off, beside {} um",
            off(alone),
            off(beside)
        );
        let body = Size::Standard.radius_mm() * 1000;
        assert!(off(alone) < body, "nobody to keep clear of: {alone:?}");
        assert!(off(beside) >= body, "clear of who is there: {beside:?}");
    }

    /// #8798: the reach is asked again as a set-down is written, against where the body is then. Chosen within reach,
    /// it stands while the body does, and one that walked 3 m off since is refused `out-of-reach` and told where it
    /// stood. When the place moved instead, the body is told only to ask again.
    #[test]
    fn i8798_a_body_that_walked_away_since_the_check_is_refused() {
        let mut h = holding();
        let c = h
            .put(replica::kinds::place::Word::Here, 0)
            .unwrap_or_else(|r| panic!("checked: {}: {}", r.name, r.detail));
        let tree = h.copy.tree();
        worldd::setdown::still_near(tree, &Json::Null, None, &c, 1_000_000)
            .expect("it still stands there");
        let s = spot();
        let off = Vec3::new(s.x + 3_000_000, 0, s.z);
        let r = worldd::setdown::near(tree, &c, off).expect_err("it walked away");
        println!("#8798 {}: {}", r.name, r.detail);
        assert_eq!(r.name, "out-of-reach");
        let back = format!("stand at ({}, {}) mm", s.x / 1000, s.z / 1000);
        assert!(r.detail.contains(&back), "{}", r.detail);

        // On a table that takes things, the table moved 3 m since and the body not: it is told only to ask again.
        let on_table = |dx: i64| {
            let at = Vec3::new(s.x + 1_000_000 + dx, 0, s.z);
            let mut h = holding_by(at, crate_box());
            let kind = h.rules.kinds.get_mut(&fullname(RACK)).expect("the rack's");
            kind.children.insert("thing".to_owned());
            h
        };
        let mut h = on_table(0);
        let c = h
            .put(replica::kinds::place::Word::On, 0)
            .unwrap_or_else(|r| panic!("on the table: {}: {}", r.name, r.detail));
        assert_eq!(c.parent, id(22), "the table holds it");
        worldd::setdown::still_near(h.copy.tree(), &Json::Null, None, &c, 1_000_000)
            .expect("neither moved");
        let moved = on_table(3_000_000);
        let r = worldd::setdown::still_near(moved.copy.tree(), &Json::Null, None, &c, 1_000_000)
            .expect_err("its place went with the table");
        println!("#8798 {}: {}", r.name, r.detail);
        assert_eq!(r.name, "out-of-reach");
        assert!(r.detail.ends_with("; next: ask again"), "{}", r.detail);
    }

    /// #8798: one measure both times. A thing put exactly as far off as the body reaches (1.5 m) is chosen, and a body
    /// that did not move is not refused when it is written; 10 µm further it is refused both times.
    #[test]
    fn i8798_at_the_very_edge_the_check_and_the_write_agree() {
        let mut h = holding();
        let word = replica::kinds::place::Word::In;
        let c = h
            .put(word, 0)
            .unwrap_or_else(|r| panic!("at the edge: {}: {}", r.name, r.detail));
        let tree = h.copy.tree();
        worldd::setdown::still_near(tree, &Json::Null, None, &c, 1_000_000)
            .expect("it did not move");
        let s = spot();
        let r = worldd::setdown::near(tree, &c, Vec3::new(s.x - 10, 0, s.z))
            .expect_err("10 um past the edge, as it is written");
        assert_eq!(r.name, "out-of-reach");
        let r = h
            .put(word, 10)
            .err()
            .expect("10 um past the edge, as it is chosen");
        assert_eq!(r.name, "out-of-reach", "{}", r.detail);
    }

    fn written(c: &CheckedMakes) -> Vec<Id> {
        c.entries
            .iter()
            .flat_map(|(_, _, b)| match b {
                Body::Changes(cs) => cs
                    .iter()
                    .filter_map(|r| match &r.change {
                        Change::Create { node, .. } => Some(*node),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            })
            .collect()
    }

    /// #6520: a plan judged at the tick (`worldd::acts::judge_made`). A body moved off the pose it was planned from is
    /// asked for once more, and a second miss is `setdown.no-room`; a body gone is `intent.no-body`; a body now standing
    /// where a flat piece goes is judged by G2's kept guard as it stands, and is safe there.
    #[test]
    fn i6520_a_plan_is_judged_as_the_bodies_stand_at_the_tick() {
        use replica::host::MakePlan;
        use worldd::acts::{Judged, judge_made};
        let mut h = here(&[]);
        let asked = h.who().pose;
        // Where it was planned from: its places.
        let c = h.make(&["loaf", "loaf"], Size::Standard).expect("placed");
        let made: Vec<Id> = c.made.iter().map(|m| m.node).collect();
        match judge_made(asked, false, Some(asked), Ok(c), Some(&[])) {
            Judged::Plan(MakePlan::Places(p)) => {
                assert_eq!(
                    p.iter().map(|m| m.node).collect::<Vec<_>>(),
                    made,
                    "the planned ids, in order"
                )
            }
            other => panic!("places: {other:?}"),
        }
        // Moved a metre since: asked again from where it is, then refused.
        let mut moved = asked;
        moved.position.x += 1_000_000;
        let c = h.make(&["loaf", "loaf"], Size::Standard).expect("placed");
        assert_eq!(
            judge_made(asked, false, Some(moved), Ok(c), Some(&[])),
            Judged::Again(moved)
        );
        let c = h.make(&["loaf", "loaf"], Size::Standard).expect("placed");
        assert!(matches!(
            judge_made(asked, true, Some(moved), Ok(c), Some(&[])),
            Judged::Plan(MakePlan::Refused(n, w)) if n == name("setdown.no-room") && !w.is_empty()
        ));
        // Within the walk's tolerance it stands where it was.
        let mut near = asked;
        near.position.z += 100_000;
        let c = h.make(&["loaf"], Size::Standard).expect("placed");
        assert!(matches!(
            judge_made(asked, false, Some(near), Ok(c), Some(&[])),
            Judged::Plan(MakePlan::Places(_))
        ));
        // Another Soul's body has come to stand where the piece goes. The kept guard judges it as it stands now; a flat
        // piece is walked over (N3), so G2 finds it safe there, as it does for a set-down, and the place stands.
        let c = h.make(&["mat"], Size::Standard).expect("placed");
        let at = c.made[0].pose.position;
        let other = Who {
            soul: bo(),
            body: id(23),
            pose: Pose {
                position: Vec3::new(at.x, 0, at.z),
                ..asked
            },
            ..h.who()
        };
        assert!(matches!(
            judge_made(asked, false, Some(asked), Ok(c), Some(&[other])),
            Judged::Plan(MakePlan::Places(_))
        ));
        // A body gone is named so.
        let c = h.make(&["loaf"], Size::Standard).expect("placed");
        assert!(matches!(
            judge_made(asked, false, None, Ok(c), Some(&[])),
            Judged::Plan(MakePlan::Refused(n, w)) if n == name("intent.no-body") && !w.is_empty()
        ));
    }

    #[test]
    fn a1_two_flat_pieces_at_a_standard_body_take_two_places() {
        let mut h = here(&[]);
        let c = h
            .make(&["mat", "paper"], Size::Standard)
            .unwrap_or_else(|r| panic!("{}: {}", r.name, r.detail));
        assert_eq!(c.made.len(), 2);
        assert_eq!(
            written(&c),
            c.made.iter().map(|m| m.node).collect::<Vec<_>>(),
            "one create each, the ids planned the ids written"
        );
        assert!(
            c.made.iter().all(|m| m.fields.is_empty()),
            "a flat thing gets no boxes"
        );
        apart(&h.feet(&c), Size::Standard);
    }

    #[test]
    fn a2_four_pieces_never_share_a_place() {
        let mut h = here(&[]);
        let c = h
            .make(&["loaf", "loaf", "loaf", "loaf"], Size::Standard)
            .unwrap_or_else(|r| panic!("{}: {}", r.name, r.detail));
        assert_eq!(c.made.len(), 4);
        apart(&h.feet(&c), Size::Standard);
    }

    #[test]
    fn a3_a_medium_body_is_kept_clear_by_its_own_class() {
        let mut h = here(&[]);
        let c = h
            .make(&["paper", "paper", "mat"], Size::Medium)
            .unwrap_or_else(|r| panic!("{}: {}", r.name, r.detail));
        assert_eq!(c.made.len(), 3);
        apart(&h.feet(&c), Size::Medium);
    }

    #[test]
    fn a4_a_body_with_no_clear_place_is_refused_whole() {
        let mut h = here(&WHOLE);
        let r = h
            .make(&["paper", "paper"], Size::Standard)
            .err()
            .expect("refused");
        assert_eq!(r.name, "setdown.no-room", "{}", r.detail);
    }

    #[test]
    fn a5_a_thing_walkers_go_round_or_with_no_outline_is_refused_before_planning() {
        let mut h = here(&[]);
        let before = h.mint.clone();
        let r = h
            .make(&["paper", "stool"], Size::Standard)
            .err()
            .expect("refused");
        assert_eq!(r.name, "effect-not-built", "{}", r.detail);
        assert!(
            r.detail.contains("create here of a thing walkers go round"),
            "{}",
            r.detail
        );
        let r = h.make(&["bare"], Size::Standard).err().expect("refused");
        assert_eq!(r.name, "setdown.unknown-kind", "{}", r.detail);
        assert_eq!(h.mint, before, "nothing planned, no id minted");
        // At N3's lowest blocking height, 220 mm, it is gone round: refused; a millimetre lower, made
        let r = h.make(&["at_flat"], Size::Standard).err().expect("refused");
        assert_eq!(r.name, "effect-not-built", "{}", r.detail);
        let c = h
            .make(&["below"], Size::Standard)
            .unwrap_or_else(|r| panic!("{}: {}", r.name, r.detail));
        assert_eq!(c.made.len(), 1);
    }

    /// All or none: the first mat fits in the sheet's one window, the second fits nowhere, so the whole ask is refused
    /// and nothing is returned; the first alone is made in the window.
    #[test]
    fn a4_a_later_piece_with_no_place_refuses_the_pieces_before_it() {
        let mut h = here(&WINDOW);
        let one = h
            .make(&["mat"], Size::Standard)
            .unwrap_or_else(|r| panic!("one mat: {}: {}", r.name, r.detail));
        let p = one.made[0].pose.position;
        assert!(
            (p.x - spot().x - 1_200_000).abs() <= 100_000 && (p.z - spot().z).abs() <= 50_000,
            "in the window: {p:?}"
        );
        let r = h
            .make(&["mat", "mat"], Size::Standard)
            .err()
            .expect("refused whole");
        assert_eq!(r.name, "setdown.no-room", "{}", r.detail);
    }

    /// The controller's pose is the maker's one pose: it stands there, the pieces are kept clear of it there (not of
    /// its stale entry in the bodies judged), and G2 judges it there.
    #[test]
    fn a3_the_controllers_pose_is_where_the_maker_is_kept_clear() {
        let mut h = here(&[]);
        let there = Vec3::new(spot().x + 2_000_000, 0, spot().z);
        let mut pose = h.who().pose;
        pose.position = there;
        let c = h
            .make_at(&["paper", "paper", "mat"], Size::Medium, Some(pose))
            .unwrap_or_else(|r| panic!("{}: {}", r.name, r.detail));
        assert_eq!(c.made.len(), 3);
        let feet = h.feet(&c);
        apart_from(&feet, Size::Medium, there);
        // Planned round where the controller has it, not the entry's spot 2 m west
        let near = |f: &[[i64; 2]; 4]| {
            let (x, z) = ((f[0][0] + f[2][0]) / 2, (f[0][1] + f[2][1]) / 2);
            ((x - there.x) as f64).hypot((z - there.z) as f64)
                < ((x - spot().x) as f64).hypot((z - spot().z) as f64)
        };
        assert!(
            feet.iter().all(near),
            "made at the controller's pose: {feet:?}"
        );
    }
}

/// #6520: the form's half of a `create` into `here`. Served: a Soul's form whose effects make things where its body
/// stands asks the world for their places when its steps are done, waits for the edit checker's answer, and commits
/// the whole form in one part, or ends by the answer's refusal with nothing changed. Both families the library has:
/// a loaf halved and quartered at a meal, a sheet cut at a makers' table.
mod served_makes {
    use super::*;

    fn loaf() -> Id {
        id(30)
    }
    fn sheet() -> Id {
        id(31)
    }
    fn cover() -> Id {
        id(32)
    }

    /// Where the loaf lies: open ground 4 m south and 2 m west of the first birth's spot, clear of the world's things.
    fn loaf_at() -> Vec3 {
        let s = first_spot();
        Vec3::new(s.x - 2_000_000, 0, s.z + 4_000_000)
    }

    /// Where the sheet lies: 2 m east of the first birth's spot and 4 m south.
    fn sheet_at() -> Vec3 {
        let s = first_spot();
        Vec3::new(s.x + 2_000_000, 0, s.z + 4_000_000)
    }

    /// [`world`] with `more` written after it as one part.
    fn with(more: impl FnOnce(u64) -> Vec<Value>) -> Replica {
        let mut r = world();
        let next = r.tree().to_state().next;
        let part = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(r.header().hash().to_bytes())),
            (2, Value::Array(more(next))),
        ])))
        .unwrap();
        r.apply(&Part::read(&part).unwrap())
            .expect("the things as placed");
        r
    }

    /// The world with a loaf and a cutting sheet on the open ground.
    fn world_makes() -> Replica {
        with(|next| {
            vec![
                create(next, loaf(), LOAF, ground(), loaf_at()),
                create(next + 1, sheet(), SHEET, ground(), sheet_at()),
            ]
        })
    }

    /// The world with the loaf alone, under a low sheet 8 m square laid round it (10 mm high: walked over, but no
    /// piece may overlap it), so no place within the planner's rings is free.
    fn world_boxed() -> Replica {
        let rows = vec![Value::Array(
            [0u64, 0, 4000, 4000, 0, 0, 10].map(Value::Uint).to_vec(),
        )];
        with(|next| {
            vec![
                create(next, loaf(), LOAF, ground(), loaf_at()),
                create_with(
                    next + 1,
                    cover(),
                    RACK,
                    ground(),
                    loaf_at(),
                    BTreeMap::from([(sim::ground::scene::F_SOLIDS, Value::Array(rows))]),
                ),
            ]
        })
    }

    /// The things of plain kind `kind` on the open ground: each one's id and place.
    fn made(r: &Replica, kind: &str) -> Vec<(Id, Vec3)> {
        let t = r.tree();
        let g = t.handle(ground()).expect("the ground");
        t.children(g)
            .unwrap_or_default()
            .iter()
            .filter_map(|&c| t.node(c))
            .filter(|n| replica::world_model::plain(n.kind().as_str()) == kind)
            .map(|n| (n.id(), n.place().expect("placed").position))
            .collect()
    }

    /// Whether `node` is in the tree.
    fn there(r: &Replica, node: Id) -> bool {
        r.tree().handle(node).is_some()
    }

    /// Where `body` stands at the end of the log (its last row).
    fn stands(run: &Run, body: Id) -> Vec3 {
        *track(run, body).last().expect("the body's track")
    }

    /// The pieces' outlines (half width and depth, µm, as the body faces) never overlap, and none is under the body.
    fn apart(pieces: &[(Id, Vec3)], half: [i64; 2], body: Vec3) {
        for (i, (_, a)) in pieces.iter().enumerate() {
            let from_body = ((a.x - body.x).pow(2) + (a.z - body.z).pow(2)).isqrt();
            assert!(
                from_body > 200_000,
                "a piece under the body: {from_body} um"
            );
            assert!(from_body < 3_500_000, "a piece by the body: {from_body} um");
            for (_, b) in &pieces[i + 1..] {
                let clear = (a.x - b.x).abs() >= 2 * half[0] || (a.z - b.z).abs() >= 2 * half[1];
                assert!(clear, "two pieces overlap: {a:?} and {b:?}");
            }
        }
    }

    /// A1 and A6: a seeded body halves a loaf: the loaf is gone and two halves lie by the body, each takeable; the log
    /// replays to the same pieces after a restart.
    #[test]
    fn a1_a6_halve_makes_two_halves_by_the_body_kept_across_a_restart() {
        let (run, mut a, _b) = serve_built(
            "m6520-halve",
            Mem::with(Vec::new()),
            None,
            world_makes,
            false,
        );
        a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
        let body = run.body_of(ada()).expect("born");
        let halved = a.act("eden:halve", Some(loaf()), BTreeMap::new());
        println!("#6520 A1 halve: {halved:?}");
        halved.expect("the halve lands: one receipt");
        let r = run.replay();
        assert!(!there(&r, loaf()), "the loaf is gone");
        let halves = made(&r, LOAF_HALF);
        println!("#6520 A1 halves: {halves:?}");
        assert_eq!(halves.len(), 2, "two halves");
        let at = stands(&run, body);
        // A half is 170 by 200 mm.
        apart(&halves, [85_000, 100_000], at);
        for (h, _) in &halves {
            let n = r.tree().node(r.tree().handle(*h).unwrap()).unwrap();
            assert!(
                matches!(n.place().unwrap().support, Support::Surface { surface, .. } if surface == ground()),
                "on the ground"
            );
        }
        // Each takeable: the first into a hand, then the second into the other.
        for (h, _) in &halves {
            let taken = a.act("eden:take", Some(*h), BTreeMap::new());
            println!("#6520 A1 take {h:?}: {taken:?}");
            taken.expect("a half is taken");
            assert_eq!(super::at(&run.replay(), *h).0, Some(body), "held");
        }
        // A6: a restart from the log replays to the same state.
        let before = run.replay();
        let bytes = run.bytes();
        run.stop();
        let (again, _a2, _b2) = serve_built(
            "m6520-halve-restart",
            Mem::with(bytes),
            None,
            world_makes,
            false,
        );
        let after = again.replay();
        assert!(!there(&after, loaf()), "the loaf is still gone");
        for (h, _) in &halves {
            assert_eq!(
                super::at(&after, *h),
                super::at(&before, *h),
                "a half is where it was"
            );
        }
        assert_eq!(
            after.tree().to_state(),
            before.tree().to_state(),
            "the same state"
        );
        again.stop();
    }

    /// A2: a quartered loaf gives four pieces, no two overlapping.
    #[test]
    fn a2_quarter_makes_four_pieces_never_overlapping() {
        let (run, mut a, _b) = serve_built(
            "m6520-quarter",
            Mem::with(Vec::new()),
            None,
            world_makes,
            false,
        );
        a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
        let body = run.body_of(ada()).expect("born");
        let done = a.act("eden:quarter", Some(loaf()), BTreeMap::new());
        println!("#6520 A2 quarter: {done:?}");
        done.expect("the quarter lands");
        let r = run.replay();
        assert!(!there(&r, loaf()), "the loaf is gone");
        let quarters = made(&r, LOAF_QUARTER);
        println!("#6520 A2 quarters: {quarters:?}");
        assert_eq!(quarters.len(), 4, "four quarters");
        // A quarter is 170 by 100 mm.
        apart(&quarters, [85_000, 50_000], stands(&run, body));
        run.stop();
    }

    /// A3: the other family: a cut sheet makes its paper piece where the cutter stands, and the sheet is cut.
    #[test]
    fn a3_cut_half_makes_the_paper_piece() {
        let (run, mut a, _b) =
            serve_built("m6520-cut", Mem::with(Vec::new()), None, world_makes, false);
        a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
        let body = run.body_of(ada()).expect("born");
        let cut = a.act("eden:cut_half", Some(sheet()), BTreeMap::new());
        println!("#6520 A3 cut_half: {cut:?}");
        cut.expect("the cut lands");
        let r = run.replay();
        assert!(there(&r, sheet()), "the sheet stays, cut");
        let pieces = made(&r, PAPER_HALF);
        println!("#6520 A3 pieces: {pieces:?}");
        assert_eq!(pieces.len(), 1, "one paper piece");
        apart(&pieces, [150_000, 200_000], stands(&run, body));
        run.stop();
    }

    /// A4: with no clear place for a piece (the body's ground covered round it) the form is refused
    /// `setdown.no-room`, and nothing changes: the loaf is still there and nothing is made.
    #[test]
    fn a4_no_clear_place_refuses_whole_and_the_loaf_remains() {
        let (run, mut a, _b) = serve_built(
            "m6520-boxed",
            Mem::with(Vec::new()),
            None,
            world_boxed,
            false,
        );
        a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
        let refused = a.act("eden:halve", Some(loaf()), BTreeMap::new());
        println!("#6520 A4 halve, boxed in: {refused:?}");
        assert_eq!(refused, Err("setdown.no-room".to_owned()));
        let r = run.replay();
        assert!(there(&r, loaf()), "the loaf remains");
        assert!(made(&r, LOAF_HALF).is_empty(), "nothing is made");
        run.stop();
    }

    /// A5: A1 with a medium body: the halves lie by it, each clear of the body by its own class's cut, not the
    /// standard one.
    #[test]
    fn a5_a_medium_body_halves_a_loaf_and_the_halves_clear_its_class() {
        let (run, mut a, _b) = serve_built(
            "m6520-medium",
            Mem::with(Vec::new()),
            None,
            world_makes,
            true,
        );
        a.act(JOIN, None, BTreeMap::new()).expect("Ada joins");
        let body = run.body_of(ada()).expect("born");
        let r = run.replay();
        let n = r.tree().node(r.tree().handle(body).unwrap()).unwrap();
        assert_eq!(
            n.fields().get(&skills::wear::BODY),
            Some(&Value::Bytes(
                skills::wear::hash_of(MEDIUM_BODY).expect("a hash").to_vec()
            )),
            "born in the medium body"
        );
        let halved = a.act("eden:halve", Some(loaf()), BTreeMap::new());
        println!("#6520 A5 halve, medium: {halved:?}");
        halved.expect("the halve lands");
        let r = run.replay();
        assert!(!there(&r, loaf()), "the loaf is gone");
        let halves = made(&r, LOAF_HALF);
        println!("#6520 A5 halves: {halves:?}");
        assert_eq!(halves.len(), 2, "two halves");
        let at = stands(&run, body);
        apart(&halves, [85_000, 100_000], at);
        // A medium body's radius, 390 mm: no half's outline comes within it of the body's middle.
        for (_, h) in &halves {
            let (dx, dz) = ((h.x - at.x).abs() - 85_000, (h.z - at.z).abs() - 100_000);
            let gap = dx.max(dz);
            println!("#6520 A5 a half's outline is {gap} um from the body's middle");
            assert!(gap >= 390_000, "clear of the medium body: {gap} um");
        }
        run.stop();
    }
}

/// #7136: a test entry for a board two carry, its second grip point `second` as given.
fn board_entry(second: &str) -> Json {
    parse(&format!(
        r#"{{ "format": "souls-entry/1", "kind": "test:board", "owner": "thing",
      "geometry": {{ "bounds_mm": [2000, 40, 600] }},
      "state": {{ "carry_crew": {{ "n": 29, "type": "int", "unit": "count", "default": 2,
        "audience": {{ "rule": "everyone" }} }} }},
      "points": {{ "back": {{ "role": "grip", "at_mm": [-900, 20, 0] }}, "front": {second} }} }}"#
    ))
    .expect("a board entry")
}

/// The world started with `extra` among its entries and the engine on, and stopped: whether it started.
fn starts_with(extra: Json) -> Result<(), replica::effects::Refusal> {
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.engine = Some((tree_rules(), vec![pair_kind()]));
    let Json::Obj(mut kinds) = entries() else {
        panic!("the entries are an object")
    };
    kinds.push(("board".into(), extra));
    let rules = Rules {
        kinds: Json::Obj(kinds).into(),
        moves: Json::Obj(Vec::new()),
    };
    answers::start(world(), rules, Mem::with(Vec::new()), cfg).map(|world| world.stop())
}

/// #7136: an entry that states a load whose grips or load do not read never stops a world's start (a world may hold
/// entries an older release wrote): it starts, says the kind is unread by name, and refuses that kind's carries by
/// name (`closed_held_admission.rs`). The same entry that reads starts too.
#[test]
fn a_load_entry_that_does_not_read_never_stops_the_start() {
    for second in [
        r#"{ "role": "grip", "at_mm": [900, 20, 0], "hand_offsets_mm": [[0, 0, 150], [0, 0, -150]] }"#,
        // The load reads; its grip's lying hand offsets are not centered.
        r#"{ "role": "grip", "at_mm": [900, 20, 0], "hand_offsets_mm": [[0, 0, 150], [0, 0, -140]] }"#,
        // The load does not read: its two grips are at one place along its length.
        r#"{ "role": "grip", "at_mm": [-900, 20, 0] }"#,
    ] {
        starts_with(board_entry(second)).expect("the world starts");
    }
}

/// #8725: one lockstep world of [`world`] with a place to sit at `point` on `thing`: Ada takes `thing` from tick
/// [`TAKE_AT`], and Bo, who stands by the place, sits there from tick `sit_at` when one is given. Returns Ada's and Bo's
/// answers, the tick at which `thing` was written into Ada's hands, and what each body is in at the end (the body, the
/// thing).
#[allow(clippy::type_complexity)]
fn raced(
    thing: Id,
    point: Vec3,
    sit_at: Option<i64>,
) -> (
    Result<(), String>,
    Option<Result<(), String>>,
    Option<i64>,
    Vec<(Id, Id)>,
) {
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        let (town, on) = world_town_on(world);
        let planner = town.copy().expect("the planner's town");
        let mut b = Bodies::with_planner(town, planner, 50_000)?;
        b.add_place(PlaceAt {
            thing,
            place: Place::from_value(&decode(&fixture_bytes(CHAIR)?).unwrap().value)?,
            point,
            facing: Quat::IDENTITY,
            floor: on,
            more: Vec::new(),
            turns: Vec::new(),
        })?;
        Ok(b)
    }));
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
    let mut sequences = BTreeMap::new();
    let mut send = |tick: i64, who: Id, verb: &str, target: Option<Id>, to: Option<Vec3>| {
        let sequence = sequences.entry(who).or_insert(0u64);
        *sequence += 1;
        let int = |n: i64| {
            u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
        };
        let i = Intent {
            actor: Actor::Soul(who),
            verb: name(verb),
            target: target.map(Target::Node),
            parameters: to
                .map(|p| (1, Value::Array(vec![int(p.x), int(p.y), int(p.z)])))
                .into_iter()
                .collect(),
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
                bytes: encode(&i.to_value()).unwrap(),
                reply,
            })
            .unwrap();
        rx
    };
    send(1, ada(), JOIN, None, None);
    send(2, bo(), JOIN, None, None);
    // The place's stand point: 300 mm in front of it.
    let stand = Vec3::new(point.x, 0, point.z + 300_000);
    send(20, bo(), "eden:walk", Some(ground()), Some(stand));
    let taken = send(TAKE_AT, ada(), "test:take", Some(thing), None);
    let sat = sit_at.map(|t| send(t, bo(), "eden:sit", Some(thing), None));
    let (done, ran) = std::sync::mpsc::channel();
    w.events
        .send(answers::Event::RunTo {
            tick: TAKE_AT + 200,
            done,
        })
        .unwrap();
    let ran = ran.recv().expect("the world ran");
    let answer = |rx: std::sync::mpsc::Receiver<Vec<u8>>| loop {
        let frame = rx
            .recv_timeout(Duration::from_secs(20))
            .expect("an answer by the run's end");
        if answers::is_progress(&frame) {
            continue;
        }
        let Value::Map(m) = decode(&frame).unwrap().value else {
            panic!("a frame")
        };
        let Some(Value::Map(a)) = m.get(&2) else {
            panic!("an answer")
        };
        break match (a.get(&3), a.get(&4)) {
            (Some(Value::Uint(1)), _) => Ok(()),
            (Some(Value::Uint(2)), Some(Value::Text(t))) => Err(t.as_str().to_owned()),
            other => panic!("an answer: {other:?}"),
        };
    };
    let (taken, sat) = (answer(taken), sat.map(answer));
    w.stop();
    let log = store.0.lock().unwrap().bytes.clone();
    let written = recover(&log)
        .unwrap()
        .records
        .iter()
        .filter(|r| !sim::recorder::is_input(r))
        .flat_map(|r| Part::read(r).unwrap().effects)
        .find(|e| {
            matches!(&e.body, Body::Transfer(replica::effects::TransferRec::Leave { node, .. })
                if *node == thing)
        })
        .map(|e| e.envelope.at / 50_000);
    (taken, sat, written, ran.seated)
}

/// The tick Ada's take arrives at ([`raced`]), long after Bo's walk.
const TAKE_AT: i64 = 500;

/// #8725 at the write: whichever tick Bo's sit on a place of `thing` falls in beside Ada's take of it, Bo is never in a
/// thing in Ada's hands. Whoever is written first has it: the other is refused by name, and at least one sit of the
/// sweep falls between the take's check and its write, where only the second question finds it.
fn a_sit_beside_a_take(thing: Id, point: Vec3) {
    let (taken, _, at, _) = raced(thing, point, None);
    taken.expect("the take alone");
    let at = at.expect("the take alone is written");
    let mut other = Vec::new();
    let (mut sitter, mut taker) = (0, 0);
    for sit_at in at - 5..=at + 2 {
        let (taken, sat, written, seated) = raced(thing, point, Some(sit_at));
        let sat = sat.expect("a sit was asked");
        println!(
            "take written at {at} alone; sit at {sit_at}: {sat:?}; take {taken:?} {written:?}"
        );
        match (&taken, &sat) {
            (Err(why), Ok(())) if why == "thing-in-use" => {
                assert_eq!((written, seated.len()), (None, 1), "sit at {sit_at}");
                sitter += 1;
            }
            (Ok(()), Err(why)) if why == "thing-not-at-rest" => {
                assert!(seated.is_empty(), "sit at {sit_at}: {seated:?}");
                taker += 1;
            }
            _ => other.push((sit_at, taken, sat)),
        }
    }
    assert!(
        other.is_empty(),
        "a body in a thing carried off, or a refusal that names neither: {other:?}"
    );
    assert!(
        sitter > 0 && taker > 0,
        "each first once: {sitter}, {taker}"
    );
}

/// [`a_sit_beside_a_take`] for a thing walkers go round, whose take waits for the walkers' maps before its write, with
/// the sitter on the ground those maps cut again.
#[test]
fn i8725_a_sit_between_a_held_takes_check_and_its_write_keeps_the_thing() {
    let s = first_spot();
    a_sit_beside_a_take(crate_(), Vec3::new(s.x - 700_000, 450_000, s.z - 1_000_000));
}

/// The same with the sitter 20 m off, outside that ground, where no check of the maps notices the sit.
#[test]
fn i8725_a_sit_no_map_check_notices_keeps_the_thing_of_a_held_take() {
    let s = first_spot();
    a_sit_beside_a_take(
        crate_(),
        Vec3::new(s.x - 700_000, 450_000, s.z - 20_000_000),
    );
}

/// [`a_sit_beside_a_take`] for a thing with no boxes, whose take is written at the end of the tick it is checked in.
#[test]
fn i8725_a_sit_in_the_tick_of_a_takes_check_keeps_the_thing() {
    let s = first_spot();
    a_sit_beside_a_take(vessel(), Vec3::new(s.x + 300_000, 450_000, s.z - 1_100_000));
}
