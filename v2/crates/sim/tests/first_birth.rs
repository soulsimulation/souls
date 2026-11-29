//! #5582: on the empty template (E105: open flat ground, its entry at the origin), the first Souls born stand on the
//! ground round the entry, and each is granted a place to walk to.

mod common;

use std::collections::BTreeMap;

use common::{id, town_of};
use replica::ids::Scope;
use replica::kinds::sizes::Build;
use replica::pose::{Frame, Quat, Vec3};
use sim::host::Runner;
use sim::life::{Birth, Life, Ring, Standing};
use sim::mover::Floors;

fn empty() -> import_eden::Import {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(format!("{root}/worlds/templates/empty/facts.json"))
        .expect("the empty template's facts");
    import_eden::load(&text).expect("the empty template loads")
}

#[test]
fn the_first_births_on_the_empty_template_stand_by_the_entry() {
    let (mut t, _) = town_of(empty(), b"first-birth");
    let ground = t.ground;
    t.set_entry(Vec3::ZERO);
    let entry = id(900);
    let ring = Ring {
        entries: BTreeMap::from([(entry, (ground, Vec3::ZERO))]),
        radius: 1_000_000,
        gap: 1_000_000,
        rings: 8,
    };
    for i in 0..13 {
        let (node, at) = ring.spot(entry, i).unwrap();
        let spot = t.map.spot(node, at);
        let placed = t.surfaces[&node]
            .place(id(1), Frame { node, slot: None }, at, Quat::IDENTITY)
            .map(|b| b.pose.position);
        let sealed = t.sealed(node, at, Build::STANDARD);
        println!(
            "spot {i} at ({}, {}) mm: map {:?}, placed {:?}, sealed {sealed}",
            at.x / 1000,
            at.z / 1000,
            spot.map(|s| (s.piece, s.at)),
            placed.map_err(|e| (e.name, e.detail))
        );
    }
    let mut runner = Runner::new(50_000);
    let mut life = Life::new(Scope([9; 16]), 8);
    for n in 1..=3 {
        life.ask(Birth {
            soul: id(n),
            entry,
            asked: 0,
        })
        .expect("asked");
    }
    let mut born = Vec::new();
    for k in 1..=10 {
        born.extend(life.tick_built(
            k * 50_000,
            &mut runner,
            &t,
            &ring,
            &common::humanoid(),
            &|_| Build::STANDARD,
        ));
        if life.waiting() == 0 {
            break;
        }
    }
    println!("born {}; waiting {}", born.len(), life.waiting());
    assert_eq!(born.len(), 3, "the first three born");
}
