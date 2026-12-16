//! #8584: a god's edit beside a Soul the world carries along a track to the floor: a step down from a place it stood
//! in (a lectern, #5669) or a climb out (E11d). The track's first stretch lies inside the walking clearance round the
//! thing it leaves. An edit that cuts that square again placed the body at its point under way on the new ground and
//! was refused `off-surface` until the body arrived, or `edit.body-stale` at the commit because its track had moved on.
//! Now, as #8572 did for the glide off a seat, the body is placed where its track lands: the edit commits while it is
//! carried, and it lands on the changed ground. One that has landed before the commit is certified where it landed. An
//! edit that buries the landing is still refused.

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
use sim::controller::{Certified, Controller, Glide, Track};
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

/// How the world carries the body out: a step down from a place it stood in, or a climb out.
#[derive(Clone, Copy)]
enum Out {
    StepDown,
    ClimbOut,
}

/// The world as the test begins: two crates in one square of the open ground, and a body the world carries from inside
/// the clearance round the first (as from a place on it) to a point 350 mm off its east face, which the ground holds.
fn carried(out: Out) -> (Town, [Id; 2], Controller, Id, Vec3) {
    let (mut t, _) = common::town(b"souls/edit-track-landing/1");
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
    let landed = surface
        .place_built(
            common::id(1),
            frame,
            Vec3::new(edge + 350_000, 0, -27 * M),
            Quat::IDENTITY,
            Build::STANDARD,
        )
        .expect("the ground holds where it lands");
    let to = landed.pose.position;
    // A place it stood in keeps its height (300 mm up) to the edge of its thing's box, then steps down; a climb out
    // goes straight from inside the clearance.
    let (from, track): (Vec3, Track) = match out {
        Out::StepDown => {
            let from = Vec3::new(edge + 100_000, to.y + 300_000, to.z);
            let side = Vec3::new(edge + 250_000, to.y, to.z);
            (from, sim::slots::step_down_track(g, from, side, to))
        }
        Out::ClimbOut => {
            let from = Vec3::new(edge + 150_000, to.y, to.z);
            (from, sim::slots::climb_track(g, to))
        }
    };
    assert!(
        surface
            .place_built(
                common::id(1),
                frame,
                Vec3::new(edge + 200_000, to.y, to.z),
                Quat::IDENTITY,
                Build::STANDARD
            )
            .is_err_and(|e| e.name == "off-surface"),
        "its way out starts inside the clearance"
    );
    let mut start = landed;
    start.pose.position = from;
    let mut ctl = Controller::new();
    ctl.add_built(common::humanoid(), start, Build::STANDARD)
        .unwrap();
    ctl.carry_out(start.id, track).unwrap();
    (t, crates, ctl, start.id, to)
}

/// The edit in the same square as the body: the other crate moved 1 m north.
fn nearby(t: &Town, crates: [Id; 2]) -> (Part, sim::walk::town::Rebuilt) {
    let p = part(t, vec![moved_to(t, crates[1], -23 * M, -26 * M)]);
    let known = Known::of(t);
    let (_, _, r) = guard_kept_classes(
        &t.tree,
        &t.doors.header.clone(),
        &p,
        &known,
        [Size::Standard],
    )
    .unwrap();
    drop(known);
    (p, r)
}

/// Steps the controller until the world's carry ends, from `at`.
fn land(ctl: &mut Controller, t: &Town, body: Id, mut at: i64) {
    let surfaces = t.surfaces_for(Size::Standard).unwrap().clone();
    while ctl.carried(body) {
        at += 50_000;
        assert!(at <= 3_000_000, "it lands");
        let stepped = ctl.step(&surfaces, 50_000, at);
        assert!(stepped.refused.is_empty(), "{:?}", stepped.refused);
    }
}

fn commits_while_carried(out: Out) {
    let (mut t, crates, mut ctl, body, to) = carried(out);
    let g = t.ground;
    // Partway: the body is still inside the clearance.
    let surfaces = t.surfaces_for(Size::Standard).unwrap().clone();
    ctl.step(&surfaces, 50_000, 50_000);
    let basis = ctl.build_basis(body).unwrap();
    assert!(ctl.carried(body), "it is carried");
    let under_way = basis.moved.pose.position;
    assert!(
        surfaces[&g]
            .place_built(
                body,
                basis.moved.pose.frame,
                Vec3::new(under_way.x, to.y, under_way.z),
                Quat::IDENTITY,
                Build::STANDARD
            )
            .is_err_and(|e| e.name == "off-surface"),
        "under way, inside the clearance"
    );

    let (p, r) = nearby(&t, crates);
    assert!(r.affects(&basis, g), "the edit cuts its square again");
    // On main: `off-surface`, the point under way placed on the new ground.
    let (_, rebinds) = r
        .prepare_rebind_surfaces(std::slice::from_ref(&basis), g)
        .unwrap_or_else(|e| panic!("placed for the edit: {}: {}", e.name, e.detail));
    t.check_landings(&r, &ctl).expect("its landing holds");
    assert_eq!(basis.lands_dry(), Some((g, to)), "where its track lands");
    // A tick later its line has moved on (on main: `edit.body-stale`); it lands where it was placed all the same.
    ctl.step(&surfaces, 50_000, 100_000);
    assert!(ctl.carried(body), "still carried");
    match ctl.certify_or_walked(&rebinds).expect("certified") {
        Certified::Ready(out) => assert!(out.is_empty(), "nothing to bind while it is carried"),
        Certified::WalkedOn => panic!("it is carried on, it never walked"),
    }
    t.install(r, &p).unwrap();

    // It lands on the changed ground, where its track ends.
    land(&mut ctl, &t, body, 100_000);
    let landed = ctl.build_basis(body).unwrap().moved;
    assert_eq!(landed.pose.position, to);
    let surfaces = t.surfaces_for(Size::Standard).unwrap();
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

fn certified_where_it_landed(out: Out) {
    let (t, crates, mut ctl, body, to) = carried(out);
    let g = t.ground;
    let surfaces = t.surfaces_for(Size::Standard).unwrap().clone();
    ctl.step(&surfaces, 50_000, 50_000);
    let basis = ctl.build_basis(body).unwrap();
    let (_, r) = nearby(&t, crates);
    let (_, rebinds) = r
        .prepare_rebind_surfaces(std::slice::from_ref(&basis), g)
        .unwrap();
    // It lands on the ground as it was before the commit.
    land(&mut ctl, &t, body, 50_000);
    assert_eq!(ctl.build_basis(body).unwrap().moved.pose.position, to);
    match ctl.certify_or_walked(&rebinds).expect("certified") {
        Certified::Ready(out) => {
            assert_eq!(out.len(), 1);
            assert_eq!(out[0].1.pose.position, to);
        }
        Certified::WalkedOn => panic!("it stands where it was placed for the edit"),
    }
}

fn burying_the_landing_is_refused(out: Out) {
    let (t, crates, mut ctl, body, to) = carried(out);
    let g = t.ground;
    let surfaces = t.surfaces_for(Size::Standard).unwrap().clone();
    ctl.step(&surfaces, 50_000, 50_000);
    assert!(ctl.carried(body), "it is carried");
    let basis = ctl.build_basis(body).unwrap();
    // The other crate moved onto where the track lands: its box covers the landing point.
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
    let prepared = r.prepare_rebind_surfaces(std::slice::from_ref(&basis), g);
    assert!(
        prepared.as_ref().is_err_and(|e| e.name == "off-surface"),
        "refused at prepare: {:?}",
        prepared.err().map(|e| e.name)
    );
    let landed = t.check_landings(&r, &ctl);
    assert!(
        landed
            .as_ref()
            .is_err_and(|e| e.name == "edit.body-support-changed"),
        "refused at commit: {:?}",
        landed.err().map(|e| e.name)
    );
}

#[test]
fn i8584_an_edit_beside_a_body_stepping_down_from_a_place_commits_and_it_lands() {
    commits_while_carried(Out::StepDown);
}

#[test]
fn i8584_an_edit_beside_a_body_climbing_out_commits_and_it_lands() {
    commits_while_carried(Out::ClimbOut);
}

#[test]
fn i8584_a_body_stepped_down_after_the_edit_was_placed_is_certified_where_it_landed() {
    certified_where_it_landed(Out::StepDown);
}

#[test]
fn i8584_a_body_climbed_out_after_the_edit_was_placed_is_certified_where_it_landed() {
    certified_where_it_landed(Out::ClimbOut);
}

#[test]
fn i8584_an_edit_that_buries_a_step_down_landing_is_refused() {
    burying_the_landing_is_refused(Out::StepDown);
}

#[test]
fn i8584_an_edit_that_buries_a_climb_out_landing_is_refused() {
    burying_the_landing_is_refused(Out::ClimbOut);
}

/// A carry out stopped part-way (the world holds the body where it is, off the ground inside the clearance): it lands
/// nowhere, so an edit placed while it was carried is refused at the commit, and one prepared now is refused where it
/// stands. It is never placed at the landing it no longer goes to.
fn stopped_part_way_is_never_placed(out: Out) {
    let (t, crates, mut ctl, body, to) = carried(out);
    let g = t.ground;
    let surfaces = t.surfaces_for(Size::Standard).unwrap().clone();
    ctl.step(&surfaces, 50_000, 50_000);
    let basis = ctl.build_basis(body).unwrap();
    assert_eq!(basis.lands_dry(), Some((g, to)));
    let (_, r) = nearby(&t, crates);
    let (_, rebinds) = r
        .prepare_rebind_surfaces(std::slice::from_ref(&basis), g)
        .unwrap();
    // Stopped where it is: held there by a glide that lands nowhere.
    let here = basis.moved.pose.position;
    ctl.reglide(
        body,
        Glide {
            to: here,
            from_at: 50_000,
            by: 50_000,
            land: None,
        },
        Vec::new(),
    )
    .unwrap();
    ctl.step(&surfaces, 50_000, 100_000);
    let stopped = ctl.build_basis(body).unwrap();
    assert_eq!(
        stopped.moved.pose.position, here,
        "it stays where it stopped"
    );
    assert_eq!(stopped.lands_dry(), None, "it lands nowhere now");
    let certified = ctl.certify_or_walked(&rebinds);
    assert!(
        certified
            .as_ref()
            .is_err_and(|e| e.name == "edit.body-stale"),
        "refused at commit: {:?}",
        certified.as_ref().map(|_| ()).map_err(|e| e.name)
    );
    let again = r.prepare_rebind_surfaces(std::slice::from_ref(&stopped), g);
    assert!(
        again.as_ref().is_err_and(|e| e.name == "off-surface"),
        "refused where it stands: {:?}",
        again.as_ref().map(|_| ()).map_err(|e| e.name)
    );
}

#[test]
fn i8584_a_step_down_stopped_part_way_is_never_placed() {
    stopped_part_way_is_never_placed(Out::StepDown);
}

#[test]
fn i8584_a_climb_out_stopped_part_way_is_never_placed() {
    stopped_part_way_is_never_placed(Out::ClimbOut);
}
