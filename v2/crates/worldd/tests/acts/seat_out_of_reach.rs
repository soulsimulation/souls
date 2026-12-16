//! #8530 (Eden's second every-act sweep, 15 Dec): a Soul seated on one of a campfire's logs asked to light it was
//! refused `out-of-reach` from its seat ("1721 mm to logs ..., reach 600 mm"), with no place to stand named. The form
//! walks to the fire's `stand` and presses its logs, but a body seated in a place of the thing itself made its moves
//! from the seat, its walks dropped. Here the sofa's `switch` walks to `by_lamp` and presses its `lamp`, 3 m from the
//! first seat: asked from that seat, the body rises, walks there as the form says, and the press is done.
use super::*;

#[test]
fn i8530_a_move_its_seat_does_not_reach_rises_and_walks_as_the_form_says() {
    let (run, mut a, _) = serve("i8530");
    a.act("test:sit_first", Some(sofa()), BTreeMap::new())
        .expect("seated on the sofa's first seat");
    assert_eq!(parent(&run.replay(), w1()).0, Some(sofa()), "in the sofa");
    let switched = a.act("test:switch", Some(sofa()), BTreeMap::new());
    let words = a.detail().unwrap_or_default();
    let r = run.replay();
    let end = at(&r, w1());
    println!("#8530 switch from the seat: {switched:?} {words}; body {end:?}");
    switched.unwrap_or_else(|e| panic!("the switch from the seat: {e}: {words}"));
    assert_ne!(parent(&r, w1()).0, Some(sofa()), "risen from the seat");
    let lamp = Vec3::new(sofa_at().x + 2_600_000, 0, sofa_at().z + 100_000);
    let gap = (i128::from(end.x - lamp.x).pow(2) + i128::from(end.z - lamp.z).pow(2)).isqrt();
    assert!(gap < 1_200_000, "beside the lamp: {gap} µm");
    run.stop();
}
