//! Souls take the footpaths (#6525): an open-ground walk over 12 m follows a walkway that goes its way, joining and
//! leaving it at the best points, within 1.25 times its shortest walk and at least half on the walkway; every other
//! walk keeps today's route.
//!
//! On N2's test world with one footpath laid across the square (a thing with a line, its width and a floor with no
//! room): `cargo test -p sim --release --test walkways`.

mod common;

use common::{arrived, dist, id, stand, walk};
use import_eden::json::Json;
use replica::pose::Vec3;
use sim::host::Runner;
use sim::walk::town::Town;
use std::collections::BTreeMap;

const SPEED: i64 = 1_400_000;
const TICK: i64 = 50_000;
/// The footpath: along z = PATH_Z from x = -27 m to x = 27 m, 2 m wide (mm).
const PATH_Z: i64 = -18_000;
const PATH_WIDTH: i64 = 2_000;

/// The test world's facts, with the footpath across its square when `path` is set.
fn facts(path: bool) -> String {
    facts_at(path, 0)
}

/// The same, the footpath thing placed `dz` mm along z (its line and floor in its own frame).
fn facts_at(path: bool, dz: i64) -> String {
    let w = testworld::generate(1, 0).expect("the test world");
    if !path {
        return w.text;
    }
    let mut j = import_eden::json::parse(&w.text).expect("facts");
    let pts = |ps: &[[i64; 2]]| {
        Json::Arr(
            ps.iter()
                .map(|p| Json::Arr(vec![Json::Int(p[0]), Json::Int(p[1])]))
                .collect(),
        )
    };
    let (x0, x1, h) = (-27_000, 27_000, PATH_WIDTH / 2);
    let thing = Json::Obj(
        [
            ("id", Json::Str("footpath".into())),
            ("def", Json::Str("testworld-square@1".into())),
            ("ref", Json::Str("testworld-square@1".into())),
            ("parent", Json::Null),
            (
                "pose",
                Json::Arr(vec![
                    Json::Int(0),
                    Json::Int(0),
                    Json::Int(dz),
                    Json::Int(0),
                ]),
            ),
            ("scale_ppm", Json::Int(1_000_000)),
            ("name", Json::Str("the footpath".into())),
            (
                "shape",
                Json::Obj(vec![
                    (
                        "path".into(),
                        pts(&[[x0, PATH_Z], [0, PATH_Z], [x1, PATH_Z]]),
                    ),
                    ("width".into(), Json::Int(PATH_WIDTH)),
                ]),
            ),
            (
                "floors",
                Json::Arr(vec![Json::Obj(vec![
                    ("level".into(), Json::Int(0)),
                    ("y".into(), Json::Int(0)),
                    (
                        "polygon".into(),
                        pts(&[
                            [x0, PATH_Z - h],
                            [x1, PATH_Z - h],
                            [x1, PATH_Z + h],
                            [x0, PATH_Z + h],
                        ]),
                    ),
                ])]),
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), v))
        .collect(),
    );
    let Json::Obj(kv) = &mut j else {
        panic!("facts are an object")
    };
    for (k, v) in kv.iter_mut() {
        if k == "things"
            && let Json::Arr(a) = v
        {
            a.push(thing.clone());
        }
    }
    let mut out = String::new();
    testworld::write(&j, &mut out);
    out
}

fn town(path: bool) -> (Town, BTreeMap<String, replica::ids::Id>) {
    common::town_of(
        import_eden::load(&facts(path)).expect("the test world loads"),
        b"souls/walkways-test/1",
    )
}

fn m(x: i64, z: i64) -> Vec3 {
    Vec3::new(x * 1000, 0, z * 1000)
}

/// The legs and walked length of a walk on the open ground from `a` to `b` (mm).
fn plan(t: &mut Town, a: Vec3, b: Vec3) -> (Vec<sim::walk::Leg>, u64) {
    let ground = t.ground;
    let me = stand(t, id(1), ground, a);
    let (legs, metrics) = t
        .plan_with_metrics(&me, ground, b)
        .unwrap_or_else(|e| panic!("no plan: {}: {}", e.name, e.detail));
    (legs, metrics.walked_mm)
}

#[test]
fn the_graph_holds_the_footpath_and_nothing_on_a_world_without_one() {
    let (t, nodes) = town(true);
    let g = t.map.walkways(&t.tree, nodes["ground"]);
    let (points, joins) = g.counts();
    // 54 m cut every metre: 55 points, 54 joins along the line.
    assert_eq!((points, joins), (55, 54), "the footpath's graph");
    let (t, nodes) = town(false);
    assert!(t.map.walkways(&t.tree, nodes["ground"]).is_empty());
}

/// A walk 4 m beside the path's start to 6 m beside its end goes along it: its via points lie on the path, and it is
/// longer than its shortest walk by no more than a quarter.
#[test]
fn a_walk_beside_the_path_follows_it() {
    let (a, b) = (m(-25_000, -14_000), m(25_000, -12_000));
    let (mut plain, _) = town(false);
    let (legs, shortest) = plan(&mut plain, a, b);
    assert_eq!(legs.len(), 1, "no path: today's route");
    let (mut t, _) = town(true);
    let (legs, walked) = plan(&mut t, a, b);
    println!(
        "shortest {shortest} mm, by the path {walked} mm, {} legs",
        legs.len()
    );
    assert!(legs.len() >= 3, "via points on the path: {legs:?}");
    for l in &legs[..legs.len() - 1] {
        assert_eq!(l.link, None);
        assert!(
            (l.to.z - PATH_Z * 1000).abs() <= PATH_WIDTH * 500,
            "a via point off the path: {l:?}"
        );
    }
    assert_eq!(legs.last().unwrap().to, b);
    assert!(walked > shortest && walked * 4 <= shortest * 5);
}

/// Walks the rule leaves on today's route: under 12 m, too far from the path, and too long a detour.
#[test]
fn other_walks_keep_todays_route() {
    let (mut t, _) = town(true);
    let (mut plain, _) = town(false);
    for (what, a, b) in [
        ("under 12 m", m(-5_000, -16_000), m(5_000, -16_000)),
        (
            "over 20 m from the path",
            m(-25_000, 10_000),
            m(25_000, 12_000),
        ),
        ("a detour over 1.25", m(-25_000, -14_000), m(25_000, 15_000)),
    ] {
        let (legs, walked) = plan(&mut t, a, b);
        let (today, shortest) = plan(&mut plain, a, b);
        assert_eq!(legs, today, "{what}");
        assert_eq!(walked, shortest, "{what}");
    }
}

/// The same ground and ask give the same walk: two towns built from the same facts (a start and a restart), and the
/// same town asked twice.
#[test]
fn the_same_ground_gives_the_same_walk() {
    let (a, b) = (m(-25_000, -14_000), m(25_000, -12_000));
    let (mut t, nodes) = town(true);
    let (mut u, _) = town(true);
    assert_eq!(
        *t.map.walkways(&t.tree, nodes["ground"]),
        *u.map.walkways(&u.tree, nodes["ground"])
    );
    let first = plan(&mut t, a, b);
    assert_eq!(first, plan(&mut u, a, b));
    assert_eq!(first, plan(&mut t, a, b));
}

/// A walker walks the via points and arrives at its goal, staying near the path between them, with the never-stuck
/// ladder over it as a served world runs it: a via point passed is a leg done for the ladder too, so the walker, going
/// away from the first one for half a minute, is not ended for no progress toward it.
#[test]
fn a_walker_along_the_path_arrives() {
    let (mut t, nodes) = town(true);
    let ground = nodes["ground"];
    let (a, b) = (m(-25_000, -14_000), m(25_000, -12_000));
    let me = stand(&t, id(1), ground, a);
    let mut c = Runner::new(TICK);
    let mut l = sim::unstick::Ladder::new();
    let legs = walk(&mut c, &mut t, me, SPEED, ground, b).expect("a plan");
    l.add(id(1), id(10_001), SPEED, ground, b, legs);
    let mut on = 0;
    for _ in 0..2_000 {
        if c.runs.is_empty() {
            break;
        }
        l.step(&mut c, &mut t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        let p = c.controller.body(id(1)).unwrap().pose.position;
        on += usize::from((p.z - PATH_Z * 1000).abs() <= PATH_WIDTH * 500);
    }
    assert!(
        arrived(&c, id(1)).is_some(),
        "the walker arrives: {:?}",
        c.ended.get(&id(1))
    );
    assert!(l.log.is_empty(), "no rung climbed: {:?}", l.log);
    let p = c.controller.body(id(1)).unwrap().pose.position;
    assert!(dist(p, b) <= skills::route::AT_GOAL, "at the goal: {p:?}");
    // Some 50 m of its 60 on the path at 1.4 m a second, 20 ticks a second.
    assert!(on >= 500, "{on} ticks on the path");
}

/// A walkway's line goes where its thing stands, as its floor does: the footpath placed 4 m along z has its graph there.
#[test]
fn the_graph_follows_the_things_place() {
    let im = import_eden::load(&facts_at(true, 4_000)).expect("loads");
    let (t, nodes) = common::town_of(im, b"souls/walkways-test/1");
    let lines = sim::routes::walkways::lines_of(&t.tree, nodes["ground"]);
    assert_eq!(lines.len(), 1);
    assert!(
        lines[0].0.iter().all(|p| p[1] == PATH_Z + 4_000),
        "{lines:?}"
    );
    assert_eq!(t.map.walkways(&t.tree, nodes["ground"]).counts().0, 55);
}

/// Two lines that share a corner (a zero-length join) and a start beside the corner: the way is found and ends
/// (#6525's review: equal ways in once named each other and the way back never ended).
#[test]
fn lines_sharing_a_corner_give_a_way() {
    use sim::routes::walkways::Walkways;
    let lines = vec![
        (vec![[0, 0], [10_000, 0]], 2_000),
        (vec![[10_000, 0], [10_000, 20_000]], 2_000),
        (
            vec![[10_000, 20_000], [10_000, 20_000], [10_000, 30_000]],
            2_000,
        ),
    ];
    let g = Walkways::of(&lines, &|_| true);
    for from in [[12_000, -2_000], [10_000, -3_000], [-1_000, 1_000]] {
        let via = g.best(from, [10_000, 32_000]).expect("a way");
        assert!(via.len() >= 2 && via.len() < 20, "{via:?}");
        assert_eq!(*via.last().unwrap(), [10_000, 30_000]);
    }
}

/// A via point taken by a still body (#6525 A6): a body stands on the path's middle corner, a via point of the walk;
/// the walker still arrives.
#[test]
fn a_walker_past_a_still_body_on_a_via_point_arrives() {
    let (mut t, nodes) = town(true);
    let ground = nodes["ground"];
    let (a, b) = (m(-25_000, -14_000), m(25_000, -12_000));
    let (legs, _) = plan(&mut t, a, b);
    let corner = m(0, PATH_Z);
    assert!(
        legs.iter().any(|l| dist(l.to, corner) <= 1_000_000),
        "the corner is a via point: {legs:?}"
    );
    let mut c = Runner::new(TICK);
    let still = stand(&t, id(2), ground, corner);
    c.add_body(common::humanoid(), still)
        .expect("the still body");
    let me = stand(&t, id(1), ground, a);
    walk(&mut c, &mut t, me, SPEED, ground, b).expect("a plan");
    for _ in 0..4_000 {
        if c.runs.is_empty() {
            break;
        }
        c.tick(&mut t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
    }
    let p = c.controller.body(id(1)).unwrap().pose.position;
    assert!(
        arrived(&c, id(1)).is_some(),
        "the walker arrives; it is at {p:?}, {:?}",
        c.ended.get(&id(1))
    );
}
