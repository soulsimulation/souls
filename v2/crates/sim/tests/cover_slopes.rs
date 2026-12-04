//! Ground cover on slopes (#5984): a flat cover is a top to stand on all over it, so on a slope a body at its low end
//! stands on its top, never inside it on the terrain under it, and the ground is cut along its edge where that edge stands
//! more than a step over what lies beyond. The measure on real worlds is `covers_on_exported_worlds_sink_nobody`
//! (ignored: it needs exported facts files, `COVER_FACTS`, comma-separated, as `v2/tools/import-eden/README.md` exports
//! them): from `v2/`, `COVER_FACTS=<eden>.facts.json,<mars>.facts.json cargo test -p sim --release --test cover_slopes --
//! --ignored --nocapture`.

mod common;

use common::{arrived, id, stand, walk};
use replica::ids::Id;
use replica::pose::{Frame, Quat, Vec3};
use sim::ground::STEP;
use sim::ground::scene::{Scene, Surface, Terrain};
use sim::host::Runner;
use sim::mover::Body;
use sim::walk::town::Town;

/// A body placed on the open ground at (x, z) µm, if the ground there holds one.
fn stood(t: &Town, ground: Id, x: i64, z: i64) -> Option<Body> {
    t.surfaces[&ground]
        .place(
            id(1),
            Frame {
                node: ground,
                slot: None,
            },
            Vec3::new(x, 0, z),
            Quat::IDENTITY,
        )
        .ok()
}

/// Whether (x, z) lies inside the ring `r` (even-odd).
fn inside(r: &[[i64; 2]], [x, z]: [i64; 2]) -> bool {
    let mut odd = false;
    let mut j = r.len() - 1;
    for i in 0..r.len() {
        let ([xi, zi], [xj, zj]) = (r[i], r[j]);
        if (zi > z) != (zj > z)
            && (x as i128) < (xj - xi) as i128 * (z - zi) as i128 / (zj - zi) as i128 + xi as i128
        {
            odd = !odd;
        }
        j = i;
    }
    odd
}

/// The most cover surface `s` stands over the terrain (its own height, 0 off it) anywhere on a 0.5 m grid inside it and
/// at its corners, µm.
fn most_over(t: Option<&Terrain>, s: &Surface) -> i64 {
    let (x0, z0, x1, z1) = s
        .ring
        .iter()
        .fold((i64::MAX, i64::MAX, i64::MIN, i64::MIN), |b, p| {
            (b.0.min(p[0]), b.1.min(p[1]), b.2.max(p[0]), b.3.max(p[1]))
        });
    let mut most = s
        .ring
        .iter()
        .map(|p| s.y - terrain_at(t, p[0], p[1]))
        .max()
        .unwrap_or(0);
    let mut z = z0;
    while z <= z1 {
        let mut x = x0;
        while x <= x1 {
            if inside(&s.ring, [x, z]) {
                most = most.max(s.y - terrain_at(t, x, z));
            }
            x += 500_000;
        }
        z += 500_000;
    }
    most
}

/// The terrain's height at (x, z), µm, 0 off it.
fn terrain_at(t: Option<&Terrain>, x: i64, z: i64) -> i64 {
    t.and_then(|t| t.height_at(x, z)).unwrap_or(0)
}

/// What the sweep found on a world: its covers, those more than a step over the terrain somewhere, the bodies stood
/// on a 2 m grid over every cover, and those sunk, the first few as (the cover's top, the body's feet, the terrain
/// there, how far sunk), mm.
#[derive(Debug, Default)]
struct Found {
    covers: usize,
    high: usize,
    bodies: usize,
    sunk: usize,
    first: Vec<[i64; 4]>,
}

fn sweep(t: &Town, ground: Id) -> Found {
    let scene = Scene::of(&t.tree, ground).expect("the open ground's scene");
    let terrain = scene.terrain.as_ref();
    let mut f = Found::default();
    for c in &scene.covers {
        f.covers += 1;
        if most_over(terrain, c) > STEP * 1000 {
            f.high += 1;
        }
        let (x0, z0, x1, z1) = c
            .ring
            .iter()
            .fold((i64::MAX, i64::MAX, i64::MIN, i64::MIN), |b, p| {
                (b.0.min(p[0]), b.1.min(p[1]), b.2.max(p[0]), b.3.max(p[1]))
            });
        let mut z = z0 + 1_000_000;
        while z < z1 {
            let mut x = x0 + 1_000_000;
            while x < x1 {
                if inside(&c.ring, [x, z])
                    && let Some(b) = stood(t, ground, x, z)
                {
                    f.bodies += 1;
                    if let Some(below) = t.sunk(&b) {
                        f.sunk += 1;
                        if f.first.len() < 12 {
                            let y = b.pose.position.y;
                            f.first
                                .push([c.y, y, terrain_at(terrain, x, z), below].map(|v| v / 1000));
                        }
                    }
                }
                x += 2_000_000;
            }
            z += 2_000_000;
        }
    }
    f
}

#[test]
#[ignore = "needs exported facts files (COVER_FACTS)"]
fn covers_on_exported_worlds_sink_nobody() {
    let paths = std::env::var("COVER_FACTS").expect("COVER_FACTS names the facts files");
    let mut sunk = 0;
    for path in paths.split(',') {
        let text = std::fs::read_to_string(path).expect("the facts");
        let im = import_eden::load(&text).expect("the world loads");
        let (t, nodes) = common::town_of(im, b"souls/cover-slopes-test/1");
        let f = sweep(&t, nodes["ground"]);
        let name = std::path::Path::new(path)
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned();
        println!("{name}: {f:?}");
        sunk += f.sunk;
    }
    assert_eq!(sunk, 0, "bodies sunk in ground cover");
}

/// A deck 10 m by 2 m, its floor flat at 0, on terrain rising 100 mm a metre to the east: its middle lies on the
/// terrain, so it is ground cover, and its west end stands 500 mm over the terrain there, more than two steps.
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
    {"tx":-1,"tz":-1,"heights":"MPj//xj8//8AAAAAMPj//xj8//8AAAAAMPj//xj8//8AAAAA","classes":"AAAAAA=="},
    {"tx":-1,"tz":0,"heights":"MPj//xj8//8AAAAAMPj//xj8//8AAAAAMPj//xj8//8AAAAA","classes":"AAAAAA=="},
    {"tx":0,"tz":-1,"heights":"AAAAAOgDAADQBwAAAAAAAOgDAADQBwAAAAAAAOgDAADQBwAA","classes":"AAAAAA=="},
    {"tx":0,"tz":0,"heights":"AAAAAOgDAADQBwAAAAAAAOgDAADQBwAAAAAAAOgDAADQBwAA","classes":"AAAAAA=="}]},
  "bake": {"things": 1, "doors": 0, "rooms": 0, "floors": 1, "floor surfaces": 1, "solids": 0, "slots": 0, "windows": 0, "doorways": 0, "stairs:stairs": 0},
  "byRef": {"core-deck@1": 1}
}"#;

#[test]
fn a_flat_cover_on_a_slope_sinks_nobody_stood_on_it() {
    let im = import_eden::load(SLOPE).expect("the slope loads");
    let (t, nodes) = common::town_of(im, b"souls/cover-slopes-test/2");
    let f = sweep(&t, nodes["ground"]);
    println!("{f:?}");
    assert_eq!(
        (f.covers, f.high),
        (1, 1),
        "one cover, more than a step over the terrain at its low end"
    );
    assert!(f.bodies >= 4, "bodies stood all over the cover: {f:?}");
    assert_eq!(f.sunk, 0, "nobody sunk in the cover: {f:?}");
}

#[test]
fn a_walk_past_a_covers_low_end_never_sinks_or_rises_more_than_a_step_in_a_tick() {
    const SPEED: i64 = 1_400_000;
    let im = import_eden::load(SLOPE).expect("the slope loads");
    let (mut t, nodes) = common::town_of(im, b"souls/cover-slopes-test/3");
    let ground = nodes["ground"];
    for (k, x) in [(1, -4_800_000), (2, -3_000_000), (3, 0)] {
        let me = stand(&t, id(k), ground, Vec3::new(x, 0, -4_000_000));
        let mut c = Runner::new(50_000);
        walk(
            &mut c,
            &mut t,
            me,
            SPEED,
            ground,
            Vec3::new(x, 0, 4_000_000),
        )
        .unwrap_or_else(|e| panic!("no way across at x {x}: {}: {}", e.name, e.detail));
        let (mut last, mut jump) = (None::<i64>, 0);
        for _ in 0..12_000 {
            if c.runs.is_empty() {
                break;
            }
            c.tick(&mut t)
                .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
            let b = *c.controller.body(id(k)).unwrap();
            assert_eq!(t.sunk(&b), None, "sunk at x {x}: {:?}", b.pose.position);
            let y = b.pose.position.y;
            jump = jump.max(last.map_or(0, |l| (y - l).abs()));
            last = Some(y);
        }
        assert!(arrived(&c, id(k)).is_some(), "the walk at x {x} arrives");
        println!("across at x {x}: the largest change of height in a tick {jump} µm");
        assert!(
            jump <= STEP * 1000,
            "no change of height over a step in a tick at x {x}: {jump} µm"
        );
    }
}
