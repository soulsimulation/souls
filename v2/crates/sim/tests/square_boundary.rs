//! #5594: a point on a line between two of the open ground's 16 m squares, where only the square before the line has
//! ground there, is found on that ground: a body there stands, starts a walk and ends one. Before, the point (and
//! everything within half a millimetre of it, by the grid's rounding) was looked for only in the square beyond the
//! line, so on the far (+x, +z) edges of the ground, and beside ground taken away just past a square's line, it had no
//! spot: a body there could not walk.
//!
//! From `v2/`: `cargo test -p sim --test square_boundary -- --nocapture`. The cost per lookup:
//! `cargo test --release -p sim --test square_boundary -- --ignored --nocapture`.

mod common;

use std::collections::BTreeMap;

use common::{id, town_of};
use replica::effects::{
    Actor, Body as EffectBody, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest,
};
use replica::encode::{Value, encode};
use replica::pose::{Frame, Quat, Vec3};
use replica::world_model::Audience;
use sim::ground::scene::F_TILES;
use sim::host::Runner;
use sim::walk::town::Town;

fn empty() -> import_eden::Import {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(format!("{root}/worlds/templates/empty/facts.json"))
        .expect("the empty template's facts");
    import_eden::load(&text).expect("the empty template loads")
}

/// The empty template with its terrain tile at (1, 0) (x 64 to 128 m, z 0 to 64 m) rising 1 m over its first metre
/// in x and level after: its first column of cells is steeper than a body stands on (`sim::ground::STEEP`) and is
/// taken from the ground, cell by cell and not grown. Square (4, 0) has no ground on the line x = 64 m; square (3, 0)
/// has, up to the line.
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

/// The empty template's far edges, x and z = +128 m: a square's line, with no square cut past it.
const EDGE: i64 = 128_000_000;
/// The line x = 64 m between squares (3, 0) and (4, 0), with [`steep_past_64`]'s steep cells just past it.
const INNER: i64 = 64_000_000;
/// Off the line, µm: 1 mm, the two ends of the grid's rounding (half a millimetre) and 1 µm either side of it, and on
/// it.
const OFFS: [i64; 9] = [-1_000, -501, -500, -1, 0, 1, 499, 500, 1_000];
const M: i64 = 1_000_000;

/// Whether a point `d` µm past a line where the ground ends is on the ground: rounded to the nearest millimetre (half
/// away from zero), it is on the line up to 499 µm past it.
fn on_ground(d: i64) -> bool {
    d < 500
}

/// The points `d` µm past the line: (name, the point, a point 6 m back on the ground, the point mirrored onto the
/// ground's near edges at −128 m, whose squares hold their line: `None` for the inner line).
fn points(d: i64) -> Vec<(&'static str, Vec3, Vec3, Option<Vec3>)> {
    let (e, i, z) = (EDGE + d, INNER + d, 5 * M);
    let back = EDGE - 6 * M;
    vec![
        (
            "+x",
            Vec3::new(e, 0, z),
            Vec3::new(back, 0, z),
            Some(Vec3::new(-e, 0, z)),
        ),
        (
            "+z",
            Vec3::new(z, 0, e),
            Vec3::new(z, 0, back),
            Some(Vec3::new(z, 0, -e)),
        ),
        (
            "corner",
            Vec3::new(e, 0, e),
            Vec3::new(back, 0, back),
            Some(Vec3::new(-e, 0, -e)),
        ),
        (
            "inner",
            Vec3::new(i, 0, z),
            Vec3::new(INNER - 6 * M, 0, z),
            None,
        ),
    ]
}

fn towns() -> (Town, Town) {
    (
        town_of(empty(), b"square-edge").0,
        town_of(steep_past_64(), b"square-edge-inner").0,
    )
}

/// A point on the line, or rounded onto it, has a spot and a body stands there reached from 6 m back; a point past the
/// rounding has none, as on the near edges, where the squares always held their line.
#[test]
fn a_point_on_a_squares_line_where_the_ground_ends_has_a_spot() {
    let (mut outer, mut inner) = towns();
    let mut wrong = Vec::new();
    for d in OFFS {
        for (side, p, back, mirror) in points(d) {
            let t = if side == "inner" {
                &mut inner
            } else {
                &mut outer
            };
            let g = t.ground;
            let (spot, near, mirrored) = (
                t.map.spot(g, p).is_some(),
                t.map.spot_near(g, p, 0).is_some(),
                mirror.map(|q| t.map.spot(g, q).is_some()),
            );
            let stands = t.view().stand_reached(g, p, (g, back)).is_some();
            let got = (spot, near, stands, mirrored);
            let want = on_ground(d);
            println!("{side} {d:+} µm: {got:?}");
            if got != (want, want, want, mirror.map(|_| want)) {
                wrong.push(format!("{side} {d:+} µm: {got:?}, want {want}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// `who` walks on `t` from `from` to `to`: planned, then ticked to its end. Where it ends at rest, or why it did not.
fn walk(t: &mut Town, who: u64, from: Vec3, to: Vec3) -> Result<Vec3, String> {
    let g = t.ground;
    let who = id(who);
    let body = t.surfaces[&g]
        .place(
            who,
            Frame {
                node: g,
                slot: None,
            },
            from,
            Quat::IDENTITY,
        )
        .map_err(|e| format!("stood: {}", e.name))?;
    let mut r = Runner::new(50_000);
    common::walk(&mut r, t, body, 1_400_000, g, to)
        .map_err(|e| format!("planned: {}: {}", e.name, e.detail))?;
    for _ in 0..1_000 {
        r.tick(t).map_err(|e| format!("ticked: {}", e.name))?;
        if r.ended.contains_key(&who) {
            break;
        }
    }
    let at = r.controller.body(who).expect("the body").pose.position;
    match r.ended.get(&who) {
        Some((_, replica::host::Progress::Done)) => Ok(at),
        other => Err(format!("ended {other:?} at {at:?}")),
    }
}

/// From the line, and to it, a walk is planned and ends done, at rest within 0.3 m of its goal (a walk's own end, as
/// on any ground: `first_birth`'s far-edge test). Past the line by less than the rounding (1 and 499 µm), the body's
/// surface places no body (`off-surface`: it reads the point to the micrometre), so no walk starts there; a walk to
/// such a point ends on the line.
#[test]
fn a_body_on_a_squares_line_where_the_ground_ends_walks_from_it_and_to_it() {
    let (mut outer, mut inner) = towns();
    let mut wrong = Vec::new();
    let mut n = 0;
    for d in OFFS.into_iter().filter(|&d| on_ground(d)) {
        for (side, p, back, _) in points(d) {
            let t = if side == "inner" {
                &mut inner
            } else {
                &mut outer
            };
            for (way, from, to) in [("from", p, back), ("to", back, p)] {
                n += 1;
                let got = walk(t, n, from, to);
                println!("{side} {d:+} µm, {way} the line: {got:?}");
                match got {
                    Ok(at) if common::dist(at, to) <= 300_000 => {}
                    Err(e) if d > 0 && way == "from" && e == "stood: off-surface" => {}
                    other => wrong.push(format!("{side} {d:+} µm, {way} the line: {other:?}")),
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// The cost of a lookup, on the line and off it, and of the whole open ground's lookups on a 1 m grid. Printed only:
/// compared by hand against the same run before the change.
#[test]
#[ignore = "a measurement: run in release with --ignored --nocapture"]
// A test's own stopwatch, never the world's time (the wall-clock rule binds the engine, as in `tests/audit.rs`).
#[allow(clippy::disallowed_methods)]
fn cost_per_lookup() {
    let (t, _) = town_of(empty(), b"square-edge-cost");
    let g = t.ground;
    let grid: Vec<Vec3> = (-130..130)
        .flat_map(|i| (-130..130).map(move |j| Vec3::new(i * M + 3_217, 0, j * M + 1_093)))
        .collect();
    let lines: Vec<Vec3> = (-130..130)
        .map(|j| Vec3::new(EDGE, 0, j * M + 1_093))
        .chain((-8..8).flat_map(|k| (-130..130).map(move |j| Vec3::new(k * 16 * M, 0, j * M))))
        .collect();
    for (name, pts) in [("off the lines", &grid), ("on the lines", &lines)] {
        let mut found = 0usize;
        let start = std::time::Instant::now();
        for _ in 0..10 {
            for &p in pts {
                found += usize::from(std::hint::black_box(t.map.spot(g, p)).is_some());
            }
        }
        let ns = start.elapsed().as_nanos() / (10 * pts.len() as u128);
        println!(
            "{name}: {} points, {ns} ns a lookup, {} found",
            pts.len(),
            found / 10
        );
    }
}
