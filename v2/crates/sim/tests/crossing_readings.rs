//! The two readings of a crossing compared (#8412): by its ends alone (every building's reading before) and with a
//! whole body's room all along its line (`sim::links::swept`).
//!
//! - **No crossing refused before is offered now.** On the two small surfaces of `crossing_room.rs`, with each thing
//!   in the way and with none, a flight the reading by ends refuses is refused by the reading with room, for the
//!   same reason; one both offer has the same ends and the same line.
//! - **The exact test passes nothing a sampled one refuses.** A body's room on a line is decided on whole stretches
//!   in whole numbers. Against it stands the test it replaces in the traces: the body stood at points along the
//!   line, each point asked on its own, here by separate arithmetic (floating point, distances by the textbook
//!   formulas). Over random lines, boxes turned on the plan and body sizes, every case in which a sampled point
//!   overlaps the box by more than a hair is one the exact test calls met (no false pass), and every case the
//!   exact test calls met has a sampled point within a sample's travel of overlapping (no refusal out of nothing).
//! - **What it costs.** A walk pays nothing: it reads the flag the building's read left on the link, as it read
//!   every other reason a link is not crossed. The read pays: each crossing's line against what the building holds.
//!   `the_room_check_costs_a_small_part_of_reading_a_building` times every building of Eden read both ways.
//! - **What is forgiven is what the rule says.** Every met solid the exact test leaves out as carrying the line
//!   has, by the same separate arithmetic, a point where the centre is over its outline and, within the body's
//!   reach along the line, a point where the feet stand no lower than a step below its top.

// Times its own runs: the wall-clock rule binds the engine, not this test.
#![allow(clippy::disallowed_methods)]

mod common;

use import_eden::Import;
use replica::pose::Vec3;
use sim::ground::scene::Solid;
use sim::ground::{BODY_HIGH, BODY_LOW, HUMAN_RADIUS};
use sim::links::swept::{carries, in_the_way, met};
use sim::links::{Building, Kind};

/// `crossing_room.rs`'s pair of floors and their flight, with `solids` rows.
fn pair(solids: &str) -> Import {
    let text = format!(
        r#"{{
  "format": "souls/import-eden/1",
  "kinds": [{{"ref": "core-pair@1", "hash": "aa", "name": "core:pair", "form": "point"}}],
  "things": [
    {{"id": "e_pair", "def": "core-pair@1", "ref": "core-pair@1", "parent": null, "pose": [20000, 0, 0, 0],
     "world": [20000, 0, 0, 0], "scale_ppm": 1000000, "name": "test-pair",
     "floors": [{{"level": 0, "y": 1000, "polygon": [[-3000, -1500], [0, -1500], [0, 1500], [-3000, 1500]]}},
                {{"level": 1, "y": 1400, "polygon": [[2000, -1500], [5000, -1500], [5000, 1500], [2000, 1500]]}}],
     "stairs": [{{"id": "flight", "kind": "stairs", "from": 0, "to": 1, "path": [[0, 0], [2000, 0]], "width": 1100, "y0": 1000, "y1": 1400}}],
     "solids": [{solids}]}}
  ],
  "doors": [],
  "places": [],
  "ground": {{"tileM": 2, "tiles": [{{"tx": 0, "tz": 0, "heights": "AAAAAOgDAADQBwAAAAAAAOgDAADQBwAADP7///QBAADcBQAA", "classes": "AAECAw=="}}]}},
  "bake": {{"things": 1, "doors": 0, "rooms": 0, "floors": 2, "floor surfaces": 2, "solids": 0, "slots": 0, "windows": 0, "doorways": 0, "stairs:stairs": 1}},
  "byRef": {{"core-pair@1": 1}}
}}"#
    );
    import_eden::load(&text).expect("loads")
}

/// Every crossing of a town's buildings: whose it is, why it is refused, and its line.
fn crossings(t: &sim::walk::town::Town) -> Vec<(String, Option<&'static str>, Vec<Vec3>)> {
    t.buildings
        .iter()
        .flat_map(|b| &b.links)
        .map(|l| (format!("{:?}", l.id), l.blocked, l.line.clone()))
        .collect()
}

#[test]
fn a_town_reads_its_buildings_as_the_switch_says_and_with_room_only_when_asked() {
    // While `links::WHOLE_BODY` is off a town reads every building by its crossings' ends, as before #8412: the
    // town built with no word about the reading has the crossings of the one built by ends, link for link, on the
    // test world and on the pair with a table across its flight. Asked for room, the pair's flight is refused and
    // nothing else changes; the test world, whose stair and ladder keep a body's room, reads the same either way.
    let table = "[1000, 0, 100, 600, 0, 1000, 1950]";
    let test_world = || {
        let w = testworld::generate(1, 0).expect("the test world");
        import_eden::load(&w.text).expect("the test world loads")
    };
    let the_pair = || pair(table);
    let worlds: [(&str, &dyn Fn() -> Import, bool); 2] = [
        ("the test world", &test_world, false),
        ("the pair", &the_pair, true),
    ];
    for (what, world, differs) in worlds {
        let default = crossings(&common::town_of(world(), b"souls/crossing-default/1").0);
        let ends = crossings(&common::town_reading(world(), b"souls/crossing-default/1", false).0);
        let room = crossings(&common::town_reading(world(), b"souls/crossing-default/1", true).0);
        assert!(!default.is_empty(), "{what}: it has crossings");
        assert_eq!(
            default,
            if sim::links::WHOLE_BODY {
                room.clone()
            } else {
                ends.clone()
            },
            "{what}: a town reads as the switch says"
        );
        let no_room = |c: &[(String, Option<&'static str>, Vec<Vec3>)]| {
            c.iter().filter(|l| l.1 == Some("link-no-room")).count()
        };
        assert_eq!(
            no_room(&ends),
            0,
            "{what}: read by ends, none is refused for room"
        );
        assert_eq!(
            no_room(&room),
            usize::from(differs),
            "{what}: read with room"
        );
        assert_eq!(ends == room, !differs, "{what}: the two readings");
    }
}

#[test]
fn the_reading_with_room_offers_no_flight_the_reading_by_ends_refuses() {
    let cases = [
        // Nothing; things clear of the body; things in its way (crossing_room.rs).
        ("", false),
        ("[1000, 0, 200, 600, 0, 3108, 3200]", false),
        ("[1000, 392, 50, 50, 0, 1000, 3500]", false),
        ("[1000, 0, 20, 600, 0, 1000, 1490]", false),
        ("[1000, 0, 200, 600, 0, 2900, 3000]", true),
        ("[1000, 388, 50, 50, 0, 1000, 3500]", true),
        ("[1000, 0, 100, 600, 0, 1000, 1950]", true),
        ("[1000, 0, 20, 600, 0, 1000, 1494]", true),
        // A block over the whole upper floor: the flight's upper end has nowhere to stand, by either reading.
        ("[3500, 0, 1500, 1500, 0, 1400, 3500]", true),
        // The same, and a table across the middle too.
        (
            "[3500, 0, 1500, 1500, 0, 1400, 3500], [1000, 0, 100, 600, 0, 1000, 1950]",
            true,
        ),
    ];
    let mut refused_by_ends = 0;
    for (solids, refused) in cases {
        let im = pair(solids);
        let thing = im.nodes["e_pair"];
        let flight = |b: Building| {
            b.links
                .into_iter()
                .find(|l| l.kind == Kind::Stairs)
                .expect("the flight")
        };
        let ends = flight(Building::read_by_ends(&im.tree, thing, None, HUMAN_RADIUS).unwrap());
        let room = flight(Building::read_with_room(&im.tree, thing, None, HUMAN_RADIUS).unwrap());
        let default = flight(Building::read_sized(&im.tree, thing, None, HUMAN_RADIUS).unwrap());
        assert_eq!(
            (default.blocked, &default.line),
            if sim::links::WHOLE_BODY {
                (room.blocked, &room.line)
            } else {
                (ends.blocked, &ends.line)
            },
            "every reader reads as the switch says"
        );
        match ends.blocked {
            Some(why) => {
                refused_by_ends += 1;
                assert_eq!(
                    room.blocked,
                    Some(why),
                    "{solids}: refused before, refused now"
                );
                assert!(room.line.is_empty());
            }
            None => {
                assert!(matches!(room.blocked, None | Some("link-no-room")));
                if room.blocked.is_none() {
                    assert_eq!((room.ends, &room.line), (ends.ends, &ends.line));
                }
            }
        }
        assert_eq!(room.blocked.is_some(), refused, "{solids}");
    }
    assert_eq!(
        refused_by_ends, 2,
        "the control: two cases the ends alone refuse"
    );
}

#[test]
fn each_size_of_body_is_checked_by_its_own_reach() {
    // A post beside the flight's middle, its near face 392 mm from the line, then one 300 mm from it. Both ends stand
    // clear for every size, so the ends alone offer the flight to each; with room, each size is measured by its own
    // radius and clearance (small 260 mm, standard 340, medium 450).
    for (solids, radius, refused) in [
        ("[1000, 442, 50, 50, 0, 1000, 3500]", 200, false),
        ("[1000, 442, 50, 50, 0, 1000, 3500]", 280, false),
        ("[1000, 442, 50, 50, 0, 1000, 3500]", 390, true),
        ("[1000, 350, 50, 50, 0, 1000, 3500]", 200, false),
        ("[1000, 350, 50, 50, 0, 1000, 3500]", 280, true),
        ("[1000, 350, 50, 50, 0, 1000, 3500]", 390, true),
    ] {
        let im = pair(solids);
        let thing = im.nodes["e_pair"];
        let flight = |b: Building| {
            b.links
                .into_iter()
                .find(|l| l.kind == Kind::Stairs)
                .expect("the flight")
        };
        let ends = flight(Building::read_by_ends(&im.tree, thing, None, radius).unwrap());
        let room = flight(Building::read_with_room(&im.tree, thing, None, radius).unwrap());
        assert_eq!(ends.blocked, None, "{solids}, {radius} mm: both ends clear");
        assert_eq!(
            room.blocked,
            refused.then_some("link-no-room"),
            "{solids}, a body of radius {radius} mm"
        );
    }
}

// --- The exact test against a sampled one, by separate arithmetic. ---

/// A small generator of whole numbers (xorshift), seeded: the same cases every run.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    /// From `lo` to `hi` inclusive.
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo + 1) as u64) as i64
    }
}

/// The distance from `p` to the outline `ring` on the plan; inside it, less the distance to its nearest edge.
fn plan_distance(p: [f64; 2], ring: &[[f64; 2]; 4]) -> f64 {
    let mut signs = [0i32; 2];
    let mut least = f64::INFINITY;
    for k in 0..4 {
        let (a, b) = (ring[k], ring[(k + 1) % 4]);
        let (ex, ez) = (b[0] - a[0], b[1] - a[1]);
        let (px, pz) = (p[0] - a[0], p[1] - a[1]);
        let c = ex * pz - ez * px;
        if c > 0.0 {
            signs[0] += 1;
        } else if c < 0.0 {
            signs[1] += 1;
        }
        let l2 = ex * ex + ez * ez;
        let t = if l2 > 0.0 {
            ((px * ex + pz * ez) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (dx, dz) = (px - t * ex, pz - t * ez);
        least = least.min((dx * dx + dz * dz).sqrt());
    }
    if signs[0] == 0 || signs[1] == 0 {
        -least
    } else {
        least
    }
}

/// A random case: a line of two to four points, a box turned on the plan, a body's reach. Everything within a few
/// metres, in whole micrometres, with stretches level, rising, falling and straight up.
fn case(rng: &mut Rng) -> (Vec<Vec3>, Solid, i64) {
    let n = rng.range(2, 4);
    let mut line = vec![Vec3::new(
        rng.range(-2_000_000, 2_000_000),
        rng.range(0, 1_000_000),
        rng.range(-2_000_000, 2_000_000),
    )];
    for _ in 1..n {
        let last = line[line.len() - 1];
        let level = rng.range(0, 3) == 0;
        let upright = rng.range(0, 11) == 0;
        let step = |rng: &mut Rng| rng.range(-1_500_000, 1_500_000);
        line.push(Vec3::new(
            if upright { last.x } else { last.x + step(rng) },
            if level {
                last.y
            } else {
                last.y + rng.range(-1_200_000, 1_200_000)
            },
            if upright { last.z } else { last.z + step(rng) },
        ));
    }
    // A box of half-sizes hx, hz about a centre, turned by a whole-number direction (c, s) / m.
    let (cx, cz) = (
        rng.range(-2_500_000, 2_500_000),
        rng.range(-2_500_000, 2_500_000),
    );
    let (hx, hz) = (rng.range(1_000, 1_200_000), rng.range(1_000, 1_200_000));
    let (c, s, m) = [
        (1, 0, 1),
        (0, 1, 1),
        (3, 4, 5),
        (4, 3, 5),
        (5, 12, 13),
        (-3, 4, 5),
        (8, 15, 17),
        (-12, 5, 13),
    ][rng.range(0, 7) as usize];
    let corner = |u: i64, v: i64| [cx + (u * c - v * s) / m, cz + (u * s + v * c) / m];
    let y0 = rng.range(-500_000, 2_500_000);
    let solid = Solid {
        ring: [
            corner(-hx, -hz),
            corner(hx, -hz),
            corner(hx, hz),
            corner(-hx, hz),
        ],
        y0,
        y1: y0 + rng.range(1_000, 2_800_000),
        loose: false,
    };
    let reach = [260_000, 340_000, 400_000, 520_000, 1_000][rng.range(0, 4) as usize];
    (line, solid, reach)
}

/// A box by its sides, mm.
fn box_mm(x: [i64; 2], z: [i64; 2], y: [i64; 2]) -> Solid {
    Solid {
        ring: [
            [x[0] * 1000, z[0] * 1000],
            [x[1] * 1000, z[0] * 1000],
            [x[1] * 1000, z[1] * 1000],
            [x[0] * 1000, z[1] * 1000],
        ],
        y0: y[0] * 1000,
        y1: y[1] * 1000,
        loose: false,
    }
}

/// What the sampled test finds on one case: whether some sample overlaps the box by more than `HAIR` on the plan
/// and in height (`deep`); whether some sample comes within `slack` of overlapping (`near`); and whether the rule
/// for what carries a line holds at the samples, taken strictly (`carried_strict`) and with a sample's slack
/// (`carried_loose`): the centre over the outline within the body's reach along the line of the feet a step below
/// the top or higher, and no sample over the outline with part of the body's span under the solid's underside
/// (`under_strict` when one plainly is, `under_loose` when one may be).
struct Sampled {
    deep: bool,
    near: bool,
    carried_strict: bool,
    carried_loose: bool,
    under_strict: bool,
    under_loose: bool,
    /// A reading of its own, sample by sample, of what no rule may pass: at some sample the centre is plainly over
    /// the outline with the body's span plainly through the solid's, and, walking on from there either way while
    /// the centre stays over the outline (or on its edge, [`EDGE`]) and then no further than the body's reach, the
    /// feet never come within a step of the solid's top. It asks each such sample, where `carried_*` ask the line as a whole.
    through: bool,
}

/// µm: more than the exact test's rounding of a point (half a micrometre each way) and of a length.
const HAIR: f64 = 4.0;

/// µm: how far outside a box the rule still takes the centre to be on its edge (facts are whole millimetres).
const EDGE: f64 = 2_000.0;

/// The least distance between a member of `a` and one of `b`, each in rising order; infinite when either is empty.
fn least_gap(a: &[f64], b: &[f64]) -> f64 {
    let (mut i, mut j, mut least) = (0, 0, f64::INFINITY);
    while i < a.len() && j < b.len() {
        least = least.min((a[i] - b[j]).abs());
        if a[i] < b[j] {
            i += 1;
        } else {
            j += 1;
        }
    }
    least
}

/// `spacing` is the most between two samples, µm, on the plan and in height.
fn sampled(line: &[Vec3], s: &Solid, reach: i64, spacing: f64) -> Sampled {
    let ring = s.ring.map(|c| [c[0] as f64, c[1] as f64]);
    let (lo, hi) = (BODY_LOW as f64 * 1000.0, BODY_HIGH as f64 * 1000.0);
    let (y0, y1) = (s.y0 as f64, s.y1 as f64);
    let r = reach as f64;
    let mut out = Sampled {
        deep: false,
        near: false,
        carried_strict: false,
        carried_loose: false,
        under_strict: false,
        under_loose: false,
        through: false,
    };
    // Every sample in the line's order: how far along, whether the centre may be over the outline, whether the body
    // is plainly through the solid there, and whether the feet may be a step below the top or higher.
    let mut each: Vec<(f64, bool, bool, bool)> = Vec::new();
    // How far along the line (on the plan) each sample is at which the centre is over the outline (strictly,
    // loosely), and each at which the feet are a step below the top or higher (strictly, loosely).
    let (mut over_at, mut high_at): ([Vec<f64>; 2], [Vec<f64>; 2]) = Default::default();
    let mut walked = 0.0;
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let d = [(b.x - a.x) as f64, (b.y - a.y) as f64, (b.z - a.z) as f64];
        let plan = (d[0] * d[0] + d[2] * d[2]).sqrt();
        let long = plan.max(d[1].abs());
        let steps = ((long / spacing).ceil() as usize).max(1);
        // The most a sample's neighbour differs from it: on the plan, in height.
        let (gap, rise) = (plan / steps as f64, d[1].abs() / steps as f64);
        for k in 0..=steps {
            let t = k as f64 / steps as f64;
            let p = [a.x as f64 + d[0] * t, a.z as f64 + d[2] * t];
            let feet = a.y as f64 + d[1] * t;
            let dist = plan_distance(p, &ring);
            // The body from `feet + lo` to `feet + hi` against the box from `y0` to `y1`.
            let overlap = (feet + hi - y0).min(y1 - (feet + lo));
            out.deep |= dist < r - HAIR && overlap > HAIR;
            out.near |= dist < r + gap + HAIR && overlap > -rise - HAIR;
            let at = walked + plan * t;
            if dist <= 0.0 {
                over_at[0].push(at);
            }
            out.under_strict |= dist < -HAIR && feet < y0 - lo - HAIR;
            out.under_loose |= dist <= gap + HAIR && feet < y0 - lo + rise + HAIR;
            if dist <= gap + HAIR {
                over_at[1].push(at);
            }
            if feet >= y1 - lo + HAIR {
                high_at[0].push(at);
            }
            if feet >= y1 - lo - rise - HAIR {
                high_at[1].push(at);
            }
            each.push((
                at,
                dist <= EDGE + gap + HAIR,
                dist < -HAIR && overlap > HAIR,
                feet >= y1 - lo - rise - HAIR,
            ));
        }
        walked += plan;
    }
    // Strictly: within the reach less a hair and what the exact test rounds each stretch's length up by, and
    // nowhere near under it.
    out.carried_strict = !out.under_loose
        && least_gap(&over_at[0], &high_at[0]) < r - HAIR - 2.0 * line.len() as f64;
    // Loosely: a sample's travel and a hair further at each end, and nowhere plainly under it.
    out.carried_loose =
        !out.under_strict && least_gap(&over_at[1], &high_at[1]) < r + 2.0 * spacing + 2.0 * HAIR;
    // Each unbroken run of samples that may be over the outline with one plainly through the solid: the feet come
    // near the top somewhere from the reach before it to the reach after it, loosely, or the body is through it.
    let slack = r + 2.0 * spacing + 2.0 * HAIR + 2.0 * line.len() as f64;
    let mut i = 0;
    while i < each.len() {
        if !each[i].1 {
            i += 1;
            continue;
        }
        let mut j = i;
        while j + 1 < each.len() && each[j + 1].1 {
            j += 1;
        }
        if each[i..=j].iter().any(|e| e.2) {
            let (from, to) = (each[i].0 - slack, each[j].0 + slack);
            out.through |= !each.iter().any(|e| e.3 && e.0 >= from && e.0 <= to);
        }
        i = j + 1;
    }
    out
}

/// Runs `n` cases from `seed`; returns how many the exact test called met, how many of those it left out as
/// carrying the line, and how many the sampled test found deep.
fn differential(seed: u64, n: usize, spacing: f64) -> [usize; 4] {
    let mut rng = Rng(seed);
    let mut counts = [0; 4];
    for k in 0..n {
        let (line, solid, reach) = case(&mut rng);
        let back: Vec<Vec3> = line.iter().rev().copied().collect();
        let one = [solid];
        let exact = !met(&line, &one, reach).is_empty();
        assert_eq!(
            exact,
            !met(&back, &one, reach).is_empty(),
            "case {k}: met the same both ways: {line:?} {:?} {reach}",
            one[0]
        );
        let lifted = carries(&line, &one[0], reach);
        assert_eq!(
            lifted,
            carries(&back, &one[0], reach),
            "case {k}: carried the same both ways: {line:?} {:?} {reach}",
            one[0]
        );
        let found = sampled(&line, &one[0], reach, spacing);
        // No false pass: a sampled overlap is met.
        assert!(
            !found.deep || exact,
            "case {k}: a sampled point overlaps what the exact test passes: {line:?} {:?} {reach}",
            one[0]
        );
        // No refusal out of nothing: what is met has a sample at it, within a sample's travel.
        assert!(
            !exact || found.near,
            "case {k}: the exact test meets what no sample comes near: {line:?} {:?} {reach}",
            one[0]
        );
        // What is forgiven is what the rule says, and what the rule plainly says is forgiven.
        assert!(
            !lifted || found.carried_loose,
            "case {k}: carried, against the rule: {line:?} {:?} {reach}",
            one[0]
        );
        // The rule asks each pass and each run of meeting stretches; on a line of one stretch there is one of each,
        // and what the line as a whole plainly satisfies is carried.
        assert!(
            !(found.carried_strict && line.len() == 2) || lifted,
            "case {k}: not carried, against the rule: {line:?} {:?} {reach}",
            one[0]
        );
        // The reading of its own: nothing carried is gone through at a sample with no way out over its top.
        assert!(
            !lifted || !found.through,
            "case {k}: carried, and a sampled point is through it with its top out of reach: {line:?} {:?} {reach}",
            one[0]
        );
        let way = !in_the_way(&line, &one, reach).is_empty();
        assert_eq!(
            way,
            exact && !lifted,
            "case {k}: in the way is met and not carried"
        );
        counts[0] += usize::from(exact);
        counts[1] += usize::from(exact && lifted);
        counts[2] += usize::from(found.deep);
        counts[3] += usize::from(found.through);
    }
    counts
}

#[test]
fn the_exact_test_passes_nothing_a_sampled_test_refuses() {
    let n = 10_000;
    let [met, carried, deep, through] = differential(0x8412_0001, n, 3_000.0);
    println!(
        "{n} cases: {met} met by the exact test, {carried} of them carried; {deep} deep by samples, {through} gone through with the top out of reach"
    );
    assert!(through > n / 20, "{through} gone through");
    // The reading of its own finds what the whole-line reading passes: a wall gone through at floor level and
    // passed over later with the feet near its top. Carried as a whole line, gone through by samples; in the way.
    let wall = [box_mm([1000, 1100], [-400, 1400], [0, 1000])];
    let line = [
        Vec3::new(0, 0, 0),
        Vec3::new(2_000_000, 0, 0),
        Vec3::new(2_000_000, 800_000, 1_000_000),
        Vec3::new(0, 800_000, 1_000_000),
    ];
    let found = sampled(&line, &wall[0], 340_000, 3_000.0);
    assert!(found.carried_strict && found.through);
    assert!(!carries(&line, &wall[0], 340_000));
    assert_eq!(in_the_way(&line, &wall, 340_000).len(), 1);
    // The cases are worth having: plenty of each answer.
    assert!(met > n / 10 && met < n - n / 10, "{met} met");
    assert!(carried > 10, "{carried} carried");
    assert!(deep > n / 10, "{deep} deep");
}

/// The same over twenty million cases, sampled twice as finely:
/// `cargo test -p sim --release --test crossing_readings at_length -- --ignored --nocapture`.
#[test]
#[ignore = "a measure: twenty million cases, minutes in a release build"]
fn the_exact_test_passes_nothing_a_sampled_test_refuses_at_length() {
    let parts: Vec<[usize; 4]> = std::thread::scope(|s| {
        let runs: Vec<_> = (0..10u64)
            .map(|part| {
                s.spawn(move || differential(0x8412_1000 + part * 7_919, 2_000_000, 1_500.0))
            })
            .collect();
        runs.into_iter()
            .map(|h| h.join().expect("a part"))
            .collect()
    });
    let mut total = [0; 4];
    for c in parts {
        for (sum, part) in total.iter_mut().zip(c) {
            *sum += part;
        }
    }
    println!(
        "20000000 cases: {} met by the exact test, {} of them carried; {} deep by samples, {} gone through with the top out of reach",
        total[0], total[1], total[2], total[3]
    );
    assert!(total[1] > 1_000, "{} carried", total[1]);
}

/// What the check costs where it is paid, at a building's read: every building of Eden read by its ends and with
/// room, by itself, the best of five each; and the check's own geometry, every crossing's line against what its
/// building holds. Needs Eden's exported facts (`.local/import-eden/eden-2026.facts.json`):
/// `cargo test -p sim --release --test crossing_readings costs -- --ignored --nocapture`.
#[test]
#[ignore = "a measure: needs Eden's exported facts file; release build"]
fn the_room_check_costs_a_small_part_of_reading_a_building() {
    use std::time::Instant;
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text = std::fs::read_to_string(path).expect("export Eden's facts first");
    let im = import_eden::load(&text).expect("Eden loads");
    let t0 = Instant::now();
    let (t, _) = common::town_of(im, b"souls/crossing-cost/1");
    let town_ms = t0.elapsed().as_millis();
    let things: Vec<_> = t
        .buildings
        .iter()
        .map(|b| b.thing)
        .filter(|&b| b != t.ground)
        .collect();
    let best = |f: &dyn Fn()| {
        (0..5)
            .map(|_| {
                let t0 = Instant::now();
                f();
                t0.elapsed().as_nanos()
            })
            .min()
            .unwrap()
    };
    let (mut ends_ns, mut room_ns, mut worst) = (0u128, 0u128, (0i128, 0u128, 0u128));
    let (mut lines, mut stretches, mut boxes, mut check_ns) = (0usize, 0usize, 0usize, 0u128);
    let reach = (HUMAN_RADIUS + sim::ground::MARGIN) * 1000;
    for &thing in &things {
        let a = best(&|| {
            let _ = Building::read_by_ends(&t.tree, thing, None, HUMAN_RADIUS);
        });
        let b = best(&|| {
            let _ = Building::read_with_room(&t.tree, thing, None, HUMAN_RADIUS);
        });
        ends_ns += a;
        room_ns += b;
        if b as i128 - a as i128 > worst.0 {
            worst = (b as i128 - a as i128, a, b);
        }
        // The geometry alone: each line the ends offer against the building's boxes.
        let Ok(by_ends) = Building::read_by_ends(&t.tree, thing, None, HUMAN_RADIUS) else {
            continue;
        };
        let h = t.tree.handle(thing).unwrap();
        let solids = sim::ground::scene::solids_under(&t.tree, h, h).unwrap();
        let walked: Vec<_> = by_ends
            .links
            .iter()
            .filter(|l| l.kind != Kind::Doorway && l.blocked.is_none())
            .collect();
        lines += walked.len();
        stretches += walked.iter().map(|l| l.line.len() - 1).sum::<usize>();
        boxes += walked.len() * solids.len();
        check_ns += best(&|| {
            for l in &walked {
                std::hint::black_box(in_the_way(&l.line, &solids, reach));
            }
        });
    }
    println!(
        "Eden: the town built in {town_ms} ms (the check {}); {} buildings read by themselves: by ends {} ms, with room {} ms, the difference {} ms ({:.2} % of the read); the worst building {} us more ({} us by ends, {} us with room)",
        if sim::links::WHOLE_BODY { "on" } else { "off" },
        things.len(),
        ends_ns / 1_000_000,
        room_ns / 1_000_000,
        (room_ns as i128 - ends_ns as i128) / 1_000_000,
        (room_ns as f64 - ends_ns as f64) * 100.0 / ends_ns as f64,
        worst.0 / 1_000,
        worst.1 / 1_000,
        worst.2 / 1_000
    );
    println!(
        "Eden: the geometry alone: {lines} crossings ({stretches} stretches) against {boxes} boxes in all: {} us, {} ns a crossing, {} ns a box",
        check_ns / 1_000,
        check_ns / lines.max(1) as u128,
        check_ns / boxes.max(1) as u128
    );
    // Expected: tens of nanoseconds a box, microseconds a crossing, under a hundredth of a building's read.
    assert!(
        check_ns / (lines.max(1) as u128) < 100_000,
        "under 100 us a crossing"
    );
}
