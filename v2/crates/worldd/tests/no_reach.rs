//! #7365: the walk points no body reaches, as `worldd serve` works them out at its start
//! ([`worldd::no_reach::NoReach::of`]), on a real scene: join-once's party (`tests/fixtures/party-benches.facts.json`,
//! as `tests/class_seats.rs` reads it), its table's entry given two forms more, one walking to a point on the open
//! grass and one to a point far off every ground. Only the second is published, `no-place-to-stand`; the act reads
//! the same fact and refuses it by that name. `cargo test -p worldd --test no_reach` from `v2/`.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use replica::ids::Id;
use replica::kinds::sizes::Size;
use replica::rules::json::{self, Value as Json};

/// The party table's id in the facts.
const TABLE: &str = "e_5f056e19";

/// The party scene's facts, its one flat tile given its heights (all 0), as `tests/class_seats.rs` makes them.
fn party_facts() -> String {
    let path = format!(
        "{}/tests/fixtures/party-benches.facts.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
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

fn entries(dir: &Path, out: &mut Vec<(String, Json)>) {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            entries(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            let Ok(v) = json::parse(&std::fs::read_to_string(&p).unwrap()) else {
                continue;
            };
            if v.get("format").and_then(Json::str) == Some("souls-entry/1")
                && let Some(k) = v.get("kind").and_then(Json::str)
            {
                out.push((k.to_owned(), v.clone()));
            }
        }
    }
}

/// Adds `(name, value)` to the object at `key` of `entry`, making the object when there is none.
fn add(entry: &mut Json, key: &str, name: &str, value: Json) {
    let Json::Obj(fields) = entry else {
        panic!("an entry")
    };
    if !fields.iter().any(|(k, _)| k == key) {
        fields.push((key.to_owned(), Json::Obj(Vec::new())));
    }
    let Some((_, Json::Obj(o))) = fields.iter_mut().find(|(k, _)| k == key) else {
        panic!("{key} is an object")
    };
    o.push((name.to_owned(), value));
}

#[test]
fn a_form_whose_walk_point_no_body_can_reach_is_published_and_refused_by_name() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = party_facts();
    let mut found = Vec::new();
    entries(Path::new(&format!("{root}/content/kinds")), &mut found);
    let texts: Vec<(String, String)> = found
        .iter()
        .map(|(k, e)| (k.clone(), e.to_json()))
        .collect();
    let im = import_eden::load_with(&text, &texts).unwrap();
    let names: BTreeMap<Id, String> = im.nodes.iter().map(|(k, v)| (*v, k.clone())).collect();
    let table = im.nodes[TABLE];
    let ground = im.nodes["ground"];
    let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
    let next = im.tree.to_state().next;
    // The table's entry, as the tree names it, given a point 5 m off on the grass and one 900 m off every ground, and a
    // form that walks to each and waits there.
    let entry = {
        let n = im.tree.node(im.tree.handle(table).unwrap()).unwrap();
        import_eden::entry_name(n.kind().as_str(), n.fields()).to_owned()
    };
    let (_, e) = found
        .iter_mut()
        .find(|(k, _)| *k == entry)
        .expect("the table's entry");
    for (point, at) in [("grass", "[0,0,5000]"), ("far_off", "[900000,0,0]")] {
        add(
            e,
            "points",
            point,
            json::parse(&format!(r#"{{"at_mm":{at}}}"#)).unwrap(),
        );
        add(
            e,
            "forms",
            &format!("walk_{point}"),
            json::parse(&format!(
                r#"{{"who":"anyone","starts":"act","steps":[{{"step":"walk_to","point":"{point}"}},{{"step":"wait","ms":100}}]}}"#
            ))
            .unwrap(),
        );
    }
    let mut town = sim::walk::town::Town::new(
        im.tree,
        ground,
        sim::links::Doors::new(header, im.rules, next),
    )
    .unwrap();
    town.prepare_classes([Size::Standard]).unwrap();
    let _ = worldd::places::register(&mut town, &found);
    let no_reach = worldd::no_reach::NoReach::of(&mut town, &found);
    let listed: Vec<String> = no_reach
        .to_json()
        .get("uses")
        .and_then(Json::arr)
        .unwrap()
        .iter()
        .map(|u| u.to_json())
        .collect();
    println!("{} uses no body reaches: {listed:?}", listed.len());
    let far = no_reach
        .get(table, "walk_far_off")
        .expect("the far point is published");
    assert_eq!(
        (far.point.as_str(), far.why),
        ("far_off", worldd::no_reach::NO_PLACE)
    );
    assert!(
        no_reach.get(table, "walk_grass").is_none(),
        "a point on the open grass is reached"
    );
    // Nothing else of the scene: every other thing's walk points are reached.
    assert_eq!(no_reach.counts(), (1, 1, 0), "{listed:?}");
    let r = no_reach.refusal(&town.tree, table, "walk_far_off").unwrap();
    assert_eq!(r.name, "no-place-to-stand");
    println!("{}: {}", names[&table], r.detail);
}
