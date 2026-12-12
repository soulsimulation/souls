//! A solid through another thing's solid (#8001): a change that newly stands a box of one thing inside a box of another
//! is refused [`OVERLAPS`], naming both, before it commits. It runs off the clock thread, on the frozen copy, for a
//! creator's edit (`crate::edit::plan`) and for a thing a Soul sets down (`crate::setdown::judge`). No kind is named.
//!
//! - **What is new.** The boxes (N1's `solids`, as `replica::kinds::solid::now` reads them; never the box the ground
//!   puts under a thing's seats or top) of each node the change places, moves or reshapes (`crate::ground::changed`),
//!   with its subtree, read in the open ground's frame after the change, that the node did not have before it. A box
//!   that stood where it stands before the change is not judged again.
//! - **Through, not touching.** Two boxes overlap when their height spans and their plans both overlap by more than
//!   [`TOUCH`]: a thing resting on a top, or set against a wall, touches it.
//! - **Set aside, by the tree's own facts** (each is published: a node's parent and slot, and its links):
//!   - a thing's own ancestors and descendants through slots: a thing in a container's slot is not judged against the
//!     container, nor the container against what its slots hold, at any depth of slots. A thing that only rests on
//!     another (its child outside any slot, a thing set down on a table) is judged against it: on its top it touches,
//!     in it it is refused;
//!   - parts joined in one assembly: two things in slots of the same parent (an assembly's places) linked to each
//!     other (their joint), which meet at their join points;
//!   - what the change moves together: two nodes of one moved subtree are judged against each other only when the
//!     change places or moves one of them below the subtree's top (a board placed in a frame placed with it), not
//!     when it moves the whole subtree as it stands (a table moved with what rests on it).
//! - **A set-down** is judged by the same rule: it is refused only where the thing would rest inside another's box.
//!
//! Not here: a body (the safety rule's bury), the ground itself, or overlaps that stood before the change.

use crate::ground::scene::{F_SOLIDS, xform_to};
use replica::effects::{Body, Change, Header, Part, TransferRec};
use replica::ids::Id;
use replica::kinds::solid::{self, Solid};
use replica::tree::{Handle, Tree};
use replica::world_model::show;
use std::collections::{BTreeMap, BTreeSet};

/// The refusal of a change that stands a thing's solid through another thing's solid.
pub const OVERLAPS: &str = "edit.overlaps-thing";

/// How far two boxes may meet and still only touch, µm (10 mm): a thing on a top, a shelf against a wall.
pub const TOUCH: i64 = 10_000;

/// A thing the change would stand through another: the thing it places or moves, and the thing it would go through,
/// with where their boxes meet (the middle of the overlap, the open ground's frame, µm: x, y, z).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Overlap {
    pub thing: Id,
    pub other: Id,
    pub at: [i64; 3],
}

impl Overlap {
    /// The refusal's text: both things, where, and a fix.
    pub fn text(&self) -> String {
        let m = |v: i64| format!("{:.2}", v as f64 / 1e6);
        format!(
            "{} would stand through {} at ({}, {}, {}) m; fix: move it clear of {}, or put it in one of {}'s slots",
            show(self.thing),
            show(self.other),
            m(self.at[0]),
            m(self.at[1]),
            m(self.at[2]),
            show(self.other),
            show(self.other),
        )
    }
}

/// The first thing the change `part` on `before` would stand through another (see the module's notes), with
/// `ground` the zone's open ground, the frame boxes are compared in. None: it stands through nothing. Refused with
/// why when the part does not apply to the copy.
pub fn overlaps(
    before: &Tree,
    header: &Header,
    ground: Id,
    part: &Part,
) -> Result<Option<Overlap>, String> {
    let changed = crate::ground::changed(before, part);
    if changed.is_empty() {
        return Ok(None);
    }
    let mut after = before.frozen();
    after
        .apply(header, part)
        .map_err(|e| format!("{}: {}", e.name, e.detail))?;
    let (Some(gb), Some(ga)) = (before.handle(ground), after.handle(ground)) else {
        return Ok(None);
    };
    // The new boxes, each with its node, and each node of a moved subtree with the subtree's root: a changed node
    // under another changed node is of that one's subtree.
    let roots: BTreeSet<Id> = changed.iter().copied().collect();
    let mut moved: BTreeMap<Id, Id> = BTreeMap::new();
    let mut new: Vec<(Id, Solid)> = Vec::new();
    for &id in &roots {
        let Some(h) = after.handle(id) else { continue };
        let mut up = after.node(h).and_then(|n| n.parent());
        let mut inner = false;
        while let Some(p) = up {
            if roots.contains(&p) {
                inner = true;
                break;
            }
            up = after
                .handle(p)
                .and_then(|h| after.node(h))
                .and_then(|n| n.parent());
        }
        if inner {
            continue;
        }
        let mut stack = vec![h];
        while let Some(at) = stack.pop() {
            stack.extend(after.children(at).unwrap_or(&[]).iter().copied());
            let Some(n) = after.node(at) else { continue };
            moved.insert(n.id(), id);
            let was = before
                .handle(n.id())
                .map(|b| boxes(before, b, gb))
                .unwrap_or_default();
            new.extend(
                boxes(&after, at, ga)
                    .into_iter()
                    .filter(|s| !was.contains(s))
                    .map(|s| (n.id(), s)),
            );
        }
    }
    if new.is_empty() {
        return Ok(None);
    }
    // The nodes the change places or moves itself, each in its own frame.
    let mut posed = BTreeSet::new();
    for e in &part.effects {
        match &e.body {
            Body::Changes(cs) => posed.extend(cs.iter().filter_map(|c| match &c.change {
                Change::Create { node, .. } | Change::Reparent { node, .. } => Some(*node),
                _ => None,
            })),
            Body::Transfer(TransferRec::Leave { node, .. }) => {
                posed.insert(*node);
            }
            _ => {}
        }
    }
    let mut bb = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    for p in new.iter().flat_map(|(_, s)| s.ring) {
        bb = [
            bb[0].min(p[0]),
            bb[1].min(p[1]),
            bb[2].max(p[0]),
            bb[3].max(p[1]),
        ];
    }
    // Every other thing's boxes near them, in the tree's order.
    let mut stack = vec![after.root()];
    let mut found: Option<Overlap> = None;
    while let Some(at) = stack.pop() {
        stack.extend(after.children(at).unwrap_or(&[]).iter().rev().copied());
        let Some(n) = after.node(at) else { continue };
        let other = n.id();
        if !n.fields().contains_key(&F_SOLIDS) {
            continue;
        }
        for o in boxes(&after, at, ga) {
            let [x0, z0, x1, z1] = plan_bounds(&o.ring);
            if x1 < bb[0] || x0 > bb[2] || z1 < bb[1] || z0 > bb[3] {
                continue;
            }
            for (thing, s) in new.iter().filter(|(t, _)| *t != other) {
                // Within one moved subtree only a pair whose places relative to each other the change sets.
                if let Some(r) = moved.get(thing)
                    && moved.get(&other) == Some(r)
                    && ![*thing, other].iter().any(|n| n != r && posed.contains(n))
                {
                    continue;
                }
                if let Some(at) = through(s, &o)
                    && !set_aside(&after, *thing, other)
                {
                    let hit = Overlap {
                        thing: *thing,
                        other,
                        at,
                    };
                    // The least pair by ids, whatever the tree's order: one refusal for one change.
                    if found.is_none_or(|f| (hit.thing, hit.other) < (f.thing, f.other)) {
                        found = Some(hit);
                    }
                }
            }
        }
    }
    Ok(found)
}

/// Node `h`'s own boxes in the frame of its ancestor `frame` (none when it has none or cannot be read there).
fn boxes(tree: &Tree, h: Handle, frame: Handle) -> Vec<Solid> {
    let Some(n) = tree.node(h) else {
        return Vec::new();
    };
    if !n.fields().contains_key(&F_SOLIDS) {
        return Vec::new();
    }
    let Ok(x) = xform_to(tree, h, frame) else {
        return Vec::new();
    };
    solid::now(n.fields(), x.pos, x.rot).unwrap_or_default()
}

fn plan_bounds(ring: &[[i64; 2]; 4]) -> [i64; 4] {
    let mut b = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    for p in ring {
        b = [
            b[0].min(p[0]),
            b[1].min(p[1]),
            b[2].max(p[0]),
            b[3].max(p[1]),
        ];
    }
    b
}

/// Where boxes `a` and `b` overlap by more than [`TOUCH`] in height and in plan (the separating axes of their two
/// rings), the middle of the overlap's bounds; None when they only touch or are apart.
fn through(a: &Solid, b: &Solid) -> Option<[i64; 3]> {
    let (y0, y1) = (a.y0.max(b.y0), a.y1.min(b.y1));
    if y1 - y0 <= TOUCH {
        return None;
    }
    for ring in [&a.ring, &b.ring] {
        for i in 0..4 {
            let (p, q) = (ring[i], ring[(i + 1) % 4]);
            // The edge's normal, unscaled: depths along it are in µm times its length.
            let n = [(q[1] - p[1]) as i128, (p[0] - q[0]) as i128];
            let len2 = n[0] * n[0] + n[1] * n[1];
            if len2 == 0 {
                continue;
            }
            let span = |r: &[[i64; 2]; 4]| {
                r.iter()
                    .map(|v| n[0] * v[0] as i128 + n[1] * v[1] as i128)
                    .fold((i128::MAX, i128::MIN), |(lo, hi), d| (lo.min(d), hi.max(d)))
            };
            let ((alo, ahi), (blo, bhi)) = (span(&a.ring), span(&b.ring));
            let depth = ahi.min(bhi) - alo.max(blo);
            // depth / |n| ≤ TOUCH, in whole numbers.
            if depth <= 0 || depth * depth <= (TOUCH as i128) * (TOUCH as i128) * len2 {
                return None;
            }
        }
    }
    let (ab, bb) = (plan_bounds(&a.ring), plan_bounds(&b.ring));
    let (x0, z0, x1, z1) = (
        ab[0].max(bb[0]),
        ab[1].max(bb[1]),
        ab[2].min(bb[2]),
        ab[3].min(bb[3]),
    );
    Some([(x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2])
}

/// The nodes above `id` through slots: its parent while it is in one of its parent's slots, and so on up.
fn slot_ancestors(tree: &Tree, id: Id) -> Vec<Id> {
    let mut out = Vec::new();
    let mut at = id;
    while let Some(n) = tree.handle(at).and_then(|h| tree.node(h))
        && n.slot().is_some()
        && let Some(p) = n.parent()
    {
        out.push(p);
        at = p;
    }
    out
}

/// Whether `thing` is not judged against `other` (see the module's notes): one holds the other through slots, or they
/// are parts in slots of one parent joined to each other.
fn set_aside(tree: &Tree, thing: Id, other: Id) -> bool {
    if slot_ancestors(tree, thing).contains(&other) || slot_ancestors(tree, other).contains(&thing)
    {
        return true;
    }
    let node = |id| tree.handle(id).and_then(|h| tree.node(h));
    let (Some(a), Some(b)) = (node(thing), node(other)) else {
        return false;
    };
    a.slot().is_some()
        && b.slot().is_some()
        && a.parent().is_some()
        && a.parent() == b.parent()
        && [(thing, other), (other, thing)]
            .iter()
            .any(|&(x, y)| tree.links_at(x).iter().any(|e| e.other == y))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::{commit, plan};
    use crate::ground::scene::F_SLOTS;
    use replica::apply::Replica;
    use replica::edit::{Checked, Edit, Op, Ref, Refused, Spot};
    use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Rest};
    use replica::encode::{Name, Value, encode};
    use replica::ids::Minter;
    use replica::ids::Scope;
    use replica::pose::{Frame, Pose, Quat, Support, Vec3};
    use replica::world_model::{Audience, End};

    const M: i64 = 1_000_000;

    fn cube(x0: i64, z0: i64, x1: i64, z1: i64, y0: i64, y1: i64) -> Solid {
        Solid {
            ring: [[x0, z0], [x1, z0], [x1, z1], [x0, z1]],
            y0,
            y1,
        }
    }

    #[test]
    fn boxes_that_only_touch_are_not_through() {
        let table = cube(0, 0, M, M, 0, 750_000);
        // On its top, and against its side.
        assert_eq!(through(&cube(0, 0, M / 2, M / 2, 750_000, M), &table), None);
        assert_eq!(through(&cube(M, 0, 2 * M, M, 0, M), &table), None);
        // Sunk 5 mm (touching), and 50 mm (through).
        assert_eq!(through(&cube(0, 0, M / 2, M / 2, 745_000, M), &table), None);
        assert!(through(&cube(0, 0, M / 2, M / 2, 700_000, M), &table).is_some());
        // A post standing through it, turned by an eighth of a turn.
        let d = 70_000;
        let post = Solid {
            ring: [
                [M / 2, M / 2 - d],
                [M / 2 + d, M / 2],
                [M / 2, M / 2 + d],
                [M / 2 - d, M / 2],
            ],
            y0: 0,
            y1: 2 * M,
        };
        assert_eq!(through(&post, &table).map(|p| p[1]), Some(375_000));
        // A post beside the table's corner, its turned ring clear of the table though their bounds meet.
        let off = M + d / 2;
        let beside = Solid {
            ring: [
                [off, off - d],
                [off + d, off],
                [off, off + d],
                [off - d, off],
            ],
            y0: 0,
            y1: 2 * M,
        };
        assert_eq!(through(&beside, &table), None);
    }

    /// N1's rows of whole mm (`[cx, cz, hx, hz, yaw mdeg, y0, y1]` for a box, `[n, x, y, z]` for a slot).
    fn rows(rs: &[&[i64]]) -> Value {
        Value::Array(
            rs.iter()
                .map(|r| {
                    Value::Array(
                        r.iter()
                            .map(|n| match u64::try_from(*n) {
                                Ok(u) => Value::Uint(u),
                                Err(_) => Value::Nint(n.unsigned_abs() - 1),
                            })
                            .collect(),
                    )
                })
                .collect(),
        )
    }

    fn fields(solids: &[&[i64]], slots: &[&[i64]]) -> BTreeMap<u64, Value> {
        let mut f = BTreeMap::from([(F_SOLIDS, rows(solids))]);
        if !slots.is_empty() {
            f.insert(F_SLOTS, rows(slots));
        }
        f
    }

    /// The test world with a table on its open ground, 1 m square and 750 mm high, at (-30, -30) m, and a crate 2 m
    /// east of it, 800 mm square and high with one slot 100 mm up its middle: the copy, its ground, the table, the
    /// crate and a kind the ground admits.
    fn world() -> (Replica, Id, Id, Id, Name) {
        let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let ring = im
            .tree
            .node(im.tree.handle(im.nodes["ring"]).unwrap())
            .unwrap();
        let (kind, ground) = (ring.kind().clone(), ring.parent().unwrap());
        let made = |n| Id::new(Scope([0xc8; 16]), n).unwrap();
        let (table, crate_) = (made(1), made(2));
        let create = |node, x: i64, f| ChangeRec {
            change: Change::Create {
                node,
                kind: kind.clone(),
                pose: Pose {
                    frame: Frame {
                        node: ground,
                        slot: None,
                    },
                    position: Vec3::new(x, 0, -30 * M),
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: ground,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: f,
            },
            rest: Rest::new(),
        };
        let effect = Effect {
            envelope: Envelope {
                sequence: im.tree.to_state().next,
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: ground,
            },
            body: Body::Changes(vec![
                create(table, -30 * M, fields(&[&[0, 0, 500, 500, 0, 0, 750]], &[])),
                create(
                    crate_,
                    -28 * M,
                    fields(&[&[0, 0, 400, 400, 0, 0, 800]], &[&[1, 0, 100, 0]]),
                ),
            ]),
            events: None,
            rest: Rest::new(),
        };
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (2, Value::Array(vec![effect.to_value()])),
        ])))
        .unwrap();
        let mut r = Replica::restored(header, im.tree, 0);
        r.apply(&replica::effects::Part::read(&bytes).unwrap())
            .expect("the table and the crate");
        (r, ground, table, crate_, kind)
    }

    fn place(
        name: u64,
        kind: &Name,
        parent: Ref,
        slot: Option<u64>,
        at: [i64; 3],
        f: BTreeMap<u64, Value>,
    ) -> Op {
        Op::Place {
            name,
            kind: kind.clone(),
            parent,
            at: Spot {
                slot,
                position: Vec3::new(at[0] * 1000, at[1] * 1000, at[2] * 1000),
                orientation: Quat::IDENTITY,
                support: if slot.is_some() {
                    Support::Slot
                } else {
                    Support::None
                },
            },
            audience: Audience::Everyone,
            fields: f,
        }
    }

    /// The edit of `ops` by the world's creator, planned on `copy` and committed there as a creator's edit is
    /// (`crate::edit::plan`, `crate::edit::commit`), with no Soul in the world.
    fn planned(copy: &mut Replica, ground: Id, ops: Vec<Op>) -> Result<(), Refused> {
        let checked = Checked {
            edit: Edit {
                claim: None,
                intent: Id::new(Scope([0xec; 16]), 1).unwrap(),
                actor: Actor::Creator(Id::new(Scope([0xed; 16]), 1).unwrap()),
                planned: 0,
                ops,
            },
            reads: Vec::new(),
            parents: Vec::new(),
            geometry: BTreeMap::new(),
        };
        let p = plan(checked, copy, Some(ground))?;
        // Each commit mints in a scope of its own.
        static SCOPE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0x80);
        let scope = SCOPE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        commit(copy, &mut Minter::new(Scope([scope; 16])), &p, &[], 0).map(|_| ())
    }

    /// #8001's edits: a notice placed through the table is refused `edit.overlaps-thing`, naming both, and placed
    /// beside it is not; a thing in the crate's slot is not, though it stands inside the crate's box.
    #[test]
    fn a_notice_through_a_table_is_refused_and_a_thing_in_a_slot_is_not() {
        let (mut copy, ground, table, crate_, kind) = world();
        let notice = || fields(&[&[0, 0, 300, 25, 0, 0, 1800]], &[]);
        let through = planned(
            &mut copy,
            ground,
            vec![place(
                1,
                &kind,
                Ref::Node(ground),
                None,
                [-30_000, 0, -30_000],
                notice(),
            )],
        )
        .expect_err("a notice through the table");
        assert_eq!(through.name, OVERLAPS, "{}", through.detail);
        assert!(through.detail.contains(&show(table)), "{}", through.detail);
        planned(
            &mut copy,
            ground,
            vec![place(
                1,
                &kind,
                Ref::Node(ground),
                None,
                [-30_000, 0, -32_000],
                notice(),
            )],
        )
        .unwrap_or_else(|r| panic!("beside the table: {}: {}", r.name, r.detail));
        let small = fields(&[&[0, 0, 100, 100, 0, 0, 300]], &[]);
        planned(
            &mut copy,
            ground,
            vec![place(
                1,
                &kind,
                Ref::Node(crate_),
                Some(1),
                [0, 0, 0],
                small.clone(),
            )],
        )
        .unwrap_or_else(|r| panic!("in the crate's slot: {}: {}", r.name, r.detail));
        // The same box stood on the ground where the crate's slot is: through the crate.
        let r = planned(
            &mut copy,
            ground,
            vec![place(
                1,
                &kind,
                Ref::Node(ground),
                None,
                [-28_000, 100, -30_000],
                small,
            )],
        )
        .expect_err("through the crate, in no slot");
        assert_eq!(r.name, OVERLAPS, "{}", r.detail);
    }

    /// #8001's assembly, which is no rack: a frame with two places, and two boards placed in them meeting through
    /// each other's ends at the middle, joined by a creator's joint, are placed; the same boards with no joint between
    /// them are refused, naming both.
    #[test]
    fn joined_parts_of_one_assembly_are_set_aside() {
        let (mut copy, ground, _, _, kind) = world();
        let frame = fields(&[], &[&[1, -500, 0, 0], &[2, 500, 0, 0]]);
        let board = || fields(&[&[0, 0, 600, 50, 0, 0, 40]], &[]);
        let ops = |joined: bool| {
            let mut ops = vec![
                place(
                    1,
                    &kind,
                    Ref::Node(ground),
                    None,
                    [-34_000, 0, -30_000],
                    frame.clone(),
                ),
                place(2, &kind, Ref::New(1), Some(1), [0, 0, 0], board()),
                place(3, &kind, Ref::New(1), Some(2), [0, 0, 0], board()),
            ];
            if joined {
                ops.push(Op::Link {
                    name: 4,
                    ty: Name::new("test:joint").unwrap(),
                    ends: [Ref::New(2), Ref::New(3)],
                    owner: End::First,
                    field: 0,
                    row: Vec::new(),
                    door: None,
                    bare: true,
                });
            }
            ops
        };
        planned(&mut copy, ground, ops(true))
            .unwrap_or_else(|r| panic!("joined boards: {}: {}", r.name, r.detail));
        let r = planned(&mut copy, ground, ops(false))
            .expect_err("boards through each other, not joined");
        assert_eq!(r.name, OVERLAPS, "{}", r.detail);
    }
}
