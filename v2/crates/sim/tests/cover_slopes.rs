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

/// The bodies of #5993's F2 stand: one stood at each point of [`sweep`]'s 2 m grid over every cover of `t`'s open
/// ground, as (the cover's index, where it stands), µm.
fn stand_grid(t: &Town, ground: Id) -> Vec<(usize, Vec3)> {
    let scene = Scene::of(&t.tree, ground).expect("the open ground's scene");
    let mut out = Vec::new();
    for (k, c) in scene.covers.iter().enumerate() {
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
                    out.push((k, b.pose.position));
                }
                x += 2_000_000;
            }
            z += 2_000_000;
        }
    }
    out
}

/// #5993 F2, its first half, run on the build before #5984: a synthetic stand of bodies on a 2 m grid over every
/// cover of an exported world (`COVER_FACTS`, one file), written to `STAND_OUT` a line a body: the cover's index and
/// where it stands, µm. Not a log of real Souls: where a log written by that build would have had them stand.
#[test]
#[ignore = "a measure: needs an exported facts file (COVER_FACTS) and STAND_OUT"]
fn stand_on_covers_write() {
    let path = std::env::var("COVER_FACTS").expect("COVER_FACTS names the facts file");
    let out = std::env::var("STAND_OUT").expect("STAND_OUT names the file written");
    let im = import_eden::load(&std::fs::read_to_string(path).expect("the facts"))
        .expect("the world loads");
    let (t, nodes) = common::town_of(im, b"souls/cover-slopes-test/1");
    let mut text = String::new();
    for (k, p) in stand_grid(&t, nodes["ground"]) {
        text.push_str(&format!("{k} {} {} {}\n", p.x, p.y, p.z));
    }
    std::fs::write(out, text).expect("the stand written");
}

/// #5993 F2, its second half, run on this build: each body of `STAND_IN` ([`stand_on_covers_write`]) restarted by the
/// restart's own rule (`sim::slots::Slots::resume`), counted by what it does, the lifts by how far, and the covers with
/// the most lifted, (index, centre m, top mm, lifted, most lift mm).
#[test]
#[ignore = "a measure: needs an exported facts file (COVER_FACTS) and STAND_IN"]
fn stand_on_covers_resume() {
    use replica::kinds::sizes::Build;
    use std::collections::BTreeMap;
    let path = std::env::var("COVER_FACTS").expect("COVER_FACTS names the facts file");
    let stand =
        std::fs::read_to_string(std::env::var("STAND_IN").expect("STAND_IN names the stand"))
            .expect("the stand");
    let im = import_eden::load(&std::fs::read_to_string(path).expect("the facts"))
        .expect("the world loads");
    let (t, nodes) = common::town_of(im, b"souls/cover-slopes-test/1");
    let ground = nodes["ground"];
    let scene = Scene::of(&t.tree, ground).expect("the open ground's scene");
    let floor = &t
        .surfaces_for(Build::STANDARD.size)
        .expect("standard bodies")[&ground];
    let slots = sim::slots::Slots::new();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let mut how: BTreeMap<&str, usize> = BTreeMap::new();
    let mut by = [0usize; 4];
    let mut covers: BTreeMap<usize, (usize, i64)> = BTreeMap::new();
    for line in stand.lines() {
        let v: Vec<i64> = line
            .split(' ')
            .map(|w| w.parse().expect("a number"))
            .collect();
        let (k, at) = (v[0] as usize, Vec3::new(v[1], v[2], v[3]));
        let r = slots.resume(&t, floor, id(1), frame, at, Quat::IDENTITY, Build::STANDARD);
        *how.entry(r.name()).or_default() += 1;
        if r.name() != "resume-lifted" {
            continue;
        }
        let to = floor
            .place_built(id(1), frame, at, Quat::IDENTITY, Build::STANDARD)
            .expect("placed on its floor")
            .pose
            .position;
        let lift = to.y - at.y;
        by[match lift {
            ..500_000 => 0,
            500_000..2_000_000 => 1,
            2_000_000..10_000_000 => 2,
            _ => 3,
        }] += 1;
        let e = covers.entry(k).or_default();
        e.0 += 1;
        e.1 = e.1.max(lift);
    }
    println!("bodies {}: {how:?}", stand.lines().count());
    println!(
        "lifted by: <0.5 m {}, 0.5-2 m {}, 2-10 m {}, >10 m {}",
        by[0], by[1], by[2], by[3]
    );
    let mut most: Vec<_> = covers.into_iter().collect();
    most.sort_by_key(|&(k, (n, l))| (std::cmp::Reverse(n), std::cmp::Reverse(l), k));
    for (k, (n, l)) in most.into_iter().take(8) {
        let c = &scene.covers[k];
        let n_ring = c.ring.len() as i64;
        let (x, z) = c
            .ring
            .iter()
            .fold((0, 0), |(x, z), p| (x + p[0] / n_ring, z + p[1] / n_ring));
        println!(
            "cover {k} at ({}, {}) m, top {} mm: {n} lifted, most {} mm",
            x / 1_000_000,
            z / 1_000_000,
            c.y / 1000,
            l / 1000
        );
    }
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

/// Standard base64, for terrain written in a test.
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

/// A world of one 32 m terrain tile sampled every metre (`h`, mm, at sample (i, j)), a lake (`lake`: x0, z0, x1, z1,
/// mm) at `level` mm, and a deck's floor flat at `y` mm over `deck` (x0, z0, x1, z1, mm), ground cover.
fn lakeside(
    h: impl Fn(i32, i32) -> i32,
    lake: [i32; 4],
    level: i32,
    deck: [i32; 4],
    y: i32,
) -> String {
    let mut heights = Vec::new();
    for j in 0..=32 {
        for i in 0..=32 {
            heights.extend_from_slice(&h(i, j).to_le_bytes());
        }
    }
    let ring = |[x0, z0, x1, z1]: [i32; 4]| {
        format!("[[{x0}, {z0}], [{x1}, {z0}], [{x1}, {z1}], [{x0}, {z1}]]")
    };
    format!(
        r#"{{"format": "souls/import-eden/1",
  "kinds": [{{"ref": "core-deck@1", "hash": "aa", "name": "core:deck", "form": "point"}}],
  "things": [
    {{"id": "e_deck", "def": "core-deck@1", "ref": "core-deck@1", "parent": null, "pose": [0, 0, 0, 0],
     "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-deck",
     "floors": [{{"level": 1, "y": {y}, "polygon": {}}}]}}
  ],
  "doors": [],
  "places": [{{"id": "lake.water", "of": "water", "kind": "pond", "name": "lake", "polygon": {}, "level": {level}}}],
  "ground": {{"tileM": 32, "tiles": [{{"tx": 0, "tz": 0, "heights": "{}", "classes": "{}"}}]}},
  "bake": {{"things": 1, "doors": 0, "rooms": 0, "floors": 1, "floor surfaces": 1, "solids": 0, "slots": 0, "windows": 0, "doorways": 0, "stairs:stairs": 0}},
  "byRef": {{"core-deck@1": 1}}
}}"#,
        ring(deck),
        ring(lake),
        b64(&heights),
        b64(&vec![0u8; 32 * 32])
    )
}

/// #5993 F1: a shore cover beside a lake on a slope. A deck 20 mm up reaches from 4 m out over a lake (x 2 m to 10 m,
/// its bed 0.8 m under its level) to 8 m up a hill rising 500 mm a metre east of it, 4 m over its top end. Dry ground
/// over the lake is ground cover: before #5984 a triangle with a corner in the lake kept the plan's 0 all over, up the
/// hill too, under the terrain; now every dry triangle reads the terrain with the covers' tops.
#[test]
fn a_shore_cover_beside_a_lake_on_a_slope_sinks_nobody() {
    let text = lakeside(
        |i, j| match (i, j) {
            (2..=9, 2..=30) => -1000,
            (10.., _) => 500 * (i - 10),
            _ => 0,
        },
        [2000, 2000, 10000, 30000],
        -200,
        [6000, 14000, 18000, 18000],
        20,
    );
    let im = import_eden::load(&text).expect("the lakeside loads");
    let (t, nodes) = common::town_of(im, b"souls/cover-slopes-test/4");
    let ground = nodes["ground"];
    let f = sweep(&t, ground);
    println!("{f:?}");
    assert_eq!(f.covers, 1, "the deck is ground cover: {f:?}");
    assert!(f.bodies >= 8, "bodies stood all over the cover: {f:?}");
    assert_eq!(f.sunk, 0, "nobody sunk in the cover or the hill: {f:?}");
    let over =
        stood(&t, ground, 8_000_000, 16_000_000).expect("a body stands on the deck over the lake");
    assert_eq!(
        over.pose.position.y, 20_000,
        "over the lake, on the deck's top"
    );
    let up = stood(&t, ground, 16_000_000, 16_000_000).expect("a body stands up the hill");
    assert_eq!(
        up.pose.position.y, 3_000_000,
        "up the hill, on the terrain over the deck"
    );
}

/// #5993 F1: a cover whose low edge meets water. A deck 300 mm up, 10 m by 6 m, on terrain rising 100 mm a metre east,
/// its middle on the terrain: its west end, 500 mm over the terrain, meets a lake. That edge is not cut (a water lies
/// beyond it, `high_edges`), so a body stands right by it, on the deck's top; nobody on the deck is sunk.
#[test]
fn a_covers_low_edge_at_water_sinks_nobody() {
    let text = lakeside(
        |i, j| match (i, j) {
            (2..=9, 10..=22) => -1500,
            _ => 100 * (i - 12),
        },
        [2000, 10000, 10000, 22000],
        -400,
        [10000, 13000, 20000, 19000],
        300,
    );
    let im = import_eden::load(&text).expect("the lakeside loads");
    let (t, nodes) = common::town_of(im, b"souls/cover-slopes-test/5");
    let ground = nodes["ground"];
    let f = sweep(&t, ground);
    println!("{f:?}");
    assert_eq!(
        (f.covers, f.high),
        (1, 1),
        "the deck is ground cover, high at its west end: {f:?}"
    );
    assert!(f.bodies >= 4, "bodies stood all over the cover: {f:?}");
    assert_eq!(f.sunk, 0, "nobody sunk in the cover: {f:?}");
    let by = stood(&t, ground, 10_300_000, 16_000_000)
        .expect("a body stands by the edge at the water: not cut");
    assert_eq!(
        by.pose.position.y, 300_000,
        "by the water, on the deck's top"
    );
    assert_eq!(t.sunk(&by), None);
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
