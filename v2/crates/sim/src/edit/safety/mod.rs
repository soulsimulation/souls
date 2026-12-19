//! The safety rule (Engine v2 G2, #2761): a change that would bury a Soul's body, change what it is using, or leave it
//! no way out is refused before it commits, naming the Soul (`replica::edit::Unsafe`). One function for every caller:
//! a creator's edit, a thing a Soul sets down (E4), a form's effect that can close a way, such as a lock or a shut
//! door (E16), and an undo. Each hands it the would-be change as the part it would commit; none writes a second.
//!
//! - **Two steps.** [`guard`] runs off the clock thread, on the frozen copy: it applies the part to a copy of the
//!   tree, cuts the ground and route map on both sides of it (N3, N4, N5) and keeps what the verdict needs. Then
//!   [`Guard::judge`] gives the verdict for bodies as they stand: on the copy's bodies when the change is checked, and
//!   again on the tick it commits, against the bodies as they are then, so a Soul that walked in after the check
//!   still refuses it. Judging is lookups only (a spot on each map per body). A held place's rise is searched over the
//!   few metres round it, once for each side: before the change, kept by the map ([`crate::routes::Map`]); after it, by
//!   the guard, so the commit tick reads what the check found. Only a body that took its place in between is searched
//!   for on the tick. No ground is cut on the tick.
//! - **Only what a change can affect** (G2b, #3488). In a zone with a town, [`guard_on`] takes the map before the
//!   change from the town and cuts again only the squares and floors G3b's rebuild cuts again; [`guard`] cuts the
//!   whole world on both sides and is the reference its verdicts are compared with.
//! - **Bury** (`edit.would-bury`): a standing body on ground before the change (within [`AT_EDGE`]) and on none after
//!   it: at its exact point, as the mover holds it, when it stood there before ([`crate::routes::Map::spot_exact`],
//!   #6708), else within [`AT_EDGE`]. The would-be ground is cut with every box grown by the body's radius and margin
//!   (N3), so a new or moved solid whose grown footprint holds the body, a floor shrunk or moved from under it, or its
//!   node removed, all bury it.
//! - **In use** (`edit.in-use`): the change removes, moves or sets a thing a body is using: the thing whose slot its
//!   pose is in (what it sits or lies in), a surface other than its own floor that supports it (a perch: a counter, a
//!   table, a stair), or a thing in one of its body's slots (in its hand: a child of the slot, not a link). Removing or
//!   moving an ancestor touches the thing too. A Soul's own change may move what it holds (setting it down). Setting what
//!   changes only how a thing looks or is named ([`replica::fields::sets_appearance`]: its title, other names,
//!   description, uses, tint) touches nothing (#6905, #7607): it never changes its shape, place or supports.
//! - **Cut off** (`edit.would-cut-off`): N10's meaning of a way out (`crate::ground::exits`: a doorway that still
//!   passes a centre, another usable link's end, the open ground going on) followed piece to piece through N5's map
//!   for the body's own abilities ([`crate::routes::Map::parts`], a door counted as needing hands): a body has a way
//!   out when its part of the map holds the open ground at large, the part with the most open ground. A body that
//!   had one before the change and has none after it is cut off. The part, not the piece, is what is judged: a room
//!   whose door opens on a corridor whose last door is blocked passes N10's check of the body's own piece
//!   (`tests.rs`), and so would a long thin pen whose pieces each reach a square's line.
//! - **Who is judged.** Every body handed in, in the order given, at most one failure each (in use first, then bury,
//!   then cut off); nothing stops at a count.
//! - **Seated, lying or held standing in a place** (#3280, #8000): a body in a slot is judged for what it uses, and
//!   then for being shut in. One the world's seats hold ([`Who::rise`]) is judged by its own rise: the world's rule
//!   itself ([`crate::slots::find_rise`]: the step off, the climb down its holds, the climb out), asked of each side's
//!   ground with no other body in the way. It is cut off when it had a rise before the change and has none after it, or
//!   when its rise ended on ground with a way out and now ends on ground with none (walled in), named with the thing
//!   whose place it holds. One with no rise before the change is not cut off by it. One read off the tree stands up
//!   onto the ground nearest the thing it is in (within [`REACH`], at the thing's height on its floor or the open
//!   ground), and is cut off when that ground had a way out before the change and has none after it, or there is no
//!   ground left there to stand up onto.
//! - **What it sits or lies in, filled** (as today's game refuses it, `body.in-use`): a seated or lying body whose
//!   ground to stand up onto keeps its way out is still refused `edit.in-use` when a box the change newly stands
//!   (placed, moved or reshaped: a crate, a wall row) meets the body where it sits: within its radius of its slot's
//!   point, from the slot up to [`SEATED`] above it. A body shut in by the change is named cut off first (#3280).
//! - **Partway across a link** (#3280): a body crossing a doorway, stair, ramp or ladder ([`Who::crossing`]) runs the
//!   crossing to an end. A change that removes the link or newly blocks it (its passage filled, an end covered)
//!   buries the body in it; one that leaves neither end's piece with a way out cuts it off.
//! - **A zone with no open ground** (`ground` none): no ground is cut, so only what a body uses is judged.
//!
//! - **Other body classes** (S12): [`guard_for`] cuts the whole world for a class on both sides;
//!   [`guard_kept_classes`] judges each class the town prepared on its own kept map, with what the same rebuild cut
//!   again for it (#6285), as [`guard_on`] does the standard class, with the same verdicts.
//!
//! Not here: moving a Soul aside, today's same-batch repair of blocked approaches to empty places to sit, who may pass
//! a door (F6).

#[cfg(test)]
mod tests;

mod overlap;
pub use overlap::{Free, LOW, OVERLAPS, Overlap, SPOT_REACH, TOUCH, overlaps, refused};
#[cfg(test)]
pub(crate) use overlap::{overlaps_read, reads_in_part};

use crate::activity::carry::grips::{F_GRIPS, Holds, RELEASED};
use crate::ground::Solid;
use crate::ground::Versions;
use crate::ground::scene::{Terrain, slot_points, solids_under, within, xform_to};
use crate::links::{Building, Link};
use crate::routes::{ALL, GroundIn, Map, Mask, SWIM, Spot, WADE};
use crate::slots::{CLIMB_BOUND, Footing, Rise, find_rise, rise_bound};
use crate::walk::town::{Basis, Fresh, Rebuilt, Town};
use replica::edit::{BURIES, CUTS_OFF, IN_USE, Unsafe, Use};
use replica::effects::{Actor, Body, Change, Header, Part, TransferRec};
use replica::ids::Id;
use replica::kinds::sizes::{Build, Size};
use replica::pose::{Pose, Support, Vec3};
use replica::tree::{Handle, Tree};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};

/// How far a body may stand off its piece and still be on it, mm (as a route's start, `crate::walk::town`).
const AT_EDGE: i64 = 20;
/// How far from the thing it sits or lies in a body may stand up onto the ground, mm: half the width of a thing to lie
/// in and a body's radius, with room to spare.
pub const REACH: i64 = 1_200;
/// How high above its slot's point a seated or lying body reaches, mm: a new box that meets this span over the slot
/// fills what it sits or lies in.
pub const SEATED: i64 = 1_000;
/// How far from a box the change newly stands a thing's origin may lie and still have its free places' stand points
/// judged, mm (#8544): a stand point lies within about a metre of its thing, and a box covers or closes off ground
/// within a body's width of it. Bounds the work: only the things near the change are read.
pub const FREE_NEAR: i64 = 2_500;

/// A Soul's body as the rule judges it: the Soul, its body's node, its pose, its abilities (N5's bits), and the link
/// it is partway across, if it is crossing one.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Who {
    pub soul: Id,
    pub body: Id,
    pub pose: Pose,
    pub has: Mask,
    pub crossing: Option<Id>,
    /// Where it would rise from, for a body held in a place as the world's seats hold it (#8000): its place is judged
    /// by that rise. None for a body in no place, or one read off the tree, judged as before.
    pub rise: Option<Arc<Rise>>,
}

/// The ground on one side of the change: the route map, each ability mask's parts, each mask's part with the most
/// open ground, and each link's blocking and the pieces its ends lie on.
struct Side {
    map: Map,
    tops: Tops,
    parts: Vec<Vec<u32>>,
    main: Vec<Option<u32>>,
    links: BTreeMap<Id, (Option<&'static str>, Vec<u32>)>,
}

/// Both sides of the change, and where each thing stands before it: its floor or the open ground, and its origin
/// there (µm).
struct Sides {
    before: Side,
    after: Side,
    places: BTreeMap<Id, (Id, Vec3)>,
    /// Each slot (its thing and number) a box the change newly stands meets where a body sits or lies in it.
    filled: BTreeSet<(Id, u64)>,
    /// Where the rise of each held body judged ends after the change: found once, when the change is checked, and read
    /// again on its commit tick.
    rises: Rises,
    /// The things whose origin lies within [`FREE_NEAR`] of a box the change newly stands (#8544): the ones whose free
    /// places' stand points are judged ([`Guard::stand_blocked`]).
    near: BTreeSet<Id>,
}

/// The height a body on the open ground stands at, none on flat ground (`crate::walk::town::Basis::tops`).
type Tops = Option<Arc<Terrain>>;

/// Where each held body's rise ends on one ground, found on first need (#8000): by its seat, the point it is held at and
/// its abilities, with the rise it was found for (a body held there by another rise is asked again).
#[derive(Default)]
pub(crate) struct Rises(Mutex<Kept>);

type Kept = BTreeMap<(Id, u64, [i64; 2], Mask), (Arc<Rise>, Option<End>)>;

/// Where a rise ends: whether the body has a way out from there.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct End {
    pub(crate) to: Vec3,
    out: bool,
}

/// The most rises one ground keeps: a seat on something that moves asks from a new point each time.
const RISES_KEPT: usize = 4_096;

impl Rises {
    /// Where the rise `r` of a body with abilities `has` ends: `find`'s answer, which must follow from this ground, the
    /// rise and the abilities alone. `find` runs with nothing locked.
    fn end(&self, r: &Arc<Rise>, has: Mask, find: impl FnOnce() -> Option<End>) -> Option<End> {
        let at = r.here.point;
        let key = (r.here.thing, r.here.place.slot, [at.x, at.z], has & ALL);
        let kept = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let known = kept().get(&key).filter(|(k, _)| k == r).map(|&(_, e)| e);
        if let Some(end) = known {
            return end;
        }
        let end = find();
        let mut all = kept();
        if all.len() >= RISES_KEPT {
            all.clear();
        }
        all.insert(key, (Arc::clone(r), end));
        end
    }
}

/// One side's ground as a held body's rise asks it ([`Footing`]), read off its route map near the place: the same ground
/// the world's surfaces hold (`Map::spot_exact`), at the same heights.
struct OnSide<'a> {
    side: &'a Side,
    ground: GroundIn,
    node: Id,
    tops: Option<&'a Terrain>,
    build: Build,
    has: Mask,
}

impl Footing for OnSide<'_> {
    fn stand(&self, p: Vec3) -> Option<Vec3> {
        let (_, y) = self.ground.at([p.x, p.z])?;
        let y = self.tops.and_then(|t| t.height_at(p.x, p.z)).unwrap_or(y);
        Some(Vec3::new(p.x, y + self.build.hover_mm * 1000, p.z))
    }

    fn holds(&self, p: Vec3) -> bool {
        self.ground.at([p.x, p.z]).is_some()
    }

    fn wet(&self, p: Vec3) -> bool {
        let map = &self.side.map;
        self.ground.water
            && map
                .spot_for(self.node, p, WADE | SWIM)
                .is_some_and(|s| map.piece(s.piece).ground != crate::gaits::Ground::Dry)
    }

    /// Ground with no way out, as the rule judges a standing body's.
    fn sealed(&self, p: Vec3) -> bool {
        let at = self.ground.at([p.x, p.z]);
        at.is_some_and(|(q, _)| !self.side.out_piece(q, self.has))
    }
}

impl Side {
    /// Where the rise `r` of a body with abilities `has` ends on this side, by the world's own rule ([`find_rise`]) with no
    /// other body in its way: bodies move on, the ground does not. None: it has no way out of its place.
    fn rise_end(&self, r: &Rise, has: Mask) -> Option<End> {
        let (node, here) = (r.here.floor, r.here.point);
        let stand = r.from.stand().ok()?;
        // All a rise asks lies within its bound of the stand point or a climb out of the place, on the lines between.
        let far = CLIMB_BOUND + 2 * rise_bound(r.build);
        let around = [
            here.x.min(stand.x) - far,
            here.z.min(stand.z) - far,
            here.x.max(stand.x) + far,
            here.z.max(stand.z) + far,
        ];
        let on = OnSide {
            side: self,
            ground: self.map.ground_in(node, around),
            node,
            tops: self.tops.as_deref().filter(|_| !self.map.is_floor(node)),
            build: r.build,
            has,
        };
        let to = find_rise(&on, r, &|_| false, None).ok()??.to();
        Some(End {
            to,
            out: !on.sealed(to),
        })
    }
}

/// Twice a piece's area, mm².
fn area2(map: &Map, q: u32) -> i128 {
    let pc = map.piece(q);
    pc.triangles
        .iter()
        .map(|t| {
            let v = |k: usize| pc.vertices[t[k] as usize].map(i128::from);
            let (a, b, c) = (v(0), v(1), v(2));
            ((b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0])).abs()
        })
        .sum()
}

impl Side {
    fn of(map: Map, tops: Tops) -> Side {
        let n = map.counts().0;
        // Each piece of the open ground with its area.
        let open: Vec<(usize, i128)> = (0..n)
            .filter(|&q| map.patch_of(q as u32).square.is_some())
            .map(|q| (q, area2(&map, q as u32)))
            .filter(|&(_, a)| a > 0)
            .collect();
        let (mut parts, mut main) = (Vec::new(), Vec::new());
        let mut sum = vec![0i128; n];
        for has in 0..=ALL {
            let p = map.parts(has);
            sum.fill(0);
            for &(q, a) in &open {
                sum[p[q] as usize] += a;
            }
            main.push(
                (0..n as u32)
                    .filter(|&r| sum[r as usize] > 0)
                    .max_by_key(|&r| (sum[r as usize], Reverse(r))),
            );
            parts.push(p);
        }
        let links = map
            .links()
            .iter()
            .zip(map.link_pieces())
            .map(|(l, pieces)| (l.id, (l.blocked, pieces)))
            .collect();
        Side {
            map,
            tops,
            parts,
            main,
            links,
        }
    }

    /// Whether a body on `spot` with abilities `has` is in the part with the most open ground.
    fn out(&self, spot: Spot, has: Mask) -> bool {
        self.out_piece(spot.piece, has)
    }

    fn out_piece(&self, piece: u32, has: Mask) -> bool {
        let m = usize::from(has & ALL);
        self.main[m] == Some(self.parts[m][piece as usize])
    }
}

/// Where each node under a floor or the open ground stands: the nearest such ancestor and the node's origin in its
/// frame (µm).
fn places(tree: &Tree, root: Id, ground: Id, map: &Map) -> BTreeMap<Id, (Id, Vec3)> {
    let mut out = BTreeMap::new();
    let mut stack: Vec<(Handle, Option<(Id, Handle)>)> =
        tree.handle(root).into_iter().map(|h| (h, None)).collect();
    while let Some((h, on)) = stack.pop() {
        let Some(n) = tree.node(h) else { continue };
        let id = n.id();
        let on = if id == ground || map.is_floor(id) {
            Some((id, h))
        } else {
            if let Some((p, ph)) = on
                && let Ok(at) = xform_to(tree, h, ph).and_then(|x| x.point(Vec3::ZERO))
            {
                out.insert(id, (p, at));
            }
            on
        };
        stack.extend(tree.children(h).unwrap_or(&[]).iter().map(|&c| (c, on)));
    }
    out
}

/// What [`guard`] keeps of a change for its verdict, read from both sides of it.
pub struct Guard {
    /// None in a zone with no open ground.
    sides: Option<Sides>,
    /// Nodes the change removes, each removed node's subtree whole.
    removed: BTreeSet<Id>,
    /// Nodes it removes, moves (subtrees whole) or sets.
    touched: BTreeSet<Id>,
    /// Of those, the ones in a slot, by the node whose slot holds them.
    held: BTreeMap<Id, Vec<Id>>,
    /// The Souls the change is made by: what each holds is its own to move.
    by: BTreeSet<Id>,
}

/// Each node of the subtree at `id` in `tree`, added to `out`.
fn subtree(tree: &Tree, id: Id, out: &mut BTreeSet<Id>) {
    let mut stack: Vec<_> = tree.handle(id).into_iter().collect();
    while let Some(h) = stack.pop() {
        if let Some(n) = tree.node(h) {
            out.insert(n.id());
        }
        stack.extend(tree.children(h).unwrap_or(&[]).iter().copied());
    }
}

/// Off the clock thread: the guard for the would-be change `part` on `before` (the frozen copy's tree; `header` is the
/// zone's, `ground` its open ground, none in a zone without one), with the route maps of the whole world cut on both
/// sides of it. For a zone with a town, [`guard_on`] cuts only what the change can affect, with the same verdicts.
/// Refused with why when the part does not apply to the copy.
pub fn guard(
    before: &Tree,
    header: &Header,
    ground: Option<Id>,
    part: &Part,
) -> Result<Guard, String> {
    guard_for(before, header, ground, part, Size::Standard)
}

/// The identical safety rule, with both geometry sides cut for the admitted class.
pub fn guard_for(
    before: &Tree,
    header: &Header,
    ground: Option<Id>,
    part: &Part,
    size: Size,
) -> Result<Guard, String> {
    // It cuts the ground on both sides of the change: never on the clock thread (G3b, #3449).
    crate::commit::off_clock();
    let mut after = before.frozen();
    after
        .apply(header, part)
        .map_err(|e| format!("{}: {}", e.name, e.detail))?;
    let sides = match ground {
        Some(g) => {
            let side = |tree: &Tree| -> Result<(Map, Tops), String> {
                let (map, tops) = Map::build_with_tops(tree, g, size, &|_| 0)?;
                Ok((map, tops.map(Arc::new)))
            };
            let (b, a) = (side(before)?, side(&after)?);
            Some(Sides::of((before, &after), part, header.zone, g, b, a))
        }
        None => None,
    };
    Ok(Guard::of(before, part, sides))
}

/// What [`guard_on`] reads of the town besides the copy's tree (G2b, #3488), as the town stood at the copy's version:
/// its open ground, route map, basis and versions, and each link as its building was read.
pub struct Known<'a> {
    pub ground: Id,
    pub map: &'a Map,
    pub basis: Basis,
    pub versions: &'a Versions,
    links: BTreeMap<Id, &'a Link>,
    /// Each body class the town prepared (S13b): its route map and links, kept as the standard class's are (#6285).
    classes: BTreeMap<Size, (&'a Map, BTreeMap<Id, &'a Link>)>,
}

/// Each link of `buildings`, the first building that holds it (as the town finds it).
fn links_of(buildings: &[Building]) -> BTreeMap<Id, &Link> {
    let mut links = BTreeMap::new();
    for l in buildings.iter().flat_map(|b| &b.links) {
        links.entry(l.id).or_insert(l);
    }
    links
}

impl<'a> Known<'a> {
    /// What `town` gives the guard; its tree is the copy's.
    pub fn of(town: &'a Town) -> Known<'a> {
        Known {
            ground: town.ground,
            map: &town.map,
            basis: town.basis(),
            versions: &town.versions,
            links: links_of(&town.buildings),
            classes: town
                .class_maps()
                .map(|(size, map, buildings)| (size, (map, links_of(buildings))))
                .collect(),
        }
    }

    /// Whether the town keeps a basis for body class `size`, so [`guard_kept_classes`] judges it on its kept map, never
    /// a whole build (#6285). The standard class always.
    pub fn keeps(&self, size: Size) -> bool {
        size == Size::Standard || self.classes.contains_key(&size)
    }
}

/// Off the clock thread: [`guard`] for a zone with a town (G2b, #3488), cutting only what the change can affect. G3b's
/// rebuild cuts again the open ground's squares the part touches and reads again the buildings whose floors it
/// touches (`Town::rebuild_on`). The map before the change is the town's own; the map after it is that map with those
/// squares and buildings put on. Every body whose way out crosses them is found by joining each map's parts again,
/// which cuts no ground. The whole world is built after the change only when the rebuild builds it whole
/// (`Rebuilt::whole`, `Rebuilt::why`).
pub fn guard_on(
    before: &Tree,
    header: &Header,
    part: &Part,
    known: &Known,
) -> Result<Guard, String> {
    guard_kept(before, header, part, known).map(|(g, _)| g)
}

/// [`guard_on`], keeping the ground its rebuild built (#3743): the map preparation installs it instead of building
/// the same ground again, when it is for the same part on the same basis.
pub fn guard_kept(
    before: &Tree,
    header: &Header,
    part: &Part,
    known: &Known,
) -> Result<(Guard, Rebuilt), String> {
    guard_kept_classes(before, header, part, known, []).map(|(g, _, r)| (g, r))
}

thread_local! {
    /// How many times this thread has cut the ground for an edit ([`cut`]).
    static CUTS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// How many times this thread has cut the ground for edits since it started: a measure, read by no rule (#8714).
pub fn cuts() -> u64 {
    CUTS.get()
}

/// `Town::rebuild_on`, counted, so an edit that cuts the same ground twice shows ([`cuts`], #8714): the edit checker's
/// guards', the walkers' maps' and its own town's cuts go through here. Not counted: a town or a guard's ground built
/// whole, and the preview `worldd`'s `edit_places` cuts for itself when an edit has no walkers' maps.
pub fn cut(
    base: &mut Tree,
    header: &Header,
    ground: Id,
    versions: &Versions,
    basis: &Basis,
    part: &Part,
) -> Result<Rebuilt, String> {
    CUTS.set(CUTS.get() + 1);
    Town::rebuild_on(base, header, ground, versions, basis, part)
}

/// [`guard_kept`] with the guard for each body class in `sizes` too (#6285): a class the town prepared is judged on
/// its own map before the change and that map with what the same rebuild cut again for it put on (S13b), as the
/// standard class is, so an edit cuts no class's whole ground; a class the town has not prepared is built whole on
/// both sides ([`guard_for`]). The same verdicts as [`guard_for`]. The rebuild builds the classes side by side (#7076,
/// `Town::rebuild_on`); the guards are made on this thread, the classes in order.
pub fn guard_kept_classes(
    before: &Tree,
    header: &Header,
    part: &Part,
    known: &Known,
    sizes: impl IntoIterator<Item = Size>,
) -> Result<(Guard, BTreeMap<Size, Guard>, Rebuilt), String> {
    crate::commit::off_clock();
    let g = known.ground;
    let mut after = before.frozen();
    let r = cut(&mut after, header, g, known.versions, &known.basis, part)?;
    let side = |map: &Map, links: &BTreeMap<Id, &Link>, fresh: &Fresh| -> Result<Guard, String> {
        let a = map_after(g, &r.versions, map, links, fresh)?;
        let b = (map.clone(), known.basis.tops());
        let sides = Sides::of((before, &after), part, header.zone, g, b, (a, r.tops()));
        Ok(Guard::of(before, part, Some(sides)))
    };
    let standard = side(known.map, &known.links, &r.fresh)?;
    let sizes: BTreeSet<Size> = sizes.into_iter().filter(|&s| s != Size::Standard).collect();
    let mut classes = BTreeMap::new();
    for size in sizes {
        let guard = match (known.classes.get(&size), r.class(size)) {
            (Some((map, links)), Some(fresh)) => side(map, links, fresh)?,
            _ => guard_for(before, header, Some(g), part, size)?,
        };
        classes.insert(size, guard);
    }
    Ok((standard, classes, r))
}

/// One class's route map after a change, from its map `before` it and what the rebuild built for it: the whole
/// ground, or its squares cut again and its buildings read again put on, as the install puts them (G2b).
fn map_after(
    g: Id,
    versions: &Versions,
    before: &Map,
    links: &BTreeMap<Id, &Link>,
    fresh: &Fresh,
) -> Result<Map, String> {
    let v = |n: Id| versions.of(n);
    let link_of = |id: Id| links.get(&id).map(|l| (*l).clone());
    let (mut map, bs) = match fresh {
        Fresh::Whole(a) => (a.0.clone(), &[][..]),
        Fresh::Squares(squares, _, bs) => {
            let mut m = before.clone();
            let cut = squares
                .iter()
                .map(|(sq, p, _, wet)| (*sq, p.clone(), wet.clone()))
                .collect();
            m.replace_squares(g, v(g), cut, &link_of)?;
            (m, &bs[..])
        }
        Fresh::Buildings(bs) => (before.clone(), &bs[..]),
    };
    map.replace_all(bs.iter().map(|(b, _)| b), &v);
    Ok(map)
}

impl Sides {
    /// Both sides from the route maps before (`b`) and after (`a`) the change `part` (`after` is `before` with it).
    fn of(
        (before, after): (&Tree, &Tree),
        part: &Part,
        zone: Id,
        ground: Id,
        (b, b_tops): (Map, Tops),
        (a, a_tops): (Map, Tops),
    ) -> Sides {
        let b = Side::of(b, b_tops);
        let places = places(before, zone, ground, &b.map);
        let (filled, near) = filled_near(before, after, part, ground, &places, true);
        Sides {
            filled,
            near,
            places,
            before: b,
            after: Side::of(a, a_tops),
            rises: Rises::default(),
        }
    }
}

/// What makes two boxes the same box: their corners and height span.
fn key(s: &Solid) -> ([[i64; 2]; 4], i64, i64) {
    (s.ring, s.y0, s.y1)
}

/// The slots a change fills ([`filled_near`]), each by its thing and number.
#[cfg(test)]
type Filled = BTreeSet<(Id, u64)>;

/// The seats `part` fills on `before` read in part and read whole ([`filled_read`]), and whether it reads in part
/// (#8464), with the places its guard finds.
#[cfg(test)]
pub(crate) fn filled_both(
    before: &Tree,
    header: &Header,
    ground: Id,
    part: &Part,
) -> Result<(Filled, Filled, bool), String> {
    let places = guard(before, header, Some(ground), part)?
        .sides
        .ok_or("no ground")?
        .places;
    let mut after = before.frozen();
    after.apply(header, part).map_err(|e| e.name.to_string())?;
    let read = |skip| filled_read(before, &after, part, ground, &places, skip);
    let fast = overlap::untouched(before, &after, ground, part).is_some();
    Ok((read(true), read(false), fast))
}

/// The slots a change fills ([`filled_near`]), comparing under a ground changed only in its tiles only what the change
/// names (`skip`, #8464) or every box the ground holds.
#[cfg(test)]
pub(crate) fn filled_read(
    before: &Tree,
    after: &Tree,
    part: &Part,
    ground: Id,
    places: &BTreeMap<Id, (Id, Vec3)>,
    skip: bool,
) -> BTreeSet<(Id, u64)> {
    filled_near(before, after, part, ground, places, skip).0
}

/// The slots a box the change `part` newly stands meets where a body sits or lies (see the module's notes), each
/// read in the open ground's frame: the boxes of what it places, moves or reshapes in `after` that `before` did not
/// have, and the slots of the things in `places` near them. A node that cannot be read is passed over. With them, the
/// things whose origin lies within [`FREE_NEAR`] of those boxes (#8544), whose free places' stand points are judged.
fn filled_near(
    before: &Tree,
    after: &Tree,
    part: &Part,
    ground: Id,
    places: &BTreeMap<Id, (Id, Vec3)>,
    skip: bool,
) -> (BTreeSet<(Id, u64)>, BTreeSet<Id>) {
    let (mut out, mut near) = (BTreeSet::new(), BTreeSet::new());
    let (Some(gb), Some(ga)) = (before.handle(ground), after.handle(ground)) else {
        return (out, near);
    };
    let mut new: Vec<Solid> = Vec::new();
    // Under a ground the change names only for its tiles, only what it names can have a box it did not (#8464, as
    // `overlaps` reads it, #8463): each of those is compared with itself before, not with every box the ground holds,
    // which on Eden took about 110 ms a land edit. A box it places exactly on an identical box another thing already
    // has counts as new here, where compared with the ground's every box it does not: the guard can only refuse
    // more, never let through what that would refuse.
    let mut ids = crate::ground::changed(before, part);
    if skip
        && ids.contains(&ground)
        && let Some(n) = overlap::untouched(before, after, ground, part)
    {
        let mut named = n.named;
        named.extend(ids);
        named.remove(&ground);
        ids = named.into_iter().collect();
    }
    for id in ids {
        let Some(now) = after
            .handle(id)
            .and_then(|h| solids_under(after, h, ga).ok())
        else {
            continue;
        };
        // Looked up, not scanned (#8150): a node the change names may hold the whole world's boxes (the open ground,
        // a doorway's end), and comparing each with each took Eden about 0.6 s.
        let was: BTreeSet<_> = before
            .handle(id)
            .and_then(|h| solids_under(before, h, gb).ok())
            .unwrap_or_default()
            .iter()
            .map(key)
            .collect();
        new.extend(now.into_iter().filter(|s| !was.contains(&key(s))));
    }
    if new.is_empty() {
        return (out, near);
    }
    // Only things within reach of a new box are read for their slots.
    let r = Size::Standard.radius_mm() * 1000;
    let far = REACH * 1000;
    let free = FREE_NEAR * 1000;
    let mut bb = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    for p in new.iter().flat_map(|s| s.ring) {
        bb = [
            bb[0].min(p[0]),
            bb[1].min(p[1]),
            bb[2].max(p[0]),
            bb[3].max(p[1]),
        ];
    }
    // Each new box's extent, x and z, for the things near it (#8544).
    let boxes: Vec<[i64; 4]> = new
        .iter()
        .map(|s| {
            s.ring
                .iter()
                .fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |e, p| {
                    [
                        e[0].min(p[0]),
                        e[1].min(p[1]),
                        e[2].max(p[0]),
                        e[3].max(p[1]),
                    ]
                })
        })
        .collect();
    let mut frames = BTreeMap::new();
    for (&thing, &(patch, origin)) in places {
        let x = frames.entry(patch).or_insert_with(|| {
            before
                .handle(patch)
                .and_then(|h| xform_to(before, h, gb).ok())
        });
        let Some(o) = x.as_ref().and_then(|x| x.point(origin).ok()) else {
            continue;
        };
        let off = |d: i64| o.x < bb[0] - d || o.x > bb[2] + d || o.z < bb[1] - d || o.z > bb[3] + d;
        // Near one of the new boxes itself, not only their joint extent: an edit's boxes far apart judge only what is
        // near each.
        if !off(free) && boxes.iter().any(|b| within_box(b, o, free)) {
            near.insert(thing);
        }
        if off(far) {
            continue;
        }
        let Some(slots) = before
            .handle(thing)
            .and_then(|h| slot_points(before, h, gb).ok())
        else {
            continue;
        };
        for (slot, p) in slots {
            if new
                .iter()
                .any(|s| s.y1 > p.y && s.y0 < p.y + SEATED * 1000 && within(&s.ring, [p.x, p.z], r))
            {
                out.insert((thing, slot));
            }
        }
    }
    (out, near)
}

/// Whether `o` lies within `d` of the extent `e` (x and z: least x, least z, most x, most z).
fn within_box(e: &[i64; 4], o: Vec3, d: i64) -> bool {
    o.x >= e[0] - d && o.x <= e[2] + d && o.z >= e[1] - d && o.z <= e[3] + d
}

impl Guard {
    /// What the change `part` on `before` removes, moves, sets and holds, and who makes it; `sides` its ground.
    fn of(before: &Tree, part: &Part, sides: Option<Sides>) -> Guard {
        let (mut removed, mut touched, mut by) =
            (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
        let mut held: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
        let mut creator_changed = BTreeSet::new();
        for e in &part.effects {
            if let Actor::Soul(s) = e.envelope.actor {
                by.insert(s);
            }
            let changes = match &e.body {
                Body::Changes(c) => c,
                // A crossing to a new parent (a thing set down, picked up or carried through a door) moves its
                // subtree.
                Body::Transfer(TransferRec::Leave { node, .. }) => {
                    subtree(before, *node, &mut touched);
                    continue;
                }
                _ => continue,
            };
            for c in changes {
                match &c.change {
                    Change::Remove { node } => {
                        subtree(before, *node, &mut removed);
                        if matches!(e.envelope.actor, Actor::Creator(_)) {
                            subtree(before, *node, &mut creator_changed);
                        }
                    }
                    Change::Reparent { node, pose, .. } => {
                        subtree(before, *node, &mut touched);
                        if matches!(e.envelope.actor, Actor::Creator(_))
                            && let Some(n) = before.handle(*node).and_then(|h| before.node(h))
                            && (n.parent() != Some(pose.frame.node)
                                || n.slot() != pose.frame.slot
                                || n.place().map(|p| (p.position, p.orientation, p.support))
                                    != Some((pose.position, pose.orientation, pose.support)))
                        {
                            subtree(before, *node, &mut creator_changed);
                        }
                    }
                    // How a thing looks or is named is not what a body uses: a naming pass or a tint on a seat in use
                    // is safe (#6905, #7607). An activity's node is no thing: its field 4 is its members.
                    // #8380: a rows write is a set of its field, row by row, and is judged as one.
                    Change::Set { node, field, .. } | Change::Rows { node, field, .. }
                        if before
                            .handle(*node)
                            .and_then(|h| before.node(h))
                            .is_some_and(|n| {
                                replica::fields::sets_appearance(n.fields(), *field)
                            }) => {}
                    Change::Set {
                        node, field, to, ..
                    } => {
                        touched.insert(*node);
                        if matches!(e.envelope.actor, Actor::Creator(_))
                            && matches!(*field, 12 | replica::kinds::solid::F_HELD_BOX)
                            && let Some(n) = before.handle(*node).and_then(|h| before.node(h))
                            && n.fields().get(field) != Some(to)
                        {
                            creator_changed.insert(*node);
                        }
                    }
                    // Only rows that differ are written, so a rows write always changes its field.
                    Change::Rows { node, field, .. } => {
                        touched.insert(*node);
                        if matches!(e.envelope.actor, Actor::Creator(_))
                            && matches!(*field, 12 | replica::kinds::solid::F_HELD_BOX)
                        {
                            creator_changed.insert(*node);
                        }
                    }
                    _ => {}
                }
            }
        }
        // Read physical holders before this batch can clear the crew or move its load elsewhere.
        for node in creator_changed {
            if let Some(n) = before.handle(node).and_then(|h| before.node(h))
                && let (Some(parent), Some(_)) = (n.parent(), n.slot())
                && let Some(holds) = before
                    .handle(parent)
                    .and_then(|h| before.node(h))
                    .and_then(|p| p.fields().get(&F_GRIPS))
                    .and_then(Holds::read)
                && holds.load == node
                && holds.phase != RELEASED
            {
                for hold in holds.holds {
                    held.entry(hold.body).or_default().push(node);
                }
            }
        }
        touched.extend(removed.iter().copied());
        for &t in &touched {
            if let Some(n) = before.handle(t).and_then(|h| before.node(h))
                && let (Some(p), Some(_)) = (n.parent(), n.slot())
            {
                held.entry(p).or_default().push(t);
            }
        }
        Guard {
            sides,
            removed,
            touched,
            held,
            by,
        }
    }

    /// The things near the boxes the change newly stands (#8544, [`FREE_NEAR`]), whose free places' stand points the
    /// commit judges with [`Guard::stand_blocked`]. Empty in a zone with no open ground, or for a change that stands no
    /// new box.
    pub fn near(&self) -> impl Iterator<Item = Id> + '_ {
        self.sides.iter().flat_map(|s| s.near.iter().copied())
    }

    /// A free place's stand point (#8544), `at` on `floor`'s frame, judged as a body standing there with abilities
    /// `has` would be: [`BURIES`] when it was on ground before the change and is on none after it (a box now covers
    /// it), [`CUTS_OFF`] when it had a way out to the open ground and has none after. None when the change leaves it
    /// as it was, or it was on no ground before (nothing to keep). Lookups only.
    pub fn stand_blocked(&self, floor: Id, at: Vec3, has: Mask) -> Option<&'static str> {
        let s = self.sides.as_ref()?;
        let b = s.before.map.spot_near(floor, at, AT_EDGE)?;
        let Some(a) = s.after.map.spot_near(floor, at, AT_EDGE) else {
            return Some(BURIES);
        };
        (s.before.out(b, has) && !s.after.out(a, has)).then_some(CUTS_OFF)
    }

    /// The verdict for `bodies` as they stand now: each body the change would leave unsafe, in the order given (see
    /// the module's notes). Empty: the change is safe for them.
    pub fn judge(&self, bodies: &[Who]) -> Vec<Unsafe> {
        bodies.iter().filter_map(|w| self.one(w)).collect()
    }

    fn one(&self, w: &Who) -> Option<Unsafe> {
        let (frame, at) = (w.pose.frame, w.pose.position);
        let fail = |name, thing| {
            Some(Unsafe {
                name,
                soul: w.soul,
                node: frame.node,
                at,
                thing,
                slot: None,
            })
        };
        if frame.slot.is_some() && self.touched.contains(&frame.node) {
            return fail(IN_USE, Some((frame.node, Use::In)));
        }
        if let Support::Surface { surface, .. } = w.pose.support
            && surface != frame.node
            && self.touched.contains(&surface)
        {
            return fail(IN_USE, Some((surface, Use::On)));
        }
        if !self.by.contains(&w.soul)
            && let Some(t) = self.held.get(&w.body).and_then(|t| t.first())
        {
            return fail(IN_USE, Some((*t, Use::Holds)));
        }
        let s = self.sides.as_ref()?;
        if let Some(slot) = frame.slot {
            // Held in a place the world's seats know: shut in when its rise had a way out before the change and has none
            // after it, or ends after it on ground with no way out when it did not before (#8000).
            if let Some(r) = &w.rise {
                let end =
                    |side: &Side, kept: &Rises| kept.end(r, w.has, || side.rise_end(r, w.has));
                if let Some(b) = end(&s.before, &s.before.map.rises)
                    && end(&s.after, &s.rises).is_none_or(|a| b.out && !a.out)
                {
                    return Some(Unsafe {
                        name: CUTS_OFF,
                        soul: w.soul,
                        node: r.here.floor,
                        at: r.here.point,
                        thing: Some((frame.node, Use::In)),
                        slot: Some(slot),
                    });
                }
            } else if let Some(&(patch, p)) = s.places.get(&frame.node)
                && let Some(b) = s.before.map.spot_near(patch, p, REACH)
            {
                // Read off the tree: shut in when the ground it stands up onto loses its way out.
                let a = s.after.map.spot_near(patch, p, REACH);
                if s.before.out(b, w.has) && !a.is_some_and(|a| s.after.out(a, w.has)) {
                    return Some(Unsafe {
                        name: CUTS_OFF,
                        soul: w.soul,
                        node: patch,
                        at: p,
                        thing: None,
                        slot: None,
                    });
                }
            }
            // Else in use when a new box fills what it sits or lies in, where it sits or lies.
            if s.filled.contains(&(frame.node, slot)) {
                return fail(IN_USE, Some((frame.node, Use::In)));
            }
            return None;
        }
        if self.removed.contains(&frame.node) {
            return fail(BURIES, None);
        }
        if let Some(link) = w.crossing {
            // Partway across a link: buried in it when it goes or is newly blocked, cut off when neither end is out.
            let (was, ends) = s.before.links.get(&link)?;
            let Some((now, after)) = s.after.links.get(&link) else {
                return fail(BURIES, None);
            };
            if was.is_none() && now.is_some() {
                return fail(BURIES, None);
            }
            let out = |side: &Side, ends: &[u32]| ends.iter().any(|&q| side.out_piece(q, w.has));
            if out(&s.before, ends) && !out(&s.after, after) {
                return fail(CUTS_OFF, None);
            }
            return None;
        }
        // On ground before within `AT_EDGE`, as a route starts. A body on ground at its exact point before, as the mover
        // holds it, is judged there after too (#6708): one the change leaves even a micrometre inside a cut is buried.
        // A point only near the ground before (a walk's corner at a link's end) keeps `AT_EDGE` after.
        let b = s.before.map.spot_near(frame.node, at, AT_EDGE)?;
        let a = if s.before.map.spot_exact(frame.node, at).is_some() {
            s.after.map.spot_exact(frame.node, at)
        } else {
            s.after.map.spot_near(frame.node, at, AT_EDGE)
        };
        let Some(a) = a else {
            return fail(BURIES, None);
        };
        if s.before.out(b, w.has) && !s.after.out(a, w.has) {
            return fail(CUTS_OFF, None);
        }
        None
    }
}

/// [`check`] for a zone with a town, by [`guard_on`] (G2b, #3488).
pub fn check_on(
    before: &Tree,
    header: &Header,
    part: &Part,
    bodies: &[Who],
    known: &Known,
) -> Result<(Guard, Vec<Unsafe>), String> {
    let g = guard_on(before, header, part, known)?;
    let v = g.judge(bodies);
    Ok((g, v))
}

/// A part's guards and verdict by class ([`check_on_classes`]): the standard guard, each other class's guard, and the
/// bodies it would bury.
pub type ClassVerdict = (Guard, BTreeMap<Size, Guard>, Vec<Unsafe>);

/// [`check_on`] with each body judged on its own class's map (#7230): `classes` names each body not of the standard
/// class, and the guard of each class among `bodies` is made as [`guard_kept_classes`] makes it. Also gives the class
/// guards, so a later verdict ([`judge_by_class`]) judges each body as this one did.
pub fn check_on_classes(
    before: &Tree,
    header: &Header,
    part: &Part,
    bodies: &[Who],
    known: &Known,
    classes: &BTreeMap<Id, Size>,
) -> Result<ClassVerdict, String> {
    let sizes = bodies.iter().filter_map(|w| classes.get(&w.body).copied());
    let (g, by_class, _) = guard_kept_classes(before, header, part, known, sizes)?;
    // Every class among `bodies` was given its guard just now, so none is unchecked.
    let v = judge_by_class(&g, &by_class, classes, bodies).map_err(|b| b.to_string())?;
    Ok((g, by_class, v))
}

/// The refusal of a body whose class has no prepared guard (a class it took after the check), as an edit's commit
/// refuses it.
pub const CLASS_UNCHECKED: &str = "edit.class-unchecked";

/// The verdict for `bodies`, each on its own class's guard (#7230): `classes` names each body not of the standard
/// class. A body of a class with no guard in `by_class` (one it took since the guards were made) is never judged on
/// another class's guard (#7584): the body is given back, to be refused [`CLASS_UNCHECKED`] or asked again.
pub fn judge_by_class(
    standard: &Guard,
    by_class: &BTreeMap<Size, Guard>,
    classes: &BTreeMap<Id, Size>,
    bodies: &[Who],
) -> Result<Vec<Unsafe>, Unchecked> {
    let mut v = Vec::new();
    for w in bodies {
        let guard = match classes.get(&w.body) {
            None | Some(Size::Standard) => standard,
            Some(size) => by_class.get(size).ok_or(Unchecked {
                body: w.body,
                size: *size,
            })?,
        };
        v.extend(guard.judge(std::slice::from_ref(w)));
    }
    Ok(v)
}

/// A body [`judge_by_class`] has no guard for: its class has none prepared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unchecked {
    pub body: Id,
    pub size: Size,
}

impl std::fmt::Display for Unchecked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}'s footprint ({:?}) was not prepared",
            replica::world_model::show(self.body),
            self.size
        )
    }
}

/// The rule in one call, for a change judged once: the guard, and its verdict for `bodies` as they stand on the copy.
pub fn check(
    before: &Tree,
    header: &Header,
    ground: Option<Id>,
    part: &Part,
    bodies: &[Who],
) -> Result<(Guard, Vec<Unsafe>), String> {
    let g = guard(before, header, ground, part)?;
    let v = g.judge(bodies);
    Ok((g, v))
}
