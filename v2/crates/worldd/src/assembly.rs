//! Seating a part by intents (0.135 A2; B19's seating, #3340, in a running world): a crew of two Souls takes a part,
//! carries it, seats it in a bay's slot with its joints made, and takes it out again. No code here names a kind:
//! which parts stand, which bear, which kinds are bays and which connectors mate is B18's reading of the world's
//! entries (`sim::structure`).
//!
//! - **Verbs** ([`crate::engine::Verb`]): `part:take` and `part:unseat` (target the crew's activity, 1 the part) and
//!   `part:put` (target the activity; 1 the node it goes in, 2 its slot there, or 3 a point `[x, y, z]` µm in that
//!   node's frame; 4 the parts it joins, ids, when not the bay's standing parts, or for a resting part its bearing
//!   ones).
//! - **Take** ([`Assembly::take`]): the part, within [`GRASP`] of the middle of its two carriers and each carrier
//!   within reach of the hold the carry's rule gives it ([`Crew`], below), goes into the crew's slot in one commit
//!   (B19's take: its joints undone, a holding crew's node moved off it), keeping the turn it had; one that lies is
//!   held by its middle between its carriers, one that stands by its foot. The commit moves nothing: the crew's node
//!   is set where the part is, and its carry then takes it into its carriers' hands on a track, one motion sample a
//!   tick, as a lift does (`sim::activity::carry::Carry::take_up`, said `souls:carry-track`).
//!   `part:unseat` is the same take for a part in a bay. The crew's carry (B9's samples) starts once it is committed.
//! - **Put** ([`Assembly::put`]): refused before anyone moves by B19's check (`crew.size`, `slot.occupied`,
//!   `reach.too-high`, B18's `support.none`), by `connectors-do-not-mate` for a join the kinds' connectors do not
//!   allow, and by the world's rules for the seating as it would be committed (a slot that does not admit the part,
//!   `child-not-admitted`). Then the crew's node goes on B19's straight set-in track to the slot, and when the track
//!   ends ([`Assembly::due`]) the part is seated: its change of parent, its joints, and the crew holding it (a standing
//!   part in a bay) or at rest, in one commit.
//! - **Through the walkers' maps.** A take and a seating change what walkers go round, so their entries are not
//!   written with the tick's others: they wait in [`Assembly::ready`] and the clock commits each through the walkers'
//!   prepared maps (`crate::answers`, as a set-down's), so the ground is rebuilt with the commit. There G2's rule
//!   (`sim::edit::safety::check_on`, as for a creator's edit) refuses a seating that would bury a Soul or leave it no
//!   way out (`edit.would-cut-off`, naming the Soul) before it commits; it is then stopped as below. The set-in track,
//!   which moves only the crew's node, is written as any engine act's entries are.
//!
//! - **Only a crew takes, only a part, only one nobody else has** ([`Assembly::take`]): the activity must be a kind
//!   a standing part admits as its holders (`part.not-a-crew`), the thing a part B18 reads (`part.not-a-part`), not in
//!   a body's hand (`part.in-a-hand`), not riding or held by another activity (`part.held-by-another`), within
//!   its carriers' standing reach (`reach.too-high`), and every carrier within reach of its own hold
//!   (`part.grip-out-of-reach`, naming the carrier).
//! - **Put from close by** (`part.out-of-reach` beyond [`PUT_REACH`] of where the part goes): the set-in track is
//!   short and straight.
//! - **A seating refused at its track's end or at its commit** stops where its track has it then, and goes back along
//!   a straight track to where its set-in started ([`Assembly::stop`]); there it is handed back to the crew's carry
//!   ([`Assembly::returned`]), and the crew may put again. The part never leaves its crew's slot. While a part is on its
//!   way in or back, or its seating waits for its commit, its crew is not left (`crew.setting-in`, `crate::engine`);
//!   otherwise a leave breaks the carry off and the part is set down where it is (C3), so no part goes with an
//!   activity that ends.
//!
//! - **Every carrier within reach of its hold (#5067).** A carrier's reach is measured to where it holds the part, the
//!   middle of its two hands as its hold is said (`sim::activity::carry::grips::assign`), from its feet: at most
//!   [`GRIP_REACH`] on the plan and its standing reach above them ([`Carrier`], [`out_of_reach`]).
//!   - **At the take** ([`Crew`]): every carrier, its front, its back and each side, must reach its hold as the crew
//!     will hold the part (in its slot, straight above where it rests when every carrier reaches it there, #6152;
//!     else, and for an unseat, between its front and its back), or the take is refused
//!     `part.grip-out-of-reach`, naming the carrier and how far it is, before anything is written. A frame that stands
//!     is held at its edges along the line its carriers stand on, so it is taken from beside its edges, not from its
//!     faces. The lift (`carry:lift`, `crate::engine`) checks the same holds, `carry-grip-out-of-reach`, with its load
//!     at their middle, where a lift holds it. A part taken straight up stays held there, up to [`GRASP`] off their
//!     middle; one its carriers do not all reach there is brought to their middle on the take's track, as before.
//!   - **At the put** ([`ways`]): every carrier must be within reach where the set-in track starts
//!     (`part.grip-out-of-reach`, naming it: one who stepped away walks back to its grip, an ordinary walk, and the crew
//!     puts again). On the track each carrier either stands or walks beside the part, keeping its place from it
//!     ([`Walk`]: the world carries its body along a straight line on its ground at the track's own pace, as it
//!     carries a body out of a seat, so it is where its hold is all the way). A set-in that moves the part less than
//!     [`WALK_LEAST`] on the plan moves nobody, but one a few centimetres out of reach where it ends, who steps toward
//!     its hold ([`step_in`], #5528, #7233), else is refused by name. Beyond that a side carrier walks with the part when the straight way
//!     beside it is ground it can stand on, else it stands; the front and the back stand when they reach their holds
//!     at both ends of the track (on a straight track a carrier who stands is farthest from its hold at one end or the
//!     other), else they walk with it. A carrier who can neither stand within reach nor walk beside the part refuses
//!     the put by name before anyone moves. No carrier is exempt: none is named as holding on a track while out of
//!     reach; one off its place in the crew but in reach from it is walked there by the world as the part is set in,
//!     and one that would stand where the part goes is walked to its place (#5528), or, when that will not do, stepped
//!     just clear of the part on the open ground ([`clear_out`], #5612). One whose place beside the part where the
//!     track ends is no ground it may walk (a body's room from a post beside the part's place, say) walks instead to the
//!     nearest place beyond it on its own line from its hold, within reach ([`step_beyond`], #7181), so the end places
//!     the world publishes for a part are good at its slot. A seating refused at its track's end or its
//!     commit takes its walkers back with the part.
//!   - **While a set-in runs**, a carrier who moves out of reach stops it by name: it goes back as a refused seating
//!     does, to where it started, which every carrier could reach; there its carry goes on, or breaks off when its
//!     carriers have gone (`crate::engine`).
//!
//! - **Fed over what it rests on (FOR-FABLE 6, [`Feed`]).** A long part that rests on others (a joist on two beams)
//!   cannot be set in from between its carriers once the bay is closed: they would stand on either side of it, and no
//!   way takes it there but through a frame or a beam. So when the straight set-in is not admitted, a put of a resting
//!   part tries the feed: the crew stands in line beside the bay, the part pointing at its slot; the set-in first
//!   raises it straight up to the slot's height, then slides it level to the slot along its track, over the top of
//!   what it will rest on. If that load sweep is blocked, one alternative first leg aligns the node's position and
//!   turn to the slot's lengthwise line at its current longitudinal position while raising it. An admitted original
//!   feed keeps its complete plan; no alternative is tried for a reach, support or carrier-walk refusal. Both legs are swept at the part's own height against the ground's fixed geometry and
//!   every other part seated in the bay, each by its kind's bounds (a beam, too low to be cut out of a walker's ground,
//!   is still met: `crate::engine`, `sim::activity::carry::node_way`; touching the top of a bearer is not meeting
//!   it), so a fed part passes through nothing. A carrier behind the part walks beside it as on any set-in. A carrier whose hold the slide takes out of
//!   its reach (the one nearest the bay: the part goes on over the beam, it cannot follow) **lets go there**, which is
//!   admitted only when from then on the part rests on a fixed part under it and another carrier holds it to the end:
//!   it is held, or borne and held, at every sample. Having let go it steps [`STEP_ASIDE`] off the part's line
//!   before a walker comes that near (E102), to a side it can walk to, else the put is refused `part.way-blocked`.
//!   Refused, the put says why and where it would be fed from
//!   ([`FED_FROM`]). A fed set-in that is stopped goes back the way it came, at the pace it came, and a carrier who
//!   let go takes its hold again where it left it if it still reaches it there (`crate::engine`). Any resting part
//!   is fed so, not only a joist: a sheet or a beam slid onto what bears it, from up to its length and a put's reach
//!   off in any direction, bounded by the sweep and the support rule, not by its kind.
//!
//! - **An assembly's facts** (#5374, E209): what its empty places wait on ([`sim::structure::F_WAITS`]), its braced
//!   places ([`sim::structure::F_BRACED`]) and what keeps each filled place filled ([`sim::structure::F_KEEPS`],
//!   #5453), one entry, written in the same part as each change to its places, a take,
//!   an unseat, a raise into or a lowering out of a place, a seating ([`Assembly::waits_written`]; `crate::engine` adds
//!   it to a lone holder's lay-down and a retiring holder's set-down), its value computed again at that part's commit
//!   from the world as it is then ([`waits_at_commit`]), so a part for the same assembly committed meanwhile never
//!   leaves it stale; and, for every assembly whose fields are absent or differ, at the start
//!   ([`Assembly::start_waits`]) and right after a creator's edit ([`Assembly::facts`]), each assembly's entry a part
//!   of its own.
//! - **A put's joins** (E209, [`default_joins`]): every joint its plan lists between the place and a filled one,
//!   whichever of the two lists it; joins named by hand (`--joins`) stay as named.
//!
//! Not here: the gathering walk (each Soul walks to its end), a procedure or blueprint; a straight set-in is not swept
//! (a sheet raised from under its joists passes through them: it waits for the hand-up).

use std::collections::BTreeMap;

use crate::engine::metres;
use replica::effects::{Actor, Cause, Effect, Header, Refusal};
use replica::encode::Name;
use replica::ids::{Id, Minter};
use replica::pose::{Frame, HandOff, Owner, Pose, Quat, Support, Vec3};
use replica::time::Micros;
use replica::tree::{Rules, Tree};
use replica::world_model::{Audience, show};
use sim::activity::carry::grips::{self, Grip};
use sim::activity::carry::{Carry, Fixed, GRIP_REACH, HEIGHT, Load, between, yaw_toward};
use sim::activity::seating::{Seating, Target};
use sim::activity::{Activities, Tested};
use sim::ground::scene::{slot_points, xform_to};
use sim::structure::Structure;

type R<T> = Result<T, Refusal>;

fn refusal(name: &'static str, detail: impl Into<String>) -> Refusal {
    Refusal {
        name,
        detail: detail.into(),
    }
}

/// How far the part may be from the middle of its two carriers, along the ground, µm: its middle when it lies, its
/// origin when it stands.
pub const GRASP: i64 = 1_500_000;
/// How far, along the ground, the crew's node may be from where the part goes when it is put: the set-in track is
/// short and straight, not a way to move a part across the world.
pub const PUT_REACH: i64 = 1_000_000;
/// How far on the plan a set-in must move its part before any carrier walks with it, µm: a tick's step. Under it the
/// part is set in between carriers who stand (a frame lowered into its slot, a cloth raised onto its rails), but one a
/// few centimetres out of reach where it ends, who steps toward its hold ([`step_in`]).
pub const WALK_LEAST: i64 = 50_000;
/// How long before its set-in track ends a carrier walking beside the part is where it stands at the end, µs: two
/// ticks, so the seating's commit finds every body at rest.
const WALK_EARLY: Micros = 100_000;
/// The set-in track's pace, µm a second, and its shortest time (#5067: a part set in, or unseated out of its slot, at
/// a crew's pace, never in a quarter of a second): `distance / 0.4 m/s`, at least 0.6 s, in whole ticks.
pub const SET_IN_PACE: i64 = 400_000;
pub const SET_IN_LEAST: Micros = 600_000;

/// How long a set-in (or an unseat's way out, or a set-in's way back) that moves its crew's node `far` µm takes, µs:
/// at [`SET_IN_PACE`], at least [`SET_IN_LEAST`], in whole ticks.
pub fn set_in_time(far: i64) -> Micros {
    let tick = i128::from(sim::activity::carry::HOIST_TICK);
    let us = (i128::from(far.max(0)) * 1_000_000 / i128::from(SET_IN_PACE))
        .max(i128::from(SET_IN_LEAST));
    i64::try_from((us + tick - 1) / tick * tick).unwrap_or(Micros::MAX)
}

/// How far apart two points are, µm.
fn dist(a: Vec3, b: Vec3) -> i64 {
    let d = |p: i64, q: i64| i128::from(p - q).pow(2);
    i64::try_from((d(a.x, b.x) + d(a.y, b.y) + d(a.z, b.z)).isqrt()).unwrap_or(i64::MAX)
}

/// Which step a part of entries is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// A generic carry lift, admitted through the same canonical and ground-map transaction.
    GenericLift,
    /// The final generic lower transfer; intermediate motion remains on its existing track.
    GenericLanding,
    /// A landing judged only, never written (#7353): the guard's verdict on a load set down at a place, asked before
    /// it goes down, so it never rests where its landing would be refused.
    Probe,
    /// Several crews' lifts of one tick, prepared and written as one part with one map (#7128).
    Together,
    Taken,
    Seated,
    /// A seating owned by one explicit request, even across checker retries.
    ExplicitPut,
    /// A lone holder's frame laid down beside its bay (0.135 A2's third review).
    Laid,
    /// A retiring last holder's structure set down, its kept hold's node removed (0.135 A2, after review nine).
    Retired,
}

impl Step {
    pub(crate) fn seating(self) -> bool {
        matches!(self, Self::Seated | Self::ExplicitPut)
    }
}

/// A take or a seating, to be committed through the walkers' maps: its intent and Soul, its crew, its entries.
#[derive(Clone, Debug)]
pub struct Ready {
    pub by: Option<(Id, Id)>,
    pub activity: Id,
    pub step: Step,
    pub effects: Vec<Effect>,
    /// The bodies holding the load of a lift or landing as it was prepared (#7128): its guard does not judge them,
    /// who stand where they hold and step out once it is down. None for a take or seating.
    pub holders: Vec<Id>,
}

impl Ready {
    /// The real request whose terminal answer follows this commit, if this is not autonomous recovery.
    pub fn answer_intent(&self) -> Option<Id> {
        self.by.map(|by| by.0)
    }

    /// The same geometry the replica commits, including the crew that makes a load carried. Assembly fact sets
    /// do not change geometry; remove them individually so a mixed effect keeps its transfers and other changes.
    pub fn town_part(&self) -> Vec<Effect> {
        use replica::effects::{Body, Change};
        self.effects
            .iter()
            .filter_map(|effect| {
                let mut effect = effect.clone();
                if let Body::Changes(changes) = &mut effect.body {
                    changes.retain(
                        |c| !matches!(&c.change, Change::Set { field, .. } if is_fact(*field)),
                    );
                    if changes.is_empty() {
                        return None;
                    }
                }
                Some(effect)
            })
            .collect()
    }
}

/// A crew setting its part in: where it goes, when the track ends, whose intent asked, its crew's reach, and the
/// track its node is on and where that ends, to stop it there if the seating is refused.
#[derive(Clone, Debug)]
pub struct Setting {
    pub part: Id,
    // #8414: the last jointly admitted sample, including any controller catch-up steps.
    pub(crate) checked: (Micros, (Vec3, Quat)),
    pub(crate) blocked: Option<Refusal>,
    explicit: bool,
    target: Target,
    due: Micros,
    pub by: (Id, Id),
    pub ground: Id,
    reach: i64,
    /// Where the set-in track started (the crew's node between its carriers) and when, and where it ends: the node's
    /// pose that has the part, in its slot as it is held, exactly where it is seated (#5067). Its samples go from one to
    /// the other a tick at a time, the position in a straight line and the turn blended (`carry::between`).
    pub start: (Vec3, Quat),
    t0: Micros,
    pub end: (Vec3, Quat),
    /// Between its carriers along the ground when the put was asked, µm: the carry's span when it starts again.
    pub span: i64,
    /// A fed set-in's turn ([`Feed`]): the node raised to here, at this time, before it slides to `end`. None for a
    /// straight set-in.
    pub via: Option<((Vec3, Quat), Micros)>,
    /// The carriers a fed set-in's slide takes out of reach, and when each lets go (the part borne from then on).
    pub fed: Vec<(Id, Micros)>,
    /// Whether the walks beside a fed part's slide have been started ([`Assembly::slides`]).
    walked: bool,
    /// The steps off the part's line of those who let go ([`STEP_ASIDE`], [`Assembly::asides`]).
    asides: Vec<Aside>,
    /// A blocked return preserves the slide time and both interrupted walks.
    paused: Option<(Micros, Vec<Walk>)>,
    /// Its carriers where its track started, every one within reach of its hold there (#5067): they stay within reach.
    /// Not those walked to their places (#5528): the world carries each there, into reach, along its walk.
    pub holding: Vec<Id>,
    /// Its carriers who walk beside the part on the track, each from where it stood to where it stands at the end.
    pub walks: Vec<Walk>,
}

/// A carrier of a fed part stepping off its line where it let go ([`STEP_ASIDE`]): its walk, when it sets off and when
/// it is there (µs, the world's clock on the way in), whether it has set off, and whether it has turned back (the
/// set-in stopped: it steps back onto the line as the way back passes the time it stepped off, so it is there to take
/// its hold again when its part comes back within its reach).
#[derive(Clone, Debug)]
struct Aside {
    walk: Walk,
    at: Micros,
    there: Micros,
    out: bool,
    back: bool,
}

/// The steps of `asides` due by `now` on the way in, each once ([`Assembly::asides`]).
fn steps_out(asides: &mut [Aside], now: Micros) -> Vec<Walk> {
    let mut out = Vec::new();
    for a in asides.iter_mut().filter(|a| !a.out && a.at <= now) {
        a.out = true;
        out.push(a.walk);
    }
    out
}

/// The steps back onto the line of `asides` due on a way back that is now where the way in was at `replay`: each step
/// taken, once, as `replay` passes the time it was there, at its own pace, so it is back by the time it set off. A step
/// never taken is never taken back.
fn steps_back(asides: &mut [Aside], replay: Micros) -> Vec<Walk> {
    let mut out = Vec::new();
    for a in asides
        .iter_mut()
        .filter(|a| a.out && !a.back && replay <= a.there)
    {
        a.back = true;
        out.push(Walk {
            body: a.walk.body,
            from: a.walk.to,
            to: a.walk.from,
            speed: a.walk.speed,
        });
    }
    out
}

/// Kinds that request the held geometry whose movement is not admitted yet (#5521).
/// Presence closes the gate even for malformed custom data; no library kind is special.
pub fn held_box_kinds(entries: &replica::rules::json::Value) -> std::collections::BTreeSet<String> {
    entries
        .obj()
        .unwrap_or(&[])
        .iter()
        .filter_map(|(_, e)| {
            e.get("geometry")?.get("held_mm")?;
            Some(e.get("kind")?.str()?.to_owned())
        })
        .collect()
}

/// The kinds that are closed containers ([`crate::closed::Closed::closes`]): what is in one is kept from the public,
/// so a refusal never names it (#8717).
pub fn closed_kinds(entries: &replica::rules::json::Value) -> std::collections::BTreeSet<String> {
    entries
        .obj()
        .unwrap_or(&[])
        .iter()
        .filter(|(_, e)| crate::closed::Closed::closes(e))
        .filter_map(|(_, e)| Some(e.get("kind")?.str()?.to_owned()))
        .collect()
}

/// A stored box closes movement independently of the kind's current entry, including malformed values.
pub fn stored_held_box(tree: &Tree, part: Id) -> bool {
    tree.handle(part)
        .and_then(|h| tree.node(h))
        .is_some_and(|n| n.fields().contains_key(&replica::kinds::solid::F_HELD_BOX))
}

/// A refused new held-box track must leave an executable way to release its crew.
pub fn held_way_unproven(activity: Id, held: bool, standing: Option<Id>) -> Refusal {
    let next = if held {
        "carry:set-down"
    } else {
        "activity:leave"
    };
    let next = match standing {
        Some(part) => format!("part:unseat {} {}", show(activity), show(part)),
        None => format!("{next} {}", show(activity)),
    };
    refusal(
        "part.way-unproven",
        format!("held-box motion is not admitted; next: {next}"),
    )
}

/// Stored geometry on an existing standing hold has no proved release yet. Keep that limitation visible;
/// Leave cannot be advertised when it would remove the part's support.
pub fn held_part_unproven(
    tree: &Tree,
    activity: Id,
    part: Id,
    held: bool,
    standing: Option<Id>,
) -> Refusal {
    if stored_held_box(tree, part)
        && tree
            .handle(activity)
            .and_then(|h| tree.node(h))
            .is_some_and(|n| n.parent() == Some(part))
    {
        return refusal(
            "part.way-unproven",
            "held-box motion is not admitted; the standing part remains supported, but its stored held geometry has no proved release",
        );
    }
    held_way_unproven(activity, held, standing)
}

/// The crews' seating in a running world.
pub struct Assembly {
    /// Kinds whose held-box tracks stay closed until every reader and sweep is proved.
    pub held_boxes: std::collections::BTreeSet<String>,
    /// The kinds that are closed containers ([`closed_kinds`]).
    pub closed: std::collections::BTreeSet<String>,
    seating: Seating,
    /// The kinds a slot seats turned either way ([`symmetric_kinds`]).
    pub symmetric: std::collections::BTreeSet<String>,
    /// The turn each slot that declares one seats its part at ([`slot_turns`]).
    pub slot_turns: BTreeMap<(String, u64), i64>,
    /// The part each crew holds in its slot, taken and committed (or waiting to be).
    pub held: BTreeMap<Id, Id>,
    pub(crate) approaches: BTreeMap<Id, Admitted>,
    /// What each crew's last refused put was tested against, with that refusal (#8717, [`Assembly::state`]).
    stated: BTreeMap<Id, Stated>,
    /// The crews that cannot go on (#8717 part 1b, [`Assembly::stalls`]).
    stalls: Stalls,
    /// The places passed over, by plan and place ([`Assembly::skip`]).
    skipped: BTreeMap<(Id, u64), Skipped>,
    /// Each crew whose carriers have not all come to their places by its part (#8717, [`Assembly::settling`]).
    sent: BTreeMap<Id, Settling>,
    setting: BTreeMap<Id, Setting>,
    /// Seatings written at their track's end and waiting for their commit.
    committing: BTreeMap<Id, Setting>,
    /// Takes and seatings waiting for their commit, in order.
    pub ready: Vec<Ready>,
    /// Seatings refused when their track ended: the intent, its Soul and why.
    pub refused: Vec<(Id, Id, Refusal)>,
    /// Seatings refused at their track's end or at their commit, by crew: to be stopped ([`Assembly::stop`]).
    pub stopped: Vec<(Id, Setting)>,
    /// Entries written at a track's end (the node at rest at the slot), by intent and Soul, for the engine to send.
    pub moved: Vec<((Id, Id), Vec<Effect>)>,
    /// Crews' nodes going back to where their set-in started: the setting, when each gets there, and where and when
    /// its way back began.
    returning: BTreeMap<Id, (Setting, Micros, (Vec3, Quat), Micros)>,
    /// Whether the start's pass over the bays' waits ran ([`Assembly::start_waits`]).
    waits_started: bool,
}

/// What slot `slot` of `node` holds on `tree`, if anything (#5373).
pub fn in_slot(tree: &Tree, node: Id, slot: u64) -> Option<Id> {
    let h = tree.handle(node)?;
    tree.children(h)?
        .iter()
        .filter_map(|c| tree.node(*c))
        .find(|n| n.slot() == Some(slot))
        .map(|n| n.id())
}

fn kind_of(tree: &Tree, id: Id) -> R<Name> {
    tree.handle(id)
        .and_then(|h| tree.node(h))
        .map(|n| n.kind().clone())
        .ok_or_else(|| refusal("part-missing", show(id)))
}

/// `reach.too-high` when a part `above` µm over its carriers' feet is beyond their standing `reach`.
fn within_reach(above: i64, reach: i64) -> R<()> {
    if above > reach {
        return Err(refusal(
            "reach.too-high",
            format!("{above} µm above its carriers' feet, standing reach {reach} µm"),
        ));
    }
    Ok(())
}

/// A carrier holding a crew's part, for the reach of its grip (#5067 item 3): its body, where its feet are on the crew's
/// ground, its standing reach, and where it holds the part in the crew's node's frame (µm).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Carrier {
    pub body: Id,
    pub feet: Vec3,
    pub reach: i64,
    pub grip: Vec3,
    /// Both contact points in the same frame, when its grip's entry authors them ([`authored_hands`]). Admission
    /// checks each, not just their middle.
    pub hands: Option<[Vec3; 2]>,
}

/// Whether hold `h`'s two hands are its grip's authored pair (`hand_offsets_mm`, #7755). Only an authored pair is
/// judged hand by hand ([`Carrier::hands`]); default contacts, 0.1 m either side along the load, are judged at their
/// middle, as the load's own places are made (`Load::reach`, `Load::hold_along`), so a crew at them is not refused.
pub fn authored_hands(grips: &[Grip], h: &grips::Hold) -> bool {
    let Some([a, b]) = grips
        .iter()
        .find(|g| g.name == h.grip)
        .and_then(|g| g.hand_offsets)
    else {
        return false;
    };
    let [p, q] = h.hands;
    let (d, o) = (
        [q.x - p.x, q.y - p.y, q.z - p.z],
        [b.x - a.x, b.y - a.y, b.z - a.z],
    );
    d == o || d == o.map(|v| -v)
}

/// `part.grip-out-of-reach`, naming the first of `carriers` that would not reach where it holds the part with the crew's
/// node at `node` (on the crew's ground, µm): more than [`GRIP_REACH`] from it on the plan, or it more than the
/// carrier's standing reach above its feet.
pub fn out_of_reach(carriers: &[Carrier], node: (Vec3, Quat)) -> R<()> {
    for c in carriers {
        for grip in c.hands.unwrap_or([c.grip; 2]) {
            let g = node
                .1
                .rotate(grip)
                .map_err(|e| refusal("part-pose", format!("{e:?}")))?;
            let at = Vec3::new(node.0.x + g.x, node.0.y + g.y, node.0.z + g.z);
            let (dx, dz) = (i128::from(at.x - c.feet.x), i128::from(at.z - c.feet.z));
            let squared = dx * dx + dz * dz;
            let off = squared.isqrt();
            let up = at.y - c.feet.y;
            let beyond = if c.hands.is_some() {
                squared > i128::from(GRIP_REACH).pow(2)
            } else {
                off > i128::from(GRIP_REACH)
            };
            if beyond || up > c.reach {
                return Err(refusal(
                    "part.grip-out-of-reach",
                    format!(
                        "{} would stand {} mm from its grip, {} mm below it; at most {} mm and {} mm",
                        show(c.body),
                        off / 1000,
                        up / 1000,
                        GRIP_REACH / 1000,
                        c.reach / 1000
                    ),
                ));
            }
        }
    }
    Ok(())
}

/// A carrier's walk beside its crew's part on a set-in track or its way back (#5067): its body, where it stands when
/// the track starts and when it ends, on the crew's ground (µm), and its pace, µm a second. The world carries its
/// body along that straight line (`sim::controller::Track`), never a jump.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Walk {
    pub body: Id,
    pub from: Vec3,
    pub to: Vec3,
    pub speed: i64,
}

impl Walk {
    /// The same walk the other way, in `span` µs: the way back of a seating refused.
    pub fn back(&self, span: Micros) -> Walk {
        Walk {
            body: self.body,
            from: self.to,
            to: self.from,
            speed: pace(self.from, self.to, span),
        }
    }
}

/// The pace, µm a second, that takes a body from `a` to `b` on the plan [`WALK_EARLY`] before `span` µs are over.
pub(crate) fn pace(a: Vec3, b: Vec3, span: Micros) -> i64 {
    let far = (i128::from(b.x - a.x).pow(2) + i128::from(b.z - a.z).pow(2)).isqrt();
    let time = i128::from((span - WALK_EARLY).max(WALK_EARLY));
    // Rounded up: never a step late.
    i64::try_from((far * 1_000_000 + time - 1) / time)
        .unwrap_or(i64::MAX)
        .max(1)
}

/// Who stands and who walks on a set-in track from `from` to `to` (the crew's node's position at each end, its turn
/// `turn` all the way), of `carriers`, the crew's `ends` its front and its back (#5067, see the module's notes).
/// `walkable(body, a, b)`: whether `body` may walk the straight way from `a` to `b` on its ground now. Each walk from
/// where the carrier stands to the same place from the part at the track's end; its pace is set by the track's time
/// ([`Walk::back`], [`Assembly::put`]). `part.grip-out-of-reach`, naming the carrier, when one is out of reach where
/// the track starts, or could neither stand within reach to its end nor walk beside the part.
pub fn ways(
    carriers: &[Carrier],
    ends: [Id; 2],
    from: Vec3,
    to: Vec3,
    turn: Quat,
    walkable: &dyn Fn(Id, Vec3, Vec3) -> bool,
) -> R<Vec<Walk>> {
    ways_turning(carriers, ends, from, to, (turn, turn), walkable)
}

/// [`ways`] for a set-in whose node turns from `turns.0` where it starts to `turns.1` where it ends (#5067: the part
/// seated turned as its slot is): each carrier's reach at the end is judged with the end's turn.
pub fn ways_turning(
    carriers: &[Carrier],
    ends: [Id; 2],
    from: Vec3,
    to: Vec3,
    (turn, end_turn): (Quat, Quat),
    walkable: &dyn Fn(Id, Vec3, Vec3) -> bool,
) -> R<Vec<Walk>> {
    out_of_reach(carriers, (from, turn))?;
    let turn = end_turn;
    let (dx, dz) = (to.x - from.x, to.z - from.z);
    let far = (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt();
    if far <= i128::from(WALK_LEAST) {
        // A set-in this short walks nobody beside the part; one a few centimetres out of reach where it ends steps toward
        // its hold, as on a longer track (#5528, [`step_in`]): a set-down where its crew stands moves the part off its
        // carriers by as much as that (#7233: a free set-down left a carrier 711 mm from its hold where it ended).
        let mut walks = Vec::new();
        for c in carriers {
            let Err(r) = out_of_reach(&[*c], (to, turn)) else {
                continue;
            };
            match step_in(c, (to, turn)).filter(|p| walkable(c.body, c.feet, *p)) {
                Some(p) => walks.push(Walk {
                    body: c.body,
                    from: c.feet,
                    to: p,
                    speed: 0,
                }),
                None => return Err(r),
            }
        }
        return Ok(walks);
    }
    let mut walks = Vec::new();
    for c in carriers {
        let beside = Vec3::new(c.feet.x + dx, c.feet.y, c.feet.z + dz);
        let stands = out_of_reach(&[*c], (to, turn));
        let walks_it = match (ends.contains(&c.body), &stands) {
            // The front and the back stand when they can.
            (true, Ok(())) => false,
            // #7755: one whose hold's middle is in reach where the track ends but not one hand steps toward that hand
            // (below, #5528), as it would stand, rather than walk the track beside the part.
            (true, Err(_))
                if out_of_reach(&[Carrier { hands: None, ..*c }], (to, turn)).is_ok()
                    && step_in(c, (to, turn)).is_some_and(|p| walkable(c.body, c.feet, p)) =>
            {
                false
            }
            _ => walkable(c.body, c.feet, beside),
        };
        if walks_it {
            walks.push(Walk {
                body: c.body,
                from: c.feet,
                to: beside,
                speed: 0,
            });
        } else if let Err(r) = stands {
            // #5528: one a few centimetres out of reach where the track ends (its walk ended that far off its mark)
            // steps toward its hold, there, until it is [`STEP_MARGIN`] inside its reach, over ground it can walk.
            if let Some(p) = step_in(c, (to, turn))
                && walkable(c.body, c.feet, p)
            {
                walks.push(Walk {
                    body: c.body,
                    from: c.feet,
                    to: p,
                    speed: 0,
                });
                continue;
            }
            // #7181: its place beside the part where the track ends is no ground it can walk (a body's room from a
            // post beside the place the part goes, say): it walks instead to the nearest place beyond it on its own
            // line from its hold, still within reach at every tick.
            if let Some(p) = step_beyond(c, (to, turn), beside, &|p| walkable(c.body, c.feet, p)) {
                walks.push(Walk {
                    body: c.body,
                    from: c.feet,
                    to: p,
                    speed: 0,
                });
                continue;
            }
            return Err(refusal(
                r.name,
                format!(
                    "{}; and the way beside the part, to ({}, {}) mm, is not ground it can walk",
                    r.detail,
                    beside.x / 1000,
                    beside.z / 1000
                ),
            ));
        }
    }
    Ok(walks)
}

/// The farthest a carrier steps toward its hold where a set-in ends, µm (#5528): a crew walk ends within 0.3 m of its
/// goal; one farther off is refused as before.
const STEP_IN: i64 = 300_000;
/// How far inside its reach a carrier stepping toward its hold stops, µm (#5528): its step is no longer than it
/// needs; the world carries it there exactly.
const STEP_MARGIN: i64 = 10_000;

/// Where carrier `c`, out of reach of its hold with the crew's node at `node`, stands [`STEP_MARGIN`] inside its reach
/// on the straight way from its feet toward the hold on the plan (#5528); none when that is more than [`STEP_IN`] away
/// or the hold is above its standing reach. The hold is its hand contact farthest from its feet (#7755: both reach).
fn step_in(c: &Carrier, node: (Vec3, Quat)) -> Option<Vec3> {
    let off = |a: &Vec3| i128::from(c.feet.x - a.x).pow(2) + i128::from(c.feet.z - a.z).pow(2);
    let at = c
        .hands
        .unwrap_or([c.grip; 2])
        .into_iter()
        .map(|h| {
            let g = node.1.rotate(h).ok()?;
            Some(Vec3::new(node.0.x + g.x, node.0.y + g.y, node.0.z + g.z))
        })
        .collect::<Option<Vec<_>>>()?
        .into_iter()
        .max_by_key(off)?;
    if at.y - c.feet.y > c.reach {
        return None;
    }
    let (dx, dz) = (c.feet.x - at.x, c.feet.z - at.z);
    let off = i64::try_from((i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt()).ok()?;
    let want = GRIP_REACH - STEP_MARGIN;
    if off <= want || off - want > STEP_IN {
        return None;
    }
    let p = Vec3::new(at.x + dx * want / off, c.feet.y, at.z + dz * want / off);
    out_of_reach(&[Carrier { feet: p, ..*c }], node)
        .is_ok()
        .then_some(p)
}

/// How far a part's hold moves on a set-in while a carrier who walks beside it has arrived and stands, µm: the track's
/// pace over [`WALK_EARLY`] (#7181).
const STEP_LEAD: i64 = SET_IN_PACE * WALK_EARLY / 1_000_000;

/// Where carrier `c` walks on a set-in when its place `beside` the part where the track ends (its place from the part
/// kept, the crew's node at `node`) is no ground it may walk to (#7181): the first point beyond `beside` on the line
/// from its hold through it, every [`STEP_OUT_BY`] up to [`STEP_IN`] farther, that it may walk to straight from its
/// feet (`walked`) and from which it still reaches its hold ([`STEP_MARGIN`] and [`STEP_LEAD`] inside its reach). The
/// line from its hold is the line it already stands on from the part (an end carrier's along the part, a side
/// carrier's across it), so it keeps its hold and its side, and stands only farther from what it may not walk on.
/// None when there is no such point, or its hold is above its standing reach.
///
/// In reach at every tick of the set-in: it starts in reach (the put checks every carrier where the track starts),
/// its walk and its hold's track are both straight, so how far apart they are is largest at an end of the walk; it
/// arrives [`WALK_EARLY`] before the track ends, and its hold comes at most [`STEP_LEAD`] nearer in that time, which
/// its place keeps in hand.
pub(crate) fn step_beyond(
    c: &Carrier,
    node: (Vec3, Quat),
    beside: Vec3,
    walked: &dyn Fn(Vec3) -> bool,
) -> Option<Vec3> {
    let g = node.1.rotate(c.grip).ok()?;
    let at = Vec3::new(node.0.x + g.x, node.0.y + g.y, node.0.z + g.z);
    if at.y - beside.y > c.reach {
        return None;
    }
    let (dx, dz) = (
        i128::from(beside.x) - i128::from(at.x),
        i128::from(beside.z) - i128::from(at.z),
    );
    let off = (dx * dx + dz * dz).isqrt();
    if off == 0 {
        return None;
    }
    let most = i128::from(GRIP_REACH - STEP_MARGIN - STEP_LEAD).min(off + i128::from(STEP_IN));
    let mut r = off + i128::from(STEP_OUT_BY);
    while r <= most {
        let p = Vec3::new(
            at.x + i64::try_from(dx * r / off).ok()?,
            beside.y,
            at.z + i64::try_from(dz * r / off).ok()?,
        );
        if out_of_reach(&[Carrier { feet: p, ..*c }], node).is_ok() && walked(p) {
            return Some(p);
        }
        r += i128::from(STEP_OUT_BY);
    }
    None
}

/// Where an unseat's end standing at `feet` stands squared onto its part's line (#7310), on the plan at its height:
/// on the part's long `axis` through its `middle`, on its hold's (`hold`) side, as far from the middle as it stands, but
/// never nearer than its own place (its hold put on that line, pushed out by the load's reach of that end, `reach`:
/// the load's [`Load::reach`], the back's for the axis' minus side, the front's for its plus side). A walk to its place
/// ends some centimetres off it, and where the place is no ground (a rack beam's, by an upright) beyond it.
pub(crate) fn end_place(
    hold: Vec3,
    middle: Vec3,
    axis: [i64; 2],
    reach: [i64; 2],
    feet: Vec3,
) -> Option<Vec3> {
    let n = (i128::from(axis[0]).pow(2) + i128::from(axis[1]).pow(2)).isqrt();
    if n == 0 {
        return None;
    }
    let along = |p: Vec3| {
        (i128::from(p.x - middle.x) * i128::from(axis[0])
            + i128::from(p.z - middle.z) * i128::from(axis[1]))
            / n
    };
    let (h, stands) = (along(hold), along(feet));
    let out = match h < 0 {
        true => (h - i128::from(reach[0])).min(stands),
        false => (h + i128::from(reach[1])).max(stands),
    };
    let at = |m: i64, a: i64| m + i64::try_from(out * i128::from(a) / n).unwrap_or(0);
    Some(Vec3::new(
        at(middle.x, axis[0]),
        feet.y,
        at(middle.z, axis[1]),
    ))
}

/// Where an unseat's end carrier `c` stands to take its part out (#7310), the crew's node holding the part at `node`:
/// none when it may stay where it stands. An end off its own `place` on the part's line (a walk to it ends within
/// some centimetres) walks to it when the way there is `ground`: the crew holds the part along its carriers' line,
/// and ends standing crooked would turn the part as it is carried, deeper into what it was seated between. Then, its
/// way `across` the part's line not ground (each way from its place as far as `across` says, the part's half width and
/// a side carrier's reach beside it: where its crew's sides stand to carry it, the way the crew turns or sidesteps
/// out), the first point beyond its place on its line from its hold whose way across is ground and from which it
/// reaches its hold ([`step_beyond`], as a set-in's end is stepped where it ends, #7181), its straight way there
/// `ground` too: an end gripped at its place between what stands at the part's ends (posts, uprights) is walked out
/// past their room as the part comes out, so the crew leaves square. With no such point in reach it stays at its
/// place, as before.
pub(crate) fn unseat_place(
    c: &Carrier,
    node: (Vec3, Quat),
    place: Option<Vec3>,
    across: [i64; 2],
    ground: &dyn Fn(Vec3, Vec3) -> bool,
) -> Option<Vec3> {
    let clear = |p: Vec3| {
        [1, -1]
            .into_iter()
            .all(|s| ground(p, Vec3::new(p.x + s * across[0], p.y, p.z + s * across[1])))
    };
    let near = |p: &Vec3| on_plan(c.feet, *p) <= i128::from(STEP_IN);
    let reaches = |p: &Vec3| out_of_reach(&[Carrier { feet: *p, ..*c }], node).is_ok();
    let base = place
        .filter(|p| *p != c.feet && near(p) && reaches(p) && ground(c.feet, *p))
        .unwrap_or(c.feet);
    let moved = (base != c.feet).then_some(base);
    if clear(base) {
        return moved;
    }
    let at = Carrier { feet: base, ..*c };
    step_beyond(&at, node, base, &|p| ground(c.feet, p) && clear(p)).or(moved)
}

/// Where an unseat's two ends (`old`: front, back) take their part from (#7310): where `walks` (some of the ends', from
/// [`Assembly::unseat_steps`]) take them, when neither end is `busy` (already carried on a track, mid-walk: a second
/// track would replace it) and the take is `admitted` from there; else where they stand, with no walk. An unseat the
/// world takes from where its ends stand is never refused for where they would go.
pub(crate) fn unseat_ends(
    old: [(Id, Vec3); 2],
    walks: Vec<Walk>,
    busy: bool,
    admitted: &mut dyn FnMut([Vec3; 2]) -> bool,
) -> ([Vec3; 2], Vec<Walk>) {
    let at = |(b, p): (Id, Vec3)| walks.iter().find(|w| w.body == b).map_or(p, |w| w.to);
    let new = [at(old[0]), at(old[1])];
    match busy || walks.is_empty() || !admitted(new) {
        true => ([old[0].1, old[1].1], Vec::new()),
        false => (new, walks),
    }
}

/// The farthest beyond its base point a carrier is stepped to be clear of the ground its crew's part will cut, µm
/// (#5612): the world moves a body to a place its Soul did not name no farther than this.
pub(crate) const STEP_OUT: i64 = 100_000;
/// How far apart the points [`clear_out`] tries are, µm.
const STEP_OUT_BY: i64 = 10_000;

/// The turns from a base's own line out of a cut that [`clear_out`] tries next, as cosine and sine in millionths: 15°
/// to 90° each way (#7187). A carrier beside the end of a long, thin part stands almost on the part's long line from
/// its middle, so that line runs along the part's side, not away from it: a body 0.34 m beside a bent's post was still
/// inside its cut 100 mm out along it, while 80 mm out along it turned 15° away from the bent is clear.
const TURNS: [(i128, i128); 6] = [
    (965_926, 258_819),
    (866_025, 500_000),
    (707_107, 707_107),
    (500_000, 866_025),
    (258_819, 965_926),
    (0, 1_000_000),
];

/// The first point clear of the ground a crew's part will cut for a carrier whose own places are inside it (#5612):
/// for each of `bases` in order (its place in the crew, else where it would stand) that is itself `inside` the cut,
/// every [`STEP_OUT_BY`] out from it along the plan's line from the crew's `middle` through it, at most [`STEP_OUT`]
/// beyond it; when no base has such a point on its own line, the same along that line turned each way by each of
/// [`TURNS`] in turn (#7187). A point is taken when it is not `inside`, the carrier `reaches` its hold from it (asked
/// only when there is a hold to reach) and it may be `walked` to. The base itself is never taken: it is what the
/// caller tried first. A base on the middle has no line out. None when there is no such point: nothing is moved here.
pub(crate) fn clear_out(
    middle: Vec3,
    bases: &[Vec3],
    inside: &dyn Fn(Vec3) -> R<bool>,
    reaches: Option<&dyn Fn(Vec3) -> bool>,
    walked: &dyn Fn(Vec3) -> R<bool>,
) -> R<Option<Vec3>> {
    let mut lines = Vec::new();
    for base in bases {
        let (dx, dz) = (
            i128::from(base.x) - i128::from(middle.x),
            i128::from(base.z) - i128::from(middle.z),
        );
        if dx == 0 && dz == 0 || !inside(*base)? {
            continue;
        }
        lines.push((*base, dx, dz));
    }
    let turned = TURNS.iter().flat_map(|&(c, s)| [(c, s), (c, -s)]);
    for (c, s) in [(1_000_000, 0)].into_iter().chain(turned) {
        for &(base, dx, dz) in &lines {
            let (tx, tz) = ((dx * c - dz * s) / 1_000_000, (dx * s + dz * c) / 1_000_000);
            let len = (tx * tx + tz * tz).isqrt();
            if len == 0 {
                continue;
            }
            for k in 1..=STEP_OUT / STEP_OUT_BY {
                // Rounded toward the base: never beyond the cap.
                let out = |d: i128| (d * i128::from(k * STEP_OUT_BY) / len) as i64;
                let p = Vec3::new(base.x + out(tx), base.y, base.z + out(tz));
                if !inside(p)? && reaches.is_none_or(|r| r(p)) && walked(p)? {
                    return Ok(Some(p));
                }
            }
        }
    }
    Ok(None)
}

/// How far along its own line [`retake_point`] looks from a carrier's base, either way, µm.
const RETAKE_MOST: i64 = 1_000_000;

/// #7579: where a carrier whose place where its part goes will not do (inside its own class's cut of the part there
/// with no step within the cap, or ground it cannot walk to or a place out of its reach) could stand instead, for a
/// take again. Points on its own line from the crew's `middle` through `base` (its place, else where it would stand),
/// nearest first, either way, up to [`RETAKE_MOST`]: a take keeps each carrier where it stood from the part, and a part
/// taken lying and put standing keeps only that line's share of where it stood (#7566's panel). A point is taken when
/// it is not `inside` the cut, the carrier `reaches` its hold from it, and it is `walkable` from where it stands; then
/// [`sim::orders::ARRIVED`] further out when that is too, so a walk that ends that short of it still ends clear. None
/// when there is no such point.
fn retake_point(
    middle: Vec3,
    base: Vec3,
    inside: &dyn Fn(Vec3) -> R<bool>,
    reaches: &dyn Fn(Vec3) -> bool,
    walkable: &dyn Fn(Vec3) -> bool,
) -> R<Option<Vec3>> {
    let (dx, dz) = (
        i128::from(base.x) - i128::from(middle.x),
        i128::from(base.z) - i128::from(middle.z),
    );
    let len = (dx * dx + dz * dz).isqrt();
    if len == 0 {
        return Ok(None);
    }
    let at = |d: i64| {
        let out = |v: i128| (v * i128::from(d) / len) as i64;
        Vec3::new(base.x + out(dx), base.y, base.z + out(dz))
    };
    let fits = |p: Vec3| -> R<bool> { Ok(!inside(p)? && reaches(p) && walkable(p)) };
    for k in 0..=RETAKE_MOST / STEP_OUT_BY {
        for d in [k * STEP_OUT_BY, -k * STEP_OUT_BY] {
            if !fits(at(d))? {
                continue;
            }
            let more = at(d + d.signum() * sim::orders::ARRIVED);
            return Ok(Some(if d != 0 && fits(more)? { more } else { at(d) }));
        }
    }
    Ok(None)
}

/// #7579: what a crew whose put is refused for its own carriers does next, never the same put again. `stuck`: each
/// such carrier, its body, the point where it could stand for a take again where the part is now ([`retake_point`],
/// carried back from where the part would go), else the largest smaller class that would fit, or none. Set down
/// (straight down), each walks to its point (`walk to x,z`, metres) and the crew takes the part again: a take keeps
/// each where it stood from the part, and so does the same put after it. Kept short: a refusal's detail is cut at
/// [`replica::intents::DETAIL_MOST`] bytes. A carrier no point fits names the class that would; where none would, the
/// part goes to another place.
fn retake_words(
    activity: Id,
    part: Id,
    again: &str,
    stuck: &[(Id, Result<Vec3, Option<replica::kinds::sizes::Size>>)],
) -> String {
    let crew = show(activity);
    let mut walks = Vec::new();
    for (body, way) in stuck {
        match way {
            Ok(p) => walks.push(format!(
                "{} walk to {},{}",
                show(*body),
                metres(p.x),
                metres(p.z)
            )),
            Err(Some(class)) => {
                return format!(
                    "next: carry set-down {crew}; {} cannot stand clear of it there: a {} body would, in its place",
                    show(*body),
                    class.name()
                );
            }
            Err(None) => {
                return format!(
                    "next: carry {crew} to another place, then part put there: no body of any class can stand clear \
                     of it at {again}"
                );
            }
        }
    }
    format!(
        "next: carry set-down {crew}, then {}, then part take {crew} {}, then the same put",
        walks.join(", "),
        show(part)
    )
}

/// What is round a crew whose put tries a point of [`clear_out`] (#5612), read only then.
pub struct Around<'a> {
    /// An admitted pass needs exact footing everywhere it could stop.
    pub level: &'a dyn Fn(&Walk) -> bool,
    /// A body as the world's controller has it: whether it lies, and its build; none when it has no such body.
    pub body: &'a dyn Fn(Id) -> Option<(bool, replica::kinds::sizes::Build)>,
    /// Whether a body of the given radius (mm, its size class's) may go straight from one point to the other, on the
    /// crew's ground, through no box at a body's height ([`walk_clear`] of the ground's fixed geometry with every part
    /// seated on it, in whatever holds it).
    pub clear: &'a dyn Fn(&Tree, Vec3, Vec3, i64) -> bool,
}

/// The radius of `body`'s size class, mm, as the world's controller has its build (#7230): a step is judged by the
/// carrier's own class, as the walkers' map cuts round it; standard for a body it has no build for.
fn radius_of(around: &Around, body: Id) -> i64 {
    (around.body)(body)
        .map_or(replica::kinds::sizes::Size::Standard, |(_, b)| b.size)
        .radius_mm()
}

/// How far apart the points of a walk to a new point are asked of the ground, µm (#5612): what the ground leaves out
/// between two of them would be a sliver this wide.
const GROUND_STEP: i64 = 5_000;
/// How far apart the points of a walk [`walk_clear`] reads are, µm.
const BOX_STEP: i64 = 25_000;

/// How far apart two points are on the plan, µm.
fn on_plan(a: Vec3, b: Vec3) -> i128 {
    let d = |p: i64, q: i64| (i128::from(p) - i128::from(q)).pow(2);
    (d(a.x, b.x) + d(a.z, b.z)).isqrt()
}

/// The points from `a` to `b` in `n` equal steps on the plan, both ends included.
fn along(a: Vec3, b: Vec3, step: i64) -> Vec<Vec3> {
    let n = on_plan(a, b) / i128::from(step) + 1;
    let at = |u: i64, v: i64, k: i128| u + ((i128::from(v) - i128::from(u)) * k / n) as i64;
    (0..=n)
        .map(|k| Vec3::new(at(a.x, b.x, k), a.y, at(a.z, b.z, k)))
        .collect()
}

/// The name of a refusal for a way that is not clear. Written here and nowhere else in the engine's source but at the
/// sites [`tests::a_blocked_way_is_named_in_one_place`] lists as still to be converted (#8717).
pub const WAY_BLOCKED: &str = "part.way-blocked";

/// A refusal with what it was tested against, stated where it is made (#8717): the fact is never read back from the
/// refusal's name or words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stated {
    pub refusal: Refusal,
    pub tested: Option<Tested>,
}

/// Why a crew that carries its part cannot go on (#8717 part 1b): the one cause that is bounded now. Part 2 adds a
/// body in the way and a carrier that never settles, each with its own length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stall {
    /// Its put is refused for what is at rest and cannot be carried away.
    AtRest,
}

/// How long a crew's put may be refused for what is at rest and cannot be carried away before the world sets its
/// part down and passes the place over, µs of world time.
pub(crate) const STALLED_AT_REST: Micros = 10_000_000;

/// A crew that cannot go on: why, since when (a tick's start), and how long that may last (none: for good).
struct Stalled {
    cause: Stall,
    since: Micros,
    bound: Option<Micros>,
}

/// The crews that cannot go on, since when and why, and the least distance each crew's part has been from its place
/// since the crew took it, µm on the plan: never reset while the crew is.
#[derive(Default)]
struct Stalls {
    stalled: BTreeMap<Id, Stalled>,
    least: BTreeMap<Id, i64>,
}

impl Stalls {
    /// [`Assembly::stalls`].
    fn refused(
        &mut self,
        activity: Id,
        now: Micros,
        cause: Option<(Stall, Option<Micros>)>,
        distance: i64,
        nearer: i64,
    ) -> bool {
        let least = self.least.entry(activity).or_insert(i64::MAX);
        let came_nearer = *least != i64::MAX && distance < least.saturating_sub(nearer);
        *least = (*least).min(distance);
        let Some((cause, bound)) = cause else {
            self.stalled.remove(&activity);
            return false;
        };
        let s = self.stalled.entry(activity).or_insert(Stalled {
            cause,
            since: now,
            bound,
        });
        if s.cause != cause || came_nearer {
            *s = Stalled {
                cause,
                since: now,
                bound,
            };
        }
        s.bound.is_some_and(|b| now - s.since >= b)
    }

    fn ended(&mut self, activity: Id) {
        self.stalled.remove(&activity);
        self.least.remove(&activity);
    }
}

/// Where a thing was when a place was passed over for it: its parent, its slot and its pose there.
type Rested = (Option<Id>, Option<u64>, Vec3, Quat);

/// A place passed over (#8717 part 1b): what the build says of it, the thing its fact names with where that was at the
/// refusing pass, and the joins of the build's members then. Kept in memory only.
struct Skipped {
    said: Stated,
    thing: Option<(Id, Option<Rested>)>,
    joins: std::collections::BTreeSet<Id>,
}

fn rested(tree: &Tree, thing: Id) -> Option<Rested> {
    let n = tree.node(tree.handle(thing)?)?;
    let p = n.place()?;
    Some((n.parent(), n.slot(), p.position, p.orientation))
}

/// A crew that holds its part and has a carrier still on its way to its place by it (#8717): since when, and what the
/// build says of that once it says it.
struct Settling {
    since: Micros,
    said: Option<Stated>,
}

/// The one place a way that is not clear is refused ([`WAY_BLOCKED`], #8717), with what it was tested against
/// (`tested`: None where the check cannot say). `words` name a body only where a body is the cause.
pub fn way_blocked(tested: Option<Tested>, words: impl Into<String>) -> Stated {
    Stated {
        refusal: refusal(WAY_BLOCKED, words),
        tested,
    }
}

/// What a pass that is not clear states (#8717), where both facts are in hand. `fixed`: the ground, fixed geometry or
/// a thing at rest stops it, `met` the thing where one child of the ground does. `read`: the bodies round it were
/// read; `body`: the one in the way, with the closed container it is in, if any. A thing at rest is stated first, and
/// "no body" is said only when the bodies were read and none is in the way. A body in a closed container is never
/// named: the container is, as a thing in the way. The walker is the one that moves and is never the cause.
fn pass_stated(
    walker: Id,
    fixed: bool,
    met: Option<(Id, bool)>,
    read: bool,
    body: Option<(Id, Option<Id>)>,
) -> Stated {
    let walker = show(walker);
    match (fixed, body) {
        (true, _) => {
            let what = match met {
                Some((thing, true)) => {
                    format!("{} is in its way and can be carried away", show(thing))
                }
                Some((thing, false)) => format!("{} is in its way", show(thing)),
                None => "the ground or a thing at rest is in its way".to_owned(),
            };
            let none = if read && body.is_none() {
                ", no body"
            } else {
                ""
            };
            way_blocked(
                Some(Tested::AtRest {
                    thing: met.map(|m| m.0),
                    loose: met.is_some_and(|m| m.1),
                }),
                format!("{walker} needs room to pass: {what}{none}"),
            )
        }
        (false, Some((_, Some(container)))) => way_blocked(
            Some(Tested::AtRest {
                thing: Some(container),
                loose: false,
            }),
            format!(
                "{walker} needs room to pass: {} is in its way",
                show(container)
            ),
        ),
        (false, Some((body, None))) => way_blocked(
            Some(Tested::Body(body)),
            format!("{walker} needs room to pass {}", show(body)),
        ),
        // The bodies round it could not be read: no fact is stated.
        (false, None) => way_blocked(None, format!("{walker} needs room to pass")),
    }
}

/// The thing at rest on `ground` that a body of `radius` (mm) meets walking straight from `a` to `b`
/// ([`walk_clear`]), and whether its kind can be carried away (#8717): of the ground's children, each read as the
/// ground's own scene reads it ([`sim::ground::scene::Scene::of_child`], a box over the ground under it as
/// [`Fixed::of`] has it), the one with the lowest id. None where no one child's boxes stop the walk (the ground
/// itself, a building's floor, a part seated in a slot): the refusal then names no thing. It names; it admits nothing.
fn met_at_rest(tree: &Tree, ground: Id, a: Vec3, b: Vec3, radius: i64) -> Option<(Id, bool)> {
    use sim::ground::scene::{Scene, Terrain, carried};
    let gh = tree.handle(ground)?;
    let terrain = Terrain::of(tree, ground).ok()?;
    let t = terrain.as_ref();
    let mut met: Option<(Id, bool)> = None;
    for &c in tree.children(gh)? {
        if carried(tree, c) {
            continue;
        }
        let Ok(scene) = Scene::of_child(tree, gh, c, t) else {
            continue;
        };
        let (mut quads, mut heights) = (Vec::new(), Vec::new());
        for s in &scene.solids {
            let m = s
                .ring
                .iter()
                .fold([0, 0], |a, p| [a[0] + p[0] / 4, a[1] + p[1] / 4]);
            let g = Terrain::ground(t, m[0], m[1], s.y0);
            if s.y1 > g {
                quads.push(s.ring);
                heights.push([s.y0 - g, s.y1 - g]);
            }
        }
        if quads.is_empty() || walk_clear(&Fixed::with_heights(quads, heights), a, b, radius) {
            continue;
        }
        let Some(id) = tree.node(c).map(|n| n.id()) else {
            continue;
        };
        if met.is_none_or(|(least, _)| id < least) {
            met = Some((id, scene.solids.iter().any(|s| s.loose)));
        }
    }
    met
}

/// Whether a body of `radius` (mm, its size class's: #7230) goes straight from `a` to `b` through none of `fixed`'s
/// boxes at a body's height (`BODY_LOW` to `BODY_HIGH` above the floor) (#5612). Read every [`BOX_STEP`] with half of
/// it added to the radius, so nothing between two points is missed.
pub fn walk_clear(fixed: &Fixed, a: Vec3, b: Vec3, radius: i64) -> bool {
    let band = [sim::ground::BODY_LOW * 1000, sim::ground::BODY_HIGH * 1000];
    let r = radius * 1000 + BOX_STEP / 2 + 1;
    along(a, b, BOX_STEP).iter().all(|p| {
        fixed.quads.iter().zip(&fixed.heights).all(|(q, [lo, hi])| {
            let meets = *lo < band[1] && *hi > band[0];
            !(meets && sim::ground::scene::within(q, [p.x, p.z], r))
        })
    })
}

/// Whether two carriers walking at once, each from its first point to its second in the same time, keep their room
/// (#5612): never nearer than two bodies' radii, or than they start when they start nearer, and at least two radii
/// apart where they end. Their way past each other is a straight line, so its nearest point is every moment's.
fn keep_apart(a: (Vec3, Vec3), b: (Vec3, Vec3), room: i128) -> bool {
    let past = |p: Vec3, q: Vec3| Vec3::new(p.x - q.x, 0, p.z - q.z);
    let (start, end) = (past(a.0, b.0), past(a.1, b.1));
    off_segment(Vec3::ZERO, start, end) >= room.min(on_plan(start, Vec3::ZERO))
        && on_plan(end, Vec3::ZERO) >= room
}

/// Another body on the ground, as a new point is judged against it (#5612): where it is, on the ground's plan, and how
/// far from there it reaches, µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Other {
    id: Id,
    /// The outermost closed container it is in, if any: the public sees that and never the body (#8717).
    within: Option<Id>,
    at: Vec3,
    reaches: i64,
}

/// Every body on `ground` but `crew`, at `now` ([`Other`]), on whatever floor or thing on it and at whatever height: a
/// body left out for its height could be stepped onto, as a carrier's own height changes along its walk and the crew's
/// carriers can stand at different ones. A moving one is where its last sample has carried it since. One that lies, or
/// is in a slot (seated, lying or riding), reaches its whole height and its radius from its node, whichever way it lies
/// and wherever along it its node is; any other its radius. None when a body cannot be placed or the controller has
/// none such: no new point is taken then, never a guess.
fn others(
    tree: &Tree,
    ground: Id,
    crew: &[Id],
    now: Micros,
    is_body: &dyn Fn(&str) -> bool,
    closed: &dyn Fn(&str) -> bool,
    around: &Around,
) -> Option<Vec<Other>> {
    let g = tree.handle(ground)?;
    let (mut out, mut stack) = (Vec::new(), vec![(g, None)]);
    while let Some((h, within)) = stack.pop() {
        let n = tree.node(h)?;
        let inside = within
            .or_else(|| closed(replica::world_model::plain(n.kind().as_str())).then_some(n.id()));
        stack.extend(tree.children(h)?.iter().map(|c| (*c, inside)));
        if h == g || !is_body(n.kind().as_str()) || crew.contains(&n.id()) {
            continue;
        }
        let place = n.place()?;
        let seated = n.slot().is_some();
        let at = match (seated, n.moved()) {
            (false, Some(m)) => {
                // A moving body writes a sample at least every 0.2 s of world time.
                let since = i128::from((now - m.at).clamp(0, 1_000_000));
                let on = |p: i64, v: i64| p + (i128::from(v) * since / 1_000_000) as i64;
                let q = place.position;
                let q = Vec3::new(on(q.x, m.linear.x), q.y, on(q.z, m.linear.z));
                let p = n.parent().and_then(|p| tree.handle(p))?;
                xform_to(tree, p, g).ok()?.point(q).ok()?
            }
            _ => xform_to(tree, h, g).ok()?.pos,
        };
        let (lies, build) = (around.body)(n.id())?;
        let radius = build.size.radius_mm() * 1000;
        let long = match lies || seated {
            true => build.height_mm * 1000,
            false => 0,
        };
        out.push(Other {
            id: n.id(),
            within,
            at,
            reaches: radius + long,
        });
    }
    Some(out)
}

/// The bodies round a crew's move, read when the first point of it is tried and never again ([`StepRule`]).
#[derive(Default)]
pub(crate) struct Seen(std::cell::OnceCell<Option<Vec<Other>>>);

/// One move of a crew's part, as a step of a carrier just clear of it ([`clear_out`]) is judged in it ([`may_step`],
/// #5612): the same for every carrier who steps in it.
pub(crate) struct StepRule<'a> {
    /// The crew's carriers, and which of them must reach their hold at every tick of the part's track.
    pub(crate) carriers: &'a [Carrier],
    pub(crate) holds: &'a dyn Fn(Id) -> bool,
    /// The crew's node where its track starts and where it ends, and how long the track takes, µs: every walk sets off
    /// as it starts, and ends [`WALK_EARLY`] before it does ([`pace`]).
    pub(crate) from: (Vec3, Quat),
    pub(crate) to: (Vec3, Quat),
    pub(crate) track: Micros,
    pub(crate) tree: &'a Tree,
    pub(crate) ground: Id,
    pub(crate) now: Micros,
    /// Whether a kind is a body's, and the bodies left out: the crew's own.
    pub(crate) is_body: &'a dyn Fn(&str) -> bool,
    pub(crate) crew: &'a [Id],
    pub(crate) walkable: &'a dyn Fn(Id, Vec3, Vec3) -> bool,
    pub(crate) around: &'a Around<'a>,
    pub(crate) seen: Seen,
}

/// Whether carrier `c` may be stepped to `to` in the move `rule`, the crew's other carriers walking `walks` (each who
/// has none stands). Only on the open ground, where every other body in the world is on it or on something on it, and
/// so counted; on any other ground (a building's floor, a deck, a part's) one just off its edge would not be, and no
/// step is taken. There: its whole walk from its feet, at every moment of it, judged against the crew's other carriers
/// ([`keep_apart`]), its own hold, the ground ([`GROUND_STEP`]), every other body ([`others`]) and every box at a body's
/// height ([`Around`]), in that order.
pub(crate) fn may_step(rule: &StepRule, c: &Carrier, walks: &[Walk], to: Vec3) -> R<bool> {
    let open = |k: Name| replica::world_model::plain(k.as_str()) == sim::ground::scene::GROUND;
    if !kind_of(rule.tree, rule.ground).is_ok_and(open) {
        return Ok(false);
    }
    let moved = |feet: Vec3| Carrier { feet, ..*c };
    let stepping = Walk {
        body: c.body,
        from: c.feet,
        to,
        speed: 0,
    };
    // Each tick of the track, as the world checks a holder then.
    let holds_on_the_way = || -> R<bool> {
        if !(rule.holds)(c.body) {
            return Ok(true);
        }
        let tick = sim::activity::carry::HOIST_TICK;
        for k in 0..=rule.track / tick {
            let feet = walked_to(&stepping, rule.track, k * tick);
            let node = between(rule.from, rule.to, (0, rule.track), k * tick)?;
            if out_of_reach(&[moved(feet)], node).is_err() {
                return Ok(false);
            }
        }
        Ok(true)
    };
    // #7230: judged by the carrier's own size class, as the walkers' map cuts round it.
    let radius = radius_of(rule.around, c.body);
    let room = |other: i64| i128::from(radius * 1000 + other);
    let crew = rule.carriers.iter().filter(|o| o.body != c.body).all(|o| {
        let w = walks.iter().find(|w| w.body == o.body);
        let theirs = w.map_or((o.feet, o.feet), |w| (w.from, w.to));
        keep_apart(
            (c.feet, to),
            theirs,
            room(radius_of(rule.around, o.body) * 1000),
        )
    });
    if !crew
        || !holds_on_the_way()?
        || !along(c.feet, to, GROUND_STEP)
            .windows(2)
            .all(|w| (rule.walkable)(c.body, w[0], w[1]))
    {
        return Ok(false);
    }
    let seen = rule.seen.0.get_or_init(|| {
        let (tree, ground, now) = (rule.tree, rule.ground, rule.now);
        others(
            tree,
            ground,
            rule.crew,
            now,
            rule.is_body,
            &|_| false,
            rule.around,
        )
    });
    let clear = seen.as_ref().is_some_and(|seen| {
        seen.iter()
            .all(|o| off_segment(o.at, c.feet, to) >= room(o.reaches).min(on_plan(o.at, c.feet)))
    });
    Ok(clear && (rule.around.clear)(rule.tree, c.feet, to, radius))
}

/// The parts a part put into assembly `th`'s place `k` joins by default, a Soul's `part:put` and a creator's place
/// alike (E209): every part filling a place its plan lists a join with `k`, whichever of the two lists it
/// ([`Structure::plan_joins`]), that `seated` keeps. So the finished assembly is joined the same whatever order it is
/// filled in: a beam joins the two frames its place names, a frame put after its beams joins them, a joist the two
/// beams under it, a sheet the joists its place names. None for a place the plan lists no join with.
pub fn default_joins(
    tree: &Tree,
    s: &Structure,
    th: replica::tree::Handle,
    k: u64,
    seated: &dyn Fn(Id) -> bool,
) -> Vec<Id> {
    let Some(plan) = tree.node(th).map(|n| n.kind().clone()) else {
        return Vec::new();
    };
    let at: BTreeMap<u64, Id> = tree
        .children(th)
        .unwrap_or(&[])
        .iter()
        .filter_map(|h| tree.node(*h))
        .filter_map(|n| Some((n.slot()?, n.id())))
        .collect();
    s.plan_joins(plan.as_str(), k)
        .into_iter()
        .filter_map(|p| at.get(&p).copied())
        .filter(|id| seated(*id))
        .collect()
}

/// What a Soul's client sends after `part put` (or `carry to`) to put crew `activity`'s part in `to` again (#5528, a
/// refusal's next step): `<crew> <bay> <slot>`, or `<crew> x,z` (m, `at` on the crew's ground) for a point.
fn put_words(activity: Id, to: Frame, at: Vec3) -> String {
    match to.slot {
        Some(k) => format!("{} {} {k}", show(activity), show(to.node)),
        None => format!("{} {},{}", show(activity), metres(at.x), metres(at.z)),
    }
}

/// A put's refusal `r` with its next step (#5528): a body not of the crew standing where the part goes
/// (`site.occupied`) is waited out, and the same put asked again.
fn next_put(mut r: Refusal, activity: Id, target: &Target) -> Refusal {
    if r.name == "site.occupied" && !r.detail.contains("next: ") {
        r.detail = format!(
            "{}; next: part put {} when it has stepped out",
            r.detail,
            put_words(activity, target.to, target.at)
        );
    }
    r
}

/// The words a put's `part.grip-out-of-reach` ends with, then `x=<mm> z=<mm> mm`, when the put would be admitted with
/// the crew's node there on its ground (#5067): a contract, read by the client's `part put`.
pub const ADMITTED_AT: &str = "admitted with the crew's node at";
/// The step and the extent of [`admitted_from`]'s search about where the part goes, µm.
const ADMIT_STEP: i64 = 50_000;
/// How far inside a carrier's reach the place [`admitted_from`] names leaves each one who stands, µm.
const ADMIT_MARGIN: i64 = 50_000;

/// Where, nearest `from` on the plan, crew `carriers` (ends `ends`) whose node goes from there to `to` on a set-in
/// would be admitted (#5067): the whole crew moved together, each carrier the same way as its node, and [`ways`] asked
/// of it there, within [`PUT_REACH`] of `to`. None when nowhere within it is.
pub fn admitted_from(
    carriers: &[Carrier],
    ends: [Id; 2],
    from: (Vec3, Quat),
    (to, end_turn): (Vec3, Quat),
    walkable: &dyn Fn(Id, Vec3, Vec3) -> bool,
) -> Option<Vec3> {
    admitted_from_with_way(carriers, ends, from, (to, end_turn), walkable, &|_| true)
}

/// Existing admission candidates whose incoming carried-load path is also clear.
pub fn admitted_from_with_way(
    carriers: &[Carrier],
    ends: [Id; 2],
    from: (Vec3, Quat),
    to: (Vec3, Quat),
    walkable: &dyn Fn(Id, Vec3, Vec3) -> bool,
    incoming: &dyn Fn(Vec3) -> bool,
) -> Option<Vec3> {
    admitted_clear_from(carriers, ends, from, to, walkable, &|_| true, incoming)
}

/// The same search when the final part also cuts the ground beneath its own carriers.
pub(crate) fn admitted_clear_from(
    carriers: &[Carrier],
    ends: [Id; 2],
    from: (Vec3, Quat),
    (to, end_turn): (Vec3, Quat),
    walkable: &dyn Fn(Id, Vec3, Vec3) -> bool,
    clear: &dyn Fn(Vec3) -> bool,
    incoming: &dyn Fn(Vec3) -> bool,
) -> Option<Vec3> {
    // Moving the whole crew keeps every carrier's reach where the set-in starts: one out of reach there is not helped.
    if out_of_reach(carriers, from).is_err() {
        return None;
    }
    // Leave the same existing admission margin for a crew arriving beside its named point.
    let distance = PUT_REACH - ADMIT_MARGIN;
    let n = distance / ADMIT_STEP;
    let mut spots: Vec<(i128, i64, i64)> = (-n..=n)
        .flat_map(|i| (-n..=n).map(move |k| (i * ADMIT_STEP, k * ADMIT_STEP)))
        .filter(|(dx, dz)| {
            i128::from(*dx).pow(2) + i128::from(*dz).pow(2) <= i128::from(distance).pow(2)
        })
        .map(|(dx, dz)| {
            let (x, z) = (to.x + dx, to.z + dz);
            (
                i128::from(x - from.0.x).pow(2) + i128::from(z - from.0.z).pow(2),
                x,
                z,
            )
        })
        .collect();
    spots.sort_unstable();
    spots.into_iter().find_map(|(_, x, z)| {
        let d = (x - from.0.x, z - from.0.z);
        let moved: Vec<Carrier> = carriers
            .iter()
            .map(|c| Carrier {
                feet: Vec3::new(c.feet.x + d.0, c.feet.y, c.feet.z + d.1),
                ..*c
            })
            .collect();
        // This advice translates the existing crew to the candidate before the set-in.
        // Each real carrier must be able to make that incoming movement too.
        if carriers
            .iter()
            .zip(&moved)
            .any(|(before, after)| !walkable(before.body, before.feet, after.feet))
        {
            return None;
        }
        let at = Vec3::new(x, from.0.y, z);
        if !incoming(at) {
            return None;
        }
        // With a margin: every carrier who stands to the end (walks for no one) is [`ADMIT_MARGIN`] inside its reach
        // there, judged with its feet that much further off its grip, so a walk that ends a few centimetres off still
        // reaches.
        let walks = ways_turning(&moved, ends, at, to, (from.1, end_turn), walkable).ok()?;
        if moved.iter().any(|c| {
            !clear(
                walks
                    .iter()
                    .find(|w| w.body == c.body)
                    .map_or(c.feet, |w| w.to),
            )
        }) {
            return None;
        }
        let standing: Vec<Carrier> = moved
            .iter()
            .filter(|c| !walks.iter().any(|w| w.body == c.body))
            .map(|c| {
                let g = end_turn.rotate(c.grip).unwrap_or(c.grip);
                let grip = [to.x + g.x, to.z + g.z];
                let (dx, dz) = (
                    i128::from(c.feet.x - grip[0]),
                    i128::from(c.feet.z - grip[1]),
                );
                let d = (dx * dx + dz * dz).isqrt().max(1);
                let k = |v: i128| (v * (d + i128::from(ADMIT_MARGIN)) / d) as i64;
                Carrier {
                    feet: Vec3::new(grip[0] + k(dx), c.feet.y, grip[1] + k(dz)),
                    ..*c
                }
            })
            .collect();
        out_of_reach(&standing, (to, end_turn))
            .is_ok()
            .then_some(at)
    })
}

/// A take, written (#5067): the crew's node's pose where the part was taken (`from`: the part did not move), its pose
/// between its carriers at carrying height (`to`: where its carry's track takes it), where the part lay on the crew's
/// ground (`lay`), and each carrier with its hold in the node's frame.
#[derive(Clone, Debug)]
pub struct Taken {
    pub from: (Vec3, Quat),
    pub to: (Vec3, Quat),
    pub lay: (Vec3, Quat),
    pub carriers: Vec<Carrier>,
    /// Whether the part rested on the crew's ground itself (not in a bay's slot or a stand's): where a take broken off
    /// on its track may set it back.
    pub rested: bool,
    /// Whether the take lifts the part straight up and holds it there, off its carriers' middle (#6152): every carrier
    /// reaches its grip there. Else (and for an unseat) it brings the part to their middle, at `to`.
    pub held: bool,
}

/// A carrier where it stands (#5067): its body, its feet on the crew's ground (µm) and its standing reach (µm).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stood {
    pub body: Id,
    pub feet: Vec3,
    pub reach: i64,
}

/// A crew at a load it would take or lift, for each carrier's reach of its own hold (#5067): the load's grips and the
/// load as its entry states them, its front, its back and its side carriers in join order, each where it stands.
#[derive(Clone, Copy, Debug)]
pub struct Crew<'a> {
    pub grips: &'a [Grip],
    pub load: &'a Load,
    pub front: Stood,
    pub back: Stood,
    pub sides: &'a [Stood],
}

impl Crew<'_> {
    /// Each carrier with the hold the carry's rule gives it ([`grips::assign`], exactly as it will be said), the load
    /// held at `held` in the crew's slot (its position and turn in the crew's node's frame, µm): where it holds the load
    /// (the middle of its hands) in that frame.
    pub fn carriers(&self, held: (Vec3, Quat)) -> R<Vec<Carrier>> {
        let (f, k) = (self.front.feet, self.back.feet);
        let places: Vec<(Id, [i64; 2])> = self
            .sides
            .iter()
            .map(|s| (s.body, Carry::place_of(f, k, s.feet)))
            .collect();
        let holds = grips::assign(
            self.grips,
            self.load,
            held,
            self.front.body,
            self.back.body,
            &places,
        )?;
        let pose = |e| refusal("part-pose", format!("{e:?}"));
        let ends = [self.front, self.back];
        let mut out = Vec::new();
        for h in &holds {
            let Some(s) = ends.iter().chain(self.sides).find(|s| s.body == h.body) else {
                continue;
            };
            let g = held.1.rotate(h.middle()).map_err(pose)?;
            let contact = |p| {
                held.1
                    .rotate(p)
                    .map(|p| Vec3::new(held.0.x + p.x, held.0.y + p.y, held.0.z + p.z))
                    .map_err(pose)
            };
            let hands = match authored_hands(self.grips, h) {
                true => Some([contact(h.hands[0])?, contact(h.hands[1])?]),
                false => None,
            };
            out.push(Carrier {
                hands,
                body: s.body,
                feet: s.feet,
                reach: s.reach,
                grip: Vec3::new(held.0.x + g.x, held.0.y + g.y, held.0.z + g.z),
            });
        }
        Ok(out)
    }
}

impl Setting {
    pub(crate) fn to_surface(&self) -> bool {
        self.target.to.slot.is_none()
    }

    pub(crate) fn paths(&self) -> impl Iterator<Item = Walk> + '_ {
        self.walks
            .iter()
            .copied()
            .chain(self.asides.iter().map(|a| a.walk))
    }

    pub(crate) fn workers(&self) -> Vec<Id> {
        let mut ids = self.holding.clone();
        for w in self.paths() {
            if !ids.contains(&w.body) {
                ids.push(w.body);
            }
        }
        ids
    }

    pub(crate) fn legs(&self) -> impl Iterator<Item = (Vec3, Quat)> {
        self.via.map(|v| v.0).into_iter().chain([self.end])
    }

    /// Where its node is on its way in at `at`: on the straight track, or a fed part's two legs.
    fn on(&self, at: Micros) -> (Vec3, Quat) {
        let way = match self.via {
            Some((via, tm)) if at <= tm => between(self.start, via, (self.t0, tm), at),
            Some((via, tm)) => between(via, self.end, (tm, self.due), at),
            None => between(self.start, self.end, (self.t0, self.due), at),
        };
        way.unwrap_or(self.end)
    }

    /// The carriers of a fed part who have let go by `at` on its way in.
    fn let_go(&self, at: Micros) -> Vec<Id> {
        self.fed
            .iter()
            .filter(|(_, t)| *t <= at)
            .map(|(b, _)| *b)
            .collect()
    }
}

impl Crew<'_> {
    /// [`out_of_reach`] for the crew's carriers ([`Crew::carriers`]), the load held at `held` with the crew's node at
    /// `node`, its refusal in E103 D3's words (E202, #5424): the carrier by its role, its grip by its point name, how far
    /// it stands from its hold, and `; next: stand at (x, z) mm` on the ground's plan: an end carrier at its place
    /// beyond its grip ([`Load::places`]; for a load that stands, [`sim::activity::carry::REACH`] beyond its edge on the
    /// carriers' line), a side beside its grip, [`sim::activity::carry::SIDE_REACH`] off the load's side it stands on.
    /// The carrier named is the one farthest from its place when one stands more than [`PLACED`] off it (the crew's
    /// hold is between its front and its back, so one end too far off takes the other's hold out of its reach as
    /// well), else the first out of reach. One out of reach only above its standing reach is refused as
    /// [`out_of_reach`] says, with no place: walking does not reach it. The load's middle on the plan at `middle`, its
    /// long axis there `axis` (none when it stands).
    pub fn reach(
        &self,
        held: (Vec3, Quat),
        node: (Vec3, Quat),
        middle: [i64; 2],
        axis: Option<[i64; 2]>,
    ) -> R<()> {
        use sim::activity::carry::{REACH, SIDE_REACH};
        let carriers = self.carriers(held)?;
        let Err(r) = out_of_reach(&carriers, node) else {
            return Ok(());
        };
        let (f, k) = (self.front.feet, self.back.feet);
        let line = [f.x - k.x, f.z - k.z];
        let dot = |a: [i64; 2], b: [i64; 2]| {
            i128::from(a[0]) * i128::from(b[0]) + i128::from(a[1]) * i128::from(b[1])
        };
        // The load as the carry will hold it: turned round when the front stands at its own − end, as the lift has it.
        let (load, a) = match axis {
            Some(v) if dot(v, line) < 0 => (self.load.reversed()?, [-v[0], -v[1]]),
            Some(v) => (*self.load, v),
            None => (*self.load, line),
        };
        let holds = grips::assign(
            self.grips,
            self.load,
            held,
            self.front.body,
            self.back.body,
            &self
                .sides
                .iter()
                .map(|s| (s.body, Carry::place_of(f, k, s.feet)))
                .collect::<Vec<_>>(),
        )?;
        let end = |front: bool| -> R<i64> {
            Ok(match axis {
                Some(_) => load.places()[usize::from(front)],
                None => {
                    let e = load.held_at(held.0, held.1)?.held_half()?.x + REACH;
                    if front { e } else { -e }
                }
            })
        };
        let plan = |p: [i64; 2], q: [i64; 2]| {
            (i128::from(p[0] - q[0]).pow(2) + i128::from(p[1] - q[1]).pow(2)).isqrt()
        };
        // Each carrier with its role, its grip's name and its place.
        let mut placed = Vec::new();
        for c in &carriers {
            let name = holds
                .iter()
                .find(|h| h.body == c.body)
                .map_or("its grip".to_owned(), |h| h.grip.clone());
            let (role, place) = if c.body == self.front.body {
                ("the front".to_owned(), [end(true)?, 0])
            } else if c.body == self.back.body {
                ("the back".to_owned(), [end(false)?, 0])
            } else {
                // Its grip between the ends, by its own order (the kind's grips: its ends first and last).
                let k = self.grips[1..]
                    .iter()
                    .position(|g| g.name == name)
                    .unwrap_or(0);
                let along = load.inner_own().get(k).copied().unwrap_or(0);
                let d = [c.feet.x - middle[0], c.feet.z - middle[1]];
                let plus =
                    i128::from(a[0]) * i128::from(d[1]) - i128::from(a[1]) * i128::from(d[0]) > 0;
                let off = load.half_width + SIDE_REACH;
                (
                    format!("the side carrier {}", show(c.body)),
                    [along, if plus { off } else { -off }],
                )
            };
            let to = Load::stand_at(middle, a, place);
            placed.push((c, role, name, to, plan([c.feet.x, c.feet.z], to)));
        }
        let farthest = placed
            .iter()
            .max_by_key(|p| p.4)
            .filter(|p| p.4 > i128::from(PLACED));
        let first = placed.iter().find(|p| out_of_reach(&[*p.0], node).is_err());
        let Some((c, role, name, to, _)) = farthest.or(first) else {
            return Err(r);
        };
        // Where it holds the load, on the plan, with the crew's node at `node`: an authored pair's farther hand (#7755).
        let mut held_at = Vec::new();
        for h in c.hands.unwrap_or([c.grip; 2]) {
            let g = node
                .1
                .rotate(h)
                .map_err(|e| refusal("part-pose", format!("{e:?}")))?;
            let p = [node.0.x + g.x, node.0.z + g.z];
            held_at.push((plan([c.feet.x, c.feet.z], p), p));
        }
        let (off, grip) = held_at.into_iter().max().expect("two hands");
        if off <= i128::from(GRIP_REACH) && farthest.is_none() {
            // Out of reach above it, not on the plan: no place on the ground reaches it.
            return Err(r);
        }
        let between = if role.starts_with("the side") {
            ", its grip between its ends in order along the load,"
        } else {
            ""
        };
        Err(refusal(
            r.name,
            format!(
                "{role} stands {} mm from {name}{between} at ({}, {}) mm; at most {} mm; next: stand at ({}, {}) mm",
                off / 1000,
                grip[0] / 1000,
                grip[1] / 1000,
                GRIP_REACH / 1000,
                to[0] / 1000,
                to[1] / 1000
            ),
        ))
    }
}

/// How far a carrier may stand off the place a refusal gives it and still count as standing there, µm (E202): a
/// walk ends within a body's width of where it was sent.
pub const PLACED: i64 = 150_000;

/// A crew's node on its set-in track or its way back (#5067 item 3, [`Assembly::tracks`]): its crew, where the node is
/// on its ground (µm), when the track ends, whether it is the way back, and its carriers, held to their reach on it.
#[derive(Clone, Debug)]
pub struct OnTrack<'a> {
    pub activity: Id,
    pub node: (Vec3, Quat),
    pub until: Micros,
    pub back: bool,
    pub holding: &'a [Id],
    /// The intent and the Soul that asked the put.
    pub by: (Id, Id),
    /// The carriers of a fed set-in who have let go where the node is now ([`Setting::fed`]): not held to their reach,
    /// their holds not said.
    pub let_go: Vec<Id>,
}

/// The words a put's refusal starts with, then `x=<mm> z=<mm> mm` and which of its crew is toward the slot, when the
/// part would be admitted fed from there ([`Feed`]).
pub const FED_FROM: &str = "it would be fed with the crew's node at";

/// What a put needs to feed its part over what it rests on (FOR-FABLE 6; the engine's, from the crew's carry and its
/// ground's fixed geometry). Each check is given `T`, what it reads (the engine's tree as the put has it, so no copy
/// of it is made for a put that is set in straight).
#[allow(clippy::type_complexity)]
pub struct Feed<'a, T> {
    /// How far on the plan a feed may slide its part, µm: its own length and a put's reach.
    pub most: i64,
    /// Half the part's length and how far beyond its middle its leading carrier stands, µm: for where it would be fed
    /// from.
    pub half_length: i64,
    pub place: i64,
    /// Whether the part's node may go from one pose to another without meeting anything (`part.way-blocked`).
    pub clear: &'a dyn Fn(&T, (Vec3, Quat), (Vec3, Quat)) -> R<()>,
    /// Whether the part, its node there, rests on a fixed part under it.
    pub bears: &'a dyn Fn(&T, (Vec3, Quat)) -> bool,
    /// Whether a carrier may walk the straight way beside the part: ground it stands on, through no part of the
    /// holder.
    pub walk: &'a dyn Fn(&T, Id, Vec3, Vec3) -> bool,
    /// A body's radius, mm: its size class's (#7584), so a step aside keeps the room of the two bodies it passes.
    pub radius: &'a dyn Fn(Id) -> i64,
}

/// A fed set-in, admitted: its turn (the node raised, and how long that takes), how long its slide takes, who walks
/// beside the slide and who lets go when (µs after the slide starts).
#[derive(Clone, Debug)]
pub struct Fed {
    pub via: (Vec3, Quat),
    pub rise: Micros,
    pub slide: Micros,
    pub walks: Vec<Walk>,
    pub lets: Vec<(Id, Micros)>,
    /// Each carrier who lets go steps off the part's line from where it lets go, and when (µs after the slide starts),
    /// before a walker comes near ([`STEP_ASIDE`]).
    pub asides: Vec<(Walk, Micros)>,
}

/// The usual distance off a fed part's line a carrier who let go steps, µm, before a carrier walked in beside the part comes
/// that near the place it let go from (E102, found on #5386: else the two end in one place). More than a standard
/// body's width (two of `replica::kinds::sizes::Size::Standard`'s 280 mm radius).
pub const STEP_ASIDE: i64 = 600_000;
/// The fastest a carrier who let go steps aside, µm a second: a walk's pace.
pub const STEP_MOST_PACE: i64 = 1_400_000;

/// How far `p` is from the segment from `a` to `b` on the plan, µm.
fn off_segment(p: Vec3, a: Vec3, b: Vec3) -> i128 {
    let (ux, uz) = (i128::from(b.x - a.x), i128::from(b.z - a.z));
    let (px, pz) = (i128::from(p.x - a.x), i128::from(p.z - a.z));
    let len = ux * ux + uz * uz;
    let (x, z) = match len {
        0 => (px, pz),
        _ => {
            let k = (px * ux + pz * uz).clamp(0, len);
            (px - ux * k / len, pz - uz * k / len)
        }
    };
    (x * x + z * z).isqrt()
}

/// How far beyond the seated part's end its leading carrier stands where [`fed_from`] names a place, µm.
const FEED_CLEAR: i64 = 200_000;
/// How near the turn a fed part is held at must be to the one it is seated at, as the thousandths of the cosine
/// between them (15 degrees): it is slid, not swung.
const FEED_COS: i128 = 966;

/// The feed of a part from its crew's node at `from` to `to` (see the module's notes): raised straight up to `to`'s
/// height, then slid level. A blocked load sweep may instead align position and turn to the target's lengthwise
/// line during the first leg. An admitted original feed retains its complete plan. Each leg is swept by
/// `feed.clear`; every carrier reaches its hold through the timed first leg (each hand of an authored pair); on the
/// slide each stands within reach, or walks beside the part (`feed.walk`), or lets go where its reach ends, the part
/// borne from then on (`feed.bears`) and another carrier holding it to the end. Else refused by name, saying why.
pub fn fed<T>(
    t: &T,
    carriers: &[Carrier],
    from: (Vec3, Quat),
    to: (Vec3, Quat),
    feed: &Feed<T>,
) -> R<Fed> {
    fed_stating(t, carriers, from, to, feed, &mut None)
}

/// [`fed`], and in `unwalked`, where it refuses because a carrier neither walks beside the part nor may let it go
/// (#8717): that carrier and the straight way it was not given (`feed.walk`: the walkers' ground, cut round what
/// rests on it, never round a body). What stopped it there is the caller's to name.
fn fed_stating<T>(
    t: &T,
    carriers: &[Carrier],
    from: (Vec3, Quat),
    to: (Vec3, Quat),
    feed: &Feed<T>,
    unwalked: &mut Option<(Id, Vec3, Vec3)>,
) -> R<Fed> {
    let walkable = |body, a, b| (feed.walk)(t, body, a, b);
    let (dx, dz) = (to.0.x - from.0.x, to.0.z - from.0.z);
    let far = (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt();
    if far > i128::from(feed.most) {
        return Err(refusal(
            "part.out-of-reach",
            format!(
                "{} mm from where it would go; a feed slides it at most {} mm",
                far / 1000,
                feed.most / 1000
            ),
        ));
    }
    let pose = |e| refusal("part-pose", format!("{e:?}"));
    let ax = |q: Quat| q.rotate(Vec3::new(1 << 20, 0, 0)).map_err(pose);
    let (a, b) = (ax(from.1)?, ax(to.1)?);
    let dot = i128::from(a.x) * i128::from(b.x) + i128::from(a.z) * i128::from(b.z);
    if dot * 1000 < FEED_COS << 40 {
        return Err(refusal(
            "part.feed-turned",
            "the part is not held as it is seated: a feed slides it without turning it",
        ));
    }
    let mut via = (Vec3::new(from.0.x, to.0.y, from.0.z), from.1);
    out_of_reach(carriers, from)?;
    out_of_reach(carriers, via)?;
    let mut rise = match (via.0.y - from.0.y).abs() {
        0 => 0,
        up => set_in_time(up),
    };
    // Preserve the whole original plan whenever its two load sweeps pass. Failures
    // later in admission (reach, bearing, walking or stepping aside) never select a
    // different path, even if they share the collision refusal's name.
    if let Err(blocked) = (feed.clear)(t, from, via).and_then(|()| (feed.clear)(t, via, to)) {
        if blocked.name != WAY_BLOCKED {
            return Err(blocked);
        }
        // One deterministic existing waypoint: project the current node onto the
        // target's lengthwise line, preserving its longitudinal position there.
        let (x, z) = (i128::from(from.0.x - to.0.x), i128::from(from.0.z - to.0.z));
        let along = x * i128::from(b.x) + z * i128::from(b.z);
        let norm = i128::from(b.x).pow(2) + i128::from(b.z).pow(2);
        if norm == 0 {
            return Err(blocked);
        }
        let project = |axis: i64| {
            i64::try_from(along * i128::from(axis) / norm)
                .map_err(|e| refusal("part-pose", format!("{e:?}")))
        };
        via = (
            to.0.plus(Vec3::new(project(b.x)?, 0, project(b.z)?))
                .map_err(pose)?,
            to.1,
        );
        out_of_reach(carriers, via)?;
        (feed.clear)(t, from, via)?;
        (feed.clear)(t, via, to)?;
        // Translation uses its full 3D displacement. Rotation alone still takes
        // the existing minimum set-in time; it cannot become an instantaneous turn.
        rise = if from == via {
            0
        } else {
            set_in_time(dist(from.0, via.0))
        };
    }
    let tick = sim::activity::carry::HOIST_TICK;
    // The carriers stand until the slide starts. Judge each hand of an authored pair at
    // every scheduled first-leg sample, including the endpoints and rotation.
    for k in 0..=rise / tick {
        out_of_reach(carriers, between(from, via, (0, rise), k * tick)?)?;
    }
    let (dx, dz) = (to.0.x - via.0.x, to.0.z - via.0.z);
    let slide_far = (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt();
    let slide = set_in_time(i64::try_from(slide_far).unwrap_or(i64::MAX));
    let n = slide / tick;
    let at = |k: i64| between(via, to, (0, slide), k * tick);
    let (mut walks, mut lets, mut held) = (Vec::new(), Vec::new(), false);
    for c in carriers {
        let mut out = None;
        for k in 0..=n {
            if out_of_reach(&[*c], at(k)?).is_err() {
                out = Some(k);
                break;
            }
        }
        let Some(k) = out else {
            held = true;
            continue;
        };
        let beside = Vec3::new(c.feet.x + dx, c.feet.y, c.feet.z + dz);
        if walkable(c.body, c.feet, beside) {
            let walk = Walk {
                body: c.body,
                from: c.feet,
                to: beside,
                speed: pace(c.feet, beside, slide),
            };
            // A clear line alone does not keep a hand on the load: the walker arrives
            // early while the slide may also turn. Judge the exact controller steps
            // before admitting either leg, including the ticks after arrival.
            let mut track = sim::controller::Track {
                link: None,
                line: vec![walk.to],
                speed: walk.speed,
                to: c.body, // Position preview never uses the landing surface.
                arrive: None,
                hold: false,
            };
            let mut feet = c.feet;
            for j in 1..=n {
                feet = track.step_position(feet, tick)?;
                out_of_reach(&[Carrier { feet, ..*c }], at(j)?)?;
            }
            walks.push(walk);
            held = true;
            continue;
        }
        for j in k..=n {
            if !(feed.bears)(t, at(j)?) {
                let p = at(j)?.0;
                *unwalked = Some((c.body, c.feet, beside));
                return Err(refusal(
                    "part.feed-unborne",
                    format!(
                        "{} would lose its hold with the part at ({}, {}) mm, resting on nothing there",
                        show(c.body),
                        p.x / 1000,
                        p.z / 1000
                    ),
                ));
            }
        }
        lets.push((c.body, k * tick));
    }
    if !held {
        return Err(refusal(
            "part.feed-unheld",
            "no carrier would hold the part to its slot: one stands behind it and walks it in",
        ));
    }
    let asides = step_asides(t, carriers, (dx, dz), slide, &walks, &lets, feed)?;
    Ok(Fed {
        via,
        rise,
        slide,
        walks,
        lets,
        asides,
    })
}

/// Where walk `w`, set off as a slide of `slide` µs starts, has its body `at` µs into the slide (its pace brings it
/// there [`WALK_EARLY`] before the slide ends: [`pace`]).
fn walked_to(w: &Walk, slide: Micros, at: Micros) -> Vec3 {
    let whole = i128::from((slide - WALK_EARLY).max(WALK_EARLY));
    let done = i128::from(at.clamp(0, slide)).min(whole);
    let k = |a: i64, b: i64| a + i64::try_from(i128::from(b - a) * done / whole).unwrap_or(0);
    Vec3::new(k(w.from.x, w.to.x), w.from.y, k(w.from.z, w.to.z))
}

pub(crate) fn passing_room(a: i64, b: i64) -> i64 {
    a.max(sim::ground::HUMAN_RADIUS) + b.max(sim::ground::HUMAN_RADIUS)
}

pub(crate) fn pass_clear(from: Vec3, to: Vec3, at: Vec3, room_mm: i64) -> bool {
    off_segment(at, from, to) >= i128::from(room_mm) * 1000
}

fn passing_pair_clear(w: &Walk, step: &Walk, start: Micros, slide: Micros, room: i128) -> R<bool> {
    let track = |walk: &Walk| sim::controller::Track {
        link: None,
        line: vec![walk.to],
        speed: walk.speed,
        to: walk.body,
        arrive: None,
        hold: false,
    };
    let (mut along, mut aside) = (track(w), track(step));
    let (mut a, mut b) = (w.from, step.from);
    let tick = sim::activity::carry::HOIST_TICK;
    for k in 0..slide / tick {
        let next = along.step_position(a, tick)?;
        let side = if k * tick >= start {
            aside.step_position(b, tick)?
        } else {
            b
        };
        if on_plan(a, b) < room || !keep_apart((a, next), (b, side), room) {
            return Ok(false);
        }
        (a, b) = (next, side);
    }
    Ok((a, b) == (w.to, step.to))
}

/// For each carrier of `lets` (who lets go when, µs into a slide of `slide` µs along `(dx, dz)` on the plan), its
/// step at least [`STEP_ASIDE`] off the part's line, to whichever side it may walk (`feed.walk`), from when it lets go: at a
/// set-in's pace, or faster where a walker of `walks` would otherwise come within [`STEP_ASIDE`] of it first. Refused
/// `part.way-blocked`, naming it, when it can step to neither side, or a walker would be that near before it lets go.
fn step_asides<T>(
    t: &T,
    carriers: &[Carrier],
    (dx, dz): (i64, i64),
    slide: Micros,
    walks: &[Walk],
    lets: &[(Id, Micros)],
    feed: &Feed<T>,
) -> R<Vec<(Walk, Micros)>> {
    let far = (i128::from(dx).pow(2) + i128::from(dz).pow(2))
        .isqrt()
        .max(1);
    let tick = sim::activity::carry::HOIST_TICK;
    let mut out = Vec::new();
    for (body, at) in lets {
        let Some(c) = carriers.iter().find(|c| c.body == *body) else {
            continue;
        };
        // #8717: judged against the ground and the crew's own walks, never a body outside it. Its caller folds this
        // refusal into the put's own ([`Assembly::put`], "not fed from here"), which states its own.
        let rest = Tested::AtRest {
            thing: None,
            loose: false,
        };
        let blocked =
            |why: String| way_blocked(Some(rest), format!("{} {why}", show(c.body))).refusal;
        // Review of the step (#5386, 2): each side's end is judged by how near it comes to the lines of the walkers,
        // the feet of the crew who stand, and the ends of steps already taken; the side farther from them first, and
        // only one clear of all of them by more than the two bodies' radii (#7584: each of its own size class).
        let mine = (feed.radius)(c.body);
        let clearance = |to: Vec3| {
            let lines = walks.iter().map(|w| (w.body, w.from, w.to));
            let points = carriers
                .iter()
                .filter(|o| o.body != c.body && !walks.iter().any(|w| w.body == o.body))
                .map(|o| (o.body, o.feet, o.feet))
                .chain(
                    out.iter()
                        .map(|(w, _): &(Walk, Micros)| (w.body, w.to, w.to)),
                );
            lines
                .chain(points)
                .map(|(o, a, b)| {
                    off_segment(to, a, b) - i128::from((mine + (feed.radius)(o)) * 1000)
                })
                .min()
                .unwrap_or(i128::MAX)
        };
        let choose = |distance: i64| {
            let off =
                |v: i64| i64::try_from(i128::from(v) * i128::from(distance) / far).unwrap_or(0);
            let mut sides = [(-dz, dx), (dz, -dx)].map(|(x, z)| {
                let to = Vec3::new(c.feet.x + off(x), c.feet.y, c.feet.z + off(z));
                (clearance(to), to)
            });
            sides.sort_by_key(|(d, _)| std::cmp::Reverse(*d));
            sides
                .into_iter()
                .find(|(d, to)| *d > 0 && (feed.walk)(t, c.body, c.feet, *to))
                .map(|(_, to)| (to, distance))
        };
        // Keep a working step. With one walker passing one released carrier, try
        // the same margin beyond their combined radii as for two standard bodies.
        let side = choose(STEP_ASIDE).or_else(|| {
            let [walker] = walks else { return None };
            if carriers.len() != 2 || lets.len() != 1 || walker.body == c.body {
                return None;
            }
            // Size::apart_mm counts each body as at least standard at rest.
            let extra =
                passing_room(mine, (feed.radius)(walker.body)) - 2 * sim::ground::HUMAN_RADIUS;
            if extra <= 0 {
                return None;
            }
            choose(STEP_ASIDE + extra * 1000)
        });
        let (side, distance) = side.ok_or_else(|| {
            blocked(
                "could not step off the part's line where it lets go, clear of the crew".to_owned(),
            )
        })?;
        // The first tick a walker comes within the chosen distance of where it lets go from.
        let near = |w: &Walk, k: i64| {
            let p = walked_to(w, slide, k * tick);
            let (x, z) = (i128::from(p.x - c.feet.x), i128::from(p.z - c.feet.z));
            (x * x + z * z).isqrt() < i128::from(distance)
        };
        let comes = (0..=slide / tick)
            .find(|k| walks.iter().any(|w| near(w, *k)))
            .map(|k| k * tick);
        let speed = match comes {
            Some(k) if k <= *at => {
                return Err(blocked(
                    "would have a carrier walked in beside the part on it before it lets go"
                        .to_owned(),
                ));
            }
            Some(k) => pace(c.feet, side, k - at).max(SET_IN_PACE),
            None => SET_IN_PACE,
        };
        // Review of the step (#5386, 4): never faster than a walk; with less time than that, refused.
        if speed > STEP_MOST_PACE {
            return Err(blocked(format!(
                "would have to step {} mm off the part's line faster than a walk before a carrier walked in beside it \
                 comes near",
                distance / 1000
            )));
        }
        if distance > STEP_ASIDE {
            let w = &walks[0];
            // A wider step is new ground. Check both actual tracks, including
            // the interval before release and the final partial step.
            let room = i128::from(passing_room(mine, (feed.radius)(w.body)) * 1000);
            let step = Walk {
                body: c.body,
                from: c.feet,
                to: side,
                speed,
            };
            if !passing_pair_clear(w, &step, *at, slide, room)? {
                return Err(blocked(
                    "would pass too close to the other carrier".to_owned(),
                ));
            }
        }
        out.push((
            Walk {
                body: c.body,
                from: c.feet,
                to: side,
                speed,
            },
            *at,
        ));
    }
    Ok(out)
}

/// Where the part would be fed from, nearest its slot, on the line of its length as it is seated (the crew's node at
/// `to` then, at height `y` as it is carried): from either end, every [`ADMIT_STEP`] out to `feed.most`, the first
/// place both legs are clear from, with its leading carrier's place clear of where the part goes. With it, whether
/// the crew's front is toward the slot there.
pub fn fed_from<T>(t: &T, to: (Vec3, Quat), y: i64, feed: &Feed<T>) -> Option<(Vec3, bool)> {
    let u = to.1.rotate(Vec3::new(1 << 20, 0, 0)).ok()?;
    let l = (i128::from(u.x).pow(2) + i128::from(u.z).pow(2))
        .isqrt()
        .max(1);
    let least = feed.half_length + feed.place + FEED_CLEAR;
    let mut d = least;
    while d <= feed.most {
        for side in [1i128, -1] {
            let k = |v: i64| (side * i128::from(v) * i128::from(d) / l) as i64;
            let p = Vec3::new(to.0.x + k(u.x), y, to.0.z + k(u.z));
            let via = (Vec3::new(p.x, to.0.y, p.z), to.1);
            if (feed.clear)(t, (p, to.1), via).is_ok() && (feed.clear)(t, via, to).is_ok() {
                // The node's +x runs from the crew's back to its front: on the + side the back is toward the slot.
                return Some((p, side < 0));
            }
        }
        d += ADMIT_STEP;
    }
    None
}

/// The conjugate of a unit quaternion: its inverse turn. A half turn (w 0) is written with its other sign, its one
/// byte form (a crew whose front stands straight behind its back along -x faced a 2x4 the wrong way: `orientation-sign`).
fn conj(q: Quat) -> R<Quat> {
    let [w, x, y, z] = q.parts();
    // A half turn (w 0) is written with its other sign, its one byte form (as the deck lane's #5256 has it).
    Quat::new(w, -x, -y, -z)
        .or_else(|_| Quat::new(-w, x, y, z))
        .map_err(|e| refusal("part-pose", format!("{e:?}")))
}

/// The kinds (plain names) whose entries say they are the same turned a half turn about their upright
/// (`state.symmetry`'s default `front_back`, #5067): seated in a slot turned either way, the nearer.
pub fn symmetric_kinds(
    entries: &replica::rules::json::Value,
) -> std::collections::BTreeSet<String> {
    use replica::rules::json::Value as Json;
    entries
        .obj()
        .unwrap_or(&[])
        .iter()
        .filter_map(|(_, e)| {
            let sym = e
                .get("state")
                .and_then(|s| s.get("symmetry"))
                .and_then(|f| f.get("default"))
                .and_then(Json::str);
            (sym == Some("front_back"))
                .then(|| e.get("kind").and_then(Json::str).map(str::to_owned))?
        })
        .collect()
}

/// Each slot whose entry declares `turn_mdeg` (FOR-FABLE 10), by its kind's plain name and its number (1, 2, ... in
/// the entry's order, as the import numbers them): the turn about the vertical a part is seated at in it, from the
/// thing's own axes, millidegrees. A slot that declares none seats its part unturned, as before.
pub fn slot_turns(entries: &replica::rules::json::Value) -> BTreeMap<(String, u64), i64> {
    use replica::rules::json::Value as Json;
    let mut out = BTreeMap::new();
    for (_, e) in entries.obj().unwrap_or(&[]) {
        let (Some(kind), Some(slots)) = (
            e.get("kind").and_then(Json::str),
            e.get("slots").and_then(Json::obj),
        ) else {
            continue;
        };
        for (n, (_, s)) in (1u64..).zip(slots) {
            if let Some(Json::Int(t)) = s.get("turn_mdeg")
                && let Ok(t) = i64::try_from(*t)
            {
                out.insert((kind.to_owned(), n), t);
            }
        }
    }
    out
}

/// The turn slot `slot` of a thing of kind `kind` seats its part at (`turns`, [`slot_turns`]): unturned when it declares
/// none.
pub fn slot_turn(turns: &BTreeMap<(String, u64), i64>, kind: &str, slot: u64) -> R<Quat> {
    let mdeg = turns
        .get(&(replica::world_model::plain(kind).to_owned(), slot))
        .copied()
        .unwrap_or(0);
    Quat::from_yaw_mdeg(mdeg).map_err(|e| refusal("part-pose", format!("{e:?}")))
}

/// A creator's place into a slot that declares a turn ([`slot_turns`], FOR-FABLE 10) seats the thing at it, by the
/// put's rule: a kind the same either way ([`symmetric_kinds`]) at the turn or the half turn from it, whichever is
/// nearer the turn the place gives; any other at the turn. Its parent a node of `tree` or one placed earlier in the
/// batch. A slot that declares none keeps the place's own turn.
pub fn turned_into_slots(
    edit: &mut replica::edit::Edit,
    entries: &replica::rules::json::Value,
    tree: &Tree,
) {
    use replica::edit::{Op, Ref};
    let turns = slot_turns(entries);
    if turns.is_empty() {
        return;
    }
    let symmetric = symmetric_kinds(entries);
    let mut named: BTreeMap<u64, String> = BTreeMap::new();
    for op in &mut edit.ops {
        let Op::Place {
            name,
            kind,
            parent,
            at,
            ..
        } = op
        else {
            continue;
        };
        named.insert(*name, kind.as_str().to_owned());
        let Some(k) = at.slot else { continue };
        let of = match parent {
            Ref::Node(id) => tree
                .handle(*id)
                .and_then(|h| tree.node(h))
                .map(|n| n.kind().as_str().to_owned()),
            Ref::New(n) => named.get(n).cloned(),
        };
        let Some(of) =
            of.filter(|of| turns.contains_key(&(replica::world_model::plain(of).to_owned(), k)))
        else {
            continue;
        };
        let Ok(turn) = slot_turn(&turns, &of, k) else {
            continue;
        };
        let ax = |q: Quat| q.rotate(Vec3::new(1 << 20, 0, 0)).ok();
        let back = symmetric.contains(replica::world_model::plain(kind.as_str()))
            && ax(at.orientation).zip(ax(turn)).is_some_and(|(a, b)| {
                i128::from(a.x) * i128::from(b.x) + i128::from(a.z) * i128::from(b.z) < 0
            });
        let half = Quat::from_yaw_mdeg(180_000).and_then(|h| turn.then(h));
        at.orientation = match (back, half) {
            (true, Ok(h)) => h,
            _ => turn,
        };
    }
}

/// #7748: a creator's place into a slot its holder gives a point stands at the slot's first free place, turned as the
/// slot hangs what it holds: the world's one choice ([`sim::ground::scene::slot_spot`]), as a Soul's put and a seeded
/// holder take it. A place that states its own spot in the slot keeps it. The places taken are those of the slot's
/// holders in `tree` and of things placed into it earlier in the batch; the holder's slots field is the tree's, or the
/// one its own place in the batch carries.
pub fn placed_in_slots(edit: &mut replica::edit::Edit, tree: &Tree) {
    use replica::edit::{Op, Ref};
    use sim::ground::scene::{F_SLOTS, slot_holders, slot_spot};
    let mut rows: BTreeMap<u64, replica::encode::Value> = BTreeMap::new();
    let mut taken: BTreeMap<(Ref, u64), Vec<Vec3>> = BTreeMap::new();
    for op in &mut edit.ops {
        let Op::Place {
            name,
            parent,
            at,
            fields,
            ..
        } = op
        else {
            continue;
        };
        let k = at.slot;
        if let Some(v) = fields.get(&F_SLOTS) {
            rows.insert(*name, v.clone());
        }
        let Some(k) = k else { continue };
        if at.position != Vec3::ZERO {
            continue;
        }
        let slots = match parent {
            Ref::Node(id) => tree
                .handle(*id)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.fields().get(&F_SLOTS).cloned()),
            Ref::New(n) => rows.get(n).cloned(),
        };
        let Some(slots) = slots else { continue };
        let used = taken.entry((*parent, k)).or_insert_with(|| match parent {
            Ref::Node(id) => tree
                .handle(*id)
                .map(|h| slot_holders(tree, h, k))
                .unwrap_or_default(),
            Ref::New(_) => Vec::new(),
        });
        let Some((spot, turn)) = slot_spot(&slots, k, used) else {
            continue;
        };
        used.push(spot);
        at.position = spot;
        if let Ok(q) = at.orientation.then(turn) {
            at.orientation = q;
        }
    }
}

/// The changes that set `assembly`'s facts to what they are as `tree` has it (#5374, E209): what its empty places
/// wait on ([`sim::structure::F_WAITS`], each judged with the joins its plan lists, [`Structure::waits`]), its
/// braced places ([`sim::structure::F_BRACED`], [`Structure::braced`]) and what keeps each filled place filled
/// ([`sim::structure::F_KEEPS`], [`Structure::keeps`], #5453), those the fields do not hold already; empty when all
/// hold them, None when `assembly` is not one.
pub fn waits_set(
    tree: &Tree,
    s: &Structure,
    assembly: Id,
) -> Option<Vec<replica::effects::Change>> {
    let (sets, held) = waits_change(tree, s, assembly)?;
    Some(
        sets.into_iter()
            .zip(held)
            .filter(|(_, h)| !h)
            .map(|(c, _)| c)
            .collect(),
    )
}

/// The changes that set `assembly`'s [`sim::structure::F_WAITS`], [`sim::structure::F_BRACED`] and
/// [`sim::structure::F_KEEPS`] as `tree` has it, in that order, and whether each field holds it already; None when
/// `assembly` is not one.
fn waits_change(
    tree: &Tree,
    s: &Structure,
    assembly: Id,
) -> Option<(Vec<replica::effects::Change>, [bool; 3])> {
    let th = tree.handle(assembly)?;
    let braced = replica::encode::Value::Array(
        s.braced(tree, assembly)?
            .into_iter()
            .map(replica::encode::Value::Uint)
            .collect(),
    );
    let to = [
        (
            sim::structure::F_WAITS,
            Structure::waits_value(&s.waits(tree, assembly)?),
        ),
        (sim::structure::F_BRACED, braced),
        (
            sim::structure::F_KEEPS,
            Structure::keeps_value(&s.keeps(tree, assembly)?),
        ),
    ];
    let fields = tree.node(th)?.fields();
    let held = to.clone().map(|(f, v)| fields.get(&f) == Some(&v));
    let sets = to
        .into_iter()
        .map(|(field, to)| replica::effects::Change::Set {
            node: assembly,
            field,
            to,
            by: None,
        })
        .collect();
    Some((sets, held))
}

/// Whether `field` is one of an assembly's facts the world writes after each change to its places (E209).
fn is_fact(field: u64) -> bool {
    field == sim::structure::F_WAITS
        || field == sim::structure::F_BRACED
        || field == sim::structure::F_KEEPS
}

/// The assembly an entry sets the facts of ([`is_fact`]), when that is all it does.
fn waits_entry(e: &Effect) -> Option<Id> {
    use replica::effects::{Body, Change};
    let Body::Changes(cs) = &e.body else {
        return None;
    };
    let mut nodes = cs.iter().map(|c| match c.change {
        Change::Set { node, field, .. } if is_fact(field) => Some(node),
        _ => None,
    });
    let first = nodes.next()??;
    nodes.all(|n| n == Some(first)).then_some(first)
}

/// A crew's part (`effects`, [`Ready::effects`]) at its commit on `live` (#5374 review): each bay's
/// [`sim::structure::F_WAITS`] entry in it computed again from `live` as the rest of the part leaves it, so what the
/// field says is true at the commit that writes it, whatever other parts for the same bay were committed since this one
/// was prepared; an entry the field holds already is left out. The rest of the part as it was; the part is refused as a
/// whole by the write when it would not apply.
pub fn waits_at_commit(
    live: &replica::apply::Replica,
    s: &Structure,
    effects: Vec<Effect>,
) -> Vec<Effect> {
    use replica::encode::{Value, encode};
    let (waits, mut rest): (Vec<Effect>, Vec<Effect>) =
        effects.into_iter().partition(|e| waits_entry(e).is_some());
    if waits.is_empty() {
        return rest;
    }
    for (k, e) in rest.iter_mut().enumerate() {
        e.envelope.sequence = live.version() + k as u64;
    }
    let part = Value::Map(BTreeMap::from([
        (1, Value::Bytes(live.header().hash().to_bytes())),
        (2, Value::Array(rest.iter().map(Effect::to_value).collect())),
    ]));
    let applied;
    let after: &Tree = match rest.is_empty() {
        true => live.tree(),
        false => {
            let t = encode(&part)
                .ok()
                .and_then(|b| replica::effects::Part::read(&b).ok())
                .and_then(|p| {
                    let mut t = live.tree().frozen();
                    t.apply(live.header(), &p).ok().map(|()| t)
                });
            let Some(t) = t else {
                return rest;
            };
            applied = t;
            &applied
        }
    };
    for mut w in waits {
        let sets = match waits_entry(&w).and_then(|b| waits_set(after, s, b)) {
            Some(sets) if !sets.is_empty() => sets,
            _ => continue,
        };
        w.body = replica::effects::Body::Changes(
            sets.into_iter()
                .map(|change| replica::effects::ChangeRec {
                    change,
                    rest: replica::effects::Rest::new(),
                })
                .collect(),
        );
        rest.push(w);
    }
    rest
}

/// Only the straight approach has been admitted. Feed names a geometric possibility only.
pub(crate) enum Approach {
    Straight(Vec3),
    Feed(Vec3, Quat),
    /// A supported carrier path stopped by another body. Never a walk grant.
    Passage(Walk),
}

pub(crate) struct Admitted {
    pub part: Id,
    pub goal: (Id, u64),
    pub joins: Vec<Id>,
    pub approach: Approach,
}

impl Assembly {
    /// The same permitted final orientation for Put and its pre-seating body-cut query.
    pub(crate) fn seating_turn(
        &self,
        part_kind: &str,
        target_kind: &str,
        slot: Option<u64>,
        current: Quat,
        target: Quat,
    ) -> R<Quat> {
        let pose = |e| refusal("part-pose", format!("{e:?}"));
        let turned = match slot {
            Some(k) => slot_turn(&self.slot_turns, target_kind, k)?,
            None => Quat::IDENTITY,
        };
        if slot.is_some()
            && self
                .symmetric
                .contains(replica::world_model::plain(part_kind))
        {
            let ax = |q: Quat| q.rotate(Vec3::new(1 << 20, 0, 0)).map_err(pose);
            let (a, b) = (ax(current)?, ax(target.then(turned).map_err(pose)?)?);
            if i128::from(a.x) * i128::from(b.x) + i128::from(a.z) * i128::from(b.z) < 0 {
                return turned
                    .then(Quat::from_yaw_mdeg(180_000).map_err(pose)?)
                    .map_err(pose);
            }
        }
        Ok(turned)
    }

    /// Keep the active tracks, holds and pending commits when the world's definitions change.
    pub(crate) fn refresh(&mut self, rules: &Rules, structure: Structure) {
        self.seating.rules = rules.clone();
        self.seating.structure = structure;
    }

    pub fn new(header: Header, rules: Rules, structure: Structure) -> Assembly {
        Assembly {
            held_boxes: std::collections::BTreeSet::new(),
            closed: std::collections::BTreeSet::new(),
            symmetric: std::collections::BTreeSet::new(),
            slot_turns: BTreeMap::new(),
            // The ground and audience are each crew's own, set as it acts ([`Assembly::aim`]).
            seating: Seating::new(
                header.clone(),
                rules,
                structure,
                header.zone,
                Audience::Everyone,
            ),
            held: BTreeMap::new(),
            approaches: BTreeMap::new(),
            stated: BTreeMap::new(),
            stalls: Stalls::default(),
            skipped: BTreeMap::new(),
            sent: BTreeMap::new(),
            setting: BTreeMap::new(),
            committing: BTreeMap::new(),
            ready: Vec::new(),
            waits_started: false,
            refused: Vec::new(),
            stopped: Vec::new(),
            moved: Vec::new(),
            returning: BTreeMap::new(),
        }
    }

    /// A crew already supporting a level standing part in a bay must retain its existing unseat release.
    /// This admits no held-box geometry: the unchanged release uses the part's current level representation.
    pub fn standing_release(&self, tree: &Tree, activity: Id, part: Id) -> bool {
        let node = |id| tree.handle(id).and_then(|h| tree.node(h));
        let Some(p) = node(part) else { return false };
        !stored_held_box(tree, part)
            && node(activity).is_some_and(|a| a.parent() == Some(part))
            && self.seating.structure.stands(p.kind().as_str())
            && p.parent()
                .and_then(node)
                .is_some_and(|b| self.is_bay(b.kind().as_str()))
            && tree
                .handle(part)
                .and_then(|h| xform_to(tree, h, tree.root()).ok())
                .and_then(|x| replica::kinds::solid::tilted(x.rot).ok())
                == Some(false)
    }

    /// Whether `kind` is a part B18 reads.
    pub fn is_part(&self, kind: &str) -> bool {
        self.seating.structure.is_part(kind)
    }

    /// Whether `kind` is a bay (B18's reading).
    pub fn is_bay(&self, kind: &str) -> bool {
        self.seating.structure.is_bay(kind)
    }

    /// Whether slot `slot` of `bay` on `tree` takes `load` as a crew's goal (#5373, T3 of #5269): refused
    /// `goal.not-a-bay` for a node B18 reads as no bay, `slot.unknown` for a slot its kind has not, `slot.occupied`
    /// naming what the slot holds, and `child-not-admitted` when the slot's kind does not admit the load's, as the
    /// seating's own commit would refuse it ([`Assembly::put`]); with no `load` known, only a filled slot.
    pub fn goal_admits(
        &self,
        tree: &Tree,
        rules: &Rules,
        bay: Id,
        slot: u64,
        load: Option<Id>,
    ) -> R<()> {
        let bk = kind_of(tree, bay)?;
        if !self.is_bay(bk.as_str()) {
            return Err(refusal("goal.not-a-bay", show(bay)));
        }
        let list = rules
            .kinds
            .get(bk.as_str())
            .and_then(|k| k.slots.get(&slot))
            .ok_or_else(|| refusal("slot.unknown", format!("{} has no slot {slot}", show(bay))))?;
        if let Some(other) = in_slot(tree, bay, slot) {
            return Err(refusal(
                "slot.occupied",
                format!("slot {slot} of {} holds {}", show(bay), show(other)),
            ));
        }
        // A load not known yet (a crew on the open ground before its lift): only a filled slot is refused.
        let Some(load) = load else {
            return Ok(());
        };
        let lk = kind_of(tree, load)?;
        let plain = replica::world_model::plain(lk.as_str());
        let owner = rules.kinds.get(lk.as_str()).map(|k| k.owner.as_str());
        if list.contains(plain) || (owner == Some("thing") && list.contains("thing")) {
            return Ok(());
        }
        Err(refusal(
            "child-not-admitted",
            format!(
                "slot {slot} of {} does not admit {plain} ({})",
                show(bay),
                show(load)
            ),
        ))
    }

    /// The joined-part rule (B18) the crews' seating is checked by.
    pub fn structure(&self) -> &Structure {
        &self.seating.structure
    }

    /// Whether the world's kinds join parts at all.
    pub fn any(&self) -> bool {
        !self.seating.structure.kinds().0.is_empty()
    }

    fn aim(&mut self, tree: &Tree, activity: Id, ground: Id) -> R<()> {
        self.seating.ground = ground;
        self.seating.audience = tree
            .handle(activity)
            .and_then(|h| tree.node(h))
            .map(|n| n.audience())
            .ok_or_else(|| refusal("activity-missing", show(activity)))?;
        Ok(())
    }

    /// The seating's entries as a part waiting for its commit; with them, when `bay` is a bay whose slots it changed
    /// (#5374), what the bay's empty slots wait on now ([`sim::structure::F_WAITS`]), written on `tree` where it differs.
    #[allow(clippy::too_many_arguments)]
    fn drain(
        &mut self,
        tree: &mut Tree,
        now: Micros,
        by: (Id, Id),
        activity: Id,
        step: Step,
        bay: Option<Id>,
    ) {
        let waits = self.waits_written(tree, now, bay);
        self.seating.parts.push(waits);
        let effects: Vec<Effect> = self
            .seating
            .parts
            .drain(..)
            .flatten()
            .map(|mut e| {
                e.envelope.cause = Cause::Intent(by.0);
                e.envelope.actor = Actor::Soul(by.1);
                e
            })
            .collect();
        self.ready.push(Ready {
            by: Some(by),
            activity,
            step,
            effects,
            holders: Vec::new(),
        });
    }

    /// What bay `bay`'s empty slots wait on as `tree` has it now ([`sim::structure::F_WAITS`], #5374), written on
    /// `tree`, its entry returned to go in the same part as the change to the bay's slots (a seating, a take, a frame
    /// laid down, a retiring holder's set-down), even when the field holds it already: the entry names the bay, and its
    /// value is computed again at the part's commit ([`waits_at_commit`]), which leaves it out where the field holds it.
    /// Nothing for a node not a bay; a write refused is said and left out.
    pub fn waits_written(&self, tree: &mut Tree, now: Micros, bay: Option<Id>) -> Vec<Effect> {
        let Some((bay, (sets, _))) =
            bay.and_then(|b| Some((b, waits_change(tree, &self.seating.structure, b)?)))
        else {
            return Vec::new();
        };
        let Some(audience) = tree
            .handle(bay)
            .and_then(|h| tree.node(h))
            .map(|n| n.audience())
        else {
            return Vec::new();
        };
        let body = replica::effects::Body::Changes(
            sets.into_iter()
                .map(|change| replica::effects::ChangeRec {
                    change,
                    rest: replica::effects::Rest::new(),
                })
                .collect(),
        );
        let mut log = sim::slots::hands::Log::new(
            self.seating.header.clone(),
            self.seating.rules.clone(),
            tree.next(),
        );
        match log.write(tree, now, vec![(bay, audience, body)]) {
            Ok(()) => log.parts.into_iter().flatten().collect(),
            Err(r) => {
                eprintln!("worldd: {}'s waits are not written: {r}", show(bay));
                Vec::new()
            }
        }
    }

    /// At the world's start (#5374, E209): every assembly whose facts ([`sim::structure::F_WAITS`],
    /// [`sim::structure::F_BRACED`]) are absent or not what they are now ([`Assembly::facts`]): a seeded or imported
    /// one, or one a creator's edit changed before a restart. Once; a restart with nothing changed writes nothing.
    pub fn start_waits(&mut self, tree: &Tree, now: Micros) -> Vec<Effect> {
        if std::mem::replace(&mut self.waits_started, true) {
            return Vec::new();
        }
        self.facts(tree, now)
    }

    /// Every assembly in `tree` whose facts ([`sim::structure::F_WAITS`], [`sim::structure::F_BRACED`]) are absent or
    /// not what they are now, its entry as the world's own: at the start ([`Assembly::start_waits`]) and right after a
    /// creator's edit (E209: one that placed an assembly or changed what fills one; the fields of the others hold
    /// already). Each is written in a part of its own (`crate::answers`), its value computed again there
    /// ([`waits_at_commit`]), so an assembly the rule refuses as it stands takes nothing else of the tick with it.
    pub fn facts(&self, tree: &Tree, now: Micros) -> Vec<Effect> {
        if !self.any() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mut todo = vec![tree.root()];
        while let Some(h) = todo.pop() {
            let Some(n) = tree.node(h) else { continue };
            todo.extend(tree.children(h).unwrap_or(&[]).iter().copied());
            if !self.seating.structure.is_assembly(n.kind().as_str()) {
                continue;
            }
            let sets = match waits_set(tree, &self.seating.structure, n.id()) {
                Some(sets) if !sets.is_empty() => sets,
                _ => continue,
            };
            match crate::carrier::entry(tree, n.id(), sets, now, Cause::World, Actor::World) {
                Ok(e) => out.push(e),
                Err(r) => eprintln!("worldd: {}'s waits are not written: {r}", show(n.id())),
            }
        }
        out
    }

    /// `part:take` (`unseat` false) or `part:unseat` (true) by crew `activity`, whose carriers stand at `front` and
    /// `back` on `ground` (µm in its frame): the part into the crew's slot, written on `tree` and waiting in
    /// [`Assembly::ready`]. `crew`, for a part that is a load with grips: every carrier where it stands, each refused
    /// `part.grip-out-of-reach` by name when it does not reach its hold as the crew will hold the part (#5067), before
    /// anything is written. The crew's node is written where the part is ([`Taken`]); its carry takes it from there.
    #[allow(clippy::too_many_arguments)]
    pub fn take(
        &mut self,
        tree: &mut Tree,
        acts: &Activities,
        mint: &mut Minter,
        now: Micros,
        by: (Id, Id),
        activity: Id,
        part: Id,
        (front, back): (Vec3, Vec3),
        ground: Id,
        unseat: bool,
        reach: i64,
        crew: Option<&Crew>,
    ) -> R<Taken> {
        let (taken, held) = self.take_check(
            tree,
            acts,
            activity,
            part,
            (front, back),
            ground,
            unseat,
            reach,
            crew,
        )?;
        let was = tree
            .handle(part)
            .and_then(|h| tree.node(h))
            .and_then(|n| n.parent());
        self.aim(tree, activity, ground)?;
        self.seating
            .take(tree, acts, mint, now, activity, part, taken.from, held)?;
        self.drain(tree, now, by, activity, Step::Taken, was);
        self.approaches.remove(&activity);
        self.held.insert(activity, part);
        Ok(taken)
    }

    /// An unseat's end carriers' walks to where [`unseat_place`] would have them (#7310), each judged as a put's step
    /// of its own carrier is ([`may_step`]): against the crew's other carriers and the walks already taken, every other
    /// body on the ground, and every box at a body's height (`around`), on the open ground only. An end whose walk is
    /// not clear stays where it stands. `wanted` is each end and where it would go, in order: front, then back.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn unseat_steps(
        &self,
        tree: &Tree,
        ground: Id,
        now: Micros,
        crew: &[Id],
        carriers: &[Carrier],
        node: (Vec3, Quat),
        wanted: &[(Carrier, Vec3)],
        walkable: &dyn Fn(Id, Vec3, Vec3) -> bool,
        around: &Around,
    ) -> R<Vec<Walk>> {
        let is_body = |k: &str| {
            let kinds = &self.seating.rules.kinds;
            kinds.get(k).is_some_and(|d| d.owner == "family")
        };
        let rule = StepRule {
            carriers,
            holds: &|_| false,
            from: node,
            to: node,
            track: 0,
            tree,
            ground,
            now,
            is_body: &is_body,
            crew,
            walkable,
            around,
            seen: Seen::default(),
        };
        let mut walks = Vec::new();
        for (c, to) in wanted {
            if *to != c.feet && may_step(&rule, c, &walks, *to)? {
                walks.push(Walk {
                    body: c.body,
                    from: c.feet,
                    to: *to,
                    speed: SET_IN_PACE,
                });
            }
        }
        Ok(walks)
    }

    /// [`Assembly::take`]'s checks, written nothing (#5412: a crew's `ready` is judged by them): the take as it would
    /// be written and the part's pose in the crew's slot, or the refusal the take would get.
    #[allow(clippy::too_many_arguments)]
    pub fn take_check(
        &self,
        tree: &Tree,
        acts: &Activities,
        activity: Id,
        part: Id,
        (front, back): (Vec3, Vec3),
        ground: Id,
        unseat: bool,
        reach: i64,
        crew: Option<&Crew>,
    ) -> R<(Taken, (Vec3, Quat))> {
        if self.held.contains_key(&activity) {
            return Err(refusal("part.held", show(activity)));
        }
        let s = &self.seating.structure;
        if !s.is_crew(kind_of(tree, activity)?.as_str()) {
            return Err(refusal("part.not-a-crew", show(activity)));
        }
        if !s.is_part(kind_of(tree, part)?.as_str()) {
            return Err(refusal("part.not-a-part", show(part)));
        }
        if (stored_held_box(tree, part)
            || self
                .held_boxes
                .contains(replica::world_model::plain(kind_of(tree, part)?.as_str())))
            && !(unseat && self.standing_release(tree, activity, part))
        {
            return Err(held_part_unproven(
                tree,
                activity,
                part,
                false,
                self.standing_release(tree, activity, part).then_some(part),
            ));
        }
        let ph = tree
            .handle(part)
            .ok_or_else(|| refusal("part-missing", show(part)))?;
        let owner = |id: Id| {
            kind_of(tree, id).ok().and_then(|k| {
                self.seating
                    .rules
                    .kinds
                    .get(k.as_str())
                    .map(|d| d.owner.clone())
            })
        };
        if let Some(p) = tree.node(ph).and_then(|n| n.parent()) {
            match owner(p).as_deref() {
                Some("family") => return Err(refusal("part.in-a-hand", show(p))),
                Some("activity") if p != activity => {
                    return Err(refusal("part.held-by-another", show(p)));
                }
                _ => {}
            }
        }
        if let Some(other) = tree
            .children(ph)
            .unwrap_or(&[])
            .iter()
            .filter_map(|h| tree.node(*h))
            .map(|n| n.id())
            // A hold of fewer than two may be taken over: its holder cannot carry the part out alone.
            .find(|c| {
                *c != activity
                    && owner(*c).as_deref() == Some("activity")
                    && acts.members(*c).map_or(0, <[_]>::len) >= 2
            })
        {
            return Err(refusal("part.held-by-another", show(other)));
        }
        let gh = tree
            .handle(ground)
            .ok_or_else(|| refusal("part-missing", show(ground)))?;
        let in_bay = tree
            .node(ph)
            .and_then(|n| n.parent())
            .map(|p| kind_of(tree, p))
            .transpose()?
            .is_some_and(|k| self.seating.structure.is_bay(k.as_str()));
        match (unseat, in_bay) {
            (true, false) => return Err(refusal("part.not-seated", show(part))),
            (false, true) => return Err(refusal("part.seated", show(part))),
            _ => {}
        }
        let at = xform_to(tree, ph, gh).map_err(|e| refusal("part-pose", e))?;
        let rested = tree.node(ph).and_then(|n| n.parent()) == Some(ground);
        let middle = Vec3::new(
            (front.x + back.x) / 2,
            (front.y + back.y) / 2,
            (front.z + back.z) / 2,
        );
        within_reach(at.pos.y - middle.y, reach)?;
        // A part that lies is measured, and held, by its middle (a laid frame's origin is its foot, 1.2 m from it), as
        // the lift measures it; one that stands, or one of no entry, by its origin.
        let pose = |e| refusal("part-pose", format!("{e:?}"));
        let lies = match crew {
            Some(c) => c.load.lies_along(at.rot)?.is_some(),
            None => false,
        };
        let off = match crew {
            Some(c) if lies => at.rot.rotate(c.load.middle).map_err(pose)?,
            _ => Vec3::ZERO,
        };
        let (dx, dz) = (
            i128::from(at.pos.x + off.x - middle.x),
            i128::from(at.pos.z + off.z - middle.z),
        );
        if dx * dx + dz * dz > i128::from(GRASP).pow(2) {
            return Err(refusal(
                "part.out-of-reach",
                format!(
                    "{} is {} mm from the middle of its carriers",
                    show(part),
                    (dx * dx + dz * dz).isqrt() / 1000
                ),
            ));
        }
        let turn = yaw_toward([front.x - back.x, front.z - back.z])?;
        let inside = conj(turn)?
            .then(at.rot)
            .map_err(|e| refusal("part-pose", format!("{e:?}")))?;
        // A part that lies (a frame laid flat, whose origin is its foot) is held by its middle between its carriers, as a
        // lift holds it: its origin at their middle would put both its grips on one side of them, out of one's reach.
        // One that stands, or whose origin is over its middle already (a beam), is held where its origin is.
        let slot = match crew {
            Some(c) if lies => {
                let m = inside.rotate(c.load.middle).map_err(pose)?;
                Vec3::new(-m.x, 0, -m.z)
            }
            _ => Vec3::ZERO,
        };
        // #5067: the carry's own height: a part that stands as it is held is lifted clear of the ground, any other
        // carried where a standing body holds it (`Load::held_at`).
        let height = match crew {
            Some(c) => c.load.held_at(slot, inside)?.carried,
            None => HEIGHT,
        };
        let frame = Vec3::new(middle.x, middle.y + height, middle.z);
        // The crew's node is set where the part is, so its change of parent moves nothing (#5067): from there the
        // crew's carry takes it into its carriers' hands on a track (`Carry::take_up`), never in one step.
        let slid = turn.rotate(slot).map_err(pose)?;
        let from = Vec3::new(at.pos.x - slid.x, at.pos.y - slid.y, at.pos.z - slid.z);
        // #5067: every carrier reaches the hold the carry's rule gives it, as the crew will hold the part (the node
        // where the take holds it, the part in its slot turned as it is).
        let carriers = match crew {
            Some(crew) => crew.carriers((slot, inside))?,
            None => Vec::new(),
        };
        // #6152: one rule, chosen here and kept by the carry. A take lifts its part straight up and the carry holds it
        // there, off its carriers' middle, when every carrier reaches its grip there; otherwise (and for an unseat)
        // it brings the part to their middle on its track, and reach is judged there (`Carry::take_up`).
        let up = Carry::straight_up((from, turn), (frame, turn)).0;
        let held = !unseat && out_of_reach(&carriers, (up, turn)).is_ok();
        let held_at = if held { up } else { frame };
        // E202: refused naming the grip and where to stand for it.
        if let Some(c) = crew {
            let axis = c.load.lies_along(at.rot)?;
            let m = [at.pos.x + off.x, at.pos.z + off.z];
            c.reach((slot, inside), (held_at, turn), m, axis)?;
        }
        out_of_reach(&carriers, (held_at, turn))?;
        Ok((
            Taken {
                from: (from, turn),
                to: (frame, turn),
                lay: (at.pos, at.rot),
                carriers,
                rested,
                held,
            },
            (slot, inside),
        ))
    }

    /// The take of `part:raise` and `part:lower` (#5067): `part`, lying or standing on `ground`, into crew `activity`'s
    /// slot with the crew's node set where the part is, turned as it is, so the part rides it unturned at its origin
    /// (its foot) and nothing moves. Written on `tree` and waiting in [`Assembly::ready`] as a take. Returns where the
    /// part is on `ground`.
    #[allow(clippy::too_many_arguments)]
    pub fn pivot(
        &mut self,
        tree: &mut Tree,
        acts: &Activities,
        mint: &mut Minter,
        now: Micros,
        by: (Id, Id),
        activity: Id,
        part: Id,
        ground: Id,
    ) -> R<(Vec3, Quat)> {
        if self.held.contains_key(&activity) {
            return Err(refusal("part.held", show(activity)));
        }
        let s = &self.seating.structure;
        if !s.is_crew(kind_of(tree, activity)?.as_str()) {
            return Err(refusal("part.not-a-crew", show(activity)));
        }
        if !s.is_part(kind_of(tree, part)?.as_str()) {
            return Err(refusal("part.not-a-part", show(part)));
        }
        let (ph, gh) = match (tree.handle(part), tree.handle(ground)) {
            (Some(p), Some(g)) => (p, g),
            _ => return Err(refusal("part-missing", show(part))),
        };
        let owner = |id: Id| {
            kind_of(tree, id).ok().and_then(|k| {
                self.seating
                    .rules
                    .kinds
                    .get(k.as_str())
                    .map(|d| d.owner.clone())
            })
        };
        // Another crew of two or more on the part holds it: theirs to raise or lower.
        if let Some(other) = tree
            .children(ph)
            .unwrap_or(&[])
            .iter()
            .filter_map(|h| tree.node(*h))
            .map(|n| n.id())
            .find(|c| {
                *c != activity
                    && owner(*c).as_deref() == Some("activity")
                    && acts.members(*c).map_or(0, <[_]>::len) >= 2
            })
        {
            return Err(refusal("part.held-by-another", show(other)));
        }
        let at = xform_to(tree, ph, gh).map_err(|e| refusal("part-pose", e))?;
        let was = tree.node(ph).and_then(|n| n.parent());
        self.aim(tree, activity, ground)?;
        self.seating.take(
            tree,
            acts,
            mint,
            now,
            activity,
            part,
            (at.pos, at.rot),
            (Vec3::ZERO, Quat::IDENTITY),
        )?;
        self.drain(tree, now, by, activity, Step::Taken, was);
        self.approaches.remove(&activity);
        self.held.insert(activity, part);
        Ok((at.pos, at.rot))
    }

    /// The end of a raise or a lowering (#5067): crew `activity`'s `part` out of its slot onto `ground` at `at` (its
    /// position and turn there), its crew holding it on (`hold`: a part stood up, their node under it) or their node at
    /// rest (one laid down). No track: the part is there already. Checked as a seating is (`site.occupied` when a body
    /// stands where it would be, each body judged by its own `radius`, mm, its size class's: #7584), then written on
    /// `tree` and waiting in [`Assembly::ready`] as a seating.
    #[allow(clippy::too_many_arguments)]
    pub fn settle(
        &mut self,
        tree: &mut Tree,
        acts: &Activities,
        mint: &mut Minter,
        now: Micros,
        by: (Id, Id),
        activity: Id,
        part: Id,
        ground: Id,
        at: (Vec3, Quat),
        hold: bool,
        reach: i64,
        radius: &dyn Fn(Id) -> i64,
    ) -> R<()> {
        let target = Target {
            to: Frame {
                node: ground,
                slot: None,
            },
            place: at.0,
            turn: at.1,
            at: at.0,
            joins: Vec::new(),
            hold,
        };
        self.aim(tree, activity, ground)?;
        let done = self
            .seating
            .check_by(
                tree,
                acts,
                &mut mint.clone(),
                activity,
                part,
                &target,
                reach,
                &[],
                radius,
            )
            .and_then(|()| {
                self.seating
                    .put(tree, acts, mint, now, activity, part, &target)
            });
        if let Err(r) = done {
            self.seating.parts.clear();
            return Err(r);
        }
        self.drain(tree, now, by, activity, Step::Seated, None);
        Ok(())
    }

    /// The end of a raise into a holder's slot (#5067): crew `activity`'s `part`, standing at `at` (the slot's point on
    /// the crew's ground, the part slid there), seated in slot `k` of `holder` with its crew holding it, their node
    /// under it. Checked as a seating is (`slot.occupied`, `site.occupied`, the holder's rules), then written on `tree`
    /// and waiting in [`Assembly::ready`] as a seating. A standing part in a holder is joined to nothing by default, as
    /// a put's is. Each body where the part goes is judged by its own `radius` (mm, its size class's: #7584), as
    /// [`Assembly::settle`] judges it.
    #[allow(clippy::too_many_arguments)]
    pub fn settle_into(
        &mut self,
        tree: &mut Tree,
        acts: &Activities,
        mint: &mut Minter,
        now: Micros,
        by: (Id, Id),
        activity: Id,
        part: Id,
        (holder, k, at, turned): (Id, u64, Vec3, Quat),
        ground: Id,
        reach: i64,
        radius: &dyn Fn(Id) -> i64,
    ) -> R<()> {
        self.aim(tree, activity, ground)?;
        // Turned as the slot, or a half turn from it for a part the same either way (`turned`: its pose on the ground).
        let turn = {
            let (bh, gh) = tree
                .handle(holder)
                .zip(tree.handle(ground))
                .ok_or_else(|| refusal("part-nowhere", show(holder)))?;
            let x = xform_to(tree, bh, gh).map_err(|e| refusal("part-pose", e))?;
            conj(x.rot)?
                .then(turned)
                .map_err(|e| refusal("part-pose", format!("{e:?}")))?
        };
        let target = Target {
            to: Frame {
                node: holder,
                slot: Some(k),
            },
            place: Vec3::ZERO,
            turn,
            at,
            joins: Vec::new(),
            hold: true,
        };
        let done = self
            .seating
            .check_by(
                tree,
                acts,
                &mut mint.clone(),
                activity,
                part,
                &target,
                reach,
                &[],
                radius,
            )
            .and_then(|()| {
                self.seating
                    .put(tree, acts, mint, now, activity, part, &target)
            });
        if let Err(r) = done {
            self.seating.parts.clear();
            return Err(r);
        }
        self.drain(tree, now, by, activity, Step::Seated, Some(holder));
        Ok(())
    }

    /// `part:put` by crew `activity`, its node now at `from` on `ground` and its members reaching `reach` µm: the
    /// part to `to`'s slot `slot` (or to `point` in `to`'s frame), joined to `joins` (by default, a bearing part to the
    /// bay's standing parts, a resting part to its bearing ones). `carriers`: everyone holding the part, each within
    /// reach of its hold where the set-in track starts, and to its end standing within reach or walking beside the part
    /// ([`ways`], `walkable` as there), or the put is refused `part.grip-out-of-reach` (#5067). `places`: each
    /// carrier's place from the crew's node, in its frame (µm), where one that would stand where the part goes, or
    /// one off its place and out of reach, is walked to (#5528). One who still would is stepped to the first point
    /// clear of the part on its line, else on that line turned up to 90° either way ([`clear_out`], #7187), at most
    /// [`STEP_OUT`] beyond its place or where it would stand, that passes [`may_step`] against all that is `around`
    /// (#5612); when one has none, the put is refused naming the first such.
    /// Refused before anyone moves; else the set-in track is written on `tree`, the seating waits for its end
    /// ([`Assembly::due`]), and the walks returned are the caller's to start.
    #[allow(clippy::too_many_arguments)]
    pub fn put(
        &mut self,
        tree: &mut Tree,
        acts: &Activities,
        mint: &Minter,
        now: Micros,
        by: (Id, Id),
        activity: Id,
        (to, slot, point): (Id, Option<u64>, Option<Vec3>),
        joins: Option<Vec<Id>>,
        reach: i64,
        from: (Vec3, Quat),
        ground: Id,
        apart: i64,
        carriers: &[Carrier],
        places: &[(Id, Vec3)],
        walkable: &dyn Fn(Id, Vec3, Vec3) -> bool,
        feed: Option<&Feed<Tree>>,
        around: &Around,
    ) -> R<(Vec<Effect>, Vec<Walk>)> {
        self.approaches.remove(&activity);
        let part = *self
            .held
            .get(&activity)
            .ok_or_else(|| refusal("part.not-held", show(activity)))?;
        if self.busy(activity) {
            return Err(refusal("part.setting-in", show(activity)));
        }
        let s = &self.seating.structure;
        let (pk, tk) = (kind_of(tree, part)?, kind_of(tree, to)?);
        let (th, gh) = match (tree.handle(to), tree.handle(ground)) {
            (Some(t), Some(g)) => (t, g),
            _ => return Err(refusal("part-nowhere", show(to))),
        };
        let bay = slot.is_some() && s.is_bay(tk.as_str());
        let (place, at) = match (slot, point) {
            (Some(k), _) => {
                let at = slot_points(tree, th, gh)
                    .map_err(|e| refusal("part-pose", e))?
                    .into_iter()
                    .find(|(n, _)| *n == k)
                    .map(|(_, p)| p)
                    .ok_or_else(|| {
                        refusal("slot.unknown", format!("{} has no slot {k}", show(to)))
                    })?;
                (Vec3::ZERO, at)
            }
            (None, Some(p)) => {
                let x = xform_to(tree, th, gh).map_err(|e| refusal("part-pose", e))?;
                (p, x.point(p).map_err(|e| refusal("part-pose", e))?)
            }
            (None, None) => return Err(refusal("part-needs-a-place", "parameter 2 or 3")),
        };
        let (dx, dz) = (i128::from(at.x - from.0.x), i128::from(at.z - from.0.z));
        // Beyond a put's reach only a feed takes it (below).
        let far_off = (dx * dx + dz * dz > i128::from(PUT_REACH).pow(2)).then(|| {
            refusal(
                "part.out-of-reach",
                format!(
                    "{} mm from where it would go",
                    (dx * dx + dz * dz).isqrt() / 1000
                ),
            )
        });
        // #5067: where the set-in's track ends, the crew's node posed so the part, in its slot as it is held, is
        // exactly where it is seated (at `at`, turned as `to` is): it is never moved or turned at the commit.
        let pose = |e| refusal("part-pose", format!("{e:?}"));
        let held = tree
            .handle(part)
            .and_then(|h| tree.node(h))
            .and_then(|n| n.place())
            .ok_or_else(|| refusal("part.not-held", show(part)))?;
        let x = xform_to(tree, th, gh).map_err(|e| refusal("part-pose", e))?;
        // A part the same turned a half turn about its upright is seated turned the nearer way to how it is held now
        // (#5067: `symmetry` `front_back`).
        let seat_turn = self.seating_turn(
            pk.as_str(),
            tk.as_str(),
            slot,
            from.1.then(held.orientation).map_err(pose)?,
            x.rot,
        )?;
        let end = {
            let q = x
                .rot
                .then(seat_turn)
                .map_err(pose)?
                .then(conj(held.orientation)?)
                .map_err(pose)?;
            let o = q.rotate(held.position).map_err(pose)?;
            (Vec3::new(at.x - o.x, at.y - o.y, at.z - o.z), q)
        };
        // #5067: every carrier is within reach of its hold where the set-in starts, and to its end stands within reach
        // or walks beside the part. One who can do neither is refused by name, never named as holding.
        let ends = match acts.members(activity) {
            Some([f, b, ..]) => [f.body, b.body],
            _ => return Err(refusal("crew.size", show(activity))),
        };
        // Joins named by the put are its own (`--joins`): never filtered. Else the default ([`default_joins`]).
        let joins = match (joins, slot) {
            (Some(j), _) => j,
            (None, Some(k)) if bay => default_joins(tree, s, th, k, &|_| true),
            (None, _) => Vec::new(),
        };
        // #5528: a carrier's place on the crew's ground with the crew's node at `node` (`places`, as a crew walk keeps
        // it), on the plan at its feet's height.
        let spot = |c: &Carrier, (p, q): (Vec3, Quat)| -> R<Option<Vec3>> {
            let Some((_, o)) = places.iter().find(|(b, _)| *b == c.body) else {
                return Ok(None);
            };
            let o = q.rotate(*o).map_err(pose)?;
            Ok(Some(Vec3::new(p.x + o.x, c.feet.y, p.z + o.z)))
        };
        let moved = |c: &Carrier, feet: Vec3| Carrier { feet, ..*c };
        // #7579: a carrier whose place where the part goes will not do, and the crew's next step for it. Where it
        // could stand for a take again ([`retake_point`], judged where the part goes: its own class's cut, its hold
        // there, and its walk to it now), carried back to where the part is now: set down, the part lies where it is
        // held, and a take keeps each carrier where it stood from it. Else the largest smaller class that would fit.
        let pose_err = |e| refusal("part-pose", format!("{e:?}"));
        let back_end = conj(end.1)?;
        // On the plan: the node's height over the feet is no part of where a carrier stands from the part.
        let now_of = |p: Vec3| -> R<Vec3> {
            let e = back_end
                .rotate(Vec3::new(p.x - end.0.x, 0, p.z - end.0.z))
                .map_err(pose_err)?;
            let w = from.1.rotate(e).map_err(pose_err)?;
            Ok(Vec3::new(from.0.x + w.x, p.y, from.0.z + w.z))
        };
        let cut_by = |radius: i64, at: Vec3| {
            sim::ground::scene::cut_at(
                tree,
                ground,
                part,
                Frame { node: to, slot },
                place,
                seat_turn,
                radius,
                at,
            )
            .map_err(|e| refusal("seating.unread", e))
        };
        type Way = Result<Vec3, Option<replica::kinds::sizes::Size>>;
        let retake = |c: &Carrier, base: Vec3| -> R<Way> {
            let own = radius_of(around, c.body);
            let reaches = |p: Vec3| out_of_reach(&[moved(c, p)], end).is_ok();
            let walk_now = |p: Vec3| now_of(p).is_ok_and(|w| walkable(c.body, c.feet, w));
            let find = |r: i64| retake_point(end.0, base, &|p| cut_by(r, p), &reaches, &walk_now);
            if let Some(p) = find(own)? {
                return Ok(Ok(now_of(p)?));
            }
            for class in replica::kinds::sizes::Size::ALL.iter().rev() {
                if class.radius_mm() < own && find(class.radius_mm())?.is_some() {
                    return Ok(Err(Some(*class)));
                }
            }
            Ok(Err(None))
        };
        // #5528: one off its place (a crew walk ends within 0.3 m of its goal; one held up catches up behind it) and
        // so out of reach where the set-in starts is judged at its place there, and walked from where it stands to its
        // place at the track's end.
        let mut judged = carriers.to_vec();
        let mut off = Vec::new();
        for j in &mut judged {
            if out_of_reach(&[*j], from).is_ok() {
                continue;
            }
            if let Some(s) = spot(j, from)?
                && out_of_reach(&[moved(j, s)], from).is_ok()
            {
                off.push(*j);
                j.feet = s;
            }
        }
        // Those walked to their places are not asked to stand or to walk beside the part from where they stand.
        let rest: Vec<Carrier> = carriers
            .iter()
            .filter(|c| !off.iter().any(|o| o.body == c.body))
            .copied()
            .collect();
        let clear = |at| {
            sim::ground::scene::cut_at(
                tree,
                ground,
                part,
                Frame { node: to, slot },
                place,
                seat_turn,
                sim::ground::HUMAN_RADIUS,
                at,
            )
            .is_ok_and(|inside| !inside)
        };
        // Preserve the same translation of the actual end feet that admitted_clear_from
        // checked, including the sub-millimetre residuals omitted from the public hint.
        let mut admit = |p: Vec3| {
            if let (Some(slot), Some(members), Some(first)) = (
                slot,
                acts.members(activity),
                judged.iter().find(|c| c.body == ends[0]),
            ) && let Ok(front) = p.minus(from.0).and_then(|d| first.feet.plus(d))
            {
                self.approaches.insert(
                    activity,
                    Admitted {
                        part,
                        goal: (to, slot),
                        joins: members.iter().map(|m| m.intent).collect(),
                        approach: Approach::Straight(front),
                    },
                );
            }
        };
        let straight = match far_off {
            Some(r) => Err(r),
            None => ways_turning(&rest, ends, from.0, end.0, (from.1, end.1), walkable),
        };
        // FOR-FABLE 6: a part that rests on others, its straight set-in not admitted, is fed over them when it can be
        // (judged where its carriers stand: a feed walks nobody to a place first).
        let rests = bay && !s.stands(pk.as_str()) && !joins.is_empty();
        let mut feeding = None;
        let mut unwalked = None;
        let mut walks = match (straight, feed.filter(|_| rests)) {
            (Ok(w), _) => w,
            (Err(mut r), Some(feed)) => {
                match fed_stating(&*tree, carriers, from, end, feed, &mut unwalked) {
                    Ok(f) => {
                        let w = f.walks.clone();
                        feeding = Some(f);
                        w
                    }
                    Err(why) => {
                        // A straight set-in admitted from nearby keeps its own answer, as before the feed (the client
                        // carries the crew there and asks again): the feed's is for a part with no such place.
                        if matches!(r.name, "part.grip-out-of-reach" | "part.out-of-reach")
                            && let Some(p) = admitted_clear_from(
                                &judged,
                                ends,
                                from,
                                end,
                                walkable,
                                &clear,
                                &|p| (feed.clear)(&*tree, from, (p, from.1)).is_ok(),
                            )
                        {
                            admit(p);
                            r.detail = format!(
                                "{}; {ADMITTED_AT} x={} z={} mm",
                                r.detail,
                                p.x / 1000,
                                p.z / 1000
                            );
                            return Err(r);
                        }
                        // Where it would work comes first: a refusal's detail is cut short where it is long.
                        let whence = match fed_from(&*tree, end, from.0.y, feed) {
                            Some((p, front)) => {
                                if let (Some(slot), Some(members)) = (slot, acts.members(activity))
                                    && crate::engine::steps::member_parent(tree, activity).is_some()
                                {
                                    self.approaches.insert(
                                        activity,
                                        Admitted {
                                            part,
                                            goal: (to, slot),
                                            joins: members.iter().map(|m| m.intent).collect(),
                                            approach: Approach::Feed(p, end.1),
                                        },
                                    );
                                }
                                format!(
                                    "{FED_FROM} x={} z={} mm, its crew's {} toward its slot",
                                    p.x / 1000,
                                    p.z / 1000,
                                    if front { "front" } else { "back" }
                                )
                            }
                            None => "no place beside it is clear to feed it from".to_owned(),
                        };
                        r.detail = format!(
                            "{whence}; not fed from here: {} ({}); not set in: {}",
                            why.name, why.detail, r.detail
                        );
                        // #8717: the feed's walk beside the part was judged against the ground and what rests on it,
                        // never a body. The fact is kept with this refusal as it is returned; its name and words stay.
                        let tested = unwalked.map(|(body, a, b)| {
                            let room = (feed.radius)(body) + sim::ground::CUT_ROOM;
                            let met = met_at_rest(tree, ground, a, b, room);
                            Tested::AtRest {
                                thing: met.map(|m| m.0),
                                loose: met.is_some_and(|m| m.1),
                            }
                        });
                        let stated = Stated { refusal: r, tested };
                        return Err(Self::state(&mut self.stated, activity, stated));
                    }
                }
            }
            // #5067: refused, it says where the crew's node would be admitted from, nearest where it is: the same
            // admission (`ways`) with the whole crew there, so a client carries it there and asks again.
            (Err(mut r), None)
                if matches!(r.name, "part.grip-out-of-reach" | "part.out-of-reach") =>
            {
                if let Some(p) =
                    admitted_clear_from(&judged, ends, from, end, walkable, &clear, &|p| {
                        feed.is_none_or(|f| (f.clear)(&*tree, from, (p, from.1)).is_ok())
                    })
                {
                    admit(p);
                    r.detail = format!(
                        "{}; {ADMITTED_AT} x={} z={} mm",
                        r.detail,
                        p.x / 1000,
                        p.z / 1000
                    );
                }
                return Err(r);
            }
            (Err(r), None) => return Err(r),
        };
        // #5528: those off their places walk to them on a straight set-in (a fed one judged them where they stand).
        for c in off.iter().filter(|_| feeding.is_none()) {
            match spot(c, end)? {
                Some(to)
                    if out_of_reach(&[moved(c, to)], end).is_ok()
                        && walkable(c.body, c.feet, to) =>
                {
                    walks.retain(|w| w.body != c.body);
                    walks.push(Walk {
                        body: c.body,
                        from: c.feet,
                        to,
                        speed: 0,
                    });
                }
                // It cannot walk to its place: refused by its reach where it stands, saying why and what next.
                there => {
                    let mut r = out_of_reach(&[*c], from)
                        .err()
                        .unwrap_or_else(|| refusal("part.grip-out-of-reach", show(c.body)));
                    let why = match there {
                        Some(p) => format!(
                            "its place at the track's end, {},{} m, is {}",
                            metres(p.x),
                            metres(p.z),
                            if out_of_reach(&[moved(c, p)], end).is_ok() {
                                "not ground it can walk to"
                            } else {
                                "out of its reach"
                            }
                        ),
                        None => "it has no place in the crew".to_owned(),
                    };
                    let again = put_words(activity, Frame { node: to, slot }, at);
                    let way = retake(c, there.unwrap_or(c.feet))?;
                    r.detail = format!(
                        "{}; off its place: {why}; {}",
                        r.detail,
                        retake_words(activity, part, &again, &[(c.body, way)])
                    );
                    return Err(r);
                }
            }
        }
        let mut joined = Vec::new();
        for other in joins {
            let other_kind = kind_of(tree, other)?;
            s.mates(pk.as_str(), other_kind.as_str())?;
            let ty = s
                .joint_type(pk.as_str(), other_kind.as_str())
                .and_then(Name::new)
                .ok_or_else(|| refusal("joint-undeclared", pk.as_str()))?;
            joined.push((ty, other));
        }
        let target = Target {
            to: Frame { node: to, slot },
            place,
            turn: seat_turn,
            at,
            joins: joined,
            hold: bay && s.stands(pk.as_str()),
        };
        self.aim(tree, activity, ground)?;
        // The crew's own carriers are not where they stand now when it is seated (#5067: those who walk beside it),
        // nor counted as standing where it goes (#5528): left out here, each judged just below; everyone is counted
        // again when its track ends ([`Assembly::due`]).
        let walking: Vec<Id> = carriers.iter().map(|c| c.body).collect();
        self.seating
            .check_by(
                tree,
                acts,
                &mut mint.clone(),
                activity,
                part,
                &target,
                reach,
                &walking,
                &|b| radius_of(around, b),
            )
            .map_err(|r| next_put(r, activity, &target))?;
        // #5528: the crew's own carriers hold the part and the set-in track is theirs: none counts as standing where
        // it goes. One that would end there is walked to its place beside the part (`places`, as a crew walk keeps
        // it); one whose place is there too, or that cannot walk or reach from it, is stepped just clear below (#5612).
        // Judged with the room the walkers' ground keeps a body from a box (its radius and the margin), as the commit's
        // BUILDSAFE judges whether the part buries it: one the site's body radius lets stand within that margin of
        // the part is left on no walkable spot, and the seating would be refused `edit.would-bury` at its commit.
        // #5547: judged by the ground's own cut (`cut_round`), not a circle of the radius and margin: the strangers'
        // back stood 341 mm from a post, clear of that circle and off the cut ground, and the put was refused
        // `off-surface` at its commit.
        // #7230: each carrier by its own size class's radius, as the walkers' map cuts round that class.
        let inside = |body: Id, at: Vec3| {
            sim::ground::scene::cut_at(
                tree,
                ground,
                part,
                target.to,
                place,
                seat_turn,
                radius_of(around, body),
                at,
            )
            .map_err(|e| refusal("seating.unread", e))
        };
        // A fed part's walks are its feed's own: a carrier who would end where it goes (where it walks to, steps aside
        // to, else where it stands) is refused by name before anyone moves, never walked elsewhere.
        let is_body = |k: &str| {
            let kinds = &self.seating.rules.kinds;
            kinds.get(k).is_some_and(|d| d.owner == "family")
        };
        if let Some(f) = &feeding {
            // Neither path of a fed pass may cross a
            // bystander or another seated part outside the target assembly.
            if !f.asides.is_empty() || !f.walks.is_empty() {
                let joined = crate::engine::steps::member_parent(tree, activity).is_some();
                let open =
                    |k: Name| replica::world_model::plain(k.as_str()) == sim::ground::scene::GROUND;
                let seen = kind_of(tree, ground)
                    .is_ok_and(open)
                    .then(|| {
                        let closed = |k: &str| self.closed.contains(k);
                        others(tree, ground, &walking, now, &is_body, &closed, around)
                    })
                    .flatten();
                for w in f.asides.iter().map(|(w, _)| w).chain(&f.walks) {
                    let radius = radius_of(around, w.body);

                    // #8717: what stops the pass is stated here, where both facts are in hand: fixed geometry and
                    // things at rest (the thing met, where one child of the ground is), else the body in the way. The
                    // walker is the one that moves and is never the cause.
                    let fixed = !(around.level)(w) || !(around.clear)(tree, w.from, w.to, radius);
                    let in_way = seen.as_ref().and_then(|bodies| {
                        bodies.iter().find(|o| {
                            !pass_clear(w.from, w.to, o.at, passing_room(radius, o.reaches / 1000))
                        })
                    });
                    if fixed || seen.is_none() || in_way.is_some() {
                        if !fixed
                            && seen.is_some()
                            && let (Some(slot), Some(members)) = (slot, acts.members(activity))
                            && joined
                        {
                            self.approaches.insert(
                                activity,
                                Admitted {
                                    part,
                                    goal: (to, slot),
                                    joins: members.iter().map(|m| m.intent).collect(),
                                    approach: Approach::Passage(*w),
                                },
                            );
                        }
                        let met = fixed
                            .then(|| met_at_rest(tree, ground, w.from, w.to, radius))
                            .flatten();
                        let body = in_way.map(|o| (o.id, o.within));
                        let stated = pass_stated(w.body, fixed, met, seen.is_some(), body);
                        return Err(Self::state(&mut self.stated, activity, stated));
                    }
                }
            }
            for c in carriers {
                let ends = f
                    .asides
                    .iter()
                    .map(|(w, _)| w)
                    .chain(&f.walks)
                    .find(|w| w.body == c.body)
                    .map_or(c.feet, |w| w.to);
                if inside(c.body, ends)? {
                    return Err(refusal(
                        "site.occupied",
                        format!(
                            "{} holds {} and would stand where it goes (at {},{} m) as it is fed in",
                            show(c.body),
                            show(part),
                            metres(ends.x),
                            metres(ends.z),
                        ),
                    ));
                }
            }
        }
        let mut cut_off: Vec<(Carrier, Vec3, Option<Vec3>)> = Vec::new();
        for c in carriers.iter().filter(|_| feeding.is_none()) {
            let stands = walks
                .iter()
                .find(|w| w.body == c.body)
                .map_or(c.feet, |w| w.to);
            if !inside(c.body, stands)? {
                continue;
            }
            let there = spot(c, end)?;
            let walked = |to: Vec3| -> R<bool> {
                Ok(!inside(c.body, to)?
                    && out_of_reach(&[moved(c, to)], end).is_ok()
                    && walkable(c.body, c.feet, to))
            };
            match there {
                Some(to) if walked(to)? => {
                    walks.retain(|w| w.body != c.body);
                    walks.push(Walk {
                        body: c.body,
                        from: c.feet,
                        to,
                        speed: 0,
                    });
                }
                // #5612: stepped just clear below, once every other carrier's walk is as it was before.
                _ => cut_off.push((*c, stands, there)),
            }
        }
        // #5612: a crew's span is kept from its take, so its places can all be inside the cut, and no crew walk moves
        // them out of it. Each carrier left inside is stepped to the first point clear of it on its own line, else on
        // that line turned (#7187; [`clear_out`]), its whole walk judged against everything [`Around`] it, over a set-in long enough that no
        // such walk is faster than a set-in's pace. The first carrier with no such point refuses the put by name, with
        // its place, before anyone moves: not always the first carrier that's cut off.
        let mut span = set_in_time(dist(from.0, end.0));
        for (c, stands, there) in &cut_off {
            for base in there.iter().chain([stands]) {
                let far = i64::try_from(on_plan(c.feet, *base)).unwrap_or(i64::MAX);
                span = span.max(set_in_time(far.saturating_add(STEP_OUT)));
            }
        }
        let rule = StepRule {
            carriers,
            holds: &|b| rest.iter().any(|r| r.body == b),
            from,
            to: end,
            track: span,
            tree: &*tree,
            ground,
            now,
            is_body: &is_body,
            crew: &walking,
            walkable,
            around,
            seen: Seen::default(),
        };
        // #7579: every carrier with no such point is named in the refusal's next step, the first by name.
        let (mut first, mut stuck) = (None, Vec::new());
        for (c, stands, there) in &cut_off {
            let bases: Vec<Vec3> = there.iter().copied().chain([*stands]).collect();
            let step = |to: Vec3| may_step(&rule, c, &walks, to);
            let reaches = |p: Vec3| out_of_reach(&[moved(c, p)], end).is_ok();
            let its_cut = |p: Vec3| inside(c.body, p);
            let Some(to) = clear_out(end.0, &bases, &its_cut, Some(&reaches), &step)? else {
                first.get_or_insert((c.body, *stands, *there));
                stuck.push((c.body, retake(c, there.unwrap_or(*stands))?));
                continue;
            };
            walks.retain(|w| w.body != c.body);
            walks.push(Walk {
                body: c.body,
                from: c.feet,
                to,
                speed: 0,
            });
        }
        if let Some((body, stands, there)) = first {
            let its = there.map_or("none".to_owned(), |p| {
                format!("{},{} m", metres(p.x), metres(p.z))
            });
            let again = put_words(activity, target.to, target.at);
            return Err(refusal(
                "site.occupied",
                format!(
                    "{} holds {} and would stand where it goes (at {},{} m; its place {its}); {}",
                    show(body),
                    show(part),
                    metres(stands.x),
                    metres(stands.z),
                    retake_words(activity, part, &again, &stuck)
                ),
            ));
        }
        // The seating as it would be committed, on a copy: the world's own rules refuse it now, not at the track's end.
        let mut copy = tree.frozen();
        self.seating.put(
            &mut copy,
            acts,
            &mut mint.clone(),
            now,
            activity,
            part,
            &target,
        )?;
        self.seating.parts.clear();
        // #5067: a track as a lift's is, its node's samples written a tick at a time ([`Assembly::step`]) from here,
        // where the carry's last sample has it.
        let span = match &feeding {
            Some(f) => f.rise + f.slide,
            None => span,
        };
        let effects = Vec::new();
        if feeding.is_none() {
            for w in &mut walks {
                w.speed = pace(w.from, w.to, span);
            }
        }
        let via = feeding.as_ref().map(|f| (f.via, now + f.rise));
        let lets = feeding
            .as_ref()
            .map(|f| f.lets.iter().map(|(b, t)| (*b, now + f.rise + t)).collect())
            .unwrap_or_default();
        // A fed part's walkers set off when its slide does ([`Assembly::slides`]), not while it is raised.
        let (now_walks, walked) = match &feeding {
            Some(f) if f.rise > 0 => (Vec::new(), false),
            _ => (walks.clone(), true),
        };
        let asides = feeding
            .as_ref()
            .map(|f| {
                f.asides
                    .iter()
                    .map(|(w, t)| {
                        let at = now + f.rise + t;
                        let far = i128::from(dist(w.from, w.to));
                        let takes = far * 1_000_000 / i128::from(w.speed.max(1));
                        Aside {
                            walk: *w,
                            at,
                            there: at + Micros::try_from(takes).unwrap_or(Micros::MAX / 4),
                            out: false,
                            back: false,
                        }
                    })
                    .collect()
            })
            .unwrap_or_default();
        self.setting.insert(
            activity,
            Setting {
                part,
                checked: (now, from),
                blocked: None,
                explicit: false,
                target,
                due: now + span,
                by,
                ground,
                reach,
                start: from,
                t0: now,
                end,
                span: apart,
                holding: rest.iter().map(|c| c.body).collect(),
                walks: walks.clone(),
                via,
                fed: lets,
                walked,
                asides,
                paused: None,
            },
        );
        Ok((effects, now_walks))
    }

    pub(crate) fn check_fit(&mut self, key: Id, check: impl FnOnce(&Setting) -> R<()>) -> R<()> {
        if let Some(s) = self.setting.get(&key)
            && let Err(r) = check(s)
        {
            self.setting.remove(&key);
            return Err(r);
        }
        Ok(())
    }

    pub(crate) fn fitting(&self) -> impl Iterator<Item = (Id, &Setting)> {
        self.setting
            .iter()
            .map(|(&k, s)| (k, s))
            // A prepared seat still lives in the crew slot until its write.
            // Keep the last checked pose occupied, with no further fit steps.
            .chain(self.committing.iter().map(|(&k, s)| (k, s)))
            .chain(self.returning.iter().map(|(&k, (s, ..))| (k, s)))
    }

    pub(crate) fn fit_step(
        &mut self,
        key: Id,
        at: Micros,
    ) -> Option<(&mut Setting, (Vec3, Quat), bool)> {
        if let Some(s) = self.setting.get_mut(&key) {
            let node = s.on(at);
            return Some((s, node, false));
        }
        let (s, end, from, start) = self.returning.get_mut(&key)?;
        if s.paused.is_some() {
            return None;
        }
        let node = match s.via {
            Some(_) => s.on(s.t0 + (*end - at).max(0)),
            None => between(*from, s.start, (*start, *end), at).unwrap_or(s.start),
        };
        Some((s, node, true))
    }

    pub(crate) fn blocked_fits(&self) -> Vec<(Id, Refusal, Id, Vec<Walk>)> {
        self.setting
            .iter()
            .filter_map(|(&key, s)| Some((key, s.blocked.clone()?, s.ground, s.paths().collect())))
            .collect()
    }

    pub(crate) fn pause_return(&mut self, activity: Id, now: Micros, stopped: Vec<Walk>) {
        if let Some((s, ..)) = self.returning.get_mut(&activity) {
            s.paused.get_or_insert((now, Vec::new())).1.extend(stopped);
        }
    }

    pub(crate) fn resume_return(&mut self, activity: Id) -> Vec<Walk> {
        self.returning
            .get_mut(&activity)
            .and_then(|(s, ..)| s.paused.take())
            .map(|(_, v)| v)
            .unwrap_or_default()
    }

    /// Keep the load, hold transitions and scheduled return of the second
    /// carrier on one sample until the controller can move both again.
    fn keep_returns(&mut self, now: Micros) {
        for (s, end, _, start) in self.returning.values_mut() {
            // A blocked step delays both clocks. Shifting only the end of a straight
            // return changes its interpolation fraction and the load creeps ahead.
            let delay = if let Some((last, _)) = &mut s.paused {
                std::mem::replace(last, now)
            } else if s.blocked.take().is_some() {
                s.checked.0
            } else {
                continue;
            };
            let dt = now.saturating_sub(delay).max(0);
            *end = end.saturating_add(dt);
            *start = start.saturating_add(dt);
            s.checked.0 = now;
        }
    }

    /// The two paths of each fed pass. Until the aside has started back, it
    /// can still be walking out. Include that destination until it turns.
    pub(crate) fn wide_passes(&self, back: bool) -> Vec<(Id, Id, [Walk; 2])> {
        let pair = |id: Id, s: &Setting| {
            let [aside] = s.asides.as_slice() else {
                return None;
            };
            let [along] = s.walks.as_slice() else {
                return None;
            };
            let towards = |mut w: Walk, reverse| {
                if reverse {
                    std::mem::swap(&mut w.from, &mut w.to);
                }
                w
            };
            Some((
                id,
                s.ground,
                [
                    towards(*along, back),
                    towards(aside.walk, aside.back || (back && !aside.out)),
                ],
            ))
        };
        if back {
            self.returning
                .iter()
                .filter_map(|(&id, (s, ..))| pair(id, s))
                .collect()
        } else {
            self.setting
                .iter()
                .filter_map(|(&id, s)| pair(id, s))
                .collect()
        }
    }

    /// A mid-slide reversal can change the speed. Keep the exact track for
    /// cancellation if a body walks into its path on the way back.
    pub(crate) fn wide_return(&mut self, activity: Id, w: &Walk) -> bool {
        let Some((s, ..)) = self.returning.get_mut(&activity) else {
            return false;
        };
        if s.asides.len() != 1 || s.walks.len() != 1 {
            return false;
        }
        if s.walks[0].body == w.body {
            s.walks[0].speed = w.speed;
        }
        true
    }

    /// The walks beside fed parts whose slide starts by `now`, each once: the caller's to start, on the ground given.
    pub fn slides(&mut self, now: Micros) -> Vec<(Id, Vec<Walk>)> {
        self.setting
            .values_mut()
            .filter(|s| !s.walked && s.via.is_some_and(|(_, t)| t <= now))
            .map(|s| {
                s.walked = true;
                (s.ground, s.walks.clone())
            })
            .collect()
    }

    /// The steps off a fed part's line due by `now` ([`STEP_ASIDE`]), each once, by crew, on the ground given, and
    /// whether it is a step back: on the way in,
    /// from where a carrier let go; on a way back, onto the line again from wherever its body is, set off as the way
    /// back passes the time it was there and paced to be back by the time it stepped off. The caller's to start (a
    /// step back takes the place of a step still under way).
    pub fn asides(&mut self, now: Micros) -> Vec<(Id, Id, Walk, bool)> {
        let mut out = Vec::new();
        for (a, s) in self.setting.iter_mut() {
            for w in steps_out(&mut s.asides, now) {
                out.push((*a, s.ground, w, false));
            }
        }
        for (a, (s, end, _, _)) in self.returning.iter_mut() {
            if s.via.is_none() {
                continue;
            }
            // The way back replays the way in: at `now` it is where the way in was at `replay`.
            let replay = s.t0 + (*end - now).max(0);
            for w in steps_back(&mut s.asides, replay) {
                out.push((*a, s.ground, w, true));
            }
        }
        out
    }

    /// Whether crew `activity`'s part is being fed in, or is on its way back from a feed.
    pub fn feeding(&self, activity: Id) -> bool {
        let fed = |s: &Setting| s.via.is_some();
        self.setting.get(&activity).is_some_and(fed)
            || self.committing.get(&activity).is_some_and(fed)
            || self.returning.get(&activity).is_some_and(|r| fed(&r.0))
    }

    /// How long from `now` crew `activity`'s fed part, on its way back, is still on its slide: its walkers walk back
    /// in that time. None for a part not fed, or not on its way back.
    pub fn slide_back(&self, activity: Id, now: Micros) -> Option<Micros> {
        let (s, end, _, _) = self.returning.get(&activity)?;
        let (_, tm) = s.via?;
        // The way back replays the way in: at `now` it is where the way in was at `s.t0 + (end - now)`.
        Some((s.t0 + (end - now) - tm).max(0))
    }

    /// Where each crew's node is on its set-in track or its way back at `now` (#5067 item 3).
    pub fn tracks(&self, now: Micros) -> Vec<OnTrack<'_>> {
        let on = |from, to, times| between(from, to, times, now).unwrap_or(to);
        let going = self.setting.iter().map(|(a, s)| OnTrack {
            activity: *a,
            node: s.on(now),
            until: s.due,
            back: false,
            holding: &s.holding,
            by: s.by,
            let_go: s.let_go(now),
        });
        let back = self
            .returning
            .iter()
            .map(|(a, (s, end, from, t0))| OnTrack {
                activity: *a,
                // A fed part goes back the way it came, at the pace it came.
                node: match s.via {
                    Some(_) => s.on(s.t0 + (*end - now).max(0)),
                    None => on(*from, s.start, (*t0, *end)),
                },
                until: *end,
                back: true,
                holding: &s.holding,
                by: s.by,
                let_go: match s.via {
                    Some(_) => s.let_go(s.t0 + (*end - now).max(0)),
                    None => Vec::new(),
                },
            });
        going.chain(back).collect()
    }

    /// One tick `now` of every crew's set-in track and way back (#5067 item 3): one motion sample of each crew's node
    /// where its track has it, written on `tree`, by the put's intent and Soul. A track's last sample is written at its
    /// end ([`Assembly::due`], [`Assembly::returned`]).
    pub fn step(&mut self, tree: &mut Tree, now: Micros) -> Vec<((Id, Id), Vec<Effect>)> {
        self.keep_returns(now);
        #[allow(clippy::type_complexity)]
        let on: Vec<(Id, (Id, Id), Id, (Vec3, Quat))> = self
            .tracks(now)
            .into_iter()
            .filter(|t| now < t.until)
            .filter_map(|t| {
                let s = self
                    .setting
                    .get(&t.activity)
                    .or_else(|| self.returning.get(&t.activity).map(|r| &r.0))?;
                Some((t.activity, s.by, s.ground, t.node))
            })
            .collect();
        let mut out = Vec::new();
        for (activity, by, ground, node) in on {
            match self.hand_off(
                tree,
                now,
                activity,
                ground,
                (Owner::Mover, Owner::Mover),
                node,
                Vec3::ZERO,
            ) {
                Ok(e) => out.push((by, e)),
                Err(r) => eprintln!("worldd: a set-in's sample was not written: {r}"),
            }
        }
        out
    }

    /// Claim only the track this request actually started. An already-satisfied put owns no track.
    pub(crate) fn explicit_put(&mut self, activity: Id, intent: Id) -> Option<Micros> {
        let s = self
            .setting
            .get_mut(&activity)
            .filter(|s| s.by.0 == intent)?;
        s.explicit = true;
        Some(s.due)
    }

    pub(crate) fn current_put(&self, r: &Ready) -> bool {
        self.committing
            .get(&r.activity)
            .is_some_and(|s| s.explicit && Some(s.by) == r.by)
    }

    /// A stopped request keeps the part held, just as a refusal at the end of the track does.
    pub(crate) fn stop_put(&mut self, intent: Id) -> Option<Id> {
        for active in [&mut self.setting, &mut self.committing] {
            if let Some((&activity, _)) =
                active.iter().find(|(_, s)| s.explicit && s.by.0 == intent)
            {
                let s = active.remove(&activity)?;
                self.stopped.push((activity, s));
                return Some(activity);
            }
        }
        None
    }

    /// When crew `activity`'s set-in track began and ended, while its seating waits for its commit (#5067).
    pub fn set_in_times(&self, activity: Id) -> Option<(Id, Micros, Micros)> {
        self.committing
            .get(&activity)
            .map(|s| (s.part, s.t0, s.due))
    }

    /// Stops crew `activity`'s set-in by `why` (#5067 item 3: a carrier out of reach of its grip): refused to the put's
    /// intent and stopped as a seating refused at its track's end is ([`Assembly::stop`]).
    pub fn refuse_set_in(&mut self, activity: Id, why: Refusal) {
        if let Some(s) = self.setting.remove(&activity) {
            self.refused.push((s.by.0, s.by.1, why));
            self.stopped.push((activity, s));
        }
    }

    /// Where crew `activity`'s part is being set in, while it is on its set-in track or waits for its commit (#5373):
    /// the node and the slot its put named.
    pub fn setting_to(&self, activity: Id) -> Option<(Id, Option<u64>)> {
        let s = self
            .setting
            .get(&activity)
            .or_else(|| self.committing.get(&activity))?;
        Some((s.target.to.node, s.target.to.slot))
    }

    /// Whether a crew is setting a part in.
    pub fn setting_in(&self) -> bool {
        !self.setting.is_empty() || !self.returning.is_empty()
    }

    /// An interrupted fit can wait indefinitely for a safe path back.
    pub(crate) fn returning(&self, activity: Id) -> bool {
        self.returning.contains_key(&activity)
    }

    /// Whether crew `activity`'s part is on its way in or back, or its seating waits for its commit: then the crew is
    /// not left and does not put again.
    pub fn busy(&self, activity: Id) -> bool {
        self.setting.contains_key(&activity)
            || self.committing.contains_key(&activity)
            || self.returning.contains_key(&activity)
    }

    /// The seatings whose track has ended by `now`, written on `tree`: each waits in [`Assembly::ready`], or is refused
    /// into [`Assembly::refused`], the part left in its crew's slot. A body where the part goes is judged by its
    /// `radius` (mm, its size class's: #7566), as the put judged it.
    pub fn due(
        &mut self,
        tree: &mut Tree,
        acts: &Activities,
        mint: &mut Minter,
        now: Micros,
        radius: &dyn Fn(Id) -> i64,
    ) {
        let ended: Vec<Id> = self
            .setting
            .iter()
            .filter(|(_, s)| s.due <= now)
            .map(|(a, _)| *a)
            .collect();
        for activity in ended {
            let Some(s) = self.setting.remove(&activity) else {
                continue;
            };
            // The node's last sample at its track's end, the part exactly where it is seated, whatever its seating's
            // fate: no track runs on past it.
            match self.hand_off(
                tree,
                s.due,
                activity,
                s.ground,
                (Owner::Mover, Owner::Mover),
                s.end,
                Vec3::ZERO,
            ) {
                Ok(effects) => self.moved.push((s.by, effects)),
                Err(r) => eprintln!("worldd: a set-in track was not ended: {r}"),
            }
            // Checked again as the world is now: another crew may have filled the slot, or a Soul stepped in.
            let done = self.aim(tree, activity, s.ground).and_then(|()| {
                self.seating
                    .check_by(
                        tree,
                        acts,
                        &mut mint.clone(),
                        activity,
                        s.part,
                        &s.target,
                        s.reach,
                        &[],
                        radius,
                    )
                    .map_err(|r| next_put(r, activity, &s.target))?;
                self.seating
                    .put(tree, acts, mint, s.due, activity, s.part, &s.target)
            });
            match done {
                Ok(()) => {
                    self.drain(
                        tree,
                        s.due,
                        s.by,
                        activity,
                        if s.explicit {
                            Step::ExplicitPut
                        } else {
                            Step::Seated
                        },
                        Some(s.target.to.node),
                    );
                    self.committing.insert(activity, s);
                }
                Err(r) => {
                    self.seating.parts.clear();
                    self.refused.push((s.by.0, s.by.1, r));
                    self.stopped.push((activity, s));
                }
            }
        }
    }

    /// A take's or a seating's commit was written (`written`) or refused: a refused take's crew holds nothing; a
    /// seated part leaves its crew; a refused seating is stopped ([`Assembly::stop`]).
    pub fn written(&mut self, activity: Id, step: Step, written: bool) {
        match (step, written) {
            (Step::Taken, false) => {
                self.approaches.remove(&activity);
                self.held.remove(&activity);
            }
            (Step::Seated | Step::ExplicitPut, true) => {
                self.committing.remove(&activity);
                self.approaches.remove(&activity);
                self.held.remove(&activity);
            }
            (Step::Seated | Step::ExplicitPut, false) => {
                if let Some(s) = self.committing.remove(&activity) {
                    self.stopped.push((activity, s));
                }
            }
            (Step::Taken, true)
            | (Step::Laid, _)
            | (Step::Retired, _)
            | (Step::GenericLift, _)
            | (Step::GenericLanding, _)
            | (Step::Probe, _)
            | (Step::Together, _) => {}
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn hand_off(
        &mut self,
        tree: &mut Tree,
        now: Micros,
        activity: Id,
        ground: Id,
        (from, to): (Owner, Owner),
        (position, orientation): (Vec3, Quat),
        linear: Vec3,
    ) -> R<Vec<Effect>> {
        self.aim(tree, activity, ground)?;
        let support = match to {
            Owner::Mover => Support::Surface {
                surface: ground,
                height: 0,
            },
            _ => Support::Track,
        };
        let pose = Pose {
            frame: Frame {
                node: ground,
                slot: None,
            },
            position,
            orientation,
            support,
        };
        let change = replica::effects::Change::Motion(HandOff {
            node: activity,
            at: now,
            from,
            to,
            pose,
            linear,
            angular: Vec3::ZERO,
        });
        let body = replica::effects::Body::Changes(vec![replica::effects::ChangeRec {
            change,
            rest: replica::effects::Rest::new(),
        }]);
        let audience = self.seating.audience;
        self.seating
            .write(tree, now, vec![(activity, audience, body)])?;
        Ok(self.seating.parts.drain(..).flatten().collect())
    }

    /// Stops crew `activity`'s refused seating `s` at `now`, writing on `tree`: its node, where its set-in track has it
    /// now, handed to a straight track back to where the set-in started, the part still in its slot
    /// ([`Assembly::returned`] hands it back to the carry there). Never a jump.
    pub fn stop(
        &mut self,
        tree: &mut Tree,
        now: Micros,
        activity: Id,
        s: Setting,
    ) -> R<Vec<Effect>> {
        // From where its track has it now, back to where it started, a sample a tick (#5067: blended as the set-in is).
        let mut s = s;
        let (at, here) = s.checked;
        s.checked.0 = now;
        s.blocked = None;
        let span = match s.via {
            // A fed part goes back the way it came, at the pace it came.
            Some(_) => (at.min(s.due) - s.t0).max(0),
            None => set_in_time(dist(here.0, s.start.0)),
        };
        let effects = self.hand_off(
            tree,
            now,
            activity,
            s.ground,
            (Owner::Mover, Owner::Mover),
            here,
            Vec3::ZERO,
        )?;
        self.returning.insert(activity, (s, now + span, here, now));
        Ok(effects)
    }

    /// The crews' nodes back where their set-in started by `now`, written on `tree`: each handed from its return track
    /// to its mover there, with the setting it came back from, so the engine starts its carry again.
    pub fn returned(&mut self, tree: &mut Tree, now: Micros) -> Vec<(Id, Setting, Vec<Effect>)> {
        let due: Vec<Id> = self
            .returning
            .iter()
            .filter(|(_, (_, at, _, _))| *at <= now)
            .map(|(a, _)| *a)
            .collect();
        let mut out = Vec::new();
        for activity in due {
            let Some((s, at, _, _)) = self.returning.remove(&activity) else {
                continue;
            };
            match self.hand_off(
                tree,
                at,
                activity,
                s.ground,
                (Owner::Mover, Owner::Mover),
                s.start,
                Vec3::ZERO,
            ) {
                Ok(effects) => out.push((activity, s, effects)),
                Err(r) => {
                    eprintln!("worldd: a crew's node did not come back: {r}");
                    self.seating.parts.clear();
                }
            }
        }
        out
    }

    /// The crew's activity ended: whatever it held stays where it is.
    /// Keeps what crew `activity`'s refusal was tested against, with the refusal it belongs to, and gives the
    /// refusal back (#8717).
    fn state(kept: &mut BTreeMap<Id, Stated>, activity: Id, stated: Stated) -> Refusal {
        let refusal = stated.refusal.clone();
        match stated.tested {
            Some(_) => kept.insert(activity, stated),
            None => kept.remove(&activity),
        };
        refusal
    }

    /// What `refusal`, given to crew `activity`, was tested against (#8717): the fact kept with exactly that refusal,
    /// name and words. None for any other: a refusal that came back from another check, or with other words, states
    /// no fact.
    pub fn tested(&self, activity: Id, refusal: &Refusal) -> Option<Tested> {
        Self::stated_with(&self.stated, activity, refusal)
    }

    fn stated_with(kept: &BTreeMap<Id, Stated>, activity: Id, refusal: &Refusal) -> Option<Tested> {
        kept.get(&activity)
            .filter(|s| &s.refusal == refusal)
            .and_then(|s| s.tested)
    }

    /// Forgets what crew `activity`'s last refusal was tested against, before its next put is asked (#8717).
    pub(crate) fn unstate(&mut self, activity: Id) {
        self.stated.remove(&activity);
    }

    /// Crew `activity` holds its part and a carrier of it is not yet at its place by it (#8717): for how long now.
    pub(crate) fn settling(&mut self, activity: Id, now: Micros) -> Micros {
        let s = self.sent.entry(activity).or_insert(Settling {
            since: now,
            said: None,
        });
        now - s.since
    }

    /// What the build says while crew `activity` has not settled.
    pub(crate) fn say_short(&mut self, activity: Id, said: Stated) {
        if let Some(s) = self.sent.get_mut(&activity) {
            s.said = Some(said);
        }
    }

    pub(crate) fn short(&self, activity: Id) -> Option<&Stated> {
        self.sent.get(&activity).and_then(|s| s.said.as_ref())
    }

    /// Crew `activity`'s carriers all stand: nothing is said of their settling any more.
    pub(crate) fn settled(&mut self, activity: Id) {
        self.sent.remove(&activity);
    }

    /// Crew `activity`, carrying its part `distance` µm on the plan from its place, was refused its put at `now` for
    /// `cause` with how long that may last (none: a cause that is not counted). Whether its time is up (#8717 part
    /// 1b). The count starts with the cause and starts again only when the part is nearer its place than it has ever
    /// been in this crew's hands by more than `nearer`; another refusal of the same cause does not start it again,
    /// and a pass on which no put is asked does not come here. A cause that is not counted ends the count.
    pub(crate) fn stalls(
        &mut self,
        activity: Id,
        now: Micros,
        cause: Option<(Stall, Option<Micros>)>,
        distance: i64,
        nearer: i64,
    ) -> bool {
        self.stalls.refused(activity, now, cause, distance, nearer)
    }

    /// Crew `activity`'s put was admitted: it is stalled no more.
    pub(crate) fn unstalled(&mut self, activity: Id) {
        self.stalls.stalled.remove(&activity);
    }

    /// Place `slot` of `plan` is passed over (#8717 part 1b): `reason` was its crew's refusal when the world set its
    /// part down, `joins` the build's members then. What the build says of it from now on is returned: it names what
    /// would have it tried again.
    pub(crate) fn skip(
        &mut self,
        tree: &Tree,
        (plan, slot): (Id, u64),
        reason: Stated,
        joins: std::collections::BTreeSet<Id>,
    ) -> Refusal {
        let thing = match reason.tested {
            Some(Tested::AtRest { thing: Some(t), .. }) => Some((t, rested(tree, t))),
            _ => None,
        };
        let until = match thing {
            Some((t, _)) => format!("{} is moved or a member joins", show(t)),
            None => "a member joins".to_owned(),
        };
        let said = Stated {
            refusal: Refusal {
                name: reason.refusal.name,
                detail: format!(
                    "place {slot} is passed over until {until}: {}",
                    reason.refusal.detail
                ),
            },
            tested: reason.tested,
        };
        let refusal = said.refusal.clone();
        self.skipped
            .insert((plan, slot), Skipped { said, thing, joins });
        refusal
    }

    /// What the build says of place `slot` of `plan` while it is passed over.
    pub(crate) fn skipped(&self, plan: Id, slot: u64) -> Option<&Stated> {
        self.skipped.get(&(plan, slot)).map(|s| &s.said)
    }

    /// What a passed-over place's reason was tested against, read with exactly the refusal the build says of it.
    pub(crate) fn skipped_fact(&self, refusal: &Refusal) -> Option<Tested> {
        self.skipped
            .values()
            .find(|s| &s.said.refusal == refusal)
            .and_then(|s| s.said.tested)
    }

    /// The places of `plan` to be tried again (#8717 part 1b) are passed over no more: one whose named thing is gone
    /// or is not where it was (its parent, slot or pose), and any when a member has joined since (`joins`: the
    /// build's members now). One whose fact names no thing waits for a member. Never by the ground's version. A plan
    /// that is gone keeps nothing.
    pub(crate) fn retry_skipped(
        &mut self,
        tree: &Tree,
        plan: Id,
        joins: &std::collections::BTreeSet<Id>,
    ) {
        self.skipped.retain(|(p, _), s| {
            if tree.handle(*p).is_none() {
                return false;
            }
            if *p != plan {
                return true;
            }
            let moved = s.thing.is_some_and(|(t, was)| rested(tree, t) != was);
            !moved && joins.is_subset(&s.joins)
        });
    }

    pub fn ended(&mut self, activity: Id) {
        self.stalls.ended(activity);
        self.sent.remove(&activity);
        self.stated.remove(&activity);
        self.approaches.remove(&activity);
        self.held.remove(&activity);
        self.setting.remove(&activity);
        self.committing.remove(&activity);
        self.returning.remove(&activity);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #8717: a way that is not clear is refused in one place ([`way_blocked`]), which states what the refusal was
    /// tested against. The name is written as a literal only at [`WAY_BLOCKED`] and at the sites listed here, each
    /// still to be converted and stating no fact until then. Every later part shortens this list; a new literal
    /// anywhere else in the engine's source fails here.
    #[test]
    fn a_blocked_way_is_named_in_one_place() {
        // File (from `v2/crates`), how many literals, and what its conversion waits for.
        let listed = [
            ("worldd/src/assembly.rs", 1, "the constant itself"),
            (
                "worldd/src/engine.rs",
                2,
                "still to convert: a set-in stopped for a body, a step aside with no ground",
            ),
            (
                "worldd/src/engine/fit_room.rs",
                2,
                "still to convert: the room of a set-in, judged tick by tick",
            ),
            (
                "sim/src/activity/carry/mod.rs",
                1,
                "part 2: the load's sweep, once fixed geometry keeps what each box is",
            ),
        ];
        let literal = format!("\"{WAY_BLOCKED}\"");
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut found = BTreeMap::new();
        let mut dirs = vec![crates.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).expect("a source folder") {
                let path = entry.expect("an entry").path();
                let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if path.is_dir() {
                    // A crate's `tests` folder asserts the name as the wire has it; build output is not source.
                    if !matches!(name, "tests" | "target" | "benches") {
                        dirs.push(path);
                    }
                    continue;
                }
                if !name.ends_with(".rs") || name == "tests.rs" || name.ends_with("_tests.rs") {
                    continue;
                }
                let text = std::fs::read_to_string(&path).expect("a source file");
                let n = text
                    .lines()
                    .filter(|l| !l.trim_start().starts_with("//"))
                    .map(|l| l.matches(&literal).count())
                    .sum::<usize>();
                if n > 0 {
                    let rel = path.strip_prefix(&crates).expect("under crates");
                    found.insert(rel.to_string_lossy().replace('\\', "/"), n);
                }
            }
        }
        let want: BTreeMap<String, usize> = listed
            .iter()
            .map(|(file, n, _)| ((*file).to_owned(), *n))
            .collect();
        assert_eq!(
            found, want,
            "`{WAY_BLOCKED}` is made by `way_blocked` alone; the sites still to convert: {listed:?}"
        );
    }

    /// #8717: the fact belongs to one refusal. Another refusal given to the same crew, by name or by words, states
    /// none, and neither does the same refusal given to another crew.
    /// #8717: a body in a closed thing is read with the outermost thing that closes it, by the thing's plain kind: in
    /// one closed thing that one, in a closed thing inside another the outer one. With no closed kinds, or kinds named
    /// in full, it is read as in the open.
    #[test]
    fn a_body_in_a_closed_thing_is_read_with_the_outermost_thing_that_closes_it() {
        let at = Vec3::new(8_000_000, 0, 3_000_000);
        for rests in [Rests::Floor, Rests::Within] {
            let w = PutWorld::resting(sim::ground::scene::GROUND, at, [1_000_000, 0], rests);
            let [inner, outer] = w.holders;
            let around = Around {
                level: &|_| true,
                body: &|b| {
                    (b == w.stranger).then_some((false, replica::kinds::sizes::Build::STANDARD))
                },
                clear: &|_, _, _, _| true,
            };
            let is_body = |k: &str| replica::world_model::plain(k) == "test:walker";
            let within = |closed: &dyn Fn(&str) -> bool| {
                others(
                    &w.tree, w.ground, &w.bodies, w.now, &is_body, closed, &around,
                )
                .expect("every body is placed")
                .iter()
                .find(|o| o.id == w.stranger)
                .expect("the body not of the crew")
                .within
            };
            let full = kind_of(&w.tree, inner).expect("its kind");
            let outermost = match rests {
                Rests::Within => outer,
                _ => inner,
            };
            assert_eq!(
                within(&|k| k == "test:holder"),
                Some(outermost),
                "{rests:?}"
            );
            assert_eq!(within(&|_| false), None, "{rests:?}: no closed kinds");
            assert_eq!(
                within(&|k| k == full.as_str()),
                None,
                "{rests:?}: full names"
            );
            // The set the world keeps, made from the kinds' entries, is read the same way.
            let kinds: std::collections::BTreeSet<String> = ["test:holder".to_owned()].into();
            assert_eq!(within(&|k| kinds.contains(k)), Some(outermost), "{rests:?}");
        }
    }

    /// #8717 part 1b, a place passed over is tried again when the thing its reason names is elsewhere or when a member
    /// has joined since, and on no other pass: not while nothing has changed, and not when a member has left. One whose
    /// reason names no thing waits for a member.
    #[test]
    fn a_place_passed_over_is_tried_again_when_its_thing_moves_or_a_member_joins() {
        let world = |x| {
            let at = Vec3::new(x, 0, 3_000_000);
            PutWorld::resting(
                sim::ground::scene::GROUND,
                at,
                [1_000_000, 0],
                Rests::Floor,
            )
        };
        let (mut w, moved) = (world(8_000_000), world(8_100_000));
        let thing = w.holders[0];
        assert_eq!(thing, moved.holders[0], "the same thing, elsewhere");
        assert_ne!(rested(&w.tree, thing), rested(&moved.tree, thing));
        let (plan, slot) = (w.ground, 7);
        let [a, b] = w.bodies;
        let reason = |thing| Stated {
            refusal: refusal("part.out-of-reach", "no way in".to_owned()),
            tested: Some(Tested::AtRest {
                thing,
                loose: false,
            }),
        };
        let pass = |w: &mut PutWorld, thing| {
            let said = w
                .asm
                .skip(&w.tree, (plan, slot), reason(thing), [a].into());
            assert_eq!(w.asm.skipped(plan, slot).map(|s| &s.refusal), Some(&said));
            assert_eq!(w.asm.skipped_fact(&said), reason(thing).tested);
        };
        for named in [Some(thing), None] {
            pass(&mut w, named);
            for joins in [[a].into(), std::collections::BTreeSet::new()] {
                w.asm.retry_skipped(&w.tree, plan, &joins);
                assert!(w.asm.skipped(plan, slot).is_some(), "nothing has changed");
            }
            w.asm.retry_skipped(&moved.tree, plan, &[a].into());
            assert_eq!(
                w.asm.skipped(plan, slot).is_some(),
                named.is_none(),
                "the thing has moved"
            );
            pass(&mut w, named);
            w.asm.retry_skipped(&w.tree, plan, &[a, b].into());
            assert!(w.asm.skipped(plan, slot).is_none(), "a member has joined");
        }
    }

    /// #8717 part 1b, the count: ten seconds from the first refusal for what is at rest; a crew that keeps coming
    /// nearer its place is never interrupted, however long it takes; coming back to where it has been, another refusal
    /// of the same cause, or a pass with no put asked does not start it again; a cause that is not counted ends it.
    #[test]
    fn a_stalled_crew_is_counted_from_its_first_refusal_and_again_only_when_nearer() {
        let mut asm = Stalls::default();
        let mut mint = Minter::new(replica::ids::Scope([0x59; 16]));
        let crew = mint.mint().expect("an id");
        let at_rest = Some((Stall::AtRest, Some(STALLED_AT_REST)));
        let (s, spot) = (1_000_000, 50_000);
        // Refused at 3 m, and again every second where it stands: up at ten seconds, not before.
        for t in 0..10 {
            assert!(!asm.refused(crew, t * s, at_rest, 3_000_000, spot), "{t} s");
        }
        assert!(asm.refused(crew, 10 * s, at_rest, 3_000_000, spot));
        // A slow crew: 100 mm nearer every nine seconds over four and a half minutes, never interrupted.
        let slow = mint.mint().expect("an id");
        for k in 0..30 {
            let far = 3_000_000 - k * 100_000;
            assert!(
                !asm.refused(slow, k * 9 * s, at_rest, far, spot),
                "walk {k}"
            );
            assert!(!asm.refused(slow, k * 9 * s + 8 * s, at_rest, far, spot));
        }
        // Back to where it has been, and no nearer than its least by more than a spot: the count runs on.
        let back = mint.mint().expect("an id");
        assert!(!asm.refused(back, 0, at_rest, 2_000_000, spot));
        assert!(!asm.refused(back, 4 * s, at_rest, 2_500_000, spot));
        assert!(!asm.refused(back, 8 * s, at_rest, 2_000_000 - spot, spot));
        assert!(asm.refused(back, 10 * s, at_rest, 2_200_000, spot));
        // A cause that is not counted ends the count; the least distance stays.
        assert!(!asm.refused(back, 11 * s, None, 2_200_000, spot));
        assert!(!asm.refused(back, 12 * s, at_rest, 2_200_000, spot));
        assert!(!asm.refused(back, 21 * s, at_rest, 2_200_000, spot));
        assert!(asm.refused(back, 22 * s, at_rest, 2_200_000, spot));
        // An admitted put, or the crew's end, clears it.
        asm.stalled.remove(&back);
        assert!(!asm.refused(back, 23 * s, at_rest, 2_200_000, spot));
        asm.ended(back);
        assert!(!asm.refused(back, 40 * s, at_rest, 2_200_000, spot));
    }

    #[test]
    fn a_pass_names_no_hidden_body_and_says_no_body_only_when_none_is_in_the_way() {
        use replica::encode::Value;
        let mut mint = Minter::new(replica::ids::Scope([0x58; 16]));
        let mut id = || mint.mint().expect("an id");
        let (walker, body, container, thing) = (id(), id(), id(), id());
        let record = |s: &Stated| sim::activity::wait_record(&s.refusal, s.tested);
        let ids = |s: &Stated| {
            let r = record(s);
            (r.get(&4).cloned(), r.contains_key(&5), r.get(&6).cloned())
        };
        // A body in a closed container: the container is named as a thing, the body nowhere.
        let s = pass_stated(walker, false, None, true, Some((body, Some(container))));
        assert_eq!(
            ids(&s),
            (Some(Value::Uint(0)), false, Some(container.to_value()))
        );
        assert!(s.refusal.detail.contains(&show(container)), "{s:?}");
        assert!(!s.refusal.detail.contains(&show(body)), "{s:?}");
        assert!(!format!("{:?}", record(&s)).contains(&format!("{:?}", body.to_value())));
        // A body in the open is named.
        let s = pass_stated(walker, false, None, true, Some((body, None)));
        assert_eq!(ids(&s), (Some(Value::Uint(1)), true, None));
        // A thing at rest with a body in the way too, hidden or not: the thing, and never "no body" or the body.
        for within in [None, Some(container)] {
            let s = pass_stated(
                walker,
                true,
                Some((thing, true)),
                true,
                Some((body, within)),
            );
            assert_eq!(
                ids(&s),
                (Some(Value::Uint(0)), false, Some(thing.to_value()))
            );
            assert!(!s.refusal.detail.contains("no body"), "{s:?}");
            assert!(!s.refusal.detail.contains(&show(body)), "{s:?}");
        }
        // The bodies could not be read: "no body" is not said.
        let s = pass_stated(walker, true, Some((thing, false)), false, None);
        assert!(!s.refusal.detail.contains("no body"), "{s:?}");
        // Read, and none in the way: it is said.
        let s = pass_stated(walker, true, None, true, None);
        assert!(s.refusal.detail.ends_with(", no body"), "{s:?}");
        assert_eq!(pass_stated(walker, false, None, false, None).tested, None);
    }

    #[test]
    fn a_stated_fact_is_read_only_with_its_own_refusal() {
        let mut kept = BTreeMap::new();
        let mut mint = Minter::new(replica::ids::Scope([0x57; 16]));
        let mut id = || mint.mint().expect("an id");
        let (crew, other, body) = (id(), id(), id());
        let said = Assembly::state(
            &mut kept,
            crew,
            way_blocked(Some(Tested::Body(body)), "a needs room to pass b"),
        );
        let read = Assembly::stated_with;
        assert_eq!(read(&kept, crew, &said), Some(Tested::Body(body)));
        assert_eq!(read(&kept, other, &said), None);
        assert_eq!(
            read(&kept, crew, &refusal(WAY_BLOCKED, "other words")),
            None
        );
        assert_eq!(
            read(
                &kept,
                crew,
                &refusal("part.out-of-reach", said.detail.clone())
            ),
            None
        );
        // A later refusal that states nothing takes the earlier fact away.
        Assembly::state(&mut kept, crew, way_blocked(None, "a needs room to pass"));
        assert_eq!(read(&kept, crew, &said), None);
    }

    /// #7748: two linens a creator places on one laundry line stand at its first two places, not at its one point, and
    /// hang from them (the long side down, the top edge at the place); a third keeps its stated spot.
    #[test]
    fn things_placed_into_a_slot_of_several_stand_apart_and_hang() {
        use replica::edit::{Edit, Op, Ref, Spot};
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../content/kinds/fibre/laundry_line.json"
        );
        let line = replica::rules::json::parse(&std::fs::read_to_string(path).expect("an entry"))
            .expect("the entry");
        let rows = replica::kinds::defined::slots_of(&line).expect("the line's slots");
        let id = |n| Id::new(replica::ids::Scope([1; 16]), n).expect("an id");
        let tree = Tree::start(id(1), Name::new("souls:zone").expect("a name"));
        let spot = |slot, position| Spot {
            slot,
            position,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        };
        let place = |name, parent, at, fields| Op::Place {
            name,
            kind: Name::new("yard:thing").expect("a kind"),
            parent,
            at,
            audience: Audience::Everyone,
            fields,
        };
        let stated = Vec3::new(5_000, 0, 0);
        let none = BTreeMap::new;
        let mut edit = Edit {
            intent: id(2),
            actor: replica::effects::Actor::World,
            planned: 0,
            ops: vec![
                place(
                    1,
                    Ref::Node(id(1)),
                    spot(None, Vec3::ZERO),
                    BTreeMap::from([(sim::ground::scene::F_SLOTS, rows)]),
                ),
                place(2, Ref::New(1), spot(Some(1), Vec3::ZERO), none()),
                place(3, Ref::New(1), spot(Some(1), Vec3::ZERO), none()),
                place(4, Ref::New(1), spot(Some(1), stated), none()),
            ],
            claim: None,
        };
        placed_in_slots(&mut edit, &tree);
        let at = |k: usize| match &edit.ops[k] {
            Op::Place { at, .. } => *at,
            _ => unreachable!(),
        };
        // The line's places are 1794 mm up, its point 1500 mm: what fits it is 400 mm wide and 300 mm deep, so it hangs
        // by its depth, its width turned down, its middle 200 mm below; its depth runs along the line.
        assert_eq!(at(1).position, Vec3::new(-600_000, 94_000, 0));
        assert_eq!(at(2).position, Vec3::new(0, 94_000, 0));
        assert_eq!(at(3).position, stated);
        let turn = at(1).orientation;
        let down = turn.rotate(Vec3::new(200_000, 0, 0)).expect("turned");
        let along = turn.rotate(Vec3::new(0, 0, 150_000)).expect("turned");
        assert!(down.y.abs() > 199_000 && down.z.abs() < 1_000, "{down:?}");
        assert!(
            along.x.abs() > 149_000 && along.y.abs() < 1_000,
            "{along:?}"
        );
        assert_eq!(at(0).position, Vec3::ZERO);
    }

    /// FOR-FABLE 6: a 2x4 fed west over a beam, its crew in line east of the bay. It is raised, then slid; the carrier
    /// behind walks it in; the one by the bay, who cannot follow, lets go once the part rests on the beam, never
    /// before. With nothing to rest on, or nobody behind to hold it to the end, or the way blocked, it is refused by
    /// name. Where it would be fed from is named on the line of its length, clear of where it goes.
    #[test]
    fn a_fed_part_is_let_go_only_where_it_is_borne_and_another_holds_it() {
        let id = |n| Id::new(replica::ids::Scope([1; 16]), n).expect("an id");
        let c = |n, x: i64, gx: i64| Carrier {
            hands: None,
            body: id(n),
            feet: Vec3::new(x, 0, 0),
            reach: 2_060_000,
            grip: Vec3::new(gx, 0, 0),
        };
        // The node 2.2 m east of its slot at carrying height; the back at its west grip, by the bay.
        let from = (Vec3::new(2_200_000, HEIGHT, 0), Quat::IDENTITY);
        let to = (Vec3::new(0, 1_946_000, 0), Quat::IDENTITY);
        let crew = [c(1, 3_282_000, 732_000), c(2, 1_118_000, -732_000)];
        // Ground east of the bay only; the part rests on the beam once its west end is over it (x = 0.6 m).
        let ground = |_: &(), _: Id, _: Vec3, b: Vec3| b.x > 900_000;
        let clear = |_: &(), _: (Vec3, Quat), _: (Vec3, Quat)| Ok(());
        let borne = |_: &(), (p, _): (Vec3, Quat)| p.x - 914_000 < 600_000 && p.y == 1_946_000;
        let feed = Feed {
            most: 2_829_000,
            half_length: 914_000,
            place: 1_082_000,
            clear: &clear,
            bears: &borne,
            walk: &ground,
            radius: &|_| sim::ground::HUMAN_RADIUS,
        };
        let f = fed(&(), &crew, from, to, &feed).expect("fed");
        assert_eq!(f.via, (Vec3::new(2_200_000, 1_946_000, 0), Quat::IDENTITY));
        assert_eq!((f.rise, f.slide), (2_250_000, 5_500_000));
        assert_eq!(f.walks.iter().map(|w| w.body).collect::<Vec<_>>(), [id(1)]);
        assert_eq!(f.walks[0].to, Vec3::new(1_082_000, 0, 0));
        // It lets go where its hold is 0.7 m from its feet: the node 1.15 m out, the part's end long over the beam.
        let [(who, when)] = f.lets[..] else {
            panic!("one lets go: {:?}", f.lets)
        };
        assert_eq!(who, id(2));
        let there = between(f.via, to, (0, f.slide), when).unwrap().0;
        assert!((1_100_000..1_160_000).contains(&there.x), "{there:?}");
        // E102 (found on #5386): from where it lets go it steps 0.6 m off the part's line, there before the one walked
        // in beside the part comes within 0.6 m of where it stood: the two never end in one place.
        let [(step, set_off)] = f.asides[..] else {
            panic!("one steps aside: {:?}", f.asides)
        };
        assert_eq!((step.body, set_off), (id(2), when));
        assert_eq!(step.from, crew[1].feet);
        assert_eq!((step.to.x, step.to.z.abs()), (crew[1].feet.x, STEP_ASIDE));
        let there_by = set_off + (STEP_ASIDE * 1_000_000 + step.speed - 1) / step.speed;
        let walker = f.walks[0];
        let gap = |at: Micros| {
            let p = walked_to(&walker, f.slide, at);
            (i128::from(p.x - step.from.x).pow(2) + i128::from(p.z - step.from.z).pow(2)).isqrt()
        };
        assert!(
            gap(there_by) >= i128::from(STEP_ASIDE),
            "stepped off before the walker is near: {} mm at {there_by} µs",
            gap(there_by) / 1000
        );
        // Each end of the slide, the two stand more than a body's width apart.
        let width = 2 * replica::kinds::sizes::Size::Standard.radius_mm() * 1000;
        let end = walked_to(&walker, f.slide, f.slide);
        let apart =
            (i128::from(end.x - step.to.x).pow(2) + i128::from(end.z - step.to.z).pow(2)).isqrt();
        assert!(
            apart > i128::from(width),
            "{} mm apart at the end",
            apart / 1000
        );
        // With no ground either side of the line where it lets go, it is refused by name before anyone moves.
        let pinned = Feed {
            walk: &|_, _, _, b| b.x > 900_000 && b.z == 0,
            ..Feed { ..feed }
        };
        let r = fed(&(), &crew, from, to, &pinned).expect_err("no step aside");
        assert_eq!(r.name, WAY_BLOCKED);
        assert!(r.detail.contains(&show(id(2))), "{}", r.detail);
        // Nothing under it where the carrier by the bay would let go.
        let bare = Feed {
            bears: &|_, _| false,
            ..Feed { ..feed }
        };
        let r = fed(&(), &crew, from, to, &bare).expect_err("unborne");
        assert_eq!(r.name, "part.feed-unborne");
        assert!(r.detail.contains(&show(id(2))), "{}", r.detail);
        // Nobody behind it: both by the bay.
        let nowhere = Feed {
            walk: &|_, _, _, _| false,
            ..Feed { ..feed }
        };
        let r = fed(&(), &crew, from, to, &nowhere).expect_err("unheld");
        assert_eq!(
            r.name, "part.feed-unborne",
            "the one behind would let go off the beam"
        );
        // Both would let go where the part rests, and nobody would hold it to its slot.
        let unheld = Feed {
            walk: &|_, _, _, _| false,
            bears: &|_, _| true,
            ..Feed { ..feed }
        };
        assert_eq!(
            fed(&(), &crew, from, to, &unheld).map_err(|r| r.name).err(),
            Some("part.feed-unheld")
        );
        // The way blocked: the sweep's refusal is the feed's.
        let shut = Feed {
            clear: &|_, _, _| Err(refusal(WAY_BLOCKED, "a post")),
            ..Feed { ..feed }
        };
        assert_eq!(
            fed(&(), &crew, from, to, &shut).map_err(|r| r.name).err(),
            Some(WAY_BLOCKED)
        );
        // Too far to slide, and held across its slot's line.
        let far = (Vec3::new(3_000_000, HEIGHT, 0), Quat::IDENTITY);
        let far_crew = [c(1, 4_082_000, 732_000), c(2, 1_918_000, -732_000)];
        assert_eq!(
            fed(&(), &far_crew, far, to, &feed)
                .map_err(|r| r.name)
                .err(),
            Some("part.out-of-reach")
        );
        let across = (to.0, Quat::from_yaw_mdeg(90_000).unwrap());
        assert_eq!(
            fed(&(), &crew, from, across, &feed)
                .map_err(|r| r.name)
                .err(),
            Some("part.feed-turned")
        );
        // Where from: on the line of its length, its leading carrier 0.2 m clear of its end; with the east side shut,
        // from the west, the crew's front toward the slot.
        assert_eq!(
            fed_from(&(), to, HEIGHT, &feed),
            Some((Vec3::new(2_196_000, HEIGHT, 0), false))
        );
        let west = Feed {
            clear: &|_, a, _| match a.0.x > 0 {
                true => Err(refusal(WAY_BLOCKED, "a stair")),
                false => Ok(()),
            },
            ..Feed { ..feed }
        };
        assert_eq!(
            fed_from(&(), to, HEIGHT, &west),
            Some((Vec3::new(-2_196_000, HEIGHT, 0), true))
        );
    }

    #[test]
    fn a_wider_pair_stops_an_installed_step_when_another_body_enters() {
        guard_interrupted_pair(replica::kinds::sizes::Size::Medium, 820_000);
    }

    #[test]
    fn a_fit_awaiting_commit_still_occupies_its_final_pose() {
        use sim::controller::Joint;
        let mut world = PutWorld::new();
        world.put(1_960_000, [980_000, 980_000]).unwrap();
        let key = world.crew;
        let asm = &mut world.asm;
        let s = asm.setting.get_mut(&key).unwrap();
        let end = s.due;
        s.checked = (end, s.end);
        asm.step(&mut world.tree, end);
        // Prepare the seating on a copy. The live tree still has the carried part.
        let mut proposal = world.tree.frozen();
        asm.ready.clear();
        asm.due(&mut proposal, &world.acts, &mut world.mint, end, &|_| {
            sim::ground::HUMAN_RADIUS
        });
        assert!(asm.committing.contains_key(&key));
        assert_eq!(asm.ready.len(), 1);
        let step = asm.ready[0].step;
        assert!(step.seating());
        let mut e = crate::engine::Engine::new(
            asm.seating.header.clone(),
            asm.seating.rules.clone(),
            Vec::new(),
            replica::ids::Scope([0x72; 16]),
        );
        let c = &world.witnesses;
        let before = *c.body(world.stranger).unwrap();
        let toward = |z| {
            let mut after = before;
            after.pose.position.z = z;
            [before, after]
        };
        e.test_fitting(world.asm, key, world.load);
        for at in [end, end + 50_000, end + 30_000_000] {
            let mut joint = e.joint(&world.tree, &Default::default());
            joint.crews(at);
            assert!(joint.passes(c, toward(1_400_000)));
            assert!(
                !joint.passes(c, toward(-1_500_000)),
                "crossing the unwritten part at {at}"
            );
        }
        e.test_fit_written(key, step);
        let mut joint = e.joint(&world.tree, &Default::default());
        assert!(joint.crews(end + 30_050_000).is_empty());
    }

    #[test]
    fn fit_room_interrupted_return_stays_put_and_resumes_at_its_original_pace() {
        for fed in [false, true] {
            let mut world = PutWorld::new();
            world.put(1_960_000, [980_000, 980_000]).unwrap();
            let key = world.crew;
            let asm = &mut world.asm;
            let mut s = asm.setting.remove(&key).unwrap();
            let point = |y, z| (Vec3::new(5_000_000, y, z), Quat::IDENTITY);
            s.start = point(500_000, 0);
            s.end = point(1_100_000, 3_000_000);
            s.t0 = 1_000_000;
            s.due = s.t0 + 10_000_000;
            s.via = fed.then(|| (point(1_100_000, 0), s.t0 + 2_000_000));
            // Interruption between two controller samples, before the next proposed
            // movement can be written. Hold from the last admitted pose.
            let admitted = s.t0 + 7_000_000;
            let here = s.on(admitted);
            s.checked = (admitted, here);
            s.blocked = Some(refusal("site.occupied", "incoming"));
            let now = admitted + 50_000;
            asm.stop(&mut world.tree, now, key, s).unwrap();
            assert_eq!(asm.tracks(now)[0].node, here);
            let original = asm.returning[&key].clone();
            let t = now + (original.1 - now) / 3;
            let (s, p, back) = asm.fit_step(key, t).unwrap();
            assert!(back);
            assert!(s.blocked.is_none());
            s.checked = (t, p);
            let next = asm.tracks(t + 50_000)[0].node;
            assert_ne!(p, next);
            for delay in [50_000, 120_000_000, 240_000_000] {
                let at = t + delay;
                asm.returning.get_mut(&key).unwrap().0.blocked =
                    Some(refusal("site.occupied", "back"));
                asm.keep_returns(at);
                assert_eq!(asm.tracks(at)[0].node, p);
                assert!(asm.returned(&mut world.tree, at).is_empty());
            }
            let (s, resumed, _) = asm.fit_step(key, t + 240_050_000).unwrap();
            assert!(s.blocked.is_none());
            assert_eq!(resumed, next);
            assert_eq!(
                asm.returned(&mut world.tree, original.1 + 240_000_000)
                    .len(),
                1
            );
        }
    }

    #[test]
    fn a_standard_pair_stops_an_installed_step_when_another_body_enters() {
        guard_interrupted_pair(replica::kinds::sizes::Size::Standard, STEP_ASIDE);
    }

    fn guard_interrupted_pair(size: replica::kinds::sizes::Size, distance: i64) {
        use crate::engine::{guard_wide_passes, start_wide_return};
        use replica::kinds::sizes::{Build, Size};
        let mut world = PutWorld::new();
        world.put(1_960_000, [980_000, 980_000]).unwrap();
        let [front, back] = world.bodies;
        let (mut town, ground) = crate::testbodies::town().unwrap();
        let cut = town.duplicate();
        town.prepare_classes([Size::Medium]).unwrap();
        let mut c = sim::controller::Controller::new();
        let add = |c: &mut sim::controller::Controller, id, size, p| {
            let build = Build {
                size,
                ..Build::STANDARD
            };
            let at = town.surfaces_for(size).unwrap()[&ground]
                .place_built(
                    id,
                    Frame {
                        node: ground,
                        slot: None,
                    },
                    p,
                    Quat::IDENTITY,
                    build,
                )
                .unwrap();
            let family = replica::bodies::Family {
                name: Name::new("souls:humanoid").unwrap(),
                resources: vec![],
            };
            c.add_built(family, at, build).unwrap();
        };
        let p = |x, z: i64| Vec3::new(x, 0, 30_000_000 + z);
        add(&mut c, front, size, p(2_200_000, 0));
        add(&mut c, back, size, p(0, 0));
        let visitor = Id::new(replica::ids::Scope([8; 16]), 91).unwrap();
        add(&mut c, visitor, Size::Standard, p(0, 2_000_000));
        let along = Walk {
            body: front,
            from: p(2_200_000, 0),
            to: p(0, 0),
            speed: 420_000,
        };
        let step = Walk {
            body: back,
            from: p(0, 0),
            to: p(0, distance),
            speed: 600_000,
        };
        // A live setting at its release tick. The visitor was clear at admission.
        let s = world.asm.setting.get_mut(&world.crew).unwrap();
        s.ground = ground;
        s.walks = vec![along];
        s.asides = vec![Aside {
            walk: step,
            at: 1_000_000,
            there: 2_400_000,
            out: false,
            back: false,
        }];
        guard_wide_passes(&mut world.asm, &mut c, &town, false, 1_000_000);
        assert!(world.asm.refused.is_empty());
        let due = world.asm.asides(1_000_000);
        assert_eq!(due, [(world.crew, ground, step, false)]);
        c.carry_on(
            back,
            sim::controller::Track {
                link: None,
                line: vec![step.to],
                speed: step.speed,
                to: ground,
                arrive: None,
                hold: false,
            },
        )
        .unwrap();
        assert!(c.carried(back));
        // Same body reobserved 380 mm from its landing.
        assert!(c.remove(visitor));
        add(&mut c, visitor, Size::Standard, p(0, distance + 380_000));
        guard_wide_passes(&mut world.asm, &mut c, &town, false, 1_000_000);
        assert!(!c.carried(back));
        assert_eq!(c.body(back).unwrap().pose.position, step.from);
        assert_eq!(world.asm.refused.len(), 1);
        assert_eq!(world.asm.refused[0].2.name, WAY_BLOCKED);
        assert_eq!(world.asm.stopped.len(), 1);
        assert!(!world.asm.setting.contains_key(&world.crew));

        // Now reverse from the far end of a full slide. The visitor only
        // obstructs the walker. The other worker must stay off that line.
        let (_, mut s) = world.asm.stopped.pop().unwrap();
        let t0 = 10_000_000;
        s.t0 = 0;
        s.due = 6_000_000;
        s.via = Some((s.start, 500_000));
        s.asides[0].there = 5_950_000;
        let here = s.end;
        world
            .asm
            .returning
            .insert(world.crew, (s, t0 + 6_000_000, here, t0));
        for id in [front, back, visitor] {
            assert!(c.remove(id));
        }
        add(&mut c, front, size, along.to);
        add(&mut c, back, size, step.to);
        let crew = world.crew;
        let walk = along.back(5_500_000);
        let asm = &mut world.asm;
        if size == Size::Medium {
            // Without the class surface at reversal there is no installed
            // track to cancel. The first clear tick still needs the walk.
            assert!(start_wide_return(asm, &mut c, &cut, crew, ground, walk, t0));
            guard_wide_passes(asm, &mut c, &cut, true, t0);
            assert!(!c.carried(front));
            guard_wide_passes(asm, &mut c, &town, true, t0);
            assert_eq!(c.track_line(front).unwrap(), [along.from]);
            assert_eq!(asm.returning[&crew].0.walks[0].speed, walk.speed);
            assert!(c.remove(front));
            add(&mut c, front, size, along.to);
        }
        add(&mut c, visitor, Size::Standard, p(1_200_000, 0));
        assert!(start_wide_return(
            asm, &mut c, &town, crew, ground, walk, t0
        ));
        assert!(c.carried(front));
        guard_wide_passes(&mut world.asm, &mut c, &town, true, t0);
        assert!(!c.carried(front) && !c.carried(back));
        let before = world.asm.tracks(t0)[0].node;
        for t in [t0 + 50_000, t0 + 100_000] {
            world.asm.keep_returns(t);
            assert_eq!(world.asm.tracks(t)[0].node, before);
            assert!(world.asm.asides(t).is_empty());
            guard_wide_passes(&mut world.asm, &mut c, &town, true, t);
            assert!(!c.carried(front) && !c.carried(back));
        }
        // A retired carrier cannot keep extending a paused return. Retain
        // the other path and let normal return/leave recovery finish it.
        let paused = world.asm.returning[&world.crew].clone();
        assert!(c.remove(front));
        guard_wide_passes(&mut world.asm, &mut c, &town, true, t0 + 100_000);
        world.asm.keep_returns(t0 + 150_000);
        assert_eq!(world.asm.returning[&world.crew].1, paused.1);
        assert!(world.asm.returning[&world.crew].0.paused.is_none());
        world.asm.returning.insert(world.crew, paused);
        add(&mut c, front, size, along.to);
        assert!(c.remove(visitor));
        guard_wide_passes(&mut world.asm, &mut c, &town, true, t0 + 100_000);
        assert!(c.carried(front));
        assert_eq!(c.track_line(front).unwrap(), [along.from]);
        assert!(!c.carried(back));
        world.asm.keep_returns(t0 + 150_000);
        assert_eq!(world.asm.asides(t0 + 150_000).len(), 1);
    }

    #[test]
    fn a_wider_pair_rechecks_the_remaining_path_after_the_rise() {
        use replica::kinds::sizes::Size;
        let room = Size::Medium.apart_mm(Size::Standard);
        let p = |z| Vec3::new(0, 0, z);
        let end = p(820_000);
        assert!(pass_clear(p(0), end, p(2_000_000), room));
        // A newcomer is clear of both workers at rest but in range of the step.
        assert!(!pass_clear(p(0), end, p(1_200_000), room));
        assert!(!pass_clear(p(180_000), end, p(1_200_000), room));
        assert!(pass_clear(p(180_000), p(0), p(1_200_000), room));
        assert!(!pass_clear(end, p(0), p(-500_000), room));
    }

    #[test]
    fn a_wider_pair_steps_clear_only_with_room_and_time_after_release() {
        use replica::kinds::sizes::Size;
        let id = |n| Id::new(replica::ids::Scope([1; 16]), n).unwrap();
        let carrier = |n, x| Carrier {
            hands: None,
            body: id(n),
            feet: Vec3::new(x, 0, 0),
            reach: 2_060_000,
            grip: Vec3::ZERO,
        };
        let crew = [carrier(1, 3_200_000), carrier(2, 1_000_000)];
        let slide = 5_500_000;
        let walker = Walk {
            body: id(1),
            from: crew[0].feet,
            to: crew[1].feet,
            speed: pace(crew[0].feet, crew[1].feet, slide),
        };
        for (one, two) in [
            (Size::Medium, Size::Medium),
            (Size::Standard, Size::Large),
            (Size::Small, Size::Large),
            (Size::Large, Size::Small),
        ] {
            let room = one.apart_mm(two) * 1000;
            let radius = |body| {
                if body == id(1) {
                    one.radius_mm()
                } else {
                    two.radius_mm()
                }
            };
            let check = |width: i64, at| {
                let feed = Feed {
                    most: 2_829_000,
                    half_length: 914_000,
                    place: 1_082_000,
                    clear: &|_, _, _| Ok(()),
                    bears: &|_, _| true,
                    walk: &|_: &(), _, _, p| p.z > 0 && p.z <= width,
                    radius: &radius,
                };
                step_asides(
                    &(),
                    &crew,
                    (-2_200_000, 0),
                    slide,
                    &[walker],
                    &[(id(2), at)],
                    &feed,
                )
            };
            let at = 1_000_000;
            let steps = check(room + 40_000, at).expect("clear side");
            let [(step, start)] = steps[..] else {
                panic!("one release")
            };
            assert_eq!((step.body, start, step.from), (id(2), at, crew[1].feet));
            assert_eq!(step.to, Vec3::new(1_000_000, 0, room + 40_000));
            assert!(step.speed <= STEP_MOST_PACE);
            assert_eq!(check(room, at).unwrap_err().name, WAY_BLOCKED);
            assert_eq!(
                check(room + 40_000, 3_700_000).unwrap_err().name,
                WAY_BLOCKED
            );
        }
    }

    /// Review of the step aside (#5386): on the way in a step sets off once, at its let-go; on a way back it is taken
    /// back once, toward where it set off, as the way back passes the time it was there; one never taken is never
    /// taken back. The side is the one clear of the crew's other lines, and a step that would be faster than a walk is
    /// refused.
    #[test]
    fn a_step_aside_is_taken_once_and_back_once_clear_of_the_crew_at_a_walk() {
        let id = |n| Id::new(replica::ids::Scope([1; 16]), n).expect("an id");
        let walk = Walk {
            body: id(2),
            from: Vec3::new(1_000_000, 0, 0),
            to: Vec3::new(1_000_000, 0, -STEP_ASIDE),
            speed: SET_IN_PACE,
        };
        let aside = |w: Walk| Aside {
            walk: w,
            at: 5_000_000,
            there: 6_500_000,
            out: false,
            back: false,
        };
        let mut a = [
            aside(walk),
            aside(Walk {
                body: id(3),
                ..walk
            }),
        ];
        assert!(
            steps_out(&mut a, 4_980_000).is_empty(),
            "not before its let-go"
        );
        assert_eq!(steps_out(&mut a, 5_000_000).len(), 2, "at its let-go");
        assert!(steps_out(&mut a, 5_020_000).is_empty(), "once");
        // The way back replays the way in: a stop at 7 s replays 7 s, then 6.98 s, ...
        assert!(
            steps_back(&mut a, 6_520_000).is_empty(),
            "not while the way back is past where it stood aside"
        );
        let back = steps_back(&mut a, 6_500_000);
        assert_eq!(back.len(), 2);
        assert_eq!(
            (back[0].from, back[0].to, back[0].speed),
            (walk.to, walk.from, walk.speed)
        );
        assert!(steps_back(&mut a, 6_000_000).is_empty(), "once");
        let mut never = [aside(walk)];
        assert!(
            steps_back(&mut never, 4_000_000).is_empty(),
            "a step never taken is never taken back"
        );
        // The side: walkers on the line and 0.6 m to one side of it: it steps to the other.
        let c = |n, x: i64| Carrier {
            hands: None,
            body: id(n),
            feet: Vec3::new(x, 0, 0),
            reach: 2_060_000,
            grip: Vec3::ZERO,
        };
        let crew = [c(1, 3_200_000), c(2, 1_000_000), c(4, 3_200_000)];
        let on_line = Walk {
            body: id(1),
            from: Vec3::new(3_200_000, 0, 0),
            to: Vec3::new(1_000_000, 0, 0),
            speed: 0,
        };
        let beside = Walk {
            body: id(4),
            from: Vec3::new(3_200_000, 0, -600_000),
            to: Vec3::new(1_000_000, 0, -600_000),
            speed: 0,
        };
        let open = |_: &(), _: Id, _: Vec3, _: Vec3| true;
        let feed = Feed {
            most: 3_000_000,
            half_length: 900_000,
            place: 1_000_000,
            clear: &|_, _, _| Ok(()),
            bears: &|_, _| true,
            walk: &open,
            radius: &|_| sim::ground::HUMAN_RADIUS,
        };
        let slide = 5_500_000;
        let lets = [(id(2), 1_000_000)];
        let steps = step_asides(
            &(),
            &crew,
            (-2_200_000, 0),
            slide,
            &[on_line, beside],
            &lets,
            &feed,
        )
        .expect("a side clear of both");
        assert_eq!(
            steps[0].0.to,
            Vec3::new(1_000_000, 0, STEP_ASIDE),
            "away from the walker beside it"
        );
        // Its far side's ground shut too: refused by name.
        let south = |_: &(), _: Id, _: Vec3, b: Vec3| b.z <= 0;
        let shut = Feed {
            walk: &south,
            ..Feed { ..feed }
        };
        let r = step_asides(
            &(),
            &crew,
            (-2_200_000, 0),
            slide,
            &[on_line, beside],
            &lets,
            &shut,
        )
        .expect_err("no side clear");
        assert_eq!(r.name, WAY_BLOCKED);
        // Let go only a few ticks before the walker comes near: faster than a walk, refused.
        let late = [(id(2), 3_700_000)];
        let r = step_asides(&(), &crew, (-2_200_000, 0), slide, &[on_line], &late, &feed)
            .expect_err("no time");
        assert_eq!(r.name, WAY_BLOCKED);
        assert!(r.detail.contains("faster than a walk"), "{}", r.detail);
    }

    /// #5067 item 3: a carrier whose grip a track would take beyond its reach, on the plan or above it, is named.
    /// #5528 (six_beam under load): an end that would stand 7 mm out of reach where the set-in ends, with no ground
    /// beside the part, steps toward its hold until it is 10 mm inside its reach; with no ground that way either, it is
    /// refused by name as before.
    #[test]
    fn an_end_a_little_out_of_reach_at_the_tracks_end_steps_toward_its_hold() {
        let id = |n| Id::new(replica::ids::Scope([1; 16]), n).expect("an id");
        let c = Carrier {
            hands: None,
            body: id(5),
            feet: Vec3::ZERO,
            reach: 2_060_000,
            grip: Vec3::ZERO,
        };
        let (from, to) = (Vec3::new(600_000, 0, 0), Vec3::new(707_000, 0, 0));
        let turns = (Quat::IDENTITY, Quat::IDENTITY);
        // Beside the part is x = 107 mm; toward the hold, 17 mm.
        let toward = |_: Id, _: Vec3, b: Vec3| b.x < 100_000;
        let walks = ways_turning(&[c], [id(5), id(6)], from, to, turns, &toward).expect("admitted");
        assert_eq!(
            walks,
            vec![Walk {
                body: id(5),
                from: Vec3::ZERO,
                to: Vec3::new(17_000, 0, 0),
                speed: 0
            }]
        );
        let nowhere = |_: Id, _: Vec3, _: Vec3| false;
        let r = ways_turning(&[c], [id(5), id(6)], from, to, turns, &nowhere).expect_err("refused");
        assert_eq!(r.name, "part.grip-out-of-reach");
        assert!(r.detail.contains("707 mm"), "{}", r.detail);
    }

    #[test]
    fn a_carrier_out_of_reach_of_its_grip_is_named() {
        let body = Id::new(replica::ids::Scope([1; 16]), 5).expect("an id");
        let c = Carrier {
            hands: None,
            body,
            feet: Vec3::ZERO,
            reach: 2_060_000,
            grip: Vec3::new(350_000, 0, 0),
        };
        let node = |x: i64, y: i64| (Vec3::new(x, y, 0), Quat::IDENTITY);
        assert_eq!(out_of_reach(&[c], node(0, HEIGHT)), Ok(()));
        assert_eq!(
            out_of_reach(&[c], node(GRIP_REACH - 350_000, HEIGHT)),
            Ok(())
        );
        for (x, y) in [(GRIP_REACH - 349_999, HEIGHT), (0, 2_060_001)] {
            let r = out_of_reach(&[c], node(x, y)).expect_err("out of reach");
            assert_eq!(r.name, "part.grip-out-of-reach");
            assert!(r.detail.contains(&show(body)), "{}", r.detail);
        }
    }

    /// #5067: a frame that stands is taken from beside its edges (its own x), each carrier within reach of the edge it
    /// holds; from 2.2 m off its faces each is named out of reach, 2.16 m from its hold.
    #[test]
    fn a_standing_frames_carriers_reach_it_from_beside_its_edges_not_from_its_faces() {
        use replica::rules::json;
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../content/kinds/construction/rack_upright.json");
        let e = json::parse(&std::fs::read_to_string(p).expect("the entry")).expect("json");
        let (load, grips) = (
            Load::of(&e).expect("a load"),
            grips::grips_of(&e).expect("grips"),
        );
        let id = |n| Id::new(replica::ids::Scope([1; 16]), n).expect("an id");
        let stood = |n, x: i64, z: i64| Stood {
            body: id(n),
            feet: Vec3::new(x, 0, z),
            reach: 2_060_000,
        };
        // The frame stands at the origin, its width along x; the take keeps its turn in the crew's slot.
        let taken = |front: Stood, back: Stood| {
            let turn = yaw_toward([front.feet.x - back.feet.x, front.feet.z - back.feet.z])?;
            let crew = Crew {
                grips: &grips,
                load: &load,
                front,
                back,
                sides: &[],
            };
            let node = (Vec3::new(0, sim::activity::carry::STAND_LIFT, 0), turn);
            out_of_reach(&crew.carriers((Vec3::ZERO, conj(turn)?))?, node)
        };
        assert_eq!(
            taken(stood(1, 1_100_000, 0), stood(2, -1_100_000, 0)),
            Ok(())
        );
        let r = taken(stood(1, 0, 2_200_000), stood(2, 0, -2_200_000)).expect_err("out of reach");
        assert_eq!(r.name, "part.grip-out-of-reach");
        assert!(r.detail.contains(&show(id(1))), "{}", r.detail);
        assert!(
            r.detail.contains("2162 mm") || r.detail.contains("2161 mm"),
            "{}",
            r.detail
        );
    }

    /// E202 (#5424): a 12 ft frame lying along x is taken with its front at its place and its back 1 m beyond its own:
    /// the back, the one off its place, is named, with its grip and where to stand, though the front's hold is out of
    /// its reach too (the crew holds the frame between them); from there the take is admitted.
    #[test]
    fn e202_the_carrier_off_its_place_is_named_with_where_to_stand() {
        use replica::rules::json;
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../content/kinds/construction/rack_upright_12ft.json");
        let e = json::parse(&std::fs::read_to_string(p).expect("the entry")).expect("json");
        let (load, grips) = (
            Load::of(&e).expect("a load"),
            grips::grips_of(&e).expect("grips"),
        );
        let id = |n| Id::new(replica::ids::Scope([1; 16]), n).expect("an id");
        let stood = |n, x: i64| Stood {
            body: id(n),
            feet: Vec3::new(x, 0, 0),
            reach: 2_060_000,
        };
        let [back, front] = load.places();
        // Its middle at the origin, lying along +x; the take holds it with its middle at the crew's node, between them.
        let take = |f: i64, b: i64| {
            let crew = Crew {
                grips: &grips,
                load: &load,
                front: stood(1, f),
                back: stood(2, b),
                sides: &[],
            };
            let m = load.turn.rotate(load.middle).expect("its middle");
            let held = (Vec3::new(-m.x, 0, -m.z), load.turn);
            crew.reach(
                held,
                (Vec3::new((f + b) / 2, HEIGHT, 0), Quat::IDENTITY),
                [0, 0],
                Some([1, 0]),
            )
        };
        assert_eq!(take(front, back), Ok(()));
        let r = take(front, back - 1_000_000).expect_err("the back 1 m off");
        assert_eq!(r.name, "part.grip-out-of-reach");
        assert!(r.detail.starts_with("the back stands "), "{}", r.detail);
        assert!(r.detail.contains("grip_low"), "{}", r.detail);
        assert!(
            r.detail
                .ends_with(&format!("next: stand at ({}, 0) mm", back / 1000)),
            "{}",
            r.detail
        );
    }

    /// #6152: a take holds its part straight above where it rests when every carrier reaches its grip there, and its
    /// reach is judged where it holds it. A crew of two beside a standing frame's edges takes it straight up; the same
    /// crew stood 1.4 m to one side of it (each 1.4 m from its grip straight up, their middle within [`GRASP`] of it)
    /// has it brought to their middle, as before; a crew 2.5 m either side of it, beyond reach of its grips at their
    /// middle too, is refused `part.grip-out-of-reach`, with where to stand.
    #[test]
    fn a_take_judges_its_carriers_reach_where_it_holds_the_part() {
        let taken = |line, side| {
            let away = Vec3::new(20_000_000, 0, 20_000_000);
            let ground = sim::ground::scene::GROUND;
            PutWorld::taking(ground, away, [line, 0], Rests::Ground, Some(side))
        };
        let beside = taken(1_000_000, 0).expect("beside its edges: admitted");
        assert!(beside.straight, "beside its edges: straight up");
        let aside = taken(1_000_000, 1_400_000).expect("1.4 m to one side: admitted");
        assert!(
            !aside.straight,
            "1.4 m to one side: brought to their middle"
        );
        let r = taken(2_500_000, 0)
            .err()
            .expect("2.5 m either side: refused");
        assert_eq!(r.name, "part.grip-out-of-reach");
        assert!(r.detail.contains("next: stand at"), "{}", r.detail);
    }

    /// #5067: on a set-in track that moves the part on the plan, its side carriers walk beside it and its front and its
    /// back stand while they reach their holds at both ends; a carrier who can neither stand within reach nor walk is
    /// named before anyone moves; a track straight down moves nobody.
    #[test]
    fn on_a_set_in_track_each_carrier_stands_within_reach_or_walks_beside_the_part() {
        let id = |n| Id::new(replica::ids::Scope([1; 16]), n).expect("an id");
        let c = |n, x: i64, z: i64, gx: i64, gz: i64| Carrier {
            hands: None,
            body: id(n),
            feet: Vec3::new(x, 0, z),
            reach: 2_060_000,
            grip: Vec3::new(gx, 0, gz),
        };
        // A beam along z in the crew's slot: its ends 0.35 m beyond their grips, a side either side of it 0.45 m off
        // its middle line, each holding its edge.
        let crew = [
            c(1, 0, 1_447_000, 0, 1_097_000),
            c(2, 0, -1_447_000, 0, -1_097_000),
            c(3, -450_000, -400_000, -25_500, -400_000),
            c(4, 450_000, 400_000, 25_500, 400_000),
        ];
        let (ends, from, turn) = ([id(1), id(2)], Vec3::new(0, HEIGHT, 0), Quat::IDENTITY);
        let open = |_: Id, _: Vec3, _: Vec3| true;
        let walled = |_: Id, _: Vec3, _: Vec3| false;
        let who = |w: &[Walk]| w.iter().map(|w| w.body).collect::<Vec<_>>();
        // Straight down: nobody walks.
        assert_eq!(
            ways(&crew, ends, from, Vec3::ZERO, turn, &open),
            Ok(Vec::new())
        );
        // #7233: set down 18 mm off where it is held, away from its front, who stood 693 mm from its hold: 711 mm where
        // the track ends. Too short a track to walk beside it, the front steps toward its hold, to 10 mm inside its
        // reach; with no ground to step on it is refused by name, as before.
        let short = [c(1, 0, 1_790_000, 0, 1_097_000), crew[1]];
        let down = Vec3::new(0, 0, -18_000);
        let w = ways(&short, ends, from, down, turn, &open).expect("admitted");
        assert_eq!(who(&w), [id(1)]);
        assert_eq!(w[0].to.z - (down.z + 1_097_000), GRIP_REACH - STEP_MARGIN);
        let r = ways(&short, ends, from, down, turn, &walled).expect_err("out of reach");
        assert_eq!(r.name, "part.grip-out-of-reach");
        assert!(r.detail.contains("would stand 711 mm"), "{}", r.detail);
        // 0.45 m east: the sides walk beside it, the ends stand, 0.57 m from their holds at its end.
        let east = Vec3::new(450_000, 0, 0);
        let w = ways(&crew, ends, from, east, turn, &open).expect("admitted");
        assert_eq!(who(&w), [id(3), id(4)]);
        assert_eq!(
            (w[0].to, w[1].to),
            (Vec3::new(0, 0, -400_000), Vec3::new(900_000, 0, 400_000))
        );
        assert_eq!(pace(w[0].from, w[0].to, 1_000_000), 500_000);
        assert_eq!(w[0].back(1_000_000).to, w[0].from);
        // No ground beside it: the west side would be 0.87 m from its hold where the track ends. Named, nothing moved.
        let r = ways(&crew, ends, from, east, turn, &walled).expect_err("out of reach");
        assert_eq!(r.name, "part.grip-out-of-reach");
        assert!(r.detail.contains(&show(id(3))), "{}", r.detail);
        // The east side alone stands when it cannot walk: the part comes toward it, within its reach.
        let three = [crew[0], crew[1], crew[3]];
        assert_eq!(
            ways(&three, ends, from, east, turn, &walled),
            Ok(Vec::new())
        );
        // 0.9 m east the ends cannot stand either (0.96 m): the whole crew walks beside it, or is refused by name.
        let far = Vec3::new(900_000, 0, 0);
        let w = ways(&crew, ends, from, far, turn, &open).expect("admitted");
        assert_eq!(who(&w), [id(1), id(2), id(3), id(4)]);
        let r = ways(&crew, ends, from, far, turn, &walled).expect_err("out of reach");
        assert!(r.detail.contains(&show(id(1))), "{}", r.detail);
        // #5067 item 4: refused, the nearest place the crew's node would be admitted from, the same `ways` with the
        // whole crew there: with nobody able to walk on the track, where every carrier stands within reach where the
        // set-in ends. Each carrier must walk from where it stands to that place (#7755), so only that walk is open.
        let arrive = |_: Id, a: Vec3, b: Vec3| {
            crew.iter().any(|c| c.feet == a) && !crew.iter().any(|c| c.feet == b)
        };
        let at = admitted_from(&crew, ends, (from, turn), (far, turn), &arrive).expect("a place");
        assert!(
            ways(
                &crew.map(|c| Carrier {
                    feet: Vec3::new(c.feet.x + at.x, 0, c.feet.z + at.z),
                    ..c
                }),
                ends,
                at,
                far,
                turn,
                &walled
            )
            .is_ok()
        );
        assert!(
            at.x > 0 && at.x < far.x && at.z == 0 && at.y == from.y,
            "toward where it goes: {at:?}"
        );
        // Nowhere within a metre of where it goes, a crew none of whose carriers reaches its hold at the start.
        let off = [c(1, 0, 3_000_000, 0, 1_097_000), crew[1]];
        assert_eq!(
            admitted_from(&off, ends, (from, turn), (far, turn), &walled),
            None
        );
        // #7181: where the track ends each end's place beside the part is within a body's room of what stands beside
        // the place it goes (ground it cannot walk from 1.30 m to 1.46 m off the part's middle, as by a post): each
        // walks instead to the nearest place beyond it on its line from its hold, 10 mm past the room, in reach.
        let room = |_: Id, _: Vec3, b: Vec3| !(1_300_000..1_460_000).contains(&b.z.abs());
        let w = ways(&crew, ends, from, far, turn, &room).expect("admitted");
        assert_eq!(who(&w), [id(1), id(2), id(3), id(4)]);
        assert_eq!(
            (w[0].to, w[1].to),
            (
                Vec3::new(900_000, 0, 1_467_000),
                Vec3::new(900_000, 0, -1_467_000)
            ),
            "beyond the room, on its line from the hold"
        );
        assert!(
            out_of_reach(
                &[Carrier {
                    feet: w[0].to,
                    ..crew[0]
                }],
                (far, turn)
            )
            .is_ok()
        );
        // Its place keeps the hold's last 40 mm in hand: 400 mm from its hold where the track ends, ground only from
        // 1.74 m out (a place 650 mm from the hold) it is walked; ground only from 1.75 m (660 mm: within 700 mm of
        // the hold at the track's end, but not while the hold still comes on as it stands) it is not. Its 0.3 m step
        // would allow either: here the reach binds.
        let hold = (far, turn);
        let beside = Vec3::new(900_000, 0, 1_497_000);
        let ground_from = |z: i64| move |p: Vec3| p.z >= z;
        assert_eq!(
            step_beyond(&crew[0], hold, beside, &ground_from(1_740_000)),
            Some(Vec3::new(900_000, 0, 1_747_000))
        );
        assert_eq!(
            step_beyond(&crew[0], hold, beside, &ground_from(1_750_000)),
            None
        );
        // A room deeper than its reach from its hold allows: refused by name, as before.
        let deep = |_: Id, _: Vec3, b: Vec3| !(1_300_000..1_800_000).contains(&b.z.abs());
        let r = ways(&crew, ends, from, far, turn, &deep).expect_err("no place in reach");
        assert_eq!(r.name, "part.grip-out-of-reach");
        assert!(r.detail.contains(&show(id(1))), "{}", r.detail);
        // Out of reach where the track would start: refused whoever could walk.
        let mut off = crew;
        off[1].feet.z -= 400_000;
        let r = ways(&off, ends, from, east, turn, &open).expect_err("out of reach");
        assert!(r.detail.contains(&show(id(2))), "{}", r.detail);
        // #7310: an unseat's ends gripped at their places, 0.35 m beyond the grips, with a post 0.39 m wide of each
        // place's line just inside it (a body's room round it reaching 1.89 m off the part's middle, as the shade's
        // bents' posts do round its cloth): their way across the part's line, out to where its sides stand (1.3 m), is
        // not ground, so each walks out on its own line from its hold to the first place past the posts' room.
        let hold = (Vec3::new(0, HEIGHT, 0), turn);
        let posts = |a: Vec3, b: Vec3| {
            let n = 100;
            (0..=n).all(|k| {
                let (x, z) = (a.x + (b.x - a.x) * k / n, a.z + (b.z - a.z) * k / n);
                [850_000, -850_000].iter().all(|px| {
                    [1_500_000, -1_500_000].iter().all(|pz| {
                        let (dx, dz) = (i128::from(x - px), i128::from(z - pz));
                        dx * dx + dz * dz >= 390_000i128.pow(2)
                    })
                })
            })
        };
        let across = [1_300_000, 0];
        let cloth = [
            c(1, 0, 1_740_000, 0, 1_390_000),
            c(2, 0, -1_740_000, 0, -1_390_000),
        ];
        let out = cloth
            .iter()
            .map(|e| unseat_place(e, hold, None, across, &posts))
            .collect::<Vec<_>>();
        assert_eq!(
            out,
            [
                Some(Vec3::new(0, 0, 1_890_000)),
                Some(Vec3::new(0, 0, -1_890_000))
            ],
            "past the posts' room, on its line from the hold"
        );
        // On open ground, or a side carrier: it stays.
        let open_ground = |_: Vec3, _: Vec3| true;
        assert_eq!(
            unseat_place(&cloth[0], hold, None, across, &open_ground),
            None
        );
        // A rack's beam seated through its two frames, between each frame's two uprights (0.9 m deep, its line
        // midway), 2.4 m long along x at 1.5 m up: each end's place, 0.35 m beyond its grip, is 0.2 m outside its frame's
        // uprights, clear of their room (0.35 m round each) where it stands, but its way across the beam's line (into
        // the bay's depth and out, 0.9 m each way) passes inside it; so it walks out along the beam's line past it.
        let beam = [
            Carrier {
                hands: None,
                body: id(5),
                feet: Vec3::new(1_450_000, 0, 0),
                reach: 2_060_000,
                grip: Vec3::new(1_100_000, 0, 0),
            },
            Carrier {
                hands: None,
                body: id(6),
                feet: Vec3::new(-1_450_000, 0, 0),
                reach: 2_060_000,
                grip: Vec3::new(-1_100_000, 0, 0),
            },
        ];
        let high = (Vec3::new(0, 1_500_000, 0), turn);
        let uprights = |a: Vec3, b: Vec3| {
            let n = 100;
            (0..=n).all(|k| {
                let (x, z) = (a.x + (b.x - a.x) * k / n, a.z + (b.z - a.z) * k / n);
                [1_250_000, -1_250_000].iter().all(|ux| {
                    [450_000, -450_000].iter().all(|uz| {
                        let (dx, dz) = (i128::from(x - ux), i128::from(z - uz));
                        dx * dx + dz * dz >= 350_000i128.pow(2)
                    })
                })
            })
        };
        let out = beam
            .iter()
            .map(|e| unseat_place(e, high, None, [0, 900_000], &uprights))
            .collect::<Vec<_>>();
        assert_eq!(
            out,
            [
                Some(Vec3::new(1_600_000, 0, 0)),
                Some(Vec3::new(-1_600_000, 0, 0))
            ],
            "past the uprights' room, along the beam's line"
        );
        for (e, p) in beam.iter().zip(&out) {
            let p = p.expect("a place");
            assert!(out_of_reach(&[Carrier { feet: p, ..*e }], high).is_ok());
        }
        // Its east end walked there 150 mm off the beam's line (a walk ends within some centimetres): it goes to its own
        // place on the beam's line first ([`end_place`]: its hold, 1.1 m east of the middle, out by the load's reach),
        // then past the uprights' room as before, so the crew holds the beam along its own line.
        let place = end_place(
            Vec3::new(1_100_000, 1_500_000, 0),
            Vec3::new(0, 1_500_000, 0),
            [1_200_000, 0],
            [350_000, 350_000],
            Vec3::ZERO,
        );
        assert_eq!(place, Some(Vec3::new(1_450_000, 0, 0)));
        let crooked = Carrier {
            feet: Vec3::new(1_440_000, 0, 150_000),
            ..beam[0]
        };
        assert_eq!(
            unseat_place(&crooked, high, place, [0, 900_000], &uprights),
            Some(Vec3::new(1_600_000, 0, 0)),
            "onto its line, then past the uprights"
        );
        // On open ground it only squares up; standing at its place there it stays.
        assert_eq!(
            unseat_place(&crooked, high, place, [0, 900_000], &open_ground),
            place
        );
        assert_eq!(
            unseat_place(&beam[0], high, place, [0, 900_000], &open_ground),
            None
        );
        // As a rack bay seats its beam (`rack_bay`): along z between two frames 2.9 m apart, its line 28 mm inside its
        // frame's posts' line (posts at x 28 mm and -1.172 m, z ±1.448 m, a body's room 0.35 m round each). Its end's place
        // (0.35 m beyond its grip, `rack_beam`'s at 1.197 m) is inside a post's room, so a walk to it ends beyond, here 60 mm off the
        // beam's line: it squares onto the line where it stands, and from there its way across is clear, so it goes no
        // farther. The step beyond is not needed on a rack; the squaring is.
        let posts = |a: Vec3, b: Vec3| {
            let n = 100;
            (0..=n).all(|k| {
                let (x, z) = (a.x + (b.x - a.x) * k / n, a.z + (b.z - a.z) * k / n);
                [
                    (28_000, 1_448_000),
                    (-1_172_000, 1_448_000),
                    (28_000, -1_448_000),
                    (-1_172_000, -1_448_000),
                ]
                .iter()
                .all(|(px, pz)| {
                    let (dx, dz) = (i128::from(x - px), i128::from(z - pz));
                    dx * dx + dz * dz >= 350_000i128.pow(2)
                })
            })
        };
        let rack_end = Carrier {
            hands: None,
            body: id(7),
            feet: Vec3::new(60_000, 0, 1_800_000),
            reach: 2_060_000,
            grip: Vec3::new(0, 0, 1_197_000),
        };
        let seated = (Vec3::new(0, 863_000, 0), turn);
        let place = end_place(
            Vec3::new(0, 0, 1_197_000),
            Vec3::ZERO,
            [0, 1_450_000],
            [350_000, 350_000],
            rack_end.feet,
        );
        assert_eq!(
            place,
            Some(Vec3::new(0, 0, 1_800_000)),
            "on its line where it stands"
        );
        assert_eq!(
            unseat_place(&rack_end, seated, place, [500_000, 0], &posts),
            place,
            "squared, and no farther"
        );
        // A squaring walk is a few centimetres: one more than a step in (0.3 m) is not taken.
        let far = Carrier {
            feet: Vec3::new(400_000, 0, 1_800_000),
            ..rack_end
        };
        assert_eq!(
            unseat_place(&far, seated, place, [500_000, 0], &open_ground),
            None
        );
        // An unseat the world takes from where its ends stand is never refused for where they would go: when the take is
        // not admitted from there, they stay with no walk; when it is, they walk.
        let walk = Walk {
            body: id(1),
            from: Vec3::new(0, 0, 1_740_000),
            to: Vec3::new(0, 0, 1_890_000),
            speed: SET_IN_PACE,
        };
        let old = [(id(1), walk.from), (id(2), Vec3::new(0, 0, -1_740_000))];
        assert_eq!(
            unseat_ends(old, vec![walk], false, &mut |_| false),
            ([old[0].1, old[1].1], Vec::new())
        );
        assert_eq!(
            unseat_ends(old, vec![walk], false, &mut |_| true),
            ([walk.to, old[1].1], vec![walk])
        );
        // An end already carried on a track (mid-walk): no walk, the take from where they stand, its check not asked.
        assert_eq!(
            unseat_ends(old, vec![walk], true, &mut |_| unreachable!("not asked")),
            ([old[0].1, old[1].1], Vec::new())
        );
        // An axis pointing west: the west end is on its plus side, out by the front's reach.
        assert_eq!(
            end_place(
                Vec3::new(-1_100_000, 0, 20_000),
                Vec3::ZERO,
                [-2_400_000, 0],
                [300_000, 350_000],
                Vec3::ZERO
            ),
            Some(Vec3::new(-1_450_000, 0, 0))
        );
    }

    /// A take of a part above its carriers' standing reach is refused by name (the served test world has none that
    /// high: its frames stand on a low stand and its beams lie on the ground).
    #[test]
    fn a_part_above_standing_reach_is_refused_by_name() {
        let reach = sim::slots::standing_reach(sim::slots::STANDARD_BUILD);
        assert!(within_reach(reach, reach).is_ok());
        let r = within_reach(reach + 1, reach).expect_err("refused");
        assert_eq!(r.name, "reach.too-high");
    }

    /// A world in memory for [`Assembly::put`] itself (#5612): an open ground and a standing frame a crew of two has
    /// taken, with no served world, so every place in it is exact. The frame is the library's, with its own two posts.
    struct PutWorld {
        load: Load,
        witnesses: sim::controller::Controller,
        tree: Tree,
        acts: Activities,
        asm: Assembly,
        mint: Minter,
        ground: Id,
        crew: Id,
        bodies: [Id; 2],
        /// A body not of the crew, when there is one, and how it is; whether the boxes let a step through.
        stranger: Id,
        /// What holds it when something does, and what holds that ([`Rests::Within`]).
        holders: [Id; 2],
        lies: bool,
        height_mm: i64,
        open: bool,
        /// How the crew's line is turned from the frame's, and so how the frame is held: the direction of its front on
        /// the plan (µm, 1 m long) and the node's turn.
        line: [i64; 2],
        turn: Quat,
        /// How high the front's and the back's ground is, µm (a slope's).
        rise: [i64; 2],
        /// When the put is asked.
        now: Micros,
        /// Whether its take held the frame straight up where it stood (#6152, [`Taken::held`]).
        straight: bool,
    }

    /// Half the frame's width: where each carrier holds its edge, µm from its middle.
    const EDGE: i64 = 609_500;

    /// What the body not of the crew is on, and how it moves.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Rests {
        /// The crew's own ground, still.
        Ground,
        /// The same, with a sample at 0 that gives it this speed along x, µm/s.
        Moving(i64),
        /// A holder's own floor, the holder on the crew's ground (a porch, a deck).
        Floor,
        /// A holder's own floor, that holder on the floor of another on the crew's ground.
        Within,
        /// A holder's slot (a seat), and one whose point the holder does not state, so nothing says where it is.
        Slot,
        SeatOfNoPoint,
    }

    #[test]
    fn restarted_beam_retained_pose_has_an_approach_without_obstacles() {
        use replica::effects::{Body, Change, ChangeRec, Rest};
        use sim::ground::{HUMAN_RADIUS, scene};
        let entry = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/construction/deck_beam.json"
        ))
        .unwrap();
        let load = Load::of(&entry).unwrap();
        let grips = grips::grips_of(&entry).unwrap();
        let mut w = PutWorld::new();
        let part = w.asm.held[&w.crew];
        let set = ChangeRec {
            change: Change::Set {
                node: part,
                field: scene::F_SOLIDS,
                to: scene::solids_for_entry(&entry).unwrap().unwrap(),
                by: None,
            },
            rest: Rest::new(),
        };
        w.asm
            .seating
            .write(
                &mut w.tree,
                w.now,
                vec![(part, Audience::Everyone, Body::Changes(vec![set]))],
            )
            .unwrap();
        let held = (
            Vec3::ZERO,
            Quat::new(757_678_209, 0, 760_818_793, 0).unwrap(),
        );
        let to = (
            Vec3::new(64_428_000, 500_000, -24_000_000),
            conj(held.1).unwrap(),
        );
        let clear = |at| {
            !scene::cut_at(
                &w.tree,
                w.ground,
                part,
                Frame {
                    node: w.ground,
                    slot: None,
                },
                to.0,
                Quat::IDENTITY,
                HUMAN_RADIUS,
                at,
            )
            .unwrap()
        };
        assert!(
            !clear(Vec3::new(to.0.x, 0, to.0.z)),
            "the final cut is live"
        );
        let body = |k: usize, x, z| Stood {
            body: w.bodies[k],
            feet: Vec3::new(x, 0, z),
            reach: 2_060_000,
        };
        for (front, back, from) in [
            (
                body(0, 69_693_413, -23_206_696),
                body(1, 69_700_000, -24_800_000),
                (
                    Vec3::new(69_696_706, 1_050_000, -24_003_348),
                    Quat::new(757_678_210, 0, -760_818_793, 0).unwrap(),
                ),
            ),
            (
                body(0, 69_203_413, -23_206_325),
                body(1, 69_267_117, -24_799_669),
                (
                    Vec3::new(69_235_265, 1_050_000, -24_002_997),
                    Quat::new(743_926_663, 0, -774_270_382, 0).unwrap(),
                ),
            ),
        ] {
            let crew = Crew {
                grips: &grips,
                load: &load,
                front,
                back,
                sides: &[],
            };
            let carriers = crew.carriers(held).unwrap();
            assert_eq!(carriers.len(), 2);
            out_of_reach(&carriers, from).expect("retained contacts remain reachable");
            let open = |_, _, _| true;
            admitted_from(&carriers, w.bodies, from, to, &open).expect("open approach");
            admitted_clear_from(&carriers, w.bodies, from, to, &open, &clear, &|_| true)
                .unwrap_or_else(|| {
                    panic!("no approach around the actual seated cut from {from:?}")
                });
        }
    }

    impl PutWorld {
        fn new() -> PutWorld {
            PutWorld::with(Vec3::new(20_000_000, 0, 20_000_000))
        }

        /// [`PutWorld::new`] with a body not of the crew standing at `stranger`.
        fn with(stranger_at: Vec3) -> PutWorld {
            PutWorld::made(stranger_at, [1_000_000, 0])
        }

        /// [`PutWorld::with`], the frame taken by a crew whose front stands 1 m from its middle by `line` (µm on the
        /// plan), its back opposite: so the frame is held turned by that much from the crew's line.
        fn made(stranger_at: Vec3, line: [i64; 2]) -> PutWorld {
            PutWorld::on(sim::ground::scene::GROUND, stranger_at, line)
        }

        /// [`PutWorld::made`] on ground of the kind `ground_kind`.
        fn on(ground_kind: &str, stranger_at: Vec3, line: [i64; 2]) -> PutWorld {
            PutWorld::resting(ground_kind, stranger_at, line, Rests::Ground)
        }

        /// [`PutWorld::on`], the body not of the crew at `stranger_at` of the ground as `rests` says.
        fn resting(ground_kind: &str, stranger_at: Vec3, line: [i64; 2], rests: Rests) -> PutWorld {
            PutWorld::taking(ground_kind, stranger_at, line, rests, None).expect("taken")
        }

        /// [`PutWorld::resting`], its take checking each carrier's reach of its grip when `side` is some (its carriers
        /// stood that far across their line from the frame, µm; #6152), or the take's refusal.
        fn taking(
            ground_kind: &str,
            stranger_at: Vec3,
            line: [i64; 2],
            rests: Rests,
            side: Option<i64>,
        ) -> R<PutWorld> {
            use replica::effects::{
                Body, Change, ChangeRec, Envelope, Part, Rest, fixture_bytes, schema_hash,
            };
            use replica::encode::{Value, decode, encode};
            use replica::rules::json::{self, Value as Json};
            use replica::world_model::{Kind, plain};
            let n = |s: &str| Name::new(s).expect("a name");
            let int = |v: i64| match u64::try_from(v) {
                Ok(v) => Value::Uint(v),
                Err(_) => Value::Nint((-1 - v) as u64),
            };
            let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../content/kinds/construction");
            let entry = |file: &str| {
                json::parse(&std::fs::read_to_string(root.join(file)).expect("the entry"))
                    .expect("json")
            };
            let frame = entry("rack_upright.json");
            let named = |e: &Json| e.get("kind").and_then(Json::str).expect("named").to_owned();
            let full = |plain: &str, k: u8| format!("{plain}@1220{:0>64}", format!("{k:x}"));
            let mut library = Vec::new();
            for f in std::fs::read_dir(&root).expect("the kinds") {
                let f = f.expect("an entry").path();
                if f.extension().is_some_and(|x| x == "json") {
                    let e = entry(&f.file_name().unwrap().to_string_lossy());
                    library.push((named(&e), e));
                }
            }
            library.sort_by(|a, b| a.0.cmp(&b.0));
            let carry = frame
                .get("children")
                .and_then(|c| c.get("crew")?.get("kind")?.str())
                .expect("the frame's crew");
            let (frame_k, crew_k) = (full(&named(&frame), 1), full(carry, 2));
            let (ground_k, body_k) = (full(ground_kind, 3), full("test:walker", 4));
            let holder_k = full("test:holder", 5);
            let mut mint = Minter::new(replica::ids::Scope([0x56; 16]));
            let mut id = || mint.mint().expect("an id");
            let (ground, part) = (id(), id());
            let (bodies, souls) = ([id(), id()], [id(), id()]);
            let (stranger, holder) = (id(), id());
            let outer = id();
            let names = [&ground_k, &frame_k, &crew_k, &body_k, &holder_k];
            let hash = replica::ids::Hash::of(replica::ids::Purpose::Fixture, b"souls/5612/1");
            let header = Header::read(
                &encode(&Value::Map(BTreeMap::from([
                    (1, Value::Bytes(hash.to_bytes())),
                    (2, Value::Bytes(schema_hash().to_bytes())),
                    (3, Value::Bytes(ground.scope().0.to_vec())),
                    (4, ground.to_value()),
                    (5, Value::Uint(0)),
                    (
                        6,
                        Value::Array(names.iter().map(|k| Value::Text(n(k))).collect()),
                    ),
                    (7, Value::Array(Vec::new())),
                ])))
                .expect("bytes"),
            )
            .expect("a header");
            let kind = |owner: &str, children: &[&str], slots| Kind {
                owner: owner.into(),
                children: children.iter().map(|c| plain(c).to_owned()).collect(),
                slots,
                hands: None,
                fields: Default::default(),
            };
            let none = BTreeMap::new;
            let takes = BTreeMap::from([(sim::activity::carry::SLOT, ["thing".to_owned()].into())]);
            let rules = Rules {
                kinds: BTreeMap::from([
                    (
                        ground_k.clone(),
                        kind("place", &["thing", "body", &crew_k], none()),
                    ),
                    (frame_k.clone(), kind("thing", &[&crew_k], none())),
                    (
                        holder_k.clone(),
                        kind(
                            "thing",
                            &["body", "thing"],
                            BTreeMap::from([(7, ["body".to_owned()].into())]),
                        ),
                    ),
                    (body_k.clone(), kind("family", &[], none())),
                    (crew_k.clone(), kind("activity", &[], takes)),
                ]),
                souls: souls.iter().copied().collect(),
                audiences: BTreeMap::new(),
            };
            // The frame's boxes, as its entry states them.
            let Some(Json::Arr(boxes)) = frame.get("geometry").and_then(|g| g.get("solids_mm"))
            else {
                panic!("the frame's boxes")
            };
            let rows = boxes
                .iter()
                .map(|b| {
                    let Json::Arr(b) = b else { panic!("a box") };
                    let whole = |v: &Json| match v {
                        Json::Int(i) => int(i64::try_from(*i).expect("mm")),
                        v => panic!("{v:?}"),
                    };
                    let row = b.iter().map(whole).chain([int(5), int(0)]);
                    Value::Array(row.collect())
                })
                .collect();
            let on = |at: Vec3| Pose {
                frame: Frame {
                    node: ground,
                    slot: None,
                },
                position: at,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: ground,
                    height: 0,
                },
            };
            let make = |node, kind: &str, at, fields| Change::Create {
                node,
                kind: n(kind),
                pose: on(at),
                audience: Audience::Everyone,
                fields,
            };
            let solids = BTreeMap::from([(sim::ground::scene::F_SOLIDS, Value::Array(rows))]);
            let mut changes = vec![make(part, &frame_k, Vec3::ZERO, solids)];
            for (k, b) in bodies.iter().enumerate() {
                let at = Vec3::new(20_000_000, 0, k as i64 * 2_000_000);
                changes.push(make(*b, &body_k, at, BTreeMap::new()));
            }
            // The holder's origin is off the body, so only its whole way up to the ground says where the body is.
            let off = Vec3::new(-300_000, 500_000, 0);
            let row = [7, off.x / 1000, off.y / 1000, off.z / 1000];
            let point = Value::Array(vec![Value::Array(row.map(int).to_vec())]);
            let fields = match rests {
                Rests::Slot => BTreeMap::from([(sim::ground::scene::F_SLOTS, point)]),
                _ => BTreeMap::new(),
            };
            let (slot, support) = match rests {
                Rests::Slot | Rests::SeatOfNoPoint => (Some(7), Support::Slot),
                _ => (
                    None,
                    Support::Surface {
                        surface: holder,
                        height: 0,
                    },
                ),
            };
            let pose = match rests {
                Rests::Ground | Rests::Moving(_) => on(stranger_at),
                _ => Pose {
                    frame: Frame { node: holder, slot },
                    position: if slot.is_some() { Vec3::ZERO } else { off },
                    orientation: Quat::IDENTITY,
                    support,
                },
            };
            if pose.frame.node == holder {
                let at = Vec3::new(
                    stranger_at.x - off.x,
                    stranger_at.y - off.y,
                    stranger_at.z - off.z,
                );
                match rests {
                    Rests::Within => {
                        changes.push(make(outer, &holder_k, at, BTreeMap::new()));
                        changes.push(Change::Create {
                            node: holder,
                            kind: n(&holder_k),
                            pose: Pose {
                                frame: Frame {
                                    node: outer,
                                    slot: None,
                                },
                                position: Vec3::ZERO,
                                orientation: Quat::IDENTITY,
                                support: Support::Surface {
                                    surface: outer,
                                    height: 0,
                                },
                            },
                            audience: Audience::Everyone,
                            fields,
                        });
                    }
                    _ => changes.push(make(holder, &holder_k, at, fields)),
                }
            }
            changes.push(Change::Create {
                node: stranger,
                kind: n(&body_k),
                pose,
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            });
            if let Rests::Moving(speed) = rests {
                changes.push(Change::Motion(HandOff {
                    node: stranger,
                    at: 0,
                    from: Owner::Mover,
                    to: Owner::Mover,
                    pose,
                    linear: Vec3::new(speed, 0, 0),
                    angular: Vec3::ZERO,
                }));
            }
            let first = Effect {
                envelope: Envelope {
                    sequence: 0,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node: ground,
                },
                body: Body::Changes(
                    changes
                        .into_iter()
                        .map(|change| ChangeRec {
                            change,
                            rest: Rest::new(),
                        })
                        .collect(),
                ),
                events: None,
                rest: Rest::new(),
            };
            let first = Part::read(
                &encode(&Value::Map(BTreeMap::from([
                    (1, Value::Bytes(header.hash().to_bytes())),
                    (2, Value::Array(vec![first.to_value()])),
                ])))
                .expect("bytes"),
            )
            .expect("a part");
            let mut tree = Tree::start(ground, n(&ground_k));
            tree.commit(&header, &first, &rules).expect("the ground");

            // Two bodies with hands, and the crew they make (B5), each role taking its body's hands.
            let families = include_str!("../../replica/fixtures/bodies/families.diag");
            let Value::Array(families) = decode(&fixture_bytes(families).expect("bytes"))
                .expect("decodes")
                .value
            else {
                panic!("a list")
            };
            let family = families
                .iter()
                .map(|f| replica::bodies::Family::from_value(f).expect("a family"))
                .find(|f| {
                    let hands = replica::bodies::Class::Manipulator;
                    f.resources.iter().any(|r| r.class == hands)
                })
                .expect("a family with hands");
            let far = 100_000;
            let corners = vec![
                [-far, 0, -far],
                [far, 0, -far],
                [far, 0, far],
                [-far, 0, far],
            ];
            let surface = sim::mover::Surface::new(
                ground,
                vec![sim::ground::Piece {
                    outline: vec![corners.clone()],
                    vertices: corners,
                    triangles: vec![[0, 2, 1], [0, 3, 2]],
                    ground: sim::gaits::Ground::Dry,
                }],
            );
            let mut c = sim::controller::Controller::new();
            for (k, b) in bodies.iter().enumerate() {
                let at = Vec3::new(20_000_000, 0, k as i64 * 2_000_000);
                let frame = Frame {
                    node: ground,
                    slot: None,
                };
                let placed = surface.place(*b, frame, at, Quat::IDENTITY);
                c.add(family.clone(), placed.expect("placed"))
                    .expect("added");
            }
            let roles = ["test:front", "test:back"];
            let hands = Value::Map(BTreeMap::from([(1, Value::Uint(1)), (2, Value::Uint(2))]));
            let role = |r: &str| {
                Value::Map(BTreeMap::from([
                    (1, Value::Text(n(r))),
                    (2, Value::Text(n(&format!("{r}-place")))),
                    (3, Value::Array(vec![hands.clone()])),
                ]))
            };
            let crew_kind =
                replica::activity::ActivityKind::from_value(&Value::Map(BTreeMap::from([
                    (1, Value::Text(n(&crew_k))),
                    (2, Value::Uint(1)),
                    (3, Value::Array(roles.iter().map(|r| role(r)).collect())),
                    (4, Value::Uint(600_000_000)),
                    (5, Value::Uint(400_000)),
                ])))
                .expect("the crew's kind");
            let library = Json::Obj(library);
            let next = tree.next();
            let mut acts = Activities::new(header.clone(), rules.clone(), next, vec![crew_kind]);
            acts.structure = Structure::from_entries(&library);
            let ask = |k: usize, mint: &mut Minter| sim::activity::Ask {
                soul: souls[k],
                intent: mint.mint().expect("an id"),
                at: 1_000,
            };
            let a = ask(0, &mut mint);
            let crew = acts
                .propose(&mut tree, &mut mint, a, &n(&crew_k), ground)
                .expect("proposed");
            for k in 0..2 {
                acts.next = tree.next();
                let a = ask(k, &mut mint);
                acts.join(
                    &mut tree,
                    &mut mint,
                    &mut c,
                    a,
                    bodies[k],
                    crew,
                    &n(roles[k]),
                    1,
                )
                .expect("joined");
            }
            acts.next = tree.next();
            let a = ask(0, &mut mint);
            acts.start(&mut tree, &mut c, a, crew).expect("started");
            let mut asm = Assembly::new(header, rules, Structure::from_entries(&library));
            let by = (mint.mint().expect("an id"), souls[0]);
            let across = side.unwrap_or(0);
            let (f, b) = (
                Vec3::new(line[0], 0, line[1] + across),
                Vec3::new(-line[0], 0, -line[1] + across),
            );
            let (load, grips) = (
                Load::of(&frame).expect("a load"),
                grips::grips_of(&frame).expect("grips"),
            );
            let stood = |body, feet| Stood {
                body,
                feet,
                reach: 2_060_000,
            };
            let reach = side.map(|_| Crew {
                grips: &grips,
                load: &load,
                front: stood(bodies[0], f),
                back: stood(bodies[1], b),
                sides: &[],
            });
            let taken = asm.take(
                &mut tree,
                &acts,
                &mut mint,
                2_000,
                by,
                crew,
                part,
                (f, b),
                ground,
                false,
                2_060_000,
                reach.as_ref(),
            );
            let taken = taken?;
            let (turn, straight) = (taken.to.1, taken.held);
            let mut witnesses = sim::controller::Controller::new();
            let standing = Frame {
                node: ground,
                slot: None,
            };
            for (body, x, z) in [
                (bodies[0], 5_980_000, 0),
                (bodies[1], 4_020_000, 0),
                (stranger, 5_000_000, 1_500_000),
            ] {
                let feet = surface
                    .place(body, standing, Vec3::new(x, 0, z), Quat::IDENTITY)
                    .unwrap();
                witnesses.add(family.clone(), feet).unwrap();
            }
            Ok(PutWorld {
                load,
                witnesses,
                tree,
                acts,
                asm,
                mint,
                ground,
                crew,
                bodies,
                stranger,
                holders: [holder, outer],
                lies: false,
                height_mm: 1_750,
                open: true,
                line,
                turn,
                rise: [0, 0],
                now: 3_000,
                straight,
            })
        }

        /// The point `out` µm from the put's middle on the crew's line, toward its front (its back when less than 0).
        fn on_line(&self, out: i64) -> Vec3 {
            let far = |v: i64| (i128::from(v) * i128::from(out) / 1_000_000) as i64;
            Vec3::new(5_000_000 + far(self.line[0]), 0, far(self.line[1]))
        }

        /// The front's and the back's places with the span `span`, as the put works them out: half of it either way
        /// along the node's own line where the set-in ends, turned as the frame is held.
        fn places(&self, span: i64) -> [Vec3; 2] {
            [1, -1].map(|s| {
                let o = self
                    .turn
                    .rotate(Vec3::new(s * (span / 2), 0, 0))
                    .expect("a place");
                Vec3::new(5_000_000 + o.x, 0, o.z)
            })
        }

        /// The crew, its span `span` and its front and back standing `feet` µm from the frame's middle on its line,
        /// puts the frame at a point 5 m east, its node straight above it, over ground every walk is open on.
        fn put(&mut self, span: i64, feet: [i64; 2]) -> R<Vec<Walk>> {
            self.put_at(span, feet, Vec3::new(5_000_000, 0, 0))
        }

        fn put_at(&mut self, span: i64, feet: [i64; 2], at: Vec3) -> R<Vec<Walk>> {
            let node = (
                Vec3::new(5_000_000, sim::activity::carry::STAND_LIFT, 0),
                self.turn,
            );
            let end = [1, -1];
            let back = conj(self.turn).expect("a turn");
            let carriers: Vec<Carrier> = (0..2)
                .map(|k| Carrier {
                    hands: None,
                    body: self.bodies[k],
                    feet: Vec3 {
                        y: self.rise[k],
                        ..self.on_line(end[k] * feet[k])
                    },
                    reach: 2_060_000,
                    grip: back
                        .rotate(Vec3::new(end[k] * EDGE, 900_000, 0))
                        .expect("a hold"),
                })
                .collect();
            let places: Vec<(Id, Vec3)> = (0..2)
                .map(|k| (self.bodies[k], Vec3::new(end[k] * (span / 2), 0, 0)))
                .collect();
            let by = (
                self.mint.mint().expect("an id"),
                self.mint.mint().expect("an id"),
            );
            self.asm
                .put(
                    &mut self.tree,
                    &self.acts,
                    &self.mint,
                    self.now,
                    by,
                    self.crew,
                    (self.ground, None, Some(at)),
                    None,
                    2_060_000,
                    node,
                    self.ground,
                    feet[0] + feet[1],
                    &carriers,
                    &places,
                    &|_, _, _| true,
                    None,
                    &Around {
                        level: &|_| true,
                        body: &|b| {
                            let build = replica::kinds::sizes::Build {
                                height_mm: self.height_mm,
                                ..replica::kinds::sizes::Build::STANDARD
                            };
                            (b == self.stranger).then_some((self.lies, build))
                        },
                        clear: &|_, _, _, _| self.open,
                    },
                )
                .map(|(_, walks)| walks)
        }

        /// How far from the frame's middle each carrier ends by `walks`, µm, along its line (front, back).
        fn ends(&self, feet: [i64; 2], walks: &[Walk]) -> [i64; 2] {
            [0, 1].map(|k| {
                walks
                    .iter()
                    .find(|w| w.body == self.bodies[k])
                    .map_or(feet[k], |w| (w.to.x - 5_000_000).abs())
            })
        }
    }

    /// #5612: the search alone: the first clear point out from the first base in the cut, 10 mm at a time, at most
    /// [`STEP_OUT`] beyond it; a base clear of the cut, or on the middle, is passed over; each check refuses a point,
    /// never the search; none beyond the cap. No hold to reach, no reach asked.
    #[test]
    fn clear_out_takes_the_first_point_that_passes_every_check_within_its_cap() {
        let middle = Vec3::new(1_000_000, 0, 2_000_000);
        let at = |d: i64| Vec3::new(middle.x + d, 0, middle.z);
        let from = |p: Vec3| dist(Vec3::new(p.x, 0, p.z), middle);
        let yes = |_: Vec3| Ok(true);
        let cut = |edge: i64| move |p: Vec3| Ok(from(p) < edge);
        let go = |bases: &[Vec3], edge: i64| {
            clear_out(middle, bases, &cut(edge), Some(&|_| true), &yes).expect("read")
        };
        assert_eq!(go(&[at(935_000)], 952_001), Some(at(955_000)));
        assert_eq!(go(&[at(-935_000)], 952_001), Some(at(-955_000)));
        // Exactly the cap, and a micrometre past it.
        assert_eq!(go(&[at(852_001)], 952_001), Some(at(952_001)));
        assert_eq!(go(&[at(852_000)], 952_001), None);
        // A base that is clear, or on the middle, gives no step: the next one does.
        assert_eq!(go(&[at(960_000)], 952_001), None);
        assert_eq!(
            go(&[at(960_000), middle, at(940_000)], 952_001),
            Some(at(960_000))
        );
        // Any line out, never farther beyond its base than the cap.
        let base = Vec3::new(middle.x - 560_001, 0, middle.z + 730_003);
        let p = go(&[base], 990_000).expect("a point");
        assert!((990_000..=1_020_100).contains(&from(p)), "{p:?}");
        assert!(dist(base, p) <= STEP_OUT, "{p:?}");
        // Out of reach, or not to be walked to: the next point out is tried, and no check is asked of a base.
        let asked = std::cell::RefCell::new(Vec::new());
        let walked = |p: Vec3| {
            asked.borrow_mut().push(from(p));
            Ok(from(p) >= 975_000)
        };
        let reaches = |p: Vec3| from(p) <= 980_000;
        let p = clear_out(
            middle,
            &[at(935_000)],
            &cut(952_001),
            Some(&reaches),
            &walked,
        );
        assert_eq!(p, Ok(Some(at(975_000))));
        assert_eq!(*asked.borrow(), [955_000, 965_000, 975_000]);
        let near = |p: Vec3| from(p) <= 950_000;
        let none = clear_out(middle, &[at(935_000)], &cut(952_001), Some(&near), &yes);
        assert_eq!(none, Ok(None), "out of reach before it is clear");
        let free = clear_out(middle, &[at(935_000)], &cut(952_001), None, &yes);
        assert_eq!(free, Ok(Some(at(955_000))), "no hold to reach");
        // What cannot be read is refused, never taken as clear.
        let unread = |_: Vec3| Err(refusal("seating.unread", "no such ground"));
        let r = clear_out(middle, &[at(935_000)], &unread, None, &yes);
        assert_eq!(r.expect_err("unread").name, "seating.unread");
    }

    /// #7187, on the shade's bent (an assembly that is not a rack), at the engine's own reading in the stuck take-down:
    /// a 1.8 m bent put back upright where it stood, its back carrier's place 0.66 m along it from its middle and 0.34 m
    /// beside it, inside the ground's cut round the bent's west post (`cut_round`, a body's radius and the room). Out
    /// along the line from the middle the cut runs on past the cap; the line turned 15° away from the bent clears it,
    /// 80 mm out. A cut its own line leaves within the cap is left on that line: nothing turned is tried.
    #[test]
    fn clear_out_turns_its_line_when_a_carrier_beside_a_long_parts_end_is_still_inside_at_the_cap()
    {
        let middle = Vec3::new(10_000_000, 0, 13_500_000);
        let post = [
            [9_100_000, 13_450_000],
            [9_200_000, 13_450_000],
            [9_200_000, 13_550_000],
            [9_100_000, 13_550_000],
        ];
        let cut = |p: Vec3| {
            Ok(sim::ground::cut_round(
                &post,
                [p.x, p.z],
                sim::ground::HUMAN_RADIUS,
            ))
        };
        let base = Vec3::new(9_338_956, 0, 13_161_261);
        let (dx, dz) = (base.x - middle.x, base.z - middle.z);
        let len = (dx.pow(2) + dz.pow(2)).isqrt();
        let radial = |d: i64| Vec3::new(base.x + dx * d / len, 0, base.z + dz * d / len);
        assert_eq!(cut(base), Ok(true), "its place inside the cut");
        assert_eq!(
            cut(radial(STEP_OUT)),
            Ok(true),
            "still inside at the cap on its own line"
        );
        let yes = |_: Vec3| Ok(true);
        let p = clear_out(middle, &[base], &cut, Some(&|_| true), &yes)
            .expect("read")
            .expect("a point out");
        let (c, sn) = (
            i64::try_from(TURNS[0].0).unwrap(),
            i64::try_from(TURNS[0].1).unwrap(),
        );
        let (tx, tz) = (
            (dx * c - dz * sn) / 1_000_000,
            (dx * sn + dz * c) / 1_000_000,
        );
        let tl = (tx.pow(2) + tz.pow(2)).isqrt();
        let turned = |d: i64| Vec3::new(base.x + tx * d / tl, 0, base.z + tz * d / tl);
        assert!(
            dist(p, turned(80_000)) <= 2,
            "80 mm out on its line turned 15°: {p:?}"
        );
        assert_eq!(cut(p), Ok(false), "{p:?}");
        assert!(dist(base, p) <= STEP_OUT, "{p:?}");
        assert!(p.z < base.z, "away from the bent: {p:?}");
        let short = |p: Vec3| Ok(dist(p, middle) < 760_000);
        let q = clear_out(middle, &[base], &short, Some(&|_| true), &yes)
            .expect("read")
            .expect("a point");
        assert!(
            dist(q, radial(dist(base, q))) <= 2,
            "on its own line: {q:?}"
        );
    }

    /// #7230: the step rule judges a carrier by its own size class, as the walkers' map does. Beside a trestle's leg (a
    /// post of a holder that is not a rack), a large carrier (0.5 m) is still inside the leg's cut where a standard body
    /// is stepped clear, so it is stepped further out, clear of its own class's cut; and a walk past a rail a standard
    /// body passes is not clear for it.
    #[test]
    fn a_large_carrier_is_stepped_clear_of_its_own_classes_cut() {
        use replica::kinds::sizes::{Build, Size};
        let body = Id::new(replica::ids::Scope([0x72; 16]), 1).expect("an id");
        let of = |size: Size| Build {
            size,
            ..Build::STANDARD
        };
        let (large, standard) = (of(Size::Large), of(Size::Standard));
        let as_large = Around {
            level: &|_| true,
            body: &|_| Some((false, large)),
            clear: &|_, _, _, _| true,
        };
        let as_standard = Around {
            level: &|_| true,
            body: &|_| Some((false, standard)),
            clear: &|_, _, _, _| true,
        };
        let unknown = Around {
            level: &|_| true,
            body: &|_| None,
            clear: &|_, _, _, _| true,
        };
        assert_eq!(radius_of(&as_large, body), 500);
        assert_eq!(radius_of(&as_standard, body), sim::ground::HUMAN_RADIUS);
        assert_eq!(
            radius_of(&unknown, body),
            sim::ground::HUMAN_RADIUS,
            "no build: standard"
        );
        // The leg, 0.1 m square, west of the carrier; the crew's middle further west, so its line out runs east.
        let leg = [
            [9_100_000, 13_450_000],
            [9_200_000, 13_450_000],
            [9_200_000, 13_550_000],
            [9_100_000, 13_550_000],
        ];
        let middle = Vec3::new(8_000_000, 0, 13_500_000);
        let cut = |around: &Around| {
            let r = radius_of(around, body);
            move |p: Vec3| Ok(sim::ground::cut_round(&leg, [p.x, p.z], r))
        };
        let (large_cut, standard_cut) = (cut(&as_large), cut(&as_standard));
        let yes = |_: Vec3| Ok(true);
        let out = |base: Vec3, inside: &dyn Fn(Vec3) -> R<bool>| {
            clear_out(middle, &[base], inside, Some(&|_| true), &yes).expect("read")
        };
        // 0.3 m from the leg's face: a standard body steps just clear; a large one is still inside its own class's cut
        // there and at every point within the cap, so it has no step and the put would be refused by the rule.
        let near = Vec3::new(9_500_000, 0, 13_500_000);
        assert_eq!(
            standard_cut(near),
            Ok(true),
            "its place inside a standard body's cut"
        );
        let s = out(near, &standard_cut).expect("a standard body's point out");
        assert_eq!(
            large_cut(s),
            Ok(true),
            "a standard body's step leaves a large one inside: {s:?}"
        );
        assert_eq!(
            out(near, &large_cut),
            None,
            "no step clear of a large body's cut within the cap"
        );
        // 0.5 m from the face: clear for a standard body, which is not stepped; a large one is stepped out of its cut.
        let far = Vec3::new(9_700_000, 0, 13_500_000);
        assert_eq!(standard_cut(far), Ok(false), "no step for a standard body");
        assert_eq!(out(far, &standard_cut), None);
        let l = out(far, &large_cut).expect("a large body's point out");
        assert_eq!(
            large_cut(l),
            Ok(false),
            "clear of its own class's cut: {l:?}"
        );
        assert!(
            l.x > far.x && dist(far, l) <= STEP_OUT,
            "out along its line, within the cap: {l:?}"
        );
        // The trestle's rail, 2 mm thick and 0.7 m up, 0.4 m beside the walk: clear for a standard body, not a large one.
        let rail = Fixed::with_heights(
            vec![[
                [400_000, -900_000],
                [402_000, -900_000],
                [402_000, 900_000],
                [400_000, 900_000],
            ]],
            vec![[700_000, 760_000]],
        );
        let (a, b) = (Vec3::ZERO, Vec3::new(0, 0, 100_000));
        assert!(walk_clear(&rail, a, b, radius_of(&as_standard, body)));
        assert!(!walk_clear(&rail, a, b, radius_of(&as_large, body)));
    }

    /// #5612: a crew whose places are both inside the ground its frame is cut round, at the engine's own readings of
    /// the stuck starts. The put is admitted, each carrier inside the cut walked to the first point clear of it on its
    /// line, 10 mm at a time out from its place.
    #[test]
    fn a_put_steps_its_carriers_out_of_the_cut_when_their_places_are_in_it() {
        let cases = [
            // span, where the front and the back stand, where each ends
            (1_870_000, [914_000, 946_300], [955_000, 955_000]),
            (1_870_000, [906_000, 960_000], [955_000, 960_000]),
            (1_843_540, [900_600, 933_300], [961_770, 961_770]),
        ];
        let mut looped = Vec::new();
        for (span, feet, want) in cases {
            let mut w = PutWorld::new();
            let before = w.tree.to_state();
            match w.put(span, feet) {
                Ok(walks) => assert_eq!(w.ends(feet, &walks), want, "span {span}: {walks:?}"),
                Err(r) => {
                    // Asked again and again, nothing having moved: the same answer, nothing written.
                    for _ in 0..2 {
                        assert_eq!(w.put(span, feet).expect_err("again"), r);
                    }
                    assert_eq!(w.tree.to_state(), before, "a refused put writes nothing");
                    assert!(!w.asm.busy(w.crew), "and nobody is set moving");
                    looped.push(format!("span {span}, feet {feet:?}: 3 times {r:?}"));
                }
            }
        }
        assert!(looped.is_empty(), "refused: {looped:#?}");
    }

    /// The stuck put's span and feet, and how far out its front is stepped (the second of the diagnosis's starts: its
    /// back is clear of the cut already, so only the front walks).
    const STUCK: (i64, [i64; 2], i64) = (1_870_000, [906_000, 960_000], 955_000);

    /// Where a body stands `out` µm beyond the front's new point on its line, and `side` µm off it.
    fn beyond(out: i64, side: i64) -> Vec3 {
        Vec3::new(5_000_000 + STUCK.2 + out, 0, side)
    }

    /// #7579: the point a carrier walks to for a take again is the first on its own line, out or in, that is clear of
    /// its class's cut, in reach of its hold and walkable from where it stands, and 50 mm further out when that is too;
    /// none when no point within 1 m is. Each refusal's next names it, else the class that would fit, else another
    /// place: never the same put first.
    #[test]
    fn a_retake_point_is_the_first_clear_point_on_the_carriers_line() {
        let mid = Vec3::new(0, 0, 0);
        let base = Vec3::new(1_000_000, 0, 0);
        let inside_to = |r: i64| move |p: Vec3| -> R<bool> { Ok(p.x.abs() < r) };
        let yes = |_: Vec3| true;
        let got = retake_point(mid, base, &inside_to(1_150_000), &yes, &yes).unwrap();
        assert_eq!(
            got,
            Some(Vec3::new(1_200_000, 0, 0)),
            "clear, and 50 mm more"
        );
        let near = |p: Vec3| p.x <= 1_160_000;
        let got = retake_point(mid, base, &inside_to(1_150_000), &near, &yes).unwrap();
        assert_eq!(
            got,
            Some(Vec3::new(1_150_000, 0, 0)),
            "the 50 mm more out of reach"
        );
        let wall = |p: Vec3| p.x <= 1_100_000;
        assert_eq!(
            retake_point(mid, base, &inside_to(1_150_000), &yes, &wall).unwrap(),
            None,
            "no walkable point clear of the cut"
        );
        let id = |n| Id::new(replica::ids::Scope([1; 16]), n).expect("an id");
        let (crew, part, a, b) = (id(9), id(1), id(2), id(3));
        let (c, p, sa, sb) = (show(crew), show(part), show(a), show(b));
        let again = format!("{c} 5.000,0.000");
        let to = Vec3::new(6_005_000, 0, -1_500_000);
        assert_eq!(
            retake_words(crew, part, &again, &[(a, Ok(to))]),
            format!(
                "next: carry set-down {c}, then {sa} walk to 6.005,-1.500, then part take {c} {p}, then the same put"
            )
        );
        let small = Err(Some(replica::kinds::sizes::Size::Small));
        assert_eq!(
            retake_words(crew, part, &again, &[(a, Ok(to)), (b, small)]),
            format!(
                "next: carry set-down {c}; {sb} cannot stand clear of it there: a small body would, in its place"
            )
        );
        assert_eq!(
            retake_words(crew, part, &again, &[(b, Err(None))]),
            format!(
                "next: carry {c} to another place, then part put there: no body of any class can stand clear of it \
                 at {again}"
            )
        );
    }

    /// What [`STUCK`]'s put says with nothing let through: its refusal, and a next that is not the same put (#7579): set
    /// down, the front walks to where it would stand clear of the cut, and the crew takes the part again.
    fn refused_as_before(w: &mut PutWorld, why: &str) {
        let (span, feet, _) = STUCK;
        let before = w.tree.to_state();
        let r = w.put(span, feet).expect_err(why);
        assert_eq!(r.name, "site.occupied", "{why}");
        let (body, part, crew) = (show(w.bodies[0]), show(w.asm.held[&w.crew]), show(w.crew));
        let said = format!(
            "{body} holds {part} and would stand where it goes (at 5.906,0.000 m; its place 5.935,0.000 m); next: \
             carry set-down {crew}, then {body} walk to 6.005,0.000, then part take {crew} {part}, then the same put"
        );
        assert_eq!(r.detail, said, "{why}");
        assert_eq!(w.tree.to_state(), before, "{why}: nothing written");
        assert!(!w.asm.busy(w.crew), "{why}: nobody set moving");
    }

    /// #7187: [`STUCK`]'s front, the first clear point on its own line a micrometre too near the body at `body`, steps
    /// on that line turned instead ([`clear_out`]): off its own line, within the cap of its place, and at least `room`
    /// from the body on the plan. The back, clear already, stays.
    fn turned_clear_of(w: &mut PutWorld, body: Vec3, room: i64, why: &str) {
        let (span, feet, _) = STUCK;
        let walks = w.put(span, feet).unwrap_or_else(|r| panic!("{why}: {r:?}"));
        assert_eq!(w.ends(feet, &walks)[1], feet[1], "{why}: the back stays");
        let front = walks
            .iter()
            .find(|k| k.body == w.bodies[0])
            .unwrap_or_else(|| panic!("{why}: the front steps: {walks:?}"));
        let place = Vec3::new(5_935_000, 0, 0);
        assert_ne!(front.to.z, 0, "{why}: off its own line: {front:?}");
        assert!(
            on_plan(place, front.to) <= i128::from(STEP_OUT),
            "{why}: within the cap: {front:?}"
        );
        assert!(
            on_plan(body, front.to) >= i128::from(room),
            "{why}: kept its room: {front:?}"
        );
    }

    /// #5612: a step goes exactly as far as its cap, and no further: just inside it and exactly at it the put goes in;
    /// a micrometre past it, and from 851.770 mm out, it is refused as before, its next and all, and nobody moves. From
    /// there the furthest point is 0.231 mm short of the cut's edge. It is the place of a 1.703541 m span, which a test
    /// got by sending the carriers 840 mm out, not of a client's take: the shortest recorded on #5612 is 1.844619 m.
    #[test]
    fn a_put_steps_a_carrier_to_its_cap_and_no_further() {
        for (place, want) in [(853_000, 953_000), (852_002, 952_002), (852_001, 952_001)] {
            let mut w = PutWorld::new();
            let feet = [place, place];
            let walks = w.put(2 * place, feet).expect("within the cap");
            assert_eq!(w.ends(feet, &walks), [want, want], "{place}: {walks:?}");
            assert!(walks.iter().all(|k| on_plan(k.from, k.to) == 100_000));
        }
        // #7579: past the cap, each walks to where it stands clear of the cut and 50 mm more, and the crew takes again.
        for (place, at, front, back) in [
            (852_000, "5.852", "6.012", "3.988"),
            (851_770, "5.851", "6.011", "3.988"),
        ] {
            let mut w = PutWorld::new();
            let before = w.tree.to_state();
            let r = w.put(2 * place, [place, place]).expect_err("past the cap");
            let (body, part, crew) = (show(w.bodies[0]), show(w.asm.held[&w.crew]), show(w.crew));
            let other = show(w.bodies[1]);
            let said = format!(
                "{body} holds {part} and would stand where it goes (at {at},0.000 m; its place {at},0.000 m); next: \
                 carry set-down {crew}, then {body} walk to {front},0.000, {other} walk to {back},0.000, then part \
                 take {crew} {part}, then the same put"
            );
            assert_eq!(
                (r.name, r.detail.as_str()),
                ("site.occupied", said.as_str())
            );
            assert_eq!(w.tree.to_state(), before, "{place}: nothing written");
            assert!(!w.asm.busy(w.crew), "{place}: nobody set moving");
        }
    }

    /// #5612: a part held turned from its crew's line (by 1 and by 35 degrees), so its carriers' places are not on the
    /// part's own line. A step is measured from the place itself: at the cap's edge, as the engine's own cut has it on
    /// that line, a place 3 µm nearer goes in, stepped at most [`STEP_OUT`] from it; one 3 µm further off is refused,
    /// and nobody moves (3 µm: a turned place is rounded to the micrometre on each axis). #7187: at 35 degrees the
    /// further place's line turned clears the cut within the cap, so that put goes in too, each step still at most
    /// [`STEP_OUT`] from its place; at 1 degree no turned line does either, and it is refused as before.
    #[test]
    fn a_step_from_a_turned_parts_place_is_never_past_its_cap() {
        for (line, turned) in [([999_848, 17_452], "1"), ([819_152, 573_576], "35")] {
            let w = PutWorld::made(Vec3::new(20_000_000, 0, 20_000_000), line);
            let cut = |out: i64| {
                let to = Frame {
                    node: w.ground,
                    slot: None,
                };
                let at = Vec3::new(5_000_000, 0, 0);
                let (r, p) = (sim::ground::HUMAN_RADIUS, w.on_line(out));
                let turn = Quat::IDENTITY;
                sim::ground::scene::cut_at(
                    &w.tree,
                    w.ground,
                    w.asm.held[&w.crew],
                    to,
                    at,
                    turn,
                    r,
                    p,
                )
                .expect("the cut")
            };
            let (mut lo, mut hi) = (450_000, 1_200_000);
            assert!(cut(lo) && !cut(hi), "{turned} degrees");
            while hi - lo > 1 {
                let m = (lo + hi) / 2;
                if cut(m) { lo = m } else { hi = m }
            }
            println!("turned {turned} degrees: clear from {hi} µm out on the line");
            for (off, goes) in [(3, true), (-3, false)] {
                let place = hi - STEP_OUT + off;
                let mut w = PutWorld::made(Vec3::new(20_000_000, 0, 20_000_000), line);
                let before = w.tree.to_state();
                let places = w.places(2 * place);
                let got = w.put(2 * place, [place, place]);
                let goes = goes || turned == "35";
                if !goes {
                    let r = got.expect_err("past the cap");
                    assert_eq!(r.name, "site.occupied", "{turned} degrees: {r:?}");
                    assert_eq!(w.tree.to_state(), before, "nothing written");
                    continue;
                }
                let walks = got.unwrap_or_else(|r| panic!("{turned} degrees: {r:?}"));
                assert_eq!(walks.len(), 2, "{turned} degrees: both step");
                for (k, place) in places.iter().enumerate() {
                    let w = walks
                        .iter()
                        .find(|o| o.body == w.bodies[k])
                        .expect("its step");
                    let far = on_plan(*place, w.to);
                    println!("turned {turned} degrees, carrier {k}: {far} µm from its place");
                    assert!(far <= i128::from(STEP_OUT), "{far} µm");
                    if off > 0 {
                        assert!(far > i128::from(STEP_OUT) - 10, "to the cap: {far} µm");
                    }
                }
            }
        }
    }

    /// #5612: a step is judged against the other bodies: one standing is kept two radii from, one lying its whole
    /// height more whichever way it lies, by its own height; a Soul standing 2 m away is in nobody's way. A carrier that
    /// starts nearer than that may step away, never nearer.
    #[test]
    fn a_step_keeps_its_room_from_every_other_body() {
        let (span, feet, out) = STUCK;
        let put = |at: Vec3, lies: bool, height_mm: i64| {
            let mut w = PutWorld::with(at);
            (w.lies, w.height_mm) = (lies, height_mm);
            w
        };
        let goes = |mut w: PutWorld, why: &str| {
            let walks = w.put(span, feet).unwrap_or_else(|r| panic!("{why}: {r:?}"));
            assert_eq!(w.ends(feet, &walks), [out, feet[1]], "{why}");
        };
        // Standing: two radii, 560 mm, beyond the point.
        goes(
            put(beyond(560_000, 0), false, 1_750),
            "standing, just clear",
        );
        // #7187: a micrometre nearer, its own line's point is not taken; its line turned keeps the room.
        turned_clear_of(
            &mut put(beyond(559_999, 0), false, 1_750),
            beyond(559_999, 0),
            560_000,
            "standing in the way",
        );
        goes(put(beyond(2_000_000, 0), false, 1_750), "standing 2 m away");
        goes(
            put(beyond(0, 2_000_000), false, 1_750),
            "standing 2 m aside",
        );
        // Lying: its height and its radius from its node, and the carrier's radius: 2,310 mm for a body of 1.75 m.
        goes(put(beyond(2_310_000, 0), true, 1_750), "lying, just clear");
        turned_clear_of(
            &mut put(beyond(2_309_999, 0), true, 1_750),
            beyond(2_309_999, 0),
            2_310_000,
            "its head or feet may reach",
        );
        refused_as_before(
            &mut put(beyond(2_310_000, 0), true, 2_100),
            "a taller body's own height",
        );
        // Already nearer than its room, behind the front (it steps away) and beyond it (it would step nearer).
        goes(
            put(Vec3::new(5_900_000, 0, 400_000), false, 1_750),
            "a body 0.4 m beside the front, left behind",
        );
        refused_as_before(
            &mut put(beyond(300_000, 0), false, 1_750),
            "nearer than it starts",
        );
        // A body the controller does not have: never a guess.
        let mut w = put(beyond(5_000_000, 0), false, 1_750);
        w.stranger = w.bodies[0];
        refused_as_before(&mut w, "a body not known");
        // A box in the way, as the ground's geometry has it.
        let mut w = PutWorld::new();
        w.open = false;
        refused_as_before(&mut w, "a box in the way");
    }

    /// #5612: every other body counts, whatever its height. With the back's ground 2 m above the front's (a slope), a
    /// body beside the back where it would step stops the put, on the back's level or on the front's, 2 m below it,
    /// and so does one of any height far above or below either carrier. Height leaves nobody out on purpose: the two
    /// carriers stand at different heights and each one's changes as it walks, so a body judged out by one carrier's
    /// (as it once was, by the first's) could be where the other steps. What that costs is a refusal where a body is
    /// straight above or below (on a deck over a carrier); the put is then refused as before. A body off to the side
    /// stops nobody, at any height.
    #[test]
    fn a_step_keeps_its_room_from_a_body_at_its_own_height() {
        let (span, feet) = (1_870_000, [906_000, 906_000]);
        // 0.3 m beyond the back's first clear point, on its line; and 2 m to the side of it.
        let beside = |y: i64| Vec3::new(5_000_000 - 955_000 - 300_000, y, 0);
        let aside = |y: i64| Vec3::new(5_000_000 - 955_000, y, 2_000_000);
        let put = |rise: [i64; 2], at: Vec3, height_mm: i64| {
            let mut w = PutWorld::with(at);
            (w.rise, w.height_mm) = (rise, height_mm);
            let before = w.tree.to_state();
            let got = w.put(span, feet);
            if got.is_err() {
                assert_eq!(w.tree.to_state(), before, "nothing written");
                assert!(!w.asm.busy(w.crew), "nobody set moving");
            }
            got
        };
        let refused = |rise: [i64; 2], y: i64, height_mm: i64| {
            let why = format!("rise {rise:?}, a body {height_mm} mm tall with its feet at {y}");
            match put(rise, beside(y), height_mm) {
                Err(r) => assert_eq!(r.name, "site.occupied", "{why}"),
                Ok(walks) => panic!("{why}: the put goes in, stepping onto it: {walks:?}"),
            }
        };
        let high = 2_000_000;
        put([0, high], Vec3::new(20_000_000, 0, 20_000_000), 1_750).expect("nobody near");
        refused([0, 0], 0, 1_750);
        refused([0, high], high, 1_750);
        refused([0, high], 0, 1_750);
        for height_mm in [1_750, 5_000, 20_000] {
            for rise in [[0, 0], [0, high], [high, 0]] {
                for y in [
                    -30_000_000,
                    -5_000_001,
                    -1_750_000,
                    0,
                    1_800_000,
                    30_000_000,
                ] {
                    refused(rise, y, height_mm);
                    put(rise, aside(y), height_mm).expect("a body 2 m to the side, at any height");
                }
            }
        }
    }

    /// Both carriers cut off, 906 mm out, their places 935 mm out: either steps to 955 mm when nothing is in its way.
    const BOTH: (i64, [i64; 2]) = (1_870_000, [906_000, 906_000]);

    /// Where a body stands in the way of the front's step (0) or the back's (1), and of nobody else's.
    fn in_the_way_of(k: usize) -> Vec3 {
        Vec3::new(5_000_000 + [1, -1][k] * (955_000 + 300_000), 0, 0)
    }

    /// The put of [`BOTH`] in `w` is refused in exactly these words, naming carrier `k`, and nothing else happens. Its
    /// next (#7579): set down, each carrier of `stuck` walks to where it would stand clear, and the crew takes again.
    fn refused_naming(mut w: PutWorld, k: usize, stuck: &[usize]) {
        let (at, place) = [("5.906", "5.935"), ("4.094", "4.065")][k];
        let (body, part, crew) = (show(w.bodies[k]), show(w.asm.held[&w.crew]), show(w.crew));
        let walks: Vec<String> = stuck
            .iter()
            .map(|&j| {
                format!(
                    "{} walk to {},0.000",
                    show(w.bodies[j]),
                    ["6.005", "3.995"][j]
                )
            })
            .collect();
        let said = format!(
            "{body} holds {part} and would stand where it goes (at {at},0.000 m; its place {place},0.000 m); next: \
             carry set-down {crew}, then {}, then part take {crew} {part}, then the same put",
            walks.join(", ")
        );
        let before = w.tree.to_state();
        let r = w.put(BOTH.0, BOTH.1).expect_err("refused");
        assert_eq!(
            (r.name, r.detail.as_str()),
            ("site.occupied", said.as_str())
        );
        assert_eq!(w.tree.to_state(), before, "nothing written");
        assert!(!w.asm.busy(w.crew), "nobody set moving");
    }

    /// #5612: with both carriers cut off and only the front unable to step, the refusal names the front. Main's put,
    /// which steps nobody, names the first one cut off: the front too.
    #[test]
    fn a_put_names_the_front_when_only_the_front_cannot_step() {
        refused_naming(PutWorld::with(in_the_way_of(0)), 0, &[0]);
    }

    /// #5612: with both cut off and only the back unable to step, the refusal names the back. This is not main's text:
    /// main names the front. Both refuse, with the same next, which moves nobody in either (#5616).
    #[test]
    fn a_put_names_the_back_when_only_the_back_cannot_step() {
        refused_naming(PutWorld::with(in_the_way_of(1)), 1, &[1]);
    }

    /// #5612: with both cut off and neither able to step, the refusal names the front, as main's does.
    #[test]
    fn a_put_names_the_front_when_neither_can_step() {
        let mut w = PutWorld::new();
        w.open = false;
        refused_naming(w, 0, &[0, 1]);
    }

    /// #5612: in each of the first two starts above, the one whose way is not blocked can step: cut off alone, the
    /// other clear already, it does. With nobody in the way, both do.
    #[test]
    fn where_only_one_way_is_blocked_the_other_carrier_steps() {
        for (blocked, feet, want) in [
            (0, [960_000, 906_000], [960_000, 955_000]),
            (1, [906_000, 960_000], [955_000, 960_000]),
        ] {
            let mut w = PutWorld::with(in_the_way_of(blocked));
            let walks = w.put(BOTH.0, feet).expect("the other one steps");
            assert_eq!(
                w.ends(feet, &walks),
                want,
                "carrier {blocked}'s way blocked"
            );
        }
        let mut w = PutWorld::new();
        let walks = w.put(BOTH.0, BOTH.1).expect("both step");
        assert_eq!(w.ends(BOTH.1, &walks), [955_000, 955_000]);
    }

    /// #5612: a step is tried on the open ground only. On any other ground (a building's floor, a deck) the stuck put
    /// keeps its answer, next and all, and nobody moves: a body just off that floor's edge would not be counted.
    #[test]
    fn a_step_is_taken_on_the_open_ground_only() {
        let far = Vec3::new(20_000_000, 0, 20_000_000);
        for kind in [sim::ground::scene::FLOOR, "test:ground"] {
            let mut w = PutWorld::on(kind, far, [1_000_000, 0]);
            refused_as_before(&mut w, kind);
        }
        let mut w = PutWorld::on(sim::ground::scene::GROUND, far, [1_000_000, 0]);
        let (span, feet, _) = STUCK;
        w.put(span, feet).expect("on the open ground");
    }

    /// #5612: a body the world's controller does not have (so how it stands, and how tall it is, cannot be read) stops
    /// every step on its ground, however far off it is: never a guess. The put is refused as before. Known, the same
    /// body stops nobody from there.
    #[test]
    fn a_body_that_cannot_be_read_stops_every_step_however_far_off() {
        let (span, feet, _) = STUCK;
        for at in [
            Vec3::new(900_000_000, 0, 900_000_000),
            Vec3::new(-900_000_000, 400_000_000, 0),
        ] {
            let mut w = PutWorld::with(at);
            w.put(span, feet).expect("known, it is in nobody's way");
            let mut w = PutWorld::with(at);
            w.stranger = w.bodies[0];
            refused_as_before(&mut w, "a body that cannot be read");
        }
    }

    /// #5612: a body on something on the crew's ground counts where it is on the ground's plan: one on a low porch
    /// beside the step's end, and one on a deck 2.5 m over it, whom the step could not touch (what leaving no body out
    /// for its height costs). In a slot (seated), its whole height and radius count from its node, whichever way it is
    /// turned. Each is asked just clear, and a micrometre nearer.
    #[test]
    fn a_step_keeps_its_room_from_a_body_on_a_porch_a_deck_or_a_seat() {
        let (span, feet, out) = STUCK;
        let line = [1_000_000, 0];
        let world =
            |at: Vec3, rests| PutWorld::resting(sim::ground::scene::GROUND, at, line, rests);
        for (rests, y, room) in [
            (Rests::Floor, 150_000, 560_000),
            (Rests::Floor, 2_500_000, 560_000),
            (Rests::Slot, 450_000, 2_310_000),
        ] {
            let why = format!("{rests:?}, {y} µm up, {room} µm of room");
            let at = |out: i64| Vec3 {
                y,
                ..beyond(out, 0)
            };
            let mut w = world(at(room), rests);
            let walks = w.put(span, feet).unwrap_or_else(|r| panic!("{why}: {r:?}"));
            assert_eq!(w.ends(feet, &walks), [out, feet[1]], "{why}: just clear");
            // #7187: a micrometre nearer, its line turned keeps the room.
            turned_clear_of(&mut world(at(room - 1), rests), at(room - 1), room, &why);
        }
    }

    /// #5612: a body nothing says the place of (in a slot whose point its holder does not state) stops every step,
    /// however far off its holder is. In the same slot with its point stated, it stops nobody from there.
    #[test]
    fn a_body_that_cannot_be_placed_stops_every_step_however_far_off() {
        let (span, feet, _) = STUCK;
        let line = [1_000_000, 0];
        let at = Vec3::new(900_000_000, 0, 900_000_000);
        let world = |rests| PutWorld::resting(sim::ground::scene::GROUND, at, line, rests);
        let put = world(Rests::Slot).put(span, feet);
        put.expect("placed, it is in nobody's way");
        refused_as_before(&mut world(Rests::SeatOfNoPoint), "a body with no place");
    }

    /// #5612: a moving body counts where its last sample has carried it by the put, not where the sample was: one
    /// coming nearer keeps the step off its own line where it would stand too near by then (#7187: the line turned is
    /// taken), and one going away lets the step through on it. After
    /// 1 s its sample carries it no further. Where it goes after the put is asked is not looked at.
    #[test]
    fn a_moving_body_counts_where_its_last_sample_has_carried_it() {
        let (span, feet, out) = STUCK;
        let line = [1_000_000, 0];
        let world = |from: i64, speed: i64, now: Micros| {
            let rests = Rests::Moving(speed);
            let mut w = PutWorld::resting(sim::ground::scene::GROUND, beyond(from, 0), line, rests);
            w.now = now;
            w
        };
        // Half a second on: 1 m/s nearer, 1 m/s away. Three seconds on: 1 m, not 3 m.
        for (from, speed, now) in [
            (1_060_000, -1_000_000, 500_000),
            (60_000, 1_000_000, 500_000),
            (1_560_000, -1_000_000, 3_000_000),
        ] {
            let why = format!("from {from} µm beyond, {speed} µm/s, {now} µs on");
            let mut w = world(from, speed, now);
            let walks = w.put(span, feet).unwrap_or_else(|r| panic!("{why}: {r:?}"));
            assert_eq!(w.ends(feet, &walks), [out, feet[1]], "{why}: just clear");
            // #7187: a micrometre nearer, its line turned keeps the room from where the body is carried to by then.
            let carried = from - 1 + speed * now.min(1_000_000) / 1_000_000;
            turned_clear_of(
                &mut world(from - 1, speed, now),
                beyond(carried, 0),
                560_000,
                &why,
            );
        }
    }

    /// #7584: the end of a raise judges a body where the part goes by its own size class, as the walkers' map cuts round
    /// it. The frame stood up 5 m east, a body not of the crew 240 mm off a post's face: inside a standard body's
    /// radius (280 mm), clear of a small one's (200 mm). Of the small class it refuses nothing and the frame is seated;
    /// of the standard class it is `site.occupied`, nothing written.
    #[test]
    fn a_raises_end_judges_a_body_where_the_part_goes_by_its_own_class() {
        use replica::kinds::sizes::Size;
        let at = Vec3::new(5_000_000, 0, 0);
        let turn = PutWorld::new().turn;
        let off_post = turn
            .rotate(Vec3::new(572_000, 0, 38_000 + 240_000))
            .expect("a point");
        let stranger = Vec3::new(at.x + off_post.x, 0, at.z + off_post.z);
        for size in [Size::Small, Size::Standard] {
            let mut w = PutWorld::with(stranger);
            let part = w.asm.held[&w.crew];
            let by = (w.mint.mint().expect("an id"), w.mint.mint().expect("an id"));
            let before = w.tree.to_state();
            let s = w.stranger;
            let radius = |b: Id| {
                if b == s {
                    size.radius_mm()
                } else {
                    Size::Standard.radius_mm()
                }
            };
            let got = w.asm.settle(
                &mut w.tree,
                &w.acts,
                &mut w.mint,
                w.now,
                by,
                w.crew,
                part,
                w.ground,
                (at, turn),
                true,
                2_060_000,
                &radius,
            );
            match size {
                Size::Small => got.expect("a small body 240 mm off the post refuses nothing"),
                _ => {
                    let r = got.expect_err("a standard body 240 mm off the post");
                    assert_eq!(r.name, "site.occupied", "{r:?}");
                    assert!(r.detail.contains(&show(s)), "names it: {}", r.detail);
                    assert_eq!(w.tree.to_state(), before, "nothing written");
                }
            }
        }
    }

    /// #5612: two carriers walking at once keep two radii apart at every moment, not only where they end; ones that
    /// start nearer never come nearer; ones that start farther may come nearer, down to it; they always end so.
    #[test]
    fn carriers_walking_at_once_keep_their_room_at_every_moment() {
        let p = |x: i64, z: i64| Vec3::new(x * 1000, 0, z * 1000);
        // Two standard bodies' radii.
        let room = i128::from(2 * sim::ground::HUMAN_RADIUS * 1000);
        assert_eq!(room, 560_000);
        let ok = |a, b, why: &str| assert!(keep_apart(a, b, room), "{why}");
        let not = |a, b, why: &str| assert!(!keep_apart(a, b, room), "{why}");
        let stays = |q: Vec3| (q, q);
        ok((p(906, 0), p(955, 0)), (p(-946, 0), p(-955, 0)), "both out");
        // A side beside the line, and steps of two lengths.
        ok((p(0, 450), p(0, 550)), stays(p(0, -450)), "a side out");
        ok(
            (p(0, 0), p(100, 0)),
            (p(700, 0), p(670, 0)),
            "nearer, 570 mm",
        );
        not((p(0, 0), p(100, 0)), (p(700, 0), p(650, 0)), "to 550 mm");
        // Crossing: apart at both ends, through each other midway.
        not((p(0, 0), p(1_000, 0)), (p(1_000, 1), p(0, 1)), "through");
        // Two who cross the same point at different times never meet.
        ok(
            (p(0, 0), p(1_000, 0)),
            (p(1_000, 700), p(2_000, 0)),
            "in turn",
        );
        // Starting 400 mm apart: never nearer, and two radii apart in the end.
        not((p(0, 0), p(0, 100)), stays(p(0, -400)), "ends 500 mm apart");
        ok((p(0, 0), p(0, 160)), stays(p(0, -400)), "ends 560 mm apart");
        not((p(0, 0), p(0, -1_000)), stays(p(0, -400)), "past it");
    }

    /// #5612: a walk through a box at a body's height is not clear, however thin the box and wherever on the walk it
    /// is; one a body walks under, or steps over, is.
    #[test]
    fn a_walk_is_clear_of_boxes_at_a_bodys_height_only() {
        let thin = |x: i64, lo: i64, hi: i64| {
            let x = x * 1000;
            let q = [
                [x, -900_000],
                [x + 2_000, -900_000],
                [x + 2_000, 900_000],
                [x, 900_000],
            ];
            Fixed::with_heights(vec![q], vec![[lo * 1000, hi * 1000]])
        };
        let walk = |f: &Fixed| {
            walk_clear(
                f,
                Vec3::ZERO,
                Vec3::new(100_000, 0, 0),
                sim::ground::HUMAN_RADIUS,
            )
        };
        assert!(!walk(&thin(50, 700, 760)), "a rail across it, 0.7 m up");
        assert!(!walk(&thin(379, 700, 760)), "within a body's radius");
        assert!(walk(&thin(400, 700, 760)), "beyond it");
        assert!(walk(&thin(50, 1_800, 1_900)), "high enough to walk under");
        assert!(!walk(&thin(50, 1_799, 1_900)), "a millimetre too low");
        assert!(walk(&thin(50, 0, 220)), "low enough to step over");
        assert!(!walk(&thin(50, 0, 221)), "a millimetre too high");
        for x in -270..=370 {
            assert!(!walk(&thin(x, 700, 760)), "no gap at {x} mm");
        }
        // Every point the ground is asked at is at most 5 mm from the next, both ends included.
        let (a, b) = (Vec3::new(3, 0, 5), Vec3::new(-61_234, 0, 97_531));
        let points = along(a, b, GROUND_STEP);
        assert_eq!((points[0], points[points.len() - 1]), (a, b));
        for w in points.windows(2) {
            assert!(on_plan(w[0], w[1]) <= i128::from(GROUND_STEP), "{w:?}");
        }
    }

    /// #5612: what is admitted with no step is answered exactly as before: one clear of the cut stands where it is, and
    /// one inside it whose place is clear is walked to that place, no further.
    #[test]
    fn a_put_whose_places_are_clear_of_the_cut_moves_its_carriers_as_before() {
        let cases = [
            (1_960_000, [980_000, 980_000], [980_000, 980_000]),
            (1_870_000, [952_100, 960_000], [952_100, 960_000]),
            (1_960_000, [980_000, 700_000], [980_000, 980_000]),
            (1_904_002, [940_000, 960_000], [952_001, 960_000]),
        ];
        for (span, feet, want) in cases {
            let mut w = PutWorld::new();
            let walks = w.put(span, feet).expect("admitted");
            assert_eq!(w.ends(feet, &walks), want, "span {span}: {walks:?}");
            let walked = (0..2).filter(|k| feet[*k] != want[*k]).count();
            assert_eq!(walks.len(), walked, "nobody else walks: {walks:?}");
        }
    }
    #[test]
    fn both_contact_points_must_be_in_reach_even_when_the_middle_is() {
        let body = Id::new(replica::ids::Scope([1; 16]), 5).unwrap();
        let mut c = Carrier {
            body,
            feet: Vec3::ZERO,
            reach: 2_060_000,
            grip: Vec3::new(650_000, 1_900_000, 0),
            hands: None,
        };
        let node = (Vec3::ZERO, Quat::IDENTITY);
        assert!(out_of_reach(&[c], node).is_ok());
        // The first pose is exactly at reach. The second is outside it
        // by less than a micrometre and must agree with a stationary step.
        for z in [0, 1_000] {
            c.hands = Some([
                Vec3::new(600_000, 1_900_000, 0),
                Vec3::new(GRIP_REACH, 1_900_000, z),
            ]);
            assert_eq!(out_of_reach(&[c], node).is_ok(), z == 0);
        }
        c.hands = Some([
            Vec3::new(550_000, 1_900_000, 0),
            Vec3::new(750_000, 1_900_000, 0),
        ]);
        assert_eq!(
            out_of_reach(&[c], node).unwrap_err().name,
            "part.grip-out-of-reach"
        );
        c.hands = Some([
            Vec3::new(650_000, 1_800_000, 0),
            Vec3::new(650_000, 2_060_001, 0),
        ]);
        assert_eq!(
            out_of_reach(&[c], node).unwrap_err().name,
            "part.grip-out-of-reach"
        );
    }

    /// A translated walker reaches both ends of this two-leg feed, but its early arrival
    /// loses the far hand near the slide's end. Admission must judge the executed walk.
    #[test]
    fn a_fed_walker_keeps_both_contacts_through_its_native_track() {
        fed_walker_track(Quat::new(551_450_921, 0, -921_316_116, 0).unwrap(), false);
        // The same generic pair of carriers and clear ground admits the slide without
        // that turn. Refusing the unsafe proposal must not prohibit ordinary feeds.
        fed_walker_track(Quat::new(533_995_715, 0, -931_541_776, 0).unwrap(), true);
    }

    fn fed_walker_track(end_turn: Quat, safe: bool) {
        use replica::effects::fixture_bytes;
        use replica::encode::{Value, decode};
        use sim::controller::{Controller, Track};

        let id = |n| Id::new(replica::ids::Scope([0x61; 16]), n).unwrap();
        let ground = id(1);
        let held = Quat::new(551_450_921, 0, 921_316_116, 0).unwrap();
        let from = (
            Vec3::new(0, 1_050_000, 0),
            Quat::new(533_995_715, 0, -931_541_776, 0).unwrap(),
        );
        let to = (Vec3::new(-1_153_168, 500_000, 24_269), end_turn);
        let crew = [
            (id(2), -488_832, 834_730, 1),
            (id(3), 488_832, -834_731, -1),
        ]
        .map(|(body, x, z, side)| {
            let hands = [1_097_000, 1_297_000]
                .map(|z| held.rotate(Vec3::new(0, 51_000, side * z)).unwrap());
            Carrier {
                body,
                feet: Vec3::new(x, 0, z),
                reach: 2_060_000,
                grip: held.rotate(Vec3::new(0, 51_000, side * 1_197_000)).unwrap(),
                hands: Some(hands),
            }
        });
        let feed = Feed {
            most: 2_000_000,
            half_length: 1_397_000,
            place: 1_697_000,
            clear: &|_: &(), _, _| Ok(()),
            bears: &|_: &(), _| true,
            walk: &|_: &(), _, _, _| true,
            radius: &|_| sim::ground::HUMAN_RADIUS,
        };
        let admitted = fed(&(), &crew, from, to, &feed);
        // Execute the original candidate even when admission refuses it: this checks
        // the refusal against the native controller, not another reach predictor.
        let (rise, slide) = (1_400_000, 2_900_000);
        let via = (Vec3::new(0, 500_000, 0), from.1);
        let walks = crew.map(|c| {
            let to = Vec3::new(c.feet.x + to.0.x, 0, c.feet.z + to.0.z);
            Walk {
                body: c.body,
                from: c.feet,
                to,
                speed: pace(c.feet, to, slide),
            }
        });
        if let Ok(f) = &admitted {
            assert_eq!((f.rise, f.slide), (rise, slide));
            assert_eq!(f.walks.len(), 2);
        }
        let Value::Array(families) = decode(
            &fixture_bytes(include_str!("../../replica/fixtures/bodies/families.diag")).unwrap(),
        )
        .unwrap()
        .value
        else {
            panic!("body families")
        };
        let family = families
            .iter()
            .map(|v| replica::bodies::Family::from_value(v).unwrap())
            .find(|f| {
                f.resources
                    .iter()
                    .any(|r| r.class == replica::bodies::Class::Manipulator)
            })
            .unwrap();
        let corners = vec![
            [-10_000, 0, -10_000],
            [10_000, 0, -10_000],
            [10_000, 0, 10_000],
            [-10_000, 0, 10_000],
        ];
        let surface = sim::mover::Surface::new(
            ground,
            vec![sim::ground::Piece {
                outline: vec![corners.clone()],
                vertices: corners,
                triangles: vec![[0, 2, 1], [0, 3, 2]],
                ground: sim::gaits::Ground::Dry,
            }],
        );
        let mut controller = Controller::new();
        for c in &crew {
            let body = surface
                .place(
                    c.body,
                    Frame {
                        node: ground,
                        slot: None,
                    },
                    c.feet,
                    Quat::IDENTITY,
                )
                .unwrap();
            controller.add(family.clone(), body).unwrap();
        }
        let surfaces = BTreeMap::from([(ground, surface)]);
        let tick = sim::activity::carry::HOIST_TICK;
        for k in 0..=rise / tick {
            out_of_reach(&crew, between(from, via, (0, rise), k * tick).unwrap()).unwrap();
        }
        let mut previews = BTreeMap::new();
        for w in &walks {
            let track = Track {
                link: None,
                line: vec![w.to],
                speed: w.speed,
                to: ground,
                arrive: None,
                hold: false,
            };
            previews.insert(w.body, (track.clone(), w.from));
            controller.carry(w.body, track).unwrap();
        }
        let mut first_bad = None;
        for k in 1..=slide / tick {
            let stepped = controller.step(&surfaces, tick, rise + k * tick);
            assert!(stepped.refused.is_empty(), "{:?}", stepped.refused);
            let contacts = crew.map(|c| Carrier {
                feet: controller.body(c.body).unwrap().pose.position,
                ..c
            });
            for c in &contacts {
                let (preview, feet) = previews.get_mut(&c.body).unwrap();
                *feet = preview.step_position(*feet, tick).unwrap();
                assert_eq!(*feet, c.feet, "native track preview at tick {k}");
                assert!(
                    matches!(controller.body(c.body).unwrap().pose.support, Support::Surface { surface, height: 0 } if surface == ground)
                );
            }
            let node = between(via, to, (0, slide), k * tick).unwrap();
            if out_of_reach(&contacts, node).is_err() {
                first_bad.get_or_insert(k);
            }
        }
        if safe {
            assert_eq!(first_bad, None);
            admitted.expect("the safe native walk remains admitted");
        } else {
            assert_eq!(first_bad, Some(56));
            assert_eq!(
                admitted
                    .expect_err("unsafe native walk refused before either leg")
                    .name,
                "part.grip-out-of-reach"
            );
        }
    }

    /// Racks first, never racks only (#7755): the timber rail, a shade's part, authors its pair of hands along it, 50 mm
    /// either side of each grip. Its crew at its own places reaches both hands; a front stepped back until its hold's
    /// middle is 680 mm off is refused by name for its farther hand, 730 mm off, though its middle alone would pass.
    #[test]
    fn a_timber_rails_authored_pair_is_reached_hand_by_hand() {
        let e = replica::rules::json::parse(include_str!(
            "../../../../content/kinds/carpentry/timber_rail.json"
        ))
        .unwrap();
        let load = Load::of(&e).unwrap();
        let g = grips::grips_of(&e).unwrap();
        let id = |n| Id::new(replica::ids::Scope([0x72; 16]), n).unwrap();
        let held = load.held().unwrap();
        let [back, front] = load.places();
        let stood = |n, x| Stood {
            body: id(n),
            feet: Vec3::new(x, 0, 0),
            reach: 2_060_000,
        };
        let carriers = |front_at| {
            Crew {
                grips: &g,
                load: &load,
                front: stood(1, front_at),
                back: stood(2, back),
                sides: &[],
            }
            .carriers(held)
            .unwrap()
        };
        let node = (Vec3::ZERO, Quat::IDENTITY);
        let placed = carriers(front);
        assert!(placed.iter().all(|c| c.hands.is_some()), "authored pairs");
        assert_eq!(out_of_reach(&placed, node), Ok(()));
        let hold = placed.iter().find(|c| c.body == id(1)).unwrap().grip;
        let back_off = carriers(hold.x + 680_000);
        let r = out_of_reach(&back_off, node).expect_err("its farther hand");
        assert_eq!(r.name, "part.grip-out-of-reach");
        assert!(
            r.detail.contains(&show(id(1))) && r.detail.contains("730 mm"),
            "{}",
            r.detail
        );
        let middles: Vec<Carrier> = back_off
            .iter()
            .map(|c| Carrier { hands: None, ..*c })
            .collect();
        assert_eq!(
            out_of_reach(&middles, node),
            Ok(()),
            "its middle alone passes"
        );
    }

    /// Where a refusal says the crew's node would be admitted ([`ADMITTED_AT`] x= z= mm), µm.
    fn advised(r: &Refusal) -> Vec3 {
        let (_, at) = r.detail.split_once(ADMITTED_AT).expect("an advised place");
        let n = |k: &str| -> i64 {
            let v = at.split_once(k).expect("a coordinate").1;
            let v: String = v
                .chars()
                .take_while(|c| *c == '-' || c.is_ascii_digit())
                .collect();
            v.parse::<i64>().expect("mm") * 1000
        };
        Vec3::new(n("x="), 0, n("z="))
    }

    #[test]
    fn a_put_approach_keeps_distance_admitted_after_the_observed_arrival_error() {
        let mut w = PutWorld::new();
        let target = Vec3::new(10_000_000, 0, 0);
        let r = w.put_at(1_870_000, [960_000, 960_000], target).unwrap_err();
        assert_eq!(r.name, "part.out-of-reach");
        let p = advised(&r);
        // The joined part stopped 4.402 mm outward and 0.701 mm across its offered station.
        // Mirror its approach side here; the unchanged Put distance must still admit it.
        let arrived = Vec3::new(p.x - 4_402, p.y, p.z + 701);
        assert!(
            i128::from(arrived.x - target.x).pow(2) + i128::from(arrived.z - target.z).pow(2)
                <= i128::from(PUT_REACH).pow(2),
            "the offered approach must not strand a normally arrived crew at the Put boundary"
        );
    }

    #[test]
    fn a_far_put_names_an_admitted_nearer_carry_position_without_moving() {
        let mut w = PutWorld::new();
        let before = w.tree.to_state();
        let target = Vec3::new(10_000_000, 0, 0);
        let r = w
            .put_at(1_870_000, [960_000, 960_000], target)
            .expect_err("carry closer first");
        assert_eq!(r.name, "part.out-of-reach");
        assert_eq!(w.tree.to_state(), before);
        assert!(!w.asm.busy(w.crew));
        // The refusal itself names the nearer place an agent carries the crew to (agents build from facts).
        let p = advised(&r);
        assert!(
            p.x > 5_000_000
                && i128::from(p.x - target.x).pow(2) + i128::from(p.z - target.z).pow(2)
                    <= i128::from(PUT_REACH).pow(2)
        );
    }
}
