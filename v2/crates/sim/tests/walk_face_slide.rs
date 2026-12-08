//! #6185: a walker that slides along a solid face keeps its own space (#4215) as any other walker does. On N2's test
//! world a walker stands against the ring's west face (a solid block round (75, 0) m) and walks north along it, its
//! way pressing it into the face, past a body standing just off the face.
//!
//! What went wrong: the walk skill's guard (`skills::route`) cuts the part of a step toward the body and keeps the
//! side step, which presses into the face; the mover slides that along the face, toward the body again. The guard
//! bounded the slid part only while it remembered the edge ([`SLID`] ticks after a slide it saw). Held at two radii
//! and slack, the walker did not move, forgot the face after ten ticks, and its next step slid along it unguarded:
//! 13 to 53 mm nearer each eleven ticks, down to 155 mm here and 153 mm in the crowds of #5605.
//!
//! Now the edge is kept while the walker is held there, and this walker stays at 315 mm. The creep was also what
//! freed a walker held between an edge and a body; that walker now has an answer of its own: two met head-on with
//! no way round give way by id (#6775), and a crowd's edge is asked for a spot the asker can reach (#6776).
//!
//! [`SLID`]: skills::route::SLID

mod common;

use replica::pose::Vec3;
use replica::time::Micros;
use sim::host::Runner;
use skills::route::{ROOM, SLACK};

const SPEED: i64 = 1_400_000;
const TICK: Micros = 50_000;

/// No tick ends with the walker nearer the standing body than two radii and slack, or than it was a tick before when
/// that is less: the guard's rule, over a walk that slides along the face.
#[test]
fn c6185_a_step_slid_along_a_face_never_closes_on_a_body() {
    let (mut t, nodes) = common::town(b"souls/walk-face-slide/1");
    let ground = nodes["ground"];
    let mut r = Runner::new(TICK);
    let (a, b) = (common::id(1), common::id(2));
    // The walker's centre stands at x = 63.659 m against the face; the body stands 153 mm off it, 450 mm north.
    let standing = common::stand(&t, b, ground, Vec3::new(63_506_000, 0, -2_150_000));
    r.add_body(common::humanoid(), standing).unwrap();
    let walker = common::stand(&t, a, ground, Vec3::new(63_659_000, 0, -2_600_000));
    let goal = Vec3::new(63_300_000, 0, 5_000_000);
    common::walk(&mut r, &mut t, walker, SPEED, ground, goal).unwrap();
    let room = 2 * ROOM + SLACK;
    let mut was = i64::MAX;
    let mut nearest = i64::MAX;
    let mut closed = Vec::new();
    let mut slid = 0;
    for k in 0..400 {
        if r.runs.is_empty() {
            break;
        }
        let before = r.controller.body(a).unwrap().pose.position;
        r.tick(&mut t).unwrap();
        let p = r.controller.body(a).unwrap().pose.position;
        if p.x == before.x && p.z != before.z {
            slid += 1;
        }
        let d = common::dist(p, r.controller.body(b).unwrap().pose.position);
        if d < was.min(room) {
            closed.push((k, d / 1000));
        }
        (was, nearest) = (d, nearest.min(d));
    }
    println!(
        "slid {slid} ticks along the face; nearest {} mm; ticks it closed inside {} mm: {closed:?}",
        nearest / 1000,
        room / 1000
    );
    assert!(slid >= 10, "the walk slides along the face: {slid} ticks");
    assert!(
        closed.is_empty(),
        "a step along the face closed on the standing body inside two radii and slack: (tick, mm) {closed:?}"
    );
    assert!(nearest >= 2 * ROOM, "nearest {nearest} µm");
}
