//! A form's needs checked by the world at commit (#3888): the world is the authority, never the client's check. At
//! an act's commit ([`crate::acts::Acts::start`]), after who may, every need of the form is decided by R2's one
//! evaluator ([`replica::rules::decide_parts`], the function the client's check and a page run in WASM) over the
//! world's own live state: the tree's fields, links and slots, the bodies' seats and hands. An unmet need is refused
//! by its reason's name (`not_linked`, `slot_taken`, ...), its index and words in the detail, before any effect, walk
//! or reservation. A resend of an intent already accepted is not checked again: its run, or its receipt, stands.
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
/// arguments `args`) as the world stands: `Ok`, or the first unmet need refused by its reason's name, its index (as
/// the form numbers its needs) and its words in the detail. A need R2 cannot decide on the world's input is not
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
    for (name, a) in args {
        let v = match a {
            Arg::Name(n) => Value::s(n),
            Arg::Node(id) => {
                s.add(*id);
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
    let verdict = decide_parts(
        Some(&Value::Obj(by_kind)),
        Some(&act),
        Some(&state),
        Some(&asker),
    );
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
    let mut detail = match i {
        Some(i) => {
            let what = needs
                .get(i)
                .and_then(|n| n.get("need"))
                .and_then(Value::str)
                .unwrap_or("");
            format!("need {i} ({what})")
        }
        None => "the form".to_owned(),
    };
    if let Some(says) = verdict.get("says").and_then(Value::str) {
        detail.push_str(&format!(": {says}"));
    }
    if let Some(d) = verdict.get("detail") {
        detail.push(' ');
        detail.push_str(&d.to_json());
    }
    // A form the world starts is asked by nobody, so its refusal (`souls:timer-refused`) tells no one to wait.
    if f.get("who").and_then(Value::str) != Some("world")
        && let Some(w) = verdict
            .get("detail")
            .and_then(|d| d.get("changes"))
            .and_then(|c| changes_said(verdict.get("detail")?.get("field")?.str()?, c))
    {
        detail.push_str(&w);
    }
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
}
