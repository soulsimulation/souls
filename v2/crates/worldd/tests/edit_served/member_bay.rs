//! #5734 A1: the supported one-bay recipe, four joins and no build commands.
//! Superseded authored-positive recipes remain unpassed in their exact Git sources and
//! https://github.com/soulsimulation/souls/pull/5977; the current contract is issue #5734.
//! The deferred fourteen-place stair case remains at 88be572dda0375554ef6128ed5adc3d6010cdd47.
/// Separate authored high-first discriminator. The low-first five-place RED at
/// a7cea2a92cc188c85678ed9463ab367904eb3ca2 and every earlier control remain unchanged.
#[test]
fn a1_v1_high_left_third_with_high_first_plan_after_four_joins() {
    const PLAN: &str = include_str!("member_bay_single_high_first_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_high_left_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f",
        "Task 4's exact authored high-first bytes"
    );
    let mut c = super::member_steps::Case::exact_plan_with_preparation(
        "ms-v1-high-first",
        PLAN,
        PREPARATION,
        4,
    );
    assert_eq!(c.places.len(), 13);
    assert_eq!(c.parts.len(), 13);
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_prefix(&c, 90);
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// Full thirteen-place execution of the exact recipe whose final-sheet reduction passed.
/// Every part starts loose; the historical high-first 12/13 RED remains at
/// f8074bb0e45cc886e592204d32783bbdcbbafbf3.
#[test]
fn a1_v1_thirteen_places_with_near_final_sheet_after_four_joins() {
    const PLAN: &str = include_str!("member_bay_single_high_first_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_last_sheet_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f",
        "Task 4's exact authored high-first bytes"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "2976fdc72b4671fbe7da0a79ea75bc10af0a6ed1602027ca95ed7f66c5f4ce4f",
        "the exact preparation used by the passing final-sheet reduction"
    );
    let mut c = super::member_steps::Case::exact_plan_with_preparation(
        "ms-v1-near-13",
        PLAN,
        PREPARATION,
        4,
    );
    assert_eq!(c.places.len(), 13);
    assert_eq!(c.parts.len(), 13);
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit(&c, 90, true);
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// Admit the named site's extended south outline before any participant sends an act.
/// Reuse the film fixture's creator edit; all other boundaries and positions stay authored.
fn prepare_south_ground(c: &super::member_steps::Case) {
    use super::*;
    assert!(c.hands.iter().all(|hand| hand.sequence == 0));
    let (copy, _) = served_copy(&c.w);
    // The film's flat terrain covers its south stations. This testworld instead cuts
    // open ground around authored areas: explicitly extend its named site's south
    // boundary before participants exist, leaving its other three boundaries alone.
    let site = copy
        .tree()
        .children(copy.tree().handle(c.w.ground).unwrap())
        .unwrap()
        .iter()
        .filter_map(|h| copy.tree().node(*h))
        .find(|node| {
            node.fields().get(&import_eden::F_ORIGIN) == Some(&Value::Bytes(b"site".to_vec()))
        })
        .expect("testworld's named build site");
    let site_id = site.id();
    let site_pose = site.place();
    assert_eq!(site.parent(), Some(c.w.ground));
    assert_eq!(site_pose.unwrap().position, Vec3::ZERO);
    assert_eq!(site_pose.unwrap().orientation, Quat::IDENTITY);
    let half = testworld::SITE_SIDE / 2;
    let outline = |south| {
        Value::Array(
            [
                [testworld::SITE_X - half, south],
                [testworld::SITE_X + half, south],
                [testworld::SITE_X + half, testworld::YARD_Z + half],
                [testworld::SITE_X - half, testworld::YARD_Z + half],
            ]
            .map(|p| Value::Array(p.into_iter().map(int).collect()))
            .to_vec(),
        )
    };
    assert_eq!(
        site.fields().get(&import_eden::F_OUTLINE),
        Some(&outline(testworld::YARD_Z - half))
    );
    let prepared = outline(testworld::YARD_Z - 12_000);
    let (_, actor) = creator(0xe4);
    let mut maker = connect_socket(&c.w.dir.parent().unwrap().join("s"));
    maker
        .set_read_timeout(Some(Duration::from_secs(30)))
        .unwrap();
    let mut basis = copy.version();
    let mut accepted = false;
    for sequence in 21..=40 {
        let bytes = edit_batch_intent(
            &c.w,
            actor,
            sequence,
            basis,
            vec![Op::Set {
                node: Ref::Node(site_id),
                field: import_eden::F_OUTLINE,
                to: prepared.clone(),
            }],
        );
        maker
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        maker.write_all(&bytes).unwrap();
        let got = socket_answer(&mut maker);
        basis = got.version;
        if got.reason == "edit.stale" {
            continue;
        }
        assert_eq!(
            got.kind, 1,
            "prepared south ground must be admitted: {got:?}"
        );
        accepted = true;
        break;
    }
    assert!(accepted, "prepared south ground exhausted stale retries");
    let (prepared_copy, _) = served_copy(&c.w);
    let prepared_site = prepared_copy
        .tree()
        .node(prepared_copy.tree().handle(site_id).unwrap())
        .unwrap();
    assert_eq!(prepared_site.place(), site_pose);
    assert_eq!(
        prepared_site.fields().get(&import_eden::F_OUTLINE),
        Some(&prepared)
    );
}

/// The failed film's south-side approach, expressed through ordinary prejoin Walks.
/// Its historical Turn stall remains evidence; exact follower arrival may prevent Turn.
#[test]
fn a1_v1_west_frames_progress_after_south_setup_walks_and_four_joins() {
    use super::*;
    use replica::effects::Cause;
    let mut c = super::member_steps::Case::exact_plan_with_preparation(
        "ms-v1-west-south",
        include_str!("member_bay_single_high_first_v1.json"),
        include_str!("member_bay_preparation_west_staging_v1.json"),
        4,
    );
    assert_eq!(c.places.len(), 13);
    assert_eq!(c.parts.len(), 13);
    let (copy, _) = served_copy(&c.w);
    let plan_pose = sim::ground::scene::xform_to(
        copy.tree(),
        copy.tree().handle(c.site).unwrap(),
        copy.tree().handle(c.w.ground).unwrap(),
    )
    .unwrap();
    prepare_south_ground(&c);
    // A participant has no body before its first act. As in the other prejoin
    // fixtures, that one ordinary Walk births it and approaches an authored station.
    // These are the retained film's four stations relative to its plan: the successful
    // native birth stations shifted 3.5 m south. Observe actual admission below.
    for (hand, station) in c.hands.iter_mut().zip([
        v3(-3_000_000, 0, -8_500_000),
        v3(-3_500_000, 0, -7_634_000),
        v3(-4_500_000, 0, -7_634_000),
        v3(-5_000_000, 0, -8_500_000),
    ]) {
        let at = plan_pose.point(station).unwrap();
        let moved = hand.act(
            "eden:walk",
            c.w.ground,
            BTreeMap::from([(1, Value::Array(vec![int(at.x), int(at.y), int(at.z)]))]),
        );
        assert_eq!(moved.kind, 1, "ordinary south setup Walk: {moved:?}");
        walked(&c.w, hand.soul, &moved, at, "south setup Walk");
        settled(&c.w, hand.soul, at, "south setup Walk");
        still(&c.w, hand.soul);
        assert_eq!(hand.sequence, 1);
        eprintln!(
            "south setup requested={at:?}; actual={:?}",
            stand_now(&c.w, hand.soul, hand.soul)
        );
    }
    c.join_after_setup_walks();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    // Native identity, support, contacts, joins and continuous-motion audits through
    // both actual frames and the following high beam, with no postjoin commands.
    high_first_audit_through(&c, 90, 3);
    let stock = c.parts["frame_1"];
    let parts = feed_restart_parts(&c);
    let mut lifted = false;
    let mut set_down = false;
    let mut turns = 0;
    for effect in parts.iter().flat_map(|part| &part.effects) {
        for event in effect.events.iter().flatten() {
            if event.name.as_str() != "souls:carry-track"
                || event.fields.get(&2) != Some(&stock.to_value())
            {
                continue;
            }
            let Some(Value::Text(phase)) = event.fields.get(&3) else {
                continue;
            };
            match phase.as_str() {
                "souls:lift" => lifted = true,
                "souls:turn" => turns += 1,
                "souls:set-down" => {
                    assert!(lifted, "real Lift precedes frame arrival and SetDown");
                    assert!(joins.values().any(|join| *join
                        == match effect.envelope.cause {
                            Cause::Intent(id) => id,
                            _ => panic!("frame SetDown retains its original join"),
                        }));
                    set_down = true;
                }
                _ => {}
            }
        }
    }
    assert!(
        lifted && set_down,
        "frame progresses through actual held arrival and SetDown"
    );
    eprintln!("south setup frame Turn events observed: {turns}");
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 2));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// Separate full-build acceptance of the west-staged supported-site recipe.
/// Every stock starts loose; the historical near-final-sheet case remains unchanged.
#[test]
fn a1_v1_thirteen_places_with_west_stock_staging_after_four_joins() {
    use super::*;
    const PLAN: &str = include_str!("member_bay_single_high_first_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_west_staging_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "f713a05ca2c3d8a95fb93636df695f8ad393e19d8b8f33135fee561010229cf5"
    );
    let mut c = super::member_steps::Case::exact_plan_with_preparation(
        "ms-v1-west13",
        PLAN,
        PREPARATION,
        4,
    );
    assert_eq!(c.places.len(), 13);
    assert_eq!(c.parts.len(), 13);
    let (copy, _) = served_copy(&c.w);
    for p in &c.places {
        assert!(worldd::assembly::in_slot(copy.tree(), c.site, p.number).is_none());
        let node = copy
            .tree()
            .node(copy.tree().handle(c.parts[&p.name]).unwrap())
            .unwrap();
        assert_eq!(
            node.parent(),
            Some(c.w.ground),
            "all thirteen stocks start loose"
        );
        assert!(matches!(node.place().unwrap().support,
            Support::Surface { surface, height: 0 } if surface == c.w.ground));
    }
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit(&c, 90, true);
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// Separate full-build acceptance of the exact east final-sheet candidate.
/// Uses the existing native birth stations, not the page's south-side prejoin Walks.
/// Stock labels do not bind slots: selection belongs to the world throughout the build.
#[test]
fn a1_v1_thirteen_places_with_east_final_sheet_preparation_after_four_joins() {
    use super::*;
    use std::collections::BTreeSet;
    const PLAN: &str = include_str!("member_bay_single_high_first_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_east_final_sheet_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "e819b101f1643f745b58410aba02897f6fb96dfcf716209a58e871d4430df66e"
    );
    let mut c = super::member_steps::Case::exact_plan_with_preparation(
        "ms-v1-east13",
        PLAN,
        PREPARATION,
        4,
    );
    assert_eq!(c.places.len(), 13);
    assert_eq!(c.parts.len(), 13);
    let original_stocks: BTreeSet<_> = c.parts.values().copied().collect();
    assert_eq!(original_stocks.len(), 13);
    let (initial, _) = served_copy(&c.w);
    for place in &c.places {
        assert!(
            worldd::assembly::in_slot(initial.tree(), c.site, place.number).is_none(),
            "no authored full-build progress is seeded: {}",
            place.name
        );
        let stock = initial
            .tree()
            .node(initial.tree().handle(c.parts[&place.name]).unwrap())
            .unwrap();
        assert_eq!(
            stock.parent(),
            Some(c.w.ground),
            "every original stock starts loose"
        );
        assert!(matches!(stock.place().unwrap().support,
            Support::Surface { surface, height: 0 } if surface == c.w.ground));
    }
    // Preserve the whole-build fixture's original birth/join contract and membership order.
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit(&c, 90, true);
    assert_eq!(c.joins, joins);
    assert!(
        c.hands.iter().all(|hand| hand.sequence == 1),
        "four original joins are the participants' only commands"
    );
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    let (complete, _) = served_copy(&c.w);
    let tree = complete.tree();
    let structure =
        sim::structure::Structure::from_entries(&json::Value::Obj(seeded_entries(&c.w)));
    let plan_node = tree.node(tree.handle(c.site).unwrap()).unwrap();
    let plan = plan_node.kind().as_str();
    let mut seated_stocks = BTreeSet::new();
    let mut actual_joints = BTreeSet::new();
    for place in &c.places {
        let stock = worldd::assembly::in_slot(tree, c.site, place.number).unwrap();
        assert!(seated_stocks.insert(stock), "original stock used twice");
        for other in structure.plan_joins(plan, place.number) {
            let other = worldd::assembly::in_slot(tree, c.site, other).unwrap();
            assert_ne!(stock, other);
            assert!(
                tree.links_at(stock)
                    .iter()
                    .any(|link| tree.ty(link).as_str() == "mars:joint" && link.other == other),
                "every completed place retains its actual native joint: {}",
                place.name
            );
            actual_joints.insert(if stock < other {
                (stock, other)
            } else {
                (other, stock)
            });
        }
    }
    assert_eq!(seated_stocks, original_stocks);
    assert_eq!(actual_joints.len(), 24);
    c.replay();
}

/// Normal Task 4 two-bay recipe: all stocks start loose; only four original joins drive work.
#[test]
fn a1_v1_twenty_five_places_with_normal_two_bay_plan_after_four_joins() {
    const PLAN: &str = include_str!("member_bay_two_bays_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_two_bays_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "cec783201cb0c456a224fbb80c3ddc13a011b90219366ea63afb44e42feb2deb"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "bdd0901116272671c1bab61b32c3445fff4cf12e87add0bc60b27dfcfa197326"
    );
    let mut c = super::member_steps::Case::exact_plan_with_preparation(
        "ms-v1-two-25",
        PLAN,
        PREPARATION,
        4,
    );
    assert_eq!(c.places.len(), 25);
    assert_eq!(c.parts.len(), 25);
    assert_eq!(
        c.places.iter().map(|p| p.name.as_str()).collect::<Vec<_>>(),
        [
            "frame_2",
            "frame_1",
            "beam_1_high_l",
            "beam_1_high_r",
            "beam_1_low_l",
            "beam_1_low_r",
            "joist_1_1",
            "joist_1_2",
            "joist_1_3",
            "joist_1_4",
            "joist_1_5",
            "sheet_1_1",
            "sheet_1_2",
            "frame_3",
            "beam_2_high_l",
            "beam_2_high_r",
            "beam_2_low_l",
            "beam_2_low_r",
            "joist_2_1",
            "joist_2_2",
            "joist_2_3",
            "joist_2_4",
            "joist_2_5",
            "sheet_2_1",
            "sheet_2_2",
        ]
    );
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit(&c, 90, true);
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// Sixth-placement reduction of c6a014b1a: preserve all twenty-five original loose stocks and native prefix work.
#[test]
fn a1_v1_six_place_prefix_with_normal_two_bay_plan_after_four_joins() {
    use super::*;
    const PLAN: &str = include_str!("member_bay_two_bays_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_two_bays_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "cec783201cb0c456a224fbb80c3ddc13a011b90219366ea63afb44e42feb2deb"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "bdd0901116272671c1bab61b32c3445fff4cf12e87add0bc60b27dfcfa197326"
    );
    let mut c = super::member_steps::Case::exact_plan_with_preparation(
        "ms-v1-six-25",
        PLAN,
        PREPARATION,
        4,
    );
    assert_eq!(c.places.len(), 25);
    assert_eq!(c.parts.len(), 25);
    assert_eq!(
        c.places
            .iter()
            .take(6)
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        [
            "frame_2",
            "frame_1",
            "beam_1_high_l",
            "beam_1_high_r",
            "beam_1_low_l",
            "beam_1_low_r"
        ]
    );
    let (copy, _) = served_copy(&c.w);
    for place in &c.places {
        assert!(
            worldd::assembly::in_slot(copy.tree(), c.site, place.number).is_none(),
            "no authored progress is seeded: {}",
            place.name
        );
        let node = copy
            .tree()
            .node(copy.tree().handle(c.parts[&place.name]).unwrap())
            .unwrap();
        assert_eq!(node.parent(), Some(c.w.ground));
        assert!(matches!(node.place().unwrap().support,
            Support::Surface { surface, height: 0 } if surface == c.w.ground));
    }
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit_through(&c, 90, 6);
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

// Exact candidate data shared by the native loose and static-prefix controls.
fn eastern_future_beam_candidate_preparation() -> &'static str {
    use super::*;
    const PLAN: &str = include_str!("member_bay_two_bays_v1.json");
    const ORIGINAL: &str = include_str!("member_bay_preparation_two_bays_v1.json");
    const PREPARATION: &str = r#"[
  {
    "place": "beam_1_low_l",
    "op": {
      "op": "place",
      "name": 2,
      "kind": "mars:deck_beam",
      "in": "fixture-ground",
      "at": [
        4.3,
        0,
        7.052
      ],
      "title": "beam 1 low l"
    }
  },
  {
    "place": "beam_1_low_r",
    "op": {
      "op": "place",
      "name": 3,
      "kind": "mars:deck_beam",
      "in": "fixture-ground",
      "at": [
        6.4,
        0,
        7.052
      ],
      "title": "beam 1 low r"
    }
  },
  {
    "place": "beam_1_high_l",
    "op": {
      "op": "place",
      "name": 4,
      "kind": "mars:deck_beam",
      "in": "fixture-ground",
      "at": [
        4.4,
        0,
        7.052
      ],
      "title": "beam 1 high l"
    }
  },
  {
    "place": "beam_1_high_r",
    "op": {
      "op": "place",
      "name": 5,
      "kind": "mars:deck_beam",
      "in": "fixture-ground",
      "at": [
        7,
        0,
        7.052
      ],
      "title": "beam 1 high r"
    }
  },
  {
    "place": "beam_2_low_l",
    "op": {
      "op": "place",
      "name": 6,
      "kind": "mars:deck_beam",
      "in": "fixture-ground",
      "at": [
        7.1,
        0,
        9.948
      ],
      "title": "beam 2 low l"
    }
  },
  {
    "place": "beam_2_low_r",
    "op": {
      "op": "place",
      "name": 7,
      "kind": "mars:deck_beam",
      "in": "fixture-ground",
      "at": [
        7.3,
        0,
        9.948
      ],
      "title": "beam 2 low r"
    }
  },
  {
    "place": "beam_2_high_l",
    "op": {
      "op": "place",
      "name": 8,
      "kind": "mars:deck_beam",
      "in": "fixture-ground",
      "at": [
        7.2,
        0,
        9.948
      ],
      "title": "beam 2 high l"
    }
  },
  {
    "place": "beam_2_high_r",
    "op": {
      "op": "place",
      "name": 9,
      "kind": "mars:deck_beam",
      "in": "fixture-ground",
      "at": [
        7,
        0,
        9.948
      ],
      "title": "beam 2 high r"
    }
  },
  {
    "place": "joist_1_1",
    "op": {
      "op": "place",
      "name": 10,
      "kind": "mars:two_by_four",
      "in": "fixture-ground",
      "at": [
        8.7,
        0,
        5.88
      ],
      "title": "joist 1 1"
    }
  },
  {
    "place": "joist_1_2",
    "op": {
      "op": "place",
      "name": 11,
      "kind": "mars:two_by_four",
      "in": "fixture-ground",
      "at": [
        8.7,
        0,
        6.48
      ],
      "title": "joist 1 2"
    }
  },
  {
    "place": "joist_1_3",
    "op": {
      "op": "place",
      "name": 12,
      "kind": "mars:two_by_four",
      "in": "fixture-ground",
      "at": [
        8.7,
        0,
        7.05
      ],
      "title": "joist 1 3"
    }
  },
  {
    "place": "joist_1_4",
    "op": {
      "op": "place",
      "name": 13,
      "kind": "mars:two_by_four",
      "in": "fixture-ground",
      "at": [
        8.7,
        0,
        7.63
      ],
      "title": "joist 1 4"
    }
  },
  {
    "place": "joist_1_5",
    "op": {
      "op": "place",
      "name": 14,
      "kind": "mars:two_by_four",
      "in": "fixture-ground",
      "at": [
        8.7,
        0,
        8.23
      ],
      "title": "joist 1 5"
    }
  },
  {
    "place": "joist_2_1",
    "op": {
      "op": "place",
      "name": 15,
      "kind": "mars:two_by_four",
      "in": "fixture-ground",
      "at": [
        8.7,
        0,
        8.776
      ],
      "title": "joist 2 1"
    }
  },
  {
    "place": "joist_2_2",
    "op": {
      "op": "place",
      "name": 16,
      "kind": "mars:two_by_four",
      "in": "fixture-ground",
      "at": [
        8.7,
        0,
        9.376
      ],
      "title": "joist 2 2"
    }
  },
  {
    "place": "joist_2_3",
    "op": {
      "op": "place",
      "name": 17,
      "kind": "mars:two_by_four",
      "in": "fixture-ground",
      "at": [
        8.7,
        0,
        9.946
      ],
      "title": "joist 2 3"
    }
  },
  {
    "place": "joist_2_4",
    "op": {
      "op": "place",
      "name": 18,
      "kind": "mars:two_by_four",
      "in": "fixture-ground",
      "at": [
        8.7,
        0,
        10.526
      ],
      "title": "joist 2 4"
    }
  },
  {
    "place": "joist_2_5",
    "op": {
      "op": "place",
      "name": 19,
      "kind": "mars:two_by_four",
      "in": "fixture-ground",
      "at": [
        8.7,
        0,
        11.126
      ],
      "title": "joist 2 5"
    }
  },
  {
    "place": "frame_1",
    "op": {
      "op": "place",
      "name": 1,
      "kind": "mars:rack_upright_12ft",
      "in": "fixture-ground",
      "at": [
        4,
        0,
        2.5149999999999997
      ],
      "yaw": 90000,
      "title": "frame 1"
    }
  },
  {
    "place": "frame_2",
    "op": {
      "op": "place",
      "name": 1,
      "kind": "mars:rack_upright_12ft",
      "in": "fixture-ground",
      "at": [
        6,
        0,
        3.1109999999999998
      ],
      "yaw": 90000,
      "title": "frame 2"
    }
  },
  {
    "place": "frame_3",
    "op": {
      "op": "place",
      "name": 1,
      "kind": "mars:rack_upright_12ft",
      "in": "fixture-ground",
      "at": [
        4,
        0,
        13.285
      ],
      "yaw": -90000,
      "title": "frame 3"
    }
  },
  {
    "place": "sheet_1_1",
    "op": {
      "op": "place",
      "name": 1,
      "kind": "mars:plywood_sheet",
      "in": "fixture-ground",
      "at": [
        8.3,
        0,
        4.84
      ],
      "title": "sheet 1 1"
    }
  },
  {
    "place": "sheet_1_2",
    "op": {
      "op": "place",
      "name": 2,
      "kind": "mars:plywood_sheet",
      "in": "fixture-ground",
      "at": [
        1.5,
        0,
        7.659
      ],
      "title": "sheet 1 2"
    }
  },
  {
    "place": "sheet_2_1",
    "op": {
      "op": "place",
      "name": 3,
      "kind": "mars:plywood_sheet",
      "in": "fixture-ground",
      "at": [
        1.7000000000000002,
        0,
        12.636
      ],
      "title": "sheet 2 1"
    }
  },
  {
    "place": "sheet_2_2",
    "op": {
      "op": "place",
      "name": 4,
      "kind": "mars:plywood_sheet",
      "in": "fixture-ground",
      "at": [
        6.3,
        0,
        12.655000000000001
      ],
      "title": "sheet 2 2"
    }
  }
]
"#;
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "cec783201cb0c456a224fbb80c3ddc13a011b90219366ea63afb44e42feb2deb"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "e044e6f546807fb11f3fce51d057aceb6196c4c9166aeea66b95ecdfb926cb8b"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(ORIGINAL.as_bytes())),
        "bdd0901116272671c1bab61b32c3445fff4cf12e87add0bc60b27dfcfa197326"
    );
    let expected = ORIGINAL
        .replacen("\"at\":[1.6,0,9.948]", "\"at\":[7.1,0,9.948]", 1)
        .replacen("\"at\":[6.4,0,9.948]", "\"at\":[7.3,0,9.948]", 1)
        .replacen("\"at\":[1,0,9.948]", "\"at\":[7.2,0,9.948]", 1);
    assert_eq!(
        json::parse(PREPARATION).unwrap().to_json(),
        json::parse(&expected).unwrap().to_json(),
        "only the three authored future-stock x fields change; formatting is immaterial"
    );
    PREPARATION
}

// Every stock starts loose in the original prefix and full-recipe controls.
fn eastern_future_beam_candidate_case(tag: &str) -> super::member_steps::Case {
    loose_two_bay_case(tag, eastern_future_beam_candidate_preparation())
}

fn loose_two_bay_case(tag: &str, preparation: &str) -> super::member_steps::Case {
    use super::*;
    let c = super::member_steps::Case::exact_plan_with_preparation(
        tag,
        include_str!("member_bay_two_bays_v1.json"),
        preparation,
        4,
    );
    assert_eq!(c.places.len(), 25);
    assert_eq!(c.parts.len(), 25);
    assert_eq!(
        c.places
            .iter()
            .take(6)
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        [
            "frame_2",
            "frame_1",
            "beam_1_high_l",
            "beam_1_high_r",
            "beam_1_low_l",
            "beam_1_low_r"
        ]
    );
    let (copy, _) = served_copy(&c.w);
    for place in &c.places {
        assert!(
            worldd::assembly::in_slot(copy.tree(), c.site, place.number).is_none(),
            "no authored progress is seeded: {}",
            place.name
        );
        let node = copy
            .tree()
            .node(copy.tree().handle(c.parts[&place.name]).unwrap())
            .unwrap();
        assert_eq!(node.parent(), Some(c.w.ground));
        assert!(matches!(node.place().unwrap().support,
            Support::Surface { surface, height: 0 } if surface == c.w.ground));
    }
    c
}

/// Three-row authored future-stock staging candidate; later-bay completion remains unproved.
#[test]
fn a1_v1_six_place_prefix_with_eastern_future_beam_candidate_after_four_joins() {
    use super::*;
    let mut c = eastern_future_beam_candidate_case("ms-v1-six-east");
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit_through(&c, 90, 6);
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    let (copy, _) = served_copy(&c.w);
    let tree = copy.tree();
    for (place, stock) in [
        ("frame_2", "frame_1"),
        ("frame_1", "frame_2"),
        ("beam_1_high_l", "beam_1_high_l"),
        ("beam_1_high_r", "beam_1_low_l"),
        ("beam_1_low_l", "beam_1_low_r"),
        ("beam_1_low_r", "beam_1_high_r"),
    ] {
        let slot = c.places.iter().find(|p| p.name == place).unwrap().number;
        assert_eq!(
            worldd::assembly::in_slot(tree, c.site, slot),
            Some(c.parts[stock]),
            "preserve original first-five assignments and select exact eastern sixth stock"
        );
    }
    let beam = c.parts["beam_1_high_r"];
    for frame in ["frame_2", "frame_1"] {
        let slot = c.places.iter().find(|p| p.name == frame).unwrap().number;
        let stock = worldd::assembly::in_slot(tree, c.site, slot).unwrap();
        assert!(
            tree.links_at(beam)
                .iter()
                .any(|link| tree.ty(link).as_str() == "mars:joint" && link.other == stock),
            "the sixth actual beam retains both native frame joints"
        );
    }
    c.replay();
}

/// Full native candidate recipe: no stock selection or build step is issued after the four joins.
#[test]
fn a1_v1_twenty_five_places_with_eastern_future_beam_candidate_after_four_joins() {
    use super::*;
    let mut c = eastern_future_beam_candidate_case("ms-v1-25-east");
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit(&c, 90, true);
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    let (copy, _) = served_copy(&c.w);
    let tree = copy.tree();
    for (place, stock) in [
        ("frame_2", "frame_1"),
        ("frame_1", "frame_2"),
        ("beam_1_high_l", "beam_1_high_l"),
        ("beam_1_high_r", "beam_1_low_l"),
        ("beam_1_low_l", "beam_1_low_r"),
        ("beam_1_low_r", "beam_1_high_r"),
    ] {
        let slot = c.places.iter().find(|p| p.name == place).unwrap().number;
        assert_eq!(
            worldd::assembly::in_slot(tree, c.site, slot),
            Some(c.parts[stock]),
            "preserve original first-five assignments and select exact eastern sixth stock"
        );
    }
    let beam = c.parts["beam_1_high_r"];
    for frame in ["frame_2", "frame_1"] {
        let slot = c.places.iter().find(|p| p.name == frame).unwrap().number;
        let stock = worldd::assembly::in_slot(tree, c.site, slot).unwrap();
        assert!(
            tree.links_at(beam)
                .iter()
                .any(|link| tree.ty(link).as_str() == "mars:joint" && link.other == stock),
            "the sixth actual beam retains both native frame joints"
        );
    }
    c.replay();
}

/// Original complete Task 4 corridor inventory; only six actual places are required here.
#[test]
fn a1_v1_six_place_corridor_prefix_with_all_thirty_one_stocks_after_four_joins() {
    use super::*;
    const PLAN: &str = include_str!("member_bay_corridor_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_corridor_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "2d64a3220183f10219b6f45b3f1b791d3d9bdd3209863083466623662879bd95"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "4677703b978c904c3252f5136d7f6577c24cf3cb942dfa9d287def7c61a3d533"
    );
    let mut c = super::member_steps::Case::exact_plan_with_preparation(
        "ms-v1-corridor-six",
        PLAN,
        PREPARATION,
        4,
    );
    assert_eq!(c.places.len(), 31);
    assert_eq!(c.parts.len(), 31);
    assert_eq!(
        c.parts
            .values()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        31
    );
    assert_eq!(
        c.places
            .iter()
            .take(6)
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        [
            "frame_2",
            "frame_1",
            "beam_1_high_l",
            "beam_1_high_r",
            "beam_1_low_l",
            "beam_1_low_r"
        ]
    );
    let (copy, _) = served_copy(&c.w);
    for place in &c.places {
        assert!(
            worldd::assembly::in_slot(copy.tree(), c.site, place.number).is_none(),
            "every original corridor place starts empty: {}",
            place.name
        );
        let node = copy
            .tree()
            .node(copy.tree().handle(c.parts[&place.name]).unwrap())
            .unwrap();
        assert_eq!(node.parent(), Some(c.w.ground));
        assert!(matches!(node.place().unwrap().support,
            Support::Surface { surface, height: 0 } if surface == c.w.ground));
    }
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit_through(&c, 90, 6);
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// Separate prepared-ground prefix; the original corridor refusal fixture stays unchanged.
#[test]
fn a1_v1_six_place_corridor_prefix_on_prepared_south_ground_after_four_joins() {
    prepared_corridor_build("ms-v1-corridor-six-ground", 6);
}

/// Execute only after the prepared six-place prefix passes; this is not map-consistency proof.
#[test]
fn a1_v1_thirty_one_place_corridor_on_prepared_south_ground_after_four_joins() {
    prepared_corridor_build("ms-v1-corridor-31-ground", 31);
}

/// Candidate authored staging; the original prepared-ground corridor controls keep their exact inputs.
#[test]
fn a1_v1_six_place_corridor_prefix_with_composed_preparation_on_prepared_ground_after_four_joins() {
    prepared_corridor_build_with_preparation(
        "ms-v1-corridor-six-composed",
        6,
        composed_corridor_preparation(),
    );
}

/// Execute only after the composed prepared-ground six-place prefix passes.
#[test]
fn a1_v1_thirty_one_place_corridor_with_composed_preparation_on_prepared_ground_after_four_joins() {
    prepared_corridor_build_with_preparation(
        "ms-v1-corridor-31-composed",
        31,
        composed_corridor_preparation(),
    );
}

fn composed_corridor_preparation() -> &'static str {
    use super::*;
    const ORIGINAL: &str = include_str!("member_bay_preparation_corridor_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_corridor_composed_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "0dffd048efcb1155b7480714cbdc47778d178ebd9c56f31b7fc0119efc090389"
    );
    let expected = ORIGINAL
        .replacen("{\"place\":\"beam_2_low_l\",\"op\":{\"op\":\"place\",\"name\":8,\"kind\":\"mars:deck_beam\",\"in\":\"fixture-ground\",\"at\":[0.5,0,8.5],\"title\":\"beam 2 low l\"}}", "{\"place\":\"beam_2_low_l\",\"op\":{\"op\":\"place\",\"name\":8,\"kind\":\"mars:deck_beam\",\"in\":\"fixture-ground\",\"at\":[7.1,0,8.5],\"title\":\"beam 2 low l\"}}", 1)
        .replacen("{\"place\":\"beam_2_high_l\",\"op\":{\"op\":\"place\",\"name\":10,\"kind\":\"mars:deck_beam\",\"in\":\"fixture-ground\",\"at\":[0.3999999999999999,0,8.5],\"title\":\"beam 2 high l\"}}", "{\"place\":\"beam_2_high_l\",\"op\":{\"op\":\"place\",\"name\":10,\"kind\":\"mars:deck_beam\",\"in\":\"fixture-ground\",\"at\":[7.2,0,8.5],\"title\":\"beam 2 high l\"}}", 1)
        .replacen("{\"place\":\"beam_3_low_l\",\"op\":{\"op\":\"place\",\"name\":13,\"kind\":\"mars:deck_beam\",\"in\":\"fixture-ground\",\"at\":[0.5,0,11.396],\"title\":\"beam 3 low l\"}}", "{\"place\":\"beam_3_low_l\",\"op\":{\"op\":\"place\",\"name\":13,\"kind\":\"mars:deck_beam\",\"in\":\"fixture-ground\",\"at\":[7.1,0,11.396],\"title\":\"beam 3 low l\"}}", 1)
        .replacen("{\"place\":\"beam_3_high_l\",\"op\":{\"op\":\"place\",\"name\":15,\"kind\":\"mars:deck_beam\",\"in\":\"fixture-ground\",\"at\":[0.3999999999999999,0,11.396],\"title\":\"beam 3 high l\"}}", "{\"place\":\"beam_3_high_l\",\"op\":{\"op\":\"place\",\"name\":15,\"kind\":\"mars:deck_beam\",\"in\":\"fixture-ground\",\"at\":[7.2,0,11.396],\"title\":\"beam 3 high l\"}}", 1)
        ;
    assert_eq!(
        json::parse(PREPARATION).unwrap().to_json(),
        json::parse(&expected).unwrap().to_json(),
        "only four future left-beam stock x positions change"
    );
    PREPARATION
}

fn prepared_corridor_build(tag: &str, places: usize) {
    const PREPARATION: &str = include_str!("member_bay_preparation_corridor_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "4677703b978c904c3252f5136d7f6577c24cf3cb942dfa9d287def7c61a3d533"
    );
    prepared_corridor_build_with_preparation(tag, places, PREPARATION);
}

fn prepared_corridor_build_with_preparation(tag: &str, places: usize, preparation: &str) {
    use super::*;
    const PLAN: &str = include_str!("member_bay_corridor_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "2d64a3220183f10219b6f45b3f1b791d3d9bdd3209863083466623662879bd95"
    );
    let mut c = super::member_steps::Case::exact_plan_with_preparation(tag, PLAN, preparation, 4);
    assert_eq!(c.places.len(), 31);
    assert_eq!(c.parts.len(), 31);
    assert_eq!(
        c.parts
            .values()
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        31
    );
    assert_eq!(
        c.places
            .iter()
            .take(6)
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>(),
        [
            "frame_2",
            "frame_1",
            "beam_1_high_l",
            "beam_1_high_r",
            "beam_1_low_l",
            "beam_1_low_r"
        ]
    );
    prepare_south_ground(&c);
    let (copy, _) = served_copy(&c.w);
    for place in &c.places {
        assert!(
            worldd::assembly::in_slot(copy.tree(), c.site, place.number).is_none(),
            "every original corridor place starts empty: {}",
            place.name
        );
        let node = copy
            .tree()
            .node(copy.tree().handle(c.parts[&place.name]).unwrap())
            .unwrap();
        assert_eq!(node.parent(), Some(c.w.ground));
        assert!(matches!(node.place().unwrap().support,
            Support::Surface { surface, height: 0 } if surface == c.w.ground));
    }
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit_through(&c, 90, places);
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

fn composed_two_bay_preparation() -> &'static str {
    use super::*;
    const PLAN: &str = include_str!("member_bay_two_bays_v1.json");
    const ORIGINAL: &str = include_str!("member_bay_preparation_two_bays_v1.json");
    // Already accepted by the focused sheet control below; do not make a second recipe.
    const PREPARATION: &str = include_str!("member_bay_preparation_future_sheets_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "cec783201cb0c456a224fbb80c3ddc13a011b90219366ea63afb44e42feb2deb"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "7486868cea04bb37dde67171482c057af04162a620d210dba3a8c736125a6525"
    );
    let expected = ORIGINAL
        .replacen("\"at\":[1.6,0,9.948]", "\"at\":[7.1,0,9.948]", 1)
        .replacen("\"at\":[6.4,0,9.948]", "\"at\":[7.3,0,9.948]", 1)
        .replacen("\"at\":[1,0,9.948]", "\"at\":[7.2,0,9.948]", 1)
        .replacen(
            "\"at\":[1.7000000000000002,0,12.636]",
            "\"at\":[8.3,0,12.636]",
            1,
        )
        .replacen(
            "\"at\":[6.3,0,12.655000000000001]",
            "\"at\":[11.5,0,12.655000000000001]",
            1,
        );
    assert_eq!(
        json::parse(PREPARATION).unwrap().to_json(),
        json::parse(&expected).unwrap().to_json(),
        "only the three accepted future-beam and two future-sheet x fields change"
    );
    PREPARATION
}

/// Small current-source acceptance before promoting the composed preparation to a full build.
#[test]
fn a1_v1_six_place_prefix_with_composed_two_bay_preparation_after_four_joins() {
    composed_two_bay_build("ms-v1-six-composed", 6);
}

/// Run only after the six-place and existing authored future-sheet controls pass.
#[test]
fn a1_v1_twenty_five_places_with_composed_two_bay_preparation_after_four_joins() {
    composed_two_bay_build("ms-v1-25-composed", 25);
}

/// The accepted partial-deck recipe must execute every place from four original joins.
#[test]
fn a1_v1_twenty_three_places_with_composed_partial_deck_preparation_after_four_joins() {
    use super::*;
    use std::collections::BTreeSet;
    const PLAN: &str = include_str!("member_bay_partial_deck_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_partial_deck_composed_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "4216d0682954ea58ad036a1bc9add7a325dbf2597f08e7869ce9c87d9e9acb65"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "388fcefbafd8466f77e197f88e3cf3aaed103b856200aab9890b067643fced6f"
    );
    let plan_entry = json::parse(PLAN).unwrap();
    let slots = plan_entry.get("slots").unwrap().obj().unwrap();
    let composed = json::parse(composed_two_bay_preparation()).unwrap();
    let expected = json::Value::Arr(
        composed
            .arr()
            .unwrap()
            .iter()
            .filter(|row| {
                let place = row.get("place").unwrap().str().unwrap();
                slots.iter().any(|(name, _)| name.as_str() == place)
            })
            .cloned()
            .collect(),
    );
    assert_eq!(
        json::parse(PREPARATION).unwrap().to_json(),
        expected.to_json(),
        "the partial recipe only filters absent places from the pinned composed operations"
    );
    let mut c = super::member_steps::Case::exact_plan_with_preparation(
        "ms-v1-23-composed",
        PLAN,
        PREPARATION,
        4,
    );
    assert_eq!(c.places.len(), 23);
    assert_eq!(c.parts.len(), 23);
    let original_stocks: BTreeSet<_> = c.parts.values().copied().collect();
    assert_eq!(original_stocks.len(), 23);
    let (copy, _) = served_copy(&c.w);
    for place in &c.places {
        assert!(
            worldd::assembly::in_slot(copy.tree(), c.site, place.number).is_none(),
            "no authored partial-deck progress is seeded: {}",
            place.name
        );
        let node = copy
            .tree()
            .node(copy.tree().handle(c.parts[&place.name]).unwrap())
            .unwrap();
        assert_eq!(node.parent(), Some(c.w.ground));
        assert!(matches!(node.place().unwrap().support,
            Support::Surface { surface, height: 0 } if surface == c.w.ground));
    }
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit_through(&c, 90, 23);
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    let (copy, _) = served_copy(&c.w);
    let tree = copy.tree();
    for (place, stock) in [
        ("frame_2", "frame_1"),
        ("frame_1", "frame_2"),
        ("beam_1_high_l", "beam_1_high_l"),
        ("beam_1_high_r", "beam_1_low_l"),
        ("beam_1_low_l", "beam_1_low_r"),
        ("beam_1_low_r", "beam_1_high_r"),
        ("sheet_1_1", "sheet_1_2"),
        ("sheet_1_2", "sheet_1_1"),
    ] {
        let slot = c.places.iter().find(|p| p.name == place).unwrap().number;
        assert_eq!(
            worldd::assembly::in_slot(tree, c.site, slot),
            Some(c.parts[stock]),
            "preserve the accepted composed first-bay material assignments"
        );
    }
    let structure =
        sim::structure::Structure::from_entries(&json::Value::Obj(seeded_entries(&c.w)));
    let plan_node = tree.node(tree.handle(c.site).unwrap()).unwrap();
    let plan = plan_node.kind().as_str();
    let mut seated_stocks = BTreeSet::new();
    let mut actual_joints = BTreeSet::new();
    for place in &c.places {
        let stock = worldd::assembly::in_slot(tree, c.site, place.number).unwrap();
        assert!(seated_stocks.insert(stock), "original stock used twice");
        for other in structure.plan_joins(plan, place.number) {
            let other = worldd::assembly::in_slot(tree, c.site, other).unwrap();
            assert_ne!(stock, other);
            assert!(
                tree.links_at(stock)
                    .iter()
                    .any(|link| tree.ty(link).as_str() == "mars:joint" && link.other == other),
                "every partial-deck place retains its actual native joints: {}",
                place.name
            );
            actual_joints.insert(if stock < other {
                (stock, other)
            } else {
                (other, stock)
            });
        }
    }
    assert_eq!(seated_stocks, original_stocks);
    assert_eq!(actual_joints.len(), 42);
    c.replay();
}

fn composed_two_bay_build(tag: &str, places: usize) {
    use super::*;
    assert!(places == 6 || places == 25);
    let mut c = loose_two_bay_case(tag, composed_two_bay_preparation());
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit_through(&c, 90, places);
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    let (copy, _) = served_copy(&c.w);
    let tree = copy.tree();
    for (place, stock) in [
        ("frame_2", "frame_1"),
        ("frame_1", "frame_2"),
        ("beam_1_high_l", "beam_1_high_l"),
        ("beam_1_high_r", "beam_1_low_l"),
        ("beam_1_low_l", "beam_1_low_r"),
        ("beam_1_low_r", "beam_1_high_r"),
    ] {
        let slot = c.places.iter().find(|p| p.name == place).unwrap().number;
        assert_eq!(
            worldd::assembly::in_slot(tree, c.site, slot),
            Some(c.parts[stock]),
            "preserve the accepted six-place material assignments"
        );
    }
    if places == 25 {
        for (place, stock) in [("sheet_1_1", "sheet_1_2"), ("sheet_1_2", "sheet_1_1")] {
            let slot = c.places.iter().find(|p| p.name == place).unwrap().number;
            assert_eq!(
                worldd::assembly::in_slot(tree, c.site, slot),
                Some(c.parts[stock]),
                "the first bay uses its two original sheets"
            );
        }
    }
    let structure =
        sim::structure::Structure::from_entries(&json::Value::Obj(seeded_entries(&c.w)));
    let plan_node = tree.node(tree.handle(c.site).unwrap()).unwrap();
    let plan = plan_node.kind().as_str();
    for p in c.places.iter().take(places) {
        let stock = worldd::assembly::in_slot(tree, c.site, p.number).unwrap();
        for other in structure.plan_joins(plan, p.number) {
            if let Some(other) = worldd::assembly::in_slot(tree, c.site, other) {
                assert!(
                    tree.links_at(stock)
                        .iter()
                        .any(|link| tree.ty(link).as_str() == "mars:joint" && link.other == other),
                    "every completed place retains its native material joints: {}",
                    p.name
                );
            }
        }
    }
    c.replay();
}

/// Authored eleven-part supported prefix, not a restored full-run checkpoint: no claims are seeded.
/// All fourteen future stocks, including all four competing sheets, remain loose and world-selected.
#[test]
fn a1_v1_two_sheets_with_future_stock_competition_after_setup_walks_and_four_joins() {
    use super::*;
    use sim::activity::carry::grips::{self, Holds};
    const LOOSE: &[&str] = &[
        "sheet_1_1",
        "sheet_1_2",
        "frame_3",
        "beam_2_high_l",
        "beam_2_high_r",
        "beam_2_low_l",
        "beam_2_low_r",
        "joist_2_1",
        "joist_2_2",
        "joist_2_3",
        "joist_2_4",
        "joist_2_5",
        "sheet_2_1",
        "sheet_2_2",
    ];
    let mut c = super::member_steps::Case::exact_plan_loose_with_preparation(
        "ms-v1-sheet4",
        include_str!("member_bay_two_bays_v1.json"),
        eastern_future_beam_candidate_preparation(),
        LOOSE,
        4,
    );
    assert_eq!(c.places.len(), 25);
    assert_eq!(c.parts.len(), 25);
    let (copy, _) = served_copy(&c.w);
    for p in &c.places {
        assert_eq!(
            worldd::assembly::in_slot(copy.tree(), c.site, p.number),
            (!LOOSE.contains(&p.name.as_str())).then_some(c.parts[&p.name]),
            "only the first eleven authored parts start seated: {}",
            p.name
        );
        if LOOSE.contains(&p.name.as_str()) {
            let node = copy
                .tree()
                .node(copy.tree().handle(c.parts[&p.name]).unwrap())
                .unwrap();
            assert_eq!(node.parent(), Some(c.w.ground));
            assert!(matches!(node.place().unwrap().support,
                Support::Surface { surface, height: 0 } if surface == c.w.ground));
        }
    }
    for (name, at) in [
        ("sheet_1_1", v3(69_300_000, 0, -27_660_000)),
        ("sheet_1_2", v3(62_500_000, 0, -24_841_000)),
        ("sheet_2_1", v3(62_700_000, 0, -19_864_000)),
        ("sheet_2_2", v3(67_300_000, 0, -19_845_000)),
    ] {
        let node = copy
            .tree()
            .node(copy.tree().handle(c.parts[name]).unwrap())
            .unwrap();
        assert_eq!(
            node.place().unwrap().position,
            at,
            "original competing stock: {name}"
        );
    }
    // Measured preselection feet become ordinary authored Walk goals, without restoring claims.
    for (hand, at) in c.hands.iter_mut().zip([
        v3(64_027_736, 0, -24_299_718),
        v3(63_735_717, 0, -26_061_039),
        v3(65_118_334, 0, -24_590_595),
        v3(66_025_667, 0, -26_305_406),
    ]) {
        let moved = hand.act(
            "eden:walk",
            c.w.ground,
            BTreeMap::from([(1, Value::Array(vec![int(at.x), int(at.y), int(at.z)]))]),
        );
        assert_eq!(moved.kind, 1, "authored prejoin setup Walk: {moved:?}");
        assert_eq!(hand.sequence, 1, "one visible setup command before joining");
        eprintln!(
            "sheet competition setup Walk: requested {at:?}; actual {:?}",
            stand_now(&c.w, hand.soul, hand.soul)
        );
    }
    c.join_after_setup_walks();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    // Keep the native physical audit's exact failure, but establish the competing selection
    // before classifying this authored reduction as the full-run sheet counterexample.
    let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        assert!(high_first_observe_until(&c, 90, true, Some(LOOSE), false, Some(13)).is_none());
    }));
    let first = c
        .places
        .iter()
        .find(|p| p.name == "sheet_1_1")
        .unwrap()
        .number;
    let second = c
        .places
        .iter()
        .find(|p| p.name == "sheet_1_2")
        .unwrap()
        .number;
    let (end, _) = served_copy(&c.w);
    let mut selected_copy = replica::apply::Replica::start(end.header().stored()).unwrap();
    let mut competing_selection = false;
    for record in sim::log::recover(&std::fs::read(c.w.dir.join("log")).unwrap())
        .unwrap()
        .records
    {
        if sim::recorder::is_input(&record) {
            continue;
        }
        let part = replica::effects::Part::read(&record).unwrap();
        selected_copy.apply(&part).unwrap();
        if worldd::assembly::in_slot(selected_copy.tree(), c.site, first)
            == Some(c.parts["sheet_1_2"])
            && worldd::assembly::in_slot(selected_copy.tree(), c.site, second).is_none()
        {
            for event in part.effects.iter().flat_map(|e| e.events.iter().flatten()) {
                if event.name.as_str() == grips::GRIPS {
                    let h = Holds::read(&Value::Map(event.fields.clone())).unwrap();
                    if h.phase != grips::RELEASED && h.load == c.parts["sheet_2_1"] {
                        competing_selection = true;
                    }
                }
            }
        }
    }
    assert!(
        competing_selection,
        "setup reduction did not reproduce the original second-target selection of future sheet_2_1"
    );
    eprintln!(
        "sheet competition matched: sheet_1_2 seated first; future sheet_2_1 selected for second target"
    );
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 2));
    if let Err(failure) = outcome {
        std::panic::resume_unwind(failure);
    }
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// Separate authored-recipe expectation; the original competition counterexample stays intact.
/// Unchanged-staging native RED is retained at e63bf9aaa; only two future-sheet x fields change.
#[test]
fn a1_v1_two_sheets_with_authored_future_sheet_candidate_after_setup_walks_and_four_joins() {
    use super::*;
    use sim::activity::carry::grips::{self, Holds};
    const LOOSE: &[&str] = &[
        "sheet_1_1",
        "sheet_1_2",
        "frame_3",
        "beam_2_high_l",
        "beam_2_high_r",
        "beam_2_low_l",
        "beam_2_low_r",
        "joist_2_1",
        "joist_2_2",
        "joist_2_3",
        "joist_2_4",
        "joist_2_5",
        "sheet_2_1",
        "sheet_2_2",
    ];
    let mut c = super::member_steps::Case::exact_plan_loose_with_preparation(
        "ms-v1-sh4p",
        include_str!("member_bay_two_bays_v1.json"),
        include_str!("member_bay_preparation_future_sheets_v1.json"),
        LOOSE,
        4,
    );
    assert_eq!(c.places.len(), 25);
    assert_eq!(c.parts.len(), 25);
    let (copy, _) = served_copy(&c.w);
    for p in &c.places {
        assert_eq!(
            worldd::assembly::in_slot(copy.tree(), c.site, p.number),
            (!LOOSE.contains(&p.name.as_str())).then_some(c.parts[&p.name]),
            "only the first eleven authored parts start seated: {}",
            p.name
        );
        if LOOSE.contains(&p.name.as_str()) {
            let node = copy
                .tree()
                .node(copy.tree().handle(c.parts[&p.name]).unwrap())
                .unwrap();
            assert_eq!(node.parent(), Some(c.w.ground));
            assert!(matches!(node.place().unwrap().support,
                Support::Surface { surface, height: 0 } if surface == c.w.ground));
        }
    }
    for (name, at) in [
        ("sheet_1_1", v3(69_300_000, 0, -27_660_000)),
        ("sheet_1_2", v3(62_500_000, 0, -24_841_000)),
        ("sheet_2_1", v3(69_300_000, 0, -19_864_000)),
        ("sheet_2_2", v3(72_500_000, 0, -19_845_000)),
    ] {
        let node = copy
            .tree()
            .node(copy.tree().handle(c.parts[name]).unwrap())
            .unwrap();
        assert_eq!(
            node.place().unwrap().position,
            at,
            "original competing stock: {name}"
        );
    }
    // Measured preselection feet become ordinary authored Walk goals, without restoring claims.
    for (hand, at) in c.hands.iter_mut().zip([
        v3(64_027_736, 0, -24_299_718),
        v3(63_735_717, 0, -26_061_039),
        v3(65_118_334, 0, -24_590_595),
        v3(66_025_667, 0, -26_305_406),
    ]) {
        let moved = hand.act(
            "eden:walk",
            c.w.ground,
            BTreeMap::from([(1, Value::Array(vec![int(at.x), int(at.y), int(at.z)]))]),
        );
        assert_eq!(moved.kind, 1, "authored prejoin setup Walk: {moved:?}");
        assert_eq!(hand.sequence, 1, "one visible setup command before joining");
        eprintln!(
            "sheet competition setup Walk: requested {at:?}; actual {:?}",
            stand_now(&c.w, hand.soul, hand.soul)
        );
    }
    c.join_after_setup_walks();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    assert!(high_first_observe_until(&c, 90, true, Some(LOOSE), false, Some(13)).is_none());
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 2));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    let (end, _) = served_copy(&c.w);
    let tree = end.tree();
    assert_eq!(
        c.places
            .iter()
            .filter(|p| worldd::assembly::in_slot(tree, c.site, p.number).is_some())
            .count(),
        13,
        "exactly the first bay's thirteen actual seats"
    );
    for p in &c.places {
        let expected = match p.name.as_str() {
            "sheet_1_1" => Some(c.parts["sheet_1_2"]),
            "sheet_1_2" => Some(c.parts["sheet_1_1"]),
            name if !LOOSE.contains(&name) => Some(c.parts[name]),
            _ => None,
        };
        assert_eq!(
            worldd::assembly::in_slot(tree, c.site, p.number),
            expected,
            "remaining first-bay sheet fills the second target; future stocks do not substitute: {}",
            p.name
        );
        let node = tree.node(tree.handle(c.parts[&p.name]).unwrap()).unwrap();
        assert_eq!(replica::world_model::plain(node.kind().as_str()), p.kind);
    }
    let structure =
        sim::structure::Structure::from_entries(&json::Value::Obj(seeded_entries(&c.w)));
    let plan_node = tree.node(tree.handle(c.site).unwrap()).unwrap();
    let plan = plan_node.kind().as_str();
    for p in c.places.iter().take(13) {
        let stock = worldd::assembly::in_slot(tree, c.site, p.number).unwrap();
        for other in structure.plan_joins(plan, p.number) {
            if let Some(other) = worldd::assembly::in_slot(tree, c.site, other) {
                assert!(
                    tree.links_at(stock)
                        .iter()
                        .any(|link| tree.ty(link).as_str() == "mars:joint" && link.other == other),
                    "all authored joints retain their actual materials: {}",
                    p.name
                );
            }
        }
    }
    for record in sim::log::recover(&std::fs::read(c.w.dir.join("log")).unwrap())
        .unwrap()
        .records
    {
        if sim::recorder::is_input(&record) {
            continue;
        }
        let part = replica::effects::Part::read(&record).unwrap();
        for event in part.effects.iter().flat_map(|e| e.events.iter().flatten()) {
            if event.name.as_str() == grips::GRIPS {
                let held = Holds::read(&Value::Map(event.fields.clone())).unwrap();
                assert!(
                    held.phase == grips::RELEASED
                        || ![c.parts["sheet_2_1"], c.parts["sheet_2_2"]].contains(&held.load),
                    "the positive recipe must not select a future sheet for the first bay"
                );
            }
        }
    }
    c.replay();
}

/// Manual native-pickup differential only: this is not a join-only six-place or twenty-five-place build.
#[test]
fn a1_v1_sixth_beam_east_stock_native_pickup_diagnostic() {
    use super::*;
    use replica::effects::{Part, read_id};
    use sim::activity::carry::{
        F_GOAL, F_LOAD,
        grips::{GRIPS, Holds, RELEASED},
    };
    let mut c = super::member_steps::Case::exact_plan_with_preparation(
        "ms-v1-east-six",
        include_str!("member_bay_two_bays_v1.json"),
        include_str!("member_bay_preparation_two_bays_v1.json"),
        4,
    );
    assert_eq!(c.parts.len(), 25);
    c.join();
    let original_joins = c.joins.clone();
    let (parent, code, reason) = high_first_observe(&c, 90, true, None, true).unwrap();
    assert_eq!(code, "part.out-of-reach");
    assert!(reason.contains("no place beside it is clear to feed it from"));
    eprintln!("original western sixth-stock refusal: {code}: {reason}");
    let (copy, _) = served_copy(&c.w);
    let tree = copy.tree();
    let first: Vec<_> = c
        .places
        .iter()
        .take(5)
        .map(|p| {
            (
                p.number,
                worldd::assembly::in_slot(tree, c.site, p.number).unwrap(),
            )
        })
        .collect();
    assert!(worldd::assembly::in_slot(tree, c.site, 6).is_none());
    let mut latest = BTreeMap::new();
    for event in logged(&c.w)
        .iter()
        .flat_map(|p| &p.effects)
        .flat_map(|e| e.events.iter().flatten())
    {
        if event.name.as_str() == GRIPS {
            latest.insert(
                read_id(&event.fields[&1]).unwrap(),
                Holds::read(&Value::Map(event.fields.clone())).unwrap(),
            );
        }
    }
    let west = c.parts["beam_2_low_l"];
    let (working, held) = latest
        .iter()
        .find(|(_, h)| h.load == west && h.phase != RELEASED)
        .unwrap();
    let working = *working;
    let activity = tree.node(tree.handle(working).unwrap()).unwrap();
    assert_eq!(
        activity
            .fields()
            .get(&worldd::engine::steps::F_MEMBER_ACTIVITY),
        Some(&parent.to_value())
    );
    assert_eq!(
        activity.fields().get(&F_GOAL),
        Some(&Value::Array(vec![c.site.to_value(), Value::Uint(6)]))
    );
    assert_eq!(
        activity.fields().get(&F_LOAD),
        Some(&Value::Array(Vec::new()))
    );
    // F_LOAD is a queued hint, cleared after actual Take; native material and contacts own the held identity.
    let western = tree.node(tree.handle(west).unwrap()).unwrap();
    assert_eq!(western.parent(), Some(working));
    assert_eq!(western.slot(), Some(sim::activity::carry::SLOT));
    assert_eq!(western.place().unwrap().support, Support::Slot);
    assert_eq!(held.load, west);
    assert_eq!(held.phase, sim::activity::carry::grips::CARRY);
    let workers: Vec<_> = held
        .holds
        .iter()
        .map(|hold| {
            c.hands
                .iter()
                .position(|h| body_of(&c.w, h.soul) == hold.body)
                .unwrap()
        })
        .collect();
    assert_eq!(workers.len(), 2);
    assert_ne!(workers[0], workers[1]);
    let retained: Vec<_> = c
        .hands
        .iter()
        .enumerate()
        .filter(|(i, _)| !workers.contains(i))
        .map(|(_, hand)| body_of(&c.w, hand.soul))
        .collect();
    assert_eq!(retained.len(), 2);
    let boundary = tree.next();
    // Only the actual working members withdraw. The two actual frame holders keep their original authority.
    for i in &workers {
        c.hands[*i].send("activity:leave", parent, BTreeMap::new());
    }
    for i in &workers {
        let got = socket_end(&mut c.hands[*i].s);
        assert_eq!(got.kind, 1, "original working-member Leave: {got:?}");
    }
    let (copy, _) = served_copy(&c.w);
    let tree = copy.tree();
    let western = tree.node(tree.handle(west).unwrap()).unwrap();
    assert_eq!(western.parent(), Some(c.w.ground));
    assert!(
        matches!(western.place().unwrap().support, Support::Surface { surface, height: 0 } if surface == c.w.ground)
    );
    for i in &workers {
        let body = body_of(&c.w, c.hands[*i].soul);
        assert!(
            !tree
                .links_at(body)
                .iter()
                .any(|l| tree.ty(l).as_str() == replica::activity::MEMBER
                    && (l.other == parent || l.other == working))
        );
    }
    for body in &retained {
        assert!(
            tree.links_at(*body)
                .iter()
                .any(|l| tree.ty(l).as_str() == replica::activity::MEMBER && l.other == parent)
        );
    }
    let east = c.parts["beam_1_high_r"];
    let node = tree.node(tree.handle(east).unwrap()).unwrap();
    assert_eq!(
        node.parent(),
        Some(c.w.ground),
        "the actual remaining east stock stays loose"
    );
    let actual = sim::ground::scene::xform_to(
        tree,
        tree.handle(east).unwrap(),
        tree.handle(c.w.ground).unwrap(),
    )
    .unwrap();
    let entries = json::Value::Obj(seeded_entries(&c.w));
    let entry = entries.get("mars:deck_beam").unwrap();
    let distance = |name: &str| {
        let field = entry.get("state").unwrap().get(name).unwrap();
        assert_eq!(field.get("type").and_then(json::Value::str), Some("int"));
        assert_eq!(field.get("unit").and_then(json::Value::str), Some("mm"));
        let json::Value::Int(value) = field.get("default").unwrap() else {
            panic!("authored carrier station distance")
        };
        i64::try_from(*value).unwrap().checked_mul(1000).unwrap()
    };
    let stand = distance("member_stand_mm");
    let across = distance("member_across_mm");
    let load = sim::activity::carry::Load::of(entry).unwrap();
    let axis = load
        .lies_along(actual.rot)
        .unwrap()
        .expect("actual loose beam lies along the ground");
    let middle = actual.point(load.middle).unwrap();
    // The same nonstanding front/+across and back/-across stations as native take_places.
    for (i, station) in workers.iter().zip([[stand, across], [-stand, -across]]) {
        let along = sim::activity::carry::Load::stand_at([0, 0], axis, [station[0], 0]);
        let across = sim::activity::carry::Load::stand_at([0, 0], axis, [0, station[1]]);
        let station = v3(middle.x, 0, middle.z)
            .plus(v3(along[0], 0, along[1]))
            .and_then(|p| p.plus(v3(across[0], 0, across[1])))
            .unwrap();
        c.hands[*i].walk_to(c.w.ground, station);
    }
    for i in &workers {
        let got = socket_end(&mut c.hands[*i].s);
        assert_eq!(got.kind, 1, "native approach to east stock: {got:?}");
    }
    let [a, b]: [usize; 2] = workers.as_slice().try_into().unwrap();
    let other = body_of(&c.w, c.hands[b].soul);
    let got = c.hands[a].act(
        "activity:offer",
        c.w.ground,
        BTreeMap::from([
            (1, pinned_activity(&c.w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![other.to_value()])),
        ]),
    );
    assert_eq!(got.kind, 1, "ordinary native crew offered: {got:?}");
    let ordinary = created_by(&c.w, &got.entries, "mars:carry_activity@");
    let got = c.hands[b].act("activity:accept", ordinary, BTreeMap::new());
    assert_eq!(got.kind, 1, "ordinary native partner accepts: {got:?}");
    let take = c.hands[a].act(
        "part:take",
        ordinary,
        BTreeMap::from([(1, east.to_value())]),
    );
    eprintln!("actual east stock Take: {take:?}");
    let mut failed = (take.kind != 1).then(|| format!("native east Take: {take:?}"));
    if failed.is_none() {
        grips_said(&c.w, ordinary, |phase, bodies| {
            phase == sim::activity::carry::grips::CARRY && bodies.len() == 2
        });
        let (copy, _) = served_copy(&c.w);
        let held = copy.tree().node(copy.tree().handle(east).unwrap()).unwrap();
        assert_eq!(held.parent(), Some(ordinary));
        assert_eq!(held.place().unwrap().support, Support::Slot);
        assert!(
            !copy
                .tree()
                .node(copy.tree().handle(ordinary).unwrap())
                .unwrap()
                .fields()
                .contains_key(&worldd::engine::steps::F_MEMBER_ACTIVITY)
        );
        let put = c.hands[a].act(
            "part:put",
            ordinary,
            BTreeMap::from([(1, c.site.to_value()), (2, Value::Uint(6))]),
        );
        eprintln!("actual east stock unchanged slot-six Put: {put:?}");
        if put.kind != 1 {
            failed = Some(format!("native east Put: {put:?}"));
        } else {
            let (copy, _) = served_copy(&c.w);
            assert_eq!(
                worldd::assembly::in_slot(copy.tree(), c.site, 6),
                Some(east)
            );
            assert_eq!(
                copy.tree()
                    .node(copy.tree().handle(east).unwrap())
                    .unwrap()
                    .place()
                    .unwrap()
                    .support,
                Support::Slot
            );
        }
    }
    for i in &workers {
        c.hands[*i].send("activity:leave", ordinary, BTreeMap::new());
    }
    for i in &workers {
        let got = socket_end(&mut c.hands[*i].s);
        assert_eq!(got.kind, 1, "ordinary diagnostic cleanup: {got:?}");
    }
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    // Continuous post-prefix admission/support/material/contact audit, including the real western lowering.
    let (end, _) = served_copy(&c.w);
    let structure = sim::structure::Structure::from_entries(&entries);
    let mut replay = replica::apply::Replica::start(end.header().stored()).unwrap();
    let mut bodies = BTreeMap::new();
    let mut holds = BTreeMap::new();
    let parts: Vec<_> = sim::log::recover(&std::fs::read(c.w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|bytes| !sim::recorder::is_input(bytes))
        .map(|bytes| Part::read(&bytes).unwrap())
        .collect();
    let mut boundary_reached = false;
    for (record, part) in parts.iter().enumerate() {
        if record > 0 {
            structure.check(replay.tree(), &part.effects).unwrap();
        }
        replay.apply(part).unwrap();
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                bodies.insert(body, pose);
            }
        }
        for event in part.effects.iter().flat_map(|e| e.events.iter().flatten()) {
            if event.name.as_str() == GRIPS {
                holds.insert(
                    read_id(&event.fields[&1]).unwrap(),
                    Holds::read(&Value::Map(event.fields.clone())).unwrap(),
                );
            }
        }
        // `boundary` is the first uncommitted sequence; retain this phase across body-only Parts.
        boundary_reached |= replay.tree().next() >= boundary;
        if !boundary_reached {
            continue;
        }
        let tree = replay.tree();
        for p in &c.places {
            let node = tree.node(tree.handle(c.parts[&p.name]).unwrap()).unwrap();
            assert_eq!(replica::world_model::plain(node.kind().as_str()), p.kind);
        }
        for (slot, stock) in &first {
            assert_eq!(worldd::assembly::in_slot(tree, c.site, *slot), Some(*stock));
            for other in structure.plan_joins(
                tree.node(tree.handle(c.site).unwrap())
                    .unwrap()
                    .kind()
                    .as_str(),
                *slot,
            ) {
                if let Some(other) = worldd::assembly::in_slot(tree, c.site, other) {
                    assert!(
                        tree.links_at(*stock)
                            .iter()
                            .any(|l| tree.ty(l).as_str() == "mars:joint" && l.other == other)
                    );
                }
            }
        }
        for (crew, held) in &holds {
            if held.phase == RELEASED || held.holds.is_empty() {
                continue;
            }
            let Some(node) = tree.handle(held.load).and_then(|h| tree.node(h)) else {
                panic!("original material retained")
            };
            let Some(activity) = tree.handle(*crew).and_then(|h| tree.node(h)) else {
                continue;
            };
            if node.parent() != Some(*crew) && activity.parent() != Some(held.load) {
                continue;
            }
            let material = if node.parent() == Some(*crew) {
                assert_eq!(node.slot(), Some(sim::activity::carry::SLOT));
                let held = node.place().expect("actual carried load placement");
                assert_eq!(held.support, Support::Slot);
                let crew_pose = sim::ground::scene::xform_to(
                    tree,
                    tree.handle(*crew).unwrap(),
                    tree.handle(c.w.ground).unwrap(),
                )
                .unwrap();
                sim::ground::scene::Xform {
                    pos: crew_pose.point(held.position).unwrap(),
                    rot: crew_pose.rot.then(held.orientation).unwrap(),
                }
            } else {
                assert_eq!(
                    node.parent(),
                    Some(c.site),
                    "direct transform is only for actually seated material"
                );
                assert!(node.slot().is_some());
                assert_eq!(node.place().unwrap().support, Support::Slot);
                sim::ground::scene::xform_to(
                    tree,
                    tree.handle(held.load).unwrap(),
                    tree.handle(c.w.ground).unwrap(),
                )
                .unwrap()
            };
            for hold in &held.holds {
                let feet = bodies[&hold.body];
                assert!(matches!(feet.support,
                    Support::Surface { surface, height: 0 } if surface == c.w.ground));
                assert_eq!(feet.frame.node, c.w.ground);
                assert_eq!(feet.frame.slot, None);
                assert!(
                    tree.links_at(hold.body)
                        .iter()
                        .any(|l| tree.ty(l).as_str() == replica::activity::MEMBER
                            && l.other == *crew)
                );
                worldd::assembly::out_of_reach(
                    &[worldd::assembly::Carrier {
                        body: hold.body,
                        feet: feet.position,
                        reach: 2_060_000,
                        grip: hold.middle(),
                        hands: Some(hold.hands),
                    }],
                    (material.pos, material.rot),
                )
                .unwrap();
            }
        }
        let braced = structure.braced(tree, c.site).unwrap();
        for (slot, stock) in first.iter().take(2) {
            assert!(
                braced.contains(slot)
                    || holds.iter().any(|(crew, held)| held.load == *stock
                        && held.phase != RELEASED
                        && !held.holds.is_empty()
                        && tree
                            .handle(*crew)
                            .and_then(|h| tree.node(h))
                            .is_some_and(|n| n.parent() == Some(*stock))
                        && held.holds.iter().all(|h| retained.contains(&h.body))),
                "each unbraced frame retains its original real holder"
            );
        }
        if let Some(stock) = worldd::assembly::in_slot(tree, c.site, 6) {
            assert_eq!(
                stock, east,
                "only the explicit eastern stock can occupy the diagnostic seat"
            );
            for other in structure.plan_joins(
                tree.node(tree.handle(c.site).unwrap())
                    .unwrap()
                    .kind()
                    .as_str(),
                6,
            ) {
                let other = worldd::assembly::in_slot(tree, c.site, other).unwrap();
                assert!(
                    tree.links_at(stock)
                        .iter()
                        .any(|l| tree.ty(l).as_str() == "mars:joint" && l.other == other)
                );
            }
        }
        for body in &retained {
            assert!(
                tree.links_at(*body)
                    .iter()
                    .any(|l| tree.ty(l).as_str() == replica::activity::MEMBER && l.other == parent)
            );
        }
    }
    assert!(
        boundary_reached,
        "native withdrawal advances past the captured prefix"
    );
    assert_eq!(c.joins, original_joins);
    for (i, hand) in c.hands.iter().enumerate() {
        if !workers.contains(&i) {
            assert_eq!(hand.sequence, 1, "frame holder sent only its original join");
        }
    }
    c.replay();
    assert!(
        failed.is_none(),
        "first actual eastern candidate failure: {failed:?}"
    );
}

/// A separate authored preparation candidate; native pickup and seating remain decisive.
#[test]
fn a1_v1_last_sheet_with_near_preparation_after_four_joins() {
    const PLAN: &str = include_str!("member_bay_single_high_first_v1.json");
    const ORIGINAL: &str = include_str!("member_bay_preparation_high_left_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_last_sheet_v1.json");
    assert_eq!(
        PREPARATION,
        ORIGINAL.replacen(
            "\"at\":[-0.9000000000000004,0,10.307]",
            "\"at\":[1.5,0,9.107]",
            1
        ),
        "only the final-sheet stock staging changes"
    );
    last_sheet_with_preparation("ms-v1-last-near", PLAN, PREPARATION);
}

/// New authored operation acceptance, not the saved west-sheet retake or full-build stock selection.
/// Twelve connected parts are static creator setup; only the final operation is executed here.
#[test]
fn a1_v1_last_sheet_with_east_preparation_after_setup_walks_and_four_joins() {
    use super::*;
    use sim::activity::carry::Load;
    const PLAN: &str = include_str!("member_bay_single_high_first_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_east_final_sheet_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "e819b101f1643f745b58410aba02897f6fb96dfcf716209a58e871d4430df66e",
        "exact Task 4 east-sheet candidate bytes"
    );
    let mut expected =
        json::parse(include_str!("member_bay_preparation_west_staging_v1.json")).unwrap();
    let json::Value::Arr(rows) = &mut expected else {
        panic!("preparation array")
    };
    let row = rows
        .iter_mut()
        .find(|row| row.get("place").and_then(json::Value::str) == Some("sheet_1_2"))
        .unwrap();
    let json::Value::Obj(fields) = row else {
        panic!("preparation row")
    };
    let json::Value::Obj(op) = &mut fields.iter_mut().find(|(key, _)| key == "op").unwrap().1
    else {
        panic!("placement")
    };
    op.iter_mut().find(|(key, _)| key == "at").unwrap().1 = json::parse("[11.5,0,11.207]").unwrap();
    assert_eq!(
        json::parse(PREPARATION).unwrap(),
        expected,
        "only the final stock's authored position changes"
    );

    let mut c = super::member_steps::Case::exact_plan_one_with_preparation(
        "ms-v1-last-east",
        PLAN,
        PREPARATION,
        "sheet_1_2",
        4,
    );
    assert_eq!(c.places.len(), 13);
    assert_eq!(c.parts.len(), 13);
    let (initial, _) = served_copy(&c.w);
    let tree = initial.tree();
    let entries = json::Value::Obj(seeded_entries(&c.w));
    let structure = sim::structure::Structure::from_entries(&entries);
    let plan_node = tree.node(tree.handle(c.site).unwrap()).unwrap();
    let plan_kind = plan_node.kind().as_str();
    let mut seated = 0;
    for place in &c.places {
        let actual = worldd::assembly::in_slot(tree, c.site, place.number);
        assert_eq!(
            actual,
            (place.name != "sheet_1_2").then_some(c.parts[&place.name])
        );
        let Some(stock) = actual else { continue };
        seated += 1;
        assert_eq!(
            tree.node(tree.handle(stock).unwrap())
                .unwrap()
                .place()
                .unwrap()
                .support,
            Support::Slot
        );
        for other in structure.plan_joins(plan_kind, place.number) {
            if let Some(other) = worldd::assembly::in_slot(tree, c.site, other) {
                assert!(
                    tree.links_at(stock)
                        .iter()
                        .any(|link| tree.ty(link).as_str() == "mars:joint" && link.other == other),
                    "static support has its actual authored joint: {}",
                    place.name
                );
            }
        }
    }
    assert_eq!(seated, 12);
    let stock = c.parts["sheet_1_2"];
    let material = tree.node(tree.handle(stock).unwrap()).unwrap();
    assert_eq!(material.parent(), Some(c.w.ground));
    assert!(matches!(material.place().unwrap().support,
        Support::Surface { surface, height: 0 } if surface == c.w.ground));
    let actual = sim::ground::scene::xform_to(
        tree,
        tree.handle(stock).unwrap(),
        tree.handle(c.w.ground).unwrap(),
    )
    .unwrap();
    assert_eq!(
        (actual.pos, actual.rot),
        preparation_at(PREPARATION, "sheet_1_2", "mars:plywood_sheet")
    );
    let entry = entries.get("mars:plywood_sheet").unwrap();
    let distance = |name: &str, absent: Option<i64>| {
        let Some(field) = entry.get("state").unwrap().get(name) else {
            return absent.expect("kind-authored standing distance");
        };
        assert_eq!(field.get("type").and_then(json::Value::str), Some("int"));
        assert_eq!(field.get("unit").and_then(json::Value::str), Some("mm"));
        let json::Value::Int(value) = field.get("default").unwrap() else {
            panic!("standing distance")
        };
        i64::try_from(*value).unwrap().checked_mul(1000).unwrap()
    };
    let stand = distance("member_stand_mm", None);
    let across = distance("member_across_mm", Some(0));
    let load = Load::of(entry).unwrap();
    let axis = load
        .lies_along(actual.rot)
        .unwrap()
        .expect("flat authored stock");
    let middle = actual.point(load.middle).unwrap();
    let stations = [[stand, across], [-stand, -across]].map(|station| {
        let along = Load::stand_at([0, 0], axis, [station[0], 0]);
        let across = Load::stand_at([0, 0], axis, [0, station[1]]);
        v3(middle.x, 0, middle.z)
            .plus(v3(along[0], 0, along[1]))
            .and_then(|p| p.plus(v3(across[0], 0, across[1])))
            .unwrap()
    });
    // The idle original members wait north, clear of the westward/southward working approach.
    for (hand, at) in c.hands.iter_mut().zip(stations.into_iter().chain([
        v3(middle.x - 500_000, 0, middle.z + 2_000_000),
        v3(middle.x + 500_000, 0, middle.z + 2_000_000),
    ])) {
        let moved = hand.act(
            "eden:walk",
            c.w.ground,
            BTreeMap::from([(1, Value::Array(vec![int(at.x), int(at.y), int(at.z)]))]),
        );
        assert_eq!(moved.kind, 1, "east-sheet prejoin Walk: {moved:?}");
        walked(&c.w, hand.soul, &moved, at, "east-sheet prejoin Walk");
        settled(&c.w, hand.soul, at, "east-sheet prejoin Walk");
        still(&c.w, hand.soul);
        assert_eq!(hand.sequence, 1);
    }
    c.join_after_setup_walks();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    // Replays every Part: real Take/lift clearance, ground-supported contacts,
    // original join authority, material identities and all three final native joints.
    high_first_audit_from(&c, 90, true, Some(&["sheet_1_2"]));
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|hand| hand.sequence == 2));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    let parts = feed_restart_parts(&c);
    let mut phases = std::collections::BTreeSet::new();
    let mut crews = std::collections::BTreeSet::new();
    let mut authorized_lifts = std::collections::BTreeSet::new();
    for effect in parts.iter().flat_map(|part| &part.effects) {
        for event in effect.events.iter().flatten() {
            if event.name.as_str() != "souls:carry-track"
                || event.fields.get(&2) != Some(&stock.to_value())
            {
                continue;
            }
            let crew = replica::effects::read_id(event.fields.get(&1).unwrap()).unwrap();
            let Some(Value::Text(phase)) = event.fields.get(&3) else {
                panic!("native sheet track names its phase")
            };
            if phase.as_str() == "souls:lifted" {
                // The native clock completes an already authorized lift; it does not initiate a move.
                assert_eq!(effect.envelope.cause, replica::effects::Cause::World);
                assert_eq!(effect.envelope.actor, replica::effects::Actor::World);
                assert!(
                    authorized_lifts.contains(&crew),
                    "timed completion follows this crew's original-join lift of this stock"
                );
            } else {
                let replica::effects::Cause::Intent(join) = effect.envelope.cause else {
                    panic!("sheet movement has original join authority")
                };
                assert!(joins.values().any(|original| *original == join));
                if phase.as_str() == "souls:lift" {
                    authorized_lifts.insert(crew);
                }
            }
            crews.insert(crew);
            phases.insert(phase.as_str().to_owned());
        }
    }
    assert!(
        phases.contains("souls:lift") && phases.contains("souls:fit"),
        "actual Take and fit tracks precede the final seat"
    );
    let mut horizontal = std::collections::BTreeSet::new();
    for effect in parts.iter().flat_map(|part| &part.effects) {
        if let replica::effects::Body::Changes(changes) = &effect.body {
            for change in changes {
                if let replica::effects::Change::Motion(motion) = &change.change
                    && crews.contains(&motion.node)
                {
                    horizontal.insert((motion.pose.position.x, motion.pose.position.z));
                }
            }
        }
    }
    assert!(
        horizontal.len() > 1,
        "native crew actually carries the sheet horizontally"
    );
    let (complete, _) = served_copy(&c.w);
    let target = c
        .places
        .iter()
        .find(|place| place.name == "sheet_1_2")
        .unwrap();
    assert_eq!(
        worldd::assembly::in_slot(complete.tree(), c.site, target.number),
        Some(stock)
    );
    c.replay();
}

fn last_sheet_with_preparation(tag: &str, plan: &str, preparation: &str) {
    use super::*;
    let mut c = super::member_steps::Case::exact_plan_one_with_preparation(
        tag,
        plan,
        preparation,
        "sheet_1_2",
        4,
    );
    assert_eq!(c.places.len(), 13);
    assert_eq!(c.parts.len(), 13);
    let (copy, _) = served_copy(&c.w);
    for p in &c.places {
        assert_eq!(
            worldd::assembly::in_slot(copy.tree(), c.site, p.number),
            (p.name != "sheet_1_2").then_some(c.parts[&p.name]),
            "exact authored static fixture: {}",
            p.name
        );
    }
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit_from(&c, 90, true, Some(&["sheet_1_2"]));
    let (copy, _) = served_copy(&c.w);
    let target = c.places.iter().find(|p| p.name == "sheet_1_2").unwrap();
    assert_eq!(
        worldd::assembly::in_slot(copy.tree(), c.site, target.number),
        Some(c.parts["sheet_1_2"]),
        "final seat uses the exact loose stock"
    );
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// Two-sheet reduction of the full 12/13 stock-selection counterexample at 8ea528fa4.
/// Eleven supported parts start seated; both sheet stocks stay loose and world-selected.
#[test]
fn a1_v1_two_sheets_with_near_final_preparation_after_four_joins() {
    const PLAN: &str = include_str!("member_bay_single_high_first_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_last_sheet_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "2976fdc72b4671fbe7da0a79ea75bc10af0a6ed1602027ca95ed7f66c5f4ce4f"
    );
    two_sheets_with_preparation("ms-v1-two-sheets", PLAN, PREPARATION);
}

/// Separate supported-site recipe: both loose sheets start west of the bay.
/// The original full thirteen-place RED and its two-sheet controls remain unchanged.
#[test]
fn a1_v1_two_sheets_with_west_stock_staging_after_four_joins() {
    use super::*;
    const PLAN: &str = include_str!("member_bay_single_high_first_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_west_staging_v1.json");
    const LOOSE: &[&str] = &["sheet_1_1", "sheet_1_2"];
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "f713a05ca2c3d8a95fb93636df695f8ad393e19d8b8f33135fee561010229cf5"
    );
    let mut c = super::member_steps::Case::exact_plan_loose_with_preparation(
        "ms-v1-west2",
        PLAN,
        PREPARATION,
        LOOSE,
        4,
    );
    assert_eq!(c.places.len(), 13);
    assert_eq!(c.parts.len(), 13);
    let (copy, _) = served_copy(&c.w);
    for p in &c.places {
        assert_eq!(
            worldd::assembly::in_slot(copy.tree(), c.site, p.number),
            (!LOOSE.contains(&p.name.as_str())).then_some(c.parts[&p.name]),
            "only the first eleven authored parts start seated: {}",
            p.name
        );
    }
    for (name, at) in [
        ("sheet_1_1", v3(62_500_000, 0, -24_600_000)),
        ("sheet_1_2", v3(62_500_000, 0, -23_300_000)),
    ] {
        let node = copy
            .tree()
            .node(copy.tree().handle(c.parts[name]).unwrap())
            .unwrap();
        let place = node.place().unwrap();
        assert_eq!(node.parent(), Some(c.w.ground));
        assert_eq!(place.position, at, "authored west stock: {name}");
        assert_eq!(place.orientation, Quat::IDENTITY);
        assert!(matches!(place.support,
            Support::Surface { surface, height: 0 } if surface == c.w.ground));
    }
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit_from(&c, 90, true, Some(LOOSE));
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    let (end, _) = served_copy(&c.w);
    let tree = end.tree();
    let mut seated_stocks = std::collections::BTreeSet::new();
    let structure =
        sim::structure::Structure::from_entries(&json::Value::Obj(seeded_entries(&c.w)));
    let plan_node = tree.node(tree.handle(c.site).unwrap()).unwrap();
    let plan = plan_node.kind().as_str();
    for p in &c.places {
        let stock = worldd::assembly::in_slot(tree, c.site, p.number).expect("every place filled");
        assert!(
            seated_stocks.insert(stock),
            "each place has a distinct original material"
        );
        let original = c
            .parts
            .iter()
            .find(|(_, id)| **id == stock)
            .expect("original stock")
            .0;
        let node = tree.node(tree.handle(stock).unwrap()).unwrap();
        assert_eq!(replica::world_model::plain(node.kind().as_str()), p.kind);
        if LOOSE.contains(&p.name.as_str()) {
            assert!(
                LOOSE.contains(&original.as_str()),
                "both sheets use the world-selected original sheet stocks"
            );
        } else {
            assert_eq!(stock, c.parts[&p.name], "authored supports stay in place");
        }
        for other in structure.plan_joins(plan, p.number) {
            let other = worldd::assembly::in_slot(tree, c.site, other).unwrap();
            assert!(
                tree.links_at(stock)
                    .iter()
                    .any(|link| tree.ty(link).as_str() == "mars:joint" && link.other == other),
                "every authored joint connects its actual materials: {}",
                p.name
            );
        }
    }
    assert_eq!(seated_stocks.len(), c.parts.len());
    c.replay();
}

fn two_sheets_with_preparation(tag: &str, plan: &str, preparation: &str) {
    use super::*;
    const LOOSE: &[&str] = &["sheet_1_1", "sheet_1_2"];
    let mut c = super::member_steps::Case::exact_plan_loose_with_preparation(
        tag,
        plan,
        preparation,
        LOOSE,
        4,
    );
    assert_eq!(c.places.len(), 13);
    assert_eq!(c.parts.len(), 13);
    let (copy, _) = served_copy(&c.w);
    for p in &c.places {
        assert_eq!(
            worldd::assembly::in_slot(copy.tree(), c.site, p.number),
            (!LOOSE.contains(&p.name.as_str())).then_some(c.parts[&p.name]),
            "exact authored static fixture: {}",
            p.name
        );
    }
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    high_first_audit_from(&c, 90, true, Some(LOOSE));
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// Regression for the original two-sheet approach's unannounced settled retry loop.
/// This fixture supplies native pickup/feed admission; no refusal is invented by the test.
#[test]
fn a1_v1_rejected_sheet_approach_publishes_its_native_reason() {
    const PLAN: &str = include_str!("member_bay_single_high_first_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_last_sheet_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "2976fdc72b4671fbe7da0a79ea75bc10af0a6ed1602027ca95ed7f66c5f4ce4f"
    );
    let mut c = super::member_steps::Case::exact_plan_loose_with_preparation(
        "ms-v1-put-wait",
        PLAN,
        PREPARATION,
        &["sheet_1_1", "sheet_1_2"],
        4,
    );
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    let (parent, code, reason) =
        high_first_observe(&c, 90, true, Some(&["sheet_1_1", "sheet_1_2"]), true)
            .expect("a failed native Put at its settled approach publishes a named wait");
    assert_eq!(code, "part.out-of-reach");
    assert!(!reason.is_empty());
    eprintln!("settled native Put refusal: {code}: {reason}");
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    all_parent_leaves_after_sheet_wait(&mut c, parent);
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// Isolated ordinary-command diagnostic, not a joined-build completion contract.
/// The exact offered-pose admission comparison remains unproved and deferred.
#[test]
fn a1_v1_ordinary_turn_at_the_rejected_sheet_approach() {
    use super::*;
    use replica::effects::{Body, Change, Part, read_id};
    use sim::activity::carry::grips::{GRIPS, Holds, RELEASED};
    const PLAN: &str = include_str!("member_bay_single_high_first_v1.json");
    const PREPARATION: &str = include_str!("member_bay_preparation_last_sheet_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "2976fdc72b4671fbe7da0a79ea75bc10af0a6ed1602027ca95ed7f66c5f4ce4f"
    );
    let mut c = super::member_steps::Case::exact_plan_loose_with_preparation(
        "ms-v1-turn-diag",
        PLAN,
        PREPARATION,
        &["sheet_1_1", "sheet_1_2"],
        4,
    );
    c.join();
    let (parent, code, reason) =
        high_first_observe(&c, 90, true, Some(&["sheet_1_1", "sheet_1_2"]), true)
            .expect("the original native Put refusal");
    assert_eq!(code, "part.out-of-reach");
    eprintln!("ordinary-Turn diagnostic original Put: {code}: {reason}");
    let log_path = c.w.dir.join("log");
    let parts = || {
        sim::log::recover(&std::fs::read(&log_path).unwrap())
            .unwrap()
            .records
            .into_iter()
            .filter(|r| !sim::recorder::is_input(r))
            .map(|r| Part::read(&r).unwrap())
            .collect::<Vec<_>>()
    };
    let mut holds = BTreeMap::new();
    for event in parts()
        .iter()
        .flat_map(|p| &p.effects)
        .flat_map(|e| e.events.iter().flatten())
    {
        if event.name.as_str() == GRIPS {
            holds.insert(
                read_id(event.fields.get(&1).unwrap()).unwrap(),
                Holds::read(&Value::Map(event.fields.clone())).unwrap(),
            );
        }
    }
    let (crew, held) = holds
        .iter()
        .find(|(_, h)| {
            h.phase != RELEASED
                && !h.holds.is_empty()
                && ["sheet_1_1", "sheet_1_2"]
                    .iter()
                    .any(|name| c.parts[*name] == h.load)
        })
        .expect("an actual supported sheet crew");
    let crew = *crew;
    let load = held.load;
    let leader_body = held.holds[0].body;
    let leader = c
        .hands
        .iter()
        .position(|h| body_of(&c.w, h.soul) == leader_body)
        .unwrap();
    let (copy, _) = served_copy(&c.w);
    let boundary = copy.tree().next();
    let before = sim::ground::scene::xform_to(
        copy.tree(),
        copy.tree().handle(crew).unwrap(),
        copy.tree().handle(c.w.ground).unwrap(),
    )
    .unwrap();
    let target = c
        .places
        .iter()
        .find(|p| p.name == "sheet_1_2")
        .unwrap()
        .number;
    eprintln!(
        "ordinary-Turn diagnostic starting crew pose: {:?} {:?}",
        before.pos, before.rot
    );
    // The offered +x approach has its back toward the slot; this is the native ordinary Turn verb.
    let turned = c.hands[leader].act(
        "carry:turn",
        crew,
        BTreeMap::from([(3, Value::Array(vec![int(1_000_000), int(0), int(0)]))]),
    );
    eprintln!("ordinary-Turn diagnostic Turn result: {turned:?}");
    assert!(matches!(turned.kind, 1 | 2));
    let mut outcome_boundary = None;
    if turned.kind == 2 {
        assert!(!turned.reason.is_empty() && !turned.detail.is_empty());
    } else {
        let start = Instant::now();
        let explicit = parts()
            .iter()
            .flat_map(|p| &p.effects)
            .find_map(|e| {
                if turned.entries.contains(&e.envelope.sequence)
                    && e.envelope.actor == replica::effects::Actor::Soul(c.hands[leader].soul)
                    && let replica::effects::Cause::Intent(id) = e.envelope.cause
                {
                    return Some(id);
                }
                None
            })
            .expect("the explicit Turn's real intent");
        let mut track_interval = None;
        loop {
            let mut through = 0;
            for part in parts() {
                for effect in part
                    .effects
                    .iter()
                    .filter(|e| e.envelope.sequence >= boundary)
                {
                    through = through.max(effect.envelope.at);
                    for event in effect.events.iter().flatten() {
                        if effect.envelope.cause == replica::effects::Cause::Intent(explicit)
                            && event.name.as_str() == "souls:carry-track"
                            && event.fields.get(&1) == Some(&crew.to_value())
                            && event.fields.get(&3)
                                == Some(&Value::Text(Name::new("souls:turn").unwrap()))
                            && let (Some(Value::Uint(begin)), Some(Value::Uint(end))) =
                                (event.fields.get(&4), event.fields.get(&5))
                        {
                            track_interval = Some((*begin as i64, *end as i64));
                        }
                    }
                }
            }
            if track_interval.is_some_and(|(_, end)| through > end) {
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "ordinary Turn publishes and executes its native interval"
            );
            // An unrelated refused request exposes the clock without moving anyone or changing memberships.
            let observer = (leader + 1) % c.hands.len();
            let got = c.hands[observer].act("test:clock-probe", c.w.ground, BTreeMap::new());
            assert_eq!(got.kind, 2);
            std::thread::sleep(Duration::from_millis(50));
        }
        let (turn_start, turn_end) = track_interval.unwrap();
        let after_parts = parts();
        let mut native_poses = Vec::new();
        for effect in after_parts
            .iter()
            .flat_map(|p| &p.effects)
            .filter(|e| e.envelope.sequence >= boundary)
        {
            if let Body::Changes(changes) = &effect.body {
                for change in changes {
                    if let Change::Motion(m) = &change.change
                        && m.node == crew
                        && m.at >= turn_start
                        && m.at <= turn_end
                    {
                        native_poses.push((m.at, m.pose.position, m.pose.orientation));
                    }
                }
            }
        }
        assert!(
            native_poses.iter().any(|(_, _, q)| *q != before.rot),
            "an admitted nonzero Turn must produce actual native load movement"
        );
        eprintln!("ordinary-Turn diagnostic native crew samples: {native_poses:?}");
        let (before_put, _) = served_copy(&c.w);
        eprintln!(
            "ordinary-Turn diagnostic auto-seated before explicit Put: {}",
            worldd::assembly::in_slot(before_put.tree(), c.site, target) == Some(load)
        );
        outcome_boundary = Some(before_put.tree().next());
        let put = c.hands[leader].act(
            "part:put",
            crew,
            BTreeMap::from([(1, c.site.to_value()), (2, Value::Uint(target))]),
        );
        assert!(matches!(put.kind, 1 | 2));
        eprintln!("ordinary-Turn diagnostic unchanged Put result: {put:?}");
        if put.kind == 2 {
            assert!(!put.reason.is_empty() && !put.detail.is_empty());
            if put.reason == "part.out-of-reach" {
                let (held, _) = served_copy(&c.w);
                assert_eq!(
                    held.tree()
                        .node(held.tree().handle(load).unwrap())
                        .unwrap()
                        .parent(),
                    Some(crew)
                );
                for h in &c.hands {
                    still(&c.w, h.soul);
                }
                outcome_boundary = None;
            }
        }
    }
    if let Some(after) = outcome_boundary {
        let start = Instant::now();
        loop {
            let (copy, _) = served_copy(&c.w);
            if worldd::assembly::in_slot(copy.tree(), c.site, target) == Some(load) {
                break;
            }
            let returned_wait = parts()
                .iter()
                .flat_map(|p| &p.effects)
                .filter(|e| e.envelope.sequence >= after)
                .flat_map(|e| e.events.iter().flatten())
                .any(|event| {
                    event.name.as_str() == "souls:member-waiting"
                        && event.fields.get(&1) == Some(&parent.to_value())
                        && event.fields.get(&2)
                            == Some(&Value::Bytes(b"part.out-of-reach".to_vec()))
                });
            if returned_wait {
                for h in &c.hands {
                    still(&c.w, h.soul);
                }
                break;
            }
            assert!(
                start.elapsed() < Duration::from_secs(90),
                "Put reaches native seating or a settled rejected return before cleanup"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let (copy, _) = served_copy(&c.w);
    let seated = worldd::assembly::in_slot(copy.tree(), c.site, target) == Some(load);
    eprintln!(
        "ordinary-Turn diagnostic target actually seated: {seated}; exact offered-pose comparison remains unproved"
    );
    if seated {
        for hand in &mut c.hands {
            let got = hand.act("activity:leave", parent, BTreeMap::new());
            assert_eq!(
                got.kind, 1,
                "ordinary diagnostic participant leaves: {got:?}"
            );
        }
    } else {
        all_parent_leaves_after_sheet_wait(&mut c, parent);
    }
    // Native admission executes collision checks; replay additionally keeps the existing support/material audit.
    let structure =
        sim::structure::Structure::from_entries(&json::Value::Obj(seeded_entries(&c.w)));
    let mut replay = replica::apply::Replica::start(copy.header().stored()).unwrap();
    for (record, part) in parts().iter().enumerate() {
        if record > 0 {
            structure.check(replay.tree(), &part.effects).unwrap();
        }
        replay.apply(part).unwrap();
    }
    for place in &c.places {
        let node = replay
            .tree()
            .node(
                replay
                    .tree()
                    .handle(c.parts[&place.name])
                    .expect("original stock retained"),
            )
            .unwrap();
        assert_eq!(
            replica::world_model::plain(node.kind().as_str()),
            place.kind
        );
    }
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// A real outsider blocks only the final follower station; no build command or extra join.
#[test]
fn a1_v1_precise_sheet_arrival_preserves_all_parent_leave_recovery() {
    use super::*;
    let mut c = super::member_steps::Case::exact_plan_loose_with_preparation(
        "ms-v1-ex-leave",
        include_str!("member_bay_single_high_first_v1.json"),
        include_str!("member_bay_preparation_last_sheet_v1.json"),
        &["sheet_1_1", "sheet_1_2"],
        4,
    );
    // Source-bound native target at marker 697: [66105000, 0, -23393000].
    // Actual follower there was [66120549, 0, -23416921]: initially >315 mm away.
    let outsider_at = c.setup_walk(v3(66_105_000, 0, -23_079_000));
    let target = v3(66_105_000, 0, -23_393_000);
    assert!(
        sim::spots::to_segment(outsider_at, target, target) < 315_000,
        "the actual supported Walk endpoint must block the precise target"
    );
    c.join();
    let (parent, crew, load, order) = observe_active_precise_sheet(&c, outsider_at);
    let (before, _) = served_copy(&c.w);
    let boundary = before.tree().next();
    let parts = feed_restart_parts(&c);
    let stopped_pose = parts
        .iter()
        .flat_map(|part| &part.effects)
        .filter(|effect| effect.envelope.sequence < boundary)
        .filter_map(|effect| match &effect.body {
            replica::effects::Body::Changes(changes) => Some(changes),
            _ => None,
        })
        .flatten()
        .filter_map(|change| match &change.change {
            replica::effects::Change::Motion(m) if m.node == crew => Some(m.pose),
            _ => None,
        })
        .next_back()
        .expect("actual durable carried crew pose before parent Leave");
    assert_eq!(
        stopped_pose.frame,
        replica::pose::Frame {
            node: c.w.ground,
            slot: None
        }
    );
    let quiet = all_parent_leaves_after_sheet_wait(&mut c, parent);
    audit_sheet_release(
        &c,
        &before,
        boundary,
        crew,
        load,
        stopped_pose,
        Some(parent),
    );
    c.setup_walk(v3(69_000_000, 0, -23_079_000));
    assert_precise_order_terminated(&c, order);
    assert!(
        logged(&c.w)
            .iter()
            .flat_map(|p| &p.effects)
            .filter(|e| e.envelope.sequence >= quiet)
            .flat_map(|e| e.events.iter().flatten())
            .all(|e| e.name.as_str() != "souls:member-step")
    );
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

#[test]
fn a1_v1_precise_sheet_arrival_recovers_after_restart() {
    use super::*;
    use replica::effects::Cause;
    let mut c = super::member_steps::Case::exact_plan_loose_with_preparation(
        "ms-v1-ex-boot",
        include_str!("member_bay_single_high_first_v1.json"),
        include_str!("member_bay_preparation_last_sheet_v1.json"),
        &["sheet_1_1", "sheet_1_2"],
        4,
    );
    let outsider_at = c.setup_walk(v3(66_105_000, 0, -23_079_000));
    let target = v3(66_105_000, 0, -23_393_000);
    assert!(
        sim::spots::to_segment(outsider_at, target, target) < 315_000,
        "the actual supported Walk endpoint must block the precise target"
    );
    c.join();
    let (parent, crew, load, order) = observe_active_precise_sheet(&c, outsider_at);
    let original_joins = c.joins.clone();
    let boundary = c.restart();
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        let (copy, _) = served_copy(&c.w);
        let mut history = replica::apply::Replica::start(copy.header().stored()).unwrap();
        let mut rested = false;
        for part in logged(&c.w) {
            history.apply(&part).unwrap();
            if part.effects.iter().any(|e| e.envelope.sequence >= boundary)
                && history
                    .tree()
                    .handle(load)
                    .and_then(|h| history.tree().node(h))
                    .is_some_and(|n| n.parent() == Some(c.w.ground))
            {
                rested = true;
                break;
            }
        }
        if rested {
            break;
        }
        assert!(
            Instant::now() < until,
            "native restart must lower the retained sheet to real ground"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    audit_precise_restart_lowering(&c, boundary, crew, load, order);
    // Authority is withdrawn through real Leave, whether a valid joined recipe has already
    // picked up again or the native recovered load is still resting.
    // The stronger exact-continuation hypothesis failed at:
    // https://github.com/soulsimulation/souls/commit/c02270d44355b3ff1e6ad6e3178fc57653ab679a
    // Recovery need not start another precise order; cleanup uses an actual safe native checkpoint.
    let until = Instant::now() + Duration::from_secs(90);
    let held_checkpoint = loop {
        use sim::activity::carry::grips::{GRIPS, Holds, RELEASED};
        let parts = logged(&c.w);
        let mut holds = BTreeMap::new();
        let mut motion = BTreeMap::new();
        let mut fresh_wait = false;
        for effect in parts.iter().flat_map(|p| &p.effects) {
            for event in effect.events.iter().flatten() {
                if event.name.as_str() == GRIPS {
                    let held = Holds::read(&Value::Map(event.fields.clone())).unwrap();
                    holds.insert(replica::effects::read_id(&event.fields[&1]).unwrap(), held);
                }
                fresh_wait |= effect.envelope.sequence >= boundary
                    && event.name.as_str() == "souls:member-waiting"
                    && event.fields.get(&1) == Some(&parent.to_value());
            }
            if let replica::effects::Body::Changes(changes) = &effect.body {
                for change in changes {
                    if let replica::effects::Change::Motion(m) = &change.change {
                        motion.insert(m.node, *m);
                    }
                }
            }
        }
        let (copy, _) = served_copy(&c.w);
        let tree = copy.tree();
        let node = tree.node(tree.handle(load).unwrap()).unwrap();
        if node.parent() == Some(c.w.ground) {
            assert!(matches!(
                node.place().unwrap().support,
                Support::Surface { height: 0, .. }
            ));
            break false;
        }
        if fresh_wait
            && holds.iter().any(|(current, held)| {
                held.load == load
                    && held.phase != RELEASED
                    && !held.holds.is_empty()
                    && node.parent() == Some(*current)
                    && tree
                        .handle(*current)
                        .and_then(|h| tree.node(h))
                        .is_some_and(|n| {
                            n.fields().get(&worldd::engine::steps::F_MEMBER_ACTIVITY)
                                == Some(&parent.to_value())
                        })
                    && held.holds.iter().all(|hold| {
                        motion.get(&hold.body).is_some_and(|m| {
                            m.linear == Vec3::ZERO
                                && matches!(m.pose.support, Support::Surface { height: 0, .. })
                                && body_at(&c.w, hold.body) == m.pose.position
                        })
                    })
            })
        {
            assert_eq!(node.place().unwrap().support, Support::Slot);
            break true;
        }
        assert!(
            Instant::now() < until,
            "replacement crew must reach a supported native cleanup checkpoint"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    if held_checkpoint {
        all_parent_leaves_after_sheet_wait(&mut c, parent);
    } else {
        for hand in &mut c.hands {
            hand.send("activity:leave", parent, BTreeMap::new());
        }
        let mut departures = Vec::new();
        for hand in &mut c.hands {
            let got = socket_end(&mut hand.s);
            assert_eq!(got.kind, 1, "resting-parent Leave: {got:?}");
            departures.push((hand.soul, got));
        }
        let parts = logged(&c.w);
        for (soul, got) in departures {
            let intent = parts
                .iter()
                .flat_map(|p| &p.effects)
                .find_map(|e| {
                    (got.entries.contains(&e.envelope.sequence)
                        && e.envelope.actor == replica::effects::Actor::Soul(soul))
                    .then_some(e.envelope.cause)
                    .and_then(|c| {
                        if let Cause::Intent(id) = c {
                            Some(id)
                        } else {
                            None
                        }
                    })
                })
                .unwrap();
            let answered = parts
                .iter()
                .filter_map(|p| p.rest.get(&answers::ANSWERED))
                .filter_map(|v| {
                    if let Value::Array(rows) = v {
                        Some(rows)
                    } else {
                        None
                    }
                })
                .flatten()
                .filter(|v| {
                    let Value::Map(row) = v else {
                        return false;
                    };
                    row.get(&3) == Some(&intent.to_value())
                        && matches!(row.get(&4), Some(Value::Bytes(b)) if !answers::is_progress(b))
                })
                .count();
            assert_eq!(answered, 1, "each departure completes exactly once");
        }
    }
    assert_eq!(
        c.joins, original_joins,
        "restart introduces no replacement join"
    );
    let (copy, _) = served_copy(&c.w);
    for hand in &c.hands {
        let body = body_of(&c.w, hand.soul);
        assert!(!copy.tree().links_at(body).iter().any(|l| {
            copy.tree().ty(l).as_str() == replica::activity::MEMBER
                && (l.other == parent
                    || l.other == crew
                    || copy
                        .tree()
                        .handle(l.other)
                        .and_then(|h| copy.tree().node(h))
                        .is_some_and(|n| {
                            n.fields().get(&worldd::engine::steps::F_MEMBER_ACTIVITY)
                                == Some(&parent.to_value())
                        }))
        }));
    }
    assert!(
        worldd::engine::steps::pending_member_leave_answers(copy.tree())
            .unwrap()
            .is_empty()
    );
    for part in c.parts.values() {
        assert!(copy.tree().handle(*part).is_some());
    }
    let quiet = copy.tree().next();
    for hand in &mut c.hands {
        let feet = body_at(&c.w, body_of(&c.w, hand.soul));
        let at = v3(feet.x + 10_000, 0, feet.z - 300_000);
        hand.walk_to(c.w.ground, at);
        let got = socket_end(&mut hand.s);
        assert_eq!(got.kind, 1, "ordinary freedom after restart/Leave: {got:?}");
        walked(
            &c.w,
            hand.soul,
            &got,
            at,
            "ordinary freedom after restart/Leave",
        );
    }
    c.setup_walk(v3(69_000_000, 0, -23_079_000));
    assert_precise_order_terminated(&c, order);
    assert!(
        logged(&c.w)
            .iter()
            .flat_map(|p| &p.effects)
            .filter(|e| e.envelope.sequence >= quiet)
            .flat_map(|e| e.events.iter().flatten())
            .all(|e| e.name.as_str() != "souls:member-step")
    );
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// Qualify the recorded oblique sheet with one loose stock and twelve actual joined parts.
/// The two-loose fixture and its applicability FAIL remain at 1e9190f3 and earlier source receipts.
/// This still requires a real interior aligned Put before interrupting; setup alone proves no recovery.
#[test]
fn a1_v1_recorded_west_second_feed_first_leg_recovers_after_restart() {
    use super::*;
    use sim::activity::carry::grips::{GRIPS, Holds, RELEASED};
    let (mut c, initial) = recorded_west_sheet_case("ms-v1-fed-boot");
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    let (crew, stock) = observe_recorded_second_feed_first_leg(&c);
    assert_eq!(stock, c.parts["sheet_1_2"]);
    let boundary = c.restart();
    // Killing the real process must interrupt the interior leg, not its later slide or commit.
    let parts = feed_restart_parts(&c);
    let last = parts
        .iter()
        .flat_map(|p| &p.effects)
        .filter(|e| e.envelope.sequence < boundary)
        .filter_map(|e| match &e.body {
            replica::effects::Body::Changes(changes) => Some(changes),
            _ => None,
        })
        .flatten()
        .filter_map(|change| match &change.change {
            replica::effects::Change::Motion(m) if m.node == crew => Some(m),
            _ => None,
        })
        .next_back()
        .expect("durable native interior feed pose");
    assert!(
        last.pose.position.y > 1_050_500 && last.pose.position.y < 1_991_000,
        "fixture-applicability: process stopped after the first leg: {:?}",
        last.pose
    );
    assert_eq!(
        last.pose.frame,
        replica::pose::Frame {
            node: c.w.ground,
            slot: None
        }
    );
    let stopped_pose = last.pose;
    let mut before = replica::apply::Replica::start(initial.header().stored()).unwrap();
    for part in &parts {
        if part
            .effects
            .iter()
            .any(|effect| effect.envelope.sequence >= boundary)
        {
            break;
        }
        before.apply(part).unwrap();
    }
    audit_vertical_sheet_release(&c, &before, boundary, crew, stock, stopped_pose);
    // Also retain the established actual support/contact audit and exactly-once checks,
    // without the unrelated precise-arrival order contract. These assertions need a native
    // run reaching the interrupted feed before they establish recovery acceptance.
    audit_restart_lowering(&c, boundary, crew, stock, None);
    assert_eq!(c.joins, joins, "restart introduces no replacement join");
    assert!(
        c.hands.iter().all(|hand| hand.sequence == 2),
        "only setup Walk and original join"
    );
    let parts = feed_restart_parts(&c);
    let released = parts
        .iter()
        .flat_map(|p| &p.effects)
        .flat_map(|e| e.events.iter().flatten())
        .filter(|event| {
            event.name.as_str() == GRIPS
                && event.fields.get(&1) == Some(&crew.to_value())
                && Holds::read(&Value::Map(event.fields.clone()))
                    .is_some_and(|held| held.load == stock && held.phase == RELEASED)
        })
        .count();
    assert_eq!(
        released, 1,
        "the interrupted crew physically releases its original sheet once"
    );
    for join in joins.values() {
        let terminal = parts.iter().filter_map(|part| match part.rest.get(&answers::ANSWERED) {
            Some(Value::Array(rows)) => Some(rows), _ => None,
        }).flatten().filter(|row| match row {
            Value::Map(row) => row.get(&3) == Some(&join.to_value())
                && matches!(row.get(&4), Some(Value::Bytes(frame)) if !answers::is_progress(frame)),
            _ => false,
        }).count();
        assert_eq!(
            terminal, 1,
            "each original join keeps exactly one terminal receipt"
        );
    }
    let (copy, _) = served_copy(&c.w);
    for place in &c.places {
        let node = copy
            .tree()
            .node(copy.tree().handle(c.parts[&place.name]).unwrap())
            .unwrap();
        assert_eq!(
            replica::world_model::plain(node.kind().as_str()),
            place.kind
        );
    }
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

fn recorded_west_sheet_case(tag: &str) -> (super::member_steps::Case, replica::apply::Replica) {
    use super::*;
    const LOOSE: &[&str] = &["sheet_1_2"];
    const PREPARATION: &str = r#"[{
        "place":"sheet_1_2",
        "op":{"op":"place","name":2,"kind":"mars:plywood_sheet","in":"fixture-ground",
              "at":[1.627,0,9.065],"yaw":-936,"title":"oblique second sheet"}
    }]"#;
    let mut c = super::member_steps::Case::exact_plan_loose_with_preparation(
        tag,
        include_str!("member_bay_single_high_first_v1.json"),
        PREPARATION,
        LOOSE,
        4,
    );
    assert_eq!(c.places.len(), 13);
    assert_eq!(c.parts.len(), 13);
    let (initial, _) = served_copy(&c.w);
    for place in &c.places {
        assert_eq!(
            worldd::assembly::in_slot(initial.tree(), c.site, place.number),
            (!LOOSE.contains(&place.name.as_str())).then_some(c.parts[&place.name]),
            "twelve genuinely joined parts, only the second sheet loose: {}",
            place.name
        );
    }
    let tree = initial.tree();
    let stock = c.parts["sheet_1_2"];
    let material = tree.node(tree.handle(stock).unwrap()).unwrap();
    assert_eq!(material.parent(), Some(c.w.ground));
    assert!(matches!(material.place().unwrap().support,
        Support::Surface { surface, height: 0 } if surface == c.w.ground));
    let actual = sim::ground::scene::xform_to(
        tree,
        tree.handle(stock).unwrap(),
        tree.handle(c.w.ground).unwrap(),
    )
    .unwrap();
    assert_eq!(actual.pos, v3(62_627_000, 0, -23_435_000));
    assert_eq!(actual.rot, Quat::from_yaw_mdeg(-936).unwrap());
    let entries = json::Value::Obj(seeded_entries(&c.w));
    let entry = entries.get("mars:plywood_sheet").unwrap();
    let distance = |name: &str, absent: Option<i64>| {
        let Some(field) = entry.get("state").unwrap().get(name) else {
            return absent.expect("the kind declares its standing distance");
        };
        assert_eq!(field.get("type").and_then(json::Value::str), Some("int"));
        assert_eq!(field.get("unit").and_then(json::Value::str), Some("mm"));
        let json::Value::Int(value) = field.get("default").unwrap() else {
            panic!("authored carrier station distance")
        };
        i64::try_from(*value).unwrap().checked_mul(1000).unwrap()
    };
    let stand = distance("member_stand_mm", None);
    let across = distance("member_across_mm", Some(0));
    let load = sim::activity::carry::Load::of(entry).unwrap();
    let axis = load
        .lies_along(actual.rot)
        .unwrap()
        .expect("the authored loose sheet lies along the ground");
    let middle = actual.point(load.middle).unwrap();
    let stations = [[stand, across], [-stand, -across]].map(|station| {
        let along = sim::activity::carry::Load::stand_at([0, 0], axis, [station[0], 0]);
        let across = sim::activity::carry::Load::stand_at([0, 0], axis, [0, station[1]]);
        v3(middle.x, 0, middle.z)
            .plus(v3(along[0], 0, along[1]))
            .and_then(|p| p.plus(v3(across[0], 0, across[1])))
            .unwrap()
    });
    // Only the first two stations change; every participant still uses one admitted
    // ordinary setup Walk before its original join. Native admission chooses the actual held pose.
    for (hand, at) in c.hands.iter_mut().zip(stations.into_iter().chain([
        v3(65_117_631, 0, -23_140_646),
        v3(66_026_369, 0, -24_859_355),
    ])) {
        let moved = hand.act(
            "eden:walk",
            c.w.ground,
            BTreeMap::from([(1, Value::Array(vec![int(at.x), int(at.y), int(at.z)]))]),
        );
        assert_eq!(
            moved.kind, 1,
            "fixture-applicability: admitted prejoin Walk: {moved:?}"
        );
        walked(&c.w, hand.soul, &moved, at, "recorded pre-sheet setup Walk");
        settled(&c.w, hand.soul, at, "recorded pre-sheet setup Walk");
        still(&c.w, hand.soul);
        assert_eq!(hand.sequence, 1);
        eprintln!(
            "pre-sheet setup requested={at:?}; actual={:?}",
            stand_now(&c.w, hand.soul, hand.soul)
        );
    }
    c.join_after_setup_walks();
    (c, initial)
}

// Restart retains its strict vertical-from-durable-pose contract.
fn audit_vertical_sheet_release(
    c: &super::member_steps::Case,
    before: &replica::apply::Replica,
    boundary: u64,
    crew: super::Id,
    stock: super::Id,
    stopped_pose: replica::pose::Pose,
) {
    audit_sheet_release(c, before, boundary, crew, stock, stopped_pose, None);
}

fn audit_sheet_release(
    c: &super::member_steps::Case,
    before: &replica::apply::Replica,
    boundary: u64,
    crew: super::Id,
    stock: super::Id,
    stopped_pose: replica::pose::Pose,
    parent_leave: Option<super::Id>,
) {
    use super::*;
    let partner_left = parent_leave.is_some();
    let material = before
        .tree()
        .node(before.tree().handle(stock).unwrap())
        .unwrap();
    assert_eq!(material.parent(), Some(crew));
    assert_eq!(material.slot(), Some(sim::activity::carry::SLOT));
    let held = material.place().unwrap();
    let held_transform = (held.position, held.orientation, held.support);
    let entries = json::Value::Obj(seeded_entries(&c.w));
    let load = sim::activity::carry::Load::of(entries.get("mars:plywood_sheet").unwrap())
        .unwrap()
        .held_at(held.position, held.orientation)
        .unwrap();
    let middle = held
        .position
        .plus(held.orientation.rotate(load.middle).unwrap())
        .unwrap();
    assert_eq!((middle.x, middle.z), (0, 0), "actual centered held slot");
    let [_, x, _, z] = stopped_pose.orientation.parts();
    let [_, mx, _, mz] = stopped_pose.orientation.then(load.turn).unwrap().parts();
    assert_eq!((x, z, mx, mz), (0, 0, 0, 0), "exact yaw-only sheet outline");
    // Capture after the first sheet seats. The fixture issues no further creator commands;
    // compare the pre-apply geometry while carried, before landing adds this stock's solids.
    let fixed = sheet_lift_fixed(c, before.tree(), &entries, stock);
    let (quad, band) = sim::activity::carry::outline_at(
        &load,
        (stopped_pose.position, stopped_pose.orientation),
        0,
    )
    .unwrap();
    assert!(
        fixed.hit_but(&quad, band, &[]).is_none(),
        "last durable sheet pose is clear before recovery"
    );
    let mut holder_leaves = BTreeMap::new();
    if partner_left {
        let holders = feed_restart_parts(c)
            .iter()
            .flat_map(|part| &part.effects)
            .filter(|effect| effect.envelope.sequence < boundary)
            .flat_map(|effect| effect.events.iter().flatten())
            .filter(|event| {
                event.name.as_str() == sim::activity::carry::grips::GRIPS
                    && event.fields.get(&1) == Some(&crew.to_value())
            })
            .filter_map(|event| {
                sim::activity::carry::grips::Holds::read(&Value::Map(event.fields.clone()))
            })
            .next_back()
            .expect("actual held contacts before parent withdrawal");
        assert_eq!(holders.load, stock);
        assert_ne!(holders.phase, sim::activity::carry::grips::RELEASED);
        assert_eq!(holders.holds.len(), 2);
        let records = sim::log::recover(&std::fs::read(c.w.dir.join("log")).unwrap())
            .unwrap()
            .records;
        for (_, inputs) in sim::recorder::inputs(&records).unwrap() {
            for input in inputs {
                if let sim::recorder::Input::Intent { id, soul, verb, .. } = input
                    && verb.as_str() == "activity:leave"
                    && holders.holds.iter().any(|hold| hold.body == soul)
                {
                    let hand = c
                        .hands
                        .iter()
                        .find(|hand| body_of(&c.w, hand.soul) == soul)
                        .expect("recorded holder Leave belongs to an original participant");
                    // Recorder inputs omit the target. Bind this same admitted request to
                    // its durable withdrawal at the observed construction parent; the helper
                    // submitted that parent explicitly and verifies its terminal receipt.
                    let parent = parent_leave.unwrap();
                    assert!(
                        feed_restart_parts(c)
                            .iter()
                            .flat_map(|part| &part.effects)
                            .any(|effect| effect.envelope.sequence >= boundary
                                && effect.envelope.node == parent
                                && effect.envelope.cause == replica::effects::Cause::Intent(id)
                                && effect.envelope.actor
                                    == replica::effects::Actor::Soul(hand.soul)
                                && effect
                                    .events
                                    .iter()
                                    .flatten()
                                    .any(|event| event.name.as_str() == "souls:activity-left")),
                        "holder Leave retains the original construction-parent target and authority"
                    );
                    holder_leaves.insert(id, hand.soul);
                }
            }
        }
        assert_eq!(
            holder_leaves.len(),
            2,
            "both actual holders submitted their ordinary Leave"
        );
    }
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        let (copy, _) = served_copy(&c.w);
        let mut history = replica::apply::Replica::start(copy.header().stored()).unwrap();
        let mut rested = false;
        let mut latest_pose = stopped_pose;
        let mut descent = (!partner_left).then_some(stopped_pose);
        for part in feed_restart_parts(c) {
            let recovery = part.effects.iter().any(|e| e.envelope.sequence >= boundary);
            if recovery {
                assert_eq!(
                    sheet_lift_fixed(c, history.tree(), &entries, stock),
                    fixed,
                    "fixed geometry remains unchanged through the carried recovery"
                );
                // Include any terminal crew Motion before examining release. If none is
                // emitted in this record, the preceding authoritative pose still applies.
                for effect in &part.effects {
                    if let replica::effects::Body::Changes(changes) = &effect.body {
                        for change in changes {
                            let replica::effects::Change::Motion(m) = &change.change else {
                                continue;
                            };
                            if m.node != crew {
                                continue;
                            }
                            assert_eq!(m.pose.frame, stopped_pose.frame);
                            if partner_left {
                                sim::activity::carry::node_way(
                                    &fixed, &load, 0,
                                    (latest_pose.position, latest_pose.orientation),
                                    (m.pose.position, m.pose.orientation),
                                ).unwrap_or_else(|r| panic!(
                                    "actual carried interval overlaps fixed geometry: from={latest_pose:?} to={:?}: {r}",
                                    m.pose
                                ));
                            }
                            if let Some(anchor) = descent {
                                assert_eq!(
                                    (m.pose.position.x, m.pose.position.z, m.pose.orientation),
                                    (anchor.position.x, anchor.position.z, anchor.orientation),
                                    "first recovery descent preserves the durable crew's horizontal pose and turn"
                                );
                                assert!(
                                    m.pose.position.y <= latest_pose.position.y,
                                    "recovery may begin below its last durable sample, but never rises"
                                );
                                let (quad, from) = sim::activity::carry::outline_at(
                                    &load,
                                    (latest_pose.position, latest_pose.orientation),
                                    0,
                                )
                                .unwrap();
                                let (next_quad, to) = sim::activity::carry::outline_at(
                                    &load,
                                    (m.pose.position, m.pose.orientation),
                                    0,
                                )
                                .unwrap();
                                assert_eq!(
                                    quad, next_quad,
                                    "vertical recovery has one exact outline"
                                );
                                let band = [from[0].min(to[0]), from[1].max(to[1])];
                                assert!(
                                    fixed.hit_but(&quad, band, &[]).is_none(),
                                    "recovery sheet sweep overlaps fixed geometry: band={band:?} hit={:?}",
                                    fixed.hit_but(&quad, band, &[])
                                );
                            }
                            latest_pose = m.pose;
                        }
                    }
                    // Effects are ordered: an approach Motion earlier in this same Part is
                    // audited above before the actual named set-down establishes its anchor.
                    if partner_left {
                        for event in effect.events.iter().flatten() {
                            if event.name.as_str() != "souls:carry-track"
                                || event.fields.get(&1) != Some(&crew.to_value())
                                || event.fields.get(&2) != Some(&stock.to_value())
                                || event.fields.get(&3)
                                    != Some(&Value::Text(Name::new("souls:set-down").unwrap()))
                            {
                                continue;
                            }
                            assert_eq!(
                                event.fields.get(&6),
                                Some(&Value::Text(Name::new("souls:partner-left").unwrap()))
                            );
                            let (Some(Value::Uint(begin)), Some(Value::Uint(end))) =
                                (event.fields.get(&4), event.fields.get(&5))
                            else {
                                panic!("native set-down track has its actual interval");
                            };
                            assert!(end > begin);
                            assert_eq!(effect.envelope.at, i64::try_from(*begin).unwrap());
                            let replica::effects::Cause::Intent(intent) = effect.envelope.cause
                            else {
                                panic!(
                                    "partner-left set-down retains the original holder Leave intent"
                                );
                            };
                            let soul = holder_leaves
                                .get(&intent)
                                .expect("set-down caused by an actual recorded holder Leave");
                            assert_eq!(effect.envelope.actor, replica::effects::Actor::Soul(*soul));
                            assert!(descent.is_none(), "one actual set-down begins this release");
                            let [_, x, _, z] = latest_pose.orientation.parts();
                            let [_, mx, _, mz] =
                                latest_pose.orientation.then(load.turn).unwrap().parts();
                            assert_eq!(
                                (x, z, mx, mz),
                                (0, 0, 0, 0),
                                "exact yaw-only descent anchor"
                            );
                            descent = Some(latest_pose);
                        }
                    }
                }
            }
            history.apply(&part).unwrap();
            if recovery {
                let material = history
                    .tree()
                    .node(history.tree().handle(stock).unwrap())
                    .unwrap();
                assert_eq!(material.id(), stock);
                let at = material.place().unwrap();
                if material.parent() == Some(c.w.ground) {
                    assert!(
                        descent.is_some(),
                        "parent withdrawal reaches its actual partner-left set-down before release"
                    );
                    assert_eq!(material.slot(), None);
                    assert_eq!(
                        (at.position, at.orientation),
                        (
                            latest_pose
                                .position
                                .plus(latest_pose.orientation.rotate(held_transform.0).unwrap())
                                .unwrap(),
                            latest_pose.orientation.then(held_transform.1).unwrap()
                        ),
                        "physical release composes the retained held transform with the latest crew pose"
                    );
                    rested = true;
                    break; // Stop before later ordinary re-takes or build continuation.
                }
                assert_eq!(material.parent(), Some(crew));
                assert_eq!(material.slot(), Some(sim::activity::carry::SLOT));
                assert_eq!(
                    (at.position, at.orientation, at.support),
                    held_transform,
                    "first recovery descent preserves the actual held transform"
                );
            }
        }
        if rested {
            break;
        }
        assert!(
            Instant::now() < until,
            "restart must physically lower this retained sheet; a named pause needs separate applicability review"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn feed_restart_parts(c: &super::member_steps::Case) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(c.w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|record| !sim::recorder::is_input(record))
        .map(|record| replica::effects::Part::read(&record).unwrap())
        .collect()
}

fn observe_recorded_second_feed_first_leg(c: &super::member_steps::Case) -> (super::Id, super::Id) {
    use super::*;
    use replica::effects::{Body, Change, read_id};
    use sim::activity::carry::grips::{GRIPS, Holds, RELEASED};
    let entries = json::Value::Obj(seeded_entries(&c.w));
    let structure = sim::structure::Structure::from_entries(&entries);
    let (end, _) = served_copy(&c.w);
    let mut copy = replica::apply::Replica::start(end.header().stored()).unwrap();
    let mut bodies = BTreeMap::new();
    let mut holds = BTreeMap::<Id, Holds>::new();
    let mut lifts = BTreeMap::new();
    let mut audited = std::collections::BTreeSet::new();
    let mut selected = Vec::new();
    let mut bases = BTreeMap::<Id, replica::pose::Pose>::new();
    let mut consumed = 0;
    let mut last_wait = None;
    let until = Instant::now() + Duration::from_secs(90);
    let first_slot = c
        .places
        .iter()
        .find(|p| p.name == "sheet_1_1")
        .unwrap()
        .number;
    let second_slot = c
        .places
        .iter()
        .find(|p| p.name == "sheet_1_2")
        .unwrap()
        .number;
    loop {
        let parts = feed_restart_parts(c);
        for (record, part) in parts.iter().enumerate().skip(consumed) {
            if record != 0 {
                structure.check(copy.tree(), &part.effects).unwrap();
            }
            copy.apply(part).unwrap();
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    bodies.insert(body, pose);
                }
            }
            for event in part.effects.iter().flat_map(|e| e.events.iter().flatten()) {
                if event.name.as_str() == GRIPS {
                    let held = Holds::read(&Value::Map(event.fields.clone())).unwrap();
                    if held.phase != RELEASED
                        && [c.parts["sheet_1_1"], c.parts["sheet_1_2"]].contains(&held.load)
                        && !selected.contains(&held.load)
                    {
                        selected.push(held.load);
                        let expected = [c.parts["sheet_1_2"]];
                        assert_eq!(
                            selected,
                            expected[..selected.len()],
                            "fixture-applicability: only the authored loose second sheet is selected"
                        );
                        eprintln!(
                            "recorded-sheet selection index={} record={record} stock={:?}",
                            selected.len(),
                            held.load
                        );
                    }
                    holds.insert(read_id(&event.fields[&1]).unwrap(), held);
                }
                if event.name.as_str() == "souls:member-waiting" {
                    let code = match event.fields.get(&2) {
                        Some(Value::Bytes(bytes)) => String::from_utf8_lossy(bytes).into_owned(),
                        _ => String::new(),
                    };
                    let reason = match event.fields.get(&3) {
                        Some(Value::Bytes(bytes)) => String::from_utf8_lossy(bytes).into_owned(),
                        _ => String::new(),
                    };
                    last_wait = Some((record, read_id(&event.fields[&1]).unwrap(), code, reason));
                }
            }
            let tree = copy.tree();
            audit_sheet_lifts(
                c,
                tree,
                &entries,
                part,
                record,
                &holds,
                &mut lifts,
                &mut audited,
            );
            for place in &c.places {
                if let Some(node) = tree.handle(c.parts[&place.name]).and_then(|h| tree.node(h)) {
                    assert_eq!(
                        replica::world_model::plain(node.kind().as_str()),
                        place.kind
                    );
                }
            }
            for (crew, held) in &holds {
                let Some(node) = tree.handle(held.load).and_then(|h| tree.node(h)) else {
                    continue;
                };
                if held.phase == RELEASED || node.parent() != Some(*crew) {
                    continue;
                }
                let pose = node.place().unwrap();
                assert_eq!(pose.support, Support::Slot);
                let at = sim::ground::scene::xform_to(
                    tree,
                    tree.handle(*crew).unwrap(),
                    tree.handle(c.w.ground).unwrap(),
                )
                .unwrap();
                let material = (
                    at.point(pose.position).unwrap(),
                    at.rot.then(pose.orientation).unwrap(),
                );
                for hold in &held.holds {
                    assert!(
                        c.joins.contains_key(&hold.body),
                        "only original joined holders"
                    );
                    assert!(
                        tree.links_at(*crew)
                            .iter()
                            .any(|link| tree.ty(link).as_str() == replica::activity::MEMBER
                                && link.other == hold.body)
                    );
                    let feet = bodies
                        .get(&hold.body)
                        .expect("published actual carrier feet");
                    assert!(matches!(feet.support, Support::Surface { height: 0, .. }));
                    worldd::assembly::out_of_reach(
                        &[worldd::assembly::Carrier {
                            body: hold.body,
                            feet: feet.position,
                            reach: 2_060_000,
                            grip: hold.middle(),
                            hands: Some(hold.hands),
                        }],
                        material,
                    )
                    .unwrap();
                }
                if held.load != c.parts["sheet_1_2"] || !audited.contains(&held.load) {
                    continue;
                }
                assert_eq!(
                    worldd::assembly::in_slot(tree, c.site, first_slot),
                    Some(c.parts["sheet_1_1"]),
                    "fixture-applicability: the seeded first sheet stays in its target"
                );
                assert!(worldd::assembly::in_slot(tree, c.site, second_slot).is_none());
                for effect in &part.effects {
                    let Body::Changes(changes) = &effect.body else {
                        continue;
                    };
                    for change in changes {
                        let Change::Motion(m) = &change.change else {
                            continue;
                        };
                        if m.node != *crew {
                            continue;
                        }
                        if m.pose.position.y == 1_050_500 {
                            bases.insert(*crew, m.pose);
                        }
                        if m.pose.position.y <= 1_050_500 {
                            continue;
                        }
                        let base = bases
                            .get(crew)
                            .expect("actual carried pose before native first leg");
                        if m.pose.position.y < 1_991_000
                            && (m.pose.position.x != base.position.x
                                || m.pose.position.z != base.position.z
                                || m.pose.orientation != base.orientation)
                        {
                            assert!(
                                matches!(effect.envelope.cause, replica::effects::Cause::Intent(intent)
                                if c.joins.values().any(|join| *join == intent)),
                                "native feed first leg retains original join authority"
                            );
                            eprintln!(
                                "native second-sheet interior first leg record={record} crew={crew:?} base={base:?} actual={:?}",
                                m.pose
                            );
                            return (*crew, held.load);
                        }
                        if m.pose.position.y >= 1_991_000 {
                            panic!(
                                "fixture-applicability: an already-admitted original vertical feed ran instead of alignment"
                            );
                        }
                    }
                }
            }
            if selected.len() == 1
                && audited.contains(&c.parts["sheet_1_2"])
                && worldd::assembly::in_slot(tree, c.site, first_slot) == Some(c.parts["sheet_1_1"])
                && let Some((wait_record, wait_parent, code, reason)) = &last_wait
                && *wait_record == record
                && code == "part.out-of-reach"
                && reason.contains("part.way-blocked")
                && holds.iter().any(|(active_crew, held)| {
                    held.load == c.parts["sheet_1_2"]
                        && held.phase != RELEASED
                        && !held.holds.is_empty()
                        && tree
                            .handle(held.load)
                            .and_then(|h| tree.node(h))
                            .is_some_and(|material| material.parent() == Some(*active_crew))
                        && tree
                            .handle(*active_crew)
                            .and_then(|h| tree.node(h))
                            .is_some_and(|node| {
                                node.fields().get(&worldd::engine::steps::F_MEMBER_ACTIVITY)
                                    == Some(&wait_parent.to_value())
                            })
                })
            {
                panic!(
                    "fixture-applicability: the oblique second sheet did not admit its aligned first leg: {code}: {reason}"
                );
            }
        }
        consumed = parts.len();
        assert!(
            Instant::now() < until,
            "fixture-applicability: no admitted interior second-sheet alignment; selection={selected:?}; last_wait={last_wait:?}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn assert_precise_order_terminated(c: &super::member_steps::Case, order: super::Id) {
    use super::*;
    let mut ended = 0;
    for event in logged(&c.w)
        .iter()
        .flat_map(|p| &p.effects)
        .flat_map(|e| e.events.iter().flatten())
    {
        if event.fields.get(&1) != Some(&order.to_value()) {
            continue;
        }
        if event.name.as_str() == "souls:order-ended" {
            ended += 1;
        }
        if event.name.as_str() == "souls:order-input" {
            assert_eq!(
                ended, 0,
                "a terminated precise order never reacquires input"
            );
        }
    }
    assert_eq!(ended, 1, "the exact precise order ends once");
}

fn audit_precise_restart_lowering(
    c: &super::member_steps::Case,
    boundary: u64,
    crew: super::Id,
    load: super::Id,
    order: super::Id,
) {
    audit_restart_lowering(c, boundary, crew, load, Some(order));
}

fn audit_restart_lowering(
    c: &super::member_steps::Case,
    boundary: u64,
    crew: super::Id,
    load: super::Id,
    order: Option<super::Id>,
) {
    use super::*;
    use replica::effects::{Body, Change, read_id};
    use sim::activity::carry::grips::{GRIPS, Holds, RELEASED};
    let (end, _) = served_copy(&c.w);
    let mut replay = replica::apply::Replica::start(end.header().stored()).unwrap();
    let structure =
        sim::structure::Structure::from_entries(&json::Value::Obj(seeded_entries(&c.w)));
    let mut bodies = BTreeMap::new();
    let mut holds = None;
    let mut heights = BTreeMap::new();
    let mut released = false;
    let mut ended = 0;
    for (record, part) in logged(&c.w).iter().enumerate() {
        if record > 0 {
            structure.check(replay.tree(), &part.effects).unwrap();
        }
        replay.apply(part).unwrap();
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                bodies.insert(body, pose);
            }
        }
        for e in &part.effects {
            for ev in e.events.iter().flatten() {
                if ev.name.as_str() == GRIPS && read_id(&ev.fields[&1]).unwrap() == crew {
                    holds = Holds::read(&Value::Map(ev.fields.clone()));
                }
                if e.envelope.sequence >= boundary
                    && order.is_some_and(|order| ev.fields.get(&1) == Some(&order.to_value()))
                {
                    assert_ne!(
                        ev.name.as_str(),
                        "souls:order-input",
                        "old precise order cannot emit input after restart"
                    );
                    if ev.name.as_str() == "souls:order-ended" {
                        assert_eq!(
                            ev.fields.get(&2),
                            Some(&Value::Text(
                                Name::new("souls:follow-arrival-restart").unwrap()
                            ))
                        );
                        ended += 1;
                    }
                }
            }
            if e.envelope.sequence >= boundary
                && !released
                && let Body::Changes(changes) = &e.body
            {
                for change in changes {
                    if let Change::Motion(m) = &change.change
                        && m.node == crew
                    {
                        heights.insert(m.at, m.pose.position.y);
                    }
                }
            }
        }
        let tree = replay.tree();
        let Some(node) = tree.handle(load).and_then(|h| tree.node(h)) else {
            continue;
        };
        if node.parent() == Some(crew) {
            assert_eq!(node.place().unwrap().support, Support::Slot);
            let held = holds.as_ref().unwrap();
            assert!(held.phase != RELEASED && !held.holds.is_empty());
            let x = sim::ground::scene::xform_to(
                tree,
                tree.handle(crew).unwrap(),
                tree.handle(c.w.ground).unwrap(),
            )
            .unwrap();
            let p = node.place().unwrap();
            let actual = (
                x.point(p.position).unwrap(),
                x.rot.then(p.orientation).unwrap(),
            );
            for hold in &held.holds {
                let feet = bodies[&hold.body];
                assert!(matches!(feet.support, Support::Surface { height: 0, .. }));
                worldd::assembly::out_of_reach(
                    &[worldd::assembly::Carrier {
                        body: hold.body,
                        feet: feet.position,
                        reach: 2_060_000,
                        grip: hold.middle(),
                        hands: Some(hold.hands),
                    }],
                    actual,
                )
                .unwrap();
            }
        } else if part.effects.iter().any(|e| e.envelope.sequence >= boundary)
            && node.parent() == Some(c.w.ground)
        {
            assert!(matches!(
                node.place().unwrap().support,
                Support::Surface { height: 0, .. }
            ));
            released = true;
        }
    }
    if order.is_some() {
        assert_eq!(
            ended, 1,
            "old precise order ends exactly once before staging"
        );
    }
    assert!(
        released,
        "native restart physically releases the same retained material"
    );
    assert!(
        heights
            .iter()
            .zip(heights.iter().skip(1))
            .any(|((t0, y0), (t1, y1))| t1 > t0 && y1 < y0),
        "restart lowering has distinct native times and decreasing heights"
    );
}

/// Require the actual precise order and guarded movement; an earlier stall is invalid setup.
fn observe_active_precise_sheet(
    c: &super::member_steps::Case,
    outsider_at: super::Vec3,
) -> (super::Id, super::Id, super::Id, super::Id) {
    use super::*;
    use replica::effects::read_id;
    use sim::activity::carry::grips::{CARRY, GRIPS, Holds};
    let until = Instant::now() + Duration::from_secs(90);
    loop {
        let parts = logged(&c.w);
        let mut orders = BTreeMap::new();
        let mut ended = std::collections::BTreeSet::new();
        let mut holds = BTreeMap::new();
        let mut bodies = BTreeMap::new();
        let mut samples = BTreeMap::<Id, Vec<(usize, i64, replica::pose::Pose)>>::new();
        let mut inputs = std::collections::BTreeSet::new();
        for (record, part) in parts.iter().enumerate() {
            for effect in &part.effects {
                for event in effect.events.iter().flatten() {
                    match event.name.as_str() {
                        "souls:order"
                            if event.fields.get(&7)
                                == Some(&Value::Array(vec![
                                    Value::Uint(1),
                                    Value::Uint(50_000),
                                ])) =>
                        {
                            let order = read_id(&event.fields[&1]).unwrap();
                            let leader = read_id(&event.fields[&3]).unwrap();
                            let source = Intent::read(&encode(&event.fields[&6]).unwrap())
                                .expect("precise order publishes its canonical source Intent");
                            let parsed = sim::orders::read(&source, order, effect.envelope.at)
                                .expect("precise source is an admitted order");
                            let sim::orders::What::Follow {
                                leader: target,
                                at: Some(_),
                                turn: Some((goal, end)),
                                ..
                            } = parsed.what
                            else {
                                panic!("precise sheet order must Follow a turning place");
                            };
                            assert_eq!(target, leader, "published Follow targets its leader");
                            orders.insert(order, (record, effect.envelope.node, leader, goal, end));
                        }
                        "souls:order-ended" => {
                            ended.insert(read_id(&event.fields[&1]).unwrap());
                        }
                        "souls:order-input" => {
                            inputs.insert(read_id(&event.fields[&1]).unwrap());
                        }
                        GRIPS => {
                            holds.insert(
                                read_id(&event.fields[&1]).unwrap(),
                                Holds::read(&Value::Map(event.fields.clone())).unwrap(),
                            );
                        }
                        _ => {}
                    }
                }
            }
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                let time = part
                    .effects
                    .iter()
                    .map(|e| e.envelope.at)
                    .max()
                    .unwrap_or(0);
                for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    bodies.insert(body, pose);
                    samples.entry(body).or_default().push((record, time, pose));
                }
            }
        }
        for (order, (record, follower, leader, goal, end)) in &orders {
            if ended.contains(order) || !inputs.contains(order) {
                continue;
            }
            let Some((crew, held)) = holds.iter().find(|(_, h)| {
                h.phase == CARRY
                    && h.holds.iter().any(|h| h.body == *follower)
                    && ["sheet_1_1", "sheet_1_2"]
                        .iter()
                        .any(|name| c.parts[*name] == h.load)
            }) else {
                continue;
            };
            let Some(history) = samples.get(follower) else {
                continue;
            };
            let recent: Vec<_> = history
                .iter()
                .filter(|(r, t, _)| r >= record && *t > 0)
                .collect();
            let times: std::collections::BTreeSet<_> = recent.iter().map(|(_, t, _)| *t).collect();
            if times.len() < 3
                || !recent
                    .windows(2)
                    .any(|w| w[0].2.position != w[1].2.position)
            {
                continue;
            }
            let room = 2 * skills::route::ROOM + skills::route::SLACK;
            assert_eq!(room, 315_000);
            for pair in recent.windows(2) {
                assert!(
                    sim::spots::to_segment(outsider_at, pair[0].2.position, pair[1].2.position)
                        >= room
                );
                assert!(matches!(
                    pair[1].2.support,
                    Support::Surface { height: 0, .. }
                ));
            }
            let actual = bodies[follower];
            // Follow::step_at adds the final turning offset to the leader's goal,
            // keeping the follower's current height.
            let target = v3(
                goal[0].saturating_add(end[0]),
                actual.position.y,
                goal[1].saturating_add(end[1]),
            );
            assert_ne!(
                actual.position, target,
                "blocked profile is not false completion"
            );
            assert!(apart_mm(outsider_at, target) * 1000 < room);
            assert_eq!(bodies[leader].position, v3(goal[0], 0, goal[1]));
            assert_eq!(bodies[&body_of(&c.w, c.setup_soul())].position, outsider_at);
            let (copy, _) = served_copy(&c.w);
            let tree = copy.tree();
            assert_eq!(
                tree.node(tree.handle(held.load).unwrap()).unwrap().parent(),
                Some(*crew)
            );
            assert_eq!(
                tree.node(tree.handle(held.load).unwrap())
                    .unwrap()
                    .place()
                    .unwrap()
                    .support,
                Support::Slot
            );
            let parent = tree
                .links_at(*follower)
                .iter()
                .filter(|l| tree.ty(l).as_str() == replica::activity::MEMBER)
                .map(|l| l.other)
                .find(|a| {
                    c.joins.keys().all(|body| {
                        tree.links_at(*body).iter().any(|l| {
                            tree.ty(l).as_str() == replica::activity::MEMBER && l.other == *a
                        })
                    })
                })
                .unwrap();
            assert!(
                !tree
                    .links_at(body_of(&c.w, c.setup_soul()))
                    .iter()
                    .any(|l| tree.ty(l).as_str() == replica::activity::MEMBER)
            );
            return (parent, *crew, held.load, *order);
        }
        assert!(
            Instant::now() < until,
            "fixture must reach an active precise sheet profile with real guarded movement"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Withdraw existing authority through ordinary Leave; no replacement join or fabricated helper.
fn all_parent_leaves_after_sheet_wait(c: &mut super::member_steps::Case, parent: super::Id) -> u64 {
    use super::*;
    use replica::effects::{Cause, Part, read_id};
    use sim::activity::carry::grips::{GRIPS, Holds, RELEASED};
    let belongs = |tree: &replica::tree::Tree, body, activity| {
        tree.links_at(body).iter().any(|link| {
            tree.ty(link).as_str() == replica::activity::MEMBER && link.other == activity
        })
    };
    let mut holds = BTreeMap::new();
    for event in logged(&c.w)
        .iter()
        .flat_map(|p| &p.effects)
        .flat_map(|e| e.events.iter().flatten())
    {
        if event.name.as_str() == GRIPS {
            holds.insert(
                read_id(event.fields.get(&1).unwrap()).unwrap(),
                Holds::read(&Value::Map(event.fields.clone())).unwrap(),
            );
        }
    }
    let (crew, active) = holds
        .iter()
        .find(|(_, h)| {
            h.phase != RELEASED
                && !h.holds.is_empty()
                && ["sheet_1_1", "sheet_1_2"]
                    .iter()
                    .any(|name| c.parts[*name] == h.load)
        })
        .expect("the paused real sheet crew retains actual holds");
    let crew = *crew;
    let load = active.load;
    let holders: Vec<_> = c
        .hands
        .iter()
        .enumerate()
        .filter_map(|(i, h)| {
            active
                .holds
                .iter()
                .any(|hold| hold.body == body_of(&c.w, h.soul))
                .then_some(i)
        })
        .collect();
    assert_eq!(holders.len(), 2);
    let mut leaves = Vec::new();
    for i in 0..c.hands.len() {
        if holders.contains(&i) {
            continue;
        }
        let got = c.hands[i].act("activity:leave", parent, BTreeMap::new());
        assert_eq!(got.kind, 1, "idle parent member leaves: {got:?}");
        leaves.push((i, got));
        let (copy, _) = served_copy(&c.w);
        let tree = copy.tree();
        assert!(!belongs(tree, body_of(&c.w, c.hands[i].soul), parent));
        for j in &holders {
            assert!(
                belongs(tree, body_of(&c.w, c.hands[*j].soul), parent),
                "one departure never revokes another person's valid join"
            );
        }
    }
    let before = served_copy(&c.w).0.tree().next();
    // Both requests are submitted before either terminal answer is awaited.
    for i in &holders {
        c.hands[*i].send("activity:leave", parent, BTreeMap::new());
    }
    for i in &holders {
        let got = socket_end(&mut c.hands[*i].s);
        assert_eq!(
            got.kind, 1,
            "holder Leave completes after safe release: {got:?}"
        );
        leaves.push((*i, got));
    }
    let (copy, _) = served_copy(&c.w);
    let tree = copy.tree();
    let quiet = tree.next();
    assert!(
        worldd::engine::steps::pending_member_leave_answers(tree)
            .unwrap()
            .is_empty()
    );
    for h in &c.hands {
        let body = body_of(&c.w, h.soul);
        assert!(
            !belongs(tree, body, parent) && !belongs(tree, body, crew),
            "all withdrawn parent and child memberships are cleared"
        );
    }
    let node = tree.node(tree.handle(load).unwrap()).unwrap();
    assert_eq!(node.parent(), Some(c.w.ground));
    assert_eq!(node.slot(), None);
    assert!(matches!(
        node.place().unwrap().support,
        Support::Surface { height: 0, .. }
    ));
    // Each former participant can use ordinary locomotion independently after withdrawal.
    for hand in &mut c.hands {
        let body = body_of(&c.w, hand.soul);
        let feet = logged(&c.w)
            .iter()
            .rev()
            .find_map(|part| {
                let Value::Array(rows) = part.rest.get(&answers::BODIES)? else {
                    return None;
                };
                rows.iter()
                    .filter_map(worldd::bodies::read_row)
                    .find_map(|(id, pose, _)| (id == body).then_some(pose.position))
            })
            .expect("a published former participant body");
        // The former west carrier's lateral target lay under the first sheet.
        // Its recorded ordinary path instead escaped south, slightly east of the sheet edge.
        let at = v3(feet.x + 10_000, 0, feet.z - 300_000);
        hand.walk_to(c.w.ground, at);
        let got = socket_end(&mut hand.s);
        assert_eq!(
            got.kind, 1,
            "independent ordinary Walk after Leave: {got:?}"
        );
        walked(
            &c.w,
            hand.soul,
            &got,
            at,
            "ordinary Walk after all parent leaves",
        );
    }
    let parts: Vec<_> = sim::log::recover(&std::fs::read(c.w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| Part::read(&r).unwrap())
        .collect();
    let structure =
        sim::structure::Structure::from_entries(&json::Value::Obj(seeded_entries(&c.w)));
    let mut replay = replica::apply::Replica::start(copy.header().stored()).unwrap();
    let mut latest_holds = BTreeMap::new();
    let mut bodies = BTreeMap::new();
    let mut pending_seen = false;
    let mut lowering_samples = BTreeMap::new();
    for (record, part) in parts.iter().enumerate() {
        if record > 0 {
            structure.check(replay.tree(), &part.effects).unwrap();
        }
        replay.apply(part).unwrap();
        let tree = replay.tree();
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                bodies.insert(body, pose);
            }
        }
        for event in part.effects.iter().flat_map(|e| e.events.iter().flatten()) {
            if event.name.as_str() == GRIPS {
                latest_holds.insert(
                    read_id(event.fields.get(&1).unwrap()).unwrap(),
                    Holds::read(&Value::Map(event.fields.clone())).unwrap(),
                );
            }
        }
        let pending = worldd::engine::steps::pending_member_leave_answers(tree).unwrap();
        pending_seen |= !pending.is_empty();
        if let Some(node) = tree.handle(load).and_then(|h| tree.node(h))
            && node.parent() == Some(crew)
        {
            assert_eq!(node.place().unwrap().support, Support::Slot);
            let h = latest_holds
                .get(&crew)
                .expect("carried sheet has published actual holds");
            assert!(
                h.phase != RELEASED && !h.holds.is_empty(),
                "no unsupported interval before release"
            );
            let held = node.place().unwrap();
            let crew_pose = sim::ground::scene::xform_to(
                tree,
                tree.handle(crew).unwrap(),
                tree.handle(c.w.ground).unwrap(),
            )
            .unwrap();
            let actual = (
                crew_pose.point(held.position).unwrap(),
                crew_pose.rot.then(held.orientation).unwrap(),
            );
            for hold in &h.holds {
                assert!(
                    belongs(tree, hold.body, crew),
                    "actual holder remains a member"
                );
                let feet = bodies
                    .get(&hold.body)
                    .expect("published necessary holder body");
                assert!(matches!(feet.support, Support::Surface { height: 0, .. }));
                worldd::assembly::out_of_reach(
                    &[worldd::assembly::Carrier {
                        body: hold.body,
                        feet: feet.position,
                        reach: 2_060_000,
                        grip: hold.middle(),
                        hands: Some(hold.hands),
                    }],
                    actual,
                )
                .expect("real support contact throughout lowering");
            }
            for effect in part
                .effects
                .iter()
                .filter(|e| e.envelope.sequence >= before)
            {
                if let replica::effects::Body::Changes(changes) = &effect.body {
                    for change in changes {
                        if let replica::effects::Change::Motion(m) = &change.change
                            && m.node == crew
                            && m.pose.frame.node == c.w.ground
                        {
                            lowering_samples.insert(m.at, m.pose.position.y);
                        }
                    }
                }
            }
        }
        for effect in &part.effects {
            if effect.envelope.sequence >= quiet {
                assert!(
                    effect
                        .events
                        .iter()
                        .flatten()
                        .all(|e| e.name.as_str() != "souls:member-step"),
                    "construction never restarts after every parent join is withdrawn"
                );
            }
        }
    }
    assert!(
        pending_seen,
        "the last necessary holder's Leave retains durable answer authority"
    );
    assert!(
        lowering_samples
            .iter()
            .zip(lowering_samples.iter().skip(1))
            .any(|((t0, y0), (t1, y1))| t1 > t0 && y1 < y0),
        "safe release publishes distinct native times and decreasing heights: {lowering_samples:?}"
    );
    for (i, got) in leaves {
        let soul = c.hands[i].soul;
        let intent = parts
            .iter()
            .flat_map(|p| &p.effects)
            .find_map(|effect| {
                if got.entries.contains(&effect.envelope.sequence)
                    && effect.envelope.actor == replica::effects::Actor::Soul(soul)
                    && let Cause::Intent(id) = effect.envelope.cause
                {
                    return Some(id);
                }
                None
            })
            .expect("Leave completion keeps its original Soul and intent");
        let terminal = parts.iter().flat_map(|p| match p.rest.get(&answers::ANSWERED) {
            Some(Value::Array(rows)) => rows.as_slice(), _ => &[],
        }).filter(|row| {
            let Value::Map(row) = row else { return false; };
            row.get(&3) == Some(&intent.to_value()) && matches!(row.get(&4), Some(Value::Bytes(frame)) if !answers::is_progress(frame))
        }).count();
        assert_eq!(
            terminal, 1,
            "each original Leave has exactly one durable completion"
        );
        if holders.contains(&i) {
            let mut at_answer = replica::apply::Replica::start(copy.header().stored()).unwrap();
            let mut contact = None;
            for part in &parts {
                at_answer.apply(part).unwrap();
                for event in part.effects.iter().flat_map(|e| e.events.iter().flatten()) {
                    if event.name.as_str() == GRIPS
                        && event.fields.get(&1) == Some(&crew.to_value())
                    {
                        contact = Holds::read(&Value::Map(event.fields.clone()));
                    }
                }
                let ended = match part.rest.get(&answers::ANSWERED) {
                    Some(Value::Array(rows)) => rows.iter().any(|row| {
                        let Value::Map(row) = row else { return false; };
                        row.get(&3) == Some(&intent.to_value()) && matches!(row.get(&4), Some(Value::Bytes(frame)) if !answers::is_progress(frame))
                    }),
                    _ => false,
                };
                if ended {
                    let t = at_answer.tree();
                    let node = t.node(t.handle(load).unwrap()).unwrap();
                    if node.parent() == Some(crew) {
                        let h = contact.as_ref().expect("remaining physical support");
                        assert!(h.phase != RELEASED && !h.holds.is_empty());
                        assert!(
                            h.holds.iter().all(|hold| hold.body != body_of(&c.w, soul)),
                            "a completed departure never remains a fabricated holder"
                        );
                    } else {
                        assert_eq!(
                            node.parent(),
                            Some(c.w.ground),
                            "the final necessary departure follows physical release"
                        );
                    }
                    assert!(!belongs(t, body_of(&c.w, soul), parent));
                    break;
                }
            }
        }
    }
    let tree = replay.tree();
    for p in &c.places {
        let node = tree
            .node(
                tree.handle(c.parts[&p.name])
                    .expect("all original materials retained"),
            )
            .unwrap();
        assert_eq!(replica::world_model::plain(node.kind().as_str()), p.kind);
    }
    assert!(
        worldd::engine::steps::pending_member_leave_answers(tree)
            .unwrap()
            .is_empty()
    );
    quiet
}

/// Observe two native frame seats and the first high-left seat or named refusal.
/// Reuses the fifth-place audit with no low-beam prefix or placement commands.
fn high_first_prefix(c: &super::member_steps::Case, seconds: u64) {
    high_first_audit(c, seconds, false);
}

// Same recipe and native audit, with the full case continuing after the third seat.
fn high_first_audit(c: &super::member_steps::Case, seconds: u64, all: bool) {
    high_first_audit_from(c, seconds, all, None);
}

// The optional target identifies an authored static fixture, never a restored checkpoint.
fn high_first_audit_from(
    c: &super::member_steps::Case,
    seconds: u64,
    all: bool,
    only: Option<&[&str]>,
) {
    assert!(high_first_observe(c, seconds, all, only, false).is_none());
}

// A real executed prefix shares every full-case audit; no authored static targets are skipped.
fn high_first_audit_through(c: &super::member_steps::Case, seconds: u64, places: usize) {
    assert!((3..=c.places.len()).contains(&places));
    assert!(high_first_observe_until(c, seconds, true, None, false, Some(places)).is_none());
}

// The named-wait control shares every existing native audit up to its explicit pause endpoint.
fn high_first_observe(
    c: &super::member_steps::Case,
    seconds: u64,
    all: bool,
    only: Option<&[&str]>,
    wait: bool,
) -> Option<(super::Id, String, String)> {
    high_first_observe_until(c, seconds, all, only, wait, None)
}

// This is an audit of emitted sheet Take tracks, not the held-height admission check.
// Its geometry stays in the prepared flat ground's frame, including boxes below a step.
struct SheetLiftAudit {
    stock: super::Id,
    since: i64,
    load: sim::activity::carry::Load,
    last: (super::Vec3, super::Quat),
    fixed: sim::activity::carry::Fixed,
    samples: usize,
    last_at: i64,
}

fn sheet_lift_fixed(
    c: &super::member_steps::Case,
    tree: &replica::tree::Tree,
    entries: &super::json::Value,
    stock: super::Id,
) -> sim::activity::carry::Fixed {
    use super::*;
    use sim::activity::carry::{Fixed, Load, outline_at};
    use sim::ground::scene::{F_SOLIDS, Scene, carried, xform_to};
    let scene = Scene::of(tree, c.w.ground).expect("sheet lift native ground geometry");
    let mut quads: Vec<_> = scene.solids.iter().map(|s| s.ring).collect();
    let mut bands: Vec<_> = scene.solids.iter().map(|s| [s.y0, s.y1]).collect();
    let ground = tree.handle(c.w.ground).unwrap();
    for id in c.parts.values() {
        let Some(h) = tree.handle(*id) else { continue };
        let node = tree.node(h).unwrap();
        if *id == stock {
            assert!(
                carried(tree, h),
                "audited material must exclude itself natively"
            );
            continue;
        }
        assert!(
            !carried(tree, h),
            "another moving material needs a separate audit"
        );
        // Native field-12 geometry (including an explicit empty list) is authoritative.
        // Thin imported parts without it still occupy their entry's real bounds.
        if node.fields().contains_key(&F_SOLIDS) {
            continue;
        }
        let entry = entries
            .get(replica::world_model::plain(node.kind().as_str()))
            .unwrap();
        let load = Load::of(entry)
            .unwrap()
            .held_at(Vec3::ZERO, Quat::IDENTITY)
            .unwrap();
        let at = xform_to(tree, h, ground).unwrap();
        let [_, x, _, z] = at.rot.parts();
        assert_eq!(
            (x, z),
            (0, 0),
            "thin fixed material needs exact yaw geometry"
        );
        let (quad, band) = outline_at(&load, (at.pos, at.rot), 0).unwrap();
        quads.push(quad);
        bands.push(band);
    }
    Fixed::with_heights(quads, bands)
}

#[allow(clippy::too_many_arguments)]
fn audit_sheet_lifts(
    c: &super::member_steps::Case,
    tree: &replica::tree::Tree,
    entries: &super::json::Value,
    part: &replica::effects::Part,
    journal_cursor: usize,
    holds: &super::BTreeMap<super::Id, sim::activity::carry::grips::Holds>,
    lifts: &mut super::BTreeMap<super::Id, SheetLiftAudit>,
    completed: &mut std::collections::BTreeSet<super::Id>,
) {
    use super::*;
    use replica::effects::{Body, Change};
    use sim::activity::carry::{Load, grips, node_way, outline_at};
    use sim::ground::scene::xform_to;
    for (crew, h) in holds {
        if h.phase != grips::LIFT || lifts.get(crew).is_some_and(|old| old.since == h.since) {
            continue;
        }
        let Some(material) = tree.handle(h.load).and_then(|n| tree.node(n)) else {
            continue;
        };
        if replica::world_model::plain(material.kind().as_str()) != "mars:plywood_sheet" {
            continue;
        }
        assert!(
            c.parts.values().any(|id| *id == h.load),
            "lift preserves an actual authored stock"
        );
        assert!(
            !lifts.contains_key(crew),
            "a new Take cannot hide an unfinished lift"
        );
        completed.remove(&h.load);
        assert_eq!(material.parent(), Some(*crew));
        let held = material.place().unwrap();
        assert_eq!(material.slot(), Some(sim::activity::carry::SLOT));
        let entry = entries.get("mars:plywood_sheet").unwrap();
        let load = Load::of(entry)
            .unwrap()
            .held_at(held.position, held.orientation)
            .unwrap();
        let middle = held
            .position
            .plus(held.orientation.rotate(load.middle).unwrap())
            .unwrap();
        assert_eq!(
            (middle.x, middle.z),
            (0, 0),
            "outline uses the actual centered slot"
        );
        let at = xform_to(
            tree,
            tree.handle(*crew).unwrap(),
            tree.handle(c.w.ground).unwrap(),
        )
        .unwrap();
        let fixed = sheet_lift_fixed(c, tree, entries, h.load);
        // The initial Take commit changes parent without moving the material. Capture its
        // actual starting pose even when that commit contains Create rather than Motion.
        let mut first = (at.pos, at.rot);
        for e in &part.effects {
            if let Body::Changes(changes) = &e.body {
                for change in changes {
                    if let Change::Motion(m) = &change.change
                        && m.node == *crew
                        && e.envelope.at == h.since
                    {
                        first = (m.pose.position, m.pose.orientation);
                        assert_eq!(m.pose.frame.node, c.w.ground);
                    }
                }
            }
        }
        lifts.insert(
            *crew,
            SheetLiftAudit {
                stock: h.load,
                since: h.since,
                load,
                last: first,
                fixed,
                samples: 0,
                last_at: h.since,
            },
        );
        eprintln!(
            "sheet Take audit starts record={journal_cursor} stock={:?} crew={crew:?} since={} until={:?}",
            h.load, h.since, h.until
        );
    }
    for (crew, lift) in lifts.iter_mut() {
        let material = tree
            .node(tree.handle(lift.stock).expect("lift material retained"))
            .unwrap();
        assert_eq!(
            material.parent(),
            Some(*crew),
            "lift material remains in its crew"
        );
        let held = material.place().unwrap();
        let current = Load::of(entries.get("mars:plywood_sheet").unwrap())
            .unwrap()
            .held_at(held.position, held.orientation)
            .unwrap();
        assert_eq!(
            current, lift.load,
            "Take slot cannot change during its audit"
        );
        let fixed = sheet_lift_fixed(c, tree, entries, lift.stock);
        assert_eq!(
            fixed, lift.fixed,
            "fixed geometry changed during a sheet lift"
        );
        let check = |at: (Vec3, Quat)| {
            let [_, x, _, z] = at.1.parts();
            let [_, mx, _, mz] = at.1.then(lift.load.turn).unwrap().parts();
            assert_eq!(
                (x, z, mx, mz),
                (0, 0, 0, 0),
                "sheet lift audit requires actual yaw-only material"
            );
            let (quad, band) = outline_at(&lift.load, at, 0).unwrap();
            assert!(
                lift.fixed.hit_but(&quad, band, &[]).is_none(),
                "sheet Take material overlap record={journal_cursor} stock={:?} crew={crew:?} at={at:?} band={band:?} hit={:?}",
                lift.stock,
                lift.fixed.hit_but(&quad, band, &[])
            );
        };
        check(lift.last);
        for e in &part.effects {
            let Body::Changes(changes) = &e.body else {
                continue;
            };
            for change in changes {
                let Change::Motion(m) = &change.change else {
                    continue;
                };
                if m.node != *crew || e.envelope.at < lift.since {
                    continue;
                }
                assert_eq!(m.pose.frame.node, c.w.ground);
                let at = (m.pose.position, m.pose.orientation);
                check(at);
                node_way(&lift.fixed, &lift.load, 0, lift.last, at).unwrap_or_else(|r|
                    panic!("sheet Take swept overlap record={journal_cursor} stock={:?} crew={crew:?} from={:?} to={at:?}: {r}", lift.stock, lift.last));
                lift.last = at;
                lift.last_at = e.envelope.at;
                lift.samples += 1;
            }
        }
    }
    lifts.retain(|crew, lift| {
        if holds
            .get(crew)
            .is_some_and(|h| h.phase == grips::LIFT && h.since == lift.since)
        {
            return true;
        }
        assert!(
            lift.samples > 0,
            "lift finished without actual audited Motion"
        );
        if let Some(h) = holds.get(crew).filter(|h| h.phase == grips::CARRY) {
            assert_eq!(h.load, lift.stock, "completed lift retains its material");
            assert_eq!(
                lift.last_at, h.since,
                "completed lift lacks its terminal Motion"
            );
            completed.insert(lift.stock);
        }
        eprintln!(
            "sheet Take audit ends record={journal_cursor} stock={:?} crew={crew:?} samples={}",
            lift.stock, lift.samples
        );
        false
    });
}

fn high_first_observe_until(
    c: &super::member_steps::Case,
    seconds: u64,
    all: bool,
    only: Option<&[&str]>,
    wait: bool,
    stop_after: Option<usize>,
) -> Option<(super::Id, String, String)> {
    use super::*;
    use sim::activity::carry::grips::{self, Holds};
    use std::collections::BTreeSet;
    let entries = json::Value::Obj(seeded_entries(&c.w));
    let structure = sim::structure::Structure::from_entries(&entries);
    let (end, _) = served_copy(&c.w);
    assert!(
        structure.is_assembly(
            end.tree()
                .node(end.tree().handle(c.site).unwrap())
                .unwrap()
                .kind()
                .as_str()
        ),
        "support rule recognizes the actual reordered plan"
    );
    let mut copy = replica::apply::Replica::start(end.header().stored()).unwrap();
    let mut bodies = BTreeMap::new();
    let mut holds = BTreeMap::<Id, Holds>::new();
    let mut sheet_lifts = BTreeMap::new();
    let mut audited_sheet_lifts = BTreeSet::new();
    let mut consumed = 0;
    let mut selected = None;
    let mut high_seen = only.is_some();
    let mut selected_stocks = BTreeSet::new();
    let mut current_selected = None;
    let mut seated = BTreeMap::new();
    let mut frames = BTreeMap::new();
    let mut retained_materials = BTreeSet::new();
    let mut deadline = Instant::now() + Duration::from_secs(seconds);
    let high_slot = c
        .places
        .iter()
        .find(|p| p.name == "beam_1_high_l")
        .unwrap()
        .number;
    loop {
        let records: Vec<_> = sim::log::recover(&std::fs::read(c.w.dir.join("log")).unwrap())
            .unwrap()
            .records
            .into_iter()
            .filter(|r| !sim::recorder::is_input(r))
            .map(|r| replica::effects::Part::read(&r).unwrap())
            .collect();
        for (record, part) in records.iter().enumerate().skip(consumed) {
            if record == 0 {
                // Durable imported genesis is replayed, not prospectively admitted again.
                // Its inherited legacy-yard support inconsistency remains uncertified.
                assert_eq!(part.effects.len(), 63, "the exact imported baseline");
                for (sequence, effect) in part.effects.iter().enumerate() {
                    assert_eq!(effect.envelope.sequence, sequence as u64);
                    assert_eq!(effect.envelope.at, 0);
                    assert_eq!(effect.envelope.cause, replica::effects::Cause::World);
                    assert_eq!(effect.envelope.actor, replica::effects::Actor::World);
                    assert!(
                        effect
                            .events
                            .iter()
                            .flatten()
                            .all(|event| !event.name.as_str().starts_with("souls:activity-")),
                        "imported baseline has no activity events"
                    );
                }
                copy.apply(part).unwrap();
                let tree = copy.tree();
                let site = tree.handle(c.site).expect("imported target plan");
                assert!(
                    tree.children(site).unwrap().is_empty(),
                    "imported target plan is empty"
                );
                assert!(
                    c.parts.values().all(|id| tree.handle(*id).is_none()),
                    "none of the thirteen new stocks exists in the baseline"
                );
            } else {
                structure
                    .check(copy.tree(), &part.effects)
                    .unwrap_or_else(|e| panic!("first high-first support failure: {e}"));
                copy.apply(part).unwrap();
            }
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    bodies.insert(body, pose);
                }
            }
            for event in part.effects.iter().flat_map(|e| e.events.iter().flatten()) {
                if event.name.as_str() == grips::GRIPS {
                    let crew = replica::effects::read_id(event.fields.get(&1).unwrap()).unwrap();
                    let h = Holds::read(&Value::Map(event.fields.clone())).unwrap();
                    if all && h.phase != grips::RELEASED && c.parts.values().any(|id| *id == h.load)
                    {
                        selected_stocks.insert(h.load);
                        if copy
                            .tree()
                            .handle(h.load)
                            .and_then(|n| copy.tree().node(n))
                            .is_some_and(|n| n.parent() != Some(c.site))
                        {
                            current_selected = Some(h.load);
                        }
                    }
                    if (!all || !high_seen)
                        && h.phase != grips::RELEASED
                        && c.places
                            .iter()
                            .any(|p| p.kind == "mars:deck_beam" && c.parts[&p.name] == h.load)
                    {
                        assert_eq!(
                            *selected.get_or_insert(h.load),
                            h.load,
                            "the first high-left operation changed selected stock"
                        );
                    }
                    holds.insert(crew, h);
                }
            }
            let tree = copy.tree();
            audit_sheet_lifts(
                c,
                tree,
                &entries,
                part,
                record,
                &holds,
                &mut sheet_lifts,
                &mut audited_sheet_lifts,
            );
            for place in c.places.iter().filter(|p| p.name.starts_with("frame_")) {
                let name = place.name.as_str();
                let slot = place.number;
                if let Some(stock) = worldd::assembly::in_slot(tree, c.site, slot) {
                    assert!(c.parts.values().any(|id| *id == stock));
                    assert_eq!(
                        *frames.entry(name).or_insert(stock),
                        stock,
                        "a completed frame changed its original stock"
                    );
                } else {
                    assert!(
                        !frames.contains_key(name),
                        "a completed frame lost its stock"
                    );
                }
            }
            // Audit identities throughout setup and every later native/body-only Part.
            for p in &c.places {
                let stock = c.parts[&p.name];
                if let Some(node) = tree.handle(stock).and_then(|h| tree.node(h)) {
                    retained_materials.insert(stock);
                    assert_eq!(replica::world_model::plain(node.kind().as_str()), p.kind);
                } else {
                    assert!(
                        !retained_materials.contains(&stock),
                        "original material disappeared"
                    );
                }
            }
            if all {
                let plan_kind = tree
                    .node(tree.handle(c.site).unwrap())
                    .unwrap()
                    .kind()
                    .as_str()
                    .to_owned();
                for p in &c.places {
                    let Some(stock) = worldd::assembly::in_slot(tree, c.site, p.number) else {
                        assert!(
                            !seated.contains_key(&p.name),
                            "completed place lost stock: {}",
                            p.name
                        );
                        continue;
                    };
                    assert!(c.parts.values().any(|id| *id == stock));
                    let node = tree.node(tree.handle(stock).unwrap()).unwrap();
                    assert_eq!(replica::world_model::plain(node.kind().as_str()), p.kind);
                    assert_eq!(node.place().unwrap().support, Support::Slot);
                    if let Some(previous) = seated.get(&p.name) {
                        assert_eq!(
                            *previous, stock,
                            "completed place changed stock: {}",
                            p.name
                        );
                    } else {
                        if only.is_some_and(|targets| !targets.contains(&p.name.as_str())) {
                            assert_eq!(stock, c.parts[&p.name], "authored static stock");
                            assert!(
                                c.joins.values().all(|join| !part
                                    .effects
                                    .iter()
                                    .any(|e| e.envelope.cause
                                        == replica::effects::Cause::Intent(*join))),
                                "static fixture must precede participant work"
                            );
                        } else {
                            assert!(
                                selected_stocks.contains(&stock),
                                "seat lacks native stock selection"
                            );
                            if p.kind == "mars:plywood_sheet" {
                                assert!(
                                    audited_sheet_lifts.contains(&stock),
                                    "seated sheet lacks a completed actual-height Take audit"
                                );
                            }
                            if let Some(targets) = only {
                                assert!(
                                    targets.iter().any(|name| c.parts[*name] == stock),
                                    "native selection must use an exact loose stock"
                                );
                                if targets.len() == 1 {
                                    assert_eq!(stock, c.parts[&p.name], "exact loose target stock");
                                }
                            }
                            assert!(part.effects.iter().any(|e| matches!(e.envelope.cause,
                                replica::effects::Cause::Intent(id) if c.joins.values().any(|join| *join == id)
                            )), "seating has no original join authority: {}", p.name);
                        }
                        assert!(!seated.values().any(|id| *id == stock), "stock used twice");
                        eprintln!(
                            "high-first seated {} using actual stock {}",
                            p.name,
                            c.parts.iter().find(|(_, id)| **id == stock).unwrap().0
                        );
                        seated.insert(p.name.clone(), stock);
                        // Each new operation keeps the existing 90-second bound.
                        deadline = Instant::now() + Duration::from_secs(seconds);
                        current_selected = None;
                    }
                    let authored_joins = structure.plan_joins(&plan_kind, p.number);
                    if only.is_some_and(|targets| targets.contains(&p.name.as_str())) {
                        assert_eq!(
                            authored_joins.len(),
                            3,
                            "all three final-sheet joist joints"
                        );
                    }
                    for other_slot in authored_joins {
                        if let Some(other) = worldd::assembly::in_slot(tree, c.site, other_slot) {
                            assert!(
                                tree.links_at(stock)
                                    .iter()
                                    .any(|link| tree.ty(link).as_str() == "mars:joint"
                                        && link.other == other),
                                "completed places lack an authored actual joint: {}",
                                p.name
                            );
                        }
                    }
                }
            }
            let mut frame_holders = BTreeSet::new();
            for (crew, h) in &holds {
                if h.phase == grips::RELEASED || h.holds.is_empty() {
                    continue;
                }
                let Some(activity) = tree.handle(*crew).and_then(|n| tree.node(n)) else {
                    continue;
                };
                let Some(load) = tree.handle(h.load).and_then(|n| tree.node(n)) else {
                    continue;
                };
                let frame = frames.values().any(|id| *id == h.load);
                if frame
                    && activity.parent() == Some(h.load)
                    && activity.fields().get(&replica::activity::F_STATE) == Some(&Value::Uint(2))
                {
                    frame_holders.insert(h.load);
                }
                let pose = if load.parent() == Some(*crew) {
                    assert_eq!(load.slot(), Some(sim::activity::carry::SLOT));
                    let held = load.place().expect("carried load placement");
                    assert_eq!(held.support, Support::Slot);
                    let crew_pose = sim::ground::scene::xform_to(
                        tree,
                        tree.handle(*crew).unwrap(),
                        tree.handle(c.w.ground).unwrap(),
                    )
                    .unwrap();
                    sim::ground::scene::Xform {
                        pos: crew_pose.point(held.position).unwrap(),
                        rot: crew_pose.rot.then(held.orientation).unwrap(),
                    }
                } else {
                    sim::ground::scene::xform_to(
                        tree,
                        tree.handle(load.id()).unwrap(),
                        tree.handle(c.w.ground).unwrap(),
                    )
                    .unwrap()
                };
                for hold in &h.holds {
                    assert!(
                        tree.links_at(*crew)
                            .iter()
                            .any(|link| tree.ty(link).as_str() == replica::activity::MEMBER
                                && link.other == hold.body),
                        "active hold lacks a real member"
                    );
                    assert!(
                        c.joins.contains_key(&hold.body),
                        "active holder is not an original participant"
                    );
                    let feet = bodies
                        .get(&hold.body)
                        .expect("recorded active carrier body");
                    assert!(
                        matches!(feet.support, Support::Surface { height: 0, .. }),
                        "active carrier loses ground support"
                    );
                    worldd::assembly::out_of_reach(
                        &[worldd::assembly::Carrier {
                            body: hold.body,
                            feet: feet.position,
                            reach: 2_060_000,
                            grip: hold.middle(),
                            hands: Some(hold.hands),
                        }],
                        (pose.pos, pose.rot),
                    )
                    .unwrap_or_else(|e| panic!("first high-first contact failure: {e}"));
                }
            }
            if all {
                let braced = structure
                    .braced(tree, c.site)
                    .expect("actual plan brace facts");
                for (name, stock) in &frames {
                    let slot = c.places.iter().find(|p| p.name == *name).unwrap().number;
                    assert!(
                        braced.contains(&slot) || frame_holders.contains(stock),
                        "unbraced frame lacks a real supported holder"
                    );
                }
            } else {
                assert_eq!(
                    frame_holders.len(),
                    frames.len(),
                    "every seated frame retains a real supported holder"
                );
            }
            if all || frames.len() == 2 {
                for event in part.effects.iter().flat_map(|e| e.events.iter().flatten()) {
                    if event.name.as_str() == "souls:member-waiting" {
                        let Some(Value::Bytes(code)) = event.fields.get(&2) else {
                            panic!("first high-left wait has no named code: {event:?}");
                        };
                        let Some(Value::Bytes(reason)) = event.fields.get(&3) else {
                            panic!("first high-left wait has no detail: {event:?}");
                        };
                        if all
                            && frames.len() < 2
                            && code.as_slice() == b"member.pose"
                            && reason.as_slice() == b"a slot its parent does not have"
                        {
                            eprintln!(
                                "known early recovered transition: member.pose: a slot its parent does not have"
                            );
                            continue;
                        }
                        if all
                            && (frames.len() < 2 || only.is_some())
                            && code.as_slice() == b"member.crew-missing"
                        {
                            let activity =
                                replica::effects::read_id(event.fields.get(&1).unwrap()).unwrap();
                            // Sequential joins may briefly publish insufficient-crew waits.
                            let joined_original_members = tree
                                .links_at(activity)
                                .iter()
                                .filter(|link| {
                                    tree.ty(link).as_str() == replica::activity::MEMBER
                                        && c.joins.contains_key(&link.other)
                                })
                                .count();
                            if joined_original_members < 4 {
                                continue;
                            }
                        }
                        if wait {
                            let activity =
                                replica::effects::read_id(event.fields.get(&1).unwrap()).unwrap();
                            return Some((
                                activity,
                                String::from_utf8(code.clone()).unwrap(),
                                String::from_utf8(reason.clone()).unwrap(),
                            ));
                        }
                        panic!(
                            "high-first admission refusal {}: {}; place {:?}; selected stock {:?}",
                            String::from_utf8_lossy(code),
                            String::from_utf8_lossy(reason),
                            if all {
                                c.places
                                    .iter()
                                    .find(|p| !seated.contains_key(&p.name))
                                    .map(|p| p.name.as_str())
                            } else {
                                Some("beam_1_high_l")
                            },
                            (if all { current_selected } else { selected }).and_then(|id| c
                                .parts
                                .iter()
                                .find(|(_, stock)| **stock == id)
                                .map(|(name, _)| name.as_str()))
                        );
                    }
                }
            }
            if !high_seen && let Some(high) = worldd::assembly::in_slot(tree, c.site, high_slot) {
                assert_eq!(
                    selected,
                    Some(high),
                    "third seat uses the actually selected stock"
                );
                assert!(c.parts.values().any(|id| *id == high));
                assert_eq!(frames.len(), 2);
                assert!(!frames.values().any(|id| *id == high));
                for frame in frames.values() {
                    assert!(
                        tree.links_at(high)
                            .iter()
                            .any(|link| tree.ty(link).as_str() == "mars:joint"
                                && link.other == *frame),
                        "third commit lacks one of its two actual frame joints"
                    );
                }
                assert!(part.effects.iter().any(|e| matches!(e.envelope.cause,
                    replica::effects::Cause::Intent(id) if c.joins.values().any(|join| *join == id)
                )), "third seating has no original join authority");
                eprintln!(
                    "high-first seated actual stock {}",
                    c.parts.iter().find(|(_, stock)| **stock == high).unwrap().0
                );
                for p in &c.places {
                    let node = tree
                        .node(
                            tree.handle(c.parts[&p.name])
                                .expect("all thirteen original stocks retained"),
                        )
                        .unwrap();
                    assert_eq!(replica::world_model::plain(node.kind().as_str()), p.kind);
                }
                if !all {
                    return None;
                }
                high_seen = true;
            }
            if all && seated.len() == stop_after.unwrap_or(c.places.len()) {
                assert!(high_seen);
                assert_eq!(retained_materials.len(), c.parts.len());
                if let Some(places) = stop_after {
                    assert!(
                        c.places
                            .iter()
                            .take(places)
                            .all(|place| seated.contains_key(&place.name)),
                        "the exact authored prefix must be natively seated"
                    );
                }
                return None;
            }
        }
        consumed = records.len();
        assert!(
            Instant::now() < deadline,
            "high-first operation timed out; completed places: {:?}",
            seated.keys().collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[path = "member_bay_stock.rs"]
pub(super) mod v1_stock;

/// Frozen Task 4 setupParts(single_bay, fixture-ground), source 79937521.
/// Translate its ROW=[4,8.5] into the test world's site; leave ordinary creator resting conversion to the server.
pub(super) fn canonical_preparation(place: &str, kind: &str) -> (super::Vec3, super::Quat) {
    const BYTES: &str = include_str!("member_bay_preparation_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(BYTES.as_bytes())),
        "d7ea20c5aa184c267a1b6364d7cdb2c0384513efd01a6723ad700049061411f6"
    );
    preparation_at(BYTES, place, kind)
}

pub(super) fn preparation_at(bytes: &str, place: &str, kind: &str) -> (super::Vec3, super::Quat) {
    let all = super::json::parse(bytes).unwrap();
    let op = all
        .arr()
        .unwrap()
        .iter()
        .find(|row| row.get("place").and_then(super::json::Value::str) == Some(place))
        .unwrap()
        .get("op")
        .unwrap();
    assert_eq!(op.get("kind").and_then(super::json::Value::str), Some(kind));
    let at = op.get("at").unwrap().arr().unwrap();
    let mm = |n: &super::json::Value| (n.to_json().parse::<f64>().unwrap() * 1000.0).round() as i64;
    let position = super::v3(
        (testworld::SITE_X + mm(&at[0]) - 4000) * 1000,
        mm(&at[1]) * 1000,
        (testworld::YARD_Z + mm(&at[2]) - 8500) * 1000,
    );
    let yaw = op
        .get("yaw")
        .map_or(0, |n| n.to_json().parse::<i64>().unwrap());
    (position, super::Quat::from_yaw_mdeg(yaw).unwrap())
}

#[test]
fn a0_v1_left_low_beam_with_canonical_preparation() {
    let mut c = super::member_steps::Case::exact_plan(
        "ms-v1-left",
        include_str!("member_bay_single_v1.json"),
        4,
    );
    c.join();
    c.filled_places(&["frame_2", "frame_1", "beam_1_low_l"], 90);
    c.replay();
}

/// Prepared-site contract (#5734): the original layout remains an explicit physical refusal control.
/// Historical positive source and 3/4 RED: https://github.com/soulsimulation/souls/commit/684f9a9fe6b469b405108d64957fb342dee43e2f
/// The valid 4064 mm / 3743 mm refusal is preserved, not relabelled as a completed right beam.
#[test]
fn a1_v1_original_preparation_refuses_right_low_beam_after_three_places() {
    use super::*;
    const PLAN: &str = include_str!("member_bay_single_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "9cceac3e9c9e7c8141741105f305374f6138f17b3d4804d20807e4707d54c62b"
    );
    let mut c = super::member_steps::Case::exact_plan("ms-v1-r", PLAN, 4);
    assert_eq!(c.places.len(), 13);
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    let deadline = Instant::now() + Duration::from_secs(90);
    let refusal = loop {
        let refusal = logged(&c.w)
            .into_iter()
            .flat_map(|p| p.effects)
            .flat_map(|e| e.events.into_iter().flatten())
            .find_map(|event| {
                if event.name.as_str() == "souls:member-waiting"
                    && event.fields.get(&2) == Some(&Value::Bytes(b"part.out-of-reach".to_vec()))
                    && let Some(Value::Bytes(reason)) = event.fields.get(&3)
                {
                    Some(String::from_utf8(reason.clone()).unwrap())
                } else {
                    None
                }
            });
        if let Some(reason) = refusal {
            break reason;
        }
        assert!(
            Instant::now() < deadline,
            "original layout never published its named right-beam refusal"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(refusal.contains("4064 mm"), "{refusal}");
    assert!(refusal.contains("3743 mm"), "{refusal}");
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    let (copy, _) = served_copy(&c.w);
    let tree = copy.tree();
    for (place, stock) in [
        ("frame_2", "frame_1"),
        ("frame_1", "frame_2"),
        ("beam_1_low_l", "beam_1_low_r"),
    ] {
        let slot = c.places.iter().find(|p| p.name == place).unwrap().number;
        assert_eq!(
            worldd::assembly::in_slot(tree, c.site, slot),
            Some(c.parts[stock]),
            "original three-place identity at {place}"
        );
    }
    let right = c
        .places
        .iter()
        .find(|p| p.name == "beam_1_low_r")
        .unwrap()
        .number;
    assert_eq!(worldd::assembly::in_slot(tree, c.site, right), None);
    for p in &c.places {
        let node = tree
            .node(
                tree.handle(c.parts[&p.name])
                    .expect("all original material retained"),
            )
            .unwrap();
        assert_eq!(replica::world_model::plain(node.kind().as_str()), p.kind);
    }
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.replay();
}

/// Separate authored staging case; the historical four-place RED remains pinned at 684f9a9.
#[test]
fn a1_v1_right_low_beam_with_eastern_preparation_after_four_joins() {
    const PLAN: &str = include_str!("member_bay_single_v1.json");
    const ORIGINAL: &str = include_str!("member_bay_preparation_v1.json");
    const EASTERN: &str = include_str!("member_bay_preparation_eastern_v1.json");
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "9cceac3e9c9e7c8141741105f305374f6138f17b3d4804d20807e4707d54c62b"
    );
    // Only these two x coordinates differ; every other setup byte is retained.
    assert_eq!(
        EASTERN,
        ORIGINAL
            .replacen("\"at\":[0.5,0,8.5]", "\"at\":[7.6,0,8.5]", 1)
            .replacen("\"at\":[0.3999999999999999,0,8.5]", "\"at\":[8.2,0,8.5]", 1)
    );
    let mut c = super::member_steps::Case::exact_plan_with_preparation("ms-v1-e", PLAN, EASTERN, 4);
    assert_eq!(c.places.len(), 13);
    assert_eq!(c.parts.len(), 13);
    // The retained RED journal, native seating and both joints establish these stock assignments.
    // Its first left beam used the original x=6.4 stock, not the stock named for its destination.
    let expected = [
        ("frame_2", c.parts["frame_1"]),
        ("frame_1", c.parts["frame_2"]),
        ("beam_1_low_l", c.parts["beam_1_low_r"]),
        ("beam_1_low_r", c.parts["beam_1_high_r"]),
    ];
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    eastern_prefix(&c, &expected, 90);
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|h| h.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// Observe native commits through the fourth seat and release of its working beam crew.
/// This sends no command and stops on the first identity, support or contact discrepancy.
fn eastern_prefix(c: &super::member_steps::Case, expected: &[(&str, super::Id); 4], seconds: u64) {
    use super::*;
    use sim::activity::carry::grips::{self, Holds};
    use std::collections::BTreeSet;
    let (end, _) = served_copy(&c.w);
    let entries = json::Value::Obj(seeded_entries(&c.w));
    let structure = sim::structure::Structure::from_entries(&entries);
    let mut copy = replica::apply::Replica::start(end.header().stored()).unwrap();
    assert!(
        structure.is_assembly(
            end.tree()
                .node(end.tree().handle(c.site).unwrap())
                .unwrap()
                .kind()
                .as_str()
        ),
        "the replay support rule must recognize the actual plan"
    );
    let mut consumed = 0;
    let mut bodies = BTreeMap::new();
    let mut holds = BTreeMap::<Id, Holds>::new();
    let mut right_crew = None;
    let beam_stock: BTreeSet<_> = c
        .places
        .iter()
        .filter(|p| p.kind == "mars:deck_beam")
        .map(|p| c.parts[&p.name])
        .collect();
    let mut contacted = BTreeSet::new();
    let mut fourth_commit = false;
    let mut retained_places = BTreeSet::new();
    let deadline = Instant::now() + Duration::from_secs(seconds);
    let frames = [expected[0].1, expected[1].1];
    loop {
        let records: Vec<_> = sim::log::recover(&std::fs::read(c.w.dir.join("log")).unwrap())
            .unwrap()
            .records
            .into_iter()
            .filter(|r| !sim::recorder::is_input(r))
            .map(|r| replica::effects::Part::read(&r).unwrap())
            .collect();
        for (record, part) in records.iter().enumerate().skip(consumed) {
            if record == 0 {
                // Durable imported genesis is replayed, not prospectively admitted again.
                // Its inherited legacy-yard support inconsistency remains uncertified.
                assert_eq!(part.effects.len(), 63, "the exact imported baseline");
                for (sequence, effect) in part.effects.iter().enumerate() {
                    assert_eq!(effect.envelope.sequence, sequence as u64);
                    assert_eq!(effect.envelope.at, 0);
                    assert_eq!(effect.envelope.cause, replica::effects::Cause::World);
                    assert_eq!(effect.envelope.actor, replica::effects::Actor::World);
                    assert!(
                        effect
                            .events
                            .iter()
                            .flatten()
                            .all(|event| !event.name.as_str().starts_with("souls:activity-")),
                        "imported baseline has no activity events"
                    );
                }
                copy.apply(part).unwrap();
                let tree = copy.tree();
                let site = tree.handle(c.site).expect("imported target plan");
                assert!(
                    tree.children(site).unwrap().is_empty(),
                    "imported target plan is empty"
                );
                assert!(
                    c.parts.values().all(|id| tree.handle(*id).is_none()),
                    "none of the thirteen new stocks exists in the baseline"
                );
            } else if !part.effects.is_empty() {
                structure
                    .check(copy.tree(), &part.effects)
                    .unwrap_or_else(|e| panic!("first native prefix support failure: {e}"));
                copy.apply(part).unwrap();
            }
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    bodies.insert(body, pose);
                }
            }
            for event in part.effects.iter().flat_map(|e| e.events.iter().flatten()) {
                if event.name.as_str() == "souls:member-waiting" {
                    eprintln!(
                        "native waiting at {}: {:?}",
                        part.effects.last().unwrap().envelope.sequence,
                        event.fields
                    );
                }
                if event.name.as_str() == grips::GRIPS {
                    let crew = replica::effects::read_id(event.fields.get(&1).unwrap()).unwrap();
                    let h = Holds::read(&Value::Map(event.fields.clone())).unwrap();
                    let loose = copy
                        .tree()
                        .handle(h.load)
                        .and_then(|n| copy.tree().node(n))
                        .is_some_and(|n| n.parent() != Some(c.site));
                    if !fourth_commit
                        && beam_stock.contains(&h.load)
                        && h.phase != grips::RELEASED
                        && loose
                    {
                        let stock = if retained_places.contains("beam_1_low_l") {
                            expected[3].1
                        } else {
                            expected[2].1
                        };
                        assert_eq!(h.load, stock, "first wrong selected beam stock");
                    }
                    if h.load == expected[3].1 && loose && h.phase != grips::RELEASED {
                        right_crew = Some(crew);
                    }
                    holds.insert(crew, h);
                }
            }
            let tree = copy.tree();
            let mut seated = 0;
            for (name, stock) in expected {
                let slot = c.places.iter().find(|p| p.name == *name).unwrap().number;
                if let Some(actual) = worldd::assembly::in_slot(tree, c.site, slot) {
                    assert_eq!(actual, *stock, "first stock identity failure at {name}");
                    retained_places.insert(*name);
                    seated += 1;
                } else {
                    assert!(
                        !retained_places.contains(name),
                        "a completed placement lost its original stock"
                    );
                }
            }
            let braced = structure.braced(tree, c.site).unwrap_or_default();
            let mut supported_frames = BTreeSet::new();
            for frame in frames {
                let Some(node) = tree.handle(frame).and_then(|h| tree.node(h)) else {
                    continue;
                };
                if node.parent() != Some(c.site) {
                    continue;
                }
                assert_eq!(node.place().unwrap().support, Support::Slot);
                let mut real_holders = 0;
                for (crew, h) in &holds {
                    if h.load != frame || h.phase == grips::RELEASED || h.holds.is_empty() {
                        continue;
                    }
                    let Some(activity) = tree.handle(*crew).and_then(|h| tree.node(h)) else {
                        continue;
                    };
                    if activity.parent() != Some(frame)
                        || activity.fields().get(&replica::activity::F_STATE)
                            != Some(&Value::Uint(2))
                    {
                        continue;
                    }
                    let pose = sim::ground::scene::xform_to(
                        tree,
                        tree.handle(frame).unwrap(),
                        tree.handle(c.w.ground).unwrap(),
                    )
                    .unwrap();
                    for hold in &h.holds {
                        assert!(
                            tree.links_at(*crew)
                                .iter()
                                .any(|link| tree.ty(link).as_str() == replica::activity::MEMBER
                                    && link.other == hold.body),
                            "a stated holder has no actual membership"
                        );
                        assert!(
                            c.joins.contains_key(&hold.body),
                            "holder is not an original participant"
                        );
                        let feet = bodies.get(&hold.body).expect("recorded holder feet");
                        assert!(
                            matches!(feet.support, Support::Surface { height: 0, .. }),
                            "holder loses ground support"
                        );
                        worldd::assembly::out_of_reach(
                            &[worldd::assembly::Carrier {
                                body: hold.body,
                                feet: feet.position,
                                reach: 2_060_000,
                                grip: hold.middle(),
                                hands: Some(hold.hands),
                            }],
                            (pose.pos, pose.rot),
                        )
                        .unwrap_or_else(|e| panic!("first frame contact failure: {e}"));
                        contacted.insert(frame);
                        real_holders += 1;
                    }
                }
                if real_holders > 0 {
                    supported_frames.insert(frame);
                }
                if !braced.contains(&node.slot().unwrap()) {
                    assert!(
                        real_holders > 0,
                        "unbraced frame lacks a real holder/contact"
                    );
                }
            }
            if seated == 4 && !fourth_commit {
                // Both joints must already exist in the actual fourth seating commit.
                let right = expected[3].1;
                for frame in frames {
                    assert!(
                        tree.links_at(right)
                            .iter()
                            .any(|link| tree.ty(link).as_str() == "mars:joint"
                                && link.other == frame),
                        "fourth commit lacks an intended frame joint"
                    );
                }
                assert!(part.effects.iter().any(|e| matches!(e.envelope.cause,
                    replica::effects::Cause::Intent(id) if c.joins.values().any(|join| *join == id)
                )), "fourth seating has no original join authority");
                assert_eq!(
                    contacted.len(),
                    2,
                    "both frames had real support contacts before completion"
                );
                fourth_commit = true;
            }
            let beam_released = right_crew
                .and_then(|crew| holds.get(&crew))
                .is_some_and(|h| h.phase == grips::RELEASED);
            if fourth_commit && beam_released {
                // Low beams supply one brace height; the two-height frames still need their holders.
                assert_eq!(
                    supported_frames.len(),
                    2,
                    "both real frame holders remain in support"
                );
                for p in &c.places {
                    let node = tree
                        .node(
                            tree.handle(c.parts[&p.name])
                                .expect("all original stock retained"),
                        )
                        .unwrap();
                    assert_eq!(replica::world_model::plain(node.kind().as_str()), p.kind);
                }
                // The first beam keeps both real joints at this supported four-place checkpoint.
                for frame in frames {
                    assert!(
                        tree.links_at(expected[2].1)
                            .iter()
                            .any(|link| tree.ty(link).as_str() == "mars:joint"
                                && link.other == frame)
                    );
                }
                return;
            }
        }
        consumed = records.len();
        assert!(
            Instant::now() < deadline,
            "supported fourth commit and working beam crew release not observed"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// External exact-checkpoint control, not a reconstructed pose fixture or gateway-authentication proof.
/// Restore the preserved diagnostic archive without credentials and set SOULS_STALLED_CHECKPOINT to it.
/// Set TMPDIR to an approved short ignored scratch directory before running (Unix sockets have a path limit).
/// From v2, rebuild with `cargo build -p worldd --bin worldd`, then run:
/// `SOULS_STALLED_CHECKPOINT=<archive> cargo test -p worldd --test edit_served
/// member_bay::a1_v1_exact_stalled_west_checkpoint_recovers_original_four_members_and_walks
/// -- --ignored --exact --nocapture`. Retain the archive and the native execution receipt.
/// Being ignored or compiling is not proof that this checkpoint recovered.
#[test]
#[ignore = "external preserved diagnostic checkpoint; requires SOULS_STALLED_CHECKPOINT"]
fn a1_v1_exact_stalled_west_checkpoint_recovers_original_four_members_and_walks() {
    use super::*;
    use replica::effects::{Part, read_id};
    use sim::activity::carry::grips::{GRIPS, Holds, RELEASED};
    use std::collections::BTreeSet;

    fn copy_directory(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for entry in std::fs::read_dir(from).unwrap() {
            let entry = entry.unwrap();
            let ty = entry.file_type().unwrap();
            assert!(!ty.is_symlink(), "checkpoint contains no symlinks");
            if ty.is_dir() {
                copy_directory(&entry.path(), &to.join(entry.file_name()));
            } else if ty.is_file() {
                std::fs::copy(entry.path(), to.join(entry.file_name())).unwrap();
            }
        }
    }
    let archive =
        PathBuf::from(std::env::var_os("SOULS_STALLED_CHECKPOINT").expect("external archive"));
    let original = archive.join("world/world/world");
    let pin = |path: &Path, expected: &str| {
        let bytes = std::fs::read(path).unwrap();
        assert_eq!(
            replica::encode::to_hex(&replica::ids::sha256(&bytes)),
            expected
        );
        bytes
    };
    let header_bytes = pin(
        &original.join("header"),
        "6355343186b6ce3c6debb392ba70f883ab40ec0892b65181258171848631de01",
    );
    let original_log = pin(
        &original.join("log"),
        "c2d669ad905f31a617fb51edea688143e90c16238c9b716e16b8b9765c7b70f5",
    );
    pin(
        &original.join("checkpoints/ckpt-00000000000000000001"),
        "31e45f5760cd0d69d0fe2c78b79bcd86a4da89a3720af3ac528a4efead574adc",
    );
    pin(
        &original.join("world.kinds"),
        "a4da44afc37595f11d9e294dc770d325c711b1d99aab024babe327a8a8db4e2e",
    );
    let fixture_bytes = pin(
        &archive.join("fixture-input.json"),
        "fd3d41202e30df3cbd292046f59ce836f5d9ec1ad9e346538815417ef0591550",
    );
    let fixture = json::parse(std::str::from_utf8(&fixture_bytes).unwrap()).unwrap();
    let id = |v: &json::Value| {
        read_id(&decode(&from_hex(v.str().unwrap()).unwrap()).unwrap().value).unwrap()
    };
    let ground = id(fixture.get("ground").unwrap());
    let site = id(fixture.get("planId").unwrap());
    let stocks: BTreeSet<_> = fixture
        .get("stocks")
        .unwrap()
        .arr()
        .unwrap()
        .iter()
        .map(|row| id(row.get("id").unwrap()))
        .collect();
    assert_eq!(stocks.len(), 13);
    let header = replica::effects::Header::read(&header_bytes).unwrap();
    let recovered = sim::log::recover(&original_log).unwrap();
    let original_first = recovered.first;
    let records = recovered.records;
    let original_parts: Vec<_> = records
        .iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| Part::read(r).unwrap())
        .collect();
    let mut initial = replica::apply::Replica::start(header.stored()).unwrap();
    for part in &original_parts {
        initial.apply(part).unwrap();
    }
    let tree = initial.tree();
    let root = tree.node(tree.root()).unwrap().id();
    let material = |tree: &replica::tree::Tree, stock| {
        let node = tree.node(tree.handle(stock).unwrap()).unwrap();
        (
            node.kind().clone(),
            node.parent(),
            node.slot(),
            node.place(),
        )
    };
    let originals: BTreeMap<_, _> = stocks
        .iter()
        .map(|stock| (*stock, material(tree, *stock)))
        .collect();
    let stock_kinds: BTreeSet<_> = originals.values().map(|m| m.0.clone()).collect();
    let inventory = |tree: &replica::tree::Tree| {
        tree.to_state()
            .nodes
            .into_iter()
            .filter_map(|(id, node)| stock_kinds.contains(&node.kind).then_some(id))
            .collect::<BTreeSet<_>>()
    };
    let original_inventory = inventory(tree);
    assert_eq!(
        original_inventory, stocks,
        "all original nodes of the material kinds are exactly these thirteen stocks"
    );
    let release_words = |parts: &[Part]| {
        let mut counts = BTreeMap::<(Id, Id), usize>::new();
        let mut latest = BTreeMap::new();
        for event in parts
            .iter()
            .flat_map(|p| &p.effects)
            .flat_map(|e| e.events.iter().flatten())
            .filter(|e| e.name.as_str() == GRIPS)
        {
            let crew = read_id(event.fields.get(&1).unwrap()).unwrap();
            let holds = Holds::read(&Value::Map(event.fields.clone())).unwrap();
            if holds.phase == RELEASED {
                *counts.entry((crew, holds.load)).or_default() += 1;
            }
            latest.insert((crew, holds.load), holds);
        }
        (counts, latest)
    };
    let (original_releases, original_holds) = release_words(&original_parts);
    let seated: BTreeSet<_> = stocks
        .iter()
        .copied()
        .filter(|stock| originals[stock].1 == Some(site) && originals[stock].2.is_some())
        .collect();
    assert_eq!(
        seated.len(),
        12,
        "the exact failed film stopped at twelve places"
    );
    let loose = *stocks.difference(&seated).next().unwrap();
    let joint_snapshot = |tree: &replica::tree::Tree| {
        let mut joints = BTreeMap::new();
        for stock in &stocks {
            for entry in tree
                .links_at(*stock)
                .iter()
                .filter(|e| tree.ty(e).as_str() == "mars:joint")
            {
                let (kind, ends, owner, audience) = tree.link(entry.link).unwrap();
                joints.insert(entry.link, (kind.clone(), ends, owner, audience));
            }
        }
        joints
    };
    let original_joints = joint_snapshot(tree);
    assert!(!original_joints.is_empty());
    let rows = |parts: &[Part]| {
        parts
            .iter()
            .flat_map(|p| match p.rest.get(&answers::ANSWERED) {
                Some(Value::Array(rows)) => rows.clone(),
                _ => Vec::new(),
            })
            .filter_map(|v| {
                if let Value::Map(row) = v {
                    Some(row)
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };
    let original_rows = rows(&original_parts);
    let mut joins = BTreeMap::new();
    for row in &original_rows {
        let Some(request) = row.get(&5) else {
            continue;
        };
        let Ok(request) = Intent::read(&encode(request).unwrap()) else {
            continue;
        };
        if request.verb.as_str() != "activity:join" {
            continue;
        }
        let Actor::Soul(soul) = request.actor else {
            continue;
        };
        let Some(Target::Node(parent)) = request.target else {
            panic!("original join target");
        };
        let join = read_id(row.get(&3).unwrap()).unwrap();
        let Value::Bytes(key) = row.get(&1).unwrap() else {
            panic!("original request key");
        };
        joins.insert(soul, (parent, join, key.clone()));
    }
    assert_eq!(joins.len(), 4, "four actual original participant joins");
    let parent = joins.values().next().unwrap().0;
    assert!(joins.values().all(|(p, _, _)| *p == parent));
    let bodies: BTreeMap<_, _> = joins
        .keys()
        .map(|soul| {
            let body = tree
                .links_at(*soul)
                .iter()
                .filter(|e| tree.ty(e).as_str() == "souls:body-of")
                .find_map(|e| Some(tree.link(e.link)?.1[0]))
                .unwrap();
            (*soul, body)
        })
        .collect();
    assert_eq!(bodies.values().collect::<BTreeSet<_>>().len(), 4);
    let poses = |parts: &[Part]| {
        let mut poses = BTreeMap::new();
        for part in parts {
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    poses.insert(body, pose);
                }
            }
        }
        poses
    };
    let before_poses = poses(&original_parts);
    assert!(bodies.values().all(|body| before_poses.contains_key(body)));
    let d = std::env::temp_dir().join(format!("r5734-{}", std::process::id()));
    assert!(!d.exists(), "isolated recovery destination must be fresh");
    let dir = d.join("w");
    copy_directory(&original, &dir);
    assert_eq!(std::fs::read(dir.join("log")).unwrap(), original_log);
    // This harness metadata is unused by recovery/Hand helpers; retain a real original solid kind.
    let wall = originals[&loose].0.clone();
    let w = Seeded {
        dir,
        souls: joins.keys().copied().collect(),
        root,
        zone: header.zone,
        ground,
        wall,
    };
    let read_parts = || {
        sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
            .unwrap()
            .records
            .into_iter()
            .filter(|r| !sim::recorder::is_input(r))
            .map(|r| Part::read(&r).unwrap())
            .collect::<Vec<_>>()
    };
    let socket = d.join("s");
    let mut server = serve_with(&w, &socket, None);
    server.line("listening ", 120);
    std::thread::sleep(Duration::from_millis(200));
    let startup_parts = read_parts();
    let mut startup_changes = before_poses.clone();
    for part in startup_parts.iter().skip(original_parts.len()) {
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if bodies.values().any(|b| *b == body) && startup_changes.get(&body) != Some(&pose)
                {
                    eprintln!(
                        "native startup pose change body={body:?} before={:?} after={pose:?}",
                        startup_changes.get(&body)
                    );
                    startup_changes.insert(body, pose);
                }
            }
        }
    }
    let startup = poses(&startup_parts);
    for body in bodies.values() {
        eprintln!(
            "exact checkpoint startup body={body:?} before={:?} after={:?} changed={}",
            before_poses[body],
            startup[body],
            before_poses[body] != startup[body]
        );
    }
    let mut hands: Vec<_> = joins
        .iter()
        .map(|(soul, (_, _, key))| {
            let sequence = original_rows
                .iter()
                .filter(|r| r.get(&1) == Some(&Value::Bytes(key.clone())))
                .filter_map(|r| match r.get(&2) {
                    Some(Value::Uint(n)) => Some(*n),
                    _ => None,
                })
                .max()
                .unwrap();
            let mut hand = Hand::new(&socket, &w, *soul);
            hand.sequence = sequence;
            hand
        })
        .collect();
    let belongs = |tree: &replica::tree::Tree, body| {
        tree.links_at(body)
            .iter()
            .any(|e| tree.ty(e).as_str() == replica::activity::MEMBER && e.other == parent)
    };
    let mut waiting = Vec::new();
    let copy = served_copy(&w).0;
    for (i, hand) in hands.iter_mut().enumerate() {
        assert_eq!(
            body_of(&w, hand.soul),
            bodies[&hand.soul],
            "restart keeps the original body"
        );
        if belongs(copy.tree(), bodies[&hand.soul]) {
            hand.send("activity:leave", parent, BTreeMap::new());
            waiting.push((i, hand.sequence));
        }
    }
    for (i, _) in &waiting {
        let got = socket_end(&mut hands[*i].s);
        assert_eq!(got.kind, 1, "ordinary original-parent Leave: {got:?}");
    }
    let released = served_copy(&w).0;
    assert!(
        worldd::engine::steps::pending_member_leave_answers(released.tree())
            .unwrap()
            .is_empty()
    );
    for body in bodies.values() {
        assert!(
            !released
                .tree()
                .links_at(*body)
                .iter()
                .any(|e| released.tree().ty(e).as_str() == replica::activity::MEMBER),
            "no parent or child memberships remain"
        );
    }
    let released_load = released
        .tree()
        .node(released.tree().handle(loose).unwrap())
        .unwrap();
    assert_eq!(released_load.parent(), Some(ground));
    assert_eq!(released_load.slot(), None);
    assert!(
        matches!(released_load.place().unwrap().support, Support::Surface { surface, height: 0 } if surface == ground)
    );
    let walk_origins = poses(&read_parts());
    for hand in &mut hands {
        let feet = walk_origins[&bodies[&hand.soul]].position;
        let at = v3(feet.x + 10_000, 0, feet.z - 300_000);
        hand.walk_to(ground, at);
        let got = socket_end(&mut hand.s);
        assert_eq!(got.kind, 1, "ordinary independent escape Walk: {got:?}");
        assert!(matches!(
            walk_end(&w, bodies[&hand.soul]).as_deref(),
            Some("done") | Some(answers::DONE_SHORT) | Some(answers::GOAL_MOVED)
        ));
    }
    let stopped = poses(&read_parts());
    std::thread::sleep(Duration::from_millis(350));
    let stable = poses(&read_parts());
    for body in bodies.values() {
        assert_eq!(stable[body].frame.node, ground);
        assert_ne!(
            stable[body].position, walk_origins[body].position,
            "an admitted Walk must actually move its original body"
        );
        assert_eq!(
            stable[body], stopped[body],
            "the original body stopped after its Walk"
        );
        assert!(
            matches!(stable[body].support, Support::Surface { surface, height: 0 } if surface == ground)
        );
    }
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    let final_parts = read_parts();
    let final_copy = served_copy(&w).0;
    assert_eq!(
        inventory(final_copy.tree()),
        original_inventory,
        "no material was cloned, removed or replaced"
    );
    let (final_releases, _) = release_words(&final_parts);
    for key in original_releases
        .keys()
        .chain(final_releases.keys())
        .collect::<BTreeSet<_>>()
    {
        let before = original_releases.get(key).copied().unwrap_or(0);
        let after = final_releases.get(key).copied().unwrap_or(0);
        assert!(after >= before);
        if before > 0 {
            assert_eq!(
                after, before,
                "a previously released crew/load gains no duplicate release"
            );
        } else {
            assert!(after <= 1, "a new crew/load releases at most once");
        }
    }
    for (key, holds) in &original_holds {
        if holds.phase != RELEASED
            && holds
                .holds
                .iter()
                .any(|h| bodies.values().any(|b| *b == h.body))
        {
            assert_eq!(
                final_releases.get(key).copied().unwrap_or(0),
                1,
                "an original active crew/load releases exactly once"
            );
        }
    }
    for stock in &stocks {
        assert_eq!(
            material(final_copy.tree(), *stock).0,
            originals[stock].0,
            "original material identity and kind"
        );
        if seated.contains(stock) {
            assert_eq!(
                material(final_copy.tree(), *stock),
                originals[stock],
                "the twelve real seats remain unchanged"
            );
        }
    }
    assert_eq!(
        joint_snapshot(final_copy.tree()),
        original_joints,
        "all original joint identities and endpoints remain unchanged"
    );
    let mut latest_holds = BTreeMap::new();
    let mut effect_sequences = BTreeSet::new();
    for part in &final_parts {
        for effect in &part.effects {
            assert!(
                effect_sequences.insert(effect.envelope.sequence),
                "no duplicate effect sequence"
            );
            for event in effect
                .events
                .iter()
                .flatten()
                .filter(|e| e.name.as_str() == GRIPS)
            {
                latest_holds.insert(
                    read_id(event.fields.get(&1).unwrap()).unwrap(),
                    Holds::read(&Value::Map(event.fields.clone())).unwrap(),
                );
            }
        }
    }
    assert!(
        latest_holds.values().all(|h| h.phase == RELEASED
            || h.holds
                .iter()
                .all(|hold| !bodies.values().any(|b| *b == hold.body))),
        "no child retains original holders"
    );
    let final_rows = rows(&final_parts);
    for (i, sequence) in waiting {
        let key = &joins[&hands[i].soul].2;
        assert_eq!(final_rows.iter().filter(|row| row.get(&1) == Some(&Value::Bytes(key.clone())) && row.get(&2) == Some(&Value::Uint(sequence)) && matches!(row.get(&4), Some(Value::Bytes(frame)) if !answers::is_progress(frame))).count(), 1, "each recovery Leave has one terminal receipt");
    }
    for (_, join, _) in joins.values() {
        assert_eq!(final_rows.iter().filter(|r| r.get(&3) == Some(&join.to_value()) && matches!(r.get(&4), Some(Value::Bytes(frame)) if !answers::is_progress(frame))).count(), 1, "each original join has exactly one terminal receipt");
    }
    let final_log = sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap()).unwrap();
    assert_eq!(
        final_log.first, original_first,
        "the small recovery log retained its original record boundary"
    );
    for record in final_log
        .records
        .iter()
        .skip(records.len())
        .filter(|r| sim::recorder::is_input(r))
    {
        for input in sim::recorder::read(record).unwrap().1 {
            assert!(
                !matches!(input, sim::recorder::Input::Birth { .. }),
                "recovery sends no births"
            );
            if let sim::recorder::Input::Intent { verb, .. } = input {
                assert_ne!(
                    verb.as_str(),
                    "activity:join",
                    "recovery sends no replacement joins"
                );
            }
        }
    }
    assert_eq!(
        std::fs::read(original.join("log")).unwrap(),
        original_log,
        "the preserved diagnostic remains untouched"
    );
}
