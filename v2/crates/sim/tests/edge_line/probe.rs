//! #5650, not for merging: how each sweep walk, and the flight's, went on one build, by the rule in #5650's comment
//! 7287687377. `PROBE_FIXED` is 1 for the build with the fix and 0 for main's. One line for each thing, for `compare.py`:
//! - `W id reached ms ended`: a walk.
//! - `T id row x z ax az off put`: a step, where the body was before it, its next point (or `-`) and the engine's check
//!   from one to the other: how far off it ended, µm.
//! - `S id row code fx fz tx tz off put`: a line searched for at that row, its unrounded stretch past the edge.
//! - `L ...`: a stretch the old sampled check says goes through something ([`stretches`]).

use super::*;
use replica::pose::{ControllerInput, Mode};
use sim::controller::Controller;
use sim::mover::Body;
use sim::routes::{Hop, Map};
use sim::walk::town::{AT_CORNER, ROUND};

type P = [i64; 2];
/// A thing: where it is (x and z mm, its turn), and its boxes (mm, its own frame).
type Thing = ([i64; 3], Vec<[i64; 4]>);

fn off(a: P, b: P) -> i64 {
    let d = |i: usize| i128::from(a[i] - b[i]).pow(2);
    let sum = d(0) + d(1);
    let root = sum.isqrt();
    // Rounded up, so a distance just over a limit is never read as the limit.
    (root + i128::from(root * root < sum)) as i64
}

/// The engine's check from `body` to `to`, as `View::clear` makes it: how far off a one-second dry run ends.
fn run(t: &Town, body: &Body, to: P) -> i64 {
    let p = body.pose.position;
    let input = ControllerInput {
        velocity: Vec3::new(to[0] - p.x, 0, to[1] - p.z),
        mode: Mode::Surface,
    };
    let b = Controller::probe(&t.surfaces[&t.ground], body, input, 1_000_000, 0).expect("a run");
    off([b.pose.position.x, b.pose.position.z], to)
}

/// The check from `from` (µm) to `to`: how far off it ends, and whether a body could be put at `from` (if not, it is not
/// clear).
fn check(t: &Town, from: P, to: P) -> (i64, bool) {
    let frame = Frame {
        node: t.ground,
        slot: None,
    };
    let at = Vec3::new(from[0], 0, from[1]);
    match t.surfaces[&t.ground].place(id(7), frame, at, Quat::IDENTITY) {
        Ok(b) => (run(t, &b, to), true),
        Err(_) => (-1, false),
    }
}

fn is_clear((off, put): (i64, bool)) -> bool {
    put && off <= AT_CORNER
}

/// A line as the search makes it, before any corner is moved out: its points (µm), which code made each stretch, and
/// its stretch past the edge, if it has one.
struct Made {
    points: Vec<P>,
    code: Vec<&'static str>,
    past: Option<(P, P)>,
}

/// [`Made`] by the same public search, for main's code or the fix's.
fn made(t: &Town, map: &mut Map, at: Vec3, goal: Vec3, fixed: bool) -> Made {
    let (here, to) = ([at.x, at.z], [goal.x, goal.z]);
    let body = stand(t, id(6), t.ground, at);
    if run(t, &body, to) == 0 {
        return Made {
            points: vec![here, to],
            code: vec!["straight-to-goal"],
            past: None,
        };
    }
    let from = map.spot_near(t.ground, at, 20).expect("its start");
    let spot = map.spot_near(t.ground, goal, 20).expect("its goal");
    let r = map
        .route(&t.tree, from, spot, sim::walk::water::WALKER)
        .expect("a route");
    let (start, end) = ([from.at[0], from.at[2]], [spot.at[0], spot.at[2]]);
    let mut corners: Vec<P> = r.first_line.iter().skip(1).copied().collect();
    corners.dedup();
    corners.retain(|&c| c != start);
    let beyond = r.crossed.get(1).and_then(|&(_, via)| {
        r.hops.iter().find_map(|h| match h {
            Hop::Patch { piece, .. } if *piece == via => Some(via),
            _ => None,
        })
    });
    if corners.is_empty() && (!fixed || beyond.is_none() || start == end) {
        return Made {
            points: vec![here, to],
            code: vec!["goal-from-the-edge"],
            past: Some((here, to)),
        };
    }
    let um = |p: P| p.map(|v| v * 1000);
    let mut code = vec!["first-piece"; corners.len()];
    let mut past = None;
    if corners.last() != Some(&end) {
        let edge = corners.last().copied().unwrap_or(start);
        let on_to = r.waypoints.get(1).map_or(end, |w| [w[0], w[2]]);
        past = Some((um(edge), um(on_to)));
        match beyond {
            Some(q) if fixed && !is_clear(check(t, um(edge), um(on_to))) => {
                let inside = map.line(q, edge, on_to);
                let mut on = inside[1..inside.len().max(2) - 1].to_vec();
                on.push(on_to);
                on.dedup();
                code.extend(vec!["next-piece"; on.len()]);
                corners.extend(on);
            }
            _ => {
                code.push("straight-past-the-edge");
                corners.push(on_to);
            }
        }
    }
    let mut points = vec![here];
    points.extend(corners.into_iter().map(um));
    Made { points, code, past }
}

const UNIT: i128 = 1_000_000;

/// `walk::town`'s `outward`, copied as it is.
fn outward(a: P, c: P, n: P) -> Option<[i128; 2]> {
    let unit = |v: [i128; 2]| {
        let l = (v[0] * v[0] + v[1] * v[1]).isqrt();
        (l > 0).then(|| [v[0] * UNIT / l, v[1] * UNIT / l])
    };
    let i = unit([i128::from(c[0] - a[0]), i128::from(c[1] - a[1])])?;
    let o = unit([i128::from(n[0] - c[0]), i128::from(n[1] - c[1])])?;
    let v = [i[0] - o[0], i[1] - o[1]];
    let (l2, tiny) = (v[0] * v[0] + v[1] * v[1], (UNIT / 1_000).pow(2));
    if l2 < tiny || l2 > 4 * UNIT * UNIT - tiny {
        return None;
    }
    unit(v)
}

/// `line` with its corners moved out, as `View::round` moves them, copied as it is.
fn moved_out(t: &Town, line: &[P]) -> Vec<P> {
    let mut points = line.to_vec();
    for k in 1..line.len().saturating_sub(1) {
        let Some(u) = outward(line[k - 1], line[k], line[k + 1]) else {
            continue;
        };
        let c = line[k];
        for r in [ROUND, AT_CORNER] {
            let o = [
                c[0] + (u[0] * i128::from(r) / UNIT) as i64,
                c[1] + (u[1] * i128::from(r) / UNIT) as i64,
            ];
            let frame = Frame {
                node: t.ground,
                slot: None,
            };
            if t.surfaces[&t.ground]
                .place(t.ground, frame, Vec3::new(o[0], 0, o[1]), Quat::IDENTITY)
                .is_ok()
            {
                points[k] = o;
                break;
            }
        }
    }
    points
}

/// [`made`], and the engine's line from the same place, which must be exactly it with its corners moved out
/// ([`moved_out`]): every point the same, to the micrometre (#5650's comment after the first measurement).
fn checked(t: &mut Town, map: &mut Map, at: Vec3, goal: Vec3, fixed: bool) -> (Made, Vec<P>) {
    let m = made(t, map, at, goal, fixed);
    let (points, _) = line(t, at, goal).expect("a line");
    let rebuilt = moved_out(t, &m.points);
    assert!(
        rebuilt == points && m.code.len() == points.len() - 1,
        "NO RESULT: from {at:?} to {goal:?}: unrounded {:?}, rebuilt {rebuilt:?}, the engine's {points:?}",
        m.points
    );
    (m, points)
}

/// At the sample of the stretch farthest off the ground: how far off it is (mm), the nearest thing, and how far from
/// that thing's side (mm).
fn how_far(t: &Town, map: &Map, things: &[Thing], a: P, b: P) -> (i64, usize, i64) {
    let n = 400;
    let pieces = map.counts().0 as u32;
    let worst = (0..=n)
        .map(|k| [0, 1].map(|i| a[i] + (b[i] - a[i]) * k / n))
        .filter(|p| !held(t, Vec3::new(p[0], 0, p[1])))
        .map(|p| {
            let mm = p.map(|v| (v + 500).div_euclid(1000));
            let off = (0..pieces).map(|q| map.off_piece(q, mm)).min();
            (off.expect("a piece"), p)
        })
        .max_by_key(|w| w.0)
        .unwrap_or((0, a));
    let mut near = (usize::MAX, f64::MAX);
    for (n, ([x, z, yaw], boxes)) in things.iter().enumerate() {
        let (sin, cos) = (*yaw as f64 / 1000.0).to_radians().sin_cos();
        let d = [worst.1[0] as f64 / 1e3 - *x as f64, worst.1[1] as f64 / 1e3 - *z as f64];
        let own = [d[0] * cos - d[1] * sin, d[0] * sin + d[1] * cos];
        for [cx, cz, hx, hz] in boxes {
            let out = |v: f64, c: i64, h: i64| ((v - c as f64).abs() - h as f64).max(0.0);
            let far = out(own[0], *cx, *hx).hypot(out(own[1], *cz, *hz));
            if far < near.1 {
                near = (n, far);
            }
        }
    }
    (worst.0, near.0, near.1.round() as i64)
}

/// One walk of the sweep or the flight's, run as [`walked`] runs it, and every line of it printed.
fn one(name: &str, t: &mut Town, map: &mut Map, things: &[Thing], from: Vec3, goal: Vec3, fixed: bool) {
    let (me, ground) = (id(1), t.ground);
    t.spent.set(Spent::default());
    let body = stand(t, me, ground, from);
    let (mut r, mut l) = (Runner::new(TICK), Ladder::new());
    let Ok(legs) = walk(&mut r, t, body, SPEED, ground, goal) else {
        println!("W {name} no-plan - -");
        return;
    };
    l.add(me, id(10_001), SPEED, ground, goal, legs);
    let count = |t: &Town| {
        let s = t.spent.get();
        s.lines_new + s.lines_off + s.lines_end + s.lines_blocked
    };
    let (mut rows, mut aims, mut searched) = (vec![body.pose.position], Vec::new(), Vec::new());
    while !r.runs.is_empty() && rows.len() <= 1_200 {
        let before = count(t);
        l.step(&mut r, t).expect("a step");
        if count(t) > before {
            searched.push(rows.len() - 1);
        }
        aims.push(t.next_corner(me).map(|(_, c)| c));
        rows.push(r.controller.body(me).expect("the body").pose.position);
    }
    let end = rows[rows.len() - 1];
    let reached = arrived(&r, me).is_some() && dist(end, goal) <= AT_GOAL;
    let ended = l.log.iter().find_map(|rec| match &rec.rung {
        Rung::Ended { name, .. } => Some(*name),
        _ => None,
    });
    let ms = arrived(&r, me).map_or(-1, |a| a / 1000);
    println!("W {name} {reached} {ms} {}", ended.unwrap_or("-"));
    for (k, aim) in aims.iter().enumerate() {
        let p = rows[k];
        match aim {
            Some(a) => {
                let (far, put) = check(t, [p.x, p.z], *a);
                println!("T {name} {k} {} {} {} {} {far} {put}", p.x, p.z, a[0], a[1]);
            }
            None => println!("T {name} {k} {} {} - - 0 true", p.x, p.z),
        }
    }
    println!("T {name} {} {} {} - - 0 true", aims.len(), end.x, end.z);
    for (n, &k) in searched.iter().enumerate() {
        let (m, points) = checked(t, map, rows[k], goal, fixed);
        if let Some((a, b)) = m.past {
            let (far, put) = check(t, a, b);
            let code = m.code.last().expect("a stretch");
            println!("S {name} {k} {code} {} {} {} {} {far} {put}", a[0], a[1], b[0], b[1]);
        }
        let until = searched.get(n + 1).copied().unwrap_or(aims.len());
        stretches(name, t, map, things, (k, rows[k]), &m, &points, &rows, &aims[k..until]);
    }
}

/// Each stretch of `points` that the old sampled check says goes through something:
/// `L id row stretch code | place x z | rounded a b | unrounded a b | check rounded off put, unrounded off put |
/// mm off the ground, thing, mm from its side (rounded, then unrounded) | steps headed along it, steps of those not
/// clear from where the body was`.
#[allow(clippy::too_many_arguments)]
fn stretches(
    name: &str,
    t: &Town,
    map: &Map,
    things: &[Thing],
    (k, at): (usize, Vec3),
    m: &Made,
    points: &[P],
    rows: &[Vec3],
    aims: &[Option<P>],
) {
    for s in 0..points.len() - 1 {
        let (a, b) = (points[s], points[s + 1]);
        if clear(t, a, b) {
            continue;
        }
        let (ua, ub) = (m.points[s], m.points[s + 1]);
        let (rounded, unrounded) = (check(t, a, b), check(t, ua, ub));
        let (d, thing, side) = how_far(t, map, things, a, b);
        let (ud, uthing, uside) = how_far(t, map, things, ua, ub);
        let headed: Vec<usize> = (0..aims.len()).filter(|&i| aims[i] == Some(b)).collect();
        let blocked = headed
            .iter()
            .filter(|&&i| {
                let p = rows[k + i];
                !is_clear(check(t, [p.x, p.z], b))
            })
            .count();
        println!(
            "L {name} {k} {s} {} | {} {} | {} {} {} {} | {} {} {} {} | {} {} {} {} | {d} {thing} {side} {ud} {uthing} \
             {uside} | {} {blocked}",
            m.code[s],
            at.x,
            at.z,
            a[0],
            a[1],
            b[0],
            b[1],
            ua[0],
            ua[1],
            ub[0],
            ub[1],
            rounded.0,
            rounded.1,
            unrounded.0,
            unrounded.1,
            headed.len()
        );
    }
}

/// The things of scene `n`, as [`scene`] draws them, checked against its own text.
fn things_of(n: u64) -> Vec<Thing> {
    let mut d = Draw(n);
    let things: Vec<Thing> = (0..d.within(2, 7))
        .map(|_| {
            let pose = [
                d.within(-4_000, 4_000),
                d.within(-4_000, 4_000),
                d.within(0, 359) * 1000,
            ];
            let half = match d.within(0, 2) {
                0 => [d.within(200, 800), d.within(200, 800)],
                _ => [d.within(1_000, 3_500), 50],
            };
            (pose, vec![[0, 0, half[0], half[1]]])
        })
        .collect();
    let text = |(k, (pose, boxes)): (usize, &Thing)| thing(k, *pose, boxes);
    let drawn: Vec<String> = things.iter().enumerate().map(text).collect();
    assert_eq!(drawn, scene(n).0, "NO RESULT: scene {n}");
    things
}

fn map_of(t: &Town) -> Map {
    Map::build(&t.tree, t.ground, &|_| 0).expect("the map")
}

fn flight_things() -> Vec<Thing> {
    vec![(
        [287, 5716, 69_095],
        vec![[0, -431, 1250, 19], [0, 431, 1250, 19]],
    )]
}

#[test]
#[ignore = "a measurement: every step and stretch of the sweep and the flight's walk"]
fn every_walk() {
    let fixed = match std::env::var("PROBE_FIXED").as_deref() {
        Ok("1") => true,
        Ok("0") => false,
        other => panic!("PROBE_FIXED is {other:?}"),
    };
    println!("\nBUILD fixed={fixed}");
    let (from, goal) = refused();
    let mut t = flight();
    let mut map = map_of(&t);
    one("flight", &mut t, &mut map, &flight_things(), from, goal, fixed);
    for n in 0..500 {
        let (text, pairs) = scene(n);
        let things = things_of(n);
        let mut t = world(&text);
        let mut map = map_of(&t);
        for (k, [from, to]) in pairs.into_iter().enumerate() {
            if held(&t, from) && held(&t, to) {
                one(&format!("{n}.{k}"), &mut t, &mut map, &things, from, to, fixed);
            }
        }
    }
    println!("EVERY WALK DONE");
}

/// This build's line from each place in `PROBE_AT` (lines of `id x z`, µm) to that walk's goal: `M id x z points`.
#[test]
#[ignore = "a measurement: this build's lines from given places"]
fn lines_at() {
    let path = std::env::var("PROBE_AT").expect("PROBE_AT");
    println!();
    for l in std::fs::read_to_string(path).expect("the places").lines() {
        let f: Vec<&str> = l.split(' ').collect();
        let at = Vec3::new(f[1].parse().unwrap(), 0, f[2].parse().unwrap());
        let (mut t, goal) = match f[0].split_once('.') {
            None => (flight(), refused().1),
            Some((n, k)) => {
                let (text, pairs) = scene(n.parse().unwrap());
                (world(&text), pairs[k.parse::<usize>().unwrap()][1])
            }
        };
        println!("M {l} {:?}", line(&mut t, at, goal).expect("a line").0);
    }
    println!("LINES DONE");
}

/// Known answers of the check: the flight's strip along its middle is clear, across its side is not, and nor is a
/// stretch from a place no body can be put.
#[test]
fn the_check_has_known_answers() {
    let t = flight();
    let along = |mm: i64| [287_000 + mm * 357, 5_716_000 - mm * 934];
    assert!(is_clear(check(&t, along(-500), along(500))));
    let side = [287_000 - 1_500 * 934, 5_716_000 - 1_500 * 357];
    let through = check(&t, along(0), side);
    println!("across the side: {through:?}");
    assert!(through.1 && through.0 > AT_CORNER);
    assert_eq!(check(&t, [287_000 + 400 * 934, 5_716_000 + 400 * 357], along(0)), (-1, false));
    assert_eq!((off([0, 0], [3, 4]), off([0, 0], [1, 1])), (5, 2));
}
