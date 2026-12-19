//! Support to any depth (racks T3): a sheet on joists, on rails, on bents. The frame is the timber shade's (two bents,
//! a rail on each side); the joists, the sheet and their site are test kinds (`fixtures/`), a joist declaring its
//! joining link to the rail and the sheet to the joist, so the rule reads four tiers from the kinds alone. A mat on
//! the sheet is a fifth. `cargo test -p sim deck -- --nocapture` prints each step.

use std::collections::BTreeMap;

use replica::effects::Change;
use replica::ids::Id;
use replica::world_model::{Audience, show};

use super::shade_tests::{FLOOR, WALKER, World, accepted, n, pose, refused, shade_with};

const JOIST: &str = include_str!("fixtures/test_joist.json");
const SHEET: &str = include_str!("fixtures/test_sheet.json");
const SITE: &str = include_str!("fixtures/test_deck_site.json");
const FLIGHT: &str = include_str!("fixtures/test_flight.json");

/// The sheet's entry as another kind `kind`, resting on `most` parts of kind `on`.
fn like_the_sheet(kind: &str, on: &str, most: u64) -> String {
    SHEET
        .replace("mars:test_joist", "mars:UNDER")
        .replace("mars:test_sheet", kind)
        .replace("mars:UNDER", on)
        .replace("\"most\": 2,", &format!("\"most\": {most},"))
}

fn deck() -> World {
    let mat = like_the_sheet("mars:test_mat", "mars:test_sheet", 1);
    let ring_a = like_the_sheet("mars:test_ring_a", "mars:test_ring_b", 1);
    let ring_b = like_the_sheet("mars:test_ring_b", "mars:test_ring_a", 1);
    World::of(shade_with(
        &[
            ("mars:test_joist", JOIST),
            ("mars:test_sheet", SHEET),
            ("mars:test_deck_site", SITE),
            ("mars:test_flight", FLIGHT),
            ("mars:test_mat", &mat),
            ("mars:test_ring_a", &ring_a),
            ("mars:test_ring_b", &ring_b),
        ],
        "mars:test_deck_site",
    ))
}

#[test]
fn deck_kinds_read_as_tiers_from_what_each_names_and_a_ring_has_none() {
    let w = deck();
    let s = &w.s.structure;
    let tiers: Vec<(&str, Option<u16>)> = [
        "mars:timber_bent",
        "mars:timber_rail",
        "mars:test_joist",
        "mars:shade_cloth",
        "mars:test_sheet",
        "mars:test_mat",
        "mars:test_ring_a",
        "mars:test_ring_b",
        "mars:rack_upright",
        "mars:rack_beam",
    ]
    .into_iter()
    .map(|k| (k, s.tier(k)))
    .collect();
    println!("tiers {tiers:?}");
    assert_eq!(
        tiers.iter().map(|t| t.1).collect::<Vec<_>>(),
        [
            Some(0),
            Some(1),
            Some(2),
            Some(2),
            Some(3),
            Some(4),
            None,
            None,
            Some(0),
            Some(1)
        ]
    );
    assert!(s.is_assembly("mars:test_deck_site"));
    assert!(s.is_assembly("mars:shade_site") && s.is_assembly("mars:rack_bay"));
    // what each is held up by: only the kinds its own link names
    assert!(s.rests_on("mars:timber_rail", "mars:timber_bent"));
    assert!(s.rests_on("mars:test_joist", "mars:timber_rail"));
    assert!(s.rests_on("mars:test_sheet", "mars:test_joist"));
    assert!(!s.rests_on("mars:test_sheet", "mars:timber_rail"));
    assert!(!s.rests_on("mars:test_joist", "mars:test_sheet"));
    assert!(!s.rests_on("mars:test_joist", "mars:timber_bent"));
    // the readers worldd's seating asks: a joist and a sheet rest, a rail bears, a bent stands
    assert!(s.rests("mars:test_joist") && s.rests("mars:test_sheet") && s.rests("mars:test_mat"));
    assert!(s.bears("mars:timber_rail") && !s.bears("mars:test_joist"));
    assert!(s.stands("mars:timber_bent") && !s.stands("mars:test_joist"));
    assert!(s.is_part("mars:test_ring_a") && !s.rests("mars:test_ring_a"));
}

#[test]
fn deck_builds_sheet_on_joists_on_rails_and_nothing_leaves_from_under_what_rests_on_it() {
    let mut w = deck();
    let [a, b] = w.bents;
    let [rl, rr] = w.rails;
    let (jb, jf, sheet, mat) = (w.id(), w.id(), w.id(), w.id());
    let (sheet_name, mat_name) = (show(sheet), show(mat));
    // The frame, as the shade builds it.
    accepted(w.raise(0, "bent_a", 1), "1. bent a raised and held");
    accepted(w.raise(1, "bent_b", 1), "2. bent b raised and held");
    // #5374: what each empty slot waits on agrees with each put below: a rail now, a joist on both rails, the sheet on
    // both joists.
    let said = |w: &World, slot: &str| w.waits().get(slot).cloned();
    let names = |v: &[&str]| Some(v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
    assert_eq!(said(&w, "rail_l"), names(&[]));
    assert_eq!(said(&w, "joist_back"), names(&["rail_l", "rail_r"]));
    assert_eq!(said(&w, "sheet"), names(&["joist_back", "joist_front"]));
    refused(
        w.put(jb, "mars:test_joist", "joist_back", &[]),
        "support.none",
        "would rest on nothing",
        "3. a joist before any rail",
    );
    accepted(
        w.put(rl, "mars:timber_rail", "rail_l", &[a, b]),
        "4. the left rail",
    );
    assert_eq!(said(&w, "joist_back"), names(&["rail_r"]));
    refused(
        w.put(jb, "mars:test_joist", "joist_back", &[rl]),
        "support.none",
        "it needs 2 joined to parts that are held up",
        "5. a joist on one rail",
    );
    accepted(
        w.put(rr, "mars:timber_rail", "rail_r", &[a, b]),
        "6. the right rail",
    );
    accepted(w.release(0), "7. bent a let go");
    accepted(w.release(1), "8. bent b let go");
    // The deck.
    refused(
        w.put(sheet, "mars:test_sheet", "sheet", &[]),
        "support.none",
        "would rest on nothing",
        "9. the sheet before any joist",
    );
    refused(
        w.put(sheet, "mars:test_sheet", "sheet", &[rl, rr]),
        "support.none",
        "would rest on nothing",
        "10. the sheet joined to the rails, which its kind does not name",
    );
    accepted(
        w.put(jb, "mars:test_joist", "joist_back", &[rl, rr]),
        "11. the back joist across both rails",
    );
    assert_eq!(said(&w, "joist_front"), names(&[]));
    assert_eq!(said(&w, "sheet"), names(&["joist_front"]));
    refused(
        w.put(sheet, "mars:test_sheet", "sheet", &[jb]),
        "support.none",
        "it needs 2 joined to parts that are held up",
        "12. the sheet on one joist",
    );
    accepted(
        w.put(jf, "mars:test_joist", "joist_front", &[rl, rr]),
        "13. the front joist across both rails",
    );
    assert_eq!(said(&w, "sheet"), names(&[]));
    accepted(
        w.put(sheet, "mars:test_sheet", "sheet", &[jb, jf]),
        "14. the sheet on both joists",
    );
    accepted(
        w.put(mat, "mars:test_mat", "sheet", &[sheet]),
        "15. a mat on the sheet, a fifth tier",
    );
    // Nothing leaves from under what rests on it, however deep.
    refused(
        w.take_out(sheet),
        "support.none",
        &mat_name,
        "16. the sheet out from under the mat",
    );
    accepted(w.take_out(mat), "17. the mat off");
    refused(
        w.take_out(jb),
        "support.none",
        &sheet_name,
        "18. a joist out from under the sheet",
    );
    refused(
        w.take_out(rl),
        "support.none",
        "would rest on",
        "19. a rail out from under the joists",
    );
    // Taking the sheet off frees the joists, and the joists the rails.
    accepted(w.take_out(sheet), "20. the sheet off");
    accepted(w.take_out(jb), "21. the back joist out");
    accepted(w.take_out(jf), "22. the front joist out");
    refused(
        w.take_out(rl),
        "support.none",
        "held by nobody",
        "23. a rail out while nobody holds the bents",
    );
}

/// Racks T6 and T9: a part with someone on it stays. A body stands on a floor the seated sheet holds; another stands
/// on a joist itself (a standing place a part gives).
#[test]
fn deck_a_part_with_a_body_on_it_is_not_taken_out() {
    let mut w = deck();
    let [a, b] = w.bents;
    let [rl, rr] = w.rails;
    let (jb, jf, sheet) = (w.id(), w.id(), w.id());
    let (floor, walker, percher) = (w.id(), w.id(), w.id());
    accepted(w.raise(0, "bent_a", 1), "bent a");
    accepted(w.raise(1, "bent_b", 1), "bent b");
    accepted(w.put(rl, "mars:timber_rail", "rail_l", &[a, b]), "rail l");
    accepted(w.put(rr, "mars:timber_rail", "rail_r", &[a, b]), "rail r");
    accepted(
        w.put(jb, "mars:test_joist", "joist_back", &[rl, rr]),
        "back joist",
    );
    accepted(
        w.put(jf, "mars:test_joist", "joist_front", &[rl, rr]),
        "front joist",
    );
    accepted(
        w.put(sheet, "mars:test_sheet", "sheet", &[jb, jf]),
        "the sheet",
    );
    let make = |node: Id, kind: &str, on: Id| Change::Create {
        node,
        kind: n(kind),
        pose: pose(on, None),
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    accepted(
        w.write(sheet, vec![make(floor, FLOOR, sheet)]),
        "1. the sheet's own floor",
    );
    accepted(
        w.write(floor, vec![make(walker, WALKER, floor)]),
        "3. a body walks onto the sheet's floor",
    );
    refused(
        w.take_out(sheet),
        "part.stood-on",
        &show(walker),
        "4. the sheet out from under the body",
    );
    refused(
        w.take_out(jb),
        "support.none",
        &show(sheet),
        "5. a joist out from under the sheet the body stands on",
    );
    accepted(
        w.write(jf, vec![make(percher, WALKER, jf)]),
        "6. a body in a standing place on the front joist",
    );
    accepted(
        w.write(walker, vec![Change::Remove { node: walker }]),
        "7. the body on the sheet steps off",
    );
    accepted(
        w.take_out_and(sheet, vec![(floor, vec![Change::Remove { node: floor }])]),
        "8. the sheet off, nobody on it",
    );
    refused(
        w.take_out(jf),
        "part.stood-on",
        &show(percher),
        "9. the front joist out from under the body on it",
    );
    accepted(w.take_out(jb), "10. the back joist, nobody on it, out");
    accepted(
        w.write(percher, vec![Change::Remove { node: percher }]),
        "11. the body climbs down",
    );
    accepted(w.take_out(jf), "12. the front joist out");
}

/// #8774: who stands on a part is named only when everyone may see them, "someone" when not, with the next step either
/// way; and the same for a move of the sheet that no assembly guards ([`crate::slots::thing_stood_on`]), where a body
/// beside it or under it, on the ground, is nobody on it.
#[test]
fn deck_who_stands_on_a_part_is_named_only_when_everyone_may_see_them() {
    let mut w = deck();
    let [a, b] = w.bents;
    let [rl, rr] = w.rails;
    let (jb, jf, sheet, floor) = (w.id(), w.id(), w.id(), w.id());
    accepted(w.raise(0, "bent_a", 1), "bent a");
    accepted(w.raise(1, "bent_b", 1), "bent b");
    accepted(w.put(rl, "mars:timber_rail", "rail_l", &[a, b]), "rail l");
    accepted(w.put(rr, "mars:timber_rail", "rail_r", &[a, b]), "rail r");
    for (j, slot) in [(jb, "joist_back"), (jf, "joist_front")] {
        accepted(w.put(j, "mars:test_joist", slot, &[rl, rr]), slot);
    }
    accepted(
        w.put(sheet, "mars:test_sheet", "sheet", &[jb, jf]),
        "the sheet",
    );
    let make = |node: Id, kind: &str, on: Id, audience| Change::Create {
        node,
        kind: n(kind),
        pose: pose(on, None),
        audience,
        fields: BTreeMap::new(),
    };
    accepted(
        w.write(sheet, vec![make(floor, FLOOR, sheet, Audience::Everyone)]),
        "its floor",
    );
    let nobody = w.id();
    let hidden = Audience::Of(nobody);
    let next = "; next: ask again once nothing is on it";
    let (seen, unseen) = (w.id(), w.id());
    for (body, audience, says) in [
        (seen, Audience::Everyone, show(seen)),
        (unseen, hidden, "someone".to_owned()),
    ] {
        accepted(
            w.write(floor, vec![make(body, WALKER, floor, audience)]),
            "a body onto the sheet",
        );
        refused(
            w.take_out(sheet),
            "part.stood-on",
            &format!("{says} is on {}{next}", show(sheet)),
            "the sheet out from under it",
        );
        if audience != Audience::Everyone {
            let Err((_, detail)) = w.take_out(sheet) else {
                panic!("taken")
            };
            assert!(!detail.contains(&show(body)), "never named: {detail}");
        }
        assert_eq!(
            w.stood_on(sheet, &[(body, floor)]),
            Some((
                "thing-stood-on".to_owned(),
                format!(
                    "{says} stands on {}; next: ask again once nobody stands on it",
                    show(sheet)
                )
            ))
        );
        // Beside it or under it: on the ground it stands over.
        assert_eq!(w.stood_on(sheet, &[(body, w.site())]), None);
        accepted(
            w.write(body, vec![Change::Remove { node: body }]),
            "it steps off",
        );
    }
}

#[test]
fn deck_parts_of_kinds_that_name_each_other_are_held_up_by_nothing() {
    let mut w = deck();
    let [a, b] = w.bents;
    let [rl, rr] = w.rails;
    accepted(w.raise(0, "bent_a", 1), "bent a");
    accepted(w.raise(1, "bent_b", 1), "bent b");
    accepted(w.put(rl, "mars:timber_rail", "rail_l", &[a, b]), "rail l");
    accepted(w.put(rr, "mars:timber_rail", "rail_r", &[a, b]), "rail r");
    let (ra, rb) = (w.id(), w.id());
    refused(
        w.put(ra, "mars:test_ring_a", "sheet", &[]),
        "support.none",
        "would rest on nothing",
        "a ring part alone",
    );
    // Both in one change, joined to each other: each rests on the other, and neither on anything that stands.
    let both = w.put_both(
        (ra, "mars:test_ring_a", "joist_back"),
        (rb, "mars:test_ring_b", "joist_front"),
    );
    refused(
        both,
        "support.none",
        "0 held up",
        "two ring parts joined to each other",
    );
}

/// #5453 (task 1): on the deck (a sheet on joists, on rails, on bents), what keeps each filled place agrees with a real
/// take-out at three stages: the bents held with the rails in, the bents let go with the joists in, and the sheet on.
#[test]
fn deck_keeps_agree_with_a_real_take_out_at_three_stages() {
    let mut w = deck();
    let [a, b] = w.bents;
    let [rl, rr] = w.rails;
    let (jb, jf, sheet) = (w.id(), w.id(), w.id());
    let list = |v: &[&str]| v.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    accepted(w.raise(0, "bent_a", 1), "bent a");
    accepted(w.raise(1, "bent_b", 1), "bent b");
    accepted(w.put(rl, "mars:timber_rail", "rail_l", &[a, b]), "rail l");
    accepted(w.put(rr, "mars:timber_rail", "rail_r", &[a, b]), "rail r");
    let keeps = w.keeps_agree("bents held, both rails");
    assert_eq!(keeps["rail_l"], list(&[]), "held bents: a rail may go");
    assert_eq!(keeps["bent_a"], list(&["rail_l", "rail_r"]));
    accepted(w.release(0), "bent a let go");
    accepted(w.release(1), "bent b let go");
    accepted(
        w.put(jb, "mars:test_joist", "joist_back", &[rl, rr]),
        "back joist",
    );
    accepted(
        w.put(jf, "mars:test_joist", "joist_front", &[rl, rr]),
        "front joist",
    );
    let keeps = w.keeps_agree("bents let go, both joists");
    assert_eq!(keeps["joist_back"], list(&[]), "nothing on a joist");
    assert_eq!(
        keeps["rail_l"],
        list(&["bent_a", "bent_b", "joist_back", "joist_front", "rail_r"])
    );
    accepted(
        w.put(sheet, "mars:test_sheet", "sheet", &[jb, jf]),
        "the sheet",
    );
    let keeps = w.keeps_agree("the sheet on");
    assert_eq!(keeps["sheet"], list(&[]), "the sheet leaves first");
    assert_eq!(keeps["joist_back"], list(&["sheet"]));
}

#[test]
fn each_pair_uses_its_own_declared_joint_in_a_mixed_catalogue() {
    let sheet = like_the_sheet("atelier:sheet", "mars:timber_rail", 2)
        .replace("sheet_edge", "cloth_edge")
        .replace("sheet_seat", "cloth_seat");
    let mut w = World::of(shade_with(&[("atelier:sheet", &sheet)], "mars:shade_site"));
    let s = &w.s.structure;
    let rail = "mars:timber_rail";
    let bent = "mars:timber_bent";
    for (a, b, ty) in [
        (rail, bent, "mars:joint"),
        ("atelier:sheet", rail, "atelier:joint"),
    ] {
        assert!(s.mates(a, b).is_ok());
        assert_eq!(s.joint_type(a, b), Some(ty));
        assert_eq!(s.joint_type(b, a), Some(ty));
        assert!(s.declares(&w.s.full[a], &w.s.full[b], ty));
    }
    assert_eq!(s.joint_type("atelier:sheet", bent), None);
    assert!(!s.declares(rail, bent, "atelier:joint"));
    assert!(!s.declares("atelier:sheet", rail, "mars:joint"));

    let create = |node, kind, parent, slot| Change::Create {
        node,
        kind,
        pose: pose(parent, slot),
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let unrelated = |link, ends| Change::Link {
        link,
        ty: n("atelier:joint"),
        ends,
        owner: replica::world_model::End::First,
        audience: Audience::Everyone,
    };
    // The shade fixture mints the root first. A link on loose parts is ordinary data.
    let root = replica::ids::Minter::new(w.site().scope()).mint().unwrap();
    let (x, y, link) = (w.id(), w.id(), w.id());
    let loose = vec![
        create(x, n(&w.s.full[rail]), root, None),
        create(y, n(&w.s.full[bent]), root, None),
        unrelated(link, [x, y]),
    ];
    accepted(w.write(root, loose), "unrelated link on loose parts");

    accepted(w.raise(0, "bent_a", 1), "left bent");
    accepted(w.raise(1, "bent_b", 1), "right bent");
    let [a, b] = w.bents;
    let left = w.rails[0];
    let slot = Some(w.s.slots["rail_l"]);
    let unsupported = vec![
        create(left, n(&w.s.full[rail]), w.site(), slot),
        unrelated(w.id(), [left, a]),
        unrelated(w.id(), [left, b]),
    ];
    refused(
        w.write(w.site(), unsupported),
        "support.none",
        "would hang by nothing",
        "another pair's type cannot support the rail",
    );
    accepted(w.put(left, rail, "rail_l", &[a, b]), "original rail");
}
