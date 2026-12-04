//! What raised floors cost a build (#5906): the Mars campus with its west racks raised (their deck a floor of its
//! own, 400 mm over the ground), built whole, and one local edit on the open ground beside the deck rebuilt. A timing,
//! not a check: it prints the times. Needs the Mars campus's exported facts (see `mars_decks.rs`), then
//! `cargo test -p sim --release --test deck_cost -- --ignored --nocapture`.

#![allow(clippy::disallowed_methods)]

mod common;

use common::id;
use import_eden::{F_DEF, F_SOLIDS, Import};
use replica::effects::{
    Actor, Body as EffectBody, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest,
};
use replica::encode::{Value, encode};
use replica::ids::Id;
use replica::world_model::Audience;
use sim::walk::town::Town;
use std::collections::BTreeMap;
use std::time::Instant;

const PLACED: &str = "[-68643,-248,-126782,278010]";
const RAISED: &str = "[-68643,-18,-126782,278010]";
/// The box the edit gives the thing beside the deck: half lengths 0.5 m, 1 m tall.
const BOX: [u64; 9] = [0, 0, 500, 500, 0, 0, 1_000, 5, 0];

fn mars() -> Import {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/mars-two.facts.json"
    );
    let text = std::fs::read_to_string(path).expect("export the Mars campus's facts first");
    assert_eq!(
        text.matches(PLACED).count(),
        2,
        "the west racks' pose and world"
    );
    import_eden::load(&text.replace(PLACED, RAISED)).expect("the Mars campus loads")
}

fn set_solids(t: &Town, node: Id) -> Part {
    let e = Effect {
        envelope: Envelope {
            sequence: t.doors.next,
            at: 0,
            cause: Cause::Intent(id(9_000)),
            actor: Actor::Creator(id(9_001)),
            audience: Audience::Everyone,
            node,
        },
        body: EffectBody::Changes(vec![ChangeRec {
            change: Change::Set {
                node,
                field: F_SOLIDS,
                to: Value::Array(vec![Value::Array(
                    BOX.iter().map(|&v| Value::Uint(v)).collect(),
                )]),
                by: None,
            },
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

#[test]
#[ignore = "needs the Mars campus's exported facts file; a timing"]
fn the_raised_campus_whole_and_an_edit_beside_its_deck() {
    let probe = || {
        sim::ground::scene::PROBE
            .iter()
            .map(|a| a.swap(0, std::sync::atomic::Ordering::Relaxed))
            .collect::<Vec<_>>()
    };
    let mut whole = Vec::new();
    let mut town = None;
    for _ in 0..3 {
        let im = mars();
        let t0 = Instant::now();
        let (t, _) = common::town_of(im, b"souls/deck-cost/1");
        whole.push(t0.elapsed().as_millis());
        town = Some(t);
        println!("probe whole [near n ns, treads n ns, steps n ns, inner n ns, treads made]: {:?}", probe());
    }
    let t = town.unwrap();
    let tree = &t.tree;
    let place = |n: Id| {
        tree.handle(n)
            .and_then(|h| tree.node(h))
            .and_then(|n| n.place())
    };
    let rack = tree
        .handle(t.ground)
        .and_then(|h| tree.children(h))
        .unwrap()
        .iter()
        .filter_map(|&c| tree.node(c))
        .find(|n| {
            matches!(n.fields().get(&F_DEF), Some(Value::Bytes(d)) if d.starts_with(b"core-mars-west-racks@"))
        })
        .map(|n| n.id())
        .expect("the west racks on the open ground");
    let at = place(rack).unwrap().position;
    // The thing with solids on the open ground nearest the racks, the racks aside.
    let (far, node) = tree
        .children(tree.handle(t.ground).unwrap())
        .unwrap()
        .iter()
        .filter_map(|&c| tree.node(c))
        .filter(|n| n.id() != rack && n.fields().contains_key(&F_SOLIDS))
        .filter_map(|n| {
            let p = n.place()?.position;
            Some((
                ((p.x - at.x) / 1000).pow(2) + ((p.z - at.z) / 1000).pow(2),
                n.id(),
            ))
        })
        .min()
        .expect("a thing beside the racks");
    let part = set_solids(&t, node);
    let (header, versions, basis) = (t.doors.header.clone(), t.versions.clone(), t.basis());
    let mut edit = Vec::new();
    let mut cut_whole = false;
    for _ in 0..7 {
        let copy = t.tree.frozen();
        let t1 = Instant::now();
        let r =
            Town::rebuild(copy, &header, t.ground, &versions, &basis, &part).expect("the rebuild");
        edit.push(t1.elapsed().as_micros());
        cut_whole = r.whole();
    }
    println!("probe 7 edits [near n ns, treads n ns, steps n ns, inner n ns, treads made]: {:?}", probe());
    edit.sort_unstable();
    println!(
        "deck-cost: whole build ms {whole:?}; edit {} m from the racks, whole {cut_whole}, µs sorted {edit:?}, median {}",
        (far as f64).sqrt() as i64 / 1000,
        edit[edit.len() / 2]
    );
}
