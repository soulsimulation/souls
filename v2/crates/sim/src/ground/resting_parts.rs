//! Physical bounds survive until the scene knows where a part rests; empty plans do not become walls.
use replica::encode::Value;
use replica::rules::json::{self, Value as Json};

use super::scene::solids_for_entry;

fn entry(geometry: &str, grips: bool) -> Json {
    let points = if grips {
        r#", "points":{"a":{"role":"grip","at_mm":[0,50,-1000]},"b":{"role":"grip","at_mm":[0,50,1000]}}"#
    } else {
        ""
    };
    json::parse(&format!(
        r#"{{"format":"souls-entry/1","kind":"test:part","owner":"thing","geometry":{geometry}{points}}}"#
    ))
    .unwrap()
}

#[test]
fn a_thin_physical_part_keeps_its_box_before_its_height_is_known() {
    let e = entry(r#"{"bounds_mm":[51,102,2743],"under":"open"}"#, true);
    let solids = solids_for_entry(&e).unwrap().unwrap();
    assert_eq!(
        solids,
        Value::Array(vec![Value::Array(
            [0, 0, 25, 1371, 0, 0, 102]
                .into_iter()
                .map(Value::Uint)
                .collect()
        )])
    );
    // The old reader drops this box even when the part will be seated above a step.
    assert!(replica::kinds::defined::solids_of(&e).is_none());
}

#[test]
fn authored_gaps_and_explicit_empty_solids_are_preserved() {
    let e = entry(
        r#"{"bounds_mm":[1000,2400,2000],"solids_mm":[[-400,0,50,50,0,0,2400],[400,0,50,50,0,0,2400]]}"#,
        true,
    );
    assert_eq!(
        solids_for_entry(&e).unwrap(),
        replica::kinds::defined::solids_of(&e)
    );
    let empty = entry(r#"{"bounds_mm":[1000,2400,2000],"solids_mm":[]}"#, true);
    assert_eq!(
        solids_for_entry(&empty).unwrap(),
        Some(Value::Array(vec![]))
    );
}

#[test]
fn a_plan_with_bounds_and_no_physical_load_stays_empty() {
    let plan = entry(r#"{"bounds_mm":[1219,2438,2972],"under":"open"}"#, false);
    assert!(solids_for_entry(&plan).unwrap().is_none());
}

#[test]
fn malformed_authored_geometry_is_not_replaced_with_a_bounds_box() {
    let malformed = entry(
        r#"{"bounds_mm":[1000,1000,2000],"solids_mm":[[1,2]]}"#,
        true,
    );
    assert!(solids_for_entry(&malformed).is_err());
    let too_large = entry(r#"{"bounds_mm":[1000,1000,1000001]}"#, true);
    assert!(solids_for_entry(&too_large).is_err());
}
