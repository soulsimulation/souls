//! #5734 A2: the carpentry shade uses the same runner.
#[test]
fn a2_shade_after_joins() {
    let mut c = super::member_steps::Case::build("ms-shade", "shade_site", None, 4);
    c.join();
    c.filled(90);
    c.replay();
}

/// The normal five-place non-rack plan, with every stock loose and four original joins only.
/// The earlier helper-rewritten shade above remains a separate historical control.
#[test]
fn a2_v1_timber_shade_with_normal_plan_after_four_joins() {
    const PLAN: &str = r###"{
 "format": "souls-entry/1",
 "kind": "mars:timber_shade",
 "owner": "thing",
 "slots": {
  "bent_a": {
   "admits": "thing",
   "kinds": [
    "mars:timber_bent"
   ],
   "most": 1,
   "at_mm": [
    0,
    0,
    -1500
   ]
  },
  "bent_b": {
   "admits": "thing",
   "kinds": [
    "mars:timber_bent"
   ],
   "most": 1,
   "at_mm": [
    0,
    0,
    1500
   ]
  },
  "rail_l": {
   "admits": "thing",
   "kinds": [
    "mars:timber_rail"
   ],
   "most": 1,
   "at_mm": [
    -850,
    1900,
    0
   ],
   "joins": [
    {
     "to": "bent_a",
     "own": "end_l",
     "its": "seat_front_l"
    },
    {
     "to": "bent_b",
     "own": "end_r",
     "its": "seat_back_l"
    }
   ]
  },
  "rail_r": {
   "admits": "thing",
   "kinds": [
    "mars:timber_rail"
   ],
   "most": 1,
   "at_mm": [
    850,
    1900,
    0
   ],
   "joins": [
    {
     "to": "bent_a",
     "own": "end_l",
     "its": "seat_front_r"
    },
    {
     "to": "bent_b",
     "own": "end_r",
     "its": "seat_back_r"
    }
   ]
  },
  "cloth": {
   "admits": "thing",
   "kinds": [
    "mars:shade_cloth"
   ],
   "most": 1,
   "at_mm": [
    0,
    2000,
    0
   ],
   "joins": [
    {
     "to": "rail_l"
    },
    {
     "to": "rail_r"
    }
   ]
  }
 },
 "geometry": {
  "bounds_mm": [
   1900,
   2030,
   3100
  ]
 },
 "looks": {
  "shape": {
   "round": 4,
   "palette": {
    "stake": "#c9a46a",
    "line": "#e8632b"
   },
   "tags": [
    "shade",
    "site",
    "build",
    "marked"
   ],
   "shapes": [
    {
     "kind": "box",
     "at": [
      -850,
      150,
      -1500
     ],
     "size": [
      40,
      300,
      40
     ],
     "tint": "stake"
    },
    {
     "kind": "box",
     "at": [
      850,
      150,
      -1500
     ],
     "size": [
      40,
      300,
      40
     ],
     "tint": "stake"
    },
    {
     "kind": "box",
     "at": [
      -850,
      150,
      1500
     ],
     "size": [
      40,
      300,
      40
     ],
     "tint": "stake"
    },
    {
     "kind": "box",
     "at": [
      850,
      150,
      1500
     ],
     "size": [
      40,
      300,
      40
     ],
     "tint": "stake"
    },
    {
     "kind": "box",
     "at": [
      0,
      5,
      -1500
     ],
     "size": [
      1700,
      10,
      20
     ],
     "tint": "line"
    },
    {
     "kind": "box",
     "at": [
      0,
      5,
      1500
     ],
     "size": [
      1700,
      10,
      20
     ],
     "tint": "line"
    },
    {
     "kind": "box",
     "at": [
      -850,
      5,
      0
     ],
     "size": [
      20,
      10,
      3000
     ],
     "tint": "line"
    },
    {
     "kind": "box",
     "at": [
      850,
      5,
      0
     ],
     "size": [
      20,
      10,
      3000
     ],
     "tint": "line"
    }
   ]
  }
 },
 "motion": {
  "how": "fixed"
 },
 "loose": {
  "ever": true
 },
 "text": {
  "card": "A timber shade site: two bents 3 m apart, a rail on each side, a cloth on top."
 },
 "card": {
  "text": "card"
 },
 "children": {
  "build": {
   "kind": "mars:carry_activity",
   "most": 1
  }
 }
}
"###;
    const PREPARATION: &str = r###"[{"place":"bent_a","op":{"op":"place","name":1,"kind":"mars:timber_bent","in":"fixture-ground","at":[4,0,7],"title":"bent a"}},{"place":"bent_b","op":{"op":"place","name":2,"kind":"mars:timber_bent","in":"fixture-ground","at":[4,0,10],"title":"bent b"}},{"place":"rail_l","op":{"op":"place","name":3,"kind":"mars:timber_rail","in":"fixture-ground","at":[2.65,0,8.5],"title":"rail l"}},{"place":"rail_r","op":{"op":"place","name":4,"kind":"mars:timber_rail","in":"fixture-ground","at":[5.35,0,8.5],"title":"rail r"}},{"place":"cloth","op":{"op":"place","name":5,"kind":"mars:shade_cloth","in":"fixture-ground","at":[4,0,8.5],"title":"cloth"}}]"###;
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PLAN.as_bytes())),
        "2b3e43f416dece8ba30da92843beee03dc92911715b2b899f349ba559a9d46bd",
        "Task 4's exact ordinary timber-shade plan"
    );
    assert_eq!(
        replica::encode::to_hex(&replica::ids::sha256(PREPARATION.as_bytes())),
        "ccc8ea58187530919ed6e2751af910fcca024b5ecc5b631f74039b5bbc9f16ae",
        "Task 4's exact ordinary timber-shade preparation"
    );
    let mut c =
        super::member_steps::Case::exact_plan_with_preparation("ms-v1-shade", PLAN, PREPARATION, 4);
    assert_eq!(c.places.len(), 5);
    assert_eq!(c.parts.len(), 5);
    c.join();
    let joins = c.joins.clone();
    assert_eq!(joins.len(), 4);
    timber_shade_audit(&c, 90);
    assert_eq!(c.joins, joins);
    assert!(c.hands.iter().all(|hand| hand.sequence == 1));
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.replay();
}

/// Observe every native Part using the same structure/contact checks as the served bay case.
/// Standing support and authored joints come from entries, including the cloth's rail bearings.
fn timber_shade_audit(c: &super::member_steps::Case, seconds: u64) {
    use super::*;
    use sim::activity::carry::grips::{self, Holds};
    use std::collections::BTreeSet;
    let entries = json::Value::Obj(seeded_entries(&c.w));
    let structure = sim::structure::Structure::from_entries(&entries);
    let (end, _) = served_copy(&c.w);
    let plan_kind = end
        .tree()
        .node(end.tree().handle(c.site).unwrap())
        .unwrap()
        .kind()
        .as_str()
        .to_owned();
    assert!(structure.is_assembly(&plan_kind));
    let mut copy = replica::apply::Replica::start(end.header().stored()).unwrap();
    let mut bodies = BTreeMap::new();
    let mut holds = BTreeMap::<Id, Holds>::new();
    let mut selected = BTreeSet::new();
    let mut released = BTreeSet::new();
    let mut retained = BTreeSet::new();
    let mut seated = BTreeMap::new();
    let mut supported_standing = BTreeSet::new();
    let mut consumed = 0;
    let mut deadline = Instant::now() + Duration::from_secs(seconds);
    loop {
        let records: Vec<_> = sim::log::recover(&std::fs::read(c.w.dir.join("log")).unwrap())
            .unwrap()
            .records
            .into_iter()
            .filter(|record| !sim::recorder::is_input(record))
            .map(|record| replica::effects::Part::read(&record).unwrap())
            .collect();
        for (record, part) in records.iter().enumerate().skip(consumed) {
            let prior_members: BTreeMap<_, _> = holds
                .keys()
                .flat_map(|crew| {
                    copy.tree()
                        .links_at(*crew)
                        .iter()
                        .filter(|link| copy.tree().ty(link).as_str() == replica::activity::MEMBER)
                        .map(move |link| ((*crew, link.other), link.link))
                })
                .collect();
            if record == 0 {
                // Same exact imported genesis boundary as the existing native bay observer.
                // The inherited legacy-yard support inconsistency remains uncertified.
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
                            .all(|event| !event.name.as_str().starts_with("souls:activity-"))
                    );
                }
                copy.apply(part).unwrap();
                let tree = copy.tree();
                assert!(
                    tree.children(tree.handle(c.site).unwrap())
                        .unwrap()
                        .is_empty()
                );
                assert!(c.parts.values().all(|id| tree.handle(*id).is_none()));
            } else {
                structure
                    .check(copy.tree(), &part.effects)
                    .unwrap_or_else(|e| panic!("non-rack support failure: {e}"));
                copy.apply(part).unwrap();
            }
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    bodies.insert(body, pose);
                }
            }
            for (effect, event) in part.effects.iter().flat_map(|effect| {
                effect
                    .events
                    .iter()
                    .flatten()
                    .map(move |event| (effect, event))
            }) {
                if event.name.as_str() == grips::GRIPS {
                    let crew = replica::effects::read_id(event.fields.get(&1).unwrap()).unwrap();
                    let h = Holds::read(&Value::Map(event.fields.clone())).unwrap();
                    if c.parts.values().any(|id| *id == h.load) {
                        if h.phase == grips::RELEASED {
                            released.insert(h.load);
                        } else {
                            // Retained e7caa RED: Parts 595/596 release the braced bents by
                            // actual holder Leave, emitting empty HELD grips before crew removal.
                            if h.phase == grips::HELD && h.holds.is_empty() {
                                let prior = holds.get(&crew).expect("observed prior standing hold");
                                assert_eq!(prior.load, h.load);
                                assert_eq!(prior.phase, grips::HELD);
                                assert_eq!(prior.holds.len(), 1, "actual final physical holder");
                                let body = prior.holds[0].body;
                                let link = prior_members[&(crew, body)];
                                assert_eq!(
                                    prior_members.keys().filter(|(id, _)| *id == crew).count(),
                                    1
                                );
                                assert!(selected.contains(&h.load));
                                let tree = copy.tree();
                                let place = c
                                    .places
                                    .iter()
                                    .find(|p| {
                                        worldd::assembly::in_slot(tree, c.site, p.number)
                                            == Some(h.load)
                                    })
                                    .expect("released standing stock remains seated");
                                assert!(structure.stands(&place.kind));
                                assert!(
                                    structure
                                        .braced(tree, c.site)
                                        .unwrap()
                                        .contains(&place.number)
                                );
                                assert!(tree.handle(crew).is_none());
                                assert_eq!(
                                    effect.envelope.cause,
                                    replica::effects::Cause::Intent(c.joins[&body])
                                );
                                let soul = c
                                    .hands
                                    .iter()
                                    .find(|hand| body_of(&c.w, hand.soul) == body)
                                    .unwrap()
                                    .soul;
                                assert_eq!(
                                    effect.envelope.actor,
                                    replica::effects::Actor::Soul(soul)
                                );
                                assert!(part.effects.iter().any(|ended| {
                                    let replica::effects::Body::Changes(changes) = &ended.body else { return false; };
                                    ended.envelope.cause == effect.envelope.cause && ended.envelope.actor == effect.envelope.actor
                                    && changes.iter().any(|c| matches!(&c.change, replica::effects::Change::Remove { node } if *node == crew))
                                    && changes.iter().any(|c| matches!(&c.change, replica::effects::Change::Unlink { link: id } if *id == link))
                                }), "same Part must remove the last membership and crew with original join authority");
                                released.insert(h.load);
                            }
                            selected.insert(h.load);
                        }
                    }
                    holds.insert(crew, h);
                }
            }
            let tree = copy.tree();
            for effect in &part.effects {
                if effect
                    .events
                    .iter()
                    .flatten()
                    .any(|event| event.name.as_str() == "souls:member-step")
                {
                    let replica::effects::Cause::Intent(join) = effect.envelope.cause else {
                        panic!("member step has no original join cause");
                    };
                    let body = c
                        .joins
                        .iter()
                        .find(|(_, original)| **original == join)
                        .expect("member step retains one of the four original joins")
                        .0;
                    let soul = c
                        .hands
                        .iter()
                        .find(|hand| body_of(&c.w, hand.soul) == *body)
                        .expect("member step belongs to its joined participant")
                        .soul;
                    assert_eq!(effect.envelope.actor, replica::effects::Actor::Soul(soul));
                }
            }
            for place in &c.places {
                let stock = c.parts[&place.name];
                if let Some(node) = tree.handle(stock).and_then(|h| tree.node(h)) {
                    retained.insert(stock);
                    assert_eq!(
                        replica::world_model::plain(node.kind().as_str()),
                        place.kind
                    );
                } else {
                    assert!(!retained.contains(&stock), "original material disappeared");
                }
                let Some(actual) = worldd::assembly::in_slot(tree, c.site, place.number) else {
                    assert!(
                        !seated.contains_key(&place.name),
                        "completed place lost stock"
                    );
                    continue;
                };
                assert!(c.parts.values().any(|stock| *stock == actual));
                let node = tree.node(tree.handle(actual).unwrap()).unwrap();
                assert_eq!(
                    replica::world_model::plain(node.kind().as_str()),
                    place.kind
                );
                assert_eq!(node.place().unwrap().support, Support::Slot);
                if let Some(previous) = seated.get(&place.name) {
                    assert_eq!(*previous, actual, "completed place changed stock");
                } else {
                    assert!(
                        selected.contains(&actual),
                        "seat lacks native stock selection"
                    );
                    assert!(
                        !seated.values().any(|stock| *stock == actual),
                        "stock used twice"
                    );
                    assert!(part.effects.iter().any(|e| matches!(e.envelope.cause,
                        replica::effects::Cause::Intent(id) if c.joins.values().any(|join| *join == id)
                    )), "seating lacks original join authority");
                    eprintln!(
                        "non-rack seated {} using actual stock {}",
                        place.name,
                        c.parts
                            .iter()
                            .find(|(_, stock)| **stock == actual)
                            .unwrap()
                            .0
                    );
                    seated.insert(place.name.clone(), actual);
                    // Preserve the existing per-operation bound, including final physical release.
                    deadline = Instant::now() + Duration::from_secs(seconds);
                }
                for other_slot in structure.plan_joins(&plan_kind, place.number) {
                    let Some(other) = worldd::assembly::in_slot(tree, c.site, other_slot) else {
                        continue;
                    };
                    assert!(
                        tree.links_at(actual)
                            .iter()
                            .any(|link| tree.ty(link).as_str() == "mars:joint"
                                && link.other == other),
                        "completed place lacks an authored actual joint: {}",
                        place.name
                    );
                }
            }
            let mut standing_holders = BTreeSet::new();
            for (crew, h) in &holds {
                if h.phase == grips::RELEASED || h.holds.is_empty() {
                    continue;
                }
                let activity = tree
                    .handle(*crew)
                    .and_then(|n| tree.node(n))
                    .expect("active grips retain their real activity");
                let load = tree
                    .handle(h.load)
                    .and_then(|n| tree.node(n))
                    .expect("active grips retain their real load");
                if structure.stands(load.kind().as_str())
                    && load.parent() == Some(c.site)
                    && activity.parent() == Some(h.load)
                    && activity.fields().get(&replica::activity::F_STATE) == Some(&Value::Uint(2))
                {
                    standing_holders.insert(h.load);
                    supported_standing.insert(h.load);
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
                        "holder is not an original participant"
                    );
                    let feet = bodies
                        .get(&hold.body)
                        .expect("recorded active carrier body");
                    assert!(
                        matches!(feet.support,
                        Support::Surface { surface, height: 0 } if surface == c.w.ground),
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
                    .unwrap_or_else(|e| panic!("non-rack contact failure: {e}"));
                }
            }
            let braced = structure
                .braced(tree, c.site)
                .expect("actual plan brace facts");
            for place in c.places.iter().filter(|p| structure.stands(&p.kind)) {
                if let Some(stock) = seated.get(&place.name) {
                    assert!(
                        braced.contains(&place.number) || standing_holders.contains(stock),
                        "unbraced standing part lacks a real supported holder"
                    );
                }
            }
            for event in part.effects.iter().flat_map(|e| e.events.iter().flatten()) {
                if event.name.as_str() != "souls:member-waiting" {
                    continue;
                }
                let Some(Value::Bytes(code)) = event.fields.get(&2) else {
                    panic!("non-rack wait lacks a named code: {event:?}");
                };
                let Some(Value::Bytes(reason)) = event.fields.get(&3) else {
                    panic!("non-rack wait lacks detail: {event:?}");
                };
                if code.as_slice() == b"member.crew-missing" {
                    // Permit only the actual sequential parent-join boundary, not a later
                    // working crew that has too few free participants.
                    let joined = c
                        .joins
                        .keys()
                        .filter(|body| {
                            tree.links_at(**body).iter().any(|link| {
                                tree.ty(link).as_str() == replica::activity::MEMBER
                                    && tree
                                        .handle(link.other)
                                        .and_then(|h| tree.node(h))
                                        .is_some_and(|n| n.parent() == Some(c.site))
                            })
                        })
                        .count();
                    if seated.is_empty() && joined < c.joins.len() {
                        continue;
                    }
                }
                panic!(
                    "non-rack admission refusal {}: {}; completed {:?}",
                    String::from_utf8_lossy(code),
                    String::from_utf8_lossy(reason),
                    seated.keys().collect::<Vec<_>>()
                );
            }
            if seated.len() == c.places.len()
                && holds
                    .values()
                    .all(|h| h.phase == grips::RELEASED || h.holds.is_empty())
            {
                assert_eq!(retained.len(), c.parts.len());
                assert_eq!(selected.len(), c.parts.len());
                assert!(
                    c.parts.values().all(|stock| released.contains(stock)),
                    "every selected material must have a real physical release"
                );
                let standing: BTreeSet<_> = c
                    .places
                    .iter()
                    .filter(|p| structure.stands(&p.kind))
                    .map(|p| seated[&p.name])
                    .collect();
                assert_eq!(
                    supported_standing, standing,
                    "each standing part had a real supported holder before bracing"
                );
                let joints: BTreeSet<_> = c
                    .places
                    .iter()
                    .flat_map(|p| {
                        structure
                            .plan_joins(&plan_kind, p.number)
                            .into_iter()
                            .map(|other| {
                                if p.number < other {
                                    (p.number, other)
                                } else {
                                    (other, p.number)
                                }
                            })
                    })
                    .collect();
                assert_eq!(joints.len(), 6, "four bent/rail and two rail/cloth joints");
                return;
            }
        }
        consumed = records.len();
        assert!(
            Instant::now() < deadline,
            "non-rack operation timed out; completed {:?}",
            seated.keys().collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}
