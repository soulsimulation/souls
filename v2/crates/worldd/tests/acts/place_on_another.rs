//! #8745: a place on another thing that the act leaves out. The collage paper's `mount` (its entry from
//! `content/kinds`) and a made-up sorting table's `sort` both put a held thing into a free place of another thing, and
//! their selects say which; named by the caller the act was always done, left out it was refused `arg-missing`. The
//! world now gives the first free place, in the select's own order.
use super::*;

const BOARD: &str = "eden:collage_board";
const PAPER: &str = "eden:collage_paper";
const PEGS: &str = "test:pegs";
const SORTER: &str = "test:sorter";
const TAG: &str = "test:tag";

/// The made-up rail of two hooks, the table beside it that sorts a held tag onto a hook, and the tag.
fn made_up() -> [(&'static str, Json); 3] {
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
      "forms": {{ "sort": {}, "sort_second": {}, "sort_unsaid": {} }} }}"#,
        sort(&format!(r#""type": "slot", {select}"#)),
        sort(&format!(r#""type": "slot", "of": ["hook_2"], {select}"#)),
        sort(r#""type": "slot""#),
    );
    [
        (
            PEGS,
            parse(
                r#"{ "format": "souls-entry/1", "kind": "test:pegs", "owner": "thing",
      "points": { "front": { "role": "stand", "at_mm": [0, 0, 700], "yaw_mdeg": 180000 } },
      "slots": { "hook_1": { "admits": "thing", "most": 1, "at_mm": [-300, 1200, 0], "stand": "front" },
        "hook_2": { "admits": "thing", "most": 1, "at_mm": [300, 1200, 0], "stand": "front" } },
      "geometry": { "bounds_mm": [1000, 1400, 100] } }"#,
            )
            .unwrap(),
        ),
        (SORTER, parse(&sorter).unwrap()),
        (
            TAG,
            parse(
                r#"{ "format": "souls-entry/1", "kind": "test:tag", "owner": "thing",
      "geometry": { "bounds_mm": [100, 20, 60] },
      "forms": { "take": { "who": "anyone", "starts": "act", "needs": [{ "need": "hand", "free": true }],
        "steps": [{ "step": "take" }],
        "effects": [{ "change": "reparent", "what": "this", "into": "actor_hand", "event": "taken" }] } },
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

fn walkers() -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    let [a, b] = stands();
    bodies_on(town, ground, [(ground, a), (ground, b)])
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
/// second walker's Soul when `private`, and `full` things in places.
fn laid_out(private: bool, full: &[(Id, &str, Id, u64)]) -> Replica {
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
    world_of(zone_place(), all)
}

struct Laid {
    run: Run,
    made: Replica,
    sent: u64,
}

impl Laid {
    fn new(private: bool, full: &[(Id, &str, Id, u64)]) -> Laid {
        let made = laid_out(private, full);
        Laid::from(made, Mem::with(Vec::new()))
    }

    fn from(made: Replica, store: Mem) -> Laid {
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.lockstep = true;
        cfg.bodies = Some(Box::new(|_: &worldd::bodies::Placed| walkers()));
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
