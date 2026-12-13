//! The walkways of the open ground as a graph (#6525, the graph #6576 named): what a walk over the open ground may
//! follow instead of its straight line.
//!
//! - **A walkway** is a thing at the open ground's root laid along a line (its line, field 16, carried by the
//!   thing's place as its floor is, and the line's width, field 17) that holds a floor with no room: ground cover laid
//!   as a line. No kind is named; a footpath is one because of what it is, and a thing with a line but no floor (a
//!   hedge) is not.
//! - **The graph**: each line cut every [`CUT`] into points, in the things' id order and each line's own order, so the
//!   same tree gives the same graph however the map got there (a start, a restart, after edits). A point is kept only
//!   within [`NEAR`] of the map's dry open ground ([`Map::spot_near`]). Neighbouring kept points of one line are
//!   joined across at most [`GAP`] off that ground (a thing standing on the path is walked round), so a deck over
//!   water reached by links (a bridge's) is never in it; a low deck the ground is cut over as dry cover (a pier's) is
//!   open ground and stays. Points of two lines that lie within the sum of their half-widths are joined (where two
//!   paths meet).
//! - **The best points** ([`Walkways::best`]): one search over the graph from every point within [`REACH`] of the
//!   start, a metre off the graph weighed [`OFF`] over [`ON`] a metre on it; the walk leaves the graph where its
//!   weight so far plus the weighed straight rest to the goal is least. Equal weights go by the point's number.
//!
//! The graph is built on first need ([`Map::walkways`]), off the clock, in whole millimetres, and dropped whenever the
//! map's ground changes; it is never written to the log or a checkpoint.

use super::{Hop, Map, Mask, Route, Scratch, Spot};
use crate::ground::scene::{F_LINE, F_LINE_WIDTH, FLOOR, ROOM, xform_to};
use replica::encode::Value;
use replica::ids::Id;
use replica::pose::Vec3;
use replica::tree::Tree;
use replica::world_model::plain;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};

/// How far apart a line's points are cut, mm.
pub const CUT: i64 = 1_000;
/// How far off the map's dry open ground a line's point may lie and still be kept, mm: the ground is the walkable
/// ground shrunk by a body's radius, so a path's middle beside a lamp or a wall lies just off it. Its via point is the
/// nearest spot on the ground ([`Map::spot_near`]).
pub const NEAR: i64 = 1_500;
/// The longest stretch of a line off the dry ground that the graph still joins across, mm: a thing standing on a
/// path (a lamp, a bench) is walked round; a deck over water is a link, and the line stops at its ends.
pub const GAP: i64 = 4_000;
/// How far from the start a walk may join the graph, mm (#6525's B3).
pub const REACH: i64 = 20_000;
/// How long an open-ground walk must be, by today's line, before it may follow the walkways, mm (#6525).
pub const LEAST: u64 = 12_000;
/// The most a walk by the walkways may be over today's line: `BOUND.0 / BOUND.1` (1.25, #6525).
pub const BOUND: (u64, u64) = (5, 4);
/// A metre off the graph weighs `OFF / ON` metres on it (3/2, #6525's B3).
pub const OFF: u64 = 3;
pub const ON: u64 = 2;

/// The walkways of one map: their points (mm, the open ground's frame), each point's line and whether it is a corner of
/// that line, and the joins between them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Walkways {
    points: Vec<[i64; 2]>,
    line: Vec<u32>,
    corner: Vec<bool>,
    /// Each point's neighbours and the length to each, mm.
    next: Vec<Vec<(u32, u64)>>,
    /// The points by square of side `cell`, for the points near a place.
    cells: BTreeMap<(i64, i64), Vec<u32>>,
    cell: i64,
    /// Each point's line's half-width, mm.
    half: Vec<i64>,
}

/// How far apart [`Walkways::share_on`] reads a way, mm.
pub const READ: i64 = 500;
/// A share's whole.
pub const SHARE: u64 = 1_000;

/// How far `p` lies from the stretch `a`–`b`, mm.
fn to_stretch(p: [i64; 2], a: [i64; 2], b: [i64; 2]) -> u64 {
    let (ex, ez) = (i128::from(b[0] - a[0]), i128::from(b[1] - a[1]));
    let l2 = ex * ex + ez * ez;
    if l2 == 0 {
        return dist(p, a);
    }
    let t = (i128::from(p[0] - a[0]) * ex + i128::from(p[1] - a[1]) * ez).clamp(0, l2);
    let q = [a[0] + (ex * t / l2) as i64, a[1] + (ez * t / l2) as i64];
    dist(p, q)
}

fn dist(a: [i64; 2], b: [i64; 2]) -> u64 {
    let (x, z) = (i128::from(a[0] - b[0]), i128::from(a[1] - b[1]));
    (x * x + z * z).isqrt() as u64
}

impl Walkways {
    /// The graph of `lines` (each its points and its width, mm), keeping only the points `keep` holds.
    pub fn of(lines: &[(Vec<[i64; 2]>, i64)], keep: &dyn Fn([i64; 2]) -> bool) -> Walkways {
        let widest = lines.iter().map(|l| l.1).max().unwrap_or(0);
        let mut w = Walkways {
            cell: (10_000i64).max(widest),
            ..Walkways::default()
        };
        for (k, (line, width)) in lines.iter().enumerate() {
            let mut last: Option<u32> = None;
            for (s, seg) in line.windows(2).enumerate() {
                let (a, b) = (seg[0], seg[1]);
                let n = ((dist(a, b) as i64 + CUT - 1) / CUT).max(1);
                for i in (if s == 0 { 0 } else { 1 })..=n {
                    let p = [a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n];
                    if !keep(p) {
                        continue;
                    }
                    // Across a short gap (a thing standing on the path, where the walk goes round it) the line goes
                    // on; across a longer one (a deck over water) it stops.
                    if last.is_some_and(|l| dist(w.points[l as usize], p) > GAP as u64) {
                        last = None;
                    }
                    let at = w.points.len() as u32;
                    w.points.push(p);
                    w.line.push(k as u32);
                    w.corner.push(i == 0 || i == n);
                    w.next.push(Vec::new());
                    w.half.push(*width / 2);
                    if let Some(l) = last {
                        let len = dist(w.points[l as usize], p);
                        w.next[l as usize].push((at, len));
                        w.next[at as usize].push((l, len));
                    }
                    last = Some(at);
                }
            }
        }
        for (i, p) in w.points.iter().enumerate() {
            w.cells
                .entry((p[0].div_euclid(w.cell), p[1].div_euclid(w.cell)))
                .or_default()
                .push(i as u32);
        }
        // Where two lines meet: points of two lines within the sum of their half-widths.
        for a in 0..w.points.len() {
            for b in w.near(w.points[a], w.cell) {
                let (a32, b) = (a as u32, b as usize);
                if b <= a || w.line[a] == w.line[b] {
                    continue;
                }
                let g = dist(w.points[a], w.points[b]);
                if g <= (w.half[a] + w.half[b]) as u64 {
                    w.next[a].push((b as u32, g));
                    w.next[b].push((a32, g));
                }
            }
        }
        w
    }

    /// How many points and joins (each counted once) it has.
    pub fn counts(&self) -> (usize, usize) {
        let ends: usize = self.next.iter().map(Vec::len).sum();
        (self.points.len(), ends / 2)
    }

    /// Its points, mm, in their numbers' order.
    pub fn points(&self) -> &[[i64; 2]] {
        &self.points
    }

    /// Each point's joined part (the least point number in it).
    pub fn parts(&self) -> Vec<u32> {
        let mut part = vec![u32::MAX; self.points.len()];
        for s in 0..self.points.len() {
            if part[s] != u32::MAX {
                continue;
            }
            part[s] = s as u32;
            let mut stack = vec![s as u32];
            while let Some(a) = stack.pop() {
                for &(b, _) in &self.next[a as usize] {
                    if part[b as usize] == u32::MAX {
                        part[b as usize] = s as u32;
                        stack.push(b);
                    }
                }
            }
        }
        part
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    /// The points within `within` of `p` (mm), in their numbers' order.
    fn near(&self, p: [i64; 2], within: i64) -> Vec<u32> {
        let r = (within + self.cell - 1) / self.cell.max(1);
        let (ci, cj) = (p[0].div_euclid(self.cell), p[1].div_euclid(self.cell));
        let mut out = Vec::new();
        for i in ci - r..=ci + r {
            for j in cj - r..=cj + r {
                for &k in self.cells.get(&(i, j)).into_iter().flatten() {
                    if dist(self.points[k as usize], p) <= within as u64 {
                        out.push(k);
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// Whether `p` (mm) lies on a walkway: within its line's half-width of a stretch of the graph.
    pub fn on(&self, p: [i64; 2]) -> bool {
        let widest = self.half.iter().copied().max().unwrap_or(0);
        self.near(p, widest + CUT).into_iter().any(|k| {
            let (a, h) = (self.points[k as usize], self.half[k as usize]);
            dist(a, p) <= h as u64
                || self.next[k as usize].iter().any(|&(j, _)| {
                    let b = self.points[j as usize];
                    self.line[j as usize] == self.line[k as usize]
                        && to_stretch(p, a, b) <= h as u64
                })
        })
    }

    /// How much of the straight way from `a` to `b` lies on a walkway ([`Walkways::on`]), read every [`READ`]: its
    /// share in parts of [`SHARE`].
    pub fn share_on(&self, a: [i64; 2], b: [i64; 2]) -> u64 {
        let n = (dist(a, b) as i64 / READ).max(1);
        let on = (0..n)
            .filter(|&i| {
                // The middle of each read's stretch.
                let (u, v) = (2 * i + 1, 2 * n);
                self.on([a[0] + (b[0] - a[0]) * u / v, a[1] + (b[1] - a[1]) * u / v])
            })
            .count() as u64;
        on * SHARE / n as u64
    }

    /// The nearest point to `p` within `within` (mm) and its distance; equal distances by number.
    pub fn nearest(&self, p: [i64; 2], within: i64) -> Option<(u32, u64)> {
        self.near(p, within)
            .into_iter()
            .map(|k| (k, dist(self.points[k as usize], p)))
            .min_by_key(|&(k, d)| (d, k))
    }

    /// The way along the graph between `from` and `to` (mm) by the best points: on at a point within [`REACH`] of
    /// `from`, off where the weight so far and the weighed straight rest to `to` are least. Its via points: where it
    /// joins and leaves, each corner of a line it follows and each end of a join between two lines; `None` when no
    /// point lies within reach.
    pub fn best(&self, from: [i64; 2], to: [i64; 2]) -> Option<Vec<[i64; 2]>> {
        let starts = self.near(from, REACH);
        if starts.is_empty() {
            return None;
        }
        let n = self.points.len();
        let mut cost = vec![u64::MAX; n];
        let mut prev = vec![u32::MAX; n];
        let mut heap = BinaryHeap::new();
        for k in starts {
            let c = OFF * dist(self.points[k as usize], from);
            cost[k as usize] = c;
            heap.push(Reverse((c, k)));
        }
        let rest = |k: u32| OFF * dist(self.points[k as usize], to);
        let mut best: Option<(u64, u32)> = None;
        while let Some(Reverse((c, u))) = heap.pop() {
            if c > cost[u as usize] {
                continue;
            }
            // Every point still queued weighs at least `c`, and so leaving there at least `c`.
            if best.is_some_and(|(b, _)| c > b) {
                break;
            }
            let leave = (c + rest(u), u);
            if best.is_none_or(|b| leave < b) {
                best = Some(leave);
            }
            for &(v, l) in &self.next[u as usize] {
                let c2 = c + ON * l;
                // Only a cheaper way rewrites a point's way in: ties keep the first, which the queue's order fixes, so
                // two points a zero-length join apart never each name the other.
                if c2 < cost[v as usize] {
                    cost[v as usize] = c2;
                    prev[v as usize] = u;
                    heap.push(Reverse((c2, v)));
                }
            }
        }
        let (_, exit) = best?;
        let mut path = vec![exit];
        while let Some(&k) = path.last()
            && prev[k as usize] != u32::MAX
        {
            path.push(prev[k as usize]);
        }
        path.reverse();
        let last = path.len() - 1;
        Some(
            path.iter()
                .enumerate()
                .filter(|&(i, &k)| {
                    let line = self.line[k as usize];
                    i == 0
                        || i == last
                        || self.corner[k as usize]
                        || self.line[path[i - 1] as usize] != line
                        || self.line[path[i + 1] as usize] != line
                })
                .map(|(_, &k)| self.points[k as usize])
                .collect(),
        )
    }
}

/// The walkways at the root of the open ground `ground` in `tree`: each thing with a line and a line width that holds
/// a floor with no room, in the things' id order, its line and width in mm.
pub fn lines_of(tree: &Tree, ground: Id) -> Vec<(Vec<[i64; 2]>, i64)> {
    let Some(gh) = tree.handle(ground) else {
        return Vec::new();
    };
    let mut found: Vec<(Id, Vec<[i64; 2]>, i64)> = Vec::new();
    for &c in tree.children(gh).unwrap_or_default().iter() {
        let Some(n) = tree.node(c) else { continue };
        let f = n.fields();
        let (Some(Value::Array(ps)), Some(w)) = (f.get(&F_LINE), f.get(&F_LINE_WIDTH)) else {
            continue;
        };
        let int = |v: &Value| match v {
            Value::Uint(u) => i64::try_from(*u).ok(),
            Value::Nint(k) => i64::try_from(*k).ok().map(|k| -1 - k),
            _ => None,
        };
        let Some(width) = int(w).filter(|w| *w > 0) else {
            continue;
        };
        let line: Option<Vec<[i64; 2]>> = ps
            .iter()
            .map(|p| match p {
                Value::Array(xz) if xz.len() >= 2 => Some([int(&xz[0])?, int(&xz[1])?]),
                _ => None,
            })
            .collect();
        let Some(line) = line.filter(|l| l.len() >= 2) else {
            continue;
        };
        // The line where the thing stands now, as its floor is read (a god's move changes only its pose).
        let Ok(x) = xform_to(tree, c, gh) else {
            continue;
        };
        let line: Option<Vec<[i64; 2]>> = line
            .iter()
            .map(|p| {
                let w = x.point(Vec3::new(p[0] * 1000, 0, p[1] * 1000)).ok()?;
                Some([w.x.div_euclid(1000), w.z.div_euclid(1000)])
            })
            .collect();
        let Some(line) = line else { continue };
        let kids = tree.children(c).unwrap_or_default();
        let cover = kids.iter().any(|&k| {
            tree.node(k)
                .is_some_and(|fl| plain(fl.kind().as_str()) == FLOOR)
                && !tree.children(k).unwrap_or_default().iter().any(|&r| {
                    tree.node(r)
                        .is_some_and(|r| plain(r.kind().as_str()) == ROOM)
                })
        });
        if cover {
            found.push((n.id(), line, width));
        }
    }
    found.sort_by_key(|f| f.0);
    found.into_iter().map(|(_, l, w)| (l, w)).collect()
}

impl Map {
    /// The walkways of the open ground `ground` as this map's dry ground holds them, built on first need from `tree`
    /// and dropped when the map's ground changes ([`Map::replace`], [`Map::replace_squares`]).
    pub fn walkways(&self, tree: &Tree, ground: Id) -> std::sync::Arc<Walkways> {
        self.walkways
            .get_or_init(|| {
                let keep = |p: [i64; 2]| {
                    self.spot_near(ground, Vec3::new(p[0] * 1000, 0, p[1] * 1000), NEAR)
                        .is_some()
                };
                std::sync::Arc::new(Walkways::of(&lines_of(tree, ground), &keep))
            })
            .clone()
    }
}

/// A walk by the walkways (#6525): its via points, the open ground's squares its stretches cross, its lengths (mm), and
/// how much of it lies on a walkway, mm.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ByWalkways {
    pub via: Vec<Spot>,
    pub squares: Vec<(i32, i32)>,
    pub walked: u64,
    pub length: u64,
    pub along: u64,
}

impl Map {
    /// [`Map::by_walkways_in`] with the map's own scratch.
    pub fn by_walkways(
        &mut self,
        tree: &Tree,
        open: Id,
        has: Mask,
        ends: (Spot, Spot),
        route: &Route,
        shortest: u64,
    ) -> Result<ByWalkways, &'static str> {
        let mut scratch = std::mem::take(&mut self.scratch);
        let w = self.by_walkways_in(&mut scratch, tree, open, has, ends, route, shortest);
        self.keep(&mut scratch);
        self.scratch = scratch;
        w
    }

    /// The walk from `from` to `to` by the open ground's walkways, when it is the one to take (#6525): `route` crosses
    /// only the open ground `open` and today's walk of it (`shortest`, mm) is over [`LEAST`]; the walkways' best
    /// points ([`Walkways::best`]) give via points, each stretch between two walked by its own route, none across a
    /// link; and the whole is at most [`BOUND`] times `shortest` with at least half of it on a walkway (all of it
    /// between where it joins the walkways and where it leaves them, and the share of its ways on and off that lies on
    /// one, [`Walkways::share_on`]). Otherwise today's route stands. It reads only the map and the
    /// tree, so the same ground and ask give the same walk after a restart and on a replay. A walk not taken names why
    /// (`walkways-…`).
    #[allow(clippy::too_many_arguments)]
    pub fn by_walkways_in(
        &self,
        sc: &mut Scratch,
        tree: &Tree,
        open: Id,
        has: Mask,
        (from, to): (Spot, Spot),
        route: &Route,
        shortest: u64,
    ) -> Result<ByWalkways, &'static str> {
        let outdoors = |s: Spot| {
            let at = self.patch_of(s.piece);
            at.node == open && at.square.is_some()
        };
        let only_open = route.hops.iter().all(|h| match h {
            Hop::Patch { at, .. } => at.node == open && at.square.is_some(),
            Hop::Link { .. } => false,
        });
        if shortest <= LEAST {
            return Err("walkways-short");
        }
        if !only_open || !outdoors(from) || !outdoors(to) {
            return Err("walkways-not-open-ground");
        }
        let ways = self.walkways(tree, open);
        let xz = |s: Spot| [s.at[0], s.at[2]];
        let points = ways.best(xz(from), xz(to)).ok_or("walkways-none-near")?;
        let most = shortest * BOUND.0 / BOUND.1;
        // The straight lengths are the least each stretch may be: a way already too long is not searched.
        let mut straight = 0u64;
        let mut at = xz(from);
        for &p in points.iter().chain([&xz(to)]) {
            straight += dist(at, p);
            at = p;
        }
        if straight > most {
            return Err("walkways-too-long");
        }
        let mut via = Vec::with_capacity(points.len());
        for p in &points {
            via.push(
                self.spot_near(open, Vec3::new(p[0] * 1000, 0, p[1] * 1000), NEAR)
                    .ok_or("walkways-off-ground")?,
            );
        }
        let (mut walked, mut length, mut along) = (0u64, 0u64, 0u64);
        let mut squares: Vec<(i32, i32)> = Vec::new();
        let stops: Vec<Spot> = [from]
            .into_iter()
            .chain(via.iter().copied())
            .chain([to])
            .collect();
        for (k, w) in stops.windows(2).enumerate() {
            let r = self
                .route_in(sc, tree, w[0], w[1], has)
                .map_err(|_| "walkways-no-route")?;
            for h in &r.hops {
                match h {
                    Hop::Patch { at, .. } if at.node == open => {
                        if let Some(sq) = at.square
                            && squares.last() != Some(&sq)
                        {
                            squares.push(sq);
                        }
                    }
                    _ => return Err("walkways-across-a-link"),
                }
            }
            let wk = self.walked_in(sc, &r, w[0], w[1]);
            walked += wk;
            length += r.length;
            // Along the graph between its via points the walk is on the walkway; on its way on and off, as much as
            // its straight way there lies on one (a start beside a path is often on it already).
            along += if k > 0 && k + 2 < stops.len() {
                wk
            } else {
                wk * ways.share_on(xz(w[0]), xz(w[1])) / SHARE
            };
            if walked > most {
                return Err("walkways-too-long");
            }
        }
        if 2 * along < walked {
            return Err("walkways-mostly-off");
        }
        Ok(ByWalkways {
            via,
            squares,
            walked,
            length: length.max(walked),
            along,
        })
    }
}
