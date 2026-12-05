//! #5596: on the Mars campus a Soul sent from outside to (-6, -34), in the kitchen's dining hall, walks in up its
//! steps and stands there on its raised floor, and walks out again. The point is sent as a Soul's `walk x,z` is
//! (worldd's `ground_point`): to the ground a body may stand on there nearest its own level, its walk may reach. Needs
//! the Mars campus's exported facts (from the repository root):
//! `node v2/tools/import-eden/export/export.ts --template worlds/templates/mars-two.json --map content/worlds/mars/map.json --out .local/import-eden/mars-two.facts.json`,
//! then `cargo test -p sim --release --test mars_kitchen -- --ignored --nocapture` from `v2/`.

mod common;

use common::{arrived, id, send, stand};
use import_eden::F_DEF;
use replica::encode::Value;
use replica::pose::Vec3;
use replica::tree::Place;
use sim::host::Runner;
use sim::routes::{ALL, Map};
use sim::spots::Target;
use sim::walk::node_of;
use sim::walk::town::Town;
use std::collections::BTreeMap;

const SPEED: i64 = 1_400_000; // µm a second
const TICK: i64 = 50_000; // µs
/// The point the walk is sent to, µm on the open ground's plan.
const POINT: [i64; 2] = [-6_000_000, -34_000_000];
/// A walker's goal tolerance (worldd's `STOPPED_SHORT_MM`), µm.
const NEAR: i64 = 400_000;

/// A point in the kitchen's frame (mm, x and z) on the open ground's plan (µm, y 0).
fn on_plan(place: &Place, x: i64, z: i64) -> Vec3 {
    let p = place
        .orientation
        .rotate(Vec3::new(x * 1000, 0, z * 1000))
        .unwrap()
        .plus(place.position)
        .unwrap();
    Vec3::new(p.x, 0, p.z)
}

/// The body's plan point on the open ground, µm.
fn plan(t: &Town, b: &sim::mover::Body) -> [i64; 2] {
    let tree = &t.tree;
    let x = sim::ground::scene::xform_to(
        tree,
        tree.handle(node_of(b)).unwrap(),
        tree.handle(t.ground).unwrap(),
    )
    .unwrap();
    let p = x.point(b.pose.position).unwrap();
    [p.x, p.z]
}

/// Sends the body to `target` and runs its walk to its end: the body where it stopped, and whether it arrived.
fn go(
    c: &mut Runner,
    t: &mut Town,
    b: sim::mover::Body,
    target: Target,
    n: u64,
) -> (sim::mover::Body, bool) {
    send(c, b, SPEED, target, id(100 + n)).unwrap_or_else(|e| panic!("{}: {}", e.name, e.detail));
    for _ in 0..12_000 {
        c.tick(t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        if c.runs.is_empty() {
            break;
        }
    }
    let who = b.id;
    (*c.controller.body(who).unwrap(), arrived(c, who).is_some())
}

#[test]
#[ignore = "needs the Mars campus's exported facts file"]
fn a_soul_walks_into_the_kitchen_and_out_again() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/mars-two.facts.json"
    );
    let text = std::fs::read_to_string(path).expect("export the Mars campus's facts first");
    let im = import_eden::load(&text).expect("the Mars campus loads");
    let ground = im.nodes["ground"];
    let kitchen = {
        let t = &im.tree;
        let th = im
            .nodes
            .values()
            .copied()
            .find(|&n| {
                t.handle(n).and_then(|h| t.node(h)).is_some_and(|n| {
                    matches!(n.fields().get(&F_DEF), Some(Value::Bytes(d)) if d.starts_with(b"mars-fidelity-kitchen@"))
                })
            })
            .expect("the kitchen");
        t.node(t.handle(th).unwrap()).unwrap().place().unwrap()
    };
    // A start on the town's open ground 2 m out from the foot of the diner's steps.
    let map = Map::build(&im.tree, ground, &|_| 0).expect("the map");
    let parts = map.parts(ALL);
    let (pieces, ..) = map.counts();
    let mut size: BTreeMap<u32, usize> = BTreeMap::new();
    for q in 0..pieces as u32 {
        if map.patch_of(q).node == ground {
            *size.entry(parts[q as usize]).or_default() += 1;
        }
    }
    let town = *size.iter().max_by_key(|(_, n)| **n).unwrap().0;
    let s = on_plan(&kitchen, 8_200, -2_700);
    let start = (0..pieces as u32)
        .filter(|&q| map.patch_of(q).node == ground && parts[q as usize] == town)
        .flat_map(|q| map.standing(q))
        .min_by_key(|p| (p[0] - s.x / 1000).pow(2) + (p[2] - s.z / 1000).pow(2))
        .unwrap();
    let start = Vec3::new(start[0] * 1000, start[1] * 1000, start[2] * 1000);
    let (mut t, _) = common::town_of(im, b"souls/mars-kitchen-test/1");
    let me = stand(&t, id(1), ground, start);
    let set_out = plan(&t, &me);
    let mut c = Runner::new(TICK);
    c.add_body(common::humanoid(), me).unwrap();
    // In: the point as a Soul's `walk x,z` sends it.
    let p = Vec3::new(POINT[0], 0, POINT[1]);
    let view = t.view_for(id(1)).unwrap();
    assert_eq!(
        view.level_under(&me, p),
        None,
        "the point lies in the clearance of the wall between the kitchen's two bays"
    );
    let (node, at) = view
        .level_near(&me, p, NEAR)
        .expect("ground a body may stand on within a walker's goal tolerance of the point");
    println!("sent to node {node:?} at {at:?} (the ground is {ground:?})");
    let (inside, done) = go(&mut c, &mut t, me, Target::new(node, at), 1);
    let q = plan(&t, &inside);
    let off = (((q[0] - POINT[0]) as f64).hypot((q[1] - POINT[1]) as f64) / 1000.0) as i64;
    println!(
        "in: arrived {done}, on {:?}, at x={} z={} mm, y {} mm, {off} mm from the point",
        node_of(&inside),
        q[0] / 1000,
        q[1] / 1000,
        inside.pose.position.y / 1000
    );
    assert!(done, "the walk in arrives");
    assert_ne!(
        node_of(&inside),
        ground,
        "the Soul stands on the kitchen's floor"
    );
    assert!(
        off <= NEAR / 1000,
        "within a walker's goal tolerance of the point: {off} mm"
    );
    // Out: back to where it set out.
    let (out, done) = go(&mut c, &mut t, inside, Target::new(ground, start), 2);
    let q = plan(&t, &out);
    println!(
        "out: arrived {done}, on {:?}, at x={} z={} mm",
        node_of(&out),
        q[0] / 1000,
        q[1] / 1000
    );
    assert!(done, "the walk out arrives");
    assert_eq!(node_of(&out), ground, "back on the open ground");
    let back = ((q[0] - set_out[0]) as f64).hypot((q[1] - set_out[1]) as f64) / 1000.0;
    assert!(back <= 100.0, "within 0.1 m of where it set out: {back} mm");
}

/// The kitchen's case without the campus (runs in CI): a deck 530 mm up at (10, 0, 20) m, turned 90 degrees, 4 m
/// square, with a stair from the ground up its east side (`stair_foot.rs`'s) and a wall 2 m long across its middle,
/// standing on it. The open ground is cut out under the deck.
const DECK: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [{"ref": "core-deck@1", "hash": "aa", "name": "core:deck", "form": "point"}],
  "things": [
    {"id": "e_deck", "def": "core-deck@1", "ref": "core-deck@1", "parent": null, "pose": [10000, 0, 20000, 90000],
     "world": [10000, 0, 20000, 90000], "scale_ppm": 1000000, "name": "test-deck",
     "solids": [[0, 0, 1000, 50, 0, 530, 2880, 5, 0]],
     "floors": [{"level": 1, "y": 530, "polygon": [[-2000, -2000], [2000, -2000], [2000, 2000], [-2000, 2000]]}],
     "stairs": [{"id": "steps", "kind": "stairs", "from": 0, "to": 1, "path": [[4000, 0], [2000, 0]], "width": 1200, "y0": 0, "y1": 530}]}
  ],
  "doors": [],
  "places": [],
  "ground": {"tileM": 2, "tiles": [{"tx": 0, "tz": 0, "heights": "AAAAAOgDAADQBwAAAAAAAOgDAADQBwAADP7///QBAADcBQAA", "classes": "AAECAw=="}]},
  "bake": {"things": 1, "doors": 0, "rooms": 0, "floors": 2, "floor surfaces": 1, "solids": 1, "slots": 0, "windows": 0, "doorways": 0, "stairs:stairs": 1},
  "byRef": {"core-deck@1": 1}
}"#;

/// Just outside the deck's edge, in the band where neither the open ground nor the deck holds a point but the open
/// ground is nearer (x = 9 m, z 17.96 to 18.0 m: about 300 mm to the ground, 390 mm to the deck), a Soul on the open
/// ground is sent to the open ground at the point, as before #5596: the nearest ring's ground, nearest its own level,
/// wins over the deck the ring also meets.
#[test]
fn a_point_just_outside_a_raised_floor_is_walked_to_on_the_open_ground() {
    let im = import_eden::load(DECK).expect("loads");
    let ground = im.nodes["ground"];
    let (mut t, _) = common::town_of(im, b"souls/mars-kitchen-test/3");
    let me = stand(&t, id(1), ground, Vec3::new(10_000_000, 0, 13_000_000));
    let view = t.view_for(id(1)).unwrap();
    let mut seen = 0;
    for z in (17_960_000..=18_000_000).step_by(10_000) {
        let p = Vec3::new(9_000_000, 0, z);
        assert_eq!(view.level_under(&me, p), None, "z {z}: on neither");
        assert_eq!(
            view.level_near(&me, p, NEAR),
            Some((ground, p)),
            "z {z}: the open ground at the point"
        );
        seen += 1;
    }
    assert_eq!(seen, 5);
}

/// A Soul on the open ground sent to a point on the deck 200 mm off the wall, inside the wall's clearance, where no
/// ground a body may stand on lies, is sent to the deck (the level of the nearest ground there), not to the open
/// ground beside it: it climbs the stair and stands on the deck within a walker's goal tolerance of the point, and
/// walks back down.
#[test]
fn a_point_in_a_raised_floors_wall_clearance_is_walked_to_on_that_floor() {
    let im = import_eden::load(DECK).expect("loads");
    let ground = im.nodes["ground"];
    let (mut t, _) = common::town_of(im, b"souls/mars-kitchen-test/2");
    let start = Vec3::new(10_000_000, 0, 13_000_000);
    let me = stand(&t, id(1), ground, start);
    let set_out = plan(&t, &me);
    let mut c = Runner::new(TICK);
    c.add_body(common::humanoid(), me).unwrap();
    // 200 mm off the wall's face: the deck turns its z onto the ground's x either way, and the wall is symmetric.
    let p = Vec3::new(10_200_000, 0, 20_000_000);
    let view = t.view_for(id(1)).unwrap();
    assert_eq!(view.level_under(&me, p), None, "in the wall's clearance");
    let (node, at) = view.level_near(&me, p, NEAR).expect("the deck near it");
    assert_ne!(node, ground, "the deck's floor, not the open ground");
    let (on, done) = go(&mut c, &mut t, me, Target::new(node, at), 1);
    let q = plan(&t, &on);
    let off = ((q[0] - p.x) as f64).hypot((q[1] - p.z) as f64) / 1000.0;
    assert!(done, "the walk up arrives");
    assert_eq!(
        (node_of(&on), on.pose.position.y),
        (node, 530_000),
        "on the deck"
    );
    assert!(
        off <= (NEAR / 1000) as f64,
        "within a walker's goal tolerance of the point: {off} mm"
    );
    let (off_deck, done) = go(&mut c, &mut t, on, Target::new(ground, start), 2);
    assert!(done, "the walk down arrives");
    assert_eq!(node_of(&off_deck), ground, "back on the open ground");
    let q = plan(&t, &off_deck);
    let back = ((q[0] - set_out[0]) as f64).hypot((q[1] - set_out[1]) as f64) / 1000.0;
    assert!(back <= 100.0, "within 0.1 m of where it set out: {back} mm");
}
