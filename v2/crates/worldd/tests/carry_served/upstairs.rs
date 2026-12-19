//! #8766: on a served world, two Souls carry a beam up a stair from one storey of a building to the next, through a
//! doorway in a wall upstairs, over the place where a wall stands on the storey below, and set it down there, by
//! their own intents through a real gateway. Each step of the load is checked against the boxes of the storey its
//! carriers stand on: the reading that measured a floor's boxes from the building's origin stopped this load upstairs
//! at the wall downstairs (`souls:carry-blocked`), and would have let it through the wall upstairs.
//!
//! The building stands on N2's test world's open ground south of the yard: a deck 0.53 m up, 18 m by 8 m, reached by
//! an outside stair at its west end; a second storey 3 m above it, round the well of a straight stair 1.2 m wide that
//! climbs east along the building's middle line; upstairs a wall across the way 2 m east of the building's origin
//! with a doorway 1.2 m wide on the middle line; on the deck a wall 3 m long across the same line, 4 m east. The beam
//! lies on the deck along the middle line, west of the stair's foot.

use super::*;

/// The building's origin on the open ground, mm.
const AT: [i64; 2] = [40_000, -60_000];
const DECK: i64 = 530;
const UPPER: i64 = 3_530;

fn upstairs_world(d: &Path) -> String {
    let mut f = json::parse(&world(d)).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    let nums = |v: &[i64]| json::Value::Arr(v.iter().copied().map(num).collect());
    let obj = |rows: Vec<(&str, json::Value)>| {
        json::Value::Obj(rows.into_iter().map(|(k, v)| (k.to_owned(), v)).collect())
    };
    let poly = |x0: i64, z0: i64, x1: i64, z1: i64| {
        json::Value::Arr(vec![
            nums(&[x0, z0]),
            nums(&[x1, z0]),
            nums(&[x1, z1]),
            nums(&[x0, z1]),
        ])
    };
    let floor = |level: i64, y: i64, p: json::Value| {
        obj(vec![("level", num(level)), ("y", num(y)), ("polygon", p)])
    };
    let stair = |id: &str, from: i64, to: i64, x0: i64, x1: i64, y0: i64, y1: i64| {
        obj(vec![
            ("id", json::Value::s(id)),
            ("kind", json::Value::s("stairs")),
            ("from", num(from)),
            ("to", num(to)),
            (
                "path",
                json::Value::Arr(vec![nums(&[x0, 0]), nums(&[x1, 0])]),
            ),
            ("width", num(1_200)),
            ("y0", num(y0)),
            ("y1", num(y1)),
        ])
    };
    let part = |id: &str, def: &str, pose: [i64; 4], solids: Option<[i64; 4]>| {
        let mut rows = vec![
            ("id", json::Value::s(id)),
            ("def", json::Value::s(def)),
            ("ref", json::Value::s(def)),
            ("parent", json::Value::s("upstairs-building")),
            ("pose", nums(&pose)),
            ("scale_ppm", num(1_000_000)),
            ("name", json::Value::s(id)),
        ];
        if let Some([cx, cz, hx, hz]) = solids {
            rows.push((
                "solids",
                json::Value::Arr(vec![nums(&[cx, cz, hx, hz, 0, 0, 2_400, 5, 0])]),
            ));
        }
        obj(rows)
    };
    for (k, v) in top.iter_mut() {
        if let ("things", json::Value::Arr(a)) = (k.as_str(), v) {
            a.push(obj(vec![
                ("id", json::Value::s("upstairs-building")),
                ("def", json::Value::s("testworld-box@1")),
                ("ref", json::Value::s("testworld-box@1")),
                ("parent", json::Value::Null),
                ("pose", nums(&[AT[0], 0, AT[1], 0])),
                ("scale_ppm", num(1_000_000)),
                ("name", json::Value::s("a building of two storeys")),
                (
                    "floors",
                    json::Value::Arr(vec![
                        floor(1, DECK, poly(-12_000, -4_000, 6_000, 4_000)),
                        // The upper storey round the stair's well.
                        floor(2, UPPER, poly(-12_000, -4_000, 6_000, -600)),
                        floor(2, UPPER, poly(-12_000, 600, 6_000, 4_000)),
                        floor(2, UPPER, poly(-500, -600, 6_000, 600)),
                    ]),
                ),
                (
                    "stairs",
                    json::Value::Arr(vec![
                        stair("outside", 0, 1, -14_000, -12_000, 0, DECK),
                        stair("inside", 1, 2, -5_000, -500, DECK, UPPER),
                    ]),
                ),
            ]));
            // The beam on the deck, its length (its own z) along the building's x: a thing at the root, which the
            // import puts on the floor it stands on.
            a.push(obj(vec![
                ("id", json::Value::s("upstairs-beam")),
                ("def", json::Value::s("testworld-rack-beam@1")),
                ("ref", json::Value::s("testworld-rack-beam@1")),
                ("parent", json::Value::Null),
                ("pose", nums(&[AT[0] - 8_500, DECK, AT[1], 90_000])),
                ("scale_ppm", num(1_000_000)),
                ("name", json::Value::s("a beam on the deck")),
            ]));
            // Upstairs: the wall across the way, either side of its doorway.
            for (id, z) in [("upper-wall-north", 2_300), ("upper-wall-south", -2_300)] {
                a.push(part(
                    id,
                    "testworld-box@1",
                    [2_000, UPPER, z, 0],
                    Some([0, 0, 100, 1_700]),
                ));
            }
            // On the deck: a wall across the middle line, under where the load is set down upstairs.
            a.push(part(
                "deck-wall",
                "testworld-box@1",
                [4_000, DECK, 0, 0],
                Some([0, 0, 100, 1_500]),
            ));
        }
    }
    f.to_json()
}

#[tokio::test(flavor = "multi_thread")]
async fn upstairs_a_crew_carries_a_beam_up_a_stair_through_a_doorway_and_sets_it_down() {
    let d = scratch("cupstairs");
    let facts = upstairs_world(&d);
    let socket = d.join("s");
    // Born on the open ground west of the outside stair's foot.
    let born = (AT[0] / 1000 - 17, AT[1] / 1000);
    let (dir, souls, served) = seed_and_serve(&d, &facts, born, &socket, 2);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let mut names: Vec<&String> = im
        .nodes
        .keys()
        .filter(|k| k.contains("upstairs") || k.contains("wall"))
        .collect();
    names.sort();
    println!("upstairs: nodes {names:?}");
    // The carry is offered on the open ground, as every carry is (a floor admits no activity): its own ground is the
    // floor its carriers stand on at the lift.
    let ground = im.nodes["ground"];
    let (deck, upper, beam) = (
        im.nodes["upstairs-building/floor-1"],
        im.nodes["upstairs-building/floor-2"],
        im.nodes["upstairs-beam"],
    );
    let lineage = im.nodes["world"].scope();
    let (url, tokens) = gateway(&socket, &souls).await;
    let mut a = Soul::connect(&url, souls[0], lineage, &tokens[0]).await;
    let mut b = Soul::connect(&url, souls[1], lineage, &tokens[1]).await;
    let entry = construction("rack_beam.json");
    let [back, front] = Load::of(&entry).unwrap().places();
    let on = |x: i64, y: i64| point(Vec3::new(x, y * 1000, 0));

    // To the beam's ends on the deck, Soul 1 at its east end.
    a.send("eden:walk", deck, on(-8_500_000 + front, DECK))
        .await;
    b.send("eden:walk", deck, on(-8_500_000 + back, DECK)).await;
    let (wa, wb) = (a.answer().await, b.answer().await);
    wa.expect("Soul 1 walks up onto the deck to the beam's east end");
    wb.expect("Soul 2 walks up onto the deck to the beam's west end");
    let partner = body_of(&dir, b.id);
    let offered = a
        .act(
            "activity:offer",
            ground,
            BTreeMap::from([
                (1, carry_kind(&dir)),
                (2, Value::Text(Name::new(FRONT).unwrap())),
                (3, Value::Array(vec![partner.to_value()])),
            ]),
        )
        .await
        .expect("the carry offered");
    let carry = carry_made(&dir, &offered);
    b.act("activity:accept", carry, BTreeMap::new())
        .await
        .expect("Soul 2 accepts, and the carry starts");
    a.act("carry:lift", carry, BTreeMap::from([(1, beam.to_value())]))
        .await
        .expect("lifted from the deck");

    // Up the stair, through the doorway upstairs (2 m east) and on to 4.5 m east: over the deck's wall.
    a.send("eden:walk", upper, on(4_500_000 + front, UPPER))
        .await;
    b.send("eden:walk", upper, on(4_500_000 + back, UPPER))
        .await;
    let (wa, wb) = (a.answer().await, b.answer().await);
    println!(
        "upstairs: the walks up answered {wa:?} and {wb:?}; broke off: {:?}",
        broke(&dir)
    );
    wa.expect("the front carries it upstairs and through the doorway");
    wb.expect("the back carries it upstairs and through the doorway");
    b.act("carry:set-down", carry, BTreeMap::new())
        .await
        .expect("set down upstairs");
    for s in [&mut a, &mut b] {
        s.act("activity:leave", carry, BTreeMap::new())
            .await
            .expect("a leave is always accepted");
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    drop(served);

    assert_eq!(
        broke(&dir),
        Vec::<String>::new(),
        "the world never broke it off"
    );
    let moved = moves_of(&dir, beam);
    let [lift, down] = &moved[..] else {
        panic!("lifted once and set down once: {moved:?}")
    };
    assert_eq!(lift.frame.node, carry, "lifted into the carry");
    println!(
        "upstairs: set down at {:?} on {:?}",
        down.position, down.frame.node
    );
    assert!(
        down.frame.node == upper || down.frame.node == deck,
        "set down on a floor of the building: {down:?}"
    );
    assert!(
        (4_000_000..=5_000_000).contains(&down.position.x) && down.position.z.abs() < 300_000,
        "past the doorway, over the deck's wall: {down:?}"
    );
    assert!(
        (UPPER * 1000..=UPPER * 1000 + 150_000).contains(&down.position.y),
        "at rest on the upper storey: {down:?}"
    );
    println!(
        "#8766: a served world's crew carried a beam from the deck up the stair, through the doorway upstairs and over \
         the deck's wall, and set it down on the upper storey"
    );
}
