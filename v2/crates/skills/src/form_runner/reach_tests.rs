//! #4086, #4118: no take at a distance. A bare `take` (a hand step naming no move, as 60 entries in `content/kinds`
//! write it) binds to an approach to its thing, then the hand step. A body within reach takes at once, with no walk;
//! one beyond reach walks first, and its hand's contact needs the thing within reach when the walk ends: a walk that
//! stops short, or an approach that finds no way, ends `out-of-reach` with nothing taken.

use std::collections::BTreeMap;

use replica::effects::{Change, Event, Refusal};
use replica::encode::Name;
use replica::host::{Answer, Ask, Host, Progress, Seen, WalkPlan};
use replica::ids::Id;
use replica::pose::{ControllerInput, Vec3, fixture};
use replica::rules::json::parse;
use replica::time::Micros;

use super::{Args, Limits, Next, Runner, Step, Woke, bind_with};

const ENTRY: &str = r#"{"format": "souls-entry/1", "kind": "test:jug", "owner": "thing",
  "forms": {"take": {"who": "anyone", "starts": "act", "steps": [{"step": "take"}],
    "effects": [{"change": "reparent", "what": "this", "into": "actor_hand", "event": "taken"}]}}}"#;

/// A world where the thing stands 5 m off on a ground (another node), and says whether the body is within reach.
struct World {
    reach: Option<bool>,
    /// The world finds no way to the thing.
    no_way: bool,
    next: u64,
}

impl Host for World {
    fn now(&self) -> Micros {
        0
    }
    fn body(&self) -> Id {
        fixture(1)
    }
    fn read(&self, n: Id) -> Option<Seen> {
        Some(Seen {
            id: n,
            kind: Name::new("test:jug").expect("a name"),
            parent: Some(fixture(3)),
            position: Vec3::new(5_000_000, 0, 0),
            fields: BTreeMap::new(),
        })
    }
    fn ask(&self, _: &Ask) -> Option<Answer> {
        None
    }
    fn within_reach(&self, _: Id) -> Option<bool> {
        self.reach
    }
    /// No way is answered as the world answers it (#7192): with the planner's words.
    fn plan_walk(&self, _: usize, _: Id, at: Vec3, _: i64) -> WalkPlan {
        match self.no_way {
            true => WalkPlan::NoWay("no place to stand within 600 mm of it; try ...".into()),
            false => WalkPlan::Legs(vec![(at, None)]),
        }
    }
    fn set_timer(&mut self, _: Micros, _: Name) -> Id {
        self.next += 1;
        fixture(100 + self.next)
    }
    fn clear_timer(&mut self, _: Id) {}
    fn draw(&mut self) -> u64 {
        0
    }
    fn control(&mut self, _: ControllerInput) {}
    fn cross(&mut self, _: Id, _: i64) {}
    fn emit(&mut self, _: Vec<Change>, _: Option<Event>) -> Result<(), Refusal> {
        Ok(())
    }
}

fn ended(next: &Next, how: &str) -> bool {
    matches!(next, Next::End(n) if n.as_str() == how)
}

#[test]
fn w10_a_bare_take_walks_to_its_thing_first_and_takes_only_within_reach() {
    let take = bind_with(&parse(ENTRY).expect("JSON"), "take", &Args::new()).expect("binds");
    assert!(
        matches!(
            &take[..],
            [Step::WalkTo { approach: true, at, on: None, .. }, Step::Hand] if *at == Vec3::ZERO
        ),
        "an approach to the thing's own place, then the hand step: {take:?}"
    );
    let world = |reach, no_way| World {
        reach: Some(reach),
        no_way,
        next: 0,
    };
    let run = || Runner::new(take.clone(), fixture(2), Limits::default());
    // Within reach: taken at once, with no walk.
    let (mut h, mut r) = (world(true, false), run());
    assert!(ended(&r.wake(&mut h, Woke::Start), "done"), "no walk");
    assert!(r.take_effect(), "taken");
    // Beyond reach: the body walks to the thing first, and takes it there.
    let (mut h, mut r) = (world(false, false), run());
    assert!(
        matches!(r.wake(&mut h, Woke::Start), Next::Walk(_)),
        "walks to the thing"
    );
    assert!(!r.take_effect(), "nothing taken before the walk ends");
    h.reach = Some(true);
    assert!(ended(&r.wake(&mut h, Woke::Walked(Progress::Done)), "done"));
    assert!(r.take_effect(), "taken once there");
    // The walk ended and the thing is still beyond reach (it stopped short, or the thing was moved): nothing taken.
    let (mut h, mut r) = (world(false, false), run());
    assert!(matches!(r.wake(&mut h, Woke::Start), Next::Walk(_)));
    assert!(ended(
        &r.wake(&mut h, Woke::Walked(Progress::Done)),
        "out-of-reach"
    ));
    assert!(!r.take_effect(), "nothing taken from afar");
    // The approach finds no way (the hand is tried from where the body stands, not ended `souls:no-way`): still
    // nothing taken from afar.
    let (mut h, mut r) = (world(false, true), run());
    assert!(ended(&r.wake(&mut h, Woke::Start), "out-of-reach"));
    assert_eq!(r.words(&Name::new("souls:no-way").expect("a name")), None);
    assert!(!r.take_effect(), "nothing taken from afar");
}

/// #5796: a move at a point of the thing binds an approach walk before it, unless the step is written
/// `"from": "here"`: then the move alone, made from where the body is (out of reach, the move refuses at its start).
/// Any other `from` is refused by name.
#[test]
fn a_move_written_from_here_binds_no_approach_walk() {
    let entry = |from: &str| {
        parse(&format!(
            r#"{{"format": "souls-entry/1", "kind": "test:stand", "owner": "thing",
              "points": {{"face": {{"role": "contact", "at_mm": [0, 920, 60]}}}},
              "forms": {{"post": {{"who": "anyone", "starts": "act",
                "steps": [{{"step": "move", "move": "point", "at": "face"{from}}}], "effects": []}}}}}}"#
        ))
        .expect("JSON")
    };
    let walks = bind_with(&entry(""), "post", &Args::new()).expect("bound");
    assert!(
        matches!(
            walks.as_slice(),
            [Step::WalkTo { approach: true, .. }, Step::Move { .. }]
        ),
        "an approach, then the move: {walks:?}"
    );
    let here = bind_with(&entry(r#", "from": "here""#), "post", &Args::new()).expect("bound");
    assert!(
        matches!(here.as_slice(), [Step::Move { at: Some(_), .. }]),
        "the move alone: {here:?}"
    );
    let bad = bind_with(&entry(r#", "from": "there""#), "post", &Args::new());
    assert_eq!(bad.map_err(|r| r.name), Err("step-malformed"));
}

/// #7914: a role's join is done from within the role's own `within_mm` when its places are near the thing in no slot
/// and the form walks and sits nowhere itself; a role with places of the thing's own, one that sits, or a form that
/// walks says where the body goes by its own steps.
#[test]
fn i7914_a_roles_join_reach_is_its_within_when_it_walks_nowhere() {
    use super::role_reach;
    let entry = |places: &str, steps: &str| {
        parse(&format!(
            r#"{{"format": "souls-entry/1", "kind": "test:ensemble", "owner": "thing",
              "roles": {{"member": {{"need": "optional", "places": {places}}}}},
              "forms": {{"join_member": {{"who": "anyone", "starts": "act", "needs": [], "steps": {steps},
                "effects": [{{"change": "link", "link": "member", "from": "actor"}}]}},
                "wave": {{"who": "anyone", "starts": "act", "needs": [], "steps": [], "effects": []}}}}}}"#
        ))
        .expect("parses")
    };
    let here = r#"{"in": "here", "within_mm": 12000}"#;
    assert_eq!(
        role_reach(&entry(here, "[]"), "join_member"),
        Some(12_000_000)
    );
    assert_eq!(
        role_reach(&entry(here, "[]"), "wave"),
        None,
        "links no role"
    );
    assert_eq!(
        role_reach(
            &entry(here, r#"[{"step": "walk_to", "point": "front"}]"#),
            "join_member"
        ),
        None,
        "walks by its own step"
    );
    let seated = r#"{"in": "here", "posture": "sit", "within_mm": 12000}"#;
    assert_eq!(
        role_reach(
            &entry(seated, r#"[{"step": "sit", "slot": "place_1"}]"#),
            "join_member"
        ),
        None
    );
    let own = r#"{"in": "this", "slots": ["at_the_front"]}"#;
    assert_eq!(role_reach(&entry(own, "[]"), "join_member"), None);
    let spots = r#"{"in": "here", "within_mm": 5000, "slots": {"a": {"at_mm": [0, 0, 0]}}}"#;
    assert_eq!(role_reach(&entry(spots, "[]"), "join_member"), None);
}

/// #7914 review: the walk of a role's join goes after a rise the binder put first (a form that reparents the actor
/// `here`), so a body seated elsewhere is stood up before it walks, never walked on legs its seat holds.
#[test]
fn i7914_a_roles_join_walk_goes_after_a_leading_rise() {
    use super::to_role_place;
    let entry = parse(
        r#"{"format": "souls-entry/1", "kind": "test:ensemble", "owner": "thing",
          "roles": {"member": {"need": "optional", "places": {"in": "here", "within_mm": 3000}}},
          "forms": {"join_member": {"who": "anyone", "starts": "act", "needs": [], "steps": [],
            "effects": [{"change": "link", "link": "member", "from": "actor"},
              {"change": "reparent", "what": "actor", "into": "here"}]}}}"#,
    )
    .expect("parses");
    let mut steps = bind_with(&entry, "join_member", &Args::new()).expect("binds");
    assert_eq!(
        steps,
        vec![Step::Rise],
        "the binder's rise for the reparent here"
    );
    to_role_place(&mut steps, None);
    assert!(
        matches!(
            steps.as_slice(),
            [Step::Rise, Step::WalkTo { approach: true, .. }]
        ),
        "{steps:?}"
    );
    let mut none = Vec::new();
    to_role_place(&mut none, None);
    assert!(matches!(none.as_slice(), [Step::WalkTo { .. }]), "{none:?}");
}
