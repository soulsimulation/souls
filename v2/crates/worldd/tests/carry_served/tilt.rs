//! #5521: whether a served world repeats itself, before anything it does is recorded to be compared. A standing 2.4 m
//! frame, which `carry:lift` turns flat as it goes up, is lifted by two Souls and set down, in two new worlds.

use super::grips::{crew_at, word_that};
use super::*;
use sim::activity::carry::grips;

fn frame_at() -> Vec3 {
    Vec3::new(M, 0, -29 * M)
}

/// [`world`] with a 2.4 m frame standing on its square, its width along x.
fn standing_world(d: &Path) -> String {
    let mut f = json::parse(&world(d)).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    for (k, v) in top.iter_mut() {
        if let ("things", json::Value::Arr(a)) = (k.as_str(), v) {
            let at = frame_at();
            let s = json::Value::s;
            a.push(json::Value::Obj(vec![
                ("id".into(), s("tilt-frame")),
                ("def".into(), s("testworld-rack-upright@1")),
                ("ref".into(), s("testworld-rack-upright@1")),
                ("parent".into(), json::Value::Null),
                (
                    "pose".into(),
                    json::Value::Arr([at.x / 1000, 0, at.z / 1000, 0].map(num).to_vec()),
                ),
                ("scale_ppm".into(), num(1_000_000)),
                ("name".into(), s("tilt-frame")),
            ]));
        }
    }
    f.to_json()
}

/// What one run wrote of the crew's node and the frame: when (from the lift's first sample), and each pose.
async fn run(tag: &str) -> (Vec<String>, String) {
    let d = scratch(tag);
    let facts = standing_world(&d);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (0, -18), &socket, 2);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let (ground, load) = (im.nodes["ground"], im.nodes["tilt-frame"]);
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
    let l = Load::of(&construction("rack_upright.json")).unwrap();
    let [back, front] = l.places();
    let at = |along: i64| Vec3::new(frame_at().x + along, 0, frame_at().z);
    let places = [at(front), at(back)];
    let carry = crew_at(&mut souls, &dir, ground, &bodies, &[0, 1], &places).await;
    let lifted = souls[0]
        .act("carry:lift", carry, BTreeMap::from([(1, load.to_value())]))
        .await;
    let said = format!("{lifted:?}");
    if lifted.is_ok() {
        word_that(&dir, carry, "the frame lifted", |h| h.phase == grips::CARRY).await;
        let moves = moves_of(&dir, load).len();
        souls[1]
            .act("carry:set-down", carry, BTreeMap::new())
            .await
            .expect("set down");
        let end = Instant::now() + Duration::from_secs(20);
        while moves_of(&dir, load).len() == moves {
            assert!(Instant::now() < end, "not set down");
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }
    let mut rows = Vec::new();
    let mut t0 = None;
    for e in effects(&dir) {
        if let Body::Changes(cs) = &e.body {
            for c in cs {
                if let Change::Motion(h) = &c.change
                    && h.node == carry
                {
                    let from = *t0.get_or_insert(h.at);
                    rows.push(format!(
                        "{} {:?} {:?}",
                        h.at - from,
                        h.pose.position,
                        h.pose.orientation.parts()
                    ));
                }
            }
        }
    }
    for p in moves_of(&dir, load) {
        rows.push(format!("load {:?} {:?}", p.position, p.orientation.parts()));
    }
    drop(served);
    (rows, said)
}

/// A measurement, not a check of what the world does: it fails nothing but a run that could not be made.
#[tokio::test(flavor = "multi_thread")]
async fn tilt_whether_two_served_runs_of_the_same_lift_write_the_same() {
    let (a, said_a) = run("tilta").await;
    let (b, said_b) = run("tiltb").await;
    println!("TILT lift A {said_a}");
    println!("TILT lift B {said_b}");
    let same = a.iter().zip(&b).filter(|(x, y)| x == y).count();
    println!("TILT rows A {} B {} the same {same}", a.len(), b.len());
    for (k, (x, y)) in a
        .iter()
        .zip(&b)
        .enumerate()
        .filter(|(_, (x, y))| x != y)
        .take(4)
    {
        println!("TILT first differing row {k}:\nTILT   A {x}\nTILT   B {y}");
    }
    let tilts = a.iter().filter(|r| !r.contains(", 0, ")).count();
    println!("TILT rows of A not plainly a turn about the upright: {tilts}");
    assert!(!a.is_empty() && !b.is_empty(), "{said_a} {said_b}");
}
