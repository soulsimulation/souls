//! #7136: every entry the repository ships reads as a world's start reads it. An entry that states a load, its grips
//! or a raise ([`Load::stated`], [`grips::grips_of`], [`Spec::stated`]) and does not read is never carried in a world
//! that holds it (worldd refuses its carries `entry.unread`), so each one under `content/kinds` and the structure
//! fixtures reads here, before any release.

use std::fs;
use std::path::{Path, PathBuf};

use replica::rules::json::{self, Value as Json};
use sim::activity::carry::Load;
use sim::activity::carry::grips;
use sim::activity::carry::raise::Spec;

fn json_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).expect("a folder of entries").flatten() {
        let path = e.path();
        if path.is_dir() {
            json_files(&path, out);
        } else if path.extension().is_some_and(|x| x == "json") {
            out.push(path);
        }
    }
}

#[test]
fn every_shipped_entry_reads_as_a_world_start_reads_it() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    for dir in ["../../../content/kinds", "src/structure/fixtures"] {
        json_files(&root.join(dir), &mut files);
    }
    files.sort();
    let (mut entries, mut loads, mut raises, mut unread) = (0, 0, 0, Vec::new());
    for path in &files {
        let Ok(e) = json::parse(&fs::read_to_string(path).expect("an entry file")) else {
            continue;
        };
        if e.get("format").and_then(Json::str) != Some("souls-entry/1") {
            continue;
        }
        entries += 1;
        let kind = e.get("kind").and_then(Json::str).unwrap_or("?").to_owned();
        match Spec::stated(&e) {
            Ok(Some(_)) => raises += 1,
            Ok(None) => {}
            Err(why) => unread.push(format!("{kind}: its raise: {why}")),
        }
        match Load::stated(&e) {
            Ok(Some(_)) => match grips::grips_of(&e) {
                Ok(_) => loads += 1,
                Err(why) => unread.push(format!("{kind}: its grips: {why}")),
            },
            Ok(None) => {}
            Err(why) => unread.push(format!("{kind}: its load: {why}")),
        }
    }
    println!("{entries} entries, {loads} loads, {raises} raises");
    assert!(
        entries > 100 && loads > 10 && raises > 0,
        "the entries were found"
    );
    assert!(
        unread.is_empty(),
        "entries that do not read:\n{}",
        unread.join("\n")
    );
}

/// What states a load or a raise: `state.carry_crew`, `state.hold_crew` with a grip, or a grip's `hand_offsets_mm`;
/// `state.raise_crew`. Grip points and a point named `foot` alone do not, so a chest's two drawer pulls or a bed's
/// foot are no load and no raise, while the same faults under a stated crew do not read.
#[test]
fn only_a_stated_crew_makes_a_load_or_a_raise_that_must_read() {
    let entry = |state: &str, points: &str| {
        json::parse(&format!(
            r#"{{ "format": "souls-entry/1", "kind": "test:thing", "geometry": {{ "bounds_mm": [900, 2000, 500] }},
              "state": {{ {state} }}, "points": {{ {points} }} }}"#
        ))
        .expect("an entry")
    };
    let pulls = r#""a": { "role": "grip", "at_mm": [-200, 1000, 250] }, "b": { "role": "grip", "at_mm": [200, 1000, 250] }"#;
    let crew = |field: &str| format!(r#""{field}": {{ "type": "int", "default": 2 }}"#);
    assert_eq!(Load::stated(&entry("", pulls)), Ok(None));
    let why = Load::stated(&entry(&crew("carry_crew"), pulls))
        .expect_err("a stated load that does not read");
    assert!(why.contains("apart along its longest side"), "{why}");
    // A crew that holds it, with grips, states a load too (the crew `Load::of` falls back on); without grips, none.
    let why = Load::stated(&entry(&crew("hold_crew"), pulls))
        .expect_err("a held load that does not read");
    assert!(why.contains("apart along its longest side"), "{why}");
    assert_eq!(
        Load::stated(&entry(
            &crew("hold_crew"),
            r#""j": { "role": "joint", "at_mm": [0, 0, 0] }"#
        )),
        Ok(None)
    );
    let foot = r#""foot": { "at_mm": [0, 0, 450] }"#;
    assert_eq!(Spec::stated(&entry("", foot)), Ok(None));
    let why = Spec::stated(&entry(&crew("raise_crew"), foot))
        .expect_err("a stated raise that does not read");
    assert!(why.contains("foot point is at its origin"), "{why}");
    assert!(
        Spec::stated(&entry(
            &crew("raise_crew"),
            r#""foot": { "at_mm": [0, 0, 0] }"#
        ))
        .is_ok_and(|s| s.is_some())
    );
}
