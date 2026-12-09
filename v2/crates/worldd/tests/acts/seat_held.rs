//! #7192: an act refused because the body is held reaches the Soul with the world's words for what holds it. A Soul
//! flops onto one seat of a sofa of two, then asks to sit on the sofa's other seat: the sit's walk to that seat is
//! refused `resource-held` by the flop's hold on the legs, and the refusal's detail names that hold and what would work.
//!
//! The sit names the other seat (#7267). Left out, the seat is the one the Soul already sits in, and since #7193 a
//! form whose one posture step seats the body in the slot it already holds is done where it is (a sleep asked by a
//! Soul lying in its bed): that sit is answered, not refused, and this file checks that too.
use super::*;

/// The sofa's seat `name` as the form's `seat` argument.
fn seat_named(name: &str) -> BTreeMap<u64, Value> {
    BTreeMap::from([(
        1,
        Value::Array(vec![Value::Array(vec![
            Value::Bytes(b"seat".to_vec()),
            Value::Bytes(name.as_bytes().to_vec()),
        ])]),
    )])
}

#[test]
fn i7192_a_sit_while_flopped_on_the_same_sofa_is_refused_with_what_holds_the_body() {
    let (run, mut a, _b) = serve("i7192");
    let flop = a.act("test:flop", Some(sofa()), seat_named("seat_1"));
    println!("#7192 flop: {flop:?}");
    flop.expect("flopped onto the sofa");
    let sit = a.act("test:sit", Some(sofa()), seat_named("seat_2"));
    let detail = a.detail();
    println!("#7192 sit: {sit:?} {detail:?}");
    // #7193: the same sit with its seat left out is the seat the Soul holds, done where it is.
    let here = a.act("test:sit", Some(sofa()), BTreeMap::new());
    println!("#7193 sit where it sits: {here:?}");
    run.stop();
    assert_eq!(sit, Err("resource-held".to_owned()));
    let d = detail.expect("the refusal says what holds the body");
    assert!(d.contains("held by"), "names the hold: {d}");
    assert!(d.contains("try "), "says what would work: {d}");
    assert!(
        here.is_ok(),
        "a sit into the seat it holds is done where it is: {here:?}"
    );
}

/// #7272: a Soul lying along a sofa's seat that asks to sit with its seat left out is not answered done while it
/// still lies there. The seat it holds is not the sit's (its posture differs), so the sit goes to the sofa's other
/// seat, whose walk the lying body's hold refuses `resource-held` with what holds it; the Soul lies on.
#[test]
fn i7272_a_sit_asked_lying_on_the_sofa_is_not_answered_done_lying() {
    let (run, mut a, _b) = serve("i7272");
    let lie = a.act("test:stretch_out", Some(sofa()), seat_named("seat_1"));
    println!("#7272 stretch out: {lie:?}");
    lie.expect("lay along the sofa");
    let sit = a.act("test:sit", Some(sofa()), BTreeMap::new());
    let detail = a.detail();
    println!("#7272 sit: {sit:?} {detail:?}");
    run.stop();
    assert_eq!(
        sit,
        Err("resource-held".to_owned()),
        "never done while it still lies there"
    );
    let d = detail.expect("the refusal says what holds the body");
    assert!(
        d.contains("held by") && d.contains("try "),
        "names the hold and what would work: {d}"
    );
}

/// #7274: the world states a seated body's posture to the rules (`fields.posture`, its stance), so a sit that names
/// the very seat the Soul lies along is refused by the seat's need, `slot_taken`: the seat is not the sit's own, as
/// the rules' mirrors say too, and nothing is answered done while the Soul still lies there.
#[test]
fn i7274_a_sit_naming_the_seat_it_lies_along_is_refused_slot_taken() {
    let (run, mut a, _b) = serve("i7274");
    let lie = a.act("test:stretch_out", Some(sofa()), seat_named("seat_1"));
    println!("#7274 stretch out: {lie:?}");
    lie.expect("lay along the sofa");
    let sit = a.act("test:sit", Some(sofa()), seat_named("seat_1"));
    let detail = a.detail();
    println!("#7274 sit on seat_1: {sit:?} {detail:?}");
    run.stop();
    assert_eq!(sit, Err("slot_taken".to_owned()));
}
