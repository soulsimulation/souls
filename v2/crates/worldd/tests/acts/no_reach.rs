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

/// The test kind's entry given a place and a form that walks to it and sits (#7681).
const SITTING: &str = r#"{ "format": "souls-entry/1", "kind": "test:vessel", "owner": "thing",
  "points": { "landing": { "at_mm": [0, 0, 900000] } },
  "slots": { "place": { "admits": "body", "posture": "sit", "most": 1, "at_mm": [0, 450, 0], "stand": "landing" } },
  "forms": {
    "board": { "who": "anyone", "starts": "act", "needs": [],
      "steps": [{ "step": "walk_to", "point": "landing" }, { "step": "sit", "slot": "place" }], "effects": [] } } }"#;

/// #7681: a thing no body class can take any place of (as the place-classes fact says) has its sitting forms listed
/// for every class: a medium body is refused by name too, as a standard one is, where a walk to an own point (judged
/// for a standard body) leaves it to its own walk. The listing follows the fact as the edit checker judges it again:
/// an edit that gives the place ground lifts the refusal (`Acts::places_again`), and one that takes it away adds it.
#[test]
fn i7681_a_listing_from_the_place_classes_is_for_every_class_and_follows_an_edit() {
    let r = world();
    let now = 1_000_000;
    let entry = parse(SITTING).unwrap();
    // Each ask by a medium body fresh from the fixture, so one ask's run never stands in another's way.
    let ask = |acts: &mut Acts, n: u64| {
        let (mut town, ground) = town();
        town.prepare_classes([
            replica::kinds::sizes::Size::Standard,
            replica::kinds::sizes::Size::Medium,
        ])
        .expect("the medium class's walk map");
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let build = replica::kinds::sizes::Build {
            size: replica::kinds::sizes::Size::Medium,
            ..replica::kinds::sizes::Build::STANDARD
        };
        let placed = town.surfaces[&ground]
            .place_built(w1(), frame, at1(), Quat::IDENTITY, build)
            .expect("a medium body placed");
        let mut b = Bodies::new(town, 50_000).expect("the bodies");
        b.add_body_built(humanoid(), placed, build)
            .expect("a medium body");
        b.begin(now);
        acts.start(
            r.tree(),
            Some(&mut b),
            w1(),
            &[(vessel(), "board".to_owned())],
            &Args::default(),
            intent(id(9400 + n), now + 60_000_000, Actor::Soul(w1()), b"board"),
            1,
            now,
        )
    };
    let mut acts = Acts::new(
        Json::Obj(vec![(VESSEL.into(), entry.clone())]),
        library().expect("the moves"),
        header(ground()),
        Scope([0x63; 16]),
    );
    // Listed for a standard body alone: the medium body is left to its own walk.
    let mut standard = NoReach::default();
    standard.insert(r.tree(), vessel(), "board", "landing", NO_PLACE);
    acts.no_reach(std::sync::Arc::new(standard));
    let own = ask(&mut acts, 1);
    assert!(
        !matches!(&own, Err(e) if e.name == NO_PLACE),
        "a standard-only listing is not the medium body's: {own:?}"
    );
    // From the place-classes fact: no class can take its place.
    let mut listed = NoReach::default();
    listed.thing_places(r.tree(), &entry, vessel(), true);
    assert!(listed.all_classes(vessel(), "board"));
    let mut acts = Acts::new(
        Json::Obj(vec![(VESSEL.into(), entry.clone())]),
        library().expect("the moves"),
        header(ground()),
        Scope([0x63; 16]),
    );
    acts.no_reach(std::sync::Arc::new(listed));
    match ask(&mut acts, 2) {
        Err(e) => {
            assert_eq!(e.name, NO_PLACE);
            assert!(e.detail.contains("a body of any class"), "{}", e.detail);
        }
        other => panic!("refused by name for a medium body: {other:?}"),
    }
    // An edit gives the place ground: the checker says so, and the refusal is lifted.
    acts.places_again(r.tree(), &[(vessel(), false)]);
    let lifted = ask(&mut acts, 3);
    assert!(
        !matches!(&lifted, Err(e) if e.name == NO_PLACE),
        "lifted: {lifted:?}"
    );
    // One takes it away again: the refusal is back.
    acts.places_again(r.tree(), &[(vessel(), true)]);
    assert!(matches!(ask(&mut acts, 4), Err(e) if e.name == NO_PLACE));
}
