//! #8375: a put at a place of a thing's slot that no stand point of the thing brings within an arm of the shoulder is
//! refused `place-out-of-reach` through the served act path, before any walk, naming the place and the distance; the
//! thing stays in the hand.
use super::*;

#[test]
fn i8375_a_put_at_a_place_no_stand_point_reaches_is_refused() {
    let (run, mut a, _) = serve("i8375");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("a takes the vessel");
    let put = a.act("test:put_far", Some(rack()), BTreeMap::new());
    println!("#8375 put_far: {put:?} {:?}", a.detail());
    assert_eq!(put, Err("place-out-of-reach".to_owned()));
    let said = a.detail().unwrap_or_default();
    assert!(
        said.contains("slot far's place at [3000, 900, 0] mm"),
        "{said}"
    );
    assert!(
        said.contains("from the shoulder at its nearest stand point"),
        "{said}"
    );
    assert_ne!(
        parent(&run.replay(), vessel()).0,
        Some(rack()),
        "the vessel stays in the hand"
    );
    run.stop();
}

/// #8375: a put at a place the form's own stand point does not reach walks to the stand point beside it: the body ends
/// there, the thing is in the place, and the place is within an arm (0.95 m) of the body's shoulder.
#[test]
fn i8375_a_put_walks_to_the_stand_point_that_reaches_its_place() {
    let (run, mut a, _) = serve("i8375b");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("a takes the vessel");
    let put = a.act("test:put_end", Some(rack()), BTreeMap::new());
    println!("#8375 put_end: {put:?} {:?}", a.detail());
    put.expect("the put is done");
    let r = run.replay();
    assert_eq!(
        parent(&r, vessel()),
        (Some(rack()), Some(3)),
        "in the rack's end slot"
    );
    let (body, rack_at) = (at(&r, w1()), at(&r, rack()));
    let beside = Vec3::new(rack_at.x + 1_500_000, rack_at.y, rack_at.z + 600_000);
    let gap = (i128::from(body.x - beside.x).pow(2) + i128::from(body.z - beside.z).pow(2)).isqrt();
    println!("#8375 body {body:?}, stand point by_end {beside:?}: {gap} µm apart");
    let own = Vec3::new(rack_at.x, rack_at.y, rack_at.z - 430_000);
    let off_own = (i128::from(body.x - own.x).pow(2) + i128::from(body.z - own.z).pow(2)).isqrt();
    assert!(
        gap < 500_000 && gap < off_own,
        "the body ended at the stand point beside the place ({gap} µm off), not at the form's own ({off_own} µm off)"
    );
    let place = Vec3::new(rack_at.x + 1_500_000, rack_at.y + 900_000, rack_at.z);
    let feet = Vec3::new(body.x, rack_at.y, body.z);
    let reach = sim::slots::hand_places::from_shoulder(feet, place, sim::slots::STANDARD_BUILD);
    assert!(
        reach <= 950_000,
        "the place is {reach} µm from the shoulder"
    );
    run.stop();
}
