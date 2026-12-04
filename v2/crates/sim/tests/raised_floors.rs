//! Raised floors and platforms on the open ground (#5906), by one rule read from their geometry alone. A platform
//! whose top is 400 mm up (more than a step, no more than two) gets an entrance tread at half its height along its
//! open edges: a Soul steps up onto the tread and onto the top, walks along the top and steps down off it. One whose
//! top is 900 mm up has no tread and no stair: a walk onto it is refused `walk.top-too-high`. A stage (a 940 mm deck,
//! the size of the library's stage) is walked up by its own flight of steps, and the same stage without them is
//! refused by the same name. `cargo test -p sim --test raised_floors -- --nocapture` prints each walk.

mod common;

use common::{arrived, id, stand, walk};
use import_eden::FLOOR;
use replica::ids::Id;
use replica::pose::Vec3;
use replica::world_model::plain;
use sim::ground::scene::F_SURFACES;
use sim::host::Runner;
use sim::walk::node_of;
use sim::walk::town::{TOP_TOO_HIGH, Town};

const SPEED: i64 = 1_400_000; // µm a second
const TICK: i64 = 50_000; // µs

/// Four platforms on flat open ground, none of them tagged or named for what it is: one 3 m by 2 m with its top
/// 400 mm up, one the same 900 mm up, and two stages 8 m by 4.9 m with their decks 940 mm up, the first with a flight
/// of steps 1.2 m wide up to its front edge.
const YARD: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [{"ref": "core-platform@1", "hash": "aa", "name": "core:platform", "form": "point"},
            {"ref": "core-stage@1", "hash": "bb", "name": "core:stage", "form": "point"}],
  "things": [
    {"id": "e_low", "def": "core-platform@1", "ref": "core-platform@1", "parent": null, "pose": [0, 0, 0, 0],
     "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-low",
     "floors": [{"level": 1, "y": 400, "polygon": [[-1500, -1000], [1500, -1000], [1500, 1000], [-1500, 1000]]}]},
    {"id": "e_high", "def": "core-platform@1", "ref": "core-platform@1", "parent": null, "pose": [12000, 0, 0, 0],
     "world": [12000, 0, 0, 0], "scale_ppm": 1000000, "name": "test-high",
     "floors": [{"level": 1, "y": 900, "polygon": [[-1500, -1000], [1500, -1000], [1500, 1000], [-1500, 1000]]}]},
    {"id": "e_stage", "def": "core-stage@1", "ref": "core-stage@1", "parent": null, "pose": [-14000, 0, 0, 0],
     "world": [-14000, 0, 0, 0], "scale_ppm": 1000000, "name": "test-stage",
     "floors": [{"level": 1, "y": 940, "polygon": [[-4020, -2470], [4020, -2470], [4020, 2470], [-4020, 2470]]}],
     "stairs": [{"id": "steps", "kind": "stairs", "from": 0, "to": 1, "path": [[0, 4300], [0, 2470]], "width": 1200, "y0": 0, "y1": 940}]},
    {"id": "e_bare", "def": "core-stage@1", "ref": "core-stage@1", "parent": null, "pose": [-14000, 0, -14000, 0],
     "world": [-14000, 0, -14000, 0], "scale_ppm": 1000000, "name": "test-bare-stage",
     "floors": [{"level": 1, "y": 940, "polygon": [[-4020, -2470], [4020, -2470], [4020, 2470], [-4020, 2470]]}]}
  ],
  "doors": [],
  "places": [{"id": "p_yard", "name": "yard", "kind": "zone", "of": "area",
              "polygon": [[-30000, -30000], [30000, -30000], [30000, 30000], [-30000, 30000]]}],
  "bake": {"things": 4, "doors": 0, "rooms": 0, "floors": 4, "floor surfaces": 4, "solids": 0, "slots": 0, "windows": 0, "doorways": 0, "stairs:stairs": 1},
  "byRef": {"core-platform@1": 2, "core-stage@1": 2}
}"#;

/// The town, the open ground and each platform's floor by its thing's name in the facts.
fn yard(fixture: &[u8]) -> (Town, Id, impl Fn(&str) -> Id) {
    let im = import_eden::load(YARD).expect("the yard loads");
    let floors: Vec<(String, Id)> = ["e_low", "e_high", "e_stage", "e_bare"]
        .iter()
        .map(|k| {
            let t = &im.tree;
            let f = t
                .children(t.handle(im.nodes[*k]).unwrap())
                .unwrap()
                .iter()
                .filter_map(|&c| t.node(c))
                .find(|n| plain(n.kind().as_str()) == FLOOR && n.fields().contains_key(&F_SURFACES))
                .map(|n| n.id())
                .expect("a floor");
            ((*k).to_owned(), f)
        })
        .collect();
    let (t, nodes) = common::town_of(im, fixture);
    let floor = move |k: &str| floors.iter().find(|(n, _)| n == k).unwrap().1;
    (t, nodes["ground"], floor)
}

/// Runs the body's walk to its end, asserting it arrives; the body where it stopped, and the heights its feet were
/// at on the way, µm in its frame, in order and each once.
fn run(c: &mut Runner, t: &mut Town, who: Id) -> (sim::mover::Body, Vec<i64>) {
    let mut ys = Vec::new();
    for _ in 0..12_000 {
        if c.runs.is_empty() {
            break;
        }
        c.tick(t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        let y = c.controller.body(who).unwrap().pose.position.y;
        if ys.last() != Some(&y) {
            ys.push(y);
        }
    }
    assert!(arrived(c, who).is_some(), "the walk arrives");
    (*c.controller.body(who).unwrap(), ys)
}

fn mm(x: i64, y: i64, z: i64) -> Vec3 {
    Vec3::new(x * 1000, y * 1000, z * 1000)
}

#[test]
fn a_soul_steps_up_onto_a_low_platform_walks_along_its_top_and_steps_off() {
    let (mut t, ground, floor) = yard(b"souls/raised-floors-test/1");
    let low = floor("e_low");
    let me = stand(&t, id(1), ground, mm(0, 0, 5_000));
    let mut c = Runner::new(TICK);
    walk(&mut c, &mut t, me, SPEED, low, mm(-1_000, 400, 0))
        .unwrap_or_else(|e| panic!("no way up: {}: {}", e.name, e.detail));
    let (on, ys) = run(&mut c, &mut t, id(1));
    println!("up: {ys:?} µm");
    assert_eq!(node_of(&on), low, "the Soul stands on the platform's floor");
    assert_eq!(on.pose.position.y, 400_000, "on its top, not inside it");
    assert!(ys.contains(&200_000), "by the tread, half way up");
    assert!(
        ys.iter().all(|&y| y <= 400_000),
        "never higher than the top"
    );
    walk(&mut c, &mut t, on, SPEED, low, mm(800, 400, -400))
        .unwrap_or_else(|e| panic!("no way along: {}: {}", e.name, e.detail));
    let (on, ys) = run(&mut c, &mut t, id(1));
    println!("along: {ys:?} µm");
    assert_eq!(ys, vec![400_000], "along its top all the way");
    assert_eq!(node_of(&on), low);
    walk(&mut c, &mut t, on, SPEED, ground, mm(4_000, 0, -4_000))
        .unwrap_or_else(|e| panic!("no way down: {}: {}", e.name, e.detail));
    let (off, ys) = run(&mut c, &mut t, id(1));
    println!("down: {ys:?} µm");
    assert_eq!(node_of(&off), ground, "back on the open ground");
    assert_eq!(off.pose.position.y, 0);
}

#[test]
fn a_top_more_than_two_steps_up_with_no_way_up_is_refused_by_name() {
    let (mut t, ground, floor) = yard(b"souls/raised-floors-test/2");
    let me = stand(&t, id(1), ground, mm(12_000, 0, 5_000));
    let mut c = Runner::new(TICK);
    let e = walk(&mut c, &mut t, me, SPEED, floor("e_high"), mm(0, 900, 0)).expect_err("refused");
    println!("{}: {}", e.name, e.detail);
    assert_eq!(e.name, TOP_TOO_HIGH);
    assert!(e.detail.contains("900 mm over the ground"));
}

#[test]
fn a_stage_is_walked_up_by_its_own_steps_and_refused_without_them() {
    let (mut t, ground, floor) = yard(b"souls/raised-floors-test/3");
    let stage = floor("e_stage");
    let me = stand(&t, id(1), ground, mm(-14_000, 0, 8_000));
    let mut c = Runner::new(TICK);
    let legs = walk(&mut c, &mut t, me, SPEED, stage, mm(-2_000, 940, 0))
        .unwrap_or_else(|e| panic!("no way up the steps: {}: {}", e.name, e.detail));
    assert!(legs.iter().any(|l| l.link.is_some()), "up its flight");
    let (on, ys) = run(&mut c, &mut t, id(1));
    println!("up the steps: from {:?} to {:?} µm", ys.first(), ys.last());
    assert_eq!(node_of(&on), stage, "on the stage's deck");
    assert_eq!(on.pose.position.y, 940_000, "on its top");
    let me = stand(&t, id(2), ground, mm(-14_000, 0, -8_000));
    let e = walk(&mut c, &mut t, me, SPEED, floor("e_bare"), mm(0, 940, 0)).expect_err("refused");
    println!("{}: {}", e.name, e.detail);
    assert_eq!(e.name, TOP_TOO_HIGH, "the same rule: no steps, no way up");
}

/// A flat floor 10 m long on ground that rises 5% along x (50 mm a metre), level with the ground at its middle: its
/// low end lies 250 mm over the terrain, more than a step.
const SLOPE: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [{"ref": "core-deck@1", "hash": "aa", "name": "core:deck", "form": "point"}],
  "things": [
    {"id": "e_deck", "def": "core-deck@1", "ref": "core-deck@1", "parent": null, "pose": [0, 0, 0, 0],
     "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-deck",
     "floors": [{"level": 1, "y": 0, "polygon": [[-5000, -1000], [5000, -1000], [5000, 1000], [-5000, 1000]]}]}
  ],
  "doors": [],
  "places": [{"id": "p_yard", "name": "yard", "kind": "zone", "of": "area",
              "polygon": [[-18000, -18000], [18000, -18000], [18000, 18000], [-18000, 18000]]}],
  "ground": {"tileM": 20, "tiles": [
    {"tx":-1,"tz":-1,"heights":"GPz//wz+//8AAAAAGPz//wz+//8AAAAAGPz//wz+//8AAAAA","classes":"AAAAAA=="},
    {"tx":-1,"tz":0,"heights":"GPz//wz+//8AAAAAGPz//wz+//8AAAAAGPz//wz+//8AAAAA","classes":"AAAAAA=="},
    {"tx":0,"tz":-1,"heights":"AAAAAPQBAADoAwAAAAAAAPQBAADoAwAAAAAAAPQBAADoAwAA","classes":"AAAAAA=="},
    {"tx":0,"tz":0,"heights":"AAAAAPQBAADoAwAAAAAAAPQBAADoAwAAAAAAAPQBAADoAwAA","classes":"AAAAAA=="}]},
  "bake": {"things": 1, "doors": 0, "rooms": 0, "floors": 1, "floor surfaces": 1, "solids": 0, "slots": 0, "windows": 0, "doorways": 0, "stairs:stairs": 0},
  "byRef": {"core-deck@1": 1}
}"#;

#[test]
fn a_flat_floor_on_a_slope_never_lifts_a_body_more_than_a_step_in_a_tick() {
    let im = import_eden::load(SLOPE).expect("the slope loads");
    let (mut t, nodes) = common::town_of(im, b"souls/raised-floors-test/4");
    let ground = nodes["ground"];
    let me = stand(&t, id(1), ground, mm(-4_800, -240, -4_000));
    let mut c = Runner::new(TICK);
    walk(&mut c, &mut t, me, SPEED, ground, mm(-4_800, -240, 4_000))
        .unwrap_or_else(|e| panic!("no way across: {}: {}", e.name, e.detail));
    let (_, ys) = run(&mut c, &mut t, id(1));
    let jump = ys
        .windows(2)
        .map(|w| (w[1] - w[0]).abs())
        .max()
        .unwrap_or(0);
    println!(
        "across: {} heights from {:?} to {:?}, the largest change {jump} µm",
        ys.len(),
        ys.first(),
        ys.last()
    );
    assert!(
        jump <= sim::ground::STEP * 1000,
        "no change of height over a step from one tick to the next: {jump} µm"
    );
}

/// A deck part seated in a bay's slot (racks T9), its top 400 mm up, and a box on the open ground half a metre east of
/// its east edge, 1.2 m tall: the deck's floor lies under the bay, not under the ground, and its treads are read
/// against what stands on the ground about it.
const SEATED: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [{"ref": "core-bay@1", "hash": "aa", "name": "core:bay", "form": "point"},
            {"ref": "core-deck@1", "hash": "bb", "name": "core:deck", "form": "point"},
            {"ref": "core-crate@1", "hash": "cc", "name": "core:crate", "form": "point"}],
  "things": [
    {"id": "e_bay", "def": "core-bay@1", "ref": "core-bay@1", "parent": null, "pose": [0, 0, 0, 0],
     "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-bay",
     "slots": [{"n": 1, "at": [0, 0, 0], "yaw": 0, "capacity": 1}]},
    {"id": "e_part", "def": "core-deck@1", "ref": "core-deck@1", "parent": "e_bay", "slot": {"n": 1},
     "pose": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-deck-part",
     "floors": [{"level": 1, "y": 400, "polygon": [[-1500, -1000], [1500, -1000], [1500, 1000], [-1500, 1000]]}]},
    {"id": "e_box", "def": "core-crate@1", "ref": "core-crate@1", "parent": null, "pose": [2250, 0, 0, 0],
     "world": [2250, 0, 0, 0], "scale_ppm": 1000000, "name": "test-crate",
     "solids": [[0, 0, 250, 1000, 0, 0, 1200, 1, 0]]}
  ],
  "doors": [],
  "places": [{"id": "p_yard", "name": "yard", "kind": "zone", "of": "area",
              "polygon": [[-18000, -18000], [18000, -18000], [18000, 18000], [-18000, 18000]]}],
  "bake": {"things": 3, "doors": 0, "rooms": 0, "floors": 1, "floor surfaces": 1, "solids": 1, "slots": 1, "windows": 0, "doorways": 0, "stairs:stairs": 0},
  "byRef": {"core-bay@1": 1, "core-deck@1": 1, "core-crate@1": 1}
}"#;

#[test]
fn a_deck_seated_in_a_bay_keeps_its_treads_clear_of_a_box_on_the_ground() {
    let im = import_eden::load(SEATED).expect("the seated deck loads");
    let t = &im.tree;
    let floor = t
        .children(t.handle(im.nodes["e_part"]).unwrap())
        .unwrap()
        .iter()
        .filter_map(|&c| t.node(c))
        .find(|n| plain(n.kind().as_str()) == FLOOR && n.fields().contains_key(&F_SURFACES))
        .map(|n| n.id())
        .expect("the deck's floor");
    let (town, _) = common::town_of(im, b"souls/raised-floors-test/5");
    let s = sim::ground::scene::Scene::of(&town.tree, floor).expect("the deck's scene");
    let xs: Vec<i64> = s
        .surfaces
        .iter()
        .filter(|s| s.y < 400_000)
        .flat_map(|s| s.ring.iter().map(|p| p[0]))
        .collect();
    println!(
        "treads reach x {:?} to {:?} µm",
        xs.iter().min(),
        xs.iter().max()
    );
    assert_eq!(
        xs.iter().min(),
        Some(&-2_520_000),
        "a tread along its west edge"
    );
    assert_eq!(
        xs.iter().max(),
        Some(&1_500_000),
        "none along its east edge, which faces the box"
    );
}
