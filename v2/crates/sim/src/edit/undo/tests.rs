//! G4's acceptance (#2795): content hashes after undo and redo (A1), logged batches whose cause names the reversed
//! batch with no earlier log byte changed (A2), the same ids back (A3), refusals that change nothing (A4), rewinding to
//! a step and the bound (A5). Each batch is checked on a frozen copy, committed through the history and appended to
//! K4's log on a disk in memory.

use super::*;
use crate::edit::plan;
use crate::log::{Log, Mem};
use replica::edit::{Edit, Op, Ref, Spot, check, reverses};
use replica::effects::{FIXTURE_HEADER, Header, fixture_bytes};
use replica::hash::{node_hash, state_hash};
use replica::ids::{Minter, Scope};
use replica::pose::{Quat, Support, Vec3};
use replica::world_model::Kind;

const FIELD: u64 = 1;

fn spot(x: i64, slot: Option<u64>) -> Spot {
    Spot {
        slot,
        position: Vec3::new(x, 0, 0),
        orientation: Quat::IDENTITY,
        support: if slot.is_some() {
            Support::Slot
        } else {
            Support::None
        },
    }
}

fn kind(header: &Header, plain: &str) -> Name {
    header
        .kinds
        .iter()
        .find(|k| k.as_str().split('@').next() == Some(plain))
        .expect("a pinned kind")
        .clone()
}

fn ok() -> impl FnMut(&Replica, &[Effect]) -> Result<(), Refused> {
    |_, _| Ok(())
}

struct W {
    header: Header,
    world: World,
    root: Id,
    live: Replica,
    minter: Minter,
    intents: Minter,
    disk: Mem,
    log: Log<Mem>,
    records: u64,
    history: History,
    at: Micros,
}

impl W {
    fn new(limit: usize) -> W {
        let bytes = fixture_bytes(FIXTURE_HEADER).expect("bytes");
        let header = Header::read(&bytes).expect("a header");
        let names = |l: &[&str]| l.iter().map(|s| (*s).to_owned()).collect();
        let thing = |children: &[&str], slots: Vec<(u64, &[&str])>| Kind {
            owner: "thing".to_owned(),
            children: names(children),
            slots: slots.into_iter().map(|(s, l)| (s, names(l))).collect(),
            hands: None,
            fields: Default::default(),
        };
        let kinds = BTreeMap::from([
            (
                kind(&header, "souls:place").as_str().to_owned(),
                thing(&["souls:room"], vec![]),
            ),
            (
                kind(&header, "souls:room").as_str().to_owned(),
                thing(&["souls:crate", "souls:key"], vec![]),
            ),
            (
                kind(&header, "souls:crate").as_str().to_owned(),
                thing(&[], vec![(1, &["souls:key"])]),
            ),
            (
                kind(&header, "souls:key").as_str().to_owned(),
                thing(&[], vec![]),
            ),
        ]);
        let mut minter = Minter::new(header.lineage);
        let root = minter.mint().expect("an id");
        let disk = Mem::default();
        let (log, _) = Log::open(Mem(disk.0.clone()), 1).expect("a log");
        W {
            live: Replica::start(&bytes).expect("a replica"),
            header,
            world: World {
                creator: Id::new(Scope([0xc0; 16]), 1).expect("an id"),
                kinds,
            },
            root,
            minter,
            intents: Minter::new(Scope([0x11; 16])),
            disk,
            log,
            records: 0,
            history: History::with_limit(limit),
            at: 0,
        }
    }

    fn creator(&self) -> Actor {
        Actor::Creator(self.world.creator)
    }

    fn append(&mut self, part: &Part) {
        self.records = self.log.append(part.stored().to_vec()).expect("appended") + 1;
    }

    fn edit(&mut self, ops: Vec<Op>, step: Option<&str>) -> Committed {
        let edit = Edit {
            claim: None,
            intent: self.intents.mint().expect("an id"),
            actor: self.creator(),
            planned: self.live.version(),
            ops,
        };
        let copy = self.live.frozen();
        let checked = check(edit, &copy, &self.world).expect("checked");
        let planned = plan(checked, &copy, None).expect("planned");
        self.at += 1_000;
        let step = step.map(|s| Step {
            build: "house".to_owned(),
            name: s.to_owned(),
        });
        let c = self
            .history
            .edit(
                &mut self.live,
                &mut self.minter,
                &planned,
                &[],
                self.at,
                step,
            )
            .expect("committed");
        self.append(&c.part);
        c
    }

    fn undo(&mut self, rule: Rule<'_>) -> Result<Reversed, Refused> {
        self.at += 1_000;
        let actor = self.creator();
        let r = self
            .history
            .undo(&mut self.live, &self.world, actor, self.at, rule)?;
        self.append(&r.part);
        Ok(r)
    }

    fn redo(&mut self) -> Result<Reversed, Refused> {
        self.at += 1_000;
        let actor = self.creator();
        let r = self
            .history
            .redo(&mut self.live, &self.world, actor, self.at, &mut ok())?;
        self.append(&r.part);
        Ok(r)
    }

    /// One effect from the world itself, written by `node`: what a Soul or a rule might do between edits.
    fn foreign(&mut self, node: Id, change: Change) {
        self.at += 1_000;
        let e = Effect {
            envelope: Envelope {
                sequence: self.live.version(),
                at: self.at,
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
        };
        let part = write(&mut self.live, &[e]).expect("written");
        self.append(&part);
    }

    fn hashes(&self, ids: &[Id]) -> Vec<Option<Hash>> {
        ids.iter()
            .map(|id| node_hash(self.live.tree(), *id))
            .collect()
    }

    fn state(&self) -> Hash {
        state_hash(self.live.tree()).expect("a hash")
    }

    /// The log's bytes once every record appended is on the disk.
    fn disk(&self) -> Vec<u8> {
        self.log.wait_durable(self.records).expect("durable");
        self.disk.0.lock().expect("the disk").bytes.clone()
    }

    /// A room under the root with a crate in it (field 1 = 1) and a key in the crate's slot (field 1 = 0).
    fn furnish(&mut self, step: Option<&str>) -> (Id, Id, Id, Committed) {
        let h = self.header.clone();
        let mut ops = vec![
            place(
                0,
                &kind(&h, "souls:room"),
                Ref::Node(self.root),
                spot(0, None),
            ),
            place(1, &kind(&h, "souls:crate"), Ref::New(0), spot(2, None)),
            place(2, &kind(&h, "souls:key"), Ref::New(1), spot(0, Some(1))),
        ];
        for (i, v) in [(1, 1), (2, 0)] {
            if let Op::Place { fields, .. } = &mut ops[i] {
                fields.insert(FIELD, Value::Uint(v));
            }
        }
        let c = self.edit(ops, step);
        (c.names[&0], c.names[&1], c.names[&2], c)
    }

    fn set(&mut self, node: Id, to: u64, step: Option<&str>) -> Committed {
        self.edit(
            vec![Op::Set {
                node: Ref::Node(node),
                field: FIELD,
                to: Value::Uint(to),
            }],
            step,
        )
    }
}

fn place(name: u64, kind: &Name, parent: Ref, at: Spot) -> Op {
    Op::Place {
        name,
        kind: kind.clone(),
        parent,
        at,
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

fn first(part: &Part) -> u64 {
    part.effects[0].envelope.sequence
}

// --- A1 ---------------------------------------------------------------------------------------------------------------

#[test]
fn a1_undo_and_redo_give_back_the_content_hashes_before_and_after() {
    let mut w = W::new(KEPT_MOST);
    let (room, cr, key, _) = w.furnish(None);
    let h = w.header.clone();
    let ids = [room, cr, key, w.minter_peek()];
    let before = w.hashes(&ids);
    // One batch: set the crate, move it, place another crate.
    let c = w.edit(
        vec![
            Op::Set {
                node: Ref::Node(cr),
                field: FIELD,
                to: Value::Uint(2),
            },
            Op::Move {
                node: Ref::Node(cr),
                at: spot(5, None),
            },
            place(0, &kind(&h, "souls:crate"), Ref::Node(room), spot(-3, None)),
        ],
        None,
    );
    assert_eq!(c.names[&0], ids[3]);
    let after = w.hashes(&ids);
    assert_ne!(before, after);
    w.undo(&mut ok()).expect("undone");
    assert_eq!(
        w.hashes(&ids),
        before,
        "after undo: the hashes before the edit"
    );
    w.redo().expect("redone");
    assert_eq!(w.hashes(&ids), after, "after redo: the hashes after it");
    println!(
        "edit, undo, redo: the 4 touched nodes' hashes equal those before the edit after undo, those after it after redo"
    );
}

impl W {
    /// The id the world's minter gives next.
    fn minter_peek(&self) -> Id {
        let mut m = self.minter.clone();
        m.mint().expect("an id")
    }
}

// --- A2 ---------------------------------------------------------------------------------------------------------------

#[test]
fn a2_undo_and_redo_are_logged_batches_naming_what_they_reverse() {
    let mut w = W::new(KEPT_MOST);
    let (_, cr, _, _) = w.furnish(None);
    let edit = w.set(cr, 2, None);
    let disk = w.disk();
    let undo = w.undo(&mut ok()).expect("undone");
    assert_eq!(undo.reverses, first(&edit.part));
    for e in &undo.part.effects {
        assert_eq!(e.envelope.cause, Cause::Effect(first(&edit.part)));
        assert_eq!(e.envelope.actor, w.creator());
        assert_eq!(reverses(e), Some(first(&edit.part)));
    }
    let redo = w.redo().expect("redone");
    for e in &redo.part.effects {
        assert_eq!(e.envelope.cause, Cause::Effect(first(&undo.part)));
        assert_eq!(reverses(e), Some(first(&undo.part)));
    }
    assert!(edit.part.effects.iter().all(|e| reverses(e).is_none()));
    let now = w.disk();
    assert!(
        now.len() > disk.len() && now.starts_with(&disk),
        "no earlier log byte changes"
    );
    println!(
        "edit at {}, undo at {} (cause effect {}), redo at {} (cause effect {}); log {} -> {} bytes, prefix kept",
        first(&edit.part),
        first(&undo.part),
        undo.reverses,
        first(&redo.part),
        redo.reverses,
        disk.len(),
        now.len()
    );
}

// --- A3 ---------------------------------------------------------------------------------------------------------------

#[test]
fn a3_undoing_a_removal_brings_back_the_same_ids_and_redo_gives_back_the_same_ids() {
    let mut w = W::new(KEPT_MOST);
    let (room, cr, key, _) = w.furnish(None);
    // A link from the crate to the root: removing the room ends it, and undoing the removal brings it back.
    let link = w.minter.mint().expect("an id");
    w.foreign(
        cr,
        Change::Link {
            link,
            ty: Name::new("souls:near").expect("a name"),
            ends: [cr, w.root],
            owner: End::First,
            audience: Audience::Everyone,
        },
    );
    let ids = [w.root, room, cr, key];
    let before = w.hashes(&ids);
    w.edit(
        vec![Op::Remove {
            node: Ref::Node(room),
        }],
        None,
    );
    assert!(w.live.tree().handle(room).is_none() && w.live.tree().link(link).is_none());
    w.undo(&mut ok()).expect("undone");
    assert_eq!(
        w.hashes(&ids),
        before,
        "the same things, with their ids and the link"
    );
    assert!(w.live.tree().link(link).is_some());
    w.redo().expect("redone");
    assert!(w.live.tree().handle(cr).is_none());
    w.undo(&mut ok()).expect("undone again");
    assert_eq!(w.hashes(&ids), before);

    // A place undone and redone: the ids it minted come back.
    let mut w = W::new(KEPT_MOST);
    let (room, cr, key, _) = w.furnish(None);
    let ids = [room, cr, key];
    let placed = w.hashes(&ids);
    w.undo(&mut ok()).expect("undone");
    assert_eq!(w.hashes(&ids), vec![None, None, None]);
    w.redo().expect("redone");
    assert_eq!(w.hashes(&ids), placed, "redo gives back the same ids");
    println!(
        "removal undone: room, crate, key and link back by id; place redone: the same three ids"
    );
}

// --- A4 ---------------------------------------------------------------------------------------------------------------

#[test]
fn a4_a_refused_or_conflicting_undo_changes_nothing() {
    let mut w = W::new(KEPT_MOST);
    let (_, cr, _, _) = w.furnish(None);
    w.set(cr, 2, None);
    let unchanged = |w: &W| (w.state(), w.disk(), w.live.version(), w.history.depth());
    let was = unchanged(&w);
    // G2's rule refuses it (a stand-in for G2's guard and judge, #2761).
    let mut g2 = |_: &Replica, _: &[Effect]| {
        Err(Refused {
            op: None,
            name: "edit.would-bury",
            detail: "a stand-in for G2".to_owned(),
        })
    };
    let r = w.undo(&mut g2).expect_err("refused");
    assert_eq!(r.name, "edit.would-bury");
    assert_eq!(unchanged(&w), was, "a refused undo changes nothing");

    // The crate changed since the edit: undo.conflict.
    w.foreign(
        cr,
        Change::Set {
            node: cr,
            field: FIELD,
            to: Value::Uint(3),
            by: None,
        },
    );
    let was = unchanged(&w);
    let r = w.undo(&mut ok()).expect_err("refused");
    assert_eq!(r.name, "undo.conflict");
    assert_eq!(unchanged(&w), was, "a conflicting undo changes nothing");

    // Something put in the room since it was placed: undoing the place would take it, so undo.conflict.
    let mut w = W::new(KEPT_MOST);
    let (room, _, _, _) = w.furnish(None);
    let h = w.header.clone();
    let other = w.minter.mint().expect("an id");
    w.foreign(
        room,
        Change::Create {
            node: other,
            kind: kind(&h, "souls:key"),
            pose: spot(7, None).pose(room),
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        },
    );
    let was = unchanged(&w);
    let r = w.undo(&mut ok()).expect_err("refused");
    assert_eq!(r.name, "undo.conflict");
    assert_eq!(unchanged(&w), was);
    println!(
        "G2 stand-in refusal, a changed node and a thing put inside: each refused, nothing changed"
    );
}

#[test]
fn a4_a_batch_that_added_a_claim_list_is_undone_to_the_empty_list() {
    use replica::edit::claims::F_CLAIMS;
    let mut w = W::new(KEPT_MOST);
    w.furnish(None);
    let root = w.root;
    let claim = Value::Array(vec![Value::Array(vec![
        Value::Text(Name::new("c:a").expect("a name")),
        Value::Text(Name::new("part:a").expect("a name")),
        Value::Nint(9_999),
        Value::Nint(9_999),
        Value::Uint(10_000),
        Value::Uint(10_000),
    ])]);
    // The first claim adds the root's field; a field T6 cannot unset is set back to what reads as unset.
    w.edit(
        vec![Op::Set {
            node: Ref::Node(root),
            field: F_CLAIMS,
            to: claim,
        }],
        None,
    );
    w.undo(&mut ok()).expect("the claim's batch is undone");
    let tree = w.live.tree();
    let fields = tree
        .node(tree.handle(root).expect("root"))
        .expect("root")
        .fields()
        .clone();
    assert_eq!(fields.get(&F_CLAIMS), Some(&Value::Array(Vec::new())));
    // The older batch behind it is not blocked.
    w.undo(&mut ok()).expect("the furnishing is undone");
    // A field with no unset value still has no inverse.
    let mut w = W::new(KEPT_MOST);
    let (_, cr, _, _) = w.furnish(None);
    w.edit(
        vec![Op::Set {
            node: Ref::Node(cr),
            field: 77,
            to: Value::Uint(1),
        }],
        None,
    );
    assert_eq!(
        w.undo(&mut ok()).expect_err("no inverse").name,
        "undo.no-inverse"
    );
    // Nor a sky field's number on a thing: its unset is the world root's alone (`sky::unset_on_world`).
    let mut w = W::new(KEPT_MOST);
    let (_, cr, _, _) = w.furnish(None);
    w.edit(
        vec![Op::Set {
            node: Ref::Node(cr),
            field: replica::sky::F_WEATHER_UNTIL,
            to: Value::Uint(1),
        }],
        None,
    );
    assert_eq!(
        w.undo(&mut ok()).expect_err("no inverse on a thing").name,
        "undo.no-inverse"
    );
}

/// Two edits on the world's root, the newest a weather with Lightning (fields 65 and 69 added): undoing it leaves
/// their unset values, and those are never a later change. So the older edit is undone too, and both are redone in
/// order (#5177's review). Each step's root hash is the one before or after its batch, unset values counted as absent.
#[test]
fn a4_an_unset_value_an_undo_left_does_not_block_the_next_undo_or_the_redos() {
    use replica::edit::claims::F_CLAIMS;
    use replica::sky::{F_STRIKE, F_WEATHER_UNTIL};
    let mut w = W::new(KEPT_MOST);
    w.furnish(None);
    let root = w.root;
    let root_now = |w: &W| settled(w.live.tree(), root);
    let blank = root_now(&w);
    w.edit(vec![root_claim(root)], None);
    let claimed = root_now(&w);
    w.edit(lightning(root), None);
    let stormy = root_now(&w);
    w.undo(&mut ok()).expect("the weather is undone");
    let tree = w.live.tree();
    let fields = tree
        .node(tree.handle(root).expect("root"))
        .expect("root")
        .fields()
        .clone();
    assert_eq!(
        fields.get(&F_WEATHER_UNTIL),
        Some(&Value::Uint(0)),
        "an unset end"
    );
    assert_eq!(
        fields.get(&F_STRIKE),
        Some(&Value::Array(Vec::new())),
        "an unset strike"
    );
    assert_eq!(root_now(&w), claimed);
    w.undo(&mut ok())
        .expect("and the claim behind it, though the weather's unset values are new");
    assert_eq!(root_now(&w), blank);
    let tree = w.live.tree();
    let fields = tree
        .node(tree.handle(root).expect("root"))
        .expect("root")
        .fields()
        .clone();
    assert_eq!(fields.get(&F_CLAIMS), Some(&Value::Array(Vec::new())));
    w.redo().expect("the claim is redone");
    assert_eq!(root_now(&w), claimed);
    w.redo().expect("and the weather");
    assert_eq!(root_now(&w), stormy);
    assert_eq!(w.history.depth(), (3, 0));
    println!(
        "claim, weather with Lightning, undo, undo, redo, redo: each admitted, root hashes as before and after"
    );
}

/// A real change since the batch is still a conflict by name, an unset value included: another writer's strike on
/// the field the first undo left unset, its weather kind, or its clearing of the claim (a real value to unset).
#[test]
fn a4_another_writers_change_after_an_unset_is_still_a_conflict() {
    use replica::edit::claims::F_CLAIMS;
    use replica::sky::{F_STRIKE, F_WEATHER};
    for (field, to) in [
        (F_CLAIMS, Value::Array(Vec::new())),
        (
            F_STRIKE,
            Value::Array(vec![Value::Uint(5), Value::Uint(5), Value::Uint(0)]),
        ),
        (F_WEATHER, Value::Uint(7)),
    ] {
        let mut w = W::new(KEPT_MOST);
        w.furnish(None);
        let root = w.root;
        w.edit(vec![root_claim(root)], None);
        w.edit(lightning(root), None);
        w.undo(&mut ok()).expect("the weather is undone");
        w.foreign(
            root,
            Change::Set {
                node: root,
                field,
                to: to.clone(),
                by: None,
            },
        );
        let unchanged = |w: &W| (w.state(), w.disk(), w.live.version(), w.history.depth());
        let was = unchanged(&w);
        let r = w.undo(&mut ok()).expect_err("refused");
        assert_eq!(r.name, "undo.conflict", "field {field}");
        assert_eq!(unchanged(&w), was, "a conflicting undo changes nothing");
    }
}

/// #5453: a part laid back where it lay has its origin `[]`, which reads as none: the undo of its placing is not
/// refused for it. An origin that names a place (the part taken up and not laid back) is still a change.
#[test]
fn a4_a_part_laid_back_at_its_origin_does_not_block_an_undo() {
    use crate::activity::carry::F_ORIGIN;
    for (to, conflict) in [
        (Value::Array(Vec::new()), false),
        (Value::Array(vec![Value::Uint(1)]), true),
    ] {
        let mut w = W::new(KEPT_MOST);
        let (_, cr, _, _) = w.furnish(None);
        w.foreign(
            cr,
            Change::Set {
                node: cr,
                field: F_ORIGIN,
                to: to.clone(),
                by: None,
            },
        );
        let r = w.undo(&mut ok());
        match conflict {
            false => assert_eq!(r.err().map(|e| e.name), None, "origin {to:?}"),
            true => assert_eq!(r.expect_err("refused").name, "undo.conflict"),
        }
    }
}

fn root_claim(root: Id) -> Op {
    Op::Set {
        node: Ref::Node(root),
        field: replica::edit::claims::F_CLAIMS,
        to: Value::Array(vec![Value::Array(vec![
            Value::Text(Name::new("c:a").expect("a name")),
            Value::Text(Name::new("part:a").expect("a name")),
            Value::Nint(9_999),
            Value::Nint(9_999),
            Value::Uint(10_000),
            Value::Uint(10_000),
        ])]),
    }
}

/// The panel's Lightning on the root: a creator's weather end and a strike, both fields new.
fn lightning(root: Id) -> Vec<Op> {
    use replica::sky::{F_STRIKE, F_WEATHER_UNTIL};
    vec![
        Op::Set {
            node: Ref::Node(root),
            field: F_WEATHER_UNTIL,
            to: Value::Uint(40_000_000),
        },
        Op::Set {
            node: Ref::Node(root),
            field: F_STRIKE,
            to: Value::Array(vec![Value::Uint(1), Value::Uint(2), Value::Uint(0)]),
        },
    ]
}

/// 0.134 R4: a recolour is undone to the colour before it, and the first one to no tint (the empty list); redo gives
/// the colour back.
#[test]
fn r4_undoing_a_recolour_gives_back_the_colour_before_it_and_the_first_one_none() {
    use replica::tint::F_TINT;
    let mut w = W::new(KEPT_MOST);
    let (_, cr, _, _) = w.furnish(None);
    let tint = |rows: &[(&str, u64)]| {
        Value::Array(
            rows.iter()
                .map(|(p, c)| {
                    Value::Array(vec![
                        Value::Text(Name::new(p).expect("a name")),
                        Value::Uint(*c),
                    ])
                })
                .collect(),
        )
    };
    let held = |w: &W| {
        let tree = w.live.tree();
        tree.node(tree.handle(cr).expect("the crate"))
            .expect("the crate")
            .fields()
            .get(&F_TINT)
            .cloned()
    };
    let recolour = |w: &mut W, to: Value| {
        w.edit(
            vec![Op::Set {
                node: Ref::Node(cr),
                field: F_TINT,
                to,
            }],
            None,
        )
    };
    let red = tint(&[("tint:whole", 0xff0000)]);
    let red_leg = tint(&[("tint:whole", 0xff0000), ("part:leg", 0x0000ff)]);
    recolour(&mut w, red.clone());
    recolour(&mut w, red_leg.clone());
    assert_eq!(held(&w), Some(red_leg.clone()));
    w.undo(&mut ok()).expect("the leg colour is undone");
    assert_eq!(held(&w), Some(red.clone()), "the colour before it");
    w.undo(&mut ok()).expect("the first recolour is undone");
    assert_eq!(held(&w), Some(tint(&[])), "no tint: the empty list");
    w.redo().expect("redone");
    assert_eq!(held(&w), Some(red));
}

// --- A5 ---------------------------------------------------------------------------------------------------------------

#[test]
fn a5_rewinding_to_a_step_undoes_later_batches_newest_first_and_stops_at_the_first_refusal() {
    let mut w = W::new(KEPT_MOST);
    let (room, cr, key, _) = w.furnish(Some("frame"));
    let ids = [room, cr, key];
    let at_frame = w.hashes(&ids);
    let walls = w.set(cr, 2, Some("walls"));
    let roof = w.set(cr, 3, Some("roof"));
    let paint = w.set(key, 9, Some("paint"));
    let step = Step {
        build: "house".to_owned(),
        name: "frame".to_owned(),
    };
    let actor = w.creator();
    let r = w
        .history
        .rewind(&mut w.live, &w.world, actor, &step, 50_000, &mut ok())
        .expect("rewound");
    assert_eq!(r.stopped, None);
    assert_eq!(
        r.parts.iter().map(|p| p.reverses).collect::<Vec<_>>(),
        vec![first(&paint.part), first(&roof.part), first(&walls.part)],
        "newest first"
    );
    assert_eq!(w.hashes(&ids), at_frame);
    assert_eq!(w.history.depth(), (1, 3));

    // A conflict on the second batch back stops the rewind there.
    let mut w = W::new(KEPT_MOST);
    let (room, cr, key, _) = w.furnish(Some("frame"));
    w.set(cr, 2, Some("walls"));
    w.foreign(
        cr,
        Change::Set {
            node: cr,
            field: FIELD,
            to: Value::Uint(7),
            by: None,
        },
    );
    let h = w.header.clone();
    let roof = w.edit(
        vec![place(
            0,
            &kind(&h, "souls:crate"),
            Ref::Node(room),
            spot(-4, None),
        )],
        Some("roof"),
    );
    let paint = w.set(key, 9, Some("paint"));
    let actor = w.creator();
    let r = w
        .history
        .rewind(&mut w.live, &w.world, actor, &step, 60_000, &mut ok())
        .expect("rewound");
    assert_eq!(
        r.parts.iter().map(|p| p.reverses).collect::<Vec<_>>(),
        vec![first(&paint.part), first(&roof.part)]
    );
    assert_eq!(r.stopped.as_ref().map(|s| s.name), Some("undo.conflict"));
    assert_eq!(w.history.depth(), (2, 2));
    println!(
        "rewind to frame: 3 undone newest first; with walls changed since: 2 undone, stopped at {:?}",
        r.stopped.map(|s| s.detail)
    );
}

#[test]
fn a5_the_kept_before_values_are_bounded() {
    assert_eq!(KEPT_MOST, 64 * 1024 * 1024);
    // The same batches with no bound and with room for the last two: the oldest leave first.
    let run = |limit: usize| {
        let mut w = W::new(limit);
        let (_, cr, _, _) = w.furnish(None);
        let mut kept = vec![w.history.kept()];
        for to in 2..5 {
            w.set(cr, to, None);
            kept.push(w.history.kept());
        }
        (w, kept)
    };
    let (_, kept) = run(usize::MAX);
    let each: Vec<usize> = kept.windows(2).map(|k| k[1] - k[0]).collect();
    let (mut w, _) = run(each[1] + each[2]);
    assert_eq!(w.history.depth(), (2, 0));
    assert!(w.history.kept() <= each[1] + each[2]);
    w.undo(&mut ok()).expect("undone");
    w.undo(&mut ok()).expect("undone");
    assert_eq!(w.undo(&mut ok()).expect_err("dropped").name, "undo.nothing");
    println!("kept per batch {kept:?} bytes; bound {KEPT_MOST} bytes; oldest dropped first");
}

// --- #5006 row 14: each edit, undo and redo is named ------------------------------------------------------------------

/// Each effect of a creator's edit carries the named event that says what it did (a place, a move, a set, a remove;
/// an undo, a redo), naming its changes, and so gives the creator's row in the public event index at the edit's world
/// time. The parts pass the canonical reader, and the events add no state: the log with every event stripped, applied
/// from the same start, leaves the same state hash.
#[test]
fn row14_edits_undos_and_redos_are_named_and_give_the_creators_rows() {
    use crate::edit::{EV_CHANGED, EV_MOVED, EV_PLACED, EV_REMOVED};
    use replica::history::events::{Row, rows};
    use replica::views::Redactions;
    let mut w = W::new(KEPT_MOST);
    let (_room, krate, key, placed) = w.furnish(None);
    let moved = w.edit(
        vec![Op::Move {
            node: Ref::Node(krate),
            at: spot(4, None),
        }],
        None,
    );
    let set = w.set(krate, 2, None);
    let removed = w.edit(
        vec![Op::Remove {
            node: Ref::Node(key),
        }],
        None,
    );
    let undone = w.undo(&mut ok()).expect("undone");
    let redone = w.redo().expect("redone");
    let parts = [
        (placed.part, EV_PLACED),
        (moved.part, EV_MOVED),
        (set.part, EV_CHANGED),
        (removed.part, EV_REMOVED),
        (undone.part, EV_UNDONE),
        (redone.part, EV_REDONE),
    ];
    let creator = w.creator();
    let mut bare =
        Replica::start(&fixture_bytes(FIXTURE_HEADER).expect("bytes")).expect("a replica");
    for (part, kind) in &parts {
        assert_eq!(
            &Part::read(part.stored()).expect("the canonical reader takes it"),
            &**part
        );
        assert!(!part.effects.is_empty(), "{kind}");
        for e in &part.effects {
            let events = e.events.as_deref().expect("named");
            assert_eq!(events.len(), 1, "{kind}: one kind of change in each");
            assert_eq!(events[0].name.as_str(), *kind);
            assert_eq!(
                events[0].changes,
                (0..e.changes().len() as u64).collect::<Vec<_>>(),
                "{kind}: it names every change"
            );
            assert_eq!(
                rows(e, &Redactions::default()),
                vec![Row {
                    at: e.envelope.at,
                    kind: Name::new(kind).expect("a name"),
                    node: e.envelope.node,
                    actor: creator,
                }],
                "{kind}: the creator's row"
            );
        }
        bare.apply(&part.strip_events().expect("stripped"))
            .expect("applies without its events");
    }
    // A place writes one effect a parent: the room by the root, the crate by the room, the key by the crate.
    assert_eq!(parts[0].0.effects.len(), 3);
    assert_eq!(
        state_hash(bare.tree()).expect("a hash"),
        w.state(),
        "the events add no state"
    );
}

/// An effect that holds more than one kind of change has an event for each, in the order of first use, each naming
/// its own changes; each thing placed has its own, so the index's rows count them.
#[test]
fn row14_an_effect_with_two_kinds_of_change_names_each() {
    use crate::edit::{EV_CHANGED, EV_PLACED, events_of};
    let id = |n| Id::new(Scope([1; 16]), n).expect("an id");
    let (a, b, c) = (id(1), id(2), id(3));
    let set = |node| Change::Set {
        node,
        field: FIELD,
        to: Value::Uint(1),
        by: None,
    };
    let create = |node| Change::Create {
        node,
        kind: Name::new("souls:key").expect("a name"),
        pose: replica::pose::Pose {
            frame: replica::pose::Frame {
                node: a,
                slot: None,
            },
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::None,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let events = events_of(&[set(a), create(b), set(a), create(c)]).expect("named");
    let names: Vec<(&str, &[u64])> = events
        .iter()
        .map(|e| (e.name.as_str(), e.changes.as_slice()))
        .collect();
    assert_eq!(
        names,
        vec![
            (EV_CHANGED, &[0, 2][..]),
            (EV_PLACED, &[1][..]),
            (EV_PLACED, &[3][..])
        ]
    );
    assert_eq!(events_of(&[]), None);
}

// --- #6371: a place writes its kind's timed fields at the commit --------------------------------------------------

/// #6371 (A1, A4, A5): a creator's place committed at world day 30 gives the placed thing each timed field of its kind,
/// the default's value and rate set at the commit's tick, so it reads full at once and 3,910,000 a hundred minutes
/// later, never as if made at world time zero. The check writes none (it is planned at 0, off the clock); a field the
/// place sets itself keeps its value. An undo and a redo give back the same three numbers, and the log replayed on a
/// fresh replica gives the same state hash.
#[test]
fn a_place_at_day_30_has_its_kinds_timed_fields_set_at_the_commit() {
    use crate::edit::commit_guarded_classes;
    use crate::structure::Structure;
    use replica::timed::{Bounds, Timed};
    const DAY: Micros = 24 * 3_600_000_000;
    let mut w = W::new(KEPT_MOST);
    let h = w.header.clone();
    let (room_k, crate_k) = (kind(&h, "souls:room"), kind(&h, "souls:crate"));
    let entries = replica::rules::json::parse(
        r#"{ "souls:crate": { "state": {
              "water": { "n": 28, "type": "timed", "default": { "value": 4000000, "per_s": -15, "set_us": 0 }, "min": 0, "max": 4000000 },
              "ripening": { "n": 30, "type": "timed", "default": { "value": 0, "per_s": 1, "set_us": 0 }, "min": 0 } } } }"#,
    )
    .expect("JSON");
    let timed = crate::timed::defaults_of(&entries);
    let day30 = 30 * DAY;
    let own = Timed {
        value: 9,
        per_s: 0,
        set_us: 0,
    };
    let mut parts: Vec<Vec<u8>> = Vec::new();
    let commit_at = |w: &mut W, ops: Vec<Op>| {
        let edit = Edit {
            claim: None,
            intent: w.intents.mint().expect("an id"),
            actor: w.creator(),
            planned: w.live.version(),
            ops,
        };
        let copy = w.live.frozen();
        let checked = check(edit, &copy, &w.world).expect("checked");
        let planned = plan(checked, &copy, None).expect("planned");
        let before = Before::of(
            w.live.tree(),
            planned.checked.reads.iter().map(|(_, id)| *id),
        );
        let c = commit_guarded_classes(
            &mut w.live,
            &mut w.minter,
            &planned,
            &[],
            day30,
            &Structure::default(),
            &BTreeMap::new(),
            &timed,
        )
        .expect("committed");
        w.history.record(&before, &w.live, &c.part, None);
        w.append(&c.part);
        c
    };
    let mut ops = vec![
        place(0, &room_k, Ref::Node(w.root), spot(0, None)),
        place(1, &crate_k, Ref::New(0), spot(2, None)),
        place(2, &crate_k, Ref::New(0), spot(4, None)),
        place(3, &kind(&h, "souls:key"), Ref::New(0), spot(6, None)),
    ];
    if let Op::Place { fields, .. } = &mut ops[2] {
        fields.insert(30, own.to_value());
    }
    // A thing that borrows the crate's entry (field 27, as a Mars thing names its map row) gets that entry's fields.
    if let Op::Place { fields, .. } = &mut ops[3] {
        fields.insert(
            crate::forms::amounts::F_ENTRY,
            Value::Text(Name::new("souls:crate").expect("a name")),
        );
    }
    let c = commit_at(&mut w, ops);
    parts.push(c.part.stored().to_vec());
    let (room, plain, set, borrows) = (c.names[&0], c.names[&1], c.names[&2], c.names[&3]);
    let fields = |w: &W, n: Id| {
        w.live
            .tree()
            .node(w.live.tree().handle(n).expect("placed"))
            .expect("a node")
            .fields()
            .clone()
    };
    let three = |w: &W, n: Id, f: u64| Timed::from_value(&fields(w, n)[&f]).expect("three numbers");
    assert_eq!(
        three(&w, plain, 28),
        Timed {
            value: 4_000_000,
            per_s: -15,
            set_us: day30
        }
    );
    assert_eq!(
        three(&w, plain, 30),
        Timed {
            value: 0,
            per_s: 1,
            set_us: day30
        }
    );
    let water = Bounds {
        min: Some(0),
        max: Some(4_000_000),
    };
    assert_eq!(three(&w, plain, 28).at(water, day30), Ok(4_000_000));
    assert_eq!(
        three(&w, plain, 28).at(water, day30 + 6_000_000_000),
        Ok(3_910_000),
        "-15 a second for 6,000 s"
    );
    assert_eq!(three(&w, set, 30), own, "the place's own value wins");
    assert_eq!(three(&w, set, 28).set_us, day30);
    assert_eq!(
        three(&w, borrows, 28),
        three(&w, plain, 28),
        "by its borrowed entry"
    );
    assert!(
        !fields(&w, room).contains_key(&28),
        "a kind with no timed field"
    );

    // Undone and redone: the same thing, with the same three numbers.
    let placed = w.hashes(&[room, plain, set]);
    let before = fields(&w, plain);
    let r = w.undo(&mut ok()).expect("undone");
    parts.push(r.part.stored().to_vec());
    assert_eq!(w.hashes(&[plain]), vec![None]);
    let r = w.redo().expect("redone");
    parts.push(r.part.stored().to_vec());
    assert_eq!(w.hashes(&[room, plain, set]), placed);
    assert_eq!(
        fields(&w, plain),
        before,
        "redo replays the create as written"
    );

    // The log replayed on a fresh replica: the same state.
    let mut fresh =
        Replica::start(&fixture_bytes(FIXTURE_HEADER).expect("bytes")).expect("a replica");
    for p in &parts {
        fresh.apply_bytes(p).expect("replayed");
    }
    assert_eq!(state_hash(fresh.tree()).expect("a hash"), w.state());
}

/// #8380: rows into a field of rows (a land edit's terrain tiles) are written as the rows they change, and their undo
/// and redo as the rows they put back: no part carries the whole field, and each leaves the field as a set would.
#[test]
fn a_rows_edit_and_its_undo_and_redo_carry_only_the_rows_they_change() {
    const ROWS: u64 = 90;
    let mut w = W::new(KEPT_MOST);
    let (_, cr, _, _) = w.furnish(None);
    let row = |k: u64, b: u8| {
        Value::Array(vec![
            Value::Uint(k),
            Value::Uint(0),
            Value::Bytes(vec![b; 4096]),
        ])
    };
    let whole = |b: &[u8]| Value::Array((0..64).map(|k| row(k, b[k as usize])).collect());
    let held = |w: &W| {
        let tree = w.live.tree();
        tree.node(tree.handle(cr).expect("the crate"))
            .expect("the crate")
            .fields()
            .get(&ROWS)
            .cloned()
    };
    let rows_of = |part: &Part| -> Vec<(Id, u64, Vec<Value>)> {
        part.effects
            .iter()
            .flat_map(|e| e.changes())
            .filter_map(|c| match &c.change {
                Change::Rows { node, field, rows } => Some((*node, *field, rows.clone())),
                _ => None,
            })
            .collect()
    };
    // The rows a part carries for rows that went from `was` to `now`: whole, or as their changed cells where this
    // run writes cells rows (`replica::edit::cells::writing`, off unless a run turns it on by name).
    let carried = |was: [Value; 2], now: [Value; 2]| -> Vec<Value> {
        let arr = |v: &Value| match v {
            Value::Array(a) => a.clone(),
            _ => unreachable!(),
        };
        was.iter()
            .zip(&now)
            .map(|(a, b)| {
                replica::edit::cells::writing()
                    .then(|| replica::edit::cells::write(&arr(a), &arr(b)))
                    .flatten()
                    .unwrap_or_else(|| b.clone())
            })
            .collect()
    };
    let (old, new) = ([row(5, 1), row(40, 1)], [row(5, 2), row(40, 3)]);
    let before = vec![1u8; 64];
    w.edit(
        vec![Op::Set {
            node: Ref::Node(cr),
            field: ROWS,
            to: whole(&before),
        }],
        None,
    );
    let mut after = before.clone();
    after[5] = 2;
    after[40] = 3;
    // Three rows sent, one the same as the field holds: the part carries the two that differ.
    let c = w.edit(
        vec![Op::Rows {
            node: Ref::Node(cr),
            field: ROWS,
            rows: vec![row(5, 2), row(40, 3), row(7, 1)],
        }],
        None,
    );
    assert_eq!(
        rows_of(&c.part),
        vec![(cr, ROWS, carried(old.clone(), new.clone()))]
    );
    assert!(
        c.part.stored().len() < 16 << 10,
        "{} bytes",
        c.part.stored().len()
    );
    assert_eq!(held(&w), Some(whole(&after)));
    let r = w.undo(&mut ok()).expect("undone");
    assert_eq!(
        rows_of(&r.part),
        vec![(cr, ROWS, carried(new.clone(), old.clone()))]
    );
    assert!(
        r.part.stored().len() < 16 << 10,
        "{} bytes",
        r.part.stored().len()
    );
    assert_eq!(held(&w), Some(whole(&before)), "the rows before it");
    let r = w.redo().expect("redone");
    assert_eq!(
        rows_of(&r.part),
        vec![(cr, ROWS, carried(old.clone(), new.clone()))]
    );
    assert_eq!(held(&w), Some(whole(&after)));
    // A row the field does not hold is added: the field is set whole, as before.
    let c = w.edit(
        vec![Op::Rows {
            node: Ref::Node(cr),
            field: ROWS,
            rows: vec![row(64, 9)],
        }],
        None,
    );
    assert!(rows_of(&c.part).is_empty(), "a row added is a set");
    assert_eq!(
        held(&w).map(|v| match v {
            Value::Array(r) => r.len(),
            _ => 0,
        }),
        Some(65)
    );
}

// --- What the creator is told (#8862) ---------------------------------------------------------------------------------

#[test]
fn the_kept_edits_say_what_they_did_where_and_what_an_undo_took_back() {
    let mut w = W::new(KEPT_MOST);
    let (room, cr, key, _) = w.furnish(Some("walls"));
    let h = w.header.clone();
    let box_kind = kind(&h, "souls:crate");
    let closes = |t: &Tree, parent: Id| {
        let n = t.handle(parent).and_then(|h| t.node(h));
        n.is_some_and(|n| *n.kind() == box_kind)
    };
    // A key out of the crate, as the world records an edit: with its own rule of what is closed.
    let edit = |w: &mut W, ops: Vec<Op>| {
        let edit = Edit {
            claim: None,
            intent: w.intents.mint().expect("an id"),
            actor: w.creator(),
            planned: w.live.version(),
            ops,
        };
        let copy = w.live.frozen();
        let planned = plan(check(edit, &copy, &w.world).expect("checked"), &copy, None);
        let planned = planned.expect("planned");
        w.at += 1_000;
        let reads = planned.checked.reads.iter().map(|(_, id)| *id);
        let before = Before::of(w.live.tree(), reads).closing(w.live.tree(), &closes);
        let c = commit(&mut w.live, &mut w.minter, &planned, &[], w.at).expect("committed");
        w.history
            .record_told(&before, &w.live, &c.part, None, &closes);
        c
    };
    edit(
        &mut w,
        vec![Op::Remove {
            node: Ref::Node(key),
        }],
    );
    let again = place(0, &kind(&h, "souls:key"), Ref::Node(cr), spot(0, Some(1)));
    let new = edit(&mut w, vec![again]).names[&0];
    let name = |s: &str| Name::new(s).unwrap();
    let in_crate = Some((cr, name("souls:crate")));
    let thing = |did, node, kind: &str, parent: &Option<(Id, Name)>, closed| Thing {
        did,
        node,
        kind: name(kind),
        parent: parent.clone(),
        closed,
    };

    let (told, older) = w.history.told(0, 64);
    assert_eq!((told.len(), older), (3, 0));
    let placed = thing(Did::Placed, new, "souls:key", &in_crate, true);
    assert_eq!(told[0].things, std::slice::from_ref(&placed));
    let removed = thing(Did::Removed, key, "souls:key", &in_crate, true);
    assert_eq!(told[1].things, [removed], "a thing that is gone is named");
    // What was placed with things in it is one thing, and the build's step it was.
    let at_root = Some((w.root, name("souls:place")));
    let furnished = thing(Did::Placed, room, "souls:room", &at_root, false);
    assert_eq!(told[2].things, [furnished]);
    let step = told[2].step.clone().expect("a step");
    assert_eq!(step, ("house".to_owned(), "walls".to_owned()));
    assert!(told[0].at > told[1].at && told[1].at > told[2].at);
    assert!(told.iter().all(|e| e.state == State::Made));

    // An undo and its redo are the same edit, told as it was made, with when it turned.
    let undo = w.undo(&mut ok()).expect("undone");
    let (now, _) = w.history.told(0, 64);
    assert_eq!((now.len(), now[0].state), (3, State::Undone));
    assert_eq!(
        now[0].things,
        std::slice::from_ref(&placed),
        "what the undo took back"
    );
    assert_eq!(
        (now[0].first, now[0].turned),
        (first(&undo.part), Some(w.at))
    );
    assert_eq!(now[0].at, told[0].at);
    assert_eq!(now[1], told[1], "the next an undo takes back");
    w.redo().expect("redone");
    let (now, _) = w.history.told(0, 64);
    assert_eq!(
        (now[0].state, &now[0].things),
        (State::Redone, &vec![placed])
    );

    // Page by page, and nothing once it is no longer kept.
    let (page, older) = w.history.told(0, 2);
    assert_eq!((page.len(), older), (2, 1));
    let (rest, older) = w.history.told(page[1].first, 2);
    assert_eq!((rest, older), (vec![told[2].clone()], 0));
    assert_eq!(w.history.told(999_999, 2), (Vec::new(), 0));
    assert_eq!(History::default().told(0, 64), (Vec::new(), 0));

    // A thing that goes together with the closed container it is in is still told as in one, and who did it is named.
    let gone = |id| Op::Remove {
        node: Ref::Node(id),
    };
    edit(&mut w, vec![gone(new), gone(cr)]);
    let (told, _) = w.history.told(0, 1);
    let removed = thing(Did::Removed, new, "souls:key", &in_crate, true);
    assert_eq!(told[0].things[0], removed);
    let its_crate = &told[0].things[1];
    assert_eq!((its_crate.node, its_crate.closed), (cr, false));
    let Actor::Creator(me) = w.creator() else {
        panic!("a creator")
    };
    assert_eq!((told[0].by, told[0].turned_by), (Some(me), None));
    w.undo(&mut ok()).expect("undone");
    assert_eq!(w.history.told(0, 1).0[0].turned_by, Some(me));
}

#[test]
fn an_edit_of_many_things_is_told_with_the_first_of_them_and_a_count() {
    let mut w = W::new(KEPT_MOST);
    let (room, ..) = w.furnish(None);
    let h = w.header.clone();
    let many = 2 * THINGS_MOST as u64 + 1;
    let ops = (0..many)
        .map(|n| {
            let at = spot(10 * (n as i64 + 1), None);
            place(n, &kind(&h, "souls:crate"), Ref::Node(room), at)
        })
        .collect();
    w.edit(ops, None);
    let (told, _) = w.history.told(0, 1);
    assert_eq!(told[0].things.len(), THINGS_MOST);
    assert_eq!(told[0].more, many - THINGS_MOST as u64);
}
