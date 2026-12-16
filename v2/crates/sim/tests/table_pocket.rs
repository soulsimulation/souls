//! #8529: an act on a thing placed on a table, its stand point in front of the table (its own frame's, carried through
//! the table to the ground), from a walker that reaches no place within the act's reach of it. On the second S7
//! sweep's Eden the music room's two tables stood in a pocket that the benches, the guitar stand and the flute stand
//! closed: the walker's own search found no place it reaches, so the point itself was tried, which lies within the
//! table's clearance and on no walk map, and the act was refused `souls:no-way` "destination-gone", which says nothing
//! of why. Now the walk goes to a place any walker may stand within reach when this walker reaches it, and is
//! refused `not-reached` with the route's reason when it does not (`no-place-to-stand` when there is none).
//!
//! `cargo test -p sim --release --locked --test table_pocket`.

mod common;

use common::{id, stand, town_of};
use replica::pose::Vec3;
use sim::host::Wants;
use sim::planner::{
    FormKey, FormKind, FormQuery, FormQuestion, FormResult, NO_WAY, NOT_REACHED, Planner,
};
use sim::walk::town::Town;
use std::sync::Arc;

/// A thing at `(x, z)` mm, its parent `parent`, its place `y` mm up, its boxes `[cx, cz, hx, hz, top]` (a middle and
/// half sizes, mm, and how high it rises).
fn thing(name: &str, parent: Option<&str>, [x, y, z]: [i64; 3], boxes: &[[i64; 5]]) -> String {
    let boxes: Vec<String> = boxes
        .iter()
        .map(|[cx, cz, hx, hz, top]| format!("[{cx}, {cz}, {hx}, {hz}, 0, 0, {top}, 1, 0]"))
        .collect();
    let parent = parent.map_or("null".to_owned(), |p| format!("\"e_{p}\""));
    format!(
        r#"{{"id": "e_{name}", "def": "core-block@1", "ref": "core-block@1", "parent": {parent},
            "pose": [{x}, {y}, {z}, 0], "world": [{x}, {y}, {z}, 0], "scale_ppm": 1000000, "name": "{name}",
            "solids": [{}]}}"#,
        boxes.join(", ")
    )
}

/// Flat open ground 64 m square holding a table (1170 x 770 mm, 735 mm tall) at its middle with a box on its top;
/// with `pen`, 2 m walls close a pocket round it, 1.1 m clear of its sides and front.
fn world(pen: bool) -> (Town, Id) {
    let mut things = vec![
        thing("table", None, [0, 0, 0], &[[0, 0, 585, 385, 735]]),
        thing("box", Some("table"), [0, 735, 0], &[]),
    ];
    if pen {
        let walls = [
            [-1800, 700, 100, 1200, 2000],
            [1800, 700, 100, 1200, 2000],
            [0, 1800, 1900, 100, 2000],
            [0, -400, 1900, 100, 2000],
        ];
        things.push(thing("pen", None, [0, 0, 0], &walls));
    }
    let tile = |tx: i64, tz: i64| {
        format!(
            r#"{{"tx": {tx}, "tz": {tz}, "heights": "AAAAAAAAAAAAAAAAAAAAAA==", "classes": "AA=="}}"#
        )
    };
    let text = format!(
        r#"{{"format": "souls/import-eden/1",
          "kinds": [{{"ref": "core-block@1", "hash": "ab", "name": "core:block", "form": "point"}}],
          "things": [{}], "doors": [], "places": [], "bake": {{}}, "byRef": {{}},
          "ground": {{"tileM": 32, "tiles": [{}]}}}}"#,
        things.join(", "),
        [tile(-1, -1), tile(0, -1), tile(-1, 0), tile(0, 0)].join(", ")
    );
    let (town, nodes) = town_of(
        import_eden::load(&text).expect("the world loads"),
        b"souls/table-pocket-test/1",
    );
    (town, nodes["e_table"])
}

use replica::ids::Id;

/// The planner's answer to an act's walk to the box's stand point (650 mm in front of it, in the table's frame: on
/// its top's height, 265 mm off its front edge), with an act's reach, from a walker 5 m west of the table.
fn walk(pen: bool) -> FormResult {
    let (town, table) = world(pen);
    let body = stand(&town, id(1), town.ground, Vec3::new(-5_000_000, 0, 0));
    let key = FormKey {
        body: body.id,
        intent: id(2),
        stage: 0,
        step: 0,
        kind: FormKind::Walk,
    };
    let map = Arc::new(town.versions.clone());
    let mut planner = Planner::new(town);
    let mut planned = planner.answer(&Wants {
        form_map: Some(map),
        forms: vec![FormQuestion {
            key,
            generation: 1,
            body,
            query: FormQuery::Walk {
                node: table,
                at: Vec3::new(0, 735_000, 650_000),
                reach: skills::form_runner::REACH,
                door: None,
                ring: None,
                aim: None,
            },
        }],
        ..Default::default()
    });
    planned.forms.remove(&key).expect("answered").result
}

#[test]
fn an_act_on_a_thing_on_a_table_walks_to_a_standable_point() {
    let FormResult::Walk(Ok(legs)) = walk(false) else {
        panic!("a walk to the box on the open table");
    };
    let end = legs.last().expect("a leg").to;
    // On the ground in front of the table, clear of it, within the act's reach of the point.
    assert_eq!(end.y, 0, "on the ground, not the table's top");
    assert!(end.z > 385_000 || end.z < -385_000 || end.x.abs() > 585_000);
    let d = (end.x.pow(2) + (end.z - 650_000).pow(2)).isqrt();
    assert!(d <= skills::form_runner::REACH, "{d} µm from the point");
}

#[test]
fn a_walk_into_a_closed_pocket_round_a_table_is_refused_not_reached() {
    let FormResult::Walk(Err(r)) = walk(true) else {
        panic!("no walk reaches the pocket");
    };
    assert_ne!(r.name, NO_WAY, "{}", r.detail);
    assert_eq!(r.name, NOT_REACHED, "{}", r.detail);
    assert!(
        !r.detail.contains("destination-gone"),
        "the words say why: {}",
        r.detail
    );
    assert!(r.detail.contains("next: "), "{}", r.detail);
}

#[test]
fn a_walker_already_at_the_place_the_second_look_finds_is_done() {
    // A walker standing on the place any walker may stand within reach of the box's stand point: the second look's
    // walk there has nothing to go, and is a walk that is done, never `not-reached`.
    let (mut town, table) = world(false);
    let point = Vec3::new(0, 735_000, 650_000);
    let reach = skills::form_runner::REACH;
    let (floor, place) = town
        .view()
        .walk_end(table, point, reach, None, None, None, None)
        .expect("a place to stand");
    let body = stand(&town, id(1), floor, place);
    let legs = sim::planner::unreached(&town.view(), &body, (table, point, reach), None, None)
        .unwrap_or_else(|r| panic!("{}: {}", r.name, r.detail));
    assert_eq!(
        legs.last().map(|l| l.to),
        Some(place),
        "it stays where it stands"
    );
}
