//! The Mars camp's lookout (#5952): a deck 2 m up with rails round it (`core/deck@1`) and beside it a stair of its own
//! (`mars-lookout-stair@1`, a `stairs/1` flight whose landing is too small to stand on and lies over the deck's east
//! edge). Needs the camp's exported facts (from the repository root):
//! `node v2/tools/import-eden/export/export.ts --template worlds/templates/mars-camp.json --out .local/import-eden/mars-camp.facts.json`,
//! then `cargo test -p sim --test lookout_stair -- --ignored --nocapture`.

use replica::world_model::show;
use sim::links::{Doors, Kind, floor_joins};
use sim::walk::town::Town;

/// The stair's pose as the camp places it: turned 270 degrees, so its foot (its own +z) faces west, toward the deck.
const PLACED: &str = "[-9100,0,7400,270000]";
/// The same stair turned the other way: its top over the deck's east edge.
const TURNED: &str = "[-9100,0,7400,90000]";

fn camp() -> String {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/mars-camp.facts.json"
    );
    let text = std::fs::read_to_string(path).expect("export the Mars camp's facts first");
    assert_eq!(
        text.matches(PLACED).count(),
        2,
        "the stair's pose and world"
    );
    text
}

#[test]
#[ignore = "needs the Mars camp's exported facts file"]
fn the_lookout_stair_as_placed() {
    lands(&camp());
}

#[test]
#[ignore = "needs the Mars camp's exported facts file"]
fn the_lookout_stair_turned_to_the_deck() {
    lands(&camp().replace(PLACED, TURNED));
}

fn lands(text: &str) {
    let im = import_eden::load(text).expect("the camp loads");
    let (root, ground) = (im.nodes["world"], im.nodes["ground"]);
    let (deck, stair) = (im.nodes["e_bb802386"], im.nodes["e_ac96f8d3"]);
    let header = import_eden::header(root, &im.rules).unwrap();
    let next = im.tree.to_state().next;
    let town = Town::new(im.tree, ground, Doors::new(header, im.rules, next)).unwrap();
    for b in town
        .buildings
        .iter()
        .filter(|b| b.thing == deck || b.thing == stair)
    {
        println!(
            "building {} at {:?}: floors {:?}",
            show(b.thing),
            b.place.pos,
            b.floors
                .iter()
                .map(|(f, (y, p))| (show(*f), *y, p.pieces.len()))
                .collect::<Vec<_>>()
        );
        for l in &b.links {
            println!(
                "  link {} {:?} nodes [{}, {}] ends [{}, {}] blocked {:?} line {:?}",
                show(l.id),
                l.kind,
                show(l.nodes[0]),
                show(l.nodes[1]),
                l.ends[0].is_some(),
                l.ends[1].is_some(),
                l.blocked,
                l.line
            );
        }
        for s in &b.loose {
            println!(
                "  loose {} end {:?} across {:?} stair {:?}",
                show(s.link),
                s.end,
                s.across,
                s.stair
                    .as_ref()
                    .map(|st| (st.kind, show(st.from), st.top, st.half))
            );
        }
        for (f, (_, patch)) in &b.floors {
            for pc in &patch.pieces {
                let xs = pc.vertices.iter().map(|v| v[0]);
                let zs = pc.vertices.iter().map(|v| v[2]);
                println!(
                    "  floor {} piece x {:?}..{:?} z {:?}..{:?} y {:?}",
                    show(*f),
                    xs.clone().min(),
                    xs.max(),
                    zs.clone().min(),
                    zs.max(),
                    pc.vertices.first().map(|v| v[1])
                );
            }
        }
    }
    let floors: Vec<_> = town
        .buildings
        .iter()
        .filter(|b| b.thing == deck)
        .flat_map(|b| b.floors.keys().copied())
        .collect();
    // A flight that lands on another thing's floor is joined to it by the map ([`floor_joins`]), not by either.
    let joins = floor_joins(&town.buildings.iter().collect::<Vec<_>>());
    let up = joins
        .iter()
        .map(|(_, l)| l)
        .find(|l| l.kind == Kind::Stairs && floors.iter().any(|f| l.nodes.contains(f)));
    println!("join: {up:?}");
    assert!(
        up.is_some_and(|l| l.blocked.is_none() && l.ends.iter().all(Option::is_some)),
        "a crossable stair joins the deck's floor: {up:?}"
    );
}
