//! A creator's edit judged for every body class on the town's kept basis (#6285).
//!
//! - **A3** (`each_class_kept_guard_judges_as_the_whole_rebuild`, N2's test world, in CI): a series of creator's edits,
//!   each installed on the town before the next, every one guarded for the medium, large and giant classes by
//!   `guard_kept_classes` (each class's own map and what the rebuild cut again for it) and by `guard_for` (each
//!   class's whole ground cut on both sides); their verdicts for bodies spread over the ground are the same, and the
//!   standard class's, the reference G2b compares with, too.
//! - **#6290** (`ring_to_crate_kept_guard_judges_as_the_whole_rebuild`, in CI): the ring, which holds the open ground's
//!   east edge, set to a crate: the edge moves in, and the verdicts are the same. `eden_edge_edits_timed`
//!   (`--ignored`, the Eden facts file): edits on the things at Eden's four edges, the kept guard for all four classes
//!   timed (`cargo test -p sim --release --test edit_classes eden_edge -- --ignored --nocapture`).
//! - **#7584** (`a_body_that_changed_class_since_the_check_is_never_judged_on_another_classes_guard`, in CI): a crew's
//!   part checked with every body standard, one of them large by its commit: given back, to be refused
//!   `edit.class-unchecked` as an edit's commit refuses it, never judged on the standard guard.
//! - **A1** (`eden_edit_classes_timed`, `--ignored`, needs the exported Eden facts file): the same on Eden, timed: the
//!   guard for the standard class alone (an edit with no other body class present), the guard as `plan_classes` made it
//!   before #6285 (the standard class kept, each other class built whole), and the kept guard for all four classes.
//!   `cargo test -p sim --release --test edit_classes -- --ignored --nocapture`.

// Times its own runs: the wall-clock rule (K7) binds the engine, not this test.
#![allow(clippy::disallowed_methods)]

mod common;

use import_eden::F_SOLIDS;
use replica::effects::{
    Actor, Body as EffectBody, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest,
};
use replica::encode::{Value, encode};
use replica::ids::Id;
use replica::kinds::sizes::Size;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::world_model::Audience;
use sim::edit::safety::{
    CLASS_UNCHECKED, Known, Unchecked, Who, check_on_classes, guard_for, guard_kept,
    guard_kept_classes, judge_by_class,
};
use sim::routes::ALL;
use sim::walk::town::Town;
use std::collections::BTreeMap;
use std::time::Instant;

const CLASSES: [Size; 3] = [Size::Medium, Size::Large, Size::Giant];

fn part(t: &Town, node: Id, change: Change) -> Part {
    let e = Effect {
        envelope: Envelope {
            sequence: t.doors.next,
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
    };
    let bytes = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(t.doors.header.hash().to_bytes())),
        (2, Value::Array(vec![e.to_value()])),
    ])))
    .unwrap();
    Part::read(&bytes).unwrap()
}

/// `node`'s only box set to `hx` by `hz` mm half-sizes, 1.2 m tall: a crate, or a wall when long.
fn set_box(t: &Town, node: Id, hx: u64, hz: u64) -> Part {
    let row = [0u64, 0, hx, hz, 0, 0, 1_200];
    part(
        t,
        node,
        Change::Set {
            node,
            field: F_SOLIDS,
            to: Value::Array(vec![Value::Array(
                row.iter().map(|&v| Value::Uint(v)).collect(),
            )]),
            by: None,
        },
    )
}

/// `node` moved 1.5 m along x on its parent.
fn moved(t: &Town, node: Id) -> Part {
    moved_by(t, node, 1_500_000, 0)
}

/// `node` moved `dx` by `dz` µm on its parent.
fn moved_by(t: &Town, node: Id, dx: i64, dz: i64) -> Part {
    let n = t.tree.node(t.tree.handle(node).unwrap()).unwrap();
    let place = n.place().unwrap();
    let from = Frame {
        node: n.parent().unwrap(),
        slot: n.slot(),
    };
    let pose = Pose {
        frame: from,
        position: Vec3::new(
            place.position.x + dx,
            place.position.y,
            place.position.z + dz,
        ),
        orientation: place.orientation,
        support: place.support,
    };
    part(t, node, Change::Reparent { node, from, pose })
}

/// A box row (`[x, z, half x, half z, ..]`, mm) at most 4 m across: a thing, not a ring round the world, whose box
/// set to a crate would move the open ground's edge.
fn small(row: &Value) -> bool {
    let Value::Array(r) = row else { return false };
    let half = |k: usize| match r.get(k) {
        Some(Value::Uint(v)) => *v <= 2_000,
        _ => false,
    };
    half(2) && half(3)
}

/// The small things (each box at most 4 m across) with no children, anywhere in the tree, in its order.
fn things(t: &Town) -> Vec<Id> {
    let mut out = Vec::new();
    let mut stack = vec![t.tree.root()];
    while let Some(h) = stack.pop() {
        let kids = t.tree.children(h).unwrap_or(&[]);
        stack.extend(kids.iter().rev().copied());
        if let Some(n) = t.tree.node(h)
            && let Some(Value::Array(rows)) = n.fields().get(&F_SOLIDS)
            && rows.iter().all(small)
            && kids.is_empty()
            && n.place().is_some()
        {
            out.push(n.id());
        }
    }
    out
}

/// Up to `most` bodies standing on the town's map, spread over all of it, each with a different set of abilities.
fn bodies(t: &Town, most: usize) -> Vec<Who> {
    let mut spots = Vec::new();
    for q in 0..t.map.counts().0 as u32 {
        if t.map.water_of(q).is_none() {
            let node = t.map.patch_of(q).node;
            spots.extend(t.map.standing(q).into_iter().map(|s| (node, s)));
        }
    }
    let step = spots.len().div_ceil(most).max(1);
    spots
        .into_iter()
        .step_by(step)
        .enumerate()
        .map(|(k, (node, s))| Who {
            soul: common::id(100 + k as u64),
            body: common::id(5_000 + k as u64),
            pose: Pose {
                frame: Frame { node, slot: None },
                position: Vec3::new(s[0] * 1000, s[1] * 1000, s[2] * 1000),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: node,
                    height: 0,
                },
            },
            has: (k as u8) & ALL,
            crossing: None,
            rise: None,
        })
        .collect()
}

/// The `k`th change of a series: a 1 m crate, a thing moved 1.5 m, or an 8 m wall, in turn.
fn change(t: &Town, node: Id, k: usize) -> Part {
    match k % 3 {
        0 => set_box(t, node, 500, 500),
        1 => moved(t, node),
        _ => set_box(t, node, 4_000, 150),
    }
}

/// Every class's kept guard for `p` judged as its whole rebuild's, for `who`; the kept rebuild installed. The verdicts
/// that were unsafe, summed.
fn judged_alike(t: &mut Town, p: &Part, who: &[Who]) -> usize {
    let header = t.doors.header.clone();
    let known = Known::of(t);
    let (standard, mut kept, r) =
        guard_kept_classes(&t.tree, &header, p, &known, CLASSES).expect("the kept guard");
    drop(known);
    kept.insert(Size::Standard, standard);
    let mut unsafe_ = 0;
    for (&size, guard) in &kept {
        let whole = guard_for(&t.tree, &header, Some(t.ground), p, size).expect("the whole guard");
        let v = guard.judge(who);
        assert_eq!(
            v,
            whole.judge(who),
            "A3: {size:?}'s kept guard judges as its whole rebuild"
        );
        unsafe_ += v.len();
    }
    t.install(r, p)
        .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
    unsafe_
}

#[test]
fn each_class_kept_guard_judges_as_the_whole_rebuild() {
    let (mut t, _) = common::town(b"souls/edit-classes-test/1");
    t.prepare_classes(CLASSES).unwrap();
    let who = bodies(&t, 64);
    let things = things(&t);
    assert!(things.len() >= 6, "things to change: {}", things.len());
    let mut unsafe_ = 0;
    // Each thing changed twice, a different change each time (12 edits on the test world's 6 small things).
    for k in 0..12 {
        let p = change(&t, things[k % things.len()], k + k / things.len());
        unsafe_ += judged_alike(&mut t, &p, &who);
    }
    println!(
        "A3 {} edits, {} bodies, 4 classes: the same verdicts; {unsafe_} unsafe",
        12,
        who.len()
    );
}

/// #6290: the ring (22 m across, the open ground's east edge) set to a 1 m crate moves the edge in from x 96 m to 80 m.
/// A whole build cuts no squares past it, so the bodies standing there have no ground after the change; every class's
/// kept guard judges as its whole rebuild and names them.
#[test]
fn ring_to_crate_kept_guard_judges_as_the_whole_rebuild() {
    let (mut t, names) = common::town(b"souls/edit-classes-test/1");
    t.prepare_classes(CLASSES).unwrap();
    let who = bodies(&t, 64);
    let p = set_box(&t, names["ring"], 500, 500);
    let header = t.doors.header.clone();
    let known = Known::of(&t);
    let (standard, mut kept, r) =
        guard_kept_classes(&t.tree, &header, &p, &known, CLASSES).expect("the kept guard");
    drop(known);
    kept.insert(Size::Standard, standard);
    for (&size, guard) in &kept {
        let whole = guard_for(&t.tree, &header, Some(t.ground), &p, size).expect("the whole guard");
        let v = guard.judge(&who);
        assert_eq!(
            v,
            whole.judge(&who),
            "{size:?}'s kept guard judges as its whole rebuild"
        );
        assert!(
            !v.is_empty(),
            "{size:?}: bodies past the new edge are named"
        );
        for u in &v {
            println!(
                "{size:?}: {} at x {} mm, z {} mm",
                u.name,
                u.at.x / 1000,
                u.at.z / 1000
            );
        }
    }
    t.install(r, &p)
        .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
}

fn eden() -> Town {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text =
        std::fs::read_to_string(path).expect("run v2/tools/import-eden/export/export.ts first");
    common::town_of(
        import_eden::load(&text).expect("Eden loads"),
        b"souls/edit-classes-test/1",
    )
    .0
}

fn ms(t: Instant) -> f64 {
    t.elapsed().as_secs_f64() * 1000.0
}

/// #6290: on Eden, four small things standing on the open ground, each moved into the middle of a square at the edge of
/// the open ground's cut (west, east, south, north) in turn, guarded for all four classes on the kept basis and timed: a
/// change on a square at the edge reads the edge again.
#[test]
#[ignore = "needs the exported Eden facts file"]
fn eden_edge_edits_timed() {
    const SQ: i64 = 16_000_000;
    let mut t = eden();
    t.prepare_classes(CLASSES).unwrap();
    let header = t.doors.header.clone();
    let mut e = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
    for q in 0..t.map.counts().0 as u32 {
        if let Some((i, j)) = t.map.patch_of(q).square {
            e = [e[0].min(i), e[1].min(j), e[2].max(i), e[3].max(j)];
        }
    }
    let mid = |k: i32| i64::from(k) * SQ + SQ / 2;
    let on_ground: Vec<(Id, Vec3)> = things(&t)
        .into_iter()
        .filter_map(|id| {
            let n = t.tree.node(t.tree.handle(id)?)?;
            let p = n.place()?.position;
            (n.parent() == Some(t.ground)).then_some((id, p))
        })
        .take(4)
        .collect();
    println!("Eden's open ground: squares {e:?}");
    let mut times = Vec::new();
    for (k, &(node, at)) in on_ground.iter().enumerate() {
        let (dx, dz) = match k {
            0 => (mid(e[0]) - at.x, 0),
            1 => (mid(e[2]) - at.x, 0),
            2 => (0, mid(e[1]) - at.z),
            _ => (0, mid(e[3]) - at.z),
        };
        let p = moved_by(&t, node, dx, dz);
        let at = Vec3::new(at.x + dx, at.y, at.z + dz);
        let known = Known::of(&t);
        let s = Instant::now();
        let (_, _, r) = guard_kept_classes(&t.tree, &header, &p, &known, CLASSES).unwrap();
        times.push(ms(s));
        drop(known);
        println!(
            "  edge edit at x {} m, z {} m: {:.0} ms, whole {:?}",
            at.x / 1_000_000,
            at.z / 1_000_000,
            times[times.len() - 1],
            r.why
        );
        t.install(r, &p)
            .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
    }
    println!(
        "#6290 Eden, {} edge edits, 4 classes kept: mean {:.0} ms",
        times.len(),
        times.iter().sum::<f64>() / times.len() as f64
    );
}

#[test]
#[ignore = "needs the exported Eden facts file"]
fn eden_edit_classes_timed() {
    let t0 = Instant::now();
    let mut t = eden();
    t.prepare_classes(CLASSES).unwrap();
    println!("Eden with 3 classes prepared: {:.0} ms", ms(t0));
    let who = bodies(&t, 64);
    let things = things(&t);
    let header = t.doors.header.clone();
    let (mut standard, mut before, mut after) = (Vec::new(), Vec::new(), Vec::new());
    let n = 6;
    let step = things.len() / n;
    for k in 0..n {
        let node = things[k * step];
        let p = change(&t, node, k);
        let known = Known::of(&t);
        // An edit with only standard bodies (or none): the standard class kept.
        let s = Instant::now();
        let _ = guard_kept(&t.tree, &header, &p, &known).expect("the standard guard");
        standard.push(ms(s));
        // Before #6285: the standard class kept, each other class present built whole on both sides.
        let s = Instant::now();
        let _ = guard_kept(&t.tree, &header, &p, &known).expect("the standard guard");
        let whole: Vec<_> = CLASSES
            .iter()
            .map(|&size| guard_for(&t.tree, &header, Some(t.ground), &p, size).unwrap())
            .collect();
        before.push(ms(s));
        // Now: every class kept.
        let s = Instant::now();
        let (_, kept, r) = guard_kept_classes(&t.tree, &header, &p, &known, CLASSES).unwrap();
        after.push(ms(s));
        drop(known);
        for (size, w) in CLASSES.iter().zip(&whole) {
            assert_eq!(
                kept[size].judge(&who),
                w.judge(&who),
                "A3 on Eden: {size:?}"
            );
        }
        t.install(r, &p)
            .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
        println!(
            "  edit {k}: standard alone {:.0} ms; 3 classes before {:.0} ms, now {:.0} ms",
            standard[k], before[k], after[k]
        );
    }
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    println!(
        "A1 Eden, {n} edits, mean: standard alone {:.0} ms; medium, large and giant present: before {:.0} ms, now {:.0} ms ({:.2}x the standard alone)",
        mean(&standard),
        mean(&before),
        mean(&after),
        mean(&after) / mean(&standard)
    );
}

/// #7584: a part checked with its bodies' classes as they were (all standard here, so no other class's guard is made),
/// then judged at its commit with one body of the large class since: that body is given back as unchecked, never judged
/// on the standard guard, so the commit refuses it `edit.class-unchecked` as an edit's commit does. A body still of its
/// checked class is judged as before.
#[test]
fn a_body_that_changed_class_since_the_check_is_never_judged_on_another_classes_guard() {
    let (t, names) = common::town(b"souls/edit-classes-test/1");
    let who = bodies(&t, 8);
    let p = set_box(&t, names["ring"], 500, 500);
    let header = t.doors.header.clone();
    let known = Known::of(&t);
    let at_check = BTreeMap::new();
    let (standard, by_class, checked) =
        check_on_classes(&t.tree, &header, &p, &who, &known, &at_check).expect("checked");
    assert!(
        by_class.is_empty(),
        "SETUP: every body standard at the check"
    );
    assert_eq!(
        judge_by_class(&standard, &by_class, &at_check, &who),
        Ok(checked),
        "unchanged: judged as at the check"
    );
    let changed = who[3].body;
    let at_commit = BTreeMap::from([(changed, Size::Large)]);
    assert_eq!(
        judge_by_class(&standard, &by_class, &at_commit, &who),
        Err(Unchecked {
            body: changed,
            size: Size::Large
        }),
        "a body that took the large class since is not judged on the standard guard"
    );
    assert_eq!(CLASS_UNCHECKED, "edit.class-unchecked");
}
