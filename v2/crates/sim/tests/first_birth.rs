//! #5582: on the empty template (E105: open flat ground, its entry at the origin), the first Souls born stand on the
//! ground round the entry, and each is granted a place to walk to.

mod common;

use std::collections::BTreeMap;

use common::{id, town_of};
use replica::effects::{
    Actor, Body as EffectBody, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest,
};
use replica::encode::{Value, encode};
use replica::ids::Scope;
use replica::kinds::sizes::Build;
use replica::pose::Vec3;
use replica::world_model::Audience;
use sim::ground::scene::{F_TILE_SIZE, F_TILES};
use sim::ground::{HUMAN_RADIUS, OpenGround, Scene};
use sim::host::Runner;
use sim::life::{Birth, Life, Ring};
use sim::spots::Target;

fn empty() -> import_eden::Import {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(format!("{root}/worlds/templates/empty/facts.json"))
        .expect("the empty template's facts");
    import_eden::load(&text).expect("the empty template loads")
}

/// Before: the empty template's open ground was cut only where something stood on it or a named place lay, so a
/// world with nothing on it had no ground: every birth waited `birth-off-surface`, and a body put there by hand was
/// refused every walk `spot-none-free`. Now its terrain's tiles are its ground: the first three Souls are born by the
/// entry, and each is granted a place by each of three points 6 m off.
#[test]
fn the_first_births_on_the_empty_template_stand_by_the_entry_and_walk() {
    let (mut t, _) = town_of(empty(), b"first-birth");
    let ground = t.ground;
    t.set_entry(Vec3::ZERO);
    let entry = id(900);
    let ring = Ring {
        entries: BTreeMap::from([(entry, (ground, Vec3::ZERO))]),
        radius: 1_000_000,
        gap: 1_000_000,
        rings: 8,
    };
    let mut runner = Runner::new(50_000);
    let mut life = Life::new(Scope([9; 16]), 8);
    for n in 1..=3 {
        life.ask(Birth {
            soul: id(n),
            entry,
            asked: 0,
        })
        .expect("asked");
    }
    let mut born = Vec::new();
    for k in 1..=10 {
        born.extend(life.tick_built(
            k * 50_000,
            &mut runner,
            &t,
            &ring,
            &common::humanoid(),
            &|_| Build::STANDARD,
        ));
        if life.waiting() == 0 {
            break;
        }
    }
    let why: Vec<_> = (1..=3).filter_map(|n| life.held_back(id(n))).collect();
    assert_eq!(born.len(), 3, "the first three born; held back: {why:?}");
    let m = 1_000_000;
    let points = [
        Vec3::new(6 * m, 0, 6 * m),
        Vec3::new(-6 * m, 0, 3 * m),
        Vec3::new(0, 0, -6 * m),
    ];
    for (k, b) in born.iter().enumerate() {
        for (j, &p) in points.iter().enumerate() {
            let body = runner.controller.body(b.body).cloned().expect("the body");
            common::send(
                &mut runner,
                body,
                1_400_000,
                Target::new(ground, p),
                id(5000 + 10 * k as u64 + j as u64),
            )
            .unwrap_or_else(|e| panic!("sent: {}: {}", e.name, e.detail));
            runner.tick(&mut t).expect("a tick");
            let granted = runner.granted.get(&b.body).copied();
            let ended = runner.ended.get(&b.body).cloned();
            println!(
                "born {}: to {p:?}: granted {granted:?}, ended {ended:?}",
                k + 1
            );
            assert!(
                granted.is_some_and(|g| common::dist(g, p) <= 1_000_000),
                "born {}: a place by {p:?}: granted {granted:?}, ended {ended:?}",
                k + 1
            );
        }
    }
}

/// The squares of 16 m the empty template's open ground is cut into are its terrain's, 256 m each way, and none past
/// its far edges.
#[test]
fn the_empty_templates_squares_are_its_terrains() {
    let im = empty();
    let open = OpenGround::of(&im.tree, im.nodes["ground"], HUMAN_RADIUS).expect("its ground");
    let squares = open.squares();
    assert_eq!(squares.len(), 16 * 16);
    assert_eq!((squares[0], squares[255]), ((-8, -8), (7, 7)));
}

/// The empty template on one terrain tile from the origin, `side` mm a side.
fn on_tile(side: u64) -> import_eden::Import {
    let mut im = empty();
    let (t, _) = town_of(empty(), b"tile");
    let ground = im.nodes["ground"];
    let rows = match &im
        .tree
        .node(im.tree.handle(ground).unwrap())
        .unwrap()
        .fields()[&F_TILES]
    {
        Value::Array(rows) => rows.clone(),
        other => panic!("the tiles: {other:?}"),
    };
    let first = rows
        .into_iter()
        .find(|r| matches!(r, Value::Array(r) if r[0] == Value::Uint(0) && r[1] == Value::Uint(0)));
    let sets = [
        (F_TILE_SIZE, Value::Uint(side)),
        (
            F_TILES,
            Value::Array(vec![first.expect("the tile at 0, 0")]),
        ),
    ];
    let e = Effect {
        envelope: Envelope {
            sequence: t.doors.next,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: ground,
        },
        body: EffectBody::Changes(
            sets.into_iter()
                .map(|(field, to)| ChangeRec {
                    change: Change::Set {
                        node: ground,
                        field,
                        to,
                        by: None,
                    },
                    rest: Rest::new(),
                })
                .collect(),
        ),
        events: None,
        rest: Rest::new(),
    };
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(t.doors.header.hash().to_bytes())),
        (2, Value::Array(vec![e.to_value()])),
    ])))
    .unwrap();
    im.tree
        .commit(&t.doors.header, &Part::read(&part).unwrap(), &im.rules)
        .expect("the tile set");
    im
}

/// A terrain edge on a square's edge, and 1 mm (the unit tiles are measured in, the least it can be off) short of it
/// and past it: the square holding the last millimetre of terrain is the last one cut, and a body stands there.
#[test]
fn the_terrains_far_edge_keeps_its_last_millimetre_and_adds_no_row() {
    for (side, last) in [(127_999, 7), (128_000, 7), (128_001, 8)] {
        let im = on_tile(side);
        let g = im.nodes["ground"];
        let open = OpenGround::of(&im.tree, g, HUMAN_RADIUS).expect("its ground");
        let squares = open.squares();
        assert_eq!(
            (squares.first(), squares.last()),
            (Some(&(0, 0)), Some(&(last, last))),
            "{side} mm"
        );
        let (mut t, _) = town_of(im, b"tile");
        let edge = i64::try_from(side).unwrap() * 1_000;
        let mid = Vec3::new(5_000_000, 0, 5_000_000);
        let v = t.view();
        for p in [
            Vec3::new(edge - 1_000, 0, 5_000_000),
            Vec3::new(5_000_000, 0, edge - 1_000),
            Vec3::new(edge - 1_000, 0, edge - 1_000),
        ] {
            assert!(
                v.stand_reached(g, p, (g, mid)).is_some(),
                "{side} mm: stands at {p:?}"
            );
        }
        // The edge line itself, when it is a square's edge, is in no square (a point within half a millimetre of it is
        // read as on it): a body there could not walk off. No walk ends there: out to the last millimetre, along it, to
        // the corner, and each time back to the middle.
        drop(v);
        let mut runner = Runner::new(50_000);
        let who = id(1);
        let mut body = Some(common::stand(&t, who, g, mid));
        let mut furthest = 0;
        let out = [
            Vec3::new(edge - 1_000, 0, 5_000_000),
            Vec3::new(edge - 1_000, 0, 9_000_000),
            mid,
            Vec3::new(5_000_000, 0, edge - 1_000),
            Vec3::new(9_000_000, 0, edge - 1_000),
            mid,
            Vec3::new(edge - 1_000, 0, edge - 1_000),
            mid,
        ];
        for (k, &p) in out.iter().enumerate() {
            let b = body
                .take()
                .unwrap_or_else(|| *runner.controller.body(who).expect("the body"));
            let order = id(5_000 + k as u64);
            common::send(&mut runner, b, 1_400_000, Target::new(g, p), order)
                .unwrap_or_else(|e| panic!("sent: {}: {}", e.name, e.detail));
            for _ in 0..4_000 {
                runner.tick(&mut t).expect("a tick");
                let at = runner.controller.body(who).expect("the body").pose.position;
                furthest = furthest.max(at.x).max(at.z);
                if runner.ended.contains_key(&who) {
                    break;
                }
            }
            let at = runner.controller.body(who).expect("the body").pose.position;
            let ended = runner.ended.get(&who);
            assert!(
                matches!(ended, Some((_, replica::host::Progress::Done)))
                    && common::dist(at, p) <= 300_000,
                "{side} mm: to {p:?}: at {at:?}, {ended:?}"
            );
        }
        println!("{side} mm: furthest {furthest} µm of {edge}");
        assert!(furthest < edge - 500, "{side} mm: {furthest} µm");
    }
}

/// Eden's open ground is cut as it was before its terrain's tiles counted (#5582): the same squares, and byte for byte
/// the same pieces in each. From `v2/`, with Eden's generated facts file (`tools/import-eden/README.md`; `EDEN_FACTS`
/// names another file): `cargo test --release -p sim --test first_birth -- --ignored --nocapture`.
#[test]
#[ignore = "needs the generated Eden 2026 facts file (EDEN_FACTS)"]
fn edens_squares_and_pieces_are_unchanged() {
    let path = std::env::var("EDEN_FACTS").unwrap_or_else(|_| {
        let root = env!("CARGO_MANIFEST_DIR");
        format!("{root}/../../../.local/import-eden/eden-2026.facts.json")
    });
    let text = std::fs::read_to_string(path).expect("Eden's facts");
    let im = import_eden::load(&text).expect("Eden loads");
    let mut scene = Scene::of(&im.tree, im.nodes["ground"]).expect("its ground");
    let cut = |s: &Scene| {
        let mut open = OpenGround::prepare(s, HUMAN_RADIUS).expect("prepared");
        if let Some(t) = &s.terrain {
            open = open.on(t.clone());
        }
        let pieces: Vec<_> = open
            .cut_all(8)
            .into_iter()
            .map(|(square, p)| (square, open.on_terrain(&p.pieces), p.pieces))
            .collect();
        (pieces.len(), format!("{pieces:?}"))
    };
    let (n, now) = cut(&scene);
    // The terrain's box is the last of the areas.
    assert_eq!(
        scene.areas.pop().expect("the terrain's box")[0],
        [-512_000_000, -512_000_000]
    );
    let (before, was) = cut(&scene);
    println!(
        "Eden: {n} squares, {} bytes of pieces; before {before}, {}",
        now.len(),
        was.len()
    );
    assert_eq!(n, before);
    assert!(now == was, "the same pieces, byte for byte");
}

/// A walk refused `spot-none-free` says what keeps it from a place, and what to do next (#5582).
#[test]
fn why_no_place_is_free_and_what_to_do_next() {
    let (mut t, _) = town_of(empty(), b"why-none-free");
    let g = t.ground;
    let (here, off) = (Vec3::ZERO, Vec3::new(300_000_000, 0, 0));
    let v = t.view();
    for (from, to, says, next) in [
        (
            off,
            here,
            "no ground to walk on is under",
            "next: act life:leave",
        ),
        (here, off, "can be reached on foot", "next: look"),
        (here, here, "no place there is free", "next: look"),
    ] {
        let why = v.why_none_free((g, from), (g, to));
        assert!(why.contains(says) && why.contains(next), "{why}");
        // The whole of it fits in an answer.
        assert_eq!(replica::intents::answer_detail(why).as_deref(), Some(why));
    }
}
