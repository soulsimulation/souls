//! #8772: where a spiral flight ends short of the next, nobody steps off the side. Eden's tower house and harbour
//! lighthouse, for each size of body their stairs take: one walks up from the ground floor to the top and one down at
//! the same time, so they meet on the stair, while a third stands on the first landing, by the open rail, where both
//! come past and it is moved aside.
//!
//! What holds a body there is the floor's own ground: a floor is cut a body's radius and `ground::MARGIN` inside its
//! outline (`sim::ground`), open rail or not, and the mover never leaves that ground; on a flight a body is carried
//! along the flight's line. Both are read here from where the bodies are, every tick.
//!
//! `cargo test -p sim --release --test spiral_landing -- --ignored --nocapture`, with Eden's exported facts file.

mod common;

use common::{humanoid, id, walk};
use import_eden::{F_DEF, F_LEVEL, FLOOR};
use replica::encode::Value;
use replica::ids::Id;
use replica::kinds::sizes::{Build, Size};
use replica::pose::{Frame, Quat, Vec3};
use replica::world_model::plain;
use sim::ground::MARGIN;
use sim::ground::scene::{Scene, Solid, solids_under, xform_to};
use sim::host::Runner;
use sim::unstick::{Ladder, Rung};
use std::collections::BTreeMap;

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
fn held(rings: &[Vec<[i64; 2]>], p: Vec3) -> Option<f64> {
    match edge(&rings[0], p) {
        (off, true) => Some(off),
        _ => (rings[1..].iter().map(|r| edge(r, p)))
            .any(|(off, inside)| inside || off < 2_000.0)
            .then_some(f64::MAX),
    }
}

#[test]
#[ignore = "needs Eden's exported facts file"]
fn i8772_nobody_steps_off_the_side_between_two_spiral_flights() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text = std::fs::read_to_string(path).expect("export Eden's facts first");
    let im = import_eden::load(&text).expect("Eden loads");
    let ids: Vec<Id> = im.nodes.values().copied().collect();
    let (mut t, _) = common::town_of(im, b"souls/spiral-landing/1");
    let sizes = [Size::Small, Size::Standard, Size::Medium];
    t.prepare_classes(sizes).unwrap();
    let mut who = 0;
    for (what, def, x, z) in [
        ("the tower", "core-tower@", 69_000, 20_000),
        ("the lighthouse", "core-lighthouse@", 96_000, 188_000),
    ] {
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
        let outlines: BTreeMap<Id, Vec<Vec<[i64; 2]>>> = (floors.values())
            .map(|&f| {
                let s = Scene::of(&t.tree, f).unwrap();
                (f, s.surfaces.into_iter().map(|s| s.ring).collect())
            })
            .collect();
        let top = *floors.last_key_value().unwrap().1;
        for size in sizes {
            // The ground each upper floor gives a body of this size, from edge to edge: whole inside the floor.
            let room = (size.radius_mm() + MARGIN) as f64 * 1000.0;
            let mut least = f64::MAX;
            for (l, f) in floors.iter().filter(|(l, _)| **l > 0) {
                let scene = Scene::of(&t.tree, *f).unwrap();
                let patch = sim::ground::cut_floor(&scene, size.radius_mm(), sim::ground::Turn::NONE)
                    .unwrap_or_else(|e| panic!("{what} floor {l}: {e}"));
                assert!(!patch.pieces.is_empty(), "{what} floor {l}: ground for {size:?}");
                for p in patch.pieces.iter().flat_map(|p| &p.vertices) {
                    let at = Vec3::new(i64::from(p[0]) * 1000, 0, i64::from(p[2]) * 1000);
                    let off = held(&outlines[f], at)
                        .unwrap_or_else(|| panic!("{what} floor {l}: {size:?} ground outside the floor"));
                    least = least.min(off);
                }
            }
            assert!(least >= room - 2_000.0, "{what}: {size:?} ground to {least} µm of the edge");
            // Where the first flight lands: the standing point by the open rail.
            let f1 = floors[&1];
            let landing = (t.buildings.iter())
                .flat_map(|b| b.links.iter().flat_map(|l| l.ends.iter().flatten()))
                .find(|e| e.floor == f1)
                .unwrap()
                .middle();
            let nearest = |t: &sim::walk::town::Town, f: Id, to: Vec3| -> Vec3 {
                (0..t.map.counts().0 as u32)
                    .filter(|&q| t.map.patch_of(q).node == f)
                    .flat_map(|q| t.map.standing(q))
                    .map(|p| Vec3::new(p[0] * 1000, p[1] * 1000, p[2] * 1000))
                    .filter(|p| t.surfaces_for(size).unwrap()[&f]
                        .place(id(1), Frame { node: f, slot: None }, *p, Quat::IDENTITY).is_ok())
                    .min_by_key(|p| common::dist(Vec3::new(p.x, 0, p.z), Vec3::new(to.x, 0, to.z)))
                    .unwrap_or_else(|| panic!("{what}: a standing point for {size:?}"))
            };
            let build = Build { size, ..Build::STANDARD };
            let (a, b, s) = (nearest(&t, floors[&0], Vec3::ZERO), nearest(&t, top, Vec3::ZERO), nearest(&t, f1, landing));
            let mut r = Runner::new(TICK);
            let mut ladder = Ladder::new();
            let mut put = |t: &mut sim::walk::town::Town, r: &mut Runner, f: Id, at: Vec3| {
                who += 1;
                let body = t.surfaces_for(size).unwrap()[&f]
                    .place_built(id(who), Frame { node: f, slot: None }, at, Quat::IDENTITY, build)
                    .unwrap_or_else(|e| panic!("{what} {size:?}: {}: {}", e.name, e.detail));
                t.set_class(body.id, size);
                r.controller.add_built(humanoid(), body, build).unwrap();
                body
            };
            let up = put(&mut t, &mut r, floors[&0], a);
            let down = put(&mut t, &mut r, top, b);
            let still = put(&mut t, &mut r, f1, s);
            for (body, f, goal) in [(up, top, b), (down, floors[&0], a)] {
                let legs = walk(&mut r, &mut t, body, SPEED, f, goal)
                    .unwrap_or_else(|e| panic!("{what} {size:?}: no way: {}: {}", e.name, e.detail));
                ladder.add(body.id, body.id, SPEED, f, goal, legs);
            }
            let (mut ticks, mut on_stair, mut moved, mut closest) = (0, 0, 0, f64::MAX);
            while !ladder.done(&r) && ticks < 12_000 {
                ladder.step(&mut r, &mut t).unwrap_or_else(|e| panic!("{}: {}", e.name, e.detail));
                ticks += 1;
                for body in [up.id, down.id, still.id] {
                    let pose = r.controller.body(body).unwrap().pose;
                    let f = pose.frame.node;
                    if r.controller.carrying(body).is_some() {
                        on_stair += 1;
                        let p = xform_to(&t.tree, t.tree.handle(f).unwrap(), h).unwrap().point(pose.position).unwrap();
                        let tread = solids.iter().any(|s| (s.y1 - p.y).abs() < 400_000 && over(&s.ring, p));
                        let floor = floors.values().any(|g| {
                            let scene = Scene::of(&t.tree, *g).unwrap();
                            let x = xform_to(&t.tree, t.tree.handle(*g).unwrap(), h).unwrap();
                            scene.surfaces.iter().any(|s| {
                                let y = x.point(Vec3::new(0, s.y, 0)).unwrap().y;
                                let ring: Vec<[i64; 2]> = s.ring.iter().map(|c| {
                                    let q = x.point(Vec3::new(c[0], s.y, c[1])).unwrap();
                                    [q.x, q.z]
                                }).collect();
                                (y - p.y).abs() < 400_000 && over(&ring, p)
                            })
                        });
                        assert!(tread || floor, "{what} {size:?}: nothing under the feet at {p:?}");
                    } else if f != floors[&0] {
                        let off = held(&outlines[&f], pose.position)
                            .unwrap_or_else(|| panic!("{what} {size:?}: off the floor at {:?}", pose.position));
                        closest = closest.min(off);
                    }
                }
                let p = r.controller.body(still.id).unwrap().pose.position;
                moved = moved.max(common::dist(p, still.pose.position));
            }
            let aside = ladder.log.iter().filter(|l| matches!(l.rung, Rung::StepAside { .. })).count();
            println!(
                "{what}, {size:?}: up and down in {} s, {on_stair} body ticks on the stair, each over a tread or a floor; the one on the landing was moved up to {} mm ({aside} steps aside); no centre nearer than {:.0} mm to a floor's edge (its ground ends {:.0} mm inside, a body is {} mm)",
                i64::from(ticks) * TICK / 1_000_000, moved / 1000, closest / 1000.0, least / 1000.0, size.radius_mm()
            );
            assert!(closest >= room - 2_000.0, "{what} {size:?}: a body part over the edge");
            for body in [up.id, down.id] {
                assert!(common::arrived(&r, body).is_some(), "{what} {size:?}: {:?}", r.ended.get(&body));
            }
        }
    }
}
