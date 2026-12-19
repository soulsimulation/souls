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
//! Not here: which solids are near a crossing (the owning structure's, its neighbours', installed parts: #8498), and
//! any use of the answer by a route or a move. Nothing reads this yet.

use crate::ground::scene::Solid;
use crate::ground::{BODY_HIGH, BODY_LOW};
use replica::pose::Vec3;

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
