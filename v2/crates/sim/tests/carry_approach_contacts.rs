use replica::ids::{Id, Scope};
use replica::rules::json;
use sim::activity::carry::{Load, grips};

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
    let point = point_mut(entry, name);
    point.retain(|(key, _)| key != "hand_offsets_mm");
    point.push(("hand_offsets_mm".into(), json::parse(pair).unwrap()));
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
    let mut original = entry_of("rack_upright");
    // Keep this omitted-field control independent of the current entry revision.
    for name in ["grip_low", "grip_high"] {
        point_mut(&mut original, name).retain(|(key, _)| key != "hand_offsets_mm");
    }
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

#[test]
fn actual_frame_pairs_leave_standing_contacts_unchanged() {
    use replica::pose::{Quat, Vec3};
    for (kind, ends) in [
        ("rack_upright", ["grip_low", "grip_high"]),
        ("rack_upright_12ft", ["grip_low", "grip_high"]),
        ("rack_upright_6m", ["grip_foot", "grip_top"]),
    ] {
        let entry = entry_of(kind);
        let mut before = entry.clone();
        for name in ends {
            point_mut(&mut before, name).retain(|(key, _)| key != "hand_offsets_mm");
        }
        if kind == "rack_upright_6m" {
            point_mut(&mut before, "grip_top")
                .iter_mut()
                .find(|(key, _)| key == "at_mm")
                .unwrap()
                .1 = json::parse("[0,5796,0]").unwrap();
        }
        let load = Load::of(&entry).unwrap();
        let old = grips::grips_of(&before).unwrap();
        let new = grips::grips_of(&entry).unwrap();
        let front = Id::new(Scope([1; 16]), 1).unwrap();
        let back = Id::new(Scope([1; 16]), 2).unwrap();
        for yaw in [0, 90_000, 180_000] {
            let held = (Vec3::ZERO, Quat::from_yaw_mdeg(yaw).unwrap());
            let old = grips::assign(&old, &load, held, front, back, &[]).unwrap();
            let new = grips::assign(&new, &load, held, front, back, &[]).unwrap();
            assert_eq!(
                old.iter().map(|h| h.hands).collect::<Vec<_>>(),
                new.iter().map(|h| h.hands).collect::<Vec<_>>(),
                "{kind}, yaw {yaw}"
            );
        }
    }
}
