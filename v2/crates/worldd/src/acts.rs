//! Soul Actions acts in a running world (Engine v2 C2, #3366): a form intent on a world with bodies is carried out
//! by F1/F2's form runner (`sim::forms`), over the world's loaded entries, on the clock thread. No code here names a
//! kind, a form or a move.
//!
//! - **Committed at the next tick.** [`crate::answers`] takes a form's act like a move: an id, a deadline and a place
//!   in the next tick. There [`Acts::commit`] finds the node's kind in the replica's tree and its entry in the world's
//!   entries (`souls-entry/1`), and hands the form to [`Forms::commit`], which binds its steps and effects (F1, F2),
//!   checks who may (F6) and starts the run. Its candidates are tried in rank order; the first refusal is the answer
//!   when none starts.
//! - **The world the runner reaches** is the bodies' own: their controller (B1), their town for a walk's corners (N7),
//!   and a due list, moves (B2) and a minter of the forms' own. A move's reach is measured across x and z from the
//!   body's edge to the nearer of the thing's point the move names and its nearest surface (its entry's bounds), on
//!   the floor the body stands on or another floor of its building (C22, #3485); from the feet to the node's place
//!   when its entry gives neither. Height counts too: what lies above the body's standing reach or more than
//!   [`BELOW_FEET`] under its feet is that much further (a thing on the floor above or below is out of reach).
//! - **Moves and their targets** (C23, #3494). A step's move is one of [`library`]'s: every move `content/moves`
//!   declares and the body's own ([`crate::moves`]). A move with no `at` is made where the body stands ([`AT_SELF`]);
//!   one whose `at`, or with no `at` whose `toward`, is a thing argument reaches that thing ([`AT_ARG`]); a missing
//!   one is refused `arg-missing`.
//! - **Written once.** What the runner writes ([`Forms::out`]) is numbered at the replica's version, applied as one
//!   part with the tick's other entries and handed back to [`Forms::logged`] (F2's log hook, #3257, as its issue
//!   describes it). A run's end is its intent's answer: `done` a receipt naming every entry the intent caused, else
//!   the run's ending by name.
//!
//! - **Places and indoors** (C17, #3453). A form's `sit` takes the bodies' own places ([`Bodies::slots`], the
//!   gateway's sit's table), and a form's walk is planned by the town across doors and stairs to its point carried
//!   up the tree onto the floor a body stands on ([`View::on_floor`], [`View::plan`]); its crossings are carried by
//!   the town's links after the forms' tick (`sim::host::carry`), and the walk sees itself carried ([`F_CROSSING`]).
//!
//! - **Planning off the clock** (C28). Form legs, standing targets and obstructed corners use the bodies' existing
//!   planner worker and recorded batches. Questions retain body, intent, stage, step, payload generation and one
//!   shared map-version snapshot; a cancelled cursor or stale answer cannot replace a current result. Pending plans
//!   keep the original walk timer and re-read a dynamic target. Corner answers are consumed once, then the town
//!   follows its kept line and asks for a new one only when needed. K18d separately propagates committed map changes.
//!
//! - **Deadlines** (C20, #3469). A form's act is due when its run's steps are, from the run's start ([`limits`],
//!   `sim::forms::span`): a walk across the town and a long pause are its own time, not the 10 s an act gets at its
//!   arrival.
//!
//! - **Timers and values** (C24, #3495). A form's `timer` written to the log ([`Acts::out`]) goes on the forms' due
//!   list; when it fires its clear is written and its form starts on its node with the world as actor, keyed by the
//!   timer ([`Acts::fired`]); its needs are decided then, on the world's state at its due time, and a refusal is
//!   written by name as a [`TIMER_REFUSED`] entry on the thing (#3991). Those the tree holds at a start (a restart, a sleeping world woken) go back on the list
//!   at the first tick (#3991). A form's value arguments ([`Args::values`]: a value by name, words by reference) reach
//!   its sets.
//! - **A walk that stalls** (C21, #3484). Each tick, every form's walk that asked its way is watched
//!   ([`sim::walk::stall::Watch`]) against the corner its line aims at and that line's leg's end (never the walk's
//!   goal, which on a route with crossings lies past the leg's end): one that gains less than a quarter metre on
//!   them over 3 s of world time, or whose least way left to the leg's end has not shrunk by a quarter metre in 30 s
//!   (it circles or goes to and fro), ends `walk.blocked` in that tick, its body's driver released, and the act's
//!   ending entry names the nearest thing or edge in its way ([`sim::walk::stall::blocker`]). A leg it leaves and
//!   comes back to (out of a still body's room and back toward its goal) resumes its watch (#7686).
//!
//! - **Needs at commit** (#3888). After who may, every need of the form is decided by R2's one evaluator on the
//!   world's own state, links, seats and hands included ([`crate::needs`]): an unmet need is refused by its reason's
//!   name and index before any walk or effect. Reach is the move's own, measured at its start (C22).
//!
//! - **A restart** (N2, 0.133). The forms are read back from the log ([`Acts::recover`]): a run open at the kill is
//!   ended `restart` in the first tick, so its reservation is freed and the log holds its end. Its intent, never
//!   answered, is taken again under its own id when the gateway sends it again (#8311): a walk is planned again from
//!   where the body stands, and an effect the log holds under that id is not done again (its first receipt).
//!
//! Not here: a form's reservation (F3's link needs both ends in the tree, so a form reserves nothing until bodies are
//! nodes); resuming a run mid-way after a restart.

use replica::host::{MakePlan, WalkPlan};
use sim::ground::Versions;
use sim::planner::{FormAnswer, FormKey, FormKind, FormQuery, FormQuestion, FormResult};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, OnceLock};

use replica::effects::{Actor, Body, Effect, Header, Refusal, TimerRec};
use replica::encode::Name;
use replica::host::{Answer, Ask, F_CROSSING, Seen};
use replica::ids::{Id, Minter, Scope};
use replica::intents::{Intent as WireIntent, Target};
use replica::kinds::sizes::Build;
use replica::moves::{Effector, Move};
use replica::pose::Vec3;
use replica::rules::json::Value as Json;
use replica::time::Micros;
use replica::tree::Tree;
use sim::controller::{Controller, Driver};
use sim::forms::{Asked, Forms, Intent, Places, RunId, World};
use sim::ground::scene::xform_to;
use sim::host::{Geometry, Staged};
use sim::mover::Body as Moved;
use sim::moves::{Moves, Reach};
use sim::timers::{DueList, Timer};
use sim::walk::stall::{Watch, blocker};
use sim::walk::town::{Split, View};
use skills::form_runner::Limits;

use crate::bodies::Bodies;

type R<T> = Result<T, Refusal>;

/// The longest a form's walk may take, µs (C20, #3469), its route not yet planned when its timer is set: 30 minutes,
/// about 2.5 km at a body's free speed (1.4 m/s), twice the longest way across Eden. It is a bound, not a pace: as in
/// today's game, a walk that stops making progress ends `walk.blocked` by C21's watch ([`BLOCKED`]), and one that
/// cannot go on by its own name. It was 180 s, and every walk over about 250 m ended `act.timed-out` while moving.
pub const WALK_MOST: Micros = 1_800_000_000;

/// How an act its Soul stopped ends when its form had already seated the body on another thing's seat and linked it
/// (E14b: a listener on the hall's bench): it stays seated and linked until it leaves, which its form's own `leave`
/// does, or any rise does ([`Acts::untie`]).
pub const STILL_SEATED: &str = "act.stopped-still-seated";

/// The ending of a form's walk that stopped making progress (C21, #3484).
pub const BLOCKED: &str = "walk.blocked";

/// The runner's limits for a form's run here: the walk's [`WALK_MOST`], the rest the runner's own. A run's act is
/// given their sum as its deadline (`sim::forms::span`).
pub fn limits() -> Limits {
    Limits {
        walk: WALK_MOST,
        ..Limits::default()
    }
}

/// A gateway walk's route deadline. The route is read once N9 grants its actual spot; unrelated ticks do no route
/// search. The deadline counts from the tick the route is read, not from the move's start, so a walk whose planning or
/// spot waited still gets its whole route's time (W11, #4087). A walk that makes no progress is the never-stuck
/// ladder's (0.133 N1, [`crate::unstick`]): routed again at 3 s, still bodies stepped aside at 5 s, a shoulder turn at
/// 9 s, its order ended `goal-unreachable` at 15 s; C21's 3 s watch no longer ends it.
pub(crate) struct Walk {
    body: Id,
    order: Id,
    planned: bool,
    /// Still bodies were stepped aside for it once (0.132 A2-3).
    made_way: bool,
    /// Its gait's speed, µm a second (a walk's, a jog's, a run's): its deadline is the route at that speed.
    speed: i64,
}

/// A gateway walk's time once its route is planned: the route at its gait's `speed` (µm a second), plus half again for
/// bends and yielding (at least 5 s), but never less than the route at walking speed, plus 5 s per crossing or door. So
/// a run is told less time than a walk for the same way (trial 0.137), and a run held to walking pace (behind walkers,
/// at a door) still ends done, never by the clock. No total cap: a long walk that keeps moving ends done; C21's watch
/// ends one that stalls, and the intent's expiry still bounds it.
fn walk_span(length_mm: u64, links: usize, speed: i64) -> Micros {
    let travel = |speed: i64| travel_time(length_mm, speed);
    let at_gait = travel(speed);
    // Half the free time at the gait for bends and yielding, at least 5 s; at least the walking time; 5 s per link.
    at_gait
        .saturating_add((at_gait / 2).max(5_000_000))
        .max(travel(crate::bodies::WALK))
        .saturating_add(
            i64::try_from(links)
                .unwrap_or(i64::MAX)
                .saturating_mul(5_000_000),
        )
        // And the ladder's whole climb: a walk that stops making progress is ended by the ladder, by name, before its
        // deadline (0.133 N1).
        .saturating_add(sim::unstick::END)
}

/// The time to cover `length_mm` at `speed` (µm a second), rounded up: a walk's estimated time, with no margin.
fn travel_time(length_mm: u64, speed: i64) -> Micros {
    let speed = i128::from(speed.max(1));
    i64::try_from((i128::from(length_mm) * 1_000_000_000 + speed - 1) / speed).unwrap_or(i64::MAX)
}

/// A gateway walk planned: when it is due at the latest ([`walk_span`]: the deadline the act is held to), and when it
/// is expected to end, its route at its gait's speed with no margin (#6621: the time a client tells its agent).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Planned {
    pub(crate) due: Micros,
    pub(crate) expected: Micros,
}

impl Walk {
    pub(crate) fn new(body: Id, order: Id, speed: i64) -> Self {
        Self {
            body,
            order,
            planned: false,
            made_way: false,
            speed,
        }
    }

    /// The walking body.
    pub(crate) fn body(&self) -> Id {
        self.body
    }

    /// Whether still bodies may be stepped aside for this walk's stall: once a walk (0.132 A2-3). Marks it done.
    pub(crate) fn make_way_once(&mut self) -> bool {
        !std::mem::replace(&mut self.made_way, true)
    }

    /// A newly planned deadline and expected end, and whether the walk stalled: never, now (the ladder ends a walk that
    /// makes no progress, 0.133 N1). Neither changes the mover's path or authority.
    pub(crate) fn step(&mut self, b: &mut Bodies, now: Micros) -> (Option<Planned>, bool) {
        if !b.runner.running(self.body) {
            return (None, false);
        }
        let mut planned = None;
        if !self.planned
            && let Some(metrics) = b.runner.route_metrics(self.body, self.order)
        {
            planned = Some(Planned {
                due: now.saturating_add(walk_span(metrics.length_mm, metrics.links, self.speed)),
                expected: now.saturating_add(travel_time(metrics.walked_mm, self.speed)),
            });
            self.planned = true;
        }
        (planned, false)
    }
}

/// Whether slot argument `key` of form `f` is the body's own place: a `select` of free slots that a `sit` or `lie` step
/// takes, or that an effect reparents the actor into (#3802).
fn selects_body_slot(f: &Json, key: &str) -> bool {
    let arg = |v: Option<&Json>| v.and_then(|v| v.get("arg")).and_then(Json::str) == Some(key);
    let take = f.get("takes").and_then(|t| t.get(key));
    let selects = take.and_then(|t| t.get("type")).and_then(Json::str) == Some("slot")
        && take
            .and_then(|t| t.get("select"))
            .and_then(|s| s.get("of"))
            .and_then(Json::str)
            == Some("free_slots");
    let steps = f.get("steps").and_then(Json::arr).unwrap_or(&[]);
    let effects = f.get("effects").and_then(Json::arr).unwrap_or(&[]);
    selects
        && (steps.iter().any(|s| {
            matches!(s.get("step").and_then(Json::str), Some("sit" | "lie")) && arg(s.get("slot"))
        }) || effects.iter().any(|e| {
            e.get("change").and_then(Json::str) == Some("reparent")
                && e.get("what").and_then(Json::str) == Some("actor")
                && arg(e.get("into"))
        }))
}

/// Whether form `f` takes one posture and keeps it: its only `sit`, `lie`, `rise` or `settle` step is a sit or a lie,
/// given as that step's name. Such a form asked by a body already in the slot it would take, in the posture it asks,
/// is done where it is (#7193, `sim::forms`); one that rises and sits again (sit-ups) is not.
fn seats_once(f: &Json) -> Option<&str> {
    let posture: Vec<&str> = f
        .get("steps")
        .and_then(Json::arr)
        .unwrap_or(&[])
        .iter()
        .filter_map(|s| s.get("step").and_then(Json::str))
        .filter(|s| matches!(*s, "sit" | "lie" | "rise" | "settle"))
        .collect();
    match posture.as_slice() {
        [one @ ("sit" | "lie")] => Some(one),
        _ => None,
    }
}

/// Whether a `step` ("sit" or "lie") into slot `slot` of an entry whose slots are `names` lays the body down, as the
/// form runner reads it: a `lie` step, or a sit into a slot whose posture is `lie` (a bed's).
fn lays(step: &str, names: &[(String, Json)], slot: u64) -> bool {
    step == "lie"
        || usize::try_from(slot)
            .ok()
            .and_then(|s| s.checked_sub(1))
            .and_then(|i| names.get(i))
            .and_then(|(_, d)| d.get("posture").and_then(Json::str))
            == Some("lie")
}

/// Whether slot `slot` (1, 2, ... in the entry's order of `names`) is one of slot argument `take`'s choices: any, when
/// it lists none; else one its `of` names (a role's own places, #7036).
pub(crate) fn a_choice(take: &Json, names: &[(String, Json)], slot: u64) -> bool {
    let Some(of) = take.get("of").and_then(Json::arr) else {
        return true;
    };
    let name = usize::try_from(slot)
        .ok()
        .and_then(|i| i.checked_sub(1))
        .and_then(|i| names.get(i));
    name.is_some_and(|(n, _)| of.iter().any(|x| x.str() == Some(n.as_str())))
}

/// Whether form `f` moves its thing argument `key` into a place of the thing (an effect's `reparent` of it into a slot
/// argument or a named slot): not into a hand, where its take walks to it first, nor loose `here`.
fn puts_in_place(f: &Json, key: &str) -> bool {
    f.get("effects")
        .and_then(Json::arr)
        .unwrap_or(&[])
        .iter()
        .any(|e| {
            e.get("change").and_then(Json::str) == Some("reparent")
                && e.get("what").and_then(|w| w.get("arg")).and_then(Json::str) == Some(key)
                && !matches!(
                    e.get("into").and_then(Json::str),
                    Some("actor_hand" | "here")
                )
        })
}

/// The slot of the thing that form `f` puts its thing argument `key` into, as bound in `all`: none when no effect puts
/// it into a slot argument, or that is not a slot of the thing itself.
fn put_slot<'a>(f: &Json, key: &str, all: &'a skills::form_runner::Args) -> Option<&'a str> {
    let into = put_into(f, key)?;
    match all.get(into)? {
        skills::form_runner::Arg::Name(slot) => Some(slot),
        _ => None,
    }
}

/// Where form `f` puts its thing argument `key` into a place ([`puts_in_place`]), mm in the thing's frame: the stand
/// point the place names (`stand`, where the body puts it from), else the place's own point (#7196 review). The place
/// is the slot argument the effect puts it `into`, as bound in `all`. None when the form names no such place, or its
/// place has no point.
fn put_point(
    entry: &Json,
    f: &Json,
    key: &str,
    all: &skills::form_runner::Args,
) -> Option<[i64; 3]> {
    place_stand(entry, put_slot(f, key, all)?)
}

/// Where a body stands to use slot `slot` of `entry`, mm in the thing's frame: the stand point the place names
/// (`stand`), else the place's own point.
fn place_stand(entry: &Json, slot: &str) -> Option<[i64; 3]> {
    let place = entry.get("slots")?.get(slot)?;
    let mm = |v: Option<&Json>| -> Option<[i64; 3]> {
        let a = v?.arr()?;
        let n = |i: usize| match a.get(i) {
            Some(Json::Int(x)) => i64::try_from(*x).ok(),
            _ => None,
        };
        Some([n(0)?, n(1)?, n(2)?])
    };
    match place.get("stand").and_then(Json::str) {
        Some(stand) => mm(entry.get("points")?.get(stand)?.get("at_mm")),
        None => mm(place.get("at_mm")),
    }
}

/// Whether form `f` needs its thing argument `key` in the actor's hand (`held_by_actor`, #8799).
fn needs_in_hand(f: &Json, key: &str) -> bool {
    f.get("needs")
        .and_then(Json::arr)
        .unwrap_or(&[])
        .iter()
        .any(|n| {
            let thing = n.get("thing").and_then(|t| t.get("arg"));
            n.get("need").and_then(Json::str) == Some("held_by_actor")
                && thing.and_then(Json::str) == Some(key)
        })
}

/// Whether form `f` walks to the place its slot argument `key` names.
fn walks_to(f: &Json, key: &str) -> bool {
    f.get("steps")
        .and_then(Json::arr)
        .unwrap_or(&[])
        .iter()
        .any(|s| {
            s.get("step").and_then(Json::str) == Some("walk_to")
                && s.get("point")
                    .and_then(|p| p.get("arg"))
                    .and_then(Json::str)
                    == Some(key)
        })
}

/// The things a put of form `f` of `node` into slot argument `key`, on thing `on`, needs within reach of the body where
/// it is made (#8799), that `body` does not carry: the thing put there, and on another thing also the act's own, which a
/// hand step with no move measures. One that a closed container keeps from `body`'s Soul is left out: how far it is
/// would tell where it is.
fn put_needs(
    tree: &Tree,
    kinds: &Json,
    f: &Json,
    key: &str,
    (node, on): (Id, Option<Id>),
    body: Id,
    all: &skills::form_runner::Args,
) -> Vec<Id> {
    let by_hand = f
        .get("steps")
        .and_then(Json::arr)
        .unwrap_or(&[])
        .iter()
        .any(|s| {
            matches!(s.get("step").and_then(Json::str), Some("take" | "put"))
                && s.get("move").is_none()
        });
    let own = (on != Some(node) && by_hand).then_some(node);
    let carried_by_it = |t: Id| {
        let up = |id: &Id| tree.node(tree.handle(*id)?)?.parent();
        std::iter::successors(Some(t), up).any(|id| id == body)
    };
    let mut needs: Vec<Id> = put_there(f, key, node, all)
        .into_iter()
        .chain(own)
        .collect();
    needs.dedup();
    needs.retain(|t| !carried_by_it(*t));
    if !needs.is_empty() {
        let closed = crate::closed::Closed::of(kinds.obj().unwrap_or(&[]));
        let soul = soul_of(tree, body);
        needs.retain(|t| !closed.keeps_places_from(tree, *t, soul));
    }
    needs
}

/// Where the walk before a put must end for the put to reach its thing (#8799).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PutReach {
    /// Where any walk to the point may, up to [`skills::route::AT_GOAL`] short of it; or the body stays where it is.
    Usual,
    /// At this point ([`skills::route::AT_SPOT`]), one of those places: the walk's point, or as little nearer the thing as
    /// its reach needs.
    At(Vec3),
    /// None of those places reaches: how far the thing is from the walk's point, and the reach, µm ([`reach_measured`]).
    Not(i128, i128),
}

/// Where the walk to `from` ends for a put of a thing of entry `e` at `at` (#8799). A body that stands (`here`) within a
/// walk's usual end of the point does not walk, so the thing need only be within its reach from there. The reach itself
/// is never longer.
fn put_reach(e: &Json, from: Vec3, at: Vec3, here: Option<Vec3>, more: i64) -> PutReach {
    let goal = i128::from(skills::route::AT_GOAL);
    let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
    let (gap, reach) = reach_measured(e, from, at, more);
    let stays = here.is_some_and(|h| {
        d(h.x, from.x) + d(h.z, from.z) <= goal * goal
            && i128::from(h.y - from.y).abs() <= goal
            && reach_between(e, h, at, more)
    });
    if gap + goal <= reach || stays {
        return PutReach::Usual;
    }
    if gap > reach + goal {
        return PutReach::Not(gap, reach);
    }
    // A walk onto a point ends within AT_SPOT of it, on ground known to the millimetre.
    let short = i128::from(skills::route::AT_SPOT) + 5_000;
    let nearer = (gap + short - reach).clamp(0, goal);
    let part = |u: i64, v: i64| {
        let off = i128::from(v - u) * nearer / gap.max(1);
        i64::try_from(i128::from(u) + off).unwrap_or(u)
    };
    PutReach::At(Vec3::new(part(from.x, at.x), from.y, part(from.z, at.z)))
}

/// Where the walk to `from` ends for a put there to reach every one of `needs` ([`put_needs`]), each in reach from the
/// place's own stand point `stand`: at the point given, or, with none, where any walk does; else the first that is not
/// reached, as measured (#8799). What is not known is not measured: the put judges it.
fn put_from(
    tree: &Tree,
    kinds: &Json,
    needs: &[Id],
    (stand, from): (Vec3, Vec3),
    here: Option<Vec3>,
    more: i64,
) -> Result<Option<Vec3>, (Id, (i128, i128))> {
    let known = |t: Id| {
        let e = entry_in(kinds, tree, &tree.node(tree.handle(t)?)?)?;
        Some((e, world_at(tree, t)?))
    };
    let things: Vec<_> = needs
        .iter()
        .filter_map(|t| Some((*t, known(*t)?)))
        .collect();
    let mut end = None;
    for (t, (e, at)) in &things {
        let (gap, reach) = reach_measured(e, stand, *at, more);
        if gap > reach {
            return Err((*t, (gap, reach)));
        }
        match put_reach(e, from, *at, here, more) {
            PutReach::Usual => {}
            PutReach::At(p) => end = end.or(Some(p)),
            PutReach::Not(gap, reach) => return Err((*t, (gap, reach))),
        }
    }
    // The one point must do for each of them.
    if let Some(p) = end
        && things.len() > 1
    {
        for (t, (e, at)) in &things {
            let (gap, reach) = reach_measured(e, p, *at, more);
            if gap + i128::from(skills::route::AT_SPOT) > reach {
                return Err((*t, (gap, reach)));
            }
        }
    }
    Ok(end)
}

/// Point `p`, µm in the zone's frame, in thing `id`'s own ([`carried`] the other way).
fn into_frame(tree: &Tree, id: Id, p: Vec3) -> Option<Vec3> {
    const METRE: i64 = 1_000_000;
    let zero = carried(tree, Some(id), Vec3::ZERO)?;
    let along = |axis: Vec3| {
        let a = carried(tree, Some(id), axis)?;
        let part = |p: i64, a: i64, z: i64| i128::from(p - z) * i128::from(a - z);
        let dot = part(p.x, a.x, zero.x) + part(p.y, a.y, zero.y) + part(p.z, a.z, zero.z);
        i64::try_from(dot / i128::from(METRE)).ok()
    };
    Some(Vec3::new(
        along(Vec3::new(METRE, 0, 0))?,
        along(Vec3::new(0, METRE, 0))?,
        along(Vec3::new(0, 0, METRE))?,
    ))
}

/// The thing's own point the walk of form `form` goes to with arguments `all`, by name and µm in the thing's frame, as
/// the start binds and aims it ([`sim::slots::hand_places::aim_walk`]: a rack's place is put into from the stand point
/// that reaches it, not always the one it names). `None` for a form that does not bind, or with no such walk.
fn walked_to(
    tree: &Tree,
    kinds: &Json,
    (node, entry): (Id, &Json),
    form: &str,
    all: &skills::form_runner::Args,
    build: Build,
) -> Option<(Name, Vec3)> {
    let mut steps = skills::form_runner::bind_with(entry, form, all).ok()?;
    let effects = skills::form_runner::bind_effects_args(entry, form, all).ok()?;
    let held = held_grips(kinds, tree, &effects);
    let grips = |t: Id| held.get(&t).cloned().unwrap_or_default();
    sim::slots::hand_places::aim_walk(tree, node, entry, &effects, &grips, build, &mut steps)
        .ok()?;
    own_walk(&mut steps).map(|(point, at)| (point.clone(), *at))
}

/// The last walk of `steps` to a point of the form's own thing.
fn own_walk(steps: &mut [skills::form_runner::Step]) -> Option<(&Name, &mut Vec3)> {
    steps.iter_mut().rev().find_map(|s| match s {
        skills::form_runner::Step::WalkTo {
            point,
            at,
            on: None,
            approach: false,
            ..
        } => Some((&*point, at)),
        _ => None,
    })
}

/// Whether every one of `needs` ([`put_needs`]) may be in reach of a body by thing `on`, where a walk to it may end
/// (#8799): within [`skills::form_runner::REACH`] of its outline, and [`skills::route::AT_GOAL`] short of that. False only
/// when no such place is near enough to one of them. With a point not known there is nothing to measure: true.
fn may_reach_beside(tree: &Tree, kinds: &Json, needs: &[Id], on: Id, more: i64) -> bool {
    let ring = || {
        let e = entry_in(kinds, tree, &tree.node(tree.handle(on)?)?)?;
        let (corners, _) = sim::spots::footprint(&e)?;
        corners
            .into_iter()
            .map(|c| carried(tree, Some(on), c))
            .collect::<Option<Vec<Vec3>>>()
    };
    let Some(ring) = ring() else { return true };
    let ends = skills::form_runner::REACH + more.max(0) + skills::route::AT_GOAL;
    needs.iter().all(|t| {
        let measured = tree.handle(*t).and_then(|h| {
            let e = entry_in(kinds, tree, &tree.node(h)?)?;
            let at = world_at(tree, *t)?;
            let (_, reach) = reach_measured(&e, at, at, more);
            Some(i128::from(sim::spots::to_outline(at, &ring)) <= reach + i128::from(ends))
        });
        measured.unwrap_or(true)
    })
}

/// The slot argument form `f` puts its thing argument `key` into.
fn put_into<'a>(f: &'a Json, key: &str) -> Option<&'a str> {
    f.get("effects")
        .and_then(Json::arr)?
        .iter()
        .filter(|e| {
            e.get("change").and_then(Json::str) == Some("reparent")
                && e.get("what").and_then(|w| w.get("arg")).and_then(Json::str) == Some(key)
        })
        .find_map(|e| e.get("into")?.get("arg").and_then(Json::str))
}

/// The name of slot `slot` of `entry`, and the stand point it names (else its own name) with [`place_stand`]'s point.
fn stand_of(entry: &Json, slot: u64) -> Option<(&str, &str, [i64; 3])> {
    let i = usize::try_from(slot).ok()?.checked_sub(1)?;
    let (name, d) = entry.get("slots")?.obj()?.get(i)?;
    let stand = d.get("stand").and_then(Json::str).unwrap_or(name);
    Some((name, stand, place_stand(entry, name)?))
}

/// Where slot argument `take` of a form is chosen from (its `select`'s `in`), when it is chosen from free slots.
fn free_slots_in(take: &Json) -> Option<&str> {
    let select = take.get("select")?;
    (take.get("type").and_then(Json::str) == Some("slot")
        && select.get("of").and_then(Json::str) == Some("free_slots"))
    .then(|| select.get("in").and_then(Json::str))
    .flatten()
}

/// Whether slot argument `take` of a form is a thing's place chosen from this thing's own free slots (`select` of
/// `free_slots` `in` `this`): a stand of a rack a bicycle is parked in, a bay a crate is stowed in (#7196).
fn selects_thing_slot(take: &Json) -> bool {
    free_slots_in(take) == Some("this")
}

/// Whether slot argument `take` of a form is chosen from the free slots of another thing (`select` of `free_slots`
/// `in` `here` or `parent`): a place of a board a held sheet is mounted in (#8745).
fn selects_other_slot(take: &Json) -> bool {
    matches!(free_slots_in(take), Some("here" | "parent"))
}

/// The free place of `thing`, whose entry is `entry`, that the left-out slot argument `take` is given
/// ([`thing_slot_pick`]), by its slot's name: a place is full when it holds as many things as its `most` (else one),
/// and places are ranked across x and z from `anchor`, in the zone's frame. One that `refuses` what is put there, by
/// its kinds, is passed over. With none, what its places that the argument may choose are instead.
fn free_place_of(
    tree: &Tree,
    thing: Id,
    entry: &Json,
    take: &Json,
    anchor: Option<Vec3>,
    refuses: &dyn Fn(u64) -> bool,
) -> Result<String, NoPlace> {
    let most = |slot: u64| {
        let i = usize::try_from(slot).ok().and_then(|i| i.checked_sub(1));
        let d = i.and_then(|i| entry.get("slots")?.obj()?.get(i));
        match d.and_then(|(_, d)| d.get("most")) {
            Some(Json::Int(m)) => usize::try_from(*m).unwrap_or(usize::MAX),
            _ => 1,
        }
    };
    let held = |slot: u64| {
        tree.handle(thing)
            .and_then(|h| tree.children(h))
            .map_or(0, |c| {
                c.iter()
                    .filter_map(|c| tree.node(*c))
                    .filter(|n| n.slot() == Some(slot))
                    .count()
            })
    };
    let full = |slot: u64| held(slot) >= most(slot);
    let far = |p: [i64; 3]| {
        let (at, me) = (carried_mm(tree, thing, p)?, anchor?);
        let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
        Some(d(at.x, me.x) + d(at.z, me.z))
    };
    let shut = |slot: u64| full(slot) || refuses(slot);
    thing_slot_pick(entry, take, &shut, &far).ok_or_else(|| {
        let mut no = NoPlace::default();
        for slot in thing_slots(entry, take) {
            if refuses(slot) {
                no.unfit = true;
            } else {
                no.taken = true;
            }
        }
        no
    })
}

/// Why no place is given: some that would take the thing are taken, some do not take it ([`NoPlace::unfit`]), or
/// neither: there is none.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct NoPlace {
    taken: bool,
    unfit: bool,
}

/// The slots of `entry` that slot argument `take` may choose for a thing, by number: those that admit things and are
/// among its choices ([`a_choice`]).
fn thing_slots(entry: &Json, take: &Json) -> impl Iterator<Item = u64> {
    let names = entry.get("slots").and_then(Json::obj).unwrap_or(&[]);
    (1u64..).zip(names).filter_map(move |(slot, (_, d))| {
        (d.get("admits").and_then(Json::str) == Some("thing") && a_choice(take, names, slot))
            .then_some(slot)
    })
}

/// The thing form `f` of `node` puts into its slot argument `key`, as bound in `all`: none when no effect puts one
/// there, or its argument is not bound.
fn put_there(f: &Json, key: &str, node: Id, all: &skills::form_runner::Args) -> Option<Id> {
    let effects = f.get("effects").and_then(Json::arr)?;
    let what = effects
        .iter()
        .filter(|e| {
            e.get("change").and_then(Json::str) == Some("reparent")
                && e.get("into").and_then(|i| i.get("arg")).and_then(Json::str) == Some(key)
        })
        .find_map(|e| e.get("what"))?;
    if what.str() == Some("this") {
        return Some(node);
    }
    match all.get(what.get("arg")?.str()?)? {
        skills::form_runner::Arg::Node(thing) => Some(*thing),
        _ => None,
    }
}

/// Whether the kinds slot `slot` of `on` admits leave `thing` out ([`replica::tree::Rules::refuses_in`], over the world's
/// kinds as the walkers' town carries them): never for no thing, or in a world with no bodies. The write asks this rule
/// only for a thing with solids, so a thing without would be put there.
fn refused_there(
    tree: &Tree,
    bodies: Option<&Bodies>,
    thing: Option<Id>,
    on: Id,
    slot: u64,
) -> bool {
    bodies
        .zip(thing)
        .is_some_and(|(b, t)| b.town.doors.rules.refuses_in(tree, t, on, slot))
}

/// Where a left-out slot argument's places are ranked from, in the zone's frame: the act's node (`anchor` `this`),
/// else the body, at `body_at`.
fn slot_anchor(tree: &Tree, take: &Json, node: Id, body_at: Option<Vec3>) -> Option<Vec3> {
    match take
        .get("select")
        .and_then(|s| s.get("anchor"))
        .and_then(Json::str)
    {
        Some("this") => world_at(tree, node),
        _ => body_at,
    }
}

/// A point of `thing`, mm in its frame, in the zone's frame, µm.
fn carried_mm(tree: &Tree, thing: Id, p: [i64; 3]) -> Option<Vec3> {
    let micro = |v: i64| v.checked_mul(1000);
    carried(
        tree,
        Some(thing),
        Vec3::new(micro(p[0])?, micro(p[1])?, micro(p[2])?),
    )
}

/// The slot of `entry` a left-out slot argument `take` ([`selects_thing_slot`]) is given (#7196): among the slots
/// that admit things, are among its choices ([`a_choice`]) and are not `full`, the one its selector ranks, by each
/// slot's own point in mm of the thing's frame (where the thing goes; a rack's stands share one stand point),
/// measured by `far` (squared, from the anchor; unmeasured ranked after, ties by slot number). None when none is free.
fn thing_slot_pick(
    entry: &Json,
    take: &Json,
    full: &dyn Fn(u64) -> bool,
    far: &dyn Fn([i64; 3]) -> Option<i128>,
) -> Option<String> {
    let names = entry.get("slots").and_then(Json::obj).unwrap_or(&[]);
    let select = take.get("select");
    let mm = |v: Option<&Json>| -> Option<[i64; 3]> {
        let a = v?.arr()?;
        let n = |i: usize| match a.get(i) {
            Some(Json::Int(x)) => i64::try_from(*x).ok(),
            _ => None,
        };
        Some([n(0)?, n(1)?, n(2)?])
    };
    let mut free: Vec<(Option<i128>, u64, &str)> = thing_slots(entry, take)
        .filter(|slot| !full(*slot))
        .filter_map(|slot| {
            let (name, d) = names.get(usize::try_from(slot).ok()? - 1)?;
            // By the slot's own point, where the thing goes: a rack's stands share one stand point.
            Some((mm(d.get("at_mm")).and_then(far), slot, name.as_str()))
        })
        .collect();
    let furthest = select.and_then(|s| s.get("order")).and_then(Json::str) == Some("furthest");
    free.sort_by_key(|(d, slot, _)| {
        let d = match (d, furthest) {
            (Some(d), false) => *d,
            (Some(d), true) => -*d,
            (None, _) => i128::MAX,
        };
        (d, *slot)
    });
    let at = match select.and_then(|s| s.get("rank")) {
        Some(Json::Int(r)) => usize::try_from(*r).ok()?.checked_sub(1)?,
        Some(Json::Str(l)) if l == "last" => free.len().checked_sub(1)?,
        _ => 0,
    };
    free.get(at).map(|(_, _, name)| (*name).to_owned())
}

/// The event of the entry a form's timer the world refused writes (#3991): on the timer's thing, at its due time,
/// changing nothing. Its fields: 1 the timer, 2 the refusal's name (a need's reason, `thing-missing`, a binder's),
/// 3 the form, 4 the refusal's detail.
pub const TIMER_REFUSED: &str = "souls:timer-refused";

fn timer_refused(t: &Timer, node: Id, form: &str, e: &Refusal) -> Effect {
    let text = |s: &str| replica::encode::Value::Bytes(s.as_bytes().to_vec());
    Effect {
        envelope: replica::effects::Envelope {
            sequence: 0,
            at: t.due,
            cause: replica::effects::Cause::World,
            actor: Actor::World,
            audience: replica::world_model::Audience::Everyone,
            node,
        },
        body: Body::Changes(Vec::new()),
        events: Some(vec![replica::effects::Event {
            name: Name::new(TIMER_REFUSED).unwrap_or_else(|| unreachable!("a name")),
            fields: BTreeMap::from([
                (1, t.id.to_value()),
                (2, text(e.name)),
                (3, text(form)),
                (4, text(&e.detail)),
            ]),
            changes: Vec::new(),
            rest: replica::effects::Rest::new(),
        }]),
        rest: replica::effects::Rest::new(),
    }
}

fn name(t: &'static str) -> Name {
    Name::new(t).unwrap_or_else(|| unreachable!("a literal name"))
}

fn refusal(name: &'static str, detail: impl Into<String>) -> Refusal {
    Refusal {
        name,
        detail: detail.into(),
    }
}

/// A `thing-missing` refusal's words (#8531): the thing the act named is not in the world (eaten, cut up or removed
/// since it was seen, or an id that never was), by its short id, which the client names, and the way on.
fn gone_words(node: Id) -> String {
    format!(
        "{} is not in the world (gone since it was seen, or never was); next: find one like it, then ask again",
        replica::world_model::show(node)
    )
}

/// `place.none-free` for the places `key` names, with its next step (E16): the only seat, taken, is not a dead end.
fn none_free_refusal(key: &str) -> Refusal {
    refusal(
        sim::commit::bind::NONE_FREE,
        format!("{key}; next: wait until one is free, or ask for another place"),
    )
}

/// `child-not-admitted`, the name the write refuses a thing with solids by, before any walk: no place of `on` that argument `key` may
/// choose takes `thing`, free or not (#8745).
fn none_takes_refusal(key: &str, thing: Id, on: Id) -> Refusal {
    let show = replica::world_model::show;
    refusal(
        "child-not-admitted",
        format!(
            "{key}: no place of {} takes {}; next: put it somewhere else, or ask with a thing one of them takes",
            show(on),
            show(thing)
        ),
    )
}

/// A walker's ask for its way (C21): the node it stands on, where it stands, the corner it aims at and its leg's end.
type Way = (Id, [i64; 2], [i64; 2], [i64; 2]);

/// The current request for each exact form cursor. A new payload or map gets a new generation.
#[derive(Default)]
struct Planning {
    generation: u64,
    current: BTreeMap<FormKey, (FormQuestion, Arc<Versions>)>,
    answers: BTreeMap<FormKey, FormAnswer>,
    queued: BTreeMap<FormKey, FormQuestion>,
}

impl Planning {
    fn keep(&mut self, context: &BTreeMap<Id, (Id, usize, usize)>) {
        self.current
            .retain(|k, _| context.get(&k.body) == Some(&(k.intent, k.stage, k.step)));
        self.answers.retain(|k, _| self.current.contains_key(k));
        self.queued.retain(|k, _| self.current.contains_key(k));
    }

    fn receive(&mut self, answers: BTreeMap<FormKey, FormAnswer>) {
        for (key, a) in answers {
            if self
                .current
                .get(&key)
                .is_some_and(|(q, map)| q.generation == a.generation && Arc::ptr_eq(map, &a.map))
            {
                self.answers.insert(key, a);
            }
        }
    }

    fn answer(&self, key: &FormKey, map: &Arc<Versions>) -> Option<&FormResult> {
        let (q, current_map) = self.current.get(key)?;
        let a = self.answers.get(key)?;
        (q.generation == a.generation && Arc::ptr_eq(current_map, map) && Arc::ptr_eq(&a.map, map))
            .then_some(&a.result)
    }

    /// A line answer is one-shot, like the ordinary planner's Found batch. Keeping it after use would reinstall
    /// the same partial/blocked line instead of asking for a new search. Duplicate late batches are then ignored.
    fn line(
        &mut self,
        key: FormKey,
        body: Moved,
        to: Vec3,
        map: &Arc<Versions>,
    ) -> Option<Result<sim::walk::town::Line, Refusal>> {
        let matches = self.current.get(&key).is_some_and(|(q, _)| {
            same_asker(&q.query, &q.body, &body) && q.query == (FormQuery::Line { to })
        });
        let answer = self.answer(&key, map).cloned();
        if answer.is_some() {
            self.current.remove(&key);
            self.answers.remove(&key);
            self.queued.remove(&key);
        }
        match answer {
            Some(FormResult::Line(line)) if matches => Some(line),
            _ => None,
        }
    }

    fn ask(
        &mut self,
        key: FormKey,
        body: Moved,
        query: FormQuery,
        map: &Arc<Versions>,
    ) -> Option<FormResult> {
        let unchanged = self.current.get(&key).is_some_and(|(q, m)| {
            same_asker(&q.query, &q.body, &body) && q.query == query && Arc::ptr_eq(m, map)
        });
        if !unchanged {
            self.generation += 1;
            let q = FormQuestion {
                key,
                generation: self.generation,
                body,
                query,
            };
            self.current.insert(key, (q, Arc::clone(map)));
            self.answers.remove(&key);
        }
        if let Some(answer) = self.answer(&key, map) {
            return Some(answer.clone());
        }
        self.queued.insert(key, self.current[&key].0.clone());
        None
    }
}

/// Whether a question asked for `asked` still stands for the body as it is now (S11). A walk's place and legs are
/// asked for the body exactly as it stood. A line is asked for a walker on its way, and a walker waiting for one is
/// still pushed along by those round it: its line stands while it is on the same floor, and the line it gets is the
/// planner's from where it was, which it follows from where it is, or asks again when pushed off it
/// (`Town::corner_planned`). Asked again for each new pose, a jostled walker's line was never the current one when it
/// came back, and the walker waited for it, standing, for as long as the crowd round it moved.
fn same_asker(query: &FormQuery, asked: &Moved, now: &Moved) -> bool {
    match query {
        FormQuery::Line { .. } => sim::walk::node_of(asked) == sim::walk::node_of(now),
        FormQuery::Walk { .. } => asked == now,
    }
}

/// The run's cursor its things made where its body stands are asked for (#6520): the body, its intent, its stage and
/// its step (the one past its last: its steps are done).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct MakeKey {
    pub body: Id,
    pub intent: Id,
    pub stage: usize,
    pub step: usize,
}

/// One cursor's ask for its places: the pose its body stood in when it was planned, the kinds in order, whether it is
/// the second ask (the body was moved off the first), and whether it is on its way to the checker.
struct MakeAsked {
    pose: replica::pose::Pose,
    kinds: Vec<Name>,
    again: bool,
    sent: bool,
}

/// Forms' things made where the body stands (#6520), between a runner's ask and the tick its answer is judged at:
/// asked (each sent once to the edit checker's thread by the clock, `crate::answers`), back from the checker, and
/// judged, kept for the runner's next ask.
#[derive(Default)]
struct Makes {
    asked: BTreeMap<MakeKey, MakeAsked>,
    back: Vec<(MakeKey, R<crate::setdown::CheckedMakes>)>,
    ready: BTreeMap<MakeKey, MakePlan>,
}

/// What a plan back from the edit checker comes to at the tick (#6520): ask again from this pose, or the runner's
/// answer.
#[derive(Debug, PartialEq)]
pub enum Judged {
    Again(replica::pose::Pose),
    Plan(MakePlan),
}

/// Judges a plan made with the body at `asked` (the second ask's when `again`) as the bodies stand now: the body
/// `now` (`None`: gone, `intent.no-body`), and `moving`, the bodies the controller holds (`None` in a world without
/// them). Moved off its pose by more than a walk's [`skills::route::AT_GOAL`], or onto another node, the body is asked
/// for once more, and a second miss is `setdown.no-room`. Else the checker's refusal, or G2's kept guard judging the
/// bodies now (lookups only), is the answer by name; safe, the places in the order asked.
pub fn judge_made(
    asked: replica::pose::Pose,
    again: bool,
    now: Option<replica::pose::Pose>,
    checked: R<crate::setdown::CheckedMakes>,
    moving: Option<&[sim::edit::safety::Who]>,
) -> Judged {
    let Some(now) = now else {
        return Judged::Plan(MakePlan::Refused(name("intent.no-body"), NO_BODY.into()));
    };
    let (a, b) = (asked.position, now.position);
    let (dx, dz) = (i128::from(a.x - b.x), i128::from(a.z - b.z));
    let tol = i128::from(skills::route::AT_GOAL);
    if now.frame != asked.frame || dx * dx + dz * dz > tol * tol {
        return match again {
            false => Judged::Again(now),
            true => Judged::Plan(MakePlan::Refused(name("setdown.no-room"), MOVED_OFF.into())),
        };
    }
    let placed = checked.and_then(|c| {
        let judged = match moving {
            Some(m) => crate::buildsafe::judged(c.souls, m),
            None => c.souls,
        };
        crate::setdown::verdict(&c.guard.judge(&judged))?;
        Ok(c.made)
    });
    Judged::Plan(match placed {
        Ok(made) => MakePlan::Places(
            made.into_iter()
                .map(|m| replica::host::Made {
                    node: m.node,
                    kind: m.kind,
                    parent: m.parent,
                    pose: m.pose,
                    fields: m.fields,
                })
                .collect(),
        ),
        Err(r) => MakePlan::Refused(
            Name::new(r.name).unwrap_or_else(|| name("setdown.no-room")),
            r.detail,
        ),
    })
}

/// A make plan's words when the body is not in the world's view (#7192).
const NO_BODY: &str = "the body is not where the world sees bodies now; try again once it stands";
/// A make plan's words when the body moved off where its things were planned, twice (#7192).
const MOVED_OFF: &str =
    "the body moved off where its things were planned; try again standing still";

/// What a point of a thing is on, up the world's tree ([`Sight::host`]).
enum Host {
    /// A floor a body stands on, and the point in its frame.
    Floor(Id, Vec3),
    /// The body that holds it.
    Holder(Id),
}

/// What the runner sees: the bodies as the controller had them at the call, the town's corners and the tree.
struct Sight<'a> {
    bodies: Arc<BTreeMap<Id, Moved>>,
    /// The bodies carried across a link now.
    carrying: Arc<BTreeSet<Id>>,
    split: Option<RefCell<Split<'a>>>,
    builds: Arc<BTreeMap<Id, Build>>,
    tree: &'a Tree,
    kind: Name,
    /// The world's entries by kind, for a thing's points and bounds.
    kinds: &'a Json,
    /// The thing argument each body's run moves at or toward ([`AT_ARG`]).
    toward: &'a BTreeMap<Id, Id>,
    /// Each walker that asked its way this call (C21): the node it stands on, where it stands, the corner it aims at
    /// and its leg's end, x and z µm.
    asked: RefCell<BTreeMap<Id, Way>>,
    context: BTreeMap<Id, (Id, usize, usize)>,
    /// Each run's walk in progress to a named point: its step, the point's node and the point's name (C34, #3599).
    walks: BTreeMap<Id, (usize, Id, Name)>,
    /// The bodies whose walk in progress is an approach to a move's point (#3688).
    approaches: BTreeSet<Id>,
    /// #8300: of those, each one whose form sets fields of its thing: the thing and those fields' new values, so the
    /// approach is aimed clear of what a moving part would sweep.
    swing_sets: BTreeMap<Id, (Id, Vec<(u64, replica::encode::Value)>)>,
    /// Each run's walk in progress right before a sit into a slot the places hold: its step, the seat's floor and its
    /// stand point on that floor (moved clear at registration when the entry's point is blocked).
    sit_walks: BTreeMap<Id, (usize, Id, Vec3)>,
    /// The bodies whose walk in progress is to be there, not to act from there ([`Forms::goal_walks`]).
    goals: BTreeSet<Id>,
    /// The reach of the move each walk in progress comes right before ([`Forms::walk_moves`]), µm.
    walk_moves: BTreeMap<Id, i64>,
    planning: &'a RefCell<Planning>,
    map: Arc<Versions>,
    /// The forms' things made where the body stands, asked and answered (#6520).
    makes: &'a RefCell<Makes>,
    /// Each form walker's near bodies and carried loads, as the bodies' own walks see them (`Runner::near`, within
    /// the walk's [`skills::route::RANGE`]): a form's walk keeps apart from them on the same terms (#7261).
    near: BTreeMap<Id, Vec<replica::host::Near>>,
    /// The marks of each form walker and the bodies near it, as a body's own walk reads them (`Runner::marks_of`,
    /// #7273): waiting for a link, giving way, standing on a granted spot.
    marks: BTreeMap<Id, BTreeMap<u64, replica::encode::Value>>,
}

impl Sight<'_> {
    /// #8744: the stand point `point` of `target`, `at` in the zone's frame, when `body` can walk to it now: a place to
    /// stand ([`Sight::stand_within`]) no further from it than a walk ends from its goal ([`skills::route::AT_GOAL`]).
    /// Else why not, as far as [`Sight::no_stand`] knows.
    fn put_stand(
        &self,
        body: Id,
        target: Id,
        point: &Name,
        at: Option<Vec3>,
    ) -> Result<[i64; 2], Option<sim::moves::NoStand>> {
        // The least reach whose search takes a walk's end in on every side.
        let reach = 2 * skills::route::AT_GOAL;
        match self.stand_within(body, target, point, reach) {
            Some([x, z]) => {
                let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
                let goal = i128::from(skills::route::AT_GOAL);
                at.filter(|p| d(p.x, x) + d(p.z, z) <= goal * goal)
                    .map(|_| [x, z])
                    .ok_or(None)
            }
            None => Err(self.no_stand(body, target, point, reach)),
        }
    }

    /// #8799: a spot beside `on` from which `body` reaches every one of `needs` wherever a walk onto it ends
    /// ([`skills::route::AT_SPOT`] round it), as its offset from `on` in `on`'s parent's frame: on each of the four sides
    /// the point nearest the first of them, a body's radius and room off, the nearest first, where the ground has a place
    /// to stand joined on foot to where the body stands. Four lookups at the most, and no walk searched for. Who stands
    /// there now is not read.
    fn spot_beside(&self, body: Id, on: Id, needs: &[Id]) -> Option<Vec3> {
        let me = self.bodies.get(&body)?;
        let n = self.tree.node(self.tree.handle(on)?)?;
        let entry = entry_in(self.kinds, self.tree, &n)?;
        let ([_, _, half, _], _) = sim::spots::footprint(&entry)?;
        let more = Geometry::reach_more(self, body);
        let things = needs
            .iter()
            .map(|t| {
                let n = self.tree.node(self.tree.handle(*t)?)?;
                Some((
                    entry_in(self.kinds, self.tree, &n)?,
                    world_at(self.tree, *t)?,
                ))
            })
            .collect::<Option<Vec<_>>>()?;
        let first = into_frame(self.tree, on, things.first()?.1)?;
        let (x, z) = (
            first.x.clamp(-half.x, half.x),
            first.z.clamp(-half.z, half.z),
        );
        let off = self.builds.get(&body)?.size.radius_mm() * 1_000 + skills::route::ROOM;
        // A walk ends this near the spot, and the ground's place this near it.
        let short = i128::from(2 * skills::route::AT_SPOT);
        let mut spots: Vec<(i128, Vec3)> = [
            Vec3::new(x, 0, half.z + off),
            Vec3::new(x, 0, -half.z - off),
            Vec3::new(half.x + off, 0, z),
            Vec3::new(-half.x - off, 0, z),
        ]
        .into_iter()
        .filter_map(|spot| {
            let from = carried(self.tree, Some(on), spot)?;
            let gaps = things.iter().map(|(e, at)| {
                let (gap, reach) = reach_measured(e, from, *at, more);
                (gap + short <= reach).then_some(gap)
            });
            Some((gaps.collect::<Option<Vec<_>>>()?.first().copied()?, spot))
        })
        .collect();
        spots.sort_by_key(|(gap, _)| *gap);
        let (floor, _) = self.body_on_floor(body, me);
        let spot = self.with_view(body, |view| {
            spots.iter().map(|(_, spot)| *spot).find(|spot| {
                let stands = || {
                    let (f, p) = self.carry(view, on, *spot, &|f| self.same_frame(f, floor))?;
                    let near = view.stand_near(f, p, skills::route::AT_SPOT, None)?;
                    let end =
                        view.stand_reached(f, near, (sim::walk::node_of(me), me.pose.position))?;
                    let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
                    let most = i128::from(skills::route::AT_SPOT);
                    (d(end.x, p.x) + d(end.z, p.z) <= most * most).then_some(())
                };
                stands().is_some()
            })
        })??;
        let turn = n
            .place()
            .map_or(replica::pose::Quat::IDENTITY, |p| p.orientation);
        turn.rotate(spot).ok()
    }

    fn with_view<T>(&self, body: Id, f: impl FnOnce(&View<'_>) -> T) -> Option<T> {
        let size = self.builds.get(&body)?.size;
        let mut split = self.split.as_ref()?.try_borrow_mut().ok()?;
        let Split {
            shared,
            scratches,
            lines,
            spent,
        } = &mut *split;
        let view = shared
            .view_for(
                size,
                &mut scratches[0],
                sim::walk::town::Lines::All(lines),
                spent,
            )
            .ok()?;
        Some(f(&view))
    }
    fn key(&self, body: Id, step: usize, kind: FormKind) -> Option<FormKey> {
        let &(intent, stage, _) = self.context.get(&body)?;
        Some(FormKey {
            body,
            intent,
            stage,
            step,
            kind,
        })
    }

    /// A node's place in the tree, its parents' positions added (their turns are not: things stand upright).
    fn place(&self, node: Id) -> Option<Vec3> {
        let mut at = Vec3::ZERO;
        let mut id = node;
        for _ in 0..64 {
            let n = self.tree.node(self.tree.handle(id)?)?;
            if let Some(p) = n.place() {
                at = Vec3::new(
                    at.x + p.position.x,
                    at.y + p.position.y,
                    at.z + p.position.z,
                );
            }
            if let Some(s) = slot_at(self.tree, &n) {
                at = at.plus(s).ok()?;
            }
            match n.parent() {
                Some(p) => id = p,
                None => return Some(at),
            }
        }
        None
    }

    /// Point `at` of node `node`'s frame carried onto the floor of `node` nearest its height (#3688), when `node` has
    /// floors: `None` when it has none. A floor's heights are its surfaces' (N1's `F_SURFACES`, mm in the thing's
    /// frame) and its rooms': every floor node stands at the thing's origin, so its place says nothing of its height
    /// (#1960: an upper landing's door was carried onto the ground floor, where no place is within an arm of it).
    fn floor_of(&self, node: Id, at: Vec3) -> Option<(Id, Vec3)> {
        use import_eden::{FLOOR, ROOM};
        use replica::encode::Value;
        let mm = |v: &Value| match v {
            Value::Uint(n) => i64::try_from(*n).ok(),
            Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
            _ => None,
        };
        let floor = self
            .tree
            .children(self.tree.handle(node)?)?
            .iter()
            .filter_map(|&c| self.tree.node(c))
            .filter(|f| plain(f.kind()) == FLOOR)
            .filter_map(|f| {
                let place = f.place()?;
                let surfaces = match f.fields().get(&sim::ground::scene::F_SURFACES) {
                    Some(Value::Array(rows)) => rows.as_slice(),
                    _ => &[],
                };
                let rooms = self
                    .tree
                    .children(self.tree.handle(f.id())?)?
                    .iter()
                    .filter_map(|&c| self.tree.node(c))
                    .filter(|r| plain(r.kind()) == ROOM)
                    .filter_map(|r| Some(r.place()?.position.y));
                let off = surfaces
                    .iter()
                    .filter_map(|r| match r {
                        Value::Array(r) => r.first().and_then(mm).map(|y| y * 1000),
                        _ => None,
                    })
                    .chain(rooms)
                    .map(|y| (y - at.y).abs())
                    .min()
                    .unwrap_or((place.position.y - at.y).abs());
                Some((off, f.id(), place))
            })
            .min_by_key(|(off, _, _)| *off)
            .map(|(_, id, place)| (id, place))?;
        let [w, x, y, z] = floor.1.orientation.parts();
        // Its turn back; a half turn (w 0) is its own, with every sign changed (#5629).
        let back = replica::pose::Quat::new(w, -x, -y, -z)
            .or_else(|_| replica::pose::Quat::new(-w, x, y, z))
            .ok()?;
        let local = back.rotate(at.minus(floor.1.position).ok()?).ok()?;
        Some((floor.0, local))
    }

    /// A walk to a building's named area, resolved onto the building's own room and floor (C34, #3599). `body`'s run
    /// walks, at step `step`, to point `at` of node `node`'s frame, a point its entry names as an `areas` entry of a
    /// thing on `node` that has floors: the area is the thing's room of that name, on that room's floor (a lantern room
    /// four floors up, whatever height the kind's area gives), else the thing's only floor; the point is carried into
    /// the floor's frame (the thing's), at the room's height. An area that is no room is on the thing's floor where a
    /// body may stand within `reach` of it, the nearest such in height; with none, it is off the thing's floors (a
    /// house's back garden, a bridge's ends) and planned as any other point, on the open ground under it, as today's
    /// game walks to an area by its centre. `None` for any other walk, planned as before. With `drawn`, `at` is already
    /// laid on the thing's own drawn shape ([`Sight::on_shape`]), so it is not fitted to the thing's floors again.
    fn area_floor(
        &self,
        body: Id,
        step: usize,
        node: Id,
        at: Vec3,
        reach: i64,
        drawn: bool,
    ) -> Option<(Id, Vec3)> {
        use import_eden::{F_ORIGIN, FLOOR, ROOM};
        let &(at_step, thing, ref point) = self.walks.get(&body)?;
        if at_step != step {
            return None;
        }
        let th = self.tree.handle(thing)?;
        let n = self.tree.node(th)?;
        if n.parent() != Some(node) {
            return None;
        }
        entry_in(self.kinds, self.tree, &n)?
            .get("areas")?
            .get(point.as_str())?;
        let place = n.place()?;
        let floors: Vec<_> = self
            .tree
            .children(th)?
            .iter()
            .filter_map(|&c| self.tree.node(c))
            .filter(|f| plain(f.kind()) == FLOOR)
            .collect();
        if floors.is_empty() {
            return None;
        }
        // The room the area names: its origin is `<thing>/<area>` (an area's `_` is a room id's `-`).
        let names = [point.as_str().to_owned(), point.as_str().replace('_', "-")];
        let room = floors.iter().find_map(|f| {
            self.tree
                .children(self.tree.handle(f.id())?)?
                .iter()
                .filter_map(|&c| self.tree.node(c))
                .filter(|r| plain(r.kind()) == ROOM)
                .find(|r| match r.fields().get(&F_ORIGIN) {
                    Some(replica::encode::Value::Bytes(o)) => names
                        .iter()
                        .any(|nm| o.ends_with(format!("/{nm}").as_bytes())),
                    _ => false,
                })
                .map(|r| (f.id(), r.place().map(|p| p.position.y)))
        });
        let [w, x, yq, z] = place.orientation.parts();
        // Its turn back; a half turn (w 0) is its own, with every sign changed (#5629).
        let back = replica::pose::Quat::new(w, -x, -yq, -z)
            .or_else(|_| replica::pose::Quat::new(-w, x, yq, z))
            .ok()?;
        let local = back.rotate(at.minus(place.position).ok()?).ok()?;
        if let Some((floor, y)) = room {
            return Some((floor, Vec3::new(local.x, y.unwrap_or(local.y), local.z)));
        }
        let own: Vec<Id> = floors.iter().map(|f| f.id()).collect();
        if let Some(on) = self.stand_on(body, th, &own, local, reach, false) {
            return Some(on);
        }
        // Deck-stand (#1960): a thing with no rooms is sized by its own floors and stairs, not by its kind's frame (a
        // bridge laid along a path in the world's frame, its pose the world's origin; a flight three times the kind's
        // height). Its kind's areas are fitted to them, axis by axis (the areas' span onto the floors' and stairs'),
        // and the area is on a floor that stands a body near the fitted point, else on the ground under it.
        let roomless = floors.iter().all(|f| {
            self.tree
                .handle(f.id())
                .and_then(|h| self.tree.children(h))
                .is_some_and(|cs| {
                    cs.iter()
                        .filter_map(|&c| self.tree.node(c))
                        .all(|r| plain(r.kind()) != ROOM)
                })
        });
        if !roomless {
            return None;
        }
        let entry = self.kinds.get(entry_of(&n))?;
        // A point on the thing's own drawn shape is in its floors' frame already: fitted again, the kind's areas'
        // span stretched onto the floors would carry it off the thing (a flower garden's path 670 m away, #6820).
        let fitted = if drawn {
            local
        } else {
            fit(&areas_span(entry)?, &extent(self.tree, &own)?, local)
        };
        // A body is in an area within its radius: its floor is sought within that and `reach`.
        let reach = match entry.get("areas")?.get(point.as_str())?.get("radius_mm") {
            Some(Json::Int(r)) => {
                reach.saturating_add(i64::try_from(*r).unwrap_or(0).saturating_mul(1000))
            }
            _ => reach,
        };
        if let Some(on) = self.stand_on(body, th, &own, fitted, reach, true) {
            return Some(on);
        }
        let on_node = place
            .position
            .plus(place.orientation.rotate(fitted).ok()?)
            .ok()?;
        Some((node, on_node))
    }

    /// Where a body may stand within `reach` of point `p` of thing `th`'s frame on one of the floors `own` of the thing,
    /// else, when `beyond`, on a floor its links land on (the roof its flight leads up to, #1960): that floor and the
    /// place, in that floor's frame, the one nearest `p` in height.
    fn stand_on(
        &self,
        body: Id,
        th: replica::tree::Handle,
        own: &[Id],
        p: Vec3,
        reach: i64,
        beyond: bool,
    ) -> Option<(Id, Vec3)> {
        let thing = self.tree.node(th)?.id();
        self.with_view(body, |v| {
            let others: Vec<Id> = if beyond {
                v.floors_reached(thing)
                    .into_iter()
                    .filter(|f| !own.contains(f))
                    .collect()
            } else {
                Vec::new()
            };
            [own, &others[..]]
                .iter()
                .find_map(|floors| self.nearest_on(v, th, floors, p, reach))
        })
        .flatten()
    }

    /// [`Sight::stand_on`] on the floors `floors` alone.
    fn nearest_on(
        &self,
        v: &View<'_>,
        th: replica::tree::Handle,
        floors: &[Id],
        p: Vec3,
        reach: i64,
    ) -> Option<(Id, Vec3)> {
        floors
            .iter()
            .filter_map(|&f| {
                let owner = self.tree.node(self.tree.handle(f)?)?.parent()?;
                let oh = self.tree.handle(owner)?;
                // Carried through the frame both stand in (the open ground, for two things on it).
                let at = if oh == th {
                    p
                } else {
                    let up = self.tree.handle(self.tree.node(th)?.parent()?)?;
                    let w = xform_to(self.tree, th, up).ok()?.point(p).ok()?;
                    sim::links::back(&xform_to(self.tree, oh, up).ok()?, w).ok()?
                };
                let s = v.stand_near(f, at, reach, None)?;
                Some(((s.y - at.y).abs(), f, s))
            })
            .min_by_key(|c| c.0)
            .map(|(_, f, s)| (f, s))
    }
}

/// The span `[least, most]` of an entry's areas on each axis, µm in its kind's frame.
fn areas_span(entry: &Json) -> Option<[[i64; 2]; 3]> {
    let mut span: Option<[[i64; 2]; 3]> = None;
    for (_, a) in entry.get("areas")?.obj()? {
        let at = a.get("at_mm")?.arr()?;
        let mut p = [0i64; 3];
        for (k, v) in at.iter().take(3).enumerate() {
            match v {
                Json::Int(n) => p[k] = i64::try_from(*n).ok()?.checked_mul(1000)?,
                _ => return None,
            }
        }
        let s = span.get_or_insert([[p[0]; 2], [p[1]; 2], [p[2]; 2]]);
        for k in 0..3 {
            s[k] = [s[k][0].min(p[k]), s[k][1].max(p[k])];
        }
    }
    span
}

/// #8563: how far past its building's floors on the plan a point may lie and still be measured from them, µm: a door
/// in an outer wall and its handles stand at, or a hand past, the floors' edge.
const OVER_FLOOR: i64 = 1_500_000;

/// The span on each axis of a thing's floors' surfaces and stairs (the floors `floors`, `F_SURFACES` and `F_STAIRS`),
/// µm in the thing's frame (its floors stand at its origin).
fn extent(tree: &replica::tree::Tree, floors: &[Id]) -> Option<[[i64; 2]; 3]> {
    use replica::encode::Value as V;
    let int = |v: &V| match v {
        V::Uint(n) => i64::try_from(*n).ok(),
        V::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    };
    let arr = |v: &V| match v {
        V::Array(a) => a.clone(),
        _ => Vec::new(),
    };
    let mut span: Option<[[i64; 2]; 3]> = None;
    let mut add = |x: i64, y: i64, z: i64| {
        let p = [x * 1000, y * 1000, z * 1000];
        let s = span.get_or_insert([[p[0]; 2], [p[1]; 2], [p[2]; 2]]);
        for k in 0..3 {
            s[k] = [s[k][0].min(p[k]), s[k][1].max(p[k])];
        }
    };
    let points = |v: &V| -> Vec<(i64, i64)> {
        arr(v)
            .iter()
            .filter_map(|p| match arr(p).as_slice() {
                [x, z, ..] => Some((int(x)?, int(z)?)),
                _ => None,
            })
            .collect()
    };
    for &f in floors {
        let n = tree.node(tree.handle(f)?)?;
        if let Some(v) = n.fields().get(&import_eden::F_SURFACES) {
            for s in arr(v) {
                if let [y, ring] = arr(&s).as_slice() {
                    let y = int(y)?;
                    points(ring).into_iter().for_each(|(x, z)| add(x, y, z));
                }
            }
        }
        if let Some(v) = n.fields().get(&import_eden::F_STAIRS) {
            for r in arr(v) {
                let r = arr(&r);
                let (Some(y0), Some(y1)) = (r.get(4).and_then(int), r.get(5).and_then(int)) else {
                    continue;
                };
                for (x, z) in r.get(6).map(points).unwrap_or_default() {
                    add(x, y0, z);
                    add(x, y1, z);
                }
            }
        }
    }
    span
}

/// Point `p` of a kind's frame fitted to a thing, axis by axis: the areas' span `areas` onto the thing's span `thing`;
/// on an axis where the areas do not spread, the middle of the thing's span.
fn fit(areas: &[[i64; 2]; 3], thing: &[[i64; 2]; 3], p: Vec3) -> Vec3 {
    let axis = |k: usize, v: i64| {
        let ([a0, a1], [t0, t1]) = (areas[k], thing[k]);
        if a1 > a0 {
            let f = i128::from(v - a0) * i128::from(t1 - t0) / i128::from(a1 - a0);
            t0 + i64::try_from(f).unwrap_or(0)
        } else {
            t0 + (t1 - t0) / 2
        }
    };
    Vec3::new(axis(0, p.x), axis(1, p.y), axis(2, p.z))
}

impl Sight<'_> {
    /// The radius of the area a body walks to, at step `step`, to be there (no move or sit after it): the walk may end
    /// within reach of the area's circle. `None` for any other walk.
    fn area_radius(&self, body: Id, step: usize) -> Option<i64> {
        if !self.goals.contains(&body) {
            return None;
        }
        let &(at_step, thing, ref point) = self.walks.get(&body)?;
        if at_step != step {
            return None;
        }
        let n = self.tree.node(self.tree.handle(thing)?)?;
        let r = self
            .kinds
            .get(entry_of(&n))?
            .get("areas")?
            .get(point.as_str())?
            .get("radius_mm")?;
        match r {
            Json::Int(mm) => i64::try_from(*mm).ok()?.checked_mul(1000),
            _ => None,
        }
    }

    fn on_shape(&self, body: Id, step: usize, node: Id) -> Option<Vec3> {
        let &(at_step, thing, ref point) = self.walks.get(&body)?;
        if at_step != step {
            return None;
        }
        let n = self.tree.node(self.tree.handle(thing)?)?;
        if n.parent() != Some(node) {
            return None;
        }
        let entry = self.kinds.get(entry_of(&n));
        if let Some(at) = entry.and_then(|e| on_drawn_shape(&n, e, point.as_str())) {
            return Some(at);
        }
        // A thing argument names no point of the thing (#4072): the walk goes to the nearest place on its own shape,
        // from where the body stands, carried into the thing's parent's frame.
        let me = self.bodies.get(&body)?;
        let (frame, parent, p) = (
            self.place(me.pose.frame.node)?,
            self.place(node)?,
            me.pose.position,
        );
        nearest_on_drawn_shape(&n, [frame.x + p.x - parent.x, frame.z + p.z - parent.z])
    }

    /// The footprint of the thing argument a body walks to at step `step` (#4072), when the thing is a child of `node`,
    /// not a body, names no point of its entry (a base form's `go_to`, `wait_by`, `touch`, `lean_on`) and its entry
    /// gives bounds ([`sim::spots::footprint`], the rule [`Sight::to_thing`] judges reach by): the floor it stands
    /// over, its corners and its middle carried onto that floor, whether the walk ends on it, and how near its outline
    /// it ends.
    ///
    /// - A walk to be at a walkable thing ([`sim::spots::walkable`]: a stage, a rug, a deck, a court) ends on it.
    /// - A walk right before a move ends within that move's own reach of the outline, as [`Sight::to_thing`] measures
    ///   it from the body's edge, less how near a walk comes to its end ([`skills::route::AT_GOAL`]): so a `touch`
    ///   after it is in reach.
    /// - Any other walk ends within `reach` (the form's) of the outline.
    fn footprint_walk(
        &self,
        body: Id,
        step: usize,
        node: Id,
        reach: i64,
    ) -> Option<(Id, [Vec3; 4], Vec3, bool, i64)> {
        let &(at_step, thing, ref point) = self.walks.get(&body)?;
        if at_step != step || self.bodies.contains_key(&thing) {
            return None;
        }
        let n = self.tree.node(self.tree.handle(thing)?)?;
        if n.parent() != Some(node) {
            return None;
        }
        let entry = self.kinds.get(entry_of(&n))?;
        let named = ["points", "slots", "areas"]
            .iter()
            .any(|s| entry.get(s).and_then(|x| x.get(point.as_str())).is_some());
        if named {
            return None;
        }
        let (corners, _) = sim::spots::footprint(entry)?;
        let on = self.goals.contains(&body) && sim::spots::walkable(entry);
        let reach = match self.walk_moves.get(&body) {
            Some(&r) => {
                let radius = self.builds.get(&body)?.size.radius_mm() * 1000;
                (r + radius - skills::route::AT_GOAL).clamp(sim::spots::REACH_PITCH, reach)
            }
            None => reach,
        };
        // #8812: carried up the world's tree, each slot's point included, as every other point of an act's walk is: the
        // thing it stands on may have been moved since the walking map last heard of it.
        let (floor, ring, middle) = self.with_view(body, |v| {
            let on_floor = |p: Vec3| {
                let (parent, p) = up_one(self.tree, &n, p)?;
                match self.host(v, parent, p)? {
                    Host::Floor(floor, p) => Some((floor, p)),
                    Host::Holder(_) => None,
                }
            };
            let (floor, middle) = on_floor(Vec3::ZERO)?;
            let mut ring = [Vec3::ZERO; 4];
            for (r, c) in ring.iter_mut().zip(corners) {
                let (f, p) = on_floor(c)?;
                if f != floor {
                    return None;
                }
                *r = p;
            }
            Some((floor, ring, middle))
        })??;
        Some((floor, ring, middle, on, reach))
    }
}

/// Point `point` of entry `entry` laid on thing `n`'s own shape, when `n` is drawn in its parent's frame (placed at its
/// origin, with a line or an outline field), as Eden's land features are: on its line ([`on_line`]) when the entry
/// is long along x (a hedge's, a bridge's: x at least twice z), else on the box of its line's or outline's points
/// ([`on_outline`]: a pond, a garden, a winding channel). `None` for any other thing or point.
pub fn on_drawn_shape(n: &replica::tree::NodeRef<'_>, entry: &Json, point: &str) -> Option<Vec3> {
    let p = ["points", "areas"]
        .iter()
        .find_map(|k| um(entry.get(k)?.get(point)?.get("at_mm")))?;
    laid_on_drawn_shape(n, entry, p)
}

/// How far round the point of a move out of reach [`Sight::stand_within`] looks for a place to stand, at the most,
/// µm (#8187): `sim::spots::within`'s rings, a tenth of a metre apart, are 30 at this, about 2,900 places, each one
/// lookup on the walk map, in the one pass it makes with no walker; the clock thread asks it once per refusal
/// answered. A bound only: no hand's or foot's move reaches beyond 700 mm, about 130 places.
pub const STAND_WITHIN_MOST: i64 = 3_000_000;

/// Point `p` of entry `entry`'s own frame (µm) laid on thing `n`'s own shape, as [`on_drawn_shape`] lays a named point:
/// the rule a walk to such a thing's point goes by, which its reach is measured by too (#8187: a garden bed's soil,
/// drawn over its area, was measured at the world's origin, where the thing is placed). `None` for a thing not drawn
/// in its parent's frame, or an entry with no bounds.
pub fn laid_on_drawn_shape(n: &replica::tree::NodeRef<'_>, entry: &Json, p: Vec3) -> Option<Vec3> {
    use import_eden::{F_LINE, F_OUTLINE};
    if n.place().is_some_and(|p| p.position != Vec3::ZERO) {
        return None;
    }
    let bounds = um(entry.get("geometry")?.get("bounds_mm"))?;
    if let Some(line) = n.fields().get(&F_LINE).and_then(drawn) {
        if bounds.x >= 2 * bounds.z {
            return on_line(p, bounds, &line);
        }
        return on_outline(p, bounds, &line);
    }
    on_outline(p, bounds, &n.fields().get(&F_OUTLINE).and_then(drawn)?)
}

/// Point `q` of thing `n` drawn in its parent's frame ([`laid_on_drawn_shape`]) raised by the height of the parent's
/// ground under it, when the parent is a surface the view holds (the open ground): a drawn thing's heights are above
/// the ground, as its shape's are. `None` off that ground.
fn over_ground(view: &View<'_>, n: &replica::tree::NodeRef<'_>, q: Vec3) -> Option<Vec3> {
    let under = on_surface(view, n.parent()?, n.id(), Vec3::new(q.x, 0, q.z))?;
    Some(Vec3::new(q.x, q.y + under.y, q.z))
}

/// Where `who` stands at `at` (µm, `node`'s frame) on surface `node`: at its height there (the open ground's terrain).
/// `None` when `node` is no surface of the view, or `at` is off it.
fn on_surface(view: &View<'_>, node: Id, who: Id, at: Vec3) -> Option<Vec3> {
    let frame = replica::pose::Frame { node, slot: None };
    let placed = view
        .surfaces()
        .get(&node)?
        .place(who, frame, at, replica::pose::Quat::IDENTITY)
        .ok()?;
    Some(placed.pose.position)
}

/// Where a walk to `feet` (on surface `node`) may leave `who`, at its farthest (#8187): sixteen points of the circle it
/// ends in ([`skills::route::AT_GOAL`]), each at the surface's height there. A point off the surface, where no walk
/// ends, is left out.
fn ends_round<'a>(
    view: &'a View<'_>,
    node: Id,
    who: Id,
    feet: Vec3,
) -> impl Iterator<Item = Vec3> + 'a {
    // A quarter of them, in thousandths of the circle's radius, rounded so that none lies outside it.
    const QUARTER: [(i64, i64); 4] = [(1_000, 0), (923, 382), (707, 707), (382, 923)];
    let part = |k: i64| skills::route::AT_GOAL * k / 1000;
    QUARTER
        .into_iter()
        .flat_map(|(u, v)| [(u, v), (-v, u), (-u, -v), (v, -u)])
        .filter_map(move |(u, v)| {
            let at = Vec3::new(feet.x + part(u), feet.y, feet.z + part(v));
            on_surface(view, node, who, at)
        })
}

/// Whether thing `n` is drawn in its parent's frame: placed at its origin, with a line or an outline field, as Eden's
/// land features are ([`laid_on_drawn_shape`], [`nearest_on_drawn_shape`]).
fn drawn_in_parent(n: &replica::tree::NodeRef<'_>) -> bool {
    use import_eden::{F_LINE, F_OUTLINE};
    n.place().is_none_or(|p| p.position == Vec3::ZERO)
        && (n.fields().contains_key(&F_LINE) || n.fields().contains_key(&F_OUTLINE))
}

/// The surface of thing `n` drawn in its parent's frame, from a body whose feet are at `from` in that frame (#8187): how
/// far across x and z it is from the shape ([`nearest_on_drawn_shape`]: 0 inside an outline, else to its nearest edge;
/// to a line, less half the line's width, its width field else its entry's z), and the heights the shape spans there,
/// from the ground under that point up its entry's height. `None` when it has no such shape.
fn drawn_surface(
    view: &View<'_>,
    n: &replica::tree::NodeRef<'_>,
    entry: &Json,
    from: Vec3,
) -> Option<(i64, i64, i64)> {
    use import_eden::{F_LINE, F_LINE_WIDTH};
    let near = nearest_on_drawn_shape(n, [from.x, from.z])?;
    let bounds = um(entry.get("geometry").and_then(|g| g.get("bounds_mm")));
    let half = match n.fields().get(&F_LINE) {
        Some(_) => {
            n.fields()
                .get(&F_LINE_WIDTH)
                .and_then(int_of)
                .map(|w| w * 1000)
                .or(bounds.map(|b| b.z))
                .unwrap_or(0)
                / 2
        }
        None => 0,
    };
    let gap = flat([from.x, from.z], [near.x, near.z])
        .saturating_sub(half)
        .max(0);
    let lo = over_ground(view, n, near).map_or(0, |p| p.y);
    Some((gap, lo, lo + bounds.map_or(0, |b| b.y.max(0))))
}

/// A line's or an outline's points (`[[x, z], ...]` mm) as `[x, z]` µm.
fn drawn(v: &replica::encode::Value) -> Option<Vec<[i64; 2]>> {
    let replica::encode::Value::Array(rows) = v else {
        return None;
    };
    rows.iter()
        .map(|r| match r {
            replica::encode::Value::Array(c) => {
                Some([int_of(c.first()?)? * 1000, int_of(c.get(1)?)? * 1000])
            }
            _ => None,
        })
        .collect()
}

/// The place on thing `n`'s own shape nearest `q` (`[x, z]` µm in its parent's frame), when `n` is drawn in its
/// parent's frame (placed at its origin, with a line or an outline field), as Eden's land features are: the nearest
/// point of its line, or of its outline's edge, or `q` itself when it is inside the outline (#4072). `None` for any
/// other thing.
pub fn nearest_on_drawn_shape(n: &replica::tree::NodeRef<'_>, q: [i64; 2]) -> Option<Vec3> {
    use import_eden::{F_LINE, F_OUTLINE};
    if n.place().is_some_and(|p| p.position != Vec3::ZERO) {
        return None;
    }
    let (points, closed) = match n.fields().get(&F_LINE).and_then(drawn) {
        Some(line) => (line, false),
        None => (n.fields().get(&F_OUTLINE).and_then(drawn)?, true),
    };
    let k = points.len();
    if k == 0 {
        return None;
    }
    if closed && inside(q, &points) {
        return Some(Vec3::new(q[0], 0, q[1]));
    }
    let edges = if closed { k } else { (k - 1).max(1) };
    let near = (0..edges)
        .map(|i| on_segment(q, points[i], points[(i + 1) % k]))
        .min_by_key(|p| flat(q, *p))?;
    Some(Vec3::new(near[0], 0, near[1]))
}

/// The point of segment `a`..`b` nearest `q`, across x and z (µm).
fn on_segment(q: [i64; 2], a: [i64; 2], b: [i64; 2]) -> [i64; 2] {
    let d = [i128::from(b[0] - a[0]), i128::from(b[1] - a[1])];
    let w = [i128::from(q[0] - a[0]), i128::from(q[1] - a[1])];
    let len = d[0] * d[0] + d[1] * d[1];
    if len == 0 {
        return a;
    }
    let t = (d[0] * w[0] + d[1] * w[1]).clamp(0, len);
    [0, 1].map(|k| a[k] + i64::try_from(d[k] * t / len).unwrap_or(0))
}

/// Whether `q` is inside the closed outline `ring` (its corners in order), by the even-odd rule.
fn inside(q: [i64; 2], ring: &[[i64; 2]]) -> bool {
    let mut odd = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a[1] > q[1]) != (b[1] > q[1]) {
            let x = i128::from(a[0])
                + i128::from(b[0] - a[0]) * i128::from(q[1] - a[1]) / i128::from(b[1] - a[1]);
            if i128::from(q[0]) < x {
                odd = !odd;
            }
        }
    }
    odd
}

/// `v` stretched from `from` to `to` (µm).
fn stretch(v: i64, from: i64, to: i64) -> Option<i64> {
    i64::try_from(i128::from(v) * i128::from(to) / i128::from(from.max(1))).ok()
}

/// Point `p` of an entry whose bounds are `bounds` laid on `line` (`[x, z]` µm): its x along the line from the first
/// point to the last, stretched from the bounds' x to the line's length, from the line's middle; its z across it, as
/// it is; its y as it is.
fn on_line(p: Vec3, bounds: Vec3, line: &[[i64; 2]]) -> Option<Vec3> {
    let (a, b) = (line.first()?, line.last()?);
    let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
    let len = flat(*a, *b);
    if len == 0 {
        return None;
    }
    let along = stretch(p.x, bounds.x, len)?;
    let on = |u: i64, w: i64| i64::try_from(i128::from(u) * i128::from(w) / i128::from(len)).ok();
    // The line's way is (dx, dz), and across it (-dz, dx), each over its length.
    Some(Vec3::new(
        (a[0] + b[0]) / 2 + on(along, dx)? - on(p.z, dz)?,
        p.y,
        (a[1] + b[1]) / 2 + on(along, dz)? + on(p.z, dx)?,
    ))
}

/// Point `p` of an entry whose bounds are `bounds` laid on `outline` (`[x, z]` µm): from the middle of the outline's
/// box, each of x and z stretched from the bounds to the box; its y as it is.
fn on_outline(p: Vec3, bounds: Vec3, outline: &[[i64; 2]]) -> Option<Vec3> {
    let lo = [0, 1].map(|k| outline.iter().map(|q| q[k]).min());
    let hi = [0, 1].map(|k| outline.iter().map(|q| q[k]).max());
    let ([Some(x0), Some(z0)], [Some(x1), Some(z1)]) = (lo, hi) else {
        return None;
    };
    Some(Vec3::new(
        (x0 + x1) / 2 + stretch(p.x, bounds.x, x1 - x0)?,
        p.y,
        (z0 + z1) / 2 + stretch(p.z, bounds.z, z1 - z0)?,
    ))
}

/// A whole number of the encoding as an `i64`.
pub(crate) fn int_of(v: &replica::encode::Value) -> Option<i64> {
    match v {
        replica::encode::Value::Uint(u) => i64::try_from(*u).ok(),
        replica::encode::Value::Nint(n) => i64::try_from(*n).ok().map(|n| -n - 1),
        _ => None,
    }
}

impl Geometry for Sight<'_> {
    fn ask(&self, body: Id, q: &Ask) -> Option<Answer> {
        match q {
            Ask::Toward { to, .. } => {
                let me = self.bodies.get(&body)?;
                let waiting = std::cell::Cell::new(false);
                let [x, z] = match &self.split {
                    Some(_) => self.with_view(body, |v| {
                        let step = self.context.get(&body)?.2;
                        let key = self.key(body, step, FormKind::Line)?;
                        let found = self
                            .planning
                            .borrow_mut()
                            .line(key, *me, *to, &self.map)
                            .map(|line| BTreeMap::from([(body, (*to, line))]))
                            .unwrap_or_default();
                        let asked = RefCell::new(Vec::new());
                        let corner = v
                            .corner_planned(
                                me,
                                *to,
                                &sim::walk::town::Plans {
                                    found: &found,
                                    asked: &asked,
                                },
                            )
                            .ok()?;
                        let pending = asked.into_inner();
                        for (sample, goal) in &pending {
                            self.planning.borrow_mut().ask(
                                key,
                                *sample,
                                FormQuery::Line { to: *goal },
                                &self.map,
                            );
                        }
                        // Waiting for the existing planner is not evidence that a physical walk stalled.
                        if !pending.is_empty() {
                            waiting.set(true);
                            return Some([me.pose.position.x, me.pose.position.z]);
                        }
                        Some(corner)
                    })??,
                    None => [to.x, to.z],
                };
                let y = if [x, z] == [to.x, to.z] { to.y } else { 0 };
                let here = [me.pose.position.x, me.pose.position.z];
                // A tick spent waiting for the planner is no tick of walking: the stall watch starts again (C21).
                if !waiting.get() {
                    self.asked
                        .borrow_mut()
                        .insert(body, (sim::walk::node_of(me), here, [x, z], [to.x, to.z]));
                }
                Some(Answer::Point(Vec3::new(x, y, z)))
            }
            // #7261: the bodies near a form's walker, as near its walk asks, so it steers round them, waits or is held
            // as a body's own walk is; before, none, and it walked through them.
            Ask::Near { radius } => {
                let me = self.bodies.get(&body).map(|b| b.pose.position);
                let within = |p: Vec3| {
                    me.is_some_and(|m| {
                        i128::from(p.x - m.x).pow(2) + i128::from(p.z - m.z).pow(2)
                            <= i128::from(*radius).pow(2)
                    })
                };
                Some(Answer::Near(
                    self.near
                        .get(&body)
                        .map(|n| n.iter().filter(|n| within(n.position)).copied().collect())
                        .unwrap_or_default(),
                ))
            }
            Ask::Distance { .. } => None,
        }
    }

    /// #6520: the first ask of a cursor is kept with the body's pose now, for the clock to send to the edit checker's
    /// thread ([`Acts::make_asks`]); the answer, judged at a later tick ([`Acts::tick`]), is handed to the next ask.
    fn plan_makes(&self, body: Id, step: usize, kinds: &[Name]) -> MakePlan {
        if self.split.is_none() {
            return MakePlan::Refused(name("setdown.no-ground"), String::new());
        }
        let Some(&(intent, stage, _)) = self.context.get(&body) else {
            return MakePlan::Pending;
        };
        let key = MakeKey {
            body,
            intent,
            stage,
            step,
        };
        let mut makes = self.makes.borrow_mut();
        if let Some(plan) = makes.ready.remove(&key) {
            makes.asked.remove(&key);
            return plan;
        }
        if makes.asked.contains_key(&key) {
            return MakePlan::Pending;
        }
        let Some(me) = self.bodies.get(&body) else {
            return MakePlan::Refused(name("intent.no-body"), NO_BODY.into());
        };
        makes.asked.insert(
            key,
            MakeAsked {
                pose: me.pose,
                kinds: kinds.to_vec(),
                again: false,
                sent: false,
            },
        );
        MakePlan::Pending
    }

    fn plan_walk(&self, body: Id, step: usize, node: Id, at: Vec3, reach: i64) -> WalkPlan {
        if self.split.is_none() {
            return WalkPlan::Unplanned;
        }
        let Some(key) = self.key(body, step, FormKind::Walk) else {
            return WalkPlan::Pending;
        };
        // A body the world does not hold has no legs to plan: its own reason, never no way there (#7914 review).
        let Some(me) = self.bodies.get(&body) else {
            return WalkPlan::Refused(name("body-unknown"), format!("{body:?} is not a body here"));
        };
        let shape = self.on_shape(body, step, node);
        // A thing argument with a footprint and no drawn shape (#4072): the walk ends within reach of its outline, or
        // on it.
        let foot = shape
            .is_none()
            .then(|| self.footprint_walk(body, step, node, reach))
            .flatten();
        let at = shape.unwrap_or(at);
        let (node, at, ring, reach) = match foot {
            Some((floor, ring, middle, on, near)) => (floor, middle, Some((ring, on)), near),
            None => (node, at, None, reach),
        };
        // A walk to be in an area ends within reach of the area's circle, not of its middle.
        let reach = reach.saturating_add(self.area_radius(body, step).unwrap_or(0));
        // A walk before a sit goes to the seat's own stand point, the one its sit is measured from.
        let sat = matches!(self.sit_walks.get(&body), Some(&(at_step, ..)) if at_step == step);
        let (node, at) = match self.sit_walks.get(&body) {
            Some(&(at_step, floor, stand)) if at_step == step => (floor, stand),
            _ => (node, at),
        };
        let (node, at) = self
            .area_floor(body, step, node, at, reach, shape.is_some())
            .unwrap_or((node, at));
        // A point of a thing placed in or on another thing, or held, is resolved through that host to the floor the
        // host stands on (#8529). An approach's point is left as it is: with no way to it, its move is tried from
        // where the body stands.
        let (node, at) = (!self.approaches.contains(&body))
            .then(|| self.through_host(body, node, at))
            .flatten()
            .unwrap_or((node, at));
        // An approach to a move's point (#3688): a point of a thing on a building with floors (an inner door) is on
        // the building's floor nearest its height, so the walk goes in to it, and once in through a link the runner
        // approaches again from that floor; on the floor the body stands on, it is aimed short of the point, on the
        // body's side. When the body is not before the point (behind the building whose door it is), the point moved
        // toward it may have no place within an arm (#1960): then the walk aims at the point itself, and the search
        // for a place to stand, from the body, finds the body's side.
        // An approach's move acts on the run's own thing: when that is a doorway's door, the walk may end in its
        // doorway (#3688). Whether a body may stand by the aim is the planner's to find (a route search), never the
        // clock's: the walk waits for its answer as any walk does.
        let door = self
            .approaches
            .contains(&body)
            .then(|| self.walks.get(&body).map(|w| w.1))
            .flatten();
        let (node, at, aim) = if self.approaches.contains(&body) {
            let (node, at) = self.floor_of(node, at).unwrap_or((node, at));
            // #8812: up the world's tree, as any other walk's point ([`Sight::host`]): the map's may have the thing it
            // is on where it stood before it was moved. One in a hand is left as it is.
            self.with_view(body, |v| {
                let Host::Floor(floor, p) = self.host(v, node, at)? else {
                    return None;
                };
                let aim = (floor == sim::walk::node_of(me)).then(|| {
                    let short = skills::form_runner::APPROACH_SHORT;
                    skills::form_runner::short_of(p, me.pose.position, short)
                });
                Some((floor, p, aim))
            })
            .flatten()
            .unwrap_or((node, at, None))
        } else {
            (node, at, None)
        };
        let (node, at, aim) = match aim {
            Some(a) => {
                let (node, at, aim) = self.clear_of_swing(body, a, node, at, door);
                (node, at, Some(aim))
            }
            None => (node, at, None),
        };
        let mut planning = self.planning.borrow_mut();
        let query = FormQuery::Walk {
            node,
            at,
            reach,
            door,
            ring: ring.filter(|_| !self.approaches.contains(&body) && !sat),
            aim,
        };
        match planning.ask(key, *me, query, &self.map) {
            Some(FormResult::Walk(walk)) => {
                // A later stage may start in this same call before Sight's context is refreshed: it must request its
                // own answer, even when its step number and target repeat the preceding stage.
                planning.current.remove(&key);
                planning.answers.remove(&key);
                planning.queued.remove(&key);
                match walk {
                    Ok(legs) => WalkPlan::Legs(legs.into_iter().map(|l| (l.to, l.link)).collect()),
                    // The planner's refusal reaches the form by its own name and words (S13d, #7192): no way says
                    // why; a name the profile does not allow (none does today) is no way.
                    Err(r) if r.name == sim::planner::NO_WAY => WalkPlan::NoWay(r.detail),
                    Err(r) => Name::new(r.name).map_or(WalkPlan::NoWay(r.detail.clone()), |n| {
                        WalkPlan::Refused(n, r.detail)
                    }),
                }
            }
            _ => WalkPlan::Pending,
        }
    }

    /// A body where the controller has it; a seated, lying or riding one at its slot's point in the frame of the thing
    /// it is in ([`sim::reach::body_at`], 0.135 E21), so a walk to it goes to its seat, not to the thing's origin. A
    /// thing in a slot its holder gives a point likewise at that point (#4120: a walk to a thing just made into a
    /// bench's slot goes to the slot); any other thing is read from the tree by the host.
    fn read(&self, node: Id) -> Option<Seen> {
        let Some(b) = self.bodies.get(&node) else {
            // #7273: a link taken in turns reads as it reads to a body's own walk (its turns, the walker let in).
            if let Some(seen) = self
                .split
                .as_ref()
                .and_then(|s| s.try_borrow().ok()?.shared.read_link(node))
            {
                return Some(seen);
            }
            let n = self.tree.node(self.tree.handle(node)?)?;
            let slot = slot_at(self.tree, &n)?;
            let at = n.place().map_or(Vec3::ZERO, |p| p.position);
            return Some(Seen {
                id: node,
                kind: n.kind().clone(),
                parent: n.parent(),
                position: at.plus(slot).ok()?,
                fields: n.fields().clone(),
            });
        };
        let mut fields = self.marks.get(&node).cloned().unwrap_or_default();
        if self.carrying.contains(&node) {
            fields.insert(F_CROSSING, replica::encode::Value::Uint(1));
        }
        let within = self.entry_at(b.pose.frame.node);
        let (parent, position) =
            sim::reach::body_at(&b.pose, within.as_deref(), |n, p| Some((n, p)))
                .unwrap_or((sim::index::place_of(b).0, b.pose.position));
        Some(Seen {
            id: node,
            kind: self.kind.clone(),
            parent: Some(parent),
            position,
            fields,
        })
    }

    /// The body's class's reach beyond a standard body's (#6521), µm.
    fn reach_more(&self, body: Id) -> i64 {
        self.builds
            .get(&body)
            .map_or(0, |b| b.size.reach_more_mm() * 1000)
    }

    /// A form's reach ([`within_reach`]) from where the controller has the body now, carried into the zone's frame,
    /// to the node as the tree places it, measured by the node's own entry (#4086).
    fn reach_gap(&self, body: Id, node: Id) -> Option<(i64, i64)> {
        let seen = self.read(body)?;
        let b = carried(self.tree, seen.parent, seen.position)?;
        let n = self.tree.node(self.tree.handle(node)?)?;
        let entry = entry_in(self.kinds, self.tree, &n);
        let entry = entry.as_deref().unwrap_or(&Json::Null);
        // Counted from the body's edge (#6521): a larger body reaches further by its class.
        let more = Geometry::reach_more(self, body);
        let (gap, reach) = reach_measured(entry, b, world_at(self.tree, node)?, more);
        Some((i64::try_from(gap).ok()?, i64::try_from(reach).ok()?))
    }

    /// How far a thing in a closed container that keeps it from `body`'s Soul is would tell where it is (#8799).
    fn reach_told(&self, body: Id, node: Id) -> Option<(i64, i64)> {
        (!hidden_from(self.tree, self.kinds, node, soul_of(self.tree, body)))
            .then(|| self.reach_gap(body, node))
            .flatten()
    }
}

/// The pure reach measures, shared with the run gate's world (0.135 E19).
pub use sim::reach::BELOW_FEET;
use sim::reach::{flat, off_height, um, with_height};

impl Sight<'_> {
    /// Whether floors `a` and `b` share one frame: the same node, or two floors of one building, each placed at the
    /// building's origin (a storey's height is in its rooms' and things' places).
    fn same_frame(&self, a: Id, b: Id) -> bool {
        let at_origin = |id: Id| {
            let n = self.tree.handle(id).and_then(|h| self.tree.node(h))?;
            n.place()
                .is_none_or(|p| p.position == Vec3::ZERO)
                .then(|| n.parent())
                .flatten()
        };
        a == b || at_origin(a).is_some_and(|pa| at_origin(b) == Some(pa))
    }

    /// How far a body standing at `from` on floor `floor` is from thing `target` (C22, #3485): across x and z from
    /// the body's edge (its class's radius from its feet: a hand reaches from the shoulder, not the feet) to the nearer of the thing's point `point` its entry names and its nearest surface, the
    /// box its entry's `geometry.bounds_mm` gives (centred on its place), each turned with the thing and carried onto
    /// that floor ([`View::on_floor`]) or another floor of its building; and in height, how far the point or the box
    /// lies outside the body's reach above and below its feet ([`off_height`]), so a thing on the floor above or
    /// below is out of reach however near across x and z. `None` when its entry gives neither, or the thing is not
    /// over that floor or its building.
    fn to_thing(&self, body: Id, floor: Id, from: Vec3, target: Id, point: &Name) -> Option<i64> {
        self.with_view(body, |view| {
            let n = self.tree.node(self.tree.handle(target)?)?;
            let entry = entry_in(self.kinds, self.tree, &n)?;
            self.to_thing_in(view, body, floor, from, (&n, &entry), point)
        })?
    }

    /// [`Sight::to_thing`] in `view`, the thing and its entry found.
    fn to_thing_in(
        &self,
        view: &View<'_>,
        body: Id,
        floor: Id,
        from: Vec3,
        (n, entry): (&replica::tree::NodeRef<'_>, &Json),
        point: &Name,
    ) -> Option<i64> {
        let build = *self.builds.get(&body)?;
        let target = n.id();
        // A body on one of the thing's own floors (inside a greenhouse, C34 #3599) is in the thing's frame: a floor
        // is placed at its building's origin. Carried up the tree, the point would land on the ground cut out under it.
        let own_floor = self
            .tree
            .handle(floor)
            .and_then(|h| self.tree.node(h))
            .is_some_and(|f| {
                f.parent() == Some(target) && f.place().is_none_or(|p| p.position == Vec3::ZERO)
            });
        let on = |p: Vec3| {
            if own_floor {
                return Some(p);
            }
            self.carry(view, target, p, &|f| self.same_frame(f, floor))
                .map(|(_, p)| p)
                .or_else(|| {
                    // #8563: through the tree's root only to a point in a doorway or stair joined to the body's
                    // floor (a door in the building's wall), never through a shut wall to a thing past it.
                    let q = self.through_root(target, p, floor)?;
                    let (on, at) = self.on_floor(view, target, p)?;
                    view.in_passage_joined(on, at, floor).then_some(q)
                })
        };
        if !drawn_in_parent(n) {
            return sim::reach::to_thing(entry, build, from, point.as_str(), on);
        }
        // A thing drawn over its own shape (a garden bed's area, a river's line, #8187): its named point laid on
        // that shape, as its walks are, its height above the ground under it, as the shape's are; its surface the
        // shape itself ([`drawn_surface`]), not the box its points are laid in, which is the whole of a winding
        // line's or an irregular outline's bounding box.
        let named = um(entry
            .get("points")
            .and_then(|ps| ps.get(point.as_str()))
            .and_then(|p| p.get("at_mm")))
        .and_then(|p| laid_on_drawn_shape(n, entry, p))
        .map(|q| over_ground(view, n, q).unwrap_or(q))
        .and_then(&on);
        let surface = n
            .parent()
            .filter(|&p| !own_floor && self.same_frame(p, floor))
            .and_then(|_| drawn_surface(view, n, entry, from));
        sim::reach::to_named_or_surface(build, from, named, surface)
    }

    /// Point `p` of node `target`'s frame on a floor `keep` keeps, with that floor: the view's floor under it, else,
    /// for a thing of a building with floors (an inner door, #3688), from a body on that building's floor, or a loose
    /// thing the view's tree does not hold (a bench a world placed, #4072), carried from its parent.
    fn carry(
        &self,
        view: &View<'_>,
        target: Id,
        p: Vec3,
        keep: &dyn Fn(Id) -> bool,
    ) -> Option<(Id, Vec3)> {
        if let Some(found) = self.on_floor(view, target, p).filter(|(f, _)| keep(*f)) {
            return Some(found);
        }
        let n = self.tree.node(self.tree.handle(target)?)?;
        let (parent, up) = up_one(self.tree, &n, p)?;
        if let Some(found) = self.on_floor(view, parent, up).filter(|(f, _)| keep(*f)) {
            return Some(found);
        }
        self.floor_of(parent, up).filter(|(f, _)| keep(*f))
    }

    /// Point `at` of node `node`'s frame carried up the tree to the first node the view has a surface for (the open
    /// ground, or a building's floor), each slot's point included ([`up_one`]). #4120: up the world's own tree, which
    /// holds every part committed, not the town's: the town takes only parts that change its ground, so a take, a
    /// thing made into a slot, or a thing set down that walkers do not go round never reach it, and a take right
    /// after one was measured to where the thing had been (or to its holder's origin). The town's tree is read only
    /// for a node the world's does not hold.
    fn on_floor(&self, view: &View<'_>, node: Id, at: Vec3) -> Option<(Id, Vec3)> {
        let surfaces = view.surfaces();
        let (mut on, mut p) = (node, at);
        for _ in 0..64 {
            if surfaces.contains_key(&on) {
                return Some((on, p));
            }
            let Some(n) = self.tree.handle(on).and_then(|h| self.tree.node(h)) else {
                break;
            };
            (on, p) = up_one(self.tree, &n, p)?;
        }
        view.on_floor(node, at).map(|(f, p, _)| (f, p))
    }

    /// Where a walk to point `at` of node `node`'s frame goes when `node` is no floor but a host (#8529): a thing
    /// another thing is placed in or on, or a body that holds one. The point is resolved through the host to the floor
    /// the host stands on:
    /// - up the world's own tree, each slot's point included ([`up_one`]), to the first node the view has a surface
    ///   for. The world's tree, not the town's (#4120): the town's holds only what changes its ground, so a host set
    ///   down since the start, and every body, has no place in it, and the planner found the point on no floor;
    /// - a body on the way up (the holder of the thing, or of what the thing is in) stands where the controller has
    ///   it, not where the tree placed it at its birth: the walk is to where that body stands on its floor
    ///   ([`Sight::body_on_floor`]), within the walk's reach of it as of any point.
    ///
    /// `None` when `node` is itself such a floor or is not in the world's tree (nothing to resolve), or no floor is
    /// found above it (the planner says so, as before).
    fn through_host(&self, body: Id, node: Id, at: Vec3) -> Option<(Id, Vec3)> {
        let found = self.with_view(body, |view| {
            if view.surfaces().contains_key(&node) {
                return None;
            }
            self.host(view, node, at)
        })??;
        match found {
            Host::Floor(floor, p) => Some((floor, p)),
            Host::Holder(holder) => Some(self.body_on_floor(body, self.bodies.get(&holder)?)),
        }
    }

    /// #8812: what point `at` of node `node`'s frame is on, up the world's own tree (each slot's point included,
    /// [`up_one`]): the first floor the view has a surface for, with the point there, or the body that holds it. The one
    /// reader of where an act's walk goes, whatever it walks to; `None` with neither above it.
    fn host(&self, view: &View<'_>, node: Id, at: Vec3) -> Option<Host> {
        let surfaces = view.surfaces();
        let (mut on, mut p) = (node, at);
        for _ in 0..64 {
            if self.bodies.contains_key(&on) {
                return Some(Host::Holder(on));
            }
            if surfaces.contains_key(&on) {
                return Some(Host::Floor(on, p));
            }
            let n = self.tree.node(self.tree.handle(on)?)?;
            (on, p) = up_one(self.tree, &n, p)?;
        }
        None
    }

    /// The entry of the thing `node` is.
    fn entry_at(&self, node: Id) -> Option<std::borrow::Cow<'_, Json>> {
        entry_in(
            self.kinds,
            self.tree,
            &self.tree.node(self.tree.handle(node)?)?,
        )
    }

    /// Where body `b` is on a floor, seen for `body`'s build ([`sim::reach::body_at`], 0.135 E21): a seated, lying or
    /// riding body at its slot's point of the thing it is in, carried onto the floor under it; any other at its pose.
    /// A seat whose entry or floor is not found leaves the pose as it is.
    fn body_on_floor(&self, body: Id, b: &Moved) -> (Id, Vec3) {
        let within = self.entry_at(b.pose.frame.node);
        let found = self.with_view(body, |view| {
            sim::reach::body_at(&b.pose, within.as_deref(), |n, p| {
                self.carry(view, n, p, &|_| true)
            })
        });
        found
            .flatten()
            .unwrap_or((sim::walk::node_of(b), b.pose.position))
    }
}

impl Sight<'_> {
    /// #8563: [`Sight::through_root`] wherever the point lies on the plan: point `p` of node `target`'s frame on
    /// building floor `floor`, when the building's floor nearest its height is `floor`.
    fn root_onto(&self, target: Id, p: Vec3, floor: Id) -> Option<Vec3> {
        let building = self.tree.node(self.tree.handle(floor)?)?.parent()?;
        let p = crate::swing::into_frame(self.tree, target, p, building)?;
        self.floor_of(building, p)
            .filter(|(f, _)| *f == floor)
            .map(|(_, q)| q)
    }

    /// #8563: point `p` of node `target`'s frame on building floor `floor`, in that floor's frame, carried through the
    /// tree's root into the floor's building ([`crate::swing::into_frame`]): when the building's floor nearest the
    /// point's height ([`Sight::floor_of`]) is `floor` and the point is within [`OVER_FLOOR`] of the building's floors
    /// on the plan. A point held anywhere in the tree (a door placed at the world's top, in a building's outer wall) is
    /// found by where it is, not by which node holds it, so a reach and a swing are measured from a body inside as
    /// from one outside. `None` for a floor of no building, another storey, or a point off the building.
    fn through_root(&self, target: Id, p: Vec3, floor: Id) -> Option<Vec3> {
        let building = self.tree.node(self.tree.handle(floor)?)?.parent()?;
        let q = self.root_onto(target, p, floor)?;
        let p = crate::swing::into_frame(self.tree, target, p, building)?;
        let floors: Vec<Id> = self
            .tree
            .children(self.tree.handle(building)?)?
            .iter()
            .filter_map(|&c| self.tree.node(c))
            .filter(|f| plain(f.kind()) == import_eden::FLOOR)
            .map(|f| f.id())
            .collect();
        let [x, _, z] = extent(self.tree, &floors)?;
        let near = |v: i64, [lo, hi]: [i64; 2]| lo - OVER_FLOOR <= v && v <= hi + OVER_FLOOR;
        (near(p.x, x) && near(p.z, z)).then_some(q)
    }

    /// How far a body in slot `slot` of `thing` (numbered from 1 in its entry's order, as the places register them) is
    /// from the thing's point `point`, µm: from the body's edge at the seat to the point across x and z, and in height
    /// how far the point lies outside the body's reach above and below its feet, at the seat's stand point's height
    /// (the floor it took the seat from), both in the thing's own frame, so where the thing is placed and how it is
    /// turned change nothing. A point the entry does not declare is the thing itself, which the body is in: 0.
    fn reach_in_slot(&self, body: Id, thing: Id, slot: u64, point: &Name) -> Option<i64> {
        let build = *self.builds.get(&body)?;
        let n = self.tree.node(self.tree.handle(thing)?)?;
        let entry = entry_in(self.kinds, self.tree, &n)?;
        sim::reach::in_slot(&entry, build, slot, point.as_str())
    }
}

impl Sight<'_> {
    /// #8300: the space the moving parts of `target` would sweep if its fields `sets` (by number) took those values,
    /// in the thing's frame: each part with its wedge, and how high the parts stand (its entry's `geometry.bounds_mm`;
    /// with none, as high as any body). None when no part would turn.
    fn sweeps_of(
        &self,
        target: Id,
        sets: &[(u64, replica::encode::Value)],
    ) -> Option<(
        Vec<(replica::kinds::parts::Part, replica::kinds::parts::Sweep)>,
        i64,
    )> {
        use replica::kinds::parts;
        let n = self.tree.node(self.tree.handle(target)?)?;
        let entry = entry_in(self.kinds, self.tree, &n)?;
        let number = |field: &str| match entry.get("state")?.get(field)?.get("n")? {
            Json::Int(k) => u64::try_from(*k).ok(),
            _ => None,
        };
        let after = |field: &str| {
            let k = number(field)?;
            let (_, v) = sets.iter().find(|(f, _)| *f == k)?;
            parts::held_words(&entry, field, v)
        };
        let found = parts::sweeps(&entry, &parts::held(&entry, n.fields()), &after);
        if found.is_empty() {
            return None;
        }
        let high = match entry
            .get("geometry")
            .and_then(|g| g.get("bounds_mm"))
            .and_then(Json::arr)
            .and_then(|b| b.get(1))
        {
            Some(Json::Int(h)) => i64::try_from(*h).ok().and_then(|h| h.checked_mul(1000)),
            _ => None,
        };
        Some((found, high.unwrap_or(i64::MAX / 4)))
    }

    /// #8300: the sweeps `found` of `target`'s parts ([`Sight::sweeps_of`]) carried onto floor `floor`, seen for
    /// `body`'s build: each wedge on that floor, with the heights it spans there, from the part's foot up `high` µm. A
    /// floor of the thing's own (a building's) is its frame; any other is reached as a reach is ([`Sight::carry`]): the
    /// ground under the thing, or a floor of the building it stands in, from a body on either side of an outer door.
    /// Empty when the thing stands over no part of that floor (another building's).
    fn sweeps_onto(
        &self,
        body: Id,
        target: Id,
        floor: Id,
        (found, high): (
            &[(replica::kinds::parts::Part, replica::kinds::parts::Sweep)],
            i64,
        ),
    ) -> Vec<(replica::kinds::parts::Sweep, [i64; 2])> {
        let own_floor = self
            .tree
            .handle(floor)
            .and_then(|h| self.tree.node(h))
            .is_some_and(|f| {
                f.parent() == Some(target) && f.place().is_none_or(|p| p.position == Vec3::ZERO)
            });
        // #8563: a thing held at the world's top is carried into a building through the tree's root, when its part's
        // pivot lies by the building's floors ([`Sight::through_root`]); the leaf's edge, a part's length past the
        // pivot, goes with it wherever it lies.
        let on = |p: Vec3, by_floors: bool| {
            if own_floor {
                return Some(p);
            }
            self.with_view(body, |view| {
                self.carry(view, target, p, &|f| self.same_frame(f, floor))
            })
            .flatten()
            .map(|(_, q)| q)
            .or_else(|| match by_floors {
                true => self.through_root(target, p, floor),
                false => self.root_onto(target, p, floor),
            })
        };
        found
            .iter()
            .filter_map(|(part, s)| {
                let foot = part.pivot.y;
                let pivot = on(Vec3::new(s.pivot[0], foot, s.pivot[1]), true)?;
                let end = |d: [i64; 2]| {
                    on(Vec3::new(s.pivot[0] + d[0], foot, s.pivot[1] + d[1]), false)
                        .map(|q| [q.x - pivot.x, q.z - pivot.z])
                };
                let carried = replica::kinds::parts::Sweep {
                    pivot: [pivot.x, pivot.z],
                    from: end(s.from)?,
                    to: end(s.to)?,
                    turn_mdeg: s.turn_mdeg,
                };
                Some((carried, [pivot.y, pivot.y.saturating_add(high)]))
            })
            .collect()
    }

    /// #8300: an approach's aim `aim` (on floor `floor`, at the move's point `at`) moved clear of what a part of the
    /// run's thing would sweep, by the body's radius and how near a walk comes to its end ([`skills::route::AT_GOAL`]),
    /// so the body stands outside the swing when the move starts: of the places round the point within a hand's reach
    /// ([`SWING_RINGS_MM`], every [`SWING_STEP_MDEG`]) that are so clear and that the body can stand on and walk to
    /// (#8354), the one nearest the body; with none, the place nearest the aim that is. The walk's floor, its point and
    /// its aim: each place is judged on the floor it lies on ([`sim::walk::View::level_under`]), and a doorway's mouth,
    /// or the door's own doorway, counts as `walk_end`'s mouth search counts it (#8563: by an outer door whose point
    /// lies on the ground in its doorway, every clear place on the ground side is in the swing, and the clear ones lie
    /// on the building's floor, so the walk goes to that floor and the point is carried onto it).
    fn clear_of_swing(
        &self,
        body: Id,
        aim: Vec3,
        floor: Id,
        at: Vec3,
        door: Option<Id>,
    ) -> (Id, Vec3, Vec3) {
        let Some((thing, sets)) = self.swing_sets.get(&body) else {
            return (floor, at, aim);
        };
        let Some(found) = self.sweeps_of(*thing, sets) else {
            return (floor, at, aim);
        };
        let sweeps: Vec<_> = self
            .sweeps_onto(body, *thing, floor, (&found.0, found.1))
            .into_iter()
            .map(|(s, _)| s)
            .collect();
        let clear = self.radius_of(body) + skills::route::AT_GOAL;
        let held = |q: [i64; 2]| sweeps.iter().any(|s| s.holds(q, clear));
        if !held([aim.x, aim.z]) {
            return (floor, at, aim);
        }
        let me = self.bodies.get(&body);
        let from = me.map_or(aim, |b| b.pose.position);
        let mine = me.map(sim::walk::node_of);
        // #8354: a place the body can stand on and walk to from where it stands (one map lookup each, no route
        // search): by a door in a wall, half the ring is past the wall, and some of it in the wall. #8563: on the floor
        // the place lies on, which past an outer door's wall is the building's, not the ground's.
        let stands = |q: [i64; 2]| -> Option<(Id, Vec3)> {
            let Some(me) = me else {
                return Some((floor, Vec3::new(q[0], aim.y, q[1])));
            };
            self.with_view(body, |view| {
                let ground = view.ground();
                let p = crate::swing::into_frame(
                    self.tree,
                    floor,
                    Vec3::new(q[0], aim.y, q[1]),
                    ground,
                )?;
                let (node, p) = view.level_under(me, p)?;
                let p = view.stand_reached_at_door(
                    node,
                    p,
                    (sim::walk::node_of(me), me.pose.position),
                    door,
                )?;
                // The map snaps a place to its own grid: the place it gives is judged clear of the swing again.
                let on = match node == floor {
                    true => p,
                    false => crate::swing::into_frame(self.tree, node, p, floor)?,
                };
                (!held([on.x, on.z])).then_some((node, p))
            })
            .flatten()
        };
        let gap =
            |q: [i64; 2]| (i128::from(q[0] - from.x)).pow(2) + (i128::from(q[1] - from.z)).pow(2);
        let round = SWING_RINGS_MM.iter().flat_map(|r| {
            (0..360_000 / SWING_STEP_MDEG).filter_map(move |k| {
                let v = replica::pose::Quat::from_yaw_mdeg(k * SWING_STEP_MDEG)
                    .ok()?
                    .rotate(Vec3::new(r * 1000, 0, 0))
                    .ok()?;
                Some([at.x + v.x, at.z + v.z])
            })
        });
        let found = round
            .filter(|q| !held(*q))
            .filter_map(|q| Some((q, stands(q)?)))
            .min_by_key(|(q, (node, _))| (Some(*node) != mine, gap(*q)));
        // With no such place, the aim pushed out of every sweep.
        let swept = || {
            let q = sweeps
                .iter()
                .fold([aim.x, aim.z], |q, s| s.clear_of(q, clear));
            (floor, at, Vec3::new(q[0], aim.y, q[1]))
        };
        match found {
            Some((_, (node, p))) if node == floor => (floor, at, p),
            // The walk goes to the place's own floor, the point carried there through the tree's root (a door at the
            // world's top is in no building's subtree).
            Some((_, (node, p))) => crate::swing::into_frame(self.tree, floor, at, node)
                .map_or_else(swept, |at| (node, at, p)),
            None => swept(),
        }
    }

    /// How far a body keeps clear of a part's sweep, µm: its class's radius.
    fn radius_of(&self, body: Id) -> i64 {
        self.builds
            .get(&body)
            .map_or(replica::kinds::sizes::Size::Standard.radius_mm(), |b| {
                b.size.radius_mm()
            })
            * 1000
    }
}

impl Reach for Sight<'_> {
    /// #8300: the point on the part where it is now and once moved, the entry as written posed each way.
    fn touch(
        &self,
        target: Id,
        point: &Name,
        sets: &[(u64, replica::encode::Value)],
    ) -> Option<(Vec3, Vec3)> {
        use replica::kinds::parts;
        let n = self.tree.node(self.tree.handle(target)?)?;
        let entry = entry_as_written(self.kinds, self.tree, &n)?;
        let name = point.as_str().rsplit(':').next()?;
        entry.get("points")?.get(name)?.get("part")?;
        let fields = n.fields();
        let now = parts::held(&entry, fields);
        let number = |field: &str| match entry.get("state")?.get(field)?.get("n")? {
            Json::Int(k) => u64::try_from(*k).ok(),
            _ => None,
        };
        let after = |field: &str| {
            number(field)
                .and_then(|k| sets.iter().find(|(f, _)| *f == k))
                .and_then(|(_, v)| parts::held_words(&entry, field, v))
                .or_else(|| now(field))
        };
        // A part at rest leaves its points where the entry writes them.
        let at = |posed: Option<Json>| {
            let p = posed.unwrap_or_else(|| entry.as_ref().clone());
            let a = p.get("points")?.get(name)?.get("at_mm")?;
            let mm = |i: usize| match a.arr()?.get(i)? {
                Json::Int(v) => i64::try_from(*v).ok()?.checked_mul(1000),
                _ => None,
            };
            Some(Vec3::new(mm(0)?, mm(1)?, mm(2)?))
        };
        Some((
            at(parts::posed(&entry, &now))?,
            at(parts::posed(&entry, &after))?,
        ))
    }

    /// #8300: each body, on whichever floor it stands, whose edge is within the sweep carried onto that floor
    /// ([`Sight::sweeps_onto`]) at a height the parts span, with the place nearest it clear of every part's sweep by its
    /// radius.
    fn in_swing(
        &self,
        _body: Id,
        target: Id,
        sets: &[(u64, replica::encode::Value)],
    ) -> Vec<(Id, [i64; 2])> {
        let Some((found, high)) = self.sweeps_of(target, sets) else {
            return Vec::new();
        };
        // Each body on its own floor, whichever it is: the swing carried onto it, and held there only at the heights
        // the parts span, so a Soul inside an outer door counts as one outside it does, and one a storey up does not.
        let mut onto: BTreeMap<Id, Vec<(replica::kinds::parts::Sweep, [i64; 2])>> = BTreeMap::new();
        let mut out = Vec::new();
        for (id, b) in self.bodies.iter() {
            // Each body seen through its own build's view: the actor may be no body (a timer's world form, #8354).
            let (on, p) = self.body_on_floor(*id, b);
            let sweeps = onto
                .entry(on)
                .or_insert_with(|| self.sweeps_onto(*id, target, on, (&found, high)));
            let (r, tall) = (
                self.radius_of(*id),
                self.builds
                    .get(id)
                    .map_or(sim::slots::STANDARD_BUILD.height_mm, |b| b.height_mm)
                    .saturating_mul(1000),
            );
            let held: Vec<_> = sweeps
                .iter()
                .filter(|(s, [low, top])| {
                    p.y < *top && *low < p.y.saturating_add(tall) && s.holds([p.x, p.z], r)
                })
                .map(|(s, _)| *s)
                .collect();
            if held.is_empty() {
                continue;
            }
            let clear = held.iter().fold([p.x, p.z], |q, s| s.clear_of(q, r));
            out.push((*id, clear));
        }
        out
    }

    /// To another body, from feet to feet, each where it is ([`Sight::body_on_floor`]: a seated one at its seat); to a
    /// thing, from the body's edge to its point or its nearest surface
    /// ([`Sight::to_thing`]), else to its place in the tree; across x and z, and in height beyond the body's reach
    /// above and below its feet ([`off_height`]).
    fn distance(
        &self,
        body: Id,
        _: &Effector,
        _: Option<&Name>,
        target: Id,
        point: &Name,
    ) -> Option<i64> {
        let me = self.bodies.get(&body)?;
        // C23: a move at the body itself, or at the thing argument its run named.
        let target = match point.as_str() {
            AT_SELF => return Some(0),
            AT_ARG => *self.toward.get(&body)?,
            _ => target,
        };
        // A thing in the body's own hand is within its reach (#3715): a held kettle's switch.
        let parent = self
            .tree
            .handle(target)
            .and_then(|h| self.tree.node(h)?.parent());
        if parent == Some(body) {
            return Some(0);
        }
        // A body in a slot of the thing it acts on (a helm and its key, a chess seat and the board) reaches from its
        // seat (0.135 E13): its controller pose is the seat's frame at zero, which measures nothing on any floor.
        if me.pose.support == replica::pose::Support::Slot && me.pose.frame.node == target {
            return self.reach_in_slot(body, target, me.pose.frame.slot?, point);
        }
        // Each body where it is (0.135 E21): a seated one at its slot of the thing it is in, not its slot frame's zero.
        let (floor, a) = self.body_on_floor(body, me);
        if let Some(d) = self.to_thing(body, floor, a, target, point) {
            return Some(d);
        }
        // Heights in the tree's frame: a body's feet on its floor's place, as a thing's place is found.
        let height = |node: Id, y: i64| self.place(node).map(|p| p.y + y);
        let (b, top) = match self.bodies.get(&target) {
            Some(t) => {
                let (on, b) = self.body_on_floor(body, t);
                (b, height(on, b.y))
            }
            None => {
                let b = self.place(target)?;
                (b, Some(b.y))
            }
        };
        let reach = sim::slots::standing_reach(*self.builds.get(&body)?);
        let v = match (height(floor, a.y), top) {
            (Some(feet), Some(y)) => off_height(feet, reach, y, y),
            _ => 0,
        };
        Some(with_height(flat([a.x, a.z], [b.x, b.z]), v))
    }

    /// The thing argument this body's run named, for a move at it ([`AT_ARG`]). The record that names it is seen by
    /// everyone, so a thing in a closed container is not named (#4339): the record keeps the form's own node.
    fn aimed(&self, body: Id, point: &Name) -> Option<Id> {
        if point.as_str() != AT_ARG {
            return None;
        }
        let thing = *self.toward.get(&body)?;
        let mut up = self.tree.node(self.tree.handle(thing)?)?.parent();
        while let Some(p) = up {
            let n = self.tree.node(self.tree.handle(p)?)?;
            if entry_in(self.kinds, self.tree, &n)
                .is_some_and(|e| crate::closed::Closed::closes(&e))
            {
                return None;
            }
            up = n.parent();
        }
        Some(thing)
    }

    /// #5063: a thing is seen from afar when it stands on the body's own floor, found where it is ([`Sight::carry`]),
    /// not by what holds it in the tree (a bench placed by a cottage's door is on the open ground): a body on the open
    /// ground sees what stands on the open ground, one on a building's floor what that floor carries. A thing on
    /// another building's floor, or a storey up or down, is behind a wall. Ground cover's floors (a lawn, a path) are
    /// the open ground's.
    fn seen(&self, body: Id, thing: Id) -> bool {
        let Some(me) = self.bodies.get(&body) else {
            return false;
        };
        let floor = self.body_on_floor(body, me).0;
        if let Some(b) = self.bodies.get(&thing) {
            return self.body_on_floor(body, b).0 == floor;
        }
        self.with_view(body, |v| self.carry(v, thing, Vec3::ZERO, &|_| true))
            .flatten()
            .is_some_and(|(f, _)| f == floor)
    }

    /// #7374: where the point `point` of `target` lies from `body`'s feet on its floor (x and z), the point carried onto
    /// that floor as [`Sight::to_thing`] carries it, and the body's edge (its build's radius, as `to_thing` measures
    /// from): what a move that goes round its contact goes round. None for a body in a slot, or a point its thing's
    /// entry does not declare.
    fn round(&self, body: Id, target: Id, point: &Name) -> Option<([i64; 2], i64)> {
        let me = self.bodies.get(&body)?;
        if me.pose.support == replica::pose::Support::Slot {
            return None;
        }
        let (floor, a) = self.body_on_floor(body, me);
        let n = self.tree.node(self.tree.handle(target)?)?;
        let entry = entry_in(self.kinds, self.tree, &n)?;
        let at = sim::reach::um(
            entry
                .get("points")
                .and_then(|ps| ps.get(point.as_str()))
                .and_then(|p| p.get("at_mm")),
        )?;
        let at = laid_on_drawn_shape(&n, &entry, at).unwrap_or(at);
        let p = self
            .with_view(body, |view| {
                self.carry(view, target, at, &|f| self.same_frame(f, floor))
            })
            .flatten()?
            .1;
        let edge = self.builds.get(&body)?.size.radius_mm() * 1000;
        Some(([p.x - a.x, p.z - a.z], edge))
    }

    /// #8187: where `body` may stand to make a move of reach `reach` at the point `point` its entry declares of
    /// `target` (a thing argument's thing at its origin, when the point stands for one), on the open ground's plan, as
    /// a walk to a point is given: the point laid and carried onto the body's floor as [`Sight::to_thing`] carries it;
    /// the place nearest it ([`View::stand_near`]) within the reach and the body's edge, less how near a walk comes to
    /// its end ([`skills::route::AT_GOAL`]), and at most [`STAND_WITHIN_MOST`], of it; joined on foot to where the
    /// body stands ([`View::stand_reached`]); where a walk to that point of the plan ends on the body's own floor
    /// ([`View::level_under`]), its feet at the terrain's height on the open ground; and kept only when the move's own
    /// measure from there ([`Sight::to_thing`], height and all) is within its reach less
    /// [`skills::route::AT_GOAL`], and within its reach from places all round it the walk may end at, at the ground's
    /// height there ([`ends_round`]). Lookups only: it runs on the clock, so no
    /// walk is searched for. None for a body in a slot (it rises first), a move at a body or at a point the entry does
    /// not declare (a seat's contact), or no such place.
    fn stand_within(&self, body: Id, target: Id, point: &Name, reach: i64) -> Option<[i64; 2]> {
        let me = self.bodies.get(&body)?;
        if me.pose.support == replica::pose::Support::Slot {
            return None;
        }
        let target = match point.as_str() {
            AT_SELF => return None,
            AT_ARG => *self.toward.get(&body)?,
            _ => target,
        };
        if self.bodies.contains_key(&target) {
            return None;
        }
        let (floor, _) = self.body_on_floor(body, me);
        let n = self.tree.node(self.tree.handle(target)?)?;
        let entry = entry_in(self.kinds, self.tree, &n)?;
        // A point its entry declares, or the thing a thing argument names (its origin); none for another contact (a
        // seat's, which its walk goes to).
        let declared = um(entry
            .get("points")
            .and_then(|ps| ps.get(point.as_str()))
            .and_then(|p| p.get("at_mm")));
        let at = match declared {
            Some(at) => at,
            None if point.as_str() == AT_ARG => Vec3::ZERO,
            None => return None,
        };
        let at = laid_on_drawn_shape(&n, &entry, at).unwrap_or(at);
        let edge = self.builds.get(&body)?.size.radius_mm() * 1000;
        let within = (reach + edge - skills::route::AT_GOAL).min(STAND_WITHIN_MOST);
        if within <= 0 {
            return None;
        }
        self.with_view(body, |view| {
            let (on, p) = self.carry(view, target, at, &|f| self.same_frame(f, floor))?;
            // The place nearest the point, and joined on foot to where the body stands (lookups only: no walk is
            // searched for on the clock).
            let near = view.stand_near(on, p, within, None)?;
            let spot = view.stand_reached(on, near, (sim::walk::node_of(me), me.pose.position))?;
            let to_plan = sim::ground::scene::xform_to(
                self.tree,
                self.tree.handle(on)?,
                self.tree.handle(view.ground())?,
            )
            .ok()?;
            let plan = to_plan.point(spot).ok()?;
            // Where a walk to that point of the plan ends (`walk x,z`: the level nearest the body's own,
            // [`View::level_under`]): kept only on the body's own floor, so a place on the storey above is not
            // named to a body below it.
            let (level, landed) = view.level_under(me, plan)?;
            if level != on || on != floor || (landed.y - spot.y).abs() > skills::route::AT_GOAL {
                return None;
            }
            // The open ground's places are a plan at 0; a body there stands on its terrain (#3227).
            let feet = if on == view.ground() {
                on_surface(view, on, body, landed)?
            } else {
                landed
            };
            // Within reach from anywhere the walk may end, as near as it comes to its end: across the ground, and on
            // a slope as much lower or higher as that leaves it.
            let within = |from: Vec3, most: i64| {
                self.to_thing_in(view, body, on, from, (&n, &entry), point)
                    .is_some_and(|gap| gap <= most)
            };
            (within(feet, reach - skills::route::AT_GOAL)
                && ends_round(view, on, body, feet).all(|end| within(end, reach)))
            .then_some([plan.x, plan.z])
        })
        .flatten()
    }

    /// #8530: why [`Sight::stand_within`] named no place, asked only when it named none: the body is in a slot
    /// ([`NoStand::InSlot`]); no place a body may stand lies within the move's reach of the point, carried onto the
    /// body's floor ([`View::stand_near`] finds none: [`NoStand::NoPlace`]); or
    /// one does, and the nearest is not joined on foot to where the body stands ([`View::stand_reached`]:
    /// [`NoStand::NotJoined`]). None for a reach whose search would be empty or past [`STAND_WITHIN_MOST`]. None otherwise (a body, a point the entry does not declare or on another floor, a place that the
    /// stricter checks of `stand_within` turned down): the words say nothing more. Lookups only, as `stand_within`.
    fn no_stand(
        &self,
        body: Id,
        target: Id,
        point: &Name,
        reach: i64,
    ) -> Option<sim::moves::NoStand> {
        use sim::moves::NoStand;
        let me = self.bodies.get(&body)?;
        let target = match point.as_str() {
            AT_SELF => return None,
            AT_ARG => *self.toward.get(&body)?,
            _ => target,
        };
        if self.bodies.contains_key(&target) {
            return None;
        }
        if me.pose.support == replica::pose::Support::Slot {
            return Some(NoStand::InSlot);
        }
        let (floor, _) = self.body_on_floor(body, me);
        let n = self.tree.node(self.tree.handle(target)?)?;
        let entry = entry_in(self.kinds, self.tree, &n)?;
        let declared = um(entry
            .get("points")
            .and_then(|ps| ps.get(point.as_str()))
            .and_then(|p| p.get("at_mm")));
        let at = match declared {
            Some(at) => at,
            None if point.as_str() == AT_ARG => Vec3::ZERO,
            None => return None,
        };
        let at = laid_on_drawn_shape(&n, &entry, at).unwrap_or(at);
        let edge = self.builds.get(&body)?.size.radius_mm() * 1000;
        // A reach too short for any walk's end, or beyond the search's bound: nothing is known of places, so nothing
        // is said (#8530 review).
        let within = reach + edge - skills::route::AT_GOAL;
        if within <= 0 || within > STAND_WITHIN_MOST {
            return None;
        }
        self.with_view(body, |view| {
            // A point on another floor (a storey up) has its places there: not this body's to judge.
            let (on, p) = self.carry(view, target, at, &|f| self.same_frame(f, floor))?;
            let Some(near) = view.stand_near(on, p, within, None) else {
                return Some(NoStand::NoPlace);
            };
            view.stand_reached(on, near, (sim::walk::node_of(me), me.pose.position))
                .is_none()
                .then_some(NoStand::NotJoined)
        })
        .flatten()
    }

    /// P4e R3: the side of `body` the thing its aimed move aims at lies on (the thing [`Reach::aimed`] gives, else
    /// `target`): the body's forward `f` is its facing turning +x on the level (in a slot, the thing's +z, the way
    /// its seat faces), `d` runs from the body to the target,
    /// both on the body's floor (x and z), `cross = f.x * d.z - f.z * d.x`; `cross > 0` is the right, `< 0` the left.
    /// None within about 10° of straight ahead or behind (`cross² * 100 <= 3 * |f|² * |d|²`), for a body in a slot of
    /// a thing that moves (a ride), or with no position for either.
    fn side(&self, body: Id, target: Id, point: &Name) -> Option<sim::moves::Side> {
        let me = self.bodies.get(&body)?;
        if me.pose.support == replica::pose::Support::Slot
            && self
                .entry_at(me.pose.frame.node)
                .is_some_and(|e| e.get("ride").is_some())
        {
            return None;
        }
        let target = self.aimed(body, point).unwrap_or(target);
        // Where a pose of `body` stands on a floor, carried as a seated body's seat is ([`sim::reach::body_at`]).
        let on = |pose: &replica::pose::Pose| {
            let within = self.entry_at(pose.frame.node);
            self.with_view(body, |view| {
                sim::reach::body_at(pose, within.as_deref(), |n, p| {
                    self.carry(view, n, p, &|_| true)
                })
            })
            .flatten()
        };
        let (floor, a) = on(&me.pose)?;
        // A body faces along its +x; one in a slot (seated, lying, or standing at a lectern) faces the way its seat
        // faces, the thing's +z (`sim::slots::PlaceAt::sat_facing`), its pose being the slot's frame.
        let forward = match me.pose.support {
            replica::pose::Support::Slot => Vec3::new(0, 0, 1_000_000),
            _ => Vec3::new(1_000_000, 0, 0),
        };
        let mut ahead = me.pose;
        ahead.position = ahead
            .position
            .plus(me.pose.orientation.rotate(forward).ok()?)
            .ok()?;
        let (_, a2) = on(&ahead)?;
        let b = match self.bodies.get(&target) {
            Some(t) => on(&t.pose).filter(|(g, _)| self.same_frame(*g, floor))?.1,
            None => {
                self.with_view(body, |v| {
                    self.carry(v, target, Vec3::ZERO, &|f| self.same_frame(f, floor))
                })
                .flatten()?
                .1
            }
        };
        let f = [i128::from(a2.x - a.x), i128::from(a2.z - a.z)];
        let d = [i128::from(b.x - a.x), i128::from(b.z - a.z)];
        let cross = f[0] * d[1] - f[1] * d[0];
        let (ff, dd) = (f[0] * f[0] + f[1] * f[1], d[0] * d[0] + d[1] * d[1]);
        if cross.checked_mul(cross)?.checked_mul(100)? <= ff.checked_mul(dd)?.checked_mul(3)? {
            return None;
        }
        Some(if cross > 0 {
            sim::moves::Side::Right
        } else {
            sim::moves::Side::Left
        })
    }
}

pub use sim::reach::{AT_ARG, AT_SELF};

/// Whether `form` of `entry` (as [`targets`] binds it: a move at its thing argument is `at` [`AT_ARG`]) has a move
/// step made toward a thing argument (`"toward": {"arg": ..}`): its body faces that thing as the move begins.
fn moves_toward(entry: &Json, form: &str) -> bool {
    entry
        .get("forms")
        .and_then(|f| f.get(form))
        .and_then(|f| f.get("steps"))
        .and_then(Json::arr)
        .unwrap_or(&[])
        .iter()
        .any(|s| {
            s.get("step").and_then(Json::str) == Some("move")
                && s.get("at").is_none_or(|a| a.str() == Some(AT_ARG))
                && s.get("toward").and_then(|t| t.get("arg")).is_some()
        })
}
use sim::reach::{obj_mut, targets};

/// `kinds` (entries by kind) with each form's `create` kind written as `pinned` names it (`<kind>@<hash>`), where it
/// pins one; any other is left as it is, and its make is refused by name (`name-not-pinned`).
pub(crate) fn pin_made(kinds: Json, pinned: &[Name]) -> Json {
    let pin = |k: &str| {
        pinned
            .iter()
            .find(|n| plain(n) == k)
            .map(|n| n.as_str().to_owned())
    };
    let Json::Obj(entries) = kinds else {
        return kinds;
    };
    Json::Obj(
        entries
            .into_iter()
            .map(|(name, mut entry)| {
                if let Some(Json::Obj(forms)) = obj_mut(&mut entry, "forms") {
                    for (_, f) in forms.iter_mut() {
                        if let Some(Json::Arr(effects)) = obj_mut(f, "effects") {
                            for e in effects.iter_mut() {
                                let made = (e.get("change").and_then(Json::str) == Some("create"))
                                    .then(|| e.get("kind").and_then(Json::str).and_then(pin))
                                    .flatten();
                                if let (Some(p), Json::Obj(o)) = (made, e) {
                                    for (k, v) in o.iter_mut() {
                                        if k == "kind" {
                                            *v = Json::s(&p);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                (name, entry)
            })
            .collect(),
    )
}

/// An intent's whole-number arguments split for `form` of `entry`: those it `takes` as an `int` or a `duration` (a
/// count, a start time) as values, the rest as slot numbers (#3703).
fn numbers(
    entry: &Json,
    form: &str,
    given: &BTreeMap<String, u64>,
) -> (skills::form_runner::Args, BTreeMap<String, u64>) {
    let takes = |k: &str| {
        entry
            .get("forms")
            .and_then(|f| f.get(form))
            .and_then(|f| f.get("takes"))
            .and_then(|t| t.get(k))
            .and_then(|t| t.get("type"))
            .and_then(Json::str)
    };
    let (mut counts, mut slots) = (skills::form_runner::Args::new(), BTreeMap::new());
    for (k, &n) in given {
        match (takes(k), i64::try_from(n)) {
            (Some("count" | "int" | "duration"), Ok(v)) => {
                drop(counts.insert(k.clone(), skills::form_runner::Arg::Int(v)))
            }
            _ => drop(slots.insert(k.clone(), n)),
        }
    }
    (counts, slots)
}

/// A form's arguments, from its intent: things by id (F4), slots of the node by number (C12).
#[derive(Clone, Debug, Default)]
pub struct Args {
    pub things: BTreeMap<String, Id>,
    pub slots: BTreeMap<String, u64>,
    /// Value arguments (C24): a value by name, words by their reference, as a set's `{"arg": a}` reads them (F14).
    pub values: skills::form_runner::Args,
}

/// The bodies as a [`Sight`] sees them: each body as the controller has it, those carried across a link now, and
/// each body's build. Built once for a batch of form starts in which no body moves ([`Acts::hold_sight`], S10).
type Held = (
    Arc<BTreeMap<Id, Moved>>,
    Arc<BTreeSet<Id>>,
    Arc<BTreeMap<Id, Build>>,
);

trait HeldOf {
    fn of(controller: &Controller) -> Held;
}

impl HeldOf for Held {
    fn of(controller: &Controller) -> Held {
        (
            Arc::new(
                controller
                    .ids()
                    .filter_map(|id| controller.body(id).map(|b| (id, *b)))
                    .collect(),
            ),
            Arc::new(
                controller
                    .bodies()
                    .filter(|b| controller.carrying(b.id).is_some())
                    .map(|b| b.id)
                    .collect(),
            ),
            Arc::new(
                controller
                    .ids()
                    .filter_map(|id| controller.build(id).map(|build| (id, build)))
                    .collect(),
            ),
        )
    }
}

/// The forms in progress, and what they reach that the bodies do not hold.
/// #5883 review: the place of the slot `to` (a thing's standing slot of several places) each of its `walkers` (body and run
/// step, by body id) walks to, as `(walker, place)`. A walker keeps the place `aims` gave it while that place is
/// `free`: its walk's route is fixed when the walk begins, so a later join or a leave never moves its aim, and no two
/// walkers are sent to one place. A new walker is given the lowest free place no other walker is given and no other
/// body stands on and that would take it by the hand-in's rule (`skip(place, walker)` says no to the rest, #8492); none
/// when there is no such place (its walk then aims as before at the seat). The same for the same inputs.
pub(crate) fn aim_places(
    aims: &mut BTreeMap<(Id, usize), (Id, u64, u32)>,
    to: (Id, u64),
    walkers: &[(Id, usize)],
    free: &[u32],
    skip: &dyn Fn(u32, Id) -> bool,
) -> Vec<((Id, usize), u32)> {
    let kept = |w: &(Id, usize), aims: &BTreeMap<(Id, usize), (Id, u64, u32)>| {
        aims.get(w)
            .filter(|&&(n, s, k)| (n, s) == to && free.contains(&k))
            .map(|a| a.2)
    };
    let mut given: BTreeSet<u32> = walkers.iter().filter_map(|w| kept(w, aims)).collect();
    let mut out = Vec::new();
    for w in walkers {
        let k = match kept(w, aims) {
            Some(k) => k,
            None => {
                let Some(&k) = free.iter().find(|&&k| !given.contains(&k) && !skip(k, w.0)) else {
                    continue;
                };
                given.insert(k);
                aims.insert(*w, (to.0, to.1, k));
                k
            }
        };
        out.push((*w, k));
    }
    out
}

pub struct Acts {
    /// #8354: the parts the world has turned whose drawn turn is not over, handed to the bodies each tick so a walk
    /// never ends where one is still being drawn.
    turning: crate::swing::Turning,
    /// The world has an off-clock map checker for form effects (#7820).
    pub defer_solids: bool,
    pub forms: Forms,
    /// The world's entries by kind (`souls-entry/1`).
    kinds: Arc<Json>,
    due: DueList,
    mint: Minter,
    moves: Moves,
    library: Vec<Move>,
    /// A controller for a world with no bodies: a form there may only have no steps.
    own: Controller,
    /// Each run's intent.
    runs: BTreeMap<RunId, Id>,
    /// The thing argument each body's run moves at or toward (C23).
    toward: BTreeMap<Id, Id>,
    /// The forms' timers (C24) pending on the due list, by id: each starts its form on its node when it fires.
    timers: BTreeMap<Id, (Id, Name)>,
    /// Each timer's run still going, by the timer's id: the timer and its form, so entries of the run the world
    /// refuses to write are named on its thing ([`Acts::timer_unwritten`]).
    timer_runs: BTreeMap<Id, (Timer, String)>,
    /// Each form a timer started in the last tick, by the timer's id: its run, or its refusal by name (C24). Emptied at
    /// each tick's start (#3991), so it holds one tick's timers however long the world runs; a refusal is also written
    /// to the log as a [`TIMER_REFUSED`] entry on the timer's thing, where Souls and the page read it.
    pub fired: Vec<(Id, R<Asked>)>,
    /// The form's walks watched for progress (C21).
    watch: Watch,
    /// The form walks still bodies were stepped aside for (0.133 N1, A2-3's rule): the body and its run's step, once.
    made_way: BTreeSet<(Id, usize)>,
    /// What blocked each body whose walk ended [`BLOCKED`], until its run's ending is read.
    blocked: BTreeMap<Id, String>,
    /// Those of them whose walk was the run's approach, and the intents whose runs ended so at the last
    /// [`Acts::ended`] with nothing of them written ([`Acts::stopped_short`], #8276).
    approached: BTreeSet<Id>,
    short: BTreeSet<Id>,
    /// The Soul's own walk (its driver) each body's run started beside (#4171): a point or a look while walking. Only
    /// a walk sent after the run leaves it (intents rule 10); the walk it started beside goes on with it.
    beside: BTreeMap<Id, Driver>,
    planning: RefCell<Planning>,
    /// The forms' things made where the body stands, asked and answered (#6520).
    makes: RefCell<Makes>,
    /// #5883 review: the place of a standing slot of several places each walker to it is given ([`aim_places`]), by
    /// the walker and its run's step: the seat (thing, slot) and the place, kept for the whole walk.
    aims: BTreeMap<(Id, usize), (Id, u64, u32)>,
    /// The code hatches' modules this world ships (F8, #3713), loaded and checked once, by their SHA-256 multihash.
    hatches: BTreeMap<Vec<u8>, replica::hatch::Loaded>,
    /// The zone's header, which the forms write a take or a put under: given again to forms read back at a restart.
    zone: replica::effects::Header,
    /// While a batch of starts holds the bodies ([`Acts::hold_sight`]): the snapshot every [`Sight`] of it reads, built
    /// at its first use.
    held: Option<Option<Held>>,
    /// While a batch of starts holds the bodies: the places `here` selectors read ([`Here`]), built at the first one.
    here: Option<Arc<OnceLock<Here>>>,
    /// Each body seated by a form on a seat of another thing, with the links that form made from it (E14b): held
    /// with the seat, so a body that leaves the seat by any act but a form of the tie's own thing ([`Acts::untie`])
    /// leaves them too.
    ties: BTreeMap<Id, Tie>,
    /// Ties a body's later form of another thing put in place of its own while it still held their seat (a dancer
    /// who goes to attend a lecture): each ends as [`Acts::ties`] do when the body leaves that seat.
    displaced: Vec<(Id, Tie)>,
    /// #5774: the bodies the world is lifting out of a standing slot because their Soul is away
    /// ([`Acts::stood_away`]): such a body's standing hold ends its links when it leaves the slot, even by a form of
    /// the tie's own thing.
    away_stood: BTreeSet<Id>,
    /// #7028: each away Soul whose leave the world's write refused ([`Acts::away_leaves`]): since when it has been
    /// away, and how many times.
    away_refused: BTreeMap<Id, (Micros, u32)>,
    /// Whether [`Acts::ties`] was read from the world as it stands (a restart's seated bodies), once.
    tied: bool,
    /// Whether the forms' timers the tree holds were put back on the due list (#3991), once, at the first tick.
    timed: bool,
    /// The world's stocked containers (#4837, [`crate::stock`]): given again to forms read back at a restart.
    stocks: Arc<sim::forms::Stocks>,
    /// Every kind's timed fields' defaults, read from the entries (#6371): a form's `create` sets each on the made
    /// thing at its tick; given again to forms read back at a restart.
    timed_defaults: Arc<sim::timed::Defaults>,
    /// The forms of the world's things whose walk point no body reaches, as the start worked them out (#7365,
    /// [`crate::no_reach`]): such a form is refused by the reason's name before any walk.
    no_reach: Arc<crate::no_reach::NoReach>,
}

/// A form's links from a body that sat it on a seat of another thing (E14b: a lecture's listener on the hall's
/// bench): the form's node, the seat (its thing and slot), the links' types, and whether the body was seen in it.
#[derive(Clone, Debug)]
struct Tie {
    node: Id,
    on: Id,
    slot: u64,
    links: Vec<String>,
    /// #7417: the body's Soul (the body itself without joins): a form's link `from` the Soul ends at it, not at the
    /// body, and is the tie's as much as one from the body.
    soul: Id,
    seated: bool,
    /// #5774: held standing in a standing slot a `reparent` of the actor handed it into (no `sit` or `lie` step).
    stand: bool,
    /// #5774: it left the seat by a form of the tie's own thing (a pool player's `rack` walks it to the table's end),
    /// whose standing hold keeps its links.
    own: bool,
    /// #6608: the fields the thing's own leave by rising sets (a piano's `stop`: `music` back to silent), each its
    /// number and value: written when the body leaves the seat by another act and no holder of its links is left.
    sets: Vec<(u64, replica::encode::Value)>,
    /// #7943: how near the thing its members belong, µm, when every link the form makes is a role whose places are
    /// near the thing in no slot of its own ([`skills::form_runner::role_within`]: a guest about the party table). Such
    /// a member who leaves its seat by another act (it stands to use a thing there) keeps its links while its body
    /// stays that near; farther, they end as E14b ends any other. None: the seat is the place, as before.
    near: Option<i64>,
}

/// What [`Acts::untie`] ends this tick (E14b, #6608).
#[derive(Default)]
pub struct Untied {
    /// Each link to take down, `(node, link)`, those [`Untied::written`] takes down among them.
    pub links: Vec<(Id, Id)>,
    /// Each thing whose holder left by another act than its own leave by rising, with what that leave sets.
    pub leaves: Vec<Leave>,
    /// #7943: those of [`Untied::links`] ended because a member of a near role went beyond its reach: each is told
    /// why at the thing (`souls:activity-ended`, why [`OUT_OF_REACH`]).
    pub out_of_reach: BTreeSet<Id>,
    /// #8297: the world's entries for each thing whose own leave does more than take links down ([`more_than_unlinks`]),
    /// left as that leave would leave it ([`sim::forms::leave_links`]): its links passed on to the next holder and what
    /// it removes from the actor's hands removed. Refused, [`Untied::links`] alone still ends every link.
    pub written: Vec<Effect>,
}

/// #7943: why a near role's link ended when its member went beyond the role's reach of the thing.
pub const OUT_OF_REACH: &str = "souls:out-of-reach";

/// #6608: a thing a holder left by another act than its own leave by rising: `sets` are written at `node` once none of
/// its `links` (their full types) is left there, as its own leave by the last holder leaves it.
pub struct Leave {
    pub node: Id,
    pub links: Vec<String>,
    pub sets: Vec<(u64, replica::encode::Value)>,
}

impl Tie {
    /// What becomes of the tie of `body` this tick: kept (`None`) while the body holds its seat, or a form of the
    /// tie's own thing runs on it, or it never reached the seat and a form still runs on it; else ended, with its
    /// links (`Some(true)`) when the body left a seat it was seen in by any act but a form of the tie's own thing (a
    /// walk, a rise, a form of another thing, an activity's place walk, a carry, a restart's eject), or the world
    /// stood it up because its Soul was away, or the seat was not a standing one. Its links end the tick it leaves.
    /// #7943: `near`, asked only once the body is in neither its seat nor a form of the tie's own thing: whether it
    /// stands within the tie's [`Tie::near`] of its thing in its place, its links still held. A member of a role near
    /// the thing who left its seat is kept then, unless it was stood up because it is away.
    fn settle(
        &mut self,
        body: Id,
        b: &Bodies,
        at: Option<Id>,
        stood_away: bool,
        near: impl FnOnce(&Tie) -> bool,
    ) -> Option<bool> {
        // One of the slot's places (#5774: a pétanque circle holds six).
        if b.slots.holders_in(self.on, self.slot).contains(&body) {
            self.seated = true;
            return None;
        }
        match at {
            // The tie's own thing's form: one that ends the links itself (the lecture's `leave`, the dance floor's
            // `leave_the_dance`) is never written twice; a standing hold it walks off keeps them (#5774).
            Some(node) if node == self.node => {
                self.own |= self.seated;
                return None;
            }
            Some(_) if !self.seated => return None,
            _ => {}
        }
        if self.seated && self.near.is_some() && !stood_away && near(self) {
            return None;
        }
        Some(self.seated && (!self.stand || stood_away || !self.own))
    }
}

/// #7943: whether `body` stands within tie `t`'s reach of its thing in its place ([`crate::parts::placed_near`]), a
/// link of the tie still held there.
fn near(tree: &Tree, body: Id, t: &Tie) -> bool {
    t.near.is_some_and(|r| {
        ends_at(tree, body, t.soul).any(|l| {
            l.other == t.node
                && tree
                    .link(l.link)
                    .is_some_and(|(ty, ..)| t.links.iter().any(|n| n == ty.as_str()))
        }) && crate::parts::placed_near(tree, body, t.node, r)
    })
}

/// Each thing that owns a link `soul` or its body `body` holds, once, in id order.
fn linked_things(tree: &Tree, soul: Id, body: Id) -> Vec<Id> {
    let mut nodes: Vec<Id> = tree
        .links_at(soul)
        .iter()
        .chain(tree.links_at(body).iter())
        .filter(|l| {
            tree.link(l.link)
                .is_some_and(|(_, ends, owner, _)| owning(ends, owner) == l.other)
        })
        .map(|l| l.other)
        .collect();
    nodes.sort();
    nodes.dedup();
    nodes
}

/// The end that owns a link between `ends`.
fn owning(ends: [Id; 2], owner: replica::world_model::End) -> Id {
    match owner {
        replica::world_model::End::First => ends[0],
        replica::world_model::End::Second => ends[1],
    }
}

/// The links of `tree` that `written` takes down, `(node, link)`: the plain unlinks that end them should it be refused.
pub(crate) fn ends_taken(tree: &Tree, written: &[Effect]) -> Vec<(Id, Id)> {
    unlinked(written)
        .into_iter()
        .filter_map(|link| {
            let (_, ends, owner, _) = tree.link(link)?;
            Some((owning(ends, owner), link))
        })
        .collect()
}

/// The links `written` takes down.
pub(crate) fn unlinked(written: &[Effect]) -> BTreeSet<Id> {
    written
        .iter()
        .flat_map(|e| match &e.body {
            Body::Changes(c) => c
                .iter()
                .filter_map(|r| match r.change {
                    replica::effects::Change::Unlink { link } => Some(link),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        })
        .collect()
}

/// #7417: `body`'s Soul by its `souls:body-of` link; a body with none (a world without joins) is its own.
fn soul_of_body(tree: &Tree, body: Id) -> Id {
    tree.links_at(body)
        .iter()
        .find(|e| plain(tree.ty(e)) == "souls:body-of")
        .map_or(body, |e| e.other)
}

/// #7417: the links at `body` and, when it has one of its own, at its Soul `soul`: each end a tie's links may have.
fn ends_at<'t>(
    tree: &'t Tree,
    body: Id,
    soul: Id,
) -> impl Iterator<Item = &'t replica::tree::Entry> + 't {
    let souls = if soul == body {
        &[][..]
    } else {
        tree.links_at(soul)
    };
    tree.links_at(body).iter().chain(souls.iter())
}

/// The tie form `form` of `entry` makes when it starts with arguments `all`: a slot of another thing the actor is
/// seated in (a `sit` or `lie` step's slot, or a `reparent` of the actor into it), the links it makes from the actor,
/// and those the thing's own leave for them takes down from the actor too. `None` when it makes no such link or takes
/// no such seat.
fn tie_of(
    entry: &Json,
    form: &str,
    all: &skills::form_runner::Args,
    node: Id,
    soul: Id,
) -> Option<Tie> {
    let f = entry.get("forms")?.get(form)?;
    fn arg(v: Option<&Json>) -> Option<&str> {
        v.and_then(|v| v.get("arg")).and_then(Json::str)
    }
    let steps = f.get("steps").and_then(Json::arr).unwrap_or(&[]);
    let effects = f.get("effects").and_then(Json::arr).unwrap_or(&[]);
    let sits = || {
        steps
            .iter()
            .filter(|s| matches!(s.get("step").and_then(Json::str), Some("sit" | "lie")))
    };
    let sat = sits().find_map(|s| arg(s.get("slot")));
    // #6608: a seat of the thing's own, named (a piano's `bench`): its number is its place among the entry's slots.
    let own_seat = sat
        .is_none()
        .then(|| sits().find_map(|s| s.get("slot").and_then(Json::str)))
        .flatten()
        .and_then(|n| {
            let i = entry
                .get("slots")
                .and_then(Json::obj)?
                .iter()
                .position(|(m, _)| m == n)?;
            Some((node, u64::try_from(i).ok()? + 1))
        });
    let stand = sat.is_none() && own_seat.is_none();
    let seat_key = sat.or_else(|| {
        effects
            .iter()
            .filter(|e| {
                e.get("change").and_then(Json::str) == Some("reparent")
                    && e.get("what").and_then(Json::str) == Some("actor")
            })
            .find_map(|e| arg(e.get("into")))
    });
    let (on, slot) = match (seat_key, own_seat) {
        (_, Some(at)) => at,
        (Some(seat_key), None) => match all.get(seat_key)? {
            &skills::form_runner::Arg::Slot(on, slot) => (on, slot),
            // #5774: a slot of the form's own thing, named (the lecture's `lectern`, picked from its free slots): its
            // number is its place among the entry's slots, as the pick numbers them. #7417: a seat as much as a standing
            // place (a table's own seat a `sit` takes): before, a sit there made no tie, and its links outlived it.
            skills::form_runner::Arg::Name(n) => {
                let names = entry.get("slots").and_then(Json::obj)?;
                let i = names.iter().position(|(m, _)| m == n)?;
                (node, u64::try_from(i).ok()? + 1)
            }
            _ => return None,
        },
        (None, None) => return None,
    };
    let kind = entry.get("kind").and_then(Json::str)?;
    let mine = |e: &&Json, change: &str| {
        e.get("change").and_then(Json::str) == Some(change)
            && e.get("from").and_then(Json::str) == Some("actor")
    };
    let made: Vec<&str> = effects
        .iter()
        .filter(|e| mine(e, "link"))
        .filter_map(|e| e.get("link").and_then(Json::str))
        .collect();
    // The thing's own leave for one of those links (a form for it that stands the actor `here`: the panel's
    // `step_down`) takes down every link of the actor's it unlinks (the panel's `floor` too): leaving the place by
    // another act ends the same ones.
    let left = entry
        .get("forms")
        .and_then(Json::obj)
        .unwrap_or(&[])
        .iter()
        .filter(|(_, g)| {
            let who = g.get("who").and_then(|w| w.get("link")).and_then(Json::str);
            let effects = g.get("effects").and_then(Json::arr).unwrap_or(&[]);
            who.is_some_and(|w| made.contains(&w))
                && effects.iter().any(|e| {
                    e.get("change").and_then(Json::str) == Some("reparent")
                        && e.get("what").and_then(Json::str) == Some("actor")
                        && e.get("into").and_then(Json::str) == Some("here")
                })
        })
        .flat_map(|(_, g)| g.get("effects").and_then(Json::arr).unwrap_or(&[]))
        .filter(|e| mine(e, "unlink"))
        .filter_map(|e| e.get("link").and_then(Json::str));
    let mut links: Vec<String> = Vec::new();
    for l in made.iter().copied().chain(left) {
        let ty = replica::audience::link_type(kind, l);
        if !links.contains(&ty) {
            links.push(ty);
        }
    }
    let sets = leave_sets(entry, &made);
    // #7943: every link it makes a role whose members belong near the thing: the nearest of their reaches
    let near = made
        .iter()
        .map(|l| skills::form_runner::role_within(entry, l))
        .collect::<Option<Vec<i64>>>()
        .and_then(|r| r.into_iter().min());
    (!made.is_empty()).then_some(Tie {
        node,
        on,
        slot,
        links,
        soul,
        seated: false,
        stand,
        own: false,
        sets,
        near,
    })
}

/// #7028: how many times the world's write of an away member's leave ([`Acts::away_leaves`]) may be refused before it
/// passes nothing on and only takes the member's links down: a turn never stays with one who has gone.
pub const AWAY_TRIES: u32 = 6;

/// The bound effects of `entry`'s own leave for one of the links `held` (their full types) when it does more than take
/// links down: a form whose `who` is one of them, which only takes the actor out (every step a rise, every effect an
/// unlink of the actor's own, its stand `here` or a removal of what it holds of a kind, #8219), and passes a link on
/// (`unlink` with `to: {next: <role>}`, a turn, #6485) or makes such a removal (a table's hand, #8297). A Soul that
/// leaves the thing by another way (a walk off, a rise, going away, a retire) leaves it as that leave would
/// ([`Acts::untie`], [`Acts::away_leaves`], [`Acts::retire_leaves`]). `None` when it has none: a leave that only takes
/// links down is left to each way's own unlinks.
fn more_than_unlinks(
    entry: &Json,
    kind: &str,
    held: &[String],
) -> Option<Vec<skills::form_runner::Effect>> {
    use skills::form_runner::Effect as E;
    entry
        .get("forms")
        .and_then(Json::obj)
        .unwrap_or(&[])
        .iter()
        .find_map(|(form, g)| {
            let who = g
                .get("who")
                .and_then(|w| w.get("link"))
                .and_then(Json::str)?;
            if !held.contains(&replica::audience::link_type(kind, who)) {
                return None;
            }
            let effects = skills::form_runner::bind_effects(entry, form).ok()?;
            let rises = g
                .get("steps")
                .and_then(Json::arr)
                .unwrap_or(&[])
                .iter()
                .all(|s| s.get("step").and_then(Json::str) == Some("rise"));
            let only_out = effects.iter().all(|e| {
                matches!(
                    e,
                    E::Unlink { all: false, .. }
                        | E::Here
                        | E::RemoveHeld { .. }
                        | E::TransferHeld { .. }
                )
            });
            let more = effects.iter().any(|e| {
                matches!(
                    e,
                    E::Unlink { to: Some(_), .. } | E::RemoveHeld { .. } | E::TransferHeld { .. }
                )
            });
            (rises && only_out && more).then_some(effects)
        })
}

/// #6608: the fields the thing's own leave by rising sets, for links `made`: each form for one of them that only rises
/// (every step a rise) and stands the actor `here` (a piano's `stop`, a drum kit's), its `set`s to plain values. Leaving
/// the seat by another act (the body's own rise, a walk off, a form of another thing) leaves the thing as its own
/// leave would, so a played thing falls silent when its player has gone.
fn leave_sets(entry: &Json, made: &[&str]) -> Vec<(u64, replica::encode::Value)> {
    let mut out: Vec<(u64, replica::encode::Value)> = Vec::new();
    for (form, g) in entry.get("forms").and_then(Json::obj).unwrap_or(&[]) {
        let who = g.get("who").and_then(|w| w.get("link")).and_then(Json::str);
        let steps = g.get("steps").and_then(Json::arr).unwrap_or(&[]);
        let effects = g.get("effects").and_then(Json::arr).unwrap_or(&[]);
        let rises = !steps.is_empty()
            && steps
                .iter()
                .all(|s| s.get("step").and_then(Json::str) == Some("rise"));
        let here = effects.iter().any(|e| {
            e.get("change").and_then(Json::str) == Some("reparent")
                && e.get("what").and_then(Json::str) == Some("actor")
                && e.get("into").and_then(Json::str) == Some("here")
        });
        if !(rises && here && who.is_some_and(|w| made.contains(&w))) {
            continue;
        }
        for e in skills::form_runner::bind_effects(entry, form).unwrap_or_default() {
            if let skills::form_runner::Effect::Set { field, to } = e
                && !out.iter().any(|(f, _)| *f == field)
            {
                out.push((field, to));
            }
        }
    }
    out
}

/// Every slot argument form `form` takes, as slot `slot` of `on`: what [`tie_of`] reads a restart's seat by.
fn seat_args(entry: &Json, form: &str, on: Id, slot: u64) -> skills::form_runner::Args {
    entry
        .get("forms")
        .and_then(|f| f.get(form))
        .and_then(|f| f.get("takes"))
        .and_then(Json::obj)
        .unwrap_or(&[])
        .iter()
        .filter(|(_, t)| t.get("type").and_then(Json::str) == Some("slot"))
        .map(|(k, _)| (k.clone(), skills::form_runner::Arg::Slot(on, slot)))
        .collect()
}

/// The sections of an entry read from the entry itself (`sim`'s areas, rides and vehicles, a stocked container's
/// stock), which the kind format does not read ([`replica::kinds::entry::entry_to_kind`]): [`loaded`] leaves them out.
const BESIDE_THE_KIND: [&str; 4] = ["stock", "areas", "ride", "vehicle"];

/// The entries' amounts as F4 reads them (`Forms::kinds`): each entry without its forms and roles, a timed field left
/// out. An activity's roles are not part of its kind (`Structure::from_entries` leaves them out too): kept, the kind
/// loader refused the whole entry, and a form's `set ... by` on a harvest's basket was refused `field-unknown`. The
/// `closed` section is kept: a field it names declares no audience of its own and takes the section's where the entry
/// becomes a kind (`entry_to_kind`, #6968), so a closed container's count loads and its take's fall of the count is
/// bound against it (#6822: refused for its missing audience, it left the container with no amounts).
pub(crate) fn loaded(kinds: &Json) -> replica::kinds::Kinds {
    loaded_and_left_out(kinds).0
}

/// [`loaded`], and each entry left out of it by its name with the loader's refusal, so the world says which it does
/// not know the fields of ([`Acts::pinned`]): left out without a word, the first sign of one was an act refused
/// `field-unknown` (#8267).
fn loaded_and_left_out(kinds: &Json) -> (replica::kinds::Kinds, Vec<(String, String)>) {
    let mut loaded = replica::kinds::Kinds::default();
    let mut left_out = Vec::new();
    for (name, entry) in kinds.obj().unwrap_or(&[]) {
        let mut e = entry.clone();
        if let Json::Obj(o) = &mut e {
            o.retain(|(k, _)| k != "forms" && k != "roles");
            // A timed field (a kettle's heat) is not an amount, and the kind format cannot hold its default yet:
            // left out, so the entry's amounts load (#3715).
            if let Some((_, Json::Obj(state))) = o.iter_mut().find(|(k, _)| k == "state") {
                state.retain(|(_, f)| f.get("type").and_then(Json::str) != Some("timed"));
                // Nor a schedule (a stall's open times), which no form reads as an amount (#6369).
                state.retain(|(_, f)| f.get("type").and_then(Json::str) != Some("schedule"));
            }
            // Nor the sections read from the entry itself, beside the kind, which the kind format does not read: a
            // stock (#6369), the areas a Soul stands, sits or lies in, a ride's and a vehicle's (#8267). Without them the
            // entry loads, so a stocked container's take, or a meadow's pick, has its count bound against its fields;
            // with one the loader refused the whole entry and each change of a count was refused `field-unknown`.
            o.retain(|(k, _)| !BESIDE_THE_KIND.contains(&k.as_str()));
        }
        let refused = loaded.refused().len();
        match replica::kinds::entry::entry_to_kind(&e.to_json()) {
            Ok(text) => {
                loaded.load(&[(name.as_str(), text.as_str())]);
            }
            Err(why) => left_out.push((name.clone(), why)),
        }
        for why in &loaded.refused()[refused..] {
            left_out.push((name.clone(), why.to_string()));
        }
    }
    (loaded, left_out)
}

/// The refusal of a thing argument the caller left out whose selector finds nothing (#3914): `form-rules` names the
/// same end `none_selected`.
pub const NONE_SELECTED: &str = "thing.none-selected";

/// What a thing argument's selector found none of, and the next step, in words (#8185): the selector's own kind or
/// kinds by their ids (`kind`, one or a list; none is any thing) and its set (`in`), as `letter: no eden:letter in
/// hand or within 20 m; next: take one, or stand within 20 m of one`. A `here` set over kinds whose entries in
/// `kinds` offer no take (a sink) is said without the hand and the take. One measured from the thing itself
/// (`anchor: this`, a cord's board) says which of the two to bring to the other. `far`: the words of an act refused
/// `out-of-reach` before the selector is told (a far act never shows what a hiding place holds). A `has` field is said
/// as `that holds <field>`. A place of another thing (`of: free_slots`, #8745) is said as the things it is sought on,
/// `with a place free to you`. `unfit`: the thing to put there when places were found that do not take it, and whether
/// others that do are taken; the words then say which of the two it is.
fn sought(key: &str, select: &Json, kinds: &Json, far: bool, unfit: Option<(Id, bool)>) -> String {
    let ids: Vec<&str> = match select.get("kind") {
        None => Vec::new(),
        Some(Json::Arr(l)) => l.iter().filter_map(Json::str).collect(),
        Some(k) => k.str().into_iter().collect(),
    };
    // A kind whose entry has a form that puts the thing itself in the actor's hand.
    let takes = |k: &str| {
        kinds
            .get(k)
            .and_then(|e| e.get("forms"))
            .and_then(Json::obj)
            .is_some_and(|f| {
                f.iter().any(|(_, f)| {
                    f.get("effects").and_then(Json::arr).is_some_and(|l| {
                        l.iter().any(|e| {
                            e.get("change").and_then(Json::str) == Some("reparent")
                                && e.get("what").and_then(Json::str) == Some("this")
                                && e.get("into").and_then(Json::str) == Some("actor_hand")
                        })
                    })
                })
            })
    };
    let any = ids.is_empty();
    let (one, some) = if any {
        ("something", "something")
    } else {
        ("one", "one")
    };
    let m = HERE_REACH_MM / 1000;
    let a_place = select.get("of").and_then(Json::str) == Some("free_slots");
    let of_this = select.get("anchor").and_then(Json::str) == Some("this");
    let empty = match unfit {
        Some(_) => "empty a place that takes it",
        None => "empty a place on one",
    };
    let (place, mut next) = match select.get("in").and_then(Json::str) {
        Some("here") if a_place && of_this => (
            format!("within {m} m of it"),
            format!("{empty}, or bring one with a free place within {m} m of it"),
        ),
        Some("here") if a_place => (
            format!("within {m} m"),
            format!("{empty}, or stand within {m} m of one with a free place"),
        ),
        Some("parent") if a_place => (
            "beside it".to_owned(),
            format!("{empty}, or put one with a free place beside it"),
        ),
        Some("held") => ("in hand".to_owned(), format!("take {one} first")),
        // Measured from the thing acted on, not the body: one of the two is brought to the other, never walked to.
        Some("here") if of_this => (
            format!("within {m} m of it"),
            if any || ids.iter().any(|k| takes(k)) {
                format!("bring {one} within {m} m of it")
            } else {
                format!("bring it within {m} m of one")
            },
        ),
        Some("here") if any || ids.iter().any(|k| takes(k)) => (
            format!("in hand or within {m} m"),
            format!("take {one}, or stand within {m} m of {some}"),
        ),
        Some("here") => (
            format!("within {m} m"),
            format!("stand within {m} m of one"),
        ),
        Some("this") => ("in it".to_owned(), format!("put {one} in it first")),
        Some("parent") => ("beside it".to_owned(), format!("put {one} beside it first")),
        _ => ("near".to_owned(), format!("bring {one} near")),
    };
    // `has` (#8585): the field the thing must have, as `into: nothing that holds water in hand or within 20 m`.
    let mut holds = select
        .get("has")
        .and_then(Json::str)
        .map_or_else(String::new, |f| format!(" that holds {f}"));
    match unfit.map(|(t, taken)| (replica::world_model::show(t), taken)) {
        _ if !a_place => {}
        None => holds.push_str(" with a place free to you"),
        Some((t, true)) => holds.push_str(&format!(" with a place free to you that takes {t}")),
        Some((t, false)) => {
            holds.push_str(&format!(" with a place open to you that takes {t}"));
            next = "put it somewhere else, or ask with a thing one of them takes".to_owned();
        }
    }
    let what = ids.join(" or ");
    match (far, any) {
        (false, true) => format!("{key}: nothing{holds} {place}; next: {next}"),
        (false, false) => format!("{key}: no {what}{holds} {place}; next: {next}"),
        (true, true) => format!(
            "{key}: any thing{holds} {place} is told only within reach; next: walk to it, then ask again"
        ),
        (true, false) => format!(
            "{key}: {what}{holds} {place} is told only within reach; next: walk to it, then ask again"
        ),
    }
}

/// How far from the anchor a thing `here` may be, mm: today's reach for a thing a form uses nearby (a tap for a
/// kettle, `TAP_REACH` in today's tea).
pub const HERE_REACH_MM: i64 = 20_000;

/// Every node with a place in the zone's frame, by square cell of [`HERE_REACH_MM`] across x and z, with that place:
/// the set a `here` selector reads ([`ranked_things`]). A thing within the reach of an anchor lies in the anchor's
/// cell or one of its eight neighbours, so a selector reads those nine cells, not every node of the tree (an even load
/// at 1,000 Souls spent up to 0.7 s of a tick reading every node's place, once per form start, #5202's follow-up).
/// Built from the tree as it stands at the first `here` selector of a batch of starts and kept for the batch
/// ([`Acts::hold_sight`]): a start reads the tree and never changes it, and between the batch's starts the world
/// writes only entries that change no node. Cells are a [`BTreeMap`], read by key only; the ranked list is sorted by a
/// total order, so the order a cell keeps its nodes in reaches nothing.
pub(crate) struct Here {
    cells: BTreeMap<(i64, i64), Vec<(replica::tree::Handle, Vec3)>>,
}

impl Here {
    /// The places of every node of `tree` that has one, by cell.
    pub(crate) fn of(tree: &Tree) -> Self {
        let mut cells: BTreeMap<(i64, i64), Vec<_>> = BTreeMap::new();
        let mut stack = vec![tree.root()];
        while let Some(h) = stack.pop() {
            stack.extend(tree.children(h).unwrap_or(&[]));
            if let Some(p) = tree.node(h).and_then(|n| world_at(tree, n.id())) {
                cells.entry(Self::cell(p)).or_default().push((h, p));
            }
        }
        Self { cells }
    }

    fn cell(p: Vec3) -> (i64, i64) {
        let side = HERE_REACH_MM * 1_000;
        (p.x.div_euclid(side), p.z.div_euclid(side))
    }

    /// Every node in the cell of `at` and its eight neighbours, with its place: a superset of those within
    /// [`HERE_REACH_MM`] of `at` across x and z.
    fn near(&self, at: Vec3) -> impl Iterator<Item = &(replica::tree::Handle, Vec3)> {
        let (x, z) = Self::cell(at);
        (-1..=1)
            .flat_map(move |i| (-1..=1).map(move |j| Some((x.checked_add(i)?, z.checked_add(j)?))))
            .flatten()
            .filter_map(|c| self.cells.get(&c))
            .flatten()
    }
}

/// How near a body stands to a thing to be within a form's reach of it, mm, beyond the thing's own half size.
const NEAR_MM: i64 = 1_500;

/// A node's place in the zone's frame, µm: its position from its slot's point ([`slot_at`]), carried up the tree
/// through each parent's place, turns included.
pub(crate) fn world_at(tree: &Tree, node: Id) -> Option<Vec3> {
    let n = tree.node(tree.handle(node)?)?;
    let at = n.place().map_or(Vec3::ZERO, |p| p.position);
    let at = match slot_at(tree, &n) {
        Some(s) => at.plus(s).ok()?,
        None => at,
    };
    carried(tree, n.parent(), at)
}

/// A position in node `frame`'s frame carried into the zone's: through each node's place up the tree, turns included,
/// and the point of each slot a node stands in ([`slot_at`]) (a seated body's controller pose is in its seat's frame).
fn carried(tree: &Tree, frame: Option<Id>, local: Vec3) -> Option<Vec3> {
    let mut at = local;
    let mut up = frame;
    for _ in 0..64 {
        let Some(p) = up else { return Some(at) };
        let pn = tree.node(tree.handle(p)?)?;
        if let Some(pp) = pn.place() {
            at = pp.orientation.rotate(at).ok()?.plus(pp.position).ok()?;
        }
        if let Some(s) = slot_at(tree, &pn) {
            at = at.plus(s).ok()?;
        }
        up = pn.parent();
    }
    None
}

/// The point, in its parent's frame, of the slot node `n` stands in (`F_SLOTS`, as [`xform_to`] carries it): a thing
/// in a slot stands from its slot's point, and a thing a form makes or puts into one stands at its zero (#4120).
/// `None` outside a slot, or in one its parent gives no point (a hand).
fn slot_at(tree: &Tree, n: &replica::tree::NodeRef<'_>) -> Option<Vec3> {
    sim::ground::scene::slot_point(tree, tree.handle(n.parent()?)?, n.slot()?)
}

/// Point `p` of node `n`'s frame in its parent's frame, with the parent: turned and moved by its place, from its
/// slot's point ([`slot_at`]).
fn up_one(tree: &Tree, n: &replica::tree::NodeRef<'_>, p: Vec3) -> Option<(Id, Vec3)> {
    let place = n.place()?;
    let at = place
        .orientation
        .rotate(p)
        .ok()?
        .plus(place.position)
        .ok()?;
    let at = match slot_at(tree, n) {
        Some(s) => at.plus(s).ok()?,
        None => at,
    };
    Some((n.parent()?, at))
}

/// Whether `body` stands within a form's reach of `node`: within its half size (its entry's bounds), [`NEAR_MM`] and
/// `more` (µm, how much further than a standard body it reaches, #6521), across x and z, in the zone's frame
/// (`body_at` when the body is not a node of the tree).
pub(crate) fn within_reach(
    tree: &Tree,
    entry: &Json,
    body: Id,
    body_at: Option<Vec3>,
    node: Id,
    more: i64,
) -> bool {
    let (Some(b), Some(n)) = (world_at(tree, body).or(body_at), world_at(tree, node)) else {
        return false;
    };
    reach_between(entry, b, n, more)
}

/// How far a form's reach goes beyond a thing's edge, µm: [`NEAR_MM`] and `more`, how much further than a standard
/// body this one reaches (#6521). A set-down's reach is this one too (#8798).
pub(crate) fn reach_um(more: i64) -> i64 {
    NEAR_MM * 1_000 + more.max(0)
}

/// Whether a body at `b` is within a form's reach of a thing of entry `entry` at `n` (both in the zone's frame): its
/// half size and [`NEAR_MM`], and `more` (µm, how much further than a standard body it reaches), across x and z.
fn reach_between(entry: &Json, b: Vec3, n: Vec3, more: i64) -> bool {
    let (gap, reach) = reach_measured(entry, b, n, more);
    gap <= reach
}

/// What [`reach_between`] compares, µm: how far across x and z `b` is from `n`, rounded up, and the reach.
fn reach_measured(entry: &Json, b: Vec3, n: Vec3, more: i64) -> (i128, i128) {
    let half = entry
        .get("geometry")
        .and_then(|g| g.get("bounds_mm"))
        .and_then(Json::arr)
        .map_or(0, |b| {
            [b.first(), b.get(2)]
                .into_iter()
                .flatten()
                .filter_map(|v| match v {
                    Json::Int(n) => i64::try_from(*n).ok(),
                    _ => None,
                })
                .max()
                .unwrap_or(0)
                / 2
        });
    let reach = i128::from(half * 1_000) + i128::from(reach_um(more));
    let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
    let square = d(b.x, n.x) + d(b.z, n.z);
    let down = square.isqrt();
    (down + i128::from(down * down < square), reach)
}

/// Why a thing a form puts into a place is too far from where it is put, in the move check's words (#8744, as #8530):
/// the gap measured and the reach it was compared with (µm), and the next step. The body puts it there from its stand
/// point: `stand` says where that is when the body can walk there now, or why not.
fn too_far_to_put(
    key: &str,
    thing: Id,
    (gap, reach): (i128, i128),
    stand: Result<[i64; 2], Option<sim::moves::NoStand>>,
) -> String {
    use sim::moves::NoStand;
    let next = match stand {
        Ok([x, z]) => format!(
            "; next: bring it nearer, then stand at ({}, {}) mm and ask again",
            x / 1000,
            z / 1000
        ),
        Err(Some(NoStand::InSlot)) => "; next: rise, bring it nearer, then ask again".to_owned(),
        Err(Some(NoStand::NoPlace)) => "; no place a body may stand is there".to_owned(),
        Err(Some(NoStand::NotJoined)) => {
            "; where it is put is not joined on foot to where the body stands".to_owned()
        }
        Err(None) => "; next: bring it nearer, then ask again".to_owned(),
    };
    format!(
        "{key}: {} mm to {} from where it is put, reach {} mm{next}",
        (gap + 999) / 1000,
        replica::world_model::show(thing),
        reach / 1000
    )
}

/// [`too_far_to_put`] for a place on another thing, `on`, the first the act's selector ranks, none being near enough
/// to `thing` (#8799).
fn place_too_far(key: &str, thing: Id, on: Id, (gap, reach): (i128, i128)) -> String {
    let show = replica::world_model::show;
    let reach = reach / 1000;
    format!(
        "{key}: {} mm to {} from where a body puts things on {}, reach {reach} mm; next: bring the two nearer, until \
         that is {reach} mm or less, then ask again",
        (gap + 999) / 1000,
        show(thing),
        show(on)
    )
}

/// Whether `thing` is in the hand of a body other than `body`.
fn in_anothers_hand(tree: &Tree, bodies: Option<&Bodies>, thing: Id, body: Id) -> bool {
    let at = tree.handle(thing).and_then(|h| tree.node(h)).and_then(|n| {
        Some(replica::pose::Frame {
            node: n.parent()?,
            slot: n.slot(),
        })
    });
    bodies.zip(at).is_some_and(|(b, at)| {
        sim::slots::hands::holder_other_than(&b.runner.controller, at, body).is_some()
    })
}

/// [`too_far_to_put`] for a thing in another body's hand, which the asker cannot bring nearer (#8744). The holder is not
/// named: the asker may not perceive them.
fn held_too_far_to_put(key: &str, thing: Id) -> String {
    format!(
        "{key}: somebody holds {}, too far from where it is put; next: wait until they put it down, or name another, \
         then ask again",
        replica::world_model::show(thing)
    )
}

/// Binds a `thing` argument the caller left out by its `select` (E2's closed list, the entry format's `select`;
/// `form-rules`' `selectThing` reads it the same way, #3914). `Ok(Some(thing))` binds it, `Ok(None)` finds nothing
/// that qualifies, and `Err(())` is a selector this does not read (the argument stays missing).
///
/// - **The set** (`in`): `this` the children of the act's node; `here` every thing within [`HERE_REACH_MM`] of the
///   anchor across x and z, what the body holds included, in the same building or on the same ground as the act's
///   node when both say (#3715: the kettle fills at the nearest sink in its own building), and never one inside a
///   closed container, nor what the body or the act's node stands in, nor a named place or room (#7395); `parent`
///   those of the act's node's parent; `held` what the body holds (#7638). Never the act's node, the actor's body, a
///   body (a node linked `souls:body-of`) or a node of a private audience; with `kind`, only things of that kind or
///   entry, or of one of a list of them; with `has`, only things whose entry declares a state field of that name (#8585).
/// - **The order**: by squared distance in the zone's frame (x, y and z) from the `anchor` (`me` the body, `this`
///   the act's node), `nearest` first or `furthest` first, ties by id; a thing with no place goes after every placed
///   one, by id.
/// - **The rank**: 1, 2, ... or `last`. Too few is nothing.
pub(crate) fn select_thing(
    tree: &Tree,
    kinds: &Json,
    near: &OnceLock<Here>,
    select: &Json,
    node: Id,
    body: Id,
    body_at: Option<Vec3>,
) -> Result<Option<Id>, ()> {
    if select.get("of").and_then(Json::str) != Some("things") {
        return Err(());
    }
    let (ranked, rank) = ranked_things(tree, kinds, near, select, node, body, body_at)?;
    Ok(match rank {
        Some(r) => ranked.get(r - 1).map(|(_, id)| *id),
        None => ranked.last().map(|(_, id)| *id),
    })
}

/// Things in a selector's order, each with its squared distance from the anchor (none for a thing with no place).
type Ranked = Vec<(Option<i128>, Id)>;

/// [`select_thing`]'s set in its order, each with its squared distance from the anchor (none for a thing with no
/// place), and the selector's rank (`None` for `last`). Reads `in`, `anchor`, `order`, `rank`, `kind` and `has`, whatever
/// `of` says: a seat of another thing (E14b) is chosen from the same set in the same order. A `here` set is read from
/// `near` ([`Here`]), built from `tree` at its first use.
fn ranked_things(
    tree: &Tree,
    kinds: &Json,
    near: &OnceLock<Here>,
    select: &Json,
    node: Id,
    body: Id,
    body_at: Option<Vec3>,
) -> Result<(Ranked, Option<usize>), ()> {
    let parent = |id: Id| tree.node(tree.handle(id)?)?.parent();
    let here = select.get("in").and_then(Json::str) == Some("here");
    let sets: Vec<Id> = match select.get("in").and_then(Json::str) {
        Some("this") => vec![node],
        // Every node of the tree, narrowed below by reach, building and closed containers.
        Some("here") => Vec::new(),
        Some("parent") => parent(node).into_iter().collect(),
        // What the body holds (#7638): the things in its hands, its children.
        Some("held") => vec![body],
        _ => return Err(()),
    };
    let anchor = match select.get("anchor").and_then(Json::str) {
        Some("me") => world_at(tree, body).or(body_at),
        Some("this") => world_at(tree, node),
        _ => return Err(()),
    };
    let furthest = match select.get("order").and_then(Json::str) {
        Some("nearest") => false,
        Some("furthest") => true,
        _ => return Err(()),
    };
    let rank = match select.get("rank") {
        Some(Json::Int(n)) if *n >= 1 => Some(usize::try_from(*n).map_err(|_| ())?),
        Some(Json::Str(l)) if l == "last" => None,
        _ => return Err(()),
    };
    // `kind`: one kind, or any of a list (#7638).
    let wanted: Option<Vec<&str>> = match select.get("kind") {
        None => None,
        Some(Json::Arr(l)) => Some(l.iter().filter_map(Json::str).collect()),
        Some(k) => Some(k.str().into_iter().collect()),
    };
    // `has`: only a thing whose entry declares a state field of that name (#8585: a pour into a thing that holds water).
    // The declaration alone is enough here: a node's fields are numbered by its entry's declaration, so it can hold no
    // named field its entry does not declare (the rules, given plain named fields, also accept a stated value).
    let field: Option<&str> = match select.get("has") {
        None => None,
        Some(f) => Some(f.str().ok_or(())?),
    };
    let is_body = |id: Id| {
        tree.links_at(id)
            .iter()
            .any(|e| plain(tree.ty(e)) == "souls:body-of")
    };
    let d2 = |a: Vec3, p: Vec3| {
        let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
        d(a.x, p.x) + d(a.y, p.y) + d(a.z, p.z)
    };
    let reach = i128::from(HERE_REACH_MM * 1_000) * i128::from(HERE_REACH_MM * 1_000);
    let xz = |a: Vec3, p: Vec3| {
        let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
        d(a.x, p.x) + d(a.z, p.z)
    };
    // Here: only the nodes with a place within the reach of the anchor, from the cells around it; none with no anchor.
    // The reach test below drops every other node, so the set is the same as from every node of the tree.
    let handles: Vec<replica::tree::Handle> = if here {
        anchor.map_or_else(Vec::new, |a| {
            near.get_or_init(|| Here::of(tree))
                .near(a)
                .filter(|(_, p)| xz(a, *p) <= reach)
                .map(|(h, _)| *h)
                .collect()
        })
    } else {
        sets.iter()
            .filter_map(|s| tree.children(tree.handle(*s)?))
            .flatten()
            .copied()
            .collect()
    };
    // Here: never what the body or the act's node stands in (#7395: the root and the ground, at 0 mm from a body born at
    // the ground's origin, were its nearest things), nor a named place or room (an outline or a line: it stands at its
    // parent's origin, not where it is).
    let mut holders = BTreeSet::new();
    if here {
        // the floor each stands on (its frame: a thing whose slot holds the act's node is no frame and stays) and
        // every node above that frame, to the root
        for from in [body, node] {
            let Ok((frame, _)) = replica::select::standing(tree, from) else {
                continue;
            };
            let mut up = Some(frame);
            for _ in 0..64 {
                let Some(p) = up else { break };
                holders.insert(p);
                up = parent(p);
            }
        }
    }
    let a_thing = |n: &replica::tree::NodeRef<'_>| {
        !here || (!holders.contains(&n.id()) && replica::arrival::middle(n.fields()).is_none())
    };
    // Here: the same building or ground as the act's node, when both say; never inside a closed container.
    let frame = replica::select::standing(tree, node).ok().map(|f| f.0);
    let same_place = |id: Id| match (frame, replica::select::standing(tree, id)) {
        (Some(f), Ok((g, _))) => f == g,
        _ => true,
    };
    let closed_above = |id: Id| {
        let mut up = parent(id);
        for _ in 0..64 {
            let Some(p) = up else { return false };
            let Some(pn) = tree.node(tree.handle(p).unwrap_or_else(|| tree.root())) else {
                return false;
            };
            if p != node
                && kinds
                    .get(plain(pn.kind()))
                    .and_then(|e| e.get("closed"))
                    .is_some()
            {
                return true;
            }
            up = pn.parent();
        }
        true
    };
    let of_kind = |n: &replica::tree::NodeRef<'_>| {
        wanted.as_ref().is_none_or(|ks| {
            ks.iter()
                .any(|k| plain(n.kind()) == *k || entry_of(n).split('@').next() == Some(*k))
        })
    };
    let has_field = |n: &replica::tree::NodeRef<'_>| {
        field.is_none_or(|f| {
            entry_in(kinds, tree, n)
                .is_some_and(|e| e.get("state").and_then(|s| s.get(f)).is_some())
        })
    };
    // Every test is pure, so their order changes only the work. The reach is asked before the frame and container
    // walks (an even load at 1,000 Souls held the clock for seconds walking every node's frame, many form starts a
    // tick, #5202).
    let mut ranked: Vec<(Option<i128>, Id)> = handles
        .into_iter()
        .filter_map(|h| tree.node(h))
        .filter(|n| n.id() != node && n.id() != body)
        .filter(|n| n.audience() == replica::world_model::Audience::Everyone)
        .filter(|n| of_kind(n) && a_thing(n))
        .filter_map(|n| {
            let p = world_at(tree, n.id());
            if here && anchor.zip(p).is_none_or(|(a, p)| xz(a, p) > reach) {
                return None;
            }
            Some((n, p))
        })
        // After the reach: an entry lookup per candidate costs only for those near the anchor (#5202).
        .filter(|(n, _)| has_field(n))
        .filter(|(n, _)| !is_body(n.id()))
        .filter(|(n, _)| !here || (same_place(n.id()) && !closed_above(n.id())))
        .map(|(n, p)| (anchor.zip(p).map(|(a, p)| d2(a, p)), n.id()))
        .collect();
    ranked.sort_by(|(da, a), (db, b)| {
        let by = match (da, db) {
            (Some(x), Some(y)) if furthest => y.cmp(x),
            (Some(x), Some(y)) => x.cmp(y),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        };
        by.then(a.cmp(b))
    });
    Ok((ranked, rank))
}

/// Why slot `slot` of `on`, which argument `key` names, is not the act's to take, by the names `Forms::other_slots`
/// gives at commit (E14): `slot-of-a-body`, `object.private` (another Soul's, #3700), `slot-unknown` (neither its
/// entry declares it nor the world holds it as a seat). `None` when it may be.
fn other_refused(
    tree: &Tree,
    kinds: &Json,
    b: &Bodies,
    body: Id,
    key: &str,
    on: Id,
    slot: u64,
) -> Option<Refusal> {
    let body_of = |id: Id| {
        tree.links_at(id)
            .iter()
            .find(|e| plain(tree.ty(e)) == "souls:body-of")
            .map(|e| e.other)
    };
    if b.runner.controller.body(on).is_some() || body_of(on).is_some() {
        return Some(refusal("slot-of-a-body", key));
    }
    let soul = body_of(body).unwrap_or(body);
    // #8745: a thing's place in a closed container the Soul may not see in is answered as no place at all, before
    // anything of the thing is said. A place the world holds for a body is that container's own matter, as before.
    if b.slots.place_in(on, slot).is_none() && kept_from(tree, kinds, on, soul) {
        return Some(refusal("slot-unknown", format!("{key}: slot {slot}")));
    }
    if let Some(words) = replica::who_may::private_to(tree, on, soul) {
        return Some(refusal(
            "object.private",
            format!("{key}: who may: {words}"),
        ));
    }
    if b.slots.place_in(on, slot).is_none() && slot_name(tree, kinds, on, slot).is_none() {
        return Some(refusal("slot-unknown", format!("{key}: slot {slot}")));
    }
    None
}

/// Whether the places of `thing` are inside a closed container that keeps them from `soul`
/// ([`crate::closed::Closed::keeps_places_from`]).
fn kept_from(tree: &Tree, kinds: &Json, thing: Id, soul: Id) -> bool {
    crate::closed::Closed::of(kinds.obj().unwrap_or(&[])).keeps_places_from(tree, thing, soul)
}

/// Whether `id` is itself in a closed container that keeps it from `soul` (#8799): how far it is, and where one stands at
/// it, is never told to that Soul. A closed container in the open is no such thing, only what it holds.
fn hidden_from(tree: &Tree, kinds: &Json, id: Id, soul: Id) -> bool {
    tree.handle(id)
        .and_then(|h| tree.node(h)?.parent())
        .is_some_and(|up| kept_from(tree, kinds, up, soul))
}

/// The name of slot `slot` (1, 2, ... in its entry's order) of `thing`, by its entry.
fn slot_name(tree: &Tree, kinds: &Json, thing: Id, slot: u64) -> Option<String> {
    let n = tree.node(tree.handle(thing)?)?;
    let entry = entry_in(kinds, tree, &n)?;
    let names = entry.get("slots").and_then(Json::obj)?;
    let i = usize::try_from(slot).ok()?.checked_sub(1)?;
    names.get(i).map(|(name, _)| name.clone())
}

/// A free seat [`other_seat`] may choose: its thing's squared distance from the anchor, the thing, the slot, and the
/// slot's stand point's squared distance from the body across x and z.
type Open = (Option<i128>, Id, u64, Option<i128>);

/// A body's seat the caller left out that the form selects from the free slots `in` its node's `parent` or `here`
/// (E14b: a lecture's attendee on a bench of its hall): the things [`ranked_things`] ranks by the select's anchor,
/// order, rank and `kind`, those with a free seat only, and that thing's free slot whose stand point is nearest the
/// body (C19's pick). Two open that rank the same, on different things equally far from the anchor, go to the one
/// nearer the body; equally near both, the choice is not the world's: refused `arg-ambiguous`, naming the argument.
/// None free is refused by name, as on the act's own thing. `None` for a select of the node's own slots (`in`:
/// `this`, or none), which [`Acts::start`]'s own pick takes.
#[allow(clippy::too_many_arguments)]
fn other_seat(
    tree: &Tree,
    kinds: &Json,
    near: &OnceLock<Here>,
    b: &Bodies,
    select: &Json,
    node: Id,
    body: Id,
    key: &str,
) -> Option<R<(Id, u64)>> {
    if !matches!(
        select.get("in").and_then(Json::str),
        Some("parent" | "here")
    ) {
        return None;
    }
    let c = &b.runner.controller;
    let me = c.body(body).map(|m| m.pose.position);
    let body_at = c
        .body(body)
        .and_then(|m| carried(tree, Some(m.pose.frame.node), m.pose.position));
    let Ok((ranked, rank)) = ranked_things(tree, kinds, near, select, node, body, body_at) else {
        return Some(Err(refusal("arg-malformed", key)));
    };
    let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
    // Never a thing private to someone else (#3700): the body's Soul, or the body with none, as `private_to` asks.
    let soul = soul_of(tree, body);
    // Each thing with a free seat, in the selector's order: its anchor distance, the seat, and the seat's stand
    // point's squared distance from the body across x and z.
    let open: Vec<Open> = ranked
        .into_iter()
        .filter(|(_, t)| replica::who_may::private_to(tree, *t, soul).is_none())
        .filter_map(|(far, t)| {
            let s = b.slots.free(c, body, t)?;
            let near = b
                .slots
                .place_in(t, s)
                .and_then(|p| p.stand().ok())
                .zip(me)
                .map(|(p, m)| d(p.x, m.x) + d(p.z, m.z));
            Some((far, t, s, near))
        })
        .collect();
    let at = match rank {
        Some(r) => r.checked_sub(1).filter(|i| *i < open.len()),
        None => open.len().checked_sub(1),
    };
    let Some(at) = at else {
        return Some(Err(none_free_refusal(key)));
    };
    Some(nearest_even(&open, at, key))
}

/// The place of `open` (in a selector's order) at `at`, or, of those whose things are equally far from the anchor,
/// the one whose stand point is nearest the body; equally near too, the choice is not the world's: refused
/// `arg-ambiguous`, naming argument `key`.
fn nearest_even(open: &[Open], at: usize, key: &str) -> R<(Id, u64)> {
    let far = open[at].0;
    let mut even: Vec<&Open> = open
        .iter()
        .filter(|s| far.is_some() && s.0 == far)
        .collect();
    if even.len() < 2 {
        return Ok((open[at].1, open[at].2));
    }
    even.sort_by_key(|s| s.3.unwrap_or(i128::MAX));
    if even[0].3 == even[1].3 {
        return Err(refusal("arg-ambiguous", key));
    }
    Ok((even[0].1, even[0].2))
}

/// A thing's place the caller left out that the form selects from the free slots of another thing (`in` its node's
/// `parent` or `here`, [`selects_other_slot`], #8745): of the things [`ranked_things`] ranks, none private to someone
/// else, carried by a body or inside a closed container that keeps it from the Soul, the first with a free place
/// ([`free_place_of`]) that does not refuse the thing put there (`refuses`); two that rank the same are settled as seats
/// are ([`nearest_even`]). When none has one, why ([`NoPlace`], of the things it may tell of); a select this does not
/// read is refused `arg-malformed`. Whether it is still free is asked again as the put is written, as for a place the
/// caller names; whether it takes the thing, only for a thing with solids.
#[allow(clippy::too_many_arguments)]
fn other_place(
    tree: &Tree,
    kinds: &Json,
    near: &OnceLock<Here>,
    take: &Json,
    node: Id,
    body: Id,
    body_at: Option<Vec3>,
    is_body: &dyn Fn(Id) -> bool,
    refuses: &dyn Fn(Id, u64) -> bool,
    key: &str,
) -> R<Result<(Id, u64), NoPlace>> {
    let malformed = || refusal("arg-malformed", key);
    let select = take.get("select").ok_or_else(malformed)?;
    let (ranked, _) =
        ranked_things(tree, kinds, near, select, node, body, body_at).map_err(|()| malformed())?;
    let soul = soul_of(tree, body);
    let anchor = slot_anchor(tree, take, node, body_at);
    let closed = crate::closed::Closed::of(kinds.obj().unwrap_or(&[]));
    // A carried thing offers no place until it is set down, as for a seat (#8726).
    let carried_by_a_body = |t: Id| {
        let up = |id: &Id| tree.node(tree.handle(*id)?)?.parent();
        std::iter::successors(Some(t), up).any(|id| {
            is_body(id)
                || tree
                    .links_at(id)
                    .iter()
                    .any(|e| plain(tree.ty(e)) == "souls:body-of")
        })
    };
    let mut open: Vec<Open> = Vec::new();
    let mut no = NoPlace::default();
    for (far, t) in ranked {
        // Only those that rank the same as the first with a free place are read after it.
        if open.first().is_some_and(|o| o.0.is_none() || o.0 != far) {
            break;
        }
        if replica::who_may::private_to(tree, t, soul).is_some()
            || carried_by_a_body(t)
            || closed.keeps_places_from(tree, t, soul)
        {
            continue;
        }
        let Some(entry) = tree
            .handle(t)
            .and_then(|h| tree.node(h))
            .and_then(|n| entry_in(kinds, tree, &n))
        else {
            continue;
        };
        let name = match free_place_of(tree, t, &entry, take, anchor, &|s| refuses(t, s)) {
            Ok(name) => name,
            Err(why) => {
                no.taken |= why.taken;
                no.unfit |= why.unfit;
                continue;
            }
        };
        let names = entry.get("slots").and_then(Json::obj).unwrap_or(&[]);
        let Some(i) = names.iter().position(|(n, _)| *n == name) else {
            continue;
        };
        let near = place_stand(&entry, &name)
            .and_then(|p| carried_mm(tree, t, p))
            .zip(body_at)
            .map(|(p, m)| {
                let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
                d(p.x, m.x) + d(p.z, m.z)
            });
        open.push((far, t, i as u64 + 1, near));
    }
    if open.is_empty() {
        return Ok(Err(no));
    }
    nearest_even(&open, 0, key).map(Ok)
}

/// Who a body acts for: its Soul, or the body itself with none.
fn soul_of(tree: &Tree, body: Id) -> Id {
    tree.links_at(body)
        .iter()
        .find(|e| plain(tree.ty(e)) == "souls:body-of")
        .map_or(body, |e| e.other)
}

/// The moves a form's step may name: every move content declares, and the body's own (C23, [`crate::moves`]).
pub fn library() -> R<Vec<Move>> {
    crate::moves::library()
}

/// The driver of `body`'s walk under way (a gateway walk, the runner's), if it is walking.
fn walk_driver(b: &Bodies, body: Id) -> Option<Driver> {
    b.runner
        .runs
        .iter()
        .find(|r| r.body == body)
        .map(|r| r.driver)
}

/// The name of a node's Soul Actions entry ([`import_eden::entry_name`]): the entry it names, else its kind's.
fn entry_of<'a>(n: &'a replica::tree::NodeRef<'_>) -> &'a str {
    import_eden::entry_name(n.kind().as_str(), n.fields())
}

/// #8567: the `grip` points of each thing a form's bound `effects` put or take, read from its kind's entry
/// ([`entry_in`]), µm in its own frame, scaled as the thing is (`import_eden::F_SCALE`, parts per million): a hand
/// holds what it puts or takes by them (`sim::slots::hand_places::Grips`).
fn held_grips(
    kinds: &Json,
    tree: &Tree,
    effects: &[skills::form_runner::Effect],
) -> BTreeMap<Id, Vec<Vec3>> {
    use skills::form_runner::{Effect as Fx, Of};
    effects
        .iter()
        .filter_map(|e| match e {
            Fx::Put {
                what: Of::Node(t), ..
            }
            | Fx::Take { what: Of::Node(t) } => Some(*t),
            _ => None,
        })
        .filter_map(|t| {
            let n = tree.node(tree.handle(t)?)?;
            let entry = entry_in(kinds, tree, &n)?;
            let ppm = match n.fields().get(&import_eden::F_SCALE) {
                Some(replica::encode::Value::Uint(u)) => i64::try_from(*u).unwrap_or(1_000_000),
                _ => 1_000_000,
            };
            let scaled = |v: i64| i64::try_from(i128::from(v) * i128::from(ppm) / 1_000_000).ok();
            let grips = sim::slots::hand_places::grips_of(&entry)
                .into_iter()
                .filter_map(|g| Some(Vec3::new(scaled(g.x)?, scaled(g.y)?, scaled(g.z)?)))
                .collect();
            Some((t, grips))
        })
        .collect()
}

/// A node's entry: the world's entry for its kind (or the entry it names), else the record of a creator's kind the
/// world defines, read by the one loader (`replica::kinds::defined`, #3697), so a creator's forms run as content's do.
pub(crate) fn entry_in<'a>(
    kinds: &'a Json,
    tree: &Tree,
    n: &replica::tree::NodeRef<'_>,
) -> Option<std::borrow::Cow<'a, Json>> {
    let entry = entry_as_written(kinds, tree, n)?;
    // #8300: a point on a moving part is where the part has carried it (a door's handle on its open leaf).
    let fields = n.fields();
    let posed = replica::kinds::parts::posed(&entry, &replica::kinds::parts::held(&entry, fields));
    Some(posed.map_or(entry, std::borrow::Cow::Owned))
}

/// A node's entry as its kind writes it: its points where they are with every moving part at rest ([`entry_in`] poses
/// them).
fn entry_as_written<'a>(
    kinds: &'a Json,
    tree: &Tree,
    n: &replica::tree::NodeRef<'_>,
) -> Option<std::borrow::Cow<'a, Json>> {
    kinds
        .get(entry_of(n))
        .map(std::borrow::Cow::Borrowed)
        .or_else(|| {
            replica::kinds::defined::entry_named(tree, n.kind().as_str())
                .map(std::borrow::Cow::Owned)
        })
}

/// #8300: how far from a move's point the places an approach clear of a swing may stand, mm: within a hand's reach of
/// it from a body's edge (a move's usual reach, 600 mm, and a standard body's radius, 280 mm).
const SWING_RINGS_MM: [i64; 3] = [500, 650, 800];
/// #8300: the turn between two such places on a ring, millidegrees.
const SWING_STEP_MDEG: i64 = 15_000;

/// The plain name (`namespace:name`) of a node's kind.
fn plain(kind: &Name) -> &str {
    let k = kind.as_str();
    k.split_once('@').map_or(k, |(p, _)| p)
}

/// The declared nearest-free seat form (#3573): `sit` (or `lie`: a bed's, a hammock's) taking one slot of this thing's
/// free slots nearest me, walked to and then sat or lain in. Its slot is bound by the form runner's pick (#3802); this
/// only recognises the shape, so a bare fixture sit or lie is routed through the form's own approach.
fn fixture_seat<'a>(entry: &'a Json, form: &str) -> Option<&'a str> {
    if !matches!(form, "sit" | "lie") {
        return None;
    }
    let f = entry.get("forms")?.get(form)?;
    let [(arg, take)] = f.get("takes")?.obj()? else {
        return None;
    };
    let select = take.get("select")?;
    if take.get("type")?.str()? != "slot"
        || select.obj()?.len() != 5
        || select.get("of")?.str()? != "free_slots"
        || select.get("in")?.str()? != "this"
        || select.get("anchor")?.str()? != "me"
        || select.get("order")?.str()? != "nearest"
        || !matches!(select.get("rank"), Some(Json::Int(1)))
    {
        return None;
    }
    let [walk, sit] = f.get("steps")?.arr()? else {
        return None;
    };
    (walk.get("step")?.str()? == "walk_to"
        && walk.get("point")?.get("arg")?.str()? == arg
        && sit.get("step")?.str()? == "sit"
        && sit.get("slot")?.get("arg")?.str()? == arg)
        .then_some(arg.as_str())
}

impl Acts {
    /// Whether slot `slot` of `thing` is not `body`'s to pick now, as a form's own pick skips it: held, or another run
    /// on its way to it (#4575), or its cabin away from its stop (N14). A sit by kind binds by it (#3178).
    pub(crate) fn seat_reserved(
        &self,
        b: &Bodies,
        thing: Id,
        slot: u64,
        body: Id,
        now: Micros,
    ) -> bool {
        self.forms.seat_taken(&b.slots, thing, slot, body) || !b.slots.at_own_stop(thing, slot, now)
    }

    /// The things of `tree` that offer `form` by the entry each goes by and `may` allows (not a body, not another's
    /// private thing), nearest the point `from` (in the root's frame) first, ties by id, each with its kind and its
    /// distance squared, µm²: where a bare act word goes (#7290). One pass over the tree, each entry read once.
    pub(crate) fn offering(
        &self,
        tree: &Tree,
        form: &str,
        from: Vec3,
        may: &dyn Fn(Id) -> bool,
    ) -> Vec<(i128, Id, String)> {
        let root = tree.root();
        let mut offers: BTreeMap<(String, String), bool> = BTreeMap::new();
        let mut out = Vec::new();
        let mut stack = vec![root];
        while let Some(h) = stack.pop() {
            stack.extend(tree.children(h).unwrap_or(&[]).iter().copied());
            let Some(n) = tree.node(h) else { continue };
            let key = (entry_of(&n).to_owned(), n.kind().as_str().to_owned());
            let offered = match offers.get(&key) {
                Some(o) => *o,
                None => {
                    let o = entry_in(&self.kinds, tree, &n)
                        .is_some_and(|e| e.get("forms").and_then(|f| f.get(form)).is_some());
                    offers.insert(key, o);
                    o
                }
            };
            if !offered || !may(n.id()) {
                continue;
            }
            let Some(at) = xform_to(tree, h, root)
                .ok()
                .and_then(|x| x.point(Vec3::new(0, 0, 0)).ok())
            else {
                continue;
            };
            let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
            let gap = d(at.x, from.x) + d(at.y, from.y) + d(at.z, from.z);
            out.push((gap, n.id(), plain(n.kind()).to_owned()));
        }
        out.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
        out
    }

    /// A bare fixture sit or lie uses its actual entry's approach (a lie in a bed walks to it first, as its sleep does);
    /// explicit arguments and selectors keep their path.
    pub(crate) fn fixture_sit(&self, tree: &Tree, intent: &WireIntent) -> bool {
        let form = match intent.verb.as_str().split_once(':') {
            Some((ns, f @ ("sit" | "lie"))) if ns != "souls" => f,
            _ => return false,
        };
        if intent.parameters.contains_key(&1) {
            return false;
        }
        let Some(Target::Node(node)) = &intent.target else {
            return false;
        };
        // By the entry the node goes by (#3980): a thing that borrows `eden:chair` (field 27) sits as a chair does.
        tree.handle(*node)
            .and_then(|h| tree.node(h))
            .and_then(|n| entry_in(&self.kinds, tree, &n))
            .is_some_and(|entry| fixture_seat(&entry, form).is_some())
    }

    /// The set-down form `form` of `node` asks when its put names a place, not a slot (#7246,
    /// [`crate::setdown::of_form`]): the thing, the word and the anchor, read from `args`. `None` for any other form.
    pub(crate) fn set_down_of(
        &self,
        tree: &Tree,
        node: Id,
        form: &str,
        args: &Args,
    ) -> Option<Result<crate::setdown::PutDown, &'static str>> {
        let n = tree.node(tree.handle(node)?)?;
        let entry = entry_in(&self.kinds, tree, &n)?;
        let f = entry.get("forms").and_then(|f| f.get(form))?;
        crate::setdown::of_form(f, &args.things, &args.values)
    }
}

impl Acts {
    /// No forms yet, over the world's entries by kind and the moves' library ([`library`]), in the zone `header`
    /// names, minting ids of `scope`: F4's amounts read the entries' fields (`Forms::kinds`), and a take or a put writes under the zone.
    pub fn new(
        kinds: Json,
        library: Vec<Move>,
        header: replica::effects::Header,
        scope: Scope,
    ) -> Acts {
        // A form's `create` names its kind plainly; the world makes it as the header pins it (#3703).
        let kinds = Arc::new(pin_made(kinds, &header.kinds));
        Acts::pinned(kinds, library, header, scope)
    }

    /// [`Acts::new`] over entries already pinned by `header` ([`pin_made`]), kept shared (M13, #5512).
    pub fn pinned(kinds: Arc<Json>, library: Vec<Move>, header: Header, scope: Scope) -> Acts {
        let mut forms = Forms::new();
        let (known, left_out) = loaded_and_left_out(&kinds);
        for (name, why) in left_out {
            eprintln!(
                "worldd: entry {name} is left out of the kinds acts read their fields from: {why}"
            );
        }
        forms.kinds(&known);
        forms.zone(header.clone());
        let timed_defaults = Arc::new(sim::timed::defaults_of(&kinds));
        forms.timed(Arc::clone(&timed_defaults));
        Acts {
            turning: Default::default(),
            defer_solids: false,
            forms,
            kinds,
            due: DueList::new(),
            mint: Minter::new(scope),
            moves: Moves::new(),
            library,
            own: Controller::new(),
            runs: BTreeMap::new(),
            toward: BTreeMap::new(),
            timers: BTreeMap::new(),
            fired: Vec::new(),
            timer_runs: BTreeMap::new(),
            watch: Watch::new(),
            made_way: BTreeSet::new(),
            beside: BTreeMap::new(),
            blocked: BTreeMap::new(),
            approached: BTreeSet::new(),
            short: BTreeSet::new(),
            planning: RefCell::new(Planning::default()),
            makes: RefCell::new(Makes::default()),
            aims: BTreeMap::new(),
            hatches: BTreeMap::new(),
            zone: header,
            held: None,
            here: None,
            ties: BTreeMap::new(),
            displaced: Vec::new(),
            away_stood: BTreeSet::new(),
            away_refused: BTreeMap::new(),
            tied: false,
            timed: false,
            stocks: Arc::default(),
            timed_defaults,
            no_reach: Arc::default(),
        }
    }

    /// The ties of the world as it stands, read once at the first tick (a restart's seated bodies, K18c): each body
    /// seated in a seat of another thing that a link from it to a node holds, where that node's entry has a form that
    /// sits the actor on a slot argument and makes that link from it. A tie a form made since is kept.
    fn tie_from_state(&mut self, tree: &Tree, b: &Bodies) {
        self.near_from_state(tree, b);
        for (body, on, _) in b.slots.seated() {
            if self.ties.contains_key(&body) {
                continue;
            }
            let Some(slot) = b.slots.held_place(body).map(|p| p.place.slot) else {
                continue;
            };
            let soul = soul_of_body(tree, body);
            for l in ends_at(tree, body, soul) {
                let Some((ty, ..)) = tree.link(l.link) else {
                    continue;
                };
                let node = l.other;
                let Some(n) = tree.handle(node).and_then(|h| tree.node(h)) else {
                    continue;
                };
                let Some(entry) = entry_in(&self.kinds, tree, &n) else {
                    continue;
                };
                // Each form's tie that holds the body here with this link: whether one is a standing hold, and
                // what the thing's own leave by rising sets (#6608).
                let held: Vec<Tie> = entry
                    .get("forms")
                    .and_then(Json::obj)
                    .unwrap_or(&[])
                    .iter()
                    .filter_map(|(form, _)| {
                        let all = seat_args(&entry, form, on, slot);
                        tie_of(&entry, form, &all, node, soul)
                            .filter(|t| t.links.iter().any(|x| x == ty.as_str()))
                    })
                    .collect();
                let stand = held.iter().any(|t| t.stand);
                // A seat of the form's own thing (a sleeper in its tent, a pianist at its bench) is a tie as another
                // thing's is (#6608), never one it stands up from when away ([`Acts::stands_when_away`]).
                let Some((sets, near)) = held.into_iter().map(|t| (t.sets, t.near)).next() else {
                    continue;
                };
                let t = self.ties.entry(body).or_insert(Tie {
                    node,
                    on,
                    slot,
                    links: Vec::new(),
                    soul,
                    seated: true,
                    stand,
                    own: false,
                    sets,
                    near,
                });
                if t.node == node && !t.links.iter().any(|x| x == ty.as_str()) {
                    t.links.push(ty.as_str().to_owned());
                }
            }
        }
    }

    /// #7943: the ties of members of a near role who stood off their seat before a restart ([`Tie::near`]): each body
    /// in no seat that holds a link to a thing whose entry names that link a role seated near the thing (a posture). Its seat is not
    /// known (none holds it), so it is kept while the body stays near, as before the restart, and ends beyond that.
    fn near_from_state(&mut self, tree: &Tree, b: &Bodies) {
        let seated: BTreeSet<Id> = b
            .slots
            .seated()
            .into_iter()
            .map(|(body, ..)| body)
            .collect();
        for body in b.runner.controller.ids().collect::<Vec<_>>() {
            if seated.contains(&body) || self.ties.contains_key(&body) {
                continue;
            }
            let soul = soul_of_body(tree, body);
            for l in ends_at(tree, body, soul) {
                let Some((ty, ..)) = tree.link(l.link) else {
                    continue;
                };
                let node = l.other;
                let Some(n) = tree.handle(node).and_then(|h| tree.node(h)) else {
                    continue;
                };
                let Some(entry) = entry_in(&self.kinds, tree, &n) else {
                    continue;
                };
                let Some(kind) = entry.get("kind").and_then(Json::str) else {
                    continue;
                };
                let Some((role, near)) = entry
                    .get("roles")
                    .and_then(Json::obj)
                    .unwrap_or(&[])
                    .iter()
                    .filter(|(role, _)| replica::audience::link_type(kind, role) == ty.as_str())
                    // Only a role whose place sits or lays its member (a seat near the thing): one that stays where
                    // it is (a band's player) never had a seat to leave, so no tie.
                    .filter(|(_, r)| {
                        r.get("places")
                            .and_then(|p| p.get("posture"))
                            .and_then(Json::str)
                            .is_some_and(|p| p != "stand")
                    })
                    .find_map(|(role, _)| {
                        Some((
                            role.clone(),
                            skills::form_runner::role_within(&entry, role)?,
                        ))
                    })
                else {
                    continue;
                };
                let sets = leave_sets(&entry, &[role.as_str()]);
                self.ties.entry(body).or_insert(Tie {
                    node,
                    on: node,
                    slot: 0,
                    links: vec![ty.as_str().to_owned()],
                    soul,
                    seated: true,
                    stand: false,
                    own: false,
                    sets,
                    near: Some(near),
                });
            }
        }
    }

    /// E14b: the links to end because their body left the seat or standing place its form put it in, by any act but a
    /// form of the tie's own thing (a walk, a rise, a form of another thing, an activity's place walk, a carry, a
    /// restart's eject), in the tick it leaves ([`Tie::settle`]): each `(node, link)`, for one world entry at the node,
    /// as the form's own unlink takes it down. A dancer who walks off the floor is no longer one of its dancers. A form
    /// of the tie's own thing is left to end first, so its own unlink (the lecture's `leave`) is never written twice,
    /// and a standing hold it walks off keeps its links (#5774: a pool player's `rack`). A tie whose body never
    /// reached its seat is dropped once no run holds the body.
    ///
    /// #6608: with them, each tie ended so whose thing's own leave by rising sets fields ([`Untied::leaves`]): written
    /// when none of its links is left at the thing.
    pub fn untie(&mut self, tree: &Tree, bodies: Option<&Bodies>, now: Micros) -> Untied {
        let Some(b) = bodies else {
            self.ties.clear();
            self.displaced.clear();
            return Untied::default();
        };
        if !self.tied {
            self.tied = true;
            self.tie_from_state(tree, b);
        }
        let mut out = Untied::default();
        let mut left: Vec<(Id, Id, Id)> = Vec::new();
        let forms = &self.forms;
        let away = &mut self.away_stood;
        let mut end = |body: Id, t: &Tie| {
            let mut ended = false;
            for l in ends_at(tree, body, t.soul) {
                if l.other == t.node
                    && let Some((ty, ..)) = tree.link(l.link)
                    && t.links.iter().any(|n| n == ty.as_str())
                {
                    out.links.push((t.node, l.link));
                    ended = true;
                }
            }
            if ended {
                left.push((body, t.node, t.soul));
            }
            if ended && !t.sets.is_empty() {
                out.leaves.push(Leave {
                    node: t.node,
                    links: t.links.clone(),
                    sets: t.sets.clone(),
                });
            }
        };
        let mut gone_far: Vec<(Id, Id)> = Vec::new();
        self.ties.retain(|body, t| {
            let stood_away = away.contains(body);
            let Some(links) = t.settle(*body, b, forms.at_node(*body), stood_away, |t| {
                near(tree, *body, t)
            }) else {
                return true;
            };
            away.remove(body);
            if links {
                // #7943: a near member not stood up as away left by going beyond its reach: told why
                if t.near.is_some() && !stood_away {
                    gone_far.push((*body, t.node));
                }
                end(*body, t);
            }
            false
        });
        self.displaced.retain_mut(|(body, t)| {
            let Some(links) = t.settle(*body, b, forms.at_node(*body), false, |_| false) else {
                return true;
            };
            if links {
                end(*body, t);
            }
            false
        });
        for (body, node) in gone_far {
            let soul = soul_of_body(tree, body);
            out.out_of_reach.extend(
                ends_at(tree, body, soul)
                    .filter(|l| l.other == node)
                    .map(|l| l.link)
                    .filter(|l| out.links.contains(&(node, *l))),
            );
        }
        // #8297: a thing whose own leave does more than take links down is left as that leave leaves it, each leaver
        // after the ones before it.
        if !left.is_empty() {
            let in_use = self.forms.in_use();
            for (body, node, soul) in left {
                self.leave_as_its_own(tree, node, soul, body, &in_use, &mut out.written, now);
            }
            // One its leave takes down that the tie did not name ends with the rest should the entries be refused.
            out.links.extend(ends_taken(tree, &out.written));
        }
        out.links.sort();
        out.links.dedup();
        out
    }

    /// #8297: leaves `node` as its own leave would for `soul` (its body `body`), by the links it holds there, when that
    /// leave does more than take links down ([`more_than_unlinks`]): the world's entries are put on the end of `written`,
    /// each seeing those before it ([`sim::forms::leave_links`]). Nothing is written when the thing has no such leave.
    #[allow(clippy::too_many_arguments)]
    fn leave_as_its_own(
        &mut self,
        tree: &Tree,
        node: Id,
        soul: Id,
        body: Id,
        in_use: &[Id],
        written: &mut Vec<Effect>,
        now: Micros,
    ) {
        let Some(effects) = self.own_leave(tree, node, soul, body) else {
            return;
        };
        let left = sim::forms::leave_links(
            tree,
            node,
            soul,
            body,
            &effects,
            self.forms.amounts(),
            in_use,
            written,
            &mut self.mint,
            now,
            None,
        );
        if let Some(r) = &left.unpassed {
            eprintln!(
                "worldd: {} left {}: link taken down, not passed on: {r}",
                replica::world_model::show(soul),
                replica::world_model::show(node)
            );
        }
    }

    /// The effects of `node`'s own leave for the links `soul` or its body `body` holds there ([`more_than_unlinks`]).
    fn own_leave(
        &self,
        tree: &Tree,
        node: Id,
        soul: Id,
        body: Id,
    ) -> Option<Vec<skills::form_runner::Effect>> {
        let n = tree.handle(node).and_then(|h| tree.node(h))?;
        let entry = entry_in(&self.kinds, tree, &n)?;
        let kind = entry.get("kind").and_then(Json::str)?;
        let held: Vec<String> = tree
            .links_at(soul)
            .iter()
            .chain(tree.links_at(body).iter())
            .filter(|l| l.other == node)
            .map(|l| tree.ty(l).as_str().to_owned())
            .collect();
        more_than_unlinks(&entry, kind, &held)
    }

    /// #8297: the world's entries that leave each thing `soul` (its body `body`) is linked to as the thing's own leave
    /// would, when that leave does more than take links down ([`Acts::leave_as_its_own`]), for a Soul retired at `now`:
    /// its turn passed on and the hand a table gave it taken back, never set down with what else it held.
    pub fn retire_leaves(&mut self, tree: &Tree, soul: Id, body: Id, now: Micros) -> Vec<Effect> {
        let in_use = self.forms.in_use();
        let mut out = Vec::new();
        for node in linked_things(tree, soul, body) {
            self.leave_as_its_own(tree, node, soul, body, &in_use, &mut out, now);
        }
        out
    }

    /// #7943: whether `body` holds a near role's place off its seat (it stood to use a thing there): its tie kept while
    /// it stays near, not in the seat it was put in. The world takes it out when its Soul is away too long, as it
    /// stands up one still seated ([`Acts::still_seated`]).
    pub fn held_near(&self, tree: &Tree, bodies: Option<&Bodies>, body: Id) -> bool {
        let (Some(t), Some(b)) = (self.ties.get(&body), bodies) else {
            return false;
        };
        t.near.is_some()
            && t.seated
            && !b.slots.holders_in(t.on, t.slot).contains(&body)
            && near(tree, body, t)
    }

    /// Whether `body`'s Soul has a form act running or waiting to run (`Forms::running`). A run in a repeated move (a
    /// dance held until the Soul's next act) is not: joining an activity is that next act, so its place walk ends it.
    pub fn acting(&self, body: Id) -> bool {
        self.forms.running(body) && !self.forms.in_repeat(body)
    }

    /// Whether `body` sits in the seat of another thing its form took, still linked by it (E14b): an act stopped
    /// after its seat was taken is answered so ([`STILL_SEATED`]).
    pub fn still_seated(&self, tree: &Tree, bodies: Option<&Bodies>, body: Id) -> bool {
        let (Some(t), Some(b)) = (self.ties.get(&body), bodies) else {
            return false;
        };
        b.slots.holders_in(t.on, t.slot).contains(&body)
            && ends_at(tree, body, t.soul).any(|l| {
                l.other == t.node
                    && tree
                        .link(l.link)
                        .is_some_and(|(ty, ..)| t.links.iter().any(|n| n == ty.as_str()))
            })
    }

    /// #5774: the world is lifting `body` out of its hold because its Soul is away ([`crate::bodies::Bodies::stand_away`]):
    /// when it leaves, a standing hold's links end too ([`Acts::untie`]). A form the body starts next clears it.
    pub fn stood_away(&mut self, body: Id) {
        self.away_stood.insert(body);
    }

    /// #5774: `body`'s Soul acted again: the world is no longer standing it up for being away. A hold it leaves later
    /// ends its links as any present body's does ([`Acts::untie`]): by its own rise, yes; by a form of the hold's own
    /// thing, no.
    pub fn acted(&mut self, body: Id) {
        self.away_stood.remove(&body);
    }

    /// #6485: the world's entries that take `soul` (its body `body`), away since `since`, out of each thing whose own
    /// leave does more than take links down ([`more_than_unlinks`]): it passes a link on (a turn) or takes back what the
    /// thing gave (#8297). It is written as the world, in order ([`sim::forms::leave_links`]): the turn it held goes to
    /// the next member, or, when it was the last, is only taken down. A membership change only: the body is not moved and the form is not run for it. The first entry at each
    /// thing carries `souls:member-gone` (1 the thing, 2 the body, 3 the Soul, 4 since when it has been away, 5 `1` when a
    /// link it passed on found nobody left to take it: the round is over; 6, #7028, the refusal's name when a link could
    /// not be passed on and was only taken down, the round over), so the rest are told why. A member away
    /// holds up no round: without this a turn whose holder's agent dropped would wait for it.
    pub fn away_leaves(
        &mut self,
        tree: &Tree,
        soul: Id,
        body: Id,
        since: Micros,
        now: Micros,
    ) -> Vec<Effect> {
        use replica::effects::{Event, Rest};
        use replica::encode::Value;
        let nodes = linked_things(tree, soul, body);
        // #7028: its write refused [`AWAY_TRIES`] times since it went away, nothing is passed on: its links are only
        // taken down, so a turn never stays with it while the world is awake.
        let no_pass = self
            .away_refused
            .get(&soul)
            .filter(|&&(at, n)| at == since && n >= AWAY_TRIES)
            .map(|&(_, n)| Refusal {
                name: "away-leave-unwritten",
                detail: format!("the world's write of this leave was refused {n} times"),
            });
        let in_use = self.forms.in_use();
        let mut out = Vec::new();
        for node in nodes {
            let Some(effects) = self.own_leave(tree, node, soul, body) else {
                continue;
            };
            let first = out.len();
            let sim::forms::LeftLinks { ended, unpassed } = sim::forms::leave_links(
                tree,
                node,
                soul,
                body,
                &effects,
                self.forms.amounts(),
                &in_use,
                &mut out,
                &mut self.mint,
                now,
                no_pass.clone(),
            );
            let mut fields = BTreeMap::from([
                (1, node.to_value()),
                (2, body.to_value()),
                (3, soul.to_value()),
                (4, Value::Uint(u64::try_from(since).unwrap_or(0))),
                (5, Value::Uint(u64::from(ended))),
            ]);
            // #7028: a link it held that could not be passed on was only taken down (the round over); the world says
            // why, by the refusal's name.
            if let Some(r) = &unpassed {
                eprintln!(
                    "worldd: away {} at {}: link taken down, not passed on: {r}",
                    replica::world_model::show(soul),
                    replica::world_model::show(node)
                );
                if let Some(why) = Name::new(r.name) {
                    fields.insert(6, Value::Text(why));
                }
            }
            if let Some(e) = out.get_mut(first) {
                let changes = match &e.body {
                    Body::Changes(c) => (0..c.len() as u64).collect(),
                    _ => Vec::new(),
                };
                e.events = Some(vec![Event {
                    name: Name::new(replica::activity::MEMBER_GONE).expect("a name"),
                    fields,
                    changes,
                    rest: Rest::new(),
                }]);
            }
        }
        out
    }

    /// #7028: the world's write of `soul`'s leave ([`Acts::away_leaves`]), away since `since`, answered at `now`: written,
    /// its refusals are forgotten; refused, the refusal is named, counted, and the Soul is asked again shortly
    /// ([`crate::away::Away::again`]), the next ask reading the tree as it is then. Once refused [`AWAY_TRIES`] times,
    /// the next ask passes nothing on and only takes its links down (`away-leave-unwritten`).
    pub fn away_leave_answered(
        &mut self,
        away: &mut crate::away::Away,
        soul: Id,
        since: Micros,
        now: Micros,
        written: R<()>,
    ) {
        let Err(r) = written else {
            self.away_refused.remove(&soul);
            return;
        };
        let tries = match self.away_refused.get(&soul) {
            Some(&(at, n)) if at == since => n + 1,
            _ => 1,
        };
        self.away_refused.insert(soul, (since, tries));
        eprintln!(
            "worldd: away-leave-unwritten: {} refused {tries} of {AWAY_TRIES} times, asked again: {r}",
            replica::world_model::show(soul)
        );
        away.again(soul, now);
    }

    /// #5759, #5774: whether `body`'s form holds it where it stands up when its Soul is away: a seat of another thing (a
    /// lecture's listener on the hall's bench), or a standing slot it was handed into (a speaker at its lectern, a
    /// dealer at the deck), never a seat or bed of the form's own thing (a sleeper in its tent).
    pub fn stands_when_away(&self, body: Id) -> bool {
        self.ties
            .get(&body)
            .is_some_and(|t| t.on != t.node || t.stand)
    }

    /// N2 (0.133): the forms read back from the log at a restart at `now` (`Forms::recover`): every run the log shows
    /// started and not ended is ended `restart` now, its ending entry (which frees what it reserved) written with the
    /// first tick. Its intent is not answered here: the gateway sends it again and it starts afresh from where the
    /// body stands. `log` is the restart's replayed entries of the Souls' acts, in order.
    pub fn recover(&mut self, log: &[Effect], now: Micros) {
        let mut forms = Forms::recover(log, now);
        forms.kinds(&loaded(&self.kinds));
        forms.zone(self.zone.clone());
        forms.stocks(Arc::clone(&self.stocks));
        forms.timed(Arc::clone(&self.timed_defaults));
        self.forms = forms;
    }

    /// The forms whose walk point no body reaches, as the world's start worked them out (#7365): the same fact the
    /// gateway serves its clients (`no-reach.json`).
    pub fn no_reach(&mut self, no_reach: Arc<crate::no_reach::NoReach>) {
        self.no_reach = no_reach;
    }

    /// #7681: the no-reach listing of each thing of `changed` made again from the place-classes fact as the edit
    /// checker judged it again (whether no class can take any place of it, [`crate::no_reach::NoReach::thing_places`]),
    /// and swapped in whole: nothing is judged here.
    pub fn places_again(&mut self, tree: &Tree, changed: &[(Id, bool)]) {
        let mut next = (*self.no_reach).clone();
        for (thing, none) in changed {
            let Some(n) = tree.handle(*thing).and_then(|h| tree.node(h)) else {
                continue;
            };
            if let Some(entry) = entry_in(&self.kinds, tree, &n) {
                next.thing_places(tree, &entry, *thing, *none);
            }
        }
        self.no_reach = Arc::new(next);
    }

    /// The world's stocked containers (#4837, [`crate::stock`]): a take from one gives the thing it makes the fields
    /// of the row at the top of its pile.
    pub fn stocks(&mut self, stocks: Arc<sim::forms::Stocks>) {
        self.forms.stocks(Arc::clone(&stocks));
        self.stocks = stocks;
    }

    /// Loads the code hatches' modules the world ships (`<world>/hatches/*.wasm`, #3713), each named by the hash of
    /// its bytes: a module refused at load is refused here by its name, before the world serves.
    pub fn hatches(&mut self, modules: &[Vec<u8>]) -> Result<usize, Refusal> {
        for bytes in modules {
            let mut named = vec![replica::ids::SHA2_256, 32];
            named.extend(replica::ids::sha256(bytes));
            let loaded = replica::hatch::Loaded::load(bytes, &named)?;
            self.hatches.insert(named, loaded);
        }
        Ok(self.hatches.len())
    }

    /// The sets form `form`'s code hatch answers for `node`, if the form has one (F8, #3713): its declared reads from
    /// the node's fields and the act's arguments, run in the module the world ships under its hash. A no refuses the
    /// act `hatch-said-no` with the hatch's `why`; a module the world does not ship is `hatch-module-missing`.
    fn hatch_sets(
        &self,
        tree: &Tree,
        node: Id,
        entry: &Json,
        form: &str,
        args: &skills::form_runner::Args,
    ) -> Result<Option<Vec<skills::form_runner::Effect>>, Refusal> {
        let Some(hatch) = skills::form_runner::bind_hatch(entry, form)? else {
            return Ok(None);
        };
        let Some(module) = self.hatches.get(&hatch.module) else {
            return Err(refusal("hatch-module-missing", form));
        };
        let empty = BTreeMap::new();
        let fields = tree
            .handle(node)
            .and_then(|h| tree.node(h))
            .map(|n| n.fields().clone());
        let reads = skills::form_runner::hatch_reads(
            entry,
            &hatch,
            fields.as_ref().unwrap_or(&empty),
            args,
        )?;
        let v = skills::form_runner::run_hatch(&hatch, module, entry, &reads)?;
        if !v.yes {
            return Err(skills::form_runner::hatch_no(&hatch));
        }
        Ok(Some(
            v.sets
                .into_iter()
                .map(|(field, to)| skills::form_runner::Effect::Set { field, to })
                .collect(),
        ))
    }

    /// Runs `f` on the world the runner reaches.
    fn with<T>(
        &mut self,
        tree: &Tree,
        bodies: Option<&mut Bodies>,
        seed: u64,
        f: impl FnOnce(&mut Forms, &mut World<'_, Sight<'_>, Sight<'_>>) -> T,
    ) -> T {
        self.forms.defer_solids = self.defer_solids && bodies.is_some();
        let context = self.forms.planning_context();
        let walks = self.forms.walks();
        let approaches = self.forms.approaches();
        let swing_sets = self.forms.approach_sets();
        self.planning.borrow_mut().keep(&context);
        let mut sit_walks = BTreeMap::new();
        let mut near = BTreeMap::new();
        let mut marks = BTreeMap::new();
        let mut lent = bodies;
        let (controller, split, slots, map, questions) = match lent.as_deref_mut() {
            Some(b) => {
                // #7261: the near bodies of each body with a run open (a walk may begin and step in this call),
                // before the controller is lent to the forms; none in a batch of starts, which steps no walk.
                // #7273: and their marks, and the walker's own.
                if self.held.is_none() {
                    for body in context.keys() {
                        let n = b.runner.near(*body, skills::route::RANGE, &b.town);
                        for id in n.iter().map(|n| n.id).chain([*body]) {
                            marks.entry(id).or_insert_with(|| b.runner.marks_of(id));
                        }
                        near.insert(*body, n);
                    }
                }
                // #5883: the walkers to one standing slot of several places (a dance floor's), each to its own place,
                // fixed for its whole walk ([`aim_places`]), so a walk ends where its body will stand and is handed in
                // there (`Slots` takes the free place nearest it).
                let mut shared: BTreeMap<(Id, u64), Vec<(Id, usize)>> = BTreeMap::new();
                for (body, (step, node, slot, standing)) in self.forms.seat_walks() {
                    let Some(p) = b.slots.place_in(node, slot) else {
                        continue;
                    };
                    if standing && p.most() > 1 {
                        shared.entry((node, slot)).or_default().push((body, step));
                    } else if let Ok(end) = p.walk_end() {
                        sit_walks.insert(body, (step, p.floor, end));
                    }
                }
                let walking: BTreeSet<(Id, usize)> = shared.values().flatten().copied().collect();
                self.aims.retain(|w, _| walking.contains(w));
                for ((node, slot), walkers) in shared {
                    let (Some(p), free) = (
                        b.slots.place_in(node, slot),
                        b.slots.free_places(node, slot),
                    ) else {
                        continue;
                    };
                    let Ok(stand) = p.walk_end() else {
                        continue;
                    };
                    // a place another body stands on (not held: one stepping off, a passer-by) is given to no new walker,
                    // nor one that would not take it by the hand-in's rule (#8492, `Slots::takes`): its hand-in there is
                    // refused `place-no-stand-point`, so it is sent to the next, as the published place classes judge
                    let near = b.runner.controller.near();
                    let (controller, floors): (_, &dyn sim::mover::Floors) =
                        (&b.runner.controller, &b.town);
                    // the cheap look at who stands there first, then the entry rule
                    let skip = |k: u32, walker: Id| {
                        p.facing.rotate(p.spot(k)).is_ok_and(|d| {
                            near.bodies_within(
                                p.floor,
                                [stand.x + d.x, stand.z + d.z],
                                sim::controller::LANDING_ROOM,
                            )
                            .iter()
                            .any(|(o, _)| *o != walker)
                        }) || !controller.build(walker).is_some_and(|build| {
                            b.slots.takes(
                                floors,
                                p,
                                k,
                                sim::controller::Stance::Stand,
                                walker,
                                build,
                            )
                        })
                    };
                    let aimed = aim_places(&mut self.aims, (node, slot), &walkers, &free, &skip);
                    for ((body, step), k) in aimed {
                        if let Ok(end) = p.walk_end_of(k, sim::controller::Stance::Stand) {
                            sit_walks.insert(body, (step, p.floor, end));
                        }
                    }
                }
                self.planning
                    .borrow_mut()
                    .receive(std::mem::take(&mut b.form_answers));
                (
                    &mut b.runner.controller,
                    Some(b.town.split(1)),
                    Some(&mut b.slots),
                    Arc::clone(&b.form_map),
                    Some(&mut b.form_questions),
                )
            }
            None => (
                &mut self.own,
                None,
                None,
                Arc::new(Versions::default()),
                None,
            ),
        };
        let floors = split.as_ref().map(|s| s.shared);
        let places = match (slots, floors.as_ref()) {
            (Some(slots), Some(floors)) => Some(Places { slots, floors }),
            _ => None,
        };
        // Held for a batch of starts: built at the first of them and read by the rest, none of which moves a body.
        let (bodies, carrying, builds) = match &mut self.held {
            Some(Some(h)) => {
                debug_assert!(
                    *h == Held::of(controller),
                    "a start moved a body while the bodies were held"
                );
                h.clone()
            }
            Some(slot) => slot.insert(Held::of(controller)).clone(),
            None => Held::of(controller),
        };
        let sight = Sight {
            bodies,
            carrying,
            builds,
            split: split.map(RefCell::new),
            tree,
            kind: Name::new("souls:body").unwrap_or_else(|| unreachable!("a literal name")),
            kinds: &self.kinds,
            toward: &self.toward,
            asked: RefCell::new(BTreeMap::new()),
            context,
            walks,
            approaches,
            swing_sets,
            sit_walks,
            goals: self.forms.goal_walks(),
            walk_moves: self
                .forms
                .walk_moves()
                .into_iter()
                .filter_map(|(b, mv)| Some((b, self.library.iter().find(|m| m.name == mv)?.reach)))
                .collect(),
            planning: &self.planning,
            map,
            makes: &self.makes,
            near,
            marks,
        };
        let mut w = World {
            tree,
            geometry: &sight,
            reach: &sight,
            controller,
            due: &mut self.due,
            mint: &mut self.mint,
            moves: &mut self.moves,
            library: &self.library,
            seed,
            places,
        };
        let result = f(&mut self.forms, &mut w);
        let context = self.forms.planning_context();
        self.planning.borrow_mut().keep(&context);
        if let Some(out) = questions {
            out.retain(|k, _| context.get(&k.body) == Some(&(k.intent, k.stage, k.step)));
            out.extend(std::mem::take(&mut self.planning.borrow_mut().queued));
        }
        // #7273: the marks the forms' walks set go on their bodies as a body's own walk's do, for the runner's walks,
        // its turns and spot tables, and the next forms call to read.
        let walk_marks = self.forms.take_marks();
        if let Some(b) = lent {
            b.runner.form_walk_marks(walk_marks);
        }
        result
    }

    /// Whether the words an act of form `verb` (`<namespace>:<form>`) on `node` carries are everyone's (#3712): the
    /// node's entry has the form, and the form sets a field whose audience is everyone from one of its `text`
    /// arguments (words written on a board for all to read). Words in any other act stay their sender's (T8).
    pub fn public_words(&self, tree: &Tree, node: Id, verb: &str) -> bool {
        let Some(form) = verb.split_once(':').map(|(_, f)| f) else {
            return false;
        };
        let Some(entry) = tree
            .handle(node)
            .and_then(|h| tree.node(h))
            .and_then(|n| entry_in(&self.kinds, tree, &n))
        else {
            return false;
        };
        let Some(f) = entry.get("forms").and_then(|fs| fs.get(form)) else {
            return false;
        };
        let text = |a: &str| {
            f.get("takes")
                .and_then(|t| t.get(a))
                .and_then(|t| t.get("type"))
                .and_then(Json::str)
                == Some("text")
        };
        let everyone = |field: &str| {
            entry
                .get("state")
                .and_then(|s| s.get(field))
                .and_then(|d| d.get("audience"))
                .and_then(|a| a.get("rule"))
                .and_then(Json::str)
                == Some("everyone")
        };
        f.get("effects")
            .and_then(Json::arr)
            .unwrap_or(&[])
            .iter()
            .any(|e| {
                e.get("change").and_then(Json::str) == Some("set")
                    && e.get("to")
                        .and_then(|t| t.get("arg"))
                        .and_then(Json::str)
                        .is_some_and(text)
                    && e.get("field").and_then(Json::str).is_some_and(everyone)
            })
    }

    /// Holds one snapshot of the bodies for every [`Sight`] until [`Acts::release_sight`] (S10): for the tick's form
    /// starts, between which no body moves (a start claims legs and sets timers; the controller steps them in a later
    /// tick). Each start otherwise rebuilt it whole: every body, every build, at about 0.4 ms each at 750 bodies.
    /// The snapshot is built at the first start that needs it, so a tick with no starts builds none.
    /// The places `here` selectors read are held with it ([`Here`]), built at the batch's first such selector.
    pub fn hold_sight(&mut self) {
        self.held = Some(None);
        self.here = Some(Arc::default());
    }

    /// Lets each [`Sight`] read the bodies afresh again, and each `here` selector the tree's places.
    pub fn release_sight(&mut self) {
        self.held = None;
        self.here = None;
    }

    /// Starts the act's first candidate that starts (`(node, form)` in rank order) for intent `intent` on `body`, or
    /// the first refusal. A resend of an intent whose run is going joins it; one whose effects are logged gets them.
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        tree: &Tree,
        bodies: Option<&mut Bodies>,
        body: Id,
        candidates: &[(Id, String)],
        args: &Args,
        intent: Intent,
        tick: u64,
        now: Micros,
    ) -> R<Asked> {
        let mut bodies = bodies;
        let mut first = None;
        // #7417: the Soul a tie's links from the Soul end at (the body itself without joins), as the forms link it.
        let soul = match intent.actor {
            Actor::Soul(s) => s,
            _ => body,
        };
        // Outside a held batch, the places are read afresh for this start, at its first `here` selector.
        let near = self.here.clone().unwrap_or_default();
        for (node, form) in candidates {
            let found = tree
                .handle(*node)
                .and_then(|h| tree.node(h))
                .map(|n| (entry_of(&n).to_owned(), entry_in(&self.kinds, tree, &n)));
            // A thing already gone is refused by name here, never handed to the runner (F4's known gap): what is
            // missing and the way on (#8531), not its id alone.
            let Some((kind, entry)) = found else {
                first.get_or_insert(refusal("thing-missing", gone_words(*node)));
                continue;
            };
            let Some(entry) = entry else {
                first.get_or_insert(refusal("no_such_kind", kind));
                continue;
            };
            let entry: &Json = &entry;
            // A whole number the form takes as a `count`, an `int` or a `duration` is that value (#3703, #3713); any
            // other is a slot of the node by number (C12).
            let (counts, slots) = numbers(entry, form, &args.slots);
            let mut all = match skills::form_runner::args_in(entry, &args.things, &slots) {
                Ok(all) => all,
                Err(e) => {
                    first.get_or_insert(e);
                    continue;
                }
            };
            let mut ambiguous = None;
            for (key, value) in counts.iter().chain(&args.values) {
                if all.insert(key.clone(), value.clone()).is_some() {
                    ambiguous = Some(key.clone());
                    break;
                }
            }
            if let Some(key) = ambiguous {
                first.get_or_insert(refusal("arg-ambiguous", key));
                continue;
            }
            // A body's slot the caller left out, which the form selects from the thing's free slots, is the free one
            // whose stand point is nearest the body (C19's pick); a thing with none free is refused by name (#3802).
            // One the caller named that another body holds is refused `place-taken`, also before any walk. A seat
            // of another thing (E14b): one named that another body holds is refused `place-taken` too, and one left
            // out that the form selects `in` its `parent` or `here` is the free seat of the thing its selector ranks
            // ([`other_seat`]).
            let (mut picked, mut none_free, mut taken, mut other) = (false, None, None, None);
            if let (Some(b), Some(f)) = (
                bodies.as_deref(),
                entry.get("forms").and_then(|f| f.get(form)),
            ) {
                let own = b.slots.place(*node).is_some();
                let names = entry.get("slots").and_then(Json::obj).unwrap_or(&[]);
                for (key, take) in f.get("takes").and_then(Json::obj).unwrap_or(&[]) {
                    if let Some(skills::form_runner::Arg::Slot(on, s)) = all.get(key) {
                        // Refused by the names the form runner's commit gives (`Forms::other_slots`, E14), here
                        // before the needs read the slot: a body, a thing private to another, an undeclared slot.
                        if let Some(e) = other_refused(tree, &self.kinds, b, body, key, *on, *s) {
                            other = Some(e);
                        } else if let Some(e) = b
                            .slots
                            .ground_refused(body, *on, Some(*s))
                            .filter(|_| b.slots.holder_in(*on, *s) != Some(body))
                        {
                            other = Some(e);
                        } else if b.slots.holder_in(*on, *s).is_some_and(|h| h != body) {
                            taken =
                                Some(slot_name(tree, &self.kinds, *on, *s).unwrap_or(key.clone()));
                        }
                        continue;
                    }
                    if !selects_body_slot(f, key) {
                        continue;
                    }
                    if !all.contains_key(key)
                        && let Some(chosen) = take.get("select").and_then(|select| {
                            other_seat(tree, &self.kinds, &near, b, select, *node, body, key)
                        })
                    {
                        match chosen {
                            Ok((on, s)) => {
                                all.insert(key.clone(), skills::form_runner::Arg::Slot(on, s));
                                picked = true;
                            }
                            Err(e) => other = Some(e),
                        }
                        continue;
                    }
                    if !own {
                        continue;
                    }
                    if let Some(skills::form_runner::Arg::Name(n)) = all.get(key) {
                        let slot = names.iter().position(|(m, _)| m == n).map(|i| i as u64 + 1);
                        // Taken when every place of it is held, by others (a tent's two sleepers, E16); refused for its
                        // ground when nobody could stand at it to take it (#8794).
                        if let Some(e) = slot
                            .filter(|s| !b.slots.holders_in(*node, *s).contains(&body))
                            .and_then(|s| b.slots.ground_refused(body, *node, Some(s)))
                        {
                            other = Some(e);
                        } else if slot.is_some_and(|s| {
                            b.slots.all_held(*node, s)
                                && !b.slots.holders_in(*node, s).contains(&body)
                        }) {
                            taken = Some(n.clone());
                        }
                        continue;
                    }
                    if all.contains_key(key) {
                        continue;
                    }
                    // A seat another Soul's run is on its way to is not free (#4575): two Souls asking for a seat at
                    // one moment are given different seats. Nor is one whose cabin is away from its own stop now (N14):
                    // a big wheel is boarded at a gondola that waits at the platform.
                    // Only the argument's own choices, when it lists them (a role's own places, #7036).
                    let forms = &self.forms;
                    let unlisted = |s: u64| !a_choice(take, names, s);
                    // A body seated or lying in one of this thing's slots the argument may choose is given that
                    // slot: it is where it is (a sleep asked by a Soul lying in the bed, #7193), never moved to
                    // another. One standing in a place keeps the pick as before (a step from spot to spot), and so
                    // does one held in another posture than the form's (a sit asked lying there, #7272): it is never
                    // answered done in the posture it did not ask for.
                    let stance = b.slots.stance(body);
                    let held = b
                        .slots
                        .held_place(body)
                        .filter(|p| p.thing == *node && !unlisted(p.place.slot))
                        .filter(|p| match (seats_once(f), stance) {
                            (Some(step), Some(sim::controller::Stance::Lie)) => {
                                lays(step, names, p.place.slot)
                            }
                            (Some(step), Some(sim::controller::Stance::Sit)) => {
                                !lays(step, names, p.place.slot)
                            }
                            _ => false,
                        })
                        .map(|p| p.place.slot);
                    let free = held.or_else(|| {
                        b.slots
                            .free_unless(&b.runner.controller, body, *node, &|s| {
                                forms.seat_taken(&b.slots, *node, s, body)
                                    || !b.slots.at_own_stop(*node, s, now)
                                    || unlisted(s)
                            })
                    });
                    match free.and_then(|s| names.get(usize::try_from(s).ok()?.checked_sub(1)?)) {
                        Some((n, _)) => {
                            all.insert(key.clone(), skills::form_runner::Arg::Name(n.clone()));
                            picked = true;
                        }
                        None => none_free = Some(key.clone()),
                    }
                }
            }
            if let Some(name) = taken {
                first.get_or_insert(refusal("place-taken", name));
                continue;
            }
            if let Some(key) = none_free {
                // N14: none free only because every free slot's cabin is away: say so, and when the next is back.
                let away = bodies.as_deref().and_then(|b| {
                    let free = b
                        .slots
                        .free_unless(&b.runner.controller, body, *node, &|s| {
                            self.forms.seat_taken(&b.slots, *node, s, body)
                        });
                    free.and_then(|_| b.slots.boardable_seat(*node, now).err())
                });
                // #8794: or because nobody can stand at those nobody holds.
                let why =
                    away.or_else(|| bodies.as_deref()?.slots.ground_refused(body, *node, None));
                first.get_or_insert(why.unwrap_or_else(|| none_free_refusal(&key)));
                continue;
            }
            if let Some(e) = other.take() {
                first.get_or_insert(e);
                continue;
            }
            // A thing the caller left out, which the form describes by a selector, is bound by it now (#3914); a
            // selector that finds nothing is refused by name, before any walk.
            let mut none_selected = None;
            let mut selected: Vec<(String, Id)> = Vec::new();
            // The body's place in the zone's frame when it is not a node of the tree: its controller's pose carried
            // up from its frame (a seat's, when seated).
            let body_at = bodies
                .as_deref()
                .and_then(|b| b.runner.controller.body(body))
                .and_then(|b| carried(tree, Some(b.pose.frame.node), b.pose.position));
            // Where it stands now, when it is in no slot: one in a slot rises first (#8799).
            let here = body_at.filter(|_| {
                bodies
                    .as_deref()
                    .and_then(|b| b.runner.controller.body(body))
                    .is_some_and(|b| b.pose.frame.slot.is_none())
            });
            // How much further than a standard body it reaches (#6521), as the run's own hand contact counts it.
            let more = bodies
                .as_deref()
                .and_then(|b| b.runner.controller.build(body))
                .map_or(0, |b| b.size.reach_more_mm() * 1000);
            let build = bodies
                .as_deref()
                .and_then(|b| b.runner.controller.build(body))
                .unwrap_or(sim::slots::STANDARD_BUILD);
            if let Some(f) = entry.get("forms").and_then(|f| f.get(form)) {
                for (key, take) in f.get("takes").and_then(Json::obj).unwrap_or(&[]) {
                    if all.contains_key(key)
                        || take.get("type").and_then(Json::str) != Some("thing")
                    {
                        continue;
                    }
                    let Some(select) = take.get("select") else {
                        continue;
                    };
                    match select_thing(tree, &self.kinds, &near, select, *node, body, body_at) {
                        Ok(Some(t)) => {
                            all.insert(key.clone(), skills::form_runner::Arg::Node(t));
                            selected.push((key.clone(), t));
                            picked = true;
                        }
                        Ok(None) => {
                            none_selected = Some((key.clone(), select, None));
                            break;
                        }
                        Err(()) => {}
                    }
                }
            }
            // A thing's place on another thing the caller left out (#8745), after the things: a missing thing is told
            // before its place. None free is told as nothing selected is.
            // A put of a thing the body does not carry walks to the place's stand point, from where its reach was measured:
            // the argument, the thing it is on, the stand point's name and its point from that thing (#8799).
            let mut to_stand: Option<(String, Id, Name, Vec3)> = None;
            // Whether the walk before the put ends on its point, the thing being perhaps out of reach from a walk's usual end
            // (#8799); and that point, µm in the zone's frame, for a place of the act's own thing.
            let mut on_spot = false;
            let mut own_end: Option<Vec3> = None;
            // A place the put may be made into from beside its thing: the argument, the thing, the stand point's name, and
            // what must be in reach there. The spot is looked for once nothing else refuses the act (#8799).
            let mut to_spot: Option<(String, Id, Name, Vec<Id>)> = None;
            if none_selected.is_none()
                && let Some(f) = entry.get("forms").and_then(|f| f.get(form))
            {
                let is_body = |id: Id| {
                    bodies
                        .as_deref()
                        .is_some_and(|b| b.runner.controller.body(id).is_some())
                };
                for (key, take) in f.get("takes").and_then(Json::obj).unwrap_or(&[]) {
                    if all.contains_key(key)
                        || !selects_other_slot(take)
                        || selects_body_slot(f, key)
                    {
                        continue;
                    }
                    let thing = put_there(f, key, *node, &all);
                    let pick = |refuses: &dyn Fn(Id, u64) -> bool| {
                        other_place(
                            tree,
                            &self.kinds,
                            &near,
                            take,
                            *node,
                            body,
                            body_at,
                            &is_body,
                            refuses,
                            key,
                        )
                    };
                    let refuses =
                        |on: Id, s: u64| refused_there(tree, bodies.as_deref(), thing, on, s);
                    let needs = if walks_to(f, key) {
                        put_needs(tree, &self.kinds, f, key, (*node, None), body, &all)
                    } else {
                        Vec::new()
                    };
                    let stand = |on: Id, s: u64| {
                        let n = tree.node(tree.handle(on)?)?;
                        let e = entry_in(&self.kinds, tree, &n)?;
                        let (_, name, p) = stand_of(&e, s)?;
                        Some((Name::new(name)?, p))
                    };
                    let reached = |on: Id, s: u64| {
                        stand(on, s)
                            .and_then(|(_, p)| carried_mm(tree, on, p))
                            .map_or(Ok(None), |from| {
                                put_from(tree, &self.kinds, &needs, (from, from), here, more)
                            })
                    };
                    // The first place the put is sure from (#8799), its stand point walked to; with none, the first the put
                    // may reach from some spot beside: the walk goes to such a spot where one is found, else as any walk
                    // to the thing does, and the put judges it; with none, the first there is, to say how far it is.
                    // Whether there is one of the second is noted as the first is looked for, so the places are looked through
                    // at most twice.
                    let by = |on: Id| may_reach_beside(tree, &self.kinds, &needs, on, more);
                    let some_beside = std::cell::Cell::new(false);
                    let mut found = if needs.is_empty() {
                        pick(&refuses)
                    } else {
                        pick(&|on, s| {
                            if refuses(on, s) {
                                return true;
                            }
                            let no = reached(on, s).is_err();
                            if no && !some_beside.get() {
                                some_beside.set(by(on));
                            }
                            no
                        })
                    };
                    let mut beside = needs.is_empty();
                    if !beside && matches!(found, Ok(Err(_))) {
                        let looked = some_beside.get();
                        found = pick(&|on, s| refuses(on, s) || looked && !by(on));
                        beside = looked && matches!(found, Ok(Ok(_)));
                    }
                    match found {
                        Ok(Ok((on, s))) => {
                            let end = match reached(on, s) {
                                _ if beside => None,
                                Ok(end) => end,
                                Err((t, measured)) => {
                                    other = Some(refusal(
                                        "out-of-reach",
                                        place_too_far(key, t, on, measured),
                                    ));
                                    break;
                                }
                            };
                            if let Some((name, [x, y, z])) =
                                stand(on, s).filter(|_| !needs.is_empty())
                            {
                                if beside {
                                    to_spot = Some((key.clone(), on, name, needs.clone()));
                                } else {
                                    let turn = tree
                                        .handle(on)
                                        .and_then(|h| tree.node(h)?.place())
                                        .map_or(replica::pose::Quat::IDENTITY, |p| p.orientation);
                                    let at = match end {
                                        Some(end) => into_frame(tree, on, end),
                                        None => Some(Vec3::new(x * 1000, y * 1000, z * 1000)),
                                    }
                                    .and_then(|p| turn.rotate(p).ok());
                                    on_spot = at.is_some() && end.is_some();
                                    to_stand = at.map(|at| (key.clone(), on, name, at));
                                }
                            }
                            all.insert(key.clone(), skills::form_runner::Arg::Slot(on, s));
                            picked = true;
                        }
                        Ok(Err(no)) => {
                            let unfit = thing.filter(|_| no.unfit).map(|t| (t, no.taken));
                            none_selected = take.get("select").map(|s| (key.clone(), s, unfit));
                            break;
                        }
                        Err(e) => {
                            other = Some(e);
                            break;
                        }
                    }
                }
            }
            if let Some(e) = other {
                first.get_or_insert(e);
                continue;
            }
            // Nothing selected is told only to one who may do the form and stands within its reach, so a far act
            // is never a way to learn what a hiding place holds; what the body itself holds hides nothing (#8185).
            // Either says what the selector looked for, where, and the next step ([`sought`]).
            if let Some((key, select, unfit)) = none_selected {
                let none = BTreeMap::<Id, BTreeSet<Id>>::new();
                let own = select.get("in").and_then(Json::str) == Some("held");
                let named: Result<(), Refusal> =
                    sim::forms::may(tree, &none, &|_| None, body, *node, entry, form).and_then(
                        |()| {
                            if own || within_reach(tree, entry, body, body_at, *node, more) {
                                Err(refusal(
                                    NONE_SELECTED,
                                    sought(&key, select, &self.kinds, false, unfit),
                                ))
                            } else {
                                Err(refusal(
                                    "out-of-reach",
                                    sought(&key, select, &self.kinds, true, None),
                                ))
                            }
                        },
                    );
                if let Err(e) = named {
                    first.get_or_insert(e);
                }
                continue;
            }
            // A thing's place the caller left out, which the form selects from this thing's free slots (a stand of a
            // rack, #7196), is the free one its selector ranks from the body; none free is refused by name, as a
            // body's seat is. After the things are chosen: a missing bicycle is told before its stand.
            let mut no_place = None;
            if let Some(f) = entry.get("forms").and_then(|f| f.get(form)) {
                for (key, take) in f.get("takes").and_then(Json::obj).unwrap_or(&[]) {
                    if all.contains_key(key)
                        || !selects_thing_slot(take)
                        || selects_body_slot(f, key)
                    {
                        continue;
                    }
                    let anchor = slot_anchor(tree, take, *node, body_at);
                    let thing = put_there(f, key, *node, &all);
                    let refuses = |s: u64| refused_there(tree, bodies.as_deref(), thing, *node, s);
                    // The first place the put is sure from (#8799); with none, the first there is: told below.
                    let needs = if walks_to(f, key) {
                        put_needs(tree, &self.kinds, f, key, (*node, Some(*node)), body, &all)
                    } else {
                        Vec::new()
                    };
                    let too_far = |s: u64| {
                        let ends = || {
                            let (name, _, p) = stand_of(entry, s)?;
                            let stand = carried_mm(tree, *node, p)?;
                            let mut with = all.clone();
                            with.insert(
                                key.clone(),
                                skills::form_runner::Arg::Name(name.to_owned()),
                            );
                            let own = (*node, entry);
                            let from = walked_to(tree, &self.kinds, own, form, &with, build)
                                .and_then(|(_, at)| carried(tree, Some(*node), at))
                                .unwrap_or(stand);
                            Some((stand, from))
                        };
                        !needs.is_empty()
                            && ends().is_some_and(|ends| {
                                put_from(tree, &self.kinds, &needs, ends, here, more).is_err()
                            })
                    };
                    let pick = |refuses: &dyn Fn(u64) -> bool| {
                        free_place_of(tree, *node, entry, take, anchor, refuses)
                    };
                    let mut found = if needs.is_empty() {
                        pick(&refuses)
                    } else {
                        pick(&|s| refuses(s) || too_far(s))
                    };
                    if !needs.is_empty() && found.is_err() {
                        found = pick(&refuses);
                    }
                    match found {
                        Ok(name) => {
                            all.insert(key.clone(), skills::form_runner::Arg::Name(name));
                            picked = true;
                        }
                        Err(no) => {
                            // None of them takes it, free or not: waiting for one to be free would not help.
                            let unfit = thing.filter(|_| no.unfit && !no.taken);
                            no_place = Some((key.clone(), unfit));
                            break;
                        }
                    }
                }
            }
            // A thing so chosen that the form puts into a place of its own, with no take of it first (a bicycle
            // wheeled into a rack's stand, #7196 review), is one the body holds, or one within reach of where the put
            // is made ([`put_point`]: the place's stand point, else its own; the act's thing when the place is not
            // known): the body walks there alone, so one further off is refused `out-of-reach` by its name before any
            // walk, never moved to the place from afar. Told before a place none free: the bicycle first. One the caller
            // named is measured so too when the form walks to the place it goes into (#8799): not one the form needs in
            // the hand, which is refused as not held however far it is, and not for a place kept from the Soul in a closed
            // container, which the refusal would tell the nearness of.
            if let Some(f) = entry
                .get("forms")
                .and_then(|f| f.get(form))
                .filter(|_| !hidden_from(tree, &self.kinds, *node, soul_of(tree, body)))
            {
                for (key, _) in f.get("takes").and_then(Json::obj).unwrap_or(&[]) {
                    if let Some(skills::form_runner::Arg::Node(t)) = all.get(key)
                        && !selected.iter().any(|(_, c)| c == t)
                        && let Some(into) = put_into(f, key)
                        && matches!(all.get(into), Some(skills::form_runner::Arg::Name(_)))
                        && walks_to(f, into)
                        && !needs_in_hand(f, key)
                        && put_needs(tree, &self.kinds, f, into, (*node, Some(*node)), body, &all)
                            .contains(t)
                    {
                        selected.push((key.clone(), *t));
                    }
                }
            }
            let far_off = entry.get("forms").and_then(|f| f.get(form)).and_then(|f| {
                selected.iter().find_map(|(key, t)| {
                    let n = tree.handle(*t).and_then(|h| tree.node(h));
                    let put_at = put_point(entry, f, key, &all)
                        .and_then(|p| {
                            let micro = |v: i64| v.checked_mul(1000);
                            let local = Vec3::new(micro(p[0])?, micro(p[1])?, micro(p[2])?);
                            carried(tree, Some(*node), local)
                        })
                        .or_else(|| world_at(tree, *node));
                    if !puts_in_place(f, key) || n.as_ref().and_then(|n| n.parent()) == Some(body) {
                        return None;
                    }
                    // The stand point the place names (`stand`), by its name in the entry.
                    let stand = put_slot(f, key, &all)
                        .and_then(|s| entry.get("slots")?.get(s)?.get("stand")?.str())
                        .and_then(Name::new);
                    // None: the thing or the place has no known point, so there is nothing to measure.
                    let Some((e, (from, at))) = n
                        .and_then(|n| entry_in(&self.kinds, tree, &n))
                        .zip(put_at.zip(world_at(tree, *t)))
                    else {
                        return Some((key.clone(), *t, None, stand, put_at));
                    };
                    let measured = reach_measured(&e, from, at, more);
                    if measured.0 > measured.1 {
                        return Some((key.clone(), *t, Some(measured), stand, put_at));
                    }
                    // Within reach of the place's stand point; and of where the walk ends, when the form walks to the
                    // place (#8799): it goes to the stand point that reaches the place, and ends on it, or as much nearer
                    // the thing as the put needs.
                    if !put_into(f, key).is_some_and(|into| walks_to(f, into)) {
                        return None;
                    }
                    let (point, walked) =
                        walked_to(tree, &self.kinds, (*node, entry), form, &all, build)?;
                    let walked = carried(tree, Some(*node), walked)?;
                    match put_reach(&e, walked, at, here, more) {
                        PutReach::Usual => None,
                        PutReach::At(end) => {
                            (on_spot, own_end) = (true, Some(end));
                            None
                        }
                        PutReach::Not(gap, reach) => {
                            let measured = Some((gap, reach));
                            Some((key.clone(), *t, measured, Some(point), Some(walked)))
                        }
                    }
                })
            });
            if let Some((key, thing, measured, stand, put_at)) = far_off {
                // An earlier refusal is the one answered: no stand point is searched for (#8744).
                if first.is_some() {
                    continue;
                }
                // Asked of a thing in a closed container that keeps it from the Soul, neither how far its place is from
                // the thing nor where one stands at it is told (#8799).
                let soul = soul_of(tree, body);
                let hidden = |id: Id| hidden_from(tree, &self.kinds, id, soul);
                let words = match measured {
                    None => key,
                    Some(_) if hidden(*node) || hidden(thing) => key,
                    Some(_) if in_anothers_hand(tree, bodies.as_deref(), thing, body) => {
                        held_too_far_to_put(&key, thing)
                    }
                    Some(measured) => {
                        let place = stand.map_or(Err(None), |p| {
                            self.with(tree, bodies.as_deref_mut(), tick, |_, w| {
                                w.reach.put_stand(body, *node, &p, put_at)
                            })
                        });
                        too_far_to_put(&key, thing, measured, place)
                    }
                };
                first = Some(refusal("out-of-reach", words));
                continue;
            }
            if let Some((key, unfit)) = no_place {
                first.get_or_insert(match unfit {
                    Some(thing) => none_takes_refusal(&key, thing, *node),
                    None => none_free_refusal(&key),
                });
                continue;
            }
            let incompatible = entry
                .get("forms")
                .and_then(|f| f.get(form))
                .and_then(|f| f.get("takes"))
                .and_then(Json::obj)
                .unwrap_or(&[])
                .iter()
                .find_map(|(key, take)| {
                    let fits = match take.get("type").and_then(Json::str) {
                        Some("part") => all
                            .get(key)
                            .map(|a| matches!(a, skills::form_runner::Arg::Name(_))),
                        Some("text") => all
                            .get(key)
                            .map(|a| matches!(a, skills::form_runner::Arg::Text(_))),
                        _ => return None,
                    };
                    match fits {
                        Some(true) => None,
                        Some(false) => Some(refusal("arg-type", key)),
                        None => Some(refusal("arg-missing", key)),
                    }
                });
            if let Some(e) = incompatible {
                first.get_or_insert(e);
                continue;
            }
            // A thing on a course away from its stop (a punt out on the water, #3603) is refused before any walk to it.
            if let Some(Err(e)) = bodies.as_deref().map(|b| b.slots.boardable(*node, now)) {
                first.get_or_insert(e);
                continue;
            }
            // A form that sits in a ride's seat that moves with its cabin (N14) is refused before any walk while no cabin
            // stands at its stop, saying when the next is back.
            let sits = entry
                .get("forms")
                .and_then(|f| f.get(form))
                .and_then(|f| f.get("steps"))
                .and_then(Json::arr)
                .unwrap_or(&[])
                .iter()
                .any(|s| matches!(s.get("step").and_then(Json::str), Some("sit" | "lie")));
            if sits
                && let Some(Err(e)) = bodies
                    .as_deref()
                    .map(|b| b.slots.boardable_seat(*node, now))
            {
                first.get_or_insert(e);
                continue;
            }
            // The same complete arguments reach target resolution, step binding and effects.
            let (entry, thing) = match targets(entry, form, &all) {
                Ok(t) => t,
                Err(e) => {
                    first.get_or_insert(e);
                    continue;
                }
            };
            // Who may, then every need of the form, decided by the world on its own state (#3888): an act whose
            // intent the forms already hold is its run or its receipt, never checked again.
            if !self.forms.known(intent.id) {
                let audiences = BTreeMap::<Id, BTreeSet<Id>>::new();
                // The binder's refusals and who may's come first, from the run's own path below: a form the binder or who
                // may refuses is left to it, so its refusal is the same as before.
                let bound = match sim::forms::bind_stages(&entry, form) {
                    Ok(Some(_)) => true,
                    Ok(None) => skills::form_runner::bind_with(&entry, form, &all)
                        .and_then(|_| skills::form_runner::bind_effects_args(&entry, form, &all))
                        .is_ok(),
                    Err(_) => false,
                };
                let permitted = bound
                    && self
                        .forms
                        .may_or_linking(tree, &audiences, &|_| None, body, *node, &entry, form)
                        .is_ok();
                if permitted
                    && let Err(e) = crate::needs::check(
                        tree,
                        bodies.as_deref(),
                        &self.kinds,
                        body,
                        *node,
                        &entry,
                        form,
                        &all,
                        now,
                    )
                    .and_then(|()| {
                        crate::needs::hand_reach(
                            tree, &entry, form, &all, body, body_at, *node, more,
                        )
                    })
                    .and_then(|()| {
                        // #8375: a put or a take at a place of the thing's slot that no point a body works from there
                        // brings within an arm of its shoulder is refused `place-out-of-reach`, before any walk.
                        let build = bodies
                            .as_deref()
                            .and_then(|b| b.runner.controller.build(body))
                            .unwrap_or(sim::slots::STANDARD_BUILD);
                        match skills::form_runner::bind_effects_args(&entry, form, &all) {
                            Ok(effects) => {
                                let held = held_grips(&self.kinds, tree, &effects);
                                sim::slots::hand_places::check_hand_places(
                                    tree,
                                    *node,
                                    &entry,
                                    &effects,
                                    &|t| held.get(&t).cloned().unwrap_or_default(),
                                    build,
                                )
                            }
                            Err(_) => Ok(()),
                        }
                    })
                {
                    first.get_or_insert(e);
                    continue;
                }
            }
            // #7365: a form whose walk point no body reaches, as the start worked it out and its clients read it, is
            // refused by that reason's name before any walk, never `souls:no-way` after one, while the thing is where
            // it was judged.
            // The fact is judged for a standard body: a body of another class is left to its own walk, unless the
            // listing is proved for every class (#7681: read off the place-classes fact).
            let standard = bodies
                .as_deref()
                .and_then(|b| b.runner.controller.build(body))
                .is_none_or(|b| b.size == replica::kinds::sizes::Size::Standard);
            if (standard || self.no_reach.all_classes(*node, form))
                && !self.forms.known(intent.id)
                && let Some(e) = self.no_reach.refusal(tree, *node, form)
            {
                first.get_or_insert(e);
                continue;
            }
            // A form's code hatch (F8, #3713) checks the act before any walk, and its answered fields are written
            // with the form's effects, in place of the form's own sets of those fields.
            let hatched = match self.hatch_sets(tree, *node, &entry, form, &all) {
                Ok(h) => h,
                Err(e) => {
                    first.get_or_insert(e);
                    continue;
                }
            };
            let was = match thing {
                Some(t) => self.toward.insert(body, t),
                None => self.toward.remove(&body),
            };
            // A move made toward its thing argument (`bow_to toward=<Soul>`, `point toward=`) is made facing it: the
            // body turns to it first, as a walk's end turns it (trial of 25 Nov: a bow to a Soul faced away from it). Only
            // a new act turns it: one the forms hold already is its run or its receipt.
            if let (Some(t), Some(b)) = (thing, bodies.as_deref_mut())
                && !self.forms.known(intent.id)
                && moves_toward(&entry, form)
            {
                b.face_to(tree, body, t);
            }
            // F3's reservation is a link from the body: until bodies are nodes of the tree, a form reserves nothing.
            if tree.handle(body).is_none() {
                self.forms.shared(*node);
            }
            let audiences = BTreeMap::<Id, BTreeSet<Id>>::new();
            // #8567: the grips of what the form puts or takes, read here, where the kinds are.
            let held = skills::form_runner::bind_effects_args(&entry, form, &all)
                .map(|effects| held_grips(&self.kinds, tree, &effects))
                .unwrap_or_default();
            if let Some((key, on, name, needs)) = to_spot {
                let at = self.with(tree, bodies.as_deref_mut(), tick, |_, w| {
                    w.reach.spot_beside(body, on, &needs)
                });
                on_spot = at.is_some();
                to_stand = at.map(|at| (key, on, name, at));
            }
            let r = self.with(tree, bodies.as_deref_mut(), tick, |forms, w| {
                if !picked
                    && hatched.is_none()
                    && args.things.is_empty()
                    && args.slots.is_empty()
                    && args.values.is_empty()
                {
                    return forms.commit(
                        w,
                        &audiences,
                        &|_| None,
                        body,
                        *node,
                        &entry,
                        form,
                        intent,
                        limits(),
                        now,
                    );
                }
                // Thing, slot and value arguments (F4, C12, C24, C25): bound here, as `Forms::commit` binds none yet.
                let mut steps = skills::form_runner::bind_with(&entry, form, &all)?;
                // An approach to a move at the thing argument walks to that thing (#6980).
                if let Some(t) = thing {
                    sim::reach::approach_argument(&mut steps, t);
                }
                sim::forms::Forms::to_role_place(w, body, *node, &entry, form, &mut steps);
                if let Some((key, thing, stand, from)) = &to_stand {
                    for s in &mut steps {
                        if let skills::form_runner::Step::WalkTo { point, at, on: Some(on), approach: false, .. } = s
                            && *on == *thing
                            && point.as_str() == key
                        {
                            (*point, *at) = (stand.clone(), *from);
                        }
                    }
                }
                let mut effects = skills::form_runner::bind_effects_args(&entry, form, &all)?;
                // #8375: a put or take walks to the stand point that reaches its place, the one the check above found.
                let build = w.controller.build(body).unwrap_or(sim::slots::STANDARD_BUILD);
                let grips = |t: Id| held.get(&t).cloned().unwrap_or_default();
                sim::slots::hand_places::aim_walk(w.tree, *node, &entry, &effects, &grips, build, &mut steps)?;
                if let Some(end) = own_end.and_then(|p| into_frame(w.tree, *node, p))
                    && let Some((_, at)) = own_walk(&mut steps)
                {
                    *at = end;
                }
                if let Some(sets) = hatched {
                    effects.retain(|e| {
                        !matches!(e, skills::form_runner::Effect::Set { field, .. }
                            if sets.iter().any(|s| matches!(s, skills::form_runner::Effect::Set { field: f, .. } if f == field)))
                    });
                    effects.extend(sets);
                }
                forms.may_or_linking(w.tree, &audiences, &|_| None, body, *node, &entry, form)?;
                // A slot of another thing is checked as `Forms::commit` checks it (E14): no body, nothing private
                // to another, a slot its kind declares or a seat the world holds.
                forms.other_slots(w, body, &entry, form, &all)?;
                forms.needs_held(intent.id, &entry, form);
                forms.start(w, body, *node, intent, steps, effects, Limits { on_spot, ..limits() }, now)
            });
            match r {
                Ok(a) => {
                    if let Asked::Started(run) | Asked::Running(run) = a {
                        self.runs.insert(run, intent.id);
                    }
                    if let Asked::Started(_) = a {
                        match bodies.as_deref().and_then(|b| walk_driver(b, body)) {
                            Some(d) => self.beside.insert(body, d),
                            None => self.beside.remove(&body),
                        };
                    }
                    if let Asked::Started(_) = a
                        && let Some(t) = tie_of(&entry, form, &all, *node, soul)
                    {
                        // A tie of another thing whose seat the body still holds ends when it leaves that seat.
                        if let Some(old) = self.ties.insert(body, t)
                            && old.node != *node
                            && old.seated
                        {
                            self.displaced.push((body, old));
                        }
                        self.away_stood.remove(&body);
                    }
                    return Ok(a);
                }
                Err(e) => {
                    // A refused act leaves the body's run as it was.
                    match was {
                        Some(t) => self.toward.insert(body, t),
                        None => self.toward.remove(&body),
                    };
                    first.get_or_insert(e);
                }
            }
        }
        Err(first.unwrap_or_else(|| refusal("no_candidate", "")))
    }

    /// The Soul's leave: the run on `body` ends `left` at its next stable moment; or, when `intent` names the act
    /// waiting on that run (#4187), that act alone ends `left` and never starts.
    pub fn leave(
        &mut self,
        tree: &Tree,
        bodies: Option<&mut Bodies>,
        body: Id,
        intent: Option<Id>,
        now: Micros,
    ) {
        let _ = self.with(tree, bodies, 0, |forms, w| {
            forms.leave(w, body, intent, now)
        });
    }

    /// The clock committed this form's effects with their maps, or refused them; resume its hand boundary.
    pub fn committed(
        &mut self,
        tree: &Tree,
        bodies: Option<&mut Bodies>,
        intent: Id,
        result: R<()>,
        now: Micros,
    ) {
        self.with(tree, bodies, 0, |forms, w| {
            forms.committed(w, intent, result, now)
        });
    }

    /// #8354: the effects a tick committed at world time `now`, `tree` as they left it: the parts they turned, drawn
    /// turning for as long as their looks say, which walks keep out of ([`crate::swing::Turning`]).
    pub fn turned(&mut self, tree: &Tree, effects: &[Effect], now: Micros) {
        self.turning.committed(&self.kinds, tree, effects, now);
    }

    /// The forms' part of a tick at world time `now`: their walks, each one that stalled ended [`BLOCKED`] (C21), then
    /// every timer of theirs due by `now`.
    pub fn tick(&mut self, tree: &Tree, bodies: Option<&mut Bodies>, tick: u64, now: Micros) {
        self.fired.clear();
        self.turning.start(&self.kinds, tree);
        self.turning.expire(now);
        let mut bodies = bodies;
        if let Some(b) = bodies.as_deref_mut()
            && let Some(drawn) = self.turning.changed()
        {
            b.turning = drawn;
        }
        self.judge_makes(bodies.as_deref());
        if !self.timed {
            self.timed = true;
            self.timers_from_state(tree);
        }
        let timers = self.timers.keys().copied().collect::<BTreeSet<Id>>();
        let mut watch = std::mem::take(&mut self.watch);
        let mut blocked = Vec::new();
        // Intents rule 10 (0.134 I4): a Soul's own walk replaces its open run. In the run's walk its claim on the legs
        // ends the run (`claim-taken`); a hand move holds no legs, so the run is left, at the move's next phase end
        // (its contact or its end: never mid-contact). A run started beside a walk of its Soul's (a point while walking)
        // is left only by a newer walk (#4171): before, the walk it was sent during left it at its first phase end.
        let walking: Vec<Id> = bodies.as_deref().map_or_else(Vec::new, |b| {
            b.runner
                .running_bodies()
                .into_iter()
                .filter(|body| {
                    self.forms.in_hand_move(*body)
                        && walk_driver(b, *body) != self.beside.get(body).copied()
                })
                .collect()
        });
        let mut stalled = Vec::new();
        // Each walk ended blocked: the body and its leg's end (#7637).
        let mut stopped: Vec<(Id, [i64; 2])> = Vec::new();
        let mut approached = std::mem::take(&mut self.approached);
        let made_way = self.made_way.clone();
        let fired = self.with(tree, bodies.as_deref_mut(), tick, |forms, w| {
            for body in walking {
                let _ = forms.leave(w, body, None, now);
            }
            forms.tick(w, now);
            let asked = std::mem::take(&mut *w.geometry.asked.borrow_mut());
            watch.keep(&asked.keys().copied().collect(), now);
            for (body, (node, here, aim, to)) in asked {
                // Its walk, by run and step: legs set aside resume only within it (#7686).
                let step = forms.at(body).unwrap_or(0);
                let approaching = forms.approaching(body);
                watch.walk(body, [forms.run_of(body).unwrap_or(0), step as u64]);
                if !watch.seen(body, here, aim, to, now) {
                    continue;
                }
                // The only way blocked (A2-3's rule): a form's walk that stalls has the still bodies on its line
                // stepped aside once, below, before it ends `walk.blocked`.
                if !made_way.contains(&(body, step)) {
                    stalled.push((body, step, node, here, to));
                } else if forms.stall(w, body, BLOCKED, now) {
                    blocked.push((body, blocker(w.tree, node, here)));
                    if approaching {
                        approached.insert(body);
                    }
                    // Its walk is over: a later one starts a watch of its own, none of this one's legs set aside.
                    watch.forget(body);
                    stopped.push((body, to));
                }
            }
            let mut fired = Vec::new();
            while let Some(t) = w.due.fire(now) {
                if !forms.fire(w, &t) && timers.contains(&t.id) {
                    fired.push(t);
                }
            }
            fired
        });
        for (body, step, node, here, to) in stalled {
            self.made_way.insert((body, step));
            let aside = bodies
                .as_deref_mut()
                .map(|b| b.make_way(body))
                .unwrap_or_default();
            if !aside.is_empty() {
                watch.forget(body);
                let at = bodies
                    .as_deref()
                    .and_then(|b| b.runner.controller.body(body))
                    .map_or(node, sim::walk::node_of);
                for (moved, from, to) in aside {
                    self.forms.out.push(crate::unstick::stepped_aside(
                        now, body, moved, at, from, to,
                    ));
                }
                continue;
            }
            let approaching = self.forms.approaching(body);
            let ended = self.with(tree, bodies.as_deref_mut(), tick, |forms, w| {
                forms
                    .stall(w, body, BLOCKED, now)
                    .then(|| blocker(w.tree, node, here))
            });
            if let Some(why) = ended {
                // Its walk is over: none of its legs set aside resume.
                watch.forget(body);
                blocked.push((body, why));
                if approaching {
                    approached.insert(body);
                }
                stopped.push((body, to));
            }
        }
        // #7637: a walk ended blocked inside another body's room steps back out of it (`Bodies::step_out_blocked`),
        // recorded by the ladder as a step aside, as a timed-out walk's is.
        if let Some(b) = bodies.as_deref_mut() {
            for (body, to) in stopped {
                let Some(y) = b.runner.controller.body(body).map(|m| m.pose.position.y) else {
                    continue;
                };
                let _ = b.step_out_blocked(body, Vec3::new(to[0], y, to[1]));
            }
        }
        // A body with no run any more keeps no step aside.
        let running: BTreeSet<Id> = self.forms.walks().keys().copied().collect();
        self.made_way
            .retain(|(b, _)| running.contains(b) || self.forms.at(*b).is_some());
        self.watch = watch;
        self.blocked.extend(blocked);
        self.approached = approached;
        for t in fired {
            self.timer_fired(tree, bodies.as_deref_mut(), &t, tick);
        }
        // The walks' crossings, carried by the town's links as the bodies' own walks are (C17), past the same queue
        // (#7273).
        let mut staged = Staged::default();
        staged.crossings.append(&mut self.forms.crossings);
        if let Some(b) = bodies
            && !staged.crossings.is_empty()
        {
            let queued = b.runner.queued();
            let _ =
                sim::host::carry_past(&staged, &mut b.runner.controller, &mut b.town, now, &queued);
        }
    }

    /// The forms' timers the tree holds (#3991): each pending timer whose node's entry has the form it names goes on
    /// the due list, as [`Acts::out`] puts one there when it is written. The tree carries them over a restart (a
    /// deploy, a sleeping world woken, effects.md rule 15) and the due list did not, so a timer pending then never fired
    /// and its thing stayed as it was (a bell ringing, a lamp lit). One already due fires in the first tick, at its
    /// due time. The sky's and the loose things' timers name no form of their node and are left to their own lists.
    fn timers_from_state(&mut self, tree: &Tree) {
        for (id, t) in tree.timers() {
            if self.timers.contains_key(id) {
                continue;
            }
            let Some((ns, form)) = t.name.as_str().split_once(':') else {
                continue;
            };
            let named = tree
                .handle(t.node)
                .and_then(|h| tree.node(h))
                .and_then(|n| entry_in(&self.kinds, tree, &n))
                .is_some_and(|e| {
                    let kind = e
                        .get("kind")
                        .and_then(Json::str)
                        .and_then(|k| k.split_once(':'));
                    kind.map_or("souls", |(k, _)| k) == ns
                        && e.get("forms").and_then(|fs| fs.get(form)).is_some()
                });
            if !named {
                continue;
            }
            let timer = Timer {
                node: t.node,
                id: *id,
                due: t.due,
                name: t.name.clone(),
            };
            if self.due.set(timer).is_ok() {
                self.timers.insert(*id, (t.node, t.name.clone()));
            }
        }
    }

    /// The forms' things made where the body stands asked since the clock last sent them (#6520): each cursor's, once
    /// (twice when its body was moved off the first plan), with the pose it is planned from and its kinds in order.
    pub fn make_asks(&mut self) -> Vec<(MakeKey, replica::pose::Pose, Vec<Name>)> {
        let mut makes = self.makes.borrow_mut();
        makes
            .asked
            .iter_mut()
            .filter(|(_, a)| !a.sent)
            .map(|(k, a)| {
                a.sent = true;
                (*k, a.pose, a.kinds.clone())
            })
            .collect()
    }

    /// A cursor's places back from the edit checker's thread, or its refusal (#6520): judged at the next tick.
    pub fn made(&mut self, key: MakeKey, checked: R<crate::setdown::CheckedMakes>) {
        self.makes.borrow_mut().back.push((key, checked));
    }

    /// At the tick's start (#6520), each plan back from the checker is judged for the run that asked, as the bodies
    /// stand now. A run no longer at that cursor (ended, a restart) has its ask and its plan dropped. A body moved off
    /// the pose it was planned from (more than a walk's [`skills::route::AT_GOAL`], or onto another node) is asked for
    /// once more; a second miss is `setdown.no-room`. Else G2's kept guard judges the bodies (lookups only): unsafe, or
    /// the checker's refusal, is the run's ending by name, and nothing is written; safe, its places are kept for its
    /// next ask.
    fn judge_makes(&mut self, bodies: Option<&Bodies>) {
        let context = self.forms.planning_context();
        let mut makes = self.makes.borrow_mut();
        let current = |k: &MakeKey| context.get(&k.body) == Some(&(k.intent, k.stage, k.step));
        makes.asked.retain(|k, _| current(k));
        makes.ready.retain(|k, _| current(k));
        // The bodies as they stand now, read only when a plan came back.
        let moving = (!makes.back.is_empty())
            .then(|| bodies.map(crate::buildsafe::moving))
            .flatten();
        for (key, checked) in std::mem::take(&mut makes.back) {
            let now = bodies.and_then(|b| b.runner.controller.body(key.body).map(|m| m.pose));
            let Some(asked) = makes.asked.get_mut(&key).filter(|a| a.sent) else {
                continue;
            };
            match judge_made(asked.pose, asked.again, now, checked, moving.as_deref()) {
                Judged::Again(pose) => {
                    asked.again = true;
                    asked.sent = false;
                    asked.pose = pose;
                }
                Judged::Plan(plan) => {
                    makes.ready.insert(key, plan);
                }
            }
        }
    }

    /// The earliest due time on the forms' due list (#3991): their timers, and their runs' moves and pauses. The world
    /// counts it with its other due lists, so it neither sleeps past a form's timer nor says it is still until later.
    pub fn next_due(&self) -> Option<Micros> {
        self.due.next_due()
    }

    /// A form's timer fired (C24): its clear is written, and its form is started on its node with the world as
    /// actor, keyed by the timer; its run or its refusal by name is kept in [`Acts::fired`]. Its needs are decided at
    /// its due time on the world's state then, as an act's are at commit (#3991): a bell already hushed is not faded
    /// again. A refusal is written as a [`TIMER_REFUSED`] entry on the thing, so why the thing never changed is seen.
    fn timer_fired(&mut self, tree: &Tree, bodies: Option<&mut Bodies>, t: &Timer, tick: u64) {
        let Some((node, form)) = self.timers.remove(&t.id) else {
            return;
        };
        // A timer the tree no longer holds went with its thing (a removal drops its timers) or was never written: it
        // has nothing to clear and no thing to write on, and an entry on a node gone would sink the tick's other world
        // entries with it.
        if !tree.timers().contains_key(&t.id) || tree.handle(node).is_none() {
            return;
        }
        self.forms.out.push(Effect {
            envelope: replica::effects::Envelope {
                sequence: 0,
                at: t.due,
                cause: replica::effects::Cause::World,
                actor: Actor::World,
                audience: replica::world_model::Audience::Everyone,
                node,
            },
            body: Body::Timers(vec![TimerRec::Clear { timer: t.id }]),
            events: None,
            rest: replica::effects::Rest::new(),
        });
        let name = form
            .as_str()
            .split_once(':')
            .map_or(form.as_str(), |(_, f)| f);
        let entry = tree
            .handle(node)
            .and_then(|h| tree.node(h))
            .and_then(|n| entry_in(&self.kinds, tree, &n).map(std::borrow::Cow::into_owned));
        let asked = match entry {
            None => Err(refusal("thing-missing", replica::world_model::show(node))),
            Some(entry) => {
                let intent = Intent {
                    id: t.id,
                    expiry: t.due,
                    actor: Actor::World,
                    digest: replica::ids::sha256(
                        &replica::encode::encode(&t.id.to_value()).unwrap_or_default(),
                    ),
                };
                let none = skills::form_runner::Args::new();
                match crate::needs::check(
                    tree,
                    bodies.as_deref(),
                    &self.kinds,
                    node,
                    node,
                    &entry,
                    name,
                    &none,
                    t.due,
                ) {
                    Err(e) => Err(e),
                    Ok(()) => self.with(tree, bodies, tick, |forms, w| {
                        let steps = skills::form_runner::bind(&entry, name)?;
                        let effects = skills::form_runner::bind_effects(&entry, name)?;
                        forms.start(w, node, node, intent, steps, effects, limits(), t.due)
                    }),
                }
            }
        };
        match &asked {
            Ok(Asked::Started(run) | Asked::Running(run)) => {
                self.runs.insert(*run, t.id);
                self.timer_runs.insert(t.id, (t.clone(), name.to_owned()));
            }
            Ok(_) => {}
            Err(e) => self.forms.out.push(timer_refused(t, node, name, e)),
        }
        self.fired.push((t.id, asked));
    }

    /// What the forms wrote, to be numbered and applied. The forms' timers set there go on the due list, and those
    /// cleared come off it (C24).
    pub fn out(&mut self) -> Vec<Effect> {
        let out = std::mem::take(&mut self.forms.out);
        self.effect_timers(&out);
        out
    }

    /// Install timers only once their effect group is accepted for writing.
    pub fn effect_timers(&mut self, effects: &[Effect]) {
        for e in effects {
            let Body::Timers(ts) = &e.body else { continue };
            for t in ts {
                match t {
                    TimerRec::Set { timer, due, name } => {
                        let set = self.due.set(Timer {
                            node: e.envelope.node,
                            id: *timer,
                            due: *due,
                            name: name.clone(),
                        });
                        if set.is_ok() {
                            self.timers.insert(*timer, (e.envelope.node, name.clone()));
                        }
                    }
                    TimerRec::Clear { timer } => {
                        if self.timers.remove(timer).is_some() {
                            let _ = self.due.clear(e.envelope.node, *timer);
                        }
                    }
                }
            }
        }
    }

    /// Entries [`Acts::out`] handed back that the world refused to write: the timers they set come off the due list.
    pub fn unwritten(&mut self, effects: &[Effect]) {
        for e in effects {
            let Body::Timers(ts) = &e.body else { continue };
            for t in ts {
                if let TimerRec::Set { timer, .. } = t
                    && self.timers.remove(timer).is_some()
                {
                    let _ = self.due.clear(e.envelope.node, *timer);
                }
            }
        }
    }

    /// Runs that started late since the last call (#4187: an act that waited on its body's posture step), each
    /// with its intent.
    pub fn started_late(&mut self) -> Vec<(Id, sim::forms::RunId)> {
        std::mem::take(&mut self.forms.late)
            .into_iter()
            .filter_map(|run| Some((*self.runs.get(&run)?, run)))
            .collect()
    }

    /// Runs that began to wait on a way out of a standing place since the last call (#7472), each with its intent and
    /// the reason, `way-out-blocked` and its words.
    pub fn waits(&mut self) -> Vec<(Id, sim::forms::RunId, String)> {
        std::mem::take(&mut self.forms.waits)
            .into_iter()
            .filter_map(|(run, r)| Some((*self.runs.get(&run)?, run, r.detail)))
            .collect()
    }

    /// Runs that ended since the last call: each one's intent, its ending's name and, for [`BLOCKED`], what blocked
    /// its walk, or for a step the world refused, the refusal's words (a move out of reach: how far, what reach).
    pub fn ended(&mut self) -> Vec<(Id, String, Option<String>)> {
        self.short.clear();
        std::mem::take(&mut self.forms.ended)
            .into_iter()
            .filter_map(|e| {
                let why = self.blocked.remove(&e.body);
                let approach = self.approached.remove(&e.body);
                let why = why.filter(|_| e.how.as_str() == BLOCKED).or(e.why);
                let id = self.runs.remove(&e.run)?;
                self.timer_runs.remove(&id);
                // Known still: an effect of it is in the log.
                if approach && e.how.as_str() == BLOCKED && !self.forms.known(id) {
                    self.short.insert(id);
                }
                Some((id, e.how.as_str().to_owned(), why))
            })
            .collect()
    }

    /// Whether `intent`'s run, one of those the last [`Acts::ended`] gave, was cut short on its way: its approach walk
    /// ended [`BLOCKED`] before any effect of it, so another thing may be tried for it (#8276).
    pub fn stopped_short(&self, intent: Id) -> bool {
        self.short.contains(&intent)
    }

    /// A timer's run whose entries the world refused to write at `at` (#3991): the [`TIMER_REFUSED`] entry naming why,
    /// on its thing, when `id` is a timer's run still going; none for any other.
    pub fn timer_unwritten(&self, id: Id, e: &Refusal, at: Micros) -> Option<Effect> {
        let (t, form) = self.timer_runs.get(&id)?;
        let mut entry = timer_refused(t, t.node, form, e);
        entry.envelope.at = at;
        Some(entry)
    }
}

/// F2's intent for a world intent: its id, its expiry, its actor and its bytes' digest.
pub fn intent(id: Id, expiry: Micros, actor: Actor, bytes: &[u8]) -> Intent {
    Intent {
        id,
        expiry,
        actor,
        digest: replica::ids::sha256(bytes),
    }
}

#[cfg(test)]
mod gateway_walk_tests {
    use super::*;

    #[test]
    fn a_gateway_walks_route_time_includes_margin_and_links_with_no_ceiling() {
        let walk = crate::bodies::WALK;
        // 10 s of walking, 5 s of margin, and the ladder's 15 s climb (0.133 N1).
        assert_eq!(walk_span(14_000, 0, walk), 30_000_000);
        assert_eq!(walk_span(14_000, 2, walk), 40_000_000);
        assert!(walk_span(20_000, 0, walk) > 14_000_000);
        assert!(walk_span(70_000, 0, walk) >= 75_000_000);
        // A 600 m route is not capped at the old 180 s: 429 s of walking, plus half again.
        assert!(walk_span(600_000, 0, walk) > 600_000_000);
        assert_eq!(walk_span(u64::MAX, usize::MAX, walk), Micros::MAX);
    }

    #[test]
    fn a_gateway_walks_expected_time_is_its_route_at_its_gait_with_no_margin() {
        // #6621: 14 m at walking pace is 10 s expected; its deadline is 30 s.
        let walk = crate::bodies::WALK;
        assert_eq!(travel_time(14_000, walk), 10_000_000);
        assert!(travel_time(14_000, walk) < walk_span(14_000, 0, walk));
        assert!(
            travel_time(140_000, crate::bodies::speed(Some("run"))) < travel_time(140_000, walk)
        );
        assert_eq!(travel_time(u64::MAX, 0), Micros::MAX);
    }

    #[test]
    fn trial_0137_a_run_is_told_less_time_than_a_walk_for_the_same_way() {
        // 140 m: 100 s walking, 50 s margin, 15 s ladder. A run's 35 s and 17.5 s margin are under the walking time,
        // so it is given the 100 s a run held to walking pace takes, and the ladder's 15 s.
        let span = |gait: Option<&str>| walk_span(140_000, 0, crate::bodies::speed(gait));
        assert_eq!(span(None), 165_000_000);
        assert_eq!(span(Some("run")), 115_000_000);
        assert!(span(Some("jog")) < span(None) && span(Some("run")) <= span(Some("jog")));
        assert!(
            span(Some("wade")) > span(None),
            "a slower gait is given more"
        );
    }
}

#[cfg(test)]
mod number_tests {
    use super::*;

    /// #3703: a whole number a form takes as an int or a duration is a value; any other names a slot.
    #[test]
    fn whole_numbers_a_form_takes_as_counts_are_values_and_others_slots() {
        let entry = replica::rules::json::parse(
            r#"{"forms":{"post":{"takes":{"start":{"type":"duration"},"n":{"type":"int"},"spot":{"type":"slot"}}}}}"#,
        )
        .expect("an entry");
        let given = BTreeMap::from([
            ("start".to_owned(), 1_800_000_000_000_000u64),
            ("n".to_owned(), 3),
            ("spot".to_owned(), 2),
            ("other".to_owned(), 1),
        ]);
        let (counts, slots) = numbers(&entry, "post", &given);
        assert_eq!(
            counts,
            skills::form_runner::Args::from([
                ("n".to_owned(), skills::form_runner::Arg::Int(3)),
                (
                    "start".to_owned(),
                    skills::form_runner::Arg::Int(1_800_000_000_000_000)
                ),
            ])
        );
        assert_eq!(
            slots,
            BTreeMap::from([("other".to_owned(), 1), ("spot".to_owned(), 2)])
        );
        // A number past i64 stays a slot number, refused there by name.
        let huge = BTreeMap::from([("n".to_owned(), u64::MAX)]);
        assert_eq!(numbers(&entry, "post", &huge).1, huge);
    }
}

#[cfg(test)]
mod aim_tests {
    use super::*;

    /// #5883 review: walkers to one standing slot of several places join one after another, and a holder leaves while
    /// two of them walk. Each keeps the place it was first given for its whole walk (its route is fixed when the walk
    /// begins); no two are given one place; a later walker takes the lowest place no walker has and no body stands on.
    #[test]
    fn i5883_each_walker_keeps_its_place_through_staggered_joins_and_a_leave() {
        let id = |n| Id::new(Scope([0x58; 16]), n).unwrap();
        let (floor, other) = ((id(100), 1), (id(101), 1));
        let (e, c, d, f) = ((id(1), 0), (id(3), 0), (id(4), 0), (id(5), 0));
        let mut aims = BTreeMap::new();
        let none = |_: u32, _: Id| false;
        let all: Vec<u32> = (0..8).collect();
        // a holder stands in place 0: C walks in and is given 1, then D joins (staggered) and is given 2
        let held = &all[1..];
        assert_eq!(
            aim_places(&mut aims, floor, &[c], held, &none),
            vec![(c, 1)]
        );
        assert_eq!(
            aim_places(&mut aims, floor, &[c, d], held, &none),
            vec![(c, 1), (d, 2)]
        );
        // the holder leaves while both walk: place 0 is free again, and neither is moved off its place
        assert_eq!(
            aim_places(&mut aims, floor, &[c, d], &all, &none),
            vec![(c, 1), (d, 2)]
        );
        // E (a lower id) joins after: the lowest place no walker has, not C's
        assert_eq!(
            aim_places(&mut aims, floor, &[e, c, d], &all, &none),
            vec![(e, 0), (c, 1), (d, 2)]
        );
        // C is handed in (its place held, it walks no more): the others keep theirs; F is given the next place no body
        // stands on (someone stands on 3)
        aims.remove(&c);
        let held: Vec<u32> = all.iter().copied().filter(|&k| k != 1).collect();
        let on3 = |k: u32, _: Id| k == 3;
        assert_eq!(
            aim_places(&mut aims, floor, &[e, d, f], &held, &on3),
            vec![(e, 0), (d, 2), (f, 4)]
        );
        // a walker now bound for another seat is given a place there, not its old one
        assert_eq!(
            aim_places(&mut aims, other, &[f], &all, &none),
            vec![(f, 0)]
        );
        assert_eq!(aims[&f], (other.0, other.1, 0));
        // no free place: no aim
        assert_eq!(
            aim_places(&mut BTreeMap::new(), floor, &[f], &[], &none),
            vec![]
        );
    }
}

#[cfg(test)]
mod tests;
