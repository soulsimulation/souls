//! A Soul always stands on top (#5916): every thing placed on the open ground, from the library or a god's kit, gets
//! its walk box from its own entry (`replica::kinds::defined::solids_of`), and the ground reads every box by one rule.
//! A low box (its top above 10 mm and within a step of the ground all over it: on a slope, at its downhill side) wide
//! enough for a body's footprint, of a thing that can't be carried, is stood on; a narrower one or a load is walked
//! round, or stepped over when no higher than a stride (110 mm); a higher one blocks. No body's feet are ever below
//! what it stands on (`walk.body-sunk`, [`Town::sunk`]): the sweep stands bodies on and about every library kind and each kit shape, walks
//! them across the low ones, and finds none. `cargo test -p sim --test walkable_tops -- --nocapture` prints the counts.

mod common;

use common::{arrived, id, walk};
use replica::encode::Value;
use replica::ids::Id;
use replica::kinds::defined::{carried_kind, solids_of};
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
    yard_on(things, area, 0, Entries::AtImport)
}

/// A load's entry (#5916): a kind with a grip point, so it can be carried (`carried_kind`). Whether a thing of it is
/// carried is read from this entry at each cut (#5983, `replica::kinds::defined::carried_of`), never stored on it.
const LOAD: &str = r#"{"format": "souls-entry/1", "kind": "eden:load", "owner": "thing",
    "points": {"grip": {"role": "grip", "at_mm": [0, 0, 0]}}}"#;

/// When the yard's world reads its entries (#5983): at its import, as a seeded world does; after it, as worldd's start
/// gives a stored world's tree the entries of its folder; or never.
#[derive(Clone, Copy, PartialEq)]
enum Entries {
    AtImport,
    AfterImport,
    Never,
}

/// Standard base64, as the facts file writes a tile's heights.
fn base64(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = c
            .iter()
            .enumerate()
            .fold(0u32, |n, (k, &v)| n | u32::from(v) << (16 - 8 * k));
        for k in 0..4 {
            out.push(if k <= c.len() {
                A[(n >> (18 - 6 * k) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

/// [`yard`] on terrain rising `slope` mm a metre eastward (0 at x = 0), each thing standing at the terrain under its
/// middle. A thing whose entry can be carried is a thing of [`LOAD`]'s kind.
fn yard_on(things: &[Placed], area: [i64; 4], slope: i64, given: Entries) -> (Town, Id, Vec<Id>) {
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
        let y = x * slope / 1000;
        let def = if carried_kind(&p.entry) {
            "core-load@1"
        } else {
            "core-thing@1"
        };
        ts.push(format!(
            r#"{{"id": "e_{k}", "def": "{def}", "ref": "{def}", "parent": null, "pose": [{x}, {y}, {z}, 0],
                "world": [{x}, {y}, {z}, 0], "scale_ppm": 1000000, "name": "{}"{extra}}}"#,
            p.name
        ));
    }
    let [x0, z0, x1, z1] = area;
    // Terrain under the whole area, in 64 m tiles of 2 by 2 cells, each height a row of x for each z: a world's ground
    // always has terrain, and a low box's top is carried by it.
    let tile = |v: i64| v.div_euclid(64_000);
    let mut tiles = Vec::new();
    for tz in tile(z0)..=tile(z1) {
        for tx in tile(x0)..=tile(x1) {
            let heights: Vec<u8> = (0..9)
                .flat_map(|k| {
                    (((tx * 64_000 + k % 3 * 32_000) * slope / 1000) as i32).to_le_bytes()
                })
                .collect();
            tiles.push(format!(
                r#"{{"tx": {tx}, "tz": {tz}, "heights": "{}", "classes": "AAAAAA=="}}"#,
                base64(&heights)
            ));
        }
    }
    let loads = things.iter().filter(|p| carried_kind(&p.entry)).count();
    let text = format!(
        r#"{{"format": "souls/import-eden/1",
  "kinds": [{{"ref": "core-thing@1", "hash": "cc", "name": "core:thing", "form": "point"}},
            {{"ref": "core-load@1", "hash": "cd", "name": "core:load", "form": "point"}}],
  "things": [{}],
  "doors": [],
  "places": [{{"id": "p_yard", "name": "yard", "kind": "zone", "of": "area",
              "polygon": [[{x0}, {z0}], [{x1}, {z0}], [{x1}, {z1}], [{x0}, {z1}]]}}],
  "ground": {{"tileM": 64, "tiles": [{}]}},
  "bake":{{"things": {}, "doors": 0, "rooms": 0, "floors": 0, "floor surfaces": 0, "solids": {solids}, "slots": 0,
           "windows": 0, "doorways": 0}},
  "byRef": {{"core-thing@1": {}, "core-load@1": {loads}}}
}}"#,
        ts.join(",\n"),
        tiles.join(", "),
        things.len(),
        things.len() - loads
    );
    let entries: Vec<(String, String)> = match given {
        Entries::AtImport => vec![("load".into(), LOAD.into())],
        Entries::AfterImport | Entries::Never => Vec::new(),
    };
    let mut im = import_eden::load_with(&text, &entries).expect("the yard loads");
    if given == Entries::AfterImport {
        let load = parse(LOAD).unwrap();
        im.tree
            .set_carried_kinds(replica::kinds::defined::carried_kinds([&load]));
    }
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

/// A kit shape as a god defines it (soul's `src/creator/kit.mjs`): its bounds and its parts.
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

/// #5916, the stride: five beams lying on the ground 300 mm apart (a rack's parts laid out) are stepped over one
/// after another at the ground, and a narrow box a stride high (110 mm) is stepped over where one a millimetre higher
/// is walked round.
#[test]
fn beams_laid_out_side_by_side_are_stepped_over_and_a_stride_is_110_mm() {
    let beams: Vec<Placed> = (0..5)
        .map(|k| Placed {
            name: format!("beam {k}"),
            entry: kit_box("beam", [51, 102, 2_743]),
            at: [k * 300 - 600, 0],
        })
        .collect();
    let (mut t, ground, _) = yard(&beams, [-20_000, -20_000, 20_000, 20_000]);
    println!("beams: {:?}", sweep(&t, ground, &beams));
    for x in [-600, -450, 0, 150, 600] {
        assert_eq!(
            stood(&t, ground, id(1), x, 0).map(|b| b.pose.position.y),
            Some(0),
            "at the ground among the beams, x = {x} mm"
        );
    }
    let row = Placed {
        name: "the row of beams".into(),
        entry: kit_box("row", [1_251, 102, 2_743]),
        at: [0, 0],
    };
    assert_eq!(
        across(&mut t, ground, &row),
        Some(vec![0]),
        "stepped over, all five, at the ground"
    );
    let post = |name: &str, h: i64, x: i64| Placed {
        name: name.into(),
        entry: kit(
            name,
            [300, h, 300],
            &format!(r#"{{"kind": "cyl", "at": [0, 0, 0], "r": 150, "h": {h}}}"#),
        ),
        at: [x, 0],
    };
    let things = [post("stride", 110, -4_000), post("over_stride", 111, 4_000)];
    let (mut t, ground, _) = yard(&things, [-20_000, -20_000, 20_000, 20_000]);
    println!("stride: {:?}", sweep(&t, ground, &things));
    assert_eq!(
        stood(&t, ground, id(1), -4_000, 0).map(|b| b.pose.position.y),
        Some(0),
        "110 mm is stepped over"
    );
    assert!(
        stood(&t, ground, id(1), 4_000, 0).is_none(),
        "111 mm is walked round"
    );
    for p in &things {
        assert_eq!(
            across(&mut t, ground, p),
            Some(vec![0]),
            "{}: at the ground",
            p.name
        );
    }
}

/// #5916, slopes: on terrain rising 100 mm a metre, a box is stood on only where it is low all over. A wide box
/// 150 mm over the ground at its middle stands 250 mm over it at its downhill side: no top, it is cut, and no body
/// stands in it. One 100 mm over at its middle (200 mm at its downhill side) is stood on, its downhill side too. No
/// body about either is sunk, measured against the top however high over the terrain it stands.
#[test]
fn on_a_slope_a_box_is_stood_on_only_where_it_is_low_all_over() {
    let things = [
        Placed {
            name: "steep_box".into(),
            entry: kit_box("steep_box", [2_000, 150, 2_000]),
            at: [-4_000, 0],
        },
        Placed {
            name: "low_all_over".into(),
            entry: kit_box("low_all_over", [2_000, 100, 2_000]),
            at: [4_000, 0],
        },
    ];
    let (mut t, ground, _) = yard_on(
        &things,
        [-20_000, -20_000, 20_000, 20_000],
        100,
        Entries::AtImport,
    );
    println!("slope: {:?}", sweep(&t, ground, &things));
    for (dx, dz) in [(0, 0), (-900, 0), (-900, 900), (900, 0)] {
        assert!(
            stood(&t, ground, id(1), -4_000 + dx, dz).is_none(),
            "nobody stands in the box 250 mm over its downhill side, at ({dx}, {dz}) mm from its middle"
        );
    }
    for x in [4_000, 3_100, 4_900] {
        assert_eq!(
            stood(&t, ground, id(1), x, 0).map(|b| b.pose.position.y),
            Some(500_000),
            "on the low box's top at x = {x} mm"
        );
    }
    for p in &things {
        assert!(across(&mut t, ground, p).is_some(), "{}: a way", p.name);
    }
}

/// A kit box that can be carried: it has a grip point ([`carried_kind`]). It lists its own low box
/// (`geometry.solids_mm`, as a rack's beams and decks do): a load lower than a step gets none from its bounds.
fn load_box(name: &str, [w, h, d]: [i64; 3]) -> Json {
    parse(&format!(
        r#"{{"format": "souls-entry/1", "kind": "kit:{name}", "owner": "thing",
            "geometry": {{"bounds_mm": [{w}, {h}, {d}],
                          "solids_mm": [[0, 0, {}, {}, 0, 0, {h}]],
                          "parts": [{{"kind": "box", "at": [0, {}, 0], "size": [{w}, {h}, {d}]}}]}},
            "points": {{"grip": {{"role": "grip", "at_mm": [0, {h}, 0]}}}}, "text": {{"name": "{name}"}}}}"#,
        w / 2,
        d / 2,
        h / 2
    ))
    .unwrap()
}

/// #5916, loads, the sim's half of a carry (worldd's resting geometry gives a load set down its box): a thing whose
/// kind can be carried is never a top. A wide load 100 mm high set down under a
/// standing body, or beside it, leaves it at the ground and not sunk, where a fixed box the same size is stood on and
/// sinks the old pose; a higher load set down under it is walked round, and still sinks nobody. Lifted (no box), it
/// leaves the body at the ground.
#[test]
fn a_load_set_down_or_lifted_about_a_standing_soul_never_leaves_it_sunk() {
    let area = [-20_000, -20_000, 20_000, 20_000];
    let (empty, ground, _) = yard(&[], area);
    let me = stood(&empty, ground, id(1), 0, 0).expect("a body stands on the empty yard");
    let edits = [
        (
            "a wide load under it",
            load_box("sheets", [1_200, 100, 2_400]),
            [0, 0],
            Some(0),
            false,
        ),
        (
            "a wide load beside it",
            load_box("sheets", [1_200, 100, 2_400]),
            [700, 0],
            Some(0),
            false,
        ),
        (
            "a higher load under it",
            load_box("crate", [1_200, 200, 1_200]),
            [0, 0],
            None,
            false,
        ),
        (
            "a fixed box under it",
            kit_box("sheets", [1_200, 100, 2_400]),
            [0, 0],
            Some(100_000),
            true,
        ),
    ];
    for (what, entry, at, y, sinks) in edits {
        let p = Placed {
            name: what.to_owned(),
            entry,
            at,
        };
        let (mut t, g, _) = yard(std::slice::from_ref(&p), area);
        println!("{what}: {:?}", sweep(&t, g, std::slice::from_ref(&p)));
        let again = t.relocate(&me).ok();
        assert_eq!(
            again.map(|b| b.pose.position.y),
            y,
            "after {what}, found again at"
        );
        if let Some(b) = again {
            assert_eq!(t.sunk(&b), None, "after {what}, not sunk");
        }
        assert_eq!(
            t.sunk(&me).is_some(),
            sinks,
            "after {what}, the old pose sunk: {:?}",
            t.sunk(&me)
        );
        if y == Some(0) {
            assert_eq!(
                across(&mut t, g, &p),
                Some(vec![0]),
                "{what}: stepped over at the ground"
            );
        }
    }
    // Lifted: the load is carried, and a carried thing gives no box.
    assert_eq!(empty.relocate(&me).ok().map(|b| b.pose.position.y), Some(0));
    assert_eq!(empty.sunk(&me), None);
}

/// #5983, a stored world: the load's box is in the tree with nothing on the thing to say it can be carried, as in a
/// world stored before #5916. Given its entries after the import, as worldd's start gives a stored world's tree the
/// entries of its folder, the load is never a top, as at an import with them. Without them it is read as a fixed box
/// (stood on, the old pose sunk): the decision is the entry's, not the thing's.
#[test]
fn a_stored_worlds_load_is_read_from_its_entries_at_each_cut() {
    let area = [-20_000, -20_000, 20_000, 20_000];
    let (empty, _, _) = yard(&[], area);
    let me = stood(&empty, empty.ground, id(1), 0, 0).expect("a body stands on the empty yard");
    let load = Placed {
        name: "a wide load under it".into(),
        entry: load_box("sheets", [1_200, 100, 2_400]),
        at: [0, 0],
    };
    for (given, y) in [
        (Entries::AtImport, Some(0)),
        (Entries::AfterImport, Some(0)),
        (Entries::Never, Some(100_000)),
    ] {
        let (t, g, _) = yard_on(std::slice::from_ref(&load), area, 0, given);
        let again = t.relocate(&me).ok().map(|b| b.pose.position.y);
        assert_eq!(
            again,
            y,
            "found again at, entries given {}",
            match given {
                Entries::AtImport => "at the import",
                Entries::AfterImport => "after it",
                Entries::Never => "never",
            }
        );
        assert_eq!(t.sunk(&me).is_some(), y != Some(0), "the old pose sunk");
        println!(
            "stored, {}: {:?}",
            y == Some(0),
            sweep(&t, g, std::slice::from_ref(&load))
        );
    }
}

/// One `entry` placed at the yard's middle, then turned by `turn` and raised `lift` µm: the town, its ground and the
/// thing.
fn posed(label: &str, entry: Json, turn: Quat, lift: i64) -> (Town, Id, Id) {
    use replica::effects::{
        Actor, Body as EffectBody, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest,
    };
    use replica::pose::Pose;
    use replica::world_model::Audience;
    let p = Placed {
        name: label.into(),
        entry,
        at: [0, 0],
    };
    let (t, ground, ids) = yard(&[p], [-8000, -8000, 8000, 8000]);
    let mut tree = t.tree.frozen();
    let n = tree.node(tree.handle(ids[0]).unwrap()).unwrap();
    let old = n.place().unwrap();
    let frame = Frame {
        node: n.parent().unwrap(),
        slot: n.slot(),
    };
    let part = Part::of_effects(
        t.doors.header.hash().to_bytes(),
        vec![Effect {
            envelope: Envelope {
                sequence: tree.next(),
                at: 1,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: ids[0],
            },
            body: EffectBody::Changes(vec![ChangeRec {
                change: Change::Reparent {
                    node: ids[0],
                    from: frame,
                    pose: Pose {
                        frame,
                        position: Vec3::new(0, lift, 0),
                        orientation: turn,
                        support: old.support,
                    },
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        }],
    )
    .unwrap();
    tree.apply(&t.doors.header, &part).unwrap();
    (Town::new(tree, ground, t.doors).unwrap(), ground, ids[0])
}

#[test]
fn posed_low_boxes_keep_collision_and_only_actual_horizontal_walking_tops() {
    let roll = |angle| {
        let [w, _, y, _] = Quat::from_yaw_mdeg(angle).unwrap().parts();
        Quat::new(w, 0, 0, y).unwrap()
    };
    for (label, entry, turn, lift, expected) in [
        (
            "oblique",
            kit_box("fixed", [2000, 150, 2000]),
            roll(2000),
            0,
            None,
        ),
        (
            "level",
            kit_box("fixed", [2000, 150, 2000]),
            Quat::IDENTITY,
            0,
            Some(150_000),
        ),
        (
            "carryable",
            load_box("load", [2000, 200, 2000]),
            Quat::IDENTITY,
            0,
            None,
        ),
        (
            "quarter",
            kit_box("fixed", [150, 2000, 2000]),
            roll(90_000),
            75_000,
            Some(150_000),
        ),
    ] {
        let (town, ground, thing) = posed(label, entry, turn, lift);
        let scene = sim::ground::scene::Scene::of(&town.tree, ground).unwrap();
        assert_eq!(scene.solids.len(), 1, "{label}: collision row retained");
        let projected = replica::kinds::solid::now(
            town.tree
                .node(town.tree.handle(thing).unwrap())
                .unwrap()
                .fields(),
            Vec3::new(0, lift, 0),
            turn,
        )
        .unwrap();
        assert_eq!(
            scene.solids[0].ring, projected[0].ring,
            "{label}: exact collision ring"
        );
        assert_eq!(
            (scene.solids[0].y0, scene.solids[0].y1),
            (projected[0].y0, projected[0].y1),
            "{label}: exact collision band"
        );
        assert_eq!(
            scene.tops.first().map(|s| s.y),
            expected,
            "{label}: only real admitted faces"
        );
        let x = if label == "quarter" { -1000 } else { 0 };
        assert_eq!(
            stood(&town, ground, id(3), x, 0).map(|b| b.pose.position.y),
            expected,
            "{label}: cut and standing height agree"
        );
    }
}

/// #6493: a low, wide, fixed box turned to any yaw, or tilted by less than 1/1024, is stood on at its top: its top
/// is its collision box's own ring, so the walk cut and the terrain's tops agree whatever the rounding. At 15°, 37°
/// and 45° most box sizes round a corner added from two turned half-axes 1 µm off one turned whole.
#[test]
fn a_low_box_turned_to_any_yaw_or_barely_tilted_is_stood_on() {
    let tiny = {
        let [w, _, y, _] = Quat::from_yaw_mdeg(1).unwrap().parts();
        Quat::new(w, 0, 0, y).unwrap()
    };
    let mut turns: Vec<(String, Quat)> = [15_000, 37_000, 45_000, 123_456]
        .map(|y| (format!("yaw {y}"), Quat::from_yaw_mdeg(y).unwrap()))
        .to_vec();
    turns.push((
        "yaw 37000, tilt 1".into(),
        Quat::from_yaw_mdeg(37_000).unwrap().then(tiny).unwrap(),
    ));
    for size in [
        [2000, 150, 2000],
        [2400, 150, 1500],
        [3000, 120, 1300],
        [1800, 150, 1600],
    ] {
        for (turn_label, turn) in &turns {
            let label = format!("{size:?} {turn_label}");
            let (town, ground, thing) = posed(&label, kit_box("fixed", size), *turn, 0);
            let scene = sim::ground::scene::Scene::of(&town.tree, ground).unwrap();
            let fields = town
                .tree
                .node(town.tree.handle(thing).unwrap())
                .unwrap()
                .fields();
            let collision = replica::kinds::solid::now(fields, Vec3::ZERO, *turn).unwrap();
            let top = collision[0].y1;
            assert!(
                (size[1] * 1000..size[1] * 1000 + 100).contains(&top),
                "{label}: top {top}"
            );
            assert_eq!(
                scene.tops.iter().map(|s| s.y).collect::<Vec<_>>(),
                vec![top],
                "{label}: its top is a terrain top"
            );
            assert_eq!(
                stood(&town, ground, id(3), 0, 0).map(|b| b.pose.position.y),
                Some(top),
                "{label}: stood on, not kept off"
            );
        }
    }
}

fn overhead(underside: i64) -> Placed {
    let top = underside + 100;
    Placed {
        name: "overhead".into(),
        entry: parse(&format!(
            r#"{{"format":"souls-entry/1","kind":"kit:overhead","owner":"thing",
            "geometry":{{"bounds_mm":[2400,{top},2400],
            "solids_mm":[[0,0,1200,1200,0,{underside},{top}]]}}}}"#
        ))
        .unwrap(),
        at: [0, 0],
    }
}

fn raised() -> Placed {
    Placed {
        name: "raised".into(),
        entry: kit_box("fixed", [2400, 200, 2400]),
        at: [0, 0],
    }
}

#[test]
fn headroom_follows_support_and_stature_in_both_directions() {
    use replica::kinds::sizes::{Build, Size};
    use replica::pose::{ControllerInput, Mode};
    let medium = Build {
        size: Size::Medium,
        ..Build::STANDARD
    };
    let tall = Build {
        height_mm: 1950,
        ..medium
    };
    let hover = Build {
        hover_mm: 200,
        ..medium
    };
    for (height, top, build, detour, blocked) in [
        (1900, true, Build::STANDARD, true, false),
        (1900, false, Build::STANDARD, false, false),
        (2050, true, medium, false, false),
        (2050, true, tall, false, true),
        (2050, false, tall, false, false),
        (2050, true, hover, false, true),
    ] {
        let mut things = vec![overhead(height)];
        if top {
            things.push(raised());
        }
        for side in [1, -1] {
            let (mut town, g, _) = yard(&things, [-7000, -6000, 7000, 6000]);
            town.prepare_classes([build.size]).unwrap();
            let who = id(2);
            town.set_class(who, build.size);
            let surface = &town.surfaces_for(build.size).unwrap()[&g];
            let frame = Frame {
                node: g,
                slot: None,
            };
            let from = Vec3::new(-side * 3_000_000, 0, 0);
            let to = Vec3::new(-from.x, 0, 0);
            let body = surface
                .place_built(who, frame, from, Quat::IDENTITY, build)
                .unwrap();
            assert_eq!(town.relocate(&body).unwrap(), body);
            let mut runner = Runner::new(TICK);
            runner
                .controller
                .add_built(common::humanoid(), body, build)
                .unwrap();
            if blocked {
                assert!(
                    surface
                        .place_built(who, frame, Vec3::ZERO, Quat::IDENTITY, build)
                        .is_err()
                );
                let mut probe = body;
                let input = ControllerInput {
                    velocity: Vec3::new(to.x - from.x, 0, 0),
                    mode: Mode::Surface,
                };
                let step = surface.step(&mut probe, input, 1_000_000, 0);
                assert_eq!(step.unwrap_err().name, "no-route");
                assert_eq!(probe, body);
                let path = walk(&mut runner, &mut town, body, SPEED, g, to);
                assert_eq!(path.unwrap_err().name, "no-route");
                continue;
            }
            walk(&mut runner, &mut town, body, SPEED, g, to).unwrap();
            let mut deviation = 0;
            for _ in 0..250 {
                if runner.runs.is_empty() {
                    break;
                }
                runner.tick(&mut town).unwrap();
                let p = runner.controller.body(who).unwrap().pose.position;
                let dx = (p.x.abs() - 1_200_000).max(0);
                let dz = (p.z.abs() - 1_200_000).max(0);
                if dx * dx + dz * dz < (build.size.radius_mm() * 1000).pow(2) {
                    assert!(p.y + build.height_mm * 1000 <= height * 1000, "{p:?}");
                }
                deviation = deviation.max(p.z.abs());
            }
            assert!(
                arrived(&runner, who).is_some(),
                "{height}, {side}, {build:?}"
            );
            assert_eq!(deviation >= 1_200_000, detour);
        }
    }
}

#[test]
fn headroom_keeps_the_clear_side_of_a_partial_cover_and_a_slope() {
    for (y, open) in [
        (1949, false),
        (1950, false),
        (1999, false),
        (2000, true),
        (2001, true),
    ] {
        let (t, g, _) = yard(&[overhead(y), raised()], [-8000, -8000, 8000, 8000]);
        assert_eq!(stood(&t, g, id(2), 0, 0).is_some(), open, "underside {y}");
        assert!(stood(&t, g, id(2), 1220, 0).is_some());
    }
    let turned = parse(
        r#"{"format":"souls-entry/1","kind":"kit:turned","owner":"thing",
        "geometry":{"bounds_mm":[2400,2000,2400],"solids_mm":[
        [0,0,1200,1200,0,0,200],[0,0,1200,1200,0,1900,2000]]}}"#,
    )
    .unwrap();
    let yaw = Quat::from_yaw_mdeg(45_000).unwrap();
    let (t, g, _) = posed("turned", turned, yaw, 0);
    assert!(stood(&t, g, id(2), 1400, 0).is_none());
    assert!(stood(&t, g, id(2), 1000, 1000).is_some());
    let mut roof = overhead(1900);
    roof.at = [1500, 0];
    let (t, g, _) = yard(&[roof, raised()], [-8000, -8000, 8000, 8000]);
    assert!(stood(&t, g, id(2), -500, 0).is_some());
    assert!(stood(&t, g, id(2), 1000, 0).is_none());
    assert!(stood(&t, g, id(2), 1500, 0).is_some());
    let (t, g, _) = yard_on(
        &[overhead(1850)],
        [-8000, -8000, 8000, 8000],
        100,
        Entries::AtImport,
    );
    assert!(stood(&t, g, id(2), -1000, 0).is_some());
    assert!(stood(&t, g, id(2), 1000, 0).is_none());
}

#[test]
fn headroom_after_a_local_edit_matches_a_cold_cut_across_four_squares() {
    use replica::effects::{
        Actor, Body as EffectBody, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest,
    };
    use replica::kinds::sizes::Build;
    use replica::world_model::Audience;
    use sim::ground::scene::{F_SOLIDS, F_TILES};
    use sim::links::Doors;
    let (mut t, g, ids) = yard(&[overhead(2100)], [-8000, -8000, 8000, 8000]);
    let frame = Frame {
        node: g,
        slot: None,
    };
    let tall = Build {
        height_mm: 1950,
        ..Build::STANDARD
    };
    // Only the middle sample changes, on each of the four tiles meeting at the origin.
    let hill = |height: i32| {
        let mut tiles = t.tree.node(t.tree.handle(g).unwrap()).unwrap().fields()[&F_TILES].clone();
        let Value::Array(rows) = &mut tiles else {
            panic!()
        };
        for row in rows {
            let Value::Array(r) = row else { panic!() };
            let index = |k: usize| if r[k] == Value::Uint(0) { 0 } else { 2 };
            let at = 4 * (index(0) + 3 * index(1));
            let Value::Bytes(h) = &mut r[2] else { panic!() };
            h[at..at + 4].copy_from_slice(&height.to_le_bytes());
        }
        tiles
    };
    let roof = |y| solids_of(&overhead(y).entry).unwrap();
    for (node, field, to, fits) in [
        (ids[0], F_SOLIDS, roof(1900), [true, false]),
        (g, F_TILES, hill(150), [false, false]),
        (g, F_TILES, hill(0), [true, false]),
        (ids[0], F_SOLIDS, roof(2100), [true, true]),
    ] {
        let part = Part::of_effects(
            t.doors.header.hash().to_bytes(),
            vec![Effect {
                envelope: Envelope {
                    sequence: t.tree.next(),
                    at: 1,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node,
                },
                body: EffectBody::Changes(vec![ChangeRec {
                    change: Change::Set {
                        node,
                        field,
                        to,
                        by: None,
                    },
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            }],
        )
        .unwrap();
        let (tree, header) = (t.tree.frozen(), &t.doors.header);
        let r = Town::rebuild(tree, header, g, &t.versions, &t.basis(), &part).unwrap();
        assert!(!r.whole());
        t.install(r, &part).unwrap();
        let d = &t.doors;
        let cold = Town::new(
            t.tree.frozen(),
            g,
            Doors::new(d.header.clone(), d.rules.clone(), d.next),
        )
        .unwrap();
        for surface in [
            &t.surfaces[&g],
            &cold.surfaces[&g],
            &t.basis().surface(tall.size, g, g).unwrap(),
        ] {
            for (build, ok) in [Build::STANDARD, tall].into_iter().zip(fits) {
                for x in [-1000, 1000] {
                    for z in [-1000, 1000] {
                        let p = Vec3::new(x, 0, z);
                        let placed = surface.place_built(id(2), frame, p, Quat::IDENTITY, build);
                        assert_eq!(placed.is_ok(), ok, "{field} {fits:?} {build:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn headroom_can_close_the_only_entrance() {
    let walls = Placed {
        name: "walls".into(),
        entry: parse(
            r#"{"format":"souls-entry/1","kind":"kit:walls","owner":"thing",
        "geometry":{"bounds_mm":[3200,2400,2200],"solids_mm":[
          [0,-1000,1600,100,0,0,2400],[0,1000,1600,100,0,0,2400],
          [1500,0,100,1000,0,0,2400]]}}"#,
        )
        .unwrap(),
        at: [2200, 0],
    };
    let (mut t, g, _) = yard(
        &[walls, overhead(1900), raised()],
        [-8000, -8000, 8000, 8000],
    );
    for x in [-2500, 2500] {
        let body = stood(&t, g, id(2), x, 0).unwrap();
        let goal = Vec3::new(-x * 1000, 0, 0);
        let mut runner = Runner::new(TICK);
        let result = walk(&mut runner, &mut t, body, SPEED, g, goal);
        assert_eq!(result.unwrap_err().name, "no-route");
    }
}

#[test]
fn headroom_preflights_track_and_glide_landings_before_departure() {
    use replica::kinds::sizes::Build;
    use sim::controller::{Glide, Track};
    use sim::host::Links;
    let area = [-7000, -6000, 7000, 6000];
    let (t, g, _) = yard(&[overhead(1900)], area);
    let (high, h, _) = yard(&[overhead(2100)], area);
    assert_eq!(g, h);
    let who = id(2);
    let from = Vec3::new(-3_000_000, 0, 0);
    let frame = Frame {
        node: g,
        slot: None,
    };
    for glide in [true, false] {
        for (build, fits) in [
            (Build::STANDARD, true),
            (
                Build {
                    height_mm: 1950,
                    ..Build::STANDARD
                },
                false,
            ),
            (
                Build {
                    hover_mm: 200,
                    ..Build::STANDARD
                },
                false,
            ),
        ] {
            let body = t.surfaces[&g]
                .place_built(who, frame, from, Quat::IDENTITY, build)
                .unwrap();
            assert_eq!(t.stands(&body, g, Vec3::ZERO), fits);
            assert!(t.stands(&body, g, from));
            let launch = || {
                let mut r = Runner::new(TICK);
                let c = &mut r.controller;
                c.add_built(common::humanoid(), body, build).unwrap();
                if glide {
                    c.glide(
                        who,
                        Glide {
                            to: Vec3::ZERO,
                            from_at: 0,
                            by: 2 * TICK,
                            land: Some(g),
                        },
                    )
                    .unwrap();
                } else {
                    c.carry(
                        who,
                        Track {
                            link: Some(id(5)),
                            line: vec![Vec3::new(0, build.hover_mm * 1000, 0)],
                            speed: 30_000_000,
                            to: g,
                            arrive: Some(Vec3::ZERO),
                            hold: false,
                        },
                    )
                    .unwrap();
                }
                r
            };
            let mut r = launch();
            let c = &mut r.controller;
            let step = c.step(&t.surfaces, TICK, TICK);
            if fits {
                assert!(step.refused.is_empty());
                assert!(c.step(&t.surfaces, TICK, 2 * TICK).refused.is_empty());
                assert_eq!(c.body(who).unwrap().pose.position, Vec3::ZERO);
                assert!(!c.carried(who));
                continue;
            }
            assert_eq!(step.refused[0].1.name, "no-route");
            assert_eq!(c.body(who).unwrap(), &body);
            assert!(!c.carried(who));
            // A recut after departure may not abandon the body mid-crossing.
            let mut r = launch();
            let c = &mut r.controller;
            assert!(c.step(&high.surfaces, TICK, TICK).refused.is_empty());
            let midway = *c.body(who).unwrap();
            assert_ne!(midway.pose.position, from);
            let step = c.step(&t.surfaces, TICK, 2 * TICK);
            assert_eq!(step.refused[0].1.name, "no-route");
            assert_eq!(c.body(who).unwrap(), &midway);
            assert!(c.carried(who));
            assert!(c.step(&high.surfaces, TICK, 3 * TICK).refused.is_empty());
            assert!(!c.carried(who));
            let landed = c.body(who).unwrap();
            assert_eq!(landed.pose.position, Vec3::new(0, build.hover_mm * 1000, 0));
            assert_eq!(landed.pose.support, body.pose.support);
        }
    }
}

#[test]
fn headroom_rechecks_alternate_ends_against_the_current_cut() {
    use replica::kinds::sizes::Build;
    use sim::controller::{EndSpot, Track};
    let (t, g, _) = yard(&[overhead(1900)], [-7000, -6000, 7000, 6000]);
    let who = id(2);
    let build = Build {
        height_mm: 1950,
        ..Build::STANDARD
    };
    let body = t.surfaces[&g]
        .place_built(
            who,
            Frame {
                node: g,
                slot: None,
            },
            Vec3::new(-3_000_000, 0, 0),
            Quat::IDENTITY,
            build,
        )
        .unwrap();
    let taken = stood(&t, g, id(3), 3000, 0).unwrap();
    let at = taken.pose.position;
    let free = Vec3::new(0, 0, 3_000_000);
    let mut r = Runner::new(TICK);
    let c = &mut r.controller;
    c.add_built(common::humanoid(), body, build).unwrap();
    c.add_built(common::humanoid(), taken, Build::STANDARD)
        .unwrap();
    c.carry(
        who,
        Track {
            link: Some(id(5)),
            line: vec![at],
            speed: 200_000_000,
            to: g,
            arrive: Some(at),
            hold: true,
        },
    )
    .unwrap();
    c.land_along(
        who,
        vec![
            EndSpot {
                stand: Vec3::ZERO,
                line: free,
            },
            EndSpot {
                stand: free,
                line: free,
            },
        ],
    )
    .unwrap();
    assert!(c.step(&t.surfaces, TICK, TICK).refused.is_empty());
    assert_eq!(c.body(who).unwrap().pose.position, free);
}
