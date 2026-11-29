//! #5582: on the empty template (E105: open flat ground, its entry at the origin), the first Souls born stand on the
//! ground round the entry, and each is granted a place to walk to.

mod common;

use std::collections::BTreeMap;

use common::{id, town_of};
use replica::ids::Scope;
use replica::kinds::sizes::Build;
use replica::pose::Vec3;
use sim::host::Runner;
use sim::life::{Birth, Life, Ring};
use sim::spots::Target;

fn empty() -> import_eden::Import {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(format!("{root}/worlds/templates/empty/facts.json"))
        .expect("the empty template's facts");
    import_eden::load(&text).expect("the empty template loads")
}

/// Before: the empty template's open ground was cut only where something stood on it or a named place lay, so a
/// world with nothing on it had no ground: every birth waited `birth-off-surface`, and a body put there by hand was
/// refused every walk `spot-none-free`. Now its terrain's tiles are its ground: the first three Souls are born by the
/// entry, and each is granted a place by each of three points 6 m off.
#[test]
fn the_first_births_on_the_empty_template_stand_by_the_entry_and_walk() {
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
    let why: Vec<_> = (1..=3).filter_map(|n| life.held_back(id(n))).collect();
    assert_eq!(born.len(), 3, "the first three born; held back: {why:?}");
    let m = 1_000_000;
    let points = [
        Vec3::new(6 * m, 0, 6 * m),
        Vec3::new(-6 * m, 0, 3 * m),
        Vec3::new(0, 0, -6 * m),
    ];
    for (k, b) in born.iter().enumerate() {
        for (j, &p) in points.iter().enumerate() {
            let body = runner.controller.body(b.body).cloned().expect("the body");
            common::send(
                &mut runner,
                body,
                1_400_000,
                Target::new(ground, p),
                id(5000 + 10 * k as u64 + j as u64),
            )
            .unwrap_or_else(|e| panic!("sent: {}: {}", e.name, e.detail));
            runner.tick(&mut t).expect("a tick");
            let granted = runner.granted.get(&b.body).copied();
            let ended = runner.ended.get(&b.body).cloned();
            println!(
                "born {}: to {p:?}: granted {granted:?}, ended {ended:?}",
                k + 1
            );
            assert!(
                granted.is_some_and(|g| common::dist(g, p) <= 1_000_000),
                "born {}: a place by {p:?}: granted {granted:?}, ended {ended:?}",
                k + 1
            );
        }
    }
}
