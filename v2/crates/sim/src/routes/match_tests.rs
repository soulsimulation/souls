//! How far off its piece a point the mover holds may round, as the map matches it (#5594): [`LINE_OFF`]. Pieces of one
//! triangle, so every edge is met: flat, upright and slanted, and every corner, however sharp.

use super::*;

fn piece(v: [[i64; 2]; 3]) -> Option<Piece> {
    let v = match cross(v[0], v[1], v[2]) {
        0 => return None,
        c if c < 0 => [v[0], v[2], v[1]],
        _ => v,
    };
    let vertices: Vec<[i32; 3]> = v.map(|p| [p[0] as i32, 0, p[1] as i32]).to_vec();
    Some(Piece {
        outline: vec![vertices.clone()],
        vertices,
        triangles: vec![[0, 1, 2]],
        ground: Ground::Dry,
    })
}

/// Whether a point of the triangle `v` rounds to the millimetre `p`: the two meet, its box's sides (half a millimetre
/// off) included. Exact: in half millimetres, no line along a side of either parts them.
fn rounds_to(v: [[i64; 2]; 3], p: [i64; 2]) -> bool {
    let t = v.map(|c| [2 * c[0], 2 * c[1]]);
    let b = [[-1, -1], [1, -1], [1, 1], [-1, 1]].map(|d| [2 * p[0] + d[0], 2 * p[1] + d[1]]);
    let side = |k: usize| {
        let (a, c) = (t[k], t[(k + 1) % 3]);
        [a[1] - c[1], c[0] - a[0]]
    };
    [[1, 0], [0, 1], side(0), side(1), side(2)]
        .into_iter()
        .all(|n| {
            let on = |q: &[i64; 2]| q[0] * n[0] + q[1] * n[1];
            let (tl, th) = (t.iter().map(on).min(), t.iter().map(on).max());
            let (bl, bh) = (b.iter().map(on).min(), b.iter().map(on).max());
            tl <= bh && bl <= th
        })
}

/// The squared match distance of each of `points` that a point of the triangle rounds to, and how many there are.
fn most(v: [[i64; 2]; 3], points: impl Iterator<Item = [i64; 2]>) -> (i64, u64) {
    let Some(pc) = piece(v) else { return (0, 0) };
    let bounds = bounds_of(&pc);
    let (mut far, mut n) = (0, 0);
    for p in points.filter(|&p| rounds_to(v, p)) {
        let (_, d2, _) = gap_in(&pc, &bounds, p);
        assert!(d2 <= sq(LINE_OFF), "{v:?}: {p:?} is {d2} mm² off");
        (far, n) = (far.max(d2), n + 1);
    }
    (far, n)
}

fn near(c: [i64; 2], r: i64) -> impl Iterator<Item = [i64; 2]> {
    (-r..=r).flat_map(move |x| (-r..=r).map(move |z| [c[0] + x, c[1] + z]))
}

#[test]
fn a_held_point_is_matched_within_line_off_of_any_small_piece() {
    // Every triangle with a corner at the origin and the others within 5 mm of it, and every point round them.
    let (mut far, mut n, mut straight) = (0, 0, 0);
    for b in near([0, 0], 5) {
        for c in near([0, 0], 5) {
            let v = [[0, 0], b, c];
            let (d2, k) = most(v, near([0, 0], 7));
            (far, n) = (far.max(d2), n + k);
            // With a flat and an upright side, only the slanted one can need any.
            if d2 > 0 && (b[1] == 0 && c[0] == 0 || b[0] == 0 && c[1] == 0) {
                straight += 1;
            }
        }
    }
    println!(
        "{n} points, the furthest matched {far} mm² off; {straight} of them by a right angle's slant"
    );
    assert_eq!(far, 1, "some need the whole limit");
    // Flat and upright edges alone need none: a piece of two triangles, its sides on both axes.
    let [a, b, c, d] = [[0, 0], [5, 0], [5, 3], [0, 3]];
    let (one, two) = (piece([a, b, c]).unwrap(), piece([a, c, d]).unwrap());
    let mut held = 0;
    for p in near([0, 0], 8) {
        if rounds_to([a, b, c], p) || rounds_to([a, c, d], p) {
            held += 1;
            assert_eq!(gap(&one, p).1.min(gap(&two, p).1), 0, "{p:?}");
        }
    }
    assert_eq!(held, 6 * 4, "its own millimetres and no others");
}

#[test]
fn a_held_point_is_matched_within_line_off_of_pieces_up_to_a_squares_size() {
    // Triangles as large as a square, and needles along their sides, with the points round places along each side and
    // each corner: drawn by a fixed generator.
    let mut s = 0x5594_u64;
    let mut draw = |m: i64| {
        s = s.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        (s >> 33) as i64 % m
    };
    let (mut far, mut n) = (0, 0);
    for k in 0..20_000 {
        let mut v = [(); 3].map(|()| [draw(SQUARE + 1), draw(SQUARE + 1)]);
        if k % 2 == 0 {
            // A needle: its third corner within 3 mm of its second.
            v[2] = [v[1][0] + draw(7) - 3, v[1][1] + draw(7) - 3];
        }
        for e in 0..3 {
            let (a, b) = (v[e], v[(e + 1) % 3]);
            for t in [0, draw(1_001), draw(1_001), draw(1_001)] {
                let at = [0, 1].map(|i| a[i] + (b[i] - a[i]) * t / 1_000);
                let (d2, m) = most(v, near(at, 2));
                (far, n) = (far.max(d2), n + m);
            }
        }
    }
    println!("{n} points, the furthest matched {far} mm² off");
    assert_eq!(far, 1, "some need the whole limit");
}
