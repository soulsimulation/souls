//! The code hatch in the world process (Engine v2 F8, #2823). The kit's chess table binds its move form's hatch through
//! the form runner, and the chess-move check shipped beside it (`content/kinds/games/chess_move.wasm`, built from
//! `hatch/chess-move` by its `build.sh`; #7333) runs on 1,000 generated cases
//! in `replica`'s interpreter. The cases and the world's answers are written for the daemon's and the page's runs of
//! the same WASM build (soul's `src/hatch` in its CI, `v2/web/src/hatch` run by v2/tools/ci.sh), which must give the
//! same verdicts at the same counted steps. Over its budget a hatch ends `hatch-over-budget`; a module with a float
//! instruction or an import is refused at load; a fault is contained in its call. A hatch may answer several fields
//! (#3713): an echo module's words come back as the chess table's own values, enums by name, and a word that does not
//! fit its field is refused by name; the shipped check writes the position after a legal move. Prints the hatch uses in the
//! kit.

use std::fs;
use std::path::{Path, PathBuf};

use replica::encode::Value as V;
use replica::hatch::{Loaded, run_cases};
use replica::host::{Answers, Hatch, Read};
use replica::ids::sha256;
use replica::rules::json::{self, Value};
use skills::form_runner::{bind_hatch, hatch_no, hatch_words, run_hatch};

const CHESS: &[u8] = include_bytes!("../../../../content/kinds/games/chess_move.wasm");
const SEED: u64 = 2823;
const CASES: usize = 1000;
/// A budget every case exceeds, for A2.
const SMALL: u64 = 100;

fn named(bytes: &[u8]) -> Vec<u8> {
    let mut m = vec![0x12, 32];
    m.extend(sha256(bytes));
    m
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn kit() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds")
}

/// The kit's chess table as shipped (#7333): its moves name the module shipped beside it by the hash of its bytes.
fn chess_table() -> Value {
    let text =
        fs::read_to_string(kit().join("games/chess_table.json")).expect("the kit's chess table");
    assert_eq!(
        text.matches(&format!("prov-{}", hex(&named(CHESS))))
            .count(),
        2,
        "both moves name the shipped module by its hash"
    );
    json::parse(&text).unwrap()
}

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// One case's reads, in the chess table's order: pieces, turn, en passant, castling, from, to, promotion.
fn case(pieces: &[(u64, u64)], turn: u64, ep: u64, castling: u64, mv: (u64, u64, u64)) -> Vec<V> {
    let pieces = pieces
        .iter()
        .map(|&(s, p)| V::Map([(1, V::Uint(s)), (2, V::Uint(p))].into()))
        .collect();
    [
        V::Array(pieces),
        V::Uint(turn),
        V::Uint(ep),
        V::Uint(castling),
        V::Uint(mv.0),
        V::Uint(mv.1),
        V::Uint(mv.2),
    ]
    .into()
}

fn start() -> Vec<(u64, u64)> {
    let back = [4, 2, 3, 5, 6, 3, 2, 4];
    let mut p = Vec::new();
    for f in 0..8u64 {
        p.extend([
            (f, back[f as usize]),
            (8 + f, 1),
            (48 + f, 9),
            (56 + f, back[f as usize] + 8),
        ]);
    }
    p
}

/// A generated position and move: both kings, up to 14 other pieces (no pawn on its side's back rank), and a move
/// from one of the side's pieces, half the time to a square near it.
fn generated(r: &mut Rng) -> Vec<V> {
    let mut board = [0u64; 64];
    let mut put = |r: &mut Rng, piece: u64| loop {
        let s = r.below(64) as usize;
        let rank = s / 8;
        if board[s] == 0 && !(piece & 7 == 1 && (rank == 0 || rank == 7)) {
            board[s] = piece;
            return;
        }
    };
    put(r, 6);
    put(r, 14);
    for _ in 0..r.below(15) {
        let p = 1 + r.below(5) + 8 * r.below(2);
        put(r, p);
    }
    let turn = r.below(2);
    let own: Vec<u64> = (0..64)
        .filter(|&s| board[s as usize] != 0 && (board[s as usize] & 8 == 8) == (turn == 1))
        .collect();
    let from = own[r.below(own.len() as u64) as usize];
    let to = if r.below(2) == 0 {
        r.below(64)
    } else {
        let (f, k) = (
            (from % 8) as i64 + r.below(5) as i64 - 2,
            (from / 8) as i64 + r.below(5) as i64 - 2,
        );
        if (0..8).contains(&f) && (0..8).contains(&k) {
            (k * 8 + f) as u64
        } else {
            r.below(64)
        }
    };
    let last = if turn == 0 { 7 } else { 0 };
    let promotion = if board[from as usize] & 7 == 1 && to / 8 == last {
        2 + r.below(4)
    } else {
        0
    };
    let ep = if r.below(4) == 0 {
        16 + r.below(32)
    } else {
        64
    };
    let pieces: Vec<(u64, u64)> = (0..64)
        .filter(|&s| board[s as usize] != 0)
        .map(|s| (s, board[s as usize]))
        .collect();
    case(&pieces, turn, ep, r.below(16), (from, to, promotion))
}

#[test]
fn a1_a2_the_chess_check_through_the_form_runner_and_its_table_for_the_daemon_and_the_page() {
    let entry = chess_table();
    let hatch = bind_hatch(&entry, "move_white")
        .unwrap()
        .expect("move_white has a hatch");
    assert_eq!((hatch.reads.len(), hatch.steps_most), (7, 20_000));
    let module = Loaded::load(CHESS, &hatch.module).expect("the check loads by its hash");

    // A few known positions first: the check is a chess-move check.
    let known = [
        ((12, 28, 0), true),  // e2e4
        ((12, 36, 0), false), // e2e5
        ((6, 21, 0), true),   // Ng1f3
        ((4, 12, 0), false),  // Ke1e2 onto its own pawn
        ((3, 39, 0), false),  // Qd1h5 through its own pawn
    ];
    for (mv, want) in known {
        let v = run_hatch(&hatch, &module, &entry, &case(&start(), 0, 64, 15, mv)).unwrap();
        assert_eq!(v.yes, want, "{mv:?}");
        assert_eq!(v.sets.len(), if want { 3 } else { 0 }, "{mv:?}");
    }

    let mut r = Rng(SEED);
    let cases: Vec<Vec<V>> = (0..CASES).map(|_| generated(&mut r)).collect();
    let mut lines = String::new();
    let (mut yes, mut steps) = (0, 0);
    for (i, c) in cases.iter().enumerate() {
        let v = run_hatch(&hatch, &module, &entry, c).unwrap();
        yes += usize::from(v.yes);
        steps += v.steps;
        lines.push_str(&format!(
            "{} {i} {} {}\n",
            hatch.steps_most,
            u8::from(v.yes),
            v.steps
        ));
    }
    assert!(
        (50..=CASES - 50).contains(&yes),
        "a mix of yes and no: {yes} yes"
    );
    // A2: over its budget the same check ends by name, every case.
    let mut small = hatch.clone();
    small.steps_most = SMALL;
    for (i, c) in cases.iter().enumerate() {
        let refused = run_hatch(&small, &module, &entry, c).unwrap_err();
        assert_eq!(refused.name, "hatch-over-budget", "case {i}");
        lines.push_str(&format!("{SMALL} {i} refused {}\n", refused.name));
    }
    assert_eq!(hatch_no(&hatch).detail, "why_chess");

    // The document the daemon and the page run, through the same library function, natively here.
    let words: Vec<String> = cases
        .iter()
        .map(|c| {
            let w = hatch_words(&entry, &hatch, c).unwrap();
            format!(
                "[{}]",
                w.iter()
                    .map(|r| format!("{r:?}").replace(' ', ""))
                    .collect::<Vec<_>>()
                    .join(",")
            )
        })
        .collect();
    let doc = format!(
        "{{\"module\":\"{}\",\"named\":\"{}\",\"budgets\":[{},{SMALL}],\"cases\":[{}]}}",
        hex(CHESS),
        hex(&hatch.module),
        hatch.steps_most,
        words.join(",")
    );
    assert_eq!(
        run_cases(&doc),
        lines,
        "the library's table equals the form runner's"
    );
    let out = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("hatch");
    fs::create_dir_all(&out).unwrap();
    fs::write(out.join("run.json"), &doc).unwrap();
    fs::write(out.join("native.txt"), &lines).unwrap();
    println!(
        "world process: {CASES} cases, {yes} yes, {} no, {steps} steps in all, table {}; at {SMALL} steps all {CASES} \
         hatch-over-budget; module {} bytes; wrote target/tmp/hatch/run.json and native.txt",
        CASES - yes,
        hex(&sha256(lines.as_bytes())[..8]),
        CHESS.len()
    );
}

/// A module of the given sections after the header.
fn module(sections: &[u8]) -> Vec<u8> {
    let mut m = b"\0asm\x01\0\0\0".to_vec();
    m.extend_from_slice(sections);
    m
}

#[test]
fn a3_a_float_instruction_or_an_import_is_refused_at_load_and_a_fault_is_contained() {
    let load = |b: &[u8]| Loaded::load(b, &named(b)).map(|_| ()).map_err(|r| r.name);
    // (func (result i32) f32.const 0 i32.trunc_f32_s)
    let float = module(&[
        1, 5, 1, 0x60, 0, 1, 0x7f, 3, 2, 1, 0, 10, 10, 1, 8, 0, 0x43, 0, 0, 0, 0, 0xa8, 0x0b,
    ]);
    // (import "env" "f" (func))
    let import = module(&[
        1, 4, 1, 0x60, 0, 0, 2, 9, 1, 3, b'e', b'n', b'v', 1, b'f', 0, 0,
    ]);
    // memory, input and run: (i32) -> i64, whose body is `unreachable`.
    let trap = module(&[
        1, 6, 1, 0x60, 1, 0x7f, 1, 0x7e, 3, 2, 1, 0, 5, 3, 1, 0, 1, 6, 6, 1, 0x7f, 0, 0x41, 0,
        0x0b, 7, 24, 3, 6, b'm', b'e', b'm', b'o', b'r', b'y', 2, 0, 5, b'i', b'n', b'p', b'u',
        b't', 3, 0, 3, b'r', b'u', b'n', 0, 0, 10, 5, 1, 3, 0, 0, 0x0b,
    ]);
    assert_eq!(load(&float), Err("hatch-module-float"));
    assert_eq!(load(&import), Err("hatch-module-imports"));
    assert_eq!(load(b"not wasm"), Err("hatch-module-invalid"));
    assert_eq!(
        Loaded::load(CHESS, &named(b"another module"))
            .map(|_| ())
            .map_err(|r| r.name),
        Err("hatch-module-hash-differs")
    );
    // A fault ends its own call by name, and the next call runs.
    let faulty = Loaded::load(&trap, &named(&trap)).unwrap();
    assert_eq!(
        faulty.run(&[vec![1]], 1000).map_err(|r| r.name),
        Err("hatch-trapped")
    );
    let chess = Loaded::load(CHESS, &named(CHESS)).unwrap();
    assert!(chess.run(&[vec![]], 1000).is_ok());
    println!(
        "load refusals: float {:?}, import {:?}; a trap is hatch-trapped and the next call runs",
        load(&float),
        load(&import)
    );
}

#[test]
fn a4_the_hatch_uses_in_the_kit_are_counted() {
    let (mut kinds, mut forms, mut uses) = (0, 0, Vec::new());
    let mut dirs = vec![kit()];
    while let Some(d) = dirs.pop() {
        for e in fs::read_dir(&d).expect("the kit").map(Result::unwrap) {
            let p = e.path();
            if p.is_dir() {
                dirs.push(p);
            } else if p.extension().is_some_and(|x| x == "json") {
                let Ok(entry) = json::parse(&fs::read_to_string(&p).unwrap()) else {
                    continue;
                };
                let Some(Value::Obj(fs)) = entry.get("forms") else {
                    continue;
                };
                kinds += 1;
                for (name, f) in fs {
                    forms += 1;
                    if f.get("hatch").is_some() {
                        uses.push(format!(
                            "{}.{name}",
                            entry.get("kind").and_then(Value::str).unwrap_or("?")
                        ));
                    }
                }
            }
        }
    }
    uses.sort();
    // The chess table's two moves (#7333).
    assert!(kinds > 0 && forms > 0);
    for chess in ["eden:chess_table.move_black", "eden:chess_table.move_white"] {
        assert!(uses.iter().any(|u| u == chess), "{chess} in {uses:?}");
    }
    println!(
        "hatch uses in the kit: {} of {forms} forms in {kinds} kinds: {}",
        uses.len(),
        uses.join(", ")
    );
}

/// A position from rows of eight characters, the eighth rank first: `PNBRQK` white, lower case black, `.` empty.
fn position(rows: [&str; 8]) -> Vec<(u64, u64)> {
    let mut pieces = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        for (f, c) in row.chars().enumerate() {
            let Some(p) = "pnbrqk".find(c.to_ascii_lowercase()) else {
                continue;
            };
            let black = if c.is_ascii_lowercase() { 8 } else { 0 };
            pieces.push((((7 - i) * 8 + f) as u64, p as u64 + 1 + black));
        }
    }
    pieces.sort();
    pieces
}

/// #7974: a legal castle, either way and either colour, is accepted within the table's own budget, from the opening,
/// from the rehearsal's game (the move it refused `hatch-over-budget`) and from a crowded middlegame; the rook lands
/// beside the king and the side's castling bits are cleared. A castle through or out of check, onto an attacked
/// square, after the rook has moved or with a piece between is refused `hatch-said-no` by its `why`.
#[test]
fn i7974_a_legal_castle_fits_the_budget_and_an_illegal_one_is_refused_by_name() {
    let entry = chess_table();
    let module = |form| {
        let hatch = bind_hatch(&entry, form)
            .unwrap()
            .expect("the move has a hatch");
        let loaded = Loaded::load(CHESS, &hatch.module).expect("the check loads by its hash");
        (hatch, loaded)
    };
    let (white, black) = (module("move_white"), module("move_black"));
    let castle = |pieces: &[(u64, u64)], turn: u64, castling: u64, from: u64, to: u64| {
        let (hatch, loaded) = if turn == 0 { &white } else { &black };
        run_hatch(
            hatch,
            loaded,
            &entry,
            &case(pieces, turn, 64, castling, (from, to, 0)),
        )
    };
    let positions = [
        (
            "opening",
            position([
                "r...k..r", "pppppppp", "........", "........", "........", "........", "PPPPPPPP",
                "R...K..R",
            ]),
        ),
        (
            "rehearsal",
            position([
                "r...k..r", "..ppbppp", "p.n..n..", ".p..p...", "....P...", ".BNP.N..", "PPP..PPP",
                "R...K..R",
            ]),
        ),
        (
            "crowded middlegame",
            position([
                "r...k..r", "ppqbbppp", "..nppn..", "........", "..BPP...", "..N..N..", "PPQB.PPP",
                "R...K..R",
            ]),
        ),
    ];
    // (turn, from, to, the rook's corner, where it lands, the castling bits left).
    let ways = [
        (0, 4, 6, 7, 5, 12),
        (0, 4, 2, 0, 3, 12),
        (1, 60, 62, 63, 61, 3),
        (1, 60, 58, 56, 59, 3),
    ];
    let mut most = 0;
    for (name, pieces) in &positions {
        for (turn, from, to, corner, lands, left) in ways {
            let v = castle(pieces, turn, 15, from, to)
                .unwrap_or_else(|r| panic!("{name} {from}-{to}: refused {}", r.name));
            assert!(v.yes, "{name} {from}-{to} is legal");
            assert!(
                v.steps <= white.0.steps_most,
                "{name} {from}-{to}: {} steps",
                v.steps
            );
            most = most.max(v.steps);
            let at = |s: u64| match &v.sets[0].1 {
                V::Array(ps) => ps.iter().find_map(|p| match p {
                    V::Map(m) if m.get(&1) == Some(&V::Uint(s)) => m.get(&2).cloned(),
                    _ => None,
                }),
                other => panic!("pieces: {other:?}"),
            };
            let side = 8 * turn;
            assert_eq!(
                (at(to), at(lands), at(from), at(corner)),
                (Some(V::Uint(6 + side)), Some(V::Uint(4 + side)), None, None),
                "{name} {from}-{to}"
            );
            assert_eq!(
                v.sets[2].1,
                V::Uint(left),
                "{name} {from}-{to}: castling bits"
            );
        }
    }

    let open = position([
        "r...k..r", "pppppppp", "........", "........", "........", "........", "PPPPPPPP",
        "R...K..R",
    ]);
    // The opening's castling position with squares emptied and pieces added.
    let edited = |empty: &[u64], add: &[(u64, u64)]| {
        let mut p: Vec<(u64, u64)> = open
            .iter()
            .copied()
            .filter(|(s, _)| !empty.contains(s))
            .collect();
        p.extend_from_slice(add);
        p.sort();
        p
    };
    // A black bishop on c4, e2 open, strikes f1, the square the king passes; on b4, d2 open, it checks e1. A black
    // knight on h3 strikes g1, where the king would land. A white bishop on f1 stands between.
    let through = edited(&[12], &[(26, 11)]);
    let checked = edited(&[11], &[(25, 11)]);
    let onto = edited(&[], &[(23, 10)]);
    let between = edited(&[], &[(5, 3)]);
    let illegal = [
        ("through check", &through, 0, 15, 4, 6),
        ("out of check", &checked, 0, 15, 4, 6),
        ("onto an attacked square", &onto, 0, 15, 4, 6),
        ("the king-side rook has moved", &open, 0, 14, 4, 6),
        ("the queen-side rook has moved", &open, 1, 7, 60, 58),
        ("a bishop between", &between, 0, 15, 4, 6),
    ];
    for (why, pieces, turn, castling, from, to) in illegal {
        let v = castle(pieces, turn, castling, from, to)
            .unwrap_or_else(|r| panic!("{why}: refused {}", r.name));
        assert!(!v.yes && v.sets.is_empty(), "{why}: refused");
    }
    let refused = hatch_no(&white.0);
    assert_eq!(
        (refused.name, refused.detail.as_str()),
        ("hatch-said-no", "why_chess")
    );
    println!(
        "castles both ways, both colours, from {} positions: at most {most} of {} steps",
        positions.len(),
        white.0.steps_most
    );
}

/// A module of one section each of `sections`: `(id, contents)`, the size written here.
fn sections(sections: &[(u8, &[u8])]) -> Vec<u8> {
    let mut m = Vec::new();
    for (id, c) in sections {
        assert!(c.len() < 128, "one-byte sizes");
        m.push(*id);
        m.push(c.len() as u8);
        m.extend_from_slice(c);
    }
    module(&m)
}

/// The echo: memory, `input` at 0, `output` at 1024 and `run`, which copies its input to its output and answers 1,
/// so each read comes back as the answered field in the same place.
fn echo() -> Vec<u8> {
    sections(&[
        (1, &[1, 0x60, 1, 0x7f, 1, 0x7e]),
        (3, &[1, 0]),
        (5, &[1, 0, 1]),
        (
            6,
            &[2, 0x7f, 0, 0x41, 0, 0x0b, 0x7f, 0, 0x41, 0x80, 0x08, 0x0b],
        ),
        (
            7,
            &[
                4, 6, b'm', b'e', b'm', b'o', b'r', b'y', 2, 0, 5, b'i', b'n', b'p', b'u', b't', 3,
                0, 6, b'o', b'u', b't', b'p', b'u', b't', 3, 1, 3, b'r', b'u', b'n', 0, 0,
            ],
        ),
        (
            10,
            &[
                1, 15, 0, 0x41, 0x80, 0x08, 0x41, 0, 0x20, 0, 0xfc, 0x0a, 0, 0, 0x42, 1, 0x0b,
            ],
        ),
    ])
}

#[test]
fn a_hatch_answers_several_fields_checked_against_their_definitions() {
    let entry = chess_table();
    let (pieces, turn, castling, en_passant) = (31, 28, 32, 33);
    let bytes = echo();
    let module = Loaded::load(&bytes, &named(&bytes)).expect("the echo loads");
    let hatch = |reads: &[u64], answers: &[u64]| Hatch {
        module: named(&bytes),
        reads: reads.iter().map(|f| Read::Field(*f)).collect(),
        steps_most: 1000,
        answers: Answers::Fields(answers.to_vec()),
        why: replica::encode::Name::new("why_chess").unwrap(),
    };
    let board: Vec<V> = start()
        .iter()
        .take(3)
        .map(|&(s, p)| V::Map([(1, V::Uint(s)), (2, V::Uint(p))].into()))
        .collect();
    let black = V::Text(replica::encode::Name::new("eden:black").unwrap());
    let values = [V::Array(board), black.clone(), V::Uint(9)];
    let h = hatch(&[pieces, turn, castling], &[pieces, turn, castling]);
    assert_eq!(
        hatch_words(&entry, &h, &values).unwrap(),
        vec![vec![0, 4, 8, 1, 48, 9], vec![1], vec![9]],
        "an enum is read as its place in its values"
    );
    let v = run_hatch(&h, &module, &entry, &values).unwrap();
    assert!(v.yes);
    assert_eq!(
        v.sets,
        vec![
            (pieces, values[0].clone()),
            (turn, black),
            (castling, V::Uint(9))
        ],
        "the words come back as the fields' own values"
    );

    // A word that does not fit the field it answers is refused by name: past its bounds, not one of an enum's
    // values, the wrong number of words.
    let refused = |reads: &[u64], answers: &[u64], values: &[V]| {
        run_hatch(&hatch(reads, answers), &module, &entry, values)
            .map(|_| ())
            .map_err(|r| r.name)
    };
    assert_eq!(
        refused(&[en_passant], &[castling], &[V::Uint(64)]),
        Err("hatch-answer-malformed")
    );
    assert_eq!(
        refused(&[castling], &[turn], &[V::Uint(15)]),
        Err("hatch-answer-malformed")
    );
    assert_eq!(
        refused(&[pieces], &[turn], &values[..1]),
        Err("hatch-answer-malformed")
    );
    // The shipped check answers the position after a legal move (#7333): e2e4 moves the pawn, e3 is the en passant
    // square, castling is kept; a king's move clears its side's castling; a no answers no fields.
    let chess = Loaded::load(CHESS, &named(CHESS)).unwrap();
    let move_white = bind_hatch(&entry, "move_white").unwrap().unwrap();
    assert_eq!(
        move_white.answers,
        Answers::Fields(vec![pieces, en_passant, castling])
    );
    let record = |s: u64, p: u64| V::Map([(1, V::Uint(s)), (2, V::Uint(p))].into());
    let e2e4 = run_hatch(
        &move_white,
        &chess,
        &entry,
        &case(&start(), 0, 64, 15, (12, 28, 0)),
    )
    .unwrap();
    let mut after: Vec<(u64, u64)> = start().into_iter().filter(|(s, _)| *s != 12).collect();
    after.push((28, 1));
    after.sort();
    assert_eq!(
        e2e4.sets,
        vec![
            (
                pieces,
                V::Array(after.iter().map(|&(s, p)| record(s, p)).collect())
            ),
            (en_passant, V::Uint(20)),
            (castling, V::Uint(15)),
        ]
    );
    let open: Vec<(u64, u64)> = start()
        .into_iter()
        .filter(|(s, _)| *s != 12 && *s != 5 && *s != 6)
        .collect();
    let ke1e2 = run_hatch(
        &move_white,
        &chess,
        &entry,
        &case(&open, 0, 64, 15, (4, 12, 0)),
    )
    .unwrap();
    assert_eq!(
        ke1e2.sets[1..],
        [(en_passant, V::Uint(64)), (castling, V::Uint(12))]
    );
    let no = run_hatch(
        &move_white,
        &chess,
        &entry,
        &case(&start(), 0, 64, 15, (12, 36, 0)),
    );
    assert_eq!(no.map(|v| (v.yes, v.sets.len())), Ok((false, 0)));

    println!(
        "fields: echo of {} bytes answered pieces, turn and castling as their values in {} steps; \
         misfits refused hatch-answer-malformed",
        bytes.len(),
        v.steps
    );
}
