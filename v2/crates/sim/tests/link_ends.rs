//! A doorway's ends are only the parts that face each other across it (#7512), on the pavilion's own entry
//! (`content/kinds/places/pavilion.json`) standing alone on an open square, read with the open ground square and
//! turned half round at another place. Its south arch, which its middle post halves, is crossed straight through (its
//! two ends' middles within the slack along it): as built, on its west half; with one more post on the deck inside
//! the west half, on its east half. On this entry the ground's end follows the deck's, so its ends never part; the
//! ends that share no span (`link-ends-apart`) are `facing`'s own test, on event-60's numbers.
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
    world_with(at, yaw, post.then_some([-1_450, 2_550, 1_300, 250]), None)
}

/// As [`world`], with `post` (x, z, half x, half z, mm, the pavilion's frame) on its deck and `outside` (the same) on
/// the ground; turned half round, (x, z) is (-x, -z).
fn world_with(
    at: [i64; 2],
    yaw: i64,
    post: Option<[i64; 4]>,
    outside: Option<[i64; 4]>,
) -> (Town, Id, Id) {
    let e = entry();
    let b = e.get("building").expect("the entry's building");
    let field = |k: &str| b.get(k).cloned().unwrap_or(Json::Arr(Vec::new()));
    let mut solids = match field("solids") {
        Json::Arr(v) => v,
        _ => Vec::new(),
    };
    if let Some([x, z, hx, hz]) = post {
        solids.push(ints(&[x, z, hx, hz, 0, 0, 2_000, 4, 0]));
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
    if let Some([x, z, hx, hz]) = outside {
        let (x, z) = if yaw == 180_000 { (-x, -z) } else { (x, z) };
        things.push(thing(
            "box",
            "link-ends-box@1",
            [at[0] + x, 0, at[1] + z, yaw],
            vec![(
                "solids",
                Json::Arr(vec![ints(&[0, 0, hx, hz, 0, 0, 1_000, 5, 0])]),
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
fn a_doorways_crossing_runs_straight_through_it_square_and_turned() {
    for (name, at, yaw) in [("square", [0, 0], 0), ("turned", [6_000, -4_000], 180_000)] {
        for (post, half) in [(false, -1), (true, 1)] {
            let (t, ground, pavilion) = world(at, yaw, post);
            let l = south(&t, ground, pavilion);
            println!(
                "#7512 {name}, post {post}: ends {:?}, line {:?}, blocked {:?}",
                l.ends, l.line, l.blocked
            );
            assert_eq!(l.blocked, None, "{name}, post {post}: the arch is crossed");
            assert!(
                skew(&l) <= 50_000,
                "{name}, post {post}: straight through, {} µm along",
                skew(&l)
            );
            assert_eq!(
                l.line[0].x.signum(),
                half,
                "{name}, post {post}: through the half both ends reach"
            );
        }
    }
}
