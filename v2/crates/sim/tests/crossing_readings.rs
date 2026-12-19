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
//! - **What is forgiven is what the rule says.** Every met solid the exact test leaves out as carrying the line
//!   has, by the same separate arithmetic, a point where the centre is over its outline and, within the body's
//!   reach along the line, a point where the feet stand no lower than a step below its top.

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
                assert_eq!(room.blocked, Some(why), "{solids}: refused before, refused now");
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
    assert_eq!(refused_by_ends, 2, "the control: two cases the ends alone refuse");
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

/// The distance from `p` to the outline `ring` on the plan, 0 inside it.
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
        0.0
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
        ring: [corner(-hx, -hz), corner(hx, -hz), corner(hx, hz), corner(-hx, hz)],
        y0,
        y1: y0 + rng.range(1_000, 2_800_000),
        loose: false,
    };
    let reach = [260_000, 340_000, 400_000, 520_000, 1_000][rng.range(0, 4) as usize];
    (line, solid, reach)
}

/// What the sampled test finds on one case: whether some sample overlaps the box by more than `HAIR` on the plan
/// and in height (`deep`); whether some sample comes within `slack` of overlapping (`near`); and whether the rule
/// for what carries a line holds at the samples, taken strictly (`carried_strict`) and with a sample's slack
/// (`carried_loose`).
struct Sampled {
    deep: bool,
    near: bool,
    carried_strict: bool,
    carried_loose: bool,
}

/// µm: more than the exact test's rounding of a point (half a micrometre each way) and of a length.
const HAIR: f64 = 4.0;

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
    };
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
            if dist == 0.0 {
                over_at[0].push(at);
            }
            if dist <= gap + HAIR {
                over_at[1].push(at);
            }
            if feet >= y1 - lo + HAIR {
                high_at[0].push(at);
            }
            if feet >= y1 - lo - rise - HAIR {
                high_at[1].push(at);
            }
        }
        walked += plan;
    }
    // Strictly: within the reach less a hair and what the exact test rounds each stretch's length up by.
    out.carried_strict =
        least_gap(&over_at[0], &high_at[0]) < r - HAIR - 2.0 * line.len() as f64;
    // Loosely: a sample's travel and a hair further at each end.
    out.carried_loose = least_gap(&over_at[1], &high_at[1]) < r + 2.0 * spacing + 2.0 * HAIR;
    out
}

/// Runs `n` cases from `seed`; returns how many the exact test called met, how many of those it left out as
/// carrying the line, and how many the sampled test found deep.
fn differential(seed: u64, n: usize, spacing: f64) -> [usize; 3] {
    let mut rng = Rng(seed);
    let mut counts = [0; 3];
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
        assert!(
            !found.carried_strict || lifted,
            "case {k}: not carried, against the rule: {line:?} {:?} {reach}",
            one[0]
        );
        let way = !in_the_way(&line, &one, reach).is_empty();
        assert_eq!(way, exact && !lifted, "case {k}: in the way is met and not carried");
        counts[0] += usize::from(exact);
        counts[1] += usize::from(exact && lifted);
        counts[2] += usize::from(found.deep);
    }
    counts
}

#[test]
fn the_exact_test_passes_nothing_a_sampled_test_refuses() {
    let n = 4_000;
    let [met, carried, deep] = differential(0x8412_0001, n, 3_000.0);
    println!("{n} cases: {met} met by the exact test, {carried} of them carried; {deep} deep by samples");
    // The cases are worth having: plenty of each answer.
    assert!(met > n / 10 && met < n - n / 10, "{met} met");
    assert!(carried > 10, "{carried} carried");
    assert!(deep > n / 10, "{deep} deep");
}

/// The same over a million cases, sampled twice as finely:
/// `cargo test -p sim --release --test crossing_readings -- --ignored --nocapture`.
#[test]
#[ignore = "a million cases: minutes in a release build"]
fn the_exact_test_passes_nothing_a_sampled_test_refuses_at_length() {
    let parts: Vec<[usize; 3]> = std::thread::scope(|s| {
        let runs: Vec<_> = (0..10u64)
            .map(|part| s.spawn(move || differential(0x8412_1000 + part * 7_919, 100_000, 1_500.0)))
            .collect();
        runs.into_iter().map(|h| h.join().expect("a part")).collect()
    });
    let mut total = [0; 3];
    for c in parts {
        for k in 0..3 {
            total[k] += c[k];
        }
    }
    println!(
        "1000000 cases: {} met by the exact test, {} of them carried; {} deep by samples",
        total[0], total[1], total[2]
    );
    assert!(total[1] > 1_000, "{} carried", total[1]);
}
