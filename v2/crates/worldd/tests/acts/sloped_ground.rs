//! #8187: the place to stand an `out-of-reach` names on ground as steep as a body walks ([`sim::ground::STEEP`], 30°).
//! A walk to it ends up to 0.3 m short of it (`skills::route::AT_GOAL`), so up to 17 cm lower or higher: the act is
//! done from there all the same, with the walk up the slope, down it and across it. The thing is a wall with one side
//! free and points near the highest, or down the slope the lowest, a hand reaches, where the height counts in the reach.
//!
//! `cargo test -p worldd --test acts sloped_ground -- --nocapture`.
use super::*;

/// Where the slope begins, and its rise over run, parts per million: just under the steepest a body stands on.
const FOOT: i64 = 64_000_000;
const RISE: i64 = 577_000;

/// A wall on the slope and how a walker comes to it: 3 m off on its free side.
#[derive(Clone, Copy)]
struct Wall {
    way: &'static str,
    /// Its box, its middle and half sizes, and its points' x and z, 30 mm off its middle to the free side, mm.
    solid: [i64; 4],
    side: [i64; 2],
    /// Where the walker starts, from the wall, m.
    start: [i64; 2],
    /// Its points' heights over its foot, mm.
    heights: [i64; 6],
}

fn on_slope(x: i64, z: i64) -> Vec3 {
    let y = i128::from(x - FOOT) * i128::from(RISE) / 1_000_000;
    Vec3::new(x, i64::try_from(y).unwrap(), z)
}

/// The test world's town with terrain, flat west of [`FOOT`] and rising east of it, and `wall` on the slope.
fn hillside(wall: Wall) -> (Town, BTreeMap<String, Id>) {
    let mut facts = parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let Json::Obj(top) = &mut facts else {
        panic!("facts")
    };
    let p = wall_at();
    let [cx, cz, hx, hz] = wall.solid;
    let at = format!("[{}, {}, {}, 0]", p.x / 1000, p.y / 1000, p.z / 1000);
    let kind = format!(
        r#"{{"ref": "core-wall@1", "hash": "{}", "name": "core:wall", "form": "point", "layer": "solid",
            "door": false, "mesh": false, "slots": 0}}"#,
        "ab".repeat(32)
    );
    let thing = format!(
        r#"{{"id": "wall", "def": "core-wall@1", "ref": "core-wall@1", "parent": null, "pose": {at}, "world": {at},
            "scale_ppm": 1000000, "name": "wall", "solids": [[{cx}, {cz}, {hx}, {hz}, 0, -1500, 1600, 1, 0]]}}"#
    );
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", Json::Arr(a)) => a.push(parse(&kind).unwrap()),
            ("things", Json::Arr(a)) => a.push(parse(&thing).unwrap()),
            _ => {}
        }
    }
    // Tiles 64 m a side, one cell each: four heights (little-endian i32 mm) in base64, 0 all over, or 0 at the tile's
    // west side and 36,928 mm at its east.
    let tiles: Vec<String> = (-2..=1)
        .flat_map(|x| (-2..=1).map(move |z| (x, z)))
        .map(|(x, z)| {
            let heights = if x == 1 {
                "AAAAAECQAAAAAAAAQJAAAA=="
            } else {
                "AAAAAAAAAAAAAAAAAAAAAA=="
            };
            format!(r#"{{"tx": {x}, "tz": {z}, "heights": "{heights}", "classes": "AA=="}}"#)
        })
        .collect();
    top.push((
        "ground".into(),
        parse(&format!(
            r#"{{"tileM": 64, "tiles": [{}]}}"#,
            tiles.join(",")
        ))
        .unwrap(),
    ));
    town_from(&facts.to_json())
}

/// The wall's place on the slope.
fn wall_at() -> Vec3 {
    on_slope(90_000_000, 10_000_000)
}

/// A walker born by `wall` presses each of its points where it stands: each refusal that names a place is followed
/// there, and the press is done from it.
fn pressed_from_the_places_named(wall: Wall) {
    let int =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    let nodes = hillside(wall).1;
    let Wall {
        way,
        side: [sx, sz],
        start: [dx, dz],
        ..
    } = wall;
    let (g, it) = (nodes["ground"], nodes["wall"]);
    let (on, mut wall_made) = create(it, WALLS, g, wall_at());
    if let Change::Create { fields, .. } = &mut wall_made {
        let [cx, cz, hx, hz] = wall.solid;
        let row = Value::Array([cx, cz, hx, hz, 0, -1_500, 1_600].map(int).to_vec());
        fields.insert(sim::ground::scene::F_SOLIDS, Value::Array(vec![row]));
    }
    let named = |f: &dyn Fn(i64) -> String| wall.heights.map(f).join(", ");
    let entry = parse(&format!(
        r#"{{ "format": "souls-entry/1", "kind": "test:walls", "owner": "thing", "points": {{ {} }}, "forms": {{ {} }} }}"#,
        named(&|h| format!(r#""p{h}": {{ "role": "contact", "at_mm": [{sx}, {h}, {sz}] }}"#)),
        named(&|h| format!(
            r#""press_{h}": {{ "who": "anyone", "starts": "act",
                "steps": [{{ "step": "move", "move": "press", "at": "p{h}", "from": "here" }}], "effects": [] }}"#
        )),
    ))
    .unwrap();
    let mut failed = Vec::new();
    let mut told = 0;
    let p = wall_at();
    let start = on_slope(p.x + dx * 1_000_000, p.z + dz * 1_000_000);
    let other = on_slope(p.x, p.z - 12_000_000);
    let world = world_of(
        zone_place(),
        vec![
            create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
            create(w1(), WALKER, g, start),
            create(w2(), WALKER, g, other),
            (on, wall_made),
        ],
    );
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        bodies_on(hillside(wall).0, g, [(g, start), (g, other)])
    }));
    let mut kinds = entries();
    if let Json::Obj(o) = &mut kinds {
        o.retain(|(k, _)| k != WALLS);
        o.push((WALLS.to_owned(), entry.clone()));
        o.push(("core:wall".to_owned(), entry));
    }
    let (run, mut a, _) = serve_world(
        &format!("slope{dx}{dz}"),
        world,
        kinds,
        cfg,
        Mem::with(Vec::new()),
    );
    for h in wall.heights {
        a.act("test:walk", Some(g), point(start)).expect("back");
        let act = format!("test:press_{h}");
        let refused = a.act(&act, Some(it), BTreeMap::new());
        let words = a.detail().unwrap_or_default();
        println!("#8187 {way}, point {h} mm up: {refused:?}: {words}");
        assert_eq!(refused, Err("out-of-reach".to_owned()));
        let Some((_, place)) = words.rsplit_once("; next: stand at (") else {
            continue;
        };
        told += 1;
        let (x, z) = place
            .strip_suffix(") mm")
            .and_then(|p| p.split_once(", "))
            .map(|(x, z)| (x.parse::<i64>().unwrap(), z.parse::<i64>().unwrap()))
            .expect("x and z");
        let walked = a.act(
            "test:walk",
            Some(g),
            point(Vec3::new(x * 1000, 0, z * 1000)),
        );
        let done = a.act(&act, Some(it), BTreeMap::new());
        println!("  walked {walked:?}, then {done:?} {:?}", a.detail());
        if walked.is_err() || done.is_err() {
            failed.push(format!(
                "{way}, {h} mm: {walked:?}, {done:?}: {:?}",
                a.detail()
            ));
        }
    }
    run.stop();
    assert!(told >= 2, "places named: {told}");
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
fn i8187_a_place_named_up_a_steep_slope_is_walked_to_and_the_act_done_from_there() {
    pressed_from_the_places_named(Wall {
        way: "from below",
        solid: [385, 0, 515, 1_000],
        side: [-30, 0],
        start: [-3, 0],
        heights: [1_700, 1_800, 1_880, 1_920, 1_940, 1_959],
    });
}

#[test]
fn i8187_a_place_named_down_a_steep_slope_is_walked_to_and_the_act_done_from_there() {
    pressed_from_the_places_named(Wall {
        way: "from above",
        solid: [-385, 0, 515, 1_000],
        side: [30, 0],
        start: [3, 0],
        heights: [-800, -950, -1_020, -1_060, -1_080, -1_099],
    });
}

#[test]
fn i8187_a_place_named_across_a_steep_slope_is_walked_to_and_the_act_done_from_there() {
    pressed_from_the_places_named(Wall {
        way: "across",
        solid: [0, 385, 1_000, 515],
        side: [0, -30],
        start: [0, -3],
        heights: [1_900, 2_100, 2_160, 2_200, 2_220, 2_240],
    });
}
