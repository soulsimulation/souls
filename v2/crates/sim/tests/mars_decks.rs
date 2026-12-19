//! The Mars campus's raised decks (#5906): the west racks' plywood deck, 418 mm over the rack's base. Placed as the
//! campus has it, the rack stands 248 mm into the terrain, so its deck tops out 170 mm above the ground: ground cover,
//! walked as the open ground, and a Soul on it stands on its top, not inside it on the terrain. The same rack raised
//! so its deck is 400 mm over the ground is a floor of its own, more than a step up: a Soul steps up onto it at its
//! entrance, walks along it on its top and steps off again. Needs the Mars campus's exported facts (from the
//! repository root):
//! `node v2/tools/import-eden/export/export.ts --template worlds/templates/mars-two.json --map content/worlds/mars/map.json --out .local/import-eden/mars-two.facts.json`,
//! then `cargo test -p sim --release --test mars_decks -- --ignored --nocapture`.

mod common;

use common::{arrived, id, stand, walk};
use import_eden::{F_DEF, FLOOR, Import};
use replica::encode::Value;
use replica::ids::Id;
use replica::pose::Vec3;
use replica::tree::Place;
use replica::world_model::plain;
use sim::host::Runner;
use sim::routes::{ALL, Map};
use sim::walk::node_of;
use sim::walk::town::Town;
use std::collections::BTreeMap;

const SPEED: i64 = 1_400_000; // µm a second
const TICK: i64 = 50_000; // µs
/// The rack as the campus places it, and raised 230 mm (its deck 400 mm over the flat terrain there).
const PLACED: &str = "[-68643,-248,-126782,278010]";
const RAISED: &str = "[-68643,-18,-126782,278010]";
/// The deck's top over the rack's base, mm.
const DECK: i64 = 418;

fn mars(raised: bool) -> Import {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/mars-two.facts.json"
    );
    let mut text = std::fs::read_to_string(path).expect("export the Mars campus's facts first");
    assert_eq!(
        text.matches(PLACED).count(),
        2,
        "the west racks' pose and world"
    );
    if raised {
        text = text.replace(PLACED, RAISED);
    }
    import_eden::load(&text).expect("the Mars campus loads")
}

/// The west racks and their floors.
fn rack(im: &Import) -> (Id, Vec<Id>) {
    let t = &im.tree;
    let thing = im
        .nodes
        .values()
        .copied()
        .find(|&n| {
            t.handle(n).and_then(|h| t.node(h)).is_some_and(|n| {
                matches!(n.fields().get(&F_DEF), Some(Value::Bytes(d)) if d.starts_with(b"core-mars-west-racks@"))
            })
        })
        .expect("the west racks");
    let floors = t
        .children(t.handle(thing).unwrap())
        .unwrap()
        .iter()
        .filter_map(|&c| t.node(c))
        .filter(|n| plain(n.kind().as_str()) == FLOOR)
        .map(|n| n.id())
        .collect();
    (thing, floors)
}

/// Runs the body's walk to its end, asserting it arrives; the body where it stopped, and the lowest and highest its
/// feet were on the way, µm in its frame.
fn run(c: &mut Runner, t: &mut Town, who: Id) -> (sim::mover::Body, i64, i64) {
    let (mut lo, mut hi) = (i64::MAX, i64::MIN);
    for _ in 0..12_000 {
        if c.runs.is_empty() {
            break;
        }
        c.tick(t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        let y = c.controller.body(who).unwrap().pose.position.y;
        (lo, hi) = (lo.min(y), hi.max(y));
    }
    assert!(arrived(c, who).is_some(), "the walk arrives");
    (*c.controller.body(who).unwrap(), lo, hi)
}

fn um(p: [i64; 3]) -> Vec3 {
    Vec3::new(p[0] * 1000, p[1] * 1000, p[2] * 1000)
}

/// A point in the rack's frame (mm, x and z) on the open ground's plan (µm, y 0).
fn on_plan(place: &Place, x: i64, z: i64) -> Vec3 {
    let p = place
        .orientation
        .rotate(Vec3::new(x * 1000, 0, z * 1000))
        .unwrap()
        .plus(place.position)
        .unwrap();
    Vec3::new(p.x, 0, p.z)
}

/// The town, the map's town part, the open ground, the rack's place and floors, and a start on the open ground 4 m
/// off the deck's south side.
struct Campus {
    im: Import,
    map: Map,
    town: u32,
    ground: Id,
    place: Place,
    floors: Vec<Id>,
    start: [i64; 3],
}

fn campus(raised: bool) -> Campus {
    let im = mars(raised);
    let ground = im.nodes["ground"];
    let (thing, floors) = rack(&im);
    let place = {
        let t = &im.tree;
        t.node(t.handle(thing).unwrap()).unwrap().place().unwrap()
    };
    let map = Map::build(&im.tree, ground, &|_| 0).expect("the map");
    let parts = map.parts(ALL);
    let (pieces, ..) = map.counts();
    let mut size: BTreeMap<u32, usize> = BTreeMap::new();
    for q in 0..pieces as u32 {
        if map.patch_of(q).node == ground {
            *size.entry(parts[q as usize]).or_default() += 1;
        }
    }
    let town = *size.iter().max_by_key(|(_, n)| **n).unwrap().0;
    let s = on_plan(&place, 5_000, -7_000);
    let start = (0..pieces as u32)
        .filter(|&q| map.patch_of(q).node == ground && parts[q as usize] == town)
        .flat_map(|q| map.standing(q))
        .min_by_key(|p| (p[0] - s.x / 1000).pow(2) + (p[2] - s.z / 1000).pow(2))
        .unwrap();
    Campus {
        im,
        map,
        town,
        ground,
        place,
        floors,
        start,
    }
}

#[test]
#[ignore = "needs the Mars campus's exported facts file"]
fn on_the_placed_west_racks_a_soul_stands_on_the_decks_top() {
    let Campus {
        im,
        map,
        ground,
        place,
        floors,
        start,
        ..
    } = campus(false);
    let (pieces, ..) = map.counts();
    let own = (0..pieces as u32)
        .filter(|&q| floors.contains(&map.patch_of(q).node))
        .count();
    assert_eq!(own, 0, "the deck, 170 mm over the ground, is ground cover");
    let top = place.position.y + DECK * 1000;
    println!("the deck's top {} mm over the plan", top / 1000);
    let (mut t, _) = common::town_of(im, b"souls/mars-decks-test/1");
    let me = stand(&t, id(1), ground, um(start));
    let mut c = Runner::new(TICK);
    let set_out = me.pose.position.y;
    // Onto the deck (the open ground over it), across it, and off it.
    let (a, b) = (on_plan(&place, 8_500, 4_000), on_plan(&place, 9_000, 0));
    println!(
        "on the deck at x={} z={} mm and x={} z={} mm; off it at x={} z={} mm (the open ground's frame)",
        a.x / 1000,
        a.z / 1000,
        b.x / 1000,
        b.z / 1000,
        start[0],
        start[2]
    );
    walk(&mut c, &mut t, me, SPEED, ground, a)
        .unwrap_or_else(|e| panic!("{}: {}", e.name, e.detail));
    let (on, ..) = run(&mut c, &mut t, id(1));
    println!(
        "on the deck: y {} mm (set out at {} mm)",
        on.pose.position.y / 1000,
        set_out / 1000
    );
    assert_eq!(node_of(&on), ground, "ground cover is the open ground");
    assert_eq!(on.pose.position.y, top, "the Soul stands on the deck's top");
    walk(&mut c, &mut t, on, SPEED, ground, b)
        .unwrap_or_else(|e| panic!("{}: {}", e.name, e.detail));
    let (on, ..) = run(&mut c, &mut t, id(1));
    assert_eq!(on.pose.position.y, top, "still on the deck's top across it");
    walk(&mut c, &mut t, on, SPEED, ground, um(start))
        .unwrap_or_else(|e| panic!("{}: {}", e.name, e.detail));
    let (off, ..) = run(&mut c, &mut t, id(1));
    assert_eq!(
        off.pose.position.y, set_out,
        "off the deck, on the terrain again"
    );
}

#[test]
#[ignore = "needs the Mars campus's exported facts file"]
fn on_the_raised_west_racks_a_soul_steps_up_walks_the_top_and_steps_off() {
    let Campus {
        im,
        map,
        town,
        ground,
        floors,
        start,
        ..
    } = campus(true);
    let parts = map.parts(ALL);
    let (pieces, ..) = map.counts();
    let reached: Vec<u32> = (0..pieces as u32)
        .filter(|&q| floors.contains(&map.patch_of(q).node) && parts[q as usize] == town)
        .collect();
    assert!(
        !reached.is_empty(),
        "the deck, 400 mm up, is reached from the town"
    );
    let near = |x: i64, z: i64| {
        reached
            .iter()
            .flat_map(|&q| {
                let n = map.patch_of(q).node;
                map.standing(q).into_iter().map(move |p| (n, p))
            })
            .filter(|(_, p)| p[1] == DECK)
            .min_by_key(|(_, p)| (p[0] - x).pow(2) + (p[2] - z).pow(2))
            .expect("a standing point on the deck's top")
    };
    let (a, b) = (near(8_500, 4_000), near(9_000, 0));
    let (mut t, _) = common::town_of(im, b"souls/mars-decks-test/2");
    let me = stand(&t, id(1), ground, um(start));
    let mut c = Runner::new(TICK);
    walk(&mut c, &mut t, me, SPEED, a.0, um(a.1))
        .unwrap_or_else(|e| panic!("no way onto the deck: {}: {}", e.name, e.detail));
    let (on, ..) = run(&mut c, &mut t, id(1));
    println!(
        "on the deck: node {:?}, y {} mm",
        node_of(&on),
        on.pose.position.y / 1000
    );
    assert_eq!(node_of(&on), a.0, "the Soul stands on the deck's floor");
    assert_eq!(on.pose.position.y, DECK * 1000, "on the deck's top");
    walk(&mut c, &mut t, on, SPEED, b.0, um(b.1))
        .unwrap_or_else(|e| panic!("no way along the deck: {}: {}", e.name, e.detail));
    let (on, lo, hi) = run(&mut c, &mut t, id(1));
    assert_eq!(
        (lo, hi),
        (DECK * 1000, DECK * 1000),
        "along the deck on its top all the way"
    );
    assert_eq!(node_of(&on), b.0);
    walk(&mut c, &mut t, on, SPEED, ground, um(start))
        .unwrap_or_else(|e| panic!("no way off the deck: {}: {}", e.name, e.detail));
    let (off, ..) = run(&mut c, &mut t, id(1));
    assert_eq!(node_of(&off), ground, "back on the open ground");
}

/// #8412's trace of a rack crossing both ways: the raised west racks' deck entered from the open ground and left
/// again, every tick's body read against the racks' own solids in the open ground's frame (`sim::links::swept`).
/// Prints what the walk met; holds only that the centre never passes through a solid.
#[test]
#[ignore = "needs the Mars campus's exported facts file"]
fn onto_the_raised_west_racks_and_back_a_bodys_centre_passes_through_no_solid_of_theirs() {
    use common::trace::Tally;
    use sim::ground::scene::{solids_under, xform_to};
    let Campus {
        im,
        map,
        town,
        ground,
        floors,
        start,
        ..
    } = campus(true);
    let (thing, _) = rack(&im);
    let (gh, rh) = (
        im.tree.handle(ground).unwrap(),
        im.tree.handle(thing).unwrap(),
    );
    let solids = solids_under(&im.tree, rh, gh).expect("the racks' solids");
    let names = vec!["the racks".to_string(); solids.len()];
    let parts = map.parts(ALL);
    let (pieces, ..) = map.counts();
    let (deck, at) = (0..pieces as u32)
        .filter(|&q| floors.contains(&map.patch_of(q).node) && parts[q as usize] == town)
        .flat_map(|q| {
            let n = map.patch_of(q).node;
            map.standing(q).into_iter().map(move |p| (n, p))
        })
        .filter(|(_, p)| p[1] == DECK)
        .min_by_key(|(_, p)| (p[0] - 8_500).pow(2) + (p[2] - 4_000).pow(2))
        .expect("a standing point on the deck's top");
    // Read with the room check (#8412), whatever worlds are read with: the deck's approach keeps a body's room.
    let (mut t, _) = common::town_reading(im, b"souls/mars-decks-test/3", true);
    let mut on = stand(&t, id(1), ground, um(start));
    let mut c = Runner::new(TICK);
    println!("the racks: {} solids", solids.len());
    for (what, node, goal) in [
        ("onto the deck", deck, um(at)),
        ("back off it", ground, um(start)),
    ] {
        let legs = walk(&mut c, &mut t, on, SPEED, node, goal)
            .unwrap_or_else(|e| panic!("{what}: {}: {}", e.name, e.detail));
        let mut tally = Tally::default();
        // The solids within 2 m of the body on the way: the walk passes among them, not far from them all.
        let mut by = std::collections::BTreeSet::new();
        for _ in 0..12_000 {
            if c.runs.is_empty() {
                break;
            }
            c.tick(&mut t)
                .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
            let b = c.controller.body(id(1)).unwrap();
            let x = xform_to(&t.tree, t.tree.handle(b.pose.frame.node).unwrap(), gh).unwrap();
            let p = x.point(b.pose.position).unwrap();
            tally.add(&solids, p);
            by.extend(
                sim::links::swept::met(&[p], &solids, 2_000_000)
                    .iter()
                    .map(|m| m.solid),
            );
        }
        println!(
            "{what}: {} of the racks' solids within 2 m of the body on the way",
            by.len()
        );
        assert!(arrived(&c, id(1)).is_some(), "{what}: arrives");
        on = *c.controller.body(id(1)).unwrap();
        println!(
            "{what}: {} crossings, {} ticks, ends on {} at y {} mm; centre inside a solid on {} ticks",
            legs.iter().filter(|l| l.link.is_some()).count(),
            tally.samples,
            if node_of(&on) == ground {
                "the open ground"
            } else {
                "the deck"
            },
            on.pose.position.y / 1000,
            tally.centre()
        );
        tally.print(&names, &solids, "ticks");
        assert_eq!(
            tally.centre(),
            0,
            "{what}: the centre passes through no solid"
        );
    }
}
