//! Follow inputs use the same stranger clearance at the real Runner/controller handoff.
#[path = "../../sim/tests/common/mod.rs"]
mod common;

use replica::pose::Vec3;
use sim::host::Runner;
use sim::walk::town::Town;

fn world() -> (Town, Runner, [replica::ids::Id; 3]) {
    world_at([0, 0])
}

fn world_at(offset: [i64; 2]) -> (Town, Runner, [replica::ids::Id; 3]) {
    let (town, nodes) = common::town(b"follow-runner-clearance");
    let ground = nodes["ground"];
    let ids = [common::id(81_001), common::id(81_002), common::id(81_003)];
    let mut runner = Runner::new(50_000);
    for (id, x) in ids.into_iter().zip([0, 1_400_000, 400_000]) {
        let [x, z] = if id == ids[0] { offset } else { [x, 0] };
        let body = common::stand(
            &town,
            id,
            ground,
            Vec3::new(-36_000_000 + x, 0, 30_000_000 + z),
        );
        runner.add_body(common::humanoid(), body).unwrap();
    }
    runner
        .start(
            ids[0],
            Box::new(skills::orders::follow(
                ids[1],
                (0, 0),
                None,
                Some([0, 0]),
                None,
                20_000_000,
            )),
        )
        .unwrap();
    (town, runner, ids)
}

#[test]
fn a_real_follow_keeps_walker_distance_from_a_stranger() {
    let (mut town, mut runner, [follower, _, stranger]) = world();
    let original = runner.controller.body(stranger).unwrap().pose.position;
    let mut passed = false;
    for _ in 0..200 {
        runner.tick(&mut town).unwrap();
        assert!(
            !runner.ended.contains_key(&follower),
            "the follow must stay active through the pass"
        );
        let a = runner.controller.body(follower).unwrap().pose.position;
        let b = runner.controller.body(stranger).unwrap().pose.position;
        let dx = i128::from(a.x - b.x);
        let dz = i128::from(a.z - b.z);
        assert!(
            dx * dx + dz * dz >= 315_000_i128.pow(2),
            "follow crossed the walker clearance"
        );
        assert_eq!(b, original, "a follower never moves the stranger");
        if a.x > b.x + 315_000 {
            passed = true;
            break;
        }
    }
    assert!(
        passed,
        "the follower must pass the stranger, not merely stop safely: position={:?}, ended={:?}",
        runner.controller.body(follower).unwrap().pose.position,
        runner.ended.get(&follower),
    );
}

#[test]
fn runner_uses_all_current_memberships_and_forgets_a_leave() {
    use std::collections::{BTreeMap, BTreeSet};
    let step = |shared: bool| {
        let (mut town, mut runner, [follower, _, stranger]) = world();
        let (first, second) = (common::id(82_001), common::id(82_002));
        let mut groups = BTreeMap::from([
            (follower, BTreeSet::from([first, second])),
            (stranger, BTreeSet::from([second])),
        ]);
        runner.activity_memberships(groups.clone());
        if !shared {
            groups.get_mut(&follower).unwrap().remove(&second);
            runner.activity_memberships(groups);
        }
        let before = runner.controller.body(follower).unwrap().pose.position;
        runner.tick(&mut town).unwrap();
        runner.controller.body(follower).unwrap().pose.position.x - before.x
    };
    let shared = step(true);
    let left = step(false);
    assert!(
        shared > left,
        "a second shared activity exempts the pair, leaving removes the exemption"
    );
    assert!(left > 0, "the guard permits a safe forward step");
}

#[test]
fn mover_rounding_does_not_discard_a_legal_follower_side_step() {
    use replica::pose::{ControllerInput, Mode};
    let (mut town, mut runner, [follower, _, stranger]) = world_at([225_483, 264_584]);
    let body = *runner.controller.body(follower).unwrap();
    // The unreserved half-gap candidate at this point is legal before the mover rounds each displacement.
    // At 50 ms its x/z displacement rounds by +0.35/-0.45 micrometres, changing the strict bound check.
    let proposed = Vec3::new(475_313, 0, 290_109);
    let probe = sim::controller::Controller::probe(
        &town.surfaces[&body.pose.frame.node],
        &body,
        ControllerInput {
            velocity: proposed,
            mode: Mode::Surface,
        },
        50_000,
        0,
    )
    .unwrap();
    assert_eq!(probe.pose.position.x - body.pose.position.x, 23_766);
    assert_eq!(probe.pose.position.z - body.pose.position.z, 14_505);
    let stranger_at = runner.controller.body(stranger).unwrap().pose.position;
    runner.tick(&mut town).unwrap();
    let after = runner.controller.body(follower).unwrap().pose.position;
    assert_ne!(
        after, body.pose.position,
        "rounding must not discard every safe side step"
    );
    let dx = i128::from(after.x - stranger_at.x);
    let dz = i128::from(after.z - stranger_at.z);
    assert!(dx * dx + dz * dz >= 315_000_i128.pow(2));
    assert_eq!(
        runner.controller.body(stranger).unwrap().pose.position,
        stranger_at
    );
}
