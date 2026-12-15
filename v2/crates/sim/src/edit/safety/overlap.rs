//! A solid through another thing's solid (#8001): a change that newly stands a box of one thing inside a box of another
//! is refused [`OVERLAPS`], naming both, before it commits. It is found off the clock thread, on the frozen copy, for a
//! creator's edit (`crate::edit::plan`, refused at its commit) and for a thing a Soul sets down
//! (`crate::setdown::judge`). No kind is named.
//!
//! - **One edit, its final state.** An edit is judged on the world as all of its operations leave it, never at a step
//!   between them: two things may take each other's places in one edit.
//! - **What is new.** The boxes (N1's `solids`, as `replica::kinds::solid::now` reads them) of each node the change
//!   places, moves or reshapes (`crate::ground::changed`), with its subtree, read in the open ground's frame after the
//!   change, that the node did not have before it. A box that stood where it stands before the change is not judged
//!   again.
//! - **Through, not touching.** Two boxes overlap when their height spans and their plans both overlap by more than
//!   [`TOUCH`]: a thing resting on a top, or set against a wall, touches it.
//! - **A top on legs.** A thing whose top is no box of its own (a table of four legs) has the box the ground puts under
//!   it (`crate::ground::scene::under_top`). A box that crosses that top's height over its plan, more than [`TOUCH`]
//!   below and above it, goes through the top, whichever of the two is new: a notice stood between the legs, or the
//!   table set over the notice. A thing on the top, or wholly under it, does not.
//! - **Set aside, by the tree's own facts** (each is published: a node's parent, slot and boxes, and its links):
//!   - a thing's own ancestors and descendants, in a slot or not: what holds a thing is not judged against it, at any
//!     depth. What stands beside it under one parent is;
//!   - a low thing: one whose own boxes, from the lowest foot to the highest top as it stands, are under [`LOW`] tall
//!     (an area marked on the ground, a sheet lying flat) is no solid here, whichever of the two is new. A thing
//!     with one low box and a tall one is not low;
//!   - a pair that stood through each other before the change: it made no new overlap, so either may be moved, also to
//!     where they still overlap;
//!   - parts joined in one assembly: two things in slots of the same parent (an assembly's places) linked to each
//!     other by a type declared for those two kinds ([`Overlap::joined_in`]). [`overlaps`] gives each pair with
//!     its links. Joined parts may overlap anywhere because the rule does not read the extent of a join point.
//!     A set-down makes no joint, so it sets none aside;
//!   - what the change moves together: two nodes of one moved subtree are judged against each other only when the
//!     change places or moves one of them below the subtree's top (a board placed in a frame placed with it), not
//!     when it moves the whole subtree as it stands (a table moved with what rests on it).
//! - **A free spot.** The refusal names the nearest spot found at the same height where the thing the change moves
//!   stands clear of every other thing ([`free_spot`], within [`SPOT_REACH`]), or that there is none so near. The spot
//!   is in the thing's parent, as the edit that stands it there gives it. It reads things only: the ground and the
//!   bodies there are judged when the edit is sent. It is searched only when an overlap is found, for the first pair
//!   of each combination of endpoint kinds and link types, with one group for all unlinked pairs.
//!   This covers the first pair the structure rule refuses. All the searches of one change share [`SEARCH_TESTS`] box tests;
//!   past them the refusal says the search stopped, never that there is no spot.
//! - **One pass.** The other things are read in one walk down from the open ground carrying each node's place; a node
//!   whose rows cannot reach the new boxes' bounds (a tilted row's height counted as plan reach) has its own boxes
//!   left unread, though what it holds is still walked. A box whose plan bounds miss the new boxes' is not tested.
//!   Carried things (in a slot with no point) are left out with what they hold.
//! - **A set-down** is judged by the same rule: it is refused only where the thing would rest inside another's box.
//!
//! Not here: a body (the safety rule's bury), the ground itself, or overlaps that stood before the change.

use crate::ground::scene::{F_SOLIDS, F_TILES, Xform, carried, slot_point, under_top, xform_to};
use replica::effects::{Body, Change, Header, Part, TransferRec};
use replica::encode::Value;
use replica::ids::Id;
use replica::kinds::solid::{self, Solid};
use replica::pose::{Quat, Vec3};
use replica::tree::{Handle, Tree};
use replica::world_model::{plain, show};
use std::collections::{BTreeMap, BTreeSet};

/// The refusal of a change that stands a thing's solid through another thing's solid.
pub const OVERLAPS: &str = "edit.overlaps-thing";

/// How far two boxes may meet and still only touch, µm (10 mm): a thing on a top, a shelf against a wall.
pub const TOUCH: i64 = 10_000;

/// The height a thing's own boxes span, µm (5 cm), under which it is no solid for this rule.
pub const LOW: i64 = 50_000;

/// How far from where a thing would stand a free spot is looked for, µm (5 m).
pub const SPOT_REACH: i64 = 5_000_000;

/// How many box tests the free-spot searches of one change may make together, at most.
pub const SEARCH_TESTS: u64 = 2_000_000;

/// A thing the change would stand through another: the thing it places or moves, the thing it would go through, where
/// their boxes meet (the middle of the overlap, the open ground's frame, µm: x, y, z), and, when both are in slots of
/// one parent, the types of the links between them (a joint, when the kinds declare one: [`Overlap::joined`]). `free`:
/// where one of the two could stand instead, when a spot is near. `stopped`: the search for one reached
/// [`SEARCH_TESTS`] first.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Overlap {
    pub thing: Id,
    pub other: Id,
    pub at: [i64; 3],
    pub links: Vec<String>,
    kinds: Option<[String; 2]>,
    pub free: Option<Free>,
    pub stopped: bool,
}

/// A spot where nothing is in a thing's way ([`free_spot`]): the node of the change to stand there (the thing, or the
/// one the change placed or moved it with) and its origin there in its parent's frame, µm (x, y, z), as an edit gives
/// it. `parent`: that parent, none when it is the open ground.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Free {
    pub node: Id,
    pub parent: Option<Id>,
    pub at: [i64; 3],
}

impl Overlap {
    /// The refusal's text: both things, where, and a free spot.
    pub fn text(&self) -> String {
        self.text_as(show)
    }

    /// [`Overlap::text`], each thing named by `name`.
    pub fn text_as(&self, name: impl Fn(Id) -> String) -> String {
        let m = |v: [i64; 3]| {
            let [x, y, z] = v.map(|v| format!("{:.2}", v as f64 / 1e6));
            format!("({x}, {y}, {z}) m")
        };
        let (thing, other) = (name(self.thing), name(self.other));
        let free = match &self.free {
            Some(f) => {
                let who = match f.node == self.thing {
                    true => String::new(),
                    false => format!(" for {}", name(f.node)),
                };
                let within = f.parent.map(|p| format!(" in {}", name(p)));
                format!("free spot{who}: {}{}", m(f.at), within.unwrap_or_default())
            }
            None if self.stopped => {
                format!("the search for a free spot stopped after {SEARCH_TESTS} box tests")
            }
            None => format!("no free spot within {} m", SPOT_REACH / 1_000_000),
        };
        format!(
            "{thing} would stand through {other} at {}; {free}",
            m(self.at)
        )
    }

    /// The pair and its links come from the same final-state preview, before the commit tick.
    pub(crate) fn joined_in(&self, structure: &crate::structure::Structure) -> bool {
        self.kinds
            .as_ref()
            .is_some_and(|[a, b]| self.joined(|ty| structure.declares(a, b, ty)))
    }

    /// Whether the pair are parts of one assembly joined to each other: linked by a type `joining` says is a joint
    /// (the world's: `crate::structure::Structure::joint`, the link types the kinds declare as joining).
    pub fn joined(&self, joining: impl Fn(&str) -> bool) -> bool {
        self.links.iter().any(|t| joining(t))
    }
}

/// The first of `found` ([`overlaps`]) that is refused: one whose pair is not joined by a link type `joining` names.
pub fn refused(found: &[Overlap], joining: impl Fn(&str) -> bool) -> Option<&Overlap> {
    found.iter().find(|o| !o.joined(&joining))
}

/// Every pair the change `part` on `before` would stand through each other (see the module's notes), least ids first,
/// one per pair, with `ground` the zone's open ground, the frame boxes are compared in. Empty: it stands through
/// nothing. Joined parts are among them, with their links: [`refused`] sets them aside by the world's joint types.
/// Refused with why when the part does not apply to the copy.
pub fn overlaps(
    before: &Tree,
    header: &Header,
    ground: Id,
    part: &Part,
) -> Result<Vec<Overlap>, String> {
    overlaps_read(before, header, ground, part, true)
}

/// [`overlaps`], with `skip` false reading every node under a ground the change names again, as before #8463: the
/// slow path its tests compare it with.
pub(crate) fn overlaps_read(
    before: &Tree,
    header: &Header,
    ground: Id,
    part: &Part,
    skip: bool,
) -> Result<Vec<Overlap>, String> {
    let changed = crate::ground::changed(before, part);
    if changed.is_empty() {
        return Ok(Vec::new());
    }
    let mut after = before.frozen();
    after
        .apply(header, part)
        .map_err(|e| format!("{}: {}", e.name, e.detail))?;
    let (Some(gb), Some(ga)) = (before.handle(ground), after.handle(ground)) else {
        return Ok(Vec::new());
    };
    // The new boxes, each with its node, and each node of a moved subtree with the subtree's root: a changed node
    // under another changed node is of that one's subtree.
    let roots: BTreeSet<Id> = changed.iter().copied().collect();
    // #8463: a ground the change names only for its tiles moves nothing under it. Under it, only what the change names
    // (with its subtree after it) and their ancestors can have boxes or a top on legs other than they had: the rest is
    // still walked, each with its subtree's root, but its boxes are not read again.
    let read = match skip && roots.contains(&ground) {
        true => untouched(before, &after, ground, part),
        false => None,
    };
    let mut moved: BTreeMap<Id, Id> = BTreeMap::new();
    let mut new: Vec<(Id, Solid)> = Vec::new();
    // Each new top on legs ([`top_of`]) with its node and height.
    let mut tops: Vec<(Id, Solid, i64)> = Vec::new();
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
        // Each node with whether a node the change names holds it (or is it).
        let named = |n: Id| read.as_ref().is_none_or(|r| r.named.contains(&n));
        let mut stack = vec![(h, id != ground || named(id))];
        while let Some((at, under)) = stack.pop() {
            let Some(n) = after.node(at) else { continue };
            let under = under || named(n.id());
            stack.extend(
                after
                    .children(at)
                    .unwrap_or(&[])
                    .iter()
                    .map(|&c| (c, under)),
            );
            moved.insert(n.id(), id);
            if !under && read.as_ref().is_some_and(|r| !r.above.contains(&n.id())) {
                continue;
            }
            let was = before
                .handle(n.id())
                .map(|b| boxes(before, b, gb))
                .unwrap_or_default();
            new.extend(
                solid_boxes(&after, at, ga)
                    .into_iter()
                    .filter(|s| !was.contains(s))
                    .map(|s| (n.id(), s)),
            );
            let top = |t: &Tree, h, f| xform_to(t, h, f).ok().and_then(|x| top_of(t, h, &x));
            let was = before.handle(n.id()).and_then(|b| top(before, b, gb));
            if let Some((under, y)) = top(&after, at, ga)
                && was.as_ref().is_none_or(|w| w.0 != under)
            {
                tops.push((n.id(), under, y));
            }
        }
    }
    if new.is_empty() && tops.is_empty() {
        return Ok(Vec::new());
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
    let bb = bounds(
        new.iter()
            .map(|(_, s)| s)
            .chain(tops.iter().map(|(_, s, _)| s)),
    );
    let mut found: BTreeMap<(Id, Id), Overlap> = BTreeMap::new();
    let mut meet = |thing: Id, other: Id, at: [i64; 3]| {
        // Within one moved subtree only a pair whose places relative to each other the change sets.
        if let Some(r) = moved.get(&thing)
            && moved.get(&other) == Some(r)
            && ![thing, other].iter().any(|n| n != r && posed.contains(n))
        {
            return;
        }
        let pair = (thing.min(other), thing.max(other));
        if found.contains_key(&pair)
            || holds(&after, thing, other)
            || stood_through(before, gb, thing, other)
        {
            return;
        }
        let types = links(&after, thing, other);
        let kind = |id| Some(plain(after.node(after.handle(id)?)?.kind().as_str()).to_owned());
        let kinds = if types.is_empty() {
            None
        } else {
            kind(thing).zip(kind(other)).map(|(a, b)| {
                let mut pair = [a, b];
                pair.sort();
                pair
            })
        };
        found.insert(
            pair,
            Overlap {
                thing,
                other,
                at,
                links: types,
                kinds,
                free: None,
                stopped: false,
            },
        );
    };
    // Every other thing near them: its own boxes, and its top on legs (the box the ground draws under it,
    // `scene::under_top`).
    near(&after, ga, bb, |other, own, top| {
        for o in own.iter().filter(|o| meets(&plan_bounds(&o.ring), &bb)) {
            for (thing, s) in new.iter().filter(|(t, _)| *t != other) {
                if let Some(p) = through(s, o) {
                    meet(*thing, other, p);
                }
            }
        }
        // A new box that crosses the top's height over it goes through the top, though the top is no box of its own;
        // one wholly under it or on it does not.
        if let Some((under, top)) = top {
            for (thing, s) in new.iter().filter(|(t, _)| *t != other) {
                if let Some(p) = crosses(s, under, *top) {
                    meet(*thing, other, p);
                }
            }
        }
        // And the other way: a new top over the old box of another thing.
        for (thing, under, top) in tops.iter().filter(|(t, ..)| *t != other) {
            for o in own {
                if let Some(p) = crosses(o, under, *top) {
                    meet(*thing, other, p);
                }
            }
        }
    });
    // Only the first pair in each group could be the first refusal. The same link type can
    // join one pair of kinds and leave another unrelated.
    let mut sets = BTreeSet::new();
    let firsts: Vec<(Id, Id)> = found
        .iter()
        .filter(|(_, o)| sets.insert((&o.kinds, &o.links)))
        .map(|(k, _)| *k)
        .collect();
    let mut budget = SEARCH_TESTS;
    for k in firsts {
        let (thing, other) = (found[&k].thing, found[&k].other);
        // What the change places or moves that holds the thing (or is it); where that holds both, the other's.
        let mover = |id: Id| {
            let mut at = Some(id);
            while let Some(i) = at {
                if posed.contains(&i) || roots.contains(&i) {
                    return i;
                }
                at = parent(&after, i);
            }
            id
        };
        let mut who = mover(thing);
        if who == other || holds(&after, who, other) {
            who = mover(other);
        }
        let free = free_spot(&after, ga, who, &mut budget);
        if let Some(o) = found.get_mut(&k) {
            o.stopped = free.is_err();
            o.free = free.unwrap_or(None);
        }
    }
    Ok(found.into_values().collect())
}

/// Whether [`overlaps`] reads `part` on `before` in part ([`untouched`]): its tests' check that it does.
#[cfg(test)]
pub(crate) fn reads_in_part(before: &Tree, header: &Header, ground: Id, part: &Part) -> bool {
    let mut after = before.frozen();
    after.apply(header, part).is_ok() && untouched(before, &after, ground, part).is_some()
}

/// What a change names under an open ground it changes only in its tiles ([`untouched`]): the nodes it makes, moves,
/// removes or sets a field of (`named`), read with their subtrees after it; and the frames it puts them in or takes
/// them from, with each named node's and each frame's ancestors up to the ground in the tree before it and after it
/// (`above`), read themselves: a top on legs is read from its node's children (a floor under it makes it a building's).
pub(crate) struct Named {
    pub(crate) named: BTreeSet<Id>,
    above: BTreeSet<Id>,
}

/// The nodes under `ground` whose boxes or top on legs the change `part` could make other than they were (#8463), when
/// it changes the ground's own node only in its tiles (a set or rows of [`F_TILES`], no other field, and it does not
/// make, remove or move it): none of the others, nor what holds them below the ground, changes, so each reads as it
/// did. None when it changes the ground otherwise, or holds an effect this cannot name the nodes of (a transfer that
/// settles or returns): then every node is read again. The guard's new boxes are found the same way ([`super::filled`]).
pub(crate) fn untouched(before: &Tree, after: &Tree, ground: Id, part: &Part) -> Option<Named> {
    let (mut named, mut frames) = (BTreeSet::new(), BTreeSet::new());
    let mut tiles = false;
    let mut change = |c: &Change, named: &mut BTreeSet<Id>, frames: &mut BTreeSet<Id>| -> bool {
        let (node, frame) = match c {
            Change::Set { node, field, .. } | Change::Rows { node, field, .. }
                if *node == ground =>
            {
                tiles |= *field == F_TILES;
                return *field == F_TILES;
            }
            // A link holds no box: its ends' boxes and tops are read from their own fields and places.
            Change::Link { .. } | Change::Unlink { .. } => return true,
            Change::Create { node, pose, .. } => (*node, [Some(pose.frame.node), None]),
            Change::Reparent { node, from, pose } => {
                (*node, [Some(from.node), Some(pose.frame.node)])
            }
            Change::Remove { node } | Change::Set { node, .. } | Change::Rows { node, .. } => {
                (*node, [None, None])
            }
            Change::Motion(h) => (h.node, [Some(h.pose.frame.node), None]),
        };
        named.insert(node);
        frames.extend(frame.into_iter().flatten());
        node != ground
    };
    for e in &part.effects {
        let ok = match &e.body {
            Body::Changes(cs) => cs
                .iter()
                .all(|c| change(&c.change, &mut named, &mut frames)),
            Body::Transfer(TransferRec::Leave { node, pose, .. }) => {
                named.insert(*node);
                frames.insert(pose.frame.node);
                *node != ground
            }
            Body::Transfer(TransferRec::Arrive { carried, .. }) => carried
                .iter()
                .all(|c| change(&c.change, &mut named, &mut frames)),
            Body::Transfer(_) => false,
            Body::Time(_) | Body::Timers(_) => true,
        };
        if !ok {
            return None;
        }
    }
    if !tiles {
        return None;
    }
    let mut above = BTreeSet::from([ground]);
    for tree in [before, after] {
        let parent = |n: Id| {
            tree.handle(n)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.parent())
        };
        for &n in &named {
            let mut at = parent(n);
            while let Some(p) = at.filter(|&p| p != ground && above.insert(p)) {
                at = parent(p);
            }
        }
        for &f in &frames {
            let mut at = Some(f);
            while let Some(p) = at.filter(|&p| p != ground && above.insert(p)) {
                at = parent(p);
            }
        }
    }
    Some(Named { named, above })
}

/// Each node whose boxes may reach the plan `bb` (`[x0, z0, x1, z1]`) in the frame of the open ground `ga`, with its
/// own boxes there (none for a low thing, [`solid_boxes`]) and its top on legs ([`top_of`]), in one pass down from the
/// ground carrying each node's place. A node whose boxes cannot reach `bb` (its origin farther off than its rows'
/// extent) is not read, and a carried thing (in a slot with no point, a hand's) is left out with what it holds.
fn near(
    tree: &Tree,
    ga: Handle,
    bb: [i64; 4],
    mut each: impl FnMut(Id, &[Solid], Option<&(Solid, i64)>),
) {
    // Each node with its origin there, its parent's turn and its own (composed only where it is read).
    let mut stack = vec![(ga, Vec3::ZERO, Quat::IDENTITY, Quat::IDENTITY)];
    while let Some((at, pos, up, own_turn)) = stack.pop() {
        let Some(n) = tree.node(at) else { continue };
        let kids = tree.children(at).unwrap_or(&[]);
        let near = n.fields().get(&F_SOLIDS).and_then(reach).is_some_and(|r| {
            pos.x + r >= bb[0] && pos.x - r <= bb[2] && pos.z + r >= bb[1] && pos.z - r <= bb[3]
        });
        if kids.is_empty() && !near {
            continue;
        }
        let Ok(rot) = up.then(own_turn) else { continue };
        let x = Xform { pos, rot };
        for &c in kids {
            let Some(cn) = tree.node(c) else { continue };
            let Some(p) = cn.place() else { continue };
            let point = match cn.slot() {
                Some(sl) => match slot_point(tree, at, sl) {
                    Some(v) => v,
                    None => continue,
                },
                None => Vec3::ZERO,
            };
            let Some(cpos) = point.plus(p.position).ok().and_then(|l| x.point(l).ok()) else {
                continue;
            };
            stack.push((c, cpos, rot, p.orientation));
        }
        if near {
            let own = unless_low(solid::now(n.fields(), x.pos, x.rot).unwrap_or_default());
            each(n.id(), &own, top_of(tree, at, &x).as_ref());
        }
    }
}

/// Sixteen ways round, evenly turned, per mille of a step along x and z.
const WAYS: [[i64; 2]; 16] = [
    [1000, 0],
    [0, 1000],
    [-1000, 0],
    [0, -1000],
    [707, 707],
    [-707, 707],
    [-707, -707],
    [707, -707],
    [924, 383],
    [383, 924],
    [-383, 924],
    [-924, 383],
    [-924, -383],
    [-383, -924],
    [383, -924],
    [924, -383],
];

/// The nearest spot found for the origin of node `id` (with all it holds, turned as it is, at its own height) where
/// its boxes and tops on legs stand through no other thing's: in its parent's frame, on whole centimetres (as the
/// refusal prints it), tried [`WAYS`] round at every 100 mm to 1 m, then every 250 mm to [`SPOT_REACH`]. What
/// holds it counts too (the spot is never in a wall of its room), but for the parts of those it stands in as it is.
/// None when there is none, or it has no box; refused (`Err`) when the box tests left in `budget` ran out first.
fn free_spot(tree: &Tree, ga: Handle, id: Id, budget: &mut u64) -> Result<Option<Free>, ()> {
    let Some(h) = tree.handle(id) else {
        return Ok(None);
    };
    let Ok(origin) = xform_to(tree, h, ga).map(|x| x.pos) else {
        return Ok(None);
    };
    // Its parent's place in the open ground's frame, and its own origin there.
    let Some(up) = tree
        .node(h)
        .and_then(|n| n.parent())
        .and_then(|p| tree.handle(p))
    else {
        return Ok(None);
    };
    let (Ok(frame), Ok(local)) = (xform_to(tree, up, ga), xform_to(tree, h, up).map(|x| x.pos))
    else {
        return Ok(None);
    };
    let (mut own, mut tops) = (Vec::new(), Vec::new());
    let mut mine = BTreeSet::new();
    let mut stack = vec![h];
    while let Some(at) = stack.pop() {
        stack.extend(tree.children(at).unwrap_or(&[]).iter().copied());
        let Some(n) = tree.node(at) else {
            return Ok(None);
        };
        mine.insert(n.id());
        if carried(tree, at) && at != h {
            continue;
        }
        own.extend(solid_boxes(tree, at, ga));
        tops.extend(
            xform_to(tree, at, ga)
                .ok()
                .and_then(|x| top_of(tree, at, &x)),
        );
    }
    if own.is_empty() && tops.is_empty() {
        return Ok(None);
    }
    let b = bounds(own.iter().chain(tops.iter().map(|(s, _)| s)));
    let wide = [
        b[0] - SPOT_REACH,
        b[1] - SPOT_REACH,
        b[2] + SPOT_REACH,
        b[3] + SPOT_REACH,
    ];
    let (mut others, mut other_tops) = (Vec::new(), Vec::new());
    near(tree, ga, wide, |other, boxes, top| {
        if mine.contains(&other) {
            return;
        }
        let above = holds(tree, id, other);
        let in_it = |o: &Solid| above && own.iter().any(|s| through(s, o).is_some());
        others.extend(boxes.iter().filter(|o| !in_it(o)).cloned());
        if let Some((under, y)) = top
            && !(above && own.iter().any(|s| crosses(s, under, *y).is_some()))
        {
            other_tops.push((under.clone(), *y));
        }
    });
    // Each box test spends one of `budget`; one with none left stops the search.
    let mut spend = || match budget.checked_sub(1) {
        Some(b) => {
            *budget = b;
            Ok(())
        }
        None => Err(()),
    };
    let mut clear = |dx: i64, dz: i64| -> Result<bool, ()> {
        let at = |s: &Solid| Solid {
            ring: s.ring.map(|p| [p[0] + dx, p[1] + dz]),
            ..s.clone()
        };
        for s in own.iter().map(at) {
            for o in &others {
                spend()?;
                if through(&s, o).is_some() {
                    return Ok(false);
                }
            }
            for (u, y) in &other_tops {
                spend()?;
                if crosses(&s, u, *y).is_some() {
                    return Ok(false);
                }
            }
        }
        for (u, y) in &tops {
            let u = at(u);
            for o in &others {
                spend()?;
                if crosses(o, &u, *y).is_some() {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    };
    let steps = (1..=10).map(|k| k * 100_000);
    let steps = steps.chain((5..).map(|k| k * 250_000).take_while(|r| *r <= SPOT_REACH));
    let cm = |v: i64| (v + 5_000).div_euclid(10_000) * 10_000;
    for r in steps {
        for [x, z] in WAYS {
            let (x, z) = (cm(local.x + r * x / 1000), cm(local.z + r * z / 1000));
            let Ok(to) = frame.point(Vec3::new(x, local.y, z)) else {
                return Ok(None);
            };
            if clear(to.x - origin.x, to.z - origin.z)? {
                return Ok(Some(Free {
                    node: id,
                    parent: (up != ga).then(|| tree.node(up).map(|n| n.id())).flatten(),
                    at: [x, local.y, z],
                }));
            }
        }
    }
    Ok(None)
}

/// The top of node `h` on its legs, where `x` places it in the open ground's frame: the plan of the box the ground puts
/// under it (`scene::under_top`) as a thin box at the top's height, and that height, µm. None for a node with none, or
/// a turned one (the ground puts none under it).
fn top_of(tree: &Tree, h: Handle, x: &Xform) -> Option<(Solid, i64)> {
    if solid::tilted(x.rot).unwrap_or(true) {
        return None;
    }
    let ([x0, z0, x1, z1], _, top) = under_top(tree, h)?;
    let c = |u: i64, v: i64| x.point(Vec3::new(u, 0, v)).ok().map(|q| [q.x, q.z]);
    let top = top.checked_add(x.pos.y)?;
    Some((
        Solid {
            ring: [c(x0, z0)?, c(x1, z0)?, c(x1, z1)?, c(x0, z1)?],
            y0: top - 2 * TOUCH,
            y1: top + 2 * TOUCH,
        },
        top,
    ))
}

/// Where box `s` crosses the height `top` of the top `under` ([`top_of`]) over its plan (it reaches more than
/// [`TOUCH`] below and above it): the middle of their overlap. None for a thing on the top or wholly under it.
fn crosses(s: &Solid, under: &Solid, top: i64) -> Option<[i64; 3]> {
    (s.y0 < top - TOUCH && s.y1 > top + TOUCH).then(|| through(s, under))?
}

/// How far a node's boxes (N1's rows: `[cx, cz, hx, hz, yaw, y0, y1]`, mm) reach from its origin on the plan, µm, at
/// most, however the node is turned: a tilted node's height lies on the plan, so the farther of `y0` and `y1` counts
/// too. None when it has no row.
fn reach(v: &Value) -> Option<i64> {
    let Value::Array(rows) = v else { return None };
    let n = |v: Option<&Value>| match v {
        Some(Value::Uint(u)) => i64::try_from(*u).ok(),
        Some(Value::Nint(u)) => i64::try_from(*u).ok().map(|u| u + 1),
        _ => None,
    };
    rows.iter()
        .filter_map(|r| match r {
            Value::Array(r) => {
                let part = |k: usize| n(r.get(k)).unwrap_or(i64::MAX / 8);
                Some(
                    (0..4)
                        .map(part)
                        .chain([part(5).max(part(6))])
                        .fold(0i64, |a, b| a.saturating_add(b))
                        .saturating_mul(1000),
                )
            }
            _ => None,
        })
        .max()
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

/// [`boxes`], none for a low thing.
fn solid_boxes(tree: &Tree, h: Handle, frame: Handle) -> Vec<Solid> {
    unless_low(boxes(tree, h, frame))
}

/// A thing's own boxes, or none when all of them together span less than [`LOW`] in height: it is no solid here.
fn unless_low(own: Vec<Solid>) -> Vec<Solid> {
    let foot = own.iter().map(|s| s.y0).min();
    let top = own.iter().map(|s| s.y1).max();
    match (foot, top) {
        (Some(y0), Some(y1)) if y1 - y0 >= LOW => own,
        _ => Vec::new(),
    }
}

/// The plan bounds of `solids`: `[x0, z0, x1, z1]`.
fn bounds<'a>(solids: impl Iterator<Item = &'a Solid>) -> [i64; 4] {
    solids.fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |b, s| {
        let r = plan_bounds(&s.ring);
        [
            b[0].min(r[0]),
            b[1].min(r[1]),
            b[2].max(r[2]),
            b[3].max(r[3]),
        ]
    })
}

/// Whether things `a` and `b` stood through each other on `tree` (the world before the change).
fn stood_through(tree: &Tree, ground: Handle, a: Id, b: Id) -> bool {
    let (Some(a), Some(b)) = (tree.handle(a), tree.handle(b)) else {
        return false;
    };
    let read = |h| {
        let top = xform_to(tree, h, ground)
            .ok()
            .and_then(|x| top_of(tree, h, &x));
        (solid_boxes(tree, h, ground), top)
    };
    let ((sa, ta), (sb, tb)) = (read(a), read(b));
    let over = |s: &[Solid], top: &Option<(Solid, i64)>| {
        top.as_ref()
            .is_some_and(|(u, y)| s.iter().any(|s| crosses(s, u, *y).is_some()))
    };
    sa.iter()
        .any(|s| sb.iter().any(|o| through(s, o).is_some()))
        || over(&sa, &tb)
        || over(&sb, &ta)
}

/// Whether plan bounds `a` and `b` (`[x0, z0, x1, z1]`) overlap.
fn meets(a: &[i64; 4], b: &[i64; 4]) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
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
    let (ab, bb) = (plan_bounds(&a.ring), plan_bounds(&b.ring));
    if !meets(&ab, &bb) {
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
            // An overflowing square is past any reach of TOUCH (len2 is at most a few 1e25): through on this axis.
            if depth <= 0
                || depth
                    .checked_mul(depth)
                    .is_some_and(|d2| d2 <= (TOUCH as i128) * (TOUCH as i128) * len2)
            {
                return None;
            }
        }
    }
    let (x0, z0, x1, z1) = (
        ab[0].max(bb[0]),
        ab[1].max(bb[1]),
        ab[2].min(bb[2]),
        ab[3].min(bb[3]),
    );
    Some([(x0 + x1) / 2, (y0 + y1) / 2, (z0 + z1) / 2])
}

/// The node `id` stands in or on.
fn parent(tree: &Tree, id: Id) -> Option<Id> {
    tree.handle(id)
        .and_then(|h| tree.node(h))
        .and_then(|n| n.parent())
}

/// Whether one of `a` and `b` holds the other, in a slot or not, at any depth (see the module's notes).
fn holds(tree: &Tree, a: Id, b: Id) -> bool {
    let above = |from: Id, to: Id| {
        std::iter::successors(parent(tree, from), |p| parent(tree, *p)).any(|p| p == to)
    };
    above(a, b) || above(b, a)
}

/// The types of the links between `thing` and `other` when both are in slots of one parent (parts of one assembly),
/// in order; none otherwise.
fn links(tree: &Tree, thing: Id, other: Id) -> Vec<String> {
    let node = |id| tree.handle(id).and_then(|h| tree.node(h));
    let (Some(a), Some(b)) = (node(thing), node(other)) else {
        return Vec::new();
    };
    if a.slot().is_none() || b.slot().is_none() || a.parent().is_none() || a.parent() != b.parent()
    {
        return Vec::new();
    }
    let mut out: Vec<String> = [(thing, other), (other, thing)]
        .iter()
        .flat_map(|&(x, y)| {
            tree.links_at(x)
                .iter()
                .filter(move |e| e.other == y)
                .map(|e| tree.ty(e).as_str().to_owned())
        })
        .collect();
    out.sort();
    out.dedup();
    out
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
    /// (`crate::edit::plan`, `crate::edit::commit`: a world with no joining kinds), with no Soul in the world: each
    /// placed thing's id by its op name.
    fn planned(copy: &mut Replica, ground: Id, ops: Vec<Op>) -> Result<BTreeMap<u64, Id>, Refused> {
        let p = plan(checked(ops), copy, Some(ground))?;
        // Each commit mints in a scope of its own.
        static SCOPE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0x80);
        let scope = SCOPE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        commit(copy, &mut Minter::new(Scope([scope; 16])), &p, &[], 0).map(|c| c.names)
    }

    fn checked(ops: Vec<Op>) -> Checked {
        Checked {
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
        }
    }

    /// One thing of `f` placed on the open ground at `at` (mm) on a fresh [`world`]: its refusal, or none.
    fn one(
        at: [i64; 3],
        f: BTreeMap<u64, Value>,
    ) -> (Result<BTreeMap<u64, Id>, Refused>, Id, Id, Id) {
        let (mut copy, ground, table, crate_, kind) = world();
        let r = planned(
            &mut copy,
            ground,
            vec![place(1, &kind, Ref::Node(ground), None, at, f)],
        );
        (r, table, crate_, ground)
    }

    fn notice() -> BTreeMap<u64, Value> {
        fields(&[&[0, 0, 300, 25, 0, 0, 1800]], &[])
    }

    /// A refusal [`OVERLAPS`] naming `a` and `b`, the edit's own things by their op (`the edit's place 1`).
    fn names_both(r: Result<BTreeMap<u64, Id>, Refused>, a: &str, b: &str) {
        let r = r.expect_err("refused");
        assert_eq!(r.name, OVERLAPS, "{}", r.detail);
        assert!(
            r.detail
                .starts_with(&format!("{a} would stand through {b} at ")),
            "names {a} and {b}: {}",
            r.detail
        );
    }

    /// #8001: a notice placed through the table is refused `edit.overlaps-thing`, naming both, at the edit's op.
    #[test]
    fn a_notice_through_a_table_is_refused() {
        let (r, table, ..) = one([-30_000, 0, -30_000], notice());
        assert_eq!(r.as_ref().err().and_then(|r| r.op), Some(0), "at the place");
        names_both(r, "the edit's place 1", &show(table));
    }

    #[test]
    fn a_notice_beside_a_table_is_placed() {
        let (r, ..) = one([-30_000, 0, -32_000], notice());
        r.unwrap_or_else(|r| panic!("beside the table: {}: {}", r.name, r.detail));
    }

    /// A thing in the crate's slot is placed, though it stands inside the crate's box.
    #[test]
    fn a_thing_in_a_slot_is_placed() {
        let (mut copy, ground, _, crate_, kind) = world();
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
                small,
            )],
        )
        .unwrap_or_else(|r| panic!("in the crate's slot: {}: {}", r.name, r.detail));
    }

    /// The same box stood on the ground where the crate's slot is goes through the crate.
    #[test]
    fn a_thing_in_a_container_and_in_no_slot_is_refused() {
        let small = fields(&[&[0, 0, 100, 100, 0, 0, 300]], &[]);
        let (r, _, crate_, _) = one([-28_000, 100, -30_000], small);
        names_both(r, "the edit's place 1", &show(crate_));
    }

    /// #8001's assembly, which is no rack: a frame with two places, and two boards placed in them meeting through
    /// each other's ends at the middle, joined by a link of type `test:joint`.
    fn boards(joined: bool) -> (Replica, Id, Vec<Op>) {
        let (copy, ground, _, _, kind) = world();
        let frame = fields(&[], &[&[1, -500, 0, 0], &[2, 500, 0, 0]]);
        let board = || fields(&[&[0, 0, 600, 50, 0, 0, 60]], &[]);
        let mut ops = vec![
            place(
                1,
                &kind,
                Ref::Node(ground),
                None,
                [-34_000, 0, -30_000],
                frame,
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
        (copy, ground, ops)
    }

    /// Joined boards are set aside where the world's kinds declare their link's type as joining (`test:joint`), and
    /// only there: a world whose kinds declare none (the plain commit's) refuses them as it refuses unjoined boards,
    /// naming both.
    #[test]
    fn joined_parts_are_set_aside_only_by_a_joining_link_type() {
        let (copy, ground, ops) = boards(true);
        let p = plan(checked(ops), &copy, Some(ground)).expect("planned");
        assert_eq!(p.overlaps.len(), 1, "{:?}", p.overlaps);
        assert_eq!(p.overlaps[0].links, ["test:joint"]);
        assert_eq!(refused(&p.overlaps, |t| t == "test:joint"), None, "joined");
        assert!(
            refused(&p.overlaps, |t| t == "test:other").is_some(),
            "another type joins"
        );
        let (mut copy, ground, ops) = boards(true);
        names_both(
            planned(&mut copy, ground, ops),
            "the edit's place 2",
            "the edit's place 3",
        );
    }

    #[test]
    fn a_shared_type_exempts_only_its_declared_pair_and_searches_the_other() {
        let (mut copy, ground, _, _, a) = world();
        let name = plain(a.as_str());
        let b = copy
            .header()
            .kinds
            .iter()
            .find(|k| plain(k.as_str()) != name)
            .unwrap()
            .clone();
        let other = plain(b.as_str());
        // Give two admitted kinds a joint declaration for this test, using the deck fixtures.
        let entry = |src: &str| {
            src.replace("mars:test_sheet", name)
                .replace("mars:test_joist", other)
        };
        let entries = crate::structure::entries_of(&[
            (
                name.into(),
                entry(include_str!("../../structure/fixtures/test_sheet.json")),
            ),
            (
                other.into(),
                entry(include_str!("../../structure/fixtures/test_joist.json")),
            ),
        ]);
        let s = crate::structure::Structure::from_entries(&entries);
        let ty = s.joint_type(name, other).unwrap();
        let frame = fields(&[], &[&[1, -500, 0, 0], &[2, 500, 0, 0], &[3, 1500, 0, 0]]);
        let board = |i, k| {
            place(
                i,
                k,
                Ref::New(1),
                Some(i - 1),
                [0, 0, 0],
                fields(&[&[0, 0, 600, 50, 0, 0, 60]], &[]),
            )
        };
        let link = |name, x, y| Op::Link {
            name,
            ty: Name::new(ty).unwrap(),
            ends: [Ref::New(x), Ref::New(y)],
            owner: End::First,
            field: 0,
            row: vec![],
            door: None,
            bare: true,
        };
        let ops = vec![
            plain_place(1, &a, ground, [-34_000, 0, -30_000], frame),
            board(2, &a),
            board(3, &b),
            board(4, &b),
            link(5, 2, 3),
            link(6, 3, 4),
        ];
        let p = plan(checked(ops), &copy, Some(ground)).unwrap();
        assert_eq!(p.overlaps.len(), 2);
        assert!(p.overlaps[0].joined_in(&s));
        assert!(!p.overlaps[1].joined_in(&s));
        assert!(p.overlaps[1].free.is_some());
        let mut m = Minter::new(Scope([0xd2; 16]));
        names_both(
            crate::edit::commit_guarded(&mut copy, &mut m, &p, &[], 0, &s).map(|c| c.names),
            "the edit's place 3",
            "the edit's place 4",
        );
    }

    #[test]
    fn unjoined_boards_through_each_other_are_refused() {
        let (mut copy, ground, ops) = boards(false);
        names_both(
            planned(&mut copy, ground, ops),
            "the edit's place 2",
            "the edit's place 3",
        );
    }

    /// A table of four legs and no box for its top (the ground puts its box under the top, `scene::under_top`), 1 m
    /// square and 750 mm high, at (-36, -30) m, placed on a fresh [`world`]: the copy, its ground, its id and the kind.
    fn legs_table() -> (Replica, Id, Id, Name) {
        let (mut copy, ground, _, _, kind) = world();
        let names = planned(
            &mut copy,
            ground,
            vec![place(
                1,
                &kind,
                Ref::Node(ground),
                None,
                [-36_000, 0, -30_000],
                legs(),
            )],
        )
        .unwrap_or_else(|r| panic!("the table: {}: {}", r.name, r.detail));
        (copy, ground, names[&1], kind)
    }

    fn legs() -> BTreeMap<u64, Value> {
        fields(
            &[
                &[-450, -450, 50, 50, 0, 0, 750],
                &[450, -450, 50, 50, 0, 0, 750],
                &[450, 450, 50, 50, 0, 0, 750],
                &[-450, 450, 50, 50, 0, 0, 750],
            ],
            &[],
        )
    }

    fn on_legs(at: [i64; 3], f: BTreeMap<u64, Value>) -> (Result<BTreeMap<u64, Id>, Refused>, Id) {
        let (mut copy, ground, table, kind) = legs_table();
        let r = planned(
            &mut copy,
            ground,
            vec![place(1, &kind, Ref::Node(ground), None, at, f)],
        );
        (r, table)
    }

    /// A notice stood between a legs-only table's legs goes through its top, which is no box of its own.
    #[test]
    fn a_notice_between_a_tables_legs_is_refused() {
        let (r, table) = on_legs([-36_000, 0, -30_000], notice());
        names_both(r, "the edit's place 1", &show(table));
    }

    /// A small thing on its top touches it; one wholly under it is clear of it.
    #[test]
    fn a_small_thing_on_a_legs_only_top_and_a_box_under_it_are_placed() {
        let small = || fields(&[&[0, 0, 50, 50, 0, 0, 100]], &[]);
        on_legs([-36_000, 750, -30_000], small())
            .0
            .unwrap_or_else(|r| panic!("on the top: {}: {}", r.name, r.detail));
        on_legs(
            [-36_000, 0, -30_000],
            fields(&[&[0, 0, 200, 200, 0, 0, 300]], &[]),
        )
        .0
        .unwrap_or_else(|r| panic!("under the top: {}: {}", r.name, r.detail));
    }

    /// The other way: a legs-only table placed over a notice that stands already goes through it with its top.
    #[test]
    fn a_legs_only_table_over_a_notice_is_refused() {
        let (mut copy, ground, _, _, kind) = world();
        let names = planned(
            &mut copy,
            ground,
            vec![place(
                1,
                &kind,
                Ref::Node(ground),
                None,
                [-36_000, 0, -30_000],
                notice(),
            )],
        )
        .unwrap_or_else(|r| panic!("the notice: {}: {}", r.name, r.detail));
        let r = planned(
            &mut copy,
            ground,
            vec![place(
                1,
                &kind,
                Ref::Node(ground),
                None,
                [-36_000, 0, -30_000],
                legs(),
            )],
        );
        names_both(r, "the edit's place 1", &show(names[&1]));
    }

    fn plain_place(
        name: u64,
        kind: &Name,
        ground: Id,
        at: [i64; 3],
        f: BTreeMap<u64, Value>,
    ) -> Op {
        place(name, kind, Ref::Node(ground), None, at, f)
    }

    /// Node `id` moved to `at` (mm) on its parent.
    fn moved(id: Id, at: [i64; 3]) -> Op {
        Op::Move {
            node: Ref::Node(id),
            at: Spot {
                slot: None,
                position: Vec3::new(at[0] * 1000, at[1] * 1000, at[2] * 1000),
                orientation: Quat::IDENTITY,
                support: Support::None,
            },
        }
    }

    /// A parent and its child are never judged against each other, in a slot or not; two children of one parent that
    /// stand in no slots are.
    #[test]
    fn a_child_in_no_slot_is_placed_in_its_parent_and_not_in_its_sibling() {
        let (mut copy, ground, table, _, kind) = world();
        let small = || fields(&[&[0, 0, 100, 100, 0, 0, 300]], &[]);
        let child = |n, parent, at| place(n, &kind, parent, None, at, small());
        // In the table's own box, and one more in the child's, its grandparent the table.
        planned(
            &mut copy,
            ground,
            vec![
                child(1, Ref::Node(table), [0, 200, 0]),
                child(2, Ref::New(1), [0, 0, 0]),
            ],
        )
        .unwrap_or_else(|r| panic!("in its parent: {}: {}", r.name, r.detail));
        let r = planned(
            &mut copy,
            ground,
            vec![
                child(1, Ref::Node(table), [300, 200, 0]),
                child(2, Ref::Node(table), [350, 200, 0]),
            ],
        );
        names_both(r, "the edit's place 1", "the edit's place 2");
    }

    /// A thing under 5 cm tall is no solid here, whichever of the two is new; one 5 cm tall is, and so is a low box
    /// of a tall thing.
    #[test]
    fn a_low_thing_is_no_solid() {
        let area = |high| fields(&[&[0, 0, 3000, 3000, 0, 0, high]], &[]);
        one([-30_000, 0, -30_000], area(49))
            .0
            .unwrap_or_else(|r| panic!("a low area: {}: {}", r.name, r.detail));
        let (r, table, ..) = one([-31_500, 0, -30_000], area(50));
        names_both(r, "the edit's place 1", &show(table));
        let post_on_a_plate = fields(
            &[&[0, 0, 600, 600, 0, 0, 40], &[-550, 0, 20, 20, 0, 0, 900]],
            &[],
        );
        let (r, table, ..) = one([-31_000, 0, -30_000], post_on_a_plate);
        names_both(r, "the edit's place 1", &show(table));
        // A notice stood on an area that is there already.
        let (mut copy, ground, _, _, kind) = world();
        let at = [-36_000, 0, -30_000];
        for (f, what) in [(area(49), "the area"), (notice(), "the notice on it")] {
            planned(
                &mut copy,
                ground,
                vec![plain_place(1, &kind, ground, at, f)],
            )
            .unwrap_or_else(|r| panic!("{what}: {}: {}", r.name, r.detail));
        }
    }

    /// An edit is judged on its final state: the table and the crate take each other's places in one edit, though
    /// either move alone stands the one through the other.
    #[test]
    fn two_things_change_places_in_one_edit() {
        let (mut copy, ground, table, crate_, _) = world();
        let (t, c) = ([-28_000, 0, -30_000], [-30_000, 0, -30_000]);
        let r = planned(&mut copy, ground, vec![moved(table, t)]);
        assert_eq!(r.as_ref().err().and_then(|r| r.op), Some(0), "at the move");
        names_both(r, &show(table), &show(crate_));
        planned(&mut copy, ground, vec![moved(table, t), moved(crate_, c)])
            .unwrap_or_else(|r| panic!("changed places: {}: {}", r.name, r.detail));
    }

    /// A pair that stood through each other before the edit is not refused when one is moved and still does; the same
    /// move through a thing it was clear of is.
    #[test]
    fn an_overlap_from_before_the_edit_is_not_refused() {
        let (mut copy, ground, table, crate_, kind) = world();
        // A box placed inside the table as its child, and beside it on the ground: a pair that stood before is made by
        // writing it past the check, as an imported world holds it.
        let p = plan(
            checked(vec![plain_place(
                1,
                &kind,
                ground,
                [-30_400, 0, -30_000],
                notice(),
            )]),
            &copy,
            None,
        )
        .expect("planned with no open ground to judge on");
        let id = commit(&mut copy, &mut Minter::new(Scope([0x70; 16])), &p, &[], 0)
            .unwrap_or_else(|r| panic!("{}: {}", r.name, r.detail))
            .names[&1];
        planned(&mut copy, ground, vec![moved(id, [-30_300, 0, -30_000])])
            .unwrap_or_else(|r| panic!("still through the table: {}: {}", r.name, r.detail));
        let r = planned(&mut copy, ground, vec![moved(id, [-28_000, 0, -30_000])]);
        names_both(r, &show(id), &show(crate_));
        // The other of the two may be moved too.
        planned(&mut copy, ground, vec![moved(table, [-30_100, 0, -30_000])])
            .unwrap_or_else(|r| panic!("the table moved: {}: {}", r.name, r.detail));
    }

    /// The refusal names a spot near by where the same thing is then placed, and fits an answer's detail.
    #[test]
    fn the_free_spot_named_is_free() {
        let (mut copy, ground, _, _, kind) = world();
        let at = [-30_000, 0, -30_000];
        let ops = |at| vec![plain_place(1, &kind, ground, at, notice())];
        let p = plan(checked(ops(at)), &copy, Some(ground)).expect("planned");
        let spot = p.overlaps[0].free.as_ref().expect("a free spot").at;
        let r = planned(&mut copy, ground, ops(at)).expect_err("refused");
        let m = |v: i64| format!("{:.2}", v as f64 / 1e6);
        assert!(
            r.detail.ends_with(&format!(
                "; free spot: ({}, {}, {}) m",
                m(spot[0]),
                m(spot[1]),
                m(spot[2])
            )),
            "{}",
            r.detail
        );
        assert_eq!(
            replica::intents::answer_detail(&r.detail).as_deref(),
            Some(r.detail.as_str()),
            "the answer carries it whole"
        );
        // The table reaches 0.5 m and the notice 25 mm from their middles along z.
        assert_eq!(spot, [-30 * M, 0, -29_400_000], "the nearest way out");
        planned(&mut copy, ground, ops(spot.map(|v| v / 1000)))
            .unwrap_or_else(|r| panic!("at the free spot: {}: {}", r.name, r.detail));
    }

    /// In a turned parent the free spot is in that parent's frame, named, as the edit that uses it gives it.
    #[test]
    fn a_free_spot_in_a_turned_parent_is_in_its_frame() {
        let (mut copy, ground, _, _, kind) = world();
        let small = || fields(&[&[0, 0, 200, 100, 0, 0, 300]], &[]);
        // A room with no box of its own, turned by an eighth of a turn, with one thing in it.
        let mut room = plain_place(1, &kind, ground, [-36_000, 0, -30_000], fields(&[], &[]));
        let Op::Place { at, .. } = &mut room else {
            unreachable!()
        };
        at.orientation = Quat::from_yaw_mdeg(45_000).expect("a turn");
        let inside = |n, parent, at| place(n, &kind, parent, None, at, small());
        let names = planned(
            &mut copy,
            ground,
            vec![room, inside(2, Ref::New(1), [1_000, 0, 0])],
        )
        .unwrap_or_else(|r| panic!("the room: {}: {}", r.name, r.detail));
        let room = Ref::Node(names[&1]);
        let ops = |at| vec![inside(1, room, at)];
        let p = plan(checked(ops([1_000, 0, 50])), &copy, Some(ground)).expect("planned");
        let free = p.overlaps[0].free.clone().expect("a free spot");
        assert_eq!(free.parent, Some(names[&1]), "in the room");
        let r = planned(&mut copy, ground, ops([1_000, 0, 50])).expect_err("refused");
        assert!(
            r.detail.ends_with(&format!(" m in {}", show(names[&1]))),
            "{}",
            r.detail
        );
        planned(&mut copy, ground, ops(free.at.map(|v| v / 1000)))
            .unwrap_or_else(|r| panic!("at the free spot: {}: {}", r.name, r.detail));
    }

    /// A post 2.4 m tall laid on the ground by a quarter turn about +z lies along -x: a notice placed across its far
    /// end, 2.3 m from its origin, goes through it, though the post's rows reach only 50 mm from it on the level.
    #[test]
    fn a_thing_across_the_far_end_of_a_lying_post_is_refused() {
        let (mut copy, ground, _, _, kind) = world();
        let [w, _, y, _] = Quat::from_yaw_mdeg(90_000).unwrap().parts();
        let mut post = plain_place(
            1,
            &kind,
            ground,
            [-40_000, 100, -34_000],
            fields(&[&[0, 0, 50, 50, 0, 0, 2400]], &[]),
        );
        let Op::Place { at, .. } = &mut post else {
            unreachable!()
        };
        at.orientation = Quat::new(w, 0, 0, y).expect("a quarter turn about +z");
        let names = planned(&mut copy, ground, vec![post])
            .unwrap_or_else(|r| panic!("the post: {}: {}", r.name, r.detail));
        let r = planned(
            &mut copy,
            ground,
            vec![plain_place(
                1,
                &kind,
                ground,
                [-42_300, 0, -34_000],
                notice(),
            )],
        );
        names_both(r, "the edit's place 1", &show(names[&1]));
    }

    /// The review's three parts: two parts joined by a joint through each other, and a third through one of them,
    /// linked to it by a type that joins nothing. The pair refused is the linked, unjoined one, and its free spot is
    /// one a search found.
    #[test]
    fn the_pair_refused_behind_a_joined_pair_was_searched() {
        let (copy, ground, _, _, kind) = world();
        let frame = fields(&[], &[&[1, -500, 0, 0], &[2, 500, 0, 0], &[3, 1500, 0, 0]]);
        let board = || fields(&[&[0, 0, 600, 50, 0, 0, 60]], &[]);
        let link = |name, ty: &str, a, b| Op::Link {
            name,
            ty: Name::new(ty).unwrap(),
            ends: [Ref::New(a), Ref::New(b)],
            owner: End::First,
            field: 0,
            row: Vec::new(),
            door: None,
            bare: true,
        };
        let ops = vec![
            plain_place(1, &kind, ground, [-34_000, 0, -30_000], frame),
            place(2, &kind, Ref::New(1), Some(1), [0, 0, 0], board()),
            place(3, &kind, Ref::New(1), Some(2), [0, 0, 0], board()),
            place(4, &kind, Ref::New(1), Some(3), [0, 0, 0], board()),
            link(5, "test:joint", 2, 3),
            link(6, "test:other", 3, 4),
        ];
        let p = plan(checked(ops), &copy, Some(ground)).expect("planned");
        assert_eq!(p.overlaps.len(), 2, "{:?}", p.overlaps);
        let o = refused(&p.overlaps, |t| t == "test:joint").expect("one refused");
        assert_eq!(o.links, ["test:other"], "the unjoined pair");
        assert!(!o.stopped, "searched to its end");
        // Before, only the first linked pair (the joined one) was searched, and this one read "no free spot".
        assert!(
            o.free.is_some(),
            "a free spot from its own search: {}",
            o.text()
        );
        assert!(o.text().contains("; free spot"), "{}", o.text());
    }

    /// A search that reached its cap says so, never that there is no spot.
    #[test]
    fn a_search_stopped_at_its_cap_says_so() {
        let id = |n| Id::new(Scope([0xa1; 16]), n).unwrap();
        let mut o = Overlap {
            thing: id(1),
            other: id(2),
            at: [0, 0, 0],
            links: Vec::new(),
            kinds: None,
            free: None,
            stopped: true,
        };
        assert!(
            o.text().ends_with(&format!(
                "; the search for a free spot stopped after {SEARCH_TESTS} box tests"
            )),
            "{}",
            o.text()
        );
        o.stopped = false;
        assert!(
            o.text().ends_with("; no free spot within 5 m"),
            "{}",
            o.text()
        );
    }

    /// A part of `changes` by the world, each in an effect of its own node's (the ground's for a node it makes).
    fn part_of(copy: &Replica, ground: Id, changes: Vec<Change>) -> Part {
        let next = copy.tree().to_state().next;
        let effects = changes
            .into_iter()
            .enumerate()
            .map(|(i, change)| {
                let node = match &change {
                    Change::Reparent { node, .. } => *node,
                    _ => ground,
                };
                Effect {
                    envelope: Envelope {
                        sequence: next + i as u64,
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
                .to_value()
            })
            .collect();
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(copy.header().hash().to_bytes())),
            (2, Value::Array(effects)),
        ])))
        .unwrap();
        Part::read(&bytes).unwrap()
    }

    /// #8463: a change the open ground takes only in its tiles reads again under it only what the change names, and
    /// finds what reading every thing again finds: a crate moved through the table with the tiles, a thing made
    /// through it, a thing made far off, and the tiles alone. A ground changed in another field is read whole.
    #[test]
    fn a_ground_changed_only_in_its_tiles_finds_what_reading_every_thing_finds() {
        let (copy, ground, table, crate_, kind) = world();
        let tiles = || Change::Set {
            node: ground,
            field: F_TILES,
            to: Value::Array(Vec::new()),
            by: None,
        };
        let on_ground = |x: i64| Pose {
            frame: Frame {
                node: ground,
                slot: None,
            },
            position: Vec3::new(x, 0, -30 * M),
            orientation: Quat::IDENTITY,
            support: Support::None,
        };
        let made = |n: u64, x: i64| Change::Create {
            node: Id::new(Scope([0xd1; 16]), n).unwrap(),
            kind: kind.clone(),
            pose: on_ground(x),
            audience: Audience::Everyone,
            fields: fields(&[&[0, 0, 300, 300, 0, 0, 900]], &[]),
        };
        let moved = Change::Reparent {
            node: crate_,
            from: Frame {
                node: ground,
                slot: None,
            },
            pose: on_ground(-30 * M + 200_000),
        };
        let cases: Vec<(&str, Vec<Change>, usize)> = vec![
            ("the crate moved through the table", vec![tiles(), moved], 1),
            (
                "a thing made through the table",
                vec![tiles(), made(1, -30 * M)],
                1,
            ),
            ("a thing made far off", vec![tiles(), made(2, 20 * M)], 0),
            ("the tiles alone", vec![tiles()], 0),
        ];
        for (what, changes, n) in cases {
            let part = part_of(&copy, ground, changes);
            let mut after = copy.tree().frozen();
            after.apply(copy.header(), &part).unwrap();
            assert!(
                untouched(copy.tree(), &after, ground, &part).is_some(),
                "{what}: read in part"
            );
            let fast = overlaps(copy.tree(), copy.header(), ground, &part).unwrap();
            let whole = overlaps_read(copy.tree(), copy.header(), ground, &part, false).unwrap();
            assert_eq!(fast, whole, "{what}: the same overlaps");
            assert_eq!(fast.len(), n, "{what}: {fast:?}");
            if n > 0 {
                assert!(
                    fast.iter().all(|o| o.other == table || o.thing == table),
                    "{what}: through the table"
                );
            }
        }
        // A ground changed in another field than its tiles is read whole.
        let outline = Change::Set {
            node: ground,
            field: crate::ground::scene::F_OUTLINE,
            to: Value::Array(Vec::new()),
            by: None,
        };
        let part = part_of(&copy, ground, vec![tiles(), outline]);
        let mut after = copy.tree().frozen();
        after.apply(copy.header(), &part).unwrap();
        assert!(untouched(copy.tree(), &after, ground, &part).is_none());
    }
}
