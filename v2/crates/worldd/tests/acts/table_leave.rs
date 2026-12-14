//! #8297: a player who leaves content's card table (`content/kinds/games/card_table.json`, read as written, as
//! `test:wheel`, its hand a `test:can`) without its `leave`, on a served world (lockstep, 50 ms a tick). Three Souls sit
//! in, each dealt a hand; a round is dealt and four cards are played, the last by the first player, so its card is on
//! top and the pile is full. It then stands up by the body's own rise (and walks off), or by taking a cup from the
//! ground (a form of another thing, which walks it there): in the tick it leaves its seat its hand is taken back and `top` goes to the next player, who takes the pile; a new round is dealt, and the one who left sits
//! in again with its hands free. Before, it kept its hand, `top` was only taken down and the round stuck: `play_card`
//! refused (the pile full) and `deal` refused (the turn held).
//! `cargo test -p worldd --test acts table_leave -- --nocapture`.
use super::*;

/// The table's hands `body` holds (things of the can's kind), by id.
fn held_by(r: &Replica, body: Id) -> Vec<Id> {
    let t = r.tree();
    let h = t.handle(body).expect("the body");
    let hand = fullname(CAN);
    t.children(h)
        .unwrap_or(&[])
        .iter()
        .filter_map(|c| t.node(*c))
        .filter(|n| n.kind().as_str() == hand)
        .map(|n| n.id())
        .collect()
}

#[test]
fn i8297_a_player_who_rises_or_takes_a_thing_elsewhere_gives_its_hand_back_and_passes_the_card_on_top()
 {
    for how in ["rise", "take"] {
        leaves_by(how);
    }
}

fn leaves_by(how: &str) {
    const TABLE: &str = include_str!("../../../../../content/kinds/games/card_table.json");
    let label = format!("leaves by {how}");
    let member = |k: usize| id(720 + k as u64);
    let table = wheel();
    let table_at = Vec3::new(sofa_at().x, 0, sofa_at().z + 4_000_000);
    let at = move |k: usize| match k {
        0 => Vec3::new(table_at.x, 0, table_at.z - 2_500_000),
        1 => Vec3::new(table_at.x + 2_500_000, 0, table_at.z),
        _ => Vec3::new(table_at.x, 0, table_at.z + 2_500_000),
    };
    let hand = fullname(CAN);
    let entry = parse(
        &TABLE
            .replace("\"eden:card_table\"", "\"test:wheel\"")
            .replace(", \"set\": [{\"field\": \"cards\", \"to\": 5}]", "")
            .replace("\"eden:table_hand\"", &format!("\"{hand}\"")),
    )
    .unwrap();
    let Json::Obj(mut rules) = entries() else {
        unreachable!()
    };
    for (kind, e) in &mut rules {
        if kind == WHEEL {
            *e = entry.clone();
        }
    }
    let g = ground();
    let mut built = vec![
        create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
        create(table, WHEEL, g, table_at),
    ];
    for k in 0..3 {
        built.push(create(member(k), WALKER, g, at(k)));
    }
    // A cup on the ground 3 m beyond the first player's start.
    built.push(create(
        vessel(),
        VESSEL,
        g,
        Vec3::new(table_at.x - 1_000_000, 0, table_at.z - 3_500_000),
    ));
    let initial = world_of(zone_place(), built);
    let store = Mem::with(Vec::new());
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        let (town, ground) = town();
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let mut placed = Vec::new();
        for k in 0..3 {
            placed.push(town.surfaces[&ground].place(member(k), frame, at(k), Quat::IDENTITY)?);
        }
        let mut b = Bodies::new(town, 50_000)?;
        for p in placed {
            b.add_body(humanoid(), p)?;
        }
        // The table's four seats (north, east, south, west: slots 1 to 4), as a served world registers them.
        for (slot, dx, dz) in [
            (1, 0, -620_000),
            (2, 620_000, 0),
            (3, 0, 620_000),
            (4, -620_000, 0),
        ] {
            b.add_place(sim::slots::PlaceAt {
                thing: table,
                place: replica::moves::Place {
                    slot,
                    height: 460_000,
                    stand: [0, 640_000],
                },
                point: Vec3::new(table_at.x + dx, 460_000, table_at.z + dz),
                facing: Quat::IDENTITY,
                floor: ground,
                more: Vec::new(),
                turns: Vec::new(),
            })?;
        }
        Ok(b)
    }));
    cfg.engine = Some((tree_rules(), Vec::new()));
    let world = answers::start(
        initial.frozen(),
        Rules {
            kinds: Json::Obj(rules).into(),
            moves: Json::Obj(Vec::new()),
        },
        store.clone(),
        cfg,
    )
    .expect("the world starts");
    // One intent arriving at `tick`, the world run to `to`: its final answer.
    let one = |bytes: Vec<u8>, tick: i64, to: i64| {
        let (tx, rx) = std::sync::mpsc::channel();
        world
            .events
            .send(answers::Event::ArrivalAt {
                tick,
                bytes,
                reply: tx,
            })
            .unwrap();
        let _ = ran(&world, to);
        let out: Vec<_> = rx
            .try_iter()
            .filter(|f| answers::progress_of(f).is_none())
            .map(|f| answer_in(&f).1)
            .collect();
        assert_eq!(out.len(), 1, "{label}: answered: {out:?}");
        out.into_iter().next().unwrap()
    };
    let mut seq = [0u64; 3];
    let mut t = 0;
    let mut act =
        |k: usize, verb: &str, target: Option<Id>, args: BTreeMap<u64, Value>, ticks: i64| {
            seq[k] += 1;
            let a = one(
                intent_bytes(member(k), seq[k], verb, target, args),
                t + 1,
                t + ticks,
            );
            t += ticks;
            a
        };
    let ok = |a: Result<Vec<u64>, String>, what: &str| assert!(a.is_ok(), "{label}: {what}: {a:?}");
    for k in 0..3 {
        ok(
            act(k, "test:sit_in", Some(table), BTreeMap::new(), 200),
            "sat in",
        );
    }
    let r = replay(&initial, &store);
    for k in 0..3 {
        assert_eq!(
            held_by(&r, member(k)).len(),
            1,
            "{label}: {k} holds its hand"
        );
    }
    // A round: 0 deals, and the four cards go 0, 1, 2, 0, so 0's card is on top, the pile full, the turn with 1.
    ok(
        act(0, "test:deal", Some(table), BTreeMap::new(), 20),
        "dealt",
    );
    for k in [0, 1, 2, 0] {
        ok(
            act(k, "test:play_card", Some(table), BTreeMap::new(), 60),
            "a card played",
        );
    }
    let r = replay(&initial, &store);
    assert!(
        link_of(&r, table, ":top", member(0)).is_some(),
        "{label}: 0's card on top"
    );
    assert!(
        link_of(&r, table, ":turn", member(1)).is_some(),
        "{label}: the turn with 1"
    );
    let played = act(1, "test:play_card", Some(table), BTreeMap::new(), 20);
    assert!(played.is_err(), "{label}: the pile is full: {played:?}");

    // The first player leaves without its `leave`.
    match how {
        "rise" => {
            ok(act(0, "eden:rise", None, BTreeMap::new(), 200), "stood up");
            ok(
                act(0, "eden:walk", Some(ground()), point(at(0)), 400),
                "walked off",
            );
        }
        _ => ok(
            act(0, "test:take", Some(vessel()), BTreeMap::new(), 600),
            "took the cup",
        ),
    }
    let r = replay(&initial, &store);
    assert!(
        held_by(&r, member(0)).is_empty(),
        "{label}: its hand is taken back"
    );
    for k in [1, 2] {
        assert_eq!(
            held_by(&r, member(k)).len(),
            1,
            "{label}: {k} keeps its hand"
        );
    }
    assert!(
        link_of(&r, table, ":player", member(0)).is_none(),
        "{label}: no longer a player"
    );
    assert!(
        link_of(&r, table, ":top", member(1)).is_some(),
        "{label}: the card on top is 1's"
    );

    // The players who stay finish the round and deal a new one; the one who left sits in again.
    ok(
        act(1, "test:take_the_pile", Some(table), BTreeMap::new(), 20),
        "the pile taken",
    );
    ok(
        act(2, "test:deal", Some(table), BTreeMap::new(), 20),
        "a new round dealt",
    );
    ok(
        act(0, "test:sit_in", Some(table), BTreeMap::new(), 400),
        "sat in again",
    );
    let r = replay(&initial, &store);
    assert_eq!(held_by(&r, member(0)).len(), 1, "{label}: dealt a new hand");
    println!("#8297 {label}: hand back, top passed on, round finished, sat in again by tick {t}");
    world.stop();
}
