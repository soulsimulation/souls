//! #8446: on a served world, a crew of two lifts a long table by its two opposed side holds, by their own intents
//! through a real gateway. Each stands beside its hold, across the table from the other. The table goes straight up
//! from where it lies, never brought to their middle nor turned to the line between them; they walk it, set it down,
//! and a restart mid-carry sets it down where its node is, at its own turn. What the lift refuses, it refuses before
//! the table changes hands: a hand that cannot reach (told where to stand), a thing over it, a destination, a turn.
//!
//! The table is not a rack's part: 2.4 m by 0.9 m and 0.75 m high, held under its top 0.7 m either side of its
//! middle, one hold on each long side, hands 0.2 m either side of each hold. It stands in the yard at (12, -24) m, its
//! length along x. The entry is the test world's own copy of a carried kind, with this geometry and these holds.
use super::grips::{crew_at, serve_again};
use super::*;

/// Where the table stands, µm.
const AT: [i64; 2] = [12_000_000, -24_000_000];
/// Each hold from the table's middle, and where its carrier stands beside it: 450 mm off the table's side.
const HOLD: [i64; 2] = [700_000, 450_000];
const STAND: [i64; 2] = [700_000, 900_000];

/// The test world with the table at [`AT`], and with `over` a fixed box 0.2 m square over the table's middle between
/// those heights, mm.
fn table_world(d: &Path, over: Option<[i64; 2]>) -> String {
    let mut facts = json::parse(&world(d)).unwrap();
    let mut entry = construction("stair_flight.json");
    let json::Value::Obj(fields) = &mut entry else {
        panic!("entry")
    };
    for (key, value) in fields {
        match key.as_str() {
            "geometry" => {
                *value = json::parse(
                    r#"{"bounds_mm":[2400,750,900],"solids_mm":[[0,0,1200,450,0,0,750]]}"#,
                )
                .unwrap()
            }
            "points" => {
                *value = json::parse(
                    r#"{
                "near":{"role":"grip","at_mm":[-700,700,-450],"hand_offsets_mm":[[-200,0,0],[200,0,0]]},
                "far":{"role":"grip","at_mm":[700,700,450],"hand_offsets_mm":[[-200,0,0],[200,0,0]]}
            }"#,
                )
                .unwrap()
            }
            _ => {}
        }
    }
    std::fs::write(d.join("entries/stair_flight.json"), entry.to_json()).unwrap();
    let json::Value::Obj(top) = &mut facts else {
        panic!("facts")
    };
    let hash = replica::encode::to_hex(&replica::ids::sha256(b"side-held-table@1"));
    let shelf = match over {
        Some([y0, y1]) => format!(
            r#",{{"id":"shelf","def":"testworld-box@1","ref":"testworld-box@1","parent":null,
                "pose":[{},0,{},0],"scale_ppm":1000000,"name":"a fixed shelf",
                "solids":[[0,0,100,100,0,{y0},{y1},5,0]]}}"#,
            AT[0] / 1000,
            AT[1] / 1000
        ),
        None => String::new(),
    };
    let extra = format!(
        r#"{{
        "kinds":[{{"ref":"side-held-table@1","hash":"{hash}","name":"mars:stair_flight","form":"point"}}],
        "things":[{{
            "id":"table","def":"side-held-table@1","ref":"side-held-table@1","parent":null,
            "pose":[{},0,{},0],"scale_ppm":1000000,"name":"a long table"
        }}{shelf}]
    }}"#,
        AT[0] / 1000,
        AT[1] / 1000
    );
    let extra = json::parse(&extra).unwrap();
    for (key, rows) in top {
        if let (json::Value::Arr(a), Some(json::Value::Arr(more))) = (rows, extra.get(key)) {
            a.extend_from_slice(more);
        }
    }
    facts.to_json()
}

impl Soul {
    /// [`Soul::act`], a refusal's reason with its detail (the answer's field 8).
    async fn act_detail(
        &mut self,
        verb: &str,
        target: Id,
        parameters: BTreeMap<u64, Value>,
    ) -> Result<(), (String, String)> {
        self.send(verb, target, parameters).await;
        loop {
            let Value::Map(f) = next(&mut self.ws).await else {
                continue;
            };
            let Some(Value::Map(a)) = f.get(&2) else {
                continue;
            };
            if a.get(&2) != Some(&Value::Uint(self.sequence)) {
                continue;
            }
            let text = |k| match a.get(&k) {
                Some(Value::Text(t)) => t.as_str().to_owned(),
                Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                _ => String::new(),
            };
            match a.get(&3) {
                Some(Value::Uint(1)) => return Ok(()),
                Some(Value::Uint(2)) => return Err((text(4), text(8))),
                _ => continue,
            }
        }
    }
}

/// A served table world, two Souls connected and standing in the yard.
struct Yard {
    dir: PathBuf,
    d: PathBuf,
    served: Served,
    souls: Vec<Soul>,
    bodies: [Id; 2],
    ground: Id,
    table: Id,
}

async fn yard(tag: &str, over: Option<[i64; 2]>) -> Yard {
    let d = scratch(tag);
    let facts = table_world(&d, over);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (0, -18), &socket, 2);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let (ground, table) = (im.nodes["ground"], im.nodes["table"]);
    let lineage = im.nodes["world"].scope();
    let (url, tokens) = gateway(&socket, &ids).await;
    let mut souls = vec![
        Soul::connect(&url, ids[0], lineage, &tokens[0]).await,
        Soul::connect(&url, ids[1], lineage, &tokens[1]).await,
    ];
    for (i, soul) in souls.iter_mut().enumerate() {
        soul.act(
            "eden:walk",
            ground,
            point(Vec3::new(2 * i as i64 * M, 0, -18 * M)),
        )
        .await
        .unwrap();
    }
    let bodies = [body_of(&dir, ids[0]), body_of(&dir, ids[1])];
    Yard {
        dir,
        d,
        served,
        souls,
        bodies,
        ground,
        table,
    }
}

/// Where the front and the back stand beside their holds, the front at the table's + end when `sign` is 1, each
/// `across` µm off the table's long axis.
fn beside(sign: i64, across: i64) -> [Vec3; 2] {
    [
        Vec3::new(AT[0] + sign * STAND[0], 0, AT[1] + sign * across),
        Vec3::new(AT[0] - sign * STAND[0], 0, AT[1] - sign * across),
    ]
}

/// Every sample of the carry's node the world wrote, in order.
fn carry_poses(dir: &Path, carry: Id) -> Vec<Pose> {
    effects(dir)
        .into_iter()
        .filter_map(|e| match e.body {
            Body::Changes(rows) => Some(rows),
            _ => None,
        })
        .flatten()
        .filter_map(|row| match row.change {
            Change::Motion(motion) if motion.node == carry => Some(motion.pose),
            _ => None,
        })
        .collect()
}

/// Waits until the world says the carry's lift is over.
async fn lifted(dir: &Path, carry: Id) {
    let end = Instant::now() + Duration::from_secs(30);
    while !effects(dir)
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .any(|ev| {
            ev.name.as_str() == "souls:carry-track"
                && ev.fields.get(&1) == Some(&carry.to_value())
                && matches!(ev.fields.get(&3), Some(Value::Text(t)) if t.as_str() == "souls:lifted")
        })
    {
        assert!(Instant::now() < end, "the lift never ended");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// The table's own pose on the ground with its carry's node at `node`, the table in its slot at `rider`.
fn material(node: Pose, rider: Pose) -> (Vec3, replica::pose::Quat) {
    let at = node
        .position
        .plus(node.orientation.rotate(rider.position).unwrap())
        .unwrap();
    (at, node.orientation.then(rider.orientation).unwrap())
}

/// How far `q` turns the table's length off the x axis, as the sine of the angle, in thousandths.
fn off_axis(q: replica::pose::Quat) -> i64 {
    let v = q.rotate(Vec3::new(1_000_000, 0, 0)).unwrap();
    v.z.abs() / 1000
}

/// From both directions (the front beside the hold at the table's + end, then at its − end): the lift is admitted
/// from 915 mm off the long axis (on main: `carry-grip-out-of-reach`), the table rises straight up where it stands
/// and keeps its turn, the crew walks it 4 m, sets it down, and it rests there on the ground, each carrier still beside its own hold.
#[tokio::test(flavor = "multi_thread")]
async fn side_holds_a_crew_of_two_lifts_walks_and_sets_down_from_both_directions() {
    for sign in [1, -1] {
        let mut y = yard(&format!("side-{}", (sign + 1) / 2), None).await;
        let places = beside(sign, 915_000);
        let carry = crew_at(&mut y.souls, &y.dir, y.ground, &y.bodies, &[0, 1], &places).await;
        still(&y.dir, &y.bodies).await;
        y.souls[0]
            .act(
                "carry:lift",
                carry,
                BTreeMap::from([(1, y.table.to_value())]),
            )
            .await
            .expect("lifted by its side holds");
        lifted(&y.dir, carry).await;
        let moves = moves_of(&y.dir, y.table);
        let [rider] = moves.as_slice() else {
            panic!("one change of hands: {moves:?}")
        };
        assert_eq!(rider.frame.node, carry, "into the crew's slot");
        let rise = carry_poses(&y.dir, carry);
        let (first, last) = (*rise.first().unwrap(), *rise.last().unwrap());
        let (m0, q0) = material(first, *rider);
        println!(
            "side holds, front at its {} end: {} samples, the table from {:?} to {:?}",
            if sign == 1 { "+" } else { "-" },
            rise.len(),
            m0,
            material(last, *rider).0
        );
        assert!(
            (m0.x - AT[0]).abs() <= 2 && (m0.z - AT[1]).abs() <= 2 && m0.y.abs() <= 2,
            "the first sample has the table exactly where it stood: {m0:?}"
        );
        assert!(off_axis(q0) <= 1, "and turned as it stood: {q0:?}");
        for p in &rise {
            // To the micrometre or two an integer turn rounds to.
            assert!(
                (p.position.x - first.position.x).abs() <= 2
                    && (p.position.z - first.position.z).abs() <= 2
                    && p.orientation == first.orientation,
                "straight up: never slid to its carriers' middle, never turned to their line: {p:?}"
            );
            assert!(p.position.y >= first.position.y);
        }
        assert!(
            last.position.y - first.position.y > 300_000,
            "it rose: {} µm",
            last.position.y - first.position.y
        );
        // The front walks 4 m the way it leads; the crew goes with it.
        let to = Vec3::new(places[0].x + sign * 4 * M, 0, places[0].z);
        let walked = y.souls[0]
            .act_detail("eden:walk", y.ground, point(to))
            .await;
        println!(
            "side holds: the walk answered {walked:?}; broke off {:?}",
            broke(&y.dir)
        );
        walked.expect("the front walks it 4 m");
        still(&y.dir, &y.bodies).await;
        y.souls[1]
            .act("carry:set-down", carry, BTreeMap::new())
            .await
            .expect("set down");
        for s in y.souls.iter_mut() {
            s.act("activity:leave", carry, BTreeMap::new())
                .await
                .expect("a leave is always accepted");
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(broke(&y.dir), Vec::<String>::new(), "never broken off");
        let moves = moves_of(&y.dir, y.table);
        let [_, down] = moves.as_slice() else {
            panic!("lifted once and set down once: {moves:?}")
        };
        println!(
            "side holds: set down at {:?} turned {:?}",
            down.position, down.orientation
        );
        assert_eq!(down.frame.node, y.ground, "at rest on the ground");
        assert_eq!(down.position.y, 0, "on the ground, not in it or over it");
        assert!(
            (down.position.x - AT[0] - sign * 4 * M).abs() < M
                && (down.position.z - AT[1]).abs() < M,
            "about 4 m from where it stood, the way its front led: {:?}",
            down.position
        );
        // As they held it: the crew's line swings as it walks and the table with it, each carrier still beside its
        // own hold, within reach of it, where the table rests.
        let at = stood(&y.dir);
        let hold = |sign: i64| {
            let v = down
                .orientation
                .rotate(Vec3::new(sign * HOLD[0], 0, sign * HOLD[1]))
                .unwrap();
            Vec3::new(down.position.x + v.x, 0, down.position.z + v.z)
        };
        for (k, end) in [(0, sign), (1, -sign)] {
            let (b, h) = (at[&y.bodies[k]], hold(end));
            let off = (i128::from(b.x - h.x).pow(2) + i128::from(b.z - h.z).pow(2)).isqrt();
            println!(
                "side holds: carrier {k} stands {} mm from its hold",
                off / 1000
            );
            assert!(off <= 700_000, "carrier {k} is still at its hold: {off} µm");
        }
        drop(y.served);
    }
}

/// What a side lift refuses, each before the table changes hands: carriers on the wrong sides of it (told where to
/// stand), a lift to a destination, and once it is held, a turn. Then a fixed thing over the table that it would rise
/// into; one above its top as it is held does not stop it.
#[tokio::test(flavor = "multi_thread")]
async fn side_holds_refuse_a_hand_out_of_reach_a_destination_a_turn_and_a_thing_over_the_load() {
    let mut y = yard("side-no", None).await;
    // Each across the table from its own hold: 1350 mm from it.
    let wrong = beside(1, -900_000);
    let carry = crew_at(&mut y.souls, &y.dir, y.ground, &y.bodies, &[0, 1], &wrong).await;
    still(&y.dir, &y.bodies).await;
    let lift = BTreeMap::from([(1, y.table.to_value())]);
    let (name, why) = y.souls[0]
        .act_detail("carry:lift", carry, lift.clone())
        .await
        .expect_err("out of reach");
    assert_eq!(name, "carry-grip-out-of-reach");
    println!("side holds, across from its hold: {why}");
    assert!(
        why.contains(&format!(
            "next: stand at ({}, {}) mm",
            (AT[0] + STAND[0]) / 1000,
            (AT[1] + STAND[1]) / 1000
        )),
        "told to stand beside its own hold: {why}"
    );
    assert!(moves_of(&y.dir, y.table).is_empty());
    // Beside their holds.
    let places = beside(1, STAND[1]);
    for (k, p) in places.iter().enumerate() {
        y.souls[k].send("eden:walk", y.ground, point(*p)).await;
    }
    for s in y.souls.iter_mut() {
        s.answer().await.expect("walks beside its hold");
    }
    still(&y.dir, &y.bodies).await;
    let mut to = lift.clone();
    to.insert(
        2,
        Value::Array(vec![int(AT[0] + 9 * M), int(0), int(AT[1])]),
    );
    let got = y.souls[0].act("carry:lift", carry, to).await;
    assert_eq!(got, Err("carry-unproven".to_owned()), "a destination");
    assert!(moves_of(&y.dir, y.table).is_empty());
    y.souls[0]
        .act("carry:lift", carry, lift.clone())
        .await
        .expect("lifted");
    lifted(&y.dir, carry).await;
    let turn = y.souls[0]
        .act_detail(
            "carry:turn",
            carry,
            BTreeMap::from([(3, Value::Array(vec![int(0), int(0), int(M)]))]),
        )
        .await;
    let (name, why) = turn.expect_err("a turn of a load held by its side holds");
    assert_eq!(name, "carry-turn-unproven");
    // Its next step is one this crew can take: it is always measured to the side holds, never to the ends.
    assert!(
        why.ends_with("next: walk it where it goes as it is held, or set it down"),
        "{why}"
    );
    y.souls[1]
        .act("carry:set-down", carry, BTreeMap::new())
        .await
        .expect("set down again");
    drop(y.served);

    // A shelf over the table's middle, 0.9 m to 1.0 m up: the table (0.75 m high) rises into it.
    for (over, stops) in [([900, 1000], true), ([1500, 1600], false)] {
        let mut y = yard(&format!("side-over-{}", over[0]), Some(over)).await;
        let places = beside(1, STAND[1]);
        let carry = crew_at(&mut y.souls, &y.dir, y.ground, &y.bodies, &[0, 1], &places).await;
        still(&y.dir, &y.bodies).await;
        let got = y.souls[0]
            .act(
                "carry:lift",
                carry,
                BTreeMap::from([(1, y.table.to_value())]),
            )
            .await;
        match stops {
            true => {
                assert_eq!(
                    got,
                    Err("carry-load-blocked".to_owned()),
                    "a shelf at {over:?}"
                );
                assert!(
                    moves_of(&y.dir, y.table).is_empty(),
                    "nothing changed hands"
                );
                assert!(carry_poses(&y.dir, carry).is_empty(), "nothing moved");
            }
            false => {
                got.expect("a shelf above its top as it is held is not in its way");
            }
        }
        drop(y.served);
    }
}

/// A restart mid-carry: the world sets the table down where its node is, at its own turn, at rest on the ground.
#[tokio::test(flavor = "multi_thread")]
async fn side_holds_a_restart_mid_carry_sets_the_load_down_where_its_node_is_at_its_own_turn() {
    let mut y = yard("side-re", None).await;
    let places = beside(1, STAND[1]);
    let carry = crew_at(&mut y.souls, &y.dir, y.ground, &y.bodies, &[0, 1], &places).await;
    still(&y.dir, &y.bodies).await;
    y.souls[0]
        .act(
            "carry:lift",
            carry,
            BTreeMap::from([(1, y.table.to_value())]),
        )
        .await
        .expect("lifted");
    lifted(&y.dir, carry).await;
    let east = |p: Vec3| Vec3::new(p.x + 8 * M, 0, p.z);
    y.souls[0]
        .send("eden:walk", y.ground, point(east(places[0])))
        .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    drop(y.served);
    let rider = moves_of(&y.dir, y.table)[0];
    let node = *carry_poses(&y.dir, carry).last().unwrap();
    let (held, turned) = material(node, rider);
    println!("side holds: stopped with the table at {held:?} turned {turned:?}");
    let served = serve_again(&y.dir, &y.d.join("s2"));
    served.line("listening ", 180);
    let end = Instant::now() + Duration::from_secs(60);
    let down = loop {
        if let [_, down] = moves_of(&y.dir, y.table).as_slice() {
            break *down;
        }
        assert!(Instant::now() < end, "never set down after the restart");
        tokio::time::sleep(Duration::from_millis(200)).await;
    };
    println!(
        "side holds: after the restart, set down at {:?} turned {:?}",
        down.position, down.orientation
    );
    assert_eq!(
        broke(&y.dir).last().map(String::as_str),
        Some("souls:world-restarted")
    );
    assert_eq!(down.frame.node, y.ground);
    assert_eq!(down.position.y, 0, "at rest on the ground");
    assert!(
        (down.position.x - held.x).abs() <= 2_000 && (down.position.z - held.z).abs() <= 2_000,
        "straight down from where its node was: {:?} from {held:?}",
        down.position
    );
    let d = |a: replica::pose::Quat| a.rotate(Vec3::new(1_000_000, 0, 0)).unwrap();
    let (a, b) = (d(down.orientation), d(turned));
    assert!(
        (a.x - b.x).abs() <= 2_000 && (a.z - b.z).abs() <= 2_000,
        "at its own turn: {:?}, held {turned:?}",
        down.orientation
    );
    assert!(held.x > AT[0] + 500_000, "it had been walked: {held:?}");
    drop(served);
}
