//! #7496: a thing seeded with no slot points whose entry holds things in slots at a point is given its entry's points at
//! start-up, with its resting geometry, so what it holds stands where the world holds it: a washing line's linen hangs
//! on the line, 1.5 m up, not at the line's feet. It gets every slot's row, as a creator's place gives them; a thing with
//! points keeps its own, and an entry of seats alone gets none.
use std::collections::BTreeMap;

use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest,
};
use replica::encode::{Name, Value};
use replica::ids::{Id, Scope};
use replica::kinds::defined;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json::{self, Value as Json};
use replica::tree::Tree;
use replica::world_model::Audience;
use sim::ground::scene::{F_SLOTS, xform_to};
use worldd::engine::{Engine, thing_slot_rows};

/// A line between two posts: a slot for things 1.5 m up, and a seat (a body slot) at its foot.
fn line() -> Json {
    json::parse(r#"{"format":"souls-entry/1","kind":"test:line","owner":"thing","geometry":{"bounds_mm":[3600,1900,50]},"slots":{"bench":{"admits":"body","at_mm":[0,450,0]},"line":{"admits":"thing","kinds":["test:cloth"],"most":3,"at_mm":[0,1500,0]}},"motion":{"how":"fixed"}}"#).unwrap()
}

/// A shelf on a wall: two places for things, 1.2 m and 1.6 m up (not a line: the rule is any raised slot's).
fn shelf() -> Json {
    json::parse(r#"{"format":"souls-entry/1","kind":"test:shelf","owner":"thing","geometry":{"bounds_mm":[900,1800,300]},"slots":{"lower":{"admits":"thing","at_mm":[0,1200,0]},"upper":{"admits":"thing","at_mm":[0,1600,0],"yaw_mdeg":90000,"most":2}},"motion":{"how":"fixed"}}"#).unwrap()
}

fn cloth() -> Json {
    json::parse(r#"{"format":"souls-entry/1","kind":"test:cloth","owner":"thing","geometry":{"bounds_mm":[400,60,300]},"motion":{"how":"fixed"}}"#).unwrap()
}

fn apply(tree: &mut Tree, header: &Header, mut effects: Vec<Effect>) {
    for (i, e) in effects.iter_mut().enumerate() {
        e.envelope.sequence = tree.next() + i as u64;
    }
    tree.apply(
        header,
        &Part::of_effects(header.hash().to_bytes(), effects).unwrap(),
    )
    .unwrap();
}

fn changes(tree: &mut Tree, header: &Header, cs: Vec<Change>) {
    let effects = cs
        .into_iter()
        .map(|change| {
            let node = match &change {
                Change::Create { pose, .. } => pose.frame.node,
                Change::Set { node, .. } => *node,
                _ => panic!("fixture change"),
            };
            Effect {
                envelope: Envelope {
                    sequence: 0,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node,
                },
                body: Body::Changes(vec![ChangeRec {
                    change,
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            }
        })
        .collect();
    apply(tree, header, effects);
}

/// A world with `holder` (an entry of the catalogue, no slot points, or `points` when given) on the ground and a cloth
/// in its first thing slot `slot`, at the slot's own origin as a creator's place puts it.
fn world(holder: Json, slot: u64, points: Option<Value>) -> (Tree, Header, Engine, Id, Id) {
    world_with(holder, slot, points, &[])
}

/// [`world`], with more kinds defined in it (`more`, entries), as a creator's are.
fn world_with(
    holder: Json,
    slot: u64,
    points: Option<Value>,
    more: &[Json],
) -> (Tree, Header, Engine, Id, Id) {
    let mut im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
    let header = Header::read(&im.log.0).unwrap();
    let ground = im.nodes["ground"];
    let plain = holder.get("kind").and_then(Json::str).unwrap().to_owned();
    let root = im.nodes["world"];
    let read =
        [&holder, &cloth()].map(|e| defined::read(e.to_json().as_bytes(), &|_| false).unwrap());
    // Each kind stored as a definition in the world's history, as a creator's kind is: that admits it.
    let extra: Vec<_> = more
        .iter()
        .map(|e| defined::read(e.to_json().as_bytes(), &|_| false).unwrap())
        .collect();
    for (k, d) in read.iter().chain(&extra).enumerate() {
        im.rules.kinds.insert(d.full.clone(), d.kind.clone());
        changes(
            &mut im.tree,
            &header,
            vec![Change::Create {
                node: Id::new(Scope([96; 16]), k as u64 + 1).unwrap(),
                kind: Name::new(&defined::kind().0).unwrap(),
                pose: Pose {
                    frame: Frame {
                        node: root,
                        slot: None,
                    },
                    position: Vec3::ZERO,
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: root,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::from([
                    (defined::NAME, Value::Text(Name::new(&d.full).unwrap())),
                    (defined::ENTRY, Value::Bytes(d.bytes.clone())),
                ]),
            }],
        );
    }
    let [kind, cloth_kind] = read.map(|d| d.full);
    im.rules
        .kinds
        .get_mut(kind.as_str())
        .unwrap()
        .children
        .insert("test:cloth".into());
    let (thing, held) = (
        Id::new(Scope([97; 16]), 1).unwrap(),
        Id::new(Scope([97; 16]), 2).unwrap(),
    );
    let pose = |node, slot, height| Pose {
        frame: Frame { node, slot },
        position: Vec3::new(-36_000_000, 0, 30_000_000),
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: node,
            height,
        },
    };
    let at_origin = |node, slot| Pose {
        position: Vec3::ZERO,
        ..pose(node, slot, 0)
    };
    changes(
        &mut im.tree,
        &header,
        vec![Change::Create {
            node: thing,
            kind: Name::new(&kind).unwrap(),
            pose: pose(ground, None, 0),
            audience: Audience::Everyone,
            fields: points
                .map(|v| BTreeMap::from([(F_SLOTS, v)]))
                .unwrap_or_default(),
        }],
    );
    changes(
        &mut im.tree,
        &header,
        vec![Change::Create {
            node: held,
            kind: Name::new(&cloth_kind).unwrap(),
            pose: Pose {
                support: Support::Slot,
                ..at_origin(thing, Some(slot))
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }],
    );
    let entries = std::sync::Arc::new(Json::Obj(vec![
        (plain, holder),
        ("test:cloth".into(), cloth()),
    ]));
    let engine =
        Engine::new(header.clone(), im.rules.clone(), vec![], Scope([98; 16])).with_loads(&entries);
    (im.tree, header, engine, thing, held)
}

/// Where `held` stands in `thing`'s frame, µm.
fn standing(tree: &Tree, held: Id, thing: Id) -> Result<Vec3, String> {
    let x = xform_to(
        tree,
        tree.handle(held).unwrap(),
        tree.handle(thing).unwrap(),
    )?;
    Ok(x.pos)
}

#[test]
fn a_line_seeded_without_points_holds_its_linen_on_the_line_after_the_start() {
    let (tree, header, engine, line_id, linen) = world(line(), 2, None);
    assert!(
        standing(&tree, linen, line_id).is_err(),
        "before: the world has no point for the line's slot"
    );
    let effects = engine.resting_geometry(&tree, 0).unwrap();
    let set: Vec<_> = effects
        .iter()
        .flat_map(|e| match &e.body {
            Body::Changes(cs) => cs
                .iter()
                .filter_map(|c| match &c.change {
                    Change::Set {
                        node,
                        field: F_SLOTS,
                        to,
                        ..
                    } => Some((*node, to.clone())),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            _ => Vec::new(),
        })
        .collect();
    // Every slot's row, as a creator's place writes them: the bench (a body slot, numbered 1) and the line (2).
    let row = |v: [u64; 6]| Value::Array(v.map(Value::Uint).to_vec());
    assert_eq!(
        set,
        vec![(
            line_id,
            Value::Array(vec![row([1, 0, 450, 0, 0, 1]), row([2, 0, 1500, 0, 0, 3])])
        )]
    );
    let mut after = tree.frozen();
    apply(&mut after, &header, effects);
    assert_eq!(
        standing(&after, linen, line_id).unwrap(),
        Vec3::new(0, 1_500_000, 0),
        "the linen hangs 1.5 m up"
    );
    // Recorded once: the next start finds the points and gives none.
    assert!(
        engine
            .resting_geometry(&after, 0)
            .unwrap()
            .iter()
            .all(|e| e.envelope.node != line_id)
    );
}

#[test]
fn a_shelf_gives_each_raised_place_its_point_and_turn() {
    assert_eq!(
        thing_slot_rows(&shelf()),
        Some(Value::Array(vec![
            Value::Array([1, 0, 1200, 0, 0, 1].map(Value::Uint).to_vec()),
            Value::Array([2, 0, 1600, 0, 90_000, 2].map(Value::Uint).to_vec()),
        ]))
    );
    let (tree, header, engine, shelf_id, book) = world(shelf(), 2, None);
    let mut after = tree.frozen();
    apply(
        &mut after,
        &header,
        engine.resting_geometry(&tree, 0).unwrap(),
    );
    assert_eq!(
        standing(&after, book, shelf_id).unwrap(),
        Vec3::new(0, 1_600_000, 0)
    );
}

#[test]
fn a_thing_with_points_of_its_own_keeps_them_and_a_seat_only_thing_gets_none() {
    let own = Value::Array(vec![Value::Array(
        [2, 0, 900, 0, 0, 1].map(Value::Uint).to_vec(),
    )]);
    let (tree, _, engine, line_id, _) = world(line(), 2, Some(own));
    assert!(
        engine
            .resting_geometry(&tree, 0)
            .unwrap()
            .iter()
            .all(|e| e.envelope.node != line_id)
    );
    let bench = json::parse(r#"{"format":"souls-entry/1","kind":"test:bench","owner":"thing","slots":{"seat":{"admits":"body","at_mm":[0,450,0]}}}"#).unwrap();
    assert_eq!(thing_slot_rows(&bench), None);
}

/// #7748: two cloths seeded at a line's one point, on a line whose slot names a place for each and hangs what it holds,
/// stand at its first two places at the start, apart and hung (the world's one choice, as a creator's place and a
/// Soul's put take it); once there, the next start moves nothing.
#[test]
fn seeded_things_at_one_point_stand_apart_at_the_slots_places() {
    let hung = json::parse(r#"{"format":"souls-entry/1","kind":"test:line","owner":"thing","geometry":{"bounds_mm":[3600,1900,50]},"slots":{"line":{"admits":"thing","kinds":["test:cloth"],"most":2,"at_mm":[0,1500,0],"hang":true,"places_mm":[[-600,1794,0],[600,1794,0]],"fits_mm":[400,400,300]}},"motion":{"how":"fixed"}}"#).unwrap();
    let (mut tree, header, engine, line_id, first) = world(hung, 1, None);
    let second = Id::new(Scope([97; 16]), 3).unwrap();
    let cloth_kind = tree
        .node(tree.handle(first).unwrap())
        .unwrap()
        .kind()
        .clone();
    changes(
        &mut tree,
        &header,
        vec![Change::Create {
            node: second,
            kind: cloth_kind,
            pose: Pose {
                frame: Frame {
                    node: line_id,
                    slot: Some(1),
                },
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::Slot,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }],
    );
    let mut after = tree.frozen();
    apply(
        &mut after,
        &header,
        engine.starting_geometry(&tree, 0).unwrap(),
    );
    let mut at = [first, second].map(|c| standing(&after, c, line_id).unwrap());
    at.sort_by_key(|p| p.x);
    assert_eq!(
        at,
        [
            Vec3::new(-600_000, 1_594_000, 0),
            Vec3::new(600_000, 1_594_000, 0)
        ],
        "apart, each hung by its long side, 200 mm below its place"
    );
    let turned = after
        .node(after.handle(first).unwrap())
        .unwrap()
        .place()
        .unwrap()
        .orientation;
    assert_ne!(turned, Quat::IDENTITY, "hung, turned about its width");
    assert!(
        engine
            .starting_geometry(&after, 0)
            .unwrap()
            .iter()
            .all(|e| e.envelope.node != first && e.envelope.node != second),
        "once apart, nothing moves"
    );
    // While the world runs (a take, a seating, a lift), the geometry alone: nothing is stood apart then.
    assert!(
        engine
            .resting_geometry(&tree, 0)
            .unwrap()
            .iter()
            .all(|e| e.envelope.node != first && e.envelope.node != second),
        "only at start"
    );
}

/// #7748 (review): a body seated in a body's place is never moved at start, even where the place's row is long (names
/// places and hangs what it holds, as a row written before the entry check refused that on a body's place): only a
/// plain thing of the world's rules, holding nothing, is stood apart; a body is left to the judged paths.
#[test]
fn a_body_seated_in_a_long_row_is_not_moved_at_start() {
    let seat = json::parse(r#"{"format":"souls-entry/1","kind":"test:seat","owner":"thing","geometry":{"bounds_mm":[1200,1000,600]},"slots":{"seat":{"admits":"body","at_mm":[0,450,0]},"top":{"admits":"thing","at_mm":[0,900,0]}},"motion":{"how":"fixed"}}"#).unwrap();
    let n = |v: i64| match u64::try_from(v) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(v.unsigned_abs() - 1),
    };
    // Slot 1, the seat, with a long row: a hang of 250 mm by its width, and a place 300 mm across from its point.
    let rows = Value::Array(vec![
        Value::Array([1, 0, 450, 0, 0, 1, 250, 1, 300, 450, 0].map(n).to_vec()),
        Value::Array([2, 0, 900, 0, 0, 1].map(n).to_vec()),
    ]);
    // A body's kind, defined in the world as a creator's kind is: its owner a family.
    let body =
        json::parse(r#"{"format":"souls-entry/1","kind":"test:sitter","owner":"family"}"#).unwrap();
    let body_kind = defined::read(body.to_json().as_bytes(), &|_| false)
        .unwrap()
        .full;
    let (mut tree, header, engine, seat_id, _) = world_with(seat, 2, Some(rows), &[body]);
    let sitter = Id::new(Scope([97; 16]), 4).unwrap();
    changes(
        &mut tree,
        &header,
        vec![Change::Create {
            node: sitter,
            kind: Name::new(&body_kind).unwrap(),
            pose: Pose {
                frame: Frame {
                    node: seat_id,
                    slot: Some(1),
                },
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::Slot,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }],
    );
    assert!(
        engine
            .starting_geometry(&tree, 0)
            .unwrap()
            .iter()
            .all(|e| e.envelope.node != sitter),
        "the seated body keeps its place"
    );
}

/// #7748 (review): the new place rules bind a new definition only. A record stored before them (a thing slot of
/// several at one point, as the line here) keeps its bytes and is still found by the loader and the form runner, while
/// the same record sent as a new definition is refused by name.
#[test]
fn a_kind_stored_before_the_place_rules_is_still_found_and_only_a_new_one_is_refused() {
    let (tree, ..) = world(line(), 2, None);
    let full = defined::read(line().to_json().as_bytes(), &|_| false)
        .unwrap()
        .full;
    assert!(
        defined::kinds_in(&tree).contains_key(&full),
        "the loader finds it"
    );
    assert!(
        defined::entry_named(&tree, &full).is_some(),
        "the form runner reads it"
    );
    assert_eq!(
        defined::read_new(line().to_json().as_bytes(), &|_| false)
            .err()
            .map(|e| e.0),
        Some("kind.slot-one-point")
    );
}
