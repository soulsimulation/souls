//! A Soul always stands on top (#5916): every thing placed on the open ground, from the library or a god's kit, gets
//! its walk box from its own entry (`replica::kinds::defined::solids_of`), and the ground reads every box by one rule.
//! A low box (its top above 10 mm and within a step of the ground) wide enough for a body's footprint is stood on; a
//! narrower one is walked round; a higher one blocks. No body's feet are ever below what it stands on
//! (`walk.body-sunk`, [`Town::sunk`]): the sweep stands bodies on and about every library kind and each kit shape, walks
//! them across the low ones, and finds none. `cargo test -p sim --test walkable_tops -- --nocapture` prints the counts.

mod common;

use common::{arrived, id, walk};
use replica::encode::Value;
use replica::ids::Id;
use replica::kinds::defined::solids_of;
use replica::pose::{Frame, Quat, Vec3};
use replica::rules::json::{Value as Json, parse};
use sim::host::Runner;
use sim::mover::Body;
use sim::walk::town::Town;
use std::path::Path;

const SPEED: i64 = 1_400_000; // µm a second
const TICK: i64 = 50_000; // µs

/// A thing to place: its name, its entry, and where its middle stands, mm.
struct Placed {
    name: String,
    entry: Json,
    at: [i64; 2],
}

/// A box's rows as the facts file writes them.
fn rows(v: &Value) -> String {
    let n = |x: &Value| match x {
        Value::Uint(u) => u.to_string(),
        Value::Nint(n) => format!("-{}", n + 1),
        other => panic!("a solid's number: {other:?}"),
    };
    let Value::Array(rs) = v else {
        panic!("solids rows")
    };
    let rs: Vec<String> = rs
        .iter()
        .map(|r| {
            let Value::Array(ns) = r else { panic!("a row") };
            format!("[{}]", ns.iter().map(n).collect::<Vec<_>>().join(", "))
        })
        .collect();
    format!("[{}]", rs.join(", "))
}

/// The open ground over `[x0, z0, x1, z1]` mm with each of `things` standing on it, as its entry gives its boxes.
fn yard(things: &[Placed], area: [i64; 4]) -> (Town, Id, Vec<Id>) {
    let mut ts = Vec::new();
    let mut solids = 0;
    for (k, p) in things.iter().enumerate() {
        let s = solids_of(&p.entry);
        let extra = match &s {
            Some(v) => {
                if let Value::Array(r) = v {
                    solids += r.len();
                }
                format!(r#", "solids": {}"#, rows(v))
            }
            None => String::new(),
        };
        let [x, z] = p.at;
        ts.push(format!(
            r#"{{"id": "e_{k}", "def": "core-thing@1", "ref": "core-thing@1", "parent": null, "pose": [{x}, 0, {z}, 0],
                "world": [{x}, 0, {z}, 0], "scale_ppm": 1000000, "name": "{}"{extra}}}"#,
            p.name
        ));
    }
    let [x0, z0, x1, z1] = area;
    // Flat terrain at 0 under the whole area, in 64 m tiles of 2 by 2 cells: a world's ground always has terrain, and
    // a low box's top is carried by it.
    let tile = |v: i64| v.div_euclid(64_000);
    let mut tiles = Vec::new();
    for tz in tile(z0)..=tile(z1) {
        for tx in tile(x0)..=tile(x1) {
            tiles.push(format!(
                r#"{{"tx": {tx}, "tz": {tz}, "heights": "{}", "classes": "AAAAAA=="}}"#,
                "A".repeat(48)
            ));
        }
    }
    let text = format!(
        r#"{{"format": "souls/import-eden/1",
  "kinds": [{{"ref": "core-thing@1", "hash": "cc", "name": "core:thing", "form": "point"}}],
  "things": [{}],
  "doors": [],
  "places": [{{"id": "p_yard", "name": "yard", "kind": "zone", "of": "area",
              "polygon": [[{x0}, {z0}], [{x1}, {z0}], [{x1}, {z1}], [{x0}, {z1}]]}}],
  "ground": {{"tileM": 64, "tiles": [{}]}},
  "bake":{{"things": {}, "doors": 0, "rooms": 0, "floors": 0, "floor surfaces": 0, "solids": {solids}, "slots": 0,
           "windows": 0, "doorways": 0}},
  "byRef": {{"core-thing@1": {}}}
}}"#,
        ts.join(",\n"),
        tiles.join(", "),
        things.len(),
        things.len()
    );
    let im = import_eden::load(&text).expect("the yard loads");
    let ids = (0..things.len())
        .map(|k| im.nodes[&format!("e_{k}")])
        .collect();
    let (t, nodes) = common::town_of(im, b"souls/walkable-tops-test/1");
    (t, nodes["ground"], ids)
}

/// Width, height and depth, mm, from an entry's `geometry.bounds_mm`.
fn bounds(entry: &Json) -> Option<[i64; 3]> {
    let b: Vec<i64> = entry
        .get("geometry")?
        .get("bounds_mm")?
        .arr()?
        .iter()
        .map(|v| match v {
            Json::Int(n) => i64::try_from(*n).ok(),
            _ => None,
        })
        .collect::<Option<_>>()?;
    <[i64; 3]>::try_from(b).ok()
}

/// A body placed on the open ground at (x, z) mm, if the ground there holds one.
fn stood(t: &Town, ground: Id, who: Id, x: i64, z: i64) -> Option<Body> {
    t.surfaces[&ground]
        .place(
            who,
            Frame {
                node: ground,
                slot: None,
            },
            Vec3::new(x * 1000, 0, z * 1000),
            Quat::IDENTITY,
        )
        .ok()
}

/// What the sweep found of a thing at its sample spots: bodies stood on its top, kept off it, and stood at the ground.
#[derive(Default, Debug)]
struct Seen {
    on_top: usize,
    kept_off: usize,
    at_ground: usize,
}

/// Bodies stood at the middle of each of `things` (placed in `t`), at four spots between its middle and its corners,
/// and just beyond each of its sides: none sunk. Returns what each spot found.
fn sweep(t: &Town, ground: Id, things: &[Placed]) -> Seen {
    let mut seen = Seen::default();
    for p in things {
        let [w, _, d] = bounds(&p.entry).unwrap_or([0, 0, 0]);
        let (hw, hd) = (w / 2, d / 2);
        let spots = [
            (0, 0),
            (-hw / 2, -hd / 2),
            (hw / 2, -hd / 2),
            (-hw / 2, hd / 2),
            (hw / 2, hd / 2),
            (-hw - 400, 0),
            (hw + 400, 0),
            (0, -hd - 400),
            (0, hd + 400),
        ];
        for (dx, dz) in spots {
            let Some(b) = stood(t, ground, id(1), p.at[0] + dx, p.at[1] + dz) else {
                seen.kept_off += 1;
                continue;
            };
            assert_eq!(
                t.sunk(&b),
                None,
                "{} at ({dx}, {dz}) mm from its middle: a body stands {} µm up, below what it stands on",
                p.name,
                b.pose.position.y
            );
            if b.pose.position.y > 0 {
                seen.on_top += 1;
            } else {
                seen.at_ground += 1;
            }
        }
    }
    seen
}

/// A body walked from 2 m west of `p` to 2 m east of it, through its middle's line: never sunk on the way. Returns
/// the heights its feet were at, µm, each once in order, or `None` when there is no way across (it walks round).
fn across(t: &mut Town, ground: Id, p: &Placed) -> Option<Vec<i64>> {
    let [w, _, _] = bounds(&p.entry).unwrap_or([0, 0, 0]);
    let from = stood(t, ground, id(2), p.at[0] - w / 2 - 2_000, p.at[1])?;
    let mut c = Runner::new(TICK);
    let to = Vec3::new((p.at[0] + w / 2 + 2_000) * 1000, 0, p.at[1] * 1000);
    walk(&mut c, t, from, SPEED, ground, to).ok()?;
    let mut ys = Vec::new();
    for _ in 0..4_000 {
        if c.runs.is_empty() {
            break;
        }
        c.tick(t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        let b = c.controller.body(id(2)).unwrap();
        assert_eq!(
            t.sunk(b),
            None,
            "{}: a body walking across stands {} µm up at ({}, {}) µm, below what it stands on",
            p.name,
            b.pose.position.y,
            b.pose.position.x,
            b.pose.position.z
        );
        if ys.last() != Some(&b.pose.position.y) {
            ys.push(b.pose.position.y);
        }
    }
    assert!(
        arrived(&c, id(2)).is_some(),
        "{}: the walk across arrives",
        p.name
    );
    Some(ys)
}

/// A kit shape as a god defines it (`v2/client/src/creator/kit.mjs`): its bounds and its parts.
fn kit(name: &str, bounds: [i64; 3], parts: &str) -> Json {
    let [w, h, d] = bounds;
    parse(&format!(
        r#"{{"format": "souls-entry/1", "kind": "kit:{name}", "owner": "thing",
            "geometry": {{"bounds_mm": [{w}, {h}, {d}], "parts": [{parts}]}}, "text": {{"name": "{name}"}}}}"#
    ))
    .unwrap()
}

fn kit_box(name: &str, [w, h, d]: [i64; 3]) -> Json {
    kit(
        name,
        [w, h, d],
        &format!(
            r#"{{"kind": "box", "at": [0, {}, 0], "size": [{w}, {h}, {d}]}}"#,
            h / 2
        ),
    )
}

/// The kit's shapes, each with its own spot along a row 8 m apart.
fn kit_things() -> Vec<Placed> {
    let cases = [
        ("bucket_box", kit_box("bucket_box", [300, 200, 300])),
        ("low_wide_box", kit_box("low_wide_box", [2_000, 150, 2_000])),
        ("step_box", kit_box("step_box", [1_500, 220, 1_500])),
        ("sheet", kit_box("sheet", [2_000, 5, 2_000])),
        ("plank", kit_box("plank", [50, 200, 3_000])),
        ("beam", kit_box("beam", [51, 102, 2_743])),
        ("tall_box", kit_box("tall_box", [1_000, 1_000, 1_000])),
        (
            "low_drum",
            kit(
                "low_drum",
                [1_600, 180, 1_600],
                r#"{"kind": "cyl", "at": [0, 0, 0], "r": 800, "h": 180}"#,
            ),
        ),
    ];
    cases
        .into_iter()
        .enumerate()
        .map(|(k, (name, entry))| Placed {
            name: name.to_owned(),
            entry,
            at: [k as i64 * 8_000 - 24_000, 0],
        })
        .collect()
}

/// #5916, the owner's guard: a bucket-sized box is walked round and no body is sunk; a low wide box is stood on.
/// Every kit shape is swept and walked across.
#[test]
fn kit_shapes_are_stood_on_when_wide_walked_round_when_narrow_and_never_sunk_into() {
    let things = kit_things();
    let (mut t, ground, _) = yard(&things, [-40_000, -20_000, 40_000, 20_000]);
    let seen = sweep(&t, ground, &things);
    println!("kit: {seen:?}");
    let by = |n: &str| things.iter().find(|p| p.name == n).unwrap();
    // The bucket-sized box: no body on or in it, and a walk across goes round it at the ground.
    let bucket = by("bucket_box");
    assert!(
        stood(&t, ground, id(1), bucket.at[0], bucket.at[1]).is_none(),
        "nobody stands in the bucket-sized box"
    );
    let ys = across(&mut t, ground, bucket).expect("a way round the bucket-sized box");
    assert_eq!(ys, vec![0], "walked round at the ground");
    // The low wide box: stood on, at its top, and walked over.
    let low = by("low_wide_box");
    let on =
        stood(&t, ground, id(1), low.at[0], low.at[1]).expect("a body stands on the low wide box");
    assert_eq!(on.pose.position.y, 150_000, "on its top");
    let ys = across(&mut t, ground, low).expect("a way across the low wide box");
    assert!(ys.contains(&150_000), "walked over its top: {ys:?}");
    // A box a step high is stood on; a 5 mm sheet is walked as the ground; a plank on edge is walked round; a beam
    // lying on the ground, no higher than a stride, is stepped over at the ground; a low drum's bounds are stood on; a
    // tall box blocks.
    let step = by("step_box");
    assert_eq!(
        stood(&t, ground, id(1), step.at[0], step.at[1]).map(|b| b.pose.position.y),
        Some(220_000)
    );
    let sheet = by("sheet");
    assert_eq!(
        stood(&t, ground, id(1), sheet.at[0], sheet.at[1]).map(|b| b.pose.position.y),
        Some(0)
    );
    let plank = by("plank");
    assert!(
        stood(&t, ground, id(1), plank.at[0], plank.at[1]).is_none(),
        "nobody stands on a plank on edge"
    );
    let beam = by("beam");
    assert_eq!(
        stood(&t, ground, id(1), beam.at[0], beam.at[1]).map(|b| b.pose.position.y),
        Some(0),
        "a beam lying on the ground is stepped over"
    );
    let ys = across(&mut t, ground, beam).expect("a way across the beam");
    assert_eq!(ys, vec![0], "stepped over at the ground");
    let drum = by("low_drum");
    assert_eq!(
        stood(&t, ground, id(1), drum.at[0], drum.at[1]).map(|b| b.pose.position.y),
        Some(180_000)
    );
    let tall = by("tall_box");
    assert!(
        stood(&t, ground, id(1), tall.at[0], tall.at[1]).is_none(),
        "nobody stands in a tall box"
    );
    for p in &things {
        across(&mut t, ground, p);
    }
}

/// #5916: god edits about a standing Soul. A body stands where a low wide box is then placed under it, beside it, and
/// where a bucket-sized box is placed under it: found again on the ground each edit leaves, it is on the wide box's
/// top, at the ground beside one, and off the ground in the bucket-sized one (the never-stuck ladder walks it out),
/// and never sunk.
#[test]
fn god_edits_about_a_standing_soul_never_leave_it_sunk() {
    let (empty, ground, _) = yard(&[], [-20_000, -20_000, 20_000, 20_000]);
    let me = stood(&empty, ground, id(1), 0, 0).expect("a body stands on the empty yard");
    assert_eq!(me.pose.position.y, 0);
    let edits = [
        (
            "a low wide box under it",
            kit_box("low_wide_box", [2_000, 150, 2_000]),
            [0, 0],
            Some(150_000),
        ),
        (
            "a low wide box beside it",
            kit_box("low_wide_box", [2_000, 150, 2_000]),
            [1_500, 0],
            Some(0),
        ),
        (
            "a tall box beside it",
            kit_box("tall_box", [1_000, 1_000, 1_000]),
            [1_000, 0],
            Some(0),
        ),
        (
            "a bucket-sized box under it",
            kit_box("bucket_box", [300, 200, 300]),
            [0, 0],
            None,
        ),
    ];
    for (what, entry, at, y) in edits {
        let p = Placed {
            name: what.to_owned(),
            entry,
            at,
        };
        let (t, _, _) = yard(&[p], [-20_000, -20_000, 20_000, 20_000]);
        let again = t.relocate(&me).ok();
        assert_eq!(
            again.map(|b| b.pose.position.y),
            y,
            "after {what}, found again at"
        );
        if let Some(b) = again {
            assert_eq!(t.sunk(&b), None, "after {what}, not sunk");
        }
        // Where it stood before the edit, not found again: below the wide box's top, which the invariant names.
        let below = t.sunk(&me);
        assert_eq!(
            below.is_some(),
            y.is_some_and(|y| y > 0),
            "after {what}, the old pose is sunk: {below:?}"
        );
    }
}

/// #5916: the sweep over every library kind a thing can be (`content/kinds/*/*.json`, owner `thing`), each placed on
/// the open ground with the box its entry gives: bodies stood on and about each are never sunk, and a walk across each
/// low one never is either. Kinds that declare ways (floors, stairs, ladders) are walked by them (#5906's tests).
#[test]
fn every_library_kind_is_stood_on_or_walked_round_and_never_sunk_into() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let mut entries: Vec<(String, Json)> = Vec::new();
    for family in std::fs::read_dir(&dir).unwrap() {
        let family = family.unwrap().path();
        if !family.is_dir() {
            continue;
        }
        for f in std::fs::read_dir(&family).unwrap() {
            let f = f.unwrap().path();
            if f.extension().and_then(|e| e.to_str()) != Some("json") {
                continue;
            }
            let e = parse(&std::fs::read_to_string(&f).unwrap()).unwrap();
            let g = e.get("geometry");
            let ways = ["floors", "stairs", "ladders"]
                .iter()
                .any(|k| g.and_then(|g| g.get(k)).is_some());
            if e.get("owner").and_then(Json::str) != Some("thing") || ways || bounds(&e).is_none() {
                continue;
            }
            let name = f.strip_prefix(&dir).unwrap().display().to_string();
            entries.push((name, e));
        }
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    assert!(
        entries.len() > 300,
        "the library's kinds: {}",
        entries.len()
    );
    let (mut total, mut low) = (Seen::default(), 0);
    // In yards of twenty, each kind in its own cell along a row, its widest side and 8 m apart.
    for batch in entries.chunks(20) {
        let mut x = 0;
        let mut things = Vec::new();
        for (name, e) in batch {
            let [w, _, d] = bounds(e).unwrap();
            let cell = w.max(d).min(60_000) + 8_000;
            things.push(Placed {
                name: name.clone(),
                entry: e.clone(),
                at: [x + cell / 2, 0],
            });
            x += cell;
        }
        let half = things
            .iter()
            .map(|p| bounds(&p.entry).unwrap()[2])
            .max()
            .unwrap_or(0)
            .min(60_000)
            / 2
            + 6_000;
        let (mut t, ground, _) = yard(&things, [-4_000, -half, x + 4_000, half]);
        let s = sweep(&t, ground, &things);
        total.on_top += s.on_top;
        total.kept_off += s.kept_off;
        total.at_ground += s.at_ground;
        for p in &things {
            let top = solids_of(&p.entry).map(|v| rows(&v));
            let [_, h, _] = bounds(&p.entry).unwrap();
            if top.is_some() && h <= 220 {
                low += 1;
                across(&mut t, ground, p);
            }
        }
    }
    println!(
        "{} kinds swept, {low} low walked across: {total:?}",
        entries.len()
    );
}
