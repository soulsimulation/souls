//! The Mars camp's lookout (#5952): a deck 2 m up with rails round it (`core/deck@1`) and beside it a stair of its own
//! (`mars-lookout-stair@1`, a `stairs/1` flight from its own +z, the foot, up to -z, whose landing is too small to
//! stand on). The camp turns it so its foot faces east and its top lands on the deck's east edge, and the map joins the
//! flight to the deck's floor ([`floor_joins`]). Turned the other way (as the template had it), its top hung in the air
//! east of the stair and nothing joined it, so a walk to the deck ended on the ground. Needs the camp's exported facts
//! (from the repository root):
//! `node v2/tools/import-eden/export/export.ts --template worlds/templates/mars-camp.json --out .local/import-eden/mars-camp.facts.json`,
//! then `cargo test -p sim --test lookout_stair -- --ignored`.

mod common;

use common::{arrived, id, send};
use import_eden::F_DEF;
use replica::encode::Value;
use replica::ids::Id;
use replica::pose::{Frame, Quat, Vec3};
use replica::tree::Tree;
use sim::host::Runner;
use sim::links::{Kind, floor_joins};
use sim::spots::Target;
use sim::walk::town::Town;

const M: i64 = 1_000_000;

/// The camp as a town, and its lookout stair.
fn camp() -> (Town, Id) {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/mars-camp.facts.json"
    );
    let text = std::fs::read_to_string(path).expect("export the Mars camp's facts first");
    let im = import_eden::load(&text).expect("the camp loads");
    let stair = things(&im.tree, im.nodes.values().copied(), b"mars-lookout-stair@");
    assert_eq!(stair.len(), 1, "one lookout stair");
    let (t, _) = common::town_of(im, b"souls/lookout-stair/1");
    (t, stair[0])
}

/// Those of `ids` whose def starts `def`.
fn things(tree: &Tree, ids: impl Iterator<Item = Id>, def: &[u8]) -> Vec<Id> {
    ids.filter(|&n| {
        tree.handle(n).and_then(|h| tree.node(h)).is_some_and(
            |n| matches!(n.fields().get(&F_DEF), Some(Value::Bytes(d)) if d.starts_with(def)),
        )
    })
    .collect()
}

/// The deck's floors.
fn deck_floors(t: &Town) -> Vec<Id> {
    let decks = things(&t.tree, t.buildings.iter().map(|b| b.thing), b"core-deck@");
    t.buildings
        .iter()
        .filter(|b| decks.contains(&b.thing))
        .flat_map(|b| b.floors.keys().copied())
        .collect()
}

#[test]
#[ignore = "needs the Mars camp's exported facts file"]
fn the_lookout_stair_lands_on_the_deck() {
    let (t, stair) = camp();
    let floors = deck_floors(&t);
    let bs: Vec<_> = t.buildings.iter().collect();
    let joins = floor_joins(&bs);
    let up = joins
        .iter()
        .find(|(i, l)| bs[*i].thing == stair && l.kind == Kind::Stairs)
        .map(|(_, l)| l)
        .expect("the stair's flight lands on another thing's floor");
    assert!(floors.contains(&up.nodes[1]), "on a deck's floor: {up:?}");
    let [Some(_), Some(top)] = up.ends else {
        panic!("both ends: {up:?}")
    };
    assert_eq!(up.blocked, None, "{up:?}");
    assert_eq!(top.middle().y, 2_000_000, "the deck's top, 2 m up");
}

/// The issue's walk: a Soul on the open ground east of the stair, sent to the deck's floor, climbs the stair and
/// stands on the deck.
#[test]
#[ignore = "needs the Mars camp's exported facts file"]
fn a_walk_from_the_ground_ends_on_the_deck() {
    let (mut t, _) = camp();
    let floor = deck_floors(&t)[0];
    // The middle of the floor's largest piece, in its frame.
    let p = t.surfaces[&floor]
        .pieces()
        .iter()
        .max_by_key(|p| p.triangles.len())
        .expect("the deck's floor has a patch");
    let n = p.vertices.len() as i64;
    let sum = p.vertices.iter().fold([0i64; 3], |a, v| {
        [
            a[0] + i64::from(v[0]),
            a[1] + i64::from(v[1]),
            a[2] + i64::from(v[2]),
        ]
    });
    let goal = Vec3::new(sum[0] * 1000 / n, sum[1] * 1000 / n, sum[2] * 1000 / n);
    let ground = t.ground;
    let body = [-4, -3, -5, -2]
        .iter()
        .find_map(|x| {
            t.surfaces[&ground]
                .place(
                    id(1),
                    Frame {
                        node: ground,
                        slot: None,
                    },
                    Vec3::new(x * M, 0, 7_400_000),
                    Quat::IDENTITY,
                )
                .ok()
        })
        .expect("open ground east of the stair");
    let mut c = Runner::new(50_000);
    send(&mut c, body, 1_400_000, Target::new(floor, goal), id(9001)).unwrap();
    for _ in 0..1_200 {
        if c.runs.is_empty() {
            break;
        }
        c.tick(&mut t).unwrap();
    }
    assert!(
        arrived(&c, id(1)).is_some(),
        "arrived: {:?}",
        c.ended.get(&id(1))
    );
    let b = c.controller.body(id(1)).unwrap();
    assert_eq!(b.pose.frame.node, floor, "stands on the deck: {:?}", b.pose);
}
