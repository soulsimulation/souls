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

#[test]
fn actual_twelve_foot_frame_reaches_both_advertised_stations() {
    let entry = entry_of("rack_upright_12ft");
    let load = Load::of(&entry).unwrap();
    let names = grips::grips_of(&entry).unwrap();
    for load in [load, load.reversed().unwrap()] {
        let held = load.held().unwrap();
        let front = Id::new(Scope([1; 16]), 1).unwrap();
        let back = Id::new(Scope([1; 16]), 2).unwrap();
        let holds = grips::assign(&names, &load, held, front, back, &[]).unwrap();
        let [b, f] = load.places();
        assert!(b <= -load.half_length - END_CLEAR);
        assert!(f >= load.half_length + END_CLEAR);
        for (hold, station) in holds.iter().zip([f, b]) {
            for point in hold.hands {
                let p = held.1.rotate(point).unwrap().plus(held.0).unwrap();
                let distance2 = i128::from(p.x - station).pow(2) + i128::from(p.z).pow(2);
                assert!(
                    distance2 <= i128::from(GRIP_REACH).pow(2),
                    "{}: {distance2}",
                    hold.grip
                );
                let y = match hold.grip.as_str() {
                    "grip_low" => 319_000,
                    "grip_high" => 3_339_000,
                    _ => panic!("unexpected grip"),
                };
                assert_eq!(point.y, y);
                assert_eq!(point.z, 0);
                assert_eq!(point.x.abs(), 100_000);
            }
        }
    }
}

fn point_mut<'a>(entry: &'a mut json::Value, name: &str) -> &'a mut Vec<(String, json::Value)> {
    let json::Value::Obj(top) = entry else {
        panic!("entry")
    };
    let (_, json::Value::Obj(points)) = top.iter_mut().find(|(k, _)| k == "points").unwrap() else {
        panic!("points")
    };
    let (_, json::Value::Obj(point)) = points.iter_mut().find(|(k, _)| k == name).unwrap() else {
        panic!("point")
    };
    point
}

fn entry_of(name: &str) -> json::Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../content/kinds/construction")
        .join(format!("{name}.json"));
    json::parse(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn with_pair(entry: &mut json::Value, name: &str, pair: &str) {
    point_mut(entry, name).push(("hand_offsets_mm".into(), json::parse(pair).unwrap()));
}

#[test]
fn proposed_lying_pairs_stay_on_authored_bars_and_reach_both_stations() {
    use replica::pose::Vec3;
    for (kind, ends) in [
        ("rack_upright", [("grip_low", 319), ("grip_high", 2307)]),
        (
            "rack_upright_12ft",
            [("grip_low", 319), ("grip_high", 3339)],
        ),
        ("rack_upright_6m", [("grip_foot", 300), ("grip_top", 5965)]),
    ] {
        let mut entry = entry_of(kind);
        for (name, y) in ends {
            // Proposed data only: production entries belong to the primary writer.
            let point = point_mut(&mut entry, name);
            point.iter_mut().find(|(k, _)| k == "at_mm").unwrap().1 =
                json::parse(&format!("[0,{y},0]")).unwrap();
            with_pair(&mut entry, name, "[[-100,0,0],[100,0,0]]");
        }
        let load = Load::of(&entry).unwrap();
        let names = grips::grips_of(&entry).unwrap();
        for load in [load, load.reversed().unwrap()] {
            let held = load.held().unwrap();
            let front = Id::new(Scope([1; 16]), 1).unwrap();
            let back = Id::new(Scope([1; 16]), 2).unwrap();
            let holds = grips::assign(&names, &load, held, front, back, &[]).unwrap();
            let [b, f] = load.places();
            assert!(b <= -load.half_length - END_CLEAR);
            assert!(f >= load.half_length + END_CLEAR);
            for (hold, station) in holds.iter().zip([f, b]) {
                let y = ends.iter().find(|(name, _)| *name == hold.grip).unwrap().1 * 1000;
                let expected = [Vec3::new(-100_000, y, 0), Vec3::new(100_000, y, 0)];
                assert!(
                    hold.hands.iter().all(|h| expected.contains(h)),
                    "{kind}: {:?}",
                    hold.hands
                );
                for point in hold.hands {
                    let on_bar = entry
                        .get("looks")
                        .unwrap()
                        .get("shape")
                        .unwrap()
                        .get("shapes")
                        .unwrap()
                        .arr()
                        .unwrap()
                        .iter()
                        .any(|shape| {
                            let coords = |key| {
                                shape
                                    .get(key)
                                    .unwrap()
                                    .arr()
                                    .unwrap()
                                    .iter()
                                    .map(|n| match n {
                                        json::Value::Int(n) => *n as i64,
                                        _ => panic!("mm"),
                                    })
                                    .collect::<Vec<_>>()
                            };
                            let at = coords("at");
                            let size = coords("size");
                            [point.x, point.y, point.z]
                                .iter()
                                .enumerate()
                                .all(|(i, p)| (p - at[i] * 1000).abs() * 2 <= size[i] * 1000)
                        });
                    assert!(on_bar, "{kind}: {point:?} is not on an authored bar");
                    let p = held.1.rotate(point).unwrap().plus(held.0).unwrap();
                    let distance2 = i128::from(p.x - station).pow(2) + i128::from(p.z).pow(2);
                    assert!(
                        distance2 <= i128::from(GRIP_REACH).pow(2),
                        "{kind}: {distance2}"
                    );
                }
            }
        }
    }
}

#[test]
fn malformed_present_hand_pairs_are_refused() {
    for pair in [
        "null",
        "[]",
        "[[1,0,0]]",
        "[[1,0],[0,0,0]]",
        "[[1,0,0],[-1,0,0],[0,0,0]]",
        "[[1,0,0],[0,0,0]]",
        "[[\"1\",0,0],[-1,0,0]]",
        "[[9223372036854776,0,0],[-9223372036854776,0,0]]",
    ] {
        let mut entry = entry_of("rack_upright");
        with_pair(&mut entry, "grip_low", pair);
        assert!(grips::grips_of(&entry).is_err(), "accepted {pair}");
    }
    let mut entry = entry_of("rack_upright");
    with_pair(&mut entry, "foot", "[[-100,0,0],[100,0,0]]");
    assert!(
        grips::grips_of(&entry).is_err(),
        "accepted pair on non-grip"
    );
}

#[test]
fn authored_lying_pair_does_not_change_standing_or_unmodified_contacts() {
    use replica::pose::{Quat, Vec3};
    let original = entry_of("rack_upright");
    let load = Load::of(&original).unwrap();
    let mut changed = original.clone();
    with_pair(&mut changed, "grip_low", "[[-100,0,0],[100,0,0]]");
    let front = Id::new(Scope([1; 16]), 1).unwrap();
    let back = Id::new(Scope([1; 16]), 2).unwrap();
    let original = grips::grips_of(&original).unwrap();
    let changed = grips::grips_of(&changed).unwrap();
    for turn in [Quat::IDENTITY, Quat::from_yaw_mdeg(180_000).unwrap()] {
        let held = (Vec3::ZERO, turn);
        assert_eq!(
            grips::assign(&original, &load, held, front, back, &[]).unwrap(),
            grips::assign(&changed, &load, held, front, back, &[]).unwrap(),
        );
    }
    let held = load.held().unwrap();
    let old = grips::assign(&original, &load, held, front, back, &[]).unwrap();
    let new = grips::assign(&changed, &load, held, front, back, &[]).unwrap();
    assert_eq!(old[0], new[0], "unmodified front grip");
    assert_eq!(
        old[1].hands,
        [Vec3::new(0, 219_000, 0), Vec3::new(0, 419_000, 0)]
    );
}
