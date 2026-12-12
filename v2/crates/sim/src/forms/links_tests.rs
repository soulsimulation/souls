//! F15's checks (#3385): `link` and `unlink` effects commit as K5 links on a real tree, between the actor (its body or
//! its Soul, as the kind's link is from) and the thing, and a form that fails before its effect's instant, or whose
//! other effect is refused, links nothing (A1). The kind is data, written here; no engine code names it.

use std::collections::BTreeMap;
use std::path::Path;

use replica::bodies::{Class, Family};
use replica::effects::{Actor, Change, Effect, Header, Part, fixture_bytes, schema_hash};
use replica::encode::{Value, decode, encode};
use replica::host::{Answer, Ask, Seen};
use replica::ids::{FIXTURE_SCOPE_A, Hash, Id, Minter, Purpose, Scope};
use replica::moves::{Effector, Move};
use replica::pose::{Frame, Quat, Vec3};
use replica::rules::json::{self, parse};
use replica::time::Micros;
use replica::tree::{Rules, Tree};
use replica::world_model::{Audience, End, FIXTURE_SCOPE_SOULS, parse_kinds, parse_world};
use skills::form_runner::{Limits, bind, bind_effects_with};

use super::{Forms, Intent, World};
use crate::controller::Controller;
use crate::ground::Piece;
use crate::host::Geometry;
use crate::mover::Surface;
use crate::moves::{Moves, Reach, load};
use crate::timers::DueList;

const FAMILIES: &str = include_str!("../../../replica/fixtures/bodies/families.diag");
const TICK: Micros = 50_000;

/// A made-up kind with two public links, one from a body and one from a Soul, and a form for each effect.
const ENTRY: &str = r#"{
  "format": "souls-entry/1",
  "kind": "f15:rack",
  "owner": "thing",
  "state": {},
  "links": {
    "user": { "n": 1, "from": "body", "most": 4, "audience": { "rule": "everyone" } },
    "member": { "n": 2, "from": "soul", "most": 4, "audience": { "rule": "everyone" } }
  },
  "points": { "grip": { "role": "grip", "at_mm": [0, 100, 0] } },
  "forms": {
    "join": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "link", "link": "user", "from": "actor", "event": "joined" }] },
    "join_soul": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "link", "link": "member", "from": "actor", "event": "joined" }] },
    "leave": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "unlink", "link": "user", "from": "actor", "event": "left" }] },
    "clear": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "unlink", "link": "user", "from": "all", "event": "cleared" }] },
    "join_by_hand": { "who": "anyone", "steps": [{ "step": "move", "move": "press", "at": "grip" }],
      "effects": [{ "change": "link", "link": "user", "from": "actor", "event": "joined" }] },
    "join_and_remove": { "who": "anyone", "steps": [{ "step": "wait", "us": 50000 }],
      "effects": [{ "change": "link", "link": "user", "from": "actor", "event": "joined" },
                  { "change": "remove", "what": { "arg": "other" }, "event": "used_up" }] }
  }
}"#;

const USER: &str = "f15:user";
const MEMBER: &str = "f15:member";

fn id(n: u64) -> Id {
    Id::new(FIXTURE_SCOPE_A, n).expect("an id")
}

fn soul(n: u64) -> Id {
    Id::new(FIXTURE_SCOPE_SOULS, n).expect("an id")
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

fn header(zone: Id, kinds: &[&str]) -> Header {
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/f15-links/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(zone.scope().0.to_vec())),
        (4, zone.to_value()),
        (5, Value::Uint(0)),
        (
            6,
            Value::Array(
                kinds
                    .iter()
                    .map(|k| Value::Text(replica::encode::Name::new(k).expect("a name")))
                    .collect(),
            ),
        ),
        (7, Value::Array(Vec::new())),
    ]));
    Header::read(&encode(&v).expect("bytes")).expect("a header")
}

/// Every distance is in reach; every node stands at the origin.
struct Near;

impl Geometry for Near {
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
            kind: replica::encode::Name::new("f15:node").expect("a name"),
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

/// Bodies 2 and 3 (Souls 51 and 52) on the ground, racks 100 and 101, and a loose thing 200 under the ground.
struct Bench {
    tree: Tree,
    rules: Rules,
    header: Header,
    next: u64,
    log: Vec<Effect>,
    entry: json::Value,
    library: Vec<Move>,
    mint: Minter,
    c: Controller,
    due: DueList,
    moves: Moves,
    forms: Forms,
    ground: BTreeMap<Id, Surface>,
    now: Micros,
    asked: u64,
    /// The places a form's sit takes, when the bench has any (E7).
    slots: Option<crate::slots::Slots>,
}

impl Bench {
    fn new() -> Bench {
        Bench::with(ENTRY, 2)
    }

    /// The bench with entry `entry` (its kind the things 100 and 101 are of) and `bodies` bodies, 2 on (Souls 51 on).
    fn with(entry: &str, bodies: u64) -> Bench {
        let parsed = parse(entry).expect("JSON");
        let kind = parsed
            .get("kind")
            .and_then(json::Value::str)
            .expect("a kind")
            .to_owned();
        let kinds = parse_kinds(&format!(
            "{{1: \"f15:ground\", 2: \"place\", 11: [\"body\", \"thing\"]}}\n\
             {{1: \"f15:walker\", 2: \"family\", 6: {{1: [\"thing\"], 2: [\"thing\"]}}}}\n\
             {{1: \"{kind}\", 2: \"thing\"}}\n\
             {{1: \"f15:pebble\", 2: \"thing\"}}"
        ))
        .expect("kinds");
        let ids: Vec<u64> = (2..2 + bodies).collect();
        let souls: Vec<String> = ids.iter().map(|b| (b + 49).to_string()).collect();
        let walkers: String = ids
            .iter()
            .map(|b| format!("{{1: {b}, 2: \"f15:walker\", 3: 1}}, "))
            .collect();
        let world = format!(
            "{{1: [{}], 2: {{}}, 3: [{{1: 1, 2: \"f15:ground\"}}, {walkers}{{1: 100, 2: \"{kind}\", 3: 1}}, \
             {{1: 101, 2: \"{kind}\", 3: 1}}, {{1: 200, 2: \"f15:pebble\", 3: 1}}], 4: []}}",
            souls.join(", ")
        );
        let (tree, rules) =
            Tree::load(&parse_world(&kinds, &world).expect("a world")).expect("loads");
        let pinned: Vec<&str> = rules.kinds.keys().map(String::as_str).collect();
        let header = header(id(1), &pinned);
        let next = tree.to_state().next;
        let corners = vec![
            [-5_000_000, 0, -5_000_000],
            [5_000_000, 0, -5_000_000],
            [5_000_000, 0, 5_000_000],
            [-5_000_000, 0, 5_000_000],
        ];
        let surface = Surface::new(
            id(1),
            vec![Piece {
                outline: vec![corners.clone()],
                vertices: corners,
                triangles: vec![[0, 2, 1], [0, 3, 2]],
                ground: crate::gaits::Ground::Dry,
            }],
        );
        let frame = Frame {
            node: id(1),
            slot: None,
        };
        let mut c = Controller::new();
        for (i, b) in ids.iter().map(|&b| id(b)).enumerate() {
            let x = i64::try_from(i).expect("few") * 500_000;
            let placed = surface
                .place(b, frame, Vec3::new(x, 0, 0), Quat::IDENTITY)
                .expect("placed");
            c.add(family(), placed).expect("added");
        }
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../replica/fixtures/moves");
        Bench {
            tree,
            rules,
            header,
            next,
            log: Vec::new(),
            entry: parsed,
            library: load(&dir).expect("the fixture moves"),
            mint: Minter::new(Scope([0xf1; 16])),
            c,
            due: DueList::new(),
            moves: Moves::new(),
            forms: Forms::new(),
            ground: BTreeMap::from([(id(1), surface)]),
            now: 0,
            asked: 0,
            slots: None,
        }
    }

    fn world(&mut self) -> (World<'_, Near, Near>, &mut Forms) {
        (
            World {
                tree: &self.tree,
                geometry: &Near,
                reach: &Near,
                controller: &mut self.c,
                due: &mut self.due,
                mint: &mut self.mint,
                moves: &mut self.moves,
                library: &self.library,
                seed: 1,
                places: self.slots.as_mut().map(|slots| super::Places {
                    slots,
                    floors: &self.ground,
                }),
            },
            &mut self.forms,
        )
    }

    /// The forms' entries reach the tree as one part (its checks), and each is handed back as logged.
    fn flush(&mut self) {
        let mut out = std::mem::take(&mut self.forms.out);
        if out.is_empty() {
            return;
        }
        for (e, s) in out.iter_mut().zip(self.next..) {
            e.envelope.sequence = s;
        }
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(self.header.hash().to_bytes())),
            (2, Value::Array(out.iter().map(Effect::to_value).collect())),
        ])))
        .expect("bytes");
        let part = Part::read(&bytes).expect("a part");
        self.tree
            .commit(&self.header, &part, &self.rules)
            .unwrap_or_else(|r| panic!("the part commits: {r:?}"));
        self.next += out.len() as u64;
        for e in &out {
            self.forms.logged(e);
        }
        self.log.extend(out);
    }

    fn tick(&mut self) {
        let (now, at) = (self.now, self.now + TICK);
        {
            let (mut w, forms) = self.world();
            forms.tick(&mut w, now);
        }
        let stepped = self.c.step(&self.ground, TICK, at);
        assert!(stepped.refused.is_empty(), "{:?}", stepped.refused);
        while let Some(t) = self.due.fire(at) {
            let (mut w, forms) = self.world();
            forms.fire(&mut w, &t);
        }
        self.now = at;
        self.flush();
    }

    /// Soul `s` on body `body` starts form `form` at `node` (with `other` as its thing argument); returns the run's
    /// first log entry's index.
    fn start(&mut self, s: Id, body: Id, node: Id, form: &str, other: Option<Id>) -> usize {
        self.asked += 1;
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(&self.asked.to_le_bytes());
        let intent = Intent {
            id: Id::new(Scope([0xf6; 16]), self.asked).expect("an id"),
            expiry: Micros::MAX / 2,
            actor: Actor::Soul(s),
            digest,
        };
        let args = other
            .map(|o| BTreeMap::from([("other".to_owned(), o)]))
            .unwrap_or_default();
        let steps = bind(&self.entry, form).expect("steps bind");
        let effects = bind_effects_with(&self.entry, form, &args).expect("effects bind");
        let now = self.now;
        let from = self.log.len();
        let (mut w, forms) = self.world();
        forms
            .start(
                &mut w,
                body,
                node,
                intent,
                steps,
                effects,
                Limits::default(),
                now,
            )
            .expect("started");
        self.flush();
        from
    }

    /// Runs every run to its end; the name the last one ended with.
    fn run(&mut self) -> String {
        while !self.forms.is_empty() {
            assert!(self.now < 60_000_000, "the runs end");
            self.tick();
        }
        let ended = self.forms.ended.pop().expect("a run ended");
        self.forms.ended.clear();
        ended.how.as_str().to_owned()
    }

    /// Soul `s` on body `body` asks form `form` at `node` the way the world binds an act ([`Forms::commit`]): its
    /// run's start (`Ok`), or its refusal's name.
    fn ask(&mut self, s: Id, body: Id, node: Id, form: &str) -> Result<(), &'static str> {
        self.asked += 1;
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(&self.asked.to_le_bytes());
        let intent = Intent {
            id: Id::new(Scope([0xf6; 16]), self.asked).expect("an id"),
            expiry: Micros::MAX / 2,
            actor: Actor::Soul(s),
            digest,
        };
        let (now, entry) = (self.now, self.entry.clone());
        let (mut w, forms) = self.world();
        let started = forms
            .commit(
                &mut w,
                &BTreeMap::new(),
                &|_| None,
                body,
                node,
                &entry,
                form,
                intent,
                Limits::default(),
                now,
            )
            .map(|_| ())
            .map_err(|r| r.name);
        self.flush();
        started
    }

    /// One form, run to its end: its ending's name.
    fn act(&mut self, s: Id, body: Id, node: Id, form: &str) -> String {
        self.start(s, body, node, form, None);
        self.run()
    }

    /// The links of type `ty` at `node` on the tree: (other end, owning end, audience), sorted.
    fn links(&self, node: Id, ty: &str) -> Vec<(Id, Id, Audience)> {
        let mut out: Vec<_> = self
            .tree
            .links_at(node)
            .iter()
            .filter(|e| self.tree.ty(e).as_str() == ty)
            .map(|e| {
                let (_, ends, owner, audience) = self.tree.link(e.link).expect("the link");
                let owning = match owner {
                    End::First => ends[0],
                    End::Second => ends[1],
                };
                (e.other, owning, audience)
            })
            .collect();
        out.sort();
        out
    }

    /// The other ends of the links of type `ty` at `node` on the tree, in joining order (their link ids rising).
    fn joined(&self, node: Id, ty: &str) -> Vec<Id> {
        let mut out: Vec<(Id, Id)> = self
            .tree
            .links_at(node)
            .iter()
            .filter(|e| self.tree.ty(e).as_str() == ty)
            .map(|e| (e.link, e.other))
            .collect();
        out.sort();
        out.into_iter().map(|(_, other)| other).collect()
    }

    /// Whether the log from entry `from` on writes a link or an unlink other than the forms' reservations.
    fn linked_since(&self, from: usize) -> bool {
        self.log[from..]
            .iter()
            .flat_map(Effect::changes)
            .any(|c| match &c.change {
                Change::Link { ty, .. } => ty.as_str() != super::RESERVES,
                _ => false,
            })
    }
}

#[test]
fn a1_link_and_unlink_commit_as_k5_links_between_the_actor_and_the_thing() {
    let mut b = Bench::new();
    let (rack, other_rack) = (id(100), id(101));
    // A link from the body: two bodies join one rack, each one link owned by the rack, seen by everyone.
    assert_eq!(b.act(soul(51), id(2), rack, "join"), "done");
    assert_eq!(b.act(soul(52), id(3), rack, "join"), "done");
    let everyone = Audience::Everyone;
    assert_eq!(
        b.links(rack, USER),
        vec![(id(2), rack, everyone), (id(3), rack, everyone)]
    );
    assert_eq!(b.links(id(2), USER), vec![(rack, rack, everyone)]);
    // A link from the Soul ends at the actor's Soul, not its body.
    assert_eq!(b.act(soul(51), id(2), rack, "join_soul"), "done");
    assert_eq!(b.links(rack, MEMBER), vec![(soul(51), rack, everyone)]);
    // Unlink from the actor takes down its own link alone. With none to take down it changes nothing, and its entry,
    // carrying the effect's key alone, commits.
    assert_eq!(b.act(soul(51), id(2), rack, "leave"), "done");
    assert_eq!(b.links(rack, USER), vec![(id(3), rack, everyone)]);
    assert_eq!(b.act(soul(51), id(2), rack, "leave"), "done");
    assert_eq!(b.act(soul(51), id(2), other_rack, "clear"), "done");
    assert_eq!(b.links(rack, USER), vec![(id(3), rack, everyone)]);
    assert_eq!(b.links(other_rack, USER), vec![]);
    // Unlink from all takes down every link of the type the rack owns, and no other type.
    assert_eq!(b.act(soul(51), id(2), rack, "join"), "done");
    assert_eq!(b.links(rack, USER).len(), 2);
    let from = b.log.len();
    assert_eq!(b.act(soul(51), id(2), rack, "clear"), "done");
    assert_eq!(b.links(rack, USER), vec![]);
    assert_eq!(b.links(rack, MEMBER), vec![(soul(51), rack, everyone)]);
    let unlinks = b.log[from..]
        .iter()
        .flat_map(Effect::changes)
        .filter(|c| matches!(c.change, Change::Unlink { .. }))
        .count();
    assert_eq!(unlinks, 3, "two links and the run's reservation");
}

#[test]
fn a1_a_form_that_fails_before_its_contact_links_nothing() {
    let mut b = Bench::new();
    let rack = id(100);
    // Left before the hand step's contact: the run ends `left` and writes no link.
    let from = b.start(soul(51), id(2), rack, "join_by_hand", None);
    let now = b.now;
    {
        let (mut w, forms) = b.world();
        forms.leave(&mut w, id(2), None, now).expect("left");
    }
    assert_eq!(b.run(), "left");
    assert!(
        !b.linked_since(from),
        "a run left before contact links nothing"
    );
    assert_eq!(b.links(rack, USER), vec![]);
    // Run to its contact, the same form links.
    assert_eq!(b.act(soul(51), id(2), rack, "join_by_hand"), "done");
    assert_eq!(b.links(rack, USER).len(), 1);
    // A link written with an effect that is refused is taken back with it: all of a run's effects or none.
    let from = b.start(soul(52), id(3), rack, "join_and_remove", Some(id(200)));
    assert_eq!(b.run(), "not-held");
    assert!(
        !b.linked_since(from),
        "a refused effect takes its link with it"
    );
    assert_eq!(b.links(rack, USER).len(), 1);
}

#[test]
fn a1_a_link_effect_binds_only_from_a_link_the_kind_declares_and_seen_by_everyone() {
    let refused = |effect: &str| {
        let text = ENTRY.replace(
            r#""effects": [{ "change": "link", "link": "user", "from": "actor", "event": "joined" }] },
    "join_soul""#,
            &format!(r#""effects": [{effect}] }},
    "join_soul""#),
        );
        assert_ne!(text, ENTRY);
        let entry = parse(&text).expect("JSON");
        bind_effects_with(&entry, "join", &BTreeMap::new())
            .expect_err("refused")
            .name
    };
    assert_eq!(
        refused(r#"{ "change": "link", "link": "nobody", "from": "actor" }"#),
        "link-unknown"
    );
    assert_eq!(
        refused(r#"{ "change": "link", "link": "user", "from": "all" }"#),
        "effect-malformed"
    );
    let private = ENTRY.replace(
        r#""from": "body", "most": 4, "audience": { "rule": "everyone" }"#,
        r#""from": "body", "most": 4, "audience": { "rule": "linked", "link": "user" }"#,
    );
    let entry = parse(&private).expect("JSON");
    assert_eq!(
        bind_effects_with(&entry, "join", &BTreeMap::new())
            .expect_err("refused")
            .name,
        "effect-not-built",
        "a link seen by its members needs its audience node (T8)"
    );
    assert!(bind_effects_with(&entry, "leave", &BTreeMap::new()).is_ok());
}

/// The rack given a seat and a swing's two forms, as content's swings write them: `swing` takes the seat then waits
/// 30 s, linking its swinger; `get_off` is the swinger's alone, a rise that unlinks it.
fn swing_entry() -> json::Value {
    let forms = r#""slots": { "place": { "admits": "body", "posture": "sit", "most": 1 } },
  "forms": {
    "swing": { "who": "anyone", "steps": [{ "step": "sit", "slot": "place" }, { "step": "wait", "us": 30000000 }],
      "effects": [{ "change": "link", "link": "user", "from": "actor", "event": "began" }] },
    "get_off": { "who": { "link": "user" }, "steps": [{ "step": "rise" }],
      "effects": [{ "change": "unlink", "link": "user", "from": "actor", "event": "got_off" }] },
    "kick": { "who": { "link": "user" }, "steps": [{ "step": "wait", "us": 1000000 }], "effects": [] },"#;
    let text = ENTRY.replacen(r#""forms": {"#, forms, 1);
    assert_ne!(text, ENTRY);
    parse(&text).expect("JSON")
}

impl Bench {
    /// The rack's seat (the chair fixture's place), its stand point where body 2 stands.
    fn sit_place(&mut self) {
        const CHAIR: &str = include_str!("../../../replica/fixtures/seats/chair.diag");
        let place = replica::moves::Place::from_value(
            &decode(&fixture_bytes(CHAIR).expect("bytes"))
                .expect("decodes")
                .value,
        )
        .expect("the chair's place");
        let at = |point| crate::slots::PlaceAt {
            thing: id(100),
            place: place.clone(),
            point,
            facing: Quat::IDENTITY,
            floor: id(1),
            more: Vec::new(),
            turns: Vec::new(),
        };
        let stand = at(Vec3::new(0, place.height, 0)).stand().expect("a stand");
        let mut slots = crate::slots::Slots::new();
        slots
            .add(at(Vec3::new(-stand.x, place.height, -stand.z)))
            .expect("a place");
        self.slots = Some(slots);
    }

    /// Soul 51 on body 2 asks for form `form` of the rack through who may ([`Forms::commit`]).
    fn commit(&mut self, form: &str) -> Result<super::Asked, replica::effects::Refusal> {
        self.asked += 1;
        let mut digest = [0; 32];
        digest[..8].copy_from_slice(&self.asked.to_le_bytes());
        let intent = Intent {
            id: Id::new(Scope([0xf6; 16]), self.asked).expect("an id"),
            expiry: Micros::MAX / 2,
            actor: Actor::Soul(soul(51)),
            digest,
        };
        let entry = self.entry.clone();
        let now = self.now;
        let (mut w, forms) = self.world();
        let asked = forms.commit(
            &mut w,
            &BTreeMap::new(),
            &|_| None,
            id(2),
            id(100),
            &entry,
            form,
            intent,
            Limits::default(),
            now,
        );
        self.flush();
        asked
    }

    fn until(&mut self, t: Micros) {
        while self.now < t {
            self.tick();
        }
    }
}

/// A swing's `get_off` asked before its seat is taken (on the way to it, or while sitting down) is the swinger-to-be's:
/// who may lets the body whose own swing run links it through, so the swing is not left running while its get_off is
/// refused `not-permitted` (Eden, 25 Nov). The get_off ends the swing and the body ends off it, unlinked.
#[test]
fn a_swings_get_off_before_its_seat_is_taken_ends_the_swing() {
    let mut b = Bench::new();
    b.entry = swing_entry();
    b.sit_place();
    assert!(matches!(b.commit("swing"), Ok(super::Asked::Started(_))));
    b.tick();
    assert_eq!(
        b.links(id(100), USER).len(),
        0,
        "not linked before the sit's contact"
    );
    // A form of the swinger's that is not its way off (a kick) is still theirs alone: refused, the swing goes on.
    let kick = b.commit("kick");
    assert_eq!(
        kick.map_err(|r| r.name),
        Err("not-permitted"),
        "only a way off"
    );
    assert!(b.forms.at(id(2)).is_some(), "the swing goes on");
    let off = b.commit("get_off");
    assert!(matches!(off, Ok(super::Asked::Started(_))), "{off:?}");
    assert_eq!(b.run(), "done", "got off");
    assert_eq!(b.links(id(100), USER), vec![], "unlinked");
    assert_eq!(b.forms.at(id(2)), None, "no swing left running");
}

/// E7 review: a seat taken and then only waited in (a swing) links its swinger at the seat's contact, not after the
/// wait, since the posture outlives the run. So 10 s into a 30 s swing the swinger may `get_off`; and a Soul whose
/// swing is left at 10 s stays linked, and may get off after.
#[test]
fn e7_a_swing_links_its_swinger_at_the_seat_so_get_off_works_mid_swing_or_after_a_leave() {
    for leave in [false, true] {
        let mut b = Bench::new();
        b.entry = swing_entry();
        b.sit_place();
        assert!(matches!(b.commit("swing"), Ok(super::Asked::Started(_))));
        b.until(10_000_000);
        assert_eq!(b.forms.at(id(2)), Some(1), "{leave}: in the swing's wait");
        assert_eq!(b.links(id(100), USER).len(), 1, "linked at the sit");
        if leave {
            let now = b.now;
            {
                let (mut w, forms) = b.world();
                forms.leave(&mut w, id(2), None, now).expect("left");
            }
            assert_eq!(b.run(), "left");
            assert_eq!(
                b.links(id(100), USER).len(),
                1,
                "a left swing keeps its link"
            );
        }
        let off = b.commit("get_off");
        println!("leave {leave}: get_off at {} µs: {off:?}", b.now);
        assert!(
            matches!(off, Ok(super::Asked::Started(_))),
            "{leave}: {off:?}"
        );
        assert_eq!(b.run(), "done", "{leave}: got off");
        assert_eq!(b.links(id(100), USER), vec![], "{leave}: unlinked");
    }
}

/// #6485's shared cases: the reference rules' turn cases (form-rules `cases/effects/turns.json`, a story circle whose
/// `pass` links the next member's turn), read from the live cases and done here, step by step, by the
/// world. After every step each of the circle's link types has the ends the reference's changes leave, in joining
/// order: so both readers give the same changes. The kind is data from the cases; no engine code names it.
#[test]
fn i6485_the_turn_passes_to_the_next_member_as_the_reference_cases_say() {
    let steps = circle_cases("effects/turns.json");
    assert!(steps >= 30, "{steps} steps");
}

/// #7943's shared cases (form-rules `cases/effects/held_link.json`): a member who joins the circle again keeps its one
/// link, the join done with no change, as the reference says; its leave takes that one down.
#[test]
fn i7943_a_link_already_held_is_kept_as_the_reference_cases_say() {
    let steps = circle_cases("effects/held_link.json");
    assert!(steps >= 5, "{steps} steps");
}

/// Runs the reference's story-circle cases in `file` (under form-rules `cases/`) on the bench, step by step: each step
/// done or refused as the reference says, each link type's ends after it as the reference's changes leave them, in
/// joining order. The number of steps run.
fn circle_cases(file: &str) -> usize {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join("packages/form-rules/cases");
    let read =
        |p: &Path| std::fs::read_to_string(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let entry = read(&root.join("kinds/test/story_circle.json"));
    let doc = parse(&read(&root.join(file))).expect("JSON");
    let kind = parse(&entry)
        .expect("JSON")
        .get("kind")
        .and_then(json::Value::str)
        .expect("a kind")
        .to_owned();
    let ns = &kind[..=kind.find(':').expect("a namespace")];
    let parsed = parse(&entry).expect("JSON");
    // A link's end is the body's Soul when the kind's link is from the Soul, else the body.
    let end_of = |link: &str, k: u64| {
        let from = parsed
            .get("links")
            .and_then(|l| l.get(link))
            .and_then(|l| l.get("from"))
            .and_then(json::Value::str);
        match from == Some("soul") {
            true => soul(k + 50),
            false => id(k + 1),
        }
    };
    let cases = doc.get("cases").and_then(json::Value::arr).expect("cases");
    assert!(!cases.is_empty());
    let mut steps = 0;
    for c in cases {
        let name = c.get("name").and_then(json::Value::str).expect("a name");
        let nodes = c
            .get("state")
            .and_then(|s| s.get("nodes"))
            .and_then(json::Value::obj)
            .expect("nodes");
        // Each body of the case, `b<k>`, is the bench's body k + 1 (its Soul k + 50); the circle is thing 100.
        let bodies = nodes
            .iter()
            .filter(|(_, n)| n.get("hands").is_some())
            .count() as u64;
        let mut b = Bench::with(&entry, bodies);
        let body = |s: &str| -> u64 {
            s.strip_prefix('b')
                .and_then(|k| k.parse().ok())
                .expect("a body b<k>")
        };
        let circle = id(100);
        // The ends of each link type the reference's changes leave, in joining order.
        let mut want: BTreeMap<String, Vec<Id>> = BTreeMap::new();
        for (k, step) in c
            .get("do")
            .and_then(json::Value::arr)
            .expect("steps")
            .iter()
            .enumerate()
        {
            let actor = body(
                step.get("actor")
                    .and_then(json::Value::str)
                    .expect("an actor"),
            );
            let form = step
                .get("act")
                .and_then(|a| a.get("form"))
                .and_then(json::Value::str)
                .expect("a form");
            let expect = step.get("expect").expect("an expectation");
            // A refusal is the world's too, with the reference's reason, and changes nothing.
            let ended = match expect.get("verdict").and_then(json::Value::str) {
                Some("yes") => "done",
                _ => expect
                    .get("reason")
                    .and_then(json::Value::str)
                    .expect("a refusal's reason"),
            };
            assert_eq!(
                b.act(soul(actor + 50), id(actor + 1), circle, form),
                ended,
                "{name} step {k}: {form}"
            );
            for ch in expect
                .get("changes")
                .and_then(json::Value::arr)
                .unwrap_or(&[])
            {
                let plain = ch
                    .get("link")
                    .and_then(json::Value::str)
                    .expect("a link change");
                let link = format!("{ns}{plain}");
                let end = end_of(
                    plain,
                    body(ch.get("end").and_then(json::Value::str).expect("an end")),
                );
                let ends = want.entry(link).or_default();
                match ch.get("change").and_then(json::Value::str) {
                    Some("link") => ends.push(end),
                    Some("unlink") => ends.retain(|e| *e != end),
                    other => panic!("{name} step {k}: a {other:?} change"),
                }
            }
            for (ty, ends) in &want {
                assert_eq!(
                    &b.joined(circle, ty),
                    ends,
                    "{name} step {k} ({form}): {ty}"
                );
            }
            steps += 1;
        }
    }
    steps
}

#[test]
fn i6485_a_next_link_binds_from_a_role_of_the_same_end_and_has_no_next_for_a_non_member() {
    let entry = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join("packages/form-rules/cases/kinds/test/story_circle.json"),
    )
    .expect("the cases' story circle");
    let bound =
        |text: &str| bind_effects_with(&parse(text).expect("JSON"), "pass", &BTreeMap::new());
    let ok = bound(&entry).expect("binds");
    assert!(
        matches!(&ok[1], skills::form_runner::Effect::Link { next: Some(r), .. } if r.as_str().ends_with(":member"))
    );
    let unknown = entry.replace(r#"{"next": "member"}"#, r#"{"next": "nobody"}"#);
    assert_eq!(bound(&unknown).expect_err("refused").name, "link-unknown");
    let other_end = entry.replace(
        r#""member": {"n": 1, "from": "soul""#,
        r#""member": {"n": 1, "from": "body""#,
    );
    assert_ne!(other_end, entry);
    assert_eq!(
        bound(&other_end).expect_err("refused").name,
        "effect-malformed"
    );
    let unlink_next = entry.replace(
        r#"{"change": "unlink", "link": "teller", "from": "actor", "event": "finished_a_story"}"#,
        r#"{"change": "unlink", "link": "teller", "from": {"next": "member"}, "event": "finished_a_story"}"#,
    );
    assert_ne!(unlink_next, entry);
    assert_eq!(
        bound(&unlink_next).expect_err("refused").name,
        "effect-malformed"
    );
    // In the world: a teller who is not a member has no next, and the pass is refused with its unlink.
    let mut b = Bench::with(&entry, 2);
    let circle = id(100);
    assert_eq!(b.act(soul(51), id(2), circle, "join"), "done");
    assert_eq!(b.act(soul(51), id(2), circle, "begin"), "done");
    assert_eq!(b.act(soul(51), id(2), circle, "leave"), "done");
    assert_eq!(b.joined(circle, "test:teller"), vec![]);
    assert_eq!(b.act(soul(52), id(3), circle, "join"), "done");
    assert_eq!(b.act(soul(52), id(3), circle, "begin"), "done");
    assert_eq!(b.act(soul(51), id(2), circle, "pass"), "not_linked");
    assert_eq!(b.joined(circle, "test:teller"), vec![soul(52)]);
}

/// #6485: a member whose agent goes away while it holds the turn holds up no round. The world takes it out as the
/// circle's own `leave` takes a member out ([`super::leave_links`], what `worldd`'s away rule writes): the turn goes to
/// the next member in joining order, the member link ends, and nothing else is written for it. The last one away
/// holding the turn only takes it down, and says so: the round is over. A member away off its turn is skipped.
#[test]
fn i6485_an_away_member_holding_the_turn_passes_it_on_and_the_last_ends_the_round() {
    let entry = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join("packages/form-rules/cases/kinds/test/story_circle.json"),
    )
    .expect("the cases' story circle");
    let leave = bind_effects_with(&parse(&entry).expect("JSON"), "leave", &BTreeMap::new())
        .expect("the leave binds");
    let mut b = Bench::with(&entry, 4);
    let circle = id(100);
    for k in [3, 1, 4, 2] {
        assert_eq!(b.act(soul(50 + k), id(1 + k), circle, "join"), "done");
    }
    assert_eq!(b.act(soul(51), id(2), circle, "begin"), "done");
    let away = |b: &mut Bench, k: u64| -> bool {
        let mut m = Minter::new(Scope([0xa5; 16]));
        let left = super::leave_links(
            &b.tree,
            circle,
            soul(50 + k),
            id(1 + k),
            &leave,
            &mut m,
            b.now,
            None,
        );
        assert_eq!(left.unpassed, None);
        let ended = left.ended;
        for (node, audience, body) in left.entries {
            b.forms.out.push(Effect {
                envelope: replica::effects::Envelope {
                    sequence: 0,
                    at: b.now,
                    cause: replica::effects::Cause::World,
                    actor: Actor::World,
                    audience,
                    node,
                },
                body,
                events: None,
                rest: replica::effects::Rest::new(),
            });
        }
        b.flush();
        ended
    };
    // The holder (joined second) goes away: the turn goes to the one who joined after it.
    assert!(!away(&mut b, 1));
    assert_eq!(b.joined(circle, "test:teller"), vec![soul(54)]);
    assert_eq!(
        b.joined(circle, "test:member"),
        vec![soul(53), soul(54), soul(52)]
    );
    // One away off its turn is only taken out; the turn stays where it is.
    assert!(!away(&mut b, 3));
    assert_eq!(b.joined(circle, "test:teller"), vec![soul(54)]);
    // The holder away again: the turn passes on, and the round goes on with the one left.
    assert!(!away(&mut b, 4));
    assert_eq!(b.joined(circle, "test:teller"), vec![soul(52)]);
    assert_eq!(b.act(soul(52), id(3), circle, "pass"), "done");
    assert_eq!(b.joined(circle, "test:teller"), vec![soul(52)]);
    // The last one away holding the turn: taken down, nobody to take it, the round over.
    assert!(away(&mut b, 2));
    assert_eq!(b.joined(circle, "test:teller"), vec![]);
    assert_eq!(b.joined(circle, "test:member"), vec![]);
    // A newcomer starts a new round.
    assert_eq!(b.act(soul(53), id(4), circle, "join"), "done");
    assert_eq!(b.act(soul(53), id(4), circle, "begin"), "done");
    assert_eq!(b.joined(circle, "test:teller"), vec![soul(53)]);
}

/// #7028: a pass the world cannot write for an away holder (no id left to mint the next holder's link) takes the turn
/// down only, never leaving it with the one who has gone: the round is over, the refusal is named, and a member's
/// `begin` starts a new round.
#[test]
fn i7028_an_away_holders_pass_that_cannot_be_written_takes_the_turn_down_and_names_why() {
    let entry = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join("packages/form-rules/cases/kinds/test/story_circle.json"),
    )
    .expect("the cases' story circle");
    let leave = bind_effects_with(&parse(&entry).expect("JSON"), "leave", &BTreeMap::new())
        .expect("the leave binds");
    let mut b = Bench::with(&entry, 3);
    let circle = id(100);
    for k in [1, 2, 3] {
        assert_eq!(b.act(soul(50 + k), id(1 + k), circle, "join"), "done");
    }
    assert_eq!(b.act(soul(51), id(2), circle, "begin"), "done");
    assert_eq!(b.joined(circle, "test:teller"), vec![soul(51)]);
    // Every counter given out: the next holder's link cannot be minted.
    let mut spent = Minter::at(Scope([0xa5; 16]), u64::MAX);
    assert!(spent.mint().is_err(), "the minter is spent");
    let left = super::leave_links(
        &b.tree,
        circle,
        soul(51),
        id(2),
        &leave,
        &mut spent,
        b.now,
        None,
    );
    assert_eq!(
        left.unpassed.as_ref().map(|r| r.name),
        Some("id-counter-exhausted")
    );
    assert!(left.ended, "the round is over");
    for (node, audience, body) in left.entries {
        b.forms.out.push(Effect {
            envelope: replica::effects::Envelope {
                sequence: 0,
                at: b.now,
                cause: replica::effects::Cause::World,
                actor: Actor::World,
                audience,
                node,
            },
            body,
            events: None,
            rest: replica::effects::Rest::new(),
        });
    }
    b.flush();
    // The turn is not stranded with the away member: nobody holds it, and it is out of the circle.
    assert_eq!(b.joined(circle, "test:teller"), vec![]);
    assert_eq!(b.joined(circle, "test:member"), vec![soul(52), soul(53)]);
    assert_eq!(b.act(soul(52), id(3), circle, "begin"), "done");
    assert_eq!(b.joined(circle, "test:teller"), vec![soul(52)]);
}

/// #8012: a member takes another free place at the same thing with one act, the new place's own join: Eden's toast
/// (a guest becomes its proposer), an activity that is not a dance. The guest's link is taken down in the same part
/// that writes the proposer's, so after every tick the body holds exactly one of the two places. A place another holds
/// is refused, nothing is written, and the asker keeps its own.
#[test]
fn i8012_a_member_takes_another_place_in_one_act_and_keeps_its_own_when_that_is_held() {
    let entry = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../..")
            .join("content/kinds/celebration/toast.json"),
    )
    .expect("the toast's entry");
    let mut b = Bench::with(&entry, 2);
    let (toast, guest, proposer) = (id(100), "eden:guest", "eden:proposer");
    assert_eq!(b.ask(soul(51), id(2), toast, "join_guest"), Ok(()));
    assert_eq!(b.run(), "done");
    assert_eq!(b.joined(toast, guest), vec![id(2)]);
    // The guest asks for the proposer's place: one act, and no leave of its own first.
    let was = b
        .tree
        .links_at(toast)
        .iter()
        .find(|e| b.tree.ty(e).as_str() == guest)
        .map(|e| e.link)
        .expect("the guest's link");
    let from = b.log.len();
    assert_eq!(b.ask(soul(51), id(2), toast, "join_proposer"), Ok(()));
    while !b.forms.is_empty() {
        assert!(b.now < 60_000_000, "the run ends");
        b.tick();
        let held = b.joined(toast, guest).len() + b.joined(toast, proposer).len();
        assert_eq!(held, 1, "one place at every tick, never none and never two");
    }
    assert_eq!(
        b.forms
            .ended
            .pop()
            .map(|e| e.how.as_str().to_owned())
            .as_deref(),
        Some("done")
    );
    assert_eq!(b.joined(toast, proposer), vec![id(2)]);
    assert_eq!(b.joined(toast, guest), vec![]);
    // The guest's link taken down and the proposer's written, in that order, by the one act.
    let changes: Vec<&str> = b.log[from..]
        .iter()
        .flat_map(Effect::changes)
        .filter_map(|c| match &c.change {
            Change::Link { ty, .. } if ty.as_str() == proposer => Some("link proposer"),
            Change::Unlink { link } if *link == was => Some("unlink guest"),
            _ => None,
        })
        .collect();
    assert_eq!(changes, vec!["unlink guest", "link proposer"]);
    // A second guest asks for the place the first now holds: refused, and still a guest.
    assert_eq!(b.ask(soul(52), id(3), toast, "join_guest"), Ok(()));
    assert_eq!(b.run(), "done");
    let from = b.log.len();
    let asked = b.ask(soul(52), id(3), toast, "join_proposer");
    let ended = match asked {
        Ok(()) => b.run(),
        Err(name) => name.to_owned(),
    };
    assert_ne!(ended, "done", "the proposer's place is held");
    assert!(!b.linked_since(from), "nothing written");
    assert_eq!(
        b.joined(toast, guest),
        vec![id(3)],
        "it keeps its own place"
    );
    assert_eq!(b.joined(toast, proposer), vec![id(2)]);
}

/// #8012: which form takes a place and which leaves one, read from the entry alone: the band's lead taken by a player
/// binds as the player's leave and the lead's join, the leave's effects first; a form only a role's holders send
/// (a turn begun in a story circle) takes no place, and nothing is changed.
#[test]
fn i8012_a_change_of_place_binds_as_the_held_places_leave_then_the_new_places_join() {
    let read = |path: &str| {
        parse(
            &std::fs::read_to_string(
                Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../..")
                    .join(path),
            )
            .expect("an entry"),
        )
        .expect("JSON")
    };
    let band = read("content/kinds/music/band.json");
    assert_eq!(
        skills::form_runner::role_taken(&band, "join_leader"),
        Some("leader")
    );
    assert_eq!(skills::form_runner::role_taken(&band, "leave_player"), None);
    assert_eq!(skills::form_runner::role_taken(&band, "count_in"), None);
    assert_eq!(
        skills::form_runner::role_leave(&band, "player"),
        Some("leave_player")
    );
    let place = skills::form_runner::Args::from([(
        "place".to_owned(),
        skills::form_runner::Arg::Name("at_the_stand".to_owned()),
    )]);
    let mut steps =
        skills::form_runner::bind_with(&band, "join_leader", &place).expect("steps bind");
    let walk = steps.len();
    let mut effects =
        skills::form_runner::bind_effects_args(&band, "join_leader", &place).expect("effects bind");
    skills::form_runner::change_place(&band, "leave_player", &mut steps, &mut effects)
        .expect("a change of place binds");
    assert_eq!(
        steps.len(),
        walk,
        "a player stands where it is: nothing to step out of"
    );
    let links: Vec<(&str, &str)> = effects
        .iter()
        .filter_map(|e| match e {
            skills::form_runner::Effect::Unlink { ty, .. } => Some(("unlink", ty.as_str())),
            skills::form_runner::Effect::Link { ty, .. } => Some(("link", ty.as_str())),
            _ => None,
        })
        .collect();
    assert_eq!(
        links,
        vec![("unlink", "eden:player"), ("link", "eden:leader")]
    );
    let circle = read("packages/form-rules/cases/kinds/test/story_circle.json");
    assert_eq!(skills::form_runner::role_taken(&circle, "begin"), None);
    assert_eq!(
        skills::form_runner::role_taken(&circle, "join"),
        Some("member")
    );
}
