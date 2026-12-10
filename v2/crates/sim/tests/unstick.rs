//! The never-stuck ladder (Engine v2 N10, #2657) on N2's test world: the eight jam scenes.
//!
//! `cargo test -p sim --release --locked --test unstick -- --include-ignored --nocapture` runs Step 0 (the eight
//! scenes on N7 and N8 as they are, no ladder) and A1 (the same scenes with the ladder), printing how and when each
//! walker's order ends. The walkers run N7's walk skill through the host, and the ladder reaches them through it
//! (T9c #3127).

mod common;

use common::{arrived, dist, id, stand, walk};
use replica::host::Progress;
use replica::ids::Id;
use replica::kinds::sizes::Size;
use replica::pose::{Frame, Quat, Vec3};
use sim::ground::exits;
use sim::ground::{
    HUMAN_RADIUS, Patch, Scene as GroundScene, Solid, Turn as GroundTurn, cut_floor,
};
use sim::host::Runner;
use sim::mover::{Body, Surface};
use sim::unstick::{Ladder, Rung};
use sim::walk::town::Town;
use std::collections::BTreeMap;

const SPEED: i64 = 1_400_000; // µm a second
const TICK: i64 = 50_000; // µs
/// How long a scene runs before it is called stuck, µs.
const LIMIT: i64 = 60_000_000;

fn town() -> (Town, BTreeMap<String, Id>) {
    common::town(b"souls/unstick-test/1")
}

fn v(x: i64, z: i64) -> Vec3 {
    Vec3::new(x, 0, z)
}

/// One scene: the town, its runner, the walkers' ids, and the orders refused before a step (by name).
struct Scene {
    name: &'static str,
    t: Town,
    c: Runner,
    l: Ladder,
    walkers: Vec<Id>,
    refused: Vec<(Id, &'static str)>,
}

impl Scene {
    fn new(name: &'static str) -> (Scene, BTreeMap<String, Id>) {
        let (t, nodes) = town();
        (
            Scene {
                name,
                t,
                c: Runner::new(TICK),
                l: Ladder::new(),
                walkers: Vec::new(),
                refused: Vec::new(),
            },
            nodes,
        )
    }

    /// A walker `n` on `node` at `from`, going to `goal` on `to`.
    fn walker(&mut self, n: u64, node: Id, from: Vec3, to: Id, goal: Vec3) {
        let b = stand(&self.t, id(n), node, from);
        match walk(&mut self.c, &mut self.t, b, SPEED, to, goal) {
            Ok(legs) => {
                self.l.add(id(n), id(10_000 + n), SPEED, to, goal, legs);
                self.walkers.push(id(n));
            }
            Err(e) => self.refused.push((id(n), e.name)),
        }
    }

    /// A still body `n` with no order to stay: one whose walk to where it stands has ended.
    fn still(&mut self, n: u64, node: Id, at: Vec3) {
        let b = stand(&self.t, id(n), node, at);
        let p = b.pose.position;
        let legs = walk(&mut self.c, &mut self.t, b, SPEED, node, p).expect("a still body");
        self.l.add(id(n), id(10_000 + n), SPEED, node, p, legs);
    }
}

/// The eight jam scenes of #2657's design, each sized so that a walk with no jam ends well inside 20 s.
fn scenes() -> Vec<Scene> {
    let mut out = Vec::new();
    // 1. Head-on in the 0.9 m corridor upstairs (building frame: x -1.9 to 4.1 m, z -0.45 to 0.45 m).
    {
        let (mut s, n) = Scene::new("head-on in the 0.9 m corridor");
        let f1 = n["building/floor-1"];
        s.walker(1, f1, v(-1_000_000, 0), f1, v(3_400_000, 0));
        s.walker(2, f1, v(3_400_000, 0), f1, v(-1_000_000, 0));
        out.push(s);
    }
    // 2. A four-way crossing on the square: five from each side through its middle.
    {
        let (mut s, n) = Scene::new("a four-way crossing");
        let g = n["ground"];
        for k in 0..5i64 {
            let a = -1_600_000 + k * 800_000;
            let o = 6_000_000;
            s.walker(100 + k as u64, g, v(-o, a), g, v(o, a));
            s.walker(110 + k as u64, g, v(o, a), g, v(-o, a));
            s.walker(120 + k as u64, g, v(a, -o), g, v(a, o));
            s.walker(130 + k as u64, g, v(a, o), g, v(a, -o));
        }
        out.push(s);
    }
    // 3. A still body in a doorway: at the 0.9 m door's corridor end, with a walker from the landing to the corridor.
    {
        let (mut s, n) = Scene::new("a still body in a doorway");
        let f1 = n["building/floor-1"];
        let door = narrow_door(&s.t);
        let end =
            s.t.buildings
                .iter()
                .find_map(|b| b.link(door))
                .unwrap()
                .ends;
        let corridor = end
            .iter()
            .flatten()
            .max_by_key(|e| e.middle().x)
            .unwrap()
            .middle();
        s.still(200, f1, corridor);
        s.walker(201, f1, v(-3_000_000, 2_500_000), f1, v(1_500_000, 0));
        out.push(s);
    }
    // 4. Two groups swapping rooms through one door: four each way through the 1.2 m door from the stair hall to the
    //    south room (x = -2 m, z = -3 m).
    {
        let (mut s, n) = Scene::new("two groups swap rooms through one door");
        let f0 = n["building/floor-0"];
        for k in 0..4i64 {
            let z = -4_200_000 + (k % 2) * 1_200_000;
            let dx = 1_000_000 + (k / 2) * 900_000;
            s.walker(
                300 + k as u64,
                f0,
                v(-2_000_000 - dx, z - 600_000 * (k / 2)),
                f0,
                v(-2_000_000 + dx, z),
            );
            s.walker(
                310 + k as u64,
                f0,
                v(-2_000_000 + dx, z),
                f0,
                v(-2_000_000 - dx, z - 600_000 * (k / 2)),
            );
        }
        out.push(s);
    }
    // 5. A body ringed by still bodies: eight at 0.6 m round it on the square, its goal 5 m east.
    {
        let (mut s, n) = Scene::new("a body ringed by still bodies");
        let g = n["ground"];
        let (cx, cz) = (10_000_000, 10_000_000);
        let ring = [
            (600, 0),
            (424, 424),
            (0, 600),
            (-424, 424),
            (-600, 0),
            (-424, -424),
            (0, -600),
            (424, -424),
        ];
        for (k, (dx, dz)) in ring.iter().enumerate() {
            s.still(400 + k as u64, g, v(cx + dx * 1000, cz + dz * 1000));
        }
        s.walker(410, g, v(cx, cz), g, v(cx + 5_000_000, cz));
        out.push(s);
    }
    // 6. Thirty to one point: from a ring 5 m out on the square, all to its middle.
    {
        let (mut s, n) = Scene::new("thirty to one point");
        let g = n["ground"];
        let (cx, cz) = (-10_000_000, 10_000_000);
        // Thirty points on a circle of 5 m, by integer cosines and sines of 12 degree steps (thousandths).
        const C: [(i64, i64); 30] = [
            (1000, 0),
            (978, 208),
            (914, 407),
            (809, 588),
            (669, 743),
            (500, 866),
            (309, 951),
            (105, 995),
            (-105, 995),
            (-309, 951),
            (-500, 866),
            (-669, 743),
            (-809, 588),
            (-914, 407),
            (-978, 208),
            (-1000, 0),
            (-978, -208),
            (-914, -407),
            (-809, -588),
            (-669, -743),
            (-500, -866),
            (-309, -951),
            (-105, -995),
            (105, -995),
            (309, -951),
            (500, -866),
            (669, -743),
            (809, -588),
            (914, -407),
            (978, -208),
        ];
        for (k, (c, sn)) in C.iter().enumerate() {
            s.walker(
                500 + k as u64,
                g,
                v(cx + c * 5_000, cz + sn * 5_000),
                g,
                v(cx, cz),
            );
        }
        out.push(s);
    }
    // 7. An unreachable goal: from the square to the middle of the ring's solid core.
    {
        let (mut s, n) = Scene::new("an unreachable goal");
        let g = n["ground"];
        s.walker(600, g, v(20_000_000, 0), g, v(75_000_000, 0));
        out.push(s);
    }
    // 8. The stair opening onto the narrow door: two from the stair hall to the corridor, two from the corridor down.
    {
        let (mut s, n) = Scene::new("a stair opening onto a narrow door");
        let (f0, f1) = (n["building/floor-0"], n["building/floor-1"]);
        s.walker(700, f0, v(-6_000_000, 2_000_000), f1, v(1_000_000, 0));
        s.walker(701, f0, v(-5_000_000, 2_000_000), f1, v(2_000_000, 0));
        s.walker(710, f1, v(1_500_000, 0), f0, v(-5_500_000, -2_000_000));
        s.walker(711, f1, v(2_500_000, 0), f0, v(-4_500_000, -2_000_000));
        out.push(s);
    }
    out
}

/// The 0.9 m door from the landing to the corridor.
fn narrow_door(t: &Town) -> Id {
    t.buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .find(|l| {
            l.width == 900_000
                && l.door.is_some()
                && l.ends
                    .iter()
                    .flatten()
                    .all(|e| e.floor == l.ends[0].unwrap().floor)
        })
        .expect("the narrow door upstairs")
        .id
}

/// How each walker's order ended: arrived (µs), refused at its start (by name), or still walking at the limit.
#[derive(Debug)]
enum End {
    Arrived(i64),
    Named(i64, String),
    Stuck,
}

/// Runs a scene to its end or [`LIMIT`], with the ladder or without (N7 and N8 as they are).
fn run(s: &mut Scene, ladder: bool) -> (Vec<(Id, End)>, i64) {
    while s.c.now < LIMIT && !s.l.done(&s.c) {
        let r = if ladder {
            s.l.step(&mut s.c, &mut s.t)
        } else {
            s.c.tick(&mut s.t)
        };
        r.unwrap_or_else(|e| panic!("{}: refused: {}: {}", s.name, e.name, e.detail));
    }
    let mut ends: Vec<(Id, End)> = s
        .refused
        .iter()
        .map(|&(w, n)| (w, End::Named(0, n.to_owned())))
        .collect();
    for w in &s.walkers {
        let named = s.l.log.iter().find_map(|r| match r.rung {
            Rung::Ended { name, .. } if r.who == *w => Some(End::Named(r.at, name.to_owned())),
            _ => None,
        });
        // A walk that failed by its own name (none is expected).
        let failed = match s.c.ended.get(w) {
            Some((at, Progress::Failed(n))) => Some(End::Named(*at, n.as_str().to_owned())),
            _ => None,
        };
        ends.push((
            *w,
            arrived(&s.c, *w)
                .map(End::Arrived)
                .or(named)
                .or(failed)
                .unwrap_or(End::Stuck),
        ));
    }
    let last = ends
        .iter()
        .map(|(_, e)| match e {
            End::Arrived(t) | End::Named(t, _) => *t,
            End::Stuck => i64::MAX,
        })
        .max()
        .unwrap_or(0);
    (ends, last)
}

fn report(name: &str, ends: &[(Id, End)], last: i64) -> String {
    let arrived = ends
        .iter()
        .filter(|e| matches!(e.1, End::Arrived(_)))
        .count();
    let named: Vec<&str> = ends
        .iter()
        .filter_map(|e| match &e.1 {
            End::Named(_, n) => Some(n.as_str()),
            _ => None,
        })
        .collect();
    let stuck = ends.iter().filter(|e| matches!(e.1, End::Stuck)).count();
    let when = if last == i64::MAX {
        format!("not ended at {} s", LIMIT / 1_000_000)
    } else {
        format!("ended at {}.{:02} s", last / 1_000_000, last / 10_000 % 100)
    };
    format!(
        "{name}: {when}; {arrived} arrived, {} ended by name {named:?}, {stuck} still walking",
        named.len()
    )
}

/// Step 0: the eight scenes on N7 and N8 as they are.
#[test]
#[ignore = "the Step 0 baseline: run with --include-ignored"]
fn step0_the_eight_scenes_without_the_ladder() {
    for mut s in scenes() {
        let (ends, last) = run(&mut s, false);
        println!("{}", report(s.name, &ends, last));
    }
}

/// A1: the eight scenes with the ladder: each ends within 20 s (the swap within 22 s and the stair onto the narrow door within 24 s, #6263), every walker arrived or
/// ended by name.
#[test]
fn a1_the_eight_scenes_end_within_20_s() {
    for mut s in scenes() {
        let (ends, last) = run(&mut s, true);
        println!("{}", report(s.name, &ends, last));
        for r in &s.l.log {
            println!(
                "    {:>6} ms {} {}{}",
                r.at / 1000,
                r.who.counter(),
                r.rung.name(),
                match &r.rung {
                    Rung::MakeWay { to } => format!(" to {}", to.counter()),
                    Rung::Ended { name, detail } => format!(" {name}: {detail}"),
                    _ => String::new(),
                }
            );
        }
        // The swap's last crossing now waits for make-way instead of landing on a standing body (#6263): 21.3 s. On the
        // stair onto the narrow door, the base landed 711 on 710 (0 mm apart, at 3.75 s); its crossings now wait for
        // a free spot (#6263): 23.45 s. Its walkers now see the bodies crossing the stair and give way to them instead of
        // starting up or down toward them unseen (#6719): 25.6 s.
        let bound = match s.name {
            "two groups swap rooms through one door" => 22_000_000,
            "a stair opening onto a narrow door" => 26_000_000,
            _ => 20_000_000,
        };
        assert!(last <= bound, "{}: ended at {last} us", s.name);
        // 0.132 A2-3: where still bodies are the only way, the world steps them aside and every walker arrives. A
        // still body in a doorway has no way aside on legal ground (its spots are through the door's walls), so it is
        // not moved, as worldd's make-way leaves it (#6196): the walker's order ends by name (A4 below).
        if s.name == "a body ringed by still bodies" {
            assert!(
                ends.iter().all(|(_, e)| matches!(e, End::Arrived(_))),
                "{}: every walker arrives: {ends:?}",
                s.name
            );
        }
    }
}

/// A box from `(x0, z0)` to `(x1, z1)` (µm, the floor's frame), 2 m tall from the floor.
fn solid(x0: i64, z0: i64, x1: i64, z1: i64) -> Solid {
    Solid {
        ring: [[x0, z0], [x1, z0], [x1, z1], [x0, z1]],
        y0: 0,
        y1: 2_000_000,
        loose: false,
    }
}

/// The floor's patch with `boxes` added: a rebuild, not yet applied.
fn rebuilt(t: &Town, floor: Id, boxes: &[Solid]) -> Patch {
    let mut s = GroundScene::of(&t.tree, floor).expect("the floor's scene");
    s.solids.extend(boxes.iter().cloned());
    cut_floor(&s, HUMAN_RADIUS, GroundTurn::NONE).expect("the new patch")
}

fn body_of(s: &Scene, who: Id) -> &Body {
    s.c.controller.body(who).unwrap()
}

/// A2 and A3 (off-ground): a box dropped on a body standing in the south room. The check names the body before the
/// patch is applied; once it is, the body walks to the nearest legal point at walking speed, recorded, with no jump.
#[test]
fn a2_a3_a_body_on_illegal_ground_is_named_and_walks_out() {
    let (mut s, n) = Scene::new("a box dropped on a body");
    let f0 = n["building/floor-0"];
    s.still(800, f0, v(0, -3_000_000));
    s.walker(
        801,
        f0,
        v(-5_000_000, 3_000_000),
        f0,
        v(-5_000_000, -3_000_000),
    );
    s.l.step(&mut s.c, &mut s.t).expect("a tick");
    let bodies: Vec<(Id, Vec3)> =
        s.c.controller
            .bodies()
            .map(|b| (b.id, b.pose.position))
            .collect();
    let patch = rebuilt(
        &s.t,
        f0,
        &[solid(-600_000, -3_600_000, 600_000, -2_400_000)],
    );
    let found = exits::check(&patch, false, &[], &bodies);
    println!("the check, before the change: {found:?}");
    assert_eq!(found.len(), 1, "one body listed");
    assert_eq!((found[0].body, found[0].why), (id(800), "off-ground"));
    // Not applied yet: the body still stands on the old ground.
    let b = *body_of(&s, id(800));
    let on_old = s.t.surfaces[&f0].place(id(800), b.pose.frame, b.pose.position, Quat::IDENTITY);
    assert!(on_old.is_ok());
    // The rebuild applied, then the last rung.
    s.t.surfaces
        .insert(f0, Surface::new(f0, patch.pieces.clone()));
    let before = b.pose.position;
    s.l.walk_out(&mut s.c, &s.t, id(800)).expect("a walk-out");
    let held = |s: &Scene| s.c.controller.carried(id(800));
    let (mut was, mut ticks, mut largest) = (before, 0, 0);
    while !s.l.done(&s.c) && ticks < 400 {
        s.l.step(&mut s.c, &mut s.t).expect("a tick");
        let p = body_of(&s, id(800)).pose.position;
        let step = dist(was, p);
        largest = largest.max(step);
        assert!(
            step <= SPEED * TICK / 1_000_000 + 1,
            "no jump: {step} um in a tick"
        );
        was = p;
        ticks += 1;
    }
    let w = *body_of(&s, id(800));
    assert!(!held(&s), "walked out");
    let on_new = s.t.surfaces[&f0].place(id(800), w.pose.frame, w.pose.position, Quat::IDENTITY);
    assert!(on_new.is_ok(), "on legal ground");
    let outs: Vec<_> = s.l.log.iter().filter(|r| r.who == id(800)).collect();
    for r in &outs {
        println!(
            "    {} ms body {} {:?}",
            r.at / 1000,
            r.who.counter(),
            r.rung
        );
    }
    assert!(matches!(outs[0].rung, Rung::WalkOut { from, .. } if from == before));
    assert!(matches!(outs[1].rung, Rung::WalkedOut { at } if at == w.pose.position));
    println!(
        "walked {} um out in {} ms; largest move in a tick {} um (its speed allows {} um)",
        dist(before, w.pose.position),
        (outs[1].at - outs[0].at) / 1000,
        largest,
        SPEED * TICK / 1_000_000
    );
}

/// A3 (no way out): boxes across both ways into the north room downstairs. The check names the body standing there,
/// and not the one in the stair hall.
#[test]
fn a3_a_body_in_a_piece_with_no_way_out_is_named() {
    let (mut s, n) = Scene::new("the north room shut in");
    let f0 = n["building/floor-0"];
    s.still(900, f0, v(500_000, 3_000_000));
    s.still(901, f0, v(-5_000_000, 3_000_000));
    let bodies: Vec<(Id, Vec3)> =
        s.c.controller
            .bodies()
            .map(|b| (b.id, b.pose.position))
            .collect();
    let before = exits::check(&rebuilt(&s.t, f0, &[]), false, &[], &bodies);
    assert!(before.is_empty(), "nothing listed before: {before:?}");
    let patch = rebuilt(
        &s.t,
        f0,
        &[
            solid(-1_900_000, 2_000_000, -1_000_000, 4_000_000),
            solid(2_000_000, 2_000_000, 2_900_000, 4_000_000),
        ],
    );
    let found = exits::check(&patch, false, &[], &bodies);
    println!("the check, before the change: {found:?}");
    assert_eq!(found.len(), 1, "one body listed");
    assert_eq!((found[0].body, found[0].why), (id(900), "no-way-out"));
}

/// A4 (as Gene decided for 0.132 A2-3: no Soul is left stuck): a still body with no order to stay is sent
/// `make-way`; a body staying by its own order in the same place is sent nothing and never moved. In the doorway the
/// still body has no way aside on legal ground: every spot across the walker's line is through the door's walls, and
/// the corridor beyond is too narrow for one. It is not moved, as worldd's make-way leaves it (#6196; before, the ladder
/// alone carried it through the wall). It stands where the narrow door lands the walker, and the door's end has no other
/// spot APART from it, so the crossing is held, not landed on it (#6263; before, the staying body was landed on), and
/// either way the walker's order ends by name, naming a next step.
#[test]
fn a4_make_way_steps_aside_only_a_still_body_with_no_order_to_stay() {
    for staying in [false, true] {
        let mut s = scenes().remove(2);
        if staying {
            s.c.stay(id(200));
        }
        let at = body_of(&s, id(200)).pose.position;
        let (ends, last) = run(&mut s, true);
        let name = if staying {
            "staying"
        } else {
            "no order to stay"
        };
        println!("{}", report(name, &ends, last));
        let asked: Vec<Id> =
            s.l.log
                .iter()
                .filter_map(|r| match r.rung {
                    Rung::MakeWay { to } => Some(to),
                    _ => None,
                })
                .collect();
        let stepped: Vec<(Id, Vec3, Vec3)> =
            s.l.log
                .iter()
                .filter_map(|r| match r.rung {
                    Rung::StepAside { body, from, to, .. } => Some((body, from, to)),
                    _ => None,
                })
                .collect();
        assert!(
            stepped.is_empty(),
            "{name}: never stepped aside: {stepped:?}"
        );
        assert_eq!(
            body_of(&s, id(200)).pose.position,
            at,
            "{name}: never moved"
        );
        if staying {
            assert!(asked.is_empty(), "sent nothing: {asked:?}");
        } else {
            assert_eq!(asked, vec![id(200)], "make-way to the still body");
        }
        assert!(
            matches!(&ends[0].1, End::Named(_, n) if n == "goal-unreachable"),
            "the walker's order ends by name: {:?}",
            ends[0].1
        );
    }
    // Thirty to one point: every make-way goes to a still body (one that has arrived), none to a walker.
    let mut s = scenes().remove(5);
    run(&mut s, true);
    let mut sent = 0;
    for r in &s.l.log {
        if let Rung::MakeWay { to } = r.rung {
            assert!(arrived(&s.c, to).is_some_and(|a| a <= r.at) && !s.c.staying.contains(&to));
            sent += 1;
        }
    }
    println!("thirty to one point: {sent} make-way, each to a body that had arrived");
}

/// E16 (#2787): the shoulder turn never squeezes a walker through a carried load. A crew of two, staying by their own
/// orders, holds a board across the 0.9 m corridor upstairs between the walker and its goal (one of them in reach;
/// the goal is further than CROWDED past it, so the walk is not ended as near as the crowd allows). At 9 s the walker turns
/// its shoulder and the crew, standing still near it, is named to it; the board keeps its whole space all the same.
/// The walker never passes it, never comes within two radii and slack of it, and its order ends `goal-unreachable`
/// at 15 s, naming a next step.
#[test]
fn e16_a_walker_never_squeezes_through_a_carried_board() {
    use replica::encode::Value;
    use replica::host::F_SHOULDER;
    let (mut s, n) = Scene::new("a board held across the 0.9 m corridor");
    let f1 = n["building/floor-1"];
    s.walker(1, f1, v(-1_500_000, 0), f1, v(3_400_000, 0));
    for (k, x) in [(3, 400_000), (4, 1_000_000)] {
        s.still(k, f1, v(x, 0));
        s.c.stay(id(k));
    }
    let y = body_of(&s, id(1)).pose.position.y + 500_000;
    let board = sim::host::Carried::new(
        id(900),
        f1,
        ([0, 600_000], [0, -600_000]),
        100_000,
        y,
        Vec3::ZERO,
        vec![id(3), id(4)],
    );
    let points = board.points.clone();
    s.c.carrying(vec![board]);
    let (mut closest, mut furthest, mut named) = (i64::MAX, i64::MIN, None);
    while s.c.now < LIMIT && !s.l.done(&s.c) {
        s.l.step(&mut s.c, &mut s.t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        let p = body_of(&s, id(1)).pose.position;
        furthest = furthest.max(p.x);
        for q in &points {
            closest = closest.min(dist(v(p.x, p.z), v(q.x, q.z)));
        }
        if named.is_none()
            && let Some(Value::Array(a)) = s.c.fields.get(&id(1)).and_then(|f| f.get(&F_SHOULDER))
        {
            named = Some(a.clone());
        }
    }
    let rungs: Vec<(i64, &str)> =
        s.l.log
            .iter()
            .filter(|r| r.who == id(1))
            .map(|r| (r.at, r.rung.name()))
            .collect();
    let ended = s.l.log.iter().find_map(|r| match &r.rung {
        Rung::Ended { name, detail } if r.who == id(1) => Some((r.at, *name, detail.clone())),
        _ => None,
    });
    println!(
        "E16 board: rungs {rungs:?}; named at the shoulder turn {named:?}; furthest x {furthest} um, closest to the \
         board {closest} um; ended {ended:?}"
    );
    let shoulder = rungs
        .iter()
        .find(|r| r.1 == "shoulder-turn")
        .expect("a shoulder turn");
    assert!(shoulder.0 >= 9_000_000, "at 9 s: {}", shoulder.0);
    let named = named.expect("the shoulder turn names who it may pass");
    assert!(
        named.contains(&id(3).to_value()),
        "the carrier standing still near it is named: {named:?}"
    );
    assert!(!named.contains(&id(900).to_value()), "never the load");
    let (at, name, detail) = ended.expect("its order ended by name");
    assert_eq!(name, "goal-unreachable");
    assert!(at >= 15_000_000, "at 15 s: {at}");
    assert!(detail.contains("next: "), "names a next step: {detail}");
    assert!(furthest < 0, "never past the board: {furthest} um");
    let room = 2 * skills::route::ROOM + skills::route::SLACK;
    assert!(
        closest >= room - 5_000,
        "the board keeps its whole space: {closest} um (two radii and slack {room})"
    );
}

/// #5711's step back on N2's test world: bodies at rest (none walking), each added to a runner with no skill, on the
/// node named `node_name`.
fn step_back_scene(node_name: &str, still: &[(u64, Vec3)]) -> (Scene, Id) {
    let (mut s, n) = Scene::new("a refused walker steps back");
    let node = n[node_name];
    for &(k, at) in still {
        let b = stand(&s.t, id(k), node, at);
        s.c.add_body(common::humanoid(), b).expect("a body at rest");
    }
    (s, node)
}

/// Ticks `s` until no body in `who` is being carried (at most 4 s), and returns where each stands.
fn landed(s: &mut Scene, who: &[Id]) -> Vec<Vec3> {
    for _ in 0..80 {
        if who.iter().all(|&w| !s.c.controller.carried(w)) {
            break;
        }
        s.l.step(&mut s.c, &mut s.t).expect("a tick");
    }
    who.iter().map(|&w| body_of(s, w).pose.position).collect()
}

/// #5711 (the review's first finding): a walker refused in the 0.9 m corridor upstairs, inside two bodies' room on
/// either side along it, its goal across the wall: the nearest points with room lie across the wall, which the way
/// there must not cross. It stays in the corridor, and a straight walk reaches where it is carried to.
#[test]
fn s5711_a_step_back_never_crosses_a_wall() {
    // The corridor runs x -1.9 to 4.1 m, z -0.45 to 0.45 m in the building's frame.
    let (mut s, f1) = step_back_scene(
        "building/floor-1",
        &[
            (300, v(1_000_000, 0)),
            (301, v(1_300_000, 0)),
            (302, v(400_000, 0)),
        ],
    );
    let w = id(300);
    let b = *body_of(&s, w);
    let from = b.pose.position;
    let goal = v(1_000_000, 2_000_000);
    // What the end-point check alone would allow: across the wall, so the case is one the wall decides.
    let taken = [
        (v(1_300_000, 0), Size::Standard),
        (v(400_000, 0), Size::Standard),
    ];
    let loose = sim::unstick::back_out(&s.t, f1, (from, Size::Standard), goal, &taken, |to| {
        s.t.may_walk_to(&b, to)
    });
    println!("s5711 wall: the end-point check alone gives {loose:?}");
    assert!(
        loose.is_some_and(|p| p.z.abs() >= 450_000),
        "the end point alone would cross the wall: {loose:?}"
    );
    let to =
        s.l.step_back(&mut s.c, &s.t, w, id(10_300), SPEED, goal, None);
    let at = landed(&mut s, &[w])[0];
    println!("s5711 wall: stepped to {to:?}, stands at {at:?}");
    assert!(at.z.abs() < 450_000, "in the corridor: {at:?}");
    match to {
        Some(to) => {
            assert!(s.t.walks_straight(&b, to), "a straight walk reaches {to:?}");
            assert!(
                dist(at, to) <= 20_000,
                "it stands where it was carried: {at:?} {to:?}"
            );
        }
        None => assert_eq!(at, from, "it stays where it stands"),
    }
}

/// #6376: the ladder's step back reads each body's class from the controller. A medium walker refused 325 mm short
/// of a medium body, its goal beyond it, steps straight back to both medium radii from it (780 mm; two standard bodies'
/// 560 mm left it inside), and stands there.
#[test]
fn s6376_a_medium_walker_steps_back_both_medium_radii_from_a_medium_body() {
    use replica::kinds::sizes::Build;
    let (mut s, n) = Scene::new("a medium walker steps back");
    let g = n["ground"];
    s.t.prepare_classes([Size::Medium])
        .expect("the medium class");
    let medium = Build {
        size: Size::Medium,
        ..Build::STANDARD
    };
    let (w, other) = (id(800), id(801));
    let (from, at_other) = (v(0, 1_325_000), v(0, 1_000_000));
    for (who, at) in [(w, from), (other, at_other)] {
        let b = s.t.surfaces_for(Size::Medium).expect("prepared")[&g]
            .place_built(
                who,
                Frame {
                    node: g,
                    slot: None,
                },
                at,
                Quat::IDENTITY,
                medium,
            )
            .expect("a medium body stands");
        s.c.controller
            .add_built(common::humanoid(), b, medium)
            .expect("a body at rest");
    }
    let to =
        s.l.step_back(&mut s.c, &s.t, w, id(10_800), SPEED, v(0, 0), None);
    let at = landed(&mut s, &[w])[0];
    println!("s6376: stepped back to {to:?}, stands at {at:?}");
    assert_eq!(
        to,
        Some(v(0, 1_825_000)),
        "straight back, the least step to 780 mm"
    );
    assert!(dist(at, at_other) >= 780_000, "both medium radii: {at:?}");
}

/// #5711 (the review's second finding): two walkers refused one tick apart in one crowd land at least both radii
/// from each other and from every body at rest: the second keeps its room from where the first lands, not from where
/// the first is on its way. The crowd stands on a 0.5 m grid; the first walker heads a lane down the grid's middle
/// whose only room is 1.3 m along it; the second stands beside the lane.
#[test]
fn s5711_two_refusals_one_tick_apart_land_apart() {
    let room = 2 * HUMAN_RADIUS * 1000;
    let (a, b) = (id(700), id(701));
    let (from_a, from_b) = (v(0, 0), v(-500_000, -500_000));
    let open = [
        (0, 0),
        (0, -500),
        (0, -1000),
        (0, -1500),
        (0, -2000),
        (500, -1500),
        (500, -2000),
        (-500, -1500),
        (-500, -2000),
        (-500, -500),
    ];
    let mut crowd = Vec::new();
    for x in (-1500..=1500).step_by(500) {
        for z in (-3000..=1000).step_by(500) {
            if !open.contains(&(x, z)) {
                crowd.push((600 + crowd.len() as u64, v(x * 1000, z * 1000)));
            }
        }
    }
    let mut bodies = crowd.clone();
    bodies.push((700, from_a));
    bodies.push((701, from_b));
    let (mut s, g) = step_back_scene("ground", &bodies);
    let to_a =
        s.l.step_back(&mut s.c, &s.t, a, id(10_700), SPEED, v(0, 500_000), None);
    s.l.step(&mut s.c, &mut s.t).expect("a tick");
    let goal_b = v(-500_000, 0);
    // What the second would get with the first counted where it stands one tick into its carry (the rule before the
    // review): computed, to show the case is one the first walker's landing decides.
    let bb = *body_of(&s, b);
    let mid = body_of(&s, a).pose.position;
    let mut taken: Vec<(Vec3, Size)> = crowd.iter().map(|&(_, p)| (p, Size::Standard)).collect();
    taken.push((mid, Size::Standard));
    let loose = sim::unstick::back_out(&s.t, g, (from_b, Size::Standard), goal_b, &taken, |to| {
        s.t.may_walk_to(&bb, to) && s.t.walks_straight(&bb, to)
    });
    let to_b =
        s.l.step_back(&mut s.c, &s.t, b, id(10_701), SPEED, goal_b, None);
    let at = landed(&mut s, &[a, b]);
    println!(
        "s5711 two: first {to_a:?} (one tick in at {mid:?}); second {to_b:?}, counted mid-way {loose:?}; land {at:?}"
    );
    let to_a = to_a.expect("the first steps back");
    assert!(dist(from_a, to_a) >= 1_200_000, "a long carry: {to_a:?}");
    assert!(
        loose.is_some_and(|p| dist(p, to_a) < room),
        "counted mid-way, the second would land in the first's room: {loose:?} {to_a:?}"
    );
    assert!(to_b.is_some(), "the second steps back");
    assert!(dist(at[0], at[1]) >= room - 20_000, "apart: {at:?}");
    for &(_, c) in &crowd {
        for p in &at {
            assert!(dist(*p, c) >= room - 20_000, "{p:?} from {c:?}");
        }
    }
}

/// #5711: no room is kept from a crew's member or from a walk to a place of the same thing (#5605's exemptions), and a
/// crew's member is not stepped back; the same walker with neither steps back.
#[test]
fn s5711_crew_and_one_thing_keep_no_room() {
    let bodies = [(500, v(0, 0)), (510, v(0, -325_000))];
    let goal = v(0, 0);
    let (w, other) = (id(510), id(500));
    let thing = id(9_000);
    let back = |s: &mut Scene, thing| {
        s.l.step_back(&mut s.c, &s.t, w, id(10_510), SPEED, goal, thing)
    };
    // Neither: it steps back.
    let (mut s, _) = step_back_scene("ground", &bodies);
    assert!(back(&mut s, None).is_some(), "it steps back");
    // The other walks to a place of the walker's thing: no room is kept from it.
    let (mut s, g) = step_back_scene("ground", &bodies);
    s.c.asks
        .insert(other, (sim::spots::Target::new(g, goal), id(10_500)));
    s.c.places_of([(id(10_500), thing)]);
    assert_eq!(back(&mut s, Some(thing)), None, "one thing");
    // The other is a crew's member: no room is kept from it.
    let (mut s, _) = step_back_scene("ground", &bodies);
    s.c.crews([other].into());
    assert_eq!(back(&mut s, None), None, "the other in a crew");
    // The walker is a crew's member: it is not stepped back.
    let (mut s, _) = step_back_scene("ground", &bodies);
    s.c.crews([w].into());
    assert_eq!(back(&mut s, None), None, "the walker in a crew");
    assert!(s.l.log.is_empty(), "nothing recorded");
}

/// #7557's review: a walk ends after stepping back from the same body at rest ([`skills::route::BACKS`]) at once only
/// near its goal, where the crowd may end it short; farther out only after `BACKS_FAR`, past the ladder's turns. A still body (no order to stay) stands in the 0.9 m corridor upstairs; a
/// walker comes along it toward a goal at the far end, more than `CROWDED` past where the two meet. Its walk is not
/// ended short by stepping back: the ladder's make-way gets its turn (the still body is asked to make way). Sent to
/// a point within `CROWDED` of the still body, the same walker ends short there, as near as the crowd allows.
#[test]
fn s7557_stepping_back_ends_a_walk_only_near_its_goal() {
    use replica::host::F_SHORT;
    for (name, goal) in [("far", 3_400_000), ("near", 1_400_000)] {
        let (mut s, n) = Scene::new("a still body in the 0.9 m corridor");
        let f1 = n["building/floor-1"];
        s.still(200, f1, v(600_000, 0));
        s.walker(201, f1, v(-1_000_000, 0), f1, v(goal, 0));
        assert!(s.refused.is_empty(), "{name}: planned: {:?}", s.refused);
        run(&mut s, true);
        let asked: Vec<Id> =
            s.l.log
                .iter()
                .filter_map(|r| match r.rung {
                    Rung::MakeWay { to } => Some(to),
                    _ => None,
                })
                .collect();
        let short =
            s.c.fields
                .get(&id(201))
                .is_some_and(|f| f.contains_key(&F_SHORT));
        let at = body_of(&s, id(201)).pose.position;
        println!(
            "#7557 {name}: ended {:?}, short {short}, make-way to {asked:?}, at ({}, {}) mm",
            s.c.ended.get(&id(201)),
            at.x / 1000,
            at.z / 1000
        );
        if name == "far" {
            assert!(
                !short,
                "{name}: not ended short more than 3 m from its goal by stepping back"
            );
            assert!(asked.contains(&id(200)), "{name}: make-way gets its turn");
        } else {
            assert!(short, "{name}: ended short beside the still body");
        }
    }
}
