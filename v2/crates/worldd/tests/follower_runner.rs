//! Follow inputs use the same stranger clearance at the real Runner/controller handoff.
#[path = "../../sim/tests/common/mod.rs"]
mod common;

use replica::pose::Vec3;
use sim::host::Runner;
use sim::walk::town::Town;

fn world() -> (Town, Runner, [replica::ids::Id; 3]) {
    let (town, nodes) = common::town(b"follow-runner-clearance");
    let ground = nodes["ground"];
    let ids = [common::id(81_001), common::id(81_002), common::id(81_003)];
    let mut runner = Runner::new(50_000);
    for (id, x) in ids.into_iter().zip([0, 4_000_000, 400_000]) {
        let body = common::stand(&town, id, ground, Vec3::new(-36_000_000 + x, 0, 30_000_000));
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
    for _ in 0..20 {
        runner.tick(&mut town).unwrap();
        let a = runner.controller.body(follower).unwrap().pose.position;
        let b = runner.controller.body(stranger).unwrap().pose.position;
        let dx = i128::from(a.x - b.x);
        let dz = i128::from(a.z - b.z);
        assert!(
            dx * dx + dz * dz >= 315_000_i128.pow(2),
            "follow crossed the walker clearance"
        );
        assert_eq!(b, original, "a follower never moves the stranger");
    }
}
