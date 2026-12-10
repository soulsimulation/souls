//! A doorway's ends are only the parts that face each other across it (#7512).
//!
//! The pavilion's own entry (`content/kinds/places/pavilion.json`) stands alone on an open square: its floor, its
//! posts, its four 5.6 m arches. Its south arch is read with the open ground in four ways: as built, square and turned
//! half round; with one box outside the west half of the arch and one more post on the deck inside its east half,
//! square and turned; and with the box outside alone, turned. A crossing runs straight through the arch (its two ends'
//! middles within the slack along it), on the part both ends reach; ends that share no span are `link-ends-apart`.
//! `cargo test -p sim --release --test link_ends`.

mod common;

use import_eden::json::{Json, parse};
use replica::ids::Id;
use sim::links::{Building, Link};
use sim::walk::town::Town;

/// The pavilion's entry, as the repository holds it.
fn entry() -> Json {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../content/kinds/places/pavilion.json"
    );
    parse(&std::fs::read_to_string(path).expect("the pavilion's entry")).expect("its JSON")
}

fn ints(v: &[i64]) -> Json {
    Json::Arr(v.iter().map(|&n| Json::Int(n)).collect())
}

fn text(t: &str) -> Json {
    Json::Str(t.to_owned())
}

fn obj(kv: Vec<(&str, Json)>) -> Json {
    Json::Obj(kv.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
}

/// The open square with the pavilion at `at` (mm) turned `yaw` (mdeg); with `outside`, a box on the ground before
/// the west half of its south arch; with `inside`, one more post on its deck within the east half.
fn world(at: [i64; 2], yaw: i64, outside: bool, inside: bool) -> (Town, Id, Id) {
    let e = entry();
    let b = e.get("building").expect("the entry's building");
    let field = |k: &str| b.get(k).cloned().unwrap_or(Json::Arr(Vec::new()));
    let mut solids = match field("solids") {
        Json::Arr(v) => v,
        _ => Vec::new(),
    };
    if inside {
        solids.push(ints(&[1_450, 2_550, 1_300, 250, 0, 0, 2_000, 4, 0]));
    }
    let half = 20_000;
    let square = Json::Arr(
        [[-half, -half], [half, -half], [half, half], [-half, half]]
            .iter()
            .map(|p| ints(p))
            .collect(),
    );
    let thing = |id: &str, def: &str, pose: [i64; 4], more: Vec<(&str, Json)>| {
        let mut kv = vec![
            ("id", text(id)),
            ("def", text(def)),
            ("ref", text(def)),
            ("parent", Json::Null),
            ("pose", ints(&pose)),
            ("scale_ppm", Json::Int(1_000_000)),
        ];
        kv.extend(more);
        obj(kv)
    };
    let mut things = vec![
        thing(
            "square",
            "link-ends-square@1",
            [0; 4],
            vec![("shape", obj(vec![("area", square.clone())]))],
        ),
        thing(
            "pavilion",
            "link-ends-pavilion@1",
            [at[0], 0, at[1], yaw],
            vec![
                ("name", text("the pavilion")),
                ("solids", Json::Arr(solids)),
                ("floors", field("floors")),
                ("rooms", field("rooms")),
                ("openings", field("openings")),
            ],
        ),
    ];
    if outside {
        // Before the west half of the south arch, in the pavilion's frame; turned half round, (x, z) is (-x, -z).
        let (x, z) = (-1_450, 3_800);
        let (x, z) = if yaw == 180_000 { (-x, -z) } else { (x, z) };
        things.push(thing(
            "box",
            "link-ends-box@1",
            [at[0] + x, 0, at[1] + z, yaw],
            vec![(
                "solids",
                Json::Arr(vec![ints(&[0, 0, 1_300, 400, 0, 0, 1_000, 5, 0])]),
            )],
        ));
    }
    let kind = |r: &str, n: &str, form: &str| {
        obj(vec![
            ("ref", text(r)),
            ("hash", text(&"ab".repeat(32))),
            ("name", text(n)),
            ("form", text(form)),
        ])
    };
    let facts = obj(vec![
        ("format", text("souls/import-eden/1")),
        ("world", text("link-ends")),
        (
            "kinds",
            Json::Arr(vec![
                kind("link-ends-square@1", "test:square", "area"),
                kind("link-ends-pavilion@1", "test:pavilion", "point"),
                kind("link-ends-box@1", "test:box", "point"),
            ]),
        ),
        ("things", Json::Arr(things)),
        ("doors", Json::Arr(Vec::new())),
        (
            "places",
            Json::Arr(vec![obj(vec![
                ("id", text("square.area")),
                ("of", text("area")),
                ("kind", text("square")),
                ("name", text("the square")),
                ("polygon", square),
            ])]),
        ),
        ("bake", Json::Obj(Vec::new())),
        ("byRef", Json::Obj(Vec::new())),
    ]);
    let mut out = String::new();
    testworld::write(&facts, &mut out);
    let im = import_eden::load(&out).expect("the pavilion's world loads");
    let (t, nodes) = common::town_of(im, b"souls/link-ends-test/1");
    let (ground, pavilion) = (nodes["ground"], nodes["pavilion"]);
    (t, ground, pavilion)
}

/// The south arch: the pavilion's doorway to the ground whose floor end lies south of its middle (its frame).
fn south(t: &Town, ground: Id, pavilion: Id) -> Link {
    let b: &Building = t
        .buildings
        .iter()
        .find(|b| b.thing == pavilion)
        .expect("the pavilion read");
    b.links
        .iter()
        .filter(|l| l.nodes.contains(&ground))
        .find(|l| {
            l.ends
                .iter()
                .flatten()
                .any(|e| e.floor != ground && e.middle().z > 2_000_000)
        })
        .cloned()
        .expect("the south arch")
}

/// How far (µm) a crossing's two points lie apart along the south arch (x, the pavilion's frame).
fn skew(l: &Link) -> i64 {
    (l.line[l.line.len() - 1].x - l.line[0].x).abs()
}

#[test]
fn a_doorways_ends_are_the_parts_that_face_each_other_across_it() {
    for (name, at, yaw) in [("square", [0, 0], 0), ("turned", [6_000, -4_000], 180_000)] {
        let (t, ground, pavilion) = world(at, yaw, false, false);
        let l = south(&t, ground, pavilion);
        println!(
            "#7512 {name}, as built: ends {:?}, line {:?}, blocked {:?}",
            l.ends, l.line, l.blocked
        );
        assert_eq!(l.blocked, None, "{name}: the arch as built is crossed");
        assert!(
            skew(&l) <= 50_000,
            "{name}: straight through, {} µm along",
            skew(&l)
        );

        let (t, ground, pavilion) = world(at, yaw, true, true);
        let l = south(&t, ground, pavilion);
        println!(
            "#7512 {name}, box outside west, post inside east: ends {:?}, line {:?}, blocked {:?}",
            l.ends, l.line, l.blocked
        );
        assert_eq!(
            l.blocked,
            Some("link-ends-apart"),
            "{name}: the deck's west part and the ground's east part share no span"
        );
        assert!(l.line.is_empty(), "{name}: no crossing");
    }
    let (t, ground, pavilion) = world([6_000, -4_000], 180_000, true, false);
    let l = south(&t, ground, pavilion);
    println!(
        "#7512 turned, box outside west: ends {:?}, line {:?}, blocked {:?}",
        l.ends, l.line, l.blocked
    );
    assert_eq!(l.blocked, None, "the east half is crossed");
    assert!(skew(&l) <= 50_000, "straight, {} µm along", skew(&l));
    assert!(l.line[0].x > 0, "through the east half");
}
