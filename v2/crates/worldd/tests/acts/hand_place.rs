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
    assert!(said.contains("stand point stand"), "{said}");
    assert_ne!(
        parent(&run.replay(), vessel()).0,
        Some(rack()),
        "the vessel stays in the hand"
    );
    run.stop();
}
