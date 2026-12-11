//! E201 (#5423): a standing part is braced by its joints and what its kind says, for any number of standing parts.
//! The two-bay plan is E301's `mars:deck_row_2` (three 12 ft frames, the middle one shared, `brace_levels` 2); the
//! four-post stage is not a rack: a plan, a post and a rail (`fixtures/test_stage.json`, `test_post.json`,
//! `test_rail.json`), a post braced on two faces at a right angle. `cargo test -p sim plan_ -- --nocapture` prints each
//! step.

use std::collections::BTreeMap;

use replica::activity::{F_STATE, MEMBER};
use replica::effects::Change;
use replica::encode::Value;
use replica::ids::Id;
use replica::world_model::{Audience, End, show};

use super::shade_tests::{World, accepted, n, pose, refused, shade_with};

const STAGE: &str = include_str!("fixtures/test_stage.json");
const POST: &str = include_str!("fixtures/test_post.json");
const RAIL: &str = include_str!("fixtures/test_rail.json");
const HOLD: &str = "test:hold@12200000000000000000000000000000000000000000000000000000000000000003";

/// A world with plan `plan` in it, and the part in each filled place with its hold.
struct Build {
    w: World,
    plan: &'static str,
    at: BTreeMap<String, Id>,
    holds: BTreeMap<String, Id>,
}

impl Build {
    fn rows() -> Build {
        Build::of(
            World::of(shade_with(&[], "mars:deck_row_2")),
            "mars:deck_row_2",
        )
    }

    fn stage() -> Build {
        let s = shade_with(
            &[
                ("mars:test_stage", STAGE),
                ("mars:test_post", POST),
                ("mars:test_rail", RAIL),
            ],
            "mars:test_stage",
        );
        Build::of(World::of(s), "mars:test_stage")
    }

    fn of(w: World, plan: &'static str) -> Build {
        Build {
            w,
            plan,
            at: BTreeMap::new(),
            holds: BTreeMap::new(),
        }
    }

    /// The kind a place of the plan takes, by its name.
    fn kind(&self, place: &str) -> &'static str {
        match place.split('_').next() {
            Some("frame") => "mars:rack_upright_12ft",
            Some("beam") => "mars:deck_beam",
            Some("joist") => "mars:two_by_four",
            Some("sheet") => "mars:plywood_sheet",
            Some("stair") => "mars:stair_flight",
            Some("post") => "mars:test_post",
            Some("rail") => "mars:test_rail",
            _ => panic!("no kind for {place}"),
        }
    }

    fn number(&self, place: &str) -> u64 {
        self.w.s.slots[place]
    }

    /// The filled places the plan joins `place` with, and their parts.
    fn joined(&self, place: &str) -> Vec<Id> {
        let s = &self.w.s.structure;
        s.plan_joins(self.plan, self.number(place))
            .into_iter()
            .filter_map(|k| {
                let (name, _) = self.w.s.slots.iter().find(|(_, v)| **v == k)?;
                self.at.get(name).copied()
            })
            .collect()
    }

    /// A standing part raised into `place`, held by its crew.
    fn raise(&mut self, place: &str, crew: usize) -> Result<(), (String, String)> {
        let part = self.w.id();
        let act = self.w.stand(part, self.kind(place), place, crew)?;
        self.at.insert(place.to_owned(), part);
        self.holds.insert(place.to_owned(), act);
        Ok(())
    }

    /// A part put in `place`, joined to every filled place its plan lists with it.
    fn put(&mut self, place: &str) -> Result<(), (String, String)> {
        let part = self.w.id();
        let to = self.joined(place);
        self.w.put(part, self.kind(place), place, &to)?;
        self.at.insert(place.to_owned(), part);
        Ok(())
    }

    fn let_go(&mut self, place: &str) -> Result<(), (String, String)> {
        let act = self.holds[place];
        self.w.let_go(act)?;
        self.holds.remove(place);
        Ok(())
    }

    fn take(&mut self, place: &str) -> Result<(), (String, String)> {
        let part = self.at[place];
        let first = match self.holds.get(place) {
            Some(act) => vec![(*act, vec![Change::Remove { node: *act }])],
            None => Vec::new(),
        };
        self.w.take_out_and(part, first)?;
        self.at.remove(place);
        self.holds.remove(place);
        Ok(())
    }

    fn named(&self, place: &str) -> String {
        show(self.at[place])
    }
}

/// E201.2: on the two-bay plan the middle frame is braced by either bay alone, and by a low beam from one bay with a
/// high beam from the other; the last brace of an end frame nobody holds stays, naming that frame, and the middle frame
/// stays braced.
#[test]
fn plan_two_bays_the_shared_frame_is_braced_from_either_side_and_an_end_frame_by_its_own() {
    let bay = |k: u8, levels: &[&str]| -> Vec<String> {
        levels
            .iter()
            .flat_map(|l| ["l", "r"].map(|side| format!("beam_{k}_{l}_{side}")))
            .collect()
    };
    let frames = ["frame_1", "frame_2", "frame_3"];
    let with = |beams: Vec<String>| {
        let mut b = Build::rows();
        for f in frames {
            accepted(b.raise(f, 2), &format!("{f} raised and held"));
        }
        for p in &beams {
            accepted(b.put(p), &format!("{p} put"));
        }
        b
    };
    // Bay 1 alone, then bay 2 alone: the middle frame stands with nobody holding it.
    for k in [1, 2] {
        let mut b = with(bay(k, &["low", "high"]));
        accepted(
            b.let_go("frame_2"),
            &format!("bay {k} alone: frame_2 let go"),
        );
        assert!(b.w.braced().contains(&"frame_2".to_owned()));
    }
    // Levels are heights, not join points: a low beam from each bay meets the middle frame at two points, one height.
    let mut beams = bay(1, &["low"]);
    beams.extend(bay(2, &["low"]));
    let mut b = with(beams);
    refused(
        b.let_go("frame_2"),
        "support.none",
        "each brace needs 2 levels, it is joined at 1 on left and 1 on right",
        "bay 1 low, bay 2 low: frame_2 let go",
    );
    // A low beam from bay 1 and a high one from bay 2: the middle frame has both levels on each brace. Frame 1 has only
    // the low level and frame 3 only the high, so each stands only while held.
    let mut beams = bay(1, &["low"]);
    beams.extend(bay(2, &["high"]));
    let mut b = with(beams);
    accepted(b.let_go("frame_2"), "bay 1 low, bay 2 high: frame_2 let go");
    refused(
        b.let_go("frame_1"),
        "support.none",
        "each brace needs 2 levels, it is joined at 1 on left and 1 on right",
        "bay 1 low, bay 2 high: frame_1 let go",
    );
    refused(
        b.let_go("frame_3"),
        "support.none",
        "would stand held by nobody",
        "frame_3 let go",
    );
    assert_eq!(b.w.braced(), ["frame_2"]);
    // Both bays whole, every frame let go; the last high beam on frame 3's left taken while nobody holds frame 3 is
    // refused, naming frame 3 by its kind; held, it may go, and the middle frame stays braced by bay 1.
    let mut both = bay(1, &["low", "high"]);
    both.extend(bay(2, &["low", "high"]));
    let mut b = with(both);
    for f in frames {
        accepted(b.let_go(f), &format!("both bays: {f} let go"));
    }
    assert_eq!(b.w.braced(), ["frame_2", "frame_1", "frame_3"]);
    let f3 = format!("mars:rack_upright_12ft {}", b.named("frame_3"));
    refused(
        b.take("beam_2_high_l"),
        "support.none",
        &format!(
            "{f3} would stand held by nobody; each brace needs 2 levels, it is joined at 1 on left and 2 on right"
        ),
        "beam_2_high_l taken, frame 3 unheld",
    );
    assert_eq!(
        b.w.braced(),
        ["frame_2", "frame_1", "frame_3"],
        "a refusal changes nothing"
    );
    accepted(b.raise_again("frame_3", 2), "frame_3 held again");
    accepted(b.take("beam_2_high_l"), "beam_2_high_l taken, frame 3 held");
    assert_eq!(
        b.w.braced(),
        ["frame_2", "frame_1"],
        "the middle frame stays braced by bay 1"
    );
}

impl Build {
    /// A hold taken up again on the standing part in `place`.
    fn raise_again(&mut self, place: &str, crew: usize) -> Result<(), (String, String)> {
        let (part, act) = (self.at[place], self.w.id());
        let mut changes = vec![Change::Create {
            node: act,
            kind: n(HOLD),
            pose: pose(part, None),
            audience: Audience::Everyone,
            fields: BTreeMap::from([(F_STATE, Value::Uint(2))]),
        }];
        for _ in 0..crew {
            let (body, link) = (self.w.id(), self.w.id());
            changes.push(Change::Link {
                link,
                ty: n(MEMBER),
                ends: [body, act],
                owner: End::Second,
                audience: Audience::Everyone,
            });
        }
        self.w.write(part, changes)?;
        self.holds.insert(place.to_owned(), act);
        Ok(())
    }
}

/// E201.2: a four-post stage, not a rack. Two posts and a rail never stand unheld; with three rails the two posts they
/// brace on both faces stand; the fourth rail frees the last two.
#[test]
fn plan_four_post_stage_two_posts_and_a_rail_never_stand_the_fourth_rail_frees_the_last_two() {
    let mut b = Build::stage();
    let s = &b.w.s.structure;
    assert!(
        s.is_assembly("mars:test_stage") && s.stands("mars:test_post") && s.bears("mars:test_rail")
    );
    for p in ["post_1", "post_2"] {
        accepted(b.raise(p, 1), &format!("{p} raised and held"));
    }
    accepted(
        b.put("rail_12"),
        "rail_12 joins post_1 and post_2 on face a",
    );
    for p in ["post_1", "post_2"] {
        refused(
            b.let_go(p),
            "support.none",
            "would stand held by nobody; each brace needs 1 level, it is joined at 1 on a and 0 on b",
            &format!("two posts and a rail: {p} let go"),
        );
    }
    for p in ["post_3", "post_4"] {
        accepted(b.raise(p, 1), &format!("{p} raised and held"));
    }
    accepted(
        b.put("rail_23"),
        "rail_23 joins post_2 and post_3 on face b",
    );
    accepted(
        b.put("rail_34"),
        "rail_34 joins post_3 and post_4 on face a",
    );
    assert_eq!(b.w.braced(), ["post_2", "post_3"]);
    accepted(b.let_go("post_2"), "three rails: post_2 let go");
    accepted(b.let_go("post_3"), "three rails: post_3 let go");
    for p in ["post_1", "post_4"] {
        refused(
            b.let_go(p),
            "support.none",
            "joined at 1 on a and 0 on b",
            &format!("three rails: {p} let go"),
        );
    }
    accepted(b.put("rail_41"), "rail_41 closes the square");
    accepted(b.let_go("post_1"), "four rails: post_1 let go");
    accepted(b.let_go("post_4"), "four rails: post_4 let go");
    assert_eq!(b.w.braced(), ["post_1", "post_2", "post_3", "post_4"]);
}

/// E201.1: a join braces only when the part joined there is also joined to another standing part. Two rails held by
/// their crews, each joined to post 1 alone, one on each face, brace nothing; joined on to posts 2 and 4, they do.
#[test]
fn plan_a_rail_joined_to_one_post_only_braces_nothing() {
    let mut b = Build::stage();
    accepted(b.raise("post_1", 1), "post_1 raised and held");
    let mut rails = Vec::new();
    for r in ["rail_12", "rail_41"] {
        let part = b.w.id();
        accepted(
            b.w.stand(part, "mars:test_rail", r, 2).map(|_| ()),
            &format!("{r} held by its crew"),
        );
        rails.push(part);
    }
    let post_1 = b.at["post_1"];
    for rail in rails.clone() {
        accepted(b.join(rail, post_1), "a held rail joined to post_1");
    }
    refused(
        b.let_go("post_1"),
        "support.none",
        "it is joined at 0 on a and 0 on b",
        "rails joined to post_1 alone: post_1 let go",
    );
    assert!(b.w.braced().is_empty());
    accepted(b.raise("post_2", 1), "post_2 raised and held");
    accepted(b.raise("post_4", 1), "post_4 raised and held");
    let (post_2, post_4) = (b.at["post_2"], b.at["post_4"]);
    accepted(b.join(rails[0], post_2), "rail_12 joined on to post_2");
    accepted(b.join(rails[1], post_4), "rail_41 joined on to post_4");
    accepted(b.let_go("post_1"), "post_1 let go, braced on both faces");
}

impl Build {
    /// A joint between two parts already in the site, owned by `part`.
    fn join(&mut self, part: Id, to: Id) -> Result<(), (String, String)> {
        let link = self.w.id();
        let change = Change::Link {
            link,
            ty: n("mars:joint"),
            ends: [part, to],
            owner: End::First,
            audience: Audience::Everyone,
        };
        // Written by the part that owns it.
        self.w.write(part, vec![change])
    }
}

/// E201.3: on the two-bay plan, what each empty place waits on agrees with a real put there at three stages: the empty
/// plan, two frames held, and three frames held with bay 1's beams in. A put of the place's kind joined to every filled
/// place its plan lists is taken exactly when the place waits on nothing; otherwise it is refused `support.none`, and
/// the places named are empty places among its own joins.
#[test]
fn plan_two_bays_waits_agree_with_a_real_put_at_three_stages() {
    let stages: [(&str, &[&str], &[&str]); 3] = [
        ("empty", &[], &[]),
        ("frames 1 and 2 held", &["frame_1", "frame_2"], &[]),
        (
            "three frames, bay 1's beams",
            &["frame_1", "frame_2", "frame_3"],
            &[
                "beam_1_low_l",
                "beam_1_low_r",
                "beam_1_high_l",
                "beam_1_high_r",
            ],
        ),
    ];
    for (stage, frames, beams) in stages {
        let mut b = Build::rows();
        for f in frames {
            accepted(b.raise(f, 2), &format!("{stage}: {f}"));
        }
        for p in beams {
            accepted(b.put(p), &format!("{stage}: {p}"));
        }
        let waits = b.w.waits();
        println!("{stage}: {waits:?}");
        let empty: Vec<String> =
            b.w.s
                .slots
                .keys()
                .filter(|k| !b.at.contains_key(*k))
                .cloned()
                .collect();
        let mut stated: Vec<&String> = waits.keys().collect();
        stated.sort();
        assert_eq!(
            stated,
            empty.iter().collect::<Vec<_>>(),
            "{stage}: every empty place stated"
        );
        for place in &empty {
            let wait = &waits[place];
            let kind = b.kind(place);
            let part = b.w.id();
            let mut changes = vec![Change::Create {
                node: part,
                kind: n(&b.w.s.full[kind]),
                pose: pose(b.w.site(), Some(b.number(place))),
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            }];
            if b.w.s.structure.stands(kind) {
                // A frame put in is held by its crew, as a seating leaves it.
                let act = b.w.id();
                changes.push(Change::Create {
                    node: act,
                    kind: n(HOLD),
                    pose: pose(part, None),
                    audience: Audience::Everyone,
                    fields: BTreeMap::from([(F_STATE, Value::Uint(2))]),
                });
                for _ in 0..2 {
                    let (body, link) = (b.w.id(), b.w.id());
                    changes.push(Change::Link {
                        link,
                        ty: n(MEMBER),
                        ends: [body, act],
                        owner: End::Second,
                        audience: Audience::Everyone,
                    });
                }
            }
            for other in b.joined(place) {
                let link = b.w.id();
                changes.push(Change::Link {
                    link,
                    ty: n("mars:joint"),
                    ends: [part, other],
                    owner: End::First,
                    audience: Audience::Everyone,
                });
            }
            let verdict = b.w.judge(changes);
            let own: Vec<String> =
                b.w.s
                    .structure
                    .plan_joins(b.plan, b.number(place))
                    .into_iter()
                    .filter_map(|k| {
                        b.w.s
                            .slots
                            .iter()
                            .find(|(_, v)| **v == k)
                            .map(|(s, _)| s.clone())
                    })
                    .collect();
            match (&verdict, wait.is_empty()) {
                (Ok(()), true) => {}
                (Err((name, _)), false) => {
                    assert_eq!(name, "support.none", "{stage}, {place}");
                    assert!(
                        wait.iter().all(|w| empty.contains(w) && own.contains(w)),
                        "{stage}, {place}: waits on empty places it joins: {wait:?}"
                    );
                }
                _ => panic!("{stage}, {place}: waits {wait:?}, the rule {verdict:?}"),
            }
        }
    }
}

/// #5453 (task 1): on the two-bay plan, what keeps each filled place agrees with a real take-out at three stages: three
/// frames held with bay 1's beams, both bays with every frame let go, and bay 1's joists and sheets on.
#[test]
fn plan_two_bays_keeps_agree_with_a_real_take_out_at_three_stages() {
    let bay = |k: u8| -> Vec<String> {
        ["low", "high"]
            .iter()
            .flat_map(|l| ["l", "r"].map(|side| format!("beam_{k}_{l}_{side}")))
            .collect()
    };
    let list = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let mut b = Build::rows();
    for f in ["frame_1", "frame_2", "frame_3"] {
        accepted(b.raise(f, 2), &format!("{f} raised and held"));
    }
    for p in bay(1) {
        accepted(b.put(&p), &p);
    }
    let keeps = b.w.keeps_agree("three frames held, bay 1's beams");
    assert_eq!(keeps["frame_3"], list(&[]), "nothing joins frame 3 yet");
    assert_eq!(
        keeps["beam_1_low_l"],
        list(&[]),
        "held frames: a beam may go"
    );
    let mut beams = bay(1);
    beams.sort();
    assert_eq!(keeps["frame_1"], beams, "bay 1's beams hang on frame 1");
    for p in bay(2) {
        accepted(b.put(&p), &p);
    }
    for f in ["frame_1", "frame_2", "frame_3"] {
        accepted(b.let_go(f), &format!("{f} let go"));
    }
    let keeps = b.w.keeps_agree("both bays, every frame let go");
    // Frame 3 needs both its levels, and bay 2's other beams hang on it; frame 2 stays braced by bay 1.
    assert_eq!(
        keeps["beam_2_high_l"],
        list(&["beam_2_high_r", "beam_2_low_l", "beam_2_low_r", "frame_3"]),
    );
    let mut deck: Vec<String> = (1..=5).map(|j| format!("joist_1_{j}")).collect();
    deck.extend(["sheet_1_1".to_owned(), "sheet_1_2".to_owned()]);
    for p in &deck {
        accepted(b.put(p), p);
    }
    let keeps = b.w.keeps_agree("bay 1's joists and sheets on");
    assert_eq!(keeps["sheet_1_1"], list(&[]), "nothing on a sheet");
    assert!(
        keeps["beam_1_high_l"]
            .iter()
            .any(|p| p.starts_with("joist_1_")),
        "the joists rest on the high beam: {:?}",
        keeps["beam_1_high_l"]
    );
}
