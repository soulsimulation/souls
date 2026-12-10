//! #6185: a walker that slides along a solid face is meant to keep its own space (#4215) as any other walker does, and
//! does not yet. On N2's test world a walker stands against the ring's west face (a solid block round (75, 0) m) and
//! walks north along it, its way pressing it into the face, past a body standing just off the face.
//!
//! The cause: the walk skill's guard (`skills::route`) cuts the part of a step toward the body and keeps the side
//! step, which presses into the face; the mover slides that along the face, toward the body again. The guard bounds
//! the slid part only while it remembers the edge ([`SLID`] ticks after a slide it saw). Held at two radii and slack,
//! the walker does not move, forgets the face after ten ticks, and its next step slides along it unguarded: 13 to
//! 53 mm nearer each eleven ticks, down to 155 mm here and 153 mm in the crowds of #5605.
//!
//! The test is ignored, not fixed, because the creep is what frees a walker held between an edge and a body today.
//! With the edge kept while the walker is held there (the fix tried on #6185), this walker stays at 315 mm, and:
//! the walker waits for the world's ladder, whose shoulder turn takes it to 165 mm of a body standing on its own
//! spot beside the face, where its order ends and it rests (crowd `ring_face-n80` seed 1: two bodies at rest 165 mm
//! apart, 153 mm walking before); `unstick`'s stair onto a narrow door ends three of four walks `goal-unreachable`
//! at 38.1 s (four arrived at 23.45 s); and the stair swap of `turns` (A5) stops at 35 of 100 arrived (100 before,
//! the nearest two bodies standing on one floor 154 mm apart). The guard's fix lands with an answer for a walker
//! held so.
//!
//! Measured again on 10 Dec 2026 with #7050's fix (the edge kept while held, a gap ahead between two standing bodies,
//! a step back the way it came, a stalled way round given up) on main after #7131: this test passes (315 mm), but
//! `turns` A5 is 97 of 100 (100 on main), `unstick` A1 fails its bounds (passes on main), `ring_face-n80` seed 1
//! rests two bodies 508 mm apart (passes on main), and the crowd gate's bar 4 (pairs at rest under 540 mm, three seeds)
//! is 2 on event-60 (0 on main) and 7 on indoors-12 (2 on main), most at 307 to 315 mm: walkers the guard now holds
//! stop as near as the crowd allows. So it stays ignored.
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
#[ignore = "#6185, not fixed: held at the face the walker closes to 155 mm of the body (nine steps inside 315 mm); the fix tried (#7050) holds 315 mm but rests crowd pairs at 307 to 315 mm (gate bar 4: event-60 0 to 2, indoors-12 2 to 7) and drops turns A5 to 97 of 100"]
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
