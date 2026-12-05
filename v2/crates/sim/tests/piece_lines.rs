//! #5595: the line inside one piece of ground is the shortest legal one. On a piece with a hole (a pond, a bench, a
//! box cut out of it) the search by the triangles' middles often took the long way round the hole; the corner search
//! finds the short way, and the shorter of the two is given.
//!
//! Every line is checked against a slow exact search written here, apart from the engine's: every vertex of the
//! piece's outline a corner, plain Dijkstra, and a leg allowed only where it crosses no edge of the outline and each
//! stretch of it between the outline's vertices on it lies on the piece (exact integer tests, no sampling). Where two
//! parts of the outline touch at one vertex (a pinch, no width), a line passes or bends there only within one wedge
//! of the piece round it.
//!
//! From `v2/`: `cargo test -p sim --release --test piece_lines -- --nocapture`.

mod common;

use common::town_of;
use replica::pose::Vec3;
use sim::walk::town::Town;
use std::collections::BTreeMap;

type P = [i64; 2];

const M: i64 = 1_000_000;

/// The test world with `boxes` things and `places` (JSON, each followed by a comma) put first among its places.
fn world(boxes: usize, places: &str) -> Town {
    let w = testworld::generate(1, boxes).expect("the test world");
    assert!(w.text.contains("\"places\":["));
    let text = w
        .text
        .replacen("\"places\":[", &format!("\"places\":[{places}"), 1);
    town_of(
        import_eden::load(&text).expect("the world loads"),
        b"souls/piece-lines-test/1",
    )
    .0
}

fn pond(polygon: &str) -> String {
    format!(
        "{{\"id\":\"pond\",\"kind\":\"pond\",\"level\":0,\"name\":\"a pond\",\"of\":\"water\",\"polygon\":{polygon}}},"
    )
}

/// #5592's scene: a pond 4 m by 1 m, 3 m to 7 m east and 5 m to 6 m south of the origin.
const POND_4_1: &str = "[[3000,-6000],[7000,-6000],[7000,-5000],[3000,-5000]]";
/// #5012's scene: a pond 2 m by 8.55 m, 4 m to 6 m east and 0.45 m to 9 m south of the origin.
const POND_2_8: &str = "[[4000,-9000],[6000,-9000],[6000,-450],[4000,-450]]";

fn eden() -> Option<Town> {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text = std::fs::read_to_string(path).ok()?;
    Some(
        town_of(
            import_eden::load(&text).expect("Eden loads"),
            b"piece-lines-eden",
        )
        .0,
    )
}

fn cross(o: P, a: P, b: P) -> i128 {
    i128::from(a[0] - o[0]) * i128::from(b[1] - o[1])
        - i128::from(a[1] - o[1]) * i128::from(b[0] - o[0])
}

fn dot(o: P, a: P, b: P) -> i128 {
    i128::from(a[0] - o[0]) * i128::from(b[0] - o[0])
        + i128::from(a[1] - o[1]) * i128::from(b[1] - o[1])
}

/// The length from `a` to `b`, µm.
fn um(a: P, b: P) -> i128 {
    let (x, z) = (i128::from(b[0] - a[0]), i128::from(b[1] - a[1]));
    ((x * x + z * z) * 1_000_000).isqrt()
}

/// A line's length as the world measures it: its legs in whole millimetres.
fn mm_len(line: &[P]) -> i64 {
    line.windows(2)
        .map(|w| ((w[1][0] - w[0][0]).pow(2) + (w[1][1] - w[0][1]).pow(2)).isqrt())
        .sum()
}

fn um_len(line: &[P]) -> i128 {
    line.windows(2).map(|w| um(w[0], w[1])).sum()
}

/// The slow exact search's view of one piece: its outline's edges, and its corners: each vertex of the outline, once
/// for each wedge of the piece round it where two parts of the outline touch there (a pinch, #5595). A pinch has no
/// width and nothing walks through it: a line may pass or bend there only within one wedge.
struct Slow {
    /// The outline's edges, each ring turned so that the piece lies on their left.
    edges: Vec<(P, P)>,
    /// Each pinch, with its wedges: (where the edge out of it goes, where the edge into it comes from), the piece lying
    /// counterclockwise from the first to the second.
    pinch: BTreeMap<P, Vec<(P, P)>>,
    /// The corners: a vertex, and at a pinch, which wedge.
    nodes: Vec<(P, Option<usize>)>,
    /// Corner to corner, whether the leg stays on the piece and in each end's wedge.
    sees: Vec<Vec<bool>>,
}

/// Counterclockwise from `v`–`r`, which of `x` and `y` (seen from `v`) comes first.
fn ccw_from(v: P, r: P, x: P, y: P) -> std::cmp::Ordering {
    let half = |x: P| !(cross(v, r, x) > 0 || (cross(v, r, x) == 0 && dot(v, r, x) > 0));
    half(x).cmp(&half(y)).then(0.cmp(&cross(v, x, y)))
}

/// Whether `x` (seen from `v`) lies in the wedge counterclockwise from `v`–`r` to `v`–`p`, its sides included.
fn in_wedge(v: P, (r, p): (P, P), x: P) -> bool {
    if x == v {
        return true;
    }
    let (rp, rx, xp) = (cross(v, r, p), cross(v, r, x), cross(v, x, p));
    if rp > 0 || (rp == 0 && dot(v, r, p) < 0) {
        rx >= 0 && xp >= 0
    } else {
        !(cross(v, p, x) > 0 && cross(v, x, r) > 0)
    }
}

impl Slow {
    fn of(pc: &sim::ground::Piece) -> Slow {
        let rings: Vec<Vec<P>> = (pc.outline.iter())
            .map(|ring| {
                (ring.iter())
                    .map(|v| [i64::from(v[0]), i64::from(v[2])])
                    .collect()
            })
            .collect();
        let all: Vec<P> = rings.iter().flatten().copied().collect();
        let mut edges = Vec::new();
        // Each vertex: where the edges into it come from, and where those out of it go.
        let mut ends: BTreeMap<P, (Vec<P>, Vec<P>)> = BTreeMap::new();
        for (i, mut r) in rings.into_iter().enumerate() {
            let area: i128 = (0..r.len())
                .map(|k| cross([0, 0], r[k], r[(k + 1) % r.len()]))
                .sum();
            // The outer ring counterclockwise, the holes clockwise.
            if (area > 0) != (i == 0) {
                r.reverse();
            }
            for k in 0..r.len() {
                let (a, b) = (r[k], r[(k + 1) % r.len()]);
                // An edge with another ring's vertex on it (two parts of the outline touching there) is two edges.
                let mut on: Vec<(i128, P)> = (all.iter())
                    .filter(|&&v| cross(a, b, v) == 0 && dot(v, a, b) < 0)
                    .map(|&v| (dot(a, v, b), v))
                    .collect();
                on.sort();
                on.dedup();
                let mut from = a;
                for to in on.into_iter().map(|(_, v)| v).chain([b]) {
                    edges.push((from, to));
                    ends.entry(to).or_default().0.push(from);
                    ends.entry(from).or_default().1.push(to);
                    from = to;
                }
            }
        }
        let (mut pinch, mut nodes) = (BTreeMap::new(), Vec::new());
        for (v, (ins, outs)) in ends {
            if outs.len() < 2 {
                nodes.push((v, None));
                continue;
            }
            // Each edge out, with the first edge in counterclockwise from it: the piece lies between them.
            let wedges: Vec<(P, P)> = (outs.iter())
                .map(|&r| {
                    let p = ins.iter().min_by(|&&x, &&y| ccw_from(v, r, x, y));
                    (r, *p.expect("an edge into a vertex with edges out"))
                })
                .collect();
            nodes.extend((0..wedges.len()).map(|w| (v, Some(w))));
            pinch.insert(v, wedges);
        }
        let mut slow = Slow {
            edges,
            pinch,
            nodes,
            sees: Vec::new(),
        };
        slow.sees = (0..slow.nodes.len())
            .map(|i| (0..slow.nodes.len()).map(|j| slow.joins(i, j)).collect())
            .collect();
        slow
    }

    /// Whether corner `i`'s leg to corner `j` stays on the piece and in each end's wedge.
    fn joins(&self, i: usize, j: usize) -> bool {
        let ((a, _), (b, _)) = (self.nodes[i], self.nodes[j]);
        if a == b {
            return i == j;
        }
        self.leg(a, b) && self.allows(i, b) && self.allows(j, a)
    }

    /// Whether a leg from corner `i` towards `x` leaves it within its wedge.
    fn allows(&self, i: usize, x: P) -> bool {
        match self.nodes[i] {
            (v, Some(w)) => in_wedge(v, self.pinch[&v][w], x),
            (_, None) => true,
        }
    }

    /// Which wedge of the pinch `v` the direction to `x` lies in.
    fn wedge_of(&self, v: P, x: P) -> Option<usize> {
        (self.pinch[&v].iter()).position(|&w| in_wedge(v, w, x))
    }

    /// Whether a line from `a` through `v` on to `b` stays within one wedge at `v`, where `v` is a pinch.
    fn bends_within(&self, a: P, v: P, b: P) -> bool {
        !self.pinch.contains_key(&v)
            || self
                .wedge_of(v, a)
                .is_some_and(|w| Some(w) == self.wedge_of(v, b))
    }

    /// Whether the point `m` (twice its coordinates, mm) lies on the piece, its edges included: on an edge, or inside
    /// by the even-odd rule over every ring.
    fn holds2(&self, m: P) -> bool {
        let mut inside = false;
        for &(a, b) in &self.edges {
            let (a, b) = ([2 * a[0], 2 * a[1]], [2 * b[0], 2 * b[1]]);
            if cross(a, b, m) == 0 && dot(m, a, b) <= 0 {
                return true;
            }
            if (a[1] > m[1]) != (b[1] > m[1]) {
                // Where the edge crosses the row z = m.z lies east of m.
                let num = i128::from(m[1] - a[1]) * i128::from(b[0] - a[0]);
                let den = i128::from(b[1] - a[1]);
                let lhs = i128::from(m[0] - a[0]) * den;
                if (den > 0 && lhs < num) || (den < 0 && lhs > num) {
                    inside = !inside;
                }
            }
        }
        inside
    }

    /// Whether the straight leg `p`–`r` stays on the piece: it crosses no edge where both run on, each stretch of it
    /// between the outline's vertices on it (and its ends) has its middle on the piece, and it passes each pinch on it
    /// within one wedge.
    fn leg(&self, p: P, r: P) -> bool {
        if p == r {
            return self.holds2([2 * p[0], 2 * p[1]]);
        }
        let dd = dot(p, r, r);
        let mut stops = vec![(0, p), (dd, r)];
        for &(a, b) in &self.edges {
            let (ca, cb) = (cross(p, r, a).signum(), cross(p, r, b).signum());
            let (cp, cr) = (cross(a, b, p).signum(), cross(a, b, r).signum());
            if ca * cb < 0 && cp * cr < 0 {
                return false;
            }
            for (v, c) in [(a, ca), (b, cb)] {
                let k = dot(p, v, r);
                if c == 0 && k > 0 && k < dd {
                    stops.push((k, v));
                }
            }
        }
        stops.sort();
        stops.dedup();
        (stops.iter()).all(|&(_, v)| v == p || v == r || self.bends_within(p, v, r))
            && stops
                .windows(2)
                .all(|w| self.holds2([w[0].1[0] + w[1].1[0], w[0].1[1] + w[1].1[1]]))
    }

    /// Which wedge of the pinch `v` a body at `h` (µm) is on: none where `v` is no pinch or `h` stands on it.
    fn side_of(&self, v: P, h: P) -> Option<usize> {
        let k = |p: P| [p[0] * 1000, p[1] * 1000];
        if h == k(v) {
            return None;
        }
        (self.pinch.get(&v)?.iter()).position(|&(r, p)| in_wedge(k(v), (k(r), k(p)), h))
    }

    /// The shortest line's length from `s` to `t` on the piece, µm: Dijkstra over the two and every corner.
    fn shortest(&self, s: P, t: P) -> Option<i128> {
        self.shortest_from(s, None, t)
    }

    /// As [`Slow::shortest`], for a body at `side` (µm): a start on a pinch leaves only within the wedge the body is
    /// on; with no side, within any.
    fn shortest_from(&self, s: P, side: Option<P>, t: P) -> Option<i128> {
        let n = self.nodes.len() + 2;
        let at = |i: usize| match i {
            0 => s,
            1 => t,
            _ => self.nodes[i - 2].0,
        };
        let wedge = side.and_then(|h| self.side_of(s, h));
        // Leaving `s` towards `x`, or, where `x` is `s` itself, as its corner of wedge `w`.
        let leaves = |x: P, w: Option<usize>| {
            wedge.is_none_or(|k| {
                if x == s {
                    w.is_none_or(|w| w == k)
                } else {
                    in_wedge(s, self.pinch[&s][k], x)
                }
            })
        };
        let ok = |i: usize, j: usize| match (i, j) {
            (0, 1) | (1, 0) => self.leg(s, t) && leaves(t, None),
            (0, j) | (j, 0) => {
                self.leg(s, at(j)) && self.allows(j - 2, s) && leaves(at(j), self.nodes[j - 2].1)
            }
            (1, j) | (j, 1) => self.leg(at(j), t) && self.allows(j - 2, t),
            (i, j) => self.sees[i - 2][j - 2],
        };
        let (mut g, mut done) = (vec![i128::MAX; n], vec![false; n]);
        g[0] = 0;
        loop {
            let u = (0..n)
                .filter(|&k| !done[k] && g[k] < i128::MAX)
                .min_by_key(|&k| g[k])?;
            if u == 1 {
                return Some(g[1]);
            }
            done[u] = true;
            for w in 0..n {
                if !done[w] && g[u] + um(at(u), at(w)) < g[w] && ok(u, w) {
                    g[w] = g[u] + um(at(u), at(w));
                }
            }
        }
    }
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
}

/// A point on triangle `k` of `pc` (mm, its frame), inside it or on its edges, by exact tests.
fn point_on(pc: &sim::ground::Piece, rng: &mut Rng) -> P {
    loop {
        let t = pc.triangles[(rng.next() % pc.triangles.len() as u64) as usize];
        let v = |i: u32| {
            let v = pc.vertices[i as usize];
            [i64::from(v[0]), i64::from(v[2])]
        };
        let (a, b, c) = (v(t[0]), v(t[1]), v(t[2]));
        let (mut u, mut w) = ((rng.next() % 1001) as i64, (rng.next() % 1001) as i64);
        if u + w > 1000 {
            (u, w) = (1000 - u, 1000 - w);
        }
        let p = [
            a[0] + (b[0] - a[0]) * u / 1000 + (c[0] - a[0]) * w / 1000,
            a[1] + (b[1] - a[1]) * u / 1000 + (c[1] - a[1]) * w / 1000,
        ];
        let o = cross(a, b, c).signum();
        if [cross(a, b, p), cross(b, c, p), cross(c, a, p)]
            .iter()
            .all(|&x| x * o >= 0)
        {
            return p;
        }
    }
}

fn pct(v: &mut [i64], p: usize) -> i64 {
    v.sort_unstable();
    v.get((v.len().saturating_sub(1)) * p / 100)
        .copied()
        .unwrap_or(0)
}

/// Checks every piece of at least two triangles of `t` against the slow search: bounds 1 to 4 of the design note,
/// on `holed` seeded pairs a piece with a hole and `plain` a piece without. Prints the extra length before (the line
/// through the chain of triangles alone, main's) and after, and gives a hash of every line given.
fn check(name: &str, t: &mut Town, holed: usize, plain: usize) -> u64 {
    let (mut before, mut after) = (Vec::new(), Vec::new());
    let (mut pairs, mut pieces, mut most_corners, mut chain_won) = (0, 0, 0, Vec::new());
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for q in 0..t.map.counts().0 as u32 {
        let pc = t.map.piece(q).clone();
        if pc.triangles.len() < 2 {
            continue;
        }
        pieces += 1;
        let hole = pc.outline.len() > 1;
        let slow = Slow::of(&pc);
        let mut rng = Rng(u64::from(q) * 7919 + 1);
        let verts: Vec<P> = (pc.outline.iter().flatten())
            .map(|v| [i64::from(v[0]), i64::from(v[2])])
            .collect();
        let random = if hole { holed } else { plain };
        // Besides the random pairs, some with an end on a vertex of the outline (a pinch's among them), which
        // `point_on` all but never picks: one end on a vertex, then both.
        let on_vertex = if hole { holed / 10 } else { 1 };
        for i in 0..random + on_vertex {
            let vertex = |rng: &mut Rng| verts[(rng.next() % verts.len() as u64) as usize];
            let (s, e) = if i < random {
                (point_on(&pc, &mut rng), point_on(&pc, &mut rng))
            } else if i % 2 == 0 {
                (vertex(&mut rng), point_on(&pc, &mut rng))
            } else {
                (vertex(&mut rng), vertex(&mut rng))
            };
            let probe = t.map.line_probe(q, s, e);
            let line = probe.line.clone();
            most_corners = most_corners.max(probe.corners);
            let old = t.map.line_by_chain(q, s, e);
            let back = t.map.line(q, e, s);
            pairs += 1;
            for p in &line {
                hash = (hash ^ (p[0] as u64)).wrapping_mul(0x100_0000_01b3);
                hash = (hash ^ (p[1] as u64)).wrapping_mul(0x100_0000_01b3);
            }
            let at = format!("{name}, piece {q}, {s:?} to {e:?}: {line:?}");
            assert_eq!((line[0], *line.last().unwrap()), (s, e), "{at}: its ends");
            // 1. Legal: every leg stays on the piece.
            for w in line.windows(2) {
                assert!(slow.leg(w[0], w[1]), "{at}: the leg {w:?} leaves the piece");
            }
            for w in line.windows(3) {
                assert!(
                    slow.bends_within(w[0], w[1], w[2]),
                    "{at}: through the pinch {:?}",
                    w[1]
                );
            }
            // 2. Shortest, within 1 mm a leg.
            let best = slow.shortest(s, e).expect("a line on one piece");
            let legs = line.len() as i128 - 1;
            assert!(
                i128::from(mm_len(&line)) * 1000 <= best + 1000 * legs,
                "{at}: {} mm, the shortest {} µm",
                mm_len(&line),
                best
            );
            // 3. Never worse than main's line; and main's never wins over the corner search.
            // (Within 1 µm a point: string pulling may keep a corner on a straight stretch.)
            let slack = (line.len() + old.len()) as i128;
            assert!(
                um_len(&line) <= um_len(&old) + slack,
                "{at}: longer than main's {old:?}"
            );
            if hole && let Some(chain) = &probe.chain {
                match &probe.corner {
                    Some(c) if um_len(c) <= um_len(chain) => {}
                    _ => chain_won.push(at.clone()),
                }
            }
            // 4. The same both ways.
            let mut rev = back.clone();
            rev.reverse();
            assert_eq!(rev, line, "{at}: the reverse walk {back:?}");
            let best_mm = (best / 1000) as i64;
            before.push(mm_len(&old) - best_mm);
            after.push(mm_len(&line) - best_mm);
        }
    }
    let show = |v: &mut Vec<i64>| {
        let over = v.iter().filter(|&&x| x > 10).count();
        format!(
            "worst {} mm, p99 {}, p90 {}, median {}, over 10 mm {over}",
            pct(v, 100),
            pct(v, 99),
            pct(v, 90),
            pct(v, 50)
        )
    };
    println!(
        "{name}: {pieces} pieces, {pairs} pairs, most turning corners {most_corners}\n  before: {}\n  after:  {}",
        show(&mut before),
        show(&mut after)
    );
    assert!(
        chain_won.is_empty(),
        "{name}: main's line beat the corner search {} times; the first: {}",
        chain_won.len(),
        chain_won[0]
    );
    hash
}

/// The line between two points of the open ground (m, x and z), on one piece, and its length, mm.
fn walk(t: &mut Town, a: (f64, f64), b: (f64, f64)) -> (Vec<P>, i64) {
    let at = |p: (f64, f64)| Vec3::new((p.0 * M as f64) as i64, 0, (p.1 * M as f64) as i64);
    let ground = t.ground;
    let (sa, sb) = (
        t.map.spot(ground, at(a)).expect("a spot"),
        t.map.spot(ground, at(b)).expect("a spot"),
    );
    assert_eq!(sa.piece, sb.piece, "{a:?} and {b:?} on one piece");
    let line = t
        .map
        .line(sa.piece, [sa.at[0], sa.at[2]], [sb.at[0], sb.at[2]]);
    let len = mm_len(&line);
    (line, len)
}

/// Fails on main: #5592's pond, the design note's three walks with their shortest lengths, each way, and the walk
/// whose two ways round the pond are the same length gives one line both ways.
#[test]
fn walks_round_a_pond_take_the_short_way() {
    let mut t = world(0, &pond(POND_4_1));
    for (a, b, shortest) in [
        ((7.0, -7.0), (5.0, -4.0), 4_236),
        ((9.0, -10.0), (5.0, -4.0), 7_621),
        ((8.0, -3.0), (5.0, -7.0), 5_398),
    ] {
        for (from, to) in [(a, b), (b, a)] {
            let (line, len) = walk(&mut t, from, to);
            println!("{from:?} to {to:?}: {len} mm (shortest {shortest} mm), {line:?}");
            assert!(
                (len - shortest).abs() <= 2,
                "{from:?} to {to:?}: {len} mm, the shortest {shortest} mm: {line:?}"
            );
        }
    }
    let (there, len) = walk(&mut t, (5.0, -8.0), (5.0, -4.0));
    let (mut back, _) = walk(&mut t, (5.0, -4.0), (5.0, -8.0));
    back.reverse();
    println!("(5, -8) to (5, -4): {len} mm, {there:?}");
    assert_eq!(there, back, "the tie gives one line both ways");
}

/// The issue's walks in Eden, each way: (75, -1) to (78, 4) and to (78, 3.1). They cross the squares' line z = 0, so
/// each is a route: printed are its length, the spot tables' measure ([`sim::routes::Map::walked`]) and its first
/// piece's line. Needs the exported Eden facts.
#[test]
#[ignore = "needs the exported Eden facts file: node v2/tools/import-eden/export/export.ts"]
fn eden_walks_printed() {
    let mut t = eden().expect("the exported Eden facts");
    let at = |p: (f64, f64)| Vec3::new((p.0 * M as f64) as i64, 0, (p.1 * M as f64) as i64);
    let ground = t.ground;
    for b in [(78.0, 4.0), (78.0, 3.1)] {
        for (from, to) in [((75.0, -1.0), b), (b, (75.0, -1.0))] {
            let (sa, sb) = (
                t.map.spot(ground, at(from)).expect("a spot"),
                t.map.spot(ground, at(to)).expect("a spot"),
            );
            let r = t
                .map
                .route(&t.tree, sa, sb, sim::routes::HANDS)
                .expect("a route");
            let walked = t.map.walked(&r, sa, sb);
            println!(
                "Eden {from:?} to {to:?}: route {} mm, walked {walked} mm, {} pieces, first line {:?}",
                r.length,
                r.patches().len(),
                r.first_line
            );
        }
    }
}

/// A pinch (#5595): a 10 m square with a diamond cut out of it whose lowest vertex touches the square's edge at (5, 0)
/// m, a point of no width that nothing walks through (Eden's pieces 613 and 1510 have one). From (1, 0.5) to (9, 0.5) m
/// the line goes over the diamond, 13.6 m, never through the pinch's 8.1 m; the corner search and the slow search
/// agree, each way. Before the fix both took the pinch.
#[test]
fn a_line_never_passes_a_pinch() {
    let mut t = world(0, "");
    let q = (0..t.map.counts().0 as u32)
        .find(|&q| t.map.piece(q).triangles.len() > 1)
        .expect("a piece");
    let v = |x: i32, z: i32| [x, 0, z];
    let piece = sim::ground::Piece {
        outline: vec![
            vec![v(0, 0), v(10_000, 0), v(10_000, 10_000), v(0, 10_000)],
            vec![
                v(5_000, 0),
                v(3_000, 3_000),
                v(5_000, 6_000),
                v(7_000, 3_000),
            ],
        ],
        vertices: vec![
            v(0, 0),
            v(5_000, 0),
            v(10_000, 0),
            v(10_000, 10_000),
            v(0, 10_000),
            v(7_000, 3_000),
            v(5_000, 6_000),
            v(3_000, 3_000),
        ],
        triangles: vec![
            [0, 1, 7],
            [0, 7, 4],
            [7, 6, 4],
            [6, 3, 4],
            [6, 5, 3],
            [5, 2, 3],
            [1, 2, 5],
        ],
        ..t.map.piece(q).clone()
    };
    let slow = Slow::of(&piece);
    t.map.reshape_for_test(q, piece);
    let (s, e) = ([1_000, 500], [9_000, 500]);
    let best = slow.shortest(s, e).expect("a line");
    assert!(
        best > 13_000_000,
        "the slow search through the pinch: {best} µm"
    );
    let line = t.map.line(q, s, e);
    let mut back = t.map.line(q, e, s);
    back.reverse();
    println!(
        "the pinch: {line:?}, {} µm, the shortest {best} µm",
        um_len(&line)
    );
    assert_eq!(back, line, "the same both ways");
    assert!(!line.contains(&[5_000, 0]), "through the pinch: {line:?}");
    for w in line.windows(2) {
        assert!(slow.leg(w[0], w[1]), "the leg {w:?} leaves the piece");
    }
    let legs = line.len() as i128 - 1;
    assert!(
        (um_len(&line) - best).abs() <= 1000 * legs,
        "{line:?}: the shortest {best} µm"
    );
}

/// Every pair of `points` (each way) on `piece`, put in place of a piece of the test world, against the slow search:
/// each leg on the piece, no bend through a pinch, within 1 mm a leg of the shortest, and the same both ways.
fn every_pair_agrees(name: &str, piece: sim::ground::Piece, points: &[P]) {
    let mut t = world(0, "");
    let q = (0..t.map.counts().0 as u32)
        .find(|&q| t.map.piece(q).triangles.len() > 1)
        .expect("a piece");
    let slow = Slow::of(&piece);
    t.map.reshape_for_test(q, piece);
    for &s in points {
        for &e in points {
            let line = t.map.line(q, s, e);
            let mut back = t.map.line(q, e, s);
            back.reverse();
            let at = format!("{name}, {s:?} to {e:?}: {line:?}");
            assert_eq!(back, line, "{at}: the same both ways");
            for w in line.windows(2) {
                assert!(slow.leg(w[0], w[1]), "{at}: the leg {w:?} leaves the piece");
            }
            for w in line.windows(3) {
                assert!(
                    slow.bends_within(w[0], w[1], w[2]),
                    "{at}: through the pinch {:?}",
                    w[1]
                );
            }
            let best = slow.shortest(s, e).expect("a line");
            let legs = line.len() as i128 - 1;
            assert!(
                (um_len(&line) - best).abs() <= 1000 * legs.max(1),
                "{at}: {} µm, the shortest {best} µm",
                um_len(&line)
            );
        }
    }
}

/// A 10 m square with a diamond hole touching its south edge at (5, 0) m: one pinch, its two fans west and east.
fn edge_piece() -> sim::ground::Piece {
    let v = |x: i32, z: i32| [x, 0, z];
    sim::ground::Piece {
        outline: vec![
            vec![v(0, 0), v(10_000, 0), v(10_000, 10_000), v(0, 10_000)],
            vec![
                v(5_000, 0),
                v(3_000, 3_000),
                v(5_000, 6_000),
                v(7_000, 3_000),
            ],
        ],
        vertices: vec![
            v(0, 0),
            v(5_000, 0),
            v(10_000, 0),
            v(10_000, 10_000),
            v(0, 10_000),
            v(7_000, 3_000),
            v(5_000, 6_000),
            v(3_000, 3_000),
        ],
        triangles: vec![
            [0, 1, 7],
            [0, 7, 4],
            [7, 6, 4],
            [6, 3, 4],
            [6, 5, 3],
            [5, 2, 3],
            [1, 2, 5],
        ],
        ground: sim::gaits::Ground::Dry,
    }
}

/// A 10 m square with two diamond holes touching each other at (5, 5) m: one pinch, its two fans west and east.
fn holes_piece() -> sim::ground::Piece {
    let v = |x: i32, z: i32| [x, 0, z];
    sim::ground::Piece {
        outline: vec![
            vec![v(0, 0), v(10_000, 0), v(10_000, 10_000), v(0, 10_000)],
            vec![
                v(5_000, 5_000),
                v(4_000, 3_500),
                v(5_000, 2_000),
                v(6_000, 3_500),
            ],
            vec![
                v(5_000, 5_000),
                v(6_000, 6_500),
                v(5_000, 8_000),
                v(4_000, 6_500),
            ],
        ],
        vertices: vec![
            v(0, 0),
            v(10_000, 0),
            v(10_000, 10_000),
            v(0, 10_000),
            v(5_000, 5_000),
            v(6_000, 3_500),
            v(5_000, 2_000),
            v(4_000, 3_500),
            v(4_000, 6_500),
            v(5_000, 8_000),
            v(6_000, 6_500),
        ],
        triangles: vec![
            [0, 1, 6],
            [0, 6, 7],
            [0, 7, 3],
            [7, 4, 3],
            [4, 8, 3],
            [8, 9, 3],
            [9, 2, 3],
            [1, 5, 6],
            [1, 2, 5],
            [5, 2, 4],
            [4, 2, 10],
            [10, 2, 9],
        ],
        ground: sim::gaits::Ground::Dry,
    }
}

/// Ends on a pinch and on ordinary vertices (#5595): a body standing on a pinch, with no side given, stands in every
/// fan round it and may leave into any, as the slow search lets it. Every pair of the vertices and a few points, on
/// the diamond touching the square's edge above, and on two diamonds touching each other at (5, 5) m in a 10 m square.
#[test]
fn ends_on_a_pinch_leave_into_any_fan() {
    let p3 = |p: &[i32; 3]| [i64::from(p[0]), i64::from(p[2])];
    let edge = edge_piece();
    let mut points: Vec<P> = edge.vertices.iter().map(p3).collect();
    points.extend([
        [1_000, 500],
        [9_000, 500],
        [5_000, 9_000],
        [4_000, 100],
        [6_000, 100],
    ]);
    every_pair_agrees("a hole touching the edge", edge, &points);
    let holes = holes_piece();
    let mut points: Vec<P> = holes.vertices.iter().map(p3).collect();
    points.extend([
        [4_000, 5_000],
        [6_000, 5_000],
        [4_900, 5_000],
        [5_100, 5_000],
        [5_000, 1_000],
    ]);
    every_pair_agrees("two holes touching", holes, &points);
}

/// A start on a pinch with the body's side (#5595): a body rounded or pushed onto the pinch still stands on one side
/// of it, and its line leaves into that fan only, as the slow search's does. On both pinch pieces, from the pinch with
/// the body half a millimetre west or east of it, to every vertex and a few points: the first leg within the body's
/// wedge, each leg on the piece, no bend through the pinch, within 1 mm a leg of the slow search's shortest from that
/// side; with no side, some of the same lines leave into the other fan. A body off the piece beside the pinch takes
/// the side nearest it. A start 1 mm off the pinch, with and without a side, against the slow search too.
#[test]
fn a_start_on_a_pinch_leaves_on_the_bodys_side() {
    let p3 = |p: &[i32; 3]| [i64::from(p[0]), i64::from(p[2])];
    let um_at = |p: P, dx: i64, dz: i64| [p[0] * 1000 + dx, p[1] * 1000 + dz];
    for (name, piece, pinch, extra) in [
        (
            "a hole touching the edge",
            edge_piece(),
            [5_000, 0],
            vec![
                [1_000, 500],
                [9_000, 500],
                [5_000, 9_000],
                [4_000, 100],
                [6_000, 100],
            ],
        ),
        (
            "two holes touching",
            holes_piece(),
            [5_000, 5_000],
            vec![
                [4_000, 5_000],
                [6_000, 5_000],
                [5_000, 1_000],
                [5_000, 9_000],
            ],
        ),
    ] {
        let mut t = world(0, "");
        let q = (0..t.map.counts().0 as u32)
            .find(|&q| t.map.piece(q).triangles.len() > 1)
            .expect("a piece");
        let slow = Slow::of(&piece);
        let mut points: Vec<P> = piece.vertices.iter().map(p3).collect();
        points.extend(extra);
        t.map.reshape_for_test(q, piece);
        let agrees = |at: &str, line: &[P], best: i128| {
            for w in line.windows(2) {
                assert!(slow.leg(w[0], w[1]), "{at}: the leg {w:?} leaves the piece");
            }
            for w in line.windows(3) {
                assert!(
                    slow.bends_within(w[0], w[1], w[2]),
                    "{at}: through the pinch"
                );
            }
            let legs = line.len() as i128 - 1;
            assert!(
                (um_len(line) - best).abs() <= 1000 * legs.max(1),
                "{at}: {} µm, the shortest {best} µm",
                um_len(line)
            );
        };
        let mut other = 0;
        for (side, dx) in [("west", -500), ("east", 500)] {
            let hint = um_at(pinch, dx, 100);
            let w = slow.side_of(pinch, hint).expect("the body on a side");
            for &e in points.iter().filter(|&&e| e != pinch) {
                let line = t.map.line_from(q, pinch, Some(hint), e);
                let at = format!("{name}, from the pinch on its {side} side to {e:?}: {line:?}");
                assert_eq!(line[0], pinch, "{at}");
                assert!(
                    in_wedge(pinch, slow.pinch[&pinch][w], line[1]),
                    "{at}: leaves into the other fan"
                );
                let best = slow.shortest_from(pinch, Some(hint), e).expect("a line");
                agrees(&at, &line, best);
                let free = t.map.line(q, pinch, e);
                other += usize::from(!in_wedge(pinch, slow.pinch[&pinch][w], free[1]));
                if name == "a hole touching the edge" {
                    // Pushed onto the pinch from off the piece, south of the edge: the side nearest the body.
                    let off = t.map.line_from(q, pinch, Some(um_at(pinch, dx, -300)), e);
                    assert_eq!(off, line, "{at}: from off the piece");
                }
            }
            // 1 mm off the pinch, on this side: a body there is in one fan already.
            let s = [pinch[0] + dx.signum(), pinch[1]];
            for &e in points.iter().filter(|&&e| e != s) {
                let best = slow.shortest(s, e).expect("a line");
                for line in [
                    t.map.line(q, s, e),
                    t.map.line_from(q, s, Some(um_at(s, 0, 0)), e),
                ] {
                    agrees(
                        &format!("{name}, from {s:?} to {e:?}: {line:?}"),
                        &line,
                        best,
                    );
                }
            }
        }
        assert!(
            other > 0,
            "{name}: with no side, no line left into the other fan"
        );
    }
}

/// Random pairs on every piece of the test world (plain, both ponds, 60 boxes) against the slow exact search; and
/// the same lines on a second build.
#[test]
fn lines_on_the_test_world_are_the_shortest() {
    for (name, boxes, places) in [
        ("the test world", 0, String::new()),
        ("the 4 m by 1 m pond", 0, pond(POND_4_1)),
        ("the 2 m by 8.55 m pond", 0, pond(POND_2_8)),
        ("60 boxes", 60, String::new()),
    ] {
        let first = check(name, &mut world(boxes, &places), 200, 10);
        let again = check(name, &mut world(boxes, &places), 200, 10);
        assert_eq!(first, again, "{name}: the same lines on a second build");
    }
}

/// Eden's pieces against the slow exact search. Needs the exported Eden facts.
#[test]
#[ignore = "needs the exported Eden facts file: node v2/tools/import-eden/export/export.ts"]
fn lines_in_eden_are_the_shortest() {
    check(
        "Eden",
        &mut eden().expect("the exported Eden facts"),
        200,
        10,
    );
}

/// Bound 5: two points that walk straight to each other cost one straight walk and no search.
#[test]
fn a_straight_walk_costs_one_walk_and_no_search() {
    let mut t = world(0, &pond(POND_4_1));
    let ground = t.ground;
    let at = |x: i64, z: i64| Vec3::new(x * 1000, 0, z * 1000);
    let (a, b) = (
        t.map.spot(ground, at(1_000, -1_000)).unwrap(),
        t.map.spot(ground, at(12_000, -2_000)).unwrap(),
    );
    assert_eq!(a.piece, b.piece);
    let p = t
        .map
        .line_probe(a.piece, [a.at[0], a.at[2]], [b.at[0], b.at[2]]);
    assert!(
        t.map.piece(a.piece).outline.len() > 1,
        "a piece with a hole"
    );
    assert_eq!(p.line.len(), 2, "straight: {:?}", p.line);
    assert_eq!((p.walks, p.pops), (1, 0), "one walk, no search");
    assert!(p.corner.is_none() && p.chain.is_none());
}

/// Bound 5's timing: on the 60 boxes scene, the mean time of a line on a piece with a hole, against main's line
/// (the chain alone), back to back. At most 8 times main's.
#[test]
#[ignore = "a measurement: run with --release -- --ignored --nocapture"]
// The wall clock times the test, never the engine (as `tests/sizes.rs`).
#[allow(clippy::disallowed_methods)]
fn lines_on_pieces_with_holes_timed() {
    let mut t = world(60, "");
    let mut pairs = Vec::new();
    for q in 0..t.map.counts().0 as u32 {
        let pc = t.map.piece(q).clone();
        if pc.outline.len() < 2 {
            continue;
        }
        let mut rng = Rng(u64::from(q) * 7919 + 1);
        for _ in 0..200 {
            pairs.push((q, point_on(&pc, &mut rng), point_on(&pc, &mut rng)));
        }
    }
    // Warm both: the triangles' neighbours and the corners are built once a piece.
    for &(q, s, e) in &pairs {
        t.map.line(q, s, e);
        t.map.line_by_chain(q, s, e);
    }
    let mut times = [0u128; 2];
    for _ in 0..5 {
        let clock = std::time::Instant::now();
        for &(q, s, e) in &pairs {
            std::hint::black_box(t.map.line_by_chain(q, s, e));
        }
        times[0] += clock.elapsed().as_nanos();
        let clock = std::time::Instant::now();
        for &(q, s, e) in &pairs {
            std::hint::black_box(t.map.line(q, s, e));
        }
        times[1] += clock.elapsed().as_nanos();
    }
    let n = 5 * pairs.len() as u128;
    let (main, now) = (times[0] / n, times[1] / n);
    println!(
        "{} pairs on pieces with holes: main's line {main} ns, now {now} ns ({:.2} times)",
        pairs.len(),
        now as f64 / main.max(1) as f64
    );
    assert!(now <= 8 * main, "at most 8 times main's");
}

/// The coordinator's bars on Eden (#5595): on every piece with a hole, the one-time build of its corners and which
/// see each other (time, and its memory as counted), and the mean time of a line against main's over 200 seeded
/// pairs, back to back, twice. Prints the pieces over 8 times main's or 5 ms to build, and those over 128 corners.
/// Needs the exported Eden facts; run in release.
#[test]
#[ignore = "a measurement: needs the exported Eden facts file; run with --release -- --ignored --nocapture"]
// The wall clock times the test, never the engine (as `tests/sizes.rs`).
#[allow(clippy::disallowed_methods)]
fn eden_lines_on_pieces_with_holes_timed() {
    let mut t = eden().unwrap();
    let (mut rows, mut bytes, mut totals) = (Vec::new(), 0usize, [0u128; 2]);
    for q in 0..t.map.counts().0 as u32 {
        let pc = t.map.piece(q).clone();
        if pc.outline.len() < 2 || pc.triangles.len() < 2 {
            continue;
        }
        let mut rng = Rng(u64::from(q) * 7919 + 1);
        let pairs: Vec<(P, P)> = (0..200)
            .map(|_| (point_on(&pc, &mut rng), point_on(&pc, &mut rng)))
            .collect();
        // The triangles' neighbours first (main's too), then the corners alone.
        t.map.line_by_chain(q, pairs[0].0, pairs[0].1);
        let clock = std::time::Instant::now();
        let (corners, seen) = t.map.corner_counts(q);
        let build = clock.elapsed().as_nanos();
        // A corner: its point, its triangles (about six), its turn, its list's header; a pair seen: twice (u32, i64).
        bytes += corners * (16 + 24 + 6 * 4 + 40 + 24) + seen * 2 * 16;
        for &(s, e) in &pairs {
            t.map.line(q, s, e);
        }
        let mut ns = [0u128; 2];
        for _ in 0..2 {
            let clock = std::time::Instant::now();
            for &(s, e) in &pairs {
                std::hint::black_box(t.map.line_by_chain(q, s, e));
            }
            ns[0] += clock.elapsed().as_nanos();
            let clock = std::time::Instant::now();
            for &(s, e) in &pairs {
                std::hint::black_box(t.map.line(q, s, e));
            }
            ns[1] += clock.elapsed().as_nanos();
        }
        totals[0] += ns[0];
        totals[1] += ns[1];
        let (main, now) = (ns[0] / 400, ns[1] / 400);
        rows.push((q, corners, seen, build, main, now));
    }
    let n = 400 * rows.len() as u128;
    println!(
        "Eden: {} pieces with holes; a line: main's {} ns, now {} ns, on the mean; corners and sight kept: about {} KB",
        rows.len(),
        totals[0] / n,
        totals[1] / n,
        bytes / 1024
    );
    let builds: Vec<u128> = rows.iter().map(|r| r.3).collect();
    println!(
        "  one-time build: most {} µs, total {} µs",
        builds.iter().max().unwrap() / 1000,
        builds.iter().sum::<u128>() / 1000
    );
    let show = |r: &(u32, usize, usize, u128, u128, u128)| {
        format!(
            "piece {}: {} corners, {} pairs seen, build {} µs, main {} ns, now {} ns ({:.1} times)",
            r.0,
            r.1,
            r.2,
            r.3 / 1000,
            r.4,
            r.5,
            r.5 as f64 / r.4.max(1) as f64
        )
    };
    rows.sort_by_key(|r| std::cmp::Reverse(r.5 * 1000 / r.4.max(1)));
    for r in rows.iter().take(8) {
        println!("  slowest against main: {}", show(r));
    }
    for r in rows.iter().filter(|r| r.5 > 8 * r.4 || r.3 > 5_000_000) {
        println!("  over a bar: {}", show(r));
    }
    for r in rows.iter().filter(|r| r.1 > 128) {
        println!("  over 128 corners: {}", show(r));
    }
}
