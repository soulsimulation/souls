//! Where each body is at each of its rows in a world's log, and the steps between them no body could take: the check the
//! served tests of moved things share (`moved_places`, `edit_served`; #8385, #8726).
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::path::Path;

use replica::effects::{Body, Change, Part, TransferRec};
use replica::encode::Value;
use replica::ids::Id;
use replica::pose::{Pose, Vec3};
use replica::tree::Tree;
use worldd::answers;

/// The longest step one body may take between two of its rows, µm (#8726): a seat's own offset inside its thing, a
/// step onto it and a step off it are all under it (the card table's places are 0.62 m from its middle, their stand
/// points 0.81 m; the longest such step measured was 0.62 m). A body's rows are written only when its pose changes,
/// so two rows in a row may be many ticks apart while it stood still: no rate is asked, the distance alone is judged.
pub const STEP: i64 = 1_000_000;

/// Every part of the world's log in `dir`, in order.
pub fn parts(dir: &Path) -> Vec<Part> {
    sim::log::recover(&std::fs::read(dir.join("log")).unwrap())
        .unwrap()
        .records
        .iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| Part::read(r).unwrap())
        .collect()
}

/// Point `at` of `node`'s frame in the world's frame, µm, by the seeded tree (floors, rooms and the things nobody
/// moves keep their places); none for a node the seeded tree does not hold.
pub fn in_world(tree: &Tree, mut node: Id, mut at: Vec3) -> Option<Vec3> {
    for _ in 0..64 {
        let n = tree.node(tree.handle(node)?)?;
        let (Some(p), Some(parent)) = (n.place(), n.parent()) else {
            return Some(at);
        };
        at = p.position.plus(p.orientation.rotate(at).ok()?).ok()?;
        node = parent;
    }
    None
}

/// One row of a body: its tick and where it is in the world's frame, µm; `seat` when it is in a thing's place.
pub struct Row {
    pub tick: u64,
    pub at: Vec3,
    pub seat: Option<Id>,
}

/// Every row the log holds of `body`, in order, each in the world's frame: on a floor, its own point; in a place of
/// one of `things`, that thing's point at that row (the log's moves of it up to then; while another body holds it,
/// where that body is). So a body in a thing that is moved with it goes where the thing goes, and one sat in a thing
/// before it was moved is where the thing was. A row in any other frame fails the test.
///
/// A body in a place writes no row of its own while its thing is moved, so a row is added wherever its thing then is:
/// a body carried off in its thing and then put back where the thing had stood is a step as long as the carry.
pub fn rows(dir: &Path, tree: &Tree, things: &[Id], body: Id) -> Vec<Row> {
    let mut out: Vec<Row> = Vec::new();
    let mut placed: BTreeMap<Id, (Id, Vec3)> = BTreeMap::new();
    let mut walkers: BTreeMap<Id, Vec3> = BTreeMap::new();
    for p in parts(dir) {
        for e in &p.effects {
            let mut put = |node: Id, pose: &Pose| {
                if things.contains(&node) {
                    placed.insert(node, (pose.frame.node, pose.position));
                }
            };
            match &e.body {
                Body::Changes(cs) => {
                    for c in cs {
                        if let Change::Create { node, pose, .. }
                        | Change::Reparent { node, pose, .. } = &c.change
                        {
                            put(*node, pose);
                        }
                    }
                }
                Body::Transfer(TransferRec::Leave { node, pose, .. }) => put(*node, pose),
                _ => {}
            }
        }
        let Some(Value::Uint(tick)) = p.rest.get(&answers::TICK) else {
            continue;
        };
        let place = |walkers: &BTreeMap<Id, Vec3>, (parent, own): &(Id, Vec3)| {
            let held = walkers.get(parent).copied();
            held.or_else(|| in_world(tree, *parent, *own))
                .unwrap_or_else(|| panic!("tick {tick}: a thing on a node not known"))
        };
        if let Some(Row {
            at,
            seat: Some(thing),
            ..
        }) = out.last()
        {
            let (was, thing) = (*at, *thing);
            let at = place(&walkers, &placed[&thing]);
            if at != was {
                walkers.insert(body, at);
                out.push(Row {
                    tick: *tick,
                    at,
                    seat: Some(thing),
                });
            }
        }
        let Some(Value::Array(list)) = p.rest.get(&answers::BODIES) else {
            continue;
        };
        for v in list {
            let (id, pose, _): (Id, Pose, _) =
                worldd::bodies::read_row(v).expect("a body's row reads");
            let (at, seat) = match placed.get(&pose.frame.node) {
                Some(on) => (place(&walkers, on), Some(pose.frame.node)),
                None => (
                    in_world(tree, pose.frame.node, pose.position).unwrap_or_else(|| {
                        panic!("tick {tick}: a row in a frame the test does not know")
                    }),
                    None,
                ),
            };
            walkers.insert(id, at);
            if id == body {
                out.push(Row {
                    tick: *tick,
                    at,
                    seat,
                });
            }
        }
    }
    out
}

pub fn flat(a: Vec3, b: Vec3) -> i64 {
    let (x, z) = (i128::from(a.x - b.x), i128::from(a.z - b.z));
    (x * x + z * z).isqrt() as i64
}

/// The jumps in `rows`: each pair of rows one after the other more than [`STEP`] apart, in words; and the longest
/// step between two rows in a row, µm.
pub fn jumps(rows: &[Row]) -> (Vec<String>, i64) {
    jumps_over(rows, STEP)
}

/// [`jumps`] with its own bound: for a thing so wide that its places are taken from farther than [`STEP`] from its
/// middle, where a body in one of them is put.
#[allow(dead_code)]
pub fn jumps_over(rows: &[Row], step: i64) -> (Vec<String>, i64) {
    let (mut out, mut longest) = (Vec::new(), 0);
    let m = |v: Vec3| format!("({:.2}, {:.2})", v.x as f64 / 1e6, v.z as f64 / 1e6);
    for w in rows.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let d = flat(a.at, b.at);
        longest = longest.max(d);
        if d > step {
            out.push(format!(
                "tick {} to {}: {:.2} m at once, from {} to {}{}",
                a.tick,
                b.tick,
                d as f64 / 1e6,
                m(a.at),
                m(b.at),
                match (a.seat, b.seat) {
                    (None, Some(_)) => " (handed into a place)",
                    (Some(_), None) => " (handed out of a place)",
                    _ => "",
                }
            ));
        }
    }
    (out, longest)
}
