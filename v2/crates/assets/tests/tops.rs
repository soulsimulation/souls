//! Walkable tops of a GLB (#5916): the Rust port of `tools/mesh-floors/tops.mjs`, and its cache by model hash.
//!
//! - T1: a deck built here byte by byte (no binary in the tree): a low platform is a floor, a high top is apart, and
//!   a fit box scales both.
//! - T2: a measurement is kept by (model SHA-256, fit box, version): the same model and box are measured once.
//! - T3: a file that is not a GLB is refused by name.
//! - T4 (`--ignored`, needs the core GLBs: `node tools/assets/pull.mjs`): on the nine models of the mesh-floor
//!   supplement, packed with meshopt as they ship, every floor and higher top is the row `tops.mjs` gives, to the
//!   millimetre. `tops-core.json` is `tops.mjs`'s answer, one model per line, each row
//!   `[top_mm, x0_mm, z0_mm, x1_mm, z1_mm]`; regenerate it with `tools/mesh-floors/tops.mjs` when that rule changes.

use assets::tops::{Cache, CacheKey, Row, Tops, VERSION, measure};
use replica::rules::json::{self, Value as Json};
use std::sync::Arc;

/// A GLB of `tris` (float positions, u16 indices, one node translated by `at`).
fn glb(tris: &[[[f32; 3]; 3]], at: [f32; 3]) -> Vec<u8> {
    let mut bin = Vec::new();
    for t in tris {
        for p in t {
            for v in p {
                bin.extend_from_slice(&v.to_le_bytes());
            }
        }
    }
    let positions = bin.len();
    for i in 0..tris.len() * 3 {
        bin.extend_from_slice(&(i as u16).to_le_bytes());
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let n = tris.len() * 3;
    let (min, max) = tris
        .iter()
        .flatten()
        .fold(([f32::MAX; 3], [f32::MIN; 3]), |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1]), lo[2].min(p[2])],
                [hi[0].max(p[0]), hi[1].max(p[1]), hi[2].max(p[2])],
            )
        });
    let mut text = format!(
        r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteLength":{positions}}},{{"buffer":0,"byteOffset":{positions},"byteLength":{}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{n},"type":"VEC3","min":{min:?},"max":{max:?}}},{{"bufferView":1,"componentType":5123,"count":{n},"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"nodes":[{{"name":"root","children":[1]}},{{"mesh":0,"translation":{at:?}}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
        bin.len(),
        n * 2,
    );
    while text.len() % 4 != 0 {
        text.push(' ');
    }
    let mut out = b"glTF".to_vec();
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&((12 + 8 + text.len() + 8 + bin.len()) as u32).to_le_bytes());
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(b"JSON");
    out.extend_from_slice(text.as_bytes());
    out.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    out.extend_from_slice(b"BIN\0");
    out.extend_from_slice(&bin);
    out
}

/// A flat quad at height `y` over x0..x1, z0..z1, facing up (or down).
fn quad(y: f32, [x0, z0, x1, z1]: [f32; 4], up: bool) -> [[[f32; 3]; 3]; 2] {
    let (a, b, c, d) = ([x0, y, z0], [x0, y, z1], [x1, y, z1], [x1, y, z0]);
    if up {
        [[a, b, c], [a, c, d]]
    } else {
        [[a, c, b], [a, d, c]]
    }
}

/// A 3 m deck 0.3 m high (its top and its underside at the base) and a 1.5 m block top at 1.2 m beside it.
fn deck() -> Vec<u8> {
    let mut tris = Vec::new();
    tris.extend(quad(0.3, [-1.5, -1.5, 1.5, 1.5], true));
    tris.extend(quad(0.0, [-1.5, -1.5, 1.5, 1.5], false));
    tris.extend(quad(1.2, [3.0, -0.75, 4.5, 0.75], true));
    glb(&tris, [10.0, 5.0, -2.0])
}

fn row(top_mm: i64, [x0, z0, x1, z1]: [i64; 4]) -> Row {
    Row {
        top_mm,
        lo_mm: [x0, z0],
        hi_mm: [x1, z1],
    }
}

#[test]
fn t1_a_low_deck_is_floor_and_a_high_top_is_apart() {
    // Fitted base-centred: x spans -1.5..4.5, so the model moves 1.5 m to -x; its base is y 0.
    let own = measure(&deck(), None).expect("measured");
    assert_eq!(
        own,
        Tops {
            floors: vec![row(300, [-3000, -1500, 0, 1500])],
            higher: vec![row(1200, [1500, -750, 3000, 750])],
        }
    );
    assert_eq!(own.floors[0].size_mm(), [3000, 3000]);
    assert_eq!(own.floors[0].at_mm(), [-1500.0, 0.0]);
    // A box twice the size along its largest axis (x) doubles everything: the deck is now 0.6 m, past two steps.
    let doubled = measure(&deck(), Some([12.0, 2.4, 6.0])).expect("measured");
    assert_eq!(
        doubled,
        Tops {
            floors: vec![],
            higher: vec![
                row(600, [-6000, -3000, 0, 3000]),
                row(2400, [3000, -1500, 6000, 1500])
            ],
        }
    );
}

#[test]
fn t2_kept_by_model_hash_box_and_version() {
    let (model, mut cache) = (deck(), Cache::new());
    let a = cache.tops(&model, None).expect("measured");
    let b = cache.tops(&model, None).expect("kept");
    assert!(
        Arc::ptr_eq(&a, &b),
        "the same model and box are measured once"
    );
    assert_eq!(cache.len(), 1);
    let fitted = cache
        .tops(&model, Some([12.0, 2.4, 6.0]))
        .expect("measured");
    assert_ne!(*a, *fitted);
    assert_eq!(cache.len(), 2, "another box is another measurement");
    let key = CacheKey::new(&model, None);
    assert_eq!(key.version, VERSION);
    assert_eq!(key.model, replica::ids::sha256(&model));
    assert!(cache.get(&key).is_some());
    assert_eq!(
        CacheKey::new(&model, Some([0.0, 1.0, 2.0])),
        CacheKey::new(&model, Some([-0.0, 1.0, 2.0]))
    );
}

#[test]
fn t3_not_a_glb_is_refused_by_name() {
    let refused = measure(b"not a model at all, just text", None).expect_err("refused");
    assert_eq!(refused.code, "tops.invalid");
    let mut cache = Cache::new();
    assert_eq!(
        cache.tops(b"glTF", None).expect_err("refused").code,
        "tops.invalid"
    );
    assert_eq!(cache.len(), 1, "a refusal is kept too");
}

fn rows(v: &Json) -> Vec<Row> {
    let n = |x: &Json| match x {
        Json::Int(i) => *i as i64,
        other => panic!("a row value is not whole mm: {other:?}"),
    };
    let mut out: Vec<Row> = v
        .arr()
        .expect("rows")
        .iter()
        .map(|r| {
            let r = r.arr().expect("a row");
            row(n(&r[0]), [n(&r[1]), n(&r[2]), n(&r[3]), n(&r[4])])
        })
        .collect();
    out.sort();
    out
}

#[test]
#[ignore = "reads the nine core GLBs: node tools/assets/pull.mjs, then cargo test -p assets --test tops -- --ignored"]
fn t4_core_models_match_tops_mjs() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../..");
    let want = json::parse(include_str!("tops-core.json")).expect("fixture");
    let models = want.arr().expect("models");
    assert_eq!(models.len(), 9);
    for m in models {
        let source = m.get("source").and_then(Json::str).expect("source");
        let bytes =
            std::fs::read(format!("{root}/{source}")).unwrap_or_else(|e| panic!("{source}: {e}"));
        let hex: String = replica::ids::sha256(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        assert_eq!(
            Some(hex.as_str()),
            m.get("sha256").and_then(Json::str),
            "{source} is the model tops.mjs measured"
        );
        let fit: Vec<f64> = m
            .get("box")
            .and_then(Json::arr)
            .expect("box")
            .iter()
            .map(|v| match v {
                Json::Num(s) => s.parse().expect("a number"),
                Json::Int(i) => *i as f64,
                other => panic!("box holds {other:?}"),
            })
            .collect();
        let got = measure(&bytes, Some([fit[0], fit[1], fit[2]]))
            .unwrap_or_else(|e| panic!("{source}: {e:?}"));
        let (floors, higher) = (
            rows(m.get("floors").expect("floors")),
            rows(m.get("higher").expect("higher")),
        );
        assert!(!floors.is_empty(), "{source} has floors");
        assert_eq!(got.floors, floors, "{source}: floors");
        assert_eq!(got.higher, higher, "{source}: higher tops");
    }
}
