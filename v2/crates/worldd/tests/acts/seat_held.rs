//! #7192: an act refused because the body is held reaches the Soul with the world's words for what holds it. A Soul
//! flops onto a sofa of two seats, then asks to sit on the same sofa: the sit takes the other free seat, whose walk
//! the flop's hold on the legs refuses `resource-held`, and the refusal's detail names that hold and what would work.
use super::*;

#[test]
fn i7192_a_sit_while_flopped_on_the_same_sofa_is_refused_with_what_holds_the_body() {
    let (run, mut a, _b) = serve("i7192");
    let flop = a.act("test:flop", Some(sofa()), BTreeMap::new());
    println!("#7192 flop: {flop:?}");
    flop.expect("flopped onto the sofa");
    let sit = a.act("test:sit", Some(sofa()), BTreeMap::new());
    let detail = a.detail();
    println!("#7192 sit: {sit:?} {detail:?}");
    run.stop();
    assert_eq!(sit, Err("resource-held".to_owned()));
    let d = detail.expect("the refusal says what holds the body");
    assert!(d.contains("held by"), "names the hold: {d}");
    assert!(d.contains("try "), "says what would work: {d}");
}
