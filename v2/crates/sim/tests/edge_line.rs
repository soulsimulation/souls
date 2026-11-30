//! #5650: a walker's line past the edge of its ground square. The line ends at the edge of the piece it was searched
//! on, and goes on to the next portal or the goal only by a way that leads there: straight where that is clear, else
//! the next piece's own line. Before, it always went on straight, through whatever stood in the way: a walker within
//! reach of the edge aimed through it, slid back along it, and was sent to the same edge again until its order ended.
//!
//! The ignored tests are measurements: `sweep` prints how walks round random boxes by square edges end, one line each,
//! to compare two builds by, and `timing` what a line and a tick cost.

// Times its own runs: the wall-clock rule (K7) binds the engine, not this test.
#![allow(clippy::disallowed_methods)]

mod common;
#[path = "edge_line/probe.rs"]
mod probe;

use common::{arrived, dist, id, stand, town_of, walk};
use replica::pose::{Frame, Pose, Quat, Vec3};
use sim::host::Runner;
use sim::unstick::{Ladder, Rung};
use sim::walk::town::{Spent, Town};
use skills::route::AT_GOAL;

const SPEED: i64 = 1_400_000; // µm a second: today's walking pace
const TICK: i64 = 50_000; // µs: 20 ticks a second

fn v(x: i64, z: i64) -> Vec3 {
    Vec3::new(x * 1000, 0, z * 1000)
}

/// A thing at `pose` (x and z mm, its turn in thousandths of a degree) with boxes `[cx, cz, hx, hz]` (mm, its own
/// frame), each 2 m high.
fn thing(n: usize, pose: [i64; 3], boxes: &[[i64; 4]]) -> String {
    let [x, z, yaw] = pose;
    let boxes: Vec<String> = boxes
        .iter()
        .map(|[cx, cz, hx, hz]| format!("[{cx}, {cz}, {hx}, {hz}, 0, 0, 1980, 1, 0]"))
        .collect();
    format!(
        r#"{{"id": "e_{n}", "def": "core-block@1", "ref": "core-block@1", "parent": null,
            "pose": [{x}, 0, {z}, {yaw}], "world": [{x}, 0, {z}, {yaw}], "scale_ppm": 1000000,
            "solids": [{}]}}"#,
        boxes.join(", ")
    )
}

/// Flat open ground from -32 m to 32 m both ways (16 squares of 16 m, so x = 0 and z = 0 are square edges), with
/// `things` on it.
fn world(things: &[String]) -> Town {
    let tile = |tx: i64, tz: i64| {
        format!(
            r#"{{"tx": {tx}, "tz": {tz}, "heights": "AAAAAAAAAAAAAAAAAAAAAA==", "classes": "AA=="}}"#
        )
    };
    let text = format!(
        r#"{{"format": "souls/import-eden/1",
          "kinds": [{{"ref": "core-block@1", "hash": "ab", "name": "core:block", "form": "point"}}],
          "things": [{}], "doors": [], "places": [], "bake": {{}}, "byRef": {{}},
          "ground": {{"tileM": 32, "tiles": [{}]}}}}"#,
        things.join(", "),
        [tile(-1, -1), tile(0, -1), tile(-1, 0), tile(0, 0)].join(", ")
    );
    town_of(
        import_eden::load(&text).expect("the world loads"),
        b"souls/edge-line-test/1",
    )
    .0
}

/// Whether a body stands at `at` on the open ground.
fn held(t: &Town, at: Vec3) -> bool {
    let frame = Frame {
        node: t.ground,
        slot: None,
    };
    t.surfaces[&t.ground]
        .place(id(9), frame, at, Quat::IDENTITY)
        .is_ok()
}

/// The points of the line the engine finds from `from` to `to` (µm; the line's own printed form: its fields are
/// private), and whether it ends at `to`.
fn line(t: &mut Town, from: Vec3, to: Vec3) -> Result<(Vec<[i64; 2]>, bool), &'static str> {
    let body = stand(t, id(8), t.ground, from);
    let text = match t.line(&body, to) {
        Ok(l) => format!("{l:?}"),
        Err(e) => return Err(e.name),
    };
    let from = text.find("points: ").expect("its points") + "points: ".len();
    let end = from + text[from..].find(", next:").expect("the field after them");
    let n: Vec<i64> = text[from..end]
        .split(|c: char| c != '-' && !c.is_ascii_digit())
        .filter(|s| !s.is_empty())
        .map(|s| s.parse().unwrap())
        .collect();
    assert!(n.len() >= 4 && n.len() % 2 == 0, "its points: {text}");
    Ok((
        n.chunks(2).map(|p| [p[0], p[1]]).collect(),
        text.contains("whole: true"),
    ))
}

/// One walk: where the body was after each tick, where it stood at each line searched for, when it arrived, how its
/// order ended if it did not, and what its corners cost.
struct Walked {
    rows: Vec<Vec3>,
    searched: Vec<Vec3>,
    arrived: Option<i64>,
    ended: Vec<String>,
    spent: Spent,
}

impl Walked {
    fn end(&self) -> Vec3 {
        *self.rows.last().expect("a row")
    }

    /// The way walked, µm.
    fn length(&self) -> i64 {
        self.rows.windows(2).map(|w| dist(w[0], w[1])).sum()
    }

    /// The first bytes of a hash of every row.
    fn digest(&self) -> String {
        let bytes: Vec<u8> = self
            .rows
            .iter()
            .flat_map(|p| [p.x, p.y, p.z])
            .flat_map(i64::to_le_bytes)
            .collect();
        replica::encode::to_hex(&replica::ids::sha256(&bytes)[..8])
    }

    /// How often it turned back along `axis` (in thousandths), each turn counted once it has gone 300 mm the other way.
    fn turns(&self, axis: [i64; 2]) -> usize {
        let along = |p: &Vec3| (p.x * axis[0] + p.z * axis[1]) / 1000;
        let (mut far, mut way, mut n) = (along(&self.rows[0]), 0i64, 0);
        for a in self.rows.iter().map(along) {
            if way == 0 {
                if (a - far).abs() >= 300_000 {
                    (way, far) = ((a - far).signum(), a);
                }
            } else if (a - far) * way > 0 {
                far = a;
            } else if (far - a) * way >= 300_000 {
                (way, far, n) = (-way, a, n + 1);
            }
        }
        n
    }

    fn text(&self) -> String {
        format!(
            "arrived {:?} ms, {} ticks, {} mm walked, at ({}, {}) mm, ended {:?}; lines: {} new, {} off, {} at a \
             piece's end, {} refused; rows {}",
            self.arrived.map(|t| t / 1000),
            self.rows.len() - 1,
            self.length() / 1000,
            self.end().x / 1000,
            self.end().z / 1000,
            self.ended,
            self.spent.lines_new,
            self.spent.lines_off,
            self.spent.lines_end,
            self.spent.lines_blocked,
            self.digest()
        )
    }
}

/// The walk skill, run by the host with the never-stuck ladder, from `start` to `goal` with nobody else there, for at
/// most 60 s. The refusal's name when it has no plan.
fn walked(t: &mut Town, start: Vec3, goal: Vec3) -> Result<Walked, &'static str> {
    let (me, ground) = (id(1), t.ground);
    t.spent.set(Spent::default());
    let body = stand(t, me, ground, start);
    let (mut r, mut l) = (Runner::new(TICK), Ladder::new());
    let legs = walk(&mut r, t, body, SPEED, ground, goal).map_err(|e| e.name)?;
    l.add(me, id(10_001), SPEED, ground, goal, legs);
    let lines = |t: &Town| {
        let s = t.spent.get();
        s.lines_new + s.lines_off + s.lines_end + s.lines_blocked
    };
    let (mut rows, mut searched) = (vec![body.pose.position], Vec::new());
    while !r.runs.is_empty() && rows.len() <= 1_200 {
        let (before, at) = (lines(t), rows[rows.len() - 1]);
        l.step(&mut r, t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        rows.push(r.controller.body(me).expect("the body").pose.position);
        if lines(t) > before {
            searched.push(at);
        }
    }
    let ended = l.log.iter().filter_map(|rec| match &rec.rung {
        Rung::Ended { name, detail } => Some(format!("{name}: {detail}")),
        _ => None,
    });
    Ok(Walked {
        rows,
        searched,
        arrived: arrived(&r, me),
        ended: ended.collect(),
        spent: t.spent.get(),
    })
}

/// A walk that must end at its goal: printed, and how it failed when it does not (how often it turned back along
/// `axis`, and the line it was given).
fn reaches(what: &str, t: &mut Town, start: Vec3, goal: Vec3, axis: [i64; 2]) -> Walked {
    let given = line(t, start, goal);
    let w = walked(t, start, goal).unwrap_or_else(|e| panic!("{what}: no plan: {e}"));
    println!(
        "{what}: {}; {} turns back; its first line {given:?}",
        w.text(),
        w.turns(axis)
    );
    assert!(
        w.arrived.is_some() && dist(w.end(), goal) <= AT_GOAL,
        "{what}: did not reach its goal, {} mm off: turned back {} times, its first line {given:?}: {}",
        dist(w.end(), goal) / 1000,
        w.turns(axis),
        w.text()
    );
    w
}

/// #5647's flight where it lay across x = 0, in whole millimetres: two sides 2.5 m long and 38 mm thick, 862 mm apart.
fn flight() -> Town {
    let t = world(&[thing(
        1,
        [287, 5716, 69_095],
        &[[0, -431, 1250, 19], [0, 431, 1250, 19]],
    )]);
    // The body's ground between the sides is a strip 144 mm wide, as #5647 read it on the kept world's ground.
    let across = |mm: i64| Vec3::new(287_000 + mm * 934, 0, 5_716_000 + mm * 357);
    let strip: Vec<bool> = [-80, -70, 0, 70, 80].map(|a| held(&t, across(a))).into();
    assert_eq!(strip, [false, true, true, true, false], "the strip");
    t
}

/// The refused Soul's place between the flight's sides, 90 mm from x = 0, and the goal it was refused.
fn refused() -> (Vec3, Vec3) {
    (
        Vec3::new(32_390, 0, 6_474_955),
        Vec3::new(-2_200_000, 0, 2_500_000),
    )
}

/// A slanted fence 13 m long across z = 0, and a crate beside it: between them, the ground of one square meets the
/// next in a gap 1.4 m wide about (8, 0). The fence runs 12 m on one side of z = 0 and 1 m on the other.
fn fence_and_crate() -> Town {
    let t = world(&[thing(
        1,
        [8_000, 0, -30_000],
        &[[5_500, -750, 6_500, 50], [-500, 1_200, 1_000, 500]],
    )]);
    let gap: Vec<bool> = [7_200, 7_400, 8_000, 8_600, 8_800]
        .map(|x| held(&t, v(x, 0)))
        .into();
    assert_eq!(gap, [false, true, true, true, false], "the gap");
    t
}

/// How far the flight's and the fence's sides run along x and z, in thousandths.
const ALONG_FLIGHT: [i64; 2] = [357, -934];
const ALONG_FENCE: [i64; 2] = [866, 500];

#[test]
fn a_walk_from_inside_a_loose_flight_across_an_edge_reaches_its_goal() {
    let (start, goal) = refused();
    reaches("the flight", &mut flight(), start, goal, ALONG_FLIGHT);
}

/// Main's lines go through the fence too (below), but its walk there and the next both reached their goals at
/// 5cdcb3c2c: neither showed the loop.
#[test]
fn a_walk_between_a_fence_and_a_crate_across_an_edge_reaches_its_goal() {
    let t = &mut fence_and_crate();
    reaches(
        "the fence, next square",
        t,
        v(8_260, 150),
        v(11_000, -1_000),
        ALONG_FENCE,
    );
}

/// The line goes on to the next portal, not the goal: the same gap, to a goal two squares on.
#[test]
fn a_walk_across_an_edge_to_a_goal_two_squares_on_reaches_it() {
    let t = &mut fence_and_crate();
    reaches(
        "the fence, two squares on",
        t,
        v(8_260, 150),
        v(18_000, -9_000),
        ALONG_FENCE,
    );
}

/// Whether the straight way from `a` to `b` (µm) lies on ground a body can stand on, within 2 mm: a line touches the
/// corners it goes round, and a point on one may be rounded off the ground.
fn clear(t: &Town, a: [i64; 2], b: [i64; 2]) -> bool {
    let n = 400;
    let near = [[0, 0], [2_000, 0], [-2_000, 0], [0, 2_000], [0, -2_000]];
    (0..=n).all(|k| {
        let at = [0, 1].map(|i| a[i] + (b[i] - a[i]) * k / n);
        near.iter()
            .any(|o| held(t, Vec3::new(at[0] + o[0], 0, at[1] + o[1])))
    })
}

/// A line's stretches past the square's edge are ones a body can walk, and a whole line ends at its goal.
fn line_is_clear(what: &str, mut t: Town, from: Vec3, to: Vec3, whole: bool) {
    let (points, is_whole) = line(&mut t, from, to).expect("a line");
    println!("{what}: {points:?}, whole {is_whole}");
    assert_eq!(is_whole, whole, "{what}");
    if whole {
        assert_eq!(*points.last().unwrap(), [to.x, to.z], "{what}: its goal");
    }
    for s in points.windows(2) {
        assert!(clear(&t, s[0], s[1]), "{what}: through a thing: {s:?}");
    }
}

#[test]
fn a_line_to_a_goal_in_the_next_square_goes_round_the_flight() {
    let (start, goal) = refused();
    line_is_clear("the flight", flight(), start, goal, true);
}

#[test]
fn a_line_to_a_goal_in_the_next_square_goes_round_the_fence() {
    let (from, to) = (v(8_260, 150), v(11_000, -1_000));
    line_is_clear("the fence", fence_and_crate(), from, to, true);
}

/// The route's next portal, not its goal, is what the line goes on to.
#[test]
fn a_line_to_the_next_portal_goes_round_the_fence() {
    let (from, to) = (v(8_260, 150), v(18_000, -9_000));
    let t = fence_and_crate();
    line_is_clear("the fence, two squares on", t, from, to, false);
}

/// A line begun at the very middle of the stretch two squares share, where the first piece's line has no length left:
/// what it goes on to is a way a body can walk too.
#[test]
fn a_line_begun_on_the_edge_itself_goes_only_where_a_body_can_walk() {
    let mut t = fence_and_crate();
    let (from, to) = (v(8_260, 150), v(11_000, -1_000));
    let mut map = sim::routes::Map::build(&t.tree, t.ground, &|_| 0).expect("the map");
    let spot = |p| map.spot(t.ground, p).expect("on the ground");
    let (a, b) = (spot(from), spot(to));
    let route = map
        .route(&t.tree, a, b, sim::walk::water::WALKER)
        .expect("a route");
    let [x, z] = *route.first_line.last().expect("the edge");
    assert_eq!(z, 0, "the edge between the two squares");
    let (points, whole) = line(&mut t, v(x, z), to).expect("a line");
    println!("from the middle of the edge, ({x}, {z}) mm: {points:?}, whole {whole}");
    for s in points.windows(2) {
        assert!(clear(&t, s[0], s[1]), "through a thing: {s:?}");
    }
}

/// What must stay as it was before #5650, to the micrometre: each walk's line, whether it ends at its goal, and a
/// hash of its rows, as main's code gave them (at 5cdcb3c2c).
#[test]
fn walks_with_a_clear_way_past_the_edge_are_as_they_were() {
    let block = || world(&[thing(1, [3_000, 5_000, 0], &[[0, 0, 500, 2_000]])]);
    let cases = [
        (
            "a straight clear way across three edges",
            block(),
            v(-20_000, -3_000),
            v(20_000, -9_000),
            vec![[-20_000_000, -3_000_000], [20_000_000, -9_000_000]],
            true,
            "3697c7b4aa2c821a",
        ),
        (
            "round a box in its own square, then across an edge to the goal",
            block(),
            v(4_500, 5_200),
            v(-5_000, 5_000),
            vec![
                [4_500_000, 5_200_000],
                [4_013_572, 2_757_912],
                [3_717_536, 2_474_224],
                [2_282_464, 2_474_224],
                [1_992_978, 2_747_481],
                [62_228, 8_190_072],
                [-5_000_000, 5_000_000],
            ],
            true,
            "d59877bd3016fd56",
        ),
        (
            "round a box in its own square, then across two edges",
            block(),
            v(4_500, 5_200),
            v(-20_000, 5_600),
            vec![
                [4_500_000, 5_200_000],
                [4_013_572, 2_757_912],
                [3_717_536, 2_474_224],
                [2_282_464, 2_474_224],
                [1_992_978, 2_747_481],
                [110_707, 8_166_565],
                [-16_000_000, 8_000_000],
            ],
            false,
            "ee80c57e997d184b",
        ),
        (
            "round a box inside one square",
            block(),
            v(4_500, 5_200),
            v(1_200, 5_100),
            vec![
                [4_500_000, 5_200_000],
                [4_013_572, 2_757_912],
                [3_717_536, 2_474_224],
                [2_282_464, 2_474_224],
                [1_993_356, 2_746_920],
                [1_200_000, 5_100_000],
            ],
            true,
            "f7594331216dba93",
        ),
    ];
    for (what, mut t, from, to, was, was_whole, rows) in cases {
        let (points, whole) = line(&mut t, from, to).expect("a line");
        assert_eq!((&points, whole), (&was, was_whole), "{what}: its line");
        let w = reaches(what, &mut t, from, to, [1000, 0]);
        assert_eq!(w.digest(), rows, "{what}: its rows");
        for s in points.windows(2) {
            assert!(clear(&t, s[0], s[1]), "{what}: through a thing: {s:?}");
        }
    }
}

/// A goal no way reaches is refused by name, as before: from its own square, and from the next.
#[test]
fn a_goal_in_a_closed_pen_by_an_edge_is_refused() {
    // A pen 4 m square across x = 0: its middle is ground no way leads to.
    let mut t = world(&[thing(
        1,
        [0, 5_000, 0],
        &[
            [0, -2_000, 2_100, 100],
            [0, 2_000, 2_100, 100],
            [-2_000, 0, 100, 2_100],
            [2_000, 0, 100, 2_100],
        ],
    )]);
    for (from, to) in [
        (v(5_000, 5_000), v(500, 5_000)),
        (v(5_000, 5_000), v(-500, 5_000)),
    ] {
        assert!(held(&t, to), "the pen's middle is ground");
        assert_eq!(walked(&mut t, from, to).err(), Some("no-route"));
        assert_eq!(line(&mut t, from, to).err(), Some("no-route"));
    }
}

/// The same inputs give the same steps. A restart keeps where a body stood and not its line (nothing of a line is
/// written): a walk begun again from any of its places on a town built anew gives the same steps each time, and
/// reaches the goal.
#[test]
fn the_same_walk_gives_the_same_steps_and_a_restart_part_way_reaches_the_goal() {
    let (start, goal) = refused();
    let one = reaches("run 1", &mut flight(), start, goal, ALONG_FLIGHT);
    let two = reaches("run 2", &mut flight(), start, goal, ALONG_FLIGHT);
    assert_eq!(one.rows, two.rows, "the same steps");
    let t = flight();
    // Every half second of the walk, the edge and the flight's foot end among them.
    for k in (1..one.rows.len() - 1).step_by(10) {
        // As a world writes and reads a body's place.
        let mut pose = stand(&t, id(1), t.ground, start).pose;
        pose.position = one.rows[k];
        let kept = replica::encode::encode(&pose.to_value()).expect("kept");
        let back = replica::encode::decode(&kept).expect("read").value;
        let from = Pose::from_value(&back).expect("a pose").position;
        assert_eq!(from, one.rows[k]);
        let [a, b] = [(); 2].map(|()| walked(&mut flight(), from, goal).expect("a plan"));
        assert_eq!(a.rows, b.rows, "from tick {k}: the same steps");
        assert!(
            a.arrived.is_some() && dist(a.end(), goal) <= AT_GOAL,
            "from tick {k}: {}",
            a.text()
        );
    }
}

/// A small fixed generator (a 64-bit mix), so each scene of the sweep is the same in every build.
struct Draw(u64);

impl Draw {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn within(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo + 1) as u64) as i64
    }
}

/// Scene `n` of the sweep: two to seven boxes about the corner of four squares, long and slanted or short and square,
/// and four walks near them.
fn scene(n: u64) -> (Vec<String>, [[Vec3; 2]; 4]) {
    let mut d = Draw(n);
    let things = (0..d.within(2, 7) as usize)
        .map(|k| {
            let pose = [
                d.within(-4_000, 4_000),
                d.within(-4_000, 4_000),
                d.within(0, 359) * 1000,
            ];
            let half = match d.within(0, 2) {
                0 => [d.within(200, 800), d.within(200, 800)],
                _ => [d.within(1_000, 3_500), 50],
            };
            thing(k, pose, &[[0, 0, half[0], half[1]]])
        })
        .collect();
    let walks =
        [(); 4].map(|()| [(); 2].map(|()| v(d.within(-6_000, 6_000), d.within(-6_000, 6_000))));
    (things, walks)
}

/// How each walk of `SWEEP` scenes (500) ends, one line each, to compare two builds by, and how many of its lines go
/// through a thing (the line this build finds at each place it searched from). Only walks that start and end on the
/// ground and have a plan are counted.
#[test]
#[ignore = "a measurement: walks round random boxes by square edges, one line each"]
fn sweep() {
    let scenes = std::env::var("SWEEP").map_or(500, |n| n.parse().expect("SWEEP"));
    let (mut walks, mut reached, mut lines_through) = (0, 0, 0);
    for n in 0..scenes {
        let (things, pairs) = scene(n);
        let mut t = world(&things);
        for (k, [from, to]) in pairs.into_iter().enumerate() {
            if !held(&t, from) || !held(&t, to) {
                continue;
            }
            let w = match walked(&mut t, from, to) {
                Ok(w) => w,
                Err(e) => {
                    println!("WALK {n}.{k}: no plan, {e}");
                    continue;
                }
            };
            walks += 1;
            let ok = w.arrived.is_some() && dist(w.end(), to) <= AT_GOAL;
            reached += usize::from(ok);
            let through = |at: &Vec3| {
                let (points, _) = line(&mut t, *at, to).expect("a line");
                !points.windows(2).all(|s| clear(&t, s[0], s[1]))
            };
            let bad = w.searched.iter().map(through).filter(|b| *b).count();
            lines_through += bad;
            println!(
                "WALK {n}.{k}: {} THROUGH {bad} of {} {}",
                if ok { "reached" } else { "NOT REACHED" },
                w.searched.len(),
                w.text()
            );
        }
    }
    println!(
        "SWEEP {scenes} scenes: {walks} walks with a plan, {reached} reached their goals, {lines_through} lines \
         through a thing"
    );
}

fn ns() -> u64 {
    use std::sync::OnceLock;
    use std::time::Instant;
    static T0: OnceLock<Instant> = OnceLock::new();
    T0.get_or_init(Instant::now).elapsed().as_nanos() as u64
}

fn pct(v: &mut [u64], q: usize) -> u64 {
    v.sort_unstable();
    v[(v.len() * q / 100).min(v.len() - 1)]
}

/// What a line costs (each search, a straight-walk check and a route search among them) and what a tick costs: quiet,
/// one walker at a time; busy, 300 walkers at once through the same ground, every search on the thread that is timed.
/// On the sweep's scenes (boxes by every edge) and on the test world.
#[test]
#[ignore = "a timing run: release build"]
fn timing() {
    let lines = |what: &str, t: &mut Town, pairs: &[[Vec3; 2]]| {
        let mut took = Vec::new();
        // The first round fills the map's caches.
        for round in 0..6 {
            for [from, to] in pairs {
                let body = stand(t, id(8), t.ground, *from);
                let t0 = ns();
                let found = std::hint::black_box(t.line(&body, *to)).is_ok();
                let dt = ns() - t0;
                if found && round > 0 {
                    took.push(dt);
                }
            }
        }
        let mean = took.iter().sum::<u64>() / took.len() as u64;
        println!(
            "TIMING lines, {what}: {} timed, mean {mean} ns, median {} ns, p99 {} ns",
            took.len(),
            pct(&mut took, 50),
            pct(&mut took, 99)
        );
    };
    let mut d = Draw(7);
    let pairs = |t: &Town, d: &mut Draw, n: usize, far: i64| {
        let mut out = Vec::new();
        while out.len() < n {
            let pair = [(); 2].map(|()| v(d.within(-far, far), d.within(-far, far)));
            if pair.iter().all(|p| held(t, *p)) {
                out.push(pair);
            }
        }
        out
    };
    for n in [3, 5, 8] {
        let mut t = world(&scene(n).0);
        let p = pairs(&t, &mut d, 400, 12_000);
        lines(&format!("sweep scene {n}, up to 24 m apart"), &mut t, &p);
    }
    let town = || common::town(b"souls/edge-line-test/1").0;
    let mut t = town();
    let p = pairs(&t, &mut d, 2_000, 40_000);
    lines("the test world, up to 80 m apart", &mut t, &p);

    for n in [1usize, 300] {
        for round in 0..3 {
            let mut t = town();
            t.meter = Some(ns);
            let mut r = Runner::new(TICK);
            let mut k = 0;
            for [from, to] in &p {
                let body = stand(&t, id(k as u64 + 1), t.ground, *from);
                let ground = t.ground;
                if walk(&mut r, &mut t, body, SPEED, ground, *to).is_ok() {
                    k += 1;
                }
                if k == n {
                    break;
                }
            }
            t.spent.set(Spent::default());
            let mut took = Vec::new();
            for _ in 0..600 {
                if r.runs.is_empty() {
                    break;
                }
                let t0 = ns();
                let _ = r.tick(&mut t);
                took.push(ns() - t0);
            }
            let s = t.spent.get();
            let ticks = took.len() as u64;
            println!(
                "TIMING ticks, {n} walkers, round {round}: {ticks} ticks, mean {} ns, median {} ns, p99 {} ns; {} \
                 corner calls, {} ns each; {} straight-walk checks, {} ns each; {} route searches, {} ns each",
                took.iter().sum::<u64>() / ticks.max(1),
                pct(&mut took, 50),
                pct(&mut took, 99),
                s.corners,
                s.corner_ns / s.corners.max(1),
                s.clears,
                s.clear_ns / s.clears.max(1),
                s.searches,
                s.search_ns / s.searches.max(1),
            );
        }
    }
}
