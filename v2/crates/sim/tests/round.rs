//! Once round a held point (#7374): the legs of a move that goes round its contact (`skills::round`), stepped by the
//! world's host over the test world, as a form's round is at its contact.
//!
//! - On open ground one turn ends where it started, every tick on the ground and as far from the point as it stood
//!   (so its hand stays within reach of what it holds).
//! - Beside the ring's solid middle, the world's mover will not take the body into it: the round ends `round-blocked`,
//!   the body standing on the ground where it stopped.

mod common;

use replica::host::Progress;
use replica::moves::RoundSide;
use replica::pose::{Frame, Quat, Support, Vec3};
use sim::host::Runner;
use skills::round::{DRIFT, Round};

const TICK: i64 = 50_000;

fn flat(a: Vec3, b: [i64; 2]) -> i64 {
    let d = |u: i64, v: i64| i128::from(u - v).pow(2);
    i64::try_from((d(a.x, b[0]) + d(a.z, b[1])).isqrt()).unwrap()
}

/// Runs one round from `at` round the point `offset` from it, on `side`, in `length`: how it ended, and where the
/// body stood at each tick.
fn go(
    fixture: &[u8],
    at: Vec3,
    offset: [i64; 2],
    side: RoundSide,
    length: i64,
) -> (Progress, Vec<(Vec3, Support)>) {
    let (mut t, nodes) = common::town(fixture);
    let ground = nodes["ground"];
    let me = common::id(1);
    let body = t.surfaces[&ground]
        .place(
            me,
            Frame {
                node: ground,
                slot: None,
            },
            at,
            Quat::IDENTITY,
        )
        .expect("the body stands");
    let mut r = Runner::new(TICK);
    r.add(
        common::humanoid(),
        body,
        Box::new(Round::new(offset, side, length, 100_000)),
    )
    .expect("the round starts");
    let mut seen = Vec::new();
    for _ in 0..400 {
        if let Some((_, p)) = r.ended.get(&me) {
            return (p.clone(), seen);
        }
        r.tick(&mut t).expect("the tick runs");
        let b = r.controller.body(me).expect("the body");
        seen.push((b.pose.position, b.pose.support));
    }
    panic!("the round never ended");
}

#[test]
fn i7374_one_turn_round_a_point_on_open_ground_ends_where_it_started() {
    for side in [RoundSide::Left, RoundSide::Right] {
        let at = Vec3::new(-40_000_000, 0, 30_000_000);
        let offset = [550_000, 0];
        let centre = [at.x + offset[0], at.z + offset[1]];
        let (how, seen) = go(b"souls/round-7374/open", at, offset, side, 4_000_000);
        assert_eq!(how, Progress::Done, "{side:?}: once round");
        // A turn of 4 s at 50 ms a tick, with a tick or two for the start and the end.
        assert!(
            (78..=90).contains(&seen.len()),
            "{side:?}: {} ticks",
            seen.len()
        );
        for (i, (p, s)) in seen.iter().enumerate() {
            assert!(
                matches!(s, Support::Surface { .. }),
                "{side:?}: tick {i} on the ground, {s:?}"
            );
            let r = flat(*p, centre);
            assert!(
                (r - 550_000).abs() <= DRIFT / 2,
                "{side:?}: tick {i} {r} µm from the point"
            );
        }
        let end = seen.last().unwrap().0;
        assert!(
            flat(end, [at.x, at.z]) <= 150_000,
            "{side:?}: ends where it started, {end:?}"
        );
        // It went round: some tick stood on the far side of the point.
        assert!(
            seen.iter().any(|(p, _)| p.x > centre[0] + 400_000),
            "{side:?}: the far side"
        );
    }
}

#[test]
fn i7374_a_round_into_a_solid_ends_round_blocked_with_the_body_on_the_ground() {
    // The ring's solid middle is a block 22 m across round x = 75 m: a body on its walkway 0.8 m from it goes round a
    // point 0.64 m away and 0.4 m nearer the block, whose circle runs 0.24 m into it.
    let at = Vec3::new(75_000_000 - 11_800_000, 0, -500_000);
    let (how, seen) = go(
        b"souls/round-7374/blocked",
        at,
        [400_000, 500_000],
        RoundSide::Left,
        4_000_000,
    );
    assert_eq!(
        how,
        Progress::Failed(replica::encode::Name::new("round-blocked").unwrap())
    );
    let (p, s) = *seen.last().unwrap();
    assert!(
        matches!(s, Support::Surface { .. }),
        "stands on the ground, {s:?}"
    );
    assert!(p.x < 75_000_000 - 11_000_000, "not in the solid: {p:?}");
}

/// #7569: what blocks a round is never the thing it holds. Beside the ring's solid middle the middle is the nearest
/// thing in the way, and is named; passed over (`blocker_but`, as a round passes over what it holds), it is not.
#[test]
fn i7569_the_blocker_passes_over_the_thing_held() {
    let (t, nodes) = common::town(b"souls/round-7374/blocked");
    let ground = nodes["ground"];
    let here = [75_000_000 - 11_800_000, -500_000];
    let words = sim::walk::stall::blocker(&t.tree, ground, here);
    let (name, &middle) = nodes
        .iter()
        .find(|(_, id)| words.contains(&format!(" {},", replica::world_model::show(**id))))
        .unwrap_or_else(|| panic!("a named thing in the way: {words}"));
    let past = sim::walk::stall::blocker_but(&t.tree, ground, here, &[middle]);
    println!("{name}: {words} / passed over: {past}");
    assert!(
        !past.contains(&replica::world_model::show(middle)),
        "passed over: {past}"
    );
    assert_ne!(past, words);
}
