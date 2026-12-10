//! Standing spots, approach, and a crowd around a point (Engine v2 N9, #2678) on N2's test world.
//!
//! `cargo test -p sim --release --test spots -- --nocapture`. The walkers run N7's walk skill through the host; a
//! walker sent to a point is `skills::route::Route::sent`, given its route once its spot is granted (T9c #3127).

mod common;

use common::{arrived, id, send, stand, walk};
use import_eden::Import;
use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest};
use replica::encode::{Value, encode};
use replica::host::Progress;
use replica::ids::{Id, Scope, Version};
use replica::pose::{Frame, Pose, Quat, Vec3};
use replica::tree::Tree;
use replica::world_model::{Audience, show};
use sim::checkpoint::{Blobs, Checkpoints, restore};
use sim::host::Runner;
use sim::links::{Doors, Kind};
use sim::spots::{Ask, CLEAR, Entry, Ground, Spots, Target, to_segment};
use sim::unstick::{APART, Ladder, Rung};
use sim::walk::World;
use sim::walk::town::{Town, level_part};
use std::collections::{BTreeMap, BTreeSet};

const SPEED: i64 = 1_400_000; // µm a second: today's walking pace
const TICK: i64 = 50_000; // µs: 20 ticks a second

fn town() -> (Town, BTreeMap<String, Id>) {
    common::town(b"souls/spots-test/1")
}

fn town_of(im: Import) -> (Town, BTreeMap<String, Id>) {
    common::town_of(im, b"souls/spots-test/1")
}

fn flat(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

/// Where the `k`-th of thirty walkers starts: round a square 24 m on a side about `c`, 3.2 m apart.
fn start(c: Vec3, k: i64) -> Vec3 {
    let s = k * 3_200_000; // along the perimeter
    let (side, a) = (s / 24_000_000, s % 24_000_000 - 12_000_000);
    let (x, z) = match side {
        0 => (a, -12_000_000),
        1 => (12_000_000, a),
        2 => (-a, 12_000_000),
        _ => (-12_000_000, -a),
    };
    Vec3::new(c.x + x, 0, c.z + z)
}

/// The closest two centres of the crowd, µm.
fn closest(c: &Runner) -> i64 {
    let mut best = i64::MAX;
    let bodies: Vec<_> = c.controller.bodies().collect();
    for (i, a) in bodies.iter().enumerate() {
        for b in &bodies[i + 1..] {
            best = best.min(flat(a.pose.position, b.pose.position));
        }
    }
    best
}

/// When each body's walk arrived, in id order.
fn arrivals(c: &Runner) -> Vec<Option<i64>> {
    c.controller.bodies().map(|b| arrived(c, b.id)).collect()
}

/// Step 0: thirty walkers sent to one point with N7 alone.
#[test]
fn step0_thirty_walkers_to_one_point_with_the_walk_alone() {
    let (mut t, _) = town();
    let ground = t.ground;
    let target = Vec3::new(0, 0, 0);
    let mut c = Runner::new(TICK);
    for k in 0..30 {
        let b = stand(&t, id(k as u64 + 1), ground, start(target, k));
        walk(&mut c, &mut t, b, SPEED, ground, target)
            .unwrap_or_else(|e| panic!("no plan: {}: {}", e.name, e.detail));
    }
    for _ in 0..400 {
        if c.runs.is_empty() {
            break;
        }
        c.tick(&mut t).unwrap();
    }
    let arrived = arrivals(&c).iter().flatten().count();
    let last = arrivals(&c).into_iter().flatten().max();
    println!(
        "step 0: {arrived} of 30 standing after {} ms; last stopped at {:?} ms; closest pair {} mm",
        c.now / 1000,
        last.map(|l| l / 1000),
        closest(&c) / 1000
    );
}

/// Thirty walkers sent to `target` on the open ground by standing spots, for at most 20 s of world time.
fn ring(target: Vec3) -> (Town, Runner) {
    let (mut t, _) = town();
    let ground = t.ground;
    let mut c = Runner::new(TICK);
    for k in 0..30 {
        let b = stand(&t, id(k as u64 + 1), ground, start(target, k));
        send(
            &mut c,
            b,
            SPEED,
            Target::new(ground, target),
            id(1000 + k as u64),
        )
        .unwrap();
    }
    for _ in 0..400 {
        if c.runs.is_empty() {
            break;
        }
        c.tick(&mut t).unwrap();
    }
    (t, c)
}

/// A1 and A4: thirty walkers sent to one point form a ring; two runs give the same spots, each the engine's choice.
#[test]
fn a1_a4_thirty_walkers_sent_to_one_point_form_a_ring() {
    let target = Vec3::new(0, 0, 0);
    let (t, c) = ring(target);
    let arrived = arrivals(&c).iter().flatten().count();
    let last = arrivals(&c).into_iter().flatten().max();
    let near = closest(&c);
    println!(
        "A1: {arrived} of 30 standing; last stopped at {:?} ms; closest pair {} mm",
        last.map(|l| l / 1000),
        near / 1000
    );
    for w in c.controller.bodies() {
        let p = w.pose.position;
        let s = start(target, (w.id.counter() - 1) as i64);
        println!(
            "  {} from ({}, {}) to ({}, {}) mm, {} mm from the target, stopped at {:?} ms",
            show(w.id),
            s.x / 1000,
            s.z / 1000,
            p.x / 1000,
            p.z / 1000,
            flat(p, target) / 1000,
            common::arrived(&c, w.id).map(|a| a / 1000)
        );
    }
    picture(&c, target);
    assert_eq!(arrived, 30, "A1: all standing");
    assert!(last.unwrap() <= 20_000_000, "A1: within 20 s");
    assert!(near >= 560_000, "A1: no two centres closer than 0.56 m");
    // A4: every choice is the engine's, for the walker's order.
    let grants: Vec<&Entry> = t
        .spots
        .record
        .iter()
        .filter(|e| matches!(e, Entry::Grant { .. }))
        .collect();
    assert_eq!(grants.len(), 30);
    for e in &grants {
        let Entry::Grant {
            who, cause, actor, ..
        } = e
        else {
            unreachable!()
        };
        let order = c.asks[who].1;
        assert_eq!(*actor, Actor::World);
        assert_eq!(*cause, Cause::Intent(order));
    }
    let (t2, c2) = ring(target);
    assert_eq!(
        t.spots.record, t2.spots.record,
        "A4: two runs, the same spots"
    );
    let at = |c: &Runner| -> Vec<Vec3> { c.controller.bodies().map(|w| w.pose.position).collect() };
    assert_eq!(at(&c), at(&c2));
    println!(
        "A4: two runs give the same {} grants and the same standing places",
        grants.len()
    );
}

/// Writes the ring as an SVG under the workspace's ignored `.local/` (the proof's picture).
fn picture(c: &Runner, target: Vec3) {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../.local/spots");
    let _ = std::fs::create_dir_all(dir);
    // 40 px a metre, the target at (200, 200).
    let px = |v: i64| v * 40 / 1_000_000 + 200;
    let mut svg = String::from(
        "<svg xmlns='http://www.w3.org/2000/svg' width='400' height='400'><rect width='400' height='400' fill='white'/>",
    );
    for r in 1..=4 {
        svg += &format!(
            "<circle cx='200' cy='200' r='{}' fill='none' stroke='#ddd'/>",
            r * 28
        );
    }
    for w in c.controller.bodies() {
        let p = w.pose.position;
        svg += &format!(
            "<circle cx='{}' cy='{}' r='10' fill='#4a7' fill-opacity='0.6' stroke='#253'/>",
            px(p.x - target.x),
            px(p.z - target.z),
        );
    }
    svg += "<circle cx='200' cy='200' r='3' fill='red'/>";
    svg += "<text x='8' y='392' font-size='11' font-family='sans-serif'>30 walkers sent to one point (red); grey rings 0.7 m apart; bodies 0.25 m radius</text></svg>";
    let _ = std::fs::write(format!("{dir}/ring.svg"), svg);
}

/// The test world with a pond: 8 m square, 10 m to 18 m east and 10 m to 18 m south of the origin, on the square.
fn town_with_pond() -> (Town, BTreeMap<String, Id>) {
    let w = testworld::generate(1, 0).expect("the test world");
    let pond = "{\"id\":\"pond\",\"kind\":\"pond\",\"level\":0,\"name\":\"a pond\",\"of\":\"water\",\
                \"polygon\":[[10000,-18000],[18000,-18000],[18000,-10000],[10000,-10000]]},";
    assert!(w.text.contains("\"places\":["));
    let text = w
        .text
        .replacen("\"places\":[", &format!("\"places\":[{pond}"), 1);
    town_of(import_eden::load(&text).expect("the pond world loads"))
}

/// One walker `who` standing at `from` on `node`, sent to `target`: what the engine binds it to, after one tick.
fn bind(t: &mut Town, who: u64, node: Id, from: Vec3, target: Target) -> Result<Vec3, String> {
    let mut c = Runner::new(TICK);
    send(
        &mut c,
        stand(t, id(who), node, from),
        SPEED,
        target,
        id(5000 + who),
    )
    .unwrap();
    c.tick(t).unwrap();
    match (c.granted.get(&id(who)), c.ended.get(&id(who))) {
        (Some(p), _) => Ok(*p),
        (None, Some((_, Progress::Failed(name)))) => Err(name.as_str().to_owned()),
        _ => panic!("no answer after a tick"),
    }
}

/// Whether `p` lies in a rectangle (µm: x0, x1, z0, z1).
fn inside(p: Vec3, r: [i64; 4]) -> bool {
    p.x >= r[0] && p.x <= r[1] && p.z >= r[2] && p.z <= r[3]
}

/// A3's check on every table a town holds: no place within `CLEAR` of a link's end on its node, nor within half the
/// link's width and half `CLEAR` of its line (#4072: a step's line within half `CLEAR`, its ends holding its width; a
/// doorway's between its ends within half its widest end and half `CLEAR`, past them within half `CLEAR`; on a
/// building's floor, a flight's line where it lies from a step below the place to a body's height above it).
/// Returns how many places it checked.
fn no_place_in_a_passage(t: &Town) -> usize {
    let mut n = 0;
    for (node, tables) in &t.spots.owners {
        for table in tables.values() {
            for p in &table.places {
                n += 1;
                for b in &t.buildings {
                    for l in &b.links {
                        let ends: Vec<_> = l
                            .ends
                            .iter()
                            .flatten()
                            .filter(|e| e.floor == *node)
                            .collect();
                        if ends.is_empty() {
                            continue;
                        }
                        for e in ends {
                            assert!(
                                to_segment(p.at, e.a, e.b) >= CLEAR,
                                "A3: a place at a link's end"
                            );
                        }
                        // A doorway's band between its ends is as wide as its widest end; past them, half CLEAR.
                        let framed = |q: Vec3| {
                            if *node == t.ground {
                                b.place.point(q).unwrap()
                            } else {
                                q
                            }
                        };
                        let between = match (l.line.first(), l.line.last()) {
                            (Some(&a), Some(&c)) => {
                                let (a, c) = (framed(a), framed(c));
                                let (ex, ez) = (i128::from(c.x - a.x), i128::from(c.z - a.z));
                                let k =
                                    i128::from(p.at.x - a.x) * ex + i128::from(p.at.z - a.z) * ez;
                                k > 0 && k < ex * ex + ez * ez
                            }
                            _ => false,
                        };
                        let held = l.ends.iter().flatten().map(|e| flat(e.a, e.b) / 2).max();
                        let reach = match l.kind {
                            Kind::Step => CLEAR / 2,
                            Kind::Doorway if between => held.unwrap_or(0) + CLEAR / 2,
                            Kind::Doorway => CLEAR / 2,
                            _ => l.width / 2 + CLEAR / 2,
                        };
                        let flight = matches!(l.kind, Kind::Stairs | Kind::Ramp | Kind::Ladder);
                        for s in l.line.windows(2) {
                            let (a, c) = if *node == t.ground {
                                (b.place.point(s[0]).unwrap(), b.place.point(s[1]).unwrap())
                            } else {
                                (s[0], s[1])
                            };
                            let part = if flight && *node != t.ground {
                                level_part(a, c, p.at.y)
                            } else {
                                Some((a, c))
                            };
                            if let Some((a, c)) = part {
                                assert!(
                                    to_segment(p.at, a, c) >= reach,
                                    "A3: a place on a link's line"
                                );
                            }
                        }
                    }
                }
            }
        }
    }
    n
}

fn shown(target: Vec3, got: Result<Vec3, String>) -> String {
    let g = got.map(|p| {
        format!(
            "({}, {}) mm, {} mm from the target",
            p.x / 1000,
            p.z / 1000,
            flat(p, target) / 1000
        )
    });
    format!(
        "target ({}, {}) mm -> {}",
        target.x / 1000,
        target.z / 1000,
        g.unwrap_or_else(|e| e)
    )
}

/// A2 and A3: the eight nearest-clear-point cases, as data. Floor positions are in the building's frame (x along
/// its 16 m, z across its 12 m); the open ground's in the world's.
#[test]
fn a2_a3_eight_nearest_clear_point_cases() {
    let (mut t, nodes) = town();
    let f0 = nodes["building/floor-0"];
    let r0b = [-1_900_000, 2_900_000, -5_900_000, -100_000]; // the south room, clear
    let r0a = [-7_900_000, -2_100_000, -5_900_000, 5_900_000]; // the stair hall
    let mut rows = Vec::new();

    // 1. Inside a box (a 0.3 m box on the square, in the world with boxes): beside it, on the asker's side.
    {
        let w = testworld::generate(1, 60).expect("the test world with boxes");
        let (mut tb, nb) = town_of(import_eden::load(&w.text).unwrap());
        let ground = tb.ground;
        let boxes: Vec<Vec3> = nb
            .iter()
            .filter(|(k, _)| k.starts_with("box-"))
            .filter_map(|(_, &n)| {
                let node = tb.tree.node(tb.tree.handle(n)?)?;
                if node.parent() != Some(ground) {
                    return None;
                }
                node.place().map(|p| p.position)
            })
            .collect();
        let b = *boxes
            .iter()
            .min_by_key(|p| flat(**p, Vec3::ZERO))
            .expect("a box on the square");
        let from = Vec3::new(b.x - 4_000_000, 0, b.z);
        let got = bind(&mut tb, 1, ground, from, Target::new(ground, b));
        rows.push(format!("in a box: {}", shown(b, got.clone())));
        let p = got.expect("bound");
        assert!(!tb.spots.table(&Target::new(ground, b)).unwrap().clear);
        assert!(
            flat(p, b) >= 300_000 && flat(p, b) <= 1_400_000,
            "beside the box"
        );
        assert!(p.x < b.x, "on the asker's side");
        no_place_in_a_passage(&tb);
    }

    // 2. In a corner of the south room: within a metre of it, in the room.
    let corner = Vec3::new(2_900_000, 0, -5_900_000);
    let got = bind(
        &mut t,
        2,
        f0,
        Vec3::new(500_000, 0, -3_000_000),
        Target::new(f0, corner),
    );
    rows.push(format!("in a corner: {}", shown(corner, got.clone())));
    let p = got.expect("bound");
    assert!(inside(p, r0b) && flat(p, corner) <= 1_000_000);

    // 3. In the wall between the south and east rooms, 20 mm from its east face: the far side is nearer in a
    // straight line, but the asker is in the south room, so it is bound there, never through the wall.
    let wall = Vec3::new(3_080_000, 0, -1_500_000);
    let got = bind(
        &mut t,
        3,
        f0,
        Vec3::new(500_000, 0, -1_500_000),
        Target::new(f0, wall),
    );
    rows.push(format!(
        "in a wall, its far side nearer: {}",
        shown(wall, got.clone())
    ));
    let p = got.expect("bound");
    assert!(inside(p, r0b), "the asker's side of the wall");
    assert!(flat(p, wall) <= 1_500_000);

    // 4. In the doorway between the stair hall and the south room, asked from the south room: beside it, clear.
    let doorway = Vec3::new(-2_000_000, 0, -3_000_000);
    let got = bind(
        &mut t,
        4,
        f0,
        Vec3::new(500_000, 0, -3_000_000),
        Target::new(f0, doorway),
    );
    rows.push(format!("in a doorway: {}", shown(doorway, got.clone())));
    let p = got.expect("bound");
    assert!(!t.spots.table(&Target::new(f0, doorway)).unwrap().clear);
    assert!(inside(p, r0b) && flat(p, doorway) <= 2_100_000);

    // 5. On the stair (its middle, on the ground floor), asked from the stair hall: beside it, clear of it.
    let stair = Vec3::new(-5_400_000, 0, 0);
    let got = bind(
        &mut t,
        5,
        f0,
        Vec3::new(-5_400_000, 0, -3_500_000),
        Target::new(f0, stair),
    );
    rows.push(format!("on a stair: {}", shown(stair, got.clone())));
    let p = got.expect("bound");
    assert!(!t.spots.table(&Target::new(f0, stair)).unwrap().clear);
    assert!(inside(p, r0a) && flat(p, stair) <= 2_100_000);

    // 6. A full room: every place in the south room held, the next asker in it is bound outside, through a door
    // (the stair hall or the east room), never through the wall into the north room.
    let middle = Vec3::new(500_000, 0, -3_000_000);
    let target = Target::new(f0, middle);
    let mut c = Runner::new(TICK);
    for k in 0..60 {
        send(
            &mut c,
            stand(&t, id(100 + k), f0, middle),
            SPEED,
            target,
            id(6100 + k),
        )
        .unwrap();
    }
    c.tick(&mut t).unwrap();
    let table = t.spots.table(&target).unwrap();
    // The fine places round the held point (#7483) lie in its holder's room: never granted while it holds it.
    let full = |p: &&sim::spots::Place| inside(p.at, r0b) && !(p.ring == 0 && p.k > 0);
    let in_room = table.places.iter().filter(full).count();
    // The places granted, in the askers' id order.
    let spots: Vec<Vec3> = c.granted.values().copied().collect();
    let k = spots
        .iter()
        .position(|p| !inside(*p, r0b))
        .expect("the room fills and an asker is bound outside it");
    let p = spots[k];
    rows.push(format!(
        "in a full room: {} ({in_room} places in the room, all held before; asker {})",
        shown(middle, Ok(p)),
        k + 1
    ));
    assert_eq!(
        k, in_room,
        "every place in the room is granted before one outside it"
    );
    assert!(table.places.iter().filter(full).all(|p| p.holder.is_some()));
    let r0c = [-1_900_000, 2_900_000, 100_000, 5_900_000];
    for s in c.granted.values() {
        assert!(
            !inside(*s, r0c),
            "never through the wall into the north room"
        );
    }
    no_place_in_a_passage(&t);

    // 7. Outside the world, 1.5 m past the open ground's south edge: on the ground, by the edge.
    let ground = t.ground;
    let off = Vec3::new(0, 0, -34_000_000);
    let got = bind(
        &mut t,
        7,
        ground,
        Vec3::new(0, 0, -25_000_000),
        Target::new(ground, off),
    );
    rows.push(format!("outside the world: {}", shown(off, got.clone())));
    let p = got.expect("bound");
    assert!(t.map.spot(ground, off).is_none());
    assert!(flat(p, off) <= 2_800_000);
    // Far outside, with no ground on the rings: a named refusal.
    let far = Vec3::new(0, 0, -60_000_000);
    let got = bind(
        &mut t,
        8,
        ground,
        Vec3::new(0, 0, -25_000_000),
        Target::new(ground, far),
    );
    rows.push(format!(
        "far outside the world: {}",
        shown(far, got.clone())
    ));
    assert_eq!(got, Err("spot-none-near".to_owned()));
    no_place_in_a_passage(&t);

    // 8. On water, 2 m into a pond from its west shore, asked from the west: on the shore.
    let (mut tp, _) = town_with_pond();
    let ground = tp.ground;
    let wet = Vec3::new(12_000_000, 0, -14_000_000);
    let got = bind(
        &mut tp,
        9,
        ground,
        Vec3::new(5_000_000, 0, -14_000_000),
        Target::new(ground, wet),
    );
    rows.push(format!("on water: {}", shown(wet, got.clone())));
    let p = got.expect("bound");
    assert!(
        tp.map.spot(ground, wet).is_none(),
        "the pond is no walkable ground"
    );
    assert!(
        p.x < 10_000_000 && flat(p, wet) <= 2_800_000,
        "on the west shore"
    );
    no_place_in_a_passage(&tp);

    println!("A2, the eight cases:");
    for r in &rows {
        println!("  {r}");
    }
}

/// A3: a body whose own order is to stay at a doorway stays: spots are granted round it, none in the doorway, and
/// nothing moves or refuses it. The doorway's both ends are on the floor and the body stays on one's middle: a
/// crossing toward that end has nowhere to land (the end is too narrow for a spot beside it), so it is never let in
/// (#6263; before, three crossings landed 0 mm from the staying body and all six stood). The three whose spots lie
/// through the doorway are ended by name by the ladder, never left waiting; the other three stand round it.
#[test]
fn a3_a_body_staying_in_a_doorway_is_left_there() {
    let (mut t, nodes) = town();
    let f0 = nodes["building/floor-0"];
    let door = nodes["door-building-a-b"];
    let mouth = t
        .buildings
        .iter()
        .flat_map(|b| &b.links)
        .find(|l| l.door == Some(door))
        .and_then(|l| l.ends.iter().flatten().find(|e| e.floor == f0).copied())
        .expect("the doorway a-b, an end on the floor")
        .middle();
    let mut c = Runner::new(TICK);
    let body = stand(&t, id(1), f0, mouth);
    c.add_body(common::humanoid(), body).unwrap();
    c.stay(id(1));
    for k in 0..6u64 {
        let from = Vec3::new(500_000, 0, -4_500_000 + k as i64 * 600_000);
        send(
            &mut c,
            stand(&t, id(10 + k), f0, from),
            SPEED,
            Target::new(f0, mouth),
            id(7010 + k),
        )
        .unwrap();
    }
    // The ladder over each walk once its spot is granted, as a served world keeps each walk the planner placed
    // (`worldd::unstick::Unstuck::planned`).
    let mut ladder = Ladder::new();
    let mut nearest = i128::MAX;
    for _ in 0..400 {
        for k in 10..16 {
            if ladder.order(id(k)).is_none()
                && !c.ended.contains_key(&id(k))
                && let Some(&at) = c.granted.get(&id(k))
            {
                let p = c.controller.body(id(k)).unwrap().pose.position;
                let legs = t.plan(&stand(&t, id(k), f0, p), f0, at).unwrap();
                ladder.add(id(k), id(7000 + k), SPEED, f0, at, legs);
            }
        }
        ladder.step(&mut c, &mut t).unwrap();
        for k in 10..16 {
            let p = c.controller.body(id(k)).unwrap().pose.position;
            if c.controller.carrying(id(k)).is_none() {
                nearest = nearest.min(
                    (i128::from(p.x - mouth.x).pow(2) + i128::from(p.z - mouth.z).pow(2)).isqrt(),
                );
            }
        }
    }
    let still = c.controller.body(id(1)).unwrap();
    assert_eq!(
        still.pose.position, mouth,
        "the staying body was never moved"
    );
    assert!(
        !c.ended.contains_key(&id(1)) && c.staying.contains(&id(1)),
        "nor refused"
    );
    let n = no_place_in_a_passage(&t);
    let standing = (10..16).filter(|k| arrived(&c, id(*k)).is_some()).count();
    let named: Vec<&str> = (10..16)
        .filter_map(|k| {
            ladder.log.iter().find_map(|r| match r.rung {
                Rung::Ended { name, .. } if r.who == id(k) => Some(name),
                _ => None,
            })
        })
        .collect();
    println!(
        "A3: a body stays at the doorway's mouth; {standing} of 6 sent there stand round it, {} ended by name {named:?}; \
         the nearest any came to it {} mm; {n} places, none in a passage",
        named.len(),
        nearest / 1000
    );
    assert!(nearest >= i128::from(APART), "none within APART of it");
    assert_eq!(standing + named.len(), 6, "each stands or is ended by name");
    assert!(standing >= 3);
}

/// A5: a spot is released when its holder's order ends mid-walk, or when it leaves; then another is granted it.
#[test]
fn a5_a_spot_is_released_when_its_holder_leaves() {
    let (mut t, _) = town();
    let ground = t.ground;
    let point = Vec3::new(5_000_000, 0, 5_000_000);
    let target = Target::new(ground, point);
    let mut c = Runner::new(TICK);
    let from = Vec3::new(5_000_000, 0, -5_000_000);
    send(
        &mut c,
        stand(&t, id(1), ground, from),
        SPEED,
        target,
        id(8001),
    )
    .unwrap();
    for _ in 0..40 {
        c.tick(&mut t).unwrap();
    }
    assert!(arrived(&c, id(1)).is_none(), "mid-walk");
    let held = *c.granted.get(&id(1)).expect("granted");
    // Its order ends mid-walk: the place is released at the start of the next tick, and the next asker gets it.
    c.end_order(id(1));
    let from = Vec3::new(-5_000_000, 0, 5_000_000);
    send(
        &mut c,
        stand(&t, id(2), ground, from),
        SPEED,
        target,
        id(8002),
    )
    .unwrap();
    c.tick(&mut t).unwrap();
    let released = |t: &Town, who: Id| {
        t.spots
            .record
            .iter()
            .find(|e| matches!(e, Entry::Release { who: w, .. } if *w == who))
            .cloned()
    };
    let rel = released(&t, id(1));
    assert!(
        matches!(
            rel,
            Some(Entry::Release {
                why: "order-ended",
                place: (0, 0),
                ..
            })
        ),
        "{rel:?}"
    );
    assert_eq!(
        c.granted.get(&id(2)).copied(),
        Some(held),
        "the next asker is granted the released place"
    );
    // It arrives, then leaves for another point: released again, by `spot-left`.
    for _ in 0..400 {
        if c.runs.is_empty() {
            break;
        }
        c.tick(&mut t).unwrap();
    }
    assert!(arrived(&c, id(2)).is_some());
    let b = *c.controller.body(id(2)).unwrap();
    let elsewhere = Target::new(ground, Vec3::new(-5_000_000, 0, -5_000_000));
    send(&mut c, b, SPEED, elsewhere, id(8003)).unwrap();
    c.tick(&mut t).unwrap();
    let rel = released(&t, id(2));
    assert!(
        matches!(
            rel,
            Some(Entry::Release {
                why: "spot-left",
                place: (0, 0),
                ..
            })
        ),
        "{rel:?}"
    );
    assert!(
        t.spots
            .table(&target)
            .unwrap()
            .places
            .iter()
            .all(|p| p.holder.is_none()),
        "the table is empty again"
    );
    println!(
        "A5: released when the order ended mid-walk, and granted again; released again when its holder left:"
    );
    for e in &t.spots.record {
        if let Entry::Release {
            at,
            who,
            place,
            why,
            ..
        } = e
        {
            println!(
                "  at {} ms: {} released {place:?}, {why}",
                at / 1000,
                show(*who)
            );
        }
    }
}

/// C8 (#3396): the building boxes skip only what is in no passage. On the open ground, at every point on a 100 mm grid
/// over each building's box widened by 1 m, the passage test with the boxes gives the same answer as without them.
#[test]
fn c8_the_boxes_give_the_same_passages() {
    use sim::walk::town::{ground_boxes, in_passage};
    let (t, _) = town();
    let boxes = ground_boxes(&t.buildings, t.ground);
    let (mut checked, mut inside) = (0, 0);
    for r in boxes.iter().flatten() {
        for x in ((r[0] - 1_000_000)..=(r[2] + 1_000_000)).step_by(100_000) {
            for z in ((r[1] - 1_000_000)..=(r[3] + 1_000_000)).step_by(100_000) {
                let p = Vec3::new(x, 0, z);
                let full = in_passage(&t.buildings, &[], t.ground, t.ground, p);
                assert_eq!(
                    in_passage(&t.buildings, &boxes, t.ground, t.ground, p),
                    full,
                    "C8: the boxes changed the passage test at {p:?}"
                );
                checked += 1;
                inside += usize::from(full);
            }
        }
    }
    println!("C8: {checked} points, {inside} in a passage, the same with and without the boxes");
    assert!(inside > 0 && checked > inside);
}

/// #5003's Eden audit: a doorway's passage is its ends' and its line's, not a disc of its width. A point at an end, on
/// the room's side, is in the passage and at the doorway's mouth; one between the ends is in the doorway, no mouth; and
/// one 1.5 m out past an end is in neither, though the doorway be 11.6 m wide (a market pavilion's open side, whose
/// width counted out from its line swallowed the pavilion).
#[test]
fn a_doorways_passage_is_its_ends_and_its_line_and_its_mouth_is_on_the_rooms_side() {
    use sim::walk::town::{in_mouth_indexed, in_passage, passages_of};
    let (t, nodes) = town();
    let f0 = nodes["building/floor-0"];
    let door = nodes["door-building-a-b"];
    let (bi, li) = t
        .buildings
        .iter()
        .enumerate()
        .find_map(|(bi, b)| Some((bi, b.links.iter().position(|l| l.door == Some(door))?)))
        .expect("the doorway a-b");
    let l = &t.buildings[bi].links[li];
    let (a, c) = (l.line[0], l.line[l.line.len() - 1]);
    let len = flat(a, c);
    // `k` µm from end 0 along the line toward end 1 (out past it when below 0).
    let along = |k: i64| {
        Vec3::new(
            a.x + (i128::from(c.x - a.x) * i128::from(k) / i128::from(len)) as i64,
            a.y,
            a.z + (i128::from(c.z - a.z) * i128::from(k) / i128::from(len)) as i64,
        )
    };
    let passages = passages_of(&t.buildings, t.ground);
    let mouth = |bs: &[sim::links::Building], p: Vec3| {
        in_mouth_indexed(bs, &passages, t.ground, f0, p, None)
    };
    let at_end = along(-400_000);
    assert!(
        in_passage(&t.buildings, &[], t.ground, f0, at_end),
        "at an end"
    );
    assert!(
        mouth(&t.buildings, at_end),
        "at an end, on the room's side: the mouth"
    );
    let inside = along(len / 2);
    assert!(
        in_passage(&t.buildings, &[], t.ground, f0, inside),
        "in the doorway"
    );
    assert!(!mouth(&t.buildings, inside), "in the doorway: no mouth");
    // Between the ends 0.2 m in from the wider one, 0.1 m to the side of the band: at that end, in the doorway, no mouth.
    let halves: Vec<i64> = l
        .ends
        .iter()
        .flatten()
        .map(|e| flat(e.a, e.b) / 2)
        .collect();
    let held = *halves.iter().max().expect("its ends");
    let on_line = if halves[0] >= halves[1] {
        along(200_000)
    } else {
        along(len - 200_000)
    };
    let side = held + CLEAR / 2 + 100_000;
    let aside = Vec3::new(
        on_line.x - (i128::from(c.z - a.z) * i128::from(side) / i128::from(len)) as i64,
        a.y,
        on_line.z + (i128::from(c.x - a.x) * i128::from(side) / i128::from(len)) as i64,
    );
    assert!(
        in_passage(&t.buildings, &[], t.ground, f0, aside),
        "beside the band, at an end, between the ends"
    );
    assert!(!mouth(&t.buildings, aside), "between the ends: no mouth");
    let out = along(-1_500_000);
    let mut wide = t.buildings.clone();
    wide[bi].links[li].width = 11_600_000;
    for (name, bs) in [("as built", &t.buildings), ("11.6 m wide", &wide)] {
        assert!(
            !in_passage(bs, &[], t.ground, f0, out),
            "{name}: 1.5 m out past an end"
        );
        assert!(!mouth(bs, out), "{name}: 1.5 m out past an end, no mouth");
    }
}

/// #1960 (#3688's class): a move at a door aimed in its wall, short of the doorway, from a room on either side. Every
/// floor place within an arm of the aim lies within [`CLEAR`] of the doorway's ends, so the plain search finds none
/// clear of the doorway (the bedroom close's `out-of-reach` on served Eden, 783 mm against 600): since #5003's Eden
/// audit it finds one at the doorway's mouth, on the walker's own side, never in the doorway itself; another thing's
/// id changes nothing. With the move's own door, its doorway counts and each side gets a place on its own side,
/// within the arm.
#[test]
fn a_door_is_reached_from_a_room_on_either_side() {
    let (mut t, nodes) = town();
    let f0 = nodes["building/floor-0"];
    let door = nodes["door-building-a-b"];
    let ends: Vec<_> = t
        .buildings
        .iter()
        .flat_map(|b| &b.links)
        .find(|l| l.door == Some(door))
        .expect("the doorway a-b")
        .ends
        .iter()
        .flatten()
        .map(|e| e.middle().x)
        .collect();
    let (west, east) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
    let (aim, reach) = (Vec3::new((west + east) / 2, 0, -3_400_000), 600_000);
    let (buildings, ground) = (t.buildings.clone(), t.ground);
    for (side, from) in [("west", west - 1_000_000), ("east", east + 1_000_000)] {
        let body = stand(&t, id(1), f0, Vec3::new(from, 0, -3_000_000));
        let v = t.view();
        let mouth = v
            .stand_near(f0, aim, reach, Some(&body))
            .unwrap_or_else(|| panic!("{side}: a place at the doorway's mouth"));
        let own_side = |p: Vec3| {
            if side == "west" {
                p.x <= west
            } else {
                p.x >= east
            }
        };
        assert!(
            flat(mouth, aim) <= reach && own_side(mouth),
            "{side}: {mouth:?} within an arm of {aim:?}, on the walker's side of the doorway"
        );
        assert!(
            sim::walk::town::in_passage(&buildings, &[], ground, f0, mouth),
            "{side}: {mouth:?} by the doorway's end, as no place clear of it is"
        );
        assert_eq!(
            v.stand_near_door(f0, aim, reach, Some(&body), Some(f0)),
            Some(mouth),
            "{side}: another thing's id frees no doorway"
        );
        let p = v
            .stand_near_door(f0, aim, reach, Some(&body), Some(door))
            .unwrap_or_else(|| panic!("{side}: a place in the door's own doorway"));
        assert!(
            flat(p, aim) <= reach,
            "{side}: {p:?} within an arm of {aim:?}"
        );
        let near_side = if side == "west" {
            p.x <= west
        } else {
            p.x >= east
        };
        assert!(
            near_side,
            "{side}: {p:?} on the body's own side of the door"
        );
    }
}

/// One walker sent from `(sx, 0)` to the point `(0, 0)` on the open ground, bodies standing still (no order) at `by`,
/// run until its walk ends: the runner and the town after. When `late`, the bodies come once the walker's spot is
/// granted, so they stand there after the grant (a body at rest when the grant is made keeps its room, #5617).
fn sent_past(sx: i64, by: &[(i64, i64)], late: bool) -> (Runner, Town) {
    let (mut t, _) = town();
    let g = t.ground;
    let mut c = Runner::new(TICK);
    let w = stand(&t, id(1), g, Vec3::new(sx, 0, 0));
    send(
        &mut c,
        w,
        SPEED,
        Target::new(g, Vec3::new(0, 0, 0)),
        id(1000),
    )
    .unwrap();
    for _ in 0..20 {
        if !late || c.granted.contains_key(&id(1)) {
            break;
        }
        c.tick(&mut t).unwrap();
    }
    for (k, &(x, z)) in by.iter().enumerate() {
        let b = stand(&t, id(10 + k as u64), g, Vec3::new(x, 0, z));
        c.add_body(common::humanoid(), b).unwrap();
    }
    for _ in 0..600 {
        if c.runs.is_empty() {
            break;
        }
        c.tick(&mut t).unwrap();
    }
    (c, t)
}

/// Whether the walk ended short of its goal, as near as the crowd allows (`F_SHORT` on its body, 0.133 A2-4).
fn short(c: &Runner) -> bool {
    c.fields
        .get(&id(1))
        .is_some_and(|f| f.contains_key(&replica::host::F_SHORT))
}

/// 0.133 A2-4 (review of #4364): a walk to its own granted spot, free and reachable, is never ended short by bodies
/// at rest near its line. One bystander in line, a pair with a gap a body passes through, and a row of three before
/// the spot: each walk ends a plain `done` on its spot, which it holds, settled.
#[test]
fn a2_4_a_walk_to_a_free_spot_arrives_past_bodies_near_its_line() {
    type Case = (&'static str, &'static [(i64, i64)]);
    let cases: [Case; 4] = [
        ("one bystander 2 m short, in line", &[(-2_000_000, 0)]),
        ("one bystander 0.5 m short, in line", &[(-500_000, 0)]),
        (
            "a pair 0.5 m apart across the line, 1.5 m short",
            &[(-1_500_000, -250_000), (-1_500_000, 250_000)],
        ),
        (
            "a row of three 0.4 m apart across the line, 1.5 m short",
            &[
                (-1_500_000, -400_000),
                (-1_500_000, 0),
                (-1_500_000, 400_000),
            ],
        ),
    ];
    for (label, by) in cases {
        let (c, _) = sent_past(-6_000_000, by, false);
        let p = c.controller.body(id(1)).unwrap().pose.position;
        let spot = c.granted.get(&id(1)).copied();
        let off = spot.map(|s| flat(p, s));
        println!(
            "A2-4 {label}: ended {:?}; at ({}, {}) mm; short {}; spot {spot:?}, {off:?} µm off",
            c.ended.get(&id(1)),
            p.x / 1000,
            p.z / 1000,
            short(&c)
        );
        assert!(
            matches!(c.ended.get(&id(1)), Some((_, Progress::Done))),
            "{label}: done"
        );
        assert!(!short(&c), "{label}: a plain done, not short");
        assert!(
            off.is_some_and(|o| o <= skills::route::AT_SPOT),
            "{label}: on its spot: {off:?}"
        );
        assert!(c.settled(id(1)), "{label}: settled on its spot");
    }
}

/// #7640: a walk arrives on its granted spot, settled; its body is then handed into a place (a seat), and stood back on
/// the floor where it was, as a rise stands it. Held in the place it has left its standing spot: it is not settled on
/// it, seated or risen, so a walk to its own spot near it keeps the room at rest of a body risen
/// there. Before: settled still once risen, and a walker to the next seat's stand point ended done inside its room
/// (the crowd gate's indoors scene, 518 mm apart).
#[test]
fn a_body_handed_into_a_place_leaves_its_granted_spot() {
    let (mut c, mut t) = sent_past(-6_000_000, &[], false);
    assert!(c.settled(id(1)), "arrived on its spot");
    let at = c.controller.body(id(1)).unwrap().pose.position;
    let shape = replica::bodies::SkillShape {
        name: replica::encode::Name::new("test:sit").unwrap(),
        claims: vec![replica::bodies::Want::All(
            replica::bodies::Class::Locomotion,
        )],
        blocks: vec![],
        cancelled_by: vec![],
    };
    let d = c.controller.claim(id(1), &shape).unwrap();
    let seat = Frame {
        node: t.ground,
        slot: Some(1),
    };
    c.controller.slot_in(id(1), d, seat, c.now).unwrap();
    c.tick(&mut t).unwrap();
    assert!(!c.settled(id(1)), "seated, not settled on a spot");
    let placed = stand(&t, id(1), t.ground, at);
    c.controller.stand(id(1), d, placed, c.now).unwrap();
    c.controller.release(id(1), d).unwrap();
    c.tick(&mut t).unwrap();
    assert!(!c.settled(id(1)), "risen, not settled on the spot it left");
}

/// 0.133 A2-4 (review of #4364): a walk whose granted spot a body at rest stands on ends short of it, as near as the
/// crowd allows, and gives the spot back: it is not settled, and the spot is released at the next tick. The body comes
/// to rest there after the grant; one at rest before it keeps its room and is never granted over (#5617).
#[test]
fn a2_4_a_walk_ended_short_of_its_spot_releases_it() {
    let (mut c, mut t) = sent_past(-6_000_000, &[(0, 0)], true);
    let p = c.controller.body(id(1)).unwrap().pose.position;
    println!(
        "A2-4 spot taken: ended {:?}; {} mm from the point; spot {:?}; short {}",
        c.ended.get(&id(1)),
        flat(p, Vec3::new(0, 0, 0)) / 1000,
        c.granted.get(&id(1)),
        short(&c)
    );
    assert!(matches!(c.ended.get(&id(1)), Some((_, Progress::Done))));
    assert!(short(&c), "ended short of its spot");
    assert!(!c.settled(id(1)), "not settled on a spot it never reached");
    assert!(!c.granted.contains_key(&id(1)), "its grant is given back");
    c.tick(&mut t).unwrap();
    assert!(
        t.spots
            .record
            .iter()
            .any(|e| matches!(e, Entry::Release { who, .. } if *who == id(1))),
        "the spot is released"
    );
}

/// 0.133 A2-5 (review of #4399): the town's own overflow grounds. A point on the open ground overflows round itself;
/// a point on a building's floor onto the open ground, at that point in the ground's frame (as the ground's own read
/// of a standing point there gives it).
#[test]
fn a2_5_the_town_overflows_onto_the_open_ground() {
    let (mut t, nodes) = town();
    let (ground, f0) = (nodes["ground"], nodes["building/floor-0"]);
    let q = Vec3::new(500_000, 0, -3_000_000);
    let (on_ground, from_floor, stood) = t.with_ground(|_, g| {
        (
            g.overflow_at(ground, Vec3::new(1_000_000, 0, 2_000_000)),
            g.overflow_at(f0, q),
            g.stand(f0, q),
        )
    });
    println!(
        "A2-5 overflow grounds: {on_ground:?}; from the floor {from_floor:?}; the floor point {stood:?}"
    );
    assert_eq!(
        on_ground,
        vec![(ground, Vec3::new(1_000_000, 0, 2_000_000))]
    );
    let (_, world) = stood.expect("a body stands there");
    assert_eq!(from_floor.len(), 1);
    assert_eq!(from_floor[0].0, ground, "onto the open ground");
    assert!(
        flat(from_floor[0].1, world) <= 1_000,
        "the same point, in the ground's frame: {:?} {world:?}",
        from_floor[0].1
    );
}

/// 0.133 A2-5 (review of #4399), through the runner: more walkers sent to one point on the square than it has places.
/// Those granted overflow points walk there, end `done` as near as the crowd allows (`F_SHORT`) and hold them,
/// settled; none is refused.
#[test]
fn a2_5_walkers_beyond_a_full_place_end_done_on_overflow_points() {
    let (mut t, nodes) = town();
    let ground = nodes["ground"];
    let target = Target::new(ground, Vec3::ZERO);
    let mut c = Runner::new(TICK);
    // A first walker, for the table's size.
    send(
        &mut c,
        stand(&t, id(1), ground, Vec3::new(0, 0, -12_000_000)),
        SPEED,
        target,
        id(5001),
    )
    .unwrap();
    c.tick(&mut t).unwrap();
    c.tick(&mut t).unwrap();
    let places = t.spots.table(&target).expect("the table").places.len();
    let n = places + 12;
    let mut k = 1;
    'all: for row in 0..40i64 {
        for col in 0..30i64 {
            if k >= n {
                break 'all;
            }
            let at = Vec3::new(
                -17_400_000 + col * 1_200_000,
                0,
                -14_000_000 - row * 1_200_000,
            );
            send(
                &mut c,
                stand(&t, id(1 + k as u64), ground, at),
                SPEED,
                target,
                id(5001 + k as u64),
            )
            .unwrap();
            k += 1;
        }
    }
    for _ in 0..4_000 {
        if c.runs.is_empty() {
            break;
        }
        c.tick(&mut t).unwrap();
    }
    let who: Vec<Id> = (0..n).map(|k| id(1 + k as u64)).collect();
    let refused = who
        .iter()
        .filter(|w| matches!(c.ended.get(w), Some((_, Progress::Failed(_)))))
        .count();
    let over: Vec<Id> = who
        .iter()
        .copied()
        .filter(|w| matches!(t.spots.granted(*w, &target), Some(Ok(g)) if g.overflow))
        .collect();
    let done = over
        .iter()
        .filter(|w| {
            matches!(c.ended.get(w), Some((_, Progress::Done)))
                && c.fields
                    .get(w)
                    .is_some_and(|f| f.contains_key(&replica::host::F_SHORT))
                && c.settled(**w)
        })
        .count();
    println!(
        "A2-5 through the runner: {places} places, {n} sent; refused {refused}; on overflow points {}, of them done short and settled {done}; still walking {}",
        over.len(),
        c.runs.len()
    );
    assert_eq!(refused, 0, "none refused");
    assert!(over.len() >= 12, "the last sent overflow: {}", over.len());
    assert_eq!(
        done,
        over.len(),
        "each arrived, done as near as the crowd allows, holding its point"
    );
}

/// PR #5012's short walk (`rack-bay.mjs local --crew 6`, bay 2's third beam): a walker on one 16 m square, east of a
/// pond that stands across its straight way, sent to a point 2.8 m past the edge of the square beside it, is granted
/// that point itself. The coarse search measured the way across the squares' edge at the middle of the whole stretch
/// they share (7.4 m off the way here), so the point's 9.8 m walk cost 18.1 m, and a place 2.1 m short of it was
/// granted instead (in the trial, one 3.5 m short on the walker's own square: the walk ended `done` there).
#[test]
fn a_point_past_a_squares_edge_is_granted_itself_not_a_place_short_of_it() {
    // On the test world's open square: a pond 2 m wide, 4 m to 6 m east and 0.45 m to 9 m south of the origin. The
    // squares' edge is x = 0, their shared stretch from z = -16 m to 0 (its middle at z = -8 m).
    let pond = "{\"id\":\"pond\",\"kind\":\"pond\",\"level\":0,\"name\":\"a pond\",\"of\":\"water\",\
                \"polygon\":[[4000,-9000],[6000,-9000],[6000,-450],[4000,-450]]},";
    let w = testworld::generate(1, 0).expect("the test world");
    let text = w
        .text
        .replacen("\"places\":[", &format!("\"places\":[{pond}"), 1);
    let (mut t, _) = town_of(import_eden::load(&text).expect("the pond world loads"));
    let ground = t.ground;
    let (from, point) = (
        Vec3::new(7_000_000, 0, -600_000),
        Vec3::new(-2_800_000, 0, -600_000),
    );
    let got = bind(&mut t, 1, ground, from, Target::new(ground, point)).expect("a place");
    println!(
        "#5012: sent from {from:?} to {point:?}: granted {got:?}, {} mm from it",
        flat(got, point) / 1000
    );
    assert!(
        flat(got, point) <= 1_000,
        "the point itself, not a place short of it on the walker's own square: {got:?}"
    );
}

// #5592: a walk to a clear point that is free ends at it, whichever side it comes from.

/// The test world's open square with a pond 4 m by 1 m across it (x 3 m to 7 m, z -6 m to -5 m) and `things` boxes.
fn town_with_a_long_pond(things: usize) -> (Town, BTreeMap<String, Id>) {
    let w = testworld::generate(1, things).expect("the test world");
    let pond = "{\"id\":\"pond\",\"kind\":\"pond\",\"level\":0,\"name\":\"a pond\",\"of\":\"water\",\
                \"polygon\":[[3000,-6000],[7000,-6000],[7000,-5000],[3000,-5000]]},";
    let text = w
        .text
        .replacen("\"places\":[", &format!("\"places\":[{pond}"), 1);
    town_of(import_eden::load(&text).expect("the pond world loads"))
}

/// A point on the open ground, from mm.
fn at_mm(x: i64, z: i64) -> Vec3 {
    Vec3::new(x * 1_000, 0, z * 1_000)
}

/// Rows 1, 2, 3 and 8 of #5592's design.
#[test]
fn a_lone_body_sent_to_a_clear_point_ends_at_it_from_every_side() {
    let (north, south) = (at_mm(5_000, -4_000), at_mm(5_000, -7_000));
    let rows = [
        (1, at_mm(7_000, -7_000), north),
        (2, at_mm(9_000, -10_000), north),
        (3, at_mm(8_000, -3_000), south),
        (8, at_mm(3_000, -8_000), north),
    ];
    let mut wrong = 0;
    for (row, from, to) in rows {
        let (mut t, _) = town_with_a_long_pond(0);
        let target = Target::new(t.ground, to);
        let got = bind(&mut t, 1, target.node, from, target).expect("a place");
        println!("#5592 row {row}: from {from:?} {}", shown(to, Ok(got)));
        wrong += usize::from(got != to);
        // In the same tables again, the same place.
        let again = bind(&mut t, 2, target.node, from, target).expect("a place");
        assert_eq!(again, got, "the same place each time");
    }
    assert_eq!(wrong, 0, "rows ended somewhere else");
}

/// Sends `who` to `to` in `c`, from `from`, on the open ground.
fn send_from(c: &mut Runner, t: &Town, who: u64, from: Vec3, to: Vec3) {
    let g = t.ground;
    let b = stand(t, id(who), g, from);
    send(c, b, SPEED, Target::new(g, to), id(5_000 + who)).expect("sent");
}

#[test]
fn of_two_bodies_sent_to_a_clear_point_in_one_tick_the_first_by_id_gets_it_and_the_other_stands_beside_it()
 {
    let (mut t, _) = town_with_a_long_pond(0);
    let to = at_mm(5_000, -4_000);
    let mut c = Runner::new(TICK);
    // Sent in the other order: the grants are in id order.
    send_from(&mut c, &t, 2, at_mm(9_000, -10_000), to);
    send_from(&mut c, &t, 1, at_mm(7_000, -7_000), to);
    c.tick(&mut t).unwrap();
    let (a, b) = (c.granted[&id(1)], c.granted[&id(2)]);
    println!(
        "#5592 one tick: 1 {}; 2 {}",
        shown(to, Ok(a)),
        shown(to, Ok(b))
    );
    assert_eq!(a, to, "the first by id gets the point");
    assert!(
        (600_000..=701_000).contains(&flat(b, to)),
        "the other within one ring of it: {b:?}"
    );
}

#[test]
fn a_clear_point_that_is_held_is_not_given_again_and_the_next_body_stands_beside_it() {
    let (mut t, _) = town_with_a_long_pond(0);
    let to = at_mm(5_000, -4_000);
    let mut c = Runner::new(TICK);
    send_from(&mut c, &t, 2, at_mm(7_000, -7_000), to);
    c.tick(&mut t).unwrap();
    assert_eq!(c.granted[&id(2)], to, "the first sent holds the point");
    // A lower id sent later does not take it.
    send_from(&mut c, &t, 1, at_mm(9_000, -10_000), to);
    c.tick(&mut t).unwrap();
    let b = c.granted[&id(1)];
    println!("#5592 held: {}", shown(to, Ok(b)));
    assert_eq!(c.granted[&id(2)], to, "its holder keeps it");
    assert!((600_000..=701_000).contains(&flat(b, to)), "{b:?}");
}

/// The body that holds a clear point keeps it while others ask, one tick after another, whatever their ids.
#[test]
fn the_body_holding_a_clear_point_keeps_it_while_others_ask() {
    let (mut t, _) = town_with_a_long_pond(0);
    let to = at_mm(5_000, -4_000);
    let mut c = Runner::new(TICK);
    send_from(&mut c, &t, 5, at_mm(7_000, -7_000), to);
    c.tick(&mut t).unwrap();
    for (who, from) in [(1, (9_000, -10_000)), (9, (5_000, 0)), (2, (3_000, -8_000))] {
        send_from(&mut c, &t, who, at_mm(from.0, from.1), to);
        c.tick(&mut t).unwrap();
        assert_ne!(c.granted[&id(who)], to, "{who} is not given it");
    }
    for _ in 0..600 {
        c.tick(&mut t).unwrap();
        assert_eq!(c.granted[&id(5)], to, "its holder keeps it");
    }
    let places: BTreeSet<Vec3> = c.granted.values().copied().collect();
    assert_eq!(places.len(), 4, "each its own place: {:?}", c.granted);
}

#[test]
fn a_clear_point_kept_for_anothers_room_is_not_given() {
    let (mut t, _) = town_with_a_long_pond(0);
    let mut c = Runner::new(TICK);
    // Sent into the pond, 50 mm from its north bank: a fine place beside it, which keeps a body's room.
    send_from(&mut c, &t, 1, at_mm(5_000, -3_000), at_mm(5_000, -5_050));
    c.tick(&mut t).unwrap();
    let held = c.granted[&id(1)];
    assert_eq!(held, at_mm(5_000, -4_950));
    // A clear point 0.45 m from that body.
    let near = at_mm(5_000, -4_500);
    send_from(&mut c, &t, 2, at_mm(5_000, -2_000), near);
    c.tick(&mut t).unwrap();
    let got = c.granted[&id(2)];
    println!("#5592 kept for room: {}", shown(near, Ok(got)));
    // #7483: the nearest fine place out of that body's room, not the first full ring (5000, -3800) as before.
    assert_eq!(got, at_mm(5_000, -4_200), "as near as a body fits");
    assert!(flat(got, held) >= 700_000, "out of its room: {got:?}");
}

/// #7483: a large body sent to a point 717 mm from where a medium body holds its own point (the spot tables keep the
/// two `Size::room_mm` apart, 1030 mm: both radii, 890 mm, and 140 more) ends as near the point as it fits beside that
/// body: within one large radius of the nearest such place (on their line through the point), never inside the medium
/// body's room, and on the fine rings round the point. Before, only the full rings were offered and the walk ended a
/// ring (0.7 m) or more off the point (1.2 m in the crowd gate). Run from three sides; from the fourth, behind the
/// medium body, the straight way in to every place beside the point crosses that body, and #6040's way-in rule grants
/// a place 1.4 m off instead (not this rule's to change).
#[test]
fn a_walk_to_a_point_another_body_keeps_ends_as_near_as_a_body_fits() {
    use replica::kinds::sizes::{Build, Size};
    let built = |size| Build {
        size,
        ..Build::STANDARD
    };
    let (occupant, walker) = (id(1), id(2));
    let (held, to) = (at_mm(5_000, -3_000), at_mm(5_717, -3_000));
    let room = Size::Large.room_mm(Size::Medium) * 1_000;
    // The nearest place a large body fits beside the medium one: on their line through the point, `room` from it.
    let fits = Vec3::new(held.x + room, 0, held.z);
    for (side, from) in [
        ("north", at_mm(5_700, 0)),
        ("east", at_mm(9_000, -3_000)),
        ("south", at_mm(5_700, -4_400)),
    ] {
        let (mut t, _) = town_with_a_long_pond(0);
        t.prepare_classes([Size::Medium, Size::Large])
            .expect("the classes");
        let g = t.ground;
        let mut c = Runner::new(TICK);
        let place = |c: &mut Runner, t: &Town, who: Id, at: Vec3, size: Size| {
            let b = t.surfaces_for(size).expect("prepared")[&g]
                .place_built(
                    who,
                    Frame {
                        node: g,
                        slot: None,
                    },
                    at,
                    Quat::IDENTITY,
                    built(size),
                )
                .expect("a body stands");
            c.controller
                .add_built(common::humanoid(), b, built(size))
                .expect("added");
        };
        place(&mut c, &t, occupant, held, Size::Medium);
        place(&mut c, &t, walker, from, Size::Large);
        let sent = |c: &mut Runner, who: Id, target: Vec3, order: u64| {
            c.send(
                who,
                Box::new(skills::route::Route::sent(SPEED, TICK)),
                Target::new(g, target),
                id(order),
            )
            .expect("sent");
        };
        // The medium body holds its own point, where it stands.
        sent(&mut c, occupant, held, 5_001);
        for _ in 0..40 {
            c.tick(&mut t).unwrap();
        }
        assert_eq!(
            c.granted.get(&occupant),
            Some(&held),
            "{side}: it holds its point"
        );
        sent(&mut c, walker, to, 5_002);
        for _ in 0..1_200 {
            c.tick(&mut t).unwrap();
            if c.ended.contains_key(&walker) {
                break;
            }
        }
        let p = c.controller.body(walker).unwrap().pose.position;
        println!(
            "#7483 {side}: ended {:?}, granted {:?}; {} mm from the point, {} mm from the medium body, {} mm from \
             the nearest fit",
            c.ended.get(&walker),
            c.granted.get(&walker),
            flat(p, to) / 1_000,
            flat(p, held) / 1_000,
            flat(p, fits) / 1_000
        );
        assert!(
            matches!(c.ended.get(&walker), Some((_, Progress::Done))),
            "{side}: done"
        );
        assert!(
            flat(p, fits) <= Size::Large.radius_mm() * 1_000,
            "{side}: within one radius of the nearest place it fits: {p:?}"
        );
        assert!(
            flat(p, held) >= room - 20_000,
            "{side}: out of the medium body's room: {p:?}"
        );
        assert!(
            flat(p, to) <= sim::spots::NEAR_MOST + skills::route::AT_SPOT,
            "{side}: on the fine rings round its point: {p:?}"
        );
    }
}

/// The town's ground, counting the walks measured on it.
struct Walks<'a>(&'a mut dyn Ground, usize);

impl Ground for Walks<'_> {
    fn stand(&self, node: Id, p: Vec3) -> Option<(Vec3, Vec3)> {
        self.0.stand(node, p)
    }
    fn passage(&self, node: Id, p: Vec3) -> bool {
        self.0.passage(node, p)
    }
    fn in_passage_itself(&self, node: Id, p: Vec3) -> bool {
        self.0.in_passage_itself(node, p)
    }
    fn walk(&mut self, an: Id, a: Vec3, bn: Id, b: Vec3) -> Option<i64> {
        self.1 += 1;
        self.0.walk(an, a, bn, b)
    }
    fn may_reach(&self, an: Id, a: Vec3, bn: Id, b: Vec3) -> bool {
        self.0.may_reach(an, a, bn, b)
    }
    fn overflow_at(&self, node: Id, p: Vec3) -> Vec<(Id, Vec3)> {
        self.0.overflow_at(node, p)
    }
    fn start(&self, node: Id, p: Vec3) -> Option<(Vec3, Vec3)> {
        self.0.start(node, p)
    }
}

#[test]
fn a_lone_asker_to_a_clear_point_measures_one_walk() {
    let (mut t, _) = town_with_a_long_pond(0);
    let ground = t.ground;
    // On open ground, and round the pond.
    for (from, to) in [
        (at_mm(-8_000, 6_000), at_mm(-2_000, 3_000)),
        (at_mm(7_000, -7_000), at_mm(5_000, -4_000)),
    ] {
        let target = Target::new(ground, to);
        let ask = Ask {
            who: id(1),
            order: id(2),
            node: ground,
            from,
            target,
            carried: false,
        };
        let (place, walks) = t.with_ground(|_, g| {
            let mut g = Walks(g, 0);
            let mut spots = Spots::new();
            spots.write(&mut g, &[ask], 0).expect("written");
            (spots.of(id(1), &target), g.1)
        });
        println!("#5592 walks measured from {from:?} to {to:?}: {walks}, granted {place:?}");
        assert_eq!((place, walks), (Some(Ok(to)), 1));
    }
}

/// Ticks `c` until every body in `who` has arrived, at most 30 s of world time.
fn until_arrived(c: &mut Runner, t: &mut Town, who: &[u64]) {
    for _ in 0..600 {
        if who.iter().all(|w| arrived(c, id(*w)).is_some()) {
            return;
        }
        c.tick(t).unwrap();
    }
    panic!("not all arrived: {:?}", c.ended);
}

/// Sends `who`, standing where it is, to `to` for the order `order`.
fn send_again(c: &mut Runner, who: u64, to: Vec3, order: u64, ground: Id) {
    let b = *c.controller.body(id(who)).expect("a body");
    send(c, b, SPEED, Target::new(ground, to), id(order)).expect("sent");
}

/// The #5592 trace's freed point: body 2 stands on a place beside a clear point that body 1 holds. Its holder walks
/// off. A new order sends body 2 to the point: it is granted the point and walks there. Before the point is freed, a
/// new order keeps body 2's place; and the same order sent again (the engine's resend) keeps its place even once the
/// point is free. Returns the town's record, for the replay check.
fn freed_point(engine_resend_first: bool) -> Vec<Entry> {
    let (mut t, _) = town_with_a_long_pond(0);
    let ground = t.ground;
    let to = at_mm(5_000, -4_000);
    let mut c = Runner::new(TICK);
    send_from(&mut c, &t, 1, at_mm(7_000, -7_000), to);
    send_from(&mut c, &t, 2, at_mm(9_000, -10_000), to);
    c.tick(&mut t).unwrap();
    assert_eq!(c.granted[&id(1)], to, "body 1 holds the point");
    let beside = c.granted[&id(2)];
    assert!(
        (600_000..=701_000).contains(&flat(beside, to)),
        "{beside:?}"
    );
    until_arrived(&mut c, &mut t, &[1, 2]);
    // A new order while the point is held: body 2 keeps its place, and body 1 keeps the point.
    send_again(&mut c, 2, to, 9_001, ground);
    c.tick(&mut t).unwrap();
    assert_eq!(c.granted[&id(2)], beside, "a held point is not taken");
    assert_eq!(c.granted[&id(1)], to, "its holder keeps it");
    until_arrived(&mut c, &mut t, &[2]);
    // Body 1 walks off to a point 6 m away: the point is free.
    send_again(&mut c, 1, at_mm(-1_000, -2_000), 9_002, ground);
    c.tick(&mut t).unwrap();
    if engine_resend_first {
        // The same order sent again keeps its place, the point free or not.
        send_again(&mut c, 2, to, 9_001, ground);
        c.tick(&mut t).unwrap();
        assert_eq!(c.granted[&id(2)], beside, "the same order keeps its place");
        until_arrived(&mut c, &mut t, &[2]);
    }
    // A new order: the point.
    send_again(&mut c, 2, to, 9_003, ground);
    c.tick(&mut t).unwrap();
    assert_eq!(c.granted[&id(2)], to, "a new order takes the freed point");
    until_arrived(&mut c, &mut t, &[1, 2]);
    let b = c.controller.body(id(2)).expect("body 2").pose.position;
    let gap = flat(b, to);
    println!("#5592 freed point: body 2 from {beside:?} to the point, ends {gap} µm from it");
    assert!(gap <= 50_000, "it walks there: {gap} µm off");
    // Its move is recorded: the old place released, the point granted, for the new order.
    let tail: Vec<&Entry> = t
        .spots
        .record
        .iter()
        .filter(
            |e| matches!(e, Entry::Grant { who, .. } | Entry::Release { who, .. } if *who == id(2)),
        )
        .collect();
    assert!(
        matches!(
            tail[tail.len() - 2..],
            [
                Entry::Release { why: "spot-moved", .. },
                Entry::Grant { place: (0, 0), cause: Cause::Intent(o), .. }
            ] if *o == id(9_003)
        ),
        "{tail:?}"
    );
    t.spots.record.clone()
}

#[test]
fn a_new_order_to_a_freed_clear_point_takes_it_and_a_resend_keeps_its_place() {
    let a = freed_point(false);
    assert_eq!(a, freed_point(false), "the same record each run");
    freed_point(true);
}

/// A body that holds the clear point itself, sent there again by a new order, keeps it; so does a body that holds a
/// place beside a point that is not clear (here, in a pond): a new order never loses a place.
#[test]
fn a_new_order_never_loses_a_place() {
    let (mut t, _) = town_with_a_long_pond(0);
    let ground = t.ground;
    let mut c = Runner::new(TICK);
    let to = at_mm(5_000, -4_000);
    let wet = at_mm(5_000, -5_500);
    send_from(&mut c, &t, 1, at_mm(7_000, -7_000), to);
    send_from(&mut c, &t, 2, at_mm(5_000, -8_000), wet);
    c.tick(&mut t).unwrap();
    let (a, b) = (c.granted[&id(1)], c.granted[&id(2)]);
    assert_eq!(a, to);
    until_arrived(&mut c, &mut t, &[1, 2]);
    send_again(&mut c, 1, to, 9_101, ground);
    send_again(&mut c, 2, wet, 9_102, ground);
    for _ in 0..5 {
        c.tick(&mut t).unwrap();
    }
    assert_eq!(
        (c.granted[&id(1)], c.granted[&id(2)]),
        (a, b),
        "each keeps its place"
    );
    assert!(
        !t.spots.record.iter().any(|e| matches!(
            e,
            Entry::Release {
                why: "spot-moved",
                ..
            }
        )),
        "nothing moved"
    );
}

/// One effect making `change` to `node`, by the creator, numbered from the zone's next sequence.
fn part(t: &Town, node: Id, change: Change) -> Part {
    let e = Effect {
        envelope: Envelope {
            sequence: t.doors.next,
            at: 0,
            cause: Cause::Intent(id(9_000)),
            actor: Actor::Creator(id(9_001)),
            audience: Audience::Everyone,
            node,
        },
        body: Body::Changes(vec![ChangeRec {
            change,
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    };
    let bytes = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(t.doors.header.hash().to_bytes())),
        (2, Value::Array(vec![e.to_value()])),
    ])))
    .unwrap();
    Part::read(&bytes).unwrap()
}

/// `node`'s solids set to `rows` (mm: middle x and z, half x and z; 1.5 m tall), as a part.
fn set_boxes(t: &Town, node: Id, rows: &[[u64; 4]]) -> Part {
    let rows = rows.iter().map(|&[x, z, hx, hz]| {
        let row = [x, z, hx, hz, 0, 0, 1_500, 5, 0];
        Value::Array(row.iter().map(|&v| Value::Uint(v)).collect())
    });
    let change = Change::Set {
        node,
        field: import_eden::F_SOLIDS,
        to: Value::Array(rows.collect()),
        by: None,
    };
    part(t, node, change)
}

/// Builds `p` off the clock and installs it, keeping it in `log`; only some of the open ground's squares are cut again.
fn install(t: &mut Town, log: &mut Vec<Part>, p: Part) {
    let (header, versions, basis) = (t.doors.header.clone(), t.versions.clone(), t.basis());
    let r = Town::rebuild(t.tree.frozen(), &header, t.ground, &versions, &basis, &p)
        .expect("the rebuild");
    assert!(
        r.squares() > 0,
        "its squares alone are cut again: {:?}",
        r.why
    );
    t.install(r, &p)
        .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
    log.push(p);
}

/// The places given round the clear point north of the pond: to a lone body from each side of it, then to four sent
/// together.
fn round_the_point(t: &mut Town) -> Vec<Vec3> {
    let (g, to) = (t.ground, at_mm(5_000, -4_000));
    let from = [
        (7_000, -7_000),
        (9_000, -10_000),
        (5_000, 0),
        (3_000, -8_000),
    ];
    let from = from.map(|(x, z)| at_mm(x, z));
    let mut places = Vec::new();
    for (k, f) in from.into_iter().enumerate() {
        places.push(bind(t, 1 + k as u64, g, f, Target::new(g, to)).expect("a place"));
    }
    let mut c = Runner::new(TICK);
    for (k, f) in from.into_iter().enumerate() {
        send_from(&mut c, t, 11 + k as u64, f, to);
    }
    c.tick(t).unwrap();
    places.extend(c.granted.values());
    assert_eq!(places.len(), 8, "each has a place");
    places
}

/// The grant after a change of the ground uses the ground as it is: walls put up round a clear point make it a pocket
/// no walk reaches (#4072), then are taken away. A world rebuilt from its log, and one restored from a checkpoint,
/// gives lone bodies and a crowd the same places as the one that ran, after each change.
#[test]
fn the_grant_after_a_change_uses_the_ground_as_it_is_and_a_restart_gives_the_same() {
    let (mut t, nodes) = town_with_a_long_pond(3);
    let ground = t.ground;
    let base = t.tree.frozen();
    let thing = nodes
        .iter()
        .filter(|(k, _)| k.starts_with("box-"))
        .map(|(_, &n)| n)
        .find(|&n| t.tree.node(t.tree.handle(n).unwrap()).unwrap().parent() == Some(ground))
        .expect("a box on the square");
    let place = t
        .tree
        .node(t.tree.handle(thing).unwrap())
        .unwrap()
        .place()
        .unwrap();
    let mut log = Vec::new();
    let from = Frame {
        node: ground,
        slot: None,
    };
    let pose = Pose {
        frame: from,
        position: at_mm(3_500, -6_000),
        orientation: Quat::IDENTITY,
        support: place.support,
    };
    let p = part(
        &t,
        thing,
        Change::Reparent {
            node: thing,
            from,
            pose,
        },
    );
    install(&mut t, &mut log, p);
    // Its box over the pond; then walls west, east and north of the point, into the pond; then its box again.
    let away: &[[u64; 4]] = &[[1_500, 500, 100, 100]];
    let walls: &[[u64; 4]] = &[
        [500, 1_850, 100, 1_150],
        [2_500, 1_850, 100, 1_150],
        [1_500, 2_900, 1_100, 100],
    ];
    let to = at_mm(5_000, -4_000);
    let mut seen = Vec::new();
    for boxes in [away, walls, away] {
        let p = set_boxes(&t, thing, boxes);
        install(&mut t, &mut log, p);
        let ran = round_the_point(&mut t);
        let header = t.doors.header.clone();
        let started = |tree: Tree| {
            let next = tree.next();
            let doors = Doors::new(header.clone(), t.doors.rules.clone(), next);
            Town::new(tree, ground, doors).expect("the town")
        };
        let mut tree = base.frozen();
        for p in &log {
            tree.apply(&header, p).expect("applied");
        }
        let mut rebuilt = started(tree);
        assert_eq!(round_the_point(&mut rebuilt), ran, "rebuilt from its log");
        // Through a checkpoint on the disk.
        let dir =
            std::env::temp_dir().join(format!("souls-5592-{}-{}", std::process::id(), log.len()));
        let _ = std::fs::remove_dir_all(&dir);
        let version = Version {
            lineage: Scope(header.lineage.0),
            zone: header.zone,
            epoch: 1,
            sequence: rebuilt.tree.next(),
        };
        let mut c = Checkpoints::open(&dir, 1, Blobs::default()).expect("opened");
        c.take(&mut rebuilt.tree, version, log.len() as u64, b"")
            .expect("taken");
        c.wait().expect("written");
        let mut restored = started(restore(&dir).expect("read").expect("a checkpoint").tree);
        assert_eq!(round_the_point(&mut restored), ran, "from a checkpoint");
        std::fs::remove_dir_all(&dir).expect("removed");
        seen.push(ran);
    }
    println!("#5592 round the point: {seen:?}");
    let [open, walled, again] = &seen[..] else {
        unreachable!("three states")
    };
    assert_eq!(open, again, "the walls taken away, as before them");
    // Each lone body, and the first of the crowd by id.
    assert!(open[..5].iter().all(|p| *p == to), "at the point: {open:?}");
    assert!(open[5..].iter().all(|p| *p != to), "one holder: {open:?}");
    let pocket = [4_100_000, 5_900_000, -5_000_000, -3_200_000];
    assert!(
        walled.iter().all(|p| !inside(*p, pocket)),
        "never in the pocket: {walled:?}"
    );
}

/// A set of crowd starts that #5592 changed: the map, the node (its number in the world), the clear point, four
/// starts in id order (all µm), and the place each is given. Each body has the same place however many are sent
/// after it.
struct Changed {
    map: &'static str,
    node: u64,
    to: [i64; 2],
    from: [[i64; 2]; 4],
    places: [[i64; 2]; 4],
}

/// The six sets of 2,326 measured (Eden 2026 and the Mars camp, 30 Nov). Before #5592, body 1 was given a place 0.7 m
/// off and body 2 the point.
const CHANGED: [Changed; 6] = [
    Changed {
        map: "eden",
        node: 1,
        to: [84665000, -67041000],
        from: [
            [90365479, -71032518],
            [87259299, -76088395],
            [83303317, -65977137],
            [78420281, -64643877],
        ],
        places: [
            [84665000, -67041000],
            [84665000, -67741000],
            [84059000, -67391000],
            [85271000, -66691000],
        ],
    },
    Changed {
        map: "eden",
        node: 1,
        to: [-23740000, 103439000],
        from: [
            [-19342500, 95822307],
            [-25722319, 104239909],
            [-27864314, 100099197],
            [-25734628, 102240506],
        ],
        places: [
            [-23740000, 103439000],
            [-24346000, 103789000],
            [-23740000, 104139000],
            [-24952000, 102739000],
        ],
    },
    Changed {
        map: "eden",
        node: 1,
        to: [-15262000, -111854000],
        from: [
            [-12660070, -114847178],
            [-16504908, -110319137],
            [-12614560, -110325500],
            [-23225155, -110449881],
        ],
        places: [
            [-15262000, -111854000],
            [-15868000, -111504000],
            [-14656000, -111504000],
            [-15868000, -112204000],
        ],
    },
    Changed {
        map: "mars-camp",
        node: 1,
        to: [22172000, -13113000],
        from: [
            [24595337, -18555904],
            [24204628, -21265425],
            [24338670, -13150819],
            [24520222, -16466608],
        ],
        places: [
            [22172000, -13113000],
            [22172000, -13813000],
            [22778000, -12763000],
            [22778000, -13463000],
        ],
    },
    Changed {
        map: "mars-camp",
        node: 1,
        to: [-23007000, -1184000],
        from: [
            [-18226670, 2971478],
            [-18513383, -4954592],
            [-25676125, -8517361],
            [-25521471, -2880032],
        ],
        places: [
            [-23007000, -1184000],
            [-22401000, -1534000],
            [-23007000, -1884000],
            [-23613000, -1534000],
        ],
    },
    Changed {
        map: "mars-camp",
        node: 13,
        to: [-329000, -3999000],
        from: [
            [-1656019, 3526901],
            [2909524, 2946037],
            [-2984158, -3386008],
            [-4139863, -4809024],
        ],
        places: [
            [-329000, -3999000],
            [277000, -3649000],
            [-935000, -3649000],
            [-935000, -4349000],
        ],
    },
];

fn changed_town(map: &str) -> Town {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let (var, file) = match map {
        "eden" => ("EDEN_FACTS", "eden-2026"),
        _ => ("MARS_CAMP_FACTS", "mars-camp"),
    };
    let path = std::env::var(var)
        .unwrap_or_else(|_| format!("{root}/.local/import-eden/{file}.facts.json"));
    let text = std::fs::read_to_string(path).expect("the facts file");
    let (mut t, _) = town_of(import_eden::load(&text).expect("the world loads"));
    if map == "eden" {
        t.set_entry(at_mm(74_000, -1_000));
    }
    t
}

impl Changed {
    /// The bodies at the starts `order` names, sent in that order, with a tick after each when `apart`; `who[k]` is
    /// the id of the body at start `k`. The place each start is given, in the starts' order.
    fn given(&self, base: &Town, who: [u64; 4], order: &[usize], apart: bool) -> Vec<Vec3> {
        let mut t = base.duplicate();
        let node = Id::new(t.ground.scope(), self.node).unwrap();
        let on = |t: &Town, [x, z]: [i64; 2]| {
            let y = t.map.spot(node, Vec3::new(x, 0, z)).expect("stands").at[1];
            Vec3::new(x, y * 1_000, z)
        };
        let target = Target::new(node, on(&t, self.to));
        let mut c = Runner::new(TICK);
        for &k in order {
            let b = stand(&t, id(who[k]), node, on(&t, self.from[k]));
            send(&mut c, b, SPEED, target, id(5_000 + who[k])).expect("sent");
            if apart {
                c.tick(&mut t).unwrap();
            }
        }
        c.tick(&mut t).unwrap();
        let mut sent = order.to_vec();
        sent.sort_unstable();
        sent.iter().map(|&k| c.granted[&id(who[k])]).collect()
    }

    fn gap(&self, p: Vec3) -> i64 {
        flat(p, Vec3::new(self.to[0], p.y, self.to[1]))
    }
}

/// Every order of four.
fn orders() -> Vec<[usize; 4]> {
    let mut all = Vec::new();
    for n in 0..256usize {
        let o = [n / 64, n / 16 % 4, n / 4 % 4, n % 4];
        if BTreeSet::from(o).len() == 4 {
            all.push(o);
        }
    }
    all
}

/// Records a known cost of #5592 (accepted on the issue), not a wanted result: in these crowds the body with the lowest
/// id takes the point, where body 2 did, and the crowd walks farther in all.
#[test]
#[ignore = "needs the generated Eden and Mars camp facts files (EDEN_FACTS, MARS_CAMP_FACTS)"]
fn known_cost_the_six_changed_crowds_at_every_size() {
    let towns = ["eden", "mars-camp"].map(|m| (m, changed_town(m)));
    for s in &CHANGED {
        let t = &towns.iter().find(|(m, _)| *m == s.map).expect("its map").1;
        for n in 1..=4 {
            let order: Vec<usize> = (0..n).collect();
            let got = s.given(t, [1, 2, 3, 4], &order, false);
            let gaps: Vec<i64> = got.iter().map(|p| s.gap(*p) / 1_000).collect();
            println!("#5592 {} {:?}, {n} sent: gaps {gaps:?} mm", s.map, s.to);
            let want = &s.places[..n];
            let got: Vec<[i64; 2]> = got.iter().map(|p| [p.x, p.z]).collect();
            assert_eq!(got, want, "{} {:?}, {n} sent", s.map, s.to);
            assert_eq!((got[0], gaps[0]), (s.to, 0), "the first by id has it");
        }
    }
}

/// Records a known cost of #5592 (accepted on the issue), not a wanted result: with four sent to the second set's
/// point, one ends 1.4 m off. A place 0.7 m off is free, and by today's cost dearer by 21.7 mm. Before, none of these
/// orders did. Which body it is depends on the ids, or on who asks first; never on the order within one tick.
#[test]
#[ignore = "needs the generated Eden facts file (EDEN_FACTS)"]
fn known_cost_one_of_four_ends_farther_off_in_some_orders() {
    let t = changed_town("eden");
    let s = &CHANGED[1];
    let far = |got: &[Vec3]| got.iter().any(|p| s.gap(*p) > 1_000_000);
    let (mut sent, mut ids, mut apart) = (0, 0, 0);
    let first = s.given(&t, [1, 2, 3, 4], &[0, 1, 2, 3], false);
    for o in orders() {
        let one_tick = s.given(&t, [1, 2, 3, 4], &o, false);
        assert_eq!(one_tick, first, "the order within a tick changes nothing");
        sent += usize::from(far(&one_tick));
        let who = o.map(|k| k as u64 + 1);
        ids += usize::from(far(&s.given(&t, who, &[0, 1, 2, 3], false)));
        apart += usize::from(far(&s.given(&t, [1, 2, 3, 4], &o, true)));
    }
    println!("#5592 1.4 m off in: {sent} orders in a tick, {ids} id orders, {apart} a tick apart");
    assert_eq!((sent, ids, apart), (24, 4, 4), "of 24 each; before, none");
}

/// N4 item 6 (#5279 follow-up): what a target in a doorway's clearance costs. Its table keeps the fine places round it
/// (`NEAR_PITCH` rings out to twice `CLEAR`, the nearest points clear of the passage) beside the ordinary rings. Sent to
/// the hall's front doorway from 5 m off, one walker's first tick (its table built, its place granted) against the same
/// to a clear point on the square, each on a fresh town, five times; and the table's places' memory. Prints both; the
/// memory is held under 1 MB (the brief's line for cutting the rings), the time is measured in release on the farm:
/// 28 Nov, 191 places (16,808 bytes), the first tick 1.21 ms against 0.39 ms to a clear point (about 0.8 ms more).
#[test]
#[ignore = "a measurement: run with --release -- --ignored --nocapture"]
// The wall clock times the test, never the engine (as `tests/sizes.rs`).
#[allow(clippy::disallowed_methods)]
fn a3_a_doorway_targets_fine_places_cost_measured() {
    use std::time::Instant;
    let hz = testworld::HALL_DEPTH / 2 + testworld::WALL / 2;
    let door = Vec3::new(0, 0, (testworld::HALL_Z - hz) * 1000);
    let square = Vec3::new(5_000_000, 0, 10_000_000);
    let times = |goal: Vec3| -> (Vec<u128>, usize, usize) {
        let mut out = Vec::new();
        let (mut places, mut fine) = (0, 0);
        for _ in 0..5 {
            let (mut t, _) = town();
            let ground = t.ground;
            let from = Vec3::new(goal.x, 0, goal.z - 5_000_000);
            let t0 = Instant::now();
            bind(&mut t, 1, ground, from, Target::new(ground, goal)).expect("bound");
            out.push(t0.elapsed().as_micros());
            let table = t
                .spots
                .table(&Target::new(ground, goal))
                .expect("its table");
            places = table.places.len();
            fine = table.places.iter().filter(|p| p.ring == 0).count();
        }
        out.sort();
        (out, places, fine)
    };
    let (d, dn, dfine) = times(door);
    let (c, cn, _) = times(square);
    let bytes = |n: usize| n * std::mem::size_of::<sim::spots::Place>();
    println!(
        "a doorway target: {dn} places ({dfine} of them fine, {} bytes), first tick {d:?} µs (median {}); a clear \
         target: {cn} places ({} bytes), first tick {c:?} µs (median {}); the doorway's fine places cost about {} µs \
         more",
        bytes(dn),
        d[2],
        bytes(cn),
        c[2],
        d[2].saturating_sub(c[2])
    );
    assert!(
        dfine > 1,
        "the doorway target keeps its fine places: {dfine}"
    );
    assert!(bytes(dn) < 1 << 20, "under 1 MB: {} bytes", bytes(dn));
}

// #5609: a point no body can stand on is given the nearest clear ground beside it by the plain rule (the least walk
// plus `WEIGHT` times the gap to the point); there is no second step. A Soul goes round an obstacle to end nearer only
// while the way round costs under 3 m of walk for each metre nearer.

/// The place of `target`'s table nearest the point, of those `keep` takes: the nearest clear ground beside it there.
fn nearest_ground(t: &Town, target: Target, keep: impl Fn(&Vec3) -> bool) -> Vec3 {
    let to = target.point();
    t.spots
        .table(&target)
        .expect("its table")
        .places
        .iter()
        .map(|q| q.at)
        .filter(keep)
        .min_by_key(|q| (flat(*q, to), q.x, q.z))
        .expect("a place")
}

/// The walk the engine measures from `from` to `to` on the open ground, µm.
fn measured(t: &mut Town, from: Vec3, to: Vec3) -> i64 {
    let g = t.ground;
    t.with_ground(|_, gr| gr.walk(g, from, g, to))
        .expect("a walk")
}

/// #5609: a point just inside a box's clearance, asked by a lone body from each of eight sides 4 m off, is given a
/// place within 0.1 m of the nearest clear ground beside it.
#[test]
fn a_point_in_a_boxs_clearance_is_given_the_nearest_ground_from_every_side() {
    let w = testworld::generate(1, 60).expect("the test world with boxes");
    let (base, nb) = town_of(import_eden::load(&w.text).unwrap());
    let ground = base.ground;
    let b = nb
        .iter()
        .filter(|(k, _)| k.starts_with("box-"))
        .filter_map(|(_, &n)| {
            let node = base.tree.node(base.tree.handle(n)?)?;
            if node.parent() != Some(ground) {
                return None;
            }
            node.place().map(|p| p.position)
        })
        .min_by_key(|p| flat(*p, Vec3::ZERO))
        .expect("a box on the square");
    // 0.25 m east of the box's middle: past its 0.15 m half, inside a body's clearance of it.
    let to = Vec3::new(b.x + 250_000, b.y, b.z);
    let sides = [
        (4_000, 0),
        (2_828, 2_828),
        (0, 4_000),
        (-2_828, 2_828),
        (-4_000, 0),
        (-2_828, -2_828),
        (0, -4_000),
        (2_828, -2_828),
    ];
    let mut worst = 0;
    for (k, (dx, dz)) in sides.into_iter().enumerate() {
        let from = Vec3::new(to.x + dx * 1_000, to.y, to.z + dz * 1_000);
        let mut t = base.duplicate();
        let target = Target::new(ground, to);
        let got = bind(&mut t, 1, ground, from, target);
        println!("#5609 box, side {k}: {}", shown(to, got.clone()));
        let p = got.expect("a place");
        assert!(
            !t.spots.table(&target).expect("its table").clear,
            "the point is not clear ground"
        );
        let near = flat(nearest_ground(&t, target, |_| true), to);
        worst = worst.max(flat(p, to) - near);
        assert!(
            flat(p, to) <= near + 100_000,
            "side {k}: {} mm off, the nearest ground {} mm",
            flat(p, to) / 1_000,
            near / 1_000
        );
    }
    println!(
        "#5609 box: worst {} mm past the nearest ground",
        worst / 1_000
    );
}

/// #5609 (#5592's table, #5582): a lone Soul sent to Eden's (78, 3), a point beside a bench that no body can stand
/// on, from each of the six starts, is given the nearest clear ground beside it, 0.1 m off. Before #5595's truer walks
/// five of the six ended 0.4 m to 1.4 m off, by the same rule on walks measured too long.
#[test]
#[ignore = "needs the generated Eden facts file (EDEN_FACTS)"]
fn a_lone_soul_sent_to_edens_78_3_is_given_the_nearest_ground_from_every_start() {
    let base = changed_town("eden");
    let ground = base.ground;
    let to = at_mm(78_000, 3_000);
    let starts = [
        (75_000, -1_000),
        (74_000, 0),
        (70_000, 1_000),
        (77_700, 1_500),
        (78_000, 5_000),
        (78_000, 0),
    ];
    for (x, z) in starts {
        let mut t = base.duplicate();
        let y = t.map.spot(ground, at_mm(x, z)).expect("stands").at[1];
        let from = Vec3::new(x * 1_000, y * 1_000, z * 1_000);
        let target = Target::new(ground, to);
        let got = bind(&mut t, 1, ground, from, target);
        println!("#5609 Eden from ({x}, {z}) mm: {}", shown(to, got.clone()));
        let p = got.expect("a place");
        assert!(
            !t.spots.table(&target).expect("its table").clear,
            "not clear ground"
        );
        let near = flat(nearest_ground(&t, target, |_| true), to);
        assert_eq!(near, 100_000, "the nearest clear ground is 0.1 m off");
        assert_eq!(
            flat(p, to),
            near,
            "from ({x}, {z}) mm: given the nearest ground"
        );
    }
}

/// #5609: Eden's point by water at (-227, 184), asked from 4 m off on each side that stands. Where the nearest ground
/// is past the water, the body stays on its own side: the way round costs over 3 m of walk for each metre nearer
/// (from the east, 1.4 m nearer for about 527 m more walk; it is given a place 4.2 m off, on its own side).
#[test]
#[ignore = "needs the generated Eden facts file (EDEN_FACTS)"]
fn on_eden_a_body_stops_on_its_own_side_of_water_when_the_way_round_is_long() {
    let base = changed_town("eden");
    let ground = base.ground;
    let to = at_mm(-227_000, 184_000);
    let mut stayed = 0;
    for (dx, dz) in [(4_000, 0), (-4_000, 0), (0, 4_000), (0, -4_000)] {
        let (x, z) = (-227_000 + dx, 184_000 + dz);
        let mut t = base.duplicate();
        let Some(s) = t.map.spot(ground, at_mm(x, z)) else {
            continue;
        };
        let from = Vec3::new(x * 1_000, s.at[1] * 1_000, z * 1_000);
        let target = Target::new(ground, to);
        let got = bind(&mut t, 1, ground, from, target);
        println!(
            "#5609 Eden water from ({x}, {z}) mm: {}",
            shown(to, got.clone())
        );
        let p = got.expect("a place");
        let near = nearest_ground(&t, target, |_| true);
        let gain = flat(p, to) - flat(near, to);
        let more = measured(&mut t, from, near) - measured(&mut t, from, p);
        println!(
            "#5609 Eden water: the nearest ground {} mm nearer, for {} mm more walk",
            gain / 1_000,
            more / 1_000
        );
        if gain > 100_000 {
            assert!(more > 3 * gain, "stays only while round is over 3 to 1");
            stayed += 1;
        }
    }
    assert_eq!(stayed, 1, "the body from the east stays on its own side");
}

/// #5609: the 3-to-1 rate at two ponds. At the 8 m pond (x 10 m to 18 m, z -18 m to -10 m), a point in the water
/// 0.2 m inside its north bank and 3 m inside its west bank, asked from the west: the north bank's ground is 3.3 m
/// nearer for 4.4 m more walk, under 3 m for each metre nearer, so the body goes round the pond's corner to the nearest
/// ground there. At the long pond (x 3 m to 7 m, z -6 m to -5 m), a point 0.2 m inside its north bank, asked from 2 m
/// south of it: the north bank's ground is 1.2 m nearer for 4.1 m more walk, over 3 m for each metre nearer, so the
/// body stops on its own bank.
#[test]
fn a_body_goes_round_a_pond_only_while_it_costs_under_three_metres_a_metre_nearer() {
    type Bank = fn(&Vec3) -> bool;
    // The town, the point and the start (mm), the bank past the pond and its own bank, and whether it goes round.
    let ponds: [(Town, _, _, Bank, Bank, bool); 2] = [
        (
            town_with_pond().0,
            (13_000, -10_200),
            (8_000, -13_000),
            |q| q.z >= -10_000_000,
            |q| q.x <= 10_000_000,
            true,
        ),
        (
            town_with_a_long_pond(0).0,
            (5_000, -5_200),
            (5_000, -8_000),
            |q| q.z >= -5_000_000,
            |q| q.z <= -6_000_000,
            false,
        ),
    ];
    for (mut t, (tx, tz), (fx, fz), past, own_side, round) in ponds {
        let (to, from, ground) = (at_mm(tx, tz), at_mm(fx, fz), t.ground);
        let target = Target::new(ground, to);
        let got = bind(&mut t, 1, ground, from, target);
        println!("#5609 pond: {}", shown(to, got.clone()));
        let p = got.expect("a place");
        let far = nearest_ground(&t, target, past);
        let own = nearest_ground(&t, target, own_side);
        let gain = flat(own, to) - flat(far, to);
        let more = measured(&mut t, from, far) - measured(&mut t, from, own);
        println!(
            "#5609 pond: past the pond {} mm nearer than its own side, for {} mm more walk; given {} mm off",
            gain / 1_000,
            more / 1_000,
            flat(p, to) / 1_000
        );
        let (bank, ends) = if round { (far, "far") } else { (own, "own") };
        assert!(more != 3 * gain, "not on the line");
        assert_eq!(more < 3 * gain, round, "goes round only under 3 to 1");
        assert!(
            flat(p, to) <= flat(bank, to) + 100_000,
            "given the nearest ground on its {ends} side: {} mm off, that ground {} mm",
            flat(p, to) / 1_000,
            flat(bank, to) / 1_000
        );
        assert_eq!(past(&p), round, "ends on its {ends} side");
    }
}
