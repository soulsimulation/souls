//! #6719: walkers see the bodies on the walked surface beside their own. A body on the open ground and one on a
//! building's ground floor are on two nodes, each in its own frame (the ground's, and the floor's, which is its
//! building's). The near question used to answer with the bodies on the asker's node only, so two walkers swapping
//! sides through a doorway did not see each other until both stood on one node, by then a few centimetres apart: the
//! crowd gate's bar 5 counted them. Here, on the served world's bodies, four walk in from the ground and four out from
//! the floor, through the same doorway, at once; measured in the ground's frame, no two come nearer than two bodies'
//! room, and every walk arrives. On main's engine two came 15 mm apart, on two nodes.
use std::collections::BTreeMap;

use import_eden::Import;
use replica::bodies::{Class, Family, Resource};
use replica::effects::{Actor, Header, schema_hash};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Purpose, Scope};
use replica::pose::{Frame, Quat, Vec3};
use replica::tree::Tree;
use sim::links::Doors;
use sim::walk::World;
use sim::walk::town::Town;
use worldd::bodies::{Ask, Asked, Bodies};

const TICK: i64 = 50_000;
/// Two bodies' room ([`skills::route::ROOM`] each), less what the mover's rounding and a slide may take (as #7261's
/// test keeps).
const APART: i64 = 2 * skills::route::ROOM - 20_000;

fn id(n: u64) -> Id {
    Id::new(Scope([0x67; 16]), n).unwrap()
}

fn humanoid() -> Family {
    let r = |n: &str| Resource {
        name: Name::new(n).unwrap(),
        class: Class::Locomotion,
        slot: None,
    };
    Family {
        name: Name::new("souls:humanoid").unwrap(),
        resources: vec![r("souls:leg-left"), r("souls:leg-right")],
    }
}

/// N2's test world as a town, with its nodes by name.
fn town() -> (Town, BTreeMap<String, Id>) {
    let w = testworld::generate(1, 0).expect("the test world");
    let Import {
        tree, rules, nodes, ..
    } = import_eden::load(&w.text).expect("the test world loads");
    let root = nodes["world"];
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/pass-across/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(root.scope().0.to_vec())),
        (4, root.to_value()),
        (5, Value::Uint(0)),
        (6, Value::Array(Vec::new())),
        (7, Value::Array(Vec::new())),
    ]));
    let header = Header::read(&encode(&v).unwrap()).unwrap();
    let next = tree.to_state().next;
    let town = Town::new(tree, nodes["ground"], Doors::new(header, rules, next)).expect("the town");
    (town, nodes)
}

/// Point `p` of node `node`'s frame in `top`'s frame, up the tree's places.
fn up_to(tree: &Tree, top: Id, mut node: Id, mut p: Vec3) -> Vec3 {
    while node != top {
        let Some(n) = tree.handle(node).and_then(|h| tree.node(h)) else {
            break;
        };
        let (Some(place), Some(parent)) = (n.place(), n.parent()) else {
            break;
        };
        p = place
            .position
            .plus(place.orientation.rotate(p).unwrap())
            .unwrap();
        node = parent;
    }
    p
}

fn walk(body: Id, node: Id, to: Vec3) -> Asked {
    Asked {
        body,
        actor: Actor::Soul(body),
        ask: Ask::Walk {
            node,
            point: Some(to),
            gait: None,
        },
        fallbacks: Vec::new(),
    }
}

#[test]
fn i6719_walkers_on_two_nodes_pass_through_a_doorway_apart() {
    let (mut town, nodes) = town();
    let (ground, floor) = (nodes["ground"], nodes["building/floor-0"]);
    let place = |t: &Town, who: Id, node: Id, at: Vec3| {
        t.surfaces[&node]
            .place(who, Frame { node, slot: None }, at, Quat::IDENTITY)
            .unwrap_or_else(|e| panic!("{}: {}", e.name, e.detail))
    };
    // The doorway on the way in from the west of the square: its end on the ground, and its end on the floor (in the
    // floor's frame), from the two plans through it.
    let inside = Vec3::new(0, 0, -3_000_000);
    let west_at = Vec3::new(-40_000_000, 0, 30_000_000);
    let west = place(&town, id(9), ground, west_at);
    let legs = town.plan(&west, floor, inside).expect("a way in");
    let k = legs
        .iter()
        .position(|l| l.link.is_some())
        .expect("a doorway");
    let (link, outer) = (legs[k].link, legs[k].to);
    let back = place(&town, id(9), floor, inside);
    let legs = town.plan(&back, ground, west_at).expect("a way out");
    let inner = legs
        .iter()
        .find(|l| l.link == link)
        .expect("out through the same doorway")
        .to;
    let inner_up = up_to(&town.tree, ground, floor, inner);
    // Straight out from the doorway, in the ground's frame.
    let (dx, dz) = (outer.x - inner_up.x, outer.z - inner_up.z);
    let len = (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt() as i64;
    // Four walkers in a file outside, 1 m apart from 3 m out, and four on the floor beside its point inside, 1 m
    // apart; each walks to its counterpart's place, all at once: in to the floor, out to the ground.
    let mut placed = Vec::new();
    for k in 0..4i64 {
        let o = Vec3::new(
            outer.x + dx * (3_000_000 + k * 1_000_000) / len,
            0,
            outer.z + dz * (3_000_000 + k * 1_000_000) / len,
        );
        let i = Vec3::new(inside.x + (k - 1) * 1_000_000, 0, inside.z);
        placed.push((place(&town, id(1 + k as u64), ground, o), floor, i));
        placed.push((place(&town, id(11 + k as u64), floor, i), ground, o));
    }
    let mut bodies = Bodies::new(town, TICK).expect("the bodies");
    for (p, _, _) in &placed {
        bodies.add_body(humanoid(), *p).expect("a body");
    }
    let mut now = 0;
    bodies.begin(now);
    let started = bodies.start(
        placed
            .iter()
            .map(|(p, node, to)| (id(100 + p.id.counter()), walk(p.id, *node, *to)))
            .collect(),
    );
    assert!(started.iter().all(|(_, r)| r.is_ok()), "{started:?}");
    let who: Vec<Id> = placed.iter().map(|(p, _, _)| p.id).collect();
    let (mut done, mut nearest, mut apart_nodes) = (BTreeMap::new(), (i64::MAX, 0), (i64::MAX, 0));
    for tick in 1..=2400 {
        now += TICK;
        for (walk, r) in bodies.step(now) {
            done.insert(walk, r);
        }
        let c = &bodies.runner.controller;
        let at: Vec<(Id, Vec3)> = who
            .iter()
            .map(|w| {
                let p = c.body(*w).expect("the body").pose;
                (
                    p.frame.node,
                    up_to(&bodies.town.tree, ground, p.frame.node, p.position),
                )
            })
            .collect();
        for (x, (na, qa)) in at.iter().enumerate() {
            for (nb, qb) in &at[x + 1..] {
                let d = (i128::from(qa.x - qb.x).pow(2) + i128::from(qa.z - qb.z).pow(2)).isqrt()
                    as i64;
                nearest = nearest.min((d, tick));
                if na != nb {
                    apart_nodes = apart_nodes.min((d, tick));
                }
            }
        }
        if done.len() == who.len() {
            break;
        }
    }
    let arrived = done.values().filter(|r| r.is_ok()).count();
    println!(
        "#6719 doorway {link:?}: {arrived} of {} walks arrived {done:?}; the nearest two came {nearest:?} (um, tick), {apart_nodes:?} on two nodes",
        who.len()
    );
    assert_eq!(arrived, who.len(), "every walk arrives: {done:?}");
    // Within 1.5 m on two nodes: the doorway is taken in turns while anyone is inside it (#6719), so those coming the
    // other way wait outside its mouth, on their own node, about a metre from the one crossing.
    assert!(
        apart_nodes.0 < 1_500_000,
        "the walkers met at the doorway on two nodes, so the test sees across nodes: {apart_nodes:?}"
    );
    assert!(
        nearest.0 >= APART,
        "the walkers kept two bodies' room through the doorway: {nearest:?} ({apart_nodes:?} on two nodes)"
    );
}
