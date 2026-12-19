//! `part:raise` and `part:lower` (#5067): a crew of two tilts a lying part up about its foot until it stands, held, and
//! lays a standing one down again. The rule is `sim::activity::carry::raise` (the scripted build's `raise.ts`).
//!
//! - **Who does what.** The Soul who asks is the lifter; the other member is the footer. The lifter stands beside the
//!   part's top end (to raise) or beside its base (to lower), the footer beside the base on the other side; each must
//!   reach its hold there or the act is refused `part.grip-out-of-reach`, naming it, before anything is written.
//! - **The commit** is a take's (`Assembly::pivot`): the crew's node is set at the part's foot, turned as the part
//!   is, and the part rides its slot, so nothing moves. The intent is answered then.
//! - **The track.** The world walks the lifter beside the part at `raise::PACE`, over ground checked for its body
//!   before it starts, and the footer the step to its own place beside the base. Each tick the part is raised toward where the lifter has come ([`Raise::node`]), at most
//!   `raise::FOLLOW` and `raise::TURN` a tick: one motion sample of the crew's node, its position the foot (which never moves on the
//!   plan), its turn about the base line. A carrier who no longer reaches its hold turns a raise back: the lifter is
//!   walked back and the part laid down where it lay.
//! - **The end.** Standing, the part is put on the ground at its foot with its crew holding it (their node under it,
//!   `souls:held`): never free. That is a seating's commit, through the walkers' maps; refused there, the raise turns
//!   back. Lying, it is put where it lies and let go, as a carry sets its load down. A part that has not moved for
//!   [`STILL`] ticks goes on by itself, so a track always ends and its crew can leave.
//! - **Words.** `souls:carry-track` with `souls:raise` or `souls:lower` at the start (a raise turned back says
//!   `souls:lower` with why), `souls:raised` or `souls:lowered` at the end; `souls:carry-grips` in the phase
//!   `souls:raise` or `souls:lower`, then `souls:held` or `souls:released`.
//! - **A restart part way.** A raise is not stored. A world started again finds a part riding its crew's slot unturned
//!   at its foot, the node turned off the upright ([`Raise::resume`]), and lowers it from where it is on the same
//!   track, by itself, until it lies; then it is put down and let go. It is never left leaning. A part at its foot
//!   upright (a raise on its last tick) is lowered the same way, toward its own front. A part carried standing (its
//!   crew's node at carrying height, not at the foot) is set down standing, as a carry's is.

use super::Refusal;
use replica::effects::{Actor, Cause};
use replica::encode::Value;
use replica::ids::Id;
use replica::pose::{Quat, Vec3};
use replica::time::Micros;
use replica::tree::Tree;
use replica::world_model::{plain, show};
use sim::activity::carry::Carry;
use sim::activity::carry::grips::{self, HAND_HALF, Hold, Holds};
#[cfg(test)]
use sim::activity::carry::raise::Spec;
use sim::activity::carry::raise::{PACE, Raise};
use sim::controller::{Controller, Track};
use sim::ground::scene::xform_to;
use sim::slots::Slots;

use super::{
    Act, Engine, R, Verb, apart, class_radius, face_holds, hands_free, param_id, param_point,
    refusal, regrip, stands, way_is_ground,
};
use crate::assembly::{Carrier, Ready, Step, out_of_reach};

/// Check both sides before asking either worker to walk or taking the part.
pub(super) fn check_sides(crew: &[(Id, replica::kinds::sizes::Size)]) -> R<()> {
    for &(body, size) in crew {
        if Raise::side_for(size) > sim::activity::carry::GRIP_REACH {
            return Err(refusal(
                "part.grip-out-of-reach",
                format!(
                    "{} cannot reach from beside the post. Next, have another worker take this place.",
                    show(body)
                ),
            ));
        }
    }
    Ok(())
}

/// The grips' phase while a part is raised, and while it is lowered.
pub const RAISE: &str = "souls:raise";
pub const LOWER: &str = "souls:lower";
/// A raise whose end could not be committed for the world's seat wait (FOR-FABLE 15): it stops held where it stands,
/// its crew holding it (`souls:carry-track` in this phase, why [`BUSY_WORD`]); the Soul who asked is refused
/// [`MAP_BUSY`] and may ask again.
pub const RAISE_HELD: &str = "souls:raise-held";
pub const MAP_BUSY: &str = "raise.map-busy";
const BUSY_WORD: &str = "souls:map-busy";
/// How near its end the lifter's walk has to come for the part to finish its turn, µm.
const NEAR: i64 = 60_000;
/// How many ticks a part may stay still on its way before it goes on without its lifter, for good.
const STILL: u32 = 100;
/// How many ticks a commit (the take's, or a part stood up) may be out before the world stops waiting for it: a take
/// is given up, a part stood up is laid down again. A track always ends, so its crew can always leave. The commit is
/// prepared off the clock thread, so the wait is counted from where the clock has got to when it starts (#8305,
/// [`Engine::opened`]): on time, these ticks; in a world catching up, these ticks and the world time it was behind
/// by, so the work has had the same time on the machine's clock either way. See [`Out`].
const WAIT: u32 = 200;
/// A wait for a commit that is out with the checker's thread (#8305), counted a tick at a time.
#[derive(Default)]
struct Out {
    /// For how many ticks in a row the commit has been out.
    ticks: u32,
    /// How far behind its clock the world was at the wait's first tick, µs of world time; none on time.
    owed: Micros,
    /// Once [`WAIT`] ticks have passed: the tick start from which the wait is over, that tick's and what was owed.
    over_at: Option<Micros>,
}

impl Out {
    /// The commit is back, or nothing is out: the next wait starts anew.
    fn clear(&mut self) {
        self.ticks = 0;
    }

    /// One more tick, starting at `now`, with the commit out; whether the wait is over. At the wait's first tick
    /// `clock` is asked where the clock has got to ([`Engine::opened`]): the wait is over after [`WAIT`] ticks, as on
    /// time, and never before a tick that starts that long past where the clock stood then.
    fn tick(&mut self, now: Micros, clock: impl FnOnce() -> Micros) -> bool {
        if self.ticks == 0 {
            self.owed = clock().saturating_sub(now).max(0);
            self.over_at = None;
        }
        self.ticks = self.ticks.saturating_add(1);
        self.ticks > WAIT && now >= *self.over_at.get_or_insert(now.saturating_add(self.owed))
    }
}

/// How near a free slot's place a part's foot must be to be raised into it, µm, and how near its turn, as the
/// thousandths of the cosine between them (15 degrees: 966).
const INTO_NEAR: i64 = 150_000;
const INTO_COS: i128 = 966;
/// µm in a metre.
const M: i64 = 1_000_000;

/// A hand contact pair along a part being raised, either side of `p`, clamped to its ends; all distances in µm.
pub fn contact_pair(p: Vec3, height: i64) -> [Vec3; 2] {
    [
        Vec3::new(p.x, (p.y - HAND_HALF).max(0), p.z),
        Vec3::new(p.x, (p.y + HAND_HALF).min(height), p.z),
    ]
}

/// The last part of a raise (#7757): its holders' hands slide along the part to where a standing part is held, while
/// it stays supported; it is held only once they are there.
pub(super) struct Finishing {
    from: Holds,
    start: Option<Micros>,
    /// The contacts it last wrote on its crew's node: while the node has others, it is not its own any more.
    last: Holds,
    /// For how many ticks in a row a holder has been out of reach of the next contacts.
    stalled: u32,
    /// When it last waited on a holder out of reach: the slide's clock stands still while it waits, so it goes on
    /// from where it stopped, never jumping ahead by the time it waited.
    paused: Option<Micros>,
}

impl Finishing {
    fn new(from: Holds, start: Option<Micros>) -> Finishing {
        Finishing {
            last: from.clone(),
            from,
            start,
            stalled: 0,
            paused: None,
        }
    }
}

/// How many ticks a finishing hold waits for a holder out of reach of its next contacts before it holds where its
/// contacts last were (#7757): a stalled finish always ends, held, never sliding on unchecked.
const FINISH_STALL: u32 = 100;

/// What a finishing hold does this tick (#7757).
#[derive(Debug, PartialEq)]
enum FinishStep {
    /// Not its own any more: another act wrote its crew's contacts (a lower, a put, a leave), or no holder is left.
    /// Dropped; nothing is written.
    Drop,
    /// The contacts to write, checked in reach; `true` when they are the standing hold's.
    Write(Holds, bool),
    /// A holder is out of reach of the next contacts: nothing is written; the reason is said on the first tick.
    Wait(Refusal, bool),
    /// It waited [`FINISH_STALL`] ticks: held ([`grips::HELD`]) at the contacts it last wrote, with why.
    Hold(Holds, Refusal),
}

/// This tick's step of finishing hold `motion` at `now`: `current` is its crew's contacts on the node, `members` its
/// crew's bodies now, `half` the part's half size, `reach` whether a hold's hands are in its holder's reach.
fn finish_step(
    motion: &mut Finishing,
    current: Option<&Holds>,
    members: &[Id],
    half: Vec3,
    reach: &dyn Fn(&Hold) -> R<()>,
    now: Micros,
) -> FinishStep {
    match current {
        Some(c) if *c == motion.last => {}
        // A leaver's hold dropped (`drop_grip`): the rest are still its own, and slide on.
        Some(c) if dropped_from(&motion.last, c) => {
            motion
                .from
                .holds
                .retain(|h| c.holds.iter().any(|x| x.body == h.body));
            motion.last = c.clone();
        }
        _ => return FinishStep::Drop,
    }
    motion.from.holds.retain(|h| members.contains(&h.body));
    if motion.from.holds.is_empty() {
        return FinishStep::Drop;
    }
    let mut start = *motion.start.get_or_insert(now);
    if let Some(at) = motion.paused.take() {
        start += now.saturating_sub(at);
        motion.start = Some(start);
    }
    let elapsed = now.saturating_sub(start);
    let mut next = settled_contacts(&motion.from, half, elapsed);
    next.until = Some(start + CONTACT_SETTLE);
    if let Err(r) = next.holds.iter().try_for_each(reach) {
        motion.stalled += 1;
        motion.paused = Some(now);
        if motion.stalled > FINISH_STALL {
            let mut held = motion.last.clone();
            held.holds.retain(|h| members.contains(&h.body));
            held.phase = grips::HELD.to_owned();
            held.since = now;
            held.until = None;
            return FinishStep::Hold(held, r);
        }
        return FinishStep::Wait(r, motion.stalled == 1);
    }
    motion.stalled = 0;
    FinishStep::Write(next, elapsed >= CONTACT_SETTLE)
}
const CONTACT_SETTLE: Micros = 1_000_000;

/// Whether `now` is `last` with only some holders' holds gone (a leave, `drop_grip`, which says them again from its
/// own time): the same load and phase, each hold left as it was.
fn dropped_from(last: &Holds, now: &Holds) -> bool {
    now.load == last.load
        && now.phase == last.phase
        && now.holds.len() < last.holds.len()
        && now.holds.iter().all(|h| last.holds.contains(h))
}

fn settled_contacts(from: &Holds, half: Vec3, elapsed: Micros) -> Holds {
    let mut next = from.clone();
    let to = grips::standing(&from.holds, half);
    let k = elapsed.clamp(0, CONTACT_SETTLE);
    for (hold, target) in next.holds.iter_mut().zip(to) {
        for (p, q) in hold.hands.iter_mut().zip(target.hands) {
            let blend = |a: i64, b: i64| {
                a + ((i128::from(b - a) * i128::from(k)) / i128::from(CONTACT_SETTLE)) as i64
            };
            *p = Vec3::new(blend(p.x, q.x), blend(p.y, q.y), blend(p.z, q.z));
        }
    }
    next
}

/// Check the whole approach before installing either track. A carrier with
/// no ground to step onto must reach the moving grips from where it stands.
/// The slot can also turn, even when its foot does not move.
fn slide_reaches<const N: usize>(
    carriers: &[Carrier; N],
    from: (Vec3, Quat),
    to: (Vec3, Quat),
    steps: &[bool; N],
) -> R<bool> {
    let ticks = crate::assembly::SET_IN_LEAST / sim::activity::carry::HOIST_TICK;
    for k in 0..=ticks {
        let pose = sim::activity::carry::between(from, to, (0, ticks), k)?;
        for (&carrier, &walk) in carriers.iter().zip(steps) {
            // In the walker's frame the horizontal translation cancels.
            let at = if walk {
                Vec3::new(from.0.x, pose.0.y, from.0.z)
            } else {
                pose.0
            };
            if out_of_reach(&[carrier], (at, pose.1)).is_err() {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

/// A part on its way up or down.
pub struct Raising {
    geo: Raise,
    part: Id,
    ground: Id,
    lifter: Id,
    footer: Id,
    /// Toward standing; else toward lying.
    up: bool,
    /// How far the part is raised: where its lifter is taken to be, µm from the base line ([`Raise::node`]).
    r: i64,
    /// The intent and the Soul that asked.
    by: (Id, Id),
    /// The crew's standing reach, µm.
    reach: i64,
    /// The node's writer, once the take is committed.
    carry: Option<Carry>,
    /// Whether the world has started the lifter's walk this way.
    walking: bool,
    /// Whether its end's commit is out, for how many ticks it has not moved, whether it goes on without its lifter,
    /// and for how many ticks it has waited for a commit.
    settling: bool,
    still: u32,
    driven: bool,
    waited: Out,
    /// For how many ticks in a row its tick could not be written: at [`WAIT`] it is given up (review of #5264), so a
    /// failing write never keeps its crew for ever.
    failed: u32,
    /// When its track began.
    since: Micros,
    /// The grip the lifter is said to hold: the kind's highest, its name and its point (the foot when it names none).
    grip: (String, Vec3),
    /// The bay and the slot it is raised into, and the slot's pose on the ground (#5067): stood up, it slides there
    /// and is seated in it, held. None: stood on the ground at its foot.
    into: Option<(Id, u64, (Vec3, Quat))>,
    /// Its slide into its slot once it stands: from, to, and its track's times.
    #[allow(clippy::type_complexity)]
    slide: Option<((Vec3, Quat), (Vec3, Quat), Micros, Micros)>,
    /// Stopped held, its end not committed in the world's seat wait (FOR-FABLE 15): it waits for its crew to ask again.
    parked: bool,
}

/// A raise into a slot turned back after (or on) its slide (review of #5268): its geometry taken again from where the
/// part has slid to, standing there, laid down toward where it lay, the lifter on its own side: so the lowering starts
/// where the part is, with no step back across the slide.
fn unslide(ra: &mut Raising, now: Micros) {
    let Some((from, to, t0, t1)) = ra.slide.take() else {
        return;
    };
    let Ok((p, q)) = sim::activity::carry::between(from, to, (t0, t1), now.min(t1)) else {
        return;
    };
    let base = ra.geo.lifter_at(0);
    let lifter = Vec3::new(
        base.x + p.x - ra.geo.foot.x,
        base.y,
        base.z + p.z - ra.geo.foot.z,
    );
    match Raise::down(ra.geo.spec, p, q, Some(ra.geo.along), lifter) {
        Ok(g) => {
            ra.geo = g;
            ra.r = 0;
        }
        Err(e) => eprintln!("worldd: a slid raise's way down was not found: {e}"),
    }
}

impl Raising {
    fn goal(&self) -> i64 {
        if self.up { 0 } else { self.geo.spec.height }
    }

    /// The lifter and the footer where they stand, each with its hold now.
    fn carriers(&self, lifter: Vec3, footer: Vec3) -> R<[Carrier; 2]> {
        let h = self.geo.holds(self.r)?;
        Ok([
            Carrier {
                hands: Some(contact_pair(h[0], self.geo.spec.height)),
                body: self.lifter,
                feet: lifter,
                reach: self.reach,
                grip: h[0],
            },
            Carrier {
                hands: Some(contact_pair(h[1], self.geo.spec.height)),
                body: self.footer,
                feet: footer,
                reach: self.reach,
                grip: h[1],
            },
        ])
    }
}

impl Raising {
    /// Its two carriers, each with the hands its hold of the part takes (#8800).
    fn hands(&self) -> [(Id, usize); 2] {
        [(self.lifter, 2), (self.footer, 2)]
    }
}

impl Engine {
    /// The part crew `activity` raises or lowers, and the hands that takes of each carrier (#8800).
    pub(super) fn raise_hands(&self, activity: Id) -> Option<(Id, [(Id, usize); 2])> {
        self.raising.get(&activity).map(|ra| (ra.part, ra.hands()))
    }

    /// The act `part:raise` (parameter 1 the part, lying on the crew's ground) or `part:lower` (the part the crew
    /// holds standing, or parameter 1; parameter 3 a direction on the plan to lay it toward, its own front when none),
    /// on `tree`. See the module's notes.
    pub(super) fn raise_act(
        &mut self,
        tree: &mut Tree,
        c: &Controller,
        slots: &Slots,
        town: &sim::walk::town::Town,
        a: &Act,
        now: Micros,
    ) -> R<()> {
        let up = a.verb == Verb::Raise;
        let activity = a
            .target
            .ok_or_else(|| refusal("part-needs-a-crew", "a target node"))?;
        if self.raising.get(&activity).is_some_and(|ra| ra.parked) {
            return self.raise_again(tree, c, a, activity, up, now);
        }
        if self.carries.contains_key(&activity) || self.raising.contains_key(&activity) {
            return Err(refusal("part.held", show(activity)));
        }
        let members: Vec<Id> = self
            .activities
            .members(activity)
            .ok_or_else(|| refusal("activity-missing", show(activity)))?
            .iter()
            .map(|m| m.body)
            .collect();
        if !members.contains(&a.body) {
            return Err(refusal("not-a-member", show(a.body)));
        }
        let held = tree
            .handle(activity)
            .and_then(|h| tree.node(h))
            .and_then(|n| n.parent());
        // A lowering with no part named lowers the one its crew holds: the standing part its node is under, else the one
        // in its slot.
        let holds = || {
            let under = held.filter(|p| {
                tree.handle(*p)
                    .and_then(|h| tree.node(h))
                    .is_some_and(|n| self.raise_specs.contains_key(plain(n.kind().as_str())))
            });
            let carried = || {
                tree.handle(activity)
                    .and_then(|h| tree.children(h))
                    .and_then(|c| c.first().copied())
                    .and_then(|h| tree.node(h))
                    .map(|n| n.id())
            };
            under.or_else(carried).ok_or_else(|| {
                refusal(
                    "raise-needs-a-part",
                    format!(
                        "{} holds no part; next: name the part (part lower <crew> <part>)",
                        show(activity)
                    ),
                )
            })
        };
        let part = match (a.params.contains_key(&1), up) {
            (true, _) => param_id(&a.params, 1, "raise-needs-a-part")?,
            (false, false) => holds()?,
            (false, true) => return Err(refusal("raise-needs-a-part", "parameter 1: a part")),
        };
        let node = tree
            .handle(part)
            .and_then(|h| tree.node(h))
            .ok_or_else(|| refusal("part-missing", show(part)))?;
        // #7136: a part whose entry does not read is not raised.
        self.readable(plain(node.kind().as_str()))?;
        let spec = self
            .raise_specs
            .get(plain(node.kind().as_str()))
            .copied()
            .ok_or_else(|| {
                refusal(
                    "raise.no-foot",
                    format!("{} names no foot to turn about", show(part)),
                )
            })?;
        let grip = self
            .grips
            .get(plain(node.kind().as_str()))
            .and_then(|g| g.iter().max_by_key(|g| g.at.y))
            .map_or(("foot".to_owned(), Vec3::ZERO), |g| (g.name.clone(), g.at));
        let n = members.len() as u64;
        if n < spec.crew.max(2) {
            return Err(refusal(
                "raise.crew-too-small",
                format!("{n} at {}; it takes {}", show(part), spec.crew.max(2)),
            ));
        }
        if n > 2 {
            return Err(refusal(
                "raise.crew-too-large",
                format!(
                    "{n} at {}; a footer and a lifter turn it, two in all",
                    show(part)
                ),
            ));
        }
        let lifter = a.body;
        let footer = members
            .iter()
            .copied()
            .find(|b| *b != lifter)
            .ok_or_else(|| refusal("crew.size", show(activity)))?;
        let ((ground, lf), (other, ff)) = (stands(c, lifter)?, stands(c, footer)?);
        if other != ground {
            return Err(refusal(
                "raise.crew-apart",
                format!("{} and {} stand on two grounds", show(lifter), show(footer)),
            ));
        }
        // On the crew's own ground: lying there to be raised, standing there (or in a slot of a bay on it) to be
        // lowered. A part lowered out of its slot is unseated by the take, refused by name when anything braces or rests
        // on it (`support.none`).
        let in_bay = !up
            && node.slot().is_some()
            && node
                .parent()
                .and_then(|b| tree.handle(b))
                .and_then(|h| tree.node(h))
                .is_some_and(|b| b.parent() == Some(ground));
        if node.parent() != Some(ground) && !in_bay {
            let (name, how) = match up {
                true => ("raise.not-lying", "lies"),
                false => ("raise.not-standing", "stands"),
            };
            return Err(refusal(
                name,
                format!("{} {how} on nothing its crew stands on", show(part)),
            ));
        }
        let at = tree
            .handle(part)
            .zip(tree.handle(ground))
            .ok_or_else(|| refusal("part-missing", show(part)))
            .and_then(|(p, g)| xform_to(tree, p, g).map_err(|e| refusal("part-pose", e)))?;
        let toward = param_point(&a.params, 3, "lower-toward")?.map(|v| [v.x, v.z]);
        let geo = match up {
            true => Raise::up(spec, at.pos, at.rot, lf)?,
            false => Raise::down(spec, at.pos, at.rot, toward, lf)?,
        };
        // #5067: raised into a bay's slot (parameters 4 and 5): its foot at the slot's place, within `INTO_NEAR`, turned
        // as the slot within `INTO_COS`; else refused by name before anything moves.
        let into = match (up, a.params.get(&4), a.params.get(&5)) {
            (true, Some(_), Some(Value::Uint(k))) => {
                let bay = param_id(&a.params, 4, "raise-into")?;
                Some(self.raise_slot(tree, ground, bay, *k, &geo, part)?)
            }
            (_, None, None) => None,
            _ => {
                return Err(refusal(
                    "raise-into",
                    "parameters 4 and 5: a bay and its slot",
                ));
            }
        };
        let ra = Raising {
            geo,
            part,
            ground,
            lifter,
            footer,
            up,
            r: if up { spec.height } else { 0 },
            by: (a.id, a.soul),
            reach: slots.shared_reach(&[lifter, footer]),
            carry: None,
            walking: false,
            settling: false,
            still: 0,
            driven: false,
            waited: Out::default(),
            failed: 0,
            since: now,
            grip,
            into,
            slide: None,
            parked: false,
        };
        // Each reaches its hold from where it stands, or is named.
        out_of_reach(&ra.carriers(lf, ff)?, ra.geo.node(ra.r)?)?;
        check_sides(&[lifter, footer].map(|b| (b, super::body_class(c, b))))?;
        // #8800: both hands of each, to raise or to lower; a crew that holds the part already is asked for none, so
        // what it holds standing can always be laid down.
        hands_free(c, tree, &self.rules, part, ra.hands().into_iter())?;
        // The lifter's walk beside the part, over ground its body stands on, all the way.
        let end = ra
            .geo
            .lifter_for(ra.goal(), super::body_class(c, ra.lifter));
        if c.carried(lifter) || !way_is_ground(c, town, ground, lifter, lf, end) {
            return Err(refusal(
                "raise.way-blocked",
                format!(
                    "{} has no ground to walk beside {} to ({}, {}) mm",
                    show(lifter),
                    show(part),
                    end.x / 1000,
                    end.z / 1000
                ),
            ));
        }
        let asm = self
            .asm
            .as_mut()
            .ok_or_else(|| refusal("seating-off", "the world's kinds join no parts"))?;
        asm.pivot(
            tree,
            &self.activities,
            &mut self.mint,
            now,
            ra.by,
            activity,
            part,
            ground,
        )?;
        // Contacts become true in the same commit that attaches the part to its crew, never a tick later.
        let phase = if ra.up { RAISE } else { LOWER };
        let hands = self.raise_holds(&ra, phase)?;
        let start = self.activities.stream.len();
        self.activities.next = tree.next();
        self.activities.carry_grips(
            tree,
            activity,
            &hands,
            (now, Actor::Soul(a.soul), Cause::Intent(a.id)),
        )?;
        let contacts = self.activities.stream.split_off(start);
        self.asm
            .as_mut()
            .expect("assembly above")
            .ready
            .last_mut()
            .expect("pivot ready")
            .effects
            .extend(contacts);
        self.raising.insert(activity, ra);
        Ok(())
    }

    /// Slot `k` of `bay` on `ground` for a part whose raise is `geo` (#5067): its pose on the ground (the slot's point,
    /// the bay's turn and the slot's own, FOR-FABLE 10), when the part's foot is within [`INTO_NEAR`] of it on the plan and the part stands turned as
    /// the slot within [`INTO_COS`]; refused `raise.not-at-slot` naming how far, or `slot.occupied`.
    pub(super) fn raise_slot(
        &self,
        tree: &Tree,
        ground: Id,
        bay: Id,
        k: u64,
        geo: &Raise,
        part: Id,
    ) -> R<(Id, u64, (Vec3, Quat))> {
        let (bh, gh) = tree
            .handle(bay)
            .zip(tree.handle(ground))
            .ok_or_else(|| refusal("part-nowhere", show(bay)))?;
        let at = sim::ground::scene::slot_points(tree, bh, gh)
            .map_err(|e| refusal("part-pose", e))?
            .into_iter()
            .find(|(n, _)| *n == k)
            .map(|(_, p)| p)
            .ok_or_else(|| refusal("slot.unknown", format!("{} has no slot {k}", show(bay))))?;
        // FOR-FABLE 10: the bay's turn, then its slot's own when it declares one.
        let kind = tree
            .node(bh)
            .map(|n| n.kind().as_str().to_owned())
            .unwrap_or_default();
        let turn_mdeg = self.asm.as_ref().map_or(0, |a| {
            a.slot_turns
                .get(&(plain(&kind).to_owned(), k))
                .copied()
                .unwrap_or(0)
        });
        let slot_turn =
            Quat::from_yaw_mdeg(turn_mdeg).map_err(|e| refusal("part-pose", format!("{e:?}")))?;
        let turn = xform_to(tree, bh, gh)
            .map_err(|e| refusal("part-pose", e))?
            .rot
            .then(slot_turn)
            .map_err(|e| refusal("part-pose", format!("{e:?}")))?;
        if let Some(other) = tree
            .children(bh)
            .unwrap_or(&[])
            .iter()
            .filter_map(|h| tree.node(*h))
            .find(|n| n.slot() == Some(k))
        {
            return Err(refusal(
                "slot.occupied",
                format!("{} holds {} in slot {k}", show(bay), show(other.id())),
            ));
        }
        let off = apart(geo.foot, at);
        let pose = |e| refusal("part-pose", format!("{e:?}"));
        let x = |q: Quat| q.rotate(Vec3::new(M, 0, 0)).map_err(pose);
        let (a, b) = (x(geo.stand)?, x(turn)?);
        let mut cos = (i128::from(a.x) * i128::from(b.x) + i128::from(a.z) * i128::from(b.z))
            * 1000
            / (i128::from(M) * i128::from(M));
        // A part the same turned a half turn (`symmetry` `front_back`) is seated turned the nearer way (#5067).
        let mut turn = turn;
        if geo.spec.symmetric && cos < 0 {
            cos = -cos;
            turn = turn
                .then(Quat::from_yaw_mdeg(180_000).map_err(pose)?)
                .map_err(pose)?;
        }
        if off > INTO_NEAR || cos < INTO_COS {
            return Err(refusal(
                "raise.not-at-slot",
                format!(
                    "{}'s foot is {} mm from slot {k} of {} (at most {} mm), turned {} thousandths from its turn \
                     (at least {INTO_COS}); next: lay it with its foot at the slot, {}",
                    show(part),
                    off / 1000,
                    show(bay),
                    INTO_NEAR / 1000,
                    cos,
                    match turn_mdeg {
                        0 => "its face as the bay's frames face".to_owned(),
                        t => format!(
                            "its face as the slot faces: turned {t} millidegrees from the bay's frames"
                        ),
                    }
                ),
            ));
        }
        Ok((bay, k, (at, turn)))
    }

    /// The holds of a part on its way, said in `phase`: the lifter's post where it holds it now, the footer's near the
    /// foot, each with two hands a hand's width apart along the post.
    fn raise_holds(&self, ra: &Raising, phase: &str) -> R<Holds> {
        let own = ra.geo.holds(ra.r)?;
        let h = ra.geo.spec.height;
        let hold = |body: Id, name: &str, at: Vec3, p: Vec3| Hold {
            body,
            grip: name.to_owned(),
            at,
            hands: contact_pair(p, h),
        };
        Ok(Holds {
            load: ra.part,
            phase: phase.to_owned(),
            since: ra.since,
            until: None,
            holds: vec![
                hold(ra.lifter, &ra.grip.0, ra.grip.1, own[0]),
                hold(ra.footer, "foot", Vec3::ZERO, own[1]),
            ],
        })
    }

    /// A raise's or a lowering's commit was written (`written`) or refused: its take starts its track; a part stood up
    /// is said raised and held; one refused there turns back.
    pub(super) fn raise_written(&mut self, r: &Ready, written: bool, now: Micros, live: &Tree) {
        let Some((intent, soul)) = r.by else {
            return;
        };
        if let Some(asm) = self.asm.as_mut() {
            asm.written(r.activity, r.step, written);
        }
        let Some(mut ra) = self.raising.remove(&r.activity) else {
            return;
        };
        let word = (now, Actor::Soul(soul), Cause::Intent(intent));
        match (r.step, written) {
            (Step::Taken, true) => {
                let Some(audience) = live
                    .handle(r.activity)
                    .and_then(|h| live.node(h))
                    .map(|n| n.audience())
                else {
                    return;
                };
                let mut carry = Carry::new(
                    r.activity,
                    ra.part,
                    ra.ground,
                    audience,
                    self.header.clone(),
                    self.rules.clone(),
                );
                if let Some(l) = self.held_load(live, ra.part, None) {
                    carry.load = l;
                }
                let mut tree = live.frozen();
                let phase = if ra.up { RAISE } else { LOWER };
                self.activities.next = tree.next();
                if let Err(e) = self.activities.carry_track(
                    &mut tree,
                    r.activity,
                    ra.part,
                    phase,
                    (now, now + ra.geo.time()),
                    None,
                    word,
                ) {
                    eprintln!("worldd: a raise's track was not said: {e}");
                }
                ra.carry = Some(carry);
                self.raising.insert(r.activity, ra);
                self.collect(Some((intent, soul)));
            }
            (Step::Seated, true) => {
                let mut tree = live.frozen();
                self.activities.next = tree.next();
                if let Err(e) = self.activities.carry_track(
                    &mut tree,
                    r.activity,
                    ra.part,
                    "souls:raised",
                    (ra.since, now),
                    None,
                    word,
                ) {
                    eprintln!("worldd: a raise's end was not said: {e}");
                }
                // HELD is true only after the actual contact samples have reached the settled hand positions.
                if let Some(mut from) = super::holds_on(&tree, r.activity) {
                    from.until = Some(now + CONTACT_SETTLE);
                    self.activities.next = tree.next();
                    if let Err(e) = self
                        .activities
                        .carry_grips(&mut tree, r.activity, &from, word)
                    {
                        eprintln!("worldd: the raise's final contacts were not started: {e}");
                    } else {
                        self.finishing_holds
                            .insert(r.activity, Finishing::new(from, Some(now)));
                    }
                }
                self.collect(Some((intent, soul)));
            }
            // #8305: its raise was turned back while this seating was out (the wait for it was given up): the
            // lowering said then goes on, and is not said again.
            (Step::Seated, false) if !ra.up => {
                ra.settling = false;
                self.raising.insert(r.activity, ra);
            }
            (Step::Seated, false) => {
                ra.settling = false;
                ra.up = false;
                ra.walking = false;
                unslide(&mut ra, now);
                let mut tree = live.frozen();
                self.turned_back(&mut tree, r.activity, &mut ra, "souls:raise-refused", now);
                self.collect(None);
                self.raising.insert(r.activity, ra);
            }
            // A take refused at its commit: nothing was taken.
            _ => {}
        }
    }

    /// A world started again found `load` riding crew `activity`'s slot, its node at `here` on `ground` (#5067):
    /// whether it is a raise part way, taken up again as a lowering that goes on by itself until the part lies. `carry`
    /// is the node's writer, given back when it is no raise.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn raise_resumed(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        load: Id,
        ground: Id,
        here: (Vec3, replica::pose::Quat),
        carry: Carry,
        now: Micros,
    ) -> Option<Carry> {
        // As a raise's take holds it: at its foot, unturned in the slot.
        let (spec, at_foot) = match tree.handle(load).and_then(|h| tree.node(h)) {
            Some(n) => (
                self.raise_specs.get(plain(n.kind().as_str())).copied(),
                n.place().is_some_and(|p| {
                    p.position == Vec3::ZERO && p.orientation == replica::pose::Quat::IDENTITY
                }),
            ),
            None => (None, false),
        };
        // A raise's node is at the part's foot, on the ground (within its thickness); a part carried standing rides
        // its crew's slot at carrying height. Only the first is a raise part way (review of #5264).
        let floor = {
            let base = sim::ground::scene::Terrain::within(
                tree,
                ground,
                [here.0.x - 1, here.0.z - 1, here.0.x + 1, here.0.z + 1],
            )
            .ok()
            .flatten();
            sim::ground::scene::Terrain::ground(base.as_ref(), here.0.x, here.0.z, here.0.y)
        };
        let on_ground =
            |s: &sim::activity::carry::raise::Spec| here.0.y - floor <= s.half_thick + 50_000;
        let found = match spec.filter(|s| at_foot && on_ground(s)) {
            Some(spec) => Raise::resume(spec, here.0, here.1).ok().flatten(),
            None => None,
        };
        let Some((geo, r)) = found else {
            return Some(carry);
        };
        let members: Vec<Id> = self
            .activities
            .members(activity)
            .unwrap_or(&[])
            .iter()
            .map(|m| m.body)
            .collect();
        let mut ra = Raising {
            geo,
            part: load,
            ground,
            lifter: members.first().copied().unwrap_or(activity),
            footer: members.get(1).copied().unwrap_or(activity),
            up: false,
            r,
            by: (activity, activity),
            reach: 0,
            carry: Some(carry),
            // Nobody is walked: the part goes down by itself.
            walking: true,
            settling: false,
            still: 0,
            driven: true,
            waited: Out::default(),
            failed: 0,
            since: now,
            grip: ("foot".to_owned(), Vec3::ZERO),
            into: None,
            slide: None,
            parked: false,
        };
        self.turned_back(tree, activity, &mut ra, "souls:world-restarted", now);
        self.raising.insert(activity, ra);
        None
    }

    /// A raise stopped held (FOR-FABLE 15, [`MAP_BUSY`]) asked again by a member of its crew: `part:raise` seats it in
    /// its slot (or on the ground at its foot) as its end would have, answered when it is; `part:lower` lays it down
    /// from where it stands, toward where it lay. Refused by name, and left stopped held, when another part
    /// (`part.held`) or another slot (`raise.not-at-slot`) is named, or a holder no longer reaches its hold
    /// (`part.grip-out-of-reach`). Every check is made before anything changes.
    fn raise_again(
        &mut self,
        tree: &mut Tree,
        c: &Controller,
        a: &Act,
        activity: Id,
        up: bool,
        now: Micros,
    ) -> R<()> {
        if !self
            .activities
            .members(activity)
            .is_some_and(|m| m.iter().any(|m| m.body == a.body))
        {
            return Err(refusal("not-a-member", show(a.body)));
        }
        let Some(ra) = self.raising.get(&activity) else {
            return Err(refusal("part.held", show(activity)));
        };
        if a.params.contains_key(&1) && param_id(&a.params, 1, "raise-needs-a-part")? != ra.part {
            return Err(refusal("part.held", show(activity)));
        }
        check_sides(&[ra.lifter, ra.footer].map(|b| (b, super::body_class(c, b))))?;
        // Where the part stands now: slid into its slot's place, or at its foot.
        let node = match (ra.into, ra.slide) {
            (Some(_), Some((_, to, _, _))) => to,
            _ => ra.geo.node(ra.r)?,
        };
        if up {
            let named = match (a.params.get(&4), a.params.get(&5)) {
                (Some(_), Some(Value::Uint(k))) => {
                    Some((param_id(&a.params, 4, "raise-into")?, *k))
                }
                (None, None) => None,
                _ => {
                    return Err(refusal(
                        "raise-into",
                        "parameters 4 and 5: a bay and its slot",
                    ));
                }
            };
            if named.is_some() && named != ra.into.map(|(bay, k, _)| (bay, k)) {
                return Err(refusal(
                    "raise.not-at-slot",
                    format!(
                        "{} stands held at the slot it was raised to; next: part raise {} {} (that slot), or part lower",
                        show(ra.part),
                        show(activity),
                        show(ra.part)
                    ),
                ));
            }
            let on = |b: Id| {
                stands(c, b)
                    .ok()
                    .filter(|(g, _)| *g == ra.ground)
                    .map(|(_, p)| p)
            };
            match (on(ra.lifter), on(ra.footer)) {
                (Some(l), Some(f)) => out_of_reach(&ra.carriers(l, f)?, node)?,
                _ => {
                    return Err(refusal(
                        "part.grip-out-of-reach",
                        format!("{}'s holders are not on its ground", show(ra.part)),
                    ));
                }
            }
        }
        let Some(mut ra) = self.raising.remove(&activity) else {
            return Err(refusal("part.held", show(activity)));
        };
        ra.parked = false;
        ra.waited.clear();
        ra.by = (a.id, a.soul);
        if !up {
            ra.up = false;
            ra.walking = false;
            unslide(&mut ra, now);
            self.turned_back(tree, activity, &mut ra, "souls:lower-asked", now);
            self.raising.insert(activity, ra);
            self.collect(Some((a.id, a.soul)));
            return Ok(());
        }
        let put = match self.asm.as_mut() {
            None => Err(refusal("seating-off", "the world's kinds join no parts")),
            Some(asm) => match ra.into {
                Some((bay, k, _)) => asm.settle_into(
                    tree,
                    &self.activities,
                    &mut self.mint,
                    now,
                    ra.by,
                    activity,
                    ra.part,
                    (bay, k, node.0, node.1),
                    ra.ground,
                    ra.reach,
                    &|b| class_radius(c, b),
                ),
                None => asm.settle(
                    tree,
                    &self.activities,
                    &mut self.mint,
                    now,
                    ra.by,
                    activity,
                    ra.part,
                    ra.ground,
                    node,
                    true,
                    ra.reach,
                    &|b| class_radius(c, b),
                ),
            },
        };
        match put {
            Ok(()) => {
                ra.settling = true;
                self.raising.insert(activity, ra);
                Ok(())
            }
            Err(e) => {
                ra.parked = true;
                self.raising.insert(activity, ra);
                Err(e)
            }
        }
    }

    /// Whether crew `activity`'s part is on its way down: a raise turned back, or a lowering asked for.
    pub(super) fn raise_turned_back(&self, activity: Id) -> bool {
        self.raising.get(&activity).is_some_and(|ra| !ra.up)
    }

    /// Whether crew `activity`'s raise stopped held (FOR-FABLE 15): it stands, and waits for its crew to ask again.
    pub(super) fn raise_parked(&self, activity: Id) -> bool {
        self.raising.get(&activity).is_some_and(|ra| ra.parked)
    }

    /// Crew `activity`'s raise, if it is one, ended its end's wait for a stale map past the world's seat wait
    /// (FOR-FABLE 15): stopped held where it stands, never turned back, its crew holding it. Said `souls:carry-track`
    /// [`RAISE_HELD`] why [`BUSY_WORD`] and `souls:carry-grips` `souls:held`, its crew's hands where a standing part is held; the intent that ended it, if still open, is
    /// refused [`MAP_BUSY`]. `false` when it is no raise.
    pub(super) fn raise_busy(&mut self, r: &Ready, now: Micros, live: &Tree) -> bool {
        let Some((intent, soul)) = r.by else {
            return false;
        };
        let Some(ra) = self.raising.get_mut(&r.activity) else {
            return false;
        };
        ra.settling = false;
        ra.parked = true;
        ra.waited.clear();
        let (part, since) = (ra.part, ra.since);
        let mut tree = live.frozen();
        let lifter = ra.lifter;
        let word = self.member_recovery_word(&tree, r.activity, lifter, now);
        self.activities.next = tree.next();
        if let Err(e) = self.activities.carry_track(
            &mut tree,
            r.activity,
            part,
            RAISE_HELD,
            (since, now),
            Some(BUSY_WORD),
            word,
        ) {
            eprintln!("worldd: a raise stopped held was not said: {e}");
        }
        // #7757: its crew's hands slide on from the raise's contacts to where a standing part is held, then it is
        // said held, as at a raise's end ([`Engine::finish_holds`]).
        // #7757: its crew's hands where a standing part is held ([`grips::standing`]), not the raise's last contacts. A
        // parked part's pose is not read (it is not in its slot yet), so its reach is not judged and they are not slid.
        let half = self.half_width(&tree, part);
        if let Err(e) =
            super::hold_standing(&mut self.activities, &mut tree, r.activity, half, word)
        {
            eprintln!("worldd: a raise stopped held's holds were not said: {e}");
        }
        if let Some(asm) = self.asm.as_mut() {
            asm.refused.push((
                intent,
                soul,
                refusal(
                    MAP_BUSY,
                    format!(
                        "{} stands held, not seated: the ground's map changed under it every time its seating was \
                         tried (bodies moving near it); next: ask again (part raise {} {})",
                        show(part),
                        show(r.activity),
                        show(part)
                    ),
                ),
            ));
        }
        self.collect(None);
        true
    }

    /// Crew `activity`'s raise, if it is one, has its end's commit out again (FOR-FABLE 15: prepared again for a stale
    /// map): it has come back, so the wait for it starts again.
    pub(super) fn raise_waits(&mut self, activity: Id) {
        if let Some(ra) = self.raising.get_mut(&activity) {
            ra.waited.clear();
        }
    }

    /// The world's word that a raise turned back, and why: `souls:carry-track` with `souls:lower`.
    fn turned_back(
        &mut self,
        tree: &mut Tree,
        activity: Id,
        ra: &mut Raising,
        why: &'static str,
        now: Micros,
    ) {
        // All subsequent contact samples identify this lowering, never the earlier raise.
        ra.since = now;
        let word = self.member_recovery_word(tree, activity, ra.lifter, now);
        self.activities.next = tree.next();
        if let Err(e) = self.activities.carry_track(
            tree,
            activity,
            ra.part,
            LOWER,
            (now, now + ra.geo.time()),
            Some(why),
            word,
        ) {
            eprintln!("worldd: a raise turned back was not said: {e}");
        }
        if let Err(e) = regrip(&mut self.activities, tree, activity, LOWER, None, word) {
            eprintln!("worldd: a raise's holds were not said as it turned back: {e}");
        }
    }

    pub(super) fn restore_finishing(&mut self, live: &Tree) {
        for activity in self.activities.ids() {
            let Some(from) = super::holds_on(live, activity) else {
                continue;
            };
            if from.phase == RAISE
                && from.until.is_some()
                && live
                    .handle(activity)
                    .and_then(|h| live.node(h))
                    .and_then(|n| n.parent())
                    == Some(from.load)
            {
                self.finishing_holds
                    .insert(activity, Finishing::new(from, None));
            }
        }
    }

    /// One tick of each finishing hold (#7757, [`finish_step`]): its contacts slide on toward the standing hold, each
    /// hand checked in its holder's reach; a stalled one says why and, past its bound, holds where it last was; one
    /// whose crew's contacts another act wrote, or whose holders all left, is dropped.
    pub(super) fn finish_holds(
        &mut self,
        tree: &mut Tree,
        c: &Controller,
        slots: &Slots,
        now: Micros,
    ) {
        for activity in self.finishing_holds.keys().copied().collect::<Vec<_>>() {
            let Some(mut motion) = self.finishing_holds.remove(&activity) else {
                continue;
            };
            let members: Vec<(Id, Id, Id)> = self
                .activities
                .members(activity)
                .map(|ms| ms.iter().map(|m| (m.body, m.soul, m.intent)).collect())
                .unwrap_or_default();
            let bodies: Vec<Id> = members.iter().map(|m| m.0).collect();
            let Some(half) = self.half_width(tree, motion.from.load) else {
                continue;
            };
            let load = motion.from.load;
            let reach = |h: &Hold| -> R<()> {
                let (ground, feet) = stands(c, h.body)?;
                let (ph, gh) = tree
                    .handle(load)
                    .zip(tree.handle(ground))
                    .ok_or_else(|| refusal("part-nowhere", super::show(load)))?;
                let x = xform_to(tree, ph, gh).map_err(|e| refusal("part-pose", e))?;
                out_of_reach(
                    &[Carrier {
                        body: h.body,
                        feet,
                        reach: slots.reach_of(h.body),
                        grip: h.middle(),
                        hands: Some(h.hands),
                    }],
                    (x.pos, x.rot),
                )
            };
            let current = super::holds_on(tree, activity);
            let step = finish_step(&mut motion, current.as_ref(), &bodies, half, &reach, now);
            let Some(&(_, soul, intent)) = members.first() else {
                continue;
            };
            let word = (now, Actor::Soul(soul), Cause::Intent(intent));
            match step {
                FinishStep::Drop => {}
                FinishStep::Wait(r, first) => {
                    if first {
                        self.say_finish(tree, activity, load, r, now);
                    }
                    self.finishing_holds.insert(activity, motion);
                }
                FinishStep::Hold(held, r) => {
                    self.say_finish(tree, activity, load, r, now);
                    self.activities.next = tree.next();
                    if let Err(e) = self.activities.carry_grips(tree, activity, &held, word) {
                        eprintln!("worldd: a stalled raise's hold was not written: {e}");
                    }
                }
                FinishStep::Write(mut next, done) => {
                    self.activities.next = tree.next();
                    if done {
                        // Close the interpolation under its original phase/onset before changing phase. Both
                        // actual public field writes carry identical checked contacts at this same instant.
                        if let Err(r) = self.activities.carry_grips(tree, activity, &next, word) {
                            eprintln!("worldd: raise endpoint was not written: {r}");
                            self.finishing_holds.insert(activity, motion);
                            continue;
                        }
                        next.phase = grips::HELD.to_owned();
                        next.since = now;
                        next.until = None;
                    }
                    self.activities.next = tree.next();
                    match self.activities.carry_grips(tree, activity, &next, word) {
                        Ok(()) if done => {
                            self.stances.insert(activity);
                        }
                        Ok(()) => {
                            motion.last = next;
                            self.finishing_holds.insert(activity, motion);
                        }
                        Err(r) => {
                            eprintln!("worldd: raise completion was not written: {r}");
                            self.finishing_holds.insert(activity, motion);
                        }
                    }
                }
            }
        }
    }

    /// Says why a finishing hold of crew `activity` does not go on (#7757): `souls:carry-track` [`RAISE_HELD`] of its
    /// part `load`, why the refusal's name, on the world's own lines.
    fn say_finish(&mut self, tree: &mut Tree, activity: Id, load: Id, r: Refusal, now: Micros) {
        self.activities.next = tree.next();
        if let Err(e) = self.activities.carry_track(
            tree,
            activity,
            load,
            RAISE_HELD,
            (now, now),
            Some(r.name),
            (now, Actor::World, Cause::World),
        ) {
            eprintln!(
                "worldd: a stalled raise's hold was not said: {e} ({})",
                r.detail
            );
        }
    }

    /// One tick of every part on its way up or down, written on `tree`. See the module's notes.
    pub(super) fn raise_tick(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        town: &sim::walk::town::Town,
        now: Micros,
    ) {
        let crews: Vec<Id> = self.raising.keys().copied().collect();
        for activity in crews {
            let Some(mut ra) = self.raising.remove(&activity) else {
                continue;
            };
            let moving = ra.carry.is_some() && !ra.settling && !ra.parked;
            // Stopped held (FOR-FABLE 15), it waits for its crew: nothing is out for it.
            let over = if moving || ra.parked {
                ra.waited.clear();
                false
            } else {
                ra.waited.tick(now, || self.opened(now))
            };
            let done = match (moving, over) {
                (true, _) => match self.raise_step(tree, c, town, activity, &mut ra, now) {
                    Ok(done) => {
                        ra.failed = 0;
                        done
                    }
                    Err(e) => {
                        eprintln!("worldd: a raise's tick was not written: {e}");
                        ra.failed += 1;
                        // Given up after WAIT ticks in a row: its crew is let go and may leave; the part stays
                        // where its last sample had it, and the failure stays in the log.
                        if ra.failed > WAIT {
                            eprintln!(
                                "worldd: {}'s raise was given up: its ticks fail",
                                show(activity)
                            );
                            let word = self.member_recovery_word(tree, activity, ra.lifter, now);
                            if let Err(e) = regrip(
                                &mut self.activities,
                                tree,
                                activity,
                                grips::RELEASED,
                                None,
                                word,
                            ) {
                                eprintln!("worldd: a given-up raise's holds were not let go: {e}");
                            }
                            if let Some(asm) = self.asm.as_mut() {
                                asm.ended(activity);
                            }
                        }
                        ra.failed > WAIT
                    }
                },
                // A take whose commit never came back: nothing was taken as far as the world knows; given up.
                (false, true) if ra.carry.is_none() => {
                    eprintln!(
                        "worldd: {}'s raise was given up: its take never came back",
                        show(activity)
                    );
                    if let Some(asm) = self.asm.as_mut() {
                        asm.ended(activity);
                    }
                    true
                }
                // A part stood up whose commit never came back: laid down again.
                (false, true) => {
                    ra.settling = false;
                    ra.up = false;
                    ra.walking = false;
                    ra.waited.clear();
                    unslide(&mut ra, now);
                    self.turned_back(tree, activity, &mut ra, "souls:raise-refused", now);
                    false
                }
                (false, false) => false,
            };
            if !done {
                self.raising.insert(activity, ra);
            }
        }
    }

    /// One tick of one part; whether it has been laid down and let go (its way is over).
    fn raise_step(
        &mut self,
        tree: &mut Tree,
        c: &mut Controller,
        town: &sim::walk::town::Town,
        activity: Id,
        ra: &mut Raising,
        now: Micros,
    ) -> R<bool> {
        let ground = ra.ground;
        let on = |c: &Controller, b: Id| {
            stands(c, b)
                .ok()
                .filter(|(g, _)| *g == ground)
                .map(|(_, p)| p)
        };
        let (lf, ff) = (on(c, ra.lifter), on(c, ra.footer));
        // A raise whose carrier no longer reaches its hold turns back: the part is laid down where it lay.
        let reaches = match (lf, ff) {
            (Some(l), Some(f)) => out_of_reach(&ra.carriers(l, f)?, ra.geo.node(ra.r)?).is_ok(),
            _ => false,
        };
        // On its slide into its slot (at most 0.15 m, its crew stepping with it) the raise's own geometry is not where the
        // part is: the reach is not judged against it.
        if ra.up && !reaches && ra.slide.is_none() {
            ra.up = false;
            ra.walking = false;
            ra.still = 0;
            self.turned_back(tree, activity, ra, "souls:carrier-out-of-reach", now);
        }
        let end = ra
            .geo
            .lifter_for(ra.goal(), super::body_class(c, ra.lifter));
        // The world walks the lifter beside the part, from where it is, over ground it stands on.
        if !ra.walking
            && let Some(l) = lf
            && way_is_ground(c, town, ra.ground, ra.lifter, l, end)
        {
            let track = Track {
                link: None,
                line: vec![super::root_at(c, ra.lifter, end)?],
                speed: PACE,
                to: ra.ground,
                arrive: None,
                hold: false,
            };
            match c.carry_on(ra.lifter, track) {
                Ok(()) => ra.walking = true,
                Err(e) => eprintln!(
                    "worldd: {} was not walked beside its part: {e}",
                    show(ra.lifter)
                ),
            }
            // And the footer the step to its own place beside the base, so that both stand clear of the ground the
            // part takes when it stands; one with no ground straight there stays where it is.
            let place = ra.geo.footer_for(super::body_class(c, ra.footer));
            if let Some(f) = ff
                && apart(f, place) > 0
                && way_is_ground(c, town, ra.ground, ra.footer, f, place)
            {
                let track = Track {
                    link: None,
                    line: vec![super::root_at(c, ra.footer, place)?],
                    speed: PACE,
                    to: ra.ground,
                    arrive: None,
                    hold: false,
                };
                if let Err(e) = c.carry_on(ra.footer, track) {
                    eprintln!(
                        "worldd: {} was not walked to the foot: {e}",
                        show(ra.footer)
                    );
                }
            }
        }
        // The part follows its lifter, only ever the way it is going, a step a tick at most. With no lifter on its
        // ground it goes on by itself: never left part way.
        ra.driven |= ra.still >= STILL;
        let want = match lf {
            Some(l) if apart(l, end) <= NEAR || ra.driven => ra.goal(),
            Some(l) => ra.geo.r_of(l),
            None => ra.goal(),
        };
        let want = if ra.up {
            want.min(ra.r)
        } else {
            want.max(ra.r)
        };
        let next = match want == ra.r {
            true => ra.r,
            false => ra.geo.spec.toward(ra.r, want),
        };
        let step = next - ra.r;
        ra.still = if step == 0 {
            ra.still.saturating_add(1)
        } else {
            0
        };
        if step != 0 {
            // Written first: a sample not written leaves the part where its last sample has it.
            let (p, q) = ra.geo.node(next)?;
            if let Some(carry) = ra.carry.as_mut() {
                carry.turn_to(tree, now, p, q)?;
                self.activities
                    .stream
                    .extend(carry.log.parts.drain(..).flatten());
            }
            ra.r = next;
            let phase = if ra.up { RAISE } else { LOWER };
            let hands = self.raise_holds(ra, phase)?;
            self.activities.next = tree.next();
            let word = if ra.by == (activity, activity) {
                self.member_recovery_word(tree, activity, ra.lifter, now)
            } else {
                (now, Actor::Soul(ra.by.1), Cause::Intent(ra.by.0))
            };
            self.activities.carry_grips(tree, activity, &hands, word)?;
        }
        // Each carrier faces its hold.
        if let (Some(l), Some(f)) = (lf, ff) {
            face_holds(c, &ra.carriers(l, f)?, ra.geo.node(ra.r)?);
        }
        if ra.r != ra.goal() {
            return Ok(false);
        }
        let (p, q) = ra.geo.node(ra.r)?;
        if !ra.up {
            // Lying: put where it lies and let go, as a carry sets its load down.
            let transfer = self
                .mint
                .mint()
                .map_err(|e| refusal("id-counter-exhausted", e.to_string()))?;
            if let Some(carry) = ra.carry.as_mut() {
                carry.rest_at(tree, now, ra.ground, p, q, transfer)?;
                self.activities
                    .stream
                    .extend(carry.log.parts.drain(..).flatten());
            }
            let word = self.member_recovery_word(tree, activity, ra.lifter, now);
            // It is down: from here nothing keeps its crew. A word not said is said so on the world's own lines.
            self.activities.next = tree.next();
            if let Err(e) = self.activities.carry_track(
                tree,
                activity,
                ra.part,
                "souls:lowered",
                (ra.since, now),
                None,
                word,
            ) {
                eprintln!("worldd: a lowered part was not said lowered: {e}");
            }
            if let Err(e) = regrip(
                &mut self.activities,
                tree,
                activity,
                grips::RELEASED,
                None,
                word,
            ) {
                eprintln!("worldd: a lowered part's holds were not let go: {e}");
            }
            if let Some(asm) = self.asm.as_mut() {
                asm.ended(activity);
            }
            return Ok(true);
        }
        // Standing, raised into a slot: it slides there first, a sample a tick, at a set-in's pace (#5067).
        if let Some((bay, k, slot)) = ra.into {
            let starts = ra.slide.is_none();
            let (from, to, t0, t1) = ra.slide.unwrap_or_else(|| {
                let d = |a: i64, b: i64| i128::from(a - b).pow(2);
                let far = (d(p.x, slot.0.x) + d(p.y, slot.0.y) + d(p.z, slot.0.z)).isqrt();
                let span = crate::assembly::set_in_time(i64::try_from(far).unwrap_or(i64::MAX));
                ((p, q), slot, now, now + span)
            });
            // Its crew steps with it, as far as it slides, each over ground its body stands on: they stand where they
            // held it, beside its posts, when it is seated.
            if starts {
                let (dx, dz) = (to.0.x - from.0.x, to.0.z - from.0.z);
                let far = (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt();
                let speed = i64::try_from(far * 1_000_000 / i128::from((t1 - t0).max(1)))
                    .unwrap_or(PACE)
                    .max(1);
                let (Some(l), Some(f)) = (lf, ff) else {
                    ra.up = false;
                    ra.walking = false;
                    self.turned_back(tree, activity, ra, "souls:carrier-out-of-reach", now);
                    return Ok(false);
                };
                let carriers = ra.carriers(l, f)?;
                let goal = |at: Vec3| Vec3::new(at.x + dx, at.y, at.z + dz);
                let steps = carriers.map(|h| {
                    far > 0 && way_is_ground(c, town, ra.ground, h.body, h.feet, goal(h.feet))
                });
                if !slide_reaches(&carriers, from, to, &steps)?
                    || carriers
                        .iter()
                        .any(|h| c.carrying(h.body).is_some() || c.gliding_to(h.body).is_some())
                {
                    ra.up = false;
                    ra.walking = false;
                    self.turned_back(tree, activity, ra, "souls:carrier-out-of-reach", now);
                    return Ok(false);
                }
                let mut tracks = Vec::new();
                for (h, walk) in carriers.into_iter().zip(steps) {
                    if walk {
                        let track = Track {
                            link: None,
                            line: vec![super::root_at(c, h.body, goal(h.feet))?],
                            speed,
                            to: ra.ground,
                            arrive: None,
                            hold: false,
                        };
                        tracks.push((h.body, track));
                    }
                }
                for (body, track) in tracks {
                    c.carry_on(body, track)?;
                }
                ra.slide = Some((from, to, t0, t1));
            }
            // A slot can turn as well as translate. A carrier may also have
            // been unable to step with it. Judge both contacts at the real feet
            // before writing any sample, including the seating itself.
            let pose = if now < t1 {
                sim::activity::carry::between(from, to, (t0, t1), now)?
            } else {
                to
            };
            let reached = match (lf, ff) {
                (Some(l), Some(f)) => out_of_reach(&ra.carriers(l, f)?, pose).is_ok(),
                _ => false,
            };
            if !reached {
                let last = ra
                    .carry
                    .as_ref()
                    .and_then(|c| c.track.last())
                    .map_or(t0, |t| t.0.max(t0));
                ra.up = false;
                ra.walking = false;
                unslide(ra, last);
                self.turned_back(tree, activity, ra, "souls:carrier-out-of-reach", now);
                return Ok(false);
            }
            if let Some(carry) = ra.carry.as_mut() {
                carry.turn_to(tree, now, pose.0, pose.1)?;
                self.activities
                    .stream
                    .extend(carry.log.parts.drain(..).flatten());
            }
            if now < t1 {
                return Ok(false);
            }
            let asm = self
                .asm
                .as_mut()
                .ok_or_else(|| refusal("seating-off", "the world's kinds join no parts"))?;
            let put = asm.settle_into(
                tree,
                &self.activities,
                &mut self.mint,
                now,
                ra.by,
                activity,
                ra.part,
                (bay, k, to.0, to.1),
                ra.ground,
                ra.reach,
                &|b| class_radius(c, b),
            );
            match put {
                Ok(()) => ra.settling = true,
                Err(e) => {
                    eprintln!("worldd: {} was not seated as it stood: {e}", show(ra.part));
                    ra.up = false;
                    ra.walking = false;
                    unslide(ra, now);
                    self.turned_back(tree, activity, ra, "souls:raise-refused", now);
                }
            }
            return Ok(false);
        }
        // Standing: put on the ground at its foot with its crew holding it.
        let asm = self
            .asm
            .as_mut()
            .ok_or_else(|| refusal("seating-off", "the world's kinds join no parts"))?;
        let put = asm.settle(
            tree,
            &self.activities,
            &mut self.mint,
            now,
            ra.by,
            activity,
            ra.part,
            ra.ground,
            (p, q),
            ra.up,
            ra.reach,
            &|b| class_radius(c, b),
        );
        match put {
            Ok(()) => ra.settling = true,
            Err(e) => {
                eprintln!("worldd: {} was not stood up: {e}", show(ra.part));
                ra.up = false;
                ra.walking = false;
                self.turned_back(tree, activity, ra, "souls:raise-refused", now);
            }
        }
        Ok(false)
    }
}

#[cfg(test)]
mod out_tests {
    use super::*;

    const TICK: Micros = 50_000;

    /// The tick (counted from the wait's first, 0) at which a wait that starts at world time `start` is over, the
    /// clock standing at `clock` then.
    fn over_at(start: Micros, clock: Micros) -> i64 {
        let mut out = Out::default();
        let mut asked = 0;
        let n = (0..100_000)
            .find(|n| {
                out.tick(start + n * TICK, || {
                    asked += 1;
                    clock
                })
            })
            .expect("a wait always ends");
        assert_eq!(asked, 1, "the clock is read once, at the wait's first tick");
        n
    }

    /// #8305: on time a commit is waited for [`WAIT`] ticks, as it always was: over at the tick after them.
    #[test]
    fn i8305_on_time_a_commit_is_waited_for_its_ticks() {
        assert_eq!(over_at(1_000_000, 1_000_000), i64::from(WAIT));
        // A clock that reads behind the tick (never so on a served world) counts as on time.
        assert_eq!(over_at(1_000_000, 0), i64::from(WAIT));
    }

    /// #8305: in a world behind its clock the wait is over at the first tick that starts as long past where the clock
    /// stood as the wait's ticks last: here 30 s behind, 600 ticks more. A replay given the same reading (the
    /// recorder's `Late` input) ends it at the same tick; one without it ends it where a world on time would, 600
    /// ticks earlier: the input decides the tick.
    #[test]
    fn i8305_behind_its_clock_a_commit_is_waited_for_from_where_the_clock_stood() {
        let (start, behind) = (1_000_000, 30_000_000);
        let live = over_at(start, start + behind);
        assert_eq!(live, i64::from(WAIT) + behind / TICK);
        assert_eq!(over_at(start, start + behind), live, "replayed with it");
        assert_eq!(over_at(start, start), i64::from(WAIT), "replayed without");
        // The work had ten seconds of the clock: the tick it is given up at starts that long past it.
        assert_eq!(start + live * TICK, start + behind + i64::from(WAIT) * TICK);
    }

    /// A wait that ended (its commit back) and starts again reads the clock again.
    #[test]
    fn i8305_a_new_wait_reads_the_clock_again() {
        let mut out = Out::default();
        assert!(!out.tick(0, || 30_000_000));
        out.clear();
        let n = (1..100_000)
            .find(|n| out.tick(n * TICK, || n * TICK))
            .unwrap();
        assert_eq!(n, 1 + i64::from(WAIT), "on time now: its ticks and no more");
    }
}

#[cfg(test)]
pub(super) mod contact_tests {
    use super::*;
    use replica::ids::Scope;

    fn id(n: u64) -> Id {
        Id::new(Scope([1; 16]), n).unwrap()
    }

    /// The finishing hold of a part `half` its size in its own frame and `height` tall, raised with its lifter's hands
    /// near its top and its footer's near its foot: each hand slides along the part to where a standing part is held,
    /// never jumping in a tick, and a restart part way resumes from the published contacts and ends at the same holds.
    fn finishing_settles(half: Vec3, height: i64) {
        let from = Holds {
            load: id(1),
            phase: RAISE.to_owned(),
            since: 100,
            until: Some(100 + CONTACT_SETTLE),
            holds: vec![
                Hold {
                    body: id(2),
                    grip: "top".into(),
                    at: Vec3::ZERO,
                    hands: contact_pair(Vec3::new(half.x, 1_900_000, 0), height),
                },
                Hold {
                    body: id(3),
                    grip: "foot".into(),
                    at: Vec3::ZERO,
                    hands: contact_pair(Vec3::new(-half.x, 400_000, 0), height),
                },
            ],
        };
        assert_eq!(settled_contacts(&from, half, 0), from);
        let mut previous = from.clone();
        for elapsed in (50_000..=CONTACT_SETTLE).step_by(50_000) {
            let next = settled_contacts(&from, half, elapsed);
            for (a, b) in previous.holds.iter().zip(&next.holds) {
                for (p, q) in a.hands.iter().zip(b.hands) {
                    assert_eq!(
                        (p.x, p.z),
                        (q.x, q.z),
                        "hands stay on their side of the part"
                    );
                    assert!((p.y - q.y).abs() <= 50_000, "no contact jump in one tick");
                }
            }
            previous = next;
        }
        for hold in &previous.holds {
            assert_eq!(hold.hands.map(|p| p.y), grips::HOLD_HANDS);
        }
        let mid = settled_contacts(&from, half, 450_000);
        let restored = Holds::read(&Value::Map(mid.fields(id(4)).unwrap())).unwrap();
        assert_eq!(
            settled_contacts(&restored, half, 0),
            mid,
            "restart begins at the published contacts"
        );
        let finished = settled_contacts(&restored, half, CONTACT_SETTLE);
        assert_eq!(
            finished.holds, previous.holds,
            "restart reaches the same holds"
        );
    }

    #[test]
    fn finishing_contacts_stay_on_the_part_and_resume_without_a_jump() {
        finishing_settles(Vec3::new(609_500, 1_828_800, 38_000), 3_657_600);
    }

    /// #7757, racks first, never racks only: a deck beam (not a rack's part) raised by two, stood on its foot, from its
    /// own entry's size and raise: its finishing hold settles the same way.
    #[test]
    fn a_deck_beams_finishing_hold_settles_the_same_way() {
        let entry = replica::rules::json::parse(
            r#"{"format": "souls-entry/1", "kind": "test:deck_beam", "owner": "thing",
                "state": {"raise_crew": {"n": 29, "type": "int", "unit": "count", "default": 2,
                                         "audience": {"rule": "everyone"}}},
                "points": {"foot": {"at_mm": [0, 0, 0]}},
                "geometry": {"bounds_mm": [90, 3600, 140]}}"#,
        )
        .unwrap();
        let spec = Spec::of(&entry).expect("a raise");
        let half = Vec3::new(spec.half_width, spec.height / 2, spec.half_thick);
        finishing_settles(half, spec.height);
    }

    /// A finishing hold of two holders (ids 2 and 3) of part 1, its contacts as they are when the raise ends.
    fn finishing() -> (Finishing, Vec3) {
        let half = Vec3::new(609_500, 1_828_800, 38_000);
        let hold = |body: u64, x: i64, y: i64| Hold {
            body: id(body),
            grip: "g".into(),
            at: Vec3::ZERO,
            hands: contact_pair(Vec3::new(x, y, 0), 3_657_600),
        };
        let from = Holds {
            load: id(1),
            phase: RAISE.to_owned(),
            since: 100,
            until: Some(100 + CONTACT_SETTLE),
            holds: vec![hold(2, half.x, 1_900_000), hold(3, -half.x, 400_000)],
        };
        (Finishing::new(from, Some(100)), half)
    }

    /// #7757: a finishing hold goes on only while its crew's contacts are the ones it last wrote and a holder is left.
    /// Another act's contacts (a lower, a put, a leave) or every holder gone drops it, writing nothing; one holder gone,
    /// it goes on for the other.
    #[test]
    fn a_finishing_hold_is_dropped_once_its_contacts_are_not_its_own() {
        let ok = |_: &Hold| Ok(());
        let both = [id(2), id(3)];
        let (mut f, half) = finishing();
        let mut lowered = f.last.clone();
        lowered.phase = LOWER.to_owned();
        assert_eq!(
            finish_step(&mut f, Some(&lowered), &both, half, &ok, 200),
            FinishStep::Drop
        );
        let (mut f, half) = finishing();
        assert_eq!(
            finish_step(&mut f, None, &both, half, &ok, 200),
            FinishStep::Drop
        );
        let (mut f, half) = finishing();
        let last = f.last.clone();
        assert_eq!(
            finish_step(&mut f, Some(&last), &[], half, &ok, 200),
            FinishStep::Drop
        );
        let (mut f, half) = finishing();
        let last = f.last.clone();
        let FinishStep::Write(next, false) =
            finish_step(&mut f, Some(&last), &[id(2)], half, &ok, 200)
        else {
            panic!("one holder left goes on");
        };
        assert_eq!(
            next.holds.iter().map(|h| h.body).collect::<Vec<_>>(),
            [id(2)]
        );
        // A leaver's hold dropped from the node (as a leave does): the other's slides on from where it was.
        let (mut f, half) = finishing();
        let mut left = f.last.clone();
        left.holds.retain(|h| h.body == id(2));
        left.since = 150;
        left.until = None;
        let FinishStep::Write(next, false) =
            finish_step(&mut f, Some(&left), &[id(2)], half, &ok, 200)
        else {
            panic!("the one left slides on");
        };
        assert_eq!(next.holds.len(), 1);
        assert_eq!(next.holds[0].body, id(2));
        assert_ne!(next.holds[0].hands, left.holds[0].hands, "it moved on");
        // The same holds otherwise changed (moved, not dropped) are not its own.
        let (mut f, half) = finishing();
        let mut moved = f.last.clone();
        moved.holds.retain(|h| h.body == id(2));
        moved.holds[0].hands[0].y += 1;
        assert_eq!(
            finish_step(&mut f, Some(&moved), &[id(2)], half, &ok, 200),
            FinishStep::Drop
        );
    }

    /// #7757: a holder out of reach of the next contacts stops the slide: nothing is written, the reason is said on the
    /// first tick, and once in reach again it goes on. Past [`FINISH_STALL`] ticks it is held at the contacts it last
    /// wrote, with why: a stalled finish always ends, safe.
    #[test]
    fn a_stalled_finish_says_why_and_ends_held_where_it_was() {
        let out = |h: &Hold| {
            if h.body == id(3) {
                Err(refusal("part.grip-out-of-reach", "too far"))
            } else {
                Ok(())
            }
        };
        let both = [id(2), id(3)];
        let (mut f, half) = finishing();
        let last = f.last.clone();
        assert!(matches!(
            finish_step(&mut f, Some(&last), &both, half, &out, 200),
            FinishStep::Wait(r, true) if r.name == "part.grip-out-of-reach"
        ));
        assert!(matches!(
            finish_step(&mut f, Some(&last), &both, half, &out, 250),
            FinishStep::Wait(_, false)
        ));
        let ok = |_: &Hold| Ok(());
        // It goes on from where it stopped (100 µs into its slide at 200), its clock stood still while it waited.
        let FinishStep::Write(resumed, false) =
            finish_step(&mut f, Some(&last), &both, half, &ok, 300)
        else {
            panic!("in reach again, it goes on");
        };
        assert_eq!(f.stalled, 0, "in reach again, it goes on");
        assert_eq!(
            resumed.holds,
            settled_contacts(&last, half, 100).holds,
            "no jump by the time it waited"
        );
        assert_eq!(
            resumed.until,
            Some(200 + CONTACT_SETTLE),
            "its end moved on by the wait"
        );
        let mut step = FinishStep::Drop;
        for k in 0..=FINISH_STALL {
            step = finish_step(&mut f, Some(&last), &both, half, &out, 400 + i64::from(k));
        }
        let FinishStep::Hold(held, r) = step else {
            panic!("held past the bound: {step:?}");
        };
        assert_eq!(r.name, "part.grip-out-of-reach");
        assert_eq!(held.phase, grips::HELD);
        assert_eq!(held.until, None);
        assert_eq!(held.holds, last.holds, "held where its contacts last were");
    }

    #[test]
    fn neither_worker_is_sent_beyond_reach_to_clear_the_post() {
        use replica::kinds::sizes::Size::{Giant, Large};
        let pair = [(id(1), Large), (id(2), Large)];
        check_sides(&pair).unwrap();
        for i in [0, 1] {
            let mut crew = pair;
            crew[i].1 = Giant;
            let r = check_sides(&crew).unwrap_err();
            assert_eq!(r.name, "part.grip-out-of-reach");
            assert!(r.detail.starts_with(&show(pair[i].0)));
            assert!(r.detail.contains("another worker"));
        }
    }

    #[test]
    fn both_ends_of_a_raise_keep_their_body_clear_and_both_hands_in_reach() {
        use replica::kinds::sizes::Size::{Large, Medium, Standard};
        for height in [2_438_000, 3_658_000] {
            let spec = Spec {
                height,
                half_width: 609_500,
                half_thick: 38_000,
                crew: 2,
                symmetric: true,
            };
            let lie = Quat::new(759_250_125, 759_250_125, 0, 0).unwrap();
            for side in [1, -1] {
                let geo = Raise::up(
                    spec,
                    Vec3::new(0, spec.half_thick, 0),
                    lie,
                    Vec3::new(side * M, 0, height),
                )
                .unwrap();
                for (lifter, footer) in [
                    (Standard, Standard),
                    (Medium, Medium),
                    (Large, Medium),
                    (Medium, Large),
                ] {
                    for (mut r, end) in [(height, 0), (0, height)] {
                        let mut walk = r;
                        for _ in 0..400 {
                            let feet = [geo.lifter_for(walk, lifter), geo.footer_for(footer)];
                            let want = if (end - walk).abs() <= NEAR {
                                end
                            } else {
                                walk
                            };
                            let next = spec.toward(r, want);
                            for sample in [r, next] {
                                let grips = geo.holds(sample).unwrap();
                                for (j, size) in [lifter, footer].into_iter().enumerate() {
                                    let distance = feet[j].x.abs() - spec.half_width;
                                    assert!(
                                        distance
                                            > (size.radius_mm() + sim::ground::CUT_ROOM + 1) * 1000
                                    );
                                    assert_eq!(
                                        feet[j].x.signum(),
                                        if j == 0 { side } else { -side }
                                    );
                                    let carrier = Carrier {
                                        body: id(j as u64 + 2),
                                        feet: feet[j],
                                        reach: 1_950_000,
                                        grip: grips[j],
                                        hands: Some(contact_pair(grips[j], height)),
                                    };
                                    out_of_reach(&[carrier], geo.node(sample).unwrap()).unwrap();
                                }
                            }
                            if next == end {
                                r = next;
                                break;
                            }
                            r = next;
                            let step = PACE * sim::activity::carry::HOIST_TICK / M;
                            walk += (end - walk).clamp(-step, step);
                        }
                        assert_eq!(r, end);
                    }
                }
            }
        }
    }

    #[test]
    fn a_slot_turn_can_put_the_footer_out_of_reach_even_without_translation() {
        let grip = Vec3::new(-609_500, 400_000, 0);
        let foot = |x| Carrier {
            body: id(3),
            feet: Vec3::new(x, 0, 250_000),
            grip,
            reach: 1_950_000,
            hands: Some(contact_pair(grip, 3_658_000)),
        };
        let origin = (Vec3::ZERO, Quat::IDENTITY);
        let reaches = |x, angle| {
            slide_reaches(
                &[foot(x)],
                origin,
                (Vec3::ZERO, Quat::from_yaw_mdeg(angle).unwrap()),
                &[false],
            )
            .unwrap()
        };
        let shifted = (Vec3::new(150_000, 0, 0), Quat::IDENTITY);
        assert!(slide_reaches(&[foot(-1_189_500)], origin, shifted, &[true]).unwrap());
        assert!(!slide_reaches(&[foot(-1_189_500)], origin, shifted, &[false]).unwrap());
        assert!(reaches(-1_249_500, 0));
        for side in [-1, 1] {
            assert!(reaches(-1_189_500, side * 5000));
        }
        // The old wider stance fails already at five degrees. Even a closer
        // stance must refuse the larger turn before anyone takes a step.
        for (x, angle) in [(-1_249_500, 5000), (-1_189_500, 14_000)] {
            assert_ne!(reaches(x, angle), reaches(x, -angle));
        }
    }

    #[test]
    fn raise_contact_pair_checks_the_upper_hand_before_accepting() {
        let p = Vec3::new(0, 1_900_000, 0);
        let carrier = Carrier {
            body: id(2),
            feet: Vec3::new(420_000, 0, 0),
            reach: 1_950_000,
            grip: p,
            hands: Some(contact_pair(p, 3_657_600)),
        };
        assert_eq!(
            out_of_reach(&[carrier], (Vec3::ZERO, Quat::IDENTITY))
                .unwrap_err()
                .name,
            "part.grip-out-of-reach"
        );
    }
}
