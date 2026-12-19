//! Chiba on the Mars campus (`mars-fidelity-chiba@1`, 0.133). Its ground storey stands 374 mm up, more than a step,
//! and today's page stepped onto it from the terrain anywhere along its edge; the importer gives it an entrance tread
//! of two risers along each open edge. Its four ground areas lie between partitions over a 300 mm seam the mesh floors
//! left, which the importer closes, so the partitions' doorways join them. Its upper storey is a deck of floor pieces
//! 150 mm apart, joined by short flights within the storey. Every piece of Chiba a body has room on is reached from
//! the town, and a Soul on the open ground outside walks in, to both ground areas that were cut off, then up to the
//! upper storey and across it to its far end. The stair up the middle of the hall's tiers keeps a whole body's room
//! with the hall furnished (#8413). Needs the Mars campus's exported facts (from the repository root):
//! `node v2/tools/import-eden/export/export.ts --template worlds/templates/mars-two.json --map content/worlds/mars/map.json --out .local/import-eden/mars-two.facts.json`,
//! then `cargo test -p sim --release --test chiba -- --ignored --nocapture`.

mod common;

use common::{arrived, dist, id, stand, walk};
use import_eden::{F_DEF, F_LEVEL, FLOOR, Import};
use replica::encode::Value;
use replica::ids::Id;
use replica::kinds::sizes::{Build, Size};
use replica::pose::{Frame, Quat, Vec3};
use replica::world_model::plain;
use sim::ground::scene::{Solid, solids_under, within, xform_to};
use sim::ground::{BODY_HIGH, BODY_LOW, MARGIN};
use sim::host::Runner;
use sim::links::{Building, Kind, Link};
use sim::mover::Body;
use sim::routes::{ALL, Map};
use sim::walk::{World, node_of};
use sim::walk::town::Town;
use std::collections::{BTreeMap, BTreeSet};

const SPEED: i64 = 1_400_000; // µm a second
const TICK: i64 = 50_000; // µs

fn mars() -> Import {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/mars-two.facts.json"
    );
    let text = std::fs::read_to_string(path).expect("export the Mars campus's facts first");
    import_eden::load(&text).expect("the Mars campus loads")
}

/// Chiba, and its floors by level.
fn chiba(im: &Import) -> (Id, BTreeMap<i64, Id>) {
    let t = &im.tree;
    let thing = im
        .nodes
        .values()
        .copied()
        .find(|&n| {
            t.handle(n).and_then(|h| t.node(h)).is_some_and(|n| {
                matches!(n.fields().get(&F_DEF), Some(Value::Bytes(d)) if d.starts_with(b"mars-fidelity-chiba@"))
            })
        })
        .expect("Chiba");
    let mut floors = BTreeMap::new();
    for &c in t.children(t.handle(thing).unwrap()).unwrap() {
        let n = t.node(c).unwrap();
        if plain(n.kind().as_str()) == FLOOR
            && let Some(Value::Uint(l)) = n.fields().get(&F_LEVEL)
        {
            floors.insert(*l as i64, n.id());
        }
    }
    (thing, floors)
}

/// A piece smaller than this, mm², is a slip between solids, no room to stand in (a quarter square metre).
const SLIP_MM2: i64 = 250_000;
/// On the ground storey, a piece smaller than this, mm², is a nook its furniture makes (1 m²): the two sofas and the
/// bleachers' side leave one of 0.5 m² in the south hall, as they did before the storey had an entrance.
const NOOK_MM2: i64 = 1_000_000;

/// A piece's area on the ground plane, mm².
fn area_mm2(p: &sim::ground::Piece) -> i64 {
    p.triangles
        .iter()
        .map(|t| {
            let v = |k: usize| p.vertices[t[k] as usize];
            let (a, b, c) = (v(0), v(1), v(2));
            let cross = i64::from(b[0] - a[0]) * i64::from(c[2] - a[2])
                - i64::from(c[0] - a[0]) * i64::from(b[2] - a[2]);
            cross.abs() / 2
        })
        .sum()
}

fn kind_of(t: &Town, link: Id) -> sim::links::Kind {
    t.buildings
        .iter()
        .find_map(|b| b.link(link).map(|l| l.kind))
        .expect("a link")
}

/// The standing point of `node` (in its frame, mm) nearest `[x, z]`, among the pieces `keep` keeps.
fn nearest(map: &Map, node: Id, keep: &dyn Fn(u32) -> bool, x: i64, z: i64) -> [i64; 3] {
    let (pieces, ..) = map.counts();
    (0..pieces as u32)
        .filter(|&q| map.patch_of(q).node == node && keep(q))
        .flat_map(|q| map.standing(q))
        .min_by_key(|p| (p[0] - x).pow(2) + (p[2] - z).pow(2))
        .expect("a standing point")
}

fn um(p: [i64; 3]) -> Vec3 {
    Vec3::new(p[0] * 1000, p[1] * 1000, p[2] * 1000)
}

/// Body `who` walks to `goal` on `node`, on the engine's runner, until it stops: the links it crossed and when it
/// arrived (ms, from the walk's start), if it did.
fn go(c: &mut Runner, t: &mut Town, who: Body, node: Id, goal: Vec3) -> (String, Option<i64>) {
    let from = c.ended.get(&who.id).map_or(0, |e| e.0);
    let legs = walk(c, t, who, SPEED, node, goal)
        .unwrap_or_else(|e| panic!("no way there: {}: {}", e.name, e.detail));
    let crossed: Vec<String> = legs
        .iter()
        .filter_map(|l| l.link)
        .map(|k| format!("{:?}", kind_of(t, k)))
        .collect();
    for _ in 0..12_000 {
        if c.runs.is_empty() {
            break;
        }
        c.tick(t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
    }
    (
        crossed.join(", "),
        arrived(c, who.id).map(|a| (a - from) / 1000),
    )
}

#[test]
#[ignore = "needs the Mars campus's exported facts file"]
fn a_soul_walks_into_chiba_from_the_town_and_across_every_storey() {
    let im = mars();
    println!(
        "seams closed {}, entrance treads {}",
        im.mesh_fills.0, im.mesh_fills.1
    );
    let ground = im.nodes["ground"];
    let (thing, floors) = chiba(&im);
    let place = {
        let t = &im.tree;
        t.node(t.handle(thing).unwrap()).unwrap().place().unwrap()
    };
    let (f0, top) = (floors[&0], floors[floors.keys().max().unwrap()]);
    let map = Map::build(&im.tree, ground, &|_| 0).expect("the map");
    let parts = map.parts(ALL);
    let (pieces, ..) = map.counts();
    // The open ground's largest part is the town.
    let mut size: BTreeMap<u32, usize> = BTreeMap::new();
    for q in 0..pieces as u32 {
        if map.patch_of(q).node == ground {
            *size.entry(parts[q as usize]).or_default() += 1;
        }
    }
    let town = *size.iter().max_by_key(|(_, n)| **n).unwrap().0;
    let mut cut = 0;
    for (level, f) in &floors {
        let mine: Vec<u32> = (0..pieces as u32)
            .filter(|&q| map.patch_of(q).node == *f)
            .collect();
        let reached = mine.iter().filter(|&&q| parts[q as usize] == town).count();
        println!(
            "Chiba floor {level}: {} pieces, {reached} reached from the town",
            mine.len()
        );
        for &q in mine.iter().filter(|&&q| parts[q as usize] != town) {
            let pts = map.standing(q);
            let lo = pts
                .iter()
                .fold([i64::MAX; 2], |m, p| [m[0].min(p[0]), m[1].min(p[2])]);
            let hi = pts
                .iter()
                .fold([i64::MIN; 2], |m, p| [m[0].max(p[0]), m[1].max(p[2])]);
            let area = area_mm2(map.piece(q));
            println!(
                "  not reached: a piece of {} cm² from {lo:?} to {hi:?} (x, z mm, Chiba)",
                area / 100
            );
            if area >= if f == &floors[&0] { NOOK_MM2 } else { SLIP_MM2 } {
                cut += 1;
            }
        }
    }
    assert_eq!(
        cut, 0,
        "every piece of Chiba a body has room on (a slip between solids aside) is reached from the town"
    );
    // The campus's other mesh floors the entrance treads reach (printed, not held): how much of each the town reaches.
    for d in [&b"core-mars-tool-camp@"[..], b"mars-fidelity-freeside@"] {
        let t = &im.tree;
        let mut of = BTreeMap::<Id, (usize, usize)>::new();
        for q in 0..pieces as u32 {
            let node = map.patch_of(q).node;
            let Some(thing) = t
                .handle(node)
                .and_then(|h| t.node(h))
                .and_then(|n| n.parent())
            else {
                continue;
            };
            let is = t.handle(thing).and_then(|h| t.node(h)).is_some_and(
                |n| matches!(n.fields().get(&F_DEF), Some(Value::Bytes(b)) if b.starts_with(d)),
            );
            if is && area_mm2(map.piece(q)) >= SLIP_MM2 {
                let e = of.entry(thing).or_default();
                e.0 += 1;
                e.1 += usize::from(parts[q as usize] == town);
            }
        }
        for (n, (all, reached)) in of.values().enumerate() {
            println!(
                "{} #{n}: {reached} of its {all} pieces with room reached from the town",
                String::from_utf8_lossy(d).trim_end_matches('@')
            );
        }
    }

    // From the open ground 4 m west of the ground storey's west edge (Chiba's frame: x = -1500).
    let w = place
        .orientation
        .rotate(Vec3::new(-5_500_000, 0, 0))
        .unwrap()
        .plus(place.position)
        .unwrap();
    let in_town = |q: u32| parts[q as usize] == town;
    let start = nearest(&map, ground, &in_town, w.x / 1000, w.z / 1000);
    // The two ground areas that were cut off (0.133 #4655): under the bleachers, and the west of the south hall.
    let under = nearest(&map, f0, &in_town, 1_500, 225);
    let south_west = nearest(&map, f0, &in_town, 2_500, -3_500);
    // The upper storey's standing point farthest from the top of the main flight, (1130, 150).
    let far = (0..pieces as u32)
        .filter(|&q| map.patch_of(q).node == top && in_town(q))
        .flat_map(|q| map.standing(q))
        .max_by_key(|p| (p[0] - 1_130).pow(2) + (p[2] - 150).pow(2))
        .expect("the upper storey");
    let (mut t, _) = common::town_of(im, b"souls/chiba-test/2");
    let me = stand(&t, id(1), ground, um(start));
    let mut c = Runner::new(TICK);
    println!(
        "from the open ground at {start:?} (mm, world), {} mm from Chiba's origin",
        dist(um(start), Vec3::new(place.position.x, 0, place.position.z)) / 1000
    );
    let mut on = me;
    for (what, node, goal) in [
        ("under the bleachers", f0, under),
        ("the west of the south hall", f0, south_west),
        ("the upper storey's far end", top, far),
    ] {
        let goal = um(goal);
        let (crossed, at) = go(&mut c, &mut t, on, node, goal);
        on = *c.controller.body(id(1)).unwrap();
        println!(
            "to {what} across [{crossed}]: arrived after {at:?} ms, {} mm from the goal",
            dist(on.pose.position, goal) / 1000,
        );
        assert!(at.is_some(), "the Soul arrives at {what}");
        assert_eq!(node_of(&on), node, "on Chiba's floor for {what}");
    }
}

/// The solids a body of `reach` (mm) with its feet at `p` (µm) overlaps, by index.
fn overlapped(solids: &[Solid], p: Vec3, reach: i64) -> Vec<usize> {
    (0..solids.len())
        .filter(|&k| {
            let s = &solids[k];
            s.y1 > p.y + BODY_LOW * 1000
                && s.y0 < p.y + BODY_HIGH * 1000
                && within(&s.ring, [p.x, p.z], reach * 1000)
        })
        .collect()
}

/// The solids a body of `reach` (mm) overlaps anywhere on `line`, sampled every 10 mm.
fn overlapped_along(solids: &[Solid], line: &[Vec3], reach: i64) -> BTreeSet<usize> {
    line.windows(2)
        .flat_map(|w| {
            let (a, b) = (w[0], w[1]);
            let n = (dist(a, b) / 10_000).max(1);
            (0..=n).map(move |k| {
                let at = |u: i64, v: i64| u + (v - u) * k / n;
                Vec3::new(at(a.x, b.x), at(a.y, b.y), at(a.z, b.z))
            })
        })
        .flat_map(|p| overlapped(solids, p, reach))
        .collect()
}

/// The flight from each level of Chiba to the next that keeps the room of a body of `size` all along its line, from
/// level 0 up, as far as they go: the first such flight of each level; and what stood in the way of every other.
fn clear_flights(t: &Town, thing: Id, floors: &BTreeMap<i64, Id>, size: Size) -> Vec<Link> {
    let level = |n: Id| floors.iter().find(|(_, f)| **f == n).map(|(l, _)| *l);
    let h = t.tree.handle(thing).unwrap();
    let solids = solids_under(&t.tree, h, h).unwrap();
    let b = Building::read_sized(&t.tree, thing, None, size.radius_mm()).expect("Chiba reads");
    let mut up = Vec::new();
    for from in 0..*floors.keys().max().unwrap() {
        let mut clear = None;
        for l in b.links.iter().filter(|l| l.kind == Kind::Stairs) {
            let [Some(a), Some(b)] = l.ends else { continue };
            if (level(a.floor), level(b.floor)) != (Some(from), Some(from + 1)) {
                continue;
            }
            let met = overlapped_along(&solids, &l.line, size.radius_mm() + MARGIN);
            if l.blocked.is_none() && met.is_empty() {
                clear = clear.or(Some(l.clone()));
            } else {
                println!(
                    "  {}: a flight {from} to {} from {:?} to {:?} (mm) is no way: {:?}, meets {:?}",
                    size.name(),
                    from + 1,
                    l.line.first().map(|p| [p.x / 1000, p.z / 1000]),
                    l.line.last().map(|p| [p.x / 1000, p.z / 1000]),
                    l.blocked,
                    met.iter()
                        .map(|&k| solids[k].ring.map(|c| c.map(|v| v / 1000)))
                        .collect::<Vec<_>>()
                );
            }
        }
        let Some(l) = clear else { break };
        up.push(l);
    }
    up
}

/// The point of `floor` nearest `at` (µm, its y the floor's) a body of `build` stands at, within 1.5 m.
fn standing(t: &Town, who: Id, floor: Id, at: Vec3, build: Build) -> Option<Body> {
    let on = t.surfaces_for(build.size).expect("prepared").get(&floor)?;
    let mut by: Vec<(i64, i64)> = (-30..=30)
        .flat_map(|i| (-30..=30).map(move |j| (i * 50_000, j * 50_000)))
        .collect();
    by.sort_by_key(|(i, j)| i * i + j * j);
    by.into_iter().find_map(|(i, j)| {
        let frame = Frame {
            node: floor,
            slot: None,
        };
        let p = Vec3::new(at.x + i, at.y, at.z + j);
        on.place_built(who, frame, p, Quat::IDENTITY, build).ok()
    })
}

/// #8413: with the hall furnished as a new world is, the stair up the middle of the tiers keeps a whole body's room.
/// For each size of body with ground on the tiers, every level has a flight to the next with nothing in the body's
/// way, and the body walks from the hall's floor to each higher tier in turn and back, overlapping no solid at any
/// tick. With the projector table across the foot of that stair, no size has a first flight.
#[test]
#[ignore = "needs the Mars campus's exported facts file"]
fn a_body_of_each_size_climbs_chibas_tiers_clear_of_everything_in_the_hall() {
    let im = mars();
    let (thing, floors) = chiba(&im);
    let top = *floors.keys().max().unwrap();
    let (mut t, _) = common::town_of(im, b"souls/chiba-test/3");
    t.prepare_classes(Size::ALL).expect("every size of body");
    let h = t.tree.handle(thing).unwrap();
    let solids = solids_under(&t.tree, h, h).unwrap();
    let tier = um(nearest(&t.map, floors[&1], &|_| true, 8_400, 225));
    let mut climbed = Vec::new();
    for (n, size) in Size::ALL.into_iter().enumerate() {
        let up = clear_flights(&t, thing, &floors, size);
        println!("{}: {} of {top} flights clear", size.name(), up.len());
        let build = Build {
            size,
            ..Build::STANDARD
        };
        let who = id(100 + n as u64);
        // The tiers are too shallow for the larger sizes to stand on, whatever stands in the hall.
        if standing(&t, who, floors[&1], tier, build).is_none() {
            println!("  {} has no ground on the first tier", size.name());
            assert!(up.is_empty(), "no flight leads where no body stands");
            continue;
        }
        assert_eq!(
            up.len() as i64,
            top,
            "{} has a clear flight a level",
            size.name()
        );
        t.set_class(who, size);
        // On the hall's floor at the foot of the first flight, then past the head of each flight.
        let mut stops = vec![(0, up[0].line[0])];
        stops.extend((1..).zip(up.iter().map(|l| *l.line.last().unwrap())));
        stops.push(stops[0]);
        let stops: Vec<(i64, Body)> = stops
            .into_iter()
            .map(|(l, p)| {
                let b = standing(&t, who, floors[&l], p, build);
                (
                    l,
                    b.unwrap_or_else(|| panic!("{} stands on level {l}", size.name())),
                )
            })
            .collect();
        let mut c = Runner::new(TICK);
        c.controller
            .add_built(common::humanoid(), stops[0].1, build)
            .expect("a body at rest");
        for (l, goal) in &stops[1..] {
            let on = *c.controller.body(who).unwrap();
            let began = c.ended.get(&who).map_or(0, |e| e.0);
            let legs = t
                .plan(&on, floors[l], goal.pose.position)
                .unwrap_or_else(|e| {
                    panic!("{} to level {l}: {}: {}", size.name(), e.name, e.detail)
                });
            let crossed: Vec<Id> = legs.iter().filter_map(|g| g.link).collect();
            c.start(who, common::route(&legs, SPEED, TICK)).unwrap();
            for _ in 0..12_000 {
                if c.runs.is_empty() {
                    break;
                }
                c.tick(&mut t)
                    .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
                let at = c.controller.body(who).unwrap().pose;
                let x = xform_to(&t.tree, t.tree.handle(at.frame.node).unwrap(), h).unwrap();
                let p = x.point(at.position).unwrap();
                assert_eq!(
                    overlapped(&solids, p, size.radius_mm()),
                    [0; 0],
                    "{} to level {l} at {p:?}",
                    size.name()
                );
            }
            let ms = arrived(&c, who).map(|a| (a - began) / 1000);
            println!(
                "  {} to level {l}: {} flights, {ms:?} ms",
                size.name(),
                crossed.len()
            );
            assert!(ms.is_some(), "{} arrives on level {l}", size.name());
            assert_eq!(node_of(c.controller.body(who).unwrap()), floors[l]);
            let way: Vec<Id> = if *l == 0 {
                up.iter().rev().map(|l| l.id).collect()
            } else {
                vec![up[*l as usize - 1].id]
            };
            assert_eq!(crossed, way, "{} by the clear flights alone", size.name());
        }
        climbed.push(size);
    }
    assert_eq!(climbed, [Size::Small, Size::Standard]);
}
