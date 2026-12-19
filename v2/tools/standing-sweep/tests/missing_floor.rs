//! #8644: the standing sweep never counts a class with no surface of a place's floor as able to use it. Kept apart
//! from the fixture's tests and on the sweep's oldest public verdicts only, so it runs against main's sweep as well:
//! there it fails.
//!
//! `cargo test -p standing-sweep --test missing_floor` from `v2/`.

use standing_sweep::Verdict;

/// #8644: a class with no surface of a place's floor is never counted as able to use it. Main's sweep counted it as a
/// pass (`Verdict::takes` false only for `None`), so a place every class lacks a floor at was listed as one every class
/// takes, and a class without a floor at a place others are refused from was hidden among the ones let out.
#[test]
fn a_missing_floor_is_never_a_pass() {
    assert!(!Verdict::NoFloor.takes());
    assert!(!Verdict::None.takes());
    assert!(Verdict::Takes.takes());
}
