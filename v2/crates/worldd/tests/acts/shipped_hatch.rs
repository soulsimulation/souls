//! #7333: a form's code hatch as the kit ships it, served. The chess table's entry (`content/kinds/games`) and the
//! module beside it, as `worldd seed --entries` ships them: `begin` sets out its `pieces` list from a literal list,
//! a legal move is done and the hatch writes the pieces, the en passant square and the castling bits, and an illegal
//! move is refused `hatch-said-no` with the entry's `why`, changing nothing. Both sides are taken as the world is
//! built (links to the two Souls), so no seat is walked to.
use super::*;
use replica::world_model::End;

const ENTRY: &str = "eden:chess_table";
/// The entry's fields: turn, pieces, castling, en passant.
const TURN: u64 = 28;
const PIECES: u64 = 31;
const CASTLING: u64 = 32;
const EN_PASSANT: u64 = 33;

fn table() -> Id {
    id(80)
}

fn entry() -> Json {
    parse(include_str!(
        "../../../../../content/kinds/games/chess_table.json"
    ))
    .unwrap()
}

/// The world: the ground, the two walkers, the table in reach of the first (a court borrowing the entry), and each
/// side's link to its Soul, as the entry's `play_white` and `play_black` write them.
fn built() -> Replica {
    let g = ground();
    let link = |n: u64, side: &str, soul: Id| {
        (
            table(),
            Change::Link {
                link: id(n),
                ty: name(&replica::audience::link_type(ENTRY, side)),
                ends: [soul, table()],
                owner: End::Second,
                audience: Audience::Everyone,
            },
        )
    };
    world_of(
        zone_place(),
        vec![
            create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
            create(w1(), WALKER, g, at1()),
            create(w2(), WALKER, g, at2()),
            borrowing(
                create(table(), COURT, g, Vec3::new(at1().x, 0, at1().z + 450_000)),
                ENTRY,
                &[],
            ),
            link(81, "white", w1()),
            link(82, "black", w2()),
        ],
    )
}

fn serve_table() -> (Run, Client, Client) {
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.bodies = Some(Box::new(|_: &worldd::bodies::Placed| {
        let (town, ground) = town();
        let on = |who: Id, p: Vec3| {
            let frame = Frame {
                node: ground,
                slot: None,
            };
            town.surfaces[&ground].place(who, frame, p, Quat::IDENTITY)
        };
        let (p1, p2) = (on(w1(), at1())?, on(w2(), at2())?);
        let mut b = Bodies::new(town, 50_000)?;
        b.add_body(humanoid(), p1)?;
        b.add_body(humanoid(), p2)?;
        Ok(b)
    }));
    cfg.engine = Some((tree_rules(), Vec::new()));
    // The module shipped beside the entry, as `worldd seed --entries` copies it into the world's hatches.
    cfg.hatches =
        vec![include_bytes!("../../../../../content/kinds/games/chess_move.wasm").to_vec()];
    let Json::Obj(mut kinds) = entries() else {
        unreachable!()
    };
    kinds.push((ENTRY.into(), entry()));
    let rules = Rules {
        kinds: Json::Obj(kinds).into(),
        moves: Json::Obj(Vec::new()),
    };
    let store = Mem::with(Vec::new());
    let world = answers::start(built(), rules, store.clone(), cfg).expect("the world starts");
    let path = std::env::temp_dir().join(format!("c2-hatch-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let listener = UnixListener::bind(&path).unwrap();
    let door = world.door();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let door = door.clone();
            std::thread::spawn(move || answers::serve(door, stream));
        }
    });
    let client = |soul| {
        let s = UnixStream::connect(&path).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        Client(s, soul, 0, Vec::new(), Vec::new())
    };
    let (a, b) = (client(w1()), client(w2()));
    (Run { world, store, path }, a, b)
}

/// A move's arguments by name: its squares and promotion.
fn mv(from: u64, to: u64) -> BTreeMap<u64, Value> {
    let pair =
        |k: &str, v: u64| Value::Array(vec![Value::Bytes(k.as_bytes().to_vec()), Value::Uint(v)]);
    BTreeMap::from([(
        1,
        Value::Array(vec![
            pair("from", from),
            pair("to", to),
            pair("promotion", 0),
        ]),
    )])
}

fn field(run: &Run, n: u64) -> Option<Value> {
    let r = run.built_replay();
    let t = r.tree();
    t.node(t.handle(table())?)?.fields().get(&n).cloned()
}

/// The pieces list as (square, piece) pairs.
fn pieces(run: &Run) -> Vec<(u64, u64)> {
    let Some(Value::Array(rs)) = field(run, PIECES) else {
        return Vec::new();
    };
    rs.iter()
        .map(|r| match r {
            Value::Map(m) => match (m.get(&1), m.get(&2)) {
                (Some(Value::Uint(s)), Some(Value::Uint(p))) => (*s, *p),
                other => panic!("a record of two counts: {other:?}"),
            },
            other => panic!("a record: {other:?}"),
        })
        .collect()
}

impl Run {
    /// The world as built here with every logged part applied.
    fn built_replay(&self) -> Replica {
        self.replay_on(built())
    }
}

#[test]
fn i7333_begin_sets_out_the_pieces_and_the_shipped_hatch_moves_them() {
    let (run, mut white, mut black) = serve_table();
    assert_eq!(pieces(&run), Vec::new(), "no pieces before the game");
    let began = white.act("eden:begin", Some(table()), BTreeMap::new());
    println!("begin: {began:?}");
    assert!(!began.expect("begin is done").is_empty(), "one receipt");
    let set_out = pieces(&run);
    assert_eq!(set_out.len(), 32, "the starting position: {set_out:?}");
    assert!(set_out.contains(&(12, 1)) && set_out.contains(&(60, 14)));

    // e2e4: the pawn leaves 12 for 28, e3 is the en passant square, castling is kept, black is to move.
    let moved = white.act("eden:move_white", Some(table()), mv(12, 28));
    println!("e2e4: {moved:?}");
    assert!(
        !moved.expect("a legal move is done").is_empty(),
        "one receipt"
    );
    let after = pieces(&run);
    assert!(after.contains(&(28, 1)), "the pawn is on e4: {after:?}");
    assert!(!after.iter().any(|(s, _)| *s == 12), "and no longer on e2");
    assert_eq!(after.len(), 32);
    assert_eq!(field(&run, EN_PASSANT), Some(Value::Uint(20)));
    assert_eq!(field(&run, CASTLING), Some(Value::Uint(15)));
    assert_eq!(field(&run, TURN), Some(Value::Text(name("eden:black"))));

    // e7e4 is no move for a pawn: refused by the hatch with the entry's why, and nothing changes.
    let refused = black.act("eden:move_black", Some(table()), mv(52, 28));
    println!("e7e4: {refused:?} {:?}", black.detail());
    assert_eq!(refused, Err("hatch-said-no".into()));
    assert_eq!(black.detail().as_deref(), Some("why_chess"));
    assert_eq!(pieces(&run), after, "an illegal move changes no piece");
    assert_eq!(field(&run, TURN), Some(Value::Text(name("eden:black"))));
    run.stop();
}
