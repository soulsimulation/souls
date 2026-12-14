//! #8315: a chess player may always leave, and an event tied to a chess table ends a game in play (#7911's entry end).
//! A lockstep world of the two walkers, Eden's chess table (`content/kinds/games/chess_table.json`, its seats
//! registered as `worldd serve` registers them) and a notice whose `end` ends what is held at the table, tied by its
//! `place` link. Both walkers take a side and sit, the game begins, and the notice's end comes mid-game: each player
//! is told at its own node and let out by its side's own leave, standing where its seat lets it out, and the game is
//! abandoned (the table waits for players again, with no winner). Before #8315 a side's leave needed the game not to
//! be in play, so the end was refused (`souls:not-released`) and both stayed seated.
//!
//! `cargo test -p worldd --test acts chess_leave -- --nocapture`.
use super::*;

const CHESS: &str = "eden:chess_table";
/// The chess table's `phase` and `winner` fields.
const PHASE: u64 = 29;
const WINNER: u64 = 30;

fn table() -> Id {
    id(120)
}
/// Eight metres south of the first walker, clear of the world's other things.
fn table_at() -> Vec3 {
    Vec3::new(at1().x, 0, at1().z - 8_000_000)
}
/// The notice tied to the table, 20 m east of it.
fn chess_notice() -> Id {
    id(121)
}
fn chess_notice_at() -> Vec3 {
    Vec3::new(table_at().x + 20_000_000, 0, table_at().z)
}
/// The notice's `place` link to the table.
fn place_link() -> Id {
    id(122)
}

fn chess_entry() -> Json {
    parse(include_str!(
        "../../../../../content/kinds/games/chess_table.json"
    ))
    .unwrap()
}

/// The test world's header with the chess table's and the notice's kinds pinned.
fn chess_header(old: &Replica) -> Header {
    let mut hv = match decode(old.header().stored()).unwrap().value {
        Value::Map(m) => m,
        _ => unreachable!(),
    };
    let Some(Value::Array(kinds)) = hv.get_mut(&6) else {
        unreachable!()
    };
    for kind in [CHESS, NOTICE] {
        kinds.push(Value::Text(name(&pinned(kind))));
    }
    Header::read(&encode(&Value::Map(hv)).unwrap()).unwrap()
}

/// The table and the notice made, numbered from `next`, and the notice's link to the table, as one part.
fn chess_part(header: &Header, next: u64, zone: Id) -> Part {
    let made = made_part(
        header,
        next,
        zone,
        vec![
            (table(), CHESS, table_at(), BTreeMap::new()),
            (chess_notice(), NOTICE, chess_notice_at(), BTreeMap::new()),
        ],
        false,
    );
    let link = Effect {
        envelope: Envelope {
            sequence: next + 2,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: chess_notice(),
        },
        body: Body::Changes(vec![ChangeRec {
            change: Change::Link {
                link: place_link(),
                ty: name("test:place"),
                ends: [chess_notice(), table()],
                owner: replica::world_model::End::First,
                audience: Audience::Everyone,
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    };
    let effects = made
        .effects
        .iter()
        .map(Effect::to_value)
        .chain([link.to_value()])
        .collect();
    Part::read(
        &encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (2, Value::Array(effects)),
        ])))
        .unwrap(),
    )
    .unwrap()
}

/// The two walkers on the town with the table in it, and the table's two seats as `worldd serve` registers them.
fn chess_bodies() -> Result<Bodies, replica::effects::Refusal> {
    let (mut base, ground) = town();
    let header = chess_header(&world());
    base.tree
        .apply(&header, &chess_part(&header, base.tree.next(), ground))?;
    base.doors.header = header;
    base.doors.next = base.tree.next();
    let mut town = Town::new(base.tree, ground, base.doors).expect("the town with the table");
    let (seats, ..) = worldd::places::register(&mut town, &[(CHESS.to_owned(), chess_entry())]);
    assert_eq!(seats.len(), 2, "the table's two seats");
    let planner = town.copy().expect("an independent planner town");
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let p1 = town.surfaces[&ground].place(w1(), frame, at1(), Quat::IDENTITY)?;
    let p2 = town.surfaces[&ground].place(w2(), frame, at2(), Quat::IDENTITY)?;
    let mut b = Bodies::with_planner(town, planner, 50_000)?;
    b.add_body(humanoid(), p1)?;
    b.add_body(humanoid(), p2)?;
    for seat in seats {
        b.add_place(seat)?;
    }
    Ok(b)
}

/// The chess world started in lockstep on the log `store` holds, and its world as built.
fn chess_world(store: Mem) -> (answers::World, Mem, Replica) {
    let old = world();
    let header = chess_header(&old);
    let mut initial = Replica::restored(header.clone(), old.tree().frozen(), old.version());
    initial
        .apply(&chess_part(&header, initial.version(), ground()))
        .unwrap();
    let mut rules = tree_rules();
    for (kind, slots) in [(CHESS, vec![1, 2]), (NOTICE, Vec::new())] {
        rules.kinds.insert(
            pinned(kind),
            Kind {
                owner: "thing".into(),
                children: BTreeSet::new(),
                slots: slots
                    .into_iter()
                    .map(|s| (s, BTreeSet::from(["body".to_owned()])))
                    .collect(),
                hands: None,
                fields: Default::default(),
            },
        );
    }
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.bodies = Some(Box::new(|_| chess_bodies()));
    cfg.engine = Some((rules, Vec::new()));
    cfg.hatches =
        vec![include_bytes!("../../../../../content/kinds/games/chess_move.wasm").to_vec()];
    let mut kinds = entries();
    let Json::Obj(loaded) = &mut kinds else {
        unreachable!()
    };
    loaded.push((CHESS.into(), chess_entry()));
    loaded.push((NOTICE.into(), parse(NOTICE_ENTRY).unwrap()));
    let world = answers::start(
        initial.frozen(),
        Rules {
            kinds: kinds.into(),
            moves: Json::Obj(Vec::new()),
        },
        store.clone(),
        cfg,
    )
    .expect("the chess world starts");
    (world, store, initial)
}

/// `soul`'s act `form` of the chess table (intent `n`), sent at the tick after `t` and run to `t + ticks`.
fn at_table(world: &answers::World, soul: Id, n: u64, form: &str, t: i64, ticks: i64) -> Ran {
    let post = intent_bytes(soul, n, form, Some(table()), BTreeMap::new());
    run_to(world, t + ticks, Some((t + 1, post)))
}

#[test]
fn i8315_an_event_tied_to_a_chess_table_ends_a_game_in_play_and_both_players_are_let_out() {
    let (world, store, initial) = chess_world(Mem::default());
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let (done, t, _) = at_table(&world, w1(), 1, "eden:play_white", 0, 400);
    assert!(matches!(done, Some(Ok(_))), "white sits: {done:?}");
    let (done, t, _) = at_table(&world, w2(), 1, "eden:play_black", t, 400);
    assert!(matches!(done, Some(Ok(_))), "black sits: {done:?}");
    let (done, t, seated) = at_table(&world, w1(), 2, "eden:begin", t, 2 * SECOND);
    assert!(matches!(done, Some(Ok(_))), "the game begins: {done:?}");
    assert!(
        seated.contains(&(w1(), table())) && seated.contains(&(w2(), table())),
        "both seated at the table: {seated:?}"
    );
    let r = replay(&initial, &store);
    assert_eq!(
        field_of(&r, table(), PHASE),
        Some(Value::Text(name("eden:playing"))),
        "a game in play"
    );
    let white = link_on(&r, table(), "white", w1()).expect("white's link");
    let black = link_on(&r, table(), "black", w2()).expect("black's link");
    // The notice's end, ten seconds on, mid-game.
    let end = at_tick(&store, t) + 10_000_000;
    let (done, t, _) = set_end(&world, w2(), 2, chess_notice(), end, t);
    assert!(matches!(done, Some(Ok(_))), "the end is posted: {done:?}");
    let mut t = t;
    let mut seated = Vec::new();
    while at_tick(&store, t) < end + 5_000_000 {
        (_, t, seated) = run_to(&world, t + SECOND, None);
    }
    let r = replay(&initial, &store);
    let told_now = told(&store, chess_notice());
    let refused = at_bodies(&store, "souls:not-released", chess_notice());
    let ran = exits(&store, chess_notice(), &[white, black]);
    println!(
        "#8315: end {end}; told {told_now:?}; refused {refused:?}; exits {ran:?}; seated {seated:?}"
    );
    // Both exits start in the same tick: the second may find the table reserved by the first, and is asked again
    // (#7911's `AGAIN`). No exit is refused for anything else: a game in play does not hold a player.
    assert!(
        refused
            .iter()
            .all(|(_, _, why, _)| *why == Value::Text(name("souls:thing-reserved"))),
        "no exit is refused but for the table being in use: {refused:?}"
    );
    for (who, link) in [(w1(), white), (w2(), black)] {
        assert!(
            told_now
                .iter()
                .any(|(b, th, _, at)| *b == who && *th == table() && *at >= end),
            "each player is told at its node: {told_now:?}"
        );
        assert!(
            ran.iter()
                .any(|(b, how)| *b == who && how.as_deref().is_some_and(|h| h.contains("done"))),
            "each player is let out by its own side's leave: {ran:?}"
        );
        assert!(r.tree().link(link).is_none(), "each side is let go");
        assert!(
            seated.iter().all(|(b, _)| *b != who),
            "no longer seated: {seated:?}"
        );
        assert_eq!(
            parent(&r, who).0,
            Some(ground()),
            "standing where its seat let it out"
        );
    }
    // The game is abandoned: the table waits for players again, and nobody won.
    assert_eq!(
        field_of(&r, table(), PHASE),
        Some(Value::Text(name("eden:waiting")))
    );
    assert_eq!(
        field_of(&r, table(), WINNER),
        Some(Value::Text(name("eden:none")))
    );
    assert_eq!(
        field_of(&r, chess_notice(), worldd::entry_ends::F_ENDED),
        Some(Value::Uint(end as u64)),
        "the end acted on is written"
    );
    world.stop();
}
