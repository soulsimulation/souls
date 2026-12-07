//! A creator's edit beside a standing Soul (#5633): the edit check and the mover agree at the edge the edit makes.
//!
//! - **The sweep** (`edit_check_and_mover_agree_at_an_edge`, in CI): N2's test world with the medium, large and giant
//!   classes prepared, as `edit_classes.rs` sets it up. Four loose things on the open ground are set to 1 m crates, one
//!   for each body class; each edit then moves all four so that the ground cut round each crate for its own class ends
//!   on one line: on a minus coordinate, on a whole millimetre inside a square, or on a square's line; across x or
//!   across z. Beside each line stands a Soul of that class 1, 250, 499, 500 and 501 µm and 1, 2, 10, 19, 20 and 21 mm
//!   on each side of it, and one in the crate's middle, the control the check must refuse.
//! - **What is asked, for each Soul.** The edit check: the kept guard (`guard_kept_classes`, as the world runs it) and
//!   the whole rebuild's (`guard_for`). The commit's placing (`Rebuilt::prepare_rebinds`, as `worldd`'s prepared maps
//!   place each body the rebuild touches at its exact point). Then, with the edit installed on the town (the kept
//!   rebuild) and on a town built whole from the edited tree, the mover: it holds the Soul where it stands
//!   (`Town::relocate`), the town finds it on its class's map (`Town::may_walk_to` its own point), and a walk to the
//!   square's middle can start (`World::plan`).
//! - **The rule.** Never "edit allowed" with "the mover does not hold the Soul"; the kept and the whole rebuild give
//!   the same answers. Refusals are fine. Every Soul stands on its ground before the edit.
//! - **Known to fail** (`Row::known`, #5633's follow-up task): the check allows an edit that leaves a Soul up to 20 mm
//!   inside the cut, where the mover does not hold it. Those rows are expected, and the test fails if any other row
//!   is allowed and not held, or if a fix clears them without clearing the list.
//!
//! `cargo test -p sim --test edit_edges -- --nocapture` prints the table.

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
use sim::controller::Controller;
use sim::edit::safety::{Known, Who, guard_for, guard_kept_classes};
use sim::mover::Body;
use sim::routes::ALL;
use sim::walk::World;
use sim::walk::town::Town;
use std::collections::BTreeMap;

const CLASSES: [Size; 4] = [Size::Standard, Size::Medium, Size::Large, Size::Giant];
/// How far beyond a body's radius the ground is cut round a box, mm (`sim::ground::CUT_ROOM`).
const CUT_ROOM: i64 = sim::ground::CUT_ROOM;
/// The crates' half size, mm.
const HALF: i64 = 500;
/// The offsets from the line, µm.
const OFFSETS: [i64; 11] = [
    1, 250, 499, 500, 501, 1_000, 2_000, 10_000, 19_000, 20_000, 21_000,
];
/// Where each class's crate stands across the line, mm: apart from each other and from every line.
const ACROSS: [i64; 4] = [-25_000, -19_000, -2_000, 24_000];

/// The kinds of line: a minus coordinate, a whole millimetre inside a square, a square's line (mm).
const LINES: [(&str, i64); 3] = [
    ("minus", -9_437),
    ("in square", 7_321),
    ("square line", 16_000),
];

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

fn build(size: Size) -> Build {
    Build {
        size,
        ..Build::STANDARD
    }
}

/// A point `along` µm on the axis and `across` µm on the other one.
fn point(axis: char, along: i64, across: i64) -> (i64, i64) {
    if axis == 'x' {
        (along, across)
    } else {
        (across, along)
    }
}

/// One Soul of the sweep: its class, where it stands from the line (µm; minus is towards the crate, none in the
/// crate's middle), and the answers.
struct Row {
    size: Size,
    axis: char,
    line: &'static str,
    off: Option<i64>,
    /// The check: kept, whole (`None` allowed, else the refusal's name).
    kept: Option<&'static str>,
    whole: Option<&'static str>,
    /// The commit's placing: none when the rebuild does not touch the body.
    rebind: Option<Result<(), &'static str>>,
    /// The mover, on the kept and the whole town: held, found, a walk starts.
    mover_kept: [bool; 3],
    mover_whole: [bool; 3],
}

impl Row {
    fn allowed(&self) -> bool {
        self.kept.is_none()
    }
    fn wrong(&self) -> bool {
        self.allowed() && !(self.mover_kept[0] && self.mover_whole[0])
    }
    fn agree(&self) -> bool {
        self.kept == self.whole && self.mover_kept == self.mover_whole
    }
    /// Known to fail (#5633's sweep, its fix a task of its own): a Soul standing up to 20 mm inside the cut. The check
    /// finds it ground after the edit within `AT_EDGE` (20 mm, `sim::edit::safety`) and allows the edit; the mover,
    /// which reads the exact point, does not hold it there. On a square's line the check reads only the squares that
    /// hold the point rounded to the millimetre, so only a Soul within half a millimetre of the line is allowed. The
    /// commit's placing refuses each (`off-surface`), so the world refuses the edit, but not by the check's name.
    fn known(&self) -> bool {
        let Some(o) = self.off.filter(|&o| o < 0) else {
            return false;
        };
        -o <= if self.line == "square line" {
            500
        } else {
            20_000
        }
    }
}

fn mover(t: &mut Town, b: &Body, goal: Vec3) -> [bool; 3] {
    let held = t.relocate(b);
    let at = held.as_ref().unwrap_or(b);
    let found = t.may_walk_to(at, at.pose.position);
    let walk = t.plan(at, t.ground, goal).is_ok();
    [held.is_ok(), found, walk]
}

fn yn(b: bool) -> &'static str {
    if b { "yes" } else { "no" }
}

#[test]
fn edit_check_and_mover_agree_at_an_edge() {
    let (mut t, _) = common::town(b"souls/edit-edges-test/1");
    t.prepare_classes(CLASSES).unwrap();
    let g = t.ground;
    let crates: Vec<Id> = loose(&t).into_iter().take(CLASSES.len()).collect();
    assert_eq!(crates.len(), CLASSES.len(), "a loose thing for each class");
    // The four set to crates, parked in the square's south-west.
    let mut set: Vec<Change> = crates.iter().map(|&c| crate_box(c)).collect();
    for (k, &c) in crates.iter().enumerate() {
        set.push(moved_to(
            &t,
            c,
            -27_000_000 + k as i64 * 2_500_000,
            -27_000_000,
        ));
    }
    let p = part(&t, set);
    let known = Known::of(&t);
    let (_, _, r) =
        guard_kept_classes(&t.tree, &t.doors.header.clone(), &p, &known, CLASSES).unwrap();
    drop(known);
    t.install(r, &p).unwrap();

    let goal = Vec3::new(0, 0, 0);
    let mut rows = Vec::new();
    let mut n = 0u64;
    for axis in ['x', 'z'] {
        for (line, at) in LINES {
            // Each class's crate, its cut ending on the line: the crate below it, the Souls on either side.
            let mut changes = Vec::new();
            let mut souls: Vec<(usize, Option<i64>, Body)> = Vec::new();
            let mut ctl = Controller::new();
            for (k, &size) in CLASSES.iter().enumerate() {
                let d = size.radius_mm() + CUT_ROOM;
                let middle = (at - d - HALF) * 1000;
                let across = ACROSS[k] * 1000;
                let (x, z) = point(axis, middle, across);
                changes.push(moved_to(&t, crates[k], x, z));
                let surface = &t.surfaces_for(size).unwrap()[&g];
                let offs = OFFSETS
                    .iter()
                    .flat_map(|&o| [Some(-o), Some(o)])
                    .chain([None]);
                for off in offs {
                    let along = off.map_or(middle, |o| at * 1000 + o);
                    let (x, z) = point(axis, along, across);
                    n += 1;
                    let id = common::id(10_000 + n);
                    let b = surface
                        .place_built(
                            id,
                            Frame {
                                node: g,
                                slot: None,
                            },
                            Vec3::new(x, 0, z),
                            Quat::IDENTITY,
                            build(size),
                        )
                        .unwrap_or_else(|e| {
                            panic!(
                                "{size:?} {axis} {line} {off:?}: on its ground before: {}",
                                e.name
                            )
                        });
                    ctl.add_built(common::humanoid(), b, build(size)).unwrap();
                    souls.push((k, off, b));
                }
            }
            for &(k, _, b) in &souls {
                t.set_class(b.id, CLASSES[k]);
            }
            let p = part(&t, changes);
            let header = t.doors.header.clone();
            let known = Known::of(&t);
            let (standard, mut kept, r) =
                guard_kept_classes(&t.tree, &header, &p, &known, CLASSES).expect("the kept guard");
            drop(known);
            kept.insert(Size::Standard, standard);
            let whole: BTreeMap<Size, _> = CLASSES
                .iter()
                .map(|&s| (s, guard_for(&t.tree, &header, Some(g), &p, s).unwrap()))
                .collect();
            let mut cases = Vec::new();
            for &(k, off, b) in &souls {
                let size = CLASSES[k];
                let who = Who {
                    soul: b.id,
                    body: b.id,
                    pose: b.pose,
                    has: ALL,
                    crossing: None,
                };
                let name = |v: Vec<replica::edit::Unsafe>| v.first().map(|u| u.name);
                let basis = ctl.build_basis(b.id).unwrap();
                let rebind = r.affects(&basis, g).then(|| {
                    r.prepare_rebinds(&[basis], g)
                        .map(|_| ())
                        .map_err(|e| e.name)
                });
                cases.push((
                    k,
                    off,
                    b,
                    name(kept[&size].judge(&[who])),
                    name(whole[&size].judge(&[who])),
                    rebind,
                ));
            }
            t.install(r, &p)
                .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
            let mut w = t.copy().expect("the whole town");
            for (k, off, b, kept, whole, rebind) in cases {
                rows.push(Row {
                    size: CLASSES[k],
                    axis,
                    line,
                    off,
                    kept,
                    whole,
                    rebind,
                    mover_kept: mover(&mut t, &b, goal),
                    mover_whole: mover(&mut w, &b, goal),
                });
            }
        }
    }

    println!(
        "| class | offset (µm) | axis | line | check (kept) | check (whole) | commit's placing | mover kept: held, found, walk | mover whole: held, found, walk | agree |"
    );
    println!("|---|---|---|---|---|---|---|---|---|---|");
    for r in &rows {
        let m = |a: [bool; 3]| format!("{}, {}, {}", yn(a[0]), yn(a[1]), yn(a[2]));
        println!(
            "| {:?} | {} | {} | {} | {} | {} | {} | {} | {} | {} |",
            r.size,
            r.off.map_or("crate's middle".into(), |o| format!("{o:+}")),
            r.axis,
            r.line,
            r.kept.unwrap_or("allowed"),
            r.whole.unwrap_or("allowed"),
            match r.rebind {
                None => "not touched",
                Some(Ok(())) => "placed",
                Some(Err(e)) => e,
            },
            m(r.mover_kept),
            m(r.mover_whole),
            yn(r.agree()),
        );
    }
    let wrong: Vec<String> = rows
        .iter()
        .filter(|r| r.wrong())
        .map(|r| format!("{:?} {} {} {:?}", r.size, r.axis, r.line, r.off))
        .collect();
    let differ: Vec<String> = rows
        .iter()
        .filter(|r| !r.agree())
        .map(|r| format!("{:?} {} {} {:?}", r.size, r.axis, r.line, r.off))
        .collect();
    println!(
        "{} Souls: {} allowed, {} refused, {} allowed and not held, {} where kept and whole differ",
        rows.len(),
        rows.iter().filter(|r| r.allowed()).count(),
        rows.iter().filter(|r| !r.allowed()).count(),
        wrong.len(),
        differ.len()
    );
    for r in rows.iter().filter(|r| r.off.is_none()) {
        assert!(
            !r.allowed(),
            "the control: {:?} {} {}: refused",
            r.size,
            r.axis,
            r.line
        );
    }
    assert!(differ.is_empty(), "kept and whole differ: {differ:#?}");
    for r in &rows {
        let name = format!("{:?} {} {} {:?}", r.size, r.axis, r.line, r.off);
        // Outside the cut, the Soul stays where it stands, held, found and free to walk.
        if r.off.is_some_and(|o| o > 0) {
            assert!(r.allowed(), "{name}: allowed");
            assert_eq!(r.mover_kept, [true; 3], "{name}: the mover holds it");
        }
        // The known wrong allows, and only those (a fix that clears them clears this list too).
        assert_eq!(r.wrong(), r.known(), "{name}: allowed and not held");
        if r.known() {
            assert!(
                matches!(r.rebind, Some(Err(_))),
                "{name}: the commit's placing refuses the known wrong allow"
            );
        }
    }
}
