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
//!   a hand takes the highest hold within [`ARM_OVER_FEET`] of the feet, the lower hand moving up past the other (down:
//!   the higher hand moving down below it). At the top the legs stand on the place (the line's last point); at the foot
//!   every limb lets go. The page draws hands and feet there; it never guesses rungs.

use replica::effects::Refusal;
use replica::encode::Name;
use replica::ids::Id;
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
/// the highest hold within [`ARM_OVER_FEET`] of the feet that no other hand holds, changing as the feet pass each hold.
/// `at(d)` is when the body is `d` µm along its way.
#[allow(clippy::too_many_arguments)]
pub fn holding(
    on: Id,
    holds: &[Vec3],
    place: Vec3,
    from: Vec3,
    k: Option<usize>,
    legs: &[Name],
    hands: &[Name],
    start: Micros,
    at: &dyn Fn(i64) -> Micros,
) -> HoldLine {
    let n = holds.len();
    let mut line = holds.to_vec();
    line.push(place);
    let to = k.map_or(from, |k| line[k.min(n)]);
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
    let grip = |y: i64| -> Vec<Option<usize>> {
        let mut held: Vec<Option<usize>> = Vec::new();
        for _ in hands {
            let free = (0..n).rev().find(|&j| {
                holds[j].y <= y.saturating_add(ARM_OVER_FEET) && !held.contains(&Some(j))
            });
            held.push(free.or_else(|| held.last().copied().flatten()));
        }
        held
    };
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
    let mut held = grip(from.y);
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
        let now = grip(holds[j].y);
        for (i, h) in hands.iter().enumerate() {
            if now[i] != held[i] {
                take(t, h, now[i]);
            }
        }
        held = now;
    }
    let t = when[when.len() - 1];
    for leg in legs {
        take(t, leg, k.map_or(feet, |k| Some(k.min(n))));
    }
    let now = grip(to.y);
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
/// on the way up only, since every limb lets go at the foot.
#[allow(clippy::too_many_arguments)]
pub fn contacts(
    on: Id,
    holds: &[Vec3],
    place: Vec3,
    body: Vec3,
    end: Vec3,
    up: bool,
    stands: bool,
    legs: &[Name],
    hands: &[Name],
    start: Micros,
    at: &dyn Fn(i64) -> Micros,
) -> HoldLine {
    let n = holds.len();
    let top = u32::try_from(n).unwrap_or(u32::MAX);
    let mut line = holds.to_vec();
    line.push(place);
    let mut out = Vec::new();
    let mut take = |at: Micros, limb: &Name, hold: Option<u32>| {
        out.push(Contact {
            at,
            limb: limb.clone(),
            hold,
        });
    };
    // The highest hold a hand reaches from feet at height `y` that no other hand holds (`others`).
    let reach = |y: i64, others: &[Option<usize>]| -> Option<usize> {
        (0..n)
            .rev()
            .find(|&k| holds[k].y <= y.saturating_add(ARM_OVER_FEET) && !others.contains(&Some(k)))
    };
    // What the hands other than hand `i` hold.
    let others = |held: &[Option<usize>], i: usize| -> Vec<Option<usize>> {
        held.iter()
            .enumerate()
            .filter(|(j, _)| *j != i)
            .map(|(_, h)| *h)
            .collect()
    };
    // Each hand's hold now.
    let mut held: Vec<Option<usize>> = vec![None; hands.len()];
    let grip = |held: &mut Vec<Option<usize>>, y: i64| {
        // The first hand the highest reachable hold, the next the one below it, and so on; a hand with none left
        // shares the lowest held.
        for i in 0..held.len() {
            let taken: Vec<Option<usize>> = held[..i].to_vec();
            held[i] = reach(y, &taken).or_else(|| taken.last().copied().flatten());
        }
    };
    let to_u32 = |k: usize| u32::try_from(k).ok();
    if up {
        let pts: Vec<Vec3> = std::iter::once(body)
            .chain(holds.iter().copied())
            .chain(std::iter::once(end))
            .collect();
        let when = times(&pts, at);
        grip(&mut held, body.y);
        for (h, k) in hands.iter().zip(&held) {
            take(start, h, k.and_then(to_u32));
        }
        for k in 0..n {
            let t = when[k + 1];
            if let Some(leg) = legs.get(k % legs.len().max(1)) {
                take(t, leg, to_u32(k));
            }
            // The lowest hand moves up to the highest hold it reaches that no other holds, when that is higher.
            if let Some(i) = (0..held.len()).min_by_key(|&i| held[i].map_or(-1, |k| k as i64))
                && let Some(to) = reach(holds[k].y, &others(&held, i))
                && held[i].is_none_or(|c| to > c)
            {
                held[i] = Some(to);
                take(t, &hands[i], to_u32(to));
            }
        }
        let t = when[when.len() - 1];
        for leg in legs {
            take(t, leg, Some(top));
        }
        if !stands {
            for h in hands {
                take(t, h, None);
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
        let pts: Vec<Vec3> = std::iter::once(body)
            .chain(passing.iter().map(|&k| holds[k]))
            .chain(std::iter::once(end))
            .collect();
        let when = times(&pts, at);
        grip(&mut held, body.y);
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
            // A hand whose hold is now out of reach above the feet moves down to the highest hold it reaches that no
            // other holds.
            for i in 0..held.len() {
                let out =
                    held[i].is_some_and(|c| holds[c].y > holds[k].y.saturating_add(ARM_OVER_FEET));
                if !out {
                    continue;
                }
                if let Some(to) = reach(holds[k].y, &others(&held, i)) {
                    held[i] = Some(to);
                    take(t, &hands[i], to_u32(to));
                }
            }
        }
        let t = when[when.len() - 1];
        for limb in legs.iter().chain(hands) {
            take(t, limb, None);
        }
    }
    out.sort_by_key(|c| c.at);
    HoldLine {
        on,
        line,
        contacts: out,
    }
}
