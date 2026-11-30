//! #5594: a body the mover holds on the open ground is found there by the route map, wherever it stands: also on the
//! line between two of the ground's 16 m squares, when only the square before the line has ground there (the ground's
//! outer edge, or an inner line with an obstacle, a building or water right past it), at such a corner, and within the
//! half millimetre the map's rounding takes onto the line. A point off the ground is found on it no more than before.

mod common;

use std::collections::BTreeMap;

use common::{id, stand, town_of};
use import_eden::Import;
use replica::host::Progress;
use replica::ids::{Id, Scope};
use replica::kinds::sizes::Build;
use replica::pose::{ControllerInput, Frame, Mode, Quat, Vec3};
use replica::walk::{Shape, Stop, Way};
use sim::controller::Track;
use sim::gaits::Ground;
use sim::ground::scene::xform_to;
use sim::ground::{HUMAN_RADIUS, OpenGround, SQUARE};
use sim::host::Runner;
use sim::life::{Birth, Life, Ring};
use sim::mover::Surface;
use sim::routes::{ALL, HANDS, Map, Mask, SWIM, WADE, may_stand};
use sim::spots::Target;
use sim::unstick::{CLEAR, aside};
use sim::walk::Leg;
use sim::walk::town::Town;

/// How far a walk's start may lie off the ground, mm (`walk::town`'s `AT_EDGE`).
const AT_EDGE: i64 = 20;
/// The line between squares 0 and 1, µm.
const LINE: i64 = SQUARE * 1000;

/// Flat open ground, 4 by 4 squares from -32 m to 32 m (a park's outline, 1 mm inside), holding `boxes` (each
/// `[x0, z0, x1, z1]` mm, 2 m tall), a `floor` (a closed building's, the same way) and a `pond`.
fn world(boxes: &[[i64; 4]], floor: Option<[i64; 4]>, pond: Option<[i64; 4]>) -> Import {
    let solid = |b: &[i64; 4]| {
        let (hx, hz) = ((b[2] - b[0]) / 2, (b[3] - b[1]) / 2);
        format!("[{}, {}, {hx}, {hz}, 0, 0, 2000]", b[0] + hx, b[1] + hz)
    };
    let ring = |b: &[i64; 4]| {
        let [x0, z0, x1, z1] = b;
        format!("[[{x0}, {z0}], [{x1}, {z0}], [{x1}, {z1}], [{x0}, {z1}]]")
    };
    let thing = |id: String, more: String| {
        format!(
            r#"{{"id": "{id}", "def": "t@1", "ref": "t@1", "parent": null, "pose": [0, 0, 0, 0],
            "world": [0, 0, 0, 0], "scale_ppm": 1000000, {more}}}"#
        )
    };
    let mut things: Vec<String> = boxes
        .iter()
        .enumerate()
        .map(|(k, b)| thing(format!("e_{k}"), format!(r#""solids": [{}]"#, solid(b))))
        .collect();
    things.extend(floor.map(|f| {
        let r = ring(&f);
        thing(
            "e_house".into(),
            format!(
                r#""floors": [{{"level": 0, "y": 0, "polygon": {r}}}], "rooms": [{{"id": "room", "name": "Room",
                "floor": 0, "pose": [0, 0, 0, 0], "height": 2400, "polygon": {r}}}]"#
            ),
        )
    }));
    let park = ring(&[-32_000, -32_000, 31_999, 31_999]);
    let mut places = vec![format!(
        r#"{{"id": "park", "of": "area", "kind": "park", "name": "park", "polygon": {park}}}"#
    )];
    places.extend(pond.map(|p| {
        format!(
            r#"{{"id": "pond.water", "of": "water", "kind": "pond", "name": "pond", "polygon": {}, "level": -200}}"#,
            ring(&p)
        )
    }));
    let text = format!(
        r#"{{"format": "souls/import-eden/1",
        "kinds": [{{"ref": "t@1", "hash": "aa", "name": "core:t", "form": "point"}}], "things": [{}], "doors": [],
        "places": [{}], "bake": {{}}, "byRef": {{"t@1": {}}},
        "ground": {{"tileM": 2, "tiles": [{{"tx": 0, "tz": 0, "heights": "{}", "classes": "AAAAAA=="}}]}}}}"#,
        things.join(", "),
        places.join(", "),
        things.len(),
        "A".repeat(48)
    );
    import_eden::load(&text).expect("the world loads")
}

/// [`world`] with a block from `s` mm past the line x = 16 m (z 2 m to 8 m) and a box 1 m by 1 m at `at` (mm) turned by
/// `yaw` thousandths of a degree.
fn with_turned(s: i64, at: [i64; 2], yaw: i64) -> Import {
    let b = block(SQUARE, 2_000, 6_000, s);
    let (hx, hz) = ((b[2] - b[0]) / 2, (b[3] - b[1]) / 2);
    let park = "[[-32000, -32000], [31999, -32000], [31999, 31999], [-32000, 31999]]";
    let text = format!(
        r#"{{"format": "souls/import-eden/1",
        "kinds": [{{"ref": "t@1", "hash": "aa", "name": "core:t", "form": "point"}}],
        "things": [{{"id": "e_0", "def": "t@1", "ref": "t@1", "parent": null, "pose": [0, 0, 0, 0],
          "world": [0, 0, 0, 0], "scale_ppm": 1000000, "solids": [[{}, {}, {hx}, {hz}, 0, 0, 2000],
          [{}, {}, 500, 500, {yaw}, 0, 2000]]}}], "doors": [],
        "places": [{{"id": "park", "of": "area", "kind": "park", "name": "park", "polygon": {park}}}],
        "bake": {{}}, "byRef": {{"t@1": 1}},
        "ground": {{"tileM": 2, "tiles": [{{"tx": 0, "tz": 0, "heights": "{}", "classes": "AAAAAA=="}}]}}}}"#,
        b[0] + hx,
        b[1] + hz,
        at[0],
        at[1],
        "A".repeat(48)
    );
    import_eden::load(&text).expect("the turned box loads")
}

/// The open ground of `im`: its map, the surface the mover walks, and its node.
fn ground(im: &Import) -> (Map, Surface, Id) {
    let g = im.nodes["ground"];
    let open = OpenGround::of(&im.tree, g, HUMAN_RADIUS).expect("the open ground");
    let pieces = open
        .cut_all(4)
        .into_iter()
        .flat_map(|(_, p)| p.pieces)
        .collect();
    let map = Map::build(&im.tree, g, &|_| 1).expect("the map");
    (map, Surface::new(g, pieces), g)
}

/// Whether square `sq`'s dry ground holds `p` (mm).
fn in_square(im: &Import, sq: (i32, i32), p: [i64; 2]) -> bool {
    let open = OpenGround::of(&im.tree, im.nodes["ground"], HUMAN_RADIUS).expect("the ground");
    let pieces = open.cut_square(sq.0, sq.1).pieces;
    Surface::new(im.nodes["ground"], pieces).holds([p[0] * 1000, p[1] * 1000])
}

/// How far past a line a thing starts, mm, for the ground cut round it to end on the line: the least shift of `make`'s
/// world for which the square before the line holds `at` (mm, on the line) and the square past it does not.
fn flush(
    make: impl Fn(i64) -> Import,
    at: [i64; 2],
    before: (i32, i32),
    past: (i32, i32),
) -> (i64, Import) {
    (0..=600)
        .map(|s| (s, make(s)))
        .find(|(_, im)| in_square(im, before, at) && !in_square(im, past, at))
        .expect("the ground ends on the line")
}

/// The offsets tried from a line, µm: on it, then 1 µm, either side of half a millimetre, and 1 mm.
const OFFS: [i64; 11] = [-1_000, -501, -500, -499, -1, 0, 1, 499, 500, 501, 1_000];

/// At each of `points` (µm) moved by each offset along `out` (each of x and z: 0, or 1 to move it): what the mover and
/// the map say. A fault is a point the mover holds that the map does not find, or one more than a millimetre's rounding
/// off the ground that the map says is on it, or a spot that is not on its own piece.
fn faults(what: &str, im: &Import, points: &[([i64; 2], [i64; 2])]) -> Vec<String> {
    let (map, surface, g) = ground(im);
    let mut out = Vec::new();
    for &(p, d) in points {
        let mut row = String::new();
        for o in OFFS {
            let q = [p[0] + d[0] * o, p[1] + d[1] * o];
            let at = Vec3::new(q[0], 0, q[1]);
            let holds = surface.holds(q);
            let spot = map.spot(g, at);
            let near = map.spot_near(g, at, AT_EDGE);
            row += &format!(
                " {o}:{}{}{}",
                if holds { 'm' } else { '-' },
                if spot.is_some() { 's' } else { '-' },
                if near.is_some() { 'n' } else { '-' }
            );
            if holds && (spot.is_none() || near.is_none()) {
                out.push(format!(
                    "{what}: {q:?} µm: the mover holds it, the map does not"
                ));
            }
            if !holds && o.abs() > 500 && spot.is_some() {
                out.push(format!(
                    "{what}: {q:?} µm: off the ground, the map stands it"
                ));
            }
            for s in spot.iter().chain(&near) {
                if map.off_piece(s.piece, [s.at[0], s.at[2]]) != 0 {
                    out.push(format!("{what}: {q:?} µm: {s:?} is off its piece"));
                }
            }
        }
        println!("{what}: {p:?} along {d:?}:{row}");
    }
    out
}

const X: [i64; 2] = [1, 0];
const Z: [i64; 2] = [0, 1];
const XZ: [i64; 2] = [1, 1];

#[test]
fn a_body_on_the_grounds_outer_edge_is_found_there() {
    let im = world(&[], None, None);
    let (e, m) = (2 * LINE, 5_000_000);
    let mut out = faults("outer +", &im, &[([e, m], X), ([m, e], Z), ([e, e], XZ)]);
    // Along the +x edge, at an inner line and on the other corner.
    out.extend(faults(
        "outer +, at a line",
        &im,
        &[([e, 0], X), ([e, -e], X), ([-e, e], Z)],
    ));
    out.extend(faults(
        "outer -",
        &im,
        &[([-e, m], X), ([m, -e], Z), ([-e, -e], XZ)],
    ));
    assert!(out.is_empty(), "{out:#?}");
}

/// A block `w` by `w` whose near sides are `s` mm past the lines x = `x` and z = `z` (mm).
fn block(x: i64, z: i64, w: i64, s: i64) -> [i64; 4] {
    [x + s, z, x + s + w, z + w]
}

#[test]
fn a_body_on_an_inner_line_is_found_there() {
    let mut out = Vec::new();
    for (k, name) in [(1i64, "positive"), (-1, "negative"), (0, "zero")] {
        let (line, sq) = (k * SQUARE, k as i32);
        let mid = 5_000;
        let on = [line, mid];
        let cases: [(&str, (i64, Import)); 5] = [
            (
                "a block",
                flush(
                    |s| world(&[block(line, 2_000, 6_000, s)], None, None),
                    on,
                    (sq - 1, 0),
                    (sq, 0),
                ),
            ),
            (
                "a square with no ground",
                flush(
                    |s| world(&[[line + s, -4_000, line + 18_000, 18_000]], None, None),
                    on,
                    (sq - 1, 0),
                    (sq, 0),
                ),
            ),
            (
                "a building",
                flush(
                    |s| world(&[], Some(block(line, 2_000, 6_000, s)), None),
                    on,
                    (sq - 1, 0),
                    (sq, 0),
                ),
            ),
            (
                "water",
                flush(
                    |s| world(&[], None, Some(block(line, 2_000, 6_000, s))),
                    on,
                    (sq - 1, 0),
                    (sq, 0),
                ),
            ),
            (
                "a block past z",
                flush(
                    |s| world(&[[2_000, line + s, 8_000, line + s + 6_000]], None, None),
                    [mid, line],
                    (0, sq - 1),
                    (0, sq),
                ),
            ),
        ];
        for (what, (s, im)) in cases {
            println!("{name} line {line} mm, {what}: starts {s} mm past it");
            let at = if what.ends_with('z') {
                ([mid * 1000, line * 1000], Z)
            } else {
                ([line * 1000, mid * 1000], X)
            };
            out.extend(faults(&format!("{name}, {what}"), &im, &[at]));
        }
        // The other side of the same line: ground past it and none before it, which the map has always found.
        let (s, im) = flush(
            |s| world(&[[line - s - 6_000, 2_000, line - s, 8_000]], None, None),
            on,
            (sq, 0),
            (sq - 1, 0),
        );
        println!("{name} line {line} mm, a block before it: ends {s} mm before it");
        out.extend(faults(
            &format!("{name}, a block before it"),
            &im,
            &[([line * 1000, mid * 1000], X)],
        ));
    }
    assert!(out.is_empty(), "{out:#?}");
}

#[test]
fn a_body_at_an_inner_corner_is_found_there() {
    // Ground only in the square before both lines: blocks past x = 16 m and past z = 16 m.
    let at = [SQUARE, SQUARE];
    let (s, im) = flush(
        |s| {
            world(
                &[
                    [SQUARE + s, SQUARE - 4_000, SQUARE + 6_000, SQUARE + 6_000],
                    [SQUARE - 4_000, SQUARE + s, SQUARE + 6_000, SQUARE + 6_000],
                ],
                None,
                None,
            )
        },
        at,
        (0, 0),
        (1, 1),
    );
    println!("the corner: {s} mm past both lines");
    for sq in [(1, 0), (0, 1), (1, 1)] {
        assert!(!in_square(&im, sq, at), "no ground at the corner in {sq:?}");
    }
    let out = faults(
        "inner corner",
        &im,
        &[([LINE, LINE], XZ), ([LINE, LINE], X), ([LINE, LINE], Z)],
    );
    assert!(out.is_empty(), "{out:#?}");
}

/// Where several squares hold a point, the one it is found in is fixed: past the lines, then before in x, then in z,
/// then in both. Cutting the squares again, in any order, numbers their pieces anew and changes none of it.
#[test]
fn the_square_a_point_is_found_in_is_fixed_whatever_order_squares_were_cut_in() {
    // A block past the corner (16 m, 16 m) fills (1, 1) there: the other three squares hold the corner.
    let make = |s: i64| {
        let a = SQUARE + s;
        world(&[[a, a, a + 6_000, a + 6_000]], None, None)
    };
    let at = [SQUARE, SQUARE];
    let (s, im) = flush(make, at, (0, 0), (1, 1));
    println!("the corner: {s} mm past both lines");
    for sq in [(1, 0), (0, 1), (0, 0)] {
        assert!(in_square(&im, sq, at), "{sq:?} holds the corner");
    }
    let (whole, _, g) = ground(&im);
    let open = OpenGround::of(&im.tree, g, HUMAN_RADIUS).expect("the open ground");
    let expect = [
        (at, (0, 1)),
        ([SQUARE, SQUARE + 12_000], (1, 1)),
        ([SQUARE + 12_000, SQUARE], (1, 1)),
        ([SQUARE, 5_000], (1, 0)),
        ([5_000, SQUARE], (0, 1)),
        ([0, 0], (0, 0)),
        ([-SQUARE, -SQUARE], (-1, -1)),
        ([2 * SQUARE, 0], (1, 0)),
        ([0, 2 * SQUARE], (0, 1)),
        ([2 * SQUARE, 2 * SQUARE], (1, 1)),
    ];
    let mut squares = open.squares();
    let mut orders = vec![squares.clone()];
    squares.reverse();
    orders.push(squares.clone());
    squares.sort_by_key(|&(i, j)| ((i * 7 + j * 3).rem_euclid(5), i, j));
    orders.push(squares);
    let mut maps = vec![whole.clone()];
    for order in orders {
        let mut m = whole.clone();
        for sq in order {
            let again = vec![(sq, open.cut_square(sq.0, sq.1).pieces)];
            m.replace_squares(g, 1, again, &|_| None).expect("replaced");
        }
        maps.push(m);
    }
    for (k, m) in maps.iter().enumerate() {
        for (p, sq) in expect {
            let at = Vec3::new(p[0] * 1000, 0, p[1] * 1000);
            for found in [m.spot(g, at), m.spot_near(g, at, AT_EDGE)] {
                let found = found.unwrap_or_else(|| panic!("map {k}: {p:?} is found"));
                assert_eq!(m.patch_of(found.piece).square, Some(sq), "map {k}: {p:?}");
                assert_eq!([found.at[0], found.at[2]], p, "map {k}");
            }
        }
    }
}

/// Ground cut away on both sides of a line is found from neither.
#[test]
fn a_point_on_a_line_with_no_ground_on_either_side_is_refused() {
    let (near, far) = (SQUARE - 3_000, SQUARE + 3_000);
    let im = world(&[[near, near, far, far]], None, None);
    let (map, surface, g) = ground(&im);
    for p in [
        [LINE, LINE],
        [LINE, LINE - 2_000_000],
        [LINE - 2_000_000, LINE],
        // Past the ground's outer corner and edges.
        [3 * LINE, 0],
        [3 * LINE, 3 * LINE],
        [2 * LINE + 1_000_000, LINE],
    ] {
        let at = Vec3::new(p[0], 0, p[1]);
        assert!(!surface.holds(p), "{p:?}");
        assert!(map.spot(g, at).is_none(), "{p:?}");
        assert!(map.spot_near(g, at, AT_EDGE).is_none(), "{p:?}");
    }
}

/// `bytes` in base 64, as the facts give a tile's.
fn b64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            if k <= c.len() {
                s.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// 4 by 4 squares of terrain from -32 m to 32 m, flat at 0 but under its ponds (each `[x0, z0, x1, z1]` m, its level
/// -0.2 m): a wading one is at most 0.3 m deep, a swimming one deeper.
fn ponds(list: &[([i32; 4], Ground)]) -> Import {
    let height = |x: i32, z: i32| -> i32 {
        list.iter()
            .find(|([x0, z0, x1, z1], _)| x > *x0 && x < *x1 && z > *z0 && z < *z1)
            .map_or(0, |(_, g)| if *g == Ground::Water { -12_000 } else { -600 })
    };
    let mut tiles = Vec::new();
    for tz in -2..2 {
        for tx in -2..2 {
            let mut heights = Vec::new();
            for j in 0..=16 {
                for i in 0..=16 {
                    heights.extend_from_slice(&height(tx * 16 + i, tz * 16 + j).to_le_bytes());
                }
            }
            tiles.push(format!(
                r#"{{"tx": {tx}, "tz": {tz}, "heights": "{}", "classes": "{}"}}"#,
                b64(&heights),
                b64(&[0u8; 256])
            ));
        }
    }
    let mut places = vec![
        r#"{"id": "park", "of": "area", "kind": "park", "name": "park",
            "polygon": [[-32000, -32000], [31999, -32000], [31999, 31999], [-32000, 31999]]}"#
            .to_owned(),
    ];
    for (k, ([x0, z0, x1, z1], _)) in list.iter().enumerate() {
        let [a, b, c, d] = [x0, z0, x1, z1].map(|v| v * 1000);
        places.push(format!(
            r#"{{"id": "pond{k}.water", "of": "water", "kind": "pond", "name": "pond", "level": -200,
            "polygon": [[{a}, {b}], [{c}, {b}], [{c}, {d}], [{a}, {d}]]}}"#
        ));
    }
    let text = format!(
        r#"{{"format": "souls/import-eden/1", "kinds": [], "things": [], "doors": [], "places": [{}],
        "bake": {{}}, "byRef": {{}}, "ground": {{"tileM": 16, "tiles": [{}]}}}}"#,
        places.join(", "),
        tiles.join(", ")
    );
    import_eden::load(&text).expect("the ponds load")
}

/// What a pond test asks: its name, the point (mm), the pond before the line and those past it (m), and the squares
/// the two are in.
type Pond = (
    &'static str,
    [i64; 2],
    [i32; 4],
    Vec<[i32; 4]>,
    (i32, i32),
    (i32, i32),
);

/// On a line, a body is found in the first square whose ground there it may stand on: what it cannot use past the line
/// (water, wading ground) never hides what it can before it, and what it can use past the line is still found first.
#[test]
fn a_body_is_found_on_the_ground_it_may_stand_on_whatever_lies_past_the_line() {
    let kinds = [Ground::Dry, Ground::Wading, Ground::Water];
    let masks: [(&str, Mask); 4] = [
        ("walks", HANDS),
        ("wades", HANDS | WADE),
        ("swims", HANDS | SWIM),
        ("wades and swims", ALL),
    ];
    let mut out = Vec::new();
    for before in kinds {
        for past in kinds {
            // A line in x, a line in z, and a corner with `before` in the last square looked in and `past` in the
            // three others.
            let shapes: [Pond; 3] = [
                (
                    "x",
                    [16_000, 5_500],
                    [10, 2, 16, 9],
                    vec![[16, 2, 22, 9]],
                    (0, 0),
                    (1, 0),
                ),
                (
                    "z",
                    [5_500, 16_000],
                    [2, 10, 9, 16],
                    vec![[2, 16, 9, 22]],
                    (0, 0),
                    (0, 1),
                ),
                (
                    "corner",
                    [16_000, 16_000],
                    [10, 10, 16, 16],
                    vec![[16, 10, 22, 16], [10, 16, 16, 22], [16, 16, 22, 22]],
                    (0, 0),
                    (1, 1),
                ),
            ];
            for (what, p, first, rest, sq0, sq1) in shapes {
                let mut list = Vec::new();
                if before != Ground::Dry {
                    list.push((first, before));
                }
                if past != Ground::Dry {
                    list.extend(rest.iter().map(|r| (*r, past)));
                }
                let im = ponds(&list);
                let g = im.nodes["ground"];
                let map = Map::build(&im.tree, g, &|_| 1).expect("the map");
                let at = Vec3::new(p[0] * 1000, 0, p[1] * 1000);
                for (body, has) in masks {
                    let want = if may_stand(past, has) {
                        Some((sq1, past))
                    } else if may_stand(before, has) {
                        Some((sq0, before))
                    } else {
                        None
                    };
                    let got = map.spot_for(g, at, has).map(|s| {
                        let sq = map.patch_of(s.piece).square.expect("a square");
                        (sq, map.piece(s.piece).ground)
                    });
                    if got != want {
                        out.push(format!(
                            "{what}: {before:?} before, {past:?} past, a body that {body}: {got:?}, not {want:?}"
                        ));
                    }
                }
                // `spot_near` finds dry ground only, as before: here, the dry ground that holds the point, if any.
                let near = map
                    .spot_near(g, at, AT_EDGE)
                    .map(|s| map.piece(s.piece).ground);
                let dry = (before == Ground::Dry || past == Ground::Dry).then_some(Ground::Dry);
                if near != dry {
                    out.push(format!(
                        "{what}: {before:?} before, {past:?} past: near {near:?}, not {dry:?}"
                    ));
                }
            }
        }
    }
    assert!(out.is_empty(), "{out:#?}");
}

/// On a line, ground before it counts as near only within the grid's rounding (1 mm), however far the caller's
/// tolerance reaches: ground that ends further off, with none past the line, is not near. Both are measured from the
/// point to its millimetre, as before.
#[test]
fn ground_before_a_line_is_near_only_within_the_grids_rounding() {
    let make = |s: i64| world(&[block(SQUARE, 2_000, 6_000, s)], None, None);
    let at = [SQUARE, 5_000];
    let (flush, _) = flush(make, at, (0, 0), (1, 0));
    for k in [1, 2, 3, 19, 20, 21, 40] {
        // The block, from `k` mm before the line.
        let (map, surface, g) = ground(&make(flush - k));
        let p = Vec3::new(LINE, 0, 5_000_000);
        assert!(!surface.holds([p.x, p.z]));
        assert!(map.spot(g, p).is_none(), "{k} mm: on it");
        let near = map.spot_near(g, p, AT_EDGE).map(|s| s.at);
        println!("ground ends {k} mm before the line: near {near:?}");
        assert_eq!(near, (k <= 1).then_some([SQUARE - k, 0, 5_000]));
        // Whatever reach is asked for: past 1 mm, the ground before the line is never the answer.
        for tol in [1, 2, AT_EDGE, 1_200, 6_000, 20_000] {
            let s = map.spot_near(g, p, tol);
            let before = s.is_some_and(|s| map.patch_of(s.piece).square == Some((0, 0)));
            assert_eq!(before, k <= 1, "{k} mm off, a reach of {tol} mm: {s:?}");
        }
    }
}

/// How far from a held point's millimetre the point [`Map::spot_near`] returns may be on one axis and on the other, mm:
/// it is matched at most 1 mm off, on one axis only (`sim::routes`' own test and its `LINE_OFF`), then moved onto the
/// piece a millimetre on each axis at a time, three times at most. A different limit from the match's, and the same
/// away from lines.
const RETURNED: [i64; 2] = [1 + 3, 3];

/// What the map answers for held points by slanted edges: how many there are, how many are on no piece once rounded,
/// and the furthest returned from its millimetre, mm².
#[derive(Default, Debug)]
struct Slanted {
    edges: usize,
    held: usize,
    off_spot: usize,
    most: i64,
}

impl Slanted {
    /// Asks every 100 µm for 1.5 mm round `at` (mm), of the points `only` picks (µm).
    fn round(&mut self, im: &Import, at: &[[i64; 2]], only: impl Fn([i64; 2]) -> bool) {
        let (map, surface, g) = ground(im);
        for c in at {
            self.edges += 1;
            for (i, j) in (-15..=15).flat_map(|i| (-15..=15).map(move |j| (i, j))) {
                let q = [c[0] * 1_000 + i * 100, c[1] * 1_000 + j * 100];
                if !only(q) || !surface.holds(q) {
                    continue;
                }
                self.held += 1;
                let p = Vec3::new(q[0], 0, q[1]);
                let near = map
                    .spot_near(g, p, AT_EDGE)
                    .unwrap_or_else(|| panic!("{q:?} µm is not found"));
                self.off_spot += usize::from(map.spot(g, p).is_none());
                let mm = q.map(|v| (v + 500) / 1_000);
                let d = [(near.at[0] - mm[0]).abs(), (near.at[2] - mm[1]).abs()];
                let (more, less) = (d[0].max(d[1]), d[0].min(d[1]));
                assert!(more <= RETURNED[0] && less <= RETURNED[1], "{q:?}: {d:?}");
                self.most = self.most.max(d[0] * d[0] + d[1] * d[1]);
                // It is on its piece, and the mover holds it.
                let on = [near.at[0], near.at[2]];
                assert_eq!(map.off_piece(near.piece, on), 0, "{q:?}: {near:?}");
                assert!(surface.holds(on.map(|v| v * 1_000)), "{q:?}: {near:?}");
                for tol in [1, 1_200, 20_000] {
                    assert_eq!(map.spot_near(g, p, tol), Some(near), "{q:?}, {tol} mm");
                }
            }
        }
    }
}

/// Every point the mover holds by a slanted edge is found, asked with a reach of 1 mm (its match), and the point
/// returned is ground the mover holds within [`RETURNED`] of it. On a line: a block past it, and boxes past it turned
/// by many angles, a corner of each reaching over the line, so that the ground before the line widens away from it and
/// a held point beside the corner can round to the line off that ground; asked where an edge of that ground meets the
/// line. And well inside a square, as on main: boxes turned as much, asked at the corners of the ground round them.
#[test]
fn a_held_point_by_a_slanted_edge_is_found_and_returned_on_the_ground() {
    let make = |s: i64| world(&[block(SQUARE, 2_000, 6_000, s)], None, None);
    let (flush, _) = flush(make, [SQUARE, 5_000], (0, 0), (1, 0));
    let corners = |im: &Import, pick: &dyn Fn([i64; 2]) -> bool| -> Vec<[i64; 2]> {
        let open = OpenGround::of(&im.tree, im.nodes["ground"], HUMAN_RADIUS).expect("the ground");
        let all = open.cut_square(0, 0).pieces;
        let all = all.iter().flat_map(|p| p.outline.iter().flatten());
        let all = all.map(|v| [i64::from(v[0]), i64::from(v[2])]);
        let set: std::collections::BTreeSet<[i64; 2]> = all.filter(|&c| pick(c)).collect();
        set.into_iter().collect()
    };
    let (mut inside, mut on_line) = (Slanted::default(), Slanted::default());
    for turn in (1..90).step_by(4) {
        for dx in [0, 137, 411] {
            let im = with_turned(flush, [8_000 + dx, 5_000], turn * 1_000);
            let at = corners(&im, &|c| {
                (6_000..10_500).contains(&c[0]) && (3_000..7_000).contains(&c[1])
            });
            inside.round(&im, &at, |_| true);
        }
    }
    println!("well inside a square, as on main: {inside:?}");
    for turn in (1..90).step_by(4) {
        for dx in [0, 137, 411] {
            let im = with_turned(flush, [16_400 + dx, 5_000], turn * 1_000);
            let at = corners(&im, &|c| c[0] == SQUARE && (2_500..7_500).contains(&c[1]));
            on_line.round(&im, &at, |q| (LINE - 500..=LINE).contains(&q[0]));
        }
    }
    println!("on a line: {on_line:?}");
    assert!(inside.off_spot > 0 && on_line.off_spot > 0, "some need it");
}

/// A wall a metre thick that a line runs through, its middle past the line: a point on the line inside it lies nearer
/// the ground before the wall than the ground past it. Asked with a long reach, the point is still found past the line,
/// on its own square's side, never across the wall.
#[test]
fn a_long_reach_never_takes_ground_across_a_wall_on_a_line() {
    let im = world(&[[SQUARE - 100, -10_000, SQUARE + 900, 14_000]], None, None);
    let (map, surface, g) = ground(&im);
    let p = Vec3::new(LINE, 0, 5_000_000);
    assert!(!surface.holds([p.x, p.z]));
    assert!(map.spot_near(g, p, AT_EDGE).is_none());
    // The ground past the wall: 900 mm of wall and the 341 mm the ground is cut back from it. Before it: 441 mm.
    for (tol, found) in [(1_200, None), (6_000, Some(1_241)), (20_000, Some(1_241))] {
        let s = map.spot_near(g, p, tol);
        let got = s.map(|s| (map.patch_of(s.piece).square, s.at[0] - SQUARE));
        println!("{tol} mm: {got:?}");
        assert_eq!(got, found.map(|off| (Some((1, 0)), off)), "{tol} mm");
    }
}

/// A floor is one patch, never cut in squares: the same points of it, on multiples of 16 m too, are found in its own
/// pieces and nowhere else.
#[test]
fn a_floor_is_looked_for_in_its_own_patch_only() {
    let im = world(&[], Some([-4_000, -4_000, 20_000, 20_000]), None);
    let (map, _, g) = ground(&im);
    let floor = im.nodes["e_house/floor-0"];
    for p in [
        [0, 0],
        [SQUARE, SQUARE],
        [SQUARE, 5_000],
        [5_000, 0],
        [0, 7_000],
    ] {
        let at = Vec3::new(p[0] * 1000, 0, p[1] * 1000);
        for found in [map.spot(floor, at), map.spot_near(floor, at, AT_EDGE)] {
            let found = found.unwrap_or_else(|| panic!("{p:?} on the floor"));
            let patch = map.patch_of(found.piece);
            assert_eq!((patch.node, patch.square), (floor, None), "{p:?}");
        }
        assert!(
            map.spot(g, at).is_none(),
            "{p:?}: not the open ground under it"
        );
        assert!(map.spot_near(g, at, AT_EDGE).is_none(), "{p:?}");
    }
}

/// Walks `who`, standing at `from`, to `to`: where it ended, or how it was refused.
fn walk(t: &mut Town, n: u64, from: Vec3, to: Vec3) -> Result<Vec3, String> {
    let g = t.ground;
    let who = id(n);
    let mut r = Runner::new(50_000);
    let b = stand(t, who, g, from);
    common::send(&mut r, b, 1_400_000, Target::new(g, to), id(9_000 + n)).map_err(|e| e.detail)?;
    for _ in 0..2_000 {
        r.tick(t).map_err(|e| e.detail)?;
        if let Some((_, how)) = r.ended.get(&who) {
            let at = r.controller.body(who).expect("the body").pose.position;
            return match how {
                replica::host::Progress::Done => Ok(at),
                other => Err(format!("{other:?} at {at:?}")),
            };
        }
    }
    Err("still going".into())
}

#[test]
fn walks_start_and_end_on_the_edge_line() {
    let (mut t, _) = town_of(world(&[], None, None), b"square-edge");
    let (e, m, mid) = (2 * LINE, 5_000_000, Vec3::new(20_000_000, 0, 20_000_000));
    let mut out = Vec::new();
    for (n, p) in [
        [e, m],
        [m, e],
        [e, e],
        [e - 1, m],
        [e - 500, m],
        [m, e - 500],
        [e - 500, e - 500],
    ]
    .into_iter()
    .enumerate()
    {
        let p = Vec3::new(p[0], 0, p[1]);
        let n = n as u64 * 2 + 1;
        let (off, on) = (walk(&mut t, n, p, mid), walk(&mut t, n + 1, mid, p));
        println!("{p:?}: from it {off:?}, to it {on:?}");
        if !matches!(off, Ok(at) if common::dist(at, mid) <= 300_000) {
            out.push(format!("from {p:?}: {off:?}"));
        }
        if !matches!(on, Ok(at) if common::dist(at, p) <= 300_000) {
            out.push(format!("to {p:?}: {on:?}"));
        }
    }
    assert!(out.is_empty(), "{out:#?}");
}

/// Runs `legs` for a new body `n` standing at `from` on `node`: each tick's point, and how the walk ended. Every point
/// is ground the mover holds, and nothing is refused.
fn run_legs(t: &mut Town, n: u64, node: Id, from: Vec3, legs: &[Leg]) -> Vec3 {
    let who = id(n);
    let mut r = Runner::new(50_000);
    let body = stand(t, who, node, from);
    r.add_body(common::humanoid(), body).expect("added");
    r.start(who, common::route(legs, 1_400_000, 50_000))
        .expect("started");
    for _ in 0..2_000 {
        r.tick(t).expect("a tick");
        assert!(r.refused.is_empty(), "{:?}", r.refused);
        let at = r.controller.body(who).expect("the body").pose.position;
        assert!(
            t.surfaces[&node].holds([at.x, at.z]),
            "off the ground: {at:?}"
        );
        if let Some((_, how)) = r.ended.get(&who) {
            assert!(matches!(how, Progress::Done), "{how:?} at {at:?}");
            return at;
        }
    }
    panic!("still going");
}

fn via(stops: &[[i64; 2]]) -> Way {
    Way {
        shape: Shape::Via(stops.iter().map(|p| Stop::Point(*p)).collect()),
    }
}

/// A stop up to half a millimetre off the ground, which the map finds at its millimetre and the mover does not hold:
/// the walk goes by that millimetre, its points say so, and the rest of it starts there, as if it had been asked for
/// itself. Beside a block past a line and one before it, and past and before an edge on no line, on x and on z. A
/// stop the mover holds is not moved.
#[test]
fn a_walk_by_a_point_the_map_rounds_onto_the_ground_goes_by_that_millimetre() {
    let home = Vec3::new(-10_000_000, 0, -10_000_000);
    let mut n = 500;
    for swap in [false, true] {
        let turn = |p: [i64; 2]| if swap { [p[1], p[0]] } else { p };
        let boxed = |x0: i64, x1: i64| {
            let ([a, b], [c, d]) = (turn([x0, 2_000]), turn([x1, 8_000]));
            world(&[[a, b, c, d]], None, None)
        };
        // Each block, and which side of the ground's edge the ground lies: -1 before it, 1 past it. The last two end
        // the ground on a whole millimetre that is on no line.
        for (what, im, side, on_line) in [
            ("a block past a line", boxed(16_341, 22_341), -1, true),
            ("a block before a line", boxed(9_659, 15_659), 1, true),
            ("a block past no line", boxed(5_341, 9_341), -1, false),
            ("a block before no line", boxed(2_659, 6_659), 1, false),
        ] {
            let (mut t, _) = town_of(im, b"square-edge-way");
            let g = t.ground;
            // The ground's last millimetre beside the block, walking towards it.
            let holds = |t: &Town, x: i64| t.surfaces[&g].holds(turn([x * 1_000, 5_000_000]));
            let from: i64 = if side < 0 { 1_000 } else { 25_000 };
            let edge = (1..30_000)
                .map(|k| from - k * side)
                .take_while(|&x| holds(&t, x))
                .last()
                .expect("ground");
            println!("{what}, swapped {swap}: the ground's edge is at {edge} mm");
            assert_eq!(edge % SQUARE == 0, on_line, "{what}: {edge} mm");
            let at = |um: i64| turn([edge * 1_000 + um, 5_000_000]);
            let (q, beyond) = (at(0), turn([edge * 1_000 + side * 1_000_000, 5_000_000]));
            // Off the ground by as much as rounds back onto it, half a millimetre away from zero.
            let offs = if side < 0 { [1, 499] } else { [-1, -500] };
            let mut body = stand(&t, id(400), g, home);
            for um in offs {
                let p = at(um);
                assert!(!t.surfaces[&g].holds(p), "{what}: {p:?} is off the ground");
                n += 1;
                body.id = id(n);
                let (legs, pts) = t
                    .plan_way(&body, &via(&[p]), None)
                    .unwrap_or_else(|e| panic!("{what}, {um} µm: {}: {}", e.name, e.detail));
                let v = Vec3::new(q[0], 0, q[1]);
                assert_eq!((&pts.points, &pts.on), (&vec![v], &vec![(g, v)]));
                assert_eq!(legs.last().map(|l| l.to), Some(v), "where the walk goes");
                let end = run_legs(&mut t, n, g, home, &legs);
                println!("{what}, {um} µm off the edge: by {v:?}, ended {end:?}");
                assert!(common::dist(end, v) <= 400_000, "{end:?}");
                // On to another point, and as the goal: the same walk as one asked for the millimetre itself.
                for (stops, like) in [
                    ([p, beyond], [q, beyond]),
                    ([beyond, p], [beyond, q]),
                    ([p, p], [q, q]),
                ] {
                    let one = t.plan_way(&body, &via(&stops), None);
                    let other = t.plan_way(&body, &via(&like), None);
                    assert_eq!(one.expect("planned"), other.expect("planned"), "{stops:?}");
                }
                let (way, goal) = (via(&[beyond]), |p: [i64; 2]| Some(Vec3::new(p[0], 0, p[1])));
                let one = t.plan_way(&body, &way, goal(p)).expect("planned");
                assert_eq!(one, t.plan_way(&body, &way, goal(q)).expect("planned"));
                assert_eq!(one.0.last().map(|l| l.to), Some(v), "the goal");
            }
            // Held stops are walked to as asked.
            for um in [0, side, side * 499, side * 500, side * 1_000] {
                let p = at(um);
                assert!(t.surfaces[&g].holds(p), "{what}: {p:?}");
                let (legs, pts) = t.plan_way(&body, &via(&[p]), None).expect("planned");
                let v = Vec3::new(p[0], 0, p[1]);
                assert_eq!((pts.points, pts.on), (vec![v], vec![(g, v)]));
                assert_eq!(legs.last().map(|l| l.to), Some(v));
            }
            // Further off than the map rounds, a goal is refused as before: no ground is there.
            let off = at(-side * 1_000);
            let e = t
                .plan_way(&body, &via(&[beyond]), Some(Vec3::new(off[0], 0, off[1])))
                .expect_err("no ground there");
            assert_eq!(e.name, "destination-gone");
        }
    }
    // A stop with no ground anywhere near is refused as before.
    let (mut t, _) = town_of(world(&[], None, None), b"square-edge-way-off");
    let body = stand(&t, id(1), t.ground, home);
    let e = t
        .plan_way(&body, &via(&[[100_000_000, 0]]), None)
        .expect_err("no ground there");
    assert_eq!(e.name, "way-off-ground");
}

/// The same on a floor whose frame is moved and turned: the stop's millimetre is the floor's, and the point given in
/// the ground's frame is that one, not the one asked for.
#[test]
fn a_walk_by_a_point_the_map_rounds_onto_a_turned_floor_says_where_it_goes() {
    let r = "[[-3000, -3000], [3000, -3000], [3000, 3000], [-3000, 3000]]";
    let text = format!(
        r#"{{"format": "souls/import-eden/1",
        "kinds": [{{"ref": "t@1", "hash": "aa", "name": "core:t", "form": "point"}}],
        "things": [{{"id": "e_house", "def": "t@1", "ref": "t@1", "parent": null, "pose": [5123, 0, 4321, 30000],
          "world": [5123, 0, 4321, 30000], "scale_ppm": 1000000, "floors": [{{"level": 0, "y": 0, "polygon": {r}}}],
          "rooms": [{{"id": "room", "name": "Room", "floor": 0, "pose": [0, 0, 0, 0], "height": 2400,
          "polygon": {r}}}]}}], "doors": [], "places": [{{"id": "park", "of": "area", "kind": "park", "name": "park",
          "polygon": [[-32000, -32000], [31999, -32000], [31999, 31999], [-32000, 31999]]}}],
        "bake": {{}}, "byRef": {{"t@1": 1}},
        "ground": {{"tileM": 2, "tiles": [{{"tx": 0, "tz": 0, "heights": "{}", "classes": "AAAAAA=="}}]}}}}"#,
        "A".repeat(48)
    );
    let im = import_eden::load(&text).expect("the house loads");
    let (mut t, _) = town_of(im, b"square-edge-way-floor");
    let g = t.ground;
    let floor = *t.surfaces.keys().find(|&&k| k != g).expect("its floor");
    let edge = (0..10_000)
        .take_while(|&x| t.surfaces[&floor].holds([x * 1_000, 0]))
        .last()
        .expect("floor");
    let of = |t: &Town, n: Id| t.tree.handle(n).expect("a node");
    let x = xform_to(&t.tree, of(&t, floor), of(&t, g)).expect("the floor's frame");
    let asked = x
        .point(Vec3::new(edge * 1_000 + 400, 0, 0))
        .expect("a point");
    println!("the floor's edge is at {edge} mm; asked {asked:?} in the ground's frame, {x:?}");
    let start = Vec3::ZERO;
    let body = stand(&t, id(1), floor, start);
    let stop = via(&[[asked.x, asked.z]]);
    let (legs, pts) = t
        .plan_way(&body, &stop, None)
        .unwrap_or_else(|e| panic!("{}: {}", e.name, e.detail));
    let (node, on) = pts.on[0];
    assert_eq!((node, on.x, on.z), (floor, edge * 1_000, 0));
    let world = x.point(on).expect("a point");
    assert_eq!(pts.points, vec![Vec3::new(world.x, 0, world.z)]);
    assert!((300..=500).contains(&common::dist(pts.points[0], Vec3::new(asked.x, 0, asked.z))));
    assert_eq!(legs.last().map(|l| l.to), Some(on));
    let end = run_legs(&mut t, 2, floor, start, &legs);
    assert!(
        common::dist(end, Vec3::new(on.x, end.y, on.z)) <= 400_000,
        "{end:?}"
    );
}

/// Births whose rings reach the edge line (8 m from the entry): each is born where a walk can leave from.
#[test]
fn a_birth_on_the_edge_line_can_walk_off_it() {
    let (mut t, _) = town_of(world(&[], None, None), b"square-edge-birth");
    let g = t.ground;
    let e = 2 * LINE;
    let at = Vec3::new(e - 8_000_000, 0, 0);
    t.set_entry(at);
    let entry = id(900);
    let ring = Ring {
        entries: BTreeMap::from([(entry, (g, at))]),
        radius: 1_000_000,
        gap: 1_000_000,
        rings: 8,
    };
    let mut runner = Runner::new(50_000);
    let mut life = Life::new(Scope([9; 16]), 200);
    for n in 1..=110 {
        life.ask(Birth {
            soul: id(n),
            entry,
            asked: 0,
        })
        .expect("asked");
    }
    let mut born = Vec::new();
    for k in 1..=40 {
        born.extend(life.tick_built(
            k * 50_000,
            &mut runner,
            &t,
            &ring,
            &common::humanoid(),
            &|_| Build::STANDARD,
        ));
    }
    let on: Vec<(usize, Vec3)> = born
        .iter()
        .enumerate()
        .map(|(k, b)| {
            (
                k + 1,
                runner.controller.body(b.body).expect("born").pose.position,
            )
        })
        .filter(|(_, p)| p.x >= e - 500)
        .collect();
    println!("{} born; on the edge line: {on:?}", born.len());
    assert!(!on.is_empty(), "a birth lands on the line");
    let v = t.view();
    for (k, p) in on {
        assert!(
            v.stand_reached(g, at, (g, p)).is_some(),
            "birth {k}, at {p:?}: no walk leaves from there"
        );
    }
}

/// The empty template (E105) itself: its ground ends at 128 m, on a square's line. A body on either far edge or the
/// corner, or within the half millimetre that rounds onto it, walks off and back.
#[test]
fn a_body_on_the_empty_templates_edge_line_walks_off_it_and_back() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(format!("{root}/worlds/templates/empty/facts.json"))
        .expect("the empty template's facts");
    let im = import_eden::load(&text).expect("the empty template loads");
    let (mut t, _) = town_of(im, b"square-edge-empty");
    let (e, m) = (8 * LINE, 120_000_000);
    let inland = Vec3::new(m, 0, m);
    for (n, p) in [[e, m], [m, e], [e, e], [e - 500, m], [m, e - 500]]
        .into_iter()
        .enumerate()
    {
        let p = Vec3::new(p[0], 0, p[1]);
        let n = 2 * n as u64 + 1;
        let off = walk(&mut t, n, p, inland).unwrap_or_else(|e| panic!("from {p:?}: {e}"));
        let on = walk(&mut t, n + 1, inland, p).unwrap_or_else(|e| panic!("to {p:?}: {e}"));
        println!("{p:?}: off to {off:?}, back to {on:?}");
        assert!(common::dist(off, inland) <= 300_000, "{p:?}: {off:?}");
        assert!(common::dist(on, p) <= 300_000, "{p:?}: {on:?}");
    }
}

/// A step aside goes where the mover says is ground, so it may go to the line itself.
#[test]
fn a_step_aside_to_the_edge_line_can_walk_back() {
    let (mut t, _) = town_of(world(&[], None, None), b"square-edge-aside");
    let g = t.ground;
    let e = 2 * LINE;
    // A walker's line along the edge, `CLEAR` inside it; a still body a hair outside that line, so it steps outward.
    let line = (
        Vec3::new(e - CLEAR, 0, 0),
        Vec3::new(e - CLEAR, 0, 3_000_000),
    );
    let still = Vec3::new(e - CLEAR + 1_000, 0, 1_000_000);
    let to = aside(&t, g, still, line, &[]);
    println!("stepped aside to {to:?}, the edge at {e}");
    let to = to.expect("a step aside");
    assert_eq!(to.x, e, "onto the line");
    // The world carries it there, as worldd's `make_way` does.
    let who = id(50);
    let mut r = Runner::new(50_000);
    let body = stand(&t, who, g, still);
    r.add_body(common::humanoid(), body).expect("added");
    let track = Track {
        link: None,
        line: vec![to],
        speed: 1_400_000,
        to: g,
        arrive: None,
        hold: false,
    };
    r.controller.carry(who, track).expect("carried");
    for _ in 0..100 {
        r.tick(&mut t).expect("a tick");
        if !r.controller.carried(who) {
            break;
        }
    }
    let ended = r.controller.body(who).expect("the body").pose.position;
    println!("carried there: {ended:?}");
    assert_eq!(ended, to, "it stands on the line");
    let back = walk(&mut t, 1, ended, still);
    println!("and back: {back:?}");
    assert!(back.is_ok(), "{back:?}");
}

/// A body moved straight out by the mover (what carries a body pushed or stepped along a line) stops on the line.
#[test]
fn the_mover_stops_a_body_moved_outward_on_the_line() {
    let im = world(&[], None, None);
    let (map, surface, g) = ground(&im);
    let e = 2 * LINE;
    let frame = Frame {
        node: g,
        slot: None,
    };
    let start = Vec3::new(e - 30_000, 0, 5_000_000);
    let mut b = surface
        .place(id(1), frame, start, Quat::IDENTITY)
        .expect("placed");
    let out = ControllerInput {
        velocity: Vec3::new(1_400_000, 0, 0),
        mode: Mode::Surface,
    };
    surface.step(&mut b, out, 50_000, 50_000).expect("a step");
    println!("moved outward: to {:?}", b.pose.position);
    assert_eq!(b.pose.position.x, e, "it stops on the line");
    assert!(
        map.spot_near(g, b.pose.position, AT_EDGE).is_some(),
        "and the map finds it there"
    );
}

/// Not a check of the fix (it passes without it), and not a check that a crowd arrives: one walker of the first round
/// does not, blocked by walkers that have stopped, with or without the fix: #5605, which the output names too.
/// What it checks is only that after 40 walkers crowd a point 0.3 m from the edge, every one of them, that one too, can
/// walk away. It runs the bare runner, without the ladder a world frees a stalled walker by.
#[test]
fn walkers_crowded_by_the_edge_can_walk_away_whether_or_not_each_arrived() {
    let (mut t, _) = town_of(world(&[], None, None), b"square-edge-crowd");
    let g = t.ground;
    let e = 2 * LINE;
    let mut r = Runner::new(50_000);
    let (mut on, mut furthest) = (std::collections::BTreeSet::new(), 0);
    for (round, to) in [
        Vec3::new(e - 300_000, 0, 0),
        Vec3::new(e - 14_000_000, 0, 0),
    ]
    .into_iter()
    .enumerate()
    {
        for n in 0..40u64 {
            let who = id(100 + n);
            let b = r.controller.body(who).copied().unwrap_or_else(|| {
                let (x, z) = ((n % 8) as i64, (n / 8) as i64);
                let at = Vec3::new(e - 10_000_000 + x * 800_000, 0, (z - 2) * 800_000);
                stand(&t, who, g, at)
            });
            let order = id(10_000 + 100 * round as u64 + n);
            common::send(&mut r, b, 1_400_000, Target::new(g, to), order).expect("sent");
        }
        for _ in 0..1_200 {
            r.tick(&mut t).expect("a tick");
            for n in 0..40 {
                let x = r
                    .controller
                    .body(id(100 + n))
                    .expect("a body")
                    .pose
                    .position
                    .x;
                furthest = furthest.max(x);
                if x >= e - 500 {
                    on.insert(n);
                }
            }
        }
        let stuck: Vec<_> = (0..40)
            .filter_map(|n| {
                let how = r.ended.get(&id(100 + n)).map(|(_, p)| format!("{p:?}"));
                (how.as_deref() != Some("Done")).then_some((n, how))
            })
            .collect();
        println!("round {round} (0: to the edge; 1: away): did not arrive (#5605): {stuck:?}");
        if round == 1 {
            assert!(stuck.is_empty(), "every walker leaves: {stuck:?}");
        }
    }
    println!("furthest {furthest} of {e}; on the line at some tick: {on:?}");
}

/// After the fix `sealed` is answered for a point on the line too: not sealed when a walk reaches it, sealed when it
/// is shut in (a birth never stands there).
#[test]
fn a_point_on_a_line_is_sealed_only_when_shut_in() {
    use sim::mover::Floors;
    let entry = Vec3::new(-20_000_000, 0, -20_000_000);
    let (mut t, _) = town_of(world(&[], None, None), b"square-edge-open");
    t.set_entry(entry);
    let g = t.ground;
    for p in [
        [2 * LINE, 0],
        [2 * LINE, 2 * LINE],
        [2 * LINE - 500, 5_000_000],
    ] {
        let p = Vec3::new(p[0], 0, p[1]);
        assert!(t.view().stand_reached(g, p, (g, entry)).is_some(), "{p:?}");
        assert!(!t.sealed(g, p, Build::STANDARD), "{p:?}: reached");
    }
    // Ground before the line x = 16 m shut in by blocks on its other three sides, and a block past the line.
    let make = |s: i64| {
        world(
            &[
                [10_000, 1_000, 11_000, 9_000],
                [10_000, 1_000, 18_000, 2_000],
                [10_000, 8_000, 18_000, 9_000],
                [SQUARE + s, 1_000, 20_000, 9_000],
            ],
            None,
            None,
        )
    };
    let (s, im) = flush(make, [SQUARE, 5_000], (0, 0), (1, 0));
    println!("shut in: the block past the line starts {s} mm past it");
    let (mut t, _) = town_of(im, b"square-edge-shut");
    t.set_entry(entry);
    for p in [
        [LINE, 5_000_000],
        [LINE - 500, 5_000_000],
        [LINE - 1_000_000, 5_000_000],
    ] {
        let p = Vec3::new(p[0], 0, p[1]);
        assert!(t.surfaces[&t.ground].holds([p.x, p.z]), "{p:?}: ground");
        assert!(t.sealed(t.ground, p, Build::STANDARD), "{p:?}: shut in");
    }
}
