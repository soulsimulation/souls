//! What one node's ground is cut from, read from K2's tree (`replica::tree`) into the node's own frame, in
//! micrometres: its floor surfaces, the boxes of every thing that stands on it, its doorways, and on the open ground
//! its waters and the footprints of the buildings on it. Nothing here is stored: a [`Scene`] is read, cut and dropped.
//!
//! The field numbers and kind names are N1's import (#2649, `v2/tools/import-eden/src/lib.rs`), which N2's test world (#2650) shares;
//! `tests/ground.rs` checks that they are equal to the importer's.

use i_overlay::core::overlay_rule::OverlayRule;
use replica::encode::Value;
use replica::ids::{Id, Scope, sha256};
use replica::pose::{Frame, Quat, Vec3};
use replica::tree::{Handle, Tree};
use replica::world_model::plain;

use super::{BODY_HIGH, BODY_LOW, P, STEP, ccw, op};
use std::collections::BTreeMap;

pub const F_OPEN_DOOR_LINK: u64 = 7; // a door thing: the doorway link it stands in (N1's F_DOORWAY)
pub const F_OUTLINE: u64 = 11;
pub use replica::kinds::solid::F_SOLIDS;
pub const F_SLOTS: u64 = 13;
pub const F_SURFACES: u64 = 14;
pub const F_LINE: u64 = 16;
pub const F_LINE_WIDTH: u64 = 17;
pub const F_WATER_LEVEL: u64 = 18;
pub const F_PLACE_OF: u64 = 20;
pub const F_DOORWAYS: u64 = 22;
pub const F_TILE_SIZE: u64 = 24;
pub const F_TILES: u64 = 25;

/// Missing physical geometry from an already admitted entry, in field 12's format. The caller resolves the
/// node's entry through the world's existing admission/catalogue rules and preserves any recorded field 12.
/// Authored boxes (including an explicitly empty list) win. Bounds are used only for a physical load already
/// understood by the carry rules; a build plan's bounds describe its empty places, not a solid building.
///
/// A thin load keeps its bounds here: whether a body can step over it depends on its resting world height, which
/// the scene's cut judges after its pose is applied. Discarding it below `place::FLAT` loses a seated beam's box.
pub fn solids_for_entry(entry: &replica::rules::json::Value) -> Result<Option<Value>, String> {
    use replica::kinds::defined;
    use replica::rules::json::Value as Json;

    if entry.get("owner").and_then(Json::str) != Some("thing") {
        return Ok(None);
    }
    let Some(geometry) = entry.get("geometry") else {
        return Ok(None);
    };
    if let Some(solids) = geometry.get("solids_mm") {
        if solids.arr().is_some_and(|rows| rows.is_empty()) {
            return Ok(Some(Value::Array(Vec::new())));
        }
        return defined::solids_of(entry)
            .map(Some)
            .ok_or_else(|| "the admitted entry has invalid geometry.solids_mm".into());
    }
    let Some(bounds) = geometry.get("bounds_mm") else {
        return Ok(None);
    };
    let sides = bounds
        .arr()
        .filter(|v| v.len() == 3)
        .and_then(|v| {
            v.iter()
                .map(|v| match v {
                    Json::Int(n) if (0..=i128::from(defined::BOUNDS_MOST_MM)).contains(n) => {
                        i64::try_from(*n).ok()
                    }
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
        })
        .ok_or("the admitted entry has invalid geometry.bounds_mm")?;
    if crate::activity::carry::Load::of(entry).is_err() || sides.contains(&0) {
        return Ok(None);
    }
    let [w, h, d] = <[i64; 3]>::try_from(sides).map_err(|_| "three bounds")?;
    Ok(Some(Value::Array(vec![Value::Array(
        [0, 0, w / 2, d / 2, 0, 0, h]
            .into_iter()
            .map(|n| Value::Uint(n.unsigned_abs()))
            .collect(),
    )])))
}
/// A floor that is ground only while a part joined to its thing sits at its height (racks T6: a frame's standing place,
/// there while a beam braces the frame at that level; [`braced`]). Import-eden's `F_WHILE_JOINED`.
pub const F_WHILE_JOINED: u64 = 104;
/// A thing given no box under its slots ([`under_slots`]): its kind's entry says `geometry.under: "open"`.
pub use replica::kinds::defined::F_UNDER_OPEN;

pub const GROUND: &str = "eden:ground";
pub use replica::kinds::ways::FLOOR;
pub const ROOM: &str = "eden:room";
pub const WINDOW: &str = "eden:window";
pub const PLACE: &str = "eden:place";
pub const DOORWAY: &str = "eden:doorway";
const WATER: &str = "eden:water";

/// A point on the ground plane of the node's frame, micrometres: x and z.
pub type Xz = [i64; 2];

/// A floor surface at height `y`.
#[derive(Clone, Debug)]
pub struct Surface {
    pub y: i64,
    pub ring: Vec<Xz>,
}

/// An oriented box: its four corners on the ground plane and its height span, all in the node's frame.
#[derive(Clone, Debug)]
pub struct Solid {
    pub ring: [Xz; 4],
    pub y0: i64,
    pub y1: i64,
    /// A box of a thing whose kind can be carried (#5916), as its kind's record says at each read
    /// ([`replica::kinds::defined::carried_of`], #5983): never a top a body stands on.
    pub loose: bool,
}

/// A doorway at this node: the link, its centre, a metre along its wall (`along`) and through it (`across`), its
/// width and the height of the floor it opens from. A step ([`steps_of`]) is a doorway of no depth on a low floor's
/// open edge, `across` pointing off the floor, or between two of a floor's surfaces ([`inner_steps_of`]); its link is
/// derived ([`step_id`]), never a link of the tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doorway {
    pub link: Id,
    pub at: Xz,
    pub along: Xz,
    pub across: Xz,
    pub width: i64,
    pub y: i64,
    pub step: bool,
}

/// A water on the open ground: its own outline (a ring, or a line and a width) and its level, kept for N11 (#2735).
#[derive(Clone, Debug)]
pub struct Water {
    pub place: Id,
    pub ring: Vec<Xz>,
    pub line: Vec<Xz>,
    pub width: i64,
    pub level: i64,
}

/// One node's ground, read from the tree. `open` is the open ground: its edges are no walls, so it is not shrunk.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    pub open: bool,
    pub surfaces: Vec<Surface>,
    pub solids: Vec<Solid>,
    /// Floors of buildings standing on the open ground: never open ground (each is a node of its own).
    pub footprints: Vec<Surface>,
    /// Ground cover on the open ground (footpaths, lawns, beds, shores, piers): floors with no room whose every
    /// surface is within [`STEP`] of the ground. They are walked as the open ground, over water too (a pier).
    pub covers: Vec<Surface>,
    /// The tops of the open ground's low boxes a body stands on (#5916, [`box_tops`]): each such box's outline at its
    /// top. Not ground cover: the open ground is cut as before, and where a body stands on one it stands on its top
    /// ([`Terrain::with_tops`]).
    pub tops: Vec<Surface>,
    pub doorways: Vec<Doorway>,
    pub waters: Vec<Water>,
    /// The outlines of the open ground's other named places (a square, a park): open ground, which they only widen
    /// the extent of, so an empty square is cut as well as one with things on it. The open ground's own scene
    /// ([`Scene::of`]) adds the box its terrain's tiles cover (#5582): a world with nothing on its ground yet (the
    /// empty template) has ground to be born and walk on.
    pub areas: Vec<Vec<Xz>>,
    /// The open ground's terrain (N1b), on the open ground, or under a floor's thing that stands on it: what a
    /// footprint, a doorway or a step to the ground is measured from (#3227).
    pub terrain: Option<Terrain>,
    /// On a floor: the stretches of its edges that lie on another thing's floor's edge at the same height, within
    /// [`SEAM`] (racks T9: two deck sheets side by side), each `(y, [a, b])` in the floor's frame. Its cut does not
    /// take them back from the edge (`super::cut_floor`), so the two floors meet there as one floor.
    pub seams: Vec<(i64, [Xz; 2])>,
}

/// How near, µm, another thing's floor edge lies to one of a floor's own, in height and across, to be a seam.
pub const SEAM: i64 = 5_000;

/// The seams of floor `floor` ([`Scene::seams`]): its surfaces' edges against those of the floors of the other things
/// in its thing's parent (not the open ground), read in that parent's frame and given back in the floor's.
fn seams_of(tree: &Tree, floor: Handle) -> Vec<(i64, [Xz; 2])> {
    let mut out = Vec::new();
    let Some(thing) = tree
        .node(floor)
        .and_then(|n| n.parent())
        .and_then(|p| tree.handle(p))
    else {
        return out;
    };
    let Some(parent) = tree
        .node(thing)
        .and_then(|n| n.parent())
        .and_then(|p| tree.handle(p))
    else {
        return out;
    };
    // Things in a thing (parts in a bay), not every building on the open ground: a town's floors are not read
    // against each other.
    if kind_of(tree, parent) == GROUND {
        return out;
    }
    let Ok(here) = xform_to(tree, thing, parent) else {
        return out;
    };
    let Ok(mine) = surfaces_of(tree, floor, &here) else {
        return out;
    };
    let [w, x, y, z] = here.rot.parts();
    let Some(back) = Quat::new(w, -x, -y, -z)
        .or_else(|_| Quat::new(-w, x, y, z))
        .ok()
    else {
        return out;
    };
    let local = |p: Xz, y: i64| {
        back.rotate(Vec3::new(
            p[0] - here.pos.x,
            y - here.pos.y,
            p[1] - here.pos.z,
        ))
        .ok()
        .map(|v| [v.x, v.z])
    };
    let mut theirs: Vec<Surface> = Vec::new();
    for &sib in tree.children(parent).unwrap_or(&[]) {
        if sib == thing {
            continue;
        }
        let Ok(x) = xform_to(tree, sib, parent) else {
            continue;
        };
        for &f in tree.children(sib).unwrap_or(&[]) {
            if kind_of(tree, f) == FLOOR
                && let Ok(ss) = surfaces_of(tree, f, &x)
            {
                theirs.extend(ss);
            }
        }
    }
    let edges =
        |r: &[Xz]| -> Vec<[Xz; 2]> { (0..r.len()).map(|k| [r[k], r[(k + 1) % r.len()]]).collect() };
    let middle = |r: &[Xz]| {
        let n = r.len().max(1) as i64;
        let (x, z) = r
            .iter()
            .fold((0, 0), |(x, z), p| (x + p[0] / n, z + p[1] / n));
        [x, z]
    };
    for m in &mine {
        for o in theirs.iter().filter(|o| (o.y - m.y).abs() <= SEAM) {
            let (cm, co) = (middle(&m.ring), middle(&o.ring));
            for [a, b] in edges(&m.ring) {
                let (ex, ez) = (i128::from(b[0] - a[0]), i128::from(b[1] - a[1]));
                let l2 = ex * ex + ez * ez;
                if l2 == 0 {
                    continue;
                }
                // Beside it, not over it: the other floor lies on the far side of the edge from this one (a landing
                // laid over a deck's edge is no seam).
                let side =
                    |p: Xz| (ex * i128::from(p[1] - a[1]) - ez * i128::from(p[0] - a[0])).signum();
                if side(cm) == side(co) {
                    continue;
                }
                let l = l2.isqrt();
                for [c, d] in edges(&o.ring) {
                    let off = |p: Xz| {
                        (ex * i128::from(p[1] - a[1]) - ez * i128::from(p[0] - a[0])).abs() / l
                    };
                    if off(c) > i128::from(SEAM) || off(d) > i128::from(SEAM) {
                        continue;
                    }
                    let t = |p: Xz| ex * i128::from(p[0] - a[0]) + ez * i128::from(p[1] - a[1]);
                    let (t0, t1) = (t(c).min(t(d)).max(0), t(c).max(t(d)).min(l2));
                    if t1 <= t0 {
                        continue;
                    }
                    let at = |t: i128| [a[0] + (ex * t / l2) as i64, a[1] + (ez * t / l2) as i64];
                    // Each seam runs with this floor on its left and the other on its right, as an outline step does.
                    if let (Some(p), Some(q)) = (local(at(t0), m.y), local(at(t1), m.y)) {
                        out.push((m.y - here.pos.y, if side(co) > 0 { [q, p] } else { [p, q] }));
                    }
                }
            }
        }
    }
    out
}

/// The open ground's terrain (N1b, #3197), read from its node's `F_TILE_SIZE` and `F_TILES` (N1's import, byte for
/// byte as exported): square tiles of `side` µm, each with (n + 1)² heights at side / n spacing, sampled bilinearly,
/// and n² cells, each with a class byte (today's media codes, which the engine does not name). Read on demand, so a
/// [`Scene`] that has no use for the heights does not copy them. A point off every tile has no terrain (`None`).
///
/// Cheap to clone (M15, #5514): its tiles are shared, never copied, so the towns of a world and their surfaces hold one
/// terrain.
///
/// **Tops** (#5906): the open ground a body walks may carry the tops of its ground cover ([`Terrain::with_tops`]): a
/// floor within [`STEP`] of the ground (a deck, a path, a dance floor) is walked as the open ground, and a body on it
/// stands on its top, not on the terrain under it. Only the height read ([`Terrain::height_at`]) sees them; the cut
/// reads a terrain with none, so what is ground cover is judged against the terrain alone.
#[derive(Clone, Default)]
pub struct Terrain {
    pub side: i64,
    tiles: std::collections::HashMap<(i64, i64), std::sync::Arc<Tile>>,
    tops: std::sync::Arc<Tops>,
}

/// The tops of ground cover over the terrain, found through a grid of [`TOP_CELL`] cells.
#[derive(Default, PartialEq, Eq)]
struct Tops {
    list: Vec<(Vec<Xz>, i64, [i64; 4])>,
    cells: BTreeMap<(i64, i64), Vec<u32>>,
}

/// The side of a cell of the tops' grid, µm.
const TOP_CELL: i64 = 4_000_000;

#[derive(Clone)]
struct Tile {
    /// Samples a side, n + 1.
    n: usize,
    /// (n + 1)² heights, µm: a row of x for each z.
    heights: Vec<i64>,
    /// n² class bytes, the same order.
    classes: Vec<u8>,
}

impl std::fmt::Debug for Terrain {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Terrain({} tiles of {} µm)", self.tiles.len(), self.side)
    }
}

/// The cell of a tile holding a point: the tile, the cell's column and row, and the point's offset into the cell (µm).
struct At<'a> {
    tile: &'a Tile,
    i: usize,
    j: usize,
    u: i64,
    v: i64,
}

// Exact parameters along a chord. Arithmetic that cannot be represented refuses the
// certificate; it never rounds a crossing across a cell or a cover boundary.
#[derive(Clone, Copy, PartialEq, Eq)]
struct ChordAt(i128, i128);
impl ChordAt {
    fn new(mut n: i128, mut d: i128) -> Result<Self, ()> {
        if d == 0 {
            return Err(());
        }
        if d < 0 {
            n = n.checked_neg().ok_or(())?;
            d = d.checked_neg().ok_or(())?;
        }
        let (mut a, mut b) = (n.checked_abs().ok_or(())?, d);
        while b != 0 {
            (a, b) = (b, a % b);
        }
        Ok(Self(n / a, d / a))
    }
    fn cmp(self, b: Self) -> Result<std::cmp::Ordering, ()> {
        Ok(self
            .0
            .checked_mul(b.1)
            .ok_or(())?
            .cmp(&b.0.checked_mul(self.1).ok_or(())?))
    }
    fn middle(self, b: Self) -> Result<Self, ()> {
        Self::new(
            self.0
                .checked_mul(b.1)
                .ok_or(())?
                .checked_add(b.0.checked_mul(self.1).ok_or(())?)
                .ok_or(())?,
            self.1
                .checked_mul(b.1)
                .and_then(|d| d.checked_mul(2))
                .ok_or(())?,
        )
    }
}

fn chord_sort<T>(values: &mut [T], key: impl Fn(&T) -> ChordAt) -> Result<(), ()> {
    let mut numerator = 0i128;
    let mut denominator = 1i128;
    for value in values.iter() {
        let at = key(value);
        numerator = numerator.max(at.0.checked_abs().ok_or(())?);
        denominator = denominator.max(at.1);
    }
    // Prove every comparison representable before sorting: an overflow must not
    // turn the comparator into a partial ordering or panic inside the sort.
    numerator.checked_mul(denominator).ok_or(())?;
    values.sort_by(|a, b| {
        let (a, b) = (key(a), key(b));
        (a.0 * b.1).cmp(&(b.0 * a.1))
    });
    Ok(())
}

fn chord_side(a: [i128; 2], b: [i128; 2], p: [i128; 2]) -> Result<i128, ()> {
    b[0].checked_sub(a[0])
        .and_then(|x| p[1].checked_sub(a[1]).and_then(|z| x.checked_mul(z)))
        .and_then(|lhs| {
            b[1].checked_sub(a[1])
                .and_then(|z| p[0].checked_sub(a[0]).and_then(|x| z.checked_mul(x)))
                .and_then(|rhs| lhs.checked_sub(rhs))
        })
        .ok_or(())
}

// Clip a parameter interval to an affine half-plane, including its boundary.
fn chord_clip(range: &mut [ChordAt; 2], a: i128, b: i128) -> Result<bool, ()> {
    use std::cmp::Ordering::{Greater, Less};
    if a < 0 && b < 0 {
        return Ok(false);
    }
    if a >= 0 && b >= 0 {
        return Ok(true);
    }
    let at = ChordAt::new(a, a.checked_sub(b).ok_or(())?)?;
    if a < 0 {
        if at.cmp(range[0])? == Greater {
            range[0] = at;
        }
    } else if at.cmp(range[1])? == Less {
        range[1] = at;
    }
    Ok(range[0].cmp(range[1])? != Greater)
}

fn chord_point(from: [i128; 2], to: [i128; 2], at: ChordAt) -> Result<[i128; 2], ()> {
    let coordinate = |k: usize| {
        from[k]
            .checked_mul(at.1)
            .and_then(|a| {
                to[k]
                    .checked_sub(from[k])
                    .and_then(|d| d.checked_mul(at.0))
                    .and_then(|b| a.checked_add(b))
            })
            .ok_or(())
    };
    Ok([coordinate(0)?, coordinate(1)?])
}

// The same bounds test as top_over(), evaluated at an exact rational point: a ring holds
// no point outside its bounds, so only a cover the point can be in is tested by its ring.
fn chord_within(bounds: &[i64; 4], p: [i128; 2], denominator: i128) -> Result<bool, ()> {
    let scale = |v: i64| i128::from(v).checked_mul(denominator).ok_or(());
    Ok(scale(bounds[0])? <= p[0]
        && p[0] <= scale(bounds[2])?
        && scale(bounds[1])? <= p[1]
        && p[1] <= scale(bounds[3])?)
}

// The same half-open crossing rule as inside(), evaluated at an exact rational point.
fn chord_inside(ring: &[Xz], p: [i128; 2], denominator: i128) -> Result<bool, ()> {
    let mut inside = false;
    for k in 0..ring.len() {
        let scale = |v: i64| i128::from(v).checked_mul(denominator).ok_or(());
        let a = [scale(ring[k][0])?, scale(ring[k][1])?];
        let b = [
            scale(ring[(k + 1) % ring.len()][0])?,
            scale(ring[(k + 1) % ring.len()][1])?,
        ];
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let side = chord_side(a, b, p)?;
            if (b[1] > a[1] && side > 0) || (b[1] < a[1] && side < 0) {
                inside = !inside;
            }
        }
    }
    Ok(inside)
}

/// Exact union coverage of the triangles visited by the mover. Seam traversal rounds
/// its working point to micrometres; this check prevents that rounding bridging a gap.
pub(crate) fn chord_covered(from: [i128; 2], to: [i128; 2], triangles: &[[[i128; 2]; 3]]) -> bool {
    let check = || -> Result<bool, ()> {
        use std::cmp::Ordering::{Greater, Less};
        let mut spans = Vec::new();
        for tri in triangles {
            let mut span = [ChordAt(0, 1), ChordAt(1, 1)];
            let mut meets = true;
            for k in 0..3 {
                meets &= chord_clip(
                    &mut span,
                    chord_side(tri[k], tri[(k + 1) % 3], from)?,
                    chord_side(tri[k], tri[(k + 1) % 3], to)?,
                )?;
            }
            if meets {
                spans.push(span);
            }
        }
        chord_sort(&mut spans, |span| span[0])?;
        let mut end = ChordAt(0, 1);
        for span in spans {
            if span[0].cmp(end)? == Greater {
                return Ok(false);
            }
            if span[1].cmp(end)? == Greater {
                end = span[1];
            }
        }
        Ok(end.cmp(ChordAt(1, 1))? != Less)
    };
    check().unwrap_or(false)
}

impl Terrain {
    /// Certify the portion of a level chord inside one terrain-backed triangle.
    /// Every intersected cell must have four equal corner heights, even beneath a cover
    /// top: nonflat base cells remain conservatively uncertified. Cover edges partition
    /// each such interval into regions of constant membership: checking each region and
    /// its boundaries is an exhaustive geometric proof, not spatial sampling.
    pub(crate) fn check_level_chord(
        &self,
        from: [i128; 2],
        to: [i128; 2],
        tri: &[[i128; 2]; 3],
        y: i64,
    ) -> bool {
        self.level_chord(from, to, tri, y).unwrap_or(false)
    }

    fn level_chord(
        &self,
        from: [i128; 2],
        to: [i128; 2],
        tri: &[[i128; 2]; 3],
        y: i64,
    ) -> Result<bool, ()> {
        use std::cmp::Ordering::{Greater, Less};
        let mut span = [ChordAt(0, 1), ChordAt(1, 1)];
        for k in 0..3 {
            if !chord_clip(
                &mut span,
                chord_side(tri[k], tri[(k + 1) % 3], from)?,
                chord_side(tri[k], tri[(k + 1) % 3], to)?,
            )? {
                return Ok(false);
            }
        }
        let mut covered = Vec::new();
        for (&(tx, tz), tile) in &self.tiles {
            let size = self
                .side
                .checked_div(tile.n as i64)
                .filter(|s| *s > 0)
                .ok_or(())?;
            let origin = [
                i128::from(tx)
                    .checked_mul(i128::from(self.side))
                    .ok_or(())?,
                i128::from(tz)
                    .checked_mul(i128::from(self.side))
                    .ok_or(())?,
            ];
            let bounds = |k: usize| -> Option<(usize, usize)> {
                let lo = from[k].min(to[k]) - origin[k];
                let hi = from[k].max(to[k]) - origin[k];
                if hi < 0 || lo > i128::from(self.side) {
                    return None;
                }
                // Include the cell before an exact boundary: touching cells are certified too.
                let first = ((lo - 1).div_euclid(i128::from(size)))
                    .max(0)
                    .min(tile.n as i128 - 1) as usize;
                let last = hi
                    .div_euclid(i128::from(size))
                    .max(0)
                    .min(tile.n as i128 - 1) as usize;
                Some((first, last))
            };
            let (Some((i0, i1)), Some((j0, j1))) = (bounds(0), bounds(1)) else {
                continue;
            };
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let lo = [
                        origin[0] + i as i128 * i128::from(size),
                        origin[1] + j as i128 * i128::from(size),
                    ];
                    // Like at(), retain integer spacing and let the last cell reach
                    // the tile edge. Equal corners certify its extrapolated strip too.
                    let hi = [
                        if i + 1 == tile.n {
                            origin[0] + i128::from(self.side)
                        } else {
                            lo[0] + i128::from(size)
                        },
                        if j + 1 == tile.n {
                            origin[1] + i128::from(self.side)
                        } else {
                            lo[1] + i128::from(size)
                        },
                    ];
                    let mut cell = span;
                    let mut meets = true;
                    for k in 0..2 {
                        meets &= chord_clip(
                            &mut cell,
                            from[k].checked_sub(lo[k]).ok_or(())?,
                            to[k].checked_sub(lo[k]).ok_or(())?,
                        )?;
                        meets &= chord_clip(
                            &mut cell,
                            hi[k].checked_sub(from[k]).ok_or(())?,
                            hi[k].checked_sub(to[k]).ok_or(())?,
                        )?;
                    }
                    if !meets {
                        continue;
                    }
                    let w = tile.n + 1;
                    let base = tile.heights[j * w + i];
                    if [
                        tile.heights[j * w + i + 1],
                        tile.heights[(j + 1) * w + i],
                        tile.heights[(j + 1) * w + i + 1],
                    ]
                    .iter()
                    .any(|h| *h != base)
                    {
                        return Ok(false);
                    }
                    let mut cuts = vec![cell[0], cell[1]];
                    for (ring, top, _) in &self.tops.list {
                        if i128::from(*top) <= i128::from(base)
                            || i128::from(*top) - i128::from(base) > i128::from(STEP) * 1000
                        {
                            continue;
                        }
                        for k in 0..ring.len() {
                            let a = ring[k].map(i128::from);
                            let b = ring[(k + 1) % ring.len()].map(i128::from);
                            let f = chord_side(a, b, from)?;
                            let t = chord_side(a, b, to)?;
                            if f == t {
                                continue;
                            }
                            let at = ChordAt::new(f, f.checked_sub(t).ok_or(())?)?;
                            if at.cmp(cell[0])? != Less && at.cmp(cell[1])? != Greater {
                                cuts.push(at);
                            }
                        }
                    }
                    chord_sort(&mut cuts, |at| *at)?;
                    cuts.dedup();
                    let height = |at: ChordAt| -> Result<i64, ()> {
                        let point = chord_point(from, to, at)?;
                        let mut height = base;
                        for (ring, top, bounds) in &self.tops.list {
                            if *top > height
                                && i128::from(*top) - i128::from(base) <= i128::from(STEP) * 1000
                                && chord_within(bounds, point, at.1)?
                                && chord_inside(ring, point, at.1)?
                            {
                                height = *top;
                            }
                        }
                        Ok(height)
                    };
                    for &at in &cuts {
                        if height(at)? != y {
                            return Ok(false);
                        }
                    }
                    for pair in cuts.windows(2) {
                        if height(pair[0].middle(pair[1])?)? != y {
                            return Ok(false);
                        }
                    }
                    covered.push(cell);
                }
            }
        }
        chord_sort(&mut covered, |span| span[0])?;
        let mut end = span[0];
        if covered.is_empty() {
            return Ok(false);
        }
        for interval in covered {
            if interval[0].cmp(end)? == Greater {
                return Ok(false);
            }
            if interval[1].cmp(end)? == Greater {
                end = interval[1];
            }
        }
        Ok(end.cmp(span[1])? != Less)
    }

    /// The terrain of node `id` (the open ground), or `None` when it holds none.
    pub fn of(tree: &Tree, id: Id) -> Result<Option<Terrain>, String> {
        Terrain::read(tree, id, None)
    }

    /// As [`Terrain::of`], only the tiles that meet the box `[x0, z0, x1, z1]` (µm): the ground under one thing.
    pub fn within(tree: &Tree, id: Id, bb: [i64; 4]) -> Result<Option<Terrain>, String> {
        Terrain::read(tree, id, Some(bb))
    }

    /// The box its tiles cover, `[x0, z0, x1, z1]` µm, read from the tiles' keys alone (#3958): `None` when node `id`
    /// holds no terrain.
    pub fn extent(tree: &Tree, id: Id) -> Result<Option<[i64; 4]>, String> {
        let n = tree
            .node(tree.handle(id).ok_or("no such node")?)
            .ok_or("no such node")?;
        let (Some(side), Some(rows)) = (
            n.fields().get(&F_TILE_SIZE).and_then(int),
            n.fields().get(&F_TILES),
        ) else {
            return Ok(None);
        };
        let side = side
            .checked_mul(1000)
            .filter(|s| *s > 0)
            .ok_or("a terrain tile of no size")?;
        let mut bb: Option<[i64; 4]> = None;
        for r in row(rows) {
            let (Some(tx), Some(tz)) = (row(r).first().and_then(int), row(r).get(1).and_then(int))
            else {
                return Err("a terrain tile is [tx, tz, heights, classes]".into());
            };
            let (x0, z0) = (tx.saturating_mul(side), tz.saturating_mul(side));
            let t = [x0, z0, x0.saturating_add(side), z0.saturating_add(side)];
            bb = Some(bb.map_or(t, |b| {
                [
                    b[0].min(t[0]),
                    b[1].min(t[1]),
                    b[2].max(t[2]),
                    b[3].max(t[3]),
                ]
            }));
        }
        Ok(bb)
    }

    fn read(tree: &Tree, id: Id, bb: Option<[i64; 4]>) -> Result<Option<Terrain>, String> {
        let n = tree
            .node(tree.handle(id).ok_or("no such node")?)
            .ok_or("no such node")?;
        let (Some(side), Some(rows)) = (
            n.fields().get(&F_TILE_SIZE).and_then(int),
            n.fields().get(&F_TILES),
        ) else {
            return Ok(None);
        };
        let side = side * 1000;
        if side <= 0 {
            return Err("a terrain tile of no size".into());
        }
        let mut tiles = std::collections::HashMap::new();
        for r in row(rows) {
            let [tx, tz, Value::Bytes(h), Value::Bytes(c)] = row(r) else {
                return Err("a terrain tile is [tx, tz, heights, classes]".into());
            };
            let k = (int(tx).ok_or("a tile's tx")?, int(tz).ok_or("a tile's tz")?);
            let out = |b: [i64; 4]| {
                (k.0 + 1) * side < b[0]
                    || k.0 * side > b[2]
                    || (k.1 + 1) * side < b[1]
                    || k.1 * side > b[3]
            };
            if bb.is_some_and(out) {
                continue;
            }
            let n = c.len().isqrt();
            if n == 0 || n * n != c.len() || h.len() != (n + 1) * (n + 1) * 4 {
                return Err("a terrain tile's heights and classes do not agree".into());
            }
            let heights = h
                .chunks_exact(4)
                .map(|b| i64::from(i32::from_le_bytes([b[0], b[1], b[2], b[3]])) * 1000)
                .collect();
            let tile = Tile {
                n,
                heights,
                classes: c.clone(),
            };
            tiles.insert(k, std::sync::Arc::new(tile));
        }
        Ok(Some(Terrain {
            side,
            tiles,
            tops: Default::default(),
        }))
    }

    /// The same terrain with the tops of the ground cover `covers` (the open ground's frame, µm) over it: inside one,
    /// [`Terrain::height_at`] reads the highest top there when it lies above the terrain. Its tiles stay shared.
    pub fn with_tops(&self, covers: &[Surface]) -> Terrain {
        let mut tops = Tops::default();
        // In one order whatever order the covers came in, so the same covers make the same tops.
        let mut covers: Vec<(&Surface, [i64; 4])> = covers
            .iter()
            .filter(|s| s.ring.len() >= 3)
            .map(|s| {
                let bb = s
                    .ring
                    .iter()
                    .fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |b, p| {
                        [
                            b[0].min(p[0]),
                            b[1].min(p[1]),
                            b[2].max(p[0]),
                            b[3].max(p[1]),
                        ]
                    });
                (s, bb)
            })
            .collect();
        covers.sort_by(|a, b| (a.1, a.0.y, &a.0.ring).cmp(&(b.1, b.0.y, &b.0.ring)));
        for (s, bb) in covers {
            let k = tops.list.len() as u32;
            let c = |v: i64| v.div_euclid(TOP_CELL);
            for i in c(bb[0])..=c(bb[2]) {
                for j in c(bb[1])..=c(bb[3]) {
                    tops.cells.entry((i, j)).or_default().push(k);
                }
            }
            tops.list.push((s.ring.clone(), s.y, bb));
        }
        Terrain {
            side: self.side,
            tiles: self.tiles.clone(),
            tops: std::sync::Arc::new(tops),
        }
    }

    /// The terrain `after` with this one's tiles where they are the same (shared, never copied), its tops none, and the
    /// boxes (`[x0, z0, x1, z1]` µm, one a tile) round the samples and cells that differ, each grown by one cell: the
    /// ground a terrain edit changes (#8366). `None` when the two cannot be compared tile by tile: another tile size,
    /// a tile that came or went, or a tile of other samples a side.
    pub fn changed(&self, after: &Terrain) -> Option<(Terrain, Vec<[i64; 4]>)> {
        if self.side != after.side || self.tiles.len() != after.tiles.len() {
            return None;
        }
        let (mut tiles, mut boxes) = (std::collections::HashMap::new(), Vec::new());
        let mut keys: Vec<&(i64, i64)> = after.tiles.keys().collect();
        keys.sort();
        for k in keys {
            let (old, new) = (self.tiles.get(k)?, &after.tiles[k]);
            if old.n != new.n {
                return None;
            }
            if old.heights == new.heights && old.classes == new.classes {
                tiles.insert(*k, std::sync::Arc::clone(old));
                continue;
            }
            // The samples (n + 1 a side) and cells (n a side) that differ, as the least and most column and row.
            let (n, w) = (new.n, new.n + 1);
            let mut b = [usize::MAX, usize::MAX, 0, 0];
            let mut mark =
                |i: usize, j: usize| b = [b[0].min(i), b[1].min(j), b[2].max(i), b[3].max(j)];
            for j in 0..w {
                for i in 0..w {
                    if old.heights[j * w + i] != new.heights[j * w + i] {
                        mark(i, j);
                    }
                }
            }
            for j in 0..n {
                for i in 0..n {
                    if old.classes.get(j * n + i) != new.classes.get(j * n + i) {
                        mark(i, j);
                        mark(i + 1, j + 1);
                    }
                }
            }
            let step = self.side / n.max(1) as i64;
            let (ox, oz) = (k.0 * self.side, k.1 * self.side);
            boxes.push([
                ox + (b[0] as i64 - 1) * step,
                oz + (b[1] as i64 - 1) * step,
                ox + (b[2] as i64 + 1) * step,
                oz + (b[3] as i64 + 1) * step,
            ]);
            tiles.insert(*k, std::sync::Arc::clone(new));
        }
        Some((
            Terrain {
                side: self.side,
                tiles,
                tops: Default::default(),
            },
            boxes,
        ))
    }

    /// Whether `other` carries the same tops (its tiles aside).
    pub fn same_tops(&self, other: &Terrain) -> bool {
        self.tops == other.tops
    }

    /// Where `other`'s tops differ from these (#6815): the box of each top that one carries and the other does not.
    /// A point outside every box has the same tops over it in both, so a body stands at the same height there.
    pub fn tops_moved(&self, other: &Terrain) -> Vec<[i64; 4]> {
        // Both lists are in [`Terrain::with_tops`]' one order: walked side by side.
        let (a, b) = (&self.tops.list, &other.tops.list);
        let (mut i, mut j, mut out) = (0, 0, Vec::new());
        loop {
            match (a.get(i), b.get(j)) {
                (Some(x), Some(y)) if x == y => (i, j) = (i + 1, j + 1),
                (Some(x), y) if y.is_none_or(|y| (x.2, x.1, &x.0) < (y.2, y.1, &y.0)) => {
                    out.push(x.2);
                    i += 1;
                }
                (_, Some(y)) => {
                    out.push(y.2);
                    j += 1;
                }
                _ => break,
            }
        }
        out
    }

    /// The highest top holding (x, z), µm, if any, however high over the terrain there (#5916, #5984): what a body
    /// stands on there ([`Terrain::height_at`]) and its feet are checked against ([`crate::walk::town::Town::sunk`]).
    /// On a slope a flat cover's low end stands higher over the terrain than its middle; a body there stands on its
    /// top, and the ground is cut along its edge where that is more than a step over what lies beyond ([`high_edges`]).
    pub fn top_over(&self, x: i64, z: i64) -> Option<i64> {
        let ks = self
            .tops
            .cells
            .get(&(x.div_euclid(TOP_CELL), z.div_euclid(TOP_CELL)))?;
        ks.iter()
            .filter_map(|&k| self.tops.list.get(k as usize))
            .filter(|(r, _, b)| {
                b[0] <= x && x <= b[2] && b[1] <= z && z <= b[3] && inside(r, [x, z])
            })
            .map(|(_, y, _)| *y)
            .max()
    }

    /// The cell holding (x, z), µm. A point on a tile's far edge, with no tile beyond, is on the tile's last cell.
    fn at(&self, x: i64, z: i64) -> Option<At<'_>> {
        let key = |p: i64| p.div_euclid(self.side);
        let (mut tx, mut tz) = (key(x), key(z));
        if !self.tiles.contains_key(&(tx, tz)) && x.rem_euclid(self.side) == 0 {
            tx -= 1;
        }
        if !self.tiles.contains_key(&(tx, tz)) && z.rem_euclid(self.side) == 0 {
            tz -= 1;
        }
        let tile: &Tile = self.tiles.get(&(tx, tz))?;
        let cell = self.side / tile.n as i64;
        let (fx, fz) = (x - tx * self.side, z - tz * self.side);
        let last = tile.n as i64 - 1;
        let (i, j) = ((fx / cell).min(last), (fz / cell).min(last));
        Some(At {
            tile,
            i: i as usize,
            j: j as usize,
            u: fx - i * cell,
            v: fz - j * cell,
        })
    }

    /// The heights at a cell's four corners, µm: (i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1).
    fn corners(a: &At) -> [i64; 4] {
        let w = a.tile.n + 1;
        let h = |i: usize, j: usize| a.tile.heights[j * w + i];
        [
            h(a.i, a.j),
            h(a.i + 1, a.j),
            h(a.i, a.j + 1),
            h(a.i + 1, a.j + 1),
        ]
    }

    /// The ground's height at (x, z), µm: bilinear between the four samples of the cell holding it, as today's
    /// `Terrain.sample` reads a tile, rounded to the nearest micrometre; inside ground cover whose top lies above
    /// that, the top ([`Terrain::with_tops`], [`Terrain::top_over`]).
    pub fn height_at(&self, x: i64, z: i64) -> Option<i64> {
        let h = self.terrain_at(x, z)?;
        if self.tops.list.is_empty() {
            return Some(h);
        }
        Some(self.top_over(x, z).map_or(h, |t| t.max(h)))
    }

    /// The terrain's own height at (x, z), µm, its tops aside.
    fn terrain_at(&self, x: i64, z: i64) -> Option<i64> {
        let a = self.at(x, z)?;
        let s = i128::from(self.side / a.tile.n as i64);
        let [h00, h10, h01, h11] = Self::corners(&a).map(i128::from);
        let (u, v) = (i128::from(a.u), i128::from(a.v));
        let sum = h00 * (s - u) * (s - v) + h10 * u * (s - v) + h01 * (s - u) * v + h11 * u * v;
        let d = s * s;
        i64::try_from((sum + d / 2).div_euclid(d)).ok()
    }

    /// Where a rectangle (µm) first crosses a tile or sample boundary: the part before it and the rest. `None`
    /// when it lies in one cell, where the terrain is one bilinear patch, bounded by its four corners. Both sides
    /// of a seam retain their own interpolant.
    fn split(&self, b: [i64; 4]) -> Option<([i64; 4], [i64; 4])> {
        let [x, z, ..] = b;
        let tile = self.at(x, z);
        let outer = !self
            .tiles
            .contains_key(&(x.div_euclid(self.side), z.div_euclid(self.side)));
        let edge = |p: i64| {
            let offset = p.rem_euclid(self.side);
            let end = p - offset + self.side;
            // At an outer seam Terrain::at may use the preceding
            // tile right on the edge. Keep that row or column alone.
            if outer && offset == 0 {
                return p + 1;
            }
            let Some(tile) = tile.as_ref().map(|a| a.tile) else {
                return end;
            };
            let s = self.side / tile.n as i64;
            let next = offset / s + 1;
            if next >= tile.n as i64 {
                end
            } else {
                p - offset + next * s
            }
        };
        for k in 0..2 {
            let split = edge(b[k]);
            if split <= b[k + 2] {
                let (mut left, mut right) = (b, b);
                left[k + 2] = split - 1;
                right[k] = split;
                return Some((left, right));
            }
        }
        None
    }

    /// The terrain's own heights at a rectangle's four corners, µm: 0 where no tile lies.
    fn at_corners(&self, [x, z, u, v]: [i64; 4]) -> [i64; 4] {
        [(x, z), (x, v), (u, z), (u, v)].map(|(x, z)| self.terrain_at(x, z).unwrap_or(0))
    }

    /// A height the terrain lies nowhere below in a rectangle (µm), µm: the lowest corner of its parts, each in
    /// one cell, 0 where no tile lies. It reads the samples under the rectangle alone, and exactly what
    /// [`Terrain::above`] reads there: over a limit this is above, `above` finds the whole rectangle high (#8713).
    pub(super) fn lowest(&self, b: [i64; 4]) -> i64 {
        let (mut low, mut rest) = (i64::MAX, vec![b]);
        while let Some(b) = rest.pop() {
            match self.split(b) {
                Some((left, right)) => rest.extend([left, right]),
                None => low = self.at_corners(b).into_iter().fold(low, i64::min),
            }
        }
        low
    }

    /// Portions of a rectangle (µm) whose terrain can rise above a limit. A
    /// bilinear patch is bounded by its four corners. Split only the cells
    /// straddling the contour, conservatively enclosing it to 32 mm.
    pub(super) fn above(&self, b: [i64; 4], limit: i64, mut high: impl FnMut([i64; 4])) {
        fn visit(t: &Terrain, b: [i64; 4], limit: i64, high: &mut impl FnMut([i64; 4])) {
            // Split at each tile or sample boundary before using the corner bound.
            if let Some((left, right)) = t.split(b) {
                visit(t, left, limit, high);
                visit(t, right, limit, high);
                return;
            }
            let [x, z, u, v] = b;
            let heights = t.at_corners(b);
            if heights.iter().all(|h| *h <= limit) {
                return;
            }
            if heights.iter().all(|h| *h > limit) || (u - x).max(v - z) <= 32_000 {
                high(b);
                return;
            }
            let k = usize::from(v - z > u - x);
            let (mut left, mut right) = (b, b);
            left[k + 2] = b[k] + (b[k + 2] - b[k]) / 2;
            right[k] = left[k + 2] + 1;
            visit(t, left, limit, high);
            visit(t, right, limit, high);
        }
        visit(self, b, limit, &mut high);
    }

    /// The slope of the cell holding (x, z): its mean rise across x and across z, combined, in parts per million
    /// (1,000,000 is a rise of a metre over a metre).
    pub fn slope_at(&self, x: i64, z: i64) -> Option<i64> {
        let a = self.at(x, z)?;
        let s = self.side / a.tile.n as i64;
        let [h00, h10, h01, h11] = Self::corners(&a);
        // Twice the mean rise over the cell's width, scaled to parts per million.
        let gx = i128::from(h10 - h00 + h11 - h01) * 500_000 / i128::from(s);
        let gz = i128::from(h01 - h00 + h11 - h10) * 500_000 / i128::from(s);
        i64::try_from((gx * gx + gz * gz).isqrt()).ok()
    }

    /// The class byte of the cell holding (x, z).
    pub fn class_at(&self, x: i64, z: i64) -> Option<u8> {
        let a = self.at(x, z)?;
        a.tile.classes.get(a.j * a.tile.n + a.i).copied()
    }

    /// The open ground's height at (x, z) under something at height `y`, µm: of the terrain's height (`t`) and 0, the
    /// nearer `y` (#3227). The open ground is the terrain; over water, where `t` carries the covers' tops
    /// ([`Terrain::with_tops`]), ground cover (a pier, a shore) is at its top, as the mover reads it (#5984), and on the
    /// terrain alone the bed lies far below and 0 is the nearer; 0 off the terrain or with none.
    pub fn ground(t: Option<&Terrain>, x: i64, z: i64, y: i64) -> i64 {
        match t.and_then(|t| t.height_at(x, z)) {
            Some(h) if (y - h).abs() < y.abs() => h,
            _ => 0,
        }
    }

    /// The tiles held.
    pub fn tiles(&self) -> usize {
        self.tiles.len()
    }
}

/// A rigid move from one frame to another, micrometres (T4's integer arithmetic).
#[derive(Clone, Copy, Debug)]
pub struct Xform {
    pub pos: Vec3,
    pub rot: Quat,
}

impl Xform {
    pub const IDENTITY: Xform = Xform {
        pos: Vec3::ZERO,
        rot: Quat::IDENTITY,
    };

    pub fn point(&self, p: Vec3) -> Result<Vec3, String> {
        let r = self.rot.rotate(p).map_err(|e| format!("{e:?}"))?;
        self.pos.plus(r).map_err(|e| format!("{e:?}"))
    }

    fn then(&self, child: Xform) -> Result<Xform, String> {
        Ok(Xform {
            pos: self.point(child.pos)?,
            rot: self.rot.then(child.rot).map_err(|e| format!("{e:?}"))?,
        })
    }
}

fn kind_of(tree: &Tree, h: Handle) -> String {
    tree.node(h)
        .map(|n| plain(n.kind().as_str()).to_owned())
        .unwrap_or_default()
}

/// The move from node `from` to its ancestor `frame` (the poses between, composed from the top down).
pub fn xform_to(tree: &Tree, from: Handle, frame: Handle) -> Result<Xform, String> {
    let mut chain = Vec::new();
    let mut at = from;
    while at != frame {
        let n = tree.node(at).ok_or("a node that is gone")?;
        let p = n.place().ok_or("a node outside the frame")?;
        let parent = n
            .parent()
            .and_then(|p| tree.handle(p))
            .ok_or("a node outside the frame")?;
        // A thing in a slot stands from the slot's point (T4's carry, as the import writes it since #3285).
        let point = match n.slot() {
            Some(sl) => slot_point(tree, parent, sl).ok_or("a slot its parent does not have")?,
            None => Vec3::ZERO,
        };
        chain.push(Xform {
            pos: point.plus(p.position).map_err(|e| format!("{e:?}"))?,
            rot: p.orientation,
        });
        at = parent;
    }
    let mut x = Xform::IDENTITY;
    for c in chain.iter().rev() {
        x = x.then(*c)?;
    }
    Ok(x)
}

/// Slot `n`'s point (`F_SLOTS`' `[n, x, y, z, …]` mm, the thing's frame) of node `h`, µm.
pub fn slot_point(tree: &Tree, h: Handle, n: u64) -> Option<Vec3> {
    let node = tree.node(h)?;
    let rows = node.fields().get(&F_SLOTS).map(row)?;
    rows.iter().map(row).find_map(|r| {
        (r.first().and_then(int)? == i64::try_from(n).ok()?).then_some(())?;
        let at = |k: usize| r.get(k).and_then(um);
        Some(Vec3::new(at(1)?, at(2)?, at(3)?))
    })
}

/// #7748: where a thing goes in slot `n` of a thing whose slots field (`F_SLOTS`) is `slots`, as its own pose in the
/// slot: its offset from the slot's point, µm, and its turn. The world's one choice of a place, for a creator's place, a
/// Soul's put and a seeded holder alike: the first of the slot's places (its row's places, from its ninth value on, mm
/// in the thing's frame) that no holder stands at (`taken`, the holders' own offsets); a slot that names none has its
/// point as its one place. In a slot whose row says what it holds hangs (its seventh value, how far below the place the
/// middle hangs, mm), the thing hangs by its shorter side, that far below: its depth (+z) turned down, a quarter about
/// its width; or, when the eighth value is 1, its width (+x) turned down and its depth along the width's line (x to y,
/// y to z, z to x). `None` when every place is taken, or the slot is not in the field.
pub fn slot_spot(slots: &Value, n: u64, taken: &[Vec3]) -> Option<(Vec3, Quat)> {
    let (spots, turn) = slot_spots(slots, n)?;
    spots
        .into_iter()
        .find(|o| !taken.iter().any(|t| same_spot(*t, *o)))
        .map(|o| (o, turn))
}

/// How many things slot `n` of a thing whose slots field (`F_SLOTS`) is `slots` holds: its row's sixth value (the
/// entry's `most`, else 1); `None` when the slot is not in the field.
pub fn slot_most(slots: &Value, n: u64) -> Option<u64> {
    let r = row(slots)
        .iter()
        .map(row)
        .find(|r| r.first().and_then(int) == i64::try_from(n).ok())?;
    r.get(5)
        .and_then(int)
        .and_then(|m| u64::try_from(m).ok())
        .or(Some(1))
}

/// Every place of slot `n` as [`slot_spot`] gives one (offsets from the slot's point, µm), with the turn what it holds
/// is given; `None` when the slot is not in the field. Whether the slot names places or hangs: its row is longer than
/// six values.
pub fn slot_spots(slots: &Value, n: u64) -> Option<(Vec<Vec3>, Quat)> {
    let r = row(slots)
        .iter()
        .map(row)
        .find(|r| r.first().and_then(int) == i64::try_from(n).ok())?;
    let at = |k: usize| r.get(k).and_then(um);
    let point = Vec3::new(at(1)?, at(2)?, at(3)?);
    let drop = r.get(6).and_then(um).unwrap_or(0);
    let width_down = r.get(7).and_then(int) == Some(1);
    let places: Vec<Vec3> = match r.get(8..).filter(|p| p.len() >= 3) {
        Some(p) => p
            .chunks_exact(3)
            .map(|c| Some(Vec3::new(um(&c[0])?, um(&c[1])?, um(&c[2])?)))
            .collect::<Option<_>>()?,
        None => vec![point],
    };
    let turn = match (drop > 0, width_down) {
        // a third of a turn about (1, 1, 1): x to y, y to z, z to x
        (true, true) => Quat::new(1 << 29, 1 << 29, 1 << 29, 1 << 29).ok()?,
        (true, false) => {
            let [w, _, y, _] = Quat::from_yaw_mdeg(90_000).ok()?.parts();
            Quat::new(w, y, 0, 0).ok()?
        }
        (false, _) => Quat::IDENTITY,
    };
    let spots = places
        .into_iter()
        .map(|p| Vec3::new(p.x - point.x, p.y - point.y - drop, p.z - point.z))
        .collect();
    Some((spots, turn))
}

/// Within a millimetre on every axis is the same place in a slot.
pub fn same_spot(a: Vec3, b: Vec3) -> bool {
    a.apart(b) < 1_000
}

/// Whether slot `n`'s row names places or says what it holds hangs (#7748): longer than six values.
pub fn slot_has_places(slots: &Value, n: u64) -> bool {
    row(slots)
        .iter()
        .map(row)
        .any(|r| r.first().and_then(int) == i64::try_from(n).ok() && r.len() > 6)
}

/// The own offsets of the things slot `n` of node `h` holds now (#7748: the places [`slot_spot`] counts as taken).
pub fn slot_holders(tree: &Tree, h: Handle, n: u64) -> Vec<Vec3> {
    tree.children(h)
        .unwrap_or(&[])
        .iter()
        .filter_map(|c| tree.node(*c))
        .filter(|c| c.slot() == Some(n))
        .filter_map(|c| c.place().map(|p| p.position))
        .collect()
}

/// Each slot of node `h` and its point in the frame of its ancestor `frame`, µm (none when it has no slots).
pub fn slot_points(tree: &Tree, h: Handle, frame: Handle) -> Result<Vec<(u64, Vec3)>, String> {
    let Some(v) = tree.node(h).and_then(|n| n.fields().get(&F_SLOTS).cloned()) else {
        return Ok(Vec::new());
    };
    let x = xform_to(tree, h, frame)?;
    let mut out = Vec::new();
    for r in row(&v).iter().map(row) {
        let Some(n) = r.first().and_then(int).and_then(|n| u64::try_from(n).ok()) else {
            continue;
        };
        if let Some(p) = slot_point(tree, h, n) {
            out.push((n, x.point(p)?));
        }
    }
    Ok(out)
}

/// The boxes of every node of the subtree at `h`, in the frame of its ancestor `frame`. A node below `h` held in a slot
/// its parent gives no point (a body standing in a stage's place, a carried load: [`carried`]) is not one of `h`'s own
/// boxes and is passed over with what it holds, as the cut passes it over: a restart, which finds bodies held in a
/// thing's places, reads the thing's boxes as a first start does (#6821).
pub fn solids_under(tree: &Tree, h: Handle, frame: Handle) -> Result<Vec<Solid>, String> {
    let mut out = Vec::new();
    let mut stack = vec![h];
    while let Some(at) = stack.pop() {
        if at != h && carried(tree, at) {
            continue;
        }
        solids_of(tree, at, &xform_to(tree, at, frame)?, &mut out)?;
        stack.extend(tree.children(at).unwrap_or(&[]).iter().copied());
    }
    Ok(out)
}

fn int(v: &Value) -> Option<i64> {
    match v {
        Value::Uint(u) => i64::try_from(*u).ok(),
        Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    }
}

/// The most mm a length or a coordinate of a node's field may be here: 1000 km. Past it, the µm arithmetic would leave
/// `i64` (release builds check overflow), so such a value is no value (#3697 review).
const MM_MOST: i64 = 1_000_000_000;

/// A field's mm as µm: `None` when it is no whole number or beyond [`MM_MOST`].
fn um(v: &Value) -> Option<i64> {
    int(v).filter(|n| n.abs() <= MM_MOST).map(|n| n * 1000)
}

fn row(v: &Value) -> &[Value] {
    match v {
        Value::Array(a) => a,
        _ => &[],
    }
}

fn ring_mm(v: &Value) -> Result<Vec<Xz>, String> {
    row(v)
        .iter()
        .map(|p| match row(p) {
            [x, z, ..] => Ok([
                um(x).ok_or("a point, whole mm within the world")?,
                um(z).ok_or("a point, whole mm within the world")?,
            ]),
            _ => Err("a point is [x, z]".to_owned()),
        })
        .collect()
}

fn on_plane(x: &Xform, p: Xz, y: i64) -> Result<Vec3, String> {
    x.point(Vec3::new(p[0], y, p[1]))
}

fn yaw(mdeg: i64) -> Result<Quat, String> {
    Quat::from_yaw_mdeg(mdeg).map_err(|e| format!("{e:?}"))
}

/// The most a thing may measure across, µm, and still block the ground under its seats or its top ([`under_slots`]):
/// a campfire's ring of logs (4.5 m), a swing set or a hammock between its posts stay walkable among their own boxes.
pub const UNDER_MOST: i64 = 3_000_000;

thread_local! {
    /// Set only by [`without_under_boxes`]: the ground as it was before the boxes under slots, to measure them.
    static UNDER_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Runs `f` with no box under any thing's slots on this thread: the ground as before them, for a check that compares
/// the two (no piece of ground newly sealed off). The engine never calls it.
pub fn without_under_boxes<R>(f: impl FnOnce() -> R) -> R {
    UNDER_OFF.with(|c| c.set(true));
    let r = f();
    UNDER_OFF.with(|c| c.set(false));
    r
}

/// The boxes of node `h` (an N1 `solids` row each), moved into the frame by `x`, and the box under its slots or its
/// top ([`under_slots`]) when it has one.
fn solids_of(tree: &Tree, h: Handle, x: &Xform, out: &mut Vec<Solid>) -> Result<(), String> {
    solids_with_tops(tree, h, x, out, None)
}

// Collision envelopes and actual horizontal faces share the exact composed reader pose.
fn solids_with_tops(
    tree: &Tree,
    h: Handle,
    x: &Xform,
    out: &mut Vec<Solid>,
    mut tops: Option<&mut Vec<Solid>>,
) -> Result<(), String> {
    let Some(node) = tree.node(h) else {
        return Ok(());
    };
    let fields = node.fields();
    if !fields.contains_key(&F_SOLIDS) {
        return Ok(());
    }
    let loose = replica::kinds::defined::carried_of(tree, node.kind().as_str(), fields);
    out.extend(
        replica::kinds::solid::now(fields, x.pos, x.rot)?
            .into_iter()
            .map(|b| Solid {
                ring: b.ring,
                y0: b.y0,
                y1: b.y1,
                loose,
            }),
    );
    if let Some(tops) = tops.as_deref_mut() {
        tops.extend(
            replica::kinds::solid::tops(fields, x.pos, x.rot)?
                .into_iter()
                .map(|b| Solid {
                    ring: b.ring,
                    y0: b.y0,
                    y1: b.y1,
                    loose,
                }),
        );
    }
    if replica::kinds::solid::tilted(x.rot).map_err(|e| e.to_string())? {
        return Ok(());
    }
    // Only level boxes supply synthetic infill under their slots or tops.
    let legs: Vec<_> = replica::kinds::solid::now(fields, Vec3::ZERO, Quat::IDENTITY)?
        .into_iter()
        .map(|s| (s.ring, s.y0, s.y1))
        .collect();
    if let Some(([x0, z0, x1, z1], y0, y1)) = under_slots(tree, h, &legs) {
        let c = |u: i64, v: i64| on_plane(x, [u, v], 0).map(|p| [p.x, p.z]);
        let lift = on_plane(x, [(x0 + x1) / 2, (z0 + z1) / 2], 0)?.y;
        let infill = Solid {
            ring: [c(x0, z0)?, c(x1, z0)?, c(x1, z1)?, c(x0, z1)?],
            y0: y0 + lift,
            y1: y1 + lift,
            loose,
        };
        if let Some(tops) = tops {
            tops.push(infill.clone());
        }
        out.push(infill);
    }
    Ok(())
}

/// The box under the seats or the top of node `h` ([`under_slots`]), in its own frame, from its own boxes as they stand
/// level: `[x0, z0, x1, z1]` and its height span, µm. None where it has none.
pub fn under_top(tree: &Tree, h: Handle) -> Option<([i64; 4], i64, i64)> {
    let fields = tree.node(h)?.fields();
    let legs: Vec<_> = replica::kinds::solid::now(fields, Vec3::ZERO, Quat::IDENTITY)
        .ok()?
        .into_iter()
        .map(|s| (s.ring, s.y0, s.y1))
        .collect();
    under_slots(tree, h, &legs)
}

/// The box under the seats or the top of node `h`, in its own frame: `[x0, z0, x1, z1]` and its height span, µm. A
/// thing's boxes are its parts at least 0.3 m tall (kit/2's colliders), so a bench's are its end legs and a table's
/// its four legs: its seat plank or its top blocks nothing, and a body walked to it would stand inside it. So a thing
/// with a slot above a step and within the body's height ([`STEP`] to [`BODY_HIGH`]: a seat, a surface, a bunk) also
/// blocks the box its legs (its boxes that start below that slot) span, from their foot up to its highest such slot.
/// A thing with no such slot whose boxes all end above a step and within the body's height, and do not stand in one
/// line (a table laid for a meal, a sink: #5726), blocks the box they span up to where they end, which holds up its
/// top: a body never stands under a top whose own part is too thin to be a box. Two posts in a line (a gate whose leaf
/// is a door, not a box) are no such thing: the way between them stays open.
/// The box is the legs' whole span, never taken in: a leg's own cut then never reaches past the box's, so two such
/// things close together (a bench 950 mm from its table) block the strip between them as one, never leaving a pocket
/// of ground sealed off by their legs (measured: a 140 mm inset sealed 13 pockets on Eden and Mars camp, none
/// without; `tests/under_seats.rs`). Not a thing with fewer than two legs (its one box is all it spans), one more than
/// [`UNDER_MOST`] across, one that holds a floor (a building), one whose kind's entry says `geometry.under: "open"`
/// (it carries [`F_UNDER_OPEN`]: a rack's parts, a frame stand), nor one with a slot
/// inside that box no higher than a step (a place to stand in it: a kiosk's vendor, a bookshelf's bottom shelf). A
/// walk to it ends beside it, as at any box (N9's spots, C15's reach), and its seats' stand points, measured against
/// this ground when they are registered, are moved clear of it, never into a sealed pocket.
fn under_slots(
    tree: &Tree,
    h: Handle,
    legs: &[([Xz; 4], i64, i64)],
) -> Option<([i64; 4], i64, i64)> {
    // A thing whose kind says its ground stays open (a rack's parts hold joined parts in their slots, never a seat or a
    // top, and Souls build and take them down from inside): never a box under it, whatever its slots' heights.
    let fields = tree.node(h)?.fields();
    if fields.contains_key(&F_UNDER_OPEN) || UNDER_OFF.with(|c| c.get()) {
        return None;
    }
    let slots: Vec<Vec3> = fields
        .get(&F_SLOTS)
        .map(row)
        .unwrap_or_default()
        .iter()
        .filter_map(|r| {
            let r = row(r);
            let at = |k: usize| r.get(k).and_then(um);
            Some(Vec3::new(at(1)?, at(2)?, at(3)?))
        })
        .collect();
    let within = |y: &i64| *y > STEP * 1000 && *y <= BODY_HIGH * 1000;
    // A thing with no seat or surface slot whose boxes all end within the body's height holds up what lies on them
    // there (#5726: a table's top, under 0.3 m and so no box of its own): the top is where its boxes end.
    let tops = || legs.iter().map(|(_, _, y1)| *y1);
    // Only boxes standing off one line hold a top: two posts in a line (a gate's) leave the way between them open.
    let top = match slots.iter().map(|p| p.y).filter(within).max() {
        Some(top) => top,
        None => tops()
            .max()
            .filter(|_| tops().all(|y| within(&y)) && off_one_line(legs))?,
    };
    let under: Vec<&([Xz; 4], i64, i64)> = legs.iter().filter(|(_, y0, _)| *y0 < top).collect();
    if under.len() < 2 {
        return None;
    }
    let mut bb = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    for p in under.iter().flat_map(|(r, _, _)| r) {
        bb = [
            bb[0].min(p[0]),
            bb[1].min(p[1]),
            bb[2].max(p[0]),
            bb[3].max(p[1]),
        ];
    }
    if bb[2] - bb[0] > UNDER_MOST || bb[3] - bb[1] > UNDER_MOST {
        return None;
    }
    let stand_in = slots.iter().any(|p| {
        p.y <= STEP * 1000 && (bb[0]..=bb[2]).contains(&p.x) && (bb[1]..=bb[3]).contains(&p.z)
    });
    let building = tree
        .children(h)
        .unwrap_or(&[])
        .iter()
        .any(|&c| kind_of(tree, c) == FLOOR);
    if stand_in || building {
        return None;
    }
    let y0 = under.iter().map(|(_, y0, _)| *y0).min()?;
    Some((bb, y0, top))
}

/// Whether the middles of boxes `legs` stand off one line: some middle lies more than [`OFF_LINE`] from the line
/// through the two farthest apart.
fn off_one_line(legs: &[([Xz; 4], i64, i64)]) -> bool {
    let mids: Vec<[i128; 2]> = legs
        .iter()
        .map(|(r, _, _)| {
            let s = |k: usize| r.iter().map(|p| i128::from(p[k])).sum::<i128>() / 4;
            [s(0), s(1)]
        })
        .collect();
    let gap = |a: [i128; 2], b: [i128; 2]| (a[0] - b[0]).pow(2) + (a[1] - b[1]).pow(2);
    let Some((a, b)) = mids
        .iter()
        .flat_map(|a| mids.iter().map(move |b| (*a, *b)))
        .max_by_key(|(a, b)| gap(*a, *b))
    else {
        return false;
    };
    let len = gap(a, b).isqrt();
    len > 0
        && mids.iter().any(|p| {
            let cross = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
            cross.abs() > i128::from(OFF_LINE) * len
        })
}

/// How far a box's middle must lie off the line through the others, µm, for [`under_slots`] to read them as holding a
/// top rather than standing in a row.
const OFF_LINE: i64 = 100_000;

/// Whether floor `floor` is ground now: every floor is, but one marked [`F_WHILE_JOINED`] only while a part linked
/// to its thing, beside it in the same parent (a beam beside a frame in its bay, joined to it), sits at the floor's
/// height in the thing's frame, within half that part's own height (its walk boxes', none: exactly), and while
/// nothing else in that parent lies over it within a standing body's height ([`BODY_HIGH`]): a box of another part,
/// or another part's floor (a sheet's top). A frame's standing place is there while a beam braces the frame at that
/// level, and gone once the beam comes out; one on a frame's inner face, under a deck, is never there.
pub fn braced(tree: &Tree, floor: Handle) -> bool {
    let marked = tree
        .node(floor)
        .is_some_and(|n| n.fields().contains_key(&F_WHILE_JOINED));
    if !marked {
        return true;
    }
    joined_at(tree, floor) && headroom(tree, floor)
}

/// A floor's rectangle in the frame of its thing's parent: [x0, z0, x1, z1] and its height, µm (none for a floor with
/// no surfaces).
fn plan_in_parent(tree: &Tree, floor: Handle, frame: Handle) -> Option<([i64; 4], i64)> {
    let n = tree.node(floor)?;
    let thing = tree.handle(n.parent()?)?;
    let x = xform_to(tree, thing, frame).ok()?;
    let rows = n.fields().get(&F_SURFACES)?;
    let mut bb = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    let mut top = None;
    for sfc in row(rows) {
        let [y, ring] = row(sfc) else { continue };
        let y = um(y)?;
        for p in ring_mm(ring).ok()? {
            let q = on_plane(&x, p, y).ok()?;
            bb = [
                bb[0].min(q.x),
                bb[1].min(q.z),
                bb[2].max(q.x),
                bb[3].max(q.z),
            ];
            top = Some(top.map_or(q.y, |t: i64| t.max(q.y)));
        }
    }
    Some((bb, top?))
}

/// Whether nothing in the parent of floor `floor`'s thing, other than the thing, lies over the floor within a standing
/// body's height (see [`braced`]).
fn headroom(tree: &Tree, floor: Handle) -> bool {
    let Some(thing) = tree
        .node(floor)
        .and_then(|n| n.parent())
        .and_then(|p| tree.handle(p))
    else {
        return false;
    };
    let Some(parent) = tree
        .node(thing)
        .and_then(|n| n.parent())
        .and_then(|p| tree.handle(p))
    else {
        return true;
    };
    let Some((bb, y)) = plan_in_parent(tree, floor, parent) else {
        return false;
    };
    let over = |r: [i64; 4], y0: i64| {
        y0 > y
            && y0 < y + BODY_HIGH * 1000
            && r[0] < bb[2]
            && r[2] > bb[0]
            && r[1] < bb[3]
            && r[3] > bb[1]
    };
    for &sib in tree.children(parent).unwrap_or(&[]) {
        if sib == thing {
            continue;
        }
        if let Ok(boxes) = solids_under(tree, sib, parent)
            && boxes.iter().any(|b| {
                let xs = b.ring.iter().map(|p| p[0]);
                let zs = b.ring.iter().map(|p| p[1]);
                let r = [
                    xs.clone().min().unwrap_or(0),
                    zs.clone().min().unwrap_or(0),
                    xs.max().unwrap_or(0),
                    zs.max().unwrap_or(0),
                ];
                over(r, b.y0)
            })
        {
            return false;
        }
        for &c in tree.children(sib).unwrap_or(&[]) {
            if kind_of(tree, c) == FLOOR
                && let Some((r, top)) = plan_in_parent(tree, c, parent)
                && over(r, top)
            {
                return false;
            }
        }
    }
    true
}

/// Whether floor `floor` is not marked [`F_WHILE_JOINED`], or a part joined to its thing sits at its height (see
/// [`braced`]).
fn joined_at(tree: &Tree, floor: Handle) -> bool {
    let Some(n) = tree.node(floor) else {
        return false;
    };
    if !n.fields().contains_key(&F_WHILE_JOINED) {
        return true;
    }
    let Some(y) = n
        .fields()
        .get(&F_SURFACES)
        .and_then(|v| row(v).first())
        .and_then(|s| row(s).first())
        .and_then(um)
    else {
        return false;
    };
    let Some((thing, th)) = n.parent().and_then(|p| Some((p, tree.handle(p)?))) else {
        return false;
    };
    let parent = tree.node(th).and_then(|t| t.parent());
    tree.links_at(thing).iter().any(|e| {
        let Some((_, ends, ..)) = tree.link(e.link) else {
            return false;
        };
        let other = if ends[0] == thing { ends[1] } else { ends[0] };
        let Some(oh) = tree.handle(other) else {
            return false;
        };
        let Some(o) = tree.node(oh) else {
            return false;
        };
        let Some(ph) = parent.filter(|p| o.parent() == Some(*p) && o.slot().is_some()) else {
            return false;
        };
        let Some(ph) = tree.handle(ph) else {
            return false;
        };
        // Both read in the parent's frame: the part's place, and the floor's height on its thing.
        let (Ok(at), Ok(on)) = (xform_to(tree, oh, ph), xform_to(tree, th, ph)) else {
            return false;
        };
        let Ok(level) = on.point(Vec3::new(0, y, 0)) else {
            return false;
        };
        // Half the part's own height, from its walk boxes ([cx, cz, hx, hz, yaw, y0, y1, ...] mm).
        let half = o
            .fields()
            .get(&F_SOLIDS)
            .map(|v| {
                row(v)
                    .iter()
                    .filter_map(|b| match row(b) {
                        [_, _, _, _, _, y0, y1, ..] => Some(um(y1)? - um(y0)?),
                        _ => None,
                    })
                    .max()
                    .unwrap_or(0)
                    / 2
            })
            .unwrap_or(0);
        (at.pos.y - level.y).abs() <= half
    })
}

/// A floor's surfaces (N1's `F_SURFACES`, in the frame of the floor's thing), moved by `x`: none while it is not
/// [`braced`].
fn surfaces_of(tree: &Tree, floor: Handle, x: &Xform) -> Result<Vec<Surface>, String> {
    if !braced(tree, floor) {
        return Ok(Vec::new());
    }
    let Some(v) = tree
        .node(floor)
        .and_then(|n| n.fields().get(&F_SURFACES).cloned())
    else {
        return Ok(Vec::new());
    };
    row(&v)
        .iter()
        .map(|s| match row(s) {
            [y, ring] => {
                let y = um(y).ok_or("a surface's y")?;
                let ring = ring_mm(ring)?
                    .into_iter()
                    .map(|p| on_plane(x, p, y).map(|q| [q.x, q.z]))
                    .collect::<Result<_, _>>()?;
                Ok(Surface {
                    y: on_plane(x, [0, 0], y)?.y,
                    ring,
                })
            }
            _ => Err("a surface is [y, ring]".to_owned()),
        })
        .collect()
}

/// How far the surface `s` (in the open ground's frame) lies above the open ground under the middle of its ring
/// ([`Terrain::ground`], #3227).
pub fn above_ground(t: Option<&Terrain>, s: &Surface) -> i64 {
    let n = s.ring.len().max(1) as i64;
    let (x, z) = s
        .ring
        .iter()
        .fold((0, 0), |(x, z), p| (x + p[0] / n, z + p[1] / n));
    s.y - Terrain::ground(t, x, z, s.y)
}

/// The stretches of ground cover `c`'s edge (the open ground's frame, µm; #5984) where its top stands more than a
/// [`STEP`] over what lies just beyond it: the terrain (`raw`, its tops aside; 0 off it) or another cover's top
/// (`lifted`, the terrain with the covers' tops). On a slope a flat cover's low end stands higher over the terrain than
/// its middle: nobody steps on or off there, and the cut takes the ground along it as along a footprint's edge. Where
/// a water lies beyond (`waters`: a pier's edge over the sea) the edge is left as it is. Each stretch runs from the last
/// sample before it to the first after, every 250 mm.
pub fn high_edges(raw: &Terrain, lifted: &Terrain, waters: &[Water], c: &Surface) -> Vec<(Xz, Xz)> {
    const EVERY: i64 = 250_000;
    const BEYOND: i64 = 50_000;
    let mut out = Vec::new();
    let near = waters_near(waters, &c.ring, BEYOND);
    let n = c.ring.len();
    for k in 0..n {
        let (a, b) = (c.ring[k], c.ring[(k + 1) % n]);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let len = i64::try_from((i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt())
            .unwrap_or(i64::MAX);
        if len == 0 {
            continue;
        }
        let steps = (len / EVERY).max(1);
        let at = |i: i64| [a[0] + dx * i / steps, a[1] + dz * i / steps];
        let normal = [dz * BEYOND / len, -dx * BEYOND / len];
        let high = |p: Xz| {
            let mut q = [p[0] + normal[0], p[1] + normal[1]];
            if inside(&c.ring, q) {
                q = [p[0] - normal[0], p[1] - normal[1]];
            }
            if wet(near.iter().copied(), q) {
                return false;
            }
            let ground = raw.height_at(q[0], q[1]).unwrap_or(0);
            let beyond = lifted
                .top_over(q[0], q[1])
                .map_or(ground, |t| t.max(ground));
            c.y - beyond > STEP * 1000
        };
        let mut run: Option<Xz> = None;
        let mut before = a;
        for i in 0..=steps {
            let p = at(i);
            match (run, high(p)) {
                (None, true) => run = Some(before),
                (Some(s0), false) => {
                    out.push((s0, p));
                    run = None;
                }
                _ => {}
            }
            before = p;
        }
        if let Some(s0) = run {
            out.push((s0, b));
        }
    }
    out
}

/// The waters of `waters` that can be [`wet`] at a point within `by` of ring `ring`'s edge or inside it: a water whose
/// bounds come that near (its ring's, or its line's grown by half its width, of either sign as [`wet`] squares it,
/// each with a margin for the rounding in
/// [`wet`]). [`high_edges`] asks only these at every sample round a cover's edge, not every water (#7650).
fn waters_near<'a>(waters: &'a [Water], ring: &[Xz], by: i64) -> Vec<&'a Water> {
    let grow = |b: [i64; 4], by: i64| [b[0] - by, b[1] - by, b[2] + by, b[3] + by];
    let reach = grow(xz_bounds(ring), by + 16);
    waters
        .iter()
        .filter(|w| {
            let ring = w.ring.len() >= 3 && meets(xz_bounds(&w.ring), reach);
            let line = w.line.len() >= 2
                && meets(grow(xz_bounds(&w.line), (w.width / 2).abs() + 16), reach);
            ring || line
        })
        .collect()
}

/// The bounds of `pts`, `[min x, min z, max x, max z]`; nothing for no points.
fn xz_bounds(pts: &[Xz]) -> [i64; 4] {
    pts.iter()
        .fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        })
}

/// Whether bounds `a` and `b` meet (edges included).
fn meets(a: [i64; 4], b: [i64; 4]) -> bool {
    a[0] <= b[2] && b[0] <= a[2] && a[1] <= b[3] && b[1] <= a[3]
}

/// Whether (x, z) lies in one of `waters`: inside its outline, or within half its width of a river's line.
fn wet<'a>(waters: impl IntoIterator<Item = &'a Water>, q: Xz) -> bool {
    waters.into_iter().any(|w| {
        (w.ring.len() >= 3 && inside(&w.ring, q))
            || w.line.windows(2).any(|s| {
                let (a, b) = (s[0], s[1]);
                let (dx, dz) = (i128::from(b[0] - a[0]), i128::from(b[1] - a[1]));
                let (px, pz) = (i128::from(q[0] - a[0]), i128::from(q[1] - a[1]));
                let l2 = dx * dx + dz * dz;
                let t = if l2 == 0 {
                    0
                } else {
                    (px * dx + pz * dz).clamp(0, l2)
                };
                let (ex, ez) = if l2 == 0 {
                    (px, pz)
                } else {
                    (px - dx * t / l2, pz - dz * t / l2)
                };
                let r = i128::from(w.width / 2);
                ex * ex + ez * ez <= r * r
            })
    })
}

/// How far a body's feet may lie below the top of what it stands on or in, µm, before it is sunk (#5916,
/// `walk.body-sunk`). A box that stands no higher than this over the ground is walked as the ground.
pub const SUNK: i64 = 10_000;

/// The least width a low box is stood on at, µm (#5916): a standard body's footprint, twice its radius. A low box
/// narrower than this either way is walked round (the cut's `blocks`), never stood on.
pub const FOOTPRINT: i64 = 2 * super::HUMAN_RADIUS * 1000;

/// How far box `b` (the open ground's frame) stands above the open ground under its middle, µm, as the cut measures
/// it ([`Terrain::ground`]).
pub fn box_over_ground(t: Option<&Terrain>, b: &Solid) -> i64 {
    let (x, z) = b
        .ring
        .iter()
        .fold((0, 0), |(x, z), p| (x + p[0] / 4, z + p[1] / 4));
    b.y1 - Terrain::ground(t, x, z, b.y0)
}

/// How far box `b` (the open ground's frame) stands above the open ground where that lies lowest under it, µm: the
/// most of its top over the ground at its middle and at each of its corners (#5916). On a slope its downhill side
/// stands higher than its middle does; a box is low only where it is low all over.
pub fn box_over_lowest(t: Option<&Terrain>, b: &Solid) -> i64 {
    b.ring
        .iter()
        .map(|p| b.y1 - Terrain::ground(t, p[0], p[1], b.y0))
        .fold(box_over_ground(t, b), i64::max)
}

/// Whether box `b` is at least [`FOOTPRINT`] wide both ways (its two sides, compared squared).
pub(crate) fn wide(b: &Solid) -> bool {
    let side = |a: Xz, c: Xz| {
        let (dx, dz) = (i128::from(c[0] - a[0]), i128::from(c[1] - a[1]));
        dx * dx + dz * dz
    };
    let f = i128::from(FOOTPRINT) * i128::from(FOOTPRINT);
    side(b.ring[0], b.ring[1]) >= f && side(b.ring[1], b.ring[2]) >= f
}

/// The highest a low box that no top carries may stand over the floor under it and be stepped over, µm (#5916): half a
/// [`STEP`]. A body crosses one no higher in a stride (a beam or a board lying on the ground, a rack's parts laid out
/// to be built), never walks round it; one higher (a bucket) is walked round.
pub const STRIDE: i64 = STEP * 1000 / 2;

/// Whether a box whose top lies `over` above the floor under it is low: above [`SUNK`] and within a [`STEP`].
pub fn low(over: i64) -> bool {
    over > SUNK && over <= STEP * 1000
}

/// The tops a body stands on of the open ground's boxes `solids` on the terrain `t` (#5916): each box low all over
/// ([`box_over_lowest`]) and at least a [`FOOTPRINT`] wide both ways, its outline at its top. A body there stands on
/// its top ([`Terrain::with_tops`]), never in it; the cut takes nothing from the ground for it, as for ground cover.
/// Boxes come only from fixed things (carried ones are none), and never from a thing whose kind can be carried
/// ([`Solid::loose`]): a crew may lift it from under a body, and its set-down changes no tops. With no terrain there
/// are none: no top carries a body there.
pub fn box_tops(solids: &[Solid], t: Option<&Terrain>) -> Vec<Surface> {
    if t.is_none() {
        return Vec::new();
    }
    solids
        .iter()
        .filter(|b| !b.loose && low(box_over_lowest(t, b)) && wide(b))
        .map(|b| Surface {
            y: b.y1,
            ring: b.ring.to_vec(),
        })
        .collect()
}

/// An entrance tread's depth, µm (#5906): a body's standing clearance (360 mm) each side of it and 300 mm, the depth
/// the import gives its mesh floors' treads (`import_eden`'s `TREAD_DEPTH`).
pub(crate) const TREAD_DEPTH: i64 = 1_020_000;

/// Surface `s` moved by `x`.
fn moved(x: &Xform, s: &Surface) -> Result<Surface, String> {
    Ok(Surface {
        y: on_plane(x, [0, 0], s.y)?.y,
        ring: s
            .ring
            .iter()
            .map(|&p| on_plane(x, p, s.y).map(|q| [q.x, q.z]))
            .collect::<Result<_, _>>()?,
    })
}

/// What another thing on the ground about a floor's treads is to them (#5906).
#[derive(Clone, Copy)]
enum Near {
    /// A box (a wall, a post, a rack's upright).
    Box,
    /// A surface of a floor.
    Floor,
    /// The landing before a doorway onto the ground: [`TREAD_DEPTH`] each side of it, its width.
    Landing,
}

/// Another thing's geometry about a floor's treads: its points, the lowest and highest it reaches, and what it is.
type Nearby = (Vec<Xz>, i64, i64, Near);

/// What stands on the ground `ground` about the floor `floor` (its surfaces `own`, in its thing's frame; `to_ground`
/// moves them into the ground's) that a tread before them keeps clear of, in the ground's frame (#5906): the boxes and
/// floors' surfaces of every fixed thing on the ground but the floor's own (a carried thing and what it holds are no
/// fixed geometry, as the cut reads them, [`carried`]), and the landings before the ground's doorways. Only what lies
/// within two treads' depth of the floor's surfaces.
fn near_of(
    tree: &Tree,
    ground: Handle,
    floor: Handle,
    to_ground: &Xform,
    own: &[Surface],
) -> Result<Vec<Nearby>, String> {
    let thing = tree
        .node(floor)
        .and_then(|n| n.parent())
        .and_then(|p| tree.handle(p))
        .ok_or("a floor")?;
    let mut bb = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    for s in own {
        for &q in &s.ring {
            let g = on_plane(to_ground, q, s.y)?;
            bb = [
                bb[0].min(g.x),
                bb[1].min(g.z),
                bb[2].max(g.x),
                bb[3].max(g.z),
            ];
        }
    }
    let d = 2 * TREAD_DEPTH;
    let bb = [bb[0] - d, bb[1] - d, bb[2] + d, bb[3] + d];
    // Its bounds meet the floor's, grown.
    let near = |pts: &[Xz]| {
        pts.iter().map(|p| p[0]).min().is_some_and(|x| x <= bb[2])
            && pts.iter().map(|p| p[0]).max().is_some_and(|x| x >= bb[0])
            && pts.iter().map(|p| p[1]).min().is_some_and(|z| z <= bb[3])
            && pts.iter().map(|p| p[1]).max().is_some_and(|z| z >= bb[1])
    };
    let mut out = Vec::new();
    let mut stack: Vec<Handle> = tree.children(ground).ok_or("a node that is gone")?.to_vec();
    while let Some(h) = stack.pop() {
        if h == thing || carried(tree, h) {
            continue;
        }
        let n = tree.node(h).ok_or("a node that is gone")?;
        let k = plain(n.kind().as_str());
        if k == FLOOR {
            let of = n.parent().and_then(|p| tree.handle(p)).ok_or("a floor")?;
            for s in surfaces_of(tree, h, &xform_to(tree, of, ground)?)? {
                if near(&s.ring) {
                    out.push((s.ring, s.y, s.y, Near::Floor));
                }
            }
        } else if k != ROOM
            && k != WINDOW
            && k != PLACE
            && !n.fields().contains_key(&F_OPEN_DOOR_LINK)
        {
            // A path or area thing on the ground carries world-frame geometry (N1's export), as the cut reads it.
            let shaped = n.fields().contains_key(&F_OUTLINE) || n.fields().contains_key(&F_LINE);
            let top = n.parent().and_then(|p| tree.handle(p)) == Some(ground);
            let x = if shaped && top {
                Xform::IDENTITY
            } else {
                xform_to(tree, h, ground)?
            };
            let mut boxes = Vec::new();
            solids_of(tree, h, &x, &mut boxes)?;
            for b in boxes {
                if near(&b.ring) {
                    out.push((b.ring.to_vec(), b.y0, b.y1, Near::Box));
                }
            }
        }
        stack.extend(
            tree.children(h)
                .ok_or("a node that is gone")?
                .iter()
                .copied(),
        );
    }
    for d in Scene::ground_doorways(tree, ground)? {
        let w = i128::from(d.width / 2);
        let m = 1_000_000;
        let pt = |u: i128, v: i128| {
            [
                d.at[0] + ((i128::from(d.along[0]) * u + i128::from(d.across[0]) * v) / m) as i64,
                d.at[1] + ((i128::from(d.along[1]) * u + i128::from(d.across[1]) * v) / m) as i64,
            ]
        };
        let v = i128::from(TREAD_DEPTH);
        let ring = vec![pt(-w, -v), pt(w, -v), pt(w, v), pt(-w, v)];
        if near(&ring) {
            out.push((ring, d.y, d.y, Near::Landing));
        }
    }
    Ok(out)
}

/// The box [x0, z0, x1, z1] round the points `pts`.
fn bounds_of(pts: &[Xz]) -> [i64; 4] {
    pts.iter()
        .fold([i64::MAX, i64::MAX, i64::MIN, i64::MIN], |b, p| {
            [
                b[0].min(p[0]),
                b[1].min(p[1]),
                b[2].max(p[0]),
                b[3].max(p[1]),
            ]
        })
}

/// Boxes ([x0, z0, x1, z1], µm) found by where their middles lie (#5906): for a tread, those that may lie before its
/// edge ([`treads_of`]), so that a floor of many surfaces tests each edge against those about it, not against all.
struct Boxes {
    bb: Vec<[i64; 4]>,
    /// Those more than [`BOX_CELL`] across (width and depth together, halved), or of no points: looked at for every
    /// tread.
    big: Vec<usize>,
    cells: BTreeMap<(i64, i64), Vec<usize>>,
    /// The most any other one is across (width and depth together, halved), µm.
    reach: i64,
}

/// The side of a cell of [`Boxes`], µm.
const BOX_CELL: i64 = 2_000_000;

impl Boxes {
    fn of(bb: Vec<[i64; 4]>) -> Boxes {
        let mut out = Boxes {
            bb,
            big: Vec::new(),
            cells: BTreeMap::new(),
            reach: 0,
        };
        let c = |v: i64| v.div_euclid(BOX_CELL);
        for (i, r) in out.bb.iter().enumerate() {
            let w = (i128::from(r[2]) - i128::from(r[0]) + i128::from(r[3]) - i128::from(r[1])) / 2;
            if r[0] > r[2] || r[1] > r[3] || w > i128::from(BOX_CELL) {
                out.big.push(i);
            } else {
                let at = (c(r[0] / 2 + r[2] / 2), c(r[1] / 2 + r[3] / 2));
                out.cells.entry(at).or_default().push(i);
                out.reach = out.reach.max(w as i64);
            }
        }
        out
    }

    /// Calls `f` with each box that may lie before the tread with the corners `pts`: every big one, and each other
    /// one whose middle lies near enough. One that passes [`treads_of`]'s quick look has its middle within its own
    /// width and depth together, halved, and a centimetre, of the tread along and out of its edge, so within one and
    /// a half times that of the box round the tread's corners (a millimetre more for their rounding).
    fn each(&self, pts: &[Xz], mut f: impl FnMut(usize, &[i64; 4])) {
        for &i in &self.big {
            f(i, &self.bb[i]);
        }
        if self.cells.is_empty() {
            return;
        }
        let g = (self.reach + 10_000) * 3 / 2 + 1_000;
        let t = bounds_of(pts);
        let c = |v: i64| v.div_euclid(BOX_CELL);
        for i in c(t[0] - g)..=c(t[2] + g) {
            for j in c(t[1] - g)..=c(t[3] + g) {
                for &k in self.cells.get(&(i, j)).into_iter().flatten() {
                    f(k, &self.bb[k]);
                }
            }
        }
    }
}

/// Another surface of a floor's thing about its treads: its points, the lowest and highest it reaches, and whether
/// only a box meeting a body counts.
type Other = (Vec<Xz>, i64, i64, bool);

/// The floor `floor`'s other surfaces and flights, and its thing's boxes, about its treads ([`treads_of`]): each one's
/// points, the lowest and highest it reaches, and whether only a box meeting a body counts (a solid) or anything
/// below a head (a floor, a flight), in the thing's frame.
fn others_of(tree: &Tree, floor: Handle) -> Result<Vec<Other>, String> {
    let mut others: Vec<Other> = Vec::new();
    let thing = tree
        .node(floor)
        .and_then(|n| n.parent())
        .and_then(|p| tree.handle(p))
        .ok_or("a floor")?;
    for &c in tree.children(thing).ok_or("a node that is gone")? {
        if kind_of(tree, c) != FLOOR {
            continue;
        }
        if c != floor {
            for s in surfaces_of(tree, c, &Xform::IDENTITY)? {
                others.push((s.ring, s.y, s.y, false));
            }
        }
        let n = tree.node(c).ok_or("a node that is gone")?;
        for r in n
            .fields()
            .get(&crate::links::F_STAIRS)
            .map(row)
            .unwrap_or(&[])
        {
            let r = row(r);
            let n = |k: usize| r.get(k).and_then(int).map(|v| v * 1000);
            let (Some(width), Some(y0), Some(y1)) = (n(3), n(4), n(5)) else {
                continue;
            };
            let path: Vec<Xz> = r
                .get(6)
                .map(row)
                .unwrap_or(&[])
                .iter()
                .filter_map(|p| match row(p) {
                    [x, z, ..] => Some([int(x)? * 1000, int(z)? * 1000]),
                    _ => None,
                })
                .collect();
            let half = i128::from(width / 2);
            for w in path.windows(2) {
                let (dx, dz) = (i128::from(w[1][0] - w[0][0]), i128::from(w[1][1] - w[0][1]));
                let l = (dx * dx + dz * dz).isqrt().max(1);
                let (nx, nz) = ((-dz * half / l) as i64, (dx * half / l) as i64);
                let pts = [w[0], w[1]]
                    .iter()
                    .flat_map(|p| [[p[0] + nx, p[1] + nz], [p[0] - nx, p[1] - nz]])
                    .collect();
                others.push((pts, y0.min(y1), y0.max(y1), false));
            }
        }
    }
    for b in solids_under(tree, thing, thing)? {
        others.push((b.ring.to_vec(), b.y0, b.y1, true));
    }
    Ok(others)
}

/// The treads up onto the floor `floor` of a thing standing on the open ground (#5906), in the thing's frame
/// (`to_ground` moves it into the ground's, on the terrain `t`). A floor that holds no room (a deck, a stage, a
/// platform), at each edge of a surface whose top lies more than a [`STEP`] above the ground at the edge's middle and
/// no more than two, gets a tread at half that height, [`TREAD_DEPTH`] deep, along each stretch of the edge with
/// nothing of the thing in front of it within that depth: no other surface of the floor, no other floor or flight of
/// the thing lower than a head over the tread, no box that meets a body standing on it (a wall, a rail), and nothing
/// of the things about it ([`near_of`]): no box of theirs, no floor of theirs above the tread, no doorway's landing; a
/// concave surface's own edges count as another surface's. N3 steps
/// from the ground onto the tread ([`steps_of`]) and from the tread onto the top ([`inner_steps_of`]), as up an
/// entrance flight of two risers. A top higher than two steps is reached only by its own stairs, ramps or ladders.
/// Facts from the geometry alone: a floor the import gave its treads already (a mesh floor's) has them in front of its
/// edges, and their own edges lie within a step of the ground.
fn treads_of(
    tree: &Tree,
    floor: Handle,
    ground: Handle,
    to_ground: &Xform,
    t: Option<&Terrain>,
) -> Result<Vec<Surface>, String> {
    let kids = tree.children(floor).ok_or("a node that is gone")?;
    if kids.iter().any(|&c| kind_of(tree, c) == ROOM) {
        return Ok(Vec::new());
    }
    let mut own = surfaces_of(tree, floor, &Xform::IDENTITY)?;
    // Counter-clockwise, so that each edge's outer side is its right.
    for s in &mut own {
        let a2: i128 = (0..s.ring.len())
            .map(|k| {
                let (u, v) = (s.ring[k], s.ring[(k + 1) % s.ring.len()]);
                i128::from(u[0]) * i128::from(v[1]) - i128::from(v[0]) * i128::from(u[1])
            })
            .sum();
        if a2 < 0 {
            s.ring.reverse();
        }
    }
    if own.is_empty() {
        return Ok(own);
    }
    let mut out = Vec::new();
    // Read once, when an edge is high enough for a tread: what of the thing (`others_of`) and about it on the
    // ground (`near_of`, in the ground's frame) a tread keeps clear of, each with the box round its points, so that
    // an edge looks closer only at what may lie before it.
    let own_boxes = Boxes::of(own.iter().map(|s| bounds_of(&s.ring)).collect());
    let mut others: Option<(Vec<Other>, Boxes)> = None;
    let mut near: Option<(Vec<Nearby>, Boxes)> = None;
    // Each surface's edges, by their ends: an edge another surface has backwards (two sheets of one deck side by side,
    // both counter-clockwise) has that surface before it all along, so no tread.
    let mut edges: BTreeMap<(Xz, Xz), usize> = BTreeMap::new();
    for (q, s) in own.iter().enumerate() {
        for k in 0..s.ring.len() {
            edges
                .entry((s.ring[k], s.ring[(k + 1) % s.ring.len()]))
                .or_insert(q);
        }
    }
    for (p, s) in own.iter().enumerate() {
        for k in 0..s.ring.len() {
            let (a, b) = (s.ring[k], s.ring[(k + 1) % s.ring.len()]);
            let e = [i128::from(b[0] - a[0]), i128::from(b[1] - a[1])];
            let len = (e[0] * e[0] + e[1] * e[1]).isqrt();
            if len == 0 || edges.get(&(b, a)).is_some_and(|&q| q != p) {
                continue;
            }
            let mid = [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2];
            let g = on_plane(to_ground, mid, s.y)?;
            let over = g.y - Terrain::ground(t, g.x, g.z, g.y);
            if over <= STEP * 1000 || over > 2 * STEP * 1000 {
                continue;
            }
            if near.is_none() {
                let all = near_of(tree, ground, floor, to_ground, &own)?;
                let boxes = Boxes::of(all.iter().map(|o| bounds_of(&o.0)).collect());
                near = Some((all, boxes));
            }
            if others.is_none() {
                let all = others_of(tree, floor)?;
                let boxes = Boxes::of(all.iter().map(|o| bounds_of(&o.0)).collect());
                others = Some((all, boxes));
            }
            // On whole millimetres, as every surface is (N1).
            let ty = (s.y - over / 2) / 1000 * 1000;
            let gy = g.y - (s.y - ty);
            // Along the edge from a, and out of the surface, µm: in the thing's frame, and in the ground's (from the
            // edge's ends there) for what stands about it.
            let span = |a: Xz, e: [i128; 2]| {
                let len = (e[0] * e[0] + e[1] * e[1]).isqrt().max(1);
                move |q: Xz| {
                    let (dx, dz) = (i128::from(q[0] - a[0]), i128::from(q[1] - a[1]));
                    ((e[0] * dx + e[1] * dz) / len, (e[1] * dx - e[0] * dz) / len)
                }
            };
            let (ga, gb) = (on_plane(to_ground, a, s.y)?, on_plane(to_ground, b, s.y)?);
            let local = span(a, e);
            let on_ground = (
                [ga.x, ga.z],
                [i128::from(gb.x - ga.x), i128::from(gb.z - ga.z)],
            );
            let ground = span(on_ground.0, on_ground.1);
            let at = |u: i128, d: i128| {
                let mm = |v: i128| (v / 1000) as i64 * 1000;
                [
                    a[0] + mm((e[0] * u + e[1] * d) / len),
                    a[1] + mm((e[1] * u - e[0] * d) / len),
                ]
            };
            let depth = i128::from(TREAD_DEPTH);
            let before = |lo: i64, hi: i64, solid: bool| {
                if solid {
                    hi > ty + BODY_LOW * 1000 && lo < ty + BODY_HIGH * 1000
                } else {
                    lo < ty + BODY_HIGH * 1000
                }
            };
            // Another thing's: a box meeting a body on the tread, a floor above the tread and below a head over it
            // (a neighbour's deck; one at the tread's height or lower is walked), a doorway's landing.
            let about = |lo: i64, hi: i64, n: Near| match n {
                Near::Box => hi > gy + BODY_LOW * 1000 && lo < gy + BODY_HIGH * 1000,
                Near::Floor => lo > gy && lo < gy + BODY_HIGH * 1000,
                Near::Landing => true,
            };
            let in_front = |pts: &[Xz], f: &dyn Fn(Xz) -> (i128, i128)| {
                let mut uo = pts.iter().map(|&q| f(q));
                let (u, o) = uo.next()?;
                let (mut u0, mut u1, mut o0, mut o1) = (u, u, o, o);
                for (u, o) in uo {
                    (u0, u1, o0, o1) = (u0.min(u), u1.max(u), o0.min(o), o1.max(o));
                }
                (o1 > 0 && o0 < depth && u1 > 0 && u0 < len).then_some((u0.max(0), u1.min(len)))
            };
            // Whether anything inside the box `b` may lie before the edge from `o` along `d` (a quick look, with a
            // centimetre to spare: what lies in front is judged by its points' extent along and out of the edge, and
            // the box's extent there holds theirs).
            let may = |b: &[i64; 4], o: Xz, d: [i128; 2]| {
                let l = ((d[0] * d[0] + d[1] * d[1]) as f64).sqrt().max(1.0);
                let (ex, ez) = (d[0] as f64 / l, d[1] as f64 / l);
                let f = |v: i64| v as f64;
                let (cx, cz) = ((f(b[0]) + f(b[2])) / 2.0, (f(b[1]) + f(b[3])) / 2.0);
                let (hx, hz) = ((f(b[2]) - f(b[0])) / 2.0, (f(b[3]) - f(b[1])) / 2.0);
                let (dx, dz) = (cx - f(o[0]), cz - f(o[1]));
                let (u, v) = (ex * dx + ez * dz, ez * dx - ex * dz);
                let (ru, rv) = (ex.abs() * hx + ez.abs() * hz, ez.abs() * hx + ex.abs() * hz);
                let spare = 10_000.0;
                u + ru > -spare
                    && u - ru < len as f64 + spare
                    && v + rv > -spare
                    && v - rv < depth as f64 + spare
            };
            // The tread's corners, in the thing's frame and in the ground's.
            let tread = [at(0, 0), at(len, 0), at(len, depth), at(0, depth)];
            let tread_on_ground = tread
                .iter()
                .map(|&q| on_plane(to_ground, q, s.y).map(|g| [g.x, g.z]))
                .collect::<Result<Vec<Xz>, _>>()?;
            // Its own surface's other edges (a concave ring faces itself), and the floor's other surfaces.
            let mut faced: Vec<(i128, i128)> = Vec::new();
            let n = s.ring.len();
            for j in (0..n).filter(|&j| j != k) {
                faced.extend(in_front(&[s.ring[j], s.ring[(j + 1) % n]], &local));
            }
            own_boxes.each(&tread, |q, bb| {
                if q != p && may(bb, a, e) {
                    faced.extend(in_front(&own[q].ring, &local));
                }
            });
            if let Some((all, boxes)) = &others {
                boxes.each(&tread, |i, bb| {
                    let o = &all[i];
                    if before(o.1, o.2, o.3) && may(bb, a, e) {
                        faced.extend(in_front(&o.0, &local));
                    }
                });
            }
            if let Some((all, boxes)) = &near {
                boxes.each(&tread_on_ground, |i, bb| {
                    let o = &all[i];
                    if about(o.1, o.2, o.3) && may(bb, on_ground.0, on_ground.1) {
                        faced.extend(in_front(&o.0, &ground));
                    }
                });
            }
            faced.sort_unstable();
            let mut from = 0;
            for (lo, hi) in faced.into_iter().chain([(len, len)]) {
                if lo - from >= 10_000 {
                    out.push(Surface {
                        y: ty,
                        ring: vec![at(from, 0), at(from, depth), at(lo, depth), at(lo, 0)],
                    });
                }
                from = from.max(hi);
            }
        }
    }
    Ok(out)
}

/// Ground cover: the floor `floor` holds no room (no walls bound it) and every surface of it lies within [`STEP`] of
/// the ground under it, read in `frame` (the open ground's, on its terrain `t`). Its surfaces in `frame` when it is;
/// `None` when it is a floor of its own.
fn cover_of(
    tree: &Tree,
    floor: Handle,
    frame: Handle,
    t: Option<&Terrain>,
) -> Result<Option<Vec<Surface>>, String> {
    let kids = tree.children(floor).ok_or("a node that is gone")?;
    if kids.iter().any(|&c| kind_of(tree, c) == ROOM) {
        return Ok(None);
    }
    let thing = tree
        .node(floor)
        .and_then(|n| n.parent())
        .and_then(|p| tree.handle(p))
        .ok_or("a floor")?;
    let s = surfaces_of(tree, floor, &xform_to(tree, thing, frame)?)?;
    let low = !s.is_empty() && s.iter().all(|f| above_ground(t, f).abs() <= STEP * 1000);
    Ok(low.then_some(s))
}

/// Every thing in the subtree at `top` (itself included), in the frame `frame`: its boxes, and, when `footprints` is
/// given, the floors it holds as footprints, or as cover when they are ground cover. A door standing in a doorway is the link's, never an obstacle. Floors are
/// not walked into when footprints are taken (their things stand on those floors, not here).
fn things_below(
    tree: &Tree,
    top: Handle,
    frame: Handle,
    world_shapes: bool,
    s: &mut Scene,
    footprints: Option<&mut Vec<Surface>>,
) -> Result<(), String> {
    let t = s.terrain.take();
    let r = things_below_on(tree, top, frame, world_shapes, s, footprints, t.as_ref());
    s.terrain = t;
    r
}

/// [`things_below`] on the terrain `t` (the scene's own is not read).
fn things_below_on(
    tree: &Tree,
    top: Handle,
    frame: Handle,
    world_shapes: bool,
    s: &mut Scene,
    mut footprints: Option<&mut Vec<Surface>>,
    t: Option<&Terrain>,
) -> Result<(), String> {
    let mut stack = vec![top];
    while let Some(h) = stack.pop() {
        let n = tree.node(h).ok_or("a node that is gone")?;
        if carried(tree, h) {
            continue;
        }
        let k = plain(n.kind().as_str());
        if k == FLOOR
            && let Some(f) = footprints.as_deref_mut()
        {
            match cover_of(tree, h, frame, t)? {
                Some(c) => s.covers.extend(c),
                None => {
                    let thing = n.parent().and_then(|p| tree.handle(p)).ok_or("a floor")?;
                    let x = xform_to(tree, thing, frame)?;
                    f.extend(surfaces_of(tree, h, &x)?);
                    let treads = treads_of(tree, h, frame, &x, t)?;
                    for s in &treads {
                        f.push(moved(&x, s)?);
                    }
                    let steps = steps_of(tree, h, &treads, &x, &x, t)?;
                    s.doorways.extend(steps);
                }
            }
            continue;
        }
        if k != FLOOR && k != ROOM && k != WINDOW && k != PLACE {
            let door = n.fields().contains_key(&F_OPEN_DOOR_LINK);
            if !door {
                // A path or area thing at the root of the open ground carries world-frame geometry (N1's export).
                let shaped =
                    n.fields().contains_key(&F_OUTLINE) || n.fields().contains_key(&F_LINE);
                let x = if world_shapes && shaped && h == top {
                    Xform::IDENTITY
                } else {
                    xform_to(tree, h, frame)?
                };
                let mut tops = Vec::new();
                solids_with_tops(tree, h, &x, &mut s.solids, Some(&mut tops))?;
                s.tops.extend(box_tops(&tops, t));
            }
        }
        stack.extend(
            tree.children(h)
                .ok_or("a node that is gone")?
                .iter()
                .copied(),
        );
    }
    Ok(())
}

/// Whether node `h` rides a slot its parent gives no point for (N19, #3341): a body's hands, a crew's carry. It is
/// carried, so neither it nor what it holds is fixed geometry; a part seated in a bay's slot (a point) is. Nor is a
/// floor it holds a floor to walk (racks T9): a sheet with a floor of its own is one only where it lies or is seated.
pub fn carried(tree: &Tree, h: Handle) -> bool {
    let Some(n) = tree.node(h) else {
        return false;
    };
    let (Some(sl), Some(p)) = (n.slot(), n.parent().and_then(|p| tree.handle(p))) else {
        return false;
    };
    slot_point(tree, p, sl).is_none()
}

/// Whether `p` lies within `r` of the ring `ring` (inside it, or within `r` of an edge), µm.
pub fn within(ring: &[Xz], p: Xz, r: i64) -> bool {
    if inside(ring, p) {
        return true;
    }
    let r2 = i128::from(r) * i128::from(r);
    (0..ring.len()).any(|k| {
        let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
        let (ex, ez) = (i128::from(b[0] - a[0]), i128::from(b[1] - a[1]));
        let (px, pz) = (i128::from(p[0] - a[0]), i128::from(p[1] - a[1]));
        let len2 = ex * ex + ez * ez;
        let t = if len2 == 0 {
            0
        } else {
            (px * ex + pz * ez).clamp(0, len2)
        };
        // The nearest point on the edge, as a fraction t / len2 of it.
        let (dx, dz) = if len2 == 0 {
            (px, pz)
        } else {
            (px - ex * t / len2, pz - ez * t / len2)
        };
        dx * dx + dz * dz <= r2
    })
}

/// The first body standing where `part` would be with the pose `place`, `turn` in the frame `to` (N19, #3341): a
/// node `body` says is one (by its kind), whose centre, read in the frame of `ground`, lies within `radius` mm of a
/// box of the part whose height span meets the body's ([`BODY_LOW`] to [`BODY_HIGH`] above its feet). The seating
/// refuses such a seat before the lift (`site.occupied`), as G2 refuses an edit that would bury a Soul.
#[allow(clippy::too_many_arguments)]
pub fn stands_in(
    tree: &Tree,
    ground: Id,
    part: Id,
    to: Frame,
    place: Vec3,
    turn: Quat,
    radius: i64,
    body: &dyn Fn(&str) -> bool,
) -> Result<Option<Id>, String> {
    stands_in_but(tree, ground, part, to, place, turn, &|_| radius, body, &[])
}

/// [`stands_in`], leaving out the bodies `but` (#5067: a crew's carriers who walk beside its part as it is set in
/// will not stand where they stand now when it is seated; the seating is checked again, with them, when its track
/// ends), each body judged with its own `radius` (mm: #7566, its size class's, as the walkers' map cuts round it).
#[allow(clippy::too_many_arguments)]
pub fn stands_in_but(
    tree: &Tree,
    ground: Id,
    part: Id,
    to: Frame,
    place: Vec3,
    turn: Quat,
    radius: &dyn Fn(Id) -> i64,
    body: &dyn Fn(&str) -> bool,
    but: &[Id],
) -> Result<Option<Id>, String> {
    let g = tree.handle(ground).ok_or("no such ground")?;
    let boxes = site_boxes(tree, g, part, to, place, turn)?;
    let mut stack = vec![g];
    while let Some(h) = stack.pop() {
        let n = tree.node(h).ok_or("a node that is gone")?;
        stack.extend(
            tree.children(h)
                .ok_or("a node that is gone")?
                .iter()
                .copied(),
        );
        if h == g || !body(n.kind().as_str()) || but.contains(&n.id()) {
            continue;
        }
        let Ok(w) = xform_to(tree, h, g) else {
            continue;
        };
        if body_in(&boxes, w.pos, radius(n.id())) {
            return Ok(Some(n.id()));
        }
    }
    Ok(None)
}

/// Whether a body whose feet are at `at` (in the frame of `ground`) would stand where `part` would be with the pose
/// `place`, `turn` in the frame `to`, as [`stands_in`] judges one that stands there now (#5528: where a crew's own
/// carrier would stand when its part is seated).
#[allow(clippy::too_many_arguments)]
pub fn stands_in_at(
    tree: &Tree,
    ground: Id,
    part: Id,
    to: Frame,
    place: Vec3,
    turn: Quat,
    radius: i64,
    at: Vec3,
) -> Result<bool, String> {
    let g = tree.handle(ground).ok_or("no such ground")?;
    let boxes = site_boxes(tree, g, part, to, place, turn)?;
    Ok(body_in(&boxes, at, radius))
}

/// [`stands_in_at`] as the walkers' ground is cut round the part (#5547, [`super::cut_round`]): whether a body of
/// `radius` mm whose feet are at `at` would be left off the ground once `part` stands with the pose `place`, `turn` in
/// the frame `to`.
#[allow(clippy::too_many_arguments)]
pub fn cut_at(
    tree: &Tree,
    ground: Id,
    part: Id,
    to: Frame,
    place: Vec3,
    turn: Quat,
    radius: i64,
    at: Vec3,
) -> Result<bool, String> {
    let g = tree.handle(ground).ok_or("no such ground")?;
    let boxes = site_boxes(tree, g, part, to, place, turn)?;
    Ok(boxes.iter().any(|s| {
        s.y1 > at.y + BODY_LOW * 1000
            && s.y0 < at.y + BODY_HIGH * 1000
            && super::cut_round(&s.ring, [at.x, at.z], radius)
    }))
}

/// The boxes of `part` with the pose `place`, `turn` in the frame `to`, in the frame of the ground `g`.
fn site_boxes(
    tree: &Tree,
    g: Handle,
    part: Id,
    to: Frame,
    place: Vec3,
    turn: Quat,
) -> Result<Vec<Solid>, String> {
    let th = tree.handle(to.node).ok_or("no such frame")?;
    let ph = tree.handle(part).ok_or("no such part")?;
    let at = match to.slot {
        Some(sl) => slot_point(tree, th, sl).ok_or("a slot its parent does not have")?,
        None => Vec3::ZERO,
    };
    let x = xform_to(tree, th, g)?.then(Xform {
        pos: at.plus(place).map_err(|e| format!("{e:?}"))?,
        rot: turn,
    })?;
    let mut boxes = Vec::new();
    solids_of(tree, ph, &x, &mut boxes)?;
    Ok(boxes)
}

/// Whether a body of `radius` mm whose feet are at `p` meets one of `boxes`: its centre within `radius` of a box whose
/// height span meets the body's ([`BODY_LOW`] to [`BODY_HIGH`] above its feet).
fn body_in(boxes: &[Solid], p: Vec3, radius: i64) -> bool {
    boxes.iter().any(|s| {
        s.y1 > p.y + BODY_LOW * 1000
            && s.y0 < p.y + BODY_HIGH * 1000
            && within(&s.ring, [p.x, p.z], radius * 1000)
    })
}

/// The doorway rows (N1's `F_DOORWAYS`, at each link's owning end) of every doorway link at `ends`, in `frame`.
fn doorways_at(tree: &Tree, ends: &[Handle], frame: Handle, s: &mut Scene) -> Result<(), String> {
    for &e in ends {
        for entry in tree.links_of(e).ok_or("a node that is gone")? {
            if tree.ty(entry).as_str() != DOORWAY {
                continue;
            }
            let (_, [owner, _], ..) = tree.link(entry.link).ok_or("a link that is gone")?;
            let oh = tree.handle(owner).ok_or("a doorway's owner")?;
            let on = tree.node(oh).ok_or("a doorway's owner")?;
            // A doorway's row is in its thing's frame; its height is the room's floor.
            let (thing, room_y) = if plain(on.kind().as_str()) == ROOM {
                let floor = on.parent().and_then(|p| tree.handle(p)).ok_or("a room")?;
                let thing = tree
                    .node(floor)
                    .and_then(|f| f.parent())
                    .and_then(|p| tree.handle(p))
                    .ok_or("a floor")?;
                (thing, on.place().map_or(0, |p| p.position.y))
            } else {
                (oh, 0)
            };
            let x = xform_to(tree, thing, frame)?;
            let rows = on.fields().get(&F_DOORWAYS).map(row).unwrap_or(&[]);
            let Some(r) = rows
                .iter()
                .find(|r| row(r).first() == Some(&entry.link.to_value()))
            else {
                return Err(format!(
                    "doorway {} has no row at its owner",
                    replica::world_model::show(entry.link)
                ));
            };
            let r = row(r);
            let n = |k: usize| r.get(k).and_then(int).ok_or("a doorway row");
            let m = |k: usize| r.get(k).and_then(um).ok_or("a doorway row");
            let (ax, az, yaw_mdeg, width) = (m(2)?, m(3)?, n(4)?, m(5)?);
            let d = Xform {
                pos: Vec3::new(ax, room_y, az),
                rot: yaw(yaw_mdeg)?,
            };
            let w = x.then(d)?;
            let at = on_plane(&w, [0, 0], 0)?;
            let al = w
                .rot
                .rotate(Vec3::new(1_000_000, 0, 0))
                .map_err(|e| format!("{e:?}"))?;
            let ac = w
                .rot
                .rotate(Vec3::new(0, 0, 1_000_000))
                .map_err(|e| format!("{e:?}"))?;
            if s.doorways.iter().any(|d| d.link == entry.link) {
                continue;
            }
            s.doorways.push(Doorway {
                link: entry.link,
                at: [at.x, at.z],
                along: [al.x, al.z],
                across: [ac.x, ac.z],
                width,
                y: at.y,
                step: false,
            });
        }
    }
    Ok(())
}

/// A step's link: derived, never minted, so that the floor's scene and the open ground's name the same step. Its
/// scope is the first 16 bytes of the SHA-256 of a label and the floor's id; its counter is the edge's number.
pub fn step_id(floor: Id, edge: u64) -> Id {
    let mut input = b"souls:step\0".to_vec();
    input.extend_from_slice(&floor.scope().0);
    input.extend_from_slice(&floor.counter().to_be_bytes());
    let h = sha256(&input);
    let mut scope = [0u8; 16];
    scope.copy_from_slice(&h[..16]);
    Id::new(Scope(scope), edge).expect("an edge's number is below 2^53")
}

/// Whether `p` lies inside the ring `r` (µm, crossing count, exact on integers).
fn inside(r: &[Xz], p: Xz) -> bool {
    let mut c = false;
    for k in 0..r.len() {
        let (a, b) = (r[k], r[(k + 1) % r.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let lhs = i128::from(p[0] - a[0]) * i128::from(b[1] - a[1]);
            let rhs = i128::from(b[0] - a[0]) * i128::from(p[1] - a[1]);
            if (b[1] > a[1] && lhs < rhs) || (b[1] < a[1] && lhs > rhs) {
                c = !c;
            }
        }
    }
    c
}

/// The steps off the floor `floor` of a thing standing on the open ground: each edge of the outline of its surfaces
/// (their union, in the thing's frame) where the surface it bounds lies within [`STEP`] of the open ground's height
/// there (`to_ground` moves the thing's frame into the ground's; the ground's height is its terrain's, `t`, or 0): a
/// porch's front, an arcade's open side. Each is a doorway of no depth on the edge, moved into the scene's frame by
/// `x`; N3 cuts its passage as a doorway's, less the boxes, so a wall or a rail along an edge leaves nothing to cross.
/// The floor's treads (`treads`, [`treads_of`], in the thing's frame) are surfaces of it here.
fn steps_of(
    tree: &Tree,
    floor: Handle,
    treads: &[Surface],
    x: &Xform,
    to_ground: &Xform,
    t: Option<&Terrain>,
) -> Result<Vec<Doorway>, String> {
    let id = tree.node(floor).ok_or("a node that is gone")?.id();
    let mut own = surfaces_of(tree, floor, &Xform::IDENTITY)?;
    own.extend(treads.iter().cloned());
    // The surfaces are whole millimetres (N1), so the grid holds them exactly.
    let grid = |p: &Xz| P::new((p[0] / 1000) as i32, (p[1] / 1000) as i32);
    let rings: Vec<Vec<P>> = own
        .iter()
        .map(|s| ccw(s.ring.iter().map(grid).collect()))
        .collect();
    let mut out = Vec::new();
    let mut edge = 0u64;
    for c in op(&rings, &[], OverlayRule::Union).iter().flatten() {
        for k in 0..c.len() {
            let (a, b) = (c[k], c[(k + 1) % c.len()]);
            let n = edge;
            edge += 1;
            let (ex, ez) = (i64::from(b.x - a.x), i64::from(b.y - a.y));
            let len = (ex * ex + ez * ez).isqrt();
            if len == 0 {
                continue;
            }
            let mid = [
                (i64::from(a.x) + i64::from(b.x)) * 500,
                (i64::from(a.y) + i64::from(b.y)) * 500,
            ];
            // The floor lies on the edge's left (outer rings counter-clockwise, holes clockwise): its surface is the
            // highest holding the point 2 mm that way.
            let into = [mid[0] - ez * 2000 / len, mid[1] + ex * 2000 / len];
            let Some(y) = own
                .iter()
                .filter(|s| inside(&s.ring, into))
                .map(|s| s.y)
                .max()
            else {
                continue;
            };
            let g = on_plane(to_ground, mid, y)?;
            if (g.y - Terrain::ground(t, g.x, g.z, g.y)).abs() > STEP * 1000 {
                continue;
            }
            let at = on_plane(x, mid, y)?;
            let turn = |v: [i64; 2]| {
                x.rot
                    .rotate(Vec3::new(v[0], 0, v[1]))
                    .map(|r| [r.x, r.z])
                    .map_err(|e| format!("{e:?}"))
            };
            out.push(Doorway {
                link: step_id(id, n),
                at: [at.x, at.z],
                along: turn([ex * 1_000_000 / len, ez * 1_000_000 / len])?,
                across: turn([ez * 1_000_000 / len, -ex * 1_000_000 / len])?,
                width: len * 1000,
                y: at.y,
                step: true,
            });
        }
    }
    Ok(out)
}

/// Where a seam's step's link counters start ([`seam_steps`]), above any inner step's.
const SEAMS: u64 = 1 << 41;

/// The steps across a floor's seams ([`Scene::seams`]): a doorway of no depth on each, at its height, whose link
/// [`crate::links::floor_joins`] carries onto the other thing's floor beside it, as an outline step's onto a floor it
/// lies over (racks T9: two deck sheets side by side are walked as one floor).
fn seam_steps(floor: Id, seams: &[(i64, [Xz; 2])]) -> Vec<Doorway> {
    let mut out = Vec::new();
    for (k, (y, [a, b])) in seams.iter().enumerate() {
        let (ex, ez) = (i128::from(b[0] - a[0]), i128::from(b[1] - a[1]));
        let len = (ex * ex + ez * ez).isqrt();
        if len < 10_000 {
            continue;
        }
        let unit = |v: i128| (v * 1_000_000 / len) as i64;
        out.push(Doorway {
            link: step_id(floor, SEAMS + k as u64),
            at: [(a[0] + b[0]) / 2, (a[1] + b[1]) / 2],
            along: [unit(ex), unit(ez)],
            across: [unit(ez), -unit(ex)],
            width: len as i64,
            y: *y,
            step: true,
        });
    }
    out
}

/// Where an inner step's link counters start ([`inner_steps_of`]), above any outline edge's number.
const INNER: u64 = 1 << 40;

/// The steps inside a floor: where two of its surfaces share a stretch of edge (within 2 mm of one line, at least
/// 10 mm long) and lie apart in height by no more than [`STEP`], what a body steps over (a bridge's deck, its quads
/// each 100 to 145 mm above the last). Each is a doorway of no depth on that stretch, at the height between the two,
/// whose link joins the floor to itself (N4 reads both its ends on the floor's patch). Its link is derived as a step
/// off the floor's outline is ([`step_id`]), counted from [`INNER`]. Surfaces of one height are one surface already;
/// surfaces further apart are joined only by a stair.
fn inner_steps_of(floor: Id, own: &[Surface]) -> Vec<Doorway> {
    let mut out = Vec::new();
    let mut k = INNER;
    for (i, s) in own.iter().enumerate() {
        for t in &own[i + 1..] {
            let dy = (s.y - t.y).abs();
            if dy == 0 || dy > STEP * 1000 {
                continue;
            }
            for e in 0..s.ring.len() {
                let (a, b) = (s.ring[e], s.ring[(e + 1) % s.ring.len()]);
                let (ex, ez) = (i128::from(b[0] - a[0]), i128::from(b[1] - a[1]));
                let len = (ex * ex + ez * ez).isqrt();
                if len == 0 {
                    continue;
                }
                for f in 0..t.ring.len() {
                    let (c, d) = (t.ring[f], t.ring[(f + 1) % t.ring.len()]);
                    // Off the line through a and b, and along it from a, µm.
                    let off =
                        |p: Xz| (ex * i128::from(p[1] - a[1]) - ez * i128::from(p[0] - a[0])) / len;
                    let on =
                        |p: Xz| (ex * i128::from(p[0] - a[0]) + ez * i128::from(p[1] - a[1])) / len;
                    if off(c).abs() > 2_000 || off(d).abs() > 2_000 {
                        continue;
                    }
                    let (lo, hi) = (on(c).min(on(d)).max(0), on(c).max(on(d)).min(len));
                    if hi - lo < 10_000 {
                        continue;
                    }
                    let at = |u: i128| [a[0] + (ex * u / len) as i64, a[1] + (ez * u / len) as i64];
                    let unit = |v: i128| (v * 1_000_000 / len) as i64;
                    out.push(Doorway {
                        link: step_id(floor, k),
                        at: at((lo + hi) / 2),
                        along: [unit(ex), unit(ez)],
                        across: [unit(ez), -unit(ex)],
                        width: (hi - lo) as i64,
                        y: (s.y + t.y) / 2,
                        step: true,
                    });
                    k += 1;
                }
            }
        }
    }
    out
}

impl Scene {
    /// The part of the open ground's scene (at `ground`, on its terrain `t`) that its child `c` gives: a named place's
    /// water or outline, or everything standing in the subtree at `c`. [`Scene::of`] is these parts in the children's
    /// order, then the ground's own doorways ([`Scene::ground_doorways`]); G3b (#3449) reads again only the parts of
    /// the children a change touches (`crate::ground::open`).
    pub fn of_child(
        tree: &Tree,
        ground: Handle,
        c: Handle,
        t: Option<&Terrain>,
    ) -> Result<Scene, String> {
        let mut s = Scene {
            open: true,
            ..Scene::default()
        };
        let n = tree.node(c).ok_or("a node that is gone")?;
        if plain(n.kind().as_str()) == PLACE {
            if n.fields()
                .get(&F_PLACE_OF)
                .is_some_and(|v| matches!(v, Value::Text(t) if t.as_str() == WATER))
            {
                let f = n.fields();
                s.waters.push(Water {
                    place: n.id(),
                    ring: f
                        .get(&F_OUTLINE)
                        .map(ring_mm)
                        .transpose()?
                        .unwrap_or_default(),
                    line: f.get(&F_LINE).map(ring_mm).transpose()?.unwrap_or_default(),
                    width: f.get(&F_LINE_WIDTH).and_then(um).unwrap_or(0),
                    level: f.get(&F_WATER_LEVEL).and_then(um).unwrap_or(0),
                });
            } else if let Some(r) = n.fields().get(&F_OUTLINE) {
                s.areas.push(ring_mm(r)?);
            }
            return Ok(s);
        }
        let mut footprints = Vec::new();
        things_below_on(tree, c, ground, true, &mut s, Some(&mut footprints), t)?;
        s.footprints = footprints;
        Ok(s)
    }

    /// The open ground's own doorways (its gates' rows), as [`Scene::of`] reads them last.
    pub fn ground_doorways(tree: &Tree, ground: Handle) -> Result<Vec<Doorway>, String> {
        let mut s = Scene::default();
        doorways_at(tree, &[ground], ground, &mut s)?;
        Ok(s.doorways)
    }

    /// Appends `part`'s geometry to this scene's, each list after its own (the terrain is kept).
    pub fn add(&mut self, part: Scene) {
        self.surfaces.extend(part.surfaces);
        self.solids.extend(part.solids);
        self.footprints.extend(part.footprints);
        self.covers.extend(part.covers);
        self.tops.extend(part.tops);
        self.doorways.extend(part.doorways);
        self.waters.extend(part.waters);
        self.areas.extend(part.areas);
    }
    /// The ground of node `id`: a floor (its surfaces, everything its building holds, its doorways) or the open ground
    /// (everything on it, the footprints of its buildings, its ground cover, its doorways, its waters). Anything else
    /// has no ground, and nor has a floor that is ground cover on the open ground (`ground-cover`): it is walked as the
    /// open ground, so a body on it stays on the open ground and crossing its edge is no transfer.
    pub fn of(tree: &Tree, id: Id) -> Result<Scene, String> {
        let h = tree.handle(id).ok_or("no such node")?;
        let mut s = Scene::default();
        match kind_of(tree, h).as_str() {
            FLOOR => {
                let n = tree.node(h).ok_or("no such node")?;
                let p = n.place().ok_or("a floor with no place")?;
                if p.position != Vec3::ZERO || p.orientation != Quat::IDENTITY {
                    return Err("a floor not at its building's origin".into());
                }
                let thing = n.parent().and_then(|p| tree.handle(p)).ok_or("a floor")?;
                // The open ground the thing stands on, when no floor lies between (as the ground takes footprints).
                let mut on_ground = None;
                let mut up = Some(thing);
                while let Some(a) = up {
                    match kind_of(tree, a).as_str() {
                        GROUND => {
                            // The terrain under the floor's surfaces, read in the ground's frame.
                            let w = surfaces_of(tree, h, &xform_to(tree, thing, a)?)?;
                            let mut bb = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
                            for p in w.iter().flat_map(|s| &s.ring) {
                                bb = [
                                    bb[0].min(p[0]),
                                    bb[1].min(p[1]),
                                    bb[2].max(p[0]),
                                    bb[3].max(p[1]),
                                ];
                            }
                            let g = tree.node(a).ok_or("the ground")?.id();
                            // And under its treads, a tread's depth beyond (#5906).
                            let d = 2 * TREAD_DEPTH;
                            let bb = [bb[0] - d, bb[1] - d, bb[2] + d, bb[3] + d];
                            s.terrain = Terrain::within(tree, g, bb)?;
                            if cover_of(tree, h, a, s.terrain.as_ref())?.is_some() {
                                return Err("ground-cover: walked as the open ground".into());
                            }
                            on_ground = Some(a);
                            break;
                        }
                        FLOOR => break,
                        _ => {}
                    }
                    up = tree
                        .node(a)
                        .and_then(|x| x.parent())
                        .and_then(|p| tree.handle(p));
                }
                s.surfaces = surfaces_of(tree, h, &Xform::IDENTITY)?;
                if s.surfaces.is_empty() {
                    return Err("a floor with no surfaces".into());
                }
                let mut treads = Vec::new();
                if let Some(g) = on_ground {
                    let to_ground = xform_to(tree, thing, g)?;
                    treads = treads_of(tree, h, g, &to_ground, s.terrain.as_ref())?;
                    s.surfaces.extend(treads.iter().cloned());
                }
                s.seams = seams_of(tree, h);
                s.doorways.extend(seam_steps(id, &s.seams));
                things_below(tree, thing, thing, false, &mut s, None)?;
                let mut ends = vec![h];
                ends.extend(tree.children(h).ok_or("a floor")?.iter().copied());
                doorways_at(tree, &ends, thing, &mut s)?;
                s.doorways.extend(inner_steps_of(id, &s.surfaces));
                if let Some(g) = on_ground {
                    let to_ground = xform_to(tree, thing, g)?;
                    let steps = steps_of(
                        tree,
                        h,
                        &treads,
                        &Xform::IDENTITY,
                        &to_ground,
                        s.terrain.as_ref(),
                    )?;
                    s.doorways.extend(steps);
                }
            }
            GROUND => {
                s.open = true;
                s.terrain = Terrain::of(tree, id)?;
                for &c in tree.children(h).ok_or("the ground")? {
                    let part = Scene::of_child(tree, h, c, s.terrain.as_ref())?;
                    s.add(part);
                }
                // The terrain's tiles widen the squares cut, as a named place does (#5582): its far edges are not on
                // it, so a tile edge on a square's edge adds no square past it (1 mm, the unit the ground is cut in).
                if let Some([x0, z0, x1, z1]) = Terrain::extent(tree, id)? {
                    let (x1, z1) = (x1 - 1_000, z1 - 1_000);
                    s.areas.push(vec![[x0, z0], [x1, z0], [x1, z1], [x0, z1]]);
                }
                doorways_at(tree, &[h], h, &mut s)?;
            }
            k => return Err(format!("{k} has no ground of its own")),
        }
        Ok(s)
    }
}

#[cfg(test)]
mod turned {
    //! E211 (#5463): a turned thing's walk boxes follow its turn, as [`solids_of`] reads them.
    use super::*;

    /// A frame 2.4 m tall: two posts 0.1 m square, 2 m apart along x, standing on a square floor.
    const FRAME: &str = r#"{
      "format": "souls/import-eden/1",
      "kinds": [{"ref": "core-hall@1", "hash": "aa", "name": "core:hall", "form": "point"},
                {"ref": "core-frame@1", "hash": "ab", "name": "core:frame", "form": "point"}],
      "things": [
        {"id": "e_hall", "def": "core-hall@1", "ref": "core-hall@1", "parent": null, "pose": [0, 0, 0, 0],
         "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-hall",
         "floors": [{"level": 0, "y": 0, "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]}],
         "rooms": [{"id": "hall", "name": "Hall", "floor": 0, "pose": [0, 0, 0, 0], "height": 2400,
                    "polygon": [[-6000, -6000], [6000, -6000], [6000, 6000], [-6000, 6000]]}]},
        {"id": "e_frame", "def": "core-frame@1", "ref": "core-frame@1", "parent": "e_hall",
         "pose": [0, 0, 0, 0], "world": [0, 0, 0, 0], "scale_ppm": 1000000,
         "slot": {"room": "hall"}, "name": "frame",
         "solids": [[-1000, 0, 50, 50, 0, 0, 2400, 0, 0], [1000, 0, 50, 50, 0, 0, 2400, 0, 0]]}
      ],
      "doors": [],
      "places": [],
      "bake": {"things": 2},
      "byRef": {"core-hall@1": 1}
    }"#;

    /// Each box's plan bounds `[x0, z0, x1, z1]` and its height span, mm (rounded).
    fn spans(out: &[Solid]) -> Vec<([i64; 4], i64, i64)> {
        let mm = |v: i64| (v + v.signum() * 500) / 1000;
        out.iter()
            .map(|s| {
                let xs = s.ring.map(|p| p[0]);
                let zs = s.ring.map(|p| p[1]);
                let (x0, x1) = (*xs.iter().min().unwrap(), *xs.iter().max().unwrap());
                let (z0, z1) = (*zs.iter().min().unwrap(), *zs.iter().max().unwrap());
                ([mm(x0), mm(z0), mm(x1), mm(z1)], mm(s.y0), mm(s.y1))
            })
            .collect()
    }

    /// #7893: Eden's washing lines (`most` 3) each held two linens in their one slot, and the auditor, which knew only
    /// a seat's places, named `slot-over-full` on every pass. A thing slot holds what its slots row says.
    #[test]
    fn a_thing_slot_holds_its_rows_most() {
        let u = Value::Uint;
        let slots = Value::Array(vec![
            Value::Array(vec![u(1), u(0), u(1500), u(0), u(0), u(3)]),
            Value::Array(vec![u(2), u(0), u(65), u(0)]),
        ]);
        assert_eq!(slot_most(&slots, 1), Some(3));
        assert_eq!(
            slot_most(&slots, 2),
            Some(1),
            "a row with no capacity holds one"
        );
        assert_eq!(slot_most(&slots, 3), None, "a slot the field does not have");
    }

    #[test]
    fn a_lying_frames_walk_boxes_lie_with_it() {
        let im = import_eden::load(FRAME).expect("the frame loads");
        let h = im.tree.handle(im.nodes["e_frame"]).unwrap();
        // Laid on its back: a quarter turn about +x (its up to +z), its lowest face lifted to the floor (0.05 m).
        let [w, _, s, _] = yaw(90_000).unwrap().parts();
        let lying = Xform {
            pos: Vec3::new(0, 50_000, 0),
            rot: Quat::new(w, s, 0, 0).unwrap(),
        };
        let mut out = Vec::new();
        solids_of(&im.tree, h, &lying, &mut out).unwrap();
        // Each post lies along +z, 2.4 m long and 0.1 m wide, its top 0.1 m off the floor: never a box 2.4 m tall
        // and of no width at its foot.
        assert_eq!(
            spans(&out),
            vec![
                ([-1050, 0, -950, 2400], 0, 100),
                ([950, 0, 1050, 2400], 0, 100)
            ]
        );
        // Standing (no turn), its walk boxes are as before.
        out.clear();
        solids_of(&im.tree, h, &Xform::IDENTITY, &mut out).unwrap();
        assert_eq!(
            spans(&out),
            vec![
                ([-1050, -50, -950, 50], 0, 2400),
                ([950, -50, 1050, 50], 0, 2400)
            ]
        );
    }

    #[test]
    fn a_lying_frame_also_turned_about_the_vertical_keeps_its_walk_boxes_turned_with_it() {
        let im = import_eden::load(FRAME).expect("the frame loads");
        let h = im.tree.handle(im.nodes["e_frame"]).unwrap();
        let [w, _, s, _] = yaw(90_000).unwrap().parts();
        let roll = Quat::new(w, s, 0, 0).unwrap();
        let lift = Vec3::new(0, 50_000, 0);
        let flat = Xform {
            pos: lift,
            rot: roll,
        };
        let mut lying = Vec::new();
        solids_of(&im.tree, h, &flat, &mut lying).unwrap();
        // The same lying frame, then turned 30 degrees about the vertical (an oblique turn: a yaw and a tilt).
        let turn = yaw(30_000).unwrap();
        let oblique = Xform {
            pos: lift,
            rot: turn.then(roll).unwrap(),
        };
        let mut out = Vec::new();
        solids_of(&im.tree, h, &oblique, &mut out).unwrap();
        assert_eq!(out.len(), 2);
        for (a, b) in out.iter().zip(&lying) {
            // Its walk boxes are the lying frame's, turned the same 30 degrees, within a few µm of rounding.
            for (p, q) in a.ring.iter().zip(&b.ring) {
                let q = turn.rotate(Vec3::new(q[0], 0, q[1])).unwrap();
                assert!(
                    (p[0] - q.x).abs() <= 3 && (p[1] - q.z).abs() <= 3,
                    "{p:?} against {q:?}"
                );
            }
            assert_eq!((a.y0, a.y1), (b.y0, b.y1));
        }
    }

    #[test]
    fn a_frame_on_its_side_reads_its_walk_boxes_along_its_z() {
        let im = import_eden::load(FRAME).expect("the frame loads");
        let h = im.tree.handle(im.nodes["e_frame"]).unwrap();
        // On its side: a quarter turn about +z, so its own x points up (its up to -x); the low post's face on the
        // floor (lifted 1.05 m). Its x's plan is nothing, so the plan box runs along its z.
        let [w, _, s, _] = yaw(90_000).unwrap().parts();
        let side = Xform {
            pos: Vec3::new(0, 1_050_000, 0),
            rot: Quat::new(w, 0, 0, s).unwrap(),
        };
        let mut out = Vec::new();
        solids_of(&im.tree, h, &side, &mut out).unwrap();
        // Each post lies along -x, 2.4 m long and 0.1 m wide: one on the floor, the other 2 m above it.
        assert_eq!(
            spans(&out),
            vec![
                ([-2400, -50, 0, 50], 0, 100),
                ([-2400, -50, 0, 50], 2000, 2100)
            ]
        );
    }
}

#[cfg(test)]
mod tops_moved {
    //! #6815: where two sets of tops differ is the box of each top one has and the other has not, and nothing else.
    use super::*;

    fn cover(x: i64, z: i64, y: i64) -> Surface {
        let s = 2_000_000;
        Surface {
            y,
            ring: vec![[x, z], [x + s, z], [x + s, z + s], [x, z + s]],
        }
    }

    #[test]
    fn only_the_tops_that_differ_are_where_the_tops_moved() {
        let raw = Terrain {
            side: 20_000_000,
            tiles: Default::default(),
            tops: Default::default(),
        };
        let (a, b, c) = (
            cover(0, 0, 200_000),
            cover(10_000_000, 0, 200_000),
            cover(0, 30_000_000, 40_000),
        );
        let before = raw.with_tops(&[a.clone(), b.clone()]);
        assert!(
            before
                .tops_moved(&raw.with_tops(&[b.clone(), a.clone()]))
                .is_empty(),
            "the same tops in any order"
        );
        // `b` taken, `c` brought, `a` kept: the boxes of `b` and `c`, in the tops' order.
        let after = raw.with_tops(&[a.clone(), c.clone()]);
        let mut moved = before.tops_moved(&after);
        moved.sort();
        assert_eq!(
            moved,
            vec![
                [0, 30_000_000, 2_000_000, 32_000_000],
                [10_000_000, 0, 12_000_000, 2_000_000]
            ]
        );
        // `a` raised: its box, once in each.
        let raised = raw.with_tops(&[cover(0, 0, 300_000), b]);
        assert_eq!(
            before.tops_moved(&raised),
            vec![[0, 0, 2_000_000, 2_000_000]; 2]
        );
        assert!(after.tops_moved(&raw).len() == 2 && raw.tops_moved(&raw).is_empty());
        // One box, two heights: only the height that differs; a top twice against once: the one left over.
        let (low, high) = (cover(0, 0, 100_000), cover(0, 0, 300_000));
        let both = raw.with_tops(&[high.clone(), low.clone()]);
        assert_eq!(
            both.tops_moved(&raw.with_tops(&[low.clone(), cover(0, 0, 200_000)])),
            vec![[0, 0, 2_000_000, 2_000_000]; 2]
        );
        assert!(
            both.tops_moved(&raw.with_tops(&[low.clone(), high]))
                .is_empty()
        );
        let twice = raw.with_tops(&[low.clone(), low.clone()]);
        assert_eq!(twice.tops_moved(&raw.with_tops(&[low])).len(), 1);
    }
}

#[cfg(test)]
mod waters_near_edges {
    //! #7650: [`high_edges`] asks only the waters near a cover ([`waters_near`]); at every point it can ask, those give
    //! the same answer as every water.
    use super::*;

    #[test]
    fn the_waters_near_a_cover_answer_as_every_water_does() {
        let water = |ring: Vec<Xz>, line: Vec<Xz>, width: i64| Water {
            place: Id::new(Scope([0; 16]), 1).unwrap(),
            ring,
            line,
            width,
            level: 0,
        };
        let square = |x: i64, z: i64, s: i64| vec![[x, z], [x + s, z], [x + s, z + s], [x, z + s]];
        // A cover 4 m square, and waters about it: a pond touching it, one just beyond reach, one far off; a river
        // passing its corner, one passing just within reach, one far off, one of negative width (wet within half of
        // it all the same) 300 mm off its east edge, and one whose bounds miss the reach by 1 µm.
        let cover: Vec<Xz> = square(0, 0, 4_000_000);
        let waters = vec![
            water(square(4_020_000, 1_000_000, 2_000_000), vec![], 0),
            water(square(4_050_000 + 17, 0, 1_000_000), vec![], 0),
            water(square(90_000_000, 0, 1_000_000), vec![], 0),
            water(
                vec![],
                vec![[-3_000_000, 5_000_000], [5_000_000, -3_000_000]],
                600_000,
            ),
            water(
                vec![],
                vec![[-2_000_000, 4_400_000], [6_000_000, 4_400_000]],
                700_000,
            ),
            water(
                vec![],
                vec![[0, 70_000_000], [9_000_000, 70_000_000]],
                900_000,
            ),
            water(
                vec![],
                vec![[4_300_000, -1_000_000], [4_300_000, 5_000_000]],
                -600_000,
            ),
            water(
                vec![],
                vec![[-1_000_000, 4_350_033], [5_000_000, 4_350_033]],
                600_000,
            ),
        ];
        let near = waters_near(&waters, &cover, 50_000);
        let kept = |k: usize| near.iter().any(|w| std::ptr::eq(*w, &waters[k]));
        assert!(kept(6), "the river of negative width is kept");
        assert!(!kept(7), "the river 1 µm beyond reach is left out");
        assert!(
            near.len() < waters.len(),
            "{} of {} near",
            near.len(),
            waters.len()
        );
        // Every point within 50 mm of the cover's edge, inside or out, every 10 mm along it and every 5 mm across.
        let mut asked = 0;
        for k in 0..4 {
            let (a, b) = (cover[k], cover[(k + 1) % 4]);
            for i in 0..=400 {
                let p = [
                    a[0] + (b[0] - a[0]) * i / 400,
                    a[1] + (b[1] - a[1]) * i / 400,
                ];
                for off in (-50_000..=50_000).step_by(5_000) {
                    for q in [[p[0] + off, p[1]], [p[0], p[1] + off]] {
                        assert_eq!(wet(near.iter().copied(), q), wet(&waters, q), "at {q:?}");
                        asked += 1;
                    }
                }
            }
        }
        assert!(asked > 30_000);
        assert!(
            waters.iter().any(|w| wet([w], [4_030_000, 1_500_000])),
            "a near water is wet at the edge"
        );
    }
}
