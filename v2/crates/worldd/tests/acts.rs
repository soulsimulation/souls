//! Engine v2 C2 (#3366): Soul Actions acts in a running world, through the world's end of the gateway's socket (I1's
//! framing), on N2's test world with two bodies that are nodes of the tree. Each intent gets one answer.
//!
//! - A2: a form's take puts a thing in the body's hand (B4's transfer, F4's take step) and a put sets it into a
//!   rack's slot; each is one receipt, and the log replayed holds the thing in the hand, then in the slot.
//! - A3: a joint activity's propose, join (both), start and leave (both), each one receipt; an offer (E8) accepted and
//!   another declined, each one receipt.
//! - A4: two Souls carry a plank together: a carry activity both join and start, the lift, both walk 3 m, the
//!   carry sampled each tick between them, and the set-down; the plank ends on the ground where they stopped.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;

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
use worldd::answers::{self, Config};
use worldd::bodies::Bodies;
use worldd::checkers::Rules;

thread_local! {
    /// The acts that had their one progress answer (C20) on this test's thread.
    static PROGRESSED: std::cell::RefCell<std::collections::BTreeSet<(Vec<u8>, u64)>> =
        std::cell::RefCell::default();
}

/// Whether `frame` is an act's progress answer (C20, W11 #4087), which the answer helpers read past. An act has at
/// most one (but a list whose walk was blocked, one for each alternative started, #8276): a second fails the test.
fn progress_once(frame: &[u8]) -> bool {
    let Some(key) = answers::progress_of(frame) else {
        return false;
    };
    let first = PROGRESSED.with(|p| p.borrow_mut().insert(key));
    assert!(first, "a second progress answer for one act");
    true
}

const LINEAGE: Scope = Scope([0xc2; 16]);

fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}

fn full(plain: &str, n: u8) -> String {
    format!("{plain}@1220{}{n:02x}", "00".repeat(31))
}

const PLACE: &str = "souls:place";
const WALKER: &str = "test:walker";
const VESSEL: &str = "test:vessel";
const RACK: &str = "test:rack";
const PLANK: &str = "test:plank";
const PAIR: &str = "test:pair";
const CARRY: &str = "test:carry";
const COURT: &str = "test:court";
const CAN: &str = "test:can";
const CIRCLE: &str = "test:circle";
/// An open ground under the zone's place, and a thing of walls on it (R2 off the clock: the fixed geometry a carry
/// reads, `sim::activity::carry::Fixed::of`).
const OPEN_GROUND: &str = "eden:ground";
const WALLS: &str = "test:walls";
const BAR: &str = "test:bar";
const LIFT: &str = "test:lift";
const WHEEL: &str = "test:wheel";
// W14 (#4090): a planter, a kettle, and Mars things that borrow entries by their map row (field 27).
const PLANTER: &str = "test:planter";
const MARS_CAN: &str = "mars:can";
const MARS_SINK: &str = "mars:sink";
const KETTLE: &str = "test:kettle";
/// #8267: a meadow as a world's map places it, a kind of its own that borrows Eden's wildflowers entry (field 27), and
/// the flower its pick makes.
const MEADOW: &str = "mars:meadow";
const CUT_FLOWER: &str = "eden:cut_flower";
/// #7192: a seat of two places that two forms take, as Eden's sofa's `sit` and `flop` do.
const SOFA: &str = "test:sofa";

/// The kinds in pinned order: (plain name, full name).
fn kinds() -> Vec<(&'static str, String)> {
    [
        PLACE,
        WALKER,
        VESSEL,
        RACK,
        PLANK,
        PAIR,
        CARRY,
        COURT,
        CAN,
        CIRCLE,
        OPEN_GROUND,
        WALLS,
        BAR,
        LIFT,
        WHEEL,
        PLANTER,
        MARS_CAN,
        MARS_SINK,
        KETTLE,
        SOFA,
        MEADOW,
        CUT_FLOWER,
        // #8301: the shared meal's bread, Eden's roll by its own name.
        "eden:bread_roll",
        // #8745: a board and its papers, and a made-up table that sorts tags onto hooks, and a closed
        // locker.
        "eden:collage_board",
        "eden:collage_paper",
        "test:pegs",
        "test:sorter",
        "test:tag",
        "test:locker",
        "test:cup_rail",
        "test:tray",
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
            // its eyes, as Eden's body has them: `play_music` looks at the playing (#8134, a DJ's part #8133)
            r("souls:eyes", Class::Gaze, None),
            r("souls:voice", Class::Voice, None),
        ],
    }
}

/// N2's test world as a town and its ground: the replica's zone is rooted at a place over that ground ([`zone_place`]),
/// so a body the town stands on the ground stands on the ground's node, as in a served world. Its doors carry the
/// world's header and kinds, as a served world's town does: a crew's lift and landing are written to it (#7128).
fn town() -> (Town, Id) {
    let (town, nodes) = town_named();
    (town, nodes["ground"])
}

/// [`town`], with the test world's nodes by name (`building/floor-0`, ...).
fn town_named() -> (Town, BTreeMap<String, Id>) {
    town_from(&testworld::generate(1, 0).expect("the test world").text)
}

/// [`town_named`] from the facts `text`.
fn town_from(text: &str) -> (Town, BTreeMap<String, Id>) {
    let Import {
        tree,
        mut rules,
        nodes,
        ..
    } = import_eden::load(text).expect("the test world loads");
    // The world's own kinds too, and its ground admits what the world's does (its activities): the town takes the
    // parts the world writes to it.
    let world_rules = tree_rules();
    let admits = world_rules.kinds[&fullname(OPEN_GROUND)].children.clone();
    for (name, kind) in &mut rules.kinds {
        if name.starts_with(&format!("{OPEN_GROUND}@")) {
            kind.children.extend(admits.iter().cloned());
        }
    }
    rules.kinds.extend(world_rules.kinds);
    let next = tree.to_state().next;
    let ground = nodes["ground"];
    let doors = Doors::new(header(zone_place()), rules, next);
    let town = Town::new(tree, ground, doors).expect("the town");
    (town, nodes)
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
fn vessel() -> Id {
    id(3)
}
fn rack() -> Id {
    id(4)
}
fn plank() -> Id {
    id(5)
}
fn court() -> Id {
    id(6)
}
/// #4086: three watering cans south of the first walker, 100 m, 2.2 m and 1.5 m away (a can's reach from a body is
/// its half size, 0.38 m, and 1.5 m).
fn far_can() -> Id {
    id(7)
}
fn beyond_can() -> Id {
    id(8)
}
fn near_can() -> Id {
    id(9)
}
fn planter() -> Id {
    id(30)
}
fn mars_can() -> Id {
    id(31)
}
fn mars_sink() -> Id {
    id(32)
}
fn kettle() -> Id {
    id(33)
}
fn meadow() -> Id {
    id(34)
}
/// A created thing whose map row borrows `entry` (field 27, as a world's map names it), with `more` fields.
fn borrowing((parent, change): (Id, Change), entry: &str, more: &[(u64, Value)]) -> (Id, Change) {
    let Change::Create {
        node,
        kind,
        pose,
        audience,
        mut fields,
    } = change
    else {
        unreachable!("a create")
    };
    fields.insert(import_eden::F_ENTRY, Value::Text(name(entry)));
    fields.extend(more.iter().cloned());
    (
        parent,
        Change::Create {
            node,
            kind,
            pose,
            audience,
            fields,
        },
    )
}
fn south(by: i64) -> Vec3 {
    Vec3::new(at1().x, 0, at1().z - by)
}

/// Where the bodies stand on the test world's open ground, west of the square, µm.
fn at1() -> Vec3 {
    Vec3::new(-40_000_000, 0, 30_000_000)
}
fn at2() -> Vec3 {
    Vec3::new(-42_700_000, 0, 30_000_000)
}

fn header(zone: Id) -> Header {
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/c2-acts/1").to_bytes()),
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

/// The world's rules (T2): the ground takes bodies, things and activities; a walker holds a thing in each hand; the
/// vessel is held in one hand, the plank in two; the rack and the carry each have a slot for a thing.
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
    let only = |slots: &[&[&str]]| Kind {
        slots: (1..)
            .zip(slots)
            .map(|(s, l)| (s, l.iter().map(|k| (*k).to_owned()).collect()))
            .collect(),
        ..k("thing", &[], &[], None)
    };
    TreeRules {
        kinds: BTreeMap::from([
            (
                fullname(PLACE),
                k("place", &["body", "thing", PAIR, CARRY], &[], None),
            ),
            (fullname(WALKER), k("family", &[], &[1, 2], None)),
            (fullname(VESSEL), k("thing", &[], &[], Some(1))),
            (fullname(RACK), k("thing", &[], &[1], None)),
            (fullname(PLANK), k("thing", &[], &[], Some(2))),
            (fullname(PAIR), k("activity", &[], &[], None)),
            (fullname(CARRY), k("activity", &[], &[1], None)),
            (fullname(COURT), k("thing", &[], &[], None)),
            (fullname(CAN), k("thing", &[], &[], Some(1))),
            (fullname(PLANTER), k("thing", &[], &[], None)),
            (fullname(MARS_CAN), k("thing", &[], &[], Some(1))),
            (fullname(MARS_SINK), k("thing", &[], &[], None)),
            (fullname(KETTLE), k("thing", &[], &[], None)),
            (
                fullname(CIRCLE),
                Kind {
                    slots: BTreeMap::from([(1, BTreeSet::from(["family".to_owned()]))]),
                    ..k("thing", &[], &[], None)
                },
            ),
            (
                fullname(OPEN_GROUND),
                k("place", &["body", "thing", PAIR, CARRY], &[], None),
            ),
            (fullname(WALLS), k("thing", &[], &[], None)),
            // #8745: the board's six patches, the hooks and the body's place beside them, and the locker's shelf.
            (
                fullname("eden:collage_board"),
                k("thing", &[], &[1, 2, 3, 4, 5, 6], Some(1)),
            ),
            (
                fullname("eden:collage_paper"),
                k("thing", &[], &[], Some(1)),
            ),
            (
                fullname("test:pegs"),
                Kind {
                    slots: BTreeMap::from([
                        (1, BTreeSet::from(["thing".to_owned()])),
                        (2, BTreeSet::from(["thing".to_owned()])),
                        (3, BTreeSet::from(["family".to_owned()])),
                    ]),
                    ..k("thing", &[], &[], None)
                },
            ),
            (fullname("test:sorter"), k("thing", &[], &[], None)),
            (fullname("test:tag"), k("thing", &[], &[], Some(1))),
            (fullname("test:locker"), k("thing", &[], &[1], None)),
            // Places that take some kinds alone: no tag on the rail, and one in a tray's second place.
            (fullname("test:cup_rail"), only(&[&["test:cup"]])),
            (fullname("test:tray"), only(&[&["test:cup"], &["test:tag"]])),
            (
                fullname(WHEEL),
                Kind {
                    slots: (1..=4)
                        .map(|s| (s, BTreeSet::from(["family".to_owned()])))
                        .collect(),
                    ..k("thing", &[], &[], None)
                },
            ),
            (
                fullname(LIFT),
                Kind {
                    slots: BTreeMap::from([(1, BTreeSet::from(["family".to_owned()]))]),
                    ..k("thing", &[], &[], None)
                },
            ),
            (
                fullname(SOFA),
                Kind {
                    slots: (1..=2)
                        .map(|s| (s, BTreeSet::from(["family".to_owned()])))
                        .collect(),
                    ..k("thing", &[], &[], None)
                },
            ),
            (
                fullname(BAR),
                Kind {
                    slots: BTreeMap::from([
                        (1, BTreeSet::from(["family".to_owned()])),
                        (2, BTreeSet::from(["family".to_owned()])),
                    ]),
                    ..k("thing", &[], &[], None)
                },
            ),
        ]),
        souls: [w1(), w2()].into(),
        audiences: BTreeMap::new(),
    }
}

/// An activity kind of two roles that claim only the voice, so its members walk and use their hands while in it.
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

/// The forms' entries (`souls-entry/1`): the vessel's take and the rack's put.
fn entries() -> Json {
    let vessel = parse(
        &r#"{ "format": "souls-entry/1", "kind": "test:vessel", "owner": "thing",
      "points": { "grip": { "role": "grip", "at_mm": [0, 100, 0] } },
      "forms": { "take": { "who": "anyone", "steps": [{ "step": "take", "move": "press", "at": "grip" }] },
        "sip": { "who": "anyone", "steps": [{ "step": "move", "move": "consume", "at": "grip" }] },
        "chime": { "who": "anyone", "starts": "act", "steps": [],
          "effects": [{ "change": "timer", "form": "hum", "after_us": 2000000, "event": "will_hum" }] },
        "hum": { "who": "world", "starts": "timer", "steps": [], "effects": [] },
        "discard": { "who": "anyone", "steps": [{ "step": "use_held" }],
          "effects": [{ "change": "remove", "what": "this", "event": "discarded" }] },
        "consume_late": { "who": "anyone", "steps": [{ "step": "wait", "us": 300000 }, { "step": "use_held" }],
          "effects": [{ "change": "create", "kind": "GHOST", "into": "actor_hand", "event": "haunted" },
            { "change": "remove", "what": "this", "event": "consumed" }] },
        "rest_by": { "who": "anyone",
          "steps": [{ "step": "settle", "posture": "sit" }, { "step": "wait", "us": 500000 }, { "step": "rise" }] } } }"#
            .replace("GHOST", &full("test:ghost", 0xff)),
    )
    .unwrap();
    // A create names its kind pinned (C25's `stock`).
    // #3991: a bell's ring (by hand, as a thaumatrope's disc is released, or at once) sets `ringing` and a timer whose
    // world form, with no steps, clears it.
    let rack = parse(
        &r#"{ "format": "souls-entry/1", "kind": "test:rack", "owner": "thing",
      "state": { "ringing": { "n": 28, "type": "bool", "default": false, "audience": { "rule": "everyone" } } },
      "points": { "edge": { "role": "rest", "at_mm": [0, 400, 0] }, "stand": { "role": "stand", "at_mm": [0, 0, -430] },
        "yonder": { "role": "stand", "at_mm": [-5500, 0, 340] },
        "by_end": { "role": "stand", "at_mm": [1500, 0, 600], "yaw_mdeg": 180000 } },
      "slots": { "rest": { "admits": "thing" }, "far": { "admits": "thing", "at_mm": [3000, 900, 0] },
        "end": { "admits": "thing", "at_mm": [1500, 900, 0] } },
      "forms": {
        "put_far": { "who": "anyone", "starts": "act", "takes": { "item": { "type": "thing", "select": { "of": "things",
            "in": "held", "anchor": "me", "order": "nearest", "rank": 1 } } },
          "needs": [{ "need": "held_by_actor", "thing": { "arg": "item" } }], "steps": [{ "step": "walk_to", "point": "stand" }],
          "effects": [{ "change": "reparent", "what": { "arg": "item" }, "into": "far", "event": "put_far" }] },
        "put_end": { "who": "anyone", "starts": "act", "takes": { "item": { "type": "thing", "select": { "of": "things",
            "in": "held", "anchor": "me", "order": "nearest", "rank": 1 } } },
          "needs": [{ "need": "held_by_actor", "thing": { "arg": "item" } }], "steps": [{ "step": "walk_to", "point": "stand" }],
          "effects": [{ "change": "reparent", "what": { "arg": "item" }, "into": "end", "event": "put_end" }] },
        "ring_by_hand": { "who": "anyone", "starts": "act", "steps": [{ "step": "walk_to", "point": "stand" },
            { "step": "move", "move": "press", "at": "edge" }],
          "effects": [{ "change": "set", "field": "ringing", "to": true, "event": "rang" },
            { "change": "timer", "form": "fade", "after_us": 1000000, "event": "will_fade" }] },
        "edge_round": { "who": "anyone", "starts": "act", "steps": [{ "step": "move", "move": "press", "at": "edge" },
            { "step": "walk_to", "point": "yonder" }], "effects": [] },
        "ring_holding": { "who": "anyone", "starts": "act", "needs": [{ "need": "hand", "holds": "test:vessel" }],
          "steps": [{ "step": "move", "move": "press", "at": "edge" }], "effects": [] },
        "ring": { "who": "anyone", "starts": "act", "steps": [],
          "effects": [{ "change": "set", "field": "ringing", "to": true, "event": "rang" },
            { "change": "timer", "form": "fade", "after_us": 2000000, "event": "will_fade" }] },
        "hush": { "who": "anyone", "starts": "act", "steps": [],
          "effects": [{ "change": "set", "field": "ringing", "to": false, "event": "hushed" }] },
        "ring_twice": { "who": "anyone", "starts": "act", "steps": [],
          "effects": [{ "change": "set", "field": "ringing", "to": true, "event": "rang" },
            { "change": "timer", "form": "echo", "after_us": 1000000, "event": "will_echo" },
            { "change": "timer", "form": "fade", "after_us": 2000000, "event": "will_fade" }] },
        "echo": { "who": "world", "starts": "timer", "steps": [],
          "needs": [{ "need": "state", "field": "ringing", "is": false }],
          "effects": [{ "change": "set", "field": "ringing", "to": true, "event": "echoed" }] },
        "strike": { "who": "anyone", "starts": "act", "steps": [],
          "needs": [{ "need": "state", "field": "ringing", "is": false }],
          "effects": [{ "change": "set", "field": "ringing", "to": true, "event": "rang" }] },
        "fade": { "who": "world", "starts": "timer", "steps": [],
          "needs": [{ "need": "state", "field": "ringing", "is": true }],
          "effects": [{ "change": "set", "field": "ringing", "to": false, "event": "faded" }] }, "put": { "who": "anyone",
        "steps": [{ "step": "put", "move": "press", "at": "edge", "what": { "arg": "item" }, "slot": "rest" }] },
        "stow": { "who": "anyone", "takes": { "item": { "type": "thing", "select": { "of": "things", "in": "held",
            "anchor": "me", "order": "nearest", "rank": 1 } } },
          "needs": [{ "need": "held_by_actor", "thing": { "arg": "item" } }],
          "steps": [{ "step": "put", "move": "press", "at": "edge", "what": { "arg": "item" }, "slot": "rest" }] },
        "stow_listed": { "who": "anyone", "takes": { "item": { "type": "thing", "select": { "of": "things",
            "kind": ["test:none", "test:vessel"], "in": "held", "anchor": "me", "order": "nearest", "rank": 1 } } },
          "needs": [{ "need": "held_by_actor", "thing": { "arg": "item" } }],
          "steps": [{ "step": "put", "move": "press", "at": "edge", "what": { "arg": "item" }, "slot": "rest" }] },
        "post": { "who": "anyone", "starts": "act", "takes": { "letter": { "type": "thing", "select": { "of": "things",
            "kind": "test:letter", "in": "here", "anchor": "me", "order": "nearest", "rank": 1 } } },
          "needs": [{ "need": "held_by_actor", "thing": { "arg": "letter" } }], "steps": [], "effects": [] },
        "stock": { "who": "anyone", "steps": [],
          "effects": [{ "change": "create", "kind": "PLANK", "into": "rest", "event": "stocked" }] },
        "overstock": { "who": "anyone", "steps": [],
          "effects": [{ "change": "create", "kind": "GHOST", "into": "rest", "event": "haunted" }] },
        "overstock_late": { "who": "anyone", "steps": [{ "step": "wait", "us": 300000 }],
          "effects": [{ "change": "create", "kind": "GHOST", "into": "rest", "event": "haunted" }] },
        "haunt": { "who": "anyone", "steps": [],
          "effects": [{ "change": "timer", "form": "haunt_again", "after_us": 1, "event": "haunting" }] },
        "haunt_again": { "who": "anyone", "steps": [],
          "effects": [{ "change": "create", "kind": "GHOST", "into": "rest", "event": "haunted" },
            { "change": "timer", "form": "haunt_again", "after_us": 1, "event": "again" }] } } }"#
            .replace("PLANK", &fullname(PLANK))
            .replace("GHOST", &full("test:ghost", 0xff)),
    )
    .unwrap();
    // A game of two ends, as a frisbee is played (#3888): each player takes an end; whoever holds the disc throws
    // it to the other end, which needs a player there (a `linked` need only the world can read).
    let court = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:court", "owner": "thing",
      "state": { "disc": { "n": 28, "type": "enum", "values": ["end_a", "end_b"], "default": "end_a",
        "audience": { "rule": "everyone" } } },
      "links": { "end_a": { "n": 1, "from": "body", "most": 1, "audience": { "rule": "everyone" } },
        "end_b": { "n": 2, "from": "body", "most": 1, "audience": { "rule": "everyone" } } },
      "forms": {
        "play_at_end_a": { "who": "anyone", "starts": "act", "needs": [{ "need": "unlinked", "link": "end_a" }],
          "steps": [], "effects": [{ "change": "link", "link": "end_a", "from": "actor", "event": "joined" }] },
        "play_at_end_b": { "who": "anyone", "starts": "act", "needs": [{ "need": "unlinked", "link": "end_b" }],
          "steps": [], "effects": [{ "change": "link", "link": "end_b", "from": "actor", "event": "joined" }] },
        "throw_from_end_a_to_end_b": { "who": { "link": "end_a" }, "starts": "act",
          "needs": [{ "need": "state", "field": "disc", "is": "end_a" }, { "need": "linked", "link": "end_b" }],
          "steps": [], "effects": [{ "change": "set", "field": "disc", "to": "end_b", "event": "threw" }] } } }"#,
    )
    .unwrap();
    // The watering can's own take (`content/kinds/garden/watering_can.json`): no move and no walk before its hand
    // step, and a free hand its one need (#4086).
    let can = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:can", "owner": "thing",
      "points": { "grip": { "role": "grip", "at_mm": [0, 305, 0] } },
      "geometry": { "bounds_mm": [760, 360, 240] },
      "forms": { "take": { "who": "anyone", "starts": "act", "needs": [{ "need": "hand", "free": true }],
        "steps": [{ "step": "take" }],
        "effects": [{ "change": "reparent", "what": "this", "into": "actor_hand", "event": "taken" }] } },
      "motion": { "how": "one_hand" }, "loose": { "ever": true } }"#,
    )
    .unwrap();
    // 0.135 C4: only a load is carried, a kind whose entry states its size, grips and crew: a 2 m plank, held at
    // its ends.
    let plank = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:plank", "owner": "thing",
      "points": { "end_a": { "role": "grip", "at_mm": [-1000, 25, 0] }, "end_b": { "role": "grip", "at_mm": [1000, 25, 0] } },
      "geometry": { "bounds_mm": [2000, 50, 300] } }"#,
    )
    .unwrap();
    // A gesture on the body itself, a hand move with no walk (#4171: sent while its Soul walks); and the body's own
    // `dance` as Eden's humanoid has it, needing empty hands, which a role's part runs (#6482), and its `play_music` (#8134), a band player's and a DJ's part (#8133).
    let walker = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:walker", "owner": "thing",
      "forms": { "wave": { "who": "anyone", "steps": [{ "step": "move", "move": "wave" }] },
        "jump": { "who": "anyone", "steps": [{ "step": "move", "move": "jump" }] },
        "dance": { "who": "anyone", "starts": "act", "takes": { "for": { "type": "count" } },
          "needs": [{ "need": "hand", "empty": true, "says": "put_down_first" }],
          "steps": [{ "step": "move", "move": "dance", "for_s": { "arg": "for", "default": 3600 } }], "effects": [] },
        "play_music": { "who": "anyone", "starts": "act", "takes": { "for": { "type": "count" } },
          "steps": [{ "step": "move", "move": "play_music", "for_s": { "arg": "for", "default": 3600 } }], "effects": [] } } }"#,
    )
    .unwrap();
    // W14 (#4090): a planter watered with a can in hand, a kettle filled from the nearest tap on its ground, and the
    // tap whose entry a Mars sink borrows.
    let planter = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:planter", "owner": "thing",
      "state": { "water": { "n": 28, "type": "int", "default": 0, "min": 0, "max": 9, "audience": { "rule": "everyone" } } },
      "forms": { "water": { "who": "anyone", "starts": "act", "needs": [{ "need": "hand", "holds": "test:can" }],
        "steps": [], "effects": [{ "change": "set", "field": "water", "to": 1, "event": "watered" }] },
        "push": { "who": "anyone", "starts": "act", "takes": { "who": { "type": "thing" } },
          "steps": [{ "step": "move", "move": "press", "toward": { "arg": "who" } }], "effects": [] },
        "press_here": { "who": "anyone", "starts": "act",
          "steps": [{ "step": "move", "move": "press", "at": "soil", "from": "here" }], "effects": [] } },
      "points": { "soil": { "role": "contact", "at_mm": [0, 372, 0] } } }"#,
    )
    .unwrap();
    let kettle = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:kettle", "owner": "thing",
      "state": { "water": { "n": 28, "type": "int", "default": 0, "min": 0, "max": 1700, "audience": { "rule": "everyone" } } },
      "forms": { "fill": { "who": "anyone", "starts": "act",
        "takes": { "from": { "type": "thing",
          "select": { "of": "things", "kind": "test:tap", "in": "parent", "anchor": "me", "order": "nearest", "rank": 1 } } },
        "needs": [{ "need": "state", "field": "water", "at_most": 0 }], "steps": [],
        "effects": [{ "change": "transfer", "field": "water", "from": { "arg": "from" }, "into": "this",
          "amount": "room", "event": "filled" }] } } }"#,
    )
    .unwrap();
    let tap = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:tap", "owner": "thing",
      "state": { "water": { "n": 28, "type": "int", "default": 1000000, "min": 0, "audience": { "rule": "everyone" } } },
      "forms": { "draw": { "who": "anyone", "starts": "act", "steps": [],
        "effects": [{ "change": "set", "field": "water", "by": -100, "event": "drew" }] } } }"#,
    )
    .unwrap();
    // #8185: a letter's own take, so a post with none near says "in hand" (no letter is placed in the test world).
    let letter = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:letter", "owner": "thing",
      "forms": { "take": { "who": "anyone", "starts": "act", "needs": [{ "need": "hand", "free": true }],
        "steps": [{ "step": "take" }],
        "effects": [{ "change": "reparent", "what": "this", "into": "actor_hand", "event": "taken" }] } } }"#,
    )
    .unwrap();
    Json::Obj(vec![
        ("test:letter".into(), letter),
        (PLANTER.into(), planter),
        (KETTLE.into(), kettle),
        ("test:tap".into(), tap),
        (WALKER.into(), walker),
        (VESSEL.into(), vessel),
        (RACK.into(), rack),
        (COURT.into(), court),
        (CAN.into(), can),
        (PLANK.into(), plank),
        (CIRCLE.into(), circle_entry()),
        (LIFT.into(), lift_entry()),
        (WHEEL.into(), wheel_entry()),
        (BAR.into(), bar_entry()),
        (SOFA.into(), sofa_entry()),
        (
            "eden:wildflowers".into(),
            parse(include_str!(
                "../../../../content/kinds/plants/wildflowers.json"
            ))
            .unwrap(),
        ),
        (
            CUT_FLOWER.into(),
            parse(include_str!(
                "../../../../content/kinds/containers/cut_flower.json"
            ))
            .unwrap(),
        ),
    ])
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

/// The world as built, on an open ground under the zone's place: the two walkers, the vessel 300 mm from the first,
/// the rack 400 mm from it, the plank between the two.
fn world() -> Replica {
    world_of(zone_place(), built())
}

/// [`world`]'s changes.
fn built() -> Vec<(Id, Change)> {
    let g = ground();
    let off = |p: Vec3, dx: i64| Vec3::new(p.x + dx, 0, p.z);
    vec![
        create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
        create(w1(), WALKER, g, at1()),
        create(w2(), WALKER, g, at2()),
        create(vessel(), VESSEL, g, off(at1(), 300_000)),
        create(rack(), RACK, g, Vec3::new(at1().x, 0, at1().z + 400_000)),
        create(plank(), PLANK, g, off(at2(), 1_350_000)),
        create(
            court(),
            COURT,
            g,
            Vec3::new(at1().x, 0, at1().z - 2_000_000),
        ),
        create(far_can(), CAN, g, south(100_000_000)),
        create(beyond_can(), CAN, g, south(2_200_000)),
        create(near_can(), CAN, g, south(1_500_000)),
        create(circle(), CIRCLE, g, circle_at()),
        create(bar(), BAR, g, bar_at()),
        create(sofa(), SOFA, g, sofa_at()),
        create(lift(), LIFT, g, lift_at()),
        create(wheel(), WHEEL, g, wheel_at()),
        // W14 (#4090), east of the first walker: the Mars can within its reach, the planter, the Mars sink and the
        // kettle a metre from the sink.
        borrowing(
            create(
                mars_can(),
                MARS_CAN,
                g,
                Vec3::new(at1().x + 1_000_000, 0, at1().z - 600_000),
            ),
            CAN,
            &[],
        ),
        create(
            planter(),
            PLANTER,
            g,
            Vec3::new(at1().x + 2_000_000, 0, at1().z + 1_000_000),
        ),
        borrowing(
            create(
                mars_sink(),
                MARS_SINK,
                g,
                Vec3::new(at1().x + 2_500_000, 0, at1().z - 1_500_000),
            ),
            "test:tap",
            &[(28, Value::Uint(5000))],
        ),
        create(
            kettle(),
            KETTLE,
            g,
            Vec3::new(at1().x + 2_500_000, 0, at1().z - 500_000),
        ),
        // #8267, 10 m south-west of the first walker, clear of the others, its blooms its entry's default.
        borrowing(
            create(meadow(), MEADOW, g, Vec3::new(-48_000_000, 0, 24_000_000)),
            "eden:wildflowers",
            &[],
        ),
    ]
    .into_iter()
    .chain(corner_posts(g))
    .collect()
}

/// N2's test world's ground with `changes` written on it as built.
fn world_of(g: Id, changes: Vec<(Id, Change)>) -> Replica {
    let h = header(g);
    let mut r = Replica::start(h.stored()).expect("a replica");
    let effects: Vec<Value> = changes
        .into_iter()
        .enumerate()
        .map(|(k, (node, change))| {
            Effect {
                envelope: Envelope {
                    sequence: k as u64,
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
            }
            .to_value()
        })
        .collect();
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(h.hash().to_bytes())),
        (2, Value::Array(effects)),
    ])))
    .unwrap();
    r.apply(&Part::read(&part).unwrap())
        .expect("the world as built");
    r
}

fn bodies() -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    bodies_on(town, ground, [(ground, at1()), (ground, at2())])
}

/// [`bodies`], the two walkers standing where `at` says: each a floor (or the ground) and a point in its frame.
fn bodies_on(
    town: Town,
    ground: Id,
    at: [(Id, Vec3); 2],
) -> Result<Bodies, replica::effects::Refusal> {
    let on = |who: Id, (node, p): (Id, Vec3)| {
        let frame = Frame { node, slot: None };
        town.surfaces[&node].place(who, frame, p, Quat::IDENTITY)
    };
    let (p1, p2) = (on(w1(), at[0])?, on(w2(), at[1])?);
    let mut b = Bodies::new(town, 50_000)?;
    b.add_body(humanoid(), p1)?;
    b.add_body(humanoid(), p2)?;
    b.add_place(circle_place(ground))?;
    for p in bar_places(ground) {
        b.add_place(p)?;
    }
    for p in sofa_places(ground) {
        b.add_place(p)?;
    }
    let (cabin, r) = lift_place(ground);
    b.add_place(cabin)?;
    b.slots.trip_ends(lift(), r.ends.clone());
    b.slots.run(lift(), r.slot, &r.course, r.stops, &r.own)?;
    for (p, r) in wheel_places(ground) {
        b.add_place(p)?;
        b.slots.run(wheel(), r.slot, &r.course, r.stops, &r.own)?;
    }
    Ok(b)
}

/// 0.135 E16: a petanque circle's like, a standing slot of two bodies (`most: 2`), 3 m north of the walkers.
fn circle() -> Id {
    id(10)
}
fn circle_at() -> Vec3 {
    Vec3::new(-41_350_000, 0, 33_000_000)
}
fn circle_entry() -> Json {
    parse(
        r#"{ "format": "souls-entry/1", "kind": "test:circle", "owner": "thing",
      "points": { "by": { "role": "stand", "at_mm": [0, 0, -600] } },
      "slots": { "circle": { "admits": "body", "most": 2, "at_mm": [0, 0, 0], "stand": "by" } },
      "geometry": { "bounds_mm": [3000, 100, 3000] },
      "forms": { "play": { "who": "anyone", "starts": "act",
        "takes": { "place": { "type": "slot",
          "select": { "of": "free_slots", "in": "this", "anchor": "me", "order": "nearest", "rank": 1 } } },
        "needs": [{ "need": "slot_free", "slot": { "arg": "place" } }],
        "steps": [{ "step": "walk_to", "point": { "arg": "place" } }],
        "effects": [{ "change": "reparent", "what": "actor", "into": { "arg": "place" }, "event": "took_a_place" }] },
        "dance": { "who": "anyone", "starts": "act",
        "takes": { "place": { "type": "slot",
          "select": { "of": "free_slots", "in": "this", "anchor": "me", "order": "nearest", "rank": 1 } } },
        "needs": [{ "need": "slot_free", "slot": { "arg": "place" } }],
        "steps": [{ "step": "walk_to", "point": { "arg": "place" } }, { "step": "move", "move": "dance", "for_s": 4 }],
        "effects": [{ "change": "link", "link": "dancer", "from": "actor", "event": "joined_the_dance" },
          { "change": "reparent", "what": "actor", "into": { "arg": "place" }, "event": "stood_in_the_circle" }] },
        "join": { "who": "anyone", "starts": "act",
        "takes": { "place": { "type": "slot",
          "select": { "of": "free_slots", "in": "this", "anchor": "me", "order": "nearest", "rank": 1 } } },
        "needs": [{ "need": "slot_free", "slot": { "arg": "place" } }],
        "steps": [{ "step": "walk_to", "point": { "arg": "place" } }],
        "effects": [{ "change": "link", "link": "dancer", "from": "actor", "event": "joined_the_dance" },
          { "change": "reparent", "what": "actor", "into": { "arg": "place" }, "event": "stood_in_the_circle" }] } },
      "links": { "dancer": { "n": 1, "from": "body", "most": 2, "audience": { "rule": "everyone" } } } }"#,
    )
    .unwrap()
}
/// The circle's seat as a served world registers it: its point, its stand point 600 mm south, and its other place.
fn circle_place(ground: Id) -> sim::slots::PlaceAt {
    sim::slots::PlaceAt {
        thing: circle(),
        place: replica::moves::Place {
            slot: 1,
            height: 0,
            stand: [0, -600_000],
        },
        point: circle_at(),
        facing: Quat::IDENTITY,
        floor: ground,
        more: import_eden::more_places(Vec3::ZERO, 2, Some([3_000_000, 3_000_000]), None),
        turns: Vec::new(),
    }
}

/// #4575: a counter with two places of one body each along z, 5 m south of the circle. Place 1 (`a`) is nearer the
/// walkers than place 2 (`b`), and the walkers stand as far from it as each other, so the nearest free pick gives
/// both of them `a` unless it skips a place another Soul's run is on its way to.
fn bar() -> Id {
    id(11)
}
fn bar_at() -> Vec3 {
    Vec3::new(-41_350_000, 0, 25_000_000)
}
fn bar_entry() -> Json {
    parse(
        r#"{ "format": "souls-entry/1", "kind": "test:bar", "owner": "thing",
      "points": { "a_by": { "role": "stand", "at_mm": [0, 0, 1600] }, "b_by": { "role": "stand", "at_mm": [0, 0, -400] } },
      "slots": { "a": { "admits": "body", "most": 1, "at_mm": [0, 0, 1000], "stand": "a_by" },
        "b": { "admits": "body", "most": 1, "at_mm": [0, 0, -1000], "stand": "b_by" } },
      "geometry": { "bounds_mm": [600, 100, 3000] },
      "forms": { "stand_at": { "who": "anyone", "starts": "act",
        "takes": { "place": { "type": "slot",
          "select": { "of": "free_slots", "in": "this", "anchor": "me", "order": "nearest", "rank": 1 } } },
        "needs": [{ "need": "slot_free", "slot": { "arg": "place" } }],
        "steps": [{ "step": "walk_to", "point": { "arg": "place" } }],
        "effects": [{ "change": "reparent", "what": "actor", "into": { "arg": "place" }, "event": "took_a_place" }] } } }"#,
    )
    .unwrap()
}
/// The counter's two places as a served world registers them, each with its stand point 600 mm north of it.
fn bar_places(ground: Id) -> Vec<sim::slots::PlaceAt> {
    [(1, 1_000_000), (2, -1_000_000)]
        .into_iter()
        .map(|(slot, dz)| sim::slots::PlaceAt {
            thing: bar(),
            place: replica::moves::Place {
                slot,
                height: 0,
                stand: [0, 600_000],
            },
            point: Vec3::new(bar_at().x, 0, bar_at().z + dz),
            facing: Quat::IDENTITY,
            floor: ground,
            more: Vec::new(),
            turns: Vec::new(),
        })
        .collect()
}

/// #7192: a sofa of two seats 5 m west of the first walker, facing +z, each seat 450 mm up with its front 640 mm ahead;
/// `sit` and `flop` take the nearest free seat, `sit_first` its first seat (#7265). `switch` (#8530) walks to `by_lamp`
/// and presses its `lamp`, 3 m east of the first seat, beyond a press's reach from it.
fn sofa() -> Id {
    id(70)
}
fn sofa_at() -> Vec3 {
    Vec3::new(-45_000_000, 0, 30_000_000)
}
fn sofa_entry() -> Json {
    // `posture`: the step that takes the seat, a sit, or a lie along it (#7272).
    let take = |event: &str, posture: &str| {
        format!(
            r#"{{ "who": "anyone", "starts": "act",
          "takes": {{ "seat": {{ "type": "slot",
            "select": {{ "of": "free_slots", "in": "this", "anchor": "me", "order": "nearest", "rank": 1 }} }} }},
          "needs": [{{ "need": "slot_free", "slot": {{ "arg": "seat" }} }}],
          "steps": [{{ "step": "walk_to", "point": {{ "arg": "seat" }} }}, {{ "step": "{posture}", "slot": {{ "arg": "seat" }} }}],
          "effects": [{{ "change": "reparent", "what": "actor", "into": {{ "arg": "seat" }}, "event": "{event}" }}] }}"#
        )
    };
    parse(&format!(
        r#"{{ "format": "souls-entry/1", "kind": "test:sofa", "owner": "thing",
      "points": {{ "front_1": {{ "role": "stand", "at_mm": [-500, 0, 740] }},
        "front_2": {{ "role": "stand", "at_mm": [500, 0, 740] }},
        "by_lamp": {{ "role": "stand", "at_mm": [2600, 0, 700] }},
        "lamp": {{ "role": "contact", "at_mm": [2600, 900, 100] }} }},
      "slots": {{ "seat_1": {{ "admits": "body", "posture": "sit", "most": 1, "at_mm": [-500, 450, 100], "stand": "front_1" }},
        "seat_2": {{ "admits": "body", "posture": "sit", "most": 1, "at_mm": [500, 450, 100], "stand": "front_2" }} }},
      "geometry": {{ "bounds_mm": [1800, 900, 880] }},
      "forms": {{ "sit": {}, "flop": {}, "stretch_out": {}, "sit_first": {},
        "switch": {{ "who": "anyone", "starts": "act",
          "steps": [{{ "step": "walk_to", "point": "by_lamp" }}, {{ "step": "move", "move": "press", "at": "lamp" }}] }} }} }}"#,
        take("sat_down", "sit"),
        take("flopped_down", "sit"),
        take("stretched_out", "lie"),
        // #7265: a sit in one named seat, as a boat's `ride` takes its helm.
        r#"{ "who": "anyone", "starts": "act", "needs": [{ "need": "slot_free", "slot": "seat_1" }],
          "steps": [{ "step": "walk_to", "point": "seat_1" }, { "step": "sit", "slot": "seat_1" }],
          "effects": [{ "change": "reparent", "what": "actor", "into": "seat_1", "event": "sat_down" }] }"#
    ))
    .unwrap()
}
/// The sofa's two seats as a served world registers them.
fn sofa_places(ground: Id) -> Vec<sim::slots::PlaceAt> {
    [(1, -500_000), (2, 500_000)]
        .into_iter()
        .map(|(slot, dx)| sim::slots::PlaceAt {
            thing: sofa(),
            place: replica::moves::Place {
                slot,
                height: 450_000,
                stand: [0, 640_000],
            },
            point: Vec3::new(sofa_at().x + dx, 450_000, sofa_at().z + 100_000),
            facing: Quat::IDENTITY,
            floor: ground,
            more: Vec::new(),
            turns: Vec::new(),
        })
        .collect()
}

/// An answer frame's sequence and its receipt's entries, or its refusal's reason.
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

/// A scripted client on the world's socket, one per Soul.
struct Client(UnixStream, Id, u64, Vec<u8>, Vec<u8>);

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
        self.raw(&bytes);
        self.3 = bytes;
    }

    /// Sends `bytes` as they are: an intent sent again, as the gateway sends the unanswered ones on a reconnect.
    fn raw(&mut self, bytes: &[u8]) {
        self.0
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        self.0.write_all(bytes).unwrap();
    }

    /// The next answer: a receipt's entries, or a refusal's reason. A progress answer (C20, sent as a run starts) is
    /// read past.
    fn answer(&mut self) -> Result<Vec<u64>, String> {
        self.answer_of().1
    }

    /// The next answer, with the sequence of the intent it answers.
    fn answer_of(&mut self) -> (u64, Result<Vec<u64>, String>) {
        let frame = loop {
            let mut len = [0u8; 4];
            self.0.read_exact(&mut len).expect("an answer");
            let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
            self.0.read_exact(&mut frame).unwrap();
            if !progress_once(&frame) {
                break frame;
            }
        };
        self.4 = frame.clone();
        answer_in(&frame)
    }

    /// The last answer's refusal detail (its field 8, UTF-8), when it has one.
    fn detail(&self) -> Option<String> {
        let Value::Map(m) = decode(&self.4).ok()?.value else {
            return None;
        };
        match m.get(&2)? {
            Value::Map(a) => match a.get(&8)? {
                Value::Bytes(b) => String::from_utf8(b.clone()).ok(),
                _ => None,
            },
            _ => None,
        }
    }

    /// Waits for the progress answer of the act just sent (C20: sent in the tick its run starts).
    fn started(&mut self) {
        let mut len = [0u8; 4];
        self.0.read_exact(&mut len).expect("an answer");
        let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
        self.0.read_exact(&mut frame).unwrap();
        assert!(progress_once(&frame), "the act's run started");
    }

    /// One act and its one answer.
    fn act(
        &mut self,
        verb: &str,
        target: Option<Id>,
        p: BTreeMap<u64, Value>,
    ) -> Result<Vec<u64>, String> {
        self.send(verb, target, p);
        self.answer()
    }
}

/// A world serving on a socket, and a client for each Soul.
struct Run {
    world: answers::World,
    store: Mem,
    path: std::path::PathBuf,
}

fn serve(tag: &str) -> (Run, Client, Client) {
    serve_on(tag, Mem::with(Vec::new()))
}

/// [`serve`] on the log `store` holds: a world started again after a stop reads it back.
fn serve_on(tag: &str, store: Mem) -> (Run, Client, Client) {
    serve_as(tag, store, true)
}

/// [`serve_on`], the world given bodies only when `with_bodies` (a world with none takes forms with no steps).
fn serve_as(tag: &str, store: Mem, with_bodies: bool) -> (Run, Client, Client) {
    let mut cfg = Config::new(LINEAGE, 1);
    if with_bodies {
        cfg.bodies = Some(Box::new(|_: &worldd::bodies::Placed| bodies()));
    }
    cfg.engine = Some((
        tree_rules(),
        vec![
            activity(PAIR, ["test:first", "test:second"]),
            activity(CARRY, ["test:front", "test:back"]),
        ],
    ));
    serve_world(tag, world(), entries(), cfg, store)
}

/// World `made` served by `cfg` with the entries `kinds` on the log `store` holds, and its two walkers' Souls.
fn serve_world(
    tag: &str,
    made: Replica,
    kinds: Json,
    cfg: Config,
    store: Mem,
) -> (Run, Client, Client) {
    let rules = Rules {
        kinds: kinds.into(),
        moves: Json::Obj(Vec::new()),
    };
    let world = answers::start(made, rules, store.clone(), cfg).expect("the world starts");
    let path = std::env::temp_dir().join(format!("c2-{tag}-{}.sock", std::process::id()));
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
        Client(s, soul, 0, Vec::new(), Vec::new())
    };
    let (a, b) = (client(w1()), client(w2()));
    (Run { world, store, path }, a, b)
}

impl Run {
    /// The world's replica as of now: the world as built with every logged part applied.
    fn replay(&self) -> Replica {
        self.replay_on(world())
    }

    /// [`Run::replay`] on `r`, the world as built.
    fn replay_on(&self, mut r: Replica) -> Replica {
        let log = self.store.0.lock().unwrap().bytes.clone();
        for rec in recover(&log).unwrap().records {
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

    /// The node an entry created, by its sequence.
    fn created(&self, entries: &[u64], kind: &str) -> Id {
        let log = self.store.0.lock().unwrap().bytes.clone();
        for rec in recover(&log).unwrap().records {
            if sim::recorder::is_input(&rec) {
                continue;
            }
            for e in Part::read(&rec).unwrap().effects {
                if !entries.contains(&e.envelope.sequence) {
                    continue;
                }
                if let Body::Changes(cs) = &e.body {
                    for c in cs {
                        if let Change::Create { node, kind: k, .. } = &c.change
                            && k.as_str() == fullname(kind)
                        {
                            return *node;
                        }
                    }
                }
            }
        }
        panic!("no {kind} created in {entries:?}")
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

fn p(pairs: &[(u64, Value)]) -> BTreeMap<u64, Value> {
    pairs.iter().cloned().collect()
}

#[test]
fn a2_take_and_put_through_the_gateway_each_one_receipt() {
    let (run, mut a, _) = serve("a2");
    let take = a.act("test:take", Some(vessel()), BTreeMap::new());
    println!("A2 take: {take:?}");
    let take = take.expect("the take lands");
    let held = parent(&run.replay(), vessel());
    println!("A2 held: {held:?}");
    assert_eq!(held.0, Some(w1()), "held: a child of the body");
    assert!(matches!(held.1, Some(1 | 2)), "in a hand's slot");
    let item = Value::Array(vec![Value::Array(vec![
        Value::Bytes(b"item".to_vec()),
        vessel().to_value(),
    ])]);
    let put = a.act("test:put", Some(rack()), p(&[(1, item)]));
    println!("A2 put: {put:?}");
    let put = put.expect("the put lands");
    let set = parent(&run.replay(), vessel());
    println!("A2 set: {set:?}");
    assert_eq!(set, (Some(rack()), Some(1)), "in the rack's slot");
    assert!(
        !take.is_empty() && !put.is_empty(),
        "each receipt names its entries"
    );
    // Holding nothing now, a second put is refused by name.
    let item = Value::Array(vec![Value::Array(vec![
        Value::Bytes(b"item".to_vec()),
        vessel().to_value(),
    ])]);
    let again = a.act("test:put", Some(rack()), p(&[(1, item)]));
    println!("A2 put again: {again:?}");
    assert!(again.is_err(), "nothing held: refused");
    run.stop();
}

#[test]
fn a3b_an_activity_played_at_its_thing_is_refused_on_the_open_ground_with_its_detail() {
    let (run, mut a, _b) = serve("a3b");
    // The court's entry plays it through forms on the court: offered on the ground, no member would hold its link.
    let offered = a.act(
        "activity:offer",
        Some(ground()),
        p(&[
            (1, Value::Text(name(&full("test:court_activity", 0xfe)))),
            (2, Value::Text(name("test:end_a"))),
            (3, Value::Array(vec![w2().to_value()])),
        ]),
    );
    let detail = a.detail();
    println!("A3b: {offered:?} {detail:?}");
    assert_eq!(offered, Err("together.at-its-thing".into()));
    assert!(
        detail.is_some_and(|d| d.contains("test:court_activity is played at a test:court")),
        "the refusal says where it is played"
    );
    run.stop();
}

#[test]
fn a3_an_activity_and_an_offer_through_the_gateway_each_one_receipt() {
    let (run, mut a, mut b) = serve("a3");
    let g = ground();
    let kind = |k: &str| (1, Value::Text(name(&fullname(k))));
    let proposed = a
        .act("activity:propose", Some(g), p(&[kind(PAIR)]))
        .expect("proposed");
    let act = run.created(&proposed, PAIR);
    let role = |r: &str| (1, Value::Text(name(r)));
    let j1 = a.act("activity:join", Some(act), p(&[role("test:first")]));
    let j2 = b.act("activity:join", Some(act), p(&[role("test:second")]));
    let started = a.act("activity:start", Some(act), BTreeMap::new());
    let l1 = a.act("activity:leave", Some(act), BTreeMap::new());
    let l2 = b.act("activity:leave", Some(act), BTreeMap::new());
    println!("A3: propose {proposed:?} join {j1:?} {j2:?} start {started:?} leave {l1:?} {l2:?}");
    for (what, r) in [
        ("join", &j1),
        ("join", &j2),
        ("start", &started),
        ("leave", &l1),
        ("leave", &l2),
    ] {
        assert!(
            r.as_ref().is_ok_and(|e| !e.is_empty()),
            "{what}: one receipt"
        );
    }
    let r = run.replay();
    assert!(
        r.tree().handle(act).is_none(),
        "the activity ended with its last member"
    );

    // E8: an offer accepted, another declined.
    let offer = |c: &mut Client| {
        c.act(
            "activity:offer",
            Some(g),
            p(&[
                kind(PAIR),
                (2, Value::Text(name("test:first"))),
                (3, Value::Array(vec![w2().to_value()])),
            ]),
        )
    };
    let o1 = offer(&mut a).expect("offered");
    let first = run.created(&o1, PAIR);
    let accepted = b.act("activity:accept", Some(first), BTreeMap::new());
    let left = a.act("activity:leave", Some(first), BTreeMap::new());
    let left2 = b.act("activity:leave", Some(first), BTreeMap::new());
    let o2 = offer(&mut a).expect("offered again");
    let second = run.created(&o2, PAIR);
    let declined = b.act("activity:decline", Some(second), BTreeMap::new());
    println!(
        "A3 offers: offer {o1:?} accept {accepted:?} leave {left:?} {left2:?}; offer {o2:?} decline {declined:?}"
    );
    accepted.expect("the accept lands");
    declined.expect("the decline lands");
    let r = run.replay();
    assert!(
        r.tree().handle(second).is_none(),
        "declined by everyone asked: the offer ended"
    );
    run.stop();
}

#[test]
fn a4_two_souls_carry_a_plank_together_through_the_gateway() {
    let (run, mut a, mut b) = serve("a4");
    let g = ground();
    let proposed = a
        .act(
            "activity:propose",
            Some(g),
            p(&[(1, Value::Text(name(&fullname(CARRY))))]),
        )
        .expect("proposed");
    let carry = run.created(&proposed, CARRY);
    let role = |r: &str| p(&[(1, Value::Text(name(r)))]);
    a.act("activity:join", Some(carry), role("test:front"))
        .expect("the front joins");
    b.act("activity:join", Some(carry), role("test:back"))
        .expect("the back joins");
    a.act("activity:start", Some(carry), BTreeMap::new())
        .expect("started");
    let lift = a.act("carry:lift", Some(carry), p(&[(1, plank().to_value())]));
    println!("A4 lift: {lift:?}");
    lift.expect("lifted");
    assert_eq!(
        parent(&run.replay(), plank()),
        (Some(carry), Some(1)),
        "the plank rides the carry"
    );
    // #5372: nobody joins a crew while its load is lifted.
    let join = b.act("activity:join", Some(carry), role("test:back"));
    let r = join.expect_err("lifted");
    assert!(r.contains("carry-lifted"), "{r}");
    // Both walk 3 m along x, side by side.
    // #5373: each walk names the crew (walk parameter 4), so whichever starts first walks the whole crew and the
    // other's is already done.
    let to = |p: Vec3| {
        let v = |n: i64| {
            u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
        };
        BTreeMap::from([
            (1, Value::Array(vec![v(p.x + 3_000_000), v(0), v(p.z)])),
            (4, carry.to_value()),
        ])
    };
    a.send("eden:walk", Some(g), to(at1()));
    b.send("eden:walk", Some(g), to(at2()));
    let (wa, wb) = (a.answer(), b.answer());
    println!("A4 walks: {wa:?} {wb:?}");
    wa.expect("the front walked");
    wb.expect("the back walked");
    let down = b.act("carry:set-down", Some(carry), BTreeMap::new());
    println!("A4 set down: {down:?}");
    down.expect("set down");
    let r = run.replay();
    let t = r.tree();
    let n = t.node(t.handle(plank()).unwrap()).unwrap();
    let at = n.place().unwrap().position;
    println!("A4 plank on {:?} at {at:?}", n.parent());
    assert_eq!(n.parent(), Some(g), "set down on the ground");
    // The carry's frame was sampled between its carriers each tick they walked (B9's track, in the log).
    let log = run.store.0.lock().unwrap().bytes.clone();
    let samples = recover(&log)
        .unwrap()
        .records
        .iter()
        .filter(|rec| !sim::recorder::is_input(rec))
        .flat_map(|rec| Part::read(rec).unwrap().effects)
        .filter(|e| {
            matches!(&e.body, Body::Changes(cs)
                if cs.iter().any(|c| matches!(c.change, Change::Motion(ref h) if h.node == carry)))
        })
        .count();
    println!("A4 carry samples: {samples}");
    assert!(samples > 20, "sampled through the walk: {samples}");
    let mid = (at1().x + at2().x) / 2 + 3_000_000;
    assert!(
        (at.x - mid).abs() < 300_000,
        "between the carriers where they stopped: x {} near {mid}",
        at.x
    );
    for c in [&mut a, &mut b] {
        c.act("activity:leave", Some(carry), BTreeMap::new())
            .expect("left");
    }
    run.stop();
}

/// The world's words named `event` in `run`'s log so far: each one's fields.
fn said(run: &Run, event: &str) -> Vec<BTreeMap<u64, Value>> {
    let log = run.store.0.lock().unwrap().bytes.clone();
    recover(&log)
        .unwrap()
        .records
        .iter()
        .filter(|rec| !sim::recorder::is_input(rec))
        .flat_map(|rec| Part::read(rec).unwrap().effects)
        .flat_map(|e| e.events.unwrap_or_default())
        .filter(|ev| ev.name.as_str() == event)
        .map(|ev| ev.fields)
        .collect()
}

/// #5373 (T3 of #5269) through the gateway: bound while loaded. With the plank lifted, a carrier's walk that does not
/// name its crew and an act that is not the crew's (a proposal) are refused `in-a-crew`, try `leave` (T3.2); the
/// back's walk that names the crew walks the whole crew, its front kept in its place, and the front's walk sent as it
/// goes is already done (T3.3, T3.4); the same lift asked again, and a second set-down, are already done (T3.4); a
/// loaded carrier's leave is taken, its load set down (T3.5).
#[test]
fn t3_a_loaded_carrier_walks_only_with_its_crew_and_a_step_asked_twice_is_already_done() {
    let (run, mut a, mut b) = serve("t3-bound");
    let g = ground();
    let proposed = a
        .act(
            "activity:propose",
            Some(g),
            p(&[(1, Value::Text(name(&fullname(CARRY))))]),
        )
        .expect("proposed");
    let carry = run.created(&proposed, CARRY);
    let role = |r: &str| p(&[(1, Value::Text(name(r)))]);
    a.act("activity:join", Some(carry), role("test:front"))
        .expect("the front joins");
    b.act("activity:join", Some(carry), role("test:back"))
        .expect("the back joins");
    a.act("activity:start", Some(carry), BTreeMap::new())
        .expect("started");
    let lift = p(&[(1, plank().to_value())]);
    a.act("carry:lift", Some(carry), lift.clone())
        .expect("lifted");
    b.act("carry:lift", Some(carry), lift.clone())
        .expect("the same lift again: already done");
    let v =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    let east = |at: Vec3, crew: Option<Id>| {
        let mut m = BTreeMap::from([(1, Value::Array(vec![v(at.x + 3_000_000), v(0), v(at.z)]))]);
        if let Some(c) = crew {
            m.insert(4, c.to_value());
        }
        m
    };
    // T3.2: a walk that does not name the crew, and another activity's act, are refused by name with the way out.
    let bare = a.act("eden:walk", Some(g), east(at1(), None));
    assert!(
        bare.as_ref().is_err_and(|r| r.contains("in-a-crew")),
        "{bare:?}"
    );
    let why = a.detail().unwrap_or_default();
    println!("T3 a bare walk: {bare:?}: {why}");
    assert!(why.contains("try: activity:leave"), "{why}");
    let other = b.act(
        "activity:propose",
        Some(g),
        p(&[(1, Value::Text(name(&fullname(PAIR))))]),
    );
    assert!(
        other.as_ref().is_err_and(|r| r.contains("in-a-crew")),
        "{other:?}"
    );
    // A standing order of its own (a follow) is an act of its own too.
    let follow = b.act("souls:follow", Some(w1()), BTreeMap::new());
    assert!(
        follow.as_ref().is_err_and(|r| r.contains("in-a-crew")),
        "{follow:?}"
    );
    // T3.3: the back's walk that names the crew walks it; the front's, sent as it goes, is already done.
    b.send("eden:walk", Some(g), east(at2(), Some(carry)));
    a.send("eden:walk", Some(g), east(at1(), Some(carry)));
    let (wb, wa) = (b.answer(), a.answer());
    println!("T3 walks: back {wb:?}, front {wa:?}");
    wb.expect("the back walks the crew");
    wa.expect("the front's: already done");
    a.act("carry:set-down", Some(carry), BTreeMap::new())
        .expect("set down");
    b.act("carry:set-down", Some(carry), BTreeMap::new())
        .expect("a second set-down: already done");
    let r = run.replay();
    let t = r.tree();
    let at = t
        .node(t.handle(plank()).unwrap())
        .unwrap()
        .place()
        .unwrap()
        .position;
    let mid = (at1().x + at2().x) / 2 + 3_000_000;
    println!("T3 plank set down at {at:?}");
    assert!(
        (at.x - mid).abs() < 300_000,
        "carried 3 m by the back's walk, its front kept beside it: x {} near {mid}",
        at.x
    );
    let steps: Vec<String> = said(&run, "souls:already-done")
        .iter()
        .filter_map(|f| match f.get(&3) {
            Some(Value::Text(t)) => Some(t.as_str().to_owned()),
            _ => None,
        })
        .collect();
    println!("T3 already done: {steps:?}");
    assert_eq!(steps, ["carry:lift", "carry:walk", "carry:set-down"]);
    // T3.5: lifted again, a carrier's leave is taken and the load set down where it is.
    a.act("carry:lift", Some(carry), lift)
        .expect("lifted again");
    b.act("activity:leave", Some(carry), BTreeMap::new())
        .expect("a loaded carrier's leave is taken");
    a.act("activity:leave", Some(carry), BTreeMap::new())
        .expect("left");
    let downs = said(&run, "souls:carry-set-down");
    assert!(
        downs
            .iter()
            .any(|f| f.get(&3) == Some(&Value::Text(name("souls:partner-left")))),
        "set down as its partner left: {downs:?}"
    );
    run.stop();
}

/// C25 (#3496) A1, A3: through the gateway, a form with no steps (the rack's `stock`, which makes a plank in its slot)
/// applies its effect at once: one act, one receipt, the plank in the rack's slot in the log replayed. The vessel's `rest_by` settles the
/// body on the ground, pauses and rises: done. Its `discard` (`use_held`, then a removal) is refused `not-held` while
/// the body does not hold it, and after a take removes it: done.
#[test]
fn c25_no_steps_settle_rise_and_use_held_through_the_gateway() {
    let (run, mut a, _) = serve("c25");
    let stocked = a.act("test:stock", Some(rack()), BTreeMap::new());
    println!("C25 stock: {stocked:?}");
    assert!(!stocked.expect("the stock lands").is_empty(), "one receipt");
    let r = run.replay();
    let t = r.tree();
    let made = t.children(t.handle(rack()).unwrap()).map_or(0, <[_]>::len);
    assert_eq!(made, 1, "a plank in the rack's slot");
    let rested = a.act("test:rest_by", Some(vessel()), BTreeMap::new());
    println!("C25 rest_by: {rested:?}");
    assert!(rested.is_ok(), "settled, paused and rose");
    let early = a.act("test:discard", Some(vessel()), BTreeMap::new());
    println!("C25 discard before a take: {early:?}");
    assert_eq!(early, Err("not-held".to_owned()));
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the take lands");
    let discarded = a.act("test:discard", Some(vessel()), BTreeMap::new());
    println!("C25 discard: {discarded:?}");
    assert!(!discarded.expect("the discard lands").is_empty());
    assert!(
        run.replay().tree().handle(vessel()).is_none(),
        "the vessel is gone"
    );
    run.stop();
}

/// C24 (#3495) A1: a form's `timer` effect is written as the node's timer (one entry), goes on the forms' due list,
/// and when it fires its clear is written and its form starts on the node with the world as actor and runs to its
/// end; the tree holds no timer after.
#[test]
fn c24_a_forms_timer_fires_and_starts_its_form_with_the_world_as_actor() {
    use worldd::acts::{Acts, Args, intent, library};
    let vessel_entry = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:vessel", "owner": "thing",
      "forms": {
        "ring": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
          "effects": [{ "change": "timer", "form": "quiet", "after_us": 200000, "event": "will_quiet" }] },
        "quiet": { "who": "world", "steps": [{ "step": "wait", "us": 50000 }] } } }"#,
    )
    .unwrap();
    let mut r = world();
    let mut b = bodies().expect("the bodies");
    let mut acts = Acts::new(
        Json::Obj(vec![(VESSEL.into(), vessel_entry)]),
        library().expect("the moves"),
        header(ground()),
        Scope([0xc4; 16]),
    );
    let (mut now, mut tick) = (1_000_000_i64, 0u64);
    b.begin(now);
    let ask = intent(id(9000), now + 60_000_000, Actor::Soul(w1()), b"ring");
    let started = acts.start(
        r.tree(),
        Some(&mut b),
        w1(),
        &[(vessel(), "ring".to_owned())],
        &Args::default(),
        ask,
        tick,
        now,
    );
    assert!(
        matches!(started, Ok(sim::forms::Asked::Started(_))),
        "{started:?}"
    );
    let (mut ended, mut timers, mut fired) = (Vec::new(), Vec::new(), Vec::new());
    while ended.len() < 2 && now < 5_000_000 {
        now += 50_000;
        tick += 1;
        let _ = b.step(now);
        acts.tick(r.tree(), Some(&mut b), tick, now);
        let mut out = acts.out();
        for (k, e) in out.iter_mut().enumerate() {
            e.envelope.sequence = r.version() + k as u64;
        }
        if !out.is_empty() {
            let part = sim::commit::write(&mut r, &out).expect("the forms' entries commit");
            for e in &part.effects {
                acts.forms.logged(e);
                if let Body::Timers(t) = &e.body {
                    timers.push((e.envelope.at, t.clone()));
                }
            }
        }
        if r.tree().timers().len() == 1 {
            println!("{now} µs: pending {:?}", r.tree().timers().values().next());
        }
        ended.extend(acts.ended());
        fired.append(&mut acts.fired);
    }
    println!("timer entries: {timers:?}\nfired: {fired:?}\nended: {ended:?}");
    assert_eq!(timers.len(), 2, "set, then cleared as it fired");
    assert!(matches!(
        &fired[..],
        [(_, Ok(sim::forms::Asked::Started(_)))]
    ));
    assert_eq!(ended.len(), 2, "the act's run, then the timer's");
    assert!(ended.iter().all(|(_, how, _)| how == "done"), "{ended:?}");
    assert_eq!(
        ended[1].0, fired[0].0,
        "the timer's run is keyed by the timer"
    );
    assert!(r.tree().timers().is_empty());
}

/// #6369 A4: a stall's take lowers its count by one, the make first, and arms its restock; a second take 100 s later
/// lowers it again and moves the restock's time; 600 s after the first take the count is unchanged, 600 s after the
/// last it is full again. The entry is the market stall's shape on a test kind: its stock, a take with no steps (so no
/// walk) and a world form the timer starts.
#[test]
fn i6369_a_take_lowers_the_stock_and_its_restock_comes_600_s_after_the_last_take() {
    use worldd::acts::{Acts, Args, intent, library};
    let stall = parse(
        &r#"{ "format": "souls-entry/1", "kind": "test:vessel", "owner": "thing",
      "state": { "apples": { "n": 28, "type": "int", "unit": "count", "default": 24, "min": 0, "max": 24,
        "audience": { "rule": "everyone" } } },
      "stock": { "apples": { "kind": "PLANK", "count": "apples", "take": "take_apple" } },
      "forms": {
        "take_apple": { "who": "anyone", "starts": "act",
          "needs": [{ "need": "state", "field": "apples", "at_least": 1 }, { "need": "hand", "free": true }],
          "steps": [],
          "effects": [{ "change": "create", "kind": "PLANK", "into": "actor_hand", "event": "apple_taken" },
            { "change": "timer", "form": "restock", "after_us": 600000000, "event": "restock_due" }] },
        "restock": { "who": "world", "starts": "timer", "needs": [], "steps": [],
          "effects": [{ "change": "set", "field": "apples", "to": 24, "event": "restocked" }] } } }"#
            .replace("PLANK", &fullname(PLANK)),
    )
    .unwrap();
    let mut r = world();
    let mut b = bodies().expect("the bodies");
    let mut acts = Acts::new(
        Json::Obj(vec![(VESSEL.into(), stall)]),
        library().expect("the moves"),
        header(ground()),
        Scope([0x63; 16]),
    );
    let apples = |r: &Replica| {
        let t = r.tree();
        t.handle(vessel())
            .and_then(|h| t.node(h))
            .and_then(|n| n.fields().get(&28).cloned())
    };
    let (mut now, mut tick) = (1_000_000_i64, 0u64);
    b.begin(now);
    // Runs the world to `until` µs, 50 ms a tick (the bodies' period); the runs ended on the way.
    let run_to = |r: &mut Replica,
                  acts: &mut Acts,
                  b: &mut Bodies,
                  now: &mut i64,
                  tick: &mut u64,
                  until: i64| {
        let mut ended = Vec::new();
        while *now < until {
            *now += 50_000;
            *tick += 1;
            let _ = b.step(*now);
            acts.tick(r.tree(), Some(&mut *b), *tick, *now);
            let mut out = acts.out();
            for (k, e) in out.iter_mut().enumerate() {
                e.envelope.sequence = r.version() + k as u64;
            }
            if !out.is_empty() {
                let part = sim::commit::write(r, &out).expect("the forms' entries commit");
                for e in &part.effects {
                    acts.forms.logged(e);
                }
            }
            ended.extend(acts.ended());
            acts.fired.clear();
        }
        ended
    };
    let take = |acts: &mut Acts, r: &Replica, b: &mut Bodies, n: u64, now: i64, tick: u64| {
        let ask = intent(
            id(9100 + n),
            now + 60_000_000,
            Actor::Soul(w1()),
            b"take_apple",
        );
        acts.start(
            r.tree(),
            Some(&mut *b),
            w1(),
            &[(vessel(), "take_apple".to_owned())],
            &Args::default(),
            ask,
            tick,
            now,
        )
    };
    let first = take(&mut acts, &r, &mut b, 1, now, tick);
    assert!(
        matches!(first, Ok(sim::forms::Asked::Started(_))),
        "{first:?}"
    );
    let t1 = now;
    let ended = run_to(
        &mut r,
        &mut acts,
        &mut b,
        &mut now,
        &mut tick,
        t1 + 2_000_000,
    );
    assert!(ended.iter().any(|(_, how, _)| how == "done"), "{ended:?}");
    assert_eq!(apples(&r), Some(Value::Uint(23)), "after a take, 23");
    assert_eq!(r.tree().timers().len(), 1, "the restock is armed");
    run_to(
        &mut r,
        &mut acts,
        &mut b,
        &mut now,
        &mut tick,
        t1 + 100_000_000,
    );
    let second = take(&mut acts, &r, &mut b, 2, now, tick);
    assert!(
        matches!(second, Ok(sim::forms::Asked::Started(_))),
        "{second:?}"
    );
    let t2 = now;
    run_to(
        &mut r,
        &mut acts,
        &mut b,
        &mut now,
        &mut tick,
        t2 + 2_000_000,
    );
    assert_eq!(apples(&r), Some(Value::Uint(22)), "after a second take, 22");
    assert_eq!(r.tree().timers().len(), 1, "one restock, its time moved");
    run_to(
        &mut r,
        &mut acts,
        &mut b,
        &mut now,
        &mut tick,
        t1 + 610_000_000,
    );
    assert_eq!(
        apples(&r),
        Some(Value::Uint(22)),
        "600 s after the first take, nothing yet"
    );
    run_to(
        &mut r,
        &mut acts,
        &mut b,
        &mut now,
        &mut tick,
        t2 + 610_000_000,
    );
    assert_eq!(
        apples(&r),
        Some(Value::Uint(24)),
        "600 s after the last take, full again"
    );
    assert!(r.tree().timers().is_empty());
}

/// #3991: the timers a world fires are kept one tick only, so a timer that sets itself again, fired every 50 ms for
/// ten minutes of world time, never grows [`worldd::acts::Acts::fired`] past one tick's timers.
#[test]
fn i3991_fired_timers_are_kept_one_tick_over_a_long_run() {
    use worldd::acts::{Acts, Args, intent, library};
    let vessel_entry = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:vessel", "owner": "thing",
      "forms": {
        "ring": { "who": "anyone", "steps": [],
          "effects": [{ "change": "timer", "form": "again", "after_us": 50000, "event": "will_ring" }] },
        "again": { "who": "world", "steps": [],
          "effects": [{ "change": "timer", "form": "again", "after_us": 50000, "event": "rang" }] } } }"#,
    )
    .unwrap();
    let mut r = world();
    let mut b = bodies().expect("the bodies");
    let mut acts = Acts::new(
        Json::Obj(vec![(VESSEL.into(), vessel_entry)]),
        library().expect("the moves"),
        header(ground()),
        Scope([0xc4; 16]),
    );
    let (mut now, mut tick) = (1_000_000_i64, 0u64);
    b.begin(now);
    let ask = intent(id(9001), now + 60_000_000, Actor::Soul(w1()), b"ring");
    let started = acts.start(
        r.tree(),
        Some(&mut b),
        w1(),
        &[(vessel(), "ring".to_owned())],
        &Args::default(),
        ask,
        tick,
        now,
    );
    assert!(started.is_ok(), "{started:?}");
    let (mut total, mut most) = (0usize, 0usize);
    while now < 601_000_000 {
        now += 50_000;
        tick += 1;
        let _ = b.step(now);
        acts.tick(r.tree(), Some(&mut b), tick, now);
        most = most.max(acts.fired.len());
        total += acts.fired.len();
        let mut out = acts.out();
        for (k, e) in out.iter_mut().enumerate() {
            e.envelope.sequence = r.version() + k as u64;
        }
        if !out.is_empty() {
            let part = sim::commit::write(&mut r, &out).expect("the forms' entries commit");
            for e in &part.effects {
                acts.forms.logged(e);
            }
        }
        let _ = acts.ended();
    }
    println!("#3991 fired over {tick} ticks: {total}, most kept at once: {most}");
    assert!(total > 10_000, "the timer fired again and again: {total}");
    assert!(most <= 1, "one tick's timers kept, not every one: {most}");
}

/// 0.135 E16, review of #4549: two Souls take one slot of two places (`most: 2`) through the gateway, each naming
/// it. The second is not refused `place-taken` for the first's hold, as it was while any holder made a slot full; both
/// end in the slot, each at its own place.
#[test]
fn e16_two_souls_take_a_slot_of_two_naming_it_through_the_gateway() {
    let (run, mut a, mut b) = serve("e16");
    let place = || {
        p(&[(
            1,
            Value::Array(vec![Value::Array(vec![
                Value::Bytes(b"place".to_vec()),
                Value::Bytes(b"circle".to_vec()),
            ])]),
        )])
    };
    let first = a.act("test:play", Some(circle()), place());
    println!("E16 first: {first:?}");
    first.expect("the first takes a place");
    let second = b.act("test:play", Some(circle()), place());
    println!("E16 second: {second:?}");
    second.expect("the second takes the other place, not place-taken");
    let r = run.replay();
    assert_eq!(parent(&r, w1()), (Some(circle()), Some(1)));
    assert_eq!(parent(&r, w2()), (Some(circle()), Some(1)));
    let (pa, pb) = (
        r.tree()
            .node(r.tree().handle(w1()).unwrap())
            .unwrap()
            .place(),
        r.tree()
            .node(r.tree().handle(w2()).unwrap())
            .unwrap()
            .place(),
    );
    println!("E16 places: {pa:?} {pb:?}");
    assert_ne!(
        pa.map(|p| p.position),
        pb.map(|p| p.position),
        "each at its own place"
    );
    run.stop();
}

/// #4575: two Souls take places at one thing at the same moment through the gateway. The second's act is sent while
/// the first's run is still walking to its place, as Bea's sit on Eden's bench was sent 40 ms after Ada's. A form
/// that only takes a slot reserves that slot (here one of two places, E16), not the whole thing, so the second is not
/// refused `thing-reserved`: both runs go on at once, and both end in the slot, each at its own place.
#[test]
fn i4575_two_souls_take_places_at_one_thing_at_once_through_the_gateway() {
    let (run, mut a, mut b) = serve("i4575");
    let place = || {
        p(&[(
            1,
            Value::Array(vec![Value::Array(vec![
                Value::Bytes(b"place".to_vec()),
                Value::Bytes(b"circle".to_vec()),
            ])]),
        )])
    };
    a.send("test:play", Some(circle()), place());
    a.started();
    b.send("test:play", Some(circle()), place());
    let (first, second) = (a.answer(), b.answer());
    println!("#4575 at once: first {first:?}, second {second:?}");
    first.expect("the first takes a place");
    second.expect("the second takes the other place while the first's run goes on");
    let r = run.replay();
    assert_eq!(parent(&r, w1()), (Some(circle()), Some(1)));
    assert_eq!(parent(&r, w2()), (Some(circle()), Some(1)));
    run.stop();
}

/// #4575: two Souls ask for a place at the counter at the same moment, naming none. The world's nearest free pick
/// skips a place another Soul's run is on its way to, so the second is given the other place, not the first's (and
/// refused `place-taken`, as on Eden's bench). Both end in their own places.
#[test]
fn i4575_two_souls_asking_for_a_place_at_once_are_given_different_places() {
    let (run, mut a, mut b) = serve("i4575-pick");
    a.send("test:stand_at", Some(bar()), BTreeMap::new());
    a.started();
    b.send("test:stand_at", Some(bar()), BTreeMap::new());
    let (first, second) = (a.answer(), b.answer());
    println!("#4575 pick: first {first:?}, second {second:?}");
    first.expect("the first takes the nearer place");
    second.expect("the second is given the other place");
    let r = run.replay();
    let (pa, pb) = (parent(&r, w1()), parent(&r, w2()));
    println!("#4575 pick: places {pa:?} {pb:?}");
    assert_eq!(pa, (Some(bar()), Some(1)));
    assert_eq!(pb, (Some(bar()), Some(2)));
    run.stop();
}

#[path = "acts/attend.rs"]
mod attend;
#[path = "acts/borrowed.rs"]
mod borrowed;
#[path = "acts/crank_lamp.rs"]
mod crank_lamp;
#[path = "acts/crowd_5605.rs"]
mod crowd_5605;
#[path = "acts/crowd_gate.rs"]
mod crowd_gate;
#[path = "acts/crowd_seat_reach.rs"]
mod crowd_seat_reach;
#[path = "acts/crowded_take.rs"]
mod crowded_take;
#[path = "acts/door_swing.rs"]
mod door_swing;
#[path = "acts/effect_refused.rs"]
mod effect_refused;
#[path = "acts/form_walk_bodies.rs"]
mod form_walk_bodies;
#[path = "acts/form_walk_marks.rs"]
mod form_walk_marks;
#[path = "acts/hand_place.rs"]
mod hand_place;
#[path = "acts/hands_full.rs"]
mod hands_full;
#[path = "acts/held_by_another.rs"]
mod held_by_another;
#[path = "acts/held_select.rs"]
mod held_select;
#[path = "acts/hemmed_in_swing.rs"]
mod hemmed_in_swing;
#[path = "acts/hosted_stand.rs"]
mod hosted_stand;
#[path = "acts/kept_timers.rs"]
mod kept_timers;
#[path = "acts/listed.rs"]
mod listed;
#[path = "acts/make_way_one.rs"]
mod make_way_one;
#[path = "acts/mid_turn_copy.rs"]
mod mid_turn_copy;
#[path = "acts/named_args.rs"]
mod named_args;
#[path = "acts/no_reach.rs"]
mod no_reach;
#[path = "acts/place_on_another.rs"]
mod place_on_another;
#[path = "acts/put_reach.rs"]
mod put_reach;
#[path = "acts/reopened.rs"]
mod reopened;
#[path = "acts/seat_held.rs"]
mod seat_held;
#[path = "acts/seat_out_of_reach.rs"]
mod seat_out_of_reach;
#[path = "acts/shipped_hatch.rs"]
mod shipped_hatch;
#[path = "acts/sloped_ground.rs"]
mod sloped_ground;
#[path = "acts/timer_world_form.rs"]
mod timer_world_form;

/// #3888 A1, A2: the world decides a form's needs at commit, links included, by R2's one evaluator, whatever the
/// client said. A throw to an end nobody plays is refused `not_linked` naming need 1, and nothing changes; with a
/// Soul at that end it is done and the disc is there. An end already taken is refused `already_linked` (need 0),
/// as chess's `play_white` is when white is taken.
#[test]
fn i3888_a_forms_needs_are_the_worlds_at_commit() {
    let (run, mut a, mut b) = serve("i3888");
    let disc = |run: &Run| {
        let r = run.replay();
        let t = r.tree();
        t.node(t.handle(court()).unwrap())
            .unwrap()
            .fields()
            .get(&28)
            .cloned()
    };
    let none = BTreeMap::new;
    a.act("test:play_at_end_a", Some(court()), none())
        .expect("a takes end a");
    let alone = a.act("test:throw_from_end_a_to_end_b", Some(court()), none());
    println!("#3888 throw with nobody at end b: {alone:?}");
    assert_eq!(
        alone,
        Err("not_linked".to_owned()),
        "refused by the need's name"
    );
    // #8188: in words from the need, never its index and R2's JSON.
    assert_eq!(
        a.detail().as_deref(),
        Some("it has no end_b yet; next: play_at_end_b")
    );
    assert_eq!(
        disc(&run),
        None,
        "nothing changed: the disc is still at end a"
    );
    let taken = b.act("test:play_at_end_a", Some(court()), none());
    println!("#3888 end a again: {taken:?}");
    assert_eq!(taken, Err("already_linked".to_owned()));
    let said = b.detail().unwrap_or_default();
    assert!(
        said.starts_with("its end_a place is taken by ")
            && !said.contains("need 0 (")
            && !said.contains('{'),
        "who holds the place, by its short id: {said}"
    );
    // Asked again by the one who holds it: its own place, not one taken by someone.
    let own = a.act("test:play_at_end_a", Some(court()), none());
    assert_eq!(own, Err("already_linked".to_owned()));
    assert_eq!(a.detail().as_deref(), Some("you are already its end_a"));
    b.act("test:play_at_end_b", Some(court()), none())
        .expect("b takes end b");
    let thrown = a.act("test:throw_from_end_a_to_end_b", Some(court()), none());
    println!("#3888 throw with b at end b: {thrown:?}");
    assert!(!thrown.expect("the throw lands").is_empty());
    assert_eq!(disc(&run), Some(Value::Text(name("test:end_b"))));
    // The disc is at end b now: a's throw from end a is refused by the state need (need 0).
    // What the throw would make so already is (#8183), and the detail says it.
    let again = a.act("test:throw_from_end_a_to_end_b", Some(court()), none());
    assert_eq!(again, Err("field_differs".to_owned()));
    assert_eq!(
        a.detail().as_deref(),
        Some("its disc is already end_b; nothing needs doing")
    );
    run.stop();
}

/// Where node `n` is in its frame, as the world's records have it.
fn at(r: &Replica, n: Id) -> Vec3 {
    let t = r.tree();
    t.node(t.handle(n).expect("the node"))
        .expect("the node")
        .place()
        .expect("a place")
        .position
}

/// #6980: a move toward a thing argument, with no walk before it, walks first to that argument, not to the form's own
/// thing. The planter's `push` (a press `toward` its `who`, with no walk before it) asked toward the
/// vessel 0.3 m away is made where the body stands; toward the watering can 2.2 m south, out of the press's reach and
/// away from the planter (2 m east, 1 m north), the body walks to the can and the press ends `done` beside it.
#[test]
fn i6980_a_move_toward_a_thing_argument_walks_to_that_argument() {
    let (run, mut a, _) = serve("i6980");
    let who = |n: Id| {
        p(&[(
            1,
            Value::Array(vec![Value::Array(vec![
                Value::Bytes(b"who".to_vec()),
                n.to_value(),
            ])]),
        )])
    };
    let gap =
        |p: Vec3, q: Vec3| (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt();
    let before = at(&run.replay(), w1());
    let near = a.act("test:push", Some(planter()), who(vessel()));
    let after_near = at(&run.replay(), w1());
    println!("#6980 push toward the vessel: {near:?}; body {before:?} then {after_near:?}");
    near.expect("toward the vessel in reach: done");
    assert_eq!(after_near, before, "made where the body stands");
    let can = at(&run.replay(), beyond_can());
    let far = a.act("test:push", Some(planter()), who(beyond_can()));
    let r = run.replay();
    let after = at(&r, w1());
    println!(
        "#6980 push toward the can: {far:?}; body {before:?} then {after:?}; can {can:?}, planter {:?}",
        at(&r, planter())
    );
    far.expect("toward the can out of reach: walked to, then done");
    assert!(gap(before, can) > 2_000_000, "the can lay beyond reach");
    assert!(
        gap(after, can) < 1_200_000,
        "the body ended beside the can, not the planter"
    );
    assert!(
        gap(after, at(&r, planter())) > gap(before, at(&r, planter())),
        "not walked toward the planter"
    );
    run.stop();
}

/// #8187 (Eden's every-act sweep, 13 Dec): a move made where the body stands (`from: here`, no walk before it) at a
/// point beyond its reach (the planter's soil, 2.2 m off) is refused `out-of-reach` naming a place to stand within
/// reach on the open ground's plan; a walk there and the same act again is done.
#[test]
fn i8187_out_of_reach_names_a_place_to_stand_and_the_act_is_done_from_there() {
    let (run, mut a, _) = serve("i8187");
    let none = BTreeMap::new;
    let refused = a.act("test:press_here", Some(planter()), none());
    let words = a.detail().unwrap_or_default();
    println!("#8187 the press from 2.2 m: {refused:?}: {words}");
    assert_eq!(refused, Err("out-of-reach".to_owned()));
    let (_, place) = words
        .rsplit_once("; next: stand at (")
        .unwrap_or_else(|| panic!("a place to stand named: {words}"));
    let (x, z) = place
        .strip_suffix(") mm")
        .and_then(|p| p.split_once(", "))
        .expect("x and z");
    let to = Vec3::new(
        x.parse::<i64>().unwrap() * 1000,
        0,
        z.parse::<i64>().unwrap() * 1000,
    );
    let soil = at(&run.replay(), planter());
    let gap = (i128::from(to.x - soil.x).pow(2) + i128::from(to.z - soil.z).pow(2)).isqrt();
    assert!(gap < 900_000, "the place is by the planter: {gap} µm");
    a.act("test:walk", Some(ground()), point(to))
        .expect("walked to the place named");
    let done = a.act("test:press_here", Some(planter()), none());
    println!("#8187 the press from {to:?}: {done:?}");
    done.expect("pressed from the place named");
    run.stop();
}

/// #8267 (found by #8187): a meadow whose map row borrows Eden's wildflowers entry is picked: the pick is done, a cut
/// flower is in the hand and its `blooms` falls by one, from its default of 8 to 7. Before, the entry, which has an
/// area to sit or lie in, was left out of the kinds the forms read their counts from, and the pick's fall of `blooms`
/// was refused `field-unknown: field 28`.
#[test]
fn i8267_a_meadow_borrowing_the_wildflowers_entry_is_picked() {
    let (run, mut a, _) = serve("i8267");
    let blooms = |r: &Replica| {
        let t = r.tree();
        t.handle(meadow())
            .and_then(|h| t.node(h))
            .and_then(|n| n.fields().get(&28).cloned())
    };
    assert_eq!(blooms(&run.replay()), None, "its default, never written");
    let picked = a.act("eden:pick", Some(meadow()), BTreeMap::new());
    println!("#8267 the pick: {picked:?} {:?}", a.detail());
    picked.expect("the pick is done");
    let r = run.replay();
    assert_eq!(blooms(&r), Some(Value::Uint(7)), "one bloom fewer");
    let t = r.tree();
    let hand = t.handle(w1()).expect("the walker");
    let held = t
        .children(hand)
        .unwrap_or(&[])
        .iter()
        .filter_map(|&h| t.node(h))
        .any(|n| n.kind().as_str() == fullname(CUT_FLOWER));
    assert!(held, "a cut flower in hand");
    run.stop();
}

/// #4086, #4118: no take at a distance. A watering can's `take` has no walk and no move before its hand step (the
/// can's own form, as Eden and Mars serve it). Before #4097 a body 2.2 m or 100 m away was handed the can at once,
/// never moving; #4097 refused it `out_of_reach` at commit. Now a bare take walks to its thing first and takes it at
/// contact, within reach: the can 1.5 m away is taken where the body stands, with no walk; the one 2.2 m away, just
/// beyond a form's reach, is walked to, then taken. The body's place and the cans' parents are read from the world's
/// records.
#[test]
fn w10_a_bare_take_walks_to_its_thing_then_takes_it_in_reach() {
    let (run, mut a, _) = serve("w10");
    let none = BTreeMap::new;
    let before = at(&run.replay(), w1());
    let near = a.act("test:take", Some(near_can()), none());
    let r = run.replay();
    println!(
        "W10 take 1.5 m: {near:?}; body {before:?} then {:?}",
        at(&r, w1())
    );
    assert!(!near.expect("within reach: taken").is_empty());
    assert_eq!(parent(&r, near_can()).0, Some(w1()), "in the body's hand");
    assert_eq!(at(&r, w1()), before, "taken where the body stands");
    let can = at(&r, beyond_can());
    let beyond = a.act("test:take", Some(beyond_can()), none());
    let r = run.replay();
    let after = at(&r, w1());
    println!(
        "W10 take 2.2 m: {beyond:?}; body {before:?} then {after:?}; can at {can:?}, parent {:?}",
        parent(&r, beyond_can())
    );
    assert!(!beyond.expect("walked to, then taken").is_empty());
    assert_eq!(parent(&r, beyond_can()).0, Some(w1()), "in the body's hand");
    let gap =
        |p: Vec3, q: Vec3| (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt();
    assert!(gap(before, can) > 2_000_000, "the can lay beyond reach");
    assert!(
        gap(after, can) < gap(before, can) - 500_000,
        "the body walked toward it first"
    );
    assert_eq!(
        parent(&r, far_can()),
        (Some(ground()), None),
        "the far can lies where it lay"
    );
    run.stop();
}

/// A walk's point, `{1: [x, y, z]}` in µm in its target's frame.
fn point(v: Vec3) -> BTreeMap<u64, Value> {
    let i =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    p(&[(1, Value::Array(vec![i(v.x), i(v.y), i(v.z)]))])
}

/// #4187, the trace: a Soul's take is running (its run open, its press under way) when its own controller sends a
/// walk. The walk is a move, which the bodies take, not the form runner. The walk replaces the run: in the take's
/// approach its claim on the legs ends the run, the take is refused `claim-taken` with nothing taken, and the walk is
/// done where it was sent. In lockstep, the walk arriving at a fixed tick: the take starts at tick 1 and is in its approach at tick 2,
/// which the walk's claim on the legs ends. The take is of the can 2.2 m off, beyond the press's reach: the vessel by
/// the body (0.3 m) is within it, so since #5796 its take has no approach and starts in its press, a hand move, which
/// the walk leaves at its next phase end ([`i4_a_walk_leaves_a_run_in_its_hand_move_at_the_next_phase_end`]).
#[test]
fn i4187_a_walk_sent_during_an_open_form_run() {
    let run = lockstep();
    let (take, walk) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
    let arrive = |tick, sequence, verb: &str, target, parameters, reply| {
        let bytes = intent_bytes(w1(), sequence, verb, target, parameters);
        run.world
            .events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
    };
    arrive(
        1,
        1,
        "test:take",
        Some(beyond_can()),
        BTreeMap::new(),
        take.0,
    );
    arrive(
        WALK_AT,
        2,
        "test:walk",
        Some(ground()),
        point(south(3_000_000)),
        walk.0,
    );
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo { tick: 400, done })
        .unwrap();
    ran.recv().unwrap();
    // The take's run started (its progress answer) before the walk arrived, and ended once.
    let final_of = |rx: &std::sync::mpsc::Receiver<Vec<u8>>| {
        let frames: Vec<_> = rx.try_iter().collect();
        let (progress, ends): (Vec<_>, Vec<_>) = frames
            .iter()
            .partition(|f| answers::progress_of(f).is_some());
        assert_eq!(ends.len(), 1, "one final answer");
        (progress.len(), answer_in(ends[0]))
    };
    let (first, second) = (final_of(&take.1), final_of(&walk.1));
    println!("#4187 trace: take then walk answered {first:?} then {second:?}");
    let r = run.replay();
    println!(
        "#4187 trace: body at {:?}, can parent {:?}",
        at(&r, w1()),
        parent(&r, beyond_can())
    );
    assert_eq!(
        first,
        (1, (1, Err("claim-taken".to_owned()))),
        "the take's run started, and is replaced"
    );
    assert!(
        matches!(second, (_, (2, Ok(_)))),
        "the walk is accepted and done"
    );
    // Arrived: within the walk's reach of its spot (`skills::route::AT_SPOT`), as in I4 below: where in it depends on
    // where the take's approach left the body.
    let (walker, to) = (at(&r, w1()), south(3_000_000));
    let off = (i128::from(walker.x - to.x).pow(2) + i128::from(walker.z - to.z).pow(2)).isqrt();
    assert!(
        off <= i128::from(skills::route::AT_SPOT),
        "walked to where it was sent: {off} µm off"
    );
    assert_eq!(
        parent(&r, beyond_can()),
        (Some(ground()), None),
        "nothing taken"
    );
    run.world.stop();
}

/// The tick #4187's walk arrives at: in the take's approach.
const WALK_AT: i64 = 2;

/// The test world in lockstep (no socket): intents arrive at the ticks they name, and nothing waits on a clock.
fn lockstep() -> Run {
    lockstep_with(bodies)
}

/// [`lockstep`], its bodies made by `make`.
fn lockstep_with(make: fn() -> Result<Bodies, replica::effects::Refusal>) -> Run {
    lockstep_on(world(), make)
}

/// [`lockstep_with`] on `built`, the world as built.
fn lockstep_on(built: Replica, make: fn() -> Result<Bodies, replica::effects::Refusal>) -> Run {
    lockstep_from(built, make, Mem::with(Vec::new()))
}

/// [`lockstep_on`] on the log `store` holds: a world started again after a stop reads it back.
fn lockstep_from(
    built: Replica,
    make: fn() -> Result<Bodies, replica::effects::Refusal>,
    store: Mem,
) -> Run {
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| make()));
    cfg.engine = Some((
        tree_rules(),
        vec![
            activity(PAIR, ["test:first", "test:second"]),
            activity(CARRY, ["test:front", "test:back"]),
        ],
    ));
    let rules = Rules {
        kinds: entries().into(),
        moves: Json::Obj(Vec::new()),
    };
    let world = answers::start(built, rules, store.clone(), cfg).expect("the world starts");
    let path = std::env::temp_dir().join(format!("c2-lockstep-{}.sock", std::process::id()));
    Run { world, store, path }
}

/// Soul `soul`'s intent, encoded as it arrives: its expiry far ahead of any world time.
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

/// #4187: a second form act from the Soul's own controller while its first run is open. Before this change it was
/// refused `form-running` and the first ran on. Now it preempts: the first run is left (answered `left`, nothing
/// taken) and the second starts at once and lands. In lockstep, the second take arriving at a fixed tick: the first
/// take, of the vessel within the press's reach, starts its press at tick 1 and makes contact some six ticks in
/// ([`i4_a_walk_leaves_a_run_in_its_hand_move_at_the_next_phase_end`]); the second arrives at tick 2, before that
/// contact. Served on a clock, a slow runner let the contact come first and the vessel stayed in the hand (#7114).
#[test]
fn i4187_a_form_act_sent_during_an_open_form_run() {
    let run = lockstep();
    let (first, second) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
    let arrive = |tick, sequence, target, reply| {
        let bytes = intent_bytes(w1(), sequence, "test:take", Some(target), BTreeMap::new());
        run.world
            .events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
    };
    arrive(1, 1, vessel(), first.0);
    arrive(SECOND_TAKE_AT, 2, near_can(), second.0);
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo { tick: 400, done })
        .unwrap();
    ran.recv().unwrap();
    // Each take's frames: how many progress answers (its run started), and its one final answer.
    let final_of = |rx: &std::sync::mpsc::Receiver<Vec<u8>>| {
        let frames: Vec<_> = rx.try_iter().collect();
        let (progress, ends): (Vec<_>, Vec<_>) = frames
            .iter()
            .partition(|f| answers::progress_of(f).is_some());
        assert_eq!(ends.len(), 1, "one final answer");
        (progress.len(), answer_in(ends[0]))
    };
    let (first, second) = (final_of(&first.1), final_of(&second.1));
    println!("#4187: take then take answered {first:?} then {second:?}");
    let r = run.replay();
    println!(
        "#4187: vessel parent {:?}, can parent {:?}",
        parent(&r, vessel()),
        parent(&r, near_can())
    );
    assert_eq!(
        first,
        (1, (1, Err("left".to_owned()))),
        "the first run started, and is left"
    );
    assert!(
        matches!(second, (_, (2, Ok(_)))),
        "the Soul's own new act is accepted: {second:?}"
    );
    assert_eq!(
        parent(&r, vessel()),
        (Some(ground()), None),
        "nothing of the first"
    );
    assert_eq!(
        parent(&r, near_can()).0,
        Some(w1()),
        "the can in the body's hand"
    );
    run.world.stop();
}

/// The tick #4187's second take arrives at: in the first take's press, before its contact.
const SECOND_TAKE_AT: i64 = 2;

/// The take's answer and the walk's (their sequence, and the receipt's entries or the refusal's reason), where the
/// vessel is and where the walker stands.
type TakeThenWalk = (
    (u64, Result<Vec<u64>, String>),
    (u64, Result<Vec<u64>, String>),
    (Option<Id>, Option<u64>),
    Vec3,
);

/// #4187's take, its Soul's walk arriving at tick `walk_at`, in lockstep.
fn take_then_walk(walk_at: i64) -> TakeThenWalk {
    let run = lockstep();
    let (take, walk) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
    let arrive = |tick, sequence, verb: &str, target, parameters, reply| {
        let bytes = intent_bytes(w1(), sequence, verb, target, parameters);
        run.world
            .events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
    };
    arrive(1, 1, "test:take", Some(vessel()), BTreeMap::new(), take.0);
    arrive(
        walk_at,
        2,
        "test:walk",
        Some(ground()),
        point(south(3_000_000)),
        walk.0,
    );
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo { tick: 400, done })
        .unwrap();
    ran.recv().unwrap();
    let final_of = |rx: &std::sync::mpsc::Receiver<Vec<u8>>| {
        let ends: Vec<_> = rx
            .try_iter()
            .filter(|f| answers::progress_of(f).is_none())
            .collect();
        assert_eq!(ends.len(), 1, "one final answer");
        answer_in(&ends[0])
    };
    let (first, second) = (final_of(&take.1), final_of(&walk.1));
    let r = run.replay();
    let out = (first, second, parent(&r, vessel()), at(&r, w1()));
    run.world.stop();
    out
}

/// 0.134 I4, intents rule 10 in a hand move: the vessel lies within the press's reach of the body, so the take has no
/// approach walk (#5796) and is in its press from its start at tick 1, making contact some six ticks in (it made
/// contact at about tick 14 when an approach walk took ticks 1 to 7). The Soul's walk arriving before the contact
/// leaves the run there (`left`, nothing taken); arriving after it, at the press's end (`left`, the vessel taken at the
/// contact stays in the hand). Either way the walk goes on and is done, and no intent waits to its deadline.
#[test]
fn i4_a_walk_leaves_a_run_in_its_hand_move_at_the_next_phase_end() {
    let hand = (Some(w1()), Some(1));
    for (walk_at, taken) in [(4, false), (10, true)] {
        let (first, second, vessel_at, walker) = take_then_walk(walk_at);
        println!(
            "I4 walk at tick {walk_at}: take {first:?}, walk {second:?}, vessel {vessel_at:?}"
        );
        assert_eq!(first, (1, Err("left".to_owned())), "the run is left");
        assert!(matches!(second, (2, Ok(_))), "the walk is done: {second:?}");
        // Arrived: within the walk's reach of its spot (`skills::route::AT_SPOT`); where in it depends on its last
        // steps, and so on where the take's walk left the body.
        let to = south(3_000_000);
        let off = (i128::from(walker.x - to.x).pow(2) + i128::from(walker.z - to.z).pow(2)).isqrt();
        assert!(
            off <= i128::from(skills::route::AT_SPOT),
            "walked to where it was sent: {off} µm off"
        );
        if taken {
            assert_eq!(vessel_at, hand, "the effect landed at the contact stays");
        } else {
            assert_eq!(
                vessel_at,
                (Some(ground()), None),
                "left before the contact: nothing taken"
            );
        }
    }
}

/// #4171, measured on a local Eden (8 Souls, the driver's mix): a point or a look sent while its Soul walks was
/// accepted, then ended `left` at its first phase end, every time, by the walk it was sent during. Intents rule 10 is
/// a walk sent after the run: the newer act wins. Here the walk (6 m) arrives first and the wave, a hand move on the
/// body itself, while it goes: the wave plays to its receipt and the walk goes on to its own.
#[test]
fn a_hand_move_sent_while_its_soul_walks_is_done_and_the_walk_goes_on() {
    let (run, walked, waved) = walk_then("test:wave");
    assert!(matches!(waved, (2, Ok(_))), "the wave is done: {waved:?}");
    assert!(matches!(walked, (1, Ok(_))), "the walk is done: {walked:?}");
    let to = south(6_000_000);
    let walker = at(&run.replay(), w1());
    let off = (i128::from(walker.x - to.x).pow(2) + i128::from(walker.z - to.z).pow(2)).isqrt();
    assert!(
        off <= i128::from(skills::route::AT_SPOT),
        "walked there: {off} µm off"
    );
    run.world.stop();
}

/// #4171: a gesture of the whole body (a jump: it claims the legs) sent while its Soul walks takes the legs from the
/// walk, so the newer act wins; the walk ends `claim-taken`, as a walk any newer move replaces does. Before, it ended
/// `resource-not-held` (the walk's next step finding its driver cancelled), a name that says nothing to its Soul.
#[test]
fn a_walk_a_whole_body_gesture_takes_the_legs_from_ends_claim_taken() {
    let (run, walked, jumped) = walk_then("test:jump");
    assert!(matches!(jumped, (2, Ok(_))), "the jump is done: {jumped:?}");
    assert_eq!(
        walked,
        (1, Err("claim-taken".to_owned())),
        "the walk is replaced"
    );
    run.world.stop();
}

/// #5608 through the gateway: a Soul with a thing in its left hand waves with its right, and with the thing in its
/// right hand, with its left. Before, it waved with its left either way (the first hand no running move holds). The
/// first wave is made with the vessel taken into the left hand; the second once the near can is taken into the right
/// and the vessel put on the rack, the world restarted from its log between the take and the first wave. A move at
/// the thing the body holds (a `consume`), and one whose form needs a thing in hand, keep the hand that holds it.
#[test]
// A real world on the real clock: its log is waited for in real time.
#[allow(clippy::disallowed_methods)]
fn i5608_a_wave_with_a_thing_in_one_hand_names_the_other_hand() {
    let store = Mem::with(Vec::new());
    let (run, mut a, _) = serve_on("i5608a", store.clone());
    let none = BTreeMap::new;
    // The newest record of move `mv`, waited for on the world: the log is written after the answer.
    let moved = |run: &Run, mv: &str, seen: usize| -> Vec<String> {
        let records = || -> Vec<Value> {
            said(run, "souls:form-move")
                .iter()
                .filter_map(|f| f.get(&3).cloned())
                .filter(|r| matches!(r, Value::Map(m) if m.get(&2) == Some(&Value::Bytes(mv.as_bytes().to_vec()))))
                .collect()
        };
        let until = std::time::Instant::now() + Duration::from_secs(10);
        while records().len() <= seen && std::time::Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let last = records().into_iter().nth(seen).expect("its record");
        let Value::Map(m) = last else { panic!("a map") };
        let Some(Value::Array(limbs)) = m.get(&4) else {
            panic!("its limbs")
        };
        limbs
            .iter()
            .filter_map(|l| match l {
                Value::Bytes(b) => String::from_utf8(b.clone()).ok(),
                _ => None,
            })
            .collect()
    };
    a.act("test:take", Some(vessel()), none())
        .expect("the vessel taken");
    assert_eq!(
        parent(&run.replay(), vessel()),
        (Some(w1()), Some(1)),
        "in the left hand"
    );
    // Restarted from the log, the world gives the same hand.
    run.stop();
    let (run, mut a, _) = serve_on("i5608b", store);
    // The Soul goes on from its last intent's sequence (the take's), as its gateway does.
    a.2 = 1;
    assert_eq!(
        parent(&run.replay(), vessel()),
        (Some(w1()), Some(1)),
        "still in the left hand"
    );
    a.act("test:wave", Some(w1()), none())
        .expect("the wave lands");
    let first = moved(&run, "souls:wave", 0);
    println!("#5608 the vessel in the left hand: the wave names {first:?}");
    assert_eq!(first, ["souls:hand-right"], "the empty right hand");
    // A move at the thing it holds (a held point) uses the hand that holds it, as before.
    a.act("test:sip", Some(vessel()), none())
        .expect("the sip lands");
    let sip = moved(&run, "souls:consume", 0);
    println!("#5608 the vessel in the left hand: a consume at it names {sip:?}");
    assert!(
        sip.contains(&"souls:hand-left".to_owned()),
        "the hand that holds it"
    );
    // A press at the rack (the take's own press was the first) takes the empty hand; one whose form needs the vessel
    // in hand uses the hand that holds it.
    a.act("test:ring_by_hand", Some(rack()), none())
        .expect("the ring lands");
    let press = moved(&run, "souls:press", 1);
    println!("#5608 the vessel in the left hand: a press at the rack names {press:?}");
    assert_eq!(press, ["souls:hand-right"], "the empty right hand");
    a.act("test:ring_holding", Some(rack()), none())
        .expect("the ring lands");
    let holding = moved(&run, "souls:press", 2);
    println!("#5608 the vessel in the left hand: a press that needs it held names {holding:?}");
    assert_eq!(holding, ["souls:hand-left"], "the hand that holds it");
    a.act("test:take", Some(near_can()), none())
        .expect("the can taken");
    assert_eq!(
        parent(&run.replay(), near_can()),
        (Some(w1()), Some(2)),
        "in the right hand"
    );
    let item = Value::Array(vec![Value::Array(vec![
        Value::Bytes(b"item".to_vec()),
        vessel().to_value(),
    ])]);
    a.act("test:put", Some(rack()), p(&[(1, item)]))
        .expect("the vessel put down");
    a.act("test:wave", Some(w1()), none())
        .expect("the wave lands");
    let second = moved(&run, "souls:wave", 1);
    println!("#5608 the can in the right hand: the wave names {second:?}");
    assert_eq!(second, ["souls:hand-left"], "the empty left hand");
    run.stop();
}

/// An act's final answer: its sequence, and its receipt's entries or its refusal's name.
type Final = (u64, Result<Vec<u64>, String>);

/// A 6 m walk arriving at tick 1, then `verb` on the walker's own body at tick 10, run to tick 400: the world, then
/// each act's final answer.
fn walk_then(verb: &str) -> (Run, Final, Final) {
    let run = lockstep();
    let (walk, wave) = (std::sync::mpsc::channel(), std::sync::mpsc::channel());
    let arrive = |tick, sequence, verb: &str, target, parameters, reply| {
        let bytes = intent_bytes(w1(), sequence, verb, target, parameters);
        run.world
            .events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
    };
    arrive(
        1,
        1,
        "test:walk",
        Some(ground()),
        point(south(6_000_000)),
        walk.0,
    );
    arrive(10, 2, verb, Some(w1()), BTreeMap::new(), wave.0);
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo { tick: 400, done })
        .unwrap();
    ran.recv().unwrap();
    let final_of = |rx: &std::sync::mpsc::Receiver<Vec<u8>>| {
        let ends: Vec<_> = rx
            .try_iter()
            .filter(|f| answers::progress_of(f).is_none())
            .collect();
        assert_eq!(ends.len(), 1, "one final answer");
        answer_in(&ends[0])
    };
    let (walked, then) = (final_of(&walk.1), final_of(&wave.1));
    println!("#4171 {verb} while walking: walk {walked:?}, {verb} {then:?}");
    (run, walked, then)
}

// --- 0.133 N1: the never-stuck ladder in a served world ---------------------------------------------------------------

/// Where the first walker is sent: 5 m east, the only way out of its ring (below).
fn east() -> Vec3 {
    Vec3::new(at1().x + 5_000_000, 0, at1().z)
}

/// Where the second body stands in the ring's gap: 0.6 m east of the first.
fn in_the_gap() -> Vec3 {
    Vec3::new(at1().x + 600_000, 0, at1().z)
}

/// The first walker ringed 0.6 m round by bodies staying by their own orders (E3), every way but east; east, when
/// `gap`, the second body stands still in the ring's gap (staying too when `staying`); else the ring is closed.
fn ringed(gap: bool, staying: bool) -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let p1 = town.surfaces[&ground].place(w1(), frame, at1(), Quat::IDENTITY)?;
    let p2 = town.surfaces[&ground].place(
        w2(),
        frame,
        if gap { in_the_gap() } else { at2() },
        Quat::IDENTITY,
    )?;
    let mut places = Vec::new();
    for (k, at) in ring(gap).into_iter().enumerate() {
        let who = id(40 + k as u64);
        places.push((
            who,
            town.surfaces[&ground].place(who, frame, at, Quat::IDENTITY)?,
        ));
    }
    let mut b = Bodies::new(town, 50_000)?;
    b.add_body(humanoid(), p1)?;
    b.add_body(humanoid(), p2)?;
    for (who, placed) in places {
        b.add_body(humanoid(), placed)?;
        b.runner.staying.insert(who);
    }
    if staying {
        b.runner.staying.insert(w2());
    }
    Ok(b)
}

/// Where the ring's bodies stand: 0.6 m round the first walker, every way but east when `gap`.
fn ring(gap: bool) -> Vec<Vec3> {
    let mut ring = vec![
        (424_264, 424_264),
        (0, 600_000),
        (-424_264, 424_264),
        (-600_000, 0),
        (-424_264, -424_264),
        (0, -600_000),
        (424_264, -424_264),
    ];
    if !gap {
        ring.push((600_000, 0));
    }
    ring.into_iter()
        .map(|(dx, dz)| Vec3::new(at1().x + dx, 0, at1().z + dz))
        .collect()
}

fn ring_with_a_still_body() -> Result<Bodies, replica::effects::Refusal> {
    ringed(true, false)
}
fn ring_with_a_staying_body() -> Result<Bodies, replica::effects::Refusal> {
    ringed(true, true)
}
fn ring_closed() -> Result<Bodies, replica::effects::Refusal> {
    ringed(false, false)
}

/// One walk of the first walker to `to`, sent at tick 1, run to tick `ticks` in lockstep: its final answer, and the
/// world's ladder entries in order (world time, event name, node, fields).
/// An answer: its sequence and its receipt's entries, or its refusal's reason.
type Answered = (u64, Result<Vec<u64>, String>);

fn walk_in(run: &Run, to: Vec3, ticks: i64) -> (Answered, Vec<Rungs>) {
    let (tx, rx) = std::sync::mpsc::channel();
    let bytes = intent_bytes(w1(), 1, "test:walk", Some(ground()), point(to));
    run.world
        .events
        .send(answers::Event::ArrivalAt {
            tick: 1,
            bytes,
            reply: tx,
        })
        .unwrap();
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo { tick: ticks, done })
        .unwrap();
    ran.recv().unwrap();
    let ends: Vec<_> = rx
        .try_iter()
        .filter(|f| answers::progress_of(f).is_none())
        .collect();
    assert_eq!(ends.len(), 1, "one final answer");
    let log = run.store.0.lock().unwrap().bytes.clone();
    let mut rungs = Vec::new();
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            for v in e.events.iter().flatten() {
                if v.name.as_str().starts_with("souls:")
                    && [
                        "reroute",
                        "make-way",
                        "step-aside",
                        "shoulder-turn",
                        "order-ended",
                        "walk-out",
                        "walked-out",
                    ]
                    .contains(&&v.name.as_str()["souls:".len()..])
                {
                    assert_eq!(e.envelope.actor, Actor::World, "the world's own entry");
                    rungs.push((
                        e.envelope.at,
                        v.name.as_str().to_owned(),
                        e.envelope.node,
                        v.fields.clone(),
                    ));
                }
            }
        }
    }
    (answer_in(&ends[0]), rungs)
}

/// A ladder entry: world time, event name, node, fields.
type Rungs = (i64, String, Id, BTreeMap<u64, Value>);

fn names(rungs: &[Rungs]) -> Vec<(i64, &str)> {
    rungs
        .iter()
        .map(|r| (r.0 / 100_000, r.1.as_str()))
        .collect()
}

/// 0.133 N1 with A2-3's rule, end to end: the first walker's only way out of its ring is through the second body,
/// which stands still with no order to stay. It is routed again at 3 s, the world steps the second body aside at 5 s
/// (its entry the world's, on the body moved), and the walk arrives.
#[test]
fn n1_a_still_body_in_the_only_way_is_stepped_aside_and_the_walker_arrives() {
    let run = lockstep_with(ring_with_a_still_body);
    let (answer, rungs) = walk_in(&run, east(), 400);
    let r = run.replay();
    println!(
        "N1 make-way: {answer:?}; rungs {:?}; w2 at {:?}",
        names(&rungs),
        at(&r, w2())
    );
    let when = |n: &str| rungs.iter().find(|r| r.1 == n);
    let reroute = when("souls:reroute").expect("routed again").0;
    assert!(reroute >= 3_000_000, "routed again at 3 s: {reroute}");
    let aside = when("souls:step-aside").expect("a step aside");
    assert!(
        aside.0 >= 5_000_000,
        "after 5 s without progress: {}",
        aside.0
    );
    assert_eq!(
        (aside.2, &aside.3[&3]),
        (w2(), &w2().to_value()),
        "on the body moved"
    );
    assert_eq!(
        aside.3[&4],
        ladder_point(in_the_gap()),
        "from where it stood"
    );
    assert_eq!(
        ladder_point(at(&r, w2())),
        aside.3[&5],
        "where the world put it"
    );
    assert!(matches!(answer, (1, Ok(_))), "the walk arrives: {answer:?}");
    // Arrived: within the walk's reach of its spot (`skills::route::AT_SPOT`); where in it depends on its last steps.
    let (p, e) = (at(&r, w1()), east());
    let off = (i128::from(p.x - e.x).pow(2) + i128::from(p.z - e.z).pow(2)).isqrt();
    assert!(
        off <= i128::from(skills::route::AT_SPOT),
        "the walker arrived: {off} µm off"
    );
    // #6196: the ring's gap keeps no straight way aside clear of its two sides (459 mm from each); the second body steps
    // out of it in two legs, and never comes within two bodies' room of another body (#4215).
    let others: Vec<Id> = std::iter::once(w1()).chain((40..47).map(id)).collect();
    let closest = closest_to(&run, w2(), &others);
    println!("N1 make-way: the second body came {closest} µm from another body at the closest");
    assert!(
        closest >= sim::unstick::APART,
        "the step aside keeps two bodies' room: {closest} µm"
    );
    run.world.stop();
}

/// How near `who` came to any of `others` on the plan, µm: the log replayed record by record, each record's poses read.
fn closest_to(run: &Run, who: Id, others: &[Id]) -> i64 {
    let log = run.store.0.lock().unwrap().bytes.clone();
    let mut r = world();
    let mut least = i64::MAX;
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        if p.effects.is_empty() {
            continue;
        }
        r.apply(&p).expect("the log replays");
        let t = r.tree();
        let place = |n: Id| {
            t.handle(n)
                .and_then(|h| t.node(h))
                .and_then(|n| n.place())
                .map(|p| p.position)
        };
        let Some(a) = place(who) else { continue };
        for &o in others {
            if let Some(b) = place(o) {
                let d = (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt();
                least = least.min(d as i64);
            }
        }
    }
    least
}

/// E16 (#2787), a Soul staying in a doorway: the same ring, the second body in its only gap staying by its own order.
/// Nothing makes way: routed again at 3 s, then a shoulder turn at 9 s, and the walker squeezes past it and arrives
/// (before E16 the guard of #4215 held it there, and its order ended `goal-unreachable` at 15 s). The staying body is
/// never moved, and no step of the walker's is longer than its speed allows.
#[test]
fn e16_a_soul_staying_in_the_only_way_is_squeezed_past_at_the_shoulder_turn() {
    let run = lockstep_with(ring_with_a_staying_body);
    let (answer, rungs) = walk_in(&run, east(), 500);
    let r = run.replay();
    println!(
        "E16 staying in the gap: {answer:?}; rungs {:?}",
        names(&rungs)
    );
    let when = |n: &str| rungs.iter().find(|r| r.1 == n).map(|r| r.0);
    let reroute = when("souls:reroute").expect("routed again");
    let shoulder = when("souls:shoulder-turn").expect("a shoulder turn");
    assert!(reroute >= 3_000_000, "routed again at 3 s: {reroute}");
    assert!(shoulder >= 9_000_000, "a shoulder turn at 9 s: {shoulder}");
    assert!(
        when("souls:step-aside").is_none(),
        "a staying body is never moved"
    );
    assert!(
        when("souls:order-ended").is_none(),
        "not ended: {:?}",
        names(&rungs)
    );
    assert!(matches!(answer, (1, Ok(_))), "the walk arrives: {answer:?}");
    assert_eq!(at(&r, w2()), in_the_gap(), "never moved");
    let mut stood = ring(true);
    stood.push(in_the_gap());
    assert_walked(&run, w1(), &stood);
    run.world.stop();
}

/// E16 (#2787): a walker walled in by a closed ring of Souls each staying by its own order is not trapped: routed
/// again at 3 s, then at the shoulder turn (9 s) it squeezes out between them and arrives; none of them is moved.
#[test]
fn e16_a_walker_ringed_in_by_souls_staying_squeezes_out() {
    let run = lockstep_with(ring_closed);
    let (answer, rungs) = walk_in(&run, east(), 500);
    let r = run.replay();
    println!("E16 closed ring: {answer:?}; rungs {:?}", names(&rungs));
    let when = |n: &str| rungs.iter().find(|r| r.1 == n);
    assert!(when("souls:reroute").expect("routed again").0 >= 3_000_000);
    assert!(when("souls:shoulder-turn").expect("a shoulder turn").0 >= 9_000_000);
    assert!(
        when("souls:step-aside").is_none(),
        "nobody moved by the world"
    );
    assert!(matches!(answer, (1, Ok(_))), "the walk arrives: {answer:?}");
    let (p, e) = (at(&r, w1()), east());
    let off = (i128::from(p.x - e.x).pow(2) + i128::from(p.z - e.z).pow(2)).isqrt();
    assert!(
        off <= i128::from(skills::route::AT_SPOT),
        "the walker arrived: {off} µm off"
    );
    assert_eq!(at(&r, w2()), at2(), "the second body where it stood");
    assert_walked(&run, w1(), &ring(false));
    run.world.stop();
}

/// `who`'s path in the log (E16). Sample to sample it moves no further than walking speed allows over the time it
/// could have walked: one tick after a sample standing still (a jump after a stand is caught), at most a keyframe's
/// span after one walking. Nothing teleports. And it never comes nearer one radius and slack, the shoulder turn's
/// squeeze, to any of `stood` (the bodies standing still in its way): it passes them, never through them.
fn assert_walked(run: &Run, who: Id, stood: &[Vec3]) {
    const TICK: i128 = 50_000;
    let speed = i128::from(skills::walk::SPEED);
    let every = (i128::from(worldd::bodies::KEYFRAME_US) + TICK - 1) / TICK * TICK;
    let near = |q: Vec3, p: Vec3, s: Vec3| {
        // The distance from `s` to the segment from `q` to `p`, on the plan.
        let (ax, az) = (i128::from(p.x - q.x), i128::from(p.z - q.z));
        let (bx, bz) = (i128::from(s.x - q.x), i128::from(s.z - q.z));
        let l2 = ax * ax + az * az;
        let t = if l2 == 0 {
            0
        } else {
            ((ax * bx + az * bz) * 1_000_000 / l2).clamp(0, 1_000_000)
        };
        let (cx, cz) = (bx - ax * t / 1_000_000, bz - az * t / 1_000_000);
        (cx * cx + cz * cz).isqrt()
    };
    let log = run.store.0.lock().unwrap().bytes.clone();
    let mut last: Option<(i64, Vec3, Vec3, Frame)> = None;
    let (mut fastest, mut samples, mut closest) = (0i128, 0, i128::MAX);
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            let Body::Changes(cs) = &e.body else { continue };
            for c in cs {
                let Change::Motion(h) = &c.change else {
                    continue;
                };
                if h.node != who {
                    continue;
                }
                let p = h.pose.position;
                let from = match last {
                    Some((t, q, v, f)) if h.at > t && f == h.pose.frame => {
                        let d =
                            (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt();
                        let span = i128::from(h.at - t);
                        let walked = if v == Vec3::ZERO {
                            TICK
                        } else {
                            span.min(every)
                        };
                        let most = speed * walked / 1_000_000 + 2_000;
                        assert!(
                            d <= most,
                            "at {} µs: {d} µm in one sample, {span} µs after the last (walking: {}); at most {most}",
                            h.at,
                            v != Vec3::ZERO
                        );
                        fastest = fastest.max(d * 1_000_000 / span);
                        q
                    }
                    _ => p,
                };
                for s in stood {
                    closest = closest.min(near(from, p, *s));
                }
                last = Some((h.at, p, h.linear, h.pose.frame));
                samples += 1;
            }
        }
    }
    println!(
        "E16 {samples} motion samples, fastest {fastest} um/s, closest to a body standing {closest} um"
    );
    assert!(samples > 1, "it moved");
    assert!(
        fastest <= speed + 2_000,
        "never faster than walking: {fastest} um/s"
    );
    let squeeze = i128::from(skills::route::ROOM + skills::route::SLACK);
    assert!(
        closest >= squeeze - 5_000,
        "past the bodies standing, never through them: {closest} um from one (the squeeze keeps {squeeze})"
    );
}

/// A point as the ladder's entries write it: `[x, y, z]` µm.
fn ladder_point(p: Vec3) -> Value {
    let i =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    Value::Array(vec![i(p.x), i(p.y), i(p.z)])
}

/// 0.133 N1, the last rung, on the bodies of a served world: the ground under a body on the building's ground floor
/// changes (a box set down over it, an edit the builder let through), the runner finds it off the ground, and it
/// walks out to the nearest point it may stand on, at walking speed, no tick further than a walking step; the world's
/// entries name the walk-out and where it stands again.
#[test]
fn n1_a_body_found_off_the_ground_walks_out() {
    use sim::ground::{HUMAN_RADIUS, Scene as GroundScene, Solid, Turn as GroundTurn, cut_floor};
    use sim::mover::Surface;
    let w = testworld::generate(1, 0).expect("the test world");
    let floor = import_eden::load(&w.text)
        .expect("the test world loads")
        .nodes["building/floor-0"];
    let (town, _) = town();
    let from = Vec3::new(0, 0, -3_000_000);
    let frame = Frame {
        node: floor,
        slot: None,
    };
    let placed = town.surfaces[&floor]
        .place(w2(), frame, from, Quat::IDENTITY)
        .expect("on the floor");
    let mut b = Bodies::new(town, 50_000).expect("the bodies");
    b.add_body(humanoid(), placed).expect("the body");
    let tick = b.runner.tick;
    let mut now = 0;
    for _ in 0..4 {
        now += tick;
        b.step(now);
    }
    let mut scene = GroundScene::of(&b.town.tree, floor).expect("the floor's scene");
    scene.solids.push(Solid {
        ring: [
            [-600_000, -3_600_000],
            [600_000, -3_600_000],
            [600_000, -2_400_000],
            [-600_000, -2_400_000],
        ],
        y0: 0,
        y1: 2_000_000,
        loose: false,
    });
    let patch = cut_floor(&scene, HUMAN_RADIUS, GroundTurn::NONE).expect("the new ground");
    b.town
        .surfaces
        .insert(floor, Surface::new(floor, patch.pieces.clone()));
    b.town.versions.bump([&floor]);
    let (mut was, mut largest) = (from, 0);
    let mut entries = Vec::new();
    for _ in 0..200 {
        now += tick;
        b.step(now);
        entries.extend(std::mem::take(&mut b.wind_log));
        let p = b
            .runner
            .controller
            .body(w2())
            .expect("the body")
            .pose
            .position;
        let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
        largest = largest.max((d(p.x, was.x) + d(p.z, was.z)).isqrt() as i64);
        was = p;
        if entries.iter().any(|e| named(e, "souls:walked-out")) {
            break;
        }
    }
    let to = b
        .runner
        .controller
        .body(w2())
        .expect("the body")
        .pose
        .position;
    println!("N1 walk-out: from {from:?} to {to:?}, largest step {largest} um");
    let out = entries
        .iter()
        .find(|e| named(e, "souls:walk-out"))
        .expect("a walk-out");
    assert_eq!(
        (out.envelope.actor, out.envelope.node),
        (Actor::World, w2())
    );
    assert!(
        entries.iter().any(|e| named(e, "souls:walked-out")),
        "walked out"
    );
    assert!(
        b.town.surfaces[&floor]
            .place(w2(), frame, to, Quat::IDENTITY)
            .is_ok(),
        "on ground it may stand on"
    );
    assert!(
        largest <= worldd::bodies::WALK * tick / 1_000_000 + 1,
        "no jump: {largest} um in a tick"
    );
}

fn named(e: &Effect, name: &str) -> bool {
    e.events.iter().flatten().any(|v| v.name.as_str() == name)
}

/// The form runs' endings the log holds, by name (`souls:form-ended`'s field 3).
fn endings(run: &Run) -> Vec<String> {
    let log = run.store.0.lock().unwrap().bytes.clone();
    let mut out = Vec::new();
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            for ev in e.events.iter().flatten() {
                if ev.name.as_str() == "souls:form-ended"
                    && let Some(Value::Bytes(how)) = ev.fields.get(&3)
                {
                    out.push(String::from_utf8_lossy(how).into_owned());
                }
            }
        }
    }
    out
}

/// Whether the log holds a tick's record after its first `kept` records: a world started again on it has run a tick.
fn ticked_after(run: &Run, kept: usize) -> bool {
    let log = run.store.0.lock().unwrap().bytes.clone();
    recover(&log).unwrap().records.iter().skip(kept).any(|rec| {
        !sim::recorder::is_input(rec)
            && Part::read(rec).is_ok_and(|p| p.rest.contains_key(&answers::TICK))
    })
}

/// N2 (0.133): a world stopped with a form's run open (a take, walking to its thing) and a gateway walk under way,
/// then started again from its log. The open run is ended `restart` in the log in the first tick; each intent, sent
/// again as the gateway sends the unanswered ones, starts afresh and ends with its receipt, well before its deadline.
/// (This harness's bodies start where it built them; a served world stands each where the log last had it.)
#[test]
// A real world on the real clock: an answer's time is real time.
#[allow(clippy::disallowed_methods)]
fn n2_a_run_open_at_a_restart_ends_by_name_and_its_intent_starts_again() {
    let store = Mem::with(Vec::new());
    let (run, mut a, mut b) = serve_on("n2a", store.clone());
    b.send("test:walk", Some(ground()), point(south(12_000_000)));
    b.started();
    // Each wait is on the world, not on a time: here the walker's first step in the log, below the restarted world's
    // first tick.
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while at(&run.replay(), w2()) == at2() && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    a.send("test:take", Some(vessel()), BTreeMap::new());
    a.started();
    let (take, walk) = (a.3.clone(), b.3.clone());
    assert_ne!(at(&run.replay(), w2()), at2(), "the walker was under way");
    run.world.stop();
    let kept = recover(&store.0.lock().unwrap().bytes.clone())
        .unwrap()
        .records
        .len();

    let (run, mut a, mut b) = serve_on("n2b", store);
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !ticked_after(&run, kept) && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        endings(&run),
        ["souls:restart"],
        "the take's open run ended by name in the first tick"
    );
    PROGRESSED.with(|p| p.borrow_mut().clear());
    let t0 = std::time::Instant::now();
    a.raw(&take);
    b.raw(&walk);
    assert!(
        matches!(a.answer_of(), (1, Ok(_))),
        "the take starts again and lands"
    );
    assert!(
        matches!(b.answer_of(), (1, Ok(_))),
        "the walk is planned again from where it stood and arrives"
    );
    assert!(
        t0.elapsed() < Duration::from_secs(15),
        "no intent waits to its deadline: {:?}",
        t0.elapsed()
    );
    let r = run.replay();
    assert_eq!(parent(&r, vessel()).0, Some(w1()), "the vessel in the hand");
    let off = (at(&r, w2()).z - south(12_000_000).z).abs();
    assert!(
        off <= 100_000,
        "at the walk's goal, within 10 cm: {off} µm off"
    );
    run.stop();
}

/// 0.133 A2-4: a place already full. Nine bodies stand at the walk's goal, 0.35 m apart, staying by their own orders;
/// the walker gets as near as they allow and its walk ends `done`, saying so: its `souls:move-ended` names
/// `done.as-near-as-the-crowd-allows`.
fn full_place() -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let p1 = town.surfaces[&ground].place(w1(), frame, at1(), Quat::IDENTITY)?;
    let p2 = town.surfaces[&ground].place(w2(), frame, at2(), Quat::IDENTITY)?;
    let mut places = Vec::new();
    for k in 0..9i64 {
        let who = id(60 + k as u64);
        let at = Vec3::new(
            east().x + (k % 3 - 1) * 350_000,
            0,
            east().z + (k / 3 - 1) * 350_000,
        );
        places.push((
            who,
            town.surfaces[&ground].place(who, frame, at, Quat::IDENTITY)?,
        ));
    }
    let mut b = Bodies::new(town, 50_000)?;
    b.add_body(humanoid(), p1)?;
    b.add_body(humanoid(), p2)?;
    for (who, placed) in places {
        b.add_body(humanoid(), placed)?;
        b.runner.staying.insert(who);
    }
    Ok(b)
}

/// How each walk ended, as its `souls:move-ended` names it, in the log's order.
fn moves_ended(run: &Run) -> Vec<String> {
    let log = run.store.0.lock().unwrap().bytes.clone();
    let mut how = Vec::new();
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            for v in e.events.iter().flatten() {
                if v.name.as_str() == answers::MOVE_ENDED
                    && let Some(Value::Bytes(b)) = v.fields.get(&2)
                {
                    how.push(String::from_utf8_lossy(b).into_owned());
                }
            }
        }
    }
    how
}

#[test]
fn a2_4_a_walk_to_a_full_place_ends_done_as_near_as_the_crowd_allows() {
    let run = lockstep_with(full_place);
    let (answer, _) = walk_in(&run, east(), 400);
    let r = run.replay();
    let p = at(&r, w1());
    let off = (i128::from(p.x - east().x).pow(2) + i128::from(p.z - east().z).pow(2)).isqrt();
    let how = moves_ended(&run);
    println!("A2-4 full place: {answer:?}; ended {off} µm from the goal; move-ended {how:?}");
    assert!(matches!(answer, (1, Ok(_))), "a done: {answer:?}");
    assert!(
        off > 300_000 && off <= 3_000_000,
        "short of the goal, near it: {off} µm"
    );
    assert_eq!(
        how,
        vec![answers::DONE_SHORT.to_owned()],
        "it names that it stopped short"
    );
    run.world.stop();
}

/// 0.133 A2-4 (review of #4364, the reviewer's ring): eight bodies stand round the walk's goal, 0.6 m out: seven stay
/// by their own orders, and the second body, on the walker's side, stands still with no order to stay. The goal's
/// spot is free, the ring round it close (0.46 m between neighbours).
fn ringed_goal() -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let on = |dx: i64, dz: i64| Vec3::new(east().x + dx, 0, east().z + dz);
    let p1 = town.surfaces[&ground].place(w1(), frame, at1(), Quat::IDENTITY)?;
    let p2 = town.surfaces[&ground].place(w2(), frame, on(-600_000, 0), Quat::IDENTITY)?;
    let ring = [
        (600_000, 0),
        (424_264, 424_264),
        (0, 600_000),
        (-424_264, 424_264),
        (-424_264, -424_264),
        (0, -600_000),
        (424_264, -424_264),
    ];
    let mut places = Vec::new();
    for (k, (dx, dz)) in ring.into_iter().enumerate() {
        let who = id(60 + k as u64);
        places.push((
            who,
            town.surfaces[&ground].place(who, frame, on(dx, dz), Quat::IDENTITY)?,
        ));
    }
    let mut b = Bodies::new(town, 50_000)?;
    b.add_body(humanoid(), p1)?;
    b.add_body(humanoid(), p2)?;
    for (who, placed) in places {
        b.add_body(humanoid(), placed)?;
        b.runner.staying.insert(who);
    }
    Ok(b)
}

/// The walk is not ended short of its free spot by the ring: a way round and the world's ladder have their turn. The
/// still body stands in the ring's only gap, 459 mm from the ring's bodies either side, and the walker comes to 318 mm
/// behind it. Every way out of the gap passes a ring body or the walker nearer than two bodies' room, or closes on one
/// faster than the guard lets a step aside (#6196): the only way out is back past the walker, and into the ring is its
/// goal. So the world does not step it aside (before #6187 it was carried 176 mm past a ring body); the walk ends by
/// name, and no body comes within two bodies' room of the still body.
#[test]
fn a2_4_a_still_body_in_the_rings_only_gap_is_never_moved_through_the_ring() {
    let run = lockstep_with(ringed_goal);
    let (answer, rungs) = walk_in(&run, east(), 600);
    let r = run.replay();
    let p = at(&r, w1());
    let off = (i128::from(p.x - east().x).pow(2) + i128::from(p.z - east().z).pow(2)).isqrt();
    let how = moves_ended(&run);
    let others: Vec<Id> = std::iter::once(w1()).chain((60..67).map(id)).collect();
    let closest = closest_to(&run, w2(), &others);
    println!(
        "A2-4 ringed goal: {answer:?}; rungs {:?}; ended {off} µm from the goal; move-ended {how:?}; w2 at {:?}; \
         nearest another body came to it {closest} µm",
        names(&rungs),
        at(&r, w2())
    );
    assert_eq!(
        answer,
        (1, Err("goal-unreachable".to_owned())),
        "ended by name"
    );
    assert!(
        rungs
            .iter()
            .filter(|r| r.1 == "souls:step-aside")
            .all(|r| r.2 != w2()),
        "the still body in the gap is not stepped aside"
    );
    assert_eq!(
        at(&r, w2()),
        Vec3::new(east().x - 600_000, 0, east().z),
        "never moved"
    );
    assert!(
        closest >= sim::unstick::APART,
        "two bodies' room kept: {closest} µm"
    );
    run.world.stop();
}

// ---- 0.135 R2 off the clock (follow-up to #4564): a lift whose way must turn its load waits for it off the clock. --

/// How many crews lift in one tick.
const CREWS: u64 = 20;

/// Crew `k`'s front and back walkers and its plank.
fn crew(k: u64) -> (Id, Id, Id) {
    (id(100 + 2 * k), id(101 + 2 * k), id(200 + k))
}

/// Where crew `k`'s front and back stand: as A4's two, the crews in a row north of them 2.5 m apart.
fn crew_at(k: u64) -> (Vec3, Vec3) {
    let z = at1().z + k as i64 * 2_500_000;
    (Vec3::new(at1().x, 0, z), Vec3::new(at2().x, 0, z))
}

/// Where every crew's lift sends its front: inside a room of walls with no door, 4 m square, east of the crews.
fn sealed() -> Vec3 {
    Vec3::new(-30_000_000, 0, 54_000_000)
}

/// Two posts at far corners of the open ground. A world with no terrain has open ground only over the squares its
/// things' boxes span (`sim::ground::OpenGround::squares`): without them, lifting the plank, the one box over its
/// square, takes that square from under the Souls standing on it, and the lift, now judged with the walkers' maps
/// (#7128), is refused `edit.would-bury`.
fn corner_posts(g: Id) -> Vec<(Id, Change)> {
    let int =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    [
        (id(92), Vec3::new(-64_000_000, 0, -80_000_000)),
        (id(93), Vec3::new(-16_000_000, 0, 96_000_000)),
    ]
    .into_iter()
    .map(|(post, at)| {
        let (on, mut c) = create(post, WALLS, g, at);
        if let Change::Create { fields, .. } = &mut c {
            let row = Value::Array([0, 0, 50, 50, 0, 0, 1_000].map(int).to_vec());
            fields.insert(sim::ground::scene::F_SOLIDS, Value::Array(vec![row]));
        }
        (on, c)
    })
    .collect()
}

/// The zone's place: the replica's root, the open ground under it (so a carry reads its fixed geometry, 0.135 C7).
fn zone_place() -> Id {
    id(90)
}

/// The test world with the crews and their planks, on an open ground under the zone's place, and the sealed room's
/// walls: each plank between its crew's two (as A4's), the crews in a row west of the room.
fn crews_world() -> Replica {
    let g = ground();
    let mut changes = vec![create(g, OPEN_GROUND, zone_place(), Vec3::ZERO)];
    changes.extend(corner_posts(g));
    let (on, mut wall) = create(id(91), WALLS, g, sealed());
    let int =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    let rows = [
        [0, 2_000, 2_000, 100],
        [0, -2_000, 2_000, 100],
        [2_000, 0, 100, 2_000],
        [-2_000, 0, 100, 2_000],
    ]
    .iter()
    .map(|[cx, cz, hx, hz]| Value::Array([*cx, *cz, *hx, *hz, 0, 0, 2_400].map(int).to_vec()))
    .collect();
    if let Change::Create { fields, .. } = &mut wall {
        fields.insert(sim::ground::scene::F_SOLIDS, Value::Array(rows));
    }
    changes.push((on, wall));
    for k in 0..CREWS {
        let ((f, b, plank), (at_f, at_b)) = (crew(k), crew_at(k));
        changes.push(create(f, WALKER, g, at_f));
        changes.push(create(b, WALKER, g, at_b));
        changes.push(create(
            plank,
            PLANK,
            g,
            Vec3::new(at_b.x + 1_350_000, 0, at_b.z),
        ));
    }
    world_of(zone_place(), changes)
}

fn crews_bodies() -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let mut placed = Vec::new();
    for k in 0..CREWS {
        let ((f, b, _), (at_f, at_b)) = (crew(k), crew_at(k));
        placed.push(town.surfaces[&ground].place(f, frame, at_f, Quat::IDENTITY)?);
        placed.push(town.surfaces[&ground].place(b, frame, at_b, Quat::IDENTITY)?);
    }
    let mut b = Bodies::new(town, 50_000)?;
    for p in placed {
        b.add_body(humanoid(), p)?;
    }
    Ok(b)
}

/// What a lift was answered, and at which tick.
type Lift = (i64, Result<Vec<u64>, String>);

/// The crews' run: what each lift was answered and at which tick, the zone's state after it, and the clock's ticks
/// over the 50 ms budget while the lifts were taken and answered (ticks 4 to 8), and the longest of those ticks.
#[derive(Debug, PartialEq)]
struct Lifted {
    answers: Vec<Lift>,
    state: [u8; 32],
    over: u64,
    longest_us: u64,
    /// What the engine still keeps for lifts' ways after the run: lifts waiting, ways back not yet read.
    kept: (usize, usize),
}

/// In lockstep, every crew's carry is proposed (tick 1), joined (2) and started (3), then every crew lifts its plank
/// in tick 4, its front sent into the sealed room east of them: the straight way there clips the room's walls, so each
/// lift's way is searched off the clock, and no way gets in (the costliest search: its whole budget, or its band).
/// `deadline`, when given, is how long each act stays open. With `both`, each crew's two carriers lift in tick 4, each
/// to 5 m east of its front on clear ground: the front's lift lands when its way comes back, the back's is refused
/// `carry-lifted`.
fn crews_lift(deadline: Option<replica::time::Micros>, both: bool) -> Lifted {
    let store = Mem::with(Vec::new());
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.measures = true;
    if let Some(d) = deadline {
        cfg.deadline = d;
    }
    cfg.bodies = Some(Box::new(|_: &worldd::bodies::Placed| crews_bodies()));
    cfg.engine = Some((
        tree_rules(),
        vec![activity(CARRY, ["test:front", "test:back"])],
    ));
    let rules = Rules {
        kinds: entries().into(),
        moves: Json::Obj(Vec::new()),
    };
    let world = answers::start(crews_world(), rules, store.clone(), cfg).expect("the world starts");
    let run = Run {
        world,
        store,
        path: std::env::temp_dir().join("r2-off-clock-unused.sock"),
    };
    let run_to = |tick| {
        let (done, ran) = std::sync::mpsc::channel();
        run.world
            .events
            .send(answers::Event::RunTo { tick, done })
            .unwrap();
        ran.recv().expect("the clock ran")
    };
    let mut sequence = BTreeMap::<Id, u64>::new();
    let mut ask = |tick, soul: Id, verb: &str, target, parameters| {
        let s = sequence.entry(soul).or_default();
        *s += 1;
        let (reply, rx) = std::sync::mpsc::channel();
        let bytes = intent_bytes(soul, *s, verb, Some(target), parameters);
        run.world
            .events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
        rx
    };
    let answered = |rx: &std::sync::mpsc::Receiver<Vec<u8>>| {
        rx.try_iter()
            .find(|f| answers::progress_of(f).is_none())
            .map(|f| answer_in(&f).1)
    };
    let health = || {
        let h = parse(&run.world.measures.as_ref().unwrap().health(0)).unwrap();
        let int = |v: Option<&Json>| match v {
            Some(Json::Int(n)) => *n as u64,
            other => panic!("a count: {other:?}"),
        };
        // The last tick's time: its phases' sum.
        let last = match h.get("last_tick_us") {
            Some(Json::Obj(phases)) => phases.iter().map(|(_, us)| int(Some(us))).sum(),
            other => panic!("the last tick's phases: {other:?}"),
        };
        (int(h.get("over_budget")), last)
    };
    let role = |r: &str| p(&[(1, Value::Text(name(r)))]);
    let proposed: Vec<_> = (0..CREWS)
        .map(|k| {
            let kind = p(&[(1, Value::Text(name(&fullname(CARRY))))]);
            ask(1, crew(k).0, "activity:propose", ground(), kind)
        })
        .collect();
    run_to(1);
    let carries: Vec<Id> = proposed
        .iter()
        .map(|rx| run.created(&answered(rx).expect("answered").expect("proposed"), CARRY))
        .collect();
    let mut steps = Vec::new();
    for (k, &c) in carries.iter().enumerate() {
        let (f, b, _) = crew(k as u64);
        steps.push((2, ask(2, f, "activity:join", c, role("test:front"))));
        steps.push((2, ask(2, b, "activity:join", c, role("test:back"))));
        steps.push((3, ask(3, f, "activity:start", c, BTreeMap::new())));
    }
    run_to(3);
    for (tick, rx) in &steps {
        let a = answered(rx).unwrap_or_else(|| panic!("tick {tick}: unanswered"));
        a.unwrap_or_else(|r| panic!("tick {tick}: {r}"));
    }
    let (over_before, _) = health();
    let mut lifts = Vec::new();
    for (k, &c) in carries.iter().enumerate() {
        let ((f, b, plank), (at_f, _)) = (crew(k as u64), crew_at(k as u64));
        let to = match both {
            true => Vec3::new(at_f.x + 5_000_000, 0, at_f.z),
            false => sealed(),
        };
        let lift = p(&[(1, plank.to_value()), (2, point(to).remove(&1).unwrap())]);
        lifts.push(ask(4, f, "carry:lift", c, lift.clone()));
        if both {
            lifts.push(ask(4, b, "carry:lift", c, lift));
        }
    }
    let mut answers: Vec<Option<Lift>> = vec![None; lifts.len()];
    let (mut state, mut longest_us, mut kept) = ([0; 32], 0, (0, 0));
    for tick in 4..=8 {
        let ran = run_to(tick);
        (state, kept) = (ran.state, ran.ways_kept);
        longest_us = longest_us.max(health().1);
        for (a, rx) in answers.iter_mut().zip(&lifts) {
            if a.is_none() {
                *a = answered(rx).map(|r| (tick, r));
            }
        }
    }
    let (over_after, _) = health();
    run.world.stop();
    Lifted {
        answers: answers
            .into_iter()
            .map(|a| a.expect("every lift answered"))
            .collect(),
        state,
        over: over_after - over_before,
        longest_us,
        kept,
    }
}

/// 0.135 R2 off the clock: twenty crews lift in one tick, each lift's way into the sealed room searched (up to
/// `turn::BUDGET` poses, a few milliseconds each in release). The searches run on the way thread, never on the clock
/// (there a search panics the clock in a debug build and is counted in a release build), so no tick runs over its
/// 50 ms, and each lift is answered the tick after it was taken, lockstep having waited for its way before that tick
/// as it waits for every check. Run again with the same inputs, every answer lands at the same tick and the zone ends
/// in the same state.
#[test]
fn r2_twenty_crews_lift_in_one_tick_and_every_tick_is_on_time() {
    let on_clock = sim::commit::checks_on_clock();
    let first = crews_lift(None, false);
    println!(
        "R2 off the clock: {} lifts answered {:?}; ticks 4 to 8 over budget {}, the longest of them {} µs",
        first.answers.len(),
        first
            .answers
            .iter()
            .map(|(t, r)| (*t, r.as_ref().map(|_| "lifted").map_err(String::as_str)))
            .collect::<BTreeSet<_>>(),
        first.over,
        first.longest_us
    );
    assert_eq!(
        sim::commit::checks_on_clock(),
        on_clock,
        "no search on the clock"
    );
    assert!(
        first.answers.iter().all(|(tick, _)| *tick == 5),
        "each lift answered the tick after it was taken: {:?}",
        first.answers
    );
    assert!(
        first.answers.iter().all(|(_, r)| matches!(
            r.as_ref().map_err(String::as_str),
            Err("carry-unproven" | "carry-load-blocked")
        )),
        "each searched, and no way into the sealed room: {:?}",
        first.answers
    );
    // The time bound holds a release build to the 50 ms tick; a debug build on a loaded runner is only reported.
    if !cfg!(debug_assertions) {
        assert_eq!(first.over, 0, "no tick over its budget");
    }
    assert_eq!(
        first.kept,
        (0, 0),
        "nothing kept for the lifts once answered"
    );
    let again = crews_lift(None, false);
    assert_eq!(
        again.answers, first.answers,
        "the same answers at the same ticks"
    );
    assert_eq!(again.state, first.state, "the same state: the run replays");
}

/// 0.135 R2 off the clock: a lift whose way has not come back by its act's deadline is refused `carry-way-late`, and
/// the way that comes back after is dropped (each act open one microsecond: the ways come back before tick 5 and the
/// deadlines pass at its start).
#[test]
fn r2_a_lift_whose_way_is_late_is_refused_by_name() {
    let late = crews_lift(Some(1), false);
    assert!(
        late.answers
            .iter()
            .all(|a| *a == (5, Err("carry-way-late".to_owned()))),
        "{:?}",
        late.answers
    );
    assert_eq!(late.kept, (0, 0), "nothing kept for the late lifts");
}

/// 0.135 R2 off the clock (review of #4593): both carriers of each crew lift their carry in one tick. Both wait for
/// their ways; when the ways come back the front's lift lands and the back's, the same lift, is answered already done
/// (#5373) before it reads its way. Nothing is kept for either afterwards: no lift waiting, no way (and no ground's
/// geometry) held.
#[test]
fn r2_two_carriers_lift_one_carry_in_one_tick_and_nothing_is_kept() {
    let both = crews_lift(None, true);
    // #7128: a lift is answered when it is written with the walkers' maps, the tick after its way comes back; the
    // twenty crews' lifts are written together, all in that tick.
    for (k, pair) in both.answers.chunks(2).enumerate() {
        assert!(
            matches!(&pair[0], (6, Ok(_))),
            "crew {k}'s front lifts: {:?}",
            pair[0]
        );
        assert!(
            matches!(&pair[1], (6, Ok(_))),
            "crew {k}'s back: already done, {:?}",
            pair[1]
        );
    }
    assert_eq!(both.kept, (0, 0), "nothing kept for the lifts");
}

/// N14: a lift whose one cabin runs across and back between its low stop (where it is declared, its stand point 800 mm
/// south) and its high stop 4 m north, east of the walkers. Its `board` sets it off (`under_way`, as the cable car's
/// `ride`) and needs it not under way; it is left by a rise.
fn lift() -> Id {
    id(12)
}
fn lift_at() -> Vec3 {
    Vec3::new(-36_000_000, 0, 30_000_000)
}
fn lift_entry() -> Json {
    parse(
        r#"{ "format": "souls-entry/1", "kind": "test:lift", "owner": "thing",
      "state": { "under_way": { "n": 28, "type": "bool", "default": false, "audience": { "rule": "everyone" } } },
      "points": { "low": { "role": "stand", "at_mm": [0, 0, -800], "yaw_mdeg": 0 },
        "high": { "role": "stand", "at_mm": [0, 0, 3200], "yaw_mdeg": 0 } },
      "slots": { "cabin": { "admits": "body", "posture": "sit", "most": 1, "at_mm": [0, 450, 0], "stand": "low" } },
      "geometry": { "bounds_mm": [2000, 3000, 6000] },
      "forms": {
        "board": { "who": "anyone", "starts": "act",
          "takes": { "seat": { "type": "slot",
            "select": { "of": "free_slots", "in": "this", "anchor": "me", "order": "nearest", "rank": 1 } } },
          "needs": [{ "need": "state", "field": "under_way", "is": false }, { "need": "slot_free", "slot": { "arg": "seat" } }],
          "steps": [{ "step": "walk_to", "point": { "arg": "seat" } }, { "step": "sit", "slot": { "arg": "seat" } }],
          "effects": [{ "change": "reparent", "what": "actor", "into": { "arg": "seat" }, "event": "boarded" },
            { "change": "set", "field": "under_way", "to": true, "event": "set_off" }] },
        "get_off": { "who": "anyone", "starts": "act", "steps": [{ "step": "rise" }] },
        "signal": { "who": "anyone", "starts": "act", "needs": [{ "need": "state", "field": "under_way", "is": false }],
          "steps": [], "effects": [] } },
      "ride": { "seats": ["cabin"], "stops": ["low", "high"], "returns": true, "start": "board",
        "speed_mm_s": 1000, "ground": "level" } }"#,
    )
    .unwrap()
}
/// How long the lift's cabin waits at each stop here, µs: 8 s, not a ride's 3 minutes, so a test sees a whole lap (8 s
/// at the low stop from the world's start, 4 s up, 8 s at the high stop, 4 s down, and again).
const LIFT_STOP: i64 = 8_000_000;
/// The lift's cabin seat as a served world registers it, and its run (`sim::courses::rides::seat_runs`, as
/// `worldd::places::runs` gives it) on the open ground, from simulation time zero, each stop
/// [`LIFT_STOP`] long.
fn lift_place(ground: Id) -> (sim::slots::PlaceAt, sim::courses::rides::SeatRun) {
    let place = sim::slots::PlaceAt {
        thing: lift(),
        place: replica::moves::Place {
            slot: 1,
            height: 450_000,
            stand: [0, -800_000],
        },
        point: Vec3::new(lift_at().x, 450_000, lift_at().z),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
    };
    let seats = BTreeMap::from([(1, place.clone())]);
    let at = lift_at();
    let mut runs = sim::courses::rides::seat_runs(
        &lift_entry(),
        &seats,
        &|p: Vec3| p.plus(at).ok(),
        &|_, _| Some(0),
        0,
    );
    assert_eq!(runs.len(), 1, "the cabin runs");
    let mut r = runs.remove(0);
    for s in &mut r.course.stations {
        s.dwell = LIFT_STOP;
    }
    r.course.within = r.course.load().expect("a lap").period;
    assert_eq!(r.ends.len(), 1, "its trip's end sets under_way back");
    (place, r)
}

/// The lift's `under_way` (field 28) as the log has it: 1 set off, 0 not.
fn under_way(r: &Replica) -> Option<Value> {
    let t = r.tree();
    t.node(t.handle(lift()).unwrap())
        .unwrap()
        .fields()
        .get(&28)
        .cloned()
}

#[test]
fn n14_lift_fixture_refuses_before_start_and_admits_at_its_actual_stop() {
    let b = bodies().expect("the fixture's bodies");
    assert_eq!(
        b.slots.boardable_seat(lift(), -1).unwrap_err().name,
        "boarding-frame-away"
    );
    b.slots
        .boardable_seat(lift(), 0)
        .expect("the fixture starts at its actual low stop at simulation time zero");
}

/// A real gateway connection to the existing controlled simulation fixture.
fn n14_client(run: &Run, soul: Id) -> Client {
    let (client, server) = UnixStream::pair().unwrap();
    client
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    let door = run.world.door();
    std::thread::spawn(move || answers::serve(door, server));
    Client(client, soul, 0, Vec::new(), Vec::new())
}

/// Advance the authoritative simulation clock, waiting for checks and durable answers.
fn n14_at(run: &Run, ms: i64) {
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo {
            tick: ms / 50,
            done,
        })
        .unwrap();
    ran.recv_timeout(Duration::from_secs(20)).unwrap();
}

/// The sync response proves the gateway queued the preceding intent before RunTo is sent.
/// No simulation tick runs while this barrier is waiting.
fn n14_act(
    run: &Run,
    client: &mut Client,
    verb: &str,
    through_ms: i64,
) -> Result<Vec<u64>, String> {
    client.send(verb, Some(lift()), BTreeMap::new());
    client.raw(
        &encode(&Value::Map(BTreeMap::from([(
            replica::sync::wire::ASK,
            Value::Uint(1),
        )])))
        .unwrap(),
    );
    let mut len = [0; 4];
    client.0.read_exact(&mut len).unwrap();
    let mut frame = vec![0; u32::from_be_bytes(len) as usize];
    client.0.read_exact(&mut frame).unwrap();
    let Value::Map(sync) = decode(&frame).unwrap().value else {
        panic!("a sync answer")
    };
    assert_eq!(sync.get(&replica::sync::wire::ASK), Some(&Value::Uint(1)));
    n14_at(run, through_ms);
    client.answer()
}

/// N14: a Soul boards a cabin at its stop through the gateway, setting the lift off; another is refused while it is
/// under way. The rider is carried in its seat while the cabin is between stops (a rise is refused `boarding-frame-away`
/// and it stays in the slot), and gets off at the far stop, on its feet at that stop's stand point, 4 m from where it
/// got on: never set down mid-way, never left aloft. The trip ended at that stop (`under_way` back to false), so the
/// lift is never stuck under way: while the cabin is away a board is refused before any walk, saying when it is back,
/// and once it is back the Soul boards it again.
#[test]
fn n14_a_soul_rides_a_cabin_gets_off_at_the_far_stop_and_boards_again_through_the_gateway() {
    let run = lockstep();
    let (mut a, mut b) = (n14_client(&run, w1()), n14_client(&run, w2()));
    let boarded = n14_act(&run, &mut a, "test:board", 7_000);
    println!("N14 board: {boarded:?}");
    boarded.expect("boarded at its stop");
    let r = run.replay();
    assert_eq!(parent(&r, w1()), (Some(lift()), Some(1)));
    assert_eq!(under_way(&r), Some(Value::Uint(1)), "set off");
    // The world wrote the cabin's course onto the lift at its start, for every copy and the page to read.
    let t = r.tree();
    let written = t
        .node(t.handle(lift()).unwrap())
        .unwrap()
        .fields()
        .get(&replica::schedule::F_SEAT_COURSES)
        .cloned();
    let Some(Value::Map(courses)) = written else {
        panic!("no seat courses on the lift: {written:?}")
    };
    let course = replica::schedule::course::Course::read(&courses[&1]).expect("a course");
    assert_eq!(course.stations.len(), 2);
    assert_eq!(course.stations[1].at.z - course.stations[0].at.z, 4_000_000);
    // The gateway still frames real requests, while the existing lockstep fixture owns simulation time.
    // Completed ticks, rather than wall time or request starvation, determine every phase below.
    let lap = course.t0;
    assert_eq!(lap, 0, "the course and simulation share their origin");
    let into = || Duration::from_micros((run.world.beat.read().0 * 50_000 - lap).max(0) as u64);
    let at = |ms| n14_at(&run, ms);
    println!("N14 boarded {:?} into the lap", into());
    let other = n14_act(&run, &mut b, "test:board", 7_500);
    println!("N14 another board while under way: {other:?}");
    assert!(other.is_err(), "its one seat is taken");
    // On its way to the far stop (it leaves 8 s in and takes 4 s): carried, not set down.
    at(10_000);
    let away = n14_act(&run, &mut a, "test:get_off", 10_200);
    println!("N14 get off on the way: {away:?} {:?} into the lap", into());
    assert_eq!(away, Err("boarding-frame-away".to_owned()));
    assert_eq!(
        parent(&run.replay(), w1()),
        (Some(lift()), Some(1)),
        "still in its seat"
    );
    // At the far stop (12 s in, for 8 s), the actual world has ended the trip.
    at(12_500);
    assert_eq!(
        under_way(&run.replay()),
        Some(Value::Uint(0)),
        "the trip ended at the stop"
    );
    let off = n14_act(&run, &mut a, "test:get_off", 16_000);
    println!(
        "N14 get off at the far stop: {off:?} {:?} into the lap",
        into()
    );
    off.expect("gets off at the far stop");
    // It steps off its seat to the stop's stand point over the rise's recovery (sim::slots::step_track): read where it
    // stands once that step is in the stream.
    at(16_500);
    let r = run.replay();
    assert_eq!(parent(&r, w1()), (Some(ground()), None), "on the ground");
    let t = r.tree();
    let p = t
        .node(t.handle(w1()).unwrap())
        .unwrap()
        .place()
        .unwrap()
        .position;
    let high = Vec3::new(lift_at().x, 0, lift_at().z + 3_200_000);
    println!("N14 stands at {p:?}, the far stand point {high:?}");
    assert!(
        (p.x - high.x).abs() <= 300_000 && (p.z - high.z).abs() <= 300_000,
        "at the far stop's stand point"
    );
    // While the cabin is on its way back, a board is refused before any walk, saying when it is back.
    at(21_000);
    let early = n14_act(&run, &mut a, "test:board", 21_200);
    println!(
        "N14 board while the cabin is away: {early:?} {:?} into the lap",
        into()
    );
    assert_eq!(early, Err("boarding-frame-away".to_owned()));
    let still = run.replay();
    let t = still.tree();
    assert_eq!(
        t.node(t.handle(w1()).unwrap())
            .unwrap()
            .place()
            .unwrap()
            .position,
        p,
        "not walked toward a cabin that is away"
    );
    // Back at its stop: the Soul boards it again.
    at(24_500);
    let again = n14_act(&run, &mut a, "test:board", 31_500);
    println!("N14 board again: {again:?} {:?} into the lap", into());
    again.expect("boards again once the cabin is back");
    let r = run.replay();
    assert_eq!(parent(&r, w1()), (Some(lift()), Some(1)), "aboard again");
    assert_eq!(under_way(&r), Some(Value::Uint(1)), "set off again");
    run.stop();
}

/// #8184: an act refused while the ride is under way says when its trip ends. The lift set off from its low stop 7 s
/// into the lap; its trip ends when the cabin next comes to a stop, at the high stop 12 s in. (Its one seat is taken, so
/// another Soul's `signal`, which needs it not under way, is the act refused.)
#[test]
fn n14_an_act_refused_while_the_lift_is_under_way_says_when_its_trip_ends() {
    let run = lockstep();
    let (mut a, mut b) = (n14_client(&run, w1()), n14_client(&run, w2()));
    n14_act(&run, &mut a, "test:board", 7_000).expect("boarded at its stop");
    let other = n14_act(&run, &mut b, "test:signal", 7_500);
    let said = b.detail().unwrap_or_default();
    println!("#8184 signal while under way: {other:?} {said}");
    assert_eq!(other, Err("field_differs".to_owned()));
    // #8188: in words, R2's `changes` not passed on as JSON.
    assert!(
        said.starts_with("it is under way; it must not be;") && !said.contains('{'),
        "says its trip ends in 5 s: {said}"
    );
    assert!(
        said.ends_with("; its under way becomes false in 5 s, when its trip ends; next: wait 5 s, then ask again"),
        "names the wait as its next step: {said}"
    );
    run.stop();
}

/// #8184: an act refused by a state the world itself changes says when. The rack rings (its fade comes due in 2 s), and
/// a strike that needs it quiet is refused naming the fade, what it sets and when.
#[test]
fn a_refused_state_need_says_when_the_worlds_own_timer_changes_it() {
    let (run, mut a, _) = serve("i8184");
    let none = BTreeMap::new;
    a.act("test:ring", Some(rack()), none()).expect("it rings");
    let again = a.act("test:strike", Some(rack()), none());
    let said = a.detail().unwrap_or_default();
    println!("#8184 strike while it rings: {again:?} {said}");
    assert_eq!(again, Err("field_differs".to_owned()));
    // #8188: in words, with one next step: the fix R2 names (`hush`), or the wait for the fade.
    assert!(
        said.starts_with("it is ringing; it must not be; its ringing becomes false in ")
            && said.contains(" s, by the world's fade; next: hush, or wait ")
            && !said.contains('{'),
        "says it in words, with the wait as its next step: {said}"
    );
    run.stop();
}

/// N14 review: a small wheel of four gondolas (bottom, right, top, left of a ring 2 m across, its bottom 0.45 m up), all
/// boarded from one stand point 1 m in front of it, 5 m north of the first walker. Its `board` names no gondola.
fn wheel() -> Id {
    id(13)
}
fn wheel_at() -> Vec3 {
    Vec3::new(-40_000_000, 0, 36_000_000)
}
fn wheel_entry() -> Json {
    parse(
        r#"{ "format": "souls-entry/1", "kind": "test:wheel", "owner": "thing",
      "points": { "boarding": { "role": "stand", "at_mm": [0, 0, -1000] }, "out": { "role": "stand", "at_mm": [0, 0, 1000] } },
      "slots": {
        "g1": { "admits": "body", "posture": "sit", "most": 1, "at_mm": [0, 450, 0], "stand": "boarding" },
        "g2": { "admits": "body", "posture": "sit", "most": 1, "at_mm": [2000, 2450, 0], "stand": "boarding" },
        "g3": { "admits": "body", "posture": "sit", "most": 1, "at_mm": [0, 4450, 0], "stand": "boarding" },
        "g4": { "admits": "body", "posture": "sit", "most": 1, "at_mm": [-2000, 2450, 0], "stand": "boarding" } },
      "geometry": { "bounds_mm": [5000, 5000, 3000] },
      "forms": {
        "board": { "who": "anyone", "starts": "act",
          "takes": { "seat": { "type": "slot",
            "select": { "of": "free_slots", "in": "this", "anchor": "me", "order": "nearest", "rank": 1 } } },
          "needs": [{ "need": "slot_free", "slot": { "arg": "seat" } }],
          "steps": [{ "step": "walk_to", "point": { "arg": "seat" } }, { "step": "sit", "slot": { "arg": "seat" } }],
          "effects": [{ "change": "reparent", "what": "actor", "into": { "arg": "seat" }, "event": "boarded" }] } },
      "ride": { "seats": ["g1", "g2", "g3", "g4"], "stops": ["boarding", "out"], "returns": false, "start": "board",
        "speed_mm_s": 1000, "ground": "level" } }"#,
    )
    .unwrap()
}
/// The wheel's four places as a served world registers them, and their runs, each step a stop of 40 s, the wheel's
/// clock set so that at the world's start it stands at the step where gondola 1 is at the top, out of reach, and two
/// others wait at the platform (world time is real time).
#[allow(clippy::disallowed_methods)]
fn wheel_places(ground: Id) -> Vec<(sim::slots::PlaceAt, sim::courses::rides::SeatRun)> {
    let at = wheel_at();
    let declared = [
        (1, Vec3::new(0, 450_000, 0)),
        (2, Vec3::new(2_000_000, 2_450_000, 0)),
        (3, Vec3::new(0, 4_450_000, 0)),
        (4, Vec3::new(-2_000_000, 2_450_000, 0)),
    ];
    let registered: BTreeMap<u64, sim::slots::PlaceAt> = declared
        .iter()
        .map(|(n, p)| {
            (
                *n,
                sim::slots::PlaceAt {
                    thing: wheel(),
                    place: replica::moves::Place {
                        slot: *n,
                        height: p.y,
                        stand: [-p.x, -1_000_000 - p.z],
                    },
                    point: p.plus(at).unwrap(),
                    facing: Quat::IDENTITY,
                    floor: ground,
                    more: Vec::new(),
                    turns: Vec::new(),
                },
            )
        })
        .collect();
    let mut runs = sim::courses::rides::seat_runs(
        &wheel_entry(),
        &registered,
        &|p: Vec3| p.plus(at).ok(),
        &|_, _| Some(0),
        0,
    );
    assert_eq!(runs.len(), 4, "every gondola runs");
    for r in &mut runs {
        for s in &mut r.course.stations {
            s.dwell = 40_000_000;
        }
    }
    // Gondola 1's third stop (two steps round) is the top; start the clock 1 s into it.
    let table = runs[0].course.load().unwrap();
    let top = table
        .legs
        .iter()
        .filter(|l| l.stop.is_some())
        .nth(2)
        .unwrap()
        .start;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_micros() as i64;
    for r in &mut runs {
        r.course.t0 = now - top - 1_000_000;
        r.course.within = r.course.load().unwrap().period;
    }
    runs.into_iter()
        .map(|r| (registered[&r.slot].clone(), r))
        .collect()
}

/// N14 review: a Soul's `board` on a big wheel names no gondola. At a step where gondola 1 is up the wheel the world
/// picks one that waits at the platform (not the nearest stand point's first, gondola 1), walks the Soul there and
/// seats it: it is never sent to a gondola that is aloft.
#[test]
fn n14_a_wheel_is_boarded_at_a_gondola_that_waits_while_gondola_1_is_aloft_through_the_gateway() {
    let (run, mut a, _) = serve("n14w");
    let boarded = a.act("test:board", Some(wheel()), BTreeMap::new());
    println!("N14 wheel board: {boarded:?}");
    boarded.expect("boarded at a waiting gondola");
    let (parent, slot) = parent(&run.replay(), w1());
    assert_eq!(parent, Some(wheel()));
    println!("N14 wheel: in gondola {slot:?}");
    assert!(
        matches!(slot, Some(2..=4)),
        "not gondola 1, aloft: {slot:?}"
    );
    run.stop();
}

/// #7292: a move over is never made from a seat that moves with its cabin (N14, `Slots::seated_in`): a Soul in a
/// gondola of the big wheel asking to board another gondola of it, named, is refused by name: its walk there is
/// refused by the gondola's hold on its legs. It stays in the gondola it boarded.
#[test]
fn i7292_a_move_over_from_a_gondola_is_refused_and_the_soul_stays_in_it() {
    let (run, mut a, _) = serve("i7292w");
    let boarded = a.act("test:board", Some(wheel()), BTreeMap::new());
    println!("#7292 wheel board: {boarded:?}");
    boarded.expect("boarded at a waiting gondola");
    let first = parent(&run.replay(), w1());
    // Another gondola, named: with none named the world gives a Soul the seat it already sits in (#7193).
    let other = if first.1 == Some(2) { "g3" } else { "g2" };
    let named = BTreeMap::from([(
        1,
        Value::Array(vec![Value::Array(vec![
            Value::Bytes(b"seat".to_vec()),
            Value::Bytes(other.as_bytes().to_vec()),
        ])]),
    )]);
    let again = a.act("test:board", Some(wheel()), named);
    let detail = a.detail();
    println!("#7292 board {other} from {first:?}: {again:?} {detail:?}");
    let after = parent(&run.replay(), w1());
    run.stop();
    assert_eq!(first.0, Some(wheel()), "in a gondola");
    assert_eq!(again, Err("resource-held".to_owned()), "refused by name");
    assert_eq!(after, first, "still in the gondola it boarded");
}

// --- A far approach planned off the clock -----------------------------------------------------------------------------

/// Vessel `k` of two past the ring from the walkers, 2 m apart: no straight walk reaches them, so a place to stand at
/// one is found by a route search.
fn far_vessel(k: u64) -> Id {
    id(14 + k)
}
fn past_the_ring(k: u64) -> Vec3 {
    Vec3::new(90_000_000, 0, k as i64 * 2_000_000 - 1_000_000)
}

/// Two Souls far off take at once, each its own vessel past the ring: each take's approach walk looks for a place to
/// stand by its vessel from where the Soul stands, a route search round the ring. It runs on the planner, never on
/// the clock (where a debug build panics the clock, and a release build counts it), and the form waits for it as a
/// walk does. Both takes land, each vessel in its Soul's hand.
#[test]
fn two_far_souls_take_at_once_and_their_approaches_are_planned_off_the_clock() {
    let on_clock = sim::commit::checks_on_clock();
    let mut changes = built();
    for k in 0..2 {
        changes.push(create(far_vessel(k), VESSEL, ground(), past_the_ring(k)));
    }
    let world = || world_of(zone_place(), changes.clone());
    let run = lockstep_on(world(), bodies);
    let takes: Vec<_> = [w1(), w2()]
        .into_iter()
        .zip(0..)
        .map(|(w, k)| {
            let (reply, rx) = std::sync::mpsc::channel();
            let bytes = intent_bytes(w, 1, "test:take", Some(far_vessel(k)), BTreeMap::new());
            run.world
                .events
                .send(answers::Event::ArrivalAt {
                    tick: 1,
                    bytes,
                    reply,
                })
                .unwrap();
            rx
        })
        .collect();
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo { tick: 4_000, done })
        .unwrap();
    ran.recv()
        .expect("the clock ran (a route search on it panics it in a debug build)");
    let r = run.replay_on(world());
    for ((rx, w), k) in takes.iter().zip([w1(), w2()]).zip(0..) {
        let ends: Vec<_> = rx
            .try_iter()
            .filter(|f| answers::progress_of(f).is_none())
            .map(|f| answer_in(&f))
            .collect();
        println!(
            "far take {k}: {ends:?}; body at {:?}, vessel parent {:?}",
            at(&r, w),
            parent(&r, far_vessel(k))
        );
        assert!(
            matches!(ends[..], [(1, Ok(_))]),
            "take {k} answered once, taken: {ends:?}"
        );
        assert_eq!(parent(&r, far_vessel(k)).0, Some(w), "in its Soul's hand");
    }
    assert_eq!(
        sim::commit::checks_on_clock(),
        on_clock,
        "no route search on the clock"
    );
    run.world.stop();
}

// #5803: serialize the public Motion changes from the existing publication API. The
// same-frame fixture needs no transfer; resting samples retain the writer's reparent.
fn motion_start_part(b: &mut Bodies, r: &Replica) -> Part {
    let mut sequence = r.version();
    let effects = b
        .motion(r.tree())
        .into_iter()
        .map(|s| {
            assert!(
                s.to.is_none(),
                "this fixture stays on the same support/frame"
            );
            let h = s.handoff;
            let mut changes = vec![ChangeRec {
                change: Change::Motion(h),
                rest: Rest::new(),
            }];
            if h.linear == Vec3::ZERO {
                changes.push(ChangeRec {
                    change: Change::Reparent {
                        node: h.node,
                        from: h.pose.frame,
                        pose: h.pose,
                    },
                    rest: Rest::new(),
                });
            }
            let current = sequence;
            sequence += 1;
            Effect {
                envelope: Envelope {
                    sequence: current,
                    at: h.at,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: s.audience,
                    node: h.node,
                },
                body: Body::Changes(changes),
                events: None,
                rest: Rest::new(),
            }
        })
        .collect();
    let part = Part::of_effects(r.header().hash().to_bytes(), effects).unwrap();
    Part::read(&encode(&part.to_value()).unwrap()).unwrap()
}

fn motion_start_fixture(restart: bool) -> (Bodies, Replica) {
    let mut b = bodies().unwrap();
    let mut r = world();
    // Publish once, then remain quiet for longer than one second.
    let first = motion_start_part(&mut b, &r);
    r.apply(&first).unwrap();
    b.step(1_500_000);
    assert!(b.motion(r.tree()).is_empty(), "idle bodies stay silent");
    if restart {
        // Recreate the controller at the identical recorded resting pose and clock.
        let prior = b.poses();
        b = bodies().unwrap();
        b.begin(1_500_000);
        assert_eq!(b.poses(), prior);
    }
    let started = b.start(vec![(
        id(5803),
        worldd::bodies::Asked {
            body: w1(),
            actor: Actor::Soul(w1()),
            ask: worldd::bodies::Ask::Walk {
                node: ground(),
                point: Some(south(3_000_000)),
                gait: None,
            },
            fallbacks: Vec::new(),
        },
    )]);
    assert!(
        started.iter().all(|(_, result)| result.is_ok()),
        "{started:?}"
    );
    (b, r)
}

fn motion_start_record(catch_up: bool, restart: bool) -> (Vec<u8>, Pose, i64) {
    // Observe the true first transition in a separate deterministic run. Never
    // infer its time from the publication clock or the old public sample.
    let (mut reference, _) = motion_start_fixture(false);
    let (before, start_at, first_at) = loop {
        let before = reference.runner.controller.body(w1()).unwrap().pose;
        let at = reference.runner.now;
        assert!(at < 2_500_000, "the walk must start");
        reference.step(at + reference.runner.tick);
        if reference
            .runner
            .controller
            .body(w1())
            .unwrap()
            .pose
            .position
            != before.position
        {
            break (before, at, reference.runner.now);
        }
    };
    let (mut b, mut r) = motion_start_fixture(restart);
    let publish_at = first_at + if catch_up { 3 * b.runner.tick } else { 0 };
    b.step(publish_at);
    assert_ne!(
        b.runner.controller.body(w1()).unwrap().pose.position,
        before.position
    );
    let part = motion_start_part(&mut b, &r);
    let bytes = encode(&part.to_value()).unwrap();
    r.apply(&part).expect("serialized public motion applies");
    let mut replay = world();
    // The initial fixture publication is empty; this public part replays directly.
    replay.apply(&Part::read(&bytes).unwrap()).unwrap();
    assert_eq!(replay.tree().to_state(), r.tree().to_state());
    (bytes, before, start_at)
}

fn assert_motion_start(bytes: &[u8], before: Pose, at: i64) {
    let motions: Vec<_> = Part::read(bytes)
        .unwrap()
        .effects
        .into_iter()
        .flat_map(|e| {
            let Body::Changes(changes) = e.body else {
                return Vec::new();
            };
            changes
                .into_iter()
                .filter_map(|c| match c.change {
                    Change::Motion(h) if h.node == w1() => Some(h),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let advanced = motions
        .iter()
        .position(|h| h.pose.position != before.position)
        .expect("an advanced sample");
    assert!(
        motions[..advanced]
            .iter()
            .any(|h| h.pose == before && h.at == at),
        "public Motion omits the true pre-step endpoint at {at}: {motions:?}"
    );
}

#[test]
fn motion_start_serializes_true_endpoint_after_long_rest() {
    let (bytes, before, at) = motion_start_record(false, false);
    assert_motion_start(&bytes, before, at);
}

/// #5803: publication order and the physical sample clock are separate contracts.
/// Use the real answers writer, not the helper that constructs a Part above.
#[test]
fn motion_start_keeps_serialized_envelopes_monotone_and_earlier_samples() {
    let run = lockstep();
    let (reply, _answers) = std::sync::mpsc::channel();
    for (soul, to) in [
        (w1(), south(3_000_000)),
        (w2(), Vec3::new(at2().x, 0, at2().z - 3_000_000)),
    ] {
        run.world
            .events
            .send(answers::Event::ArrivalAt {
                tick: 31,
                bytes: intent_bytes(soul, 1, "test:walk", Some(ground()), point(to)),
                reply: reply.clone(),
            })
            .unwrap();
    }
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo { tick: 40, done })
        .unwrap();
    ran.recv().unwrap();
    let store = run.store.clone();
    run.stop();
    let bytes = store.0.lock().unwrap().bytes.clone();
    let parts: Vec<_> = recover(&bytes)
        .unwrap()
        .records
        .into_iter()
        .filter(|record| !sim::recorder::is_input(record))
        .map(|record| Part::read(&record).unwrap())
        .collect();
    let effects: Vec<_> = parts.iter().flat_map(|part| &part.effects).collect();
    for (soul, initial) in [(w1(), at1()), (w2(), at2())] {
        let samples: Vec<_> = effects
            .iter()
            .flat_map(|effect| match &effect.body {
                Body::Changes(changes) => changes.as_slice(),
                _ => &[],
            })
            .filter_map(|change| match &change.change {
                Change::Motion(sample) if sample.node == soul => Some(sample),
                _ => None,
            })
            .collect();
        let advanced = samples
            .iter()
            .position(|sample| sample.pose.position != initial)
            .expect("the real controller advanced");
        let endpoint = samples[..advanced]
            .iter()
            .find(|sample| sample.at >= 1_500_000 && sample.pose.position == initial)
            .expect("the actual pre-step endpoint survives serialization");
        assert_eq!(endpoint.linear, Vec3::ZERO);
        assert_eq!(samples[advanced].at - endpoint.at, 50_000);
        assert_eq!(samples[advanced].pose.frame, endpoint.pose.frame);
        assert_eq!(samples[advanced].pose.support, endpoint.pose.support);
    }
    for pair in effects.windows(2) {
        assert!(pair[0].envelope.sequence < pair[1].envelope.sequence);
        assert!(
            pair[0].envelope.at <= pair[1].envelope.at,
            "canonical time reversal: sequence {} at {} then sequence {} at {}",
            pair[0].envelope.sequence,
            pair[0].envelope.at,
            pair[1].envelope.sequence,
            pair[1].envelope.at,
        );
    }
    // Exercise the same strict native reader used by historyTimeline, with the real log's public view.
    // The ordinary view builder preserves record order; no sorting or timestamp rewriting happens here.
    let initial = world();
    let state = initial.tree().to_state();
    let redactions = replica::views::Redactions::default();
    let views = replica::views::build(
        &state,
        initial.header(),
        &parts,
        &[replica::views::Key {
            node: state.root,
            level: replica::views::Level::Sampled,
            audience: Audience::Everyone,
        }],
        &redactions,
    )
    .unwrap();
    let bundle = replica::history::Bundle::new(
        initial.header().hash().to_bytes(),
        0,
        60_000_000,
        replica::history::public_snapshot(&state, &redactions),
        views[0].to_value(),
    )
    .unwrap();
    let timeline = replica::history::timeline::Timeline::read(
        initial.header().stored(),
        bundle.bytes(),
        &bundle.hash(),
        0,
        2_000_000,
    )
    .expect("fresh actual serialized motion passes strict native history playback");
    assert!(timeline.stats.records > 0);
    assert!(!timeline.transitions.is_empty());
}

/// #5730: a form that walks a Soul to a place and then links it there (the conference lectern's take, the circle's
/// join here) is written in world time order: its entries come after the place's hand-off of the body in the same
/// tick, and were stamped a tick earlier, so the page's validated timeline refused the whole bundle. Use the real
/// answers writer and read its log with the same strict reader as historyTimeline.
#[test]
fn a_form_that_takes_a_place_writes_its_entries_in_world_time_order() {
    let run = lockstep();
    let (reply, answers) = std::sync::mpsc::channel();
    let place = Value::Array(vec![Value::Array(vec![
        Value::Bytes(b"place".to_vec()),
        Value::Bytes(b"circle".to_vec()),
    ])]);
    run.world
        .events
        .send(answers::Event::ArrivalAt {
            tick: 31,
            bytes: intent_bytes(w1(), 1, "test:join", Some(circle()), p(&[(1, place)])),
            reply,
        })
        .unwrap();
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo { tick: 400, done })
        .unwrap();
    ran.recv().unwrap();
    let r = run.replay();
    let store = run.store.clone();
    run.stop();
    let frames: Vec<Vec<u8>> = answers.try_iter().collect();
    assert_eq!(
        parent(&r, w1()),
        (Some(circle()), Some(1)),
        "the Soul stands in the circle ({} answers)",
        frames.len()
    );
    let bytes = store.0.lock().unwrap().bytes.clone();
    let parts: Vec<_> = recover(&bytes)
        .unwrap()
        .records
        .into_iter()
        .filter(|record| !sim::recorder::is_input(record))
        .map(|record| Part::read(&record).unwrap())
        .collect();
    let effects: Vec<_> = parts.iter().flat_map(|part| &part.effects).collect();
    assert!(
        effects
            .iter()
            .any(|e| matches!(e.envelope.cause, Cause::Intent(_))
                && matches!(&e.body, Body::Changes(c) if c.iter().any(|c| matches!(c.change, Change::Link { .. })))),
        "the form's link is written"
    );
    for pair in effects.windows(2) {
        assert!(
            pair[0].envelope.at <= pair[1].envelope.at,
            "canonical time reversal: sequence {} at {} then sequence {} at {}",
            pair[0].envelope.sequence,
            pair[0].envelope.at,
            pair[1].envelope.sequence,
            pair[1].envelope.at,
        );
    }
    let initial = world();
    let state = initial.tree().to_state();
    let redactions = replica::views::Redactions::default();
    let views = replica::views::build(
        &state,
        initial.header(),
        &parts,
        &[replica::views::Key {
            node: state.root,
            level: replica::views::Level::Sampled,
            audience: Audience::Everyone,
        }],
        &redactions,
    )
    .unwrap();
    let bundle = replica::history::Bundle::new(
        initial.header().hash().to_bytes(),
        0,
        60_000_000,
        replica::history::public_snapshot(&state, &redactions),
        views[0].to_value(),
    )
    .unwrap();
    let timeline = replica::history::timeline::Timeline::read(
        initial.header().stored(),
        bundle.bytes(),
        &bundle.hash(),
        0,
        60_000_000,
    )
    .expect("the place-taking form's history plays on the strict timeline");
    assert!(!timeline.transitions.is_empty());
}

#[test]
fn motion_start_retains_first_endpoint_across_caught_up_ticks() {
    let (bytes, before, at) = motion_start_record(true, false);
    assert_motion_start(&bytes, before, at);
}

#[test]
fn motion_start_serialized_replay_and_resting_restart_are_deterministic() {
    let first = motion_start_record(true, false);
    assert_eq!(
        motion_start_record(true, false),
        first,
        "deterministic replay"
    );
    assert_eq!(motion_start_record(true, true), first, "resting restart");
    assert_motion_start(&first.0, first.1, first.2);
}

/// A test skill uses the real runner/controller for two moves separated by rest.
struct MotionPulses(Vec<(i64, i64)>);
impl replica::host::Skill for MotionPulses {
    fn shape(&self) -> replica::bodies::SkillShape {
        replica::bodies::SkillShape {
            name: name("test:motion-pulses"),
            claims: vec![replica::bodies::Want::All(Class::Locomotion)],
            blocks: Vec::new(),
            cancelled_by: Vec::new(),
        }
    }
    fn step(&mut self, host: &mut dyn replica::host::Host) -> replica::host::Progress {
        let moving = self
            .0
            .iter()
            .any(|&(start, end)| start <= host.now() && host.now() < end);
        host.control(replica::pose::ControllerInput {
            velocity: if moving {
                Vec3::new(0, 0, -1_000_000)
            } else {
                Vec3::ZERO
            },
            mode: replica::pose::Mode::Surface,
        });
        replica::host::Progress::Going
    }
}

fn motion_pulses(spans: Vec<(i64, i64)>) -> (Bodies, Replica) {
    let mut b = bodies().unwrap();
    let r = world();
    b.step(1_500_000);
    assert!(b.motion(r.tree()).is_empty());
    b.runner.start(w1(), Box::new(MotionPulses(spans))).unwrap();
    (b, r)
}

#[test]
fn motion_start_keeps_each_transition_when_one_publication_contains_two_starts() {
    let spans = vec![(1_500_000, 1_600_000), (1_650_000, 1_750_000)];
    let (mut b, mut r) = motion_pulses(spans.clone());
    let (mut reference, _) = motion_pulses(spans);
    let mut starts = Vec::new();
    while reference.runner.now < 1_800_000 {
        let prior = *reference.runner.controller.body(w1()).unwrap();
        let at = reference.runner.now;
        reference.step(at + reference.runner.tick);
        let next = reference.runner.controller.body(w1()).unwrap();
        if prior.linear == Vec3::ZERO && next.linear != Vec3::ZERO {
            starts.push((at, prior.pose));
        }
    }
    assert_eq!(starts.len(), 2);
    b.step(1_800_000);
    assert_eq!(
        b.poses(),
        reference.poses(),
        "catch-up changes no physical movement"
    );
    let part = motion_start_part(&mut b, &r);
    let bytes = encode(&part.to_value()).unwrap();
    let motions: Vec<_> = part
        .effects
        .iter()
        .flat_map(|e| match &e.body {
            Body::Changes(cs) => cs
                .iter()
                .filter_map(|c| match &c.change {
                    Change::Motion(h) if h.node == w1() => Some(*h),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect();
    assert_eq!(
        motions.len(),
        3,
        "two starts, then the current resting sample"
    );
    assert_eq!(
        motions[..2]
            .iter()
            .map(|h| (h.at, h.pose))
            .collect::<Vec<_>>(),
        starts
    );
    assert!(motions.windows(2).all(|pair| pair[0].at < pair[1].at));
    r.apply(&Part::read(&bytes).unwrap()).unwrap();
    assert!(
        b.motion(r.tree()).is_empty(),
        "published starts are drained"
    );
    b.step(3_000_000);
    assert!(b.motion(r.tree()).is_empty(), "continued rest stays silent");
}

#[test]
fn motion_start_preserves_moving_keyframe_cadence_and_standing_turns() {
    let (mut b, mut r) = motion_pulses(vec![(1_500_000, 2_000_000)]);
    let mut published = Vec::new();
    for at in (1_550_000..=2_100_000).step_by(50_000) {
        b.step(at);
        let part = motion_start_part(&mut b, &r);
        for e in &part.effects {
            if let Body::Changes(cs) = &e.body {
                published.extend(cs.iter().filter_map(|c| match &c.change {
                    Change::Motion(h) if h.node == w1() => Some((h.at, h.linear != Vec3::ZERO)),
                    _ => None,
                }));
            }
        }
        r.apply(&part).unwrap();
    }
    assert_eq!(
        published,
        vec![
            (1_500_000, false),
            (1_550_000, true),
            (1_750_000, true),
            (1_950_000, true),
            (2_050_000, false)
        ]
    );
    let position = b.runner.controller.body(w1()).unwrap().pose.position;
    let facing = sim::controller::facing_toward(
        position,
        Vec3::new(position.x, position.y, position.z + 1_000_000),
    )
    .unwrap();
    b.runner.controller.face(w1(), facing).unwrap();
    let mut changed = false;
    for at in (2_150_000..=2_650_000).step_by(50_000) {
        b.step(at);
        let samples = b.motion(r.tree());
        for sample in samples {
            assert_eq!(
                sample.handoff.at, at,
                "a turn has no synthetic start endpoint"
            );
            assert_eq!(sample.handoff.pose.position, position);
            assert_eq!(sample.handoff.linear, Vec3::ZERO);
            changed = true;
        }
    }
    assert!(changed, "standing turn is still published");
}

#[test]
fn motion_start_does_not_change_slot_or_surface_handoffs() {
    let (mut b, r) = motion_pulses(vec![(1_500_000, 2_000_000)]);
    let standing = *b.runner.controller.body(w1()).unwrap();
    b.step(1_550_000); // An unpublished start must not cross the slot handoff.
    let at = b.runner.now;
    b.runner.end(w1(), name("done"));
    let shape = replica::host::Skill::shape(&MotionPulses(Vec::new()));
    let driver = b.runner.controller.claim(w1(), &shape).unwrap();
    let seated = b
        .runner
        .controller
        .slot_in(
            w1(),
            driver,
            Frame {
                node: circle(),
                slot: Some(1),
            },
            at,
        )
        .unwrap();
    let samples = b.motion(r.tree());
    assert_eq!(
        samples.len(),
        1,
        "no start endpoint across a changed frame/support"
    );
    assert_eq!(samples[0].handoff, seated);
    assert_eq!(samples[0].to, Some(seated.pose));
    let risen = b
        .runner
        .controller
        .stand(w1(), driver, standing, at)
        .unwrap();
    let samples = b.motion(r.tree());
    assert_eq!(
        samples.len(),
        1,
        "no stale start after returning to the surface"
    );
    assert_eq!(samples[0].handoff, risen);
    assert_eq!(samples[0].to, Some(risen.pose));
    assert!(b.motion(r.tree()).is_empty());
}

#[test]
fn motion_start_after_recorded_stop_matches_restored_body_state() {
    let record = |restart| {
        let (mut b, mut r) = motion_pulses(vec![(1_500_000, 1_600_000)]);
        for at in (1_550_000..=1_650_000).step_by(50_000) {
            b.step(at);
            let part = motion_start_part(&mut b, &r);
            r.apply(&part).unwrap();
        }
        b.step(3_000_000);
        assert!(b.motion(r.tree()).is_empty());
        b.runner.end(w1(), name("done"));
        let placed = b.placed();
        assert_ne!(
            placed[&w1()].0.position,
            at1(),
            "a recorded walk already happened"
        );
        if restart {
            let (town, _) = town();
            let mut restored = Bodies::new(town, b.runner.tick).unwrap();
            for body in b.runner.controller.bodies() {
                restored.add_body_at(humanoid(), *body, &placed).unwrap();
            }
            restored.begin(b.runner.now);
            assert_eq!(restored.poses(), b.poses(), "restoration moves nobody");
            b = restored;
        }
        b.runner
            .start(w1(), Box::new(MotionPulses(vec![(3_000_000, 4_000_000)])))
            .unwrap();
        b.step(3_200_000);
        let part = motion_start_part(&mut b, &r);
        let bytes = encode(&part.to_value()).unwrap();
        assert_motion_start(&bytes, placed[&w1()].0, 3_000_000);
        r.apply(&Part::read(&bytes).unwrap()).unwrap();
        (bytes, r.tree().to_state(), b.poses())
    };
    let first = record(false);
    assert_eq!(
        record(false),
        first,
        "same public history and physical state on replay"
    );
    assert_eq!(
        record(true),
        first,
        "same history after recorded resting-state restoration"
    );
}
#[path = "acts/blocked_carry.rs"]
mod blocked_carry;

/// #8531 (Eden's second every-act sweep): an act on a thing not in the world (gone since it was seen (a loaf quartered, then
/// asked to be bitten) is refused `thing-missing` in words: what is missing and the way on, not its short id alone.
#[test]
fn i8531_an_act_on_a_thing_gone_says_so_and_the_way_on() {
    let (run, mut a, _) = serve("i8531");
    let refused = a.act("test:press_here", Some(id(987_654)), BTreeMap::new());
    let words = a.detail().unwrap_or_default();
    println!("#8531 an act on a thing gone: {refused:?}: {words}");
    assert_eq!(refused, Err("thing-missing".to_owned()));
    assert!(
        words.contains(" is not in the world (gone since it was seen, or never was)")
            && words.contains("; next: find one like it"),
        "what is missing and the way on: {words}"
    );
    run.stop();
}
