//! #5734 A1: the one-bay plan, four joins and no build commands.
#[test]
fn a1_one_bay_after_four_joins() {
    let mut c = super::member_steps::Case::build("ms-bay", "deck_bay", None, 4);
    c.join();
    c.filled(90);
    c.replay();
}

/// #5879 V1 A1: Task 4's exact single_bay entry, including its authored order.
#[test]
fn a1_v1_single_bay_thirteen_places_after_four_joins() {
    const PLAN: &str = include_str!("member_bay_single_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "9cceac3e9c9e7c8141741105f305374f6138f17b3d4804d20807e4707d54c62b",
        "Task 4's authoritative single_bay plan bytes"
    );
    let mut c = super::member_steps::Case::exact_plan("ms-v1-13", PLAN, 4);
    assert_eq!(c.places.len(), 13);
    assert!(c.places.iter().all(|p| p.kind != "mars:stair_flight"));
    c.join();
    c.filled(90);
    c.replay();
}

#[path = "member_bay_stock.rs"]
pub(super) mod v1_stock;
