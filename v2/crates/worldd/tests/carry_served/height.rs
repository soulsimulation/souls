//! E210 (#5462, E103 D4) on a served world, by Souls' own intents through a real gateway: a load is carried with its
//! grips where a standing body holds a load, 1.05 m above its carriers' feet. The generator, gripped at its skid,
//! rises to 1.54 m; a beam, a 2x4, a sheet and a lying frame stay within 1 mm of where they were carried; the stair
//! flight, whose top would be above 2.1 m so carried, is carried by its middle at 1.05 m as before.

use super::grips::{crew_at, word_that};
use super::*;
use sim::activity::carry::HEIGHT;
use sim::activity::carry::grips::{self, Holds};

#[path = "stair_approach.rs"]
mod stair_approach;

/// Where each load lies, its middle (the frame's foot), on N2's square: each along x but the generator and the beam.
fn sheet_at() -> Vec3 {
    Vec3::new(-4 * M, 0, -24 * M)
}
fn two_by_four_at() -> Vec3 {
    Vec3::new(-4 * M, 0, -29 * M)
}
fn stair_at() -> Vec3 {
    Vec3::new(3 * M, 0, -24 * M)
}
fn frame_at() -> Vec3 {
    Vec3::new(M, 0, -29 * M)
}
fn generator_at() -> Vec3 {
    Vec3::new(10 * M, 0, -26 * M)
}

/// [`world`] with a 2x4, the generator and a plywood sheet on its square, and a 2.4 m frame lying along +x, its face
/// up (38 mm above the ground at its origin, its foot); or, `stair`, a stair flight alone. A sheet or a stair flight
/// brings the floors its kind declares (#5284), nodes the import here does not mint, so a thing after it would have
/// another id in the served world: each is the last.
fn height_world(d: &Path, stair: bool) -> String {
    let mut f = json::parse(&world(d)).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    let refs = [
        ("e210-sheet@1", "mars:plywood_sheet"),
        ("e210-two-by-four@1", "mars:two_by_four"),
        ("e210-stair@1", "mars:stair_flight"),
        ("e210-generator@1", "mars:generator"),
    ];
    let mut things = vec![
        (
            "e210-two-by-four",
            "e210-two-by-four@1",
            two_by_four_at(),
            0,
            false,
        ),
        (
            "e210-generator",
            "e210-generator@1",
            generator_at(),
            0,
            false,
        ),
        (
            "e210-frame",
            "testworld-rack-upright@1",
            frame_at(),
            38,
            true,
        ),
        ("e210-sheet", "e210-sheet@1", sheet_at(), 0, false),
    ];
    if stair {
        things = vec![("e210-stair", "e210-stair@1", stair_at(), 0, false)];
    }
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => {
                for (r, name) in refs {
                    let hash = replica::encode::to_hex(&replica::ids::sha256(
                        format!("souls/testworld/{r}").as_bytes(),
                    ));
                    a.push(json::Value::Obj(vec![
                        ("ref".into(), json::Value::s(r)),
                        ("hash".into(), json::Value::s(&hash)),
                        ("name".into(), json::Value::s(name)),
                        ("form".into(), json::Value::s("point")),
                    ]));
                }
            }
            ("things", json::Value::Arr(a)) => {
                for &(id, r, at, y, lying) in &things {
                    let mut t = vec![
                        ("id".into(), json::Value::s(id)),
                        ("def".into(), json::Value::s(r)),
                        ("ref".into(), json::Value::s(r)),
                        ("parent".into(), json::Value::Null),
                        (
                            "pose".into(),
                            json::Value::Arr([at.x / 1000, y, at.z / 1000, 0].map(num).to_vec()),
                        ),
                        ("scale_ppm".into(), num(1_000_000)),
                        ("name".into(), json::Value::s(id)),
                    ];
                    if lying {
                        t.push(("lying".into(), json::Value::Bool(true)));
                    }
                    a.push(json::Value::Obj(t));
                }
            }
            _ => {}
        }
    }
    f.to_json()
}

/// The lowest corner of a thing of `entry`'s bounds (x and z about its origin, y from it up) at `pose`, µm.
fn lowest(entry: &json::Value, pose: &Pose) -> i64 {
    let b: Vec<i64> = entry
        .get("geometry")
        .and_then(|g| g.get("bounds_mm"))
        .and_then(json::Value::arr)
        .unwrap()
        .iter()
        .map(|v| match v {
            json::Value::Int(n) => *n as i64 * 1000,
            _ => panic!("a side"),
        })
        .collect();
    (0..8)
        .map(|k| {
            let s = |bit: i64, half: i64| if k & bit == 0 { half } else { -half };
            let y = if k & 2 == 0 { 0 } else { b[1] };
            let c = pose
                .orientation
                .rotate(Vec3::new(s(1, b[0] / 2), y, s(4, b[2] / 2)))
                .unwrap();
            pose.position.y + c.y
        })
        .min()
        .unwrap()
}

/// The carry `activity`'s node where its lift's track ended (`souls:carry-track` `souls:lifted`, within 20 s).
fn node_lifted(dir: &Path, activity: Id) -> Pose {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let es = effects(dir);
        let t1 = es
            .iter()
            .flat_map(|e| e.events.iter().flatten())
            .find(|ev| {
                ev.name.as_str() == "souls:carry-track"
                    && ev.fields.get(&1) == Some(&activity.to_value())
                    && matches!(ev.fields.get(&3), Some(Value::Text(t)) if t.as_str() == "souls:lifted")
            })
            .and_then(|ev| match ev.fields.get(&5) {
                Some(Value::Uint(n)) => i64::try_from(*n).ok(),
                _ => None,
            });
        if let Some(t1) = t1 {
            let at = es
                .iter()
                .filter_map(|e| match &e.body {
                    Body::Changes(cs) => Some(cs),
                    _ => None,
                })
                .flatten()
                .filter_map(|c| match &c.change {
                    Change::Motion(h) if h.node == activity && h.at <= t1 => Some(h.pose),
                    _ => None,
                })
                .next_back();
            return at.expect("the node's sample at the lift's end");
        }
        assert!(Instant::now() < end, "no souls:lifted said of the carry");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The carry `activity`'s node height above its carriers' feet (on the open ground, y 0) once `load` is lifted, and
/// each carrier's two hands' heights there, µm: the node, `load` in its slot, each hand of `holds` on it.
pub(super) fn lifted_heights(dir: &Path, activity: Id, load: Id, holds: &Holds) -> (i64, Vec<i64>) {
    let node = node_lifted(dir, activity);
    let rider = *moves_of(dir, load)
        .iter()
        .rev()
        .find(|p| p.frame.node == activity)
        .expect("lifted into the carry's slot");
    let up = |p: Vec3| {
        let r = rider.orientation.rotate(p).unwrap();
        let q = Vec3::new(
            rider.position.x + r.x,
            rider.position.y + r.y,
            rider.position.z + r.z,
        );
        node.position.y + node.orientation.rotate(q).unwrap().y
    };
    let hands = holds
        .holds
        .iter()
        .flat_map(|h| h.hands.iter().map(|p| up(*p)))
        .collect();
    (node.position.y, hands)
}

/// E210.2: each load lifted by its crew from where it lies (`carry:lift`), and the 2.4 m frame also taken lying
/// (`part:take`): its node is carried at its own height (`Load::carried`, the issue's values within 1 mm) and every
/// carrier's two hands are at 1.05 m within 1 mm. The generator's hands were at 0.56 m, its carriers crouched: they are
/// at 1.05 m.
#[tokio::test(flavor = "multi_thread")]
async fn e210_each_load_is_carried_with_its_grips_at_1_05_m_the_generator_upright() {
    carry_each(false).await;
}

/// E210.2: the stair flight keeps its node at 1.05 m and its hands at 0.06 m (its top would be 3.03 m by its grips).
#[tokio::test(flavor = "multi_thread")]
async fn e210_the_stair_flight_is_carried_by_its_middle_as_before() {
    carry_each(true).await;
}

/// Each load of [`height_world`] (`stair`) and the yard's beam lifted, checked and set down in turn.
async fn carry_each(stair: bool) {
    let d = scratch(if stair { "e210s" } else { "e210h" });
    let facts = height_world(&d, stair);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (0, -18), &socket, 4);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let ground = im.nodes["ground"];
    let lineage = im.nodes["world"].scope();
    let (url, tokens) = gateway(&socket, &ids).await;
    let mut souls = Vec::new();
    for (s, t) in ids.iter().zip(&tokens) {
        souls.push(Soul::connect(&url, *s, lineage, t).await);
    }
    for (j, s) in souls.iter_mut().enumerate() {
        s.act(
            "eden:walk",
            ground,
            point(Vec3::new((2 * j as i64) * M, 0, -18 * M)),
        )
        .await
        .expect("born");
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    // What, its node, its entry, where its middle lies, its length along x (else z), the verb, its node's height and
    // its hands' height (µm).
    let frame = Load::of(&construction("rack_upright.json")).unwrap();
    // Lying along +x, its top east: its middle half its length east of its foot.
    let frame_mid = Vec3::new(frame_at().x + frame.half_length, 0, frame_at().z);
    let cases = [
        (
            "the plywood sheet",
            "e210-sheet",
            "plywood_sheet.json",
            sheet_at(),
            true,
            "carry:lift",
            1_050_500,
            HEIGHT,
        ),
        (
            "the 2x4",
            "e210-two-by-four",
            "two_by_four.json",
            two_by_four_at(),
            true,
            "carry:lift",
            1_050_500,
            HEIGHT,
        ),
        (
            "the beam",
            "yard-beam-4",
            "rack_beam.json",
            beam_at(),
            false,
            "carry:lift",
            HEIGHT,
            HEIGHT,
        ),
        (
            "the stair flight",
            "e210-stair",
            "stair_flight.json",
            stair_at(),
            true,
            "carry:lift",
            HEIGHT,
            60_000,
        ),
        (
            "the lying frame, taken",
            "e210-frame",
            "rack_upright.json",
            frame_mid,
            true,
            "part:take",
            HEIGHT,
            HEIGHT,
        ),
        (
            "the lying frame, lifted",
            "e210-frame",
            "rack_upright.json",
            frame_mid,
            true,
            "carry:lift",
            HEIGHT,
            HEIGHT,
        ),
        (
            "the generator",
            "e210-generator",
            "generator.json",
            generator_at(),
            false,
            "carry:lift",
            1_540_000,
            HEIGHT,
        ),
    ];
    for (what, id, file, mid, along_x, verb, node_at, hands_at) in cases {
        if (id == "e210-stair") != stair || (stair && id == "yard-beam-4") {
            continue;
        }
        let load = im.nodes[id];
        let l = Load::of(&construction(file)).unwrap();
        let [back, front] = l.places();
        let at = |along: i64, across: i64| match along_x {
            true => Vec3::new(mid.x + along, 0, mid.z + across),
            false => Vec3::new(mid.x - across, 0, mid.z + along),
        };
        let mut places = vec![at(front, 0), at(back, 0)];
        for [along, across] in l.side_places().into_iter().take(l.crew as usize - 2) {
            places.push(at(along, across));
        }
        let crew: Vec<usize> = (0..places.len()).collect();
        let carry = if stair {
            // Let the front pass before the back arrives. Otherwise the world's ordinary make-way rule can
            // step the idle back carrier aside while the front is still approaching; there is no carry yet.
            stair_approach::walk_in_order(
                &mut souls,
                &dir,
                ground,
                &bodies[..places.len()],
                &places,
            )
            .await;
            let asked = bodies[1..places.len()]
                .iter()
                .map(|b| b.to_value())
                .collect();
            let offered = souls[0]
                .act(
                    "activity:offer",
                    ground,
                    BTreeMap::from([
                        (1, carry_kind(&dir)),
                        (2, Value::Text(Name::new(FRONT).unwrap())),
                        (3, Value::Array(asked)),
                    ]),
                )
                .await
                .expect("offered");
            let carry = carry_made(&dir, &offered);
            for k in &crew[1..] {
                souls[*k]
                    .act("activity:accept", carry, BTreeMap::new())
                    .await
                    .expect("accepts");
            }
            carry
        } else {
            crew_at(&mut souls, &dir, ground, &bodies, &crew, &places).await
        };
        souls[0]
            .act(verb, carry, BTreeMap::from([(1, load.to_value())]))
            .await
            .unwrap_or_else(|r| panic!("{what}: {verb}: {r:?}"));
        let h = word_that(&dir, carry, what, |h| h.phase == grips::CARRY).await;
        let (node, hands) = lifted_heights(&dir, carry, load, &h);
        println!(
            "{what}: carried with its node {} mm and its hands {:?} mm above its carriers' feet",
            node as f64 / 1000.0,
            hands.iter().map(|y| y / 1000).collect::<Vec<_>>()
        );
        assert!(
            (node - node_at).abs() <= 1_000,
            "{what}: its node at {node_at} µm: {node}"
        );
        assert!(
            hands.len() == 2 * places.len() && hands.iter().all(|y| (y - hands_at).abs() <= 1_000),
            "{what}: each carrier's hands at {hands_at} µm: {hands:?}"
        );
        let lifted_moves = moves_of(&dir, load).len();
        souls[1]
            .act("carry:set-down", carry, BTreeMap::new())
            .await
            .expect("set down");
        // Set down from its own height onto the ground: its lowest corner on it.
        let end = Instant::now() + Duration::from_secs(20);
        while moves_of(&dir, load).len() == lifted_moves {
            assert!(Instant::now() < end, "{what}: not set down");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let rest = *moves_of(&dir, load).last().unwrap();
        let low = lowest(&construction(file), &rest);
        println!("{what}: set down, its lowest corner {low} µm up");
        assert!(low.abs() <= 2_000, "{what}: rests on the ground: {low}");
        for k in &crew {
            souls[*k]
                .act("activity:leave", carry, BTreeMap::new())
                .await
                .expect("a leave is always accepted");
        }
    }
    drop(served);
}
