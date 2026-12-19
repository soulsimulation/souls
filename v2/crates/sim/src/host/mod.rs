//! The world's side of the host interface (Engine v2 K13a, #2676; contract T9, `v2/docs/bodies.md` rules 7 to 9).
//! Skills touch the world only through `replica::host::Host`; this module is the one place `sim` implements it, and
//! the one place a skill's controller inputs are handed on (to the controller, B1 #2680).
//!
//! - **One phase a tick.** [`step`] steps every running skill once, in its body's id order, against the tree as it
//!   stood at the tick's start: the tree is borrowed read-only for the whole phase, so nothing a skill does can change
//!   what another reads in the same tick (T1).
//! - **Side by side** (N17b, #3255). [`Runner::tick`] steps the skills that allow it on [`Runner::threads`] threads,
//!   a chunk of runs at a time, and joins their stages in body order (`beside`); the controller's step, the inputs
//!   handed on and the ladder's reads are split the same way (`crate::par`). The outcome is the same, bit for bit,
//!   at any thread count, and a skill that panics ends its own run by name (`unit-panicked`).
//! - **Everything staged.** Controller inputs, entries, timers set and cleared are held in [`Staged`] until every
//!   skill has stepped. The caller applies them after: inputs through [`hand_on`] to the controller (B1 #2680),
//!   entries to the log, timers to the due list (K9 #2672). A skill does not see its own emits either.
//! - **One movement path.** A skill moves its body only by controller inputs, under the driver its run was given:
//!   the controller refuses an input from a driver that does not hold the resources, and an emit of a motion change
//!   on the skill's own body is refused (`motion-outside-controller`).
//! - **Reads.** A node as [`Seen`]: kind, parent, position in its parent's frame and fields, by value. No reference
//!   into the tree crosses the interface.
//! - **Geometry** is asked of a [`Geometry`], the N lane's answers in integers (T9's closed list).
//! - **Draws** are SplitMix64 over a seed the caller gives and a count of draws in this tick, so a log replays them.
//! - **Counted.** Every host call adds one to [`Staged::calls`], for F8's metering.
//!
//! - **Crossing a link** (T9b #3120): `Host::cross` is staged as a request, and [`carry`] has the world's [`Links`]
//!   turn it into the controller's [`Track`], which the controller carries the body along. A shut door is opened by
//!   the world, not the walker: [`Links::track`] writes the opening and the body stands that tick.
//! - **What the tree does not hold yet** (bodies in the controller, a link's turn state) is read through
//!   [`Geometry::read`], before the tree.
//!
//! - **The runner** ([`Runner`], T9c #3127): skills on bodies in the controller over a town, a tick at a time. The
//!   marks are read for the turns, the skills step, their inputs and crossings are handed on, their entries set their
//!   bodies' fields, and the controller steps. It answers the walk's questions: the next corner (the town), the bodies
//!   near (the controller's spatial index, N16 `crate::index`: the bodies as the mover left them at the last tick's
//!   end), and reads of bodies and links.
//! - **With a planner** ([`Runner::tick_planned`], K18b #3175): the runner runs no route search. The spot tables, a
//!   granted walk's legs and each walker's line are the planner's (`crate::planner`), answered from the last tick's
//!   [`Wants`]; the clock asks only whether a straight walk is clear (the controller's dry run). A walk gets its place
//!   and legs a tick after it asks, and stands a tick wherever it would have searched for a new line (a new leg whose
//!   straight way is not clear, pushed off its line, a line's end, a refused check). A walk the world's commit sends
//!   asks in the tick it is sent ([`Runner::ask_places`], #4974), so the next tick reads its place and legs.
//!
//! - **Changed ground** (G3, #2760). At the start of each tick, after an edit's ground is installed
//!   (`Town::install`), each body not carried whose node's ground version moved since it last stood is found again
//!   on that ground where it stands ([`Runner::reground`]). One that stands on none now is marked off the ground
//!   ([`Runner::off_ground`]): it is held (`F_HELD`), stands, and no skill moves it until N10's last rung walks it out
//!   by name. The walks planned on the changed ground are planned again by the ladder (`crate::unstick`).
//!
//! - **After a restart** ([`restart`], K13b #3119): each order the log holds as accepted and not ended is handed to
//!   its skill again, from where its body stands, or ended with a named reason.
//!
//! Not here: entries to the log, timers (K9).

mod beside;
mod held_route;
pub mod restart;

pub use beside::{BESIDE_ORDERED, CHUNK, UNIT_PANICKED};

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use replica::bodies::Family;
use replica::effects::{Change, Event, Refusal, read_id};
use replica::encode::{Name, Value};
use replica::host::{
    Answer, Ask, F_CROSSING, F_GIVES_WAY, F_HELD, F_ROUTE, F_SETTLED, F_SHORT, F_SHOULDER,
    F_WAITING, Host, MakePlan, Near, Progress, Seen, Skill, WalkPlan,
};
use replica::ids::{Id, Minter, Scope};
use replica::pose::{ControllerInput, Quat, Vec3};
use replica::time::Micros;
use replica::tree::Tree;
use replica::world_model::End;

use crate::controller::{Controller, Driver, EndSpot, Line, Part, Track};
use crate::mover::Body as Moved;
use crate::spots::Target;
use crate::unit::{Ran, Units};
use crate::walk::town::{Found, Plans, Town, View};
use crate::walk::{Leg, Mark, World, node_of};

/// The N lane's answers to T9's closed list of geometry questions, asked for `body`.
pub trait Geometry {
    fn ask(&self, body: Id, q: &Ask) -> Option<Answer>;
    /// Where `body` may stand within `reach` of `at` to act there ([`Host::stand_near`], C15); `None` by default.
    fn stand_near(&self, _body: Id, _at: Vec3, _reach: i64) -> Option<Vec3> {
        None
    }
    /// The legs of `body`'s walk to `at` of `node`'s frame, or near it ([`Host::legs`], C17); `None` by default.
    fn legs(&self, _body: Id, _node: Id, _at: Vec3, _reach: i64) -> Option<Vec<Leg>> {
        None
    }
    /// One form step's plan, with Pending distinct from a missing geometry interface.
    fn plan_walk(&self, body: Id, _step: usize, node: Id, at: Vec3, reach: i64) -> WalkPlan {
        self.legs(body, node, at, reach)
            .map_or(WalkPlan::Unplanned, |legs| {
                WalkPlan::Legs(legs.into_iter().map(|l| (l.to, l.link)).collect())
            })
    }
    /// Places for the things of `kinds` `body`'s form step `step` makes where it stands ([`Host::plan_makes`], #6520);
    /// refused by default.
    fn plan_makes(&self, _body: Id, _step: usize, _kinds: &[Name]) -> MakePlan {
        MakePlan::Refused(
            Name::new("effect-not-built").unwrap_or_else(|| unreachable!("a name")),
            String::new(),
        )
    }
    /// A node the world holds outside the tree for now (a body's pose in the controller, a link's turn state, T9b
    /// A3), as of the tick's start; `None` reads the tree.
    fn read(&self, _node: Id) -> Option<Seen> {
        None
    }
    /// One field of such a node as [`Geometry::read`] shows it (the inner `None`: the node holds no such field);
    /// `None` reads the tree.
    fn field(&self, node: Id, field: u64) -> Option<Option<Value>> {
        self.read(node).map(|mut s| s.fields.remove(&field))
    }
    /// Such a node's position as [`Geometry::read`] shows it; `None` reads the tree.
    fn position(&self, node: Id) -> Option<Vec3> {
        self.read(node).map(|s| s.position)
    }
    /// How much further than a standard body `body` reaches, µm ([`Host::reach_more`], #6521); 0 by default.
    fn reach_more(&self, _body: Id) -> i64 {
        0
    }
    /// Whether `body` is within a hand's reach of `node` ([`Host::within_reach`], #4086), by [`Geometry::reach_gap`].
    fn within_reach(&self, body: Id, node: Id) -> Option<bool> {
        self.reach_gap(body, node).map(|(gap, reach)| gap <= reach)
    }
    /// How far `node` is from `body` and how far its hand reaches to it, µm: what a hand's reach is judged by, never told
    /// as it is ([`Geometry::reach_told`]); `None` by default.
    fn reach_gap(&self, _body: Id, _node: Id) -> Option<(i64, i64)> {
        None
    }
    /// [`Geometry::reach_gap`] as far as `body`'s Soul may be told it ([`Host::reach_told`]): all of it by default.
    fn reach_told(&self, body: Id, node: Id) -> Option<(i64, i64)> {
        self.reach_gap(body, node)
    }
    /// Where one surface step would put `body` ([`Host::step_position`]).
    fn step_position(&self, _body: Id, _input: ControllerInput, _dt: Micros) -> Option<Vec3> {
        None
    }
    /// How far apart `body` and `other` keep at rest, µm ([`Host::apart`], #7359); `None` by default.
    fn apart(&self, _body: Id, _other: Id) -> Option<i64> {
        None
    }
}

/// The world's side of a crossing: the track a body is carried along across `link` at `speed`, or `None` while it
/// stands (a shut door being opened for it, written by the world with the body as the acting Soul).
pub trait Links {
    fn track(
        &mut self,
        body: &Moved,
        link: Id,
        speed: i64,
        at: Micros,
    ) -> Result<Option<Track>, Refusal>;
    /// Whether `link` is taken in turns (N8): its owner's turns keep its far end clear of the walkers it lets in, and a
    /// crossing of it lands only where no body stands or lands (#6263).
    fn in_turns(&self, _link: Id) -> bool {
        false
    }
    /// How far either side of the middle of `link`'s ends `body` may stand with its whole collision radius inside the
    /// link, µm (the narrower end's half span), if the world knows it (#6263: how far along its end a crossing may land).
    fn end_room(&self, _body: Id, _link: Id) -> Option<i64> {
        None
    }
    /// `link`'s end on `node`, as its segment's two ends in that node's frame, if the world knows it (#7549: the spots
    /// along the end a crossing that lands at a point of its own, `Track::arrive`, may land on instead).
    fn end_on(&self, _link: Id, _node: Id) -> Option<(Vec3, Vec3)> {
        None
    }
    /// `at` on `to`'s floor (that node's frame) in the frame a crossing from `here` follows its line in, if the world
    /// knows both frames (#7549: where a crossing's line ends for a spot it lands on instead).
    fn line_point(&self, _here: Id, _to: Id, _at: Vec3) -> Option<Vec3> {
        None
    }
    /// Whether `body` may stand at `at` (x and z) on `node`'s ground as a crossing lands it there (#6263).
    fn stands(&self, _body: &Moved, _node: Id, _at: Vec3) -> bool {
        false
    }
    /// The ground the track last given for `body` lands it on, when not dry (#3225: across a shore), taken once.
    fn lands_on(&mut self, _body: Id) -> Option<crate::gaits::Ground> {
        None
    }
}

/// A running skill on a body.
pub struct Run {
    pub body: Id,
    /// The driver the controller gave this run's claims ([`Controller::claim`]).
    pub driver: Driver,
    pub skill: Box<dyn Skill>,
}

/// One entry a skill emitted: its body, the changes and what they meant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Emit {
    pub body: Id,
    pub changes: Vec<Change>,
    pub meaning: Option<Event>,
}

/// The marks a walk sets on its own body, which other walks read (#7273): waiting for a link ([`F_WAITING`]), the
/// body it gives way to ([`F_GIVES_WAY`]) and its end short of its goal ([`F_SHORT`]).
pub const WALK_MARKS: [u64; 3] = [F_WAITING, F_GIVES_WAY, F_SHORT];

/// What a walk the forms step did to its body's marks (#7273), in order: it began, it set its own fields (an entry it
/// emitted), or it is over (ended, or its run let it go). [`Runner::form_walk_marks`] sets them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WalkMarks {
    Began(Id),
    Set(Emit),
    Over(Id),
}

/// A timer a skill set on its body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Timer {
    pub body: Id,
    pub id: Id,
    /// World time it is due, µs.
    pub due: Micros,
    pub name: Name,
}

/// What a tick's skills asked for, held until all of them have stepped.
#[derive(Debug, Default)]
pub struct Staged {
    /// Controller inputs with their run's driver, in body order; a run's last input in the tick wins.
    pub controls: Vec<(Id, Driver, ControllerInput)>,
    /// Crossings asked for, with their run's driver: body, driver, link and speed (µm a second).
    pub crossings: Vec<(Id, Driver, Id, i64)>,
    pub emits: Vec<Emit>,
    pub timers: Vec<Timer>,
    /// Timers cleared: body and timer.
    pub cleared: Vec<(Id, Id)>,
    /// The runs that ended this tick, with how; they are no longer in the run list.
    pub ended: Vec<(Id, Progress)>,
    /// Host calls made, every kind counted.
    pub calls: u64,
    draws: u64,
}

/// The host one skill sees while it steps.
struct WorldHost<'a, G> {
    tree: &'a Tree,
    geometry: &'a G,
    now: Micros,
    seed: u64,
    body: Id,
    driver: Driver,
    /// `None` for a skill stepped beside others ([`Skill::beside`]): it may neither draw nor set a timer.
    minter: Option<&'a mut Minter>,
    staged: &'a mut Staged,
    /// Host calls, reads and questions included (they take `&self`).
    calls: Cell<u64>,
}

fn splitmix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn outside(node: Id) -> Refusal {
    Refusal {
        name: "write-outside-own",
        detail: replica::world_model::show(node),
    }
}

impl<G: Geometry> WorldHost<'_, G> {
    fn count(&self) {
        self.calls.set(self.calls.get() + 1);
    }

    /// T9 rule 7: changes to the body and to nodes the same changes create under it, all or none.
    fn own(&self, changes: &[Change]) -> Result<(), Refusal> {
        let mut mine = BTreeSet::from([self.body]);
        let check = |mine: &BTreeSet<Id>, n: Id| {
            if mine.contains(&n) {
                Ok(())
            } else {
                Err(outside(n))
            }
        };
        for c in changes {
            match c {
                Change::Create { node, pose, .. } => {
                    check(&mine, pose.frame.node)?;
                    mine.insert(*node);
                }
                // Moving the body into another frame is motion too: the controller carries it (T9b #3120).
                Change::Reparent { node, .. } if *node == self.body => {
                    return Err(Refusal {
                        name: "reparent-outside-controller",
                        detail: replica::world_model::show(*node),
                    });
                }
                Change::Remove { node }
                | Change::Reparent { node, .. }
                | Change::Set { node, .. }
                | Change::Rows { node, .. } => check(&mine, *node)?,
                Change::Link { ends, owner, .. } => check(&mine, owning(*ends, *owner))?,
                Change::Unlink { link } => match self.tree.link(*link) {
                    Some((_, ends, owner, _)) => check(&mine, owning(ends, owner))?,
                    None => return Err(outside(*link)),
                },
                // The controller is the body's only driver of motion (B1 #2680).
                Change::Motion(h) if h.node == self.body => {
                    return Err(Refusal {
                        name: "motion-outside-controller",
                        detail: replica::world_model::show(h.node),
                    });
                }
                Change::Motion(h) => check(&mine, h.node)?,
            }
        }
        Ok(())
    }
}

fn owning(ends: [Id; 2], owner: End) -> Id {
    match owner {
        End::First => ends[0],
        End::Second => ends[1],
    }
}

impl<G: Geometry> Host for WorldHost<'_, G> {
    fn now(&self) -> Micros {
        self.count();
        self.now
    }

    fn body(&self) -> Id {
        self.count();
        self.body
    }

    fn read(&self, node: Id) -> Option<Seen> {
        self.count();
        if let Some(s) = self.geometry.read(node) {
            return Some(s);
        }
        let n = self.tree.node(self.tree.handle(node)?)?;
        Some(Seen {
            id: n.id(),
            kind: n.kind().clone(),
            parent: n.parent(),
            position: n.place().map_or(Vec3::ZERO, |p| p.position),
            fields: n.fields().clone(),
        })
    }

    fn field(&self, node: Id, field: u64) -> Option<Value> {
        self.count();
        if let Some(v) = self.geometry.field(node, field) {
            return v;
        }
        let n = self.tree.node(self.tree.handle(node)?)?;
        n.fields().get(&field).cloned()
    }

    fn position(&self, node: Id) -> Option<Vec3> {
        self.count();
        if let Some(p) = self.geometry.position(node) {
            return Some(p);
        }
        let n = self.tree.node(self.tree.handle(node)?)?;
        Some(n.place().map_or(Vec3::ZERO, |p| p.position))
    }

    fn ask(&self, q: &Ask) -> Option<Answer> {
        self.count();
        self.geometry.ask(self.body, q)
    }

    fn stand_near(&self, at: Vec3, reach: i64) -> Option<Vec3> {
        self.count();
        self.geometry.stand_near(self.body, at, reach)
    }

    fn legs(&self, node: Id, at: Vec3, reach: i64) -> Option<Vec<(Vec3, Option<Id>)>> {
        self.count();
        let legs = self.geometry.legs(self.body, node, at, reach)?;
        Some(legs.into_iter().map(|l| (l.to, l.link)).collect())
    }

    fn plan_walk(&self, step: usize, node: Id, at: Vec3, reach: i64) -> WalkPlan {
        self.count();
        self.geometry.plan_walk(self.body, step, node, at, reach)
    }

    fn plan_makes(&self, step: usize, kinds: &[Name]) -> MakePlan {
        self.count();
        self.geometry.plan_makes(self.body, step, kinds)
    }

    fn within_reach(&self, node: Id) -> Option<bool> {
        self.count();
        self.geometry.within_reach(self.body, node)
    }

    fn reach_told(&self, node: Id) -> Option<(i64, i64)> {
        self.count();
        self.geometry.reach_told(self.body, node)
    }

    fn reach_more(&self) -> i64 {
        self.count();
        self.geometry.reach_more(self.body)
    }

    fn step_position(&self, input: ControllerInput, dt: Micros) -> Option<Vec3> {
        self.count();
        self.geometry.step_position(self.body, input, dt)
    }

    fn apart(&self, other: Id) -> Option<i64> {
        self.count();
        self.geometry.apart(self.body, other)
    }

    fn set_timer(&mut self, after: Micros, name: Name) -> Id {
        self.count();
        let Some(minter) = self.minter.as_deref_mut() else {
            panic!("{BESIDE_ORDERED}: a skill stepped beside others set a timer");
        };
        // A scope's 2^64 counters cannot run out in a world's life; if they did, the timer is named by its body.
        let id = minter.mint().unwrap_or(self.body);
        self.staged.timers.push(Timer {
            body: self.body,
            id,
            due: self.now.saturating_add(after),
            name,
        });
        id
    }

    fn clear_timer(&mut self, timer: Id) {
        self.count();
        self.staged.cleared.push((self.body, timer));
    }

    fn draw(&mut self) -> u64 {
        self.count();
        if self.minter.is_none() {
            panic!("{BESIDE_ORDERED}: a skill stepped beside others drew");
        }
        self.staged.draws += 1;
        splitmix(self.seed ^ splitmix(self.staged.draws))
    }

    fn control(&mut self, input: ControllerInput) {
        self.count();
        match self.staged.controls.last_mut() {
            Some((b, d, last)) if *b == self.body && *d == self.driver => *last = input,
            _ => self.staged.controls.push((self.body, self.driver, input)),
        }
    }

    fn cross(&mut self, link: Id, speed: i64) {
        self.count();
        self.staged
            .crossings
            .push((self.body, self.driver, link, speed));
    }

    fn emit(&mut self, changes: Vec<Change>, meaning: Option<Event>) -> Result<(), Refusal> {
        self.count();
        self.own(&changes)?;
        self.staged.emits.push(Emit {
            body: self.body,
            changes,
            meaning,
        });
        Ok(())
    }
}

/// One tick's skill phase: steps every run once, in body id order, against `tree` as it stands (the tick's start),
/// and returns what they asked for, staged. Runs that end are taken out of `runs` and listed in [`Staged::ended`].
pub fn step(
    tree: &Tree,
    geometry: &impl Geometry,
    now: Micros,
    seed: u64,
    minter: &mut Minter,
    runs: &mut Vec<Run>,
) -> Staged {
    step_in_units(tree, geometry, now, seed, minter, runs, &mut Units::new())
}

/// [`step`], each skill's step one unit in K11's wrapper (`crate::unit`; K18 #3160): it stages into a [`Staged`] of
/// its own, kept only if it returns. A panic drops that stage and ends the run `unit-panicked`, its body idle; the
/// other runs and the tick go on. A skill whose unit is retired (its third panic) ends `unit-retired`.
pub fn step_in_units(
    tree: &Tree,
    geometry: &impl Geometry,
    now: Micros,
    seed: u64,
    minter: &mut Minter,
    runs: &mut Vec<Run>,
    units: &mut Units,
) -> Staged {
    let mut staged = Staged::default();
    runs.sort_by_key(|r| r.body);
    runs.retain_mut(|r| {
        let unit = r.skill.shape().name;
        let draws = staged.draws;
        let ran = units.run(
            unit.as_str(),
            r.body,
            &(),
            |_, out: &mut Vec<(Staged, Progress)>| {
                let mut own = Staged {
                    draws,
                    ..Staged::default()
                };
                let mut host = WorldHost {
                    tree,
                    geometry,
                    now,
                    seed,
                    body: r.body,
                    driver: r.driver,
                    minter: Some(&mut *minter),
                    staged: &mut own,
                    calls: Cell::new(0),
                };
                let progress = r.skill.step(&mut host);
                let calls = host.calls.get();
                own.calls += calls;
                out.push((own, progress));
            },
        );
        let (own, progress) = match ran {
            Ran::Done(mut v) => match v.pop() {
                Some(x) => x,
                None => return true,
            },
            Ran::Failed(e) => (Staged::default(), Progress::Failed(named(e.reason))),
            Ran::Refused(name) => (Staged::default(), Progress::Failed(named(name))),
        };
        staged.merge(own);
        match progress {
            Progress::Going => true,
            ended => {
                staged.ended.push((r.body, ended));
                false
            }
        }
    });
    staged
}

/// Lends `f` the host `body` sees under `driver`, outside the tick's skill phase, its calls staged and counted in
/// `staged` as [`step`]'s are: for a skill the world wakes on an event instead of stepping it each tick (F1 #2766).
#[allow(clippy::too_many_arguments)]
pub fn lend<T>(
    tree: &Tree,
    geometry: &impl Geometry,
    now: Micros,
    seed: u64,
    minter: &mut Minter,
    (body, driver): (Id, Driver),
    staged: &mut Staged,
    f: impl FnOnce(&mut dyn Host) -> T,
) -> T {
    let mut host = WorldHost {
        tree,
        geometry,
        now,
        seed,
        body,
        driver,
        minter: Some(minter),
        staged,
        calls: Cell::new(0),
    };
    let out = f(&mut host);
    host.staged.calls += host.calls.get();
    out
}

impl Staged {
    /// Adds one run's stage to the tick's, in order; its draws count on from where the tick's stood.
    fn merge(&mut self, own: Staged) {
        self.controls.extend(own.controls);
        self.crossings.extend(own.crossings);
        self.emits.extend(own.emits);
        self.timers.extend(own.timers);
        self.cleared.extend(own.cleared);
        self.ended.extend(own.ended);
        self.calls += own.calls;
        self.draws = self.draws.max(own.draws);
    }
}

/// Hands a tick's staged controller inputs to the controller, each under its run's driver: the one place a skill's
/// inputs go on (B1 #2680). An input whose driver does not hold the body's locomotion is refused by the controller and
/// changes nothing; the refusals are returned with their bodies.
pub fn hand_on(staged: &Staged, controller: &mut Controller) -> Vec<(Id, Refusal)> {
    hand_on_threads(staged, controller, 1)
}

/// [`hand_on`] on `threads` threads (N17b): the same refusals, in the same order.
pub fn hand_on_threads(
    staged: &Staged,
    controller: &mut Controller,
    threads: usize,
) -> Vec<(Id, Refusal)> {
    controller.set_velocities_on(&staged.controls, threads)
}

/// A crossing waits while another body stands within this of where it lands, µm (#4215).
pub use crate::controller::LANDING_ROOM;

/// Hands a tick's staged crossings on: for each, the world's [`Links`] gives the track (or opens a shut door, and the
/// body stands), and the controller carries the body along it under the run's driver. Refusals are returned with
/// their bodies; a refused crossing changes nothing.
pub fn carry(
    staged: &Staged,
    controller: &mut Controller,
    links: &mut impl Links,
    at: Micros,
) -> Vec<(Id, Refusal)> {
    carry_past(staged, controller, links, at, &BTreeSet::new())
}

/// [`carry`], with a crossing held while a body other than those in `queued` stands where it would land (#4215); a
/// crossing of a link taken in turns is held while any other body stands or lands there (#6263).
pub fn carry_past(
    staged: &Staged,
    controller: &mut Controller,
    links: &mut impl Links,
    at: Micros,
    queued: &BTreeSet<Id>,
) -> Vec<(Id, Refusal)> {
    let mut refused = Vec::new();
    // Those asking to cross this tick leave where they stand: a body at a link's far end asking the other way does not
    // hold a crossing toward it.
    let mut leaving: BTreeSet<Id> = staged.crossings.iter().map(|c| c.0).collect();
    leaving.extend(queued);
    // Where the bodies being carried land (node and point), read once when a crossing taken in turns is first asked
    // and added to as crossings begin.
    let mut landings: Option<Vec<(Id, Id, Vec3)>> = None;
    for &(body, driver, link, speed) in &staged.crossings {
        let Some(b) = controller.body(body).copied() else {
            refused.push((
                body,
                Refusal {
                    name: "body-unknown",
                    detail: replica::world_model::show(body),
                },
            ));
            continue;
        };
        let r = match links.track(&b, link, speed, at) {
            // A link taken in turns (#6263): its crossing lands only on a spot APART from every body, standing there
            // or being carried to land there: the end's middle, else the nearest free spot along the end the link's
            // width leaves room for; and at its end it is held for good, never set down on a body, landing on a free
            // spot along the end if one stands where it lands then ([`Controller::hold_along`]).
            Ok(Some(mut t)) if links.in_turns(link) && !controller.oncoming(body, &t) => {
                let landed = landings.get_or_insert_with(|| {
                    controller
                        .ids()
                        .filter_map(|o| controller.lands_at(o).map(|(n, p)| (o, n, p)))
                        .collect()
                });
                let along = along_end(links, &b, link, &t);
                let lands = t.arrive.or_else(|| t.line.last().copied());
                let free = lands.is_none_or(|p| landing_free(controller, landed, body, t.to, p))
                    || match along
                        .iter()
                        .copied()
                        .find(|q| landing_free(controller, landed, body, t.to, q.stand))
                    {
                        Some(q) => {
                            t.land_on(q);
                            true
                        }
                        None => false,
                    };
                if free {
                    t.hold = true;
                    let lands = links.lands_on(body);
                    let r = controller
                        .cross(body, driver, t)
                        .and_then(|()| lands.map_or(Ok(()), |g| controller.lands_on(body, g)))
                        .and_then(|()| controller.hold_along(body, along));
                    if let Some((n, p)) = controller.lands_at(body) {
                        landed.push((body, n, p));
                    }
                    r
                } else {
                    // None free: it stands and asks again.
                    controller.set(
                        body,
                        driver,
                        Part::Velocity(Vec3::ZERO, replica::pose::Mode::Surface),
                    )
                }
            }
            // Any other crossing (#7549): at its end it lands on a free spot along the end instead when a body stands
            // where it lands ([`Controller::land_along`]); and none is being carried across the link the other way,
            // one begun this tick too (#6719, #7664: its line is one track).
            Ok(Some(t))
                if !controller.landing_taken(body, &t, LANDING_ROOM, &leaving)
                    && !controller.oncoming(body, &t) =>
            {
                let lands = links.lands_on(body);
                let ends = along_end(links, &b, link, &t);
                let r = controller
                    .cross(body, driver, t)
                    .and_then(|()| lands.map_or(Ok(()), |g| controller.lands_on(body, g)))
                    .and_then(|()| controller.land_along(body, ends));
                // Where it lands, for a crossing taken in turns asked after it this tick.
                if let Some(landed) = landings.as_mut()
                    && let Some((n, p)) = controller.lands_at(body)
                {
                    landed.push((body, n, p));
                }
                r
            }
            // A shut door being opened, a body standing where it would land (#4215), or one being carried across the
            // link the other way (#6719): it stands and asks again.
            Ok(_) => controller.set(
                body,
                driver,
                Part::Velocity(Vec3::ZERO, replica::pose::Mode::Surface),
            ),
            Err(r) => Err(r),
        };
        if let Err(r) = r {
            refused.push((body, r));
        }
    }
    refused
}

/// Whether `at` on `node` is free for `body` to land on (#6263): no other body stands within [`LANDING_ROOM`] of it (x
/// and z), and none of `landings` (the bodies being carried: body, node, point) lands there.
fn landing_free(
    controller: &Controller,
    landings: &[(Id, Id, Vec3)],
    body: Id,
    node: Id,
    at: Vec3,
) -> bool {
    let room = i128::from(LANDING_ROOM).pow(2);
    let apart = |p: Vec3| i128::from(p.x - at.x).pow(2) + i128::from(p.z - at.z).pow(2) >= room;
    !controller
        .near()
        .bodies_within(node, [at.x, at.z], LANDING_ROOM)
        .iter()
        .any(|&(o, _)| o != body)
        && landings
            .iter()
            .all(|&(o, n, p)| o == body || n != node || apart(p))
}

/// The other spots along `link`'s far end that `track` could land `body` on (#6263, and #7549 for any link), nearest the end's middle first,
/// one [`LANDING_ROOM`] apart: across the track's last stretch, within the span of the link's ends (cut for the body's
/// collision radius, [`Links::end_room`]), each on ground it may stand on. None when the track lands it in another frame
/// than its line's.
fn along_end(links: &impl Links, body: &Moved, link: Id, track: &Track) -> Vec<EndSpot> {
    let Some(half) = links.end_room(body.id, link) else {
        return Vec::new();
    };
    // Where it lands, and the way along the end there: square to the track's last stretch, or, for a crossing that lands
    // at a point of its own on another floor (#7549), along that floor's end of the link, in that floor's frame; each
    // spot is then also given in the line's frame, so the line ends where the body stands.
    let (last, dx, dz) = match (track.arrive, &track.line[..]) {
        (None, [.., from, last]) => (*last, -(last.z - from.z), last.x - from.x),
        (Some(at), _) => match links.end_on(link, track.to) {
            Some((a, b)) => (at, b.x - a.x, b.z - a.z),
            None => return Vec::new(),
        },
        _ => return Vec::new(),
    };
    let len = (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt() as i64;
    if len == 0 {
        return Vec::new();
    }
    let here = crate::walk::node_of(body);
    (1..)
        .map(|k| k * LANDING_ROOM)
        .take_while(|&off| off <= half)
        .flat_map(|off| [off, -off])
        .map(|off| Vec3::new(last.x + dx * off / len, last.y, last.z + dz * off / len))
        .filter(|&q| links.stands(body, track.to, q))
        .filter_map(|q| match track.arrive {
            None => Some(EndSpot { stand: q, line: q }),
            Some(_) => links
                .line_point(here, track.to, q)
                .map(|line| EndSpot { stand: q, line }),
        })
        .collect()
}

/// Skills on bodies in the controller over a town, a tick at a time (T9c #3127).
pub struct Runner {
    pub controller: Controller,
    /// Each body's own fields: set by its skill's entries and by the world's rules (N10's ladder). The tree does not
    /// hold bodies yet.
    pub fields: BTreeMap<Id, BTreeMap<u64, Value>>,
    /// The running skills.
    pub runs: Vec<Run>,
    /// The bodies staying where they are by their own order (E3's order; a scripted marker here): no run moves them.
    pub staying: BTreeSet<Id>,
    /// The bodies the host keeps where they are for a move of their own (a walk, a sit, a lie, a rise, a sitter on
    /// the floor before contact) or a place they hold (a seat taken or being taken): a make-way never steps one aside
    /// (#6188). The host sets it before the ladder runs and before it asks a make-way.
    pub in_place: BTreeSet<Id>,
    pub tick: Micros,
    /// World time, µs: the end of the last tick.
    pub now: Micros,
    /// The runs that ended: when (the tick's start) and how.
    pub ended: BTreeMap<Id, (Micros, Progress)>,
    /// What each body was sent to, and the order it was sent for: it asks a standing spot near the point (N9) while
    /// its order lasts.
    pub asks: BTreeMap<Id, (Target, Id)>,
    /// The place each asker was granted (µm, the frame of the node it stands on there: the target's, or an overflow's).
    pub granted: BTreeMap<Id, Vec3>,
    /// The walks granted an overflow point round a crowded target, until they end (A2-5).
    pub overflow: BTreeSet<Id>,
    /// The bodies held in a place (a seat, a bed) since their spot was granted (#7640): off that spot, never settled
    /// on it again until a new one is granted.
    left_spot: BTreeSet<Id>,
    /// The actual planner's route metrics, bound to the body and its current order (C29).
    route_metrics: BTreeMap<Id, (Id, crate::walk::town::RouteMetrics)>,
    /// The last tick's refusals, each of one body (the tick went on for the others), in the order they came; each
    /// refused body's run ended by the first one's name.
    pub refused: Vec<(Id, Refusal)>,
    /// The utterances the last tick's controller step started (B11), with when each ends: the world resolves their
    /// hearers (`crate::speech::heard`).
    pub said: Vec<(Id, Line, Micros)>,
    /// The bodies found off the ground after an edit (G3): held, standing, until they are walked out.
    pub off_ground: BTreeSet<Id>,
    /// The node each body stood on and that node's ground version, as of the last [`Runner::reground`] (G3).
    stood: BTreeMap<Id, (Id, u64)>,
    /// When [`Runner::reground`] last ran (the tick's start).
    grounded: Option<Micros>,
    /// The routes the world gave each body (`F_ROUTE`), counted.
    routes: BTreeMap<Id, u64>,
    seed: u64,
    minter: Minter,
    /// Each skill's step is a unit in K11's wrapper: a panic ends that run, a third retires the skill (K18 #3160).
    pub units: Units,
    /// Threads stepping the skills that may be stepped side by side ([`Skill::beside`], N17b #3255), the tick's own
    /// included; 1 steps them all on it. Whatever the count, every tick's outcome is the same.
    pub threads: usize,
    /// How many such skills one thread takes at a time, in body order. The outcome does not depend on it either.
    pub chunk: usize,
    /// The walks' place requests still out at the planner (S8): each walk's order and the batch it went in.
    out_places: BTreeMap<Id, (Id, u64)>,
    /// The walkers' line requests still out at the planner (S8): each walker's leg end and the batch it went in.
    out_lines: BTreeMap<Id, (Vec3, u64)>,
    /// The loads being carried, as the world last sampled them ([`Carried`]): a walker keeps apart from each as from
    /// bodies standing in a row, unless it carries it. Set by the world each tick ([`Runner::carrying`]).
    carried: Vec<Carried>,
    /// The bodies in a crew, as the world last read them (#5605): their marks say so to the spot tables. Set by the
    /// world each tick ([`Runner::crews`]).
    crews: BTreeSet<Id>,
    /// The bodies the world's contacts say hold something now (#7756): a current member of an activity its contacts
    /// name, never membership alone. Set by the world each tick ([`Runner::holders`]).
    holders: BTreeSet<Id>,
    /// All current activity memberships by body, supplied by the authoritative world each tick.
    activity_memberships: BTreeMap<Id, BTreeSet<Id>>,
    /// The pairs of bodies that hold each other now (two walking hand in hand), lower id first, as the world last
    /// read them. Set by the world each tick ([`Runner::holding_each_other`]).
    held_pairs: BTreeSet<(Id, Id)>,
    /// Current move targets of place walks, by walker. Refreshed before each tick.
    place_partners: BTreeMap<Id, Id>,
    /// Per walk's order, the thing whose place it walks to, as the world read it at the walk's start (#5605): its mark
    /// says so to the spot tables. Set by the world ([`Runner::places_of`]); an order whose ask has ended is dropped.
    places_of: BTreeMap<Id, Id>,
}

/// A load being carried (moving-group rule 3: a carry's rider), as a walker's `Ask::Near` sees it: the walkers' map
/// learns where a load rests only when it is set down or seated, so while it is carried it stands among the bodies
/// near instead, as points across its outline on the plan, each under the load's own id, at the load's height and
/// moving with it. Its carriers do not see it: they stand at its ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carried {
    pub load: Id,
    /// The node it is carried over, whose frame its points are in.
    pub node: Id,
    pub points: Vec<Vec3>,
    pub velocity: Vec3,
    pub carriers: Vec<Id>,
    /// The material outline and vertical band in the carried node frame, µm.
    pub outline: Option<([[i64; 2]; 4], [i64; 2])>,
}

/// The most apart two points that stand for a carried load are, µm: a walker's two radii and their slack (the route
/// skill's own space, [`skills::route::ROOM`]) twice over are more, so no walker passes between them.
pub const CARRIED_GAP: i64 = 400_000;

impl Carried {
    /// A load whose long axis runs from `back` to `front` on the plan (µm) and that is `half_width` wide each side of
    /// it, at height `y`: points every [`CARRIED_GAP`] at most, along its length and across its width, drawn in a
    /// walker's own space ([`skills::route::ROOM`]) from its outline, so a walker kept two spaces from each keeps clear
    /// of the outline.
    pub fn new(
        load: Id,
        node: Id,
        (front, back): ([i64; 2], [i64; 2]),
        half_width: i64,
        y: i64,
        velocity: Vec3,
        carriers: Vec<Id>,
    ) -> Carried {
        let room = skills::route::ROOM;
        let d = [front[0] - back[0], front[1] - back[1]];
        let l = i128::from(d[0]).pow(2) + i128::from(d[1]).pow(2);
        let l = i64::try_from(l.isqrt()).unwrap_or(0);
        let mut points = Vec::new();
        if l > 0 {
            let inset = |half: i64| (half - room).max(0);
            let (along, across) = (inset(l / 2), inset(half_width));
            let count = |half: i64| (half * 2 + CARRIED_GAP - 1) / CARRIED_GAP + 1;
            let (na, nc) = (count(along), count(across));
            let mid = [(front[0] + back[0]) / 2, (front[1] + back[1]) / 2];
            let at = |k: i64, n: i64, half: i64| {
                if n == 1 {
                    0
                } else {
                    -half + 2 * half * k / (n - 1)
                }
            };
            for i in 0..na {
                let a = at(i, na, along);
                for j in 0..nc {
                    let c = at(j, nc, across);
                    let x = i128::from(a) * i128::from(d[0]) - i128::from(c) * i128::from(d[1]);
                    let z = i128::from(a) * i128::from(d[1]) + i128::from(c) * i128::from(d[0]);
                    let v = |n: i128| i64::try_from(n / i128::from(l)).unwrap_or(0);
                    points.push(Vec3::new(mid[0] + v(x), y, mid[1] + v(z)));
                }
            }
        }
        Carried {
            load,
            node,
            points,
            velocity,
            carriers,
            outline: None,
        }
    }
}

fn decode_int(v: &Value) -> Option<i64> {
    match v {
        Value::Uint(u) => i64::try_from(*u).ok(),
        Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    }
}

/// A body's waiting mark (`F_WAITING`, `[link, distance µm]`), from its fields.
pub fn waiting(fields: Option<&BTreeMap<u64, Value>>) -> Option<(Id, i64)> {
    let Some(Value::Array(a)) = fields?.get(&F_WAITING) else {
        return None;
    };
    let [l, g] = a.as_slice() else { return None };
    Some((read_id(l).ok()?, decode_int(g)?))
}

fn body_kind() -> Name {
    Name::new("souls:body").unwrap_or_else(|| unreachable!("a fixed name"))
}

/// A refusal's name as a run's end.
pub fn named(name: &str) -> Name {
    Name::new(name).unwrap_or_else(body_kind)
}

fn int(n: i64) -> Value {
    match u64::try_from(n) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(n.unsigned_abs() - 1),
    }
}

/// The `F_ROUTE` value of route `count`: `[count, [[x, y, z] or [x, y, z, link], ...]]`.
fn route_value(count: u64, legs: &[Leg]) -> Value {
    let legs = legs
        .iter()
        .map(|l| {
            let mut v = vec![int(l.to.x), int(l.to.y), int(l.to.z)];
            v.extend(l.link.map(|k| k.to_value()));
            Value::Array(v)
        })
        .collect();
    Value::Array(vec![Value::Uint(count), Value::Array(legs)])
}

/// One exact slot's reach question, tied to the pending move's order so an older answer cannot serve a new move.
#[derive(Clone, Debug)]
pub struct ReachQuestion {
    pub body: Id,
    pub at: Vec3,
    pub thing: Id,
    pub slot: u64,
    pub order: Id,
    pub points: [Vec3; 2],
}

/// Body, fixture, exact slot, and move order.
pub type ReachKey = (Id, Id, u64, Id);

/// What a tick asks the world's planner (K18b, #3175), read as of the tick's start, for the planner to answer
/// before the next tick: the route searches the clock does not run.
#[derive(Clone, Debug, Default)]
pub struct Wants {
    /// Non-default admitted classes of this exact body snapshot.
    pub classes: BTreeMap<Id, replica::kinds::sizes::Size>,
    /// The tick's end, world time: the spot tables are written for it.
    pub at: Micros,
    /// Every body's mark, for the spot tables (N9): `None` in a batch of reach questions alone, which writes none.
    pub marks: Option<Vec<Mark>>,
    /// The walks waiting for their place: the body as it stood, its target and its order.
    pub places: Vec<(Moved, Target, Id)>,
    /// The walkers that need a new line and whose straight way to the leg's end was not clear: the body as it stood
    /// and the leg's end.
    pub lines: Vec<(Moved, Vec3)>,
    /// Reach questions (B2, B3), retaining exact slot and pending move identity.
    pub reach: Vec<ReachQuestion>,
    /// Immutable map identity shared by every route, line, reach and form question in this batch.
    pub form_map: Option<std::sync::Arc<crate::ground::Versions>>,
    pub forms: Vec<crate::planner::FormQuestion>,
}

/// A walk's place and legs, or a refusal's name.
pub type Placed = Result<
    (
        crate::spots::Granted,
        Vec<Leg>,
        crate::walk::town::RouteMetrics,
    ),
    &'static str,
>;

/// The lines a tick's walkers asked for: the body as it stood and the leg's end.
type Asked = RefCell<Vec<(Moved, Vec3)>>;

/// The planner's answers to a tick's [`Wants`], used by the next tick ([`Runner::tick_planned`]).
#[derive(Clone, Debug, Default)]
pub struct Planned {
    /// The originating batch map, shared with its authoritative caller.
    pub map: Option<std::sync::Arc<crate::ground::Versions>>,
    /// Each walk given an answer: its order, then its place and legs, or a refusal's name.
    pub places: BTreeMap<Id, (Id, Placed)>,
    /// The walks whose granted place a change of the ground took away in the planner's spot tables (A2-5): planned
    /// again.
    pub revoked: Vec<Id>,
    /// Each walker's line (#3167's, found by the planning call `View::search`) toward the leg's end it asked for, or
    /// the search's refusal.
    pub lines: Found,
    /// Straight distances, µm, for exactly the body, fixture, slot and move order asked.
    pub reach: BTreeMap<ReachKey, [i64; 2]>,
    /// Route searches run for these answers (legs and lines).
    pub searched: u64,
    pub forms: BTreeMap<crate::planner::FormKey, crate::planner::FormAnswer>,
    /// Where the planner's batches stand as this tick reads its answers (S8), set by whoever sends and takes them:
    /// with it, a walk or a walker whose request is still out is not asked again; without, every tick asks again.
    pub batches: Option<Batches>,
}

/// The planner's batches as a tick reads its answers (S8), counted from the first batch sent: those taken so far
/// (every batch below `taken` has been answered or dropped) and the number of the batch this tick's wants go in.
/// Counted on the clock's side, from what it sent and took, so a lockstep replay that takes the same batches at the
/// same ticks (K12) asks the same questions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Batches {
    pub taken: u64,
    pub next: u64,
}

impl Batches {
    /// Whether a request that went in batch `sent` is still out.
    fn out(self, sent: u64) -> bool {
        sent >= self.taken
    }
}

impl Planned {
    /// Discards answers from an obsolete map before they can enter a current cache. Searches remain counted.
    pub fn keep_map(&mut self, current: &std::sync::Arc<crate::ground::Versions>) {
        if self
            .map
            .as_ref()
            .is_none_or(|map| !std::sync::Arc::ptr_eq(map, current))
        {
            self.places.clear();
            self.lines.clear();
            self.reach.clear();
            self.forms.clear();
            self.map = None;
        }
    }

    /// Takes `later`'s answers over these. A different map cannot retain answers from its predecessor.
    pub fn merge(&mut self, later: Planned) {
        // Unstamped legacy answers cannot acquire a stamped cache's current identity.
        // A revoked grant is let go whatever map it came with (A2-5).
        self.revoked.extend(later.revoked);
        if self.map.is_some() && later.map.is_none() {
            self.searched += later.searched;
            return;
        }
        if let Some(map) = &later.map {
            self.keep_map(map);
            self.map = Some(std::sync::Arc::clone(map));
        }
        self.places.extend(later.places);
        self.lines.extend(later.lines);
        self.reach.extend(later.reach);
        for (key, answer) in later.forms {
            if self
                .forms
                .get(&key)
                .is_none_or(|old| old.generation <= answer.generation)
            {
                self.forms.insert(key, answer);
            }
        }
        self.searched += later.searched;
        if later.batches.is_some() {
            self.batches = later.batches;
        }
    }
}

/// The world a tick's skills ask: the town's answers and the runner's bodies.
struct Here<'a> {
    town: View<'a>,
    controller: &'a Controller,
    fields: &'a BTreeMap<Id, BTreeMap<u64, Value>>,
    settled: &'a BTreeSet<Id>,
    place_partner: Option<Id>,
    walk: bool,
    /// The loads being carried ([`Carried`]).
    carried: &'a [Carried],
    /// A body's kind, named once a tick, not at each read (#3213).
    kind: Name,
    /// With a planner (K18b): its lines of the last tick, and the lines asked for in this one. Without, the town
    /// searches the route itself.
    planned: Option<(&'a Planned, Asked)>,
}

impl Here<'_> {
    /// Where `me` aims next on its way to `to`, x and z µm.
    fn toward(&self, me: &Moved, to: Vec3) -> Result<[i64; 2], Refusal> {
        let corner = match &self.planned {
            None => self.town.corner(me, to),
            Some((planned, asked)) => self.town.corner_planned(
                me,
                to,
                &Plans {
                    found: &planned.lines,
                    asked,
                },
            ),
        }?;
        if self.walk && self.place_partner.is_none() && !self.carried.is_empty() {
            return Ok(
                held_route::corner(self.controller, &self.town, me, self.carried, corner)
                    .unwrap_or(corner),
            );
        }
        Ok(corner)
    }
}

impl Geometry for Here<'_> {
    fn ask(&self, body: Id, q: &Ask) -> Option<Answer> {
        let me = self.controller.body(body)?;
        match q {
            Ask::Distance { .. } => None,
            Ask::Toward { to, .. } => self.toward(me, *to).ok().map(|[x, z]| {
                Answer::Point(Vec3::new(
                    x,
                    if [x, z] == [to.x, to.z] { to.y } else { 0 },
                    z,
                ))
            }),
            Ask::Near { radius } => Some(Answer::Near(near(
                self.controller,
                self.carried,
                body,
                *radius,
                &self.town.across(),
            ))),
        }
    }

    fn step_position(&self, body: Id, input: ControllerInput, dt: Micros) -> Option<Vec3> {
        let me = self.controller.body(body)?;
        let surface = self.town.surface_of(me)?;
        let input = ControllerInput {
            velocity: crate::controller::gait_cut(input.velocity, self.controller.ground(body)),
            mode: input.mode,
        };
        Some(
            Controller::probe(surface, me, input, dt, 0)
                .ok()?
                .pose
                .position,
        )
    }

    fn apart(&self, body: Id, other: Id) -> Option<i64> {
        // A pair taking its places for a touch keeps the ordinary passing guard;
        // its roles set the distance between them, as in the spot tables (#5605).
        if self.place_partner == Some(other) {
            return None;
        }
        // A body held in a place (a seat, a bed) keeps its place's spacing, which the place's kind sets, not its
        // class's: a walk to the stand point beside it is not kept off (#7557).
        if self
            .controller
            .body(other)
            .is_some_and(|b| matches!(b.pose.support, replica::pose::Support::Slot))
        {
            return None;
        }
        let (a, b) = (self.controller.build(body)?, self.controller.build(other)?);
        Some(a.size.apart_mm(b.size) * 1000)
    }

    fn read(&self, node: Id) -> Option<Seen> {
        let Some((b, carrying)) = self.controller.seen(node) else {
            return self.town.read_link(node);
        };
        let mut fields = self.fields.get(&node).cloned().unwrap_or_default();
        if let Some(l) = carrying {
            fields.insert(F_CROSSING, l.to_value());
        }
        if self.settled.contains(&node) {
            fields.insert(F_SETTLED, Value::Uint(1));
        }
        Some(Seen {
            id: node,
            kind: self.kind.clone(),
            parent: Some(node_of(b)),
            position: b.pose.position,
            fields,
        })
    }

    /// As [`Here::read`] shows it, without copying the body's other fields: each walker reads the waiting mark of
    /// every body near it each tick.
    fn field(&self, node: Id, field: u64) -> Option<Option<Value>> {
        let Some((_, carrying)) = self.controller.seen(node) else {
            return self
                .town
                .read_link(node)
                .map(|mut s| s.fields.remove(&field));
        };
        Some(match carrying {
            Some(l) if field == F_CROSSING => Some(l.to_value()),
            _ if field == F_SETTLED && self.settled.contains(&node) => Some(Value::Uint(1)),
            _ => self.fields.get(&node).and_then(|f| f.get(&field)).cloned(),
        })
    }

    fn position(&self, node: Id) -> Option<Vec3> {
        match self.controller.seen(node) {
            Some((b, _)) => Some(b.pose.position),
            None => self.town.read_link(node).map(|s| s.position),
        }
    }
}

/// The other bodies not carried across a link, on `body`'s node within `radius` of it (x and z), in id order, as
/// the controller's index holds them: where the mover left them at the end of the last tick (N16). Then the points of
/// each load being carried over that node within `radius` ([`Carried`]), unless `body` carries it, in load order.
fn near(
    controller: &Controller,
    carried: &[Carried],
    body: Id,
    radius: i64,
    across: &Across,
) -> Vec<Near> {
    let Some(me) = controller.body(body) else {
        return Vec::new();
    };
    let (node, p) = crate::index::place_of(me);
    let mut out = near_bodies(controller, body, node, p, radius);
    // #6719: and the bodies on the other walked surfaces within `radius` (a room and the ground outside its door,
    // two floors' frames), brought into this body's frame, so neither walks into the other unseen across the edge
    let mut others = across.bodies(controller, body, node, me.pose.position, radius);
    others.extend(across.crossing(controller, body, node, me.pose.position, radius));
    if !others.is_empty() {
        out.extend(others);
        out.sort_by_key(|n| n.id);
    }
    let r = i128::from(radius).pow(2);
    for c in carried {
        if c.node != node || c.carriers.contains(&body) {
            continue;
        }
        // The point samples flatten the material to foot level. A walker with
        // real clearance below or above it still sees the carriers themselves.
        if let Some((_, [low, high])) = c.outline {
            let feet = me.pose.position.y;
            if high <= feet || low >= feet + me.height_mm * 1000 {
                continue;
            }
        }
        for q in &c.points {
            if i128::from(q.x - p[0]).pow(2) + i128::from(q.z - p[1]).pow(2) <= r {
                out.push(Near {
                    id: c.load,
                    position: *q,
                    velocity: c.velocity,
                });
            }
        }
    }
    out
}

/// What [`near`] reads to see the bodies on other nodes (#6719): the tree, whose places carry a point between two
/// nodes' frames, and the walked surfaces (the open ground and each floor), the only nodes looked across.
pub struct Across<'a> {
    pub tree: &'a Tree,
    pub surfaces: &'a BTreeMap<Id, crate::mover::Surface>,
}

impl Across<'_> {
    /// The bodies being carried across a link within `radius` (x and z) of `at` on `node`, each with its position and
    /// velocity brought from the frame it crosses in to `node`'s, in id order (#6719): two crossing one link from its
    /// two ends, or one crossing and one at an end, see each other though each is in its own end's frame. None when
    /// `node` is not a walked surface.
    fn crossing(
        &self,
        controller: &Controller,
        body: Id,
        node: Id,
        at: Vec3,
        radius: i64,
    ) -> Vec<Near> {
        if !self.surfaces.contains_key(&node) {
            return Vec::new();
        }
        let mut here = None;
        let r = i128::from(radius).pow(2);
        let mut out = Vec::new();
        for b in controller.crossers().filter(|b| b.id != body) {
            let on = b.pose.frame.node;
            let (position, velocity) = if on == node {
                (b.pose.position, b.linear)
            } else {
                // a node with no frame (under one moving) sees no crosser from another node, and still its own
                let Some((o, q)) = *here.get_or_insert_with(|| self.frame(node)) else {
                    continue;
                };
                let Some((oo, qq)) = self.frame(on) else {
                    continue;
                };
                let position = qq
                    .rotate(b.pose.position)
                    .ok()
                    .and_then(|v| oo.plus(v).ok())
                    .and_then(|t| t.minus(o).ok())
                    .and_then(|d| q.unrotate(d).ok());
                let velocity = qq.rotate(b.linear).ok().and_then(|v| q.unrotate(v).ok());
                let (Some(p), Some(v)) = (position, velocity) else {
                    continue;
                };
                (p, v)
            };
            if i128::from(position.x - at.x).pow(2) + i128::from(position.z - at.z).pow(2) <= r {
                out.push(Near {
                    id: b.id,
                    position,
                    velocity,
                });
            }
        }
        out
    }

    /// Node `node`'s frame in the tree's topmost frame: where its origin is, and the turn from its axes.
    fn frame(&self, node: Id) -> Option<(Vec3, Quat)> {
        let (mut on, mut origin, mut turn) = (node, Vec3::ZERO, Quat::IDENTITY);
        for _ in 0..64 {
            let n = self.tree.node(self.tree.handle(on)?)?;
            let Some(parent) = n.parent() else {
                return Some((origin, turn));
            };
            // a node under a parent with no place (one moving) has no frame to carry a point by
            let place = n.place()?;
            origin = place
                .position
                .plus(place.orientation.rotate(origin).ok()?)
                .ok()?;
            turn = place.orientation.then(turn).ok()?;
            on = parent;
        }
        None
    }

    /// The bodies on the walked surfaces other than `node` within `radius` (x and z) of `at` on `node`, each with its
    /// position and velocity in `node`'s frame (its velocity turned only: the surfaces are taken as still), in id
    /// order of their nodes, then of bodies. None when `node` is not a walked surface (a seat, a bed, a body being
    /// carried): only a walker on a surface looks across.
    fn bodies(
        &self,
        controller: &Controller,
        body: Id,
        node: Id,
        at: Vec3,
        radius: i64,
    ) -> Vec<Near> {
        let index = controller.near();
        if !self.surfaces.contains_key(&node) || index.peopled().all(|n| n == node) {
            return Vec::new();
        }
        let Some((o, q)) = self.frame(node) else {
            return Vec::new();
        };
        let Some(top) = q.rotate(at).ok().and_then(|r| o.plus(r).ok()) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for n in index.peopled() {
            if n == node || !self.surfaces.contains_key(&n) {
                continue;
            }
            let Some((on, qn)) = self.frame(n) else {
                continue;
            };
            let Some(here) = top.minus(on).ok().and_then(|d| qn.unrotate(d).ok()) else {
                continue;
            };
            for (id, _) in index.bodies_within(n, [here.x, here.z], radius) {
                let Some(b) = controller.body(id).filter(|_| id != body) else {
                    continue;
                };
                // its point and velocity carried up from its node's frame and down into this one
                let position = qn
                    .rotate(near_point(controller, b))
                    .ok()
                    .and_then(|r| on.plus(r).ok())
                    .and_then(|t| t.minus(o).ok())
                    .and_then(|d| q.unrotate(d).ok());
                let velocity = qn.rotate(b.linear).ok().and_then(|v| q.unrotate(v).ok());
                if let (Some(position), Some(velocity)) = (position, velocity) {
                    out.push(Near {
                        id,
                        position,
                        velocity,
                    });
                }
            }
        }
        out
    }
}

/// Where body `b` is among the near, in the frame of the node the index holds it on: where it stands, or, held in a
/// slot (seated), its place's point on the floor the index holds it at (#6995), at its own height. A seated body's
/// position is in its slot's frame; read in the floor's it would put it at that frame's origin (#6185, #7406).
fn near_point(controller: &Controller, b: &Moved) -> Vec3 {
    match (b.pose.support, controller.near().body(b.id)) {
        (replica::pose::Support::Slot, Some((_, at))) => Vec3::new(at[0], b.pose.position.y, at[1]),
        _ => b.pose.position,
    }
}

/// The other bodies not carried across a link on `node` within `radius` of `p`, in id order.
pub(crate) fn near_bodies(
    controller: &Controller,
    body: Id,
    node: Id,
    p: [i64; 2],
    radius: i64,
) -> Vec<Near> {
    let found = controller.near().bodies_within(node, p, radius);
    // Sized once: in a crowd each walker has many near it, every tick.
    let mut out = Vec::with_capacity(found.len());
    for (id, _) in found {
        if id == body {
            continue;
        }
        if let Some(b) = controller.body(id) {
            // A body held in a slot (seated) is near where the index holds it, its place's point on the floor, not
            // at its slot frame's origin read in the walker's (#6185): [`near_point`], as walkers across a frame see it.
            out.push(Near {
                id: b.id,
                position: near_point(controller, b),
                velocity: b.linear,
            });
        }
    }
    out
}

impl Runner {
    /// No bodies yet; ticks of `tick` µs.
    pub fn new(tick: Micros) -> Runner {
        Runner {
            controller: Controller::new(),
            fields: BTreeMap::new(),
            runs: Vec::new(),
            staying: BTreeSet::new(),
            in_place: BTreeSet::new(),
            tick,
            now: 0,
            ended: BTreeMap::new(),
            asks: BTreeMap::new(),
            granted: BTreeMap::new(),
            overflow: BTreeSet::new(),
            left_spot: BTreeSet::new(),
            route_metrics: BTreeMap::new(),
            refused: Vec::new(),
            said: Vec::new(),
            off_ground: BTreeSet::new(),
            stood: BTreeMap::new(),
            grounded: None,
            routes: BTreeMap::new(),
            seed: 1,
            minter: Minter::new(Scope([0x9b; 16])),
            units: Units::new(),
            threads: 1,
            chunk: CHUNK,
            out_places: BTreeMap::new(),
            out_lines: BTreeMap::new(),
            carried: Vec::new(),
            crews: BTreeSet::new(),
            holders: BTreeSet::new(),
            activity_memberships: BTreeMap::new(),
            held_pairs: BTreeSet::new(),
            place_partners: BTreeMap::new(),
            places_of: BTreeMap::new(),
        }
    }

    /// Adds a body of `family`, standing as the mover placed it, with no skill.
    pub fn add_body(&mut self, family: Family, body: Moved) -> Result<(), Refusal> {
        self.controller.add(family, body)
    }

    /// Forgets the routes given to a body taken out of the controller (a retirement, K10 #2673); the controller's
    /// spatial index drops it as it is taken out.
    pub fn forget(&mut self, body: Id) {
        self.routes.remove(&body);
        self.route_metrics.remove(&body);
    }

    /// Adds a body of `family`, standing as the mover placed it, and runs `skill` on it.
    pub fn add(
        &mut self,
        family: Family,
        body: Moved,
        skill: Box<dyn Skill>,
    ) -> Result<(), Refusal> {
        let who = body.id;
        self.add_body(family, body)?;
        self.start(who, skill)
    }

    /// Runs `skill` on `body`, under a new driver claiming what the skill's shape claims. The marks a run before it
    /// left on the body go (#3168): a route the world gave it (`F_ROUTE`; a new walk would take it for its own and
    /// walk the old route's legs from wherever it stands now), its waiting mark, the shoulder turn and a last walk's
    /// end short of its goal (`F_SHORT`, A2-4).
    pub fn start(&mut self, body: Id, skill: Box<dyn Skill>) -> Result<(), Refusal> {
        let driver = self.controller.claim(body, &skill.shape())?;
        self.clear_marks(body);
        self.ended.remove(&body);
        self.asks.remove(&body);
        self.granted.remove(&body);
        self.overflow.remove(&body);
        self.route_metrics.remove(&body);
        self.runs.push(Run {
            body,
            driver,
            skill,
        });
        Ok(())
    }

    /// Runs `skill` on `body`, sent to `target` for the order `order` (N9): it asks a standing spot near the point,
    /// and once one is granted the world gives it the route there ([`Runner::route`]), or ends it by the refusal's
    /// name. An ask it made before is left.
    pub fn send(
        &mut self,
        body: Id,
        skill: Box<dyn Skill>,
        target: Target,
        order: Id,
    ) -> Result<(), Refusal> {
        if let Some(k) = self.runs.iter().position(|r| r.body == body) {
            let r = self.runs.remove(k);
            let _ = self.controller.release(body, r.driver);
        }
        self.start(body, skill)?;
        self.asks.insert(body, (target, order));
        self.granted.remove(&body);
        self.overflow.remove(&body);
        self.route_metrics.remove(&body);
        Ok(())
    }

    /// The world gives `body`'s walk a route (`F_ROUTE`), walked from its first leg.
    pub fn route(&mut self, body: Id, legs: &[Leg]) {
        let n = self.routes.entry(body).or_default();
        *n += 1;
        let v = route_value(*n, legs);
        self.fields.entry(body).or_default().insert(F_ROUTE, v);
    }

    /// Metrics from the existing plan for this exact active order. A late plan or a previous run never supplies a
    /// new act's deadline; no route or geometry search is performed by this accessor.
    pub fn route_metrics(&self, body: Id, order: Id) -> Option<crate::walk::town::RouteMetrics> {
        let (current, metrics) = self.route_metrics.get(&body)?;
        (*current == order
            && self.asks.get(&body).is_some_and(|(_, o)| *o == order)
            && self.running(body))
        .then_some(*metrics)
    }

    /// A body whose walk has ended and that is now held in a place (a seat, a bed) has left the standing spot that walk
    /// was granted (#7640): it is not settled on it again, seated or risen, until a new spot is granted. Its spot is
    /// kept as the spot tables hold it. Else, risen from that place, it would count as settled on a spot it no longer
    /// stands on, and a walk to its own spot nearby would keep no room from it at rest (`skills::route`'s room at rest
    /// leaves out a body settled on its spot), ending done inside that room.
    fn leave_spots_for_places(&mut self) {
        let (granted, left) = (&self.granted, &mut self.left_spot);
        left.retain(|b| granted.contains_key(b));
        for b in granted.keys() {
            if self
                .controller
                .body(*b)
                .is_some_and(|m| matches!(m.pose.support, replica::pose::Support::Slot))
            {
                left.insert(*b);
            }
        }
    }

    /// Whether `body` stands on the standing spot it was granted: its walk there arrived, and it still holds it.
    pub fn settled(&self, body: Id) -> bool {
        self.granted.contains_key(&body)
            && !self.left_spot.contains(&body)
            && matches!(self.ended.get(&body), Some((_, Progress::Done)))
    }

    /// Whether a skill runs on `body`.
    pub fn running(&self, body: Id) -> bool {
        self.runs.iter().any(|r| r.body == body)
    }

    /// The bodies a skill runs on: [`Runner::running`] for many bodies at once, without a scan of the runs each.
    pub fn running_bodies(&self) -> BTreeSet<Id> {
        self.runs.iter().map(|r| r.body).collect()
    }

    /// The bodies of a class other than standard, as the spot tables and the planner size them.
    fn classes(&self) -> BTreeMap<Id, replica::kinds::sizes::Size> {
        self.controller
            .ids()
            .filter_map(|id| {
                let size = self.controller.build(id)?.size;
                (size != replica::kinds::sizes::Size::Standard).then_some((id, size))
            })
            .collect()
    }

    /// Every body's mark as it stands now, for the turns and the spot tables. Read on the runner's threads (N17b):
    /// each mark reads one body alone.
    fn marks(&self) -> Vec<Mark> {
        let (controller, fields, staying, asks, granted, crews, places_of, memberships) = (
            &self.controller,
            &self.fields,
            &self.staying,
            &self.asks,
            &self.granted,
            &self.crews,
            &self.places_of,
            &self.activity_memberships,
        );
        // The things and activities whose places live walks go to (#6950): a body that asks for no place and belongs
        // to one of them stands among its co-members' places.
        let walked_to: BTreeSet<Id> = asks
            .values()
            .filter_map(|(_, order)| places_of.get(order))
            .copied()
            .collect();
        let partners = &self.place_partners;
        let bodies: Vec<&Moved> = controller.bodies().collect();
        let running = self.running_bodies();
        crate::par::map(&bodies, self.threads, CHUNK * 4, |b| {
            // An ask stands while its order lasts and the body is not held (walked out by the world), and only while its
            // walk runs or holds its granted place (#5760): a body at rest whose place a change of the ground took away
            // walks nowhere, so a place granted it afresh would keep others off a spot it never stands on. It keeps its
            // room where it stands, as any body at rest does.
            let spot = asks
                .get(&b.id)
                .filter(|_| !fields.get(&b.id).is_some_and(|f| f.contains_key(&F_HELD)))
                .filter(|_| running.contains(&b.id) || granted.contains_key(&b.id))
                .copied();
            // Asking for no place, a member of an activity whose places others walk to now (the first such in id
            // order): its co-members' places keep no room from where it stands (#6950).
            let place_of = asks
                .get(&b.id)
                .and_then(|(_, order)| places_of.get(order))
                .or_else(|| {
                    memberships
                        .get(&b.id)
                        .filter(|_| spot.is_none())
                        .and_then(|of| of.iter().find(|a| walked_to.contains(a)))
                })
                .copied();
            Mark {
                who: b.id,
                node: node_of(b),
                at: b.pose.position,
                waiting: waiting(fields.get(&b.id)),
                crossing: controller.carrying(b.id),
                carried: controller.carried(b.id),
                staying: staying.contains(&b.id),
                spot,
                // Held off the ground or moved by a skill, it is not at rest.
                rests: !running.contains(&b.id)
                    && !fields.get(&b.id).is_some_and(|f| f.contains_key(&F_HELD)),
                crew: crews.contains(&b.id),
                holds: crews.contains(&b.id)
                    && !running.contains(&b.id)
                    && controller
                        .claims(b.id)
                        .is_some_and(|k| !k.running().is_empty()),
                place_of,
                place_partner: partners.get(&b.id).copied(),
            }
        })
    }

    /// Whether a running walk on `who` still waits for its place: none granted, and not carried by the world's own rule
    /// (a rise's step off its seat, a climb out), from where no walk can start until it has landed.
    fn waits_for_place(&self, who: Id) -> bool {
        let world_carried = self.controller.carried(who) && self.controller.carrying(who).is_none();
        !(self.granted.contains_key(&who) || world_carried || self.controller.returning(who))
    }

    /// The place questions of walks sent in this tick, asked now rather than with the next tick's wants (#4974): for
    /// each of `walks` (body and order) still running and waiting for its place, the body as it stands and its target,
    /// with every body's mark for the spot tables at the next tick's end, as the next tick would ask them. The planner
    /// answers them while the clock finishes this tick, so the next tick reads the place and legs, and the walk is
    /// planned (and its act answered, W11) a tick after it starts, not two. Each is counted out in batch `next`, the
    /// batch these wants go in (S8): the next tick asks it again only once that batch has been taken without its
    /// answer. Empty (no marks) when none waits.
    pub fn ask_places(&mut self, walks: &[(Id, Id)], next: u64) -> Wants {
        let mut wants = Wants::default();
        for &(who, order) in walks {
            let Some(&(target, o)) = self.asks.get(&who) else {
                continue;
            };
            // Asked once (S8): an order already out was asked for in this tick.
            if o != order
                || !self.running(who)
                || !self.waits_for_place(who)
                || self
                    .out_places
                    .get(&who)
                    .is_some_and(|&(out, _)| out == order)
            {
                continue;
            }
            let Some(body) = self.controller.body(who).copied() else {
                continue;
            };
            self.out_places.insert(who, (order, next));
            wants.places.push((body, target, order));
        }
        if !wants.places.is_empty() {
            wants.classes = self.classes();
            wants.at = self.now + self.tick;
            wants.marks = Some(self.marks());
        }
        wants
    }

    /// The world ends `body`'s run by `name` (N10's last rung): its driver ends, and its walk's marks go.
    pub fn end(&mut self, body: Id, name: Name) {
        let Some(k) = self.runs.iter().position(|r| r.body == body) else {
            return;
        };
        let r = self.runs.remove(k);
        let _ = self.controller.release(body, r.driver);
        if let Some(f) = self.fields.get_mut(&body) {
            f.remove(&F_WAITING);
            f.remove(&F_GIVES_WAY);
            f.remove(&F_SHOULDER);
        }
        self.asks.remove(&body);
        self.granted.remove(&body);
        self.overflow.remove(&body);
        self.route_metrics.remove(&body);
        self.ended.insert(body, (self.now, Progress::Failed(name)));
    }

    /// The world ends `body`'s order: its run, if any, and its ask (N9: the spot is released at the next tick).
    pub fn end_order(&mut self, body: Id) {
        if let Some(k) = self.runs.iter().position(|r| r.body == body) {
            let r = self.runs.remove(k);
            let _ = self.controller.release(body, r.driver);
        }
        self.gives_way_no_more(body);
        self.asks.remove(&body);
        self.granted.remove(&body);
        self.overflow.remove(&body);
        self.route_metrics.remove(&body);
    }

    /// A body whose run is over gives way to nobody: its mark goes (`F_GIVES_WAY`, #6775).
    fn gives_way_no_more(&mut self, body: Id) {
        if let Some(f) = self.fields.get_mut(&body) {
            f.remove(&F_GIVES_WAY);
        }
    }

    /// `body` stays where it is by its own order: its run, if any, ends unrecorded.
    pub fn stay(&mut self, body: Id) {
        if let Some(k) = self.runs.iter().position(|r| r.body == body) {
            let r = self.runs.remove(k);
            let _ = self.controller.release(body, r.driver);
        }
        self.gives_way_no_more(body);
        self.route_metrics.remove(&body);
        self.staying.insert(body);
    }

    /// The marks a run before it left on `body` go (#3168), when a new walk starts on it: a route the world gave it
    /// (`F_ROUTE`; a new walk would take it for its own and walk the old route's legs from wherever it stands now), its
    /// waiting mark, the body it gave way to, the shoulder turn and a last walk's end short of its goal (`F_SHORT`,
    /// A2-4).
    fn clear_marks(&mut self, body: Id) {
        if let Some(f) = self.fields.get_mut(&body) {
            f.remove(&F_ROUTE);
            f.remove(&F_WAITING);
            f.remove(&F_GIVES_WAY);
            f.remove(&F_SHOULDER);
            f.remove(&F_SHORT);
        }
    }

    /// Each walk's own entries set its body's fields (its marks: waiting for a link, giving way, ended short).
    fn set_marks(&mut self, emits: &[Emit]) {
        for e in emits {
            for c in &e.changes {
                if let Change::Set {
                    node, field, to, ..
                } = c
                {
                    self.fields
                        .entry(*node)
                        .or_default()
                        .insert(*field, to.clone());
                }
            }
        }
    }

    /// The marks of the walks the forms step (a form's `walk_to`, #7273), set on their bodies as a body's own walk's
    /// are, in the order the forms made them: a walk begun clears what a run before it left ([`Runner::start`]'s
    /// rule), its own entries set its body's fields (the tick's end), and a walk over waits for no link and gives way
    /// to nobody ([`Runner::end`]'s rule). So the turns, the spot tables and every other walk read a form's walker's
    /// marks as they read any walker's.
    pub fn form_walk_marks(&mut self, marks: Vec<WalkMarks>) {
        for m in marks {
            match m {
                WalkMarks::Began(body) => self.clear_marks(body),
                WalkMarks::Set(e) => self.set_marks(std::slice::from_ref(&e)),
                // A body's own walk that took over from the form's keeps the marks it set.
                WalkMarks::Over(body) if self.running(body) => {}
                WalkMarks::Over(body) => {
                    if let Some(f) = self.fields.get_mut(&body) {
                        f.remove(&F_WAITING);
                        f.remove(&F_GIVES_WAY);
                    }
                }
            }
        }
    }

    /// The bodies a crossing is carried past where it lands ([`carry_past`]): those waiting at a narrow place, in its
    /// queue (N8), whoever's walk marked them, and those staying by their own order (N10).
    pub fn queued(&self) -> BTreeSet<Id> {
        let mut queued: BTreeSet<Id> = self
            .fields
            .iter()
            .filter(|(_, f)| waiting(Some(f)).is_some())
            .map(|(id, _)| *id)
            .collect();
        queued.extend(&self.staying);
        queued
    }

    /// The marks a walker reads on `body` (#7273), as [`Here`]'s read shows them to a body's own walk: the marks its
    /// walk set ([`WALK_MARKS`]) and [`F_SETTLED`] while it stands on its granted spot. The world's marks for the
    /// runner's own walk of that body ([`F_ROUTE`], [`F_HELD`], [`F_SHOULDER`]) are not among them: they speak to that
    /// walk alone.
    pub fn marks_of(&self, body: Id) -> BTreeMap<u64, Value> {
        let mut out: BTreeMap<u64, Value> = self
            .fields
            .get(&body)
            .map(|f| {
                WALK_MARKS
                    .iter()
                    .filter_map(|k| Some((*k, f.get(k)?.clone())))
                    .collect()
            })
            .unwrap_or_default();
        if self.settled(body) {
            out.insert(F_SETTLED, Value::Uint(1));
        }
        out
    }

    /// The other bodies not carried across a link within `radius` of `body` (x and z), on its node and on the walked
    /// surfaces beside it (#6719, in its frame), in id order, as they stood at the end of the last tick.
    pub fn near(&self, body: Id, radius: i64, town: &Town) -> Vec<Near> {
        near(
            &self.controller,
            &self.carried,
            body,
            radius,
            &town.across(),
        )
    }

    /// The loads being carried now, as the world sampled them at the end of the last tick ([`Carried`]): what the
    /// next tick's walkers keep apart from, besides each other.
    pub fn carrying(&mut self, carried: Vec<Carried>) {
        self.carried = carried;
    }

    /// The bodies in a crew now (#5605): a place one of them holds keeps no rest room from another target's places.
    pub fn crews(&mut self, bodies: BTreeSet<Id>) {
        self.crews = bodies;
    }

    /// The bodies holding something now, as the world's contacts say (#7756): each is never stepped aside, whether or
    /// not a claim of its runs (a crew restored after a restart without its claims still holds its part).
    pub fn holders(&mut self, bodies: BTreeSet<Id>) {
        self.holders = bodies;
    }

    /// Whether the world's contacts last said `body` holds something ([`Runner::holders`]).
    pub fn holding(&self, body: Id) -> bool {
        self.holders.contains(&body)
    }

    /// Replace live memberships, retaining every activity a body belongs to. The walk-map tree can predate a
    /// join or leave; only a shared current activity exempts a pair from follower clearance.
    pub fn activity_memberships(&mut self, memberships: BTreeMap<Id, BTreeSet<Id>>) {
        self.activity_memberships = memberships;
    }

    /// Keep the activity's own spacing only for its current place walk and move target.
    pub fn place_partners(&mut self, partners: impl IntoIterator<Item = (Id, Id, Id)>) {
        self.place_partners = partners
            .into_iter()
            .filter(|&(activity, body, _)| self.thing_of(body) == Some(activity))
            .map(|(_, body, partner)| (body, partner))
            .collect();
    }

    /// The pairs of bodies that hold each other now, in either order.
    pub fn holding_each_other(&mut self, pairs: impl IntoIterator<Item = (Id, Id)>) {
        self.held_pairs = pairs
            .into_iter()
            .map(|(a, b)| (a.min(b), a.max(b)))
            .collect();
    }

    /// Whether bodies `a` and `b` share one claim now, as the world last said: they hold each other
    /// ([`Runner::holding_each_other`]) or carry the same load ([`Runner::carrying`]). Being members of one activity
    /// is not enough: a build's holder and its carrier hold different things.
    pub fn shares_claim(&self, a: Id, b: Id) -> bool {
        self.held_pairs.contains(&(a.min(b), a.max(b)))
            || self
                .carried
                .iter()
                .any(|l| l.carriers.contains(&a) && l.carriers.contains(&b))
    }

    /// Guard standing Follow orders before their inputs are handed on and logged. These skills belong to
    /// `Orders`, not `Runner::runs`, but use the same live memberships and physical mover checks.
    pub fn guard_order_inputs(
        &mut self,
        town: &mut Town,
        followers: &BTreeSet<Id>,
        staged: &mut Staged,
    ) -> Vec<(Id, Refusal)> {
        town.guard_followers_by(
            &self.controller,
            followers,
            &mut staged.controls,
            self.tick,
            &|id, other| {
                if !self.carried.iter().any(|load| load.carriers.contains(&id)) {
                    return Town::follow_room(&self.activity_memberships, id, other);
                }
                // A common build or activity gives no permission to touch another worker.
                if self.shares_claim(id, other) {
                    return None;
                }
                let a = self.controller.build(id)?.size;
                let b = self.controller.build(other)?.size;
                Some(a.apart_mm(b) * 1000 + skills::route::SLACK)
            },
        )
    }

    /// Whether `body` is in a crew now, as the world last said ([`Runner::crews`]).
    pub fn in_crew(&self, body: Id) -> bool {
        self.crews.contains(&body)
    }

    /// Whether `body` takes part in anything with other bodies now, as the world last said: a member of a live
    /// activity ([`Runner::activity_memberships`]), in a crew ([`Runner::crews`]), holding another body
    /// ([`Runner::holding_each_other`]) or carrying a load ([`Runner::carrying`]).
    pub fn takes_part(&self, body: Id) -> bool {
        self.in_crew(body)
            || self
                .activity_memberships
                .get(&body)
                .is_some_and(|a| !a.is_empty())
            || self.held_pairs.iter().any(|&(a, b)| a == body || b == body)
            || self.carried.iter().any(|l| l.carriers.contains(&body))
    }

    /// The thing whose place `body`'s walk goes to, while its ask lasts ([`Runner::places_of`]).
    pub fn thing_of(&self, body: Id) -> Option<Id> {
        let (_, order) = self.asks.get(&body)?;
        self.places_of.get(order).copied()
    }

    /// The walks just started that are to a place of a thing, each `(order, thing)` (#5605): two places of one thing
    /// keep no rest room from each other. Orders whose ask has ended are dropped here.
    pub fn places_of(&mut self, started: impl IntoIterator<Item = (Id, Id)>) {
        let live: BTreeSet<Id> = self.asks.values().map(|(_, order)| *order).collect();
        self.places_of.retain(|order, _| live.contains(order));
        self.places_of.extend(started);
    }

    /// The paired edit already rebound these exact bodies off-clock; ordinary reground remains for other callers.
    pub fn prepared_ground(
        &mut self,
        bodies: &[(crate::controller::BuildBasis, Moved)],
        town: &Town,
    ) {
        for (before, _) in bodies {
            let node = before.moved.pose.frame.node;
            self.stood
                .insert(before.moved.id, (node, town.versions.of(node)));
        }
    }

    /// Changed ground (G3), at the start of a tick (once a tick): each body not carried whose node's ground version
    /// moved since it last stood (or that stood off the ground) is found again on that ground where it stands
    /// ([`Town::relocate`]), or marked off the ground and held. Nothing while no ground has changed.
    pub fn reground(&mut self, town: &Town) {
        if town.versions.is_empty() || self.grounded == Some(self.now) {
            return;
        }
        self.grounded = Some(self.now);
        let ids: Vec<Id> = self.controller.bodies().map(|b| b.id).collect();
        for who in ids {
            let Some(b) = self.controller.body(who).copied() else {
                continue;
            };
            let n = node_of(&b);
            let now = (n, town.versions.of(n));
            let off = self.off_ground.contains(&who);
            if self.controller.carried(who) || (self.stood.get(&who) == Some(&now) && !off) {
                continue;
            }
            match town.relocate(&b) {
                Ok(placed) if self.controller.regrounded(who, Some(placed)).is_ok() => {
                    if self.off_ground.remove(&who)
                        && let Some(f) = self.fields.get_mut(&who)
                    {
                        f.remove(&F_HELD);
                    }
                }
                _ => {
                    let _ = self.controller.regrounded(who, None);
                    if !off && self.running(who) {
                        self.fields
                            .entry(who)
                            .or_default()
                            .insert(F_HELD, Value::Uint(1));
                    }
                    self.off_ground.insert(who);
                }
            }
            self.stood.insert(who, now);
        }
    }

    /// One tick over `town`: the marks read for the turns, every skill stepped against the bodies as they stood at
    /// the tick's start, inputs and crossings handed on, the skills' entries set on their bodies, and the controller
    /// stepped.
    ///
    /// A refusal of one body mid-tick (its input, its crossing's track, the carry or its landing, its step on the
    /// surface) is that body's fault alone (#3275): it is kept in [`Runner::refused`], and the body's run ends by the
    /// refusal's name ([`Runner::end`]), so it does not ask again into the same refusal; every other body's tick is
    /// as it would be without it, and the tick returns `Ok`. A refusal of the world's own (the turns' or the spot
    /// tables' write) does not stop the tick either: the tick goes on to its end and returns it.
    pub fn tick(&mut self, town: &mut Town) -> Result<(), Refusal> {
        self.run(town, None).1
    }

    /// One tick over `town` with a planner (K18b, #3175): as [`Runner::tick`], but the clock runs no route search.
    /// The spot tables, a granted walk's legs and each walker's line come from `planned`, the planner's answers to
    /// the last tick's [`Wants`]; this tick's wants are returned, for the planner to answer before the next. A walk
    /// gets its place and legs a tick after it asks, and stands a tick at the start of each leg whose straight way
    /// is not clear, while its line is found.
    pub fn tick_planned(
        &mut self,
        town: &mut Town,
        planned: &Planned,
    ) -> (Wants, Result<(), Refusal>) {
        self.tick_planned_jointly(town, planned, &mut crate::controller::Alone)
    }

    /// [`Runner::tick_planned`] with `joint`'s crews (#6300): the controller's step of this tick keeps each crew's
    /// bodies' steps together or not at all ([`Controller::step_jointly`]).
    pub fn tick_planned_jointly(
        &mut self,
        town: &mut Town,
        planned: &Planned,
        joint: &mut dyn crate::controller::Joint,
    ) -> (Wants, Result<(), Refusal>) {
        self.run_jointly(town, Some(planned), joint)
    }

    fn run(&mut self, town: &mut Town, planned: Option<&Planned>) -> (Wants, Result<(), Refusal>) {
        self.run_jointly(town, planned, &mut crate::controller::Alone)
    }

    fn run_jointly(
        &mut self,
        town: &mut Town,
        planned: Option<&Planned>,
        joint: &mut dyn crate::controller::Joint,
    ) -> (Wants, Result<(), Refusal>) {
        let mut wants = Wants::default();
        // The carries that landed by HOLD_MAX in the last tick were the ladder's to step out after it (#6263): a
        // runner with no ladder keeps none.
        self.controller.landed_by_bound();
        let r = self.run_in(town, planned, &mut wants, joint);
        (wants, r)
    }

    fn run_in(
        &mut self,
        town: &mut Town,
        planned: Option<&Planned>,
        wants: &mut Wants,
        joint: &mut dyn crate::controller::Joint,
    ) -> Result<(), Refusal> {
        town.body_classes = self.classes();
        town.water.grounds = self.controller.grounds();
        wants.classes.clone_from(&town.body_classes);
        self.reground(town);
        self.leave_spots_for_places();
        let at = self.now + self.tick;
        let marks = self.marks();
        // The world's own refusals: the tick goes on, and the first is returned at its end. With a planner the spot
        // tables are its own (K18b).
        let world = town.turns(&marks, at).err();
        let world = match planned {
            None => world.or(town.spots(&marks, at).err()),
            Some(_) => world,
        };
        // A place a change of the ground took away: its grant is let go, and the walk is planned again from the place
        // it is granted now (A2-5).
        let revoked = match planned {
            None => town.revoked(),
            Some(p) => p.revoked.clone(),
        };
        for who in revoked {
            self.granted.remove(&who);
            self.overflow.remove(&who);
        }
        // A walk sent to a point gets its route once its place is granted; a refusal ends it by name. A body the world
        // carries by its own rule (a rise's step off its seat, a climb out) is asked for once it has landed: until then
        // it stands nowhere a walk can start from.
        let running = self.running_bodies();
        let waiting: Vec<(Id, Target, Id)> = self
            .asks
            .iter()
            .filter(|(who, _)| running.contains(*who) && self.waits_for_place(**who))
            .map(|(who, (t, o))| (*who, *t, *o))
            .collect();
        // Requests out at the planner are kept only while their walk waits on the same order, or the walker's
        // request is still out; without the batches' count none is kept (S8).
        let batches = planned.and_then(|p| p.batches);
        match batches {
            Some(b) => {
                let (asks, granted) = (&self.asks, &self.granted);
                self.out_places.retain(|who, (o, _)| {
                    !granted.contains_key(who) && asks.get(who).is_some_and(|(_, order)| order == o)
                });
                self.out_lines.retain(|_, (_, sent)| b.out(*sent));
            }
            None => {
                self.out_places.clear();
                self.out_lines.clear();
            }
        }
        for (who, target, order) in waiting {
            let Some(body) = self.controller.body(who).copied() else {
                continue;
            };
            if let Some(planned) = planned {
                // The planner's answer to the last tick's ask, for this order; else asked again.
                match planned.places.get(&who) {
                    Some((o, Ok((p, legs, metrics)))) if *o == order => {
                        self.route_metrics.insert(who, (order, *metrics));
                        self.granted.insert(who, p.at);
                        self.left_spot.remove(&who);
                        if p.overflow {
                            self.overflow.insert(who);
                        }
                        self.route(who, legs);
                    }
                    Some((o, Err(name))) if *o == order => self.end(who, named(name)),
                    // Asked again only once the batch it went in has been taken without its answer (S8).
                    _ => match planned.batches {
                        Some(b) => {
                            if !self
                                .out_places
                                .get(&who)
                                .is_some_and(|&(o, sent)| o == order && b.out(sent))
                            {
                                self.out_places.insert(who, (order, b.next));
                                wants.places.push((body, target, order));
                            }
                        }
                        None => wants.places.push((body, target, order)),
                    },
                }
                continue;
            }
            match town.spot(who, &target) {
                Some(Ok(p)) => match town.plan_with_metrics(&body, p.node, p.at) {
                    Ok((legs, metrics)) => {
                        self.route_metrics.insert(who, (order, metrics));
                        self.granted.insert(who, p.at);
                        self.left_spot.remove(&who);
                        if p.overflow {
                            self.overflow.insert(who);
                        }
                        self.route(who, &legs);
                    }
                    Err(e) => self.end(who, named(e.name)),
                },
                Some(Err(name)) => self.end(who, named(name)),
                None => {}
            }
        }
        let settled: BTreeSet<Id> = self
            .granted
            .keys()
            .copied()
            .filter(|b| self.settled(*b))
            .collect();
        let drivers: BTreeMap<Id, Driver> = self.runs.iter().map(|r| (r.body, r.driver)).collect();
        // Each skill's step is a unit in K11's wrapper (K18 #3160): one that panics ends its own run by name.
        let mut staged = beside::step(
            town.split(self.threads),
            beside::Reads {
                controller: &self.controller,
                fields: &self.fields,
                settled: &settled,
                place_partners: &self.place_partners,
                now: self.now,
                seed: self.seed,
                planned,
                carried: &self.carried,
            },
            &mut self.minter,
            &mut self.runs,
            self.chunk,
            &mut self.units,
            &mut wants.lines,
        );
        // A walker's line asked again only once the batch it went in has been taken without it (S8): until then it
        // stands, as it does while its first request is out.
        if let Some(b) = batches {
            let out = &mut self.out_lines;
            wants.lines.retain(|(body, to)| {
                if out
                    .get(&body.id)
                    .is_some_and(|(t, sent)| t == to && b.out(*sent))
                {
                    return false;
                }
                out.insert(body.id, (*to, b.next));
                true
            });
        }
        if planned.is_some() {
            wants.at = at;
            wants.marks = Some(marks);
        }
        let followers = self
            .runs
            .iter()
            .filter(|r| r.skill.shape().name.as_str() == skills::orders::FOLLOW)
            .map(|r| r.body)
            .collect();
        let mut refused = town.guard_followers(
            &self.controller,
            &followers,
            &self.activity_memberships,
            &mut staged.controls,
            self.tick,
        );
        joint.steer(&self.controller, &mut staged.controls, at, &|id| {
            self.asks.get(&id).map(|a| a.1)
        });
        refused.extend(hand_on_threads(&staged, &mut self.controller, self.threads));
        // Those waiting at a narrow place stand in its queue; its owner's turns keep its far end clear (N8). A body
        // staying by its own order is passed (N10).
        let queued = self.queued();
        refused.extend(carry_past(&staged, &mut self.controller, town, at, &queued));
        // The tick's end: each skill's own entries set its body's fields.
        self.set_marks(&staged.emits);
        for (who, p) in &staged.ended {
            if let Some(&d) = drivers.get(who) {
                let _ = self.controller.release(*who, d);
            }
            self.route_metrics.remove(who);
            self.gives_way_no_more(*who);
            // A walk that ended short of its granted spot, as near as the crowd allows, never stood on it: the spot is
            // released (its ask goes), and the body is not settled (A2-4). One that arrived on an overflow point round
            // a crowded target keeps it, and ends as near as the crowd allows too (A2-5).
            let overflow = self.overflow.remove(who);
            if matches!(p, Progress::Done) {
                if self
                    .fields
                    .get(who)
                    .is_some_and(|f| f.contains_key(&F_SHORT))
                {
                    self.asks.remove(who);
                    self.granted.remove(who);
                } else if overflow {
                    self.fields
                        .entry(*who)
                        .or_default()
                        .insert(F_SHORT, Value::Uint(1));
                }
            }
            self.ended.insert(*who, (self.now, p.clone()));
        }
        let surfaces = replica::kinds::sizes::Size::ALL.map(|size| town.surfaces_for(size));
        // Wading ground and water, the standard class's only (#3225).
        let wet = [crate::gaits::Ground::Wading, crate::gaits::Ground::Water]
            .map(|g| town.surfaces_on(replica::kinds::sizes::Size::Standard, g));
        let stepped = self.controller.step_in(
            move |_, size, ground| {
                if ground != crate::gaits::Ground::Dry {
                    return wet[usize::from(ground == crate::gaits::Ground::Water)]
                        .filter(|_| size == replica::kinds::sizes::Size::Standard);
                }
                surfaces[match size {
                    replica::kinds::sizes::Size::Small => 0,
                    replica::kinds::sizes::Size::Standard => 1,
                    replica::kinds::sizes::Size::Medium => 2,
                    replica::kinds::sizes::Size::Large => 3,
                    replica::kinds::sizes::Size::Giant => 4,
                }]
            },
            self.tick,
            at,
            self.threads,
            joint,
            Some(&town.tree),
        );
        refused.extend(stepped.refused);
        for (&who, &(_, order)) in &self.asks {
            if !self.granted.contains_key(&who) && self.controller.return_timed_out(who, order) {
                refused.push((
                    who,
                    Refusal {
                        name: "goal-unreachable",
                        detail: "the way back from the crossing is still occupied".into(),
                    },
                ));
            }
        }
        // Read again for whatever plans before the next tick (#3225): a body that landed across a shore stands there.
        town.water.grounds = self.controller.grounds();
        // Each refused body's run ends by its first refusal's name; the others' ticks are done already.
        for (who, r) in &refused {
            if self.running(*who) {
                self.end(*who, named(r.name));
            }
        }
        self.now = at;
        self.refused = refused;
        self.said = stepped.said;
        match world {
            Some(r) => Err(r),
            None => Ok(()),
        }
    }
}
