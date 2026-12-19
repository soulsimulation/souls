//! The standing sweep on a small scene (#8468): two lecterns on flat grass, Eden's own (`core-lectern@1`, entry
//! `eden:lectern`, a reader's standing place in front of it). One stands in the open: every class is let out of
//! its place. The other has a ring of eight posts (Eden's lamp post, boxed its whole height, 0.32 m square) 0.34 m round
//! its place, with no gap a body passes: the world's standing rule lets no class out of it, so a hand-in of any class
//! is refused `place-no-stand-point`.
//!
//! `cargo test -p standing-sweep` from `v2/`.
//!
//! #8644: the three exits the sweep must tell apart, each with its control: a valid exit (the open lectern, every
//! class let out and walked to), a blocked exit (the hemmed lectern, every class refused), and a missing floor (a class
//! with no surface of a place's floor), which is never a pass.

use replica::rules::json::{self, Value as Json};
use standing_sweep::{CLASSES, Verdict};

/// The scene's facts. Its flat ground's four tiles are one tile, stored once without its heights (all 0), as
/// worldd's `class_seats` stores its party.
fn facts() -> String {
    let text = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/two-lecterns.facts.json"
    ))
    .unwrap();
    let f = json::parse(&text).unwrap();
    let classes = f
        .get("ground")
        .and_then(|g| g.get("tiles"))
        .and_then(Json::arr)
        .and_then(|t| t.first())
        .and_then(|t| t.get("classes"))
        .and_then(Json::str)
        .unwrap()
        .to_owned();
    // 16,900 zero bytes (130 × 130 heights), in base64.
    let heights = "A".repeat(16_900 / 3 * 4) + "AA==";
    let tiles: Vec<String> = [(-1, -1), (0, -1), (-1, 0), (0, 0)]
        .iter()
        .map(|(x, z)| {
            format!(r#"{{"tx":{x},"tz":{z},"heights":"{heights}","classes":"{classes}"}}"#)
        })
        .collect();
    let start = text.find(r#""tiles":["#).unwrap();
    let end = start + text[start..].find(']').unwrap() + 1;
    format!(
        "{}\"tiles\":[{}]{}",
        &text[..start],
        tiles.join(","),
        &text[end..]
    )
}

/// The entries, as `worldd seed` reads `content/kinds`.
fn kinds() -> Vec<(String, Json)> {
    let mut kinds = Vec::new();
    standing_sweep::read_entries(
        std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../content/kinds"
        )),
        &mut kinds,
    )
    .unwrap();
    kinds
}

#[test]
fn every_class_takes_the_open_place_and_none_the_hemmed_one() {
    let r = standing_sweep::sweep("fixture", &facts(), kinds()).unwrap();
    assert_eq!(r.declared, 2, "{r:?}");
    assert_eq!(r.rows.len(), 2, "{r:?}");
    let row = |name: &str| r.rows.iter().find(|w| w.thing.starts_with(name)).unwrap();
    let open = row("lectern-open ");
    assert_eq!(
        open.classes,
        vec![Verdict::Takes; CLASSES.len()],
        "{open:?}"
    );
    let hemmed = row("lectern-hemmed ");
    assert_eq!(
        hemmed.classes,
        vec![Verdict::None; CLASSES.len()],
        "{hemmed:?}"
    );
    assert_eq!(r.none_take().count(), 1);
    assert_eq!(r.some_take().count(), 0);
    // Nothing in the fixture lacks a floor, and every class's walk reaches both places (the world's place classes).
    assert!(
        r.rows
            .iter()
            .all(|w| w.classes.iter().all(|v| *v != Verdict::NoFloor)),
        "{r:?}"
    );
    let report = json::parse(&r.to_json()).unwrap();
    for size in CLASSES {
        let c = report
            .get("classes")
            .and_then(|c| c.get(size.name()))
            .unwrap();
        assert_eq!(c.get("takes"), Some(&Json::Int(1)), "{}", size.name());
        assert_eq!(c.get("none"), Some(&Json::Int(1)), "{}", size.name());
    }
}

/// #8644: the verdict per class from what was judged, and the report's lists and counts from the verdicts: a missing
/// floor, a blocked exit and a place no walk reaches are each unusable and counted on their own; only a place the rule
/// lets the class out of and a walk of it reaches is usable.
#[test]
fn the_report_counts_a_missing_floor_as_unusable() {
    assert_eq!(Verdict::of(false, 1, 1, true), Verdict::NoFloor);
    assert_eq!(Verdict::of(false, 0, 1, false), Verdict::NoFloor);
    assert_eq!(Verdict::of(true, 0, 1, true), Verdict::None);
    assert_eq!(Verdict::of(true, 1, 1, false), Verdict::NoWalk);
    assert_eq!(Verdict::of(true, 1, 1, true), Verdict::Takes);
    assert_eq!(Verdict::of(true, 1, 2, true), Verdict::Some(1, 2));
    let row = |thing: &str, classes: Vec<Verdict>| standing_sweep::Row {
        thing: thing.into(),
        place: "fixture".into(),
        kind: "k".into(),
        slot: "s".into(),
        n: 1,
        most: 1,
        classes,
        at: [0, 0, 0],
    };
    let r = standing_sweep::Report {
        name: "fixture".into(),
        declared: 3,
        rows: vec![
            // No class has a floor here: no class can use it.
            row("floorless", vec![Verdict::NoFloor; CLASSES.len()]),
            // Every class but the largest is let out; the largest has no floor.
            row(
                "no-floor-for-the-largest",
                vec![
                    Verdict::Takes,
                    Verdict::Takes,
                    Verdict::Takes,
                    Verdict::Takes,
                    Verdict::NoFloor,
                ],
            ),
            row("open", vec![Verdict::Takes; CLASSES.len()]),
        ],
        ..standing_sweep::Report::default()
    };
    let none: Vec<&str> = r.none_take().map(|w| w.thing.as_str()).collect();
    let some: Vec<&str> = r.some_take().map(|w| w.thing.as_str()).collect();
    assert_eq!(none, ["floorless"]);
    assert_eq!(some, ["no-floor-for-the-largest"]);
    let report = json::parse(&r.to_json()).unwrap();
    let count = |size: &str, k: &str| {
        report
            .get("classes")
            .and_then(|c| c.get(size))
            .and_then(|c| c.get(k))
            .cloned()
    };
    assert_eq!(count("giant", "takes"), Some(Json::Int(1)));
    assert_eq!(count("giant", "noFloor"), Some(Json::Int(2)));
    assert_eq!(count("small", "takes"), Some(Json::Int(2)));
    assert_eq!(count("small", "noFloor"), Some(Json::Int(1)));
}

/// #8644: the missing-floor control on the same scene: the largest class judged with no surface of any floor. The world's
/// rule then judges no rise for it (`Slots::lets_out` is `None`, and a hand-in passes over the place), so the sweep has
/// nothing that proves the class can use either place: both are unusable for it, the open one listed among the places
/// only some classes take, the hemmed one still among those none takes. Main's sweep counted it as a pass: the open
/// place was listed as one every class takes.
#[test]
fn a_class_with_no_floor_takes_neither_place() {
    let giant = *CLASSES.last().unwrap();
    let r = standing_sweep::sweep_without_floors("fixture", &facts(), kinds(), &[giant]).unwrap();
    let row = |name: &str| r.rows.iter().find(|w| w.thing.starts_with(name)).unwrap();
    let mut open = vec![Verdict::Takes; CLASSES.len()];
    *open.last_mut().unwrap() = Verdict::NoFloor;
    assert_eq!(row("lectern-open ").classes, open, "{r:?}");
    let mut hemmed = vec![Verdict::None; CLASSES.len()];
    *hemmed.last_mut().unwrap() = Verdict::NoFloor;
    assert_eq!(row("lectern-hemmed ").classes, hemmed, "{r:?}");
    let none: Vec<&str> = r.none_take().map(|w| w.thing.as_str()).collect();
    let some: Vec<&str> = r.some_take().map(|w| w.thing.as_str()).collect();
    assert!(
        none.len() == 1 && none[0].starts_with("lectern-hemmed "),
        "{none:?}"
    );
    assert!(
        some.len() == 1 && some[0].starts_with("lectern-open "),
        "{some:?}"
    );
    let report = json::parse(&r.to_json()).unwrap();
    let giant = report
        .get("classes")
        .and_then(|c| c.get(giant.name()))
        .unwrap();
    assert_eq!(giant.get("takes"), Some(&Json::Int(0)));
    assert_eq!(giant.get("noFloor"), Some(&Json::Int(2)));
}
