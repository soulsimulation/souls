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
//!    `souls:lifted`, `souls:set-down`, `souls:put` or `souls:made`, a crew's carry one for each carrier.
//!    `{1: format, 2: day, 3: hour (an hour's object), 4: [kind, ...], 5: [[at µs, kind number, node, actor], ...], 6: [split hour, ...] (a day's, when any)}`, the
//!    kinds listed once, in order of first use.
//! 2. **Coarse levels** count those events by kind: per ten minutes for a day, and per day for a year (365 world
//!    days). `{1: format, 2: span (1 a day, 2 a year), 3: day or year, 4: [kind, ...], 5: [[slot, kind number,
//!    count], ...]}`, rows in order of slot, then kind number. A day's timeline is drawn from its counts alone.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::activity::MEMBER;
use crate::effects::{Actor, Body, Change, Effect, Refusal, State, TransferRec, read_id};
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

/// The public rows of one part, in log order (rule 1), `after` the state once the whole part is applied. Each named
/// event's ([`rows`]), and for each thing that changes holder one under the thing itself, where no event of its own
/// says it (#8801): a set-down is written with no event, and a crew's events are at the crew. A form's key event on
/// that change gives its place to the row, so a take stays one row. A crew's carry has one for each carrier. Nothing
/// is said of a thing that is private, or is in a private thing or one of a `closed` kind once moved; a row never
/// says where a thing came from. A body is no thing, and what the world itself makes (a start, a refill) has no row.
pub fn part_rows(
    effects: &[Effect],
    after: &State,
    redactions: &Redactions,
    closed: &BTreeSet<String>,
) -> Vec<Row> {
    let mut out = Vec::new();
    for e in effects {
        let env = e.envelope;
        let mut named = rows(e, redactions);
        let mut moved = Vec::new();
        if env.audience == Audience::Everyone {
            match &e.body {
                Body::Transfer(TransferRec::Leave { node, pose, .. })
                    if after.nodes.contains_key(node) && soul_of(after, *node).is_none() =>
                {
                    if env.node == *node {
                        named.retain(|r| r.kind.as_str() != EFFECT);
                    }
                    if named.is_empty() && !withheld(after, *node, closed) {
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
                        .filter(|n| soul_of(after, *n).is_none() && !withheld(after, *n, closed))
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

/// Whether the public may not know of `node` where it is: it, or a thing it is in, is not everyone's, or it is inside
/// a closed container.
fn withheld(state: &State, node: Id, closed: &BTreeSet<String>) -> bool {
    let mut at = Some(node);
    while let Some(id) = at {
        let Some(n) = state.nodes.get(&id) else {
            return true;
        };
        if n.audience != Audience::Everyone
            || (id != node && closed.contains(plain(n.kind.as_str())))
        {
            return true;
        }
        at = n.parent;
    }
    false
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

    /// Takes one whole part's effects, `after` the state once they are applied; gives the objects it closed.
    pub fn feed(&mut self, effects: &[Effect], after: &State) -> R<Vec<(String, Vec<u8>)>> {
        let mut out = Vec::new();
        for r in part_rows(effects, after, &self.redactions, &self.closed) {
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
