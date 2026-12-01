//! The engine's own acts in a running world (Engine v2 C2, #3366): joint activities (B5) and their offers (E8), and
//! carrying together (B9), each asked by a Soul's intent through the gateway. No code here names a kind.
//!
//! - **Verbs.** An engine act is an act verb in its system's namespace ([`Verb::of`]): `activity:propose`, `:offer`,
//!   `:join`, `:accept`, `:decline`, `:start` and `:leave`, and `carry:lift` and `carry:set-down`. They are not
//!   `souls:` verbs: T10 rule 4 keeps those a closed list of moves, cancels and orders, and an intent with any other
//!   `souls:` verb is refused `order-unknown` before it reaches the world.
//! - **Parameters.** The target is the place (propose, offer), the activity (join, start, leave, lift, set down) or the
//!   offer (accept, decline). Propose: 1 the activity's kind. Offer: 1 the kind, 2 the asker's role, 3 the bodies
//!   asked (ids), 4 for a give the thing the asker holds (0.133 R4: accepting hands it over, `sim::activity::offer`). Join: 1 the place, a role by name or `souls:any` (#5372), 2 the revision (default 1). Lift: 1 the thing carried, 2 where its front goes (optional, `[x, y, z]` µm: the way there is swept first, 0.135 C2). Its two carriers are the
//!   activity's first two members, the first in front; each member after them carries beside it, at a grip between
//!   (0.135 C5: one at each grip, `carry-crew-too-large`; nobody joins while it is lifted, `carry-lifted`). Only a load is lifted, a kind whose entry states its grips
//!   (`lift-not-a-load`), and only in a carry, an activity whose kind has a slot 1 for a thing (`not-a-carry`, 0.135
//!   C4). `carrier:steer`, `carrier:stop` and `carrier:land` steer the
//!   boat the Soul sits in ([`crate::carrier`], #3603): the target the boat, steer's 1 a point `[x, z]` µm (land's 1
//!   optional, a point by its home).
//! - **Seating parts** (0.135 A2, [`crate::assembly`]): `part:take`, `part:unseat` and `part:put`, the target the crew's
//!   activity (its members, the first in front). Take and unseat: 1 the part, by at least its kind's carry crew and no
//!   more than its grips take (`carry-crew-too-small`, `carry-crew-too-large`). Seat: 1 the node it goes in, 2 its
//!   slot, or 3 a point `[x, y, z]` µm in that node's frame, 4 the parts it joins (ids; by default a bearing part
//!   joins the bay's standing parts, a resting one its bearing parts). Their commits go through the walkers' maps, so
//!   they are answered then.
//! - **Written once, as the Soul's.** Each system writes through its own writer onto a copy of the tree; its entries,
//!   caused by the intent and acted by its Soul, are applied to the world with the tick's other entries
//!   ([`Engine::out`]), so the intent's receipt names them. An act is answered at once: a receipt, or its refusal by
//!   name (a take or a seating once its commit is written, below; a lift that names where its front goes once its way
//!   comes back, [`WayAsk`]). A carry in progress is sampled each tick between
//!   its carriers ([`Engine::tick`]). A carry that breaks off (a carrier's leave, carriers drifted apart, a restart)
//!   sets its load down where it is and says why (0.135 C3).
//! - **A restart keeps its activities** (E26, #3329): once the bodies are back, [`Engine::restore`] reads them from
//!   their nodes and membership links, so a member speaks in one and leaves it as before. Open offers and carries in
//!   progress are not restored.
//! - **A member whose Soul's client is away two minutes leaves** (#5378, [`Engine::gone`], told by `crate::away`):
//!   as its own leave would, a membership change only; a part that would fall stays held, the world naming who is
//!   missing. An activity whose last member goes ends.
//!
//! A served world reads its activity kinds from its entries (`crate::serve::activity_kinds`) and births its Souls'
//! bodies as tree nodes (C3), so these acts run there as in a world given them (0.135 A2's served test,
//! `tests/edit_served.rs`).
//!
//! Not here: the view tier addressing an offer to the bodies asked (#3368's follow-up).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use replica::activity::ActivityKind;
use replica::effects::{Actor, Cause, Effect, Header, Refusal, read_id};
use replica::encode::{Name, Value};
use replica::ids::{Id, Minter, Scope};
use replica::moves::{Effector, Move};
use replica::pose::Vec3;
use replica::rules::json::Value as Json;
use replica::time::{Mapping, Micros, Tempo, TickRate, Timeline};
use replica::tree::{Handle, Rules, Tree};
use replica::world_model::plain;
use replica::world_model::show;
use sim::activity::carry::grips::{self, Grip, Holds};
use sim::activity::carry::{Carry, Fixed, Load, turn};
use sim::activity::{Activities, Ask};
use sim::controller::Controller;
use sim::moves::{Moves, Reach};
use sim::slots::Slots;
use sim::timers::DueList;

mod raise;
mod turning;

type R<T> = Result<T, Refusal>;

fn refusal(name: &'static str, detail: impl Into<String>) -> Refusal {
    Refusal {
        name,
        detail: detail.into(),
    }
}

/// A crew member's leave refused because what it holds up would then stand or hang unheld (B18's `support.none`,
/// `support.holders`), with the next step that frees it (E16): a lone holder lays the part down (`part:unseat`, beside
/// its bay); one of a crew takes it down with the others first, or leaves once another Soul holds it too. Any other
/// refusal is returned as it is.
fn held_up(r: Refusal, lone: bool) -> Refusal {
    if !matches!(r.name, "support.none" | "support.holders") {
        return r;
    }
    let next = if lone {
        "lay it down first (part:unseat), then leave"
    } else {
        "take it down together first (part:unseat), or leave once another Soul holds it"
    };
    refusal(r.name, format!("{}; next: {next}", r.detail))
}

/// The walk parameter that names the crew a walk carries a load with (#5373): its activity's id. Beside parameter 1
/// (the point), 2 (the gait) and 3 (the carry's heading at the goal). While a load is carried, only such a walk moves
/// a carrier: it leads the whole crew, whoever sends it.
pub const CREW_WALK: u64 = 4;
/// How near its goal's slot a crew's walk sent by one who did not open it must end, beyond the load's length, µm
/// (#5373).
pub const GOAL_NEAR: i64 = 2_000_000;

/// Crew `activity`'s goal on `tree` (`sim::activity::carry::F_GOAL`, #5373): its bay and slot, if it names one.
fn goal_of(tree: &Tree, activity: Id) -> Option<(Id, u64)> {
    let n = tree.handle(activity).and_then(|h| tree.node(h))?;
    match n.fields().get(&sim::activity::carry::F_GOAL)? {
        Value::Array(v) => match v.as_slice() {
            [bay, Value::Uint(slot)] => Some((read_id(bay).ok()?, *slot)),
            _ => None,
        },
        _ => None,
    }
}

/// Crew `activity`'s load field on `tree` (`sim::activity::carry::F_LOAD`, #5412): the load its goal named, if any.
fn named_load(tree: &Tree, activity: Id) -> Option<Id> {
    let n = tree.handle(activity).and_then(|h| tree.node(h))?;
    match n.fields().get(&sim::activity::carry::F_LOAD)? {
        Value::Array(v) => match v.as_slice() {
            [load] => read_id(load).ok(),
            _ => None,
        },
        _ => None,
    }
}

/// An engine act's verb.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
    Propose,
    Offer,
    Join,
    Accept,
    Decline,
    Start,
    Leave,
    Lift,
    SetDown,
    /// A rider steers or lands the boat it sits in (#3603, [`crate::carrier`]).
    Steer,
    Land,
    Stop,
    /// A crew takes a part, takes one out of a bay, or asm the part it carries (0.135 A2, [`crate::assembly`]).
    Take,
    Unseat,
    Put,
    /// A crew tilts a lying part up about its foot until it stands, held, or lays a standing one down (#5067,
    /// [`raise`]).
    Raise,
    Lower,
    /// A crew turns the load it carries about its middle (#5067, [`turning`]).
    Turn,
    /// A crew's opener names the bay slot its load goes to (#5373, `sim::activity::carry::F_GOAL`).
    Goal,
}

impl Verb {
    /// Whether the act is answered once its entries are committed through the walkers' maps, not at once (a take or
    /// a seating, 0.135 A2).
    pub fn deferred(self) -> bool {
        matches!(
            self,
            Verb::Take | Verb::Unseat | Verb::Put | Verb::Raise | Verb::Lower
        )
    }

    /// The engine act a verb names, if it names one.
    pub fn of(verb: &str) -> Option<Verb> {
        Some(match verb {
            "activity:propose" => Verb::Propose,
            "activity:offer" => Verb::Offer,
            "activity:join" => Verb::Join,
            "activity:accept" => Verb::Accept,
            "activity:decline" => Verb::Decline,
            "activity:start" => Verb::Start,
            "activity:leave" => Verb::Leave,
            "carry:lift" => Verb::Lift,
            "carry:set-down" => Verb::SetDown,
            "carrier:steer" => Verb::Steer,
            "carrier:land" => Verb::Land,
            "carrier:stop" => Verb::Stop,
            "part:take" => Verb::Take,
            "part:unseat" => Verb::Unseat,
            "part:put" => Verb::Put,
            "part:raise" => Verb::Raise,
            "part:lower" => Verb::Lower,
            "carry:turn" => Verb::Turn,
            "carry:goal" => Verb::Goal,
            _ => return None,
        })
    }
}

/// An engine act as the clock thread takes it.
#[derive(Clone, Debug)]
pub struct Act {
    pub id: Id,
    pub soul: Id,
    pub body: Id,
    pub verb: Verb,
    pub target: Option<Id>,
    pub params: BTreeMap<u64, Value>,
}

/// A take waiting for its commit (0.135 A2): the crew's ground, its node's place and turn between its carriers, their
/// span, each side carrier's place at the part (C5), and (#5067) the node's pose where the part was taken and where
/// the part lay on that ground: its carry's track starts there.
type Taking = (
    Id,
    Vec3,
    replica::pose::Quat,
    i64,
    Vec<(Id, [i64; 2])>,
    (Vec3, replica::pose::Quat),
    (Vec3, replica::pose::Quat),
    bool,
    // An unseat (`part:unseat`): its way out of the slot goes at a set-in's pace (#5067).
    bool,
);

/// A carrying ground's fixed geometry and what it was read at (0.135 C7, [`Engine`]'s `fixed`): the walkers' ground
/// versions, and the carries on it, each by its activity and when it began; the geometry with its seated parts
/// (#5571, [`with_seated`]), and those parts alone.
type FixedRead = (sim::ground::Versions, Vec<(Id, Micros)>, Fixed, Seated);

/// The parts seated on a ground whose kinds give them no boxes of their own (#5571): a part lower than a step where it
/// lies (`replica::kinds::place::FLAT`: a beam, a 2x4, a rail) has no walk outline, so neither the walkers' ground nor
/// [`Fixed::of`] holds it, yet seated in a slot its holder gives a point for (at knee or chest height) a body or a load
/// carried into it would pass through it. Each is read by its kind's bounds as the world's entries state them
/// (`loads`), as a fed part reads them ([`bay_fixed`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Seated {
    /// Their boxes on the ground's plan, each with the heights it spans above the ground under its middle (µm).
    pub fixed: Fixed,
    /// For each box, in order: the part, the thing on the ground that holds it (its assembly), and the heights it
    /// spans in the ground's frame (µm).
    pub parts: Vec<(Id, Id, [i64; 2])>,
    /// #5658: the ground's fixed geometry less every part's boxes: what nothing is ever let through (a wall, a
    /// building, a thing that is not carried). Empty until [`fixed_seated`] reads it.
    pub hard: Fixed,
    /// #5658: the boxes of the parts on the ground that have boxes of their own ([`part_rings`]: a frame's posts).
    pub soft: Fixed,
}

/// The parts seated on `ground` ([`Seated`]): every node riding a slot its parent gives a point for, not carried and
/// with no boxes of its own, whose kind `loads` states, its box over a step above the ground under it.
fn seated(tree: &Tree, loads: &BTreeMap<String, Load>, ground: Id) -> Result<Seated, String> {
    use sim::ground::scene::{F_SOLIDS, Terrain, carried, slot_point, xform_to};
    let gh = tree.handle(ground).ok_or("no such ground")?;
    let terrain = Terrain::of(tree, ground).ok().flatten();
    let (mut quads, mut heights, mut parts) = (Vec::new(), Vec::new(), Vec::new());
    let mut stack: Vec<(Handle, Option<Id>)> = vec![(gh, None)];
    while let Some((h, top)) = stack.pop() {
        for &c in tree.children(h).ok_or("a node that is gone")?.iter() {
            // A thing being carried is nowhere on the ground, nor what it holds (as `Fixed::of` reads it).
            if carried(tree, c) {
                continue;
            }
            let n = tree.node(c).ok_or("a node that is gone")?;
            let holder = top.unwrap_or_else(|| n.id());
            stack.push((c, Some(holder)));
            let pointed = n
                .slot()
                .zip(n.parent().and_then(|p| tree.handle(p)))
                .is_some_and(|(sl, p)| slot_point(tree, p, sl).is_some());
            if !pointed || n.fields().contains_key(&F_SOLIDS) {
                continue;
            }
            let Some(l) = loads.get(plain(n.kind().as_str())) else {
                continue;
            };
            let x = xform_to(tree, c, gh)?;
            let (m, e) = (l.middle, l.half);
            let corner = |sx: i64, sz: i64| {
                x.point(Vec3::new(m.x + sx * e.x, m.y, m.z + sz * e.z))
                    .map(|p| [p.x, p.z])
                    .map_err(|e| format!("{e:?}"))
            };
            let q = [
                corner(1, 1)?,
                corner(1, -1)?,
                corner(-1, -1)?,
                corner(-1, 1)?,
            ];
            let mid = x.point(m).map_err(|e| format!("{e:?}"))?;
            let (y0, y1) = (mid.y - e.y, mid.y + e.y);
            let g = Terrain::ground(terrain.as_ref(), mid.x, mid.z, y0);
            // As `Fixed::of` keeps a box: only one above a step.
            if y1 <= g + sim::ground::BODY_LOW * 1000 {
                continue;
            }
            quads.push(q);
            heights.push([y0 - g, y1 - g]);
            parts.push((n.id(), holder, [y0, y1]));
        }
    }
    Ok(Seated {
        fixed: Fixed::with_heights(quads, heights),
        parts,
        hard: Fixed::new(Vec::new()),
        soft: Fixed::new(Vec::new()),
    })
}

/// The outlines of the boxes of every part on `ground` that has boxes of its own (#5658): each node there, not carried,
/// whose kind `loads` states (a thing crews carry) and whose node holds boxes (a frame's posts), as the ground's scene
/// reads them. A crew, its load and a part it holds may be let through these as a last resort; nothing is let through
/// any other fixed box.
fn part_rings(
    tree: &Tree,
    loads: &BTreeMap<String, Load>,
    ground: Id,
) -> Result<Vec<sim::activity::carry::Quad>, String> {
    use sim::ground::scene::{F_SOLIDS, Scene, Terrain, carried};
    let gh = tree.handle(ground).ok_or("no such ground")?;
    let terrain = Terrain::of(tree, ground).ok().flatten();
    let mut rings = Vec::new();
    let mut stack = vec![gh];
    while let Some(h) = stack.pop() {
        for &c in tree.children(h).ok_or("a node that is gone")?.iter() {
            if carried(tree, c) {
                continue;
            }
            let n = tree.node(c).ok_or("a node that is gone")?;
            if n.fields().contains_key(&F_SOLIDS) && loads.contains_key(plain(n.kind().as_str())) {
                let scene = Scene::of_child(tree, gh, c, terrain.as_ref())?;
                rings.extend(scene.solids.iter().map(|s| s.ring));
            } else {
                stack.push(c);
            }
        }
    }
    Ok(rings)
}

/// `fixed` with the boxes of the parts seated on its ground (#5571): what a carried load must not meet.
fn with_seated(fixed: &Fixed, seated: &Seated) -> Fixed {
    let mut quads = fixed.quads.clone();
    let mut heights = fixed.heights.clone();
    quads.extend(seated.fixed.quads.iter().copied());
    heights.extend(seated.fixed.heights.iter().copied());
    Fixed::with_heights(quads, heights)
}

/// The fixed geometry of `ground` with the parts seated on it (#5571), and those parts alone.
fn fixed_seated(
    tree: &Tree,
    loads: &BTreeMap<String, Load>,
    ground: Id,
) -> Result<(Fixed, Seated), String> {
    let fixed = Fixed::of(tree, ground)?;
    let mut s = seated(tree, loads, ground)?;
    // #5658: the parts' own boxes apart from everything else.
    let rings = part_rings(tree, loads, ground)?;
    let (mut hard, mut soft) = ((Vec::new(), Vec::new()), (Vec::new(), Vec::new()));
    for (q, h) in fixed.quads.iter().zip(&fixed.heights) {
        let to = if rings.contains(q) { &mut soft } else { &mut hard };
        to.0.push(*q);
        to.1.push(*h);
    }
    s.hard = Fixed::with_heights(hard.0, hard.1);
    s.soft = Fixed::with_heights(soft.0, soft.1);
    Ok((with_seated(&fixed, &s), s))
}

/// The engine's systems, with their own due list, moves and minter.
pub struct Engine {
    header: Header,
    rules: Rules,
    kinds: Vec<ActivityKind>,
    activities: Activities,
    carries: BTreeMap<Id, Carry>,
    due: DueList,
    moves: Moves,
    mint: Minter,
    /// Entries written and not yet applied.
    out: Vec<Effect>,
    /// The start's bay waits (#5374), each to be written in a part of its own ([`Engine::start_waits`]).
    waits: Vec<Effect>,
    /// Whether a creator's edit was committed since the last tick: the assemblies' facts are written again (E209).
    edited: bool,
    /// The boats steered off their own loops (#3603).
    steered: BTreeSet<Id>,
    /// Whether the rides' seat courses (N14) were written to their things at this start.

    /// The moves an activity's roles may name (0.134 T1): content's, [`crate::moves::library`].
    library: Vec<Move>,
    /// The world's clock, whose beats a dance's moves start on (0.134 T3): the world's own ([`Engine::with_beats`]).
    line: Timeline,
    /// The loads the world's entries state, by plain kind (0.135 C2, [`Engine::with_loads`]).
    loads: BTreeMap<String, Load>,
    /// Each load's grips by its entry's point names, by plain kind (#5067, [`grips::grips_of`]).
    grips: BTreeMap<String, Vec<Grip>>,
    /// The parts that are raised about a foot, by plain kind (#5067, `sim::activity::carry::raise::Spec`), and each
    /// crew's part on its way up or down ([`raise`]).
    raise_specs: BTreeMap<String, sim::activity::carry::raise::Spec>,
    raising: BTreeMap<Id, raise::Raising>,
    /// #5378: (crew, Soul) pairs whose gone member still holds the crew's part up alone, already said
    /// (`souls:hold-kept`): since when its client has been away, and the crew's members then.
    kept_named: BTreeMap<(Id, Id), (Micros, usize)>,
    /// Each crew's side carriers and their places while its part is on a seating's track (#5067): its carry, taken up
    /// again when the part comes back, keeps them.
    set_sides: BTreeMap<Id, Vec<(Id, [i64; 2])>>,
    /// Carriers to walk back beside their crew's part on a refused seating's way back (#5067), by crew: each begun at
    /// the next tick its body is free to be carried (`Engine::tick`).
    walk_back: Vec<(Id, Id, crate::assembly::Walk)>,
    /// The holds of each crew feeding its part in, as they were at the put (FOR-FABLE 6): a carrier who lets go on the
    /// slide is left out of the holds said from then, and is said again if the part comes back.
    fed_holds: BTreeMap<Id, Holds>,
    /// The crews' seating, when the world's kinds join parts (0.135 A2, [`Engine::with_structure`]).
    asm: Option<crate::assembly::Assembly>,
    /// Each take waiting for its commit: the crew's ground, its node's pose and its audience, to start its carry.
    taking: BTreeMap<Id, Taking>,
    /// The crews whose take is on its track into their hands (#5067): their holds are said in the phase `souls:lift`
    /// until the track ends (`souls:lifted`), then `souls:carry`, the part in their hands.
    take_lifting: BTreeSet<Id>,
    /// The entries the joined-part rule was read from, to read it again for the activities after a restart: the
    /// world's one shared library (M13, #5512).
    joining: Option<Arc<Json>>,
    /// Loads found riding a carry at a restart, set down at the first tick (0.135 C3): (activity, load).
    riding: Vec<(Id, Id)>,
    /// How often each retiring holder's set-down has been checked again (0.135 A2): its maps go stale as its body goes.
    retried: BTreeMap<Id, u8>,
    /// When each crew's seating at a track's end was first found stale (FOR-FABLE 15), and how long it may wait.
    seat_since: BTreeMap<Id, Micros>,
    seat_wait: Micros,
    /// Each carrying ground's fixed geometry, with what it was read at (0.135 C7): the walkers' ground versions and the
    /// carries on it then, each by its activity and when it began. A take, a lift or a set-down moves a load off or
    /// onto its ground without changing a walker's map (`crate::assembly::Ready::town_part`), so the versions alone
    /// would keep a part just taken where it stood, and a load just set down out of the geometry, until the next
    /// seating (two crews taking two bents at once).
    fixed: BTreeMap<Id, FixedRead>,
    /// The way searches lifts asked since the last call to [`Engine::ways_asked`], in order.
    asked: Vec<WayAsk>,
    /// Each lift waiting for its way, by intent: the act, run again when the way comes back ([`Engine::way_back`]).
    waiting: BTreeMap<Id, Act>,
    /// Each way back and not yet read by its lift run again, by intent: what was asked, and the way or its refusal.
    found: BTreeMap<Id, (WayAsk, Way)>,
    /// The world's entries by kind ([`Engine::with_loads`]): a seat's slots, which a touch reaches a seated body at.
    /// The world's one shared library (M13, #5512).
    entries: Arc<Json>,
    /// Each lifted carry whose front has walked (`v2/docs/moving-group.md` rule 3): its front, which leads, the
    /// front's latest walk, and the turn that walk takes the crew through, if any. While the carry lasts its other
    /// carriers keep their places from the front, by follow orders `crate::answers` keeps ([`Engine::carry_follows`]).
    led: BTreeMap<Id, Led>,
    /// Why each led carry broke off (its load set down by the world), until [`Engine::led_over`] reads it.
    broke: BTreeMap<Id, &'static str>,
    /// What each led carry that broke off `souls:carriers-apart` says of it (#5441: who was off its place, how far, what
    /// was in its way, where the load was set down, the next step), for its front's walk.
    broke_said: BTreeMap<Id, String>,
    /// Why and when each crew's carry last broke off, its part set down (#5067): a put by a crew that holds nothing
    /// says so, never a bare `part.not-held`.
    set_down_why: BTreeMap<Id, (&'static str, Micros)>,
    /// #5658: what started each lowering under way, by its crew: the fixed word its landing record says ([`Rested`]).
    /// It changes no movement.
    down_how: BTreeMap<Id, &'static str>,
    /// #5658: the last word said for each crew not let through ([`PASS_NOT`]), with the part. It changes no movement.
    pass_not: BTreeMap<Id, (&'static str, Id)>,
    /// #5658: loads that came to rest outside the tick's own lowering (set down at once, a last leave, a part
    /// lowered to lying), said by the next tick's [`landings`]. It changes no movement.
    rested: Vec<Rested>,
    /// Crews holding a standing part whose holders are to go to their stance beside its ends (#5067, E209), and each
    /// holder on its way there: where it stands then and the point it faces.
    stances: BTreeSet<Id>,
    stance_face: BTreeMap<Id, (Id, Vec3, Vec3)>,
    /// Acts held while a carry's node is on a lift's or a set-down's track (#5067), by the carry: a set-down or a put
    /// asked during its lift, the last member's leave during its set-down (its node holds the load until it rests).
    /// Each runs again when the track ends ([`Engine::reruns`]), answered then.
    held: BTreeMap<Id, Vec<Act>>,
    /// Held acts whose track has ended, to be run again.
    rerun: Vec<Act>,
    /// The crews whose load came to rest this tick (#5533): its move out of the crew's slot is not yet in the tree the
    /// tick's acts read. Cleared as each tick begins.
    landed: BTreeSet<Id>,
    /// Each crew's set-down on its way down, by the carry: its intent, answered when the load rests (#5067).
    answering: BTreeMap<Id, Id>,
    /// Set-downs whose load rests (or whose carry is gone), to be answered with their receipts.
    answered: Vec<Id>,
    /// The walks that name a loaded crew (#5373, walk parameter [`CREW_WALK`]), by intent, until each starts: such a
    /// walk leads its crew ([`Engine::walked`]), or is already done while another member's leads it.
    marked: BTreeMap<Id, Id>,
    /// The crews whose node holds a goal (#5373, `sim::activity::carry::F_GOAL`), and whether each has held its load
    /// since: the goal is set to `[]` once a part is seated in its slot, or once the load it held is set down.
    goals: BTreeMap<Id, bool>,
    /// The crews that have said `souls:activity-ready` (#5412) and are ready still: each says it again only once it
    /// has stopped being ready and is ready again.
    ready: BTreeSet<Id>,
    /// The seated-part trial (#5642, [`Engine::with_passes`]): none unless this process was started with it on. Never
    /// kept in the world.
    passes: Option<Passes>,
    /// #5658: the takes waiting while the world walks a carrier to its place at the part ([`walk_in_places`]): by
    /// crew, the take's intent and for how many ticks it has waited.
    walk_ins: BTreeMap<Id, (Id, u32)>,
    /// #5658: the acts begun since the last call whose own move takes longer than an act is open for by default (a
    /// take that walks a carrier to its place), each with when it is due at the latest
    /// ([`Engine::long_acts`]).
    long: Vec<(Id, Micros)>,
    /// #5658: the led carries whose load met only a part's own box on its last step, and for how many steps in a row:
    /// its sample is held back while its walk is asked through ([`Engine::may_pass`]); at the third it is set down as
    /// any blocked carry is.
    load_met: BTreeMap<Id, u32>,
}

/// #5658: how long a take stays open from when a carrier is walked to its place, µs: the walk in ([`WALK_IN_TICKS`]) and
/// the lift, with room.
const TAKE_OPEN: Micros = 40_000_000;

/// #5658: how far off its place at a part a carrier may stand for a take to walk it there (further, the take is
/// refused naming where to stand, as before), how near counts as there, the pace it is walked at (µm a second), and for
/// how many ticks a take waits for it.
const WALK_IN_FAR: i64 = 3_000_000;
const WALK_IN_NEAR: i64 = 50_000;
const WALK_IN_PACE: i64 = 700_000;
const WALK_IN_TICKS: u32 = 200;

/// Where the front and the back of `crew` stand to take `part` as it lies on `ground` (#5658), as a refused take
/// names them ([`crate::assembly::Crew::reach`]): each body, where it stands now, and its place on the plan, beyond
/// its end of the part along its length, the front at the end it stands nearer. None for a part that does not lie.
fn walk_in_places(
    tree: &Tree,
    crew: &crate::assembly::Crew<'_>,
    part: Id,
    ground: Id,
) -> Option<[(Id, Vec3, [i64; 2]); 2]> {
    let at = sim::ground::scene::xform_to(tree, tree.handle(part)?, tree.handle(ground)?).ok()?;
    let axis = crew.load.lies_along(at.rot).ok()??;
    let off = at.rot.rotate(crew.load.middle).ok()?;
    let middle = [at.pos.x + off.x, at.pos.z + off.z];
    let (f, k) = (crew.front.feet, crew.back.feet);
    let line = [i128::from(f.x - k.x), i128::from(f.z - k.z)];
    let back = i128::from(axis[0]) * line[0] + i128::from(axis[1]) * line[1] < 0;
    let (load, a) = match back {
        true => (crew.load.reversed().ok()?, [-axis[0], -axis[1]]),
        false => (*crew.load, axis),
    };
    let [b, fr] = load.places();
    Some([
        (crew.front.body, f, Load::stand_at(middle, a, [fr, 0])),
        (crew.back.body, k, Load::stand_at(middle, a, [b, 0])),
    ])
}

/// The seated-part trial's state (#5642): a led carry refused for a seated part ([`Engine::walking_into_seated`]) is
/// let through that part alone on a later walk its Soul's agent sends, when [`Engine::may_pass`] holds.
#[derive(Clone, Debug, Default)]
struct Passes {
    /// The part each carry was last refused for.
    kept: BTreeMap<Id, Kept>,
    /// Each walk let through, until it ends, whatever becomes of its crew.
    going: BTreeMap<Id, Pass>,
}

/// The seated part a carry was last refused for: the walk refused, when that carry began (a crew's id outlives its
/// carry), and where the part was seated then.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Kept {
    part: Id,
    walk: Id,
    began: Micros,
    at: PartAt,
}

/// Where a part is seated: its node and slot, and its place on its carry's ground.
type PartAt = (Option<Id>, Option<u64>, Vec3, replica::pose::Quat);

/// A led walk let through the part its carry was last refused for (#5642): the carry, the walk and the Soul whose agent
/// sent it, the part, and its carriers, each held to [`PASS_PACE`] until the walk ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pass {
    pub activity: Id,
    pub walk: Id,
    /// The body that walks it.
    pub leader: Id,
    pub soul: Id,
    pub part: Id,
    pub carriers: Vec<Id>,
}

impl Pass {
    /// The world's entry for it at `at`, on the world's root `root` (its crew may be gone by its end): `souls:pass` as
    /// it is let through, or `souls:passed` with why its walk ended. Its event's fields: 1 the crew, 2 the part, 3 the
    /// Soul who sent the walk, 4 the walk, 5 why it ended.
    pub fn entry(&self, root: Id, at: Micros, ended: Option<&str>) -> Effect {
        let mut fields = BTreeMap::from([
            (1, self.activity.to_value()),
            (2, self.part.to_value()),
            (3, self.soul.to_value()),
            (4, self.walk.to_value()),
        ]);
        if let Some(why) = ended {
            fields.insert(5, Value::Bytes(why.as_bytes().to_vec()));
        }
        let name = ended.map_or(PASS, |_| PASSED);
        Effect {
            envelope: replica::effects::Envelope {
                sequence: 0,
                at,
                cause: Cause::World,
                actor: Actor::World,
                audience: replica::world_model::Audience::Everyone,
                node: root,
            },
            body: replica::effects::Body::Changes(Vec::new()),
            events: Some(vec![replica::effects::Event {
                name: Name::new(name).unwrap_or_else(|| unreachable!("a name")),
                fields,
                changes: Vec::new(),
                rest: replica::effects::Rest::new(),
            }]),
            rest: replica::effects::Rest::new(),
        }
    }
}

/// A lifted carry's front walking (moving-group rule 3): its body, its walk, and where that walk turns the crew: the
/// walk's goal and the carry's heading there (x, z on its ground's plan, from its back toward its front), when the walk
/// names one (walk parameter 3, the client's `carry to <bay> <slot>`) or goes to a pose of the carry's way (0.135 R2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Led {
    pub front: Id,
    pub walk: Id,
    pub turn: Option<([i64; 2], [i64; 2])>,
    /// How far its carrier furthest off its place was as this walk began, µm (#5441, [`Engine::held_up`]).
    pub from: i64,
    /// The walk's goal on its ground, when it names one (#5571, [`Engine::walking_into_seated`]).
    pub goal: Option<Vec3>,
}

/// A carrier keeping its place in a led carry (moving-group rule 3): the carry, its front, the carrier's body and
/// Soul, its place in the carry's frame (`[along, across]` µm from the front, +along from the back toward the front,
/// +across as [`Carry::place_of`] has it), the carry's heading now (from its last sample) and the front's walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keeps {
    pub activity: Id,
    pub front: Id,
    pub walker: Id,
    pub soul: Id,
    pub place: [i64; 2],
    pub heading: [i64; 2],
    pub led: Led,
}

/// A place `[along, across]` in a carry's frame as an offset on the plan, the carry heading `h` (x, z, any length,
/// not zero): along `h` and across it (`[-h.z, h.x]`), as [`Carry::place_of`] reads a place.
pub fn on_plan(place: [i64; 2], h: [i64; 2]) -> [i64; 2] {
    let (h0, h1) = (i128::from(h[0]), i128::from(h[1]));
    let l = h0
        .saturating_mul(h0)
        .saturating_add(h1.saturating_mul(h1))
        .isqrt()
        .max(1);
    let (a, c) = (i128::from(place[0]), i128::from(place[1]));
    let v = |n: i128| i64::try_from(n / l).unwrap_or(0);
    [
        v(a.saturating_mul(h0).saturating_sub(c.saturating_mul(h1))),
        v(a.saturating_mul(h1).saturating_add(c.saturating_mul(h0))),
    ]
}

/// The most a walk's heading for its carry (parameter 3) may be on either axis, µm: a direction, read at any length
/// up to this; one beyond is no heading.
pub const HEADING_MOST: i64 = 1 << 40;

/// How near a pose of a carry's way (0.135 R2) its front's walk must go to turn the crew to that pose, µm: half the
/// way's lattice step.
pub const WAY_POSE_NEAR: i64 = turn::STEP / 2;

/// The kind of thing an activity of `kind` is played at (its entry's own, `<entry>_activity`), when its entry in
/// `entries` plays it through forms; None for one played anywhere (a touch, a dance) or a kind of no entry.
pub fn at_its_thing<'a>(entries: &'a Json, kind: &Name) -> Option<&'a str> {
    let entry = plain(kind.as_str()).strip_suffix("_activity")?;
    let (k, e) = entries.obj()?.iter().find(|(k, _)| k == entry)?;
    e.get("forms")
        .and_then(Json::obj)
        .is_some_and(|f| !f.is_empty())
        .then_some(k.as_str())
}

/// A lift's way, found: none for a straight way, else the poses of one that turns the load, or its refusal.
pub type Way = R<Option<Vec<turn::Ends>>>;

/// A lift's way (0.135 R2, off the clock): a lift that names where its front goes has its way swept and, when the
/// straight way clips, a way that turns the load searched ([`Load::way_to`]) on a thread of its own, never on the
/// world's clock. The lift is answered when the way comes back, in the order the ways were asked; in lockstep the
/// clock waits for it before the next tick, as for every check, so the same inputs land the lift at the same tick.
/// The same inputs give the same way on any thread.
#[derive(Clone, Debug)]
pub struct WayAsk {
    /// The lift's intent.
    pub intent: Id,
    pub load: Load,
    pub fixed: Arc<Fixed>,
    /// Where the front and the back carriers stand, and where the front goes, on the open ground's plan, µm.
    pub front: [i64; 2],
    pub back: [i64; 2],
    pub to: [i64; 2],
}

impl WayAsk {
    /// The sweep and the search, off the clock.
    pub fn search(&self) -> Way {
        self.load
            .way_to(&self.fixed, self.front, self.back, self.to)
    }

    /// Whether `other` asks the same search.
    fn same(&self, other: &WayAsk) -> bool {
        (self.intent, self.load, self.front, self.back, self.to)
            == (other.intent, other.load, other.front, other.back, other.to)
            && *self.fixed == *other.fixed
    }
}

/// The holds kept on `activity`'s node (#5067, [`grips::F_GRIPS`]), if it keeps any.
pub fn holds_on(tree: &Tree, activity: Id) -> Option<Holds> {
    let n = tree.handle(activity).and_then(|h| tree.node(h))?;
    Holds::read(n.fields().get(&grips::F_GRIPS)?)
}

/// `activity`'s holds kept on its node said again in `phase`, from `by`'s time until `until` (a track's end), the same
/// carriers on the same grips (#5067); nothing when it keeps none.
fn regrip(
    activities: &mut Activities,
    tree: &mut Tree,
    activity: Id,
    phase: &str,
    until: Option<Micros>,
    by: (Micros, Actor, Cause),
) -> R<()> {
    let Some(mut h) = holds_on(tree, activity) else {
        return Ok(());
    };
    h.phase = phase.to_owned();
    h.since = by.0;
    h.until = until;
    activities.next = tree.next();
    activities.carry_grips(tree, activity, &h, by)
}

/// `activity`'s crew goes on holding its standing part (#5067): its holds said [`grips::HELD`], each holder's hands on
/// its end of the part, in its own plane, at a standing body's height ([`grips::standing`], E209), `half` being the
/// part's half size (µm).
fn hold_standing(
    activities: &mut Activities,
    tree: &mut Tree,
    activity: Id,
    half: Option<Vec3>,
    by: (Micros, Actor, Cause),
) -> R<()> {
    let Some(mut h) = holds_on(tree, activity) else {
        return Ok(());
    };
    if let Some(half) = half {
        h.holds = grips::standing(&h.holds, half);
    }
    h.phase = grips::HELD.to_owned();
    h.since = by.0;
    h.until = None;
    activities.next = tree.next();
    activities.carry_grips(tree, activity, &h, by)
}

/// `activity`'s carriers let go of their grips as its load comes to rest (#5067): at once for a load set down at once,
/// at the end of its set-down's track otherwise. A failure is said and changes nothing.
fn let_go(activities: &mut Activities, tree: &mut Tree, activity: Id, by: (Micros, Actor, Cause)) {
    if let Err(r) = regrip(activities, tree, activity, grips::RELEASED, None, by) {
        eprintln!(
            "worldd: the grips of {} were not let go: {r}",
            show(activity)
        );
    }
}

/// Sets `carry`'s load down where the carry last had it, at rest on `ground`, and has the world say `why`
/// (`souls:carry-set-down`, 0.135 C3): on a set-down's track (#5067, [`Carry::release`]), so the caller keeps the carry
/// until it rests ([`Carry::lowering`]); a lift's track is ended by name first (`souls:lift-cancelled`) and the load
/// goes back along it to where it lay. A carry already on its way down keeps to its track and nothing is said. Its
/// entries are stamped with `by`'s intent and Soul, or the world's, and go in the activities' stream, so every entry
/// leaves the engine in the order it was written.
#[allow(clippy::too_many_arguments)]
fn break_off(
    carry: &mut Carry,
    activities: &mut Activities,
    tree: &mut Tree,
    now: Micros,
    here: Option<((Vec3, replica::pose::Quat), Option<i64>)>,
    why: &'static str,
    by: Option<(Id, Id)>,
    more: BTreeMap<u64, Value>,
) -> R<()> {
    if carry.lowering() {
        return Ok(());
    }
    let lift = carry.hoist.filter(|_| carry.lifting());
    let track = carry.release(tree, now, carry.ground, here, why)?;
    let mut effects: Vec<Effect> = carry.log.parts.drain(..).flatten().collect();
    for e in &mut effects {
        if let Some((intent, soul)) = by {
            e.envelope.cause = Cause::Intent(intent);
            e.envelope.actor = Actor::Soul(soul);
        }
    }
    activities.stream.extend(effects);
    activities.next = tree.next();
    let (actor, cause) = match by {
        Some((intent, soul)) => (Actor::Soul(soul), Cause::Intent(intent)),
        None => (Actor::World, Cause::World),
    };
    let (a, load) = (carry.activity, carry.board);
    if let Some(h) = lift {
        let w = (now, actor, cause);
        activities.carry_track(
            tree,
            a,
            load,
            "souls:lift-cancelled",
            (h.t0, now),
            Some(why),
            w,
        )?;
    }
    if let Some(t) = track {
        let w = (now, actor, cause);
        activities.carry_track(tree, a, load, "souls:set-down", t, Some(why), w)?;
    }
    activities.carry_set_down_with(tree, a, load, why, (now, actor, cause), more)?;
    // #5067: its carriers let go of their grips when the load rests: now when it is set down at once, else at the end
    // of its set-down's track ([`let_go`]).
    if !carry.lowering() {
        let_go(activities, tree, a, (now, actor, cause));
    }
    Ok(())
}

/// Where bodies stand, read from the controller before a move needs them (0.134 T1): a move one member of an activity
/// aims at another reaches across x and z from feet to feet, on one floor; on two floors it reaches nothing. A seated,
/// lying or riding body is where its seat is ([`feet_of`]), as the served world's reach reads it, not at its slot
/// frame's zero.
struct Feet(BTreeMap<Id, (Id, [i64; 2])>);

impl Feet {
    fn of(
        c: &Controller,
        tree: &Tree,
        entries: &Json,
        bodies: impl IntoIterator<Item = Id>,
    ) -> Feet {
        Feet(
            bodies
                .into_iter()
                .filter_map(|b| c.body(b).map(|m| (b, feet_of(tree, entries, &m.pose))))
                .collect(),
        )
    }
}

/// Where a body with pose `pose` stands (0.135 E21, [`sim::reach::body_at`]): a seated, lying or riding one at its
/// slot's point of the thing it is in, carried from that thing's frame onto the node it is placed on; any other, or
/// one whose thing's entry or place is not found, where its pose has it.
fn feet_of(tree: &Tree, entries: &Json, pose: &replica::pose::Pose) -> (Id, [i64; 2]) {
    let thing = tree.handle(pose.frame.node).and_then(|h| tree.node(h));
    let within = thing
        .as_ref()
        .and_then(|n| crate::acts::entry_in(entries, tree, n));
    let on = |_: Id, p: Vec3| {
        let n = thing.as_ref()?;
        let place = n.place()?;
        let up = place
            .position
            .plus(place.orientation.rotate(p).ok()?)
            .ok()?;
        Some((n.parent()?, up))
    };
    let (floor, at) = sim::reach::body_at(pose, within.as_deref(), on).unwrap_or_else(|| {
        let node = match pose.support {
            replica::pose::Support::Surface { surface, .. } => surface,
            _ => pose.frame.node,
        };
        (node, pose.position)
    });
    (floor, [at.x, at.z])
}

impl Reach for Feet {
    fn distance(
        &self,
        body: Id,
        _: &Effector,
        _: Option<&Name>,
        target: Id,
        _: &Name,
    ) -> Option<i64> {
        let ((f, a), (g, b)) = (self.0.get(&body)?, self.0.get(&target)?);
        let (dx, dz) = (i128::from(a[0] - b[0]), i128::from(a[1] - b[1]));
        (f == g).then(|| i64::try_from((dx * dx + dz * dz).isqrt()).unwrap_or(i64::MAX))
    }
}

/// A point `[x, y, z]` µm, parameter `k`.
fn param_point(p: &BTreeMap<u64, Value>, k: u64, what: &'static str) -> R<Option<Vec3>> {
    let Some(v) = p.get(&k) else {
        return Ok(None);
    };
    let int = |v: &Value| match v {
        Value::Uint(n) => i64::try_from(*n).ok(),
        Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    };
    match v {
        Value::Array(a) => match a.iter().map(int).collect::<Option<Vec<_>>>().as_deref() {
            Some([x, y, z]) => Ok(Some(Vec3::new(*x, *y, *z))),
            _ => Err(refusal(what, format!("parameter {k}: [x, y, z] µm"))),
        },
        _ => Err(refusal(what, format!("parameter {k}: [x, y, z] µm"))),
    }
}

fn param_id(p: &BTreeMap<u64, Value>, k: u64, what: &'static str) -> R<Id> {
    p.get(&k)
        .and_then(|v| read_id(v).ok())
        .ok_or_else(|| refusal(what, format!("parameter {k}: an id")))
}

fn param_name(p: &BTreeMap<u64, Value>, k: u64, what: &'static str) -> R<Name> {
    match p.get(&k) {
        Some(Value::Text(n)) => Ok(n.clone()),
        _ => Err(refusal(what, format!("parameter {k}: a name"))),
    }
}

/// A pinned activity kind uses a bounded plain name and binary SHA-256 multihash (C30); short names stay names.
fn param_kind(p: &BTreeMap<u64, Value>, k: u64, what: &'static str) -> R<Name> {
    match p.get(&k) {
        Some(Value::Array(pair)) => match pair.as_slice() {
            [Value::Text(plain), Value::Bytes(hash)]
                if !plain.as_str().is_empty()
                    && plain.as_str().len()
                        <= replica::intent_decode::LIMITS.text_bytes as usize
                    && !plain.as_str().contains('@')
                    && hash.len() == 34
                    && hash[..2] == [0x12, 0x20] =>
            {
                Name::new(&format!(
                    "{}@{}",
                    plain.as_str(),
                    replica::encode::to_hex(hash)
                ))
                .ok_or_else(|| refusal(what, "a pinned kind"))
            }
            _ => Err(refusal(what, "a plain name and binary SHA-256 multihash")),
        },
        _ => param_name(p, k, what),
    }
}

/// How far a crew's carriers' middle may be from where its refused set-in started for its carry to start again there.
const BACK_SLACK: i64 = 300_000;
/// How far out from a seated part, along the side it is laid on, its middle rests, µm.
const LAY_OUT: i64 = 2_200_000;
/// How often a retiring holder's set-down is checked again when its walkers' maps went stale (a body beside it moving,
/// or its own body leaving): about one a tick, so some 5 s; then its hold stays kept.
const RETRIES: u8 = 100;
/// How long a seating at the end of a raise's or a set-in's track is tried again while the walkers' maps go stale, µs
/// of world time (FOR-FABLE 15): about 30 s. A test world may shorten it (`WORLDD_SEAT_WAIT_S`, whole seconds).
const SEAT_WAIT: Micros = 30_000_000;

/// How far apart the points of a carrier's way beside its part are checked against the ground it stands on, µm (#5067).
const WALK_STEP: i64 = 25_000;

/// The world's carry of a carrier beside its crew's part on a set-in track or its way back (#5067,
/// [`crate::assembly::Walk`]): along the straight line to where it stands at the track's end on `ground`, at the
/// walk's pace, as the world carries a body out of a seat (`sim::slots::climb_track`); it waits for nobody.
fn walk_track(ground: Id, w: &crate::assembly::Walk) -> sim::controller::Track {
    sim::controller::Track {
        link: None,
        line: vec![w.to],
        speed: w.speed,
        to: ground,
        arrive: None,
        hold: false,
    }
}

/// Whether every step of the straight way from `a` to `b` on `ground` (µm), [`WALK_STEP`] apart, is ground a body of
/// `body`'s own size stands on, as the walkers' `town` has it now (#5067: where the world may carry a carrier beside
/// its crew's part).
fn way_is_ground(
    c: &Controller,
    town: &sim::walk::town::Town,
    ground: Id,
    body: Id,
    a: Vec3,
    b: Vec3,
) -> bool {
    let floor = c
        .build(body)
        .and_then(|build| town.surfaces_for(build.size))
        .and_then(|floors| floors.get(&ground));
    let Some(floor) = floor else {
        return false;
    };
    let n = (apart(a, b) / WALK_STEP).max(1);
    (0..=n).all(|k| {
        let at = |u: i64, v: i64| u + (i128::from(v - u) * i128::from(k) / i128::from(n)) as i64;
        floor.holds([at(a.x, b.x), at(a.z, b.z)])
    })
}

/// [`way_is_ground`], forgiving the parts on the ground (#5658): a step that is not ground `body` stands on is let by
/// only where [`past_part`] holds. Never off the ground's edge, into water, over a drop, or into a wall or a building.
/// For a caller that has found passing on ([`Engine::passing`]): off, nothing goes through a part.
fn way_past_parts(
    c: &Controller,
    town: &sim::walk::town::Town,
    ground: Id,
    body: Id,
    a: Vec3,
    b: Vec3,
    seated: &Seated,
) -> bool {
    let floor = c
        .build(body)
        .and_then(|build| town.surfaces_for(build.size))
        .and_then(|floors| floors.get(&ground));
    let Some(floor) = floor else {
        return false;
    };
    // Past a cut, never to stand in one: where the way ends the floor itself holds the body (a body left in a cut
    // stands on no floor, and a part seated then is refused `off-surface`).
    if !floor.holds([b.x, b.z]) {
        return false;
    }
    let n = (apart(a, b) / WALK_STEP).max(1);
    (0..=n).all(|k| {
        let at = |u: i64, v: i64| u + (i128::from(v - u) * i128::from(k) / i128::from(n)) as i64;
        past_part(&|p| floor.holds(p), &seated.soft, &seated.hard, [at(a.x, b.x), at(a.z, b.z)])
    })
}

/// How far beyond a part's cut of the floor the floor is read all round it ([`past_part`]), µm, and how far apart
/// along each side.
const RING_OUT: i64 = 80_000;
const RING_STEP: i64 = 150_000;

/// Whether a standard body may stand at `p` on the plan (µm) on its way past a part (#5658), its floor as the walkers
/// have it `holds`: where the floor holds it; else only where (a) it meets nothing fixed that is no part's own box
/// (`hard`), (b) it is in the cut one part's box makes in the floor (`soft`, [`sim::ground::cut_round`]: nowhere else
/// is a floor missing because of a part), and (c) the floor is whole all the way round that cut ([`ring_round`]): every
/// point just outside it is floor, or in the cut of another part's box. So a cut that reaches water, the floor's edge, a
/// drop or anything else the floor is missing for is never stepped into: what is beside the part decides, not the
/// part. A part that is itself a floor changes nothing here: only its boxes' cuts are read, never its floor.
fn past_part(
    holds: &dyn Fn([i64; 2]) -> bool,
    soft: &Fixed,
    hard: &Fixed,
    p: [i64; 2],
) -> bool {
    if holds(p) {
        return true;
    }
    let radius = sim::ground::HUMAN_RADIUS;
    let r = radius * 1000 + 150_000;
    let q = [
        [p[0] + r, p[1] + r],
        [p[0] + r, p[1] - r],
        [p[0] - r, p[1] - r],
        [p[0] - r, p[1] + r],
    ];
    if hard.hit(&q).is_some() {
        return false;
    }
    // The boxes a body meets: those at a body's height above their floor, as the walkers' floor is cut.
    let band = [sim::ground::BODY_LOW * 1000, sim::ground::BODY_HIGH * 1000];
    let met = |n: usize| soft.heights[n][0] < band[1] && soft.heights[n][1] > band[0];
    let cut = |n: usize, at: [i64; 2]| met(n) && sim::ground::cut_round(&soft.quads[n], at, radius);
    let out = (radius + sim::ground::CUT_ROOM) * 1000 + RING_OUT;
    (0..soft.quads.len()).any(|n| {
        cut(n, p)
            && ring_round(&soft.quads[n], out)
                .into_iter()
                .all(|at| holds(at) || (0..soft.quads.len()).any(|m| m != n && cut(m, at)))
    })
}

/// Points all round the box `ring` on the plan, `out` µm outside its sides and corners, [`RING_STEP`] apart along each
/// side: where [`past_part`] reads the floor round a part's cut.
fn ring_round(ring: &sim::activity::carry::Quad, out: i64) -> Vec<[i64; 2]> {
    let c = ring.iter().fold([0, 0], |a, p| [a[0] + p[0] / 4, a[1] + p[1] / 4]);
    let scale = |v: [i64; 2], by: i64, len: i64| {
        [
            (i128::from(v[0]) * i128::from(by) / i128::from(len)) as i64,
            (i128::from(v[1]) * i128::from(by) / i128::from(len)) as i64,
        ]
    };
    let mut pts = Vec::new();
    for k in 0..4 {
        let (a, b) = (ring[k], ring[(k + 1) % 4]);
        let e = [b[0] - a[0], b[1] - a[1]];
        let len = plan_len(e).max(1);
        let mid = [(a[0] + b[0]) / 2 - c[0], (a[1] + b[1]) / 2 - c[1]];
        let n = [-e[1], e[0]];
        let side = i128::from(n[0]) * i128::from(mid[0]) + i128::from(n[1]) * i128::from(mid[1]);
        // A box of no width has no outside of its own: both sides of the side are read.
        let ways: &[i64] = match side {
            0 => &[1, -1],
            s if s > 0 => &[1],
            _ => &[-1],
        };
        let along = scale(e, out, len);
        for way in ways {
            let off = scale(n, out * way, len);
            let steps = (len / RING_STEP).max(1);
            for j in 0..=steps {
                let on = scale(e, j, steps);
                pts.push([a[0] + on[0] + off[0], a[1] + on[1] + off[1]]);
            }
            // The corners beyond each end of the side.
            pts.push([b[0] + along[0] + off[0], b[1] + along[1] + off[1]]);
            pts.push([a[0] - along[0] + off[0], a[1] - along[1] + off[1]]);
        }
    }
    pts
}

#[cfg(test)]
mod past_part_tests {
    use super::*;

    /// A post 76 mm square at the origin, 2.4 m high.
    fn post() -> Fixed {
        let h = 38_000;
        Fixed::with_heights(vec![[[h, h], [h, -h], [-h, -h], [-h, h]]], vec![[0, 2_400_000]])
    }
    fn none() -> Fixed {
        Fixed::with_heights(Vec::new(), Vec::new())
    }
    /// The floor as the walkers have it round the post: everywhere but the post's own cut, and `but`.
    fn floor(but: &'static dyn Fn([i64; 2]) -> bool) -> impl Fn([i64; 2]) -> bool {
        let post = post();
        move |p| !sim::ground::cut_round(&post.quads[0], p, sim::ground::HUMAN_RADIUS) && !but(p)
    }
    /// A point in the post's cut, 0.2 m east of it.
    const IN_CUT: [i64; 2] = [200_000, 0];

    /// The rule at fba0e257f, kept here as the deliberate mistake: near a part's box and clear of every other box,
    /// whatever the floor is missing for.
    fn without_the_ring(holds: &dyn Fn([i64; 2]) -> bool, soft: &Fixed, hard: &Fixed, p: [i64; 2]) -> bool {
        let r = sim::ground::HUMAN_RADIUS * 1000 + 150_000;
        let q = [[p[0] + r, p[1] + r], [p[0] + r, p[1] - r], [p[0] - r, p[1] - r], [p[0] - r, p[1] + r]];
        holds(p) || (soft.hit(&q).is_some() && hard.hit(&q).is_none())
    }

    /// #5658: on open floor, a step into a post's cut is let by, and one the floor holds is as ever.
    #[test]
    fn a_step_into_a_parts_cut_on_whole_floor_is_let_by() {
        let open = floor(&|_| false);
        assert!(!open(IN_CUT), "SETUP: the floor is cut there");
        assert!(past_part(&open, &post(), &none(), IN_CUT));
        assert!(past_part(&open, &post(), &none(), [2_000_000, 0]), "floor");
        // With no part there, a missing floor is never forgiven.
        assert!(!past_part(&|_| false, &none(), &none(), IN_CUT));
    }

    /// #5658, never allowed: water, the floor's edge or a deck's drop beside the post (each: no floor east of
    /// x = 0.3 m, which the post's cut reaches) lets nobody into the cut, on the water's side or the other: the floor is
    /// not whole round the part. The rule without the ring lets them in: the mistake this test is for.
    #[test]
    fn never_into_a_cut_that_reaches_water_an_edge_or_a_drop() {
        let beside = floor(&|p| p[0] > 300_000);
        for p in [IN_CUT, [-200_000, 0], [0, 250_000], [330_000, 0]] {
            assert!(!beside(p), "SETUP: no floor at {p:?}");
            assert!(!past_part(&beside, &post(), &none(), p), "{p:?}");
        }
        assert!(without_the_ring(&beside, &post(), &none(), IN_CUT), "the old rule let it by");
        assert!(without_the_ring(&beside, &post(), &none(), [330_000, 0]), "and into the water itself");
        // A small hole in the floor right beside the cut, on one side only.
        let hole = floor(&|p| (400_000..500_000).contains(&p[0]) && p[1].abs() < 100_000);
        assert!(!past_part(&hole, &post(), &none(), IN_CUT));
    }

    /// #5658, never allowed: a wall beside the post. The walkers' floor is cut round the wall too, so the ring is not
    /// whole; and a body that would meet the wall's box is refused whatever the floor says.
    #[test]
    fn never_into_a_cut_beside_a_wall() {
        let wall = Fixed::with_heights(
            vec![[[500_000, 2_000_000], [500_000, -2_000_000], [400_000, -2_000_000], [400_000, 2_000_000]]],
            vec![[0, 2_400_000]],
        );
        let open = floor(&|_| false);
        assert!(!past_part(&open, &post(), &wall, IN_CUT), "it would meet the wall");
        let cut_by_wall = floor(&|p| p[0] > 50_000);
        assert!(!past_part(&cut_by_wall, &post(), &none(), IN_CUT), "the floor is cut for the wall");
    }

    /// Two posts whose cuts meet (a frame's, or a stair's two sides) are passed as one: a point outside one's cut and in
    /// the other's counts as whole. A box no body meets (wholly under a step) forgives nothing.
    #[test]
    fn two_parts_whose_cuts_meet_and_a_box_under_a_step() {
        let h = 38_000;
        let at = |x: i64| [[x + h, h], [x + h, -h], [x - h, -h], [x - h, h]];
        let two = Fixed::with_heights(vec![at(0), at(600_000)], vec![[0, 2_400_000]; 2]);
        let radius = sim::ground::HUMAN_RADIUS;
        let cut = move |p: [i64; 2]| two_cut(p, radius);
        fn two_cut(p: [i64; 2], radius: i64) -> bool {
            let h = 38_000;
            let at = |x: i64| [[x + h, h], [x + h, -h], [x - h, -h], [x - h, h]];
            sim::ground::cut_round(&at(0), p, radius) || sim::ground::cut_round(&at(600_000), p, radius)
        }
        assert!(past_part(&|p| !cut(p), &two, &none(), [300_000, 0]));
        let low = Fixed::with_heights(vec![at(0)], vec![[0, 100_000]]);
        assert!(!past_part(&|_| false, &low, &none(), IN_CUT));
    }
}

/// The holds said for a part being fed in or on its way back (FOR-FABLE 6): of `full`, its holds at the put, each of a
/// member of the crew still (`members`) who has not let go where the part is now (`let_go`), and is said now or
/// `reaches` its hold from where it stands (one coming back to its hold takes it only within reach).
fn fed_said(
    full: &Holds,
    said: &Holds,
    let_go: &[Id],
    members: &[Id],
    reaches: &dyn Fn(Id) -> bool,
) -> Vec<grips::Hold> {
    full.holds
        .iter()
        .filter(|h| members.contains(&h.body) && !let_go.contains(&h.body))
        .filter(|h| said.holds.iter().any(|s| s.body == h.body) || reaches(h.body))
        .cloned()
        .collect()
}

/// What a part fed into bay `bay` must not meet (FOR-FABLE 6): `ground`'s fixed geometry, and every other part
/// seated in the bay by its kind's bounds as `loads` has them, each with the heights it spans above `floor` (the
/// crew's feet, µm in the ground's frame, as [`sim::activity::carry::node_way`] reads them). A
/// beam or a joist is too low to be cut out of a walker's ground where it lies, so the ground's own geometry leaves
/// it out; seated at knee or head height it is still there to a part slid past it. The crew's own node is not read.
fn bay_fixed(
    tree: &Tree,
    loads: &BTreeMap<String, Load>,
    ground: Id,
    bay: Id,
    but: Id,
    floor: i64,
) -> Option<Fixed> {
    let fixed = Fixed::of(tree, ground).ok()?;
    let (mut quads, mut heights) = (fixed.quads, fixed.heights);
    let (bh, gh) = (tree.handle(bay)?, tree.handle(ground)?);
    for &c in tree.children(bh)?.iter() {
        let n = tree.node(c)?;
        if n.id() == but {
            continue;
        }
        let Some(l) = loads.get(plain(n.kind().as_str())) else {
            continue;
        };
        let x = sim::ground::scene::xform_to(tree, c, gh).ok()?;
        let (m, h) = (l.middle, l.half);
        let corner = |sx: i64, sz: i64| {
            x.point(Vec3::new(m.x + sx * h.x, m.y, m.z + sz * h.z))
                .ok()
                .map(|p| [p.x, p.z])
        };
        let q = [
            corner(1, 1)?,
            corner(1, -1)?,
            corner(-1, -1)?,
            corner(-1, 1)?,
        ];
        let y = x.point(m).ok()?.y;
        quads.push(q);
        heights.push([y - h.y - floor, y + h.y - floor]);
    }
    Some(Fixed::with_heights(quads, heights))
}

/// How far apart two carriers stand along the ground, µm.
fn apart(f: Vec3, k: Vec3) -> i64 {
    let (dx, dz) = (i128::from(f.x - k.x), i128::from(f.z - k.z));
    i64::try_from((dx * dx + dz * dz).isqrt()).unwrap_or(i64::MAX)
}

/// Turns each body of `turn` that stands to face the middle of `members` (#423): `middle` when the world set it (an
/// activity with places: the node its members stand on and the point there), else the middle of where its members
/// are in its own frame: itself, each standing on its floor, and each seated at the thing it sits in (on the level).
/// With two members that middle lies the way the other is, so two face each other. Its facing input, set by a driver
/// of its legs as a walk's end sets it (`Bodies::turn_to`). A seated body keeps its seat's facing; one with no other
/// member to face, within [`sim::controller::FACE_NEAR`] of the middle, or whose legs something else drives (a walk,
/// a follow, settled on the ground: [`crate::bodies::turn_free`]) keeps its facing.
fn face_middle(
    c: &mut Controller,
    tree: &Tree,
    turn: &[Id],
    members: &[Id],
    middle: Option<(Id, Vec3)>,
) {
    for &body in turn {
        let Some(m) = c.body(body).filter(|m| m.pose.frame.slot.is_none()) else {
            continue;
        };
        let (node, at, frame) = (
            sim::index::place_of(m).0,
            m.pose.position,
            m.pose.frame.node,
        );
        let to = match middle {
            Some((n, p)) => (n == node).then_some(p),
            None => {
                let pts: Vec<Vec3> = members
                    .iter()
                    .filter_map(|&o| {
                        let b = c.body(o)?;
                        if b.pose.frame.slot.is_some() {
                            replica::select::origin_in(tree, b.pose.frame.node, frame).ok()
                        } else {
                            (sim::index::place_of(b).0 == node).then_some(b.pose.position)
                        }
                    })
                    .collect();
                let n = i128::try_from(pts.len()).unwrap_or(1);
                let sum = pts.iter().fold((0i128, 0i128), |s, p| {
                    (s.0 + i128::from(p.x), s.1 + i128::from(p.z))
                });
                (pts.len() > 1).then(|| {
                    let mean = |v: i128| i64::try_from(v / n).unwrap_or(0);
                    Vec3::new(mean(sum.0), at.y, mean(sum.1))
                })
            }
        };
        if let Some(facing) = to.and_then(|to| sim::controller::facing_toward(at, to)) {
            crate::bodies::turn_free(c, body, facing);
        }
    }
}

/// Turns each of `carriers` to face where it holds its crew's load, the crew's node at `node` (#5067: a carrier who
/// walked up from the side lifted with its back to the load, and one who walked on with it stood turned the way it
/// had walked). Its body's own turn: the facing input the mover turns a body to, set by the world's own rule
/// (`Controller::face`), so it holds whatever drives its legs, through a walk and at every stop. One standing on its
/// hold keeps its facing (`sim::controller::facing_toward`).
fn face_holds(
    c: &mut Controller,
    carriers: &[crate::assembly::Carrier],
    node: (Vec3, replica::pose::Quat),
) {
    for k in carriers {
        let Ok(g) = node.1.rotate(k.grip) else {
            continue;
        };
        let to = Vec3::new(node.0.x + g.x, k.feet.y, node.0.z + g.z);
        if let Some(facing) = sim::controller::facing_toward(k.feet, to) {
            let _ = c.face(k.body, facing);
        }
    }
}

/// Where the controller has a body: the node it stands on and its position there.
/// The holders crew `activity`'s kept hold stands for ([`sim::structure::F_KEPT`]), 0 with none.
fn kept_of(tree: &Tree, activity: Id) -> u64 {
    tree.handle(activity)
        .and_then(|h| tree.node(h))
        .and_then(|n| match n.fields().get(&sim::structure::F_KEPT) {
            Some(Value::Uint(k)) => Some(*k),
            _ => None,
        })
        .unwrap_or(0)
}

/// Where `body` is for a join's reach (E106): the floor it is on and its point there (x, z µm). One standing is where it
/// stands (`sim::index::place_of`); one resting in a seat or a standing slot is at its seat's slot point, on the floor
/// the seat stands on (its place's `floor`). A seat that moves (a ride, a boat) is not where it was placed: one riding
/// in it is read in the ride's frame, as before E106.
fn join_place(c: &Controller, slots: &Slots, body: Id) -> Option<(Id, [i64; 2])> {
    let m = c.body(body)?;
    let held = slots
        .held_place(body)
        .filter(|p| m.pose.support == replica::pose::Support::Slot && !slots.moves(p.thing));
    Some(match held {
        Some(p) => (p.floor, [p.point.x, p.point.z]),
        None => sim::index::place_of(m),
    })
}

fn stands(c: &Controller, body: Id) -> R<(Id, Vec3)> {
    c.body(body)
        .map(|m| (sim::index::place_of(m).0, m.pose.position))
        .ok_or_else(|| refusal("body-unknown", show(body)))
}

impl Engine {
    /// [`break_off`], its why kept for the crew's next put ([`Engine::not_held`]).
    #[allow(clippy::too_many_arguments)]
    fn broke_off(
        &mut self,
        carry: &mut Carry,
        tree: &mut Tree,
        now: Micros,
        here: Option<((Vec3, replica::pose::Quat), Option<i64>)>,
        why: &'static str,
        by: Option<(Id, Id)>,
    ) -> R<()> {
        self.broke_off_with(carry, tree, now, here, why, by, BTreeMap::new())
    }

    /// [`Engine::broke_off`], its `souls:carry-set-down` with the fields `more` too (#5441: who was off its place).
    #[allow(clippy::too_many_arguments)]
    fn broke_off_with(
        &mut self,
        carry: &mut Carry,
        tree: &mut Tree,
        now: Micros,
        here: Option<((Vec3, replica::pose::Quat), Option<i64>)>,
        why: &'static str,
        by: Option<(Id, Id)>,
        more: BTreeMap<u64, Value>,
    ) -> R<()> {
        break_off(carry, &mut self.activities, tree, now, here, why, by, more)?;
        self.set_down_why.insert(carry.activity, (why, now));
        // #5658: its landing is said with why it came down: at the end of its track, or now when it rests at once.
        if carry.lowering() {
            self.down_how.insert(carry.activity, why);
        } else {
            let r = Rested::of(carry, crew_bodies(&self.activities, carry.activity), why);
            self.rested.push(r);
        }
        Ok(())
    }

    /// `part.not-held` for crew `activity`'s put (#5067): why its part was set down, when it broke off on the way.
    fn not_held(&self, activity: Id) -> Refusal {
        match self.set_down_why.get(&activity) {
            Some((why, at)) => refusal(
                "part.not-held",
                format!(
                    "{} holds nothing: its carry broke off and its part was set down ({why}, at {at} µs); next: take \
                     it again (part take <crew> <part>), every carrier at its grip",
                    show(activity)
                ),
            ),
            None => refusal("part.not-held", show(activity)),
        }
    }

    /// The engine carrying each load whose kind `entries` states as its entry says (0.135 C2): `entries` is the
    /// world's kinds, an object of entries; one that is not a load (no bounds, fewer than two grips) is left out. The
    /// entries are kept, so a touch reaches a seated body at its seat (0.135 E21, [`feet_of`]).
    pub fn with_loads(mut self, entries: &Arc<Json>) -> Engine {
        self.entries = Arc::clone(entries);
        for (_, e) in entries.obj().unwrap_or(&[]) {
            if let (Some(kind), Some(spec)) = (
                e.get("kind").and_then(Json::str),
                sim::activity::carry::raise::Spec::of(e),
            ) {
                self.raise_specs.insert(kind.to_owned(), spec);
            }
            if let (Some(kind), Ok(load)) = (e.get("kind").and_then(Json::str), Load::of(e)) {
                self.loads.insert(kind.to_owned(), load);
                if let Ok(g) = grips::grips_of(e) {
                    self.grips.insert(kind.to_owned(), g);
                }
            }
        }
        self
    }

    /// The earliest due time of the activities and the boats on their loops (O2: when a sleeping world must be up).
    pub fn next_due(&self) -> Option<Micros> {
        // B10: an unstarted activity's expiry is due too, so a sleeping world wakes to end it.
        match (self.due.next_due(), self.activities.next_expiry()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// The systems for a zone under `header`, checked by `rules`, with activities of `kinds`, minting ids of `scope`.
    pub fn new(header: Header, rules: Rules, kinds: Vec<ActivityKind>, scope: Scope) -> Engine {
        Engine {
            activities: Activities::new(header.clone(), rules.clone(), 0, kinds.clone()),
            kinds,
            header,
            rules,
            carries: BTreeMap::new(),
            due: DueList::new(),
            moves: Moves::new(),
            mint: Minter::new(scope),
            out: Vec::new(),
            waits: Vec::new(),
            edited: false,
            steered: BTreeSet::new(),

            asm: None,
            raise_specs: BTreeMap::new(),
            raising: BTreeMap::new(),
            kept_named: BTreeMap::new(),
            taking: BTreeMap::new(),
            take_lifting: BTreeSet::new(),
            joining: None,
            library: crate::moves::library().unwrap_or_else(|r| {
                eprintln!("worldd: no moves for activities: {r}");
                Vec::new()
            }),
            line: Timeline::start(
                Mapping::new(0, 0, 1, 1).expect("rate one"),
                TickRate::new(0, 0, 20).expect("20 a second"),
                Tempo::per_minute(0, 0, 120).expect("120 a minute"),
            )
            .expect("a line from zero"),
            loads: BTreeMap::new(),
            grips: BTreeMap::new(),
            set_sides: BTreeMap::new(),
            walk_back: Vec::new(),
            fed_holds: BTreeMap::new(),
            riding: Vec::new(),
            retried: BTreeMap::new(),
            seat_since: BTreeMap::new(),
            seat_wait: std::env::var("WORLDD_SEAT_WAIT_S")
                .ok()
                .and_then(|s| s.parse::<i64>().ok())
                .map_or(SEAT_WAIT, |s| s.clamp(0, 30).saturating_mul(1_000_000)),
            fixed: BTreeMap::new(),
            asked: Vec::new(),
            waiting: BTreeMap::new(),
            found: BTreeMap::new(),
            entries: Arc::new(Json::Null),
            led: BTreeMap::new(),
            broke: BTreeMap::new(),
            broke_said: BTreeMap::new(),
            set_down_why: BTreeMap::new(),
            down_how: BTreeMap::new(),
            pass_not: BTreeMap::new(),
            rested: Vec::new(),
            stances: BTreeSet::new(),
            stance_face: BTreeMap::new(),
            held: BTreeMap::new(),
            rerun: Vec::new(),
            landed: BTreeSet::new(),
            answering: BTreeMap::new(),
            answered: Vec::new(),
            goals: BTreeMap::new(),
            marked: BTreeMap::new(),
            ready: BTreeSet::new(),
            passes: None,
            walk_ins: BTreeMap::new(),
            long: Vec::new(),
            load_met: BTreeMap::new(),
        }
    }

    /// Whether act `id` waits for its way (a lift, [`WayAsk`]): it is answered when the way comes back.
    pub fn waits(&self, id: Id) -> bool {
        self.waiting.contains_key(&id)
            || self.held.values().flatten().any(|a| a.id == id)
            || self.answering.values().any(|i| *i == id)
            // #5658: or for a carrier the world is walking to its place at the part first.
            || self.walk_ins.values().any(|w| w.0 == id)
    }

    /// The crews' set-downs whose load has come to rest since the last call (#5067), by intent: each answered now.
    pub fn answered(&mut self) -> Vec<Id> {
        std::mem::take(&mut self.answered)
    }

    /// The acts held while a carry's node was on a lift's or a set-down's track that has ended since the last call
    /// (#5067), in order: each to be run again and answered then.
    pub fn reruns(&mut self) -> Vec<Act> {
        std::mem::take(&mut self.rerun)
    }

    /// Holds act `a` until carry `activity`'s track ends (#5067).
    fn hold(&mut self, activity: Id, a: &Act) {
        self.held.entry(activity).or_default().push(a.clone());
    }

    /// Carry `activity`'s track has ended, or the carry is gone: its held acts run again, and its set-down is answered.
    fn unhold(&mut self, activity: Id) {
        if let Some(acts) = self.held.remove(&activity) {
            self.rerun.extend(acts);
        }
        self.answered.extend(self.answering.remove(&activity));
    }

    /// The lifts waiting for their ways, by intent.
    pub fn waiting_ids(&self) -> Vec<Id> {
        self.waiting.keys().copied().collect()
    }

    /// Lifts waiting for ways and ways back not yet read: what the engine keeps between ticks for them (0.135 R2).
    pub fn ways_kept(&self) -> (usize, usize) {
        (self.waiting.len(), self.found.len())
    }

    /// The way searches asked since the last call, in order, to be searched off the clock.
    pub fn ways_asked(&mut self) -> Vec<WayAsk> {
        std::mem::take(&mut self.asked)
    }

    /// A way come back for `ask`: the lift waiting for it, to be run again, which reads the way; none when the lift
    /// no longer waits (its deadline passed), and the way is dropped.
    pub fn way_back(&mut self, ask: WayAsk, way: Way) -> Option<Act> {
        let act = self.waiting.remove(&ask.intent)?;
        self.found.insert(ask.intent, (ask, way));
        Some(act)
    }

    /// Lift `id`'s deadline passed while it waited for its way: it waits no longer, and whether it was waiting.
    pub fn way_late(&mut self, id: Id) -> bool {
        self.found.remove(&id);
        self.waiting.remove(&id).is_some()
    }

    /// The engine on the world's own clock `line`, whose beats a dance's moves start on (0.134 T3).
    pub fn with_beats(mut self, line: Timeline) -> Engine {
        self.line = line;
        self
    }

    /// Members turn to face their activity's middle (#423, [`sim::activity::Activities::turns`]): two who begin a
    /// conversation (or any activity with no places) face each other, a group faces its middle as it begins and as
    /// another joins it, and a member of one with places left where it stands faces the middle its places are round.
    fn face_middles(&mut self, tree: &Tree, c: &mut Controller) {
        for t in self.activities.turns() {
            face_middle(c, tree, &t.bodies, &t.members, t.middle);
        }
    }

    /// The roles' moves of the activities just started, aimed by each member at the other (0.134 T1). A refused one
    /// is left out, and the member plays its role without it.
    fn begin_moves(&mut self, tree: &mut Tree, c: &mut Controller, now: Micros) {
        self.face_middles(tree, c);
        let bodies = self.activities.beginning();
        if bodies.is_empty() {
            return;
        }
        let feet = Feet::of(c, tree, &self.entries, bodies);
        for (body, r) in self.activities.begin_moves(
            tree,
            c,
            &mut self.moves,
            &mut self.due,
            &mut self.mint,
            &self.library,
            &feet,
            &self.line,
            now,
        ) {
            eprintln!("worldd: {}'s move was not aimed: {r}", show(body));
        }
    }

    /// The engine seating parts by the joined-part rule `structure` (0.135 A2), when the world's kinds join any.
    /// The joined-part rule of the world's `entries` (B18) also guards the activities' own writes: a holder leaving a
    /// part that would then hang is refused `support.none`, as it is after a restart.
    pub fn with_structure(mut self, entries: &Arc<Json>) -> Engine {
        let structure = sim::structure::Structure::from_entries;
        let mut asm = crate::assembly::Assembly::new(
            self.header.clone(),
            self.rules.clone(),
            structure(entries),
        );
        asm.symmetric = crate::assembly::symmetric_kinds(entries);
        asm.slot_turns = crate::assembly::slot_turns(entries);
        if asm.any() {
            self.activities.structure = structure(entries);
            self.asm = Some(asm);
            self.joining = Some(Arc::clone(entries));
        }
        self
    }

    /// The activities `live` holds after a restart (their nodes and membership links are in the log), so a member can
    /// still speak in one and leave it: each started one takes its members' role claims again through `c`.
    /// The things on a course are handed to `slots` with the courses the log left them (#3603).
    pub fn restore(&mut self, live: &Tree, c: &mut Controller, slots: &mut Slots) -> R<()> {
        let kinds = self.kinds.clone();
        self.activities =
            Activities::restore(self.header.clone(), self.rules.clone(), kinds, live, c)?;
        if let Some(e) = &self.joining {
            self.activities.structure = sim::structure::Structure::from_entries(e);
        }
        self.steered = crate::carrier::restore(live, slots)?;
        // 0.135 C3: a carry is not stored, so a load still riding its carry is set down at the first tick.
        for a in self.activities.ids() {
            let Some(h) = live.handle(a) else { continue };
            for &k in live.children(h).into_iter().flatten() {
                if let Some(n) = live.node(k)
                    && n.slot() == Some(sim::activity::carry::SLOT)
                {
                    self.riding.push((a, n.id()));
                }
            }
            // #5373: a goal kept on its crew's node is watched again; a load riding to it is set down at the first
            // tick, which ends the goal.
            if goal_of(live, a).is_some() {
                let riding = self.riding.iter().any(|(r, _)| *r == a);
                self.goals.insert(a, riding);
            }
        }
        Ok(())
    }

    /// Runs act `a` at `now` on a copy of `live`, the bodies' controller `c`, the walkers' `town` (its ground for each
    /// size of body, for the ways carriers walk beside a part on its set-in track, #5067). Its entries wait in
    /// [`Engine::out`].
    pub fn act(
        &mut self,
        live: &Tree,
        c: &mut Controller,
        slots: &mut Slots,
        town: &sim::walk::town::Town,
        a: &Act,
        now: Micros,
    ) -> R<()> {
        // A way this act asked for, come back (a lift run again, [`Engine::way_back`]): taken here, so however the act
        // ends (refused before its way is read, say `carry-lifted`) nothing of it is kept.
        let found = self.found.remove(&a.id);
        if let Some(ask) = match a.verb {
            Verb::Steer => Some(crate::carrier::Ask::Steer),
            Verb::Land => Some(crate::carrier::Ask::Land),
            Verb::Stop => Some(crate::carrier::Ask::Stop),
            _ => None,
        } {
            let by = (Cause::Intent(a.id), Actor::Soul(a.soul));
            let e = crate::carrier::act(live, slots, ask, a.body, a.target, &a.params, now, by)?;
            if let Some(t) = a.target {
                self.steered.insert(t);
            }
            self.out.push(e);
            return Ok(());
        }
        let mut tree = live.frozen();
        let target = |what| a.target.ok_or_else(|| refusal(what, "a target node"));
        let ask = Ask {
            soul: a.soul,
            intent: a.id,
            at: now,
        };
        self.activities.next = tree.next();
        let e = &mut self.activities;
        match a.verb {
            Verb::Propose => {
                let kind = param_kind(&a.params, 1, "propose-needs-a-kind")?;
                e.propose(
                    &mut tree,
                    &mut self.mint,
                    ask,
                    &kind,
                    target("propose-needs-a-place")?,
                )?;
            }
            Verb::Offer => {
                let kind = param_kind(&a.params, 1, "offer-needs-a-kind")?;
                let role = param_name(&a.params, 2, "offer-needs-a-role")?;
                let asked: BTreeSet<Id> = match a.params.get(&3) {
                    Some(Value::Array(v)) => v.iter().filter_map(|x| read_id(x).ok()).collect(),
                    _ => BTreeSet::new(),
                };
                let place = target("offer-needs-a-place")?;
                // An activity its entry plays through forms on its own thing (a harvest's picks) is offered at a thing
                // of that kind: on the open ground no member would hold its role's link there, and every form refused.
                if let Some(at) = at_its_thing(&self.entries, &kind)
                    && tree
                        .handle(place)
                        .and_then(|h| tree.node(h))
                        .is_none_or(|n| plain(n.kind().as_str()) != at)
                {
                    return Err(refusal(
                        "together.at-its-thing",
                        format!(
                            "{} is played at a {at}, through its forms: offer it at one, not at {}",
                            plain(kind.as_str()),
                            show(place)
                        ),
                    ));
                }
                // A give (0.133 R4): 4 the thing the asker holds and hands over when the offer is accepted.
                let given = match a.params.get(&4) {
                    None => None,
                    Some(v) => Some(read_id(v).map_err(|_| Refusal {
                        name: "give-needs-a-thing",
                        detail: "parameter 4 is the thing given, an id".into(),
                    })?),
                };
                e.offer(
                    &mut tree,
                    &mut self.mint,
                    &mut self.due,
                    ask,
                    a.body,
                    &kind,
                    &role,
                    place,
                    asked,
                    given,
                )?;
            }
            Verb::Join => {
                // #5372: a place, or with none `souls:any`.
                let role = match a.params.get(&1) {
                    None => Name::new(replica::activity::ANY).expect("a name"),
                    Some(_) => param_name(&a.params, 1, "join-needs-a-role")?,
                };
                let revision = match a.params.get(&2) {
                    Some(Value::Uint(r)) => *r,
                    _ => 1,
                };
                let activity = target("join-needs-an-activity")?;
                // A resent join is answered from the node (#5372), before the checks below.
                let resent = e
                    .members(activity)
                    .is_some_and(|ms| ms.iter().any(|m| m.intent == a.id));
                // 0.135 C5: nobody joins a crew while its load is lifted; a replacement joins at a set-down.
                if !resent && self.carries.contains_key(&activity) {
                    return Err(refusal("carry-lifted", show(activity)));
                }
                // #5372: anyone may join an open activity at a place or `any`, standing within its role's distance of
                // the opener, on one floor, as a dance's accept is checked.
                if let Some((opener, most)) = e.join_reach(activity, &role, now).filter(|_| !resent)
                    && opener != a.body
                {
                    // E106: one in a seat or a standing slot (a lecture's speaker at its lectern) is on the floor its
                    // seat stands on.
                    let at = |b: Id| join_place(&*c, &*slots, b);
                    let apart = match (at(opener), at(a.body)) {
                        (Some((n0, p0)), Some((n1, p1))) if n0 == n1 => {
                            let (dx, dz) = (i128::from(p1[0] - p0[0]), i128::from(p1[1] - p0[1]));
                            Some((dx * dx + dz * dz).isqrt())
                        }
                        _ => None,
                    };
                    if apart.is_none_or(|d| d > i128::from(most)) {
                        return Err(refusal(
                            "together.too-far",
                            format!(
                                "{}: {} from its opener {}, its places are within {most} µm of it: walk over first",
                                show(activity),
                                apart.map_or("not on one floor".into(), |d| format!("{d} µm")),
                                show(opener),
                            ),
                        ));
                    }
                }
                e.join(
                    &mut tree,
                    &mut self.mint,
                    c,
                    ask,
                    a.body,
                    activity,
                    &role,
                    revision,
                )?;
            }
            Verb::Accept => {
                let offer = target("accept-needs-an-offer")?;
                // 0.135 C5: nobody joins a crew's carry while its load is lifted; a replacement joins at a set-down.
                if self.carries.contains_key(&offer)
                    && e.offered(offer).is_some_and(|(k, _)| k.most > 2)
                {
                    return Err(refusal("carry-lifted", show(offer)));
                }
                // 0.134 T1: a touch starts only where its moves reach, read from the places the two will take when
                // it starts (0.135 G3), so two who walked up to each other touch: each steps to its place no farther
                // than the move reaches, and two farther apart are refused here, before anyone moves.
                // A dance (T3) touches nobody: its moves are at each member's own body. But its members take their
                // places together, within their role's `within` of the places' middle (0.135 G3), and one farther off
                // is left where it is: one who accepts from farther than twice that from the asker, or from another
                // floor (a seat), would be counted dancing while it stood 80 m off at a piano (trial of 25 Nov). It is
                // refused here, before anyone moves; it walks over and accepts again.
                if let Some((kind, asker)) = e.offered(offer).filter(|(k, _)| k.beat)
                    && let Some(within) = e
                        .offered_roles(offer)
                        .and_then(|[_, other]| kind.role(other))
                        .and_then(|r| r.within)
                {
                    let at = |b: Id| c.body(b).map(sim::index::place_of);
                    let apart = match (at(asker), at(a.body)) {
                        (Some((n0, p0)), Some((n1, p1))) if n0 == n1 => {
                            let (dx, dz) = (i128::from(p1[0] - p0[0]), i128::from(p1[1] - p0[1]));
                            Some((dx * dx + dz * dz).isqrt())
                        }
                        _ => None,
                    };
                    let most = i128::from(within) * 2;
                    if apart.is_none_or(|d| d > most) {
                        return Err(refusal(
                            "together.too-far",
                            format!(
                                "{}: {} from {}, its places are within {most} µm of each other: stand and walk over first",
                                plain(kind.name.as_str()),
                                apart.map_or("not on one floor".into(), |d| format!("{d} µm")),
                                show(asker),
                            ),
                        ));
                    }
                }
                if let Some((kind, asker)) = e.offered(offer).filter(|(k, _)| !k.beat) {
                    let mut feet = Feet::of(c, &tree, &self.entries, [asker, a.body]);
                    let pair = [asker, a.body];
                    let roles = e
                        .offered_roles(offer)
                        .map(|r| r.map(|n| kind.role(n)))
                        .unwrap_or_default();
                    let mut steps = Vec::new();
                    if let [Some(r0), Some(r1)] = roles {
                        let at = |b: Id| {
                            c.body(b)
                                .map(|m| (sim::index::place_of(m).0, m.pose.position))
                        };
                        let ahead =
                            sim::activity::places::ahead(&[(r0, at(pair[0])), (r1, at(pair[1]))]);
                        for (b, p) in pair.into_iter().zip(ahead) {
                            // A seated member is placed where it sits (`Bodies::take_places`).
                            let seated = c.body(b).is_none_or(|m| m.pose.frame.slot.is_some());
                            if let (Some(p), false, Some((_, now))) =
                                (p, seated, feet.0.get_mut(&b))
                            {
                                let (dx, dz) = (i128::from(now[0] - p.x), i128::from(now[1] - p.z));
                                steps.push((
                                    b,
                                    i64::try_from((dx * dx + dz * dz).isqrt()).unwrap_or(i64::MAX),
                                ));
                                *now = [p.x, p.z];
                            }
                        }
                    }
                    for mv in kind.roles.iter().filter_map(|r| r.mv.as_ref()) {
                        let Some(m) = self.library.iter().find(|m| m.name == *mv) else {
                            continue;
                        };
                        if let Some((b, step)) = steps.iter().find(|(_, s)| *s > m.reach) {
                            return Err(refusal(
                                "together.too-far",
                                format!(
                                    "{}: {} stands {step} µm from its place, it steps at most {} µm: walk up first",
                                    mv.as_str(),
                                    show(*b),
                                    m.reach
                                ),
                            ));
                        }
                        let held = Effector::Held;
                        match feet.distance(asker, &held, None, a.body, &m.contact) {
                            Some(d) if d <= m.reach => {}
                            d => {
                                return Err(refusal(
                                    "together.too-far",
                                    format!(
                                        "{}: {} µm apart, it reaches {} µm: stand closer, facing each other",
                                        mv.as_str(),
                                        d.map_or("not on one floor".into(), |d| d.to_string()),
                                        m.reach
                                    ),
                                ));
                            }
                        }
                    }
                }
                e.accept(
                    &mut tree,
                    &mut self.mint,
                    c,
                    &mut self.due,
                    ask,
                    a.body,
                    offer,
                )?;
            }
            Verb::Decline => {
                let offer = target("decline-needs-an-offer")?;
                e.decline(&mut tree, &mut self.due, ask, a.body, offer)?;
            }
            Verb::Start => e.start(&mut tree, c, ask, target("start-needs-an-activity")?)?,
            Verb::Leave => {
                let activity = target("leave-needs-an-activity")?;
                // 0.135 A2: while a crew's part is on its way in or back, or its take or seating waits for its commit,
                // the crew is not left; at any other time a leave breaks its carry off, as any carry's.
                if self.taking.contains_key(&activity)
                    || self.asm.as_ref().is_some_and(|s| s.busy(activity))
                {
                    return Err(refusal("crew.setting-in", show(activity)));
                }
                // #5067: the last member's leave waits while its carry's load is on its way down: the node holds it.
                if self.carries.get(&activity).is_some_and(Carry::lowering)
                    && self
                        .activities
                        .members(activity)
                        .is_some_and(|m| m.len() == 1 && m[0].body == a.body)
                {
                    self.hold(activity, a);
                    return Ok(());
                }
                // 0.135 C3: a carrier's leave breaks the carry off; its load is set down where it is (a lift's track
                // ended by name and gone back down, #5067). A side carrier's with the load's crew left does not (C5).
                // A leave the world refuses (`support.holders`: a frame its crew holds) changes nothing: the holds a
                // carrier's leave would say without it are taken back with it (#5067).
                let said = self.activities.stream.len();
                self.carrier_leaves(&mut tree, activity, a.body, now, (a.id, a.soul))?;
                // Alone among the members whose bodies are in the world (a body taken out at a restart keeps no place).
                let lone = self
                    .activities
                    .members(activity)
                    .is_some_and(|m| m.iter().filter(|m| c.body(m.body).is_some()).count() == 1);
                let e = &mut self.activities;
                e.next = tree.next();
                let left = e
                    .leave(
                        &mut tree,
                        c,
                        &mut self.moves,
                        &mut self.due,
                        &mut self.mint,
                        ask,
                        a.body,
                        activity,
                    )
                    .map_err(|r| held_up(r, lone));
                if let Err(r) = left {
                    self.activities.stream.truncate(said);
                    return Err(r);
                }
                // A carry ends with its activity: what it carried stays where the last sample put it.
                if self.activities.members(activity).is_none() {
                    self.carries.remove(&activity);
                    self.unhold(activity);
                    if let Some(s) = self.asm.as_mut() {
                        s.ended(activity);
                    }
                }
            }
            Verb::Steer | Verb::Land | Verb::Stop => {}
            Verb::Goal => {
                // #5373: the crew's opener (its first member) names the bay slot its load goes to: 1 the bay, 2 the
                // slot's number. Refused for a slot that is filled or does not admit the load; the same goal named
                // again is already done.
                let activity = target("goal-needs-a-crew")?;
                // A crew is an activity whose kind has the slot a load rides in, for a thing (as a lift's).
                let kind = tree
                    .handle(activity)
                    .and_then(|h| tree.node(h))
                    .map(|n| n.kind().as_str().to_owned())
                    .ok_or_else(|| refusal("activity-missing", show(activity)))?;
                if !self.rules.kinds.get(&kind).is_some_and(|k| {
                    k.owner == "activity"
                        && k.slots
                            .get(&sim::activity::carry::SLOT)
                            .is_some_and(|s| s.contains("thing"))
                }) {
                    return Err(refusal("not-a-carry", plain(&kind).to_owned()));
                }
                let opener = e
                    .members(activity)
                    .ok_or_else(|| refusal("activity-missing", show(activity)))?
                    .first()
                    .map(|m| m.body);
                if opener != Some(a.body) {
                    return Err(refusal(
                        "goal.not-the-opener",
                        format!(
                            "{} names {}'s goal, {} opened it",
                            show(a.body),
                            show(activity),
                            opener.map_or("nobody".into(), show)
                        ),
                    ));
                }
                let bay = param_id(&a.params, 1, "goal-needs-a-bay")?;
                let Some(Value::Uint(slot)) = a.params.get(&2) else {
                    return Err(refusal("goal-needs-a-slot", "parameter 2: a slot number"));
                };
                let goal = Value::Array(vec![bay.to_value(), Value::Uint(*slot)]);
                let held = crate::assembly::in_slot(&tree, activity, sim::activity::carry::SLOT);
                let named = tree
                    .handle(activity)
                    .and_then(|h| tree.node(h))
                    .and_then(|n| n.fields().get(&sim::activity::carry::F_GOAL).cloned());
                // #5412: parameter 3 names the crew's load while it holds none and was opened on none (T3b.1).
                let asked = match a.params.get(&3) {
                    Some(v) => Some(
                        read_id(v).map_err(|_| refusal("goal-load", "parameter 3: a load's id"))?,
                    ),
                    None => None,
                };
                let known = held.or_else(|| self.opened_on(&tree, activity));
                let field = named_load(&tree, activity);
                if named.as_ref() == Some(&goal) && asked.is_none_or(|l| Some(l) == known.or(field))
                {
                    let load = known.or(field).unwrap_or(bay);
                    return self.already(&mut tree, a, now, (activity, load), "carry:goal");
                }
                if let Some(l) = asked {
                    if tree.handle(l).is_none() {
                        return Err(refusal("goal.load-unknown", show(l)));
                    }
                    if let Some(k) = known.filter(|k| *k != l) {
                        return Err(refusal(
                            "goal.load-not-the-crews",
                            format!(
                                "{} names {} as its load; it holds or was opened on {}",
                                show(activity),
                                show(l),
                                show(k)
                            ),
                        ));
                    }
                }
                let asm = self
                    .asm
                    .as_ref()
                    .ok_or_else(|| refusal("seating-off", "the world's kinds join no parts"))?;
                // The crew's load: the part it holds, else the part it was opened on, else (#5412) the load its goal
                // names; with none known, only a filled slot is refused (#5373, decision 7248553878 Q2).
                let load = known.or(asked).or(field);
                asm.goal_admits(&tree, &self.rules, bay, *slot, load)?;
                let mut sets = vec![(sim::activity::carry::F_GOAL, goal)];
                if let (None, Some(l)) = (known, asked) {
                    sets.push((
                        sim::activity::carry::F_LOAD,
                        Value::Array(vec![l.to_value()]),
                    ));
                }
                self.set_goal(&mut tree, now, activity, sets)?;
                self.goals.insert(activity, held.is_some());
            }
            Verb::Raise | Verb::Lower => {
                return self.raise_act(&mut tree, c, slots, town, a, now);
            }
            Verb::Turn => {
                return self.turn_act(&mut tree, c, a, now);
            }
            Verb::Take | Verb::Unseat | Verb::Put => {
                // A lone holder of a seated part lays it down beside its bay (0.135 A2): it cannot carry it alone, and
                // B18 would keep it holding the part for good. Alone counts the members whose bodies are in the world
                // (a retired one leaves the crew, `Engine::holder_retired`; a body taken out at a restart has none).
                if a.verb == Verb::Unseat
                    && let Some(activity) = a.target
                    && let Some(members) = self.activities.members(activity)
                    && let [m] = members
                        .iter()
                        .filter(|m| c.body(m.body).is_some())
                        .collect::<Vec<_>>()
                        .as_slice()
                    && m.body == a.body
                {
                    let part = param_id(&a.params, 1, "take-needs-a-part")?;
                    return self.lay_down(
                        &mut tree,
                        c,
                        (a.id, a.soul),
                        activity,
                        a.body,
                        part,
                        now,
                    );
                }
                // #5067 item 3: who still holds the crew's part, and where, for a put's reach.
                let carriers = match (a.verb, a.target) {
                    (Verb::Put, Some(t)) => self.reaches(&tree, c, slots, t),
                    _ => Vec::new(),
                };
                let asm = self
                    .asm
                    .as_mut()
                    .ok_or_else(|| refusal("seating-off", "the world's kinds join no parts"))?;
                let activity = target("part-needs-a-crew")?;
                let members = self
                    .activities
                    .members(activity)
                    .ok_or_else(|| refusal("activity-missing", show(activity)))?;
                if !members.iter().any(|m| m.body == a.body) {
                    return Err(refusal("not-a-member", show(a.body)));
                }
                // A crew of any size the carry takes (0.135 C5): its first two are its front and back, its sides
                // walk beside the part.
                let (front, back) = match members {
                    [f, b, ..] => (f.body, b.body),
                    _ => {
                        return Err(refusal(
                            "crew.size",
                            format!("{} has {} members", show(activity), members.len()),
                        ));
                    }
                };
                let ((ground, f), (_, k)) = (stands(c, front)?, stands(c, back)?);
                let by = (a.id, a.soul);
                if a.verb == Verb::Put {
                    let Some(carry) = self.carries.get(&activity) else {
                        // #5373: the same put asked again, its part on its way in or seated there, is already done.
                        let to = a.params.get(&1).and_then(|v| read_id(v).ok());
                        let slot = match a.params.get(&2) {
                            Some(Value::Uint(n)) => Some(*n),
                            _ => None,
                        };
                        let part = holds_on(&tree, activity).map(|h| h.load);
                        let going = asm
                            .setting_to(activity)
                            .is_some_and(|t| Some(t) == to.map(|to| (to, slot)));
                        let seated = matches!((to, slot, part), (Some(to), Some(k), Some(p))
                            if crate::assembly::in_slot(&tree, to, k) == Some(p));
                        if let (true, Some(p)) = (going || seated, part) {
                            return self.already(&mut tree, a, now, (activity, p), "part:put");
                        }
                        return Err(self.not_held(activity));
                    };
                    // #5067: a put waits for the lift's track to end; none while the load goes down.
                    if carry.lifting() {
                        self.hold(activity, a);
                        return Ok(());
                    }
                    if carry.lowering() {
                        return Err(refusal("carry-setting-down", show(activity)));
                    }
                    let from = carry
                        .track
                        .last()
                        .map(|(_, p, q)| (*p, *q))
                        .ok_or_else(|| refusal("part.not-held", show(activity)))?;
                    let to = param_id(&a.params, 1, "part-needs-a-place")?;
                    let slot = match a.params.get(&2) {
                        Some(Value::Uint(n)) => Some(*n),
                        None => None,
                        _ => return Err(refusal("part-needs-a-place", "parameter 2: a slot")),
                    };
                    let point = param_point(&a.params, 3, "part-needs-a-place")?;
                    let joins = match a.params.get(&4) {
                        Some(Value::Array(v)) => Some(
                            v.iter()
                                .map(read_id)
                                .collect::<Result<Vec<_>, _>>()
                                .map_err(|_| refusal("part-joins", "parameter 4: ids"))?,
                        ),
                        None => None,
                        _ => return Err(refusal("part-joins", "parameter 4: ids")),
                    };
                    let reach = slots.reach_of(front).min(slots.reach_of(back));
                    // #5067: a carrier may walk beside the part where every step of the straight way is ground its
                    // body stands on, and the world is not carrying it already.
                    let bodies: &Controller = c;
                    let walkable = |body: Id, a: Vec3, b: Vec3| {
                        !bodies.carried(body) && way_is_ground(bodies, town, ground, body, a, b)
                    };
                    // FOR-FABLE 6: what a feed over the parts it rests on asks of the ground's fixed geometry, read
                    // only when the straight set-in is not admitted.
                    let load = carry.load;
                    let floor = from.0.y - load.carried;
                    let fixed = std::cell::OnceCell::new();
                    let loads = &self.loads;
                    let geometry = |t: &Tree| {
                        fixed.get_or_init(|| bay_fixed(t, loads, ground, to, activity, floor))
                    };
                    let clear = |t: &Tree,
                                 a: (Vec3, replica::pose::Quat),
                                 b: (Vec3, replica::pose::Quat)| {
                        match geometry(t) {
                            Some(fx) => sim::activity::carry::node_way(fx, &load, floor, a, b),
                            None => Err(refusal("carry-geometry", show(ground))),
                        }
                    };
                    let bears = |t: &Tree, at: (Vec3, replica::pose::Quat)| {
                        geometry(t).as_ref().is_some_and(|fx| {
                            sim::activity::carry::node_bears(fx, &load, floor, at).unwrap_or(false)
                        })
                    };
                    // A carrier walks beside a fed part over ground, and through no part of the bay at a body's height.
                    let walk = |t: &Tree, body: Id, a: Vec3, b: Vec3| {
                        walkable(body, a, b)
                            && geometry(t).as_ref().is_some_and(|fx| {
                                let r = sim::ground::HUMAN_RADIUS * 1000;
                                let n = (apart(a, b) / WALK_STEP).max(1);
                                (0..=n).all(|k| {
                                    let at = |u: i64, v: i64| {
                                        u + (i128::from(v - u) * i128::from(k) / i128::from(n))
                                            as i64
                                    };
                                    let (x, z) = (at(a.x, b.x), at(a.z, b.z));
                                    let q = [
                                        [x - r, z - r],
                                        [x + r, z - r],
                                        [x + r, z + r],
                                        [x - r, z + r],
                                    ];
                                    fx.hit(&q).is_none()
                                })
                            })
                    };
                    let feed = crate::assembly::Feed {
                        most: 2 * load.half_length + crate::assembly::PUT_REACH,
                        half_length: load.half_length,
                        place: load.places()[1],
                        clear: &clear,
                        bears: &bears,
                        walk: &walk,
                    };
                    // #5612: what a put's step of its own carrier just clear of its part is judged against, read only
                    // when one is tried: how another body is, and the fixed geometry with every part seated on it.
                    let seated = std::cell::OnceCell::new();
                    let around = crate::assembly::Around {
                        body: &|b| {
                            let lies = bodies.input(b)?.stance == sim::controller::Stance::Lie;
                            Some((lies, bodies.build(b)?))
                        },
                        clear: &|t, a, b| {
                            seated
                                .get_or_init(|| fixed_seated(t, loads, ground).ok())
                                .as_ref()
                                .is_some_and(|(f, _)| crate::assembly::walk_clear(f, a, b))
                        },
                    };
                    // #5528: each carrier's place from the crew's node, as a crew walk keeps it (`carry_follows`):
                    // the front half the span ahead, the back half behind, each side where it stood at the take.
                    let places: Vec<(Id, Vec3)> = members
                        .iter()
                        .enumerate()
                        .filter_map(|(n, m)| {
                            let p = match n {
                                0 => [carry.span / 2, 0],
                                1 => [-carry.span / 2, 0],
                                _ => carry.sides.iter().find(|(b, _)| *b == m.body)?.1,
                            };
                            Some((m.body, Vec3::new(p[0], 0, p[1])))
                        })
                        .collect();
                    let (effects, walks) = asm.put(
                        &mut tree,
                        &self.activities,
                        &self.mint,
                        now,
                        by,
                        activity,
                        (to, slot, point),
                        joins,
                        reach,
                        from,
                        ground,
                        apart(f, k),
                        &carriers,
                        &places,
                        &walkable,
                        Some(&feed),
                        &around,
                    )?;
                    if asm.feeding(activity)
                        && let Some(h) = holds_on(&tree, activity)
                    {
                        self.fed_holds.insert(activity, h);
                    }
                    for w in walks {
                        if let Err(r) = c.carry(w.body, walk_track(ground, &w)) {
                            eprintln!("worldd: {} did not walk beside its part: {r}", show(w.body));
                        }
                    }
                    if let Some(carry) = self.carries.remove(&activity) {
                        self.set_sides.insert(activity, carry.sides);
                    }
                    // Each carrier faces its hold as the part is set in.
                    face_holds(c, &carriers, from);
                    self.push(effects, Some(by));
                    // #5067: the set-in is a track as a lift's is, said `souls:fit` from now to its end; the holds stay
                    // carried on it, until the part is seated (`souls:fitted`, then held or let go).
                    let until = self.asm.as_ref().and_then(|s| {
                        s.tracks(now)
                            .into_iter()
                            .find(|t| t.activity == activity)
                            .map(|t| t.until)
                    });
                    let word = (now, Actor::Soul(a.soul), Cause::Intent(a.id));
                    let part = holds_on(&tree, activity).map(|h| h.load);
                    if let (Some(t1), Some(part)) = (until, part) {
                        self.activities.next = tree.next();
                        if let Err(r) = self.activities.carry_track(
                            &mut tree,
                            activity,
                            part,
                            "souls:fit",
                            (now, t1),
                            None,
                            word,
                        ) {
                            eprintln!("worldd: a set-in's track was not said: {r}");
                        }
                    }
                } else {
                    let part = param_id(&a.params, 1, "take-needs-a-part")?;
                    // #5533: asked while the crew's part is on its way down (a carry broken off), it waits until the
                    // part rests, then takes it (before, it was answered already done and the part came to rest out of
                    // the crew's hands).
                    if self.carries.get(&activity).is_some_and(Carry::lowering) {
                        // [`Engine::hold`], by its field: the crew's assembly is borrowed here.
                        self.held.entry(activity).or_default().push(a.clone());
                        return Ok(());
                    }
                    let in_hands =
                        crate::assembly::in_slot(&tree, activity, sim::activity::carry::SLOT)
                            == Some(part);
                    // #5533: the part still in the crew's slot came to rest this tick ([`Engine::landed`]), its move to
                    // the ground not yet in the tree the act reads: run again next tick, once (it is cleared then).
                    if in_hands && self.landed.contains(&activity) {
                        self.rerun.push(a.clone());
                        return Ok(());
                    }
                    // #5373: the part already in the crew's hands (taken, or on its way there) is already done.
                    if in_hands {
                        let step = if a.verb == Verb::Unseat {
                            "part:unseat"
                        } else {
                            "part:take"
                        };
                        return self.already(&mut tree, a, now, (activity, part), step);
                    }
                    if self.carries.contains_key(&activity) {
                        return Err(refusal("carry-lifted", show(activity)));
                    }
                    // A part is taken by as many as carry it (0.135 C6: its `carry_crew`, else its hold crew) and by no
                    // more than its grips take (C5): a shade cloth by four to six. Refused before anyone moves.
                    if let Some(load) = tree
                        .handle(part)
                        .and_then(|h| tree.node(h))
                        .and_then(|n| self.loads.get(plain(n.kind().as_str())).copied())
                    {
                        let n = members.len();
                        if (n as u64) < load.crew {
                            return Err(refusal(
                                "carry-crew-too-small",
                                format!("{n} taking {}; it takes {}", show(part), load.crew),
                            ));
                        }
                        if n > load.most() {
                            return Err(refusal(
                                "carry-crew-too-large",
                                format!(
                                    "{n} taking {}; its grips take {}",
                                    show(part),
                                    load.most()
                                ),
                            ));
                        }
                    }
                    // #5067: every carrier, where it stands, for its reach of the hold the carry's rule gives it.
                    let stood = |body: Id, feet: Vec3| crate::assembly::Stood {
                        body,
                        feet,
                        reach: slots.reach_of(body),
                    };
                    let beside = members[2..]
                        .iter()
                        .map(|m| stands(c, m.body).map(|(_, at)| stood(m.body, at)))
                        .collect::<R<Vec<_>>>()?;
                    let kind = tree
                        .handle(part)
                        .and_then(|h| tree.node(h))
                        .map(|n| plain(n.kind().as_str()).to_owned());
                    let crew = kind.as_deref().and_then(|kind| {
                        Some(crate::assembly::Crew {
                            grips: self.grips.get(kind)?,
                            load: self.loads.get(kind)?,
                            front: stood(front, f),
                            back: stood(back, k),
                            sides: &beside,
                        })
                    });
                    // #5658: a carrier that stands a little off its place at the part is walked there by the world,
                    // slowly, as part of this take, which waits for it and is judged as before once it is there.
                    if a.verb == Verb::Take
                        && let Some(cr) = crew.as_ref()
                    {
                        let short = asm
                            .take_check(
                                &tree,
                                &self.activities,
                                activity,
                                part,
                                (f, k),
                                ground,
                                false,
                                slots.reach_of(front).min(slots.reach_of(back)),
                                Some(cr),
                            )
                            .is_err_and(|r| r.name == "part.grip-out-of-reach");
                        let waited = self.walk_ins.get(&activity).filter(|w| w.0 == a.id);
                        if let Some((_, ticks)) = waited.copied() {
                            let going = c.carried(front) || c.carried(back);
                            if short && going && ticks < WALK_IN_TICKS {
                                self.walk_ins.insert(activity, (a.id, ticks + 1));
                                self.rerun.push(a.clone());
                                return Ok(());
                            }
                            self.walk_ins.remove(&activity);
                        } else if short
                            && let Some(places) = walk_in_places(&tree, cr, part, ground)
                        {
                            let mut started = false;
                            // Past a part's own box at need (a loose part with boxes lying by), never anything else.
                            let parts = match self.passes.is_some() {
                                true => fixed_seated(&tree, &self.loads, ground).ok().map(|s| s.1),
                                false => None,
                            };
                            for (body, feet, to) in places {
                                let goal = Vec3::new(to[0], feet.y, to[1]);
                                let far = apart(feet, goal);
                                let near = far > WALK_IN_NEAR && far <= WALK_IN_FAR && !c.carried(body);
                                let clear = near && way_is_ground(c, town, ground, body, feet, goal);
                                let past = near
                                    && !clear
                                    && parts.as_ref().is_some_and(|s| {
                                        way_past_parts(c, town, ground, body, feet, goal, s)
                                    });
                                if past {
                                    let span = far * 1_000_000 / WALK_IN_PACE;
                                    let way = (feet, Some(goal));
                                    self.out
                                        .push(through_entry(ground, now, activity, "take", part, way, span));
                                }
                                if clear || past {
                                    let track = sim::controller::Track {
                                        link: None,
                                        line: vec![goal],
                                        speed: WALK_IN_PACE,
                                        to: ground,
                                        arrive: None,
                                        hold: false,
                                    };
                                    started |= c.carry_on(body, track).is_ok();
                                }
                            }
                            if started {
                                self.long.push((a.id, now + TAKE_OPEN));
                                self.walk_ins.insert(activity, (a.id, 0));
                                self.rerun.push(a.clone());
                                return Ok(());
                            }
                        }
                    }
                    let taken = asm.take(
                        &mut tree,
                        &self.activities,
                        &mut self.mint,
                        now,
                        by,
                        activity,
                        part,
                        (f, k),
                        ground,
                        a.verb == Verb::Unseat,
                        slots.reach_of(front).min(slots.reach_of(back)),
                        crew.as_ref(),
                    )?;
                    let (at, turn) = taken.to;
                    face_holds(c, &taken.carriers, taken.to);
                    // A crew's sides (0.135 C5) carry beside the part from where they stand at the take.
                    let sides = beside
                        .iter()
                        .map(|s| (s.body, Carry::place_of(f, k, s.feet)))
                        .collect::<Vec<_>>();
                    self.taking.insert(
                        activity,
                        (
                            ground,
                            at,
                            turn,
                            apart(f, k),
                            sides,
                            taken.from,
                            taken.lay,
                            taken.rested,
                            a.verb == Verb::Unseat,
                        ),
                    );
                }
            }
            Verb::Lift | Verb::SetDown => {
                let activity = target("carry-needs-an-activity")?;
                // 0.135 C4: a carry is an activity whose kind has the slot a load rides in, for a thing.
                let kind = tree
                    .handle(activity)
                    .and_then(|h| tree.node(h))
                    .map(|n| n.kind().as_str().to_owned())
                    .ok_or_else(|| refusal("activity-missing", show(activity)))?;
                let carries = self.rules.kinds.get(&kind).is_some_and(|k| {
                    k.owner == "activity"
                        && k.slots
                            .get(&sim::activity::carry::SLOT)
                            .is_some_and(|s| s.contains("thing"))
                });
                if !carries {
                    return Err(refusal("not-a-carry", plain(&kind).to_owned()));
                }
                let members = self
                    .activities
                    .members(activity)
                    .ok_or_else(|| refusal("activity-missing", show(activity)))?;
                if !members.iter().any(|m| m.body == a.body) {
                    return Err(refusal("not-a-member", show(a.body)));
                }
                let crew = members.len();
                let (front, back) = match members {
                    [f, b, ..] => (f.body, b.body),
                    _ => return Err(refusal("carry-needs-two", show(activity))),
                };
                // 0.135 C5: the members after the first two carry beside the load, in join order. Only a lift reads
                // where they stand: a set-down never waits on a side whose body is gone.
                let side_bodies: Vec<Id> = members[2..].iter().map(|m| m.body).collect();
                if !self.activities.started(activity) {
                    // Never without its reason: a member held by another activity, say, or no accept yet.
                    let why = self.activities.unstarted_why(activity).unwrap_or_default();
                    return Err(refusal(
                        "activity-not-started",
                        format!("{}: {why}", show(activity)),
                    ));
                }
                let ((ground, f), (_, k)) = (stands(c, front)?, stands(c, back)?);
                // #5067: a lift or a set-down asked while the load is on its way down waits until it rests; a set-down
                // asked during the lift waits for the lift's end.
                if let Some(c) = self.carries.get(&activity)
                    && (c.lowering() || (a.verb == Verb::SetDown && c.lifting()))
                {
                    // #5373: a set-down asked while the load is already on its way down is already done.
                    if a.verb == Verb::SetDown && c.lowering() {
                        let board = c.board;
                        return self.already(
                            &mut tree,
                            a,
                            now,
                            (activity, board),
                            "carry:set-down",
                        );
                    }
                    self.hold(activity, a);
                    return Ok(());
                }
                let transfer = self
                    .mint
                    .mint()
                    .map_err(|e| refusal("id-counter-exhausted", e.to_string()))?;
                if a.verb == Verb::Lift {
                    if let Some(c) = self.carries.get(&activity) {
                        // #5373: the same lift asked again (by another member, say) is already done.
                        let board = c.board;
                        if a.params.get(&1).and_then(|v| read_id(v).ok()) == Some(board) {
                            return self.already(
                                &mut tree,
                                a,
                                now,
                                (activity, board),
                                "carry:lift",
                            );
                        }
                        return Err(refusal("carry-lifted", show(activity)));
                    }
                    let sides = side_bodies
                        .iter()
                        .map(|b| stands(c, *b).map(|(_, at)| (*b, at)))
                        .collect::<R<Vec<_>>>()?;
                    let board = param_id(&a.params, 1, "lift-needs-a-thing")?;
                    let to = param_point(&a.params, 2, "lift-destination")?;
                    let fixed = match to {
                        Some(_) => Some(
                            // #5571: the parts seated on the ground are in the load's way too.
                            fixed_seated(&tree, &self.loads, ground)
                                .map_err(|e| refusal("carry-geometry", e))?
                                .0,
                        ),
                        None => None,
                    };
                    // #5412: the lift's own checks, by which a crew's `ready` is judged too.
                    let (load, lay, facing) = self.lift_check(
                        &tree,
                        slots,
                        ground,
                        ((front, f), (back, k)),
                        &sides,
                        crew,
                        board,
                    )?;
                    let xz = |v: Vec3| [v.x, v.z];
                    // 0.135 R2, off the clock: the way to a destination is swept, and when the straight way clips one
                    // that turns the load is searched, on the way thread; the lift waits for it, nothing written, and
                    // runs again when it comes back. A way asked for other inputs (a carrier moved since, the ground
                    // changed) is asked again.
                    let way = match (to, fixed) {
                        (Some(to), Some(fixed)) => {
                            let ask = WayAsk {
                                intent: a.id,
                                load,
                                fixed: Arc::new(fixed),
                                front: xz(f),
                                back: xz(k),
                                to: xz(to),
                            };
                            match found {
                                Some((asked, way)) if asked.same(&ask) => way?,
                                _ => {
                                    self.waiting.insert(a.id, a.clone());
                                    self.asked.push(ask);
                                    return Ok(());
                                }
                            }
                        }
                        _ => None,
                    };
                    let audience = tree
                        .handle(activity)
                        .and_then(|h| tree.node(h))
                        .map(|n| n.audience())
                        .ok_or_else(|| refusal("activity-missing", show(activity)))?;
                    let mut carry = Carry::new(
                        activity,
                        board,
                        ground,
                        audience,
                        self.header.clone(),
                        self.rules.clone(),
                    );
                    carry.load = load;
                    // #5067: the lift is a track from where the load lies up into its carriers' hands, said at once.
                    let times = carry.lift(&mut tree, now, f, k, lay, transfer)?;
                    carry.sides = sides
                        .iter()
                        .map(|(b, at)| (*b, Carry::place_of(f, k, *at)))
                        .collect();
                    self.take(&mut carry, Some((a.id, a.soul)));
                    self.activities.next = tree.next();
                    let by = (now, Actor::Soul(a.soul), Cause::Intent(a.id));
                    self.activities.carry_track(
                        &mut tree,
                        activity,
                        board,
                        "souls:lift",
                        times,
                        None,
                        by,
                    )?;
                    // #5067: who holds which grip, said with the lift; and each carrier turns to face its hold.
                    self.grip(&mut tree, activity, board, &carry.sides, grips::CARRY, by);
                    if let Some((holding, node)) = &facing {
                        face_holds(c, holding, *node);
                    }
                    // 0.135 R2: a way that turns the load is kept on the carry and said to its carriers after the lift.
                    if let Some(way) = way {
                        self.activities
                            .carry_way(&mut tree, activity, board, &way, by)?;
                        carry.way = way;
                    }
                    self.carries.insert(activity, carry);
                } else {
                    let Some(carry) = self.carries.get_mut(&activity) else {
                        // #5373: a load the crew has set down already (asked again, or set down as its carry broke
                        // off), out of its hands and lying on the ground its carriers stand on, is already done.
                        if let Some(h) = holds_on(&tree, activity)
                            && tree
                                .handle(h.load)
                                .and_then(|n| tree.node(n))
                                .and_then(|n| n.parent())
                                == Some(ground)
                        {
                            return self.already(
                                &mut tree,
                                a,
                                now,
                                (activity, h.load),
                                "carry:set-down",
                            );
                        }
                        return Err(refusal("not-carried", show(activity)));
                    };
                    let by = (a.id, a.soul);
                    // A set-down's track straight down to rest, said at once; the load leaves the slot at its end.
                    let times = carry.set_down(&tree, now, ground, f, k, Some(by), transfer)?;
                    self.down_how.insert(activity, "carry:set-down");
                    let board = carry.board;
                    // Answered when the load rests.
                    self.answering.insert(activity, a.id);
                    self.activities.next = tree.next();
                    let w = (now, Actor::Soul(a.soul), Cause::Intent(a.id));
                    self.activities.carry_track(
                        &mut tree,
                        activity,
                        board,
                        "souls:set-down",
                        times,
                        None,
                        w,
                    )?;
                    // A crew's part set down is no longer its own (0.135 A2).
                    if let Some(s) = self.asm.as_mut() {
                        s.ended(activity);
                    }
                }
            }
        }
        // A crew started on a part ends the kept holds on it (0.135 A2).
        if a.verb == Verb::Accept
            && let Some(t) = a.target
            && self.activities.started(t)
            && let Some(part) = tree
                .handle(t)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.parent())
        {
            self.unkeep(&mut tree, part, t, ask)?;
        }
        self.begin_moves(&mut tree, c, now);
        self.collect(Some((a.id, a.soul)));
        Ok(())
    }

    /// Carrier `body` leaves `activity` (a leave, or its retire), for `by`'s intent and Soul, before the leave is
    /// written: a carry it is in breaks off, its load set down where it is (`souls:partner-left`, 0.135 C3), unless
    /// it is a side carrier and the load's crew is left without it (0.135 C5), when the carry goes on with its place
    /// empty and the world says so (`souls:carry-going-on`, `souls:carrier-left`).
    fn carrier_leaves(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        body: Id,
        now: Micros,
        by: (Id, Id),
    ) -> R<()> {
        // One who is not a member of the carry leaves nothing it holds.
        if !self
            .activities
            .members(activity)
            .is_some_and(|m| m.iter().any(|m| m.body == body))
        {
            return Ok(());
        }
        // #5067: a part on its way up or down hangs on both its carriers: the leave waits until it stands or lies.
        if self.raise_parked(activity) {
            return Err(refusal(
                "raise.under-way",
                format!(
                    "{} holds its part standing, not seated (the ground's map stayed busy); next: part raise {} to set it in \
                     its slot, or part lower {} to lay it down, then leave",
                    show(activity),
                    show(activity),
                    show(activity)
                ),
            ));
        }
        if self.raising.contains_key(&activity) {
            return Err(refusal(
                "raise.under-way",
                format!(
                    "{} is turning its part up or down; next: leave once it stands or lies (a few seconds)",
                    show(activity)
                ),
            ));
        }
        let Some(mut carry) = self.carries.remove(&activity) else {
            // #5067: a crew holding its part with no carry (a seated frame it holds, or a part on a seating's track,
            // which only a retire leaves) loses only the leaver's hold.
            let word = (now, Actor::Soul(by.1), Cause::Intent(by.0));
            self.drop_grip(tree, activity, body, now, word);
            return Ok(());
        };
        if let Some(i) = carry.sides.iter().position(|(b, _)| *b == body)
            && (carry.sides.len() + 1) as u64 >= carry.load.crew
        {
            carry.sides.remove(i);
            // #5373: a side that led the crew's walk leads it no more; the rest stop where they are.
            if self.led.get(&activity).is_some_and(|l| l.front == body) {
                self.led.remove(&activity);
            }
            let word = (now, Actor::Soul(by.1), Cause::Intent(by.0));
            let (load, e) = (carry.board, &mut self.activities);
            self.carries.insert(activity, carry);
            e.next = tree.next();
            e.load_word(
                tree,
                activity,
                load,
                "souls:carry-going-on",
                "souls:carrier-left",
                word,
            )?;
            // #5067: only its own hold goes; every other carrier keeps its grip.
            if let Some(mut h) = holds_on(tree, activity) {
                h.holds.retain(|x| x.body != body);
                h.since = now;
                e.next = tree.next();
                if let Err(r) = e.carry_grips(tree, activity, &h, word) {
                    eprintln!("worldd: the grips of {} were not said: {r}", show(activity));
                }
            }
            return Ok(());
        }
        if let Err(r) = self.broke_off(&mut carry, tree, now, None, "souls:partner-left", Some(by))
        {
            self.unhold(activity);
            return Err(r);
        }
        // #5067: the load goes down on its track, its node kept until it rests. The last member going (a retire: a
        // leave of the last waits) takes the node with it, so its load is set down at once.
        let last = self
            .activities
            .members(activity)
            .is_some_and(|m| m.len() == 1);
        if last && carry.lowering() {
            let t0 = carry.hoist.map_or(now, |h| h.t0);
            if let Some(h) = carry.hoist.as_mut() {
                h.t1 = now;
            }
            let mint = &mut self.mint;
            carry.lower(tree, now, || {
                mint.mint()
                    .map_err(|e| refusal("id-counter-exhausted", e.to_string()))
            })?;
            // #5658: a load brought to rest at once by its last carrier's leave is said as every landing is.
            self.down_how.remove(&activity);
            let r = Rested::of(&carry, crew_bodies(&self.activities, activity), "activity:leave");
            self.rested.push(r);
            let effects: Vec<Effect> = carry.log.parts.drain(..).flatten().collect();
            self.activities.stream.extend(effects);
            self.activities.next = tree.next();
            let w = (now, Actor::Soul(by.1), Cause::Intent(by.0));
            self.activities.carry_track(
                tree,
                activity,
                carry.board,
                "souls:released",
                (t0, now),
                None,
                w,
            )?;
            let_go(&mut self.activities, tree, activity, w);
            self.unhold(activity);
        } else if carry.lowering() {
            self.carries.insert(activity, carry);
        }
        // The front's own leave lets it walk on; a partner's stops the front's walk with the carry.
        if self.led.get(&activity).is_some_and(|l| l.front != body) {
            self.broke.insert(activity, "souls:partner-left");
        }
        if let Some(s) = self.asm.as_mut() {
            s.ended(activity);
        }
        Ok(())
    }

    /// Says who holds which grip of `load`, riding `activity`'s slot as it is now on `tree` (#5067, [`grips::assign`]):
    /// its first two members its front and back, `sides` its side carriers and their places, in [`grips::CARRY`] from
    /// `by`'s time. A load of no grips has no holds. A failure is said and changes nothing: the carry goes on.
    fn grip(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        load: Id,
        sides: &[(Id, [i64; 2])],
        phase: &str,
        by: (Micros, Actor, Cause),
    ) {
        let holds = (|| -> R<Holds> {
            let n = tree
                .handle(load)
                .and_then(|h| tree.node(h))
                .ok_or_else(|| refusal("carry-grips", show(load)))?;
            let kind = plain(n.kind().as_str());
            let at = n
                .place()
                .ok_or_else(|| refusal("carry-grips", show(load)))?;
            let (front, back) = match self.activities.members(activity) {
                Some([f, b, ..]) => (f.body, b.body),
                _ => return Err(refusal("carry-grips", show(activity))),
            };
            let holds = match (self.grips.get(kind), self.loads.get(kind)) {
                (Some(g), Some(l)) => {
                    grips::assign(g, l, (at.position, at.orientation), front, back, sides)?
                }
                _ => Vec::new(),
            };
            Ok(Holds {
                load,
                phase: phase.to_owned(),
                since: by.0,
                until: None,
                holds,
            })
        })();
        let said = holds.and_then(|h| {
            self.activities.next = tree.next();
            self.activities.carry_grips(tree, activity, &h, by)
        });
        if let Err(r) = said {
            eprintln!("worldd: the grips of {} were not said: {r}", show(activity));
        }
    }

    /// The carriers still holding crew `activity`'s part, for the reach of their grips (#5067 item 3): each hold kept on
    /// its node whose body stands on the crew's ground, where it holds the part (the middle of its hands) in the crew's
    /// node's frame. Empty when it keeps no holds.
    fn reaches(
        &self,
        tree: &Tree,
        c: &Controller,
        slots: &Slots,
        activity: Id,
    ) -> Vec<crate::assembly::Carrier> {
        match holds_on(tree, activity) {
            Some(h) => self.reaches_of(tree, c, slots, activity, &h),
            None => Vec::new(),
        }
    }

    /// [`Engine::reaches`] for holds `h` of crew `activity`, said or not (FOR-FABLE 6: a fed part's carrier who let go).
    fn reaches_of(
        &self,
        tree: &Tree,
        c: &Controller,
        slots: &Slots,
        activity: Id,
        h: &Holds,
    ) -> Vec<crate::assembly::Carrier> {
        let Some(at) = tree
            .handle(h.load)
            .and_then(|n| tree.node(n))
            .filter(|n| n.parent() == Some(activity))
            .and_then(|n| n.place())
        else {
            return Vec::new();
        };
        let ground = tree
            .handle(activity)
            .and_then(|n| tree.node(n))
            .and_then(|n| n.parent());
        h.holds
            .iter()
            .filter_map(|hold| {
                let (on, feet) = stands(c, hold.body).ok()?;
                if Some(on) != ground {
                    return None;
                }
                let [a, b] = hold.hands;
                let mid = Vec3::new((a.x + b.x) / 2, (a.y + b.y) / 2, (a.z + b.z) / 2);
                let g = at.orientation.rotate(mid).ok()?;
                Some(crate::assembly::Carrier {
                    body: hold.body,
                    feet,
                    reach: slots.reach_of(hold.body),
                    grip: Vec3::new(
                        at.position.x + g.x,
                        at.position.y + g.y,
                        at.position.z + g.z,
                    ),
                })
            })
            .collect()
    }

    fn take(&mut self, carry: &mut Carry, by: Option<(Id, Id)>) {
        let effects: Vec<Effect> = carry.log.parts.drain(..).flatten().collect();
        self.push(effects, by);
    }

    fn push(&mut self, effects: Vec<Effect>, by: Option<(Id, Id)>) {
        for mut e in effects {
            if let Some((intent, soul)) = by {
                e.envelope.cause = Cause::Intent(intent);
                e.envelope.actor = Actor::Soul(soul);
            }
            self.out.push(e);
        }
    }

    /// Moves the writers' entries to [`Engine::out`], caused by `by`'s intent and acted by its Soul.
    fn collect(&mut self, by: Option<(Id, Id)>) {
        let mut effects: Vec<Effect> = self.activities.stream.drain(..).collect();
        for c in self.carries.values_mut() {
            effects.extend(c.log.parts.drain(..).flatten());
        }
        self.push(effects, by);
    }

    /// The engine's part of a tick at `now`: its due timers (a leave let go, an offer or a pair lapsed), then one
    /// sample of each carry between its carriers, checked against the fixed geometry of its ground as the walkers'
    /// ground `versions` have it (0.135 C7).
    pub fn tick(
        &mut self,
        live: &Tree,
        c: &mut Controller,
        slots: &mut Slots,
        town: &sim::walk::town::Town,
        now: Micros,
    ) {
        let versions = &town.versions;
        self.landed.clear();
        if !self.steered.is_empty() {
            let home = crate::carrier::settle(live, slots, &mut self.steered, now);
            self.out.extend(home);
        }
        // #5374: at the start's first tick, each assembly's facts where they are absent or not what they are now; E209:
        // again after a creator's edit.
        if let Some(asm) = self.asm.as_mut() {
            self.waits.extend(asm.start_waits(live, now));
            if std::mem::take(&mut self.edited) {
                self.waits.extend(asm.facts(live, now));
            }
        }
        // A ride that flies a loop from its stop and was seeded with no course (Eden's launch balloon on a world seeded
        // before its rides flew) is given its course at the start's first tick: from now, at its home, so it stands
        // there for its boarding minute first and never jumps onto its loop.
        for (thing, mut c) in slots.courses_given() {
            let Some(n) = live.handle(thing).and_then(|h| live.node(h)) else {
                continue;
            };
            if n.fields().contains_key(&replica::schedule::F_COURSE) {
                continue;
            }
            // Its course was laid from where it stood at the start. A god edit that moved it since (and gave it no
            // seats, `import_eden::body_slots_of`) leaves it standing: the next start lays one from where it is.
            let home = c.stations.first().map_or(Vec3::ZERO, |s| s.at);
            if n.place().map(|p| p.position) != Some(home) {
                eprintln!(
                    "worldd: {} moved before its course was given: none given",
                    show(thing)
                );
                continue;
            }
            c.t0 = now;
            let e = slots.moving(thing, &c, home).and_then(|()| {
                crate::carrier::entry(
                    live,
                    thing,
                    vec![crate::carrier::set(
                        thing,
                        replica::schedule::F_COURSE,
                        c.to_value(),
                    )],
                    now,
                    Cause::World,
                    Actor::World,
                )
            });
            match e {
                Ok(e) => self.out.push(e),
                Err(r) => eprintln!("worldd: {}'s course is not written: {r}", show(thing)),
            }
        }
        // N14: the courses of the rides whose runs were registered (a start) or registered again (a god edit).
        let changed = slots.runs_changed();
        if !changed.is_empty() {
            self.out.extend(slot_courses(live, slots, &changed, now));
        }
        // N14: a ride's trip ends when its seats next come to a stop: what its start form set goes back (a cable car's
        // `under_way`), so a ride set off once is boarded again.
        for (thing, ends) in slots.trip_ended(now) {
            self.out.extend(trip_end(live, thing, &ends, now));
        }
        let mut tree = None;
        while let Some(t) = self.due.fire(now) {
            let tr = tree.get_or_insert_with(|| live.frozen());
            self.activities.next = tr.next();
            // A role's move (0.134 T1): its phases end here, and at contact its reach is asked again.
            let aimed = self
                .moves
                .instance_of(&t)
                .and_then(|n| self.moves.record(n));
            if let Some((body, target)) = aimed.map(|r| (r.body, r.target)) {
                let feet = Feet::of(c, tr, &self.entries, [body, target]);
                let _ = self.moves.fire(c, &mut self.due, &mut self.mint, &feet, &t);
                continue;
            }
            if self
                .activities
                .fire(c, &mut self.moves, &mut self.due, &t)
                .is_none()
            {
                let _ = self.activities.lapse(tr, c, &mut self.due, &t);
            }
        }
        if let Some(tr) = tree.as_mut() {
            self.begin_moves(tr, c, now);
        }
        // B10: a creator's edit that removed a thing took the activity bound to it: its members are let go at once.
        if self.activities.stranded(live) {
            let tr = tree.get_or_insert_with(|| live.frozen());
            self.activities.next = tr.next();
            for a in self.activities.release_gone(tr, c, now) {
                self.carries.remove(&a);
                // A raise's crew gone (review of #5264): its raise is over, never waited on.
                self.raising.remove(&a);
                self.unhold(a);
            }
        }
        // B10: an unstarted activity past its expiry that no offer or pair waits on (a proposal, or an offer a restart
        // did not keep) ends, with its role links.
        if self.activities.expiring(now) {
            let tr = tree.get_or_insert_with(|| live.frozen());
            self.activities.next = tr.next();
            self.activities.expire(tr, now);
        }
        let _ = self.activities.settle(c, &self.moves, &mut self.due);
        // A handshake, a hug or a high-five whose moves have ended ends: both arms free (0.134 T1).
        if self.activities.finishing() {
            let tr = tree.get_or_insert_with(|| live.frozen());
            self.activities.next = tr.next();
            for (body, r) in
                self.activities
                    .finish(tr, c, &mut self.moves, &mut self.due, &mut self.mint, now)
            {
                eprintln!("worldd: {} did not leave its touch: {r}", show(body));
            }
        }
        // 0.135 C3: loads found riding at a restart are set down where their carry last had them.
        for (activity, load) in std::mem::take(&mut self.riding) {
            let tr = tree.get_or_insert_with(|| live.frozen());
            let found = tr.handle(activity).and_then(|h| tr.node(h)).and_then(|n| {
                Some((
                    n.parent()?,
                    n.audience(),
                    n.place().map(|p| (p.position, p.orientation))?,
                ))
            });
            let Some((ground, audience, here)) = found else {
                continue;
            };
            let carry = Carry::new(
                activity,
                load,
                ground,
                audience,
                self.header.clone(),
                self.rules.clone(),
            );
            // #5067: a raise part way goes on down its own track until the part lies; never set down leaning.
            let Some(mut carry) = self.raise_resumed(tr, activity, load, ground, here, carry, now)
            else {
                continue;
            };
            // 0.135 C4: set down the way it is held, as its entry states it.
            if let Some((l, at, held)) = tr.handle(load).and_then(|h| tr.node(h)).and_then(|n| {
                let p = n.place()?;
                Some((
                    self.loads.get(plain(n.kind().as_str()))?,
                    p.position,
                    p.orientation,
                ))
            }) {
                carry.load = l.held_at(at, held).unwrap_or(Load { turn: held, ..*l });
            }
            // #5067: from where the node is, down a set-down's track to rest on its carriers' floor (a lift cut off
            // by the restart left the node between the floor and carrying height).
            let floor = self
                .activities
                .members(activity)
                .unwrap_or(&[])
                .iter()
                .find_map(|m| stands(c, m.body).ok())
                .map(|(_, at)| at.y);
            match self.broke_off(
                &mut carry,
                tr,
                now,
                Some((here, floor)),
                "souls:world-restarted",
                None,
            ) {
                Ok(()) if carry.lowering() => {
                    self.carries.insert(activity, carry);
                }
                Ok(()) => {}
                Err(r) => eprintln!(
                    "worldd: {} was not set down after the restart: {r}",
                    show(load)
                ),
            }
        }
        if !self.carries.is_empty() {
            let tr = tree.get_or_insert_with(|| live.frozen());
            let mut gone = Vec::new();
            let mut apart = Vec::new();
            let mut offs = BTreeMap::new();
            let mut step = Vec::new();
            let mut lower = Vec::new();
            for (activity, carry) in &self.carries {
                // #5067: a load on its way down keeps to its track, whoever has gone.
                if carry.lowering() {
                    lower.push(*activity);
                    continue;
                }
                let carriers = self
                    .activities
                    .members(*activity)
                    .map(|m| m.iter().map(|m| m.body).collect::<Vec<_>>());
                let (f, k) = match carriers.as_deref() {
                    Some([f, k, ..]) => (*f, *k),
                    _ => {
                        gone.push(*activity);
                        continue;
                    }
                };
                // A carrier with no body (retired, or gone from the world) has left (0.135 A2's review).
                let (fb, kb) = (f, k);
                let (Ok((_, f)), Ok((_, k))) = (stands(c, f), stands(c, k)) else {
                    gone.push(*activity);
                    continue;
                };
                // 0.135 C5: a side carrier with no body has left, as its ends.
                let mut sides = BTreeMap::new();
                for (b, _) in &carry.sides {
                    if let Ok((_, at)) = stands(c, *b) {
                        sides.insert(*b, at);
                    }
                }
                if sides.len() < carry.sides.len() {
                    gone.push(*activity);
                    continue;
                }
                // 0.135 C3: one stopped (or its connection is gone) while the other walked on; C5, a side carrier
                // drifted from its place.
                if carry.stretched(f, k) || carry.side_apart(f, k, &sides).is_some() {
                    apart.push(*activity);
                    // #5441: who is off its place, how far, and what is in its way.
                    let lead = self.led.get(activity).map(|l| l.front);
                    let o = off_place((carry.span, &carry.sides), [(fb, f), (kb, k)], &sides, lead);
                    let thing = in_the_way(tr, carry.ground, *activity, o.at, o.place);
                    offs.insert(*activity, (o, thing));
                } else {
                    step.push((*activity, f, k));
                }
            }
            for (list, why) in [
                (gone, "souls:partner-left"),
                (apart, "souls:carriers-apart"),
            ] {
                for a in list {
                    let Some(mut carry) = self.carries.remove(&a) else {
                        continue;
                    };
                    let off = offs.remove(&a);
                    let more = off.map_or_else(BTreeMap::new, |(o, t)| off_fields(&o, t));
                    match self.broke_off_with(&mut carry, tr, now, None, why, None, more) {
                        // A crew's part set down is no longer its own (0.135 A2).
                        Ok(()) => {
                            if let Some((o, t)) = off {
                                let rest = carry.track.last().map_or(Vec3::ZERO, |s| s.1);
                                let next = format!(
                                    "set down at {},{} m; next: part take {} {}",
                                    metres(rest.x),
                                    metres(rest.z),
                                    show(a),
                                    show(carry.board)
                                );
                                self.broke_said
                                    .insert(a, format!("{}; {next}", off_words(&o, t)));
                            }
                            if carry.lowering() {
                                self.carries.insert(a, carry);
                            }
                            if self.led.contains_key(&a) {
                                self.broke.insert(a, why);
                            }
                            if let Some(s) = self.asm.as_mut() {
                                s.ended(a);
                            }
                        }
                        Err(r) => {
                            eprintln!("worldd: a carry was not set down: {r}");
                            self.unhold(a);
                        }
                    }
                }
            }
            // 0.135 C7: every step is checked against its ground's fixed geometry, read again only when the walkers'
            // ground has changed since (`versions`, G3's) or a carry on it has begun or ended (a load taken, lifted or
            // set down, which no walker's map sees); each carry by its activity and when it began, as a crew's id
            // outlives its carry (set down, then taking another part). A step into it stops the carry, its load set
            // down where its last sample had it.
            let mut on: BTreeMap<Id, Vec<(Id, Micros)>> = BTreeMap::new();
            for (a, c) in &self.carries {
                let began = c.track.first().map_or(0, |s| s.0);
                on.entry(c.ground).or_default().push((*a, began));
            }
            let mut unread = BTreeMap::new();
            for (ground, carries) in on {
                let fresh = self
                    .fixed
                    .get(&ground)
                    .is_some_and(|(v, c, _, _)| v == versions && *c == carries);
                if fresh {
                    continue;
                }
                // #5571: with the parts seated on it, which no walker's map holds.
                match fixed_seated(tr, &self.loads, ground) {
                    Ok((g, seated)) => {
                        self.fixed
                            .insert(ground, (versions.clone(), carries, g, seated));
                    }
                    Err(e) => {
                        self.fixed.remove(&ground);
                        unread.insert(ground, e);
                    }
                }
            }
            let mut blocked = Vec::new();
            for (activity, f, k) in step {
                let Some(carry) = self.carries.get_mut(&activity) else {
                    continue;
                };
                if let Some(e) = unread.get(&carry.ground) {
                    eprintln!("worldd: the carry {} stopped: {e}", show(activity));
                    let said = format!("its ground's geometry could not be read ({e})");
                    blocked.push((activity, said, None));
                    continue;
                }
                // #5533: where its carriers had it, and where this step would take it.
                let from = carry.ends().ok().flatten();
                let lifting = carry.hoist.filter(|_| carry.lifting());
                // #5658: a walk let through carries its load through the parts on the ground (the seated ones and a
                // frame's posts), slowly; never through anything else fixed.
                let passing = self
                    .passes
                    .as_ref()
                    .is_some_and(|p| p.going.values().any(|g| g.activity == activity));
                let done = match self.fixed.get(&carry.ground) {
                    Some((_, _, _, s)) if passing => carry.step(tr, now, f, k, &s.hard),
                    Some((_, _, g, _)) => carry.step(tr, now, f, k, g),
                    None => Err(refusal("carry-geometry", show(carry.ground))),
                };
                // Every entry leaves in the order it was written: the carries' samples with the words between them.
                let (board, ended) = (carry.board, lifting.is_some() && !carry.lifting());
                self.activities
                    .stream
                    .extend(carry.log.parts.drain(..).flatten());
                if let (Some(h), true) = (lifting, ended) {
                    // #5067: the lift's track ended, the load in its carriers' hands.
                    self.activities.next = tr.next();
                    let w = (now, Actor::World, Cause::World);
                    if let Err(r) = self.activities.carry_track(
                        tr,
                        activity,
                        board,
                        "souls:lifted",
                        (h.t0, now),
                        None,
                        w,
                    ) {
                        eprintln!("worldd: a lift's end was not said: {r}");
                    }
                    // #5067: a take's holds are carried now, the part in its carriers' hands.
                    if self.take_lifting.remove(&activity)
                        && let Err(r) =
                            regrip(&mut self.activities, tr, activity, grips::CARRY, None, w)
                    {
                        eprintln!("worldd: the grips of {} were not said: {r}", show(activity));
                    }
                    self.unhold(activity);
                }
                match done {
                    Ok(()) => {
                        self.load_met.remove(&activity);
                    }
                    // #5658: met only a part's own box, on a led walk with passing on: nothing is set down. Its sample
                    // waits a step or two while that walk is let through, slowly ([`Engine::may_pass`]); a walk that
                    // may not be (the world's own, a reflex's) sets it down at the third, as before.
                    Err(r)
                        if r.name == "carry-load-blocked"
                            && self.passes.is_some()
                            && self.led.contains_key(&activity)
                            && self.load_met.get(&activity).copied().unwrap_or(0) < 2
                            && self.carries.get(&activity).zip(from).is_some_and(|(carry, from)| {
                                let to = ([f.x, f.z], [k.x, k.z]);
                                let but = carry.began_in.clone().unwrap_or_default();
                                self.fixed.get(&carry.ground).is_some_and(|(_, _, _, s)| {
                                    sim::activity::carry::way(&s.hard, &carry.load, from, to, &but)
                                        .is_ok()
                                })
                            }) =>
                    {
                        *self.load_met.entry(activity).or_insert(0) += 1;
                    }
                    Err(r) if r.name == "carry-load-blocked" || r.name == "carry-geometry" => {
                        self.load_met.remove(&activity);
                        eprintln!("worldd: the carry {} stopped: {r}", show(activity));
                        let to = ([f.x, f.z], [k.x, k.z]);
                        let way = from.map(|from| (from, to, f.y));
                        blocked.push((activity, r.detail, way));
                    }
                    Err(r) => eprintln!("worldd: a carry's sample was not written: {r}"),
                }
            }
            for (a, said, way) in blocked {
                let Some(mut carry) = self.carries.remove(&a) else {
                    continue;
                };
                // #5533: what the load meets, and a way a metre or two aside that is clear, for its leader.
                let lead = self
                    .led
                    .get(&a)
                    .and_then(|l| stands(c, l.front).ok())
                    .map(|(_, at)| (at, crew_at(&self.activities, c, a)));
                let g = self.fixed.get(&carry.ground).map(|(_, _, g, s)| (g, s));
                // #5571: the leader's walk's goal, so the points named leave the way on to it clear.
                let goal = match (self.led.get(&a), way) {
                    (Some(led), Some((from, _, _))) => self
                        .activities
                        .members(a)
                        .and_then(|m| m.first())
                        .and_then(|m| goal_ends(&carry, led, m.body, from)),
                    _ => None,
                };
                let (thing, aside) = match (way, g) {
                    (Some(w), Some((g, s))) => {
                        blocked_by(tr, (g, s), &carry, w, lead.as_ref(), goal)
                    }
                    _ => (None, Vec::new()),
                };
                let more =
                    thing.map_or_else(BTreeMap::new, |t| BTreeMap::from([(6, t.to_value())]));
                match self.broke_off_with(
                    &mut carry,
                    tr,
                    now,
                    None,
                    "souls:carry-blocked",
                    None,
                    more,
                ) {
                    // A crew's part set down is no longer its own (0.135 A2).
                    Ok(()) => {
                        let rest = carry.track.last().map_or(Vec3::ZERO, |s| s.1);
                        self.broke_said
                            .insert(a, blocked_words(&carry, thing, &said, rest, &aside));
                        if carry.lowering() {
                            self.carries.insert(a, carry);
                        }
                        if self.led.contains_key(&a) {
                            self.broke.insert(a, "souls:carry-blocked");
                        }
                        if let Some(s) = self.asm.as_mut() {
                            s.ended(a);
                        }
                    }
                    Err(r) => {
                        eprintln!("worldd: a carry was not set down: {r}");
                        self.unhold(a);
                    }
                }
            }
            // #5658: loads that came to rest outside this loop since the last tick: each said as a landing is.
            for r in std::mem::take(&mut self.rested) {
                self.out.extend(landings(c, &r, now));
            }
            // #5067: each load on its way down, one sample a tick; at its track's end it rests, out of the crew's slot,
            // and the carry is over.
            for a in lower {
                let Some(carry) = self.carries.get_mut(&a) else {
                    continue;
                };
                let h = carry.hoist;
                let mint = &mut self.mint;
                let landed = carry.lower(tr, now, || {
                    mint.mint()
                        .map_err(|e| refusal("id-counter-exhausted", e.to_string()))
                });
                let by = h.and_then(|h| h.by);
                let effects: Vec<Effect> = carry.log.parts.drain(..).flatten().collect();
                let board = carry.board;
                for mut e in effects {
                    if let Some((intent, soul)) = by {
                        e.envelope.cause = Cause::Intent(intent);
                        e.envelope.actor = Actor::Soul(soul);
                    }
                    self.activities.stream.push(e);
                }
                match landed {
                    Ok(false) => {}
                    Ok(true) => {
                        // #5658: a load that came to rest within a body's radius of a Soul's middle is said, never
                        // hidden ([`LANDED_ON`]): who, and how near its outline on the plan.
                        // Every way a load comes down says so the same way ([`Rested`], [`landings`]).
                        if let Some(carry) = self.carries.get(&a) {
                            let how = self.down_how.remove(&a).unwrap_or("souls:set-down");
                            let r = Rested::of(carry, crew_bodies(&self.activities, a), how);
                            self.out.extend(landings(c, &r, now));
                        }
                        self.carries.remove(&a);
                        self.landed.insert(a);
                        self.unhold(a);
                        let Some(h) = h else { continue };
                        self.activities.next = tr.next();
                        let w = match by {
                            Some((intent, soul)) => (now, Actor::Soul(soul), Cause::Intent(intent)),
                            None => (now, Actor::World, Cause::World),
                        };
                        if let Err(r) = self.activities.carry_track(
                            tr,
                            a,
                            board,
                            "souls:released",
                            (h.t0, now),
                            None,
                            w,
                        ) {
                            eprintln!("worldd: a set-down's end was not said: {r}");
                        }
                        let_go(&mut self.activities, tr, a, w);
                    }
                    Err(r) => {
                        // Never stuck: a set-down whose floor is gone (a creator's edit) rests on the carry's own
                        // ground next tick; one that still cannot be written is ended, its load where it is.
                        eprintln!("worldd: a carry's set-down was not written: {r}");
                        let ground = self.carries.get(&a).map(|c| c.ground);
                        match self.carries.get_mut(&a).and_then(|c| c.hoist.as_mut()) {
                            Some(h) if Some(h.rest.0) != ground => {
                                h.rest.0 = ground.unwrap_or(h.rest.0);
                            }
                            _ => {
                                self.carries.remove(&a);
                                self.unhold(a);
                                let_go(
                                    &mut self.activities,
                                    tr,
                                    a,
                                    (now, Actor::World, Cause::World),
                                );
                            }
                        }
                    }
                }
            }
        }
        // #5067 item 3: a carrier held to its reach who moves out of it stops its crew's set-in by name: the put is refused
        // and the part goes back, as a refused seating's does, to where the set-in started; there its carry goes on, or
        // breaks off when its carriers have gone (`Engine::came_back`). The way back only returns the part toward where
        // every carrier who stood could reach it.
        // #5067 item 3: each crew's node on its set-in track or its way back, one sample a tick.
        if let Some(s) = self.asm.as_mut()
            && s.setting_in()
        {
            let tr = tree.get_or_insert_with(|| live.frozen());
            let samples = s.step(tr, now);
            self.send(samples);
        }
        if self.asm.as_ref().is_some_and(|s| s.setting_in()) {
            let tr = tree.get_or_insert_with(|| live.frozen());
            // FOR-FABLE 6: a fed part's walkers set off as its slide starts.
            for (ground, walks) in self.asm.as_mut().map(|s| s.slides(now)).unwrap_or_default() {
                for w in walks {
                    if let Err(r) = c.carry(w.body, walk_track(ground, &w)) {
                        eprintln!("worldd: {} did not walk beside its part: {r}", show(w.body));
                    }
                }
            }
            // E102 (found on #5386): one who let go steps off the part's line before a walker comes near; on a way
            // back, onto it again.
            // Review of the step (#5386, 5): judged again from where the body is, on its ground as it is now. A step
            // off that is no longer clear stops the set-in by name before the walker comes near; a step back that is
            // not clear is left, the part coming back without that carrier's hold (`came_back`).
            for (activity, ground, w, back) in
                self.asm.as_mut().map(|s| s.asides(now)).unwrap_or_default()
            {
                let at = c
                    .body(w.body)
                    .filter(|m| m.pose.frame.slot.is_none() && sim::index::place_of(m).0 == ground)
                    .map(|m| m.pose.position);
                if !at.is_some_and(|at| way_is_ground(c, town, ground, w.body, at, w.to)) {
                    let why = refusal(
                        "part.way-blocked",
                        format!(
                            "{} could not step {} mm off its part's line: no ground there now",
                            show(w.body),
                            crate::assembly::STEP_ASIDE / 1000
                        ),
                    );
                    eprintln!("worldd: {}", why.detail);
                    if !back && let Some(s) = self.asm.as_mut() {
                        s.refuse_set_in(activity, why);
                    }
                    continue;
                }
                if let Err(r) = c.carry_on(w.body, walk_track(ground, &w)) {
                    eprintln!(
                        "worldd: {} did not step off its part's line: {r}",
                        show(w.body)
                    );
                }
            }
            let tracks: Vec<_> = self
                .asm
                .as_ref()
                .map(|s| {
                    s.tracks(now)
                        .into_iter()
                        .map(|t| {
                            (
                                t.activity,
                                t.node,
                                t.holding.to_vec(),
                                t.let_go,
                                t.back,
                                t.by,
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            for (activity, node, holding, let_go, back, by) in tracks {
                // FOR-FABLE 6: a fed part's holds are said without a carrier who has let go, and with it again when
                // the part is back within its reach.
                // Review of #5386: one who let go is said again only where it reaches its hold from where it stands
                // now, and one who has left the crew meanwhile never.
                if let (Some(full), Some(mut said)) =
                    (self.fed_holds.get(&activity), holds_on(tr, activity))
                {
                    let members: Vec<Id> = self
                        .activities
                        .members(activity)
                        .map(|m| m.iter().map(|m| m.body).collect())
                        .unwrap_or_default();
                    let near = self.reaches_of(tr, c, slots, activity, full);
                    let reaches = |body: Id| {
                        near.iter().any(|k| {
                            k.body == body && crate::assembly::out_of_reach(&[*k], node).is_ok()
                        })
                    };
                    let holds = fed_said(full, &said, &let_go, &members, &reaches);
                    let bodies = |h: &[grips::Hold]| h.iter().map(|x| x.body).collect::<Vec<_>>();
                    if bodies(&holds) != bodies(&said.holds) {
                        said.holds = holds;
                        said.since = now;
                        self.activities.next = tr.next();
                        let word = (now, Actor::Soul(by.1), Cause::Intent(by.0));
                        if let Err(r) = self.activities.carry_grips(tr, activity, &said, word) {
                            eprintln!("worldd: the grips of {} were not said: {r}", show(activity));
                        }
                    }
                }
                if back {
                    continue;
                }
                let mut carriers = self.reaches(tr, c, slots, activity);
                carriers.retain(|c| holding.contains(&c.body) && !let_go.contains(&c.body));
                if let Err(why) = crate::assembly::out_of_reach(&carriers, node)
                    && let Some(s) = self.asm.as_mut()
                {
                    s.refuse_set_in(activity, why);
                }
            }
        }
        if let Some(s) = self.asm.as_mut()
            && s.setting_in()
        {
            let tr = tree.get_or_insert_with(|| live.frozen());
            s.due(tr, &self.activities, &mut self.mint, now);
        }
        if let Some(tr) = tree.as_mut() {
            self.stop_refused(tr, now);
            self.came_back(tr, c, now);
        }
        if !self.fed_holds.is_empty() {
            let asm = self.asm.as_ref();
            self.fed_holds
                .retain(|a, _| asm.is_some_and(|s| s.busy(*a)));
        }
        // #5067: those who walked beside a part whose seating was refused walk back beside it, from where each is, while
        // the part is on its way back.
        for (activity, ground, w) in std::mem::take(&mut self.walk_back) {
            if !self.asm.as_ref().is_some_and(|s| s.busy(activity)) {
                continue;
            }
            // From where its body is now, and only over ground it stands on (review of #5206): it may have stepped off
            // its line since its walk ended, or the ground may have been rebuilt since the put. One not standing on the
            // crew's ground, or with no such way back, stays where it stands; its carry breaks off as its part comes
            // back without it (`came_back`).
            let here = c
                .body(w.body)
                .filter(|m| m.pose.frame.slot.is_none() && sim::index::place_of(m).0 == ground)
                .map(|m| m.pose.position);
            if !here.is_some_and(|at| way_is_ground(c, town, ground, w.body, at, w.to)) {
                eprintln!(
                    "worldd: {} stays where it stands: no ground straight back beside its part",
                    show(w.body)
                );
                continue;
            }
            // One still walking on (a set-in stopped mid-track) turns back from where it is. Beside a fed part it goes
            // back at the part's pace, from where it is, over what is left of the slide (review of #5386).
            let mut w = w;
            if let (Some(span), Some(at)) = (
                self.asm.as_ref().and_then(|s| s.slide_back(activity, now)),
                here,
            ) {
                w.speed = crate::assembly::pace(at, w.to, span);
            }
            if let Err(r) = c.carry_on(w.body, walk_track(ground, &w)) {
                eprintln!(
                    "worldd: {} did not walk back beside its part: {r}",
                    show(w.body)
                );
            }
        }
        // #5067, E209: the holders of a part just held standing walk to their stances beside its ends, in its plane, and
        // face it once there.
        if !self.stances.is_empty() || !self.stance_face.is_empty() {
            self.stance_walks(live, c, town);
        }
        // #5067: each part on its way up or down turns as far as its lifter has walked.
        if !self.raising.is_empty() {
            let tr = tree.get_or_insert_with(|| live.frozen());
            self.raise_tick(tr, c, town, now);
        }
        // #5067: while it holds a load, each carrier faces its hold: through the lift, the walk, every stop, the set-in
        // and the way back. Where the crew's node is: its last sample, or where its seating's track has it now.
        let mut nodes: Vec<(Id, (Vec3, replica::pose::Quat))> = self
            .carries
            .iter()
            .filter(|(_, carry)| !carry.lowering())
            .filter_map(|(a, carry)| carry.track.last().map(|(_, p, q)| (*a, (*p, *q))))
            .collect();
        if let Some(asm) = self.asm.as_ref() {
            nodes.extend(asm.tracks(now).into_iter().map(|t| (t.activity, t.node)));
        }
        for (activity, node) in nodes {
            let carriers = self.reaches(live, c, slots, activity);
            face_holds(c, &carriers, node);
        }
        // #5373: a crew's goal is set to `[]` once a part is seated in its slot, or once the load the crew held is
        // set down (it leaves the crew's slot): T3.3.
        let (over, took) = self.goals_over(live);
        for a in over {
            let tr = tree.get_or_insert_with(|| live.frozen());
            // #5412: the crew's load field goes with its goal.
            let mut sets = vec![(sim::activity::carry::F_GOAL, Value::Array(Vec::new()))];
            if named_load(live, a).is_some() {
                sets.push((sim::activity::carry::F_LOAD, Value::Array(Vec::new())));
            }
            if let Err(r) = self.set_goal(tr, now, a, sets) {
                eprintln!("worldd: the goal of {} was not cleared: {r}", show(a));
            }
        }
        // #5412: a crew's load field is cleared once the crew holds anything (its lift or its take): from then its load
        // is the part it holds.
        for a in took.into_iter().filter(|a| named_load(live, *a).is_some()) {
            let tr = tree.get_or_insert_with(|| live.frozen());
            let sets = vec![(sim::activity::carry::F_LOAD, Value::Array(Vec::new()))];
            if let Err(r) = self.set_goal(tr, now, a, sets) {
                eprintln!("worldd: the load of {} was not cleared: {r}", show(a));
            }
        }
        self.ready_tick(live, &mut tree, c, slots, now);
        self.collect(None);
    }

    /// The crews whose goal is over on `live` (#5373): its slot holds a part, or the load the crew held since its goal
    /// was named is no longer in its hands. Each is forgotten here; a crew whose node or goal is gone is too. And
    /// (#5412) the crews that hold a load for the first time since their goal was named.
    fn goals_over(&mut self, live: &Tree) -> (Vec<Id>, Vec<Id>) {
        let (mut over, mut took) = (Vec::new(), Vec::new());
        self.goals.retain(|a, held| {
            let Some((bay, slot)) = goal_of(live, *a) else {
                return false;
            };
            let holds = crate::assembly::in_slot(live, *a, sim::activity::carry::SLOT).is_some();
            let first = holds && !*held;
            *held |= holds;
            let done = crate::assembly::in_slot(live, bay, slot).is_some() || (*held && !holds);
            if done {
                over.push(*a);
            } else if first {
                took.push(*a);
            }
            !done
        });
        (over, took)
    }

    /// The seatings refused at their track's end or at their commit (0.135 A2): each crew's node handed back from its
    /// track to its mover where the track ended, and its carry started again from there, the part still in its slot.
    fn stop_refused(&mut self, tree: &mut Tree, now: Micros) {
        let Some(asm) = self.asm.as_mut() else { return };
        let mut written = std::mem::take(&mut asm.moved);
        for (activity, s) in std::mem::take(&mut asm.stopped) {
            let by = s.by;
            let (walks, walked_on) = (s.walks.clone(), s.ground);
            match asm.stop(tree, now, activity, s) {
                Ok(effects) => {
                    written.push((by, effects));
                    // #5067: its holds on the way back, until it gets there.
                    let until = asm
                        .tracks(now)
                        .into_iter()
                        .find(|t| t.activity == activity)
                        .map(|t| t.until);
                    // Those who walked beside the part walk back beside it.
                    self.walk_back.retain(|(a, _, _)| *a != activity);
                    // A fed part's walkers are back when its slide is, before it is lowered.
                    let span = asm
                        .slide_back(activity, now)
                        .unwrap_or(until.map_or(0, |u| u - now));
                    let ground = walked_on;
                    self.walk_back
                        .extend(walks.iter().map(|w| (activity, ground, w.back(span))));
                    let word = (now, Actor::Soul(by.1), Cause::Intent(by.0));
                    if let Err(r) = regrip(
                        &mut self.activities,
                        tree,
                        activity,
                        grips::RETURN,
                        until,
                        word,
                    ) {
                        eprintln!("worldd: the grips of {} were not said: {r}", show(activity));
                    }
                }
                Err(r) => eprintln!(
                    "worldd: a refused seating was not stopped: {}: {r}",
                    show(activity)
                ),
            }
        }
        self.send(written);
        self.collect(None);
    }

    fn send(&mut self, written: Vec<((Id, Id), Vec<Effect>)>) {
        for ((intent, soul), effects) in written {
            for mut e in effects {
                e.envelope.cause = Cause::Intent(intent);
                e.envelope.actor = Actor::Soul(soul);
                self.out.push(e);
            }
        }
    }

    /// The crews' nodes back where their refused set-in started (0.135 A2): each crew's carry starts again there when
    /// its carriers' middle is still within [`BACK_SLACK`] of it; else (they walked off meanwhile) it breaks off there
    /// and the part is set down where it is (C3), never pulled to where they went.
    fn came_back(&mut self, tree: &mut Tree, c: &Controller, now: Micros) {
        let Some(asm) = self.asm.as_mut() else { return };
        let back = asm.returned(tree, now);
        for (activity, s, effects) in back {
            self.send(vec![(s.by, effects)]);
            let Some(audience) = tree
                .handle(activity)
                .and_then(|h| tree.node(h))
                .map(|n| n.audience())
            else {
                continue;
            };
            let mut carry = Carry::new(
                activity,
                s.part,
                s.ground,
                audience,
                self.header.clone(),
                self.rules.clone(),
            );
            carry.track.push((now, s.start.0, s.start.1));
            carry.span = s.span;
            // Its side carriers keep their places, as they kept their grips (#5067).
            carry.sides = self.set_sides.remove(&activity).unwrap_or_default();
            if let Some(l) = self.held_load(tree, s.part) {
                carry.load = l;
            }
            let middle = match self.activities.members(activity) {
                Some([f, k, ..]) => match (stands(c, f.body), stands(c, k.body)) {
                    (Ok((_, f)), Ok((_, k))) => Some([(f.x + k.x) / 2, (f.z + k.z) / 2]),
                    _ => None,
                },
                _ => None,
            };
            let near =
                middle.is_some_and(|m| apart(Vec3::new(m[0], 0, m[1]), s.start.0) <= BACK_SLACK);
            if near {
                self.carries.insert(activity, carry);
                let word = (now, Actor::Soul(s.by.1), Cause::Intent(s.by.0));
                if let Err(r) = regrip(
                    &mut self.activities,
                    tree,
                    activity,
                    grips::CARRY,
                    None,
                    word,
                ) {
                    eprintln!("worldd: the grips of {} were not said: {r}", show(activity));
                }
                continue;
            }
            match self.broke_off(
                &mut carry,
                tree,
                now,
                None,
                "souls:carriers-apart",
                Some(s.by),
            ) {
                Ok(()) => {
                    if carry.lowering() {
                        self.carries.insert(activity, carry);
                    }
                    if let Some(asm) = self.asm.as_mut() {
                        asm.ended(activity);
                    }
                }
                Err(r) => {
                    eprintln!("worldd: a crew's part was not set down: {r}");
                    self.unhold(activity);
                }
            }
        }
    }

    /// Body `body` leaves the world (C3's retire, at `now`, for `intent` of `soul`): it leaves every activity it is a
    /// member of, as a leave (a carry it was in breaks off, `souls:partner-left`, its part set down where it is), so its
    /// partners are free to lay a part down, take it over or leave. The entries, to be written before the body goes.
    pub fn retiring(
        &mut self,
        live: &Tree,
        c: &mut Controller,
        body: Id,
        intent: Id,
        soul: Id,
        now: Micros,
    ) -> Vec<Effect> {
        let mut tree = live.frozen();
        let ask = Ask {
            soul,
            intent,
            at: now,
        };
        for activity in self.activities.ids() {
            let member = self
                .activities
                .members(activity)
                .is_some_and(|m| m.iter().any(|m| m.body == body));
            if !member {
                continue;
            }
            if let Err(r) = self.carrier_leaves(&mut tree, activity, body, now, (intent, soul)) {
                eprintln!("worldd: a carry was not set down at a retire: {r}");
            }
            self.activities.next = tree.next();
            let left = self.activities.leave(
                &mut tree,
                c,
                &mut self.moves,
                &mut self.due,
                &mut self.mint,
                ask,
                body,
                activity,
            );
            // The last holder of a part B18 would leave hanging: the part is set down as its retire's first step
            // (laid beside its bay, or where it stands), each part that hangs by it laid down before it, all checked by
            // B18 together; when that cannot be done whole, the structure is kept as it stands, its hold left for
            // another crew to take over. Named in the retire's entries; B18 is never broken by a Soul going.
            if left.as_ref().is_err_and(|r| r.name == "support.none")
                && let Some(part) = tree
                    .handle(activity)
                    .and_then(|h| tree.node(h))
                    .and_then(|n| n.parent())
            {
                match self.holder_left(&mut tree, c, body, activity, part, now, (intent, soul)) {
                    Ok(()) => continue,
                    Err(r) => eprintln!("worldd: a retiring holder's hold was not kept: {r}"),
                }
            }
            // One of a crew whose other holders do not hold the part up alone (`support.holders`, N4): it leaves the
            // crew at once, the member list and the tree agreeing, and the part is laid down beside its bay by the
            // rest, as a lone holder lays it ([`Engine::holder_retired`]).
            if left.as_ref().is_err_and(|r| r.name == "support.holders")
                && let Some(part) = tree
                    .handle(activity)
                    .and_then(|h| tree.node(h))
                    .and_then(|n| n.parent())
            {
                match self.holder_retired(&mut tree, c, ask, body, activity, part, now) {
                    Ok(()) => continue,
                    Err(r) => eprintln!("worldd: a retiring holder did not leave its crew: {r}"),
                }
            }
            if let Err(r) = left {
                eprintln!(
                    "worldd: {} did not leave {} as it retired: {r}",
                    show(body),
                    show(activity)
                );
            }
            if self.activities.members(activity).is_none() {
                self.raising.remove(&activity);
                if let Some(s) = self.asm.as_mut() {
                    s.ended(activity);
                }
            }
        }
        self.activities
            .stream
            .drain(..)
            .map(|mut e| {
                e.envelope.cause = Cause::Intent(intent);
                e.envelope.actor = Actor::Soul(soul);
                e
            })
            .collect()
    }

    /// Crew `activity`, holding its part with no carry, loses `body`'s hold (#5067): its side place and its grip.
    fn drop_grip(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        body: Id,
        now: Micros,
        word: (Micros, Actor, Cause),
    ) {
        if let Some(s) = self.set_sides.get_mut(&activity) {
            s.retain(|(b, _)| *b != body);
        }
        if let Some(mut h) = holds_on(tree, activity)
            && h.phase != grips::RELEASED
            && h.holds.iter().any(|x| x.body == body)
        {
            h.holds.retain(|x| x.body != body);
            h.since = now;
            self.activities.next = tree.next();
            if let Err(r) = self.activities.carry_grips(tree, activity, &h, word) {
                eprintln!("worldd: the grips of {} were not said: {r}", show(activity));
            }
        }
    }

    /// #5378 (T8 of #5269): each of `souls` (a Soul, and since when its client has been away, at least
    /// [`replica::activity::GONE_AFTER`] before `now`) leaves each activity its body is a member of, all on one copy
    /// of the tree, as its own leave would (a carry it is in breaks off, its load set down where it is, as today), and
    /// the rest are told (`souls:member-gone`). A membership change only: the world never moves the body or acts for
    /// it. Where letting go would drop a part the crew holds up and others hold it too (B18's `support.holders`), its
    /// share of the hold is kept on the crew's node ([`sim::structure::F_KEPT`]) and it leaves; where it is the part's
    /// only holder (`support.none`) it stays holding until its crew changes ([`Engine::kept_changed`]). Either way the
    /// world says the hold is kept and names the Soul missing (`souls:hold-kept`, once). The entries are the world's,
    /// in [`Engine::out`]. Returns the Souls to ask again shortly: a part of theirs was on its way up or down, or a
    /// leave was refused for another reason.
    pub fn gone(
        &mut self,
        live: &Tree,
        c: &mut Controller,
        souls: &[(Id, Micros)],
        now: Micros,
    ) -> Vec<Id> {
        let first = self.out.len();
        let mut tree = live.frozen();
        let later = souls
            .iter()
            .filter(|(soul, since)| !self.gone_one(&mut tree, c, *soul, *since, now))
            .map(|(soul, _)| *soul)
            .collect();
        self.collect(None);
        for e in &mut self.out[first..] {
            e.envelope.cause = Cause::World;
            e.envelope.actor = Actor::World;
        }
        later
    }

    /// The Souls kept holding a part alone ([`Engine::gone`]) whose crew's members changed since (another holder
    /// joined, or one left), with since when each has been away: to be asked again. Kept holds whose crew ended are
    /// forgotten.
    pub fn kept_changed(&mut self) -> Vec<(Id, Micros)> {
        let acts = &self.activities;
        self.kept_named
            .retain(|(a, _), _| acts.members(*a).is_some());
        let mut out = Vec::new();
        for ((a, soul), (since, n)) in &mut self.kept_named {
            let now = acts.members(*a).map_or(0, <[_]>::len);
            if now != *n {
                *n = now;
                out.push((*soul, *since));
            }
        }
        out.sort();
        out.dedup();
        out
    }

    /// Forgets the kept holds of the Souls `away` no longer says have been away since then (their clients came back).
    pub fn kept_retain(&mut self, away: impl Fn(Id) -> Option<Micros>) {
        self.kept_named
            .retain(|(_, soul), (since, _)| away(*soul) == Some(*since));
    }

    /// [`Engine::gone`] for one Soul, on `tree`: whether it is done with (it left, or stays holding a part alone).
    fn gone_one(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        soul: Id,
        since: Micros,
        now: Micros,
    ) -> bool {
        let world = (now, Actor::World, Cause::World);
        let mut done = true;
        for activity in self.activities.ids() {
            let Some(m) = self
                .activities
                .members(activity)
                .and_then(|ms| ms.iter().find(|m| m.soul == soul))
                .cloned()
            else {
                continue;
            };
            let Some((audience, part)) = tree
                .handle(activity)
                .and_then(|h| tree.node(h))
                .map(|n| (n.audience(), n.parent()))
            else {
                continue;
            };
            let ask = Ask {
                soul,
                intent: m.intent,
                at: now,
            };
            // A carry breaks off as at its own leave; a part on its way up or down is asked again later. A crew holding
            // its part with no carry loses the hold only once the leave is taken (below): one left holding keeps it.
            let carried = self.carries.contains_key(&activity)
                || self.raising.contains_key(&activity)
                || self.raise_parked(activity);
            if carried
                && let Err(r) = self.carrier_leaves(tree, activity, m.body, now, (m.intent, soul))
            {
                eprintln!(
                    "worldd: gone {} not let go of {}: {r}",
                    show(soul),
                    show(activity)
                );
                done = false;
                continue;
            }
            self.activities.next = tree.next();
            let mut left = self.activities.leave(
                tree,
                c,
                &mut self.moves,
                &mut self.due,
                &mut self.mint,
                ask,
                m.body,
                activity,
            );
            let mut kept = false;
            if left.as_ref().is_err_and(|r| r.name == "support.holders") {
                // Its share of the hold stays on the crew's node, so the rest hold the part as B18 had it.
                let share = kept_of(tree, activity) + 1;
                let saved = (
                    tree.frozen(),
                    self.activities.stream.len(),
                    self.activities.next,
                );
                let again = self
                    .mark(tree, now, activity, audience, share)
                    .and_then(|()| {
                        self.activities.next = tree.next();
                        self.activities.leave(
                            tree,
                            c,
                            &mut self.moves,
                            &mut self.due,
                            &mut self.mint,
                            ask,
                            m.body,
                            activity,
                        )
                    });
                left = match again {
                    Ok(at) => {
                        kept = true;
                        Ok(at)
                    }
                    // Letting go would drop it even with its share kept (it was the last but the kept shares): its
                    // share is not written, and it stays holding.
                    Err(r) => {
                        (*tree, self.activities.next) = (saved.0, saved.2);
                        self.activities.stream.truncate(saved.1);
                        Err(match r.name {
                            "support.none" | "support.holders" => refusal("support.none", r.detail),
                            _ => r,
                        })
                    }
                };
            }
            let said = match left {
                Ok(_) => {
                    self.kept_named.remove(&(activity, soul));
                    if !carried {
                        self.drop_grip(tree, activity, m.body, now, world);
                    }
                    self.activities.next = tree.next();
                    self.activities
                        .member_gone(tree, activity, audience, m.body, soul, since, world)
                }
                // The part's only holder: it keeps holding (letting go would drop it), named once.
                Err(r) if r.name == "support.none" => {
                    let n = self.activities.members(activity).map_or(0, <[_]>::len);
                    kept = self
                        .kept_named
                        .insert((activity, soul), (since, n))
                        .is_none();
                    Ok(())
                }
                Err(r) => {
                    done = false;
                    Err(r)
                }
            };
            if let Err(r) = said {
                eprintln!(
                    "worldd: gone {} did not leave {}: {r}",
                    show(soul),
                    show(activity)
                );
            }
            if let (true, Some(part)) = (kept, part) {
                self.activities.next = tree.next();
                if let Err(r) = self
                    .activities
                    .hold_kept_missing(tree, activity, part, soul, world)
                {
                    eprintln!("worldd: a kept hold was not named: {r}");
                }
            }
            if self.activities.members(activity).is_none() {
                self.raising.remove(&activity);
                self.kept_named.retain(|(a, _), _| *a != activity);
                if let Some(s) = self.asm.as_mut() {
                    s.ended(activity);
                }
            }
        }
        done
    }

    /// Holder `body` of crew `activity` leaves the world while the rest of the crew do not hold `part` up alone (N4,
    /// the coordinator's decision of 28 Nov): its share of the hold is kept on the crew's node at once
    /// ([`sim::structure::F_KEPT`], one more), so the bay stays as B18 has it, and it leaves the crew, its membership
    /// link with it: no hold lives only in the engine's member list. Then the first holder left lays the part down beside
    /// its bay ([`Engine::lay_down`], a lone holder's lay-down, through the walkers' maps), its entries caused by the
    /// retire and acted by the retiring Soul. When it cannot be laid down (another part hangs by it, no side has room),
    /// the rest hold it on with the kept share, and another Soul may join them (`souls:hold-kept`).
    #[allow(clippy::too_many_arguments)]
    fn holder_retired(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        ask: Ask,
        body: Id,
        activity: Id,
        part: Id,
        now: Micros,
    ) -> R<()> {
        let audience = tree
            .handle(activity)
            .and_then(|h| tree.node(h))
            .map(|n| n.audience())
            .ok_or_else(|| refusal("activity-missing", show(activity)))?;
        let kept = kept_of(tree, activity);
        self.mark(tree, now, activity, audience, kept + 1)?;
        self.activities.next = tree.next();
        self.activities.leave(
            tree,
            c,
            &mut self.moves,
            &mut self.due,
            &mut self.mint,
            ask,
            body,
            activity,
        )?;
        let by = (ask.intent, ask.soul);
        let rest = self
            .activities
            .members(activity)
            .and_then(|m| m.iter().find(|m| c.body(m.body).is_some()).map(|m| m.body));
        let laid = match rest {
            Some(holder) => self.lay_down(tree, c, by, activity, holder, part, now),
            None => Err(refusal("crew.size", show(activity))),
        };
        // In the same commit as the lay-down: the world's word of it, its reason the retire (acted by the retiring
        // Soul), and the kept share given back, so the crew counts only who holds it (#5313 review).
        if laid.is_ok() {
            // Written on the same tree as the lay-down's own entries (`Engine::lay_down`), after them.
            let n = self.activities.stream.len();
            self.activities.next = tree.next();
            self.activities.carry_set_down(
                tree,
                activity,
                part,
                "souls:holder-retired",
                (now, Actor::Soul(by.1), Cause::Intent(by.0)),
            )?;
            let mut more: Vec<Effect> = self.activities.stream.drain(n..).collect();
            self.mark(tree, now, activity, audience, kept)?;
            more.extend(self.activities.stream.drain(n..));
            for e in &mut more {
                e.envelope.cause = Cause::Intent(by.0);
                e.envelope.actor = Actor::Soul(by.1);
            }
            if let Some(r) = self.asm.as_mut().and_then(|a| a.ready.last_mut()) {
                r.effects.extend(more);
            }
        }
        if let Err(r) = laid {
            eprintln!(
                "worldd: {} not laid down at its holder's retire: {r}; held on by the rest",
                show(part)
            );
            self.kept_word(tree, activity, part, now, by)?;
        }
        Ok(())
    }

    /// The last holder `body` of crew `activity` leaves the world while it holds `part` in its bay (0.135 A2), for
    /// `by` (intent, Soul) at `now`. Its hold is kept at once: it keeps counting, for B18, the holders it has now
    /// ([`sim::structure::F_KEPT`]), so the bay stays as B18 had it once the body (and its membership link) is gone.
    /// When the structure can be set down ([`Engine::retire_plan`]), that set-down waits in `Assembly::ready` to be
    /// written as an unseat is, through the walkers' maps and G2 (`crate::answers`), the kept hold's node removed in
    /// the same part; refused there, or with no plan, the hold stays kept (`souls:holder-left-structure-kept`) until
    /// another crew holds, takes or unseats the part ([`Engine::unkeep`]).
    #[allow(clippy::too_many_arguments)]
    fn holder_left(
        &mut self,
        tree: &mut Tree,
        c: &Controller,
        body: Id,
        activity: Id,
        part: Id,
        now: Micros,
        by: (Id, Id),
    ) -> R<()> {
        let crew_audience = tree
            .handle(activity)
            .and_then(|h| tree.node(h))
            .map(|n| n.audience())
            .ok_or_else(|| refusal("activity-missing", show(activity)))?;
        let plan = self
            .retire_plan(tree, c, body, activity, part, crew_audience, now, by)
            .unwrap_or_else(|r| {
                eprintln!("worldd: a retiring holder's part has no set-down: {r}");
                None
            });
        // Its members' links and the share already kept for those who retired before it (#5313 review).
        let holding = tree
            .handle(activity)
            .and_then(|h| tree.links_of(h))
            .unwrap_or(&[])
            .iter()
            .filter(|e| tree.ty(e).as_str() == replica::activity::MEMBER)
            .count()
            .max(1) as u64
            + kept_of(tree, activity);
        self.mark(tree, now, activity, crew_audience, holding)?;
        match (plan, self.asm.as_mut()) {
            (Some(effects), Some(asm)) => asm.ready.push(crate::assembly::Ready {
                intent: by.0,
                soul: by.1,
                activity,
                step: crate::assembly::Step::Retired,
                effects,
            }),
            _ => self.kept_word(tree, activity, part, now, by)?,
        }
        Ok(())
    }

    /// The world's word that kept hold `activity` on `part` stays (`souls:hold-kept`,
    /// `souls:holder-left-structure-kept`), for `by` at `now`.
    fn kept_word(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        part: Id,
        now: Micros,
        by: (Id, Id),
    ) -> R<()> {
        self.activities.next = tree.next();
        self.activities.hold_kept(
            tree,
            activity,
            part,
            "souls:holder-left-structure-kept",
            (now, Actor::Soul(by.1), Cause::Intent(by.0)),
        )
    }

    /// How a retiring last holder's structure is set down (0.135 A2): each part joined to `part` in the bay (it would
    /// hang by it) laid down first as a lone holder's lay-down lays a part ([`Engine::lay_place`], with no reach), then
    /// `part` itself ([`Engine::holder_rest`]), the set-down named (`souls:carry-set-down`), and the crew's node
    /// removed: one part's entries, caused by `by`. B18 judges all of it together against the tree as it was. `None`
    /// when a part has no room or B18 refuses.
    #[allow(clippy::too_many_arguments)]
    fn retire_plan(
        &mut self,
        tree: &Tree,
        c: &Controller,
        body: Id,
        activity: Id,
        part: Id,
        crew_audience: replica::world_model::Audience,
        now: Micros,
        by: (Id, Id),
    ) -> R<Option<Vec<Effect>>> {
        let audience =
            |t: &Tree, id: Id| t.handle(id).and_then(|h| t.node(h)).map(|n| n.audience());
        let ground = stands(c, body)?.0;
        let mut scratch = tree.frozen();
        let mut laid: Vec<Effect> = Vec::new();
        let mut room = true;
        for hanging in self.joined_in_bay(tree, part) {
            let skip = self.joined_in_bay(&scratch, hanging);
            let Some(a) = audience(&scratch, hanging) else {
                room = false;
                break;
            };
            let Ok((_, place, yaw, load)) =
                self.lay_place(&scratch, c, body, hanging, false, &skip)
            else {
                room = false;
                break;
            };
            let mut carry = Carry::new(
                hanging,
                hanging,
                ground,
                a,
                self.header.clone(),
                self.rules.clone(),
            );
            // Its joints undone, each by the node that owns the link, then the part laid down.
            let unlinks = self.joints_of(&scratch, hanging, a);
            if !unlinks.is_empty() {
                carry.log.next = scratch.next();
                carry.log.write(&mut scratch, now, unlinks)?;
            }
            carry.load = load;
            carry.track.push((now, place, yaw));
            let transfer = self
                .mint
                .mint()
                .map_err(|e| refusal("id-counter-exhausted", e.to_string()))?;
            carry.set_down_here(&mut scratch, now, ground, None, transfer)?;
            laid.extend(carry.log.parts.drain(..).flatten());
        }
        let rest = match room {
            true => self.holder_rest(&scratch, c, body, part, ground),
            false => None,
        };
        let (header, rules) = (self.header.clone(), self.rules.clone());
        let held = |load: Load, place: Vec3, yaw: replica::pose::Quat| {
            let mut carry = Carry::new(
                activity,
                part,
                ground,
                crew_audience,
                header.clone(),
                rules.clone(),
            );
            carry.load = load;
            carry.track.push((now, place, yaw));
            carry
        };
        // B18 on the whole set-down, as the tree was.
        let whole = match (&rest, self.asm.as_ref()) {
            (None, _) => false,
            (Some(_), None) => true,
            (Some((load, place, yaw, _)), Some(asm)) => {
                let mut probe = held(*load, *place, *yaw);
                let mut t = scratch.frozen();
                let transfer = self
                    .mint
                    .mint()
                    .map_err(|e| refusal("id-counter-exhausted", e.to_string()))?;
                probe.set_down_here(&mut t, now, ground, None, transfer)?;
                let mut all = laid.clone();
                all.extend(probe.log.parts.drain(..).flatten());
                asm.structure().check(tree, &all).is_ok()
            }
        };
        let Some((load, place, yaw, why)) = rest.filter(|_| whole) else {
            return Ok(None);
        };
        let mut effects = laid;
        let mut carry = held(load, place, yaw);
        let transfer = self
            .mint
            .mint()
            .map_err(|e| refusal("id-counter-exhausted", e.to_string()))?;
        carry.set_down_here(&mut scratch, now, ground, None, transfer)?;
        effects.extend(carry.log.parts.drain(..).flatten());
        self.activities.next = scratch.next();
        let n = self.activities.stream.len();
        self.activities.carry_set_down(
            &mut scratch,
            activity,
            part,
            why,
            (now, Actor::Soul(by.1), Cause::Intent(by.0)),
        )?;
        effects.extend(self.activities.stream.drain(n..));
        {
            use replica::effects::{Body, Change, ChangeRec, Rest};
            let mut log = sim::slots::hands::Log::new(
                self.header.clone(),
                self.rules.clone(),
                scratch.next(),
            );
            log.write(
                &mut scratch,
                now,
                vec![(
                    activity,
                    crew_audience,
                    Body::Changes(vec![ChangeRec {
                        change: Change::Remove { node: activity },
                        rest: Rest::new(),
                    }]),
                )],
            )?;
            effects.extend(log.parts.drain(..).flatten());
        }
        // #5374: the bay's waits, in the same part.
        let bay = tree
            .handle(part)
            .and_then(|h| tree.node(h))
            .and_then(|n| n.parent());
        if let Some(asm) = self.asm.as_ref() {
            effects.extend(asm.waits_written(&mut scratch, now, bay));
        }
        for e in &mut effects {
            e.envelope.cause = Cause::Intent(by.0);
            e.envelope.actor = Actor::Soul(by.1);
        }
        Ok(Some(effects))
    }

    /// Sets crew `activity`'s kept holders ([`sim::structure::F_KEPT`]) to `holding` on `tree`, its entry added to the
    /// activities' entries.
    fn mark(
        &mut self,
        tree: &mut Tree,
        now: Micros,
        activity: Id,
        audience: replica::world_model::Audience,
        holding: u64,
    ) -> R<()> {
        use replica::effects::{Body, Change, ChangeRec, Rest};
        let mut log =
            sim::slots::hands::Log::new(self.header.clone(), self.rules.clone(), tree.next());
        let set = Change::Set {
            node: activity,
            field: sim::structure::F_KEPT,
            to: Value::Uint(holding),
            by: None,
        };
        log.write(
            tree,
            now,
            vec![(
                activity,
                audience,
                Body::Changes(vec![ChangeRec {
                    change: set,
                    rest: Rest::new(),
                }]),
            )],
        )?;
        self.activities.stream.extend(log.parts.drain(..).flatten());
        self.activities.next = tree.next();
        Ok(())
    }

    /// The lift's own checks (0.135 C2 to C5, #5067), written nothing: crew `activity`'s `crew` carriers, its front and
    /// back where they stand and its sides at `sides`, lifting `board` off `ground`. The load as it will be carried
    /// (turned round when the front stands at its − end), where it lay, and each carrier's hold to face; or the lift's
    /// refusal. #5412: a crew's `ready` is judged by these ([`Engine::ready_check`]).
    #[allow(clippy::type_complexity, clippy::too_many_arguments)]
    fn lift_check(
        &self,
        tree: &Tree,
        slots: &Slots,
        ground: Id,
        ((front, f), (back, k)): ((Id, Vec3), (Id, Vec3)),
        sides: &[(Id, Vec3)],
        crew: usize,
        board: Id,
    ) -> R<(
        Load,
        (Vec3, replica::pose::Quat),
        Option<(Vec<crate::assembly::Carrier>, (Vec3, replica::pose::Quat))>,
    )> {
        // 0.135 C2: a load whose kind has an entry is checked as it states, before anything is written.
        let node = tree
            .handle(board)
            .and_then(|h| tree.node(h))
            .ok_or_else(|| refusal("lift-needs-a-thing", show(board)))?;
        // 0.135 C4: only a load, a kind whose entry states its grips and crew, is carried.
        let mut load = *self.loads.get(plain(node.kind().as_str())).ok_or_else(|| {
            refusal(
                "lift-not-a-load",
                format!("{} ({})", show(board), plain(node.kind().as_str())),
            )
        })?;
        let pose = |e| refusal("carry-pose", format!("{e:?}"));
        // Its middle, wherever its origin is (a laid-flat upright's is at its end).
        let (middle, axis, lay) = match (node.parent(), node.place()) {
            (Some(p), Some(at)) if p == ground => {
                let m = at.orientation.rotate(load.middle).map_err(pose)?;
                let middle = Vec3::new(at.position.x + m.x, 0, at.position.z + m.z);
                (
                    middle,
                    load.lies_along(at.orientation)?,
                    (at.position, at.orientation),
                )
            }
            _ => {
                return Err(refusal(
                    "carry-grip-out-of-reach",
                    format!("{} is not on the floor its carriers stand on", show(board)),
                ));
            }
        };
        // Its grips along its own long axis; the front at its − end lifts it the other way round.
        let axis = match axis {
            Some(v)
                if i128::from(v[0]) * i128::from(f.x - k.x)
                    + i128::from(v[1]) * i128::from(f.z - k.z)
                    < 0 =>
            {
                load = load.reversed()?;
                Some([-v[0], -v[1]])
            }
            v => v,
        };
        let xz = |v: Vec3| [v.x, v.z];
        // E202: a refusal names the grip by its point name and where to stand for it.
        let names = self
            .grips
            .get(plain(node.kind().as_str()))
            .map_or(&[][..], |g| &g[..]);
        load.check_lift(crew, xz(f), xz(k), xz(middle), axis, names)?;
        let on_plan: Vec<(Id, [i64; 2])> = sides.iter().map(|(b, at)| (*b, xz(*at))).collect();
        load.check_sides(crew, xz(f), xz(k), xz(middle), axis, &on_plan, names)?;
        let mut facing = None;
        // #5067: and each carrier within reach of the hold it will be said to have, the load lifted between
        // its front and its back: the lift admits no carrier a seating would then find out of reach.
        if let Some(grips) = self.grips.get(plain(node.kind().as_str())) {
            let stood = |body: Id, feet: Vec3| crate::assembly::Stood {
                body,
                feet,
                reach: slots.reach_of(body),
            };
            let beside: Vec<_> = sides.iter().map(|(b, at)| stood(*b, *at)).collect();
            let lifted = crate::assembly::Crew {
                grips,
                load: &load,
                front: stood(front, f),
                back: stood(back, k),
                sides: &beside,
            };
            let holding = lifted.carriers(load.held()?)?;
            // E210: at the load's own height, its grips where a standing body holds it.
            let node = Carry::pose_at(f, k, load.carried)?;
            lifted
                .reach(load.held()?, node, xz(middle), axis)
                .map_err(|r| refusal("carry-grip-out-of-reach", r.detail))?;
            crate::assembly::out_of_reach(&holding, node)
                .map_err(|r| refusal("carry-grip-out-of-reach", r.detail))?;
            facing = Some((holding, node));
        }
        Ok((load, lay, facing))
    }

    /// The part or load crew `activity` was opened on (#5373, #5412): its node's parent, when that is a part or a load.
    fn opened_on(&self, tree: &Tree, activity: Id) -> Option<Id> {
        let p = tree.handle(activity).and_then(|h| tree.node(h))?.parent()?;
        let kind = tree
            .handle(p)
            .and_then(|h| tree.node(h))?
            .kind()
            .as_str()
            .to_owned();
        let part = self.asm.as_ref().is_some_and(|s| s.is_part(&kind));
        (part || self.loads.contains_key(plain(&kind))).then_some(p)
    }

    /// Whether activity `a` on `tree` is a crew: its kind has the slot a load rides in, for a thing (0.135 C4).
    fn is_crew(&self, tree: &Tree, a: Id) -> bool {
        tree.handle(a)
            .and_then(|h| tree.node(h))
            .and_then(|n| self.rules.kinds.get(n.kind().as_str()))
            .is_some_and(|k| {
                k.owner == "activity"
                    && k.slots
                        .get(&sim::activity::carry::SLOT)
                        .is_some_and(|s| s.contains("thing"))
            })
    }

    /// Whether crew `activity` is ready (#5412, T3b.2), written nothing: every place its load needs is held and each
    /// holder stands where the load's next step takes it from, judged by that step's own checks against the crew's
    /// load: the part it holds, else the load it was opened on ([`Engine::opened_on`]), else its load field
    /// ([`named_load`]). A crew that holds or is taking its load already, is setting it in, or knows no load, is not
    /// ready, nor is one not started (the lift and the take both ask for that). The step is `part:take` for a part,
    /// judged by the take's checks (its crew's size, then [`crate::assembly::Assembly::take_check`]; a part seated in
    /// a bay is never ready, its unseat being judged by the structure rule at its commit), and `carry:lift` for any
    /// other load ([`Engine::lift_check`]). → the load and its step, or the refusal that step would get now.
    fn ready_check(
        &self,
        tree: &Tree,
        c: &Controller,
        slots: &Slots,
        activity: Id,
    ) -> R<(Id, &'static str)> {
        let holds = crate::assembly::in_slot(tree, activity, sim::activity::carry::SLOT);
        if holds.is_some()
            || self.carries.contains_key(&activity)
            || self.taking.contains_key(&activity)
            || self.asm.as_ref().is_some_and(|s| s.busy(activity))
        {
            return Err(refusal("carry-lifted", show(activity)));
        }
        let load = self
            .opened_on(tree, activity)
            .or_else(|| named_load(tree, activity))
            .ok_or_else(|| refusal("crew.no-load", show(activity)))?;
        let members = self
            .activities
            .members(activity)
            .ok_or_else(|| refusal("activity-missing", show(activity)))?;
        let (front, back) = match members {
            [f, b, ..] => (f.body, b.body),
            _ => return Err(refusal("carry-needs-two", show(activity))),
        };
        // Both steps ask for a started crew: the lift itself, the take at its commit (`Seating::take`'s crew check).
        if !self.activities.started(activity) {
            return Err(refusal("activity-not-started", show(activity)));
        }
        let ((ground, f), (_, k)) = (stands(c, front)?, stands(c, back)?);
        let sides = members[2..]
            .iter()
            .map(|m| stands(c, m.body).map(|(_, at)| (m.body, at)))
            .collect::<R<Vec<_>>>()?;
        let kind = tree
            .handle(load)
            .and_then(|h| tree.node(h))
            .map(|n| plain(n.kind().as_str()).to_owned())
            .ok_or_else(|| refusal("crew.no-load", show(load)))?;
        let Some(asm) = self.asm.as_ref().filter(|s| s.is_part(&kind)) else {
            self.lift_check(
                tree,
                slots,
                ground,
                ((front, f), (back, k)),
                &sides,
                members.len(),
                load,
            )?;
            return Ok((load, "carry:lift"));
        };
        // The take's own: as many as carry it and no more than its grips take (0.135 C5, C6), then the assembly's.
        if let Some(l) = self.loads.get(&kind) {
            let n = members.len();
            if (n as u64) < l.crew {
                return Err(refusal(
                    "carry-crew-too-small",
                    format!("{n}; it takes {}", l.crew),
                ));
            }
            if n > l.most() {
                return Err(refusal(
                    "carry-crew-too-large",
                    format!("{n}; its grips take {}", l.most()),
                ));
            }
        }
        let stood = |body: Id, feet: Vec3| crate::assembly::Stood {
            body,
            feet,
            reach: slots.reach_of(body),
        };
        let beside: Vec<_> = sides.iter().map(|(b, at)| stood(*b, *at)).collect();
        let crew = match (self.grips.get(&kind), self.loads.get(&kind)) {
            (Some(grips), Some(l)) => Some(crate::assembly::Crew {
                grips,
                load: l,
                front: stood(front, f),
                back: stood(back, k),
                sides: &beside,
            }),
            _ => None,
        };
        // A part seated in a bay is never said ready (#5412 review): its unseat is judged at its commit by the
        // structure rule (B18, `Seating::write`), which this check does not run; `take_check` refuses it
        // `part.seated`.
        asm.take_check(
            tree,
            &self.activities,
            activity,
            load,
            (f, k),
            ground,
            false,
            slots.reach_of(front).min(slots.reach_of(back)),
            crew.as_ref(),
        )?;
        Ok((load, "part:take"))
    }

    /// #5412 (T3b.2): each crew that has become ready ([`Engine::ready_check`]) says so once, the world's word
    /// `souls:activity-ready`, `{1: activity, 2: load, 3: the step it is ready for}`, to its members wherever they
    /// stand; it says it again only once it has stopped being ready and is ready again.
    fn ready_tick(
        &mut self,
        live: &Tree,
        tree: &mut Option<Tree>,
        c: &Controller,
        slots: &Slots,
        now: Micros,
    ) {
        let crews: Vec<Id> = self
            .activities
            .ids()
            .into_iter()
            .filter(|a| self.is_crew(live, *a))
            .collect();
        self.ready.retain(|a| crews.contains(a));
        for a in crews {
            let Ok((load, step)) = self.ready_check(live, c, slots, a) else {
                self.ready.remove(&a);
                continue;
            };
            if self.ready.contains(&a) {
                continue;
            }
            let tr = tree.get_or_insert_with(|| live.frozen());
            self.activities.next = tr.next();
            let by = (now, Actor::World, Cause::World);
            // Kept as said only once written: a word not written is tried again at the next tick.
            match self
                .activities
                .load_word(tr, a, load, "souls:activity-ready", step, by)
            {
                Ok(()) => {
                    self.ready.insert(a);
                }
                Err(r) => eprintln!("worldd: {} did not say it is ready: {r}", show(a)),
            }
        }
    }

    /// Sets crew `activity`'s goal ([`sim::activity::carry::F_GOAL`], #5373) and, #5412, its load
    /// ([`sim::activity::carry::F_LOAD`]) to `sets` on `tree`, in one entry added to the activities' entries: the goal
    /// `[bay, slot]`, or `[]` once it is reached or its load is set down; the load `[load]` or `[]`.
    fn set_goal(
        &mut self,
        tree: &mut Tree,
        now: Micros,
        activity: Id,
        sets: Vec<(u64, Value)>,
    ) -> R<()> {
        use replica::effects::{Body, Change, ChangeRec, Rest};
        let audience = tree
            .handle(activity)
            .and_then(|h| tree.node(h))
            .map(|n| n.audience())
            .ok_or_else(|| refusal("activity-missing", show(activity)))?;
        let mut log =
            sim::slots::hands::Log::new(self.header.clone(), self.rules.clone(), tree.next());
        let body = Body::Changes(
            sets.into_iter()
                .map(|(field, to)| ChangeRec {
                    change: Change::Set {
                        node: activity,
                        field,
                        to,
                        by: None,
                    },
                    rest: Rest::new(),
                })
                .collect(),
        );
        log.write(tree, now, vec![(activity, audience, body)])?;
        self.activities.stream.extend(log.parts.drain(..).flatten());
        self.activities.next = tree.next();
        Ok(())
    }

    /// A crew's step `a` asked again once it is done or under way (#5373, T3.4): answered by the world's word
    /// `souls:already-done`, `{1: activity, 2: load, 3: the step's verb}`, to the crew's audience, and nothing else is
    /// written. A take or a seating, answered at its commit otherwise, is answered with it.
    fn already(
        &mut self,
        tree: &mut Tree,
        a: &Act,
        now: Micros,
        (activity, load): (Id, Id),
        step: &'static str,
    ) -> R<()> {
        self.activities.next = tree.next();
        let by = (now, Actor::Soul(a.soul), Cause::Intent(a.id));
        self.activities
            .load_word(tree, activity, load, "souls:already-done", step, by)?;
        if a.verb.deferred() {
            self.answered.push(a.id);
        }
        self.collect(Some((a.id, a.soul)));
        Ok(())
    }

    /// Another crew, `activity`, holds `part` now, or has taken or unseated it (0.135 A2): every kept hold on it (its
    /// last holder gone, [`Engine::holder_left`]) ends, its node removed and forgotten, for `ask`.
    fn unkeep(&mut self, tree: &mut Tree, part: Id, activity: Id, ask: Ask) -> R<()> {
        let kept: Vec<Id> = tree
            .handle(part)
            .and_then(|h| tree.children(h))
            .unwrap_or(&[])
            .iter()
            .filter_map(|h| tree.node(*h))
            .filter(|n| n.id() != activity)
            // Only a crew's node is a kept hold: a floor the part holds keeps its level in the same field number.
            .filter(|n| self.asm.as_ref().is_some_and(|s| s.structure().is_crew(n.kind().as_str())))
            .filter(|n| {
                matches!(n.fields().get(&sim::structure::F_KEPT), Some(Value::Uint(k)) if *k > 0)
            })
            .map(|n| n.id())
            .collect();
        for k in kept {
            self.activities.next = tree.next();
            self.activities.forget(tree, k, ask)?;
            if let Some(s) = self.asm.as_mut() {
                s.ended(k);
            }
        }
        Ok(())
    }

    /// The parts of `part`'s bay joined to it (B18's joints): each would hang by it.
    fn joined_in_bay(&self, tree: &Tree, part: Id) -> Vec<Id> {
        let Some(s) = self.asm.as_ref().map(|a| a.structure()) else {
            return Vec::new();
        };
        let node = |id: Id| tree.handle(id).and_then(|h| tree.node(h));
        let Some(ph) = tree.handle(part) else {
            return Vec::new();
        };
        let bay = node(part).and_then(|n| n.parent());
        let mut out = Vec::new();
        for e in tree.links_of(ph).unwrap_or(&[]) {
            if !s.joint(tree.ty(e).as_str()) {
                continue;
            }
            let Some((_, ends, _, _)) = tree.link(e.link) else {
                continue;
            };
            let other = if ends[0] == part { ends[1] } else { ends[0] };
            let in_bay =
                node(other).is_some_and(|n| s.is_part(n.kind().as_str()) && n.parent() == bay);
            if in_bay && !out.contains(&other) {
                out.push(other);
            }
        }
        out
    }

    /// The entries undoing `part`'s joints, each written by the node that owns the link (as an unseat undoes them).
    fn joints_of(
        &self,
        tree: &Tree,
        part: Id,
        audience: replica::world_model::Audience,
    ) -> Vec<sim::slots::hands::Entry> {
        use replica::effects::{Body, Change, ChangeRec, Rest};
        let Some(s) = self.asm.as_ref().map(|a| a.structure()) else {
            return Vec::new();
        };
        let Some(ph) = tree.handle(part) else {
            return Vec::new();
        };
        tree.links_of(ph)
            .unwrap_or(&[])
            .iter()
            .filter(|e| s.joint(tree.ty(e).as_str()))
            .filter_map(|e| {
                let (_, ends, owner, _) = tree.link(e.link)?;
                let by = ends[usize::from(owner == replica::world_model::End::Second)];
                Some((
                    by,
                    audience,
                    Body::Changes(vec![ChangeRec {
                        change: Change::Unlink { link: e.link },
                        rest: Rest::new(),
                    }]),
                ))
            })
            .collect()
    }

    /// Where a retiring last holder `body` sets its seated `part` down on `ground` (0.135 A2): laid beside its bay
    /// when it is within reach and a side is free ([`Engine::lay_place`], `souls:holder-left`); else laid flat where
    /// it stands, as its entry lays it, when that resting outline is clear (`souls:holder-left-flat`); else left
    /// standing as it is (`souls:holder-left-standing`). Either of the last two rests on the part's own base, the
    /// ground under it (raised or sloped terrain included). Its load, the middle of its resting place at carrying
    /// height (C3's set-down takes it down from there), its turn, and why; `None` when it has no place on `ground`.
    fn holder_rest(
        &self,
        tree: &Tree,
        c: &Controller,
        body: Id,
        part: Id,
        ground: Id,
    ) -> Option<(Load, Vec3, replica::pose::Quat, &'static str)> {
        if let Ok((_, place, yaw, load)) = self.lay_place(tree, c, body, part, true, &[]) {
            return Some((load, place, yaw, "souls:holder-left"));
        }
        let entry = tree
            .handle(part)
            .and_then(|h| tree.node(h))
            .and_then(|n| self.loads.get(plain(n.kind().as_str())).copied())
            .unwrap_or_else(Load::board);
        let st = tree
            .handle(part)
            .zip(tree.handle(ground))
            .and_then(|(p, g)| sim::ground::scene::xform_to(tree, p, g).ok())?;
        let ax = st
            .rot
            .rotate(Vec3::new(1_000_000, 0, 0))
            .map_or([1_000_000, 0], |v| [v.x, v.z]);
        let yaw = sim::activity::carry::yaw_toward(ax).unwrap_or(replica::pose::Quat::IDENTITY);
        let a = [
            (i128::from(ax[0]) * i128::from(entry.half_length) / 1_000_000) as i64,
            (i128::from(ax[1]) * i128::from(entry.half_length) / 1_000_000) as i64,
        ];
        let flat = sim::activity::carry::outline(
            [st.pos.x + a[0], st.pos.z + a[1]],
            [st.pos.x - a[0], st.pos.z - a[1]],
            &entry,
        );
        let over = Vec3::new(st.pos.x, st.pos.y + entry.carried, st.pos.z);
        if self.room_at(tree, c, ground, part, &flat, body) {
            return Some((entry, over, yaw, "souls:holder-left-flat"));
        }
        let standing = Load {
            turn: st.rot,
            middle: Vec3::ZERO,
            rest: 0,
            ..entry
        };
        Some((
            standing,
            over,
            replica::pose::Quat::IDENTITY,
            "souls:holder-left-standing",
        ))
    }

    /// Where a lone holder `holder` lays its seated `part` down beside its bay (0.135 A2): its ground, the middle of
    /// its resting place at carrying height (C3's set-down takes it down from there), its turn, and its load. The holder
    /// must be within reach of it. The sides of the part in its bay's frame are tried out of the bay first, then the
    /// free side nearest the holder, never into the bay: each a resting place [`LAY_OUT`] out, the part lying along
    /// that side. A side is taken when the plan area the part sweeps from where it stands to where it rests (their
    /// hull, as C4's route check sweeps a lift) is clear of fixed geometry (`carry::Fixed`), of every other part the
    /// joined-part rule reads at any height, and of every body but its holder's, and its resting outline of its holder
    /// too; else `laydown.no-room`.
    #[allow(clippy::too_many_arguments)]
    fn lay_place(
        &self,
        tree: &Tree,
        c: &Controller,
        holder: Id,
        part: Id,
        reach: bool,
        skip: &[Id],
    ) -> R<(Id, Vec3, replica::pose::Quat, Load)> {
        use sim::activity::carry::{Fixed, Quad, outline, overlap};
        let node = |id: Id| tree.handle(id).and_then(|h| tree.node(h));
        let pn = node(part).ok_or_else(|| refusal("part-missing", show(part)))?;
        let load = self
            .loads
            .get(plain(pn.kind().as_str()))
            .copied()
            .unwrap_or_else(Load::board);
        let (ground, at) = stands(c, holder)?;
        let (ph, gh) = match (tree.handle(part), tree.handle(ground)) {
            (Some(p), Some(g)) => (p, g),
            _ => return Err(refusal("part-missing", show(part))),
        };
        let x = sim::ground::scene::xform_to(tree, ph, gh).map_err(|e| refusal("part-pose", e))?;
        if reach && apart(at, x.pos) > crate::assembly::GRASP {
            return Err(refusal("part.out-of-reach", show(part)));
        }
        let fixed = Fixed::of(tree, ground).map_err(|e| refusal("laydown.geometry", e))?;
        // Every other part the rule reads, at any height, as a square about its middle as wide as it is long.
        let is_part = |k: &str| self.asm.as_ref().is_some_and(|s| s.is_part(k));
        let mut others: Vec<Quad> = Vec::new();
        let mut stack = vec![tree.root()];
        while let Some(h) = stack.pop() {
            stack.extend(tree.children(h).unwrap_or(&[]).iter().copied());
            let Some(n) = tree.node(h) else { continue };
            if n.id() == part || skip.contains(&n.id()) || !is_part(n.kind().as_str()) {
                continue;
            }
            let Ok(o) = sim::ground::scene::xform_to(tree, h, gh) else {
                continue;
            };
            let l = self
                .loads
                .get(plain(n.kind().as_str()))
                .copied()
                .unwrap_or_else(Load::board);
            let m = o
                .rot
                .rotate(l.middle)
                .map_or(o.pos, |v| Vec3::new(o.pos.x + v.x, 0, o.pos.z + v.z));
            let r = l.half_length;
            others.push([
                [m.x - r, m.z - r],
                [m.x + r, m.z - r],
                [m.x + r, m.z + r],
                [m.x - r, m.z + r],
            ]);
        }
        // Bodies on this ground, in its frame (`place_of`), each a square of a body's radius; its holder apart.
        let radius = sim::ground::HUMAN_RADIUS * 1000;
        let square = |p: [i64; 2]| -> Quad {
            [
                [p[0] - radius, p[1] - radius],
                [p[0] + radius, p[1] - radius],
                [p[0] + radius, p[1] + radius],
                [p[0] - radius, p[1] + radius],
            ]
        };
        let (mut bodies, mut own) = (Vec::new(), None);
        for id in c.ids() {
            let Some(m) = c.body(id) else { continue };
            let (on, p) = sim::index::place_of(m);
            if on != ground {
                continue;
            }
            match id == holder {
                true => own = Some(square(p)),
                false => bodies.push((id, square(p))),
            }
        }
        // The bodies alone in the way of a side no wall or part blocks (E16): named in the refusal, so the holder
        // can ask them to stand clear.
        let mut in_way: BTreeSet<Id> = BTreeSet::new();
        // A side only the holder's own body stands on: it steps aside and lays it down again.
        let mut own_only = false;
        // The part's own footprint where it stands, and its own fixed outlines, which it leaves.
        let (lx, lz) = (
            load.half_length.max(load.half_width),
            load.half_width.min(load.half_length),
        );
        let unit = |v: Vec3| x.rot.rotate(v).map(|r| [r.x, r.z]);
        let to_holder = [at.x - x.pos.x, at.z - x.pos.z];
        let bay_at = pn
            .parent()
            .and_then(|b| tree.handle(b))
            .and_then(|bh| sim::ground::scene::xform_to(tree, bh, gh).ok())
            .map_or(x.pos, |b| b.pos);
        let outward = [x.pos.x - bay_at.x, x.pos.z - bay_at.z];
        let dot = |d: &[i64; 2], v: [i64; 2]| {
            i128::from(d[0]) * i128::from(v[0]) + i128::from(d[1]) * i128::from(v[1])
        };
        // Each side as a vector LAY_OUT long, along the part's own axes (exact, not rounded to a diagonal).
        let mut sides: Vec<[i64; 2]> = [
            Vec3::new(LAY_OUT, 0, 0),
            Vec3::new(-LAY_OUT, 0, 0),
            Vec3::new(0, 0, LAY_OUT),
            Vec3::new(0, 0, -LAY_OUT),
        ]
        .into_iter()
        .filter_map(|v| unit(v).ok())
        .collect();
        sides.retain(|d| dot(d, outward) >= 0);
        sides.sort_by_key(|d| (dot(d, outward) <= 0, -dot(d, to_holder)));
        // Its own fixed outlines, and those of the parts it is joined to (`skip`, which it slides off): those lying
        // wholly within one of their plan footprints where they stand.
        let boxes: Vec<[i64; 4]> = std::iter::once(part)
            .chain(skip.iter().copied())
            .filter_map(|id| self.plan_box(tree, id, gh))
            .collect();
        let mine = |q: &Quad| {
            boxes.iter().any(|b| {
                q.iter()
                    .all(|p| p[0] >= b[0] && p[0] <= b[2] && p[1] >= b[1] && p[1] <= b[3])
            })
        };
        let scaled = |d: [i64; 2], by: i64| {
            [
                (i128::from(d[0]) * i128::from(by) / i128::from(LAY_OUT)) as i64,
                (i128::from(d[1]) * i128::from(by) / i128::from(LAY_OUT)) as i64,
            ]
        };
        let free = sides.into_iter().find_map(|d| {
            let c0 = [x.pos.x + d[0], x.pos.z + d[1]];
            let along = [-d[1], d[0]];
            let a = scaled(along, load.half_length);
            let rest = outline(
                [c0[0] + a[0], c0[1] + a[1]],
                [c0[0] - a[0], c0[1] - a[1]],
                &load,
            );
            // The sweep: from the part's far edge behind where it stands to the far edge of where it rests, as wide as
            // the larger of the two.
            let (from, to) = (scaled(d, -lz), scaled(d, LAY_OUT + load.half_width));
            let mid = [
                x.pos.x + (from[0] + to[0]) / 2,
                x.pos.z + (from[1] + to[1]) / 2,
            ];
            let half_d = (LAY_OUT + load.half_width + lz) / 2;
            let e = scaled(d, half_d);
            let sweep_load = Load {
                half_length: half_d,
                half_width: load.half_length.max(lx),
                ..load
            };
            let sweep = outline(
                [mid[0] + e[0], mid[1] + e[1]],
                [mid[0] - e[0], mid[1] - e[1]],
                &sweep_load,
            );
            let fixed_hit = fixed
                .within([
                    sweep.iter().map(|p| p[0]).min().unwrap_or(0),
                    sweep.iter().map(|p| p[1]).min().unwrap_or(0),
                    sweep.iter().map(|p| p[0]).max().unwrap_or(0),
                    sweep.iter().map(|p| p[1]).max().unwrap_or(0),
                ])
                .into_iter()
                .filter(|q| !mine(q))
                .any(|q| overlap(&sweep, q));
            let walled = fixed_hit || others.iter().any(|q| overlap(&sweep, q));
            let standing: Vec<Id> = bodies
                .iter()
                .filter(|(_, b)| overlap(&sweep, b))
                .map(|(id, _)| *id)
                .collect();
            let mine = own.as_ref().is_some_and(|b| overlap(&rest, b));
            let clear = !walled && standing.is_empty() && !mine;
            own_only |= !walled && standing.is_empty() && mine;
            if !walled {
                in_way.extend(standing);
            }
            clear.then_some((c0, along))
        });
        let Some((c0, along)) = free else {
            // E16: a refusal names a next step. Bodies standing where it would lie are named (they may be asked to
            // stand clear): two at most, and only those everyone may see, the rest counted, so it fits an answer. A
            // side only the holder stands on: it steps aside. With every side walled, another Soul joining the crew
            // can take it down with this one.
            let detail = if !in_way.is_empty() {
                let seen = |b: &Id| {
                    tree.handle(*b)
                        .and_then(|h| tree.node(h))
                        .is_some_and(|n| n.audience() == replica::world_model::Audience::Everyone)
                };
                let mut who: Vec<String> = in_way
                    .iter()
                    .filter(|b| seen(b))
                    .take(2)
                    .map(|b| show(*b))
                    .collect();
                let more = in_way.len() - who.len();
                match (who.is_empty(), more) {
                    (_, 0) => {}
                    (true, 1) => who.push("someone".to_owned()),
                    (true, _) => who.push(format!("{more} others")),
                    (false, _) => who.push(format!("{more} more")),
                }
                format!(
                    "{}: {} stand{} where it would lie; next: ask them to stand clear, then lay it down again",
                    show(part),
                    who.join(" and "),
                    if in_way.len() == 1 { "s" } else { "" }
                )
            } else if own_only {
                format!(
                    "{}: its holder stands where it would lie; next: step aside, then lay it down again",
                    show(part)
                )
            } else {
                format!(
                    "{}: no side clear of walls and parts; next: ask another Soul to join this crew, then take it \
                     down together (part:unseat)",
                    show(part)
                )
            };
            return Err(refusal("laydown.no-room", detail));
        };
        // At the ground's height where it rests (raised or sloped terrain), as C4's set-down rests a load at its
        // carriers' feet; read near its bay's base (its own, out of a bay), never near a far-off holder's feet.
        let base = sim::ground::scene::Terrain::within(
            tree,
            ground,
            [c0[0] - 1, c0[1] - 1, c0[0] + 1, c0[1] + 1],
        )
        .ok()
        .flatten();
        let floor = sim::ground::scene::Terrain::ground(base.as_ref(), c0[0], c0[1], bay_at.y);
        let place = Vec3::new(c0[0], floor + load.carried, c0[1]);
        Ok((
            ground,
            place,
            sim::activity::carry::yaw_toward(along)?,
            load,
        ))
    }

    /// The plan box of part `id` where it stands, in the frame of ground `gh` (µm): its long axis's ends (its kind's
    /// load, C4) widened by its half width and 10 mm.
    fn plan_box(&self, tree: &Tree, id: Id, gh: replica::tree::Handle) -> Option<[i64; 4]> {
        let h = tree.handle(id)?;
        let l = self
            .loads
            .get(plain(tree.node(h)?.kind().as_str()))
            .copied()
            .unwrap_or_else(Load::board);
        let x = sim::ground::scene::xform_to(tree, h, gh).ok()?;
        let a = x.point(l.middle.plus(l.long).ok()?).ok()?;
        let b = x.point(l.middle.minus(l.long).ok()?).ok()?;
        let w = l.half_width + 10_000;
        Some([
            a.x.min(b.x) - w,
            a.z.min(b.z) - w,
            a.x.max(b.x) + w,
            a.z.max(b.z) + w,
        ])
    }

    /// Whether `quad` (a resting outline on `ground`, µm) is clear of fixed geometry (`part`'s own outlines aside), of
    /// every other part B18 reads, at any height, and of every body but `skip`'s.
    fn room_at(
        &self,
        tree: &Tree,
        c: &Controller,
        ground: Id,
        part: Id,
        quad: &sim::activity::carry::Quad,
        skip: Id,
    ) -> bool {
        use sim::activity::carry::{Fixed, overlap};
        let (Some(gh), Some(ph)) = (tree.handle(ground), tree.handle(part)) else {
            return false;
        };
        let Ok(fixed) = Fixed::of(tree, ground) else {
            return false;
        };
        let Ok(x) = sim::ground::scene::xform_to(tree, ph, gh) else {
            return false;
        };
        let hw = tree
            .node(ph)
            .and_then(|n| self.loads.get(plain(n.kind().as_str())))
            .map_or(0, |l| l.half_width)
            + 10_000;
        let mine = |q: &sim::activity::carry::Quad| {
            q.iter()
                .all(|p| (p[0] - x.pos.x).abs() <= hw && (p[1] - x.pos.z).abs() <= hw)
        };
        let b = [
            quad.iter().map(|p| p[0]).min().unwrap_or(0),
            quad.iter().map(|p| p[1]).min().unwrap_or(0),
            quad.iter().map(|p| p[0]).max().unwrap_or(0),
            quad.iter().map(|p| p[1]).max().unwrap_or(0),
        ];
        if fixed
            .within(b)
            .into_iter()
            .any(|q| !mine(q) && overlap(quad, q))
        {
            return false;
        }
        let is_part = |k: &str| self.asm.as_ref().is_some_and(|s| s.is_part(k));
        let mut stack = vec![tree.root()];
        while let Some(h) = stack.pop() {
            stack.extend(tree.children(h).unwrap_or(&[]).iter().copied());
            let Some(n) = tree.node(h) else { continue };
            if n.id() == part || !is_part(n.kind().as_str()) {
                continue;
            }
            let Ok(o) = sim::ground::scene::xform_to(tree, h, gh) else {
                continue;
            };
            let r = self
                .loads
                .get(plain(n.kind().as_str()))
                .map_or(1_000_000, |l| l.half_length);
            let sq = [
                [o.pos.x - r, o.pos.z - r],
                [o.pos.x + r, o.pos.z - r],
                [o.pos.x + r, o.pos.z + r],
                [o.pos.x - r, o.pos.z + r],
            ];
            if overlap(quad, &sq) {
                return false;
            }
        }
        let radius = sim::ground::HUMAN_RADIUS * 1000;
        !c.ids()
            .filter(|id| *id != skip)
            .filter_map(|id| c.body(id))
            .any(|m| {
                let (on, p) = sim::index::place_of(m);
                on == ground
                    && overlap(
                        quad,
                        &[
                            [p[0] - radius, p[1] - radius],
                            [p[0] + radius, p[1] - radius],
                            [p[0] + radius, p[1] + radius],
                            [p[0] - radius, p[1] + radius],
                        ],
                    )
            })
    }

    /// A lone holder `holder` of crew `activity` lays its seated `part` down beside its bay ([`Engine::lay_place`]), at
    /// rest as its kind's entry lays it (C3's set-down, C4's load); written through the walkers' maps as a seating is,
    /// and refused by B18 when another part hangs by it. Then its holder may leave.
    #[allow(clippy::too_many_arguments)]
    fn lay_down(
        &mut self,
        tree: &mut Tree,
        c: &Controller,
        by: (Id, Id),
        activity: Id,
        holder: Id,
        part: Id,
        now: Micros,
    ) -> R<()> {
        let node = |id: Id| tree.handle(id).and_then(|h| tree.node(h));
        let pn = node(part).ok_or_else(|| refusal("part-missing", show(part)))?;
        if node(activity).and_then(|n| n.parent()) != Some(part) {
            return Err(refusal("part.not-held", show(activity)));
        }
        let bay = pn.parent();
        let in_bay = pn.parent().and_then(&node).is_some_and(|b| {
            self.asm
                .as_ref()
                .is_some_and(|s| s.is_bay(b.kind().as_str()))
        });
        if !in_bay {
            return Err(refusal("part.not-seated", show(part)));
        }
        let audience = node(activity)
            .map(|n| n.audience())
            .ok_or_else(|| refusal("activity-missing", show(activity)))?;
        let (ground, place, yaw, load) = self.lay_place(tree, c, holder, part, true, &[])?;
        let mut carry = Carry::new(
            activity,
            part,
            ground,
            audience,
            self.header.clone(),
            self.rules.clone(),
        );
        carry.load = load;
        carry.track.push((now, place, yaw));
        let transfer = self
            .mint
            .mint()
            .map_err(|e| refusal("id-counter-exhausted", e.to_string()))?;
        carry.set_down_here(tree, now, ground, None, transfer)?;
        // #5658: a seated part laid down beside its bay is a landing as any other, said with the part's own effects.
        let laid = Rested::of(&carry, crew_bodies(&self.activities, activity), "part:unseat");
        let said = landings(c, &laid, now);
        let effects: Vec<Effect> = carry
            .log
            .parts
            .drain(..)
            .flatten()
            .map(|mut e| {
                e.envelope.cause = Cause::Intent(by.0);
                e.envelope.actor = Actor::Soul(by.1);
                e
            })
            .chain(said)
            .collect();
        let asm = self
            .asm
            .as_mut()
            .ok_or_else(|| refusal("seating-off", "the world's kinds join no parts"))?;
        // #5374: the bay's waits, in the same part.
        let mut effects = effects;
        effects.extend(asm.waits_written(tree, now, bay));
        asm.ready.push(crate::assembly::Ready {
            intent: by.0,
            soul: by.1,
            activity,
            step: crate::assembly::Step::Laid,
            effects,
        });
        Ok(())
    }

    /// A part `r` (not a take) whose walkers' maps went stale before its commit (0.135 A2: a retiring holder's body
    /// left meanwhile; #5067: a raise's or a seating's end while bodies walk): prepared again from the world as it is
    /// then, once a tick, at most [`RETRIES`] times; `false` when it has been, and it is refused. A seating at the end
    /// of a raise's or a set-in's track (FOR-FABLE 15) is under way: it is prepared again for up to the world's seat wait
    /// ([`SEAT_WAIT`]) of world time from its first stale try, and its raise does not count that as a commit that never
    /// came back. Past it a raise stops held where it stands (`raise.map-busy`, never turned back); a set-in is refused.
    pub fn retry(&mut self, r: crate::assembly::Ready, now: Micros, live: &Tree) -> bool {
        if r.step == crate::assembly::Step::Seated {
            let since = *self.seat_since.entry(r.activity).or_insert(now);
            if now.saturating_sub(since) > self.seat_wait {
                self.seat_since.remove(&r.activity);
                // A raise stops held where it stands; a set-in's seating is refused as before.
                return self.raise_busy(&r, now, live);
            }
            self.raise_waits(r.activity);
        } else {
            let n = self.retried.entry(r.activity).or_insert(0);
            *n += 1;
            if *n > RETRIES {
                self.retried.remove(&r.activity);
                return false;
            }
        }
        match self.asm.as_mut() {
            Some(asm) => {
                asm.ready.push(r);
                true
            }
            None => false,
        }
    }

    /// The holders of each crew in `stances` sent to their stances (#5067, [`grips::stance`]): each one on the crew's
    /// ground walked there at a set-in's pace when the way is ground its body stands on, else left where it is; each
    /// faces its end once it is there.
    fn stance_walks(&mut self, live: &Tree, c: &mut Controller, town: &sim::walk::town::Town) {
        for activity in std::mem::take(&mut self.stances) {
            let Some(h) = holds_on(live, activity) else {
                continue;
            };
            if self.half_width(live, h.load).is_none() {
                continue;
            }
            for hold in &h.holds {
                let Ok((ground, feet)) = stands(c, hold.body) else {
                    continue;
                };
                let Some(x) = live
                    .handle(h.load)
                    .zip(live.handle(ground))
                    .and_then(|(p, g)| sim::ground::scene::xform_to(live, p, g).ok())
                else {
                    continue;
                };
                let (at, face) = grips::stance(hold);
                // Round its end, not through the part: first along its face out to beyond its end, then into its plane.
                let local = {
                    let [w, qx, qy, qz] = x.rot.parts();
                    let inv = replica::pose::Quat::new(w, -qx, -qy, -qz)
                        .or_else(|_| replica::pose::Quat::new(-w, qx, qy, qz));
                    inv.ok().and_then(|q| {
                        q.rotate(Vec3::new(feet.x - x.pos.x, 0, feet.z - x.pos.z))
                            .ok()
                    })
                };
                let Some(local) = local else { continue };
                let (Ok(at), Ok(face), Ok(round)) = (
                    x.point(at),
                    x.point(face),
                    x.point(Vec3::new(at.x, 0, local.z)),
                ) else {
                    continue;
                };
                let g = |p: Vec3| Vec3::new(p.x, feet.y, p.z);
                let (to, face, round) = (g(at), g(face), g(round));
                if apart(feet, to) > 20_000 {
                    let line = if way_is_ground(c, town, ground, hold.body, feet, to) {
                        vec![to]
                    } else if way_is_ground(c, town, ground, hold.body, feet, round)
                        && way_is_ground(c, town, ground, hold.body, round, to)
                    {
                        vec![round, to]
                    } else {
                        eprintln!(
                            "worldd: {} holds from where it stands: no ground to its stance",
                            show(hold.body)
                        );
                        continue;
                    };
                    let track = sim::controller::Track {
                        link: None,
                        line,
                        speed: crate::assembly::SET_IN_PACE,
                        to: ground,
                        arrive: None,
                        hold: false,
                    };
                    if let Err(e) = c.carry_on(hold.body, track) {
                        eprintln!(
                            "worldd: {} was not walked to its stance: {e}",
                            show(hold.body)
                        );
                        continue;
                    }
                }
                self.stance_face.insert(hold.body, (activity, to, face));
            }
        }
        let arrived: Vec<Id> = self
            .stance_face
            .iter()
            .filter(|(b, (_, to, _))| stands(c, **b).is_ok_and(|(_, f)| apart(f, *to) <= 30_000))
            .map(|(b, _)| *b)
            .collect();
        for b in arrived {
            if let (Some((_, _, face)), Ok((_, feet))) = (self.stance_face.remove(&b), stands(c, b))
                && let Some(f) = sim::controller::facing_toward(feet, face)
            {
                let _ = c.face(b, f);
            }
        }
        // One that never gets there is forgotten once it no longer stands, or no longer holds the part (review of #5268).
        self.stance_face.retain(|b, (a, _, _)| {
            stands(c, *b).is_ok()
                && holds_on(live, *a)
                    .is_some_and(|h| h.phase == grips::HELD && h.holds.iter().any(|x| x.body == *b))
        });
    }

    /// Half of `part` in its own frame, µm (its entry's bounds): where its ends and faces are.
    fn half_width(&self, tree: &Tree, part: Id) -> Option<Vec3> {
        let n = tree.handle(part).and_then(|h| tree.node(h))?;
        Some(self.loads.get(plain(n.kind().as_str()))?.half)
    }

    /// The load `part` is as its kind's entry states it, turned as it is held in its crew's slot (0.135 C4's
    /// `Load`), so a carry that breaks off sets it down the way it is held.
    fn held_load(&self, tree: &Tree, part: Id) -> Option<Load> {
        let n = tree.handle(part).and_then(|h| tree.node(h))?;
        let l = self.loads.get(plain(n.kind().as_str()))?;
        let (at, turn) = n.place().map(|p| (p.position, p.orientation))?;
        Some(l.held_at(at, turn).unwrap_or(Load { turn, ..*l }))
    }

    /// The takes and seatings to commit through the walkers' maps (0.135 A2, `crate::answers`), and the seatings
    /// refused when their track ended (the intent, its Soul and why).
    pub fn assembled(&mut self) -> (Vec<crate::assembly::Ready>, Vec<(Id, Id, Refusal)>) {
        match self.asm.as_mut() {
            Some(s) => (std::mem::take(&mut s.ready), std::mem::take(&mut s.refused)),
            None => (Vec::new(), Vec::new()),
        }
    }

    /// A take or a seating was committed (`written`) or refused at its commit: a committed take starts its crew's
    /// carry (B9's samples between its carriers); a refused one leaves the crew holding nothing.
    pub fn part_written(
        &mut self,
        r: &crate::assembly::Ready,
        written: bool,
        now: Micros,
        live: &Tree,
    ) {
        // Written or refused for good: its retries of stale maps are over.
        self.retried.remove(&r.activity);
        self.seat_since.remove(&r.activity);
        // #5067: a raise's or a lowering's own commits.
        if self.raising.contains_key(&r.activity)
            && matches!(
                r.step,
                crate::assembly::Step::Taken | crate::assembly::Step::Seated
            )
        {
            self.raise_written(r, written, now, live);
            return;
        }
        let taking = self.taking.remove(&r.activity);
        // #5067: a set-in's track, said ended as its part is seated.
        let fit = self
            .asm
            .as_ref()
            .and_then(|a| a.set_in_times(r.activity))
            .filter(|_| written && r.step == crate::assembly::Step::Seated);
        if let Some(asm) = self.asm.as_mut() {
            asm.written(r.activity, r.step, written);
        }

        if r.step == crate::assembly::Step::Retired {
            self.retried.remove(&r.activity);
            // A retiring holder's structure set down (its kept hold's node gone with it) is forgotten here; refused
            // (by the walkers' maps, G2 or B18), the hold stays kept.
            if written {
                self.activities.forgotten(r.activity);
                if let Some(asm) = self.asm.as_mut() {
                    asm.ended(r.activity);
                }
                return;
            }
            let mut tree = live.frozen();
            let part = tree
                .handle(r.activity)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.parent());
            if let Some(part) = part {
                match self.kept_word(&mut tree, r.activity, part, now, (r.intent, r.soul)) {
                    Ok(()) => self.collect(Some((r.intent, r.soul))),
                    Err(e) => eprintln!("worldd: a kept hold was not named: {e}"),
                }
            }
            return;
        }
        // A lay-down at a holder's retire refused at its commit (another part hangs by it, a body came where it would
        // lie): the rest hold it on with the retired share kept, and the world says so (#5313 review).
        if r.step == crate::assembly::Step::Laid && !written {
            let mut tree = live.frozen();
            if kept_of(&tree, r.activity) > 0
                && let Some(part) = tree
                    .handle(r.activity)
                    .and_then(|h| tree.node(h))
                    .and_then(|n| n.parent())
            {
                match self.kept_word(&mut tree, r.activity, part, now, (r.intent, r.soul)) {
                    Ok(()) => self.collect(Some((r.intent, r.soul))),
                    Err(e) => eprintln!("worldd: a kept hold was not named: {e}"),
                }
                return;
            }
        }
        if r.step != crate::assembly::Step::Taken {
            // A seating refused at its commit is stopped where its track ended.
            let mut tree = live.frozen();
            // #5067: a part seated is let go of, unless its crew stays on holding it (a frame in a bay: their node moved
            // under it).
            if r.step == crate::assembly::Step::Seated && written {
                self.set_sides.remove(&r.activity);
                let word = (now, Actor::Soul(r.soul), Cause::Intent(r.intent));
                if let Some((part, t0, t1)) = fit {
                    self.activities.next = tree.next();
                    if let Err(e) = self.activities.carry_track(
                        &mut tree,
                        r.activity,
                        part,
                        "souls:fitted",
                        (t0, t1),
                        None,
                        word,
                    ) {
                        eprintln!("worldd: a set-in's end was not said: {e}");
                    }
                }
                let holds = holds_on(&tree, r.activity).map(|h| h.load);
                let under = tree
                    .handle(r.activity)
                    .and_then(|h| tree.node(h))
                    .and_then(|n| n.parent());
                // A frame held in its bay: its holders' hands on its posts at a standing body's height (#5067).
                let said = match holds.filter(|_| under == holds) {
                    Some(part) => {
                        let w = self.half_width(&tree, part);
                        self.stances.insert(r.activity);
                        hold_standing(&mut self.activities, &mut tree, r.activity, w, word)
                    }
                    None => regrip(
                        &mut self.activities,
                        &mut tree,
                        r.activity,
                        grips::RELEASED,
                        None,
                        word,
                    ),
                };
                if let Err(e) = said {
                    eprintln!(
                        "worldd: the grips of {} were not let go: {e}",
                        show(r.activity)
                    );
                }
                self.collect(Some((r.intent, r.soul)));
            }
            self.stop_refused(&mut tree, now);
            return;
        }
        let Some((ground, at, turn, span, sides, from, lay, rested, unseat)) = taking else {
            return;
        };
        let part = self
            .asm
            .as_ref()
            .and_then(|a| a.held.get(&r.activity).copied());
        let audience = live
            .handle(r.activity)
            .and_then(|h| live.node(h))
            .map(|n| n.audience());
        // A take or an unseat committed ends the kept holds on the part (0.135 A2): they rode out with it.
        if written && let Some(p) = part {
            let mut tree = live.frozen();
            let ask = Ask {
                soul: r.soul,
                intent: r.intent,
                at: now,
            };
            match self.unkeep(&mut tree, p, r.activity, ask) {
                Ok(()) => self.collect(Some((r.intent, r.soul))),
                Err(e) => eprintln!("worldd: a kept hold did not end at a take: {e}"),
            }
        }
        let Some(asm) = self.asm.as_mut() else {
            return;
        };
        match (written, part, audience) {
            (true, Some(part), Some(audience)) => {
                let mut carry = Carry::new(
                    r.activity,
                    part,
                    ground,
                    audience,
                    self.header.clone(),
                    self.rules.clone(),
                );
                if let Some(l) = self.held_load(live, part) {
                    carry.load = l;
                }
                // A take broken off on its track sets the part back only where it rested on the ground; one taken out
                // of a slot or a stand, already unjoined, goes straight down from where it is.
                carry.back = rested;
                let mut tree = live.frozen();
                let word = (now, Actor::Soul(r.soul), Cause::Intent(r.intent));
                // #5067: the take is a track from where the part was into its carriers' hands, said as a lift's is; its
                // carriers' span at the take is kept (a carry they let drift apart breaks off, 0.135 C3).
                // Who holds which grip is said as it is true (#5067): `souls:lift` while the part is on its way into
                // their hands, `souls:carry` once it is there (`souls:lifted`, or at once with no track).
                let mut phase = grips::CARRY;
                let took = carry
                    .take_up(now, from, (at, turn), span, (ground, lay.0, lay.1))
                    .map(|times| {
                        // An unseat's way out of its slot at a set-in's pace (#5067): `distance / 0.4 m/s`, 0.6 s at least.
                        match carry.hoist.as_mut().filter(|_| unseat) {
                            Some(h) => {
                                let d = |a: i64, b: i64| i128::from(a - b).pow(2);
                                let far = (d(h.to.0.x, h.from.0.x)
                                    + d(h.to.0.y, h.from.0.y)
                                    + d(h.to.0.z, h.from.0.z))
                                .isqrt();
                                h.t1 = now
                                    + crate::assembly::set_in_time(
                                        i64::try_from(far).unwrap_or(i64::MAX),
                                    );
                                (times.0, h.t1)
                            }
                            None => times,
                        }
                    });
                match took {
                    Ok(times) => {
                        phase = grips::LIFT;
                        self.take_lifting.insert(r.activity);
                        self.activities.next = tree.next();
                        if let Err(e) = self.activities.carry_track(
                            &mut tree,
                            r.activity,
                            part,
                            "souls:lift",
                            times,
                            None,
                            word,
                        ) {
                            eprintln!("worldd: a take's track was not said: {e}");
                        }
                    }
                    Err(e) => {
                        eprintln!("worldd: a take's track did not start: {e}");
                        carry.track.push((now, at, turn));
                        carry.span = span;
                    }
                }
                self.grip(&mut tree, r.activity, part, &sides, phase, word);
                carry.sides = sides;
                self.carries.insert(r.activity, carry);
                self.collect(Some((r.intent, r.soul)));
            }
            _ => asm.written(r.activity, r.step, false),
        }
    }

    /// The follow `activity` is over (0.135 G2: its follower's order ended): its follower leaves it, as
    /// `activity:leave` does, caused by the intent that joined, and so the leader too. Its entries wait in
    /// [`Engine::out`].
    pub fn end_follow(&mut self, live: &Tree, c: &mut Controller, activity: Id, now: Micros) {
        let Some((_, _, follower, _, _)) = self
            .activities
            .following()
            .into_iter()
            .find(|f| f.0 == activity)
        else {
            return;
        };
        let Some(m) = self
            .activities
            .members(activity)
            .and_then(|ms| ms.iter().find(|m| m.body == follower).cloned())
        else {
            return;
        };
        let mut tree = live.frozen();
        self.activities.next = tree.next();
        let ask = Ask {
            soul: m.soul,
            intent: m.intent,
            at: now,
        };
        if let Err(r) = self.activities.leave(
            &mut tree,
            c,
            &mut self.moves,
            &mut self.due,
            &mut self.mint,
            ask,
            follower,
            activity,
        ) {
            eprintln!("worldd: {}'s follow did not end: {r}", show(follower));
        }
        self.collect(None);
    }

    /// The crew whose load `body` carries (#5373, T3.2): from the lift (or the take) until the load rests, and while
    /// its part is on a seating's track or waits for its commit.
    fn loaded_crew(&self, body: Id) -> Option<Id> {
        let a = self.activities.holder(body)?;
        let loaded = self.carries.contains_key(&a)
            || self.taking.contains_key(&a)
            || self.asm.as_ref().is_some_and(|s| s.busy(a));
        loaded.then_some(a)
    }

    /// Bound while loaded (#5373, T3.2, Gene 28 Nov): what an intent of `body` (`verb` at `target`, `params`) is
    /// refused, if it is. While `body` carries a load with its crew, a walk that does not name that crew (walk
    /// parameter [`CREW_WALK`]) and any act that is not the crew's own are refused `in-a-crew`, try `leave`: the
    /// crew's own verbs (`carry:*`, `part:*` at it), a decline and any `activity:leave` are taken, as speech is
    /// (answered before it reaches here). With the crew's goal (`F_GOAL`), a member who is not its opener may only walk
    /// it to within the load's length and [`GOAL_NEAR`] of the goal's slot. Only a lifted load is walked: while its
    /// part is taken up, set in or lowered, the crew waits. A Soul's own standing order (a follow, a queue) is an act
    /// of its own. Before the lift nothing is bound. The leave the refusal offers is the world's own: while a part is
    /// set in or turned it waits too (`crew.setting-in`, `raise.under-way`).
    pub fn bound(
        &self,
        live: &Tree,
        body: Id,
        verb: &str,
        target: Option<Id>,
        params: &BTreeMap<u64, Value>,
    ) -> Option<Refusal> {
        let a = self.loaded_crew(body)?;
        let load = self
            .carries
            .get(&a)
            .map(|c| c.board)
            .or_else(|| crate::assembly::in_slot(live, a, sim::activity::carry::SLOT));
        let what = load.map_or_else(|| "its part".to_owned(), show);
        let bound = |why: String| {
            refusal(
                "in-a-crew",
                format!(
                    "{} carries {what} with crew {}: {why}; try: activity:leave {} (its load is set down where it is)",
                    show(body),
                    show(a),
                    show(a)
                ),
            )
        };
        match Verb::of(verb) {
            Some(Verb::Leave | Verb::Decline) => return None,
            Some(
                Verb::Lift
                | Verb::SetDown
                | Verb::Take
                | Verb::Unseat
                | Verb::Put
                | Verb::Raise
                | Verb::Lower
                | Verb::Turn
                | Verb::Goal
                | Verb::Join
                | Verb::Start,
            ) if target == Some(a) => return None,
            Some(_) => return Some(bound("only the crew's own steps are taken".into())),
            None => {}
        }
        if replica::move_check::form(verb) != Some("walk") {
            return Some(bound(format!("{verb} is not one of the crew's steps")));
        }
        let marked = match params.get(&CREW_WALK) {
            Some(v) => read_id(v).ok(),
            None => None,
        };
        if marked != Some(a) {
            return Some(bound(format!(
                "a walk with the crew names it (walk parameter {CREW_WALK}: `carry to {}`)",
                show(a)
            )));
        }
        if self.carries.get(&a).is_none_or(Carry::lowering) {
            return Some(bound(
                "its part is on its way into or out of its carriers' hands: wait until it is held or down".into(),
            ));
        }
        // With a goal, one who is not the opener walks the crew only to it; the opener may go round anything.
        let opener = self
            .activities
            .members(a)
            .and_then(|m| m.first())
            .map(|m| m.body);
        if opener != Some(body)
            && let Some((bay, slot)) = goal_of(live, a)
        {
            let near = self.goal_near(live, a, bay, slot, target, params.get(&1));
            if near.is_none_or(|ok| !ok) {
                return Some(bound(format!(
                    "its goal is slot {slot} of {}: one who did not open the crew walks it only to within the \
                     load's length and {} m of that slot",
                    show(bay),
                    GOAL_NEAR / 1_000_000
                )));
            }
        }
        None
    }

    /// Walk intent `id` of `body`, taken (#5373): kept until it starts when it names the crew whose lifted load `body`
    /// carries ([`Engine::bound`] admitted it), to lead that crew ([`Engine::crew_walks`], [`Engine::walked`]).
    pub fn mark_walk(&mut self, id: Id, body: Id, params: &BTreeMap<u64, Value>) {
        let named = params.get(&CREW_WALK).and_then(|v| read_id(v).ok());
        if let Some(a) = self.loaded_crew(body).filter(|a| named == Some(*a)) {
            self.marked.insert(id, a);
        }
    }

    /// Whether `body` is a member of `activity` now.
    fn member(&self, activity: Id, body: Id) -> bool {
        self.activities
            .members(activity)
            .is_some_and(|m| m.iter().any(|m| m.body == body))
    }

    /// Whether walk parameter 1 `point` at `target` ends within the load's length and [`GOAL_NEAR`] of slot `slot` of
    /// `bay`, on crew `a`'s ground's plan; None when either cannot be placed there.
    fn goal_near(
        &self,
        live: &Tree,
        a: Id,
        bay: Id,
        slot: u64,
        target: Option<Id>,
        point: Option<&Value>,
    ) -> Option<bool> {
        let ground = self.carries.get(&a).map(|c| c.ground).or_else(|| {
            live.handle(a)
                .and_then(|h| live.node(h))
                .and_then(|n| n.parent())
        })?;
        let gh = live.handle(ground)?;
        let at = sim::ground::scene::slot_points(live, live.handle(bay)?, gh)
            .ok()?
            .into_iter()
            .find(|(n, _)| *n == slot)?
            .1;
        let p = param_point(&BTreeMap::from([(1, point?.clone())]), 1, "walk").ok()??;
        let x = sim::ground::scene::xform_to(live, live.handle(target?)?, gh).ok()?;
        let p = x.point(p).ok()?;
        let length = self.carries.get(&a).map_or(0, |c| 2 * c.load.half_length);
        let (dx, dz) = (i128::from(p.x - at.x), i128::from(p.z - at.z));
        Some(dx * dx + dz * dz <= i128::from(length + GOAL_NEAR).pow(2))
    }

    /// Of the walks starting now, `asks` (intent, body), those that name a crew already walking (#5373, T3.4): a crew
    /// walk is going when its leader still walks it (`moving`, a body's walk now), or an earlier walk of these leads
    /// it. Each is answered "already done" (`souls:already-done`, why `carry:walk`, written now, caused by its intent)
    /// and does not start: its walker keeps its place with the crew. The leader's own new walk replaces its last.
    pub fn crew_walks(
        &mut self,
        live: &Tree,
        asks: &[(Id, Id, Id)],
        moving: impl Fn(Id) -> Option<Id>,
        now: Micros,
    ) -> Vec<Id> {
        self.marked
            .retain(|_, a| self.activities.members(*a).is_some());
        let mut leading: BTreeMap<Id, Id> = self
            .led
            .iter()
            .filter(|(a, l)| moving(l.front) == Some(l.walk) && self.member(**a, l.front))
            .map(|(a, l)| (*a, l.front))
            .collect();
        let mut done = Vec::new();
        let mut tree = None;
        for &(id, body, soul) in asks {
            let Some(&a) = self.marked.get(&id) else {
                continue;
            };
            // One who left the crew since leads nothing.
            if !self.member(a, body) {
                self.marked.remove(&id);
                continue;
            }
            match leading.get(&a) {
                Some(l) if *l != body => {}
                _ => {
                    leading.insert(a, body);
                    continue;
                }
            }
            self.marked.remove(&id);
            let tr = tree.get_or_insert_with(|| live.frozen());
            let load = self.carries.get(&a).map_or(a, |c| c.board);
            self.activities.next = tr.next();
            let by = (now, Actor::Soul(soul), Cause::Intent(id));
            match self
                .activities
                .load_word(tr, a, load, "souls:already-done", "carry:walk", by)
            {
                Ok(()) => done.push(id),
                Err(r) => eprintln!("worldd: {}'s walk was not answered: {r}", show(body)),
            }
        }
        self.collect(None);
        done
    }

    /// A move `body` started for `intent` (a walk, a sit) at `now` (0.134 T2): if `body` holds hands, or dances on the
    /// beat (T3), it leaves that activity as `activity:leave` does, and both hands come free. Its entries wait in [`Engine::out`].
    /// The walk of a hold's leader (0.135 R1: the first of the two to walk) leads instead: the other walks beside it.
    /// A sit or a lie (`walk` false) never leads: by either member, it lets go.
    /// `goal`, for a walk: the node it goes to and its point there; `heading`, the walk's parameter 3 (moving-group
    /// rule 3: a carry's heading at the goal, from its back toward its front).
    #[allow(clippy::too_many_arguments)]
    pub fn walked(
        &mut self,
        live: &Tree,
        c: &mut Controller,
        body: Id,
        intent: Id,
        now: Micros,
        walk: bool,
        goal: Option<(Id, Vec3)>,
        heading: Option<[i64; 2]>,
    ) {
        // Carrying together (moving-group rule 3): a walk that names a lifted carry's crew (#5373, whoever sent it;
        // else its front's) leads the crew, turning it when the walk names the carry's heading at its goal or goes to
        // a pose of the way the lift found.
        let crew = self.marked.remove(&intent).filter(|a| {
            self.carries.get(a).is_some_and(|c| !c.lowering()) && self.member(*a, body)
        });
        if walk && let Some(a) = crew.or_else(|| self.front_of(body)) {
            let turn = self.turn_of(a, goal, heading);
            let from = self.off(&*c, a, Some(body)).map_or(0, |o| o.over);
            self.led.insert(
                a,
                Led {
                    front: body,
                    walk: intent,
                    turn,
                    from,
                    // #5571: only a goal on the carry's own ground is a point on its plan.
                    goal: goal
                        .filter(|(n, _)| self.carries.get(&a).is_some_and(|c| c.ground == *n))
                        .map(|(_, g)| g),
                },
            );
            return;
        }
        if walk && self.activities.lead(&self.moves, body) {
            return;
        }
        let Some(activity) = self.activities.walk_leaves(&self.moves, body) else {
            return;
        };
        let Some(soul) = self
            .activities
            .members(activity)
            .and_then(|m| m.iter().find(|m| m.body == body))
            .map(|m| m.soul)
        else {
            return;
        };
        let mut tree = live.frozen();
        self.activities.next = tree.next();
        let ask = Ask {
            soul,
            intent,
            at: now,
        };
        if let Err(r) = self.activities.leave(
            &mut tree,
            c,
            &mut self.moves,
            &mut self.due,
            &mut self.mint,
            ask,
            body,
            activity,
        ) {
            eprintln!("worldd: {}'s walk did not let go: {r}", show(body));
        }
        self.collect(Some((intent, soul)));
    }

    /// The places still to take (0.135 G3, `sim::activity::places`), each activity's frame set from where its members
    /// stand in `c`, on their node (`sim::index::place_of`): `(activity, body, Soul, node, point, facing)`.
    pub fn pending_places(
        &mut self,
        c: &Controller,
    ) -> Vec<(Id, Id, Id, Id, Vec3, replica::pose::Quat)> {
        self.activities.pending_places(|b| {
            c.body(b)
                .map(|m| (sim::index::place_of(m).0, m.pose.position))
        })
    }

    /// Members that have taken their places (0.135 G3), by (activity, body): an activity's moves begin once all
    /// have, at `now` on a copy of `live`. Its entries wait in [`Engine::out`].
    pub fn placed(&mut self, live: &Tree, c: &mut Controller, done: &[(Id, Id)], now: Micros) {
        // #423: one left where it stands turns to its activity's middle now.
        self.face_middles(live, c);
        if done.is_empty() {
            return;
        }
        for &(a, b) in done {
            self.activities.placed(a, b);
        }
        let mut tree = live.frozen();
        self.activities.next = tree.next();
        self.begin_moves(&mut tree, c, now);
        self.collect(None);
    }

    /// Every follow running (0.135 G2): its activity, the leader's body, the follower's body and Soul, and the width
    /// of a place beside the leader (R1, hand in hand).
    pub fn following(&self) -> Vec<(Id, Id, Id, Id, Option<i64>)> {
        self.activities.following()
    }

    /// The lifted carry whose front is `body`, if any: the first member of a carry being sampled.
    fn front_of(&self, body: Id) -> Option<Id> {
        // A carry on its way down (#5067) leads nobody.
        let carried = self.carries.iter().filter(|(_, c)| !c.lowering());
        carried.map(|(a, _)| *a).find(|a| {
            self.activities
                .members(*a)
                .and_then(|m| m.first())
                .is_some_and(|m| m.body == body)
        })
    }

    /// Each load being carried, where its carry's last sample has it, as walkers keep apart from it (moving-group rule
    /// 3, [`sim::host::Carried`]): its outline as it is held, between its ends along the carry, at its carriers' feet,
    /// moving at its last two samples' pace; seen by every walker but its own carriers.
    pub fn carried_loads(&self) -> Vec<sim::host::Carried> {
        let mut out = Vec::new();
        for (a, carry) in &self.carries {
            let (Ok(Some((f, b))), Ok((plan, _))) = (carry.ends(), carry.load.as_held()) else {
                continue;
            };
            let Some(&(t1, c1, _)) = carry.track.last() else {
                continue;
            };
            let d = [f[0] - b[0], f[1] - b[1]];
            let l = (i128::from(d[0]).pow(2) + i128::from(d[1]).pow(2)).isqrt();
            if l == 0 {
                continue;
            }
            let h = |v: i64| {
                i64::try_from(i128::from(v) * i128::from(plan.half_length) / l).unwrap_or(0)
            };
            let mid = [(f[0] + b[0]) / 2, (f[1] + b[1]) / 2];
            let ends = (
                [mid[0] + h(d[0]), mid[1] + h(d[1])],
                [mid[0] - h(d[0]), mid[1] - h(d[1])],
            );
            let velocity = match carry
                .track
                .len()
                .checked_sub(2)
                .and_then(|k| carry.track.get(k))
            {
                Some(&(t0, c0, _)) if t1 > t0 => {
                    let v = |a: i64, b: i64| {
                        i64::try_from(i128::from(b - a) * 1_000_000 / i128::from(t1 - t0))
                            .unwrap_or(0)
                    };
                    Vec3::new(v(c0.x, c1.x), 0, v(c0.z, c1.z))
                }
                _ => Vec3::ZERO,
            };
            let carriers = self
                .activities
                .members(*a)
                .unwrap_or(&[])
                .iter()
                .map(|m| m.body)
                .collect();
            out.push(sim::host::Carried::new(
                carry.board,
                carry.ground,
                ends,
                plan.half_width,
                c1.y - carry.load.carried,
                velocity,
                carriers,
            ));
        }
        out
    }

    /// Where carry `a`'s front walk to `goal` turns its crew (moving-group rule 3): the goal on its ground's plan and
    /// the carry's heading there, `heading` when the walk names one (not zero), else the heading of a pose of the
    /// carry's way (0.135 R2) whose front is within [`WAY_POSE_NEAR`] of the goal: of several, the one turned least from
    /// the carry's heading now (the next pose of a way differs by one move). A named heading more than a quarter turn
    /// from the carry's now is a quarter turn, on its side: a crew turns at most that much in one walk. None for a walk to another node, or one
    /// that names no heading and goes to no pose of a way: the crew moves without turning.
    fn turn_of(
        &self,
        a: Id,
        goal: Option<(Id, Vec3)>,
        heading: Option<[i64; 2]>,
    ) -> Option<([i64; 2], [i64; 2])> {
        let carry = self.carries.get(&a)?;
        let (node, p) = goal?;
        if node != carry.ground {
            return None;
        }
        let at = [p.x, p.z];
        let now = carry
            .ends()
            .ok()
            .flatten()
            .map(|(f, b)| [i128::from(f[0] - b[0]), i128::from(f[1] - b[1])])?;
        if let Some(h) = heading.filter(|h| {
            *h != [0, 0]
                && h.iter()
                    .all(|c| c.unsigned_abs() <= HEADING_MOST.unsigned_abs())
        }) {
            // At most a quarter turn a walk: a heading farther round is turned square across the load, on its side.
            let (x, z) = (i128::from(h[0]), i128::from(h[1]));
            if x * now[0] + z * now[1] < 0 {
                let side = if now[0] * z - now[1] * x >= 0 { 1 } else { -1 };
                let c = |v: i128| i64::try_from(v).unwrap_or(0);
                return Some((at, [c(-now[1] * side), c(now[0] * side)]));
            }
            return Some((at, h));
        }
        let unit = |v: [i128; 2]| (v[0] * v[0] + v[1] * v[1]).isqrt().max(1);
        carry
            .way
            .iter()
            .filter(|(f, b)| {
                f != b
                    && (i128::from(f[0] - at[0]).pow(2) + i128::from(f[1] - at[1]).pow(2))
                        <= i128::from(WAY_POSE_NEAR).pow(2)
            })
            .map(|(f, b)| [f[0] - b[0], f[1] - b[1]])
            .max_by_key(|h| {
                let v = [i128::from(h[0]), i128::from(h[1])];
                (v[0] * now[0] + v[1] * now[1]) * 1_000_000 / (unit(v) * unit(now))
            })
            .map(|h| (at, h))
    }

    /// Carrying together (`v2/docs/moving-group.md` rule 3): every carrier of a lifted carry whose front has walked,
    /// but the front, that keeps a place from it ([`Keeps`]): the back `span` behind the front, each side at its place
    /// from the carry's middle at the lift or take ([`Carry::sides`]); a member with no place is left out.
    pub fn carry_follows(&self) -> Vec<Keeps> {
        let mut out = Vec::new();
        for (a, led) in &self.led {
            let Some(carry) = self.carries.get(a).filter(|c| !c.lowering()) else {
                continue;
            };
            let Ok(Some((f, b))) = carry.ends() else {
                continue;
            };
            let heading = [f[0] - b[0], f[1] - b[1]];
            if heading == [0, 0] {
                continue;
            }
            // Each place from the carry's middle (#5373: kept from its leader, whoever it is): the front half its span
            // ahead, the back half behind, each side where it stood at the lift or take.
            let members = self.activities.members(*a).unwrap_or(&[]);
            let from_middle = |k: usize, body: Id| match k {
                0 => Some([carry.span / 2, 0]),
                1 => Some([-carry.span / 2, 0]),
                _ => carry
                    .sides
                    .iter()
                    .find(|(s, _)| *s == body)
                    .map(|(_, p)| *p),
            };
            let Some(lead) = members
                .iter()
                .enumerate()
                .find(|(_, m)| m.body == led.front)
                .and_then(|(k, m)| from_middle(k, m.body))
            else {
                continue;
            };
            for (k, m) in members.iter().enumerate() {
                if m.body == led.front {
                    continue;
                }
                let Some(at) = from_middle(k, m.body) else {
                    continue;
                };
                let place = [at[0] - lead[0], at[1] - lead[1]];
                out.push(Keeps {
                    activity: *a,
                    front: led.front,
                    walker: m.body,
                    soul: m.soul,
                    place,
                    heading,
                    led: *led,
                });
            }
        }
        out
    }

    /// The carrier of carry `activity` furthest off its place as `c` has its carriers stand, `lead` leading (#5441).
    fn off(&self, c: &Controller, activity: Id, lead: Option<Id>) -> Option<Off> {
        let carry = self.carries.get(&activity)?;
        let m = self.activities.members(activity)?;
        let (fb, kb) = (m.first()?.body, m.get(1)?.body);
        let (f, k) = (stands(c, fb).ok()?.1, stands(c, kb).ok()?.1);
        let at = |b: &Id| Some((*b, stands(c, *b).ok()?.1));
        let sides = carry.sides.iter().filter_map(|(b, _)| at(b)).collect();
        Some(off_place(
            (carry.span, &carry.sides),
            [(fb, f), (kb, k)],
            &sides,
            lead,
        ))
    }

    /// A carrier of led carry `activity` about to walk into a part seated on its ground (#5571, [`Seated`]): its body,
    /// a circle of [`sim::ground::HUMAN_RADIUS`] about its feet, moved on by its velocity for [`SEATED_AHEAD`] (from
    /// rest while its leader's walk is going, `walking`: at [`CREW_PACE`] toward its own place at the walk's goal), no
    /// further than it has left to that place, would meet a seated part's box within a body's height that it does not
    /// meet now, or come nearer one it already meets (so a carrier that starts beside or on one may walk off or along
    /// it, never further into it). The walk is stopped while the body is still clear: its carrier, the part and the
    /// thing that holds it.
    fn walking_into_seated(
        &self,
        c: &Controller,
        activity: Id,
        led: &Led,
        carry: &Carry,
        walking: bool,
    ) -> Option<(Id, Id, Id)> {
        self.walking_into_seated_but(c, activity, led, carry, walking, None)
    }

    /// [`Engine::walking_into_seated`], passing over part `but` (#5642: the one its walk is let through).
    fn walking_into_seated_but(
        &self,
        c: &Controller,
        activity: Id,
        led: &Led,
        carry: &Carry,
        walking: bool,
        but: Option<Id>,
    ) -> Option<(Id, Id, Id)> {
        let (_, _, _, seated) = self.fixed.get(&carry.ground)?;
        if seated.parts.is_empty() {
            return None;
        }
        let members = self.activities.members(activity)?;
        let r = sim::ground::HUMAN_RADIUS * 1000;
        // Each carrier's place at the walk's goal: the front's and the back's ends there; any other, the leader's goal.
        let ends = carry.ends().ok().flatten();
        let goal = members
            .first()
            .zip(ends)
            .and_then(|(m, now)| goal_ends(carry, led, m.body, now));
        let place = |k: usize| -> Option<[i64; 2]> {
            match (k, goal) {
                (0, Some((g, _))) => Some(g.0),
                (1, Some((g, _))) => Some(g.1),
                _ => led.goal.map(|g| [g.x, g.z]),
            }
        };
        let band = [sim::ground::BODY_LOW * 1000, sim::ground::BODY_HIGH * 1000];
        for (k, m) in members.iter().enumerate() {
            let body = c.body(m.body)?;
            let p = [body.pose.position.x, body.pose.position.z];
            let to = place(k);
            let left = to.map_or(i64::MAX, |t| plan_len([t[0] - p[0], t[1] - p[1]]));
            let v = body.linear;
            let mut ahead = [
                i128::from(v.x) * i128::from(SEATED_AHEAD) / 1_000_000,
                i128::from(v.z) * i128::from(SEATED_AHEAD) / 1_000_000,
            ];
            if ahead == [0, 0]
                && walking
                && let Some(t) = to
            {
                // From rest: its first step, toward its place there.
                let d = [t[0] - p[0], t[1] - p[1]];
                let n = i128::from(plan_len(d).max(1));
                let pace = i128::from(CREW_PACE) * i128::from(SEATED_AHEAD) / 1_000_000;
                ahead = [i128::from(d[0]) * pace / n, i128::from(d[1]) * pace / n];
            }
            let far = (ahead[0] * ahead[0] + ahead[1] * ahead[1]).isqrt();
            if far > i128::from(left) {
                ahead = [
                    ahead[0] * i128::from(left) / far,
                    ahead[1] * i128::from(left) / far,
                ];
            }
            if ahead == [0, 0] {
                continue;
            }
            let q = [p[0] + ahead[0] as i64, p[1] + ahead[1] as i64];
            for (n, quad) in seated.fixed.quads.iter().enumerate() {
                let [lo, hi] = seated.fixed.heights[n];
                if !(lo < band[1] && hi > band[0]) || but == Some(seated.parts[n].0) {
                    continue;
                }
                let (dp, dq) = (quad_distance(quad, p), quad_distance(quad, q));
                if dq < r && (dp >= r || dq < dp) {
                    let (part, holder, _) = seated.parts[n];
                    return Some((m.body, part, holder));
                }
            }
        }
        None
    }

    /// The led carries held up (#5441): its leader's walk going (`moving`, a body's move now), a carrier more than
    /// [`HELD_UP`] off its place and [`HELD_SLACK`] further off than as that walk began (it presses on something, or has
    /// fallen behind), or (#5571) a carrier about to walk into a part seated on its ground ([`Engine::walking_into_seated`]).
    /// Each: the carry, its leader's walk, the words of the walk's refusal (`souls:crew-held-up`), and the seated part
    /// it is refused for, if it is for one. Nothing is set down: the crew keeps holding its load, its carriers free to
    /// walk it another way or leave. A walk let through a part (#5642, [`Engine::may_pass`]) is not held up for it.
    pub fn held_up(
        &self,
        c: &Controller,
        tree: &Tree,
        moving: impl Fn(Id) -> Option<Id>,
    ) -> Vec<(Id, Id, String, Option<Id>)> {
        let mut out = Vec::new();
        for (a, led) in &self.led {
            let Some(carry) = self
                .carries
                .get(a)
                .filter(|c| !c.lowering() && !c.lifting())
            else {
                continue;
            };
            let walking = moving(led.front) == Some(led.walk);
            // #5571: a carrier about to walk into a seated part stops the walk (and the crew's orders, a turn finishing
            // after it included) before it does.
            let into = match &self.passes {
                None => self.walking_into_seated(c, *a, led, carry, walking),
                Some(p) => {
                    let through = p.going.get(&led.walk);
                    let through = through.filter(|g| walking && g.activity == *a);
                    // Only while the part is still where the carry was refused for it.
                    let through = through.map(|g| g.part);
                    let through =
                        through.filter(|part| p.kept.get(a).is_some_and(|k| k.part == *part));
                    self.walking_into_seated_but(c, *a, led, carry, walking, through)
                }
            };
            let off = match into {
                Some(_) => None,
                None if !walking => continue,
                None => match self.off(c, *a, Some(led.front)) {
                    Some(o) if o.over > HELD_UP.max(led.from + HELD_SLACK) => Some(o),
                    _ => continue,
                },
            };
            let (Ok((_, l)), Ok(Some((f, b)))) = (stands(c, led.front), carry.ends()) else {
                continue;
            };
            // A metre square to the load either side of where its leader stands; #5533: only those (or one further
            // aside or back) whose way keeps the load clear of every box, when its ground's geometry is read.
            let (dx, dz) = (f[0] - b[0], f[1] - b[1]);
            let n = apart(Vec3::new(dx, 0, dz), Vec3::ZERO).max(1);
            let (sx, sz) = (-dz * 1_000_000 / n, dx * 1_000_000 / n);
            let aside = self
                .fixed
                .get(&carry.ground)
                .map(|(_, _, g, _)| {
                    let bodies = crew_at(&self.activities, c, *a);
                    // #5571: points that leave the way on to the walk's goal clear.
                    let to = self
                        .activities
                        .members(*a)
                        .and_then(|m| m.first())
                        .and_then(|m| goal_ends(carry, led, m.body, (f, b)));
                    let but = carry.began_in.clone().unwrap_or_default();
                    clear_aside(g, (&carry.load, &but), (f, b), [dx, dz], (l, &bodies), to)
                })
                .filter(|p| !p.is_empty())
                .unwrap_or_else(|| vec![[l.x + sx, l.z + sz], [l.x - sx, l.z - sz]]);
            let said = match (into, off) {
                (Some((who, part, holder)), _) => format!(
                    "{} would walk into {}, seated in {}",
                    show(who),
                    show(part),
                    show(holder)
                ),
                (None, Some(o)) => off_words(&o, in_the_way(tree, carry.ground, *a, o.at, o.place)),
                (None, None) => continue,
            };
            out.push((
                *a,
                led.walk,
                format!(
                    "{said}; still held; next: carry to {} {}, then on",
                    show(*a),
                    points(&aside)
                ),
                into.map(|(_, part, _)| part),
            ));
        }
        out
    }

    /// #5658: every body whose hands are on a part now: the members of each crew that carries a load, raises or lowers
    /// a part, or holds one where it stands (its node under a thing crews carry).
    pub fn hands_on(&self, tree: &Tree) -> BTreeSet<Id> {
        let mut out = BTreeSet::new();
        for a in self.activities.ids() {
            let under = tree
                .handle(a)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.parent())
                .and_then(|p| tree.handle(p))
                .and_then(|h| tree.node(h))
                .is_some_and(|n| self.loads.contains_key(plain(n.kind().as_str())));
            if under || self.carries.contains_key(&a) || self.raising.contains_key(&a) {
                let members = self.activities.members(a).unwrap_or(&[]);
                out.extend(members.iter().map(|m| m.body));
            }
        }
        out
    }

    /// #5658: the acts whose own move outlasts an act's default time, each with its latest end, since the last call.
    pub fn long_acts(&mut self) -> Vec<(Id, Micros)> {
        std::mem::take(&mut self.long)
    }

    /// The seated-part trial (#5642) on for this process, if `on`.
    pub fn with_passes(mut self, on: bool) -> Engine {
        self.passes = on.then(Passes::default);
        self
    }

    /// Whether the seated-part trial is on here (#5642).
    pub fn passing(&self) -> bool {
        self.passes.is_some()
    }

    /// Where `part` is seated now, its place on `ground`.
    fn part_at(tree: &Tree, part: Id, ground: Id) -> Option<PartAt> {
        let h = tree.handle(part)?;
        let n = tree.node(h)?;
        let x = sim::ground::scene::xform_to(tree, h, tree.handle(ground)?).ok()?;
        Some((n.parent(), n.slot(), x.pos, x.rot))
    }

    /// Led carry `activity`'s walk `walk` was refused for seated part `part` (#5642): the part it is kept refused for,
    /// in place of any before. Nothing without the trial.
    pub fn refused_for(&mut self, tree: &Tree, activity: Id, walk: Id, part: Id) {
        let Some((passes, carry)) = self.passes.as_mut().zip(self.carries.get(&activity)) else {
            return;
        };
        passes.kept.remove(&activity);
        if let Some(at) = Engine::part_at(tree, part, carry.ground) {
            let began = carry.track.first().map_or(0, |s| s.0);
            let kept = Kept {
                part,
                walk,
                began,
                at,
            };
            passes.kept.insert(activity, kept);
        }
    }

    /// The seated-part trial's rule (#5642): the led walks to be let through now, each through the one part its carry
    /// was last refused for. A later walk than the one refused, going (`moving`) and sent by a Soul's agent (`sent`: its
    /// Soul, none for the world's or a reflex), which the check for seated parts ([`Engine::walking_into_seated`])
    /// would stop for that same part and no other, when [`Engine::clear_to_pass`] holds. What is kept is forgotten here
    /// once its carry is over or set down, its crew has put it, or its part has moved.
    pub fn may_pass(
        &mut self,
        c: &Controller,
        tree: &Tree,
        moving: impl Fn(Id) -> Option<Id>,
        sent: impl Fn(Id) -> Option<Id>,
    ) -> Vec<Pass> {
        let Some(mut passes) = self.passes.take() else {
            return Vec::new();
        };
        passes.kept.retain(|a, k| {
            self.carries.get(a).is_some_and(|carry| {
                !carry.lowering()
                    && carry.track.first().map_or(0, |s| s.0) == k.began
                    && Engine::part_at(tree, k.part, carry.ground) == Some(k.at)
            })
        });
        let mut out = Vec::new();
        for (a, led) in &self.led {
            let Some((kept, carry)) = passes.kept.get(a).zip(
                self.carries
                    .get(a)
                    .filter(|c| !c.lowering() && !c.lifting()),
            ) else {
                continue;
            };
            let part = kept.part;
            let stopped = |but| {
                self.walking_into_seated_but(c, *a, led, carry, true, but)
                    .map(|i| i.1)
            };
            if led.walk != kept.walk
                && !passes.going.contains_key(&led.walk)
                && moving(led.front) == Some(led.walk)
                && stopped(None) == Some(part)
                && stopped(Some(part)).is_none()
                && let Some(soul) = sent(led.walk)
                && let Some(carriers) = self.clear_to_pass(tree, *a, led, carry, part)
            {
                out.push(Pass {
                    activity: *a,
                    walk: led.walk,
                    leader: led.front,
                    soul,
                    part,
                    carriers,
                });
                self.pass_not.remove(a);
            } else if !passes.going.contains_key(&led.walk) {
                // #5658: not let through: the first condition that does not hold, as one fixed word, said once each
                // time it changes for this crew ([`PASS_NOT`]). Read-only: the conditions above decide alone.
                let why = if led.walk == kept.walk {
                    "the-refused-walk-itself"
                } else if moving(led.front) != Some(led.walk) {
                    "leader-not-on-this-walk"
                } else if stopped(None) != Some(part) {
                    "not-stopped-by-the-kept-part"
                } else if stopped(Some(part)).is_some() {
                    "another-part-in-the-way"
                } else if sent(led.walk).is_none() {
                    "no-agent-sent-it"
                } else {
                    self.clear_to_pass_or(tree, *a, led, carry, part)
                        .err()
                        .unwrap_or("none")
                };
                if self.pass_not.get(a) != Some(&(why, part)) {
                    self.pass_not.insert(*a, (why, part));
                    // its time: the carry's last sample's
                    let at = carry.track.last().map_or(0, |s| s.0);
                    self.out
                        .push(pass_not_entry(carry.ground, at, *a, part, why));
                }
            }
        }
        // #5658: and each led walk whose load has met only a part's own box ([`Engine::load_met`]): let through from
        // here to its end, its carriers at the same pace, when a Soul's agent sent it.
        for (a, led) in &self.led {
            let carry = self.carries.get(a).filter(|c| !c.lowering() && !c.lifting());
            if let Some(carry) = carry
                && self.load_met.contains_key(a)
                && !passes.going.contains_key(&led.walk)
                && !out.iter().any(|p: &Pass| p.walk == led.walk)
                && moving(led.front) == Some(led.walk)
                && let Some(soul) = sent(led.walk)
                && let Some(members) = self.activities.members(*a)
            {
                out.push(Pass {
                    activity: *a,
                    walk: led.walk,
                    leader: led.front,
                    soul,
                    part: carry.board,
                    carriers: members.iter().map(|m| m.body).collect(),
                });
            }
        }
        self.passes = Some(passes);
        out
    }

    /// Whether led carry `activity`'s walk may go through seated part `part` (#5642): its carriers, when
    /// (a) none of their places at the walk's end is within a body's radius of the part's boxes, (b) the part has no
    /// floor, stair or ladder of its own, nor a door's place, and is one walked over for its height alone
    /// ([`walked_over`]), and (c) the load's straight way from where its carriers
    /// hold it to where they hold it at the walk's end is clear of every box, the seated parts' included
    /// ([`swing_clear`]). Not for a walk with no goal on its ground, or led by neither end: where its carriers end is
    /// not known.
    fn clear_to_pass(
        &self,
        tree: &Tree,
        activity: Id,
        led: &Led,
        carry: &Carry,
        part: Id,
    ) -> Option<Vec<Id>> {
        self.clear_to_pass_or(tree, activity, led, carry, part).ok()
    }

    /// [`Engine::clear_to_pass`], or the first of its conditions that does not hold, as one fixed word (#5658).
    fn clear_to_pass_or(
        &self,
        tree: &Tree,
        activity: Id,
        led: &Led,
        carry: &Carry,
        part: Id,
    ) -> Result<Vec<Id>, &'static str> {
        led.goal.ok_or("walk-has-no-goal")?;
        let (_, _, _, seated) = self.fixed.get(&carry.ground).ok_or("ground-not-read")?;
        let members = self.activities.members(activity).ok_or("crew-gone")?;
        let two = members.first().zip(members.get(1)).ok_or("crew-under-two")?;
        let (front, back) = (two.0.body, two.1.body);
        if led.front != front && led.front != back {
            return Err("led-by-neither-end");
        }
        let now = carry.ends().ok().flatten().ok_or("load-not-placed")?;
        let (end, leads) = goal_ends(carry, led, front, now).ok_or("ends-at-goal-not-known")?;
        // (a)
        let h = [end.0[0] - end.1[0], end.0[1] - end.1[1]];
        let mid = [(end.0[0] + end.1[0]) / 2, (end.0[1] + end.1[1]) / 2];
        let mut boxes = (0..seated.parts.len()).filter(|n| seated.parts[*n].0 == part);
        let near = |p: [i64; 2], n: usize| {
            quad_distance(&seated.fixed.quads[n], p) <= sim::ground::HUMAN_RADIUS * 1000
        };
        let mut places = vec![end.0, end.1];
        for m in members.iter().skip(2) {
            let (_, at) = carry
                .sides
                .iter()
                .find(|(b, _)| *b == m.body)
                .ok_or("side-not-placed")?;
            let d = on_plan(*at, h);
            places.push([mid[0] + d[0], mid[1] + d[1]]);
        }
        if boxes.any(|n| places.iter().any(|p| near(*p, n))) {
            return Err("an-end-place-is-at-the-part");
        }
        // (b)
        let h = tree.handle(part).ok_or("part-gone")?;
        if leads_on(tree, h) {
            return Err("part-has-a-floor-or-way-of-its-own");
        }
        // Nothing that might be a wall or a fence: only a part walked over for its height alone, as it is seated.
        let kind = tree.node(h).ok_or("part-gone")?;
        let kind = plain(kind.kind().as_str()).to_owned();
        let entries = self.entries.obj().ok_or("kinds-not-read")?.iter().map(|(_, e)| e);
        let mut of = entries.filter(|e| e.get("kind").and_then(Json::str) == Some(kind.as_str()));
        let (entry, other) = (of.next(), of.next());
        let ground = tree.handle(carry.ground).ok_or("ground-gone")?;
        let turn = sim::ground::scene::xform_to(tree, h, ground)
            .ok()
            .ok_or("part-not-placed")?;
        if other.is_some() || !walked_over(entry, turn.rot) {
            return Err("part-not-walked-over-for-its-height");
        }
        // (c)
        let but = carry.began_in.clone().unwrap_or_default();
        // #5658: clear of everything fixed that is not a part's box. Through the parts it goes, slowly.
        if !swing_clear(&seated.hard, &carry.load, now, end, leads, &but) {
            return Err("load-would-meet-something-fixed");
        }
        Ok(members.iter().map(|m| m.body).collect())
    }

    /// `pass` is let through (#5642), until [`Engine::pass_over`].
    pub fn pass(&mut self, pass: Pass) {
        if let Some(p) = self.passes.as_mut() {
            p.going.insert(pass.walk, pass);
        }
    }

    /// Walk `walk` has ended (#5642): the pass it was let through, over now, if it was, its carriers only those no
    /// other pass still holds to its pace.
    pub fn pass_over(&mut self, walk: Id) -> Option<Pass> {
        let going = &mut self.passes.as_mut()?.going;
        let mut pass = going.remove(&walk)?;
        pass.carriers
            .retain(|b| !going.values().any(|g| g.carriers.contains(b)));
        Some(pass)
    }

    /// The walks let through now (#5642), each with the body that walks it: its crew may be over.
    pub fn passes_going(&self) -> Vec<(Id, Id)> {
        let going = self.passes.iter().flat_map(|p| p.going.values());
        going.map(|g| (g.walk, g.leader)).collect()
    }

    /// The led carries that are over (set down, put, or broken off) since the last call, forgotten here: for each that
    /// broke off, its front's body, its walk and why (`souls:partner-left`, `souls:carriers-apart`,
    /// `souls:carry-blocked`), so the whole group stops with that one reason.
    pub fn led_over(&mut self) -> Vec<(Id, Id, &'static str, Option<String>)> {
        // A carry on its way down (#5067) is over for its front: its walk stops now, not when the load rests.
        let over: Vec<Id> = self
            .led
            .keys()
            .filter(|a| self.carries.get(a).is_none_or(|c| c.lowering()))
            .copied()
            .collect();
        let mut out = Vec::new();
        for a in over {
            let Some(led) = self.led.remove(&a) else {
                continue;
            };
            if let Some(why) = self.broke.remove(&a) {
                out.push((led.front, led.walk, why, self.broke_said.remove(&a)));
            }
        }
        self.broke.retain(|a, _| self.led.contains_key(a));
        self.broke_said.retain(|a, _| self.led.contains_key(a));
        out
    }

    /// The entries written since the last call, in order, to be numbered and applied.
    pub fn out(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.out)
    }

    /// The start's bay waits (#5374), and those after a creator's edit (E209), each to be written in a part of its
    /// own, never with the tick's other entries.
    pub fn start_waits(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.waits)
    }

    /// A creator's edit was committed (E209): at the next tick, every assembly whose facts it changed has them written
    /// ([`crate::assembly::Assembly::facts`]).
    pub fn edited(&mut self) {
        self.edited = true;
    }
}

/// How far a carrier of a led carry may be off its place before its leader's walk is stopped, the crew left holding
/// its load (#5441): half the break's ([`sim::activity::carry::STRETCH`]).
pub const HELD_UP: i64 = sim::activity::carry::STRETCH / 2;
/// How much further off its place than as its walk began a carrier may fall before that walk is held up (#5441): a
/// crew that starts a walk already off (held up, say, and now stepping aside) is stopped only if it falls further
/// behind, not by its first tick's lag.
pub const HELD_SLACK: i64 = 100_000;
/// How far ahead a led carry's carriers are looked for a seated part they are about to walk into (#5571): 0.1 s of
/// their walk, two ticks at 20 a second, so a walk at any pace a crew walks is stopped while every body is clear.
pub const SEATED_AHEAD: Micros = 100_000;
/// The pace a crew's carrier is looked ahead at from rest (#5571, [`Engine::walking_into_seated`]), µm a second: a walk's.
pub const CREW_PACE: i64 = 1_400_000;

/// #5658: the event of a load that came to rest within a body's radius of a Soul's middle.
pub const LANDED_ON: &str = "souls:landed-on";

/// #5658: a load come to rest on the ground, however it came down: what [`landings`] reads. `how` is the fixed word of
/// the code path that brought it down: `carry:set-down` (someone's order), a broken carry's own word
/// (`souls:carry-blocked`, `souls:carriers-apart`, `souls:partner-left`, `souls:world-restarted`),
/// `activity:leave` (its last carrier's leave), `part:unseat` (a seated part laid down), `part:lower` (a part
/// lowered to lying), or `souls:set-down` where no path said. `crew`: its members' bodies as it landed.
pub(crate) struct Rested {
    crew: Id,
    load: Id,
    ground: Id,
    outline: Option<sim::activity::carry::Quad>,
    members: Vec<Id>,
    how: &'static str,
}

impl Rested {
    /// `carry`'s load where its last sample has it: its outline on the plan from its carriers' ends and the load's
    /// own half length and half width (none when it has no sample).
    pub(crate) fn of(carry: &Carry, members: Vec<Id>, how: &'static str) -> Rested {
        let outline = carry.ends().ok().flatten().map(|(f, b)| {
            let d = [f[0] - b[0], f[1] - b[1]];
            let l = plan_len(d).max(1);
            let part = |v: i64, by: i64| (i128::from(v) * i128::from(by) / i128::from(l)) as i64;
            let (hl, hw) = (carry.load.half_length, carry.load.half_width);
            let mid = [(f[0] + b[0]) / 2, (f[1] + b[1]) / 2];
            let (u, n) = (
                [part(d[0], hl), part(d[1], hl)],
                [part(-d[1], hw), part(d[0], hw)],
            );
            [
                [mid[0] + u[0] + n[0], mid[1] + u[1] + n[1]],
                [mid[0] + u[0] - n[0], mid[1] + u[1] - n[1]],
                [mid[0] - u[0] - n[0], mid[1] - u[1] - n[1]],
                [mid[0] - u[0] + n[0], mid[1] - u[1] + n[1]],
            ]
        });
        Rested {
            crew: carry.activity,
            load: carry.board,
            ground: carry.ground,
            outline,
            members,
            how,
        }
    }
}

/// The bodies in crew `a` now (none when it is gone).
pub(crate) fn crew_bodies(activities: &Activities, a: Id) -> Vec<Id> {
    activities
        .members(a)
        .map_or_else(Vec::new, |m| m.iter().map(|m| m.body).collect())
}

/// #5658: the one record of a load come to rest within a body's radius (280 mm) of any Soul's middle, the crew's own
/// carriers too ([`LANDED_ON`]): one entry for each such body. The same rule for every way down; it moves nothing.
pub(crate) fn landings(c: &Controller, r: &Rested, now: Micros) -> Vec<Effect> {
    let Some(q) = r.outline else {
        return Vec::new();
    };
    c.bodies()
        .filter_map(|m| {
            let (g, at) = stands(c, m.id).ok()?;
            let off = quad_distance(&q, [at.x, at.z]);
            (g == r.ground && off < sim::ground::HUMAN_RADIUS * 1000).then(|| {
                let own = r.members.contains(&m.id);
                landed_on_entry(r.ground, now, r.crew, r.load, m.id, off, r.how, own)
            })
        })
        .collect()
}

/// The world's record of a load come to rest on or against a Soul (#5658), on `ground` at `at`: fields 1 the crew, 2
/// the load, 3 the body, 4 how far the body's middle is from the load's outline on the plan, µm (0 under it), 5 how
/// it came down ([`Rested`]'s fixed word), 6 whether the body was in that crew as it landed (1) or not (0). Fields 5
/// and 6 change no count: every body within the radius is one record.
#[allow(clippy::too_many_arguments)]
fn landed_on_entry(
    ground: Id,
    at: Micros,
    crew: Id,
    load: Id,
    body: Id,
    off: i64,
    how: &str,
    own: bool,
) -> Effect {
    let fields = BTreeMap::from([
        (1, crew.to_value()),
        (2, load.to_value()),
        (3, body.to_value()),
        (4, Value::Uint(u64::try_from(off).unwrap_or(0))),
        (5, Value::Bytes(how.as_bytes().to_vec())),
        (6, Value::Uint(u64::from(own))),
    ]);
    Effect {
        envelope: replica::effects::Envelope {
            sequence: 0,
            at,
            cause: Cause::World,
            actor: Actor::World,
            audience: replica::world_model::Audience::Everyone,
            node: ground,
        },
        body: replica::effects::Body::Changes(Vec::new()),
        events: Some(vec![replica::effects::Event {
            name: Name::new(LANDED_ON).unwrap_or_else(|| unreachable!("a name")),
            fields,
            changes: Vec::new(),
            rest: replica::effects::Rest::new(),
        }]),
        rest: replica::effects::Rest::new(),
    }
}

/// #5658: the event of a held-up crew's walk not let through its kept part: which condition did not hold.
pub const PASS_NOT: &str = "souls:pass-not";

/// The world's record of a held-up crew not let through (#5658), on `ground` at `at`: fields 1 the crew, 2 the
/// first condition that did not hold (one fixed word of [`Engine::may_pass`] or [`Engine::clear_to_pass_or`]), 3 the
/// part it was held up by. Said once each time the word or the part changes for that crew. It decides nothing.
fn pass_not_entry(ground: Id, at: Micros, crew: Id, part: Id, why: &str) -> Effect {
    let fields = BTreeMap::from([
        (1, crew.to_value()),
        (2, Value::Bytes(why.as_bytes().to_vec())),
        (3, part.to_value()),
    ]);
    Effect {
        envelope: replica::effects::Envelope {
            sequence: 0,
            at,
            cause: Cause::World,
            actor: Actor::World,
            audience: replica::world_model::Audience::Everyone,
            node: ground,
        },
        body: replica::effects::Body::Changes(Vec::new()),
        events: Some(vec![replica::effects::Event {
            name: Name::new(PASS_NOT).unwrap_or_else(|| unreachable!("a name")),
            fields,
            changes: Vec::new(),
            rest: replica::effects::Rest::new(),
        }]),
        rest: replica::effects::Rest::new(),
    }
}

/// #5658: the event of a job's move let through a part's own box ([`through_entry`]).
pub const THROUGH: &str = "souls:through";

/// The world's record of one move of a job let through a part's own box (#5658), on `ground` at `at`: only ever with
/// passing on ([`Engine::passing`]). Its event's fields: 1 the crew, 2 how (`raise`, `take`), 3 the part
/// moved, 4 from and 5 to (each [x, y, z] µm on the ground), 6 how long the move is, µs. A crew's walk let through is
/// [`PASS`]'s record. (No put is let through: a part is carried to its place, and put from a step.)
fn through_entry(
    ground: Id,
    at: Micros,
    crew: Id,
    how: &str,
    part: Id,
    (from, to): (Vec3, Option<Vec3>),
    span: Micros,
) -> Effect {
    let int = |v: i64| match u64::try_from(v) {
        Ok(n) => Value::Uint(n),
        Err(_) => Value::Nint(v.unsigned_abs() - 1),
    };
    let point = |p: Vec3| Value::Array(vec![int(p.x), int(p.y), int(p.z)]);
    let mut fields = BTreeMap::from([
        (1, crew.to_value()),
        (2, Value::Bytes(how.as_bytes().to_vec())),
        (3, part.to_value()),
        (4, point(from)),
        (6, int(span)),
    ]);
    if let Some(to) = to {
        fields.insert(5, point(to));
    }
    Effect {
        envelope: replica::effects::Envelope {
            sequence: 0,
            at,
            cause: Cause::World,
            actor: Actor::World,
            audience: replica::world_model::Audience::Everyone,
            node: ground,
        },
        body: replica::effects::Body::Changes(Vec::new()),
        events: Some(vec![replica::effects::Event {
            name: Name::new(THROUGH).unwrap_or_else(|| unreachable!("a name")),
            fields,
            changes: Vec::new(),
            rest: replica::effects::Rest::new(),
        }]),
        rest: replica::effects::Rest::new(),
    }
}

/// The most a carrier walks at while its crew's walk is let through a seated part (#5642), µm a second.
pub const PASS_PACE: i64 = 300_000;
/// The events of a crew's walk let through a seated part, and of its end ([`Pass::entry`]).
pub const PASS: &str = "souls:pass";
pub const PASSED: &str = "souls:passed";

/// Whether a part whose kind's entry is `entry`, seated turned `turn`, is walked over only for its height (#5642): it
/// is lower than the height a thing gets a box at ([`replica::kinds::place::FLAT`]) as it is seated, and its kind gives
/// it none for that limit alone ([`replica::kinds::place::Geometry::outlines`]), never because the entry states boxes
/// of its own (a list the engine cannot read gives none, `replica::kinds::defined::solids_of`). Anything that cannot be
/// read is not.
fn walked_over(entry: Option<&Json>, turn: replica::pose::Quat) -> bool {
    use replica::kinds::place::{FLAT, Geometry};
    let Some(g) = entry.and_then(|e| e.get("geometry")) else {
        return false;
    };
    let bounds = g.get("bounds_mm").and_then(Json::arr).and_then(|b| {
        let side = |v: &Json| match v {
            Json::Int(n) => i64::try_from(*n).ok().filter(|n| (1..=1_000_000).contains(n)),
            _ => None,
        };
        <[i64; 3]>::try_from(b.iter().map(side).collect::<Option<Vec<_>>>()?).ok()
    });
    let Some(bounds_mm) = bounds.filter(|_| g.get("solids_mm").is_none()) else {
        return false;
    };
    let geometry = Geometry {
        bounds_mm,
        front: false,
    };
    if geometry.outlines().walk.is_some() {
        return false;
    }
    // As it is seated: how far its turned corners are apart up and down.
    let [w, h, d] = bounds_mm.map(|s| s * 1000);
    let mut up = (i64::MAX, i64::MIN);
    for k in 0..8 {
        let at = |bit: i64, s: i64| if k & bit == 0 { 0 } else { s };
        let Ok(p) = turn.rotate(Vec3::new(at(1, w), at(2, h), at(4, d))) else {
            return false;
        };
        up = (up.0.min(p.y), up.1.max(p.y));
    }
    up.1 - up.0 < FLAT * 1000
}

/// Whether `part`, or what is part of it (a node under it that is in none of its slots), is a floor, a stair or a
/// ladder, or a door or its doorway: a way that a Soul takes, never one to walk a body through (#5642).
fn leads_on(tree: &Tree, part: Handle) -> bool {
    use sim::ground::scene::{
        F_DOORWAYS, F_OPEN_DOOR_LINK, F_SURFACES, F_WATER_LEVEL, F_WHILE_JOINED,
    };
    const WAYS: [u64; 6] = [
        F_SURFACES,
        F_WHILE_JOINED,
        sim::links::F_STAIRS,
        F_DOORWAYS,
        F_OPEN_DOOR_LINK,
        F_WATER_LEVEL,
    ];
    let mut stack = vec![part];
    while let Some(h) = stack.pop() {
        // Not known: not one to walk through.
        let (Some(n), Some(under)) = (tree.node(h), tree.children(h)) else {
            return true;
        };
        if WAYS.iter().any(|f| n.fields().contains_key(f)) {
            return true;
        }
        stack.extend(
            under
                .iter()
                .filter(|u| tree.node(**u).is_none_or(|n| n.slot().is_none())),
        );
    }
    false
}

/// The length of `v` on the plan, µm.
fn plan_len(v: [i64; 2]) -> i64 {
    let (x, z) = (i128::from(v[0]), i128::from(v[1]));
    i64::try_from((x * x + z * z).isqrt()).unwrap_or(i64::MAX)
}

/// How far `p` is from the convex quad `q` on the plan, µm: 0 inside it or on its edge.
fn quad_distance(q: &sim::activity::carry::Quad, p: [i64; 2]) -> i64 {
    if sim::ground::scene::within(q, p, 0) {
        return 0;
    }
    (0..4)
        .map(|k| {
            let (a, b) = (q[k], q[(k + 1) % 4]);
            let d = [i128::from(b[0] - a[0]), i128::from(b[1] - a[1])];
            let w = [i128::from(p[0] - a[0]), i128::from(p[1] - a[1])];
            let dd = (d[0] * d[0] + d[1] * d[1]).max(1);
            let t = (w[0] * d[0] + w[1] * d[1]).clamp(0, dd);
            let e = [w[0] - d[0] * t / dd, w[1] - d[1] * t / dd];
            i64::try_from((e[0] * e[0] + e[1] * e[1]).isqrt()).unwrap_or(i64::MAX)
        })
        .min()
        .unwrap_or(i64::MAX)
}

/// A carrier of a carry off its place (#5441): its body, how far off (µm: an end, its distance from the other end
/// against the span at the lift or take, as [`Carry::stretched`] reads it; a side, from its place then, as
/// [`Carry::side_apart`]), where it stands and where its place is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Off {
    pub who: Id,
    pub over: i64,
    pub at: Vec3,
    pub place: Vec3,
}

/// The carrier of a carry furthest off its place: the end that does not lead (`lead`; the back when none does), or a
/// side; `span` and `placed` the carry's span and its sides' places at the lift or take ([`Carry::sides`]), its ends
/// `(body, where it stands)`, its sides where they stand.
fn off_place(
    (span, placed): (i64, &[(Id, [i64; 2])]),
    [(fb, f), (kb, k)]: [(Id, Vec3); 2],
    sides: &BTreeMap<Id, Vec3>,
    lead: Option<Id>,
) -> Off {
    // Each carrier's place in the carry's frame (`[along, across]` from its middle, as `Engine::carry_follows` keeps
    // it), and where its place is now: kept from the leader as `carry_follows` keeps it; with none leading, from the
    // ends' middle.
    let h = [f.x - k.x, f.z - k.z];
    let mut all: Vec<(Id, Vec3, [i64; 2])> = vec![(fb, f, [span / 2, 0]), (kb, k, [-span / 2, 0])];
    all.extend(
        placed
            .iter()
            .filter_map(|(b, was)| Some((*b, *sides.get(b)?, *was))),
    );
    let (from, at0) = match all.iter().find(|c| Some(c.0) == lead) {
        Some(&(_, at, p)) => (p, [at.x, at.z]),
        None => ([0, 0], [(f.x + k.x) / 2, (f.z + k.z) / 2]),
    };
    let place = |p: [i64; 2], y: i64| {
        let o = on_plan([p[0] - from[0], p[1] - from[1]], h);
        Vec3::new(at0[0] + o[0], y, at0[1] + o[1])
    };
    // How far off: an end, its distance from the other against the span ([`Carry::stretched`]); the end named is the
    // one further from its place (the back with none leading). A side, its drift from its place ([`Carry::side_apart`]).
    let ends: Vec<_> = all[..2].iter().filter(|c| Some(c.0) != lead).collect();
    let end = ends
        .iter()
        .max_by_key(|c| (apart(c.1, place(c.2, c.1.y)), c.0 == kb))
        .map(|&&(who, at, p)| Off {
            who,
            over: (apart(f, k) - span).abs(),
            at,
            place: place(p, at.y),
        });
    let side = |&(who, at, was): &(Id, Vec3, [i64; 2])| {
        let now = Carry::place_of(f, k, at);
        let over = apart(Vec3::new(now[0], 0, now[1]), Vec3::new(was[0], 0, was[1]));
        Off {
            who,
            over,
            at,
            place: place(was, at.y),
        }
    };
    let worst = all[2..]
        .iter()
        .filter(|c| Some(c.0) != lead)
        .map(side)
        .max_by_key(|o| o.over);
    match (end, worst) {
        (Some(e), Some(w)) if w.over > e.over => w,
        (Some(e), _) => e,
        (None, Some(w)) => w,
        (None, None) => side(&all[0]),
    }
}

/// The thing on `ground` (not `but`, the carry's own node with its load) whose boxes a carrier at `at` meets on its
/// side toward `place`, within a body's radius and 0.1 m (#5441): what holds it off its place, when it is fixed. Its
/// subtree's boxes count as its own (a frame in a stand is the stand's).
/// How high above a carrier's feet a box is in its way (#5441, [`in_the_way`]), µm: lower than the walkers' band
/// ([`sim::ground::BODY_LOW`], for a load's way), since the walkers' cut holds a body off a frame stand's 0.1 m base (the
/// strangers' back stood still at the stand's face plus a body's radius, tick after tick).
const STEP_OVER: i64 = 50_000;

fn in_the_way(tree: &Tree, ground: Id, but: Id, at: Vec3, place: Vec3) -> Option<Id> {
    let gh = tree.handle(ground)?;
    // A box a body's radius and 0.1 m each side of a point half that ahead of it, toward its place: what it presses on
    // as it is held off (a box beside it counts; one behind it, beyond half its radius, does not).
    let (r, d) = (sim::ground::HUMAN_RADIUS * 1000 + 100_000, apart(at, place));
    if d == 0 {
        return None;
    }
    let (x, z) = (
        at.x + (place.x - at.x) * r / (2 * d),
        at.z + (place.z - at.z) * r / (2 * d),
    );
    let probe = [
        [x - r, z - r],
        [x + r, z - r],
        [x + r, z + r],
        [x - r, z + r],
    ];
    tree.children(gh)?.iter().find_map(|h| {
        let id = tree.node(*h)?.id();
        let solids = sim::ground::scene::solids_under(tree, *h, gh).ok()?;
        let heights = solids.iter().map(|s| [s.y0 - at.y, s.y1 - at.y]).collect();
        let g = Fixed::with_heights(solids.iter().map(|s| s.ring).collect(), heights);
        let band = [STEP_OVER, sim::ground::BODY_HIGH * 1000];
        (id != but && g.hit_but(&probe, band, &[]).is_some()).then_some(id)
    })
}

/// A carry's two ends on the plan, `(front, back)` µm.
type Ends = ([i64; 2], [i64; 2]);

/// What a carry stopped by fixed geometry meets (#5533): the thing on its ground (not the carry itself) whose boxes the
/// load's way from carriers at `from` to `to` meets, as [`sim::activity::carry::way`] checks it, `floor` the carriers'
/// feet; and the leader's points (`lead`, where it stands) a metre, then two, either side of that way or back along it,
/// whose way the load, carried from where it was set down, keeps clear of every box: at most two, nearest first.
fn blocked_by(
    tree: &Tree,
    (fixed, seated): (&Fixed, &Seated),
    carry: &Carry,
    (from, to, floor): (Ends, Ends, i64),
    lead: Option<&(Vec3, Vec<[i64; 2]>)>,
    goal: Option<(Ends, bool)>,
) -> (Option<Id>, Vec<[i64; 2]>) {
    use sim::activity::carry::way;
    let but = carry.began_in.clone().unwrap_or_default();
    // #5571: a part seated on the ground, by the thing that holds it (its assembly).
    let part = || {
        seated
            .parts
            .iter()
            .enumerate()
            .find_map(|(k, (_, holder, [y0, y1]))| {
                let g = Fixed::with_heights(
                    vec![seated.fixed.quads[k]],
                    vec![[y0 - floor, y1 - floor]],
                );
                (*holder != carry.activity && way(&g, &carry.load, from, to, &but).is_err())
                    .then_some(*holder)
            })
    };
    let thing = tree.handle(carry.ground).and_then(|gh| {
        tree.children(gh)?.iter().find_map(|h| {
            let id = tree.node(*h)?.id();
            let solids = sim::ground::scene::solids_under(tree, *h, gh).ok()?;
            let heights = solids
                .iter()
                .map(|s| [s.y0 - floor, s.y1 - floor])
                .collect();
            let g = Fixed::with_heights(solids.iter().map(|s| s.ring).collect(), heights);
            (id != carry.activity && way(&g, &carry.load, from, to, &but).is_err()).then_some(id)
        })
    });
    let thing = thing.or_else(part);
    let Some((l, bodies)) = lead else {
        return (thing, Vec::new());
    };
    // The way the load was going (its heading when it did not move).
    let mid = |e: Ends| [(e.0[0] + e.1[0]) / 2, (e.0[1] + e.1[1]) / 2];
    let (m0, m1) = (mid(from), mid(to));
    let mut u = [m1[0] - m0[0], m1[1] - m0[1]];
    if u == [0, 0] {
        u = [from.0[0] - from.1[0], from.0[1] - from.1[1]];
    }
    (
        thing,
        clear_aside(fixed, (&carry.load, &but), from, u, (*l, bodies), goal),
    )
}

/// Where each of crew `activity`'s carriers stands, on the plan (µm).
fn crew_at(acts: &Activities, c: &Controller, activity: Id) -> Vec<[i64; 2]> {
    acts.members(activity)
        .unwrap_or(&[])
        .iter()
        .filter_map(|m| stands(c, m.body).ok())
        .map(|(_, p)| [p.x, p.z])
        .collect()
}

/// The leader's points (it stands at `l`) a metre, then two, either side of `u` (a way on the plan) or back along it,
/// whose way the load, its carriers at `from` moved with it, keeps clear of `fixed` but what it began in, as
/// [`sim::activity::carry::way`] checks it, and each of its carriers (standing at `bodies`) walks clear of every box a
/// body meets (#5533): at most two, nearest first. With `to`, where the carriers stand at the goal of the leader's walk
/// and whether the front leads ([`goal_ends`]), only points from which the load's way on to that goal is clear too
/// ([`swing_clear`]); after those aside, the points a metre to three short of the goal or either side of its line
/// (#5571: a point that clears the step but not the way on to a slot leads back to the same refusal). With none such,
/// the points whose step alone is clear, as before.
fn clear_aside(
    fixed: &Fixed,
    (load, but): (&Load, &[sim::activity::carry::Quad]),
    from: Ends,
    u: [i64; 2],
    (l, bodies): (Vec3, &[[i64; 2]]),
    to: Option<(Ends, bool)>,
) -> Vec<[i64; 2]> {
    let unit = |u: [i64; 2]| {
        let n = apart(Vec3::new(u[0], 0, u[1]), Vec3::ZERO).max(1);
        [u[0] * 1_000_000 / n, u[1] * 1_000_000 / n]
    };
    let u = unit(u);
    let mid = |e: Ends| [(e.0[0] + e.1[0]) / 2, (e.0[1] + e.1[1]) / 2];
    // Each candidate: how far the crew moves, as the leader's point moves.
    let mut moves: Vec<[i64; 2]> = Vec::new();
    for m in [1, 2] {
        for d in [[-u[1], u[0]], [u[1], -u[0]], [-u[0], -u[1]]] {
            moves.push([d[0] * m, d[1] * m]);
        }
    }
    if let Some((goal, _)) = to {
        // Short of the goal along its line, or beside it, the load as it is held now.
        let g = unit([goal.0[0] - goal.1[0], goal.0[1] - goal.1[1]]);
        let (gm, fm) = (mid(goal), mid(from));
        for m in [1, 2, 3] {
            for d in [[-g[0], -g[1]], [-g[1], g[0]], [g[1], -g[0]]] {
                moves.push([gm[0] + d[0] * m - fm[0], gm[1] + d[1] * m - fm[1]]);
            }
        }
    }
    let step_clear = |d: [i64; 2]| {
        let shifted = (
            [from.0[0] + d[0], from.0[1] + d[1]],
            [from.1[0] + d[0], from.1[1] + d[1]],
        );
        // A body's way: its square swept from where it stands to `d` on (a hair inside its radius, so a body that
        // stands against a box is not held to meet it).
        let r = sim::ground::HUMAN_RADIUS * 1000 - 10_000;
        let n = apart(Vec3::new(d[0], 0, d[1]), Vec3::ZERO).max(1);
        let (v, w) = ([d[0] * r / n, d[1] * r / n], [-d[1] * r / n, d[0] * r / n]);
        let walks = |p: &[i64; 2]| {
            let (a, b) = (*p, [p[0] + d[0], p[1] + d[1]]);
            let q = [
                [a[0] - v[0] - w[0], a[1] - v[1] - w[1]],
                [b[0] + v[0] - w[0], b[1] + v[1] - w[1]],
                [b[0] + v[0] + w[0], b[1] + v[1] + w[1]],
                [a[0] - v[0] + w[0], a[1] - v[1] + w[1]],
            ];
            fixed.hit(&q).is_none()
        };
        (bodies.iter().all(walks)
            && sim::activity::carry::way(fixed, load, from, shifted, but).is_ok())
        .then_some(shifted)
    };
    let aside = |on: bool| {
        let mut out = Vec::new();
        for d in &moves {
            if out.len() >= 2 {
                break;
            }
            let Some(shifted) = step_clear(*d) else {
                continue;
            };
            let on_ok = match to {
                Some((goal, front)) if on => swing_clear(fixed, load, shifted, goal, front, but),
                _ => true,
            };
            if on_ok {
                out.push([l.x + d[0], l.z + d[1]]);
            }
        }
        out
    };
    match to {
        Some(_) => {
            let on = aside(true);
            if on.is_empty() { aside(false) } else { on }
        }
        // As before #5571: a metre or two aside or back.
        None => aside(false),
    }
}

/// Whether led carry `carry`'s load, its carriers at `from`, is carried clear of `fixed` (but `but`) to where they
/// stand at `to` as a crew walk takes it (#5571): the leader's end (the front, if `front`) straight there, the load's
/// heading turned with it from its heading now to its heading there, each piece checked as
/// [`sim::activity::carry::way`] checks a step.
fn swing_clear(
    fixed: &Fixed,
    load: &Load,
    from: Ends,
    to: Ends,
    front: bool,
    but: &[sim::activity::carry::Quad],
) -> bool {
    let (p0, p1) = if front {
        (from.0, to.0)
    } else {
        (from.1, to.1)
    };
    let h = |e: Ends| [e.0[0] - e.1[0], e.0[1] - e.1[1]];
    let (h0, h1) = (h(from), h(to));
    // More than a quarter turn is no crew walk's (`Engine::turn_of`), and the blend below would pass through nothing.
    if i128::from(h0[0]) * i128::from(h1[0]) + i128::from(h0[1]) * i128::from(h1[1]) <= 0 {
        return false;
    }
    let len = |v: [i64; 2]| apart(Vec3::new(v[0], 0, v[1]), Vec3::ZERO);
    let span = len(h0).max(1);
    let far = len([p1[0] - p0[0], p1[1] - p0[1]]) + len([h1[0] - h0[0], h1[1] - h0[1]]);
    let n = (far / 250_000).clamp(1, 80);
    let lerp =
        |a: i64, b: i64, k: i64| a + (i128::from(b - a) * i128::from(k) / i128::from(n)) as i64;
    let at = |k: i64| {
        let p = [lerp(p0[0], p1[0], k), lerp(p0[1], p1[1], k)];
        let v = [lerp(h0[0], h1[0], k), lerp(h0[1], h1[1], k)];
        let m = len(v).max(1);
        let v = [
            (i128::from(v[0]) * i128::from(span) / i128::from(m)) as i64,
            (i128::from(v[1]) * i128::from(span) / i128::from(m)) as i64,
        ];
        if front {
            (p, [p[0] - v[0], p[1] - v[1]])
        } else {
            ([p[0] + v[0], p[1] + v[1]], p)
        }
    };
    (0..n).all(|k| sim::activity::carry::way(fixed, load, at(k), at(k + 1), but).is_ok())
}

/// Where led carry `carry`'s carriers stand when its leader's walk reaches its goal (#5571), `(front, back)` on the
/// plan, from its ends `now`: the leader's end at the goal, the load turned to the walk's heading there (`led.turn`)
/// or kept as it is (`led.goal`); and whether the front leads. None when the walk names no goal.
fn goal_ends(carry: &Carry, led: &Led, front: Id, now: Ends) -> Option<(Ends, bool)> {
    let leads = led.front == front;
    let h = [now.0[0] - now.1[0], now.0[1] - now.1[1]];
    let (at, h) = match (led.turn, led.goal) {
        (Some((at, h)), _) => (at, h),
        (None, Some(g)) => ([g.x, g.z], h),
        _ => return None,
    };
    let n = apart(Vec3::new(h[0], 0, h[1]), Vec3::ZERO).max(1);
    let now_span = apart(
        Vec3::new(now.0[0] - now.1[0], 0, now.0[1] - now.1[1]),
        Vec3::ZERO,
    );
    let span = if carry.span > 0 { carry.span } else { now_span };
    let v = [
        (i128::from(h[0]) * i128::from(span) / i128::from(n)) as i64,
        (i128::from(h[1]) * i128::from(span) / i128::from(n)) as i64,
    ];
    let ends = if leads {
        (at, [at[0] - v[0], at[1] - v[1]])
    } else {
        ([at[0] + v[0], at[1] + v[1]], at)
    };
    Some((ends, leads))
}

/// Points on the plan as a next names them: `x,z or x,z` (metres).
fn points(p: &[[i64; 2]]) -> String {
    p.iter()
        .map(|p| format!("{},{}", metres(p[0]), metres(p[1])))
        .collect::<Vec<_>>()
        .join(" or ")
}

/// The words of a carry stopped by fixed geometry (#5533): what it met and where the load stopped, where it was set down
/// and the crew's next: take it again, then carry it to a point whose way is clear ([`blocked_by`]).
fn blocked_words(
    carry: &Carry,
    thing: Option<Id>,
    said: &str,
    rest: Vec3,
    aside: &[[i64; 2]],
) -> String {
    let what = thing.map_or_else(
        || format!("the load met fixed geometry ({said})"),
        |t| format!("the load met {} ({said})", show(t)),
    );
    let again = format!("part take {} {}", show(carry.activity), show(carry.board));
    let then = match aside {
        [] => " (no point a metre or two aside is clear of it: take it, then carry it another way)"
            .to_owned(),
        _ => format!(
            ", then carry to {} {}, then on",
            show(carry.activity),
            points(aside)
        ),
    };
    format!(
        "{what}; set down at {},{} m; next: {again}{then}",
        metres(rest.x),
        metres(rest.z)
    )
}

/// µm as metres, to the mm: `-6.951`.
pub(crate) fn metres(v: i64) -> String {
    let (sign, mm) = (if v < 0 { "-" } else { "" }, v.unsigned_abs() / 1000);
    format!("{sign}{}.{:03}", mm / 1000, mm % 1000)
}

/// What a carrier off its place says (#5441): who, how far, where it stands and its place, and what is in its way.
fn off_words(o: &Off, thing: Option<Id>) -> String {
    let way = thing.map_or("nothing in its way".to_owned(), |t| {
        format!("in its way: {}", show(t))
    });
    format!(
        "{} is {} mm off its place (at {},{} m; place {},{}); {way}",
        show(o.who),
        o.over / 1000,
        metres(o.at.x),
        metres(o.at.z),
        metres(o.place.x),
        metres(o.place.z)
    )
}

/// The fields a carry broken off by a carrier off its place adds to its `souls:carry-set-down` (#5441): 4 the carrier,
/// 5 how far off its place (µm), 6 the thing in its way (absent when none).
fn off_fields(o: &Off, thing: Option<Id>) -> BTreeMap<u64, Value> {
    let mut f = BTreeMap::from([
        (4, o.who.to_value()),
        (5, Value::Uint(o.over.unsigned_abs())),
    ]);
    if let Some(t) = thing {
        f.insert(6, t.to_value());
    }
    f
}

/// The entry that sets ride `thing`'s fields `ends` back (N14, a trip's end): those that hold another value; none when
/// every one holds it already or is unset.
fn trip_end(live: &Tree, thing: Id, ends: &[(u64, Value)], now: Micros) -> Option<Effect> {
    let node = live.handle(thing).and_then(|h| live.node(h))?;
    let changes: Vec<_> = ends
        .iter()
        .filter(|(n, to)| node.fields().get(n).is_some_and(|v| v != to))
        .map(|(n, to)| crate::carrier::set(thing, *n, to.clone()))
        .collect();
    if changes.is_empty() {
        return None;
    }
    match crate::carrier::entry(live, thing, changes, now, Cause::World, Actor::World) {
        Ok(e) => Some(e),
        Err(r) => {
            eprintln!("worldd: {}'s trip does not end: {r}", show(thing));
            None
        }
    }
}

/// The courses of the slots that move with their cabins (N14) of the rides `changed`, written onto each whose
/// [`replica::schedule::F_SEAT_COURSES`] is not what its slots run now (`slots`, from its entry), or cleared on one whose
/// slots no longer run (a ride a god edit moved where they do not): one entry of the world's a ride, so every copy and
/// the page read where each slot and its rider are. A restart with the same entries writes nothing.
fn slot_courses(live: &Tree, slots: &Slots, changed: &BTreeSet<Id>, now: Micros) -> Vec<Effect> {
    let mut by: BTreeMap<Id, BTreeMap<u64, Value>> =
        changed.iter().map(|t| (*t, BTreeMap::new())).collect();
    for (thing, slot, c) in slots.slot_courses() {
        if let Some(m) = by.get_mut(&thing) {
            m.insert(slot, c.to_value());
        }
    }
    let mut out = Vec::new();
    for (thing, courses) in by {
        let to = Value::Map(courses);
        let held = live
            .handle(thing)
            .and_then(|h| live.node(h))
            .map(|n| n.fields().get(&replica::schedule::F_SEAT_COURSES).cloned());
        let Some(held) = held else {
            continue;
        };
        if held.as_ref() == Some(&to) || (held.is_none() && to == Value::Map(BTreeMap::new())) {
            continue;
        }
        let e = crate::carrier::entry(
            live,
            thing,
            vec![crate::carrier::set(
                thing,
                replica::schedule::F_SEAT_COURSES,
                to,
            )],
            now,
            Cause::World,
            Actor::World,
        );
        match e {
            Ok(e) => out.push(e),
            Err(r) => eprintln!(
                "worldd: {}'s slot courses are not written: {r}",
                show(thing)
            ),
        }
    }
    out
}

#[cfg(test)]
mod off_tests {
    use super::*;

    /// #5441: a back 1.1 m further from its front than the 2 m span at the lift is the carrier off its place, its place
    /// 2 m behind the front on their line; a side 1.2 m off its place is worse; the set-down's fields name the worst.
    #[test]
    fn a_carrier_off_its_place_is_named_with_how_far_and_its_place() {
        let mut mint = Minter::new(Scope([7; 16]));
        let mut id = || mint.mint().unwrap();
        let (front, back, side, stand) = (id(), id(), id(), id());
        let (f, k) = (Vec3::new(3_100_000, 0, 0), Vec3::ZERO);
        let o = off_place(
            (2_000_000, &[]),
            [(front, f), (back, k)],
            &BTreeMap::new(),
            Some(front),
        );
        assert_eq!(
            (o.who, o.over, o.at, o.place),
            (back, 1_100_000, k, Vec3::new(1_100_000, 0, 0))
        );
        let fields = off_fields(&o, Some(stand));
        assert_eq!(
            fields,
            BTreeMap::from([
                (4, back.to_value()),
                (5, Value::Uint(1_100_000)),
                (6, stand.to_value())
            ])
        );
        assert!(
            !off_fields(&o, None).contains_key(&6),
            "nothing in its way: no field 6"
        );
        // A side placed 0.6 m across the line at the lift, now 1.8 m across: 1.2 m off, worse than the back.
        let at = BTreeMap::from([(side, Vec3::new(1_550_000, 0, 1_800_000))]);
        let o = off_place(
            (2_000_000, &[(side, [0, 600_000])]),
            [(front, f), (back, k)],
            &at,
            Some(front),
        );
        // Its place is kept from the front, as `carry_follows` keeps it: 1 m behind the front, 0.6 m across.
        assert_eq!(
            (o.who, o.over, o.place),
            (side, 1_200_000, Vec3::new(2_100_000, 0, 600_000))
        );
        // A side leads (#5373) and the front is held 0.9 m short of its place while the back keeps its own: the front
        // is named, never the leader.
        let (f, k) = (Vec3::new(1_100_000, 0, 0), Vec3::ZERO);
        let at = BTreeMap::from([(side, Vec3::new(1_000_000, 0, 600_000))]);
        let o = off_place(
            (2_000_000, &[(side, [0, 600_000])]),
            [(front, f), (back, k)],
            &at,
            Some(side),
        );
        assert_eq!(
            (o.who, o.over, o.place),
            (front, 900_000, Vec3::new(2_000_000, 0, 0))
        );
    }
}

#[cfg(test)]
mod kind_tests {
    use super::*;

    #[test]
    fn activity_kinds_preserve_the_exact_pin_and_short_names() {
        let plain = Name::new("souls:conversation").unwrap();
        let mut hash = vec![0x12, 0x20];
        hash.extend([7; 32]);
        let params = |v| BTreeMap::from([(1, v)]);
        let pair = |h| Value::Array(vec![Value::Text(plain.clone()), Value::Bytes(h)]);
        assert_eq!(
            param_kind(&params(pair(hash.clone())), 1, "bad")
                .unwrap()
                .as_str(),
            format!("souls:conversation@{}", replica::encode::to_hex(&hash))
        );
        assert_eq!(
            param_kind(&params(Value::Text(plain.clone())), 1, "bad").unwrap(),
            plain
        );
        for h in [
            vec![0; 34],
            hash[..33].to_vec(),
            [hash.as_slice(), &[0]].concat(),
        ] {
            assert_eq!(
                param_kind(&params(pair(h)), 1, "bad").unwrap_err().name,
                "bad"
            );
        }
    }
}

#[cfg(test)]
mod feet_tests {
    use super::*;
    use replica::pose::{Frame, Pose, Quat, Support};

    /// 0.135 E21 follow-up: a touch's reach to a seated Soul (an accept, a role's move) is from its seat. The testworld
    /// building (60 m west, turned 33°) read as a bench whose end seat is 9.5 m from its origin: a Soul standing 0.4 m
    /// from that seat is 0.4 m from the seated one, both ways, inside a handshake's reach; before, it was measured from
    /// the bench's origin, 9.5 m off.
    #[test]
    fn a_touch_reaches_a_seated_body_at_its_seat() {
        let generated = testworld::generate(1, 0).expect("the synthetic world");
        let imported = import_eden::load(&generated.text).expect("the imported world");
        let (ground, bench) = (imported.nodes["ground"], imported.nodes["building"]);
        let tree = &imported.tree;
        let node = tree.node(tree.handle(bench).unwrap()).unwrap();
        let end_x = testworld::BUILDING_LENGTH / 2 + 1_500;
        let entry = replica::rules::json::parse(&format!(
            r#"{{"slots":{{"middle":{{"admits":"body","at_mm":[0,450,0]}},"end":{{"admits":"body","at_mm":[{end_x},450,0]}}}}}}"#
        ))
        .unwrap();
        let entries = Json::Obj(vec![(plain(node.kind().as_str()).to_owned(), entry)]);
        let place = node.place().unwrap();
        let out = |x: i64, z: i64| {
            let d = place
                .orientation
                .rotate(Vec3::new(x * 1000, 0, z * 1000))
                .unwrap();
            place.position.plus(d).unwrap()
        };
        let seated = Pose {
            frame: Frame {
                node: bench,
                slot: Some(2),
            },
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        };
        let standing = Pose {
            frame: Frame {
                node: ground,
                slot: None,
            },
            position: out(end_x, 400),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: ground,
                height: 0,
            },
        };
        let id = |n: u64| Id::new(Scope([0xce; 16]), n).unwrap();
        let feet = Feet(BTreeMap::from([
            (id(1), feet_of(tree, &entries, &seated)),
            (id(2), feet_of(tree, &entries, &standing)),
        ]));
        let d = |a, b| {
            feet.distance(
                id(a),
                &Effector::Held,
                None,
                id(b),
                &Name::new("p").unwrap(),
            )
            .expect("one floor")
        };
        let (to, from) = (d(2, 1), d(1, 2));
        println!("a touch from 0.4 m off the end slot: {to} µm, {from} µm back");
        assert!((to - 400_000).abs() <= 10_000, "to the seated Soul: {to}");
        assert_eq!(to, from);
        // With no entry for the bench its seat is not found: the old measure, from the bench's origin, 9.5 m off.
        assert_eq!(feet_of(tree, &Json::Null, &seated), (bench, [0, 0]));
    }
}

#[cfg(test)]
mod fed_tests {
    use super::*;

    /// Review of #5386: a fed part's holds are said without the carrier who let go; on the way back it is said again
    /// only once it reaches its hold from where it stands, and a carrier who has left the crew is never said again.
    #[test]
    fn a_carrier_who_let_go_is_said_again_only_within_reach_and_only_while_a_member() {
        let id = |n| Id::new(replica::ids::Scope([1; 16]), n).expect("an id");
        let hold = |n| grips::Hold {
            body: id(n),
            grip: format!("g{n}"),
            at: Vec3::ZERO,
            hands: [Vec3::ZERO; 2],
        };
        let holds = |hs: Vec<grips::Hold>| Holds {
            load: id(9),
            phase: grips::CARRY.to_owned(),
            since: 0,
            until: None,
            holds: hs,
        };
        let full = holds(vec![hold(1), hold(2)]);
        let said = holds(vec![hold(1)]);
        let both = [id(1), id(2)];
        let bodies = |h: Vec<grips::Hold>| h.into_iter().map(|h| h.body).collect::<Vec<_>>();
        // On the slide, where it has let go: not said, though it reaches.
        assert_eq!(
            bodies(fed_said(&full, &said, &[id(2)], &both, &|_| true)),
            [id(1)]
        );
        // Back before where it let go: said again only where it reaches its hold.
        assert_eq!(
            bodies(fed_said(&full, &said, &[], &both, &|_| false)),
            [id(1)]
        );
        assert_eq!(
            bodies(fed_said(&full, &said, &[], &both, &|_| true)),
            [id(1), id(2)]
        );
        // One who left the crew meanwhile is not said again, within reach or not.
        assert_eq!(
            bodies(fed_said(&full, &said, &[], &[id(1)], &|_| true)),
            [id(1)]
        );
        let said = holds(vec![hold(2)]);
        assert_eq!(
            bodies(fed_said(&full, &said, &[], &[id(2)], &|_| true)),
            [id(2)]
        );
    }
}

#[cfg(test)]
mod walked_over_tests {
    use super::*;
    use replica::pose::Quat;
    use replica::rules::json::parse;

    fn over(geometry: &str) -> bool {
        let e = parse(&format!(r#"{{"geometry": {geometry}}}"#)).unwrap();
        walked_over(Some(&e), Quat::IDENTITY)
    }

    /// #5642: only a part lower than the height a thing gets a box at, as it is seated, with none for that alone. One
    /// whose height cannot be read is not.
    #[test]
    fn only_a_part_low_as_it_is_seated_and_boxless_for_that() {
        let flat = replica::kinds::place::FLAT;
        let high = |h: i64| format!(r#"{{"bounds_mm": [60, {h}, 2400]}}"#);
        assert!(over(&high(flat - 1)) && !over(&high(flat)));
        // Its entry's own boxes, or a list the engine reads none from.
        for boxes in ["[]", "[[0, 0, 30, 1200, 0, 0, 60]]", "null", "7"] {
            let g = format!(r#"{{"bounds_mm": [60, 60, 2400], "solids_mm": {boxes}}}"#);
            assert!(!over(&g), "{g}");
        }
        // Not read.
        assert!(!walked_over(None, Quat::IDENTITY));
        let none = parse("{}").unwrap();
        assert!(!walked_over(Some(&none), Quat::IDENTITY));
        for bounds in [
            "{}",
            r#"{"bounds_mm": null}"#,
            r#"{"bounds_mm": [60, 60]}"#,
            r#"{"bounds_mm": [60, 0, 2400]}"#,
            r#"{"bounds_mm": [60, -60, 2400]}"#,
            r#"{"bounds_mm": [60, "60", 2400]}"#,
            r#"{"bounds_mm": [60, 60, 2400, 1]}"#,
        ] {
            assert!(!over(bounds), "{bounds}");
        }
        // On its edge it is 300 mm high, and turned about its height no higher.
        let slat = parse(r#"{"geometry": {"bounds_mm": [300, 60, 2400]}}"#).unwrap();
        let half = 759_250_125;
        let on_edge = Quat::new(half, 0, 0, half).unwrap();
        assert!(walked_over(Some(&slat), Quat::IDENTITY));
        assert!(!walked_over(Some(&slat), on_edge));
        let round = Quat::from_yaw_mdeg(90_000).unwrap();
        assert!(walked_over(Some(&slat), round));
    }

    /// Every content entry that could be a seated part ([`Load::of`]), as it lies: these are walked over for their
    /// height alone, and no other. None is a wall or a fence; the sheet has a floor of its own ([`leads_on`]).
    #[test]
    fn the_content_parts_walked_over_are_these() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
        let (mut dirs, mut found, mut read) = (vec![root], BTreeSet::new(), 0);
        while let Some(d) = dirs.pop() {
            for f in std::fs::read_dir(d).unwrap() {
                let p = f.unwrap().path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "json") {
                    let e = parse(&std::fs::read_to_string(&p).unwrap()).unwrap();
                    read += 1;
                    if Load::of(&e).is_ok() && walked_over(Some(&e), Quat::IDENTITY) {
                        found.insert(e.get("kind").and_then(Json::str).unwrap().to_owned());
                    }
                }
            }
        }
        println!("{read} entries read");
        assert!(read > 400, "every entry: {read}");
        let these = [
            "eden:gravel_sieve",
            "mars:deck_beam",
            "mars:plywood_sheet",
            "mars:rack_beam",
            "mars:shade_cloth",
            "mars:timber_rail",
            "mars:two_by_four",
        ];
        assert_eq!(found, these.map(str::to_owned).into());
    }
}

#[cfg(test)]
mod aside_tests {
    use super::*;

    /// #5571: a crew carrying a 2 m board east is stopped before a wall (x 0.6 m to 1.0 m, z -0.5 m to 1.6 m) on its
    /// way to a goal 6 m east. A metre north clears the step aside, but the way on from there to the goal meets the
    /// wall. With the goal, that point is not named, and every point named leaves the way on clear; without it (as
    /// before), it is named first.
    #[test]
    fn the_points_named_leave_the_way_on_to_the_goal_clear() {
        let load = Load::board();
        let span = sim::activity::carry::SPAN;
        let m = 1_000_000;
        let wall = [
            [600_000, -500_000],
            [1_000_000, -500_000],
            [1_000_000, 1_600_000],
            [600_000, 1_600_000],
        ];
        let fixed = Fixed::new(vec![wall]);
        let from: Ends = ([0, 0], [-span, 0]);
        let bodies = [from.0, from.1];
        let goal: Ends = ([6 * m, 0], [6 * m - span, 0]);
        let at = (Vec3::ZERO, &bodies[..]);
        assert!(
            !swing_clear(&fixed, &load, from, goal, true, &[]),
            "the straight way meets the wall"
        );
        let before = clear_aside(&fixed, (&load, &[]), from, [1, 0], at, None);
        assert_eq!(
            before.first(),
            Some(&[0, m]),
            "as before: a metre north first: {before:?}"
        );
        let named = clear_aside(&fixed, (&load, &[]), from, [1, 0], at, Some((goal, true)));
        let first = ([0, m], [-span, m]);
        assert!(
            !swing_clear(&fixed, &load, first, goal, true, &[]),
            "north: the way on meets the wall"
        );
        assert!(
            !named.is_empty() && !named.contains(&[0, m]),
            "not north: {named:?}"
        );
        for p in &named {
            let shifted = ([p[0], p[1]], [p[0] - span, p[1]]);
            assert!(
                swing_clear(&fixed, &load, shifted, goal, true, &[]),
                "{p:?}: the way on is clear"
            );
        }
    }
}

#[cfg(test)]
mod landing_ways_tests {
    /// #5658: every place in the engine that brings a load to rest on the ground says its landing through the one
    /// shared record ([`super::Rested`], [`super::landings`]). A source check, not a served test: it fails when a way
    /// down is added, or one loses its record, without this list being looked at again. The ways: a lowering's end in
    /// the tick, a last carrier's leave while lowering, a broken carry set down at once, a seated part laid down, a
    /// part lowered to lying.
    #[test]
    fn every_way_a_load_comes_down_says_its_landing() {
        let src = [include_str!("engine.rs"), include_str!("engine/raise.rs")].join("\n");
        let code: String = src
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        let n = |parts: &[&str]| code.matches(&parts.concat()).count();
        // the calls that bring a load to rest
        assert_eq!(n(&[".low", "er("]), 2, "a lowering's step: the tick's, and a last leave's");
        assert_eq!(n(&["break", "_off(carry, &mut self.activities"]), 1, "a broken carry");
        assert_eq!(n(&[".set_down", "_here(tree,"]), 1, "a seated part laid down");
        assert_eq!(n(&[".rest", "_at(tree,"]), 1, "a part lowered to lying");
        // each says its landing: five places make the record's reading
        assert_eq!(n(&["Rested", "::of("]), 5, "one for each way down");
        assert_eq!(n(&["landed_on", "_entry("]), 2, "written in one place only (and defined once)");
    }
}
