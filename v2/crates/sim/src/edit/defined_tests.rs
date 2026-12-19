//! A creator's own kinds (#3697): a definition is a `souls:kind` node at the root holding its canonical record; a thing
//! of the kind is placed by its full name; a replica replaying the log learns the kind from it; and each check at
//! commit refuses by name (`kind.invalid`, `kind.too-large`, `kind.collision`, `kind.namespace`, `kind.in-use`,
//! `kind.field-reserved`).

use super::*;
use replica::edit::{Edit, Op, Ref, Spot, World, check};
use replica::effects::{Actor, FIXTURE_HEADER, Header, fixture_bytes};
use replica::kinds::defined;
use replica::pose::{Quat, Support, Vec3};
use replica::world_model::Kind;

const BIRDBATH: &str = r##"{"format":"souls-entry/1","kind":"gene:birdbath","owner":"thing",
  "geometry":{"bounds_mm":[1000,1200,1000],"parts":[{"kind":"cyl","at":[0,400,0],"r":180,"h":800,"color":"#bbbbbb"}]},
  "text":{"name":"birdbath"}}"##;

fn spot() -> Spot {
    Spot {
        slot: None,
        position: Vec3::new(0, 0, 0),
        orientation: Quat::IDENTITY,
        support: Support::None,
    }
}

fn pinned(header: &Header, plain: &str) -> Name {
    header
        .kinds
        .iter()
        .find(|k| k.as_str().split('@').next() == Some(plain))
        .expect("a pinned kind")
        .clone()
}

struct W {
    bytes: Vec<u8>,
    header: Header,
    world: World,
    root: Id,
    room: Id,
    live: Replica,
    minter: Minter,
    intents: Minter,
    parts: Vec<Arc<Part>>,
    at: Micros,
    history: undo::History,
}

impl W {
    fn new() -> W {
        let bytes = fixture_bytes(FIXTURE_HEADER).expect("bytes");
        let header = Header::read(&bytes).expect("a header");
        let kind = |owner: &str, children: &[&str]| Kind {
            owner: owner.to_owned(),
            children: children.iter().map(|s| (*s).to_owned()).collect(),
            slots: BTreeMap::new(),
            hands: None,
            fields: Default::default(),
        };
        let kinds = BTreeMap::from([
            (
                pinned(&header, "souls:place").as_str().to_owned(),
                kind("place", &["souls:room"]),
            ),
            (
                pinned(&header, "souls:room").as_str().to_owned(),
                kind("place", &["thing"]),
            ),
        ]);
        let mut minter = Minter::new(header.lineage);
        let root = minter.mint().expect("an id");
        let mut w = W {
            live: Replica::start(&bytes).expect("a replica"),
            bytes,
            world: World {
                creator: Id::new(Scope([0xc0; 16]), 1).expect("an id"),
                kinds,
            },
            header,
            root,
            room: root,
            minter,
            intents: Minter::new(Scope([0x11; 16])),
            parts: Vec::new(),
            at: 0,
            history: undo::History::default(),
        };
        let room = pinned(&w.header, "souls:room");
        w.room = w
            .edit(vec![place(0, &room, Ref::Node(root), BTreeMap::new())])
            .expect("a room")[&0];
        w
    }

    fn edit(&mut self, ops: Vec<Op>) -> Result<BTreeMap<u64, Id>, Refused> {
        let edit = Edit {
            intent: self.intents.mint().expect("an id"),
            actor: Actor::Creator(self.world.creator),
            planned: self.live.version(),
            ops,
            claim: None,
        };
        let copy = self.live.frozen();
        let checked = check(edit, &copy, &self.world)?;
        let planned = plan(checked, &copy, None)?;
        self.at += 1_000;
        let c = self.history.edit(
            &mut self.live,
            &mut self.minter,
            &planned,
            &[],
            self.at,
            None,
        )?;
        self.parts.push(c.part);
        Ok(c.names)
    }

    fn define(&mut self, name: u64, record: &str) -> Result<(Id, String), Refused> {
        let names = self.edit(vec![define_op(name, self.root, record)])?;
        let id = names[&name];
        let full = self
            .live
            .tree()
            .handle(id)
            .and_then(|h| self.live.tree().node(h))
            .and_then(|n| defined::named(n.fields()).map(str::to_owned))
            .expect("a full name");
        Ok((id, full))
    }

    fn code(&mut self, ops: Vec<Op>) -> &'static str {
        self.edit(ops).expect_err("refused").name
    }
}

fn place(name: u64, kind: &Name, parent: Ref, fields: BTreeMap<u64, Value>) -> Op {
    Op::Place {
        name,
        kind: kind.clone(),
        parent,
        at: spot(),
        audience: Audience::Everyone,
        fields,
    }
}

fn define_op(name: u64, root: Id, record: &str) -> Op {
    place(
        name,
        &Name::new(&defined::kind().0).expect("a name"),
        Ref::Node(root),
        BTreeMap::from([(defined::ENTRY, Value::Bytes(record.as_bytes().to_vec()))]),
    )
}

fn full(name: &str) -> Name {
    Name::new(name).expect("a name")
}

#[test]
fn a_defined_kind_is_placed_and_a_replica_learns_it_from_the_log() {
    let mut w = W::new();
    let (node, name) = w.define(1, BIRDBATH).expect("defined");
    assert!(name.starts_with("gene:birdbath@1220"), "{name}");
    // The record is kept canonical: keys in order, no spaces, so the same definition is the same bytes.
    let tree = w.live.tree();
    let kept = tree.node(tree.handle(node).expect("live")).expect("a node");
    let Some(Value::Bytes(b)) = kept.fields().get(&defined::ENTRY) else {
        panic!("the record is kept as bytes")
    };
    let text = String::from_utf8(b.clone()).expect("utf-8");
    assert!(text.starts_with(
        r#"{"format":"souls-entry/1","geometry":{"bounds_mm":[1000,1200,1000],"parts""#
    ));
    assert_eq!(name, defined::full_name("gene:birdbath", b));
    // A thing of it on the room, then a viewer's replica replays every part to the same state.
    let room = w.room;
    let bath = w
        .edit(vec![place(
            1,
            &full(&name),
            Ref::Node(room),
            BTreeMap::new(),
        )])
        .expect("placed")[&1];
    // It stands as its kind's bounds say: the walk outline, 1000 x 1200 x 1000 mm, in the solids walkers go round.
    let t = w.live.tree();
    let u = Value::Uint;
    assert_eq!(
        t.node(t.handle(bath).expect("live"))
            .expect("a node")
            .fields()
            .get(&12),
        Some(&Value::Array(vec![Value::Array(vec![
            u(0),
            u(0),
            u(500),
            u(500),
            u(0),
            u(0),
            u(1200)
        ])]))
    );
    let mut viewer = Replica::start(&w.bytes).expect("a replica");
    for p in &w.parts {
        viewer
            .apply(p)
            .expect("a viewer applies a creator's kind from the log");
    }
    let state = |r: &Replica| replica::hash::state_hash(r.tree()).expect("a hash");
    assert_eq!(state(&viewer), state(&w.live));
    let t = viewer.tree();
    assert_eq!(
        t.node(t.handle(bath).expect("live"))
            .expect("a node")
            .kind()
            .as_str(),
        name
    );
}

#[test]
fn a_changed_definition_is_a_new_revision_and_old_things_keep_theirs() {
    let mut w = W::new();
    let (_, one) = w.define(1, BIRDBATH).expect("defined");
    let room = w.room;
    let old = w
        .edit(vec![place(
            1,
            &full(&one),
            Ref::Node(room),
            BTreeMap::new(),
        )])
        .expect("placed")[&1];
    let (_, two) = w
        .define(2, &BIRDBATH.replace("[1000,1200,1000]", "[1100,1200,1100]"))
        .expect("a second revision");
    assert_ne!(one, two);
    assert_eq!(one.split('@').next(), two.split('@').next());
    let t = w.live.tree();
    assert_eq!(
        t.node(t.handle(old).expect("live"))
            .expect("a node")
            .kind()
            .as_str(),
        one
    );
}

#[test]
fn define_and_place_in_one_batch_in_that_order() {
    let mut w = W::new();
    let copy = w.live.frozen();
    let edit = Edit {
        intent: w.intents.mint().expect("an id"),
        actor: Actor::Creator(w.world.creator),
        planned: w.live.version(),
        ops: vec![define_op(1, w.root, BIRDBATH)],
        claim: None,
    };
    let name = match &check(edit, &copy, &w.world).expect("checked").edit.ops[0] {
        Op::Place { fields, .. } => defined::named(fields).expect("named").to_owned(),
        _ => unreachable!(),
    };
    let (root, room) = (w.root, w.room);
    let thing = place(2, &full(&name), Ref::Node(room), BTreeMap::new());
    assert_eq!(
        w.code(vec![thing.clone(), define_op(1, root, BIRDBATH)]),
        "edit.kind-unknown"
    );
    let names = w
        .edit(vec![define_op(1, root, BIRDBATH), thing])
        .expect("both");
    assert_eq!(names.len(), 2);
}

#[test]
fn each_check_at_commit_refuses_by_name() {
    let mut w = W::new();
    let root = w.root;
    // kind.invalid: not a record, not the format, a section a creator's kind cannot hold, a role the format refuses,
    // a fraction, a bad state.
    for bad in [
        "not json",
        r#"{"format":"souls-entry/2","kind":"gene:x","owner":"thing"}"#,
        r#"{"format":"souls-entry/1","kind":"gene:x","owner":"thing","stock":{}}"#,
        r#"{"format":"souls-entry/1","kind":"gene:x","owner":"thing","roles":{"host":{"need":"always"}}}"#,
        r#"{"format":"souls-entry/1","kind":"gene:x","owner":"thing","geometry":{"bounds_mm":[0.5,1,1]}}"#,
        r#"{"format":"souls-entry/1","kind":"gene:x","owner":"thing","state":{"on":{"n":28,"type":"nonsense"}}}"#,
        r#"{"format":"souls-entry/1","kind":"x","owner":"thing"}"#,
    ] {
        assert_eq!(
            w.code(vec![define_op(1, root, bad)]),
            "kind.invalid",
            "{bad}"
        );
    }
    // Not at the root.
    let room = w.room;
    let mut misplaced = define_op(1, root, BIRDBATH);
    if let Op::Place { parent, .. } = &mut misplaced {
        *parent = Ref::Node(room);
    }
    assert_eq!(w.code(vec![misplaced]), "kind.invalid");
    // kind.too-large.
    let big = BIRDBATH.replace("birdbath\"}", &format!("{}\"}}", "b".repeat(70_000)));
    assert_eq!(w.code(vec![define_op(1, root, &big)]), "kind.too-large");
    // kind.namespace: the engine's, the boot content's and every boot kind's namespace.
    for ns in ["souls", "eden"] {
        let r = BIRDBATH.replace("gene:", &format!("{ns}:"));
        assert_eq!(
            w.code(vec![define_op(1, root, &r)]),
            "kind.namespace",
            "{ns}"
        );
    }
    // kind.field-reserved: a state field numbered like one the engine keeps on things (the marks, a tint), or like one
    // of the import's (27 names the entry a thing borrows), or past a u64.
    for n in [
        "143",
        "144",
        "145",
        "27",
        "1",
        "0",
        "-1",
        "18446744073709551643",
    ] {
        let r = format!(
            r#"{{"format":"souls-entry/1","kind":"gene:x","owner":"thing","state":{{"hue":{{"n":{n},"type":"int","default":0}}}}}}"#
        );
        assert_eq!(
            w.code(vec![define_op(1, root, &r)]),
            "kind.field-reserved",
            "{n}"
        );
    }
    // kind.collision: the same full name again.
    let (def, name) = w.define(1, BIRDBATH).expect("defined");
    assert_eq!(w.code(vec![define_op(1, root, BIRDBATH)]), "kind.collision");
    // The same definition in another key order is the same bytes, so the same name.
    let reordered = r##"{"owner":"thing","kind":"gene:birdbath","format":"souls-entry/1",
      "text":{"name":"birdbath"},"geometry":{"parts":[{"h":800,"r":180,"at":[0,400,0],"kind":"cyl","color":"#bbbbbb"}],"bounds_mm":[1000,1200,1000]}}"##;
    assert_eq!(
        w.code(vec![define_op(1, root, reordered)]),
        "kind.collision"
    );
    // A definition never changes in place.
    assert_eq!(
        w.code(vec![Op::Set {
            node: Ref::Node(def),
            field: defined::ENTRY,
            to: Value::Bytes(b"{}".to_vec()),
        }]),
        "kind.invalid"
    );
    // kind.in-use: removing it while a thing is of it; removing both at once is fine.
    let bath = w
        .edit(vec![place(
            1,
            &full(&name),
            Ref::Node(room),
            BTreeMap::new(),
        )])
        .expect("placed")[&1];
    assert_eq!(
        w.code(vec![Op::Remove {
            node: Ref::Node(def)
        }]),
        "kind.in-use"
    );
    w.edit(vec![
        Op::Remove {
            node: Ref::Node(bath),
        },
        Op::Remove {
            node: Ref::Node(def),
        },
    ])
    .expect("removed together");
    // Gone, it is no longer pinned.
    assert_eq!(
        w.code(vec![place(
            1,
            &full(&name),
            Ref::Node(room),
            BTreeMap::new()
        )]),
        "edit.kind-unknown"
    );
}

/// A record whose `tray` slot admits `admits` (a JSON list's items) and whose `sprout` form creates `makes` into it and
/// starts `leaf` by timer after `after_us`; `leaf` starts `sprout` again after `back_us`, or nothing when `None`.
fn pod(admits: &str, makes: &str, after_us: u64, back_us: Option<u64>) -> String {
    let leaf = back_us.map_or(String::new(), |us| {
        format!(r#"{{"change":"timer","form":"sprout","after_us":{us}}}"#)
    });
    format!(
        r#"{{"format":"souls-entry/1","kind":"gene:pod","owner":"thing",
  "slots":{{"tray":{{"kinds":[{admits}],"at_mm":[0,300,0]}}}},
  "forms":{{"sprout":{{"who":"anyone","effects":[
    {{"change":"create","kind":"{makes}","into":"tray"}},
    {{"change":"timer","form":"leaf","after_us":{after_us}}}]}},
   "leaf":{{"who":"anyone","effects":[{leaf}]}}}}}}"#
    )
}

/// The review's blockers (#3697): a form's effects the world would refuse every time are refused at define
/// (`kind.effects`), huge bounds are `kind.too-large` (never an overflow later), a definition is for everyone
/// (`kind.audience`), and a kind another definition's form creates is `kind.in-use`.
#[test]
fn review_blockers_are_refused_at_define_by_name() {
    let mut w = W::new();
    let root = w.root;
    // kind.too-large: bounds past the world's scale, which the ground's µm arithmetic would overflow.
    let huge = BIRDBATH.replace("[1000,1200,1000]", "[20000000000000000,2000,400]");
    assert_eq!(w.code(vec![define_op(1, root, &huge)]), "kind.too-large");
    // kind.audience: a definition every copy must apply is for everyone.
    let mut private = define_op(1, root, BIRDBATH);
    if let Op::Place { audience, .. } = &mut private {
        *audience = Audience::Of(root);
    }
    assert_eq!(w.code(vec![private]), "kind.audience");
    // kind.effects: a create of a kind the world neither pins nor defines (by its full name) ...
    // The seed is carried (a grip): low and carried, it has no solids, so a form may make it into a slot (#5916).
    let (seed_def, seed) = w
        .define(
            1,
            &BIRDBATH
                .replace("birdbath", "seed")
                .replace("[1000,1200,1000]", "[100,100,100]")
                .replace(
                    r#""text":"#,
                    r#""points":{"grip":{"role":"grip","at_mm":[0,50,0]}},"text":"#,
                ),
        )
        .expect("a seed, carried and too low to have solids");
    let day = 86_400_000_000;
    for makes in ["eden:apple@1220aa", "gene:typo", "gene:seed"] {
        let r = pod("\"gene:seed\"", makes, day, None);
        let no = w.edit(vec![define_op(1, root, &r)]).expect_err("refused");
        assert_eq!(no.name, "kind.effects", "{makes}: {}", no.detail);
    }
    // ... into a slot that does not admit it ...
    let r = pod("", &seed, day, None);
    assert_eq!(w.code(vec![define_op(1, root, &r)]), "kind.effects");
    // ... and forms that start each other by timer sooner than a tick, in a ring.
    let r = pod("\"gene:seed\"", &seed, 1, Some(1));
    assert_eq!(w.code(vec![define_op(1, root, &r)]), "kind.effects");
    // A quick timer that is no ring, or a ring that takes a day, with a create the slot admits, are fine.
    let r = pod("\"gene:seed\"", &seed, 1, Some(day));
    let (pod_def, _) = w
        .define(1, &r)
        .expect("a pod whose forms the world can run");
    // kind.in-use: the seed's kind is still made by the pod's form; removing both at once is fine.
    assert_eq!(
        w.code(vec![Op::Remove {
            node: Ref::Node(seed_def)
        }]),
        "kind.in-use"
    );
    w.edit(vec![
        Op::Remove {
            node: Ref::Node(pod_def),
        },
        Op::Remove {
            node: Ref::Node(seed_def),
        },
    ])
    .expect("removed together");
}

/// #3697 re-review: a made thing is not judged for what it would bury, so a form that would make a thing with solids
/// into a slot (where a Soul may stand, fixed geometry once the slot has a point) is refused at define,
/// `kind.effects`; the same thing made into a hand defines, and keeps its solids for when it is set down and judged.
#[test]
fn a_form_that_would_make_a_thing_with_solids_into_a_slot_is_refused() {
    let mut w = W::new();
    let root = w.root;
    let (_, birdbath) = w.define(1, BIRDBATH).expect("a birdbath, 1.2 m tall");
    let day = 86_400_000_000;
    let into_slot = pod("\"gene:birdbath\"", &birdbath, day, None);
    let no = w
        .edit(vec![define_op(1, root, &into_slot)])
        .expect_err("refused");
    println!("a pod that makes a birdbath into its tray: {}", no.detail);
    assert_eq!(no.name, "kind.effects", "{}", no.detail);
    assert!(no.detail.contains("made only into a hand"), "{}", no.detail);
    let into_hand = into_slot.replace(r#""into":"tray""#, r#""into":"actor_hand""#);
    w.define(1, &into_hand)
        .expect("made into a hand, it defines");
    let made = crate::forms::amounts::made_fields(w.live.tree(), &full(&birdbath));
    assert!(made.contains_key(&12), "a made birdbath keeps its solids");
}

/// A chain of forms, each starting the next by many 1 µs timers (#3697 re-review): with no ring, the ring search
/// keeps the soonest timer per pair of forms and stays polynomial, so the record defines at once; the same chain
/// closed into a ring under a tick is still `kind.effects`.
fn chain(forms: usize, timers: usize, ring: bool) -> String {
    let form = |i: usize| {
        let next = if i + 1 < forms {
            Some(i + 1)
        } else {
            ring.then_some(0)
        };
        let effects = next.map_or(String::new(), |n| {
            vec![format!(r#"{{"change":"timer","form":"f{n}","after_us":1}}"#); timers].join(",")
        });
        format!(r#""f{i}":{{"who":"anyone","effects":[{effects}]}}"#)
    };
    let forms = (0..forms).map(form).collect::<Vec<_>>().join(",");
    format!(
        r#"{{"format":"souls-entry/1","kind":"gene:chain","owner":"thing","forms":{{{forms}}}}}"#
    )
}

#[test]
fn a_long_chain_of_quick_timers_with_no_ring_is_checked_fast() {
    let mut w = W::new();
    let root = w.root;
    // 30^9 paths for the old search, which never finished; the soonest per pair checks 10 forms at once.
    w.define(1, &chain(10, 30, false))
        .expect("a ring-free chain of quick timers");
    assert_eq!(
        w.code(vec![define_op(2, root, &chain(10, 30, true))]),
        "kind.effects"
    );
}

/// `kind.in-use` holds at commit (#3697 review): a thing of the kind made after the removal was checked (as a Soul's
/// form makes one) refuses it on the live copy, which the read set alone would not.
#[test]
fn a_thing_made_after_the_check_still_refuses_the_removal() {
    let mut w = W::new();
    let (def, name) = w.define(1, BIRDBATH).expect("defined");
    let copy = w.live.frozen();
    let removal = Edit {
        intent: w.intents.mint().expect("an id"),
        actor: Actor::Creator(w.world.creator),
        planned: w.live.version(),
        ops: vec![Op::Remove {
            node: Ref::Node(def),
        }],
        claim: None,
    };
    let checked = check(removal, &copy, &w.world).expect("nothing uses it yet");
    let room = w.room;
    w.edit(vec![place(
        1,
        &full(&name),
        Ref::Node(room),
        BTreeMap::new(),
    )])
    .expect("placed meanwhile");
    assert_eq!(
        replica::edit::confirm(&w.live, &checked)
            .expect_err("in use now")
            .name,
        "kind.in-use"
    );
}

/// #3697 review: a thing a creator's form makes stands as its kind's bounds say, as a placed one does (field 12, the
/// solids walkers go round and the safety rule judges); a boot kind's made thing starts with no fields, as before.
#[test]
fn a_made_thing_of_a_creators_kind_has_its_solids() {
    let mut w = W::new();
    let (_, name) = w.define(1, BIRDBATH).expect("defined");
    let made = crate::forms::amounts::made_fields(w.live.tree(), &full(&name));
    let record = defined::read(BIRDBATH.as_bytes(), &|_| false).expect("a record");
    assert_eq!(
        made.get(&12),
        defined::solids_of(&record.entry).as_ref(),
        "the record's solids"
    );
    assert!(made.contains_key(&12));
    let room = pinned(&w.header, "souls:room");
    assert!(crate::forms::amounts::made_fields(w.live.tree(), &room).is_empty());
}

/// #3697 re-review: an undo or a redo that would remove a creator's definition while a thing of its kind is left (one
/// a Soul's form made since, outside the creator's batches) is refused `kind.in-use`, as an edit's removal is: in the
/// preview the checker plans on and at the tick. Without a thing left, the same undo goes through.
#[test]
fn an_undo_or_redo_that_removes_a_kind_a_thing_still_has_is_refused() {
    let mut w = W::new();
    let (def, name) = w.define(1, BIRDBATH).expect("defined");
    let removal = vec![Op::Remove {
        node: Ref::Node(def),
    }];
    w.edit(removal).expect("removed, nothing uses it");
    let creator = Actor::Creator(w.world.creator);
    let next = |w: &mut W| {
        w.at += 1_000;
        w.at
    };
    let at = next(&mut w);
    w.history
        .undo(&mut w.live, &w.world, creator, at, &mut |_, _| Ok(()))
        .expect("the removal undone, the definition back");
    // A thing of the kind made outside the history, as a Soul's form makes one.
    let history = std::mem::take(&mut w.history);
    let room = w.room;
    let thing = w
        .edit(vec![place(
            1,
            &full(&name),
            Ref::Node(room),
            BTreeMap::new(),
        )])
        .expect("a birdbath made")[&1];
    w.history = history;
    let at = next(&mut w);
    let preview = w
        .history
        .preview(true, &w.live, &w.world, creator, at)
        .expect_err("refused");
    println!("redo of the removal while {thing:?} is a birdbath: {preview:?}");
    assert_eq!(preview.name, "kind.in-use");
    let redo = w
        .history
        .redo(&mut w.live, &w.world, creator, at, &mut |_, _| Ok(()))
        .expect_err("refused at the tick");
    assert_eq!(redo.name, "kind.in-use");
    // Undo, past the redo: the definition's own batch, which would remove it from under the birdbath.
    let undo = w
        .history
        .undo(&mut w.live, &w.world, creator, at, &mut |_, _| Ok(()))
        .expect_err("refused");
    println!("undo of the definition while {thing:?} is a birdbath: {undo:?}");
    assert_eq!(undo.name, "kind.in-use");
    assert!(w.live.tree().handle(def).is_some(), "the definition stays");
    // With the thing gone (outside the history again), the undo goes through.
    let history = std::mem::take(&mut w.history);
    w.edit(vec![Op::Remove {
        node: Ref::Node(thing),
    }])
    .expect("the birdbath removed");
    w.history = history;
    let at = next(&mut w);
    w.history
        .undo(&mut w.live, &w.world, creator, at, &mut |_, _| Ok(()))
        .expect("nothing has the kind now");
    assert!(w.live.tree().handle(def).is_none(), "the definition undone");
}

/// #3697 round 3: a form's put (and a reparent into a slot, which binds to the same put) of a creator's thing with
/// solids into a slot its holder gives a point would make it fixed geometry no one judged, so a Soul could be buried
/// by a thing made into its hand and then put away. It is refused `solid-into-slot` by name; into a slot with no
/// point (carried, never ground) the put goes through.
#[test]
fn a_form_cannot_put_a_creators_solid_thing_into_a_slot_with_a_point() {
    use crate::forms::amounts::{Cx, View};
    use skills::form_runner::{Effect as Bound, Of};
    let mut w = W::new();
    let (_, birdbath) = w.define(1, BIRDBATH).expect("a birdbath, 1.2 m tall");
    let bay = r#"{"format":"souls-entry/1","kind":"gene:bay","owner":"thing",
  "slots":{"bay":{"kinds":["gene:birdbath"],"at_mm":[0,0,600]}},
  "forms":{"make":{"who":"anyone","effects":[{"change":"create","kind":"BIRDBATH","into":"actor_hand"}]}}}"#
        .replace("BIRDBATH", &birdbath);
    let (_, bay) = w
        .define(2, &bay)
        .expect("a bay whose form makes a birdbath into a hand");
    let room = w.room;
    // The bay with a point for its slot (a Soul may stand there), one without, and a birdbath standing in for the
    // one the bay's form made into the Soul's hand (the room stands in for that Soul's body).
    let point = Value::Array(vec![Value::Array(
        [1u64, 0, 0, 600].map(Value::Uint).to_vec(),
    )]);
    let names = w
        .edit(vec![
            place(
                1,
                &full(&bay),
                Ref::Node(room),
                BTreeMap::from([(13, point)]),
            ),
            place(2, &full(&bay), Ref::Node(room), BTreeMap::new()),
            place(3, &full(&birdbath), Ref::Node(room), BTreeMap::new()),
        ])
        .expect("placed");
    let (fixed, carried, thing) = (names[&1], names[&2], names[&3]);
    let limits = crate::forms::amounts::Limits::default();
    let mut minter = Minter::new(Scope([0x3a; 16]));
    let put = |node: Id, minter: &mut Minter| {
        let cx = Cx {
            view: View {
                tree: w.live.tree(),
                out: &[],
            },
            limits: &limits,
            defs: &Default::default(),
            header: Some(&w.header),
            body: room,
            soul: room,
            hands: &[],
            controller: &crate::controller::Controller::new(),
            node,
            reserved: &[],
            used: &[],
            now: 0,
            stocks: &crate::forms::Stocks::new(),
            timed: &Default::default(),
            within_reach: &|_| None,
            body_place: &|_, _| false,
            kinds: &BTreeMap::new(),
        };
        cx.entries(
            minter,
            &Bound::Put {
                what: Of::Node(thing),
                slot: 1,
                on: None,
            },
        )
    };
    let no = put(fixed, &mut minter).expect_err("refused");
    println!("put the birdbath into the bay's pointed slot: {no:?}");
    assert_eq!(no.name, "solid-into-slot", "{}", no.detail);
    put(carried, &mut minter).expect("into a slot with no point, it is carried");
}

/// #5983: whether a thing of a creator's kind can be carried is read from the kind's own record at each cut, never
/// from a field on the thing: a low wide box of a kind with a grip point is loose (never a top a body stands on,
/// `ground::scene::box_tops`), placed or made by a form, where a fixed kind's box the same size is not.
#[test]
fn a_creators_load_is_never_a_top_placed_or_made() {
    let mut w = W::new();
    let sheets = |kind: &str, grip: bool| {
        format!(
            r#"{{"format":"souls-entry/1","kind":"gene:{kind}","owner":"thing",
              "geometry":{{"bounds_mm":[1200,100,2400],"solids_mm":[[0,0,600,1200,0,0,100]]}}{}}}"#,
            if grip {
                r#","points":{"grip":{"role":"grip","at_mm":[0,100,0]}}"#
            } else {
                ""
            }
        )
    };
    let (_, load) = w.define(1, &sheets("sheets", true)).expect("defined");
    let (_, fixed) = w.define(2, &sheets("deck", false)).expect("defined");
    let room = w.room;
    let made = crate::forms::amounts::made_fields(w.live.tree(), &full(&load));
    assert!(made.contains_key(&12), "a made load has its box");
    let names = w
        .edit(vec![
            place(1, &full(&load), Ref::Node(room), BTreeMap::new()),
            place(2, &full(&load), Ref::Node(room), made),
            place(3, &full(&fixed), Ref::Node(room), BTreeMap::new()),
        ])
        .expect("placed");
    // Each thing's boxes as the ground reads them where it stands (a room has no ground of its own to cut).
    let tree = w.live.tree();
    let at = tree.handle(room).expect("the room");
    let loose: Vec<bool> = [1, 2, 3]
        .iter()
        .flat_map(|k| {
            let thing = tree.handle(names[k]).expect("placed");
            crate::ground::scene::Scene::of_child(tree, at, thing, None)
                .expect("its part")
                .solids
        })
        .map(|s| s.loose)
        .collect();
    assert_eq!(
        loose,
        vec![true, true, false],
        "a box each: the placed and the made load loose, the deck not"
    );
}

/// A creator's kind with a timed field: a fountain whose `level` (field 28) holds 2,000,000 and runs down 10 a second.
const FOUNTAIN: &str = r##"{"format":"souls-entry/1","kind":"garden:fountain","owner":"thing",
  "state":{"level":{"n":28,"type":"timed","unit":"mg","default":{"value":2000000,"per_s":-10,"set_us":0},"min":0,"max":2000000,"audience":{"rule":"everyone"}}},
  "geometry":{"bounds_mm":[800,900,800]},"text":{"name":"fountain"}}"##;

/// #6780: a thing of a kind the world defines (a creator's `souls:kind` node, not in the entries) is placed with its
/// kind's timed fields set at the commit's tick, read from the record as the world holds it: one defined in an earlier
/// edit, and one defined by the same edit that places it. A field the place sets wins. A preview's empty table writes
/// none; the log replays to the same state on a fresh replica.
#[test]
fn a_creators_kind_has_its_timed_fields_set_at_the_place() {
    use crate::structure::Structure;
    use replica::timed::Timed;
    const DAY: Micros = 24 * 3_600_000_000;
    let mut w = W::new();
    let (_, fountain) = w.define(1, FOUNTAIN).expect("defined");
    // The world's own table, read from entries that give no kind of the creator's.
    let table = crate::timed::defaults_of(&replica::rules::json::Value::object([]));
    let preview = crate::timed::Defaults::default();
    let day30 = 30 * DAY;
    let commit_at = |w: &mut W, ops: Vec<Op>, timed: &crate::timed::Defaults| {
        let edit = Edit {
            intent: w.intents.mint().expect("an id"),
            actor: Actor::Creator(w.world.creator),
            planned: w.live.version(),
            ops,
            claim: None,
        };
        let copy = w.live.frozen();
        let checked = check(edit, &copy, &w.world).expect("checked");
        let planned = plan(checked, &copy, None).expect("planned");
        let c = commit_guarded_classes(
            &mut w.live,
            &mut w.minter,
            &planned,
            &[],
            day30,
            &Structure::default(),
            &BTreeMap::new(),
            timed,
        )
        .expect("committed");
        w.parts.push(c.part.clone());
        c.names
    };
    let (room, root) = (w.room, w.root);
    let own = Timed {
        value: 5,
        per_s: 0,
        set_us: 0,
    };
    let names = commit_at(
        &mut w,
        vec![
            place(1, &full(&fountain), Ref::Node(room), BTreeMap::new()),
            place(
                2,
                &full(&fountain),
                Ref::Node(room),
                BTreeMap::from([(28, own.to_value())]),
            ),
        ],
        &table,
    );
    // A second kind, defined and placed in one edit.
    let pond = FOUNTAIN.replace("garden:fountain", "garden:pond");
    let pond_full = defined::read(pond.as_bytes(), &|_| false)
        .expect("a record")
        .full;
    let both = commit_at(
        &mut w,
        vec![
            define_op(1, root, &pond),
            place(2, &full(&pond_full), Ref::Node(room), BTreeMap::new()),
        ],
        &table,
    );
    let previewed = commit_at(
        &mut w,
        vec![place(1, &full(&fountain), Ref::Node(room), BTreeMap::new())],
        &preview,
    );
    let level = |w: &W, n: Id| {
        let t = w.live.tree();
        t.node(t.handle(n).expect("placed"))
            .expect("a node")
            .fields()
            .get(&28)
            .map(|v| Timed::from_value(v).expect("three numbers"))
    };
    let set = Timed {
        value: 2_000_000,
        per_s: -10,
        set_us: day30,
    };
    assert_eq!(level(&w, names[&1]), Some(set), "set at the commit's tick");
    assert_eq!(
        level(&w, names[&2]),
        Some(own),
        "the place's own value wins"
    );
    assert_eq!(level(&w, both[&2]), Some(set), "defined by the same edit");
    assert_eq!(level(&w, previewed[&1]), None, "a preview writes none");
    // A form's `create` reads the record the same way, from the tree it runs on (`forms::amounts`).
    let mut made = BTreeMap::new();
    table.fill(&fountain, &mut made, day30, &|f| {
        defined::defined_named(w.live.tree(), f)
    });
    assert_eq!(
        made.get(&28).and_then(Timed::from_value),
        Some(set),
        "a made one too"
    );

    let mut fresh = Replica::start(&w.bytes).expect("a replica");
    for p in &w.parts {
        fresh.apply(p).expect("replayed");
    }
    assert_eq!(
        replica::hash::state_hash(fresh.tree()).expect("a hash"),
        replica::hash::state_hash(w.live.tree()).expect("a hash")
    );
}

/// #7636: a timed field the world cannot read is refused by name when its kind is defined, never left out at the make:
/// no default, a default with a part that is not a whole number or missing, an `n` or a bound that is not one.
#[test]
fn a_creators_kind_with_a_malformed_timed_field_is_refused_at_define() {
    let mut w = W::new();
    let root = w.root;
    for state in [
        r#""level":{"n":28,"type":"timed","min":0,"max":10}"#,
        r#""level":{"n":28,"type":"timed","default":{"value":"full","per_s":-1,"set_us":0}}"#,
        r#""level":{"n":28,"type":"timed","default":{"value":10,"per_s":"down","set_us":0}}"#,
        r#""level":{"n":28,"type":"timed","default":{"value":10,"per_s":-1}}"#,
        r#""level":{"n":"28","type":"timed","default":{"value":10,"per_s":-1,"set_us":0}}"#,
        r#""level":{"n":28,"type":"timed","default":{"value":10,"per_s":-1,"set_us":0},"max":"top"}"#,
    ] {
        let record = format!(
            r#"{{"format":"souls-entry/1","kind":"garden:basin","owner":"thing","state":{{{state}}},"geometry":{{"bounds_mm":[800,900,800]}}}}"#
        );
        assert_eq!(
            w.code(vec![define_op(1, root, &record)]),
            "kind.timed-malformed",
            "{state}"
        );
    }
    w.define(1, FOUNTAIN)
        .expect("a well-formed timed field is defined");
}

/// #7636: a form's `create` (the forms runner's make, `forms::amounts`) of a kind the world defines starts its timed
/// field at the make, read from the record the tree holds.
#[test]
fn a_form_makes_a_creators_kind_with_its_timed_field_set_at_the_make() {
    use replica::timed::Timed;
    const DAY: Micros = 24 * 3_600_000_000;
    let mut w = W::new();
    let (_, fountain) = w.define(1, FOUNTAIN).expect("defined");
    let table = crate::timed::defaults_of(&replica::rules::json::Value::object([]));
    let now = 30 * DAY;
    let tree = w.live.tree();
    let reserved: Vec<Id> = Vec::new();
    // A body the tree does not hold: a make into its hand reads only its free slot.
    let maker = Id::new(Scope([0x0b; 16]), 2).expect("an id");
    let out = crate::forms::amounts::Cx {
        view: crate::forms::amounts::View { tree, out: &[] },
        limits: &Default::default(),
        defs: &Default::default(),
        header: None,
        body: maker,
        soul: maker,
        hands: &[1],
        controller: &crate::controller::Controller::new(),
        node: w.room,
        reserved: &reserved,
        used: &[],
        now,
        stocks: &Default::default(),
        timed: &table,
        within_reach: &|_| None,
        body_place: &|_, _| false,
        kinds: &BTreeMap::new(),
    }
    .entries(
        &mut Minter::new(Scope([0x63; 16])),
        &skills::form_runner::Effect::Make {
            kind: full(&fountain),
            into: skills::form_runner::Place::Hand,
            set: Vec::new(),
        },
    )
    .expect("made");
    let made = out
        .into_iter()
        .flat_map(|(_, _, body)| match body {
            replica::effects::Body::Changes(cs) => cs,
            _ => Vec::new(),
        })
        .find_map(|c| match c.change {
            replica::effects::Change::Create { fields, .. } => Some(fields),
            _ => None,
        })
        .expect("a create");
    assert_eq!(
        made.get(&28).and_then(Timed::from_value),
        Some(Timed {
            value: 2_000_000,
            per_s: -10,
            set_us: now
        }),
        "the fountain's level, full and running down from the make"
    );
}

/// #7748: a Soul puts two cloths on one line whose slot names three places and hangs what it holds: they stand at its
/// first two places, apart, each turned a quarter about its width (its depth down) and hung below its place (the world's one choice,
/// `ground::scene::slot_spot`); with every place taken the next put is refused `slot-occupied`.
#[test]
fn a_soul_puts_two_things_on_one_line_and_they_hang_apart() {
    use crate::forms::amounts::{Cx, View};
    use replica::effects::{Body, Cause, Effect, Envelope, Rest, TransferRec};
    use skills::form_runner::{Effect as Bound, Of};
    let mut w = W::new();
    let (_, cloth) = w
        .define(
            1,
            r#"{"format":"souls-entry/1","kind":"gene:cloth","owner":"thing"}"#,
        )
        .expect("a cloth");
    let room = w.room;
    let mm = |v: i64| match u64::try_from(v) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(v.unsigned_abs() - 1),
    };
    // Slot 1 at 1.5 m holds two, hangs what it holds by its depth 150 mm below its places, which are 1794 mm up,
    // 1200 mm apart.
    let line = Value::Array(vec![Value::Array(
        [1, 0, 1500, 0, 0, 2, 150, 0, -600, 1794, 0, 600, 1794, 0]
            .map(mm)
            .to_vec(),
    )]);
    let names = w
        .edit(vec![
            place(
                1,
                &full(&cloth),
                Ref::Node(room),
                BTreeMap::from([(13, line)]),
            ),
            place(2, &full(&cloth), Ref::Node(room), BTreeMap::new()),
            place(3, &full(&cloth), Ref::Node(room), BTreeMap::new()),
            place(4, &full(&cloth), Ref::Node(room), BTreeMap::new()),
        ])
        .expect("placed");
    let rope = names[&1];
    let limits = crate::forms::amounts::Limits::default();
    let mut minter = Minter::new(Scope([0x3b; 16]));
    // What is written this tick, as the world's view of it reads it (`View::out`).
    let written = |out: &[crate::slots::Entry]| -> Vec<Effect> {
        out.iter()
            .map(|(node, audience, body)| Effect {
                envelope: Envelope {
                    sequence: 0,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: *audience,
                    node: *node,
                },
                body: body.clone(),
                events: None,
                rest: Rest::new(),
            })
            .collect()
    };
    let put = |thing: Id, out: &[Effect], minter: &mut Minter| {
        let cx = Cx {
            view: View {
                tree: w.live.tree(),
                out,
            },
            limits: &limits,
            defs: &Default::default(),
            header: Some(&w.header),
            body: room,
            soul: room,
            hands: &[],
            controller: &crate::controller::Controller::new(),
            node: rope,
            reserved: &[],
            used: &[],
            now: 0,
            stocks: &crate::forms::Stocks::new(),
            timed: &Default::default(),
            within_reach: &|_| None,
            body_place: &|_, _| false,
            kinds: &BTreeMap::new(),
        };
        cx.entries(
            minter,
            &Bound::Put {
                what: Of::Node(thing),
                slot: 1,
                on: None,
            },
        )
    };
    let landed = |out: &[crate::slots::Entry]| {
        out.iter()
            .find_map(|e| match &e.2 {
                Body::Transfer(TransferRec::Leave { pose, .. }) => Some(*pose),
                _ => None,
            })
            .expect("a leave")
    };
    let mut out = put(names[&2], &[], &mut minter).expect("the first on the line");
    let first = landed(&out);
    out.extend(put(names[&3], &written(&out), &mut minter).expect("the second on the line"));
    let second = landed(&out[2..]);
    assert_eq!(first.position, Vec3::new(-600_000, 144_000, 0));
    assert_eq!(second.position, Vec3::new(600_000, 144_000, 0));
    let hung = first
        .orientation
        .rotate(Vec3::new(0, 0, 150_000))
        .expect("turned");
    assert!(hung.y.abs() > 149_000 && hung.z.abs() < 1_000, "{hung:?}");
    let no = put(names[&4], &written(&out), &mut minter).expect_err("every place taken");
    assert_eq!(no.name, "slot-occupied", "{}", no.detail);
    // A holder a creator stood at a spot of its own counts too: with the first at a place and the second elsewhere in
    // the slot, the line holds as many as it has places, and the next put is refused, never put at the free place.
    let mut elsewhere = out[..2].to_vec();
    elsewhere.extend(out[2..].iter().cloned().map(|(n, a, b)| match b {
        Body::Transfer(TransferRec::Leave {
            transfer,
            node,
            lineage,
            zone,
            pose,
        }) => (
            n,
            a,
            Body::Transfer(TransferRec::Leave {
                transfer,
                node,
                lineage,
                zone,
                pose: replica::pose::Pose {
                    position: Vec3::new(5_000, 0, 0),
                    ..pose
                },
            }),
        ),
        other => (n, a, other),
    }));
    let full = put(names[&4], &written(&elsewhere), &mut minter).expect_err("as many as places");
    assert_eq!(full.name, "slot-occupied", "{}", full.detail);
}

/// #7898: a slot whose row names no places but says it holds three (`most`, its sixth value, as a washing line's in
/// Eden) takes three things, and refuses a fourth `slot-occupied`: the put reads the rule the auditor's
/// `slot-over-full` reads (`ground::scene::slot_most`), and a row with no `most` still holds one.
#[test]
fn a_slot_with_no_places_holds_its_rows_most() {
    use crate::forms::amounts::{Cx, View};
    use replica::effects::{Cause, Effect, Envelope, Rest};
    use skills::form_runner::{Effect as Bound, Of};
    let mut w = W::new();
    let (_, cloth) = w
        .define(
            1,
            r#"{"format":"souls-entry/1","kind":"gene:cloth","owner":"thing"}"#,
        )
        .expect("a cloth");
    let room = w.room;
    // Slot 1 at 1.5 m holds three, slot 2 says nothing of how many.
    let line = Value::Array(vec![
        Value::Array([1, 0, 1500, 0, 0, 3].map(Value::Uint).to_vec()),
        Value::Array([2, 0, 1500, 0, 0].map(Value::Uint).to_vec()),
    ]);
    let names = w
        .edit(
            [place(
                1,
                &full(&cloth),
                Ref::Node(room),
                BTreeMap::from([(13, line)]),
            )]
            .into_iter()
            .chain((2..=6).map(|n| place(n, &full(&cloth), Ref::Node(room), BTreeMap::new())))
            .collect(),
        )
        .expect("placed");
    let holder = names[&1];
    let limits = crate::forms::amounts::Limits::default();
    let mut minter = Minter::new(Scope([0x3c; 16]));
    let written = |out: &[crate::slots::Entry]| -> Vec<Effect> {
        out.iter()
            .map(|(node, audience, body)| Effect {
                envelope: Envelope {
                    sequence: 0,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: *audience,
                    node: *node,
                },
                body: body.clone(),
                events: None,
                rest: Rest::new(),
            })
            .collect()
    };
    let put = |thing: Id, slot: u64, out: &[Effect], minter: &mut Minter| {
        let cx = Cx {
            view: View {
                tree: w.live.tree(),
                out,
            },
            limits: &limits,
            defs: &Default::default(),
            header: Some(&w.header),
            body: room,
            soul: room,
            hands: &[],
            controller: &crate::controller::Controller::new(),
            node: holder,
            reserved: &[],
            used: &[],
            now: 0,
            stocks: &crate::forms::Stocks::new(),
            timed: &Default::default(),
            within_reach: &|_| None,
            body_place: &|_, _| false,
            kinds: &BTreeMap::new(),
        };
        cx.entries(
            minter,
            &Bound::Put {
                what: Of::Node(thing),
                slot,
                on: None,
            },
        )
    };
    let mut out = Vec::new();
    for n in 2..=4 {
        let more = put(names[&n], 1, &written(&out), &mut minter).expect("within the slot's most");
        out.extend(more);
    }
    let no = put(names[&5], 1, &written(&out), &mut minter).expect_err("a fourth");
    assert_eq!(no.name, "slot-occupied", "{}", no.detail);
    assert!(
        no.detail
            .contains("(most 3); next: choose a free place, or wait"),
        "{}",
        no.detail
    );
    // A slot whose row says nothing of how many holds one.
    let one = put(names[&5], 2, &[], &mut minter).expect("the first in slot 2");
    let no = put(names[&6], 2, &written(&one), &mut minter).expect_err("a second in slot 2");
    assert_eq!(no.name, "slot-occupied", "{}", no.detail);
}

/// What is written this tick, as the world's view of it reads it (`View::out`).
fn written_now(out: &[crate::slots::Entry]) -> Vec<replica::effects::Effect> {
    use replica::effects::{Cause, Effect, Envelope, Rest};
    out.iter()
        .map(|(node, audience, body)| Effect {
            envelope: Envelope {
                sequence: 0,
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: *audience,
                node: *node,
            },
            body: body.clone(),
            events: None,
            rest: Rest::new(),
        })
        .collect()
}

/// A world with a cloth kind and a holder whose slots field is `slots`, and `loose` more cloths: (world, holder, the
/// cloth's full name, the loose ones).
fn holder_of(slots: Value, loose: u64) -> (W, Id, Name, Vec<Id>) {
    let mut w = W::new();
    let (_, cloth) = w
        .define(
            1,
            r#"{"format":"souls-entry/1","kind":"gene:cloth","owner":"thing"}"#,
        )
        .expect("a cloth");
    let room = w.room;
    let names = w
        .edit(
            [place(
                1,
                &full(&cloth),
                Ref::Node(room),
                BTreeMap::from([(13, slots)]),
            )]
            .into_iter()
            .chain(
                (2..2 + loose).map(|n| place(n, &full(&cloth), Ref::Node(room), BTreeMap::new())),
            )
            .collect(),
        )
        .expect("placed");
    let things = (2..2 + loose).map(|n| names[&n]).collect();
    (w, names[&1], full(&cloth), things)
}

/// #7898 (review of #7900): a slot the world holds as a seat (a body's place: `Slots`, whose seats `Cx::seat` reads) takes
/// no thing, even when its row says it holds several (a dance floor's 120, a cabin's 6): a put is refused
/// `slot-occupied` before anything is written, not left to the tree's admission at commit. The same row as a thing's
/// slot takes it.
#[test]
fn a_body_place_of_several_takes_no_thing_before_commit() {
    use crate::forms::amounts::{Cx, View};
    use skills::form_runner::{Effect as Bound, Of};
    let row = Value::Array(vec![Value::Array(
        [1, 0, 450, 0, 0, 3].map(Value::Uint).to_vec(),
    )]);
    let (w, holder, _, loose) = holder_of(row, 1);
    let limits = crate::forms::amounts::Limits::default();
    let mut minter = Minter::new(Scope([0x3d; 16]));
    let put = |body_place: &dyn Fn(Id, u64) -> bool, minter: &mut Minter| {
        Cx {
            view: View {
                tree: w.live.tree(),
                out: &[],
            },
            limits: &limits,
            defs: &Default::default(),
            header: Some(&w.header),
            body: w.room,
            soul: w.room,
            hands: &[],
            controller: &crate::controller::Controller::new(),
            node: holder,
            reserved: &[],
            used: &[],
            now: 0,
            stocks: &crate::forms::Stocks::new(),
            timed: &Default::default(),
            within_reach: &|_| None,
            body_place,
            kinds: &BTreeMap::new(),
        }
        .entries(
            minter,
            &Bound::Put {
                what: Of::Node(loose[0]),
                slot: 1,
                on: None,
            },
        )
    };
    let no = put(&|t, s| t == holder && s == 1, &mut minter).expect_err("a body's place");
    assert_eq!(no.name, "slot-occupied", "{}", no.detail);
    assert!(no.detail.contains("a body's place"), "{}", no.detail);
    put(&|_, _| false, &mut minter).expect("the same slot, a thing's");
}

/// #7898 (review of #7900): a thing made into a slot whose row names places stands at the slot's first free place, as a
/// put does (`Cx::slot_place`): two makes in one tick take the two places, never both the slot's point, and a third is
/// refused `slot-occupied`.
#[test]
fn a_thing_made_into_a_slot_of_places_stands_at_a_free_place() {
    use crate::forms::amounts::{Cx, View};
    use replica::effects::{Body, Change};
    use skills::form_runner::{Effect as Bound, Place};
    let mm = |v: i64| match u64::try_from(v) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(v.unsigned_abs() - 1),
    };
    // Slot 1 at 1.5 m holds two, at places 1200 mm apart; nothing hangs.
    let row = Value::Array(vec![Value::Array(
        [1, 0, 1500, 0, 0, 2, 0, 0, -600, 1500, 0, 600, 1500, 0]
            .map(mm)
            .to_vec(),
    )]);
    let (w, holder, cloth, _) = holder_of(row, 0);
    let limits = crate::forms::amounts::Limits::default();
    let mut minter = Minter::new(Scope([0x3e; 16]));
    let make = |out: &[replica::effects::Effect], minter: &mut Minter| {
        Cx {
            view: View {
                tree: w.live.tree(),
                out,
            },
            limits: &limits,
            defs: &Default::default(),
            header: Some(&w.header),
            body: w.room,
            soul: w.room,
            hands: &[],
            controller: &crate::controller::Controller::new(),
            node: holder,
            reserved: &[],
            used: &[],
            now: 0,
            stocks: &crate::forms::Stocks::new(),
            timed: &Default::default(),
            within_reach: &|_| None,
            body_place: &|_, _| false,
            kinds: &BTreeMap::new(),
        }
        .entries(
            minter,
            &Bound::Make {
                kind: cloth.clone(),
                into: Place::Slot(1),
                set: Vec::new(),
            },
        )
    };
    let at = |out: &[crate::slots::Entry]| -> Vec3 {
        out.iter()
            .find_map(|(_, _, b)| match b {
                Body::Changes(cs) => cs.iter().find_map(|c| match &c.change {
                    Change::Create { pose, .. } => Some(pose.position),
                    _ => None,
                }),
                _ => None,
            })
            .expect("a create")
    };
    let mut out = make(&[], &mut minter).expect("the first place");
    assert_eq!(at(&out), Vec3::new(-600_000, 0, 0));
    let second = make(&written_now(&out), &mut minter).expect("the second place");
    assert_eq!(at(&second), Vec3::new(600_000, 0, 0));
    out.extend(second);
    let no = make(&written_now(&out), &mut minter).expect_err("every place taken");
    assert_eq!(no.name, "slot-occupied", "{}", no.detail);
}
