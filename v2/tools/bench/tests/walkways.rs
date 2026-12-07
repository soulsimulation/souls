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
/// The graph's reach from the start: the decided 8 m, and anywhere (what a walk free to join a walkway where it likes
/// would find, the most the costed-pieces design could buy by the same rule).
const REACHES: [f64; 2] = [ON_WITHIN, f64::INFINITY];
const CUT: f64 = 1_000.0;
/// The bounds on W over S; the last, none, is the most the graph gives with Eden's walkways as they are.
const BOUNDS: [f64; 4] = [1.15, 1.25, 1.3, f64::INFINITY];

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
}

/// mm of `l`, and mm of it on a walkway (sampled every 0.25 m).
fn on_ways(l: &[P], ways: &[Way]) -> (f64, f64) {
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
            let hit = ways
                .iter()
                .any(|y| y.line.windows(2).any(|s| seg_d(p, s[0], s[1]) <= y.half));
            all += len / n as f64;
            on += if hit { len / n as f64 } else { 0.0 };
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
        let e = by_kind.entry(kind).or_default();
        e.0 += 1;
        e.1 += length(&line);
        ways.push(Way {
            line,
            half: width / 2.0,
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

    // The asks.
    let mut seed = Seed(6524);
    let (mut tries, mut linked) = (0, 0);
    struct Ask {
        s: f64,
        s_on: f64,
        today: Vec<P>,
        /// The way by the graph for each reach from the start ([`REACHES`]).
        graph: Vec<Option<(f64, f64, Vec<P>)>>,
    }
    let mut asks: Vec<Ask> = Vec::new();
    let (mut no_entry, mut off_ground, mut stretch_linked) = (0, 0, 0);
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
        let (s, s_on) = on_ways(&today, &ways);
        // The way by the graph.
        let near =
            |p: P| (0..nodes.len()).min_by(|&i, &j| d(nodes[i], p).total_cmp(&d(nodes[j], p)));
        starts.push(near(xz(&a)).map_or(f64::INFINITY, |i| d(nodes[i], xz(&a))));
        let mut graph = Vec::new();
        for (arm, reach) in REACHES.into_iter().enumerate() {
            let first = arm == 0;
            let entry = near(xz(&a)).filter(|&i| d(nodes[i], xz(&a)) <= reach);
            graph.push((|| {
                let Some(entry) = entry else {
                    no_entry += usize::from(first);
                    return None;
                };
                let exit = near(xz(&b))?;
                // Dijkstra over the graph.
                let mut dist = vec![f64::INFINITY; nodes.len()];
                let mut prev = vec![usize::MAX; nodes.len()];
                let mut heap = BinaryHeap::new();
                dist[entry] = 0.0;
                heap.push((std::cmp::Reverse((0.0f64).to_bits()), entry));
                while let Some((std::cmp::Reverse(c), u)) = heap.pop() {
                    let c = f64::from_bits(c);
                    if c > dist[u] || u == exit {
                        if u == exit {
                            break;
                        }
                        continue;
                    }
                    for &(v, l, _) in &adj[u] {
                        if c + l < dist[v] {
                            dist[v] = c + l;
                            prev[v] = u;
                            heap.push((std::cmp::Reverse((c + l).to_bits()), v));
                        }
                    }
                }
                if !dist[exit].is_finite() {
                    return None;
                }
                let mut path = vec![exit];
                while *path.last().unwrap() != entry {
                    path.push(prev[*path.last().unwrap()]);
                }
                path.reverse();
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
                let (w, w_on) = on_ways(&line, &ways);
                Some((w, w_on, line))
            })());
        }
        asks.push(Ask {
            s,
            s_on,
            today,
            graph,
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
        "today: {:.1} km walked, {:.1} % on walkways; median ask {:.1} m",
        all / 1e6,
        100.0 * on / all,
        {
            let mut v: Vec<f64> = asks.iter().map(|a| a.s).collect();
            v.sort_by(f64::total_cmp);
            v[v.len() / 2] / 1000.0
        }
    );
    checks.sort_by(f64::total_cmp);
    eprintln!(
        "check: today's line drawn here over Map::walked: p1 {:.3}, median {:.3}, p99 {:.3}",
        checks[checks.len() / 100],
        checks[checks.len() / 2],
        checks[checks.len() * 99 / 100]
    );
    eprintln!(
        "graph: no point within {} m of the start {no_entry}; a via point off the open ground {off_ground}; a stretch across a link {stretch_linked}",
        ON_WITHIN / 1000.0
    );
    starts.sort_by(f64::total_cmp);
    eprintln!(
        "an ask's start to the nearest walkway line: median {:.1} m, p25 {:.1} m, p75 {:.1} m",
        starts[starts.len() / 2] / 1000.0,
        starts[starts.len() / 4] / 1000.0,
        starts[starts.len() * 3 / 4] / 1000.0
    );
    for (arm, reach) in REACHES.into_iter().enumerate() {
        eprintln!("on the graph within {} m of the start:", reach / 1000.0);
        for bound in BOUNDS {
            let (mut within, mut taken, mut walked, mut walked_on, mut ratios) =
                (0, 0, 0.0, 0.0, vec![]);
            for a in &asks {
                let mut way = (a.s, a.s_on);
                if let Some((w, w_on, _)) = &a.graph[arm]
                    && *w <= bound * a.s
                {
                    within += 1;
                    if *w_on >= 0.5 * *w {
                        taken += 1;
                        way = (*w, *w_on);
                    }
                }
                walked += way.0;
                walked_on += way.1;
                ratios.push(way.0 / a.s);
            }
            ratios.sort_by(f64::total_cmp);
            eprintln!(
                "bound {bound}: {within} of {} have a way by the graph within it, {taken} take it (half on walkway); {:.1} % of walked metres on walkways; {:.1} km walked ({:+.1} %); length over shortest p99 {:.3}, max {:.3}",
                asks.len(),
                100.0 * walked_on / walked,
                walked / 1e6,
                100.0 * (walked / all - 1.0),
                ratios[ratios.len() * 99 / 100],
                ratios[ratios.len() - 1]
            );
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
