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

/// The party's town, its entries, its table's id and each thing's name in the facts.
type Party = (
    sim::walk::town::Town,
    Vec<(String, Json)>,
    Id,
    BTreeMap<Id, String>,
);

/// The party scene's town, its table's entry given a form that walks to each of `points` (name, `at_mm`) and waits
/// there and `seats` seats more, with the entries and the table's id.
fn party_town(points: &[(&str, &str)], seats: usize) -> Party {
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
    let entry = {
        let n = im.tree.node(im.tree.handle(table).unwrap()).unwrap();
        import_eden::entry_name(n.kind().as_str(), n.fields()).to_owned()
    };
    let (_, e) = found
        .iter_mut()
        .find(|(k, _)| *k == entry)
        .expect("the table's entry");
    for (point, at) in points {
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
    for k in 0..seats {
        // Each seat beside the table, with its own stand point in front of it.
        let x = 500 * k as i64 - 2000;
        let stand = json::parse(&format!(r#"{{"at_mm":[{x},0,1700]}}"#)).unwrap();
        add(e, "points", &format!("seat_{k}_stand"), stand);
        let at = format!("[{x},450,1200]");
        add(
            e,
            "slots",
            &format!("seat_{k}"),
            json::parse(&format!(
                r#"{{"admits":"body","posture":"sit","most":1,"at_mm":{at},"stand":"seat_{k}_stand"}}"#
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
    (town, found, table, names)
}

#[test]
fn a_form_whose_walk_point_no_body_can_reach_is_published_and_refused_by_name() {
    // The table's entry given a point 5 m off on the grass and one 900 m off every ground.
    let (mut town, found, table, names) =
        party_town(&[("grass", "[0,0,5000]"), ("far_off", "[900000,0,0]")], 0);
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

/// #7618: a start judges the places and the walk points on its threads, each with a run of them; on one thread or on
/// eight, the same places in the same order, the same stand points moved and the same walk points no body reaches. The
/// party's places with eight seats more on its table, and eleven walk points on the table, split into several runs.
#[test]
fn places_and_walk_points_are_judged_the_same_on_one_thread_and_on_eight() {
    let points: Vec<(String, String)> = (0..10)
        .map(|k| {
            (
                format!("p{k}"),
                format!("[{},0,{}]", 400 * k, 5000 - 300 * k),
            )
        })
        .chain([("far_off".to_owned(), "[900000,0,0]".to_owned())])
        .collect();
    let points: Vec<(&str, &str)> = points
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    let judged = |threads: usize| {
        let (mut town, found, ..) = party_town(&points, 8);
        let (places, _, _, _, moved) = worldd::places::register_on(&mut town, &found, threads);
        let no_reach = worldd::no_reach::NoReach::of_on(&mut town, &found, threads);
        (places, moved, no_reach.to_json().to_json())
    };
    let (one, eight) = (judged(1), judged(8));
    assert!(one.0.len() >= 9, "{} places", one.0.len());
    assert!(one.2.contains("far_off"), "{}", one.2);
    assert_eq!(format!("{:?}", one.0), format!("{:?}", eight.0));
    assert_eq!((one.1, &one.2), (eight.1, &eight.2));
}

/// #7681: a form that walks a body to a seat and sits it there goes to the seat's place as the start registered it.
/// When the place-classes fact (#7671) says no body class can take any seat of the thing (Eden's sailboat
/// moored out on open water, every seat's landing on the water and no ground within its boarding reach), the form is
/// published `no-place-to-stand` and refused by that name before any walk, never `souls:no-way` after one. Here the
/// party table's entry has only two seats, each stand point 900 m off every ground (and no boarding reach: with one,
/// the start would board them from the grass beside the table, `worldd::places`), and a `board` form that walks to the
/// seat it is given and sits; the benches' seats, on the grass, are reached.
#[test]
fn a_seat_no_body_can_stand_beside_is_published_and_its_form_refused_by_name() {
    let (mut town, mut found, table, names) = party_town(&[], 0);
    let entry = {
        let n = town.tree.node(town.tree.handle(table).unwrap()).unwrap();
        import_eden::entry_name(n.kind().as_str(), n.fields()).to_owned()
    };
    let (_, e) = found.iter_mut().find(|(k, _)| *k == entry).unwrap();
    let Json::Obj(fields) = e else {
        panic!("an entry")
    };
    fields.retain(|(k, _)| k != "slots");
    add(
        e,
        "points",
        "off_shore",
        json::parse(r#"{"at_mm":[900000,0,0]}"#).unwrap(),
    );
    for (k, x) in [("port", -500), ("starboard", 500)] {
        let slot = format!(
            r#"{{"admits":"body","posture":"sit","most":1,"at_mm":[{x},450,-500],"stand":"off_shore"}}"#
        );
        add(e, "slots", k, json::parse(&slot).unwrap());
    }
    add(
        e,
        "forms",
        "board",
        json::parse(
            r#"{"who":"anyone","starts":"act",
                "takes":{"seat":{"type":"slot","select":{"of":"free_slots","in":"this","anchor":"me","order":"nearest","rank":1}}},
                "steps":[{"step":"walk_to","point":{"arg":"seat"}},{"step":"sit","slot":{"arg":"seat"}}]}"#,
        )
        .unwrap(),
    );
    let (places, ..) = worldd::places::register(&mut town, &found);
    let mut no_reach = worldd::no_reach::NoReach::of(&mut town, &found);
    assert!(
        no_reach.get(table, "board").is_none(),
        "a walk to a seat is not a walk to an own point"
    );
    // The place-classes fact says no class can take either seat; the no-reach fact reads it, with no check of its own.
    let classes = worldd::place_classes::PlaceClasses::of(&mut town, &found, &places);
    assert!(
        places
            .iter()
            .filter(|p| p.thing == table)
            .all(|p| classes.none_can(p.thing, p.place.slot))
    );
    no_reach.places_none_take(&town.tree, &found, &places, &classes);
    let board = no_reach
        .get(table, "board")
        .expect("the board form is published");
    assert_eq!(
        (board.point.as_str(), board.why),
        ("seat", worldd::no_reach::NO_PLACE)
    );
    // The party's own join walks to the same seats; the benches' seats are on the grass, and their forms reached.
    assert!(no_reach.get(table, "join_the_party").is_some());
    assert_eq!(
        no_reach.counts(),
        (2, 2, 0),
        "{:?}",
        no_reach.to_json().to_json()
    );
    let r = no_reach.refusal(&town.tree, table, "board").unwrap();
    assert_eq!(r.name, "no-place-to-stand");
    println!("{}: {}", names[&table], r.detail);
}
