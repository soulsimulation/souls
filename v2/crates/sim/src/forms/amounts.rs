//! Amounts, take and put, make and remove (Engine v2 F4, #2769): what each of a form's effects writes, worked out at
//! the effect's instant against the tree as of the tick's start and the entries the forms wrote since ([`View`]), so
//! two effects in one tick never read the same stale amount or the same free slot. No code here names a kind.
//!
//! - **Amounts** are whole numbers in the field's unit, with the least and the capacity its kind gives (K3 section 3,
//!   [`replica::kinds::Field`]). A transfer names its field, and each end finds that field by name on the entry it
//!   borrows ([`F_ENTRY`], #4090), else on its own kind
//!   (`field-unknown` when it has none, or it is not an `int`); the two ends' units must be one (`units-differ`). It
//!   works out one number, as the reference's `measure` does: the least of what was asked and what the source has
//!   above its least (`"room"` asks the room the target has left). More than that room is refused `no-room`, never
//!   moved in part; nothing to move (an ask of 0, or a source at its least) is never refused: it writes both fields
//!   as they are, as the reference does. It writes the source's set (minus it) and the
//!   target's (plus it), each with its signed `by`, as two entries of one part: the tree's balance check sums them to
//!   zero. The two ends' kinds may number the field differently: the tree's balance sums by the field's name (T6
//!   rule 3.4, E5b). Between two fields of one thing (`into_field`, #4103: a stock into a well) the same one number
//!   is worked out from the two fields, and written as the two plain sets of one part: the tree balances `by`s by the
//!   field's name, and these are two names, so what keeps the total here is this one number.
//! - **Into a timed field, or a finer unit** (#7264: a can poured on a planter whose water dries). The target may be a
//!   timed field ([`crate::timed::Declared`]), settled to the effect's instant: its room is its capacity less that
//!   value, and it is written as F5's three numbers, the value plus what landed, its rate kept, set now. The two units
//!   are one, or the target's is a finer unit of the same quantity ([`replica::rules::FINER`]: grams into milligrams), and the target
//!   gains the amount times their scale; the room is counted in the source's unit, rounded down. Either way the two
//!   sets are plain, as between two fields of one thing: the balance sums `by`s of one field in one unit.
//! - **Take and put** are B4's transfer ([`crate::slots::transfer`], called, not edited): T1's leave and arrive under
//!   one transfer id, into a free hand of the body or a slot of the node. A put moves a thing the body holds, or one
//!   standing loose on what the body stands on (wheeled or pushed in, C12) within the form's reach of where the body
//!   stands at the put (#7235: the world's [`crate::host::Geometry::within_reach`]; `not-held` beyond it).
//! - **Make** creates a thing of a kind into a free hand of the body or a slot of the node, written by its parent's
//!   entry; a place that is not free is refused (`hands-full`, `slot-occupied`). It writes nothing about how long the
//!   thing lasts: that is its kind's data (F10). The fields its `create` sets (#4104) are read against the made kind's
//!   own, by name: a field it lacks is `field-unknown`, a number outside its bounds `out-of-range`, a name its enum
//!   does not list `not-allowed`, a value of another type `value-type`; refused, nothing is made.
//! - **Remove** takes only the node itself, a thing it contains or one the body holds (`not-held` otherwise), written
//!   by its own entry; its subtree goes with it (T2).
//!
//! - **Timers, timed values, a body staying, and what a body uses** (C24, #3495). A timer is the node's timer record,
//!   clearing that form's timer pending there; a kept timer (#6372) leaves a pending one as it is, its entry carrying
//!   no change. A timed set settles the value to the effect's instant and writes F5's three numbers. The actor `here`
//!   moves nothing (`body-seated` while it is in a slot of the node). BUILDSAFE: a take or put of a thing another run
//!   reserves, or of one holding it, and an unlink of every end of a node another run holds, are refused
//!   `thing-reserved`, never done from under the body using it.
//!
//! - **Make here** (#6520) writes the place the world planned off the clock for each piece ([`Cx::made_here`]).
//!
//! Not here: a source whose amount changes with time (a timed field is only ever a transfer's target), a thing set down
//! where there is no slot (E4), the second hand a two-handed thing fills (B4's `free_hands` reads the zone's rules).

use std::borrow::Cow;
use std::collections::BTreeMap;

use replica::effects::{
    Body, Change, ChangeRec, Effect, Header, Refusal, Rest, TimerRec, TransferRec,
};
use replica::encode::{Name, Value};
use replica::host::Made;
use replica::ids::{Id, Minter};
use replica::kinds::{Field, Kinds, Type};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::unit_scale;
use replica::time::Micros;
use replica::timed::Timed;
use replica::tree::Tree;
use replica::world_model::{Audience, plain, show};
use skills::form_runner::{Amount, Effect as Bound, Init, Of, Place};

use crate::slots::{Entry, gone, in_slot, transfer, transfer_at};

type R<T> = Result<T, Refusal>;

fn refuse<T>(name: &'static str, detail: impl Into<String>) -> R<T> {
    Err(Refusal {
        name,
        detail: detail.into(),
    })
}

/// An amount field as its kind gives it: its name, its default, its least and its capacity, in its unit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limit {
    pub name: Name,
    pub default: i64,
    pub min: Option<i64>,
    pub max: Option<i64>,
    /// Its unit (`g`, `count`, ...): a transfer's two ends must share it.
    pub unit: Option<Name>,
    /// Whether it is an `int` (a flag or a duration also has a whole-number default; a transfer moves neither).
    pub int: bool,
}

/// Where a transfer lands: the field's number, its unit, its value now and its capacity, and, for a timed field, the
/// rate it keeps.
struct Lands<'a> {
    n: u64,
    unit: Option<Cow<'a, str>>,
    has: i64,
    max: Option<i64>,
    per_s: Option<i64>,
}

/// The amount fields of every kind loaded, by the kind's full name and the field's number.
pub type Limits = BTreeMap<String, BTreeMap<u64, Limit>>;

fn int(v: &Value) -> Option<i64> {
    match v {
        Value::Uint(u) => i64::try_from(*u).ok(),
        Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    }
}

fn value(n: i64) -> Value {
    match u64::try_from(n) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(n.unsigned_abs() - 1),
    }
}

/// The amount fields of `kinds`: each `int` field, with its default, least and capacity.
pub fn limits(kinds: &Kinds) -> Limits {
    kinds
        .admits()
        .keys()
        .filter_map(|k| kinds.get(k))
        .map(|def| {
            let fields = def
                .state
                .iter()
                .filter_map(|(n, f)| {
                    let default = int(&f.default)?;
                    Some((
                        *n,
                        Limit {
                            name: f.name.clone(),
                            default,
                            min: f.min,
                            max: f.max,
                            unit: f.unit.clone(),
                            int: matches!(f.ty, Type::Int),
                        },
                    ))
                })
                .collect();
            (def.name.as_str().to_owned(), fields)
        })
        .collect()
}

/// The state fields of every kind loaded, by the kind's full name and the field's number (#4104).
pub type Defs = BTreeMap<String, BTreeMap<u64, Field>>;

/// The state fields of `kinds`, which a made thing's fields are read against.
pub fn defs(kinds: &Kinds) -> Defs {
    kinds
        .admits()
        .keys()
        .filter_map(|k| kinds.get(k))
        .map(|def| (def.name.as_str().to_owned(), def.state.clone()))
        .collect()
}

/// The field in which a thing names the Soul Actions entry its world's map gives it, when it borrows another kind's
/// (the import's field 27, `import_eden::F_ENTRY`: a Mars sink borrows `eden:sink`).
pub const F_ENTRY: u64 = 27;

/// `kind`'s entry in `by_kind`: by its full name, or, for a kind written without its hash, the one revision loaded of
/// that `namespace:name`.
pub(super) fn of_kind<'m, T>(by_kind: &'m BTreeMap<String, T>, kind: &str) -> Option<&'m T> {
    by_kind.get(kind).or_else(|| {
        let mut same = by_kind.iter().filter(|(n, _)| plain(n) == plain(kind));
        match (same.next(), same.next()) {
            (Some((_, x)), None) => Some(x),
            _ => None,
        }
    })
}

/// The tree as of the tick's start, and the entries written since, latest last.
pub(crate) struct View<'a> {
    pub tree: &'a Tree,
    pub out: &'a [Effect],
}

impl View<'_> {
    fn changes(&self) -> impl Iterator<Item = &Change> {
        self.out.iter().rev().flat_map(|e| match &e.body {
            Body::Changes(c) => c.iter().rev().map(|c| &c.change).collect::<Vec<_>>(),
            _ => Vec::new(),
        })
    }

    /// Where `node` is: its parent and slot, or `None` once removed (or never there).
    pub fn at(&self, node: Id) -> Option<Frame> {
        for e in self.out.iter().rev() {
            match &e.body {
                Body::Transfer(TransferRec::Leave { node: n, pose, .. }) if *n == node => {
                    return Some(pose.frame);
                }
                Body::Changes(cs) => {
                    for c in cs.iter().rev() {
                        match &c.change {
                            Change::Remove { node: n } if *n == node => return None,
                            Change::Create { node: n, pose, .. }
                            | Change::Reparent { node: n, pose, .. }
                                if *n == node =>
                            {
                                return Some(pose.frame);
                            }
                            _ => {}
                        }
                    }
                }
                _ => {}
            }
        }
        let n = self.tree.node(self.tree.handle(node)?)?;
        Some(Frame {
            node: n.parent()?,
            slot: n.slot(),
        })
    }

    /// Whether `node` is `thing` or under it.
    pub fn within(&self, node: Id, thing: Id) -> bool {
        let mut at = Some(node);
        for _ in 0..64 {
            match at {
                Some(n) if n == thing => return true,
                Some(n) => at = self.at(n).map(|f| f.node),
                None => return false,
            }
        }
        false
    }

    /// Whether the entries written since remove `node`, or a node it is under.
    pub fn removed(&self, node: Id) -> bool {
        let mut n = node;
        for _ in 0..64 {
            if self
                .changes()
                .any(|c| matches!(c, Change::Remove { node: r } if *r == n))
            {
                return true;
            }
            match self.at(n) {
                Some(f) => n = f.node,
                None => return false,
            }
        }
        false
    }

    /// The own offsets of what slot `slot` of `parent` holds, or is given this tick (#7748: the places taken).
    fn taken_in(&self, parent: Id, slot: u64) -> Vec<Vec3> {
        let here = Frame {
            node: parent,
            slot: Some(slot),
        };
        let mut out = Vec::new();
        if let Some(h) = self.tree.handle(parent) {
            for c in self.tree.children(h).unwrap_or(&[]) {
                if let Some(n) = self.tree.node(*c)
                    && self.at(n.id()) == Some(here)
                    && let Some(p) = n.place()
                {
                    out.push(p.position);
                }
            }
        }
        for e in self.out {
            match &e.body {
                Body::Transfer(TransferRec::Leave { pose, .. }) if pose.frame == here => {
                    out.push(pose.position);
                }
                Body::Changes(cs) => out.extend(cs.iter().filter_map(|c| match &c.change {
                    Change::Create { pose, .. } if pose.frame == here => Some(pose.position),
                    _ => None,
                })),
                _ => {}
            }
        }
        out
    }

    /// The thing in slot `slot` of `parent`, if any.
    fn occupant(&self, parent: Id, slot: u64) -> Option<Id> {
        let here = Frame {
            node: parent,
            slot: Some(slot),
        };
        let mut seen = in_slot(self.tree, parent, slot)
            .into_iter()
            .collect::<Vec<_>>();
        for e in self.out {
            match &e.body {
                Body::Transfer(TransferRec::Leave { node, pose, .. }) if pose.frame == here => {
                    seen.push(*node);
                }
                Body::Changes(cs) => seen.extend(cs.iter().filter_map(|c| match &c.change {
                    Change::Create { node, pose, .. } if pose.frame == here => Some(*node),
                    _ => None,
                })),
                _ => {}
            }
        }
        seen.into_iter().find(|t| self.at(*t) == Some(here))
    }

    /// Every thing slot `slot` of `parent` holds, or is given this tick (#7898: what a slot of several counts).
    fn holders(&self, parent: Id, slot: u64) -> Vec<Id> {
        let here = Frame {
            node: parent,
            slot: Some(slot),
        };
        let mut seen: Vec<Id> = self
            .tree
            .handle(parent)
            .and_then(|h| self.tree.children(h))
            .unwrap_or(&[])
            .iter()
            .filter_map(|c| self.tree.node(*c))
            .filter(|n| n.slot() == Some(slot))
            .map(|n| n.id())
            .collect();
        for e in self.out {
            match &e.body {
                Body::Transfer(TransferRec::Leave { node, pose, .. }) if pose.frame == here => {
                    seen.push(*node);
                }
                Body::Changes(cs) => seen.extend(cs.iter().filter_map(|c| match &c.change {
                    Change::Create { node, pose, .. } if pose.frame == here => Some(*node),
                    _ => None,
                })),
                _ => {}
            }
        }
        let mut out: Vec<Id> = Vec::new();
        for t in seen {
            if !out.contains(&t) && self.at(t) == Some(here) {
                out.push(t);
            }
        }
        out
    }

    /// Every thing `body` holds now (its children, and what this tick's entries put in its hands), by id: what a
    /// `remove` of `{"held": <kind>}` reads (#8219).
    pub(super) fn held_by(&self, body: Id) -> Vec<Id> {
        let mut seen: Vec<Id> = self
            .tree
            .handle(body)
            .and_then(|h| self.tree.children(h))
            .unwrap_or(&[])
            .iter()
            .filter_map(|c| self.tree.node(*c))
            .map(|n| n.id())
            .collect();
        for e in self.out {
            match &e.body {
                Body::Transfer(TransferRec::Leave { node, pose, .. })
                    if pose.frame.node == body =>
                {
                    seen.push(*node);
                }
                Body::Changes(cs) => seen.extend(cs.iter().filter_map(|c| match &c.change {
                    Change::Create { node, pose, .. } | Change::Reparent { node, pose, .. }
                        if pose.frame.node == body =>
                    {
                        Some(*node)
                    }
                    _ => None,
                })),
                _ => {}
            }
        }
        seen.sort();
        seen.dedup();
        seen.retain(|t| self.at(*t).is_some_and(|f| f.node == body) && !self.removed(*t));
        seen
    }

    /// A node's kind (a thing made this tick has the kind its create names).
    pub(super) fn kind(&self, node: Id) -> Option<Name> {
        let made = self.changes().find_map(|c| match c {
            Change::Create { node: n, kind, .. } if *n == node => Some(kind.clone()),
            _ => None,
        });
        made.or_else(|| {
            self.tree
                .handle(node)
                .and_then(|h| self.tree.node(h))
                .map(|n| n.kind().clone())
        })
    }

    pub(super) fn audience(&self, node: Id) -> Audience {
        self.tree
            .handle(node)
            .and_then(|h| self.tree.node(h))
            .map_or(Audience::Everyone, |n| n.audience())
    }

    /// Field `field` of `node` as written: the last value written this tick, else the tree's (C24).
    pub fn field(&self, node: Id, field: u64) -> Option<Value> {
        let written = self.changes().find_map(|c| match c {
            Change::Set {
                node: n,
                field: f,
                to,
                ..
            } if *n == node && *f == field => Some(to.clone()),
            _ => None,
        });
        written.or_else(|| {
            let n = self.tree.node(self.tree.handle(node)?)?;
            n.fields().get(&field).cloned()
        })
    }

    /// The timers pending on `node` named `name`: the tree's, then those set and cleared this tick (C24).
    pub fn timers(&self, node: Id, name: &Name) -> Vec<Id> {
        let mut all: Vec<Id> = self
            .tree
            .timers()
            .iter()
            .filter(|(_, t)| t.node == node && &t.name == name)
            .map(|(id, _)| *id)
            .collect();
        for e in self.out {
            let Body::Timers(ts) = &e.body else { continue };
            for t in ts {
                match t {
                    TimerRec::Set { timer, name: n, .. }
                        if e.envelope.node == node && n == name =>
                    {
                        all.push(*timer);
                    }
                    TimerRec::Clear { timer } => all.retain(|t| t != timer),
                    _ => {}
                }
            }
        }
        all
    }

    /// Field `field` of `node`: the last value written, else the tree's, else `None` (the kind's default).
    pub fn amount(&self, node: Id, field: u64) -> Option<i64> {
        let written = self.changes().find_map(|c| match c {
            Change::Set {
                node: n,
                field: f,
                to,
                ..
            } if *n == node && *f == field => Some(to),
            _ => None,
        });
        match written {
            Some(v) => int(v),
            None => {
                let n = self.tree.node(self.tree.handle(node)?)?;
                n.fields().get(&field).and_then(int)
            }
        }
    }
}

/// What an effect works on: the view, the amount fields, the zone's header (for B4's transfer), the body, its hands'
/// slots, and the node the form is done at.
pub(crate) struct Cx<'a> {
    pub view: View<'a>,
    pub limits: &'a Limits,
    /// Every kind's state fields: a made thing's fields are read against its kind's (#4104).
    pub defs: &'a Defs,
    pub header: Option<&'a Header>,
    pub body: Id,
    /// The actor's Soul (the body, when the actor is not a Soul): a link `from: soul` ends at it (F15).
    pub soul: Id,
    pub hands: &'a [u64],
    /// The bodies and their families: a thing in another body's hand is not taken (#5275).
    pub controller: &'a crate::controller::Controller,
    pub node: Id,
    /// The things other runs reserve: none is removed, nor anything holding one.
    pub reserved: &'a [Id],
    /// #8725: each thing a body uses a place of (sits, lies or is joined at, is on its way into, climbs down), with that
    /// body ([`crate::slots::Slots::in_use`]): none is taken or put, nor anything it rests on.
    pub used: &'a [(Id, Id)],
    /// The effect's instant, world time (C24: a timed field settles to it, a timer counts from it).
    pub now: Micros,
    /// The world's stocked containers (#4837): a make of a stock's kind at one carries its pile's top row.
    pub stocks: &'a super::Stocks,
    /// Every kind's timed fields' defaults (#6371): a made thing has each set at the make.
    pub timed: &'a crate::timed::Defaults,
    /// Whether the body, where it stands now, is within a form's reach of a thing (the world's geometry,
    /// [`crate::host::Geometry::within_reach`]); `None` where it is not measured.
    pub within_reach: &'a dyn Fn(Id) -> Option<bool>,
    /// Whether the world holds slot `slot` of a thing as a seat (#7898: a body's place, [`crate::slots::Slots`]): no
    /// thing is put or made into one.
    pub body_place: &'a dyn Fn(Id, u64) -> bool,
    /// The kinds of the things the run names, as they were when it started ([`kinds_named`], #8632): how one of them
    /// gone since, which the tree no longer holds, is still named in its refusal.
    pub kinds: &'a BTreeMap<Id, Name>,
}

/// The things effect `e` of a run on `this` names: each must be in the world when the effect is worked out.
fn things(e: &Bound, this: Id) -> Vec<Id> {
    let of = |o: &Of| match o {
        Of::This => this,
        Of::Node(id) => *id,
    };
    match e {
        Bound::Set { .. }
        | Bound::Add { .. }
        | Bound::Link { .. }
        | Bound::Unlink { .. }
        | Bound::Timer { .. }
        | Bound::Timed { .. }
        | Bound::End { .. }
        | Bound::RemoveHeld { .. }
        | Bound::TransferHeld { .. }
        | Bound::Here => Vec::new(),
        Bound::Transfer { from, into, .. } => vec![of(from), of(into)],
        Bound::Make { .. } => vec![this],
        Bound::Remove { what } | Bound::Take { what } => vec![of(what)],
        Bound::Put { what, on, .. } => vec![of(what), on.unwrap_or(this)],
    }
}

/// The kind of the thing a run is on and of each thing its effects name, read off the tree as the run starts (#8632):
/// what the world still knows of one of them once it is gone, for [`gone`]'s words.
pub(crate) fn kinds_named(tree: &Tree, node: Id, effects: &[Bound]) -> BTreeMap<Id, Name> {
    std::iter::once(node)
        .chain(effects.iter().flat_map(|e| things(e, node)))
        .filter_map(|t| {
            let n = tree.node(tree.handle(t)?)?;
            Some((t, n.kind().clone()))
        })
        .collect()
}

fn set(node: Id, field: u64, to: i64, by: Option<i64>) -> Entry {
    (
        node,
        Audience::Everyone,
        Body::Changes(vec![ChangeRec {
            change: Change::Set {
                node,
                field,
                to: value(to),
                by,
            },
            rest: Rest::new(),
        }]),
    )
}

fn mint(m: &mut Minter) -> R<Id> {
    m.mint().map_err(|e| Refusal {
        name: "id-counter-exhausted",
        detail: e.to_string(),
    })
}

/// [`Cx::fields`], on a view alone.
fn fields_of<'l>(view: &View, limits: &'l Limits, node: Id) -> Option<&'l BTreeMap<u64, Limit>> {
    if let Some(Value::Text(entry)) = view.field(node, F_ENTRY)
        && let Some(fields) = of_kind(limits, entry.as_str())
    {
        return Some(fields);
    }
    of_kind(limits, view.kind(node)?.as_str())
}

/// #8854: whether `thing` still holds some of a field in `moved`, above that field's least: a form that moves those out
/// of what is held never removes such a thing, so what did not fit is not lost.
pub(super) fn still_holds(view: &View, limits: &Limits, thing: Id, moved: &[Name]) -> bool {
    fields_of(view, limits, thing).is_some_and(|fields| {
        fields.iter().any(|(n, l)| {
            l.int
                && moved.contains(&l.name)
                && view.amount(thing, *n).unwrap_or(l.default) > l.min.unwrap_or(0)
        })
    })
}

/// #8854: the sets that move `amount` of field `field` to `node` out of what `body` holds of kind `kind`, but what is
/// `busy` (another run has it in use, or it holds such a thing). Every thing held of that kind with such a field counts
/// as one amount, drawn in order of their ids. The sets balance, and land in one part with the form's other effects, so
/// the amount is in one place at every moment. Holding none is refused `not-held` and more than `node` has room for
/// `no-room`, but never in a `leave`: that moves what there is and what fits.
#[allow(clippy::too_many_arguments)]
pub(super) fn out_of_hands(
    view: &View,
    limits: &Limits,
    node: Id,
    body: Id,
    (kind, field): (&Name, &Name),
    amount: Amount,
    leave: bool,
    busy: &[Id],
) -> R<Vec<Entry>> {
    let on = |t: Id| {
        fields_of(view, limits, t)?
            .iter()
            .find(|(_, l)| l.name == *field && l.int)
            .map(|(n, l)| (t, *n, l, view.amount(t, *n).unwrap_or(l.default)))
    };
    let Some((_, to, into, has)) = on(node) else {
        return match leave {
            true => Ok(Vec::new()),
            false => refuse(
                "field-unknown",
                format!("field {} of {}", field.as_str(), show(node)),
            ),
        };
    };
    let held: Vec<_> = view
        .held_by(body)
        .into_iter()
        .filter(|t| {
            view.kind(*t)
                .is_some_and(|k| plain(k.as_str()) == plain(kind.as_str()))
        })
        .filter(|t| !busy.iter().any(|r| view.within(*r, *t)))
        .filter_map(on)
        .filter(|(_, _, l, _)| l.unit == into.unit)
        .map(|(t, n, l, there)| (t, n, there, there.saturating_sub(l.min.unwrap_or(0)).max(0)))
        .collect();
    if held.is_empty() && !leave {
        return refuse(
            "not-held",
            format!(
                "{} holds no {}; next: take one in hand, then ask again",
                show(body),
                plain(kind.as_str())
            ),
        );
    }
    let room = into
        .max
        .map_or(i64::MAX - has.max(0), |m| m.saturating_sub(has).max(0));
    let all = held.iter().fold(0i64, |n, h| n.saturating_add(h.3));
    let asked = match amount {
        Amount::Units(n) => n.min(all),
        Amount::Room => room.min(all),
    };
    if asked > room && !leave {
        return refuse(
            "no-room",
            format!(
                "{} has room for {room}, {asked} asked; next: make room in it, or give it to one that has room",
                show(node)
            ),
        );
    }
    let moved = asked.min(room);
    let mut out = Vec::new();
    let mut left = moved;
    for (t, n, there, above) in held {
        let some = left.min(above);
        if some > 0 {
            out.push(set(t, n, there - some, Some(-some)));
        }
        left -= some;
    }
    if moved > 0 {
        out.push(set(node, to, has + moved, Some(moved)));
    }
    Ok(out)
}

impl Cx<'_> {
    fn of(&self, o: Of) -> Id {
        match o {
            Of::This => self.node,
            Of::Node(id) => id,
        }
    }

    /// `thing-missing` for `thing` ([`gone`], #8632), named by its kind: the one its node has, while the tree as of the
    /// tick's start holds it or this tick's entries made it, else the one the run kept from its start.
    fn gone<T>(&self, thing: Id) -> R<T> {
        let kind = self
            .view
            .kind(thing)
            .or_else(|| self.kinds.get(&thing).cloned());
        Err(gone(thing, kind.as_ref().map(Name::as_str)))
    }

    /// The amount fields of `node`: those of the entry its map row borrows ([`F_ENTRY`]; W14, #4090), as its needs and
    /// its forms are read, else its own kind's: by its full name, or, for a kind written without its hash, the one
    /// revision loaded of that `namespace:name`. Before, a transfer from a thing that borrows its entry (a Mars sink
    /// that borrows the sink's) was refused `field-unknown`: its own kind has no fields.
    fn fields(&self, node: Id) -> Option<&BTreeMap<u64, Limit>> {
        fields_of(&self.view, self.limits, node)
    }

    /// Field `name` of a thing of kind `kind` made with it set to `to` (#4104), read against that kind's own field
    /// of the name: its number and the value written. A whole number within its least and capacity (`out-of-range`),
    /// a flag, or one of its enum's values, written as a name in the made kind's namespace as a set writes one
    /// (`not-allowed`). Refused `field-unknown` when the kind has no such field, or its fields are not loaded here (a
    /// creator's kind, or a kind loaded only for its places, areas, stocks or rides), `value-type` for a value of
    /// another type.
    fn init(&self, kind: &Name, name: &Name, to: &Init) -> R<(u64, Value)> {
        let Some(fields) = of_kind(self.defs, kind.as_str()) else {
            return refuse(
                "field-unknown",
                format!(
                    "field {} of {}: kind not loaded",
                    name.as_str(),
                    kind.as_str()
                ),
            );
        };
        let (n, f) = fields
            .iter()
            .find(|(_, f)| f.name == *name)
            .ok_or_else(|| Refusal {
                name: "field-unknown",
                detail: format!("field {} of {}", name.as_str(), kind.as_str()),
            })?;
        let at = || format!("{} of {}: {to:?}", name.as_str(), kind.as_str());
        let v = match (to, &f.ty) {
            (Init::Int(i), Type::Int | Type::Duration) => {
                let least = f.min.or(matches!(f.ty, Type::Duration).then_some(0));
                if least.is_some_and(|m| *i < m) || f.max.is_some_and(|m| *i > m) {
                    return refuse("out-of-range", at());
                }
                value(*i)
            }
            (Init::Flag(b), Type::Bool) => Value::Uint(u64::from(*b)),
            (Init::Name(v), Type::Enum(values)) => {
                let bare = |t: &str| t.rsplit(':').next().unwrap_or(t).to_owned();
                let ns = plain(kind.as_str())
                    .split_once(':')
                    .map_or("souls", |(ns, _)| ns);
                let listed = values.iter().any(|x| bare(x.as_str()) == bare(v));
                match Name::new(&format!("{ns}:{}", bare(v))) {
                    Some(n) if listed => Value::Text(n),
                    _ => return refuse("not-allowed", at()),
                }
            }
            _ => return refuse("value-type", at()),
        };
        Ok((*n, v))
    }

    /// Field `field`'s limit on `node`'s kind, refused `field-unknown` when the kind has no such amount field: the
    /// words name the entry or kind it was looked for in (#8267), as a field number alone tells an agent nothing.
    fn limit(&self, node: Id, field: u64) -> R<&Limit> {
        self.fields(node)
            .and_then(|fs| fs.get(&field))
            .ok_or_else(|| {
                let of = match self.view.field(node, F_ENTRY) {
                    Some(Value::Text(e)) => Some(e.as_str().to_owned()),
                    _ => self.view.kind(node).map(|k| plain(k.as_str()).to_owned()),
                };
                let of =
                    of.map_or_else(|| "it has no kind".to_owned(), |k| format!("its kind {k}"));
                Refusal {
                    name: "field-unknown",
                    detail: format!(
                        "amount {field} of {}: {of} has no amount numbered so",
                        show(node)
                    ),
                }
            })
    }

    /// The amount field named `name` on `node` ([`Cx::fields`]), with its number (E5: a transfer's two ends may be
    /// of kinds that number it differently), refused `field-unknown` when the kind has no `int` field of that name.
    fn named(&self, node: Id, name: &Name) -> R<(u64, &Limit)> {
        self.fields(node)
            .and_then(|fs| fs.iter().find(|(_, l)| l.name == *name && l.int))
            .map(|(n, l)| (*n, l))
            .ok_or_else(|| Refusal {
                name: "field-unknown",
                detail: format!("field {} of {}", name.as_str(), show(node)),
            })
    }

    /// The field named `name` on `node` a transfer lands in: an amount field ([`Cx::named`]), else a timed field of its
    /// entry, settled to now (#7264); refused `field-unknown` when it has neither.
    fn lands(&self, node: Id, name: &Name) -> R<Lands<'_>> {
        if let Ok((n, l)) = self.named(node, name) {
            return Ok(Lands {
                n,
                unit: l.unit.as_ref().map(|u| Cow::Borrowed(u.as_str())),
                has: self.view.amount(node, n).unwrap_or(l.default),
                max: l.max,
                per_s: None,
            });
        }
        let entry = match self.view.field(node, F_ENTRY) {
            Some(Value::Text(e)) => Some(e.as_str().to_owned()),
            _ => self.view.kind(node).map(|k| k.as_str().to_owned()),
        };
        // A kind the world defines is read from its record as the tree holds it, in the same rows (#7636).
        let held = |full: &str| replica::kinds::defined::defined_named(self.view.tree, full);
        let Some((n, d)) = entry.and_then(|e| self.timed.named(&e, name.as_str(), &held)) else {
            return refuse(
                "field-unknown",
                format!("field {} of {}", name.as_str(), show(node)),
            );
        };
        let held = self
            .view
            .field(node, n)
            .and_then(|v| Timed::from_value(&v))
            .unwrap_or(d.default);
        let has = held.at(d.bounds, self.now).map_err(|e| Refusal {
            name: e.name(),
            detail: format!("field {n} of {}", show(node)),
        })?;
        // A value below zero (a timed field with no least) holds no amount, as the reference refuses it.
        if has < 0 {
            return refuse(
                "out-of-range",
                format!("field {n} of {}: {has}", show(node)),
            );
        }
        Ok(Lands {
            n,
            unit: d.unit.map(Cow::Owned),
            has,
            max: d.bounds.max,
            per_s: Some(held.per_s),
        })
    }

    /// The first of the body's hands whose slot is free: `take-needs-hands` with none, `hands-full` with none free.
    fn free_hand(&self) -> R<Frame> {
        if self.hands.is_empty() {
            return refuse(
                "take-needs-hands",
                format!("{} has no hands", show(self.body)),
            );
        }
        self.hands
            .iter()
            .find(|s| self.view.occupant(self.body, **s).is_none())
            .map(|s| Frame {
                node: self.body,
                slot: Some(*s),
            })
            .ok_or_else(|| Refusal {
                name: "hands-full",
                detail: format!("{} has no free hand", show(self.body)),
            })
    }

    /// Slot `slot` of `node` (the form's node, or another thing a slot argument names, E14), refused `slot-occupied`
    /// when it holds as many as its slots row's `most` (else one), the rule the auditor's `slot-over-full` reads
    /// (`ground::scene::slot_most`, #7898).
    fn free_slot(&self, node: Id, slot: u64) -> R<Frame> {
        // #7898: a slot the world holds as a seat is a body's place, never a thing's, whatever its `most`
        if (self.body_place)(node, slot) {
            return refuse(
                "slot-occupied",
                format!(
                    "slot {slot} of {} is a body's place: it holds bodies, not things; next: choose a place that \
                     holds things",
                    show(node)
                ),
            );
        }
        let most = self
            .view
            .field(node, crate::ground::scene::F_SLOTS)
            .and_then(|v| crate::ground::scene::slot_most(&v, slot))
            .map_or(1, |m| usize::try_from(m).unwrap_or(usize::MAX))
            .max(1);
        if self.view.holders(node, slot).len() >= most {
            return Err(crate::slots::slot_taken(node, slot, most));
        }
        Ok(Frame {
            node,
            slot: Some(slot),
        })
    }

    /// Where a thing goes in slot `slot` of `into`, for a put and a make alike (#7748, #7898): a slot whose row names
    /// places or hangs what it holds takes it at its first free place (`slot_spot`), with its pose there; every place
    /// taken is `slot-occupied`. Any other slot takes it at its point while it holds fewer than its `most`
    /// ([`Cx::free_slot`]), with no pose of its own (`None`).
    fn slot_place(&self, into: Id, slot: u64) -> R<(Frame, Option<(Vec3, Quat)>)> {
        let slots = self.view.field(into, crate::ground::scene::F_SLOTS);
        let Some(v) = slots.filter(|v| crate::ground::scene::slot_has_places(v, slot)) else {
            return Ok((self.free_slot(into, slot)?, None));
        };
        let taken = self.view.taken_in(into, slot);
        let room = crate::ground::scene::slot_spots(&v, slot).map_or(0, |(spots, _)| spots.len());
        let spot = (taken.len() < room)
            .then(|| crate::ground::scene::slot_spot(&v, slot, &taken))
            .flatten();
        let Some(spot) = spot else {
            return Err(crate::slots::slot_taken(into, slot, room));
        };
        Ok((
            Frame {
                node: into,
                slot: Some(slot),
            },
            Some(spot),
        ))
    }

    fn transfer(&self, m: &mut Minter, thing: Id, to: Frame) -> R<Vec<Entry>> {
        let Some(header) = self.header else {
            return refuse("zone-unknown", "a transfer needs the zone's header");
        };
        let id = mint(m)?;
        Ok(transfer(header, thing, self.view.audience(thing), to, id).to_vec())
    }

    /// A thing of `kind` made where the body stands (#6520), at the place the world planned for it off the clock: one
    /// `Create` with the planned id, parent and pose, written by its parent's entry, with the kind's made fields, the
    /// planner's and those its `create` sets (#4104, read against the kind's own; one refused, nothing is made). The
    /// planner's id is the one committed, so no id is minted here. Refused `thing-missing` when the parent is gone, and
    /// `effect-not-built` for a place planned for another kind.
    pub fn made_here(&self, kind: &Name, inits: &[(Name, Init)], place: Made) -> R<Vec<Entry>> {
        // The place planned for this piece: the same kind, whichever revision the planner read it by.
        if plain(place.kind.as_str()) != plain(kind.as_str()) {
            return refuse(
                "effect-not-built",
                format!(
                    "a place for {} given to {}",
                    place.kind.as_str(),
                    kind.as_str()
                ),
            );
        }
        let root = self.view.tree.handle(place.parent) == Some(self.view.tree.root());
        if self.view.at(place.parent).is_none() && !root {
            return self.gone(place.parent);
        }
        let inits = inits
            .iter()
            .map(|(name, to)| self.init(kind, name, to))
            .collect::<R<Vec<_>>>()?;
        let mut fields = made_fields(self.view.tree, kind);
        fields.extend(place.fields);
        fields.extend(inits);
        Ok(vec![(
            place.parent,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: Change::Create {
                    node: place.node,
                    kind: kind.clone(),
                    pose: place.pose,
                    audience: Audience::Everyone,
                    fields,
                },
                rest: Rest::new(),
            }]),
        )])
    }

    /// The entries effect `e` writes, in order, as one part: refused by name when it cannot be done. A thing it names
    /// that is gone (removed, or under a thing removed, this tick or before) is refused `thing-missing`.
    pub fn entries(&self, m: &mut Minter, e: &Bound) -> R<Vec<Entry>> {
        let named = things(e, self.node);
        let missing = |t: &Id| self.view.at(*t).is_none() || self.view.removed(*t);
        if let Some(t) = named.iter().find(|t| missing(t)) {
            return self.gone(*t);
        }
        if self.view.removed(self.node) {
            return self.gone(self.node);
        }
        match e {
            Bound::Set { field, to } => Ok(vec![(
                self.node,
                Audience::Everyone,
                Body::Changes(vec![ChangeRec {
                    change: Change::Set {
                        node: self.node,
                        field: *field,
                        to: to.clone(),
                        by: None,
                    },
                    rest: Rest::new(),
                }]),
            )]),
            // A count moved by a whole number (C22): its value now (or its default) plus `by`, within its least and
            // its capacity, written as a plain set, as today's engine writes it; nothing balances it.
            Bound::Add { field, by } => {
                let l = self.limit(self.node, *field)?;
                let has = self.view.amount(self.node, *field).unwrap_or(l.default);
                match has.checked_add(*by) {
                    Some(to) if to >= l.min.unwrap_or(0) && l.max.is_none_or(|m| to <= m) => {
                        Ok(vec![(
                            self.node,
                            Audience::Everyone,
                            Body::Changes(vec![ChangeRec {
                                change: Change::Set {
                                    node: self.node,
                                    field: *field,
                                    to: value(to),
                                    by: None,
                                },
                                rest: Rest::new(),
                            }]),
                        )])
                    }
                    _ => refuse(
                        "out-of-range",
                        format!("field {field} of {}: {has} by {by}", show(self.node)),
                    ),
                }
            }
            Bound::Transfer {
                field,
                from,
                into,
                into_field,
                amount,
            } => {
                let (from, into) = (self.of(*from), self.of(*into));
                // The field it lands in: the same on another thing, or another field of the one thing (#4103).
                let lands = into_field.as_ref().unwrap_or(field);
                if from == into && lands == field {
                    return refuse("transfer-to-itself", show(from));
                }
                let ((nf, src), dst) = (self.named(from, field)?, self.lands(into, lands)?);
                let Some(scale) =
                    unit_scale(src.unit.as_ref().map(Name::as_str), dst.unit.as_deref())
                else {
                    return refuse(
                        "units-differ",
                        format!("{} into {}", field.as_str(), lands.as_str()),
                    );
                };
                let there = self.view.amount(from, nf).unwrap_or(src.default);
                let above = there.saturating_sub(src.min.unwrap_or(0)).max(0);
                // The target's room in the source's unit, rounded down (#7264).
                let room = dst
                    .max
                    .map_or(i64::MAX, |m| m.saturating_sub(dst.has).max(0))
                    / scale;
                // The reference's one number (`measure`, form-rules): what is asked, down to what the source has above
                // its least. A count beyond the target's room is refused, never moved in part; `"room"` asks just that.
                let moved = match amount {
                    Amount::Units(n) => (*n).min(above),
                    Amount::Room => room.min(above),
                };
                if moved > room {
                    return refuse(
                        "no-room",
                        format!("{} has room for {room}, {moved} asked", show(into)),
                    );
                }
                // Nothing to move (an ask of 0, as a caddy's blend of no mint, or a source at its least, as a caddy's
                // recover of an empty mint well) is never refused, as the reference never refuses it: both fields are
                // written as they are, so its receipt is in the log like any other effect's and the form's other
                // effects stand.
                // Between two fields of one thing the two sets are plain: the tree balances `by`s by the field's
                // name, and these are two names. Both come from the one number worked out here.
                // So are the two sets into a timed field or a finer unit (#7264): `by`s balance one field in one unit.
                let by = |b: i64| (from != into && scale == 1 && dst.per_s.is_none()).then_some(b);
                let landed = moved
                    .checked_mul(scale)
                    .and_then(|m| dst.has.checked_add(m))
                    .ok_or_else(|| Refusal {
                        name: "out-of-range",
                        detail: format!("field {} of {}", dst.n, show(into)),
                    })?;
                let lands_at = match dst.per_s {
                    None => set(into, dst.n, landed, by(moved)),
                    Some(per_s) => (
                        into,
                        Audience::Everyone,
                        Body::Changes(vec![ChangeRec {
                            change: Change::Set {
                                node: into,
                                field: dst.n,
                                to: Timed {
                                    value: landed,
                                    per_s,
                                    set_us: self.now,
                                }
                                .to_value(),
                                by: None,
                            },
                            rest: Rest::new(),
                        }]),
                    ),
                };
                Ok(vec![set(from, nf, there - moved, by(-moved)), lands_at])
            }
            Bound::Make {
                kind,
                into,
                set: inits,
            } => {
                // #7898: made into a slot, it goes where a put would put it (`slot_place`): a place of a slot that
                // names places, else the slot's point.
                let (frame, spot) = match into {
                    Place::Hand => (self.free_hand()?, None),
                    Place::Slot(s) => self.slot_place(self.node, *s)?,
                    // Placed by the world off the clock ([`Cx::made_here`]): never worked out here.
                    Place::Here => return refuse("effect-not-built", "create here with no place"),
                };
                let (position, orientation) = spot.unwrap_or((Vec3::ZERO, Quat::IDENTITY));
                // The fields its `create` sets (#4104), each read against the made kind's own before any id is
                // minted: one refused, nothing is made.
                let inits = inits
                    .iter()
                    .map(|(name, to)| self.init(kind, name, to))
                    .collect::<R<Vec<_>>>()?;
                let node = mint(m)?;
                let mut fields = made_fields(self.view.tree, kind);
                // A stock's take (#4837): the made thing carries the row at the top of the container's pile.
                if let Some(s) = self
                    .stocks
                    .get(&self.node)
                    .filter(|s| s.kind == plain(kind.as_str()))
                {
                    fields.extend(s.carried(self.view.amount(self.node, s.count)));
                }
                fields.extend(inits);
                // Its kind's timed fields, set now (#6371), where the make writes none itself.
                // A kind the world defines is read from its record as the tree holds it (#6780).
                self.timed
                    .fill(kind.as_str(), &mut fields, self.now, &|full| {
                        replica::kinds::defined::defined_named(self.view.tree, full)
                    });
                Ok(vec![(
                    frame.node,
                    Audience::Everyone,
                    Body::Changes(vec![ChangeRec {
                        change: Change::Create {
                            node,
                            kind: kind.clone(),
                            pose: Pose {
                                frame,
                                position,
                                orientation,
                                support: Support::Slot,
                            },
                            audience: Audience::Everyone,
                            fields,
                        },
                        rest: Rest::new(),
                    }]),
                )])
            }
            Bound::Remove { what } => {
                let thing = self.of(*what);
                // #8725: nor one a body uses a place of, wherever it is held (a thing parked in this one's slot).
                self.not_in_use(thing)?;
                // The node the form is done at may remove itself (#6520: a loaf portioned where it lies), never with a
                // body on or in it: its subtree goes with it.
                if thing == self.node
                    && let Some(b) = self
                        .controller
                        .ids()
                        .find(|b| *b != thing && self.view.within(*b, thing))
                {
                    return refuse(
                        crate::slots::THING_IN_USE,
                        format!("{} is on or in {}", show(b), show(thing)),
                    );
                }
                match self.view.at(thing) {
                    Some(f) if thing == self.node || f.node == self.node || f.node == self.body => {
                        Ok(vec![(
                            thing,
                            self.view.audience(thing),
                            Body::Changes(vec![ChangeRec {
                                change: Change::Remove { node: thing },
                                rest: Rest::new(),
                            }]),
                        )])
                    }
                    _ => refuse(
                        "not-held",
                        format!(
                            "neither {} nor {} holds {}",
                            show(self.node),
                            show(self.body),
                            show(thing)
                        ),
                    ),
                }
            }
            Bound::TransferHeld {
                field,
                kind,
                amount,
                leave,
            } => out_of_hands(
                &self.view,
                self.limits,
                self.node,
                self.body,
                (kind, field),
                *amount,
                *leave,
                self.reserved,
            ),
            // #8219: what the body holds of the kind, every one, each removed with what it holds; none held writes
            // nothing and is never refused. One another run of the body's holds (reserved) stays in its hand.
            // One that still holds some of what the form moves out of it is kept (#8854).
            Bound::RemoveHeld { kind, moved } => Ok(self
                .view
                .held_by(self.body)
                .into_iter()
                .filter(|t| {
                    self.view
                        .kind(*t)
                        .is_some_and(|k| plain(k.as_str()) == plain(kind.as_str()))
                })
                .filter(|t| !self.reserved.iter().any(|r| self.view.within(*r, *t)))
                .filter(|t| !still_holds(&self.view, self.limits, *t, moved))
                .map(|thing| {
                    (
                        thing,
                        self.view.audience(thing),
                        Body::Changes(vec![ChangeRec {
                            change: Change::Remove { node: thing },
                            rest: Rest::new(),
                        }]),
                    )
                })
                .collect()),
            Bound::Take { what } => {
                let thing = self.of(*what);
                crate::slots::hands::not_held_by_another(
                    self.controller,
                    self.view.at(thing),
                    self.body,
                    thing,
                )?;
                self.not_in_use(thing)?;
                let to = self.free_hand()?;
                self.transfer(m, thing, to)
            }
            Bound::Put { what, slot, on } => {
                let thing = self.of(*what);
                let into = on.unwrap_or(self.node);
                // Held by the body, or standing loose beside it, on what the body stands on (a thing wheeled or
                // pushed into the slot, C12). Beside is measured at the put (#7235): within the form's reach of where
                // the body stands now, never anywhere on the same ground, so nothing is put in from afar.
                let loose = |f: Frame| {
                    f.slot.is_none() && self.view.at(self.body).is_some_and(|b| b.node == f.node)
                };
                match self.view.at(thing) {
                    Some(f) if f.node == self.body => {}
                    Some(f) if loose(f) => {
                        if (self.within_reach)(thing) == Some(false) {
                            return refuse(
                                "not-held",
                                format!(
                                    "{} is not within reach of {}",
                                    show(thing),
                                    show(self.body)
                                ),
                            );
                        }
                    }
                    _ => {
                        return refuse(
                            "not-held",
                            format!("{} holds no {}", show(self.body), show(thing)),
                        );
                    }
                }
                if self.view.within(into, thing) {
                    return refuse(
                        "would-hold-itself",
                        format!("{} is {} or in it", show(into), show(thing)),
                    );
                }
                self.not_in_use(thing)?;
                self.not_fixed_unjudged(thing, into, *slot)?;
                // #7748: at the slot's first free place when its row names places or hangs what it holds, else at
                // its point while it holds fewer than its `most` (`slot_place`).
                match self.slot_place(into, *slot)? {
                    (frame, Some((position, orientation))) => {
                        let Some(header) = self.header else {
                            return refuse("zone-unknown", "a transfer needs the zone's header");
                        };
                        let pose = Pose {
                            frame,
                            position,
                            orientation,
                            support: Support::Slot,
                        };
                        Ok(
                            transfer_at(header, thing, self.view.audience(thing), pose, mint(m)?)
                                .to_vec(),
                        )
                    }
                    (to, None) => self.transfer(m, thing, to),
                }
            }
            Bound::Link {
                ty,
                soul,
                most,
                next,
            } => super::links::link(self, m, ty, *soul, *most, next.as_ref()),
            Bound::Unlink { ty, soul, all, to } => {
                // Every end freed changes what those bodies use (BUILDSAFE, C24): not while another run holds it.
                if *all && self.reserved.contains(&self.node) {
                    return refuse(
                        "thing-reserved",
                        format!("{} is held by another run", show(self.node)),
                    );
                }
                super::links::unlink(self, m, ty, *soul, *all, to.as_ref())
            }
            Bound::Timer { form, after, keep } => {
                let pending = self.view.timers(self.node, form);
                // A kept timer (#6372): one pending stays as it is and none is set; the entry writes nothing, as `here`
                // does, so the form's events keep their numbers.
                if *keep && !pending.is_empty() {
                    return Ok(vec![(
                        self.node,
                        Audience::Everyone,
                        Body::Changes(Vec::new()),
                    )]);
                }
                let mut timers: Vec<TimerRec> = pending
                    .into_iter()
                    .map(|timer| TimerRec::Clear { timer })
                    .collect();
                timers.push(TimerRec::Set {
                    timer: mint(m)?,
                    due: self.now.saturating_add(*after),
                    name: form.clone(),
                });
                Ok(vec![(self.node, Audience::Everyone, Body::Timers(timers))])
            }
            Bound::Timed {
                field,
                to,
                per_s,
                default,
                bounds,
            } => {
                let held = self
                    .view
                    .field(self.node, *field)
                    .and_then(|v| Timed::from_value(&v))
                    .unwrap_or(*default);
                let now = held.at(*bounds, self.now).map_err(|e| Refusal {
                    name: e.name(),
                    detail: format!("field {field} of {}", show(self.node)),
                })?;
                let three = Timed {
                    value: to.unwrap_or(now),
                    per_s: *per_s,
                    set_us: self.now,
                };
                Ok(vec![(
                    self.node,
                    Audience::Everyone,
                    Body::Changes(vec![ChangeRec {
                        change: Change::Set {
                            node: self.node,
                            field: *field,
                            to: three.to_value(),
                            by: None,
                        },
                        rest: Rest::new(),
                    }]),
                )])
            }
            // Told by the forms' own writer (`Forms::emit`, #6929), each member at its node: here it changes nothing.
            Bound::End { .. } => Ok(vec![(
                self.node,
                Audience::Everyone,
                Body::Changes(Vec::new()),
            )]),
            Bound::Here => match self.view.at(self.body) {
                Some(f) if f.node == self.node && f.slot.is_some() => refuse(
                    "body-seated",
                    format!("{} is in a slot of {}", show(self.body), show(self.node)),
                ),
                _ => Ok(vec![(
                    self.node,
                    Audience::Everyone,
                    Body::Changes(Vec::new()),
                )]),
            },
        }
    }

    /// BUILDSAFE for a take, a put or a removal (C24): a thing another run reserves, or one holding such a thing (a seat a body
    /// uses, a bed it lies in), is refused `thing-reserved`, never moved from under it.
    ///
    /// #8725: so is one a body uses a place of, or one such a thing rests on (a seat, a bed, a join point, the same for
    /// every thing that offers places): refused `thing-in-use`, naming the body and the way out, and nothing moves.
    fn not_in_use(&self, thing: Id) -> R<()> {
        if let Some(t) = self.reserved.iter().find(|t| self.view.within(**t, thing)) {
            return refuse(
                "thing-reserved",
                format!("{} is held by another run", show(*t)),
            );
        }
        match self.used.iter().find(|(t, _)| self.view.within(*t, thing)) {
            Some((t, user)) => Err(crate::slots::thing_in_use(Some(self.body), *t, *user)),
            None => Ok(()),
        }
    }
}

impl Cx<'_> {
    /// A thing of a creator's kind with solids goes where it is fixed geometry (a slot its holder gives a point,
    /// N19) only by an edit or a set-down, which judge what it would bury or cut off (BUILDSAFE). A form's put or
    /// reparent judges nothing, so it is refused `solid-into-slot` (#3697 re-review); a boot thing keeps today's
    /// behaviour (C12).
    fn not_fixed_unjudged(&self, thing: Id, into: Id, slot: u64) -> R<()> {
        let tree = self.view.tree;
        let Some(kind) = self.view.kind(thing) else {
            return Ok(());
        };
        if replica::kinds::defined::defined_named(tree, kind.as_str()).is_none() {
            return Ok(());
        }
        let solid = self
            .view
            .field(thing, crate::ground::scene::F_SOLIDS)
            .is_some()
            || !made_fields(tree, &kind).is_empty();
        let pointed = matches!(
            self.view.field(into, crate::ground::scene::F_SLOTS),
            Some(Value::Array(rows)) if rows.iter().any(|r| matches!(
                r,
                Value::Array(c) if c.first().and_then(int) == i64::try_from(slot).ok()
            ))
        );
        if solid && pointed {
            return refuse(
                "solid-into-slot",
                format!(
                    "{} has solids and slot {slot} of {} is fixed ground: set it down instead, where it is judged",
                    show(thing),
                    show(into)
                ),
            );
        }
        Ok(())
    }
}

/// The fields a made thing starts with: a creator's kind's solids (N1's field 12, from its record's bounds), as the
/// creator's own place gives it (#3697 review). Such a thing is made only into a hand (into a slot is `kind.effects`
/// at define, since a made thing is not judged for what it would bury), so the set-down that puts it in the world
/// judges it and walkers then go round it; none for a boot kind, whose solids come from its geometry as today.
pub(crate) fn made_fields(tree: &Tree, kind: &Name) -> BTreeMap<u64, Value> {
    replica::kinds::defined::defined_named(tree, kind.as_str())
        .and_then(|d| replica::kinds::defined::solids_of(&d.entry))
        .map(|s| BTreeMap::from([(crate::ground::scene::F_SOLIDS, s)]))
        .unwrap_or_default()
}
