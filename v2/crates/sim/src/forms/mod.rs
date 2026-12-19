//! Forms on the world's side (Engine v2 F1, #2766): an accepted form, bound into steps, is handed to the form runner
//! (`skills::form_runner`) on its body, and the runner is woken by events alone. No code here names a kind, a form or
//! a move.
//!
//! - **Woken, never stepped.** A run is woken through the host ([`crate::host::lend`]) when it starts, when its walk
//!   ends, when its move ends and when one of its own timers fires; between those it costs nothing. Timers are keyed
//!   by run: a timer's id finds its run, and a finished run's ids are gone, so an old timer wakes nothing.
//! - **What the runner asks for**, the world does through its one path for each: a walk is a skill run under a
//!   driver the controller gives (stepped by [`crate::host::step`] with every other skill, its inputs handed on to
//!   the controller); a move is started by B2's [`Moves::start`] toward the form's point, with its refusals by name;
//!   its timers go to K9's due list. A walk or move refused at its start is handed back to the runner, which ends the
//!   run with the refusal's name.
//! - **Ending.** The runner ends every run with a name ([`Ended`]); what the run started and has not ended (a walk, a
//!   move, a timer) the world ends with it, so no driver or timer outlives its run.
//!
//! - **The effect, once** (F2, #2767). A run carries its intent ([`Intent`]). When the runner says the effect's
//!   instant has come, each of the form's effects is written as one log entry ([`Forms::out`]): one generic set,
//!   caused by the intent, with a `souls:effect` event that holds its key (the effect's number, the intent's expiry and
//!   the digest of what it asked). The key is (intent id, effect number). An effect counts as applied only once the log
//!   holds it: the log's writer hands each entry back to [`Forms::logged`], and recovery after a restart is
//!   [`Forms::recover`] over the same entries, never a form run again. A key already written or waiting to be is
//!   never written again, so a resent intent, a doubled timer or a restart cannot apply an effect twice; a resend gets
//!   the first receipt ([`Asked::Applied`]), or the run in progress ([`Asked::Running`]). The same intent id with
//!   other contents is refused (`intent-key-reused`), and an intent past its expiry is refused (`intent-expired`):
//!   keys are kept until then ([`Forms::forget`]). The key is the intent, never the target the run chose.
//!
//! - **Reserved, and ended in one entry** (F3, #2768). Accepting a form writes one entry at commit, in arrival order:
//!   a `souls:form-started` event and, when the form is done at a thing, the reservation, a `souls:reserves` link from
//!   the body to the thing. A form done on the body itself or on ground marked [`Forms::shared`], or one that only
//!   walks to its thing and waits there ([`only_there`]: a warm by a fire, a bridge's cross), reserves nothing. A
//!   second Soul asking for a reserved thing is refused `thing-reserved`, naming the holder and one next act. A form
//!   that only takes seats (#4575, [`slots_taken`]: a bench's `sit`, a boat's `board`) holds those seats and not its
//!   whole thing, so two Souls sit on one bench at once; the second racing for the same seat is refused
//!   `place-taken`, and a form that holds the whole thing (a carry) and a seat's run refuse each other
//!   `thing-reserved`. A seat's form that also sets a field of its thing (a ride's `under_way`) still holds only its
//!   seats, so four Souls board one balloon at once. The log's reservation link is the same either way. However
//!   a run ends, one entry removes the reservation and names the ending (a `souls:form-ended` event with its name),
//!   and the world ends the run's walk, move and timers with it: no path frees one alone. Ending never undoes an
//!   effect.
//! - **Stopped three ways.** The Soul leaves ([`Forms::leave`]: taken at once, done at the next stable moment, the
//!   runner's rule); the thing or the body is removed ([`Forms::gone`]: the removal took the link with it, so the
//!   ending has no unlink); the process dies ([`Forms::recover`]: every run the log shows started and not ended is
//!   ended `restart` and its thing freed; nothing is resumed).
//! - **Every hold has a holder** ([`holders`]): the check the fault simulation (O5) runs, here after every stop.
//!
//! - **Who may** (F6, #2771). [`Forms::commit`] is a Soul's act's way in: it binds the form, checks who may at
//!   commit ([`may`]) whatever the client said, and starts the run. The test is R2's ([`replica::who_may`]), one code
//!   for the client and the world, read from the form's `who`: anyone, the holder, the world alone, or the ends of a
//!   link of a type the thing's kind declares (its owner, a member, the Soul whose turn it is). On the tree, a kind's
//!   link `t` is the type `<the kind's namespace>:t`, except its `owner`: that is `souls:owns`, the one owner relation
//!   the `owner` audience rule reads too (`replica::audience::link_type`, #3265). A body is its Soul by
//!   `souls:body-of`. A refusal, `not-permitted`, names who may: the rule, and the ends' names only when the asker is
//!   in the links' audience.
//!   Ownership changing mid-form changes nothing: it is checked once, at commit.
//!
//! - **Amounts, take and put, make and remove** (F4, #2769, [`amounts`]). At the effect's instant each effect is
//!   worked out against the tree and the entries already written this tick: an amount moved between two things as the
//!   source's and the target's sets, a take or a put as B4's transfer, a thing made into a hand or a slot, a thing the
//!   node contains or the body holds removed. One effect's entries are one part, the first carrying its key; what
//!   [`Forms::out`] holds at the tick's end is appended as one part. A refused effect writes nothing (none of the run's
//!   effects) and ends the run with the refusal's name. The amount fields come from the kinds ([`Forms::kinds`]) and
//!   the transfer's zone from its header ([`Forms::zone`]).
//!
//! - **A long form commits in stages** (F11, #2774). A form with `stages` (each its own `steps` and `effects`) names
//!   an `int` field of its kind as its stage field (`stage`), the number of stages done. When a stage's steps end, one
//!   entry writes that stage's effects and the stage field together, under one key (intent, stage number; F2), so
//!   every committed state is a legal place to stop: a stage ends only when its steps have (a move at its end, never
//!   half done). The last stage sets the field back to 0. A run is never resumed (F3): stopped any way, it keeps the
//!   stages it committed and holds nothing, and the next run, by anyone, starts at the stage the thing's own field
//!   names ([`Forms::start_stages`]).
//!
//! - **Links** (F15, #3385, `links`). A `link` effect writes a K5 link of the kind's type from the actor (its Soul or
//!   its body, as the kind's link is from) to the thing, owned by the thing and seen by everyone; an `unlink` takes
//!   down the thing's own links of that type, the actor's or every one (with none, it changes nothing). Written with the
//!   form's other effects at their instant, all or none: a run that fails before it, or whose other effect is
//!   refused, links nothing.
//!
//! - **Places and links** (C17, #3453). A `sit` (or `lie`) step takes the world's seat by B3's [`Slots`] and B2's sit
//!   or lie move, the gateway's own path: [`World::places`] lends the places table and the floors, a seat's timers fire
//!   through [`Slots::fire`] so its contact hands the body into the slot, and the move's end wakes the run. A walk's
//!   crossings are kept for the caller to carry ([`Forms::crossings`], `crate::host::carry`), so a form walks
//!   indoors across doors and stairs.
//! - **Standing slots** (C33, #3598). A form's hand-off into a standing slot (a phone box's inside, a pool table's
//!   side, a balloon's basket) takes the slot through the same [`Slots`] table, on the body's feet: B2's rise move,
//!   held in the standing stance. A full slot is refused `place-taken`, a slot the world has not placed
//!   `place-unknown`, and the body stays where it stood.
//!
//! - **A run's deadline** (C20, #3469). A run's longest time is its steps' own ([`span`]): each walk's, move's or
//!   sit's deadline as the runner sets it, each pause's length, and room for the tick that wakes each. A run is due
//!   by its start plus that ([`Forms::due`]), so the act it carries out is given the time its walk and its own
//!   duration take, from when it starts.
//!
//! - **Rise and settle** (C25, #3496). A `rise` stands a seated body up by B3's [`Slots::rise`] and the library's rise
//!   move (its end wakes the run), a settled one at once, and is done at once for a body standing. A `settle` claims
//!   the body's legs in a sitting or lying stance where it stands, with no slot; the claim outlives the run, and a
//!   rise or any later claim on the legs (a walk) ends it.
//!
//! Not here: accepting the intent (I4),
//! queueing for a reserved thing (B7), things for several users, a thing made or set down where there is no slot (E4).

pub mod amounts;
mod links;
pub mod stock;

pub use links::{LeftLinks, Passed, leave_links};
pub use stock::{Stocked, Stocks};

use std::collections::{BTreeMap, BTreeSet};

use replica::audience;
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Event, Header, Refusal, Rest, read_id,
};
use replica::encode::{Name, Value};
use replica::host::{Progress, Skill};
use replica::ids::{Id, Minter};
use replica::moves::Move;
use replica::pose::Vec3;
use replica::time::Micros;
use replica::tree::Tree;
use replica::who_may::{self, Answer, Who};
use replica::world_model::{Audience, End, plain, show};
use skills::form_runner::{self, Limits, Next, Runner, Step, Woke};

use crate::controller::{Controller, Driver, Part};
use crate::host::{Geometry, Run, Staged, WalkMarks, hand_on, lend, step};
use crate::moves::{Fired, Instance, Moves, Reach};
use crate::slots::{PlaceAt, Request, Slots, hands};
use crate::timers::{DueList, Timer};

/// A form's `create` with its kind as the zone's header pins it (`<kind>@<hash>`), the name every other entry gives
/// its kind: an entry naming a kind's plain name is refused (`name-not-pinned`). `None` for any other effect, a kind
/// already pinned, or one the header does not pin (its create is then refused by name, as before).
fn pin_made(header: Option<&Header>, e: &form_runner::Effect) -> Option<form_runner::Effect> {
    let form_runner::Effect::Make { kind, into, set } = e else {
        return None;
    };
    if kind.as_str().contains('@') {
        return None;
    }
    let pinned = header?
        .kinds
        .iter()
        .find(|n| plain(n.as_str()) == kind.as_str())?;
    Some(form_runner::Effect::Make {
        kind: pinned.clone(),
        into: *into,
        set: set.clone(),
    })
}

/// What a form's run reaches in the world: the tree as of the tick's start, the geometry's answers, the controller,
/// the due list, the moves in progress and the moves' library (data), and the seed of the tick's draws.
pub struct World<'a, G, R> {
    pub tree: &'a Tree,
    pub geometry: &'a G,
    pub reach: &'a R,
    pub controller: &'a mut Controller,
    pub due: &'a mut DueList,
    pub mint: &'a mut Minter,
    pub moves: &'a mut Moves,
    pub library: &'a [Move],
    pub seed: u64,
    /// The world's places and floors, for a `sit` step (C17); `None` where the world has none.
    pub places: Option<Places<'a>>,
}

/// The places a form's sit takes (B3's table, the gateway's own) and the floors a body is set back on.
pub struct Places<'a> {
    pub slots: &'a mut Slots,
    pub floors: &'a dyn crate::mover::Floors,
}

/// A seat's reach for one body, as the gateway's sit measures it (`worldd`'s bodies): a seat is taken from its stand
/// point and left there (B3), so its contacts are at the stand point ([`PlaceAt::stand`]), measured across x and z
/// from where the body stands (its seat's stand point while it is in one), when it stands on the seat's own floor;
/// from any other floor (the one below or above), and any other target, as `inner` measures it, height and all.
struct SeatReach<'b, R> {
    inner: &'b R,
    body: Id,
    from: Vec3,
    /// The floor the body stands on (its seat's while it is in one).
    on: Option<Id>,
    place: Option<(Id, Vec3, Id)>,
    /// How much further than a standard body this body reaches, µm (#6521): the stand point is reached from its edge.
    more: i64,
}

impl<R: Reach> Reach for SeatReach<'_, R> {
    fn distance(
        &self,
        body: Id,
        effector: &replica::moves::Effector,
        limb: Option<&Name>,
        target: Id,
        point: &Name,
    ) -> Option<i64> {
        let Some((_, to, _)) = self
            .place
            .filter(|p| p.0 == target && body == self.body && self.on == Some(p.2))
        else {
            return self.inner.distance(body, effector, limb, target, point);
        };
        if !matches!(point.as_str(), "souls:slot" | "souls:stand") {
            return self.inner.distance(body, effector, limb, target, point);
        }
        let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
        i64::try_from((d(self.from.x, to.x) + d(self.from.z, to.z)).isqrt())
            .ok()
            .map(|d| d.saturating_sub(self.more).max(0))
    }

    fn tip(&self, body: Id, limb: &Name) -> Option<Name> {
        self.inner.tip(body, limb)
    }

    fn seen(&self, body: Id, thing: Id) -> bool {
        self.inner.seen(body, thing)
    }

    fn side(&self, body: Id, target: Id, point: &Name) -> Option<crate::moves::Side> {
        self.inner.side(body, target, point)
    }

    fn round(&self, body: Id, target: Id, point: &Name) -> Option<([i64; 2], i64)> {
        self.inner.round(body, target, point)
    }
    fn stand_within(&self, body: Id, target: Id, point: &Name, reach: i64) -> Option<[i64; 2]> {
        self.inner.stand_within(body, target, point, reach)
    }

    fn no_stand(
        &self,
        body: Id,
        target: Id,
        point: &Name,
        reach: i64,
    ) -> Option<crate::moves::NoStand> {
        self.inner.no_stand(body, target, point, reach)
    }
}

/// [`SeatReach`] for `body` and the seat `place` of `slots`, over `inner`.
fn seat_reach<'b, R: Reach>(
    inner: &'b R,
    c: &Controller,
    slots: &Slots,
    body: Id,
    place: Option<&PlaceAt>,
) -> SeatReach<'b, R> {
    // A body standing in its own place of a seat of several places is measured at that place (#5883), not the seat's
    // middle: its hand-off's contact and its rise.
    let mine = slots
        .spot_of(body)
        .zip(slots.held_stand(body))
        .map(|((thing, slot, _), to)| (thing, slot, to));
    let at = |p: &PlaceAt| match mine {
        Some((thing, slot, to)) if thing == p.thing && slot == p.place.slot => Some(to),
        _ => p.stand().ok(),
    };
    let (from, on) = c.body(body).map_or((Vec3::ZERO, None), |b| {
        match (b.pose.support, slots.held_place(body)) {
            (replica::pose::Support::Slot, Some(p)) => {
                (at(p).unwrap_or(b.pose.position), Some(p.floor))
            }
            // A body the world glides onto its seat is measured from where it stood (P4d).
            _ => (
                slots.sit_from(body).unwrap_or(b.pose.position),
                Some(crate::walk::node_of(b)),
            ),
        }
    });
    SeatReach {
        inner,
        body,
        from,
        on,
        place: place.and_then(|p| Some((p.thing, at(p)?, p.floor))),
        more: c
            .build(body)
            .map_or(0, |b| b.size.reach_more_mm().saturating_mul(1000)),
    }
}

/// A run's number, unique in [`Forms`].
pub type RunId = u64;

/// The intent a run carries out, as I4 accepted it: its id (the same for every resend), its expiry in world time, its
/// actor, and the digest of what it asked (its bytes' hash), which a resend must match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Intent {
    pub id: Id,
    pub expiry: Micros,
    pub actor: Actor,
    pub digest: [u8; 32],
}

/// The first receipt for an intent's effects: the log sequences that carried them, by effect number.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub intent: Id,
    pub entries: Vec<u64>,
}

/// How [`Forms::start`] answered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Asked {
    /// A new run.
    Started(RunId),
    /// The intent's run is in progress: a resend joins it.
    Running(RunId),
    /// Every effect of the intent is in the log: the first receipt, again.
    Applied(Receipt),
}

/// The name of the event that carries an effect's key.
const KEY: &str = "souls:effect";
/// A run's start and its end: fields 1 the run, 2 the body, and on the end 3 the ending's name.
const STARTED: &str = "souls:form-started";
const ENDED: &str = "souls:form-ended";
/// The event of the entry that records a run's move as it starts (B2's record, field 3): observed by viewers only.
const MOVED: &str = "souls:form-move";
/// The reservation's link type: from the body to the thing.
pub(crate) const RESERVES: &str = "souls:reserves";

/// An intent's keys in the log.
struct Kept {
    digest: [u8; 32],
    expiry: Micros,
    /// Effect number to the log sequence that holds it.
    entries: BTreeMap<u64, u64>,
}

fn int(n: i64) -> Value {
    match u64::try_from(n) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(n.unsigned_abs() - 1),
    }
}

fn read_int(v: Option<&Value>) -> Option<i64> {
    match v? {
        Value::Uint(u) => i64::try_from(*u).ok(),
        Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    }
}

/// An effect entry's key, digest and expiry, when it is a form's effect: `((intent, number), digest, expiry)`.
fn key_of(e: &Effect) -> Option<((Id, u64), [u8; 32], Micros)> {
    let Cause::Intent(id) = e.envelope.cause else {
        return None;
    };
    let ev = e.events.as_ref()?.iter().find(|v| v.name.as_str() == KEY)?;
    let Some(Value::Uint(n)) = ev.fields.get(&1) else {
        return None;
    };
    let expiry = read_int(ev.fields.get(&2))?;
    let Some(Value::Bytes(d)) = ev.fields.get(&3) else {
        return None;
    };
    Some(((id, *n), d.as_slice().try_into().ok()?, expiry))
}

/// A run that ended, with its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ended {
    pub run: RunId,
    pub body: Id,
    pub at: Micros,
    pub how: Name,
    /// The words of the refusal it ended by, when the world refused its step's move (`look: 31200 mm to 05:12, reach
    /// 20000 mm`), or, for a run done whose move was made from afar, that move's words (`look: from afar, ...`,
    /// #5063), for its act's answer.
    pub why: Option<String>,
}

struct FormRun {
    body: Id,
    node: Id,
    intent: Intent,
    effects: Vec<form_runner::Effect>,
    runner: Runner,
    /// The walk's driver while the runner's walk runs.
    walk: Option<Driver>,
    /// The move in progress the runner asked for.
    mv: Option<Instance>,
    /// The words of its last move made from afar (#5063, [`crate::moves::Moves::afar`]), for its end.
    afar: Option<String>,
    /// The thing it reserves and the link's id, while the link stands.
    held: Option<(Id, Id)>,
    /// The seats it reserves in place of its whole thing ([`slots_taken`], #4575): each one's thing and slot. Empty
    /// for a run that reserves its whole thing, or nothing.
    slots_held: Vec<(Id, u64)>,
    /// When the run is due to have ended, world time: its start plus its steps' [`span`] (C20).
    due: Micros,
    /// A long form's stages, and the one in progress (F11).
    long: Option<Long>,
    /// Its form needs a thing in the actor's hand (#5608): its moves use what that hand holds and are given no other.
    uses_held: bool,
    /// The round of its move in progress and the move's reach (#7374), from the move's start until its contact starts
    /// the round's legs.
    round: Option<(replica::moves::Round, i64)>,
    /// Its move's round is going: `walk` is the move's own driver, which the move's end releases.
    rounding: bool,
    /// The thing its round holds (the move's target: its step's `on`, or the run's thing), never what blocks it.
    round_held: Option<Id>,
    /// The kinds of its thing and of the things its effects name, as it started ([`amounts::kinds_named`], #8632).
    kinds: BTreeMap<Id, Name>,
}

/// Whether a put of loose `thing` is within `body`'s reach where it stands now (#7235), or the words of why not: the
/// measure, as far as its Soul may be told it ([`Geometry::reach_told`], #8799). `None` where it is not measured.
fn in_hand<G: Geometry>(geometry: &G, body: Id, thing: Id) -> Option<Result<(), String>> {
    let (gap, reach) = geometry.reach_gap(body, thing)?;
    Some(if gap <= reach {
        Ok(())
    } else {
        Err(geometry.reach_told(body, thing).map_or_else(
            || {
                format!(
                    "{} is not within reach of where the body stands",
                    replica::world_model::show(thing)
                )
            },
            |gap| form_runner::out_of_hand(thing, gap, true),
        ))
    })
}

/// #8300: the fields a run's effects set, by number, and the values they set them to.
pub fn sets_of(effects: &[form_runner::Effect]) -> Vec<(u64, replica::encode::Value)> {
    effects
        .iter()
        .filter_map(|e| match e {
            form_runner::Effect::Set { field, to } => Some((*field, to.clone())),
            _ => None,
        })
        .collect()
}

/// #8354: the sets run `fr` makes as its current stretch lands: its effects', and for a long form its current stage's.
fn landing_sets(fr: &FormRun) -> Vec<(u64, replica::encode::Value)> {
    let mut sets = sets_of(&fr.effects);
    if let Some(long) = &fr.long
        && let Some(stage) = long.stages.list.get(long.at)
    {
        sets.extend(sets_of(&stage.effects));
    }
    sets
}

/// #8300: the refusal of a move that would turn a part of `node` through a body (`in-the-swing`), the actor's own or
/// another's: what stands in the way and a step that works. None when no body stands where the part would sweep.
fn swing_refusal<G, R: Reach>(
    w: &World<'_, G, R>,
    body: Id,
    node: Id,
    sets: &[(u64, replica::encode::Value)],
) -> Option<Refusal> {
    if sets.is_empty() {
        return None;
    }
    let held = w.reach.in_swing(body, node, sets);
    let mm = |um: i64| (um + 500 * um.signum()) / 1000;
    let detail = if let Some((_, clear)) = held.iter().find(|(b, _)| *b == body) {
        format!(
            "{} would swing through {} where it stands; next: stand at ({}, {}) mm, clear of its swing",
            show(node),
            show(body),
            mm(clear[0]),
            mm(clear[1])
        )
    } else {
        let others: Vec<String> = held.iter().map(|(b, _)| show(*b)).collect();
        if others.is_empty() {
            return None;
        }
        format!(
            "{} would swing through {}, in its swing; next: wait until it stands clear, then ask again",
            show(node),
            others.join(", ")
        )
    };
    Some(Refusal {
        name: IN_THE_SWING,
        detail,
    })
}

/// #8300: a move's refusal while a body stands where the part it turns would sweep.
pub const IN_THE_SWING: &str = "in-the-swing";

/// One stage of a long form, bound (F11): its steps, and the effects written with its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stage {
    pub steps: Vec<Step>,
    pub effects: Vec<form_runner::Effect>,
}

/// A long form, bound (F11): its stage field (its number in the kind's `state`) and its stages, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stages {
    pub field: u64,
    pub list: Vec<Stage>,
}

/// A long form's run: its stages, the one in progress, and the deadlines each stage's runner gets.
struct Long {
    stages: Stages,
    at: usize,
    limits: Limits,
}

/// Binds form `form` of `entry` as a long form (F11): `None` when it has no `stages`. Each stage binds as a form of its
/// own would ([`form_runner::bind`], [`form_runner::bind_effects`]), all or none. Refused: `form-unknown`,
/// `form-has-no-stages`, `stage-field-unknown` (the form's `stage` names no `int` field of the kind),
/// `effect-not-built` (a stage's effect that is not a set: F4's are not carried in stages), and the binders' refusals.
pub fn bind_stages(
    entry: &replica::rules::json::Value,
    form: &str,
) -> Result<Option<Stages>, Refusal> {
    use replica::rules::json::Value as J;
    let refuse = |name, detail: &str| {
        Err(Refusal {
            name,
            detail: detail.to_owned(),
        })
    };
    let Some(f) = entry.get("forms").and_then(|fs| fs.get(form)) else {
        return refuse("form-unknown", form);
    };
    let Some(list) = f.get("stages").and_then(J::arr) else {
        return Ok(None);
    };
    if list.is_empty() {
        return refuse("form-has-no-stages", form);
    }
    let named = f.get("stage").and_then(J::str).unwrap_or_default();
    let def = entry.get("state").and_then(|s| s.get(named));
    let field = match (
        def.and_then(|d| d.get("n")),
        def.and_then(|d| d.get("type")).and_then(J::str),
    ) {
        (Some(J::Int(n)), Some("int")) => u64::try_from(*n).ok(),
        _ => None,
    };
    let Some(field) = field else {
        return refuse("stage-field-unknown", named);
    };
    let part = |k: &str| entry.get(k).cloned().unwrap_or(J::Obj(Vec::new()));
    let list = list
        .iter()
        .map(|stage| {
            // The stage as a form of its own, with the kind's points and state.
            let one = J::Obj(vec![
                ("points".into(), part("points")),
                ("state".into(), part("state")),
                (
                    "forms".into(),
                    J::Obj(vec![(form.to_owned(), stage.clone())]),
                ),
            ]);
            let effects = form_runner::bind_effects(&one, form)?;
            // A stage commits its sets with the stage field in one entry; F4's amounts, takes and puts are not
            // carried in stages.
            if let Some(e) = effects
                .iter()
                .find(|e| !matches!(e, form_runner::Effect::Set { .. }))
            {
                return Err(Refusal {
                    name: "effect-not-built",
                    detail: format!("a stage's effects are sets: {e:?}"),
                });
            }
            Ok(Stage {
                steps: form_runner::bind(&one, form)?,
                effects,
            })
        })
        .collect::<Result<Vec<_>, Refusal>>()?;
    Ok(Some(Stages { field, list }))
}

/// A run as its entries name it: started, and (once it ends) ended.
struct Open {
    run: RunId,
    body: Id,
    node: Id,
    intent: Id,
    actor: Actor,
    /// The reservation's link, while it stands.
    link: Option<Id>,
}

/// A Soul's new act waiting for its own run's posture step to end (#4187), its run number given when it was taken.
struct Waiting {
    run: RunId,
    node: Id,
    intent: Intent,
    steps: Vec<Step>,
    effects: Vec<form_runner::Effect>,
    long: Option<Long>,
    limits: Limits,
    uses_held: bool,
}

/// 0.135: the facing a run's body takes when its walk step is done, by [`crate::controller::facing_toward`] (the one
/// rule a walk to a thing keeps too): the way the step's stand point says (its `face`), else toward the walk's point,
/// else (on the point) toward the thing's origin. The node is read as the runner read it (the world's geometry, else
/// the tree), the point in its parent's frame; a body standing in another frame has it carried over through the tree.
/// None for a body in a slot, a node gone, or nothing to turn to. A walk right before a `sit` (not a `lie`, not a
/// standing slot) into a slot of the thing it walked to ends with the body's back to the seat (P4d D4): the way the
/// seat faces ([`crate::slots::PlaceAt::sat_facing`]), whatever its stand point says.
fn arrival<G: Geometry, R>(w: &World<'_, G, R>, fr: &FormRun) -> Option<replica::pose::Quat> {
    let Some(Step::WalkTo { at, on, face, .. }) = fr.runner.step() else {
        return None;
    };
    let b = w.controller.body(fr.body)?;
    if b.pose.frame.slot.is_some() {
        return None;
    }
    if let Some(Step::Sit {
        slot,
        lie: false,
        stand: false,
        on: place,
    }) = fr.runner.next_step()
        && place == on
        && let Some(place_at) = w
            .places
            .as_ref()
            .and_then(|p| p.slots.place_in(place.unwrap_or(fr.node), *slot))
    {
        return place_at.sat_facing().ok();
    }
    let node = on.unwrap_or(fr.node);
    let (parent, origin) = match w.geometry.read(node) {
        Some(s) => (s.parent?, s.position),
        None => {
            let n = w.tree.node(w.tree.handle(node)?)?;
            (n.parent()?, n.place().map_or(Vec3::ZERO, |p| p.position))
        }
    };
    let frame = b.pose.frame.node;
    let here = |p: Vec3| {
        if parent == frame {
            Some(p)
        } else {
            replica::select::point_in(w.tree, parent, p, frame).ok()
        }
    };
    let add = |a: Vec3, b: Vec3| {
        Vec3::new(
            a.x.saturating_add(b.x),
            a.y.saturating_add(b.y),
            a.z.saturating_add(b.z),
        )
    };
    let point = add(origin, *at);
    let toward =
        |p: Vec3| here(p).and_then(|to| crate::controller::facing_toward(b.pose.position, to));
    match face {
        Some(f) => {
            // the stand point's way, from wherever the walk ended (a body cannot stand there: the nearest place)
            let to = here(add(point, *f))?;
            let from = here(point)?;
            crate::controller::facing_toward(from, to)
        }
        None => toward(point).or_else(|| toward(origin)),
    }
}

/// The seats a form done at `node` reserves in place of its whole thing (#4575), read from the form's entry as bound:
/// each `sit` or `lie` step's slot, and the standing slot a `reparent` of the actor hands it into, on the thing the
/// step names (E14) or `node`. A form reserves only those when taking them is all it does to the thing: every step a
/// walk, a seat taken or left, a wait, or, once the body is handed into a standing place, a move made where it stands
/// (no point, no thing: a dancer's turn on its spot, #5873), and every effect a link or unlink of the actor's own or a field of the thing
/// set to a value (a ride's `under_way`: riders who set it off together all set it so; a balloon's `ride` holds its
/// rider's place in the basket, never the basket). Any other step or effect (a move or a hand at the thing, a field
/// moved by an amount, an amount, a take or put, a make or removal, a timer, an unlink of everyone's links) or a long
/// form's stages reserves the whole thing, as does a form that takes no seat: a carry takes it into a hand. Empty for
/// those.
fn slots_taken(
    node: Id,
    steps: &[Step],
    effects: &[form_runner::Effect],
    long: bool,
) -> Vec<(Id, u64)> {
    use form_runner::Effect as E;
    // #5873: moves made where the body stands (no point, no thing), once it is handed into a standing place of the
    // thing, move nothing of the thing: a dancer's turn on its own spot holds that spot, so several dance at once.
    let placed = steps
        .iter()
        .position(|s| matches!(s, Step::Sit { stand: true, .. }));
    let only_seats = !long
        && steps.iter().enumerate().all(|(k, s)| {
            matches!(
                s,
                Step::WalkTo { .. } | Step::Sit { .. } | Step::Rise | Step::Wait(_)
            ) || matches!(s, Step::Move { at, on: None, .. } if form_runner::where_it_stands(at.as_ref()))
                && placed.is_some_and(|p| k > p)
        })
        && effects.iter().all(|e| {
            matches!(
                e,
                E::Link { next: None, .. } | E::Unlink { all: false, to: None, .. } | E::Set { .. } | E::End { .. }
            )
        });
    let mut taken: Vec<(Id, u64)> = steps
        .iter()
        .filter_map(|s| match s {
            Step::Sit { slot, on, .. } => Some((on.unwrap_or(node), *slot)),
            _ => None,
        })
        .filter(|_| only_seats)
        .collect();
    taken.sort_unstable();
    taken.dedup();
    taken
}

/// The event an activity over tells each member (#6929), the one an activity ended without a member's leave tells
/// (`crate::activity::ENDED`): `{1: the thing, 2: why (the entry's words, by key), 3: the command each sends next,
/// 4: the role link types it ended}`. A body that links to one of those roles while a member told still holds one is
/// told too, as its link is written.
pub const OVER: &str = crate::activity::ENDED;
/// What each member of an activity that is over sends next: its own `leave` of the thing in field 1.
pub const LEAVE: &str = "souls:leave";

/// The entries that tell `members` of `thing`'s activity that it is over, `why` (#6929): one at each member's own
/// node, seen as that node is, in the order given; one at the thing when nobody holds a role, so the effect is still
/// written once. A member no longer in the tree is not told.
fn over(
    tree: &Tree,
    members: &[Id],
    thing: Id,
    why: &Name,
    roles: &[Name],
) -> Vec<(Id, replica::world_model::Audience, Option<Event>)> {
    let event = || Event {
        name: name(OVER),
        fields: BTreeMap::from([
            (1, thing.to_value()),
            (2, Value::Text(why.clone())),
            (3, Value::Text(name(LEAVE))),
            (
                4,
                Value::Array(roles.iter().cloned().map(Value::Text).collect()),
            ),
        ]),
        changes: Vec::new(),
        rest: Rest::new(),
    };
    let told: Vec<_> = members
        .iter()
        .filter_map(|m| {
            tree.handle(*m)
                .and_then(|h| tree.node(h))
                .map(|n| (*m, n.audience(), Some(event())))
        })
        .collect();
    if told.is_empty() {
        let audience = tree
            .handle(thing)
            .and_then(|h| tree.node(h))
            .map_or(replica::world_model::Audience::Everyone, |n| n.audience());
        return vec![(thing, audience, None)];
    }
    told
}

/// Whether a form with `steps` and `effects` only goes to its thing and stays there a while (a warm by a campfire, a
/// bridge's cross, a building's walk to a room): every step a walk or a wait, no effect and no long form's stages. It
/// moves, seats and changes nothing of the thing, so it reserves nothing there: several Souls warm at one fire at once,
/// and sit on its logs while others warm. Any move, seat, hand or change of the thing reserves as before.
fn only_there(steps: &[Step], effects: &[form_runner::Effect], long: bool) -> bool {
    !long
        && effects.is_empty()
        && steps
            .iter()
            .all(|s| matches!(s, Step::WalkTo { .. } | Step::Wait(_)))
}

/// Whether a form with `steps` and `effects` is moves alone (#8301): every step a move, at least one, no effect and no
/// long form's stages. Done by a body in a place of its thing, it changes nothing of the thing and reserves none of it:
/// it holds nothing against another run, and is not refused by another run holding the thing whole (a pick-up). The
/// rule is general, for every thing and form: a diner's `dine` at its bowl, and the `steer` of a boat or bicycle made
/// from its seat. A body in no place of the thing, or a form with an effect, still reserves the thing as before.
fn moves_only(steps: &[Step], effects: &[form_runner::Effect], long: bool) -> bool {
    !long
        && effects.is_empty()
        && !steps.is_empty()
        && steps.iter().all(|s| matches!(s, Step::Move { .. }))
}

/// Whether a form with `steps` and `effects` only rises the actor out of its slot and changes only the actor's own
/// links (#5873 review: a dancer's leave, a DJ's stop): every step a rise, at least one, and every effect a link or an
/// unlink of the actor's own, or the actor left where it stands (`here`). It holds at most the slot the body is in,
/// never the whole thing. An unlink that passes the actor's link on (`to`, #6485: a leaver's turn) counts: it writes
/// one link of the thing's to another member, and holding the whole thing for it would let a leave wait on another run.
/// So does a removal of what the actor itself holds of a kind (#8219: a hand of cards laid down as its player leaves),
/// and the amount it gives back to the thing first (#8854).
fn rise_out_only(steps: &[Step], effects: &[form_runner::Effect], long: bool) -> bool {
    use form_runner::Effect as E;
    !long
        && !steps.is_empty()
        && steps.iter().all(|s| matches!(s, Step::Rise))
        && effects.iter().all(|e| {
            matches!(
                e,
                E::Link { next: None, .. }
                    | E::Unlink { all: false, .. }
                    | E::Here
                    | E::RemoveHeld { .. }
                    | E::TransferHeld { .. }
            )
        })
}

/// A leave's rise that waits because every exit spot of its standing place is taken (#7472): the leave is taken at once
/// (its role and link effects written, #7973), the body stays standing in its place and steps out once a spot clears.
/// The wait is bounded: a way still shut [`WAY_OUT_WAIT`] after it began, as one a solid shuts never clears, ends the
/// leave `done` with this reason as its words, the body standing in its place, never held open to its intent's expiry.
pub const WAY_OUT_BLOCKED: &str = "way-out-blocked";
/// The longest a leave waits on a way out of its standing place (#7973), µs: a minute, long enough for bodies standing
/// at its exit spots to move off, short enough that a Soul whose way stays shut hears so and may ask again.
pub const WAY_OUT_WAIT: Micros = 60_000_000;
/// A round's legs (#7374) that the world's mover stopped (`skills::round`): its refusal names what is in the way.
pub const ROUND_BLOCKED: &str = "round-blocked";

/// A leave of a place asked by a body that holds no place of the thing (#7485): it has nothing to leave.
pub const NOT_IN_PLACE: &str = "not-in-place";

/// Whether `step` changes the body's posture (a seat taken or left, a ground posture): a run in one is let finish it.
fn posture(step: &Step) -> bool {
    matches!(step, Step::Sit { .. } | Step::Rise | Step::Settle { .. })
}

/// Every form's run in progress, with the walks they started.
#[derive(Default)]
pub struct Forms {
    runs: BTreeMap<RunId, FormRun>,
    by_body: BTreeMap<Id, RunId>,
    by_timer: BTreeMap<Id, RunId>,
    by_intent: BTreeMap<Id, RunId>,
    walks: Vec<Run>,
    /// What the walks did to their bodies' marks since the caller last took them (#7273, [`Forms::take_marks`]).
    marks: Vec<WalkMarks>,
    planning: BTreeSet<RunId>,
    /// The host prepares maps off-clock before committing effects that move walk geometry.
    pub defer_solids: bool,
    committing: BTreeMap<RunId, Committing>,
    /// Whole effect groups for the host to commit with prepared maps. Run starts/ends stay in `out`.
    pub map_effects: Vec<(Id, Vec<Effect>)>,
    last: RunId,
    /// Runs that ended, in order; the caller drains it.
    pub ended: Vec<Ended>,
    /// Runs of acts that waited on a posture step (#4187), started since: the caller drains it and gives each its
    /// deadline and progress answer, as it does a run that starts when taken.
    pub late: Vec<RunId>,
    /// Effects written and not yet handed to the log, sequence 0: the log's writer numbers them, appends them and
    /// hands each back to [`Forms::logged`]. Until then they are not applied.
    pub out: Vec<Effect>,
    /// Keys written to [`Forms::out`] and not yet logged.
    pending: BTreeSet<(Id, u64)>,
    /// Keys in the log, by intent, until the intent's expiry.
    applied: BTreeMap<Id, Kept>,
    expiring: BTreeSet<(Micros, Id)>,
    /// Reserved things, to the run that holds each.
    reserved: BTreeMap<Id, RunId>,
    /// Reserved seats, by thing and slot, to the runs that hold each (#4575): a slot of more than one place (E16) is
    /// reserved by as many runs as it has places.
    slot_runs: BTreeMap<(Id, u64), BTreeSet<RunId>>,
    /// Each seat run's own thing, to the seat runs done at it (#4575): held shared, so a whole-thing form, a removal
    /// and F4's in-use check see the run there, while another seat run is not kept from its own seat by it.
    sharing: BTreeMap<Id, BTreeSet<RunId>>,
    /// Nodes a form reserves nothing at: kinds of ground (E21).
    shared: BTreeSet<Id>,
    /// The kinds' amount fields (F4).
    limits: amounts::Limits,
    /// Every kind's state fields, which a made thing's fields are read against (#4104).
    defs: amounts::Defs,
    /// The zone's header, for B4's transfer.
    header: Option<Header>,
    /// The crossings the walks asked for this tick (C17): the caller carries them (`crate::host::carry`) and clears
    /// the list.
    pub crossings: Vec<(Id, Driver, Id, i64)>,
    /// Bodies in a ground posture a `settle` took (C25), with the driver that holds it: a rise ends it, and so does
    /// any later claim on the body's legs (a walk), which stands it up.
    settled: BTreeMap<Id, Driver>,
    /// By body, a Soul's new act waiting for its run's posture step to end (#4187).
    waiting: BTreeMap<Id, Waiting>,
    /// The number of each kind's `posture` field, by the kind's full name: a seat a thing's form takes or leaves
    /// writes it on the body ([`Forms::seat_posture`]).
    postures: BTreeMap<String, u64>,
    /// The kinds as B4 reads what a held thing occupies, one hand or two (#5608): a move a form starts is given an
    /// empty hand ([`crate::slots::hands::free_hands`], [`Moves::start_with_empty`]).
    hand_rules: replica::tree::Rules,
    /// Acts whose form needs a thing in the actor's hand ([`Forms::needs_held`], #5608), until their run opens.
    held_use: BTreeSet<Id>,
    /// Runs whose rise ended while the world still carries their body out of the seat (E11d, a climb out): each is
    /// woken by how its move ended once the body stands on the floor ([`Forms::tick`]).
    landing: BTreeMap<RunId, Name>,
    /// Runs whose sit a body moving across its way holds (P4e, `place-way-crossing`): node, slot, lie and stand, asked
    /// again each tick ([`Forms::tick`]) until it starts or is refused.
    seat_way: BTreeMap<RunId, (Id, u64, bool, bool)>,
    /// Runs whose rise a body moving across the stand point holds (P4e), or every exit spot of a standing place
    /// (#7472), asked again each tick.
    rise_way: BTreeSet<RunId>,
    /// Runs whose rise waits on a way out of a standing place (#7472), named once in [`Forms::waits`], each with when its
    /// wait ends (#7973, [`WAY_OUT_WAIT`]), the words it was named by, and whether its effects were written early.
    blocked: BTreeMap<RunId, (Micros, String, bool)>,
    /// Runs that began to wait on a way out (#7472) since the caller last took them, each with its reason: the caller
    /// writes it to the act's receipt and gives the act its new deadline, a tick after the wait's end ([`WAY_OUT_WAIT`]).
    pub waits: Vec<(RunId, Refusal)>,
    /// The slots each kind declares, by the full name its entry loads under: a slot argument on another thing names one of these
    /// (E14, [`other_slots`]).
    slots_of: BTreeMap<String, BTreeSet<u64>>,
    /// The world's stocked containers (#4837): a `create` of a stock's kind at one gives the made thing its carried
    /// fields ([`Forms::stocks`]).
    stocks: std::sync::Arc<Stocks>,
    /// Every kind's timed fields' defaults (#6371): a `create` sets each on the made thing at its tick
    /// ([`Forms::timed`]).
    timed: std::sync::Arc<crate::timed::Defaults>,
    /// While a run is woken by the world's refusal of its step ([`Forms::refused`]): the run, the refusal's name and
    /// its words, which its end carries ([`Ended::why`]) when it ends by that name in the same wake.
    refusal: Option<(RunId, Name, String)>,
    /// Things whose activity a form said is over (#6929, [`OVER`]), as the log has it: why, the role link types it
    /// named, and the bodies told. A state change at the thing begins it anew ([`Forms::logged`]).
    over: BTreeMap<Id, Over>,
}

/// A hand boundary awaiting the host's atomic effect/map commit. Move endings can arrive while it waits.
struct Committing {
    /// Every existing node moved by this effect group, including arguments of a body-owned form.
    moved: BTreeSet<Id>,
    next: Next,
    wakes: Vec<Woke>,
}

/// An activity a form said is over (#6929), until a state change at its thing begins it anew.
#[derive(Clone, Debug, Default)]
struct Over {
    why: Option<Name>,
    roles: Vec<Name>,
    told: BTreeSet<Id>,
}

/// Each slot argument on another thing (E14: a lecture's seat on a bench, a collage's patch on a board) is checked as
/// the form's own thing is, before anything starts: the form's entry takes that argument as a `slot` (`arg-type`
/// otherwise); the thing is no body (`slot-of-a-body`: a form never puts into, or seats in, another Soul); it is not
/// private to someone else (#3700's `object.private`, as a bare sit on it is refused); and its kind declares the slot
/// (`slot-unknown`), or the world holds it as a seat.
fn other_slots<G: Geometry, R: Reach>(
    w: &World<'_, G, R>,
    slots_of: &BTreeMap<String, BTreeSet<u64>>,
    body: Id,
    entry: &replica::rules::json::Value,
    form: &str,
    args: &form_runner::Args,
) -> Result<(), Refusal> {
    let refuse = |name, detail: String| Err(Refusal { name, detail });
    let takes = entry
        .get("forms")
        .and_then(|fs| fs.get(form))
        .and_then(|f| f.get("takes"));
    let asker = w
        .tree
        .links_at(body)
        .iter()
        .find(|e| w.tree.ty(e).as_str() == BODY_OF)
        .map_or(body, |e| e.other);
    for (key, arg) in args {
        let &form_runner::Arg::Slot(on, n) = arg else {
            continue;
        };
        let ty = takes
            .and_then(|t| t.get(key))
            .and_then(|t| t.get("type"))
            .and_then(replica::rules::json::Value::str);
        if ty != Some("slot") {
            return refuse(
                "arg-type",
                format!("{key}: the form takes no slot by this name"),
            );
        }
        let a_body = w.controller.body(on).is_some()
            || w.tree
                .links_at(on)
                .iter()
                .any(|e| w.tree.ty(e).as_str() == BODY_OF);
        if a_body {
            return refuse("slot-of-a-body", format!("{key}: {} is a body", show(on)));
        }
        if let Some(words) = replica::who_may::private_to(w.tree, on, asker) {
            return refuse("object.private", format!("{key}: who may: {words}"));
        }
        let held = w
            .places
            .as_ref()
            .is_some_and(|p| p.slots.place_in(on, n).is_some());
        // #8745: by the kind it is, else the entry its map row borrows, each found as its amounts are: a world pins a kind
        // by another hash than its entry loads under, so the full name alone found none and refused every named place.
        let declares = |k: &str| amounts::of_kind(slots_of, k).is_some_and(|s| s.contains(&n));
        let declared = w
            .tree
            .handle(on)
            .and_then(|h| w.tree.node(h))
            .is_some_and(|t| {
                declares(t.kind().as_str())
                    || matches!(t.fields().get(&amounts::F_ENTRY),
                        Some(Value::Text(entry)) if declares(entry.as_str()))
            });
        if !held && !declared {
            return refuse("slot-unknown", format!("{key}: slot {n} of {}", show(on)));
        }
    }
    Ok(())
}

/// The state field a body's kind keeps its posture in (`stand`, `sit`, `lie`, ...), by name.
const POSTURE: &str = "posture";

/// The claim that holds a settled body's legs and its ground posture (C25, #3496): any later claim on its legs ends
/// it, and the body stands.
fn settled_shape() -> replica::bodies::SkillShape {
    use replica::bodies::{Class, SkillShape, Want};
    SkillShape {
        name: name("souls:settled"),
        claims: vec![Want::All(Class::Locomotion)],
        blocks: vec![],
        cancelled_by: vec![Class::Locomotion],
    }
}

fn name(t: &str) -> Name {
    Name::new(t).unwrap_or_else(|| unreachable!("a refusal's name is a name"))
}

impl Forms {
    pub fn new() -> Forms {
        Forms::default()
    }

    /// Runs in progress.
    pub fn len(&self) -> usize {
        self.runs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    /// Walks in progress, stepped each tick by [`Forms::tick`].
    pub fn walking(&self) -> usize {
        self.walks.len()
    }

    /// What the walks did to their bodies' marks since the last call, in order (#7273): the world sets them on the
    /// bodies as it sets a body's own walk's ([`crate::host::Runner::form_walk_marks`]).
    pub fn take_marks(&mut self) -> Vec<WalkMarks> {
        std::mem::take(&mut self.marks)
    }

    /// Lets go of `body`'s walk, if one runs: it is over, and its marks with it.
    fn drop_walk(walks: &mut Vec<Run>, marks: &mut Vec<WalkMarks>, body: Id) {
        let before = walks.len();
        walks.retain(|r| r.body != body);
        if walks.len() != before {
            marks.push(WalkMarks::Over(body));
        }
    }

    /// When run `run` is due to have ended, world time (C20): its start plus its steps' [`span`]. `None` once it
    /// ended.
    pub fn due(&self, run: RunId) -> Option<Micros> {
        self.runs.get(&run).map(|r| r.due)
    }

    /// The keys of a log, read back after a restart at `now`: every entry, in order, as [`Forms::logged`] reads it. No
    /// run is remade; a resent intent whose effects are here gets its first receipt. Every run the log shows started
    /// and not ended is ended `restart` now, in the order it started: its ending entry, which frees its thing, is in
    /// [`Forms::out`], and its end in [`Forms::ended`].
    pub fn recover<'a>(log: impl IntoIterator<Item = &'a Effect>, now: Micros) -> Forms {
        let mut f = Forms::new();
        let mut open: BTreeMap<RunId, Open> = BTreeMap::new();
        for e in log {
            f.logged(e);
            for c in e.changes() {
                if let Change::Remove { node } = c.change {
                    for o in open
                        .values_mut()
                        .filter(|o| o.body == node || o.node == node)
                    {
                        o.link = None;
                    }
                }
            }
            for ev in e.events.iter().flatten() {
                let Some(Value::Uint(run)) = ev.fields.get(&1) else {
                    continue;
                };
                match ev.name.as_str() {
                    STARTED => {
                        let (Some(Ok(body)), Cause::Intent(intent)) =
                            (ev.fields.get(&2).map(read_id), e.envelope.cause)
                        else {
                            continue;
                        };
                        let link = e.changes().iter().find_map(|c| match c.change {
                            Change::Link { link, .. } => Some(link),
                            _ => None,
                        });
                        f.last = f.last.max(*run);
                        open.insert(
                            *run,
                            Open {
                                run: *run,
                                body,
                                node: e.envelope.node,
                                intent,
                                actor: e.envelope.actor,
                                link,
                            },
                        );
                    }
                    ENDED => {
                        open.remove(run);
                    }
                    _ => {}
                }
            }
        }
        for o in open.into_values() {
            f.write_end(&o, now, name("restart"));
            f.ended.push(Ended {
                run: o.run,
                body: o.body,
                at: now,
                how: name("restart"),
                why: None,
            });
        }
        f
    }

    /// Whether intent `intent` is one the forms hold: its run in progress, or its effects applied.
    pub fn known(&self, intent: Id) -> bool {
        self.by_intent.contains_key(&intent) || self.applied.contains_key(&intent)
    }

    /// Marks `node` as ground: a form done there reserves nothing (E21).
    pub fn shared(&mut self, node: Id) {
        self.shared.insert(node);
    }

    /// The body whose run holds thing `thing`, if one does: the whole thing, else shared as a seat run's own thing,
    /// else one of its seats (#4575).
    pub fn holder(&self, thing: Id) -> Option<Id> {
        let run = self
            .reserved
            .get(&thing)
            .or_else(|| self.pending_holder(thing))
            .or_else(|| self.sharing.get(&thing).and_then(|runs| runs.first()))
            .or_else(|| {
                self.slot_runs
                    .range((thing, 0)..=(thing, u64::MAX))
                    .find_map(|(_, runs)| runs.first())
            })?;
        self.runs.get(run).map(|fr| fr.body)
    }

    /// A map boundary reserves every moved argument, even when the form belongs to the body itself.
    fn pending_holder(&self, thing: Id) -> Option<&RunId> {
        self.committing
            .iter()
            .find_map(|(run, held)| held.moved.contains(&thing).then_some(run))
    }

    /// The bodies whose runs hold the seat of `thing` in `slot` (#4575), by run.
    pub fn seat_holders(&self, thing: Id, slot: u64) -> Vec<Id> {
        self.slot_runs
            .get(&(thing, slot))
            .into_iter()
            .flatten()
            .filter_map(|r| self.runs.get(r).map(|fr| fr.body))
            .collect()
    }

    /// Whether every place of the seat of `thing` in `slot` is held or reserved by someone other than `body`: a body
    /// in it, or another run on its way to it (#4575). A pick of a free seat skips such a seat.
    pub fn seat_taken(&self, slots: &Slots, thing: Id, slot: u64, body: Id) -> bool {
        let most = slots
            .place_in(thing, slot)
            .map_or(1, |p| usize::try_from(p.most()).unwrap_or(usize::MAX));
        let mut taken: BTreeSet<Id> = slots.holders_in(thing, slot).into_iter().collect();
        taken.extend(self.seat_holders(thing, slot));
        taken.remove(&body);
        taken.len() >= most
    }

    /// A body other than `body` whose seat run uses `thing`, if one does: it holds a seat of `thing`, or `thing` is
    /// the run's own (shared, E14's lecture whose `attend` seats on a bench).
    fn other_seat_holder(&self, thing: Id, body: Id) -> Option<Id> {
        self.slot_runs
            .range((thing, 0)..=(thing, u64::MAX))
            .flat_map(|(_, runs)| runs)
            .chain(self.sharing.get(&thing).into_iter().flatten())
            .filter_map(|r| self.runs.get(r).map(|fr| fr.body))
            .find(|b| *b != body)
    }

    /// Frees run `run`'s reservations: its whole thing's, its own thing's shared hold and its seats'.
    fn unreserve(&mut self, run: RunId, held: Option<(Id, Id)>, taken: &[(Id, u64)]) {
        if let Some((thing, _)) = held
            && self.reserved.get(&thing) == Some(&run)
        {
            self.reserved.remove(&thing);
        }
        if let Some((thing, _)) = held
            && let Some(runs) = self.sharing.get_mut(&thing)
        {
            runs.remove(&run);
            if runs.is_empty() {
                self.sharing.remove(&thing);
            }
        }
        for key in taken {
            if let Some(runs) = self.slot_runs.get_mut(key) {
                runs.remove(&run);
                if runs.is_empty() {
                    self.slot_runs.remove(key);
                }
            }
        }
    }

    /// Current form identity for off-clock questions: intent, stage and step (the step past the last while a run
    /// waits for the places of what it makes, #6520).
    pub fn planning_context(&self) -> BTreeMap<Id, (Id, usize, usize)> {
        self.runs
            .values()
            .filter_map(|fr| {
                Some((
                    fr.body,
                    (
                        fr.intent.id,
                        fr.long.as_ref().map_or(0, |l| l.at),
                        fr.runner.at().or(fr.runner.placing())?,
                    ),
                ))
            })
            .collect()
    }

    /// Each body's run whose step in progress is a walk to a named point (C34, #3599): the step's number, the node the
    /// point is the node's own (the run's, or a thing argument's) and the point's name, so the world can resolve a
    /// building's named area onto its own room and floor before the walk is planned.
    pub fn walks(&self) -> BTreeMap<Id, (usize, Id, Name)> {
        self.runs
            .values()
            .filter_map(|fr| match fr.runner.step()? {
                Step::WalkTo { point, on, .. } => Some((
                    fr.body,
                    (fr.runner.at()?, on.unwrap_or(fr.node), point.clone()),
                )),
                _ => None,
            })
            .collect()
    }

    /// The bodies whose step in progress is a walk that is to be there, not to act from there: no `move`, `sit` or
    /// `lie` comes next. The world may end such a walk to an area anywhere within reach of the area's circle.
    pub fn goal_walks(&self) -> BTreeSet<Id> {
        self.runs
            .values()
            .filter(|fr| {
                matches!(fr.runner.step(), Some(Step::WalkTo { .. }))
                    && !matches!(
                        fr.runner.next_step(),
                        Some(Step::Move { .. } | Step::Sit { .. })
                    )
            })
            .map(|fr| fr.body)
            .collect()
    }

    /// Each body whose step in progress is a walk right before a `move`: the move's name, so the world can end the walk
    /// within that move's own reach of the thing (#4072: a `touch` on a long bench).
    pub fn walk_moves(&self) -> BTreeMap<Id, Name> {
        self.runs
            .values()
            .filter_map(|fr| match (fr.runner.step()?, fr.runner.next_step()?) {
                (Step::WalkTo { .. }, Step::Move { name, .. }) => Some((fr.body, name.clone())),
                _ => None,
            })
            .collect()
    }

    /// #8300: each body whose run's step in progress is an approach walk, with the run's thing and the fields its
    /// effects set ([`sets_of`]), so the world aims that walk clear of what a part of the thing would sweep.
    pub fn approach_sets(&self) -> BTreeMap<Id, (Id, Vec<(u64, replica::encode::Value)>)> {
        self.runs
            .values()
            .filter(|fr| matches!(fr.runner.step(), Some(Step::WalkTo { approach: true, .. })))
            .map(|fr| (fr.body, (fr.node, sets_of(&fr.effects))))
            .filter(|(_, (_, sets))| !sets.is_empty())
            .collect()
    }

    /// The bodies whose run's step in progress is an approach walk, the walk the binding adds before a form's first
    /// move at a point (#3688), so the world can aim it at clear ground on the body's side of that point.
    pub fn approaches(&self) -> std::collections::BTreeSet<Id> {
        self.runs
            .values()
            .filter(|fr| matches!(fr.runner.step(), Some(Step::WalkTo { approach: true, .. })))
            .map(|fr| fr.body)
            .collect()
    }

    /// Each body's run whose step in progress is a walk to its node's own point right before a `sit` or `lie` into a
    /// slot of that node, or a walk to another thing right before a `sit` or `lie` into that thing's slot (E14): the
    /// step's number, the seat's thing, the slot and whether the body is handed into it standing (a standing slot,
    /// C33). The world aims that walk at the seat's own stand point, as its places hold it (moved clear when the entry's
    /// point is blocked), not the entry's point; at a standing slot of several places, at the walker's own place
    /// (#5883).
    pub fn seat_walks(&self) -> BTreeMap<Id, (usize, Id, u64, bool)> {
        self.runs
            .values()
            .filter_map(|fr| match (fr.runner.step()?, fr.runner.next_step()?) {
                (
                    Step::WalkTo { on, .. },
                    Step::Sit {
                        slot,
                        on: place,
                        stand,
                        ..
                    },
                ) if on == place => Some((
                    fr.body,
                    (fr.runner.at()?, place.unwrap_or(fr.node), *slot, *stand),
                )),
                _ => None,
            })
            .collect()
    }

    /// Whether `body` has a run open, or an act waiting for one (#4187).
    pub fn running(&self, body: Id) -> bool {
        self.by_body.contains_key(&body) || self.waiting.contains_key(&body)
    }

    /// The intent of `body`'s run in progress, if it has one (#6482: whether the run is still the one an intent
    /// started).
    pub fn run_intent(&self, body: Id) -> Option<Id> {
        let run = self.by_body.get(&body)?;
        self.runs.get(run).map(|fr| fr.intent.id)
    }

    /// Whether form `form` of `node`'s kind `entry` is for those its `who` link names (`who: {link: t}`), takes down
    /// the actor's own link of that type, and `body`'s own run in progress is on `node` and links it so: a swing
    /// walked to and not yet sat in, whose `get_off` is the swinger's. Who may lets that body through ([`Forms::may_or_linking`]): its new act ends the run as any new act
    /// does, so asking to get off on the way stops the swing instead of being refused while it goes on.
    pub fn linking(
        &self,
        body: Id,
        node: Id,
        entry: &replica::rules::json::Value,
        form: &str,
    ) -> bool {
        let f = entry.get("forms").and_then(|fs| fs.get(form));
        let (Some(Who::Link(t)), Some(kind)) = (
            f.and_then(Who::read),
            entry.get("kind").and_then(|k| k.str()),
        ) else {
            return false;
        };
        // Only a way off: a form that takes down the actor's own link of that type (get_off, get_up, leave). Any
        // other form of those the link names (a see-saw's push, a board's page) stays theirs alone.
        let unlinks = f
            .and_then(|f| f.get("effects"))
            .and_then(|e| e.arr())
            .is_some_and(|es| {
                es.iter().any(|e| {
                    e.get("change").and_then(|c| c.str()) == Some("unlink")
                        && e.get("link").and_then(|l| l.str()) == Some(t.as_str())
                        && e.get("from").and_then(|a| a.str()) == Some("actor")
                })
            });
        if !unlinks {
            return false;
        }
        let ty = audience::link_type(kind, &t);
        self.by_body
            .get(&body)
            .and_then(|run| self.runs.get(run))
            .is_some_and(|fr| {
                fr.node == node
                    && fr.effects.iter().any(|e| {
                        matches!(e, form_runner::Effect::Link { ty: l, next: None, .. } if l.as_str() == ty)
                    })
            })
    }

    /// [`may`], or yes for a body whose own run on `node` links it as the form's `who` asks ([`Forms::linking`]).
    #[allow(clippy::too_many_arguments)]
    pub fn may_or_linking(
        &self,
        tree: &Tree,
        audiences: &BTreeMap<Id, BTreeSet<Id>>,
        names: &dyn Fn(Id) -> Option<String>,
        body: Id,
        node: Id,
        entry: &replica::rules::json::Value,
        form: &str,
    ) -> Result<(), Refusal> {
        may(tree, audiences, names, body, node, entry, form).or_else(|r| {
            if r.name == "not-permitted" && self.linking(body, node, entry, form) {
                Ok(())
            } else {
                Err(r)
            }
        })
    }

    /// The run `body`'s form is on, if any: with [`Forms::at`], which walk of it is under way.
    pub fn run_of(&self, body: Id) -> Option<RunId> {
        self.by_body.get(&body).copied()
    }

    /// The number of the step in progress of `body`'s run.
    pub fn at(&self, body: Id) -> Option<usize> {
        let run = self.by_body.get(&body)?;
        self.runs.get(run)?.runner.at()
    }

    /// Whether `body`'s run is in its approach: walking, with only a rise or another walk before it (#8276).
    pub fn approaching(&self, body: Id) -> bool {
        self.by_body
            .get(&body)
            .and_then(|run| self.runs.get(run))
            .is_some_and(|fr| !fr.rounding && fr.runner.approaching())
    }

    /// The node `body`'s run in progress acts on, while a step of it is in progress ([`Forms::at`]).
    pub fn at_node(&self, body: Id) -> Option<Id> {
        let fr = self.runs.get(self.by_body.get(&body)?)?;
        fr.runner.at().map(|_| fr.node)
    }

    /// Whether `body`'s run is in a hand step (a `move`, `take`, `put` or `hand` step): one a walk of its own Soul does
    /// not end by its claim on the legs, so the world leaves it (intents rule 10, 0.134 I4).
    pub fn in_hand_move(&self, body: Id) -> bool {
        self.by_body
            .get(&body)
            .and_then(|run| self.runs.get(run))
            .and_then(|fr| fr.runner.step())
            .is_some_and(|s| matches!(s, Step::Move { .. } | Step::Hand))
    }

    /// Whether `body`'s run is in a repeated move (a dance for a while, or held until the Soul's next act).
    pub fn in_repeat(&self, body: Id) -> bool {
        self.by_body
            .get(&body)
            .and_then(|run| self.runs.get(run))
            .and_then(|fr| fr.runner.step())
            .is_some_and(|s| {
                matches!(
                    s,
                    Step::Move {
                        repeat: Some(_),
                        ..
                    }
                )
            })
    }

    /// The Soul on `body` leaves its run: taken at once (`form-not-running` when there is none), and the run ends
    /// `left` at the next stable moment (the runner's rule). When `intent` names the act waiting on that run (#4187),
    /// only the waiting act is left: it ends `left` now and never starts, and the run goes on.
    pub fn leave<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        body: Id,
        intent: Option<Id>,
        now: Micros,
    ) -> Result<(), Refusal> {
        if let Some(p) = self.waiting.get(&body)
            && Some(p.intent.id) == intent
        {
            let run = p.run;
            self.waiting.remove(&body);
            self.ended.push(Ended {
                run,
                body,
                at: now,
                how: name("left"),
                why: None,
            });
            return Ok(());
        }
        let Some(&run) = self.by_body.get(&body) else {
            return Err(Refusal {
                name: "form-not-running",
                detail: show(body),
            });
        };
        // A sit held while a body crosses its way (P4e) has no move to finish: it ends `left` now, never seated later.
        if self.seat_way.contains_key(&run)
            || self.rise_way.contains(&run)
            || self.committing.contains_key(&run)
        {
            self.finish(w, run, name("left"), now);
            return Ok(());
        }
        // A round (#7374) is safe to stop at any tick: the body stands where it is and lets go.
        if self.runs.get(&run).is_some_and(|fr| fr.rounding) {
            self.finish(w, run, name("left"), now);
            return Ok(());
        }
        self.wake(w, run, Woke::Leave, now);
        Ok(())
    }

    /// The world ends the walk of `body`'s run as `how` (C21, #3484: a walk that stalled, `walk.blocked`): the walk
    /// stops and its driver is released now, and the run ends by the runner's own rule for a walk's ending, in this
    /// tick. Whether the body's run had a walk in progress.
    pub fn stall<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        body: Id,
        how: &str,
        now: Micros,
    ) -> bool {
        let Some(&run) = self.by_body.get(&body) else {
            return false;
        };
        // A round's legs (#7374) are its move's driver: the run ends by the stall's name, the move with it.
        if self.runs.get(&run).is_some_and(|fr| fr.rounding) {
            self.finish(w, run, name(how), now);
            return true;
        }
        let Some(d) = self.runs.get_mut(&run).and_then(|fr| fr.walk.take()) else {
            return false;
        };
        Self::drop_walk(&mut self.walks, &mut self.marks, body);
        let _ = w.controller.release(body, d);
        self.wake(w, run, Woke::Walked(Progress::Failed(name(how))), now);
        true
    }

    /// Node `node` was removed (its removal is logged, with every link that ends in it): a run on it as a body ends
    /// `body-gone`, and a run that reserves it ends `thing-gone`. The removal took the reservation with it, so the
    /// ending entry has no unlink.
    pub fn gone<G: Geometry, R: Reach>(&mut self, w: &mut World<'_, G, R>, node: Id, now: Micros) {
        if let Some(p) = self.waiting.remove(&node) {
            self.ended.push(Ended {
                run: p.run,
                body: node,
                at: now,
                how: name("body-gone"),
                why: None,
            });
        }
        // A run that holds a seat of the thing, or holds it shared as its own (#4575), ends with it, as one that
        // holds the whole thing does.
        let seated: BTreeSet<RunId> = self
            .slot_runs
            .range((node, 0)..=(node, u64::MAX))
            .flat_map(|(_, runs)| runs.iter().copied())
            .chain(self.sharing.get(&node).into_iter().flatten().copied())
            .collect();
        let runs = [
            self.by_body.get(&node).map(|r| (*r, "body-gone")),
            self.reserved.get(&node).map(|r| (*r, "thing-gone")),
        ]
        .into_iter()
        .flatten()
        .chain(seated.into_iter().map(|r| (r, "thing-gone")));
        for (run, how) in runs.collect::<Vec<_>>() {
            if let Some(fr) = self.runs.get_mut(&run) {
                // The thing is gone, so the body writes the ending; a seat of another thing (E14) gone leaves the
                // form's own thing and its link standing, so that ending unlinks it as any other does.
                if how == "thing-gone" && fr.node == node {
                    fr.node = fr.body;
                }
                if how == "body-gone" || fr.node == fr.body {
                    let held = fr.held.take();
                    let taken = std::mem::take(&mut fr.slots_held);
                    self.unreserve(run, held, &taken);
                }
            }
            self.finish(w, run, name(how), now);
        }
    }

    /// Writes the entry that ends run `o`: its reservation removed (when its link still stands) and its ending named,
    /// in the `souls` namespace when it has none (an entry's text is a namespaced name, or the entry is not read).
    fn write_end(&mut self, o: &Open, at: Micros, how: Name) {
        let how = match how.as_str().contains(':') {
            true => how,
            false => name(&format!("souls:{}", how.as_str())),
        };
        let changes = o
            .link
            .map(|link| ChangeRec {
                change: Change::Unlink { link },
                rest: Rest::new(),
            })
            .into_iter()
            .collect();
        let fields = BTreeMap::from([
            (1, Value::Uint(o.run)),
            (2, o.body.to_value()),
            (3, Value::Bytes(how.as_str().as_bytes().to_vec())),
        ]);
        self.out.push(entry(o, at, changes, name(ENDED), fields));
    }

    /// The log holds entry `e` (numbered): a form's effect is applied from now on, and its sequence is its receipt.
    /// Any other entry changes nothing here.
    pub fn logged(&mut self, e: &Effect) {
        self.over_logged(e);
        let Some(((id, n), digest, expiry)) = key_of(e) else {
            return;
        };
        self.pending.remove(&(id, n));
        let kept = self.applied.entry(id).or_insert_with(|| Kept {
            digest,
            expiry,
            entries: BTreeMap::new(),
        });
        kept.entries.entry(n).or_insert(e.envelope.sequence);
        self.expiring.insert((expiry, id));
    }

    /// #6929: what the log says of activities over, entry by entry, so a restart reads the same: a state change at a
    /// thing begins its activity anew (the stop's own `set` comes before its telling), and each [`OVER`] marks its
    /// thing over, with the roles it names and the body it was told at.
    fn over_logged(&mut self, e: &Effect) {
        for c in e.changes() {
            if let Change::Set { node, .. } | Change::Rows { node, .. } = c.change {
                self.over.remove(&node);
            }
        }
        for ev in e
            .events
            .iter()
            .flatten()
            .filter(|ev| ev.name.as_str() == OVER)
        {
            let (Some(Ok(thing)), Some(Value::Text(why))) =
                (ev.fields.get(&1).map(read_id), ev.fields.get(&2))
            else {
                continue;
            };
            let roles: Vec<Name> = match ev.fields.get(&4) {
                Some(Value::Array(a)) => a
                    .iter()
                    .filter_map(|v| match v {
                        Value::Text(t) => Some(t.clone()),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            };
            let o = self.over.entry(thing).or_default();
            o.why = Some(why.clone());
            o.roles = roles;
            if e.envelope.node != thing {
                o.told.insert(e.envelope.node);
            }
        }
    }

    /// #6929: why `body`'s new role link of type `ty` at `thing` joins an activity already over, if it does: the thing's
    /// activity is over, `ty` is one of its roles, `body` was not told, and a member told it was over still holds a
    /// role there (once every told member has left, a new link begins a new activity and is told nothing).
    fn joins_over(&self, tree: &Tree, thing: Id, body: Id, ty: &Name) -> Option<Name> {
        let o = self.over.get(&thing)?;
        let told_now = |b: Id| {
            self.out.iter().any(|x| {
                x.envelope.node == b
                    && x.events.iter().flatten().any(|ev| {
                        ev.name.as_str() == OVER && ev.fields.get(&1) == Some(&thing.to_value())
                    })
            })
        };
        if !o.roles.contains(ty) || o.told.contains(&body) || told_now(body) {
            return None;
        }
        let view = amounts::View {
            tree,
            out: &self.out,
        };
        links::holders(&view, thing, &o.roles)
            .iter()
            .any(|h| o.told.contains(h) || told_now(*h))
            .then(|| o.why.clone())
            .flatten()
    }

    /// Forgets the keys of intents whose expiry passed before `now`; a resend of one is refused `intent-expired`.
    pub fn forget(&mut self, now: Micros) {
        while let Some(&(at, id)) = self.expiring.first()
            && at < now
        {
            self.expiring.pop_first();
            if self.applied.get(&id).is_some_and(|k| k.expiry == at) {
                self.applied.remove(&id);
            }
        }
    }

    /// Hands an accepted form, bound into `steps` and `effects`, to a runner on `body` done at `node` for `intent`, and
    /// wakes it; the points it walks to are turned by the node's orientation in the tree ([`form_runner::turn`]). A
    /// resend of an intent whose effects are all in the log gets the first receipt, and one whose run is in progress
    /// joins it. Refused: `intent-expired` past the intent's expiry, `intent-key-reused` for an intent id
    /// seen with other contents, `form-running` while the body has a run of another actor in progress (its own Soul's
    /// run is left for the new one, #4187).
    #[allow(clippy::too_many_arguments)]
    pub fn start<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        body: Id,
        node: Id,
        intent: Intent,
        steps: Vec<Step>,
        effects: Vec<form_runner::Effect>,
        limits: Limits,
        now: Micros,
    ) -> Result<Asked, replica::effects::Refusal> {
        let uses_held = self.held_use.remove(&intent.id);
        let refuse = |name| {
            Err(replica::effects::Refusal {
                name,
                detail: replica::world_model::show(intent.id),
            })
        };
        if now > intent.expiry {
            return refuse("intent-expired");
        }
        if let Some(k) = self.applied.get(&intent.id) {
            if k.digest != intent.digest {
                return refuse("intent-key-reused");
            }
            if (0u64..)
                .zip(&effects)
                .all(|(n, _)| k.entries.contains_key(&n))
            {
                return Ok(Asked::Applied(Receipt {
                    intent: intent.id,
                    entries: k.entries.values().copied().collect(),
                }));
            }
        }
        if let Some(&run) = self.by_intent.get(&intent.id) {
            return match self.runs.get(&run) {
                Some(fr) if fr.intent.digest == intent.digest => Ok(Asked::Running(run)),
                _ => refuse("intent-key-reused"),
            };
        }
        self.open(
            w, body, node, intent, steps, effects, None, limits, now, None, uses_held,
        )
    }

    /// Hands a long form ([`bind_stages`]) to a runner on `body` done at `node` for `intent`, from the stage the
    /// thing's stage field names on the tree (0 when unset or past the last), and wakes it (F11). A resend joins the
    /// run in progress, or gets the first receipt once the last stage is in the log; after a run that stopped, it
    /// starts again from the thing. Refused as [`Forms::start`] is.
    #[allow(clippy::too_many_arguments)]
    pub fn start_stages<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        body: Id,
        node: Id,
        intent: Intent,
        stages: Stages,
        limits: Limits,
        now: Micros,
    ) -> Result<Asked, Refusal> {
        let uses_held = self.held_use.remove(&intent.id);
        let refuse = |name| {
            Err(Refusal {
                name,
                detail: show(intent.id),
            })
        };
        if now > intent.expiry {
            return refuse("intent-expired");
        }
        if let Some(&run) = self.by_intent.get(&intent.id) {
            return match self.runs.get(&run) {
                Some(fr) if fr.intent.digest == intent.digest => Ok(Asked::Running(run)),
                _ => refuse("intent-key-reused"),
            };
        }
        if let Some(k) = self.applied.get(&intent.id) {
            if k.digest != intent.digest {
                return refuse("intent-key-reused");
            }
            if k.entries.contains_key(&(stages.list.len() as u64 - 1)) {
                return Ok(Asked::Applied(Receipt {
                    intent: intent.id,
                    entries: k.entries.values().copied().collect(),
                }));
            }
        }
        let done = w
            .tree
            .handle(node)
            .and_then(|h| w.tree.node(h))
            .and_then(|n| match n.fields().get(&stages.field) {
                Some(Value::Uint(d)) => usize::try_from(*d).ok(),
                _ => None,
            })
            .filter(|d| *d < stages.list.len())
            .unwrap_or(0);
        let steps = stages.list[done].steps.clone();
        let long = Long {
            stages,
            at: done,
            limits,
        };
        self.open(
            w,
            body,
            node,
            intent,
            steps,
            Vec::new(),
            Some(long),
            limits,
            now,
            None,
            uses_held,
        )
    }

    /// The number of the stage in progress of `body`'s run, when it is a long form's.
    pub fn stage(&self, body: Id) -> Option<usize> {
        let run = self.by_body.get(&body)?;
        self.runs.get(run)?.long.as_ref().map(|l| l.at)
    }

    /// Opens a run once its intent is known to be new: refused `form-running` or `thing-reserved`, else reserved,
    /// started and woken. A Soul's new act preempts its own run in progress (#4187): once nothing else refuses it, the
    /// old run is left now, as a cancel leaves it (`left`, its move cut, its reservation freed), and the new one
    /// starts in the same instant. `form-running` stays for a run of another actor on the body.
    #[allow(clippy::too_many_arguments)]
    fn open<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        body: Id,
        node: Id,
        intent: Intent,
        steps: Vec<Step>,
        effects: Vec<form_runner::Effect>,
        long: Option<Long>,
        limits: Limits,
        now: Micros,
        given: Option<RunId>,
        uses_held: bool,
    ) -> Result<Asked, Refusal> {
        if let Some(p) = self.waiting.get(&body)
            && p.intent.id == intent.id
        {
            return Ok(Asked::Running(p.run));
        }
        let running = self.by_body.get(&body).copied();
        if let Some(old) = running
            && !(matches!(intent.actor, Actor::Soul(_))
                && self
                    .runs
                    .get(&old)
                    .is_some_and(|fr| fr.intent.actor == intent.actor))
        {
            return Err(replica::effects::Refusal {
                name: "form-running",
                detail: replica::world_model::show(body),
            });
        }
        // An act that waits behind its run's seat step (below) keeps its steps and effects as asked: it is turned and
        // fitted to the body's place once, when it starts and is opened again, never twice (nor its own seat's sit and
        // link dropped for a seat the run under way is leaving, #7193 review).
        // A run whose sit or rise a crossing body holds (P4e) has no move under way: it is left at once, below, and the
        // new act starts now, never queued behind a sit that would seat the body after its Soul asked otherwise.
        let asked = running
            .filter(|old| !self.seat_way.contains_key(old) && !self.rise_way.contains(old))
            .and_then(|old| self.runs.get(&old))
            .and_then(|fr| fr.runner.step())
            .is_some_and(posture)
            .then(|| (steps.clone(), effects.clone()));
        // A turned thing's points are walked to turned with it (C13, #3440).
        let mut steps = steps;
        if node != body
            && let Some(p) = w.tree.handle(node).and_then(|h| w.tree.node(h)?.place())
        {
            form_runner::turn(&mut steps, p.orientation)?;
        }
        // A move on the body itself (a wave, a stretch) is made where it stands: no approach walk to its own point,
        // which a seated body's legs would refuse (`resource-held`, #4143). So is a move on the thing whose seat or
        // standing slot the body is in (a motorboat's key from its helm, a phone box's door from inside it): its legs
        // are the seat's. The move's reach is the world's, from the seat to the point (worldd's `Sight::reach_in_slot`), so
        // a seat out of reach of the point is refused `out-of-reach` (0.135 E13).
        // A form that leaves the body in that slot (no rise or sit of its own, nor the rise the binding adds to a form
        // that moves the actor, `form_runner::rises_out`) is done from inside: its own walks to the thing's points are
        // dropped too (a phone box opened from inside, 0.135 E17), never walked by legs the slot holds.
        let in_its_slot = w.places.as_ref().and_then(|p| p.slots.held_by(body)) == Some(node);
        // A form that seats the actor in the very slot of the thing it already holds (a sleep asked by a Soul lying
        // in that bed, #7193) is done where it is: its sit is not made again, so nothing rises and its walk is dropped
        // below, and a link of the actor's own it already holds on the thing is kept, not made a second time.
        let held_slot = w
            .places
            .as_ref()
            .and_then(|p| p.slots.held_place(body))
            .filter(|p| p.thing == node)
            .map(|p| p.place.slot);
        // Only a form whose one posture step is that sit (a sleep, a lie), in the posture the body holds there: one
        // that rises and sits again (sit-ups on an exercise chair) keeps its steps, and is refused for its taken slot
        // as before; so is a sit asked by a body lying there, or a lie by one sitting (#7272), never answered done in
        // the posture it did not ask for.
        let stance = w.places.as_ref().and_then(|p| p.slots.stance(body));
        let at_own = held_slot.filter(|held| {
            let mut posture = steps
                .iter()
                .filter(|s| matches!(s, Step::Sit { .. } | Step::Rise | Step::Settle { .. }));
            matches!(
                (posture.next(), posture.next()),
                (Some(Step::Sit { slot, on: None, stand: false, lie }), None) if slot == held
                    && stance == Some(if *lie { crate::controller::Stance::Lie } else { crate::controller::Stance::Sit })
            )
        });
        // It holds that seat alone, as its sit would have, when the sit was all it took of the thing.
        let seat_only =
            at_own.is_some_and(|_| !slots_taken(node, &steps, &effects, long.is_some()).is_empty());
        let mut effects = effects;
        if let Some(held) = at_own {
            steps.retain(
                |s| !matches!(s, Step::Sit { slot, on: None, stand: false, .. } if *slot == held),
            );
            let soul = match intent.actor {
                Actor::Soul(s) => s,
                _ => body,
            };
            effects.retain(|e| match e {
                form_runner::Effect::Link {
                    ty,
                    soul: s,
                    next: None,
                    ..
                } => {
                    let end = if *s { soul } else { body };
                    !w.tree
                        .links_at(node)
                        .iter()
                        .any(|l| w.tree.ty(l) == ty && l.other == end)
                }
                _ => true,
            });
        }
        // #8530: a form that walks to a point of its own thing and makes a move there (a campfire's `light`: to its
        // `stand`, then a press at its logs), asked by a body seated in one of that thing's places that does not reach
        // the move's point from its seat (a log 2 m from the fire's middle), rises and walks to the point as written,
        // as a body seated elsewhere does: staying, it was refused `out-of-reach` from the seat with no way named.
        // Measured as the move measures itself from the seat; unknown, or a seat that moves (a boat's), stays.
        let rises_to_reach = in_its_slot
            && !steps
                .iter()
                .any(|s| matches!(s, Step::Rise | Step::Sit { .. } | Step::Settle { .. }))
            && w.places
                .as_ref()
                .and_then(|p| p.slots.held_by(body))
                .is_some_and(|s| !w.places.as_ref().is_some_and(|p| p.slots.moves(s)))
            && steps.windows(2).any(|pair| match pair {
                [
                    Step::WalkTo {
                        on: None,
                        approach: false,
                        ..
                    },
                    Step::Move {
                        name: mv,
                        at: Some(p),
                        on: None,
                        ..
                    },
                ] => w.library.iter().find(|m| m.name == *mv).is_some_and(|m| {
                    w.reach
                        .distance(body, &m.effector, None, node, p)
                        .is_some_and(|d| d > m.reach)
                }),
                _ => false,
            });
        let stays = in_its_slot
            && !rises_to_reach
            && !steps
                .iter()
                .any(|s| matches!(s, Step::Rise | Step::Sit { .. }));
        // A form that seats the actor in another place of the thing it already sits in, with no rise of its own (a
        // passenger's `ride` to the helm after its `board`, #7265), moves it over there from its seat (`Slots`): its
        // walks to the thing's points are dropped, never walked by legs the seat holds, and it never leaves the thing.
        // Only from a finished sit, never from a seat that moves with its cabin, and only in the posture it already
        // holds (a sit asked lying is not a move over, #7272): as `Slots` takes it.
        let seated_here = w
            .places
            .as_ref()
            .and_then(|p| Some((p.slots.seated_in(body)?, p.slots.stance(body)?)))
            .filter(|((thing, _), _)| *thing == node)
            .map(|((_, slot), stance)| (slot, stance));
        let moves_over = seated_here.is_some_and(|(held, stance)| {
            !steps.iter().any(|s| matches!(s, Step::Rise))
                && steps.iter().any(|s| match s {
                    Step::Sit {
                        slot,
                        lie,
                        stand,
                        on: None,
                    } => {
                        let asks = match (lie, stand) {
                            (true, _) => crate::controller::Stance::Lie,
                            (_, true) => crate::controller::Stance::Stand,
                            _ => crate::controller::Stance::Sit,
                        };
                        *slot != held && asks == stance
                    }
                    _ => false,
                })
        });
        if node == body || in_its_slot {
            steps.retain(|s| match s {
                Step::WalkTo {
                    on: None, approach, ..
                } => !*approach && !stays && !moves_over,
                // An approach to a thing argument (#6980) is the binding's, not the form's: dropped as the others.
                Step::WalkTo { approach, .. } => !*approach,
                _ => true,
            });
        }
        // An approach the binding put before a move at a point of the thing (`form_runner::approach`), or at a thing
        // argument (#6980), is not walked by a body that move already reaches from where it is, seated or standing
        // (#5796): it is dropped here, so a seated body is not stood up for it below. Measured as the move measures itself at its start (`Moves::start`): the
        // world's distance from the body to the point against the move's reach. Unknown is not near: the walk stays.
        // A form with a rise, a sit or a settle of its own moves the body and keeps its steps (a sit on the sofa asked
        // from a stool walks to the sofa, Eden indoor audit).
        if !steps
            .iter()
            .any(|s| matches!(s, Step::Rise | Step::Sit { .. } | Step::Settle { .. }))
            && let Some(k) = steps
                .iter()
                .position(|s| matches!(s, Step::WalkTo { approach: true, .. }))
            && let Some(Step::Move {
                name: mv,
                at: Some(p),
                on: None,
                ..
            }) = steps.get(k + 1)
            && let Some(m) = w.library.iter().find(|m| m.name == *mv)
            && w.reach
                .distance(body, &m.effector, None, node, p)
                .is_some_and(|d| d <= m.reach)
            // A round (#7374) holds the point itself: a thing's box within reach is not enough (a wide thing held at a
            // narrow point), so its approach stays unless the point is within reach.
            && (m.round.is_none()
                || w.reach.round(body, node, p).is_some_and(|(o, edge)| {
                    skills::round::flat(o) - edge <= m.reach
                }))
            // #8300: nor by one standing where a part its form turns would sweep: it walks clear first.
            && !w
                .reach
                .in_swing(body, node, &sets_of(&effects))
                .iter()
                .any(|(b, _)| *b == body)
        {
            steps.remove(k);
        }
        // A body held by a seat, a bed or a standing slot of another thing, asked to do a form here that walks (the
        // lamp across the room asked from the sofa, Eden indoor audit; a seated Soul's `take` of a book stack, trial
        // 0.137), first rises from that slot by the rise move (as a form that moves the actor does, `rises_out`), as a
        // person gets up to go: its legs are the slot's, so the walk was refused `resource-held`. Not from a thing that
        // moves (a ride, a boat): its seats are left by its own forms. Asked while a sit or rise is still under way, it
        // waits behind that run and is decided when it starts (#4187): after a sit it rises first, after a rise it
        // walks from where it stands. A form with a rise of its own keeps its steps. A sit, lie or settle of its own
        // does not free the legs before its walk: a sit on the café's sofa asked from a stool rises, walks and sits
        // (#6822). A walk the runner would skip (an approach to a hand step's thing already within reach, a cup by the
        // chair, #4086) needs no rise, so that take is made from the seat. Nor does a move the body reaches from its
        // seat: its approach was dropped above (#5796).
        let held_in = w.places.as_ref().and_then(|p| {
            p.slots
                .held_by(body)
                .filter(|s| *s != node && !p.slots.moves(*s))
        });
        let rises_elsewhere = node != body
            && !in_its_slot
            && held_in.is_some()
            && !steps.iter().any(|s| matches!(s, Step::Rise))
            && steps.iter().enumerate().any(|(k, s)| match s {
                Step::WalkTo { approach, .. } => {
                    !(*approach
                        && matches!(steps.get(k + 1), Some(Step::Hand))
                        && w.geometry.within_reach(body, node) == Some(true))
                }
                _ => false,
            });
        if rises_elsewhere || rises_to_reach {
            steps.insert(0, Step::Rise);
        }
        // A form that would rise the body out of a slot of the node and link it to the node, asked by an actor already
        // linked so (a stage's `step_up` by a Soul on it), is refused before any step, by R2's name: nothing rises or
        // walks for an act whose effect cannot be (0.135 E17). Only on that rise-first path: elsewhere the link effect
        // is as it was.
        let soul = match intent.actor {
            Actor::Soul(s) => s,
            _ => body,
        };
        // A take of a thing in another body's hand is refused before any step, naming the holder (#5275): nothing
        // walks or reaches for it. Where the thing is counts this tick's entries (a take earlier in the tick). Its
        // effect asks again at contact (`amounts`), as every take into a hand does.
        for e in &effects {
            if let form_runner::Effect::Take { what } = e {
                let thing = match what {
                    form_runner::Of::This => node,
                    form_runner::Of::Node(id) => *id,
                };
                let at = amounts::View {
                    tree: w.tree,
                    out: &self.out,
                }
                .at(thing);
                hands::not_held_by_another(w.controller, at, body, thing)?;
            }
        }
        let rises_first = (in_its_slot && !stays) || rises_elsewhere;
        let mut unlinked: Vec<&Name> = Vec::new();
        for e in effects.iter().filter(|_| rises_first) {
            if let form_runner::Effect::Unlink { ty, .. } = e {
                unlinked.push(ty);
            }
            if let form_runner::Effect::Link {
                ty,
                soul: s,
                next: None,
                ..
            } = e
                && !unlinked.contains(&ty)
            {
                let end = if *s { soul } else { body };
                if w.tree
                    .links_at(node)
                    .iter()
                    .any(|l| w.tree.ty(l) == ty && l.other == end)
                {
                    return Err(Refusal {
                        name: "already_linked",
                        detail: format!(
                            "{} is already a {} of {}",
                            show(end),
                            ty.as_str(),
                            show(node)
                        ),
                    });
                }
            }
        }
        // A form that only rises the actor out of its own slot of the thing and changes only the actor's own links (a
        // dancer's leave, a DJ's stop, #5873 review) holds at most that slot, never the whole thing: a member leaves
        // while others' turns run. Its own running turn is preempted as any is, below.
        // A leave (#7472): a run that starts with a rise out of a place the actor holds in the thing and hands the
        // actor `here` is always accepted. It holds only that place, whatever else it writes (a door it opens on its
        // way), and another run holding the thing whole does not refuse it. A form whose only steps are its own rises
        // carries its `here` in them (a piano's `stop`): it hands the actor out when it ends a role of the actor's own.
        // A leave of the actor's own role (#8306) is one also when the actor holds no place there (a DJ that went to
        // the floor and left it with the dancer's leave, its DJ's link kept): it has no place to hold, so it reserves
        // nothing, and nothing another run holds refuses it.
        let ends_role = effects
            .iter()
            .any(|e| matches!(e, form_runner::Effect::Unlink { all: false, .. }));
        let hands_out = long.is_none()
            && matches!(steps.first(), Some(Step::Rise))
            && (effects
                .iter()
                .any(|e| matches!(e, form_runner::Effect::Here))
                || (ends_role && steps.iter().all(|s| matches!(s, Step::Rise))));
        let leaves = hands_out
            && (ends_role
                || w.places
                    .as_ref()
                    .and_then(|p| p.slots.held_place(body))
                    .is_some_and(|p| p.thing == node));
        // A leave of a place alone (#7485): one that writes no link holds the actor by nothing but the place it hands
        // it out of. Asked by a body that holds no place of the thing, it has nothing to leave, and is refused by name
        // before it writes anything else (a door it opens on its way). A leave that also unlinks a role is its role's.
        if hands_out
            && !leaves
            && !effects.iter().any(|e| {
                matches!(
                    e,
                    form_runner::Effect::Link { .. } | form_runner::Effect::Unlink { .. }
                )
            })
        {
            // The Soul's own run on this thing (#7494): one still on its way into a place of it (a sit to come, the
            // body in none yet) is stopped, as a cancel stops it, and the leave is accepted with nothing more to do.
            let own = self
                .by_body
                .get(&body)
                .and_then(|r| Some((*r, self.runs.get(r)?)))
                .filter(|(_, fr)| fr.node == node && fr.intent.actor == intent.actor);
            if let Some((_, fr)) = own
                && fr
                    .runner
                    .ahead()
                    .iter()
                    .any(|s| matches!(s, Step::Sit { on: None, .. }))
            {
                self.leave(w, body, None, now)?;
                return Ok(Asked::Applied(Receipt {
                    intent: intent.id,
                    entries: Vec::new(),
                }));
            }
            let next = if own.is_some() {
                "cancel the act under way on it"
            } else {
                "go into one of its places first"
            };
            return Err(Refusal {
                name: NOT_IN_PLACE,
                detail: format!(
                    "{} holds no place of {}; next: {next}",
                    show(body),
                    show(node)
                ),
            });
        }
        let own_slot = match leaves || rise_out_only(&steps, &effects, long.is_some()) {
            true => Some(
                w.places
                    .as_ref()
                    .and_then(|p| p.slots.held_place(body))
                    .filter(|p| p.thing == node)
                    .map(|p| (node, p.place.slot)),
            ),
            // #8301: a member's moves at its own place (a diner eating from its bowl) change nothing of the thing and
            // reserve none of it: the place is the body's already, so each member's run goes at once, and a form that
            // changes the thing (the bread passed) is not kept waiting on them.
            false if moves_only(&steps, &effects, long.is_some()) && held_slot.is_some() => {
                Some(None)
            }
            false => at_own.filter(|_| seat_only).map(|held| Some((node, held))),
        };
        let reserves = node != body
            && !self.shared.contains(&node)
            && !only_there(&steps, &effects, long.is_some())
            && own_slot != Some(None);
        // A form that only takes seats reserves those seats, not its whole thing (#4575): two Souls sit on one bench
        // at once, while a form that moves, carries or changes the thing holds all of it.
        let taken = match (reserves, own_slot) {
            (true, Some(Some(slot))) => vec![slot],
            (true, _) => slots_taken(node, &steps, &effects, long.is_some()),
            (false, _) => Vec::new(),
        };
        let reserved = |thing: Id, holder: Id| Refusal {
            name: "thing-reserved",
            detail: format!(
                "{} is held by {}; next: wait until it is free, then ask again",
                show(thing),
                show(holder)
            ),
        };
        // The body's own run, which this act preempts, holds nothing against it.
        let whole_holder = |forms: &Forms, thing: Id| {
            forms
                .reserved
                .get(&thing)
                .or_else(|| forms.pending_holder(thing))
                .and_then(|r| forms.runs.get(r))
                .map(|fr| fr.body)
                .filter(|h| *h != body)
        };
        if reserves
            && !leaves
            && taken.is_empty()
            && let Some(holder) =
                whole_holder(self, node).or_else(|| self.other_seat_holder(node, body))
        {
            return Err(reserved(node, holder));
        }
        // A seat run's own thing, held whole by another run (a lecture's `finish` under way), refuses it too.
        if !taken.is_empty()
            && !leaves
            && let Some(holder) = whole_holder(self, node)
        {
            return Err(reserved(node, holder));
        }
        // A leave holds only the place it frees: nothing another run holds or is on its way to refuses it, neither the
        // thing whole nor that place (#7472).
        for &(thing, slot) in taken.iter().filter(|_| !leaves) {
            if let Some(holder) = whole_holder(self, thing) {
                return Err(reserved(thing, holder));
            }
            // A seat is taken once another run reserves each of its places (one, or a slot's `most`, E16): the
            // second Soul racing for one seat is refused here, by the seat's own name, and stands where it stood. A
            // seat a body already sits in is the sit step's to refuse, as before.
            let most = w
                .places
                .as_ref()
                .and_then(|p| p.slots.place_in(thing, slot))
                .map_or(1, |p| usize::try_from(p.most()).unwrap_or(usize::MAX));
            let mut taken: BTreeSet<Id> = self.seat_holders(thing, slot).into_iter().collect();
            taken.remove(&body);
            if taken.len() >= most {
                return Err(Refusal {
                    name: "place-taken",
                    detail: format!(
                        "slot {slot} of {} is taken by {}; next: ask for another place, or wait until it is free",
                        show(thing),
                        taken
                            .iter()
                            .map(|b| show(*b))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                });
            }
        }
        if let Some(old) = running {
            // A seat taken or left, or a ground posture, runs to its end first, as a cancel lets it: the body is never
            // left half seated nor moved off a legal path. The new act waits, numbered now, and starts as the old run
            // is left after that step (`wake`); a later act takes its place, and the one it replaces ends `left`.
            if let Some((steps, effects)) = asked {
                self.last += 1;
                let run = self.last;
                let waiting = Waiting {
                    run,
                    node,
                    intent,
                    steps,
                    effects,
                    long,
                    limits,
                    uses_held,
                };
                if let Some(p) = self.waiting.insert(body, waiting) {
                    self.ended.push(Ended {
                        run: p.run,
                        body,
                        at: now,
                        how: name("left"),
                        why: None,
                    });
                }
                return Ok(Asked::Started(run));
            }
            self.finish(w, old, name("left"), now);
        }
        let link = match reserves {
            true => Some(w.mint.mint().map_err(|e| Refusal {
                name: "id-counter-exhausted",
                detail: e.to_string(),
            })?),
            false => None,
        };
        let run = given.unwrap_or_else(|| {
            self.last += 1;
            self.last
        });
        let open = Open {
            run,
            body,
            node,
            intent: intent.id,
            actor: intent.actor,
            link,
        };
        let changes = link
            .map(|link| ChangeRec {
                change: Change::Link {
                    link,
                    ty: name(RESERVES),
                    ends: [body, node],
                    owner: End::Second,
                    audience: Audience::Everyone,
                },
                rest: Rest::new(),
            })
            .into_iter()
            .collect();
        let fields = BTreeMap::from([(1, Value::Uint(run)), (2, body.to_value())]);
        self.out
            .push(entry(&open, now, changes, name(STARTED), fields));
        if link.is_some() && taken.is_empty() {
            self.reserved.insert(node, run);
        }
        for key in &taken {
            self.slot_runs.entry(*key).or_default().insert(run);
        }
        if link.is_some() && !taken.is_empty() {
            self.sharing.entry(node).or_default().insert(run);
        }
        // The kinds a short form makes where the body stands (#6520), pinned as their creates are: the runner asks
        // the world for their places when its steps are done, and waits for them under a move's deadline.
        let here: Vec<Name> = if long.is_some() {
            Vec::new()
        } else {
            effects
                .iter()
                .filter_map(|e| {
                    let made = pin_made(self.header.as_ref(), e);
                    match made.as_ref().unwrap_or(e) {
                        form_runner::Effect::Make {
                            kind,
                            into: form_runner::Place::Here,
                            ..
                        } => Some(kind.clone()),
                        _ => None,
                    }
                })
                .collect()
        };
        let placing = if here.is_empty() { 0 } else { limits.step_move };
        let due = now.saturating_add(span(&steps, &limits).saturating_add(placing));
        let mut runner = Runner::new(steps, node, limits);
        runner.makes(here);
        runner.puts(&effects);
        let kinds = amounts::kinds_named(w.tree, node, &effects);
        self.runs.insert(
            run,
            FormRun {
                body,
                node,
                intent,
                kinds,
                effects,
                runner,
                walk: None,
                mv: None,
                afar: None,
                held: link.map(|l| (node, l)),
                slots_held: taken,
                long,
                due,
                uses_held,
                round: None,
                rounding: false,
                round_held: None,
            },
        );
        self.by_body.insert(body, run);
        self.by_intent.insert(intent.id, run);
        self.wake(w, run, Woke::Start, now);
        Ok(Asked::Started(run))
    }

    /// A Soul's act on `node`, at commit: form `form` of the thing's kind `entry` (a `souls-entry/1` entry) is bound,
    /// who may is checked on the tree as it stands ([`may`], with `audiences` the members of each audience and `names`
    /// the directory's names), and the run starts ([`Forms::start`]). A resend of an intent already accepted is not
    /// checked again. Refused: the binder's refusals, `not-permitted` naming who may, and [`Forms::start`]'s.
    #[allow(clippy::too_many_arguments)]
    pub fn commit<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        audiences: &BTreeMap<Id, BTreeSet<Id>>,
        names: &dyn Fn(Id) -> Option<String>,
        body: Id,
        node: Id,
        entry: &replica::rules::json::Value,
        form: &str,
        intent: Intent,
        limits: Limits,
        now: Micros,
    ) -> Result<Asked, Refusal> {
        let args = form_runner::Args::new();
        // No argument binds no thing to put or take: no grips to read.
        self.commit_with(
            w,
            audiences,
            names,
            body,
            node,
            entry,
            form,
            &args,
            None,
            &|_| Vec::new(),
            intent,
            limits,
            now,
        )
    }

    /// [`Forms::commit`] with the act's arguments `args` (F14, #3384), bound into the form's steps and effects
    /// ([`form_runner::bind_with`], [`form_runner::bind_effects_args`]). Refused as [`Forms::commit`] is, and
    /// `arg-missing` for an argument the form uses and the act does not give. `toward` is the thing argument a move is
    /// at or toward, as [`crate::reach::targets`] returns it: the approach to that move walks to it (#6980). `grips`
    /// are the grips of the things it puts or takes, read where their kinds are (#8567,
    /// [`crate::slots::hand_places::Grips`]).
    #[allow(clippy::too_many_arguments)]
    pub fn commit_with<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        audiences: &BTreeMap<Id, BTreeSet<Id>>,
        names: &dyn Fn(Id) -> Option<String>,
        body: Id,
        node: Id,
        entry: &replica::rules::json::Value,
        form: &str,
        args: &form_runner::Args,
        toward: Option<Id>,
        grips: crate::slots::hand_places::Grips<'_>,
        intent: Intent,
        limits: Limits,
        now: Micros,
    ) -> Result<Asked, Refusal> {
        // A long form (F11) binds as its stages; any other as its steps and effects.
        let bound = match bind_stages(entry, form)? {
            Some(stages) => Err(stages),
            None => {
                let mut steps = form_runner::bind_with(entry, form, args)?;
                if let Some(t) = toward {
                    crate::reach::approach_argument(&mut steps, t);
                }
                Self::to_role_place(w, body, node, entry, form, &mut steps);
                let effects = form_runner::bind_effects_args(entry, form, args)?;
                // #8375: a put or take walks to the stand point that reaches its place.
                let build = w
                    .controller
                    .build(body)
                    .unwrap_or(crate::slots::STANDARD_BUILD);
                crate::slots::hand_places::aim_walk(
                    w.tree, node, entry, &effects, grips, build, &mut steps,
                )?;
                Ok((steps, effects))
            }
        };
        let known =
            self.by_intent.contains_key(&intent.id) || self.applied.contains_key(&intent.id);
        if !known {
            self.may_or_linking(w.tree, audiences, names, body, node, entry, form)?;
            other_slots(w, &self.slots_of, body, entry, form, args)?;
        }
        self.needs_held(intent.id, entry, form);
        match bound {
            Ok((steps, effects)) => self.start(w, body, node, intent, steps, effects, limits, now),
            Err(stages) => self.start_stages(w, body, node, intent, stages, limits, now),
        }
    }

    /// #7914: a role's join done from beyond the role's reach ([`form_runner::role_reach`]: a member who stays where it
    /// is, near the thing) first walks `body` to the thing ([`form_runner::to_role_place`]), as the act starts, so it is a member
    /// only once it is there; a body seated elsewhere rises first, as for any walk. A body within that reach, seated or
    /// standing, is not moved. Measured as a move measures its reach (`Reach::distance`, from the body where it stands
    /// or sits to the thing); unknown is not near.
    #[allow(clippy::too_many_arguments)]
    pub fn to_role_place<G: Geometry, R: Reach>(
        w: &World<'_, G, R>,
        body: Id,
        node: Id,
        entry: &replica::rules::json::Value,
        form: &str,
        steps: &mut Vec<Step>,
    ) {
        let Some(within) = form_runner::role_reach(entry, form) else {
            return;
        };
        let near = w
            .reach
            .distance(
                body,
                &replica::moves::Effector::Body,
                None,
                node,
                &name(form_runner::TO_THING),
            )
            .is_some_and(|d| d <= within);
        if near {
            return;
        }
        // A thing standing on another (a bottle on a table) is walked to by what it stands on, the thing on the floor
        // under it: a walk is planned on a floor, and from that thing's outline.
        let floors = w.places.as_ref().and_then(|p| {
            p.floors.for_build(
                w.controller
                    .build(body)
                    .unwrap_or(crate::slots::STANDARD_BUILD),
            )
        });
        let parent = |n: Id| w.tree.handle(n).and_then(|h| w.tree.node(h)?.parent());
        let mut on = node;
        while let (Some(f), Some(up)) = (floors, parent(on))
            && !f.contains_key(&up)
            && parent(up).is_some()
        {
            on = up;
        }
        form_runner::to_role_place(steps, (on != node).then_some(on));
    }

    /// #5608: marks act `intent` as one whose form `form` of `entry` needs a thing in the actor's hand (a `hand` need
    /// that `holds` a kind, or `held_by_actor`), before [`Forms::start`]: its run's moves use what that hand holds and
    /// are given no empty hand. The run takes the mark as it opens; a start that does not open drops it.
    pub fn needs_held(&mut self, intent: Id, entry: &replica::rules::json::Value, form: &str) {
        let needs = entry
            .get("forms")
            .and_then(|f| f.get(form))
            .and_then(|f| f.get("needs"))
            .and_then(replica::rules::json::Value::arr)
            .unwrap_or(&[]);
        let held =
            needs.iter().any(
                |n| match n.get("need").and_then(replica::rules::json::Value::str) {
                    Some("hand") => n.get("holds").is_some(),
                    Some("held_by_actor") => true,
                    _ => false,
                },
            );
        if held {
            self.held_use.insert(intent);
        }
    }

    /// [`other_slots`] for a caller that binds the arguments itself and starts with [`Forms::start`] (worldd's acts,
    /// E14b): each slot argument on another thing is refused by name as [`Forms::commit`] refuses it.
    pub fn other_slots<G: Geometry, R: Reach>(
        &self,
        w: &World<'_, G, R>,
        body: Id,
        entry: &replica::rules::json::Value,
        form: &str,
        args: &form_runner::Args,
    ) -> Result<(), Refusal> {
        other_slots(w, &self.slots_of, body, entry, form, args)
    }

    /// The amount fields of every kind loaded ([`Forms::kinds`]), which a leave the world writes for a Soul reads
    /// ([`leave_links`], #8854).
    pub fn amounts(&self) -> &amounts::Limits {
        &self.limits
    }

    /// The amount fields of `kinds` (K3's, with their least and capacity), which F4's transfers read, and every
    /// state field, which a made thing's fields are read against (#4104). Called after [`Forms::new`] or
    /// [`Forms::recover`], and again when kinds load.
    pub fn kinds(&mut self, kinds: &replica::kinds::Kinds) {
        self.limits = amounts::limits(kinds);
        self.defs = amounts::defs(kinds);
        self.hand_rules = replica::tree::Rules {
            kinds: kinds.admits(),
            ..Default::default()
        };
        self.postures = kinds
            .admits()
            .keys()
            .filter_map(|k| kinds.get(k))
            .filter_map(|def| {
                let (n, _) = def.state.iter().find(|(_, f)| f.name.as_str() == POSTURE)?;
                Some((def.name.as_str().to_owned(), *n))
            })
            .collect();
        self.slots_of = kinds
            .admits()
            .keys()
            .filter_map(|k| kinds.get(k))
            .map(|def| {
                (
                    def.name.as_str().to_owned(),
                    def.slots.keys().copied().collect(),
                )
            })
            .collect();
    }

    /// A seat a thing's form took or left (its sit or lie, or its rise, ended `done`) is written on the body's
    /// `posture` field, when its kind has one: the slot's `sit` or `lie`, or `stand`. A body's own form writes its
    /// posture in its own effects, so nothing is written for it here.
    fn seat_posture(&mut self, tree: &Tree, run: RunId, at: Micros) {
        let Some(fr) = self.runs.get(&run) else {
            return;
        };
        if fr.node == fr.body {
            return;
        }
        let to = match fr.runner.step() {
            Some(Step::Sit {
                lie, stand: false, ..
            }) => {
                if *lie {
                    "lie"
                } else {
                    "sit"
                }
            }
            Some(Step::Rise) => "stand",
            _ => return,
        };
        let kind = tree
            .handle(fr.body)
            .and_then(|h| tree.node(h))
            .map(|n| n.kind().as_str().to_owned());
        let Some(&field) = kind.as_deref().and_then(|k| self.postures.get(k)) else {
            return;
        };
        self.out.push(Effect {
            envelope: Envelope {
                sequence: 0,
                at,
                cause: Cause::Intent(fr.intent.id),
                actor: fr.intent.actor,
                audience: Audience::Everyone,
                node: fr.body,
            },
            body: Body::Changes(vec![ChangeRec {
                change: Change::Set {
                    node: fr.body,
                    field,
                    to: Value::Text(name(to)),
                    by: None,
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        });
    }

    /// The zone's header, which B4's transfer (a take or a put) writes under.
    pub fn zone(&mut self, header: Header) {
        self.header = Some(header);
    }

    /// The world's stocked containers (#4837, [`stock`]): a `create` of a stock's kind at one of them gives the made
    /// thing the fields of the row at the top of its pile. Called after [`Forms::new`] or [`Forms::recover`].
    pub fn stocks(&mut self, stocks: std::sync::Arc<Stocks>) {
        self.stocks = stocks;
    }

    /// Every kind's timed fields' defaults (#6371, [`crate::timed::defaults_of`]): a `create` sets each on the made
    /// thing at its tick, so none counts from world time zero. Called after [`Forms::new`] or [`Forms::recover`].
    pub fn timed(&mut self, timed: std::sync::Arc<crate::timed::Defaults>) {
        self.timed = timed;
    }

    /// #8297: every thing a run has in use, for what the world itself writes (no run is its own).
    pub fn in_use(&self) -> Vec<Id> {
        self.in_use_but(None)
    }

    /// Every thing a run but `run` has in use. A thing another run holds a seat of, or holds shared as its seat run's
    /// own (#4575), is in use as one it holds whole is.
    fn in_use_but(&self, run: Option<RunId>) -> Vec<Id> {
        self.reserved
            .iter()
            .filter(|(_, r)| Some(**r) != run)
            .map(|(t, _)| *t)
            .chain(
                self.slot_runs
                    .iter()
                    .filter(|(_, rs)| rs.iter().any(|r| Some(*r) != run))
                    .map(|((t, _), _)| *t),
            )
            .chain(
                self.sharing
                    .iter()
                    .filter(|(_, rs)| rs.iter().any(|r| Some(*r) != run))
                    .map(|(t, _)| *t),
            )
            .chain(
                self.committing
                    .iter()
                    .filter(|(r, _)| Some(**r) != run)
                    .flat_map(|(_, held)| held.moved.iter().copied()),
            )
            .collect()
    }

    /// Writes run `run`'s effects at `at`, but no key already written or waiting to be. Each effect's entries, worked
    /// out against the tree and what is already in [`Forms::out`], go in order, the first carrying its key; they are
    /// one part. All of the run's effects or none: a refusal takes back what this call wrote and is returned.
    #[allow(clippy::too_many_arguments)]
    fn emit(
        &mut self,
        tree: &Tree,
        controller: &Controller,
        mint: &mut Minter,
        within_reach: &dyn Fn(Id) -> Option<Result<(), String>>,
        body_place: &dyn Fn(Id, u64) -> bool,
        used: &dyn Fn(&Controller) -> Vec<(Id, Id)>,
        pick: &dyn Fn(&form_runner::Effect) -> bool,
        run: RunId,
        at: Micros,
    ) -> Result<(), Refusal> {
        let Some(fr) = self.runs.get(&run) else {
            return Ok(());
        };
        let id = fr.intent.id;
        let hands: Vec<u64> = controller
            .claims(fr.body)
            .map(|b| hands(b.family()).iter().map(|h| h.slot).collect())
            .unwrap_or_default();
        let reserved = self.in_use_but(Some(run));
        // #8725: the things whose places bodies use, none taken or put from under its body.
        let used = used(controller);
        let (len, mut keys) = (self.out.len(), Vec::new());
        // The places the world planned for the things made where the body stands (#6520), in the effects' order.
        let mut places = self
            .runs
            .get_mut(&run)
            .map(|fr| fr.runner.take_places())
            .unwrap_or_default()
            .into_iter();
        let Some(fr) = self.runs.get(&run) else {
            return Ok(());
        };
        for (n, e) in (0u64..).zip(&fr.effects) {
            // Each make here takes its own place, in the effects' order, whether or not it is written now.
            let place = match e {
                form_runner::Effect::Make {
                    into: form_runner::Place::Here,
                    ..
                } => places.next(),
                _ => None,
            };
            let done = self
                .applied
                .get(&id)
                .is_some_and(|k| k.entries.contains_key(&n));
            if done || self.pending.contains(&(id, n)) || !pick(e) {
                continue;
            }
            let cx = amounts::Cx {
                view: amounts::View {
                    tree,
                    out: &self.out,
                },
                limits: &self.limits,
                defs: &self.defs,
                header: self.header.as_ref(),
                body: fr.body,
                soul: match fr.intent.actor {
                    Actor::Soul(s) => s,
                    _ => fr.body,
                },
                hands: &hands,
                controller,
                node: fr.node,
                reserved: &reserved,
                used: &used,
                now: at,
                stocks: &self.stocks,
                timed: &self.timed,
                within_reach,
                body_place,
                kinds: &fr.kinds,
            };
            // #6929: an activity over is told to each member at its own node, the effect's key on the first.
            if let form_runner::Effect::End { why, roles } = e {
                let view = amounts::View {
                    tree,
                    out: &self.out,
                };
                // Every holder of a role, then every body whose run at the thing will link it to one (a dancer still
                // walking to its place or dancing its turn), by run.
                let mut members = links::holders(&view, fr.node, roles);
                for r in self.runs.values().filter(|r| {
                    r.node == fr.node
                        && r.effects.iter().any(|x| {
                            matches!(x, form_runner::Effect::Link { ty, .. } if roles.contains(ty))
                        })
                }) {
                    if !members.contains(&r.body) {
                        members.push(r.body);
                    }
                }
                let told = over(tree, &members, fr.node, why, roles);
                keys.push((id, n));
                for (i, (node, audience, ev)) in told.into_iter().enumerate() {
                    let key = (i == 0).then(|| Event {
                        name: name(KEY),
                        fields: BTreeMap::from([
                            (1, Value::Uint(n)),
                            (2, int(fr.intent.expiry)),
                            (3, Value::Bytes(fr.intent.digest.to_vec())),
                        ]),
                        changes: Vec::new(),
                        rest: Rest::new(),
                    });
                    self.out.push(Effect {
                        envelope: Envelope {
                            sequence: 0,
                            at,
                            cause: Cause::Intent(id),
                            actor: fr.intent.actor,
                            audience,
                            node,
                        },
                        body: Body::Changes(Vec::new()),
                        events: Some(key.into_iter().chain(ev).collect()),
                        rest: Rest::new(),
                    });
                }
                continue;
            }
            // #6929: a role link written at a thing whose activity is over, while a member told so still holds a
            // role there: its body is told too, at once, after the link.
            let late = match e {
                form_runner::Effect::Link { ty, .. } => self.joins_over(tree, fr.node, fr.body, ty),
                _ => None,
            };
            let made = pin_made(self.header.as_ref(), e);
            let e = made.as_ref().unwrap_or(e);
            let worked = match e {
                form_runner::Effect::Make {
                    kind,
                    into: form_runner::Place::Here,
                    set,
                } => match place {
                    Some(place) => cx.made_here(kind, set, place),
                    None => Err(Refusal {
                        name: "effect-not-built",
                        detail: format!("no place planned for {}", kind.as_str()),
                    }),
                },
                _ => cx.entries(mint, e),
            };
            let entries = match worked {
                Ok(x) => x,
                Err(r) => {
                    self.out.truncate(len);
                    return Err(r);
                }
            };
            keys.push((id, n));
            for (i, (node, audience, body)) in entries.into_iter().enumerate() {
                let key = (i == 0).then(|| Event {
                    name: name(KEY),
                    fields: BTreeMap::from([
                        (1, Value::Uint(n)),
                        (2, int(fr.intent.expiry)),
                        (3, Value::Bytes(fr.intent.digest.to_vec())),
                    ]),
                    changes: match &body {
                        Body::Changes(c) => (0..c.len() as u64).collect(),
                        _ => Vec::new(),
                    },
                    rest: Rest::new(),
                });
                self.out.push(Effect {
                    envelope: Envelope {
                        sequence: 0,
                        at,
                        cause: Cause::Intent(id),
                        actor: fr.intent.actor,
                        audience,
                        node,
                    },
                    body,
                    events: key.map(|k| vec![k]),
                    rest: Rest::new(),
                });
            }
            if let (Some(why), form_runner::Effect::Link { .. }) = (late, e) {
                let roles = self
                    .over
                    .get(&fr.node)
                    .map(|o| o.roles.clone())
                    .unwrap_or_default();
                for (node, audience, ev) in over(tree, &[fr.body], fr.node, &why, &roles) {
                    self.out.push(Effect {
                        envelope: Envelope {
                            sequence: 0,
                            at,
                            cause: Cause::Intent(id),
                            actor: fr.intent.actor,
                            audience,
                            node,
                        },
                        body: Body::Changes(Vec::new()),
                        events: ev.map(|ev| vec![ev]),
                        rest: Rest::new(),
                    });
                }
            }
        }
        self.pending.extend(keys);
        Ok(())
    }

    /// Whether this intent still waits at its effect boundary; a leave or replacement cancels that wait.
    pub fn committing(&self, intent: Id) -> bool {
        self.by_intent
            .get(&intent)
            .is_some_and(|r| self.committing.contains_key(r))
    }

    /// Resume only after the host committed all effects and their prepared maps, or end by its refusal.
    pub fn committed<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        intent: Id,
        result: Result<(), Refusal>,
        now: Micros,
    ) {
        let Some(&run) = self.by_intent.get(&intent) else {
            return;
        };
        let Some(held) = self.committing.remove(&run) else {
            return;
        };
        if let Err(r) = result {
            self.end_refused(w, run, r, now);
            return;
        }
        self.handle(w, run, held.next, now);
        for why in held.wakes {
            self.wake(w, run, why, now);
        }
    }

    fn wake<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        run: RunId,
        why: Woke,
        now: Micros,
    ) {
        if let Some(held) = self.committing.get_mut(&run) {
            held.wakes.push(why);
            return;
        }
        let emitted = self.out.len();
        let Some(fr) = self.runs.get_mut(&run) else {
            return;
        };
        let mut staged = Staged::default();
        // The runner drives nothing: it is lent the host under no driver.
        let next = lend(
            w.tree,
            w.geometry,
            now,
            w.seed,
            w.mint,
            (fr.body, 0),
            &mut staged,
            |h| fr.runner.wake(h, why),
        );
        let effect = match fr.runner.take_effect() {
            // #8300: checked again as the effects commit, a part turning as they land (a door's leaf, once its open's
            // swing is played): a body that came into its sweep while the move played stops it as one there at the
            // move's start does, and the thing stays as it was.
            true => match swing_refusal(w, fr.body, fr.node, &sets_of(&fr.effects)) {
                Some(r) => Err(r),
                None => {
                    let (geometry, body) = (w.geometry, fr.body);
                    let within = move |thing: Id| in_hand(geometry, body, thing);
                    // #7898: the seats the world holds, which no thing is put or made into
                    let slots = w.places.as_ref().map(|p| &*p.slots);
                    let body_place = move |thing: Id, slot: u64| {
                        slots.is_some_and(|s| s.place_in(thing, slot).is_some())
                    };
                    let used = move |c: &Controller| slots.map(|s| s.in_use(c)).unwrap_or_default();
                    self.emit(
                        w.tree,
                        w.controller,
                        w.mint,
                        &within,
                        &body_place,
                        &used,
                        &|_| true,
                        run,
                        now,
                    )
                }
            },
            false => Ok(()),
        };
        for t in &staged.timers {
            self.by_timer.insert(t.id, run);
        }
        for (_, id) in &staged.cleared {
            self.by_timer.remove(id);
        }
        if !w.due.apply(&staged).is_empty() {
            return self.finish(w, run, name("timer-refused"), now);
        }
        if let Err(r) = effect {
            return self.end_refused(w, run, r, now);
        }
        if self.defer_solids && crate::ground::moves_solid(w.tree, &self.out[emitted..]) {
            let intent = self.runs[&run].intent.id;
            let effects = self.out.split_off(emitted);
            let moved = effects
                .iter()
                .flat_map(|e| match &e.body {
                    Body::Changes(changes) => changes
                        .iter()
                        .filter_map(|c| match c.change {
                            Change::Remove { node } | Change::Reparent { node, .. } => Some(node),
                            _ => None,
                        })
                        .collect::<Vec<_>>(),
                    Body::Transfer(replica::effects::TransferRec::Leave { node, .. }) => {
                        vec![*node]
                    }
                    _ => Vec::new(),
                })
                .collect();
            self.map_effects.push((intent, effects));
            self.committing.insert(
                run,
                Committing {
                    moved,
                    next,
                    wakes: Vec::new(),
                },
            );
            return;
        }
        // A run a new act waits on is left once its posture step is done (#4187).
        if !matches!(next, Next::End(_))
            && let Some(fr) = self.runs.get(&run)
            && self.waiting.contains_key(&fr.body)
            && !fr.runner.step().is_some_and(posture)
        {
            return self.finish(w, run, name("left"), now);
        }
        self.handle(w, run, next, now);
    }

    /// The world refused run `run`'s step as it started it (a move out of reach, a seat taken): the run is woken by
    /// the refusal's name, and an end by that name in this wake keeps its words for the act's answer.
    fn refused<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        run: RunId,
        r: Refusal,
        now: Micros,
    ) {
        self.woken_by(w, run, r, now, Woke::Moved);
    }

    /// Run `run` is woken by the world's refusal `r` as `woke` (a move refused, a walk whose legs are held by another
    /// run, #7192): an end by that name in this wake keeps the refusal's words for the act's answer.
    fn woken_by<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        run: RunId,
        r: Refusal,
        now: Micros,
        woke: fn(Name) -> Woke,
    ) {
        let how = name(r.name);
        self.refusal = Some((run, how.clone(), r.detail));
        self.wake(w, run, woke(how), now);
        self.refusal = None;
    }

    /// Run `run` ends by the world's refusal `r` (its effect refused, its walk's legs held by another run), its words
    /// kept for the act's answer (#7192).
    fn end_refused<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        run: RunId,
        r: Refusal,
        now: Micros,
    ) {
        let how = name(r.name);
        self.refusal = Some((run, how.clone(), r.detail));
        self.finish(w, run, how, now);
        self.refusal = None;
    }

    fn handle<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        run: RunId,
        next: Next,
        now: Micros,
    ) {
        let Some(fr) = self.runs.get_mut(&run) else {
            return;
        };
        let body = fr.body;
        let long = fr.long.is_some();
        // The route claim a plan was awaited with (`Next::Planning`) belongs to the walk: a step that is not a walk
        // (an approach with no way goes straight to its move) gives it back, so a Soul's own walk during that move
        // leaves the run at the move's phase end, as rule 10 says, and a move that moves the body is not its own rival
        // (S11 review).
        if !matches!(next, Next::Walk(_) | Next::Planning | Next::Sleep)
            && !self.walks.iter().any(|r| r.body == body)
            && let Some(d) = fr.walk.take()
        {
            let _ = w.controller.release(body, d);
        }
        match next {
            Next::Sleep => {}
            Next::Planning => {
                // Claim the same walk resources at the original step start. An older walk is cancelled/neutralized
                // now, so it cannot keep moving the sampled body while this form awaits its plan.
                if fr.walk.is_none() {
                    match w
                        .controller
                        .claim(body, &skills::route::Route::sent(0, 0).shape())
                    {
                        Ok(driver) => fr.walk = Some(driver),
                        Err(r) => return self.end_refused(w, run, r, now),
                    }
                }
                self.planning.insert(run);
            }
            Next::End(how) if long && how.as_str() == "done" => self.stage_done(w, run, now),
            Next::End(how) => self.finish(w, run, how, now),
            Next::Walk(skill) => match fr
                .walk
                .take()
                .map_or_else(|| w.controller.claim(body, &skill.shape()), Ok)
            {
                Ok(driver) => {
                    fr.walk = Some(driver);
                    self.marks.push(WalkMarks::Began(body));
                    self.walks.push(Run {
                        body,
                        driver,
                        skill,
                    });
                }
                Err(r) => self.woken_by(w, run, r, now, |n| Woke::Walked(Progress::Failed(n))),
            },
            // A standing slot (C33, #3598) is taken by the same hand-off on the body's feet: B2's rise move (the body
            // stays upright; its contact hands it into the slot) held in the standing stance.
            Next::Sit {
                node,
                slot,
                lie,
                stand,
            } => {
                let mv = name(match (stand, lie) {
                    (true, _) => "souls:rise",
                    (false, true) => "souls:lie",
                    (false, false) => "souls:sit",
                });
                let (Some(found), Some(places)) =
                    (w.library.iter().find(|m| m.name == mv), w.places.as_mut())
                else {
                    return self.wake(w, run, Woke::Moved(name("place-unknown")), now);
                };
                let place = places.slots.place_in(node, slot);
                if place.is_none() {
                    return self.wake(w, run, Woke::Moved(name("place-unknown")), now);
                }
                let mut geo = seat_reach(w.reach, w.controller, places.slots, body, place);
                // #5883: a standing seat of several places is reached at the place the body takes, not the seat's
                // middle, so each dancer is handed in at its own place.
                if stand
                    && let (Some(to), Some(p)) = (
                        places
                            .slots
                            .place_stand(w.controller, places.floors, body, node, slot),
                        geo.place.as_mut(),
                    )
                {
                    p.1 = to;
                }
                let request = Request {
                    body,
                    thing: node,
                    slot: Some(slot),
                    mv: found,
                    stance: match (stand, lie) {
                        (true, _) => crate::controller::Stance::Stand,
                        (false, true) => crate::controller::Stance::Lie,
                        (false, false) => crate::controller::Stance::Sit,
                    },
                };
                let taken = places
                    .slots
                    .commit(
                        w.controller,
                        w.due,
                        w.mint,
                        w.moves,
                        &geo,
                        places.floors,
                        &[request],
                        now,
                    )
                    .pop()
                    .map(|(_, r)| r);
                match taken {
                    Some(Ok(n)) => {
                        fr.mv = Some(n);
                        // A sit, lie or standing slot's move is a record for viewers, as a move's is (P4d D6).
                        if let Some(r) = w.moves.record(n) {
                            self.out.push(seat_move(run, fr, body, r, now));
                        }
                    }
                    Some(Err(r)) if r.name == crate::slots::WAY_CROSSING => {
                        self.seat_way.insert(run, (node, slot, lie, stand));
                    }
                    Some(Err(r)) => self.refused(w, run, r, now),
                    None => self.wake(w, run, Woke::Moved(name("place-unknown")), now),
                }
            }
            // A ground posture where the body stands (C25, SA-G3): its legs held in that stance until a rise or a walk.
            Next::Settle { lie } => {
                let stance = if lie {
                    crate::controller::Stance::Lie
                } else {
                    crate::controller::Stance::Sit
                };
                if let Some(d) = self.settled.remove(&body) {
                    let _ = w.controller.release(body, d);
                }
                let held = w.controller.claim(body, &settled_shape()).and_then(|d| {
                    w.controller
                        .set(body, d, crate::controller::Part::Stance(stance))
                        .map(|()| d)
                });
                match held {
                    Ok(d) => {
                        self.settled.insert(body, d);
                        self.wake(w, run, Woke::Moved(name("done")), now);
                    }
                    Err(r) => self.refused(w, run, r, now),
                }
            }
            // Out of a seat by B3's rise (its end wakes the run, [`Forms::fire`]); up from a ground posture, or a body
            // standing, at once (C25).
            Next::Rise => {
                let seated = w.places.as_ref().and_then(|p| p.slots.held_by(body));
                // A body in a seat rises from it (0.135 E21): a ground posture it settled into before was ended by the
                // walk to the seat, which claimed its legs, so the record of it is dropped, not released.
                if let Some(d) = self.settled.remove(&body)
                    && seated.is_none()
                {
                    let _ = w.controller.release(body, d);
                    return self.wake(w, run, Woke::Moved(name("done")), now);
                }
                let Some(_) = seated else {
                    return self.wake(w, run, Woke::Moved(name("done")), now);
                };
                let (Some(found), Some(places)) = (
                    w.library.iter().find(|m| m.name.as_str() == "souls:rise"),
                    w.places.as_mut(),
                ) else {
                    return self.wake(w, run, Woke::Moved(name("move-unknown")), now);
                };
                // A body held standing in a place whose every exit spot is taken, by bodies or solids (#7472), is never
                // refused its leave (#7973): the leave is taken at once, every effect but the body's own move `here`
                // written now (the member let go, so no move its join caused is asked again; a field it sets, set),
                // the body standing in its place. Only the step out waits, named once ([`WAY_OUT_BLOCKED`], with what
                // blocks it and what follows), asked again each tick until a spot clears, for at most
                // [`WAY_OUT_WAIT`] (never its intent's expiry, which a client may leave unbounded): then the leave
                // ends `done`, the body in its place, the reason its words. A body a running skill holds by a hand (a
                // load it carries with others) has nothing written early: what it holds goes out with it, so its
                // effects wait for its step out, and a wait that reaches the bound ends by
                // [`WAY_OUT_BLOCKED`], nothing written. Any other refusal is the rise's own, as before.
                if let Err(r) = places.slots.way_out(w.controller, places.floors, body, now)
                    && r.name == "off-surface"
                {
                    match self.blocked.get(&run).map(|(end, ..)| *end) {
                        None => {
                            let early = !hand_held(w.controller, body);
                            // its act is due a tick after its wait ends, so the wait's end ends it, not the deadline
                            let end = now.saturating_add(WAY_OUT_WAIT);
                            fr.due = fr
                                .intent
                                .expiry
                                .min(end.saturating_add(fr.runner.limits().tick));
                            let wait = WAY_OUT_WAIT / 1_000_000;
                            let words = if early {
                                format!(
                                    "{}; the leave is taken, its role let go now; it steps out of its place once a \
                                     spot clears, waiting at most {wait} s, else it stays standing there, and once a \
                                     way is open its own `rise`, or a walk, steps it out",
                                    r.detail
                                )
                            } else {
                                format!(
                                    "{}; it holds something, so the leave waits to step out with it, at most {wait} \
                                     s; ask again once a way is open",
                                    r.detail
                                )
                            };
                            self.blocked.insert(run, (end, words.clone(), early));
                            self.waits.push((
                                run,
                                Refusal {
                                    name: WAY_OUT_BLOCKED,
                                    detail: words,
                                },
                            ));
                            let (geometry, slots) =
                                (w.geometry, w.places.as_ref().map(|p| &*p.slots));
                            let within = move |thing: Id| in_hand(geometry, body, thing);
                            let body_place = move |thing: Id, slot: u64| {
                                slots.is_some_and(|s| s.place_in(thing, slot).is_some())
                            };
                            let used = move |c: &Controller| {
                                slots.map(|s| s.in_use(c)).unwrap_or_default()
                            };
                            let not_here =
                                |e: &form_runner::Effect| !matches!(e, form_runner::Effect::Here);
                            if early
                                && let Err(r) = self.emit(
                                    w.tree,
                                    w.controller,
                                    w.mint,
                                    &within,
                                    &body_place,
                                    &used,
                                    &not_here,
                                    run,
                                    now,
                                )
                            {
                                return self.end_refused(w, run, r, now);
                            }
                        }
                        Some(end) if now >= end => return self.way_out_waited(w, run, now),
                        Some(_) => {}
                    }
                    self.rise_way.insert(run);
                    return;
                }
                // A way out cleared (#7472): the rise is given its whole step from now, and its act is due again by
                // it (#7973: published again, however late in the wait it cleared).
                if self.blocked.remove(&run).is_some() {
                    fr.due = now
                        .saturating_add(span(fr.runner.ahead(), fr.runner.limits()))
                        .min(fr.intent.expiry);
                    self.late.push(run);
                    if let Some((&id, _)) = self.by_timer.iter().find(|(_, r)| **r == run)
                        && w.due.clear(body, id).is_ok()
                    {
                        let _ = w.due.set(crate::timers::Timer {
                            node: body,
                            id,
                            due: now.saturating_add(fr.runner.limits().step_move),
                            name: name("souls:form-deadline"),
                        });
                    }
                }
                let geo = seat_reach(
                    w.reach,
                    w.controller,
                    places.slots,
                    body,
                    places.slots.held_place(body),
                );
                match places.slots.rise(
                    w.controller,
                    w.due,
                    w.mint,
                    w.moves,
                    &geo,
                    body,
                    found,
                    now,
                ) {
                    Ok(n) => {
                        fr.mv = Some(n);
                        // A rise is a record for viewers, as a move is (P4d D6).
                        if let Some(r) = w.moves.record(n) {
                            self.out.push(seat_move(run, fr, body, r, now));
                        }
                    }
                    Err(r) if r.name == crate::slots::WAY_CROSSING => {
                        self.rise_way.insert(run);
                    }
                    Err(r) => self.refused(w, run, r, now),
                }
            }
            Next::Move { name: mv, node, at } => {
                let Some(found) = w.library.iter().find(|m| m.name == mv) else {
                    return self.wake(w, run, Woke::Moved(name("move-unknown")), now);
                };
                let mut found = found.clone();
                if let Some(at) = at {
                    found.contact = at;
                }
                // #8300: a move that turns a part of the run's own thing (a door's leaf as it opens) is not made while
                // a body stands where the part sweeps: the world never moves a part through a body, nor the body.
                if node == fr.node
                    && let Some(r) = swing_refusal(w, body, node, &landing_sets(fr))
                {
                    return self.refused(w, run, r, now);
                }
                // A move made from a seat (`Move::seated`: a stretch, a slump) by a body in a seat, a bed or a standing
                // slot leaves its legs where the slot holds them (#4143): it neither claims nor blocks them, which the
                // slot's hold would refuse `resource-held` while the client's form rules say yes. Every other move of a
                // body seated or lying (a jump, a bow) still claims the legs, and the seat's hold refuses it: a gateway
                // sit writes no `posture`, so a form's posture need alone would let it play through the seat.
                // A body the slot holds standing (handed in on its feet, #5430), once it is in the slot, makes any move
                // so: a move changes no place and no support, the slot keeps it on its place and standing, and its
                // legs stay the slot's.
                let held = w.places.as_ref().and_then(|p| {
                    p.slots.held_by(body)?;
                    Some(p.slots.stance(body))
                });
                let in_slot = w
                    .controller
                    .body(body)
                    .is_some_and(|b| b.pose.support == replica::pose::Support::Slot);
                // A move done on the ground (`Move::ground`: push-ups, yoga) is refused a body the slot holds standing
                // (#5729): the slot keeps it on its feet, so it would lie down where it is held standing.
                let standing = in_slot && held == Some(Some(crate::controller::Stance::Stand));
                if found.ground && standing {
                    let thing = w.places.as_ref().and_then(|p| p.slots.held_by(body));
                    let r = Refusal {
                        name: "move-needs-ground",
                        detail: format!(
                            "{} is done on the ground; {} is held standing in a slot of {}",
                            found.name.as_str(),
                            show(body),
                            thing.map_or_else(|| "a thing".to_owned(), show),
                        ),
                    };
                    return self.refused(w, run, r, now);
                }
                if standing || (found.seated && held.is_some()) {
                    use replica::bodies::{Class, Want};
                    found.claims.retain(|c| {
                        !matches!(
                            c,
                            Want::All(Class::Locomotion) | Want::One(Class::Locomotion)
                        )
                    });
                    found.blocks.retain(|c| *c != Class::Locomotion);
                }
                // #5608: the body's hands that hold nothing, as the tree stands at the tick's start, so a one-hand move
                // is given one of them. A move whose form needs a thing in the hand (a planter's `pour` from the can
                // held, a book slid back onto its shelf) or at a thing the body holds (a `consume`) uses what its hand
                // holds: it is given none.
                let empty: Vec<Name> = w
                    .controller
                    .claims(body)
                    .map(|b| {
                        let all = hands::hands(b.family());
                        let in_hand = |t: Id| {
                            let n = w.tree.handle(t).and_then(|h| w.tree.node(h));
                            n.is_some_and(|n| {
                                n.parent() == Some(body)
                                    && all.iter().any(|h| n.slot() == Some(h.slot))
                            })
                        };
                        let at = w.reach.aimed(body, &found.contact).unwrap_or(node);
                        if fr.uses_held || in_hand(node) || in_hand(at) {
                            Vec::new()
                        } else {
                            hands::free_hands(w.tree, &self.hand_rules, body, &all)
                        }
                    })
                    .unwrap_or_default()
                    .into_iter()
                    .map(|h| h.resource)
                    .collect();
                match w.moves.start_with_empty(
                    w.controller,
                    w.due,
                    w.mint,
                    w.reach,
                    body,
                    &found,
                    node,
                    now,
                    &empty,
                ) {
                    Ok(n) => {
                        fr.mv = Some(n);
                        fr.round = found.round.clone().map(|r| (r, found.reach));
                        // #8300: a contact on a moving part of the run's thing rides it; the record says where.
                        if node == fr.node
                            && let Some((at, to)) =
                                w.reach.touch(node, &found.contact, &sets_of(&fr.effects))
                        {
                            w.moves.touch(n, replica::moves::Touch { on: node, at, to });
                        }
                        if let Some(words) = w.moves.afar(n) {
                            fr.afar = Some(words.to_owned());
                        }
                        // A repeated move (a dance for a minute) is a record for viewers at its first move and again
                        // every `REWRITE_US` (a viewer who comes in mid-dance draws it from the next), each planned to
                        // the latest its step can end (its start, its length and one more move); the other repeats
                        // write nothing, and the run's end (`souls:form-ended`) is where it stopped (0.135).
                        let repeat = fr.runner.repeat();
                        if let Some(r) = w
                            .moves
                            .record(n)
                            .filter(|_| !repeat.is_some_and(|(_, _, again)| again))
                        {
                            let mut r = r.clone();
                            let one = r.ends.last().map_or(0, |l| l.saturating_sub(r.start));
                            if let (Some((since, length, _)), Some(last)) =
                                (repeat, r.ends.last_mut())
                            {
                                *last = since.saturating_add(length).saturating_add(one);
                            }
                            if let Some(t) = w.reach.aimed(body, &r.contact) {
                                r.target = t;
                            }
                            let o = Open {
                                run,
                                body,
                                node: fr.node,
                                intent: fr.intent.id,
                                actor: fr.intent.actor,
                                link: None,
                            };
                            let fields = BTreeMap::from([
                                (1, Value::Uint(run)),
                                (2, body.to_value()),
                                (3, as_bytes(r.to_value())),
                            ]);
                            self.out
                                .push(entry(&o, now, Vec::new(), name(MOVED), fields));
                        }
                    }
                    Err(r) => self.refused(w, run, r, now),
                }
            }
        }
    }

    /// A long form's stage ended (F11): one entry writes its effects and the stage field, keyed (intent, stage number),
    /// unless that key is written or waiting to be; then the next stage's runner starts, or after the last the run
    /// ends `done`.
    fn stage_done<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        run: RunId,
        now: Micros,
    ) {
        let Some(fr) = self.runs.get_mut(&run) else {
            return;
        };
        let Some(long) = fr.long.as_mut() else {
            return;
        };
        let at = long.at;
        let last = at + 1 == long.stages.list.len();
        let key = (fr.intent.id, at as u64);
        let written = self
            .applied
            .get(&key.0)
            .is_some_and(|k| k.entries.contains_key(&key.1));
        // #8354: a stage's effects land as a form's do: not while a body stands where a part they turn would sweep.
        if !written
            && let Some(r) =
                swing_refusal(w, fr.body, fr.node, &sets_of(&long.stages.list[at].effects))
        {
            return self.end_refused(w, run, r, now);
        }
        if !written && self.pending.insert(key) {
            let stage = &long.stages.list[at];
            let next = if last { 0 } else { at as u64 + 1 };
            let sets = stage
                .effects
                .iter()
                .filter_map(|e| match e {
                    form_runner::Effect::Set { field, to } => Some((*field, to.clone())),
                    _ => None,
                })
                .chain([(long.stages.field, Value::Uint(next))]);
            let changes: Vec<ChangeRec> = sets
                .map(|(field, to)| ChangeRec {
                    change: Change::Set {
                        node: fr.node,
                        field,
                        to,
                        by: None,
                    },
                    rest: Rest::new(),
                })
                .collect();
            let fields = BTreeMap::from([
                (1, Value::Uint(key.1)),
                (2, int(fr.intent.expiry)),
                (3, Value::Bytes(fr.intent.digest.to_vec())),
            ]);
            let open = Open {
                run,
                body: fr.body,
                node: fr.node,
                intent: fr.intent.id,
                actor: fr.intent.actor,
                link: None,
            };
            self.out.push(entry(&open, now, changes, name(KEY), fields));
        }
        if last {
            return self.finish(w, run, name("done"), now);
        }
        long.at += 1;
        let next = &long.stages.list[at + 1];
        fr.runner = Runner::new(next.steps.clone(), fr.node, long.limits);
        fr.runner.puts(&next.effects);
        self.wake(w, run, Woke::Start, now);
    }

    /// Ends run `run` as `how`: its walk stopped and its driver released, its move cancelled, its timers cleared.
    /// Starts the round of run `run`'s move `instance` at its contact (#7374): the round's legs ([`skills::round`])
    /// run as a walk under the move's own driver, which holds the legs and the hand, from where the world says the
    /// contact lies ([`Reach::round`]), with what is left of the move's `reach` to that point alone as its slack.
    /// Refused `round-unknown` when the world does not say, or the move holds nothing; `out-of-reach` when the point
    /// itself is beyond the reach (a thing's box may be in reach while the point it is held by is not).
    fn go_round<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        run: RunId,
        instance: Instance,
        round: replica::moves::Round,
        reach: i64,
    ) -> Result<(), Name> {
        let unknown = || name("round-unknown");
        let fr = self.runs.get_mut(&run).ok_or_else(unknown)?;
        let (driver, rec) = (w.moves.driver(instance), w.moves.record(instance));
        let (Some(driver), Some(rec)) = (driver, rec) else {
            return Err(unknown());
        };
        let (offset, edge) = w
            .reach
            .round(fr.body, rec.target, &rec.contact)
            .ok_or_else(unknown)?;
        let slack = reach - (skills::round::flat(offset) - edge);
        if slack < 0 {
            return Err(name("out-of-reach"));
        }
        let body = fr.body;
        fr.walk = Some(driver);
        fr.rounding = true;
        fr.round_held = Some(rec.target);
        self.marks.push(WalkMarks::Began(body));
        self.walks.push(Run {
            body,
            driver,
            skill: Box::new(skills::round::Round::new(
                offset,
                round.side,
                round.length,
                slack,
            )),
        });
        Ok(())
    }

    /// A leave whose way out stayed shut for [`WAY_OUT_WAIT`] (#7973) ends `done`: every effect but `here` was written
    /// when it began to wait, the body stays standing in its place, and its words say why. One whose body held
    /// something wrote nothing early and ends by [`WAY_OUT_BLOCKED`].
    fn way_out_waited<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        run: RunId,
        now: Micros,
    ) {
        match self.blocked.remove(&run) {
            Some((_, words, true)) => {
                self.refusal = Some((run, name("done"), format!("{WAY_OUT_BLOCKED}: {words}")));
                self.finish(w, run, name("done"), now);
            }
            // nothing was written early (it holds something): it ends by the reason, nothing written
            Some((_, words, false)) => {
                self.refusal = Some((run, name(WAY_OUT_BLOCKED), words));
                self.finish(w, run, name(WAY_OUT_BLOCKED), now);
            }
            None => self.finish(w, run, name("done"), now),
        }
    }

    fn finish<G: Geometry, R: Reach>(
        &mut self,
        w: &mut World<'_, G, R>,
        run: RunId,
        how: Name,
        now: Micros,
    ) {
        self.planning.remove(&run);
        self.committing.remove(&run);
        self.landing.remove(&run);
        self.seat_way.remove(&run);
        self.rise_way.remove(&run);
        self.blocked.remove(&run);
        let Some(fr) = self.runs.get_mut(&run) else {
            return;
        };
        let body = fr.body;
        if let Some(d) = fr.walk.take() {
            Self::drop_walk(&mut self.walks, &mut self.marks, body);
            let _ = w.controller.release(body, d);
        }
        // A seat's move ends through the places (E11b), as a cancel under it does in `Slots::fire`: a sit not yet in
        // the slot gives the seat back, a body in the slot is left seated, never half sat with its seat held.
        if let Some(n) = fr.mv.take() {
            let sitting = matches!(fr.runner.step(), Some(Step::Sit { .. }));
            let held = w.places.as_mut().and_then(|p| {
                p.slots.cancel(
                    w.controller,
                    w.due,
                    w.moves,
                    p.floors,
                    body,
                    n,
                    now,
                    name("form-ended"),
                )
            });
            match held {
                Some(true) if sitting => self.seat_posture(w.tree, run, now),
                Some(_) => {}
                None => {
                    w.moves
                        .cancel(w.controller, w.due, n, now, name("form-ended"));
                }
            }
        }
        let Some(fr) = self.runs.remove(&run) else {
            return;
        };
        self.by_body.remove(&fr.body);
        self.by_intent.remove(&fr.intent.id);
        let mine: Vec<Id> = self
            .by_timer
            .iter()
            .filter(|(_, r)| **r == run)
            .map(|(id, _)| *id)
            .collect();
        for id in mine {
            self.by_timer.remove(&id);
            let _ = w.due.clear(fr.body, id);
        }
        self.unreserve(run, fr.held, &fr.slots_held);
        // A removal this tick (a run's own effect, F4) took the thing and its link: the ending has no unlink, and the
        // body writes it.
        let removed = amounts::View {
            tree: w.tree,
            out: &self.out,
        }
        .removed(fr.node);
        let o = Open {
            run,
            body: fr.body,
            node: if removed { fr.body } else { fr.node },
            intent: fr.intent.id,
            actor: fr.intent.actor,
            link: fr.held.filter(|_| !removed).map(|(_, l)| l),
        };
        self.write_end(&o, now, how.clone());
        let why = self
            .refusal
            .take()
            .filter(|(r, n, _)| *r == run && *n == how)
            .map(|(.., why)| why)
            .or_else(|| fr.afar.clone().filter(|_| how.as_str() == "done"))
            .or_else(|| fr.runner.words(&how).map(str::to_owned));
        self.ended.push(Ended {
            run,
            body: fr.body,
            at: now,
            how,
            why,
        });
        if let Some(p) = self.waiting.remove(&fr.body) {
            let (body, run) = (fr.body, p.run);
            let opened = self.open(
                w,
                body,
                p.node,
                p.intent,
                p.steps,
                p.effects,
                p.long,
                p.limits,
                now,
                Some(run),
                p.uses_held,
            );
            match opened {
                Ok(_) => self.late.push(run),
                Err(r) => self.ended.push(Ended {
                    run,
                    body,
                    at: now,
                    how: name(r.name),
                    why: Some(r.detail).filter(|d| !d.is_empty()),
                }),
            }
        }
    }

    /// The tick's part for forms: the walks runs started are stepped with the host, their inputs handed on to the
    /// controller, and a walk that ended wakes its run. With no walk in progress it does nothing.
    pub fn tick<G: Geometry, R: Reach>(&mut self, w: &mut World<'_, G, R>, now: Micros) {
        self.forget(now);
        for run in std::mem::take(&mut self.planning) {
            let cancelled = self.runs.get(&run).is_some_and(|fr| {
                fr.walk.is_some_and(|driver| {
                    !w.controller
                        .claims(fr.body)
                        .is_some_and(|c| c.running().contains_key(&driver))
                })
            });
            if cancelled {
                self.finish(w, run, name("claim-taken"), now);
                continue;
            }
            self.wake(w, run, Woke::Planning, now);
        }
        let landed: Vec<RunId> = self
            .landing
            .keys()
            .filter(|run| {
                self.runs
                    .get(run)
                    .is_none_or(|fr| !w.controller.carried(fr.body))
            })
            .copied()
            .collect();
        for run in landed {
            if let Some(how) = self.landing.remove(&run)
                && self.runs.contains_key(&run)
            {
                self.wake(w, run, Woke::Moved(how), now);
            }
        }
        for (run, (node, slot, lie, stand)) in std::mem::take(&mut self.seat_way) {
            if self.runs.contains_key(&run) {
                let sit = Next::Sit {
                    node,
                    slot,
                    lie,
                    stand,
                };
                self.handle(w, run, sit, now);
            }
        }
        for run in std::mem::take(&mut self.rise_way) {
            if self.runs.contains_key(&run) {
                self.handle(w, run, Next::Rise, now);
            }
        }
        // A run whose walk is running (an entry in the walks) and lost its claim on the legs (its Soul's own walk took
        // them, intents rule 10) ends `claim-taken`, as one waiting for its plan does (S11): its walk's inputs went
        // nowhere, it asked no way, so C21's watch never saw it, and the run stood at its walk step, its act never
        // answered. A run in any other step holds no route claim (`handle` gives it back), so a move in progress is
        // left at its phase end instead.
        let walking: BTreeSet<Id> = self.walks.iter().map(|r| r.body).collect();
        let lost: Vec<RunId> = self
            .runs
            .iter()
            .filter(|(run, fr)| {
                !self.planning.contains(run)
                    && walking.contains(&fr.body)
                    && fr.walk.is_some_and(|driver| {
                        !w.controller
                            .claims(fr.body)
                            .is_some_and(|c| c.running().contains_key(&driver))
                    })
            })
            .map(|(run, _)| *run)
            .collect();
        for run in lost {
            self.finish(w, run, name("claim-taken"), now);
        }
        if self.walks.is_empty() {
            return;
        }
        let staged = step(w.tree, w.geometry, now, w.seed, w.mint, &mut self.walks);
        // #7273: each walk's own entries (its marks) and its end go to its body as a body's own walk's do.
        self.marks
            .extend(staged.emits.iter().cloned().map(WalkMarks::Set));
        self.marks
            .extend(staged.ended.iter().map(|(b, _)| WalkMarks::Over(*b)));
        let _ = hand_on(&staged, w.controller);
        self.crossings.extend(staged.crossings.iter().copied());
        let _ = w.due.apply(&staged);
        for (body, p) in staged.ended {
            let Some(&run) = self.by_body.get(&body) else {
                continue;
            };
            // A round's legs (#7374) ended: its move ends with them, `done` once round, else by what stopped them, and
            // the move's end gives the legs and the hand back.
            if let Some(fr) = self.runs.get_mut(&run)
                && fr.rounding
            {
                fr.rounding = false;
                fr.walk = None;
                let how = match p {
                    Progress::Failed(n) => n,
                    _ => name("done"),
                };
                if let Some(n) = fr.mv.take() {
                    w.moves.cancel(w.controller, w.due, n, now, how.clone());
                }
                // Blocked (#7569): its words name what is in the way and where, as a stalled walk's do (the thing it
                // holds is never that), so the act's answer says what to move from or round.
                if how.as_str() == ROUND_BLOCKED {
                    let held = fr.round_held.take().unwrap_or(fr.node);
                    let words = w.controller.body(body).map(|b| {
                        let here = [b.pose.position.x, b.pose.position.z];
                        let what = crate::walk::stall::blocker_but(
                            w.tree,
                            crate::walk::node_of(b),
                            here,
                            &[held],
                        );
                        // (the edge's words already say where)
                        if what.starts_with("the edge") {
                            format!("in the way: {what}")
                        } else {
                            format!(
                                "in the way: {what}; stopped at {}",
                                crate::walk::stall::at(here)
                            )
                        }
                    });
                    if let Some(detail) = words {
                        self.refused(
                            w,
                            run,
                            Refusal {
                                name: ROUND_BLOCKED,
                                detail,
                            },
                            now,
                        );
                        continue;
                    }
                }
                self.wake(w, run, Woke::Moved(how), now);
                continue;
            }
            if let Some(fr) = self.runs.get_mut(&run)
                && let Some(d) = fr.walk.take()
            {
                // 0.135: there, it turns the way its stand point says (or to the point, or the thing), by the walk's
                // own driver of its legs, before it lets them go
                if p == Progress::Done
                    && let Some(q) = arrival(w, fr)
                {
                    let _ = w.controller.set(body, d, Part::Facing(q));
                }
                let _ = w.controller.release(body, d);
            }
            self.wake(w, run, Woke::Walked(p), now);
        }
    }

    /// Runs a timer the due list handed back, at its due time: a move's phase timer (B2's [`Moves::fire`]; a move's
    /// end wakes its run) or a run's own timer. Returns whether it was either; any other timer is the caller's.
    pub fn fire<G: Geometry, R: Reach>(&mut self, w: &mut World<'_, G, R>, t: &Timer) -> bool {
        // A seat's move fires through the places (C17): its contact hands the body into the slot, a rise's out.
        let fired = match w.places.as_mut() {
            Some(s) if s.slots.held_by(t.node).is_some() => {
                let geo = seat_reach(
                    w.reach,
                    w.controller,
                    s.slots,
                    t.node,
                    s.slots.held_place(t.node),
                );
                s.slots
                    .fire(w.controller, w.due, w.mint, w.moves, &geo, s.floors, t)
                    .map(|(f, h)| (f, h.and_then(Result::err)))
            }
            _ => w
                .moves
                .fire(w.controller, w.due, w.mint, w.reach, t)
                .map(|f| (f, None)),
        };
        if let Some((f, refused)) = fired {
            match f {
                Fired::Done(rec) | Fired::Cancelled(rec) => {
                    if let Some(&run) = self.by_body.get(&rec.body)
                        && let Some(fr) = self.runs.get_mut(&run)
                        && fr.mv.take().is_some()
                    {
                        let how = rec.ended.map_or_else(|| name("done"), |e| e.how);
                        if how.as_str() == "done" {
                            self.seat_posture(w.tree, run, t.due);
                        }
                        if how.as_str() == "done" && w.controller.carried(rec.body) {
                            // A rise that climbs out (E11d): its run goes on once the body stands on the floor.
                            self.landing.insert(run, how);
                        } else {
                            self.wake(w, run, Woke::Moved(how), t.due);
                        }
                    }
                }
                // Phase 1 begins at the contact instant (B2). A hand-off the places refused there (a rise with no
                // floor to stand on, a sit the slot would not take) cancelled the move: its run ends now by the
                // refusal's name (E11c), not at its deadline waiting on a move that is gone.
                Fired::Phase { instance, phase: 1 } => {
                    if let Some(&run) = self.by_body.get(&t.node)
                        && let Some(fr) = self.runs.get_mut(&run)
                        && fr.mv == Some(instance)
                    {
                        match refused {
                            Some(r) => {
                                fr.mv = None;
                                self.refused(w, run, r, t.due);
                            }
                            None => {
                                // A step off the seat is written again with its landing (#6951).
                                if let Some(r) =
                                    w.moves.record(instance).filter(|r| r.land.is_some())
                                {
                                    self.out.push(seat_move(run, fr, t.node, r, t.due));
                                }
                                if let Some((round, reach)) = fr.round.take()
                                    && let Err(how) = self.go_round(w, run, instance, round, reach)
                                {
                                    if let Some(fr) = self.runs.get_mut(&run) {
                                        fr.mv = None;
                                    }
                                    w.moves.cancel(
                                        w.controller,
                                        w.due,
                                        instance,
                                        t.due,
                                        how.clone(),
                                    );
                                    self.wake(w, run, Woke::Moved(how), t.due);
                                    return true;
                                }
                                self.wake(w, run, Woke::Contact, t.due);
                            }
                        }
                    }
                }
                Fired::Phase { .. } => {}
            }
            return true;
        }
        let Some(run) = self.by_timer.remove(&t.id) else {
            return false;
        };
        // A leave waiting on a way out (#7472) is not past its step's deadline: the step has not begun. Its timer is
        // set again, a step's length on, until the rise starts ([`Forms::handle`] gives it a whole step then), or its
        // wait's bound passes (#7973): then it ends by name, the body standing in its place.
        if self.blocked.contains_key(&run)
            && let Some(fr) = self.runs.get(&run)
        {
            if t.due >= fr.due {
                self.way_out_waited(w, run, t.due);
                return true;
            }
            let again = crate::timers::Timer {
                due: t
                    .due
                    .saturating_add(fr.runner.limits().step_move)
                    .min(fr.due),
                ..t.clone()
            };
            if w.due.set(again).is_ok() {
                self.by_timer.insert(t.id, run);
                return true;
            }
        }
        self.wake(w, run, Woke::Timer(t.id), t.due);
        true
    }
}

/// The longest a run of `steps` takes under `limits`, µs (C20, #3469): each step's own deadline as the runner sets it
/// (a walk's [`Limits::walk`], a move's or a sit's [`Limits::step_move`]), each pause's length, and two ticks for each
/// step and the run's end, for the wakes that end them. A run the runner leaves running ends by its own name before
/// then (`deadline-passed`, or its walk's or move's ending).
pub fn span(steps: &[Step], limits: &Limits) -> Micros {
    let wakes = i64::try_from(steps.len())
        .unwrap_or(i64::MAX)
        .saturating_add(1)
        .saturating_mul(limits.tick.saturating_mul(2));
    steps
        .iter()
        .map(|s| match s {
            Step::WalkTo { .. } => limits.walk,
            // A repeated move (a dance for a minute) runs its length and its last move past it.
            Step::Move {
                repeat: Some(r), ..
            } => r.saturating_add(limits.step_move),
            Step::Move { .. } | Step::Sit { .. } | Step::Rise | Step::Settle { .. } => {
                limits.step_move
            }
            Step::Wait(us) => *us,
            Step::Hand | Step::UseHeld => 0,
        })
        .fold(wakes, i64::saturating_add)
}

/// The type of a body's link to its Soul (contract T2).
const BODY_OF: &str = "souls:body-of";
/// A Soul's body's kind (plain): a thing whose parent is one is in its hand.
const BODY: &str = "souls:body";

/// Who may, on the world's side (F6): whether `body` may do form `form` of `entry` at `node`, as the tree stands. The
/// test is [`who_may::test`], the client's own. The actor's Soul is the far end of the body's `souls:body-of` link,
/// and the asker is that Soul (or the body, with none). The thing's links of the rule's type are read whatever their
/// audience; the refusal names their ends only when the asker is a member of every one's audience (`audiences`, as
/// resolved when written), and otherwise names the group alone. A refusal never holds an account id: ends are Soul or
/// body ids, named by `names` (the directory's names), else shown as ids. Refused: `form-unknown`, `who-unknown` (a
/// `who` outside the closed list), `object.private` (a private thing not the asker's, #3700), `not-permitted` with the
/// sentence. For `who: holder`, the holder is a body with the thing in a hand, or a body seated in a vehicle's drive
/// seat ([`drives`]) while no body carries it: a rider steers, a passenger does not, and there is never a second holder.
pub fn may(
    tree: &Tree,
    audiences: &BTreeMap<Id, BTreeSet<Id>>,
    names: &dyn Fn(Id) -> Option<String>,
    body: Id,
    node: Id,
    entry: &replica::rules::json::Value,
    form: &str,
) -> Result<(), Refusal> {
    let refuse = |name, detail: String| Err(Refusal { name, detail });
    let Some(f) = entry.get("forms").and_then(|fs| fs.get(form)) else {
        return refuse("form-unknown", form.to_owned());
    };
    let Some(who) = Who::read(f) else {
        return refuse("who-unknown", form.to_owned());
    };
    let soul = tree
        .links_at(body)
        .iter()
        .find(|e| tree.ty(e).as_str() == BODY_OF)
        .map(|e| e.other);
    let asker = soul.unwrap_or(body);
    // #3700: a private thing (its own mark, or its nearest marked ancestor's) is its owner's alone, whatever its form.
    if let Some(words) = replica::who_may::private_to(tree, node, asker) {
        return refuse("object.private", format!("who may: {words}"));
    }
    let thing = tree.handle(node).and_then(|h| tree.node(h));
    // One holder (E10b): a thing whose parent is a body is in that body's hand and is its alone, so a body seated in
    // its drive seat while someone carries it does not hold it too, and the carrier can always put it down.
    let parent = thing.as_ref().and_then(|n| n.parent());
    let carried = parent
        .and_then(|p| tree.handle(p))
        .and_then(|h| tree.node(h))
        .is_some_and(|p| plain(p.kind().as_str()) == BODY);
    let holds = parent == Some(body) || (!carried && drives(tree, body, node, entry));
    let (ends, seen) = match (&who, &thing) {
        (Who::Link(t), Some(n)) => {
            // Named by the entry's kind, as its link effect names it: a thing that borrows an entry (#7333) holds the
            // links that entry's forms made.
            let kind = entry
                .get("kind")
                .and_then(replica::rules::json::Value::str)
                .unwrap_or(n.kind().as_str());
            let ty = audience::link_type(kind, t);
            let links: Vec<_> = tree
                .links_at(node)
                .iter()
                .filter(|e| tree.ty(e).as_str() == ty)
                .collect();
            let seen = links.iter().all(|e| match e.audience {
                Audience::Everyone => true,
                Audience::Of(a) => {
                    a == asker || audiences.get(&a).is_some_and(|m| m.contains(&asker))
                }
            });
            (links.iter().map(|e| e.other).collect(), seen)
        }
        _ => (Vec::new(), false),
    };
    match who_may::test(&who, &body, soul.as_ref(), holds, Some(&ends)) {
        Answer::Yes => Ok(()),
        Answer::No | Answer::Unknown => {
            let named: Vec<String> = ends
                .iter()
                .map(|e| names(*e).unwrap_or_else(|| show(*e)))
                .collect();
            // #8186: a vehicle's holder is also whoever sits in its drive slot ([`drives`]): named by that slot, so
            // the way to hold it is plain (a sit there), never only "whoever holds it".
            let drive = entry
                .get("vehicle")
                .and_then(|v| v.get("drive"))
                .and_then(replica::rules::json::Value::str);
            let words = match (&who, drive) {
                (Who::Holder, Some(s)) => {
                    format!("whoever sits in its {s}, where it is driven from, or has it in hand")
                }
                _ => who_may::sentence(&who, seen.then_some(named.as_slice())),
            };
            refuse("not-permitted", format!("who may: {words}"))
        }
    }
}

/// `body` sits in `node`'s drive seat (SA-F14, E10): its entry's `vehicle.drive` names one body slot, and a body held
/// there is the vehicle's holder for `who: holder`, as a thing in a hand is held. Every other body slot is a
/// passenger's and does not count. Slots are numbered from 1 in the entry's order, as their places are registered
/// (`import_eden::body_slots_of`), and a seated body is the thing's child in that slot.
fn drives(tree: &Tree, body: Id, node: Id, entry: &replica::rules::json::Value) -> bool {
    use replica::rules::json::Value as J;
    let Some(drive) = entry
        .get("vehicle")
        .and_then(|v| v.get("drive"))
        .and_then(J::str)
    else {
        return false;
    };
    let slots = entry.get("slots").and_then(J::obj).unwrap_or(&[]);
    let Some(slot) = (1u64..)
        .zip(slots)
        .find(|(_, (s, _))| s == drive)
        .map(|(n, _)| n)
    else {
        return false;
    };
    tree.handle(body)
        .and_then(|h| tree.node(h))
        .is_some_and(|b| b.parent() == Some(node) && b.slot() == Some(slot))
}

/// `v` with every text as bytes: a move record's names (a contact point such as `grip`) need not be namespaced, and an
/// entry's texts must be (rule 10), so the record goes out as `souls:act-ended`'s how does (#3741).
pub fn as_bytes(v: Value) -> Value {
    match v {
        Value::Text(t) => Value::Bytes(t.as_str().as_bytes().to_vec()),
        Value::Array(a) => Value::Array(a.into_iter().map(as_bytes).collect()),
        Value::Map(m) => Value::Map(m.into_iter().map(|(k, v)| (k, as_bytes(v))).collect()),
        v => v,
    }
}

/// A sit, lie or rise of run `run` as a record for viewers (P4d D6): the `souls:form-move` entry a move writes, with
/// the run, the body and the move's record `r`, its target the seat's thing.
fn seat_move(
    run: RunId,
    fr: &FormRun,
    body: Id,
    r: &replica::moves::MoveRecord,
    now: Micros,
) -> Effect {
    let o = Open {
        run,
        body,
        node: fr.node,
        intent: fr.intent.id,
        actor: fr.intent.actor,
        link: None,
    };
    let fields = BTreeMap::from([
        (1, Value::Uint(run)),
        (2, body.to_value()),
        (3, as_bytes(r.to_value())),
    ]);
    entry(&o, now, Vec::new(), name(MOVED), fields)
}

/// One entry of run `o` at `at`: `changes`, and one event, `event`, that names them all.
fn entry(
    o: &Open,
    at: Micros,
    changes: Vec<ChangeRec>,
    event: Name,
    fields: BTreeMap<u64, Value>,
) -> Effect {
    let named = (0..changes.len() as u64).collect();
    Effect {
        envelope: Envelope {
            sequence: 0,
            at,
            cause: Cause::Intent(o.intent),
            actor: o.actor,
            audience: Audience::Everyone,
            node: o.node,
        },
        body: Body::Changes(changes),
        events: Some(vec![Event {
            name: event,
            fields,
            changes: named,
            rest: Rest::new(),
        }]),
        rest: Rest::new(),
    }
}

/// A hold with no holder, as [`holders`] finds it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Orphan {
    /// A reservation the log leaves standing whose run is not in progress.
    Reservation { link: Id, body: Id, thing: Id },
    /// A run in progress whose reservation the log does not hold.
    Run { run: RunId, body: Id },
    /// A driver on a body that no run in progress holds, as its walk or through its move.
    Driver { body: Id, driver: Driver },
}

/// The reservations a log leaves standing, link to `[body, thing]`: every `souls:reserves` link, less those unlinked
/// and those with an end removed. (A removed node's subtree is the tree's to know; the forms remove things one by one.)
pub fn reservations<'a>(log: impl IntoIterator<Item = &'a Effect>) -> BTreeMap<Id, [Id; 2]> {
    let mut held = BTreeMap::new();
    for e in log {
        for c in e.changes() {
            match &c.change {
                Change::Link { link, ty, ends, .. } if ty.as_str() == RESERVES => {
                    held.insert(*link, *ends);
                }
                Change::Unlink { link } => {
                    held.remove(link);
                }
                Change::Remove { node } => held.retain(|_, ends| !ends.contains(node)),
                _ => {}
            }
        }
    }
    held
}

/// Every hold has a holder: each reservation `log` leaves standing belongs to the run in progress that reserves that
/// thing from that body, each such run's reservation is in the log, and each driver on a body is held by the body's
/// run in progress (its walk, or the move it started). Run it once the tick's entries are logged; it returns what has
/// no holder. It reads every body the controller has, so in a world where other skills drive bodies too it speaks for
/// the forms' bodies only.
pub fn holders<'a>(
    forms: &Forms,
    controller: &Controller,
    moves: &Moves,
    log: impl IntoIterator<Item = &'a Effect>,
) -> Vec<Orphan> {
    let mut out = Vec::new();
    let held = reservations(log);
    // A run holds its link's thing whole, or shared with the seats it reserves (#4575).
    let holds = |fr: &FormRun, run: RunId, thing: Id| match fr.slots_held.is_empty() {
        true => forms.reserved.get(&thing) == Some(&run),
        false => {
            forms
                .sharing
                .get(&thing)
                .is_some_and(|rs| rs.contains(&run))
                && fr
                    .slots_held
                    .iter()
                    .all(|k| forms.slot_runs.get(k).is_some_and(|rs| rs.contains(&run)))
        }
    };
    let by_link: BTreeMap<Id, RunId> = forms
        .runs
        .iter()
        .filter_map(|(r, fr)| fr.held.map(|(_, l)| (l, *r)))
        .collect();
    for (&link, &[body, thing]) in &held {
        let ok = by_link.get(&link).is_some_and(|r| {
            forms.runs.get(r).is_some_and(|fr| {
                fr.held == Some((thing, link)) && fr.body == body && holds(fr, *r, thing)
            })
        });
        if !ok {
            out.push(Orphan::Reservation { link, body, thing });
        }
    }
    for (&run, fr) in &forms.runs {
        if fr.held.is_some_and(|(_, l)| !held.contains_key(&l)) {
            out.push(Orphan::Run { run, body: fr.body });
        }
    }
    for b in controller.bodies() {
        let Some(claims) = controller.claims(b.id) else {
            continue;
        };
        let fr = forms.by_body.get(&b.id).and_then(|r| forms.runs.get(r));
        let moving = fr
            .and_then(|fr| fr.mv)
            .is_some_and(|n| moves.record(n).is_some());
        for &driver in claims.running().keys() {
            if !(moving || fr.is_some_and(|fr| fr.walk == Some(driver))) {
                out.push(Orphan::Driver { body: b.id, driver });
            }
        }
    }
    out
}

#[cfg(test)]
mod amounts_tests;
#[cfg(test)]
mod links_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod who_tests;

/// Whether a running skill of `body` holds one of its hands (#7973): a load it carries with others, a thing it is
/// handing. A thing simply in its hand is not a hold here: it stays in hand as the body stays in its
/// place. The legs a place holds it standing on are not a hold either.
fn hand_held(controller: &Controller, body: Id) -> bool {
    controller.claims(body).is_some_and(|cl| {
        let hands: Vec<Name> = hands(cl.family()).into_iter().map(|h| h.resource).collect();
        cl.running()
            .values()
            .any(|i| i.holds.iter().any(|r| hands.contains(r)))
    })
}
