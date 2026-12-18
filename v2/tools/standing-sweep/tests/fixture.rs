//! The standing sweep on a small scene (#8468): two lecterns on flat grass, Eden's own (`core-lectern@1`, entry
//! `eden:lectern`, a reader's standing place in front of it). One stands in the open: every class is let out of
//! its place. The other has a ring of eight posts (Eden's lamp post, boxed its whole height, 0.32 m square) 0.34 m round
//! its place, with no gap a body passes: the world's standing rule lets no class out of it, so a hand-in of any class
//! is refused `place-no-stand-point`.
//!
//! `cargo test -p standing-sweep` from `v2/`.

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

#[test]
fn every_class_takes_the_open_place_and_none_the_hemmed_one() {
    let mut kinds = Vec::new();
    standing_sweep::read_entries(
        std::path::Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../../content/kinds"
        )),
        &mut kinds,
    )
    .unwrap();
    let r = standing_sweep::sweep("fixture", &facts(), kinds).unwrap();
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

#[test]
fn a_class_with_no_floor_is_never_a_pass() {
    assert!(Verdict::Takes.takes() && Verdict::Some(1, 2).takes());
    assert!(!Verdict::None.takes() && !Verdict::NoFloor.takes());
}
