//! A doorway's ends are only the parts that face each other across it (#7512), on the pavilion's own entry
//! (`content/kinds/places/pavilion.json`) standing alone on an open square, read with the open ground square and
//! turned half round at another place, as built and with one more post on its deck inside the west half of its south
//! arch (which its middle post halves). The deck's end and the ground's longest stretch may be the arch's two halves
//! (turned, as built): before #7512 the crossing then ran diagonally along the arch, past its middle post; with #7512
//! alone the whole arch was `link-ends-apart`. The ground keeps every stretch of its side (#7543), so the half both
//! ends reach is crossed straight: in every case the arch keeps a crossing, its two points within the slack along it
//! and on one half, never across the middle post; with the extra post, on the east half.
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

/// Half the width (µm) of the arch's middle post, as the cut leaves it: the arch's two halves start this far either
/// side of its middle (the pavilion's frame).
const POST_HALF: i64 = 461_000;

#[test]
fn the_arch_keeps_a_straight_crossing_on_one_half_square_or_turned() {
    for (name, at, yaw) in [("square", [0, 0], 0), ("turned", [6_000, -4_000], 180_000)] {
        for post in [false, true] {
            let (t, ground, pavilion) = world(at, yaw, post);
            let l = south(&t, ground, pavilion);
            println!(
                "#7543 {name}, post {post}: ends {:?}, line {:?}, blocked {:?}",
                l.ends, l.line, l.blocked
            );
            assert_eq!(
                l.blocked, None,
                "{name}, post {post}: the half both ends reach is crossed"
            );
            assert!(
                skew(&l) <= 50_000,
                "{name}, post {post}: straight through, not {} µm along it",
                skew(&l)
            );
            let (x0, x1) = (l.line[0].x, l.line[l.line.len() - 1].x);
            assert!(
                x0.abs() >= POST_HALF && x1.abs() >= POST_HALF && x0.signum() == x1.signum(),
                "{name}, post {post}: on one half, never past the middle post ({x0}, {x1})"
            );
            if post {
                assert!(x0 > 0, "{name}: the extra post shuts the west half");
            }
        }
    }
}

/// With one more post in the arch's west half, 0.8 m from its west end, the arch is in three: a narrow gap at the west
/// end, the rest of the west half, and the east half, the widest. The crossing is the widest the two ends share: the
/// east half, square or turned, never the gap first along the opening.
#[test]
fn a_split_arch_is_crossed_through_its_widest_half() {
    for (name, at, yaw) in [("square", [0, 0], 0), ("turned", [6_000, -4_000], 180_000)] {
        let (t, ground, pavilion) = world_with(at, yaw, Some([-1_700, 3_000, 100, 100]), None);
        let l = south(&t, ground, pavilion);
        println!(
            "#7543 {name}, a post off the middle: ends {:?}, line {:?}, blocked {:?}",
            l.ends, l.line, l.blocked
        );
        assert_eq!(l.blocked, None, "{name}: crossed");
        assert!(skew(&l) <= 50_000, "{name}: straight through");
        let (x0, x1) = (l.line[0].x, l.line[l.line.len() - 1].x);
        assert!(
            x0 >= POST_HALF && x1 >= POST_HALF,
            "{name}: through the east half, the widest ({x0}, {x1})"
        );
    }
}
