//! #8745: a place on another thing that the act leaves out. The collage paper's `mount` (its entry from
//! `content/kinds`) and a made-up sorting table's `sort` both put a held thing into a free place of another thing, and
//! their selects say which. Named by the caller it was refused `slot-unknown` wherever the world pins the kind by
//! another hash than its entry loads under, and left out `arg-missing`. Named it is now taken, and left out the world
//! gives the first free place, in the select's own order.
use super::*;

const BOARD: &str = "eden:collage_board";
const PAPER: &str = "eden:collage_paper";
const PEGS: &str = "test:pegs";
const SORTER: &str = "test:sorter";
const TAG: &str = "test:tag";
/// A closed container, whose one shelf nobody but its owner sees, and nobody owns.
const LOCKER: &str = "test:locker";
/// A rail whose one place takes cups alone, and a tray whose first place takes cups and whose second takes tags.
const RAIL: &str = "test:cup_rail";
const TRAY: &str = "test:tray";

/// The made-up rail of two hooks with a body's place beside them, the table near it that sorts a held tag onto a hook
/// or onto a locker's shelf, the tag and the locker.
fn made_up() -> [(&'static str, Json); 6] {
    let select = r#""select": { "of": "free_slots", "kind": "test:pegs", "in": "parent", "anchor": "me",
        "order": "nearest", "rank": 1 }"#;
    let sort = |take: &str| {
        format!(
            r#"{{ "who": "anyone", "starts": "act",
          "takes": {{ "item": {{ "type": "thing", "select": {{ "of": "things", "in": "held", "anchor": "me",
              "order": "nearest", "rank": 1 }} }}, "hook": {{ {take} }} }},
          "needs": [{{ "need": "held_by_actor", "thing": {{ "arg": "item" }} }}],
          "steps": [{{ "step": "walk_to", "point": {{ "arg": "hook" }} }}, {{ "step": "put", "slot": {{ "arg": "hook" }} }}],
          "effects": [{{ "change": "reparent", "what": {{ "arg": "item" }}, "into": {{ "arg": "hook" }},
            "event": "sorted" }}] }}"#
        )
    };
    let sorter = format!(
        r#"{{ "format": "souls-entry/1", "kind": "test:sorter", "owner": "thing",
      "forms": {{ "sort": {}, "sort_unsaid": {}, "sort_away": {}, "sort_tray": {} }} }}"#,
        sort(&format!(r#""type": "slot", {select}"#)),
        sort(r#""type": "slot""#),
        sort(
            r#""type": "slot", "select": { "of": "free_slots", "kind": "test:locker", "in": "here", "anchor": "me",
        "order": "nearest", "rank": 1 }"#
        ),
        sort(
            r#""type": "slot", "select": { "of": "free_slots", "kind": "test:tray", "in": "here", "anchor": "me",
        "order": "nearest", "rank": 1 }"#
        ),
    );
    // The rail's and the tray's own act, over their own places (`in` `this`).
    let stow = sort(
        r#""type": "slot", "select": { "of": "free_slots", "in": "this", "anchor": "me", "order": "nearest",
        "rank": 1 }"#,
    );
    // The same with no hand needed: a tag on the ground is moved into its place, as a bicycle is wheeled into a rack.
    let tuck = r#"{ "who": "anyone", "starts": "act",
      "takes": { "item": { "type": "thing", "select": { "of": "things", "kind": "test:tag", "in": "here",
          "anchor": "me", "order": "nearest", "rank": 1 } },
        "hook": { "type": "slot", "select": { "of": "free_slots", "in": "this", "anchor": "me", "order": "nearest",
          "rank": 1 } } },
      "needs": [{ "need": "slot_free", "slot": { "arg": "hook" } }],
      "steps": [{ "step": "walk_to", "point": { "arg": "hook" } }, { "step": "put", "slot": { "arg": "hook" } }],
      "effects": [{ "change": "reparent", "what": { "arg": "item" }, "into": { "arg": "hook" }, "event": "tucked" }] }"#;
    let front = r#""points": { "front": { "role": "stand", "at_mm": [0, 0, 700], "yaw_mdeg": 180000 } },
      "geometry": { "bounds_mm": [1000, 900, 400] }"#;
    let rail = format!(
        r#"{{ "format": "souls-entry/1", "kind": "test:cup_rail", "owner": "thing", {front},
      "slots": {{ "peg": {{ "admits": "thing", "kinds": ["test:cup"], "most": 1, "at_mm": [0, 800, 0],
        "stand": "front" }} }}, "forms": {{ "stow": {stow} }} }}"#
    );
    let tray = format!(
        r#"{{ "format": "souls-entry/1", "kind": "test:tray", "owner": "thing", {front},
      "slots": {{ "cups": {{ "admits": "thing", "kinds": ["test:cup"], "most": 1, "at_mm": [300, 800, 0],
          "stand": "front" }},
        "tags": {{ "admits": "thing", "kinds": ["test:tag"], "most": 1, "at_mm": [-300, 800, 0],
          "stand": "front" }} }}, "forms": {{ "stow": {stow}, "tuck": {tuck} }} }}"#
    );
    [
        (
            PEGS,
            parse(
                r#"{ "format": "souls-entry/1", "kind": "test:pegs", "owner": "thing",
      "points": { "front": { "role": "stand", "at_mm": [0, 0, 700], "yaw_mdeg": 180000 },
        "by": { "role": "stand", "at_mm": [1500, 0, 600] } },
      "slots": { "hook_1": { "admits": "thing", "most": 1, "at_mm": [-300, 1200, 0], "stand": "front" },
        "hook_2": { "admits": "thing", "most": 1, "at_mm": [300, 1200, 0], "stand": "front" },
        "nook": { "admits": "body", "most": 1, "at_mm": [1500, 0, 0], "stand": "by" } },
      "geometry": { "bounds_mm": [1000, 1400, 100] },
      "forms": { "lean": { "who": "anyone", "starts": "act",
        "takes": { "place": { "type": "slot",
          "select": { "of": "free_slots", "in": "this", "anchor": "me", "order": "nearest", "rank": 1 } } },
        "needs": [{ "need": "slot_free", "slot": { "arg": "place" } }],
        "steps": [{ "step": "walk_to", "point": { "arg": "place" } }],
        "effects": [{ "change": "reparent", "what": "actor", "into": { "arg": "place" }, "event": "leaned" }] } } }"#,
            )
            .unwrap(),
        ),
        (
            LOCKER,
            parse(
                r#"{ "format": "souls-entry/1", "kind": "test:locker", "owner": "thing",
      "points": { "front": { "role": "stand", "at_mm": [0, 0, 900], "yaw_mdeg": 180000 } },
      "slots": { "shelf": { "admits": "thing", "most": 1, "at_mm": [0, 1000, 0], "stand": "front" } },
      "closed": { "audience": { "rule": "owner" }, "fields": [] },
      "geometry": { "bounds_mm": [1600, 1800, 1000] } }"#,
            )
            .unwrap(),
        ),
        (SORTER, parse(&sorter).unwrap()),
        (RAIL, parse(&rail).unwrap()),
        (TRAY, parse(&tray).unwrap()),
        (
            TAG,
            parse(
                r#"{ "format": "souls-entry/1", "kind": "test:tag", "owner": "thing",
      "geometry": { "bounds_mm": [100, 20, 60] },
      "forms": { "take": { "who": "anyone", "starts": "act", "needs": [{ "need": "hand", "free": true }],
        "steps": [{ "step": "take" }],
        "effects": [{ "change": "reparent", "what": "this", "into": "actor_hand", "event": "taken" }] },
        "sort_out": { "who": "anyone", "starts": "act",
          "takes": { "hook": { "type": "slot", "select": { "of": "free_slots", "kind": ["test:cup_rail", "test:tray"],
            "in": "here", "anchor": "me", "order": "nearest", "rank": 1 } } },
          "needs": [{ "need": "held_by_actor" }],
          "steps": [{ "step": "walk_to", "point": { "arg": "hook" } }, { "step": "put", "slot": { "arg": "hook" } }],
          "effects": [{ "change": "reparent", "what": "this", "into": { "arg": "hook" }, "event": "sorted" }] },
        "slide": { "who": "anyone", "starts": "act",
          "takes": { "hook": { "type": "slot", "select": { "of": "free_slots", "kind": "test:tray", "in": "here",
            "anchor": "me", "order": "nearest", "rank": 1 } } },
          "needs": [],
          "steps": [{ "step": "walk_to", "point": { "arg": "hook" } }, { "step": "put", "slot": { "arg": "hook" } }],
          "effects": [{ "change": "reparent", "what": "this", "into": { "arg": "hook" }, "event": "slid" }] } },
      "motion": { "how": "one_hand" }, "loose": { "ever": true } }"#,
            )
            .unwrap(),
        ),
    ]
}

/// The test world's entries with the collage's and the made-up ones.
fn with_these() -> Json {
    let Json::Obj(mut all) = entries() else {
        unreachable!("the entries")
    };
    for (kind, text) in [
        (
            BOARD,
            include_str!("../../../../../content/kinds/collage/collage_board.json"),
        ),
        (
            PAPER,
            include_str!("../../../../../content/kinds/collage/collage_paper.json"),
        ),
    ] {
        all.push((kind.into(), parse(text).unwrap()));
    }
    all.extend(made_up().map(|(k, e)| (k.to_owned(), e)));
    Json::Obj(all)
}

fn board() -> Id {
    id(120)
}
fn far_board() -> Id {
    id(121)
}
fn papers() -> [Id; 2] {
    [id(122), id(123)]
}
fn pegs() -> Id {
    id(124)
}
fn sorter() -> Id {
    id(125)
}
fn tags() -> [Id; 2] {
    [id(126), id(127)]
}

/// Clear ground west of the fixtures: the nearer board's place, µm.
fn spot(dx: i64, dz: i64) -> Vec3 {
    Vec3::new(-54_000_000 + dx, 0, 40_000_000 + dz)
}
/// Where the two walkers stand: 2.2 m from the nearer board, the first a little west of its middle.
fn stands() -> [Vec3; 2] {
    [spot(-100_000, 2_200_000), spot(900_000, 2_200_000)]
}

fn walkers((town, ground): (Town, Id)) -> Result<Bodies, replica::effects::Refusal> {
    let [a, b] = stands();
    let mut all = bodies_on(town, ground, [(ground, a), (ground, b)])?;
    // The hooks' third place, a body's, as a served world registers it.
    all.add_place(sim::slots::PlaceAt {
        thing: pegs(),
        place: replica::moves::Place {
            slot: 3,
            height: 0,
            stand: [0, 600_000],
        },
        point: spot(1_500_000, 5_000_000),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
    })?;
    Ok(all)
}

/// What fills a place at the start: `thing` of `kind` in slot `slot` of `on`.
fn inside(thing: Id, kind: &str, on: Id, slot: u64) -> (Id, Change) {
    let (parent, mut change) = create(thing, kind, on, Vec3::ZERO);
    if let Change::Create { pose, .. } = &mut change {
        pose.frame.slot = Some(slot);
        pose.support = Support::Slot;
    }
    (parent, change)
}

/// The test world with two boards, two papers, the hooks, the table and two tags, the nearer board private to the
/// second walker's Soul when `private`, `full` things in places, and `more`.
fn laid_out(private: bool, full: &[(Id, &str, Id, u64)], more: Vec<(Id, Change)>) -> Replica {
    let g = ground();
    let near = |i: usize, dx: i64| {
        let s = stands()[i];
        Vec3::new(s.x + dx, 0, s.z)
    };
    let mut nearer = create(board(), BOARD, g, spot(0, 0));
    if let Change::Create { fields, .. } = &mut nearer.1
        && private
    {
        fields.insert(replica::who_may::F_OWNER, w2().to_value());
        fields.insert(replica::who_may::F_ACCESS, Value::Uint(2));
    }
    let mut all = built();
    for (who, at) in [w1(), w2()].into_iter().zip(stands()) {
        for (_, c) in &mut all {
            if let Change::Create { node, pose, .. } = c
                && *node == who
            {
                pose.position = at;
            }
        }
    }
    all.extend([
        nearer,
        create(far_board(), BOARD, g, spot(-5_000_000, 0)),
        create(papers()[0], PAPER, g, near(0, 300_000)),
        create(papers()[1], PAPER, g, near(1, 300_000)),
        create(pegs(), PEGS, g, spot(0, 5_000_000)),
        create(sorter(), SORTER, g, spot(0, 3_200_000)),
        create(tags()[0], TAG, g, near(0, -300_000)),
        create(tags()[1], TAG, g, near(1, -300_000)),
    ]);
    all.extend(full.iter().map(|(t, k, on, s)| inside(*t, k, *on, *s)));
    all.extend(more);
    world_of(zone_place(), all)
}

struct Laid {
    run: Run,
    made: Replica,
    sent: u64,
}

impl Laid {
    fn new(private: bool, full: &[(Id, &str, Id, u64)]) -> Laid {
        let made = laid_out(private, full, Vec::new());
        Laid::from(made, Mem::with(Vec::new()))
    }

    fn from(made: Replica, store: Mem) -> Laid {
        Laid::in_town(made, store, town)
    }

    fn in_town(made: Replica, store: Mem, town: fn() -> (Town, Id)) -> Laid {
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.lockstep = true;
        cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| walkers(town())));
        cfg.engine = Some((tree_rules(), Vec::new()));
        let rules = Rules {
            kinds: with_these().into(),
            moves: Json::Obj(Vec::new()),
        };
        let world =
            answers::start(made.frozen(), rules, store.clone(), cfg).expect("the world starts");
        let run = Run {
            world,
            store,
            path: std::path::PathBuf::new(),
        };
        Laid { run, made, sent: 0 }
    }

    /// Sends each act (Soul, verb, target, arguments) to arrive at `tick`, runs to `to`, and gives each one's final
    /// answer, in order: its receipt, or its refusal's name and words. An act with none by then is left open.
    fn acts(
        &mut self,
        tick: i64,
        to: i64,
        acts: &[(Id, &str, Id, BTreeMap<u64, Value>)],
    ) -> Vec<Result<(), (String, String)>> {
        let replies: Vec<_> = acts
            .iter()
            .map(|(soul, verb, on, args)| {
                self.sent += 1;
                let (tx, rx) = std::sync::mpsc::channel();
                let bytes = intent_bytes(*soul, self.sent, verb, Some(*on), args.clone());
                self.run
                    .world
                    .events
                    .send(answers::Event::ArrivalAt {
                        tick,
                        bytes,
                        reply: tx,
                    })
                    .unwrap();
                rx
            })
            .collect();
        let (done, ran) = std::sync::mpsc::channel();
        self.run
            .world
            .events
            .send(answers::Event::RunTo { tick: to, done })
            .unwrap();
        ran.recv().unwrap();
        replies
            .iter()
            .zip(acts)
            .map(|(rx, (_, verb, ..))| {
                let ends: Vec<_> = rx
                    .try_iter()
                    .filter(|f| answers::progress_of(f).is_none())
                    .collect();
                assert_eq!(ends.len(), 1, "{verb}: one final answer, never left open");
                answer_in(&ends[0])
                    .1
                    .map(|_| ())
                    .map_err(|e| (e, detail_in(&ends[0])))
            })
            .collect()
    }

    fn one(
        &mut self,
        tick: i64,
        to: i64,
        soul: Id,
        verb: &str,
        on: Id,
        args: BTreeMap<u64, Value>,
    ) -> Result<(), (String, String)> {
        self.acts(tick, to, &[(soul, verb, on, args)]).remove(0)
    }

    fn now(&self) -> Replica {
        self.run.replay_on(self.made.frozen())
    }
}

/// A refusal's words in its answer frame (field 8).
fn detail_in(frame: &[u8]) -> String {
    let Value::Map(m) = decode(frame).unwrap().value else {
        panic!("a frame")
    };
    let Some(Value::Map(a)) = m.get(&2) else {
        panic!("an answer")
    };
    match a.get(&8) {
        Some(Value::Bytes(b)) => String::from_utf8(b.clone()).unwrap(),
        _ => String::new(),
    }
}

fn none() -> BTreeMap<u64, Value> {
    BTreeMap::new()
}

/// Argument `key` as slot `slot` of `on`, as the wire names a place of another thing.
fn place(key: &str, on: Id, slot: u64) -> BTreeMap<u64, Value> {
    BTreeMap::from([(
        1,
        Value::Array(vec![Value::Array(vec![
            Value::Bytes(key.as_bytes().to_vec()),
            Value::Array(vec![on.to_value(), Value::Uint(slot)]),
        ])]),
    )])
}

/// The take of `thing` by `who`, then `verb` on `on` with `args`: the second's answer.
fn take_then(
    w: &mut Laid,
    who: Id,
    thing: Id,
    verb: &str,
    on: Id,
    args: BTreeMap<u64, Value>,
) -> Result<(), (String, String)> {
    w.one(1, 200, who, "test:take", thing, none())
        .expect("taken in the hand");
    let got = w.one(201, 800, who, verb, on, args);
    println!("#8745 {verb}: {got:?}");
    got
}

/// With the place named, both acts are done: the fill is all that was missing.
#[test]
fn i8745_a_place_on_another_thing_named_by_the_caller_is_taken() {
    let mut w = Laid::new(false, &[]);
    take_then(
        &mut w,
        w1(),
        papers()[0],
        "eden:mount",
        papers()[0],
        place("patch", board(), 5),
    )
    .expect("mounted on the named patch");
    assert_eq!(parent(&w.now(), papers()[0]), (Some(board()), Some(5)));
    w.run.stop();

    let mut w = Laid::new(false, &[]);
    take_then(
        &mut w,
        w1(),
        tags()[0],
        "test:sort",
        sorter(),
        place("hook", pegs(), 2),
    )
    .expect("sorted onto the named hook");
    assert_eq!(parent(&w.now(), tags()[0]), (Some(pegs()), Some(2)));
    w.run.stop();

    // A rack of its own kind that borrows the board's entry by its map row (field 27): the entry's places are its own.
    let lent = borrowing(
        create(id(140), RACK, ground(), spot(0, -4_000_000)),
        BOARD,
        &[],
    );
    let mut w = Laid::from(laid_out(false, &[], vec![lent]), Mem::with(Vec::new()));
    let args = place("patch", id(140), 1);
    take_then(&mut w, w1(), papers()[0], "eden:mount", papers()[0], args)
        .expect("mounted on the borrowed entry's patch");
    assert_eq!(parent(&w.now(), papers()[0]), (Some(id(140)), Some(1)));
    w.run.stop();
}

/// The collage paper mounted from its own offer: on the nearer board, on the free patch nearest the Soul.
#[test]
fn i8745_paper_is_mounted_on_the_nearest_boards_nearest_free_patch() {
    // patch_5 (slot 5) is the front row's middle, nearest the Soul; with it filled, patch_4 is.
    for (full, slot) in [(Vec::new(), 5), (vec![(id(130), PAPER, board(), 5)], 4)] {
        let mut w = Laid::new(false, &full);
        take_then(&mut w, w1(), papers()[0], "eden:mount", papers()[0], none()).expect("mounted");
        assert_eq!(
            parent(&w.now(), papers()[0]),
            (Some(board()), Some(slot)),
            "the nearest free patch, never a taken one"
        );
        w.run.stop();
    }
}

/// A full board is passed over for the next one; with every board full the refusal says what was sought and what to
/// do, and the paper stays in the hand. A board private to someone else is never given, as it is never a seat.
#[test]
fn i8745_a_full_or_private_board_is_passed_over_and_none_free_says_what_was_sought() {
    let filled = |on: Id, from: u64| (1..=6).map(move |s| (id(from + s), PAPER, on, s));
    let nearer: Vec<_> = filled(board(), 130).collect();
    for (private, full) in [(false, nearer.clone()), (true, Vec::new())] {
        let mut w = Laid::new(private, &full);
        take_then(&mut w, w1(), papers()[0], "eden:mount", papers()[0], none())
            .expect("mounted on the other board");
        assert_eq!(
            parent(&w.now(), papers()[0]).0,
            Some(far_board()),
            "private {private}"
        );
        w.run.stop();
    }
    let all: Vec<_> = nearer.into_iter().chain(filled(far_board(), 140)).collect();
    let mut w = Laid::new(false, &all);
    let got = take_then(&mut w, w1(), papers()[0], "eden:mount", papers()[0], none());
    assert_eq!(
        got,
        Err((
            "thing.none-selected".to_owned(),
            "patch: no eden:collage_board with a place free to you within 20 m; next: empty a place on one, or stand \
             within 20 m of one with a free place"
                .to_owned()
        ))
    );
    assert_eq!(parent(&w.now(), papers()[0]).0, Some(w1()), "in the hand");
    w.run.stop();
}

/// The made-up table: a held tag goes onto the hook nearest the Soul that is free; a place the form does not say how to
/// choose is still the caller's to name; with both hooks full it says what it sought.
#[test]
fn i8745_a_made_up_tables_place_is_filled_by_its_select_alone() {
    let hooks = |n: u64| -> Vec<_> { (1..=n).map(|s| (id(130 + s), TAG, pegs(), s)).collect() };
    for (form, full, then) in [
        ("test:sort", 0, Ok(1)),
        ("test:sort", 1, Ok(2)),
        ("test:sort_unsaid", 0, Err(("arg-missing", "hook"))),
        (
            "test:sort",
            2,
            Err((
                "thing.none-selected",
                "hook: no test:pegs with a place free to you beside it; next: empty a place on one, or put one with \
                 a free place beside it",
            )),
        ),
    ] {
        let mut w = Laid::new(false, &hooks(full));
        let got = take_then(&mut w, w1(), tags()[0], form, sorter(), none());
        let at = parent(&w.now(), tags()[0]);
        match then {
            Ok(slot) => {
                got.expect("sorted");
                assert_eq!(at, (Some(pegs()), Some(slot)), "{form}, {full} full");
            }
            Err((name, words)) => {
                let (n, said) = got.expect_err("refused");
                assert_eq!(n, name, "{form}, {full} full");
                assert!(said.contains(words), "{form}: {said}");
                assert_eq!(at.0, Some(w1()), "still in the hand");
            }
        }
        w.run.stop();
    }
}

/// Two racks of hooks as near the Soul, each stood at as near it: the choice is not the world's, as for two benches.
#[test]
fn i8745_two_things_as_near_are_refused_ambiguous() {
    // The first walker stands at x -100 mm, its tag in hand: the hooks at x 0 mirrored about it.
    let twin = create(id(131), PEGS, ground(), spot(-200_000, 5_000_000));
    let made = laid_out(false, &[(id(130), TAG, w1(), 1)], vec![twin]);
    let mut w = Laid::from(made, Mem::with(Vec::new()));
    let got = w.one(1, 400, w1(), "test:sort", sorter(), none());
    println!("#8745 two as near: {got:?}");
    assert_eq!(got.map_err(|e| e.0), Err("arg-ambiguous".to_owned()));
    w.run.stop();
}

/// Two Souls who leave the place out in one tick, with one patch free on the nearer board: both are given it, the
/// first mounts, the second is refused by name when it comes to put, its paper in its hand, and asked again it is
/// given a patch of the other board. Read back from its log it is the same world, by its hash, and run again from the
/// start each Soul has the same answer and each paper the same patch.
#[test]
fn i8745_two_souls_given_one_place_at_once_never_share_it_and_a_replay_is_the_same() {
    use replica::hash::state_hash;
    let full: Vec<_> = [1, 2, 3, 4, 6]
        .map(|s| (id(130 + s), PAPER, board(), s))
        .to_vec();
    let [one, two] = papers();
    let once = || {
        let mut w = Laid::new(false, &full);
        for got in w.acts(
            1,
            200,
            &[
                (w1(), "test:take", one, none()),
                (w2(), "test:take", two, none()),
            ],
        ) {
            got.expect("taken");
        }
        let got = w.acts(
            201,
            1_000,
            &[
                (w1(), "eden:mount", one, none()),
                (w2(), "eden:mount", two, none()),
            ],
        );
        println!("#8745 two at once: {got:?}");
        let r = w.now();
        let at = [parent(&r, one), parent(&r, two)];
        let there = at.iter().filter(|p| p.0 == Some(board())).count();
        assert_eq!(there, 1, "the one free patch holds one paper: {at:?}");
        let lost = usize::from(got[0].is_ok());
        assert!(got[1 - lost].is_ok(), "one mounts: {got:?}");
        let (name, words) = got[lost].clone().expect_err("the other is refused");
        assert_eq!(name, "slot-occupied");
        assert!(words.contains("next: "), "with a next step: {words}");
        let who = [w1(), w2()][lost];
        assert_eq!(at[lost].0, Some(who), "its paper still in its hand");
        w.one(1_001, 1_800, who, "eden:mount", papers()[lost], none())
            .expect("asked again: mounted");
        let r = w.now();
        assert_eq!(parent(&r, papers()[lost]).0, Some(far_board()));
        let hash = state_hash(r.tree()).expect("a hash");
        let Laid { run, made, .. } = w;
        let store = run.store.clone();
        run.stop();
        // Started again on its log.
        let again = Laid::from(made, store);
        let read = state_hash(again.now().tree()).expect("a hash");
        again.run.stop();
        assert_eq!(hash, read, "the log reads back to the same world");
        // A fresh run's state also holds when it was started, so two are compared by their answers and places.
        (got, papers().map(|p| parent(&r, p)))
    };
    assert_eq!(once(), once(), "the same acts choose the same places");
}

/// A board in a closed locker nobody has opened to the Soul is never given, named or counted: the next board is, and
/// with that one full the words are those of a world with no such board. Named by the caller it is no place at all, and
/// the locker's own shelf is never given either.
#[test]
fn i8745_a_place_in_a_closed_locker_is_never_given_or_told() {
    let full: Vec<_> = (1..=6)
        .map(|s| (id(140 + s), PAPER, far_board(), s))
        .collect();
    let locked = || {
        vec![
            create(id(150), LOCKER, ground(), spot(0, 1_000_000)),
            inside(id(151), BOARD, id(150), 1),
        ]
    };
    // The near board full too, so only the locked one has a place free.
    let near: Vec<_> = (1..=6).map(|s| (id(130 + s), PAPER, board(), s)).collect();
    let all: Vec<_> = near.iter().chain(&full).copied().collect();
    let ask = |full: &[(Id, &str, Id, u64)], more, verb: &str, thing: Id, on: Id, args| {
        let mut w = Laid::from(laid_out(false, full, more), Mem::with(Vec::new()));
        let got = take_then(&mut w, w1(), thing, verb, on, args);
        let at = parent(&w.now(), thing);
        w.run.stop();
        (got, at)
    };
    let paper = papers()[0];
    let (got, at) = ask(&near, locked(), "eden:mount", paper, paper, none());
    got.expect("mounted");
    assert_eq!(at.0, Some(far_board()), "never the locked board");

    let (with, at) = ask(&all, locked(), "eden:mount", paper, paper, none());
    let (without, _) = ask(&all, Vec::new(), "eden:mount", paper, paper, none());
    assert_eq!(
        with, without,
        "the locked board changes nothing that is said"
    );
    assert_eq!(
        with.expect_err("none free").0,
        "thing.none-selected",
        "none is free"
    );
    assert_eq!(at.0, Some(w1()), "still in the hand");

    let named = place("patch", id(151), 5);
    let (got, _) = ask(&[], locked(), "eden:mount", paper, paper, named);
    assert_eq!(
        got,
        Err(("slot-unknown".to_owned(), "patch: slot 5".to_owned()))
    );

    let empty = vec![create(id(150), LOCKER, ground(), spot(0, 1_000_000))];
    let (got, _) = ask(&[], empty, "test:sort_away", tags()[0], sorter(), none());
    assert_eq!(got.expect_err("no shelf is given").0, "thing.none-selected");
}

/// A board in another Soul's hand offers no place until it is set down: the next board is given.
#[test]
fn i8745_a_carried_board_is_passed_over() {
    let held = inside(id(152), BOARD, w2(), 1);
    let near: Vec<_> = (1..=6).map(|s| (id(130 + s), PAPER, board(), s)).collect();
    let mut w = Laid::from(laid_out(false, &near, vec![held]), Mem::with(Vec::new()));
    take_then(&mut w, w1(), papers()[0], "eden:mount", papers()[0], none()).expect("mounted");
    assert_eq!(parent(&w.now(), papers()[0]).0, Some(far_board()));
    w.run.stop();
}

/// #8725: hooks with a body in the place beside them are in use, so nobody takes them away; a tag put on a hook moves
/// nothing from under that body, so it goes on as before, left out or named, and never into the body's place.
#[test]
fn i8745_a_thing_somebody_uses_still_takes_what_is_put_on_it() {
    for args in [none(), place("hook", pegs(), 1)] {
        let mut w = Laid::new(false, &[]);
        w.one(1, 400, w2(), "test:lean", pegs(), none())
            .expect("the second Soul has the place beside the hooks");
        assert_eq!(parent(&w.now(), w2()), (Some(pegs()), Some(3)));
        w.one(401, 600, w1(), "test:take", tags()[0], none())
            .expect("taken in the hand");
        let got = w.one(601, 1_200, w1(), "test:sort", sorter(), args);
        println!("#8745 in use: {got:?}");
        got.expect("sorted");
        assert_eq!(parent(&w.now(), tags()[0]), (Some(pegs()), Some(1)));
        assert_eq!(parent(&w.now(), w2()), (Some(pegs()), Some(3)));
        w.run.stop();
    }
}

/// A place whose kinds do not take the thing is passed over. Before, the world chose it: a thing with solids was refused
/// (`child-not-admitted`) at each ask, and one without, as this tag, was put into it and the act done. The nearer place of one tray takes cups alone; the rail, nearer still, has no
/// other. Left out, by the tag's own act or the tray's, the tag goes into the tray's second place. With nothing that
/// takes it, and with the one place that does taken, the refusal says which of the two it is, and the tag stays in the
/// hand. Each world reads back from its log by its hash.
#[test]
fn i8745_a_place_that_does_not_take_the_thing_is_passed_over() {
    use replica::hash::state_hash;
    let (rail, tray) = (id(160), id(161));
    let near_rail = || create(rail, RAIL, ground(), spot(-2_500_000, 3_500_000));
    let far_tray = || create(tray, TRAY, ground(), spot(-2_500_000, 6_000_000));
    let tag = tags()[0];
    let shown = replica::world_model::show;
    let taken = [(id(162), TAG, tray, 2)];
    let sought = |what: &str, next: &str| {
        (
            "thing.none-selected",
            format!(
                "hook: no test:cup_rail or test:tray with a place {what} {} within 20 m; next: {next}",
                shown(tag)
            ),
        )
    };
    let none_takes = "put it somewhere else, or ask with a thing one of them takes";
    type Case<'a> = (
        &'a str,
        Vec<(Id, Change)>,
        &'a [(Id, &'a str, Id, u64)],
        Result<(), (&'a str, String)>,
    );
    let cases: [Case; 7] = [
        ("sort_out", vec![far_tray()], &[], Ok(())),
        ("sort_out", vec![near_rail(), far_tray()], &[], Ok(())),
        (
            "sort_out",
            vec![near_rail()],
            &[],
            Err(sought("open to you that takes", none_takes)),
        ),
        (
            "sort_out",
            vec![near_rail(), far_tray()],
            &taken,
            Err(sought(
                "free to you that takes",
                "empty a place that takes it, or stand within 20 m of one with a free place",
            )),
        ),
        ("stow", vec![far_tray()], &[], Ok(())),
        (
            "stow",
            vec![near_rail()],
            &[],
            Err((
                "child-not-admitted",
                format!(
                    "hook: no place of {} takes {}; next: {none_takes}",
                    shown(rail),
                    shown(tag)
                ),
            )),
        ),
        (
            "stow",
            vec![far_tray()],
            &taken,
            Err((
                "place.none-free",
                "hook; next: wait until one is free, or ask for another place".to_owned(),
            )),
        ),
    ];
    for (n, (form, mut things, full, then)) in cases.into_iter().enumerate() {
        let on = match (form, &things[0]) {
            ("stow", (_, Change::Create { node, .. })) => *node,
            _ => tag,
        };
        // What is on the tray is made after the tray.
        things.extend(full.iter().map(|(t, k, on, s)| inside(*t, k, *on, *s)));
        let made = laid_out(false, &[], things);
        let mut w = Laid::from(made, Mem::with(Vec::new()));
        let got = take_then(&mut w, w1(), tag, &format!("test:{form}"), on, none());
        let r = w.now();
        let at = parent(&r, tag);
        match then {
            Ok(()) => {
                got.unwrap_or_else(|e| panic!("{n}: {e:?}"));
                assert_eq!(at, (Some(tray), Some(2)), "{n}");
                // The walk went to the thing it was given a place on, never to the nearer rail: it ends within a form's
                // reach of the tray, 2.5 m beyond the rail.
                let t = r.tree();
                let me = t.node(t.handle(w1()).unwrap()).unwrap();
                let stood = me.place().expect("where the Soul stands").position;
                let to = |z: i64| sim::spots::flat(stood, spot(-2_500_000, z));
                println!("#8745 {n}: stood {} from the tray", to(6_000_000));
                assert!(to(6_000_000) <= 2_000_000, "{n}: by the tray: {stood:?}");
                assert!(
                    to(6_000_000) < to(3_500_000),
                    "{n}: past the rail: {stood:?}"
                );
            }
            Err((name, words)) => {
                assert_eq!(got, Err((name.to_owned(), words)), "{n}");
                assert_eq!(at.0, Some(w1()), "{n}: still in the hand");
            }
        }
        let hash = state_hash(r.tree()).expect("a hash");
        let Laid { run, made, .. } = w;
        let store = run.store.clone();
        run.stop();
        let again = Laid::from(made, store);
        let read = state_hash(again.now().tree()).expect("a hash");
        again.run.stop();
        assert_eq!(hash, read, "{n}: the log reads back to the same world");
    }
}

/// #8799: a put whose act's own thing the Soul does not carry, into a place on another thing: the table that sorts a held
/// tag onto a tray, and a tag on the ground slid onto one. The place counts only when that thing is in reach from its
/// stand point, less what a walk may end short. With a tray 8 m off alone, the act is refused before anybody walks, with
/// the distance and the step that works, and so with one 4.5 m off, no spot beside it being near enough; with a second in
/// reach, that one is given though the first is nearer to the Soul. Each log reads back to the same world.
#[test]
fn i8799_a_place_the_put_cannot_reach_from_is_passed_over_before_the_walk() {
    use replica::hash::state_hash;
    let (a, b) = (id(160), id(161));
    let tray = |who, x, z| create(who, TRAY, ground(), spot(x, z));
    let tag = tags()[0];
    // Each: the act, what it is asked of, whether the tag is taken in the hand first, the thing's half size and the trays;
    // then the tray given, or how far off it is.
    type Case = (
        &'static str,
        Id,
        bool,
        i64,
        Vec<(Id, Change)>,
        Result<Id, i64>,
    );
    let cases: [Case; 5] = [
        // The table at (0, 3.2) m, a tray's stand point 0.7 m north of it, so 8 m from the table.
        (
            "sort_tray",
            sorter(),
            true,
            0,
            vec![tray(a, 0, 10_500_000)],
            Err(8_000),
        ),
        // The nearer to the Soul, its stand point 1.56 m from the table, out of the reach; then one 1.08 m off.
        (
            "sort_tray",
            sorter(),
            true,
            0,
            vec![tray(a, -1_200_000, 1_500_000), tray(b, 600_000, 3_400_000)],
            Ok(b),
        ),
        (
            "sort_tray",
            sorter(),
            true,
            0,
            vec![tray(a, 0, 7_000_000)],
            Err(4_500),
        ),
        // The tag on the ground at (-0.4, 2.2) m.
        (
            "slide",
            tag,
            false,
            50,
            vec![tray(a, -400_000, 9_500_000)],
            Err(8_000),
        ),
        (
            "slide",
            tag,
            false,
            50,
            vec![tray(a, -400_000, 9_500_000), tray(b, -400_000, 2_400_000)],
            Ok(b),
        ),
    ];
    for (n, (form, on, held, half, trays, then)) in cases.into_iter().enumerate() {
        let made = laid_out(false, &[], trays);
        let mut w = Laid::from(made, Mem::with(Vec::new()));
        let verb = format!("test:{form}");
        let got = if held {
            take_then(&mut w, w1(), tag, &verb, on, none())
        } else {
            let got = w.one(1, 600, w1(), &verb, on, none());
            println!("#8799 {verb}: {got:?}");
            got
        };
        let r = w.now();
        let at = parent(&r, tag);
        let t = r.tree();
        let stood = t
            .node(t.handle(w1()).unwrap())
            .unwrap()
            .place()
            .expect("where the Soul stands")
            .position;
        match then {
            Ok(to) => {
                got.unwrap_or_else(|e| panic!("{n}: {e:?}"));
                assert_eq!(at, (Some(to), Some(2)), "{n}");
            }
            Err(gap) => {
                let show = replica::world_model::show;
                let reach = 1_500 + half;
                assert_eq!(
                    got,
                    Err((
                        "out-of-reach".to_owned(),
                        format!(
                            "hook: {gap} mm to {} from where a body puts things on {}, reach {reach} mm; \
                             next: bring the two nearer, until that is {reach} mm or less, then ask again",
                            show(on),
                            show(a)
                        )
                    )),
                    "{n}"
                );
                let held_by = if held { w1() } else { ground() };
                assert_eq!(at.0, Some(held_by), "{n}: the tag stays");
                assert_eq!(stood, stands()[0], "{n}: nobody walked");
            }
        }
        let hash = state_hash(t).expect("a hash");
        let Laid { run, made, .. } = w;
        let store = run.store.clone();
        run.stop();
        let again = Laid::from(made, store);
        let read = state_hash(again.now().tree()).expect("a hash");
        again.run.stop();
        assert_eq!(hash, read, "{n}: the log reads back to the same world");
    }
}

/// #8799, a measurement run by hand: what an ask costs the world in a hall of 1,029 trays, two places each, all within 20 m
/// of the Soul and none near enough to the table that sorts onto them, so every place is read in both looks.
/// Against an ask refused before any place is read, in the same world.
#[test]
#[ignore = "a measurement, run by hand with nothing else running"]
#[allow(clippy::disallowed_methods)] // It measures real time, which no rule of the world reads.
fn i8799_what_a_hall_full_of_places_costs_one_ask() {
    let trays: Vec<_> = (0..49)
        .flat_map(|x| (0..21).map(move |z| (x, z)))
        .zip(1_000..)
        .map(|((x, z), n)| {
            let at = spot(-12_000_000 + x * 500_000, 7_000_000 + z * 500_000);
            create(id(n), TRAY, ground(), at)
        })
        .collect();
    let made = laid_out(false, &[(id(130), TAG, w1(), 1)], trays);
    let mut w = Laid::from(made, Mem::with(Vec::new()));
    let mut tick = 1;
    let mut least = |form: &str, name: &str| {
        (0..7)
            .map(|_| {
                let began = std::time::Instant::now();
                let got = w.one(tick, tick + 40, w1(), form, sorter(), none());
                let took = began.elapsed();
                tick += 41;
                assert_eq!(got.expect_err("refused").0, name, "{form}");
                took
            })
            .min()
            .unwrap()
    };
    let (bare, hall) = (
        least("test:sort_unsaid", "arg-missing"),
        least("test:sort_tray", "out-of-reach"),
    );
    println!("#8799 a hall of 1,029 trays: {hall:?}; an ask that reads none: {bare:?}");
    w.run.stop();
}

/// #8799, what the start does not know: a tray whose outline is 2.5 m from the table that sorts onto it. No spot by it
/// reaches the table, but a walk may end 1.3 m from an outline it cannot come nearer to, so the act is begun. The put
/// refuses it with how far the table is from where the Soul stands and what to do, and the tag stays in the hand.
#[test]
fn i8799_a_put_begun_beside_another_thing_and_out_of_reach_says_how_far() {
    let tray = create(id(160), TRAY, ground(), spot(0, 5_900_000));
    let mut w = Laid::from(laid_out(false, &[], vec![tray]), Mem::with(Vec::new()));
    let tag = tags()[0];
    let got = take_then(&mut w, w1(), tag, "test:sort_tray", sorter(), none());
    println!("#8799 begun beside and out of reach: {got:?}");
    let (name, words) = got.expect_err("refused");
    assert_eq!(name, "out-of-reach");
    let shown = replica::world_model::show(sorter());
    let said = format!(" mm to {shown} from where the body stands, reach 1500 mm; next: bring it");
    assert!(words.contains(&said), "{words}");
    let r = w.now();
    assert_eq!(parent(&r, tag).0, Some(w1()), "the tag stays in the hand");
    w.run.stop();
}

/// #8799: a thing in a closed locker nobody owns, with no way to stand near it, is refused `out-of-reach` and no word of
/// how far it is: from a few places that would tell where it is. The same thing in the open there is told, with no next
/// step, since bringing it nearer is what was refused.
#[test]
fn i8799_a_take_out_of_reach_never_tells_how_far_a_hidden_thing_is() {
    let tag = id(153);
    let take = |more: Vec<(Id, Change)>| {
        let made = laid_out(false, &[], more);
        // A block 5 m wide and deep round the place, 8 m from the walkers: nowhere within reach of it to stand.
        let mut w = Laid::in_town(made, Mem::with(Vec::new()), || {
            put_reach::walled(-6_000, [2_500, 2_500])
        });
        let got = w.one(1, 1_200, w1(), "test:take", tag, none());
        let at = parent(&w.now(), tag).0;
        w.run.stop();
        println!("#8799 a take with no way near: {got:?}");
        (got.expect_err("out of reach"), at)
    };
    let shut = spot(0, -6_000_000);
    let ((name, words), at) = take(vec![
        create(id(150), LOCKER, ground(), shut),
        inside(tag, TAG, id(150), 1),
    ]);
    assert_eq!((name.as_str(), words.as_str()), ("out-of-reach", ""));
    assert_eq!(at, Some(id(150)), "it stays in the locker");
    let ((name, words), _) = take(vec![create(tag, TAG, ground(), shut)]);
    assert_eq!(name, "out-of-reach");
    let shown = replica::world_model::show(tag);
    let said = format!(" mm to {shown} from where the body stands, reach ");
    assert!(words.contains(&said) && !words.contains("next:"), "{words}");
}

/// The answer of `verb` on a tray 3 m north of the nearer board, in a closed locker nobody owns when `shut`, with a loose
/// tag `off` µm east of the tray's stand point, `named` by the caller or left out.
fn put_in_tray(shut: bool, verb: &str, off: i64, named: bool) -> Result<(), (String, String)> {
    let (tray, tag, at) = (id(160), id(153), spot(0, -3_000_000));
    let mut more = vec![create(tag, TAG, ground(), spot(off, -2_300_000))];
    if shut {
        more.push(create(id(150), LOCKER, ground(), at));
        more.push(inside(tray, TRAY, id(150), 1));
    } else {
        more.push(create(tray, TRAY, ground(), at));
    }
    let item = BTreeMap::from([(
        1,
        Value::Array(vec![Value::Array(vec![
            Value::Bytes(b"item".to_vec()),
            tag.to_value(),
        ])]),
    )]);
    let mut w = Laid::from(laid_out(false, &[], more), Mem::with(Vec::new()));
    let got = w.one(1, 800, w1(), verb, tray, if named { item } else { none() });
    w.run.stop();
    println!("#8799 {verb}, shut {shut}, {off} µm off, named {named}: {got:?}");
    got
}

/// #8799: a put that is out of reach never tells where a place in a closed locker is. One the world chose the thing for
/// says only which argument; one whose thing the caller names is begun as before and judged from where the Soul stands.
/// The same tray in the open is told.
#[test]
fn i8799_a_put_out_of_reach_never_tells_where_a_hidden_place_is() {
    let far = |shut, named| {
        let (name, words) =
            put_in_tray(shut, "test:tuck", 6_000_000, named).expect_err("out of reach");
        assert_eq!(name, "out-of-reach", "{words}");
        words
    };
    assert_eq!(far(true, false), "item");
    let words = far(true, true);
    assert!(words.contains(" from where the body stands, "), "{words}");
    let words = far(false, true);
    assert!(words.contains(" from where it is put, "), "{words}");
}

/// #8799: an act that needs its thing in the hand (a tray's `stow`, the shape of the pantry's `stock`) is refused the
/// same, code and words, however near the thing the caller names lies: not in the hand, and to pick it up. So it never
/// tells how near a hidden tray is either.
#[test]
fn i8799_a_thing_named_that_must_be_in_the_hand_is_refused_the_same_near_and_far() {
    for shut in [true, false] {
        let all = [500_000, 1_400_000, 1_700_000, 3_000_000, 6_000_000]
            .map(|off| put_in_tray(shut, "test:stow", off, true).expect_err("not in the hand"));
        let (name, words) = &all[0];
        assert_eq!(name, "not_held", "{words}");
        assert!(words.contains("not in your hand; next: pick_up"), "{words}");
        assert!(all.iter().all(|a| a == &all[0]), "shut {shut}: {all:?}");
    }
}
