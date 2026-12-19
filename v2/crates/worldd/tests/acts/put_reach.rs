//! #8744: a thing the world chose for a put that moves it into a place alone (a bicycle wheeled into a bike rack, a
//! made-up raft moored at a berth), too far from where it is put: the same acts are refused `out-of-reach` as before,
//! and the words now say how far, the reach, and the stand point, where the Soul can walk now.
use super::*;

/// A berth whose stand point is on its north side, and the raft bodies stand on that it moors, drawn in
/// by its line at either end.
const BERTH: &str = r#"{ "format": "souls-entry/1", "kind": "test:berth", "owner": "thing",
  "points": { "quay": { "role": "stand", "at_mm": [0, 0, -900], "yaw_mdeg": 0 } },
  "slots": { "mooring": { "admits": "thing", "most": 1, "at_mm": [0, 0, 0], "stand": "quay" } },
  "geometry": { "bounds_mm": [2600, 200, 1800] },
  "forms": { "moor": { "who": "anyone", "starts": "act",
    "takes": { "raft": { "type": "thing", "select": { "of": "things", "kind": "test:raft", "in": "here",
        "anchor": "me", "order": "nearest", "rank": 1 } },
      "at": { "type": "slot", "select": { "of": "free_slots", "in": "this", "anchor": "me", "order": "nearest",
        "rank": 1 } } },
    "needs": [{ "need": "slot_free", "slot": { "arg": "at" } }],
    "steps": [{ "step": "walk_to", "point": { "arg": "at" } }, { "step": "put", "slot": { "arg": "at" } }],
    "effects": [{ "change": "reparent", "what": { "arg": "raft" }, "into": { "arg": "at" }, "event": "moored" }] } },
  "motion": { "how": "fixed" } }"#;
const RAFT: &str = r#"{ "format": "souls-entry/1", "kind": "test:raft", "owner": "thing",
  "points": { "fore": { "role": "grip", "at_mm": [0, 200, -700] }, "aft": { "role": "grip", "at_mm": [0, 200, 700] } },
  "geometry": { "bounds_mm": [2400, 250, 1600] }, "motion": { "how": "wheeled" }, "loose": { "ever": true } }"#;

/// One put: the act, its argument, the entry it is asked of and of the thing it moves, the stand point's z (mm, from
/// the place) and the reach (the thing's half size and 1.5 m).
struct Put {
    verb: &'static str,
    arg: &'static str,
    place: &'static str,
    thing: &'static str,
    stand: i64,
    reach: i64,
}
const PUTS: [Put; 2] = [
    Put {
        verb: "eden:park",
        arg: "bike",
        place: "eden:bike_rack",
        thing: "eden:bicycle",
        stand: 1_200,
        reach: 2_400,
    },
    Put {
        verb: "test:moor",
        arg: "raft",
        place: "test:berth",
        thing: "test:raft",
        stand: -900,
        reach: 2_700,
    },
];

fn with_these() -> Json {
    let Json::Obj(mut all) = entries() else {
        unreachable!("the entries")
    };
    for (kind, text) in [
        (
            "eden:bike_rack",
            include_str!("../../../../../content/kinds/vehicles/bike_rack.json"),
        ),
        (
            "eden:bicycle",
            include_str!("../../../../../content/kinds/vehicles/bicycle.json"),
        ),
        ("test:berth", BERTH),
        ("test:raft", RAFT),
    ] {
        all.push((kind.into(), parse(text).unwrap()));
    }
    Json::Obj(all)
}

fn place() -> Id {
    id(120)
}
fn thing() -> Id {
    id(121)
}
/// Clear ground west of the fixtures, µm.
fn spot(dz: i64) -> Vec3 {
    Vec3::new(-54_000_000, 0, 40_000_000 + dz)
}
/// The first walker, nearest the bike rack's first place, the one slot this world's rules give a rack.
fn walker_at() -> Vec3 {
    let p = spot(4_000_000);
    Vec3::new(p.x - 800_000, p.y, p.z)
}
/// The two walkers at `from`, in a town with a wall 40 mm thick and 2 m long
/// whose middle is `wall` mm north or south of the place, when there is one.
fn walkers(wall: Option<i64>, from: (Vec3, Vec3)) -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = match wall {
        Some(z) => walled(z, [1_000, 20]),
        None => town(),
    };
    bodies_on(town, ground, [(ground, from.0), (ground, from.1)])
}
pub(super) fn walled(z: i64, [half_x, half_z]: [i64; 2]) -> (Town, Id) {
    let mut facts = parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let Json::Obj(top) = &mut facts else {
        panic!("facts")
    };
    let p = spot(z * 1_000);
    let at = format!("[{}, 0, {}, 0]", p.x / 1000, p.z / 1000);
    let kind = format!(
        r#"{{"ref": "core-wall@1", "hash": "{}", "name": "core:wall", "form": "point", "layer": "solid",
            "door": false, "mesh": false, "slots": 0}}"#,
        "cd".repeat(32)
    );
    let thing = format!(
        r#"{{"id": "wall", "def": "core-wall@1", "ref": "core-wall@1", "parent": null, "pose": {at}, "world": {at},
            "scale_ppm": 1000000, "name": "wall", "solids": [[0, 0, {half_x}, {half_z}, 0, 0, 2400, 0, 0]]}}"#
    );
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", Json::Arr(a)) => a.push(parse(&kind).unwrap()),
            ("things", Json::Arr(a)) => a.push(parse(&thing).unwrap()),
            _ => {}
        }
    }
    let (town, nodes) = town_from(&facts.to_json());
    (town, nodes["ground"])
}

/// Where a world's thing is: so many µm beyond the stand point, or in a walker's hand.
#[derive(Clone, Copy, Debug, PartialEq)]
enum At {
    Off(i64),
    Hand(Id),
}

/// A world of `put`'s place and its thing `at`, the first walker nearest the place: the world run, that walker's client,
/// and the world as it was made, which its log is read back on.
fn put_world(put: &Put, at: At, wall: Option<i64>, tag: &str) -> (Run, Client, Replica) {
    put_world_from(put, at, wall, walker_at(), tag)
}

/// [`put_world`] with the first walker at `from`, the second 15 m from the place.
fn put_world_from(
    put: &Put,
    at: At,
    wall: Option<i64>,
    from: Vec3,
    tag: &str,
) -> (Run, Client, Replica) {
    put_world_taken(put, at, wall, (from, at2()), tag)
}

/// [`put_world`] with the two walkers at `from`.
fn put_world_taken(
    put: &Put,
    at: At,
    wall: Option<i64>,
    from: (Vec3, Vec3),
    tag: &str,
) -> (Run, Client, Replica) {
    let g = ground();
    let (on, mut moved) = match at {
        At::Off(off) => create(thing(), PLANK, g, spot(put.stand * 1_000 + off)),
        At::Hand(who) => create(thing(), PLANK, who, Vec3::ZERO),
    };
    if let (At::Hand(_), Change::Create { pose, .. }) = (at, &mut moved) {
        pose.frame.slot = Some(1);
        pose.support = Support::Slot;
    }
    let mut all = built();
    for (_, c) in &mut all {
        if let Change::Create { node, pose, .. } = c {
            if *node == w1() {
                pose.position = from.0;
            } else if *node == w2() {
                pose.position = from.1;
            }
        }
    }
    all.extend([
        borrowing(create(place(), RACK, g, spot(0)), put.place, &[]),
        borrowing((on, moved), put.thing, &[]),
    ]);
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        walkers(wall, from)
    }));
    cfg.engine = Some((tree_rules(), Vec::new()));
    let made = world_of(zone_place(), all);
    let (run, a, _) = serve_world(tag, made.frozen(), with_these(), cfg, Mem::with(Vec::new()));
    (run, a, made)
}

/// The put asked with nothing named: the answer with its words.
fn ask(a: &mut Client, put: &Put) -> (Result<(), String>, String) {
    let got = a.act(put.verb, Some(place()), BTreeMap::new()).map(|_| ());
    let words = a.detail().unwrap_or_default();
    println!("#8744 {}: {got:?}: {words}", put.verb);
    (got, words)
}

/// The walk the words name, to ({x}, {z}) mm.
fn walk_to(a: &mut Client, (x, z): (i64, i64)) {
    a.act(
        "test:walk",
        Some(ground()),
        point(Vec3::new(x * 1_000, 0, z * 1_000)),
    )
    .expect("the stand point named is one the Soul can walk to");
}

/// What the words of a put too far off name as its stand point, mm.
fn named(words: &str) -> (i64, i64) {
    let (_, rest) = words.split_once("stand at (").expect(words);
    let (at, _) = rest.split_once(") mm and ask again").expect(words);
    let (x, z) = at.split_once(", ").expect(words);
    (x.parse().unwrap(), z.parse().unwrap())
}

/// How far from the stand point a Soul may stand when it puts, µm: the point named is at most 300 mm from it, and a walk
/// ends at most 300 mm from that. The put measures its reach from where the Soul stands.
const WALK_ENDS: i64 = 600_000;

/// The thing brought nearer as the words say: the walk to the point they name, then the same put from there, is
/// done, and the thing is in the place.
fn put_from(put: &Put, at: (i64, i64), wall: Option<i64>, tag: &str) {
    let near = At::Off(put.reach * 1_000 - WALK_ENDS);
    let (run, mut a, made) = put_world(put, near, wall, tag);
    walk_to(&mut a, at);
    let (got, words) = ask(&mut a, put);
    assert_eq!(got, Ok(()), "{} from {at:?}: {words}", put.verb);
    assert_eq!(parent(&run.replay_on(made), thing()).0, Some(place()));
    run.stop();
}

/// Each put of [`PUTS`] with each of `ats`, every world on a thread of its own: the helpers count one progress answer
/// an act by thread, and each world's first act has the same number.
/// `name` is the caller's own: a world's socket is named by it, and tests run at the same time.
fn each<const N: usize>(name: &str, ats: fn(&Put) -> [At; N], check: fn(&Put, At, &str)) {
    std::thread::scope(|s| {
        for (k, put) in PUTS.iter().enumerate() {
            for (n, at) in ats(put).into_iter().enumerate() {
                s.spawn(move || check(put, at, &format!("i8744-{name}{k}{n}")));
            }
        }
    });
}

#[test]
fn i8744_a_thing_too_far_to_put_says_how_far_and_where_to_stand() {
    each(
        "far",
        |_| [At::Off(9_000_000)],
        |put, at, tag| {
            let (run, mut a, _) = put_world(put, at, None, tag);
            let (got, words) = ask(&mut a, put);
            assert_eq!(got, Err("out-of-reach".to_owned()));
            let stand = (-54_000, 40_000 + put.stand);
            assert_eq!(
                words,
                format!(
                    "{}: 9000 mm to {} from where it is put, reach {} mm; next: bring it nearer, then stand at \
                     ({}, {}) mm and ask again",
                    put.arg,
                    replica::world_model::show(thing()),
                    put.reach,
                    stand.0,
                    stand.1
                )
            );
            run.stop();
        },
    );
    each(
        "near",
        |_| [At::Off(0)],
        |put, _, tag| {
            put_from(
                put,
                (-54_000, 40_000 + put.stand),
                None,
                &format!("{tag}-put"),
            );
        },
    );
}

/// A wall 40 mm thick, 150 mm from a stand point, between it and its place or on its other side: the place to stand that
/// is named is on the stand point's own side, within a walk's end of it, and the put is made from there, the wall between
/// or not. The ground keeps a standard body 340 mm from a wall (its radius and the map's margin), farther than a walk may
/// end from its point (300 mm), so no place through a wall is ever that near. With the wall 20 mm off, no place on either
/// side is, and none is named.
#[test]
fn i8744_by_a_thin_wall_the_put_works_from_the_point_named() {
    let put = &PUTS[1];
    let told = |gap: i64, tag: &str| {
        let wall = put.stand + gap;
        let (run, mut a, _) = put_world(put, At::Off(-9_000_000), Some(wall), tag);
        let (got, words) = ask(&mut a, put);
        assert_eq!(got, Err("out-of-reach".to_owned()));
        run.stop();
        (wall, words)
    };
    std::thread::scope(|s| {
        for (k, gap) in [170, -170].into_iter().enumerate() {
            s.spawn(move || {
                let (wall, words) = told(gap, &format!("i8744-w{k}"));
                let at = named(&words);
                let z = at.1 - 40_000;
                assert_eq!(z < wall, put.stand < wall, "the side named: {words}");
                assert!((z - put.stand).abs() <= 300, "{words}");
                std::thread::scope(|s| {
                    s.spawn(|| put_from(put, at, Some(wall), &format!("i8744-w{k}-put")));
                });
            });
        }
        s.spawn(move || {
            let (_, words) = told(40, "i8744-w2");
            assert!(
                words.ends_with("; next: bring it nearer, then ask again"),
                "{words}"
            );
        });
    });
}

/// One in somebody's hand cannot be brought nearer by the asker: they are told it is held, never by whom or where.
#[test]
fn i8744_a_thing_too_far_off_in_anothers_hand_is_said_to_be_held() {
    each(
        "held",
        |_| [At::Hand(w2())],
        |put, at, tag| {
            let (run, mut a, _) = put_world(put, at, None, tag);
            let (got, words) = ask(&mut a, put);
            assert_eq!(got, Err("out-of-reach".to_owned()));
            assert_eq!(
                words,
                format!(
                    "{}: somebody holds {}, too far from where it is put; next: wait until they put it down, or name \
                     another, then ask again",
                    put.arg,
                    replica::world_model::show(thing())
                )
            );
            run.stop();
        },
    );
}

/// One put asked by a Soul that stands `behind` mm from the stand point, on the side away from the thing, with the
/// thing `off` µm from the stand point, on the other: done with the thing in the place, or refused before anybody
/// walks.
fn edge(put: &Put, behind: i64, off: i64, done: bool, tag: &str) {
    let from = spot((put.stand - behind) * 1_000);
    let (run, mut a, made) = put_world_from(put, At::Off(off), None, from, tag);
    let (got, words) = ask(&mut a, put);
    let now = run.replay_on(made);
    let case = format!(
        "{} {behind} mm behind, thing {off} µm off: {words}",
        put.verb
    );
    if done {
        assert_eq!(got, Ok(()), "{case}");
        assert_eq!(parent(&now, thing()).0, Some(place()), "{case}");
    } else {
        assert_eq!(got, Err("out-of-reach".to_owned()), "{case}");
        assert!(
            words.contains(&format!(
                "{} mm to {} from where it is put, reach {} mm; next: bring it nearer, then ",
                (off + 999) / 1_000,
                replica::world_model::show(thing()),
                put.reach
            )),
            "{case}"
        );
        assert_eq!(parent(&now, thing()).0, Some(ground()), "{case}");
        let t = now.tree();
        let me = t.node(t.handle(w1()).unwrap()).unwrap();
        assert_eq!(me.place().unwrap().position, from, "{case}: nobody walked");
    }
    run.stop();
}

/// #8799: the edge of the reach. A thing at exactly the reach of the stand point is put, as before, and a micrometre past it
/// refused before the walk, wherever the Soul asks from. A bicycle's rack is put into its first place from the stand point
/// before that place, 800 mm aside of the one the reach is measured from. Asked 250 mm behind the stand point, a thing
/// 20 or 150 mm inside the reach was begun before and then refused `not-held` at each ask.
#[test]
fn i8799_at_the_edge_of_the_reach_a_put_that_is_begun_is_done() {
    std::thread::scope(|s| {
        for (k, put) in PUTS.iter().enumerate() {
            let reach = put.reach * 1_000;
            for (n, (off, done)) in [(reach, true), (reach + 1, false)].into_iter().enumerate() {
                s.spawn(move || edge(put, 0, off, done, &format!("i8799-on{k}{n}")));
            }
        }
        // The raft's stand point is on clear ground on every side.
        let put = &PUTS[1];
        let reach = put.reach * 1_000;
        for (n, (off, done)) in [
            (reach - 250_000, true),
            (reach - 249_999, true),
            (reach - 150_000, true),
            (reach - 20_000, true),
            (reach, true),
            (reach + 1, false),
        ]
        .into_iter()
        .enumerate()
        {
            s.spawn(move || edge(put, 250, off, done, &format!("i8799-by{n}")));
        }
    });
}

/// The world time from the first effect `run` logged to its last, µs.
fn world_time(run: &Run) -> i64 {
    let log = run.store.0.lock().unwrap().bytes.clone();
    let at: Vec<i64> = recover(&log)
        .unwrap()
        .records
        .iter()
        .filter(|rec| !sim::recorder::is_input(rec))
        .flat_map(|rec| Part::read(rec).unwrap().effects)
        .map(|e| e.envelope.at)
        .collect();
    at.iter().max().expect("an effect") - at.iter().min().expect("an effect")
}

/// Where a body stands in `now`, µm.
fn stands_at(now: &Replica, who: Id) -> Vec3 {
    let t = now.tree();
    t.node(t.handle(who).unwrap())
        .unwrap()
        .place()
        .unwrap()
        .position
}

/// [`put_world_taken`]'s world run on a thread of its own, as each world's acts are counted by thread.
fn alone<T: Send>(run: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|s| s.spawn(run).join().expect("the world's thread"))
}

/// #8799: the walk before a put ends where it did for a thing well within reach, and for one at the last of those: in
/// the hand, beside the stand point, and 300 mm inside the reach, the Soul ends on the same spot. Further off it ends on
/// the stand point, and 55 mm nearer the thing at the reach itself, so the thing is in reach from there.
#[test]
fn i8799_only_a_put_at_the_end_of_the_reach_walks_onto_its_point() {
    let put = &PUTS[1];
    let stand = spot(put.stand * 1_000);
    let reach = put.reach * 1_000;
    // From 3 m behind the stand point.
    let from = spot((put.stand - 3_000) * 1_000);
    let ended = |at: At, tag: &str| {
        alone(|| {
            let (run, mut a, made) = put_world_from(put, at, None, from, tag);
            let (got, words) = ask(&mut a, put);
            assert_eq!(got, Ok(()), "{at:?}: {words}");
            let p = stands_at(&run.replay_on(made), w1());
            run.stop();
            println!(
                "#8799 {at:?}: the Soul ends {} µm from the stand point",
                apart(p, stand)
            );
            p
        })
    };
    let spot_of_a_walk = i128::from(skills::route::AT_SPOT);
    let usual = ended(At::Hand(w1()), "i8799-walk0");
    assert!(apart(usual, stand) > spot_of_a_walk, "{usual:?}");
    for (n, off) in [1_500_000, reach - 300_000].into_iter().enumerate() {
        let tag = format!("i8799-walk1{n}");
        assert_eq!(ended(At::Off(off), &tag), usual, "{off} µm off");
    }
    for (n, (off, nearer)) in [(reach - 299_999, 0), (reach - 55_000, 0), (reach, 55_000)]
        .into_iter()
        .enumerate()
    {
        let p = ended(At::Off(off), &format!("i8799-walk2{n}"));
        let point = spot(put.stand * 1_000 + nearer);
        assert!(apart(p, point) <= spot_of_a_walk, "{off} µm off: {p:?}");
    }
}

/// How far apart two points are across the ground, µm, rounded up.
fn apart(a: Vec3, b: Vec3) -> i128 {
    let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
    let square = d(a.x, b.x) + d(a.z, b.z);
    square.isqrt() + i128::from(square.isqrt().pow(2) < square)
}

/// #8799: somebody stands on the stand point of a put that needs it: the walk ends by them in seconds, as any walk does,
/// and the act is refused with how far the thing is from where the Soul stands and what to do. The thing brought that
/// much nearer, the same ask is done with them still there.
#[test]
fn i8799_a_stand_point_taken_ends_the_walk_and_says_how_far() {
    let put = &PUTS[1];
    let reach = put.reach * 1_000;
    let stand = spot(put.stand * 1_000);
    let from = spot((put.stand - 3_000) * 1_000);
    let taken = |off: i64, tag: &str| {
        alone(|| {
            let (run, mut a, made) = put_world_taken(put, At::Off(off), None, (from, stand), tag);
            let (got, words) = ask(&mut a, put);
            let took = world_time(&run);
            println!("#8799 a stand point taken, {off} µm off: {got:?} in {took} µs: {words}");
            let now = run.replay_on(made);
            run.stop();
            assert!(
                took < 30_000_000,
                "never held to a walk's deadline: {took} µs"
            );
            assert_eq!(stands_at(&now, w2()), stand, "nobody moved them");
            (got, words, stands_at(&now, w1()), parent(&now, thing()).0)
        })
    };
    let off = reach;
    let (got, words, me, held) = taken(off, "i8799-taken0");
    assert_eq!(got, Err("out-of-reach".to_owned()), "{words}");
    assert_eq!(held, Some(ground()));
    let gap = apart(me, spot(put.stand * 1_000 + off));
    let reach = i128::from(reach);
    assert!(gap > reach, "{gap}");
    let nearer = (gap - reach + 50_000 + 999) / 1_000;
    assert_eq!(
        words,
        format!(
            "{} mm to {} from where the body stands, reach {} mm; next: bring it at least {nearer} mm nearer to the \
             body, then ask again",
            (gap + 999) / 1_000,
            replica::world_model::show(thing()),
            put.reach
        )
    );
    let nearer = i64::try_from(nearer).unwrap() * 1_000;
    let (got, words, _, held) = taken(off - nearer, "i8799-taken1");
    assert_eq!((got, held), (Ok(()), Some(place())), "{words}");
}

/// Words only: at exactly the reach the put is done and a micrometre past it refused, as before; one in the hand is
/// never measured.
#[test]
fn i8744_what_is_refused_out_of_reach_is_as_before() {
    each(
        "same",
        |put| {
            let reach = put.reach * 1_000;
            [At::Off(reach), At::Hand(w1()), At::Off(reach + 1)]
        },
        |put, at, tag| {
            let (run, mut a, _) = put_world(put, at, None, tag);
            let (got, words) = ask(&mut a, put);
            if at == At::Off(put.reach * 1_000 + 1) {
                assert_eq!(got, Err("out-of-reach".to_owned()));
                assert!(
                    words.contains(&format!("{} mm to ", put.reach + 1)),
                    "{words}"
                );
            } else {
                got.unwrap_or_else(|e| panic!("{} {at:?}: {e}: {words}", put.verb));
            }
            run.stop();
        },
    );
}
