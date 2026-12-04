//! #5603: other code that looked up the open ground for a point in one 16 m square only, checked on and beside the
//! squares' lines on every side, above and below zero. Each place's verdict is in its test's comment.
//!
//! From `v2/`: `cargo test -p sim --test ground_lines -- --nocapture`.

mod common;

use std::collections::BTreeMap;

use common::town_of;
use replica::effects::{
    Actor, Body as EffectBody, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest,
};
use replica::encode::{Value, encode};
use replica::kinds::sizes::{Build, Size};
use replica::pose::{Frame, Quat, Vec3};
use replica::world_model::Audience;
use sim::ground::scene::F_TILES;
use sim::ground::sizes::change_size;
use sim::walk::town::Town;

const M: i64 = 1_000_000;
/// Off a line, µm: 1 mm, the two ends of the map's rounding (half a millimetre) and 1 µm either side of it, and on it.
const OFFS: [i64; 11] = [-1_000, -999, -501, -500, -1, 0, 1, 499, 500, 999, 1_000];

fn empty() -> import_eden::Import {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(format!("{root}/worlds/templates/empty/facts.json"))
        .expect("the empty template's facts");
    import_eden::load(&text).expect("the empty template loads")
}

/// The empty template with its terrain tile at (1, 0) (x 64 to 128 m, z 0 to 64 m) rising 1 m over its first metre in
/// x and level after (as `square_boundary`'s): square (4, 0) has no ground on the line x = 64 m, square (3, 0) has, up
/// to the line.
fn steep_past_64() -> import_eden::Import {
    let mut im = empty();
    let (t, _) = town_of(empty(), b"steep");
    let ground = im.nodes["ground"];
    let Value::Array(mut rows) = im
        .tree
        .node(im.tree.handle(ground).unwrap())
        .unwrap()
        .fields()[&F_TILES]
        .clone()
    else {
        panic!("the tiles")
    };
    let row = rows
        .iter_mut()
        .find(|r| matches!(r, Value::Array(r) if r[0] == Value::Uint(1) && r[1] == Value::Uint(0)))
        .expect("the tile at 1, 0");
    let Value::Array(cells) = row else {
        unreachable!()
    };
    let Value::Bytes(h) = &mut cells[2] else {
        panic!("its heights")
    };
    let w = (h.len() / 4).isqrt();
    for j in 0..w {
        for i in 1..w {
            h[4 * (j * w + i)..4 * (j * w + i + 1)].copy_from_slice(&1_000i32.to_le_bytes());
        }
    }
    let e = Effect {
        envelope: Envelope {
            sequence: t.doors.next,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: ground,
        },
        body: EffectBody::Changes(vec![ChangeRec {
            change: Change::Set {
                node: ground,
                field: F_TILES,
                to: Value::Array(rows),
                by: None,
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    };
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(t.doors.header.hash().to_bytes())),
        (2, Value::Array(vec![e.to_value()])),
    ])))
    .unwrap();
    im.tree
        .commit(&t.doors.header, &Part::read(&part).unwrap(), &im.rules)
        .expect("the heights set");
    im
}

/// Points on and beside the squares' lines of the empty template, `d` µm past each: the ground's near edges (−128 m,
/// whose squares hold their line), a line below zero (−16 m), zero, a line above it (+16 m) and the far edges
/// (+128 m), in x, in z and at the corner where both meet. The other coordinate is 5.3 m into a square.
fn line_points(d: i64) -> Vec<(String, Vec3)> {
    let off = 5_300_000;
    let mut out = Vec::new();
    for line in [-128, -16, 0, 16, 128] {
        let l = line * M + d;
        out.push((format!("x = {line} m {d:+} µm"), Vec3::new(l, 0, off)));
        out.push((format!("z = {line} m {d:+} µm"), Vec3::new(-off, 0, l)));
        out.push((format!("corner {line} m {d:+} µm"), Vec3::new(l, 0, l)));
    }
    out
}

/// Whether the mover places a body of today's size at `at` on the open ground: where a body can stand.
fn stands(t: &Town, at: Vec3) -> bool {
    let g = t.ground;
    t.surfaces[&g]
        .place(
            common::id(1),
            Frame { node: g, slot: None },
            at,
            Quat::IDENTITY,
        )
        .is_ok()
}

/// `sim/src/ground/sizes.rs`: SHOWN, fixed. A size change on the open ground looked for the body in one square, the
/// one its position truncated to the millimetre falls in. Below zero that is the square after the body's own for every
/// point less than 1 mm before a line (−0.3 mm is truncated to 0), and on a line it is only the square beyond it: a
/// body standing there was refused `size-would-not-fit` and kept its size. Now the body's own square is taken to the
/// micrometre, and on a line the squares before it too, as the mover stands it. Where no body stands (past the ground's
/// far edges, on the steep cells) the size change's own cut, which reads no terrain, may still accept: no body is there
/// to change, so only a body standing and refused is wrong.
#[test]
fn a_size_change_on_the_open_ground_finds_the_body_on_and_beside_every_line() {
    let (flat, _) = town_of(empty(), b"lines-flat");
    let (steep, _) = town_of(steep_past_64(), b"lines-steep");
    let mut wrong = Vec::new();
    let mut n = 0;
    for d in OFFS {
        let mut pts: Vec<(&Town, String, Vec3)> = line_points(d)
            .into_iter()
            .map(|(name, p)| (&flat, name, p))
            .collect();
        // The inner line x = 64 m where only the square before it has ground.
        pts.push((
            &steep,
            format!("x = 64 m, steep past it, {d:+} µm"),
            Vec3::new(64 * M + d, 0, 5_300_000),
        ));
        for (t, name, at) in pts {
            let want = stands(t, at);
            for to in [Size::Small, Size::Standard] {
                let mut build = Build::STANDARD;
                let got = change_size(
                    &t.tree,
                    t.ground,
                    t.ground,
                    common::id(2),
                    at,
                    &mut build,
                    to,
                );
                n += usize::from(want);
                if want && got.is_err() {
                    wrong.push(format!(
                        "{name} to {}: stands {want}, size change {:?}",
                        to.name(),
                        got.map_err(|e| (e.name, e.detail))
                    ));
                }
            }
        }
    }
    println!("{n} size changes checked");
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}
