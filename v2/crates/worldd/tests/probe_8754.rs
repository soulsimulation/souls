//! Temporary probe for #8754 (removed before the pull request): a card table standing in the district's reading hall,
//! turned every way, registered as a start registers it: what moves each stand point, and what a walk to it answers.
use replica::ids::{Id, Scope};
use replica::pose::{Frame, Quat, Vec3};
use replica::rules::json::{self, Value as Json};
use sim::walk::town::in_passage;

fn m(v: Vec3) -> String {
    format!("({:.3},{:.3},{:.3})", v.x as f64 / 1e6, v.y as f64 / 1e6, v.z as f64 / 1e6)
}

fn set(t: &mut Json, key: &str, to: Json) {
    let Json::Obj(kv) = t else { panic!("a thing") };
    match kv.iter_mut().find(|(k, _)| k == key) {
        Some((_, v)) => *v = to,
        None => kv.push((key.to_owned(), to)),
    }
}

fn run(text: &str, (x, z): (i64, i64), yaw: i64) -> String {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let mut out = String::new();
    let mut f = json::parse(text).unwrap();
    let Json::Obj(top) = &mut f else { panic!("facts") };
    let mut table = String::new();
    for (k, v) in top.iter_mut() {
        if let ("things", Json::Arr(a)) = (k.as_str(), v) {
            let t = a.iter_mut().find(|t| t.get("name").and_then(Json::str) == Some("stored-card-table")).unwrap();
            table = t.get("id").and_then(Json::str).unwrap().to_owned();
            set(t, "parent", json::parse("\"e_0c946e80\"").unwrap());
            set(t, "slot", json::parse(r#"{"room":"hall"}"#).unwrap());
            set(t, "pose", json::parse(&format!("[{x},0,{z},{yaw}]")).unwrap());
            set(t, "world", json::parse(&format!("[{},100,{},{yaw}]", 74_000 + x, z - 7_000)).unwrap());
        }
    }
    let entry = json::parse(&std::fs::read_to_string(format!("{root}/content/kinds/games/card_table.json")).unwrap()).unwrap();
    let im = import_eden::load(&f.to_json()).unwrap();
    let (ground, table) = (im.nodes["ground"], im.nodes[&table]);
    let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
    let next = im.tree.to_state().next;
    let doors = sim::links::Doors::new(header, im.rules, next);
    let mut town = sim::walk::town::Town::new(im.tree, ground, doors).unwrap();
    town.set_entry(Vec3::ZERO);
    let buildings = town.buildings.clone();
    let kinds = [("eden:card_table".to_owned(), entry)];
    let (places, ..) = worldd::places::register(&mut town, &kinds);
    let n = town.tree.node(town.tree.handle(table).unwrap()).unwrap();
    let slots = import_eden::body_slots_of(table, n.kind().as_str(), n.fields(), &kinds);
    let solids = format!("{:?}", n.fields().get(&import_eden::F_SOLIDS));
    let view = town.view();
    for p in places.iter().filter(|p| p.thing == table) {
        let s = slots.iter().find(|s| s.slot == p.place.slot).unwrap();
        let y = p.point.y - p.place.height;
        let (_, was, _) = view.on_floor(table, Vec3::new(s.stand.x, 0, s.stand.z)).unwrap();
        let now = p.walk_end().unwrap();
        if out.is_empty() {
            let b = buildings.iter().find(|b| b.floors.contains_key(&p.floor)).unwrap();
            for l in b.links.iter().filter(|l| l.kind == sim::links::Kind::Doorway) {
                out += &format!("DOOR {:?} line {:?} solids {solids}\n", l.ends.iter().flatten().map(|e| (e.floor == p.floor, m(e.a), m(e.b))).collect::<Vec<_>>(), l.line.iter().map(|q| m(*q)).collect::<Vec<_>>());
            }
        }
        let body = view.stand_near(p.floor, Vec3::new(0, y, 2_700_000), 1_300_000, None).and_then(|q| {
            view.surfaces().get(&p.floor)?.place(Id::new(Scope([0x88; 16]), 1).unwrap(), Frame { node: p.floor, slot: None }, q, Quat::IDENTITY).ok()
        });
        let stands = |q: Vec3| view.stand_near(p.floor, q, 1, None).is_some();
        out += &format!(
            "table ({x},{z}) yaw {yaw} slot {} at {}: declared {} stands {} passage {} sealed {} -> {} stands {} passage {} sealed {}; walk {:?}\n",
            s.slot, m(p.point), m(was), stands(was), in_passage(&buildings, &[], ground, p.floor, was), view.sealed(p.floor, was),
            m(now), stands(now), in_passage(&buildings, &[], ground, p.floor, now), view.sealed(p.floor, now),
            body.map(|b| view.walk_end(p.floor, now, skills::form_runner::SIT_REACH, None, None, None, Some(&b)).map(|e| m(e.1))),
        );
    }
    out
}

#[test]
fn probe() {
    let text = std::fs::read_to_string(std::env::var("PROBE_FACTS").unwrap()).unwrap();
    let cases: Vec<_> = (0..24).map(|k| ((-1_400, 3_000), k * 15_000)).collect();
    for part in cases.chunks(8) {
        let outs: Vec<String> = std::thread::scope(|s| {
            let jobs: Vec<_> = part.iter().map(|&(at, yaw)| { let text = &text; s.spawn(move || run(text, at, yaw)) }).collect();
            jobs.into_iter().map(|j| j.join().unwrap_or_else(|_| "panicked\n".into())).collect()
        });
        for o in outs { print!("{o}"); }
    }
}
