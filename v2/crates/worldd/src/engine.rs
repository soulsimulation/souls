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
//! A served world reads its activity kinds from its entries (`crate::activity_kinds`) and births its Souls'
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

mod carry_room;
mod fit_room;
mod holding_stance;
mod lift_room;
mod raise;
/// The steps a joined activity's members are given, from its entry and the world (the fifth order).
#[path = "steps.rs"]
pub mod steps;
mod turning;

type R<T> = Result<T, Refusal>;

fn refusal(name: &'static str, detail: impl Into<String>) -> Refusal {
    Refusal {
        name,
        detail: detail.into(),
    }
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

/// What crew `activity`'s node says of a load the world set down (#5665, `sim::activity::carry::F_SET_DOWN`): the load
/// and why, if it says so.
fn set_down_of(tree: &Tree, activity: Id) -> Option<(Id, String)> {
    let n = tree.handle(activity).and_then(|h| tree.node(h))?;
    match n.fields().get(&sim::activity::carry::F_SET_DOWN)? {
        Value::Array(v) => match v.as_slice() {
            [load, Value::Text(why)] => Some((read_id(load).ok()?, why.as_str().to_owned())),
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
    // The kind's load with the two ends' grip height, retained across the deferred write.
    Option<Load>,
    // An unseat (`part:unseat`): its way out of the slot goes at a set-in's pace (#5067).
    bool,
    // Held straight up where it rested (#6152, `assembly::Taken::held`), else brought to its carriers' middle.
    bool,
);

/// A carrying ground's fixed geometry and what it was read at (0.135 C7, [`Engine`]'s `fixed`): the walkers' ground
/// versions, and the carries on it, each by its activity and when it began; the geometry with its seated parts
/// (#5571, [`with_seated`]), and those parts alone.
type FixedRead = (sim::ground::Versions, Vec<(Id, Micros)>, Fixed, Seated);

/// How a crew held its part as a seating's track took it up ([`Engine`]'s `set_held`): the load as it was held, its
/// node's offset off its carriers (`Carry::held`) and whether it was lifted by its side holds (`Carry::across`).
type SetHeld = (Load, Option<(Vec3, replica::pose::Quat)>, bool);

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
}

/// The parts seated on `ground` ([`Seated`]): every node riding a slot its parent gives a point for, not carried and
/// with no boxes of its own or only its kind's bounds box, as a live place gives it ([`bounds_box`], #6022), whose
/// kind `loads` states. Keep low boxes too, as the load can hang below its carriers’ walking height.
fn seated(
    tree: &Tree,
    loads: &BTreeMap<String, Load>,
    ground: Id,
    level: Option<i64>,
) -> Result<Seated, String> {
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
            if !pointed {
                continue;
            }
            let Some(l) = loads.for_kind(n.kind().as_str()) else {
                continue;
            };
            // A part placed live keeps its kind's bounds box as its boxes (#6022): still a seated part here, so a
            // crew walk is held up before it. Any other boxes (an empty list, a creator's thin box) mean what they say.
            if n.fields().get(&F_SOLIDS).is_some_and(|s| !bounds_box(s, l)) {
                continue;
            }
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
            // #8766: on a floor, from the floor's own surface, as its fixed geometry is ([`Fixed::level`]).
            let g = level.unwrap_or_else(|| Terrain::ground(terrain.as_ref(), mid.x, mid.z, y0));
            if y1 <= g {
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
    })
}

/// Whether a node's boxes (field 12's rows, `[cx, cz, hx, hz, yaw, y0, y1]` mm) are exactly its kind's bounds box, the
/// one row a creator's live place adds for a thin load (`sim::ground::scene::solids_for_entry`, #6022):
/// `[0, 0, w/2, d/2, 0, 0, h]` of `load`'s bounds. Used by [`seated`] alone.
fn bounds_box(solids: &Value, load: &Load) -> bool {
    let Value::Array(rows) = solids else {
        return false;
    };
    let mm = |v: &Value| match v {
        Value::Uint(u) => i64::try_from(*u).ok(),
        Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    };
    let want = [
        0,
        0,
        load.half.x / 1000,
        load.half.z / 1000,
        0,
        0,
        2 * load.half.y / 1000,
    ];
    matches!(&rows[..], [Value::Array(r)] if r.len() == 7
        && r.iter().zip(want).all(|(v, w)| mm(v) == Some(w)))
}

/// `fixed` with the boxes of the parts seated on its ground (#5571): what a carried load must not meet.
fn with_seated(fixed: &Fixed, seated: &Seated) -> Fixed {
    fixed.with(&seated.fixed.quads, &seated.fixed.heights)
}

/// The fixed geometry of `ground` with the parts seated on it (#5571), and those parts alone.
fn fixed_seated(
    tree: &Tree,
    loads: &BTreeMap<String, Load>,
    ground: Id,
) -> Result<(Fixed, Seated), String> {
    let fixed = Fixed::of(tree, ground)?;
    let s = seated(tree, loads, ground, fixed.level())?;
    Ok((with_seated(&fixed, &s), s))
}

/// Why a crew stood through a tick of the controller with its load (#6300): its load's step was refused, what the
/// refusal says, and the way refused (where its outline's ends were, where the step would have them, and its
/// carriers' floor) when the refusal is the ground's.
struct Held {
    said: String,
    way: Option<(Ends, Ends, i64)>,
}

/// One step of a carry's load with its carriers at `front` and `back` at `at` (#6300), taken ([`Carry::stage`]) or
/// refused. Every refusal holds the crew where it stood: one into its ground's fixed geometry with the way refused,
/// any other (a pose that cannot be made, `carry-pose`) with its name, so no step of the bodies is ever kept without
/// the load's.
fn joint_step(
    carry: &mut Carry,
    at: Micros,
    (front, back): (Vec3, Vec3),
    fixed: &Fixed,
) -> Option<Held> {
    let r = carry.stage(at, front, back, fixed).err()?;
    if r.name == "carry-load-blocked" || r.name == "carry-geometry" {
        let to = ([front.x, front.z], [back.x, back.z]);
        let to = carry.held_ends(to).unwrap_or(to);
        let way = carry.ends().ok().flatten().map(|from| (from, to, front.y));
        return Some(Held {
            said: r.detail,
            way,
        });
    }
    Some(Held {
        said: format!("its step could not be taken ({}: {})", r.name, r.detail),
        way: None,
    })
}

/// Writes the sample of a step `carry`'s crew took with it at a tick of the controller before it broke off (#6300):
/// it is set down from where they had it. A lift whose last sample that was is still a lift broken off: it goes back
/// along its track.
fn write_before_break(carry: &mut Carry, tree: &mut Tree, now: Micros) {
    let Some(s) = carry.staged else {
        return;
    };
    if let Err(r) = carry.write_staged(tree, now) {
        eprintln!("worldd: a carry's sample was not written: {r}");
    }
    if let (None, Some(h)) = (carry.hoist, s.lift) {
        carry.hoist = Some(sim::activity::carry::Hoist {
            to: s.node,
            at: s.sample,
            ..h
        });
    }
}

/// The carries in the controller's tick (#6300, [`Engine::joint`]): a crew's bodies' steps and its load's step are
/// taken together or not at all, at every tick the bodies catch up, so a load its ground's fixed geometry stops never
/// leaves its carriers a step ahead of it. Each crew is its carry's two carriers and its sides. A crew held stands
/// until the engine's tick, which stops its carry by the same name as ever (`souls:carry-blocked`) from where the
/// load is. A carry on its way down, or kept from a break-off, is no crew: it never steps.
pub struct CarryJoint<'a> {
    e: &'a mut Engine,
    live: &'a Tree,
    loads: BTreeMap<Id, (Id, Option<carry_room::Sweep>)>,
}

impl sim::controller::Joint for CarryJoint<'_> {
    fn crews(&mut self, _: Micros) -> Vec<(Id, Vec<Id>)> {
        let e = &*self.e;
        // Sample before the first crew moves. Unprocessed and refused crews
        // still occupy their old material pose in either admission order.
        self.loads.clear();
        // A landing prepared on a copy still occupies the live slot until commit.
        for (&key, carry) in e.carries.iter().chain(&e.carry_landings) {
            let pose = carry
                .staged
                .map(|s| s.sample)
                .or_else(|| carry.hoist.map(|h| h.at))
                .or_else(|| carry.track.last().map(|&(_, p, q)| (p, q)))
                // A restart can leave a load waiting for its landing without any live track.
                .or_else(|| e.kept.get(&key)?.1.map(|(pose, _)| pose));
            let sweep = pose.and_then(|p| carry_room::Sweep::held(self.live, carry, [p; 2]));
            self.loads.insert(key, (carry.ground, sweep));
        }
        e.carries
            .iter()
            .filter(|(a, carry)| !carry.lowering() && !e.kept.contains_key(a))
            .map(|(a, carry)| {
                let members = e.activities.members(*a).unwrap_or(&[]);
                let mut bodies: Vec<Id> = members.iter().take(2).map(|m| m.body).collect();
                bodies.extend(carry.sides.iter().map(|s| s.0));
                (*a, bodies)
            })
            .chain(e.asm.iter().flat_map(|asm| asm.fitting()).map(|(key, s)| {
                let sweep = e.set_held.get(&key).and_then(|(load, ..)| {
                    fit_room::sweep(self.live, key, s, load, [s.checked.1; 2])
                });
                self.loads.insert(key, (s.ground, sweep));
                (key, s.workers())
            }))
            // Each standing holder has a separate, short world track. Use its body as
            // key so another holder finishing or leaving cannot stop this one.
            .chain(
                e.stance_face
                    .iter()
                    .filter(|(_, s)| !s.arrived())
                    .map(|(&body, _)| (body, vec![body])),
            )
            .collect()
    }

    fn steer(
        &mut self,
        c: &Controller,
        controls: &mut [(Id, sim::controller::Driver, replica::pose::ControllerInput)],
        at: Micros,
        order: &dyn Fn(Id) -> Option<Id>,
    ) {
        let e = &mut *self.e;
        e.passes
            .retain(|key, p| e.led.get(key).is_some_and(|l| l.walk == p.walk));
        for (key, led) in &e.led {
            let Some((_, _, input)) = controls.iter_mut().find(|v| v.0 == led.front) else {
                continue;
            };
            let Some(carry) = e.carries.get(key) else {
                continue;
            };
            if order(led.front) != Some(led.walk)
                || led.turn.is_some()
                || carry.lifting()
                || carry.lowering()
                || carry.held.is_some()
                || input.velocity == Vec3::ZERO
            {
                continue;
            }
            let Some([a, b, ..]) = e.activities.members(*key) else {
                continue;
            };
            if led.front != a.body || c.carried(a.body) || c.carried(b.body) {
                continue;
            }
            if !e.passes.contains_key(key)
                && let Some(pass) = carry_room::Pass::new(c, carry, *led, b.body, at)
            {
                e.passes.insert(*key, pass);
            }
            if let Some(pass) = e.passes.get_mut(key)
                && let Some(v) = pass.velocity(c, a.body, input.velocity, at)
            {
                input.velocity = v;
            }
        }
    }

    fn has_obstacles(&self) -> bool {
        !self.loads.is_empty()
    }

    fn passes(&self, c: &Controller, step: [sim::mover::Body; 2]) -> bool {
        self.loads.iter().all(|(&key, (ground, sample))| {
            let Some(carry) = self
                .e
                .carries
                .get(&key)
                .or_else(|| self.e.carry_landings.get(&key))
            else {
                // A part in a fit or its return is no longer an ordinary carry.
                let Some((_, fit)) = self
                    .e
                    .asm
                    .iter()
                    .flat_map(|a| a.fitting())
                    .find(|(k, _)| *k == key)
                else {
                    return false;
                };
                let workers = fit.workers().into_iter().filter(|&id| c.body(id).is_some());
                return sample
                    .as_ref()
                    .is_some_and(|sweep| sweep.passes(self.live, *ground, c, step, workers));
            };
            let members = self.e.walk_carriers(carry, c);
            sample
                .as_ref()
                .is_some_and(|sweep| sweep.passes(self.live, *ground, c, step, members))
        })
    }

    fn admit(
        &mut self,
        key: Id,
        at: Micros,
        controller: &Controller,
        path: &dyn Fn(Id) -> Option<[sim::mover::Body; 2]>,
    ) -> bool {
        let e = &mut *self.e;
        if let Some((load, ..)) = e.set_held.get(&key)
            && let Some(asm) = e.asm.as_mut()
            && let Some(step) = asm.fit_step(key, at)
        {
            let reversing = e.walk_back.iter().any(|(a, ..)| *a == key);
            let ground = step.0.ground;
            let workers = step.0.workers();
            let moving = workers
                .into_iter()
                .filter(|&id| controller.body(id).is_some());
            let clear = carry_room::avoids(&self.loads, key, self.live, controller, path, moving);
            let Some(sweep) = fit_room::Fit::new(self.live, controller, key, load).advance(
                path,
                step,
                at,
                !reversing && clear,
            ) else {
                return false;
            };
            self.loads.insert(key, (ground, Some(sweep)));
            return true;
        }
        if let Some(stance) = e.stance_face.get_mut(&key) {
            let walls = e.fixed.get(&stance.ground).map(|(_, _, fixed, _)| fixed);
            return stance.admit(self.live, controller, walls, &self.loads, path);
        }
        e.joint_asked.insert(key);
        // Held at an earlier tick of this step: it stands until the engine's tick stops its carry.
        if e.joint_held.contains_key(&key) {
            return false;
        }
        let Some(carry) = e.carries.get_mut(&key) else {
            return true;
        };
        let crew = e
            .activities
            .members(key)
            .unwrap_or_default()
            .iter()
            .take(2)
            .map(|m| m.body)
            .chain(carry.sides.iter().map(|s| s.0));
        if !carry_room::avoids(&self.loads, key, self.live, controller, path, crew) {
            carry.hold_lift(at);
            return false;
        }
        let stands = |b: Id| path(b).and_then(|[_, m]| feet(&m));
        // A carrier or a side with no body, or carriers drifted apart: the engine's tick this same tick breaks the
        // carry off by its own rules (`souls:partner-left`, `souls:carriers-apart`), its load set down from its last
        // sample, written; no step of the load is taken here, and none is checked there.
        let (ends, f, k) = match e.activities.members(key) {
            Some([f, k, ..]) => match (stands(f.body), stands(k.body)) {
                (Some(front), Some(back)) => ([f.body, k.body], front, back),
                _ => return true,
            },
            _ => return true,
        };
        let mut sides = BTreeMap::new();
        for (b, _) in &carry.sides {
            match stands(*b) {
                Some(at) => sides.insert(*b, at),
                None => return true,
            };
        }
        let apart = carry.stretched(f, k) || carry.side_apart(f, k, &sides).is_some();
        // A temporary body obstruction holds the entire step, without staging a sample or
        // breaking the grip. The load stands through a break-off, but the bodies still need room.
        let sample = (!apart).then(|| {
            carry
                .node_at(f, k)
                .and_then(|node| carry.step_samples(at, node))
        });
        if !carry_room::clear(
            self.live,
            controller,
            path,
            carry,
            ends,
            sample.as_ref().and_then(|r| r.as_ref().ok()),
            (&e.loads, &e.grips),
        ) {
            carry.hold_lift(at);
            return false;
        }
        if apart {
            return true;
        }
        // Its ground's geometry is not read: nobody steps into what is not known. The engine's tick stops the carry.
        let Some((_, _, fixed, _)) = e.fixed.get(&carry.ground) else {
            return false;
        };
        match joint_step(carry, at, (f, k), fixed) {
            None => {
                let sweep = sample
                    .and_then(Result::ok)
                    .and_then(|poses| carry_room::Sweep::held(self.live, carry, poses));
                self.loads.insert(key, (carry.ground, sweep));
                true
            }
            Some(held) => {
                e.joint_held.insert(key, held);
                false
            }
        }
    }
}

/// The engine's systems, with their own due list, moves and minter.
pub struct Engine {
    /// The world's step length, µs, as its bodies are stepped, given at each tick and act: a turn's walks are checked
    /// in it ([`Engine::turn_act`], #7758). `None` until given.
    pub(crate) controller_tick: Option<Micros>,
    /// #8305: the start of the newest tick due by the clock as this tick began, when the clock gives one (the world's
    /// own reading on a free-running clock, the recording's in a replay); given at each tick. See [`Engine::opened`].
    pub(crate) newest_due: Option<Micros>,
    /// #8305: where a wait of this tick was counted from, when that is past the tick's own start: the world takes it
    /// and tells the recorder (its `Late` input).
    pub(crate) counted_late: Option<Micros>,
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
    held_boxes: BTreeSet<String>,
    /// #7136: the kinds whose entry states a load, grips or a raise that does not read, each its `entry.unread`.
    unread: BTreeMap<String, Refusal>,
    /// Each load's grips by its entry's point names, by plain kind (#5067, [`grips::grips_of`]).
    grips: BTreeMap<String, Vec<Grip>>,
    /// The parts that are raised about a foot, by plain kind (#5067, `sim::activity::carry::raise::Spec`), and each
    /// crew's part on its way up or down ([`raise`]).
    raise_specs: BTreeMap<String, sim::activity::carry::raise::Spec>,
    raising: BTreeMap<Id, raise::Raising>,
    /// #5378: (crew, Soul) pairs whose gone member still holds the crew's part up alone, already said
    /// (`souls:hold-kept`): since when its client has been away, and the crew's members then.
    kept_named: BTreeMap<(Id, Id), (Micros, usize)>,
    /// #7320: the Souls of a withdrawn kind's activity kept holding a part alone (their leave would drop it), by
    /// (activity, Soul), with how many members it had then: named once, and asked again when its crew changes.
    withdraw_kept: BTreeMap<(Id, Id), usize>,
    /// Each crew's side carriers and their places while its part is on a seating's track (#5067): its carry, taken up
    /// again when the part comes back, keeps them.
    set_sides: BTreeMap<Id, Vec<(Id, [i64; 2])>>,
    /// Each such crew's offset its node was held at off its carriers (#6152, `Carry::held`), and whether it was lifted
    /// by its side holds (#8446, `Carry::across`), kept the same way.
    set_held: BTreeMap<Id, SetHeld>,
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
    /// Crews newly holding a standing part (#5067, E209).
    stances: BTreeSet<Id>,
    /// Held support to (approaching stock, waiting at the outer end).
    approaching: BTreeMap<Id, (Id, bool)>,
    /// #7757: each raise's crew whose hands go from where the raise ended to where a standing part is held, its
    /// contacts sampled until they are there (`raise::Finishing`): held only then.
    finishing_holds: BTreeMap<Id, raise::Finishing>,
    /// Each holder on the way to its stance, watched until arrival or interruption.
    stance_face: BTreeMap<Id, holding_stance::Stance>,
    /// Acts held while a carry's node is on a lift's or a set-down's track (#5067), by the carry: a set-down or a put
    /// asked during its lift, the last member's leave during its set-down (its node holds the load until it rests).
    /// Each runs again when the track ends ([`Engine::reruns`]), answered then.
    held: BTreeMap<Id, Vec<Act>>,
    /// Held acts whose track has ended, to be run again.
    rerun: Vec<Act>,
    /// Leaves taken that wait while bodies outside the crew stand where the carry they break off would set its load
    /// down (#7250), by intent: the crew.
    leave_waits: BTreeMap<Id, Id>,
    /// The last reported reason a joined build waits, cleared when it changes.
    build_waits: BTreeMap<Id, steps::BuildWait>,
    /// The active ordinary place walk that clears a joined crew's loaded approach.
    joined_clearances: BTreeMap<Id, steps::JoinedClearance>,
    /// The leaves kept on an activity's node ([`steps::F_PARKED_LEAVES`]), by intent: however each one's request ends,
    /// its row is cleared with its answer ([`Engine::kept_leave_ended`]).
    kept_leaves: BTreeSet<Id>,
    /// Why each kept holder's leave last waited, as the world said it ([`Engine::holder_leave_step`]), by intent.
    leave_said: BTreeMap<Id, &'static str>,
    /// The crews keeping their load held as breaking off would set it down on bodies outside them (#7250, #7259), and
    /// the bodies the world last said were in the way ([`Engine::say_waiting`]); forgotten when it breaks off or its
    /// carry goes on.
    waiting_said: BTreeMap<Id, BTreeSet<Id>>,
    /// The carries kept from the world's own break-off while a body outside the crew stands where its load would come
    /// down (#7259, [`Engine::kept_over`]): the break-off's name, and [`Carry::release`]'s `here` for one found after a
    /// restart. Each is judged again every tick and never steps.
    kept: BTreeMap<Id, (&'static str, Option<Here>)>,
    /// The carries whose crews a tick of the controller held where they stood, and why (#6300, [`CarryJoint`]): from
    /// the bodies' step to the engine's tick that stops each by that name.
    joint_held: BTreeMap<Id, Held>,
    /// The carries a tick of the controller asked about since the bodies' step began (#6300): each has stepped with
    /// its crew, been held, or is broken off by the engine's tick; none is checked again after its bodies moved.
    joint_asked: BTreeSet<Id>,
    passes: BTreeMap<Id, carry_room::Pass>,
    /// The crews whose load came to rest this tick (#5533): its move out of the crew's slot is not yet in the tree the
    /// tick's acts read. Cleared as each tick begins.
    landed: BTreeSet<Id>,
    /// Each crew's set-down on its way down, by the carry: its intent, answered when the load rests (#5067).
    answering: BTreeMap<Id, Id>,
    /// Set-downs whose load rests (or whose carry is gone), to be answered with their receipts.
    answered: Vec<Id>,
    /// Each crew's lift prepared and waiting for its commit through the walkers' maps (#7128): the carry it starts
    /// and the intent and Soul that asked. The lift is written, and the carry begins, only with its map.
    carry_commits: BTreeMap<Id, (Carry, Option<(Id, Id)>)>,
    /// Each crew's final landing prepared and waiting for its commit through the walkers' maps (#7128): the carry,
    /// its load at its track's last sample, kept until the landing is written or refused.
    carry_landings: BTreeMap<Id, Carry>,
    /// Crews whose landing could not be prepared, or was refused for a reason other than bodies in its way (#7128):
    /// set down on the clock as before this cut, never left hanging ([`Engine::landing_unmapped`]).
    landings_unmapped: BTreeSet<Id>,
    /// The lifts and landings to commit through the walkers' maps, as a crew's takes and seatings are.
    carry_ready: Vec<crate::assembly::Ready>,
    /// The bodies each waiting landing was last said to wait for (`souls:landing-waiting`), said again only when
    /// they change.
    landing_waits: BTreeMap<Id, Vec<replica::edit::Unsafe>>,
    /// Each crew's landings judged off the clock before its load goes down (#7353), by where each would rest: one out
    /// at a time, and each answer kept a while ([`PROBE_KEPT`]).
    probes: BTreeMap<Id, Vec<Probe>>,
    /// The carries kept as no ground below or beside their load is clear (#7270, #7353), said once.
    no_ground: BTreeSet<Id>,
    /// Whether a checker judges landings off the clock (#7353): with none (an engine driven without one), a load goes
    /// down as before, its landing judged by its own guard as it lands.
    judges: bool,
    /// How many times in a row each crew's landing came back unjudged (#7353), up to [`PROBE_TRIES`].
    unjudged: BTreeMap<Id, u32>,
    /// The carries kept by a break-off while their landing is judged or after it was refused, nobody outside the crew
    /// under the load (#7408): a walk of the crew carries such a one on, held.
    kept_judged: BTreeSet<Id>,
    /// The crews whose load's landing was last refused by its guard (#7408), until one is judged clear: a last
    /// member's leave never brings such a load straight down, however old the refusal.
    refused: BTreeSet<Id>,
    /// What each break-off kept while its landing is judged says with its set-down once it goes down (#7408: who was
    /// off its place, what the load met).
    kept_more: BTreeMap<Id, BTreeMap<u64, Value>>,
    /// The walks that name a loaded crew (#5373, walk parameter [`CREW_WALK`]), by intent, until each starts: such a
    /// walk leads its crew ([`Engine::walked`]), or is already done while another member's leads it.
    marked: BTreeMap<Id, Id>,
    /// How far beyond its place each end of a crew stands as each marked walk about to start begins, and by its end,
    /// µm (#7181, #7576, [`Engine::crew_walk_goal`]), until the walk leads its crew ([`Led::out_from`], [`Led::out`]).
    outs: BTreeMap<Id, (i64, i64)>,
    /// The crews whose node holds a goal (#5373, `sim::activity::carry::F_GOAL`), and whether each has held its load
    /// since: the goal is set to `[]` once a part is seated in its slot, or once the load it held is set down.
    goals: BTreeMap<Id, bool>,
    /// The crews that have said `souls:activity-ready` (#5412) and are ready still: each says it again only once it
    /// has stopped being ready and is ready again.
    ready: BTreeSet<Id>,
    /// The crews whose node says the world set their load down (#5665, `sim::activity::carry::F_SET_DOWN`), until each
    /// holds anything again: a walk still naming one is refused with it ([`Engine::bound`]).
    set_down: BTreeSet<Id>,
    /// #5665: the crew whose mark the act now running cleared, and its entries' place in the activities' stream.
    unmarked: Option<(Id, usize, usize)>,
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
    /// How far beyond its place in the carry each end stands on this walk, µm (#7181, [`Engine::crew_walk_goal`]): zero
    /// unless an end's straight way to its place where the walk ends is ground it may not stand on.
    pub out: i64,
    /// How far beyond its place each end stood as this walk began, µm (#7576): each end's place eases from there to
    /// [`Led::out`] by the share of the way walked.
    pub out_from: i64,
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
    /// Its place where the leader's walk begins, as `place` (#7181): `place` but for a walk whose ends go beyond their
    /// places ([`Led::out`]), which they do by the share of the way the leader has walked.
    pub start: [i64; 2],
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

/// #7496: the slot points (field 13, `[[n, x, y, z, yaw mdeg, capacity]]` mm) of `entry`, every slot's row as a
/// creator's place gives them (`replica::kinds::defined::slots_of`, numbered in the entry's order), when the entry
/// holds a thing in a slot at a point; `None` otherwise, so an entry of seats alone gets none. A body slot's row is
/// written too: a step-high one is what keeps the ground under the thing open (`sim::ground::scene::under_slots`), and
/// an own-kind thing's seats are read from its entry, not from these rows (`import_eden::slots_on`).
pub fn thing_slot_rows(entry: &Json) -> Option<Value> {
    entry
        .get("slots")
        .and_then(Json::obj)?
        .iter()
        .any(|(_, s)| {
            s.get("admits").and_then(Json::str) == Some("thing") && s.get("at_mm").is_some()
        })
        .then(|| replica::kinds::defined::slots_of(entry))
        .flatten()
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

/// The loads, their grips and the raises a world's entries state, by plain kind, read once at its start (0.135 C2,
/// #7136). An entry that states none of them is left out. One whose load, grips or raise does not read is kept as
/// unread, `entry.unread` with the kind, what of it does not read and the reader's reason: the world runs, says so at
/// its start, and refuses that kind's carries, lifts, takes and raises by that name, never failing later in a carry.
/// The repository's own entries are read the same way before a release (`sim/tests/stated_loads.rs`).
#[derive(Clone, Debug, Default)]
pub struct Stated {
    loads: BTreeMap<String, Load>,
    grips: BTreeMap<String, Vec<Grip>>,
    raises: BTreeMap<String, sim::activity::carry::raise::Spec>,
    unread: BTreeMap<String, Refusal>,
}

trait ByRevision<T> {
    fn for_kind(&self, full: &str) -> Option<&T>;
}
impl<T> ByRevision<T> for BTreeMap<String, T> {
    fn for_kind(&self, full: &str) -> Option<&T> {
        self.get(full).or_else(|| self.get(plain(full)))
    }
}

impl Stated {
    /// Two ordinary grips may suffice for a lift, even without a stated crew.
    /// Those entries can change shape between revisions. Never pool their loads.
    pub fn for_tree(entries: &Json, tree: &Tree) -> Self {
        let mut out = Self::read(entries);
        for (_, full, bytes) in replica::kinds::defined::nodes(tree) {
            if entries.get(plain(&full)).is_none()
                && let Some(d) = replica::kinds::defined::stored(&full, &bytes)
                && let Ok(load) = Load::of(&d.entry)
                && let Ok(g) = grips::grips_of(&d.entry)
            {
                out.loads.insert(full.clone(), load);
                out.grips.insert(full, g);
            }
        }
        out
    }

    /// What `entries` (the world's kinds, an object of entries) state, and why each that does not read does not.
    pub fn read(entries: &Json) -> Stated {
        let mut stated = Stated::default();
        for (_, e) in entries.obj().unwrap_or(&[]) {
            let Some(kind) = e.get("kind").and_then(Json::str) else {
                continue;
            };
            let unread = |what: &'static str| {
                move |why: String| {
                    refusal(
                        "entry.unread",
                        format!(
                            "kind {kind}: {what}: {why}; it is not carried, lifted, taken or raised"
                        ),
                    )
                }
            };
            let read = || -> R<_> {
                let raise = sim::activity::carry::raise::Spec::stated(e)
                    .map_err(unread("its raise does not read"))?;
                let load = match Load::stated(e).map_err(unread("its load does not read"))? {
                    Some(load) => Some((
                        load,
                        grips::grips_of(e).map_err(unread("its grips do not read"))?,
                    )),
                    None => None,
                };
                Ok((raise, load))
            };
            match read() {
                Ok((raise, load)) => {
                    if let Some(spec) = raise {
                        stated.raises.insert(kind.to_owned(), spec);
                    }
                    if let Some((load, g)) = load {
                        stated.loads.insert(kind.to_owned(), load);
                        stated.grips.insert(kind.to_owned(), g);
                    }
                }
                Err(why) => {
                    stated.unread.insert(kind.to_owned(), why);
                }
            }
        }
        stated
    }

    /// Each kind whose entry does not read, with its `entry.unread`.
    pub fn unread(&self) -> &BTreeMap<String, Refusal> {
        &self.unread
    }
}

mod physical;
pub use physical::Physical;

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

/// How long a landing's off-clock verdict is kept, µs (#7353): a place refused is asked again after it, as the bodies
/// it was refused for may have moved.
const PROBE_KEPT: Micros = 1_000_000;

/// How many times a landing comes back unjudged before it is left to its own guard as it lands (#7353).
const PROBE_TRIES: u32 = 40;

/// How many places beside a load whose carrier is gone are judged off the clock, nearest first (#7353).
const PROBE_PLACES: usize = 4;

/// A landing judged off the clock before its load goes down (#7353, [`crate::assembly::Step::Probe`]): where it would
/// rest (the node, position and turn its set-down's track ends at), and the guard's verdict once it comes back, with
/// when: none while it is out.
#[derive(Clone, Debug)]
struct Probe {
    rest: (Id, Vec3, replica::pose::Quat),
    answer: Option<(Micros, Result<(), Vec<replica::edit::Unsafe>>)>,
}

/// A landing's verdict for a load about to go down (#7353): clear, still out, or refused for the Souls it names.
enum Judged {
    Clear,
    Pending,
    Refused(Vec<replica::edit::Unsafe>),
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

/// Assembly paths are on the supporting surface. Controller waypoints are body roots,
/// including each intermediate point of a turn or raise.
fn root_at(c: &Controller, body: Id, mut at: Vec3) -> R<Vec3> {
    let hover = c.build(body).map_or(0, |b| b.hover_mm);
    at.y = hover
        .checked_mul(1000)
        .and_then(|h| at.y.checked_add(h))
        .ok_or_else(|| refusal("carry-pose", show(body)))?;
    Ok(at)
}

/// The world's carry of a carrier beside its crew's part on a set-in track or its way back (#5067,
/// [`crate::assembly::Walk`]): along the straight line to where it stands at the track's end on `ground`, at the
/// walk's pace, as the world carries a body out of a seat (`sim::slots::climb_track`); it waits for nobody.
fn walk_track(c: &Controller, ground: Id, w: &crate::assembly::Walk) -> R<sim::controller::Track> {
    Ok(sim::controller::Track {
        link: None,
        line: vec![root_at(c, w.body, w.to)?],
        speed: w.speed,
        to: ground,
        arrive: None,
        hold: false,
    })
}

/// A track can be interrupted on any tick. Its root stays at the same
/// height, so require the entire chord on the current class surface.
fn level_pass(
    c: &Controller,
    town: &sim::walk::town::Town,
    ground: Id,
    w: &crate::assembly::Walk,
) -> bool {
    let Some(body) = c.body(w.body) else {
        return false;
    };
    let Some(build) = c.build(w.body) else {
        return false;
    };
    let Some(on) = town.surfaces_for(build.size).and_then(|m| m.get(&ground)) else {
        return false;
    };
    let pose = body.pose;
    let Ok(here) = on.place_built(w.body, pose.frame, pose.position, pose.orientation, build)
    else {
        return false;
    };
    here.pose == pose
        && root_at(c, w.body, w.to).is_ok_and(|to| on.check_level_chord(&here, to).is_ok())
}

/// Both legs of a wider return are guarded before the controller steps.
/// Remember even a walk that cannot start on the current ground. Replace
/// an outgoing track immediately so it cannot continue during the pause.
pub(crate) fn start_wide_return(
    asm: &mut crate::assembly::Assembly,
    c: &mut Controller,
    town: &sim::walk::town::Town,
    activity: Id,
    ground: Id,
    w: crate::assembly::Walk,
    now: Micros,
) -> bool {
    if !asm.wide_return(activity, &w) {
        return false;
    }
    if (!c.carried(w.body) && !level_pass(c, town, ground, &w))
        || walk_track(c, ground, &w)
            .and_then(|t| c.carry_on(w.body, t))
            .is_err()
    {
        asm.pause_return(activity, now, vec![w]);
    }
    true
}

/// The rise, slide and release are separate ticks. A body may have entered
/// either carrier's way since admission. Check the remaining straight paths
/// from the controller, including the tick each track is installed.
pub(crate) fn guard_wide_passes(
    asm: &mut crate::assembly::Assembly,
    c: &mut Controller,
    town: &sim::walk::town::Town,
    back: bool,
    now: Micros,
) {
    for (activity, ground, pair) in asm.wide_passes(back) {
        let mut blocked = None;
        for w in &pair {
            // Retirement removes the body and its grip. Do not keep the
            // remaining worker on a paused return waiting for it to reappear.
            if back && c.body(w.body).is_none() {
                continue;
            }
            let size = body_class(c, w.body);
            let clear = level_pass(c, town, ground, w)
                && c.body(w.body)
                    .filter(|m| sim::index::place_of(m).0 == ground)
                    .and_then(feet)
                    .is_some_and(|from| {
                        c.bodies().all(|other| {
                            pair.iter().any(|p| p.body == other.id)
                                || sim::index::place_of(other).0 != ground
                                || crate::assembly::pass_clear(
                                    from,
                                    w.to,
                                    other.pose.position,
                                    size.apart_mm(body_class(c, other.id)),
                                )
                        })
                    });
            if clear {
                continue;
            }
            blocked = Some(w.body);
        }
        if blocked.is_none() && back {
            let mut pending = asm.resume_return(activity);
            pending.retain(|w| c.body(w.body).is_some());
            if pending.is_empty() {
                continue;
            }
            // A replacement order owns its track. Wait until there is room
            // for the pair. Never resume one worker without the other.
            if pending
                .iter()
                .all(|w| !c.carried(w.body) && walk_track(c, ground, w).is_ok())
            {
                for w in pending {
                    if let Ok(track) = walk_track(c, ground, &w) {
                        let _ = c.carry(w.body, track);
                    }
                }
            } else {
                asm.pause_return(activity, now, pending);
            }
            continue;
        }
        let Some(body) = blocked else { continue };
        let mut stopped = Vec::new();
        for w in pair {
            let size = body_class(c, w.body);
            if let Ok(track) = walk_track(c, ground, &w)
                && let Some(on) = town.surfaces_for(size).and_then(|m| m.get(&ground))
            {
                match c.cancel_owned_track(w.body, &track, on) {
                    Ok(true) => stopped.push(w),
                    Ok(false) => (),
                    Err(r) => {
                        eprintln!("worldd: could not stop {} on its ground: {r}", show(w.body))
                    }
                }
            }
        }
        if back {
            asm.pause_return(activity, now, stopped);
        } else {
            asm.refuse_set_in(
                activity,
                refusal(
                    "part.way-blocked",
                    format!("{} needs room to pass", show(body)),
                ),
            );
        }
    }
}

/// Whether a body of `radius` (mm) walks straight from `a` to `b` through none of `fx`'s boxes: a square of its radius
/// about its feet at every [`WALK_STEP`], both ends included (a carrier beside a fed part).
fn walks_beside(fx: &sim::activity::carry::Fixed, a: Vec3, b: Vec3, radius: i64) -> bool {
    let r = radius * 1000;
    let n = (apart(a, b) / WALK_STEP).max(1);
    (0..=n).all(|k| {
        let at = |u: i64, v: i64| u + (i128::from(v - u) * i128::from(k) / i128::from(n)) as i64;
        let (x, z) = (at(a.x, b.x), at(a.z, b.z));
        let q = [
            [x - r, z - r],
            [x + r, z - r],
            [x + r, z + r],
            [x - r, z + r],
        ];
        fx.hit(&q).is_none()
    })
}

/// The radius of `body`'s size class, mm, as the controller has its build (#7584): what a seating's check, a step aside
/// and a walk beside a part judge it by, as the walkers' map cuts round its class; standard for one with no build.
fn class_radius(c: &Controller, body: Id) -> i64 {
    body_class(c, body).radius_mm()
}

fn body_class(c: &Controller, body: Id) -> replica::kinds::sizes::Size {
    c.build(body)
        .map_or(replica::kinds::sizes::Size::Standard, |b| b.size)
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
        let Some(l) = loads.for_kind(n.kind().as_str()) else {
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

/// A straight segment stays inside each fixed hand's reach disc if both
/// ends do. A detour round the end must also pass at its bend.
fn stance_reaches(feet: Vec3, line: &[Vec3], hands: [Vec3; 2]) -> bool {
    std::iter::once(&feet).chain(line).all(|&p| {
        hands.iter().all(|h| {
            let dx = i128::from(p.x) - i128::from(h.x);
            let dz = i128::from(p.z) - i128::from(h.z);
            dx * dx + dz * dz <= i128::from(sim::activity::carry::GRIP_REACH).pow(2)
        })
    })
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

/// Each of `carriers` with the hands its grip takes (#8800).
fn needs(carriers: &[crate::assembly::Carrier]) -> impl Iterator<Item = (Id, usize)> + '_ {
    carriers.iter().map(|h| (h.body, h.needs()))
}

/// `hands-full` for the first of `carriers` without the hands free that its grip of `load` takes
/// ([`sim::slots::hands::free_for_grip`], #8800).
fn hands_free(
    c: &Controller,
    tree: &Tree,
    rules: &Rules,
    load: Id,
    carriers: impl Iterator<Item = (Id, usize)>,
) -> R<()> {
    for (body, need) in carriers {
        if let Some(claims) = c.claims(body) {
            let all = sim::slots::hands::hands(claims.family());
            sim::slots::hands::free_for_grip(tree, rules, body, &all, need, load)?;
        }
    }
    Ok(())
}

/// Whether crew `activity` carries a load: lifted, or its lift or landing being written (#7128).
fn carrying<V, W, X>(
    carries: &BTreeMap<Id, V>,
    commits: &BTreeMap<Id, W>,
    landings: &BTreeMap<Id, X>,
    activity: Id,
) -> bool {
    carries.contains_key(&activity)
        || commits.contains_key(&activity)
        || landings.contains_key(&activity)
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

/// Where a carry with no sample is found, for [`Carry::release`]: the node's pose, and its carriers' floor when known.
type Here = ((Vec3, replica::pose::Quat), Option<i64>);

/// Bodies standing in a load's way, for a refusal's detail (E16): two at most, and only those everyone may see, the
/// rest counted, so it fits an answer.
fn named(tree: &Tree, in_way: &BTreeSet<Id>) -> String {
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
    who.join(" and ")
}

/// The bodies on `ground` outside `holders` that stand inside `outline` (a load's on the plan, in `ground`'s frame),
/// each by its own class's radius (#7129: where a load would land on a body that does not hold it).
fn under(
    c: &Controller,
    ground: Id,
    outline: &sim::activity::carry::Quad,
    holders: &[Id],
) -> BTreeSet<Id> {
    c.ids()
        .filter(|id| !holders.contains(id))
        .filter(|id| {
            let Some(m) = c.body(*id) else { return false };
            let (on, p) = sim::index::place_of(m);
            let r = c
                .build(*id)
                .map_or(sim::ground::HUMAN_RADIUS, |b| b.size.radius_mm())
                * 1000;
            let square = [
                [p[0] - r, p[1] - r],
                [p[0] + r, p[1] - r],
                [p[0] + r, p[1] + r],
                [p[0] - r, p[1] + r],
            ];
            on == ground && sim::activity::carry::overlap(outline, &square)
        })
        .collect()
}

/// Where side carrier `body` is among `carry`'s sides when the carry goes on without it (0.135 C5): its load's crew is
/// still there with it gone. None for a front or back, or a side the load cannot do without.
fn side_goes_on(carry: &Carry, body: Id) -> Option<usize> {
    carry
        .sides
        .iter()
        .position(|(b, _)| *b == body)
        .filter(|_| (carry.sides.len() + 1) as u64 >= carry.load.crew)
}

fn for_ends(load: Load, c: &Controller, front: Id, back: Id) -> R<Load> {
    load.for_ends(
        [front, back].map(|b| c.build(b).unwrap_or(replica::kinds::sizes::Build::STANDARD)),
    )
}

/// Carry geometry uses the supporting surface in the body's own frame. A floating root rides above it.
fn feet(m: &sim::mover::Body) -> Option<Vec3> {
    let mut at = m.pose.position;
    if let replica::pose::Support::Surface { height, .. } = m.pose.support {
        at.y = at.y.checked_sub(height)?;
    }
    Some(at)
}

fn stands(c: &Controller, body: Id) -> R<(Id, Vec3)> {
    c.body(body)
        .and_then(|m| Some((sim::index::place_of(m).0, feet(m)?)))
        .ok_or_else(|| refusal("body-unknown", show(body)))
}

impl Engine {
    /// The move target of a member still taking its place, if another body.
    pub(crate) fn place_partner(&self, activity: Id, body: Id) -> Option<Id> {
        self.activities.place_partner(activity, body, &self.library)
    }

    /// Current shared activities, including the started parent that joins working crews and waiting holders.
    pub fn activity_groups(&self) -> Vec<(Id, Vec<Id>)> {
        self.activities
            .memberships()
            .filter(|(id, _, _)| self.activities.started(*id))
            .map(|(id, _, members)| (id, members.iter().map(|m| m.body).collect()))
            .collect()
    }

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
        self.waiting_said.remove(&carry.activity);
        self.kept.remove(&carry.activity);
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
    /// world's kinds, an object of entries, read by [`Stated::read`] (#7136: one that does not read is not carried).
    pub fn with_loads(self, entries: &Arc<Json>) -> Engine {
        let stated = Stated::read(entries);
        self.with_stated(entries, stated)
    }

    /// The engine carrying the loads `stated` read from `entries` (0.135 C2). The entries are kept, so a touch
    /// reaches a seated body at its seat (0.135 E21, [`feet_of`]).
    pub fn with_stated(mut self, entries: &Arc<Json>, stated: Stated) -> Engine {
        self.update_loads(entries, stated);
        self
    }

    fn update_loads(&mut self, entries: &Arc<Json>, stated: Stated) {
        self.entries = Arc::clone(entries);
        self.held_boxes = crate::assembly::held_box_kinds(entries);
        self.loads = stated.loads;
        self.grips = stated.grips;
        self.raise_specs = stated.raises;
        self.unread = stated.unread;
    }

    /// #7136: `entry.unread` for a kind whose entry states a load, its grips or a raise that does not read
    /// ([`Stated`]), so its carry, lift, take or raise is refused by that name; any other kind passes.
    pub(crate) fn readable(&self, kind: &str) -> R<()> {
        self.unread.get(kind).map_or(Ok(()), |why| Err(why.clone()))
    }

    /// Missing resting geometry from the same admitted entries the physical load reader uses. Creator definitions
    /// are resolved by their exact full kind first; boot definitions follow the existing adoption policy. Existing
    /// F_SOLIDS (including explicit empty geometry) always wins. Publish these with their prepared map, before a
    /// body observes a new resting placement, and before the first body intent at startup.
    ///
    /// #7496: so do a thing's slot points (F_SLOTS), where it has none and its entry holds things in slots at a point
    /// ([`thing_slot_rows`]): a thing seeded before its entry had them (Eden's washing lines) holds what hangs on it
    /// where its entry says, as one a creator places does (`crate::buildsafe`). Like the solids, they are given at
    /// start and again at every take, seating and lift (`Clock::parts_out`), to any node in the world still without.
    pub fn resting_geometry(&self, tree: &Tree, now: Micros) -> R<Vec<Effect>> {
        self.resting(tree, now, false)
    }

    /// The resting geometry a world records at start-up ([`Engine::resting_geometry`]), and, at start-up only, what
    /// a slot of several holds at its one point stood at the slot's places ([`Engine::seated_apart`], #7748). A take,
    /// a seating or a lift while the world runs gives the geometry alone: what it seats chose its place already.
    pub fn starting_geometry(&self, tree: &Tree, now: Micros) -> R<Vec<Effect>> {
        self.resting(tree, now, true)
    }

    fn resting(&self, tree: &Tree, now: Micros, start: bool) -> R<Vec<Effect>> {
        let mut effects = Vec::new();
        let structure = sim::structure::Structure::from_entries(&self.entries);
        // The kinds the world's history defines: a start-written definition admits its kind whether or not these
        // rules name it yet (serve's walk map is projected before `added_kinds` names it, the writer after, #7101).
        let written: std::collections::BTreeSet<String> = replica::kinds::defined::nodes(tree)
            .into_iter()
            .map(|(_, full, _)| full)
            .collect();
        let mut given: BTreeMap<Id, Value> = BTreeMap::new();
        for (id, node) in tree.to_state().nodes {
            let (has_solids, has_slots) = (
                node.fields.contains_key(&sim::ground::scene::F_SOLIDS),
                node.fields.contains_key(&sim::ground::scene::F_SLOTS),
            );
            if has_solids && has_slots {
                continue;
            }
            let exact = replica::kinds::defined::entry_named(tree, node.kind.as_str());
            let entry = exact.as_ref().or_else(|| {
                // Restored creator definitions are admitted by their exact stored record, independently of
                // the boot catalogue. Only the catalogue fallback requires a boot/import rule.
                let kind = node.kind.as_str();
                if !self.rules.kinds.contains_key(kind) && !written.contains(kind) {
                    return None;
                }
                self.entries.obj()?.iter().find_map(|(_, e)| {
                    (e.get("kind").and_then(Json::str) == Some(plain(node.kind.as_str())))
                        .then_some(e)
                })
            });
            let Some(entry) = entry else { continue };
            let mut sets = Vec::new();
            // #7101: as a placement reads it: a thing walked by its own stair (its entry's, or the one its facts
            // seeded), shaped, or holding parts rests with no box from its entry.
            if !has_solids
                && let Some(solids) = sim::ground::scene::solids_for_entry(entry)
                    .map_err(|detail| refusal("part.geometry", detail))?
                && !crate::buildsafe::rests_unboxed(entry, &node.fields, &structure)
                && !tree
                    .handle(id)
                    .is_some_and(|h| crate::buildsafe::walked_by_own_stair(tree, h, entry))
            {
                sets.push((sim::ground::scene::F_SOLIDS, solids));
            }
            if !has_slots
                && import_eden::entry_name(node.kind.as_str(), &node.fields)
                    == plain(node.kind.as_str())
                && let Some(rows) = thing_slot_rows(entry)
            {
                given.insert(id, rows.clone());
                sets.push((sim::ground::scene::F_SLOTS, rows));
            }
            if sets.is_empty() {
                continue;
            }
            effects.push(crate::carrier::entry(
                tree,
                id,
                sets.into_iter()
                    .map(|(field, to)| replica::effects::Change::Set {
                        node: id,
                        field,
                        to,
                        by: None,
                    })
                    .collect(),
                now,
                Cause::World,
                Actor::World,
            )?);
        }
        if start {
            effects.extend(self.seated_apart(tree, &given, now)?);
        }
        Ok(effects)
    }

    /// #7748: what a slot of several holds at its one point (seeded so, or held before the slot named its places)
    /// stands at the slot's free places, turned as the slot hangs it: the world's one choice
    /// (`sim::ground::scene::slot_spot`), as a creator's place and a Soul's put take it. A holder already at one of the
    /// slot's places keeps it, the first at each; a holder a creator stood elsewhere in the slot keeps its spot. `given`
    /// are the slots fields given this start, before the tree holds them.
    fn seated_apart(
        &self,
        tree: &Tree,
        given: &BTreeMap<Id, Value>,
        now: Micros,
    ) -> R<Vec<Effect>> {
        use replica::pose::{Frame, Pose, Support};
        use sim::ground::scene::{F_SLOTS, same_spot, slot_has_places, slot_spot, slot_spots};
        let mut effects = Vec::new();
        for (id, node) in tree.to_state().nodes {
            let Some(slots) = given.get(&id).or_else(|| node.fields.get(&F_SLOTS)) else {
                continue;
            };
            let Some(h) = tree.handle(id) else { continue };
            let mut by_slot: BTreeMap<u64, Vec<(Id, Pose)>> = BTreeMap::new();
            for c in tree.children(h).unwrap_or(&[]) {
                let Some(n) = tree.node(*c) else { continue };
                // Only a thing that holds nothing of its own, of a kind the world's rules know as a thing: never a
                // body, nor anything a body or another thing is in. Those keep their pose, left to the judged paths
                // (a put, a seating, a creator's place), which check support, reach and what they would cut off.
                let plain_thing = self
                    .rules
                    .kinds
                    .get(n.kind().as_str())
                    .is_some_and(|k| k.owner == "thing")
                    && tree.children(*c).is_none_or(<[_]>::is_empty);
                if let (Some(k), Some(p)) = (n.slot(), n.place())
                    && plain_thing
                    && slot_has_places(slots, k)
                {
                    by_slot.entry(k).or_default().push((
                        n.id(),
                        Pose {
                            frame: Frame {
                                node: id,
                                slot: Some(k),
                            },
                            position: p.position,
                            orientation: p.orientation,
                            support: Support::Slot,
                        },
                    ));
                }
            }
            for (k, holders) in by_slot {
                let Some((spots, _)) = slot_spots(slots, k) else {
                    continue;
                };
                let mut taken: Vec<Vec3> = Vec::new();
                let mut moved = Vec::new();
                for (child, pose) in holders {
                    let at_place = spots.iter().any(|s| same_spot(*s, pose.position));
                    if at_place && !taken.iter().any(|t| same_spot(*t, pose.position)) {
                        taken.push(pose.position);
                    } else if pose.position == Vec3::ZERO || at_place {
                        moved.push((child, pose));
                    }
                }
                for (child, from) in moved {
                    let Some((position, turn)) = slot_spot(slots, k, &taken) else {
                        break;
                    };
                    taken.push(position);
                    let to = Pose {
                        position,
                        orientation: turn,
                        ..from
                    };
                    effects.push(crate::carrier::entry(
                        tree,
                        child,
                        vec![replica::effects::Change::Reparent {
                            node: child,
                            from: from.frame,
                            pose: to,
                        }],
                        now,
                        Cause::World,
                        Actor::World,
                    )?);
                }
            }
        }
        Ok(effects)
    }

    /// The earliest due time of the activities and the boats on their loops (O2: when a sleeping world must be up).
    pub fn next_due(&self) -> Option<Micros> {
        // B10: an unstarted activity's expiry is due too, so a sleeping world wakes to end it.
        match (self.due.next_due(), self.activities.next_expiry()) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    #[cfg(test)]
    pub(crate) fn test_fitting(&mut self, asm: crate::assembly::Assembly, key: Id, load: Load) {
        self.asm = Some(asm);
        self.set_held.insert(key, (load, None, false));
    }

    #[cfg(test)]
    pub(crate) fn test_fit_written(&mut self, key: Id, step: crate::assembly::Step) {
        self.asm.as_mut().unwrap().written(key, step, true);
    }

    /// The systems for a zone under `header`, checked by `rules`, with activities of `kinds`, minting ids of `scope`.
    pub fn new(header: Header, rules: Rules, kinds: Vec<ActivityKind>, scope: Scope) -> Engine {
        Engine {
            controller_tick: None,
            newest_due: None,
            counted_late: None,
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
            withdraw_kept: BTreeMap::new(),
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
            held_boxes: BTreeSet::new(),
            unread: BTreeMap::new(),
            grips: BTreeMap::new(),
            set_sides: BTreeMap::new(),
            set_held: BTreeMap::new(),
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
            stances: BTreeSet::new(),
            approaching: BTreeMap::new(),
            finishing_holds: BTreeMap::new(),
            stance_face: BTreeMap::new(),
            held: BTreeMap::new(),
            leave_waits: BTreeMap::new(),
            build_waits: BTreeMap::new(),
            joined_clearances: BTreeMap::new(),
            kept_leaves: BTreeSet::new(),
            leave_said: BTreeMap::new(),
            waiting_said: BTreeMap::new(),
            kept: BTreeMap::new(),
            joint_held: BTreeMap::new(),
            joint_asked: BTreeSet::new(),
            passes: BTreeMap::new(),
            rerun: Vec::new(),
            landed: BTreeSet::new(),
            answering: BTreeMap::new(),
            answered: Vec::new(),
            carry_commits: BTreeMap::new(),
            carry_landings: BTreeMap::new(),
            landings_unmapped: BTreeSet::new(),
            carry_ready: Vec::new(),
            landing_waits: BTreeMap::new(),
            probes: BTreeMap::new(),
            no_ground: BTreeSet::new(),
            judges: false,
            unjudged: BTreeMap::new(),
            kept_judged: BTreeSet::new(),
            refused: BTreeSet::new(),
            kept_more: BTreeMap::new(),
            goals: BTreeMap::new(),
            marked: BTreeMap::new(),
            outs: BTreeMap::new(),
            ready: BTreeSet::new(),
            set_down: BTreeSet::new(),
            unmarked: None,
        }
    }

    /// Whether act `id` waits for its way (a lift, [`WayAsk`]): it is answered when the way comes back.
    pub fn waits(&self, id: Id) -> bool {
        self.waiting.contains_key(&id)
            || self
                .carry_commits
                .values()
                .any(|(_, by)| by.is_some_and(|by| by.0 == id))
            || self.held.values().flatten().any(|a| a.id == id)
            || self.answering.values().any(|i| *i == id)
    }

    /// The end of an explicit fit and its bounded allowance for the walkers' map.
    pub(crate) fn put_started(&mut self, a: &Act) -> Option<(Micros, Micros)> {
        if a.verb != Verb::Put {
            return None;
        }
        let end = self.asm.as_mut()?.explicit_put(a.target?, a.id)?;
        Some((end, end.saturating_add(self.seat_wait)))
    }

    pub(crate) fn current_put(&self, r: &crate::assembly::Ready) -> bool {
        self.asm.as_ref().is_some_and(|asm| asm.current_put(r))
    }

    pub(crate) fn stop_put(&mut self, id: Id, live: &Tree, now: Micros) {
        if let Some(activity) = self.asm.as_mut().and_then(|asm| asm.stop_put(id)) {
            self.seat_since.remove(&activity);
            self.retried.remove(&activity);
            self.stop_refused(&mut live.frozen(), now);
        }
    }

    /// The crews' set-downs whose load has come to rest since the last call (#5067), by intent: each answered now.
    pub fn answered(&mut self) -> Vec<Id> {
        std::mem::take(&mut self.answered)
    }

    /// The acts held while a carry's node was on a lift's or a set-down's track that has ended since the last call
    /// (#5067), in order: each to be run again and answered then.
    pub fn reruns(&mut self) -> Vec<Act> {
        // #7250: a leave waiting for bodies to clear where its load would rest is asked again each tick; one no longer
        // held (answered, or its crew gone) waits no more.
        let held = &mut self.held;
        let rerun = &mut self.rerun;
        let riding = &self.riding;
        self.leave_waits.retain(|intent, activity| {
            let Some(acts) = held.get_mut(activity) else {
                return false;
            };
            // A leave kept across a restart waits while the restart still sets its crew's load down.
            if riding.iter().any(|(r, _)| r == activity) {
                return true;
            }
            let Some(i) = acts.iter().position(|a| a.id == *intent) else {
                return false;
            };
            rerun.push(acts.remove(i));
            if acts.is_empty() {
                held.remove(activity);
            }
            true
        });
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
        self.update_structure(entries, sim::structure::Structure::from_entries(entries));
        self
    }

    pub(crate) fn physical(&mut self, tree: &Tree, catalog: &Physical, previous: &[String]) {
        let kinds = replica::kinds::defined::kinds_in(tree);
        for rules in [&mut self.rules, &mut self.activities.rules] {
            for name in previous.iter().filter(|n| !kinds.contains_key(*n)) {
                rules.kinds.remove(name);
            }
            for (name, kind) in &kinds {
                if catalog.entries.get(plain(name)).is_some() {
                    rules
                        .kinds
                        .entry(name.clone())
                        .or_insert_with(|| kind.clone());
                }
            }
        }
        self.update_loads(&catalog.entries, Stated::for_tree(&catalog.entries, tree));
        self.update_structure(&catalog.entries, (*catalog.structure).clone());
    }

    fn update_structure(&mut self, entries: &Arc<Json>, structure: sim::structure::Structure) {
        self.activities.structure = structure.clone();
        // Withdrawing the last plan must not discard an existing loose take or
        // an outstanding lay. The refreshed structure no longer admits that plan.
        if self.asm.is_none() && !structure.has_parts() {
            return;
        }
        if let Some(asm) = self.asm.as_mut() {
            asm.refresh(&self.rules, structure);
        } else {
            self.asm = Some(crate::assembly::Assembly::new(
                self.header.clone(),
                self.rules.clone(),
                structure,
            ));
        }
        let asm = self.asm.as_mut().unwrap();
        asm.held_boxes = crate::assembly::held_box_kinds(entries);
        asm.closed = crate::assembly::closed_kinds(entries);
        asm.symmetric = crate::assembly::symmetric_kinds(entries);
        asm.slot_turns = crate::assembly::slot_turns(entries);
        self.joining = Some(Arc::clone(entries));
    }

    /// The activity kinds the engine writes: the start's and those defined since.
    pub fn activity_kinds(&self) -> Vec<ActivityKind> {
        self.kinds.clone()
    }

    /// #7309: the activities a creator defined after the start (`definitions`, from `tree`), taken as the start takes
    /// its entries' ([`crate::activity_kinds::admit`]): each a kind of the rules, its activities written as theirs.
    /// Returns those it did not have.
    pub fn add_activities(
        &mut self,
        tree: &Tree,
        definitions: &[(String, Json)],
        kinds: Vec<ActivityKind>,
        ground: &str,
    ) -> Vec<ActivityKind> {
        let new: Vec<ActivityKind> = kinds
            .into_iter()
            .filter(|k| !self.activities.has_kind(&k.name))
            .collect();
        if new.is_empty() {
            return new;
        }
        for rules in [&mut self.rules, &mut self.activities.rules] {
            crate::activity_kinds::admit(&mut rules.kinds, Some(tree), definitions, &new, ground);
        }
        for k in &new {
            self.activities.add_kind(k.clone());
            if !self.kinds.iter().any(|x| x.name == k.name) {
                self.kinds.push(k.clone());
            }
        }
        new
    }

    /// #7320: the activity kinds of definitions a creator undid, withdrawn at the commit that undid them: none is
    /// proposed, offered or joined again (`activity-kind-unknown`, as after a restart), and each live one is let go at
    /// the clock's next step ([`Engine::withdraw_members`]). A kind's revision still defined is not withdrawn.
    pub fn withdraw(&mut self, kinds: &[Name]) {
        for k in kinds {
            self.activities.withdraw_kind(k);
        }
    }

    /// Whether an activity of `kind` can be made: known, and not withdrawn (#7320).
    pub fn knows(&self, kind: &Name) -> bool {
        self.activities.has_kind(kind)
    }

    /// Whether a live activity or an open offer of a withdrawn kind is still to be let go
    /// ([`Engine::withdraw_members`]). One kept holding a part alone is not, until its crew changes.
    pub fn withdrawing(&self) -> bool {
        self.activities.offers_withdrawing()
            || self.activities.withdrawing().iter().any(|(a, ms)| {
                ms.is_empty()
                    || ms
                        .iter()
                        .any(|m| self.withdraw_kept.get(&(*a, m.soul)) != Some(&ms.len()))
            })
    }

    /// #7320: each live activity of a withdrawn kind ends. Each member leaves it as the world takes a Soul out of an
    /// activity ([`Engine::leave_for_world`], as its own leave would: a carry breaks off, a crew's hold is let go or
    /// its share kept), all on one copy of the tree, and is told at its body, `souls:activity-ended` why
    /// `souls:kind-withdrawn`; once none is left, what is left of it goes. A membership change only: the world never
    /// moves a body. One alone holding a part up keeps holding, named once (`souls:hold-kept`), and is asked again
    /// when its crew changes. A leave refused for a passing reason is asked again at the next step, and what was
    /// written before the refusal stays, as at [`Engine::gone`] (#7343): a carry broken off is broken off in the
    /// engine's maps and in the tree alike, so nothing is rolled back. Each open offer of a withdrawn kind ends first
    /// ([`Activities::end_withdrawn_offers`]). The entries are the world's, in [`Engine::out`].
    pub fn withdraw_members(&mut self, live: &Tree, c: &mut Controller, now: Micros) {
        let first = self.out.len();
        let mut tree = live.frozen();
        self.activities.next = tree.next();
        self.activities
            .end_withdrawn_offers(&mut tree, &mut self.due, now);
        for (activity, members) in self.activities.withdrawing() {
            // #7728: a load found riding it at the restart is set down at this tick's step first (0.135 C3); its
            // members are let go at the next.
            if self.riding.iter().any(|(a, _)| *a == activity) {
                continue;
            }
            let mut left = Vec::new();
            for m in &members {
                if self.withdraw_kept.get(&(activity, m.soul)) == Some(&members.len()) {
                    continue;
                }
                match self.leave_for_world(
                    &mut tree,
                    c,
                    activity,
                    m.soul,
                    WorldLeave::Withdrawn,
                    now,
                ) {
                    Left::Again => {}
                    _ if self
                        .activities
                        .members(activity)
                        .is_some_and(|ms| ms.iter().any(|x| x.soul == m.soul)) => {}
                    _ => {
                        self.withdraw_kept.remove(&(activity, m.soul));
                        left.push(m.body);
                    }
                }
            }
            self.activities.next = tree.next();
            self.activities
                .end_withdrawn(&mut tree, c, activity, &left, now);
            if self.activities.members(activity).is_none() {
                self.carries.remove(&activity);
                self.raising.remove(&activity);
                self.withdraw_kept.retain(|(a, _), _| *a != activity);
                if let Some(s) = self.asm.as_mut() {
                    s.ended(activity);
                }
            }
        }
        self.collect(None);
        for e in &mut self.out[first..] {
            if steps::own_leave_row(e) {
                continue;
            }
            e.envelope.cause = Cause::World;
            e.envelope.actor = Actor::World;
        }
    }

    /// The activities `live` holds after a restart (their nodes and membership links are in the log), so a member can
    /// still speak in one and leave it: each started one takes its members' role claims again through `c`.
    /// The things on a course are handed to `slots` with the courses the log left them (#3603).
    pub fn restore(&mut self, live: &Tree, c: &mut Controller, slots: &mut Slots) -> R<()> {
        let kinds = self.kinds.clone();
        self.activities =
            Activities::restore(self.header.clone(), self.rules.clone(), kinds, live, c)?;
        // #6370: an activity that could not take its claims again ends alone at the first tick; a node that did not
        // read is left in the tree, its linked members let go from the first tick as from a withdrawn kind's (#7728,
        // [`Engine::withdraw_members`]). Each is named here.
        for (id, kind, why) in self.activities.take_unrestored() {
            eprintln!(
                "worldd: activity {} of {} not restored: {why}",
                show(id),
                plain(kind.as_str())
            );
        }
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
            // #5665: a load the world set down, said on its crew's node, is watched again.
            if set_down_of(live, a).is_some() {
                self.set_down.insert(a);
            }
        }
        self.restore_finishing(live);
        self.restore_member_leaves(live);
        Ok(())
    }

    /// Runs act `a` at `now` on a copy of `live`, the bodies' controller `c`, the walkers' `town` (its ground for each
    /// size of body, for the ways carriers walk beside a part on its set-in track, #5067). Its entries wait in
    /// [`Engine::out`]. #5665: a crew's own lift, take, put or set-down ends what its node says of a load the world
    /// set down ([`Engine::unmark`]); a refused one leaves it as it was.
    pub fn act(
        &mut self,
        live: &Tree,
        c: &mut Controller,
        slots: &mut Slots,
        town: &sim::walk::town::Town,
        a: &Act,
        now: Micros,
    ) -> R<()> {
        // A leave reads the memberships and the whole pending-leave field. Earlier acts may
        // already have changed both this tick, including rows awaiting their answer context.
        let current = (a.verb == Verb::Leave && !self.out.is_empty())
            .then(|| self.member_tree(live))
            .transpose()?;
        let r = self.act_on(current.as_ref().unwrap_or(live), c, slots, town, a, now);
        if let Some((crew, from, to)) = self.unmarked.take()
            && r.is_err()
        {
            if self.activities.stream.len() >= to {
                self.activities.stream.drain(from..to);
            }
            self.set_down.insert(crew);
        }
        r
    }

    /// #5665: before crew step `a` runs on `tree`, the crew's set-down mark is cleared when the step handles its load
    /// (a lift, a set-down, a take, an unseat or a put), its entries' place in the stream kept in case it is refused.
    fn unmark(&mut self, tree: &mut Tree, a: &Act, now: Micros) {
        let Some(crew) = a.target.filter(|t| {
            matches!(
                a.verb,
                Verb::Lift | Verb::SetDown | Verb::Take | Verb::Unseat | Verb::Put
            ) && self.set_down.contains(t)
        }) else {
            return;
        };
        let from = self.activities.stream.len();
        let sets = vec![(sim::activity::carry::F_SET_DOWN, Value::Array(Vec::new()))];
        match self.set_goal(tree, now, crew, sets) {
            Ok(()) => {
                self.set_down.remove(&crew);
                self.unmarked = Some((crew, from, self.activities.stream.len()));
            }
            Err(r) => eprintln!(
                "worldd: the set-down of {} was not cleared: {r}",
                show(crew)
            ),
        }
    }

    /// [`Engine::act`]'s steps.
    fn act_on(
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
        // #5521: no custom held-box kind may enter an unchecked track. Existing releases stay executable.
        if let Some(activity) = a.target
            && matches!(
                a.verb,
                Verb::Take
                    | Verb::Unseat
                    | Verb::Lift
                    | Verb::Put
                    | Verb::Turn
                    | Verb::Raise
                    | Verb::Lower
            )
            && self
                .activities
                .members(activity)
                .is_some_and(|ms| ms.iter().any(|m| m.body == a.body))
        {
            let held = crate::assembly::in_slot(live, activity, sim::activity::carry::SLOT);
            let part = match a.verb {
                Verb::Take | Verb::Unseat | Verb::Lift | Verb::Raise | Verb::Lower => a
                    .params
                    .get(&1)
                    .and_then(|v| read_id(v).ok())
                    .or(held)
                    .or_else(|| holds_on(live, activity).map(|h| h.load)),
                _ => held,
            };
            if let Some(part) = part.filter(|p| {
                live.handle(*p)
                    .and_then(|h| live.node(h))
                    .is_some_and(|n| self.held_boxes.contains(plain(n.kind().as_str())))
                    || crate::assembly::stored_held_box(live, *p)
            }) {
                let standing = self
                    .asm
                    .as_ref()
                    .is_some_and(|s| s.standing_release(live, activity, part))
                    .then_some(part);
                if !(a.verb == Verb::Unseat && standing.is_some()) {
                    return Err(crate::assembly::held_part_unproven(
                        live,
                        activity,
                        part,
                        held.is_some(),
                        standing,
                    ));
                }
            }
        }
        let mut tree = live.frozen();
        self.unmark(&mut tree, a, now);
        let target = |what| a.target.ok_or_else(|| refusal(what, "a target node"));
        let ask = Ask {
            soul: a.soul,
            intent: a.id,
            at: now,
        };
        self.activities.next = tree.next();
        let e = &mut self.activities;
        // Only the original parent joins may form a working crew. A new membership
        // link alone would count as support without the corresponding physical grip.
        if matches!(a.verb, Verb::Join | Verb::Accept)
            && let Some(child) = a.target
            && steps::member_parent(&tree, child).is_some()
            && !e.members(child).is_some_and(|ms| {
                ms.iter()
                    .any(|m| (m.soul, m.body, m.intent) == (a.soul, a.body, a.id))
            })
        {
            return Err(refusal("member.join-parent", show(child)));
        }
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
                // 0.135 C5: nobody joins a crew while its load is lifted; a replacement joins at a set-down. #7128:
                // nor while its lift or landing is being written, so a landing's holders are the crew it was lifted by.
                if !resent
                    && carrying(
                        &self.carries,
                        &self.carry_commits,
                        &self.carry_landings,
                        activity,
                    )
                {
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
                if carrying(
                    &self.carries,
                    &self.carry_commits,
                    &self.carry_landings,
                    offer,
                ) && e.offered(offer).is_some_and(|(k, _)| k.most > 2)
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
                        let size = |b: Id| {
                            c.build(b)
                                .map_or(replica::kinds::sizes::Size::Standard, |x| x.size)
                        };
                        let ahead = sim::activity::places::ahead(
                            &[(r0, at(pair[0])), (r1, at(pair[1]))],
                            &[size(pair[0]), size(pair[1])],
                        );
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
                if self.answered.contains(&a.id) {
                    return Ok(());
                }
                let request = target("leave-needs-an-activity")?;
                let activity = self.leave_child(&tree, a).unwrap_or(request);
                // Keep a parent request on its own node, even if a separate leave later
                // releases the worker or removes the child altogether.
                if (activity != request
                    || (steps::member_parent(&tree, activity).is_some()
                        && self.activities.holder(a.body) == Some(activity)))
                    && self.working(c, activity, now)
                {
                    return self.holder_leave_step(live, c, slots, town, activity, a, None, now);
                }
                // #7128: a member's leave cancels its crew's lift waiting for its commit (nothing of it is written);
                // a leave while the crew's landing waits for its commit runs again once it is written or refused.
                if self.carry_landings.contains_key(&activity) {
                    self.keep_parked_leave(&mut tree, request, a, now)?;
                    return Ok(());
                }
                if self.carry_commits.contains_key(&activity)
                    && self
                        .activities
                        .members(activity)
                        .is_some_and(|m| m.iter().any(|m| m.body == a.body))
                {
                    self.carry_commits.remove(&activity);
                    self.unhold(activity);
                }
                // The fifth order: a holder's kept leave waits while its crew's part is on its way, or its own safe step
                // waits for its commit; it is asked again each tick ([`Engine::holder_leave_step`]).
                if self.kept_leaves.contains(&a.id) && self.crew_busy(activity) {
                    self.keep_parked_leave(&mut tree, request, a, now)?;
                    self.leave_waits.insert(a.id, request);
                    return Ok(());
                }
                // A member's leave while its crew's part turns is kept, and taken once it stands or lies, or (stopped
                // held) once the leave's own lowering has laid it down.
                if self.raising.contains_key(&activity)
                    && self
                        .activities
                        .members(activity)
                        .is_some_and(|m| m.iter().any(|m| m.body == a.body))
                {
                    let step = self.raise_parked(activity).then_some(Verb::Lower);
                    return self.holder_leave_step(live, c, slots, town, activity, a, step, now);
                }
                // A return can wait for another worker to move. Keep a member's leave
                // on the original request until the load is safely back in the crew's hands.
                if self.asm.as_ref().is_some_and(|s| s.returning(activity))
                    && self.activities.members(activity).is_some_and(|members| {
                        members.iter().any(|m| m.body == a.body && m.soul == a.soul)
                    })
                {
                    return self.holder_leave_step(live, c, slots, town, activity, a, None, now);
                }
                // 0.135 A2: while a crew's part is on its way in or back, or its take or seating waits for its commit,
                // the crew is not left; at any other time a leave breaks its carry off, as any carry's.
                if self.taking.contains_key(&activity)
                    || self.asm.as_ref().is_some_and(|s| s.busy(activity))
                {
                    return Err(refusal("crew.setting-in", show(activity)));
                }
                // #5067: the last member's leave waits while its carry's load is on its way down: the node holds it;
                // and (#7353) while its landing is judged, the load held.
                if (self.carries.get(&activity).is_some_and(Carry::lowering)
                    || self.judging(activity, now))
                    && self
                        .activities
                        .members(activity)
                        .is_some_and(|m| m.len() == 1 && m[0].body == a.body)
                {
                    self.keep_parked_leave(&mut tree, request, a, now)?;
                    return Ok(());
                }
                // 0.135 C3: a carrier's leave breaks the carry off; its load is set down where it is (a lift's track
                // ended by name and gone back down, #5067). A side carrier's with the load's crew left does not (C5).
                // A leave B18 would refuse (`support.none`, `support.holders`: a part its crew holds up) changes nothing
                // here: the holds a carrier's leave would say without it are taken back with it (#5067), and the leave
                // is kept while the part is laid down first ([`Engine::holder_leave_step`]).
                // #7250: a leave that breaks a carry off never sets its load down on a body that does not hold it. It is
                // taken and waits, as the last member's leave waits above: the crew keeps holding, the world says why on
                // the crew ([`Engine::say_waiting`]), and the leave is asked again each tick ([`Engine::reruns`]) until
                // the place is clear.
                let in_way = self.leave_lands_on(c, activity, a.body);
                if !in_way.is_empty() {
                    let w = (now, Actor::Soul(a.soul), Cause::Intent(a.id));
                    let why = "souls:partner-left";
                    let load = self.carries.get(&activity).map_or(activity, |c| c.board);
                    let who = (Some(a.body), None);
                    let (said, before) = (
                        self.activities.stream.len(),
                        self.waiting_said.get(&activity).cloned(),
                    );
                    self.say_waiting(&mut tree, (activity, load), why, who, in_way, w);
                    // Not kept, nothing of it is said.
                    if let Err(r) = self.keep_parked_leave(&mut tree, request, a, now) {
                        self.activities.stream.truncate(said);
                        match before {
                            Some(b) => self.waiting_said.insert(activity, b),
                            None => self.waiting_said.remove(&activity),
                        };
                        return Err(r);
                    }
                    self.leave_waits.insert(a.id, request);
                    self.collect(Some((a.id, a.soul)));
                    return Ok(());
                }
                self.leave_waits.remove(&a.id);
                self.waiting_said.remove(&activity);
                let said = self.activities.stream.len();
                self.carrier_leaves(c, &mut tree, activity, a.body, now, (a.id, a.soul), true)?;
                let joined = self
                    .follower_join(&tree, a.body, a.soul)
                    .is_some_and(|(id, _)| id == activity);
                let left = self.leave_member(&mut tree, c, ask, a.body, activity);
                if let Err(r) = left {
                    self.activities.stream.truncate(said);
                    // The fifth order: a holder whose part would stand held by too few (B18) is not refused. Its leave
                    // is kept and the part is laid down first, under the leave, as its holder would lay it.
                    if matches!(r.name, "support.none" | "support.holders") {
                        let step = Some(Verb::Unseat);
                        return self
                            .holder_leave_step(live, c, slots, town, activity, a, step, now);
                    }
                    return Err(r);
                }
                // After a pre-pickup departure, a surviving child releases
                // its reservation. Replacement workers need a fresh start.
                if joined && named_load(&tree, activity).is_some() {
                    use sim::activity::carry::{F_GOAL, F_LOAD};
                    let empty = Value::Array(vec![]);
                    let clear = vec![(F_GOAL, empty.clone()), (F_LOAD, empty)];
                    self.set_goal(&mut tree, now, activity, clear)?;
                }
                if activity != request {
                    self.leave_member(&mut tree, c, ask, a.body, request)?;
                }
                self.clear_parked_leave(&mut tree, request, a, now);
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
                if let Some(asm) = self.asm.as_mut() {
                    asm.approaches.remove(&activity);
                }
                self.goals.insert(activity, held.is_some());
            }
            Verb::Raise | Verb::Lower => {
                return self.raise_act(&mut tree, c, slots, town, a, now);
            }
            Verb::Turn => {
                return self.turn_act(&mut tree, c, town, a, now);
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
                    let reach = slots.shared_reach(&[front, back]);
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
                    // A carrier walks beside a fed part over ground, and through no part of the holder at a body's
                    // height, its body of its own size class's radius (#7584).
                    let walk = |t: &Tree, body: Id, a: Vec3, b: Vec3| {
                        walkable(body, a, b)
                            && geometry(t).as_ref().is_some_and(|fx| {
                                walks_beside(fx, a, b, class_radius(bodies, body))
                            })
                    };
                    let radius = |b: Id| class_radius(bodies, b);
                    let feed = crate::assembly::Feed {
                        most: 2 * load.half_length + crate::assembly::PUT_REACH,
                        half_length: load.half_length,
                        place: load.places()[1],
                        clear: &clear,
                        bears: &bears,
                        walk: &walk,
                        radius: &radius,
                    };
                    // #5612: what a put's step of its own carrier just clear of its part is judged against, read only
                    // when one is tried: how another body is, and the fixed geometry with every part seated on it.
                    let seated = std::cell::OnceCell::new();
                    let around = crate::assembly::Around {
                        level: &|w| level_pass(bodies, town, ground, w),
                        body: &|b| {
                            let lies = bodies.input(b)?.stance == sim::controller::Stance::Lie;
                            Some((lies, bodies.build(b)?))
                        },
                        clear: &|t, a, b, r| {
                            seated
                                .get_or_init(|| fixed_seated(t, loads, ground).ok())
                                .as_ref()
                                .is_some_and(|(f, _)| crate::assembly::walk_clear(f, a, b, r))
                        },
                    };
                    // #5528: each carrier's place, as a crew walk keeps it (`carry_follows`): from its carriers'
                    // middle, the front half the span ahead, the back half behind, each side where it stood at the
                    // take; #7579: in the frame of the node they hold off that middle, so where each stood from the
                    // part at the take (a crew of two classes takes it off its middle, each beyond its own cut).
                    let places: Vec<(Id, Vec3)> = members
                        .iter()
                        .enumerate()
                        .filter_map(|(n, m)| {
                            let p = match n {
                                0 => [carry.span / 2, 0],
                                1 => [-carry.span / 2, 0],
                                _ => carry.sides.iter().find(|(b, _)| *b == m.body)?.1,
                            };
                            Some(carry.place_from_node(p).map(|o| (m.body, o)))
                        })
                        .collect::<Result<_, _>>()?;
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
                    // Before any track, grip or transfer is installed, including a straight fit.
                    asm.check_fit(activity, |s| {
                        fit_room::Fit::new(&tree, bodies, activity, &load).preview(s)
                    })?;
                    if asm.feeding(activity)
                        && let Some(h) = holds_on(&tree, activity)
                    {
                        self.fed_holds.insert(activity, h);
                    }
                    for w in walks {
                        if let Err(r) =
                            walk_track(c, ground, &w).and_then(|track| c.carry(w.body, track))
                        {
                            eprintln!("worldd: {} did not walk beside its part: {r}", show(w.body));
                        }
                    }
                    if let Some(carry) = self.carries.remove(&activity) {
                        self.set_sides.insert(activity, carry.sides);
                        self.set_held
                            .insert(activity, (carry.load, carry.held, carry.across));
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
                    // #7136: a part whose entry does not read is not taken ([`Engine::readable`]; the assembly is
                    // borrowed here, so its field is read).
                    let node = tree.handle(part).and_then(|h| tree.node(h));
                    if let Some(why) = node.and_then(|n| self.unread.get(plain(n.kind().as_str())))
                    {
                        return Err(why.clone());
                    }
                    // A part is taken by as many as carry it (0.135 C6: its `carry_crew`, else its hold crew) and by no
                    // more than its grips take (C5): a shade cloth by four to six. Refused before anyone moves.
                    if let Some(load) = tree
                        .handle(part)
                        .and_then(|h| tree.node(h))
                        .and_then(|n| self.loads.for_kind(n.kind().as_str()).copied())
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
                    let admitted = kind
                        .as_deref()
                        .and_then(|k| self.loads.get(k))
                        .map(|l| for_ends(*l, c, front, back))
                        .transpose()?;
                    let crew_at = |f: Vec3, k: Vec3| {
                        kind.as_deref().and_then(|kind| {
                            Some(crate::assembly::Crew {
                                grips: self.grips.get(kind)?,
                                load: admitted.as_ref()?,
                                front: stood(front, f),
                                back: stood(back, k),
                                sides: &beside,
                            })
                        })
                    };
                    let reach = slots.shared_reach(&[front, back]);
                    // #7310: an unseat's ends are squared onto the part's line, and one gripped at its place between
                    // what stands at the part's ends, with no way across the part's line, is walked out on its own line
                    // from its hold as the part comes out ([`crate::assembly::unseat_place`]); each walk is judged as a
                    // put's step of its own carrier is, and the take is judged from where they go, else taken from
                    // where they stand with no walk ([`crate::assembly::unseat_ends`]).
                    let mut out = Vec::new();
                    let (f, k) = match (a.verb, crew_at(f, k)) {
                        (Verb::Unseat, Some(crew)) => {
                            let check = |(f, k): (Vec3, Vec3), crew: &crate::assembly::Crew| {
                                asm.take_check(
                                    &tree,
                                    &self.activities,
                                    activity,
                                    part,
                                    (f, k),
                                    ground,
                                    true,
                                    reach,
                                    Some(crew),
                                )
                            };
                            match check((f, k), &crew) {
                                Ok((t, _)) => {
                                    let (len, (dx, dz)) =
                                        (apart(f, k).max(1), (f.x - k.x, f.z - k.z));
                                    let side =
                                        crew.load.half_width + sim::activity::carry::SIDE_REACH;
                                    let across = [-dz * side / len, dx * side / len];
                                    // The part's middle and long axis where it is seated, for each end's own place.
                                    let (lay, load) = (t.lay, crew.load);
                                    let axis = load.lies_along(lay.1).ok().flatten();
                                    let middle = lay.1.rotate(load.middle).ok().map(|m| {
                                        Vec3::new(lay.0.x + m.x, lay.0.y + m.y, lay.0.z + m.z)
                                    });
                                    let wanted: Vec<_> = [front, back]
                                        .iter()
                                        .filter_map(|body| {
                                            let e = t.carriers.iter().find(|e| e.body == *body)?;
                                            let g = t.to.1.rotate(e.grip).ok()?;
                                            let hold = Vec3::new(t.to.0.x + g.x, 0, t.to.0.z + g.z);
                                            let place = match (middle, axis) {
                                                (Some(m), Some(a)) => crate::assembly::end_place(
                                                    hold,
                                                    m,
                                                    a,
                                                    load.reach(),
                                                    e.feet,
                                                ),
                                                _ => None,
                                            };
                                            let to = crate::assembly::unseat_place(
                                                e,
                                                t.to,
                                                place,
                                                across,
                                                &|p, q| way_is_ground(c, town, ground, *body, p, q),
                                            )?;
                                            Some((*e, to))
                                        })
                                        .collect();
                                    let walks = match wanted.is_empty() {
                                        true => Vec::new(),
                                        false => {
                                            let seated = std::cell::OnceCell::new();
                                            let loads = &self.loads;
                                            let bodies = &*c;
                                            let around = crate::assembly::Around {
                                                level: &|w| level_pass(bodies, town, ground, w),
                                                body: &|b| {
                                                    let lies = bodies.input(b)?.stance
                                                        == sim::controller::Stance::Lie;
                                                    Some((lies, bodies.build(b)?))
                                                },
                                                clear: &|t, a, b, r| {
                                                    seated
                                                        .get_or_init(|| {
                                                            fixed_seated(t, loads, ground).ok()
                                                        })
                                                        .as_ref()
                                                        .is_some_and(|(f, _)| {
                                                            crate::assembly::walk_clear(f, a, b, r)
                                                        })
                                                },
                                            };
                                            let walkable = |body: Id, p: Vec3, q: Vec3| {
                                                !bodies.carried(body)
                                                    && way_is_ground(
                                                        bodies, town, ground, body, p, q,
                                                    )
                                            };
                                            let crew_ids: Vec<Id> =
                                                members.iter().map(|m| m.body).collect();
                                            asm.unseat_steps(
                                                &tree,
                                                ground,
                                                now,
                                                &crew_ids,
                                                &t.carriers,
                                                t.to,
                                                &wanted,
                                                &walkable,
                                                &around,
                                            )
                                            .unwrap_or_default()
                                        }
                                    };
                                    let busy = c.carried(front) || c.carried(back);
                                    let ([f, k], walks) = crate::assembly::unseat_ends(
                                        [(front, f), (back, k)],
                                        walks,
                                        busy,
                                        &mut |[f, k]| {
                                            crew_at(f, k)
                                                .is_some_and(|crew| check((f, k), &crew).is_ok())
                                        },
                                    );
                                    out = walks;
                                    (f, k)
                                }
                                Err(_) => (f, k),
                            }
                        }
                        _ => (f, k),
                    };
                    let crew = crew_at(f, k);
                    // #8800: as a lift's carriers, each with the hands its grip takes, before anything is written.
                    let (check, _) = asm.take_check(
                        &tree,
                        &self.activities,
                        activity,
                        part,
                        (f, k),
                        ground,
                        a.verb == Verb::Unseat,
                        reach,
                        crew.as_ref(),
                    )?;
                    hands_free(c, &tree, &self.rules, part, needs(&check.carriers))?;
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
                        reach,
                        crew.as_ref(),
                    )?;
                    // Both ends were free of any track ([`crate::assembly::unseat_ends`]): each is carried on its walk now.
                    for w in &out {
                        if let Err(r) =
                            walk_track(c, ground, w).and_then(|track| c.carry(w.body, track))
                        {
                            eprintln!(
                                "worldd: {} did not walk out of its place: {r}",
                                show(w.body)
                            );
                        }
                    }
                    let (at, turn) = taken.to;
                    // #6152: a take its carriers all reach straight up holds its part there; any other at their middle.
                    let held = match taken.held {
                        true => Carry::straight_up(taken.from, taken.to),
                        false => taken.to,
                    };
                    face_holds(c, &taken.carriers, held);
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
                            admitted,
                            a.verb == Verb::Unseat,
                            taken.held,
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
                let holders: Vec<Id> = members.iter().map(|m| m.body).collect();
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
                // #7128: a lift or a landing waiting for its commit through the walkers' maps holds the crew's next
                // lift or set-down until it is written or refused.
                if self.carry_commits.contains_key(&activity)
                    || self.carry_landings.contains_key(&activity)
                {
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
                    // #5412: the lift's own checks, by which a crew's `ready` is judged too.
                    let (load, lay, facing) = self.lift_check(
                        c,
                        &tree,
                        slots,
                        ground,
                        ((front, f), (back, k)),
                        &sides,
                        crew,
                        board,
                    )?;
                    let audience = tree
                        .handle(activity)
                        .and_then(|h| tree.node(h))
                        .map(|n| n.audience())
                        .ok_or_else(|| refusal("activity-missing", show(activity)))?;
                    // #8446: a load lifted by two opposed side holds keeps its own place and turn and goes straight up.
                    let by_sides = self.by_side_holds(&tree, board, &load, lay.1, crew)?;
                    if by_sides {
                        // It is never turned to its carriers' line, and a way to a destination is searched for a load
                        // held along that line: not proven for this one.
                        if to.is_some() {
                            return Err(refusal(
                                "carry-unproven",
                                format!(
                                    "{}: a load lifted by its side holds is not turned, so its way to a destination \
                                     is not proven; next: carry:lift it with no destination, then walk it",
                                    show(board)
                                ),
                            ));
                        }
                        // The whole rise before it changes hands: past every fixed thing and seated part of its
                        // ground, low ones too, read as its carriers' floor has them and as its steps will. Read with
                        // the load lifted on a private copy, so its own resting box is not over it (on a slope that box
                        // is measured from the ground under it, not from its carriers' feet).
                        let mut projected = tree.frozen();
                        let mut preview = Carry::new(
                            activity,
                            board,
                            ground,
                            audience,
                            self.header.clone(),
                            self.rules.clone(),
                        );
                        preview.load = load;
                        preview.lift_as(&mut projected, now, f, k, lay, transfer, true)?;
                        let fixed = fixed_seated(&projected, &self.loads, ground)
                            .map_err(|e| refusal("carry-geometry", e))?
                            .0;
                        let floor = (f.y + k.y) / 2;
                        let from = load.lying(lay)?;
                        let up = Carry::straight_up(from, Carry::pose_at(f, k, load.carried)?);
                        sim::activity::carry::rise_way(
                            &fixed.seen_from(floor),
                            &load,
                            from,
                            up,
                            floor,
                        )?;
                    }
                    let fixed = match to {
                        Some(_) => {
                            // #5571: the parts seated on the ground are in the load's way too, but never the load's
                            // own resting box (#6494: a creator's edit records it on a load it places).
                            // The lift is made on a private copy first, so the scene reads the load as carried, and
                            // every other obstacle stays; neither its effects nor that carry enter the engine.
                            let mut projected = tree.frozen();
                            let mut preview = Carry::new(
                                activity,
                                board,
                                ground,
                                audience,
                                self.header.clone(),
                                self.rules.clone(),
                            );
                            preview.load = load;
                            preview.lift(&mut projected, now, f, k, lay, transfer)?;
                            Some(
                                fixed_seated(&projected, &self.loads, ground)
                                    .map_err(|e| refusal("carry-geometry", e))?
                                    .0,
                            )
                        }
                        None => None,
                    };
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
                    let mut carry = Carry::new(
                        activity,
                        board,
                        ground,
                        audience,
                        self.header.clone(),
                        self.rules.clone(),
                    );
                    carry.load = load;
                    let out_start = self.out.len();
                    // #5067: the lift is a track from where the load lies up into its carriers' hands, said at once.
                    // #7128: it is written with the walkers' maps at the next tick, so it starts then; one written
                    // later starts when it is ([`Engine::lift_written`]).
                    let start = now + sim::activity::carry::HOIST_TICK;
                    // #8446: kept where it lies or brought to its carriers' middle, decided once above.
                    let times = carry.lift_as(&mut tree, start, f, k, lay, transfer, by_sides)?;
                    carry.sides = sides
                        .iter()
                        .map(|(b, at)| (*b, Carry::place_of(f, k, *at)))
                        .collect();
                    self.take(&mut carry, Some((a.id, a.soul)));
                    self.activities.next = tree.next();
                    let by = (start, Actor::Soul(a.soul), Cause::Intent(a.id));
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
                    // #7128: the lift takes the load off its ground, so it is written with the walkers' maps, as a
                    // crew's take is: prepared off the clock, then committed in one transaction. Its carry begins
                    // when it is written ([`Engine::lift_written`]); the intent is answered then.
                    self.collect(Some((a.id, a.soul)));
                    let effects = self.out.split_off(out_start);
                    self.carry_ready.push(crate::assembly::Ready {
                        by: Some((a.id, a.soul)),
                        activity,
                        step: crate::assembly::Step::GenericLift,
                        effects,
                        holders: self.holders(activity),
                    });
                    self.carry_commits
                        .insert(activity, (carry, Some((a.id, a.soul))));
                } else {
                    let waits = self.waits_for_break_off(activity);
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
                    // #6501: a carry the world broke off and keeps while its landing is judged (#7408) comes down by
                    // that break-off; a set-down asked meanwhile waits for it, then is already done.
                    if waits {
                        self.hold(activity, a);
                        return Ok(());
                    }
                    // #7129: a load never lands on a body that does not hold it. Refused by the safety rule's name
                    // before the load moves, naming who stands there and the next step; the crew keeps holding.
                    let in_way = under(c, ground, &carry.landing(f, k)?, &holders);
                    if !in_way.is_empty() {
                        return Err(refusal(
                            replica::edit::BURIES,
                            format!(
                                "{}: {} stand{} where its load would rest; next: ask them to stand clear, or carry it \
                                 elsewhere, then carry:set-down {} again",
                                show(activity),
                                named(&tree, &in_way),
                                if in_way.len() == 1 { "s" } else { "" },
                                show(activity)
                            ),
                        ));
                    }
                    let by = (a.id, a.soul);
                    // #7353: never where its landing would be refused (a Soul it would cut off): judged off the clock
                    // before the load goes down, the crew holding it meanwhile, and refused by the guard's rule if so.
                    let planned = carry.planning_copy();
                    let judged = self.judge_landing(&tree, &planned, now, |p, t| {
                        p.set_down(t, now, ground, f, k, Some(by), transfer)
                            .map(|_| ())
                    });
                    match judged {
                        Ok(Judged::Clear) | Err(_) => {}
                        Ok(Judged::Pending) => {
                            self.hold(activity, a);
                            return Ok(());
                        }
                        Ok(Judged::Refused(found)) => {
                            let who: BTreeSet<Id> = found.iter().map(|u| u.soul).collect();
                            let rule = found.first().map_or(replica::edit::BURIES, |u| u.name);
                            return Err(refusal(
                                rule,
                                format!(
                                    "{}: its load would rest where {} could not walk out; next: carry it elsewhere, or \
                                     ask them to come out first, then carry:set-down {} again",
                                    show(activity),
                                    named(&tree, &who),
                                    show(activity)
                                ),
                            ));
                        }
                    }
                    let Some(carry) = self.carries.get_mut(&activity) else {
                        return Err(refusal("not-carried", show(activity)));
                    };
                    // A set-down's track straight down to rest, said at once; the load leaves the slot at its end.
                    let times = carry.set_down(&tree, now, ground, f, k, Some(by), transfer)?;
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

    /// The bodies outside `activity`'s crew standing where its load would rest if member `body` left now (#7250): its
    /// carry broken off and lowered straight down ([`Engine::carrier_leaves`], [`Carry::release_landing`]). Empty when
    /// the leave breaks no carry off: no carry, one already on its way down, or a side carrier the carry goes on without.
    fn leave_lands_on(&self, c: &Controller, activity: Id, body: Id) -> BTreeSet<Id> {
        let Some(carry) = self.carries.get(&activity) else {
            return BTreeSet::new();
        };
        let member = self
            .activities
            .members(activity)
            .is_some_and(|m| m.iter().any(|m| m.body == body));
        if !member || side_goes_on(carry, body).is_some() {
            return BTreeSet::new();
        }
        self.release_onto(c, carry, None)
    }

    /// The bodies outside `carry`'s crew standing where breaking it off now would rest its load (#7250, #7259): lowered
    /// straight down ([`Carry::release_landing`]), each body by its own class's radius ([`under`], as an asked set-down
    /// is judged, #7129), from `here` when it has no sample ([`Carry::release_landing`]). Empty when it keeps a track
    /// already, or when its landing cannot be worked out (not judged).
    fn release_onto(
        &self,
        c: &Controller,
        carry: &Carry,
        here: Option<(Vec3, replica::pose::Quat)>,
    ) -> BTreeSet<Id> {
        let holders: Vec<Id> = self
            .activities
            .members(carry.activity)
            .map(|m| m.iter().map(|m| m.body).collect())
            .unwrap_or_default();
        match carry.release_landing(here) {
            Ok(Some(outline)) => under(c, carry.ground, &outline, &holders),
            _ => BTreeSet::new(),
        }
    }

    /// #5665: crew `activity`'s node says the world set its `load` down (`why`, at a restart), so a walk that still names
    /// the crew is refused with it, even after another restart.
    fn set_down_by_world(
        &mut self,
        tr: &mut Tree,
        now: Micros,
        activity: Id,
        load: Id,
        why: &'static str,
    ) {
        let said = Value::Array(vec![
            load.to_value(),
            Value::Text(Name::new(why).expect("a name")),
        ]);
        let sets = vec![(sim::activity::carry::F_SET_DOWN, said)];
        match self.set_goal(tr, now, activity, sets) {
            Ok(()) => {
                self.set_down.insert(activity);
            }
            Err(r) => {
                eprintln!("worldd: {}'s set-down was not said: {r}", show(activity));
            }
        }
    }

    /// The world's own break-off of `carry` (`why`: its carriers apart, a blocked step, a part brought back to carriers
    /// apart, a restart) never sets its load down on a body outside its crew (#7259): when [`Engine::release_onto`] finds
    /// one, the carry is kept, put back among the carries with its crew holding its load where its last sample had it
    /// (or `here`), the world says why ([`Engine::say_waiting`]), and None is returned. A kept carry never steps: each
    /// tick judges it again ([`Engine::kept`]) and breaks it off as `why` once the place is clear. Otherwise the carry is
    /// handed back, to be broken off as before. `here` is [`Carry::release`]'s: the node's pose for a carry with no
    /// sample (after a restart), and its carriers' floor.
    fn kept_over(
        &mut self,
        c: &Controller,
        tree: &mut Tree,
        carry: Carry,
        here: Option<Here>,
        why: &'static str,
        by: (Micros, Actor, Cause),
    ) -> Option<Carry> {
        let in_way = self.release_onto(c, &carry, here.map(|h| h.0));
        let (activity, load) = (carry.activity, carry.board);
        // #7353, #7408: never comes down where its landing would be refused (a Soul it would cut off): judged off the
        // clock first, kept held meanwhile.
        if in_way.is_empty() {
            let now = by.0;
            let ground = carry.ground;
            let judged = self.judge_landing(tree, &carry, now, |p, t| {
                p.release(t, now, ground, here, why).map(|_| ())
            });
            match judged {
                Ok(Judged::Clear) | Err(_) => return Some(carry),
                Ok(Judged::Pending) => {}
                Ok(Judged::Refused(v)) => self.say_refused(tree, (activity, load), why, &v, by),
            }
            self.carries.insert(activity, carry);
            self.kept.insert(activity, (why, here));
            self.kept_judged.insert(activity);
            return None;
        }
        self.carries.insert(activity, carry);
        self.kept.insert(activity, (why, here));
        // #6501: bodies under the load: no landing is out to be judged, so a set-down waits for nothing; it is refused
        // at once, naming them.
        self.no_break_off(activity);
        self.say_waiting(tree, (activity, load), why, (None, None), in_way, by);
        None
    }

    /// Whether a set-down asked of crew `activity` waits for the world's break-off (#6501): its carry is kept while
    /// that landing is judged (#7408) and was not refused (a refused one stays held, so its set-down is judged as any
    /// other).
    fn waits_for_break_off(&self, activity: Id) -> bool {
        self.kept_judged.contains(&activity) && !self.refused.contains(&activity)
    }

    /// Crew `activity`'s carry is no longer kept for a landing being judged (#7408): a set-down that waited for its
    /// break-off ([`Engine::waits_for_break_off`]) runs again now, never left to its deadline. Whether it was kept so.
    fn no_break_off(&mut self, activity: Id) -> bool {
        let was = self.kept_judged.remove(&activity);
        if was {
            self.unhold(activity);
        }
        was
    }

    /// Says on crew `activity` that its `load` is kept held, as its landing where breaking its carry off (`why`) would
    /// rest it was refused by the guard (#7353), by the first finding's rule, naming the bodies it found (`souls:set-down-
    /// waiting`): unless the world last said so of the same bodies.
    fn say_refused(
        &mut self,
        tree: &mut Tree,
        (activity, load): (Id, Id),
        why: &'static str,
        found: &[replica::edit::Unsafe],
        by: (Micros, Actor, Cause),
    ) {
        let in_way: BTreeSet<Id> = found.iter().map(|u| u.soul).collect();
        if self.waiting_said.get(&activity) == Some(&in_way) {
            return;
        }
        let rule = found.first().map_or(replica::edit::BURIES, |u| u.name);
        let e = &mut self.activities;
        e.next = tree.next();
        let what = (None, None);
        if let Err(r) = e.set_down_waiting_for(tree, activity, load, (rule, why), what, &in_way, by)
        {
            eprintln!(
                "worldd: why {} keeps holding was not said: {r}",
                show(activity)
            );
        }
        self.waiting_said.insert(activity, in_way);
    }

    /// A carry broken off as a carrier is gone from the world (`why`, #7270): nobody holds that end, so it is never
    /// kept while it could come down. Straight down when no body outside the crew is there ([`Engine::release_onto`]);
    /// else on the nearest clear ground beside it ([`Carry::clear_aside`]: no body its landing would bury or touch there,
    /// judged by [`crate::setdown::landing_blockers`], and no fixed box over it), the
    /// world saying why on the crew with where ([`Engine::say_waiting`]). The carry is handed back to be broken off.
    /// With no clear ground within the load's own length it stays where it is, unsupported, kept as
    /// [`Engine::kept_over`] keeps one, and the world says so by name (`carry.no-clear-ground`, once): None.
    #[allow(clippy::too_many_arguments)]
    fn gone_down(
        &mut self,
        c: &Controller,
        tree: &mut Tree,
        mut carry: Carry,
        here: Option<Here>,
        why: &'static str,
        by: (Micros, Actor, Cause),
        straight: bool,
    ) -> Option<Carry> {
        let from = here.map(|h| h.0);
        let in_way = self.release_onto(c, &carry, from);
        let (activity, load, ground) = (carry.activity, carry.board, carry.ground);
        // Every body counts where it is set down, its own carriers' too; with no map of the ground, nowhere is clear.
        let bodies = |q: &sim::activity::carry::Quad| under(c, ground, q, &[]);
        // The places beside are judged for burying and contact as their landing will be (`landing_blockers`: a body's
        // contact and the walkers' ground cut round the load where it rests); unjudged, a place is not clear.
        let t: &Tree = tree;
        let entries = Arc::clone(&self.entries);
        let with = (&*entries, by.0);
        let rests = |q: &sim::activity::carry::Quad, band: [i64; 2]| {
            crate::setdown::landing_blockers(t, with, c, ground, q, band)
                .is_ok_and(|v| v.is_empty())
        };
        // #7353: straight down when no body outside the crew is there, then the nearest places beside: each judged in
        // turn by its landing's own guard, off the clock, before the load goes down (a Soul it would cut off too). The
        // first clear one is where it goes down; while one is out, the load is kept held.
        // A member's leave with nobody outside the crew under the load (`straight` false: judged by #7250 before it)
        // comes straight down at once, its landing judged by its own guard as it lands.
        if in_way.is_empty() && !straight {
            return Some(carry);
        }
        let mut places: Vec<Option<[i64; 2]>> = Vec::new();
        if in_way.is_empty() {
            places.push(None);
        }
        let asides = Fixed::of(t, ground)
            .ok()
            .and_then(|f| {
                carry
                    .clear_asides(here, &f, bodies, rests, PROBE_PLACES)
                    .ok()
            })
            .unwrap_or_default();
        places.extend(asides.into_iter().map(Some));
        let now = by.0;
        let mut refused: Vec<replica::edit::Unsafe> = Vec::new();
        for place in places {
            carry.aside = place;
            let judged = self.judge_landing(tree, &carry, now, |p, t| {
                p.release(t, now, ground, here, why).map(|_| ())
            });
            match judged {
                Ok(Judged::Clear) | Err(_) => {
                    if let Some(d) = place {
                        self.say_waiting(
                            tree,
                            (activity, load),
                            why,
                            (None, Some(d)),
                            in_way.clone(),
                            by,
                        );
                    }
                    return Some(carry);
                }
                // Said once judged: where it goes down, or that nowhere is clear.
                Ok(Judged::Pending) => {
                    carry.aside = None;
                    self.carries.insert(activity, carry);
                    self.kept.insert(activity, (why, here));
                    return None;
                }
                Ok(Judged::Refused(v)) => refused.extend(v),
            }
        }
        carry.aside = None;
        if self.no_ground.insert(activity) {
            eprintln!(
                "worldd: carry.no-clear-ground: {} stays where it is, unsupported: no ground below it or beside it \
                 within its own length is clear ({})",
                show(load),
                named(
                    tree,
                    &in_way
                        .iter()
                        .copied()
                        .chain(refused.iter().map(|u| u.soul))
                        .collect()
                ),
            );
        }
        self.carries.insert(activity, carry);
        self.kept.insert(activity, (why, here));
        if in_way.is_empty() {
            self.say_refused(tree, (activity, load), why, &refused, by);
        } else {
            self.say_waiting(tree, (activity, load), why, (None, None), in_way, by);
        }
        None
    }

    /// Says on crew `activity` that its `load` is kept held, as breaking off its carry (`why`, by `leaver` when a
    /// member's leave) would set it down on the bodies `in_way` (#7250, #7259: `souls:set-down-waiting`), or (#7270) is
    /// set down `aside` of them, unless the world last said so of the same bodies. A word not said is logged and
    /// changes nothing else.
    #[allow(clippy::too_many_arguments)]
    fn say_waiting(
        &mut self,
        tree: &mut Tree,
        (activity, load): (Id, Id),
        why: &'static str,
        (leaver, aside): (Option<Id>, Option<[i64; 2]>),
        in_way: BTreeSet<Id>,
        by: (Micros, Actor, Cause),
    ) {
        if aside.is_none() && self.waiting_said.get(&activity) == Some(&in_way) {
            return;
        }
        let e = &mut self.activities;
        e.next = tree.next();
        let what = (leaver, aside);
        if let Err(r) = e.set_down_waiting(tree, activity, load, why, what, &in_way, by) {
            eprintln!(
                "worldd: why {} keeps holding was not said: {r}",
                show(activity)
            );
        }
        self.waiting_said.insert(activity, in_way);
    }

    /// Carrier `body` leaves `activity` (a leave, or its retire), for `by`'s intent and Soul, before the leave is
    /// written: a carry it is in breaks off, its load set down where it is (`souls:partner-left`, 0.135 C3), unless
    /// it is a side carrier and the load's crew is left without it (0.135 C5), when the carry goes on with its place
    /// empty and the world says so (`souls:carry-going-on`, `souls:carrier-left`).
    #[allow(clippy::too_many_arguments)]
    fn carrier_leaves(
        &mut self,
        c: &Controller,
        tree: &mut Tree,
        activity: Id,
        body: Id,
        now: Micros,
        by: (Id, Id),
        judged: bool,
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
        if let Some(i) = side_goes_on(&carry, body) {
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
        // #7270: never onto a body outside the crew (a leave was judged before it, #7250; a retire or a Soul gone is
        // set down beside it, [`Engine::gone_down`]).
        let w = (now, Actor::Soul(by.1), Cause::Intent(by.0));
        let why = "souls:partner-left";
        let here = self.kept.get(&activity).and_then(|k| k.1);
        let last = self
            .activities
            .members(activity)
            .is_some_and(|m| m.len() == 1);
        let kept = match self.gone_down(c, tree, carry, here, why, w, judged) {
            // #7353: the last member gone leaves nobody to hold the load while its landing is judged: it comes straight
            // down as before when no body outside the crew is under it; never where its guard refused it (#7408).
            None if last && self.probe_out(activity) && !self.landing_refused(activity) => {
                match self.carries.remove(&activity) {
                    Some(k) if self.release_onto(c, &k, here.map(|h| h.0)).is_empty() => {
                        self.kept.remove(&activity);
                        Some(k)
                    }
                    Some(k) => {
                        self.carries.insert(activity, k);
                        None
                    }
                    None => None,
                }
            }
            kept => kept,
        };
        let Some(mut carry) = kept else {
            // The last member going takes the crew's node with it: a load with no clear ground to come down on is left
            // where it is held, on the ground and out of the crew, unsupported.
            if last && let Some(mut carry) = self.carries.remove(&activity) {
                self.kept.remove(&activity);
                let transfer = self
                    .mint
                    .mint()
                    .map_err(|e| refusal("id-counter-exhausted", e.to_string()))?;
                let ground = carry.ground;
                carry.leave_held(tree, now, ground, here.map(|h| h.0), transfer)?;
                let effects: Vec<Effect> = carry.log.parts.drain(..).flatten().collect();
                self.activities.stream.extend(effects);
                self.activities.next = tree.next();
                let_go(&mut self.activities, tree, activity, w);
                self.unhold(activity);
            }
            // #7408: kept while its landing is judged, as after a lowering: the front's own leave lets it walk on; a
            // partner's stops the front's walk with the carry.
            match self.led.get(&activity).map(|l| l.front) {
                Some(front) if front == body => {
                    self.led.remove(&activity);
                }
                Some(_) => {
                    self.broke.insert(activity, why);
                }
                None => {}
            }
            return Ok(());
        };
        if let Err(r) = self.broke_off(&mut carry, tree, now, here, why, Some(by)) {
            self.unhold(activity);
            return Err(r);
        }
        // #5067: the load goes down on its track, its node kept until it rests. The last member going (a retire: a
        // leave of the last waits) takes the node with it, so its load is set down at once.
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
            let at = n
                .place()
                .ok_or_else(|| refusal("carry-grips", show(load)))?;
            let held = (at.position, at.orientation);
            let holds = self.holds_for(activity, n.kind().as_str(), held, sides)?;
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
        self.holds_reach(tree, slots, activity, h)
            .into_iter()
            .filter_map(|(ground, carrier)| {
                let (on, feet) = stands(c, carrier.body).ok()?;
                (on == ground).then_some(crate::assembly::Carrier { feet, ..carrier })
            })
            .collect()
    }

    /// Each contact of holds `h` with crew `activity`'s part, before where its body stands is read
    /// ([`Engine::reaches_of`]; #6300: the controller's tick asks with where its step would stand it): the crew's
    /// ground, where its feet must be for the contact to count, and the contact with no feet yet.
    fn holds_reach(
        &self,
        tree: &Tree,
        slots: &Slots,
        activity: Id,
        h: &Holds,
    ) -> Vec<(Id, crate::assembly::Carrier)> {
        let Some(at) = tree
            .handle(h.load)
            .and_then(|n| tree.node(n))
            .filter(|n| n.parent() == Some(activity))
            .and_then(|n| n.place())
        else {
            return Vec::new();
        };
        let Some(ground) = tree
            .handle(activity)
            .and_then(|n| tree.node(n))
            .and_then(|n| n.parent())
        else {
            return Vec::new();
        };
        let grips = tree
            .handle(h.load)
            .and_then(|n| tree.node(n))
            .and_then(|n| self.grips.for_kind(n.kind().as_str()));
        h.holds
            .iter()
            .filter_map(|hold| {
                let [a, b] = hold.hands;
                let mid = Vec3::new((a.x + b.x) / 2, (a.y + b.y) / 2, (a.z + b.z) / 2);
                let g = at.orientation.rotate(mid).ok()?;
                // Both hands' contacts on the crew's ground: admission checks each of an authored pair (#7755).
                let contact = |p| {
                    at.orientation.rotate(p).ok().map(|p| {
                        Vec3::new(
                            at.position.x + p.x,
                            at.position.y + p.y,
                            at.position.z + p.z,
                        )
                    })
                };
                let authored = grips.is_some_and(|g| crate::assembly::authored_hands(g, hold));
                let carrier = crate::assembly::Carrier {
                    hands: match authored {
                        true => Some([contact(a)?, contact(b)?]),
                        false => None,
                    },
                    body: hold.body,
                    feet: Vec3::ZERO,
                    reach: slots.reach_of(hold.body),
                    grip: Vec3::new(
                        at.position.x + g.x,
                        at.position.y + g.y,
                        at.position.z + g.z,
                    ),
                };
                Some((ground, carrier))
            })
            .collect()
    }

    /// The fixed geometry of each ground a carry is on, read again where it is stale (0.135 C7, [`FixedRead`]): the
    /// walkers' ground has changed since (`versions`, G3's) or a carry on it has begun or ended (a load taken, lifted
    /// or set down, which no walker's map sees); each carry by its activity and when it began, as a crew's id outlives
    /// its carry (set down, then taking another part). Returns the grounds that could not be read, each with why.
    fn read_fixed(&mut self, tr: &Tree, versions: &sim::ground::Versions) -> BTreeMap<Id, String> {
        let mut on: BTreeMap<Id, Vec<(Id, Micros)>> = BTreeMap::new();
        for (a, c) in &self.carries {
            let began = c.track.first().map_or(0, |s| s.0);
            on.entry(c.ground).or_default().push((*a, began));
        }
        // Set-downs can change fixed material even when the walking map stays current.
        for s in self.stance_face.values() {
            on.entry(s.ground).or_default();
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
        unread
    }

    /// The carries' say in the bodies' step that follows (#6300, [`CarryJoint`]): each crew's bodies and its load
    /// take every tick of the controller together, or the crew stands. The fixed geometry of the carries' grounds is
    /// read here, before the bodies step ([`Engine::read_fixed`]), into the cache the engine's tick reads: the tick
    /// checks no step its controller has judged, so the two never judge one step twice.
    pub fn joint<'a>(
        &'a mut self,
        live: &'a Tree,
        versions: &sim::ground::Versions,
    ) -> CarryJoint<'a> {
        for step in self.stance_face.values_mut() {
            step.check_ground(versions);
        }
        self.joint_held.clear();
        self.joint_asked.clear();
        if !self.carries.is_empty() || !self.stance_face.is_empty() {
            self.read_fixed(live, versions);
        }
        CarryJoint {
            e: self,
            live,
            loads: BTreeMap::new(),
        }
    }

    fn take(&mut self, carry: &mut Carry, by: Option<(Id, Id)>) {
        let effects: Vec<Effect> = carry.log.parts.drain(..).flatten().collect();
        self.push(effects, by);
    }

    fn push(&mut self, effects: Vec<Effect>, by: Option<(Id, Id)>) {
        for mut e in effects {
            if let Some((intent, soul)) = by
                && !steps::own_leave_row(&e)
            {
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

    /// Where a wait for work done off the clock thread (a commit out with the edit checker, a seating tried again
    /// for a stale map) is counted from, when it starts in the tick that starts at `now` (#8305, by #8614's rule for
    /// an act's open time): the newest tick due by the clock, when this one runs late. A world behind its clock runs
    /// its owed ticks back to back, each at its own past start: counted from there, a wait of ten world seconds is
    /// over in a fraction of a real one, before the work can come back. On time it is `now`. The clock's reading is
    /// an input from outside: counted from past the tick's start it is told to the recorder ([`Engine::counted_late`]),
    /// and a replay given it back counts from the same world time and gives the wait up at the same tick.
    pub(crate) fn opened(&mut self, now: Micros) -> Micros {
        let from = self.newest_due.map_or(now, |due| due.max(now));
        if from > now {
            self.counted_late = Some(from);
        }
        from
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
        self.start_member_moves(live, c, now, &mut tree);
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
                    self.loads.for_kind(n.kind().as_str())?,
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
                .filter_map(|m| c.body(m.body))
                .find(|m| {
                    m.pose.frame.node == ground
                        && m.pose.frame.slot.is_none()
                        && matches!(m.pose.support, replica::pose::Support::Surface { .. })
                })
                .and_then(feet)
                .map(|at| at.y);
            // A restarted load can be partway through a lift or lowering. Its actual held
            // clearance decides which boxes can support it and where it can slide aside.
            if let Some(floor) = floor {
                carry.load = carry.load.at_height(here.0.y, floor);
            }
            let why = "souls:world-restarted";
            // #7259: never onto a body outside the crew: kept held while one stands there.
            let world = (now, Actor::World, Cause::World);
            let Some(mut carry) = self.kept_over(c, tr, carry, Some((here, floor)), why, world)
            else {
                continue;
            };
            match self.broke_off(&mut carry, tr, now, Some((here, floor)), why, None) {
                Ok(()) => {
                    if carry.lowering() {
                        self.carries.insert(activity, carry);
                    }
                    self.set_down_by_world(tr, now, activity, load, why);
                }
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
            let mut again = Vec::new();
            // A carry that ended any other way (set down when asked, its crew gone) is no longer kept.
            let carries = &self.carries;
            self.kept.retain(|a, _| carries.contains_key(a));
            self.waiting_said.retain(|a, _| carries.contains_key(a));
            self.no_ground.retain(|a| carries.contains_key(a));
            self.unjudged.retain(|a, _| carries.contains_key(a));
            self.refused.retain(|a| carries.contains_key(a));
            let kept = &self.kept;
            self.kept_judged.retain(|a| kept.contains_key(a));
            self.kept_more.retain(|a, _| kept.contains_key(a));
            // #7353: an ended carry's verdicts go; one still out is kept, so its answer finds it (one out at a time, in
            // the order sent).
            self.probes.retain(|a, p| {
                if !carries.contains_key(a) {
                    p.retain(|x| x.answer.is_none());
                }
                !p.is_empty()
            });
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
                // #7259: a carry kept from a break-off never steps; it is judged again (a carrier gone, above, is not
                // kept: nobody holds its end).
                if self.kept.contains_key(activity) {
                    again.push(*activity);
                    continue;
                }
                // 0.135 C3: one stopped (or its connection is gone) while the other walked on; C5, a side carrier
                // drifted from its place.
                if carry.stretched(f, k) || carry.side_apart(f, k, &sides).is_some() {
                    apart.push(*activity);
                    // #5441: who is off its place, how far, and what is in its way.
                    let lead = self.led.get(activity).map(|l| l.front);
                    let span = span_now(carry, self.led.get(activity), self::apart(f, k));
                    let o = off_place((span, &carry.sides), [(fb, f), (kb, k)], &sides, lead);
                    let thing = in_the_way(tr, carry.ground, *activity, o.at, o.place);
                    offs.insert(*activity, (o, thing));
                } else {
                    step.push((*activity, [fb, kb], f, k));
                }
            }
            for (list, why, keep) in [
                (gone, "souls:partner-left", false),
                (apart, "souls:carriers-apart", true),
            ] {
                for a in list {
                    let Some(mut carry) = self.carries.remove(&a) else {
                        continue;
                    };
                    // #6300: a step its crew took with it at an earlier tick of the controller is its last sample.
                    self.joint_held.remove(&a);
                    write_before_break(&mut carry, tr, now);
                    // #7259: never onto a body outside the crew: kept held while one stands there. A carrier gone from
                    // the world leaves nobody holding its end: that carry is not kept.
                    let world = (now, Actor::World, Cause::World);
                    // #7270: a carrier gone is never kept while the load can come down: on clear ground beside.
                    let kept_here = self.kept.get(&a).and_then(|k| k.1);
                    let kept = match keep {
                        true => self.kept_over(c, tr, carry, None, why, world),
                        false => self.gone_down(c, tr, carry, kept_here, why, world, true),
                    };
                    let Some(mut carry) = kept else {
                        // #7408: a led carry kept while its landing is judged stops its walk now, said as it would be.
                        if keep
                            && self.led.contains_key(&a)
                            && self.kept_judged.contains(&a)
                            && let (Some((o, t)), Some(k)) = (offs.remove(&a), self.carries.get(&a))
                        {
                            self.broke.insert(a, why);
                            let rest = k.track.last().map_or(Vec3::ZERO, |s| s.1);
                            let next = format!(
                                "set down at {},{} m if clear; next: part take {} {}",
                                metres(rest.x),
                                metres(rest.z),
                                show(a),
                                show(k.board)
                            );
                            self.broke_said
                                .insert(a, format!("{}; {next}", off_words(&o, t)));
                            self.kept_more.insert(a, off_fields(&o, t));
                        }
                        continue;
                    };
                    let off = offs.remove(&a);
                    let more = off.map_or_else(BTreeMap::new, |(o, t)| off_fields(&o, t));
                    // A carry kept since a restart has no sample: it comes down from where it was found, and the
                    // crew's node says so (#5665).
                    let found = self.kept.get(&a).copied().filter(|k| k.1.is_some());
                    let here = found.and_then(|k| k.1);
                    let load = carry.board;
                    match self.broke_off_with(&mut carry, tr, now, here, why, None, more) {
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
                            if let Some((was, _)) = found {
                                self.set_down_by_world(tr, now, a, load, was);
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
            // #7259: each carry kept from a break-off is judged again; once the place is clear it breaks off as it would
            // have (a restart's, from where the node was found, and said on the crew's node, #5665).
            for a in again {
                let (Some(carry), Some((why, here))) =
                    (self.carries.remove(&a), self.kept.get(&a).copied())
                else {
                    continue;
                };
                let world = (now, Actor::World, Cause::World);
                // #7353: a carrier gone is judged again as it was first (straight down, else beside), never kept_over's
                // way, which waits for the place below.
                let kept = if why == "souls:partner-left" {
                    self.gone_down(c, tr, carry, here, why, world, true)
                } else {
                    self.kept_over(c, tr, carry, here, why, world)
                };
                let Some(mut carry) = kept else {
                    continue;
                };
                let load = carry.board;
                let more = self.kept_more.remove(&a).unwrap_or_default();
                match self.broke_off_with(&mut carry, tr, now, here, why, None, more) {
                    Ok(()) => {
                        if carry.lowering() {
                            self.carries.insert(a, carry);
                        }
                        if here.is_some() {
                            self.set_down_by_world(tr, now, a, load, why);
                        }
                        if self.led.contains_key(&a) {
                            self.broke.insert(a, why);
                        }
                        if let Some(s) = self.asm.as_mut() {
                            s.ended(a);
                        }
                    }
                    Err(r) => {
                        eprintln!("worldd: a kept carry was not set down: {r}");
                        self.unhold(a);
                    }
                }
            }
            // 0.135 C7: every step is checked against its ground's fixed geometry, read again only when the walkers'
            // ground has changed since (`versions`, G3's) or a carry on it has begun or ended (a load taken, lifted or
            // set down, which no walker's map sees); each carry by its activity and when it began, as a crew's id
            // outlives its carry (set down, then taking another part). A step into it stops the carry, its load set
            // down where its last sample had it.
            let unread = self.read_fixed(tr, versions);
            let mut blocked = Vec::new();
            for (activity, ends, f, k) in step {
                // #6300: why a tick of the controller held its crew where it stood, if one did: it stops from there.
                let held = self.joint_held.remove(&activity);
                // A carry no tick of the controller asked about (none ran, or it began since) is checked here, as
                // ever: its bodies took no step with it. One it asked about is never checked again after they moved.
                let fresh = !self.joint_asked.contains(&activity);
                let Some(carry) = self.carries.get_mut(&activity) else {
                    continue;
                };
                // The lift's track it was on before this tick's steps, taken already or not: its end is said once.
                let lifting = match carry.staged {
                    Some(s) => s.lift,
                    None => carry.hoist.filter(|_| carry.lifting()),
                };
                // The sample of the steps its crew took with it is written first, whatever stopped it after.
                let wrote = carry.write_staged(tr, now);
                let (stop, done) = if let Some(e) = unread.get(&carry.ground) {
                    let said = format!("its ground's geometry could not be read ({e})");
                    (Some(Held { said, way: None }), wrote)
                } else if !fresh {
                    (held, wrote)
                } else {
                    // #5533: where its carriers had it, and where this step would take it; #6152: the held outline's
                    // ends there, about the node its carriers hold off their middle.
                    let from = carry.ends().ok().flatten();
                    let to = ([f.x, f.z], [k.x, k.z]);
                    let to = carry.held_ends(to).unwrap_or(to);
                    let done = match self.fixed.get(&carry.ground) {
                        // A new lift, or a tick without controller motion, can still move material.
                        Some(_)
                            if carry
                                .node_at(f, k)
                                .and_then(|node| carry.step_samples(now, node))
                                .is_ok_and(|s| {
                                    !carry_room::clear(
                                        tr,
                                        c,
                                        &|id| Some([*c.body(id)?; 2]),
                                        carry,
                                        ends,
                                        Some(&s),
                                        (&self.loads, &self.grips),
                                    )
                                }) =>
                        {
                            carry.hold_lift(now);
                            Ok(())
                        }
                        Some((_, _, g, _)) => carry.step(tr, now, f, k, g),
                        None => Err(refusal("carry-geometry", show(carry.ground))),
                    };
                    match done {
                        Err(r) if r.name == "carry-load-blocked" || r.name == "carry-geometry" => {
                            let way = from.map(|from| (from, to, f.y));
                            (
                                Some(Held {
                                    said: r.detail,
                                    way,
                                }),
                                Ok(()),
                            )
                        }
                        done => (None, done),
                    }
                };
                // Every entry leaves in the order it was written: the carries' samples with the words between them.
                let (board, ended) = (carry.board, lifting.is_some() && !carry.lifting());
                self.activities
                    .stream
                    .extend(carry.log.parts.drain(..).flatten());
                // A lift waiting on body clearance stays on the same track. Say why once,
                // with the interval from the lift's start to this first blocked write.
                if let Some(start) = carry.lift_wait() {
                    self.activities.next = tr.next();
                    if let Err(r) = self.activities.carry_track(
                        tr,
                        activity,
                        board,
                        "souls:lift-waiting",
                        (start, now),
                        Some("souls:body-in-way"),
                        (now, Actor::World, Cause::World),
                    ) {
                        eprintln!("worldd: a lift's wait was not said: {r}");
                    }
                }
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
                if let Err(r) = done {
                    eprintln!("worldd: a carry's sample was not written: {r}");
                }
                if let Some(Held { said, way }) = stop {
                    eprintln!("worldd: the carry {} stopped: {said}", show(activity));
                    blocked.push((activity, said, way));
                }
            }
            for (a, said, way) in blocked {
                let Some(carry) = self.carries.remove(&a) else {
                    continue;
                };
                // #7259: never onto a body outside the crew: kept held while one stands there.
                let world = (now, Actor::World, Cause::World);
                let why = "souls:carry-blocked";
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
                        .and_then(|m| goal_ends(&carry, led, m.body, from))
                        .and_then(|g| held_goal(&carry, g)),
                    _ => None,
                };
                let (thing, aside) = match (way, g) {
                    (Some(w), Some((g, s))) => {
                        blocked_by(tr, (g, s), &carry, w, lead.as_ref(), goal)
                    }
                    _ => (None, Vec::new()),
                };
                let Some(mut carry) = self.kept_over(c, tr, carry, None, why, world) else {
                    // #7408: a led carry kept while its landing is judged stops its walk now, said as it would be.
                    if self.led.contains_key(&a)
                        && self.kept_judged.contains(&a)
                        && let Some(k) = self.carries.get(&a)
                    {
                        self.broke.insert(a, why);
                        let rest = k.track.last().map_or(Vec3::ZERO, |s| s.1);
                        // The refusal's detail is at its length already: its words are the break-off's own; a refused
                        // landing is said on the crew (`souls:set-down-waiting`, `edit.would-cut-off`).
                        let words = blocked_words(k, thing, &said, rest, &aside);
                        self.broke_said.insert(a, words);
                        let more = thing
                            .map_or_else(BTreeMap::new, |t| BTreeMap::from([(6, t.to_value())]));
                        self.kept_more.insert(a, more);
                    }
                    continue;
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
            // #5067: each load on its way down, one sample a tick; at its track's end it rests, out of the crew's slot,
            // and the carry is over.
            for a in lower {
                // #7128: at its track's end the load's landing is written with the walkers' maps, judged against
                // the bodies as they stand then; until it is, the carry holds the load at its last sample.
                // It is prepared on the tick before the track's end, so it is written as the track ends.
                // One that could not be prepared, or was refused for a reason other than bodies in its way, is set
                // down on the clock as before (its recovery below), never left hanging.
                let mapped = !self.landings_unmapped.contains(&a);
                let end = self
                    .carries
                    .get(&a)
                    .and_then(|c| c.hoist)
                    .map(|h| h.t1)
                    .filter(|_| mapped);
                if end.is_some_and(|t1| now >= t1) {
                    let carry = self.carries.remove(&a).expect("carry checked above");
                    if let Err(error) = self.prepare_landing(tr, a, carry, now) {
                        eprintln!("worldd: a landing was not prepared: {error}");
                        self.landings_unmapped.insert(a);
                    }
                    continue;
                }
                let last = end.is_some_and(|t1| now + sim::activity::carry::HOIST_TICK >= t1);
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
                    Ok(false) if last => {
                        let carry = self.carries.remove(&a).expect("a carry lowering");
                        if let Err(error) = self.prepare_landing(tr, a, carry, now) {
                            eprintln!("worldd: a landing was not prepared: {error}");
                            self.landings_unmapped.insert(a);
                        }
                    }
                    Ok(false) => {}
                    Ok(true) => {
                        self.landings_unmapped.remove(&a);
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
                                self.landings_unmapped.remove(&a);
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
            // A world tick can contain zero controller steps or end between them.
            for key in s.fitting().map(|(key, _)| key).collect::<Vec<_>>() {
                if let Some((load, ..)) = self.set_held.get(&key)
                    && let Some(step) = s.fit_step(key, now)
                {
                    fit_room::Fit::new(tr, c, key, load).advance(
                        &|id| Some([*c.body(id)?; 2]),
                        step,
                        now,
                        true,
                    );
                }
            }
            for (key, why, ground, paths) in s.blocked_fits() {
                fit_room::stop_paths(c, town, ground, paths);
                s.refuse_set_in(key, why);
            }
            let samples = s.step(tr, now);
            self.send(samples);
        }
        if self.asm.as_ref().is_some_and(|s| s.setting_in()) {
            let tr = tree.get_or_insert_with(|| live.frozen());
            // FOR-FABLE 6: a fed part's walkers set off as its slide starts.
            for (ground, walks) in self.asm.as_mut().map(|s| s.slides(now)).unwrap_or_default() {
                for w in walks {
                    if let Err(r) =
                        walk_track(c, ground, &w).and_then(|track| c.carry(w.body, track))
                    {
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
                if back
                    && self
                        .asm
                        .as_mut()
                        .is_some_and(|s| start_wide_return(s, c, town, activity, ground, w, now))
                {
                    continue;
                }
                let at = c
                    .body(w.body)
                    .filter(|m| m.pose.frame.slot.is_none() && sim::index::place_of(m).0 == ground)
                    .and_then(feet);
                if !at.is_some_and(|at| way_is_ground(c, town, ground, w.body, at, w.to)) {
                    let why = refusal(
                        "part.way-blocked",
                        format!(
                            "{} could not step {} mm off its part's line: no ground there now",
                            show(w.body),
                            apart(w.from, w.to) / 1000
                        ),
                    );
                    eprintln!("worldd: {}", why.detail);
                    if !back && let Some(s) = self.asm.as_mut() {
                        s.refuse_set_in(activity, why);
                    }
                    continue;
                }
                if let Err(r) =
                    walk_track(c, ground, &w).and_then(|track| c.carry_on(w.body, track))
                {
                    eprintln!(
                        "worldd: {} did not step off its part's line: {r}",
                        show(w.body)
                    );
                }
            }
            if let Some(asm) = self.asm.as_mut() {
                guard_wide_passes(asm, c, town, false, now);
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
                                t.until,
                                t.back,
                                t.by,
                            )
                        })
                        .collect()
                })
                .unwrap_or_default();
            for (activity, node, holding, let_go, until, back, by) in tracks {
                // FOR-FABLE 6: a fed part's holds are said without a carrier who has let go, and with it again when
                // the part is back within its reach.
                // Review of #5386: one who let go is said again only where it reaches its hold from where it stands
                // now, and one who has left the crew meanwhile never.
                if let Some(mut said) = holds_on(tr, activity) {
                    let mut changed = false;
                    if let Some(full) = self.fed_holds.get(&activity) {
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
                        let bodies =
                            |h: &[grips::Hold]| h.iter().map(|x| x.body).collect::<Vec<_>>();
                        if bodies(&holds) != bodies(&said.holds) {
                            said.holds = holds;
                            said.since = now;
                            changed = true;
                        }
                    }
                    // A pause extends straight and fed returns alike. A later deadline
                    // preserves the contact start and the hands still holding the part.
                    if back && said.phase == grips::RETURN && said.until != Some(until) {
                        said.until = Some(until);
                        changed = true;
                    }
                    if changed {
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
            // #7566: each body judged by its own size class, as the put and the walkers' map judge it.
            s.due(tr, &self.activities, &mut self.mint, now, &|b| {
                class_radius(c, b)
            });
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
                .and_then(feet);
            // One still walking on (a set-in stopped mid-track) turns back from where it is. Beside a fed part it goes
            // back at the part's pace, from where it is, over what is left of the slide (review of #5386).
            let mut w = w;
            if let (Some(span), Some(at)) = (
                self.asm.as_ref().and_then(|s| s.slide_back(activity, now)),
                here,
            ) {
                w.speed = crate::assembly::pace(at, w.to, span);
            }
            if self
                .asm
                .as_mut()
                .is_some_and(|s| start_wide_return(s, c, town, activity, ground, w, now))
            {
                continue;
            }
            if !here.is_some_and(|at| way_is_ground(c, town, ground, w.body, at, w.to)) {
                eprintln!(
                    "worldd: {} stays where it stands: no ground straight back beside its part",
                    show(w.body)
                );
                continue;
            }
            if let Err(r) = walk_track(c, ground, &w).and_then(|track| c.carry_on(w.body, track)) {
                eprintln!(
                    "worldd: {} did not walk back beside its part: {r}",
                    show(w.body)
                );
            }
        }
        if let Some(asm) = self.asm.as_mut() {
            guard_wide_passes(asm, c, town, true, now);
        }
        // #5067, E209: the holders of a part just held standing walk to their stances beside its ends and
        // face it once there.
        if !self.stances.is_empty()
            || !self.stance_face.is_empty()
            || !self.carries.is_empty()
            || !self.approaching.is_empty()
        {
            self.stance_walks(live, c, town, now);
        }
        // #5067: each part on its way up or down turns as far as its lifter has walked.
        if !self.raising.is_empty() {
            let tr = tree.get_or_insert_with(|| live.frozen());
            self.raise_tick(tr, c, town, now);
        }
        // #7757: a raise's crew's hands go on to where a standing part is held, sampled until they are there.
        if !self.finishing_holds.is_empty() {
            let tr = tree.get_or_insert_with(|| live.frozen());
            self.finish_holds(tr, c, slots, now);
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
        // #5665: a crew the world set its load down for says so until it holds anything again (a lift or a take), or
        // its node is gone.
        // Read on this tick's own tree, where a set-down said in this tick already is.
        let said = tree.as_ref().unwrap_or(live);
        self.set_down.retain(|a| set_down_of(said, *a).is_some());
        let again: Vec<Id> = self
            .set_down
            .iter()
            .copied()
            .filter(|a| {
                self.carries.get(a).is_some_and(|c| !c.lowering())
                    || self.taking.contains_key(a)
                    || self.asm.as_ref().is_some_and(|s| s.busy(*a))
            })
            .collect();
        for a in again {
            let tr = tree.get_or_insert_with(|| live.frozen());
            let sets = vec![(sim::activity::carry::F_SET_DOWN, Value::Array(Vec::new()))];
            match self.set_goal(tr, now, a, sets) {
                Ok(()) => {
                    self.set_down.remove(&a);
                }
                Err(r) => eprintln!("worldd: the set-down of {} was not cleared: {r}", show(a)),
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
            // #6152: held off its carriers as it was before the set-in.
            if let Some((load, held, across)) = self.set_held.remove(&activity) {
                carry.load = load;
                carry.held = held;
                carry.across = across;
            } else if let Some(l) = self.held_load(tree, s.part, None) {
                carry.load = l;
            }
            let middle = match self.activities.members(activity) {
                Some([f, k, ..]) => match (stands(c, f.body), stands(c, k.body)) {
                    (Ok((_, f)), Ok((_, k))) => carry.node_at(f, k).ok().map(|n| [n.0.x, n.0.z]),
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
            // #7259: never onto a body outside the crew: kept held while one stands there.
            let w = (now, Actor::Soul(s.by.1), Cause::Intent(s.by.0));
            let why = "souls:carriers-apart";
            let Some(mut carry) = self.kept_over(c, tree, carry, None, why, w) else {
                continue;
            };
            match self.broke_off(&mut carry, tree, now, None, why, Some(s.by)) {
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
            if let Err(r) =
                self.carrier_leaves(c, &mut tree, activity, body, now, (intent, soul), true)
            {
                eprintln!("worldd: a carry was not set down at a retire: {r}");
            }
            let left = self.leave_member(&mut tree, c, ask, body, activity);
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
                if steps::own_leave_row(&e) {
                    return e;
                }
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
            if steps::own_leave_row(e) {
                continue;
            }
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
        let mut done = true;
        for activity in self.activities.ids() {
            done &= self.leave_for_world(tree, c, activity, soul, WorldLeave::Gone(since), now)
                != Left::Again;
        }
        done
    }

    /// One Soul's leave of `activity` taken by the world ([`Engine::gone_one`], [`Engine::withdraw_members`]), as its
    /// own leave would: a carry breaks off, a crew's hold is let go or its share kept, the one alone holding a part up
    /// keeps holding and is named once (`souls:hold-kept`). `why` says what the rest are told: `souls:member-gone`
    /// for a Soul gone, nothing here for a withdrawn kind (its end is told by [`Engine::withdraw_members`]).
    fn leave_for_world(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        activity: Id,
        soul: Id,
        why: WorldLeave,
        now: Micros,
    ) -> Left {
        let world = (now, Actor::World, Cause::World);
        let mut again = false;
        let Some(m) = self
            .activities
            .members(activity)
            .and_then(|ms| ms.iter().find(|m| m.soul == soul))
            .cloned()
        else {
            return Left::Not;
        };
        // A fitting crew still owns its workers' tracks until the commit or return.
        // Let the existing world retry free the worker and its parent membership together.
        if self.asm.as_ref().is_some_and(|asm| {
            asm.busy(activity)
                || self.activities.holder(m.body).is_some_and(|child| {
                    steps::member_parent(tree, child) == Some(activity) && asm.busy(child)
                })
        }) {
            return Left::Again;
        }
        let Some((audience, part)) = tree
            .handle(activity)
            .and_then(|h| tree.node(h))
            .map(|n| (n.audience(), n.parent()))
        else {
            return Left::Not;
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
            && let Err(r) =
                self.carrier_leaves(c, tree, activity, m.body, now, (m.intent, soul), true)
        {
            eprintln!(
                "worldd: gone {} not let go of {}: {r}",
                show(soul),
                show(activity)
            );
            return Left::Again;
        }
        let mut left = self.leave_member(tree, c, ask, m.body, activity);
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
                match why {
                    WorldLeave::Gone(since) => self
                        .activities
                        .member_gone(tree, activity, audience, m.body, soul, since, world),
                    WorldLeave::Withdrawn => Ok(()),
                }
            }
            // The part's only holder: it keeps holding (letting go would drop it), named once.
            Err(r) if r.name == "support.none" => {
                let n = self.activities.members(activity).map_or(0, <[_]>::len);
                kept = match why {
                    WorldLeave::Gone(since) => self
                        .kept_named
                        .insert((activity, soul), (since, n))
                        .is_none(),
                    WorldLeave::Withdrawn => {
                        self.withdraw_kept.insert((activity, soul), n) != Some(n)
                    }
                };
                Ok(())
            }
            Err(r) => {
                // #7343: no input reaches a leave refused, other than for support, after its carry broke off (only the
                // structure check or the commit could refuse its unlink); what it wrote stays, so nothing is rolled back.
                debug_assert!(!carried, "a leave refused after its carry broke off: {r}");
                again = true;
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
        if again { Left::Again } else { Left::Done }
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
                by: Some(by),
                activity,
                step: crate::assembly::Step::Retired,
                effects,
                holders: Vec::new(),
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
        c: &Controller,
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
        // 0.135 C4: only a load, a kind whose entry states its grips and crew, is carried (#7136: and reads).
        self.readable(plain(node.kind().as_str()))?;
        let mut load = *self.loads.for_kind(node.kind().as_str()).ok_or_else(|| {
            refusal(
                "lift-not-a-load",
                format!("{} ({})", show(board), plain(node.kind().as_str())),
            )
        })?;
        // #8725: never from under a body that uses a place of it, or of a thing that rests on it.
        let by: Vec<Id> = [front, back]
            .into_iter()
            .chain(sides.iter().map(|s| s.0))
            .collect();
        slots.not_in_use(c, tree, board, &by)?;
        let pose = |e| refusal("carry-pose", format!("{e:?}"));
        load = for_ends(load, c, front, back)?;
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
            .for_kind(node.kind().as_str())
            .map_or(&[][..], |g| &g[..]);
        load.check_lift(crew, xz(f), xz(k), xz(middle), axis, names)?;
        let on_plan: Vec<(Id, [i64; 2])> = sides.iter().map(|(b, at)| (*b, xz(*at))).collect();
        load.check_sides(crew, xz(f), xz(k), xz(middle), axis, &on_plan, names)?;
        let mut facing = None;
        // #5067: and each carrier within reach of the hold it will be said to have, the load lifted between
        // its front and its back: the lift admits no carrier a seating would then find out of reach.
        if let Some(grips) = self.grips.for_kind(node.kind().as_str()) {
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
            // #8800: each carrier, a side one too, with the hands its grip takes.
            hands_free(c, tree, &self.rules, board, needs(&holding))?;
            // E210: at the load's own height, its grips where a standing body holds it.
            let node = Carry::pose_at(f, k, load.carried)?;
            // #8446: by two opposed side holds the load is not brought between its carriers: it goes straight up
            // from where it lies, so each hand is judged at its own hold there and at carrying height, and nobody,
            // its carriers included, stands where it rises.
            let stations = match axis {
                Some(a) if crew == 2 => load.side_stations(names, xz(middle), a)?,
                _ => None,
            };
            let node = match stations {
                Some([back_at, front_at]) => {
                    let from = load.lying(lay)?;
                    let up = Carry::straight_up(from, node);
                    for at in [from, up] {
                        for h in &holding {
                            let Err(r) = crate::assembly::out_of_reach(std::slice::from_ref(h), at)
                            else {
                                continue;
                            };
                            let to = if h.body == front { front_at } else { back_at };
                            return Err(refusal(
                                "carry-grip-out-of-reach",
                                format!(
                                    "{}; next: stand at ({}, {}) mm",
                                    r.detail,
                                    to[0] / 1000,
                                    to[1] / 1000
                                ),
                            ));
                        }
                    }
                    lift_room::bodies_clear(tree, c, ground, &load, [from, up])?;
                    up
                }
                None => {
                    lifted
                        .reach(load.held()?, node, xz(middle), axis)
                        .map_err(|r| refusal("carry-grip-out-of-reach", r.detail))?;
                    crate::assembly::out_of_reach(&holding, node)
                        .map_err(|r| refusal("carry-grip-out-of-reach", r.detail))?;
                    node
                }
            };
            facing = Some((holding, node));
        }
        Ok((load, lay, facing))
    }

    /// Whether a crew of `crew` lifts `board`, lying turned `lay` and read as `load`, by two opposed side holds
    /// (#8446, [`Load::side_holds`]): straight up from where it lies and held there off its carriers
    /// ([`Carry::lift_as`]), never brought to their middle.
    fn by_side_holds(
        &self,
        tree: &Tree,
        board: Id,
        load: &Load,
        lay: replica::pose::Quat,
        crew: usize,
    ) -> R<bool> {
        let Some(names) = tree
            .handle(board)
            .and_then(|h| tree.node(h))
            .and_then(|n| self.grips.for_kind(n.kind().as_str()))
        else {
            return Ok(false);
        };
        Ok(crew == 2 && load.lies_along(lay)?.is_some() && load.side_holds(names)?.is_some())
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
        (part || self.loads.for_kind(&kind).is_some()).then_some(p)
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
        self.readable(&kind)?;
        if self.held_boxes.contains(&kind) || crate::assembly::stored_held_box(tree, load) {
            return Err(crate::assembly::held_part_unproven(
                tree, activity, load, false, None,
            ));
        }
        let Some(asm) = self.asm.as_ref().filter(|s| s.is_part(&kind)) else {
            self.lift_check(
                c,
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
        let admitted = self
            .loads
            .get(&kind)
            .map(|l| for_ends(*l, c, front, back))
            .transpose()?;
        let crew = match (self.grips.get(&kind), admitted.as_ref()) {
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
        let (taken, _) = asm.take_check(
            tree,
            &self.activities,
            activity,
            load,
            (f, k),
            ground,
            false,
            slots.shared_reach(&[front, back]),
            crew.as_ref(),
        )?;
        hands_free(c, tree, &self.rules, load, needs(&taken.carriers))?;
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
            // Only a crew's node is a kept hold.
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
            if !s.joint_link(tree, e.link) {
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
            .filter(|e| s.joint_link(tree, e.link))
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
            .and_then(|n| self.loads.for_kind(n.kind().as_str()).copied())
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
            .for_kind(pn.kind().as_str())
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
                .for_kind(n.kind().as_str())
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
                format!(
                    "{}: {} stand{} where it would lie; next: ask them to stand clear, then lay it down again",
                    show(part),
                    named(tree, &in_way),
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
            .for_kind(tree.node(h)?.kind().as_str())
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
            .and_then(|n| self.loads.for_kind(n.kind().as_str()))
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
                .for_kind(n.kind().as_str())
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
            .collect();
        let asm = self
            .asm
            .as_mut()
            .ok_or_else(|| refusal("seating-off", "the world's kinds join no parts"))?;
        // #5374: the bay's waits, in the same part.
        let mut effects = effects;
        effects.extend(asm.waits_written(tree, now, bay));
        asm.ready.push(crate::assembly::Ready {
            by: Some(by),
            activity,
            step: crate::assembly::Step::Laid,
            effects,
            holders: Vec::new(),
        });
        Ok(())
    }

    /// A part `r` (not a take) whose walkers' maps went stale before its commit (0.135 A2: a retiring holder's body
    /// left meanwhile; #5067: a raise's or a seating's end while bodies walk): prepared again from the world as it is
    /// then, once a tick, at most [`RETRIES`] times; `false` when it has been, and it is refused. A seating at the end
    /// of a raise's or a set-in's track (FOR-FABLE 15) is under way: it is prepared again for up to the world's seat wait
    /// ([`SEAT_WAIT`]) of world time from its first stale try, counted from where the clock has got to then
    /// ([`Engine::opened`], #8305), and its raise does not count that as a commit that never
    /// came back. Past it a raise stops held where it stands (`raise.map-busy`, never turned back); a set-in is refused.
    pub fn retry(&mut self, r: crate::assembly::Ready, now: Micros, live: &Tree) -> bool {
        if r.step.seating() {
            let since = match self.seat_since.get(&r.activity) {
                Some(since) => *since,
                None => {
                    let since = self.opened(now);
                    self.seat_since.insert(r.activity, since);
                    since
                }
            };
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
        if matches!(
            r.step,
            crate::assembly::Step::GenericLift | crate::assembly::Step::GenericLanding
        ) {
            if self.ready_current(&r).is_err() {
                return false;
            }
            self.carry_ready.push(r);
            return true;
        }
        match self.asm.as_mut() {
            Some(asm) => {
                asm.ready.push(r);
                true
            }
            None => false,
        }
    }

    /// Half of `part` in its own frame, µm (its entry's bounds): where its ends and faces are.
    fn half_width(&self, tree: &Tree, part: Id) -> Option<Vec3> {
        let n = tree.handle(part).and_then(|h| tree.node(h))?;
        Some(self.loads.for_kind(n.kind().as_str())?.half)
    }

    /// The load `part` is as its kind's entry states it, turned as it is held in its crew's slot (0.135 C4's
    /// `Load`), so a carry that breaks off sets it down the way it is held.
    fn held_load(&self, tree: &Tree, part: Id, admitted: Option<Load>) -> Option<Load> {
        let n = tree.handle(part).and_then(|h| tree.node(h))?;
        let l = admitted
            .as_ref()
            .or_else(|| self.loads.for_kind(n.kind().as_str()))?;
        let (at, turn) = n.place().map(|p| (p.position, p.orientation))?;
        Some(l.held_at(at, turn).unwrap_or(Load { turn, ..*l }))
    }

    /// The takes and seatings to commit through the walkers' maps (0.135 A2, `crate::answers`), and the seatings
    /// refused when their track ended (the intent, its Soul and why).
    pub fn assembled(&mut self) -> (Vec<crate::assembly::Ready>, Vec<(Id, Id, Refusal)>) {
        let mut ready = std::mem::take(&mut self.carry_ready);
        let refused = match self.asm.as_mut() {
            Some(s) => {
                ready.append(&mut s.ready);
                std::mem::take(&mut s.refused)
            }
            None => Vec::new(),
        };
        (ready, refused)
    }

    /// A crew's load at its lowering track's last sample (#7128): its final move out of the crew's slot onto the
    /// ground, the track said ended and the grips let go, made on a copy of `live` and sent to be committed with the
    /// walkers' maps ([`crate::assembly::Step::GenericLanding`]). Nothing of it is written until then; the carry is
    /// kept in [`Engine::carry_landings`] meanwhile, its load where its track left it.
    fn prepare_landing(
        &mut self,
        live: &Tree,
        activity: Id,
        mut carry: Carry,
        now: Micros,
    ) -> R<()> {
        let h = carry
            .hoist
            .ok_or_else(|| refusal("carry.landing-state", "no lowering track"))?;
        let mut candidate = live.frozen();
        // The landing's own time: its track's end, or now when that has passed.
        let now = now.max(h.t1);
        let mint = &mut self.mint;
        let result = carry.lower(&mut candidate, now, || {
            mint.mint()
                .map_err(|e| refusal("id-counter-exhausted", e.to_string()))
        });
        let mut effects: Vec<Effect> = carry.log.parts.drain(..).flatten().collect();
        // The live carry still holds the load: its track is kept until the landing is written.
        carry.hoist = Some(h);
        if !matches!(result, Ok(true)) {
            self.carries.insert(activity, carry);
            return result.and_then(|_| {
                Err(refusal(
                    "carry.landing-state",
                    "the lowering has not reached its last sample",
                ))
            });
        }
        let word = h.by.map_or((now, Actor::World, Cause::World), |(i, s)| {
            (now, Actor::Soul(s), Cause::Intent(i))
        });
        for e in &mut effects {
            e.envelope.actor = word.1;
            e.envelope.cause = word.2;
        }
        let start = self.activities.stream.len();
        self.activities.next = candidate.next();
        let said = self.activities.carry_track(
            &mut candidate,
            activity,
            carry.board,
            "souls:released",
            (h.t0, now),
            None,
            word,
        );
        if let Err(error) = said {
            self.activities.stream.truncate(start);
            self.carries.insert(activity, carry);
            return Err(error);
        }
        let_go(&mut self.activities, &mut candidate, activity, word);
        effects.extend(self.activities.stream.drain(start..));
        self.carry_ready.push(crate::assembly::Ready {
            by: h.by,
            activity,
            step: crate::assembly::Step::GenericLanding,
            effects,
            holders: self.holders(activity),
        });
        self.carry_landings.insert(activity, carry);
        Ok(())
    }

    /// The verdict on `carry`'s landing as `plan` would set it going down now, on a copy of `live` (#7353): the
    /// guard's, off the clock, from a judge-only part ([`crate::assembly::Step::Probe`]) sent the first time that rest is
    /// asked, while none of the crew's is out. Clear also when the guard refused it for something other than a body (as
    /// a landing so refused is set down on the clock, [`Engine::landing_unmapped`]).
    fn judge_landing(
        &mut self,
        live: &Tree,
        carry: &Carry,
        now: Micros,
        plan: impl FnOnce(&mut Carry, &mut Tree) -> R<()>,
    ) -> R<Judged> {
        if !self.judges {
            return Ok(Judged::Clear);
        }
        let activity = carry.activity;
        let mut copy = carry.planning_copy();
        let mut tree = live.frozen();
        plan(&mut copy, &mut tree)?;
        // Where it would rest: its track's end, or (set down at once, as a carry found after a restart with no sample
        // is) where its last sample has it.
        let rest = match copy.hoist {
            Some(h) => h.rest,
            None => {
                let (_, at, turn) = copy.track.last().copied().unwrap_or((
                    now,
                    Vec3::ZERO,
                    replica::pose::Quat::IDENTITY,
                ));
                (copy.ground, at, turn)
            }
        };
        let probes = self.probes.entry(activity).or_default();
        probes.retain(|p| {
            p.answer
                .as_ref()
                .is_none_or(|(at, _)| now < at + PROBE_KEPT)
        });
        if let Some(p) = probes.iter().find(|p| p.rest == rest) {
            return Ok(match &p.answer {
                None => Judged::Pending,
                Some((_, Ok(()))) => Judged::Clear,
                Some((_, Err(v))) => Judged::Refused(v.clone()),
            });
        }
        if probes.iter().any(|p| p.answer.is_none()) {
            return Ok(Judged::Pending);
        }
        // Asked too often without a verdict (its maps late each time): judged by its own guard as it lands instead.
        if self
            .unjudged
            .get(&activity)
            .is_some_and(|n| *n >= PROBE_TRIES)
        {
            self.unjudged.remove(&activity);
            return Ok(Judged::Clear);
        }
        // Its set-down and landing as they would be written: the track run to its end on the copy, ids minted from a
        // copy of the engine's counter, so nothing of it is the world's.
        let mut mint = self.mint.clone();
        let landed = match copy.hoist {
            Some(h) => copy.lower(&mut tree, h.t1.max(now), || {
                mint.mint()
                    .map_err(|e| refusal("id-counter-exhausted", e.to_string()))
            })?,
            None => true,
        };
        if !landed {
            return Err(refusal(
                "carry.landing-state",
                "a planned set-down did not reach its rest",
            ));
        }
        let effects: Vec<Effect> = copy.log.parts.drain(..).flatten().collect();
        eprintln!(
            "worldd: carry.landing-judged: {}'s landing is judged before it goes down",
            show(carry.board)
        );
        self.probes
            .entry(activity)
            .or_default()
            .push(Probe { rest, answer: None });
        self.carry_ready.push(crate::assembly::Ready {
            by: None,
            activity,
            step: crate::assembly::Step::Probe,
            effects,
            holders: self.holders(activity),
        });
        Ok(Judged::Pending)
    }

    /// An engine whose landings a checker judges off the clock (#7353, [`Engine::judge_landing`]).
    pub fn with_judges(mut self, judges: bool) -> Self {
        self.judges = judges;
        self
    }

    /// Whether crew `activity`'s carry broke off while a walk led it and is kept while its landing is judged (#7408):
    /// the walk stops now, with the break-off's reason.
    fn stopping(&self, activity: Id) -> bool {
        self.broke.contains_key(&activity) && self.kept.contains_key(&activity)
    }

    /// Whether crew `activity`'s load is about to go down (#7408): its landing judged off the clock now, or kept as it
    /// was and judged clear within [`PROBE_KEPT`] of `now` (it goes down on the next tick). A last member's leave waits
    /// for it, as for a lowering.
    fn judging(&self, activity: Id, now: Micros) -> bool {
        self.probe_out(activity)
            || (self.kept.contains_key(&activity)
                && self
                    .probes
                    .get(&activity)
                    .and_then(|p| p.last())
                    .is_some_and(|p| matches!(p.answer, Some((t, Ok(()))) if now - t < PROBE_KEPT)))
    }

    /// Whether any crew's landing is being judged off the clock (#7408): the world is not still meanwhile, so its
    /// answer is read before it sleeps.
    pub fn landing_judged(&self) -> bool {
        self.carries.keys().any(|a| self.probe_out(*a))
    }

    /// Whether crew `activity`'s landing was last refused by its guard (#7408), however long ago: a last member's leave
    /// never brings it straight down then; it is left where it is held.
    fn landing_refused(&self, activity: Id) -> bool {
        self.refused.contains(&activity)
    }

    /// Whether crew `activity`'s landing is being judged off the clock (#7353): a probe of it out, its answer not back.
    fn probe_out(&self, activity: Id) -> bool {
        self.probes
            .get(&activity)
            .is_some_and(|p| p.iter().any(|x| x.answer.is_none()))
    }

    /// The guard's verdict on crew `r.activity`'s judge-only landing (#7353): `Ok`, refused naming the Souls, or
    /// `None` when it could not be judged in time (its maps stale: asked again). The acts held meanwhile run again.
    pub fn probe_answered(
        &mut self,
        r: &crate::assembly::Ready,
        answer: Option<Result<(), Vec<replica::edit::Unsafe>>>,
        now: Micros,
    ) {
        if let Some(probes) = self.probes.get_mut(&r.activity) {
            match answer {
                Some(a) => {
                    self.unjudged.remove(&r.activity);
                    match &a {
                        Ok(()) => self.refused.remove(&r.activity),
                        Err(_) => self.refused.insert(r.activity),
                    };
                    if let Some(p) = probes.iter_mut().find(|p| p.answer.is_none()) {
                        p.answer = Some((now, a));
                    }
                }
                None => {
                    probes.retain(|p| p.answer.is_some());
                    *self.unjudged.entry(r.activity).or_default() += 1;
                }
            }
        }
        self.unhold(r.activity);
    }

    /// The bodies holding crew `activity`'s load (#7128): its members, who cannot change while it carries
    /// ([`carrying`]).
    fn holders(&self, activity: Id) -> Vec<Id> {
        self.activities
            .members(activity)
            .unwrap_or_default()
            .iter()
            .map(|m| m.body)
            .collect()
    }

    /// A landing refused for a reason other than bodies in its way (#7128: no ground, a stale map past its retries,
    /// no checker): set down on the clock from then, as before this cut, so a load never hangs at its track's end.
    pub fn landing_unmapped(&mut self, activity: Id) {
        self.landings_unmapped.insert(activity);
    }

    /// The bodies a landing waits for (#7128), said by the world as `souls:landing-waiting` on the crew: field 1 the
    /// crew, field 2 each finding as the checker named it (its rule's name, the Soul, the frame, the point, and the
    /// thing it uses with how, or nothing). Said when the bodies it waits for change; nothing when none.
    pub fn landing_wait(
        &mut self,
        ready: &crate::assembly::Ready,
        now: Micros,
        live: &Tree,
        findings: &[replica::edit::Unsafe],
    ) -> R<Vec<Effect>> {
        if ready.step != crate::assembly::Step::GenericLanding
            || findings.is_empty()
            || self.landing_waits.get(&ready.activity).map(Vec::as_slice) == Some(findings)
        {
            return Ok(Vec::new());
        }
        let signed = |n: i64| {
            u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
        };
        let facts = findings
            .iter()
            .map(|f| {
                Value::Array(vec![
                    Value::Bytes(f.name.as_bytes().to_vec()),
                    f.soul.to_value(),
                    f.node.to_value(),
                    Value::Array(vec![signed(f.at.x), signed(f.at.y), signed(f.at.z)]),
                    Value::Array(
                        f.thing
                            .map(|(thing, usage)| {
                                vec![
                                    thing.to_value(),
                                    Value::Uint(match usage {
                                        replica::edit::Use::In => 0,
                                        replica::edit::Use::On => 1,
                                        replica::edit::Use::Holds => 2,
                                    }),
                                ]
                            })
                            .unwrap_or_default(),
                    ),
                ])
            })
            .collect();
        let mut effect = crate::carrier::entry(
            live,
            ready.activity,
            Vec::new(),
            now,
            Cause::World,
            Actor::World,
        )?;
        effect.events = Some(vec![replica::effects::Event {
            name: Name::new("souls:landing-waiting").expect("a fixed event name"),
            fields: BTreeMap::from([(1, ready.activity.to_value()), (2, Value::Array(facts))]),
            changes: Vec::new(),
            rest: replica::effects::Rest::new(),
        }]);
        self.landing_waits.insert(ready.activity, findings.to_vec());
        Ok(vec![effect])
    }

    /// Each carrier's hold of crew `activity`'s load of `kind`, in its slot at `held`, its side carriers at `sides`;
    /// none for a kind that states no grips.
    fn holds_for(
        &self,
        activity: Id,
        kind: &str,
        held: (Vec3, replica::pose::Quat),
        sides: &[(Id, [i64; 2])],
    ) -> R<Vec<grips::Hold>> {
        let (front, back) = match self.activities.members(activity) {
            Some([f, b, ..]) => (f.body, b.body),
            _ => return Err(refusal("carry-grips", show(activity))),
        };
        match (self.grips.for_kind(kind), self.loads.for_kind(kind)) {
            (Some(g), Some(l)) => grips::assign(g, l, held, front, back, sides),
            _ => Ok(Vec::new()),
        }
    }

    /// Whether each carrier of a prepared lift, take or raise still has the hands its grip takes (#8800), just before its
    /// commit: ticks pass while the walkers' maps are prepared, and a carrier may have taken something up in them.
    pub fn hands_current(
        &self,
        c: &Controller,
        tree: &Tree,
        ready: &crate::assembly::Ready,
    ) -> R<()> {
        use replica::effects::{Body, TransferRec};
        if let (crate::assembly::Step::Taken, Some((part, two))) =
            (ready.step, self.raise_hands(ready.activity))
        {
            return hands_free(c, tree, &self.rules, part, two.into_iter());
        }
        let sides = match ready.step {
            crate::assembly::Step::GenericLift => {
                self.carry_commits.get(&ready.activity).map(|l| &l.0.sides)
            }
            crate::assembly::Step::Taken => self.taking.get(&ready.activity).map(|t| &t.4),
            _ => None,
        };
        let into = replica::pose::Frame {
            node: ready.activity,
            slot: Some(sim::activity::carry::SLOT),
        };
        let load = ready.effects.iter().find_map(|e| match &e.body {
            Body::Transfer(TransferRec::Leave { node, pose, .. }) if pose.frame == into => {
                Some((*node, (pose.position, pose.orientation)))
            }
            _ => None,
        });
        let (Some(sides), Some((load, held))) = (sides, load) else {
            return Ok(());
        };
        let Some(n) = tree.handle(load).and_then(|h| tree.node(h)) else {
            return Ok(());
        };
        let holds = self.holds_for(ready.activity, n.kind().as_str(), held, sides)?;
        let carriers = holds.iter().map(|h| (h.body, h.needs()));
        hands_free(c, tree, &self.rules, load, carriers)
    }

    /// Nothing is written into a hand that a crew's load has (#8800, [`sim::slots::hands::still_off_load`]).
    pub fn still_off_load(&self, c: &Controller, tree: &Tree, effects: &[Effect]) -> R<()> {
        sim::slots::hands::still_off_load(c, tree, &self.rules, effects)
    }

    /// A prepared lift is still the crew's own just before its commit (#7128): a member may have left, cancelling
    /// it, while the walkers' maps were prepared. Other steps are always current.
    pub fn ready_current(&self, ready: &crate::assembly::Ready) -> R<()> {
        if ready.step == crate::assembly::Step::GenericLift
            && self
                .carry_commits
                .get(&ready.activity)
                .is_none_or(|(_, by)| *by != ready.by)
        {
            return Err(refusal(
                "carry.lift-cancelled",
                "a carrier left before the lift was written",
            ));
        }
        // #8305: a seating that comes back after the wait for it was given up, its part already being laid down
        // again, is never written: the lowering the world said is the one that happens.
        if ready.step == crate::assembly::Step::Seated && self.raise_turned_back(ready.activity) {
            return Err(refusal(
                "part.turned-back",
                "the part was being laid down again before its seating was written",
            ));
        }
        // A holder gone from its crew meanwhile (left, or left the world) cancels its lift too.
        let members = self.activities.members(ready.activity).unwrap_or_default();
        if ready.step == crate::assembly::Step::GenericLift
            && !ready
                .holders
                .iter()
                .all(|b| members.iter().any(|m| m.body == *b))
        {
            return Err(refusal(
                "carry.lift-cancelled",
                "a carrier left before the lift was written",
            ));
        }
        Ok(())
    }

    /// A lift's own entries moved to `now` when it is written after the tick it was prepared for (#7128): its
    /// `souls:lift` word's track (fields 4 and 5) and its crew's first sample, at the track's start, by how late it
    /// is. Nothing else in the part is a time of the track.
    pub fn lift_from(effects: &mut [Effect], now: Micros) {
        let Some(lift) = Name::new("souls:lift").map(Value::Text) else {
            return;
        };
        let time = |v: Option<&Value>| match v {
            Some(Value::Uint(t)) => Micros::try_from(*t).ok(),
            _ => None,
        };
        let starts: BTreeMap<Id, Micros> = effects
            .iter()
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| ev.fields.get(&3) == Some(&lift))
            .filter_map(|ev| {
                let crew = read_id(ev.fields.get(&1)?).ok()?;
                Some((crew, time(ev.fields.get(&4))?))
            })
            .filter(|(_, t0)| *t0 < now)
            .collect();
        for e in effects.iter_mut() {
            for ev in e.events.iter_mut().flatten() {
                let crew = ev.fields.get(&1).and_then(|v| read_id(v).ok());
                let Some(t0) = crew.and_then(|c| starts.get(&c)).copied() else {
                    continue;
                };
                if ev.fields.get(&3) != Some(&lift) {
                    continue;
                }
                for k in [4, 5] {
                    if let Some(t) = time(ev.fields.get(&k)) {
                        let moved = u64::try_from(t + now - t0).unwrap_or(0);
                        ev.fields.insert(k, Value::Uint(moved));
                    }
                }
            }
            if let replica::effects::Body::Changes(cs) = &mut e.body {
                for c in cs.iter_mut() {
                    if let replica::effects::Change::Motion(m) = &mut c.change
                        && starts.get(&m.node) == Some(&m.at)
                    {
                        m.at = now;
                    }
                }
            }
        }
    }

    /// A crew's lift was written with the walkers' maps or refused (#7128): written, its carry begins now, its
    /// track said from now for as long as it was to take; refused, nothing of it was written and the crew holds
    /// nothing. Either way the acts held meanwhile run again.
    fn lift_written(&mut self, r: &crate::assembly::Ready, written: bool, now: Micros) {
        self.retried.remove(&r.activity);
        if self
            .carry_commits
            .get(&r.activity)
            .is_none_or(|(_, by)| *by != r.by)
        {
            return;
        }
        let Some((mut carry, by)) = self.carry_commits.remove(&r.activity) else {
            return;
        };
        if written {
            // The map's check takes no motion time: a lift written after the tick it was prepared for starts when
            // it is written, its entries moved to then before they were ([`lift_from`]).
            if let Some(h) = carry.hoist.as_mut().filter(|h| h.t0 < now) {
                let duration = h.t1 - h.t0;
                h.t0 = now;
                h.t1 = now + duration;
            }
            self.collect(by);
            if let Some(last) = carry.track.last_mut() {
                last.0 = now;
            }
            self.carries.insert(r.activity, carry);
        }
        self.unhold(r.activity);
    }

    /// A crew's landing was written with the walkers' maps or refused (#7128). Written, the load rests and the carry
    /// is over. Refused, the carry keeps holding the load where its track left it and its landing is prepared
    /// again each tick; the set-down that asked for it is answered by its refusal, so the wait is the world's.
    fn landing_written(&mut self, r: &crate::assembly::Ready, written: bool, _now: Micros) {
        self.retried.remove(&r.activity);
        let Some(mut carry) = self.carry_landings.remove(&r.activity) else {
            return;
        };
        // Its set-down is answered with this commit (`crate::answers`), not again when the carry ends.
        self.answering.remove(&r.activity);
        if written {
            self.landing_waits.remove(&r.activity);
            self.landed.insert(r.activity);
        } else {
            if let Some(h) = carry.hoist.as_mut() {
                h.by = None;
            }
            self.carries.insert(r.activity, carry);
        }
        // The acts held meanwhile run again: against a landed load, or a carry still lowering (whose last member's
        // leave waits again).
        self.unhold(r.activity);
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
        if r.step == crate::assembly::Step::GenericLanding {
            self.landing_written(r, written, now);
            return;
        }
        if r.step == crate::assembly::Step::GenericLift {
            self.lift_written(r, written, now);
            return;
        }
        let Some((intent, soul)) = r.by else {
            return;
        };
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
            .filter(|_| written && r.step.seating());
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
                match self.kept_word(&mut tree, r.activity, part, now, (intent, soul)) {
                    Ok(()) => self.collect(Some((intent, soul))),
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
                match self.kept_word(&mut tree, r.activity, part, now, (intent, soul)) {
                    Ok(()) => self.collect(Some((intent, soul))),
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
            if r.step.seating() && written {
                self.set_sides.remove(&r.activity);
                self.set_held.remove(&r.activity);
                let word = (now, Actor::Soul(soul), Cause::Intent(intent));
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
                self.collect(Some((intent, soul)));
            }
            self.stop_refused(&mut tree, now);
            return;
        }
        let Some((ground, at, turn, span, sides, from, lay, rested, admitted, unseat, held)) =
            taking
        else {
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
                soul,
                intent,
                at: now,
            };
            match self.unkeep(&mut tree, p, r.activity, ask) {
                Ok(()) => self.collect(Some((intent, soul))),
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
                if let Some(l) = self.held_load(live, part, admitted) {
                    carry.load = l;
                }
                // A take broken off on its track sets the part back only where it rested on the ground; one taken out
                // of a slot or a stand, already unjoined, goes straight down from where it is.
                carry.back = rested;
                let mut tree = live.frozen();
                let word = (now, Actor::Soul(soul), Cause::Intent(intent));
                // #5067: the take is a track from where the part was into its carriers' hands, said as a lift's is; its
                // carriers' span at the take is kept (a carry they let drift apart breaks off, 0.135 C3).
                // Who holds which grip is said as it is true (#5067): `souls:lift` while the part is on its way into
                // their hands, `souls:carry` once it is there (`souls:lifted`, or at once with no track).
                let mut phase = grips::CARRY;
                let took = carry
                    .take_up(now, from, (at, turn), span, (ground, lay.0, lay.1), !held)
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
                self.collect(Some((intent, soul)));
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
        let named = params.get(&CREW_WALK).and_then(|v| read_id(v).ok());
        // #5665: the world set the crew's load down (a restart), so a walk that still names the crew carries nothing:
        // it is refused, never walked as its Soul's own, whenever it comes.
        let set_down = |a: Id| {
            self.set_down
                .contains(&a)
                .then(|| set_down_of(live, a))
                .flatten()
                .map(|(load, why)| format!("{} was set down by the world ({why})", show(load)))
        };
        let Some(a) = self.loaded_crew(body) else {
            let a = named.filter(|a| self.member(*a, body))?;
            if replica::move_check::form(verb) != Some("walk") {
                return None;
            }
            let said = set_down(a)?;
            return Some(refusal(
                "crew.load-set-down",
                format!(
                    "{said}, so a walk naming crew {} carries nothing and is not taken; try: activity:leave {} \
                     (then walk on your own), or lift it again with the crew",
                    show(a),
                    show(a)
                ),
            ));
        };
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
            // #5665: a load the world is setting down is said so; a part on another track (an assembly's step) keeps
            // main's words.
            if self.carries.get(&a).is_some_and(Carry::lowering)
                && let Some(said) = set_down(a)
            {
                return Some(bound(format!(
                    "{said} and is on its way down, so this walk is not taken"
                )));
            }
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

    /// Whether `body` takes part in a live activity now (#7427): a member of one, or a holder in the holds one keeps on
    /// its node ([`holds_on`]), between moves too. A change to its build waits until it has left.
    pub fn takes_part(&self, live: &Tree, body: Id) -> bool {
        self.activities
            .memberships()
            .any(|(_, _, m)| m.iter().any(|m| m.body == body))
            || self
                .activities
                .ids()
                .into_iter()
                .any(|a| holds_on(live, a).is_some_and(|h| h.holds.iter().any(|h| h.body == body)))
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

    /// #7181: where crew walk `intent` of `body` (on `node`, to `goal`, µm) goes, when it leads a lifted load and the
    /// last metre ([`BEYOND_NEAR`]) of an end carrier's straight way to its place in the crew where the walk ends is not
    /// ground it may stand on (it passes a body's room round a post beside where the part goes, say). Both ends then go the same
    /// distance beyond their places, each on its own line from its hold, the least at which each one's straight way
    /// there is ground and it reaches its hold ([`crate::assembly::step_beyond`], as a set-in's carrier is stepped): the
    /// crew's node, between its ends, still goes where the walk takes it. Each end is judged with the crew where the walk
    /// ends: its node moved as `body`'s walk moves it, not turned. How far is kept for the walk ([`Led::out`]), so every
    /// carrier keeps its place from it; the walk's own goal, beyond its place, is returned. None leaves the walk as it
    /// was asked: one that turns its crew (its heading named, not asked here), leads no lifted load, or whose ends walk
    /// to their places where they may, or not within reach beyond them either. When `body` is a side carrier, its own
    /// goal is left as asked (None) while both ends still go beyond their places on its walk.
    #[allow(clippy::too_many_arguments)]
    pub fn crew_walk_goal(
        &mut self,
        live: &Tree,
        c: &Controller,
        slots: &Slots,
        town: &sim::walk::town::Town,
        intent: Id,
        body: Id,
        node: Id,
        goal: Vec3,
    ) -> Option<Vec3> {
        let a = *self.marked.get(&intent)?;
        // A walk that turns its crew (to a pose of its lift's way, say) is judged where it turns, not here.
        if self.turn_of(a, body, Some((node, goal)), None).is_some() {
            return None;
        }
        let carry = self
            .carries
            .get(&a)
            .filter(|k| k.ground == node && !k.lowering() && !k.lifting())?;
        let (at, turn) = carry.track.last().map(|(_, p, q)| (*p, *q))?;
        let members = self.activities.members(a)?;
        // #7315: each end's place where the walk ends is measured from the carry's own span about the walker's goal, as
        // its keepers' places are ([`crew_place`]), and the crew's node from those places as the carry holds it
        // ([`Carry::node_at`], off its carriers' middle after a take, #6152), never from where the walker and the ends
        // stand now: after a walk that took them beyond, they stand beyond already, and the next walk in would put the
        // node, and every place and hold judged from it, that much off.
        let (fe, be) = carry.ends().ok()??;
        let heading = [fe[0] - be[0], fe[1] - be[1]];
        if heading == [0, 0] {
            return None;
        }
        let leader = members.iter().position(|m| m.body == body)?;
        let lead = crew_place(carry, leader, body, 0)?;
        // Each member's place where the walk ends, its ends `out` beyond theirs.
        let place_at = |k: usize, e: &crate::assembly::Carrier, out: i64| -> Option<Vec3> {
            let own = crew_place(carry, k, e.body, out)?;
            let d = on_plan([own[0] - lead[0], own[1] - lead[1]], heading);
            Some(Vec3::new(goal.x + d[0], e.feet.y, goal.z + d[1]))
        };
        let place_of = |k: usize, e: &crate::assembly::Carrier| place_at(k, e, 0);
        let holds = holds_on(live, a)?;
        let carriers = self.reaches_of(live, c, slots, a, &holds);
        let ends = [members.first()?.body, members.get(1)?.body]
            .map(|e| carriers.iter().find(|x| x.body == e).copied());
        let [Some(front), Some(back)] = ends else {
            return None;
        };
        let to = {
            let n = carry
                .node_at(place_of(0, &front)?, place_of(1, &back)?)
                .ok()?
                .0;
            Vec3::new(n.x, at.y, n.z)
        };
        // Each end at its place where the walk ends, and the point `least` or more beyond it (within a step of
        // `least`) whose straight way from where it stands is ground and from which it reaches its hold.
        let beyond = |k: usize, e: &crate::assembly::Carrier, least: i64| -> Option<(i64, Vec3)> {
            let place = place_of(k, e)?;
            // Its straight way, as a set-in's carrier's is judged (a way bent round a body's room bends the node), over
            // its last [`BEYOND_NEAR`]: what it passes farther back is the walk's own way round.
            let ground = |p: Vec3| {
                let from = apart(e.feet, p);
                let near = if from > BEYOND_NEAR {
                    let t = |u: i64, v: i64| {
                        v + (i128::from(u - v) * i128::from(BEYOND_NEAR) / i128::from(from)) as i64
                    };
                    Vec3::new(t(e.feet.x, p.x), p.y, t(e.feet.z, p.z))
                } else {
                    e.feet
                };
                way_is_ground(c, town, node, e.body, near, p)
            };
            if least == 0 && ground(place) {
                return Some((0, place));
            }
            let moved = crate::assembly::Carrier { feet: place, ..*e };
            let far = |p: Vec3| apart(place, p) + STEP_EVEN >= least && ground(p);
            let p = crate::assembly::step_beyond(&moved, (to, turn), place, &far)?;
            Some((apart(place, p), p))
        };
        // #7576: how far beyond their places the ends stand as the walk begins: what the last walk took them out to, not
        // how far apart their feet stand now (a crew stretched by an end held up is not beyond its places).
        let from = self.led.get(&a).map_or(0, |l| l.out);
        let (mut f, mut k) = (beyond(0, &front, 0)?, beyond(1, &back, 0)?);
        if (f.0, k.0) == (0, 0) {
            if from == 0 {
                return None;
            }
            // Ends that start beyond come back in to their places only on a straight way that is ground: the keepers
            // ease each end from where it stands to its place at the goal by the share of the way walked, a straight
            // line behind a leader walking straight. Else each keeps the least offset, at most where it stands, whose
            // way is: beside what it passes, as far beyond as it already is, until a later walk from open ground.
            let clear = |out: i64| {
                [(0, &front), (1, &back)].into_iter().all(|(n, e)| {
                    place_at(n, e, out)
                        .is_some_and(|p| way_is_ground(c, town, node, e.body, e.feet, p))
                })
            };
            let out = least_clear(from, clear);
            self.outs.insert(intent, (from, out));
            if out == 0 {
                return None;
            }
            // The walker's own goal: its place, that far beyond, when it is an end.
            let (n, e) = if body == front.body {
                (0, &front)
            } else if body == back.body {
                (1, &back)
            } else {
                return None;
            };
            return place_at(n, e, out).map(|p| Vec3::new(p.x, goal.y, p.z));
        }
        // The farther of the two, for both: each is tried again from it until they agree.
        for _ in 0..4 {
            if (f.0 - k.0).abs() <= STEP_EVEN {
                self.outs.insert(intent, (from, f.0.max(k.0)));
                let own = if body == front.body { f.1 } else { k.1 };
                return (body == front.body || body == back.body)
                    .then_some(Vec3::new(own.x, goal.y, own.z));
            }
            let least = f.0.max(k.0);
            (f, k) = (beyond(0, &front, least)?, beyond(1, &back, least)?);
        }
        None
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
        // #7181: what a walk that never started kept for its ends goes with it.
        let marked = &self.marked;
        self.outs.retain(|id, _| marked.contains_key(id));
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
            // #7408: a carry kept as its landing was judged, or refused, goes on held with its crew's walk: nothing
            // rests where it would cut a Soul off, and the crew can always move on.
            if self.no_break_off(a) {
                self.kept.remove(&a);
                self.waiting_said.remove(&a);
            }
            let turn = self.turn_of(a, body, goal, heading);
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
                    out: self.outs.get(&intent).map_or(0, |o| o.1),
                    out_from: self.outs.remove(&intent).map_or(0, |o| o.0),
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
    /// stand in `c`, on their node (`sim::index::place_of`): `(activity, body, Soul, node, point, facing)`. `moving`
    /// are the bodies a skill runs on: every other body, carried by none, is at rest where it stands, as the spot
    /// tables have it, and a shape that closes up after a leave is laid clear of those that are not its members
    /// (#7111), where `town` says its members can stand and reach. A body whose only walk is a place walk of that
    /// activity (`place_walks`, by activity and body) has left it on its way: that walk ends where it stands this
    /// pass (`Bodies::take_places`), so it is at rest there too.
    pub fn pending_places(
        &mut self,
        c: &Controller,
        moving: &BTreeSet<Id>,
        place_walks: &BTreeSet<(Id, Id)>,
        town: &mut sim::walk::town::Town,
    ) -> Vec<(Id, Id, Id, Id, Vec3, replica::pose::Quat)> {
        let size = |b: Id| {
            c.build(b)
                .map_or(replica::kinds::sizes::Size::Standard, |x| x.size)
        };
        self.activities.pending_places(
            |b| {
                c.body(b)
                    .map(|m| (sim::index::place_of(m).0, m.pose.position))
            },
            size,
            |activity, node| {
                c.bodies()
                    .filter(|m| {
                        (!moving.contains(&m.id) || place_walks.contains(&(activity, m.id)))
                            && !c.carried(m.id)
                            && sim::index::place_of(m).0 == node
                    })
                    .map(|m| (m.id, m.pose.position, size(m.id)))
                    .collect()
            },
            |body, node, p| {
                let Some(from) = c
                    .body(body)
                    .map(|m| (sim::index::place_of(m).0, m.pose.position))
                else {
                    return false;
                };
                town.view_for(body)
                    .is_ok_and(|v| v.stand_reached(node, p, from).is_some())
            },
        )
    }

    /// Members whose taking of their places has ended (0.135 G3, [`crate::bodies::Taken`]), by (activity, body):
    /// placed, or left off their places where they stand (#7044), which face their activity's middle as any member
    /// left where it stands does. An activity's moves begin once every member's taking has ended, at `now` on a copy
    /// of `live`. Its entries wait in [`Engine::out`].
    pub fn placed(
        &mut self,
        live: &Tree,
        c: &mut Controller,
        taken: &crate::bodies::Taken,
        now: Micros,
    ) {
        for &(a, b) in &taken.off {
            self.activities.left_off(a, b);
        }
        // #423: one left where it stands turns to its activity's middle now.
        self.face_middles(live, c);
        if taken.placed.is_empty() && taken.off.is_empty() {
            return;
        }
        for &(a, b) in &taken.placed {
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

    /// Every member of a live crew on `live` (#5605): the spot tables keep no rest room from a place one of them holds.
    /// Two Souls walking hand in hand (0.135 R1) count as one: each keeps its place beside the other.
    pub fn crew_bodies(&self, live: &Tree) -> BTreeSet<Id> {
        let mut out: BTreeSet<Id> = self
            .activities
            .ids()
            .into_iter()
            .filter(|a| self.is_crew(live, *a))
            .filter_map(|a| self.activities.members(a))
            .flat_map(|m| m.iter().map(|m| m.body))
            .collect();
        for (_, leader, follower, _, beside) in self.following() {
            if beside.is_some() {
                out.extend([leader, follower]);
            }
        }
        out
    }

    /// The loose load a walk to `at` on `node` is to a place of (#5605): a part of a load's kind lying on `node` whose
    /// outline on the plan holds `at` once widened by where its carriers stand (its ends [`sim::activity::carry::REACH`]
    /// or [`sim::activity::carry::END_CLEAR`] beyond it, its sides [`sim::activity::carry::SIDE_REACH`] off it) and a
    /// walk's [`crate::assembly::PLACED`]; of several, the one whose middle is nearest. The spot tables keep no room
    /// between two places of one thing, as its def spaced them.
    pub fn place_of(&self, live: &Tree, node: Id, at: Vec3) -> Option<Id> {
        use sim::activity::carry::{END_CLEAR, REACH, SIDE_REACH};
        if self.loads.is_empty() {
            return None;
        }
        let placed = i128::from(crate::assembly::PLACED);
        let children = live.children(live.handle(node)?)?;
        children
            .iter()
            .filter_map(|&c| {
                let n = live.node(c)?;
                let load = self.loads.for_kind(n.kind().as_str())?;
                let p = n.place()?;
                let m = p.orientation.rotate(load.middle).ok()?;
                let d = [
                    i128::from(at.x - p.position.x - m.x),
                    i128::from(at.z - p.position.z - m.z),
                ];
                let far = d[0] * d[0] + d[1] * d[1];
                let near = match load.lies_along(p.orientation).ok()? {
                    Some(a) => {
                        let a = [i128::from(a[0]), i128::from(a[1])];
                        let l = (a[0] * a[0] + a[1] * a[1]).isqrt().max(1);
                        let along = (d[0] * a[0] + d[1] * a[1]).abs() / l;
                        let across = (d[1] * a[0] - d[0] * a[1]).abs() / l;
                        along <= i128::from(load.half_length + REACH.max(END_CLEAR)) + placed
                            && across <= i128::from(load.half_width + SIDE_REACH) + placed
                    }
                    None => far.isqrt() <= i128::from(load.half_length + REACH) + placed,
                };
                near.then(|| (far, n.id()))
            })
            .min()
            .map(|(_, id)| id)
    }

    /// Each load being carried, where its carry's last sample has it, as walkers keep apart from it (moving-group rule
    /// 3, [`sim::host::Carried`]): its outline as it is held, between its ends along the carry, at its carriers' feet,
    /// moving at its last two samples' pace; seen by every walker but its own carriers.
    pub fn carried_loads(&self, tree: &Tree, c: &Controller) -> Vec<sim::host::Carried> {
        let mut out = Vec::new();
        // #7353: a load lowered and waiting for its landing's commit rests where it is: walkers keep off it as off a
        // held one, so nobody walks through it before it is written (or while its landing waits).
        for (a, carry) in self.carries.iter().chain(&self.carry_landings) {
            let Ok((plan, _)) = carry.load.as_held() else {
                continue;
            };
            // A restart can retain a supported load without its old movement history.
            // Give the route the same stationary obstacle as joint admission.
            let sample = carry.track.last().copied().or_else(|| {
                let (p, q) = carry
                    .staged
                    .map(|s| s.sample)
                    .or_else(|| carry.hoist.map(|h| h.at))
                    .or_else(|| self.kept.get(a)?.1.map(|(pose, _)| pose))?;
                Some((0, p, q))
            });
            let Some((t1, c1, q1)) = sample else {
                continue;
            };
            // A recovered load has no carrier span. Its node still gives the
            // direction of the held plan. Keep the ordinary moving samples intact.
            let (mid, d) = match carry.ends() {
                Ok(Some((f, b))) if f != b => (
                    [(f[0] + b[0]) / 2, (f[1] + b[1]) / 2],
                    [f[0] - b[0], f[1] - b[1]],
                ),
                _ => {
                    let (p, q) = carry.staged.map(|s| s.node).unwrap_or((c1, q1));
                    let Ok(v) = q.rotate(Vec3::new(1 << 20, 0, 0)) else {
                        continue;
                    };
                    ([p.x, p.z], [v.x, v.z])
                }
            };
            let l = (i128::from(d[0]).pow(2) + i128::from(d[1]).pow(2)).isqrt();
            if l == 0 {
                continue;
            }
            let h = |v: i64| {
                i64::try_from(i128::from(v) * i128::from(plan.half_length) / l).unwrap_or(0)
            };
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
                Some(&(t0, c0, _)) if t1 > t0 && !self.kept.contains_key(a) => {
                    let v = |a: i64, b: i64| {
                        i64::try_from(i128::from(b - a) * 1_000_000 / i128::from(t1 - t0))
                            .unwrap_or(0)
                    };
                    Vec3::new(v(c0.x, c1.x), 0, v(c0.z, c1.z))
                }
                _ => Vec3::ZERO,
            };
            let carriers = self.walk_carriers(carry, c).collect();
            let mut visible = sim::host::Carried::new(
                carry.board,
                carry.ground,
                ends,
                plan.half_width,
                c1.y - carry.load.carried,
                velocity,
                carriers,
            );
            visible.outline = (|| {
                let node = tree.node(tree.handle(carry.board)?)?;
                if node.parent() != Some(*a) {
                    return None;
                }
                let slot = node.place()?;
                let offset = slot
                    .position
                    .plus(slot.orientation.rotate(carry.load.middle).ok()?)
                    .ok()?;
                let (p, q) = carry
                    .staged
                    .map(|s| s.sample)
                    .or_else(|| carry.hoist.map(|h| h.at))
                    .unwrap_or((c1, q1));
                let centre = p.plus(q.rotate(offset).ok()?).ok()?;
                let load = Load {
                    above: 0,
                    turn: slot.orientation,
                    ..carry.load
                };
                let (ring, mut band) =
                    sim::activity::carry::outline_at(&load, (centre, q), 0).ok()?;
                // Once the load is above its landing the approach sees the
                // remaining descent, even before the underside reaches it.
                if let Some(h) = carry.hoist.filter(|_| carry.lowering())
                    && (p.x, p.z) == (h.to.0.x, h.to.0.z)
                {
                    band[0] = band[0].min(h.floor);
                }
                Some((ring, band))
            })();
            out.push(visible);
        }
        out
    }

    // A required side can remain recorded on a kept or lowering load
    // after leaving the activity. Only its current holders get right of way.
    fn walk_carriers<'a>(
        &'a self,
        carry: &'a Carry,
        c: &'a Controller,
    ) -> impl Iterator<Item = Id> + Clone + 'a {
        self.activities
            .members(carry.activity)
            .unwrap_or_default()
            .iter()
            .enumerate()
            .filter(move |(i, m)| *i < 2 || carry.sides.iter().any(|s| s.0 == m.body))
            .map(|(_, m)| m.body)
            .filter(move |&id| c.body(id).is_some())
    }

    /// Where carry `a`'s front walk to `goal` turns its crew (moving-group rule 3): the goal on its ground's plan and
    /// the carry's heading there, `heading` when the walk names one (not zero), else the heading of a pose of the
    /// carry's way (0.135 R2) whose leader's own end (`lead`'s: the front's point for the front, the back's for the
    /// back, #5791) is within [`WAY_POSE_NEAR`] of the goal: of several, the one turned least from the carry's heading
    /// now (the next pose of a way differs by one move). A named heading more than a quarter turn from the carry's now
    /// is a quarter turn, on its side: a crew turns at most that much in one walk. None for a walk to another node, or
    /// one that names no heading and goes to no pose of a way (a side's walk goes to none): the crew moves without
    /// turning.
    fn turn_of(
        &self,
        a: Id,
        lead: Id,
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
        // #5791: a back's walk to its own point of a pose is matched there, never by another pose's front point.
        let back = match self
            .activities
            .members(a)
            .and_then(|m| m.iter().position(|m| m.body == lead))
        {
            Some(0) => false,
            Some(1) => true,
            _ => return None,
        };
        let unit = |v: [i128; 2]| (v[0] * v[0] + v[1] * v[1]).isqrt().max(1);
        carry
            .way
            .iter()
            .filter(|(f, b)| {
                let end = if back { b } else { f };
                f != b
                    && (i128::from(end[0] - at[0]).pow(2) + i128::from(end[1] - at[1]).pow(2))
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
            // #7181: both ends stand `out` beyond their places, by the walk's end ([`Led::out`]).
            let from_middle = |k: usize, body: Id, out: i64| crew_place(carry, k, body, out);
            let lead = |out: i64| {
                members
                    .iter()
                    .enumerate()
                    .find(|(_, m)| m.body == led.front)
                    .and_then(|(k, m)| from_middle(k, m.body, out))
            };
            // #7576: each place eases from where the ends stood as the walk began ([`Led::out_from`]).
            let (Some(lead), Some(lead0)) = (lead(led.out), lead(led.out_from)) else {
                continue;
            };
            for (k, m) in members.iter().enumerate() {
                if m.body == led.front {
                    continue;
                }
                let (Some(at), Some(at0)) = (
                    from_middle(k, m.body, led.out),
                    from_middle(k, m.body, led.out_from),
                ) else {
                    continue;
                };
                let place = [at[0] - lead[0], at[1] - lead[1]];
                let start = [at0[0] - lead0[0], at0[1] - lead0[1]];
                out.push(Keeps {
                    activity: *a,
                    front: led.front,
                    walker: m.body,
                    soul: m.soul,
                    place,
                    start,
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
            (
                span_now(carry, self.led.get(&activity), apart(f, k)),
                &carry.sides,
            ),
            [(fb, f), (kb, k)],
            &sides,
            lead,
        ))
    }

    /// A carrier of led carry `activity` about to walk into a part seated on its ground (#5571, [`Seated`]): its body,
    /// a circle of its size class's radius about its feet (#7584), moved on by its velocity for [`SEATED_AHEAD`] (from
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
        let (_, _, _, seated) = self.fixed.get(&carry.ground)?;
        if seated.parts.is_empty() {
            return None;
        }
        let members = self.activities.members(activity)?;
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
            let r = class_radius(c, m.body) * 1000;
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
                if !(lo < band[1] && hi > band[0]) {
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
    /// Each: the carry, its leader's walk, and the words of the walk's refusal (`souls:crew-held-up`). Nothing is set
    /// down: the crew keeps holding its load, its carriers free to walk it another way or leave.
    pub fn held_up(
        &self,
        c: &Controller,
        tree: &Tree,
        moving: impl Fn(Id) -> Option<Id>,
    ) -> Vec<(Id, Id, String)> {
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
            let into = self.walking_into_seated(c, *a, led, carry, walking);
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
                        .and_then(|m| goal_ends(carry, led, m.body, (f, b)))
                        .and_then(|g| held_goal(carry, g));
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
            ));
        }
        out
    }

    /// The led carries that are over (set down, put, or broken off) since the last call, forgotten here: for each that
    /// broke off, its crew, its front's walk and why (`souls:partner-left`, `souls:carriers-apart`,
    /// `souls:carry-blocked`), so the whole group stops with that one reason.
    pub fn led_over(&mut self) -> Vec<(Id, Id, &'static str, Option<String>)> {
        // A carry on its way down (#5067) is over for its front: its walk stops now, not when the load rests.
        let over: Vec<Id> = self
            .led
            .keys()
            .filter(|a| self.carries.get(a).is_none_or(|c| c.lowering()) || self.stopping(**a))
            .copied()
            .collect();
        let mut out = Vec::new();
        for a in over {
            let Some(led) = self.led.remove(&a) else {
                continue;
            };
            if let Some(why) = self.broke.remove(&a) {
                out.push((a, led.walk, why, self.broke_said.remove(&a)));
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
/// How near two ends' distances beyond their places are taken as one, µm (#7181, [`Engine::crew_walk_goal`]): half
/// the step [`crate::assembly::step_beyond`] tries points at.
const STEP_EVEN: i64 = 5_000;
/// How much of an end's straight way to its place where a crew walk ends is judged for whether it goes beyond its
/// place, µm (#7181, [`Engine::crew_walk_goal`]): its last metre, beside where the part goes; what it passes before
/// that is its walk's own way round.
const BEYOND_NEAR: i64 = 1_000_000;
/// How far ahead a led carry's carriers are looked for a seated part they are about to walk into (#5571): 0.1 s of
/// their walk, two ticks at 20 a second, so a walk at any pace a crew walks is stopped while every body is clear.
pub const SEATED_AHEAD: Micros = 100_000;
/// The pace a crew's carrier is looked ahead at from rest (#5571, [`Engine::walking_into_seated`]), µm a second: a walk's.
pub const CREW_PACE: i64 = 1_400_000;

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
    let span = if carry.span > 0 {
        led_span(carry, led)
    } else {
        now_span
    };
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

/// Member `k`'s place in carry `carry` (`body`, the `k`th of its members), `[along, across]` from its middle in its
/// frame, µm: the front (`k` 0) half its span ahead and the back (1) half behind, each `out` beyond ([`Led::out`]), and
/// each side where it stood at the lift or take; None for a member with no place. The one rule both a crew walk's goal
/// ([`Engine::crew_walk_goal`]) and its keepers' places ([`Engine::carry_follows`]) measure an end's place by (#7315).
fn crew_place(carry: &Carry, k: usize, body: Id, out: i64) -> Option<[i64; 2]> {
    match k {
        0 => Some([carry.span / 2 + out, 0]),
        1 => Some([-carry.span / 2 - out, 0]),
        _ => carry
            .sides
            .iter()
            .find(|(s, _)| *s == body)
            .map(|(_, p)| *p),
    }
}

/// The span between a led carry's ends on its leader's walk, µm: its span at the lift or take, and both ends beyond
/// their places as far as the walk has them ([`Led::out`], #7181).
fn led_span(carry: &Carry, led: &Led) -> i64 {
    carry.span + 2 * led.out
}

/// The span a led carry's ends keep now, standing `now` apart, µm: their span at the lift or take, or as far beyond as
/// the walk takes them ([`led_span`]), whichever is nearest (#7181: they go beyond by the share of the way walked).
fn span_now(carry: &Carry, led: Option<&Led>, now: i64) -> i64 {
    led.map_or(carry.span, |l| span_kept(carry.span, l, now))
}

/// The span a led walk's ends keep, standing `now` apart, its carry's own span `span`, µm (#7576): between as far beyond
/// as they stood as the walk began ([`Led::out_from`]) and as far as it takes them ([`Led::out`]), in or out.
fn span_kept(span: i64, led: &Led, now: i64) -> i64 {
    let (a, b) = (span + 2 * led.out_from, span + 2 * led.out);
    now.clamp(a.min(b), a.max(b))
}

/// The offset a walk keeps its ends beyond their places by when they stand `from` beyond and its goal needs none
/// (#7576): the least of none, half and all of `from` at which every end's straight way to its place is ground
/// (`clear`), else `from`: they come back in only where they can walk.
fn least_clear(from: i64, clear: impl Fn(i64) -> bool) -> i64 {
    [0, from / 2, from]
        .into_iter()
        .find(|o| clear(*o))
        .unwrap_or(from)
}

/// [`goal_ends`]'s carriers' ends as the ends of the held outline there (#6152, `Carry::held_ends`): about the node its
/// carriers hold off their middle, as the way is checked.
fn held_goal(carry: &Carry, (ends, leads): (Ends, bool)) -> Option<(Ends, bool)> {
    Some((carry.held_ends(ends).ok()?, leads))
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

    #[test]
    fn a_holder_keeps_its_stance_when_the_bend_loses_contact() {
        let hands = grips::HOLD_HANDS.map(|y| Vec3::new(0, y, 0));
        let start = Vec3::new(280_000, 0, 615_000);
        let end = Vec3::new(570_000, 0, 0);
        let bend = Vec3::new(end.x, 0, start.z);
        assert!(stance_reaches(start, &[end], hands));
        assert!(!stance_reaches(start, &[bend, end], hands));
        assert!(stance_reaches(
            start,
            &[Vec3::new(300_000, 0, 610_000), end],
            hands
        ));
    }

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

    /// #7584: a carrier walks beside a fed part as a body of its own size class. A post 76 mm square, its face 240 mm
    /// off the walk's line: a small body (200 mm) passes it, a standard one (280 mm) does not; 300 mm off, both do.
    #[test]
    fn a_walk_beside_a_fed_part_is_judged_by_the_walkers_own_class() {
        use replica::kinds::sizes::Size;
        let post = |off: i64| {
            let (x, z) = (1_000_000, off * 1000 + 38_000);
            sim::activity::carry::Fixed::new(vec![[
                [x - 38_000, z - 38_000],
                [x + 38_000, z - 38_000],
                [x + 38_000, z + 38_000],
                [x - 38_000, z + 38_000],
            ]])
        };
        let (a, b) = (Vec3::ZERO, Vec3::new(2_000_000, 0, 0));
        let walks = |off: i64, size: Size| walks_beside(&post(off), a, b, size.radius_mm());
        assert!(walks(240, Size::Small), "a small body passes 240 mm off");
        assert!(!walks(240, Size::Standard), "a standard body does not");
        assert!(
            walks(300, Size::Standard),
            "300 mm off, a standard body passes"
        );
        assert!(!walks(300, Size::Large), "a large one does not");
    }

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
mod bounds_box_tests {
    use super::*;

    /// #6022: a rack beam seated live carries its bounds box (`[[0, 0, 25, 1371, 0, 0, 102]]`), and only that makes
    /// [`seated`] read it by its kind's bounds. A thin box a creator gives (half its length) means what it says, and
    /// so does an empty list.
    #[test]
    fn only_the_bounds_box_a_live_place_gives_is_read_by_the_kinds_bounds() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../content/kinds/construction/rack_beam.json");
        let entry = replica::rules::json::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        let load = Load::of(&entry).unwrap();
        let rows = |r: &[[u64; 7]]| {
            Value::Array(
                r.iter()
                    .map(|r| Value::Array(r.iter().map(|n| Value::Uint(*n)).collect()))
                    .collect(),
            )
        };
        let live = sim::ground::scene::solids_for_entry(&entry)
            .unwrap()
            .unwrap();
        assert_eq!(live, rows(&[[0, 0, 25, 1371, 0, 0, 102]]));
        assert!(bounds_box(&live, &load), "the box a live place gives");
        assert!(
            !bounds_box(&rows(&[[0, 0, 25, 500, 0, 0, 102]]), &load),
            "a creator's thin box"
        );
        assert!(!bounds_box(&rows(&[]), &load), "an empty list");
        assert!(
            !bounds_box(
                &rows(&[[0, 0, 25, 1371, 0, 0, 102], [0, 0, 25, 1371, 0, 0, 102]]),
                &load
            ),
            "two boxes"
        );
    }
}

/// Why the world takes a Soul out of an activity ([`Engine::leave_for_world`]).
#[derive(Clone, Copy)]
enum WorldLeave {
    /// Its client has been away since then (#5378).
    Gone(Micros),
    /// The activity's kind was withdrawn (#7320).
    Withdrawn,
}

/// What [`Engine::leave_for_world`] did.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Left {
    /// The Soul is not a member of it, or it is gone.
    Not,
    /// Done with: left, or kept holding a part alone.
    Done,
    /// Refused for a passing reason: asked again later.
    Again,
}

#[cfg(test)]
mod out_from_tests {
    use super::*;

    /// #7576 on a beam between two columns (not the shade): a 2.4 m beam carried along x, its ends at z = ±1.2 m, two
    /// 0.1 m columns at x = 0.85 m on its ends' lines, a body's room 0.25 m. The crew walked in to x = 0.6 m stands 0.3 m
    /// beyond (the ends at z = ±1.5 m). Walked out to x = 2 m, an end's straight way at its plain place passes the
    /// column's room, so the walk keeps the ends beyond; walked on from open ground, they come back in.
    #[test]
    fn a_beam_walked_out_from_between_its_columns_keeps_its_ends_beyond_until_its_way_is_clear() {
        const SPAN: i64 = 2_400_000;
        const ROOM: i64 = 250_000;
        let column = [850_000, 1_200_000];
        // The back end's straight way, x from `x0` to `x1`, beyond its place by `from` at the start and `out` at the
        // end: whether it keeps clear of the column's room (a 0.1 m square, its centre `column`).
        let way_clear = |x0: i64, x1: i64, from: i64, out: i64| {
            (0..=100).all(|k| {
                let x = x0 + (x1 - x0) * k / 100;
                let z = SPAN / 2 + from + (out - from) * k / 100;
                let (dx, dz) = (
                    ((x - column[0]).abs() - 50_000).max(0),
                    ((z - column[1]).abs() - 50_000).max(0),
                );
                i128::from(dx).pow(2) + i128::from(dz).pow(2) >= i128::from(ROOM).pow(2)
            })
        };
        let from = 300_000;
        // Walked out to 2 m: back in at once would cross the column's room; half way in, still; kept beyond, clear.
        assert!(!way_clear(600_000, 2_000_000, from, 0));
        assert_eq!(
            least_clear(from, |o| way_clear(600_000, 2_000_000, from, o)),
            from
        );
        // Walked on from 2 m to 3 m, open ground: back to their places.
        assert_eq!(
            least_clear(from, |o| way_clear(2_000_000, 3_000_000, from, o)),
            0
        );
        // The span its ends keep follows: kept beyond on the walk out, eased back in on the next.
        let led = |out_from: i64, out: i64| Led {
            front: Id::new(replica::ids::Scope([1; 16]), 1).expect("an id"),
            walk: Id::new(replica::ids::Scope([1; 16]), 2).expect("an id"),
            turn: None,
            from: 0,
            goal: None,
            out,
            out_from,
        };
        let beyond = SPAN + 2 * from;
        assert_eq!(
            span_kept(SPAN, &led(from, from), SPAN),
            beyond,
            "never pulled in walking out"
        );
        assert_eq!(
            span_kept(SPAN, &led(from, 0), beyond),
            beyond,
            "starts where it stands"
        );
        assert_eq!(
            span_kept(SPAN, &led(from, 0), SPAN),
            SPAN,
            "and comes in to its places"
        );
        assert_eq!(
            span_kept(SPAN, &led(from, 0), SPAN - 100_000),
            SPAN,
            "never nearer than its own span"
        );
        // The walk in that took it beyond: from its places out, as before.
        assert_eq!(span_kept(SPAN, &led(0, from), SPAN), SPAN);
        assert_eq!(span_kept(SPAN, &led(0, from), beyond + 100_000), beyond);
    }
}

#[cfg(test)]
mod joint_tests {
    use super::*;

    /// #6501 point 1: a step of the load refused for a reason that is not its ground's (a pose that cannot be made,
    /// `carry-pose`) holds the crew, named, and takes no step: the bodies never step on without the load.
    #[test]
    fn a_step_refused_for_a_pose_that_cannot_be_made_holds_the_crew() {
        let mut mint = Minter::new(Scope([7; 16]));
        let mut id = || mint.mint().unwrap();
        let fixture = replica::effects::fixture_bytes(replica::effects::FIXTURE_HEADER).unwrap();
        let header = Header::read(&fixture).unwrap();
        let rules = Rules {
            kinds: BTreeMap::new(),
            souls: BTreeSet::new(),
            audiences: BTreeMap::new(),
        };
        let everyone = replica::world_model::Audience::Everyone;
        let mut carry = Carry::new(id(), id(), id(), everyone, header, rules);
        // Held off its carriers by more than a turned offset can be: turning it is refused.
        carry.held = Some((
            Vec3::new(i64::MAX, 0, i64::MAX),
            replica::pose::Quat::IDENTITY,
        ));
        let (front, back) = (Vec3::new(1_000_000, 0, 1_000_000), Vec3::ZERO);
        let held = joint_step(&mut carry, 50_000, (front, back), &Fixed::new(Vec::new()));
        let held = held.expect("the crew is held");
        assert!(held.said.contains("carry-pose"), "{}", held.said);
        assert!(held.way.is_none());
        assert!(
            carry.staged.is_none() && carry.track.is_empty(),
            "no step taken"
        );
    }

    /// #8725: a crew's lift of a thing a body uses a place of is refused by the same rule as one body's take, naming the
    /// user and the way out: another's is asked to leave, a carrier's own is told to leave it. Once the user has left,
    /// the lift is judged on. A thing that is no load is said so first.
    #[test]
    fn i8725_a_crew_never_lifts_a_thing_in_use() {
        let (town, ground) = crate::testbodies::town().expect("the test world");
        let at = |x: i64| Vec3::new(x, 0, 30_000_000);
        let thing = town
            .tree
            .handle(ground)
            .and_then(|h| town.tree.children(h)?.first().copied())
            .and_then(|h| town.tree.node(h))
            .expect("a thing on the ground")
            .id();
        const CHAIR: &str = include_str!("../../replica/fixtures/seats/chair.diag");
        let chair = replica::effects::fixture_bytes(CHAIR).unwrap();
        let chair = replica::encode::decode(&chair).unwrap().value;
        let mut slots = Slots::new();
        slots
            .add(sim::slots::PlaceAt {
                thing,
                place: replica::moves::Place::from_value(&chair).expect("reads"),
                point: Vec3::new(-36_000_000, 450_000, 30_000_000),
                facing: replica::pose::Quat::IDENTITY,
                floor: ground,
                more: Vec::new(),
                turns: Vec::new(),
            })
            .expect("a place");
        let body = crate::testbodies::body();
        let frame = replica::pose::Frame {
            node: ground,
            slot: None,
        };
        let placed = town.surfaces[&ground]
            .place(body, frame, at(-36_000_000), replica::pose::Quat::IDENTITY)
            .expect("placed");
        let leg = |n: &str| replica::bodies::Resource {
            name: replica::encode::Name::new(n).expect("a fixed name"),
            class: replica::bodies::Class::Locomotion,
            slot: None,
        };
        let family = replica::bodies::Family {
            name: replica::encode::Name::new("souls:humanoid").expect("a fixed name"),
            resources: vec![leg("souls:leg-left"), leg("souls:leg-right")],
        };
        let mut c = Controller::new();
        c.add(family, placed).expect("added");
        let sit = sim::controller::Stance::Sit;
        slots
            .restore(&mut c, body, (thing, None), None, None, sit, 0)
            .expect("seated");

        let mut mint = Minter::new(Scope([6; 16]));
        let (front, back) = (mint.mint().unwrap(), mint.mint().unwrap());
        let mut e = engine();
        let lift = |e: &Engine, c: &Controller, slots: &Slots, front: Id| {
            let ends = ((front, at(-37_000_000)), (back, at(-35_000_000)));
            e.lift_check(c, &town.tree, slots, ground, ends, &[], 2, thing)
                .map_or_else(|why| why, |_| refusal("lifted", String::new()))
        };
        let why = lift(&e, &c, &slots, front);
        assert_eq!(why.name, "lift-not-a-load", "{}", why.detail);
        let kind = town
            .tree
            .handle(thing)
            .and_then(|h| town.tree.node(h))
            .map(|n| plain(n.kind().as_str()).to_owned())
            .expect("its kind");
        e.loads.insert(kind, Load::board());
        let why = lift(&e, &c, &slots, body);
        assert_eq!(why.name, sim::slots::THING_IN_USE, "{}", why.detail);
        assert!(why.detail.contains("next: leave it"), "{}", why.detail);
        let why = lift(&e, &c, &slots, front);
        assert_eq!(why.name, sim::slots::THING_IN_USE, "{}", why.detail);
        assert!(why.detail.contains(&show(body)), "{}", why.detail);
        assert!(why.detail.contains("next: ask"), "{}", why.detail);
        slots.release_body(body);
        let why = lift(&e, &c, &slots, front);
        assert_ne!(why.name, sim::slots::THING_IN_USE, "free");
    }

    /// An engine with no kinds.
    fn engine() -> Engine {
        let fixture = replica::effects::fixture_bytes(replica::effects::FIXTURE_HEADER).unwrap();
        let rules = Rules {
            kinds: BTreeMap::new(),
            souls: BTreeSet::new(),
            audiences: BTreeMap::new(),
        };
        Engine::new(
            Header::read(&fixture).unwrap(),
            rules,
            Vec::new(),
            Scope([8; 16]),
        )
    }

    /// A `carry:set-down` of crew `activity`.
    fn set_down(id: &mut impl FnMut() -> Id, activity: Id) -> Act {
        Act {
            id: id(),
            soul: id(),
            body: id(),
            verb: Verb::of("carry:set-down").unwrap(),
            target: Some(activity),
            params: BTreeMap::new(),
        }
    }

    /// #6501: a set-down asked while the world's break-off is kept for its landing waits for it; once the carry is no
    /// longer kept so (its crew walked it on, or bodies came under the load), the set-down runs again at once, judged
    /// as any other, never left to its deadline. One whose landing was refused never waits.
    #[test]
    fn a_set_down_waiting_for_a_break_off_runs_again_once_the_carry_is_no_longer_kept_for_it() {
        let mut mint = Minter::new(Scope([9; 16]));
        let mut id = || mint.mint().unwrap();
        let mut e = engine();
        let a = id();
        e.kept_judged.insert(a);
        assert!(e.waits_for_break_off(a), "kept while judged: waits");
        let act = set_down(&mut id, a);
        e.hold(a, &act);
        assert!(e.reruns().is_empty(), "held meanwhile");
        assert!(e.no_break_off(a), "it was kept for its landing");
        let again = e.reruns();
        assert_eq!(again.len(), 1, "the set-down runs again at once");
        assert_eq!(again[0].id, act.id);
        assert!(!e.waits_for_break_off(a), "and waits no more");
        assert!(!e.no_break_off(a), "nothing else to release");
        // A landing refused keeps the load held: a set-down then is judged, and refused, at once.
        e.kept_judged.insert(a);
        e.refused.insert(a);
        assert!(!e.waits_for_break_off(a), "a refused landing: no wait");
    }
}

#[cfg(test)]
mod seated_floor_tests {
    use super::*;

    /// A building of two floors 3 m apart; upstairs a stand with one slot 0.9 m up, and a part seated in it.
    const FACTS: &str = r#"{
      "format": "souls/import-eden/1",
      "kinds": [{"ref": "core-hall@1", "hash": "aa", "name": "core:hall", "form": "point"},
                {"ref": "core-stand@1", "hash": "ab", "name": "core:stand", "form": "point"},
                {"ref": "core-part@1", "hash": "ac", "name": "core:part", "form": "point"}],
      "things": [
        {"id": "e_hall", "def": "core-hall@1", "ref": "core-hall@1", "parent": null, "pose": [0, 0, 0, 0],
         "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-hall",
         "floors": [{"level": 0, "y": 0, "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]},
                    {"level": 1, "y": 3000, "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]}],
         "rooms": [{"id": "low", "name": "Low", "floor": 0, "pose": [0, 0, 0, 0], "height": 2400,
                    "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]},
                   {"id": "high", "name": "High", "floor": 1, "pose": [0, 3000, 0, 0], "height": 2400,
                    "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]}]},
        {"id": "e_stand", "def": "core-stand@1", "ref": "core-stand@1", "parent": "e_hall",
         "pose": [3000, 0, 3000, 0], "world": [3000, 3000, 3000, 0], "scale_ppm": 1000000,
         "slot": {"room": "high"}, "name": "stand", "slots": [{"n": 1, "at": [0, 900, 0], "yaw": 0}]},
        {"id": "e_part", "def": "core-part@1", "ref": "core-part@1", "parent": "e_stand",
         "pose": [0, 900, 0, 0], "world": [3000, 3900, 3000, 0], "scale_ppm": 1000000,
         "slot": {"n": 1}, "name": "part"}
      ],
      "doors": [],
      "places": [],
      "bake": {"things": 3},
      "byRef": {"core-hall@1": 1, "core-stand@1": 1, "core-part@1": 1}
    }"#;

    /// #8766: a part seated on an upper floor is as high as it is over that floor (0.85 to 0.95 m), where a carried
    /// load meets it, and is read from another height of its building with the floor's own boxes. Measured from the
    /// building's origin, as it was (no level given), it stood 3.85 m up and no load upstairs met it.
    #[test]
    fn a_part_seated_upstairs_is_as_high_as_it_is_over_its_own_floor() {
        const UP: i64 = 3_000_000;
        let im = import_eden::load(FACTS).unwrap();
        let (tree, upper) = (&im.tree, im.nodes["e_hall/floor-1"]);
        let part = tree.node(tree.handle(im.nodes["e_part"]).unwrap()).unwrap();
        let kind = part.kind();
        let load = Load {
            half: Vec3::new(1_000_000, 50_000, 50_000),
            ..Load::board()
        };
        let loads = BTreeMap::from([(plain(kind.as_str()).to_owned(), load)]);
        let before = seated(tree, &loads, upper, None).unwrap();
        assert_eq!(before.fixed.heights, vec![[UP + 850_000, UP + 950_000]]);
        let (fixed, now) = fixed_seated(tree, &loads, upper).unwrap();
        assert_eq!(fixed.level(), Some(UP));
        assert_eq!(now.fixed.heights, vec![[850_000, 950_000]]);
        assert_eq!(now.parts[0].2, [UP + 850_000, UP + 950_000]);
        assert!(fixed.heights.contains(&[850_000, 950_000]));
        assert!(
            fixed
                .seen_from(0)
                .heights
                .contains(&[UP + 850_000, UP + 950_000])
        );
    }
}
