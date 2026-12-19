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
fn walkers() -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    bodies_on(town, ground, [(ground, walker_at()), (ground, at2())])
}

/// The put asked with nothing named, its thing `off` µm beyond the stand point (in the first walker's hand when none):
/// the world, the Soul's client and the answer with its words.
fn asked(put: &Put, off: Option<i64>, tag: &str) -> (Run, Client, Result<(), String>, String) {
    let g = ground();
    let z = put.stand * 1_000;
    let (on, mut moved) = match off {
        Some(off) => create(thing(), PLANK, g, spot(z + off)),
        None => create(thing(), PLANK, w1(), Vec3::ZERO),
    };
    if let (None, Change::Create { pose, .. }) = (off, &mut moved) {
        pose.frame.slot = Some(1);
        pose.support = Support::Slot;
    }
    let mut all = built();
    for (_, c) in &mut all {
        if let Change::Create { node, pose, .. } = c
            && *node == w1()
        {
            pose.position = walker_at();
        }
    }
    all.extend([
        borrowing(create(place(), RACK, g, spot(0)), put.place, &[]),
        borrowing((on, moved), put.thing, &[]),
    ]);
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.bodies = Some(Box::new(|_: &worldd::bodies::Placed| walkers()));
    cfg.engine = Some((tree_rules(), Vec::new()));
    let (run, mut a, _) = serve_world(
        tag,
        world_of(zone_place(), all),
        with_these(),
        cfg,
        Mem::with(Vec::new()),
    );
    let got = a.act(put.verb, Some(place()), BTreeMap::new()).map(|_| ());
    let words = a.detail().unwrap_or_default();
    println!("#8744 {} {off:?}: {got:?}: {words}", put.verb);
    (run, a, got, words)
}

/// Each put of [`PUTS`] with each of `offs`, every world on a thread of its own: the helpers count one progress answer
/// an act by thread, and each world's first act has the same number.
fn each<const N: usize>(offs: fn(&Put) -> [Option<i64>; N], check: fn(&Put, Option<i64>, &str)) {
    std::thread::scope(|s| {
        for (k, put) in PUTS.iter().enumerate() {
            for (n, off) in offs(put).into_iter().enumerate() {
                s.spawn(move || check(put, off, &format!("i8744-{N}{k}{n}")));
            }
        }
    });
}

#[test]
fn i8744_a_thing_too_far_to_put_says_how_far_and_where_to_stand() {
    each(
        |_| [Some(9_000_000)],
        |put, off, tag| {
            let (run, mut a, got, words) = asked(put, off, tag);
            assert_eq!(got, Err("out-of-reach".to_owned()));
            let (x, z) = (-54_000, 40_000 + put.stand);
            assert_eq!(
                words,
                format!(
                    "{}: 9000 mm to {} from where it is put, reach {} mm; next: bring it nearer, then stand at \
                     ({x}, {z}) mm and ask again",
                    put.arg,
                    replica::world_model::show(thing()),
                    put.reach
                )
            );
            a.act(
                "test:walk",
                Some(ground()),
                point(Vec3::new(x * 1_000, 0, z * 1_000)),
            )
            .expect("the stand point named is one the Soul can walk to");
            run.stop();
        },
    );
}

/// Words only: at exactly the reach the put is done and a micrometre past it refused, as before; one in the hand is
/// never measured.
#[test]
fn i8744_what_is_refused_out_of_reach_is_as_before() {
    each(
        |put| [Some(put.reach * 1_000), None, Some(put.reach * 1_000 + 1)],
        |put, off, tag| {
            let (run, _, got, words) = asked(put, off, tag);
            if off == Some(put.reach * 1_000 + 1) {
                assert_eq!(got, Err("out-of-reach".to_owned()));
                assert!(
                    words.contains(&format!("{} mm to ", put.reach + 1)),
                    "{words}"
                );
            } else {
                got.unwrap_or_else(|e| panic!("{} {off:?}: {e}: {words}", put.verb));
            }
            run.stop();
        },
    );
}
