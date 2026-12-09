//! #7192: an act refused because the body is held reaches the Soul with the world's words for what holds it. A Soul
//! flops onto a sofa of two seats, then asks to jump: a whole-body move whose claim on the legs the flop's hold
//! refuses `resource-held`, and the refusal's detail names that hold and what would work.
//!
//! A sit on the sofa's other seat is no longer that case (#7265): a Soul seated in one place of a thing, asked to sit
//! in another place of the same thing in the posture it holds, moves over to it from its seat (a passenger taking the
//! helm of the boat it boarded), never walked to by legs the seat holds. A sit asked lying still walks, and is refused
//! (#7272).
//!
//! With the seat left out, the seat is the one the Soul already sits in, and since #7193 a form whose one posture step
//! seats the body in the slot it already holds is done where it is: that sit is answered, not refused.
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
fn i7192_a_jump_while_flopped_on_the_sofa_is_refused_with_what_holds_the_body() {
    let (run, mut a, _b) = serve("i7192");
    let flop = a.act("test:flop", Some(sofa()), seat_named("seat_1"));
    println!("#7192 flop: {flop:?}");
    flop.expect("flopped onto the sofa");
    let jump = a.act("test:jump", Some(w1()), BTreeMap::new());
    let detail = a.detail();
    println!("#7192 jump: {jump:?} {detail:?}");
    // #7193: a sit with its seat left out is the seat the Soul holds, done where it is.
    let here = a.act("test:sit", Some(sofa()), BTreeMap::new());
    println!("#7193 sit where it sits: {here:?}");
    run.stop();
    assert_eq!(jump, Err("resource-held".to_owned()));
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

#[test]
fn i7265_a_sit_in_the_other_seat_of_the_sofa_it_flopped_on_moves_it_over() {
    let (run, mut a, _b) = serve("i7265");
    let flop = a.act("test:flop", Some(sofa()), BTreeMap::new());
    println!("#7265 flop: {flop:?}");
    flop.expect("flopped onto the sofa");
    let flopped = parent(&run.replay(), w1());
    let sit = a.act("test:sit_first", Some(sofa()), BTreeMap::new());
    println!("#7265 sit: {sit:?} {:?}", a.detail());
    let sat = parent(&run.replay(), w1());
    run.stop();
    println!("#7265 in {flopped:?}, then in {sat:?}");
    sit.expect("moved over to the other seat, done");
    assert_eq!(flopped.0, Some(sofa()), "flopped into a seat of the sofa");
    assert_eq!(sat.0, Some(sofa()), "still on the sofa: it never stood up");
    assert_ne!(sat.1, flopped.1, "in its other seat");
}

/// #7265 changed this from `resource-held`: a sit naming the sofa's other seat, asked flopped (seated) on one, moves
/// the Soul over to it from its seat, never walked to by the legs the seat holds.
#[test]
fn i7265_a_sit_naming_the_other_seat_while_flopped_moves_over_to_it() {
    let (run, mut a, _b) = serve("i7265n");
    a.act("test:flop", Some(sofa()), seat_named("seat_1"))
        .expect("flopped onto the sofa");
    let flopped = parent(&run.replay(), w1());
    let sit = a.act("test:sit", Some(sofa()), seat_named("seat_2"));
    println!("#7265 sit on seat_2: {sit:?} {:?}", a.detail());
    let sat = parent(&run.replay(), w1());
    run.stop();
    sit.expect("moved over to the other seat, done");
    assert_eq!(flopped.0, Some(sofa()));
    assert_eq!(sat.0, Some(sofa()), "still on the sofa: it never stood up");
    assert_ne!(sat.1, flopped.1, "in its other seat");
}
