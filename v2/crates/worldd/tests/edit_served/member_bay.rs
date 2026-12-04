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

/// Frozen Task 4 setupParts(single_bay, fixture-ground), source 79937521.
/// Translate its ROW=[4,8.5] into the test world's site; leave ordinary creator resting conversion to the server.
pub(super) fn canonical_preparation(place: &str, kind: &str) -> (super::Vec3, super::Quat) {
    const BYTES: &str = include_str!("member_bay_preparation_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(BYTES.as_bytes())),
        "d7ea20c5aa184c267a1b6364d7cdb2c0384513efd01a6723ad700049061411f6"
    );
    let all = super::json::parse(BYTES).unwrap();
    let op = all
        .arr()
        .unwrap()
        .iter()
        .find(|row| row.get("place").and_then(super::json::Value::str) == Some(place))
        .unwrap()
        .get("op")
        .unwrap();
    assert_eq!(op.get("kind").and_then(super::json::Value::str), Some(kind));
    let at = op.get("at").unwrap().arr().unwrap();
    let mm = |n: &super::json::Value| (n.to_json().parse::<f64>().unwrap() * 1000.0).round() as i64;
    let position = super::v3(
        (testworld::SITE_X + mm(&at[0]) - 4000) * 1000,
        mm(&at[1]) * 1000,
        (testworld::YARD_Z + mm(&at[2]) - 8500) * 1000,
    );
    let yaw = op
        .get("yaw")
        .map_or(0, |n| n.to_json().parse::<i64>().unwrap());
    (position, super::Quat::from_yaw_mdeg(yaw).unwrap())
}

#[test]
fn a0_v1_left_low_beam_with_canonical_preparation() {
    let mut c = super::member_steps::Case::exact_plan(
        "ms-v1-left",
        include_str!("member_bay_single_v1.json"),
        4,
    );
    c.join();
    c.filled_places(&["frame_2", "frame_1", "beam_1_low_l"], 90);
    c.replay();
}

/// #5734: retain the full plan, stock staging and four joins through the first right beam.
/// The preceding three placements include both held frames and the actual seated left beam;
/// this is deliberately not an isolated or mirrored one-beam fixture.
#[test]
fn a1_v1_right_low_beam_four_place_prefix_after_four_joins() {
    const PLAN: &str = include_str!("member_bay_single_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "9cceac3e9c9e7c8141741105f305374f6138f17b3d4804d20807e4707d54c62b",
        "Task 4's authoritative single_bay plan bytes"
    );
    let mut c = super::member_steps::Case::exact_plan("ms-v1-r", PLAN, 4);
    assert_eq!(c.places.len(), 13);
    c.join();
    c.filled_places(
        &["frame_2", "frame_1", "beam_1_low_l", "beam_1_low_r"],
        90,
    );
    c.replay();
}
