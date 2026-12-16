//! #8572: a god's edit beside a Soul stepping off a seat. A step off a seat is the world's own glide from the seat,
//! inside the walking clearance round its thing, to a rise point the ground holds. An edit that cuts that square again
//! placed the body at its point under way on the new ground and was refused `off-surface` until the body landed. Now
//! the body is placed where it lands: the edit commits while it glides, the commit certifies it, and it lands on the
//! changed ground. One that has landed before the commit is certified where it landed.

mod common;

use import_eden::F_SOLIDS;
use replica::effects::{
    Actor, Body as EffectBody, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest,
};
use replica::encode::{Value, encode};
use replica::ids::Id;
use replica::kinds::sizes::{Build, Size};
use replica::pose::{Frame, Pose, Quat, Vec3};
use replica::world_model::Audience;
use sim::controller::{Certified, Controller, Glide};
use sim::edit::safety::{Known, guard_kept_classes};
use sim::walk::town::Town;
use std::collections::BTreeMap;

const M: i64 = 1_000_000;
/// The crates' half size, mm.
const HALF: i64 = 500;

/// One creator's part: each change its own effect, written by its node, in turn.
fn part(t: &Town, changes: Vec<Change>) -> Part {
    let effects = changes
        .into_iter()
        .enumerate()
        .map(|(k, change)| {
            let (Change::Set { node, .. } | Change::Reparent { node, .. }) = change else {
                unreachable!("a set or a move")
            };
            Effect {
                envelope: Envelope {
                    sequence: t.doors.next + k as u64,
                    at: 0,
                    cause: Cause::Intent(common::id(9_000)),
                    actor: Actor::Creator(common::id(9_001)),
                    audience: Audience::Everyone,
                    node,
                },
                body: EffectBody::Changes(vec![ChangeRec {
                    change,
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            }
            .to_value()
        })
        .collect();
    let bytes = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(t.doors.header.hash().to_bytes())),
        (2, Value::Array(effects)),
    ])))
    .unwrap();
    Part::read(&bytes).unwrap()
}

/// `node` set to a crate `HALF` mm each way, 1.2 m tall.
fn crate_box(node: Id) -> Change {
    let row = [0u64, 0, HALF as u64, HALF as u64, 0, 0, 1_200];
    Change::Set {
        node,
        field: F_SOLIDS,
        to: Value::Array(vec![Value::Array(
            row.iter().map(|&v| Value::Uint(v)).collect(),
        )]),
        by: None,
    }
}

/// `node` moved to `(x, z)` µm on the open ground, square to its axes.
fn moved_to(t: &Town, node: Id, x: i64, z: i64) -> Change {
    let n = t.tree.node(t.tree.handle(node).unwrap()).unwrap();
    let place = n.place().unwrap();
    let from = Frame {
        node: n.parent().unwrap(),
        slot: n.slot(),
    };
    let pose = Pose {
        frame: from,
        position: Vec3::new(x, place.position.y, z),
        orientation: Quat::IDENTITY,
        support: place.support,
    };
    Change::Reparent { node, from, pose }
}

/// The loose things standing on the open ground with one small box and no children, in the tree's order.
fn loose(t: &Town) -> Vec<Id> {
    let g = t.tree.handle(t.ground).unwrap();
    t.tree
        .children(g)
        .unwrap_or(&[])
        .iter()
        .filter_map(|&h| {
            let n = t.tree.node(h)?;
            let one = matches!(n.fields().get(&F_SOLIDS), Some(Value::Array(r)) if r.len() == 1);
            (one && t.tree.children(h).is_none_or(<[_]>::is_empty) && n.place().is_some())
                .then(|| n.id())
        })
        .collect()
}

/// The world as the test begins: two crates in one square of the open ground, and a body gliding from inside the
/// clearance round the first (as from its seat) to a point 350 mm off its east face, which the ground holds.
fn gliding() -> (Town, [Id; 2], Controller, Id, Vec3) {
    let (mut t, _) = common::town(b"souls/edit-glide-landing/1");
    let g = t.ground;
    let crates: Vec<Id> = loose(&t).into_iter().take(2).collect();
    let crates = [crates[0], crates[1]];
    let mut set: Vec<Change> = crates.iter().map(|&c| crate_box(c)).collect();
    set.push(moved_to(&t, crates[0], -27 * M, -27 * M));
    set.push(moved_to(&t, crates[1], -23 * M, -27 * M));
    let p = part(&t, set);
    let known = Known::of(&t);
    let (_, _, r) = guard_kept_classes(
        &t.tree,
        &t.doors.header.clone(),
        &p,
        &known,
        [Size::Standard],
    )
    .unwrap();
    drop(known);
    t.install(r, &p).unwrap();

    let frame = Frame {
        node: g,
        slot: None,
    };
    let surface = &t.surfaces_for(Size::Standard).unwrap()[&g];
    let edge = -27 * M + HALF * 1000;
    let inside = Vec3::new(edge + 200_000, 0, -27 * M);
    assert!(
        surface
            .place_built(
                common::id(1),
                frame,
                inside,
                Quat::IDENTITY,
                Build::STANDARD
            )
            .is_err_and(|e| e.name == "off-surface"),
        "the glide starts inside the clearance"
    );
    let landed = surface
        .place_built(
            common::id(1),
            frame,
            Vec3::new(edge + 350_000, 0, -27 * M),
            Quat::IDENTITY,
            Build::STANDARD,
        )
        .expect("the ground holds where it lands");
    let mut start = landed;
    start.pose.position = Vec3::new(inside.x, landed.pose.position.y, inside.z);
    let mut ctl = Controller::new();
    ctl.add_built(common::humanoid(), start, Build::STANDARD)
        .unwrap();
    ctl.glide(
        start.id,
        Glide {
            to: landed.pose.position,
            from_at: 0,
            by: 600_000,
            land: Some(g),
        },
    )
    .unwrap();
    (t, crates, ctl, start.id, landed.pose.position)
}

#[test]
fn i8572_an_edit_beside_a_body_stepping_off_a_seat_commits_and_it_lands() {
    let (mut t, crates, mut ctl, body, to) = gliding();
    let g = t.ground;
    // Partway: the body is still inside the clearance.
    let surfaces = t.surfaces_for(Size::Standard).unwrap().clone();
    ctl.step(&surfaces, 50_000, 50_000);
    let basis = ctl.build_basis(body).unwrap();
    assert!(ctl.glide_ends(body).is_some(), "it glides to land");
    assert_ne!(basis.moved.pose.position, to, "under way");

    // The god moves the other crate in the same square: that square is cut again.
    let p = part(&t, vec![moved_to(&t, crates[1], -23 * M, -26 * M)]);
    let known = Known::of(&t);
    let (_, _, r) = guard_kept_classes(
        &t.tree,
        &t.doors.header.clone(),
        &p,
        &known,
        [Size::Standard],
    )
    .unwrap();
    drop(known);
    assert!(r.affects(&basis, g), "the edit cuts its square again");
    // On main: `off-surface`, the point under way placed on the new ground.
    let (_, rebinds) = r
        .prepare_rebind_surfaces(std::slice::from_ref(&basis), g)
        .unwrap_or_else(|e| panic!("placed for the edit: {}: {}", e.name, e.detail));
    t.check_landings(&r, &ctl).expect("its landing holds");
    match ctl.certify_or_walked(&rebinds).expect("certified") {
        Certified::Ready(out) => assert!(out.is_empty(), "nothing to bind while it glides"),
        Certified::WalkedOn => panic!("it glides on, it never walked"),
    }
    t.install(r, &p).unwrap();

    // It lands on the changed ground, where its glide ends.
    let surfaces = t.surfaces_for(Size::Standard).unwrap().clone();
    let mut at = 50_000;
    while ctl.glide_ends(body).is_some() {
        at += 50_000;
        assert!(at <= 2_000_000, "it lands");
        ctl.step(&surfaces, 50_000, at);
    }
    let landed = ctl.build_basis(body).unwrap().moved;
    assert_eq!(landed.pose.position, to);
    let again = surfaces[&g]
        .place_built(
            body,
            landed.pose.frame,
            to,
            landed.pose.orientation,
            Build::STANDARD,
        )
        .unwrap();
    assert_eq!((landed.piece, landed.tri), (again.piece, again.tri));
}

#[test]
fn i8572_a_body_that_landed_after_the_edit_was_placed_is_certified_where_it_landed() {
    let (t, crates, mut ctl, body, to) = gliding();
    let g = t.ground;
    let surfaces = t.surfaces_for(Size::Standard).unwrap().clone();
    ctl.step(&surfaces, 50_000, 50_000);
    let basis = ctl.build_basis(body).unwrap();
    let p = part(&t, vec![moved_to(&t, crates[1], -23 * M, -26 * M)]);
    let known = Known::of(&t);
    let (_, _, r) = guard_kept_classes(
        &t.tree,
        &t.doors.header.clone(),
        &p,
        &known,
        [Size::Standard],
    )
    .unwrap();
    drop(known);
    let (_, rebinds) = r
        .prepare_rebind_surfaces(std::slice::from_ref(&basis), g)
        .unwrap();
    // It lands on the ground as it was before the commit.
    let mut at = 50_000;
    while ctl.glide_ends(body).is_some() {
        at += 50_000;
        assert!(at <= 2_000_000, "it lands");
        ctl.step(&surfaces, 50_000, at);
    }
    assert_eq!(ctl.build_basis(body).unwrap().moved.pose.position, to);
    match ctl.certify_or_walked(&rebinds).expect("certified") {
        Certified::Ready(out) => {
            assert_eq!(out.len(), 1);
            assert_eq!(out[0].1.pose.position, to);
        }
        Certified::WalkedOn => panic!("it stands where it was placed for the edit"),
    }
}

#[test]
fn i8572_an_edit_that_covers_the_landing_is_refused_at_prepare_and_at_commit() {
    let (t, crates, mut ctl, body, to) = gliding();
    let g = t.ground;
    let surfaces = t.surfaces_for(Size::Standard).unwrap().clone();
    ctl.step(&surfaces, 50_000, 50_000);
    assert!(ctl.glide_ends(body).is_some(), "it glides to land");
    let basis = ctl.build_basis(body).unwrap();
    // The other crate moved onto where the glide lands: its box covers the landing point.
    let p = part(&t, vec![moved_to(&t, crates[1], to.x + 300_000, to.z)]);
    let known = Known::of(&t);
    let (_, _, r) = guard_kept_classes(
        &t.tree,
        &t.doors.header.clone(),
        &p,
        &known,
        [Size::Standard],
    )
    .unwrap();
    drop(known);
    assert!(r.affects(&basis, g), "the edit cuts its square again");
    // Prepared: the body is placed where it lands, which the changed ground no longer holds.
    let prepared = r.prepare_rebind_surfaces(std::slice::from_ref(&basis), g);
    assert!(
        prepared.as_ref().is_err_and(|e| e.name == "off-surface"),
        "refused at prepare: {:?}",
        prepared.err().map(|e| e.name)
    );
    // Held past prepare all the same, the commit's landing check refuses it.
    let landed = t.check_landings(&r, &ctl);
    assert!(
        landed
            .as_ref()
            .is_err_and(|e| e.name == "edit.body-support-changed"),
        "refused at commit: {:?}",
        landed.err().map(|e| e.name)
    );
}
