//! #5596: every building of a world is reached from its town. For each thing with floors, its floors' pieces the town
//! reaches, and each of its doorways and stairs that cannot be crossed, with why (`link-end-off-ground`: one end on
//! nothing to stand on). Needs a world's exported facts (from the repository root, e.g.
//! `node v2/tools/import-eden/export/export.ts --template worlds/templates/mars-two.json --map content/worlds/mars/map.json --out .local/import-eden/mars-two.facts.json`),
//! then `FACTS=../.local/import-eden/mars-two.facts.json cargo test -p sim --release --test building_ways -- --ignored --nocapture`
//! from `v2/` (`FACTS` relative to `v2/crates/sim`, or absolute).

use import_eden::{F_DEF, F_ORIGIN, FLOOR};
use replica::encode::Value;
use replica::ids::Id;
use replica::world_model::plain;
use sim::routes::{ALL, Map};
use std::collections::{BTreeMap, BTreeSet};

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
        Some(Value::Text(t)) => t.as_str().to_owned(),
        _ => String::new(),
    }
}

/// Each building's row: its id and def, its floors' pieces and those the town reaches, and its ways that cannot be
/// crossed (`kind: why`).
struct Row {
    origin: String,
    def: String,
    pieces: usize,
    reached: usize,
    blocked: Vec<String>,
}

fn audit(path: &str) -> Vec<Row> {
    let text_of = std::fs::read_to_string(path).expect("the facts file");
    let im = import_eden::load(&text_of).expect("the world loads");
    let t = &im.tree;
    let ground = im.nodes["ground"];
    let map = Map::build(t, ground, &|_| 0).expect("the map");
    let parts = map.parts(ALL);
    let (pieces, ..) = map.counts();
    // The town: the part of the open ground with the most pieces.
    let mut size: BTreeMap<u32, usize> = BTreeMap::new();
    for q in 0..pieces as u32 {
        if map.patch_of(q).node == ground {
            *size.entry(parts[q as usize]).or_default() += 1;
        }
    }
    let town = *size.iter().max_by_key(|(_, n)| **n).unwrap().0;
    // Each node under a building's floors, by the building.
    let mut owner: BTreeMap<Id, Id> = BTreeMap::new();
    let mut things: Vec<Id> = Vec::new();
    for &c in t.children(t.handle(ground).unwrap()).unwrap() {
        let n = t.node(c).unwrap();
        let floors: Vec<_> = t
            .children(c)
            .unwrap()
            .iter()
            .copied()
            .filter(|&f| plain(t.node(f).unwrap().kind().as_str()) == FLOOR)
            .collect();
        if floors.is_empty() {
            continue;
        }
        things.push(n.id());
        let mut stack = floors;
        while let Some(h) = stack.pop() {
            owner.insert(t.node(h).unwrap().id(), n.id());
            stack.extend(t.children(h).unwrap().iter().copied());
        }
    }
    let infos = map.links();
    let link_pieces = map.link_pieces();
    let mut rows = Vec::new();
    for th in things {
        let n = t.node(t.handle(th).unwrap()).unwrap();
        let own: Vec<u32> = (0..pieces as u32)
            .filter(|&q| owner.get(&map.patch_of(q).node) == Some(&th))
            .collect();
        let reached = own.iter().filter(|&&q| parts[q as usize] == town).count();
        let mut blocked = Vec::new();
        let mut seen = BTreeSet::new();
        for (k, l) in infos.iter().enumerate() {
            let mine = link_pieces[k]
                .iter()
                .any(|&q| owner.get(&map.patch_of(q).node) == Some(&th))
                || t.link(l.id)
                    .is_some_and(|(_, nodes, ..)| nodes.iter().any(|x| owner.get(x) == Some(&th)));
            if mine
                && seen.insert(l.id)
                && let Some(why) = l.blocked
            {
                blocked.push(format!("{:?}: {why}", l.kind));
            }
        }
        rows.push(Row {
            origin: text(n.fields().get(&F_ORIGIN)),
            def: text(n.fields().get(&F_DEF)),
            pieces: own.len(),
            reached,
            blocked,
        });
    }
    rows
}

#[test]
#[ignore = "needs a world's exported facts file (FACTS)"]
fn every_building_is_reached_from_the_town() {
    let path = std::env::var("FACTS").expect("FACTS names the facts file");
    let rows = audit(&path);
    let mut faults = Vec::new();
    for r in &rows {
        println!(
            "{} {}: floor pieces {}, reached {}, blocked {:?}",
            r.origin, r.def, r.pieces, r.reached, r.blocked
        );
        if r.pieces > 0 && r.reached == 0 {
            faults.push(format!("{} {}", r.origin, r.def));
        }
    }
    println!("{} buildings, {} not reached", rows.len(), faults.len());
    assert!(faults.is_empty(), "not reached from the town: {faults:?}");
}
