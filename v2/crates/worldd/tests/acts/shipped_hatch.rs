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

/// The table served with `hatches` as the world ships them and `entry` as its chess table's, on a socket of its own.
fn serve_with(hatches: Vec<Vec<u8>>, entry: Json, tag: &str) -> (Run, Client, Client) {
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
    cfg.hatches = hatches;
    let Json::Obj(mut kinds) = entries() else {
        unreachable!()
    };
    kinds.push((ENTRY.into(), entry));
    let rules = Rules {
        kinds: Json::Obj(kinds).into(),
        moves: Json::Obj(Vec::new()),
    };
    let store = Mem::with(Vec::new());
    let world = answers::start(built(), rules, store.clone(), cfg).expect("the world starts");
    let path = std::env::temp_dir().join(format!("c2-hatch-{tag}-{}.sock", std::process::id()));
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

fn serve_table() -> (Run, Client, Client) {
    serve_with(
        vec![include_bytes!("../../../../../content/kinds/games/chess_move.wasm").to_vec()],
        entry(),
        "kit",
    )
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

    // #7616: white's move is white's: black asking it is refused who-may, and nothing changes.
    let not_black = black.act("eden:move_white", Some(table()), mv(12, 28));
    println!("black asks move_white: {not_black:?} {:?}", black.detail());
    assert_eq!(not_black, Err("not-permitted".into()));
    assert_eq!(
        pieces(&run),
        set_out,
        "a move refused who-may changes no piece"
    );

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

/// The party scene's facts (`tests/fixtures/party-benches.facts.json`) with its one stored ground tile laid out flat
/// as four, as `class_seats` seeds it.
fn party_facts() -> String {
    let path = format!(
        "{}/tests/fixtures/party-benches.facts.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    let f = parse(&text).unwrap();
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

fn copy_kinds(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (p, t) = (e.path(), to.join(e.file_name()));
        if p.is_dir() {
            copy_kinds(&p, &t);
        } else {
            std::fs::copy(&p, &t).unwrap();
        }
    }
}

/// #7616: a world seeded before #7333 (the chess table's entry with no hatch, and no module) takes the release's entries
/// upgrade (`worldd entries stage`, then the deploy's swap): the new chess entry and the module it names come together,
/// the module in the world's `hatches/` under its hash. Served with what the world's folder then holds, a legal move is
/// done; before #7616 the upgrade carried no module, the world's `hatches/` stayed empty, and every move was refused
/// `hatch-module-missing`.
#[test]
fn i7616_a_world_seeded_before_the_chess_hatch_takes_the_upgrade_and_a_move_is_done() {
    use std::process::Command;
    let root = std::path::PathBuf::from(format!("{}/../../..", env!("CARGO_MANIFEST_DIR")));
    let scratch = std::env::temp_dir().join(format!("i7616-upgrade-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&scratch);
    std::fs::create_dir_all(&scratch).unwrap();
    // The release before #7333: today's kinds with the chess table's entry as it was, and no module.
    let old = scratch.join("kinds");
    copy_kinds(&root.join("content/kinds"), &old);
    std::fs::remove_file(old.join("games/chess_move.wasm")).unwrap();
    std::fs::copy(
        format!(
            "{}/tests/fixtures/chess_table-before-7577.json",
            env!("CARGO_MANIFEST_DIR")
        ),
        old.join("games/chess_table.json"),
    )
    .unwrap();
    let facts = scratch.join("party.facts.json");
    std::fs::write(&facts, party_facts()).unwrap();
    let worldd = env!("CARGO_BIN_EXE_worldd");
    let dir = scratch.join("w");
    let seeded = Command::new(worldd)
        .args(["seed", "--facts"])
        .arg(&facts)
        .arg("--dir")
        .arg(&dir)
        .arg("--entries")
        .arg(&old)
        .args(["--souls", "0"])
        .output()
        .unwrap();
    assert!(
        seeded.status.success(),
        "{}",
        String::from_utf8_lossy(&seeded.stderr)
    );
    assert!(
        !dir.join("hatches").exists(),
        "seeded before the module, the world ships none"
    );
    let staged = Command::new(worldd)
        .args(["entries", "stage", "--dir"])
        .arg(&dir)
        .arg("--kinds")
        .arg(root.join("content/kinds"))
        .output()
        .unwrap();
    let log = format!(
        "{}{}",
        String::from_utf8_lossy(&staged.stdout),
        String::from_utf8_lossy(&staged.stderr)
    );
    println!("entries stage: {log}");
    assert!(staged.status.success(), "{log}");
    assert!(log.contains(&format!("change {ENTRY} ")), "{log}");
    assert!(
        log.contains("hatch prov-1220"),
        "the module goes with the entry: {log}"
    );
    supervisor::deploy::swap_entries(&dir, true).unwrap();
    // What the world's folder now holds: its chess entry and its hatches, as its next start reads them.
    let entry = parse(&std::fs::read_to_string(dir.join("entries/eden.chess_table.json")).unwrap())
        .unwrap();
    let mut hatches = Vec::new();
    for e in std::fs::read_dir(dir.join("hatches")).unwrap().flatten() {
        hatches.push(std::fs::read(e.path()).unwrap());
    }
    assert_eq!(hatches.len(), 1, "one module installed");
    let (run, mut white, _black) = serve_with(hatches, entry, "upgraded");
    white
        .act("eden:begin", Some(table()), BTreeMap::new())
        .expect("begin is done");
    let moved = white.act("eden:move_white", Some(table()), mv(12, 28));
    println!("e2e4 after the upgrade: {moved:?} {:?}", white.detail());
    assert!(
        !moved.expect("a legal move is done").is_empty(),
        "one receipt"
    );
    assert!(pieces(&run).contains(&(28, 1)), "the pawn is on e4");
    run.stop();
    let _ = std::fs::remove_dir_all(&scratch);
}
