//! #6524: how much of a lone walk on Eden 2026's open ground lies on its walkways (footpaths, piers, bridges) today,
//! and how much a walkway graph walked by via points would buy. A measure, not a check: it prints and asserts nothing
//! about the share.
//!
//! - **The world**: Eden 2026's facts loaded with every entry in `content/kinds` (generated, never committed:
//!   `node v2/tools/import-eden/export/export.ts` from the repository root, or `EDEN_FACTS=<file>`), the map a standard
//!   body walks on built from its tree, as `v2/tools/import-eden/tests/rooms.rs` builds it.
//! - **The walkways**: the things whose entry is one of [`WALKWAYS`] (the list lives here only, #6524), each its own
//!   line ([`F_LINE`], world mm) and width ([`F_LINE_WIDTH`]; Eden writes none, so its def's `params.width` stands in
//!   and is counted). A point is on a walkway when it lies within half the width of a line.
//! - **The asks**: 1,000 seeded pairs of Eden's named outdoor places (an area's or a landmark's outline, at its
//!   middle, held by the open ground within 1.5 m), more than 15 m apart in a straight line, whose route crosses no
//!   link. Today's walk is the route's line: each piece's own line ([`Map::line`]) between the portals it aims at.
//! - **The graph**: each line cut every metre, joined where two lines' points come within their half-widths of each
//!   other. The way by the graph: on at the graph point nearest the start within 8 m, along the graph (shortest), off at
//!   the graph point nearest the goal; via points are the lines' corners and joins, each stretch walked by today's
//!   route. It is taken when its length W is at most the bound times today's S and at least half of W is on walkway.
//! - **The picture**: with `WALKWAYS_SVG=<file>`, 20 walks over the walkways, today's line red and the graph's blue.
//! - **The options** (#6525, after #6715 joined Eden's paths): the same way for each arm of [`ARMS`], a reach from the
//!   start and how the graph is joined: at the point nearest the start and left at the point nearest the goal (the
//!   decided rule), or at the best points (one search from every graph point within the reach, a metre off the graph
//!   weighed `k` times a metre on it, left where that weight plus the rest to the goal is least). For each arm and bound:
//!   the share, how many walks take the graph, W/S at p50 and p99 of those, and how many walks are at least half on a
//!   walkway (what a Follow shot shows). Then the content each would still need for a share: the off-walkway metres of
//!   the walks as they would go, counted in 4 m squares, the busiest squares first, a square standing for 4 m of path.
//!
//! - **The engine's rule** (#6525, as built: `Map::by_walkways`): each ask as the world plans it, its walkways the
//!   engine's own (`sim::routes::walkways`, open ground only); the line is each stretch between its via points walked
//!   as today's. Printed: the share, how many walks take the walkways, W/S (the world's measure) at p50, p99 and max of
//!   those and p99 of all, and how many walks are at least half on a walkway. Asserted: A1 (at least twice today's
//!   share) and A2 (none over 1.3, 99 in 100 within 1.25).
//!
//! `cargo test -p bench --release --test walkways -- --ignored --nocapture` from `v2/`.

use import_eden::json::{self, Json};
use import_eden::{F_LINE, F_LINE_WIDTH, F_PARAMS, entry_name, kind_name};
use replica::encode::Value;
use replica::ids::Id;
use replica::kinds::sizes::Size;
use replica::pose::Vec3;
use replica::tree::Tree;
use sim::routes::{HANDS, Hop, Map, Spot};
use std::collections::{BTreeMap, BinaryHeap};
use std::fmt::Write;

/// The walkway kinds: in the build, `geometry.walkway: true` in each entry (#6524's decision).
const WALKWAYS: [&str; 3] = ["eden:footpath", "eden:pier", "eden:bridge"];
const ASKS: usize = 1000;
/// mm: the least straight distance of an ask, the graph's reach from the start, the cut of a line.
const OVER: f64 = 15_000.0;
const ON_WITHIN: f64 = 8_000.0;
/// The ways onto the graph (#6525's options): the reach from the start, and `k`, the weight of a metre off the graph
/// when the best points are chosen (0: the decided rule, nearest the start and nearest the goal). The first two are
/// #6524's: the decided 8 m, and anywhere (what a walk free to join a walkway where it likes would find).
const ARMS: [(f64, f64); 10] = [
    (ON_WITHIN, 0.0),
    (f64::INFINITY, 0.0),
    (15_000.0, 0.0),
    (20_000.0, 0.0),
    (ON_WITHIN, 1.5),
    (15_000.0, 1.5),
    (20_000.0, 1.5),
    (ON_WITHIN, 3.0),
    (15_000.0, 3.0),
    (20_000.0, 3.0),
];
const CUT: f64 = 1_000.0;
/// The bounds on W over S; the last, none, is the most the graph gives with Eden's walkways as they are.
const BOUNDS: [f64; 6] = [1.15, 1.25, 1.3, 1.5, 2.0, f64::INFINITY];
/// The content estimate: the square a stretch of new path stands for, and the shares asked of it.
const SQUARE: f64 = 4_000.0;
const SHARES: [f64; 4] = [0.3, 0.4, 0.5, 0.6];

fn facts_path() -> String {
    std::env::var("EDEN_FACTS").unwrap_or_else(|_| {
        concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../.local/import-eden/eden-2026.facts.json"
        )
        .to_string()
    })
}

/// Every `souls-entry/1` file under `dir`: kind -> its text.
fn entries(dir: &std::path::Path, out: &mut BTreeMap<String, String>) {
    let mut paths: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            entries(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            let text = std::fs::read_to_string(&p).unwrap();
            let v = json::parse_skipping_fractions(&text).unwrap();
            if v.get("format").and_then(Json::str) == Some("souls-entry/1")
                && let Some(k) = v.get("kind").and_then(Json::str)
            {
                out.insert(k.to_owned(), text);
            }
        }
    }
}

/// SplitMix64, as the walkers bench draws.
struct Seed(u64);
impl Seed {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
}

type P = [f64; 2];
fn d(a: P, b: P) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}
fn seg_d(p: P, a: P, b: P) -> f64 {
    let (ex, ez) = (b[0] - a[0], b[1] - a[1]);
    let l2 = ex * ex + ez * ez;
    let t = if l2 == 0.0 {
        0.0
    } else {
        (((p[0] - a[0]) * ex + (p[1] - a[1]) * ez) / l2).clamp(0.0, 1.0)
    };
    d(p, [a[0] + ex * t, a[1] + ez * t])
}
fn length(l: &[P]) -> f64 {
    l.windows(2).map(|w| d(w[0], w[1])).sum()
}

struct Way {
    line: Vec<P>,
    half: f64,
    /// In the graph: every walkway, or with `WALKWAYS_GRAPH=open` only those on the open ground (not a pier's or a
    /// bridge's deck, which a stretch reaches across a link).
    in_graph: bool,
}

/// A piece of a walkway's line and its half-width.
type Piece = (P, P, f64);
/// The way by the graph: W, W on walkway, the line.
type GraphWay = Option<(f64, f64, Vec<P>)>;

/// The walkways' pieces by 10 m square, for asking whether a point is on one.
struct Ways(BTreeMap<(i64, i64), Vec<Piece>>);
const GRID: f64 = 10_000.0;
impl Ways {
    fn new(ways: &[Way]) -> Self {
        let mut g: BTreeMap<(i64, i64), Vec<Piece>> = BTreeMap::new();
        for y in ways {
            for s in y.line.windows(2) {
                let lo = [s[0][0].min(s[1][0]) - y.half, s[0][1].min(s[1][1]) - y.half];
                let hi = [s[0][0].max(s[1][0]) + y.half, s[0][1].max(s[1][1]) + y.half];
                for i in (lo[0] / GRID).floor() as i64..=(hi[0] / GRID).floor() as i64 {
                    for j in (lo[1] / GRID).floor() as i64..=(hi[1] / GRID).floor() as i64 {
                        g.entry((i, j)).or_default().push((s[0], s[1], y.half));
                    }
                }
            }
        }
        Ways(g)
    }
    fn on(&self, p: P) -> bool {
        let c = ((p[0] / GRID).floor() as i64, (p[1] / GRID).floor() as i64);
        self.0
            .get(&c)
            .is_some_and(|v| v.iter().any(|&(a, b, h)| seg_d(p, a, b) <= h))
    }
}

/// mm of `l`, and mm of it on a walkway (sampled every 0.25 m).
fn on_ways(l: &[P], ways: &Ways) -> (f64, f64) {
    let mut off = |_: P, _: f64| {};
    on_ways_off(l, ways, &mut off)
}

/// The same, handing each off-walkway sample (its point and length) to `off`.
fn on_ways_off(l: &[P], ways: &Ways, off: &mut dyn FnMut(P, f64)) -> (f64, f64) {
    let (mut all, mut on) = (0.0, 0.0);
    for w in l.windows(2) {
        let len = d(w[0], w[1]);
        let n = (len / 250.0).ceil().max(1.0) as usize;
        for k in 0..n {
            let t = (k as f64 + 0.5) / n as f64;
            let p = [
                w[0][0] + (w[1][0] - w[0][0]) * t,
                w[0][1] + (w[1][1] - w[0][1]) * t,
            ];
            let hit = ways.on(p);
            all += len / n as f64;
            if hit {
                on += len / n as f64;
            } else {
                off(p, len / n as f64);
            }
        }
    }
    (all, on)
}

/// Today's walk from `from` to `to` on the open ground: each piece's own line between the portals the route aims at.
/// None when there is no route or it crosses a link.
fn walk(map: &mut Map, tree: &Tree, ground: Id, from: Spot, to: Spot) -> Option<Vec<P>> {
    let r = map.route(tree, from, to, HANDS).ok()?;
    let walked = map.walked(&r, from, to) as f64;
    let mut pieces = Vec::new();
    for h in &r.hops {
        match h {
            Hop::Patch { at, piece } if at.node == ground => pieces.push(*piece),
            _ => return None,
        }
    }
    let xz = |p: [i64; 3]| [p[0], p[2]];
    let mut ends = vec![xz(from.at)];
    ends.extend(r.waypoints.iter().map(|w| xz(*w)));
    ends.push(xz(to.at));
    if ends.len() != pieces.len() + 1 {
        return None;
    }
    let mut out: Vec<P> = Vec::new();
    for (k, q) in pieces.iter().enumerate() {
        for p in map.line(*q, ends[k], ends[k + 1]) {
            let p = [p[0] as f64, p[1] as f64];
            if out.last().is_none_or(|l| d(*l, p) > 0.5) {
                out.push(p);
            }
        }
    }
    // Today's line as drawn here against the world's own measure of the walk (the spot tables').
    let over = length(&out) / walked.max(1.0);
    OVER_WALKED.with(|o| o.borrow_mut().push(over));
    Some(out)
}

thread_local! {
    /// Each walk's line here over [`Map::walked`].
    static OVER_WALKED: std::cell::RefCell<Vec<f64>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[test]
#[ignore = "needs Eden 2026's generated facts"]
fn how_much_of_a_walk_follows_edens_walkways() {
    let text = std::fs::read_to_string(facts_path()).expect("the facts file");
    let facts = json::parse(&text).expect("facts JSON");
    let mut found = BTreeMap::new();
    entries(
        std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../content/kinds"
        )),
        &mut found,
    );
    let texts: Vec<(String, String)> = found.into_iter().collect();
    let im = import_eden::load_with(&text, &texts).expect("Eden loads");
    let ground = im.nodes["ground"];
    let mut map = Map::build_for(&im.tree, ground, Size::Standard, &|_| 0).expect("the map");

    // The walkways, by their entry, each its own line and width.
    let mut ways: Vec<Way> = Vec::new();
    let mut kinds: Vec<String> = Vec::new();
    let mut by_kind: BTreeMap<String, (usize, f64)> = BTreeMap::new();
    let (mut own_width, mut params_width) = (0, 0);
    for &id in im.nodes.values() {
        let Some(n) = im.tree.handle(id).and_then(|h| im.tree.node(h)) else {
            continue;
        };
        let f = n.fields();
        let kind = kind_name(entry_name(n.kind().as_str(), f));
        if !WALKWAYS.contains(&kind.as_str()) {
            continue;
        }
        let Some(Value::Array(ps)) = f.get(&F_LINE) else {
            continue;
        };
        let num = |v: &Value| match v {
            Value::Uint(u) => *u as f64,
            Value::Nint(n) => -1.0 - *n as f64,
            _ => 0.0,
        };
        let line: Vec<P> = ps
            .iter()
            .filter_map(|p| match p {
                Value::Array(xz) if xz.len() >= 2 => Some([num(&xz[0]), num(&xz[1])]),
                _ => None,
            })
            .collect();
        let width = match (f.get(&F_LINE_WIDTH), f.get(&F_PARAMS)) {
            (Some(w), _) => {
                own_width += 1;
                num(w)
            }
            (None, Some(Value::Bytes(b))) => {
                params_width += 1;
                // The params' `width`, metres (the JSON reader here keeps no fraction, so the number is read as text).
                let t = std::str::from_utf8(b).unwrap_or("");
                let w = t.split("\"width\":").nth(1).and_then(|r| {
                    let e = r
                        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
                        .unwrap_or(r.len());
                    r[..e].parse::<f64>().ok()
                });
                w.unwrap_or(2.0) * 1000.0
            }
            _ => 2000.0,
        };
        let e = by_kind.entry(kind.clone()).or_default();
        e.0 += 1;
        e.1 += length(&line);
        let in_graph =
            std::env::var("WALKWAYS_GRAPH").as_deref() != Ok("open") || kind == "eden:footpath";
        kinds.push(kind.clone());
        ways.push(Way {
            line,
            half: width / 2.0,
            in_graph,
        });
    }
    eprintln!(
        "walkways by kind (count, km): {by_kind:?}; width from F_LINE_WIDTH {own_width}, from params {params_width}"
    );

    // The graph: each line cut every metre, its corners marked; joins within the two half-widths.
    let (mut nodes, mut corner, mut way_of): (Vec<P>, Vec<bool>, Vec<usize>) =
        (vec![], vec![], vec![]);
    let mut adj: Vec<Vec<(usize, f64, bool)>> = vec![];
    for (w, y) in ways.iter().enumerate() {
        if !y.in_graph {
            continue;
        }
        let mut last: Option<usize> = None;
        for (k, s) in y.line.windows(2).enumerate() {
            let n = (d(s[0], s[1]) / CUT).ceil().max(1.0) as usize;
            for i in (if k == 0 { 0 } else { 1 })..=n {
                let t = i as f64 / n as f64;
                let p = [
                    s[0][0] + (s[1][0] - s[0][0]) * t,
                    s[0][1] + (s[1][1] - s[0][1]) * t,
                ];
                let at = nodes.len();
                nodes.push(p);
                corner.push(i == 0 || i == n);
                way_of.push(w);
                adj.push(vec![]);
                if let Some(l) = last {
                    let len = d(nodes[l], p);
                    adj[l].push((at, len, false));
                    adj[at].push((l, len, false));
                }
                last = Some(at);
            }
        }
    }
    let mut joins = 0;
    for a in 0..nodes.len() {
        for b in a + 1..nodes.len() {
            if way_of[a] != way_of[b] {
                let g = d(nodes[a], nodes[b]);
                if g <= ways[way_of[a]].half + ways[way_of[b]].half {
                    adj[a].push((b, g, true));
                    adj[b].push((a, g, true));
                    joins += 1;
                }
            }
        }
    }
    let parts = {
        let mut part = vec![usize::MAX; nodes.len()];
        let mut count = 0;
        for s in 0..nodes.len() {
            if part[s] != usize::MAX {
                continue;
            }
            let mut stack = vec![s];
            part[s] = count;
            while let Some(a) = stack.pop() {
                for &(b, ..) in &adj[a] {
                    if part[b] == usize::MAX {
                        part[b] = count;
                        stack.push(b);
                    }
                }
            }
            count += 1;
        }
        count
    };
    eprintln!(
        "graph: {} points cut every {} m, {joins} join edges, {parts} connected parts",
        nodes.len(),
        CUT / 1000.0
    );

    // The places: named outdoor areas and landmarks, at their outline's middle, held by the open ground.
    let mut places: Vec<(String, Spot)> = Vec::new();
    for p in facts.get("places").map(Json::arr).unwrap_or(&[]) {
        let of = p.get("of").and_then(Json::str).unwrap_or("");
        if of != "area" && of != "landmark" {
            continue;
        }
        let poly = p.get("polygon").map(Json::arr).unwrap_or(&[]);
        if poly.is_empty() {
            continue;
        }
        let c = poly.iter().fold([0.0, 0.0], |m, q| {
            let v = q.arr();
            [
                m[0] + v[0].int().unwrap_or(0) as f64,
                m[1] + v[1].int().unwrap_or(0) as f64,
            ]
        });
        let c = [c[0] / poly.len() as f64, c[1] / poly.len() as f64];
        let at = Vec3::new(c[0] as i64 * 1000, 0, c[1] as i64 * 1000);
        if let Some(s) = map.spot_near(ground, at, 1_500) {
            places.push((
                p.get("name").and_then(Json::str).unwrap_or("?").to_owned(),
                s,
            ));
        }
    }
    let xz = |s: &Spot| [s.at[0] as f64, s.at[2] as f64];
    let spot_at = |map: &Map, p: P, y: i64| {
        map.spot_near(
            ground,
            Vec3::new(p[0] as i64 * 1000, y * 1000, p[1] as i64 * 1000),
            1_500,
        )
    };

    let index = Ways::new(&ways);

    // The engine's own walkways (#6525): its build time, and how many of its points lie on a pier's or a bridge's line
    // (the decision keeps them out: only the open ground's walkways).
    #[allow(clippy::disallowed_methods)]
    let t0 = std::time::Instant::now();
    let engine_ways = map.walkways(&im.tree, ground);
    #[allow(clippy::disallowed_methods)]
    let built = t0.elapsed();
    let decks = engine_ways
        .points()
        .iter()
        .filter(|p| {
            let q = [p[0] as f64, p[1] as f64];
            ways.iter().zip(&kinds).any(|(y, k)| {
                k != "eden:footpath" && y.line.windows(2).any(|s| seg_d(q, s[0], s[1]) <= y.half)
            })
        })
        .count();
    let (points, joins) = engine_ways.counts();
    let parts = engine_ways.parts();
    let mut sizes: BTreeMap<u32, usize> = BTreeMap::new();
    for p in &parts {
        *sizes.entry(*p).or_default() += 1;
    }
    let mut sizes: Vec<usize> = sizes.into_values().collect();
    sizes.sort_unstable_by(|a, b| b.cmp(a));
    eprintln!(
        "engine walkways: {} joined parts, the largest {:?}",
        sizes.len(),
        &sizes[..sizes.len().min(12)]
    );
    eprintln!(
        "engine walkways: {points} points, {joins} joins, built in {} ms; points on a pier's or a bridge's deck {decks}",
        built.as_millis()
    );

    // The asks.
    let mut seed = Seed(6524);
    let (mut tries, mut linked) = (0, 0);
    struct Ask {
        s: f64,
        s_on: f64,
        today: Vec<P>,
        /// The way by the graph for each arm ([`ARMS`]): W, W on walkway, the line.
        graph: Vec<GraphWay>,
        /// The engine's walk: its length and length on walkway as drawn here, the world's W over S, and whether it
        /// takes the walkways.
        engine: (f64, f64, f64, bool),
        /// Why the engine kept today's route, if it did.
        why: &'static str,
    }
    let mut asks: Vec<Ask> = Vec::new();
    let mut why_not: BTreeMap<&str, usize> = BTreeMap::new();
    let mut shown_misses = 0;
    let mut no_entry = [0usize; ARMS.len()];
    let (mut off_ground, mut stretch_linked) = (0, 0);
    let mut starts: Vec<f64> = Vec::new();
    let mut checks: Vec<f64> = Vec::new();
    while asks.len() < ASKS && tries < 50 * ASKS {
        tries += 1;
        let (a, b) = (
            places[seed.below(places.len())].1,
            places[seed.below(places.len())].1,
        );
        if d(xz(&a), xz(&b)) <= OVER {
            continue;
        }
        let Some(today) = walk(&mut map, &im.tree, ground, a, b) else {
            linked += 1;
            continue;
        };
        checks.push(OVER_WALKED.with(|o| *o.borrow().last().expect("a walk")));
        let (s, s_on) = on_ways(&today, &index);
        // The way by the graph, for each arm; the walk for one entry and exit is made once.
        let near =
            |p: P| (0..nodes.len()).min_by(|&i, &j| d(nodes[i], p).total_cmp(&d(nodes[j], p)));
        let (from, to) = (xz(&a), xz(&b));
        starts.push(near(from).map_or(f64::INFINITY, |i| d(nodes[i], from)));
        let mut made: BTreeMap<(usize, usize), GraphWay> = BTreeMap::new();
        let mut graph = Vec::new();
        for (arm, (reach, k)) in ARMS.into_iter().enumerate() {
            let first = arm == 0;
            let mut dist = vec![f64::INFINITY; nodes.len()];
            let mut prev = vec![usize::MAX; nodes.len()];
            let mut heap = BinaryHeap::new();
            let fixed_exit = if k == 0.0 {
                // The decided rule: on nearest the start, off nearest the goal.
                let Some(entry) = near(from).filter(|&i| d(nodes[i], from) <= reach) else {
                    no_entry[arm] += 1;
                    graph.push(None);
                    continue;
                };
                dist[entry] = 0.0;
                heap.push((std::cmp::Reverse(0.0f64.to_bits()), entry));
                near(to)
            } else {
                // The best points: every graph point within the reach is an entry, weighed k per metre off.
                for (i, n) in nodes.iter().enumerate() {
                    let o = d(*n, from);
                    if o <= reach {
                        dist[i] = k * o;
                        heap.push((std::cmp::Reverse(dist[i].to_bits()), i));
                    }
                }
                if heap.is_empty() {
                    no_entry[arm] += 1;
                    graph.push(None);
                    continue;
                }
                None
            };
            while let Some((std::cmp::Reverse(c), u)) = heap.pop() {
                let c = f64::from_bits(c);
                if c > dist[u] {
                    continue;
                }
                if Some(u) == fixed_exit {
                    break;
                }
                for &(v, l, _) in &adj[u] {
                    if c + l < dist[v] {
                        dist[v] = c + l;
                        prev[v] = u;
                        heap.push((std::cmp::Reverse((c + l).to_bits()), v));
                    }
                }
            }
            let exit = fixed_exit.or_else(|| {
                (0..nodes.len())
                    .filter(|&i| dist[i].is_finite())
                    .min_by(|&i, &j| {
                        (dist[i] + k * d(nodes[i], to)).total_cmp(&(dist[j] + k * d(nodes[j], to)))
                    })
            });
            let Some(exit) = exit.filter(|&e| dist[e].is_finite()) else {
                graph.push(None);
                continue;
            };
            let mut path = vec![exit];
            while prev[*path.last().unwrap()] != usize::MAX {
                path.push(prev[*path.last().unwrap()]);
            }
            path.reverse();
            let entry = path[0];
            if let Some(got) = made.get(&(entry, exit)) {
                graph.push(got.clone());
                continue;
            }
            let got = (|| {
                // Via points: the ends, the lines' corners and the joins' ends.
                let via: Vec<P> = path
                    .iter()
                    .enumerate()
                    .filter(|&(k, &n)| {
                        k == 0
                            || k == path.len() - 1
                            || corner[n]
                            || way_of[n] != way_of[path[k - 1]]
                            || way_of[n] != way_of[path[k + 1]]
                    })
                    .map(|(_, &n)| nodes[n])
                    .collect();
                let mut spots = vec![a];
                for p in &via {
                    let Some(s) = spot_at(&map, *p, a.at[1]) else {
                        off_ground += usize::from(first);
                        return None;
                    };
                    spots.push(s);
                }
                spots.push(b);
                let mut line: Vec<P> = Vec::new();
                for w in spots.windows(2) {
                    let Some(l) = walk(&mut map, &im.tree, ground, w[0], w[1]) else {
                        stretch_linked += usize::from(first);
                        return None;
                    };
                    line.extend(l);
                }
                let (w, w_on) = on_ways(&line, &index);
                Some((w, w_on, line))
            })();
            made.insert((entry, exit), got.clone());
            graph.push(got);
        }
        // The engine's rule, as the world plans the walk.
        let mut why: &'static str = "";
        let engine = (|| {
            let r = map.route(&im.tree, a, b, HANDS).ok()?;
            let shortest = map.walked(&r, a, b);
            let by = match map.by_walkways(&im.tree, ground, HANDS, (a, b), &r, shortest) {
                Ok(by) => by,
                Err(w) => {
                    *why_not.entry(w).or_default() += 1;
                    why = w;
                    return None;
                }
            };
            let stops: Vec<Spot> = [a]
                .into_iter()
                .chain(by.via.iter().copied())
                .chain([b])
                .collect();
            let mut line: Vec<P> = Vec::new();
            for w in stops.windows(2) {
                line.extend(walk(&mut map, &im.tree, ground, w[0], w[1])?);
            }
            let (w, w_on) = on_ways(&line, &index);
            Some((w, w_on, by.walked as f64 / shortest as f64, true))
        })()
        .unwrap_or((s, s_on, 1.0, false));
        if why == "walkways-mostly-off"
            && shown_misses < 8
            && let Some((gw, gon, _)) = &graph[6]
            && *gw <= 1.25 * s
            && *gon >= 0.5 * *gw
            && let Some(points) = engine_ways.best([a.at[0], a.at[2]], [b.at[0], b.at[2]])
        {
            shown_misses += 1;
            let mut stops = vec![a];
            for p in &points {
                if let Some(sp) = map.spot(ground, Vec3::new(p[0] * 1000, 0, p[1] * 1000)) {
                    stops.push(sp);
                }
            }
            stops.push(b);
            let mut line: Vec<P> = Vec::new();
            for w in stops.windows(2) {
                line.extend(walk(&mut map, &im.tree, ground, w[0], w[1]).unwrap_or_default());
            }
            let (ew, eon) = on_ways(&line, &index);
            let along: f64 = points
                .windows(2)
                .map(|w| {
                    d(
                        [w[0][0] as f64, w[0][1] as f64],
                        [w[1][0] as f64, w[1][1] as f64],
                    )
                })
                .sum();
            eprintln!(
                "miss: S {:.1} m; B3 W {:.1} on {:.1}; engine via {} (on {:.1} m from the start, off {:.1} m from the goal, {along:.0} m along), drawn W {:.1} on {:.1}",
                s / 1000.0,
                gw / 1000.0,
                gon / 1000.0,
                points.len(),
                d(xz(&a), [points[0][0] as f64, points[0][1] as f64]) / 1000.0,
                d(
                    xz(&b),
                    [
                        points[points.len() - 1][0] as f64,
                        points[points.len() - 1][1] as f64
                    ]
                ) / 1000.0,
                ew / 1000.0,
                eon / 1000.0,
            );
        }
        asks.push(Ask {
            s,
            s_on,
            today,
            graph,
            engine,
            why,
        });
    }
    eprintln!(
        "places {} held by the open ground; asks {} of {tries} draws ({linked} routed across a link or not at all)",
        places.len(),
        asks.len()
    );
    let (all, on) = asks
        .iter()
        .fold((0.0, 0.0), |m, a| (m.0 + a.s, m.1 + a.s_on));
    eprintln!(
        "today: {:.1} km walked, {:.1} % on walkways; median ask {:.1} m; walks at least half on walkways {}",
        all / 1e6,
        100.0 * on / all,
        {
            let mut v: Vec<f64> = asks.iter().map(|a| a.s).collect();
            v.sort_by(f64::total_cmp);
            v[v.len() / 2] / 1000.0
        },
        asks.iter().filter(|a| a.s_on >= 0.5 * a.s).count()
    );
    checks.sort_by(f64::total_cmp);
    eprintln!(
        "check: today's line drawn here over Map::walked: p1 {:.3}, median {:.3}, p99 {:.3}",
        checks[checks.len() / 100],
        checks[checks.len() / 2],
        checks[checks.len() * 99 / 100]
    );
    eprintln!(
        "graph: no point within {} m of the start {}; a via point off the open ground {off_ground}; a stretch across a link {stretch_linked}",
        ON_WITHIN / 1000.0,
        no_entry[0]
    );
    starts.sort_by(f64::total_cmp);
    eprintln!(
        "an ask's start to the nearest walkway line: median {:.1} m, p25 {:.1} m, p75 {:.1} m",
        starts[starts.len() / 2] / 1000.0,
        starts[starts.len() / 4] / 1000.0,
        starts[starts.len() * 3 / 4] / 1000.0
    );
    // The engine's rule (#6525).
    {
        let (mut w, mut w_on, mut half) = (0.0, 0.0, 0);
        let (mut taken, mut ratios): (Vec<f64>, Vec<f64>) = (vec![], vec![]);
        for a in &asks {
            let (ew, eon, ratio, took) = a.engine;
            w += ew;
            w_on += eon;
            half += usize::from(eon >= 0.5 * ew);
            ratios.push(ratio);
            if took {
                taken.push(ratio);
            }
        }
        ratios.sort_by(f64::total_cmp);
        taken.sort_by(f64::total_cmp);
        let q = |v: &[f64], p: usize| {
            v.get((v.len() * p / 100).min(v.len().saturating_sub(1)))
                .copied()
                .unwrap_or(f64::NAN)
        };
        let share = 100.0 * w_on / w;
        eprintln!(
            "engine (Map::by_walkways): {share:.1} % of walked metres on walkways (today {:.1} %); {} of {} take the walkways; W/S of those p50 {:.3}, p99 {:.3}, max {:.3}; all p99 {:.3}; {:.1} km walked ({:+.1} %); walks at least half on walkways {half}",
            100.0 * on / all,
            taken.len(),
            asks.len(),
            q(&taken, 50),
            q(&taken, 99),
            taken.last().copied().unwrap_or(1.0),
            q(&ratios, 99),
            w / 1e6,
            100.0 * (w / all - 1.0),
        );
        eprintln!("engine: why a walk keeps today's route: {why_not:?}");
        let mut missed: BTreeMap<&str, usize> = BTreeMap::new();
        for a in &asks {
            let b3 = a.graph[6]
                .as_ref()
                .is_some_and(|(w, w_on, _)| *w <= 1.25 * a.s && *w_on >= 0.5 * *w);
            if b3 && !a.engine.3 {
                *missed
                    .entry(if a.why.is_empty() {
                        "no-route-drawn"
                    } else {
                        a.why
                    })
                    .or_default() += 1;
            }
        }
        eprintln!(
            "engine: walks the measure's B3 takes and the engine does not, by why: {missed:?}"
        );
        assert!(
            share >= 2.0 * 100.0 * on / all,
            "A1: at least twice today's share"
        );
        assert!(
            ratios.last().copied().unwrap_or(1.0) <= 1.3,
            "A2: none over 1.3"
        );
        assert!(q(&ratios, 99) <= 1.25, "A2: 99 in 100 within 1.25");
    }
    // The walk each ask makes under an arm and a bound: the graph's when taken, else today's.
    let chosen = |arm: usize, bound: f64| -> Vec<(&[P], f64, f64, bool)> {
        asks.iter()
            .map(|a| match &a.graph[arm] {
                Some((w, w_on, l)) if *w <= bound * a.s && *w_on >= 0.5 * *w => {
                    (l.as_slice(), *w, *w_on, true)
                }
                _ => (a.today.as_slice(), a.s, a.s_on, false),
            })
            .collect()
    };
    for (arm, (reach, k)) in ARMS.into_iter().enumerate() {
        let how = if k == 0.0 {
            "on nearest the start, off nearest the goal".to_owned()
        } else {
            format!("on and off at the best points, a metre off weighed {k}")
        };
        eprintln!(
            "on the graph within {} m of the start, {how} ({} asks have no point within reach):",
            reach / 1000.0,
            no_entry[arm]
        );
        for bound in BOUNDS {
            let within = asks
                .iter()
                .filter(|a| a.graph[arm].as_ref().is_some_and(|g| g.0 <= bound * a.s))
                .count();
            let ways = chosen(arm, bound);
            let (mut walked, mut walked_on, mut ratios, mut taken_ratios, mut half) =
                (0.0, 0.0, vec![], vec![], 0);
            for (a, (_, w, w_on, taken)) in asks.iter().zip(&ways) {
                walked += w;
                walked_on += w_on;
                ratios.push(w / a.s);
                if *taken {
                    taken_ratios.push(w / a.s);
                }
                half += usize::from(*w_on >= 0.5 * *w);
            }
            ratios.sort_by(f64::total_cmp);
            taken_ratios.sort_by(f64::total_cmp);
            let q = |v: &[f64], p: usize| {
                if v.is_empty() {
                    f64::NAN
                } else {
                    v[(v.len() * p / 100).min(v.len() - 1)]
                }
            };
            eprintln!(
                "bound {bound}: {within} of {} have a way by the graph within it, {} take it (half on walkway); {:.1} % of walked metres on walkways; {:.1} km walked ({:+.1} %); length over shortest p99 {:.3}, max {:.3}; of those taken p50 {:.3}, p99 {:.3}; walks at least half on walkways {half}",
                asks.len(),
                taken_ratios.len(),
                100.0 * walked_on / walked,
                walked / 1e6,
                100.0 * (walked / all - 1.0),
                ratios[ratios.len() * 99 / 100],
                ratios[ratios.len() - 1],
                q(&taken_ratios, 50),
                q(&taken_ratios, 99),
            );
        }
    }

    // The content each would still need: the busiest 4 m squares of off-walkway walking, each standing for 4 m of path.
    let need = |ways: &[(&[P], f64, f64, bool)]| {
        let mut squares: BTreeMap<(i64, i64), f64> = BTreeMap::new();
        let (mut walked, mut walked_on) = (0.0, 0.0);
        for (l, ..) in ways {
            let (w, w_on) = on_ways_off(l, &index, &mut |p, len| {
                *squares
                    .entry((
                        (p[0] / SQUARE).floor() as i64,
                        (p[1] / SQUARE).floor() as i64,
                    ))
                    .or_default() += len;
            });
            walked += w;
            walked_on += w_on;
        }
        let mut busy: Vec<((i64, i64), f64)> = squares.into_iter().collect();
        busy.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(&y.0)));
        let picks: Vec<usize> = SHARES
            .iter()
            .map(|&t| {
                let mut got = walked_on;
                let mut n = 0;
                while got < t * walked && n < busy.len() {
                    got += busy[n].1;
                    n += 1;
                }
                n
            })
            .collect();
        (100.0 * walked_on / walked, busy, picks)
    };
    eprintln!(
        "content still needed (km of new path on the busiest {} m squares) for {:?} of walked metres:",
        SQUARE / 1000.0,
        SHARES
    );
    let today_ways: Vec<(&[P], f64, f64, bool)> = asks
        .iter()
        .map(|a| (a.today.as_slice(), a.s, a.s_on, false))
        .collect();
    let (share, _, picks) = need(&today_ways);
    eprintln!(
        "today's routes: {share:.1} % now; {:?}",
        picks
            .iter()
            .map(|n| *n as f64 * SQUARE / 1e6)
            .collect::<Vec<_>>()
    );
    for (arm, (reach, k)) in ARMS.into_iter().enumerate() {
        for bound in [1.25, 1.3, 1.5] {
            let (share, busy, picks) = need(&chosen(arm, bound));
            eprintln!(
                "reach {} m, k {k}, bound {bound}: {share:.1} % now; {:?}",
                reach / 1000.0,
                picks
                    .iter()
                    .map(|n| *n as f64 * SQUARE / 1e6)
                    .collect::<Vec<_>>()
            );
            // Where, for the decided rule at 1.25: the squares for the highest share by their nearest named place.
            if arm == 0 && bound == 1.25 {
                for (t, &n) in SHARES.iter().zip(&picks) {
                    let mut by: BTreeMap<&str, f64> = BTreeMap::new();
                    for (c, _) in &busy[..n] {
                        let m = [(c.0 as f64 + 0.5) * SQUARE, (c.1 as f64 + 0.5) * SQUARE];
                        let (name, _) = places
                            .iter()
                            .min_by(|x, y| d(xz(&x.1), m).total_cmp(&d(xz(&y.1), m)))
                            .expect("a place");
                        *by.entry(name.as_str()).or_default() += SQUARE / 1000.0;
                    }
                    let mut by: Vec<(&str, f64)> = by.into_iter().collect();
                    by.sort_by(|x, y| y.1.total_cmp(&x.1).then(x.0.cmp(y.0)));
                    let top: f64 = by.iter().take(15).map(|x| x.1).sum();
                    eprintln!(
                        "  where, for {:.0} %: {} places; the top 15 ({top:.0} m of {:.0} m): {:?}",
                        t * 100.0,
                        by.len(),
                        n as f64 * SQUARE / 1000.0,
                        by.iter()
                            .take(15)
                            .map(|(p, m)| format!("{p} {m:.0} m"))
                            .collect::<Vec<_>>()
                    );
                }
            }
        }
    }

    // The picture: 20 walks that take the graph at 1.25, over the walkways.
    if let Ok(out) = std::env::var("WALKWAYS_SVG") {
        let shown: Vec<&Ask> = asks
            .iter()
            .filter(|a| {
                a.graph[0]
                    .as_ref()
                    .is_some_and(|(w, w_on, _)| *w <= 1.25 * a.s && *w_on >= 0.5 * *w)
            })
            .take(20)
            .collect();
        let pts = shown
            .iter()
            .flat_map(|a| a.today.iter().chain(a.graph[0].as_ref().unwrap().2.iter()));
        let (lo, hi) = pts.fold(([f64::MAX; 2], [f64::MIN; 2]), |(l, h), p| {
            (
                [l[0].min(p[0]), l[1].min(p[1])],
                [h[0].max(p[0]), h[1].max(p[1])],
            )
        });
        let (lo, hi) = (
            [lo[0] - 10_000.0, lo[1] - 10_000.0],
            [hi[0] + 10_000.0, hi[1] + 10_000.0],
        );
        let px = 1600.0 / (hi[0] - lo[0]).max(hi[1] - lo[1]);
        let pt = |p: &P| format!("{:.1},{:.1} ", (p[0] - lo[0]) * px, (p[1] - lo[1]) * px);
        let mut svg = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='{:.0}' height='{:.0}'><rect width='100%' height='100%' fill='#f4f1e8'/>",
            (hi[0] - lo[0]) * px,
            (hi[1] - lo[1]) * px
        );
        for y in &ways {
            let _ = write!(
                svg,
                "<polyline fill='none' stroke='#c9b48a' stroke-linecap='round' stroke-linejoin='round' stroke-width='{:.1}' points='",
                2.0 * y.half * px
            );
            y.line.iter().for_each(|p| svg.push_str(&pt(p)));
            svg.push_str("'/>");
        }
        for a in &shown {
            for (l, c) in [
                (&a.today, "#d33"),
                (&a.graph[0].as_ref().unwrap().2, "#2463d6"),
            ] {
                let _ = write!(
                    svg,
                    "<polyline fill='none' stroke='{c}' stroke-opacity='0.8' stroke-width='2' points='"
                );
                l.iter().for_each(|p| svg.push_str(&pt(p)));
                svg.push_str("'/>");
            }
            let _ = write!(
                svg,
                "<circle cx='{:.1}' cy='{:.1}' r='4' fill='#222'/>",
                (a.today[0][0] - lo[0]) * px,
                (a.today[0][1] - lo[1]) * px
            );
        }
        let _ = write!(
            svg,
            "<text x='12' y='24' font-family='sans-serif' font-size='16'>20 walks, x right, z down, {:.0} m across: walkways tan, today red, by the graph blue, start a dot</text></svg>",
            (hi[0] - lo[0]) / 1000.0
        );
        std::fs::write(&out, svg).expect("the picture");
        eprintln!("picture: {} walks", shown.len());
    }
}
