//! #7365 through `Acts::start`: a form the start found no body reaches (`worldd::no_reach`) is refused by its reason's
//! name before any walk; an unlisted form of the same thing still starts, and among candidates the unlisted one is
//! the one picked.
use super::*;
use worldd::acts::{Acts, Args, intent, library};
use worldd::no_reach::{NO_PLACE, NoReach};

/// The test kind with two forms: one walking to a point listed as reached by no body, one with no walk.
const ENTRY: &str = r#"{ "format": "souls-entry/1", "kind": "test:vessel", "owner": "thing",
  "points": { "far": { "at_mm": [0, 0, 900000] } },
  "forms": {
    "reach_far": { "who": "anyone", "starts": "act", "needs": [], "steps": [{ "step": "walk_to", "point": "far" }],
      "effects": [] },
    "touch": { "who": "anyone", "starts": "act", "needs": [], "steps": [], "effects": [] } } }"#;

fn acts_with(listed: &NoReach) -> Acts {
    let mut acts = Acts::new(
        Json::Obj(vec![(VESSEL.into(), parse(ENTRY).unwrap())]),
        library().expect("the moves"),
        header(ground()),
        Scope([0x63; 16]),
    );
    acts.no_reach(std::sync::Arc::new(listed.clone()));
    acts
}

#[test]
fn i7365_a_form_no_body_reaches_is_refused_by_its_reason_before_any_walk() {
    let r = world();
    let mut b = bodies().expect("the bodies");
    let mut listed = NoReach::default();
    listed.insert(r.tree(), vessel(), "reach_far", "far", NO_PLACE);
    let now = 1_000_000;
    b.begin(now);
    let ask = |n: u64, form: &str| {
        intent(
            id(9300 + n),
            now + 60_000_000,
            Actor::Soul(w1()),
            form.as_bytes(),
        )
    };
    let mut acts = acts_with(&listed);
    let refused = acts.start(
        r.tree(),
        Some(&mut b),
        w1(),
        &[(vessel(), "reach_far".to_owned())],
        &Args::default(),
        ask(1, "reach_far"),
        1,
        now,
    );
    match refused {
        Err(e) => {
            assert_eq!(e.name, "no-place-to-stand");
            assert!(e.detail.contains("reach_far walks to far"), "{}", e.detail);
        }
        other => panic!("refused before any walk: {other:?}"),
    }
    let mut acts = acts_with(&listed);
    let picked = acts.start(
        r.tree(),
        Some(&mut b),
        w1(),
        &[
            (vessel(), "reach_far".to_owned()),
            (vessel(), "touch".to_owned()),
        ],
        &Args::default(),
        ask(2, "touch"),
        1,
        now,
    );
    assert!(
        matches!(picked, Ok(sim::forms::Asked::Started(_))),
        "the unlisted candidate starts: {picked:?}"
    );
}
