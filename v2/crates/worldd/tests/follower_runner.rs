//! Follow inputs use the same stranger clearance at the real Runner/controller handoff.
#[path = "../../sim/tests/common/mod.rs"]
mod common;

use replica::pose::Vec3;
use sim::host::Runner;
use sim::walk::town::Town;

fn world() -> (Town, Runner, [replica::ids::Id; 3]) {
    world_at([0, 0])
}

fn bodies_at(offset: [i64; 2]) -> (Town, Runner, [replica::ids::Id; 3]) {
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
    (town, runner, ids)
}

fn world_at(offset: [i64; 2]) -> (Town, Runner, [replica::ids::Id; 3]) {
    let (town, mut runner, ids) = bodies_at(offset);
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

/// The served order path owns skills separately from Runner::runs.
#[test]
fn a_standing_follow_order_passes_a_stranger_with_every_input_guarded() {
    use replica::effects::Actor;
    use replica::encode::{Name, Value};
    use replica::intents::{Intent, Target};
    use sim::orders::{Orders, SlotAt, Where};
    use sim::spots::Ground;
    struct Floor(replica::ids::Id);
    impl Ground for Floor {
        fn stand(&self, node: replica::ids::Id, p: Vec3) -> Option<(Vec3, Vec3)> {
            (node == self.0).then_some((p, p))
        }
        fn passage(&self, _: replica::ids::Id, _: Vec3) -> bool {
            false
        }
        fn walk(
            &mut self,
            _: replica::ids::Id,
            _: Vec3,
            _: replica::ids::Id,
            _: Vec3,
        ) -> Option<i64> {
            None
        }
    }
    impl Where for Floor {
        fn toward(&self, _: replica::ids::Id, to: Vec3) -> Option<Vec3> {
            Some(to)
        }
        fn slot(&self, _: replica::ids::Id) -> Option<SlotAt> {
            None
        }
    }
    let (mut town, mut runner, [follower, leader, stranger]) = bodies_at([0, 0]);
    let floor = Floor(runner.controller.body(follower).unwrap().pose.frame.node);
    let original = runner.controller.body(stranger).unwrap().pose.position;
    let mut orders = Orders::new();
    let intent = Intent {
        actor: Actor::Soul(follower),
        verb: Name::new(skills::orders::FOLLOW).unwrap(),
        target: Some(Target::Node(leader)),
        parameters: std::collections::BTreeMap::from([(
            4,
            Value::Array(vec![Value::Uint(0), Value::Uint(0)]),
        )]),
        sequence: 1,
        basis: Value::Array(vec![]),
        expiry: 20_000_000,
        resources: vec![],
        fallbacks: vec![],
        replaces: None,
        body: None,
        reflex: false,
    };
    orders
        .accept(
            &mut runner.controller,
            &floor,
            &intent,
            common::id(81_010),
            0,
        )
        .unwrap();
    let mut passed = false;
    for tick in 0..200 {
        let (_, mut staged) = orders.stage(&mut runner.controller, &floor, tick * 50_000);
        let followers = staged
            .controls
            .iter()
            .filter_map(|(body, _, _)| {
                orders.open(*body).and_then(|order| {
                    matches!(order.what, sim::orders::What::Follow { .. }).then_some(*body)
                })
            })
            .collect();
        assert!(
            runner
                .guard_order_inputs(&mut town, &followers, &mut staged)
                .is_empty()
        );
        orders.finish(&mut runner.controller, &staged, tick * 50_000);
        let checked = staged
            .controls
            .iter()
            .find(|(body, _, _)| *body == follower)
            .unwrap()
            .2
            .velocity;
        assert_eq!(runner.controller.input(follower).unwrap().velocity, checked);
        let logged = orders
            .log
            .iter()
            .rev()
            .flat_map(|effect| effect.events.iter().flatten())
            .find(|event| event.name.as_str() == sim::orders::INPUT)
            .unwrap();
        let int = |n: i64| {
            if n >= 0 {
                Value::Uint(n as u64)
            } else {
                Value::Nint(n.unsigned_abs() - 1)
            }
        };
        assert_eq!(
            logged.fields.get(&2),
            Some(&Value::Array(vec![
                int(checked.x),
                int(checked.y),
                int(checked.z)
            ])),
            "the durable order input is the checked physical input"
        );
        runner.tick(&mut town).unwrap();
        assert!(
            orders.open(follower).is_some(),
            "the standing follow stays active"
        );
        let at = runner.controller.body(follower).unwrap().pose.position;
        let stranger_at = runner.controller.body(stranger).unwrap().pose.position;
        assert_eq!(stranger_at, original, "the stranger stays fixed");
        let d2 = i128::from(at.x - stranger_at.x).pow(2) + i128::from(at.z - stranger_at.z).pow(2);
        assert!(
            d2 >= 315_000_i128.pow(2),
            "standing order crossed walker clearance: {at:?}"
        );
        if at.x > stranger_at.x + 315_000 {
            passed = true;
            break;
        }
    }
    assert!(passed, "the standing order actually passes the stranger");
}

#[test]
fn precise_follow_closes_the_final_residual_at_both_parts_working_offsets() {
    use sim::activity::carry::Load;
    use skills::close::{Follow, FollowArrival};
    let entry = replica::rules::json::parse(include_str!(
        "../../../../content/kinds/carpentry/timber_rail.json"
    ))
    .unwrap();
    let [back, front] = Load::of(&entry).unwrap().places();
    // From the end stations at (-450,850) and (450,-850) mm, then the straight load defaults.
    for offset in [[900_000, -1_700_000], [0, back - front]] {
        for [dx, dz] in [[0, 0], [-453, 190], [10_000, 0]] {
            for exact in [false, true] {
                let initial = [1_400_000 + offset[0] - 19, offset[1]];
                let (mut town, mut runner, [follower, leader, _]) = bodies_at(initial);
                let c = &runner.controller;
                let feet = c.body(leader).unwrap().pose.position;
                let requested = Vec3::new(feet.x + dx, 0, feet.z + dz);
                let floor = town.ground;
                let arrived = worldd::engine::steps::arrived_at(
                    c,
                    &mut town,
                    leader,
                    floor,
                    requested,
                    Some(feet),
                );
                assert_eq!(arrived, dx != 10_000);
                if exact && !arrived {
                    continue; // No exact profile for a leader short of the native endpoint.
                }
                let end = Vec3::new(feet.x + offset[0], feet.y, feet.z + offset[1]);
                let start = c.body(follower).unwrap().pose.position;
                assert_eq!(start.x + 19, end.x);
                let arrival = if exact {
                    FollowArrival::Exact { tick: runner.tick }
                } else {
                    FollowArrival::Ordinary
                };
                let skill = Follow::at(leader, offset, Some(20_000_000)).with_arrival(arrival);
                runner.start(follower, Box::new(skill)).unwrap();
                for _ in 0..5 {
                    runner.tick(&mut town).unwrap();
                    assert_eq!(runner.controller.body(leader).unwrap().pose.position, feet);
                    assert!(!runner.ended.contains_key(&follower));
                }
                let actual = runner.controller.body(follower).unwrap();
                assert_eq!(actual.pose.position, if exact { end } else { start });
                assert_eq!(actual.linear, Vec3::ZERO);
            }
        }
    }
}

#[test]
fn a_precise_offset_follow_keeps_native_stranger_clearance() {
    use skills::close::{Follow, FollowArrival};
    let (mut town, mut runner, [follower, leader, stranger]) = bodies_at([85_000, 0]);
    let pose = |runner: &Runner, id| runner.controller.body(id).unwrap().pose;
    let (before, still, other) = (
        pose(&runner, follower),
        pose(&runner, leader),
        pose(&runner, stranger),
    );
    let goal = Vec3::new(before.position.x + 19, before.position.y, before.position.z);
    let room = 2 * skills::route::ROOM + skills::route::SLACK;
    assert_eq!(room, 315_000);
    let mut previous = before.position;
    let profile = FollowArrival::Exact { tick: runner.tick };
    let skill = Follow::at(leader, [-1_315_000 + 19, 0], Some(20_000_000)).with_arrival(profile);
    runner.start(follower, Box::new(skill)).unwrap();
    for _ in 0..8 {
        runner.tick(&mut town).unwrap();
        let actual = pose(&runner, follower);
        assert!(sim::spots::to_segment(other.position, previous, actual.position) >= room);
        assert_eq!(actual.frame, before.frame);
        let build = runner.controller.build(follower).unwrap();
        let supported = town.surfaces[&actual.frame.node]
            .place_built(
                follower,
                actual.frame,
                actual.position,
                actual.orientation,
                build,
            )
            .unwrap();
        assert_eq!(actual, supported.pose);
        assert_ne!(actual.position, goal);
        assert_eq!(pose(&runner, stranger), other);
        assert_eq!(pose(&runner, leader), still);
        assert!(!runner.ended.contains_key(&follower));
        previous = actual.position;
    }
}
