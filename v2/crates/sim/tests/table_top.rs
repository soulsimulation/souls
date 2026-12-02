//! A table with no seat or surface slot (#5726): the shared meal's table, between two benches, as its facts export
//! gives it (`v2/tools/import-eden/export/export.ts`): four legs and a centre trestle, each 714 mm tall, and a 40 mm top
//! that is no box (a kit part under 0.3 m tall is never a collider). With no slot to box the ground under its top, a
//! strip along each long side of the trestle, under the top's edge and against the bench, stayed walkable, and a diner
//! walking to the far bench was drawn crossing the table's top. A thing whose boxes all end within a body's height
//! blocks the box they span, up to their top, as a table with a surface slot does (`sim::ground::scene`'s
//! `under_slots`): a body walks round it, never under its top.

use sim::ground::scene::without_under_boxes;
use sim::ground::{HUMAN_RADIUS, Patch, Scene, Turn, cut_floor};

/// A hall 12 m square, its floor at 0, holding the meal's table at its middle (its length along z) and a bench on each
/// long side, 1.25 m from the table's middle, each turned to face it (the meal case of `tools/playtest/join-once`),
/// the cook's standing slot just past the table's end; and, 4.5 m along, a gate's two posts.
const MEAL: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [{"ref": "core-hall@1", "hash": "aa", "name": "core:hall", "form": "point"},
            {"ref": "core-shared_meal@1", "hash": "ab", "name": "eden:shared_meal", "form": "point"},
            {"ref": "core-bench@1", "hash": "ac", "name": "core:bench", "form": "point"},
            {"ref": "core-gate@1", "hash": "ad", "name": "core:gate", "form": "point"}],
  "things": [
    {"id": "e_hall", "def": "core-hall@1", "ref": "core-hall@1", "parent": null, "pose": [0, 0, 0, 0],
     "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-hall",
     "floors": [{"level": 0, "y": 0, "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]}],
     "rooms": [{"id": "hall", "name": "Hall", "floor": 0, "pose": [0, 0, 0, 0], "height": 2400,
                "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]}]},
    {"id": "e_table", "def": "core-shared_meal@1", "ref": "core-shared_meal@1", "parent": "e_hall",
     "pose": [0, 0, 0, 0], "world": [0, 0, 0, 0], "scale_ppm": 1000000,
     "slot": {"room": "hall"}, "name": "meal-table",
     "solids": [[-390, -1140, 30, 30, 0, -1, 714, 0, 0], [390, -1140, 30, 30, 0, -1, 714, 0, 0],
                [-390, 1140, 30, 30, 0, -1, 714, 0, 0], [390, 1140, 30, 30, 0, -1, 714, 0, 0],
                [0, 0, 60, 1080, 0, -1, 714, 0, 0]],
     "slots": [{"n": 1, "id": "at_the_pot", "kind": "stand", "at": [0, 0, -1550], "yaw": 0, "capacity": 1}]},
    {"id": "e_gate", "def": "core-gate@1", "ref": "core-gate@1", "parent": "e_hall",
     "pose": [0, 0, 4500, 0], "world": [0, 0, 4500, 0], "scale_ppm": 1000000,
     "slot": {"room": "hall"}, "name": "gate",
     "solids": [[-730, 0, 60, 60, 0, 0, 1320, 0, 0], [730, 0, 60, 60, 0, 0, 1320, 0, 0]]},
    {"id": "e_west", "def": "core-bench@1", "ref": "core-bench@1", "parent": "e_hall",
     "pose": [-1250, 0, 0, 90000], "world": [-1250, 0, 0, 90000], "scale_ppm": 1000000,
     "slot": {"room": "hall"}, "name": "bench-west",
     "solids": [[-720, 0, 20, 235, 0, 15, 425, 0, 0], [720, 0, 20, 235, 0, 15, 425, 0, 0],
                [-720, -218, 30, 52, 0, 369, 625, 0, 0], [-720, -262, 30, 52, 0, 615, 871, 0, 0],
                [720, -218, 30, 52, 0, 369, 625, 0, 0], [720, -262, 30, 52, 0, 615, 871, 0, 0]],
     "slots": [{"n": 1, "id": "seat-1", "kind": "seat", "at": [-400, 465, 20], "yaw": 0, "capacity": 1},
               {"n": 2, "id": "seat-2", "kind": "seat", "at": [400, 465, 20], "yaw": 0, "capacity": 1}]},
    {"id": "e_east", "def": "core-bench@1", "ref": "core-bench@1", "parent": "e_hall",
     "pose": [1250, 0, 0, 270000], "world": [1250, 0, 0, 270000], "scale_ppm": 1000000,
     "slot": {"room": "hall"}, "name": "bench-east",
     "solids": [[-720, 0, 20, 235, 0, 15, 425, 0, 0], [720, 0, 20, 235, 0, 15, 425, 0, 0],
                [-720, -218, 30, 52, 0, 369, 625, 0, 0], [-720, -262, 30, 52, 0, 615, 871, 0, 0],
                [720, -218, 30, 52, 0, 369, 625, 0, 0], [720, -262, 30, 52, 0, 615, 871, 0, 0]],
     "slots": [{"n": 1, "id": "seat-1", "kind": "seat", "at": [-400, 465, 20], "yaw": 0, "capacity": 1},
               {"n": 2, "id": "seat-2", "kind": "seat", "at": [400, 465, 20], "yaw": 0, "capacity": 1}]}
  ],
  "doors": [],
  "places": [],
  "bake": {"things": 5},
  "byRef": {"core-hall@1": 1}
}"#;

/// The table's top in plan, mm from its middle: half its width (x) and half its length (z).
const TOP: (i64, i64) = (450, 1200);

fn inside_triangle(v: &[[i32; 3]], t: &[u32; 3], p: [i64; 2]) -> bool {
    let c = |a: [i32; 3], b: [i32; 3]| {
        (i64::from(b[0] - a[0])) * (p[1] - i64::from(a[2]))
            - (i64::from(b[2] - a[2])) * (p[0] - i64::from(a[0]))
    };
    let (a, b, d) = (v[t[0] as usize], v[t[1] as usize], v[t[2] as usize]);
    let (x, y, z) = (c(a, b), c(b, d), c(d, a));
    (x >= 0 && y >= 0 && z >= 0) || (x <= 0 && y <= 0 && z <= 0)
}

/// The piece of the patch a body's centre may stand on at `(x, z)` mm, if any.
fn piece_at(p: &Patch, x: i64, z: i64) -> Option<usize> {
    p.pieces.iter().position(|q| {
        q.triangles
            .iter()
            .any(|t| inside_triangle(&q.vertices, t, [x, z]))
    })
}

fn cut() -> Patch {
    let im = import_eden::load(MEAL).expect("the meal hall loads");
    let scene = Scene::of(&im.tree, im.nodes["e_hall/floor-0"]).unwrap();
    cut_floor(&scene, HUMAN_RADIUS, Turn::NONE).unwrap()
}

/// How far `(x, z)` mm lies from the table's top in plan (0 inside it).
fn off_top(x: i64, z: i64) -> i64 {
    let (dx, dz) = ((x.abs() - TOP.0).max(0), (z.abs() - TOP.1).max(0));
    (dx * dx + dz * dz).isqrt()
}

#[test]
fn no_body_stands_under_a_table_top_with_no_slot() {
    let p = cut();
    // Every point a body's centre may stand on, on a 10 mm grid round the table: its body (a standard radius) never
    // reaches in under the top.
    let mut under = Vec::new();
    for x in (-900..=900).step_by(10) {
        for z in (-1600..=1600).step_by(10) {
            if piece_at(&p, x, z).is_some() && off_top(x, z) < HUMAN_RADIUS {
                under.push((x, z));
            }
        }
    }
    assert!(
        under.is_empty(),
        "{} points where a body stands under the table's top, the first {:?}",
        under.len(),
        &under[..under.len().min(5)]
    );
}

#[test]
fn the_far_bench_is_reached_round_the_table() {
    let p = cut();
    // From the near side (3 m west of the table) to beside the far bench, behind it and at each of its ends: one piece
    // of ground, so a walk to its seats goes round the table.
    let near = piece_at(&p, -3000, 0).expect("the near side is walkable");
    for (x, z) in [(2300, 0), (1250, 1300), (1250, -1300)] {
        assert_eq!(
            piece_at(&p, x, z),
            Some(near),
            "beside the far bench at ({x}, {z}) mm, from the near side"
        );
    }
}

#[test]
fn the_way_between_a_gates_two_posts_stays_open() {
    // Two posts 1.46 m apart in one line, 1.32 m tall, no slot, the leaf no box (a door): boxes that end within a
    // body's height, but in a row, so no top lies on them. A body walks through between them.
    let p = cut();
    for z in [4300, 4500, 4700] {
        assert!(
            piece_at(&p, 0, z).is_some(),
            "between the gate's posts at z {z} mm"
        );
    }
}

#[test]
fn the_box_under_the_top_seals_off_no_ground() {
    let im = import_eden::load(MEAL).expect("the meal hall loads");
    let floor = im.nodes["e_hall/floor-0"];
    let pieces = || {
        let s = Scene::of(&im.tree, floor).unwrap();
        cut_floor(&s, HUMAN_RADIUS, Turn::NONE)
            .unwrap()
            .pieces
            .len()
    };
    let (with, without) = (pieces(), without_under_boxes(pieces));
    println!("the meal hall: {with} pieces with the boxes under tops and seats, {without} without");
    assert!(
        with <= without,
        "a piece sealed off between the benches and the table"
    );
}
