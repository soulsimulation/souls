//! #5734 A1: the one-bay plan, four joins and no build commands.
#[test]
fn a1_one_bay_after_four_joins() {
    let mut c = super::member_steps::Case::build("ms-bay", "deck_bay", None, 4);
    c.join();
    c.filled(90);
    c.replay();
}
