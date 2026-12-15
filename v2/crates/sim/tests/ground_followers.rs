//! The follower guard reads live activity groups and the mover's current bodies.
mod common;

use replica::pose::{ControllerInput, Frame, Mode, Quat, Vec3};
use sim::controller::Controller;
use std::collections::{BTreeMap, BTreeSet};

#[test]
fn only_a_shared_live_activity_exempts_a_pair() {
    let (mut town, nodes) = common::town(b"follower-live-groups");
    let ground = nodes["ground"];
    let (a, b, c) = (common::id(80_001), common::id(80_002), common::id(80_003));
    let p = Vec3::new(-36_000_000, 0, 30_000_000);
    let mut controller = Controller::new();
    for (id, x, z) in [(a, 0, 0), (b, 400_000, 0), (c, 0, 2_000_000)] {
        let body = town.surfaces[&ground]
            .place(
                id,
                Frame {
                    node: ground,
                    slot: None,
                },
                Vec3::new(p.x + x, 0, p.z + z),
                Quat::IDENTITY,
            )
            .unwrap();
        controller.add(common::humanoid(), body).unwrap();
    }
    let want = ControllerInput {
        velocity: Vec3::new(1_000_000, 0, 0),
        mode: Mode::Surface,
    };
    let followers = BTreeSet::from([a]);
    let first = common::id(90_001);
    let second = common::id(90_002);
    let mut groups = BTreeMap::from([
        (a, BTreeSet::from([first])),
        (b, BTreeSet::from([second])),
        (c, BTreeSet::from([second])),
    ]);
    let mut inputs = vec![(a, 1, want), (c, 2, want)];
    assert!(
        town.guard_followers(&controller, &followers, &groups, &mut inputs, 50_000)
            .is_empty()
    );
    assert!(
        inputs[0].2.velocity.x < want.velocity.x,
        "another crew is still a stranger"
    );
    assert_eq!(inputs[1].2, want, "ordinary walking inputs are untouched");
    // A body can join another activity without losing its first membership.
    groups.get_mut(&a).unwrap().insert(second);
    let mut inputs = vec![(a, 1, want)];
    assert!(
        town.guard_followers(&controller, &followers, &groups, &mut inputs, 50_000)
            .is_empty()
    );
    assert_eq!(
        inputs[0].2, want,
        "a current shared membership allows close work"
    );
    groups.get_mut(&a).unwrap().remove(&second);
    let mut inputs = vec![(a, 1, want)];
    assert!(
        town.guard_followers(&controller, &followers, &groups, &mut inputs, 50_000)
            .is_empty()
    );
    assert!(
        inputs[0].2.velocity.x < want.velocity.x,
        "leaving removes the exemption immediately"
    );
    assert_eq!(
        controller.body(a).unwrap().pose.position,
        p,
        "the guard only proposes inputs"
    );
}

/// #8406: a loaded follower honours the outsider's actual width even in the same activity,
/// while the other end of the same load can keep its grip.
#[test]
fn carrying_exempts_contact_but_not_shared_membership() {
    use replica::kinds::sizes::{Build, Size};
    use sim::host::{Carried, Runner, Staged};
    let (mut town, nodes) = common::town(b"carry-follower-room");
    let ground = nodes["ground"];
    town.prepare_classes([Size::Large]).unwrap();
    let (a, b, c) = (common::id(70_001), common::id(70_002), common::id(70_003));
    let mut runner = Runner::new(50_000);
    for (id, x, size) in [
        (a, 0, Size::Standard),
        (b, 800_000, Size::Large),
        (c, -800_000, Size::Large),
    ] {
        let build = Build {
            size,
            ..Build::STANDARD
        };
        let moved = town.surfaces_for(size).unwrap()[&ground]
            .place_built(
                id,
                Frame {
                    node: ground,
                    slot: None,
                },
                Vec3::new(-36_000_000 + x, 0, 30_000_000),
                Quat::IDENTITY,
                build,
            )
            .unwrap();
        town.set_class(id, size);
        runner
            .controller
            .add_built(common::humanoid(), moved, build)
            .unwrap();
    }
    let activity = common::id(80_000);
    runner.activity_memberships([a, b, c].map(|id| (id, BTreeSet::from([activity]))).into());
    runner.carrying(vec![Carried::new(
        common::id(80_001),
        ground,
        ([0, 0], [-800_000, 0]),
        50_000,
        0,
        Vec3::ZERO,
        vec![a, c],
    )]);
    let mut velocity = |x| {
        let mut staged = Staged::default();
        staged.controls.push((
            a,
            1,
            ControllerInput {
                velocity: Vec3::new(x, 0, 0),
                mode: Mode::Surface,
            },
        ));
        assert!(
            runner
                .guard_order_inputs(&mut town, &BTreeSet::from([a]), &mut staged)
                .is_empty()
        );
        staged.controls[0].2.velocity.x
    };
    assert!(
        velocity(1_000_000) <= 200_000,
        "only half of the remaining 20 mm"
    );
    assert_eq!(
        velocity(-1_000_000),
        -1_000_000,
        "the actual partner keeps its place"
    );
}
