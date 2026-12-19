//! Temporary (#8754): every place of the worlds in `DUMP_FACTS` (a comma list), as a start registers them, one a line.
use replica::pose::Vec3;
use replica::rules::json::{self, Value as Json};
use std::path::Path;

fn entries(dir: &Path, out: &mut Vec<(String, Json)>) {
    let mut paths: Vec<_> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            entries(&p, out);
        } else if p.extension().is_some_and(|e| e == "json") {
            let v = json::parse(&std::fs::read_to_string(&p).unwrap()).unwrap();
            if v.get("format").and_then(Json::str) == Some("souls-entry/1")
                && let Some(kind) = v.get("kind").and_then(Json::str)
            {
                out.push((kind.to_owned(), v.clone()));
            }
        }
    }
}

#[test]
fn dump() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let out = std::env::var("DUMP_OUT").unwrap();
    for path in std::env::var("DUMP_FACTS").unwrap().split(',') {
        let text = std::fs::read_to_string(path).unwrap();
        let mut found = Vec::new();
        entries(Path::new(&format!("{root}/content/kinds")), &mut found);
        let im = import_eden::load(&text).unwrap();
        let _ = import_eden::clear_stand_points(&im, &mut found);
        let ground = im.nodes["ground"];
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let next = im.tree.to_state().next;
        let doors = sim::links::Doors::new(header, im.rules, next);
        let mut town = sim::walk::town::Town::new(im.tree, ground, doors).unwrap();
        town.set_entry(Vec3::ZERO);
        let buildings = town.buildings.clone();
        let (places, _, _, _, moved) = worldd::places::register(&mut town, &found);
        let name = Path::new(path).file_stem().unwrap().to_string_lossy().into_owned();
        let (mut lines, mut judged) = (String::new(), String::new());
        for p in &places {
            let passage = p.walk_end().is_ok_and(|e| sim::walk::town::in_passage(&buildings, &[], ground, p.floor, e));
            lines += &format!("passage={passage} {p:?}\n");
            let v = town.view();
            if let Ok(e) = p.walk_end() {
                let ok = v.stand_near(p.floor, e, 1, None).is_some() && !v.sealed(p.floor, e);
                judged += &format!("{:?} {} stands={ok} passage={passage} at {e:?}\n", p.thing.counter(), p.place.slot);
            }
        }
        println!("{name}: {} places, {moved} moved", places.len());
        std::fs::write(format!("{out}/{name}.places"), lines).unwrap();
        std::fs::write(format!("{out}-judged-{name}.txt"), judged).unwrap();
    }
}
