//! #6719: walkers see the bodies on the walked surface beside their own. A body on the open ground and one on a
//! building's ground floor are on two nodes, each in its own frame (the ground's, and the floor's, which is its
//! building's). The near question used to answer with the bodies on the asker's node only, so two walkers swapping
//! sides through a doorway did not see each other until both stood on one node, by then a few centimetres apart: the
//! crowd gate's bar 5 counted them. Here, on the served world's bodies, one walks in from the ground and the other out
//! from the floor, through the same doorway, at once; measured in the ground's frame, they never come nearer than
//! two bodies' room, and both arrive.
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
        p = place.position.plus(place.orientation.rotate(p).unwrap()).unwrap();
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
fn i6719_two_walkers_on_two_nodes_pass_through_a_doorway_apart() {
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
    let k = legs.iter().position(|l| l.link.is_some()).expect("a doorway");
    let (link, outer) = (legs[k].link, legs[k].to);
    let back = place(&town, id(9), floor, inside);
    let legs = town.plan(&back, ground, west_at).expect("a way out");
    let inner = legs
        .iter()
        .find(|l| l.link == link)
        .expect("out through the same doorway")
        .to;
    let inner_up = up_to(&town.tree, ground, floor, inner);
    // The first walker stands 3 m straight out from the doorway; the second on the floor, 3 m in.
    let (dx, dz) = (outer.x - inner_up.x, outer.z - inner_up.z);
    let len = (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt() as i64;
    let outside = Vec3::new(
        outer.x + dx * 3_000_000 / len,
        0,
        outer.z + dz * 3_000_000 / len,
    );
    let (a, b) = (id(1), id(2));
    let (pa, pb) = (place(&town, a, ground, outside), place(&town, b, floor, inside));
    assert_ne!(
        pa.pose.frame.node, pb.pose.frame.node,
        "the two bodies stand on two nodes"
    );
    let mut bodies = Bodies::new(town, TICK).expect("the bodies");
    bodies.add_body(humanoid(), pa).expect("the first body");
    bodies.add_body(humanoid(), pb).expect("the second body");
    let mut now = 0;
    bodies.begin(now);
    // Each walks to where the other stands: in to the floor, out to the ground.
    let started = bodies.start(vec![
        (id(101), walk(a, floor, inside)),
        (id(102), walk(b, ground, outside)),
    ]);
    assert!(started.iter().all(|(_, r)| r.is_ok()), "{started:?}");
    let (mut done, mut nearest, mut apart_nodes) = (BTreeMap::new(), i64::MAX, i64::MAX);
    for _ in 0..1200 {
        now += TICK;
        for (walk, r) in bodies.step(now) {
            done.insert(walk, r);
        }
        let c = &bodies.runner.controller;
        let at = |who: Id| {
            let p = c.body(who).expect("the body").pose;
            (p.frame.node, up_to(&bodies.town.tree, ground, p.frame.node, p.position))
        };
        let ((na, qa), (nb, qb)) = (at(a), at(b));
        let d = (i128::from(qa.x - qb.x).pow(2) + i128::from(qa.z - qb.z).pow(2)).isqrt() as i64;
        nearest = nearest.min(d);
        if na != nb {
            apart_nodes = apart_nodes.min(d);
        }
        if done.len() == 2 {
            break;
        }
    }
    println!(
        "#6719 doorway {:?}: the walks {done:?}; nearest the two came {nearest} um, {apart_nodes} um on two nodes",
        link
    );
    assert_eq!(done.get(&id(101)), Some(&Ok(())), "the walk in arrives");
    assert_eq!(done.get(&id(102)), Some(&Ok(())), "the walk out arrives");
    assert!(
        nearest >= APART,
        "the two walkers kept two bodies' room through the doorway: {nearest} um ({apart_nodes} um on two nodes)"
    );
}
