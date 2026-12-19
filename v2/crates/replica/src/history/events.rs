//! The event index and the coarse levels (Engine v2 V4, #2713): how a viewer finds events by time without reading the
//! history. Both are views (T7), made from T6's named events, so both are keyed by audience; only the public
//! audience's are built here (T8). The layout is in `v2/docs/archive.md`.
//!
//! 1. **The event index** lists public named events, one row each: time, kind (the event's name), node and actor (a
//!    Soul, a creator or the world, as T6's envelope names it). Nothing else: no fields, so no text reference and no
//!    words, and no account id (a creator is named by a principal id, T8). An effect whose audience is not everyone
//!    gives no row, and neither does one whose node or actor is on the redaction list. It is split by world hour: an
//!    hour of [`SPLIT`] events or more is an object of its own, and a day's object holds the rest of its rows and
//!    names those hours, so a quiet world writes one object a day. A thing that changes holder also has a row under
//!    itself, whether or not the log names an event for it ([`part_rows`], #8801): `souls:taken`, `souls:given`,
//!    `souls:lifted`, `souls:set-down`, `souls:put` or `souls:made`, a crew's carry one for each carrier. No row,
//!    whatever its sort, tells of a thing that is private, or in a private thing or a closed container, as the world
//!    stood then ([`Unseen`], #8837).
//!    `{1: format, 2: day, 3: hour (an hour's object), 4: [kind, ...], 5: [[at µs, kind number, node, actor], ...],
//!    6: [split hour, ...] (a day's, when any)}`, the kinds listed once, in order of first use.
//! 2. **Coarse levels** count those events by kind: per ten minutes for a day, and per day for a year (365 world
//!    days). `{1: format, 2: span (1 a day, 2 a year), 3: day or year, 4: [kind, ...], 5: [[slot, kind number,
//!    count], ...]}`, rows in order of slot, then kind number. A day's timeline is drawn from its counts alone.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::activity::MEMBER;
use crate::effects::{
    Actor, Body, Change, ChangeRec, Effect, Event, NodeState, Refusal, State, TransferRec, read_id,
};
use crate::encode::{Name, Value, decode, encode};
use crate::ids::Id;
use crate::pose::Frame;
use crate::views::Redactions;
use crate::world_model::{Audience, plain};

use super::{DAY, day_of};

type R<T> = Result<T, Refusal>;

fn refuse<T>(name: &'static str, detail: impl Into<String>) -> R<T> {
    Err(Refusal {
        name,
        detail: detail.into(),
    })
}

/// The event index and coarse-level format this build writes and reads.
pub const FORMAT: u64 = 1;

/// A world hour, µs: the event index is split by hour.
pub const HOUR: i64 = 3_600_000_000;

/// A day's coarse level counts per ten minutes of world time.
pub const TEN_MINUTES: i64 = 600_000_000;

/// A year's coarse level counts per world day, over this many days.
pub const YEAR_DAYS: i64 = 365;

/// The public audience's name in keys: the views here are keyed by audience, and only this one is built.
pub const PUBLIC: &str = "everyone";

fn int(n: i64) -> Value {
    match u64::try_from(n) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(n.unsigned_abs() - 1),
    }
}

fn read_int(v: &Value) -> R<i64> {
    match v {
        Value::Uint(u) => i64::try_from(*u).or_else(|_| refuse("history-bad", "an integer")),
        Value::Nint(n) => i64::try_from(*n)
            .map(|n| -1 - n)
            .or_else(|_| refuse("history-bad", "an integer")),
        _ => refuse("history-bad", "an integer"),
    }
}

fn enc(v: &Value) -> R<Vec<u8>> {
    encode(v).or_else(|e| refuse("encoding", e.to_string()))
}

fn actor(a: Actor) -> Value {
    match a {
        Actor::Soul(id) => Value::Array(vec![Value::Uint(1), id.to_value()]),
        Actor::Creator(id) => Value::Array(vec![Value::Uint(2), id.to_value()]),
        Actor::World => Value::Array(vec![Value::Uint(3)]),
    }
}

fn read_actor(v: &Value) -> R<Actor> {
    match v {
        Value::Array(a) => match a.as_slice() {
            [Value::Uint(1), id] => Ok(Actor::Soul(crate::effects::read_id(id)?)),
            [Value::Uint(2), id] => Ok(Actor::Creator(crate::effects::read_id(id)?)),
            [Value::Uint(3)] => Ok(Actor::World),
            _ => refuse("history-bad", "an actor is [1, soul], [2, creator] or [3]"),
        },
        _ => refuse("history-bad", "an actor is an array"),
    }
}

/// One row of the event index (rule 1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub at: i64,
    pub kind: Name,
    pub node: Id,
    pub actor: Actor,
}

/// Whether an actor is on the redaction list.
fn hidden(redactions: &Redactions, a: Actor) -> bool {
    match a {
        Actor::Soul(id) | Actor::Creator(id) => redactions.contains(id),
        Actor::World => false,
    }
}

/// The public rows an effect's named events give (rule 1): one per named event, when its audience is everyone and
/// neither its node nor its actor is redacted.
pub fn rows(e: &Effect, redactions: &Redactions) -> Vec<Row> {
    let env = e.envelope;
    if env.audience != Audience::Everyone
        || redactions.contains(env.node)
        || hidden(redactions, env.actor)
    {
        return Vec::new();
    }
    e.events
        .iter()
        .flatten()
        .map(|ev| Row {
            at: env.at,
            kind: ev.name.clone(),
            node: env.node,
            actor: env.actor,
        })
        .collect()
}

/// The plain kinds (`namespace:name`) whose contents are kept from the public: nothing is said of what goes into one.
/// They are the world's kinds of now, for an index made again too: the log does not say which were closed then.
pub type ClosedKinds = Arc<BTreeSet<String>>;

/// The event a form's effect carries its key in: on a thing's own change of holder it says no more than the change.
const EFFECT: &str = "souls:effect";
/// Who holds which grip of a crew's load, said in the part that lifts it and the one that lets it go
/// (`{1: activity, 2: load, ..., 6: [{1: body, ...}, ...]}`).
const GRIPS: &str = "souls:carry-grips";
/// The link that names a body's Soul, the body its first end.
const BODY_OF: &str = "souls:body-of";

/// What became of a thing that changed holder: into its actor's hand, into another's, into a crew's hands, to rest,
/// into a place of another thing, or into the world.
const TAKEN: &str = "souls:taken";
const GIVEN: &str = "souls:given";
const LIFTED: &str = "souls:lifted";
const SET_DOWN: &str = "souls:set-down";
const PUT: &str = "souls:put";
const MADE: &str = "souls:made";

/// What the public may not know of in a part, entry by entry, judged as the world stood at each entry
/// ([`Unseen::of`]). It is made before the part is applied: what a part removes is judged where it was.
pub struct Unseen(Vec<Kept>);

/// What one entry says that the public is not told.
#[derive(Default)]
struct Kept {
    /// Which of its events, by number.
    events: BTreeSet<usize>,
    /// Which of the nodes it makes, moves or touches.
    nodes: BTreeSet<Id>,
}

impl Unseen {
    /// The one rule of what the index keeps silent on (#8801, #8837), for a part about to be applied to `before`:
    /// nothing is said of a node that is private, or is in a private one or in one of a `closed` kind. An event names
    /// the node it is at and those its changes touch; it is kept when the first is withheld, or all of the others are
    /// (a thing put into a closed container, said at the container).
    pub fn of(effects: &[Effect], before: &State, closed: &BTreeSet<String>) -> Unseen {
        let mut places = Places {
            before,
            closed,
            moved: BTreeMap::new(),
            flights: BTreeMap::new(),
        };
        let kept = |e: &Effect| {
            places.follow(&e.body);
            // Only an entry that can give a row is asked about: a tick's motion and fields are not.
            let made = |c: &ChangeRec| matches!(c.change, Change::Create { .. });
            let moves = match &e.body {
                Body::Changes(changes) => changes.iter().any(made),
                Body::Transfer(t) => matches!(t, TransferRec::Leave { .. }),
                _ => false,
            };
            if e.envelope.audience != Audience::Everyone || (e.events.is_none() && !moves) {
                return Kept::default();
            }
            let touched = places.touched(&e.body);
            let nodes: BTreeSet<Id> = touched
                .iter()
                .flatten()
                .copied()
                .filter(|n| places.withheld(*n))
                .collect();
            let events = e.events.as_deref().unwrap_or_default();
            let at = !events.is_empty() && places.withheld(e.envelope.node);
            let silent = |ev: &Event| {
                let mut named = touched
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| {
                        !matches!(e.body, Body::Changes(_)) || ev.changes.contains(&(*i as u64))
                    })
                    .filter_map(|(_, n)| *n)
                    .peekable();
                at || (named.peek().is_some() && named.all(|n| nodes.contains(&n)))
            };
            let events = (0..events.len()).filter(|i| silent(&events[*i])).collect();
            Kept { events, nodes }
        };
        Unseen(effects.iter().map(kept).collect())
    }
}

/// Where a node is, as far as it says who may know of it.
#[derive(Clone, Copy)]
struct Place {
    parent: Option<Id>,
    public: bool,
    closes: bool,
}

/// Where each node is as a part goes on: as it was before the part, but for what the part has made or moved so far.
struct Places<'a> {
    before: &'a State,
    closed: &'a BTreeSet<String>,
    moved: BTreeMap<Id, Place>,
    /// Each transfer the part began: the node it moves, and where that was.
    flights: BTreeMap<Id, (Id, Option<Place>)>,
}

impl Places<'_> {
    fn place(&self, n: &NodeState) -> Place {
        Place {
            parent: n.parent,
            public: n.audience == Audience::Everyone,
            closes: self.closed.contains(plain(n.kind.as_str())),
        }
    }

    fn at(&self, node: Id) -> Option<Place> {
        let before = || self.before.nodes.get(&node).map(|n| self.place(n));
        self.moved.get(&node).copied().or_else(before)
    }

    /// Follows what an entry makes or moves. What it removes stays where it was, for that entry to be judged.
    fn follow(&mut self, body: &Body) {
        match body {
            Body::Changes(changes) => changes.iter().for_each(|c| self.make(&c.change)),
            Body::Transfer(TransferRec::Leave {
                transfer,
                node,
                pose,
                ..
            }) => {
                let was = self.at(*node);
                self.flights.insert(*transfer, (*node, was));
                // Out of this zone, where nothing here says who may know of it: judged where it was.
                if let Some(was) = was
                    && self.at(pose.frame.node).is_some()
                {
                    let parent = Some(pose.frame.node);
                    self.moved.insert(*node, Place { parent, ..was });
                }
            }
            Body::Transfer(TransferRec::Arrive { transfer, carried }) => {
                self.land(*transfer, true);
                carried.iter().for_each(|c| self.make(&c.change));
            }
            Body::Transfer(TransferRec::Return { transfer, .. }) => {
                match self.flights.get(transfer) {
                    Some((node, Some(was))) => {
                        self.moved.insert(*node, *was);
                    }
                    _ => self.land(*transfer, false),
                }
            }
            _ => {}
        }
    }

    fn make(&mut self, c: &Change) {
        if let Change::Create {
            node,
            kind,
            pose,
            audience,
            ..
        } = c
        {
            let place = Place {
                parent: Some(pose.frame.node),
                public: *audience == Audience::Everyone,
                closes: self.closed.contains(plain(kind.as_str())),
            };
            self.moved.insert(*node, place);
        }
    }

    /// A transfer an earlier part began ends here: what it carries is where it goes (`there`), or back where it was.
    fn land(&mut self, transfer: Id, there: bool) {
        let Some(f) = self.before.in_flight.get(&transfer) else {
            return;
        };
        for (id, n) in &f.nodes {
            let mut place = self.place(n);
            if there && *id == f.root {
                place.parent = Some(f.pose.frame.node);
            }
            self.moved.insert(*id, place);
        }
    }

    /// The nodes an entry makes, moves or touches: one for each of its changes (none for a link's), or a transfer's.
    fn touched(&self, body: &Body) -> Vec<Option<Id>> {
        let node = |c: &Change| match c {
            Change::Create { node, .. }
            | Change::Remove { node }
            | Change::Reparent { node, .. }
            | Change::Set { node, .. }
            | Change::Rows { node, .. } => Some(*node),
            Change::Motion(m) => Some(m.node),
            Change::Link { .. } | Change::Unlink { .. } => None,
        };
        match body {
            Body::Changes(changes) => changes.iter().map(|c| node(&c.change)).collect(),
            Body::Transfer(TransferRec::Leave { node, .. }) => vec![Some(*node)],
            Body::Transfer(TransferRec::Arrive { carried, .. }) if !carried.is_empty() => {
                carried.iter().map(|c| node(&c.change)).collect()
            }
            Body::Transfer(t) => {
                let here = self.flights.get(&t.transfer()).map(|f| f.0);
                let earlier = || self.before.in_flight.get(&t.transfer()).map(|f| f.root);
                vec![here.or_else(earlier)]
            }
            _ => Vec::new(),
        }
    }

    /// Whether the public may not know of `node` where it is: it, or a thing it is in, is not everyone's, or it is
    /// inside a closed container.
    fn withheld(&self, node: Id) -> bool {
        let mut at = Some(node);
        while let Some(id) = at {
            let Some(p) = self.at(id) else {
                return true;
            };
            if !p.public || (id != node && p.closes) {
                return true;
            }
            at = p.parent;
        }
        false
    }
}

/// The public rows of one part, in log order (rule 1), `after` the state once the whole part is applied. Each named
/// event's ([`rows`]), and for each thing that changes holder one under the thing itself, where no event of its own
/// says it (#8801): a set-down is written with no event, and a crew's events are at the crew. A form's key event on
/// that change gives its place to the row, so a take stays one row. A crew's carry has one for each carrier. What is
/// `unseen` has no row, whatever its sort; a row never says where a thing came from. A body is no thing, and what the
/// world itself makes (a start, a refill) has no row.
pub fn part_rows(
    effects: &[Effect],
    unseen: &Unseen,
    after: &State,
    redactions: &Redactions,
) -> Vec<Row> {
    let mut out = Vec::new();
    for (e, kept) in effects.iter().zip(&unseen.0) {
        let env = e.envelope;
        // One row an event, or none at all.
        let mut named: Vec<Row> = rows(e, redactions)
            .into_iter()
            .enumerate()
            .filter(|(i, _)| !kept.events.contains(i))
            .map(|(_, r)| r)
            .collect();
        let mut moved = Vec::new();
        if env.audience == Audience::Everyone {
            match &e.body {
                Body::Transfer(TransferRec::Leave { node, pose, .. })
                    if after.nodes.contains_key(node) && soul_of(after, *node).is_none() =>
                {
                    if env.node == *node {
                        named.retain(|r| r.kind.as_str() != EFFECT);
                    }
                    if named.is_empty() && !kept.nodes.contains(node) {
                        moved = change_of_holder(effects, after, env.actor, *node, pose.frame);
                    }
                }
                Body::Changes(changes) if env.actor != Actor::World => {
                    // A Soul's create that has an event of its own is an activity's, not a thing's.
                    let own = matches!(env.actor, Actor::Soul(_))
                        && named.iter().any(|r| r.kind.as_str() != EFFECT);
                    moved = changes
                        .iter()
                        .filter_map(|c| match &c.change {
                            Change::Create { node, .. } if !own => Some(*node),
                            _ => None,
                        })
                        .filter(|n| !kept.nodes.contains(n) && soul_of(after, *n).is_none())
                        .map(|n| (MADE, n, env.actor))
                        .collect();
                }
                _ => {}
            }
        }
        out.extend(named);
        out.extend(
            moved
                .into_iter()
                .filter(|(_, node, by)| !redactions.contains(*node) && !hidden(redactions, *by))
                .map(|(kind, node, actor)| Row {
                    at: env.at,
                    kind: Name::new(kind).expect("a constant name"),
                    node,
                    actor,
                }),
        );
    }
    out
}

/// What `node`'s move into `to` was, and by whom: each carrier whose grip the part says, else `actor`.
fn change_of_holder(
    effects: &[Effect],
    after: &State,
    actor: Actor,
    node: Id,
    to: Frame,
) -> Vec<(&'static str, Id, Actor)> {
    let (crew, carriers) = carriers(effects, after, node).unwrap_or((None, Vec::new()));
    let is_crew = || {
        crew == Some(to.node)
            || after
                .links
                .values()
                .any(|l| plain(l.ty.as_str()) == MEMBER && l.ends.contains(&to.node))
    };
    let kind = match soul_of(after, to.node) {
        _ if to.slot.is_none() => SET_DOWN,
        Some(soul) if actor == Actor::Soul(soul) => TAKEN,
        Some(_) => GIVEN,
        None if is_crew() => LIFTED,
        None => PUT,
    };
    let by = if carriers.is_empty() {
        vec![actor]
    } else {
        carriers
    };
    by.into_iter().map(|a| (kind, node, a)).collect()
}

/// The crew that says in this part, to everyone, who holds which grip of `load`, and its carriers' Souls.
fn carriers(effects: &[Effect], after: &State, load: Id) -> Option<(Option<Id>, Vec<Actor>)> {
    let fields = effects
        .iter()
        .filter(|e| e.envelope.audience == Audience::Everyone)
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == GRIPS)
        .map(|ev| &ev.fields)
        .find(|f| f.get(&2).and_then(|v| read_id(v).ok()) == Some(load))?;
    let mut souls = Vec::new();
    if let Some(Value::Array(holds)) = fields.get(&6) {
        for h in holds {
            let Value::Map(h) = h else { continue };
            let body = h.get(&1).and_then(|v| read_id(v).ok());
            if let Some(soul) = body.and_then(|b| soul_of(after, b))
                && !souls.contains(&Actor::Soul(soul))
            {
                souls.push(Actor::Soul(soul));
            }
        }
    }
    Some((fields.get(&1).and_then(|v| read_id(v).ok()), souls))
}

/// The Soul whose body `node` is.
fn soul_of(state: &State, node: Id) -> Option<Id> {
    state
        .links
        .values()
        .find(|l| l.ends[0] == node && plain(l.ty.as_str()) == BODY_OF)
        .map(|l| l.ends[1])
}

/// Kinds numbered in order of first use.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Kinds(Vec<Name>);

impl Kinds {
    fn number(&mut self, k: &Name) -> u64 {
        let i = self.0.iter().position(|x| x == k).unwrap_or_else(|| {
            self.0.push(k.clone());
            self.0.len() - 1
        });
        i as u64
    }

    fn value(&self) -> Value {
        Value::Array(self.0.iter().cloned().map(Value::Text).collect())
    }

    fn read(v: Option<&Value>) -> R<Kinds> {
        let Some(Value::Array(a)) = v else {
            return refuse("history-bad", "a list of kinds");
        };
        a.iter()
            .map(|k| match k {
                Value::Text(n) => Ok(n.clone()),
                _ => refuse("history-bad", "a kind is a name"),
            })
            .collect::<R<_>>()
            .map(Kinds)
    }

    fn get(&self, v: &Value) -> R<Name> {
        match v {
            Value::Uint(i) => self
                .0
                .get(*i as usize)
                .cloned()
                .map_or_else(|| refuse("history-bad", "a kind number past the list"), Ok),
            _ => refuse("history-bad", "a kind number"),
        }
    }
}

fn map_of(bytes: &[u8], what: &str) -> R<BTreeMap<u64, Value>> {
    match decode(bytes).map(|d| d.value) {
        Ok(Value::Map(m)) if m.get(&1) == Some(&Value::Uint(FORMAT)) => Ok(m),
        Ok(_) => refuse("history-bad", format!("{what} of format {FORMAT}")),
        Err(e) => refuse("encoding", e.to_string()),
    }
}

/// An hour with at least this many public events has an object of its own (rule 1); fewer go in its day's object.
pub const SPLIT: usize = 1_000;

/// An object of the public event index (rule 1): an hour's (`hour` set), or a day's, which holds the rows of the
/// day's hours that have no object of their own and names those that do (`split`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EventIndex {
    pub day: i64,
    pub hour: Option<i64>,
    pub split: Vec<i64>,
    pub rows: Vec<Row>,
}

impl EventIndex {
    /// The day and hour `at` falls in.
    pub fn of(at: i64) -> (i64, i64) {
        let day = day_of(at);
        (day, (at - day * DAY) / HOUR)
    }

    pub fn to_bytes(&self) -> R<Vec<u8>> {
        let mut kinds = Kinds::default();
        let rows = self
            .rows
            .iter()
            .map(|r| {
                Value::Array(vec![
                    int(r.at),
                    Value::Uint(kinds.number(&r.kind)),
                    r.node.to_value(),
                    actor(r.actor),
                ])
            })
            .collect();
        let mut m = BTreeMap::from([
            (1, Value::Uint(FORMAT)),
            (2, int(self.day)),
            (4, kinds.value()),
            (5, Value::Array(rows)),
        ]);
        m.extend(self.hour.map(|h| (3, int(h))));
        if !self.split.is_empty() {
            m.insert(
                6,
                Value::Array(self.split.iter().map(|h| int(*h)).collect()),
            );
        }
        enc(&Value::Map(m))
    }

    /// Reads an object of the index; a row of anything but time, kind, node and actor is refused.
    pub fn read(bytes: &[u8]) -> R<EventIndex> {
        let m = map_of(bytes, "an event index")?;
        let kinds = Kinds::read(m.get(&4))?;
        let (Some(day), Some(Value::Array(rows))) = (m.get(&2), m.get(&5)) else {
            return refuse("history-bad", "an event index is {2: day, 5: rows}");
        };
        let rows = rows
            .iter()
            .map(|r| match r {
                Value::Array(p) if p.len() == 4 => Ok(Row {
                    at: read_int(&p[0])?,
                    kind: kinds.get(&p[1])?,
                    node: crate::effects::read_id(&p[2])?,
                    actor: read_actor(&p[3])?,
                }),
                _ => refuse("history-bad", "a row is [at, kind, node, actor]"),
            })
            .collect::<R<_>>()?;
        let split = match m.get(&6) {
            Some(Value::Array(h)) => h.iter().map(read_int).collect::<R<_>>()?,
            None => Vec::new(),
            _ => return refuse("history-bad", "a day's split hours"),
        };
        Ok(EventIndex {
            day: read_int(day)?,
            hour: m.get(&3).map(read_int).transpose()?,
            split,
            rows,
        })
    }
}

/// What a coarse level covers (rule 2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Span {
    /// A world day, counted per ten minutes (slots 0 to 143).
    Day(i64),
    /// A year of [`YEAR_DAYS`] world days, counted per day (slots 0 to 364).
    Year(i64),
}

impl Span {
    /// The slot `at` falls in, in the span of its kind that holds it.
    pub fn slot(self, at: i64) -> i64 {
        match self {
            Span::Day(_) => (at - day_of(at) * DAY) / TEN_MINUTES,
            Span::Year(_) => day_of(at).rem_euclid(YEAR_DAYS),
        }
    }

    pub fn day(at: i64) -> Span {
        Span::Day(day_of(at))
    }

    pub fn year(at: i64) -> Span {
        Span::Year(day_of(at).div_euclid(YEAR_DAYS))
    }
}

/// A coarse level (rule 2): counts of public events by slot and kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counts {
    pub span: Span,
    pub counts: BTreeMap<(i64, Name), u64>,
}

impl Counts {
    pub fn new(span: Span) -> Counts {
        Counts {
            span,
            counts: BTreeMap::new(),
        }
    }

    pub fn add(&mut self, r: &Row) {
        *self
            .counts
            .entry((self.span.slot(r.at), r.kind.clone()))
            .or_default() += 1;
    }

    pub fn to_bytes(&self) -> R<Vec<u8>> {
        let mut kinds = Kinds::default();
        let mut rows: Vec<(i64, u64, u64)> = self
            .counts
            .iter()
            .map(|((s, k), n)| (*s, kinds.number(k), *n))
            .collect();
        rows.sort();
        let (span, n) = match self.span {
            Span::Day(d) => (1, d),
            Span::Year(y) => (2, y),
        };
        enc(&Value::Map(BTreeMap::from([
            (1, Value::Uint(FORMAT)),
            (2, Value::Uint(span)),
            (3, int(n)),
            (4, kinds.value()),
            (
                5,
                Value::Array(
                    rows.into_iter()
                        .map(|(s, k, n)| Value::Array(vec![int(s), Value::Uint(k), Value::Uint(n)]))
                        .collect(),
                ),
            ),
        ])))
    }

    pub fn read(bytes: &[u8]) -> R<Counts> {
        let m = map_of(bytes, "a coarse level")?;
        let kinds = Kinds::read(m.get(&4))?;
        let span = match (m.get(&2), m.get(&3)) {
            (Some(Value::Uint(1)), Some(n)) => Span::Day(read_int(n)?),
            (Some(Value::Uint(2)), Some(n)) => Span::Year(read_int(n)?),
            _ => return refuse("history-bad", "a span is 1 a day or 2 a year"),
        };
        let Some(Value::Array(rows)) = m.get(&5) else {
            return refuse("history-bad", "a coarse level's rows");
        };
        let mut c = Counts::new(span);
        for r in rows {
            let Value::Array(p) = r else {
                return refuse("history-bad", "a row is [slot, kind, count]");
            };
            let [s, k, Value::Uint(n)] = p.as_slice() else {
                return refuse("history-bad", "a row is [slot, kind, count]");
            };
            c.counts.insert((read_int(s)?, kinds.get(k)?), *n);
        }
        Ok(c)
    }
}

/// The store keys of the public views here, under a world's prefix.
pub fn events_key(day: i64, hour: Option<i64>) -> String {
    match hour {
        Some(h) => format!("history/{PUBLIC}/events/{day:08}/{h:02}"),
        None => format!("history/{PUBLIC}/events/{day:08}"),
    }
}

pub fn counts_key(span: Span) -> String {
    match span {
        Span::Day(d) => format!("history/{PUBLIC}/counts/day/{d:08}"),
        Span::Year(y) => format!("history/{PUBLIC}/counts/year/{y:04}"),
    }
}

/// Builds the event index and the coarse levels from effects in log order (rules 1 and 2), giving each object's key and
/// bytes as it closes: an hour of [`SPLIT`] events or more when a later hour's event arrives; the day's object, its
/// counts and the year's when a later day's does. [`Indexer::finish`] gives what is open. A quiet world so writes
/// three objects a day.
#[derive(Clone, Default)]
pub struct Indexer {
    redactions: Redactions,
    closed: ClosedKinds,
    hour: Option<EventIndex>,
    day: Option<EventIndex>,
    counts: Option<Counts>,
    year: Option<Counts>,
}

impl Indexer {
    pub fn new(redactions: Redactions, closed: ClosedKinds) -> Indexer {
        Indexer {
            redactions,
            closed,
            ..Indexer::default()
        }
    }

    /// What of a part about to be applied to `before` the index does not tell.
    pub fn unseen(&self, effects: &[Effect], before: &State) -> Unseen {
        Unseen::of(effects, before, &self.closed)
    }

    /// Takes one whole part's effects, `unseen` as [`Indexer::unseen`] gave it before they were applied and `after`
    /// the state once they are; gives the objects it closed.
    pub fn feed(
        &mut self,
        effects: &[Effect],
        unseen: &Unseen,
        after: &State,
    ) -> R<Vec<(String, Vec<u8>)>> {
        let mut out = Vec::new();
        for r in part_rows(effects, unseen, after, &self.redactions) {
            let (day, hour) = EventIndex::of(r.at);
            if self
                .hour
                .as_ref()
                .is_some_and(|h| (h.day, h.hour) != (day, Some(hour)))
            {
                out.extend(self.close_hour()?);
            }
            if self
                .counts
                .as_ref()
                .is_some_and(|c| c.span != Span::day(r.at))
            {
                out.extend(self.close_day()?);
            }
            if self
                .year
                .as_ref()
                .is_some_and(|c| c.span != Span::year(r.at))
            {
                self.year = None;
            }
            self.hour
                .get_or_insert_with(|| EventIndex {
                    day,
                    hour: Some(hour),
                    ..EventIndex::default()
                })
                .rows
                .push(r.clone());
            self.counts
                .get_or_insert_with(|| Counts::new(Span::day(r.at)))
                .add(&r);
            self.year
                .get_or_insert_with(|| Counts::new(Span::year(r.at)))
                .add(&r);
        }
        Ok(out)
    }

    /// Closes the open hour: an object of its own when it holds [`SPLIT`] events or more, else its rows join its
    /// day's object.
    fn close_hour(&mut self) -> R<Option<(String, Vec<u8>)>> {
        let Some(h) = self.hour.take() else {
            return Ok(None);
        };
        let d = self.day.get_or_insert_with(|| EventIndex {
            day: h.day,
            ..EventIndex::default()
        });
        if h.rows.len() < SPLIT {
            d.rows.extend(h.rows);
            return Ok(None);
        }
        d.split.extend(h.hour);
        Ok(Some((events_key(h.day, h.hour), h.to_bytes()?)))
    }

    /// Closes the open day: its hour, its object, its counts, and the year's counts as they stand.
    fn close_day(&mut self) -> R<Vec<(String, Vec<u8>)>> {
        let mut out: Vec<_> = self.close_hour()?.into_iter().collect();
        if let Some(d) = self.day.take() {
            out.push((events_key(d.day, None), d.to_bytes()?));
        }
        if let Some(c) = self.counts.take() {
            out.push((counts_key(c.span), c.to_bytes()?));
        }
        if let Some(y) = &self.year {
            out.push((counts_key(y.span), y.to_bytes()?));
        }
        Ok(out)
    }

    /// Everything open, as it stands (at shutdown).
    pub fn finish(&mut self) -> R<Vec<(String, Vec<u8>)>> {
        self.close_day()
    }
}
