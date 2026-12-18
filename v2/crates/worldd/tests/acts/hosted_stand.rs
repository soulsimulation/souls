//! #8529: an act on a thing whose place is no floor but a host (a thing it is placed on, or a body that holds it)
//! walks to its stand point resolved through that host to the floor the host stands on, and is done.
//!
//! - **On a table the town holds** (a table with a walk box, as Eden's showcase tables): the planner carries the
//!   point up its own tree. Done before and after; here so it stays so.
//! - **On a host only the world's tree holds** (a tray set down since the start, no walk box: the town takes only
//!   what changes its ground, #4120): before, `souls:no-way`, "... is on no floor a body walks".
//! - **Held** (in its actor's hand, or another Soul's): the host is a body, which no tree places where it stands.
//!   Before, `souls:no-way`, "[0, 0, 650] mm in <the Soul> is on no floor a body walks" (Eden's dumbbell kit
//!   `take_apart_6kg`, the second every-act sweep).
//!
//! `cargo test -p worldd --test acts hosted_stand -- --nocapture`.
use super::*;

/// The table's top over the floor, and half its width and depth, mm.
const TOP: i64 = 735;
const HALF: [i64; 2] = [585, 385];
/// The thing's stand point: this far before it, µm.
const BEFORE: i64 = 650_000;

/// Where the table stands: 3 m north of the first walker.
fn table_at() -> Vec3 {
    Vec3::new(at1().x, 0, at1().z - 3_000_000)
}

/// Where the tray is set down: 3 m north and 4 m east of the first walker.
fn tray_at() -> Vec3 {
    Vec3::new(at1().x + 4_000_000, 0, at1().z - 3_000_000)
}
fn tray() -> Id {
    id(8529)
}

/// The test world's town with a table on its open ground: one box under its top, as a table's walk boxes block.
fn hall() -> (Town, BTreeMap<String, Id>) {
    let mut facts = parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let Json::Obj(top) = &mut facts else {
        panic!("facts")
    };
    let p = table_at();
    let [hx, hz] = HALF;
    let at = format!("[{}, 0, {}, 0]", p.x / 1000, p.z / 1000);
    let kind = format!(
        r#"{{"ref": "core-table@1", "hash": "{}", "name": "core:table", "form": "point", "layer": "solid",
            "door": false, "mesh": false, "slots": 0}}"#,
        "ab".repeat(32)
    );
    let thing = format!(
        r#"{{"id": "table", "def": "core-table@1", "ref": "core-table@1", "parent": null, "pose": {at}, "world": {at},
            "scale_ppm": 1000000, "name": "table", "solids": [[0, 0, {hx}, {hz}, 0, 0, {TOP}, 0, 0]]}}"#
    );
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", Json::Arr(a)) => a.push(parse(&kind).unwrap()),
            ("things", Json::Arr(a)) => a.push(parse(&thing).unwrap()),
            _ => {}
        }
    }
    town_from(&facts.to_json())
}

/// A thing taken in a hand, whose `strike` walks to its stand point and presses a point on it, and whose `weigh`
/// walks to its stand point and waits.
const ENTRY: &str = r#"{ "format": "souls-entry/1", "kind": "test:vessel", "owner": "thing",
  "geometry": { "bounds_mm": [560, 200, 200] },
  "points": { "stand": { "role": "stand", "at_mm": [0, 0, 650] }, "rim": { "role": "contact", "at_mm": [0, 190, 30] },
    "grip": { "role": "grip", "at_mm": [0, 100, 0] } },
  "forms": { "take": { "who": "anyone", "steps": [{ "step": "take", "move": "press", "at": "grip" }] },
    "strike": { "who": "anyone", "starts": "act",
      "steps": [{ "step": "walk_to", "point": "stand" }, { "step": "move", "move": "press", "at": "rim" }],
      "effects": [] },
    "weigh": { "who": "anyone", "starts": "act",
      "steps": [{ "step": "walk_to", "point": "stand" }, { "step": "wait", "us": 300000 }], "effects": [] } } }"#;

/// The world as built: the two walkers, the table as the town has it, the tray only the world has, and the thing
/// placed by `thing` (its parent and its place there).
fn made(thing: (Id, Vec3)) -> Replica {
    let int =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    let nodes = hall().1;
    let (g, table) = (nodes["ground"], nodes["table"]);
    let (on, mut table_made) = create(table, WALLS, g, table_at());
    if let Change::Create { fields, .. } = &mut table_made {
        let row = Value::Array([0, 0, HALF[0], HALF[1], 0, 0, TOP].map(int).to_vec());
        fields.insert(sim::ground::scene::F_SOLIDS, Value::Array(vec![row]));
    }
    world_of(
        zone_place(),
        vec![
            create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
            create(w1(), WALKER, g, at1()),
            create(w2(), WALKER, g, at2()),
            (on, table_made),
            create(tray(), WALLS, g, tray_at()),
            create(vessel(), VESSEL, thing.0, thing.1),
        ],
    )
}

/// [`made`] served, with the thing's entry.
fn served(tag: &str, thing: (Id, Vec3)) -> (Run, Client, Client) {
    let g = hall().1["ground"];
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        bodies_on(hall().0, g, [(g, at1()), (g, at2())])
    }));
    let mut kinds = entries();
    if let Json::Obj(o) = &mut kinds {
        o.retain(|(k, _)| k != VESSEL);
        o.push((VESSEL.to_owned(), parse(ENTRY).unwrap()));
    }
    serve_world(tag, made(thing), kinds, cfg, Mem::with(Vec::new()))
}

fn flat(p: Vec3, q: Vec3) -> i64 {
    (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt() as i64
}

/// The first walker strikes the thing placed on `host` (standing at `host_at` on the ground) at the height of the
/// table's top: done, and the walker ends on the ground within the walk's reach of the stand point before it.
fn struck_on(tag: &str, host: Id, host_at: Vec3) {
    let on_top = (host, Vec3::new(0, TOP * 1000, 0));
    let (run, mut a, _) = served(tag, on_top);
    let struck = a.act("test:strike", Some(vessel()), BTreeMap::new());
    let words = a.detail().unwrap_or_default();
    let end = at(&run.replay_on(made(on_top)), w1());
    println!("#8529 {tag}: {struck:?}: {words}; body {end:?}");
    run.stop();
    assert!(struck.is_ok(), "{tag}: {struck:?}: {words}");
    let stand = Vec3::new(host_at.x, 0, host_at.z + BEFORE);
    let gap = flat(end, stand);
    assert!(
        gap <= skills::form_runner::REACH,
        "{tag}: {gap} µm from its stand point"
    );
    assert_eq!(end.y, 0, "{tag}: on the ground");
}

#[test]
fn i8529_an_act_on_a_thing_on_a_table_walks_to_the_floor_before_it_and_is_done() {
    struck_on("on-a-table", hall().1["table"], table_at());
}

#[test]
fn i8529_an_act_on_a_thing_on_a_host_only_the_world_holds_walks_to_the_floor_before_it_and_is_done()
{
    struck_on("on-a-tray", tray(), tray_at());
}

#[test]
fn i8529_an_act_on_a_held_thing_walks_to_where_its_holder_stands_and_is_done() {
    let g = hall().1["ground"];
    let beside = (g, Vec3::new(at1().x + 300_000, 0, at1().z));
    let (run, mut a, mut b) = served("held", beside);
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("the take lands");
    let r = run.replay_on(made(beside));
    assert_eq!(parent(&r, vessel()).0, Some(w1()), "held by the first");
    let holder = at(&r, w1());
    let own = a.act("test:weigh", Some(vessel()), BTreeMap::new());
    let own_words = a.detail().unwrap_or_default();
    let stayed = at(&run.replay_on(made(beside)), w1());
    println!("#8529 an act on a thing its actor holds: {own:?}: {own_words}; body {stayed:?}");
    let other = b.act("test:weigh", Some(vessel()), BTreeMap::new());
    let other_words = b.detail().unwrap_or_default();
    let came = at(&run.replay_on(made(beside)), w2());
    println!("#8529 an act on a thing another holds: {other:?}: {other_words}; body {came:?}");
    run.stop();
    assert!(own.is_ok(), "{own:?}: {own_words}");
    assert!(
        flat(stayed, holder) <= skills::route::AT_GOAL,
        "the holder stays where it stands"
    );
    assert!(other.is_ok(), "{other:?}: {other_words}");
    let gap = flat(came, holder);
    assert!(
        gap <= skills::form_runner::REACH,
        "the other came to the holder: {gap} µm from it"
    );
}
