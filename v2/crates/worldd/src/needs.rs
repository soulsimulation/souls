//! A form's needs checked by the world at commit (#3888): the world is the authority, never the client's check. At
//! an act's commit ([`crate::acts::Acts::start`]), after who may, every need of the form is decided by R2's one
//! evaluator ([`replica::rules::decide_parts`], the function the client's check and a page run in WASM) over the
//! world's own live state: the tree's fields, links and slots, the bodies' seats and hands. An unmet need is refused
//! by its reason's name (`not_linked`, `slot_taken`, ...), with words from the need in the detail ([`words`], #8188),
//! before any effect, walk or reservation. A resend of an intent already accepted is not checked again: its run, or its receipt, stands.
//!
//! This module only states the world as R2's input (`{kinds, act, state, asker}`, the asker the world, who sees
//! everything); it decides nothing itself. What it states:
//!
//! - **Nodes**: the thing, every thing argument, the place a `state` need reads through a link, the things in the
//!   actor's hands, and for a `most_per` need the thing's parent and its children of the same kind. Each as `{kind,
//!   fields, links, slots}`: fields by the entry's names (an `enum` by its bare value, a `bool` as true or false, a
//!   `timed` as its three numbers), links by the entry's link names with their far ends (the actor's own Soul stated
//!   as the actor's body, so `end: actor` reads the actor), slots by name with their occupants: a body a seat holds
//!   (B3's table) and the tree's children in that slot.
//! - **The actor**: its body, with its family's hands, each its occupant or null; a two-handed thing fills a second;
//!   and, held in a seat, the posture it holds it in (`fields.posture`: `sit`, `lie` or `stand`, its stance, #7274).
//!
//! `within_reach` is not decided here: commit comes before the form's own walk, and reach is measured by the world's
//! move at its start, from the body's edge (C22, `out-of-reach` by name). The other needs are decided as the form
//! states them, by their own index.
//!
//! **A hand step with no way there** ([`hand_reach`], #4086): a form whose hand step (a `take` or a `put` that names
//! no move, [`Step::Hand`]) has no walk and no move before it is done where the body stands, and nothing after commit
//! measures a reach. So the world measures it at commit, for every such form: a thing beyond the body's reach (a
//! form's reach, `crate::acts::within_reach`) is refused `out_of_reach`, the walk to it named as what would work.
//! A bare `take` of a thing not in the hand is never one now (#4118): its binding walks to the thing first, and the
//! runner measures the reach again at the hand step's contact (`out-of-reach`), so what is left here is a bare `put`
//! and a form done on a thing already held.
//!
//! Deterministic: ordered maps only, no clock but the world's `now`, no float.

use std::collections::BTreeMap;

use replica::effects::Refusal;
use replica::encode::Value as Cbor;
use replica::ids::Id;
use replica::pose::Vec3;
use replica::rules::json::Value;
use replica::rules::{REASONS, decide_parts};
use replica::time::Micros;
use replica::tree::Tree;
use skills::form_runner::{Arg, Args, Step};

use crate::bodies::Bodies;

/// The type of a body's link to its Soul (contract T2).
const BODY_OF: &str = "souls:body-of";

/// The need the world leaves to the move (see the module doc).
const AT_THE_MOVE: &str = "within_reach";

/// A node's key in R2's input: its whole id, so two nodes never share one.
fn key(id: Id) -> String {
    let s = id.scope().0;
    let mut out = String::with_capacity(48);
    for b in s {
        out.push_str(&format!("{b:02x}"));
    }
    out.push(':');
    out.push_str(&id.counter().to_string());
    out
}

fn plain(kind: &str) -> &str {
    kind.split_once('@').map_or(kind, |(p, _)| p)
}

/// The kind a form's link is named by: its entry's (#7616), as its link effect names it and who-may reads it
/// (`sim::forms::may`), so a thing that borrows an entry holds the links that entry's forms made; the node's own kind
/// only for an entry that names none.
fn link_kind<'a>(entry: &'a Value, node_kind: &'a str) -> &'a str {
    entry
        .get("kind")
        .and_then(Value::str)
        .unwrap_or_else(|| plain(node_kind))
}

fn int(v: &Cbor) -> Option<i128> {
    match v {
        Cbor::Uint(n) => Some(i128::from(*n)),
        Cbor::Nint(n) => Some(-1 - i128::from(*n)),
        _ => None,
    }
}

/// A stored field as R2 reads it, by the entry's type for it. Words are never read: a text field reads as its words'
/// reference once written (`{21: id}`, K16) and null once cleared (`{}`), as the candidate checker reads it (#3911), so
/// a need on `not: null` tells set from empty on the world as on the client (#5964).
fn field(def: &Value, v: &Cbor, now: Micros) -> Option<Value> {
    match (def.get("type").and_then(Value::str), v) {
        (Some("text"), Cbor::Map(m)) => Some(
            m.get(&replica::audience::REFERENCE)
                .and_then(|r| replica::effects::read_id(r).ok())
                .map_or(Value::Null, |id| Value::s(&replica::world_model::show(id))),
        ),
        (Some("bool"), v) => int(v).map(|n| Value::Bool(n != 0)),
        (Some("enum"), Cbor::Text(n)) => {
            let s = n.as_str();
            Some(Value::s(s.split_once(':').map_or(s, |(_, b)| b)))
        }
        (Some("timed"), Cbor::Array(a)) => match a.as_slice() {
            [value, per_s, set_us] => Some(Value::object([
                ("value", Value::Int(int(value)?)),
                ("per_s", Value::Int(int(per_s)?)),
                ("set_us", Value::Int(int(set_us)?)),
            ])),
            _ => None,
        },
        (Some("timed"), v) => Some(Value::object([
            ("value", Value::Int(int(v)?)),
            ("per_s", Value::Int(0)),
            ("set_us", Value::Int(i128::from(now))),
        ])),
        (_, v) => int(v).map(Value::Int),
    }
}

/// The world's input to R2, built for one act.
struct State<'a> {
    tree: &'a Tree,
    bodies: Option<&'a Bodies>,
    kinds: &'a Value,
    /// The actor's body and its Soul.
    body: Id,
    soul: Option<Id>,
    now: Micros,
    nodes: BTreeMap<String, Value>,
    /// The records of the kinds the world defines that the act reads (a creator's, #7636), by plain name: R2 reads
    /// them as it reads the world's entries.
    defined: BTreeMap<String, Value>,
}

impl State<'_> {
    fn entry(&self, kind: &str) -> Option<&Value> {
        self.kinds.get(plain(kind))
    }

    /// The far end of a link as R2 reads it: the actor's own Soul is the actor (its body).
    fn end(&self, other: Id) -> Value {
        if Some(other) == self.soul {
            Value::Str(key(self.body))
        } else {
            Value::Str(key(other))
        }
    }

    /// Node `id` as `{kind, fields, links, slots}`, added once; a node not in the tree is left out.
    fn add(&mut self, id: Id) {
        let k = key(id);
        if self.nodes.contains_key(&k) || id == self.body {
            return;
        }
        if let Some(out) = self.record(id) {
            self.nodes.insert(k, Value::Obj(out));
        }
        if let Some(n) = self.tree.handle(id).and_then(|h| self.tree.node(h)) {
            let kind = plain(import_eden::entry_name(n.kind().as_str(), n.fields())).to_owned();
            if self.entry(&kind).is_none()
                && !self.defined.contains_key(&kind)
                && let Some(e) = replica::kinds::defined::entry_named(self.tree, n.kind().as_str())
            {
                self.defined.insert(kind, e);
            }
        }
    }

    /// Node `id` as `{kind, fields, links, slots}`; `None` for a node not in the tree.
    fn record(&self, id: Id) -> Option<Vec<(String, Value)>> {
        let n = self.tree.handle(id).and_then(|h| self.tree.node(h))?;
        // The entry the node goes by (#3980): one it borrows (field 27) names its fields, else its kind's.
        let kind = plain(import_eden::entry_name(n.kind().as_str(), n.fields())).to_owned();
        let mut out = vec![("kind".to_owned(), Value::s(&kind))];
        // A kind the world defines is read from its record as the world holds it (#7636), as `acts::entry_in` does.
        let entry = self
            .entry(&kind)
            .map(std::borrow::Cow::Borrowed)
            .or_else(|| {
                replica::kinds::defined::entry_named(self.tree, n.kind().as_str())
                    .map(std::borrow::Cow::Owned)
            });
        if let Some(entry) = entry {
            let stored = n.fields();
            let mut fields = Vec::new();
            for (name, def) in entry.get("state").and_then(Value::obj).unwrap_or(&[]) {
                let num = match def.get("n") {
                    Some(Value::Int(n)) => u64::try_from(*n).ok(),
                    _ => None,
                };
                if let Some(v) = num
                    .and_then(|n| stored.get(&n))
                    .and_then(|v| field(def, v, self.now))
                {
                    fields.push((name.clone(), v));
                }
            }
            let mut links = Vec::new();
            for (name, _) in entry.get("links").and_then(Value::obj).unwrap_or(&[]) {
                let ty = replica::audience::link_type(&kind, name);
                let ends: Vec<Value> = self
                    .tree
                    .links_at(id)
                    .iter()
                    .filter(|e| self.tree.ty(e).as_str() == ty)
                    .map(|e| self.end(e.other))
                    .collect();
                links.push((name.clone(), Value::Arr(ends)));
            }
            let children: Vec<(Option<u64>, Id)> = self
                .tree
                .handle(id)
                .and_then(|h| self.tree.children(h))
                .unwrap_or(&[])
                .iter()
                .filter_map(|c| self.tree.node(*c))
                .map(|c| (c.slot(), c.id()))
                .collect();
            let mut slots = Vec::new();
            for (i, (name, _)) in entry
                .get("slots")
                .and_then(Value::obj)
                .unwrap_or(&[])
                .iter()
                .enumerate()
            {
                let slot = i as u64 + 1;
                let mut in_it: Vec<Value> = Vec::new();
                // Every body in it: a slot of several places holds several (E16).
                for b in self
                    .bodies
                    .map(|b| b.slots.holders_in(id, slot))
                    .unwrap_or_default()
                {
                    in_it.push(Value::Str(key(b)));
                }
                for (s, c) in &children {
                    let c = Value::Str(key(*c));
                    if *s == Some(slot) && !in_it.contains(&c) {
                        in_it.push(c);
                    }
                }
                slots.push((name.clone(), Value::Arr(in_it)));
            }
            out.push(("fields".into(), Value::Obj(fields)));
            out.push(("links".into(), Value::Obj(links)));
            out.push(("slots".into(), Value::Obj(slots)));
            // Its pending timers and, for a ride under way, when its trip ends (#8184): the world's own next changes of
            // its fields, so a refusal says when waiting is the way out. A timer is named by its form as the world pins
            // it (`ns:form`); R2 reads the entry's own name.
            let timers: Vec<Value> = self
                .tree
                .timers_on(id)
                .map(|(t, s)| {
                    Value::object([
                        ("id", Value::Str(key(t))),
                        (
                            "form",
                            Value::s(
                                s.name
                                    .as_str()
                                    .rsplit_once(':')
                                    .map_or(s.name.as_str(), |(_, f)| f),
                            ),
                        ),
                        ("due_us", Value::Int(i128::from(s.due))),
                    ])
                })
                .collect();
            if !timers.is_empty() {
                out.push(("timers".into(), Value::Arr(timers)));
            }
            if let Some(at) = self.bodies.and_then(|b| b.slots.trip_ends_at(id, self.now)) {
                out.push(("trip_ends_us".into(), Value::Int(i128::from(at))));
            }
        }
        Some(out)
    }

    /// The actor's body: its family's hands, each its occupant (a child of the hand's slot) or null; a two-handed
    /// thing held fills a second hand. Returns what the hands hold.
    fn actor(&mut self) -> Vec<Id> {
        let hands: Vec<u64> = self
            .bodies
            .and_then(|b| b.runner.controller.claims(self.body))
            .map(|c| {
                sim::slots::hands::hands(c.family())
                    .iter()
                    .map(|h| h.slot)
                    .collect()
            })
            .unwrap_or_default();
        let mut held: Vec<Option<Id>> = hands
            .iter()
            .map(|s| sim::slots::hands::in_slot(self.tree, self.body, *s))
            .collect();
        let two = |s: &Self, t: Id| {
            let kind = s.tree.handle(t).and_then(|h| s.tree.node(h));
            kind.and_then(|n| s.entry(n.kind().as_str()).cloned())
                .and_then(|e| {
                    e.get("motion")
                        .and_then(|m| m.get("how"))
                        .and_then(Value::str)
                        .map(|h| h == "two_hands")
                })
                .unwrap_or(false)
        };
        let things: Vec<Id> = held.iter().flatten().copied().collect();
        for t in &things {
            if two(self, *t)
                && let Some(free) = held.iter_mut().find(|h| h.is_none())
            {
                *free = Some(*t);
            }
        }
        let hands = hands
            .iter()
            .zip(&held)
            .map(|(s, h)| (s.to_string(), h.map_or(Value::Null, |t| Value::Str(key(t)))))
            .collect();
        // A body that is a node of the tree is read as one (a form done on the body itself reads its kind).
        let mut out = self
            .record(self.body)
            .unwrap_or_else(|| vec![("kind".into(), Value::s("souls:body"))]);
        out.push(("hands".into(), Value::Obj(hands)));
        // A body a seat holds: the posture it holds it in, its `posture` field, so the rules give it its own seat only
        // for the posture a form asks (#7274, `sim::forms`).
        if let Some(stance) = self.bodies.and_then(|b| b.slots.stance(self.body)) {
            let word = match stance {
                sim::controller::Stance::Stand => "stand",
                sim::controller::Stance::Sit => "sit",
                sim::controller::Stance::Lie => "lie",
            };
            match out.iter_mut().find(|(k, _)| k == "fields") {
                Some((_, Value::Obj(fields))) => {
                    fields.retain(|(k, _)| k != "posture");
                    fields.push(("posture".into(), Value::s(word)));
                }
                _ => out.push((
                    "fields".into(),
                    Value::Obj(vec![("posture".into(), Value::s(word))]),
                )),
            }
        }
        self.nodes.insert(key(self.body), Value::Obj(out));
        things
    }
}

/// The form with the needs the world leaves to the move taken out, and the index each kept need had.
fn decided_needs(entry: &Value, form: &str) -> Option<(Value, Vec<usize>)> {
    let f = entry.get("forms")?.get(form)?;
    let needs = f.get("needs").and_then(Value::arr)?;
    if !needs
        .iter()
        .any(|n| n.get("need").and_then(Value::str) == Some(AT_THE_MOVE))
    {
        return None;
    }
    let kept: Vec<usize> = (0..needs.len())
        .filter(|i| needs[*i].get("need").and_then(Value::str) != Some(AT_THE_MOVE))
        .collect();
    let mut e = entry.clone();
    if let Value::Obj(o) = &mut e
        && let Some((_, Value::Obj(fs))) = o.iter_mut().find(|(k, _)| k == "forms")
        && let Some((_, Value::Obj(fo))) = fs.iter_mut().find(|(k, _)| k == form)
        && let Some((_, Value::Arr(ns))) = fo.iter_mut().find(|(k, _)| k == "needs")
    {
        *ns = kept.iter().map(|i| needs[*i].clone()).collect();
    }
    Some((e, kept))
}

/// Whether `body` meets every need of form `form` of `entry` (the thing `node`'s kind, with the act's complete
/// arguments `args`) as the world stands: `Ok`, or the first unmet need refused by its reason's name, with words from
/// the need in the detail ([`words`]). A need R2 cannot decide on the world's input is not
/// refused here (`unknown`). See the module doc.
#[allow(clippy::too_many_arguments)]
pub fn check(
    tree: &Tree,
    bodies: Option<&Bodies>,
    kinds: &Value,
    body: Id,
    node: Id,
    entry: &Value,
    form: &str,
    args: &Args,
    now: Micros,
) -> Result<(), Refusal> {
    let Some(f) = entry.get("forms").and_then(|fs| fs.get(form)) else {
        return Ok(());
    };
    if f.get("needs")
        .and_then(Value::arr)
        .is_none_or(<[Value]>::is_empty)
    {
        return Ok(());
    }
    let soul = tree
        .links_at(body)
        .iter()
        .find(|e| tree.ty(e).as_str() == BODY_OF)
        .map(|e| e.other);
    let mut s = State {
        tree,
        bodies,
        kinds,
        body,
        soul,
        now,
        nodes: BTreeMap::new(),
        defined: BTreeMap::new(),
    };
    let held = s.actor();
    s.add(node);
    for t in held {
        s.add(t);
    }
    let mut act_args = Vec::new();
    // This thing and every thing argument: what a `take` fix may name.
    let mut things = vec![node];
    for (name, a) in args {
        let v = match a {
            Arg::Name(n) => Value::s(n),
            Arg::Node(id) => {
                s.add(*id);
                things.push(*id);
                Value::Str(key(*id))
            }
            // A slot of another thing is R2's `{node, slot}`, the slot by its name in that thing's entry (E14b).
            Arg::Slot(id, n) => {
                s.add(*id);
                let name = tree
                    .handle(*id)
                    .and_then(|h| tree.node(h))
                    .and_then(|t| {
                        s.entry(import_eden::entry_name(t.kind().as_str(), t.fields()))
                            .and_then(|e| e.get("slots"))
                            .and_then(Value::obj)
                            .and_then(|o| o.get(usize::try_from(*n).ok()?.checked_sub(1)?))
                            .map(|(name, _)| name.clone())
                    })
                    .unwrap_or_else(|| n.to_string());
                Value::Obj(vec![
                    ("node".into(), Value::Str(key(*id))),
                    ("slot".into(), Value::Str(name)),
                ])
            }
            Arg::Text(id) => Value::Str(key(*id)),
            Arg::Int(n) => Value::Int(i128::from(*n)),
        };
        act_args.push((name.clone(), v));
    }
    let needs = f.get("needs").and_then(Value::arr).unwrap_or(&[]);
    // A `state` need read through a link reads the place at the link's far end; `most_per` reads the siblings.
    for n in needs {
        let what = n.get("need").and_then(Value::str);
        if what == Some("state")
            && let Some(link) = n.get("link").and_then(Value::str)
            && let Some(k) = tree.handle(node).and_then(|h| tree.node(h))
        {
            let ty = replica::audience::link_type(link_kind(entry, k.kind().as_str()), link);
            let far = tree
                .links_at(node)
                .iter()
                .find(|e| tree.ty(e).as_str() == ty)
                .map(|e| e.other);
            if let Some(far) = far {
                s.add(far);
            }
        }
        if what == Some("most_per")
            && let Some(parent) = tree
                .handle(node)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.parent())
        {
            let kind = tree
                .handle(node)
                .and_then(|h| tree.node(h))
                .map(|n| n.kind().clone());
            let children: Vec<Id> = tree
                .handle(parent)
                .and_then(|h| tree.children(h))
                .unwrap_or(&[])
                .iter()
                .filter_map(|c| tree.node(*c))
                .filter(|c| Some(c.kind()) == kind.as_ref())
                .map(|c| c.id())
                .take(replica::rules::MAX_SIBLINGS + 1)
                .collect();
            for c in &children {
                s.add(*c);
            }
            s.nodes.insert(
                format!("parent of {}", key(node)),
                Value::object([(
                    "children",
                    Value::Arr(children.iter().map(|c| Value::Str(key(*c))).collect()),
                )]),
            );
        }
    }
    let this_kind = tree
        .handle(node)
        .and_then(|h| tree.node(h))
        .map(|n| plain(import_eden::entry_name(n.kind().as_str(), n.fields())).to_owned())
        .unwrap_or_default();
    let narrowed = decided_needs(entry, form);
    let (form_entry, index): (&Value, Option<&[usize]>) = match &narrowed {
        Some((e, kept)) => (e, Some(kept)),
        None => (entry, None),
    };
    // The kinds R2 reads: the world's, with this kind's entry as this act binds it.
    let mut by_kind: Vec<(String, Value)> = Vec::new();
    by_kind.push((this_kind.clone(), form_entry.clone()));
    for n in s.nodes.values() {
        if let Some(k) = n.get("kind").and_then(Value::str)
            && k != this_kind
            && !by_kind.iter().any(|(x, _)| x == k)
            && let Some(e) = kinds.get(k).or_else(|| s.defined.get(k))
        {
            by_kind.push((k.to_owned(), e.clone()));
        }
    }
    let act = Value::Obj(vec![
        ("this".into(), Value::Str(key(node))),
        ("form".into(), Value::s(form)),
        ("args".into(), Value::Obj(act_args)),
    ]);
    let state = Value::Obj(vec![
        ("actor".into(), Value::Str(key(body))),
        ("nodes".into(), Value::Obj(s.nodes.into_iter().collect())),
        ("now_us".into(), Value::Int(i128::from(now))),
        ("moves".into(), Value::Obj(Vec::new())),
    ]);
    let asker = Value::object([("sees", Value::s("all"))]);
    let by_kind = Value::Obj(by_kind);
    let verdict = decide_parts(Some(&by_kind), Some(&act), Some(&state), Some(&asker));
    if verdict.get("verdict").and_then(Value::str) != Some("no") {
        return Ok(());
    }
    let reason = verdict.get("reason").and_then(Value::str).unwrap_or("");
    let what = verdict
        .get("detail")
        .and_then(|d| d.get("what"))
        .and_then(Value::str);
    // An argument the act does not give is the runner's own `arg-missing`, whichever need reads it.
    let name = if reason == "bad_input" && what == Some("argument_missing") {
        "arg-missing"
    } else {
        REASONS
            .iter()
            .find(|r| **r == reason)
            .copied()
            .unwrap_or("bad_input")
    };
    let i = match verdict.get("need") {
        Some(Value::Int(i)) => *i,
        _ => -1,
    };
    let i = usize::try_from(i)
        .ok()
        .map(|i| index.and_then(|k| k.get(i).copied()).unwrap_or(i));
    // The other body whose hand holds the thing a `take` fix names: its own to give, so no pick up is named.
    let holder = verdict
        .get("fix")
        .and_then(|f| f.get("thing"))
        .and_then(Value::str)
        .and_then(|t| things.iter().find(|id| key(**id) == t))
        .and_then(|id| {
            let n = tree.node(tree.handle(*id)?)?;
            let at = replica::pose::Frame {
                node: n.parent()?,
                slot: n.slot(),
            };
            sim::slots::hands::holder_other_than(&bodies?.runner.controller, at, body)
        })
        .map(replica::world_model::show);
    // The kinds the world itself defines (#7636), read only for a refused amount, whose way out may be their act, and a
    // count one act of this entry moves, which their act may move too (#8721).
    let need = i.and_then(|i| needs.get(i));
    let own = if matches!(reason, "not_enough" | "no_room")
        || sole_mover(entry, need, reason, &verdict).is_some()
    {
        Value::Obj(
            replica::kinds::defined::nodes(tree)
                .into_iter()
                .filter_map(|(_, full, bytes)| {
                    let d = replica::kinds::defined::stored(&full, &bytes)?;
                    Some((plain(&full).to_owned(), d.entry.clone()))
                })
                .collect(),
        )
    } else {
        Value::Null
    };
    let words = words(
        need,
        reason,
        &verdict,
        &Asked {
            entry,
            act: &act,
            state: &state,
            kinds: [&by_kind, kinds, &own],
            holder,
        },
    );
    // When the world itself changes the need's field (R2's `changes`, #8184): said after the words, its wait one more
    // way out beside the fix's step. A form the world starts is asked by nobody, so its refusal
    // (`souls:timer-refused`) names no step, and keeps the change as data.
    let changes = verdict.get("detail").and_then(|d| d.get("changes"));
    let by_world = f.get("who").and_then(Value::str) == Some("world");
    let words = match words.split_once("; next: ") {
        Some((said, _)) if by_world => said.to_owned(),
        _ => words,
    };
    let detail = match changes {
        Some(c) if by_world => format!(
            "{words} {}",
            Value::object([("changes", c.clone())]).to_json()
        ),
        Some(c) => match verdict
            .get("detail")
            .and_then(|d| d.get("field"))
            .and_then(Value::str)
            .and_then(|field| changes_said(field, c))
        {
            Some(when) => with_wait(&words, &when),
            None => words,
        },
        None => words,
    };
    // A body a seat holds is in the posture the hold keeps it in (its `posture`, stated above, #7274). A need of the
    // body's own posture that this one does not meet is the hold's to answer, as the hold refuses the legs of a move
    // not made from a seat (#4143): `resource-held`, naming what holds it and what frees it (#7192), not the posture.
    let own_posture = |n: &Value| {
        n.get("need").and_then(Value::str) == Some("state")
            && n.get("field").and_then(Value::str) == Some("posture")
            && n.get("of").is_none()
            && n.get("link").is_none()
    };
    if name == "field_differs"
        && node == body
        && i.and_then(|i| needs.get(i)).is_some_and(own_posture)
        && let Some(slots) = bodies.map(|b| &b.slots)
        && let Some(thing) = slots.held_by(body)
    {
        let held = match slots.stance(body) {
            Some(sim::controller::Stance::Lie) => "lying",
            Some(sim::controller::Stance::Stand) => "standing",
            _ => "sitting",
        };
        return Err(Refusal {
            name: "resource-held",
            detail: format!(
                "{} is held {held} by {} ({detail}); try again once that ends: a rise ends it",
                replica::world_model::show(body),
                replica::world_model::show(thing)
            ),
        });
    }
    Err(Refusal { name, detail })
}

/// An id as R2's input keys it (`key`: its whole scope, then its counter) in its short form, `aa:3`, as every other
/// refusal shows one and the client names it; any other text as it is.
fn short(s: &str) -> String {
    match s.split_once(':') {
        Some((scope, n))
            if scope.len() == 32
                && scope.bytes().all(|b| b.is_ascii_hexdigit())
                && !n.is_empty()
                && n.bytes().all(|b| b.is_ascii_digit()) =>
        {
            format!("{}:{n}", &scope[..2])
        }
        _ => s.to_owned(),
    }
}

/// A value of a refusal's detail as words: text bare, ids short, a list by commas, a timed field by its value.
fn said(v: &Value) -> String {
    match v {
        Value::Null => "nothing".to_owned(),
        Value::Bool(b) => if *b { "yes" } else { "no" }.to_owned(),
        Value::Int(n) => n.to_string(),
        Value::Num(n) => n.clone(),
        Value::Str(s) => short(s),
        Value::Arr(a) if a.is_empty() => "none".to_owned(),
        Value::Arr(a) => a.iter().map(said).collect::<Vec<_>>().join(", "),
        Value::Obj(_) if v.get("value").is_some() && v.get("per_s").is_some() => {
            v.get("value").map(said).unwrap_or_default()
        }
        Value::Obj(o) => o
            .iter()
            .map(|(k, v)| format!("{} {}", k.replace('_', " "), said(v)))
            .collect::<Vec<_>>()
            .join(", "),
    }
}

/// What a field of the thing is wanted to be, from a `field_differs` detail's `wanted` (`is`, `not`, `at_least`,
/// `at_most`), as words: "be silent", "not be covered", "be at least 101".
fn wanted(w: Option<&Value>) -> String {
    let parts: Vec<String> = w
        .and_then(Value::obj)
        .unwrap_or(&[])
        .iter()
        .map(|(k, v)| match k.as_str() {
            "is" => format!("be {}", said(v)),
            "not" => format!("not be {}", said(v)),
            "at_least" => format!("be at least {}", said(v)),
            "at_most" => format!("be at most {}", said(v)),
            other => format!("{} {}", other.replace('_', " "), said(v)),
        })
        .collect();
    if parts.is_empty() {
        "be otherwise".to_owned()
    } else {
        parts.join(" and ")
    }
}

/// Several names as words: "back left, back right and front left".
fn listed(names: &[String]) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// The act a refusal answers, and the world it was decided on, as [`words`] reads them: R2's own input.
struct Asked<'a> {
    entry: &'a Value,
    act: &'a Value,
    state: &'a Value,
    /// The kinds by name: those R2 was given, every one the world is built with, and those the world itself defines
    /// (#7636; read only for a refused amount or a count one act moves, which look for an act among them all).
    kinds: [&'a Value; 3],
    /// The other body holding the thing R2's `take` fix names, by its short id.
    holder: Option<String>,
}

impl Asked<'_> {
    fn node(&self, id: Option<&Value>) -> Option<&Value> {
        self.state.get("nodes")?.get(id?.str()?)
    }

    fn is_this(&self, id: &Value) -> bool {
        self.act.get("this") == Some(id)
    }

    /// Whether the actor is one of `ends`: R2's input states its own Soul as its body.
    fn is_among(&self, ends: &[Value]) -> bool {
        self.state
            .get("actor")
            .is_some_and(|me| ends.iter().any(|e| e == me))
    }

    /// The ends of a link of this thing, or what is in a slot of a thing.
    fn ends(&self, id: Option<&Value>, map: &str, name: &str) -> &[Value] {
        self.node(id)
            .and_then(|n| n.get(map))
            .and_then(|m| m.get(name))
            .and_then(Value::arr)
            .unwrap_or(&[])
    }

    /// The actor's free hands and all its hands; `None` where they are not stated.
    fn hands(&self) -> Option<(usize, usize)> {
        let hands = self.node(self.state.get("actor"))?.get("hands")?.obj()?;
        let free = hands.iter().filter(|(_, v)| matches!(v, Value::Null));
        Some((free.count(), hands.len()))
    }

    /// The hands a thing of kind `kind` fills when held (its entry's `motion`; one where that is not said); `None` for
    /// one no hand carries.
    fn fills(&self, kind: &str) -> Option<usize> {
        let how = self
            .kinds
            .iter()
            .find_map(|k| k.get(kind))
            .and_then(|e| e.get("motion"))
            .and_then(|m| m.get("how"))
            .and_then(Value::str);
        match how {
            None | Some("one_hand") => Some(1),
            Some("two_hands") => Some(2),
            Some(_) => None,
        }
    }

    /// An argument's value as words: a slot by its name, and whose it is when not this thing's.
    fn arg(&self, v: &Value) -> String {
        match (v.get("node"), v.get("slot")) {
            (Some(n), Some(slot)) if self.is_this(n) => said(slot),
            (Some(n), Some(slot)) => format!("{} of {}", said(slot), said(n)),
            _ => said(v),
        }
    }

    /// Whether form `form` of this thing, asked now with the same arguments, is refused on what R2 was given for the act
    /// asked (#8531): a step refused at once is no way out. Not refused where R2 cannot say (no kinds, an argument or
    /// a thing the other form reads that this input lacks).
    fn refused_now(&self, form: &str) -> bool {
        let (Some(_), Some(act)) = (self.kinds[0].obj(), self.act.obj()) else {
            return false;
        };
        let act = Value::Obj(
            act.iter()
                .map(|(k, v)| {
                    let v = if k == "form" {
                        Value::s(form)
                    } else {
                        v.clone()
                    };
                    (k.clone(), v)
                })
                .collect(),
        );
        let asker = Value::object([("sees", Value::s("all"))]);
        let v = decide_parts(
            Some(self.kinds[0]),
            Some(&act),
            Some(self.state),
            Some(&asker),
        );
        v.get("verdict").and_then(Value::str) == Some("no")
            && v.get("reason").and_then(Value::str) != Some("bad_input")
    }

    /// #8531: the act offered here that moves field `field` of thing `node` up (`up`: refills it) or down (empties
    /// it), as the step to take next. A form of this thing first: one that moves an amount into or out of `node`
    /// (itself, or the thing an argument names, as this act gives that argument or the form selects one of its kind),
    /// or sets its own field by a step that way. Else a form of `node` itself, said with the thing it is done on. Never
    /// the form asked, and only forms an actor starts. `None`: none of these does (another kind's act, a fire's or a
    /// tap's, is [`Self::moved_elsewhere`]'s to find).
    fn moves_field(&self, node: &Value, field: &str, up: bool) -> Option<String> {
        let this = self.act.get("this")?;
        let asked = self.act.get("form").and_then(Value::str);
        let given = self.act.get("args");
        let kind = self
            .node(Some(node))
            .and_then(|n| n.get("kind"))
            .and_then(Value::str);
        // The thing an effect's end names: this thing, or an argument's.
        let end = |e: Option<&Value>, me: &Value, f: &Value| -> Option<Value> {
            match e? {
                Value::Str(s) if s == "this" => Some(me.clone()),
                v => {
                    let arg = v.get("arg").and_then(Value::str)?;
                    if let Some(g) = given.and_then(|g| g.get(arg)) {
                        return Some(g.clone());
                    }
                    let of = f.get("takes")?.get(arg)?.get("select")?.get("kind")?;
                    let is = match of {
                        Value::Arr(a) => a.iter().any(|k| k.str() == kind),
                        one => one.str() == kind,
                    };
                    (kind.is_some() && is).then(|| node.clone())
                }
            }
        };
        let moves = |f: &Value, me: &Value| {
            f.get("effects")
                .and_then(Value::arr)
                .unwrap_or(&[])
                .iter()
                .any(|e| match e.get("change").and_then(Value::str) {
                    Some("transfer") => {
                        let from = e.get("field").and_then(Value::str);
                        let into = e.get("into_field").and_then(Value::str).or(from);
                        let (at, f_at) = if up {
                            (e.get("into"), into)
                        } else {
                            (e.get("from"), from)
                        };
                        f_at == Some(field) && end(at, me, f).as_ref() == Some(node)
                    }
                    // A set of the field (by name, or by an argument naming one), on this thing or the thing an
                    // argument names: a step that way (`by`), or a value (`to`): a whole number above 0 refills, 0
                    // empties, and one an argument gives may do either.
                    Some("set") if e.get("rate").is_none() => {
                        let on = ["of", "node", "on"].iter().find_map(|k| e.get(k));
                        let target = match on {
                            Some(at) => end(Some(at), me, f),
                            None => Some(me.clone()),
                        };
                        let named = match e.get("field") {
                            Some(Value::Str(s)) => s == field,
                            Some(v) => v.get("arg").is_some(),
                            None => false,
                        };
                        let way = match (e.get("by"), e.get("to")) {
                            (Some(Value::Int(b)), _) => *b != 0 && (*b > 0) == up,
                            (_, Some(Value::Int(t))) => {
                                if up {
                                    *t > 0
                                } else {
                                    *t == 0
                                }
                            }
                            (_, Some(to)) => to.get("arg").is_some(),
                            _ => false,
                        };
                        named && way && target.as_ref() == Some(node)
                    }
                    _ => false,
                })
        };
        let offered = |entry: &Value, me: &Value, own: bool| -> Option<String> {
            let forms = entry.get("forms").and_then(Value::obj)?;
            let mut names: Vec<&(String, Value)> = forms.iter().collect();
            names.sort_by(|a, b| a.0.cmp(&b.0));
            names.into_iter().find_map(|(name, f)| {
                (!(own && Some(name.as_str()) == asked)
                    && f.get("starts").and_then(Value::str) == Some("act")
                    && moves(f, me)
                    && !(own && self.refused_now(name)))
                .then(|| name.clone())
            })
        };
        if let Some(name) = offered(self.entry, this, true) {
            return Some(name);
        }
        if node == this {
            return None;
        }
        let entry = self.kinds.iter().find_map(|k| k.get(kind?))?;
        offered(entry, node, false).map(|name| format!("{name} on {}", said(node)))
    }

    /// #8721: the one act that moves this thing's own count the way the refused need asks ([`sole_mover`]), and whose it
    /// is, as a fact: "rises only by <form>, which is for its <link> (<ends>)". R2 names no fix there. Never that one of
    /// them may start it now, which this input cannot say (it holds no node for a link's other end), nor that asking
    /// again works. None where nobody holds the link, the actor does, or another kind's act moves it too.
    fn others_move(&self, (name, link, field, up): (&str, &str, &str, bool)) -> Option<String> {
        let this = self.act.get("this")?;
        let ends = self.ends(Some(this), "links", link);
        if ends.is_empty() || self.is_among(ends) || self.moved_elsewhere(this, field, up).is_ok() {
            return None;
        }
        let who: Vec<String> = ends.iter().map(said).collect();
        Some(format!(
            "{} only by {name}, which is for its {} ({})",
            if up { "rises" } else { "falls" },
            link.replace('_', " "),
            listed(&who)
        ))
    }

    /// #8531: where neither this thing nor `node` offers the act that moves `node`'s field `field` up or down
    /// ([`Self::moves_field`]), the act of another kind that does: one that takes a thing of `node`'s kind by an
    /// argument it selects by kind, and moves the amount into or out of it (a fire's toast of a skewer), said with the
    /// kind that offers it. `Err(open)` when none is found: `open` is whether some form of the kinds may still change
    /// that field of such a thing in a way not judged here (an end no kind is selected for, a rate, a field or value an
    /// argument gives, a form no actor starts), or the kinds are not known; only `false` lets the words say that no
    /// act does.
    fn moved_elsewhere(&self, node: &Value, field: &str, up: bool) -> Result<String, bool> {
        let kind = self
            .node(Some(node))
            .and_then(|n| n.get("kind"))
            .and_then(Value::str);
        // The world's own kinds are read when given (an object, empty for a world that defines none).
        let (Some(kind), Some(_), Some(_)) = (kind, self.kinds[1].obj(), self.kinds[2].obj())
        else {
            return Err(true);
        };
        let mut all: Vec<&(String, Value)> = self
            .kinds
            .iter()
            .flat_map(|k| k.obj().unwrap_or(&[]))
            .collect();
        // Every entry is judged, never one per name: the revisions of a kind the world defines share a plain name, and
        // an act only the newer has is an act the world offers.
        all.sort_by(|a, b| a.0.cmp(&b.0));
        // Whether the end `e` of an effect of form `f` of kind `of` is a thing of `kind`, and is an argument's:
        // `None` where the entry does not say which kinds the end may be.
        let at = |e: Option<&Value>, of: &str, f: &Value| -> Option<(bool, bool)> {
            match e {
                None => Some((of == kind, false)),
                Some(Value::Str(s)) if s == "this" => Some((of == kind, false)),
                Some(v) => {
                    let arg = v.get("arg").and_then(Value::str)?;
                    let kinds = f.get("takes")?.get(arg)?.get("select")?.get("kind")?;
                    let is = match kinds {
                        Value::Str(s) => s == kind,
                        Value::Arr(a) => a.iter().any(|k| k.str() == Some(kind)),
                        _ => return None,
                    };
                    Some((is, true))
                }
            }
        };
        // This thing's own forms were [`Self::moves_field`]'s to name: one found here was passed over there (the form
        // asked, or one refused now), so it is no step, and no ground to say that no act does.
        let this = self
            .node(self.act.get("this"))
            .and_then(|n| n.get("kind"))
            .and_then(Value::str);
        let mut open = false;
        for (of, entry) in all {
            let forms = entry.get("forms").and_then(Value::obj).unwrap_or(&[]);
            let mut forms: Vec<&(String, Value)> = forms.iter().collect();
            forms.sort_by(|a, b| a.0.cmp(&b.0));
            for (name, f) in forms {
                let by_actor = f.get("starts").and_then(Value::str) == Some("act");
                for e in f.get("effects").and_then(Value::arr).unwrap_or(&[]) {
                    // (the end the amount arrives at or leaves, whether the effect surely moves it that way)
                    let (end, sure) = match e.get("change").and_then(Value::str) {
                        Some("transfer") => {
                            let from = e.get("field").and_then(Value::str);
                            let into = e.get("into_field").and_then(Value::str).or(from);
                            let (end, moved) = if up {
                                (e.get("into"), into)
                            } else {
                                (e.get("from"), from)
                            };
                            if moved != Some(field) {
                                continue;
                            }
                            (end, true)
                        }
                        Some("set") => {
                            let named = match e.get("field") {
                                Some(Value::Str(s)) if s == field => true,
                                Some(Value::Str(_)) | None => continue,
                                Some(_) => false,
                            };
                            let way = match (e.get("by"), e.get("to")) {
                                (Some(Value::Int(b)), _) => {
                                    (*b != 0 && (*b > 0) == up).then_some(true)
                                }
                                (_, Some(Value::Int(t))) => {
                                    (if up { *t > 0 } else { *t == 0 }).then_some(true)
                                }
                                (_, Some(Value::Bool(_) | Value::Str(_))) => None,
                                _ => Some(false),
                            };
                            let Some(way) = way else { continue };
                            let end = ["of", "node", "on"].iter().find_map(|k| e.get(k));
                            (end, named && way && e.get("rate").is_none())
                        }
                        _ => continue,
                    };
                    match at(end, of, f) {
                        Some((false, _)) => {}
                        Some((true, true)) if sure && by_actor && Some(of.as_str()) != this => {
                            // Whether the world holds a thing of that kind is not read here: said as it is.
                            return Ok(format!("{name}, an act of {of} (find one)"));
                        }
                        _ => open = true,
                    }
                }
            }
        }
        Err(open)
    }

    /// What R2's fix for a refusal says to do next, as words: the same form with the arguments that differ, another
    /// form with the arguments it needs given (R2's `takes`, their names), or a hand or walk step by the client's own
    /// command for it (`pick_up`, as the client's `take` step is asked). A thing in another's hand names its holder's
    /// give, or the wait, instead (#8721). None where the step would be refused in turn: more hands than the body has.
    fn next(&self, fix: Option<&Value>) -> Option<String> {
        let fix = fix?;
        if let Some(form) = fix.get("form").and_then(Value::str) {
            let given = self.act.get("args");
            let other: Vec<String> = fix
                .get("args")
                .and_then(Value::obj)
                .unwrap_or(&[])
                .iter()
                .filter(|(k, v)| given.and_then(|g| g.get(k)) != Some(v))
                .map(|(k, v)| format!("{k} {}", self.arg(v)))
                .collect();
            if !other.is_empty() {
                return Some(format!("{form} with {}", listed(&other)));
            }
            let takes: Vec<String> = fix
                .get("takes")
                .and_then(Value::arr)
                .unwrap_or(&[])
                .iter()
                .filter_map(Value::str)
                .map(|t| t.replace('_', " "))
                .collect();
            return Some(match takes.as_slice() {
                [] => form.to_owned(),
                many => format!("{form} (give its {})", many.join(" and ")),
            });
        }
        let step = fix.get("step").and_then(Value::str)?;
        let of = |k: &str| fix.get(k).map(said);
        Some(match step {
            "put" => "put down what you hold".to_owned(),
            "take" => {
                let thing = fix.get("thing");
                let kind = fix
                    .get("kind")
                    .or_else(|| self.node(thing)?.get("kind"))
                    .and_then(Value::str);
                let fills = kind.map_or(Some(1), |k| self.fills(k))?;
                // In another body's hand: a pick up would be refused in turn, so the way out is the holder's give,
                // in the words a take of the same thing is refused with (`held-by-another`, #8721); a give into
                // hands too full is refused too, so they are emptied first.
                let take = match &self.holder {
                    Some(h) => format!("ask {h} to give it, or wait until it is free"),
                    // A kind by its exact id, with no article, as every refusal names one.
                    None => format!(
                        "pick_up {}",
                        of("thing")
                            .or_else(|| of("kind"))
                            .unwrap_or_else(|| "it".to_owned())
                    ),
                };
                match self.hands() {
                    Some((_, all)) if all < fills => return None,
                    Some((free, _)) if free < fills => {
                        format!("put down what you hold, then {take}")
                    }
                    _ => take,
                }
            }
            "walk_to" => format!(
                "walk to {}",
                of("point")
                    .or_else(|| of("thing"))
                    .unwrap_or_else(|| "it".to_owned())
            ),
            other => other.replace('_', " "),
        })
    }
}

/// #8721: where a need on this thing's own whole-number field is short of its `at_least` or over its `at_most` and R2
/// names no fix: the one form of `entry` that moves the field that way, with the link its `who` names, the field and
/// whether it must rise. None where a second form may move it too (a field an argument names counts), where the one
/// does not surely move this thing's own (another thing's, a rate), or where the field changes by itself. A transfer
/// raises the field it lands in and lowers the one it comes out of (#8854).
fn sole_mover<'a>(
    entry: &'a Value,
    need: Option<&Value>,
    reason: &str,
    verdict: &'a Value,
) -> Option<(&'a str, &'a str, &'a str, bool)> {
    let d = verdict.get("detail")?;
    if reason != "field_differs"
        || !matches!(verdict.get("fix"), None | Some(Value::Null))
        || need.is_some_and(|n| n.get("link").is_some())
        || d.get("node").is_some()
    {
        return None;
    }
    let field = d.get("field")?.str()?;
    let (Value::Int(found), wanted) = (d.get("found")?, d.get("wanted")?) else {
        return None;
    };
    let up = match (wanted.get("at_least"), wanted.get("at_most")) {
        (Some(Value::Int(n)), _) if found < n => true,
        (_, Some(Value::Int(n))) if found > n => false,
        _ => return None,
    };
    if entry.get("state")?.get(field)?.get("type")?.str()? != "int" {
        return None;
    }
    // Whether an effect moves the field that way: by the sign of a step or the size of a value.
    let way = |e: &Value| match (e.get("by"), e.get("to")) {
        (Some(Value::Int(b)), _) => Some(*b != 0 && (*b > 0) == up),
        (_, Some(Value::Int(t))) => Some(t != found && (t > found) == up),
        _ => None,
    };
    let effects = |f: &'a Value| f.get("effects").and_then(Value::arr).unwrap_or(&[]);
    // Whether an effect moves this thing's own field that way: surely, surely not, or not said (none).
    let moves = |e: &Value| -> Option<bool> {
        let change = e.get("change").and_then(Value::str);
        let mut named = e.get("field");
        let mut own = change == Some("set")
            && ["of", "node", "on", "rate"]
                .iter()
                .all(|k| e.get(k).is_none());
        let mut that_way = way(e);
        if change == Some("transfer") {
            let end = if up { "into" } else { "from" };
            if up {
                named = e.get("into_field").or(named);
            }
            own = e.get(end).and_then(Value::str) == Some("this");
            that_way = Some(true);
        }
        let named = named?;
        if named.str().is_some_and(|n| n != field) || that_way == Some(false) {
            return Some(false);
        }
        (own && named.str().is_some() && that_way == Some(true)).then_some(true)
    };
    let may = |e: &Value| e.get("field").is_some() && moves(e) != Some(false);
    let mut movers = entry
        .get("forms")?
        .obj()?
        .iter()
        .filter(|(_, f)| effects(f).iter().any(may));
    let (Some((name, f)), None) = (movers.next(), movers.next()) else {
        return None;
    };
    let surely = effects(f).iter().any(|e| moves(e) == Some(true));
    (surely && f.get("starts")?.str()? == "act").then_some((
        name.as_str(),
        f.get("who")?.get("link")?.str()?,
        field,
        up,
    ))
}

/// An unmet need's refusal in words from the need (#8188): what is wrong, the kind's own words for it (its `says`, read
/// from the entry's `text`), and the next step R2's fix names. Never the need's index or R2's JSON: an agent reads
/// these words and acts on them. `need` is the form's need R2 refused (none: the form as a whole), `verdict` R2's,
/// `asked` the act and the world R2 decided it on.
fn words(need: Option<&Value>, reason: &str, verdict: &Value, asked: &Asked) -> String {
    let d = verdict.get("detail");
    let get = |k: &str| d.and_then(|d| d.get(k));
    let text = |k: &str| get(k).map(said).unwrap_or_default();
    let of_need = |k: &str| need.and_then(|n| n.get(k)).and_then(Value::str);
    let by_actor = of_need("end") == Some("actor");
    let link = text("link");
    let this = asked.act.get("this");
    // The place a slot need wants is the actor's own already: no other place is its next step.
    let own_slot =
        reason == "slot_taken" && asked.is_among(asked.ends(get("node"), "slots", &text("slot")));
    // The act that refills or empties an amount (#8531), when the reason is one.
    let mut way = None;
    let mut out = match reason {
        // Several fields of the thing read together (a `sum`, whose `found` is the total, or an `any`).
        "field_differs" if get("fields").is_some() => {
            let names: Vec<String> = get("fields")
                .and_then(Value::arr)
                .unwrap_or(&[])
                .iter()
                .map(|f| said(f).replace('_', " "))
                .collect();
            let (names, want) = (listed(&names), wanted(get("wanted")));
            match get("found").and_then(Value::arr) {
                Some(each) => format!(
                    "its {names} are each {}; at least one must {want}",
                    each.first().map(said).unwrap_or_default()
                ),
                None => format!(
                    "its {names} together {} {}; they must {want}",
                    if get("after_moves").is_some() {
                        "would be"
                    } else {
                        "are"
                    },
                    text("found")
                ),
            }
        }
        "field_differs" => {
            // Whose field: the place a need reads through a link, another thing by its id, else the thing's own.
            let (whose, it) = match (of_need("link"), get("node")) {
                (Some(l), _) => {
                    let l = l.replace('_', " ");
                    (format!("its {l}'s"), format!("its {l}"))
                }
                (None, Some(n)) => (format!("{}'s", said(n)), said(n)),
                _ => ("its".to_owned(), "it".to_owned()),
            };
            let field = text("field").replace('_', " ");
            let w = get("wanted");
            // What the act would make so already holds (R2's `already`, #8183): no act is needed.
            let already = matches!(get("already"), Some(Value::Bool(true)));
            match get("found") {
                Some(Value::Bool(found)) if already => format!(
                    "{it} is already {}{field}; nothing needs doing",
                    if *found { "" } else { "not " }
                ),
                Some(Value::Null) | None if already => {
                    format!("{whose} {field} is already empty; nothing needs doing")
                }
                Some(found) if already => {
                    format!(
                        "{whose} {field} is already {}; nothing needs doing",
                        said(found)
                    )
                }
                // A yes-or-no field reads as what the thing is: "it is covered; it must not be".
                Some(Value::Bool(found)) => {
                    let is = |b: bool| if b { "" } else { "not " };
                    let want = w
                        .and_then(|w| w.get("is"))
                        .map(|v| matches!(v, Value::Bool(true)))
                        .or_else(|| {
                            w.and_then(|w| w.get("not"))
                                .map(|v| !matches!(v, Value::Bool(true)))
                        })
                        .unwrap_or(!found);
                    format!("{it} is {}{field}; it must {}be", is(*found), is(want))
                }
                found => format!(
                    "{whose} {field} is {}; it must {}",
                    found.map_or_else(|| "unset".to_owned(), said),
                    wanted(w)
                ),
            }
        }
        "bad_input" if text("what") == "argument_missing" => {
            format!("it needs its {} argument", text("arg"))
        }
        "bad_input" => format!(
            "the form's need cannot be decided here: {}",
            text("what").replace('_', " ")
        ),
        // A state need read through a link with nothing at its far end: the thing is in no such place.
        "not_linked" if of_need("need") == Some("state") => format!(
            "it has no {link} to read its {} from",
            of_need("field").unwrap_or("state").replace('_', " ")
        ),
        "not_linked" if by_actor => format!("you are not its {link}"),
        "not_linked" => format!("it has no {link} yet"),
        "already_linked" if get("most_per").is_some() => format!(
            "you are already its {link} on {} of these here: {}",
            text("most_per"),
            text("on")
        ),
        "already_linked" if by_actor => format!("you are already its {link}"),
        "already_linked" => match asked.ends(this, "links", &link) {
            [] => format!("its {link} place is taken"),
            ends if asked.is_among(ends) => format!("you are already its {link}"),
            ends => format!(
                "its {link} place is taken by {}",
                ends.iter().map(said).collect::<Vec<_>>().join(", ")
            ),
        },
        "slot_taken" => {
            let whose = match get("node") {
                Some(n) if !asked.is_this(n) => format!("{}'s", said(n)),
                _ => "its".to_owned(),
            };
            if own_slot {
                format!("you are already in {whose} {}", text("slot"))
            } else {
                format!("{whose} {} is taken", text("slot"))
            }
        }
        "not_held" => {
            let what = get("thing").map_or_else(|| "it".to_owned(), said);
            match &asked.holder {
                Some(h) => format!("{what} is not in your hand: {h} holds it"),
                None => format!("{what} is not in your hand"),
            }
        }
        "not_holding_kind" => format!("you hold no {}", text("kind")),
        "in_hand" => format!("it is in the hand of {}", text("node")),
        // How many it takes and how many the body has free: one hand may be free where two are needed.
        "no_free_hand" => {
            let what = get("thing").map_or_else(|| "it".to_owned(), said);
            let takes = match get("hands") {
                Some(Value::Int(n)) if *n != 1 => format!("{n} free hands"),
                _ => "a free hand".to_owned(),
            };
            let free = match asked.hands() {
                Some((n, _)) if n > 0 => n.to_string(),
                _ => "none".to_owned(),
            };
            format!("{what} takes {takes}; you have {free}")
        }
        "hand_not_empty" => "your hands must be empty".to_owned(),
        // An amount the act moves (#8531): what the thing has, or has room for, what the act asks, and the act that
        // refills or empties it when one here does (said as the next step, below).
        "not_enough" | "no_room" if get("node").is_some() => {
            let node = get("node").unwrap_or(&Value::Null);
            let whose = if asked.is_this(node) {
                "its".to_owned()
            } else {
                format!("{}'s", said(node))
            };
            let field = text("field");
            let up = reason == "not_enough";
            // The act that moves it: of this thing or of that one, else of another kind that takes such a thing. With
            // none, the way on is another thing like it, by its own published field; and that no act does is said
            // only when every form of the kinds was judged and none may (`moved_elsewhere`).
            let found = asked
                .moves_field(node, &field, up)
                .map_or_else(|| asked.moved_elsewhere(node, &field, up), Ok);
            let field = field.replace('_', " ");
            let like = if asked.is_this(node) {
                "it".to_owned()
            } else {
                said(node)
            };
            let none = match found {
                Ok(step) => {
                    way = Some(step);
                    ""
                }
                Err(open) => {
                    way = Some(if up {
                        format!("find another like {like} that has {field} left")
                    } else {
                        format!("find another like {like} with room for {field}")
                    });
                    match (open, up) {
                        (true, _) => "",
                        (false, true) => ", and no act the world's kinds offer refills it",
                        (false, false) => ", and no act the world's kinds offer empties it",
                    }
                }
            };
            if up {
                format!(
                    "{whose} {field} is {}; the act takes {}{none}",
                    text("has"),
                    text("amount")
                )
            } else {
                format!(
                    "{whose} {field} has room for {}; the act puts in {}{none}",
                    text("room"),
                    text("amount")
                )
            }
        }
        _ => {
            let what = reason.replace('_', " ");
            match d.map(said).filter(|s| !s.is_empty()) {
                Some(s) => format!("{what}: {s}"),
                None if need.is_none() => format!("the form: {what}"),
                None => what,
            }
        }
    };
    // A state need's words are about its field's value; read through a link that ends nowhere, there is no value to
    // speak of (a barrel in no place is not waiting for rain), so they are not said.
    let says = verdict
        .get("says")
        .and_then(Value::str)
        .filter(|_| !(reason == "not_linked" && of_need("need") == Some("state")));
    if let Some(key) = says {
        let says = asked
            .entry
            .get("text")
            .and_then(|t| t.get(key))
            .and_then(Value::str)
            .unwrap_or(key);
        out.push_str(&format!(": {says}"));
    }
    // A count of this thing's own that one act moves, for others only, and R2 names no fix (#8721): said as a fact.
    if let Some(mover) = sole_mover(asked.entry, need, reason, verdict)
        && let Some(fact) = asked.others_move(mover)
    {
        out.push_str(&format!("; its {} {fact}", mover.2.replace('_', " ")));
    }
    if let Some(step) = way.or_else(|| asked.next(verdict.get("fix")))
        && !own_slot
    {
        out.push_str(&format!("; next: {step}"));
    }
    out
}

/// The words of a refusal with the world's own change after them ([`changes_said`]): one `next:`, last, the fix's step
/// and then the wait, "next: hush, or wait 2 s, then ask again".
fn with_wait(words: &str, when: &str) -> String {
    match (words.split_once("; next: "), when.split_once("; next: ")) {
        (Some((said, step)), Some((change, wait))) => {
            format!("{said}{change}; next: {step}, or {wait}")
        }
        // A change that brings no wait goes before the fix's step, so the step stays last.
        (Some((said, step)), None) => format!("{said}{when}; next: {step}"),
        _ => format!("{words}{when}"),
    }
}

/// When the world itself next changes a refused need's field (R2's `changes`, #8184), as words: what it becomes, in
/// how many seconds and by what (the trip under way ending, or a form the world starts), then the wait as the next
/// step when that, or a later change on the way, meets the need; or, when a form the world starts will be refused on
/// the way (`stops`), what that form lacks. None when `changes` says neither.
fn changes_said(field: &str, changes: &Value) -> Option<String> {
    let whole = |v: &Value, k: &str| match v.get(k) {
        Some(Value::Int(n)) => Some(*n),
        _ => None,
    };
    let plain = |v: &Value| v.str().map_or_else(|| v.to_json(), str::to_owned);
    let spaced = |f: &str| f.replace('_', " ");
    let mut out = String::new();
    if let (Some(in_s), Some(to)) = (whole(changes, "in_s"), changes.get("to")) {
        let by = match changes.get("form").and_then(Value::str) {
            Some(form) => format!("by the world's {form}"),
            None => "when its trip ends".to_owned(),
        };
        out = format!(
            "; its {} becomes {} in {in_s} s, {by}",
            spaced(field),
            plain(to)
        );
        match whole(changes, "met_in_s") {
            Some(met) if met > in_s => out.push_str(&format!(
                ", and as needed in {met} s; next: wait {met} s, then ask again"
            )),
            Some(_) => out.push_str(&format!("; next: wait {in_s} s, then ask again")),
            None => out.push_str(", which is not as needed"),
        }
    }
    if let Some(stops) = changes.get("stops") {
        let wanted: Vec<String> = stops
            .get("wanted")
            .and_then(Value::obj)
            .unwrap_or(&[])
            .iter()
            .map(|(k, v)| match k.as_str() {
                "is" => plain(v),
                k => format!("{} {}", spaced(k), plain(v)),
            })
            .collect();
        out.push_str(&format!(
            "; the world's {} in {} s will be refused: its {} will be {} then, and must be {}",
            stops.get("form").and_then(Value::str)?,
            whole(stops, "in_s")?,
            spaced(stops.get("field").and_then(Value::str)?),
            plain(stops.get("found")?),
            wanted.join(" and ")
        ));
    }
    (!out.is_empty()).then_some(out)
}

/// Whether bound steps do their hand step where the body stands: a [`Step::Hand`] with no walk, move or seat before
/// it, which would bring the body to the thing or measure its reach.
fn by_hand_here(steps: &[Step]) -> bool {
    for s in steps {
        match s {
            Step::Hand => return true,
            Step::WalkTo { .. } | Step::Move { .. } | Step::Sit { .. } => return false,
            Step::Wait(_) | Step::Rise | Step::Settle { .. } | Step::UseHeld => {}
        }
    }
    false
}

/// Whether `body` may do form `form` of `entry` on `node` (with the act's complete arguments `args`) from where it
/// stands (see the module doc, #4086): `Ok` for a form that walks or moves before its hand step, or has none, and for
/// a thing within the body's reach (`more`, µm, how much further than a standard body it reaches, #6521); else `out_of_reach`, with the walk to the thing that would work. A body or a thing
/// whose place the world cannot read is not refused here (unknown is not no).
#[allow(clippy::too_many_arguments)]
pub fn hand_reach(
    tree: &Tree,
    entry: &Value,
    form: &str,
    args: &Args,
    body: Id,
    body_at: Option<Vec3>,
    node: Id,
    more: i64,
) -> Result<(), Refusal> {
    let Ok(steps) = skills::form_runner::bind_with(entry, form, args) else {
        return Ok(());
    };
    if !by_hand_here(&steps)
        || crate::acts::world_at(tree, body).or(body_at).is_none()
        || crate::acts::world_at(tree, node).is_none()
        || crate::acts::within_reach(tree, entry, body, body_at, node, more)
    {
        return Ok(());
    }
    Err(Refusal {
        name: "out_of_reach",
        detail: format!(
            "the form's hand step is done where the body stands, and {} is beyond its reach: walk to it first {}",
            replica::world_model::show(node),
            Value::object([
                ("step", Value::s("walk_to")),
                ("thing", Value::Str(key(node)))
            ])
            .to_json()
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #7616: a state need read through a link names the link by the entry's kind, so a thing of another namespace
    /// that borrows the entry finds the links the entry's forms made.
    #[test]
    fn a_link_is_named_by_the_entrys_kind() {
        let entry = replica::rules::json::parse(r#"{"kind": "lib:board"}"#).unwrap();
        assert_eq!(link_kind(&entry, "own:stand@2"), "lib:board");
        assert_eq!(
            replica::audience::link_type(link_kind(&entry, "own:stand@2"), "white"),
            replica::audience::link_type("lib:board", "white")
        );
        let none = replica::rules::json::parse("{}").unwrap();
        assert_eq!(link_kind(&none, "own:stand@2"), "own:stand");
    }

    /// [`words`] for a verdict as it was recorded; `input` its `{act, state}`, where the words read them.
    fn say(
        need: Option<&Value>,
        reason: &str,
        verdict: &Value,
        entry: &Value,
        input: &Value,
    ) -> String {
        let none = Value::Null;
        let asked = Asked {
            entry,
            act: input.get("act").unwrap_or(&none),
            state: input.get("state").unwrap_or(&none),
            kinds: [&none, &none, &none],
            holder: None,
        };
        words(need, reason, verdict, &asked)
    }

    /// #8188: the refusals of the every-act sweep (#8123) that reached the agent as `need n (what) {json}`, each read
    /// again from R2's verdict as it was recorded: words from the need, the kind's own words for it, and the next
    /// step, never the index or the JSON.
    #[test]
    fn i8188_a_needs_refusal_is_in_say() {
        let p = |s: &str| replica::rules::json::parse(s).unwrap();
        let raw = |w: &str| w.contains("need ") || w.contains('{');
        // The piano's play_secondo by a Soul already its player: need 1, `unlinked` `player`, `end: actor`.
        let piano = p(r#"{"text": {"not_playing": "You are not playing it."}}"#);
        let need = p(r#"{"need": "unlinked", "link": "player", "end": "actor"}"#);
        let verdict = p(
            r#"{"verdict": "no", "reason": "already_linked", "need": 1, "detail": {"link": "player", "count": 1},
              "fix": {"form": "leave_secondo"}}"#,
        );
        let w = say(Some(&need), "already_linked", &verdict, &piano, &p("{}"));
        assert_eq!(w, "you are already its player; next: leave_secondo");
        // Its `secondo` taken by another: named by the short id the client resolves.
        let need = p(r#"{"need": "unlinked", "link": "secondo"}"#);
        let verdict = p(
            r#"{"verdict": "no", "reason": "already_linked", "need": 0, "detail": {"link": "secondo", "count": 1}}"#,
        );
        let ada = p(
            r#"{"act": {"this": "t1"}, "state": {"actor": "b1", "nodes": {"t1": {"links": {
              "secondo": ["a20123456789abcdef0123456789abcd:0"]}}}}}"#,
        );
        let w = say(Some(&need), "already_linked", &verdict, &piano, &ada);
        assert_eq!(w, "its secondo place is taken by a2:0");
        // The rain barrel's collect in no place: need 3, `state` `rain` through its `place` link, which ends nowhere.
        // Its `says` is about the rain's amount, so it is not said: the barrel is not waiting for rain.
        let barrel = p(
            r#"{"text": {"no_rain": "There is no collectable rain now; wait for authoritative rainy weather."}}"#,
        );
        let need = p(
            r#"{"need": "state", "link": "place", "field": "rain", "at_least": 101, "says": "no_rain"}"#,
        );
        let verdict = p(
            r#"{"verdict": "no", "reason": "not_linked", "need": 3, "detail": {"link": "place", "count": 0},
              "fix": null, "says": "no_rain"}"#,
        );
        let w = say(Some(&need), "not_linked", &verdict, &barrel, &p("{}"));
        assert_eq!(w, "it has no place to read its rain from");
        assert!(!raw(&w));
        // The guitar's play_sad while it plays happy: need 2, `state` `music`.
        let need = p(r#"{"need": "state", "field": "music", "is": "silent"}"#);
        let verdict = p(r#"{"verdict": "no", "reason": "field_differs", "need": 2,
              "detail": {"field": "music", "found": "happy", "wanted": {"is": "silent"}},
              "fix": {"form": "stop"}}"#);
        let w = say(Some(&need), "field_differs", &verdict, &p("{}"), &p("{}"));
        assert_eq!(w, "its music is happy; it must be silent; next: stop");
        // A bass guitar not in hand (`held_by_actor`, an empty detail), and a yes-or-no field.
        let verdict = p(
            r#"{"verdict": "no", "reason": "not_held", "need": 0, "detail": {},
              "fix": {"step": "take", "thing": "0123456789abcdef0123456789abcdef:7"}}"#,
        );
        let need = p(r#"{"need": "held_by_actor"}"#);
        let w = say(Some(&need), "not_held", &verdict, &p("{}"), &p("{}"));
        assert_eq!(w, "it is not in your hand; next: pick_up 01:7");
        let need = p(r#"{"need": "state", "field": "covered", "is": false}"#);
        let verdict = p(r#"{"verdict": "no", "reason": "field_differs", "need": 1,
              "detail": {"field": "covered", "found": true, "wanted": {"is": false}}}"#);
        let w = say(Some(&need), "field_differs", &verdict, &p("{}"), &p("{}"));
        assert_eq!(w, "it is covered; it must not be");
        // A reason with no words of its own keeps its detail, as words.
        let verdict = p(r#"{"verdict": "no", "reason": "no_room", "need": 0,
              "detail": {"from": "0123456789abcdef0123456789abcdef:7", "room": 3}}"#);
        let w = say(
            Some(&p(r#"{"need": "room"}"#)),
            "no_room",
            &verdict,
            &p("{}"),
            &p("{}"),
        );
        assert_eq!(w, "no room: from 01:7, room 3");
        // A kind named by its exact id: what is not held, and the take that would hold it.
        let verdict = p(
            r#"{"verdict": "no", "reason": "not_holding_kind", "need": 0, "detail": {"kind": "lib:letter"},
              "fix": {"step": "take", "kind": "lib:letter"}}"#,
        );
        let need = p(r#"{"need": "hand", "holding": "lib:letter"}"#);
        let w = say(
            Some(&need),
            "not_holding_kind",
            &verdict,
            &p("{}"),
            &p("{}"),
        );
        assert_eq!(w, "you hold no lib:letter; next: pick_up lib:letter");
        // What the act would make so already holds (R2's `already`, #8183): said so, with nothing to do.
        let need = p(r#"{"need": "state", "field": "locked", "is": true}"#);
        let verdict = p(r#"{"verdict": "no", "reason": "field_differs", "need": 0,
              "detail": {"field": "locked", "found": false, "wanted": {"is": true}, "already": true}, "fix": null}"#);
        let w = say(Some(&need), "field_differs", &verdict, &p("{}"), &p("{}"));
        assert_eq!(w, "it is already not locked; nothing needs doing");
        let verdict = p(r#"{"verdict": "no", "reason": "field_differs", "need": 0,
              "detail": {"field": "condition", "found": "whole", "wanted": {"is": "torn"}, "already": true}}"#);
        let w = say(Some(&need), "field_differs", &verdict, &p("{}"), &p("{}"));
        assert_eq!(w, "its condition is already whole; nothing needs doing");
        let verdict = p(r#"{"verdict": "no", "reason": "field_differs", "need": 0,
              "detail": {"field": "page", "found": null, "wanted": {"not": null}, "already": true}}"#);
        let w = say(Some(&need), "field_differs", &verdict, &p("{}"), &p("{}"));
        assert_eq!(w, "its page is already empty; nothing needs doing");
    }

    /// #8531: a set is a way out too: one to a value (`to`), and one on the thing an argument names. With none of
    /// these two things' acts, the act of another kind that takes such a thing; with none at all, another thing like
    /// it, and the word that no act does only when the kinds are known and none may.
    #[test]
    fn i8531_a_set_to_a_value_or_on_an_argument_is_the_way() {
        let p = |s: &str| replica::rules::json::parse(s).unwrap();
        let (none, empty) = (Value::Null, Value::Obj(Vec::new()));
        let say_with = |entry: &Value, kinds: &Value, input: &Value, verdict: &Value| {
            let asked = Asked {
                entry,
                act: input.get("act").unwrap_or(&none),
                state: input.get("state").unwrap_or(&none),
                // the world's own kinds: none defined where its kinds are known, else not known either
                kinds: [
                    kinds,
                    kinds,
                    if kinds.obj().is_some() { &empty } else { &none },
                ],
                holder: None,
            };
            let reason = verdict
                .get("reason")
                .and_then(Value::str)
                .unwrap()
                .to_owned();
            words(None, &reason, verdict, &asked)
        };
        // A kettle whose own `fill` sets its water to 4, an absolute value: the refill; `pour_out` sets it to 0.
        let kettle = p(r#"{"forms": {
            "pour": {"starts": "act", "effects": [{"change": "transfer", "field": "water", "from": "this", "into": "this", "into_field": "spare", "amount": 1}]},
            "fill": {"starts": "act", "effects": [{"change": "set", "field": "water", "to": 4}]},
            "pour_out": {"starts": "act", "effects": [{"change": "set", "field": "water", "to": 0}]}}}"#);
        let input = p(
            r#"{"act": {"this": "k1", "form": "pour"}, "state": {"nodes": {"k1": {"kind": "t:kettle"}}}}"#,
        );
        let short = p(
            r#"{"reason": "not_enough", "detail": {"node": "k1", "field": "water", "has": 0, "amount": 1}}"#,
        );
        assert_eq!(
            say_with(&kettle, &none, &input, &short),
            "its water is 0; the act takes 1; next: fill"
        );
        let full = p(
            r#"{"reason": "no_room", "detail": {"node": "k1", "field": "water", "room": 0, "amount": 1}}"#,
        );
        assert_eq!(
            say_with(&kettle, &none, &input, &full),
            "its water has room for 0; the act puts in 1; next: pour_out"
        );
        // A tap whose `fill` sets the water of the vessel its argument names; the act given that vessel.
        let tap = p(r#"{"forms": {
            "rinse": {"starts": "act", "takes": {"vessel": {"type": "thing"}}, "effects": [{"change": "transfer", "field": "water", "from": {"arg": "vessel"}, "into": "this", "amount": 1}]},
            "fill": {"starts": "act", "takes": {"vessel": {"type": "thing"}}, "effects": [{"change": "set", "of": {"arg": "vessel"}, "field": "water", "by": 2}]}}}"#);
        let input = p(
            r#"{"act": {"this": "t1", "form": "rinse", "args": {"vessel": "v1"}},
            "state": {"nodes": {"t1": {"kind": "t:tap"}, "v1": {"kind": "t:jug"}}}}"#,
        );
        let short = p(
            r#"{"reason": "not_enough", "detail": {"node": "v1", "field": "water", "has": 0, "amount": 1}}"#,
        );
        assert_eq!(
            say_with(&tap, &none, &input, &short),
            "v1's water is 0; the act takes 1; next: fill"
        );
        // Nothing of these two things refills it, and the world's kinds are not known: another like it is the way,
        // with no claim that no act does.
        let dry = p(r#"{"forms": {"rinse": {"starts": "act", "effects": []}}}"#);
        let w = say_with(&dry, &none, &input, &short);
        assert_eq!(
            w,
            "v1's water is 0; the act takes 1; next: find another like v1 that has water left"
        );
        // Another kind's act that takes a jug by an argument refills it (a well's `draw`, the kinds it selects a list).
        let well = r#""t:well": {"forms": {"draw": {"starts": "act",
            "takes": {"into": {"type": "thing", "select": {"of": "things", "kind": ["t:jug"]}}},
            "effects": [{"change": "transfer", "field": "water", "from": "this", "into": {"arg": "into"}, "amount": 1}]}}}"#;
        let kinds = p(&format!(r#"{{"t:tap": {{"forms": {{}}}}, {well}}}"#));
        assert_eq!(
            say_with(&dry, &kinds, &input, &short),
            "v1's water is 0; the act takes 1; next: draw, an act of t:well (find one)"
        );
        // The kinds known and none of their acts refills a jug (the well's fills another kind): said, with the way on.
        let kinds = p(&format!(
            r#"{{"t:jug": {{"forms": {{}}}}, {}}}"#,
            well.replace("t:jug", "t:pail")
        ));
        assert_eq!(
            say_with(&dry, &kinds, &input, &short),
            "v1's water is 0; the act takes 1, and no act the world's kinds offer refills it; next: find another like v1 that has water left"
        );
        // A kind the world itself defines that refills a jug is searched with the rest (#7636): its act is the step.
        let own = p(&format!("{{{}}}", well.replace("t:well", "w:well")));
        let asked = Asked {
            entry: &dry,
            act: input.get("act").unwrap(),
            state: input.get("state").unwrap(),
            kinds: [&kinds, &kinds, &own],
            holder: None,
        };
        assert_eq!(
            words(None, "not_enough", &short, &asked),
            "v1's water is 0; the act takes 1; next: draw, an act of w:well (find one)"
        );
        // Two revisions of one world kind under one plain name, only the newer with the act: it is judged too, so
        // its act is the step and nothing says that no act refills it, whichever order they are held in.
        let (old_rev, new_rev) = (p(r#"{"forms": {}}"#), own.get("w:well").unwrap().clone());
        for revs in [[&old_rev, &new_rev], [&new_rev, &old_rev]] {
            let own = Value::Obj(
                revs.iter()
                    .map(|e| ("w:well".to_owned(), (*e).clone()))
                    .collect(),
            );
            let asked = Asked {
                entry: &dry,
                act: input.get("act").unwrap(),
                state: input.get("state").unwrap(),
                kinds: [&kinds, &kinds, &own],
                holder: None,
            };
            assert_eq!(
                words(None, "not_enough", &short, &asked),
                "v1's water is 0; the act takes 1; next: draw, an act of w:well (find one)"
            );
        }
        // The world's own kinds not read: no claim that none does.
        let asked = Asked {
            kinds: [&kinds, &kinds, &none],
            ..asked
        };
        assert_eq!(
            words(None, "not_enough", &short, &asked),
            "v1's water is 0; the act takes 1; next: find another like v1 that has water left"
        );
        let full = p(
            r#"{"reason": "no_room", "detail": {"node": "v1", "field": "water", "room": 0, "amount": 1}}"#,
        );
        assert_eq!(
            say_with(&dry, &kinds, &input, &full),
            "v1's water has room for 0; the act puts in 1, and no act the world's kinds offer empties it; next: find another like v1 with room for water"
        );
        // An act that may refill it in a way not judged (a rain barrel's rate, on a thing it takes of any kind): no
        // claim that none does.
        let kinds = p(
            r#"{"t:rain": {"forms": {"fall": {"starts": "timer", "takes": {"under": {"type": "thing"}},
            "effects": [{"change": "set", "of": {"arg": "under"}, "field": "water", "rate": 1}]}}}}"#,
        );
        assert_eq!(
            say_with(&dry, &kinds, &input, &short),
            "v1's water is 0; the act takes 1; next: find another like v1 that has water left"
        );
    }

    /// #8188: R2's own verdict on real kinds, said as the agent reads it (`says` of each case, its `about` the rule).
    #[test]
    fn i8188_real_verdicts_in_words() {
        let p = |s: &str| replica::rules::json::parse(s).unwrap();
        let kinds = Value::Obj(
            [
                include_str!("../../../../content/kinds/field/angling_pool.json"),
                include_str!("../../../../content/kinds/field/creel.json"),
                include_str!("../../../../content/kinds/food/marshmallow_fire.json"),
                include_str!("../../../../content/kinds/food/marshmallow_skewer.json"),
                include_str!("../../../../content/kinds/panel_drilling/camp_drill_press.json"),
                include_str!("../../../../content/kinds/panel_drilling/drilling_panel.json"),
                include_str!("../../../../content/kinds/food/tea_caddy.json"),
                include_str!("../../../../content/kinds/games/chess_table.json"),
                include_str!("../../../../content/kinds/games/card_table.json"),
                include_str!("../../../../content/kinds/play/petanque_piste.json"),
                include_str!("../../../../content/kinds/gathering/lecture.json"),
                include_str!("../../../../content/kinds/kitchen/pot.json"),
                include_str!("../../../../content/kinds/land/sand_garden.json"),
                include_str!("../../../../content/kinds/music/guitar.json"),
                include_str!("../../../../content/kinds/puzzles/abacus.json"),
                include_str!("../../../../content/kinds/seating/bench.json"),
                include_str!("../../../../content/kinds/seating/sofa.json"),
                include_str!("../../../../content/kinds/storage/provision_rack.json"),
                include_str!("../../../../content/kinds/body/humanoid.json"),
                include_str!("../../../../content/kinds/water/pitcher.json"),
                include_str!("../../../../content/kinds/water/rain_collector.json"),
            ]
            .iter()
            .map(|e| p(e))
            .map(|e| (e.get("kind").and_then(Value::str).unwrap().to_owned(), e))
            .collect(),
        );
        let doc = p(include_str!("../tests/fixtures/needs-refusals.json"));
        let mut wrong = Vec::new();
        for case in doc.get("cases").and_then(Value::arr).unwrap() {
            let (act, state) = (case.get("act").unwrap(), case.get("state").unwrap());
            let asker = p(r#"{"sees": "all"}"#);
            let verdict = decide_parts(Some(&kinds), Some(act), Some(state), Some(&asker));
            let kind = state
                .get("nodes")
                .and_then(|n| n.get(act.get("this")?.str()?)?.get("kind")?.str());
            let entry = kinds.get(kind.unwrap()).unwrap();
            let form = act.get("form").and_then(Value::str).unwrap();
            let needs = entry.get("forms").and_then(|f| f.get(form)?.get("needs"));
            let need = match verdict.get("need") {
                Some(Value::Int(i)) => needs
                    .and_then(Value::arr)
                    .and_then(|n| n.get(usize::try_from(*i).ok()?)),
                _ => None,
            };
            let w = words(
                need,
                verdict.get("reason").and_then(Value::str).unwrap_or(""),
                &verdict,
                &Asked {
                    entry,
                    act,
                    state,
                    kinds: [&kinds, &kinds, &Value::Obj(Vec::new())],
                    holder: case.get("holder").map(said),
                },
            );
            let says = case.get("says").and_then(Value::str).unwrap();
            if w != says {
                let about = case.get("about").and_then(Value::str).unwrap();
                wrong.push(format!(
                    "{about}\n  want {says}\n  got  {w}\n  {}",
                    verdict.to_json()
                ));
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// #8721: one act is named as the only one that moves a count when the entry says so, never on less.
    #[test]
    fn i8721_the_sole_mover_is_read_from_the_entry() {
        let p = |s: &str| replica::rules::json::parse(s).unwrap();
        let verdict = p(
            r#"{"reason": "field_differs", "detail": {"field": "n", "found": 1, "wanted": {"at_least": 3}}, "fix": null}"#,
        );
        let of = |ty: &str, effect: &str, more: &str| {
            let entry = p(&format!(
                r#"{{"state": {{"n": {{"type": "{ty}"}}}}, "forms": {{"add": {{"who": {{"link": "turn"}},
                "starts": "act", "effects": [{effect}]}}{more}}}}}"#
            ));
            sole_mover(&entry, None, "field_differs", &verdict)
                .map(|(name, link, field, up)| format!("{name} {link} {field} {up}"))
        };
        let step = r#"{"change": "set", "field": "n", "by": 1}"#;
        let one = Some("add turn n true".to_owned());
        assert_eq!(of("int", step, ""), one);
        let other = |e: &str| format!(r#", "other": {{"starts": "act", "effects": [{e}]}}"#);
        let falls = other(r#"{"change": "set", "field": "n", "to": 0}"#);
        assert_eq!(of("int", step, &falls), one, "a reset to 0 raises nothing");
        let named = other(r#"{"change": "set", "field": {"arg": "cell"}, "to": {"arg": "v"}}"#);
        assert_eq!(of("int", step, &named), None, "a field an argument names");
        assert_eq!(of("int", step, &other(step)), None, "a second mover");
        assert_eq!(
            of("timed", step, ""),
            None,
            "a field that changes by itself"
        );
        let out = r#"{"change": "transfer", "field": "n", "from": "this", "into": {"arg": "to"}}"#;
        assert_eq!(of("int", out, ""), None, "an amount that leaves it");
        // #8854: between two fields of this thing, the one it lands in rises and the one it comes out of does not.
        let lands = r#"{"change": "transfer", "field": "m", "from": "this", "into": "this", "into_field": "n"}"#;
        assert_eq!(of("int", lands, ""), one, "an amount that lands in it");
        let leaves = r#"{"change": "transfer", "field": "n", "from": "this", "into": "this", "into_field": "m"}"#;
        assert_eq!(
            of("int", lands, &other(leaves)),
            one,
            "one that comes out of it raises nothing"
        );
        assert_eq!(of("int", step, &other(lands)), None, "a second mover");
        let theirs = r#"{"change": "set", "of": {"arg": "to"}, "field": "n", "by": 1}"#;
        assert_eq!(of("int", theirs, ""), None, "another thing's");
    }

    /// #8184: a change the world makes in time reads as what the field becomes, when and by what, and the wait as the
    /// next step only when waiting brings what the need asks.
    #[test]
    fn a_change_in_time_is_said_with_the_wait_when_it_meets_the_need() {
        let said = |c: &str| changes_said("under_way", &replica::rules::json::parse(c).unwrap());
        assert_eq!(
            said(r#"{"trip_end":true,"to":false,"in_s":5,"met_in_s":5}"#).unwrap(),
            "; its under way becomes false in 5 s, when its trip ends; next: wait 5 s, then ask again"
        );
        assert_eq!(
            said(r#"{"form":"leaf","to":"leafy","in_s":3600,"met_in_s":176400}"#).unwrap(),
            "; its under way becomes leafy in 3600 s, by the world's leaf, and as needed in 176400 s; next: wait 176400 s, then ask again"
        );
        assert_eq!(
            said(r#"{"form":"sprout","to":"sprout","in_s":60}"#).unwrap(),
            "; its under way becomes sprout in 60 s, by the world's sprout, which is not as needed"
        );
        assert_eq!(
            said(r#"{"stops":{"form":"sprout","in_s":86400,"field":"water","found":0,"wanted":{"at_least":1360000}}}"#).unwrap(),
            "; the world's sprout in 86400 s will be refused: its water will be 0 then, and must be at least 1360000"
        );
        let both = said(
            r#"{"form":"sprout","to":"sprout","in_s":60,"stops":{"form":"leaf","in_s":90,"field":"lid_up","found":false,"wanted":{"is":true}}}"#,
        )
        .unwrap();
        assert!(!both.contains("next:"), "no wait that never helps: {both}");
        assert!(
            both.ends_with("its lid up will be false then, and must be true"),
            "{both}"
        );
        assert_eq!(said(r#"{"form":"sprout","to":"sprout"}"#), None);
    }

    /// #8188 with #8184: the fix's step and the world's wait are one `next:`.
    #[test]
    fn i8188_the_fix_and_the_wait_are_one_next_step() {
        let when = "; its ringing becomes false in 2 s, by the world's fade; next: wait 2 s, then ask again";
        assert_eq!(
            with_wait("it is ringing; it must not be; next: hush", when),
            "it is ringing; it must not be; its ringing becomes false in 2 s, by the world's fade; next: hush, or wait 2 s, then ask again"
        );
        assert_eq!(
            with_wait("it is ringing; it must not be", when),
            format!("it is ringing; it must not be{when}")
        );
        let stops = "; the world's echo in 3 s will be refused: its ringing will be false then, and must be true";
        assert_eq!(
            with_wait("it is ringing; it must not be; next: hush", stops),
            format!("it is ringing; it must not be{stops}; next: hush")
        );
    }
}
