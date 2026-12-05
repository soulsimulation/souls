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
//! - T5: the same deck packed with meshopt (vertex codec 0, index codec 1, as the core models are), its streams
//!   written by meshoptimizer's encoder, measures the same as the plain one: the decoders run in CI.
//! - T6–T8: an untrusted file cannot overflow or hang the reader: a bad byteStride, float indices, and non-finite or
//!   vast coordinates are refused by name.

use assets::tops::{Cache, CacheKey, Row, Tops, VERSION, measure};
use replica::rules::json::{self, Value as Json};
use std::sync::Arc;

/// A GLB from its JSON text and BIN chunk.
fn pack(json: &str, bin: &[u8]) -> Vec<u8> {
    let mut text = json.to_owned();
    while !text.len().is_multiple_of(4) {
        text.push(' ');
    }
    let mut bin = bin.to_vec();
    bin.resize(bin.len().next_multiple_of(4), 0);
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

/// A GLB of `tris` (float positions, u16 indices, one node translated by `at`), its JSON passed through `tweak`.
fn glb_with(tris: &[[[f32; 3]; 3]], at: [f32; 3], tweak: impl Fn(String) -> String) -> Vec<u8> {
    let mut bin = Vec::new();
    for v in tris.iter().flatten().flatten() {
        bin.extend_from_slice(&v.to_le_bytes());
    }
    let positions = bin.len();
    for i in 0..tris.len() * 3 {
        bin.extend_from_slice(&(i as u16).to_le_bytes());
    }
    let n = tris.len() * 3;
    let text = format!(
        r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteLength":{positions}}},{{"buffer":0,"byteOffset":{positions},"byteLength":{}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{n},"type":"VEC3"}},{{"bufferView":1,"componentType":5123,"count":{n},"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"nodes":[{{"name":"root","children":[1]}},{{"mesh":0,"translation":{at:?}}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
        bin.len().next_multiple_of(4),
        n * 2,
    );
    pack(&tweak(text), &bin)
}

fn glb(tris: &[[[f32; 3]; 3]], at: [f32; 3]) -> Vec<u8> {
    glb_with(tris, at, |s| s)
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

fn deck_tris() -> Vec<[[f32; 3]; 3]> {
    let mut tris = Vec::new();
    tris.extend(quad(0.3, [-1.5, -1.5, 1.5, 1.5], true));
    tris.extend(quad(0.0, [-1.5, -1.5, 1.5, 1.5], false));
    tris.extend(quad(1.2, [3.0, -0.75, 4.5, 0.75], true));
    tris
}

/// A 3 m deck 0.3 m high (its top and its underside at the base) and a 1.5 m block top at 1.2 m beside it.
fn deck() -> Vec<u8> {
    glb(&deck_tris(), [10.0, 5.0, -2.0])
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

/// The deck's 12 vertices (float xyz; quads in `deck_tris` order, corners a b c d) packed by meshoptimizer 1.3's
/// `encodeVertexBufferLevel(..., 12, 12, 2, 0)`, and its 18 u16 indices (`0 1 2 0 2 3`, `4 6 5 4 7 6`,
/// `8 9 10 8 10 11`) by `encodeIndexBuffer(..., 18, 2)`.
const DECK_VERTICES: &str = "a00000010000cc00ffa0010ccc8000ffffff0100c0c000cccb0100c0c000cecd0100c0c000cecd0100c0c0007b7e0000010000c000ff0133333300ffffffffffff00000000000000000000000000000000000000000000c0bf9a99993e0000c0bf";
const DECK_INDICES: &str = "e1f000fe2eff0ef00cff020202007687566778a9866589689801690000";

fn unhex(s: &str) -> Vec<u8> {
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&s[i..i + 2], 16).expect("hex"))
        .collect()
}

#[test]
fn t5_a_meshopt_packed_deck_measures_as_the_plain_one() {
    let (v, i) = (unhex(DECK_VERTICES), unhex(DECK_INDICES));
    let mut bin = v.clone();
    bin.resize(v.len().next_multiple_of(4), 0);
    let at = bin.len();
    bin.extend_from_slice(&i);
    let json = format!(
        r#"{{"asset":{{"version":"2.0"}},"extensionsUsed":["EXT_meshopt_compression"],"buffers":[{{"byteLength":{}}},{{"byteLength":180,"extensions":{{"EXT_meshopt_compression":{{"fallback":true}}}}}}],"bufferViews":[{{"buffer":1,"byteLength":144,"byteStride":12,"extensions":{{"EXT_meshopt_compression":{{"buffer":0,"byteLength":{},"byteStride":12,"count":12,"mode":"ATTRIBUTES"}}}}}},{{"buffer":1,"byteOffset":144,"byteLength":36,"extensions":{{"EXT_meshopt_compression":{{"buffer":0,"byteOffset":{at},"byteLength":{},"byteStride":2,"count":18,"mode":"TRIANGLES"}}}}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":12,"type":"VEC3"}},{{"bufferView":1,"componentType":5123,"count":18,"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],"nodes":[{{"name":"root","children":[1]}},{{"mesh":0,"translation":[10.0,5.0,-2.0]}}],"scenes":[{{"nodes":[0]}}],"scene":0}}"#,
        bin.len().next_multiple_of(4),
        v.len(),
        i.len(),
    );
    let packed = measure(&pack(&json, &bin), None).expect("measured");
    assert_eq!(packed, measure(&deck(), None).expect("measured"));
    assert_eq!(packed.floors, vec![row(300, [-3000, -1500, 0, 1500])]);
}

#[test]
fn t6_a_bad_byte_stride_is_refused() {
    // Stride 0 with four billion elements would ask for a vast allocation.
    let zero = glb_with(&deck_tris(), [0.0; 3], |s| {
        s.replace(
            r#""bufferViews":[{"buffer":0,"#,
            r#""bufferViews":[{"buffer":0,"byteStride":0,"#,
        )
        .replace(
            r#""componentType":5126,"count":18"#,
            r#""componentType":5126,"count":4000000000"#,
        )
    });
    assert_eq!(
        measure(&zero, None).expect_err("refused").code,
        "tops.invalid"
    );
    for stride in [6, 8, 256] {
        let bad = glb_with(&deck_tris(), [0.0; 3], |s| {
            s.replace(
                r#""bufferViews":[{"buffer":0,"#,
                &format!(r#""bufferViews":[{{"buffer":0,"byteStride":{stride},"#),
            )
        });
        let refused = measure(&bad, None).expect_err("refused");
        assert_eq!(refused.code, "tops.invalid", "stride {stride}: {refused:?}");
    }
}

#[test]
fn t7_float_indices_are_refused() {
    let float = glb_with(&deck_tris(), [0.0; 3], |s| {
        s.replace(
            r#""componentType":5123,"count":18,"type":"SCALAR""#,
            r#""componentType":5126,"count":9,"type":"SCALAR""#,
        )
    });
    assert_eq!(
        measure(&float, None).expect_err("refused").code,
        "tops.invalid"
    );
}

#[test]
fn t8_non_finite_and_vast_coordinates_are_refused() {
    let mut tris = deck_tris();
    tris[0][1][0] = f32::INFINITY;
    assert_eq!(
        measure(&glb(&tris, [0.0; 3]), None)
            .expect_err("refused")
            .code,
        "tops.invalid"
    );
    assert_eq!(
        measure(&deck(), Some([f64::NAN, 1.0, 1.0]))
            .expect_err("refused")
            .code,
        "tops.invalid"
    );
    assert_eq!(
        measure(&deck(), Some([0.0, 1.0, 1.0]))
            .expect_err("refused")
            .code,
        "tops.invalid"
    );
    // Finite, but past f64's reach once a node scales it.
    let far = glb_with(&deck_tris(), [0.0; 3], |s| {
        s.replace(
            r#""translation":[0.0, 0.0, 0.0]"#,
            r#""scale":[1e308,1e308,1e308]"#,
        )
    });
    assert_eq!(
        measure(&far, None).expect_err("refused").code,
        "tops.invalid"
    );
    // A 5 km floor spans 25 million metre cells: refused before any is filed.
    let vast: Vec<_> = quad(0.0, [0.0, 0.0, 5000.0, 5000.0], true).into();
    assert_eq!(
        measure(&glb(&vast, [0.0; 3]), None)
            .expect_err("refused")
            .code,
        "tops.too-many-cells"
    );
}
