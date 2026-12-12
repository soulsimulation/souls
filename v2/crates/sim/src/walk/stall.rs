//! A form's walk that stops making progress (Engine v2 C21, #3484): it ends `walk.blocked` within [`WINDOW`] of
//! stalling, naming the nearest thing or edge in its way, and its Soul is free in the same tick.
//!
//! - **What is watched.** Each tick a walk asks its way (`Ask::Toward`: the corner it aims at toward its leg's end),
//!   the world gives the walker's place, the corner and the leg's end to [`Watch::seen`]. A tick in which the walk
//!   does not ask (it waits its turn at a narrow link, it is carried across one, it stands for its spot) is no tick of
//!   walking ([`Watch::keep`]).
//! - **A leg set aside** (#7686). A leg the walker leaves, for another leg's end or for ticks it does not ask, is set
//!   aside; one it comes back to within [`LONG`] (the same leg's end) resumes its watch, the time away not counted.
//!   Any other leg's end starts a watch of its own. Legs resume only within their own walk ([`Watch::walk`]): a later
//!   walk to the same end starts afresh. A walker hemmed in, walking out of a still body's room and back toward its
//!   goal over and over, so came no nearer for ever while each return started a new watch.
//! - **Progress** is any of three gains over the last [`WINDOW`] of world time, each at least [`GAIN`]:
//!   1. the least way left: the least, so far on this leg, of the distance through the corner aimed at
//!      (`|here - corner| + |corner - leg's end|`, never more than the way left);
//!   2. while it aimed at one corner the whole window, the least distance to that corner;
//!   3. while it began aiming at its corner within the window, the distance to that corner from where the window
//!      began to where the walker stands: a line that turns away from the leg's end at a corner reached within the
//!      window makes the way through the new corner longer than the least before it, though the walker goes on at
//!      full speed (#1960). Aimed at one corner the whole window, the best it reached judges (measure 2), never a
//!      single swing back toward it (#7686).
//!
//!   A walker going round a building gains on its corner; one pushed against a thing or an edge, turning this way and
//!   that, gains on none. A new leg's end starts the watch again, and so does a new corner once the walker has reached
//!   the one before ([`REACHED`]). A tick aimed at its own place (standing for the planner's line, the first tick or two
//!   of each leg) is no tick of walking and is not sampled (C22, #3485).
//! - **The backstop.** Measures 2 and 3 are taken against whatever corner is aimed at, so a walker circling a block or
//!   orbiting a leg's end it cannot reach, its corner always ahead, gains on them for ever. The least way left
//!   (measure 1) must also shrink by [`GAIN`] at least once every [`LONG`] (30 s) on the leg, or the walk is stalled:
//!   a circling or to-and-fro walker comes back no nearer. Only a new leg's end starts the backstop again; a corner
//!   reached does not, so a walker circling a block is still ended about 30 s after it last came nearer. A real walk
//!   that heads away from its leg's end for more than about 30 s at walking speed (about 40 m) would be stopped too.
//! - **The blocker** ([`blocker`]): the thing on the walker's ground whose solids are nearest it, within [`NEAR`],
//!   or else the edge of the walked ground where it stands.
//!
//! Integers only: µm, µs. Deterministic: the same ticks give the same answer.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use replica::encode::Value;
use replica::ids::Id;
use replica::pose::{Quat, Vec3};
use replica::time::Micros;
use replica::tree::{Handle, Tree};
use replica::world_model::{plain, show};

use crate::ground::scene::{F_SOLIDS, xform_to};
use crate::walk::town::OFF_LINE;

/// How long a walk may go without progress, world time µs.
pub const WINDOW: Micros = 3_000_000;
/// The least gain toward its goal over [`WINDOW`] that is progress, µm.
pub const GAIN: i64 = 250_000;
/// The longest a walk may go without its least way left shrinking by [`GAIN`], world time µs: the backstop.
pub const LONG: Micros = 10 * WINDOW;
/// A thing whose solids are this near the walker is named as what blocks it, µm.
pub const NEAR: i64 = 1_000_000;
/// A corner the walker has come this near is reached: the line moves on from it, there or past it, no more than
/// [`OFF_LINE`] off its stretch, µm.
pub const REACHED: i64 = OFF_LINE;

/// One tick of a walker: when, the least distance left through its corner so far, the corner, and the least
/// distance to that corner so far.
#[derive(Clone, Copy, Debug)]
struct Sample {
    at: Micros,
    here: [i64; 2],
    left: i64,
    aim: [i64; 2],
    near: i64,
}

#[derive(Debug)]
struct Track {
    to: [i64; 2],
    /// When it began aiming at its corner.
    aimed: Micros,
    /// The least way left when it last shrank by [`GAIN`], and when (the backstop).
    mark: (i64, Micros),
    samples: VecDeque<Sample>,
    /// The corners it turned away from, and when, within the last [`WINDOW`]: one aimed at again is no corner reached.
    left: VecDeque<([i64; 2], Micros)>,
}

/// The walks watched, by walker.
#[derive(Debug, Default)]
pub struct Watch {
    walkers: BTreeMap<Id, Track>,
    /// Each walker's legs set aside (#7686), the newest last: one it may come back to.
    aside: BTreeMap<Id, Vec<Track>>,
    /// The walk each walker is on ([`Watch::walk`]): legs set aside resume only within it.
    walks: BTreeMap<Id, [u64; 2]>,
}

/// The most legs set aside kept for one walker.
const ASIDE: usize = 4;

impl Track {
    /// When it was last seen walking.
    fn last(&self) -> Micros {
        self.samples.back().map_or(self.aimed, |s| s.at)
    }

    /// Every time it holds moved on by `d`: the time it was away is not counted.
    fn shift(&mut self, d: Micros) {
        for s in &mut self.samples {
            s.at += d;
        }
        for c in &mut self.left {
            c.1 += d;
        }
        self.aimed += d;
        self.mark.1 += d;
    }
}

/// The distance from `a` to `b`, µm; [`i64::MAX`] when it is past that (any two points' differences and squares are
/// taken unsigned, so no input overflows: a walker's place must never panic the clock thread).
fn len(a: [i64; 2], b: [i64; 2]) -> i64 {
    let d = |u: i64, v: i64| u128::from((i128::from(u) - i128::from(v)).unsigned_abs() as u64);
    let (x, z) = (d(a[0], b[0]), d(a[1], b[1]));
    (x * x)
        .checked_add(z * z)
        .and_then(|s| i64::try_from(s.isqrt()).ok())
        .unwrap_or(i64::MAX)
}

impl Watch {
    pub fn new() -> Watch {
        Watch::default()
    }

    /// A tick of walker `who` at world time `now`: where it stands (`here`, x and z µm), the corner it aims at and
    /// its leg's end, in one frame. Whether it has gone a [`WINDOW`] without progress.
    pub fn seen(
        &mut self,
        who: Id,
        here: [i64; 2],
        aim: [i64; 2],
        to: [i64; 2],
        now: Micros,
    ) -> bool {
        // Aiming at its own place, the walk stands for its line (the planner answers a tick later): no corner, so no
        // tick of walking. Its distance straight to `to` would be taken as the least left, and a route round something,
        // longer than that by more than [`GAIN`], found stalled a [`WINDOW`] on, at full walking speed.
        if aim == here {
            return false;
        }
        // Another leg's end: the leg watched is set aside, and one set aside for this end resumes (#7686).
        if self.walkers.get(&who).is_some_and(|t| t.to != to)
            && let Some(t) = self.walkers.remove(&who)
        {
            self.set_aside(who, t, now);
        }
        if !self.walkers.contains_key(&who)
            && let Some(t) = self.resume(who, to, now)
        {
            self.walkers.insert(who, t);
        }
        let left = len(here, aim).saturating_add(len(aim, to));
        let t = self.walkers.entry(who).or_insert(Track {
            to,
            aimed: now,
            mark: (left, now),
            samples: VecDeque::new(),
            left: VecDeque::new(),
        });
        // A new leg's end, or a new corner once the walker has reached the one it aimed at (the line moves on only past
        // a corner it reached), starts the watch again: reaching a corner is progress. The way left through a corner
        // that turns away from the leg's end can be metres longer than the least before it, though the walker goes
        // on at full speed round a building (#1960). Only a new leg's end starts the backstop again.
        // A walker rocking to and fro between two corners near it (0.132 A2-3) turns back to a corner it left within
        // the window: that is no corner reached, and the watch goes on.
        while t.left.front().is_some_and(|&(_, at)| at <= now - WINDOW) {
            t.left.pop_front();
        }
        let back = t.left.iter().any(|&(c, _)| c == aim);
        if let Some(b) = t.samples.back().filter(|b| b.aim != aim) {
            t.left.push_back((b.aim, now));
        }
        let reached = !back
            && t.samples
                .back()
                .is_some_and(|b| b.aim != aim && b.near <= REACHED);
        if t.to != to {
            t.mark = (left, now);
            t.left.clear();
        }
        if t.to != to || reached {
            (t.to, t.aimed) = (to, now);
            t.samples.clear();
        }
        let near = len(here, aim);
        let s = match t.samples.back() {
            Some(b) if b.aim == aim => Sample {
                at: now,
                here,
                left: b.left.min(left),
                aim,
                near: b.near.min(near),
            },
            Some(b) => {
                t.aimed = now;
                Sample {
                    at: now,
                    here,
                    left: b.left.min(left),
                    aim,
                    near,
                }
            }
            None => Sample {
                at: now,
                here,
                left,
                aim,
                near,
            },
        };
        t.samples.push_back(s);
        if t.mark.0 - s.left >= GAIN {
            t.mark = (s.left, now);
        }
        if now - t.mark.1 >= LONG {
            return true;
        }
        // The newest sample a window or more old stays as the window's start.
        while t.samples.len() > 1 && t.samples[1].at <= now - WINDOW {
            t.samples.pop_front();
        }
        let first = t.samples[0];
        if now - first.at < WINDOW {
            return false;
        }
        let on_left = first.left - s.left >= GAIN;
        let on_corner = t.aimed <= first.at && first.near - s.near >= GAIN;
        let on_aim =
            t.aimed > first.at && len(first.here, aim).saturating_sub(len(here, aim)) >= GAIN;
        !(on_left || on_corner || on_aim)
    }

    /// Walker `who` is watched again from when it is next seen, its legs set aside forgotten.
    pub fn forget(&mut self, who: Id) {
        self.walkers.remove(&who);
        self.aside.remove(&who);
        self.walks.remove(&who);
    }

    /// Walker `who` is on walk `walk` (the caller's name for it: its run and step). A walk other than the one it was on
    /// starts its watch again with no leg set aside: a leg resumes only within its own walk, never a later walk's to
    /// the same end (#7686).
    pub fn walk(&mut self, who: Id, walk: [u64; 2]) {
        if self.walks.get(&who).is_some_and(|w| *w != walk) {
            self.walkers.remove(&who);
            self.aside.remove(&who);
        }
        self.walks.insert(who, walk);
    }

    /// Only the walkers in `walking` (their walks asked their way this tick) are watched on; any other's leg is set
    /// aside, and resumes if it comes back to that leg's end within [`LONG`] of world time `now` (#7686).
    pub fn keep(&mut self, walking: &BTreeSet<Id>, now: Micros) {
        let gone: Vec<Id> = self
            .walkers
            .keys()
            .filter(|w| !walking.contains(w))
            .copied()
            .collect();
        for w in gone {
            if let Some(t) = self.walkers.remove(&w) {
                self.set_aside(w, t, now);
            }
        }
        self.aside.retain(|_, legs| {
            legs.retain(|t| now - t.last() <= LONG);
            !legs.is_empty()
        });
        let (walkers, aside) = (&self.walkers, &self.aside);
        self.walks
            .retain(|w, _| walkers.contains_key(w) || aside.contains_key(w));
    }

    fn set_aside(&mut self, who: Id, t: Track, now: Micros) {
        let legs = self.aside.entry(who).or_default();
        legs.retain(|l| l.to != t.to && now - l.last() <= LONG);
        legs.push(t);
        if legs.len() > ASIDE {
            legs.remove(0);
        }
    }

    /// The leg set aside for leg's end `to`, if the walker left it within [`LONG`], its times moved on to `now`.
    fn resume(&mut self, who: Id, to: [i64; 2], now: Micros) -> Option<Track> {
        let legs = self.aside.get_mut(&who)?;
        let k = legs
            .iter()
            .rposition(|l| l.to == to && now - l.last() <= LONG)?;
        let mut t = legs.remove(k);
        if legs.is_empty() {
            self.aside.remove(&who);
        }
        // Just before `now`, as if it had walked on with no time away.
        t.shift(now - t.last() - 1);
        Some(t)
    }

    /// Walkers watched.
    pub fn len(&self) -> usize {
        self.walkers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.walkers.is_empty()
    }
}

fn int(v: &Value) -> i64 {
    match v {
        Value::Uint(u) => i64::try_from(*u).unwrap_or(i64::MAX),
        Value::Nint(u) => -i64::try_from(*u).unwrap_or(i64::MAX) - 1,
        _ => 0,
    }
}

/// How far `p` is from the box `ring` (x and z µm), 0 inside it.
fn to_box(p: [i64; 2], ring: &[[i64; 2]; 4]) -> i64 {
    let side = |a: [i64; 2], b: [i64; 2]| {
        i128::from(b[0] - a[0]) * i128::from(p[1] - a[1])
            - i128::from(b[1] - a[1]) * i128::from(p[0] - a[0])
    };
    let s: Vec<i128> = (0..4).map(|i| side(ring[i], ring[(i + 1) % 4])).collect();
    if s.iter().all(|&c| c >= 0) || s.iter().all(|&c| c <= 0) {
        return 0;
    }
    (0..4)
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % 4]);
            let e = [i128::from(b[0] - a[0]), i128::from(b[1] - a[1])];
            let l2 = (e[0] * e[0] + e[1] * e[1]).max(1);
            let t = (i128::from(p[0] - a[0]) * e[0] + i128::from(p[1] - a[1]) * e[1]).clamp(0, l2);
            let q = [a[0] + (e[0] * t / l2) as i64, a[1] + (e[1] * t / l2) as i64];
            len(p, q)
        })
        .min()
        .unwrap_or(i64::MAX)
}

/// How near node `h`'s own solids (N1's rows, mm, in its frame) come to `p`, in the frame of `ground`; `None` when it
/// has none that meet a body's height.
fn solids_near(tree: &Tree, h: Handle, ground: Handle, p: [i64; 2]) -> Option<i64> {
    let node = tree.node(h)?;
    let Some(Value::Array(rows)) = node.fields().get(&F_SOLIDS) else {
        return None;
    };
    let x = xform_to(tree, h, ground).ok()?;
    let mut best = None::<i64>;
    for r in rows {
        let Value::Array(r) = r else { continue };
        let n: Vec<i64> = r.iter().map(|v| int(v).saturating_mul(1000)).collect();
        let [cx, cz, hx, hz, yaw, y0, y1, ..] = n[..] else {
            continue;
        };
        // A box under a body's knee or over its head blocks no walk.
        if y1 <= 220_000 || y0 >= 1_800_000 {
            continue;
        }
        let turn = Quat::from_yaw_mdeg(yaw / 1000).ok()?;
        let mut ring = [[0i64; 2]; 4];
        for (i, (u, v)) in [(-hx, -hz), (hx, -hz), (hx, hz), (-hx, hz)]
            .iter()
            .enumerate()
        {
            let q = turn.rotate(Vec3::new(*u, 0, *v)).ok()?;
            let q = x.point(Vec3::new(cx + q.x, 0, cz + q.z)).ok()?;
            ring[i] = [q.x, q.z];
        }
        let d = to_box(p, &ring);
        best = Some(best.map_or(d, |b| b.min(d)));
    }
    best
}

/// What blocks a walker standing at `here` (x and z µm) on node `ground`: the thing below `ground` (on it, or in a
/// room of it) whose solids come nearest, within [`NEAR`], as `kind id, n.nn m away`; else the edge of the walked
/// ground there. Read only when a walk stalls.
pub fn blocker(tree: &Tree, ground: Id, here: [i64; 2]) -> String {
    blocker_but(tree, ground, here, &[])
}

/// [`blocker`], passing over the things in `but` and all on them: a round's legs (#7374) stand beside the thing
/// they hold, which is never what blocks them.
pub fn blocker_but(tree: &Tree, ground: Id, here: [i64; 2], but: &[Id]) -> String {
    let Some(g) = tree.handle(ground) else {
        return format!("the edge of the walked ground at {}", at(here));
    };
    let mut best: Option<(i64, Handle)> = None;
    let mut stack: Vec<(Handle, u8)> = vec![(g, 0)];
    while let Some((h, depth)) = stack.pop() {
        for &c in tree.children(h).unwrap_or(&[]) {
            if tree.node(c).is_some_and(|n| but.contains(&n.id())) {
                continue;
            }
            // Things far from the walker are skipped by their place, before their solids are read.
            let far = tree
                .node(c)
                .and_then(|n| n.place())
                .zip(xform_to(tree, h, g).ok())
                .and_then(|(p, x)| x.point(p.position).ok())
                .is_some_and(|q| len([q.x, q.z], here) > 40_000_000);
            if far {
                continue;
            }
            if let Some(d) = solids_near(tree, c, g, here)
                && best.is_none_or(|(b, _)| d < b)
            {
                best = Some((d, c));
            }
            if depth < 2 {
                stack.push((c, depth + 1));
            }
        }
    }
    match best
        .and_then(|(d, h)| Some((d, tree.node(h)?)))
        .filter(|(d, _)| *d <= NEAR)
    {
        Some((d, n)) => format!(
            "{} {}, {}.{:02} m away",
            plain(n.kind().as_str()),
            show(n.id()),
            d / 1_000_000,
            (d % 1_000_000) / 10_000
        ),
        None => format!("the edge of the walked ground at {}", at(here)),
    }
}

pub(crate) fn at(p: [i64; 2]) -> String {
    format!("({:.2}, {:.2}) m", p[0] as f64 / 1e6, p[1] as f64 / 1e6)
}

#[cfg(test)]
mod tests {
    use super::*;
    use replica::pose::fixture;

    const TICK: Micros = 50_000;

    /// Walks `who` from `from` by `step` µm a tick toward `to` (aiming at `to`), each tick at most `moved` of it,
    /// for `ticks` ticks: the tick it was found stalled, if any.
    fn walk(
        w: &mut Watch,
        from: [i64; 2],
        to: [i64; 2],
        speed: impl Fn(u32) -> i64,
        ticks: u32,
    ) -> Option<u32> {
        let mut p = from;
        for t in 0..ticks {
            if w.seen(fixture(9), p, to, to, Micros::from(t) * TICK) {
                return Some(t);
            }
            p[1] += speed(t);
        }
        None
    }

    /// A corner or leg's end anywhere in µm, the far ends of i64 included (a forgotten line's sentinel, #1960), is
    /// measured without overflow: it panicked the clock thread before.
    #[test]
    fn extreme_points_never_overflow() {
        let mut w = Watch::new();
        let far = [i64::MIN, i64::MIN];
        for t in 0..100 {
            let _ = w.seen(
                fixture(9),
                [57_000_000, t * 70_000],
                [57_170_000, 0],
                far,
                t * TICK,
            );
        }
        assert_eq!(len([i64::MAX, i64::MAX], far), i64::MAX);
        assert_eq!(len([0, 0], [3, 4]), 5);
    }

    /// Served Eden (#1960): walking west at 1.4 m/s toward its leg's end 145 m to the north-west, the walk reaches a
    /// corner and turns for the next, 16 m west, which makes the way left through it 9 m longer than the least before.
    /// Before, it was found stalled 3 s on, still at full speed: the least left was not reached again in the window,
    /// and the new corner had not been aimed at the whole window.
    #[test]
    fn a_corner_that_turns_away_from_the_legs_end_is_progress() {
        let mut w = Watch::new();
        let (first, next, to) = (
            [-431_932_300, 104_688_193],
            [-448_000_000, 105_500_000],
            [-500_000_000, 250_000_000],
        );
        for t in 0..400i64 {
            let here = [-420_000_000 - t * 70_000, 104_100_000];
            let aim = if here[0] > first[0] + 250_000 {
                first
            } else {
                next
            };
            assert!(!w.seen(fixture(9), here, aim, to, t * TICK), "tick {t}");
        }
    }

    /// Walks `who` round and round the closed line `ring` at 1.4 m/s, aiming at the corner `ahead` corners on from
    /// the one it last passed, its leg's end `to`, for `ticks` ticks: the tick it was found stalled, if any.
    fn round(
        w: &mut Watch,
        ring: &[[i64; 2]],
        ahead: usize,
        to: [i64; 2],
        ticks: u32,
    ) -> Option<u32> {
        let (mut k, mut p) = (0, ring[0]);
        for t in 0..ticks {
            let aim = ring[(k + ahead) % ring.len()];
            if w.seen(fixture(9), p, aim, to, Micros::from(t) * TICK) {
                return Some(t);
            }
            // On 70 mm toward the next corner, and past it toward the one after.
            let mut go = 70_000;
            while go > 0 {
                let next = ring[(k + 1) % ring.len()];
                let d = len(p, next);
                if d <= go {
                    (p, k, go) = (next, (k + 1) % ring.len(), go - d);
                } else {
                    p = [
                        p[0] + (next[0] - p[0]) * go / d,
                        p[1] + (next[1] - p[1]) * go / d,
                    ];
                    go = 0;
                }
            }
        }
        None
    }

    /// #1960 review: a walker going round and round, its corner always ahead, gains on that corner for ever; the
    /// backstop ends it, [`LONG`] after its least way left last shrank.
    #[test]
    fn circling_orbiting_and_to_and_fro_end_stalled() {
        let block = [
            [0, 0],
            [10_000_000, 0],
            [10_000_000, 10_000_000],
            [0, 10_000_000],
        ];
        // Round a 10 m block, its leg's end 50 m off: at the corner nearest it after 14 s, then no nearer for 30 s.
        let found = round(&mut Watch::new(), &block, 1, [50_000_000, 50_000_000], 4000);
        assert_eq!(found, Some(884));
        // Round a 10 m block whose middle is its leg's end: at its first corner after 7 s, then no nearer for 30 s.
        let found = round(&mut Watch::new(), &block, 1, [5_000_000, 5_000_000], 4000);
        assert_eq!(found, Some(740));
        // Orbiting 0.6 m round a leg's end it cannot reach, aiming two corners of a twelve-sided ring ahead.
        let (a, b) = (300_000, 519_615);
        let orbit = [
            [600_000, 0],
            [b, a],
            [a, b],
            [0, 600_000],
            [-a, b],
            [-b, a],
            [-600_000, 0],
            [-b, -a],
            [-a, -b],
            [0, -600_000],
            [a, -b],
            [b, -a],
        ];
        let found = round(&mut Watch::new(), &orbit, 2, [0, 0], 4000);
        assert_eq!(found, Some(604));
        // To and fro between two corners 10 m apart, its leg's end 20 m to the side: each corner reached starts the 3 s
        // watch again, so the backstop finds it, 30 s after its first corner.
        let pair = [[0, 0], [10_000_000, 0]];
        let found = round(&mut Watch::new(), &pair, 1, [5_000_000, 20_000_000], 4000);
        assert_eq!(found, Some(740));
        // To and fro along 1.5 m of a wall, aiming at a corner 30 m off one way, then the other: the 3 s window finds it.
        let mut w = Watch::new();
        let found = (0..4000u32).find(|&t| {
            let (leg, f) = ((t / 21) % 2, i64::from(t % 21) * 70_000);
            let (x, aim) = if leg == 0 {
                (f, [30_000_000, -1_000_000])
            } else {
                (1_470_000 - f, [-30_000_000, -1_000_000])
            };
            w.seen(
                fixture(9),
                [x, 0],
                aim,
                [0, -40_000_000],
                Micros::from(t) * TICK,
            )
        });
        assert_eq!(found, Some(84));
    }

    /// Served Eden (#1960): born beside a cottage, the walk goes north round its west wall, away from its leg's end (the
    /// front door, 11 m south-east), then turns east along the north wall. The way left through its first corner was
    /// the least; through the second, 2 m longer, and the walker gained on that corner, aimed at the whole window. On
    /// the tick it reached it and turned for the third, it was found stalled: the way left through the third was
    /// longer still, it had aimed at it for no window, and it was no nearer it than 3 s before.
    #[test]
    fn a_corner_reached_round_a_building_is_progress() {
        let to = [-91_391_500, -96_577_000];
        let corners = [
            [-97_970_226, -90_694_387],
            [-96_044_870, -85_211_099],
            [-85_649_000, -96_000_000],
        ];
        let (mut w, mut here, mut next) = (Watch::new(), [-98_134_000, -92_500_000], 0);
        for t in 0..300i64 {
            if len(here, corners[next]) <= 100_000 && next + 1 < corners.len() {
                next += 1;
            }
            let aim = corners[next];
            assert!(!w.seen(fixture(9), here, aim, to, t * TICK), "tick {t}");
            let d = len(here, aim).max(1);
            let step = 70_000.min(d);
            here = [
                here[0] + (aim[0] - here[0]) * step / d,
                here[1] + (aim[1] - here[1]) * step / d,
            ];
        }
        // Pinned, aimed at corners in turn that it never comes near (new lines): none is reached, and it is found.
        let mut w = Watch::new();
        let stalled = (0..200i64).find(|t| {
            let aim = corners[(*t as usize / 10) % 3];
            w.seen(fixture(9), [-98_134_000, -92_500_000], aim, to, t * TICK)
        });
        assert_eq!(stalled, Some(60));
    }

    #[test]
    fn c21_a2_a_walk_that_gains_too_little_over_3_s_is_found_stalled_at_3_s() {
        // Walking at 1.4 m/s for 2 s, then pushed against something: it moves no more.
        let mut w = Watch::new();
        let stalled = walk(
            &mut w,
            [0, 0],
            [0, 20_000_000],
            |t| if t < 40 { 70_000 } else { 0 },
            400,
        );
        // It last moved at tick 39; once its last 3 s hold less than 0.25 m of gain (the window from tick 37), it is
        // found, at once.
        assert_eq!(stalled, Some(97));
        // Jittering in place, a few cm to and fro: no gain either.
        let mut w = Watch::new();
        let stalled = walk(
            &mut w,
            [0, 0],
            [0, 20_000_000],
            |t| if t % 2 == 0 { 30_000 } else { -30_000 },
            400,
        );
        assert_eq!(stalled, Some(60));
    }

    #[test]
    fn c21_a3_a_slow_walk_still_progressing_is_not_ended() {
        // A crowded doorway: 0.1 m/s, 0.3 m in 3 s.
        let mut w = Watch::new();
        assert_eq!(walk(&mut w, [0, 0], [0, 20_000_000], |_| 5_000, 1200), None);
        // Stop and go: 2 s still, then 1 s at walking speed, for a minute.
        let mut w = Watch::new();
        assert_eq!(
            walk(
                &mut w,
                [0, 0],
                [0, 200_000_000],
                |t| if t % 60 < 40 { 0 } else { 70_000 },
                1200
            ),
            None
        );
    }

    #[test]
    fn c21_going_round_a_corner_away_from_the_goal_is_progress() {
        // The goal lies behind a wall: the walk aims at a corner 8 m to the side, moving away from its goal.
        let mut w = Watch::new();
        let (corner, goal) = ([8_000_000, 0], [0, -10_000_000]);
        for t in 0..114u32 {
            let here = [i64::from(t) * 70_000, 0];
            assert!(!w.seen(fixture(9), here, corner, goal, Micros::from(t) * TICK));
        }
        // A tick with no ask (waiting its turn) starts its watch again.
        w.keep(&BTreeSet::new(), 0);
        assert!(w.is_empty());
    }

    #[test]
    fn c22_standing_for_its_line_then_going_round_is_progress() {
        // Eden's tower (C22, #3485): the walk stands two ticks for its line, aiming at its own place, then goes 2.4 m
        // to the side and on past the tower's wall at walking speed, its goal 5.7 m from where it began. Before, the
        // standing ticks set the least left to 5.7 m, the route through the corner was longer, and the walk was found
        // stalled 3 s after it began, still at full speed.
        let (start, corner, goal) = ([0, 0], [2_400_000, 0], [0, 5_700_000]);
        let mut w = Watch::new();
        for t in 0..2u32 {
            assert!(!w.seen(fixture(9), start, start, goal, Micros::from(t) * TICK));
        }
        for t in 2..36u32 {
            let here = [i64::from(t - 2) * 70_000, 0];
            assert!(!w.seen(fixture(9), here, corner, goal, Micros::from(t) * TICK));
        }
        for t in 36..100u32 {
            let here = [2_380_000, i64::from(t - 36) * 70_000];
            assert!(!w.seen(fixture(9), here, goal, goal, Micros::from(t) * TICK));
        }
        // Standing for its line, then pushed against something at once: still found, a window after its first aimed
        // tick.
        let mut w = Watch::new();
        let found = (0..200u32).find(|&t| {
            let aim = if t < 2 { start } else { corner };
            w.seen(fixture(9), start, aim, goal, Micros::from(t) * TICK)
        });
        assert_eq!(found, Some(62));
    }

    /// #7686, from the acts world's hemmed-in sit: a walker 0.4 m from a still body, in its room, walks 0.17 m toward
    /// its goal, then out of that room east (a leg of its own, its ticks not asking its way), then toward its goal
    /// again, for ever. Each return began a new watch, and gained 0.28 m on its corner from where that watch began.
    /// Its goal's leg resumes its watch, the time away not counted, and the best it reached judges it: it is found.
    #[test]
    fn a_walker_walking_out_and_back_toward_its_goal_is_stalled() {
        let mut w = Watch::new();
        let goal = [-5_500_000, 740_000];
        let found = (0..2000u32).find(|&t| {
            let now = Micros::from(t) * TICK;
            let phase = t % 16;
            if (10..15).contains(&phase) {
                // Walking out of the room: no ask.
                w.keep(&BTreeSet::new(), now);
                return false;
            }
            let (here, aim) = match phase {
                0..=8 => ([110_000 - i64::from(phase) * 31_000, 210_000], goal),
                9 => ([-170_000, 240_000], [243_000, 200_000]),
                _ => ([180_000, 207_000], [590_000, 168_000]),
            };
            w.keep(&BTreeSet::from([fixture(9)]), now);
            w.seen(fixture(9), here, aim, aim, now)
        });
        let t = found.expect("found stalled, not swinging for ever");
        // A window of walking toward its goal, about 9 ticks in each 16.
        assert!(
            Micros::from(t) * TICK <= 2 * WINDOW + WINDOW / 2,
            "tick {t}"
        );
    }

    /// #7686 review: a walker that arrives, walks 4 m away and walks back to the same end within [`LONG`] makes three
    /// walks; the last starts afresh, never resuming the first's leg (whose best was its arrival), and is not stalled.
    #[test]
    fn a_later_walk_to_the_same_end_starts_afresh() {
        let mut w = Watch::new();
        let (sofa, away) = ([0, 5_000_000], [0, -1_000_000]);
        let (mut z, mut t) = (0i64, 0u32);
        let step = |w: &mut Watch, walk: u64, to: [i64; 2], z: i64, t: u32| {
            let now = Micros::from(t) * TICK;
            w.walk(fixture(9), [walk, 0]);
            w.keep(&BTreeSet::from([fixture(9)]), now);
            w.seen(fixture(9), [0, z], to, to, now)
        };
        // Walk 1: to the sofa, arriving; it sits 2 s (no ask).
        while z < sofa[1] {
            assert!(!step(&mut w, 1, sofa, z, t), "tick {t}");
            (z, t) = ((z + 70_000).min(sofa[1]), t + 1);
        }
        for _ in 0..40 {
            w.keep(&BTreeSet::new(), Micros::from(t) * TICK);
            t += 1;
        }
        // Walk 2: 6 m away.
        while z > away[1] {
            assert!(!step(&mut w, 2, away, z, t), "tick {t}");
            (z, t) = (z - 70_000, t + 1);
        }
        // Walk 3: back to the sofa, well within LONG of walk 1.
        assert!(Micros::from(t) * TICK < LONG);
        while z < sofa[1] {
            assert!(!step(&mut w, 3, sofa, z, t), "walk back, tick {t}");
            (z, t) = ((z + 70_000).min(sofa[1]), t + 1);
        }
    }

    /// #7686: a walk that stops asking its way (it waits its turn at a link) and goes on along the same leg resumes its
    /// watch: the time it waited is not counted, and it is not found stalled.
    #[test]
    fn a_wait_on_the_same_leg_is_not_counted() {
        let mut w = Watch::new();
        let to = [0, 50_000_000];
        let mut z = 0;
        for t in 0..600u32 {
            let now = Micros::from(t) * TICK;
            // Walking 2 s, then 2.5 s waiting, over and over.
            if t % 90 >= 40 {
                w.keep(&BTreeSet::new(), now);
                continue;
            }
            w.keep(&BTreeSet::from([fixture(9)]), now);
            assert!(!w.seen(fixture(9), [0, z], to, to, now), "tick {t}");
            z += 70_000;
        }
    }

    /// 0.132 A2-3, from lane D's repro on full Eden (a Soul behind a reading chair and a shelf of books, 3.1 to 3.4 m
    /// from its goal): a walker rocking to and fro, its line flipping between two corners within [`REACHED`] of it,
    /// each flip taken as a corner reached, which started the watch again every swing; it ran to the act's deadline.
    /// A corner it aimed at within the last [`WINDOW`] is no corner reached: it is found stalled within the window.
    #[test]
    fn a_walker_rocking_between_two_near_corners_is_stalled() {
        let mut w = Watch::new();
        let (a, b, goal) = (
            [800_000, 500_000],
            [-300_000, 600_000],
            [5_000_000, 5_000_000],
        );
        let mut x = 0i64;
        let mut right = true;
        let mut found = None;
        for t in 0..400u32 {
            let aim = if right { a } else { b };
            if w.seen(fixture(9), [x, 0], aim, goal, Micros::from(t) * TICK) {
                found = Some(t);
                break;
            }
            x += if right { 70_000 } else { -70_000 };
            if x >= 400_000 {
                right = false;
            } else if x <= 0 {
                right = true;
            }
        }
        let t = found.expect("found stalled, not rocking on to the deadline");
        assert!(
            Micros::from(t) * TICK <= WINDOW + 1_000_000,
            "within its {} s rule: tick {t}",
            WINDOW / 1_000_000
        );
    }
}
