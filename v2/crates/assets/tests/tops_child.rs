//! Walkable tops of an untrusted model, bounded (#5916 part b review): measured in the check's child process
//! (`assets::child::Checker::tops`) with the same answer as in this one, cut off by its time and memory bounds as
//! `tops.limit`; a node chain deeper than `MAX_DEPTH`, more than `MAX_MESH_NODES` nodes drawing a mesh, and an answer
//! of more than `MAX_ROWS` rows refused `tops.too-large`.

use assets::child::{Checker, TOPS_LIMIT};
use assets::tops::{MAX_DEPTH, MAX_MESH_NODES, MAX_ROWS, Row, Tops, capped, measure};
use std::time::Duration;

/// The child program, with a time bound that only stops a hang on a loaded runner (as `tests/assets.rs`).
fn checker() -> Checker {
    Checker {
        time: Duration::from_secs(60),
        ..Checker::new(
            std::env::var("ASSETS_CHECK")
                .unwrap_or_else(|_| env!("CARGO_BIN_EXE_assets-check").into()),
        )
    }
}

/// A GLB of one mesh of flat up-facing quads (float positions, u16 indices), `(y, [x0, z0, x1, z1])` in metres, and
/// `nodes` as the glTF `nodes` and `scenes` JSON.
fn glb(quads: &[(f32, [f32; 4])], nodes: &str) -> Vec<u8> {
    let mut bin = Vec::new();
    let mut n = 0;
    for &(y, [x0, z0, x1, z1]) in quads {
        let (a, b, c, d) = ([x0, y, z0], [x0, y, z1], [x1, y, z1], [x1, y, z0]);
        for v in [a, b, c, a, c, d].iter().flatten() {
            bin.extend_from_slice(&v.to_le_bytes());
        }
        n += 6;
    }
    let positions = bin.len();
    for i in 0..n {
        bin.extend_from_slice(&(i as u16).to_le_bytes());
    }
    bin.resize(bin.len().next_multiple_of(4), 0);
    let mut text = format!(
        r#"{{"asset":{{"version":"2.0"}},"buffers":[{{"byteLength":{}}}],"bufferViews":[{{"buffer":0,"byteLength":{positions}}},{{"buffer":0,"byteOffset":{positions},"byteLength":{}}}],"accessors":[{{"bufferView":0,"componentType":5126,"count":{n},"type":"VEC3"}},{{"bufferView":1,"componentType":5123,"count":{n},"type":"SCALAR"}}],"meshes":[{{"primitives":[{{"attributes":{{"POSITION":0}},"indices":1}}]}}],{nodes},"scene":0}}"#,
        bin.len(),
        n * 2
    );
    while !text.len().is_multiple_of(4) {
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

const ONE: &str = r#""nodes":[{"mesh":0}],"scenes":[{"nodes":[0]}]"#;

/// A 3 m deck top at 0.3 m and a 1.5 m block top at 1.2 m.
fn deck() -> Vec<u8> {
    glb(
        &[
            (0.3, [-1.5, -1.5, 1.5, 1.5]),
            (1.2, [3.0, -0.75, 4.5, 0.75]),
        ],
        ONE,
    )
}

#[test]
fn c1_the_child_measures_what_this_process_measures() {
    let c = checker();
    // The last box's x is no short decimal (6 + 0.1 + 0.2 in f64): it reaches the child bit for bit.
    for fit in [
        None,
        Some([12.0, 2.4, 6.0]),
        Some([6.0 + 0.1 + 0.2, 1.0, 1.0]),
    ] {
        let here = measure(&deck(), fit).expect("measured here");
        assert_eq!(c.tops(&deck(), fit), Ok(here.clone()), "fit {fit:?}");
        assert!(!here.floors.is_empty() || !here.higher.is_empty());
    }
    // A refusal comes back by its own name.
    assert_eq!(
        c.tops(b"not a model", None).expect_err("refused").code,
        "tops.invalid"
    );
}

#[test]
fn c2_a_model_past_the_child_s_bounds_is_refused_tops_limit_and_this_process_is_untouched() {
    // The deck drawn by 60,000 nodes under one root: a valid model, measured here, whose measuring alone runs far
    // past 1 ms. The bound covers the child's whole life however late this process looks (#7078), so the answer
    // is cut off on any runner, loaded or not; the bare deck could finish inside 1 ms.
    let nodes = 60_000;
    let children: Vec<String> = (1..=nodes).map(|k| k.to_string()).collect();
    let long = glb(
        &[
            (0.3, [-1.5, -1.5, 1.5, 1.5]),
            (1.2, [3.0, -0.75, 4.5, 0.75]),
        ],
        &format!(
            r#""nodes":[{{"children":[{}]}},{}],"scenes":[{{"nodes":[0]}}]"#,
            children.join(","),
            vec![r#"{"mesh":0}"#; nodes].join(",")
        ),
    );
    assert!(nodes <= MAX_MESH_NODES);
    assert!(measure(&long, None).is_ok(), "measured here");
    let slow = Checker {
        time: Duration::from_millis(1),
        ..checker()
    };
    assert_eq!(
        slow.tops(&long, None).expect_err("cut off").code,
        TOPS_LIMIT
    );
    let small = Checker {
        memory: 4 << 10,
        ..checker()
    };
    assert_eq!(
        small.tops(&deck(), None).expect_err("cut off").code,
        TOPS_LIMIT
    );
}

#[test]
fn c3_a_chain_deeper_than_max_depth_is_refused() {
    // Node k's child is node k + 1; the last draws the mesh, `depth` nodes under the root.
    let chain = |depth: usize| {
        let mut nodes: Vec<String> = (0..depth)
            .map(|k| format!(r#"{{"children":[{}]}}"#, k + 1))
            .collect();
        nodes.push(r#"{"mesh":0}"#.into());
        format!(
            r#""nodes":[{}],"scenes":[{{"nodes":[0]}}]"#,
            nodes.join(",")
        )
    };
    let quads = [(0.3, [-1.5, -1.5, 1.5, 1.5])];
    assert!(measure(&glb(&quads, &chain(MAX_DEPTH)), None).is_ok());
    let deep = measure(&glb(&quads, &chain(MAX_DEPTH + 1)), None).expect_err("too deep");
    assert_eq!(
        (deep.code, deep.limit),
        ("tops.too-large", Some(MAX_DEPTH as u64))
    );
}

#[test]
fn c4_more_than_max_mesh_nodes_drawing_a_mesh_is_refused() {
    let many = |n: usize| {
        format!(
            r#""nodes":[{}],"scenes":[{{"nodes":[0]}}]"#,
            vec![r#"{"mesh":0}"#; n].join(",")
        )
    };
    let quads = [(0.3, [-1.5, -1.5, 1.5, 1.5])];
    let r = measure(&glb(&quads, &many(MAX_MESH_NODES + 1)), None).expect_err("too many");
    assert_eq!(
        (r.code, r.limit),
        ("tops.too-large", Some(MAX_MESH_NODES as u64))
    );
    // Up to the bound, a mesh drawn by many nodes is measured (its accessors read once).
    assert!(measure(&glb(&quads, &many(1_000)), None).is_ok());
}

#[test]
fn c5_an_answer_of_more_than_max_rows_is_refused() {
    let rows = |n: usize| -> Vec<Row> {
        (0..n as i64)
            .map(|k| Row {
                top_mm: 0,
                lo_mm: [k * 1000, 0],
                hi_mm: [k * 1000 + 900, 900],
            })
            .collect()
    };
    let at = |floors, higher| {
        capped(Tops {
            floors: rows(floors),
            higher: rows(higher),
        })
    };
    assert!(at(MAX_ROWS / 2, MAX_ROWS / 2).is_ok());
    let r = at(MAX_ROWS / 2, MAX_ROWS / 2 + 1).expect_err("too many rows");
    assert_eq!(
        (r.code, r.measured, r.limit),
        (
            "tops.too-large",
            Some(MAX_ROWS as u64 + 1),
            Some(MAX_ROWS as u64)
        )
    );
}
