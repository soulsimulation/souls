//! #6607 probe: every registered seat of a facts file, by class: where its stand point is and where each class rises.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use replica::ids::{Id, Scope};
use replica::kinds::sizes::{Build, Size};

fn entries(dir: &Path, out: &mut Vec<(String, replica::rules::json::Value)>) {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            entries(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            let Ok(v) = replica::rules::json::parse(&std::fs::read_to_string(&p).unwrap()) else {
                continue;
            };
            if v.get("format").and_then(|f| f.str()) == Some("souls-entry/1")
                && let Some(k) = v.get("kind").and_then(|k| k.str())
            {
                out.push((k.to_owned(), v.clone()));
            }
        }
    }
}

/// The party scene of the E502 rehearsal (`tools/playtest/join-once/cases.mjs`, `party`), exported to facts: a party
/// table with a bench along each side. Its flat ground's four tiles are one tile, stored once, its heights all 0.
fn party_facts() -> String {
    use replica::rules::json::{self, Value};
    let path = format!("{}/tests/fixtures/party-benches.facts.json", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).unwrap();
    let classes = json::parse(&text).unwrap();
    let classes = classes.get("ground").and_then(|g| g.get("tiles")).and_then(|t| t.arr()).unwrap()[0]
        .get("classes").and_then(Value::str).unwrap().to_owned();
    // 16,900 zero bytes in base64.
    let heights = "A".repeat(16_900 / 3 * 4) + "AA==";
    let tiles: Vec<String> = [(-1, -1), (0, -1), (-1, 0), (0, 0)]
        .iter()
        .map(|(x, z)| format!(r#"{{"tx":{x},"tz":{z},"heights":"{heights}","classes":"{classes}"}}"#))
        .collect();
    let start = text.find(r#""tiles":["#).unwrap();
    let end = start + text[start..].find(']').unwrap() + 1;
    format!("{}\"tiles\":[{}]{}", &text[..start], tiles.join(","), &text[end..])
}

#[test]
#[ignore = "probe"]
fn probe_seats_by_class() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = party_facts();
    let mut found = Vec::new();
    entries(Path::new(&format!("{root}/content/kinds")), &mut found);
    let report = import_eden::clear_stand_points(&import_eden::load(&text).unwrap(), &mut found);
    for l in &report {
        println!("import: {l}");
    }
    let texts: Vec<(String, String)> = found.iter().map(|(k, e)| (k.clone(), e.to_json())).collect();
    let im = import_eden::load_with(&text, &texts).unwrap();
    let ground = im.nodes["ground"];
    let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
    let next = im.tree.to_state().next;
    let mut town =
        sim::walk::town::Town::new(im.tree, ground, sim::links::Doors::new(header, im.rules, next)).unwrap();
    let classes = [Size::Standard, Size::Medium, Size::Large, Size::Giant];
    town.prepare_classes(classes).unwrap();
    let (places, ..) = worldd::places::register(&mut town, &found);
    let body = Id::new(Scope([0xc1; 16]), 1).unwrap();
    let mut out: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for p in &places {
        let stand = p.stand().unwrap();
        let key = format!(
            "{} slot {} point ({},{}) stand ({},{})",
            replica::world_model::show(p.thing),
            p.place.slot,
            p.point.x / 1000,
            p.point.z / 1000,
            stand.x / 1000,
            stand.z / 1000
        );
        for size in classes {
            let build = Build { size, ..Build::STANDARD };
            let floor = town.surfaces_for(size).and_then(|s| s.get(&p.floor));
            let r = floor.map(|f| sim::slots::rise_point(f, p, body, build, &|_| false));
            out.entry(key.clone()).or_default().push(format!("{}: {:?}", size.name(), r.map(|r| r.map(|o| o.map(|q| (q.x / 1000, q.z / 1000))))));
        }
    }
    for (k, v) in out {
        println!("{k}\n    {}", v.join("\n    "));
    }
}
