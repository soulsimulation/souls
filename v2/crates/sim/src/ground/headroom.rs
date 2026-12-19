//! Overhead solids on open ground. Keep the usual standing band in the shared mesh.
//! Higher heads (including a hover offset) also check the prepared limits along
//! each movement, without changing the map for other bodies of the same width.
//! What a square's limits take from it is read from that square's limits and the
//! terrain under it, never from the ground elsewhere (#8713): a cut of some squares
//! alone leaves the ground a whole build would.
use super::*;
use std::sync::Arc;

type Square = (i32, i32);
const BAND: i64 = BODY_HIGH * 1000;

#[derive(Debug)]
struct Limit {
    ring: Vec<P>,
    bounds: [i32; 4],
    // A flat support gives a constant gap. On the terrain this is the absolute underside.
    gap: i64,
    terrain: bool,
}

impl Limit {
    /// Whether the terrain lies within the standing band of this solid's underside all over `bb` (µm), its
    /// outline's bounds within one square's window: no body stands under it anywhere there, and the square's ground
    /// is cut round its whole outline, as round a box on a ground with no terrain. Read from the ground under that
    /// square alone (#8713).
    fn whole(&self, t: &Terrain, bb: [i64; 4]) -> bool {
        t.lowest(bb) > self.gap - BAND
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Headroom(BTreeMap<Square, Arc<Vec<Arc<Limit>>>>);

fn squares([x, z, u, v]: [i32; 4]) -> impl Iterator<Item = Square> {
    let s = SQUARE as i32;
    (x.div_euclid(s)..=u.div_euclid(s))
        .flat_map(move |i| (z.div_euclid(s)..=v.div_euclid(s)).map(move |j| (i, j)))
}

fn overlap(a: [i64; 4], b: [i64; 4]) -> Option<[i64; 4]> {
    let c = [
        a[0].max(b[0]),
        a[1].max(b[1]),
        a[2].min(b[2]),
        a[3].min(b[3]),
    ];
    (c[0] <= c[2] && c[1] <= c[3]).then_some(c)
}

// The square plus the rounding allowance at a cut edge, µm.
fn window((i, j): Square) -> [i64; 4] {
    let side = SQUARE * 1000;
    let (x, z) = (i64::from(i) * side, i64::from(j) * side);
    [x - 4000, z - 4000, x + side + 4000, z + side + 4000]
}

/// The parts of a solid's outline over a top. At a half-open top edge even a
/// path on the grid boundary must miss the support: each edge is grown to
/// allow for both projections' mm rounding.
fn over(ring: &[P], face: &[P]) -> Vec<Vec<P>> {
    let mut on = vec![face.to_vec()];
    for i in 0..face.len() {
        on.push(grow(&[face[i], face[(i + 1) % face.len()]], 4));
    }
    op(&[ring.to_vec()], &on, OverlayRule::Intersect)
        .into_iter()
        .flatten()
        .collect()
}

impl Headroom {
    pub(super) fn prepare(s: &Scene, boxes: &[GrownBox]) -> Result<Self, String> {
        let mut out = Self::default();
        if !s.open {
            return Ok(out);
        }
        let mut faces = Vec::new();
        let mut nearby: BTreeMap<Square, Vec<usize>> = BTreeMap::new();
        if s.terrain.is_some() {
            for top in s.tops.iter().chain(&s.covers) {
                let ring = ccw(top
                    .ring
                    .iter()
                    .map(|p| on_grid(&Quat::IDENTITY, &Turn::NONE, *p))
                    .collect::<Result<Vec<_>, _>>()?);
                if ring.len() < 3 {
                    continue;
                }
                let [x, z, u, v] = bounds(&ring);
                let bb = [x - 4, z - 4, u + 4, v + 4];
                for sq in squares(bb) {
                    nearby.entry(sq).or_default().push(faces.len());
                }
                faces.push((top.y, ring, bb));
            }
        }
        let mut add = |ring: Vec<P>, gap, terrain| {
            let bounds = bounds(&ring);
            let limit = Arc::new(Limit {
                ring,
                bounds,
                gap,
                terrain,
            });
            for sq in squares(bounds) {
                Arc::make_mut(out.0.entry(sq).or_default()).push(Arc::clone(&limit));
            }
        };
        // Many solids share one outline, and a prepare meets the same outline over
        // the same top again and again: each such overlay is worked out once
        // (#8619). It is the same call on the same input, so the limits are the
        // same, in the same order.
        let mut done: HashMap<(usize, usize), Vec<Vec<P>>> = HashMap::new();
        let mut outlines: HashMap<&[P], usize> = HashMap::new();
        for ((ring, _, _, bb, _, contour), solid) in boxes.iter().zip(&s.solids) {
            if !*contour {
                continue;
            }
            add(ring.clone(), solid.y0, true);
            let candidates: BTreeSet<_> = squares(*bb)
                .filter_map(|sq| nearby.get(&sq))
                .flatten()
                .copied()
                .collect();
            let n = outlines.len();
            let outline = *outlines.entry(ring.as_slice()).or_insert(n);
            for k in candidates {
                let (y, face, b) = &faces[k];
                if !meets_box(bb, b) || solid.y1 <= *y {
                    continue;
                }
                let overlaps = done.entry((outline, k)).or_insert_with(|| over(ring, face));
                for overlap in overlaps.iter() {
                    add(overlap.clone(), solid.y0 - y, false);
                }
            }
        }
        Ok(out)
    }

    pub(crate) fn update(&mut self, sq: Square, source: &Self) {
        if let Some(limits) = source.0.get(&sq) {
            self.0.insert(sq, Arc::clone(limits));
        } else {
            self.0.remove(&sq);
        }
    }

    /// The square's open ground less what its limits take from it in part, and the outlines of the solids taken
    /// whole, for the square's one difference with its other boxes ([`cut_level`]). Each is decided from the limits
    /// on this square and the terrain under it alone (#8713), so a square cut again alone is cut as a whole build
    /// cuts it.
    pub(super) fn cut(
        &self,
        sq: Square,
        t: Option<&Terrain>,
        open: IntShapes<i32>,
    ) -> (IntShapes<i32>, Vec<Vec<P>>) {
        let mut whole = Vec::new();
        let Some(limits) = self.0.get(&sq) else {
            return (open, whole);
        };
        let window = window(sq);
        let mut clips = Vec::new();
        // The lowest ground under the square, read once when a limit asks.
        let mut floor = None;
        // Whether the solid of the last terrain limit is taken whole here. Its limits over tops follow it in the
        // square's list ([`Headroom::prepare`]) and lie within its outline: nothing is left for them to take.
        let mut taken = false;
        for limit in limits.iter() {
            if !limit.terrain {
                if limit.gap < BAND && !taken {
                    clips.push(limit.ring.clone());
                }
                continue;
            }
            taken = false;
            let Some(t) = t else { continue };
            let mut high = Vec::new();
            let Some(bb) = overlap(window, limit.bounds.map(|x| i64::from(x) * 1000)) else {
                continue;
            };
            // The square's lowest ground is no higher than the lowest under the outline in it: the same answer.
            if *floor.get_or_insert_with(|| t.lowest(window)) > limit.gap - BAND
                || limit.whole(t, bb)
            {
                whole.push(limit.ring.clone());
                taken = true;
                continue;
            }
            t.above(bb, limit.gap - BAND, |b| {
                let [x, z, u, v] = b.map(|a| a.div_euclid(1000) as i32);
                high.push(square_ring([x - 2, z - 2, u + 2, v + 2]));
            });
            if !high.is_empty() {
                clips.extend(
                    op(
                        std::slice::from_ref(&limit.ring),
                        &high,
                        OverlayRule::Intersect,
                    )
                    .into_iter()
                    .flatten(),
                );
            }
        }
        if clips.is_empty() {
            (open, whole)
        } else {
            (shapes_op(&open, &clips, OverlayRule::Difference), whole)
        }
    }

    pub(crate) fn permits(
        &self,
        t: Option<&Terrain>,
        height: i64,
        a: [i64; 2],
        b: [i64; 2],
    ) -> bool {
        if height <= BAND || self.0.is_empty() {
            return true;
        }
        let ([x, z], [u, v]) = (a, b);
        let line = [x.min(u), z.min(v), x.max(u), z.max(v)];
        if line.iter().any(|x| x.unsigned_abs() >= (1 << 29) * 1000) {
            return false;
        }
        let [x, z, u, v] = line.map(|x| x.div_euclid(SQUARE * 1000) as i32);
        for (&sq, limits) in self.0.range((x, z)..=(u, v)) {
            let window = window(sq);
            let Some(line) = overlap(line, window) else {
                continue;
            };
            for limit in limits.iter() {
                if !limit.terrain && (limit.gap >= height || limit.gap < BAND) {
                    continue;
                }
                let bounds = limit.bounds.map(|x| i64::from(x) * 1000);
                let Some(bb) = overlap(line, bounds) else {
                    continue;
                };
                if !crosses(&limit.ring, a, b) {
                    continue;
                }
                if !limit.terrain {
                    return false;
                }
                let Some(t) = t else {
                    if limit.gap < height {
                        return false;
                    }
                    continue;
                };
                // A solid this square's ground is cut round whole ([`Headroom::cut`]) is no limit here: no body
                // is under it, and one at the edge of its outline stands clear of it, as beside any box.
                if overlap(window, bounds).is_some_and(|w| limit.whole(t, w)) {
                    continue;
                }
                let mut blocked = false;
                t.above(bb, limit.gap.saturating_sub(height), |r| {
                    // Ignore high ground beside a diagonal crossing.
                    let [x, z, u, v] = r.map(|n| n.div_euclid(1000) as i32);
                    blocked |= crosses(&square_ring([x - 1, z - 1, u + 1, v + 1]), a, b);
                });
                if blocked {
                    return false;
                }
            }
        }
        true
    }
}

// Closed segment and simple polygon, in µm. A touch counts.
fn crosses(ring: &[P], a: [i64; 2], b: [i64; 2]) -> bool {
    let um = |p: P| [i64::from(p.x) * 1000, i64::from(p.y) * 1000];
    let side = |p: [i64; 2], q: [i64; 2], r: [i64; 2]| {
        (i128::from(q[0] - p[0]) * i128::from(r[1] - p[1])
            - i128::from(q[1] - p[1]) * i128::from(r[0] - p[0]))
        .signum()
    };
    let mut inside = false;
    for i in 0..ring.len() {
        let (p, q) = (um(ring[i]), um(ring[(i + 1) % ring.len()]));
        let sa = side(p, q, a);
        if (p[1] > a[1]) != (q[1] > a[1]) && (sa > 0) == (q[1] > p[1]) {
            inside = !inside;
        }
        if (0..2).all(|k| a[k].min(b[k]) <= p[k].max(q[k]) && b[k].max(a[k]) >= p[k].min(q[k]))
            && sa * side(p, q, b) <= 0
            && side(a, b, p) * side(a, b, q) <= 0
        {
            return true;
        }
    }
    inside
}
