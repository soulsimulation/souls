//! A doorway's ends are only the parts that face each other across it (#7512).
//!
//! The pavilion's own entry (`content/kinds/places/pavilion.json`) stands alone on an open square: its floor, its
//! posts, its four 5.6 m arches. Its south arch, which its middle post halves, is read with the open ground as built
//! and with one more post on the deck inside the arch's west half, each square and turned half round at another
//! place. As built, its floor end and its ground end are the west half, and the crossing runs straight through the
//! arch (its two ends' middles within the slack along it). With the post, the deck keeps only the east half and the
//! ground only the west: they share no span, and the arch is `link-ends-apart`, with no crossing along it.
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

/// The open square with the pavilion at `at` (mm) turned `yaw` (mdeg); with `post`, one more post on its deck inside
/// the west half of its south arch.
fn world(at: [i64; 2], yaw: i64, post: bool) -> (Town, Id, Id) {
    let e = entry();
    let b = e.get("building").expect("the entry's building");
    let field = |k: &str| b.get(k).cloned().unwrap_or(Json::Arr(Vec::new()));
    let mut solids = match field("solids") {
        Json::Arr(v) => v,
        _ => Vec::new(),
    };
    if post {
        solids.push(ints(&[-1_450, 2_550, 1_300, 250, 0, 0, 2_000, 4, 0]));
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
    let things = vec![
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
        let (t, ground, pavilion) = world(at, yaw, false);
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

        let (t, ground, pavilion) = world(at, yaw, true);
        let l = south(&t, ground, pavilion);
        println!(
            "#7512 {name}, a post inside the west half: ends {:?}, line {:?}, blocked {:?}",
            l.ends, l.line, l.blocked
        );
        assert_eq!(
            l.blocked,
            Some("link-ends-apart"),
            "{name}: the deck's east part and the ground's west part share no span"
        );
        assert!(l.line.is_empty(), "{name}: no crossing");
    }
}
