//! Follower inputs keep the published walker gap without stopping a legal pass.
use crate::walk::town::follower_candidates;
use replica::pose::Vec3;

const TICK: i64 = 50_000;
const ROOM: i64 = 2 * skills::route::ROOM + skills::route::SLACK;

fn step(p: Vec3, v: Vec3) -> Vec3 {
    Vec3::new(
        p.x + v.x * TICK / 1_000_000,
        0,
        p.z + v.z * TICK / 1_000_000,
    )
}
fn distance(a: Vec3, b: Vec3) -> i64 {
    let (x, z) = (i128::from(a.x - b.x), i128::from(a.z - b.z));
    (x * x + z * z).isqrt() as i64
}

#[test]
fn a_follower_passes_a_stationary_stranger_at_walker_clearance() {
    let mut p = Vec3::new(-2_000_000, 0, 0);
    let goal = Vec3::new(2_000_000, 0, 0);
    for _ in 0..300 {
        let gap = distance(p, goal).max(1);
        if gap < 30_000 {
            break;
        }
        let speed = 1_000_000.min(gap * 1_000_000 / TICK);
        let want = Vec3::new(
            (goal.x - p.x) * speed / gap,
            0,
            (goal.z - p.z) * speed / gap,
        );
        p = step(p, follower_candidates(p, want, TICK, &[Vec3::ZERO])[0]);
        assert!(distance(p, Vec3::ZERO) >= ROOM, "{p:?}");
    }
    assert!(distance(p, goal) < 30_000, "the follower passed: {p:?}");
}

#[test]
fn two_approaching_inputs_keep_each_others_half_gap() {
    let (mut a, mut b) = (Vec3::new(-1_000_000, 0, 0), Vec3::new(1_000_000, 0, 0));
    for _ in 0..80 {
        let av = follower_candidates(a, Vec3::new(1_000_000, 0, 0), TICK, &[b])[0];
        let bv = follower_candidates(b, Vec3::new(-1_000_000, 0, 0), TICK, &[a])[0];
        a = step(a, av);
        b = step(b, bv);
        assert!(distance(a, b) >= ROOM);
    }
    assert!(a.x > b.x);
}

#[test]
fn a_close_stranger_is_never_approached_more_closely() {
    let p = Vec3::new(-200_000, 0, 0);
    for v in follower_candidates(p, Vec3::new(1_000_000, 0, 0), TICK, &[Vec3::ZERO]) {
        assert!(distance(step(p, v), Vec3::ZERO) >= distance(p, Vec3::ZERO));
    }
}
