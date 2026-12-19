//! #8772: where a spiral flight ends short of the next, nobody steps off the side. Eden's tower house and harbour
//! lighthouse, for each size of body their stairs take: one walks up from the ground floor to the top and one down at
//! the same time, so they meet on the stair, while a third stands on the first landing as near the opening between the
//! two flights as its ground lets it, where both come past.
//!
//! What holds a body there is the floor's own ground: a floor is cut a body's radius and `ground::MARGIN` inside its
//! outline (`sim::ground`), open rail or not, and the mover never leaves that ground; on a flight a body is carried
//! along the flight's line. Both are read here from where the bodies are, every tick.
//!
//! `cargo test -p sim --release --test spiral_landing -- --ignored --nocapture`, with Eden's exported facts file.

mod common;

use common::{arrived, dist, humanoid, id, walk};
use import_eden::{F_DEF, F_LEVEL, FLOOR};
use replica::encode::Value;
use replica::ids::Id;
use replica::kinds::sizes::{Build, Size};
use replica::pose::{Frame, Quat, Vec3};
use replica::world_model::plain;
use sim::ground::scene::{Scene, Solid, Surface, solids_under};
use sim::ground::{MARGIN, Turn, cut_floor};
use sim::host::Runner;
use sim::links::Kind;
use sim::unstick::{Ladder, Rung};
use sim::walk::town::Town;
use std::collections::{BTreeMap, BTreeSet};

const SPEED: i64 = 1_400_000; // µm a second
const TICK: i64 = 50_000; // µs
/// The seam between a flight's treads and the round floor inside them, and the edges of both being straight, leave the
/// centre over neither for up to 134 mm: less than any body's radius.
const SEAM: f64 = 150_000.0;

/// How far `p` lies from `ring`'s edge, µm, and whether it is inside.
fn edge(ring: &[[i64; 2]], p: Vec3) -> (f64, bool) {
    let (mut least, mut inside) = (f64::MAX, false);
    let (x, z) = (p.x as f64, p.z as f64);
    for k in 0..ring.len() {
        let [ax, az] = ring[k].map(|v| v as f64);
        let [bx, bz] = ring[(k + 1) % ring.len()].map(|v| v as f64);
        let (ex, ez) = (bx - ax, bz - az);
        let t = (((x - ax) * ex + (z - az) * ez) / (ex * ex + ez * ez)).clamp(0.0, 1.0);
        least = least.min((x - ax - t * ex).hypot(z - az - t * ez));
        if (az > z) != (bz > z) && x < (bx - ax) * (z - az) / (bz - az) + ax {
            inside = !inside;
        }
    }
    (least, inside)
}

fn over(ring: &[[i64; 2]], p: Vec3) -> bool {
    let (off, inside) = edge(ring, p);
    inside || off < SEAM
}

/// How far inside a floor's edge `p` is, µm: none off the floor. The flights arrive on the round floor, the first
/// outline; a balcony round the lighthouse's top is in halves, whose shared edges are no edge of the floor, so only being
/// on it counts.
fn held(floor: &[Surface], p: Vec3) -> Option<f64> {
    match edge(&floor[0].ring, p) {
        (off, true) => Some(off),
        _ => (floor[1..].iter().map(|s| edge(&s.ring, p)))
            .any(|(off, inside)| inside || off < 2_000.0)
            .then_some(f64::MAX),
    }
}

fn frame(node: Id) -> Frame {
    Frame { node, slot: None }
}

/// Eden's exported facts.
fn facts() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    std::fs::read_to_string(path).expect("export Eden's facts first")
}

/// `text` with the list of lists after `key` (`[[..],[..]]`), the first one past `from`, each row changed by `to`.
fn rows(text: &str, from: &str, key: &str, to: impl Fn(&mut Vec<i64>)) -> String {
    let at = text.find(from).expect(from);
    let start = at + text[at..].find(key).expect(key) + key.len();
    let end = start + text[start..].find("]]").expect("a list's end") + 2;
    let changed: Vec<String> = text[start..end]
        .trim_matches(|c| c == '[' || c == ']')
        .split("],[")
        .map(|row| {
            let mut v: Vec<i64> = row.split(',').map(|n| n.parse().unwrap()).collect();
            to(&mut v);
            let v: Vec<String> = v.iter().map(i64::to_string).collect();
            format!("[{}]", v.join(","))
        })
        .collect();
    format!("{}[{}]{}", &text[..start], changed.join(","), &text[end..])
}

const TOWER: (&str, &str, i64, i64) = ("the tower", "core-tower@", 69_000, 20_000);
const LIGHTHOUSE: (&str, &str, i64, i64) = ("the lighthouse", "core-lighthouse@", 96_000, 188_000);

/// Walks every one of `places` with every one of `sizes` in the world `text` tells of, and returns what goes wrong,
/// each once. A floor is where `drawn` draws it: the same facts, unless the world's walking floor is made wrong.
fn faults(
    text: &str,
    drawn: &str,
    places: &[(&str, &str, i64, i64)],
    sizes: &[Size],
) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let drawn = import_eden::load(drawn).expect("Eden loads");
    let im = import_eden::load(text).expect("Eden loads");
    let ids: Vec<Id> = im.nodes.values().copied().collect();
    let (mut t, _) = common::town_of(im, b"souls/spiral-landing/1");
    t.prepare_classes(sizes.iter().copied()).unwrap();
    let mut who = 0;
    for &(what, def, x, z) in places {
        let h = (ids.iter())
            .filter_map(|&n| t.tree.handle(n))
            .find(|&h| {
                t.tree.node(h).is_some_and(|n| {
                    matches!(n.fields().get(&F_DEF), Some(Value::Bytes(d)) if d.starts_with(def.as_bytes()))
                        && n.place().is_some_and(|p| {
                            (p.position.x / 1000 - x).abs() < 50 && (p.position.z / 1000 - z).abs() < 50
                        })
                })
            })
            .unwrap_or_else(|| panic!("{what}"));
        let mut floors: BTreeMap<u64, Id> = BTreeMap::new();
        for &c in t.tree.children(h).unwrap() {
            let n = t.tree.node(c).unwrap();
            if let Some(Value::Uint(l)) = n.fields().get(&F_LEVEL)
                && plain(n.kind().as_str()) == FLOOR
            {
                floors.insert(*l, n.id());
            }
        }
        let solids: Vec<Solid> = solids_under(&t.tree, h, h).unwrap();
        // Each floor's outlines as drawn, in the building's frame, which is the floor's own (`Scene::of`).
        let outlines: BTreeMap<Id, Vec<Surface>> = (floors.values())
            .map(|&f| (f, Scene::of(&drawn.tree, f).unwrap().surfaces))
            .collect();
        let top = *floors.last_key_value().unwrap().1;
        let (f0, f1) = (floors[&0], floors[&1]);
        // The opening over the stair at the first landing: midway between where the flight up from the ground floor
        // last stands on its treads and where the next flight first does.
        let building = t
            .buildings
            .iter()
            .find(|b| b.floors.contains_key(&f1))
            .unwrap();
        let flights = |up: bool| {
            (building.links.iter())
                .filter(|l| l.kind == Kind::Stairs && l.line.len() > 2)
                .find(|l| l.ends[usize::from(up)].is_some_and(|e| e.floor == f1))
                .unwrap_or_else(|| panic!("{what}: a flight at the first landing"))
        };
        let (a, b) = (&flights(true).line, &flights(false).line);
        let (a, b) = (a[a.len() - 2], b[1]);
        let opening = Vec3::new((a.x + b.x) / 2, 0, (a.z + b.z) / 2);
        for &size in sizes {
            let room = (size.radius_mm() + MARGIN) as f64 * 1000.0;
            // The ground each upper floor gives a body of this size, from edge to edge: whole inside the floor.
            let mut least = f64::MAX;
            for (l, f) in floors.iter().filter(|(l, _)| **l > 0) {
                let scene = Scene::of(&t.tree, *f).unwrap();
                let patch = cut_floor(&scene, size.radius_mm(), Turn::NONE)
                    .unwrap_or_else(|e| panic!("{what} floor {l}: {e}"));
                assert!(
                    !patch.pieces.is_empty(),
                    "{what} floor {l}: ground for {size:?}"
                );
                for p in patch.pieces.iter().flat_map(|p| &p.vertices) {
                    let at = Vec3::new(i64::from(p[0]) * 1000, 0, i64::from(p[2]) * 1000);
                    match held(&outlines[f], at) {
                        Some(off) => least = least.min(off),
                        None => {
                            out.insert(format!("{what}, {size:?}: ground off floor {l}"));
                        }
                    }
                }
            }
            if least < room - 2_000.0 {
                out.insert(format!(
                    "{what}, {size:?}: ground nearer a floor's edge than the body's room"
                ));
            }
            // The place nearest `to` on the floor's ground for `size`, on a 25 mm lattice.
            let nearest = |t: &Town, size: Size, f: Id, to: Vec3| -> Vec3 {
                let ground = &t.surfaces_for(size).unwrap()[&f];
                (-100..=100i64)
                    .flat_map(|i| {
                        (-100..=100i64).map(move |j| Vec3::new(i * 25_000, 0, j * 25_000))
                    })
                    .filter(|p| ground.place(id(1), frame(f), *p, Quat::IDENTITY).is_ok())
                    .min_by_key(|p| dist(*p, to))
                    .unwrap_or_else(|| panic!("{what}: a standing point for {size:?}"))
            };
            let mut r = Runner::new(TICK);
            let mut ladder = Ladder::new();
            let mut put = |t: &mut Town, size: Size, f: Id, at: Vec3| {
                who += 1;
                let build = Build {
                    size,
                    ..Build::STANDARD
                };
                let body = t.surfaces_for(size).unwrap()[&f]
                    .place_built(id(who), frame(f), at, Quat::IDENTITY, build)
                    .unwrap_or_else(|e| panic!("{what} {size:?}: {}: {}", e.name, e.detail));
                t.set_class(body.id, size);
                (body, build)
            };
            // A body too wide for the flights is refused them by name. It can still stand on the landing, where a god may
            // put it: two standard bodies then pass it.
            let (low, high) = (
                nearest(&t, size, f0, Vec3::ZERO),
                nearest(&t, size, top, Vec3::ZERO),
            );
            let (asks, _) = put(&mut t, size, f0, low);
            let walkers = match t.plan_with_metrics(&asks, top, high) {
                Ok(_) => size,
                Err(e) => {
                    assert!(
                        size > Size::Standard && e.detail.contains("link-too-narrow"),
                        "{what} {size:?}: no way: {}: {}",
                        e.name,
                        e.detail
                    );
                    println!("{what}, {size:?}: {}", e.detail);
                    Size::Standard
                }
            };
            let (low, high) = (
                nearest(&t, walkers, f0, Vec3::ZERO),
                nearest(&t, walkers, top, Vec3::ZERO),
            );
            let by_the_opening = nearest(&t, size, f1, opening);
            let [up, down, still] = [
                (walkers, f0, low),
                (walkers, top, high),
                (size, f1, by_the_opening),
            ]
            .map(|(size, f, at)| {
                let (body, build) = put(&mut t, size, f, at);
                r.controller.add_built(humanoid(), body, build).unwrap();
                body
            });
            for (body, f, goal) in [(up, top, high), (down, f0, low)] {
                let legs = walk(&mut r, &mut t, body, SPEED, f, goal).unwrap_or_else(|e| {
                    panic!("{what} {size:?}: no way: {}: {}", e.name, e.detail)
                });
                ladder.add(body.id, body.id, SPEED, f, goal, legs);
            }
            let (mut ticks, mut on_stair, mut moved, mut closest) = (0i64, 0i64, 0i64, f64::MAX);
            let mut met = i64::MAX;
            while !ladder.done(&r) && ticks < 12_000 {
                ladder
                    .step(&mut r, &mut t)
                    .unwrap_or_else(|e| panic!("{}: {}", e.name, e.detail));
                ticks += 1;
                for (body, size) in [(up.id, walkers), (down.id, walkers), (still.id, size)] {
                    let pose = r.controller.body(body).unwrap().pose;
                    let (f, p) = (pose.frame.node, pose.position);
                    if r.controller.carrying(body).is_some() {
                        on_stair += 1;
                        let tread = (solids.iter())
                            .any(|s| (s.y1 - p.y).abs() < 400_000 && over(&s.ring, p));
                        let floor = (outlines.values().flatten())
                            .any(|s| (s.y - p.y).abs() < 400_000 && over(&s.ring, p));
                        if !tread && !floor {
                            out.insert(format!(
                                "{what}, {size:?}: nothing under the feet on a flight"
                            ));
                        }
                    } else if f != f0 {
                        match held(&outlines[&f], p) {
                            Some(off) => {
                                closest =
                                    closest.min(off - (size.radius_mm() + MARGIN) as f64 * 1000.0)
                            }
                            None => {
                                out.insert(format!(
                                    "{what}, {size:?}: a body stands off the floor"
                                ));
                            }
                        }
                    }
                }
                let at = |b: Id| r.controller.body(b).unwrap().pose.position;
                moved = moved.max(dist(at(still.id), still.pose.position));
                met = met.min(dist(at(up.id), at(down.id)));
            }
            if closest < -2_000.0 {
                out.insert(format!("{what}, {size:?}: a body over the edge"));
            }
            let aside = (ladder.log.iter())
                .filter(|l| l.who == still.id && matches!(l.rung, Rung::StepAside { .. }))
                .count();
            println!(
                "{what}, {size:?}: two {walkers:?} bodies up and down in {} s, {on_stair} body ticks on the flights; they came within {} mm of each other; the {size:?} one by the opening moved up to {} mm ({aside} steps aside); off the flights every body kept its radius and clearance from a floor's edge, with {:.0} mm to spare at the least (the ground for {size:?} ends {:.0} mm inside, its radius is {} mm)",
                ticks * TICK / 1_000_000,
                met / 1000,
                moved / 1000,
                closest / 1000.0,
                least / 1000.0,
                size.radius_mm()
            );
            for body in [up.id, down.id] {
                if arrived(&r, body).is_none() {
                    out.insert(format!(
                        "{what}, {size:?}: no arrival, {:?}",
                        r.ended.get(&body)
                    ));
                }
            }
        }
    }
    out
}

#[test]
#[ignore = "needs Eden's exported facts file"]
fn i8772_nobody_steps_off_the_side_between_two_spiral_flights() {
    let text = facts();
    let out = faults(
        &text,
        &text,
        &[TOWER, LIGHTHOUSE],
        &[Size::Small, Size::Standard, Size::Medium],
    );
    assert!(out.is_empty(), "{out:#?}");
}

/// The check can fail: the same tower with the two top treads of its first flight gone has a line over nothing.
#[test]
#[ignore = "needs Eden's exported facts file"]
fn i8772_a_flight_without_its_top_treads_is_found() {
    let text = facts();
    let broken = rows(&text, "\"name\":\"eden-tower-house\"", "\"solids\":", |s| {
        // A stair's block (`2`) with its top in the 0.4 m below the first landing: no bigger than a coin.
        if s[7] == 2 && (2_501..=2_900).contains(&s[6]) {
            (s[2], s[3]) = (10, 10);
        }
    });
    let out = faults(&broken, &broken, &[TOWER], &[Size::Standard]);
    println!("{out:#?}");
    assert!(
        out.iter().any(|f| f.contains("nothing under the feet")),
        "{out:#?}"
    );
}

/// The check can fail: where the walking floor of the first landing reaches out over the opening and the floor drawn does
/// not, a body stands over the hole.
#[test]
#[ignore = "needs Eden's exported facts file"]
fn i8772_a_landing_that_reaches_over_the_opening_is_found() {
    let text = facts();
    let broken = rows(
        &text,
        "\"name\":\"eden-tower-house\"",
        "\"level\":1,\"y\":2900,\"polygon\":",
        |p| p.iter_mut().for_each(|v| *v = *v * 3 / 2),
    );
    let out = faults(&broken, &text, &[TOWER], &[Size::Standard]);
    println!("{out:#?}");
    for what in ["ground off floor 1", "a body stands off the floor"] {
        assert!(out.iter().any(|f| f.contains(what)), "{what}: {out:#?}");
    }
}
