//! A line of holds (#7373): the holds a body climbs, from a place's stand point up into its place and back down, as its
//! kind's entry declares them (`slots.<name>.holds_mm`). A stepladder's steps up to its top, a bunk's ladder up to its
//! upper berth, a climbing frame's rungs: no code here names a kind.
//!
//! - **What a place's holds are.** Each hold's point, foot to top, as an offset from the slot's point in the slot's
//!   frame, µm (as a seat's stand point is): [`super::Slots::set_holds`]. A place with holds is reached by climbing
//!   them, so its height is not compared with the body's standing reach: its lowest hold's is (`place-out-of-reach`).
//! - **Up.** The sit, lie or stand into the place glides the body from where it stands through each hold's point in
//!   turn to its place ([`crate::controller::Controller::glide_along`]), never straight across: the line is the thing's
//!   own, inside its bounds. The move's start-up lasts at least [`up_time`], so no tick moves it along the line faster
//!   than [`HOLD_RATE`].
//! - **Down.** The rise's contact hands the body onto the floor's frame at its place, its height kept, and the world
//!   carries it down the holds in turn to where it stands at the foot ([`down_track`]), never set down at once.
//! - **Contacts.** Each climb's move record carries the line and when each of the body's limbs takes a hold or lets go
//!   ([`replica::moves::HoldLine`], [`contacts`]): a leg takes each hold as the body's feet reach it, the legs in turn;
//!   a hand takes the highest hold or grip in its body's hand reach above the feet
//!   ([`HandReach`]: at least [`HAND_OVER_FEET`], at most [`ARM_OVER_FEET`], scaled by its build), the lower hand
//!   moving up past the other (down: a hand whose hold leaves that reach moves to one in it). A hand with no hold in
//!   reach lets go: no hand is ever kept on a hold at or below the feet (#7502); the place is stood on, not held.
//! - **Grips.** A line's grips (`slots.<name>.grips_mm`, #7525, [`super::Slots::set_grips`]) are points only hands
//!   hold: a ladder's rails above its top rung, a bunk's guard rail. No leg takes one and the body never passes
//!   through one; a hand takes one as it takes a hold, and only within [`HandReach::across`] of the feet's point in
//!   plan, and two hands share one when no free point is in reach. The
//!   line a climb publishes is the holds, then the grips, then the place. At the top the legs stand on the
//!   place (the line's last point); at the foot every limb lets go. The page draws hands and feet there; it never
//!   guesses rungs.

use replica::effects::Refusal;
use replica::encode::Name;
use replica::ids::Id;
use replica::kinds::sizes::Build;
use replica::moves::{Contact, HoldLine};
use replica::pose::Vec3;
use replica::time::Micros;

use super::{CLIMB_RATE, PlaceAt};

type R<T> = Result<T, Refusal>;

/// How fast a body climbs a line of holds at most, along it, µm a second: a walk's climb up the steepest ground a body
/// stands on ([`CLIMB_RATE`], 0.7 m/s), so no tick moves it more than 35 mm up, down or across: a stepladder's two
/// metres in about five seconds.
pub const HOLD_RATE: i64 = CLIMB_RATE;

/// How far above its feet a climbing body's hand takes a hold at most, µm: a standard body's shoulder less a bent arm.
pub const ARM_OVER_FEET: i64 = 1_400_000;

/// How far above its feet a climbing body's hand takes a hold at least, µm: a standard body's hand reaching down as it
/// holds on, a little bent (#7502). Below it a hold is under the body, out of a hand's reach.
pub const HAND_OVER_FEET: i64 = 600_000;

/// How far above its feet a climbing body's hand takes a hold (#7502), µm: [`HAND_OVER_FEET`] to
/// [`ARM_OVER_FEET`] for the standard 1.75 m body, scaled by its build's height; a hovering body's is the standard one
/// (as its standing reach is, [`super::standing_reach`]). A grip (#7525) is also within `across` of the feet's point
/// in plan: [`GRIP_ACROSS`] scaled the same way; a hold is reached by height alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandReach {
    pub low: i64,
    pub high: i64,
    pub across: i64,
}

/// How far across (in plan) from the point its feet are on a climbing standard body's hand takes a grip, µm (#7525):
/// the entry's own limit (`replica::kinds::defined::GRIP_REACH_MM`), an arm held out ahead.
pub const GRIP_ACROSS: i64 = replica::kinds::defined::GRIP_REACH_MM * 1000;

impl HandReach {
    pub fn of(build: Build) -> HandReach {
        let h = if build.hover_mm > 0 {
            Build::STANDARD.height_mm
        } else {
            build.height_mm.max(0)
        };
        let scale = |v: i64| {
            i64::try_from(i128::from(v) * i128::from(h) / i128::from(Build::STANDARD.height_mm))
                .unwrap_or(i64::MAX)
        };
        HandReach {
            low: scale(HAND_OVER_FEET),
            high: scale(ARM_OVER_FEET),
            across: scale(GRIP_ACROSS),
        }
    }

    /// Whether point `k` of a hand's points `pts` (the holds, then the grips from index `grips`) is in reach of a hand
    /// of a body whose feet are at `feet`: in the band over them, and a grip within [`HandReach::across`] in plan.
    fn holds_at(&self, pts: &[Vec3], grips: usize, feet: Vec3, k: usize) -> bool {
        let q = pts[k];
        let d = |a: i64, b: i64| i128::from(a - b) * i128::from(a - b);
        self.reaches(feet.y, q.y)
            && (k < grips
                || d(q.x, feet.x) + d(q.z, feet.z)
                    <= i128::from(self.across) * i128::from(self.across))
    }

    /// Whether a hold `y` high is in reach of a hand of a body whose feet are `feet` high.
    pub fn reaches(&self, feet: i64, y: i64) -> bool {
        y >= feet.saturating_add(self.low) && y <= feet.saturating_add(self.high)
    }

    /// The highest of a hand's points `pts` (a line's holds, then its grips from index `grips`, #7525) in reach from
    /// feet `feet` high that no other hand holds (`others`); with none, the highest grip in reach, which a hand shares
    /// with another (a rail takes both hands). By height, the later point first where two are level.
    fn highest(
        &self,
        pts: &[Vec3],
        grips: usize,
        feet: Vec3,
        others: &[Option<usize>],
    ) -> Option<usize> {
        let best = |ok: &dyn Fn(usize) -> bool| {
            (0..pts.len())
                .filter(|&k| self.holds_at(pts, grips, feet, k) && ok(k))
                .max_by_key(|&k| (pts[k].y, k))
        };
        best(&|k| !others.contains(&Some(k))).or_else(|| best(&|k| k >= grips))
    }

    /// Each hand's point from feet `feet` high: the first hand the highest in reach, the next the one below it, and so
    /// on; a hand with none left shares the lowest held, and with none at all holds nothing.
    fn grip(&self, pts: &[Vec3], grips: usize, feet: Vec3, hands: usize) -> Vec<Option<usize>> {
        let mut held: Vec<Option<usize>> = Vec::new();
        for _ in 0..hands {
            let free = self.highest(pts, grips, feet, &held);
            held.push(free.or_else(|| held.last().copied().flatten()));
        }
        held
    }
}

/// How near a hold's height a body's feet are on it, µm.
pub const ON_HOLD: i64 = 5_000;

/// How far from a line of holds a restart still finds a body on it, µm ([`super::Slots::line_at`]): within a tick's
/// rounding of where the world carried it.
pub const ON_LINE: i64 = 30_000;

/// The tick the world steps at, µs: a start-up is whole ticks.
const TICK: Micros = 50_000;

/// Each hold of `at`'s place as a point on its floor's frame, µm, foot to top.
pub fn points(at: &PlaceAt, holds: &[Vec3]) -> R<Vec<Vec3>> {
    holds
        .iter()
        .map(|h| {
            let d = at.facing.rotate(*h).map_err(|e| Refusal {
                name: e.name(),
                detail: "a hold".into(),
            })?;
            Ok(Vec3::new(
                at.point.x + d.x,
                at.point.y + d.y,
                at.point.z + d.z,
            ))
        })
        .collect()
}

fn dist(a: Vec3, b: Vec3) -> i128 {
    let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
    (d(a.x, b.x) + d(a.y, b.y) + d(a.z, b.z)).isqrt()
}

/// How far along `pts` each of its points is from the first, µm.
fn along(pts: &[Vec3]) -> Vec<i64> {
    let mut out = vec![0i64];
    for w in pts.windows(2) {
        let last = out[out.len() - 1];
        out.push(last.saturating_add(i64::try_from(dist(w[0], w[1])).unwrap_or(i64::MAX)));
    }
    out
}

/// The least start-up of a climb up `pts` (where the body stands, each hold, its place), eased as a glide is (at its
/// fastest 1.5 times its mean): no tick moves it farther along the line than [`HOLD_RATE`] allows, so none climbs
/// faster either. Whole ticks, at least one.
pub fn up_time(pts: &[Vec3]) -> Micros {
    let len = i128::from(*along(pts).last().unwrap_or(&0));
    let per = 2 * i128::from(HOLD_RATE.max(1));
    let us = (3 * len * 1_000_000 + per - 1) / per;
    let ticks = (us + i128::from(TICK) - 1) / i128::from(TICK);
    Micros::try_from(ticks)
        .map_or(Micros::MAX, |t| t.saturating_mul(TICK))
        .max(TICK)
}

/// The world's carry of a body down a line of holds (#7373): from its place (where it is handed onto the floor's frame)
/// through `line` (the holds top to foot) to `to` on `floor`, at [`HOLD_RATE`] along it, waiting at its end while
/// another body stands there.
pub fn down_track(floor: Id, line: &[Vec3], to: Vec3) -> crate::controller::Track {
    let mut track = super::climb_track(floor, to);
    track.line.splice(0..0, line.iter().copied());
    track.speed = track.speed.clamp(1, HOLD_RATE);
    track
}

/// When a body moving along `pts` reaches each of its points, given when it is how far along (`time_at(d)`).
fn times(pts: &[Vec3], time_at: &dyn Fn(i64) -> Micros) -> Vec<Micros> {
    along(pts).into_iter().map(time_at).collect()
}

/// When an eased glide over `len` µm from `from_at` to `by` ([`crate::controller::Glide`]) is `d` along: the first µs it
/// is at least there, found by halving (the ease only rises).
pub fn eased_time(len: i64, from_at: Micros, by: Micros, d: i64) -> Micros {
    let g = crate::controller::Glide {
        to: Vec3::new(len, 0, 0),
        from_at,
        by,
        land: None,
    };
    let (mut lo, mut hi) = (from_at, by.max(from_at));
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if g.along(Vec3::ZERO, &[], mid).x >= d {
            hi = mid;
        } else {
            lo = mid + 1;
        }
    }
    lo
}

/// The line of holds and its contacts for a body brought along it from `from` to its point `k` (a hold, or `holds.len()`:
/// the place; none: held where it is) and held there (#7478): its feet start on the highest hold at its height or below (none below the
/// lowest), a leg takes each hold it passes, the legs in turn, and both stand on `k` when it is there; each hand holds
/// the highest hold or grip in its reach ([`HandReach`]) that no other hand holds, changing as the feet pass each
/// hold. `grips` the line's points only hands hold (#7525), on `on`'s frame; the line published is the holds, the
/// grips, then the place.
/// `at(d)` is when the body is `d` µm along its way.
#[allow(clippy::too_many_arguments)]
pub fn holding(
    on: Id,
    holds: &[Vec3],
    grips: &[Vec3],
    place: Vec3,
    from: Vec3,
    k: Option<usize>,
    reach: HandReach,
    legs: &[Name],
    hands: &[Name],
    start: Micros,
    at: &dyn Fn(i64) -> Micros,
) -> HoldLine {
    let n = holds.len();
    let mut line = holds.to_vec();
    line.extend_from_slice(grips);
    let top = line.len();
    line.push(place);
    // `k` past the holds is the place.
    let k = k.map(|k| if k < n { k } else { top });
    let to = k.map_or(from, |k| line[k]);
    let (lo, hi) = (from.y.min(to.y), from.y.max(to.y));
    let mut passing: Vec<usize> = (0..n)
        .filter(|&j| Some(j) != k && holds[j].y > lo + ON_HOLD && holds[j].y < hi - ON_HOLD)
        .collect();
    if to.y < from.y {
        passing.reverse();
    }
    let pts: Vec<Vec3> = std::iter::once(from)
        .chain(passing.iter().map(|&j| holds[j]))
        .chain(std::iter::once(to))
        .collect();
    let when = times(&pts, at);
    let to_u32 = |j: usize| u32::try_from(j).ok();
    let grip = |feet: Vec3| reach.grip(&line[..top], n, feet, hands.len());
    let mut out = Vec::new();
    let mut take = |at: Micros, limb: &Name, hold: Option<usize>| {
        out.push(Contact {
            at,
            limb: limb.clone(),
            hold: hold.and_then(to_u32),
        });
    };
    let feet = (0..n).rev().find(|&j| holds[j].y <= from.y + ON_HOLD);
    for leg in legs {
        take(start, leg, feet);
    }
    let mut held = grip(from);
    for (h, j) in hands.iter().zip(&held) {
        take(start, h, *j);
    }
    for (step, &j) in passing.iter().enumerate() {
        let t = when[step + 1];
        // The feet are on the hold they started on already.
        if let Some(leg) = legs.get(step % legs.len().max(1))
            && Some(j) != feet
        {
            take(t, leg, Some(j));
        }
        let now = grip(holds[j]);
        for (i, h) in hands.iter().enumerate() {
            if now[i] != held[i] {
                take(t, h, now[i]);
            }
        }
        held = now;
    }
    let t = when[when.len() - 1];
    for leg in legs {
        take(t, leg, k.or(feet));
    }
    let now = grip(to);
    for (i, h) in hands.iter().enumerate() {
        if now[i] != held[i] {
            take(t, h, now[i]);
        }
    }
    out.sort_by_key(|c| c.at);
    HoldLine {
        on,
        line,
        contacts: out,
    }
}

/// The line of holds a climb publishes and its contacts (#7373). `holds` the holds' points on `on`'s frame, foot to
/// top; `place` the place's point (the line's last); `body` where the body is when the climb begins (its feet on the
/// floor at the foot going up; going down on the place, or part-way down the line after a restart) and `end` where it
/// ends; `up` which way. `at(d)` is when the body is `d` µm along its way from `body` through the holds it passes to
/// `end`. `stands` whether it stands on the place at the top (a lie or a sit lets go of the holds there); read
/// on the way up only, since every limb lets go at the foot. `grips` the line's points only hands hold (#7525), on `on`'s
/// frame: the line published is the holds, the grips, then the place, and a hand takes a grip as it takes a hold.
#[allow(clippy::too_many_arguments)]
pub fn contacts(
    on: Id,
    holds: &[Vec3],
    grips: &[Vec3],
    place: Vec3,
    body: Vec3,
    end: Vec3,
    up: bool,
    stands: bool,
    hand: HandReach,
    legs: &[Name],
    hands: &[Name],
    start: Micros,
    at: &dyn Fn(i64) -> Micros,
) -> HoldLine {
    let n = holds.len();
    // What a hand holds: the holds, then the grips.
    let mut pts = holds.to_vec();
    pts.extend_from_slice(grips);
    let top = u32::try_from(pts.len()).unwrap_or(u32::MAX);
    let mut out = Vec::new();
    let mut take = |at: Micros, limb: &Name, hold: Option<u32>| {
        out.push(Contact {
            at,
            limb: limb.clone(),
            hold,
        });
    };
    // The highest hold or grip a hand reaches from feet at `f` that no other hand holds (`others`).
    let reach = |f: Vec3, others: &[Option<usize>]| hand.highest(&pts, n, f, others);
    // What the hands other than hand `i` hold.
    let others = |held: &[Option<usize>], i: usize| -> Vec<Option<usize>> {
        held.iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, h)| *h)
            .collect()
    };
    // Each hand's hold now.
    let mut held: Vec<Option<usize>> = hand.grip(&pts, n, body, hands.len());
    let to_u32 = |k: usize| u32::try_from(k).ok();
    // At feet `f`, a hand whose hold is out of its reach (or that holds none) takes the highest in reach that no other
    // hand holds, else lets go: never a hold at or below the feet (#7502).
    let regrip = |held: &mut Vec<Option<usize>>,
                  f: Vec3,
                  t: Micros,
                  take: &mut dyn FnMut(Micros, &Name, Option<u32>)| {
        for i in 0..held.len() {
            if held[i].is_some_and(|c| hand.holds_at(&pts, n, f, c)) {
                continue;
            }
            let to = reach(f, &others(held, i));
            if to != held[i] {
                held[i] = to;
                take(t, &hands[i], to.and_then(to_u32));
            }
        }
    };
    if up {
        let path: Vec<Vec3> = std::iter::once(body)
            .chain(holds.iter().copied())
            .chain(std::iter::once(end))
            .collect();
        let when = times(&path, at);
        for (h, k) in hands.iter().zip(&held) {
            take(start, h, k.and_then(to_u32));
        }
        for k in 0..n {
            let t = when[k + 1];
            if let Some(leg) = legs.get(k % legs.len().max(1)) {
                take(t, leg, to_u32(k));
            }
            // The lowest hand moves up to the highest point it reaches that no other holds, when that is higher.
            if let Some(i) = (0..held.len()).min_by_key(|&i| held[i].map_or(i64::MIN, |k| pts[k].y))
                && let Some(to) = reach(holds[k], &others(&held, i))
                && held[i].is_none_or(|c| pts[to].y > pts[c].y)
            {
                held[i] = Some(to);
                take(t, &hands[i], to_u32(to));
            }
            regrip(&mut held, holds[k], t, &mut take);
        }
        let t = when[when.len() - 1];
        for leg in legs {
            take(t, leg, Some(top));
        }
        if stands {
            regrip(&mut held, end, t, &mut take);
        } else {
            for (h, k) in hands.iter().zip(&held) {
                if k.is_some() {
                    take(t, h, None);
                }
            }
        }
    } else {
        // Down from where the body is: its place, or a point of the line part-way down it (a restart mid-climb). Its
        // feet start on the place, else on the highest hold at its height or below (none below the lowest: stepping
        // off the floor), and it passes each hold below it, as its carry does (`Slots::climb_down`).
        let feet = if body.y >= place.y - ON_HOLD {
            Some(top)
        } else {
            (0..n)
                .rev()
                .find(|&k| holds[k].y <= body.y + ON_HOLD)
                .and_then(to_u32)
        };
        let passing: Vec<usize> = (0..n)
            .rev()
            .filter(|&k| holds[k].y < body.y - ON_HOLD)
            .collect();
        let path: Vec<Vec3> = std::iter::once(body)
            .chain(passing.iter().map(|&k| holds[k]))
            .chain(std::iter::once(end))
            .collect();
        let when = times(&path, at);
        for leg in legs {
            take(start, leg, feet);
        }
        for (h, k) in hands.iter().zip(&held) {
            take(start, h, k.and_then(to_u32));
        }
        for (step, &k) in passing.iter().enumerate() {
            let t = when[step + 1];
            // The feet are on the hold they started on already.
            if let Some(leg) = legs.get(step % legs.len().max(1))
                && to_u32(k) != feet
            {
                take(t, leg, to_u32(k));
            }
            // A hand whose hold is now out of reach (above, as the feet go down) moves to one in reach.
            regrip(&mut held, holds[k], t, &mut take);
        }
        let t = when[when.len() - 1];
        for limb in legs.iter().chain(hands) {
            take(t, limb, None);
        }
    }
    out.sort_by_key(|c| c.at);
    let mut line = pts;
    line.push(place);
    HoldLine {
        on,
        line,
        contacts: out,
    }
}
