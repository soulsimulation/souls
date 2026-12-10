//! Each shape's places (#6479): their order, their spacing, their space and their facing.

use super::*;
use std::collections::BTreeSet;

const R: i64 = 280_000;

/// The audience floor's: 6.4 m by 5 m, the slot's point half a pitch off the middle of the front row of eight, 0.5 m
/// inside its front edge.
fn audience() -> Space {
    Space {
        size: [6_400_000, 5_000_000],
        at: Vec3::new(-400_000, 0, -2_000_000),
        yaw: 180_000,
    }
}

fn rows_to(stage: [i64; 2]) -> Arrange {
    Arrange {
        shape: Shape::Rows,
        apart: Some(800_000),
        row: Some(1_000_000),
        facing: Facing::Toward(stage),
    }
}

/// How far `yaw` is from facing `to` from `from`, millidegrees.
fn off(yaw: i64, from: Vec3, to: [i64; 2]) -> i64 {
    let want = yaw_toward(to[0] - from.x, to[1] - from.z, 0).unwrap();
    let d = (yaw - want).rem_euclid(TURN);
    d.min(TURN - d)
}

fn check_room(all: &[(Vec3, i64)], space: Space) {
    let [w, d] = space.size;
    for (i, (a, _)) in all.iter().enumerate() {
        let p = Vec3::new(space.at.x + a.x, 0, space.at.z + a.z);
        assert!(
            p.x.abs() + R <= w / 2 && p.z.abs() + R <= d / 2,
            "place {i} {p:?} has its clearance in the space"
        );
        for (b, _) in &all[..i] {
            let (dx, dz) = (i128::from(a.x - b.x), i128::from(a.z - b.z));
            assert!(
                dx * dx + dz * dz >= i128::from(2 * R - 2).pow(2),
                "{a:?} and {b:?} a clearance apart"
            );
        }
    }
}

#[test]
fn rows_fill_the_front_row_from_its_middle() {
    let stage = [0, -6_000_000];
    let all = places(&rows_to(stage), 40, audience());
    assert_eq!(all.len(), 40, "five rows of eight");
    let row_of = |o: &Vec3| (o.z.abs() + 500_000) / 1_000_000;
    // Two bodies: side by side in the front row, 800 mm apart.
    let (a, b) = (all[0].0, all[1].0);
    assert_eq!(a, Vec3::ZERO, "the first place is the slot's point");
    assert_eq!(
        audience().at.x * 2 + a.x + b.x,
        0,
        "the two either side of the floor's middle"
    );
    assert_eq!((row_of(&a), row_of(&b)), (0, 0));
    assert_eq!((a.x - b.x).abs(), 800_000, "{a:?} {b:?}");
    assert!(a.z.abs() < 10 && b.z.abs() < 10, "on the front row's line");
    // Twenty: two rows of eight and half the third, each of them filled from its middle.
    let rows: Vec<i64> = all[..20].iter().map(|(o, _)| row_of(o)).collect();
    assert_eq!(rows, [[0; 8].as_slice(), &[1; 8], &[2; 4]].concat());
    let third: Vec<i64> = all[16..20]
        .iter()
        .map(|(o, _)| (audience().at.x + o.x).abs())
        .collect();
    assert!(
        third.iter().all(|x| *x <= 1_200_010),
        "the third row's middle four: {third:?}"
    );
    // Every one faces the stage within 5 degrees (to the millidegree, in fact).
    for (o, yaw) in &all {
        let here = Vec3::new(audience().at.x + o.x, 0, audience().at.z + o.z);
        assert!(off(*yaw, here, stage) <= 5_000, "{here:?} faces {yaw}");
    }
    check_room(&all, audience());
}

#[test]
fn rows_are_laid_along_the_slots_front_and_face_their_point() {
    // A slot turned to face +x (yaw 90 degrees) and a stage off to its right: the rows run along z, one behind another
    // toward -x, and every place faces the stage.
    let stage = [6_000_000, -1_600_000];
    let space = Space {
        size: [8_000_000, 8_000_000],
        at: Vec3::new(2_000_000, 0, 0),
        yaw: 90_000,
    };
    let all = places(&rows_to(stage), 12, space);
    assert_eq!(all.len(), 12);
    assert!(all[1].0.x.abs() < 10, "a row runs along z: {all:?}");
    let back = all.iter().map(|p| p.0.x).min().unwrap();
    assert!(
        (back + 1_000_000).abs() < 10,
        "the second row 1 m behind: {all:?}"
    );
    for (o, yaw) in &all {
        let here = Vec3::new(space.at.x + o.x, 0, space.at.z + o.z);
        assert!(off(*yaw, here, stage) <= 1, "{here:?} faces the stage");
    }
    check_room(&all, space);
}

#[test]
fn a_line_runs_back_from_its_head() {
    let a = Arrange {
        shape: Shape::Line,
        apart: Some(800_000),
        row: None,
        facing: Facing::Front,
    };
    let space = Space {
        size: [1_000_000, 6_000_000],
        at: Vec3::new(0, 0, 2_500_000),
        yaw: 0,
    };
    let all = places(&a, 5, space);
    let at: Vec<Vec3> = all.iter().map(|p| p.0).collect();
    assert_eq!(
        at,
        (0..5)
            .map(|k| Vec3::new(0, 0, -800_000 * k))
            .collect::<Vec<_>>()
    );
    assert!(
        all.iter().all(|p| p.1 == 0),
        "each faces the slot's way, the head's"
    );
    // Only what fits: 6 m holds 7 at 800 mm from a head 0.5 m inside the front.
    assert_eq!(places(&a, 20, space).len(), 7);
    check_room(&places(&a, 20, space), space);
}

#[test]
fn pairs_face_each_other() {
    let a = Arrange {
        shape: Shape::Pairs,
        apart: Some(900_000),
        row: Some(1_000_000),
        facing: Facing::Partner,
    };
    let space = Space {
        size: [4_000_000, 3_000_000],
        at: Vec3::new(0, 0, 500_000),
        yaw: 0,
    };
    let all = places(&a, 6, space);
    assert_eq!(all.len(), 6, "three pairs");
    for pair in all.chunks(2) {
        let [(p, py), (q, qy)] = [pair[0], pair[1]];
        assert_eq!(p.x, q.x, "a pair across one line");
        assert_eq!(p.z - q.z, 1_000_000, "row_mm apart");
        let pq = Vec3::new(space.at.x + q.x, 0, space.at.z + q.z);
        let pp = Vec3::new(space.at.x + p.x, 0, space.at.z + p.z);
        assert!(
            off(py, pp, [pq.x, pq.z]) <= 1 && off(qy, pq, [pp.x, pp.z]) <= 1,
            "face to face"
        );
    }
    // Pair by pair from the slot's point, which is the first place, then outward.
    assert_eq!(all[0].0, Vec3::ZERO);
    check_room(&all, space);
}

#[test]
fn grid_is_todays_with_its_point_first() {
    let a = Arrange::default();
    let space = Space {
        size: [5_400_000, 4_400_000],
        at: Vec3::ZERO,
        yaw: 180_000,
    };
    let all = places(&a, 24, space);
    assert_eq!(all[0], (Vec3::ZERO, 180_000));
    assert_eq!(all.len(), 24);
    assert!(
        all.iter().all(|p| p.1 == 180_000),
        "front: each the slot's way"
    );
    check_room(&all[1..], space);
    assert_eq!(place(&a, 3, 24, space), Some(all[3]));
    assert_eq!(place(&a, 24, 24, space), None);
}

#[test]
fn centre_faces_the_middle() {
    let a = Arrange {
        shape: Shape::Grid,
        apart: Some(900_000),
        row: None,
        facing: Facing::Centre,
    };
    let space = Space {
        size: [6_000_000, 6_000_000],
        at: Vec3::ZERO,
        yaw: 90_000,
    };
    for (o, yaw) in places(&a, 7, space).into_iter().skip(1) {
        assert!(off(yaw, o, [0, 0]) <= 1, "{o:?} faces the middle: {yaw}");
    }
}

#[test]
fn yaws_are_the_slot_sense() {
    assert_eq!(yaw_toward(0, 5, 0), Some(0));
    assert_eq!(yaw_toward(5_000, 0, 0), Some(90_000));
    assert_eq!(yaw_toward(0, -5_000, 0), Some(180_000));
    assert_eq!(yaw_toward(-5_000, 0, 0), Some(270_000));
    assert_eq!(yaw_toward(5_000, 5_000, 0), Some(45_000));
    assert_eq!(yaw_toward(10, 10, 100), None);
}

#[test]
fn an_entrys_arrangement_is_read_or_refused() {
    use crate::rules::json::parse;
    let points = parse(r#"{"stage": {"role": "stand", "at_mm": [0, 0, -6000]}}"#).unwrap();
    let read = |s: &str| Arrange::of(&parse(s).unwrap(), Some(&points), &|p| [p.x, p.z]);
    assert_eq!(
        read(r#"{"apart_mm": 800}"#),
        Ok(Arrange {
            apart: Some(800_000),
            ..Arrange::default()
        })
    );
    assert_eq!(
        read(
            r#"{"arrange": {"shape": "rows", "row_mm": 1000, "apart_mm": 800, "facing": "stage"}}"#
        ),
        Ok(rows_to([0, -6_000_000]))
    );
    assert_eq!(
        read(r#"{"arrange": {"shape": "pairs"}}"#).map(|a| a.facing),
        Ok(Facing::Partner)
    );
    for bad in [
        r#"{"arrange": {"shape": "ring"}}"#,
        r#"{"arrange": {"shape": "rows", "facing": "partner"}}"#,
        r#"{"arrange": {"facing": "nowhere"}}"#,
        r#"{"arrange": {"row_mm": 0}}"#,
        r#"{"arrange": {"rows": 8}}"#,
        r#"{"arrange": "rows"}"#,
    ] {
        assert!(read(bad).is_err(), "{bad}");
    }
}

/// The nearest two of `all` are, µm.
fn nearest(all: &[(Vec3, i64)]) -> i64 {
    let mut least = i64::MAX;
    for (i, (a, _)) in all.iter().enumerate() {
        for (b, _) in &all[i + 1..] {
            let (dx, dz) = (i128::from(a.x - b.x), i128::from(a.z - b.z));
            least = least.min(i64::try_from((dx * dx + dz * dz).isqrt()).unwrap());
        }
    }
    least
}

fn shaped(shape: Shape, apart: i64, facing: Facing) -> Arrange {
    Arrange {
        shape,
        apart: Some(apart),
        row: None,
        facing,
    }
}

/// #6481: an open-ground ring of `n` is sized by its count, `max(apart * n / 2π, 600 mm)`, every place facing its
/// middle, the first straight ahead; no two nearer than a body's clearance, even at a body's clearance apart.
#[test]
fn i6481_a_ring_is_sized_by_its_count_and_faces_its_middle() {
    let ring = shaped(Shape::Ring, 900_000, Facing::Centre);
    for n in [2u64, 3, 5, 8, 12, 30] {
        let all = around(&ring, n);
        assert_eq!(all.len() as u64, n);
        let want = (900_000 * n as i64 * 1000 / 6283).max(600_000);
        for (i, (p, yaw)) in all.iter().enumerate() {
            let d =
                i64::try_from((i128::from(p.x).pow(2) + i128::from(p.z).pow(2)).isqrt()).unwrap();
            assert!(
                (d - want).abs() <= 50,
                "ring of {n}: place {i} {d} µm out, want {want}"
            );
            assert!(
                off(*yaw, *p, [0, 0]) <= 1_000,
                "ring of {n}: place {i} faces its middle"
            );
        }
        assert!(
            all[0].0.x.abs() <= 1 && all[0].0.z > 0,
            "the first is ahead: {:?}",
            all[0].0
        );
        assert!(nearest(&all) >= 2 * R, "ring of {n}: {} µm", nearest(&all));
    }
    // At a body's clearance apart, seven would stand 541 mm apart at the formula's radius: the ring widens.
    let tight = shaped(Shape::Ring, 2 * R, Facing::Centre);
    for n in 2..=40 {
        assert!(nearest(&around(&tight, n)) >= 2 * R, "tight ring of {n}");
    }
}

/// #6481: rows of twenty stand five across and four deep, centred on the middle, all facing the front, the first the
/// front row's middle; a line runs back from its head; pairs face each other. None nearer than `apart`.
#[test]
fn i6481_rows_a_line_and_pairs_stand_round_the_middle() {
    let rows = around(&shaped(Shape::Rows, 1_500_000, Facing::Front), 20);
    assert_eq!(rows.len(), 20);
    let xs: BTreeSet<i64> = rows.iter().map(|(p, _)| p.x).collect();
    let zs: BTreeSet<i64> = rows.iter().map(|(p, _)| p.z).collect();
    assert_eq!((xs.len(), zs.len()), (5, 4), "{xs:?} {zs:?}");
    assert_eq!(
        rows[0].0,
        Vec3::new(0, 0, 2_250_000),
        "the front row's middle"
    );
    let sum = rows.iter().fold((0, 0), |s, (p, _)| (s.0 + p.x, s.1 + p.z));
    assert_eq!(sum, (0, 0), "centred on the middle");
    assert!(rows.iter().all(|(_, yaw)| *yaw == 0), "all face the front");
    assert!(nearest(&rows) >= 1_500_000);
    // Twelve: four across, three deep, the even row half a pitch either side of the middle.
    let twelve = around(&shaped(Shape::Rows, 1_000_000, Facing::Front), 12);
    let xs: BTreeSet<i64> = twelve.iter().map(|(p, _)| p.x).collect();
    assert_eq!(
        xs,
        BTreeSet::from([-1_500_000, -500_000, 500_000, 1_500_000])
    );
    let line = around(&shaped(Shape::Line, 800_000, Facing::Front), 5);
    let zs: Vec<i64> = line.iter().map(|(p, _)| p.z).collect();
    assert_eq!(zs, vec![1_600_000, 800_000, 0, -800_000, -1_600_000]);
    let pairs = around(&shaped(Shape::Pairs, 900_000, Facing::Partner), 6);
    assert_eq!(pairs.len(), 6);
    for two in pairs.chunks(2) {
        assert_eq!(
            two[0].0.x, two[1].0.x,
            "a pair stands across from each other"
        );
        assert_eq!(
            (two[0].1 - two[1].1).rem_euclid(TURN),
            TURN / 2,
            "face to face"
        );
    }
    assert!(around(&shaped(Shape::Rows, 900_000, Facing::Front), 0).is_empty());
}

/// #7081: a ring and rows of bodies of mixed sizes keep every two places at least the room the world keeps between
/// them when it grants one (`Size::room_mm`), so every place can be granted; bodies all standard stand as `around`
/// has them.
#[test]
fn i7081_a_shape_is_spaced_by_its_members_rooms() {
    let mixed = |n: usize| -> Vec<Size> {
        (0..n)
            .map(|i| Size::ALL[[1, 2, 0, 3, 4, 2, 1, 0, 3][i % 9]])
            .collect()
    };
    let check = |a: &Arrange, n: usize| {
        let sizes = mixed(n);
        let all = around_sized(a, n as u64, &sizes);
        assert_eq!(all.len(), n);
        for i in 0..n {
            for j in i + 1..n {
                let (dx, dz) = (
                    i128::from(all[i].0.x - all[j].0.x),
                    i128::from(all[i].0.z - all[j].0.z),
                );
                let d = (dx * dx + dz * dz).isqrt();
                let room = i128::from(sizes[i].room_mm(sizes[j]) * 1000);
                assert!(
                    d >= room,
                    "{:?} of {n}: places {i} and {j} {d} µm apart, room {room}",
                    a.shape
                );
            }
        }
        let standard = vec![Size::Standard; n];
        assert_eq!(around_sized(a, n as u64, &standard), around(a, n as u64));
    };
    // A small body among standard ones keeps more room than two standard bodies do.
    let rows3 = around_sized(
        &shaped(Shape::Rows, 0, Facing::Front),
        3,
        &[Size::Standard, Size::Standard, Size::Small],
    );
    assert!(nearest(&rows3) >= Size::Small.room_mm(Size::Standard) * 1000);
    let ring = shaped(Shape::Ring, 900_000, Facing::Centre);
    let rows = shaped(Shape::Rows, 1_500_000, Facing::Front);
    for n in [2, 3, 5, 8, 12, 20, 30] {
        check(&ring, n);
        check(&rows, n);
    }
    // A ring stays a ring: every place equally far from its middle, the first ahead.
    let all = around_sized(&ring, 12, &mixed(12));
    let d = |p: Vec3| (i128::from(p.x).pow(2) + i128::from(p.z).pow(2)).isqrt();
    assert!(all.iter().all(|(p, _)| (d(*p) - d(all[0].0)).abs() <= 2));
    assert!(all[0].0.x.abs() <= 1 && all[0].0.z > 0);
}
