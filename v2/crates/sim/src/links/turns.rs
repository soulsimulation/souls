//! Narrow places taken in turns (Engine v2 N8, #2656): where two bodies cannot pass, one direction at a time.
//!
//! - **Narrow.** A link under [`NARROW`] wide (the 1.0 m stair, a 0.9 m door). Its owning node holds its turn state
//!   ([`State`]): the direction it lets in, the walker granted entry, and the timeline of its turns.
//! - **Who writes.** Only the owning node writes the state, through [`Turns::write`], which refuses any other node by
//!   name (`turn-not-owner`). A walker never writes it: it marks itself waiting for the link, and the owner reads
//!   the marks of the last tick (T1, `v2/docs/TRUNK.md`), as [`Facts`], and writes its grants.
//! - **A grant.** One walker at a time, the waiting one nearest the end the link lets in, and only when the far end
//!   has room to step out into, every body inside going the same way is at least [`SPACING`] along, and no grant is
//!   outstanding. Grants are fair (0.133 A2-4): a waiter passed over [`PASSED`] times at a crowded wide link, or
//!   [`PASSED_NARROW`] times at a narrow one, by ones that came to wait after it goes first, the longest waiting of
//!   those first, so no waiter is out-gapped for ever. A narrow link's waiters stand in a queue, and a grant to one
//!   behind it waits on the queue stepping aside: it comes later there.
//! - **A turn.** The direction changes when the link is empty and the other side waits, or, while the other side
//!   waits, after [`RUN`] walkers or [`RUN_TIME`] in one direction (then no more are let in, and it changes once the
//!   link is empty).
//! - **Still bodies.** A body staying in the link by its own order is no walker in its facts: it is never inside, and
//!   walkers pass it as they pass any still body (N7: other bodies are a preference, not a wall).
//! - **Crowded wide links** (0.133 A2-4). A wide link is taken in turns too while crowded ([`Turns::crowded`]): from
//!   the tick a walker marks itself waiting for it (the walk does so when bodies crowd its mouth) to the tick none
//!   waits for it and none is inside on its turn; then its state is dropped. Its grants wait for [`WIDE_SPACING`].
//! - **A flight of steps** (#6032) is taken in turns as one link: steps, each rising, the top of one within 2 ×
//!   [`ROOM`] of the foot of the next on one floor, and a bridge's two halves across the landing at its top (within
//!   [`LANDING`]) ([`FlightLink`], found by the town). Its own ends (a bridge's two feet) are taken in turns always,
//!   as a narrow link is, while anyone waits for them or is inside; its steps between keep their own turns. Who is on it and which way they go (inside one of
//!   its steps, waiting on a tread between them, or walking a tread since its last step) is the owner's fact
//!   ([`FlightFacts`]); [`Turns::flight`] names the end it lets walkers on by, one direction at a time as a link's
//!   turns go: none while a walker on it goes the other way, the direction changing only when it is empty, and after
//!   [`RUN`] walkers or [`RUN_TIME`] while the other end waits. So walkers going opposite ways never meet on its
//!   treads, where each group would stand on the step mouth the other needs.
//!
//! Integers only: µm and µs. Not here: crowds in the open, rides (N12), the order to stay (E3), a walker that waits
//! too long (N10).

use super::Link;
use replica::effects::Refusal;
use replica::ids::Id;
use replica::time::Micros;
use replica::world_model::show;
use std::collections::{BTreeMap, BTreeSet};

/// A link under this width (µm) is taken in turns.
pub const NARROW: i64 = 1_200_000;
/// A grant waits until every body inside going the same way is this far along, µm.
pub const SPACING: i64 = 900_000;
/// A grant to a wide link taken in turns waits until every body inside going the same way is this far along, µm.
pub const WIDE_SPACING: i64 = 350_000;
/// The far end has room when no body that is not waiting for the link stands within this of its middle, µm.
pub const ROOM: i64 = 600_000;
/// Walkers let in one direction before the other side, waiting, gets its turn.
pub const RUN: u32 = 8;
/// At a crowded wide link, a waiter passed over this many times by walkers that came to wait after it is let in next
/// (A2-4).
pub const PASSED: u32 = 2;
/// At a narrow link, a waiter passed over this many times by walkers that came to wait after it is let in next (A2-4).
pub const PASSED_NARROW: u32 = 6;
/// Time one direction may run before the other side, waiting, gets its turn, µs.
pub const RUN_TIME: Micros = 10_000_000;

/// The waiter at one end let in next: one passed over [`PASSED`] times ([`PASSED_NARROW`] at a narrow link), the
/// longest waiting of those (then nearest, then id); else the nearest (then id).
fn next(s: &State, end: &[(i64, Id)], narrow: bool) -> Option<Id> {
    let since = |w: Id| s.waits.get(&w).copied().unwrap_or_default();
    end.iter()
        .filter(|&&(_, w)| since(w).1 >= if narrow { PASSED_NARROW } else { PASSED })
        .min_by_key(|&&(g, w)| (since(w).0, g, w))
        .or_else(|| end.iter().min())
        .map(|&(_, w)| w)
}

/// Whether a link is taken in turns.
pub fn narrow(l: &Link) -> bool {
    l.width < NARROW
}

/// What the owner reads of a link, as of the last tick: who waits at each end and how far from it (µm), who is
/// inside (the end it came in by and how far along, µm), and whether each end has room to step out into.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub waiting: [Vec<(i64, Id)>; 2],
    pub inside: Vec<(u8, i64, Id)>,
    pub room: [bool; 2],
}

/// One entry of a link's timeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// The direction changed to let in from end `to`, with this many waiting at each end.
    Change {
        at: Micros,
        to: u8,
        waiting: [usize; 2],
    },
    /// `who`, waiting at end `end`, was let in.
    Grant { at: Micros, who: Id, end: u8 },
}

/// A narrow link's turn state, held by its owning node.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The end it lets in from.
    pub dir: Option<u8>,
    /// When the direction last changed, µs.
    pub since: Micros,
    /// Walkers let in since then.
    pub entered: u32,
    /// The walker let in and not yet inside.
    pub granted: Option<Id>,
    /// Every change and grant, in order.
    pub timeline: Vec<Turn>,
    /// Each walker waiting: since when, µs, and how many times one that came to wait after it was let in first.
    pub waits: BTreeMap<Id, (Micros, u32)>,
}

/// Two steps inside one floor that rise toward each other (a bridge's two halves) or fall away from each other, their
/// upper (or lower) ends this near across the landing between them, are of one flight of steps (#6032), µm.
pub const LANDING: i64 = 4_000_000;

/// A step's place in a flight of steps (#6032): the flight's key (its least step's id), the step's end a walker going
/// the flight's first way comes in by, and which of its two ends is one of the flight's own ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FlightLink {
    pub key: Id,
    pub first: u8,
    pub outer: [bool; 2],
}

impl FlightLink {
    /// The way along the flight a walker goes that comes in by end `end`: 0 its first way, 1 the other.
    pub fn way(&self, end: u8) -> u8 {
        u8::from(end != self.first)
    }

    /// Whether it is one of the flight's own ends, taken in turns always.
    pub fn is_end(&self) -> bool {
        self.outer.contains(&true)
    }
}

/// What the owner reads of a flight of steps as of the last tick (#6032): how many wait at its own ends to come on
/// it going each way along it ([`FlightLink::way`]), and whether any walker on it goes each way, a walker let on and
/// not yet inside included.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlightFacts {
    pub waiting: [usize; 2],
    pub on: [bool; 2],
}

/// A flight of steps' turn state (#6032): the way it lets walkers on, as a link's [`State`] holds its direction.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FlightState {
    pub dir: Option<u8>,
    pub since: Micros,
    pub entered: u32,
}

/// The turn states of the narrow links, by owning node and link.
#[derive(Default)]
pub struct Turns {
    pub owners: BTreeMap<Id, BTreeMap<Id, State>>,
    /// The wide links taken in turns while crowded (0.133 A2-4): from the tick a walker marks itself waiting for one
    /// (it does so when bodies crowd its mouth) to the tick none waits for it and none is inside.
    pub crowded: BTreeSet<Id>,
    /// Each step of a flight of steps, by id (#6032), as the town found them in its buildings.
    pub flight_links: BTreeMap<Id, FlightLink>,
    /// Each flight taken in turns now, by key: dropped when none is on it and none waits at its ends.
    pub flights: BTreeMap<Id, FlightState>,
    /// Each walker on a flight: its key, the way it goes, and whether the step it is inside leaves the flight.
    pub on_flight: BTreeMap<Id, (Id, u8, bool)>,
}

impl Turns {
    pub fn new() -> Turns {
        Turns::default()
    }

    /// Turns with the flights of steps `flight_links` (#6032).
    pub fn with_flights(flight_links: BTreeMap<Id, FlightLink>) -> Turns {
        Turns {
            flight_links,
            ..Turns::default()
        }
    }

    /// Whether link `link` is taken in turns now without being narrow: crowded (A2-4), or one of a flight's own ends.
    pub fn wide_in_turns(&self, link: Id) -> bool {
        self.crowded.contains(&link) || self.flight_links.get(&link).is_some_and(|f| f.is_end())
    }

    /// The way flight `key` lets walkers on at world time `at`, from its facts as of the last tick (#6032): `None`
    /// while it lets none on. Its direction changes only when no walker is on it: to the other way when that way
    /// waits and this one does not, or this one has run [`RUN`] walkers or [`RUN_TIME`]; with no direction, to the
    /// way more wait to go (its first way on a tie). It lets none on while a walker on it goes the other way, or once its run is
    /// spent. A flight none is on and none waits for is dropped.
    pub fn flight(&mut self, key: Id, f: &FlightFacts, at: Micros) -> Option<u8> {
        if f.on == [false, false] && f.waiting == [0, 0] {
            self.flights.remove(&key);
            return None;
        }
        let s = self.flights.entry(key).or_default();
        let waits = [f.waiting[0] > 0, f.waiting[1] > 0];
        let spent = |s: &FlightState, d: u8| {
            waits[usize::from(1 - d)] && (s.entered >= RUN || at - s.since >= RUN_TIME)
        };
        let to = match (f.on, s.dir) {
            // One going one way is on it (let on by a step of its own, or walking the other way from a tread): that
            // way it goes.
            ([true, false], _) => Some(0),
            ([false, true], _) => Some(1),
            ([true, true], d) => d,
            (_, None) => (0..2u8)
                .filter(|&e| waits[usize::from(e)])
                .max_by_key(|&e| (f.waiting[usize::from(e)], 1 - e)),
            (_, Some(d))
                if spent(s, d) || (!waits[usize::from(d)] && waits[usize::from(1 - d)]) =>
            {
                Some(1 - d)
            }
            (_, d) => d,
        };
        if to != s.dir {
            s.dir = to;
            s.since = at;
            s.entered = 0;
        }
        let d = s.dir?;
        (!f.on[usize::from(1 - d)] && !spent(s, d)).then_some(d)
    }

    /// The links whose turns move the queue at link `link` (#6032): a flight's own ends, all of them, for one of them
    /// (one waiting there waits on the whole flight, whose walkers come on and off at its other ends); else itself.
    pub fn queue_of(&self, link: Id) -> Vec<Id> {
        match self.flight_links.get(&link).filter(|f| f.is_end()) {
            Some(f) => self
                .flight_links
                .iter()
                .filter(|(_, g)| g.key == f.key && g.is_end())
                .map(|(id, _)| *id)
                .collect(),
            None => vec![link],
        }
    }

    /// A walker let on flight `key` (#6032): one more of its run.
    pub fn flight_entered(&mut self, key: Id) {
        if let Some(s) = self.flights.get_mut(&key) {
            s.entered += 1;
        }
    }

    /// The state of link `link`, if its owner has written one.
    pub fn state(&self, link: &Link) -> Option<&State> {
        self.owners.get(&link.owner)?.get(&link.id)
    }

    /// Drops link `link`'s state: a wide link no longer crowded is free again (A2-4).
    pub fn forget(&mut self, link: &Link) {
        if let Some(m) = self.owners.get_mut(&link.owner) {
            m.remove(&link.id);
        }
    }

    /// Whether `who` may enter `link` now: granted by its owner.
    pub fn granted(&self, link: &Link, who: Id) -> bool {
        self.state(link).is_some_and(|s| s.granted == Some(who))
    }

    /// The owner `owner` writes link `link`'s state for world time `at` from the facts of the last tick. Any node but
    /// the link's owner is refused (`turn-not-owner`).
    pub fn write(&mut self, owner: Id, link: &Link, f: &Facts, at: Micros) -> Result<(), Refusal> {
        if owner != link.owner {
            return Err(Refusal {
                name: "turn-not-owner",
                detail: format!("{} writes {}", show(owner), show(link.id)),
            });
        }
        let s = self
            .owners
            .entry(owner)
            .or_default()
            .entry(link.id)
            .or_default();
        // A grant ends when its walker is inside, or no longer waits.
        if let Some(g) = s.granted
            && (f.inside.iter().any(|i| i.2 == g) || !f.waiting.iter().flatten().any(|w| w.1 == g))
        {
            s.granted = None;
        }
        // Who waits, and since when: one no longer waiting is dropped.
        s.waits
            .retain(|w, _| f.waiting.iter().flatten().any(|x| x.1 == *w));
        for &(_, w) in f.waiting.iter().flatten() {
            s.waits.entry(w).or_insert((at, 0));
        }
        let waits = [!f.waiting[0].is_empty(), !f.waiting[1].is_empty()];
        let empty = f.inside.is_empty() && s.granted.is_none();
        let spent = |s: &State, d: u8| {
            waits[usize::from(1 - d)] && (s.entered >= RUN || at - s.since >= RUN_TIME)
        };
        if empty {
            let to = match s.dir {
                None => (0..2u8)
                    .filter(|&e| waits[usize::from(e)])
                    .max_by_key(|&e| (f.waiting[usize::from(e)].len(), 1 - e)),
                Some(d) if spent(s, d) || (!waits[usize::from(d)] && waits[usize::from(1 - d)]) => {
                    Some(1 - d)
                }
                d => d,
            };
            if to != s.dir {
                s.dir = to;
                s.since = at;
                s.entered = 0;
                if let Some(to) = to {
                    s.timeline.push(Turn::Change {
                        at,
                        to,
                        waiting: [f.waiting[0].len(), f.waiting[1].len()],
                    });
                }
            }
        }
        let Some(d) = s.dir else { return Ok(()) };
        // A wide link taken in turns while crowded (A2-4) lets the next one in sooner: two pass abreast in it.
        let spacing = if narrow(link) { SPACING } else { WIDE_SPACING };
        let clear = f
            .inside
            .iter()
            .all(|&(from, along, _)| from == d && along >= spacing);
        if s.granted.is_none()
            && !spent(s, d)
            && clear
            && f.room[usize::from(1 - d)]
            && let Some(who) = next(s, &f.waiting[usize::from(d)], narrow(link))
        {
            s.granted = Some(who);
            s.entered += 1;
            s.timeline.push(Turn::Grant { at, who, end: d });
            // Each waiting longer at that end is passed over once more.
            let since = s.waits.get(&who).map_or(at, |w| w.0);
            for &(_, w) in &f.waiting[usize::from(d)] {
                if let Some(x) = s.waits.get_mut(&w)
                    && x.0 < since
                {
                    x.1 += 1;
                }
            }
        }
        Ok(())
    }
}
