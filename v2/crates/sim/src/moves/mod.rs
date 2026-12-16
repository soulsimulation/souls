//! Running moves (Engine v2 B2, #2681): a move is data (`replica::moves::Move`), and the engine runs it on timers
//! alone. No code here names a move.
//!
//! - **A claim through the controller.** Starting a move is a driver on the body (B1's [`Controller::claim`]) with the
//!   move's own claims, blocks and cancels, so a refusal is T9's by name and nothing else moves the body. The move is
//!   set on each resource it holds ([`Part::Move`]), and ending it, however it ends, releases the driver: those parts
//!   go back to neutral.
//! - **Reach first.** Before any claim, the distance from the effector to the thing's contact point is asked of the
//!   geometry ([`Reach`]): one distance, no limbs solved, from the hand or from the named tip of a tool held in it
//!   ([`Reach::tip`], B4). Beyond the move's reach it is refused `out-of-reach` with the
//!   distance and the reach, and where to stand to reach it when the geometry knows a place ([`Reach::stand_within`],
//!   `; next: stand at (x, z) mm`, #8187), or why none ([`Reach::no_stand`], #8530: no place within reach, refused
//!   [`NO_PLACE_TO_STAND`]; in a slot, rise first), and nothing changes. At contact the distance is asked again; beyond reach then, the move
//!   is cancelled `out-of-reach`.
//! - **Seen from afar** (#5063). A move that aims ([`Effector::Aim`]: a look, a point) at a thing the body sees
//!   ([`Reach::seen`]) beyond its reach but within [`SIGHT`] is made from afar: it starts as any other, its words say
//!   so ([`Moves::afar`]), and at contact the thing must still be seen within sight. A thing it does not see (in a
//!   closed container, which [`Reach::aimed`] does not name; behind a wall; past [`SIGHT`]) is refused `out-of-reach`
//!   as before, its words saying which. The body faces the thing by the turn a move toward a thing already makes.
//! - **One timer per phase end**, in K9's due list, keyed by the move's instance. Nothing polls: a tick with moves in
//!   progress and none at a phase boundary costs the due list's one look at its first key.
//! - **Cancelled by a claim.** A later claim that takes the move's resources ends its driver (T9 rule 4). The move
//!   learns it when its next phase timer fires and ends as `claim-taken` then; [`Moves::cancel`] ends one at once.
//!
//! Not here: contact with a body (B6), seats (B3), holding (B4, `crate::slots`), the beat (B8), a move waiting for its resource.

use std::collections::BTreeMap;
use std::path::Path;

use replica::bodies::{Class, Want};
use replica::effects::{Refusal, fixture_bytes};
use replica::encode::{Name, decode};
use replica::ids::{Id, Minter};
use replica::moves::{Effector, Ended, Library, Move, MoveRecord};
use replica::time::Micros;

use crate::controller::{Controller, Driver, Part};
use crate::timers::{DueList, Key, Timer};
use replica::world_model::show;

type R<T> = Result<T, Refusal>;

fn refuse<T>(name: &'static str, detail: impl Into<String>) -> R<T> {
    Err(Refusal {
        name,
        detail: detail.into(),
    })
}

fn name(s: &'static str) -> Name {
    Name::new(s).unwrap_or_else(|| unreachable!("a literal name"))
}

/// How far a body sees a thing an aimed move is made at from afar (#5063), µm: the client's sight by day outdoors
/// (soul's `src/view/sight.mjs`, `sightRange`), past which it makes out nothing.
pub const SIGHT: i64 = 60_000_000;

/// A side of a body: the hand on it (P4e R3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    /// The hand on this side, as a body's family names it.
    pub fn hand(self) -> Name {
        match self {
            Side::Left => name("souls:hand-left"),
            Side::Right => name("souls:hand-right"),
        }
    }
}

/// The geometry's answer to the one question a move asks: the straight distance, µm, from `body`'s effector (`limb`
/// is the resource the move holds, for [`Effector::Held`] and [`Effector::HeldPoint`]) to the point named `point` of
/// the thing `target`, or none when either is unknown. The N lane answers it; the engine solves no limbs.
pub trait Reach {
    fn distance(
        &self,
        body: Id,
        effector: &Effector,
        limb: Option<&Name>,
        target: Id,
        point: &Name,
    ) -> Option<i64>;

    /// The named tip of the tool `body` holds in `limb`, if it holds one (B4, #2739). A move that reaches with the
    /// hand ([`Effector::Held`]) then reaches from that tip: a held tool lengthens the hand. The N lane answers it.
    fn tip(&self, _body: Id, _limb: &Name) -> Option<Name> {
        None
    }

    /// The thing `body`'s move at `point` aims at, when the point stands for one (C23: a form's thing argument, as
    /// worldd binds it). The record viewers read names it, not the form's own node, so the page turns the body
    /// toward it (#4330).
    fn aimed(&self, _body: Id, _point: &Name) -> Option<Id> {
        None
    }

    /// #8300: where on `target` its point `point` is, in its frame, µm, now and once its fields `sets` (by number) take
    /// those values: None unless the point rides a moving part of it.
    fn touch(
        &self,
        _target: Id,
        _point: &Name,
        _sets: &[(u64, replica::encode::Value)],
    ) -> Option<(replica::pose::Vec3, replica::pose::Vec3)> {
        None
    }

    /// #8300: each body standing where a moving part of `target` would sweep if its fields `sets` (by number) took
    /// those values (a door's leaf as it opens), with the place nearest it, across x and z of the floor it stands on, that is clear of the sweep. Empty when nothing would sweep, or the world does not say.
    fn in_swing(
        &self,
        _body: Id,
        _target: Id,
        _sets: &[(u64, replica::encode::Value)],
    ) -> Vec<(Id, [i64; 2])> {
        Vec::new()
    }

    /// Whether `body` sees thing `thing` (#5063): nothing between them hides it. An aimed move at a thing it sees
    /// beyond the move's reach, within [`SIGHT`], is made from afar. The N lane answers it; none is seen otherwise.
    fn seen(&self, _body: Id, _thing: Id) -> bool {
        false
    }

    /// Which side of `body` the thing its aimed move at `point` of `target` aims at lies on (P4e R3): an aimed move
    /// takes the free hand on that side. None: straight ahead or behind, or not known. The N lane answers it.
    fn side(&self, _body: Id, _target: Id, _point: &Name) -> Option<Side> {
        None
    }

    /// Where the point `point` of `target` lies from `body`'s feet, on the level (x and z of the frame the body moves
    /// in), µm, and how far the body's edge is from its feet (its class's radius, from which a hand reaches, as
    /// [`Reach::distance`] measures): what a move that goes round its contact goes round (`Move::round`, #7374), its
    /// reach measured to that point alone. None: not known, and the round is not taken. The N lane answers it.
    fn round(&self, _body: Id, _target: Id, _point: &Name) -> Option<([i64; 2], i64)> {
        None
    }

    /// Where `body` may stand to make a move of reach `reach` (µm) at the point `point` of `target` (#8187): a place a
    /// body may stand on, the nearest by its walk from where it stands, on the open ground's plan (x and z, µm), as a walk
    /// to a point takes it. A move refused `out-of-reach` names it, so the walk there and the move again are done. None:
    /// no such place is known. The N lane answers it.
    fn stand_within(&self, _body: Id, _target: Id, _point: &Name, _reach: i64) -> Option<[i64; 2]> {
        None
    }

    /// Why no place to stand is named ([`Reach::stand_within`] gave none) for a move of reach `reach` at the point
    /// `point` of `target` (#8530), asked only then: the body is in a slot, no place a body may stand lies within
    /// reach of the point, or the nearest such place is not joined on foot to where the body stands. None: not
    /// known, and the words say nothing more. The N lane answers it.
    fn no_stand(&self, _body: Id, _target: Id, _point: &Name, _reach: i64) -> Option<NoStand> {
        None
    }
}

/// Why a move out of reach names no place to stand (#8530, [`Reach::no_stand`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoStand {
    /// The body is in a slot (seated, lying, standing in a place): it rises before it walks anywhere.
    InSlot,
    /// No place a body may stand lies within reach of the point (over water, high on a wall): refused
    /// [`NO_PLACE_TO_STAND`].
    NoPlace,
    /// The nearest place within reach of the point is not joined on foot to where the body stands.
    NotJoined,
}

/// The refusal of a move whose point no place a body may stand reaches (#8530): the name the world's start gives a
/// form whose walk point no body reaches (worldd's `no_reach`), so a client reads both alike.
pub const NO_PLACE_TO_STAND: &str = "no-place-to-stand";

/// The effector a move reaches with: the hand's, or the named tip of a tool held in it.
fn effector(mv: &Move, geo: &impl Reach, body: Id, limb: Option<&Name>) -> Effector {
    match (&mv.effector, limb.and_then(|l| geo.tip(body, l))) {
        (Effector::Held, Some(tip)) => Effector::HeldPoint(tip),
        (e, _) => e.clone(),
    }
}

/// The reach check of `mv` from what it holds (`holds`, the hand first) to `target`, before any claim: `reach-unknown`,
/// `out-of-reach`, or the thing it is made at from afar and its words (#5063). With `place`, an `out-of-reach` of a
/// hand or a foot names where to stand to reach it ([`Reach::stand_within`], #8187): asked once, of the refusal that is
/// answered; an aimed move (a look, a point, a wave) names none.
fn measure(
    mv: &Move,
    geo: &impl Reach,
    body: Id,
    holds: &[Name],
    target: Id,
    place: bool,
) -> R<Option<(Id, String)>> {
    let limb = holds.first();
    let reach_from = effector(mv, geo, body, limb);
    let Some(d) = geo.distance(body, &reach_from, limb, target, &mv.contact) else {
        return refuse(
            "reach-unknown",
            format!(
                "{}: {} of {}",
                mv.name.as_str(),
                mv.contact.as_str(),
                replica::world_model::show(target)
            ),
        );
    };
    // The answer's words (#5019 follow-up): how far, in whole mm rounded up, and the reach, so an agent and a bench
    // can tell a far target from a reach measured wrong; a move at a thing argument names that thing. A thing
    // argument the world does not name (in a closed container, `Reach::aimed`) is not measured aloud either.
    if d <= mv.reach {
        return Ok(None);
    }
    let (name, reach) = (mv.name.as_str(), mv.reach / 1000);
    let mm = d.saturating_add(999) / 1000;
    let aimed = geo.aimed(body, &mv.contact);
    let at_arg = mv.contact.as_str() == crate::reach::AT_ARG;
    // #5063: the thing an aimed move looks at, unless the world does not name it (in a closed container).
    let thing = aimed.or((!at_arg).then_some(target));
    let aims = mv.effector == Effector::Aim;
    let seen = thing.filter(|&t| aims && d <= SIGHT && geo.seen(body, t));
    // #8187: where to stand to reach it, asked only of a refusal answered, of a move made with a hand or a foot, unless
    // the world does not name the thing (in a closed container).
    // #8530: when none is found, why: the refusal says so, and what to do instead where there is something.
    let mut code = "out-of-reach";
    let mut next = || {
        match thing {
        Some(_) if place && !aims => match geo.stand_within(body, target, &mv.contact, mv.reach) {
            Some([x, z]) => format!("; next: stand at ({}, {}) mm", x / 1000, z / 1000),
            None => match geo.no_stand(body, target, &mv.contact, mv.reach) {
                Some(NoStand::InSlot) => {
                    "; measured from the place it is in; next: rise, then ask again".to_owned()
                }
                Some(NoStand::NoPlace) => {
                    code = NO_PLACE_TO_STAND;
                    "; no place a body may stand is within reach of it".to_owned()
                }
                Some(NoStand::NotJoined) => {
                    "; the nearest place within reach of it is not joined on foot to where it stands".to_owned()
                }
                None => String::new(),
            },
        },
        _ => String::new(),
    }
    };
    let about = match aimed {
        Some(t) => format!("{mm} mm to {}, reach {reach} mm", show(t)),
        None if at_arg => format!("beyond its reach of {reach} mm"),
        None => format!(
            "{mm} mm to {} of {}, reach {reach} mm",
            mv.contact.as_str(),
            show(target)
        ),
    };
    match seen {
        Some(t) => Ok(Some((t, format!("{name}: from afar, {about}")))),
        // Unseen: past sight, or hidden from where the body stands (behind a wall, on another floor).
        None if aims && thing.is_some() => {
            let why = if d > SIGHT {
                format!("sight {} mm", SIGHT / 1000)
            } else {
                "not in sight".to_owned()
            };
            let words = format!("{name}: {about}, {why}{}", next());
            refuse(code, words)
        }
        None => {
            let words = format!("{name}: {about}{}", next());
            refuse(code, words)
        }
    }
}

/// #5608: `mv`'s claims steered to an empty hand ([`crate::slots::hands::steer`]), when it claims one hand and reaches
/// with it or aims it, the hand it gets today (the hand in `today`, what it would hold) is not one of `empty`, and one
/// of `empty` is a hand of the body no running move holds: the one on the target's side for an aimed move (P4e R3),
/// else the first. None otherwise, and for a move that reaches from the tip of a tool held in today's hand or from a
/// held point ([`Effector::HeldPoint`]), which uses what that hand holds. A hand an activity holds (a crew's carry)
/// is held by a running move, so it is never given.
fn to_empty(
    mv: &Move,
    geo: &impl Reach,
    claims: &replica::bodies::Body,
    body: Id,
    target: Id,
    today: &[Name],
    empty: &[Name],
) -> Option<replica::bodies::SkillShape> {
    let one_hand = Want::One(Class::Manipulator);
    if mv.uses_held
        || !matches!(mv.effector, Effector::Held | Effector::Aim)
        || mv.claims.iter().filter(|w| **w == one_hand).count() != 1
    {
        return None;
    }
    let hands: Vec<&Name> = claims
        .family()
        .resources
        .iter()
        .filter(|r| r.class == Class::Manipulator)
        .map(|r| &r.name)
        .collect();
    let now = today.iter().find(|h| hands.contains(h))?;
    if empty.contains(now) || (mv.effector == Effector::Held && geo.tip(body, now).is_some()) {
        return None;
    }
    let free: Vec<&Name> = empty
        .iter()
        .filter(|h| hands.contains(h) && claims.holder(h).is_none())
        .collect();
    let side = match mv.effector {
        Effector::Aim => geo.side(body, target, &mv.contact).map(Side::hand),
        _ => None,
    };
    let hand = free
        .iter()
        .find(|h| side.as_ref() == Some(**h))
        .or(free.first())?;
    Some(crate::slots::hands::steer(mv, &[(*hand).clone()]).shape())
}

/// A move's number, unique in [`Moves`].
pub type Instance = u64;

/// What a timer firing did to a move.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fired {
    /// Phase `phase` began; at phase 1 that instant is contact.
    Phase { instance: Instance, phase: usize },
    /// The last phase ended; the move released what it held. The record has `ended` set.
    Done(MoveRecord),
    /// The move was cancelled at this boundary (`claim-taken`, `out-of-reach`); it released what it held.
    Cancelled(MoveRecord),
}

struct Live {
    mv: Move,
    driver: Driver,
    phase: usize,
    timer: Key,
    record: MoveRecord,
    /// The thing a move made from afar aims at and its words ([`Moves::afar`]).
    afar: Option<(Id, String)>,
}

/// Every move in progress, with the due list's timers that end their phases.
#[derive(Default)]
pub struct Moves {
    live: BTreeMap<Instance, Live>,
    by_timer: BTreeMap<Id, Instance>,
    last: Instance,
}

/// Reads every `.diag` move in `dir`, in file order: the engine's moves come from data.
pub fn load(dir: &Path) -> Result<Vec<Move>, String> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "diag"))
        .collect();
    files.sort();
    files
        .iter()
        .map(|f| {
            let at = |e: String| format!("{}: {e}", f.display());
            let text = std::fs::read_to_string(f).map_err(|e| at(e.to_string()))?;
            let bytes = fixture_bytes(&text).map_err(|r| at(r.to_string()))?;
            let v = decode(&bytes).map_err(|r| at(r.to_string()))?.value;
            Move::from_value(&v).map_err(|r| at(r.to_string()))
        })
        .collect()
}

/// Reads every `souls-move/1` entry (`.json`) in `dir`, in file order, into a library by hash (F13, #3383): at world
/// start the engine's moves are content's (`content/moves`). A bad entry is refused, named with its file, and the rest
/// load.
pub fn library(dir: &Path) -> Result<(Library, Vec<String>), String> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .map_err(|e| format!("{}: {e}", dir.display()))?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "json"))
        .collect();
    files.sort();
    let texts = files
        .iter()
        .map(|f| {
            let text = std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
            let label = f
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned();
            Ok((label, text))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let sources: Vec<(&str, &str)> = texts
        .iter()
        .map(|(l, t)| (l.as_str(), t.as_str()))
        .collect();
    let mut lib = Library::new();
    let refused = lib
        .load(&sources)
        .into_iter()
        .map(|(l, r)| format!("{l}: {r}"))
        .collect();
    Ok((lib, refused))
}

fn timer_name() -> Name {
    name("souls:move-phase")
}

impl Moves {
    pub fn new() -> Moves {
        Moves::default()
    }

    /// Moves in progress.
    pub fn len(&self) -> usize {
        self.live.len()
    }

    pub fn is_empty(&self) -> bool {
        self.live.is_empty()
    }

    /// The record of move `instance` in progress.
    pub fn record(&self, instance: Instance) -> Option<&MoveRecord> {
        self.live.get(&instance).map(|l| &l.record)
    }

    /// Writes on move `instance`'s record where and when the carry its contact began lands ([`MoveRecord::land`], #6951).
    pub fn land(&mut self, instance: Instance, at: replica::moves::Landing) {
        if let Some(l) = self.live.get_mut(&instance) {
            l.record.land = Some(at);
        }
    }

    /// Writes on move `instance`'s record where on its thing its contact is, as it begins and as it ends
    /// ([`MoveRecord::touch`], #8300).
    pub fn touch(&mut self, instance: Instance, touch: replica::moves::Touch) {
        if let Some(l) = self.live.get_mut(&instance) {
            l.record.touch = Some(touch);
        }
    }

    /// Writes on move `instance`'s record the line of holds it climbs and its contacts ([`MoveRecord::holds`], #7373).
    pub fn hold_line(&mut self, instance: Instance, line: replica::moves::HoldLine) {
        if let Some(l) = self.live.get_mut(&instance) {
            l.record.holds = Some(line);
        }
    }

    /// The move a timer the due list handed back belongs to, before [`Moves::fire`] runs it.
    pub fn instance_of(&self, t: &Timer) -> Option<Instance> {
        self.by_timer.get(&t.id).copied()
    }

    /// The words of move `instance` in progress when it was made from afar (#5063): an aimed move at a thing seen
    /// beyond its reach (`look: from afar, 30000 mm to 05:12, reach 20000 mm`).
    pub fn afar(&self, instance: Instance) -> Option<&str> {
        self.live
            .get(&instance)
            .and_then(|l| l.afar.as_ref().map(|(_, w)| w.as_str()))
    }

    /// The controller driver move `instance` in progress holds its resources under.
    pub fn driver(&self, instance: Instance) -> Option<Driver> {
        self.live.get(&instance).map(|l| l.driver)
    }

    /// Starts `mv` on `body` toward point `mv.contact` of `target` at `now`, all or none: the reach is asked first
    /// (`out-of-reach`, `reach-unknown`), then the claim is made through the controller (T9's refusals by name), the
    /// move set on each resource it holds, and its first phase's end set as a timer (`id-counter-exhausted`).
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        c: &mut Controller,
        due: &mut DueList,
        mint: &mut Minter,
        geo: &impl Reach,
        body: Id,
        mv: &Move,
        target: Id,
        now: Micros,
    ) -> R<Instance> {
        self.start_with_empty(c, due, mint, geo, body, mv, target, now, &[])
    }

    /// [`Moves::start`], where `empty` are `body`'s hands that hold nothing (#5608, as B4's
    /// [`crate::slots::hands::free_hands`] reads them). A move that claims one hand and reaches with it or aims it
    /// ([`Effector::Held`], [`Effector::Aim`]), when the hand it gets today holds something, is given one of them that
    /// no running move holds, the one on its target's side first ([`to_empty`]), if it is accepted so; else the hand it
    /// gets today. Nothing accepted with today's hand is refused. A one-hand move that reaches with its hand
    /// ([`Effector::Held`]) and names a hand as its contact (a handshake's `hand_right`) first asks for that hand, when
    /// no running move holds it and it is one of `empty`.
    #[allow(clippy::too_many_arguments)]
    pub fn start_with_empty(
        &mut self,
        c: &mut Controller,
        due: &mut DueList,
        mint: &mut Minter,
        geo: &impl Reach,
        body: Id,
        mv: &Move,
        target: Id,
        now: Micros,
        empty: &[Name],
    ) -> R<Instance> {
        let mut shape = mv.shape();
        let Some(claims) = c.claims(body) else {
            return refuse("body-unknown", replica::world_model::show(body));
        };
        // An aimed move with one hand takes the free hand on its target's side (P4e R3); else the first free, as before.
        let one_hand = Want::One(Class::Manipulator);
        if mv.effector == Effector::Aim
            && shape.claims.iter().filter(|w| **w == one_hand).count() == 1
            && let Some(side) = geo.side(body, target, &mv.contact)
        {
            let hand = side.hand();
            let has = claims.family().resources.iter().any(|r| r.name == hand);
            if has
                && claims.holder(&hand).is_none()
                && let Some(w) = shape.claims.iter_mut().find(|w| **w == one_hand)
            {
                *w = Want::Named(hand);
            }
        }
        // #7374: a move that goes round its contact holds it with the hand on the round's side, when that hand is free.
        if let Some(round) = &mv.round
            && shape.claims.iter().filter(|w| **w == one_hand).count() == 1
        {
            let hand = match round.side {
                replica::moves::RoundSide::Left => Side::Left.hand(),
                replica::moves::RoundSide::Right => Side::Right.hand(),
            };
            if claims.family().resources.iter().any(|r| r.name == hand)
                && claims.holder(&hand).is_none()
                && let Some(w) = shape.claims.iter_mut().find(|w| **w == one_hand)
            {
                *w = Want::Named(hand);
            }
        }
        // #5608: a move that reaches with its hand (not aimed, not from a held point) takes the hand its content names
        // as its contact (a handshake's `hand_right`) when no running move holds it and it is one of `empty`; else, as
        // with none known empty (both hands full, [`Moves::start`]), the first free as before, then an empty one
        // ([`to_empty`]).
        let declared = (mv.effector == Effector::Held)
            .then(|| mv.contact.clone())
            .filter(|h| [Side::Left.hand(), Side::Right.hand()].contains(h));
        if let Some(hand) = declared
            && shape.claims.iter().filter(|w| **w == one_hand).count() == 1
            && claims.family().resources.iter().any(|r| r.name == hand)
            && claims.holder(&hand).is_none()
            && empty.contains(&hand)
            && let Some(w) = shape.claims.iter_mut().find(|w| **w == one_hand)
        {
            *w = Want::Named(hand);
        }
        // #7243: a move made with what the hand holds (`uses_held`: a toast raises what is held) takes a hand that holds a
        // thing, one not of `empty`, when no running move holds it; with none, the first free as before. It is never
        // given an empty hand in its place ([`to_empty`]).
        let holding = claims
            .family()
            .resources
            .iter()
            .filter(|r| r.class == Class::Manipulator && r.slot.is_some())
            .map(|r| &r.name)
            .find(|h| !empty.contains(h) && claims.holder(h).is_none())
            .cloned();
        if mv.uses_held
            && !empty.is_empty()
            && let Some(hand) = holding
            && shape.claims.iter().filter(|w| **w == one_hand).count() == 1
            && let Some(w) = shape.claims.iter_mut().find(|w| **w == one_hand)
        {
            *w = Want::Named(hand);
        }
        let mut holds = claims.plan(Driver::MAX, &shape)?.holds;
        // #5608: an empty hand, when the move is accepted with it; else today's hand, asked as before.
        let steered = to_empty(mv, geo, claims, body, target, &holds, empty).and_then(|s| {
            let h = claims.plan(Driver::MAX, &s).ok()?.holds;
            let afar = measure(mv, geo, body, &h, target, false).ok()?;
            Some((s, h, afar))
        });
        let afar = match steered {
            Some((s, h, afar)) => {
                shape = s;
                holds = h;
                afar
            }
            None => measure(mv, geo, body, &holds, target, true)?,
        };
        let id = mint.mint().map_err(|e| Refusal {
            name: "id-counter-exhausted",
            detail: e.to_string(),
        })?;
        let driver = c.claim(body, &shape)?;
        let record = MoveRecord::planned(mv, body, holds, target, now);
        let first = record.ends[0];
        let set = record
            .limbs
            .iter()
            .try_for_each(|r| c.set(body, driver, Part::Move(r.clone(), Some(mv.name.clone()))))
            .and_then(|()| {
                due.set(Timer {
                    node: body,
                    id,
                    due: first,
                    name: timer_name(),
                })
            });
        if let Err(r) = set {
            let _ = c.release(body, driver);
            return Err(r);
        }
        self.last += 1;
        let n = self.last;
        self.by_timer.insert(id, n);
        self.live.insert(
            n,
            Live {
                mv: mv.clone(),
                driver,
                phase: 0,
                timer: (first, id),
                record,
                afar,
            },
        );
        Ok(n)
    }

    fn end(
        &mut self,
        c: &mut Controller,
        n: Instance,
        at: Micros,
        how: Name,
    ) -> Option<MoveRecord> {
        let mut l = self.live.remove(&n)?;
        self.by_timer.remove(&l.timer.1);
        let _ = c.release(l.record.body, l.driver);
        l.record.ended = Some(Ended { at, how });
        Some(l.record)
    }

    /// Ends move `instance` now, as `how`: its timer cleared and its driver released.
    pub fn cancel(
        &mut self,
        c: &mut Controller,
        due: &mut DueList,
        instance: Instance,
        at: Micros,
        how: Name,
    ) -> Option<MoveRecord> {
        let key = self.live.get(&instance)?.timer;
        due.cancel(key);
        self.end(c, instance, at, how)
    }

    /// Ends move `instance` now, `released`: how a move in its held phase ends (a member lets go and leaves its
    /// activity). A move not yet holding is ended the same way. Its timer, if any, is cleared and its driver released.
    pub fn release(
        &mut self,
        c: &mut Controller,
        due: &mut DueList,
        instance: Instance,
        at: Micros,
    ) -> Option<MoveRecord> {
        self.cancel(c, due, instance, at, name("released"))
    }

    /// Whether move `instance` is in its held phase.
    pub fn holding(&self, instance: Instance) -> bool {
        self.live
            .get(&instance)
            .is_some_and(|l| l.mv.phases.get(l.phase).is_some_and(|p| p.held))
    }

    /// Runs a timer the due list handed back, at its due time: `None` when it is not a move's. The phase it ends
    /// gives way to the next, whose end becomes the move's one timer, or the move is done. A move whose driver a later
    /// claim ended is cancelled `claim-taken`; at contact the reach is asked again, and beyond it the move is
    /// cancelled `out-of-reach`: a move made from afar, when its thing is no longer seen within [`SIGHT`].
    pub fn fire(
        &mut self,
        c: &mut Controller,
        due: &mut DueList,
        mint: &mut Minter,
        geo: &impl Reach,
        t: &Timer,
    ) -> Option<Fired> {
        let n = *self.by_timer.get(&t.id)?;
        let l = self.live.get(&n)?;
        let body = l.record.body;
        let still = c
            .claims(body)
            .is_some_and(|cl| cl.running().contains_key(&l.driver));
        if !still {
            return self
                .end(c, n, t.due, name("claim-taken"))
                .map(Fired::Cancelled);
        }
        let phase = l.phase + 1;
        if phase == 1 {
            let limb = l.record.limbs.first();
            let near = geo
                .distance(
                    body,
                    &effector(&l.mv, geo, body, limb),
                    limb,
                    l.record.target,
                    &l.mv.contact,
                )
                .is_some_and(|d| {
                    d <= l.mv.reach
                        || l.afar
                            .as_ref()
                            .is_some_and(|(t, _)| d <= SIGHT && geo.seen(body, *t))
                });
            if !near {
                return self
                    .end(c, n, t.due, name("out-of-reach"))
                    .map(Fired::Cancelled);
            }
        }
        if phase == l.mv.phases.len() {
            return self.end(c, n, t.due, name("done")).map(Fired::Done);
        }
        // A held phase (the last, 0.134) has no end: no timer, and the move lasts until it is released.
        if l.mv.phases[phase].held {
            self.by_timer.remove(&t.id);
            if let Some(l) = self.live.get_mut(&n) {
                l.phase = phase;
                l.timer = (Micros::MAX, t.id);
            }
            return Some(Fired::Phase { instance: n, phase });
        }
        let next = l.record.ends[phase];
        let Ok(id) = mint.mint() else {
            return self
                .end(c, n, t.due, name("id-counter-exhausted"))
                .map(Fired::Cancelled);
        };
        if due
            .set(Timer {
                node: body,
                id,
                due: next,
                name: timer_name(),
            })
            .is_err()
        {
            return self
                .end(c, n, t.due, name("id-duplicate"))
                .map(Fired::Cancelled);
        }
        self.by_timer.remove(&t.id);
        self.by_timer.insert(id, n);
        if let Some(l) = self.live.get_mut(&n) {
            l.phase = phase;
            l.timer = (next, id);
        }
        Some(Fired::Phase { instance: n, phase })
    }
}

#[cfg(test)]
mod tests;
