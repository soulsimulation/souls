//! Putting a thing down where there is no slot (Engine v2 E4, #2772): a Soul sets what it holds, or what it makes,
//! on the ground or on any surface, at a described spot, facing a described way. No code here names a kind.
//!
//! - **One effect, set down.** The hand's slot hands the thing to an at-rest owner of its motion: T4's rest track
//!   (`Owner::Track(Track::Rest)`, `v2/docs/pose.md` rule 8; [`SetDown::hand_off`]), with the pose kept and the
//!   velocity zero, the same owner a thrown thing lands to (N14). The change of parent is T1's leave and arrive under
//!   one transfer id ([`crate::slots::hands::transfer`]'s shape, with the pose chosen here), so at every position of
//!   the log the thing has exactly one parent. Its new parent is the room or the open ground it stands in, or the
//!   thing it rests on where that thing admits things (a window's sill rests it in the window's room). Its support is
//!   the surface it rests on. "Make at a spot" is the same choice, written as the thing's create there (F4's make);
//!   picking up again is B4's take.
//! - **The words** are Soul Actions' one list (`replica::kinds::place::Word`, `packages/form-rules/placements.json`).
//!   `next_to`, `in_front_of`, `behind`, `against`, `in` and `middle` are E2's described spots (`replica::select`:
//!   by, front, behind, by, middle), resolved on the tree as the client resolves them; `here` is where the body
//!   stands; `on` is the anchor's top (the highest of its boxes the thing fits wholly on, or a window's sill), at a
//!   place where the thing rests in none of the anchor's other boxes (`rests_in`, #8503); `facing` turns the thing
//!   where it rests. E2's refusals stand (`spot.no-front` for in front of or behind a thing with none).
//! - **The engine's choice, recorded.** From the spot the words give, the nearest place that fits is taken
//!   ([`Chosen`]: its ring and place, as N9's tables number them): on the ground, rings [`PITCH`] apart out to
//!   [`RINGS`], a place whose middle a body could stand on (N3's ground, never in a doorway or on a stair:
//!   `crate::spots::Ground`), whose footprint overlaps no other thing's and no standing body; on a surface, the
//!   footprint inside the top, turned square to it by the quarter nearest the facing asked, clear of what already
//!   rests there. None: `setdown.no-room`.
//! - **Facing** is toward a node, as it was, or to the wall (its back to the anchor it is set against); a thing whose
//!   kind says it has no front is refused `setdown.no-front` for the first and the last.
//! - **Two outlines** (`replica::kinds::place::Outlines`): what the thing may not overlap (its footprint) and what
//!   walkers go round (its box). A thing made here is given its walk outline as its boxes (N1's solids field), so the
//!   ground is cut round it; a flat thing (a chalk mark, a rug) has none, so setting it down rebuilds no ground. A
//!   thing that already has boxes (an imported crate) keeps them. Which ground a commit touches, and its rebuild on
//!   the tick it commits, are G3's (`crate::ground::touched`, `crate::walk::town::Town::rebuild` and `install`).
//! - **Safe, by G2's one function.** [`judge`] hands the would-be part to the safety rule (`crate::edit::safety`)
//!   with the bodies as they stand: a set-down that would bury a body or leave it no way out is refused by the rule's
//!   name (`edit.would-bury`, `edit.would-cut-off`), naming the Soul, before it commits; it is judged again on the
//!   commit tick against the bodies as they are then.
//! - **Through another thing** (#8001): a thing that would rest inside another thing's box is refused
//!   `edit.overlaps-thing`, naming both, by the rule creator edits use (`crate::edit::safety::overlaps`); on a top it
//!   touches the top and is set down.
//!
//! - **Within reach** (#8798): a resident's set-down gives how far its body reaches ([`Ask::reach`], the form's own
//!   allowance, which the caller reads from the form's rule). It is measured on the plan (x and z) from where the body
//!   is to the nearest point of the thing's own outline at the place chosen ([`gap`]). Past it: `out-of-reach`, the
//!   thing stays in the hand, and the answer names a point to walk to from which the same words choose the same place
//!   ([`walk_to`]). `here` takes only places within it, else `setdown.no-room`; `on` takes the place on the top nearest
//!   its middle of those within it, when there is one. A set-down with no reach given is never refused for it.
//!
//! Not here: digging, hanging on walls, throwing (N14), how long a loose thing lasts (F10), the world-side routing of
//! a Soul's act to this effect (C2), walking to the spot (the act's walk, N9).

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet};

use replica::edit::Unsafe;
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Refusal, Rest,
    TransferRec,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{Id, Minter};
use replica::kinds::place::{Facing, Outlines, Word};
use replica::kinds::sizes::Size;
use replica::kinds::solid;
use replica::pose::{Frame, HandOff, Owner, Pose, Quat, Support, Track, Vec3};
use replica::select::{self, Anchor, Spot};
use replica::time::Micros;
use replica::tree::{Handle, Rules, Tree};
use replica::world_model::{Audience, show};

use crate::activity::carry::{Quad, yaw_toward};
use crate::edit::safety::{self, Who};
use crate::ground::cut_round;
use crate::ground::scene::{F_OUTLINE, F_SOLIDS, Terrain, Xform, xform_to};
use crate::slots::hands::Entry;
use crate::spots::Ground;

type R<T> = Result<T, Refusal>;

fn refuse<T>(name: &'static str, detail: impl Into<String>) -> R<T> {
    Err(Refusal {
        name,
        detail: detail.into(),
    })
}

fn err(e: impl std::fmt::Debug) -> Refusal {
    Refusal {
        name: "setdown.frame",
        detail: format!("{e:?}"),
    }
}

/// Between rings on the ground, and between neighbouring places on a ring, µm.
pub const PITCH: i64 = 100_000;
/// Rings round the spot on the ground (3 m).
pub const RINGS: i64 = 30;
/// Between places on a surface, µm.
pub const SURFACE_PITCH: i64 = 50_000;
/// A window's sill, read as a strip this deep across its width (the wall and its ledge), mm: N1's facts give its width and height, not its
/// depth.
pub const SILL_DEPTH: i64 = 400;
/// The least height a thing is counted as having when it meets what stands beside it, mm (a chalk mark meets a rug).
pub const LOW: i64 = 50;
/// N1's fields a window carries (`v2/tools/import-eden`): its width and its sill's height, mm.
pub const F_WIDTH: u64 = 8;
pub const F_SILL: u64 = 10;

/// What is set down: a thing the body holds, or a thing made at the spot (F4's make, with no slot).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum What {
    Held(Id),
    Make(Name),
}

/// A set-down as asked: by whom, what, the words, and the bodies standing (each a Soul's body, where it stands, µm in
/// the root's frame, and its size class), which no place is chosen under: each kept clear by its own class's radius,
/// as its class's ground is cut round the thing (#6320).
#[derive(Clone, Debug)]
pub struct Ask<'a> {
    pub soul: Id,
    pub body: Id,
    pub what: What,
    pub word: Word,
    pub anchor: Option<Id>,
    pub facing: Facing,
    pub bodies: &'a [(Vec3, Size)],
    /// How far the body reaches, for a set-down a resident asks (#8798); `None` for one that is not judged by reach.
    pub reach: Option<Reach>,
}

/// How far a resident's body reaches to put a thing down (#8798): where the body is, µm in the root's frame (where it
/// stands, or its place when it sits or lies), and how far from there the thing's outline may be on the plan, µm. The
/// allowance is the caller's: the one a form's own put has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reach {
    pub from: Vec3,
    pub um: i64,
    /// The body's size class, so a point it is sent to is clear of the other bodies.
    pub size: Size,
}

/// The engine's choice: the thing, its new parent, its pose there, what it rests on, and the place taken (its ring
/// and its number on the ring, from the spot the words gave).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chosen {
    pub thing: Id,
    pub parent: Id,
    pub pose: Pose,
    pub surface: Id,
    pub ring: u16,
    pub k: u16,
}

/// A set-down worked out: the choice, the entries of its one part, the hand-off to rest (none for a thing made at
/// rest), and whether the thing has a walk outline (so its commit asks for G3's rebuild).
#[derive(Clone, Debug)]
pub struct SetDown {
    pub chosen: Chosen,
    pub entries: Vec<Entry>,
    pub hand_off: Option<HandOff>,
    pub walk: bool,
    /// The thing's outline where it goes, on the plan of its new parent's frame, µm ([`gap`]).
    pub outline: Vec<Quad>,
}

/// What a set-down reads: the tree, the admit rules, the ground for a body's middle (N9's), a kind's outlines (K3's
/// section 7, `None` for a kind that gives none), the zone's header, and the ids to mint from.
pub struct World<'a> {
    pub tree: &'a Tree,
    pub rules: &'a Rules,
    pub ground: &'a mut dyn Ground,
    pub outlines: &'a dyn Fn(&Name) -> Option<Outlines>,
    pub header: &'a Header,
    pub mint: &'a mut Minter,
}

/// An axis-aligned footprint on the root's ground plane, µm, with its height span.
#[derive(Clone, Copy, Debug)]
struct Foot {
    lo: [i64; 2],
    hi: [i64; 2],
    y0: i64,
    y1: i64,
    /// Its bottom above its own node's origin, µm: what stands on a floor starts near 0.
    base: i64,
}

impl Foot {
    fn meets(&self, lo: [i64; 2], hi: [i64; 2]) -> bool {
        self.lo[0] < hi[0] && lo[0] < self.hi[0] && self.lo[1] < hi[1] && lo[1] < self.hi[1]
    }
}

fn um(v: &Value) -> Option<i64> {
    match v {
        Value::Uint(u) => i64::try_from(*u).ok().map(|n| n * 1000),
        Value::Nint(n) => i64::try_from(*n).ok().map(|n| (-1 - n) * 1000),
        _ => None,
    }
}

fn rows(v: &Value) -> &[Value] {
    match v {
        Value::Array(a) => a,
        _ => &[],
    }
}

fn yaw(mdeg: i64) -> R<Quat> {
    Quat::from_yaw_mdeg(mdeg).map_err(err)
}

/// A node's boxes (N1's solids), each as its middle and turn in the node's frame and its half sizes and height span,
/// µm.
fn boxes(tree: &Tree, h: Handle) -> Vec<(Xform, [i64; 2], [i64; 2])> {
    let Some(v) = tree
        .node(h)
        .and_then(|n| n.fields().get(&F_SOLIDS).cloned())
    else {
        return Vec::new();
    };
    rows(&v)
        .iter()
        .filter_map(|r| {
            let n: Vec<i64> = rows(r).iter().filter_map(um).collect();
            let [cx, cz, hx, hz, yaw_um, y0, y1, ..] = n[..] else {
                return None;
            };
            Some((
                Xform {
                    pos: Vec3::new(cx, 0, cz),
                    rot: Quat::from_yaw_mdeg(yaw_um / 1000).ok()?,
                },
                [hx, hz],
                [y0, y1],
            ))
        })
        .collect()
}

/// Where a thing put in `node` at `p` (its own frame, µm) with no slot and no support rests (#7503, a creator's place in
/// a table): raised out of each of the node's boxes (its solids) whose footprint holds the point and whose height span
/// holds its height, to that box's top, again while it stands in another (boxes stacked). None when it stands in none:
/// a box wholly above it (a lintel, a stair over it, a shelf board) is left alone, and the ground, a floor or a place
/// has none. The box under a top ([`crate::ground::scene::under_top`]) counts as one of its boxes (#7503).
pub fn rest_on(tree: &Tree, node: Id, p: Vec3) -> Option<i64> {
    let h = tree.handle(node)?;
    // The box under its top (a table's, a shelf's: its legs or sides spanning up to its top slot), which its own boxes
    // leave out, is one of them, from its own foot: a thing put at the foot of a table stands on its top.
    let under = crate::ground::scene::under_top(tree, h).map(|([x0, z0, x1, z1], y0, y1)| {
        (
            Xform {
                pos: Vec3::new((x0 + x1) / 2, 0, (z0 + z1) / 2),
                rot: Quat::IDENTITY,
            },
            [(x1 - x0) / 2, (z1 - z0) / 2],
            [y0.min(0), y1],
        )
    });
    let over: Vec<[i64; 2]> = boxes(tree, h)
        .into_iter()
        .chain(under)
        .filter(|(bx, half, _)| {
            into(bx, Vec3::new(p.x, 0, p.z))
                .is_ok_and(|q| q.x.abs() <= half[0] && q.z.abs() <= half[1])
        })
        .map(|(_, _, ys)| ys)
        .collect();
    let mut y = p.y;
    for _ in 0..over.len() {
        let Some(top) = over
            .iter()
            .filter(|ys| ys[0] <= y && y < ys[1])
            .map(|ys| ys[1])
            .max()
        else {
            break;
        };
        y = top;
    }
    (y > p.y).then_some(y)
}

/// A ring's bounds on the plan: `[x0, z0, x1, z1]`.
fn ring_bounds(r: &Quad) -> [i64; 4] {
    r.iter()
        .fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |b, v| {
            [
                b[0].min(v[0]),
                b[1].min(v[1]),
                b[2].max(v[0]),
                b[3].max(v[1]),
            ]
        })
}

/// Whether rings `a` and `b` overlap on the plan by more than [`safety::TOUCH`] along every separating axis of the
/// two: the measure the overlap rule calls through, not touching (`crate::edit::safety::overlaps`), in its own whole
/// numbers, so a place the judge would let touch is never passed over here.
fn through_plan(a: &Quad, b: &Quad) -> bool {
    let touch = i128::from(safety::TOUCH);
    for ring in [a, b] {
        for i in 0..4 {
            let (p, q) = (ring[i], ring[(i + 1) % 4]);
            // The edge's normal, unscaled: depths along it are in µm times its length.
            let n = [i128::from(q[1] - p[1]), i128::from(p[0] - q[0])];
            let len2 = n[0] * n[0] + n[1] * n[1];
            if len2 == 0 {
                continue;
            }
            let span = |r: &Quad| {
                r.iter()
                    .map(|v| n[0] * i128::from(v[0]) + n[1] * i128::from(v[1]))
                    .fold((i128::MAX, i128::MIN), |(lo, hi), d| (lo.min(d), hi.max(d)))
            };
            let ((alo, ahi), (blo, bhi)) = (span(a), span(b));
            let depth = ahi.min(bhi) - alo.max(blo);
            if depth <= 0
                || depth
                    .checked_mul(depth)
                    .is_some_and(|d2| d2 <= touch * touch * len2)
            {
                return false;
            }
        }
    }
    true
}

/// Whether a thing `h` tall, its bottom at the level `y` and its footprint `foot` (the root's frame, µm), would rest
/// in one of the boxes `own` of what it is set on, each with its plan bounds (#8503): one that meets its height span
/// and its footprint both by more than [`safety::TOUCH`], as the overlap rule judges a thing through another
/// (`edit.overlaps-thing`). What a thing rests clear of is what lies under its own footprint, as a carried load's
/// set-down reads what bears it (`crate::activity::carry::rest_top`, #8569), never only the one top it was tried on.
/// The top it stands on, a layer no thicker than a touch and a box wholly above it are none of them. A box's bounds
/// are tested before its ring, so a thing of many boxes is read cheaply.
fn rests_in(own: &[(solid::Solid, [i64; 4])], foot: &Quad, y: i64, h: i64) -> bool {
    let fb = ring_bounds(foot);
    own.iter().any(|(s, sb)| {
        (y + h).min(s.y1) - y.max(s.y0) > safety::TOUCH
            && fb[0] < sb[2]
            && sb[0] < fb[2]
            && fb[1] < sb[3]
            && sb[1] < fb[3]
            && through_plan(foot, &s.ring)
    })
}

fn then(a: &Xform, b: &Xform) -> R<Xform> {
    Ok(Xform {
        pos: a.point(b.pos).map_err(err)?,
        rot: a.rot.then(b.rot).map_err(err)?,
    })
}

fn root_of(tree: &Tree, id: Id) -> R<Xform> {
    let h = tree.handle(id).ok_or_else(|| err(show(id)))?;
    xform_to(tree, h, tree.root()).map_err(err)
}

/// The inverse turn, in its one byte form (q and -q are one turn).
fn inv(q: Quat) -> R<Quat> {
    let [w, x, y, z] = q.parts();
    Quat::new(w, -x, -y, -z)
        .or_else(|_| Quat::new(-w, x, y, z))
        .map_err(err)
}

/// A root-frame point in the frame `x` takes to the root.
fn into(x: &Xform, p: Vec3) -> R<Vec3> {
    inv(x.rot)?
        .rotate(p.minus(x.pos).map_err(err)?)
        .map_err(err)
}

/// The footprint of a box of half sizes `half` turned and placed by `x` (to the root), as root x and z bounds.
fn bounds(x: &Xform, half: [i64; 2]) -> R<([i64; 2], [i64; 2])> {
    let (mut lo, mut hi) = ([i64::MAX; 2], [i64::MIN; 2]);
    for (u, v) in [(-1, -1), (1, -1), (1, 1), (-1, 1)] {
        let p = x
            .point(Vec3::new(u * half[0], 0, v * half[1]))
            .map_err(err)?;
        lo = [lo[0].min(p.x), lo[1].min(p.z)];
        hi = [hi[0].max(p.x), hi[1].max(p.z)];
    }
    Ok((lo, hi))
}

/// The two outlines of a node: its kind's, else read from its boxes (the footprint round them all; walked round when
/// one reaches N3's lowest blocking height).
fn outlines_of(w: &World, h: Handle) -> Option<Outlines> {
    let n = w.tree.node(h)?;
    if let Some(o) = (w.outlines)(n.kind()) {
        return Some(o);
    }
    let bs = boxes(w.tree, h);
    if bs.is_empty() {
        return None;
    }
    let (mut lo, mut hi) = ([i64::MAX; 2], [i64::MIN; 2]);
    let mut top = 0;
    for (x, half, ys) in &bs {
        let (l, u) = bounds(x, *half).ok()?;
        lo = [lo[0].min(l[0]), lo[1].min(l[1])];
        hi = [hi[0].max(u[0]), hi[1].max(u[1])];
        top = top.max(ys[1]);
    }
    // Half the footprint round its middle: the boxes are seldom centred on the origin, so the larger side.
    let hx = lo[0].abs().max(hi[0].abs()) / 1000;
    let hz = lo[1].abs().max(hi[1].abs()) / 1000;
    let top = top / 1000;
    Some(Outlines {
        clear: [hx, hz],
        walk: (top >= replica::kinds::place::FLAT).then_some([hx, top, hz]),
        front: true,
    })
}

/// Bounds at the actual destination turn. Level destinations retain the authored outline and origin.
fn placed_bounds(tree: &Tree, thing: Id, turn: Quat) -> R<Option<Foot>> {
    let Some(n) = tree.handle(thing).and_then(|h| tree.node(h)) else {
        return Ok(None);
    };
    if !solid::tilted(turn).map_err(err)? {
        return Ok(None);
    }
    let boxes = solid::now(n.fields(), Vec3::ZERO, turn).map_err(err)?;
    if boxes.is_empty() {
        return Ok(None);
    }
    let mut b = Foot {
        lo: [i64::MAX; 2],
        hi: [i64::MIN; 2],
        y0: i64::MAX,
        y1: i64::MIN,
        base: 0,
    };
    for s in boxes {
        for p in s.ring {
            for (k, coordinate) in p.into_iter().enumerate() {
                b.lo[k] = b.lo[k].min(coordinate);
                b.hi[k] = b.hi[k].max(coordinate);
            }
        }
        b.y0 = b.y0.min(s.y0);
        b.y1 = b.y1.max(s.y1);
    }
    b.base = b.y0;
    Ok(Some(b))
}

/// Every footprint in the world the thing could meet: each box of a node, or a node's kind outline where it has no
/// boxes, in the root's frame. What `skip` names is left out with its subtree, and so is what is carried (in a slot with
/// no point, a hand's: it moves with its body); a thing seated in a slot that has a point (an assembly's part in its
/// place, a thing on a shelf) stands there and is met (#8001). What `own` names is left out but its children are not.
fn feet(w: &World, skip: &BTreeSet<Id>, own: &BTreeSet<Id>) -> R<Vec<Foot>> {
    let tree = w.tree;
    let mut out = Vec::new();
    let mut stack = vec![tree.root()];
    while let Some(h) = stack.pop() {
        let Some(n) = tree.node(h) else { continue };
        if skip.contains(&n.id()) || crate::ground::scene::carried(tree, h) {
            continue;
        }
        stack.extend(tree.children(h).unwrap_or(&[]).iter().copied());
        if own.contains(&n.id()) {
            continue;
        }
        let actual = xform_to(tree, h, tree.root()).ok();
        // A turned node whose boxes cannot be read is left out, as a level box's unreadable row is: one bad node never
        // stops another's set-down.
        let tilted = match actual.as_ref().map(|x| solid::tilted(x.rot)) {
            Some(Err(_)) => continue,
            Some(Ok(t)) => t,
            None => false,
        };
        if let Some(x) = actual
            && tilted
        {
            let Ok(selected) = solid::now(n.fields(), x.pos, x.rot) else {
                continue;
            };
            let has_boxes = !selected.is_empty();
            for b in selected {
                out.push(Foot {
                    lo: [
                        b.ring.iter().map(|p| p[0]).min().unwrap(),
                        b.ring.iter().map(|p| p[1]).min().unwrap(),
                    ],
                    hi: [
                        b.ring.iter().map(|p| p[0]).max().unwrap(),
                        b.ring.iter().map(|p| p[1]).max().unwrap(),
                    ],
                    y0: b.y0,
                    y1: b.y1,
                    base: b.y0 - x.pos.y,
                });
            }
            if has_boxes {
                continue;
            }
        }
        let bs = boxes(tree, h);
        let kind = if bs.is_empty() {
            (w.outlines)(n.kind())
        } else {
            None
        };
        if bs.is_empty() && kind.is_none() {
            continue;
        }
        let Ok(x) = xform_to(tree, h, tree.root()) else {
            continue;
        };
        let mut push = |bx: &Xform, half: [i64; 2], ys: [i64; 2]| {
            if let Ok(b) = then(&x, bx)
                && let Ok((lo, hi)) = bounds(&b, half)
            {
                out.push(Foot {
                    lo,
                    hi,
                    y0: x.pos.y + ys[0],
                    y1: x.pos.y + ys[1],
                    base: ys[0],
                });
            }
        };
        for (bx, half, ys) in &bs {
            push(bx, *half, *ys);
        }
        if let Some(o) = kind {
            let h = o.walk.map_or(0, |w| w[1]) * 1000;
            push(
                &Xform::IDENTITY,
                [o.clear[0] * 1000, o.clear[1] * 1000],
                [0, h],
            );
        }
    }
    Ok(out)
}

/// The turn that points a thing's front (+z) along `d` (x, z).
fn front_toward(d: [i64; 2]) -> R<Quat> {
    let q = yaw_toward(d)?;
    let mut best: Option<(i128, Quat)> = None;
    for m in [90_000, 270_000] {
        let c = q.then(yaw(m)?).map_err(err)?;
        let f = c.rotate(Vec3::new(0, 0, 1 << 20)).map_err(err)?;
        let dot = i128::from(f.x) * i128::from(d[0]) + i128::from(f.z) * i128::from(d[1]);
        if best.is_none_or(|b| dot > b.0) {
            best = Some((dot, c));
        }
    }
    Ok(best.expect("two turns").1)
}

/// Whether a node's kind admits things as its children.
fn admits_things(rules: &Rules, tree: &Tree, h: Handle) -> bool {
    tree.node(h).is_some_and(|n| {
        rules
            .kinds
            .get(n.kind().as_str())
            .is_some_and(|k| k.children.contains("thing"))
    })
}

/// Whether the root-frame point `p` lies inside node `h`'s outline (N1's `F_OUTLINE`, mm in its frame).
fn holds(tree: &Tree, h: Handle, p: Vec3) -> bool {
    let Some(v) = tree
        .node(h)
        .and_then(|n| n.fields().get(&F_OUTLINE).cloned())
    else {
        return false;
    };
    let Ok(x) = xform_to(tree, h, tree.root()) else {
        return false;
    };
    let Ok(q) = into(&x, p) else { return false };
    let ring: Vec<[i64; 2]> = rows(&v)
        .iter()
        .filter_map(|r| match rows(r) {
            [a, b, ..] => Some([um(a)?, um(b)?]),
            _ => None,
        })
        .collect();
    let mut inside = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a[1] > q.z) != (b[1] > q.z) {
            let t = i128::from(b[0] - a[0]) * i128::from(q.z - a[1]);
            let x = i128::from(a[0]) + t / i128::from(b[1] - a[1]);
            if i128::from(q.x) < x {
                inside = !inside;
            }
        }
    }
    inside
}

/// The parent for a thing resting at root point `p` on node `on`: `on` when it admits things, else the child of it
/// whose outline holds `p` and admits things (a floor's room).
fn parent_at(w: &World, on: Id, p: Vec3) -> R<Id> {
    let tree = w.tree;
    let h = tree.handle(on).ok_or_else(|| err(show(on)))?;
    if admits_things(w.rules, tree, h) {
        return Ok(on);
    }
    tree.children(h)
        .unwrap_or(&[])
        .iter()
        .find(|c| admits_things(w.rules, tree, **c) && holds(tree, **c, p))
        .and_then(|c| tree.node(*c).map(|n| n.id()))
        .ok_or_else(|| Refusal {
            name: "setdown.no-room",
            detail: format!("no room of {} holds the spot", show(on)),
        })
}

/// The nearest ancestor of `id` (or `id`) that admits things.
fn admitting(w: &World, id: Id) -> R<Id> {
    let mut at = Some(id);
    while let Some(i) = at {
        let h = w.tree.handle(i).ok_or_else(|| err(show(i)))?;
        if admits_things(w.rules, w.tree, h) {
            return Ok(i);
        }
        at = w.tree.node(h).and_then(|n| n.parent());
    }
    refuse(
        "setdown.no-room",
        format!("nothing above {} admits things", show(id)),
    )
}

/// The pose of a thing at root point `p` turned by root turn `q`, in `parent`'s frame, resting on `surface`.
fn pose_in(tree: &Tree, parent: Id, p: Vec3, q: Quat, surface: Id) -> R<Pose> {
    let x = root_of(tree, parent)?;
    Ok(Pose {
        frame: Frame {
            node: parent,
            slot: None,
        },
        position: into(&x, p)?,
        orientation: inv(x.rot)?.then(q).map_err(err)?,
        support: Support::Surface { surface, height: 0 },
    })
}

/// Where the asker is for the words: where its body stands, or a point it may be sent to ([`walk_to`]).
enum Me {
    Body,
    At { node: Id, local: Vec3, root: Vec3 },
}

impl Me {
    /// Its point on the root's plan.
    fn position(&self, w: &World, a: &Ask) -> Option<[i64; 2]> {
        match self {
            Me::Body => select::position(w.tree, a.body).ok(),
            Me::At { root, .. } => Some([root.x, root.z]),
        }
    }

    /// The node it stands in and its point there.
    fn standing(&self, w: &World, a: &Ask) -> R<(Id, Vec3)> {
        match self {
            Me::Body => select::standing(w.tree, a.body),
            Me::At { node, local, .. } => Ok((*node, *local)),
        }
    }

    /// Its point in the root's frame.
    fn root(&self, w: &World, a: &Ask) -> R<Vec3> {
        match self {
            Me::Body => Ok(root_of(w.tree, a.body)?.pos),
            Me::At { root, .. } => Ok(*root),
        }
    }
}

/// Where the words put the spot: the node whose frame it stands in and the point there (µm), as E2 resolves it, or
/// where the body stands.
fn spot_of(w: &World, a: &Ask, me: &Me) -> R<(Id, Vec3)> {
    let anchor = || {
        a.anchor.ok_or_else(|| Refusal {
            name: "setdown.no-anchor",
            detail: format!("{} needs an anchor", a.word.name()),
        })
    };
    let spot = match a.word {
        Word::Here => return me.standing(w, a),
        Word::NextTo | Word::Against => Spot::By {
            node: anchor()?,
            toward: Anchor::Me,
        },
        Word::InFrontOf => Spot::Front(anchor()?),
        Word::Behind => Spot::Behind(anchor()?),
        Word::In => Spot::Middle(anchor()?),
        Word::Middle => match a.anchor {
            Some(n) => Spot::Middle(n),
            None => {
                // The room the body is in.
                let (frame, _) = me.standing(w, a)?;
                let p = me.root(w, a)?;
                Spot::Middle(parent_at(w, frame, p)?)
            }
        },
        Word::On | Word::Facing => unreachable!("not a spot on the ground"),
    };
    let r = select::resolve(w.tree, &spot, me.position(w, a), &|_, _| false)?;
    Ok((r.frame, r.local))
}

/// The root turn the facing asks for, for a thing whose spot is root point `at`, its turn now `now`.
fn turn(w: &World, a: &Ask, o: &Outlines, at: Vec3, now: Quat) -> R<Quat> {
    let flat_from = |n: Id| -> R<[i64; 2]> {
        let p = root_of(w.tree, n)?.pos;
        Ok([p.x - at.x, p.z - at.z])
    };
    let wants_front = !matches!(a.facing, Facing::AsItWas);
    if wants_front && !o.front {
        return refuse(
            "setdown.no-front",
            format!("{:?} faces {}", a.what, a.facing.name()),
        );
    }
    match a.facing {
        Facing::AsItWas => Ok(now),
        Facing::Toward(n) => front_toward(flat_from(n)?),
        Facing::ToWall => match a.anchor {
            Some(n) => {
                let d = flat_from(n)?;
                front_toward([-d[0], -d[1]])
            }
            None => Ok(now),
        },
    }
}

/// The half sizes (µm) of a footprint of half sizes `clear` (mm) turned by `q`, on the root's plane.
fn turned(clear: [i64; 2], q: Quat) -> R<[i64; 2]> {
    let x = Xform {
        pos: Vec3::ZERO,
        rot: q,
    };
    let (lo, hi) = bounds(&x, [clear[0] * 1000, clear[1] * 1000])?;
    Ok([(hi[0] - lo[0]) / 2, (hi[1] - lo[1]) / 2])
}

/// Each place on the rings round the origin, in order: (ring, k, offset µm).
fn rings(pitch: i64, n_rings: i64) -> R<Vec<(u16, u16, [i64; 2])>> {
    let mut out = Vec::new();
    for ring in 0..=n_rings {
        let n = if ring == 0 { 1 } else { 6_283 * ring / 1_000 };
        for k in 0..n {
            let off = yaw(k * 360_000 / n)?
                .rotate(Vec3::new(0, 0, ring * pitch))
                .map_err(err)?;
            out.push((ring as u16, k as u16, [off.x, off.z]));
        }
    }
    Ok(out)
}

/// The outline of `thing` at root point `p` turned by root turn `q`, on the plan of `parent`'s frame: its boxes there,
/// or the footprint `o` gives for a thing with none (a point, for one that gives neither).
fn outline_at(tree: &Tree, thing: Id, o: &Outlines, p: Vec3, q: Quat, parent: Id) -> R<Vec<Quad>> {
    let boxes = tree
        .handle(thing)
        .and_then(|h| tree.node(h))
        .and_then(|n| solid::now(n.fields(), p, q).ok())
        .unwrap_or_default();
    let rings = if boxes.is_empty() {
        let mut ring = [[0; 2]; 4];
        for (c, (u, v)) in ring.iter_mut().zip([(-1, -1), (1, -1), (1, 1), (-1, 1)]) {
            let d = q
                .rotate(Vec3::new(u * o.clear[0] * 1000, 0, v * o.clear[1] * 1000))
                .map_err(err)?;
            *c = [p.x + d.x, p.z + d.z];
        }
        vec![ring]
    } else {
        boxes.into_iter().map(|s| s.ring).collect()
    };
    let x = root_of(tree, parent)?;
    rings
        .into_iter()
        .map(|mut r| {
            for c in &mut r {
                let p = into(&x, Vec3::new(c[0], p.y, c[1]))?;
                *c = [p.x, p.z];
            }
            Ok(r)
        })
        .collect()
}

/// How far `q` is from `ring`, µm: 0 in it. A thing with no outline is a point, and one of no width a line, round which
/// [`crate::reach::to_ring`] has no inside to tell and says 0: outside its bounds, its nearest corner is meant.
fn to_outline(q: [i64; 2], ring: &Quad) -> i64 {
    let d = crate::reach::to_ring(q, ring);
    let [x0, z0, x1, z1] = ring_bounds(ring);
    if d > 0 || ((x0..=x1).contains(&q[0]) && (z0..=z1).contains(&q[1])) {
        return d;
    }
    ring.iter()
        .map(|c| crate::reach::flat(q, *c))
        .min()
        .unwrap_or(0)
}

/// How far root point `from` is on the plan from `outline` ([`SetDown::outline`], in the frame of `parent` as `tree`
/// has it now), µm. Lookups only: a set-down is measured by it again as it is written (#8798).
pub fn gap(tree: &Tree, parent: Id, outline: &[Quad], from: Vec3) -> R<i64> {
    let p = into(&root_of(tree, parent)?, from)?;
    Ok(outline
        .iter()
        .map(|r| to_outline([p.x, p.z], r))
        .min()
        .unwrap_or(i64::MAX))
}

/// Where a body at `position` of frame `frame` is at world time `at`, µm in the root's frame: carried up the tree from
/// its slot's point when it is held in a slot ([`in_thing`], and its refusals).
pub fn body_in_root(
    tree: &Tree,
    frame: Frame,
    position: Vec3,
    points: &Points,
    at: Micros,
) -> R<Vec3> {
    root_of(tree, frame.node)?
        .point(in_thing(tree, frame, position, points, at)?)
        .map_err(err)
}

/// What a thing's entry says of one of its slots, in the thing's own axes: the point a body is held at, and the point it
/// stands at to get on and off.
#[derive(Clone, Copy, Debug)]
pub struct Given {
    pub at: Vec3,
    pub stand: Vec3,
}

/// A thing's slot as the thing's entry gives it: asked for the point of one the thing itself lists none for (its field
/// 13), which a thing whose slots hold only bodies may not (#8827), and for where one gets off.
pub type Points<'a> = dyn Fn(Id, u64) -> Option<Given> + 'a;

/// The course of `frame`'s own slot, for a seat that moves about its thing (a carousel's, N14); None for any other.
pub fn slot_course(tree: &Tree, frame: Frame) -> Option<Value> {
    let n = tree.node(tree.handle(frame.node)?)?;
    match n.fields().get(&replica::schedule::F_SEAT_COURSES)? {
        Value::Map(m) => m.get(&frame.slot?).cloned(),
        _ => None,
    }
}

/// Where `frame`'s slot is at world time `at` in its thing's axes, and whether it stands there where riders get off:
/// its own course's, for one that has a course; else the thing's own point of it, or its entry's (`points`), still. A
/// gondola at the top of a big wheel stands too, at a stop nobody gets off at (`courses::rides`, a `SeatRun`'s `stops`):
/// the height over its stand point says which. A run across and back (a cable car's) stands as high over the floor at
/// each end. None in no slot, or for a slot neither gives a point.
fn slot_now(tree: &Tree, frame: Frame, points: &Points, at: Micros) -> Option<(Vec3, bool)> {
    use replica::schedule::{F_COURSE, course};
    let slot = frame.slot?;
    let listed = crate::ground::scene::slot_point(tree, tree.handle(frame.node)?, slot);
    let Some(c) = slot_course(tree, frame) else {
        let p = listed.or_else(|| Some(points(frame.node, slot)?.at))?;
        return Some((p, true));
    };
    let given = points(frame.node, slot);
    let placed = listed.or(given.map(|g| g.at))?;
    let across = course::Course::read(&c).is_some_and(|c| c.shape == course::Shape::ThereAndBack);
    let (now, speed) = course::place_at(&BTreeMap::from([(F_COURSE, c)]), placed, at);
    let y = if across { placed.y } else { now.y };
    let off = given.is_some_and(|g| crate::courses::rides::in_reach(y - g.stand.y));
    Some((now, speed == Vec3::ZERO && off))
}

/// Whether what a body in `frame` is on stands at world time `at` where its place can be told: its slot still
/// and where riders get off, and no thing it is on away on its course (a balloon aloft). A course says where a thing is and not which way it faces, so
/// who is on one that is away from where the tree has it has no place here.
pub fn rests(tree: &Tree, frame: Frame, points: &Points, at: Micros) -> bool {
    use replica::schedule::{F_COURSE, course::place_at};
    let mut up = Some(frame.node);
    while let Some(n) = up.and_then(|id| tree.node(tree.handle(id)?)) {
        if n.fields().contains_key(&F_COURSE) {
            let there = n.place().is_some_and(|p| {
                let (now, speed) = place_at(n.fields(), p.position, at);
                speed == Vec3::ZERO && now == p.position
            });
            if !there {
                return false;
            }
        }
        up = n.parent();
    }
    slot_now(tree, frame, points, at).is_none_or(|(_, off)| off)
}

/// Where a body at `position` of frame `frame` is at world time `at` in the axes of the frame's own thing: [`body_on`],
/// refused too while the thing is away on its course ([`rests`]): a body is never taken to be where a ride was placed.
pub fn in_thing(tree: &Tree, frame: Frame, position: Vec3, points: &Points, at: Micros) -> R<Vec3> {
    if !rests(tree, frame, points, at) {
        return Err(under_way(tree, frame, points));
    }
    body_on(tree, frame, position, points, at)
}

/// Where a body at `position` of frame `frame` is at world time `at`, µm in the axes of the frame's node, wherever that
/// node itself is by now (a punt under way carries who sits in it): its position from its slot's point ([`slot_now`]).
/// Refused, with what to do next, when nothing gives that point, or while the slot itself is under way about its thing:
/// a body is never taken to be at the thing's origin.
pub fn body_on(tree: &Tree, frame: Frame, position: Vec3, points: &Points, at: Micros) -> R<Vec3> {
    if tree.handle(frame.node).is_none() {
        return Err(err(show(frame.node)));
    }
    let Some(slot) = frame.slot else {
        return Ok(position);
    };
    match slot_now(tree, frame, points, at) {
        Some((point, true)) => position.plus(point).map_err(err),
        Some((_, false)) => Err(under_way(tree, frame, points)),
        None => {
            let why = format!("holds you in place {slot}, and where that is is not known");
            Err(refused_on(frame, &why, "stand up"))
        }
    }
}

/// `setdown.frame` for a body in `frame`: why its place is not told, and what to do next.
fn refused_on(frame: Frame, why: &str, next: &str) -> Refusal {
    Refusal {
        name: "setdown.frame",
        detail: format!("{} {why}; next: {next}, then ask again", show(frame.node)),
    }
}

/// The refusal of a body on a ride under way, with where one gets off.
fn under_way(tree: &Tree, frame: Frame, points: &Points) -> Refusal {
    let stand = frame.slot.and_then(|slot| {
        let g = points(frame.node, slot)?;
        root_of(tree, frame.node).ok()?.point(g.stand).ok()
    });
    let next = match stand {
        Some(p) => format!(
            "get off at its stop, by ({}, {}) mm",
            p.x / 1000,
            p.z / 1000
        ),
        None => "get off at its stop".to_owned(),
    };
    refused_on(frame, "is under way with you on it", &next)
}

/// Whole millimetres of `um`, rounded up.
pub fn mm(um: i64) -> i64 {
    um.saturating_add(999) / 1000
}

/// How much nearer than its reach a point a body is sent to lies, µm: a walk ends this near its goal.
const SPARE: i64 = skills::route::AT_GOAL;

/// A point the body may walk to from which the same words choose the place `c` again, within reach wherever a walk to
/// it ends (#8798): on the open ground's plan, as a move's refusal names one. Tried round the place from the side the
/// body is on, each by the choice itself made from there, so it is never a guess; `None` when none of them does. The
/// ground at hand is a standard body's, so a body of another size is named none: it might not stand there.
fn walk_to(w: &mut World, a: &Ask, r: &Reach, c: &Choice, held: &Held) -> Option<Vec3> {
    if r.size != Size::Standard {
        return None;
    }
    let at = root_of(w.tree, c.chosen.parent)
        .ok()?
        .point(c.chosen.pose.position)
        .ok()?;
    // The ground it is reached from: the one it lies on, or the one under what it lies on.
    let node = match a.word {
        Word::On => select::standing(w.tree, c.chosen.surface).ok()?.0,
        _ => c.chosen.surface,
    };
    let fx = root_of(w.tree, node).ok()?;
    let from = select::standing(w.tree, a.body).ok();
    let side = match [r.from.x - at.x, r.from.z - at.z] {
        [0, 0] => [0, 1_000_000],
        d => d,
    };
    let long = i64::try_from((i128::from(side[0]).pow(2) + i128::from(side[1]).pow(2)).isqrt())
        .ok()?
        .max(1);
    let unit = |v: i64| i64::try_from(i128::from(v) * 1_000_000 / i128::from(long)).unwrap_or(0);
    let side = Vec3::new(unit(side[0]), 0, unit(side[1]));
    let most = r.um - SPARE;
    let mut tried = 0;
    for turn in [0, 30, 330, 60, 300, 90, 270, 120, 240, 150, 210, 180] {
        let d = yaw(turn * 1000).ok()?.rotate(side).ok()?;
        for part in [60, 90, 35] {
            let want = most * part / 100;
            // Out from the place until its outline is `want` away.
            let mut out = want;
            let mut p = at;
            for _ in 0..4 {
                let k = |v: i64| i64::try_from(i128::from(v) * i128::from(out) / 1_000_000);
                p = Vec3::new(at.x + k(d.x).ok()?, at.y, at.z + k(d.z).ok()?);
                let short = want - c.gap(w.tree, p).ok()?;
                if short.abs() < 1_000 {
                    break;
                }
                out += short;
            }
            let Some((local, plan)) = into(&fx, p).ok().and_then(|p| w.ground.stand(node, p))
            else {
                continue;
            };
            let Ok(root) = fx.point(local) else { continue };
            let here = |b: &Vec3| crate::reach::flat([b.x, b.z], [r.from.x, r.from.z]) < 1_000;
            let crowded = a.bodies.iter().any(|(b, size)| {
                !here(b)
                    && crate::reach::flat([b.x, b.z], [root.x, root.z])
                        < r.size.apart_mm(*size) * 1000
            });
            if crowded
                || c.gap(w.tree, root).ok()? > most
                || w.ground.passage(node, local)
                || from.is_some_and(|(n, p)| !w.ground.may_reach(n, p, node, local))
            {
                continue;
            }
            // The choice made from there, with the body standing there: the same place, or the next point.
            let bodies: Vec<(Vec3, Size)> = a
                .bodies
                .iter()
                .filter(|(b, _)| !here(b))
                .copied()
                .chain([(root, r.size)])
                .collect();
            let there = Ask {
                bodies: &bodies,
                reach: Some(Reach { from: root, ..*r }),
                ..a.clone()
            };
            let me = Me::At { node, local, root };
            if let Ok(again) = choose(w, &there, &me, held)
                && (again.chosen.parent, again.chosen.surface)
                    == (c.chosen.parent, c.chosen.surface)
                && crate::reach::flat(
                    [again.chosen.pose.position.x, again.chosen.pose.position.z],
                    [c.chosen.pose.position.x, c.chosen.pose.position.z],
                ) < PITCH / 2
                && again.gap(w.tree, root).ok()? <= most
            {
                return Some(plan);
            }
            tried += 1;
            if tried == 12 {
                return None;
            }
        }
    }
    None
}

/// What is set down, as [`plan`] reads it once: the thing, its outlines, its turn now, and what it could meet where it
/// goes.
struct Held {
    thing: Id,
    o: Outlines,
    now: Quat,
    feet: Vec<Foot>,
}

/// A place chosen, with the thing's outline there on the plan of its new parent's frame ([`SetDown::outline`]).
struct Choice {
    chosen: Chosen,
    outline: Vec<Quad>,
}

impl Choice {
    /// How far root point `from` is from it: [`gap`], the one measure, as the set-down is measured again when it is
    /// written, so a body that did not move is never told otherwise by a rounding.
    fn gap(&self, tree: &Tree, from: Vec3) -> R<i64> {
        gap(tree, self.chosen.parent, &self.outline, from)
    }

    /// Whether it is within `reach`, when one is given.
    fn within(&self, tree: &Tree, reach: Option<&Reach>) -> R<bool> {
        reach.map_or(Ok(true), |r| Ok(self.gap(tree, r.from)? <= r.um))
    }
}

/// The place the words give, asked from `me`.
fn choose(w: &mut World, a: &Ask, me: &Me, h: &Held) -> R<Choice> {
    if a.word == Word::On {
        on_top(w, a, h)
    } else {
        on_ground(w, a, me, h)
    }
}

/// The nearest place on the ground (or a floor) round the spot that fits, with its parent and pose. `here` is round the
/// body, so only places within its reach are taken (#8798).
fn on_ground(w: &mut World, a: &Ask, me: &Me, held: &Held) -> R<Choice> {
    let Held {
        thing,
        o,
        now,
        feet,
    } = held;
    let (thing, now) = (*thing, *now);
    let within = a.reach.filter(|_| a.word == Word::Here);
    let (node, local) = spot_of(w, a, me)?;
    let fx = root_of(w.tree, node)?;
    let target = fx.point(local).map_err(err)?;
    let q = turn(w, a, o, target, now)?;
    let chosen = placed_bounds(w.tree, thing, q)?;
    let half = match &chosen {
        Some(b) => [
            b.lo[0].abs().max(b.hi[0].abs()),
            b.lo[1].abs().max(b.hi[1].abs()),
        ],
        None => turned(o.clear, q)?,
    };
    let h = chosen
        .as_ref()
        .map_or(o.walk.map_or(LOW, |w| w[1].max(LOW)) * 1000, |b| {
            (b.y1 - b.y0).max(LOW * 1000)
        });
    let near: Vec<&Foot> = feet
        .iter()
        .filter(|f| f.base < h)
        .filter(|f| {
            let r = RINGS * PITCH + half[0].max(half[1]);
            f.meets([target.x - r, target.z - r], [target.x + r, target.z + r])
        })
        .collect();
    let terrain = Terrain::within(
        w.tree,
        node,
        [
            target.x - RINGS * PITCH,
            target.z - RINGS * PITCH,
            target.x + RINGS * PITCH,
            target.z + RINGS * PITCH,
        ],
    )
    .ok()
    .flatten();
    for (ring, k, off) in rings(PITCH, RINGS)? {
        let p = Vec3::new(target.x + off[0], target.y, target.z + off[1]);
        let Some((at, _)) = w.ground.stand(node, into(&fx, p)?) else {
            continue;
        };
        if w.ground.passage(node, at) {
            continue;
        }
        let mut at = at;
        if let Some(t) = &terrain
            && let Some(y) = t.height_at(at.x, at.z)
        {
            at.y = y;
        }
        let mut p = fx.point(at).map_err(err)?;
        let (lo, hi) = match &chosen {
            Some(b) => {
                p.y -= b.y0;
                (
                    [p.x + b.lo[0], p.z + b.lo[1]],
                    [p.x + b.hi[0], p.z + b.hi[1]],
                )
            }
            None => (
                [p.x - half[0], p.z - half[1]],
                [p.x + half[0], p.z + half[1]],
            ),
        };
        if near.iter().any(|f| f.meets(lo, hi)) {
            continue;
        }
        if a.bodies
            .iter()
            .any(|(b, size)| !keeps_clear(lo, hi, *b, *size))
        {
            continue;
        }
        let parent = parent_at(w, node, p)?;
        let choice = Choice {
            chosen: Chosen {
                thing,
                parent,
                pose: pose_in(w.tree, parent, p, q, node)?,
                surface: node,
                ring,
                k,
            },
            outline: outline_at(w.tree, thing, o, p, q, parent)?,
        };
        if !choice.within(w.tree, within.as_ref())? {
            continue;
        }
        return Ok(choice);
    }
    refuse(
        "setdown.no-room",
        match within {
            Some(r) => format!(
                "no place within {} mm of it fits; move and try again, or set it down on a surface",
                r.um / 1000
            ),
            None => format!(
                "no place within {} m of the spot fits; move and try again, or set it down on a surface",
                RINGS * PITCH / 1_000_000
            ),
        },
    )
}

/// Whether a thing whose footprint is the box `lo`..`hi` (root µm) leaves a body of class `size` standing at `b` on
/// its class's ground (#6320). The map step cuts each class's ground round the thing by that class's radius, the cut's
/// room and the grid's rounding ([`cut_round`]), so a wider body needs a wider clearance, and a place kept here is
/// never refused `off-surface` there.
pub(crate) fn keeps_clear(lo: [i64; 2], hi: [i64; 2], b: Vec3, size: Size) -> bool {
    let ring = [
        [lo[0], lo[1]],
        [hi[0], lo[1]],
        [hi[0], hi[1]],
        [lo[0], hi[1]],
    ];
    !cut_round(&ring, [b.x, b.z], size.radius_mm())
}

/// The nearest place on the anchor's top (its highest box the thing fits on, or a window's sill) that fits. On a
/// level anchor a place where the thing would rest in another of the anchor's boxes is not taken ([`rests_in`],
/// #8503): the thing rests at the level of the top it is tried on, clear of every box under its own footprint. Of the
/// places on that top within the body's reach the nearest to its middle is taken (#8798: a long table is set from its
/// end), so where the middle is within reach nothing else is; with none within reach it is the nearest to the middle
/// of all, which [`plan`] refuses.
fn on_top(w: &mut World, a: &Ask, held: &Held) -> R<Choice> {
    let Held {
        thing,
        o,
        now,
        feet: all,
    } = held;
    let (thing, now) = (*thing, *now);
    let tree = w.tree;
    let anchor = a.anchor.ok_or_else(|| Refusal {
        name: "setdown.no-anchor",
        detail: "on needs an anchor".into(),
    })?;
    let ah = tree.handle(anchor).ok_or_else(|| err(show(anchor)))?;
    let n = tree.node(ah).ok_or_else(|| err("missing anchor"))?;
    let ax = root_of(tree, anchor)?;
    // Its tops: each box's (middle and turn, half sizes, height), highest first; or a window's sill.
    // A physical box without horizontal faces must not fall through to sill metadata.
    let selected = solid::tilted(ax.rot).map_err(err)?
        && !solid::now(n.fields(), ax.pos, ax.rot)
            .map_err(err)?
            .is_empty();
    let mut tops: Vec<(Xform, [i64; 2], i64, Option<solid::Solid>)> = if selected {
        solid::tops(n.fields(), ax.pos, ax.rot)
            .map_err(err)?
            .into_iter()
            .map(|s| {
                let edge =
                    |a: usize, b: usize| [s.ring[b][0] - s.ring[a][0], s.ring[b][1] - s.ring[a][1]];
                let length = |d: [i64; 2]| {
                    ((i128::from(d[0]).pow(2) + i128::from(d[1]).pow(2)).isqrt() / 2) as i64
                };
                let x = Xform {
                    pos: Vec3::new(
                        s.ring.iter().map(|p| p[0] / 4).sum(),
                        s.y1,
                        s.ring.iter().map(|p| p[1] / 4).sum(),
                    ),
                    rot: yaw_toward(edge(0, 1))?,
                };
                Ok((x, [length(edge(0, 1)), length(edge(1, 2))], 0, Some(s)))
            })
            .collect::<R<_>>()?
    } else {
        boxes(tree, ah)
            .into_iter()
            .map(|(x, half, ys)| (x, half, ys[1], None))
            .collect()
    };
    if tops.is_empty() && !selected {
        let f = tree
            .node(ah)
            .map(|n| n.fields().clone())
            .unwrap_or_default();
        if let (Some(wd), Some(sill)) = (f.get(&F_WIDTH).and_then(um), f.get(&F_SILL).and_then(um))
        {
            tops.push((Xform::IDENTITY, [wd / 2, SILL_DEPTH * 500], sill, None));
        }
    }
    tops.sort_by_key(|t| std::cmp::Reverse(if selected { t.0.pos.y + t.2 } else { t.2 }));
    if tops.is_empty() {
        return refuse("setdown.no-surface", format!("{} has no top", show(anchor)));
    }
    let mut far: Option<Choice> = None;
    let spots = rings(SURFACE_PITCH, 40)?;
    // The anchor's own boxes where it stands, each with its plan bounds, which a thing on one of its tops may lie
    // beside (#8503). A turned anchor's are envelopes of sloping boxes, read as before; so is one whose rows cannot
    // be read.
    let own_boxes: Vec<(solid::Solid, [i64; 4])> = if selected {
        Vec::new()
    } else {
        solid::now(n.fields(), ax.pos, ax.rot)
            .unwrap_or_default()
            .into_iter()
            .filter(|s| s.y1 > s.y0)
            .map(|s| {
                let b = ring_bounds(&s.ring);
                (s, b)
            })
            .collect()
    };
    for (bx, half, top, support) in tops {
        let x = if selected { bx } else { then(&ax, &bx)? };
        let y = x.pos.y + top;
        // Square to the top: the quarter turn nearest the facing asked.
        let want = turn(w, a, o, x.pos, now)?;
        let mut best: Option<(i128, i64)> = None;
        for m in [0, 90_000, 180_000, 270_000] {
            let c = x.rot.then(yaw(m)?).map_err(err)?;
            let f = c.rotate(Vec3::new(0, 0, 1 << 20)).map_err(err)?;
            let g = want.rotate(Vec3::new(0, 0, 1 << 20)).map_err(err)?;
            let dot = i128::from(f.x) * i128::from(g.x) + i128::from(f.z) * i128::from(g.z);
            if best.is_none_or(|b| dot > b.0) {
                best = Some((dot, m));
            }
        }
        let m = best.expect("four turns").1;
        let q = x.rot.then(yaw(m)?).map_err(err)?;
        let chosen = placed_bounds(tree, thing, q)?;
        let h = chosen
            .as_ref()
            .map_or(o.walk.map_or(LOW, |w| w[1].max(LOW)) * 1000, |b| {
                (b.y1 - b.y0).max(LOW * 1000)
            });
        let (tu, tv) = if m % 180_000 == 0 {
            (o.clear[0] * 1000, o.clear[1] * 1000)
        } else {
            (o.clear[1] * 1000, o.clear[0] * 1000)
        };
        if chosen.is_none() && (tu > half[0] || tv > half[1]) {
            continue;
        }
        let half_root = turned(o.clear, q)?;
        let near: Vec<&Foot> = all
            .iter()
            .filter(|f| f.y1 > y + 1_000 && f.y0 < y + h)
            .collect();
        for &(ring, k, off) in &spots {
            if chosen.is_none() && (off[0].abs() + tu > half[0] || off[1].abs() + tv > half[1]) {
                continue;
            }
            let p = x.point(Vec3::new(off[0], top, off[1])).map_err(err)?;
            let mut p = Vec3::new(p.x, y, p.z);
            let (lo, hi) = if let Some(b) = &chosen {
                p.y -= b.y0;
                (
                    [p.x + b.lo[0], p.z + b.lo[1]],
                    [p.x + b.hi[0], p.z + b.hi[1]],
                )
            } else {
                (
                    [p.x - half_root[0], p.z - half_root[1]],
                    [p.x + half_root[0], p.z + half_root[1]],
                )
            };
            if chosen.is_some() || support.is_some() {
                let points = if chosen.is_some() {
                    let n = tree
                        .node(tree.handle(thing).ok_or_else(|| err("missing thing"))?)
                        .ok_or_else(|| err("missing thing"))?;
                    solid::now(n.fields(), p, q)
                        .map_err(err)?
                        .into_iter()
                        .flat_map(|s| s.ring)
                        .collect::<Vec<_>>()
                } else {
                    [
                        (-o.clear[0], -o.clear[1]),
                        (o.clear[0], -o.clear[1]),
                        (o.clear[0], o.clear[1]),
                        (-o.clear[0], o.clear[1]),
                    ]
                    .into_iter()
                    .map(|(u, v)| {
                        q.rotate(Vec3::new(u * 1000, 0, v * 1000))
                            .map(|v| [p.x + v.x, p.z + v.z])
                            .map_err(err)
                    })
                    .collect::<R<Vec<_>>>()?
                };
                let inside = points.into_iter().all(|point| {
                    if let Some(s) = &support {
                        (0..4).all(|i| {
                            let (a, b) = (s.ring[i], s.ring[(i + 1) % 4]);
                            i128::from(b[0] - a[0]) * i128::from(point[1] - a[1])
                                - i128::from(b[1] - a[1]) * i128::from(point[0] - a[0])
                                >= 0
                        })
                    } else {
                        into(&x, Vec3::new(point[0], y, point[1]))
                            .is_ok_and(|local| local.x.abs() <= half[0] && local.z.abs() <= half[1])
                    }
                });
                if !inside {
                    continue;
                }
            }
            // Never in one of the anchor's own boxes under its footprint (#8503). The anchor is level here, so the
            // thing lies level too and its footprint is its outline's.
            if !own_boxes.is_empty() {
                let mut foot = [[0; 2]; 4];
                for (c, (u, v)) in foot.iter_mut().zip([(-1, -1), (1, -1), (1, 1), (-1, 1)]) {
                    let d = q
                        .rotate(Vec3::new(u * o.clear[0] * 1000, 0, v * o.clear[1] * 1000))
                        .map_err(err)?;
                    *c = [p.x + d.x, p.z + d.z];
                }
                if rests_in(&own_boxes, &foot, y, h) {
                    continue;
                }
            }
            if near.iter().any(|f| f.meets(lo, hi)) {
                continue;
            }
            let parent = admitting(w, anchor)?;
            let choice = Choice {
                chosen: Chosen {
                    thing,
                    parent,
                    pose: pose_in(tree, parent, p, q, anchor)?,
                    surface: anchor,
                    ring,
                    k,
                },
                outline: outline_at(tree, thing, o, p, q, parent)?,
            };
            if choice.within(tree, a.reach.as_ref())? {
                return Ok(choice);
            }
            far.get_or_insert(choice);
        }
        // Never a lower top because the one it goes on is out of reach.
        if let Some(c) = far {
            return Ok(c);
        }
    }
    refuse(
        "setdown.no-room",
        format!("nothing on {} has room for it", show(anchor)),
    )
}

/// What already rests on `anchor` and could meet a thing set on it: every footprint but `thing`'s, the anchor's own
/// boxes and those of what holds it (the wall a sill is in).
fn on_it(w: &World, anchor: Option<Id>, thing: Id) -> R<Vec<Foot>> {
    let tree = w.tree;
    let mut own = BTreeSet::new();
    let mut up = anchor;
    while let Some(p) = up {
        own.insert(p);
        up = tree
            .handle(p)
            .and_then(|h| tree.node(h))
            .and_then(|n| n.parent());
    }
    feet(w, &BTreeSet::from([thing]), &own)
}

fn mint(m: &mut Minter) -> R<Id> {
    m.mint().map_err(|e| Refusal {
        name: "id-counter-exhausted",
        detail: e.to_string(),
    })
}

/// Works out a set-down at world time `at`: the place it takes and the entries of its one part. Refused by name:
/// `not-held` (the body does not hold the thing), `setdown.no-anchor`, `setdown.no-surface`, `setdown.no-front`,
/// `setdown.no-room`, `setdown.unknown-kind` (a thing made of a kind with no outline), `out-of-reach` (the place is
/// past what the body reaches, when [`Ask::reach`] gives that: #8798), and E2's refusals.
pub fn plan(w: &mut World, a: &Ask, at: Micros) -> R<SetDown> {
    let tree = w.tree;
    let (thing, o, now, held) = match &a.what {
        What::Held(t) => {
            let h = tree.handle(*t).ok_or_else(|| err(show(*t)))?;
            let n = tree.node(h).ok_or_else(|| err(show(*t)))?;
            if n.parent() != Some(a.body) || n.slot().is_none() {
                return refuse(
                    "not-held",
                    format!("{} holds no {}", show(a.body), show(*t)),
                );
            }
            let o = outlines_of(w, h).unwrap_or(Outlines {
                clear: [0, 0],
                walk: None,
                front: true,
            });
            // As it faces in the hand; a hand its body gives no point for faces as the body does.
            let now = root_of(tree, *t).or_else(|_| root_of(tree, a.body))?.rot;
            (*t, o, now, true)
        }
        What::Make(kind) => {
            let o = (w.outlines)(kind).ok_or_else(|| Refusal {
                name: "setdown.unknown-kind",
                detail: format!("{} gives no outline", kind.as_str()),
            })?;
            (mint(w.mint)?, o, root_of(tree, a.body)?.rot, false)
        }
    };
    if a.word == Word::Facing {
        return face(w, a, thing, &o, at);
    }
    let feet = if a.word == Word::On {
        on_it(w, a.anchor, thing)?
    } else {
        let mut skip = BTreeSet::from([thing, a.body]);
        skip.extend(
            a.anchor
                .filter(|_| a.word == Word::In || a.word == Word::Middle),
        );
        feet(w, &skip, &BTreeSet::new())?
    };
    let what = Held {
        thing,
        o,
        now,
        feet,
    };
    let choice = choose(w, a, &Me::Body, &what)?;
    if let Some(r) = &a.reach {
        let far = choice.gap(tree, r.from)?;
        if far > r.um {
            let next = match walk_to(w, a, r, &choice, &what) {
                Some(p) => format!(
                    "; next: stand at ({}, {}) mm, then ask again",
                    p.x / 1000,
                    p.z / 1000
                ),
                None => "; next: walk nearer to that place, then ask again".to_owned(),
            };
            return refuse(
                "out-of-reach",
                format!(
                    "{} mm to where it would be put down, reach {} mm{next}",
                    mm(far),
                    r.um / 1000
                ),
            );
        }
    }
    let Choice { chosen, outline } = choice;
    let entries = if held {
        let transfer = mint(w.mint)?;
        let audience = tree
            .handle(thing)
            .and_then(|h| tree.node(h))
            .map_or(Audience::Everyone, |n| n.audience());
        vec![
            (
                thing,
                audience,
                Body::Transfer(TransferRec::Leave {
                    transfer,
                    node: thing,
                    lineage: w.header.lineage,
                    zone: w.header.zone,
                    pose: chosen.pose,
                }),
            ),
            (
                chosen.parent,
                audience,
                Body::Transfer(TransferRec::Arrive {
                    transfer,
                    carried: Vec::new(),
                }),
            ),
        ]
    } else {
        let What::Make(kind) = &a.what else {
            unreachable!("made")
        };
        let fields: BTreeMap<u64, Value> = o.solids().map(|s| (F_SOLIDS, s)).into_iter().collect();
        vec![(
            chosen.parent,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: Change::Create {
                    node: thing,
                    kind: kind.clone(),
                    pose: chosen.pose,
                    audience: Audience::Everyone,
                    fields,
                },
                rest: Rest::new(),
            }]),
        )]
    };
    let hand_off = held.then_some(HandOff {
        node: thing,
        at,
        from: Owner::Slot,
        to: Owner::Track(Track::Rest),
        pose: chosen.pose,
        linear: Vec3::ZERO,
        angular: Vec3::ZERO,
    });
    Ok(SetDown {
        chosen,
        entries,
        hand_off,
        walk: o.walk.is_some(),
        outline,
    })
}

/// The word `facing`: the thing turned where it rests, its position untouched.
fn face(w: &mut World, a: &Ask, thing: Id, o: &Outlines, at: Micros) -> R<SetDown> {
    let tree = w.tree;
    let h = tree.handle(thing).ok_or_else(|| err(show(thing)))?;
    let n = tree.node(h).ok_or_else(|| err(show(thing)))?;
    let (Some(parent), None, Some(place)) = (n.parent(), n.slot(), n.place()) else {
        return refuse("setdown.not-resting", format!("{} is held", show(thing)));
    };
    let x = root_of(tree, thing)?;
    let q = turn(w, a, o, x.pos, x.rot)?;
    let px = root_of(tree, parent)?;
    let frame = Frame {
        node: parent,
        slot: None,
    };
    let pose = Pose {
        frame,
        position: place.position,
        orientation: inv(px.rot)?.then(q).map_err(err)?,
        support: place.support,
    };
    let surface = match place.support {
        Support::Surface { surface, .. } => surface,
        _ => parent,
    };
    Ok(SetDown {
        chosen: Chosen {
            thing,
            parent,
            pose,
            surface,
            ring: 0,
            k: 0,
        },
        entries: vec![(
            thing,
            n.audience(),
            Body::Changes(vec![ChangeRec {
                change: Change::Reparent {
                    node: thing,
                    from: frame,
                    pose,
                },
                rest: Rest::new(),
            }]),
        )],
        hand_off: Some(HandOff {
            node: thing,
            at,
            from: Owner::Track(Track::Rest),
            to: Owner::Track(Track::Rest),
            pose,
            linear: Vec3::ZERO,
            angular: Vec3::ZERO,
        }),
        walk: o.walk.is_some(),
        outline: Vec::new(),
    })
}

/// The entries as one part of the zone's log at world time `at`, by the Soul `soul` for its intent `cause`, numbered
/// from `next`.
pub fn part(
    header: &Header,
    next: u64,
    at: Micros,
    soul: Id,
    cause: Cause,
    entries: Vec<Entry>,
) -> R<Part> {
    let effects: Vec<Effect> = entries
        .into_iter()
        .zip(next..)
        .map(|((node, audience, body), sequence)| Effect {
            envelope: Envelope {
                sequence,
                at,
                cause,
                actor: Actor::Soul(soul),
                audience,
                node,
            },
            body,
            events: None,
            rest: Rest::new(),
        })
        .collect();
    let bytes = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(header.hash().to_bytes())),
        (
            2,
            Value::Array(effects.iter().map(Effect::to_value).collect()),
        ),
    ])))
    .map_err(|e| Refusal {
        name: "encoding",
        detail: e.to_string(),
    })?;
    Part::read(&bytes)
}

/// G2's verdict on the would-be part for the bodies as they stand (`ground` the zone's open ground): refused by the
/// first unsafe body's name (`edit.would-bury`, `edit.in-use`, `edit.would-cut-off`), naming the Soul, else `Ok`.
pub fn judge(
    tree: &Tree,
    header: &Header,
    ground: Option<Id>,
    part: &Part,
    bodies: &[Who],
) -> R<Vec<Unsafe>> {
    // G2's guard cuts the ground on both sides of the change: never on the clock thread (G3b, #3449).
    crate::commit::off_clock();
    let v = verdict(safety::check(tree, header, ground, part, bodies))?;
    if let Some(g) = ground {
        through(tree, header, g, part)?;
    }
    Ok(v)
}

/// [`judge`] in a zone with a town (G2b, #3488): the guard cuts only what the set-down can affect
/// (`safety::guard_on`); `known` is the town as it stood at the copy's version.
pub fn judge_on(
    tree: &Tree,
    header: &Header,
    part: &Part,
    bodies: &[Who],
    known: &safety::Known,
) -> R<Vec<Unsafe>> {
    crate::commit::off_clock();
    let v = verdict(safety::check_on(tree, header, part, bodies, known))?;
    through(tree, header, known.ground, part)?;
    Ok(v)
}

/// Refused [`safety::OVERLAPS`] where the thing would rest inside another thing's solid (#8001): on a top it touches.
/// Judged after the bodies the guard judges here, so a Soul the set-down would bury is named first. A set-down makes
/// no joint, so no pair is set aside as joined.
fn through(tree: &Tree, header: &Header, ground: Id, part: &Part) -> R<()> {
    match safety::overlaps(tree, header, ground, part) {
        Ok(found) => match safety::refused(&found, |_| false) {
            Some(o) => refuse(safety::OVERLAPS, o.text()),
            None => Ok(()),
        },
        Err(e) => refuse("setdown.unsafe-check", e),
    }
}

fn verdict(r: Result<(safety::Guard, Vec<Unsafe>), String>) -> R<Vec<Unsafe>> {
    let (_, v) = r.map_err(|e| Refusal {
        name: "setdown.unsafe-check",
        detail: e,
    })?;
    match v.first() {
        Some(u) => Err(Refusal {
            name: u.name,
            detail: format!("{} at {}", show(u.soul), show(u.node)),
        }),
        None => Ok(v),
    }
}
