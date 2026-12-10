//! #7373: a place's line of holds (`slots.<name>.holds_mm`) reaches the world's places as each hold's offset from the
//! slot's point, µm, foot to top, as `sim::slots::Slots::set_holds` takes them; a place with none has none.
//! Its grips (`grips_mm`, #7525) the same way.

use replica::pose::Vec3;
use replica::rules::json::parse;

fn slots(text: &str) -> Vec<import_eden::BodySlot> {
    let id = replica::ids::Id::new(replica::ids::Scope([1; 16]), 1).unwrap();
    let e = parse(text).unwrap();
    import_eden::body_slots_of(id, "t:steps", &Default::default(), &[("t:steps".into(), e)])
}

#[test]
fn a_places_holds_are_offsets_from_its_point() {
    let s = slots(
        r#"{"format": "souls-entry/1", "kind": "t:steps", "owner": "thing",
            "points": {"foot": {"role": "stand", "at_mm": [0, 0, 700]}},
            "geometry": {"bounds_mm": [600, 2000, 900]},
            "slots": {"top": {"admits": "body", "posture": "stand", "at_mm": [0, 1550, 0], "stand": "foot",
                              "holds_mm": [[0, 350, 290], [0, 750, 215], [0, 1150, 145]]}}}"#,
    );
    assert_eq!(s.len(), 1);
    assert_eq!(
        s[0].holds,
        [
            Vec3::new(0, -1_200_000, 290_000),
            Vec3::new(0, -800_000, 215_000),
            Vec3::new(0, -400_000, 145_000)
        ]
    );
    let none = slots(
        r#"{"format": "souls-entry/1", "kind": "t:steps", "owner": "thing",
            "points": {"foot": {"role": "stand", "at_mm": [0, 0, 700]}},
            "slots": {"top": {"admits": "body", "posture": "sit", "at_mm": [0, 450, 0], "stand": "foot"}}}"#,
    );
    assert!(none[0].holds.is_empty());
}

/// #7525: a line's grips (`grips_mm`) reach the world's places the same way, offsets from the slot's point; a place
/// with holds and no grips has none.
#[test]
fn a_lines_grips_are_offsets_from_its_point() {
    let s = slots(
        r#"{"format": "souls-entry/1", "kind": "t:steps", "owner": "thing",
            "points": {"foot": {"role": "stand", "at_mm": [0, 0, 700]}},
            "geometry": {"bounds_mm": [600, 2600, 900]},
            "slots": {"top": {"admits": "body", "posture": "stand", "at_mm": [0, 1550, 0], "stand": "foot",
                              "holds_mm": [[0, 350, 290], [0, 750, 215], [0, 1150, 145]],
                              "grips_mm": [[0, 2450, -250]]}}}"#,
    );
    assert_eq!(s[0].grips, [Vec3::new(0, 900_000, -250_000)]);
    assert_eq!(s[0].holds.len(), 3);
}
