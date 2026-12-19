//! #8711: which bodies an edit check reads is decided by timing on a free-running clock, and is not one of the
//! recorder's inputs. Shown on the snapshot the clock and the edit checker share (`buildsafe::Moving`), with the two
//! threads' steps taken in a fixed order by one thread, so nothing here waits on the machine.
//!
//! A check job goes with the tick whose bodies it needs (`need`). The checker takes the newest snapshot there is once
//! one at `need` or later is built, so the same job reads the bodies of tick `need` when it reads before the clock's
//! next build, and a later tick's when it reads after. A lockstep job names the tick running as it is sent, and the
//! lockstep clock waits for its check before the next tick, so it reads that tick's in every run.
//!
//! A known limit, not behaviour to keep: when the recorder keeps what a check was checked on, the replay half of
//! this becomes an equality test on a world.

use std::time::Duration;

use replica::bodies::{Class, Family, Resource};
use replica::encode::Name;
use replica::ids::{Id, Scope};
use replica::pose::{Frame, Quat, Vec3};
use worldd::bodies::Bodies;
use worldd::buildsafe::Moving;
use worldd::testbodies;

fn humanoid() -> Family {
    let leg = |n: &str| Resource {
        name: Name::new(n).unwrap(),
        class: Class::Locomotion,
        slot: None,
    };
    Family {
        name: Name::new("souls:humanoid").unwrap(),
        resources: vec![leg("souls:leg-left"), leg("souls:leg-right")],
    }
}

/// A second body, standing two metres east of the first: what a tick's steps change between two snapshots.
fn arrive(b: &mut Bodies) -> Id {
    let id = Id::new(Scope([7; 16]), 9_100).unwrap();
    let ground = b.town.ground;
    let start = testbodies::start();
    let at = b.town.surfaces[&ground]
        .place(
            id,
            Frame {
                node: ground,
                slot: None,
            },
            Vec3::new(start.x + 2_000_000, start.y, start.z),
            Quat::IDENTITY,
        )
        .unwrap();
    b.add_body(humanoid(), at).unwrap();
    id
}

/// The bodies a check job that needs tick `need` is given, read now.
fn read(moving: &Moving, need: u64) -> Vec<Id> {
    let snapshot = moving
        .fresh(need, Some(Duration::ZERO))
        .unwrap_or_else(|_| panic!("a snapshot at tick {need} or later is built"));
    snapshot.bodies.iter().map(|w| w.body).collect()
}

#[test]
fn i8711_known_limit_a_free_run_check_reads_the_bodies_of_its_tick_or_of_a_later_one_by_when_it_reads()
 {
    let mut b = testbodies::bodies().unwrap();
    let moving = Moving::default();
    let first = testbodies::body();

    // Tick 1's snapshot point: the first offer builds.
    moving.offer_map(&b, 1, 1);
    // A job sent in tick 2, before that tick's snapshot point: on a free-running clock it goes with tick 1, the
    // newest tick whose snapshot point has passed (`EditQueue::offered`), and the clock is told one is wanted.
    let need = 1;
    moving.want();

    // Order A: the checker reads before the clock reaches tick 2's snapshot point.
    let early = read(&moving, need);

    // Tick 2: a body arrives; its snapshot point builds, because one was wanted.
    let second = arrive(&mut b);
    moving.offer_map(&b, 2, 2);

    // Order B: the same job, the checker reading after tick 2's snapshot point.
    let late = read(&moving, need);

    assert_eq!(early, vec![first], "read early: the last tick's bodies");
    assert_eq!(
        late,
        vec![first, second],
        "read late: the running tick's bodies, for the same job"
    );
    assert_ne!(
        early, late,
        "known limit (#8711): one job, two sets of bodies, by the order of two threads alone; nothing recorded says which"
    );

    // Lockstep sends the job with the tick running (`EditQueue::running`): at order A there is no snapshot it may
    // use, and the checker waits for tick 2's.
    let mut b = testbodies::bodies().unwrap();
    let moving = Moving::default();
    moving.offer_map(&b, 1, 1);
    moving.want();
    assert!(
        moving.fresh(2, Some(Duration::ZERO)).is_err(),
        "a lockstep job never reads the last tick's bodies"
    );
    let second = arrive(&mut b);
    moving.offer_map(&b, 2, 2);
    assert_eq!(read(&moving, 2), vec![first, second]);
}

#[test]
fn i8711_known_limit_a_check_that_waits_its_turn_reads_whatever_tick_built_last() {
    // The checker is one thread. A job that waits behind another reads when its turn comes: the newest snapshot
    // then, which is the one the last job sent made the clock build, however many ticks after its own.
    let mut b = testbodies::bodies().unwrap();
    let moving = Moving::default();
    let first = testbodies::body();
    moving.offer_map(&b, 1, 1);
    // The job, sent in tick 2 (needs tick 1). Ticks 2 to 9 pass; nobody asks, nothing is built.
    moving.want();
    moving.offer_map(&b, 2, 2);
    for tick in 3..10 {
        moving.offer_map(&b, tick, tick);
    }
    // Another job is sent in tick 10, where a body has arrived: tick 10's snapshot point builds.
    let second = arrive(&mut b);
    moving.want();
    moving.offer_map(&b, 10, 10);
    // The first job's turn comes now.
    assert_eq!(
        read(&moving, 1),
        vec![first, second],
        "known limit (#8711): a job sent in tick 2 is checked on tick 10's bodies"
    );
}
