//! F4's checks (#2769): ten thousand random pours, takes, puts, makes and removes, with resends and kills, on a real
//! tree that commits each tick's entries as one part (A1, A2); a made thing appears where its form names, and a make
//! into a place that is not free is refused (A3). The kind is data, written here; no engine code names it.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use replica::bodies::{Class, Family};
use replica::effects::{Actor, Body, Change, Effect, Header, Part, fixture_bytes, schema_hash};
use replica::encode::{Value, decode, encode};
use replica::host::{Answer, Ask, Seen};
use replica::ids::{FIXTURE_SCOPE_A, Hash, Id, Minter, Purpose, Scope};
use replica::kinds::Kinds;
use replica::kinds::entry::entry_to_kind;
use replica::moves::{Effector, Move};
use replica::pose::{Frame, Quat, Vec3};
use replica::rules::json::{self, parse};
use replica::time::Micros;
use replica::tree::{Rules, Tree};
use replica::world_model::{parse_kinds, parse_world};
use skills::form_runner::{Arg, Args, Limits, bind, bind_effects_args, bind_effects_with};

use super::amounts::View;
use super::{Asked, Forms, Intent, World};
use crate::controller::Controller;
use crate::ground::Piece;
use crate::host::Geometry;
use crate::mover::Surface;
use crate::moves::{Moves, Reach, load};
use crate::timers::DueList;

const FAMILIES: &str = include_str!("../../../replica/fixtures/bodies/families.diag");
const TICK: Micros = 50_000;
/// The capacity of the amount, in its unit.
const MAX: i64 = 1_000;
const AMOUNT: u64 = 1;
/// The vessel's well, a second amount of the same thing (#4103).
const WELL: u64 = 4;
/// A second leaf and its well, as a tea caddy's mint (#4103).
const MINT: u64 = 5;
const MINT_WELL: u64 = 6;

/// The one kind of thing: an amount (whole grams, 0 to 1,000), one slot that holds a thing, and a form for each
/// effect. `KIND` stands for its full name, filled in once K3 has named it.
const ENTRY: &str = r#"{
  "format": "souls-entry/1",
  "kind": "f4:vessel",
  "owner": "thing",
  "state": {
    "amount": { "n": 1, "type": "int", "unit": "g", "default": 0, "min": 0, "max": 1000, "audience": { "rule": "everyone" } },
    "mood": { "n": 2, "type": "enum", "values": ["calm", "sad"], "default": "calm", "audience": { "rule": "everyone" } },
    "words": { "n": 3, "type": "text", "default": "", "audience": { "rule": "everyone" } },
    "well": { "n": 4, "type": "int", "unit": "g", "default": 0, "min": 0, "max": 100, "audience": { "rule": "everyone" } },
    "mint": { "n": 5, "type": "int", "unit": "g", "default": 8, "min": 0, "max": 100, "audience": { "rule": "everyone" } },
    "mint_well": { "n": 6, "type": "int", "unit": "g", "default": 0, "min": 0, "max": 100, "audience": { "rule": "everyone" } },
    "drops": { "n": 7, "type": "int", "unit": "count", "default": 0, "min": 0, "max": 100, "audience": { "rule": "everyone" } },
    "lit": { "n": 8, "type": "bool", "default": false, "audience": { "rule": "everyone" } }
  },
  "links": { "user": { "n": 1, "from": "body", "most": 1, "audience": { "rule": "everyone" } } },
  "points": { "grip": { "role": "grip", "at_mm": [0, 100, 0] } },
  "slots": { "rest": { "admits": "thing" } },
  "forms": {
    "pour": { "who": "anyone", "steps": [{ "step": "move", "move": "press", "at": "grip" }],
      "effects": [{ "change": "transfer", "field": "amount", "from": "this", "into": { "arg": "other" }, "amount": 250, "event": "poured" }] },
    "pour_some": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "transfer", "field": "amount", "from": "this", "into": { "arg": "other" }, "amount": 70, "event": "poured" }] },
    "fill": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "transfer", "field": "amount", "from": { "arg": "other" }, "into": "this", "amount": "room", "event": "filled" }] },
    "take": { "who": "anyone", "steps": [{ "step": "take", "move": "press", "at": "grip" }] },
    "put": { "who": "anyone", "steps": [{ "step": "put", "move": "press", "at": "grip", "what": { "arg": "other" }, "slot": "rest" }] },
    "make_held": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "create", "kind": "KIND", "into": "actor_hand", "event": "made" }] },
    "make_set": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "create", "kind": "KIND", "into": "rest", "event": "made" }] },
    "remove": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "remove", "what": { "arg": "other" }, "event": "used_up" }] },
    "put_held_away": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "remove", "what": { "held": "f4:vessel" }, "event": "put_away" }] },
    "begin": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "link", "link": "user", "from": "actor", "event": "begun" },
        { "change": "set", "field": "mood", "to": "sad", "event": "saddened" },
        { "change": "timer", "form": "calm_down", "after_us": 1000000, "event": "will_calm" }] },
    "end": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "unlink", "link": "user", "from": "actor", "event": "ended" },
        { "change": "set", "field": "mood", "to": "calm", "event": "calmed" }] },
    "remind": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "timer", "form": "calm_down", "after_us": 60000000, "keep_pending": true, "event": "reminded" }] },
    "remind_now": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "timer", "form": "calm_down", "after_us": 60000000, "event": "reminded" }] },
    "free_all": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "unlink", "link": "user", "from": "all", "event": "freed" }] },
    "calm_down": { "who": "world", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "set", "field": "mood", "to": "calm", "event": "calmed" }] },
    "write": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }], "takes": { "words": { "type": "text" } },
      "effects": [{ "change": "set", "field": "words", "to": { "arg": "words" }, "event": "written" }] },
    "wipe": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "set", "field": "words", "to": null, "event": "wiped" }] },
    "hold_long": { "who": "anyone", "steps": [{ "step": "wait", "us": 5000000 }],
      "effects": [{ "change": "link", "link": "user", "from": "actor", "event": "begun" }] },
    "lift_other": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "reparent", "what": { "arg": "other" }, "into": "actor_hand", "event": "lifted" }] },
    "stay": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "reparent", "what": "actor", "into": "here", "event": "stayed" }] },
    "sit_in": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "reparent", "what": "actor", "into": "rest", "event": "sat" }] },
    "grieve": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "set", "field": "mood", "to": "angry", "event": "angered" }] },
    "overfill": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "set", "field": "amount", "to": 5000, "event": "overfilled" }] },
    "to_well": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "transfer", "field": "amount", "from": "this", "into": "this", "into_field": "well", "amount": 30, "event": "welled" }] },
    "to_well_by": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }], "takes": { "n": { "type": "count" } },
      "effects": [{ "change": "transfer", "field": "amount", "from": "this", "into": "this", "into_field": "well", "amount": { "arg": "n" }, "event": "welled" }] },
    "from_well": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "transfer", "field": "well", "from": "this", "into": "this", "into_field": "amount", "amount": 500, "event": "drained" }] },
    "to_other_well": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "transfer", "field": "amount", "from": "this", "into": { "arg": "other" }, "into_field": "well", "amount": 30, "event": "welled" }] },
    "make_filled": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }], "takes": { "m": { "type": "value" } },
      "effects": [{ "change": "create", "kind": "KIND", "into": "actor_hand", "set": [{ "field": "amount", "to": 300 }, { "field": "mood", "to": { "arg": "m" } }], "event": "made" }] },
    "make_overfilled": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "create", "kind": "KIND", "into": "actor_hand", "set": [{ "field": "amount", "to": 5000 }], "event": "made" }] },
    "make_unknown": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "create", "kind": "KIND", "into": "actor_hand", "set": [{ "field": "colour", "to": 1 }], "event": "made" }] },
    "make_wrong": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "create", "kind": "KIND", "into": "actor_hand", "set": [{ "field": "mood", "to": "angry" }], "event": "made" }] },
    "blend": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }], "takes": { "green": { "type": "count" }, "mint": { "type": "count" } },
      "effects": [{ "change": "transfer", "field": "amount", "from": "this", "into": "this", "into_field": "well", "amount": { "arg": "green" }, "event": "green_added" },
        { "change": "transfer", "field": "mint", "from": "this", "into": "this", "into_field": "mint_well", "amount": { "arg": "mint" }, "event": "mint_added" }] },
    "recover": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "transfer", "field": "well", "from": "this", "into": "this", "into_field": "amount", "amount": 4, "event": "green_recovered" },
        { "change": "transfer", "field": "mint_well", "from": "this", "into": "this", "into_field": "mint", "amount": 4, "event": "mint_recovered" }] },
    "to_drops": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "transfer", "field": "amount", "from": "this", "into": "this", "into_field": "drops", "amount": 1, "event": "dropped" }] },
    "to_lit": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "transfer", "field": "amount", "from": "this", "into": "this", "into_field": "lit", "amount": 1, "event": "lit" }] },
    "well_and_make": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "transfer", "field": "amount", "from": "this", "into": "this", "into_field": "well", "amount": 30, "event": "welled" },
        { "change": "create", "kind": "KIND", "into": "actor_hand", "set": [{ "field": "amount", "to": 5000 }], "event": "made" }] },
    "pour_by": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }], "takes": { "n": { "type": "count" } },
      "effects": [{ "change": "transfer", "field": "amount", "from": "this", "into": { "arg": "other" }, "amount": { "arg": "n" }, "event": "poured" }] }
  }
}"#;

fn id(n: u64) -> Id {
    Id::new(FIXTURE_SCOPE_A, n).expect("an id")
}

/// The fixtures' two-handed family.
fn family() -> Family {
    let v = decode(&fixture_bytes(FAMILIES).expect("bytes"))
        .expect("decodes")
        .value;
    let Value::Array(fs) = v else {
        panic!("a list")
    };
    fs.iter()
        .map(|f| Family::from_value(f).expect("a family"))
        .find(|f| f.resources.iter().any(|r| r.class == Class::Manipulator))
        .expect("a family with hands")
}

/// The kind loaded by K3 (its forms set aside: K3 reads forms in its own numbered form), with its capacity, and its
/// `namespace:name`.
fn kind() -> (Kinds, String) {
    let mut v = parse(ENTRY).expect("JSON");
    if let json::Value::Obj(o) = &mut v {
        o.retain(|(k, _)| k != "forms");
    }
    let text = entry_to_kind(&v.to_json()).expect("numbered");
    let mut kinds = Kinds::default();
    let names = kinds.load(&[("vessel", text.as_str())]);
    assert!(kinds.refused().is_empty(), "{:?}", kinds.refused());
    let def = kinds.get(names[0].as_str()).expect("loaded");
    assert_eq!(
        def.state[&AMOUNT].max,
        Some(MAX),
        "the capacity is kind data"
    );
    let plain = replica::world_model::plain(names[0].as_str()).to_owned();
    (kinds, plain)
}

fn header(zone: Id, kinds: &[&str]) -> Header {
    let sorted: BTreeSet<&str> = kinds.iter().copied().collect();
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/f4-amounts/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(zone.scope().0.to_vec())),
        (4, zone.to_value()),
        (5, Value::Uint(0)),
        (
            6,
            Value::Array(
                sorted
                    .into_iter()
                    .map(|k| Value::Text(replica::encode::Name::new(k).expect("a name")))
                    .collect(),
            ),
        ),
        (7, Value::Array(Vec::new())),
    ]));
    Header::read(&encode(&v).expect("bytes")).expect("a header")
}

/// Every distance is in reach; every node stands at the origin. With `beyond` set (#7235), the body's hand reach is
/// measured: that thing is out of it, every other within it.
#[derive(Default)]
struct Near {
    beyond: Option<Id>,
}

impl Geometry for Near {
    fn reach_gap(&self, _: Id, node: Id) -> Option<(i64, i64)> {
        self.beyond
            .map(|far| (if far == node { 1_500_001 } else { 1_500_000 }, 1_500_000))
    }
    fn ask(&self, _: Id, q: &Ask) -> Option<Answer> {
        match q {
            Ask::Toward { to, .. } => Some(Answer::Point(*to)),
            Ask::Near { .. } => Some(Answer::Near(Vec::new())),
            Ask::Distance { .. } => None,
        }
    }
    fn read(&self, node: Id) -> Option<Seen> {
        Some(Seen {
            id: node,
            kind: replica::encode::Name::new("f4:node").expect("a name"),
            parent: None,
            position: Vec3::ZERO,
            fields: BTreeMap::new(),
        })
    }
}

impl Reach for Near {
    fn distance(
        &self,
        _: Id,
        _: &Effector,
        _: Option<&replica::encode::Name>,
        _: Id,
        _: &replica::encode::Name,
    ) -> Option<i64> {
        Some(0)
    }
}

/// The process: what a kill loses. The tree and the log are what it keeps.
struct Process {
    c: Controller,
    due: DueList,
    moves: Moves,
    forms: Forms,
}

struct Bench {
    tree: Tree,
    rules: Rules,
    header: Header,
    next: u64,
    log: Vec<Effect>,
    kinds: Kinds,
    /// The kind's full name in the tree, and its entry with that name filled in.
    full: String,
    entry: json::Value,
    library: Vec<Move>,
    mint: Minter,
    p: Process,
    bodies: Vec<Id>,
    ground: BTreeMap<Id, Surface>,
    /// The world's geometry: what is within the body's reach.
    near: Near,
    now: Micros,
    /// Each committed part's length, in order (C24's replay).
    parts: Vec<usize>,
}

fn surface() -> Surface {
    let corners = vec![
        [-5_000_000, 0, -5_000_000],
        [5_000_000, 0, -5_000_000],
        [5_000_000, 0, 5_000_000],
        [-5_000_000, 0, 5_000_000],
    ];
    Surface::new(
        id(1),
        vec![Piece {
            outline: vec![corners.clone()],
            vertices: corners,
            triangles: vec![[0, 2, 1], [0, 3, 2]],
            ground: crate::gaits::Ground::Dry,
        }],
    )
}

impl Bench {
    /// `bodies` two-handed bodies and `things` things on the ground, the things holding `amounts` in turn.
    fn new(bodies: u64, things: u64, amounts: &[i64]) -> Bench {
        let (kinds, full) = kind();
        let kinds_diag = format!(
            "{{1: \"f4:ground\", 2: \"place\", 11: [\"body\", \"thing\"]}}\n\
             {{1: \"f4:walker\", 2: \"family\", 6: {{1: [\"thing\"], 2: [\"thing\"]}}}}\n\
             {{1: \"{full}\", 2: \"thing\", 6: {{1: [\"thing\"]}}, 18: {{1: \"one_hand\"}}}}"
        );
        let mut nodes = vec!["{1: 1, 2: \"f4:ground\"}".to_owned()];
        for b in 0..bodies {
            nodes.push(format!("{{1: {}, 2: \"f4:walker\", 3: 1}}", 2 + b));
        }
        for t in 0..things {
            nodes.push(format!("{{1: {}, 2: \"{full}\", 3: 1}}", 100 + t));
        }
        let world = format!("{{1: [], 2: {{}}, 3: [{}], 4: []}}", nodes.join(", "));
        let (tree, rules) = Tree::load(
            &parse_world(&parse_kinds(&kinds_diag).expect("kinds"), &world).expect("a world"),
        )
        .expect("loads");
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../replica/fixtures/moves");
        let next = tree.to_state().next;
        let pinned: Vec<&str> = rules.kinds.keys().map(String::as_str).collect();
        let header = header(id(1), &pinned);
        let full = rules
            .kinds
            .keys()
            .find(|k| replica::world_model::plain(k) == full)
            .expect("the kind in the tree")
            .clone();
        let entry = parse(&ENTRY.replace("KIND", &full)).expect("JSON");
        let mut b = Bench {
            tree,
            rules,
            header,
            next,
            log: Vec::new(),
            kinds,
            full,
            entry,
            library: load(&dir).expect("the fixture moves"),
            mint: Minter::new(Scope([0xf4; 16])),
            p: Process {
                c: Controller::new(),
                due: DueList::new(),
                moves: Moves::new(),
                forms: Forms::new(),
            },
            bodies: (0..bodies).map(|b| id(2 + b)).collect(),
            ground: BTreeMap::from([(id(1), surface())]),
            near: Near::default(),
            now: 0,
            parts: Vec::new(),
        };
        b.restart(Forms::new());
        // The starting amounts, written by the world.
        let sets: Vec<Effect> = (0..things)
            .map(|t| {
                let n = id(100 + t);
                let a = amounts[t as usize % amounts.len()];
                world_set(n, a)
            })
            .collect();
        b.commit(sets);
        b
    }

    /// A new process over the same tree: the bodies stand again, nothing runs.
    fn restart(&mut self, mut forms: Forms) {
        let ground = &self.ground[&id(1)];
        let frame = Frame {
            node: id(1),
            slot: None,
        };
        let mut c = Controller::new();
        for (i, body) in self.bodies.iter().enumerate() {
            let x = i64::try_from(i).expect("few") * 500_000;
            let placed = ground
                .place(*body, frame, Vec3::new(x, 0, 0), Quat::IDENTITY)
                .expect("placed");
            c.add(family(), placed).expect("added");
        }
        forms.kinds(&self.kinds);
        forms.zone(self.header.clone());
        self.p = Process {
            c,
            due: DueList::new(),
            moves: Moves::new(),
            forms,
        };
    }

    fn world(&mut self) -> (World<'_, Near, Near>, &mut Forms) {
        (
            World {
                tree: &self.tree,
                geometry: &self.near,
                reach: &self.near,
                controller: &mut self.p.c,
                due: &mut self.p.due,
                mint: &mut self.mint,
                moves: &mut self.p.moves,
                library: &self.library,
                places: None,
                seed: 1,
            },
            &mut self.p.forms,
        )
    }

    /// Commits `entries` as one part (the tree's checks, the amounts' balance), numbered from the zone's next.
    fn commit(&mut self, mut entries: Vec<Effect>) {
        if entries.is_empty() {
            return;
        }
        for (e, s) in entries.iter_mut().zip(self.next..) {
            e.envelope.sequence = s;
        }
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(self.header.hash().to_bytes())),
            (
                2,
                Value::Array(entries.iter().map(Effect::to_value).collect()),
            ),
        ])))
        .expect("bytes");
        let part = Part::read(&bytes).expect("a part");
        self.tree
            .commit(&self.header, &part, &self.rules)
            .unwrap_or_else(|r| {
                panic!(
                    "the part commits: {r:?}\n{}",
                    entries
                        .iter()
                        .map(|e| format!(
                            "{} {:?} {:?}",
                            replica::world_model::show(e.envelope.node),
                            e.body,
                            e.events.as_ref().map(|v| v
                                .iter()
                                .map(|x| x.name.as_str().to_owned())
                                .collect::<Vec<_>>())
                        ))
                        .collect::<Vec<_>>()
                        .join("\n")
                )
            });
        self.next += entries.len() as u64;
        self.parts.push(entries.len());
        self.log.extend(entries);
    }

    /// The tick's entries reach the log as one part, and each is handed back; a thing removed ends what reserved it.
    /// Returns the entries and what the part's removes take: each removed node and what is under it at that entry
    /// (T2), with the amount each holds there, worked out before the part commits.
    fn flush(&mut self) -> (Vec<Effect>, BTreeMap<Id, i64>) {
        let out = std::mem::take(&mut self.p.forms.out);
        let mut things: BTreeSet<Id> = self.subtree(id(1)).into_iter().collect();
        things.extend(
            out.iter()
                .flat_map(Effect::changes)
                .filter_map(|c| match c.change {
                    Change::Create { node, .. } => Some(node),
                    _ => None,
                }),
        );
        let mut removed = BTreeMap::new();
        for (i, e) in out.iter().enumerate() {
            for c in e.changes() {
                if let Change::Remove { node } = c.change {
                    let view = View {
                        tree: &self.tree,
                        out: &out[..i],
                    };
                    for t in things.iter().filter(|t| view.within(**t, node)) {
                        removed.insert(*t, view.amount(*t, AMOUNT).unwrap_or(0));
                    }
                }
            }
        }
        self.commit(out.clone());
        for e in &self.log[self.log.len() - out.len()..] {
            self.p.forms.logged(e);
        }
        let now = self.now;
        for n in removed.keys() {
            let (mut w, forms) = self.world();
            forms.gone(&mut w, *n, now);
        }
        (out, removed)
    }

    /// `node` and every node under it.
    fn subtree(&self, node: Id) -> Vec<Id> {
        let mut all = vec![node];
        let mut i = 0;
        while i < all.len() {
            if let Some(h) = self.tree.handle(all[i]) {
                for c in self.tree.children(h).unwrap_or(&[]) {
                    if let Some(n) = self.tree.node(*c) {
                        all.push(n.id());
                    }
                }
            }
            i += 1;
        }
        all
    }

    /// One tick: the walks, the controller's step, then every timer due before the next tick.
    fn tick(&mut self) {
        let now = self.now;
        let at = now + TICK;
        {
            let (mut w, forms) = self.world();
            forms.tick(&mut w, now);
        }
        let stepped = self.p.c.step(&self.ground, TICK, at);
        assert!(stepped.refused.is_empty(), "{:?}", stepped.refused);
        while let Some(t) = self.p.due.fire(at) {
            let (mut w, forms) = self.world();
            assert!(
                forms.fire(&mut w, &t),
                "every timer is a form's or a move's"
            );
        }
        self.now = at;
    }

    fn ask(
        &mut self,
        entry: &json::Value,
        body: Id,
        node: Id,
        form: &str,
        other: Option<Id>,
        intent: Intent,
    ) -> Result<Asked, replica::effects::Refusal> {
        let args = other
            .map(|o| BTreeMap::from([("other".to_owned(), o)]))
            .unwrap_or_default();
        let steps = bind(entry, form)?;
        let effects = bind_effects_with(entry, form, &args)?;
        let now = self.now;
        let (mut w, forms) = self.world();
        forms.start(
            &mut w,
            body,
            node,
            intent,
            steps,
            effects,
            Limits::default(),
            now,
        )
    }

    /// Every thing of the kind and its amount (its kind's default when it has none written).
    fn things(&self) -> BTreeMap<Id, i64> {
        let mut all = BTreeMap::new();
        let mut stack = vec![self.tree.root()];
        while let Some(h) = stack.pop() {
            let Some(n) = self.tree.node(h) else { continue };
            if n.kind().as_str() == self.full {
                let a = match n.fields().get(&AMOUNT) {
                    Some(Value::Uint(u)) => i64::try_from(*u).expect("small"),
                    Some(Value::Nint(m)) => -1 - i64::try_from(*m).expect("small"),
                    _ => 0,
                };
                all.insert(n.id(), a);
            }
            stack.extend(self.tree.children(h).unwrap_or(&[]).iter().copied());
        }
        all
    }
}

fn world_set(node: Id, amount: i64) -> Effect {
    Effect {
        envelope: replica::effects::Envelope {
            sequence: 0,
            at: 0,
            cause: replica::effects::Cause::World,
            actor: Actor::World,
            audience: replica::world_model::Audience::Everyone,
            node,
        },
        body: Body::Changes(vec![replica::effects::ChangeRec {
            change: Change::Set {
                node,
                field: AMOUNT,
                to: Value::Uint(u64::try_from(amount).expect("whole")),
                by: None,
            },
            rest: replica::effects::Rest::new(),
        }]),
        events: None,
        rest: replica::effects::Rest::new(),
    }
}

fn splitmix(x: &mut u64) -> u64 {
    *x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    let mut z = *x;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn intent(body: Id, n: u64) -> Intent {
    let mut digest = [0; 32];
    digest[..8].copy_from_slice(&n.to_le_bytes());
    Intent {
        id: Id::new(Scope([0xf5; 16]), n + 1).expect("an id"),
        expiry: Micros::MAX / 2,
        actor: Actor::Soul(body),
        digest,
    }
}

/// The key `(intent, effect number)` of an entry that carries one.
fn key(e: &Effect) -> Option<(Id, u64)> {
    let replica::effects::Cause::Intent(i) = e.envelope.cause else {
        return None;
    };
    let ev = e
        .events
        .as_ref()?
        .iter()
        .find(|v| v.name.as_str() == "souls:effect")?;
    match ev.fields.get(&1) {
        Some(Value::Uint(n)) => Some((i, *n)),
        _ => None,
    }
}

const FORMS: [&str; 11] = [
    "pour",
    "pour_some",
    "fill",
    "pour",
    "pour_some",
    "fill",
    "take",
    "put",
    "make_held",
    "make_set",
    "remove",
];

#[test]
fn a1_a2_ten_thousand_random_pours_takes_puts_makes_and_removes_keep_every_total() {
    const OPS: u64 = 10_000;
    let mut b = Bench::new(8, 32, &[0, 1_000, 400, 250, 999, 30]);
    let entry = b.entry.clone();
    let mut rng = 0xf4u64;
    let (mut asked, mut resends, mut kills, mut lost) = (0u64, 0u64, 0u64, 0u64);
    let mut asks: Vec<(Id, Id, &str, Option<Id>, Intent)> = Vec::new();
    let mut by_form: BTreeMap<&str, (u64, u64)> = BTreeMap::new();
    let mut refused: BTreeMap<String, u64> = BTreeMap::new();
    let (mut made, mut removed, mut empty, mut full, mut positions) =
        (0u64, 0u64, 0u64, 0u64, 0u64);
    let start = b.things();
    let (mut total, mut count) = (start.values().sum::<i64>(), start.len() as i64);
    println!("start: {count} things holding {total} g");
    while asked < OPS || !b.p.forms.is_empty() {
        // Each idle body asks for one random form at a random thing, with a random other thing.
        let things: Vec<Id> = b.things().into_keys().collect();
        for &body in &b.bodies.clone() {
            if asked >= OPS || b.p.forms.at(body).is_some() || things.is_empty() {
                continue;
            }
            let pick = |r: u64| things[(r % things.len() as u64) as usize];
            let form = FORMS[(splitmix(&mut rng) % FORMS.len() as u64) as usize];
            let node = pick(splitmix(&mut rng));
            // Half the puts and removes name something the body holds or the thing contains.
            let near: Vec<Id> = [body, node]
                .iter()
                .flat_map(|p| b.subtree(*p).into_iter().skip(1))
                .filter(|t| things.contains(t))
                .collect();
            let other = match (form, near.is_empty(), splitmix(&mut rng) % 2) {
                ("put" | "remove", false, 0) => {
                    near[(splitmix(&mut rng) % near.len() as u64) as usize]
                }
                _ => pick(splitmix(&mut rng)),
            };
            let it = intent(body, asked);
            asked += 1;
            by_form.entry(form).or_default().0 += 1;
            match b.ask(&entry, body, node, form, Some(other), it) {
                Ok(Asked::Started(_)) => asks.push((body, node, form, Some(other), it)),
                Ok(a) => panic!("a new intent: {a:?}"),
                Err(r) => *refused.entry(r.name.to_owned()).or_default() += 1,
            }
        }
        b.tick();
        // A resend of an earlier intent, now and then: never a second effect.
        let r = splitmix(&mut rng) % 100;
        if r < 3 && !asks.is_empty() {
            let (body, node, form, other, it) =
                asks[(splitmix(&mut rng) % asks.len() as u64) as usize];
            // The accept path (I4) refuses a thing that is gone before a run starts; the agent sees it gone too.
            if b.tree.handle(node).is_some() && other.is_none_or(|o| b.tree.handle(o).is_some()) {
                resends += 1;
                let _ = b.ask(&entry, body, node, form, other, it);
            }
        }
        // A kill, now and then: before the tick's entries reach the log (they are lost), or after (below).
        let kill = |b: &mut Bench| {
            let forms = Forms::recover(&b.log, b.now);
            b.restart(forms);
        };
        if r == 99 {
            kills += 1;
            lost += b.p.forms.out.len() as u64;
            b.p.forms.out.clear();
            kill(&mut b);
        }
        let (out, gone) = b.flush();
        if r == 98 {
            kills += 1;
            kill(&mut b);
        }
        // A1: the totals change only by what the part makes (with what each is made holding) and removes (with what
        // each holds as it goes); A2: no amount out of bounds.
        let new: Vec<i64> = out
            .iter()
            .flat_map(Effect::changes)
            .filter_map(|c| match &c.change {
                Change::Create { fields, .. } => Some(match fields.get(&AMOUNT) {
                    Some(Value::Uint(u)) => i64::try_from(*u).expect("small"),
                    _ => 0,
                }),
                _ => None,
            })
            .collect();
        let after = b.things();
        total = total - gone.values().sum::<i64>() + new.iter().sum::<i64>();
        count = count - gone.len() as i64 + new.len() as i64;
        made += new.len() as u64;
        removed += gone.len() as u64;
        assert_eq!(
            after.values().sum::<i64>(),
            total,
            "at {} µs: the total moved",
            b.now
        );
        assert_eq!(
            after.len() as i64,
            count,
            "at {} µs: a thing came or went unlisted",
            b.now
        );
        for (t, a) in &after {
            assert!(
                (0..=MAX).contains(a),
                "at {} µs: {} holds {a}",
                b.now,
                replica::world_model::show(*t)
            );
        }
        empty += after.values().filter(|a| **a == 0).count() as u64;
        full += after.values().filter(|a| **a == MAX).count() as u64;
        positions += 1;
        for e in b.p.forms.ended.drain(..) {
            if e.how.as_str() != "done" {
                *refused.entry(e.how.as_str().to_owned()).or_default() += 1;
            } else {
                if let Some(f) = asks.iter().rev().find(|a| a.0 == e.body).map(|a| a.2) {
                    by_form.entry(f).or_default().1 += 1;
                }
            }
        }
        assert!(b.now < 3_600_000_000, "the run ends");
    }
    // Each effect is in the log once.
    let mut keys = BTreeSet::new();
    for e in &b.log {
        if let Some(k) = key(e) {
            assert!(keys.insert(k), "an effect written twice: {k:?}");
        }
    }
    let end = b.things();
    println!(
        "{asked} asked ({resends} resends, {kills} kills, {lost} entries lost before the log) over {} s of world time; \
         {} effects in the log, each once",
        b.now / 1_000_000,
        keys.len()
    );
    println!("by form (asked, ran to done): {by_form:?}");
    println!("ended other than done, or refused at the start: {refused:?}");
    println!(
        "{positions} positions of the log checked: no amount below 0 or over {MAX}; {empty} times a thing stood \
         empty and {full} times full"
    );
    println!(
        "end: {} things holding {} g = {} g at the start less what {removed} removes took, and {made} made",
        end.len(),
        end.values().sum::<i64>(),
        start.values().sum::<i64>()
    );
    assert!(
        kills > 0 && lost > 0 && resends > 0 && made > 0 && removed > 0 && empty > 0 && full > 0
    );
    for f in FORMS {
        assert!(
            by_form.get(f).is_some_and(|x| x.1 > 0),
            "{f} ran to done at least once"
        );
    }
}

#[test]
fn a3_a_made_thing_appears_where_its_form_names_and_a_place_not_free_is_refused() {
    let mut b = Bench::new(1, 1, &[0]);
    let (full, entry) = (b.full.clone(), b.entry.clone());
    let (body, thing) = (id(2), id(100));
    let mut n = 0;
    let mut run = |b: &mut Bench, form: &str| {
        n += 1;
        assert!(matches!(
            b.ask(&entry, body, thing, form, None, intent(body, n)),
            Ok(Asked::Started(_))
        ));
        let mut made = Vec::new();
        while !b.p.forms.is_empty() {
            b.tick();
            made.extend(b.flush().0.iter().flat_map(Effect::changes).filter_map(
                |c| match &c.change {
                    Change::Create {
                        node, kind, pose, ..
                    } => Some((*node, kind.clone(), pose.frame)),
                    _ => None,
                },
            ));
        }
        let e = b.p.forms.ended.pop().expect("ended");
        (e.how.as_str().to_owned(), made)
    };
    let at = |b: &Bench, t: Id| {
        let n = b
            .tree
            .node(b.tree.handle(t).expect("in the tree"))
            .expect("a node");
        (n.parent(), n.slot())
    };
    // Into the hand: the first free hand's slot of the body; then the second hand; then no hand is free.
    for slot in [1, 2] {
        let (how, made) = run(&mut b, "make_held");
        let [(node, ref kind, frame)] = made[..] else {
            panic!("{made:?}")
        };
        println!(
            "make into the hand: {how}; {} made in slot {slot} of the body",
            kind.as_str()
        );
        assert_eq!((how.as_str(), kind.as_str()), ("done", full.as_str()));
        assert_eq!(
            frame,
            Frame {
                node: body,
                slot: Some(slot)
            }
        );
        assert_eq!(at(&b, node), (Some(body), Some(slot)));
    }
    let (how, made) = run(&mut b, "make_held");
    println!("make into a full pair of hands: {how}");
    assert_eq!((how.as_str(), made.len()), ("hands-full", 0));
    // Into the thing's slot: there, then refused while it is taken.
    let (how, made) = run(&mut b, "make_set");
    let [(node, _, frame)] = made[..] else {
        panic!("{made:?}")
    };
    println!("make into the slot: {how}");
    assert_eq!(
        frame,
        Frame {
            node: thing,
            slot: Some(1)
        }
    );
    assert_eq!(at(&b, node), (Some(thing), Some(1)));
    let (how, made) = run(&mut b, "make_set");
    println!("make into the taken slot: {how}");
    assert_eq!((how.as_str(), made.len()), ("slot-occupied", 0));
}

/// E6: a form's `create` that names its kind by the plain name, as content writes it, commits under the name the
/// zone's header pins (`<kind>@<hash>`); the tree takes it (it refuses a plain name, `name-not-pinned`).
#[test]
fn e6_a_create_by_the_plain_name_commits_under_the_pinned_name() {
    let mut b = Bench::new(1, 1, &[0]);
    let full = b.full.clone();
    let plain = replica::world_model::plain(&full).to_owned();
    assert_ne!(plain, full, "the header pins the kind by hash");
    let entry = parse(&ENTRY.replace("KIND", &plain)).expect("JSON");
    let (body, thing) = (id(2), id(100));
    assert!(matches!(
        b.ask(&entry, body, thing, "make_held", None, intent(body, 1)),
        Ok(Asked::Started(_))
    ));
    let mut made = Vec::new();
    while !b.p.forms.is_empty() {
        b.tick();
        made.extend(
            b.flush()
                .0
                .iter()
                .flat_map(Effect::changes)
                .filter_map(|c| match &c.change {
                    Change::Create { node, kind, .. } => Some((*node, kind.clone())),
                    _ => None,
                }),
        );
    }
    let e = b.p.forms.ended.pop().expect("ended");
    let [(node, ref kind)] = made[..] else {
        panic!("{made:?}")
    };
    println!(
        "create of {plain}: {}; made as {}",
        e.how.as_str(),
        kind.as_str()
    );
    assert_eq!((e.how.as_str(), kind.as_str()), ("done", full.as_str()));
    let n = b
        .tree
        .node(b.tree.handle(node).expect("committed to the tree"))
        .expect("a node");
    assert_eq!((n.kind().as_str(), n.parent()), (full.as_str(), Some(body)));
}

/// 0.135 E14: a form's `put` and `reparent` into a slot of another thing (a collage's `mount` onto a patch of a board,
/// the slot argument `{node, slot}` bound as [`Arg::Slot`]) moves the held thing into that thing's slot through the
/// same commit path as a put into the form's own slot. A Soul that leaves mid-step keeps the thing in its hand and
/// the slot stays free; a slot already holding a thing is refused by name (`slot-occupied`).
#[test]
fn e14_a_put_into_a_slot_of_another_thing_lands_there_and_a_leave_keeps_it_in_hand() {
    let mut b = Bench::new(1, 3, &[0]);
    let mount = r#""mount": { "who": "anyone", "takes": { "patch": { "type": "slot" } },
      "steps": [{ "step": "put", "slot": { "arg": "patch" } }, { "step": "wait", "us": 4000000 }],
      "effects": [{ "change": "reparent", "what": "this", "into": { "arg": "patch" }, "event": "mounted" }] },
    "take": {"#;
    let entry = parse(
        &ENTRY
            .replace("KIND", &b.full.clone())
            .replace(r#""take": {"#, mount),
    )
    .expect("JSON");
    let (body, paper, other, board) = (id(2), id(100), id(101), id(102));
    let patch = [("patch", Arg::Slot(board, 1))];
    let at = |b: &Bench, t: Id| {
        let n = b
            .tree
            .node(b.tree.handle(t).expect("in the tree"))
            .expect("a node");
        (n.parent(), n.slot())
    };
    let finish = |b: &mut Bench| {
        while !b.p.forms.is_empty() {
            b.tick();
            b.flush();
        }
        b.p.forms
            .ended
            .pop()
            .expect("ended")
            .how
            .as_str()
            .to_owned()
    };
    let take = |b: &mut Bench, t: Id, n: u64| {
        assert!(matches!(
            b.ask(&entry, body, t, "take", None, intent(body, n)),
            Ok(Asked::Started(_))
        ));
        assert_eq!(finish(b), "done", "taken");
    };
    take(&mut b, paper, 1);
    // Leave mid-step (in the mount's wait): the paper stays in the hand, the patch free.
    start(&mut b, &entry, body, paper, "mount", board, &patch, 2).expect("binds");
    for _ in 0..4 {
        b.tick();
        b.flush();
    }
    let now = b.now;
    {
        let (mut w, forms) = b.world();
        forms.leave(&mut w, body, None, now).expect("left");
    }
    let how = finish(&mut b);
    println!(
        "E14 mount, left mid-step: {how}; paper at {:?}",
        at(&b, paper)
    );
    assert_eq!(how, "left");
    assert_eq!(at(&b, paper).0, Some(body), "still in the hand");
    // Done: the paper is in the board's patch, not a slot of the paper's own.
    start(&mut b, &entry, body, paper, "mount", board, &patch, 3).expect("binds");
    let how = finish(&mut b);
    println!("E14 mount: {how}; paper at {:?}", at(&b, paper));
    assert_eq!(
        (how.as_str(), at(&b, paper)),
        ("done", (Some(board), Some(1)))
    );
    // The patch taken: another piece is refused by name and stays in the hand.
    take(&mut b, other, 4);
    start(&mut b, &entry, body, other, "mount", board, &patch, 5).expect("binds");
    let how = finish(&mut b);
    println!(
        "E14 mount onto the taken patch: {how}; the other piece at {:?}",
        at(&b, other)
    );
    assert_eq!(how, "slot-occupied");
    assert_eq!(at(&b, other).0, Some(body));
}

/// Starts `form` of `entry` by `body` at `node` with thing argument `other` and value arguments `vals` (C24).
#[allow(clippy::too_many_arguments)]
fn start(
    b: &mut Bench,
    entry: &json::Value,
    body: Id,
    node: Id,
    form: &str,
    other: Id,
    vals: &[(&str, Arg)],
    n: u64,
) -> Result<(), String> {
    let mut args: Args = vals
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    args.insert("other".to_owned(), Arg::Node(other));
    let effects = bind_effects_args(entry, form, &args).map_err(|r| r.name.to_owned())?;
    let steps = bind(entry, form).map_err(|r| r.name.to_owned())?;
    let now = b.now;
    let (mut w, forms) = b.world();
    let started = forms
        .start(
            &mut w,
            body,
            node,
            intent(body, n),
            steps,
            effects,
            Limits::default(),
            now,
        )
        .map_err(|r| r.name.to_owned())?;
    assert!(matches!(started, Asked::Started(_)), "{started:?}");
    Ok(())
}

/// C24 (#3495) A1, A2, A3: link (to its kind's most), unlink (the actor's and every end), a timer that replaces the
/// one pending, a set to an enum value and to text (and cleared), a reparent of a thing into the hand and
/// of the actor `here` (refused `not-in-place` by a body in no place of the thing, #7485), each applied through the forms' commit path onto a real tree whose every part is read back as
/// the log holds it; each refused by name where it cannot be (`link-full`, `not-allowed`, `out-of-range`,
/// `arg-missing`, `body-moves-by-step`, BUILDSAFE's `thing-reserved`); then the log, replayed part by part onto a fresh
/// tree, gives the same tree.
#[test]
fn c24_every_effect_content_uses_applies_and_a_replay_gives_the_same_tree() {
    let mut b = Bench::new(2, 2, &[0]);
    let entry = b.entry.clone();
    let (b0, b1, a, other) = (id(2), id(3), id(100), id(101));
    let ns = b.full.split(':').next().expect("a namespace").to_owned();
    let mut n = 100;
    let mut run = |b: &mut Bench, body: Id, form: &str, vals: &[(&str, Arg)]| {
        n += 1;
        start(b, &entry, body, a, form, other, vals, n)?;
        while !b.p.forms.is_empty() {
            b.tick();
            b.flush();
        }
        let e = b.p.forms.ended.pop().expect("ended");
        Ok::<String, String>(e.how.as_str().to_owned())
    };
    let field = |b: &Bench, f: u64| {
        b.tree
            .node(b.tree.handle(a).expect("a"))
            .expect("a node")
            .fields()
            .get(&f)
            .cloned()
    };
    let users = |b: &Bench| -> Vec<Id> {
        b.tree
            .links_at(a)
            .iter()
            .filter(|e| b.tree.ty(e).as_str() == format!("{ns}:user"))
            .map(|e| e.other)
            .collect()
    };
    let timers = |b: &Bench| -> Vec<(Micros, String)> {
        b.tree
            .timers()
            .values()
            .filter(|t| t.node == a)
            .map(|t| (t.due, t.name.as_str().to_owned()))
            .collect()
    };
    let text =
        |t: &str| Value::Text(replica::encode::Name::new(&format!("{ns}:{t}")).expect("a name"));

    // Bound with what the field allows, or refused by name.
    assert_eq!(run(&mut b, b0, "grieve", &[]), Err("not-allowed".into()));
    assert_eq!(run(&mut b, b0, "overfill", &[]), Err("out-of-range".into()));
    assert_eq!(
        run(&mut b, b0, "sit_in", &[]),
        Err("body-moves-by-step".into())
    );
    assert_eq!(run(&mut b, b0, "write", &[]), Err("arg-missing".into()));
    assert_eq!(
        run(&mut b, b0, "write", &[("words", Arg::Name("calm".into()))]),
        Err("not-allowed".into())
    );

    // A link, a set to a value and a timer, one effect each.
    let at = b.now;
    assert_eq!(run(&mut b, b0, "begin", &[]), Ok("done".into()));
    println!(
        "begin: users {:?}, mood {:?}, timers {:?}",
        users(&b),
        field(&b, 2),
        timers(&b)
    );
    assert_eq!(users(&b), vec![b0]);
    assert_eq!(field(&b, 2), Some(text("sad")));
    let first = timers(&b);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].1, format!("{ns}:calm_down"));
    assert!(first[0].0 > at + 1_000_000 && first[0].0 <= b.now + 1_000_000);
    // One past the type's most is refused by name.
    assert_eq!(run(&mut b, b1, "begin", &[]), Ok("link-full".into()));
    // The actor's unlink.
    assert_eq!(run(&mut b, b0, "end", &[]), Ok("done".into()));
    assert_eq!((users(&b), field(&b, 2)), (vec![], Some(text("calm"))));
    // A new link, whose timer replaces the one pending.
    assert_eq!(run(&mut b, b1, "begin", &[]), Ok("done".into()));
    let second = timers(&b);
    println!("a second begin: timers {second:?}");
    assert_eq!(second.len(), 1, "the pending timer is replaced");
    assert_ne!(second, first);
    assert_eq!(run(&mut b, b0, "free_all", &[]), Ok("done".into()));
    assert!(users(&b).is_empty());

    // Text: words by their reference, then cleared.
    let words = id(7000);
    assert_eq!(
        run(&mut b, b0, "write", &[("words", Arg::Text(words))]),
        Ok("done".into())
    );
    assert_eq!(
        field(&b, 3),
        Some(Value::Map(BTreeMap::from([(
            replica::audience::REFERENCE,
            words.to_value()
        )])))
    );
    assert_eq!(run(&mut b, b0, "wipe", &[]), Ok("done".into()));
    assert_eq!(field(&b, 3), Some(Value::Map(BTreeMap::new())));
    // The actor `here` by a body in no place of the thing has nothing to leave (#7485).
    assert_eq!(run(&mut b, b0, "stay", &[]), Err("not-in-place".into()));

    // BUILDSAFE: a thing another run holds is refused, not moved from under it; once free it moves into the hand.
    start(&mut b, &entry, b1, other, "hold_long", other, &[], 900).expect("started");
    start(&mut b, &entry, b0, a, "lift_other", other, &[], 901).expect("started");
    let mut lifted = None;
    while lifted.is_none() {
        b.tick();
        b.flush();
        lifted =
            b.p.forms
                .ended
                .iter()
                .find(|e| e.body == b0)
                .map(|e| e.how.as_str().to_owned());
    }
    println!("lift a thing another run holds: {lifted:?}");
    assert_eq!(lifted.as_deref(), Some("thing-reserved"));
    while !b.p.forms.is_empty() {
        b.tick();
        b.flush();
    }
    b.p.forms.ended.clear();
    assert_eq!(run(&mut b, b0, "lift_other", &[]), Ok("done".into()));
    let held = b
        .tree
        .node(b.tree.handle(other).expect("other"))
        .expect("a node");
    assert_eq!(held.parent(), Some(b0));

    // The log replayed part by part onto a fresh tree gives the same tree.
    let mut fresh = Bench::new(2, 2, &[0]);
    let mut from = b.parts[0];
    for &len in &b.parts[1..] {
        fresh.commit(b.log[from..from + len].to_vec());
        from += len;
    }
    println!(
        "replayed {} parts, {} entries",
        b.parts.len() - 1,
        b.log.len() - b.parts[0]
    );
    assert_eq!(fresh.tree.to_state(), b.tree.to_state());
}

/// #6372 A4: a timer effect with `keep_pending` sets one when none is pending, then leaves the pending timer's due time
/// as it is (its effect entry still written, with no timer record); without the key the pending timer is replaced.
#[test]
fn a_kept_timer_leaves_a_pending_one_and_sets_one_when_none_is_pending() {
    let mut b = Bench::new(1, 1, &[0]);
    let a = id(100);
    let timers = |b: &Bench| -> Vec<Micros> {
        b.tree
            .timers()
            .values()
            .filter(|t| t.node == a)
            .map(|t| t.due)
            .collect()
    };
    // The thing's effect entries since entry `from` (each carries the forms' `souls:effect` key event, numbered by
    // effect), and the timer records among them.
    let since = |b: &Bench, from: usize| -> (usize, usize) {
        let mine: Vec<&Effect> = b.log[from..]
            .iter()
            .filter(|e| {
                e.envelope.node == a
                    && e.events
                        .iter()
                        .flatten()
                        .any(|ev| ev.name.as_str() == "souls:effect")
            })
            .collect();
        let records = mine
            .iter()
            .map(|e| match &e.body {
                Body::Timers(t) => t.len(),
                _ => 0,
            })
            .sum();
        (mine.len(), records)
    };

    // None pending: a kept timer sets one.
    let from = b.log.len();
    assert_eq!(run_at(&mut b, "remind", &[], 1), Ok("done".into()));
    let first = timers(&b);
    println!(
        "remind with none pending: due {first:?}, {:?}",
        since(&b, from)
    );
    assert_eq!(first.len(), 1, "one set");
    assert_eq!(since(&b, from), (1, 1));

    // One pending: kept, its due time unchanged, nothing written but the event.
    for _ in 0..20 {
        b.tick();
        b.flush();
    }
    let from = b.log.len();
    assert_eq!(run_at(&mut b, "remind", &[], 2), Ok("done".into()));
    println!("remind again: due {:?}, {:?}", timers(&b), since(&b, from));
    assert_eq!(timers(&b), first, "the pending timer is kept");
    assert_eq!(
        since(&b, from),
        (1, 0),
        "its entry still written, with no timer"
    );

    // Without the key the pending timer is replaced: cleared, and one set later.
    let from = b.log.len();
    assert_eq!(run_at(&mut b, "remind_now", &[], 3), Ok("done".into()));
    let replaced = timers(&b);
    println!("remind_now: due {replaced:?}, {:?}", since(&b, from));
    assert_eq!(replaced.len(), 1);
    assert!(replaced[0] > first[0], "replaced by a later one");
    assert_eq!(since(&b, from), (1, 2), "a clear and a set");
    replayed(&b, &[0]);
}

/// Form `form` of the bench's entry, done by body 2 at thing 100 as intent `n` with value arguments `vals`, run to its
/// end through the tree's commit: how it ended, or the binder's refusal.
fn run_at(b: &mut Bench, form: &str, vals: &[(&str, Arg)], n: u64) -> Result<String, String> {
    let entry = b.entry.clone();
    start(b, &entry, id(2), id(100), form, id(100), vals, n)?;
    while !b.p.forms.is_empty() {
        b.tick();
        b.flush();
    }
    Ok(b.p
        .forms
        .ended
        .pop()
        .expect("ended")
        .how
        .as_str()
        .to_owned())
}

/// Form `form` asked again as intent `n`, as [`run_at`] asked it, then the bench run until nothing runs: the forms'
/// answer.
fn ask_again(b: &mut Bench, form: &str, vals: &[(&str, Arg)], n: u64) -> Option<Asked> {
    let entry = b.entry.clone();
    let mut args: Args = vals
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    args.insert("other".to_owned(), Arg::Node(id(100)));
    let effects = bind_effects_args(&entry, form, &args).expect("binds");
    let steps = bind(&entry, form).expect("binds");
    let now = b.now;
    let (mut w, forms) = b.world();
    let asked = forms.start(
        &mut w,
        id(2),
        id(100),
        intent(id(2), n),
        steps,
        effects,
        Limits::default(),
        now,
    );
    while !b.p.forms.is_empty() {
        b.tick();
        b.flush();
    }
    asked.ok()
}

/// A fresh observer: `b`'s log replayed part by part onto a fresh bench, which must give the same tree.
fn replayed(b: &Bench, amounts: &[i64]) -> Bench {
    let mut fresh = Bench::new(1, 1, amounts);
    let mut from = b.parts[0];
    for &len in &b.parts[1..] {
        fresh.commit(b.log[from..from + len].to_vec());
        from += len;
    }
    assert_eq!(fresh.tree.to_state(), b.tree.to_state());
    fresh
}

/// The sets of the latest part that wrote any: each node, field number, value and `by`.
fn last_sets(b: &Bench) -> Vec<(Id, u64, Value, Option<i64>)> {
    let mut end = b.log.len();
    for &len in b.parts.iter().rev() {
        let sets: Vec<_> = b.log[end - len..end]
            .iter()
            .flat_map(Effect::changes)
            .filter_map(|c| match &c.change {
                Change::Set {
                    node,
                    field,
                    to,
                    by,
                } => Some((*node, *field, to.clone(), *by)),
                _ => None,
            })
            .collect();
        if !sets.is_empty() {
            return sets;
        }
        end -= len;
    }
    Vec::new()
}

/// #4103: a transfer between two fields of one thing (`into_field`, both ends `"this"`) moves the least of what it
/// asks and what the source has above its least, as two plain sets (no `by`) in one part, through the tree's commit;
/// more than the other field's room is refused `no-room`, writing nothing, as the reference refuses it; nothing to move
/// writes both fields as they are. An amount given by a count argument binds as that number. A resend after a restart
/// moves nothing again, and a fresh observer sees the same.
#[test]
fn a_transfer_between_two_fields_of_one_thing_moves_once_in_one_part() {
    let mut b = Bench::new(1, 1, &[400]);
    let n = std::cell::Cell::new(0);
    let run = |b: &mut Bench, form: &str, vals: &[(&str, Arg)]| {
        n.set(n.get() + 1);
        run_at(b, form, vals, n.get())
    };
    let amounts = |b: &Bench| {
        let n = b
            .tree
            .node(b.tree.handle(id(100)).expect("a"))
            .expect("a node");
        let int = |f: u64| match n.fields().get(&f) {
            Some(Value::Uint(u)) => i64::try_from(*u).expect("small"),
            _ => 0,
        };
        (int(AMOUNT), int(WELL))
    };

    assert_eq!(run(&mut b, "to_well", &[]), Ok("done".into()));
    assert_eq!(amounts(&b), (370, 30));
    // The log's shape: two plain sets of the one thing, in one part.
    let (thing, logged) = (id(100), b.log.len());
    assert_eq!(
        last_sets(&b),
        vec![
            (thing, AMOUNT, Value::Uint(370), None),
            (thing, WELL, Value::Uint(30), None)
        ]
    );
    // A count argument's amount beyond the room the well has left (70) is refused, never moved in part.
    assert_eq!(
        run(&mut b, "to_well_by", &[("n", Arg::Int(80))]),
        Ok("no-room".into())
    );
    assert_eq!(amounts(&b), (370, 30));
    assert!(
        b.log[logged..]
            .iter()
            .flat_map(Effect::changes)
            .all(|c| !matches!(c.change, Change::Set { .. })),
        "a refused transfer writes no set"
    );
    assert_eq!(
        run(&mut b, "to_well_by", &[("n", Arg::Int(70))]),
        Ok("done".into())
    );
    assert_eq!(amounts(&b), (300, 100));
    // The well is full: refused by name, nothing written.
    assert_eq!(run(&mut b, "to_well", &[]), Ok("no-room".into()));
    assert_eq!(amounts(&b), (300, 100));
    // Asked for more than the well holds: what it holds moves; then nothing is left to move, which is not refused:
    // both fields are written as they are.
    assert_eq!(run(&mut b, "from_well", &[]), Ok("done".into()));
    assert_eq!(amounts(&b), (400, 0));
    assert_eq!(run(&mut b, "from_well", &[]), Ok("done".into()));
    assert_eq!(amounts(&b), (400, 0));
    assert_eq!(
        last_sets(&b),
        vec![
            (thing, WELL, Value::Uint(0), None),
            (thing, AMOUNT, Value::Uint(400), None)
        ]
    );
    // A field of another thing is not this transfer.
    assert_eq!(
        run(&mut b, "to_other_well", &[]),
        Err("effect-malformed".into())
    );
    println!("own-field transfers: amount and well {:?}", amounts(&b));
    // A resend after a restart is the first receipt: nothing moves again.
    let forms = Forms::recover(&b.log, b.now);
    b.restart(forms);
    let (before, logged) = (amounts(&b), b.log.len());
    assert!(matches!(
        ask_again(&mut b, "to_well", &[], 1),
        Some(Asked::Applied(_))
    ));
    assert_eq!((amounts(&b), b.log.len()), (before, logged));
    assert_eq!(amounts(&replayed(&b, &[400])), (400, 0));
}

/// The reference's tea caddy case (form-rules `cases/effects/food_tea_caddy.json`, `rt1` and `rt3`): a blend of two
/// green and one mint, then of one green and no mint. A count of 0 is admitted: it moves nothing and writes its two
/// fields as they are, so its key is in the log and a resend, before and after a restart, is the first receipt.
#[test]
fn a_blend_of_no_mint_moves_the_green_and_leaves_the_mint() {
    let mut b = Bench::new(1, 1, &[8]);
    let thing = id(100);
    let fields = |b: &Bench| {
        let n = b
            .tree
            .node(b.tree.handle(thing).expect("a"))
            .expect("a node");
        let int = |f: u64, default: i64| match n.fields().get(&f) {
            Some(Value::Uint(u)) => i64::try_from(*u).expect("small"),
            _ => default,
        };
        (
            int(AMOUNT, 0),
            int(WELL, 0),
            int(MINT, 8),
            int(MINT_WELL, 0),
        )
    };
    let blend = |green: i64, mint: i64| [("green", Arg::Int(green)), ("mint", Arg::Int(mint))];
    assert_eq!(run_at(&mut b, "blend", &blend(2, 1), 1), Ok("done".into()));
    assert_eq!(fields(&b), (6, 2, 7, 1));
    assert_eq!(run_at(&mut b, "blend", &blend(1, 0), 2), Ok("done".into()));
    assert_eq!(fields(&b), (5, 3, 7, 1));
    assert_eq!(
        last_sets(&b),
        vec![
            (thing, AMOUNT, Value::Uint(5), None),
            (thing, WELL, Value::Uint(3), None),
            (thing, MINT, Value::Uint(7), None),
            (thing, MINT_WELL, Value::Uint(1), None)
        ]
    );
    let logged = b.log.len();
    assert!(matches!(
        ask_again(&mut b, "blend", &blend(1, 0), 2),
        Some(Asked::Applied(_))
    ));
    let forms = Forms::recover(&b.log, b.now);
    b.restart(forms);
    assert!(matches!(
        ask_again(&mut b, "blend", &blend(1, 0), 2),
        Some(Asked::Applied(_))
    ));
    assert_eq!((fields(&b), b.log.len()), ((5, 3, 7, 1), logged));
    assert_eq!(fields(&replayed(&b, &[8])), (5, 3, 7, 1));
}

/// #4103 review: a blend of four green and no mint leaves the mint well empty; the recover after it moves the green
/// back and nothing of the mint, writing the mint's two fields as they are, never refused (the reference's `measure`
/// takes the least of what is asked and what is there, and only `no_room` refuses), and the caddy blends again. Between
/// two things the same: a pour from an empty source is done, with its two sets by 0.
#[test]
fn a_recover_with_nothing_of_one_leaf_moves_the_other_and_the_caddy_blends_again() {
    let mut b = Bench::new(1, 1, &[8]);
    let thing = id(100);
    let fields = |b: &Bench| {
        let n = b
            .tree
            .node(b.tree.handle(thing).expect("a"))
            .expect("a node");
        let int = |f: u64, default: i64| match n.fields().get(&f) {
            Some(Value::Uint(u)) => i64::try_from(*u).expect("small"),
            _ => default,
        };
        (
            int(AMOUNT, 0),
            int(WELL, 0),
            int(MINT, 8),
            int(MINT_WELL, 0),
        )
    };
    let blend = |green: i64, mint: i64| [("green", Arg::Int(green)), ("mint", Arg::Int(mint))];
    assert_eq!(run_at(&mut b, "blend", &blend(4, 0), 1), Ok("done".into()));
    assert_eq!(fields(&b), (4, 4, 8, 0));
    assert_eq!(run_at(&mut b, "recover", &[], 2), Ok("done".into()));
    assert_eq!(fields(&b), (8, 0, 8, 0));
    assert_eq!(
        last_sets(&b),
        vec![
            (thing, WELL, Value::Uint(0), None),
            (thing, AMOUNT, Value::Uint(8), None),
            (thing, MINT_WELL, Value::Uint(0), None),
            (thing, MINT, Value::Uint(8), None)
        ]
    );
    assert_eq!(run_at(&mut b, "blend", &blend(0, 1), 3), Ok("done".into()));
    assert_eq!(fields(&b), (8, 0, 7, 1));
    assert_eq!(fields(&replayed(&b, &[8])), (8, 0, 7, 1));

    let mut b = Bench::new(1, 2, &[0, 950]);
    let entry = b.entry.clone();
    let (pitcher, mug) = (id(100), id(101));
    start(
        &mut b,
        &entry,
        id(2),
        pitcher,
        "pour_by",
        mug,
        &[("n", Arg::Int(30))],
        1,
    )
    .expect("binds");
    while !b.p.forms.is_empty() {
        b.tick();
        b.flush();
    }
    let how = b.p.forms.ended.pop().expect("ended").how;
    assert_eq!(how.as_str(), "done");
    assert_eq!(
        last_sets(&b),
        vec![
            (pitcher, AMOUNT, Value::Uint(0), Some(0)),
            (mug, AMOUNT, Value::Uint(950), Some(0))
        ]
    );
}

/// A transfer's two fields are whole numbers of one unit, as the reference measures them: a field of another unit is
/// refused `units-differ`, a flag `field-unknown`; neither writes anything.
#[test]
fn a_transfer_into_a_field_of_another_unit_or_type_is_refused() {
    let mut b = Bench::new(1, 1, &[400]);
    let logged = b.log.len();
    assert_eq!(
        run_at(&mut b, "to_drops", &[], 1),
        Ok("units-differ".into())
    );
    assert_eq!(run_at(&mut b, "to_lit", &[], 2), Ok("field-unknown".into()));
    assert_eq!(b.things()[&id(100)], 400);
    assert!(
        b.log[logged..]
            .iter()
            .flat_map(Effect::changes)
            .all(|c| !matches!(c.change, Change::Set { .. })),
        "a refused transfer writes no set"
    );
}

/// All or none: a form whose transfer is worked out and whose `create` then sets a field out of the made kind's
/// bounds writes neither, the debit nor the thing.
#[test]
fn a_debit_and_a_refused_make_in_one_form_write_nothing() {
    let mut b = Bench::new(1, 1, &[400]);
    let logged = b.log.len();
    assert_eq!(
        run_at(&mut b, "well_and_make", &[], 1),
        Ok("out-of-range".into())
    );
    assert_eq!(b.things().len(), 1, "nothing made");
    assert!(
        b.log[logged..]
            .iter()
            .flat_map(Effect::changes)
            .all(|c| !matches!(c.change, Change::Set { .. } | Change::Create { .. })),
        "no debit and no thing written"
    );
    let n = b
        .tree
        .node(b.tree.handle(id(100)).expect("a"))
        .expect("a node");
    assert_eq!(
        (n.fields().get(&AMOUNT), n.fields().get(&WELL)),
        (Some(&Value::Uint(400)), None)
    );
}

/// A transfer between two things by a count argument (`{"arg": "n"}`), as content's pitcher `pour` and ash hearth
/// `clear_ash` ask, which were refused `effect-malformed` before #4103: it moves that number with its signed `by`s; 0
/// moves nothing; more than the target's room is refused `no-room`.
#[test]
fn a_transfer_between_things_by_a_count_argument_moves_that_number() {
    let mut b = Bench::new(1, 2, &[400, 950]);
    let entry = b.entry.clone();
    let (pitcher, mug) = (id(100), id(101));
    let mut n = 0;
    let mut pour = |b: &mut Bench, by: i64| {
        n += 1;
        start(
            b,
            &entry,
            id(2),
            pitcher,
            "pour_by",
            mug,
            &[("n", Arg::Int(by))],
            n,
        )
        .expect("binds");
        while !b.p.forms.is_empty() {
            b.tick();
            b.flush();
        }
        b.p.forms
            .ended
            .pop()
            .expect("ended")
            .how
            .as_str()
            .to_owned()
    };
    let amounts = |b: &Bench| (b.things()[&pitcher], b.things()[&mug]);
    assert_eq!(pour(&mut b, 30), "done");
    assert_eq!(amounts(&b), (370, 980));
    assert_eq!(
        last_sets(&b),
        vec![
            (pitcher, AMOUNT, Value::Uint(370), Some(-30)),
            (mug, AMOUNT, Value::Uint(980), Some(30))
        ]
    );
    assert_eq!(pour(&mut b, 0), "done");
    assert_eq!(amounts(&b), (370, 980));
    assert_eq!(pour(&mut b, 30), "no-room");
    assert_eq!(amounts(&b), (370, 980));
    assert_eq!(pour(&mut b, 20), "done");
    assert_eq!(amounts(&b), (350, 1000));
}

/// #4104: a `create` with `set` makes the thing with those fields, read against the made kind's own (by name, its
/// bounds, its enum's values), or is refused by name and makes nothing; a resend of the intent, before and after a
/// restart, makes no second thing; a fresh observer replaying the log sees the made thing's fields.
#[test]
fn a_made_thing_has_the_fields_its_create_sets_or_is_not_made() {
    let mut b = Bench::new(1, 1, &[400]);
    let body = id(2);
    let ns = b.full.split(':').next().expect("a namespace").to_owned();
    let n = std::cell::Cell::new(0);
    let run = |b: &mut Bench, form: &str, vals: &[(&str, Arg)]| {
        n.set(n.get() + 1);
        run_at(b, form, vals, n.get())
    };
    let held = |b: &Bench| -> Vec<(Id, BTreeMap<u64, Value>)> {
        let h = b.tree.handle(body).expect("the body");
        b.tree
            .children(h)
            .unwrap_or(&[])
            .iter()
            .filter_map(|c| b.tree.node(*c))
            .map(|n| (n.id(), n.fields().clone()))
            .collect()
    };
    let sad = Value::Text(replica::encode::Name::new(&format!("{ns}:sad")).expect("a name"));
    assert_eq!(
        run(&mut b, "make_overfilled", &[]),
        Ok("out-of-range".into())
    );
    assert_eq!(run(&mut b, "make_unknown", &[]), Ok("field-unknown".into()));
    assert_eq!(run(&mut b, "make_wrong", &[]), Ok("not-allowed".into()));
    assert!(held(&b).is_empty(), "a refused make makes nothing");
    let made_at = n.get() + 1;
    assert_eq!(
        run(&mut b, "make_filled", &[("m", Arg::Name("sad".into()))]),
        Ok("done".into())
    );
    let made = held(&b);
    println!("made with fields: {made:?}");
    let [(child, ref fields)] = made[..] else {
        panic!("one thing made: {made:?}")
    };
    assert_eq!(fields.get(&AMOUNT), Some(&Value::Uint(300)));
    assert_eq!(fields.get(&2), Some(&sad));

    // A resend of the intent is its first receipt, before and after a restart: never a second thing.
    let sad_arg = [("m", Arg::Name("sad".into()))];
    let resend = |b: &mut Bench| ask_again(b, "make_filled", &sad_arg, made_at);
    assert!(matches!(resend(&mut b), Some(Asked::Applied(_))));
    let forms = Forms::recover(&b.log, b.now);
    b.restart(forms);
    assert!(matches!(resend(&mut b), Some(Asked::Applied(_))));
    assert_eq!(held(&b).len(), 1, "one thing made");

    // A fresh observer: the made thing's fields are in the replayed tree.
    let fresh = replayed(&b, &[400]);
    let seen = fresh
        .tree
        .node(fresh.tree.handle(child).expect("replayed"))
        .expect("a node");
    assert_eq!(seen.fields().get(&AMOUNT), Some(&Value::Uint(300)));
    assert_eq!(seen.fields().get(&2), Some(&sad));
}

/// E5's kinds: linen (dirt 1, soap 2), a board (soap 1, dirt 2), a tub (soap 2, as linen numbers it) and a funnel
/// (no soap), each with a form that transfers soap.
const E5_KINDS: [&str; 4] = [
    r#"{ "format": "souls-entry/1", "kind": "e5:linen", "owner": "thing",
      "state": {
        "dirt": { "n": 1, "type": "int", "unit": "count", "default": 5, "min": 0, "max": 9, "audience": { "rule": "everyone" } },
        "soap": { "n": 2, "type": "int", "unit": "g", "default": 30, "min": 0, "max": 50, "audience": { "rule": "everyone" } }
      },
      "forms": { "wash": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
        "effects": [{ "change": "transfer", "field": "soap", "from": "this", "into": { "arg": "other" }, "amount": 10, "event": "washed" }] } } }"#,
    r#"{ "format": "souls-entry/1", "kind": "e5:board", "owner": "thing",
      "state": {
        "soap": { "n": 1, "type": "int", "unit": "g", "default": 0, "min": 0, "max": 40, "audience": { "rule": "everyone" } },
        "dirt": { "n": 2, "type": "int", "unit": "count", "default": 0, "min": 0, "max": 9, "audience": { "rule": "everyone" } }
      } }"#,
    r#"{ "format": "souls-entry/1", "kind": "e5:tub", "owner": "thing",
      "state": {
        "water": { "n": 1, "type": "int", "unit": "g", "default": 0, "min": 0, "max": 40, "audience": { "rule": "everyone" } },
        "soap": { "n": 2, "type": "int", "unit": "g", "default": 0, "min": 0, "max": 40, "audience": { "rule": "everyone" } }
      } }"#,
    r#"{ "format": "souls-entry/1", "kind": "e5:funnel", "owner": "thing",
      "state": {
        "water": { "n": 1, "type": "int", "unit": "g", "default": 0, "min": 0, "max": 40, "audience": { "rule": "everyone" } }
      },
      "forms": { "pour_soap": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
        "effects": [{ "change": "transfer", "field": "soap", "from": { "arg": "from" }, "into": { "arg": "into" }, "amount": 10, "event": "poured" }] } } }"#,
];

/// A set a transfer writes: the node, its field's number, the value and the signed `by`.
type E5Set = (Id, u64, Value, Option<i64>);

/// The things of E5's kinds, `e5:linen` 100, `e5:board` 101, `e5:tub` 102 and `e5:funnel` 103, on a tree, and what
/// form `form` of kind `at` (by its index in [`E5_KINDS`]) done at its thing with thing arguments `args` writes.
fn e5_transfer(at: usize, form: &str, args: &[(&str, u64)]) -> Result<Vec<E5Set>, &'static str> {
    let numbered = |e: &str| {
        let mut v = parse(e).expect("JSON");
        if let json::Value::Obj(o) = &mut v {
            o.retain(|(k, _)| k != "forms");
        }
        entry_to_kind(&v.to_json()).expect("numbered")
    };
    let texts: Vec<String> = E5_KINDS.iter().map(|e| numbered(e)).collect();
    let mut kinds = Kinds::default();
    let named: Vec<(&str, &str)> = ["linen", "board", "tub", "funnel"]
        .into_iter()
        .zip(texts.iter().map(String::as_str))
        .collect();
    kinds.load(&named);
    assert!(kinds.refused().is_empty(), "{:?}", kinds.refused());
    let limits = super::amounts::limits(&kinds);
    let kinds_diag = "{1: \"e5:ground\", 2: \"place\", 11: [\"thing\"]}\n\
                      {1: \"e5:linen\", 2: \"thing\"}\n{1: \"e5:board\", 2: \"thing\"}\n\
                      {1: \"e5:tub\", 2: \"thing\"}\n{1: \"e5:funnel\", 2: \"thing\"}";
    let world = "{1: [], 2: {}, 3: [{1: 1, 2: \"e5:ground\"}, {1: 100, 2: \"e5:linen\", 3: 1}, \
                 {1: 101, 2: \"e5:board\", 3: 1}, {1: 102, 2: \"e5:tub\", 3: 1}, \
                 {1: 103, 2: \"e5:funnel\", 3: 1}], 4: []}";
    let (tree, _) =
        Tree::load(&parse_world(&parse_kinds(kinds_diag).expect("kinds"), world).expect("a world"))
            .expect("loads");
    let args: BTreeMap<String, Id> = args
        .iter()
        .map(|(k, n)| ((*k).to_owned(), id(*n)))
        .collect();
    let effects =
        bind_effects_with(&parse(E5_KINDS[at]).expect("JSON"), form, &args).expect("bound");
    let reserved: Vec<Id> = Vec::new();
    let made = super::amounts::Cx {
        view: View {
            tree: &tree,
            out: &[],
        },
        limits: &limits,
        defs: &Default::default(),
        header: None,
        body: id(2),
        soul: id(2),
        hands: &[],
        controller: &crate::controller::Controller::new(),
        node: id(100 + at as u64),
        reserved: &reserved,
        used: &[],
        now: 0,
        stocks: &crate::forms::Stocks::new(),
        timed: &Default::default(),
        within_reach: &|_| None,
        body_place: &|_, _| false,
        kinds: &BTreeMap::new(),
    }
    .entries(&mut Minter::new(Scope([0xe5; 16])), &effects[0])
    .map_err(|r| r.name)?;
    Ok(made
        .iter()
        .flat_map(|(_, _, body)| match body {
            Body::Changes(cs) => cs.clone(),
            _ => Vec::new(),
        })
        .filter_map(|c| match c.change {
            Change::Set {
                node,
                field,
                to,
                by,
            } => Some((node, field, to, by)),
            _ => None,
        })
        .collect())
}

/// E5, E5b: a transfer between two kinds that number the field differently (linen's soap is field 2, the board's
/// field 1) binds each end's field by its name on that end's own kind: the source's soap goes down and the target's
/// soap up, and neither end's other field (dirt, numbered as the other kind's soap) is written. The part commits onto
/// a tree whose kinds are the same K3 kinds: T6 rule 3.4's balance sums the two sets by the field's name.
#[test]
fn e5_a_transfer_between_kinds_that_number_the_field_differently_moves_the_amount() {
    let (linen_e, board_e) = (E5_KINDS[0], E5_KINDS[1]);
    let numbered = |e: &str| {
        let mut v = parse(e).expect("JSON");
        if let json::Value::Obj(o) = &mut v {
            o.retain(|(k, _)| k != "forms");
        }
        entry_to_kind(&v.to_json()).expect("numbered")
    };
    let (linen_k, board_k) = (numbered(linen_e), numbered(board_e));
    let mut kinds = Kinds::default();
    kinds.load(&[("linen", linen_k.as_str()), ("board", board_k.as_str())]);
    assert!(kinds.refused().is_empty(), "{:?}", kinds.refused());
    let limits = super::amounts::limits(&kinds);

    // The tree's kinds are the same numbered kinds, so it knows each field's name (section 3).
    let kinds_diag = format!(
        "{{1: \"e5:ground\", 2: \"place\", 11: [\"thing\"]}}\n{}\n{}",
        linen_k.trim(),
        board_k.trim()
    );
    let world = "{1: [], 2: {}, 3: [{1: 1, 2: \"e5:ground\"}, {1: 100, 2: \"e5:linen\", 3: 1}, \
                 {1: 101, 2: \"e5:board\", 3: 1}], 4: []}";
    let (mut tree, rules) = Tree::load(
        &parse_world(&parse_kinds(&kinds_diag).expect("kinds"), world).expect("a world"),
    )
    .expect("loads");
    let (linen, board) = (id(100), id(101));

    let args = BTreeMap::from([("other".to_owned(), board)]);
    let effects = bind_effects_with(&parse(linen_e).expect("JSON"), "wash", &args).expect("bound");
    let reserved: Vec<Id> = Vec::new();
    let made = super::amounts::Cx {
        view: View {
            tree: &tree,
            out: &[],
        },
        limits: &limits,
        defs: &Default::default(),
        header: None,
        body: id(2),
        soul: id(2),
        hands: &[],
        controller: &crate::controller::Controller::new(),
        node: linen,
        reserved: &reserved,
        used: &[],
        now: 0,
        stocks: &crate::forms::Stocks::new(),
        timed: &Default::default(),
        within_reach: &|_| None,
        body_place: &|_, _| false,
        kinds: &BTreeMap::new(),
    }
    .entries(&mut Minter::new(Scope([0xe5; 16])), &effects[0])
    .expect("the transfer is not refused");
    let mut entries: Vec<Effect> = made
        .into_iter()
        .map(|(node, _, body)| {
            let mut e = world_set(node, 0);
            e.body = body;
            e
        })
        .collect();
    let sets: Vec<(Id, u64, Value, Option<i64>)> = entries
        .iter()
        .flat_map(Effect::changes)
        .filter_map(|c| match &c.change {
            Change::Set {
                node,
                field,
                to,
                by,
            } => Some((*node, *field, to.clone(), *by)),
            _ => None,
        })
        .collect();
    assert_eq!(
        sets,
        vec![
            (linen, 2, Value::Uint(20), Some(-10)),
            (board, 1, Value::Uint(10), Some(10))
        ],
        "each end's soap, by its own kind's number"
    );

    // The part commits onto the tree (its balance sums soap to zero), and the amounts are there.
    let pinned: Vec<&str> = rules.kinds.keys().map(String::as_str).collect();
    let header = header(id(1), &pinned);
    for (e, s) in entries.iter_mut().zip(tree.to_state().next..) {
        e.envelope.sequence = s;
    }
    let part = |entries: &[Effect]| {
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (
                2,
                Value::Array(entries.iter().map(Effect::to_value).collect()),
            ),
        ])))
        .expect("bytes");
        Part::read(&bytes).expect("a part")
    };
    // Half a transfer is still refused, and leaves the tree as it was: the balance is by name, not waived.
    let half = tree.commit(&header, &part(&entries[..1]), &rules);
    assert_eq!(
        half.err().map(|r| r.name),
        Some("by-not-balanced"),
        "a lone set with a by"
    );
    tree.commit(&header, &part(&entries), &rules)
        .expect("the part commits");
    let field = |n: Id, f: u64| {
        tree.node(tree.handle(n).expect("there"))
            .expect("a node")
            .fields()
            .get(&f)
            .cloned()
    };
    assert_eq!(field(linen, 2), Some(Value::Uint(20)));
    assert_eq!(field(board, 1), Some(Value::Uint(10)));
    assert_eq!(field(linen, 1), None, "the linen's dirt is untouched");
    assert_eq!(field(board, 2), None, "the board's dirt is untouched");
}

/// E5: into a kind that numbers the field as the source does (the tub's soap is 2, as linen's), the transfer moves
/// the amount, each end by its own field.
#[test]
fn e5_a_transfer_into_a_kind_that_numbers_the_field_alike_moves_the_amount() {
    assert_eq!(
        e5_transfer(0, "wash", &[("other", 102)]),
        Ok(vec![
            (id(100), 2, Value::Uint(20), Some(-10)),
            (id(102), 2, Value::Uint(10), Some(10))
        ])
    );
}

/// E5: each end finds the field by name on its own kind; an end whose kind has no field of that name (the funnel has
/// no soap) is refused `field-unknown`, from either side.
#[test]
fn e5_an_end_whose_kind_lacks_the_field_is_refused_field_unknown() {
    assert_eq!(
        e5_transfer(3, "pour_soap", &[("from", 103), ("into", 102)]),
        Err("field-unknown")
    );
    assert_eq!(
        e5_transfer(3, "pour_soap", &[("from", 102), ("into", 103)]),
        Err("field-unknown")
    );
}

/// E5: a transfer whose field the acting kind does not declare (the funnel pours soap it has none of) binds, and moves
/// the amount between its two thing arguments by their own kinds' field.
#[test]
fn e5_a_transfer_of_a_field_the_acting_kind_does_not_declare_moves_between_its_arguments() {
    assert_eq!(
        e5_transfer(3, "pour_soap", &[("from", 100), ("into", 102)]),
        Ok(vec![
            (id(100), 2, Value::Uint(20), Some(-10)),
            (id(102), 2, Value::Uint(10), Some(10))
        ])
    );
}

/// #4837: a make of a stock's kind at a stocked container carries the row at the top of its pile (the container's
/// count field never written: its pile's start), into the made thing's fields; the same make at a container with no
/// stock, or of another kind, carries nothing. Twice over the same tree, the same fields: nothing is drawn.
#[test]
fn a_make_at_a_stocked_container_carries_the_top_row_of_its_pile() {
    use std::sync::Arc;
    let world = "{1: [], 2: {}, 3: [{1: 1, 2: \"e5:ground\"}, {1: 100, 2: \"e5:linen\", 3: 1}, \
                 {1: 101, 2: \"e5:linen\", 3: 1}], 4: []}";
    let linen_k = {
        let mut v = parse(E5_KINDS[0]).expect("JSON");
        if let json::Value::Obj(o) = &mut v {
            o.retain(|(k, _)| k != "forms");
        }
        entry_to_kind(&v.to_json()).expect("numbered")
    };
    let kinds_diag = format!(
        "{{1: \"e5:ground\", 2: \"place\", 11: [\"thing\"]}}\n{}",
        linen_k.trim()
    );
    let (tree, _) = Tree::load(
        &parse_world(&parse_kinds(&kinds_diag).expect("kinds"), world).expect("a world"),
    )
    .expect("loads");
    let row = |r: u64| BTreeMap::from([(29, Value::Uint(r)), (30, Value::Uint(100 + r))]);
    let stocks = crate::forms::Stocks::from([(
        id(100),
        crate::forms::Stocked {
            kind: "t:book".into(),
            count: 2,
            start: 3,
            offset: 4,
            pool: Arc::new((0..10).map(row).collect()),
        },
    )]);
    let limits = super::amounts::Limits::default();
    let made = |node: Id, kind: &str| {
        let reserved: Vec<Id> = Vec::new();
        let out = super::amounts::Cx {
            view: View {
                tree: &tree,
                out: &[],
            },
            limits: &limits,
            defs: &Default::default(),
            header: None,
            body: id(2),
            soul: id(2),
            hands: &[1],
            controller: &crate::controller::Controller::new(),
            node,
            reserved: &reserved,
            used: &[],
            now: 0,
            stocks: &stocks,
            timed: &Default::default(),
            within_reach: &|_| None,
            body_place: &|_, _| false,
            kinds: &BTreeMap::new(),
        }
        .entries(
            &mut Minter::new(Scope([0x48; 16])),
            &skills::form_runner::Effect::Make {
                kind: replica::encode::Name::new(kind).expect("a name"),
                into: skills::form_runner::Place::Hand,
                set: Vec::new(),
            },
        )
        .expect("made");
        out.into_iter()
            .flat_map(|(_, _, body)| match body {
                Body::Changes(cs) => cs,
                _ => Vec::new(),
            })
            .find_map(|c| match c.change {
                Change::Create { fields, .. } => Some(fields),
                _ => None,
            })
            .expect("a create")
    };
    // The pile's start is 3: its top is row 3 - 1 of the pile, the pool's row 4 + 2.
    assert_eq!(made(id(100), "t:book"), row(6));
    assert_eq!(
        made(id(100), "t:book@1220ab"),
        row(6),
        "pinned, the same kind"
    );
    assert_eq!(
        made(id(100), "t:book"),
        made(id(100), "t:book"),
        "drawn by nothing"
    );
    assert!(made(id(101), "t:book").is_empty(), "no stock there");
    assert!(made(id(100), "t:mug").is_empty(), "not the stock's kind");
}

/// #6371 (A2, A4): a thing a form's `create` makes at world day 30 has each timed field of its kind written at that
/// tick, the default's value and rate set at the make, so it reads its default at once and counts from the make, not
/// from world time zero. A field the make writes itself (here a stock's carried row, on the same number) keeps the
/// make's value. A kind with no timed field is made with none.
#[test]
fn a_made_thing_has_its_kinds_timed_fields_set_at_the_make() {
    use replica::timed::{Bounds, Timed};
    use std::sync::Arc;
    const DAY: Micros = 24 * 3_600_000_000;
    let world = "{1: [], 2: {}, 3: [{1: 1, 2: \"e5:ground\"}, {1: 100, 2: \"e5:linen\", 3: 1}, \
                 {1: 101, 2: \"e5:linen\", 3: 1}], 4: []}";
    let linen_k = {
        let mut v = parse(E5_KINDS[0]).expect("JSON");
        if let json::Value::Obj(o) = &mut v {
            o.retain(|(k, _)| k != "forms");
        }
        entry_to_kind(&v.to_json()).expect("numbered")
    };
    let kinds_diag = format!(
        "{{1: \"e5:ground\", 2: \"place\", 11: [\"thing\"]}}\n{}",
        linen_k.trim()
    );
    let (tree, _) = Tree::load(
        &parse_world(&parse_kinds(&kinds_diag).expect("kinds"), world).expect("a world"),
    )
    .expect("loads");
    let entries = parse(
        r#"{ "t:pot": { "state": {
              "water": { "n": 28, "type": "timed", "default": { "value": 4000000, "per_s": -15, "set_us": 0 }, "min": 0, "max": 4000000 },
              "ripening": { "n": 30, "type": "timed", "default": { "value": 0, "per_s": 1, "set_us": 0 }, "min": 0 },
              "stage": { "n": 29, "type": "int", "default": 0 } } },
             "t:mug": { "state": { "full": { "n": 1, "type": "int", "default": 0 } } } }"#,
    )
    .expect("JSON");
    let timed = crate::timed::defaults_of(&entries);
    // A stock of pots at thing 100 whose carried row writes field 30 itself.
    let stocks = crate::forms::Stocks::from([(
        id(100),
        crate::forms::Stocked {
            kind: "t:pot".into(),
            count: 1,
            start: 1,
            offset: 0,
            pool: Arc::new(vec![BTreeMap::from([(30, Value::Uint(7))])]),
        },
    )]);
    let limits = super::amounts::Limits::default();
    let now = 30 * DAY;
    let made = |node: Id, kind: &str| {
        let reserved: Vec<Id> = Vec::new();
        let out = super::amounts::Cx {
            view: View {
                tree: &tree,
                out: &[],
            },
            limits: &limits,
            defs: &Default::default(),
            header: None,
            body: id(2),
            soul: id(2),
            hands: &[1],
            controller: &crate::controller::Controller::new(),
            node,
            reserved: &reserved,
            used: &[],
            now,
            stocks: &stocks,
            timed: &timed,
            within_reach: &|_| None,
            body_place: &|_, _| false,
            kinds: &BTreeMap::new(),
        }
        .entries(
            &mut Minter::new(Scope([0x63; 16])),
            &skills::form_runner::Effect::Make {
                kind: replica::encode::Name::new(kind).expect("a name"),
                into: skills::form_runner::Place::Hand,
                set: Vec::new(),
            },
        )
        .expect("made");
        out.into_iter()
            .flat_map(|(_, _, body)| match body {
                Body::Changes(cs) => cs,
                _ => Vec::new(),
            })
            .find_map(|c| match c.change {
                Change::Create { fields, .. } => Some(fields),
                _ => None,
            })
            .expect("a create")
    };
    let water = Bounds {
        min: Some(0),
        max: Some(4_000_000),
    };
    // Made where no stock is, under its pinned name: both timed fields, set at day 30.
    let fields = made(id(101), "t:pot@1220ab");
    let three = |n: u64| Timed::from_value(&fields[&n]).expect("three numbers");
    assert_eq!(
        three(28),
        Timed {
            value: 4_000_000,
            per_s: -15,
            set_us: now
        }
    );
    assert_eq!(
        three(30),
        Timed {
            value: 0,
            per_s: 1,
            set_us: now
        }
    );
    assert_eq!(three(28).at(water, now), Ok(4_000_000), "full at the make");
    assert_eq!(
        three(28).at(water, now + 6_000_000_000),
        Ok(3_910_000),
        "a hundred minutes later"
    );
    assert!(
        !fields.contains_key(&29),
        "a field not timed is not written"
    );
    // Made at the stock: the row's own field 30 keeps the make's value; field 28 is still set at the make.
    let stocked = made(id(100), "t:pot");
    assert_eq!(
        stocked.get(&30),
        Some(&Value::Uint(7)),
        "the make's value wins"
    );
    assert_eq!(stocked.get(&28), fields.get(&28));
    assert!(
        made(id(101), "t:mug").is_empty(),
        "no timed field, none written"
    );
}

/// #7264: a transfer lands in a timed field, settled to the effect's instant, and in a finer unit of the same
/// quantity. A can's 2,500 g poured on a pot whose 400,000 mg dry at 15 mg a second: 20 s on, the pot has room for
/// 3,600 g (3,600,300 mg, rounded down), so all 2,500 g land as 2,500,000 mg; the pot keeps its rate from now, and
/// neither set carries a `by`. A unit that is not finer (count into mg) is refused `units-differ`.
#[test]
fn a_transfer_lands_in_a_timed_field_in_a_finer_unit() {
    use replica::timed::Timed;
    use skills::form_runner::{Amount, Effect as Bound, Of};
    let entry = |kind: &str, state: &str| {
        let v = parse(&format!(
            r#"{{ "format": "souls-entry/1", "kind": "{kind}", "owner": "thing", "state": {{ {state} }} }}"#
        ))
        .expect("JSON");
        entry_to_kind(&v.to_json()).expect("numbered")
    };
    let can = entry(
        "t:can",
        r#""water": { "n": 28, "type": "int", "unit": "g", "default": 2500, "min": 0, "max": 5000, "audience": { "rule": "everyone" } }"#,
    );
    let jar = entry(
        "t:jar",
        r#""water": { "n": 28, "type": "int", "unit": "count", "default": 3, "min": 0, "max": 9, "audience": { "rule": "everyone" } }"#,
    );
    let mut kinds = Kinds::default();
    kinds.load(&[("can", can.as_str()), ("jar", jar.as_str())]);
    assert!(kinds.refused().is_empty(), "{:?}", kinds.refused());
    let limits = super::amounts::limits(&kinds);
    let kinds_diag = "{1: \"e5:ground\", 2: \"place\", 11: [\"thing\"]}\n\
                      {1: \"t:can\", 2: \"thing\"}\n{1: \"t:jar\", 2: \"thing\"}\n{1: \"t:pot\", 2: \"thing\"}";
    let world = "{1: [], 2: {}, 3: [{1: 1, 2: \"e5:ground\"}, {1: 100, 2: \"t:can\", 3: 1}, \
                 {1: 101, 2: \"t:pot\", 3: 1}, {1: 102, 2: \"t:jar\", 3: 1}], 4: []}";
    let (tree, _) =
        Tree::load(&parse_world(&parse_kinds(kinds_diag).expect("kinds"), world).expect("a world"))
            .expect("loads");
    let timed = crate::timed::defaults_of(
        &parse(
            r#"{ "t:pot": { "state": { "water": { "n": 28, "type": "timed", "unit": "mg",
                 "default": { "value": 400000, "per_s": -15, "set_us": 0 }, "min": 0, "max": 4000000 } } } }"#,
        )
        .expect("JSON"),
    );
    let now: Micros = 20_000_000;
    let pour = |from: u64, into: u64| {
        let reserved: Vec<Id> = Vec::new();
        super::amounts::Cx {
            view: View {
                tree: &tree,
                out: &[],
            },
            limits: &limits,
            defs: &Default::default(),
            header: None,
            body: id(2),
            soul: id(2),
            hands: &[1],
            controller: &crate::controller::Controller::new(),
            node: id(from),
            reserved: &reserved,
            used: &[],
            now,
            stocks: &Default::default(),
            timed: &timed,
            within_reach: &|_| None,
            body_place: &|_, _| false,
            kinds: &BTreeMap::new(),
        }
        .entries(
            &mut Minter::new(Scope([0x63; 16])),
            &Bound::Transfer {
                field: replica::encode::Name::new("water").expect("a name"),
                from: Of::This,
                into: Of::Node(id(into)),
                into_field: None,
                amount: Amount::Room,
            },
        )
        .map(|out| {
            out.into_iter()
                .flat_map(|(_, _, body)| match body {
                    Body::Changes(cs) => cs,
                    _ => Vec::new(),
                })
                .filter_map(|c| match c.change {
                    Change::Set { node, to, by, .. } => Some((node, to, by)),
                    _ => None,
                })
                .collect::<Vec<_>>()
        })
        .map_err(|r| r.name)
    };
    let sets = pour(100, 101).expect("poured");
    assert_eq!(sets.len(), 2);
    assert_eq!(sets[0], (id(100), Value::Uint(0), None), "the can, emptied");
    assert_eq!(sets[1].0, id(101));
    assert_eq!(
        Timed::from_value(&sets[1].1),
        Some(Timed {
            value: 2_899_700,
            per_s: -15,
            set_us: now
        }),
        "the pot: 399,700 mg now, plus 2,500 g, drying on from now"
    );
    assert_eq!(sets[1].2, None, "no by");
    assert_eq!(pour(102, 101), Err("units-differ"), "a count is no mass");
    assert_eq!(
        replica::rules::unit_scale(Some("g"), Some("mg")),
        Some(1000)
    );
    assert_eq!(
        replica::rules::unit_scale(Some("mg"), Some("g")),
        None,
        "never coarser"
    );
}

/// #7235: a put of a thing the body does not hold takes one standing loose on the body's ground only within the form's
/// reach of where the body stands at the put. One out of reach (on the same ground, but far) is refused `out-of-reach` by
/// name and stays where it stands, never put in from afar; one within reach is put.
#[test]
fn i7235_a_loose_thing_is_put_only_from_within_reach() {
    let mut b = Bench::new(1, 3, &[0]);
    let entry = b.entry.clone();
    let (body, vessel, far, near) = (id(2), id(100), id(101), id(102));
    let at = |b: &Bench, t: Id| {
        let n = b
            .tree
            .node(b.tree.handle(t).expect("in the tree"))
            .expect("a node");
        (n.parent(), n.slot())
    };
    let put = |b: &mut Bench, other: Id, n: u64| {
        assert!(matches!(
            b.ask(&entry, body, vessel, "put", Some(other), intent(body, n)),
            Ok(Asked::Started(_))
        ));
        while !b.p.forms.is_empty() {
            b.tick();
            b.flush();
        }
        b.p.forms
            .ended
            .pop()
            .expect("ended")
            .how
            .as_str()
            .to_owned()
    };
    assert_eq!(
        at(&b, far),
        (Some(id(1)), None),
        "loose on the body's ground"
    );
    b.near.beyond = Some(far);
    let how = put(&mut b, far, 1);
    println!(
        "#7235 put of a loose thing out of reach: {how}; it stands at {:?}",
        at(&b, far)
    );
    assert_eq!(how, "out-of-reach");
    assert_eq!(at(&b, far), (Some(id(1)), None), "not moved from afar");
    let how = put(&mut b, near, 2);
    println!(
        "#7235 put of a loose thing within reach: {how}; it is at {:?}",
        at(&b, near)
    );
    assert_eq!(
        (how.as_str(), at(&b, near)),
        ("done", (Some(vessel), Some(1)))
    );
}

/// A form's effect boundary remains reserved until its map commit; move endings cannot finish it early.
/// The same boundary handles a take with a move and a bare hand (whose runner already returned End).
#[test]
fn i7820_solid_effects_wait_for_commit_and_cancel_without_transferring() {
    for bare in [false, true] {
        for outcome in ["commit", "leave", "refuse"] {
            let mut b = Bench::new(1, 1, &[0]);
            let (body, thing) = (id(2), id(100));
            let mut solid = world_set(thing, 0);
            let Body::Changes(cs) = &mut solid.body else {
                unreachable!()
            };
            cs[0].change = Change::Set {
                node: thing,
                field: crate::ground::scene::F_SOLIDS,
                to: Value::Array(vec![Value::Array(
                    [0, 0, 100, 100, 0, 0, 200].map(Value::Uint).to_vec(),
                )]),
                by: None,
            };
            b.commit(vec![solid]);
            b.p.forms.defer_solids = true;
            let entry = if bare {
                parse(&b.entry.to_json().replace(
                    r#""step":"take","move":"press","at":"grip""#,
                    r#""step":"take""#,
                ))
                .unwrap()
            } else {
                b.entry.clone()
            };
            let it = intent(body, 900);
            b.ask(&entry, body, thing, "take", None, it)
                .expect("started");
            for _ in 0..100 {
                b.flush();
                if b.p.forms.committing(it.id) {
                    break;
                }
                b.tick();
            }
            assert!(b.p.forms.committing(it.id), "effect boundary reached");
            let [(held_intent, effects)] = std::mem::take(&mut b.p.forms.map_effects)
                .try_into()
                .unwrap();
            assert_eq!(held_intent, it.id);
            assert!(!effects.is_empty());
            // Let the move and deadline timers finish while the map checker is held.
            for _ in 0..100 {
                b.tick();
                b.flush();
            }
            assert!(b.p.forms.ended.is_empty(), "no answer before commit");
            assert!(
                b.p.forms.reserved.contains_key(&thing),
                "reservation stays held"
            );
            assert_eq!(
                b.tree.node(b.tree.handle(thing).unwrap()).unwrap().parent(),
                Some(id(1))
            );
            let now = b.now;
            match outcome {
                "commit" => {
                    b.commit(effects.clone());
                    for e in &effects {
                        b.p.forms.logged(e);
                    }
                    let (mut w, forms) = b.world();
                    forms.committed(&mut w, it.id, Ok(()), now);
                }
                "leave" => {
                    let (mut w, forms) = b.world();
                    forms.leave(&mut w, body, Some(it.id), now).unwrap();
                    assert!(!forms.committing(it.id));
                    // A result arriving after leave cannot restart the run.
                    forms.committed(&mut w, it.id, Ok(()), now);
                }
                _ => {
                    let (mut w, forms) = b.world();
                    forms.committed(
                        &mut w,
                        it.id,
                        Err(replica::effects::Refusal {
                            name: "edit.stale",
                            detail: "test refusal".into(),
                        }),
                        now,
                    );
                }
            }
            b.flush();
            assert!(b.p.forms.is_empty());
            assert!(!b.p.forms.reserved.contains_key(&thing));
            let ended = b.p.forms.ended.pop().expect("one end");
            assert_eq!(
                ended.how.as_str(),
                match outcome {
                    "commit" => "done",
                    "leave" => "left",
                    _ => "edit.stale",
                }
            );
            assert!(b.p.forms.ended.is_empty());
            assert_eq!(
                b.tree.node(b.tree.handle(thing).unwrap()).unwrap().parent(),
                Some(if outcome == "commit" { body } else { id(1) })
            );
        }
    }
}

/// Two body-owned forms can start before either reaches contact. Holding every map callback must not hide the
/// first form's argument from the second. Both arrival orders and cancellation/replacement release the reservation.
#[test]
fn i7820_body_owned_takes_reserve_the_pending_argument() {
    let start_take = |b: &mut Bench, body, thing, it| {
        let steps = bind(&b.entry, "lift_other").unwrap();
        let effects = vec![skills::form_runner::Effect::Take {
            what: skills::form_runner::Of::Node(thing),
        }];
        let now = b.now;
        let (mut w, forms) = b.world();
        forms.start(
            &mut w,
            body,
            body,
            it,
            steps,
            effects,
            Limits::default(),
            now,
        )
    };
    for bodies in [[id(2), id(3)], [id(3), id(2)]] {
        for outcome in ["commit", "leave", "replace"] {
            let mut b = Bench::new(2, 1, &[0]);
            let thing = id(100);
            let mut solid = world_set(thing, 0);
            let Body::Changes(cs) = &mut solid.body else {
                unreachable!()
            };
            cs[0].change = Change::Set {
                node: thing,
                field: crate::ground::scene::F_SOLIDS,
                to: Value::Array(vec![Value::Array(
                    [0, 0, 100, 100, 0, 0, 200].map(Value::Uint).to_vec(),
                )]),
                by: None,
            };
            b.commit(vec![solid]);
            b.p.forms.defer_solids = true;
            let intents = [intent(bodies[0], 910), intent(bodies[1], 911)];
            for (body, it) in bodies.into_iter().zip(intents) {
                start_take(&mut b, body, thing, it)
                    .expect("both body-owned forms start before contact");
            }
            for _ in 0..100 {
                b.tick();
                b.flush();
            }
            let callbacks = std::mem::take(&mut b.p.forms.map_effects);
            assert_eq!(
                callbacks.len(),
                1,
                "one argument, one map job; the rival is refused before preparing a transfer"
            );
            let (first, effects) = callbacks.into_iter().next().unwrap();
            let winner = b.p.forms.holder(thing).expect("pending argument reserved");
            let loser = *bodies.iter().find(|&&body| body != winner).unwrap();
            assert!(
                b.p.forms.reserved.is_empty(),
                "neither body-owned form reserves its own node"
            );
            assert_eq!(
                b.p.forms.ended.len(),
                1,
                "winner still waits for its callback"
            );
            assert_eq!(b.p.forms.ended[0].body, loser);
            assert_eq!(b.p.forms.ended[0].how.as_str(), "thing-reserved");
            assert_eq!(
                b.tree.node(b.tree.handle(thing).unwrap()).unwrap().parent(),
                Some(id(1))
            );
            b.p.forms.ended.clear();
            let (done, effects, holder) = if outcome == "commit" {
                (first, effects, winner)
            } else {
                if outcome == "leave" {
                    let now = b.now;
                    let (mut w, forms) = b.world();
                    forms.leave(&mut w, winner, Some(first), now).unwrap();
                    assert_eq!(forms.holder(thing), None);
                }
                let next_body = if outcome == "replace" { winner } else { loser };
                let next = intent(next_body, 912);
                start_take(&mut b, next_body, thing, next)
                    .expect("cancelled boundary releases its argument");
                assert!(!b.p.forms.committing(first));
                for _ in 0..100 {
                    b.tick();
                    b.flush();
                }
                // The old callback cannot revive the canceled transfer or clear the new run's reservation.
                let now = b.now;
                let (mut w, forms) = b.world();
                forms.committed(&mut w, first, Ok(()), now);
                let [(next_id, next_effects)] = std::mem::take(&mut b.p.forms.map_effects)
                    .try_into()
                    .unwrap();
                assert_eq!(next_id, next.id);
                assert_eq!(b.p.forms.holder(thing), Some(next_body));
                assert_eq!(b.p.forms.ended.len(), 1);
                assert_eq!(b.p.forms.ended.pop().unwrap().how.as_str(), "left");
                (next_id, next_effects, next_body)
            };
            b.commit(effects.clone());
            for e in &effects {
                b.p.forms.logged(e);
            }
            let now = b.now;
            let (mut w, forms) = b.world();
            forms.committed(&mut w, done, Ok(()), now);
            b.flush();
            assert_eq!(b.p.forms.ended.len(), 1);
            assert_eq!(b.p.forms.ended[0].how.as_str(), "done");
            assert_eq!(b.p.forms.ended[0].body, holder);
            assert_eq!(
                b.tree.node(b.tree.handle(thing).unwrap()).unwrap().parent(),
                Some(holder)
            );
            assert_eq!(b.p.forms.holder(thing), None);
            assert!(b.p.forms.is_empty());
            assert!(b.p.forms.map_effects.is_empty());
        }
    }
}

/// #8219: a remove of what the actor holds of a kind (`{"held": <kind>}`, the kind by its plain name as an entry writes
/// it) takes every one of that kind in the actor's own hands, and nothing else: not one lying loose, not one another
/// body holds. Holding none, it is done and writes nothing, never refused (a leave that lays a tool down stays always
/// accepted). The thing here is a vessel, not a card.
#[test]
fn i8219_remove_held_takes_its_own_and_holding_none_changes_nothing() {
    let mut b = Bench::new(2, 1, &[0]);
    let entry = b.entry.clone();
    let (body, other, loose) = (id(2), id(3), id(100));
    let mut n = 0;
    let mut run = |b: &mut Bench, who: Id, form: &str| {
        n += 1;
        assert!(matches!(
            b.ask(&entry, who, loose, form, None, intent(who, n)),
            Ok(Asked::Started(_))
        ));
        let mut removed = Vec::new();
        while !b.p.forms.is_empty() {
            b.tick();
            removed.extend(
                b.flush()
                    .0
                    .iter()
                    .flat_map(Effect::changes)
                    .filter_map(|c| match c.change {
                        Change::Remove { node } => Some(node),
                        _ => None,
                    }),
            );
        }
        let e = b.p.forms.ended.pop().expect("ended");
        (e.how.as_str().to_owned(), removed)
    };
    let held = |b: &Bench, who: Id| -> Vec<Id> {
        let h = b.tree.handle(who).expect("the body");
        b.tree
            .children(h)
            .unwrap_or(&[])
            .iter()
            .filter_map(|c| b.tree.node(*c))
            .map(|n| n.id())
            .collect()
    };
    // Holding none: done, nothing removed.
    assert_eq!(
        run(&mut b, body, "put_held_away"),
        ("done".to_owned(), vec![])
    );
    // Two in its own hands, one in the other body's, one loose.
    for who in [body, body, other] {
        assert_eq!(run(&mut b, who, "make_held").0, "done");
    }
    let mine = held(&b, body);
    assert_eq!((mine.len(), held(&b, other).len()), (2, 1));
    let (how, mut removed) = run(&mut b, body, "put_held_away");
    removed.sort();
    assert_eq!(
        (how.as_str(), removed),
        ("done", mine.clone()),
        "both of its own, and only those"
    );
    assert_eq!(held(&b, body), vec![]);
    assert_eq!(held(&b, other).len(), 1, "another body's is not taken");
    assert!(b.tree.handle(loose).is_some(), "nor one lying loose");
    // Again, holding none: done, nothing removed.
    assert_eq!(
        run(&mut b, body, "put_held_away"),
        ("done".to_owned(), vec![])
    );
    // A target that is not a kind's name is refused when the form binds.
    let bad = parse(
        &b.entry
            .to_json()
            .replace(r#"{"held":"f4:vessel"}"#, r#"{"held":7}"#),
    )
    .expect("JSON");
    assert_ne!(bad, b.entry);
    assert_eq!(
        bind_effects_with(&bad, "put_held_away", &BTreeMap::new())
            .expect_err("refused")
            .name,
        "step-malformed"
    );
}

/// #8854: an amount moved out of what the actor holds of a kind (`"from": {"held": <kind>}`), here the grams in vessels,
/// nothing of a game. Two held count as one amount, drawn in order of their ids; another body's and one lying loose are
/// not touched. An ordinary form is refused when none is held or when there is no room, with no amount written; a leave
/// (it takes the actor out of its one role) moves what fits, never over the node's most, in one part with the removal of
/// each held thing it emptied; one that still holds some is kept, and with none held it is done and moves nothing.
#[test]
fn i8854_an_amount_out_of_what_the_actor_holds_moves_whole_or_not_at_all_and_never_stops_a_leave() {
    let mut b = Bench::new(2, 2, &[900, 5]);
    let held = r#"{"change":"transfer","field":"amount","from":{"held":"f4:vessel"},"into":"this","amount":N,"event":"gave_back"}"#;
    let text = b.entry.to_json().replacen(
        r#""forms":{"#,
        &format!(
            r#""roles":{{"user":{{"need":"optional"}}}},"forms":{{"give_back":{{"who":"anyone","steps":[{{"step":"wait","us":50000}}],"effects":[{}]}},"go":{{"who":"anyone","steps":[{{"step":"wait","us":50000}}],"effects":[{{"change":"unlink","link":"user","from":"actor","event":"left"}},{},{{"change":"remove","what":{{"held":"f4:vessel"}},"event":"put_away"}}]}},"#,
            held.replace('N', "90"),
            held.replace('N', "1000"),
        ),
        1,
    );
    let entry = parse(&text).expect("JSON");
    let (body, other, node, loose) = (id(2), id(3), id(100), id(101));
    let mut n = 0;
    let mut run = |b: &mut Bench, who: Id, form: &str| {
        n += 1;
        assert!(matches!(
            b.ask(&entry, who, node, form, None, intent(who, n)),
            Ok(Asked::Started(_))
        ));
        let mut parts = Vec::new();
        while !b.p.forms.is_empty() {
            b.tick();
            let part: Vec<Change> = b
                .flush()
                .0
                .iter()
                .flat_map(Effect::changes)
                .map(|c| c.change.clone())
                .collect();
            // The link that says who is at the thing while a form runs comes and goes; all else is counted.
            if !part
                .iter()
                .all(|c| matches!(c, Change::Link { .. } | Change::Unlink { .. }))
            {
                parts.push(part);
            }
        }
        (
            b.p.forms
                .ended
                .pop()
                .expect("ended")
                .how
                .as_str()
                .to_owned(),
            parts,
        )
    };
    let all = |b: &Bench| b.things().values().sum::<i64>();

    // None held: the ordinary form is refused by name and writes nothing; the leave is done and moves nothing.
    let was = b.things();
    let (how, parts) = run(&mut b, body, "give_back");
    assert_eq!((how.as_str(), &parts[..]), ("not-held", &[][..]));
    let (how, parts) = run(&mut b, body, "go");
    assert_eq!((how.as_str(), &parts[..]), ("done", &[][..]));
    assert_eq!(b.things(), was);

    // Two in its own hands (70 and 40), one in another body's (30).
    for (who, amount) in [(body, 70), (body, 40), (other, 30)] {
        let was: Vec<Id> = b.things().into_keys().collect();
        assert_eq!(run(&mut b, who, "make_held").0, "done");
        let made = b.things().into_keys().find(|t| !was.contains(t)).unwrap();
        b.commit(vec![world_set(made, amount)]);
    }
    let things = b.things();
    let made: Vec<Id> = things
        .keys()
        .copied()
        .filter(|t| ![node, loose].contains(t))
        .collect();
    let (first, second) = (made[0], made[1]);
    assert_eq!((things[&first], things[&second]), (70, 40));
    let total = all(&b);

    // 90 of the 110: all of the first by id, then the second's.
    assert_eq!(run(&mut b, body, "give_back").0, "done");
    let now = b.things();
    assert_eq!((now[&node], now[&first], now[&second]), (990, 0, 20));
    assert_eq!((now[&loose], now[&made[2]], all(&b)), (5, 30, total));

    // 20 held, room for 10: refused whole, nothing written.
    let (how, parts) = run(&mut b, body, "give_back");
    assert_eq!((how.as_str(), &parts[..]), ("no-room", &[][..]));
    assert_eq!(b.things(), now);

    // The leave takes the 10 that fit, never over the most, and removes the empty one in the same part; the one that
    // still holds 10 is kept.
    let (how, parts) = run(&mut b, body, "go");
    assert_eq!((how.as_str(), parts.len()), ("done", 1), "{parts:?}");
    let gone = |t: Id| {
        parts[0]
            .iter()
            .any(|c| matches!(c, Change::Remove { node } if *node == t))
    };
    assert!(gone(first) && !gone(second), "{parts:?}");
    let now = b.things();
    assert_eq!(
        (now[&node], now[&loose], now[&second], now[&made[2]]),
        (1000, 5, 10, 30)
    );
    assert_eq!((now.len(), all(&b)), (4, total));
}

/// #8854: a leave deletes nothing it could not move. Two full stores, each dealing 5 to whoever sits and taking back
/// what its leaver holds. A body sits at one, puts its 5 down, leaves, picks them up, sits at the other and leaves it,
/// over and over: the other has no room for them, so they stay in its hand. The sum over both and all that is held is
/// the same after every part, neither runs empty, and at the end all of it can be given back.
#[test]
fn i8854_between_two_stores_nothing_is_lost_and_neither_runs_empty() {
    let mut b = Bench::new(1, 2, &[1000]);
    let wait = r#""who":"anyone","steps":[{"step":"wait","us":50000}]"#;
    let back = r#"{"change":"transfer","field":"amount","from":{"held":"f4:vessel"},"into":"this","amount":1000,"event":"gave_back"},{"change":"remove","what":{"held":"f4:vessel"},"event":"put_away"}"#;
    let text = b.entry.to_json().replacen(
        r#""forms":{"#,
        &format!(
            r#""roles":{{"user":{{"need":"optional"}}}},"forms":{{"sit":{{{wait},"effects":[{{"change":"link","link":"user","from":"actor","event":"sat"}},{{"change":"set","field":"amount","by":-5,"event":"dealt"}},{{"change":"create","kind":"{}","into":"actor_hand","set":[{{"field":"amount","to":5}}],"event":"was_dealt"}}]}},"go":{{{wait},"effects":[{{"change":"unlink","link":"user","from":"actor","event":"left"}},{back}]}},"give_back":{{{wait},"effects":[{back}]}},"#,
            b.full
        ),
        1,
    );
    let entry = parse(&text).expect("JSON");
    let (body, near, far) = (id(2), id(100), id(101));
    let mut n = 0;
    let mut run = |b: &mut Bench, node: Id, form: &str, what: Option<Id>| {
        n += 1;
        assert!(
            matches!(
                b.ask(&entry, body, node, form, what, intent(body, n)),
                Ok(Asked::Started(_))
            ),
            "{form}"
        );
        while !b.p.forms.is_empty() {
            b.tick();
            b.flush();
            assert_eq!(b.things().values().sum::<i64>(), 2000, "{form}");
        }
        let how = b.p.forms.ended.pop().expect("ended").how;
        assert_eq!(how.as_str(), "done", "{form}");
    };
    let held = |b: &Bench| -> Vec<Id> {
        let h = b.tree.handle(body).expect("the body");
        let mut all: Vec<Id> = b
            .tree
            .children(h)
            .unwrap_or(&[])
            .iter()
            .filter_map(|c| b.tree.node(*c))
            .map(|n| n.id())
            .collect();
        all.sort();
        all
    };
    for trip in 0..4 {
        run(&mut b, far, "sit", None);
        let down = held(&b)[0];
        run(&mut b, far, "put", Some(down));
        run(&mut b, far, "go", None);
        run(&mut b, down, "take", None);
        run(&mut b, near, "sit", None);
        run(&mut b, near, "go", None);
        let now = b.things();
        assert_eq!((now[&near], now[&far]), (1000, 995), "trip {trip}");
        assert_eq!(held(&b).len(), 1, "trip {trip}: what did not fit is held");
    }
    run(&mut b, far, "give_back", None);
    assert_eq!(b.things(), BTreeMap::from([(near, 1000), (far, 1000)]));
}

/// The world's own removal of `node`, as one entry.
fn world_remove(node: Id) -> Effect {
    let mut e = world_set(node, 0);
    e.body = Body::Changes(vec![replica::effects::ChangeRec {
        change: Change::Remove { node },
        rest: replica::effects::Rest::new(),
    }]);
    e
}

/// The words of `thing-missing` for a thing of the bench's kind (`f4:vessel`), named by that kind.
fn gone_vessel(short: &str) -> String {
    format!(
        "the vessel {short} is not in the world (gone while the act ran); next: find one like it, then ask again"
    )
}

/// #8632: a thing an act names (the vessel poured into) removed while the act runs, in a part of its own, so the tree
/// no longer holds it when the effect is worked out: refused `thing-missing` in words that name it by its kind, kept
/// by the run from its start, never by its short id alone, with the way on. Nothing is poured.
#[test]
fn i8632_a_thing_gone_while_an_act_runs_is_named_by_the_kind_the_run_kept() {
    let mut b = Bench::new(1, 2, &[500, 0]);
    let entry = b.entry.clone();
    start(&mut b, &entry, id(2), id(100), "pour_some", id(101), &[], 1).expect("starts");
    b.commit(vec![world_remove(id(101))]);
    assert!(
        b.tree.handle(id(101)).is_none(),
        "the tree holds it no more"
    );
    let now = b.now;
    {
        let (mut w, forms) = b.world();
        forms.gone(&mut w, id(101), now);
    }
    assert!(!b.p.forms.is_empty(), "the run is on the other vessel");
    while !b.p.forms.is_empty() {
        b.tick();
        b.flush();
    }
    let ended = b.p.forms.ended.pop().expect("ended");
    let short = replica::world_model::show(id(101));
    assert_eq!(ended.how.as_str(), "thing-missing");
    assert_eq!(ended.why, Some(gone_vessel(&short)));
    assert_eq!(b.things()[&id(100)], 500, "nothing was poured");
}

/// #8632: each `thing-missing` of an effect, worked out directly. A thing removed by this tick's entries is still on
/// the tree as of the tick's start, so its kind is read there with nothing kept: a transfer's end, the act's own thing
/// (a set), and the parent planned for a thing made where the body stands. A thing the tree does not hold is named by
/// the kind kept for it; with none kept (an id that never was) the short id stays and the words say so.
#[test]
fn i8632_each_effect_names_a_thing_gone_by_its_kind_or_says_it_never_was() {
    let b = Bench::new(1, 2, &[500, 0]);
    let limits = super::amounts::limits(&b.kinds);
    let bound = |form: &str, other: Id| {
        let args = BTreeMap::from([("other".to_owned(), other)]);
        bind_effects_with(&b.entry, form, &args).expect("bound")[0].clone()
    };
    let kind = replica::encode::Name::new(&b.full).expect("a name");
    let made = |parent: Id| replica::host::Made {
        node: id(900),
        kind: kind.clone(),
        parent,
        pose: replica::pose::Pose {
            frame: Frame {
                node: parent,
                slot: None,
            },
            position: Vec3::new(0, 0, 0),
            orientation: Quat::IDENTITY,
            support: replica::pose::Support::Surface {
                surface: parent,
                height: 0,
            },
        },
        fields: BTreeMap::new(),
    };
    enum Ask {
        Effect(skills::form_runner::Effect),
        MadeIn(Id),
    }
    let refused = |out: &[Effect], kept: &BTreeMap<Id, replica::encode::Name>, ask: Ask| {
        let reserved: Vec<Id> = Vec::new();
        let cx = super::amounts::Cx {
            view: View { tree: &b.tree, out },
            limits: &limits,
            defs: &Default::default(),
            header: Some(&b.header),
            body: id(2),
            soul: id(2),
            hands: &[],
            controller: &crate::controller::Controller::new(),
            node: id(100),
            reserved: &reserved,
            used: &[],
            now: 0,
            stocks: &crate::forms::Stocks::new(),
            timed: &Default::default(),
            within_reach: &|_| None,
            body_place: &|_, _| false,
            kinds: kept,
        };
        let r = match ask {
            Ask::Effect(e) => cx.entries(&mut Minter::new(Scope([0xe5; 16])), &e),
            Ask::MadeIn(parent) => cx.made_here(&kind, &[], made(parent)),
        }
        .expect_err("refused");
        assert_eq!(r.name, "thing-missing");
        r.detail
    };
    let none = BTreeMap::new();
    let show = replica::world_model::show;
    let (this, other, never) = (id(100), id(101), id(999));

    // Removed by this tick's entries: the tree as of the tick's start still names each.
    let gone_other = [world_remove(other)];
    let gone_this = [world_remove(this)];
    assert_eq!(
        refused(&gone_other, &none, Ask::Effect(bound("pour_some", other))),
        gone_vessel(&show(other)),
        "a transfer's end"
    );
    assert_eq!(
        refused(&gone_this, &none, Ask::Effect(bound("wipe", other))),
        gone_vessel(&show(this)),
        "the act's own thing, which the effect does not name"
    );
    assert_eq!(
        refused(&gone_this, &none, Ask::Effect(bound("make_set", other))),
        gone_vessel(&show(this)),
        "the thing a make is made at"
    );
    assert_eq!(
        refused(&gone_other, &none, Ask::MadeIn(other)),
        gone_vessel(&show(other)),
        "the parent planned for a thing made here"
    );

    // Not on the tree: by the kind the run kept from its start, as [`kinds_named`] reads it.
    let kept = super::amounts::kinds_named(
        &b.tree,
        this,
        &[bound("pour_some", other), bound("remove", never)],
    );
    assert_eq!(
        kept.keys().copied().collect::<Vec<_>>(),
        vec![this, other],
        "the run's thing and each thing an effect names that is there"
    );
    let elsewhere = BTreeMap::from([(never, kind.clone())]);
    assert_eq!(
        refused(&[], &elsewhere, Ask::Effect(bound("pour_some", never))),
        gone_vessel(&show(never))
    );
    assert_eq!(
        refused(&[], &elsewhere, Ask::MadeIn(never)),
        gone_vessel(&show(never))
    );

    // Never there and nothing kept: the short id, and the words say so.
    let unknown = format!(
        "{} is not in the world (gone since it was seen, or never was); next: find one like it, then ask again",
        show(never)
    );
    assert_eq!(
        refused(&[], &none, Ask::Effect(bound("pour_some", never))),
        unknown
    );
    assert_eq!(refused(&[], &none, Ask::MadeIn(never)), unknown);
}

/// #8725: a removal asks the same rule as a take and a put, wherever the thing is held: one a body uses a place of is
/// refused `thing-in-use`, as the thing the form is done at and as a thing in its slot, and so is one such a thing
/// rests in. One nobody uses is removed.
#[test]
fn i8725_a_removal_of_a_thing_in_use_is_refused_wherever_it_is_held() {
    let mut b = Bench::new(2, 2, &[0]);
    let entry = b.entry.clone();
    let (b0, user, a, parked) = (id(2), id(3), id(100), id(101));
    start(&mut b, &entry, b0, parked, "take", parked, &[], 1).expect("taken");
    while !b.p.forms.is_empty() {
        b.tick();
        b.flush();
    }
    start(&mut b, &entry, b0, a, "put", parked, &[], 2).expect("put");
    while !b.p.forms.is_empty() {
        b.tick();
        b.flush();
    }
    let at = b.tree.node(b.tree.handle(parked).expect("parked"));
    assert_eq!(at.expect("a node").parent(), Some(a), "in the other's slot");

    let limits = super::amounts::limits(&b.kinds);
    let remove = |node: Id, used: &[(Id, Id)]| {
        let args = BTreeMap::from([("other".to_owned(), parked)]);
        let args = match node == a {
            true => args,
            false => BTreeMap::from([("other".to_owned(), node)]),
        };
        let effect = bind_effects_with(&b.entry, "remove", &args).expect("bound")[0].clone();
        let cx = super::amounts::Cx {
            view: View {
                tree: &b.tree,
                out: &[],
            },
            limits: &limits,
            defs: &Default::default(),
            header: Some(&b.header),
            body: b0,
            soul: b0,
            hands: &[],
            controller: &b.p.c,
            node,
            reserved: &[],
            used,
            now: 0,
            stocks: &crate::forms::Stocks::new(),
            timed: &Default::default(),
            within_reach: &|_| None,
            body_place: &|_, _| false,
            kinds: &BTreeMap::new(),
        };
        cx.entries(&mut Minter::new(Scope([0xe5; 16])), &effect)
            .map(|out| out.len())
    };
    // At the holder, of what is parked in its slot.
    let why = remove(a, &[(parked, user)]).expect_err("in use");
    assert_eq!(why.name, crate::slots::THING_IN_USE, "{}", why.detail);
    assert!(why.detail.contains("next: ask"), "{}", why.detail);
    let why = remove(a, &[(parked, b0)]).expect_err("its own");
    assert!(why.detail.contains("next: leave it"), "{}", why.detail);
    // At the thing itself.
    let why = remove(parked, &[(parked, user)]).expect_err("in use");
    assert_eq!(why.name, crate::slots::THING_IN_USE, "{}", why.detail);
    assert_eq!(remove(a, &[(a, user)]).expect("the parked one is free"), 1);
}
