use replica::ids::{Id, Scope};
use replica::rules::json;
use sim::activity::carry::{END_CLEAR, GRIP_REACH, Load, grips};

/// Both carriers follow the advertised stations together. Measure the actual
/// published hand endpoints, not their midpoint, in the held load's frame.
#[test]
fn both_advertised_frame_stations_reach_both_published_hands() {
    let entry = json::parse(include_str!(
        "../../../../content/kinds/construction/rack_upright.json"
    ))
    .unwrap();
    let load = Load::of(&entry).unwrap();
    let names = grips::grips_of(&entry).unwrap();
    let front = Id::new(Scope([1; 16]), 1).unwrap();
    let back = Id::new(Scope([1; 16]), 2).unwrap();
    let [back_at, front_at] = load.places();
    assert!(back_at <= -load.half_length - END_CLEAR);
    assert!(front_at >= load.half_length + END_CLEAR);
    let held = load.held().unwrap();
    let holds = grips::assign(&names, &load, held, front, back, &[]).unwrap();
    let mut failures = Vec::new();
    for (hold, station) in holds.iter().zip([front_at, back_at]) {
        for (hand, point) in hold.hands.iter().enumerate() {
            let at = held.1.rotate(*point).unwrap().plus(held.0).unwrap();
            let dx = i128::from(at.x - station);
            let dz = i128::from(at.z);
            if dx * dx + dz * dz > i128::from(GRIP_REACH).pow(2) {
                failures.push(format!(
                    "{} hand {hand}: station {} mm, contact ({}, {}) mm, distance squared {} mm² exceeds {} mm reach",
                    hold.grip,
                    station / 1000,
                    at.x / 1000,
                    at.z / 1000,
                    (dx * dx + dz * dz) / 1_000_000,
                    GRIP_REACH / 1000,
                ));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("; "));
}
