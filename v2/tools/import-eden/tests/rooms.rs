//! #6250: which of Eden 2026's rooms a body standing on the open ground can walk into.
//!
//! Loads Eden 2026's facts with every entry in `content/kinds`, as worldd does (generated, never committed:
//! `node v2/tools/import-eden/export/export.ts` from the repository root, or `EDEN_FACTS=<file>`), builds the map a
//! standard body walks on and finds each piece's part for a body with hands. Each room's floor is sampled on a 100 mm
//! grid inside its outline: a point a body may stand on is reached when its piece lies in the open ground's main part.
//! A room with ground to stand on and none of it reached cannot be entered (`closed`); one with nothing to stand on
//! has no room for a body (`no-standing-room`). Prints a line per such room and the counts.
//! `cargo test -p import-eden --release --test rooms -- --ignored --nocapture` from `v2/`.

use import_eden::json::{self, Json};
use replica::kinds::sizes::Size;
use replica::pose::Vec3;
use sim::routes::{HANDS, Map};
use std::collections::BTreeMap;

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

/// `p` turned by `yaw` millidegrees about the vertical, as a thing's pose turns its frame (yaw 270° takes +z to -x).
fn turn(p: [f64; 2], yaw: i64) -> [f64; 2] {
    let t = (yaw as f64 / 1000.0).to_radians();
    let (s, c) = t.sin_cos();
    [p[0] * c + p[1] * s, -p[0] * s + p[1] * c]
}

fn inside(poly: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut odd = false;
    for k in 0..poly.len() {
        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1])
        {
            odd = !odd;
        }
    }
    odd
}

fn int(j: &Json, k: &str) -> i64 {
    j.get(k).and_then(Json::int).unwrap_or(0)
}

#[test]
#[ignore = "needs Eden 2026's generated facts"]
fn which_eden_rooms_a_body_walks_into() {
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
    for size in [Size::Small, Size::Standard, Size::Large, Size::Giant] {
        let map = Map::build_for(&im.tree, ground, size, &|_| 0).expect("the map");
        let (n, ..) = map.counts();
        let parts = map.parts(HANDS);
        // The main part: the one holding the most pieces of the open ground.
        let mut ground_parts: BTreeMap<u32, usize> = BTreeMap::new();
        for q in 0..n as u32 {
            if map.patch_of(q).node == ground {
                *ground_parts.entry(parts[q as usize]).or_default() += 1;
            }
        }
        let main = *ground_parts
            .iter()
            .max_by_key(|(_, c)| **c)
            .expect("ground")
            .0;
        let (mut open, mut closed, mut cramped) = (0, Vec::new(), Vec::new());
        for t in facts.get("things").map(Json::arr).unwrap_or(&[]) {
            let (Some(id), Some(rooms)) = (t.get("id").and_then(Json::str), t.get("rooms")) else {
                continue;
            };
            let name = t.get("name").and_then(Json::str).unwrap_or("");
            for r in rooms.arr() {
                let rid = r.get("id").and_then(Json::str).unwrap_or("");
                let level = int(r, "floor");
                let Some(&floor) = im.nodes.get(&format!("{id}/floor-{level}")) else {
                    continue;
                };
                let pose = r.get("pose").map(Json::arr).unwrap_or(&[]);
                let at = |k: usize| pose.get(k).and_then(Json::int).unwrap_or(0);
                let (o, y, yaw) = ([at(0) as f64, at(2) as f64], at(1), at(3));
                // The room's outline in the floor's (the building's) frame, mm.
                let poly: Vec<[f64; 2]> = (r.get("polygon").map(Json::arr).unwrap_or(&[]).iter())
                    .map(|p| {
                        let v = p.arr();
                        let q = turn(
                            [
                                v[0].int().unwrap_or(0) as f64,
                                v[1].int().unwrap_or(0) as f64,
                            ],
                            yaw,
                        );
                        [q[0] + o[0], q[1] + o[1]]
                    })
                    .collect();
                if poly.len() < 3 {
                    continue;
                }
                let lo = poly
                    .iter()
                    .fold([f64::MAX; 2], |m, p| [m[0].min(p[0]), m[1].min(p[1])]);
                let hi = poly
                    .iter()
                    .fold([f64::MIN; 2], |m, p| [m[0].max(p[0]), m[1].max(p[1])]);
                let (mut stand, mut reached) = (0u32, 0u32);
                let mut x = (lo[0] / 100.0).ceil() * 100.0;
                while x <= hi[0] {
                    let mut z = (lo[1] / 100.0).ceil() * 100.0;
                    while z <= hi[1] {
                        if inside(&poly, [x, z])
                            && let Some(s) = map
                                .spot(floor, Vec3::new(x as i64 * 1000, y * 1000, z as i64 * 1000))
                        {
                            stand += 1;
                            reached += u32::from(parts[s.piece as usize] == main);
                        }
                        z += 100.0;
                    }
                    x += 100.0;
                }
                let line = format!(
                    "{name} {id}/{rid} floor {level}: {reached} of {stand} standing points reached"
                );
                if stand == 0 {
                    cramped.push(line);
                } else if reached == 0 {
                    closed.push(line);
                } else {
                    open += 1;
                }
            }
        }
        let s = size.name();
        eprintln!(
            "{s} rooms: {open} open, {} closed, {} with no standing room",
            closed.len(),
            cramped.len()
        );
        for c in &closed {
            eprintln!("{s} closed {c}");
        }
        for c in &cramped {
            eprintln!("{s} no-standing-room {c}");
        }
        // Today's walking body and a smaller one walk into every room (5 Dec: 867 of 867). The larger classes are
        // reported, not held: #6250 found every preset body measured into them.
        if matches!(size, Size::Small | Size::Standard) {
            assert!(
                closed.is_empty() && cramped.is_empty(),
                "{s}: a room no body walks into"
            );
        }
    }
}
