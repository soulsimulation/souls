//! #5650: a walk past the edge of its ground square. A walker's line ends at the edge of the piece it was searched
//! on and goes straight on from there to the goal (or the next portal), whatever stands on the next piece. A walker
//! in a slanted passage across an edge turned at the edge, walked into the passage's side, slid back along it and was
//! searched for again from the first piece: the same line, so it went to and fro until its order ended
//! `goal-unreachable`, though the next piece's own line led round the side. A walker refused on that stretch and
//! offered it again now goes by the next piece's own line.
//!
//! `cargo test -p sim --release --locked --test edge_loop -- --nocapture`. The ignored tests are measurements:
//! `sweep` prints how walks by square edges end, one line each, to compare two builds by, and `timing` what a line
//! across an edge costs.

mod common;

use common::{arrived, dist, id, send, stand, town_of, walk};
use replica::pose::{Frame, Quat, Vec3};
use sim::host::{Planned, Runner};
use sim::planner::{Planner, Thread};
use sim::spots::Target;
use sim::unstick::{Ladder, Rung};
use sim::walk::town::{Spent, Town};
use skills::route::AT_GOAL;

const SPEED: i64 = 1_400_000; // µm a second: today's walking pace
const TICK: i64 = 50_000; // µs: 20 ticks a second
/// The longest a walk is ticked: 40 s.
const TICKS: usize = 800;

/// A point of the open ground, mm.
fn v(x: i64, z: i64) -> Vec3 {
    Vec3::new(x * 1000, 0, z * 1000)
}

/// A thing at `x` and `z` (mm) turned `yaw` thousandths of a degree, its walls `[cx, cz, hx, hz]` (a middle and half
/// sizes, mm, its own frame: turned, its x axis runs along (cos, -sin) and its z axis along (sin, cos)), each 2 m high.
fn thing(n: usize, [x, z, yaw]: [i64; 3], walls: &[[i64; 4]]) -> String {
    let walls: Vec<String> = walls
        .iter()
        .map(|[cx, cz, hx, hz]| format!("[{cx}, {cz}, {hx}, {hz}, 0, 0, 1980, 1, 0]"))
        .collect();
    format!(
        r#"{{"id": "e_{n}", "def": "core-block@1", "ref": "core-block@1", "parent": null,
            "pose": [{x}, 0, {z}, {yaw}], "world": [{x}, 0, {z}, {yaw}], "scale_ppm": 1000000,
            "solids": [{}]}}"#,
        walls.join(", ")
    )
}

/// Flat open ground from -32 m to 32 m both ways (squares of 16 m, so x = 0 and z = 0 are square edges), with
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
        b"souls/edge-loop-test/1",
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

/// A passage across the edge x = 0: two walls 2.5 m long and 38 mm thick, 862 mm apart, slanted 21 degrees off the
/// edge, which they cross about z = 6.47 m. A body's ground between them is a strip some 140 mm wide. It is #5647's
/// loose stair flight as it lay, in whole millimetres: its two sides, nothing of a stair.
fn passage_across_x() -> Town {
    world(&[thing(
        1,
        [287, 5716, 69_095],
        &[[0, -431, 1250, 19], [0, 431, 1250, 19]],
    )])
}

/// Where #5647's walker stood between those walls, 32 mm from the edge on the x > 0 square, and the goal it was
/// refused on the next square, behind the way the passage leads.
fn across_x() -> (Vec3, Vec3) {
    (Vec3::new(32_390, 0, 6_474_955), v(-2_200, 2_500))
}

/// How far that passage's walls run along x and z, in thousandths.
const ALONG_X: [i64; 2] = [357, -934];

/// A passage across the other edge, z = 0, another shape: two walls 3 m long and 40 mm thick, 940 mm apart, slanted
/// 30 degrees off the edge, which the strip between them (some 220 mm wide) crosses about x = 8.1 m. One wall ends
/// just short of the edge; the other runs 1.4 m on into the z < 0 square.
fn passage_across_z() -> Town {
    world(&[thing(
        1,
        [7_221, 450, 30_000],
        &[[0, -470, 1500, 20], [0, 470, 1500, 20]],
    )])
}

/// A start between those walls on the z > 0 square, 75 mm from the edge, and a goal on the z < 0 square behind the
/// way the passage leads.
fn across_z() -> (Vec3, Vec3) {
    (v(7_871, 75), v(4_085, -2_250))
}

const ALONG_Z: [i64; 2] = [866, -500];

/// One wall 4 m long along z at x = -1.5 m, inside the x < 0 square: nothing of it is near the edge x = 0.
fn wall_past_the_edge() -> Town {
    world(&[thing(1, [-1_500, 9_000, 90_000], &[[0, 0, 2000, 50]])])
}

/// A closed pen 3 m square about (-5, -5) m, inside one square.
fn pen() -> Town {
    world(&[thing(
        1,
        [-5_000, -5_000, 0],
        &[
            [0, -1500, 1550, 50],
            [0, 1500, 1550, 50],
            [-1500, 0, 50, 1550],
            [1500, 0, 50, 1550],
        ],
    )])
}

/// One walk: where the body was after each tick, when it arrived, how its order ended if it did not, and what its
/// corners cost.
struct Walked {
    rows: Vec<Vec3>,
    arrived: Option<i64>,
    ended: Vec<String>,
    spent: Spent,
}

impl Walked {
    fn end(&self) -> Vec3 {
        *self.rows.last().expect("a row")
    }

    /// The first bytes of a hash of every row.
    fn digest(&self) -> String {
        digest(&self.rows)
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
            "arrived {:?} ms, {} ticks, at ({}, {}) mm, ended {:?}; lines: {} new, {} off, {} at a piece's end, \
             {} refused, {} by the next piece's line; rows {}",
            self.arrived.map(|t| t / 1000),
            self.rows.len() - 1,
            self.end().x / 1000,
            self.end().z / 1000,
            self.ended,
            self.spent.lines_new,
            self.spent.lines_off,
            self.spent.lines_end,
            self.spent.lines_blocked,
            self.spent.lines_by_route,
            self.digest()
        )
    }
}

fn digest(rows: &[Vec3]) -> String {
    let bytes: Vec<u8> = rows
        .iter()
        .flat_map(|p| [p.x, p.y, p.z])
        .flat_map(i64::to_le_bytes)
        .collect();
    replica::encode::to_hex(&replica::ids::sha256(&bytes)[..8])
}

/// The walk skill, run by the host with the never-stuck ladder and no planner, from `start` to `goal` with nobody
/// else there, for at most [`TICKS`]. The refusal's name when it has no plan.
fn walked(t: &mut Town, start: Vec3, goal: Vec3) -> Result<Walked, &'static str> {
    let (me, ground) = (id(1), t.ground);
    t.spent.set(Spent::default());
    let body = stand(t, me, ground, start);
    let (mut r, mut l) = (Runner::new(TICK), Ladder::new());
    let legs = walk(&mut r, t, body, SPEED, ground, goal).map_err(|e| e.name)?;
    l.add(me, id(10_001), SPEED, ground, goal, legs);
    let mut rows = vec![body.pose.position];
    while !r.runs.is_empty() && rows.len() <= TICKS {
        l.step(&mut r, t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        rows.push(r.controller.body(me).expect("the body").pose.position);
    }
    let ended = l.log.iter().filter_map(|rec| match &rec.rung {
        Rung::Ended { name, detail } => Some(format!("{name}: {detail}")),
        _ => None,
    });
    Ok(Walked {
        rows,
        arrived: arrived(&r, me),
        ended: ended.collect(),
        spent: t.spent.get(),
    })
}

/// The same walker sent to `goal` through the host with the planner on a thread of its own and the runner on a
/// thread marked as the clock, as a world runs it (no ladder): its rows, and when it arrived.
fn planned(town: fn() -> Town, start: Vec3, goal: Vec3) -> (Vec<Vec3>, Option<i64>) {
    std::thread::spawn(move || {
        sim::commit::mark_clock_thread();
        let mut t = town();
        let me = id(1);
        let body = stand(&t, me, t.ground, start);
        let mut r = Runner::new(TICK);
        send(&mut r, body, SPEED, Target::new(t.ground, goal), id(10_001)).expect("sent");
        let mut p = Thread::spawn(Planner::new(t.copy().expect("a copy"))).expect("a planner");
        let mut answers = Planned::default();
        let mut rows = vec![body.pose.position];
        while !r.runs.is_empty() && rows.len() <= TICKS {
            let (wants, _) = r.tick_planned(&mut t, &answers);
            p.send(wants);
            answers = p.take(None);
            rows.push(r.controller.body(me).expect("the body").pose.position);
        }
        (rows, arrived(&r, me))
    })
    .join()
    .expect("the clock thread ran no route search")
}

/// A walk that must end at its goal within 30 s, turning back along `axis` at most three times: printed, and how it
/// failed when it does not.
fn reaches(what: &str, t: &mut Town, start: Vec3, goal: Vec3, axis: [i64; 2]) -> Walked {
    assert!(
        held(t, start) && held(t, goal),
        "{what}: a body stands at both ends"
    );
    let w = walked(t, start, goal).unwrap_or_else(|e| panic!("{what}: no plan: {e}"));
    println!("{what}: {}; {} turns back", w.text(), w.turns(axis));
    assert!(
        w.arrived.is_some_and(|at| at <= 30_000_000) && dist(w.end(), goal) <= AT_GOAL,
        "{what}: did not reach its goal in 30 s, {} mm off: turned back {} times: {}",
        dist(w.end(), goal) / 1000,
        w.turns(axis),
        w.text()
    );
    assert!(w.turns(axis) <= 3, "{what}: went to and fro: {}", w.text());
    w
}

/// The same with the planner: it arrives within 30 s, within a metre of the point it was sent to (it is given a
/// standing place by it).
fn reaches_planned(what: &str, town: fn() -> Town, start: Vec3, goal: Vec3) -> Vec<Vec3> {
    let (rows, arrived) = planned(town, start, goal);
    let end = rows[rows.len() - 1];
    println!(
        "{what}, with the planner: arrived {:?} ms, {} ticks, at ({}, {}) mm; rows {}",
        arrived.map(|t| t / 1000),
        rows.len() - 1,
        end.x / 1000,
        end.z / 1000,
        digest(&rows)
    );
    assert!(
        arrived.is_some_and(|at| at <= 30_000_000) && dist(end, goal) <= 1_000_000,
        "{what}, with the planner: did not reach its goal in 30 s, {} mm off after {} ticks",
        dist(end, goal) / 1000,
        rows.len() - 1
    );
    rows
}

#[test]
fn a_walk_out_of_a_slanted_passage_across_an_edge_reaches_its_goal() {
    let (start, goal) = across_x();
    reaches(
        "the passage across x = 0",
        &mut passage_across_x(),
        start,
        goal,
        ALONG_X,
    );
}

#[test]
fn a_walk_out_of_another_passage_across_another_edge_reaches_its_goal() {
    let (start, goal) = across_z();
    reaches(
        "the passage across z = 0",
        &mut passage_across_z(),
        start,
        goal,
        ALONG_Z,
    );
}

#[test]
fn with_the_planner_a_walk_out_of_a_slanted_passage_across_an_edge_reaches_its_goal() {
    let (start, goal) = across_x();
    reaches_planned("the passage across x = 0", passage_across_x, start, goal);
}

#[test]
fn with_the_planner_a_walk_out_of_another_passage_across_another_edge_reaches_its_goal() {
    let (start, goal) = across_z();
    reaches_planned("the passage across z = 0", passage_across_z, start, goal);
}

/// A walk taken up again from where its walker stood, on a town that holds no line for it: what a restore gives the
/// walk code, since lines are not saved. From places before and after its refusal, the walker still reaches its goal.
#[test]
fn a_walk_out_of_the_passage_taken_up_again_without_its_line_reaches_its_goal() {
    let (start, goal) = across_x();
    let w = walked(&mut passage_across_x(), start, goal).expect("a plan");
    for k in [5, 20, 30, 45, 70] {
        reaches(
            &format!("taken up again at tick {k}"),
            &mut passage_across_x(),
            w.rows[k.min(w.rows.len() - 1)],
            goal,
            ALONG_X,
        );
    }
}

/// The same inputs give the same steps: each walk twice, with and without the planner.
#[test]
fn the_walks_out_of_the_passages_repeat_themselves() {
    for (what, town, (start, goal)) in [
        ("x = 0", passage_across_x as fn() -> Town, across_x()),
        ("z = 0", passage_across_z as fn() -> Town, across_z()),
    ] {
        let rows = || walked(&mut town(), start, goal).expect("a plan").digest();
        let with = || digest(&planned(town, start, goal).0);
        let (a, b, c, d) = (rows(), rows(), with(), with());
        println!("the passage across {what}: rows {a} and {b}; with the planner {c} and {d}");
        assert_eq!(a, b, "the passage across {what}");
        assert_eq!(c, d, "the passage across {what}, with the planner");
    }
}

/// Walks that never had the fault keep their ways: a straight clear way across an edge, a wall inside the next
/// square (the walker meets it past the edge and is searched for again there), and a way round that wall inside one
/// square. Each prints its rows' hash, to compare two builds by.
#[test]
fn walks_with_a_clear_way_past_an_edge_still_arrive() {
    let none = [1000, 0];
    let t = &mut passage_across_x();
    reaches(
        "straight across x = 0",
        t,
        v(3_000, 12_000),
        v(-3_000, 12_000),
        none,
    );
    reaches(
        "round the passage",
        t,
        v(3_000, 5_000),
        v(-3_000, 7_000),
        none,
    );
    let t = &mut wall_past_the_edge();
    reaches(
        "a wall past the edge",
        t,
        v(2_000, 9_000),
        v(-4_000, 9_000),
        none,
    );
    reaches(
        "a wall past the edge, from further",
        t,
        v(6_000, 3_000),
        v(-4_000, 9_500),
        none,
    );
    reaches(
        "round a wall inside one square",
        t,
        v(-600, 9_000),
        v(-4_000, 9_000),
        none,
    );
    let (rows, _) = planned(wall_past_the_edge, v(2_000, 9_000), v(-4_000, 9_000));
    println!(
        "a wall past the edge, with the planner: rows {}",
        digest(&rows)
    );
}

/// A goal no route reaches is refused when it is asked, by name, as before.
#[test]
fn a_goal_in_a_closed_pen_is_refused_at_once() {
    let t = &mut pen();
    assert!(held(t, v(-5_000, -5_000)), "a body stands inside the pen");
    for start in [v(-9_000, -5_000), v(3_000, 4_000)] {
        let e = walked(t, start, v(-5_000, -5_000)).err();
        assert_eq!(e, Some("no-route"), "from {start:?}");
    }
}

/// A draw from a fixed sequence (a test's own, never the world's).
fn draw(s: &mut u64, from: i64, to: i64) -> i64 {
    *s = s
        .wrapping_mul(6_364_136_223_846_793_005)
        .wrapping_add(1_442_695_040_888_963_407);
    from + ((*s >> 33) as i64).rem_euclid(to - from + 1)
}

/// A random scene by the edges x = 0 and z = 0, and four walks on it: `passage` false, three to five walls anywhere
/// within 6 m of where the edges cross; true, a slanted passage within 600 mm of an edge, its walks starting between
/// its walls.
fn scene(n: u64, passage: bool) -> (Town, Vec<(Vec3, Vec3)>) {
    let s = &mut (n * 2 + u64::from(passage) + 1);
    let mut walks = Vec::new();
    if !passage {
        let things: Vec<String> = (0..draw(s, 3, 5) as usize)
            .map(|k| {
                let pose = [
                    draw(s, -6_000, 6_000),
                    draw(s, -6_000, 6_000),
                    draw(s, 0, 179_999),
                ];
                thing(k, pose, &[[0, 0, draw(s, 300, 2_500), draw(s, 20, 400)]])
            })
            .collect();
        let t = world(&things);
        for _ in 0..200 {
            let a = v(draw(s, -7_000, 7_000), draw(s, -7_000, 7_000));
            let b = v(draw(s, -7_000, 7_000), draw(s, -7_000, 7_000));
            if walks.len() < 4 && dist(a, b) >= 3_000_000 && held(&t, a) && held(&t, b) {
                walks.push((a, b));
            }
        }
        return (t, walks);
    }
    // The passage's middle: `off` from an edge, `along` it, on either side of the other edge; its turn, any slant.
    let (off, along) = (
        draw(s, -600, 600),
        draw(s, 3_000, 12_000) * (draw(s, 0, 1) * 2 - 1),
    );
    let (x, z) = if draw(s, 0, 1) == 0 {
        (off, along)
    } else {
        (along, off)
    };
    let yaw = draw(s, 10_000, 80_000) + 90_000 * draw(s, 0, 3);
    let (gap, half) = (draw(s, 430, 700), draw(s, 800, 2_000));
    let t = world(&[thing(
        1,
        [x, z, yaw],
        &[[0, -gap, half, 20], [0, gap, half, 20]],
    )]);
    let (sin, cos) = (yaw as f64 / 1000.0).to_radians().sin_cos();
    for _ in 0..200 {
        // Between the walls, `l` along them from the middle; a goal within 6 m of the middle.
        let l = draw(s, 200 - half, half - 200) as f64;
        let a = v(x + (l * cos) as i64, z - (l * sin) as i64);
        let b = v(x + draw(s, -6_000, 6_000), z + draw(s, -6_000, 6_000));
        if walks.len() < 4 && dist(a, b) >= 2_000_000 && held(&t, a) && held(&t, b) {
            walks.push((a, b));
        }
    }
    (t, walks)
}

/// How walks by square edges end, one line each: 300 scenes of walls and 300 of passages, four walks on each.
#[test]
#[ignore = "a measurement: prints each walk's end, to compare two builds by"]
fn sweep() {
    for passage in [false, true] {
        for n in 0..300 {
            let (mut t, walks) = scene(n, passage);
            for (k, (a, b)) in walks.into_iter().enumerate() {
                let name = format!("{}{n}.{k}", if passage { "p" } else { "w" });
                match walked(&mut t, a, b) {
                    Ok(w) => println!(
                        "sweep {name} rows={} arrived={} off={} refused={} ended={} by_route={}",
                        w.digest(),
                        w.arrived.map_or(-1, |t| t / 1000),
                        dist(w.end(), b) / 1000,
                        w.spent.lines_blocked,
                        w.ended
                            .first()
                            .map_or("-", |e| e.split(':').next().unwrap_or("-")),
                        w.spent.lines_by_route,
                    ),
                    Err(e) => println!("sweep {name} no-plan={e}"),
                }
            }
        }
    }
}

/// What a line across an edge costs the planner: the search from the passage's start, and one with a clear way on.
#[test]
#[ignore = "a timing run: release build, quiet machine"]
// Times its own runs: the wall-clock rule (K7) binds the engine, not this test.
#[allow(clippy::disallowed_methods)]
fn timing() {
    let (start, goal) = across_x();
    for (what, mut t, from, to) in [
        ("out of the passage", passage_across_x(), start, goal),
        (
            "a wall past the edge",
            wall_past_the_edge(),
            v(2_000, 9_000),
            v(-4_000, 9_000),
        ),
    ] {
        let body = stand(&t, id(1), t.ground, from);
        let n = 20_000u32;
        let mut runs = Vec::new();
        for _ in 0..5 {
            let t0 = std::time::Instant::now();
            for _ in 0..n {
                std::hint::black_box(t.line(&body, to).expect("a line"));
            }
            runs.push(t0.elapsed().as_nanos() as u64 / u64::from(n));
        }
        runs.sort_unstable();
        println!("timing {what}: a line across the edge, ns each, five runs of {n}: {runs:?}");
    }
}
