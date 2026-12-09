//! #7192: an act refused because the body is held reaches the Soul with the world's words for what holds it. A Soul
//! flops onto a sofa of two seats, then asks to jump: a whole-body move whose claim on the legs the flop's hold
//! refuses `resource-held`, and the refusal's detail names that hold and what would work.
//!
//! #7265: a Soul seated in one place of a thing, asked to sit in another place of the same thing, moves over to it
//! from its seat (a passenger taking the helm of the boat it boarded): flopped into the sofa's second seat, the Soul's
//! `sit_first` takes the first, never walked to by legs the seat holds, and the Soul sits there.
use super::*;

#[test]
fn i7192_a_jump_while_flopped_on_the_sofa_is_refused_with_what_holds_the_body() {
    let (run, mut a, _b) = serve("i7192");
    let flop = a.act("test:flop", Some(sofa()), BTreeMap::new());
    println!("#7192 flop: {flop:?}");
    flop.expect("flopped onto the sofa");
    let jump = a.act("test:jump", Some(w1()), BTreeMap::new());
    let detail = a.detail();
    println!("#7192 jump: {jump:?} {detail:?}");
    run.stop();
    assert_eq!(jump, Err("resource-held".to_owned()));
    let d = detail.expect("the refusal says what holds the body");
    assert!(d.contains("held by"), "names the hold: {d}");
    assert!(d.contains("try "), "says what would work: {d}");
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
