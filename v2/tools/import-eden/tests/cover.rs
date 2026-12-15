//! #8371: what a kind is as ground cover is its entry's fact (section 25, `ground`), carried into the import's line of
//! that kind beside it, so the kind keeps its name and a client reads the fact from the world's kinds text.
use import_eden::{load, load_with};
use replica::world_model::{Cover, parse_kinds_and_covers, plain};

/// A world of a meadow and a lawn laid on the ground, and a bench: no cover in the facts.
const FACTS: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [
    {"ref": "core-wildflowers@1", "hash": "aa", "name": "core:wildflowers", "form": "area"},
    {"ref": "core-lawn@1", "hash": "bb", "name": "core:lawn", "form": "area"},
    {"ref": "core-bench@1", "hash": "cc", "name": "core:bench", "form": "point"}
  ],
  "things": [
    {"id": "e_meadow", "def": "core-wildflowers@1", "ref": "core-wildflowers@1", "parent": null, "pose": [0, 0, 0, 0],
     "world": [0, 0, 0, 0], "scale_ppm": 1000000},
    {"id": "e_lawn", "def": "core-lawn@1", "ref": "core-lawn@1", "parent": null, "pose": [3000, 0, 0, 0],
     "world": [3000, 0, 0, 0], "scale_ppm": 1000000},
    {"id": "e_bench", "def": "core-bench@1", "ref": "core-bench@1", "parent": null, "pose": [6000, 0, 0, 0],
     "world": [6000, 0, 0, 0], "scale_ppm": 1000000}
  ],
  "doors": [],
  "places": [],
  "ground": {"tileM": 2, "tiles": [{"tx": 0, "tz": 0, "heights": "AAAAAOgDAADQBwAAAAAAAOgDAADQBwAADP7///QBAADcBQAA", "classes": "AAECAw=="}]},
  "bake": {"things": 3},
  "byRef": {"core-wildflowers@1": 1, "core-lawn@1": 1, "core-bench@1": 1}
}"#;

/// The repository's own entry of `file` under `content/kinds`.
fn entry(file: &str) -> (String, String) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../content/kinds")
        .join(file);
    (file.to_owned(), std::fs::read_to_string(path).unwrap())
}

fn covers(text: &str) -> Vec<(String, Cover)> {
    let (_, covers) = parse_kinds_and_covers(text).expect("the kinds text reads");
    covers
        .into_iter()
        .map(|(k, c)| (plain(&k).to_owned(), c))
        .collect()
}

#[test]
fn a_cover_kind_carries_its_entry_s_fact_beside_it() {
    let entries = [entry("plants/wildflowers.json"), entry("floors/lawn.json")];
    let bare = load(FACTS).expect("loads");
    let with = load_with(FACTS, &entries).expect("loads with the entries");
    let text = |im: &import_eden::Import| im.kind_lines.join("\n");
    assert!(
        covers(&text(&bare)).is_empty(),
        "without entries no kind says"
    );
    let got = covers(&text(&with));
    let want = |cover: &str, palettes: &[&str]| Cover {
        cover: cover.into(),
        palettes: palettes.iter().map(|p| (*p).into()).collect(),
    };
    assert_eq!(
        got,
        vec![
            ("eden:lawn".to_owned(), want("ground", &["grass", "garden"])),
            ("eden:wildflowers".to_owned(), want("plants", &["meadow"])),
        ],
        "the bench says nothing"
    );
    // Beside the kind: its name, which every thing of it holds, is the same with the fact or without it.
    let names =
        |im: &import_eden::Import| -> Vec<String> { im.rules.kinds.keys().cloned().collect() };
    assert_eq!(names(&bare), names(&with));
}

#[test]
fn a_bad_cover_is_refused_by_the_check_and_never_stops_a_kind_loading() {
    use replica::world_model::{check_cover, parse_kinds};
    for bad in [
        r#"{1: "w:a", 2: "thing", 25: {1: "water"}}"#,
        r#"{1: "w:a", 2: "thing", 25: {2: ["grass"]}}"#,
        r#"{1: "w:a", 2: "thing", 25: {1: "ground", 2: ["Grass"]}}"#,
        r#"{1: "w:a", 2: "thing", 25: {1: "ground", 2: ["sand", "sand"]}}"#,
        r#"{1: "w:a", 2: "thing", 25: {1: "ground", 2: []}}"#,
        r#"{1: "w:a", 2: "family", 25: {1: "plants"}}"#,
        r#"{1: "w:a", 2: "thing", 25: {1: "ground", 3: 1}}"#,
        r#"{1: "w:a", 2: "thing", 25: "plants"}"#,
    ] {
        assert!(check_cover(bad).is_err(), "{bad}");
        // Additive (a kept line of an older form): the kind loads, with no cover, under the name it has without it.
        let bare = parse_kinds(&format!("{}}}", &bad[..bad.find(", 25:").unwrap()])).unwrap();
        assert_eq!(
            parse_kinds(bad).unwrap().keys().collect::<Vec<_>>(),
            bare.keys().collect::<Vec<_>>(),
            "{bad}"
        );
        assert!(covers(bad).is_empty(), "{bad}");
    }
    let ok = covers(r#"{1: "w:prairie", 2: "thing", 25: {1: "plants"}}"#);
    assert_eq!(ok[0].1.palettes, Vec::<String>::new(), "no palette lays it");
}

#[test]
fn an_entry_with_a_bad_cover_gives_its_line_none() {
    let bad = r#"{"format": "souls-entry/1", "kind": "eden:wildflowers", "owner": "place", "ground": {"cover": "ground", "palettes": []}}"#;
    let with = load_with(FACTS, &[("bad.json".into(), bad.into())]).expect("loads");
    assert!(covers(&with.kind_lines.join("\n")).is_empty());
    assert!(!with.kind_lines.iter().any(|l| l.contains("25: ")));
}
