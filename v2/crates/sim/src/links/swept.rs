//! The room a body needs along a crossing (#8412): whether a body whose feet follow a line from one walking surface
//! to another meets a solid on the way. A crossing's two ends standing clear says nothing of what lies between them:
//! a wall across the middle of the line, a post beside it or a soffit over it stops a whole body though both ends
//! are open floor.
//!
//! - **The body.** A disc of `reach` µm round its centre on the ground plane (its class's radius and the clearance
//!   the floors are cut with, `ground::MARGIN`), from [`BODY_LOW`] to [`BODY_HIGH`] above its feet: the span a box
//!   blocks a body on a floor by (`ground`'s cut), taken here above the line's own height at each point, so a tread
//!   or the far floor's edge under the feet is no obstacle and a soffit the head would meet part-way up is one.
//! - **The line and the solids** are in one frame, µm: the crossing's line as the mover follows it, and the boxes of
//!   whatever stands near it ([`Solid`]: a quadrilateral outline, from `y0` to `y1`).
//! - **Exact, both ways.** Each stretch of the line is cut to the part where the body's span meets the box's, and
//!   that part's distance to the outline is compared with `reach` in whole numbers; nothing is sampled, so a thin
//!   board is not stepped over between samples, and the line reversed meets the same solids.
//!
//! - **What carries the crossing is no obstacle on it.** A flight's own body is a box as coarse as any other (a whole
//!   flight is one box from the floor to the ceiling, its treads inside it), and a body on the flight's line is inside
//!   that box all the way up. No entry says which box that is, so it is told by its geometry alone, whatever it is
//!   and whoever owns it ([`carries`]): each time the body meets it, the body walks out over its top, and it is
//!   never under it. On each pass of the line over the solid's outline on which the body meets it, within the
//!   body's reach along the line from that pass the feet stand no lower than a step below the solid's top, where a
//!   box on a floor stops blocking a body; and nowhere over its outline is any of the body's span below its
//!   underside. One pass over its top excuses no other through it. [`in_the_way`] leaves such a solid out. A table,
//!   a partition and a soffit are never that: the line leaves them with their tops still standing over the feet, or
//!   passes under.
//!   Nor is a floor with no opening for its flight, or a shelf across a ladder: the line comes out on its top, but
//!   through it from below. The limit of telling by geometry: a thing standing on a flight under the line, low
//!   enough that the line out-climbs it within the body's reach of leaving it (its top no more than a step, and
//!   the line's rise over that reach, above the feet there: on a 35° flight about 460 mm), is taken for part of
//!   what is climbed. And a meeting beside a solid, never over it, is excused when the stretches on which the
//!   body meets the solid run on unbroken to a pass that is carried: a line along a wall's face that then climbs
//!   onto the wall.
//!
//! Not here: which solids are near a crossing (`Building::read_sized` gives the owning building's and what stands
//! in it; what stands beside it on the open ground or on a neighbour is #8498).

use crate::ground::scene::Solid;
use crate::ground::{BODY_HIGH, BODY_LOW};
use replica::pose::Vec3;

/// How far outside a solid's outline, µm, a corner of the line still lies on its edge: facts are whole millimetres, so
/// a line's point, a box's centre and its half-size are each up to half a millimetre off on an axis, together under
/// 2 mm across an edge.
const EDGE: i64 = 2_000;

/// A solid met on a crossing: its place in the solids given, and the first stretch of the line that meets it (0 is
/// from the line's first point to its second).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Met {
    pub stretch: usize,
    pub solid: usize,
}

/// The solids a body of `reach` µm meets as its feet follow `line`, each once at the first stretch that meets it, in
/// the line's order. A line of one point is the body standing there.
pub fn met(line: &[Vec3], solids: &[Solid], reach: i64) -> Vec<Met> {
    let mut out = Vec::new();
    for (k, s) in solids.iter().enumerate() {
        let first = match line {
            [] => None,
            [p] => stretch_meets(*p, *p, s, reach).then_some(0),
            _ => line
                .windows(2)
                .position(|w| stretch_meets(w[0], w[1], s, reach)),
        };
        if let Some(stretch) = first {
            out.push(Met { stretch, solid: k });
        }
    }
    out.sort();
    out
}

/// Whether a body of `reach` µm following `line` meets none of `solids`.
pub fn clear(line: &[Vec3], solids: &[Solid], reach: i64) -> bool {
    met(line, solids, reach).is_empty()
}

/// The solids in a body's way on `line`: those it meets ([`met`]) that do not carry the line ([`carries`]).
pub fn in_the_way(line: &[Vec3], solids: &[Solid], reach: i64) -> Vec<Met> {
    let mut out = met(line, solids, reach);
    out.retain(|m| !carries(line, &solids[m.solid], reach));
    out
}

/// Whether `s` carries `line` for a body of `reach` µm: each time the body meets it, the body walks out over its top,
/// and it is never under it.
///
/// - A pass is one unbroken part of the line over the solid's outline; a corner of the line nearer than [`EDGE`] to
///   the outline does not break it (a flight's line that turns on the edge of the flight's own box, a millimetre
///   outside it by the rounding of its facts). A pass is carried when, no further than the body's reach along the
///   line from it (on it, on, or back), the feet stand no lower than a step ([`BODY_LOW`]) below the solid's top:
///   part of the body is still over the place its centre left the solid by when the solid's top is a step or less
///   over its feet, where a box on a floor stops blocking it.
/// - Every pass on which the body's span meets the solid's is carried, and so is some pass in every run of
///   stretches on which the body meets the solid ([`met`]'s test of a stretch), or on the stretch next to the run.
///   One pass over its top does not excuse another through it, nor a meeting elsewhere on the line that never comes
///   over it.
/// - Nowhere the line passes over the outline do the feet stand more than a step below the solid's underside: there
///   part of the body's span would be under it, and what is over a body does not carry it.
///
/// Such a solid is what the body climbs (a flight's own body, the floor it lands on); one the line passes beside,
/// under, up through from below, or through and away from while its top still stands higher is not.
///
/// The distance along the line is its length on the plan, each stretch's rounded up to a whole µm and each part's
/// ends rounded inwards, so rounding only ever refuses. The same both ways.
pub fn carries(line: &[Vec3], s: &Solid, reach: i64) -> bool {
    let ring = s.ring.map(|c| [i128::from(c[0]), i128::from(c[1])]);
    // Which way round the outline runs; one of no area carries nothing.
    let turn: i128 = (0..4)
        .map(|k| {
            let (c, e) = (ring[k], ring[(k + 1) % 4]);
            c[0] * e[1] - c[1] * e[0]
        })
        .sum::<i128>()
        .signum();
    if turn == 0 {
        return false;
    }
    let least = i128::from(s.y1) - i128::from(BODY_LOW) * 1000;
    // The feet's height below which part of the body's span is under the solid's underside.
    let under = i128::from(s.y0) - i128::from(BODY_LOW) * 1000;
    // The part of a stretch over the outline, as fractions of it: from `t0` to `t1`, each (above, below).
    let over = |p: P, q: P| -> Option<[(i128, i128); 2]> {
        let (mut t0, mut t1): ((i128, i128), (i128, i128)) = ((0, 1), (1, 1));
        for k in 0..4 {
            let (c, e) = (ring[k], ring[(k + 1) % 4]);
            let (f0, f1) = (turn * cross(c, e, p), turn * cross(c, e, q));
            if f0 < 0 && f1 < 0 {
                return None;
            }
            if f0 < 0 {
                let t = (-f0, f1 - f0);
                if t.0 * t0.1 > t0.0 * t.1 {
                    t0 = t;
                }
            } else if f1 < 0 {
                let t = (f0, f0 - f1);
                if t.0 * t1.1 < t1.0 * t.1 {
                    t1 = t;
                }
            }
        }
        (t0.0 * t1.1 <= t1.0 * t0.1).then_some([t0, t1])
    };
    // The part of a stretch where the feet stand at `least` or higher, as fractions of it.
    let high = |ay: i128, by: i128| -> Option<[(i128, i128); 2]> {
        match (ay >= least, by >= least) {
            (true, true) => Some([(0, 1), (1, 1)]),
            (false, false) => None,
            (false, true) => Some([(least - ay, by - ay), (1, 1)]),
            (true, false) => Some([(0, 1), (ay - least, ay - by)]),
        }
    };
    // Each part as a span of the distance walked along the line, µm, its ends rounded inwards.
    let mut highs: Vec<[i128; 2]> = Vec::new();
    // Each pass over the outline: its span (emptied by the rounding, it is carried by nothing), and whether the
    // body's span meets the solid's on it.
    let mut passes: Vec<([i128; 2], bool)> = Vec::new();
    // The pass that reaches the end of the stretch before, or stays on the outline's edge to it, to go on with; the
    // runs of stretches on which the body meets the solid, each by the passes on it.
    let mut open: Option<usize> = None;
    let mut runs: Vec<Vec<usize>> = Vec::new();
    let mut in_run = false;
    // The pass with a part on the stretch before: a run takes the pass on the stretch next to it at either end too
    // (a ladder beside a deck, then the step onto its top).
    let mut beside: Option<usize> = None;
    // The feet's height below which the body's span is wholly under the solid.
    let clear_under = i128::from(s.y0) - i128::from(BODY_HIGH) * 1000;
    let mut walked: i128 = 0;
    let ends = |from: i128, len: i128, [t0, t1]: [(i128, i128); 2]| -> [i128; 2] {
        let lo = from + (t0.0 * len + t0.1 - 1).div_euclid(t0.1);
        let hi = from + (t1.0 * len).div_euclid(t1.1);
        [lo, hi]
    };
    let span = |from: i128, len: i128, part: [(i128, i128); 2]| -> Option<[i128; 2]> {
        let [lo, hi] = ends(from, len, part);
        (lo <= hi).then_some([lo, hi])
    };
    let one = [line.first().copied().unwrap_or(Vec3::ZERO); 2];
    let stretches: Vec<[Vec3; 2]> = match line {
        [] => return false,
        [_] => vec![one],
        _ => line.windows(2).map(|w| [w[0], w[1]]).collect(),
    };
    for [a, b] in stretches {
        let p: P = [i128::from(a.x), i128::from(a.z)];
        let q: P = [i128::from(b.x), i128::from(b.z)];
        let l2 = ((q[0] - p[0]).pow(2) + (q[1] - p[1]).pow(2)) as u128;
        let len = l2.isqrt() as i128;
        let len = len + i128::from((len * len) as u128 != l2);
        let part = over(p, q);
        // Under it anywhere, it carries nothing: the feet rise evenly, so they are lowest at an end of the part.
        let (ay, by) = (i128::from(a.y), i128::from(b.y));
        let below = |&(n, d): &(i128, i128)| ay * d + (by - ay) * n < under * d;
        if part.is_some_and(|ends| ends.iter().any(below)) {
            return false;
        }
        // The run of meeting stretches this one belongs to, if the body meets the solid on it.
        let meeting = stretch_meets(a, b, s, reach);
        if meeting && !in_run {
            runs.push(beside.into_iter().collect());
        }
        let ended = in_run && !meeting;
        in_run = meeting;
        beside = None;
        let before = open.take();
        // The outline is convex: between its last point over the outline and this end the line is no further out.
        let on_edge = (0..4).any(|k| near(q, ring[k], ring[(k + 1) % 4], i128::from(EDGE)));
        if let Some(t) = part {
            // The feet at each end of the part, against the heights between which the body's span meets the solid's.
            let feet = |&(n, d): &(i128, i128)| (ay * d + (by - ay) * n, d);
            let (f0, f1) = (feet(&t[0]), feet(&t[1]));
            let meets = (f0.0 < least * f0.1 || f1.0 < least * f1.1)
                && (f0.0 > clear_under * f0.1 || f1.0 > clear_under * f1.1);
            let [lo, hi] = ends(walked, len, t);
            let k = match before {
                // The pass that ended the stretch before goes on from this one's start.
                Some(k) => {
                    passes[k].0[1] = hi;
                    passes[k].1 |= meets;
                    k
                }
                None => {
                    passes.push(([lo, hi], meets));
                    passes.len() - 1
                }
            };
            if (meeting || ended) && runs.last().is_some_and(|run| !run.contains(&k)) {
                runs.last_mut().unwrap().push(k);
            }
            beside = Some(k);
            if t[1].0 == t[1].1 || on_edge {
                open = Some(k);
            }
        } else if on_edge {
            open = before;
        }
        highs.extend(high(ay, by).and_then(|t| span(walked, len, t)));
        walked += len;
    }
    let r = i128::from(reach);
    let carried: Vec<bool> = passes
        .iter()
        .map(|(o, _)| o[0] <= o[1] && highs.iter().any(|h| h[0] - o[1] < r && o[0] - h[1] < r))
        .collect();
    carried.contains(&true)
        && passes
            .iter()
            .zip(&carried)
            .all(|((_, meets), c)| !meets || *c)
        && runs.iter().all(|run| run.iter().any(|&k| carried[k]))
}

type P = [i128; 2];

/// Whether the body meets `s` anywhere on the stretch from `a` to `b`.
fn stretch_meets(a: Vec3, b: Vec3, s: &Solid, reach: i64) -> bool {
    // The feet's heights at which the body's span meets the box's: strictly between these.
    let lo = i128::from(s.y0) - i128::from(BODY_HIGH) * 1000;
    let hi = i128::from(s.y1) - i128::from(BODY_LOW) * 1000;
    let (ay, by) = (i128::from(a.y), i128::from(b.y));
    // The stretch by its rise: the feet stand at `ay ± n` for `n` in 0..=d.
    let d = (by - ay).abs();
    let (n0, n1, d) = if d == 0 {
        if ay <= lo || ay >= hi {
            return false;
        }
        (0, 1, 1)
    } else {
        let (from, to) = if by > ay {
            (lo - ay, hi - ay)
        } else {
            (ay - hi, ay - lo)
        };
        if from >= to || from >= d || to <= 0 {
            return false;
        }
        (from.max(0), to.min(d), d)
    };
    let at = |n: i128| -> P {
        let part = |u: i64, v: i64| {
            let (u, v) = (i128::from(u), i128::from(v));
            u + ((v - u) * n * 2 + d).div_euclid(2 * d)
        };
        [part(a.x, b.x), part(a.z, b.z)]
    };
    let (p, q) = (at(n0), at(n1));
    let ring = s.ring.map(|c| [i128::from(c[0]), i128::from(c[1])]);
    let r = i128::from(reach);
    // Far off: the outline's bounds and the stretch's, apart by the reach or more on an axis.
    for axis in 0..2 {
        let (lo, hi) = (p[axis].min(q[axis]) - r, p[axis].max(q[axis]) + r);
        let (c0, c1) = ring.iter().fold((i128::MAX, i128::MIN), |m, c| {
            (m.0.min(c[axis]), m.1.max(c[axis]))
        });
        if c1 <= lo || c0 >= hi {
            return false;
        }
    }
    if inside(&ring, p) || inside(&ring, q) {
        return true;
    }
    (0..4).any(|k| {
        let (c, e) = (ring[k], ring[(k + 1) % 4]);
        crosses(p, q, c, e) || near(p, c, e, r) || near(q, c, e, r) || near(c, p, q, r)
    })
}

fn cross(o: P, a: P, b: P) -> i128 {
    (a[0] - o[0]) * (b[1] - o[1]) - (a[1] - o[1]) * (b[0] - o[0])
}

/// Whether `p` lies inside the outline, whichever way round it runs (its edge is [`near`]'s).
fn inside(ring: &[P; 4], p: P) -> bool {
    let mut sign = 0;
    for k in 0..4 {
        let c = cross(ring[k], ring[(k + 1) % 4], p).signum();
        if c != 0 {
            if sign != 0 && c != sign {
                return false;
            }
            sign = c;
        }
    }
    sign != 0
}

/// Whether the segments `p`–`q` and `a`–`b` cross, each passing through the other.
fn crosses(p: P, q: P, a: P, b: P) -> bool {
    cross(p, q, a).signum() * cross(p, q, b).signum() < 0
        && cross(a, b, p).signum() * cross(a, b, q).signum() < 0
}

/// Whether `p` is nearer than `r` to the segment `a`–`b`.
fn near(p: P, a: P, b: P, r: i128) -> bool {
    let (ex, ez) = (b[0] - a[0], b[1] - a[1]);
    let (px, pz) = (p[0] - a[0], p[1] - a[1]);
    let l2 = ex * ex + ez * ez;
    let dot = px * ex + pz * ez;
    if l2 == 0 || dot <= 0 {
        return px * px + pz * pz < r * r;
    }
    if dot >= l2 {
        let (qx, qz) = (p[0] - b[0], p[1] - b[1]);
        return qx * qx + qz * qz < r * r;
    }
    let c = px * ez - pz * ex;
    c * c < r * r * l2
}

#[cfg(test)]
mod tests {
    use super::*;

    const MM: i64 = 1000;
    /// A standard body with its clearance, µm.
    const REACH: i64 = 340 * MM;

    /// A box from `x0` to `x1` and `z0` to `z1`, `y0` to `y1` high, mm.
    fn solid(x: [i64; 2], z: [i64; 2], y: [i64; 2]) -> Solid {
        Solid {
            ring: [
                [x[0] * MM, z[0] * MM],
                [x[1] * MM, z[0] * MM],
                [x[1] * MM, z[1] * MM],
                [x[0] * MM, z[1] * MM],
            ],
            y0: y[0] * MM,
            y1: y[1] * MM,
            loose: false,
        }
    }

    /// Two small surfaces 400 mm apart in height: a crossing 2 m long from the lower, at 0, up to the upper.
    fn ascent() -> Vec<Vec3> {
        vec![Vec3::new(0, 0, 0), Vec3::new(2000 * MM, 400 * MM, 0)]
    }

    fn back(line: &[Vec3]) -> Vec<Vec3> {
        line.iter().rev().copied().collect()
    }

    /// Met on the way up and on the way back alike.
    fn both(solids: &[Solid]) -> bool {
        let up = !clear(&ascent(), solids, REACH);
        let down = !clear(&back(&ascent()), solids, REACH);
        assert_eq!(up, down, "the way back meets what the way up meets");
        up
    }

    #[test]
    fn an_open_ascent_and_its_return_are_clear() {
        // A wall at the reach on each side, a ceiling the highest head only reaches, and a tread under the feet,
        // its top where the line passes over its middle: nothing met.
        let around = [
            solid([-500, 2500], [340, 400], [0, 3000]),
            solid([-500, 2500], [-400, -340], [0, 3000]),
            solid([-500, 2500], [-400, 400], [2200, 2300]),
            solid([900, 1100], [-400, 400], [0, 200]),
        ];
        assert!(!both(&around));
    }

    #[test]
    fn a_low_soffit_over_the_middle_is_met_though_both_ends_are_clear() {
        // 1900 mm over the lower surface, from 800 to 1200 mm along: at 1000 mm the feet are 200 up, the head 2000.
        let soffit = [solid([800, 1200], [-400, 400], [1900, 2000])];
        assert!(both(&soffit));
        let ends = [ascent()[0], ascent()[1]];
        assert!(clear(&ends[..1], &soffit, REACH) && clear(&ends[1..], &soffit, REACH));
        // The body is under it until its edge is 340 mm past the soffit's far end, 1540 mm along, its head at 2108:
        // a soffit there or higher is cleared all the way, one a little lower is met by the body's back.
        assert!(!both(&[solid([800, 1200], [-400, 400], [2108, 2200])]));
        assert!(both(&[solid([800, 1200], [-400, 400], [2100, 2200])]));
    }

    #[test]
    fn a_post_beside_the_middle_is_met_within_the_bodys_reach_only() {
        // A 100 mm post, its near face 300 mm from the line: inside a standard body with its clearance.
        assert!(both(&[solid([950, 1050], [300, 400], [0, 3000])]));
        // At the reach exactly, and beyond: clear.
        assert!(!both(&[solid([950, 1050], [340, 440], [0, 3000])]));
        // A smaller body passes the nearer post.
        let near_post = [solid([950, 1050], [300, 400], [0, 3000])];
        assert!(clear(&ascent(), &near_post, 260 * MM));
    }

    #[test]
    fn a_thing_across_the_middle_is_met_though_both_ends_are_clear() {
        // A table 750 mm high across the line from 900 to 1100 mm along; a board 2 mm thick the same.
        for across in [
            solid([900, 1100], [-600, 600], [0, 750]),
            solid([999, 1001], [-600, 600], [0, 2500]),
        ] {
            let one = [across];
            assert!(both(&one));
            assert!(clear(&ascent()[..1], &one, REACH) && clear(&ascent()[1..], &one, REACH));
        }
    }

    #[test]
    fn what_the_feet_step_over_is_not_met_and_what_stands_higher_is() {
        // A board across the line 1000 mm along. The body first reaches it with its centre 660 mm along, its feet 132
        // up: a top no more than 220 over those feet is stepped over all the way, a higher one is met.
        let low = |top| [solid([1000, 1002], [-600, 600], [0, top])];
        assert!(!both(&low(351)));
        assert!(both(&low(353)));
    }

    #[test]
    fn what_the_body_walks_out_over_the_top_of_carries_it_and_is_not_in_the_way() {
        // A flight's own body: one box under the whole rise, from the lower floor to the upper, as wide as the
        // flight. The body is inside it all the way up and comes out on its top.
        let flight = solid([0, 2000], [-475, 475], [0, 400]);
        // The floor the flight lands on: a slab beyond its top.
        let landing = solid([2000, 4000], [-1500, 1500], [250, 400]);
        // A table across the middle, a wall across it, and a soffit over it: passed below their tops, or under.
        let table = solid([900, 1100], [-600, 600], [0, 950]);
        let wall = solid([999, 1001], [-600, 600], [0, 2500]);
        let soffit = solid([800, 1200], [-400, 400], [1900, 2000]);
        let all = [flight, landing, table, wall, soffit];
        for line in [ascent(), back(&ascent())] {
            assert!(carries(&line, &all[0], REACH) && carries(&line, &all[1], REACH));
            assert!(!carries(&line, &all[2], REACH) && !carries(&line, &all[3], REACH));
            assert!(!carries(&line, &all[4], REACH));
            // The landing's top is never more than a step over the feet: not met. The flight's own body is.
            let meets: Vec<usize> = met(&line, &all, REACH).iter().map(|m| m.solid).collect();
            assert_eq!(
                meets,
                vec![0, 2, 3, 4],
                "the body is inside the flight's own box"
            );
            let way: Vec<usize> = in_the_way(&line, &all, REACH)
                .iter()
                .map(|m| m.solid)
                .collect();
            assert_eq!(
                way,
                vec![2, 3, 4],
                "only what does not carry it is in its way"
            );
        }
        // A box beside the line, its top at the line's height: the line never passes over it.
        assert!(!carries(
            &ascent(),
            &solid([0, 2000], [100, 475], [0, 400]),
            REACH
        ));
    }

    #[test]
    fn a_coarse_box_the_line_leaves_below_its_top_carries_it_only_within_the_bodys_reach() {
        // The line rises 1 in 5. A box under its first 1000 mm: the centre leaves it with the feet 200 up. Within
        // the body's reach along the line (340 mm, 68 mm of rise) the feet reach 268: a top less than 220 over that
        // carries the line, as a coarse flight box does whose line's last rise is on the landing beyond; a higher
        // one does not, and neither does the same box under a smaller body, whose reach ends sooner.
        let coarse = |top| solid([0, 1000], [-475, 475], [0, top]);
        for line in [ascent(), back(&ascent())] {
            assert!(carries(&line, &coarse(487), REACH));
            assert!(!carries(&line, &coarse(489), REACH));
            assert!(!carries(&line, &coarse(487), 260 * MM));
            assert!(in_the_way(&line, &[coarse(487)], REACH).is_empty());
            assert_eq!(in_the_way(&line, &[coarse(489)], REACH).len(), 1);
        }
    }

    #[test]
    fn what_the_line_passes_through_and_then_rises_beside_does_not_carry_it() {
        // A line that crosses the end of a long low wall, turns, and climbs along it 300 mm from its face: the body
        // stays within reach of the wall and its feet end over the wall's top, but further along the line than the
        // body's reach from where the centre left the wall. The wall is in the way.
        let wall = solid([-100, 0], [-3000, 100], [0, 800]);
        let line = [
            Vec3::new(-600 * MM, 0, 0),
            Vec3::new(300 * MM, 0, 0),
            Vec3::new(300 * MM, 1000 * MM, -2500 * MM),
        ];
        for line in [line.to_vec(), back(&line)] {
            assert!(!carries(&line, &wall, REACH));
            assert_eq!(
                in_the_way(&line, std::slice::from_ref(&wall), REACH).len(),
                1
            );
        }
        // A switchback: the lower run passes through a low wall, the upper run passes back beside it, 300 mm off,
        // with the feet over its top. Near on the plan, far along the line: in the way.
        let low = solid([900, 1100], [-600, 150], [0, 800]);
        let turn = [
            Vec3::new(0, 0, 0),
            Vec3::new(2000 * MM, 400 * MM, 0),
            Vec3::new(2000 * MM, 400 * MM, 450 * MM),
            Vec3::new(0, 800 * MM, 450 * MM),
        ];
        for line in [turn.to_vec(), back(&turn)] {
            assert!(!carries(&line, &low, REACH));
            assert_eq!(
                in_the_way(&line, std::slice::from_ref(&low), REACH).len(),
                1
            );
        }
    }

    #[test]
    fn what_the_body_passes_under_never_carries_it() {
        // A floor with no opening for its flight: a slab from 150 mm under the upper floor to its top, over the
        // flight from 100 mm along and over the landing. The line comes out on its top, but first passes under it
        // with the head through it: in the way. The same slab cut back to where the feet are a step under its
        // underside (they stand at 30 mm or higher from 150 mm along) is stepped up into and carries the line.
        let slab = |from| solid([from, 4000], [-1500, 1500], [250, 400]);
        for line in [ascent(), back(&ascent())] {
            assert!(!carries(&line, &slab(100), REACH));
            assert_eq!(in_the_way(&line, &[slab(100)], REACH).len(), 1);
            assert!(carries(&line, &slab(150), REACH));
            assert!(in_the_way(&line, &[slab(150)], REACH).is_empty());
        }
        // A line straight up through a shelf, onto a deck beside it: the shelf is passed under, the deck is not.
        let up = [
            Vec3::new(0, 0, 0),
            Vec3::new(0, 3000 * MM, 0),
            Vec3::new(600 * MM, 3000 * MM, 0),
        ];
        let shelf = solid([-300, 300], [-300, 300], [1000, 1200]);
        let deck = solid([200, 2000], [-1000, 1000], [2800, 3000]);
        for line in [up.to_vec(), back(&up)] {
            assert!(!carries(&line, &shelf, REACH));
            assert!(carries(&line, &deck, REACH));
            let way: Vec<usize> = in_the_way(&line, &[shelf.clone(), deck.clone()], REACH)
                .iter()
                .map(|m| m.solid)
                .collect();
            assert_eq!(way, vec![0]);
        }
    }

    #[test]
    fn one_pass_over_its_top_excuses_no_other_meeting_of_the_same_solid() {
        // A wall a metre high across the way: the line goes through it at floor level, climbs beside it, and comes
        // back over it with the feet 200 mm under its top. The second pass alone would be carried; the first is
        // through the wall, so the wall is in the way, read either way.
        let wall = solid([1000, 1100], [-400, 1400], [0, 1000]);
        let through_and_over = [
            Vec3::new(0, 0, 0),
            Vec3::new(2000 * MM, 0, 0),
            Vec3::new(2000 * MM, 800 * MM, 1000 * MM),
            Vec3::new(0, 800 * MM, 1000 * MM),
        ];
        for line in [through_and_over.to_vec(), back(&through_and_over)] {
            assert_eq!(met(&line, std::slice::from_ref(&wall), REACH).len(), 1);
            assert!(!carries(&line, &wall, REACH));
            assert_eq!(
                in_the_way(&line, std::slice::from_ref(&wall), REACH).len(),
                1
            );
        }
        // The pass over its top by itself (the line from beside the wall on) is carried.
        assert!(carries(&through_and_over[1..], &wall, REACH));
        // Past the wall's end within the body's reach, never over it, then away and back over its top: the first
        // meeting has no pass of its own, so the wall is in the way. Two metres clear of its end it is carried.
        let past_and_over = |z: i64| {
            [
                Vec3::new(0, 0, z * MM),
                Vec3::new(2000 * MM, 0, z * MM),
                Vec3::new(4000 * MM, 0, 5000 * MM),
                Vec3::new(4000 * MM, 800 * MM, 1000 * MM),
                Vec3::new(0, 800 * MM, 1000 * MM),
            ]
        };
        for line in [past_and_over(-600).to_vec(), back(&past_and_over(-600))] {
            assert!(!carries(&line, &wall, REACH));
        }
        for line in [past_and_over(-2400).to_vec(), back(&past_and_over(-2400))] {
            assert!(carries(&line, &wall, REACH));
            assert!(in_the_way(&line, std::slice::from_ref(&wall), REACH).is_empty());
        }
    }

    #[test]
    fn a_corner_on_the_edge_of_a_solid_does_not_break_the_pass_over_it() {
        // A flight in one box, 2700 mm high: the line climbs along it, turns at its end and leaves over its side. The
        // feet come within a step of the top 450 mm past the corner, further than the body's reach. Turning on the
        // box's end or a millimetre outside it (its facts are whole millimetres) is one pass, carried; turning 3 mm
        // outside it is two, and the first is through the box.
        let flight = solid([0, 3000], [-475, 475], [0, 2700]);
        let turns_at = |x: i64| {
            [
                Vec3::new(0, 0, 0),
                Vec3::new(x * MM, 2200 * MM, 0),
                Vec3::new((x - 400) * MM, 2800 * MM, 900 * MM),
            ]
        };
        for (x, carried) in [(2999, true), (3000, true), (3001, true), (3003, false)] {
            for line in [turns_at(x).to_vec(), back(&turns_at(x))] {
                assert_eq!(carries(&line, &flight, REACH), carried, "turning at {x} mm");
            }
        }
        // A wall gone through at floor level, then passed back over from 100 mm beyond it: still in the way.
        let wall = solid([1000, 1100], [-400, 1400], [0, 1000]);
        let line = [
            Vec3::new(0, 0, 0),
            Vec3::new(1200 * MM, 0, 0),
            Vec3::new(1200 * MM, 800 * MM, 1000 * MM),
            Vec3::new(0, 800 * MM, 1000 * MM),
        ];
        for line in [line.to_vec(), back(&line)] {
            assert!(!carries(&line, &wall, REACH));
        }
    }

    #[test]
    fn a_line_with_a_corner_names_the_stretch_that_meets() {
        let line = [
            Vec3::new(0, 0, 0),
            Vec3::new(1000 * MM, 0, 0),
            Vec3::new(1000 * MM, 400 * MM, 2000 * MM),
        ];
        let solids = [
            solid([5000, 5100], [0, 100], [0, 3000]),
            solid([700, 1300], [950, 1050], [0, 3000]),
        ];
        assert_eq!(
            met(&line, &solids, REACH),
            vec![Met {
                stretch: 1,
                solid: 1
            }]
        );
        assert_eq!(
            met(&back(&line), &solids, REACH),
            vec![Met {
                stretch: 0,
                solid: 1
            }]
        );
    }

    #[test]
    fn an_outline_turned_on_the_plan_is_met_by_its_edge() {
        // A square post turned 45°, its nearest corner 300 mm from the line; then the same 400 mm off.
        let post = |z: i64| Solid {
            ring: [
                [1000 * MM, z * MM],
                [1100 * MM, (z + 100) * MM],
                [1000 * MM, (z + 200) * MM],
                [900 * MM, (z + 100) * MM],
            ],
            y0: 0,
            y1: 3000 * MM,
            loose: false,
        };
        assert!(both(&[post(300)]));
        assert!(!both(&[post(400)]));
    }
}
