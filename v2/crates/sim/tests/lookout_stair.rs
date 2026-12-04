//! The Mars camp's lookout (#5952): a deck 2 m up with rails round it (`core/deck@1`) and beside it a stair of its own
//! (`mars-lookout-stair@1`, a `stairs/1` flight from its own +z, the foot, up to -z, whose landing is too small to
//! stand on). The camp turns it so its foot faces east and its top lands on the deck's east edge, and the map joins the
//! flight to the deck's floor ([`floor_joins`]). Turned the other way (as the template had it), its top hung in the air
//! east of the stair and nothing joined it, so a walk to the deck ended on the ground. Needs the camp's exported facts
//! (from the repository root):
//! `node v2/tools/import-eden/export/export.ts --template worlds/templates/mars-camp.json --out .local/import-eden/mars-camp.facts.json`,
//! then `cargo test -p sim --test lookout_stair -- --ignored`.

use import_eden::F_DEF;
use replica::encode::Value;
use replica::ids::Id;
use replica::tree::Tree;
use sim::links::{Doors, Kind, floor_joins};
use sim::walk::town::Town;

/// Those of `ids` whose def starts `def`.
fn things(tree: &Tree, ids: impl Iterator<Item = Id>, def: &[u8]) -> Vec<Id> {
    ids.filter(|&n| {
        tree.handle(n).and_then(|h| tree.node(h)).is_some_and(
            |n| matches!(n.fields().get(&F_DEF), Some(Value::Bytes(d)) if d.starts_with(def)),
        )
    })
    .collect()
}

#[test]
#[ignore = "needs the Mars camp's exported facts file"]
fn the_lookout_stair_lands_on_the_deck() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/mars-camp.facts.json"
    );
    let text = std::fs::read_to_string(path).expect("export the Mars camp's facts first");
    let im = import_eden::load(&text).expect("the camp loads");
    let (root, ground) = (im.nodes["world"], im.nodes["ground"]);
    let stair = things(&im.tree, im.nodes.values().copied(), b"mars-lookout-stair@");
    assert_eq!(stair.len(), 1, "one lookout stair");
    let header = import_eden::header(root, &im.rules).unwrap();
    let next = im.tree.to_state().next;
    let town = Town::new(im.tree, ground, Doors::new(header, im.rules, next)).unwrap();
    let decks = things(
        &town.tree,
        town.buildings.iter().map(|b| b.thing),
        b"core-deck@",
    );
    let floors: Vec<Id> = town
        .buildings
        .iter()
        .filter(|b| decks.contains(&b.thing))
        .flat_map(|b| b.floors.keys().copied())
        .collect();
    let bs: Vec<_> = town.buildings.iter().collect();
    let joins = floor_joins(&bs);
    let up = joins
        .iter()
        .find(|(i, l)| bs[*i].thing == stair[0] && l.kind == Kind::Stairs)
        .map(|(_, l)| l)
        .expect("the stair's flight lands on another thing's floor");
    assert!(floors.contains(&up.nodes[1]), "on a deck's floor: {up:?}");
    let [Some(_), Some(top)] = up.ends else {
        panic!("both ends: {up:?}")
    };
    assert_eq!(up.blocked, None, "{up:?}");
    assert_eq!(top.middle().y, 2_000_000, "the deck's top, 2 m up");
}
