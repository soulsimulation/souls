//! #7557: a walk that ends short never leaves its body at rest within another body's room. Bodies sent to one point
//! at once, on N2's test world's open ground, through the real town, planner and controller: when every walk has
//! ended and the bodies have stood a second, no two stand nearer than both radii (`Size::apart_mm`).
//!
//! `cargo test -p worldd --release --test rest_room -- --nocapture` prints where each stands and how its walk ended.
use std::collections::BTreeMap;

use replica::bodies::{Class, Family, Resource};
use replica::effects::{Actor, Header, schema_hash};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Purpose, Scope};
use replica::kinds::sizes::Size;
use replica::pose::{Frame, Quat, Vec3};
use sim::links::Doors;
use sim::walk::town::Town;
use worldd::bodies::{Ask, Asked, Bodies};

const TICK: i64 = 50_000;

fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}

fn id(n: u64) -> Id {
    Id::new(Scope([0x75; 16]), n).unwrap()
}

fn family() -> Family {
    Family {
        name: name("souls:humanoid"),
        resources: ["souls:leg-left", "souls:leg-right"]
            .into_iter()
            .map(|s| Resource {
                name: name(s),
                class: Class::Locomotion,
                slot: None,
            })
            .collect(),
    }
}

fn town() -> (Town, Id) {
    let generated = testworld::generate(1, 0).unwrap();
    let im = import_eden::load(&generated.text).unwrap();
    let (root, ground) = (im.nodes["world"], im.nodes["ground"]);
    let header = Header::read(
        &encode(&Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"souls/7557/1").to_bytes()),
            ),
            (2, Value::Bytes(schema_hash().to_bytes())),
            (3, Value::Bytes(root.scope().0.to_vec())),
            (4, root.to_value()),
            (5, Value::Uint(0)),
            (6, Value::Array(vec![])),
            (7, Value::Array(vec![])),
        ])))
        .unwrap(),
    )
    .unwrap();
    let next = im.tree.to_state().next;
    (
        Town::new(im.tree, ground, Doors::new(header, im.rules, next)).unwrap(),
        ground,
    )
}

fn flat(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

/// Sends each body standing at `starts` (mm, the ground) to `goal` (mm) on one tick, runs until every walk has ended
/// and a second more; returns where each stands (µm), how each walk ended, and the least distance (µm) of two bodies
/// both standing still a second or more at any tick (the crowd gate's bar 4: at rest, its walk ended or not).
fn run(starts: &[[i64; 2]], goal: [i64; 2]) -> (Vec<Vec3>, Vec<Result<(), String>>, (i64, usize, usize)) {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let bodies: Vec<_> = starts
        .iter()
        .enumerate()
        .map(|(k, p)| {
            town.surfaces[&ground]
                .place(
                    id(1 + k as u64),
                    frame,
                    Vec3::new(p[0] * 1000, 0, p[1] * 1000),
                    Quat::IDENTITY,
                )
                .unwrap()
        })
        .collect();
    let mut b = Bodies::new(town, TICK).unwrap();
    for body in bodies {
        b.add_body(family(), body).unwrap();
    }
    let asks = (0..starts.len())
        .map(|k| {
            let who = id(1 + k as u64);
            (
                id(100 + k as u64),
                Asked {
                    body: who,
                    actor: Actor::Soul(who),
                    ask: Ask::Walk {
                        node: ground,
                        point: Some(Vec3::new(goal[0] * 1000, 0, goal[1] * 1000)),
                        gait: None,
                    },
                    fallbacks: vec![],
                },
            )
        })
        .collect();
    let started = b.start(asks);
    assert!(started.iter().all(|(_, r)| r.is_ok()), "{started:?}");
    let mut ended: BTreeMap<Id, Result<(), String>> = BTreeMap::new();
    let mut now = 0;
    let mut quiet = 0;
    let n = starts.len();
    let pos = |b: &Bodies, k: usize| b.runner.controller.body(id(1 + k as u64)).unwrap().pose.position;
    let mut was: Vec<Vec3> = (0..n).map(|k| pos(&b, k)).collect();
    let mut still = vec![0u32; n];
    let mut least = (i64::MAX, 0, 0);
    while now < 60_000_000 && quiet < 40 {
        now += TICK;
        let _ = b.start(Vec::new());
        for (i, how) in b.step(now) {
            ended.insert(i, how);
        }
        for k in 0..n {
            let q = pos(&b, k);
            still[k] = if q == was[k] { still[k] + 1 } else { 0 };
            was[k] = q;
        }
        for a in 0..n {
            for c in a + 1..n {
                if still[a] >= 20 && still[c] >= 20 {
                    least = least.min((flat(was[a], was[c]), a, c));
                }
            }
        }
        if ended.len() == n {
            quiet += 1;
        }
    }
    assert_eq!(ended.len(), starts.len(), "every walk ends: {ended:?}");
    let at = (0..starts.len())
        .map(|k| {
            b.runner
                .controller
                .body(id(1 + k as u64))
                .unwrap()
                .pose
                .position
        })
        .collect();
    (at, ended.into_values().collect(), least)
}

#[test]
fn probe_7557_cases() {
    let cases: Vec<(&str, Vec<[i64; 2]>, [i64; 2])> = vec![
        ("line", vec![[-3_000, 0], [-3_600, 0], [-4_200, 0]], [0, 0]),
        ("abreast", vec![[-3_000, -600], [-3_000, 0], [-3_000, 600]], [0, 0]),
        ("three sides", vec![[-3_000, 0], [2_000, 2_000], [2_000, -2_000]], [0, 0]),
        ("abreast, goal behind", vec![[-600, 0], [0, 0], [600, 0]], [0, -3_000]),
        ("line, goal behind", vec![[0, 0], [0, -600], [0, -1_200]], [0, 2_000]),
        ("line toward, goal at the last", vec![[0, 0], [0, 600], [0, 1_200]], [0, 1_200]),
        ("six from one side", vec![[-3_000, -900], [-3_000, -300], [-3_000, 300], [-3_000, 900], [-3_600, 0], [-3_600, 600]], [0, 0]),
        ("eight round", vec![[-2_000, 0], [2_000, 0], [0, 2_000], [0, -2_000], [-1_400, -1_400], [1_400, 1_400], [-1_400, 1_400], [1_400, -1_400]], [0, 0]),
    ];
    for (name, starts, goal) in cases {
        let (_, how, least) = run(&starts, goal);
        println!("#7557 probe {name}: ended {how:?}, least at rest {} mm ({}, {})", least.0 / 1000, least.1, least.2);
    }
}

/// Three bodies a step apart in a line, sent at once to one point 3 m ahead of the first: the ones behind are held
/// short by the crowd at the point. None rests within another's room.
#[test]
fn three_bodies_sent_to_one_point_at_once_rest_outside_each_others_room() {
    let apart = Size::Standard.apart_mm(Size::Standard) * 1000;
    let cases: [(&str, [[i64; 2]; 3]); 3] = [
        ("in a line", [[-3_000, 0], [-3_600, 0], [-4_200, 0]]),
        ("abreast", [[-3_000, -600], [-3_000, 0], [-3_000, 600]]),
        ("from three sides", [[-3_000, 0], [2_000, 2_000], [2_000, -2_000]]),
    ];
    let goal = [0, 0];
    for (name, starts) in cases {
        let (at, how, (least, ..)) = run(&starts, goal);
        println!(
            "#7557 {name}: ended {how:?}, at {:?}, nearest pair {} mm",
            at.iter()
                .map(|p| (p.x / 1000, p.z / 1000))
                .collect::<Vec<_>>(),
            least / 1000
        );
        assert!(
            least >= apart - 10_000,
            "{name}: two bodies rest {} mm apart, within both radii ({} mm)",
            least / 1000,
            apart / 1000
        );
    }
}

