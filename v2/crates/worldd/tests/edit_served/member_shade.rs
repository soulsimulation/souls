//! #5734 A2: the carpentry shade uses the same runner.
#[test]
fn a2_shade_after_joins() {
    let mut c = super::member_steps::Case::build("ms-shade", "shade_site", None, 4);
    c.join();
    c.filled(90);
    c.replay();
}
