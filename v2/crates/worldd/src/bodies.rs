//! A committed move reaches the body (Engine v2 I4b, #3156): walk, sit, lie and rise from the gateway.
//!
//! [`crate::answers`] takes a move intent (a form's verb named `walk`, `sit`, `lie` or `rise`, as `eden:sit`; T10 rule 4
//! keeps `souls:` verbs for the engine's own) like any act: an id, a deadline and a place in the next tick. At that
//! tick it is committed here, and the body is driven only through what already moves bodies (`v2/docs/bodies.md`): a
//! walk is N7's walk skill run behind the host (`sim::host::Runner`, T9b/T9c), sent to a point (N9); a sit is B3's
//! reserved seat and B2's sit move (`sim::slots`, `sim::moves`); a lie is the same with B2's lie move and the stance
//! lie (C4, #3368); a rise is B3's rise. Each steps the one controller
//! (B1). Nothing here sets a pose or a position.
//!
//! - **Checked off the clock, committed on it** (K18b, #3175). A move's checks are its own: the controller's claims
//!   (T9 rule 4), the reach (B2), the seat free and in reach (B3), a route (N7). The route searches and the reach
//!   distances run on the world's planner thread (`sim::planner`), from the bodies as a tick left them, and come
//!   back for the next tick: a walk's place question goes in the tick it starts, with the bodies as that tick left
//!   them (#4974), so it gets its place and legs at the next tick; a sit or a rise is committed at
//!   the first tick after its reach is back, a tick later than asked. The clock commits: the claims, and the seat
//!   held or free and the distance against the move's reach, as B3 reserves a seat: one tick's sits are taken
//!   together, in B3's stable order. A move refused there ends by that name.
//! - **A thing with several seats** (C19, #3457). A sit names a thing; the world picks its free slot whose stand point
//!   is nearest the body (`Slots::free`, ties by slot), so three Souls share a sofa, each in its own slot, and a fourth
//!   is refused `place-taken`. A walk to a thing with no point goes to that slot's stand point. A restart hands each
//!   seated body back into the slot its logged pose names.

//! - **Ends by name.** A walk ends when its skill does: done, or failed by name. A sit or a rise ends when its move
//!   does: `done`, or cancelled by name (`claim-taken`, `out-of-reach`). A new move on a body whose walk is still
//!   going ends that walk `claim-taken`.
//! - **World time.** Bodies step in ticks of their own, of the world's tick length, caught up to the clock's world
//!   time at each tick: a late tick steps them more than once, never skips a step. Move phases are timers on K9's due
//!   list, fired against the same time.
//!
//! - **In the log** (K18, #3160). Each tick's part lists the bodies whose pose changed ([`Bodies::moved`]), a body in
//!   a seat with its stance ([`row`]); a restart builds each where the log last had it standing
//!   ([`Bodies::add_body_at`]) and hands each that sat back into its seat ([`Bodies::seat_placed`], K18c #3176), so
//!   the seat is held in the slots table again and a rise or another sit sees it. A body being carried across a link
//!   (a stair, a ladder) is written every tick it moves with the link and how far along it ([`row_on`], FOR-FABLE 8),
//!   but a restart reads no such row: its pose then lies on neither end's ground, so a restart stands it where its last
//!   row off the link has it (#4669: a kill mid-crossing once left every later restart refusing every move).
//!
//! - **Seen moving** (#3799). After each step the world writes each body's motion on its node, as T4's samples: at
//!   each hand-off (a start, a stop, a turn, a seat taken or left, a new floor) and every [`KEYFRAME_US`] while it
//!   moves; a change of frame is a leave and an arrive inside the zone first. So the tree, interest and the public
//!   stream follow the bodies ([`Bodies::motion`]).
//!
//! - **Who hears** (#3369). After each step of the controller the bodies call `sim::speech::heard`, which brings every
//!   body's interest set up to date and gives each utterance the step started its hearers as they are then; the world
//!   writes each as `sim::speech::entry` says ([`Bodies::heard`]).
//!
//! Not here: I7's accept-then-resolve (one answer, at the move's end), plans (I9).

use sim::ground::Versions;
use sim::planner::{FormAnswer, FormKey, FormQuestion};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;
use std::time::Duration;

use replica::bodies::Family;
use replica::bodies::{Class, SkillShape, Want};
use replica::effects::Effect;
use replica::effects::{Actor, Refusal, fixture_bytes};
use replica::encode::{Name, Value, decode};
use replica::host::Progress;
use replica::ids::{Id, Minter, Scope};
use replica::intents::Intent;
use replica::kinds::sizes::{Build, Size};
use replica::move_check::{self, Seen, Verdict};
use replica::moves::{Effector, Move};
use replica::pose::{Frame, HandOff, Owner, Pose, Quat, Support, Vec3};
use replica::select::{self, Spot};
use replica::speech::Said;
use replica::time::Micros;
use replica::tree::Tree;
use replica::world_model::Audience;
use sim::commit::bind::{Bound, Slot, bind};
use sim::commit::spot;
use sim::controller::Stance;
use sim::controller::{Driver, Part};
use sim::host::Runner;
use sim::host::{Batches, Planned, ReachKey, ReachQuestion, Wants};
use sim::life::{Born, Life, Retired, Standing};
use sim::mover::Body as Moved;
use sim::moves::{Fired, Instance, Moves, Reach};
use sim::planner::{Planner, Thread};
use sim::slots::{PlaceAt, Request, Slots};
use sim::speech::{self, Hearing};
use sim::spots::Target;
use sim::timers::DueList;
use sim::walk::town::Town;
use skills::route::Route;
use skills::wind_down::{self, Do, Ground, Order, Phase, WindDown};

type R<T> = Result<T, Refusal>;

const SIT: &str = include_str!("../../replica/fixtures/moves/sit.diag");
const RISE: &str = include_str!("../../replica/fixtures/moves/rise.diag");
const LIE: &str = include_str!("../../replica/fixtures/moves/lie.diag");

/// A walk's speed, µm a second: `sim::gaits`' walk.
pub const WALK: i64 = sim::gaits::WALK.speed;

/// How far an away body lifted out of a standing slot walks back from it, µm (#5774): clear of the next Soul's way in.
pub const STEP_BACK: i64 = 1_000_000;

/// What an away body lifted out of a standing slot steps back from (#5774): the slot's floor, its thing's place on that
/// floor (else the slot's point), and the slot's facing as a unit vector (x, z), µm.
#[derive(Clone, Copy, Debug)]
struct StepBack {
    floor: Id,
    centre: Vec3,
    facing: [i64; 2],
}
/// #5254: how far from the point it was sent to a walk may end and be an arrival, mm (walks end within 0.3 m of their
/// goal), and how many times one that ends further off is sent again, while bodies move off its way, before it answers
/// `walk.stopped-short`.
pub const STOPPED_SHORT_MM: u64 = 400;
/// #7115: how near a point another body holds a walker the never-stuck ladder gave up on must stand for its walk to be
/// done as near as the crowd allows, mm: beside that body, within a pace and a body's room of the point.
const HELD_BESIDE_MM: u64 = 1_500;
pub const WALK_AGAIN: u8 = 6;
/// How near its point another body stands to be named as the one that held a walk off it (A2-4), µm: two rings of the
/// spot tables (`sim::spots::PITCH`).
pub const HELD_OFF_NEAR: i64 = 2 * sim::spots::PITCH;
/// How long after a walk stopped short it is sent again, µs: bodies in its way have time to move off (six times, three
/// seconds).
pub const WALK_AGAIN_AFTER: Micros = 500_000;
/// How many times in a row an activity's members off their places walk again with none of them brought onto its
/// place (#7081), each time after twice as long as the time before, from [`WALK_AGAIN_AFTER`] (0.5, 1, 2 and 4 s):
/// what keeps a place is given longer each time to move off, and the walks do not churn.
pub const PLACES_AGAIN: u8 = 4;
/// How far from its place in an activity a member may stand and have taken it, µm (#7044): the farthest the spot
/// tables step a place off a co-member at rest ([`sim::spots::NUDGE`]) and a walk's arrival at the spot it was granted
/// ([`skills::route::AT_SPOT`]). A member farther off has not taken its place.
pub const ON_PLACE: i64 = sim::spots::NUDGE + skills::route::AT_SPOT;

/// Horizontal distance in µm for both taking and vacating a place.
fn place_gap(p: Vec3, q: Vec3) -> i128 {
    let x = u128::from(p.x.abs_diff(q.x));
    let z = u128::from(p.z.abs_diff(q.z));
    (x * x).saturating_add(z * z).isqrt() as i128
}

/// What [`Bodies::take_places`] found, by (activity, body): the members that have taken their places, and those
/// left off theirs where they stand, which no further walk would move.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Taken {
    pub placed: Vec<(Id, Id)>,
    pub off: Vec<(Id, Id)>,
}

/// The speed of a walk at `gait` (0.135 G1): that gait's, or a walk's when it names none.
pub fn speed(gait: Option<&str>) -> i64 {
    gait.and_then(sim::gaits::Gait::named)
        .map_or(WALK, |g| g.speed)
}

pub use replica::move_check::Ask;

/// A move intent read: who moves, and what it asks, then its ranked fallbacks (moves of the same form on other
/// targets, C14 #3442).
#[derive(Clone, Debug)]
pub struct Asked {
    pub body: Id,
    pub actor: Actor,
    pub ask: Ask,
    pub fallbacks: Vec<Ask>,
}

/// Whether `v` is a form's arguments: a list of `[name, value]` pairs, a name as bytes.
fn form_args(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Array(a)) => a.first().is_some_and(
            |p| matches!(p, Value::Array(kv) if matches!(kv.first(), Some(Value::Bytes(_)))),
        ),
        _ => false,
    }
}

/// Reads a move intent (`replica::move_check::read`, the client's own reading): `None` when its verb is not a move,
/// else the ask and its fallbacks or the reason it is not one. A walk's point is parameter 1, `[x, y, z]` µm in its
/// target's frame.
pub fn read(intent: &Intent, body: Id) -> Option<Result<Asked, &'static str>> {
    // A sit or a lie naming a form's arguments (`[[name, value], ...]`, its seat) is the entry's own form, run by the
    // form runner with its walk (C17, #3453); a bare one is the move, unless its thing's entry declares that form's
    // walk to a free slot (`Acts::fixture_sit`).
    if matches!(intent.verb.as_str().split_once(':'), Some((ns, "sit" | "lie")) if ns != "souls")
        && form_args(intent.parameters.get(&1))
    {
        return None;
    }
    Some(move_check::read(intent)?.map(|mut asks| {
        let ask = asks.remove(0);
        Asked {
            body,
            actor: intent.actor,
            ask,
            fallbacks: asks,
        }
    }))
}

#[derive(Clone, Copy, Debug)]
enum Live {
    Walk,
    Place(Instance),
}

/// Only the exact slot and pending move's planner answer may supply a reach check.
struct Reached<'a> {
    cache: &'a BTreeMap<ReachKey, [i64; 2]>,
    order: Option<Id>,
    slot: Option<u64>,
    /// How much further than a standard body the body reaches, µm (#6521): a seat is reached from its edge.
    more: i64,
}

/// How much further than a standard body `body` reaches, µm, by its admitted build's class (#6521).
fn reach_more(c: &sim::controller::Controller, body: Id) -> i64 {
    c.build(body)
        .map_or(0, |b| b.size.reach_more_mm().saturating_mul(1000))
}

impl Reach for Reached<'_> {
    fn distance(
        &self,
        body: Id,
        _effector: &Effector,
        _part: Option<&Name>,
        target: Id,
        point: &Name,
    ) -> Option<i64> {
        let [place, stand] = self.cache.get(&(body, target, self.slot?, self.order?))?;
        let edge = |d: i64| d.saturating_sub(self.more).max(0);
        match point.as_str() {
            "souls:slot" => Some(edge(*place)),
            "souls:stand" => Some(edge(*stand)),
            _ => None,
        }
    }
}

/// A sit or a rise asked, waiting for its reach from the planner: its intent, its body, the place (none for a rise
/// from no place).
#[derive(Clone, Copy, Debug)]
struct Waiting {
    id: Id,
    body: Id,
    place: Option<Id>,
    /// A sit's or a lie's stance; `None` for a rise.
    stance: Option<Stance>,
}

/// The skill that turns a body where it stands: it takes all its legs for the turn and gives them back.
fn face_skill() -> SkillShape {
    SkillShape {
        name: Name::new("souls:face").unwrap_or_else(|| unreachable!("a name")),
        claims: vec![Want::All(Class::Locomotion)],
        blocks: Vec::new(),
        cancelled_by: Vec::new(),
    }
}

/// Turns `body` to `facing` where it stands, only when the turn takes its legs from nothing: a walk, a follow, a body
/// settled on the ground or any other driver of its legs keeps them, and the body keeps its facing (review of #4925:
/// the turn as two begin to talk ended the follow one of them was in). For a turn as an activity begins or a form
/// starts; a walk's end turns with [`Bodies::face`].
pub(crate) fn turn_free(c: &mut sim::controller::Controller, body: Id, facing: Quat) {
    let turn = face_skill();
    let free = c
        .claims(body)
        .and_then(|k| k.plan(Driver::MAX, &turn).ok())
        .is_some_and(|s| s.cancelled.is_empty());
    if free && let Ok(d) = c.claim(body, &turn) {
        let _ = c.set(body, d, Part::Facing(facing));
        let _ = c.release(body, d);
    }
}

/// What a restart did with a body ([`crate::unstick::restarted`]): the body, how, by name, the node it is on now, where
/// the log had it, where it is placed or lands, and the line of holds it comes down, if any (#7373).
type Restarted = (
    Id,
    &'static str,
    Id,
    Vec3,
    Vec3,
    Option<replica::moves::HoldLine>,
);

/// How a restart names a body it found on a line of holds and carries down them (#7373).
pub const RESUME_HOLDS: &str = "resume-holds";

/// How a restart names a body it handed back into a place it cannot rise from (an older build's hand-in, #8451) and let
/// out along a straight way out to its floor, carried there (#8470, `sim::slots::Slots::let_out_restored`).
pub const RESUME_LET_OUT: &str = "resume-let-out";

/// How a restart names a body it handed back into a place it cannot rise from and holds there, with no way out at all
/// (#8470): its entry carries the refusal (`sim::slots::NO_WAY_OUT`) in words.
pub const RESUME_BOXED_IN: &str = "resume-boxed-in";

/// The world's bodies: a town, the runner of skills over it with the one controller, and the moves and seats.
pub struct Bodies {
    /// #8354: the parts whose drawn turn is not over, as the forms last saw them ([`crate::swing::Turning`]): a walk is
    /// not sent to end in one.
    pub turning: Arc<Vec<(crate::swing::Swung, Micros)>>,
    pub runner: Runner,
    pub town: Town,
    pub slots: Slots,
    pub orders: sim::orders::Orders,
    moves: Moves,
    due: DueList,
    mint: Minter,
    sit: Move,
    lie: Move,
    rise: Move,
    /// The move each body is doing for an intent.
    live: BTreeMap<Id, (Id, Live)>,
    /// Intents ended between steps (a walk replaced): the intent and how.
    ended: Vec<(Id, Result<(), String>)>,
    /// The walks that ended `done` as near their goal as a crowd there allows (A2-4), until the answer is written.
    pub short: BTreeSet<Id>,
    /// #5254: each walk to a point that ended more than [`STOPPED_SHORT_MM`] from it, how far (mm) and whether a crowd
    /// held it off, until its answer is written: it answers `walk.stopped-short`, never as an arrival.
    pub stopped_short: BTreeMap<Id, (u64, bool)>,
    /// #5254: each walk done at a place moved off the point it was sent to (that point in a passage's clearance or off
    /// its ground), how far, mm, and the passage it cleared (the thing it belongs to and its kind; none off the
    /// ground), until its answer is written.
    pub goal_moved: BTreeMap<Id, (u64, Option<(Id, sim::links::Kind)>)>,
    /// Each walk refused every place it could be granted (`spot-none-near`, `spot-none-free`): why, and what to do next,
    /// until its answer is written (#5582).
    pub no_spot: BTreeMap<Id, Refusal>,
    /// Each walk done as near as the crowd allows (A2-4): the other body nearest its point there, until its answer is
    /// written (its end's field 11).
    pub held_off_by: BTreeMap<Id, Id>,
    /// How many times each such walk was sent again while bodies moved round its goal ([`WALK_AGAIN`]).
    walked_again: BTreeMap<Id, u8>,
    /// #8513: each walk sent to a thing's own place, as the world had it when the walk was last sent: the node it was
    /// in and its point there. Read again when the walk ends; kept until then, however it ends.
    aimed: BTreeMap<Id, (Id, Vec3)>,
    /// #8513: the closed kinds of the world's entries ([`crate::closed::Closed`]), set where the world is served: a
    /// thing in a closed container is out of a walk's sight. None close until it is set.
    pub closed: Arc<crate::closed::Closed>,
    /// #8513: each walk ended away from a thing whose place changed at every end of it ([`WALK_AGAIN`] sends), and
    /// how far from the thing the body stood then, mm (none in another frame), until its answer is written.
    pub thing_moved: BTreeMap<Id, Option<u64>>,
    /// The candidate each started intent took: its rank in the ranked list and its target (C14).
    took: BTreeMap<Id, (usize, Option<Id>)>,
    /// Each started walk's target, and the point on it when it was sent to one, kept to its end however it ends
    /// (0.133): how far from it a done walk ended is measured then.
    walked_to: BTreeMap<Id, (Id, Option<Vec3>)>,
    /// How far from its target each done walk ended, mm, until its end is written ([`Bodies::away`]).
    away_of: BTreeMap<Id, u64>,
    /// Each body's pose as last written to the log ([`Bodies::moved`]).
    logged: BTreeMap<Id, Pose>,
    /// Where each body crossing a link was last written in a tick's record (FOR-FABLE 8): `logged` keeps where it
    /// last stood, for a restart.
    crossed: BTreeMap<Id, Pose>,
    /// Each body's motion as the world last wrote it to its node ([`Bodies::motion`]); read from the tree when absent.
    shown: BTreeMap<Id, Shown>,
    /// Actual pre-step endpoints of rest-to-motion transitions not yet published. A catch-up may contain several.
    motion_starts: BTreeMap<Id, Vec<(Micros, Pose)>>,
    /// The planner thread: route searches and reach distances, off the clock (K18b, #3175).
    planner: Thread,
    /// How long a tick waits for each of the planner's batches: `None` as long as it takes (lockstep, the default),
    /// else a bound (a free-running clock never stops for the planner; a late batch is read at a later tick).
    pub wait: Option<Duration>,
    /// A replay's record of the planner (K18b): at these body times, take only this many batches (each other body
    /// tick takes every batch out, waiting as long as it takes). Read from the recorder's `Planned` inputs.
    pub schedule: BTreeMap<Micros, u64>,
    /// Where a free-running clock took fewer batches than were out, for the recorder: body time and batches taken.
    late: Vec<(Micros, u64)>,
    /// The planner's answers for the next tick; a queue's approach reads them too (`crate::orders::step`, B7c).
    pub(crate) planned: Planned,
    /// Batches sent to the planner and taken back so far (S8): a request still out is not asked again.
    sent: u64,
    taken: u64,
    /// The lines queues asked of the planner still out (S8): the spot asked and the batch it went in (B7c).
    order_out: BTreeMap<Id, (Vec3, u64)>,
    /// Form questions out at the planner (S8): each cursor's generation and the batch it went in.
    forms_out: BTreeMap<FormKey, (u64, u64)>,
    pub(crate) form_map: Arc<Versions>,
    pub(crate) form_answers: BTreeMap<FormKey, FormAnswer>,
    pub(crate) form_questions: BTreeMap<FormKey, FormQuestion>,
    /// The reach distances last found, by body and seat.
    reached: BTreeMap<ReachKey, [i64; 2]>,
    /// Sits and rises waiting for their reach, in the order asked.
    waiting: Vec<Waiting>,
    /// Bare sits and lies out of their place's reach where the body stood, each walking to the place's stand point first
    /// (#7253: as a form's sit walks to its seat), by intent: the thing and the stance. Kept until the sit is answered:
    /// once its walk has ended it is asked once more, and answered however it goes.
    approach: BTreeMap<Id, (Id, Stance)>,
    /// Those walks sent since the world last asked its new walks' places, `(body, intent)`: their places are asked with
    /// the gateway's walks of the same tick (#4974).
    approach_sent: Vec<(Id, Id)>,
    /// Every body's interest set (B11, R4), kept as the bodies move.
    hearing: Hearing,
    /// The utterances started since the world last took them, each with its speaker, its record (hearers resolved
    /// when it started) and the world time it started: the world writes each.
    pub heard: Vec<(Id, Said, Micros)>,
    /// The wind-down (B16, #2751): the one rule by which the world moves a body its agent did not order.
    pub wind: WindDown,
    /// Its records since the world last took them, cause and actor the world; and the never-stuck ladder's (0.133 N1,
    /// [`crate::unstick`]), which the world writes the same way.
    pub wind_log: Vec<Effect>,
    /// What a restart did with each body the log had where it may not stand (E11d, killed during a climb out), or
    /// could not place again where the log had it, by name: `climb-out` or `resume-nearest` (carried on along a clean
    /// way), `resume-seated` (back in the place it was climbing out of), `resume-seated-other` (that place taken:
    /// another free place of its thing), `resume-placed` (standing at its floor's nearest free legal point),
    /// `resume-stood` (logged seated, its seat taken or gone: standing), `resume-lifted` (logged more than 35 mm below
    /// its floor, its ground corrected since: standing on it, #5993), `resume-entry` (standing at the world's entry),
    /// [`RESUME_LET_OUT`] or [`RESUME_BOXED_IN`] (#8470: handed back into a place it cannot rise from, let out along a
    /// straight way out, or held there with none). Each is also an entry on the body ([`crate::unstick::restarted`]).
    pub resumed: Vec<(Id, &'static str)>,
    /// The restart's entries the next step writes: body, how, node, from and to ([`Bodies::restarted_as`]).
    restarts: Vec<Restarted>,
    /// Why a restart left a body as it did, in words its client can show, by body: the refusal of a way out for one it
    /// holds in a place it cannot rise from ([`RESUME_BOXED_IN`], `sim::slots::NO_WAY_OUT`). Written with its entry.
    restart_why: BTreeMap<Id, String>,
    /// The bodies a restart holds on a line of holds while its foot is taken or blocked (#7478), each brought down as
    /// soon as the foot is clear ([`Bodies::down_when_clear`]).
    pub on_holds: BTreeSet<Id>,
    /// The bodies found sunk after the last tick (#5916, [`sim::walk::town::BODY_SUNK`]): each named once when it
    /// becomes so, and counted in health ([`crate::measures::SUNK`]).
    sunk: BTreeSet<Id>,
    /// The bodies placed at their floor's nearest legal point with no clean way on, each with its floor, where the log
    /// had it and its build: [`Bodies::begin`] seats each again or leaves it standing there.
    held_off: Vec<(Id, Id, Vec3, Build)>,
    /// The never-stuck ladder over the bodies' walks (0.133 N1).
    pub unstuck: crate::unstick::Unstuck,
    /// The rule's own move going on each body, by its intent id.
    wind_moves: BTreeMap<Id, Id>,
    /// #5774: each away body the world is lifting out of a standing slot ([`Bodies::stand_away`]), with what it then
    /// steps back from, so it does not stand where the next Soul takes the slot.
    step_back: BTreeMap<Id, StepBack>,
    /// Each member's walk to its place in an activity (0.135 G3), by (activity, body): the walk, and the place it
    /// goes to, whether the walk uses a membership join and the starting distance to that place (µm).
    place_moves: BTreeMap<(Id, Id), (Id, Vec3, bool, i128)>,
    /// Each member off its place after a walk there (#7044: it ended elsewhere, or could not start), by (activity,
    /// body), with that place: it waits where it stands until its activity's other place walks have ended, then walks
    /// again ([`Bodies::take_places`]).
    places_off: BTreeMap<(Id, Id), Vec3>,
    /// Per activity, the last time its members off their places walked again together (#7044): how many they were,
    /// how many such walks in a row have brought nobody onto its place, and when (world time).
    places_again: BTreeMap<Id, (usize, u8, Micros)>,
    /// Each body the rule put to sleep on the ground: the driver holding it lying.
    sleeping: BTreeMap<Id, Driver>,
    /// The things with a seat in each room, by kind (#3178): under the floor each seat is on and each node above its
    /// thing, and under its plain kind and the entry it goes by. A sit by kind looks its room and kind up here
    /// ([`Bodies::seat_by_kind`]), never scans the tree.
    rooms: Rooms,
}

/// [`Bodies::rooms`]: (room, kind) to the things with a seat there.
type Rooms = BTreeMap<(Id, String), BTreeSet<Id>>;

/// Files `thing`, its seat on `floor`, in `rooms` as `tree` holds it ([`Bodies::rooms`]).
fn file(rooms: &mut Rooms, tree: &Tree, thing: Id, floor: Id) {
    let node = |id: Id| tree.node(tree.handle(id)?);
    let Some(n) = node(thing) else {
        return;
    };
    let plain = replica::world_model::plain(n.kind().as_str()).to_owned();
    let entry = import_eden::entry_name(n.kind().as_str(), n.fields());
    let entry = entry.split('@').next().unwrap_or(entry).to_owned();
    let mut room = Some(floor);
    let mut up = n.parent();
    for _ in 0..64 {
        let Some(r) = room else { break };
        for k in [&plain, &entry] {
            rooms.entry((r, k.clone())).or_default().insert(thing);
        }
        room = up;
        up = up.and_then(|u| node(u)?.parent());
    }
}

/// Takes `things` out of every room of `rooms` they are filed in ([`Bodies::refile_seats`]); a room and kind left
/// with no thing is dropped.
fn unfile(rooms: &mut Rooms, things: &BTreeSet<Id>) {
    rooms.retain(|_, filed| {
        filed.retain(|t| !things.contains(t));
        !filed.is_empty()
    });
}

/// Where the log last had each body: its pose, and its stance when that pose is in a seat's slot (K18, #3160;
/// K18c, #3176). What a restart builds its bodies at.
pub type Placed = BTreeMap<Id, (Pose, Option<Stance>)>;

/// Where the log last had each body held in a seat's place away from that place's spot (#7265): moving over from it,
/// or gliding back to it. A restart hands it back to that place ([`Bodies::seat_placed`]).
pub type HeldFrom = BTreeMap<Id, u32>;

/// The bodies whose pose changed since the tick's record last read them, a seated one with its stance, one on a link
/// (a stair, a ladder) with the link and how far along it, in millionths (FOR-FABLE 8), one moving over to another
/// place of its thing, or a seated one away from its place's spot, with the place it is held in (#7265)
/// ([`Bodies::moved`]).
pub type MovedRows = Vec<(Id, Pose, Option<Stance>, Option<(Id, u32)>, Option<u32>)>;

/// About how often a moving body's motion is written while nothing else about it changes (#3799): 200 ms of world
/// time, counted in whole ticks.
pub const KEYFRAME_US: Micros = 200_000;

/// A body's motion as the world last wrote it on its node (#3799): its pose, its velocity and when.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    pose: Pose,
    linear: Vec3,
    at: Micros,
    audience: Audience,
}

impl Shown {
    /// What the tree holds of `body`'s motion: its place in its parent's frame, and its last sample's velocity and time.
    fn of(tree: &Tree, body: Id) -> Option<Shown> {
        let n = tree.node(tree.handle(body)?)?;
        let place = n.place()?;
        let pose = Pose {
            frame: Frame {
                node: n.parent()?,
                slot: n.slot(),
            },
            position: place.position,
            orientation: place.orientation,
            support: place.support,
        };
        let (linear, at) = n
            .moved()
            .map_or((Vec3::ZERO, Micros::MIN), |m| (m.linear, m.at));
        Some(Shown {
            pose,
            linear,
            at,
            audience: n.audience(),
        })
    }
}

/// One body's motion to write this tick (#3799): T4's sample on its node, after a change of parent to `to` when its
/// frame changed (into a seat's slot, out of one, onto another floor).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sample {
    pub audience: Audience,
    pub to: Option<Pose>,
    pub handoff: HandOff,
}

/// Whether the walk turned or changed pace between two velocities: on the ground plane, more than about 7 degrees
/// of heading, or a speed outside three quarters to four thirds of the last.
fn turned(a: Vec3, b: Vec3) -> bool {
    let (ax, az, bx, bz) = (
        i128::from(a.x),
        i128::from(a.z),
        i128::from(b.x),
        i128::from(b.z),
    );
    let (dot, cross) = (ax * bx + az * bz, ax * bz - az * bx);
    let (a2, b2) = (ax * ax + az * az, bx * bx + bz * bz);
    dot <= 0 || cross * cross * 64 > dot * dot || b2 * 16 < a2 * 9 || b2 * 9 > a2 * 16
}

/// A body's row in a tick's part (K18's `answers::BODIES`): `[body, pose]`, or `[body, pose, stance]` in a seat
/// (1 sit, 2 lie, 3 stand in a standing slot, #3598), or `[body, pose, [link, along]]` while it is carried across a
/// link (FOR-FABLE 8: a stair, a ladder): its place on the link's line, the link, and how far along it, in millionths.
pub fn row(body: Id, pose: &Pose, stance: Option<Stance>) -> Value {
    let mut r = vec![body.to_value(), pose.to_value()];
    match stance {
        Some(Stance::Sit) => r.push(Value::Uint(1)),
        Some(Stance::Lie) => r.push(Value::Uint(2)),
        Some(Stance::Stand) => r.push(Value::Uint(3)),
        None => {}
    }
    Value::Array(r)
}

/// A body's row ([`row`]) moving over from place `from` of its seat's slot to another place (#7265): `[body, pose,
/// stance, from]`.
pub fn row_from(body: Id, pose: &Pose, stance: Option<Stance>, from: Option<u32>) -> Value {
    let mut r = row(body, pose, stance);
    if let (Value::Array(r), Some(_), Some(k)) = (&mut r, stance, from) {
        r.push(Value::Uint(u64::from(k)));
    }
    r
}

/// The place a row's body moves over from ([`row_from`]), if it names one.
pub fn read_from(v: &Value) -> Option<u32> {
    let Value::Array(p) = v else { return None };
    let [_, _, Value::Uint(1..=3), Value::Uint(k)] = p.as_slice() else {
        return None;
    };
    u32::try_from(*k).ok()
}

/// A body's row while it is carried across `link`, `along` millionths of the way ([`row`]).
pub fn row_on(body: Id, pose: &Pose, (link, along): (Id, u32)) -> Value {
    Value::Array(vec![
        body.to_value(),
        pose.to_value(),
        Value::Array(vec![link.to_value(), Value::Uint(u64::from(along))]),
    ])
}

/// Whether a row is a body's on a link ([`row_on`]): its third item is a list, read or not.
pub fn on_link(v: &Value) -> bool {
    matches!(v, Value::Array(p) if matches!(p.get(2), Some(Value::Array(_))))
}

/// The link and how far along it a row names, when it is a body's on a link ([`row_on`]).
pub fn read_link(v: &Value) -> Option<(Id, u32)> {
    let Value::Array(p) = v else { return None };
    let [_, _, Value::Array(on)] = p.as_slice() else {
        return None;
    };
    let [link, Value::Uint(along)] = on.as_slice() else {
        return None;
    };
    Some((
        replica::effects::read_id(link).ok()?,
        u32::try_from(*along).ok()?,
    ))
}

/// A row read back: the body, its pose and its stance in a seat.
pub fn read_row(v: &Value) -> Option<(Id, Pose, Option<Stance>)> {
    let Value::Array(p) = v else { return None };
    let (id, pose, rest) = match p.as_slice() {
        [id, pose, rest @ ..] => (id, pose, rest),
        _ => return None,
    };
    let stance = match rest {
        [Value::Uint(1)] | [Value::Uint(1), Value::Uint(_)] => Some(Stance::Sit),
        [Value::Uint(2)] | [Value::Uint(2), Value::Uint(_)] => Some(Stance::Lie),
        [Value::Uint(3)] | [Value::Uint(3), Value::Uint(_)] => Some(Stance::Stand),
        _ => None,
    };
    Some((
        replica::effects::read_id(id).ok()?,
        Pose::from_value(pose).ok()?,
        stance,
    ))
}

fn load(text: &str) -> R<Move> {
    let v = decode(&fixture_bytes(text)?)
        .map_err(|e| Refusal {
            name: "move-unread",
            detail: e.to_string(),
        })?
        .value;
    Move::from_value(&v)
}

impl Bodies {
    /// No bodies yet, over `town`, stepped in ticks of `tick` µs.
    pub fn new(town: Town, tick: Micros) -> R<Bodies> {
        let copy = town.copy().map_err(|e| Refusal {
            name: "planner-town",
            detail: e,
        })?;
        Bodies::with_planner(town, copy, tick)
    }

    /// No bodies yet, over `town`, with `copy` (built by [`Town::copy`]) the planner's town (K18b): a world builds the
    /// copy with its town, before its clock and watchdog start, as a large town takes a while to build.
    pub fn with_planner(mut town: Town, mut copy: Town, tick: Micros) -> R<Bodies> {
        // The spot tables' record is a test's: a served world keeps none (#2803).
        town.spots.forget_record();
        copy.spots.forget_record();
        let planner = Thread::spawn(Planner::new(copy)).map_err(|e| Refusal {
            name: "planner-thread",
            detail: e.to_string(),
        })?;
        Ok(Bodies {
            turning: Arc::default(),
            planner,
            wait: None,
            schedule: BTreeMap::new(),
            late: Vec::new(),
            planned: Planned::default(),
            sent: 0,
            taken: 0,
            order_out: BTreeMap::new(),
            forms_out: BTreeMap::new(),
            reached: BTreeMap::new(),
            waiting: Vec::new(),
            approach: BTreeMap::new(),
            approach_sent: Vec::new(),
            // The controller's input log is a test's: a served world keeps its inputs in its own log (#2803).
            runner: {
                let mut runner = Runner::new(tick);
                runner.controller.forget_log();
                runner
            },
            form_map: Arc::new(town.versions.clone()),
            form_answers: BTreeMap::new(),
            form_questions: BTreeMap::new(),
            town,
            slots: Slots::new(),
            orders: sim::orders::Orders::new(),
            moves: Moves::new(),
            due: DueList::new(),
            mint: Minter::new(Scope([0xb4; 16])),
            sit: load(SIT)?,
            lie: load(LIE)?,
            rise: load(RISE)?,
            live: BTreeMap::new(),
            ended: Vec::new(),
            short: BTreeSet::new(),
            stopped_short: BTreeMap::new(),
            goal_moved: BTreeMap::new(),
            no_spot: BTreeMap::new(),
            held_off_by: BTreeMap::new(),
            walked_again: BTreeMap::new(),
            aimed: BTreeMap::new(),
            closed: Arc::default(),
            thing_moved: BTreeMap::new(),
            took: BTreeMap::new(),
            walked_to: BTreeMap::new(),
            away_of: BTreeMap::new(),
            logged: BTreeMap::new(),
            crossed: BTreeMap::new(),
            shown: BTreeMap::new(),
            motion_starts: BTreeMap::new(),
            hearing: Hearing::new(),
            heard: Vec::new(),
            // A test world shortens the wind-down's clocks (seconds: wander, zombie, leg min, leg max, bound).
            wind: WindDown::new(
                std::env::var("WORLDD_WIND_DOWN")
                    .ok()
                    .and_then(|t| WindDown::knobs_from(&t))
                    .unwrap_or(wind_down::KNOBS),
            ),
            wind_log: Vec::new(),
            resumed: Vec::new(),
            on_holds: BTreeSet::new(),
            restarts: Vec::new(),
            restart_why: BTreeMap::new(),
            sunk: BTreeSet::new(),
            held_off: Vec::new(),
            unstuck: crate::unstick::Unstuck::default(),
            wind_moves: BTreeMap::new(),
            step_back: BTreeMap::new(),
            place_moves: BTreeMap::new(),
            places_off: BTreeMap::new(),
            places_again: BTreeMap::new(),
            sleeping: BTreeMap::new(),
            rooms: BTreeMap::new(),
        })
    }

    pub fn classes(&self) -> BTreeMap<Id, Size> {
        self.runner
            .controller
            .ids()
            .filter_map(|id| {
                let size = self.runner.controller.build(id)?.size;
                (size != Size::Standard).then_some((id, size))
            })
            .collect()
    }

    pub(crate) fn wear_basis(&self, body: Id) -> R<sim::controller::BuildBasis> {
        let basis = self
            .runner
            .controller
            .build_basis(body)
            .ok_or_else(|| refusal("body-unknown", body))?;
        self.runner.controller.check_build(&basis)?;
        if self.runner.running(body)
            || self.live.contains_key(&body)
            || self.orders.open(body).is_some()
            || self.slots.held_by(body).is_some()
        {
            return Err(refusal("body-change-in-use", body));
        }
        Ok(basis)
    }
    pub(crate) fn commit_wear<T>(
        &mut self,
        basis: &sim::controller::BuildBasis,
        build: Build,
        moved: Moved,
        commit: impl FnOnce() -> R<T>,
    ) -> R<T> {
        self.wear_basis(basis.moved.id)?;
        let value = self
            .runner
            .controller
            .commit_build(basis, moved, build, commit)?;
        self.town.set_class(basis.moved.id, build.size);
        self.slots.admit(basis.moved.id, build);
        self.form_map = Arc::new(self.town.versions.clone());
        self.planned.keep_map(&self.form_map);
        // The reach answers already back stay (#6557): each is a straight distance between a body's spot and a
        // place's stand point, which a wear moves for no one, and the wearer's class is read at contact. Dropping
        // them cancelled another body's sit `out-of-reach` at its contact whenever a wear landed during it.
        self.form_answers.clear();
        Ok(value)
    }

    /// Confirms the exact authoritative preparation basis before any replica write.
    pub(crate) fn check_map(
        &self,
        maps: &crate::buildsafe::PreparedMaps,
    ) -> Result<(), replica::edit::Refused> {
        match self.check_map_or_walked(maps)? {
            None => Ok(()),
            Some(_) => Err(replica::edit::Refused {
                op: None,
                name: "edit.body-stale",
                detail: sim::controller::BODY_MOVED.into(),
            }),
        }
    }

    /// As `check_map`, but when every guard holds and an affected body only walked out of its prepared triangle
    /// (B12b), the current bases of exactly the prepared bodies, in order, for a reprepare off the clock.
    pub(crate) fn check_map_or_walked(
        &self,
        maps: &crate::buildsafe::PreparedMaps,
    ) -> Result<Option<Vec<sim::controller::BuildBasis>>, replica::edit::Refused> {
        if !Arc::ptr_eq(&maps.before, &self.form_map) {
            return Err(replica::edit::Refused {
                op: None,
                name: "edit.stale",
                detail: "the prepared map changed".into(),
            });
        }
        let current: BTreeSet<_> = self
            .runner
            .controller
            .bodies()
            .filter_map(|body| self.runner.controller.build_basis(body.id))
            .filter(|b| maps.live.affects(b, self.town.ground))
            .map(|b| b.moved.id)
            .collect();
        let prepared: BTreeSet<_> = maps
            .rebinds
            .iter()
            .map(|target| target.before.moved.id)
            .collect();
        if current != prepared {
            // One of them is in the world no more (#8744), else one came to the edited ground or went from it.
            let left = prepared
                .iter()
                .any(|id| self.runner.controller.build_basis(*id).is_none());
            let said = if left {
                sim::controller::BODY_LEFT
            } else {
                sim::controller::BODY_MOVED
            };
            return Err(replica::edit::Refused {
                op: None,
                name: "edit.body-stale",
                detail: said.into(),
            });
        }
        let certified = self
            .runner
            .controller
            .certify_or_walked(&maps.rebinds)
            .map_err(|r| replica::edit::Refused {
                op: None,
                name: r.name,
                detail: r.detail,
            })?;
        self.town
            .check_install(&maps.live)
            .and_then(|()| {
                self.town
                    .check_landings(&maps.live, &self.runner.controller)
            })
            .map_err(|r| replica::edit::Refused {
                op: None,
                name: r.name,
                detail: r.detail,
            })?;
        match certified {
            sim::controller::Certified::Ready(_) => Ok(None),
            sim::controller::Certified::WalkedOn => maps
                .rebinds
                .iter()
                .map(|t| self.runner.controller.build_basis(t.before.moved.id))
                .collect::<Option<Vec<_>>>()
                .map(Some)
                .ok_or(replica::edit::Refused {
                    op: None,
                    name: "edit.body-stale",
                    detail: sim::controller::BODY_LEFT.into(),
                }),
        }
    }

    /// #8271: [`Self::commit_map`] for a check-only edit: the map basis, the rebinds it would certify and the walkers'
    /// town's own transaction on the prepared map and part, with `check` (the live write's guards, writing nothing)
    /// where the commit's write would be; the town's transaction is then rolled back, whatever `check` answered.
    pub(crate) fn check_commit_map(
        &mut self,
        maps: crate::buildsafe::PreparedMaps,
        check: impl FnOnce() -> Result<(), replica::edit::Refused>,
    ) -> Result<(), replica::edit::Refused> {
        self.check_map(&maps)?;
        self.runner
            .controller
            .certify_rebinds(&maps.rebinds)
            .map_err(|r| replica::edit::Refused {
                op: None,
                name: r.name,
                detail: r.detail,
            })?;
        // The transaction's own refusal, or the check's answer: the town is rolled back on either (`install_then`).
        let mut judged = None;
        let rolled = self.town.install_then(maps.live, &maps.part, || {
            judged = Some(check());
            Err::<(), _>(Refusal {
                name: "edit.check-only",
                detail: String::new(),
            })
        });
        match (judged, rolled) {
            (Some(j), _) => j,
            (None, Err(r)) => Err(replica::edit::Refused {
                op: None,
                name: r.name,
                detail: r.detail,
            }),
            (None, Ok(())) => unreachable!("the check's transaction always rolls back"),
        }
    }

    /// Pairs the town transaction with the existing live edit write. Every input refusal leaves both unchanged.
    pub(crate) fn commit_map(
        &mut self,
        maps: crate::buildsafe::PreparedMaps,
        commit: impl FnOnce() -> Result<sim::edit::Committed, replica::edit::Refused>,
    ) -> Result<sim::edit::Committed, replica::edit::Refused> {
        self.check_map(&maps)?;
        let rebinds = self
            .runner
            .controller
            .certify_rebinds(&maps.rebinds)
            .map_err(|r| replica::edit::Refused {
                op: None,
                name: r.name,
                detail: r.detail,
            })?;
        let mut refused = None;
        let town = &mut self.town;
        let done = self
            .runner
            .controller
            .commit_rebinds(&rebinds, || {
                town.install_then(maps.live, &maps.part, || {
                    commit().map_err(|r| {
                        let error = Refusal {
                            name: r.name,
                            detail: r.detail.clone(),
                        };
                        refused = Some(r);
                        error
                    })
                })
            })
            .map_err(|r| {
                refused.unwrap_or(replica::edit::Refused {
                    op: None,
                    name: r.name,
                    detail: r.detail,
                })
            })?;
        self.planner
            .install(maps.before, maps.worker, Arc::clone(&done.part));
        self.runner.prepared_ground(&rebinds, &self.town);
        self.form_map = maps.after;
        self.planned.keep_map(&self.form_map);
        self.reached.clear();
        self.form_answers.clear();
        Ok(done)
    }

    /// Adds a body of `family`, standing as the mover placed it.
    pub fn add_body(&mut self, family: Family, body: Moved) -> R<()> {
        self.add_body_built(family, body, Build::STANDARD)
    }
    pub fn add_body_built(&mut self, family: Family, body: Moved, build: Build) -> R<()> {
        self.town.surfaces_for(build.size).ok_or_else(|| Refusal {
            name: "body-class-unprepared",
            detail: "no prepared geometry".into(),
        })?;
        let id = body.id;
        self.runner.controller.add_built(family, body, build)?;
        self.wind.add(id, self.runner.now);
        self.town.set_class(body.id, build.size);
        self.slots.admit(id, build);
        Ok(())
    }

    /// Checks that `body` may take `build`, which differs from its admitted one only in height (#7427, a look's;
    /// [`sim::controller::Controller::check_height`]), before the write that records it. A new height is refused
    /// `body-change-in-use` while the body is busy, as a wear is ([`Bodies::wear_basis`]); the same height is not.
    pub(crate) fn check_height(&self, body: Id, build: Build) -> R<()> {
        self.runner.controller.check_height(body, build)?;
        if self.height_changes(body, build) {
            self.wear_basis(body)?;
        }
        Ok(())
    }

    /// Whether `build` is not `body`'s admitted build: a look's write that changes its height.
    pub(crate) fn height_changes(&self, body: Id, build: Build) -> bool {
        self.runner.controller.build(body) != Some(build)
    }

    /// Admits `build`, checked by [`Bodies::check_height`]: the controller's and the seats' standing reach follow it.
    pub(crate) fn admit_height(&mut self, body: Id, build: Build) -> R<()> {
        self.runner.controller.admit_height(body, build)?;
        self.slots.admit(body, build);
        Ok(())
    }

    /// Adds a seat, and its thing to the rooms it is in ([`Bodies::seat_by_kind`]).
    pub fn add_place(&mut self, place: PlaceAt) -> R<()> {
        let (thing, floor) = (place.thing, place.floor);
        self.slots.add(place)?;
        file(&mut self.rooms, &self.town.tree, thing, floor);
        Ok(())
    }

    /// Files the seats a creator's edit installed (`crate::edit_places`), as `tree` (the live tree) holds them, in the
    /// rooms a sit by kind looks up. A thing with no seat is passed over.
    pub fn file_seats(&mut self, tree: &Tree, things: impl IntoIterator<Item = Id>) {
        for t in things {
            if let Some(floor) = self.slots.place(t).map(|p| p.floor) {
                file(&mut self.rooms, tree, t, floor);
            }
        }
    }

    /// Files again the seats ordinary acts moved (`crate::edit_places::follow`, #8385), as `tree` (the live tree) holds
    /// them: each is taken out of the rooms it was filed in where it stood before, then filed in those it is in now,
    /// so a sit by kind finds it in the room it was carried into and no longer in the one it left.
    pub fn refile_seats(&mut self, tree: &Tree, things: &BTreeSet<Id>) {
        unfile(&mut self.rooms, things);
        self.file_seats(tree, things.iter().copied());
    }

    /// Whether `room` holds a seat of `kind` (taken or free; [`Bodies::seat_by_kind`]).
    pub fn has_kind(&self, room: Id, kind: &str) -> bool {
        self.rooms
            .get(&(room, kind.to_owned()))
            .is_some_and(|t| t.iter().any(|t| self.slots.place(*t).is_some()))
    }

    /// The thing a sit by kind takes in `room` (#3178; I5's selector, any free slot of a kind in a node, nearest the
    /// body, ties by id): of the things of `kind` (any, for none) with a seat there that `fits` (its form, as the
    /// caller reads it), the one whose free slot nearest `body` (C19's pick) is nearest, ties by thing. A slot
    /// `taken` names is not free. Bound at commit on the clock thread, one sit at a time, so each of a tick's sits
    /// sees the seats taken before it: one lookup per seat of that kind in the room, no rule run. With it, the square
    /// of that free slot's distance from the body, µm² ([`Bodies::seat_gap`]). `None` when none there is free.
    pub fn seat_by_kind(
        &self,
        room: Id,
        kind: Option<&str>,
        body: Id,
        fits: &dyn Fn(Id) -> bool,
        taken: &dyn Fn(Id, u64) -> bool,
    ) -> Option<(Id, i128)> {
        let c = &self.runner.controller;
        let pose = c.body(body)?.pose;
        let from = (pose.frame.node, pose.position, room == self.town.ground);
        let mut best: Option<(i128, Id)> = None;
        // A thing filed under two kinds (its plain kind and its entry's) is met twice with any kind: the same key.
        let things: Box<dyn Iterator<Item = Id> + '_> = match kind {
            Some(k) => Box::new(self.rooms.get(&(room, k.to_owned()))?.iter().copied()),
            None => Box::new(
                self.rooms
                    .range((room, String::new())..)
                    .take_while(move |((r, _), _)| *r == room)
                    .flat_map(|(_, t)| t.iter().copied()),
            ),
        };
        for t in things {
            let Some(s) = self.slots.free_unless(c, body, t, &|s| taken(t, s)) else {
                continue;
            };
            let Some(gap) = self
                .slots
                .place_in(t, s)
                .and_then(|p| self.seat_gap(from, p))
            else {
                continue;
            };
            let key = (gap, t);
            // `fits` reads the tree and the entries: asked only of a seat nearer than the best so far.
            if best.is_none_or(|b| key < b) && fits(t) {
                best = Some(key);
            }
        }
        best.map(|(gap, t)| (t, gap))
    }

    /// The thing of `kind` with a seat in `room` that `may` (the asker may use it), taken or free, whose seat stands
    /// nearest `body` (ties by thing), with that distance squared, µm² ([`Bodies::seat_gap`]): where a sit by kind
    /// that found none free is told they are.
    pub fn nearest_of_kind(
        &self,
        room: Id,
        kind: &str,
        body: Id,
        may: &dyn Fn(Id) -> bool,
    ) -> Option<(Id, i128)> {
        let pose = self.runner.controller.body(body)?.pose;
        let from = (pose.frame.node, pose.position, room == self.town.ground);
        self.rooms
            .get(&(room, kind.to_owned()))?
            .iter()
            .filter(|t| may(**t))
            .flat_map(|t| {
                self.slots
                    .places_of(*t)
                    .filter_map(move |p| Some((self.seat_gap(from, p)?, *t)))
            })
            .min()
            .map(|(gap, t)| (t, gap))
    }

    /// The square of the distance on the ground plane, µm², from `from` (a body's frame node, its position there, and
    /// whether the sit by kind is asked on the open ground) to seat `p`'s standing point. On the open ground, a seat on
    /// another floor than the body's frame (a hall's floor) is moved into that frame by the poses between
    /// (`xform_to`). Elsewhere (indoors), and where that frame is not above the seat's floor (a seated body's frame is
    /// its seat's thing), its point is read in its own floor's frame, as C19's pick reads it.
    fn seat_gap(&self, from: (Id, Vec3, bool), p: &sim::slots::PlaceAt) -> Option<i128> {
        let mut at = p.stand().ok()?;
        if from.2 && p.floor != from.0 {
            let t = &self.town.tree;
            let moved = t
                .handle(p.floor)
                .zip(t.handle(from.0))
                .and_then(|(f, to)| sim::ground::scene::xform_to(t, f, to).ok())
                .and_then(|x| x.point(at).ok());
            at = moved.unwrap_or(at);
        }
        let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
        Some(d(at.x, from.1.x) + d(at.z, from.1.z))
    }

    /// Where `body` is: the node of its frame (its floor, or the thing whose slot it sits in) and its position there.
    pub fn pose(&self, body: Id) -> Option<(Id, Vec3)> {
        let p = self.runner.controller.body(body)?.pose;
        Some((p.frame.node, p.position))
    }

    /// Adds a body of `family`: where the log last had it standing (`placed`, K18 #3160), else as the mover placed it.
    /// A body that sat is added standing as the mover placed it; [`Bodies::seat_placed`] then seats it.
    pub fn add_body_at(&mut self, family: Family, body: Moved, placed: &Placed) -> R<()> {
        self.add_body_at_built(family, body, placed, Build::STANDARD)
    }
    pub fn add_body_at_built(
        &mut self,
        family: Family,
        body: Moved,
        placed: &Placed,
        build: Build,
    ) -> R<()> {
        let surfaces = self.town.surfaces_for(build.size).ok_or_else(|| Refusal {
            name: "body-class-unprepared",
            detail: "no prepared geometry".into(),
        })?;
        let mut resume = None;
        let mut lifted = None;
        let mut overlaps = None;
        let body = match placed.get(&body.id) {
            Some((p, _)) => match p.support {
                Support::Surface { surface, .. } => match surfaces.get(&surface) {
                    // A body the log had where it may not stand (killed mid-climb out of a seat, E11d) climbs on by
                    // the climb's own rule from where it was (`sim::slots::Resumed`); with no clean way on it is never
                    // carried through a cut: it is placed at its floor's nearest legal point, and [`Bodies::begin`]
                    // seats it again or leaves it standing there, named. One off its floor over no seat (inside a
                    // thing's boxes, #7129) is left where it was, held until its own walk walks it out. Never refused
                    // while its floor holds a point, so one body never stops the others starting.
                    Some(s) => {
                        let r = self.slots.resume(
                            &self.town,
                            s,
                            body.id,
                            p.frame,
                            p.position,
                            p.orientation,
                            build,
                        );
                        let clean = r.to();
                        match r {
                            sim::slots::Resumed::Stood => {}
                            // Below its floor (its ground corrected since, #5993): placed on it at once, named.
                            sim::slots::Resumed::Lifted(_) => lifted = Some((surface, p.position)),
                            // #7129: inside a thing's boxes, over no seat: left where the log had it, named.
                            sim::slots::Resumed::Overlaps => overlaps = Some((surface, p.position)),
                            sim::slots::Resumed::Held => resume = Some((surface, None, r)),
                            _ => resume = clean.map(|to| (surface, Some(to), r)),
                        }
                        if matches!(r, sim::slots::Resumed::Held) {
                            let m = legal_near(
                                &self.town,
                                s,
                                body.id,
                                p.frame,
                                p.position,
                                p.orientation,
                                build,
                            )?;
                            self.free_near(s, m, build)
                        } else {
                            let mut m = sim::slots::placed_off(
                                s,
                                body.id,
                                p.frame,
                                p.position,
                                p.orientation,
                                build,
                            )?;
                            // Carried on from where the log had it, its height included (#5695).
                            if clean.is_some() {
                                m.pose.position.y = p.position.y;
                            }
                            m
                        }
                    }
                    None => {
                        return Err(Refusal {
                            name: "no-surface",
                            detail: "recorded support is unavailable".into(),
                        });
                    }
                },
                _ => body,
            },
            None => body,
        };
        // A body placed away from where the log had it is logged as the log had it, so its next row heals the log.
        let id = body.id;
        let logged = match (&resume, placed.get(&id)) {
            (Some((_, None, _)), Some((p, _))) => *p,
            (_, Some((p, _))) if lifted.is_some() => *p,
            _ => body.pose,
        };
        self.logged.insert(id, logged);
        self.add_body_built(family.clone(), body, build)?;
        let from = logged.position;
        // Lifted onto its corrected ground (#5993): named, with the height the log had and the one it stands at.
        if let Some((floor, was)) = lifted
            && let Some(b) = self.runner.controller.body(id)
        {
            let to = b.pose.position;
            self.restarted_as(id, "resume-lifted", floor, was, to);
        }
        // Found inside a thing's boxes (#7129): never moved to resolve the overlap, said where it stands.
        // Held off the ground: its own next walk first walks it out, at walking speed (the ladder's last rung).
        if let Some((floor, at)) = overlaps {
            self.restarted_as(id, sim::slots::Resumed::Overlaps.name(), floor, at, at);
            self.runner.off_ground.insert(id);
            self.runner
                .fields
                .entry(id)
                .or_default()
                .insert(replica::host::F_HELD, replica::encode::Value::Uint(1));
            self.unstuck.found.insert(id);
        }
        match resume {
            // Carried no faster up or down than a walk climbs (#5695): a body killed high on a step down from a raised
            // standing slot comes down at the step's own pace, never dropped.
            Some((floor, Some(to), r)) => {
                match self
                    .runner
                    .controller
                    .carry(id, sim::slots::step_down_track(floor, from, from, to))
                {
                    Ok(()) => self.restarted_as(id, r.name(), floor, from, to),
                    // Not carried after all: never left where it may not stand. Placed at its floor's nearest free
                    // legal point, as with no clean way on; with none, taken out again and refused, so the restart
                    // places it by its last resort ([`Bodies::add_body_at_entry`]).
                    Err(e) => {
                        let near = self
                            .runner
                            .controller
                            .body(id)
                            .map(|b| b.pose)
                            .and_then(|p| {
                                let s = self.town.surfaces_for(build.size)?.get(&floor)?;
                                let m = legal_near(
                                    &self.town,
                                    s,
                                    id,
                                    p.frame,
                                    p.position,
                                    p.orientation,
                                    build,
                                )
                                .ok()?;
                                Some(self.free_near(s, m, build))
                            });
                        self.runner.controller.remove(id);
                        let Some(m) = near else {
                            self.logged.remove(&id);
                            self.crossed.remove(&id);
                            return Err(e);
                        };
                        self.add_body_built(family, m, build)?;
                        self.held_off.push((id, floor, from, build));
                    }
                }
            }
            Some((floor, None, _)) => self.held_off.push((id, floor, from, build)),
            None => {}
        }
        Ok(())
    }

    /// Restart (E11d), with world time `now`: each body [`Bodies::add_body_at_built`] placed at its floor's nearest
    /// legal point, having no clean way on from where the log had it, is seated again in the place it was climbing
    /// out of. A climb starts at its place and goes straight away from it, so that is the place of the things the body
    /// was over nearest where the log had it (ties by thing, slot, place); held there by the place's own position
    /// (`restore`'s `was`), else, taken, another free place of that thing, named. Its next rise climbs out or is
    /// refused by name. A place that moves with its cabin (N14) is never taken while the cabin is away from its own
    /// stop: the body would ride off with it. With none free the body stands where it was placed, `resume-placed`,
    /// and its next walk is answered from there.
    fn reseat_held(&mut self, now: Micros) {
        for (id, floor, at, build) in std::mem::take(&mut self.held_off) {
            if self.runner.controller.body(id).is_none() {
                continue;
            }
            let d = |p: Vec3| i128::from(p.x - at.x).pow(2) + i128::from(p.z - at.z).pow(2);
            let mut left: Vec<(i128, Id, u64, u32, Vec3)> = Vec::new();
            for thing in self.slots.over(floor, at, build) {
                for pl in self.slots.places_of(thing) {
                    for k in 0..pl.most() {
                        let spot = pl.spot(k);
                        let Ok(off) = pl.facing.rotate(Vec3::new(spot.x, 0, spot.z)) else {
                            continue;
                        };
                        let w = Vec3::new(pl.point.x + off.x, 0, pl.point.z + off.z);
                        left.push((d(w), thing, pl.place.slot, k, spot));
                    }
                }
            }
            left.sort_by_key(|&(d, thing, slot, k, _)| (d, thing, slot, k));
            let seated = left.first().copied().and_then(|(_, thing, slot, k, spot)| {
                let slots = std::iter::once(slot).chain(
                    self.slots
                        .places_of(thing)
                        .map(|p| p.place.slot)
                        .filter(|s| *s != slot)
                        .collect::<Vec<_>>(),
                );
                for s in slots {
                    if !self.slots.at_own_stop(thing, s, now) {
                        continue;
                    }
                    if self
                        .slots
                        .restore(
                            &mut self.runner.controller,
                            id,
                            (thing, Some(s)),
                            Some(spot),
                            None,
                            sim::controller::Stance::Sit,
                            now,
                        )
                        .is_ok()
                    {
                        let same = self.slots.spot_of(id) == Some((thing, slot, k));
                        return Some((
                            thing,
                            if same {
                                "resume-seated"
                            } else {
                                "resume-seated-other"
                            },
                        ));
                    }
                }
                None
            });
            let Some(to) = self.runner.controller.body(id).map(|b| b.pose.position) else {
                continue;
            };
            match seated {
                Some((thing, how)) => self.restarted_as(id, how, thing, at, to),
                None => self.restarted_as(id, "resume-placed", floor, at, to),
            }
        }
    }

    /// The invariant that no body stands below what it stands on (#5916): every body the mover holds, against the
    /// town's ground ([`Town::sunk`]). One newly sunk is named on the world's error output, by
    /// [`sim::walk::town::BODY_SUNK`]; the count is the world's health (`sunk`). Nothing is moved: a sunk body is a
    /// fault to explain, not to hide.
    fn sunk_after_tick(&mut self) {
        let now: BTreeSet<Id> = self
            .runner
            .controller
            .bodies()
            .filter_map(|b| {
                let below = self.town.sunk(b)?;
                if !self.sunk.contains(&b.id) {
                    eprintln!(
                        "worldd: {}: {} at ({}, {}, {}) µm, {below} µm below what it stands on",
                        sim::walk::town::BODY_SUNK,
                        replica::world_model::show(b.id),
                        b.pose.position.x,
                        b.pose.position.y,
                        b.pose.position.z
                    );
                }
                Some(b.id)
            })
            .collect();
        let began = now.difference(&self.sunk).count() as u64;
        crate::measures::SUNK.saw(now.len() as u64, began);
        self.sunk = now;
    }

    /// What a restart did with `body`, by name `how` (`resumed`), and the entry on it the next tick writes: on `node`,
    /// from where the log had it to where it is placed or carried.
    fn restarted_as(&mut self, body: Id, how: &'static str, node: Id, from: Vec3, to: Vec3) {
        eprintln!(
            "worldd: restart: {} {how}: from ({}, {}, {}) to ({}, {}, {}) µm",
            replica::world_model::show(body),
            from.x,
            from.y,
            from.z,
            to.x,
            to.y,
            to.z
        );
        self.resumed.push((body, how));
        self.restarts.push((body, how, node, from, to, None));
    }

    /// `moved`, a body a restart places on `floor` (not yet added), moved to the nearest point of that floor at least
    /// its least distance from the widest body standing near enough to matter (`Size::apart_mm`, each body by its own
    /// class, #6376; `sim::slots::clear_spot`, within [`RESTART_SEARCH`]), so two bodies placed at one nearest point
    /// never stand in each other; left where it is when it is already that far from each body there by the pair's own
    /// sum, or no such point is near.
    fn free_near(&self, floor: &sim::mover::Surface, moved: Moved, build: Build) -> Moved {
        let p = moved.pose;
        let c = &self.runner.controller;
        let there: Vec<([i64; 2], Size)> = c
            .bodies()
            .filter(|b| b.id != moved.id && b.pose.frame == p.frame)
            .map(|b| {
                let size = c.build(b.id).map_or(Size::Standard, |x| x.size);
                ([b.pose.position.x, b.pose.position.z], size)
            })
            .collect();
        let clear = |(q, other): &([i64; 2], Size)| {
            let (dx, dz) = (
                i128::from(q[0] - p.position.x),
                i128::from(q[1] - p.position.z),
            );
            dx * dx + dz * dz >= i128::from(build.size.apart_mm(*other) * 1000).pow(2)
        };
        if there.iter().all(clear) {
            return moved;
        }
        // The widest only among bodies a point of the search could come within their pair's distance of: one far off
        // on the same floor never widens the room a crowd here must find.
        let apart = there
            .iter()
            .map(|&(q, other)| (q, build.size.apart_mm(other) * 1000))
            .filter(|&(q, apart)| {
                let (dx, dz) = (
                    i128::from(q[0] - p.position.x),
                    i128::from(q[1] - p.position.z),
                );
                dx * dx + dz * dz <= i128::from(RESTART_SEARCH + apart).pow(2)
            })
            .map(|(_, apart)| apart)
            .max()
            .unwrap_or(0);
        let taken: Vec<[i64; 2]> = there.into_iter().map(|(q, _)| q).collect();
        // Never into ground sealed off from the main ground: the nearest clear point that is not.
        let open = |q: [i64; 2]| {
            let at = Vec3::new(q[0], p.position.y, q[1]);
            !sim::mover::Floors::sealed(&self.town, p.frame.node, at, build)
        };
        sim::slots::clear_spot_where(
            floor,
            [p.position.x, p.position.z],
            &taken,
            apart,
            100_000,
            RESTART_SEARCH,
            &open,
        )
        .and_then(|q| {
            floor
                .place_built(
                    moved.id,
                    p.frame,
                    Vec3::new(q[0], 0, q[1]),
                    p.orientation,
                    build,
                )
                .ok()
        })
        .unwrap_or(moved)
    }

    /// A restart's last resort for a body it cannot place again on its own ground (its floor or seat gone, no legal
    /// point on that floor, its support one no body stands on again): placed at the world's `entry`, where Souls are
    /// born, else at the ground's nearest legal point to it, named `resume-entry`, from where the log had it
    /// (`logged`). Refused only when the ground holds no point for its build.
    pub fn add_body_at_entry(
        &mut self,
        family: Family,
        id: Id,
        build: Build,
        entry: Vec3,
        logged: &Pose,
    ) -> R<()> {
        let ground = self.town.ground;
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let s = self
            .town
            .surfaces_for(build.size)
            .and_then(|s| s.get(&ground))
            .ok_or_else(|| Refusal {
                name: "no-surface",
                detail: "the ground for its build".into(),
            })?;
        let moved = legal_near(&self.town, s, id, frame, entry, logged.orientation, build)?;
        let moved = self.free_near(s, moved, build);
        let to = moved.pose.position;
        self.logged.insert(id, *logged);
        self.add_body_built(family, moved, build)?;
        self.restarted_as(id, "resume-entry", ground, logged.position, to);
        Ok(())
    }

    /// Restart, after the seats are added (K18c, #3176): each body the log last had in a seat's slot is handed back
    /// into that slot (its pose's frame names the thing and the slot, C19) from where it was added, at body time `at`,
    /// and its seat is held again. A seat gone or taken leaves it
    /// standing, named in the result.
    pub fn seat_placed(
        &mut self,
        placed: &Placed,
        held: &HeldFrom,
        at: Micros,
    ) -> Vec<(Id, Refusal)> {
        let mut out = Vec::new();
        for (&body, (pose, stance)) in placed {
            if pose.support != Support::Slot || self.runner.controller.body(body).is_none() {
                continue;
            }
            let r = self.slots.restore(
                &mut self.runner.controller,
                body,
                (pose.frame.node, pose.frame.slot),
                Some(pose.position),
                held.get(&body).copied(),
                stance.unwrap_or(Stance::Sit),
                at,
            );
            match r {
                Ok(held) => {
                    if let Some(b) = self.runner.controller.body(body) {
                        self.logged.insert(body, b.pose);
                    }
                    // Held where the log had it, off its place's spot, its way back taken (#7265): named on the body.
                    if let Some(why) = held {
                        self.restarted_as(
                            body,
                            why.name,
                            pose.frame.node,
                            pose.position,
                            pose.position,
                        );
                    }
                    self.let_out_restored(body, pose, at);
                }
                // Its seat gone or taken: it stands where it was added, its seat's stand point or the nearest legal
                // point to it (`serve`'s `recorded_body`), named `resume-stood` on the body. Logged as the log had it
                // (seated), so its next row heals the log.
                Err(e) => {
                    if let Some(b) = self.runner.controller.body(body).map(|b| b.pose) {
                        self.logged.insert(body, *pose);
                        self.restarted_as(
                            body,
                            "resume-stood",
                            b.frame.node,
                            pose.position,
                            b.position,
                        );
                    }
                    out.push((body, e));
                }
            }
        }
        out
    }

    /// #8470: `body`, just handed back into its place from the log (`logged`), where its rise cannot let it out (an
    /// older build's hand-in, which none admits now, #8451): let out along a straight way out to its floor, carried
    /// there, named [`RESUME_LET_OUT`]; with none, held there and named [`RESUME_BOXED_IN`], its refusal in words on
    /// its entry and on the world's error output. Never left to be handed back the same way on every start unsaid.
    /// Logged as the log had it while carried, so a restart before it lands hands it back and lets it out again.
    fn let_out_restored(&mut self, body: Id, logged: &Pose, at: Micros) {
        let c = &self.runner.controller;
        let size = c.build(body).map_or(Size::Standard, |b| b.size);
        let others: Vec<([i64; 2], i64)> = c
            .bodies()
            .filter(|o| o.id != body && o.pose.frame.slot.is_none())
            .map(|o| {
                let other = c.build(o.id).map_or(Size::Standard, |b| b.size);
                (
                    [o.pose.position.x, o.pose.position.z],
                    size.apart_mm(other) * 1000,
                )
            })
            .collect();
        let taken = |p: Vec3| {
            others.iter().any(|(q, r)| {
                let (dx, dz) = (i128::from(q[0] - p.x), i128::from(q[1] - p.z));
                dx * dx + dz * dz < i128::from(*r) * i128::from(*r)
            })
        };
        let out =
            self.slots
                .let_out_restored(&mut self.runner.controller, &self.town, body, &taken, at);
        let Some(b) = self.runner.controller.body(body).map(|b| b.pose) else {
            return;
        };
        match out {
            Ok(sim::slots::LetOut::Rises) => {}
            Ok(sim::slots::LetOut::SetDown(to)) => {
                self.logged.insert(body, *logged);
                self.restarted_as(body, RESUME_LET_OUT, b.frame.node, b.position, to);
            }
            Ok(sim::slots::LetOut::Held(r)) | Err(r) => {
                eprintln!(
                    "worldd: restart: {} held in a place it cannot rise from: {}: {}",
                    replica::world_model::show(body),
                    r.name,
                    r.detail
                );
                self.restart_why
                    .insert(body, format!("{}: {}", r.name, r.detail));
                self.restarted_as(body, RESUME_BOXED_IN, b.frame.node, b.position, b.position);
            }
        }
    }

    /// Every body the controller holds, in id order: those it steps and those resting in a seat's slot (which it keeps
    /// apart), a rising one included, each with its stance when in a slot.
    fn every(&self) -> Placed {
        let c = &self.runner.controller;
        c.ids()
            .filter_map(|id| {
                let b = c.body(id)?;
                // A body carried across a link follows the link's line in the frame of the floor it set out from,
                // past that floor's edge: it is kept where it last stood until it lands, so a restart never finds it
                // off its ground. The world's own carries (a step aside, a walk-out) stay on their ground and are
                // written as they go.
                let pose = match self.logged.get(&id) {
                    Some(p) if c.carrying(id).is_some() => *p,
                    _ => b.pose,
                };
                let stance = match pose.support {
                    Support::Slot => self.slots.stance(id),
                    _ => self.sleeping.contains_key(&id).then_some(Stance::Lie),
                };
                Some((id, (pose, stance)))
            })
            .collect()
    }

    /// Where each body is now, a seated one with its stance: what a checkpoint carries (K18c, #3176).
    /// No body moving for an intent or for the wind-down, and no sit or rise waiting for its reach (O2).
    pub fn still(&self) -> bool {
        self.live.is_empty()
            && self.wind_moves.is_empty()
            && self.waiting.is_empty()
            && self.step_back.is_empty()
    }

    /// The earliest due time of the bodies (O2): a move's phase timers and the wind-down's next step.
    pub fn next_due(&self) -> Option<Micros> {
        [self.due.next_due(), self.wind.next()]
            .into_iter()
            .flatten()
            .min()
    }

    pub fn placed(&self) -> Placed {
        self.every()
    }

    /// The bodies whose pose changed since the last call, in id order, a body in a seat's slot with its stance: what
    /// the tick's record keeps of them (K18), so a restart stands each where it last stood or seats it again.
    /// Each body moving over from one place of its thing to another and the place it moves from (#7265), as a
    /// checkpoint keeps them beside [`Bodies::placed`].
    pub fn held_from(&self) -> HeldFrom {
        let c = &self.runner.controller;
        c.ids()
            .filter_map(|id| Some((id, self.slots.held_off_spot(id, c.body(id)?.pose.position)?)))
            .collect()
    }

    pub fn moved(&mut self) -> MovedRows {
        self.moved_and_poses().0
    }

    /// [`Bodies::moved`] and [`Bodies::poses`] from one pass over the bodies: the tick's record reads both. The poses
    /// are those `poses` gives after `moved` (a carried body's is where it was last logged, which `moved` keeps).
    pub fn moved_and_poses(&mut self) -> (MovedRows, Vec<(Id, Pose)>) {
        let every = self.every();
        let mut out = Vec::new();
        let mut poses = Vec::with_capacity(every.len());
        let c = &self.runner.controller;
        for (id, (pose, stance)) in every {
            poses.push((id, pose));
            if !matches!(pose.support, Support::Surface { .. } | Support::Slot) {
                continue;
            }
            // FOR-FABLE 8: a body carried across a link (a stair, a ladder) writes its place on the link's line every
            // tick it moves, with the link and how far along it, as a walk writes its own; `logged` keeps where it
            // last stood, so a restart (which reads no row on a link) stands it there.
            if let Some(on) = c.crossing(id)
                && let Some(now) = c.body(id).map(|b| b.pose)
            {
                if self.crossed.get(&id) != Some(&now) {
                    self.crossed.insert(id, now);
                    out.push((id, now, None, Some(on), None));
                }
                continue;
            }
            if self.crossed.remove(&id).is_some() || self.logged.get(&id) != Some(&pose) {
                self.logged.insert(id, pose);
                out.push((
                    id,
                    pose,
                    stance,
                    None,
                    self.slots.held_off_spot(id, pose.position),
                ));
            }
        }
        (out, poses)
    }

    /// The bodies' motion to write on their nodes at this tick's end (#3799), in id order: a sample at each hand-off
    /// (a start, a stop, a turn or change of pace, a change of frame or support, a still body set somewhere new), and
    /// one at least every [`KEYFRAME_US`] of world time, in whole ticks, while a body moves. A still or seated body
    /// writes nothing. Each is compared with what its node last had from here, read from `tree` when not kept (a
    /// first tick, a restart), so a restart decides as the run it continues. A sample the world could not write is
    /// still kept as written, so it is not tried again each tick. Pose and velocity only: no intent, target
    /// or route. A body with no node in `tree` is left out.
    pub fn motion(&mut self, tree: &Tree) -> Vec<Sample> {
        let (at, tick) = (self.runner.now, self.runner.tick.max(1));
        let every = (KEYFRAME_US + tick - 1) / tick * tick;
        let c = &self.runner.controller;
        let mut starts = std::mem::take(&mut self.motion_starts);
        let mut ids: Vec<Id> = c.ids().collect();
        ids.sort_unstable();
        let mut out = Vec::new();
        for id in ids {
            let Some(b) = c.body(id) else { continue };
            let in_slot = b.pose.support == Support::Slot;
            if !in_slot && !matches!(b.pose.support, Support::Surface { .. }) {
                continue;
            }
            let Some(was) = self.shown.get(&id).copied().or_else(|| Shown::of(tree, id)) else {
                continue;
            };
            let linear = if in_slot { Vec3::ZERO } else { b.linear };
            let (moving, moved) = (linear != Vec3::ZERO, was.linear != Vec3::ZERO);
            let frame = b.pose.frame != was.pose.frame;
            let handoff = frame
                || b.pose.support != was.pose.support
                || moving != moved
                || (moving && turned(was.linear, linear))
                || (!moving && b.pose != was.pose);
            let keyframe = moving && at.saturating_sub(was.at) >= every;
            let starts: Vec<_> = starts
                .remove(&id)
                .unwrap_or_default()
                .into_iter()
                .filter(|(t, p)| {
                    *t > was.at
                        && *t < at
                        && p.frame == was.pose.frame
                        && p.frame == b.pose.frame
                        && p.support == was.pose.support
                        && p.support == b.pose.support
                })
                .collect();
            if !(handoff || keyframe || !starts.is_empty()) {
                continue;
            }
            let owner = |s: Support| {
                if s == Support::Slot {
                    Owner::Slot
                } else {
                    Owner::Mover
                }
            };
            // The resting endpoint precedes the advanced pose, using its own observed clock. It is not a
            // keyframe and does not change the cadence measured from the final sample below.
            for (at, pose) in starts {
                out.push(Sample {
                    audience: was.audience,
                    to: None,
                    handoff: HandOff {
                        node: id,
                        at,
                        from: Owner::Mover,
                        to: Owner::Mover,
                        pose,
                        linear: Vec3::ZERO,
                        angular: Vec3::ZERO,
                    },
                });
            }
            self.shown.insert(
                id,
                Shown {
                    pose: b.pose,
                    linear,
                    at,
                    audience: was.audience,
                },
            );
            out.push(Sample {
                audience: was.audience,
                to: frame.then_some(b.pose),
                handoff: HandOff {
                    node: id,
                    at,
                    from: owner(was.pose.support),
                    to: owner(b.pose.support),
                    pose: b.pose,
                    linear,
                    angular: Vec3::ZERO,
                },
            });
        }
        out
    }

    /// Every body's pose as the controller holds it, in id order, a seated one's included (K18c), one crossing a link
    /// where it last stood ([`Bodies::placed`]): part of the zone's state hash, so a restart's state equals the last
    /// record's.
    pub fn poses(&self) -> Vec<(Id, Pose)> {
        self.every()
            .into_iter()
            .map(|(id, (p, _))| (id, p))
            .collect()
    }

    /// Body time starts at world time `now`.
    pub fn begin(&mut self, now: Micros) {
        self.runner.now = now;
        self.reseat_held(now);
        self.down_the_holds(now);
    }

    /// Restart (#7373), with world time `now`: each body the restart carries on from where the log had it that is on a
    /// place's line of holds (killed part-way up or down it) is carried down the holds below it to the foot instead,
    /// never straight down through the thing, and its restart entry carries the line and each limb's contact on the
    /// way (`resume-holds`), so the page draws it on the holds. Here, not as each body is added, since a start adds
    /// the places and their lines after the bodies.
    fn down_the_holds(&mut self, now: Micros) {
        for r in &mut self.restarts {
            let (body, how, node, _, to, holds) = r;
            if !self.runner.controller.carried(*body) {
                continue;
            }
            let named = match self.slots.resume_on_holds(
                &mut self.runner.controller,
                &self.town,
                *body,
                now,
            ) {
                Some(Ok(sim::slots::OnHolds::Down(line, land))) => {
                    *node = land.on;
                    *to = land.position;
                    *holds = Some(line);
                    RESUME_HOLDS
                }
                // #7478: its foot taken or blocked: held on the lowest hold, by name, until it is clear.
                Some(Ok(sim::slots::OnHolds::Waits(line, on, why))) => {
                    *to = on;
                    *holds = Some(line);
                    self.on_holds.insert(*body);
                    why
                }
                Some(Err(e)) => {
                    eprintln!(
                        "worldd: restart: {} on a line of holds, carried on as it was: {}",
                        replica::world_model::show(*body),
                        e.name
                    );
                    continue;
                }
                None => continue,
            };
            eprintln!(
                "worldd: restart: {} is on a line of holds: {named}",
                replica::world_model::show(*body)
            );
            *how = named;
            if let Some(said) = self.resumed.iter_mut().rev().find(|(b, _)| b == body) {
                said.1 = named;
            }
        }
    }

    /// Each body a restart holds on a line of holds (#7478) whose foot is clear at `now` is carried down the holds to
    /// it, and says so with the line and its contacts (`resume-holds`, written with the next step's entries).
    fn down_when_clear(&mut self, now: Micros) {
        for body in self.on_holds.clone() {
            let c = &self.runner.controller;
            // Gone, or moved off the hold some other way since: no longer the restart's to bring down.
            if c.body(body).is_none() || !self.slots.held_on_line(c, body) {
                self.on_holds.remove(&body);
                continue;
            }
            if !self.slots.foot_clear(c, &self.town, body) {
                continue;
            }
            let Some(from) = c.body(body).map(|b| b.pose.position) else {
                continue;
            };
            self.on_holds.remove(&body);
            match self
                .slots
                .resume_on_holds(&mut self.runner.controller, &self.town, body, now)
            {
                Some(Ok(sim::slots::OnHolds::Down(line, land))) => {
                    self.restarts.push((
                        body,
                        RESUME_HOLDS,
                        land.on,
                        from,
                        land.position,
                        Some(line),
                    ));
                }
                Some(Ok(sim::slots::OnHolds::Waits(..))) => {
                    self.on_holds.insert(body);
                }
                Some(Err(e)) => eprintln!(
                    "worldd: {} held on a line of holds, not brought down: {}",
                    replica::world_model::show(body),
                    e.name
                ),
                None => {}
            }
        }
    }

    /// Ask each candidate slot with its own identity. Both contacts use the stand point across x/z (C17/C19),
    /// never seat height or another slot's geometry. Availability remains authoritative at commit.
    fn reach_of(&self, pairs: Vec<(Id, Id, Id)>) -> Vec<ReachQuestion> {
        let c = &self.runner.controller;
        let mut questions = Vec::new();
        for (body, thing, order) in pairs {
            let Some(p) = c.body(body).map(|b| b.pose) else {
                continue;
            };
            let at = match (p.support, self.slots.held_place(body)) {
                (Support::Slot, Some(s)) => match s.stand() {
                    Ok(p) => p,
                    Err(_) => continue,
                },
                // A body the world glides onto its seat is measured from where it stood (P4d).
                _ => self.slots.sit_from(body).unwrap_or(p.position),
            };
            for s in self.slots.places_of(thing) {
                let Ok(stand) = s.stand() else { continue };
                let stand = Vec3::new(stand.x, 0, stand.z);
                questions.push(ReachQuestion {
                    body,
                    at: Vec3::new(at.x, 0, at.z),
                    thing,
                    slot: s.place.slot,
                    order,
                    points: [stand, stand],
                });
            }
        }
        questions
    }

    /// Route searches the planner ran so far, off the clock (K18b).
    pub fn searched(&self) -> u64 {
        self.planner.searched
    }

    /// Body times and batch counts where a free-running clock took fewer of the planner's batches than were out, since
    /// the last call: the recorder's `Planned` inputs (K18b).
    pub fn late(&mut self) -> Vec<(Micros, u64)> {
        std::mem::take(&mut self.late)
    }

    /// Hands a batch to the planner, counted (S8).
    fn send(&mut self, w: Wants) {
        let before = self.planner.pending();
        self.planner.send(w);
        self.sent += (self.planner.pending() - before) as u64;
    }

    /// The planner's answers taken for the next tick: those [`Bodies::schedule`] names for this body tick, else every
    /// batch out, waiting at most [`Bodies::wait`] for each; a shortfall is kept for the recorder.
    fn take(&mut self) {
        let at = self.runner.now;
        let before = self.planner.pending();
        let mut p = match self.schedule.remove(&at) {
            Some(n) => self
                .planner
                .take_n(usize::try_from(n).unwrap_or(usize::MAX)),
            None => {
                let out = self.planner.pending();
                let p = self.planner.take(self.wait);
                let left = self.planner.pending();
                if left > 0 {
                    self.late.push((at, (out - left) as u64));
                }
                p
            }
        };
        self.taken += (before - self.planner.pending()) as u64;
        // A previous map's route, line, reach or form result cannot enter any current cache.
        p.keep_map(&self.form_map);
        // A replaced move's in-flight answer cannot be used by a newer order on the same body/fixture/slot.
        p.reach.retain(|(body, thing, slot, order), _| {
            self.waiting
                .iter()
                .any(|w| w.body == *body && w.place == Some(*thing) && w.id == *order)
                || (self
                    .live
                    .get(body)
                    .is_some_and(|(id, l)| id == order && matches!(l, Live::Place(_)))
                    && self
                        .slots
                        .held_place(*body)
                        .is_some_and(|p| p.thing == *thing && p.place.slot == *slot))
        });
        self.reached.extend(p.reach.iter().map(|(k, v)| (*k, *v)));
        for (key, answer) in std::mem::take(&mut p.forms) {
            if self
                .form_answers
                .get(&key)
                .is_none_or(|old| old.generation <= answer.generation)
            {
                self.form_answers.insert(key, answer);
            }
        }
        self.planned.merge(p);
    }

    /// A walk still going, or a sit or a rise still waiting for its reach, for an earlier intent gives way to a new
    /// move: it ends `claim-taken`.
    fn replace(&mut self, body: Id) {
        if let Some(k) = self.waiting.iter().position(|w| w.body == body) {
            let w = self.waiting.remove(k);
            self.approach.remove(&w.id);
            self.ended.push((w.id, Err("claim-taken".into())));
        }
        if let Some(&(old, Live::Walk)) = self.live.get(&body) {
            self.runner.end_order(body);
            self.live.remove(&body);
            self.walked_to.remove(&old);
            self.approach.remove(&old);
            self.ended.push((old, Err("claim-taken".into())));
        }
    }

    /// A walk to point `p` of the open ground (FOR-FABLE 14, `walk x,z`): to the ground a body may stand on at that
    /// point on the plan, the open ground's or a floor's, whichever is nearest the walker's own level (a Soul on a
    /// frame's standing place sent to a point 2 m from its foot climbs down; one on a deck sent to a point on it stays
    /// up). A point in a doorway's or a stair's clearance is walked to as before (#5254: moved out to a walker's
    /// clearance, ended `walk.goal-moved`), and so is one with no ground under it within a walker's goal tolerance
    /// of ground a body stands on ([`STOPPED_SHORT_MM`]), on that ground's level (#5596: a raised floor's, not the
    /// open ground cut out under it); farther, it is refused `walk.no-ground-there`, naming the
    /// nearest point the walker may stand on and reach on the spot tables' rings out to 7 m (map lookups only).
    fn ground_point(&mut self, body: Id, p: Vec3) -> R<Target> {
        let ground = self.town.ground;
        let Some(b) = self.runner.controller.body(body).cloned() else {
            return Ok(Target::new(ground, p));
        };
        // A point in a passage's clearance on the open ground (#5254) as before: the spot tables move it out. One on
        // a floor above the ground goes to that floor (the top of a frame's ladder is in the ladder's clearance).
        let passage = self.town.passage_at(ground, p).is_some();
        let view = self.town.view_for(body)?;
        match view.level_under(&b, p) {
            Some((node, at)) if node != ground || !passage => return Ok(Target::new(node, at)),
            _ if passage => return Ok(Target::new(ground, p)),
            _ => {}
        }
        // Ground within a walker's goal tolerance: the level it is on, the point in its frame (#5596: a point in the
        // clearance of a raised floor's wall is walked to on that floor, not on the open ground beside the building).
        let near = i64::try_from(STOPPED_SHORT_MM).unwrap_or(0) * 1000;
        if let Some((node, at)) = view.level_near(&b, p, near) {
            return Ok(Target::new(node, at));
        }
        let (pitch, far) = (sim::spots::PITCH, sim::spots::PITCH * sim::spots::RINGS);
        let nearest = match view.standable_near(&b, p, pitch, far) {
            Some(s) => format!(
                "the nearest point to stand on: x={} z={} mm; next: act walk:{},{}",
                s.x / 1000,
                s.z / 1000,
                (s.x / 1000) as f64 / 1000.0,
                (s.z / 1000) as f64 / 1000.0
            ),
            None => format!(
                "no point to stand on within {} m of it; next: look, then walk to something it lists",
                far / 1_000_000
            ),
        };
        Err(Refusal {
            name: "walk.no-ground-there",
            detail: format!(
                "no ground to stand on at x={} z={} mm; {nearest}",
                p.x / 1000,
                p.z / 1000
            ),
        })
    }

    /// Where a walk to `node` goes: `point` in its frame; with none, the stand point of `node`'s seat; else a free
    /// standing spot in `node` (C14): its middle by E2's shared library (`replica::select`, a client's answer at the
    /// same version), for N9's table to grant the nearest free legal standing spot to, the same every run.
    ///
    /// #8513: where a thing is comes from `world` ([`Bodies::thing_now`]), never from the walking map's own tree; where
    /// a body may stand near it is still the map's, asked of the planner for the target this returns. A thing out of
    /// sight in a closed container is refused as a node the asker's copy does not have; one in a hand is walked to as
    /// its holder is; a place taken back while its thing is carried is never the goal.
    fn goal(
        &mut self,
        world: Option<&World<'_>>,
        body: Id,
        node: Id,
        point: Option<Vec3>,
    ) -> R<Target> {
        if let Some(p) = point {
            if node == self.town.ground {
                return self.ground_point(body, p);
            }
            return Ok(Target::new(node, p));
        }
        if world.is_some_and(|w| w.hides(node, body)) {
            return Err(out_of_copy(node));
        }
        // The stand point of the free slot the world picks for `body` (C19), else of the thing's seat. Never a place
        // taken back while its thing is carried (#8726, #8513).
        let place = (!self.slots.withheld(node))
            .then(|| {
                self.slots
                    .free(&self.runner.controller, body, node)
                    .and_then(|slot| self.slots.place_in(node, slot))
                    // None free: where one can stand by it (#8794), before where nobody can.
                    .or_else(|| {
                        let mut of = self.slots.places_of(node);
                        of.find(|p| !self.slots.no_ground(node, p.place.slot))
                    })
                    .or_else(|| self.slots.place(node))
            })
            .flatten();
        if let Some(s) = place {
            return s.stand().map(|p| Target::new(s.floor, p));
        }
        // 0.133 Q2: a walk to another Soul's body ends beside it, at speaking distance on the walker's side (a seated
        // one: at the thing it sits in); a walk to a building ends inside it, in its main room.
        if node != body
            && let Some((frame, at)) = self.pose(node)
        {
            if self.slots.held_by(node).is_some() {
                return self.goal(world, body, frame, None);
            }
            let from = self.pose(body).filter(|(f, _)| *f == frame).map(|(_, p)| p);
            return Ok(Target::new(frame, beside(at, from, SPEAKING)));
        }
        // The world's root is the whole world, not somewhere in it: refused by name, never its largest room.
        let tree = &self.town.tree;
        if tree.node(tree.root()).is_some_and(|n| n.id() == node) {
            return Err(refusal("move.whole-world", node));
        }
        // A landform or another place on the ground (a range, a sea, a lake, a wood, a square, a path): a walk to it
        // ends at its edge, on the open ground, wherever the walker stands (a floor too). First on it at the point of
        // its edge nearest the walker, when its middle is ground the walker may stand on and reach: an area
        // [`select::GAP`] inside its outline, a line on itself, so a walk to a square, a wood or a path ends on it.
        // Where that is no place to stand or the walker's walk cannot reach it (a sea, a ridge), from the point stood back [`select::GAP`] outside its edge (a wide line's side) it steps back
        // toward the walker a metre at a time to the first point a body may stand on that the walker's walk may reach
        // (`View::stand_reached`, no route search): the nearest walkable point at its edge on the walker's way there.
        // A walker already within it on its ground, or with no such point nearer it, is there. One within it on a floor
        // (a building or a deck standing on it) walks out onto its ground ([`ground_within`], #7123).
        if let Some((half, area)) = place_half_width(tree, node)
            && let Some((frame, at)) = self.pose(body)
            && let Some(ground) = tree
                .handle(node)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.parent())
        {
            let here = select::point_in(tree, frame, at, ground)?;
            let gap = select::gap(tree, node, ground, here)?;
            if gap <= half {
                if frame != ground
                    && let Some(p) =
                        ground_within(&mut self.town, body, node, ground, here, half, (frame, at))?
                {
                    return Ok(Target::new(ground, p));
                }
                return Ok(Target::new(frame, at));
            }
            let tree = &self.town.tree;
            let (edge, middle) = select::nearest_in(tree, node, ground, here)?;
            let (dx, dz) = (here.x - edge.x, here.z - edge.z);
            let len = (i128::from(dx).pow(2) + i128::from(dz).pow(2))
                .isqrt()
                .max(1);
            let along = |s: i128| {
                let s = s.min(len);
                let k = |d: i64| i64::try_from(i128::from(d) * s / len).unwrap_or(0);
                Vec3::new(edge.x + k(dx), 0, edge.z + k(dz))
            };
            let first = i128::from(half.saturating_add(select::GAP));
            let on = if area { -i128::from(select::GAP) } else { 0 };
            let from = (frame, at);
            // On it only when it is ground to stand on: its middle is (a square, a wood, a path), not a sea's or a
            // mountain's (its slopes may be on the map and still no way up).
            let walkable = self
                .town
                .view_for(body)?
                .stand_reached(ground, middle, from)
                .is_some();
            // First-day round 2 (0.139): a district round water (a harbour, its middle the sea between its piers) is
            // walked into by the nearest area it holds whose middle the walker may stand on and reach (its
            // boardwalk), the same way; stood back from, it ended over its border, in the park beside it. Only an
            // area within [`INNER_REACH`] of the edge the walker comes to: a river's bridge far along it is not.
            if area
                && !walkable
                && let Some(inner) =
                    inner_ground(&mut self.town, body, node, ground, here, edge, from)?
            {
                return self.goal(world, body, inner, None);
            }
            let view = self.town.view_for(body)?;
            let mut tries = walkable
                .then_some(on)
                .into_iter()
                .chain((0..).map(|k| first + k * 1_000_000));
            while let Some(s) = tries.next().filter(|s| *s < len) {
                if let Some(p) = view.stand_reached(ground, along(s), from) {
                    return Ok(Target::new(ground, p));
                }
            }
            // None nearer it that the walker may reach: it stands as near as it can get.
            return Ok(Target::new(frame, at));
        }
        match self.thing_now(world, node)? {
            // In a hand: the walk goes to the one who holds it, as a walk to that body does; in its own, it is there.
            ThingAt::Held(holder) if holder == body => self
                .pose(body)
                .map(|(frame, at)| Target::new(frame, at))
                .ok_or_else(|| refusal("body-unknown", body)),
            ThingAt::Held(holder) => self.goal(world, body, holder, None),
            ThingAt::At(t) => Ok(self.off_low(world, body, node, t).unwrap_or(t)),
        }
    }

    /// #8513: where thing `node` is now, for a walk's start, its end and its answer alike: read from the world's tree
    /// (`world`), in which every take, set-down, move and create is written. With no world beside these bodies (a
    /// bench of bodies alone) the walking map's tree is the only tree there is. In a body's hand at any depth: that
    /// body. Else the middle of its shape (a building: of its main room), in the node a body beside it stands in.
    /// Costs one walk up the thing's ancestors and one shape; asked only for a walk that names a thing, when it
    /// starts and when it ends (and once per time it is sent on, at most [`WALK_AGAIN`]): nothing per tick.
    fn thing_now(&self, world: Option<&World<'_>>, node: Id) -> R<ThingAt> {
        let tree = world.map_or(&self.town.tree, |w| w.tree);
        if let Some(holder) = self.holder_of(tree, node) {
            return Ok(ThingAt::Held(holder));
        }
        let node = main_room(tree, node).unwrap_or(node);
        let r = select::resolve(tree, &Spot::Middle(node), None, &|_, _| false)?;
        match spot::once(&r) {
            spot::Spot::Stand(t) => Ok(ThingAt::At(t)),
            spot::Spot::Slot { .. } => Err(refusal("move.no-point", node)),
        }
    }

    /// #8812: where a walk to thing `node` at `t` ends when the walkers' ground does not go round it: the thing has
    /// boxes of its own, all lower than a step ([`sim::ground::STEP`]) and none wide enough to stand on
    /// ([`sim::spots::ON_DEPTH`] in from each edge), and a body may stand at its middle. Beside it, on the walker's
    /// side, a body's radius and the walk's clearance off its shape, where the granted place would be on top of it.
    /// `None` for any other thing: the place is the spot table's. Read once as a walk starts (and as it is sent on):
    /// its boxes, then at most [`OFF_LOW_STEPS`] measures of its shape.
    fn off_low(
        &mut self,
        world: Option<&World<'_>>,
        body: Id,
        node: Id,
        t: Target,
    ) -> Option<Target> {
        use sim::ground::{MARGIN, STEP, scene};
        let at = t.point();
        let tree = world.map_or(&self.town.tree, |w| w.tree);
        let (h, floor) = (tree.handle(node)?, tree.handle(t.node)?);
        let boxes = scene::solids_under(tree, h, floor).ok()?;
        let foot = boxes.iter().map(|b| b.y0).min()?;
        let wide = |b: &scene::Solid| {
            let side = |i: usize| {
                let (p, q) = (b.ring[i], b.ring[i + 1]);
                let d = |k: usize| i128::from(p[k] - q[k]).pow(2);
                (d(0) + d(1)).isqrt()
            };
            side(0).min(side(1)) >= 2 * i128::from(sim::spots::ON_DEPTH)
        };
        if boxes.iter().any(|b| b.y1 - foot > STEP * 1000 || wide(b)) {
            return None;
        }
        let room = (self.town.size_of(body).radius_mm() + MARGIN) * 1000;
        let from = self
            .pose(body)
            .filter(|(f, _)| *f == t.node)
            .map(|(_, p)| p);
        if !self.town.view_for(body).ok()?.on_map(t.node, at) {
            return None;
        }
        let tree = world.map_or(&self.town.tree, |w| w.tree);
        let mut off = room;
        for _ in 0..OFF_LOW_STEPS {
            let p = beside(at, from, off);
            let gap = select::gap(tree, node, t.node, p).ok()?;
            if gap >= room {
                return Some(Target::new(t.node, p));
            }
            // No nearer way out than what is missing; a millimetre more, so the measure ends.
            off += room - gap + 1_000;
        }
        None
    }

    /// The body that holds `node` in `tree`: the nearest body above it, at any depth (a thing in a bag in a hand).
    fn holder_of(&self, tree: &Tree, node: Id) -> Option<Id> {
        let above = |id: Id| tree.handle(id).and_then(|h| tree.node(h))?.parent();
        let mut at = above(node);
        while let Some(p) = at {
            if self.runner.controller.body(p).is_some() {
                return Some(p);
            }
            at = above(p);
        }
        None
    }

    /// #8513: where thing `node` itself is in the world ([`Bodies::thing_now`]), wherever the walker stands: the node
    /// it is in and its point there, or its holder's. What a walk to it (or to a place it offers) is sent to, read
    /// again as the walk ends. None for a walk with no world beside it, to a body, to a landform or a named place on
    /// the ground (they do not move, and their goals depend on where the walker stands), and for a thing out of `body`'s
    /// sight.
    fn thing_spot(&self, world: Option<&World<'_>>, body: Id, node: Id) -> Option<(Id, Vec3)> {
        let w = world?;
        if w.hides(node, body)
            || self.pose(node).is_some()
            || place_half_width(&self.town.tree, node).is_some()
        {
            return None;
        }
        match self.thing_now(world, node).ok()? {
            ThingAt::Held(holder) => self.pose(holder),
            ThingAt::At(t) => Some((t.node, t.point())),
        }
    }

    /// What the world knows of `ask` by `body`, for `replica::move_check::check`, the check a client runs (R8).
    /// #8513: whether its target is there is read from the world (a thing made after the walking map was built is in
    /// it); one out of sight in a closed container is not.
    fn seen(&self, world: Option<&World<'_>>, body: Id, ask: &Ask) -> Seen {
        let t = ask.target();
        Seen {
            has: t.is_some_and(|t| match world {
                Some(w) => {
                    !w.hides(t, body)
                        && (self.slots.place(t).is_some() || w.tree.handle(t).is_some())
                }
                None => self.slots.place(t).is_some() || self.town.tree.handle(t).is_some(),
            }),
            seated: Some(self.slots.held_by(body).is_some()),
            free: t.and_then(|t| {
                self.slots.place(t)?;
                Some(self.slots.free(&self.runner.controller, body, t).is_some())
            }),
        }
    }

    /// The candidate of `a`'s ranked list that is taken, and its rank (C14): a sit's or a lie's through I5's
    /// selector (`sim::commit::bind`, named slots: the first free one binds), a walk's the first with somewhere to go.
    fn bind(&mut self, world: Option<&World<'_>>, a: &Asked) -> R<(usize, Ask)> {
        if a.fallbacks.is_empty() {
            return Ok((0, a.ask.clone()));
        }
        let list: Vec<&Ask> = std::iter::once(&a.ask).chain(&a.fallbacks).collect();
        match a.ask {
            Ask::Sit { .. } | Ask::Lie { .. } => {
                let slots: Vec<Slot> = list
                    .iter()
                    .filter_map(|k| k.target().map(Slot::Named))
                    .collect();
                let free = |t: Id| {
                    self.slots
                        .free(&self.runner.controller, a.body, t)
                        .is_some()
                };
                match bind(&slots, free, 0, true) {
                    Bound::Slot { rank, .. } => Ok((rank, list[rank].clone())),
                    Bound::Ended(n) => {
                        // #8794: one nobody can stand at is said so, not taken for held.
                        let mut named = list.iter().filter_map(|k| k.target());
                        let ground = named.find_map(|t| self.slots.ground_refused(a.body, t, None));
                        Err(ground.unwrap_or_else(|| Refusal {
                            name: n,
                            detail: format!("none of the {} free", slots.len()),
                        }))
                    }
                    Bound::Recheck { .. } => Err(refusal("place-taken", a.body)),
                }
            }
            Ask::Walk { .. } => {
                let mut last = None;
                for (rank, k) in list.iter().enumerate() {
                    if let Ask::Walk { node, point, .. } = k {
                        match self.goal(world, a.body, *node, *point) {
                            Ok(_) => return Ok((rank, (*k).clone())),
                            Err(r) => last = Some(r),
                        }
                    }
                }
                Err(last.unwrap_or_else(|| refusal("move.no-point", a.body)))
            }
            Ask::Rise => Ok((0, Ask::Rise)),
        }
    }

    /// How far from its target done walk `id` ended, mm, once (0.133): taken when its end is written.
    pub fn away(&mut self, id: Id) -> Option<u64> {
        self.away_of.remove(&id)
    }

    /// The walks whose target or end distance is still kept: none once every walk has ended and been written.
    pub fn walks_kept(&self) -> usize {
        self.walked_to.len()
            + self.away_of.len()
            + self.walked_again.len()
            + self.aimed.len()
            + self.thing_moved.len()
            + self.held_off_by.len()
            + self.approach.len()
    }

    /// Who has taken point `p` of node `node` (µm) from `body`'s walk to it (#5619): another body whose granted place,
    /// for a target on that node, lies within the room the two bodies keep from each other, even while it is still on
    /// its way there; or another body at rest (no skill runs on it) standing that near the point. The room is the one
    /// the spot tables keep between a place and a holder (`sim::spots`): both bodies' radii, and 140 mm more unless
    /// both are standard. A body only walking past, or holding or standing on a place farther off (a ring out), has not
    /// taken it. The nearest such body; the smaller id of two as near.
    fn taken_by(&self, body: Id, node: Id, p: Vec3) -> Option<Id> {
        let size = |b: Id| {
            self.runner
                .controller
                .build(b)
                .map_or(Size::Standard, |x| x.size)
        };
        let mine = size(body);
        let room = |other: Size| {
            let both = mine.radius_mm() + other.radius_mm();
            let extra = if mine == Size::Standard && other == Size::Standard {
                0
            } else {
                140
            };
            i128::from(both + extra) * 1000
        };
        let gap = |q: Vec3| (i128::from(q.x - p.x).pow(2) + i128::from(q.z - p.z).pow(2)).isqrt();
        let moving = self.runner.running_bodies();
        let holders = self
            .runner
            .granted
            .iter()
            .filter(|(b, _)| {
                **b != body
                    && !self.runner.overflow.contains(*b)
                    && self
                        .runner
                        .asks
                        .get(*b)
                        .is_some_and(|(t, _)| t.node == node)
                    // A holder that has arrived counts only where it stands: an overflow's place is in its own frame.
                    && (moving.contains(*b)
                        || self
                            .runner
                            .controller
                            .body(**b)
                            .is_some_and(|m| m.pose.frame.node == node))
            })
            .map(|(b, g)| (*b, *g));
        let still = self
            .runner
            .controller
            .bodies()
            .filter(|m| {
                m.id != body
                    && m.pose.frame.node == node
                    && !moving.contains(&m.id)
                    && !self.runner.controller.carried(m.id)
            })
            .map(|m| (m.id, m.pose.position));
        holders
            .chain(still)
            .filter_map(|(b, q)| {
                let d = gap(q);
                (d < room(size(b))).then_some((d, b))
            })
            .min()
            .map(|(_, b)| b)
    }

    /// The other body standing nearest point `p` of node `node` (µm), within [`HELD_OFF_NEAR`] of it on the plan: the
    /// smaller id of two as near. Named only for a walk a body at rest held off short of its place (field 49), when
    /// nobody has taken the point ([`Self::taken_by`]).
    fn nearest_other(&self, body: Id, node: Id, p: Vec3) -> Option<Id> {
        self.runner
            .controller
            .bodies()
            .filter(|m| m.id != body && m.pose.frame.node == node)
            .map(|m| {
                let (dx, dz) = (m.pose.position.x - p.x, m.pose.position.z - p.z);
                (
                    (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt(),
                    m.id,
                )
            })
            .filter(|(d, _)| *d <= i128::from(HELD_OFF_NEAR))
            .min()
            .map(|(_, b)| b)
    }

    /// What walk `id` of `body`, refused a place to stand by `name`, answers (#5582): what keeps it from one, and what
    /// to do next. `None` for a refusal by any other name.
    fn no_spot_said(
        &mut self,
        world: Option<&World<'_>>,
        id: Id,
        body: Id,
        name: &str,
    ) -> Option<Refusal> {
        let (name, detail) = match name {
            "spot-none-near" => (
                "spot-none-near",
                "there is no ground to stand on within 15 m of it; next: look, then walk to something else it lists",
            ),
            "spot-none-free" => {
                let (t, point) = *self.walked_to.get(&id)?;
                let to = self.goal(world, body, t, point).ok()?;
                let from = self.pose(body)?;
                let view = self.town.view_for(body).ok()?;
                (
                    "spot-none-free",
                    view.why_none_free(from, (to.node, to.point())),
                )
            }
            _ => return None,
        };
        Some(Refusal {
            name,
            detail: detail.to_owned(),
        })
    }

    /// How far `body` stands from point `p` (µm, the frame of node `node`) on the level, mm; `None` when it stands in
    /// another frame.
    fn gap_to(&self, body: Id, node: Id, p: Vec3) -> Option<u64> {
        let (frame, at) = self.pose(body)?;
        (frame == node)
            .then(|| (i128::from(p.x - at.x).pow(2) + i128::from(p.z - at.z).pow(2)).isqrt() / 1000)
            .and_then(|mm| u64::try_from(mm).ok())
    }

    /// The gap from where `body` stands to `target`'s shape (0 inside its area), or to a body it walked to, mm; none
    /// when the two are in different frames and `target` is a body.
    ///
    /// #8513: a thing's shape is where the world has it now (`world`), so the distance told is the distance there is;
    /// one in a hand is as far as its holder; one out of sight has no distance.
    fn gap_of(&self, world: Option<&World<'_>>, target: Id, body: Id) -> Option<u64> {
        let (frame, at) = self.pose(body)?;
        if world.is_some_and(|w| w.hides(target, body)) {
            return None;
        }
        let level = |p: Vec3| {
            ((i128::from(p.x - at.x).pow(2) + i128::from(p.z - at.z).pow(2)).isqrt()) as i64
        };
        let gap = match self.pose(target) {
            Some((f, p)) if f == frame => level(p),
            Some(_) => return None,
            None => {
                let tree = world.map_or(&self.town.tree, |w| w.tree);
                match self.holder_of(tree, target) {
                    Some(holder) if holder == body => 0,
                    Some(holder) => match self.pose(holder) {
                        Some((f, p)) if f == frame => level(p),
                        _ => return None,
                    },
                    None => select::gap(tree, target, frame, at).ok()?,
                }
            }
        };
        u64::try_from(gap / 1000).ok()
    }

    /// 0.135: a body whose walk to `target` is done turns to face it, as a person does on arriving: toward a thing's
    /// origin or another Soul's body (the thing it sits in, when seated), on the level. A walk to a place it ends in
    /// (the ground, a room, a building's main room, a point on one) turns it to what is there instead: the nearest
    /// thing standing within [`NOTABLE_NEAR`] of it ([`notable_near`]), its facing kept when there is none. A walk to a
    /// place on the ground that ends outside it (at a range's or a sea's edge) turns it to the nearest point of that
    /// place's shape, or its middle when it stands right at it. One ending
    /// within [`sim::controller::FACE_NEAR`] of what it faces keeps its facing ([`sim::controller::facing_toward`], the
    /// one rule a form's walk keeps too). The turn is its legs' facing input, set by a driver of them, as a place's
    /// facing is ([`Self::take_places`]).
    fn face(&mut self, world: Option<&World<'_>>, body: Id, target: Id) {
        use sim::ground::scene::{GROUND, PLACE, ROOM};
        let Some((frame, at)) = self.pose(body) else {
            return;
        };
        let tree = &self.town.tree;
        let place = tree.handle(target).is_some_and(|h| {
            h == tree.root()
                || tree.node(h).is_some_and(|n| {
                    let kind = n.kind().as_str().split('@').next().unwrap_or_default();
                    [GROUND, PLACE, ROOM].contains(&kind)
                })
        });
        if target == body {
            return;
        }
        // A place it walked to from outside (a range, a sea): its edge, the nearest point of it, else its middle when
        // it stands on that edge.
        let edge = place_half_width(tree, target)
            .filter(|(half, _)| select::gap(tree, target, frame, at).is_ok_and(|g| g > *half))
            .and_then(|_| select::nearest_in(tree, target, frame, at).ok());
        let to = if let Some((near, middle)) = edge {
            let d = i128::from(near.x - at.x).pow(2) + i128::from(near.z - at.z).pow(2);
            Some(if d > i128::from(sim::controller::FACE_NEAR).pow(2) {
                near
            } else {
                middle
            })
        } else if place || main_room(tree, target).is_some() {
            let c = &self.runner.controller;
            // #8812: what stands there now, from the world; the map does not hear of every thing put down.
            let now = world.map_or(tree, |w| w.tree);
            notable_near(now, frame, at, &|id| c.body(id).is_some())
        } else {
            // #8513: toward where the world has the thing now; its holder, in a hand; nowhere, out of sight.
            match world {
                Some(w) if w.hides(target, body) => None,
                Some(w) => match self.holder_of(w.tree, target) {
                    Some(holder) if holder == body => None,
                    Some(holder) => self.toward(w.tree, holder, frame),
                    None => self.toward(w.tree, target, frame),
                },
                None => self.toward(&self.town.tree, target, frame),
            }
        };
        self.turn_to(body, at, to);
    }

    /// `body`, standing, turns to face `target` (another Soul's body, or a thing of `live`, the tree it acts in) as a
    /// walk's end turns it ([`Self::face`]): a form's move made toward it (`bow_to toward=<Soul>`) begins facing it. A
    /// seated or lying body keeps its facing, and so does one within [`sim::controller::FACE_NEAR`] of it or one whose
    /// legs something else drives ([`turn_free`]).
    pub(crate) fn face_to(&mut self, live: &replica::tree::Tree, body: Id, target: Id) {
        let standing = self
            .runner
            .controller
            .body(body)
            .is_some_and(|m| m.pose.frame.slot.is_none());
        let Some((frame, at)) = self.pose(body).filter(|_| standing && target != body) else {
            return;
        };
        let to = match self.pose(target) {
            Some((f, p)) if f == frame => Some(p),
            // #8513: where the world has it, never where the walking map's tree last had it.
            _ => self.toward(live, target, frame),
        };
        if let Some(facing) = to.and_then(|to| sim::controller::facing_toward(at, to)) {
            turn_free(&mut self.runner.controller, body, facing);
        }
    }

    /// Where `target`, a thing or another Soul's body, is in `frame`'s axes, on the level: its origin, or the thing it
    /// sits in when it is seated or lying ([`Bodies::face`]).
    /// `tree` is the tree the thing is read in: the world's (#8513).
    fn toward(&self, tree: &Tree, target: Id, frame: Id) -> Option<Vec3> {
        match self.pose(target) {
            Some((f, p)) if f == frame => Some(p),
            // seated or lying: the thing it is in
            Some(_) => self
                .slots
                .held_by(target)
                .and_then(|t| select::origin_in(tree, t, frame).ok()),
            None => select::origin_in(tree, target, frame).ok(),
        }
    }

    /// Turns `body`, standing at `at`, to face `to` (both in its frame's axes); nothing when there is nowhere to face or
    /// it is already on it ([`sim::controller::facing_toward`]).
    fn turn_to(&mut self, body: Id, at: Vec3, to: Option<Vec3>) {
        let Some(facing) = to.and_then(|to| sim::controller::facing_toward(at, to)) else {
            return;
        };
        let c = &mut self.runner.controller;
        if let Ok(d) = c.claim(body, &face_skill()) {
            let _ = c.set(body, d, Part::Facing(facing));
            let _ = c.release(body, d);
        }
    }

    /// The candidate intent `id` took when it started, its rank in its ranked list and its target, read once.
    pub fn took(&mut self, id: Id) -> Option<(usize, Option<Id>)> {
        self.took.remove(&id)
    }

    /// Starts one tick's moves, each for its intent, at body time: refused ones come back with their reason by name.
    /// A ranked list is bound first, the move taken is checked as a client checks it (`replica::move_check`), then
    /// started (C14). A walk starts now (its place and legs come from the planner, asked at its next body tick); a sit
    /// or a rise waits for its reach, and comes back from the first call after the planner found it (K18b).
    pub fn start(&mut self, asks: Vec<(Id, Asked)>) -> Vec<(Id, R<()>)> {
        self.start_with(None, asks, false)
    }

    /// The world's commit of one tick's gateway moves (step 4, after the bodies stepped): as [`Bodies::start`], and
    /// the new walks' place questions go to the planner now, with the bodies as the tick left them (#4974): the next
    /// tick reads their place and legs, so each walk is planned and its act answered a tick after it starts, not two.
    /// Moves started inside a body step (the wind-down's walks) are asked with that step's own wants already.
    pub fn start_committed(&mut self, asks: Vec<(Id, Asked)>) -> Vec<(Id, R<()>)> {
        self.start_with(None, asks, true)
    }

    /// [`Bodies::start_committed`] beside the world (#8513): a walk that names a thing is sent to where `world` has it.
    pub fn start_committed_in(&mut self, world: &Tree, asks: Vec<(Id, Asked)>) -> Vec<(Id, R<()>)> {
        let closed = Arc::clone(&self.closed);
        let world = World {
            tree: world,
            closed: &closed,
        };
        self.start_with(Some(&world), asks, true)
    }

    fn start_with(
        &mut self,
        world: Option<&World<'_>>,
        asks: Vec<(Id, Asked)>,
        ask_now: bool,
    ) -> Vec<(Id, R<()>)> {
        let mut out = Vec::new();
        let mut asked = Vec::new();
        let mut walked = Vec::new();
        for (id, a) in asks {
            if self.runner.controller.body(a.body).is_none() {
                out.push((id, Err(refusal("body-unknown", a.body))));
                continue;
            }
            let (rank, ask) = match self.bind(world, &a) {
                Ok(t) => t,
                Err(r) => {
                    out.push((id, Err(r)));
                    continue;
                }
            };
            if let Verdict::No(n) = move_check::check(&ask, &self.seen(world, a.body, &ask)) {
                out.push((id, Err(refusal(n, ask.target().unwrap_or(a.body)))));
                continue;
            }
            self.took.insert(id, (rank, ask.target()));
            if let (Ask::Walk { point, .. }, Some(t)) = (&ask, ask.target()) {
                self.walked_to.insert(id, (t, *point));
            }
            match ask {
                Ask::Walk { node, point, gait } => {
                    let goal = self.goal(world, a.body, node, point);
                    // #8513: the thing's own place this walk is sent to, to be read again where the walk ends.
                    let aimed = match point {
                        None => self.thing_spot(world, a.body, node),
                        Some(_) => None,
                    };
                    // #8354: never sent to end where a part the page is still drawing turning sweeps.
                    let turning = goal.as_ref().ok().and_then(|g| {
                        crate::swing::holding(
                            &self.turning,
                            &self.town.tree,
                            g.node,
                            g.point(),
                            self.runner.now,
                        )
                    });
                    if let Some((thing, until)) = turning {
                        let ms = (until - self.runner.now + 999) / 1000;
                        out.push((
                            id,
                            Err(Refusal {
                                name: sim::forms::IN_THE_SWING,
                                detail: format!(
                                    "{} is turning through where the walk would end; next: walk there again in {ms} ms, \
                                     once it has turned, or to a place clear of its swing",
                                    replica::world_model::show(thing)
                                ),
                            }),
                        ));
                        self.walked_to.remove(&id);
                        continue;
                    }
                    // A point on the open ground walked to on a floor above it (FOR-FABLE 14) is that floor's point:
                    // how far from it the walk ends, and its resends, are read there.
                    if let (Ok(g), Some(_)) = (&goal, point) {
                        self.walked_to.insert(id, (g.node, Some(g.point())));
                    }
                    self.replace(a.body);
                    let walk = Box::new(Route::sent(speed(gait), self.runner.tick));
                    let r = goal.and_then(|g| self.runner.send(a.body, walk, g, id));
                    if r.is_ok() {
                        self.live.insert(a.body, (id, Live::Walk));
                        walked.push((a.body, id));
                        if let Some(at) = aimed {
                            self.aimed.insert(id, at);
                        }
                    } else {
                        self.walked_to.remove(&id);
                    }
                    out.push((id, r));
                }
                Ask::Sit { thing } => {
                    self.replace(a.body);
                    asked.push(Waiting {
                        id,
                        body: a.body,
                        place: Some(thing),
                        stance: Some(Stance::Sit),
                    });
                }
                Ask::Lie { thing } => {
                    self.replace(a.body);
                    asked.push(Waiting {
                        id,
                        body: a.body,
                        place: Some(thing),
                        stance: Some(Stance::Lie),
                    });
                }
                Ask::Rise => {
                    self.replace(a.body);
                    let place = self.slots.held_by(a.body);
                    asked.push(Waiting {
                        id,
                        body: a.body,
                        place,
                        stance: None,
                    });
                }
            }
        }
        // The asks waiting from earlier ticks whose reach is back are committed; the new asks' reach goes to the
        // planner, for a later tick.
        out.extend(self.commit_waiting());
        walked.append(&mut self.approach_sent);
        let pairs: Vec<(Id, Id, Id)> = asked
            .iter()
            .filter_map(|w| Some((w.body, w.place?, w.id)))
            .collect();
        self.reached
            .retain(|(body, _, _, _), _| !asked.iter().any(|w| w.body == *body));
        // Committed by the world's step 4, the new walks' place questions go with them, now (#4974).
        let mut wants = if ask_now {
            self.runner.ask_places(&walked, self.sent)
        } else {
            Wants::default()
        };
        if !pairs.is_empty() || !wants.places.is_empty() {
            if wants.places.is_empty() {
                wants.classes = self.town.body_classes.clone();
            }
            if !pairs.is_empty() {
                wants.reach = self.reach_of(pairs);
            }
            wants.form_map = Some(Arc::clone(&self.form_map));
            self.send(wants);
        }
        self.waiting.extend(asked);
        out
    }

    /// Commits the sits and rises whose reach the planner has found since they were asked: the rises in the order
    /// asked, then the sits together in B3's stable order.
    fn commit_waiting(&mut self) -> Vec<(Id, R<()>)> {
        let now = self.runner.now;
        let mut out = Vec::new();
        let (ready, still): (Vec<Waiting>, Vec<Waiting>) = std::mem::take(&mut self.waiting)
            .into_iter()
            // Ready: its reach is back, or there is none to ask (no such seat or body: B3 refuses it by name).
            .partition(|w| {
                w.place.is_none_or(|t| {
                    self.slots
                        .places_of(t)
                        .filter(|p| p.stand().is_ok())
                        .all(|p| self.reached.contains_key(&(w.body, t, p.place.slot, w.id)))
                        || self.reach_of(vec![(w.body, t, w.id)]).is_empty()
                })
            });
        self.waiting = still;
        let mut sits = Vec::new();
        for w in ready {
            if let (Some(stance), Some(thing)) = (w.stance, w.place) {
                sits.push((w.id, w.body, thing, stance));
                continue;
            }
            let reach = Reached {
                cache: &self.reached,
                order: Some(w.id),
                slot: self.slots.held_place(w.body).map(|p| p.place.slot),
                more: reach_more(&self.runner.controller, w.body),
            };
            let r = self.slots.rise(
                &mut self.runner.controller,
                &mut self.due,
                &mut self.mint,
                &mut self.moves,
                &reach,
                w.body,
                &self.rise,
                now,
            );
            // P4e: a body moving across the stand point holds the rise in place; it is asked again the next tick.
            if r.as_ref()
                .is_err_and(|e| e.name == sim::slots::WAY_CROSSING)
            {
                self.waiting.push(w);
                continue;
            }
            out.push((w.id, self.started(w.id, w.body, r)));
        }
        // Preserve C19's stable request order and nearest currently free slot; each distance is keyed to that slot.
        sits.sort_by_key(|s| (s.1, s.2));
        for (id, body, thing, stance) in sits {
            // A slot whose cabin is away from its own stop is not free now (N14).
            let slots = &self.slots;
            let slot = slots.free_unless(&self.runner.controller, body, thing, &|s| {
                !slots.at_own_stop(thing, s, now)
            });
            let reach = Reached {
                cache: &self.reached,
                order: Some(id),
                slot,
                more: reach_more(&self.runner.controller, body),
            };
            let request = Request {
                body,
                thing,
                slot,
                mv: if stance == Stance::Lie {
                    &self.lie
                } else {
                    &self.sit
                },
                stance,
            };
            let r = self
                .slots
                .commit(
                    &mut self.runner.controller,
                    &mut self.due,
                    &mut self.mint,
                    &mut self.moves,
                    &reach,
                    &self.town,
                    &[request],
                    now,
                )
                .pop()
                .map_or_else(|| Err(refusal("place-unknown", thing)), |(_, r)| r);
            // P4e: a body moving across the sit's way holds it in place; it is asked again the next tick.
            if r.as_ref()
                .is_err_and(|e| e.name == sim::slots::WAY_CROSSING)
            {
                self.waiting.push(Waiting {
                    id,
                    body,
                    place: Some(thing),
                    stance: Some(stance),
                });
                continue;
            }
            // #7253: out of its place's reach where it stands, a bare sit or lie walks to the place's stand point
            // first, once, as a form's sit walks to its seat; it is asked again where that walk ends.
            if r.as_ref().is_err_and(|e| e.name == "out-of-reach")
                && !self.approach.contains_key(&id)
                && self.walk_to_place(id, body, thing, slot)
            {
                self.approach.insert(id, (thing, stance));
                self.approach_sent.push((body, id));
                // Started: the world watches it as it does a gateway walk, to its route's own deadline.
                out.push((id, Ok(())));
                continue;
            }
            self.approach.remove(&id);
            out.push((id, self.started(id, body, r)));
        }
        out
    }

    /// #7253: sends `body` under intent `id` to the stand point of `thing`'s place `slot` (its first place when none is
    /// bound), a walk as an intent's to a point. Whether it was sent.
    fn walk_to_place(&mut self, id: Id, body: Id, thing: Id, slot: Option<u64>) -> bool {
        let Some((floor, to)) = self
            .slots
            .places_of(thing)
            .find(|p| slot.is_none_or(|s| p.place.slot == s))
            .and_then(|p| Some((p.floor, p.stand().ok()?)))
        else {
            return false;
        };
        let goal = self.goal(None, body, floor, Some(to));
        self.replace(body);
        let walk = Box::new(Route::sent(WALK, self.runner.tick));
        if goal
            .and_then(|g| self.runner.send(body, walk, g, id))
            .is_err()
        {
            return false;
        }
        self.live.insert(body, (id, Live::Walk));
        self.walked_to.insert(id, (floor, Some(to)));
        true
    }

    fn started(&mut self, id: Id, body: Id, r: R<Instance>) -> R<()> {
        let n = r?;
        self.live.insert(body, (id, Live::Place(n)));
        // A sit, lie or rise is a record for viewers, as a form's move is (P4d D6).
        if let Some(r) = self.moves.record(n) {
            self.wind_log.push(seat_move(self.runner.now, body, r));
        }
        Ok(())
    }

    /// Whether `body` has a sit, a lie or a rise asked and waiting for its reach (#7183: a move of its own).
    pub fn asking(&self, body: Id) -> bool {
        self.waiting.iter().any(|w| w.body == body)
    }

    /// Whether act `act`'s sit, lie or rise move is under way (#5019 follow-up: its act is answered accepted then).
    pub fn placing(&self, act: Id) -> bool {
        self.live
            .values()
            .any(|(id, l)| *id == act && matches!(l, Live::Place(_)))
    }

    /// Steps the bodies to world time `now`, a tick at a time, firing each move's phase timers as they fall due.
    /// Returns the intents whose moves ended: done, or the reason by name.
    pub fn step(&mut self, now: Micros) -> Vec<(Id, Result<(), String>)> {
        self.step_jointly(now, &mut sim::controller::Alone)
    }

    /// [`Bodies::step`] with `joint`'s crews (#6300): at every tick it catches up, each crew's bodies step together
    /// with what they hold, or stand ([`sim::controller::Controller::step_jointly`]).
    pub fn step_jointly(
        &mut self,
        now: Micros,
        joint: &mut dyn sim::controller::Joint,
    ) -> Vec<(Id, Result<(), String>)> {
        self.step_with(None, now, joint)
    }

    /// [`Bodies::step_jointly`] beside the world (#8513): a walk to a thing ends `done` only where `world` has the
    /// thing as the walk ends, is sent on to its new place when it moved meanwhile, and tells the distance to there.
    pub fn step_jointly_in(
        &mut self,
        world: &Tree,
        now: Micros,
        joint: &mut dyn sim::controller::Joint,
    ) -> Vec<(Id, Result<(), String>)> {
        let closed = Arc::clone(&self.closed);
        let world = World {
            tree: world,
            closed: &closed,
        };
        self.step_with(Some(&world), now, joint)
    }

    fn step_with(
        &mut self,
        world: Option<&World<'_>>,
        now: Micros,
        joint: &mut dyn sim::controller::Joint,
    ) -> Vec<(Id, Result<(), String>)> {
        let mut out = std::mem::take(&mut self.ended);
        // What the restart did with each body it could not leave where the log had it: written with the first tick.
        let at = self.runner.now;
        for (body, how, node, from, to, holds) in std::mem::take(&mut self.restarts) {
            let why = self.restart_why.remove(&body);
            self.wind_log.push(crate::unstick::restarted(
                at,
                body,
                how,
                node,
                from,
                to,
                holds.as_ref(),
                why.as_deref(),
            ));
        }
        while self.runner.now + self.runner.tick <= now {
            // The planner's answers to the last tick's wants (K18b): this tick reads them.
            self.take();
            if !self.on_holds.is_empty() {
                self.down_when_clear(self.runner.now);
            }
            // The tick's order (K18, #3160): due timers first, at the tick's start, then the skills through the
            // host and the controller.
            let at = self.runner.now;
            while let Some(t) = self.due.fire(at + 1) {
                let reach = Reached {
                    cache: &self.reached,
                    order: self.live.get(&t.node).map(|(id, _)| *id),
                    slot: self.slots.held_place(t.node).map(|p| p.place.slot),
                    more: reach_more(&self.runner.controller, t.node),
                };
                let fired = self.slots.fire(
                    &mut self.runner.controller,
                    &mut self.due,
                    &mut self.mint,
                    &mut self.moves,
                    &reach,
                    &self.town,
                    &t,
                );
                // A seat move whose contact began a glide of its body (a step off its seat) is written again with
                // where and when the glide lands (#6951): the page times its clip by the world's step, not its own.
                if let Some((Fired::Phase { instance, phase: 1 }, Some(Ok(_)))) = &fired
                    && let Some(r) = self.moves.record(*instance).filter(|r| r.land.is_some())
                {
                    self.wind_log.push(seat_move(at, t.node, r));
                }
                // A seat move cut short (a walk took its legs) is written again with how it ended, whatever its act
                // is now: the page cuts its clip there (P4d D6).
                if let Some((Fired::Cancelled(r), _)) = &fired
                    && r.ended.as_ref().is_some_and(|e| e.how.as_str() != "done")
                {
                    self.wind_log.push(seat_move(at, t.node, r));
                }
                let Some(&(id, Live::Place(n))) = self.live.get(&t.node) else {
                    continue;
                };
                if self.moves.record(n).is_some() {
                    continue;
                }
                let how = match &fired {
                    Some((Fired::Done(r) | Fired::Cancelled(r), _)) => r
                        .ended
                        .as_ref()
                        .map_or("cancelled".into(), |e| e.how.as_str().to_owned()),
                    Some((_, Some(Err(r)))) => r.name.to_owned(),
                    _ => "cancelled".into(),
                };
                self.live.remove(&t.node);
                out.push((id, if how == "done" { Ok(()) } else { Err(how) }));
            }
            // A refusal of one body's input is the controller's and leaves the others going; its walk ends by name.
            // A skill that panics is ended by K11's wrapper in the runner (`unit-panicked`); the tick goes on.
            let order_lines = crate::orders::step(self, at);
            self.wind_step(at);
            self.step_back_now();
            let mut planned = std::mem::take(&mut self.planned);
            planned.batches = Some(Batches {
                taken: self.taken,
                next: self.sent,
            });
            self.unstuck.planned(&self.runner, &planned);
            // Observe immediately before each controller step, not at publication: a single call may catch up
            // many ticks, and the first moving sample already contains a whole step of displacement.
            let before: Vec<_> = self
                .runner
                .controller
                .ids()
                .filter_map(|id| {
                    let b = self.runner.controller.body(id)?;
                    Some((id, b.pose, b.linear))
                })
                .collect();
            let (mut wants, _) =
                self.runner
                    .tick_planned_jointly(&mut self.town, &planned, &mut *joint);
            for (id, pose, linear) in before {
                let Some(b) = self.runner.controller.body(id) else {
                    self.motion_starts.remove(&id);
                    continue;
                };
                if b.pose.frame != pose.frame || b.pose.support != pose.support {
                    self.motion_starts.remove(&id);
                } else if linear == Vec3::ZERO
                    && b.linear != Vec3::ZERO
                    && matches!(pose.support, Support::Surface { .. })
                {
                    self.motion_starts.entry(id).or_default().push((at, pose));
                }
            }
            self.sunk_after_tick();
            // A queue's approach whose straight way was not clear asks the same planner batch for its line (B7c), and
            // as a walker's, asks again only once the batch it went in has been taken without it (S8).
            if let Some(batch) = planned.batches {
                let out = &mut self.order_out;
                out.retain(|_, (_, sent)| *sent >= batch.taken);
                wants
                    .lines
                    .extend(order_lines.into_iter().filter(|(body, to)| {
                        if out.get(&body.id).is_some_and(|(t, _)| t == to) {
                            return false;
                        }
                        out.insert(body.id, (*to, batch.next));
                        true
                    }));
            }
            // The never-stuck ladder (0.133 N1): walk-outs, then each walker's rungs; its records are the world's.
            self.keep_in_place();
            let rungs = self.unstuck.after(&mut self.runner, &mut self.town);
            self.wind_log.extend(rungs);
            // Every body in a seat move, with its seat: its reach for the next tick's phase timers.
            let mut seated: Vec<(Id, Id, Id)> = self
                .live
                .iter()
                .filter(|(_, (_, l))| matches!(l, Live::Place(_)))
                .filter_map(|(b, (id, _))| Some((*b, self.slots.held_by(*b)?, *id)))
                .collect();
            // A discarded obsolete reach is asked again for the same still-waiting move and exact slot.
            seated.extend(
                self.waiting
                    .iter()
                    .filter_map(|w| Some((w.body, w.place?, w.id))),
            );
            wants.reach = self.reach_of(seated);
            // One metadata snapshot per map revision, shared by all form questions in the batch.
            if *self.form_map != self.town.versions {
                self.form_map = Arc::new(self.town.versions.clone());
                self.form_answers.clear();
            }
            wants.form_map = Some(Arc::clone(&self.form_map));
            wants.forms = fresh_forms(
                &mut self.forms_out,
                std::mem::take(&mut self.form_questions),
                &self.form_answers,
                self.taken,
                self.sent,
            );
            debug_assert_eq!(planned.batches.map(|b| b.next), Some(self.sent));
            self.send(wants);
            // Who hears each utterance the step started, as the bodies stand after it (B11, #3369): every body in the
            // zone, a seated or lying one included (#3393).
            let said = std::mem::take(&mut self.runner.said);
            let c = &self.runner.controller;
            let ids: Vec<Id> = c.ids().collect();
            let at = self.runner.now;
            for (speaker, s) in speech::heard(&mut self.hearing, c.near(), ids, &said) {
                self.heard.push((speaker, s, at));
            }
            let walks: Vec<(Id, Id)> = self
                .live
                .iter()
                .filter(|(_, (_, l))| matches!(l, Live::Walk))
                .map(|(b, (id, _))| (*b, *id))
                .collect();
            for (body, id) in walks {
                let mut how = match self.runner.ended.get(&body) {
                    Some((_, Progress::Done)) => {
                        // As near as the crowd allows (A2-4): named in the walk's `done`, then taken off the body.
                        if self
                            .runner
                            .fields
                            .get_mut(&body)
                            .and_then(|f| f.remove(&replica::host::F_SHORT))
                            .is_some()
                        {
                            self.short.insert(id);
                        }
                        Ok(())
                    }
                    // A walk whose legs a newer claim took (its Soul's bow or dance: the controller cancels the walk's
                    // driver) is replaced, and says so as [`Self::replace`] does (#4171), not `resource-not-held`.
                    Some((_, Progress::Failed(n))) if n.as_str() == "resource-not-held" => {
                        Err("claim-taken".to_owned())
                    }
                    Some((_, Progress::Failed(n))) => Err(n.as_str().to_owned()),
                    Some((_, Progress::Going)) => continue,
                    None if self.runner.running(body) => continue,
                    None => Err("claim-taken".to_owned()),
                };
                // #7115: a walk to a point that the never-stuck ladder ends `goal-unreachable` while another body holds
                // that point ([`Self::taken_by`]: at rest there, or granted a place there), the walker held beside it
                // ([`HELD_BESIDE_MM`]) on ground from which its walk may reach where that body stands
                // (`View::stand_reached`, as #5619's crowd below asks of the point; the point itself may be no ground
                // to stand on, by a counter), is done as near as the crowd allows (A2-4), at once: the way on is the other
                // body, so it is not sent again. The point as its goal reads it: on the level the walk went to (a raised
                // floor's, #5596).
                let mut held = false;
                if matches!(&how, Err(n) if n == "goal-unreachable")
                    && self.runner.controller.carrying(body).is_none()
                    && let Some(&(t, Some(p))) = self.walked_to.get(&id)
                    && let Ok(to) = self.goal(world, body, t, Some(p))
                    && let Some(holder) = self.taken_by(body, to.node, to.point())
                    && self
                        .gap_to(body, to.node, to.point())
                        .is_some_and(|mm| mm <= HELD_BESIDE_MM)
                    && let Some(from) = self.pose(body)
                    && let Some((on, there)) = self.pose(holder)
                    && on == to.node
                    && self
                        .town
                        .view_for(body)
                        .is_ok_and(|v| v.stand_reached(on, there, from).is_some())
                {
                    self.short.insert(id);
                    held = true;
                    how = Ok(());
                }
                if let Err(name) = &how
                    && let Some(said) = self.no_spot_said(world, id, body, name)
                {
                    self.no_spot.insert(id, said);
                }
                // #5254: a walk to a point that ended short of it is sent again while bodies may be moving off its way,
                // [`WALK_AGAIN`] times (some three seconds); then it answers how far short it stopped, and why.
                // #5254: one that came to the place it was granted off the point it was sent to is done there and says
                // so (`goal_moved`): that point in a doorway's or a stair's clearance, moved out to [`sim::spots::CLEAR`]
                // off the passage (A3), however far that is; or off its ground, nearer than a walker's goal tolerance.
                if how.is_ok()
                    && !self.short.contains(&id)
                    && let Some(&(t, Some(p))) = self.walked_to.get(&id)
                    && let Some(g) = self.runner.granted.get(&body).copied()
                    && let (Some(asked), Some(there)) =
                        (self.gap_to(body, t, p), self.gap_to(body, t, g))
                    && asked > 50
                    && there <= 50
                {
                    match self.town.passage_at(t, p) {
                        Some(why) => {
                            self.goal_moved.insert(id, (asked, Some(why)));
                        }
                        // #7483: a point another body keeps (its place, or it stands there, within both radii) on ground
                        // the walker may stand on and reach (`View::stand_reached`, as the crowd below; a point off its
                        // ground is moved by the ground, not the crowd), the walk at a fine place beside it
                        // (`sim::spots::NEAR_MOST` off, reached within `AT_SPOT`): done as near as the crowd allows at
                        // once, naming that body (below), not sent again (`held`).
                        None if i64::try_from(asked).is_ok_and(|mm| {
                            mm * 1_000 <= sim::spots::NEAR_MOST + skills::route::AT_SPOT
                        }) && self.taken_by(body, t, p).is_some()
                            && self.pose(body).is_some_and(|from| {
                                self.town
                                    .view_for(body)
                                    .is_ok_and(|v| v.stand_reached(t, p, from).is_some())
                            }) =>
                        {
                            self.short.insert(id);
                            held = true;
                        }
                        None if asked <= STOPPED_SHORT_MM => {
                            self.goal_moved.insert(id, (asked, None));
                        }
                        None => {}
                    }
                }
                if how.is_ok()
                    && !self.goal_moved.contains_key(&id)
                    && let Some(&(t, Some(p))) = self.walked_to.get(&id)
                    && let Some(mm) = self.gap_to(body, t, p).filter(|mm| *mm > STOPPED_SHORT_MM)
                {
                    let n = if held {
                        WALK_AGAIN
                    } else {
                        self.walked_again.get(&id).copied().unwrap_or(0)
                    };
                    // Sent again half a second after it stopped, so bodies in its way have time to move off.
                    let since = self
                        .runner
                        .ended
                        .get(&body)
                        .map_or(Micros::MAX, |(at, _)| self.runner.now.saturating_sub(*at));
                    if n < WALK_AGAIN && since < WALK_AGAIN_AFTER {
                        // #5808: its place is let go while it waits (released at the next tick), so the walk sent again
                        // is granted afresh from where it stands: the nearer place a body has since moved off, not
                        // the one granted while that body stood there.
                        self.runner.end_order(body);
                        continue;
                    }
                    if n < WALK_AGAIN {
                        self.walked_again.insert(id, n + 1);
                        let goal = self.goal(world, body, t, Some(p));
                        let walk = Box::new(Route::sent(WALK, self.runner.tick));
                        if goal
                            .and_then(|g| self.runner.send(body, walk, g, id))
                            .is_ok()
                        {
                            self.short.remove(&id);
                            continue;
                        }
                    }
                    // Held off its point by others (A2-4): ended short as near as the crowd allows, or at the place it
                    // was granted while another body has taken the point (#5619, [`Self::taken_by`]: its place is
                    // there, or it stands there at rest; one walking past does not count) and the point itself is
                    // ground it may stand on and reach, clear of every doorway and stair (`View::stand_reached`).
                    // Done as near as the crowd allows, never `walk.stopped-short`.
                    let crowd =
                        self.short.contains(&id)
                            || (self.runner.granted.get(&body).is_some_and(|g| {
                                self.gap_to(body, t, *g).is_some_and(|mm| mm <= 50)
                            }) && self.taken_by(body, t, p).is_some()
                                && self.pose(body).is_some_and(|from| {
                                    self.town
                                        .view_for(body)
                                        .is_ok_and(|v| v.stand_reached(t, p, from).is_some())
                                }));
                    if crowd {
                        self.short.insert(id);
                    }
                    self.stopped_short.insert(id, (mm, crowd));
                }
                // #8513: a walk to a thing's own place is done only where the world has the thing as the walk ends. Its
                // place read again: moved (to another node, or more than a walker's goal tolerance on the level; taken
                // into a hand; put where it offers a place), the walk is sent on to where it is now, at once, at most
                // [`WALK_AGAIN`] times; after that it ends stopped short, with how far from the thing it stands. Gone
                // out of sight or out of the world, it ends by the name a walk to such a node is refused by.
                if how.is_ok()
                    && let Some(&was) = self.aimed.get(&id)
                    && let Some(&(t, None)) = self.walked_to.get(&id)
                {
                    let is = self.thing_spot(world, body, t);
                    let near = i128::from(STOPPED_SHORT_MM) * 1000;
                    let same = is.is_some_and(|(node, p)| {
                        node == was.0
                            && (i128::from(p.x - was.1.x).pow(2) + i128::from(p.z - was.1.z).pow(2))
                                .isqrt()
                                <= near
                    });
                    if !same {
                        let n = self.walked_again.get(&id).copied().unwrap_or(0);
                        match self.goal(world, body, t, None) {
                            Ok(g) => {
                                let walk = Box::new(Route::sent(WALK, self.runner.tick));
                                if n < WALK_AGAIN && self.runner.send(body, walk, g, id).is_ok() {
                                    self.walked_again.insert(id, n + 1);
                                    match is {
                                        Some(at) => self.aimed.insert(id, at),
                                        None => self.aimed.remove(&id),
                                    };
                                    self.short.remove(&id);
                                    continue;
                                }
                                let mm = self.gap_of(world, t, body);
                                self.thing_moved.insert(id, mm);
                                self.stopped_short.insert(id, (mm.unwrap_or(0), false));
                            }
                            Err(r) => {
                                how = Err(r.name.to_owned());
                                self.no_spot.insert(id, r);
                            }
                        }
                    }
                }
                self.aimed.remove(&id);
                self.walked_again.remove(&id);
                self.live.remove(&body);
                // 0.133: its target goes however it ended; a done walk keeps how far from it it ended, for its end,
                // and ends facing it (0.135)
                if let Some((t, point)) = self.walked_to.remove(&id).filter(|_| how.is_ok()) {
                    // From the point it was sent to (a grip's place on the ground), not from the ground node it named; a walk
                    // that ended in another frame (overflowed from a floor onto the open ground) as before.
                    let gap = point
                        .and_then(|p| self.gap_to(body, t, p))
                        .or_else(|| self.gap_of(world, t, body));
                    if let Some(mm) = gap {
                        self.away_of.insert(id, mm);
                        // A2-4: the body that has taken its point (#5619), else the other body nearest it, for its end
                        // beside how far short it stood.
                        if self.short.contains(&id)
                            && let Some(by) = point.and_then(|p| {
                                self.taken_by(body, t, p)
                                    .or_else(|| self.nearest_other(body, t, p))
                            })
                        {
                            self.held_off_by.insert(id, by);
                        }
                    }
                    self.face(world, body, t);
                }
                // #7253: a bare sit's walk to its place, ended: done (or as near as the crowd allows), the sit is asked
                // again from there; ended otherwise, the sit is answered with how its walk ended.
                if let Some((thing, stance)) = self.approach.get(&id).copied() {
                    self.short.remove(&id);
                    self.stopped_short.remove(&id);
                    self.goal_moved.remove(&id);
                    self.away_of.remove(&id);
                    self.held_off_by.remove(&id);
                    if how.is_ok() {
                        // Its reach is asked afresh from where the walk ended, not read from where it began.
                        self.reached.retain(|k, _| k.3 != id);
                        self.waiting.push(Waiting {
                            id,
                            body,
                            place: Some(thing),
                            stance: Some(stance),
                        });
                        continue;
                    }
                    self.approach.remove(&id);
                }
                out.push((id, how));
            }
        }
        // A walk sent again that was then replaced, cancelled or retired keeps no count (review of #5268).
        let live: BTreeSet<Id> = self.live.values().map(|(id, _)| *id).collect();
        self.walked_again.retain(|id, _| live.contains(id));
        self.aimed.retain(|id, _| live.contains(id));
        out
    }

    /// The moves that ended between steps (a walk replaced by a new move, `claim-taken`), taken now, so the world
    /// writes each ending in the tick its walk stopped.
    pub fn replaced(&mut self) -> Vec<(Id, Result<(), String>)> {
        std::mem::take(&mut self.ended)
    }

    /// The only way is blocked (0.132 A2-3, Gene's decision: no Soul is left stuck): walker `walker`'s walk stalled,
    /// and each still body on its line to the corner it aims at, within [`sim::unstick::NEAR`] of it, is stepped aside
    /// by the world: the ladder's one make-way (`sim::unstick::Ladder::make_way_for`, #6188), its steps guarded as a
    /// gateway walk's are. Returns each body stepped aside, from where to where; none when nothing could be.
    pub fn make_way(&mut self, walker: Id) -> Vec<(Id, Vec3, Vec3)> {
        let Some(me) = self.runner.controller.body(walker).copied() else {
            return Vec::new();
        };
        let node = sim::walk::node_of(&me);
        let Some((_, aim, _)) = self
            .town
            .next_corner_toward(walker)
            .filter(|(n, _, _)| *n == node)
        else {
            return Vec::new();
        };
        let here = me.pose.position;
        let line = (here, Vec3::new(aim[0], here.y, aim[1]));
        self.keep_in_place();
        self.unstuck
            .ladder
            .make_way_for(&mut self.runner, &self.town, walker, line)
    }

    /// #7637: `body`, whose form's walk toward `goal` (its leg's end, `body`'s frame) the world just ended
    /// `walk.blocked` (C21), steps back out of every body's room it stopped in, as a walk refused `goal-unreachable` or
    /// timed out does ([`sim::unstick::Ladder::step_back`], #5711): at its walking speed in a straight line on legal
    /// ground, at most `BACK_MAX`, never nearer another body on the way; it stays where it is when it has that room
    /// already or no such point is found. Two bodies whose walks to neighbouring places block each other so never
    /// rest inside each other's room. A body that takes part in anything with others ([`sim::host::Runner::takes_part`])
    /// is never stepped: what it takes part in keeps it. The step is recorded on the ladder as a step aside, which
    /// the world writes as the ladder's other rungs. Returns where it stood and where it is carried to.
    pub fn step_out_blocked(&mut self, body: Id, goal: Vec3) -> Option<(Vec3, Vec3)> {
        if self.runner.takes_part(body) {
            return None;
        }
        let from = self.runner.controller.body(body)?.pose.position;
        let to = self.unstuck.ladder.step_back(
            &mut self.runner,
            &self.town,
            body,
            body,
            WALK,
            goal,
            None,
        )?;
        Some((from, to))
    }

    /// Tells the runner which bodies a make-way never steps aside: each in a move of its own (a walk, a sit, a lie, a
    /// rise) or holding a seat (#6188).
    fn keep_in_place(&mut self) {
        let keep = &mut self.runner.in_place;
        keep.clear();
        keep.extend(self.live.keys().copied());
        keep.extend(self.slots.holding_bodies());
    }

    /// The move `body` is making of its own (a walk, or a walk to its place), by its intent, if any.
    pub fn moving(&self, body: Id) -> Option<Id> {
        self.live.get(&body).map(|(id, _)| *id)
    }

    /// Intent `id` ended (its Soul stopped it, its way was blocked, or its agent took control): its walk stops where
    /// the body is, now ([`Cut::Stopped`]). A sit, a lie or a rise is short and runs to its end, so a seat is never
    /// left half taken ([`Cut::Finishing`]): the world ends the act when its move ends. `None`: no move is going for it.
    pub fn cancel(&mut self, id: Id) -> Option<Cut> {
        self.end_move(id, false)
    }

    /// Intent `id`'s deadline passed (`act.timed-out`): as [`Bodies::cancel`], and a walk it stops is then stepped
    /// back out of any body's room it stopped in, as a walk refused `goal-unreachable` is (#5711, #6040). Only the
    /// deadline does this: a stop its Soul or its agent asked for leaves the body where it is (#5774).
    pub fn time_out(&mut self, id: Id) -> Option<Cut> {
        self.end_move(id, true)
    }

    fn end_move(&mut self, id: Id, step_back: bool) -> Option<Cut> {
        self.waiting.retain(|w| w.id != id);
        self.approach.remove(&id);
        let (&body, &(_, live)) = self.live.iter().find(|(_, (i, _))| *i == id)?;
        if !matches!(live, Live::Walk) {
            return Some(Cut::Finishing);
        }
        // #6040: read before the ending drops its ask and its place.
        let thing = self.runner.thing_of(body);
        let goal = self
            .runner
            .granted
            .get(&body)
            .copied()
            .or_else(|| self.walked_to.get(&id).and_then(|(_, p)| *p))
            .filter(|_| step_back);
        self.runner.end_order(body);
        if let Some(goal) = goal {
            let _ = self.unstuck.ladder.step_back(
                &mut self.runner,
                &self.town,
                body,
                id,
                WALK,
                goal,
                thing,
            );
        }
        self.live.remove(&body);
        self.walked_to.remove(&id);
        Some(Cut::Stopped)
    }

    /// Births into this world's controller (K10, C3 #3367): the births `life` takes at world time `now`, each body
    /// posed at a standing place of `standing` the town's ground holds.
    pub fn births(
        &mut self,
        life: &mut Life,
        now: Micros,
        standing: &impl Standing,
        family: &Family,
    ) -> Vec<Born> {
        let born = life.tick(now, &mut self.runner, &self.town.surfaces, standing, family);
        for b in &born {
            self.wind.add(b.body, now);
        }
        born
    }

    pub fn births_built(
        &mut self,
        life: &mut Life,
        now: Micros,
        standing: &impl Standing,
        family: &Family,
        build_of: &impl Fn(Id) -> Build,
    ) -> Vec<Born> {
        let born = life.tick_built(
            now,
            &mut self.runner,
            &self.town,
            standing,
            family,
            build_of,
        );
        for b in &born {
            self.town.set_class(b.body, build_of(b.soul).size);
            self.slots.admit(b.body, build_of(b.soul));
            // #5886: as `births` and `add_body` do; without it a body whose agent never acted after joining never wound down.
            self.wind.add(b.body, now);
        }
        born
    }

    /// Retires `soul`'s body by K10's one path at world time `at` ([`Life::retire`]): its seat freed, its timers and
    /// its run ended, the body out of the controller; and the intent it was moving for, if any, which then ends.
    pub fn retire(&mut self, life: &mut Life, soul: Id, at: Micros) -> R<(Retired, Option<Id>)> {
        let r = life.retire(
            soul,
            at,
            &mut self.runner,
            &mut self.slots,
            &mut self.moves,
            &mut self.due,
        )?;
        let open = self.live.remove(&r.body).map(|(intent, _)| intent);
        if let Some(i) = open {
            self.walked_to.remove(&i);
            self.away_of.remove(&i);
            self.approach.remove(&i);
        }
        for w in self.waiting.iter().filter(|w| w.body == r.body) {
            self.approach.remove(&w.id);
        }
        self.slots.forget_build(r.body);
        self.logged.remove(&r.body);
        self.crossed.remove(&r.body);
        self.shown.remove(&r.body);
        self.motion_starts.remove(&r.body);
        self.wind.remove(r.body);
        self.wind_moves.remove(&r.body);
        self.sleeping.remove(&r.body);
        self.place_moves.retain(|(_, b), _| *b != r.body);
        self.places_off.retain(|(_, b), _| *b != r.body);
        Ok((r, open))
    }
}

/// `id` placed on `floor` at `at`, else at the floor's nearest legal point to it by the walk-out's rule
/// (`sim::ground::exits::nearest`): a point it may stand on, placed there at once (a restart, not a move), or
/// `off-surface` when the floor holds none for its build. Never ground sealed off from the main ground (`floors`'
/// [`sim::mover::Floors::sealed`]: a pocket no walk from outside reaches), so a restart never shuts a body in.
pub fn legal_near(
    floors: &dyn sim::mover::Floors,
    floor: &sim::mover::Surface,
    id: Id,
    frame: Frame,
    at: Vec3,
    facing: Quat,
    build: Build,
) -> R<Moved> {
    let sealed = |p: Vec3| floors.sealed(frame.node, p, build);
    if !sealed(at)
        && let Ok(b) = floor.place_built(id, frame, at, facing, build)
    {
        return Ok(b);
    }
    let (_, to) = sim::ground::exits::nearest_where(floor.pieces(), at, &|p| !sealed(p))
        .ok_or_else(|| Refusal {
            name: "off-surface",
            detail: format!("({}, {}) µm: no legal point on its floor", at.x, at.z),
        })?;
    floor.place_built(id, frame, to, facing, build)
}

/// The wind-down's view of the world (B16, #2751): the bodies as the controller holds them and the open ground.
struct WindGround<'a> {
    b: &'a Bodies,
}

/// How near another body a spot may be, µm: room to stand, and room to lie down.
const ROOM: i64 = 800_000;
const ROOM_LYING: i64 = 1_500_000;
/// How far from where the log had it a restart looks for a clear point, µm.
const RESTART_SEARCH: i64 = 5_000_000;

impl Ground for WindGround<'_> {
    fn at(&self, body: Id) -> Option<[i64; 2]> {
        let p = self.b.runner.controller.body(body)?.pose;
        if !matches!(p.support, Support::Surface { .. }) || p.frame.slot.is_some() {
            return None;
        }
        if p.frame.node == self.b.town.ground {
            return Some([p.position.x, p.position.z]);
        }
        // On a building's floor: where that is on the open ground.
        let place = self
            .b
            .town
            .buildings
            .iter()
            .find(|bl| bl.floors.contains_key(&p.frame.node))?
            .place;
        let q = place.point(p.position).ok()?;
        Some([q.x, q.z])
    }

    fn held(&self, body: Id) -> bool {
        let c = &self.b.runner.controller;
        self.b.orders.open(body).is_some()
            || self.b.waiting.iter().any(|w| w.body == body)
            || self
                .b
                .live
                .get(&body)
                .is_some_and(|(id, _)| self.b.wind_moves.get(&body) != Some(id))
            || c.carried(body)
            || c.carrying(body).is_some()
    }

    fn walking(&self, body: Id) -> bool {
        self.b.wind_moves.get(&body).is_some_and(|id| {
            self.b
                .live
                .get(&body)
                .is_some_and(|(i, l)| i == id && matches!(l, Live::Walk))
        })
    }

    fn aboard(&self, body: Id) -> bool {
        self.b.runner.controller.body(body).is_some_and(|m| {
            matches!(
                m.pose.support,
                Support::Track | Support::Volume { .. } | Support::None
            )
        })
    }

    fn clear(&self, p: [i64; 2], lying: bool) -> bool {
        let room = if lying { ROOM_LYING } else { ROOM };
        self.outdoors(p)
            && self.b.runner.controller.bodies().all(|m| {
                let q = m.pose.position;
                m.pose.frame.node != self.b.town.ground
                    || (i128::from(q.x - p[0])).pow(2) + (i128::from(q.z - p[1])).pow(2)
                        >= i128::from(room).pow(2)
            })
    }

    fn outdoors(&self, p: [i64; 2]) -> bool {
        let ground = self.b.town.ground;
        self.b.town.surfaces.get(&ground).is_some_and(|s| {
            let frame = Frame {
                node: ground,
                slot: None,
            };
            s.place(
                ground,
                frame,
                Vec3::new(p[0], 0, p[1]),
                replica::pose::Quat::IDENTITY,
            )
            .is_ok()
        })
    }

    fn centre(&self) -> [i64; 2] {
        let mut n = 0i128;
        let (mut x, mut z) = (0i128, 0i128);
        for bl in &self.b.town.buildings {
            x += i128::from(bl.place.pos.x);
            z += i128::from(bl.place.pos.z);
            n += 1;
        }
        if n == 0 {
            return [0, 0];
        }
        [
            i64::try_from(x / n).unwrap_or(0),
            i64::try_from(z / n).unwrap_or(0),
        ]
    }
}

fn asleep_shape() -> SkillShape {
    SkillShape {
        name: Name::new("souls:asleep").unwrap_or_else(|| unreachable!("a literal name")),
        claims: vec![Want::All(Class::Locomotion)],
        blocks: vec![],
        cancelled_by: vec![],
    }
}

impl Bodies {
    /// The wind-down's moves due at body time `at` (B16): each through the moves every intent takes (a rise, N7's
    /// walk to a point on the open ground), or a lie where the body stands; each written as the world's record.
    /// Nothing is read when nothing is due: a sleeping body costs no tick time.
    fn wind_step(&mut self, at: Micros) {
        if self.wind.next().is_none_or(|t| t > at) {
            return;
        }
        let mut wind = std::mem::take(&mut self.wind);
        let orders = wind.step(at, &WindGround { b: self });
        self.wind = wind;
        for o in orders {
            self.wind_do(&o, at);
        }
    }

    fn wind_do(&mut self, o: &Order, at: Micros) {
        let body = o.body;
        for d in &o.what {
            match *d {
                Do::Stop => {
                    if let Some(id) = self.wind_moves.remove(&body) {
                        self.cancel(id);
                    }
                }
                Do::Stand => {
                    self.wake_ground(body);
                    if self.slots.held_by(body).is_some() {
                        self.wind_move(body, Ask::Rise);
                    }
                }
                Do::Walk([x, z]) => {
                    let node = self.town.ground;
                    self.wind_move(
                        body,
                        Ask::Walk {
                            node,
                            point: Some(Vec3::new(x, 0, z)),
                            gait: None,
                        },
                    );
                }
                Do::Lie => self.lie_ground(body),
            }
        }
        if let Some(s) = self.wind.state(body) {
            let e = wind_down::record(o, s, at, 0);
            self.wind_log.push(e);
        }
    }

    /// A walk the world starts for `body` to `to` on `node`, in its axes, under `id` (0.135 G3): N7's walk as an
    /// intent's, but nothing else is committed with it, so no other body's waiting sit, lie or rise result is taken or
    /// lost (that is [`Bodies::start`]'s, with its answers). Its place is one of `activity`'s: the spot tables keep no
    /// room between two places of one activity, as its def spaced them (#5605: holding hands, 0.5 m apart).
    fn walk_own(&mut self, body: Id, node: Id, to: Vec3, id: Id, activity: Id) -> R<()> {
        let goal = self.goal(None, body, node, Some(Vec3::new(to.x, 0, to.z)));
        self.replace(body);
        let mut walk = Box::new(Route::sent(WALK, self.runner.tick));
        // #7475: it ends on its place, not up to a spot's reach short of it.
        walk.spot_within = skills::route::ON_SPOT;
        let r = goal.and_then(|g| self.runner.send(body, walk, g, id));
        if r.is_ok() {
            // A failed walk must not relabel an earlier grant under the same join.
            self.runner.places_of([(id, activity)]);
            self.live.insert(body, (id, Live::Walk));
        }
        r
    }

    /// The place walks under way, by (activity, body) (0.135 G3): one whose member has left its activity ends where
    /// it stands at the next [`Bodies::take_places`].
    pub fn place_walks(&self) -> BTreeSet<(Id, Id)> {
        self.place_moves.keys().copied().collect()
    }

    /// A displaced grant needs a pass without a walk before the same place
    /// can be requested again. The activity still owns that exact request.
    pub(crate) fn retrying_place(&self, activity: Id, body: Id, point: Vec3) -> bool {
        self.places_off.get(&(activity, body)) == Some(&point)
    }

    /// A holder who moved with a part no longer occupies its pickup. The
    /// original target and the granted place can differ on crowded ground.
    pub(crate) fn release_vacated_pickup(&mut self, parent: Id, body: Id, join: Id) {
        if let Some((target, _)) = self.runner.asks.get(&body)
            && let Some(grant) = self.runner.granted.get(&body)
            && let Some(m) = self.runner.controller.body(body)
            && m.pose.frame.slot.is_none()
            && sim::index::place_of(m).0 == target.node
            && [target.point(), *grant]
                .into_iter()
                .all(|p| place_gap(m.pose.position, p) > i128::from(ON_PLACE))
        {
            self.release_pickup(parent, body, join);
        }
    }

    /// Only a finished walk to the parent pickup can go, never a child or a new order.
    pub(crate) fn release_pickup(&mut self, parent: Id, body: Id, join: Id) {
        if self.moving(body).is_none()
            && !self.asking(body)
            && !self.runner.running(body)
            && self.runner.thing_of(body) == Some(parent)
            && self
                .runner
                .asks
                .get(&body)
                .is_some_and(|(_, by)| *by == join)
            && self.runner.granted.contains_key(&body)
        {
            self.runner.end_order(body);
        }
    }

    /// End a withdrawn place walk only while it still owns the body. Another order may have replaced it.
    pub(crate) fn retain_place_walks(&mut self, keep: impl Fn(Id, Id, Option<Id>) -> bool) {
        self.place_moves.retain(|&(a, body), (id, _, joined, _)| {
            if keep(a, body, joined.then_some(*id)) {
                return true;
            }
            if self.live.get(&body).is_some_and(|(i, _)| *i == *id) {
                self.runner.end_order(body);
                self.live.remove(&body);
            }
            false
        });
    }

    /// Members taking their places (0.135 G3, `sim::activity::places`): `(activity, body, Soul, node, place,
    /// facing)`, the place in `node`'s axes. Each walks there by the path every walk intent takes
    /// ([`Bodies::start`]), as its Soul's own, then turns to its facing; one already within 1 cm ([`skills::route::ON_SPOT`]) only turns. A seated
    /// member, or one no longer on `node`, is placed where it is. A walk to a place no longer in `todo` (its member
    /// left) ends.
    ///
    /// #7044: a member has taken its place only when it stands on it (within [`ON_PLACE`]). A walk the spot tables
    /// grant another spot than its place (a spot rings out, an overflow point: something that stays keeps the place)
    /// is ended where the member stands, so nobody is walked away from its place. A member whose walk ended off its
    /// place, or could not start (a move holds its legs), waits where it stands until its activity's other place
    /// walks have ended, then walks again, together with every other member still off its place: a co-member that
    /// stood on its place has by then walked to its own, and those walking together keep no place from each other.
    /// They walk again at once while each time brings another member onto its place; when it brings none, after
    /// [`WALK_AGAIN_AFTER`] (a co-member whose legs a move holds is free soon) and then twice as long each time, and
    /// at most [`PLACES_AGAIN`] such times in a row. Then what keeps them off stays (a body of no activity at rest, a
    /// thing): each keeps where it stands, reported `off`, and the activity goes on without waiting for it. A place is
    /// a target, never a constraint.
    ///
    /// Returns the members whose taking has ended, by (activity, body): placed, or left off their places.
    pub fn take_places(&mut self, todo: &[(Id, Id, Id, Id, Vec3, Quat)]) -> Taken {
        self.take_places_by(todo, &BTreeMap::new()).0
    }

    /// [`Bodies::take_places`], each member named in `joins` (by activity and body) walking under the intent there,
    /// its join, rather than one of its own: the fifth order (`crate::engine::steps`). Also returns the place walks it
    /// started, by (activity, body).
    pub fn take_places_by(
        &mut self,
        todo: &[(Id, Id, Id, Id, Vec3, Quat)],
        joins: &BTreeMap<(Id, Id), Id>,
    ) -> (Taken, Vec<(Id, Id)>) {
        self.retain_place_walks(|a, b, _| todo.iter().any(|t| (t.0, t.1) == (a, b)));
        self.places_off
            .retain(|k, _| todo.iter().any(|t| (t.0, t.1) == *k));
        self.places_again
            .retain(|a, _| todo.iter().any(|t| t.0 == *a));
        // A resend of the same order keeps its granted spot. Give the planner one pass without
        // the displaced ask before the activity retries under that same join (#8308).
        let mut released = BTreeSet::new();
        let (mut out, mut walked) = (Taken::default(), Vec::new());
        for &(activity, body, _, node, to, facing) in todo {
            let key = (activity, body);
            let Some(m) = self.runner.controller.body(body) else {
                out.placed.push(key);
                continue;
            };
            if m.pose.frame.slot.is_some() || sim::index::place_of(m).0 != node {
                out.placed.push(key);
                continue;
            }
            let gap = place_gap(m.pose.position, to);
            // On it (`ON_SPOT`, where a walk to it ends): a member farther walks, so two members end at most twice that
            // off the distance their places keep (0.134 item 5, #7475), whatever order they came in.
            let mut on = gap <= i128::from(skills::route::ON_SPOT);
            if let Some(&(id, goal, joined, began)) = self.place_moves.get(&key) {
                let live = self.live.get(&body).is_some_and(|(i, _)| *i == id);
                let displaced = self
                    .runner
                    .granted
                    .get(&body)
                    .map(|g| place_gap(*g, goal))
                    .filter(|&distance| distance > i128::from(ON_PLACE));
                if live || self.waiting.iter().any(|w| w.id == id) {
                    // Granted a spot off its place and no nearer it than the member stands: the walk ends here. One
                    // granted a nearer spot (its place kept by a wider body's room) walks to it, and ends off its place.
                    let stands = place_gap(m.pose.position, goal);
                    // When the arrangement changes, keep a grant that still fits or
                    // brings the member nearer the new place (#8383). End an obsolete
                    // walk only once no farther from the old place than it began.
                    let obsolete = goal != to
                        && stands <= began
                        && self
                            .runner
                            .granted
                            .get(&body)
                            .is_some_and(|g| place_gap(*g, to) > gap.max(i128::from(ON_PLACE)));
                    let astray = obsolete
                        || self.runner.overflow.contains(&body)
                        || displaced.is_some_and(|distance| distance >= stands);
                    if !(live && astray) {
                        continue;
                    }
                    self.runner.end_order(body);
                    self.live.remove(&body);
                    self.place_moves.remove(&key);
                    if goal == to {
                        // An overflow without a grant has no spot to release and retries at once.
                        if joined && displaced.is_some() {
                            released.insert(activity);
                        }
                        self.places_off.insert(key, to);
                        continue;
                    }
                } else {
                    self.place_moves.remove(&key);
                    // Its walk to this place ended: on it, or off it. One to an earlier place (the shape changed
                    // under it, #6481) walks on to this one.
                    if goal == to {
                        on = gap <= i128::from(ON_PLACE);
                        if !on {
                            // A finished walk can still hold the spot it reached. Only its
                            // own displaced grant may go, never a newer order's.
                            if joined
                                && self.moving(body).is_none()
                                && !self.runner.running(body)
                                && self.runner.asks.get(&body).is_some_and(|(_, by)| *by == id)
                                && displaced.is_some()
                            {
                                self.runner.end_order(body);
                                released.insert(activity);
                            }
                            self.places_off.insert(key, to);
                            continue;
                        }
                    }
                }
            }
            if !on {
                // Off this very place after a walk to it: it waits for its activity's other place walks to end.
                if self.places_off.get(&key) == Some(&to) {
                    continue;
                }
                self.places_again.remove(&activity);
                self.place_walk(key, node, to, joins.get(&key).copied(), &mut walked);
                continue;
            }
            self.places_off.remove(&key);
            // Arrived: turn to the place's facing, by a driver of its legs.
            let c = &mut self.runner.controller;
            let turn = SkillShape {
                name: Name::new("souls:take-place").unwrap_or_else(|| unreachable!("a name")),
                claims: vec![Want::All(Class::Locomotion)],
                blocks: Vec::new(),
                cancelled_by: Vec::new(),
            };
            if let Ok(d) = c.claim(body, &turn) {
                let _ = c.set(body, d, Part::Facing(facing));
                let _ = c.release(body, d);
                self.logged.remove(&body);
            }
            out.placed.push(key);
        }
        // The members off their places walk again together, once no place walk of their activity is under way.
        let waiting: BTreeSet<Id> = self.places_off.keys().map(|(a, _)| *a).collect();
        for activity in waiting {
            if released.contains(&activity) || self.place_moves.keys().any(|(a, _)| *a == activity)
            {
                continue;
            }
            let off: Vec<(Id, Id)> = self
                .places_off
                .keys()
                .filter(|(a, _)| *a == activity)
                .copied()
                .collect();
            let now = self.runner.now;
            let idle = match self.places_again.get(&activity) {
                // The last walks brought a member onto its place: again at once.
                Some(&(n, _, _)) if off.len() < n => 0,
                Some(&(_, idle, _)) if idle >= PLACES_AGAIN => {
                    self.places_again.remove(&activity);
                    for key in off {
                        self.places_off.remove(&key);
                        out.off.push(key);
                    }
                    continue;
                }
                Some(&(_, idle, at)) if now - at < WALK_AGAIN_AFTER << idle => continue,
                Some(&(_, idle, _)) => idle + 1,
                None => 0,
            };
            self.places_again.insert(activity, (off.len(), idle, now));
            for key in off {
                if let Some(&(_, _, _, node, to, _)) = todo.iter().find(|t| (t.0, t.1) == key) {
                    self.places_off.remove(&key);
                    self.place_walk(key, node, to, joins.get(&key).copied(), &mut walked);
                }
            }
        }
        (out, walked)
    }

    /// Starts the walk of member `key` (activity, body) to its place `to` on `node` ([`Bodies::take_places`]); one
    /// that cannot start (a move holds the member's legs) leaves it off its place. It walks under `by` when given.
    fn place_walk(
        &mut self,
        key: (Id, Id),
        node: Id,
        to: Vec3,
        by: Option<Id>,
        walked: &mut Vec<(Id, Id)>,
    ) {
        let (activity, body) = key;
        let started = by.or_else(|| self.mint.mint().ok()).and_then(|id| {
            let began = place_gap(self.runner.controller.body(body)?.pose.position, to);
            self.walk_own(body, node, to, id, activity).ok()?;
            Some((id, began))
        });
        match started {
            Some((id, began)) => {
                self.place_moves.insert(key, (id, to, by.is_some(), began));
                walked.push(key);
            }
            None => {
                self.places_off.insert(key, to);
            }
        }
    }

    /// #5759: seated `body`, whose Soul's client is away too long (`crate::away`), stands up as the wind-down stands a
    /// body ([`Do::Stand`]): the world's rise, by the path every rise takes ([`Bodies::start`]), so its seat is freed
    /// through the slots. It is no move of the wind-down's, so the rule never holds it. Returns what that start
    /// answered, for the caller to answer: other intents' sits and rises it committed among them.
    /// #5774: a body held standing in a standing slot (a speaker at its lectern) steps off it onto the slot's own point,
    /// where the next Soul to take the slot goes: once off, it walks back ([`Bodies::step_back_now`]).
    pub fn stand_away(&mut self, body: Id) -> Vec<(Id, R<()>)> {
        if self.slots.held_by(body).is_none() {
            return Vec::new();
        }
        let back = self.away_from(body);
        let Ok(id) = self.mint.mint() else {
            return Vec::new();
        };
        let started = self.start(vec![(
            id,
            Asked {
                body,
                actor: Actor::World,
                ask: Ask::Rise,
                fallbacks: Vec::new(),
            },
        )]);
        // A rise under way is answered when it is committed, not here: only one refused now is left out.
        if let Some(back) = back
            && !started.iter().any(|(i, r)| *i == id && r.is_err())
        {
            self.step_back.insert(body, back);
        }
        started
    }

    /// What `body`, held standing in a standing slot, steps back from once off it (#5774): the slot's floor, the
    /// slot's thing where it stands on that floor (else the slot's point), and the way the slot faces, for a body that
    /// steps off onto that very point. `None` for a seat or a bed.
    fn away_from(&self, body: Id) -> Option<StepBack> {
        let standing = self
            .slots
            .seated()
            .iter()
            .any(|&(b, _, s)| b == body && s == Stance::Stand);
        if !standing {
            return None;
        }
        let at = self.slots.held_place(body)?;
        let tree = &self.town.tree;
        let centre = tree
            .handle(at.thing)
            .and_then(|h| tree.node(h))
            .filter(|n| n.parent() == Some(at.floor))
            .and_then(|n| n.place())
            .map_or(at.point, |p| p.position);
        let f = at.facing.rotate(Vec3::new(0, 0, 1_000_000)).ok()?;
        Some(StepBack {
            floor: at.floor,
            centre,
            facing: [f.x, f.z],
        })
    }

    /// Where `body`, off its standing slot at `here` on its floor, walks back to (#5774): [`STEP_BACK`] on, away from
    /// the slot's thing (where it stands minus where the thing is; against the slot's facing when that is nil), else
    /// to the left or the right of that, the first a body may stand on. `None` with none of the three.
    fn back_to(&self, body: Id, here: Vec3, s: &StepBack) -> Option<Vec3> {
        let floor = self.town.surfaces.get(&s.floor)?;
        let frame = Frame {
            node: s.floor,
            slot: None,
        };
        let (dx, dz) = (
            i128::from(here.x - s.centre.x),
            i128::from(here.z - s.centre.z),
        );
        let len = (dx * dx + dz * dz).isqrt();
        let [ux, uz] = if len == 0 {
            [-s.facing[0], -s.facing[1]]
        } else {
            [
                i64::try_from(dx * 1_000_000 / len).ok()?,
                i64::try_from(dz * 1_000_000 / len).ok()?,
            ]
        };
        [[ux, uz], [uz, -ux], [-uz, ux]]
            .into_iter()
            .map(|[x, z]| {
                Vec3::new(
                    here.x + x * STEP_BACK / 1_000_000,
                    0,
                    here.z + z * STEP_BACK / 1_000_000,
                )
            })
            .find(|&p| floor.place(body, frame, p, Quat::IDENTITY).is_ok())
    }

    /// #5774: each body [`Bodies::stand_away`] lifted out of a standing slot, off it now and its rise ended, walks back
    /// by the walk every walk intent takes (its planner's way, no crossing), the world's, with nothing else committed
    /// with it. One still held (its rise refused or not yet off) waits; one whose walk cannot start stays where it is.
    fn step_back_now(&mut self) {
        // Moving: its rise under way or waiting, or the world carrying it down off the slot (#5669).
        let moving = |b: &Id| {
            self.live.contains_key(b)
                || self.waiting.iter().any(|w| w.body == *b)
                || self.runner.controller.carried(*b)
        };
        let off: Vec<(Id, StepBack)> = self
            .step_back
            .iter()
            .filter(|(b, _)| self.slots.held_by(**b).is_none() && !moving(b))
            .map(|(b, s)| (*b, *s))
            .collect();
        for (body, s) in off {
            self.step_back.remove(&body);
            let Some(here) = self
                .runner
                .controller
                .body(body)
                .filter(|m| m.pose.frame.node == s.floor && m.pose.frame.slot.is_none())
                .map(|m| m.pose.position)
            else {
                continue;
            };
            let Some(to) = self.back_to(body, here, &s) else {
                continue;
            };
            let Ok(id) = self.mint.mint() else { continue };
            let goal = self.goal(None, body, s.floor, Some(to));
            self.replace(body);
            let walk = Box::new(Route::sent(WALK, self.runner.tick));
            if goal
                .and_then(|g| self.runner.send(body, walk, g, id))
                .is_ok()
            {
                self.live.insert(body, (id, Live::Walk));
            }
        }
        // A body whose rise ended with it still held (refused) is no longer lifted: nothing is left in hand.
        let moving = |b: &Id| {
            self.live.contains_key(b)
                || self.waiting.iter().any(|w| w.body == *b)
                || self.runner.controller.carried(*b)
        };
        let stuck: Vec<Id> = self
            .step_back
            .keys()
            .filter(|b| self.slots.held_by(**b).is_some() && !moving(b))
            .copied()
            .collect();
        for body in stuck {
            self.step_back.remove(&body);
        }
    }

    /// One move of the rule's, by the path every move intent takes ([`Bodies::start`]), under a fresh id.
    fn wind_move(&mut self, body: Id, ask: Ask) {
        let Ok(id) = self.mint.mint() else { return };
        let started = self.start(vec![(
            id,
            Asked {
                body,
                actor: Actor::World,
                ask,
                fallbacks: Vec::new(),
            },
        )]);
        if started.iter().all(|(_, r)| r.is_ok()) {
            self.wind_moves.insert(body, id);
        }
    }

    /// The body lies down where it stands on the ground and is held lying, with no end.
    fn lie_ground(&mut self, body: Id) {
        if self.sleeping.contains_key(&body) || self.slots.held_by(body).is_some() {
            return;
        }
        let c = &mut self.runner.controller;
        if let Ok(d) = c.claim(body, &asleep_shape()) {
            if c.set(body, d, Part::Stance(Stance::Lie)).is_ok() {
                self.sleeping.insert(body, d);
                // Its row carries the lying stance from this tick.
                self.logged.remove(&body);
            } else {
                let _ = c.release(body, d);
            }
        }
    }

    /// A body the rule held lying stands where it is.
    fn wake_ground(&mut self, body: Id) {
        if let Some(d) = self.sleeping.remove(&body) {
            let _ = self.runner.controller.release(body, d);
            self.logged.remove(&body);
        }
    }

    /// Its agent acted at `now` (B16 A2): a body the rule held is let go on this tick, its walk stopped where it is and
    /// its lie ended, so the act runs; the world writes that it woke.
    pub fn agent_acted(&mut self, body: Id, now: Micros) {
        // #5774: a Soul back during its away step off keeps control: the world does not walk it back.
        self.step_back.remove(&body);
        if self.wind.acted(body, now).is_none() {
            return;
        }
        if let Some(id) = self.wind_moves.remove(&body) {
            self.cancel(id);
        }
        self.wake_ground(body);
        if let Some(s) = self.wind.state(body) {
            let o = Order {
                body,
                phase: Phase::Woken,
                what: Vec::new(),
            };
            self.wind_log.push(wind_down::record(&o, s, now, 0));
        }
    }

    /// Restart (B16): the rule rebuilt from the records and agent acts replayed (`body_of` names a Soul's body), every
    /// body in the controller; a body asleep lies down again where it was.
    /// A body `placed` has lying on the ground (only the rule lays one there) with no record since the checkpoint is
    /// asleep.
    pub fn wind_resume<'a>(
        &mut self,
        effects: impl IntoIterator<Item = &'a Effect>,
        body_of: impl Fn(Id) -> Option<Id>,
        placed: &Placed,
        now: Micros,
        since: Micros,
        born: &BTreeMap<Id, Micros>,
    ) {
        let ids: Vec<Id> = self.runner.controller.ids().collect();
        self.wind
            .resume_since(effects, body_of, ids.iter().copied(), now, since, born);
        for (body, (pose, stance)) in placed {
            if *stance == Some(Stance::Lie)
                && matches!(pose.support, Support::Surface { .. })
                && self.wind.state(*body).is_some_and(|s| s.wander.is_none())
            {
                self.wind
                    .asleep(*body, [pose.position.x, pose.position.z], now);
            }
        }
        for body in ids {
            if self.wind.state(body).is_some_and(|s| s.slept) {
                self.lie_ground(body);
            }
        }
    }
}

/// What ending an intent did to its move ([`Bodies::cancel`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// Its walk stopped where the body stands.
    Stopped,
    /// Its sit, lie or rise runs to its end, a few seconds at most.
    Finishing,
}

/// A bare sit, lie or rise of `body` as a record for viewers (P4d D6): the `souls:form-move` event a form's move
/// writes, with the body (2) and the move's record `r` (3), its target the seat's thing; the world's, to everyone.
fn seat_move(at: Micros, body: Id, r: &replica::moves::MoveRecord) -> Effect {
    use replica::effects::{Body, Cause, Envelope, Event, Rest};
    Effect {
        envelope: Envelope {
            sequence: 0,
            at,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: body,
        },
        body: Body::Changes(Vec::new()),
        events: Some(vec![Event {
            name: Name::new("souls:form-move").unwrap_or_else(|| unreachable!("a name")),
            fields: BTreeMap::from([
                (2, body.to_value()),
                (3, sim::forms::as_bytes(r.to_value())),
            ]),
            changes: Vec::new(),
            rest: Rest::new(),
        }]),
        rest: Rest::new(),
    }
}

/// #8513: the world beside the walking map, for a walk that names a thing: the tree every take, set-down, move and
/// create is written in, and the kinds whose contents stay out of sight. Where a thing is, how far it is and which way
/// a body turns to it are read here; what can be stood on and walked through is read from the walking map alone.
struct World<'a> {
    tree: &'a Tree,
    closed: &'a crate::closed::Closed,
}

impl World<'_> {
    /// Whether `node` is in a closed container at any depth that `body`'s Soul does not see into by the container's
    /// own rule ([`crate::closed::Closed::hides_from`], #8812): for a walk, a node the asker's copy does not have. The
    /// one who put it there is told so too (that is known only to the sync thread).
    fn hides(&self, node: Id, body: Id) -> bool {
        self.closed.hides_from(self.tree, node, body)
    }
}

/// Where a thing is now ([`Bodies::thing_now`]).
enum ThingAt {
    /// In the hand of this body, at any depth (in a bag it holds).
    Held(Id),
    /// The middle of its shape, in the node a body beside it stands in.
    At(Target),
}

/// The refusal of a walk to a node out of the asker's sight: the name and words a node that is not in the world gets
/// (`replica::select`), so nothing tells the two apart.
fn out_of_copy(node: Id) -> Refusal {
    refusal("node-missing", node)
}

fn refusal(name: &'static str, node: Id) -> Refusal {
    Refusal {
        name,
        detail: replica::world_model::show(node),
    }
}

/// The form questions to send in batch `next` (S8): one question per cursor out at the planner at a time. While one
/// is out (sent in a batch at or after `taken`), the cursor's question is not sent, whatever its generation: a body
/// nudged while it waits asks a new generation every tick, and each would be a full search. Once that batch has been
/// taken, the cursor's current question goes (its form queues it each tick until answered); a stale generation's
/// answer is refused where it is read (`Planning::receive`). A question whose answer of the same generation has come
/// back and waits in `answered` for its form to read it (later in the tick: the form's queue is last tick's) is not
/// sent again either.
pub(crate) fn fresh_forms(
    out: &mut BTreeMap<FormKey, (u64, u64)>,
    questions: BTreeMap<FormKey, FormQuestion>,
    answered: &BTreeMap<FormKey, FormAnswer>,
    taken: u64,
    next: u64,
) -> Vec<FormQuestion> {
    out.retain(|_, (_, sent)| *sent >= taken);
    questions
        .into_values()
        .filter(|q| {
            if out.contains_key(&q.key)
                || answered
                    .get(&q.key)
                    .is_some_and(|a| a.generation == q.generation)
            {
                return false;
            }
            out.insert(q.key, (q.generation, next));
            true
        })
        .collect()
}

#[cfg(test)]
mod map_tests {
    use super::*;
    use replica::apply::Replica;
    use replica::edit::{Edit, Op, Ref};
    use replica::effects::{
        Actor, Body as EffectBody, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest,
    };
    use replica::encode::encode;
    use replica::world_model::Audience;

    /// A large body at rest on the open ground far from the floor an edit changes, the edit prepared with it (a body of
    /// a size other than the standard one is checked against every edit), then `then` done before it is confirmed: what
    /// the check says.
    fn said_after(then: impl FnOnce(&mut Bodies, Id)) -> replica::edit::Refused {
        let imported = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let (ground, floor) = (imported.nodes["ground"], imported.nodes["building/floor-0"]);
        let rules = imported.rules;
        let header = import_eden::header(imported.nodes["world"], &rules).unwrap();
        let version = imported.tree.next();
        let live = Replica::restored(header.clone(), imported.tree, version);
        let mut town = Town::new(
            live.tree().frozen(),
            ground,
            sim::links::Doors::new(header, rules.clone(), version),
        )
        .unwrap();
        town.prepare_classes([Size::Large]).unwrap();
        let body = Id::new(Scope([0x56; 16]), 1).unwrap();
        let build = Build {
            size: Size::Large,
            ..Build::STANDARD
        };
        let at = Vec3::new(-40_000_000, 0, 30_000_000);
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let moved = town.surfaces_for(Size::Large).unwrap()[&ground]
            .place_built(body, frame, at, Quat::IDENTITY, build)
            .unwrap();
        let of = |n: Id| town.tree.handle(n).unwrap();
        let edited = sim::ground::scene::xform_to(&town.tree, of(floor), of(ground))
            .unwrap()
            .point(Vec3::ZERO)
            .unwrap();
        let apart = sim::spots::flat(at, edited);
        assert!(apart > 30_000_000, "far from the edited floor: {apart} µm");
        let mut bodies = Bodies::new(town, 50_000).unwrap();
        let legs = replica::bodies::Resource {
            name: Name::new("souls:legs").unwrap(),
            class: Class::Locomotion,
            slot: None,
        };
        let family = Family {
            name: Name::new("souls:humanoid").unwrap(),
            resources: vec![legs],
        };
        bodies.add_body_built(family, moved, build).unwrap();
        let creator = Id::new(Scope([0x95; 16]), 1).unwrap();
        let edit = Edit {
            claim: None,
            intent: Id::new(Scope([0x95; 16]), 2).unwrap(),
            actor: Actor::Creator(creator),
            planned: live.version(),
            ops: vec![Op::Set {
                node: Ref::Node(floor),
                field: import_eden::F_STAIRS,
                to: Value::Array(Vec::new()),
            }],
        };
        let world = replica::edit::World {
            creator,
            kinds: rules.kinds,
        };
        let checked = replica::edit::check(edit, &live, &world).unwrap();
        let known = sim::edit::safety::Known::of(&bodies.town);
        let planned = sim::edit::plan_on(checked, &live, &known).unwrap();
        let source = crate::buildsafe::MapBasis {
            version: live.version(),
            ground,
            stamp: Arc::clone(&bodies.form_map),
            basis: bodies.town.basis(),
        };
        let maps = crate::buildsafe::PreparedMaps::prepare_classes(
            &live,
            &planned,
            None,
            Minter::new(Scope([0x95; 16])),
            &[],
            &source,
            &BTreeMap::from([(body, Size::Large)]),
            &[bodies.runner.controller.build_basis(body).unwrap()],
        )
        .unwrap();
        assert_eq!(
            maps.rebinds.len(),
            1,
            "the far body is one it is checked against"
        );
        bodies.check_map(&maps).expect("nothing has changed yet");
        then(&mut bodies, body);
        bodies.check_map(&maps).unwrap_err()
    }

    #[test]
    fn i8744_a_far_body_that_begins_an_act_is_not_said_to_be_near() {
        let e = said_after(|bodies, body| {
            let wave = SkillShape {
                name: Name::new("souls:wave").unwrap(),
                claims: vec![Want::All(Class::Locomotion)],
                blocks: Vec::new(),
                cancelled_by: Vec::new(),
            };
            bodies.runner.controller.claim(body, &wave).unwrap();
        });
        assert_eq!(
            (e.name, e.detail.as_str()),
            (
                "edit.body-stale",
                "a body the act is checked against came, moved, or changed its size, stance or act while the act was \
                 prepared; next: ask again"
            )
        );
    }

    #[test]
    fn i8744_a_body_that_left_the_world_is_said_to_have_left() {
        let e = said_after(|bodies, body| assert!(bodies.runner.controller.remove(body)));
        assert_eq!(
            (e.name, e.detail.as_str()),
            (
                "edit.body-stale",
                "a body the act was checked against left the world while the act was prepared; next: ask again"
            )
        );
    }

    #[test]
    fn k18d_actual_live_edit_and_town_install_refuse_atomically() {
        let mut imported = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        imported.rules.kinds.extend(
            replica::world_model::parse_kinds(&format!(
                "{{1: \"souls:place\", 2: \"place\", 11: [\"{}\"]}}",
                import_eden::GROUND,
            ))
            .unwrap(),
        );
        let root = imported.nodes["world"];
        let ground = imported.nodes["ground"];
        let floor = imported.nodes["building/floor-0"];
        let door = imported.nodes["door-building-narrow"];
        let rules = imported.rules;
        let header = import_eden::header(root, &rules).unwrap();
        let version = imported.tree.next();
        let mut live = Replica::restored(header.clone(), imported.tree, version);
        let town = Town::new(
            live.tree().frozen(),
            ground,
            sim::links::Doors::new(header, rules.clone(), version),
        )
        .unwrap();
        let mut bodies = Bodies::new(town, 50_000).unwrap();
        let creator = Id::new(Scope([0x95; 16]), 1).unwrap();
        let world = replica::edit::World {
            creator,
            kinds: rules.kinds,
        };
        let edit = Edit {
            claim: None,
            intent: Id::new(Scope([0x95; 16]), 2).unwrap(),
            actor: Actor::Creator(creator),
            planned: live.version(),
            ops: vec![Op::Set {
                node: Ref::Node(floor),
                field: import_eden::F_STAIRS,
                to: Value::Array(Vec::new()),
            }],
        };
        let checked = replica::edit::check(edit, &live, &world).unwrap();
        let planned =
            sim::edit::plan_on(checked, &live, &sim::edit::safety::Known::of(&bodies.town))
                .unwrap();
        let minter = Minter::new(Scope([0x95; 16]));
        let source = crate::buildsafe::MapBasis {
            version: live.version(),
            ground,
            stamp: Arc::clone(&bodies.form_map),
            basis: bodies.town.basis(),
        };
        let mut invalid =
            crate::buildsafe::PreparedMaps::prepare(&live, &planned, minter.clone(), &[], &source)
                .unwrap();
        let refused =
            crate::buildsafe::PreparedMaps::prepare(&live, &planned, minter.clone(), &[], &source)
                .unwrap();
        let stale =
            crate::buildsafe::PreparedMaps::prepare(&live, &planned, minter.clone(), &[], &source)
                .unwrap();
        let mut bad = (*invalid.part).clone();
        let EffectBody::Changes(changes) = &mut bad.effects[0].body else {
            unreachable!()
        };
        changes[0].change = Change::Set {
            node: Id::new(Scope([0x96; 16]), 999).unwrap(),
            field: 99,
            to: Value::Uint(1),
            by: None,
        };
        invalid.part = Arc::new(Part::read(&encode(&bad.to_value()).unwrap()).unwrap());

        // Independent runtime state changes after preparation, without changing the map's geometry identity.
        let link = replica::effects::read_id(
            &bodies
                .town
                .tree
                .node(bodies.town.tree.handle(door).unwrap())
                .unwrap()
                .fields()[&sim::ground::scene::F_OPEN_DOOR_LINK],
        )
        .unwrap();
        bodies
            .town
            .doors
            .ask(door, link, Cause::World, Actor::Creator(creator));
        bodies.town.doors.flush(&mut bodies.town.tree, 0).unwrap();
        let live_before = live.tree().to_state();
        let town_before = bodies.town.tree.to_state();
        let stamp_before = Arc::clone(&bodies.form_map);
        let called = std::cell::Cell::new(false);
        let mut reserved = minter.clone();
        assert!(
            bodies
                .commit_map(invalid, || {
                    called.set(true);
                    sim::edit::commit(&mut live, &mut reserved, &planned, &[], 0)
                })
                .is_err()
        );
        assert!(!called.get());
        assert_eq!(live.tree().to_state(), live_before);
        assert_eq!(bodies.town.tree.to_state(), town_before);
        assert!(Arc::ptr_eq(&bodies.form_map, &stamp_before));
        assert_eq!(bodies.planner.pending(), 0);

        // A real concurrent live write changes the read stamp; the real edit's confirm refuses after staging.
        let effect = Effect {
            envelope: Envelope {
                sequence: live.version(),
                at: 0,
                cause: Cause::World,
                actor: Actor::Creator(creator),
                audience: Audience::Everyone,
                node: floor,
            },
            body: EffectBody::Changes(vec![ChangeRec {
                change: Change::Set {
                    node: floor,
                    field: 99,
                    to: Value::Uint(1),
                    by: None,
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        };
        sim::commit::write(&mut live, &[effect]).unwrap();
        let changed_live = live.tree().to_state();
        let mut reserved = minter.clone();
        let error = bodies
            .commit_map(refused, || {
                sim::edit::commit(&mut live, &mut reserved, &planned, &[], 0)
            })
            .unwrap_err();
        assert_eq!(error.name, "edit.stale");
        assert_eq!(live.tree().to_state(), changed_live);
        assert_eq!(bodies.town.tree.to_state(), town_before);
        assert!(Arc::ptr_eq(&bodies.form_map, &stamp_before));
        assert_eq!(bodies.planner.pending(), 0);
        assert_eq!(
            bodies
                .town
                .tree
                .node(bodies.town.tree.handle(door).unwrap())
                .unwrap()
                .fields()[&sim::links::F_OPEN],
            Value::Uint(1)
        );

        bodies.form_map = Arc::new(bodies.town.versions.clone());
        let mut reserved = minter;
        let error = bodies
            .commit_map(stale, || {
                sim::edit::commit(&mut live, &mut reserved, &planned, &[], 0)
            })
            .unwrap_err();
        assert_eq!(error.name, "edit.stale");
        assert_eq!(live.tree().to_state(), changed_live);
        assert_eq!(bodies.town.tree.to_state(), town_before);
        println!(
            "K18d: invalid staged part, real live edit.stale and obsolete map identity leave both trees/map/worker unchanged; independently opened door preserved"
        );
    }
}

/// The most measures of a low thing's shape a walk to it takes to find the point beside it ([`Bodies::off_low`]).
const OFF_LOW_STEPS: usize = 64;

/// How far from another Soul a walk to its body ends, µm (0.133 Q2): near enough to talk, out of its space.
const SPEAKING: i64 = 1_200_000;

/// The point `d` from `at` toward `from` (the walker), on the level; along +z when the walker is elsewhere or on it.
fn beside(at: Vec3, from: Option<Vec3>, d: i64) -> Vec3 {
    let (dx, dz) = from.map_or((0, 0), |f| (f.x - at.x, f.z - at.z));
    let len = (i128::from(dx) * i128::from(dx) + i128::from(dz) * i128::from(dz)).isqrt() as i64;
    if len < 1_000 {
        return Vec3::new(at.x, at.y, at.z + d);
    }
    Vec3::new(at.x + dx * d / len, at.y, at.z + dz * d / len)
}

/// How far around a body a walk to a place looks for what to face, µm ([`notable_near`]): a few steps, so a Soul faces
/// what is beside it, never a thing across the square.
const NOTABLE_NEAR: i64 = 6_000_000;

/// What a body standing at `at` in `frame` (its floor) faces after a walk to a place (0.136): the nearest thing standing
/// there, by its origin on the level within [`NOTABLE_NEAR`] and farther than [`sim::controller::FACE_NEAR`], the
/// lower id on a tie. A thing standing there is one on the floor itself or in a room on it, with solids of its own (a
/// fountain, a bench, a tree, a table; not ground cover, a path or a lawn), that holds no room (not a building, whose
/// wall is not what a Soul came to look at) and is not a body (`body`). One pass over the floor's things and its rooms'
/// things, so the same tree gives the same answer. None when nothing stands near: the body keeps its facing.
fn notable_near(tree: &Tree, frame: Id, at: Vec3, body: &dyn Fn(Id) -> bool) -> Option<Vec3> {
    use sim::ground::scene::{DOORWAY, F_SOLIDS, FLOOR, GROUND, PLACE, ROOM, WINDOW};
    let near = i128::from(NOTABLE_NEAR).pow(2);
    let off = i128::from(sim::controller::FACE_NEAR).pow(2);
    let h = tree.handle(frame)?;
    let mut todo: Vec<(replica::tree::Handle, bool)> = vec![(h, true)];
    let mut best: Option<(i128, Id, Vec3)> = None;
    while let Some((h, top)) = todo.pop() {
        for c in tree.children(h).unwrap_or_default() {
            let Some(n) = tree.node(*c) else { continue };
            let full = n.kind().as_str();
            let kind = full.split_once('@').map_or(full, |(k, _)| k);
            if kind == ROOM && top {
                todo.push((*c, false));
                continue;
            }
            if [GROUND, PLACE, ROOM, FLOOR, WINDOW, DOORWAY].contains(&kind) || body(n.id()) {
                continue;
            }
            if !matches!(n.fields().get(&F_SOLIDS), Some(Value::Array(s)) if !s.is_empty()) {
                continue;
            }
            let Ok(p) = select::origin_in(tree, n.id(), frame) else {
                continue;
            };
            let d = i128::from(p.x - at.x).pow(2) + i128::from(p.z - at.z).pow(2);
            if d <= off || d > near || best.is_some_and(|(b, id, _)| (b, id) <= (d, n.id())) {
                continue;
            }
            if main_room(tree, n.id()).is_some() {
                continue;
            }
            best = Some((d, n.id(), p));
        }
    }
    best.map(|(_, _, p)| p)
}

/// Whether `node` is a place on the open ground of its own (a landform, a water, an area, a path: a child of the ground
/// with an outline or a line and no solids, seats or floors, nor rooms within it), which a walk goes to the edge of
/// (`Bodies::goal`) and faces (`Bodies::face`): how far its edge lies from its shape, µm (0 for an outline, half a
/// line's width when the walkers' tree keeps it, else 0), and whether it is an area (an outline) rather than a line.
fn place_half_width(tree: &Tree, node: Id) -> Option<(i64, bool)> {
    use sim::ground::scene::{F_LINE_WIDTH, GROUND};
    let n = tree.node(tree.handle(node)?)?;
    let on_ground = n
        .parent()
        .and_then(|p| tree.node(tree.handle(p)?))
        .is_some_and(|g| g.kind().as_str().split('@').next() == Some(GROUND));
    let f = n.fields();
    let built = [select::F_SOLIDS, select::F_SLOTS, select::F_SURFACES]
        .iter()
        .any(|k| f.contains_key(k));
    if !on_ground || built || main_room(tree, node).is_some() {
        return None;
    }
    if f.contains_key(&select::F_OUTLINE) {
        return Some((0, true));
    }
    f.contains_key(&select::F_LINE).then(|| {
        let mm = match f.get(&F_LINE_WIDTH) {
            Some(Value::Uint(w)) => i64::try_from(*w).unwrap_or(0),
            _ => 0,
        };
        (mm.saturating_mul(500), false)
    })
}

/// How far from the point of a place's edge nearest the walker an area within it may lie and still be walked into in
/// its stead ([`inner_ground`]), µm: the harbour's boardwalk lies 9.5 m in from the edge a walker from the park comes
/// to; the west river's stone bridge, 200 m along the river from a walker by the fishing hamlet, is not where a walk to
/// the river ends.
const INNER_REACH: i64 = 20_000_000;

/// How far round a walker on a floor within a place [`ground_within`] looks for the place's ground, µm: across the
/// largest building's floor to its walls.
const OFF_FLOOR: i64 = 30_000_000;

/// #7123: where a walker on a floor within place `node` (a building or a deck standing on the place's ground `ground`)
/// steps onto that ground: of the points on rings [`sim::spots::PITCH`] apart round `here` (µm, the ground's frame), out
/// to [`OFF_FLOOR`], the first, ring by ring, within `half` of the place where a body may stand that the walk from
/// `from` may reach (`View::stand_reached`, map lookups only, no route search). `None` with none: the walker is there
/// where it stands, as before.
fn ground_within(
    town: &mut Town,
    body: Id,
    node: Id,
    ground: Id,
    here: Vec3,
    half: i64,
    from: (Id, Vec3),
) -> R<Option<Vec3>> {
    let pitch = sim::spots::PITCH;
    let within =
        |town: &Town, p: Vec3| select::gap(&town.tree, node, ground, p).is_ok_and(|g| g <= half);
    // Ring by ring: its points within the place (the tree's question), then the first where a body may stand that the
    // walk may reach (the view's), the spot it snaps to still within the place.
    for k in 1..=OFF_FLOOR / pitch {
        let n = (6_283 * k / 1_000).max(6);
        let ring: Vec<Vec3> = (0..n)
            .filter_map(|j| {
                let off = Quat::from_yaw_mdeg(j * 360_000 / n)
                    .and_then(|q| q.rotate(Vec3::new(0, 0, k * pitch)))
                    .ok()?;
                Some(Vec3::new(here.x + off.x, 0, here.z + off.z))
            })
            .filter(|p| within(town, *p))
            .collect();
        if ring.is_empty() {
            continue;
        }
        let stood: Vec<Vec3> = {
            let view = town.view_for(body)?;
            ring.iter()
                .filter_map(|p| view.stand_reached(ground, *p, from))
                .collect()
        };
        if let Some(p) = stood.into_iter().find(|p| within(town, *p)) {
            return Ok(Some(p));
        }
    }
    Ok(None)
}

/// The area within area `node` (a child of `ground` too, [`place_half_width`]) whose middle the walker at `from` may
/// stand on and reach, within [`INNER_REACH`] of `edge` (the point of `node`'s edge nearest the walker), nearest the
/// walker's point `here` (both `ground`'s frame), the first by id on a tie; none when no such area lies within it.
/// Read off the tree first, then checked on the walker's map.
fn inner_ground(
    town: &mut Town,
    body: Id,
    node: Id,
    ground: Id,
    here: Vec3,
    edge: Vec3,
    from: (Id, Vec3),
) -> R<Option<Id>> {
    let tree = &town.tree;
    let within: Vec<(i64, Id, Vec3)> = tree
        .handle(ground)
        .and_then(|g| tree.children(g))
        .unwrap_or_default()
        .iter()
        .filter_map(|c| tree.node(*c).map(|n| n.id()))
        .filter(|c| *c != node && place_half_width(tree, *c) == Some((0, true)))
        .filter(|c| select::gap(tree, *c, ground, edge).is_ok_and(|g| g <= INNER_REACH))
        .filter(|c| select::within(tree, *c, node).unwrap_or(false))
        .filter_map(|c| {
            let (_, middle) = select::nearest_in(tree, c, ground, here).ok()?;
            Some((select::gap(tree, c, ground, here).ok()?, c, middle))
        })
        .collect();
    if within.is_empty() {
        return Ok(None);
    }
    let view = town.view_for(body)?;
    Ok(within
        .into_iter()
        .filter(|(.., middle)| view.stand_reached(ground, *middle, from).is_some())
        .min_by_key(|(gap, c, _)| (*gap, *c))
        .map(|(_, c, _)| c))
}

/// A building's main room (0.133 Q2): of the rooms within it (a room's kind, at most three levels down), the one with
/// the largest outline, the first by id on a tie; none when `node` holds no room, or is one, or is the ground or a named
/// place (they hold buildings: a walk to them ends on them, never in a building's room).
fn main_room(tree: &Tree, node: Id) -> Option<Id> {
    use sim::ground::scene::{GROUND, PLACE, ROOM};
    let is = |n: &replica::tree::NodeRef<'_>, kind: &str| {
        n.kind().as_str().split('@').next() == Some(kind)
    };
    let room = |n: &replica::tree::NodeRef<'_>| is(n, ROOM);
    let h = tree.handle(node)?;
    let n = tree.node(h)?;
    if room(&n) || is(&n, GROUND) || is(&n, PLACE) {
        return None;
    }
    let mut todo: Vec<(replica::tree::Handle, u8)> = vec![(h, 0)];
    let mut best: Option<(i128, Id)> = None;
    while let Some((h, depth)) = todo.pop() {
        for c in tree.children(h).unwrap_or_default() {
            let Some(n) = tree.node(*c) else { continue };
            if room(&n) {
                let a = select::area2(tree, n.id()).unwrap_or(0);
                if best.is_none_or(|(b, id)| a > b || a == b && n.id() < id) {
                    best = Some((a, n.id()));
                }
            } else if depth < 2 {
                todo.push((*c, depth + 1));
            }
        }
    }
    best.map(|(_, id)| id)
}

#[cfg(test)]
mod refile_tests {
    use super::*;

    /// #8385: a moved thing leaves the rooms it was filed in, under every name; other things, and rooms that still
    /// hold one, stay.
    #[test]
    fn i8385_a_moved_thing_is_taken_out_of_the_rooms_it_left() {
        let id = |n| Id::new(replica::ids::Scope([0x85; 16]), n).unwrap();
        let (hall, yard, moved, still) = (id(1), id(2), id(3), id(4));
        let key = |room: Id, kind: &str| (room, kind.to_owned());
        let mut rooms = Rooms::new();
        for kind in ["test:plain", "test:entry"] {
            rooms.insert(key(hall, kind), BTreeSet::from([moved, still]));
            rooms.insert(key(yard, kind), BTreeSet::from([moved]));
        }
        unfile(&mut rooms, &BTreeSet::from([moved]));
        let left: Rooms = ["test:entry", "test:plain"]
            .into_iter()
            .map(|kind| (key(hall, kind), BTreeSet::from([still])))
            .collect();
        assert_eq!(rooms, left);
    }
}

#[cfg(test)]
mod beside_tests {
    use super::*;

    /// 0.133 Q2: a walk to another Soul ends at speaking distance on the walker's side, or along +z with no side.
    #[test]
    fn beside_a_body_is_speaking_distance_toward_the_walker() {
        let at = Vec3::new(10_000_000, 0, 0);
        assert_eq!(
            beside(at, Some(Vec3::new(0, 0, 0)), SPEAKING),
            Vec3::new(10_000_000 - SPEAKING, 0, 0)
        );
        assert_eq!(
            beside(at, None, SPEAKING),
            Vec3::new(10_000_000, 0, SPEAKING)
        );
        assert_eq!(
            beside(at, Some(at), SPEAKING),
            Vec3::new(10_000_000, 0, SPEAKING)
        );
        let p = beside(at, Some(Vec3::new(13_000_000, 0, 4_000_000)), SPEAKING);
        let d = (i128::from(p.x - at.x).pow(2) + i128::from(p.z - at.z).pow(2)).isqrt() as i64;
        assert!((SPEAKING - 2..=SPEAKING).contains(&d), "{d}");
    }
}

#[cfg(test)]
mod taken_tests {
    use super::*;

    const M: i64 = 1_000_000;

    fn id(n: u64) -> Id {
        Id::new(Scope([7; 16]), n).expect("a small counter")
    }

    fn humanoid() -> Family {
        let leg = |n: &str| replica::bodies::Resource {
            name: Name::new(n).expect("a fixed name"),
            class: Class::Locomotion,
            slot: None,
        };
        Family {
            name: Name::new("souls:humanoid").expect("a fixed name"),
            resources: vec![leg("souls:leg-left"), leg("souls:leg-right")],
        }
    }

    /// N2's test world with standard bodies at rest where given (µm on the ground), and its ground.
    fn world(at: &[(Id, Vec3)]) -> (Bodies, Id) {
        let (town, ground) = crate::testbodies::town().expect("the test world");
        let placed: Vec<Moved> = at
            .iter()
            .map(|(b, p)| {
                town.surfaces[&ground]
                    .place(
                        *b,
                        Frame {
                            node: ground,
                            slot: None,
                        },
                        *p,
                        Quat::IDENTITY,
                    )
                    .expect("placed")
            })
            .collect();
        let mut bodies = Bodies::new(town, 50_000).expect("the bodies");
        for m in placed {
            bodies.add_body(humanoid(), m).expect("added");
        }
        (bodies, ground)
    }

    #[test]
    fn a_seated_holder_keeps_a_nearby_target_or_grant_and_any_successor() {
        let (parent, body, join) = (id(100), id(2), id(102));
        let at = Vec3::new(0, 0, 30 * M);
        let (mut b, ground) = world(&[(body, at)]);
        let near = Vec3::new(ON_PLACE, 0, at.z);
        let far = Vec3::new(3 * M, 0, at.z);
        for (to, grant) in [(near, far), (far, near), (far, far)] {
            let goal = b.goal(None, body, ground, Some(to)).unwrap();
            b.runner.asks.insert(body, (goal, join));
            b.runner.granted.insert(body, grant);
            b.runner.places_of([(join, parent)]);
            b.release_vacated_pickup(parent, body, id(103));
            b.release_vacated_pickup(id(101), body, join);
            assert_eq!(b.runner.granted.get(&body), Some(&grant));
            b.release_vacated_pickup(parent, body, join);
            let keep = to == near || grant == near;
            assert_eq!(b.runner.asks.contains_key(&body), keep);
            assert_eq!(b.runner.granted.contains_key(&body), keep);
            assert_eq!(b.runner.controller.body(body).unwrap().pose.position, at);
        }
    }

    #[test]
    fn only_the_followers_finished_pickup_on_this_join_and_parent_is_released() {
        let (parent, follower, other) = (id(100), id(4), id(6));
        let join = id(204);
        let goal = Vec3::new(0, 0, 30 * M);
        let second = Vec3::new(3 * M, 0, 30 * M);
        let (mut b, ground) = world(&[
            (follower, Vec3::new(-M, 0, 30 * M)),
            (other, Vec3::new(2 * M, 0, 30 * M)),
        ]);
        let joins = BTreeMap::from([((parent, follower), join), ((parent, other), id(206))]);
        let todo = [
            (parent, follower, id(104), ground, goal, Quat::IDENTITY),
            (parent, other, id(106), ground, second, Quat::IDENTITY),
        ];
        let mut running = false;
        for _ in 0..100 {
            let (taken, _) = b.take_places_by(&todo, &joins);
            assert!(taken.off.is_empty());
            if taken.placed.len() == 2 {
                break;
            }
            if b.moving(follower) == Some(join) && b.runner.granted.contains_key(&follower) {
                b.release_pickup(parent, follower, join);
                assert_eq!(b.runner.asks[&follower].1, join);
                assert!(b.runner.running(follower));
                running = true;
            }
            b.step(b.runner.now + b.runner.tick);
        }
        assert!(running);
        assert!(!b.runner.running(follower));
        let child = id(101);
        let front_join = joins[&(parent, other)];
        let route = |to| [(child, other, id(106), ground, to, Quat::IDENTITY)];
        let lead = BTreeMap::from([((child, other), front_join)]);
        let outside = Vec3::new(100_000 * M, 0, 0);
        let (_, failed) = b.take_places_by(&route(outside), &lead);
        assert!(failed.is_empty());
        assert_eq!(b.runner.thing_of(other), Some(parent));
        assert_eq!(b.runner.thing_of(follower), Some(parent));
        assert_eq!(b.runner.granted[&other], second);
        b.release_pickup(child, follower, join);
        b.release_pickup(parent, follower, id(205));
        assert_eq!(b.runner.granted[&follower], goal);
        let (_, started) = b.take_places_by(&route(Vec3::new(4 * M, 0, 30 * M)), &lead);
        assert_eq!(started, [(child, other)]);
        assert_eq!(b.runner.thing_of(other), Some(child));
        b.release_pickup(parent, follower, join);
        assert!(!b.runner.asks.contains_key(&follower));
        assert!(!b.runner.granted.contains_key(&follower));
        assert_eq!(b.runner.asks[&other].1, front_join);
        assert!(b.runner.running(other));
    }

    #[test]
    fn a_changed_place_keeps_a_valid_grant_and_turns_an_obsolete_walk_under_its_join() {
        let (activity, body, join) = (id(100), id(1), id(201));
        let key = (activity, body);
        let joins = BTreeMap::from([(key, join)]);
        let point = |x| Vec3::new(x, 0, 30 * M);
        let (mut b, ground) = world(&[(body, point(0))]);
        b.runner
            .activity_memberships(BTreeMap::from([(body, BTreeSet::from([activity]))]));
        let place = |x| [(activity, body, id(101), ground, point(x), Quat::IDENTITY)];
        let pos = |b: &Bodies| b.runner.controller.body(body).unwrap().pose.position;
        let old = 4 * M;
        let new = -2 * M;
        let (_, started) = b.take_places_by(&place(old), &joins);
        assert_eq!(started, [key]);
        for _ in 0..5 {
            b.step(b.runner.now + b.runner.tick);
        }
        let from = pos(&b);
        assert!(from.x > 0 && from.x < old);
        for target in [old, old - ON_PLACE] {
            let (_, started) = b.take_places_by(&place(target), &joins);
            assert!(started.is_empty());
            assert_eq!(b.runner.granted[&body], point(old));
            assert_eq!(b.runner.asks[&body].1, join);
        }

        // Turn back while still walking. The old request no longer fits, and
        // the new place must be reached without first walking to the old one.
        let (_, started) = b.take_places_by(&place(new), &joins);
        assert_eq!(started, [key]);
        assert_eq!(pos(&b), from);
        assert_eq!(b.runner.asks[&body].0.point(), point(new));
        assert_eq!(b.runner.asks[&body].1, join);
        for _ in 0..80 {
            let before = pos(&b);
            b.step(b.runner.now + b.runner.tick);
            assert!(pos(&b).x <= before.x);
            assert!(flat(before, pos(&b)) <= i128::from(WALK * b.runner.tick / M));
            let (taken, started) = b.take_places_by(&place(new), &joins);
            assert!(started.is_empty() && taken.off.is_empty());
            if taken.placed == [key] {
                assert!(flat(pos(&b), point(new)) <= i128::from(skills::route::ON_SPOT));
                return;
            }
        }
        panic!("the replacement walk did not finish");
    }

    /// #8308: an earlier member took the target, so another was granted a ring.
    /// The worker must get back to the point under its original join once it clears.
    #[test]
    fn a_joined_place_retry_reclaims_the_original_point_only_once_clear() {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        enum Case {
            Free,
            Held,
            Withdraw,
            Handoff,
            AtRing,
        }
        use Case::*;

        for case in [Free, Held, Withdraw, Handoff, AtRing] {
            let (activity, worker, prior) = (id(100), id(4), id(6));
            let key = (activity, worker);
            let old = (activity, prior);
            let joins = BTreeMap::from([(key, id(204)), (old, id(206))]);
            let point = Vec3::new(0, 0, 30 * M);
            let other = Vec3::new(-2_500_000, 0, 30 * M);
            // Exercise a walk ended within ON_SPOT and one stopped by the planner
            // granting it a spot no nearer than where the worker already stands.
            let offset = if case == AtRing { 0 } else { 4_000 };
            let from = Vec3::new(0, 0, point.z + sim::spots::PITCH + offset);
            let (mut b, ground) = world(&[(worker, from), (prior, Vec3::new(-M, 0, 30 * M))]);
            let pos = |b: &Bodies, body| b.runner.controller.body(body).unwrap().pose.position;
            let place = |body: Id, to| {
                (
                    activity,
                    body,
                    id(100 + body.counter()),
                    ground,
                    to,
                    Quat::IDENTITY,
                )
            };
            let memberships = |members: &[Id]| {
                members
                    .iter()
                    .map(|&body| (body, BTreeSet::from([activity])))
                    .collect()
            };
            b.runner.activity_memberships(memberships(&[worker, prior]));
            // Give the prior member a real grant and let it finish before the handoff.
            let initial = if case == Free { other } else { point };
            for _ in 0..100 {
                let (taken, _) = b.take_places_by(&[place(prior, initial)], &joins);
                assert!(taken.off.is_empty());
                if taken.placed.contains(&old) {
                    break;
                }
                b.step(b.runner.now + b.runner.tick);
            }
            assert_eq!(b.runner.granted.get(&prior), Some(&initial));
            assert_eq!(b.runner.asks[&prior].1, joins[&old]);
            assert!(!b.runner.running(prior));
            assert!(flat(pos(&b, prior), initial) <= i128::from(skills::route::ON_SPOT));
            let mut displaced = false;
            let mut vacated = case == Free;
            let mut starts = 0;
            let mut exact = false;
            let mut ended = false;
            for _ in 0..400 {
                let mut todo = vec![place(worker, point)];
                if displaced && !vacated && case != Held {
                    todo.push(place(prior, other));
                }
                let (taken, walked) = b.take_places_by(&todo, &joins);
                assert!(
                    !taken.off.contains(&old),
                    "the prior worker must be able to move away"
                );
                if taken.placed.contains(&old) {
                    assert!(flat(pos(&b, prior), other) <= i128::from(ON_PLACE));
                    vacated = true;
                }
                for k in walked {
                    let (order, goal, joined, _) = b.place_moves[&k];
                    assert!(joined);
                    assert_eq!(order, joins[&k]);
                    assert_eq!(goal, if k == key { point } else { other });
                    if k == key {
                        starts += 1;
                    }
                }
                let gap = flat(pos(&b, worker), point);
                if taken.placed.contains(&key) || taken.off.contains(&key) {
                    let holder = b.taken_by(worker, ground, point);
                    assert_eq!(displaced, case != Free);
                    assert!(!b.runner.running(worker));
                    assert_ne!(case, Withdraw);
                    if case == Held {
                        assert_eq!(holder, Some(prior));
                        assert!(flat(pos(&b, prior), point) <= i128::from(skills::route::ON_SPOT));
                        assert_eq!(taken.off, [key]);
                        assert!(!taken.placed.contains(&key));
                        assert!(gap > i128::from(ON_PLACE));
                        assert!(!exact);
                    } else {
                        assert_eq!(holder, None);
                        assert!(vacated && exact, "{case:?} starts={starts} gap={gap}");
                        assert!(gap <= i128::from(skills::route::ON_SPOT));
                        assert!(taken.placed.contains(&key) && taken.off.is_empty());
                    }
                    assert!(if case == Free {
                        starts == 1
                    } else {
                        starts > 1
                    });
                    ended = true;
                    break;
                }
                b.step(b.runner.now + b.runner.tick);
                assert!(
                    flat(pos(&b, worker), pos(&b, prior))
                        >= 2 * i128::from(Size::Standard.radius_mm()) * 1000
                );
                if case == Withdraw && starts == 2 {
                    // The leave filter in step_bodies runs before the next planner result.
                    assert!(displaced && vacated);
                    assert_eq!(b.moving(worker), Some(joins[&key]));
                    b.retain_place_walks(|a, body, join| {
                        (a, body, join) != (activity, worker, Some(joins[&key]))
                    });
                    b.runner.activity_memberships(memberships(&[prior]));
                    let stop = pos(&b, worker);
                    for _ in 0..40 {
                        let (taken, started) = b.take_places_by(&[], &BTreeMap::new());
                        assert!(started.is_empty() && taken == Taken::default());
                        b.step(b.runner.now + b.runner.tick);
                        assert!(!b.runner.asks.contains_key(&worker));
                        assert!(!b.runner.granted.contains_key(&worker));
                        assert_eq!(b.moving(worker), None);
                        assert_eq!(pos(&b, worker), stop);
                    }
                    ended = true;
                    break;
                }
                if let Some(&grant) = b.runner.granted.get(&worker) {
                    let (target, order) = b.runner.asks[&worker];
                    assert_eq!(
                        (target.node, target.point(), order),
                        (ground, point, joins[&key])
                    );
                    if grant == point {
                        exact = true;
                        assert_ne!(case, Held);
                    } else if !displaced {
                        assert_eq!(b.taken_by(worker, ground, point), Some(prior));
                        assert_eq!(flat(grant, point), i128::from(sim::spots::PITCH));
                        assert!(flat(pos(&b, worker), grant) <= i128::from(skills::route::ON_SPOT));
                        displaced = true;
                    }
                }
            }
            assert!(ended, "{case:?} no terminal place result");
        }
    }

    /// #5619: a point is taken from a walker by another body whose granted place is there, even one still on its way,
    /// or by a body at rest within both bodies' radii of it (two standard bodies: 560 mm); never by a body walking
    /// past, nor by one at rest on, or holding, a place a ring out (700 mm, `sim::spots::PITCH`). The holder is named.
    #[test]
    fn a_point_is_taken_by_its_holder_or_a_body_at_rest_never_by_one_passing_or_a_ring_out() {
        let (walker, other) = (id(1), id(2));
        let p = Vec3::new(0, 0, 30 * M);
        let from = Vec3::new(0, 0, 34 * M);
        let away = Vec3::new(0, 0, 36 * M);
        // At rest 300 mm from the point, holding nothing: it stands there, so the point is taken.
        let near = Vec3::new(300_000, 0, 30 * M);
        let (mut b, ground) = world(&[(walker, from), (other, near)]);
        assert_eq!(
            b.taken_by(walker, ground, p),
            Some(other),
            "a body at rest on the point"
        );
        // The same body walking (a skill runs on it), at the same place: passing by, it has not taken the point.
        let goal = b.goal(None, other, ground, Some(away)).expect("a goal");
        b.runner
            .send(
                other,
                Box::new(Route::sent(WALK, b.runner.tick)),
                goal,
                id(90),
            )
            .expect("sent");
        assert!(b.runner.running(other));
        assert_eq!(b.taken_by(walker, ground, p), None, "a body walking past");
        // At rest a ring out (700 mm): the room two standard bodies keep is 560 mm, so the walker still fits.
        let ring = Vec3::new(700_000, 0, 30 * M);
        let (b, ground) = world(&[(walker, from), (other, ring)]);
        assert_eq!(
            b.taken_by(walker, ground, p),
            None,
            "a body at rest a ring out"
        );
        // Still on its way, 6 m off, with the point granted for a target on the same node: it holds the point.
        let (mut b, ground) = world(&[(walker, from), (other, away)]);
        let goal = b.goal(None, other, ground, Some(p)).expect("a goal");
        b.runner
            .send(
                other,
                Box::new(Route::sent(WALK, b.runner.tick)),
                goal,
                id(91),
            )
            .expect("sent");
        b.runner.granted.insert(other, p);
        assert_eq!(
            b.taken_by(walker, ground, p),
            Some(other),
            "the point's holder, on its way"
        );
        // Granted a ring place instead: it holds no room the walker needs at the point.
        b.runner.granted.insert(other, ring);
        assert_eq!(
            b.taken_by(walker, ground, p),
            None,
            "a holder of a ring place"
        );
        // The walker's own place, and the walker itself at rest 450 mm off with an ask on the node, never take the point
        // from it.
        let (mut b, ground) = world(&[(walker, Vec3::new(450_000, 0, 30 * M)), (other, away)]);
        let goal = b.goal(None, walker, ground, Some(p)).expect("a goal");
        b.runner.asks.insert(walker, (goal, id(92)));
        b.runner.granted.insert(walker, p);
        assert!(!b.runner.running(walker));
        assert_eq!(b.taken_by(walker, ground, p), None, "its own place");
        // The room is both radii, 560 mm for two standard bodies: 559 mm off at rest takes the point, 561 mm does not.
        for (mm, taken) in [(559, Some(other)), (561, None)] {
            let (b, ground) = world(&[(walker, from), (other, Vec3::new(mm * 1000, 0, 30 * M))]);
            assert_eq!(b.taken_by(walker, ground, p), taken, "at rest {mm} mm off");
        }
    }

    /// #6950: an activity's members at rest keep no room from their co-members' places, as a holder of one of its
    /// places keeps none. Twelve at rest on a 1.2 m grid, all members of one activity (as the world says each tick);
    /// the six odd ones walk to their places on a ring of twelve round the grid's middle while the six even ones stay
    /// at rest. Each walker ends on its place, not a ring out where a resting co-member stands within both radii of it.
    #[test]
    fn a_member_at_rest_keeps_a_co_member_off_its_place() {
        let grid = [
            (-0.6, 0.0),
            (0.6, 0.0),
            (-1.8, 0.0),
            (1.8, 0.0),
            (-1.8, -1.2),
            (-0.6, -1.2),
            (0.6, -1.2),
            (1.8, -1.2),
            (-1.8, 1.2),
            (-0.6, 1.2),
            (0.6, 1.2),
            (1.8, 1.2),
        ];
        let at: Vec<(Id, Vec3)> = grid
            .iter()
            .enumerate()
            .map(|(i, (x, z))| {
                (
                    id(i as u64 + 1),
                    Vec3::new((x * 1e6) as i64, 0, 30 * M + (z * 1e6) as i64),
                )
            })
            .collect();
        let (mut b, ground) = world(&at);
        b.runner.activity_memberships(
            at.iter()
                .map(|(who, _)| (*who, BTreeSet::from([id(100)])))
                .collect(),
        );
        let r = 900_000.0 * 12.0 / std::f64::consts::TAU;
        // The six odd members walk to their ring places; the six even ones stand at rest (one waiting for its move).
        let todo: Vec<(Id, Id, Id, Id, Vec3, Quat)> = (0..12u32)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 12.0;
                let p = Vec3::new((r * a.sin()) as i64, 0, 30 * M + (r * a.cos()) as i64);
                (
                    id(100),
                    id(u64::from(i) + 1),
                    id(200 + u64::from(i)),
                    ground,
                    p,
                    Quat::IDENTITY,
                )
            })
            .filter(|t| t.1.counter() % 2 == 1)
            .collect();
        let mut left = todo.clone();
        let mut now = b.runner.now;
        // Each walker ends a body's clearance from every body at rest (both radii, 560 mm): its place is never inside
        // another body. On its way it keeps the room any walk keeps passing a body (the crowd gate's 300 mm, #6523).
        let resting: Vec<Vec3> = at
            .iter()
            .filter(|(who, _)| who.counter() % 2 == 0)
            .map(|(_, p)| *p)
            .collect();
        let mut nearest = i128::MAX;
        for _ in 0..600 {
            let taken = b.take_places(&left);
            left.retain(|t| {
                !taken.placed.contains(&(t.0, t.1)) && !taken.off.contains(&(t.0, t.1))
            });
            if left.is_empty() {
                break;
            }
            now += 50_000;
            b.step(now);
            for t in &todo {
                let p = b.runner.controller.body(t.1).expect("a body").pose.position;
                for q in &resting {
                    nearest = nearest
                        .min((i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt());
                }
            }
        }
        let ended = todo
            .iter()
            .flat_map(|t| {
                let p = b.runner.controller.body(t.1).expect("a body").pose.position;
                resting.iter().map(move |q| {
                    (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt()
                })
            })
            .min()
            .unwrap_or(i128::MAX);
        println!("nearest a body at rest: {nearest} µm on the way, {ended} µm at the end");
        assert!(
            nearest >= 300_000,
            "a walker passed {nearest} µm from a body at rest"
        );
        assert!(
            ended >= 2 * i128::from(Size::Standard.radius_mm()) * 1000,
            "a walker ended {ended} µm from a body at rest"
        );
        let off: Vec<i128> = todo
            .iter()
            .map(|t| {
                let p = b.runner.controller.body(t.1).expect("a body").pose.position;
                (i128::from(p.x - t.4.x).pow(2) + i128::from(p.z - t.4.z).pow(2)).isqrt()
            })
            .collect();
        assert!(
            off.iter().all(|d| *d <= 150_000),
            "off their places {off:?} µm"
        );
    }

    /// #7427 review: a body's seat and carry reach is its own admitted build's, presets included: a short preset that
    /// walks added beside a standard body reaches its own height's reach, a crew of both the least, and a look's new
    /// height is admitted while the body stands free.
    #[test]
    fn each_body_is_judged_by_its_own_admitted_build() {
        let (one, two) = (id(1), id(2));
        let (mut town, ground) = crate::testbodies::town().expect("the test world");
        town.prepare_classes([Size::Small]).expect("the class");
        let short = Build {
            size: Size::Small,
            height_mm: 600,
            hover_mm: 0,
            grip_mm: None,
        };
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let place = |who: Id, x: i64, build: Build| {
            town.surfaces_for(build.size).expect("its surfaces")[&ground]
                .place_built(who, frame, Vec3::new(x, 0, 30 * M), Quat::IDENTITY, build)
                .expect("placed")
        };
        let (a, b2) = (
            place(one, -3 * M, Build::STANDARD),
            place(two, 3 * M, short),
        );
        let mut b = Bodies::new(town, 50_000).expect("the bodies");
        b.add_body_built(humanoid(), a, Build::STANDARD)
            .expect("added");
        b.add_body_built(humanoid(), b2, short).expect("added");
        let reach = sim::slots::standing_reach(short);
        assert_eq!(b.slots.reach_of(one), sim::slots::STANDARD_REACH);
        assert_eq!(b.slots.reach_of(two), reach);
        assert_eq!(b.slots.shared_reach(&[one, two]), reach);
        let look = Build {
            height_mm: 1_500,
            ..Build::STANDARD
        };
        b.check_height(one, look).expect("a free body's height");
        b.admit_height(one, look).expect("admitted");
        assert_eq!(b.slots.reach_of(one), sim::slots::standing_reach(look));
        assert_eq!(
            b.check_height(
                two,
                Build {
                    height_mm: 700,
                    ..short
                }
            )
            .map(|_| ()),
            Ok(()),
            "a height on another class keeps that class"
        );
        assert_eq!(
            b.check_height(
                one,
                Build {
                    size: Size::Small,
                    ..look
                }
            )
            .unwrap_err()
            .name,
            "body-change-class"
        );
    }

    /// #7044: two members wider than standard whose places are nearer each other than the room the spot tables keep
    /// between them (two medium bodies: 920 mm). Neither is left where it began: each walks nearer its place, the
    /// taking ends, and a member is counted placed only on its place.
    #[test]
    fn wider_members_with_places_nearer_than_their_room_walk_nearer_and_are_never_counted_placed_off_them()
     {
        let (one, two) = (id(1), id(2));
        let at = [
            (
                one,
                Vec3::new(-3 * M, 0, 30 * M),
                Vec3::new(-300_000, 0, 30 * M),
            ),
            (
                two,
                Vec3::new(3 * M, 0, 30 * M),
                Vec3::new(300_000, 0, 30 * M),
            ),
        ];
        let (mut town, ground) = crate::testbodies::town().expect("the test world");
        town.prepare_classes([Size::Medium]).expect("the class");
        let build = Build {
            size: Size::Medium,
            ..Build::STANDARD
        };
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let placed: Vec<Moved> = at
            .iter()
            .map(|(who, from, _)| {
                town.surfaces_for(Size::Medium).expect("its surfaces")[&ground]
                    .place_built(*who, frame, *from, Quat::IDENTITY, build)
                    .expect("placed")
            })
            .collect();
        let mut b = Bodies::new(town, 50_000).expect("the bodies");
        for m in placed {
            b.add_body_built(humanoid(), m, build).expect("added");
        }
        b.runner.activity_memberships(
            at.iter()
                .map(|(who, _, _)| (*who, BTreeSet::from([id(100)])))
                .collect(),
        );
        let todo: Vec<_> = at
            .iter()
            .map(|(who, _, to)| (id(100), *who, *who, ground, *to, Quat::IDENTITY))
            .collect();
        let pos =
            |b: &Bodies, who: Id| b.runner.controller.body(who).expect("a body").pose.position;
        let mut left = todo.clone();
        let mut now = b.runner.now;
        let (mut placed, mut off) = (Vec::new(), Vec::new());
        for _ in 0..2400 {
            let taken = b.take_places(&left);
            placed.extend(taken.placed.iter().map(|k| k.1));
            off.extend(taken.off.iter().map(|k| k.1));
            left.retain(|t| !placed.contains(&t.1) && !off.contains(&t.1));
            if left.is_empty() {
                break;
            }
            now += 50_000;
            b.step(now);
        }
        let ends: Vec<i128> = at
            .iter()
            .map(|(who, _, to)| flat(pos(&b, *who), *to))
            .collect();
        let apart = flat(pos(&b, one), pos(&b, two));
        println!("placed {placed:?}, off {off:?}; off their places {ends:?} µm; {apart} µm apart");
        assert!(left.is_empty(), "takings never ended: {left:?}");
        for ((who, from, to), end) in at.iter().zip(&ends) {
            assert_eq!(
                placed.contains(who),
                *end <= i128::from(ON_PLACE),
                "counted placed only on its place: {end} µm off"
            );
            assert!(
                *end <= flat(*from, *to) - 1_000_000,
                "left {end} µm from its place, of {} µm as it began",
                flat(*from, *to)
            );
        }
        assert!(apart <= 2_000_000, "the two ended {apart} µm apart");
        assert!(
            apart >= i128::from(Size::Medium.apart_mm(Size::Medium)) * 1000,
            "sharing an activity gives no permission to touch: {apart} µm"
        );
    }

    /// #7044: a co-member at rest on a walker's very place, with no place of its own to take, keeps it. The walker is
    /// never sent farther from its place: a walk granted a spot no nearer it than the walker stands is ended there,
    /// it has not taken its place (`off`, never `placed`), it ends no farther from its place than it began and a
    /// body's room from the member, and the member is not moved.
    #[test]
    fn a_walker_whose_place_is_kept_is_never_counted_placed_nor_sent_farther_from_it() {
        let (walker, member) = (id(1), id(2));
        let place = Vec3::new(0, 0, 30 * M);
        let from = Vec3::new(0, 0, 33 * M);
        let (mut b, ground) = world(&[(walker, from), (member, place)]);
        b.runner.activity_memberships(
            [walker, member]
                .into_iter()
                .map(|who| (who, BTreeSet::from([id(100)])))
                .collect(),
        );
        let todo = [(id(100), walker, id(200), ground, place, Quat::IDENTITY)];
        let mut now = b.runner.now;
        let (mut walks, mut taken) = (BTreeSet::new(), Taken::default());
        let pos =
            |b: &Bodies, who: Id| b.runner.controller.body(who).expect("a body").pose.position;
        let mut farthest = 0;
        for _ in 0..600 {
            taken = b.take_places(&todo);
            if taken != Taken::default() {
                break;
            }
            walks.extend(b.place_moves.values().map(|(w, ..)| *w));
            now += 50_000;
            b.step(now);
            farthest = farthest.max(flat(pos(&b, walker), place));
        }
        let end = flat(pos(&b, walker), place);
        println!(
            "the walker ended {end} µm from its place (farthest {farthest} µm) after {} walks: {taken:?}",
            walks.len()
        );
        assert!(!walks.is_empty(), "a walk to its place was started");
        assert_eq!(taken.off, vec![(id(100), walker)], "left off its place");
        assert!(taken.placed.is_empty(), "it has not taken its place");
        assert!(
            farthest <= flat(from, place),
            "the walker was sent away from its place: {farthest} µm"
        );
        assert!(
            end >= 2 * i128::from(Size::Standard.radius_mm()) * 1000,
            "the walker ended {end} µm from the member at rest"
        );
        assert_eq!(pos(&b, member), place, "the member at rest is not moved");
        assert!(!b.runner.running(walker), "its walk has ended");
    }

    /// #7044, the still holder: a co-member stands at rest on a walker's very place and has a place of its own to
    /// take. It is the one moved, by its own place walk; the walker ends on its place, not a ring out, and both have
    /// taken their places. The same with the holder's legs held for the first second (a move's, as the walker sets
    /// out): the walker is kept off, waits where it stands, and walks again with the holder once its legs are free.
    #[test]
    fn a_still_co_member_on_a_walkers_place_walks_to_its_own_and_the_walker_takes_its_place() {
        for held in [false, true] {
            let (walker, holder) = (id(1), id(2));
            let place = Vec3::new(0, 0, 30 * M);
            let own = Vec3::new(900_000, 0, 30 * M);
            let from = Vec3::new(0, 0, 33 * M);
            let (mut b, ground) = world(&[(walker, from), (holder, place)]);
            b.runner.activity_memberships(
                [walker, holder]
                    .into_iter()
                    .map(|who| (who, BTreeSet::from([id(100)])))
                    .collect(),
            );
            let legs = SkillShape {
                name: Name::new("test:legs").expect("a name"),
                claims: vec![Want::All(Class::Locomotion)],
                blocks: Vec::new(),
                cancelled_by: Vec::new(),
            };
            let mut busy =
                held.then(|| b.runner.controller.claim(holder, &legs).expect("its legs"));
            let todo = [
                (id(100), walker, id(200), ground, place, Quat::IDENTITY),
                (id(100), holder, id(201), ground, own, Quat::IDENTITY),
            ];
            let mut left = todo.to_vec();
            let mut now = b.runner.now;
            let mut sent = BTreeSet::new();
            let mut farthest = 0;
            for tick in 0..1200 {
                if tick == 20
                    && let Some(d) = busy.take()
                {
                    b.runner.controller.release(holder, d).expect("let go");
                }
                let taken = b.take_places(&left);
                assert_eq!(taken.off, Vec::new(), "nobody is left off its place");
                left.retain(|t| !taken.placed.contains(&(t.0, t.1)));
                if left.is_empty() {
                    break;
                }
                sent.extend(b.place_moves.keys().map(|(_, who)| *who));
                now += 50_000;
                b.step(now);
                let p = b
                    .runner
                    .controller
                    .body(walker)
                    .expect("a body")
                    .pose
                    .position;
                farthest = farthest.max(flat(p, place));
            }
            let off: Vec<i128> = todo
                .iter()
                .map(|t| {
                    let p = b.runner.controller.body(t.1).expect("a body").pose.position;
                    flat(p, t.4)
                })
                .collect();
            println!(
                "held {held}: off their places {off:?} µm; the walker's farthest {farthest} µm"
            );
            assert!(left.is_empty(), "both have taken their places: {left:?}");
            assert_eq!(
                sent,
                BTreeSet::from([walker, holder]),
                "each by its own walk"
            );
            assert!(
                off.iter().all(|d| *d <= i128::from(ON_PLACE)),
                "off their places {off:?} µm"
            );
            assert!(
                farthest <= flat(from, place),
                "the walker was sent away from its place: {farthest} µm"
            );
        }
    }

    fn flat(p: Vec3, q: Vec3) -> i128 {
        (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt()
    }

    /// #7044: the members of `shape`, standing at rest on `grid` (m, round the test ground's (0, 30 m)), join one a
    /// second in the grid's order, as #6481's scenes do; those that have not joined yet stand among them, of no
    /// activity. On each join every member is to take the place the shape has for the count now (its index among
    /// them, `sim::activity::places::in_shapes`), in a frame at the grid's middle. Then the last `leave` leave, one a
    /// second, and stay where they stand; on each leave the shape is laid clear of the bodies at rest that are not its
    /// members, as `sim::activity::Activities::pending_places` lays it (#7111, `sim::activity::places::clear_of`).
    /// Every member is sent a place walk; no walk takes a member away from its place; once all have joined, and once
    /// the leavers have left, every member stands on its own place.
    fn joined_one_by_one(
        shape: replica::arrange::Shape,
        apart: i64,
        grid: &[(f64, f64)],
        leave: usize,
        sizes: &[Size],
    ) -> usize {
        let arrange = replica::arrange::Arrange {
            shape,
            apart: Some(apart),
            row: None,
            facing: replica::arrange::Facing::Centre,
        };
        let mut middle = Vec3::new(0, 0, 30 * M);
        let at: Vec<(Id, Vec3)> = grid
            .iter()
            .enumerate()
            .map(|(i, (x, z))| {
                let p = Vec3::new((x * 1e6) as i64, 0, middle.z + (z * 1e6) as i64);
                (id(i as u64 + 1), p)
            })
            .collect();
        let (mut b, ground) = if sizes.is_empty() {
            world(&at)
        } else {
            let (mut town, ground) = crate::testbodies::town().expect("the test world");
            town.prepare_classes(sizes.iter().copied())
                .expect("the classes");
            let frame = Frame {
                node: ground,
                slot: None,
            };
            let build = |size: Size| Build {
                size,
                ..Build::STANDARD
            };
            let placed: Vec<(Moved, Build)> = at
                .iter()
                .zip(sizes)
                .map(|((who, p), size)| {
                    let m = town.surfaces_for(*size).expect("its surfaces")[&ground]
                        .place_built(*who, frame, *p, Quat::IDENTITY, build(*size))
                        .expect("placed");
                    (m, build(*size))
                })
                .collect();
            let mut b = Bodies::new(town, 50_000).expect("the bodies");
            for (m, build) in placed {
                b.add_body_built(humanoid(), m, build).expect("added");
            }
            (b, ground)
        };
        let activity = id(100);
        let pos =
            |b: &Bodies, who: Id| b.runner.controller.body(who).expect("a body").pose.position;
        let places = |count: usize, middle: Vec3| -> Vec<(Id, Id, Id, Id, Vec3, Quat)> {
            replica::arrange::around_sized(&arrange, count as u64, &sizes[..count.min(sizes.len())])
                .into_iter()
                .zip(&at)
                .map(|((p, _), (who, _))| {
                    let to = Vec3::new(middle.x + p.x, 0, middle.z + p.z);
                    (activity, *who, *who, ground, to, Quat::IDENTITY)
                })
                .collect()
        };
        let mut now = b.runner.now;
        let mut sent: BTreeSet<Id> = BTreeSet::new();
        // Each place walk under way: where it goes, and how far from there its member stood as it began.
        let mut walks: BTreeMap<Id, (Id, Vec3, i128)> = BTreeMap::new();
        let (mut ends, mut on, mut away) = (0, 0, 0i128);
        let n = at.len();
        let mut left_on_way = 0;
        let counts: Vec<usize> = (2..=n).chain((n - leave..n).rev()).collect();
        for (k, &count) in counts.iter().enumerate() {
            b.runner.activity_memberships(
                at[..count]
                    .iter()
                    .map(|(who, _)| (*who, BTreeSet::from([activity])))
                    .collect(),
            );
            // #7111: a leave lays the shape clear of the bodies at rest that are not its members.
            if k > 0 && count < counts[k - 1] {
                let size = |i: usize| sizes.get(i).copied().unwrap_or(Size::Standard);
                let laid: Vec<(Id, Vec3, Size)> = places(count, middle)
                    .iter()
                    .enumerate()
                    .map(|(i, t)| (t.1, t.4, size(i)))
                    .collect();
                let sized: Vec<(Vec3, Size)> = laid.iter().map(|l| (l.1, l.2)).collect();
                // As worldd's engine has them: at rest, or on a place walk of this activity, which ends where it
                // stands as the leaver has left (#7111: the last leaver leaves on its way).
                let moving = b.runner.running_bodies();
                let walks = b.place_walks();
                let mut on_way = 0;
                let still: Vec<(Vec3, Size)> = at[count..]
                    .iter()
                    .enumerate()
                    .filter(|(_, (who, _))| {
                        let walking = walks.contains(&(activity, *who));
                        on_way += usize::from(walking);
                        !moving.contains(who) || walking
                    })
                    .map(|(i, (who, _))| (pos(&b, *who), size(count + i)))
                    .collect();
                let from: Vec<Vec3> = laid.iter().map(|l| pos(&b, l.0)).collect();
                let town = &mut b.town;
                let stood = |(dx, dz): (i64, i64)| {
                    laid.iter()
                        .zip(&from)
                        .filter(|((who, p, _), f)| {
                            let p = Vec3::new(p.x + dx, p.y, p.z + dz);
                            town.view_for(*who)
                                .is_ok_and(|v| v.stand_reached(ground, p, (ground, **f)).is_some())
                        })
                        .count()
                };
                let (dx, dz) = sim::activity::places::clear_of(&sized, &still, middle, stood);
                middle = Vec3::new(middle.x + dx, 0, middle.z + dz);
                left_on_way += on_way;
                println!(
                    "{shape:?} of {count}: laid {dx} µm, {dz} µm off the bodies at rest ({on_way} left on its way)"
                );
            }
            let todo = places(count, middle);
            let mut left = todo.clone();
            let mut offs: BTreeSet<Id> = BTreeSet::new();
            // A second to the next join or leave; all have joined, or all the leavers left: until every taking ends.
            let settle = count == n || k + 1 == counts.len();
            for tick in 0..if settle { 2400 } else { 20 } {
                let taken = b.take_places(&left);
                offs.extend(taken.off.iter().map(|o| o.1));
                left.retain(|t| {
                    !taken.placed.contains(&(t.0, t.1)) && !taken.off.contains(&(t.0, t.1))
                });
                // The walks that ended in this pass, and those that began.
                let live: BTreeMap<Id, (Id, Vec3)> = b
                    .place_moves
                    .iter()
                    .map(|((_, who), &(id, goal, ..))| (*who, (id, goal)))
                    .collect();
                walks.retain(|who, (w, goal, began)| {
                    if live.get(who).is_some_and(|(l, _)| l == w) {
                        return true;
                    }
                    let gap = flat(pos(&b, *who), *goal);
                    ends += 1;
                    on += usize::from(gap <= i128::from(ON_PLACE));
                    away = away.max(gap - *began);
                    false
                });
                for (who, (w, goal)) in live {
                    sent.insert(who);
                    let began = flat(pos(&b, who), goal);
                    walks.entry(who).or_insert((w, goal, began));
                }
                if settle && left.is_empty() {
                    println!("{shape:?} of {count}: every taking ended after {tick} ticks");
                    break;
                }
                now += 50_000;
                b.step(now);
            }
            if !settle {
                continue;
            }
            let off: Vec<i128> = todo.iter().map(|t| flat(pos(&b, t.1), t.4)).collect();
            let placed = off.iter().filter(|d| **d <= i128::from(ON_PLACE)).count();
            let mut nearest = i128::MAX;
            for (i, t) in todo.iter().enumerate() {
                for u in &todo[i + 1..] {
                    nearest = nearest.min(flat(pos(&b, t.1), pos(&b, u.1)));
                }
            }
            println!(
                "{shape:?} of {count}: {placed} of {count} members on their places (off {off:?} µm); the nearest two \
                 {nearest} µm apart; walk ends on their place so far: {on} of {ends}; sent a place walk: {} of {n}",
                sent.len()
            );
            assert!(left.is_empty(), "takings never ended: {left:?}");
            // Every member stands on its place, the leavers' too having left: none is reported off.
            for (t, d) in todo.iter().zip(&off) {
                let on_place = *d <= i128::from(ON_PLACE);
                assert!(
                    on_place && !offs.contains(&t.1),
                    "{shape:?} of {count}: off their places {off:?} µm"
                );
            }
            assert!(
                nearest
                    >= 2 * i128::from(Size::Standard.radius_mm()) * 1000 - 2 * i128::from(ON_PLACE),
                "two members {nearest} µm apart"
            );
        }
        assert_eq!(sent.len(), n, "every member is sent a place walk: {sent:?}");
        assert!(
            away <= 300_000,
            "a place walk left its member {away} µm farther from its place than it began"
        );
        left_on_way
    }

    /// #7044, #6481's ring scene (A1): twelve on a 1.2 m grid join a ring 0.9 m apart one a second, then four leave.
    #[test]
    fn a_ring_joined_one_by_one_closes_with_every_member_on_its_place() {
        let grid = [
            (-0.6, 0.0),
            (0.6, 0.0),
            (-1.8, 0.0),
            (1.8, 0.0),
            (-1.8, -1.2),
            (-0.6, -1.2),
            (0.6, -1.2),
            (1.8, -1.2),
            (-1.8, 1.2),
            (-0.6, 1.2),
            (0.6, 1.2),
            (1.8, 1.2),
        ];
        joined_one_by_one(replica::arrange::Shape::Ring, 900_000, &grid, 4, &[]);
    }

    /// #7044, #6481's rows scene (A2): twenty on a 1.2 m grid join rows 1.5 m apart one a second.
    #[test]
    fn rows_joined_one_by_one_close_with_every_member_on_its_place() {
        let mut grid = vec![(0.0, -0.6), (0.0, 0.6)];
        for z in [-1.8, -0.6, 0.6, 1.8] {
            for x in [-2.4, -1.2, 0.0, 1.2, 2.4] {
                if !grid.contains(&(x, z)) {
                    grid.push((x, z));
                }
            }
        }
        joined_one_by_one(replica::arrange::Shape::Rows, 1_500_000, &grid, 0, &[]);
    }

    /// #7081 A1: #6481's scenes with bodies of mixed sizes, as its renders have them (giant, large, medium, and a
    /// standard one), at rest on a grid wide enough for them. The ring and the rows are spaced by their members' rooms
    /// (`replica::arrange::around_sized`), so every member is granted its own place and ends on it.
    #[test]
    fn a_ring_and_rows_of_mixed_sizes_close_with_every_member_on_its_place() {
        let size = |i: usize| match i {
            _ if i % 7 == 1 => Size::Giant,
            _ if i % 5 == 2 => Size::Large,
            _ if i % 6 == 3 => Size::Standard,
            _ => Size::Medium,
        };
        let mut grid = Vec::new();
        for z in [-6.0, -2.0, 2.0, 6.0] {
            for x in [-8.0, -4.0, 0.0, 4.0, 8.0] {
                grid.push((x, z));
            }
        }
        let sizes: Vec<Size> = (0..grid.len()).map(size).collect();
        // #7111: four leave the ring, one a second, some on their way to their places; each who stays ends on its own.
        let on_way = joined_one_by_one(
            replica::arrange::Shape::Ring,
            900_000,
            &grid[4..16],
            4,
            &sizes[4..16],
        );
        assert!(on_way > 0, "a leaver left on its way to its place");
        joined_one_by_one(replica::arrange::Shape::Rows, 1_500_000, &grid, 0, &sizes);
    }
}

#[cfg(test)]
#[path = "bodies_thing_tests.rs"]
mod thing_tests;
