//! Where the bodies of one slot of several places stand: the slot's arrangement (#6479).
//!
//! A body slot that holds several bodies (an entry's `most` above one) names how they stand with its `arrange` key:
//! `{"shape": "grid" | "rows" | "line" | "pairs", "apart_mm": n, "row_mm": n, "facing": "front" | "centre" | "partner"
//! | "<a point of the entry>"}`. Absent, it is today's `grid`. [`places`] is the one place every slot's places are worked
//! out: a pure function of the arrangement, the count, the space the places must fit in and the slot's point and
//! facing, integers only. Its order is the fill order, and the first place is the slot's point (a seat's place 0). The
//! world hands a body into the lowest free place, and one standing into a shape that [`Shape::fills_in_order`] too; one
//! standing into a grid takes the free place nearest it (`sim::slots`, #5883). A body in its place is turned to its
//! facing (#6774).
//!
//! - `grid`: the points of a triangular grid around the slot's point, ring by ring outward (E16, #5883).
//! - `rows`: rows across the slot's front (its `yaw_mdeg`), the front one first (its first place the slot's point), each filled from the slot's point's column, then from its middle outward, each further back by `row_mm`:
//!   an audience facing a stage. A row of an even count has its middle half a pitch from that column, so an entry
//!   that wants one centred puts its slot's point half a pitch off its space's middle.
//! - `line`: one behind another from the slot's point, its head, back from the slot's front: a queue at a counter.
//! - `pairs`: two lines `row_mm` apart across the slot's front, filled two by two as a row is, face to face.
//!
//! A place's facing is a yaw in millidegrees in the same axes and sense as a slot's own `yaw_mdeg` (its +z turned by
//! it). `front` faces every place the slot's way; `centre` toward the middle of the space; `partner` toward the other
//! of its pair (`pairs` only); a point's name toward that point. No place is nearer another than a standard body's
//! clearance, nor has its clearance outside the space.

use crate::kinds::sizes::Size;
use crate::pose::{Quat, Vec3};
use crate::rules::json::Value as Json;

/// How a slot's places are laid out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Grid,
    Rows,
    Line,
    Pairs,
}

impl Shape {
    /// Whether a body takes this shape's places in their order, its fill order (#6774): the front row first, a line
    /// from its head, pairs two by two. A grid's are taken nearest first, where a body walked to (a dance floor, #5883).
    pub fn fills_in_order(self) -> bool {
        self != Shape::Grid
    }
}

/// Which way each place faces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Facing {
    /// The slot's own way.
    Front,
    /// Toward the middle of the space the places fit in.
    Centre,
    /// Toward the other of its pair.
    Partner,
    /// Toward a point, `[x, z]` µm in the space's frame (the entry's point, as the caller places it).
    Toward([i64; 2]),
}

/// A slot's arrangement: its shape, how far apart its places are along a row or line, how far apart its rows are, and
/// which way each place faces. Lengths are µm; `None` is a standard body's clearance diameter (for `row`, `apart`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arrange {
    pub shape: Shape,
    pub apart: Option<i64>,
    pub row: Option<i64>,
    pub facing: Facing,
}

impl Default for Arrange {
    /// Today's: a grid, its places a body's clearance apart, each facing the slot's way.
    fn default() -> Arrange {
        Arrange {
            shape: Shape::Grid,
            apart: None,
            row: None,
            facing: Facing::Front,
        }
    }
}

/// The space a slot's places must fit in: a box `size` µm across x and z, centred on its frame's origin, and the slot's
/// point `at` and facing `yaw` (millidegrees) in that frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Space {
    pub size: [i64; 2],
    pub at: Vec3,
    pub yaw: i64,
}

/// How many rings of grid points around a slot's point are looked in: three for a slot of up to 37 bodies (all three
/// rings' places and its point), as many as [`RINGS_MOST`] for more (#5883: a dance floor of 120), so that places the
/// space cuts off on one side are made up on another.
const RINGS: i64 = 3;
const RINGS_MOST: i64 = 24;

/// A whole turn, millidegrees.
const TURN: i64 = 360_000;

impl Arrange {
    /// The arrangement body slot `slot` of an entry names (its `arrange`, with the slot's own `apart_mm` when the
    /// arrangement gives none), `points` the entry's points: a named facing point is placed by `point`, which carries
    /// its `at_mm` (µm, the thing's axes) into the space's frame. Absent: today's grid. Refused, by what is wrong, for
    /// an unknown key, shape or facing, a length not a whole millimetre above zero, or `partner` for a shape not of
    /// pairs.
    pub fn of(
        slot: &Json,
        points: Option<&Json>,
        point: &dyn Fn(Vec3) -> [i64; 2],
    ) -> Result<Arrange, String> {
        let mm = |v: Option<&Json>, key: &str| -> Result<Option<i64>, String> {
            match v {
                None => Ok(None),
                Some(Json::Int(n)) if *n > 0 => i64::try_from(*n)
                    .ok()
                    .and_then(|n| n.checked_mul(1000))
                    .map(Some)
                    .ok_or_else(|| format!("{key} is too large")),
                Some(_) => Err(format!("{key} is whole millimetres above zero")),
            }
        };
        let slot_apart = mm(slot.get("apart_mm"), "apart_mm")?;
        let Some(a) = slot.get("arrange") else {
            return Ok(Arrange {
                apart: slot_apart,
                ..Arrange::default()
            });
        };
        let Some(keys) = a.obj() else {
            return Err("arrange is an object".into());
        };
        if let Some((k, _)) = keys
            .iter()
            .find(|(k, _)| !["shape", "apart_mm", "row_mm", "facing"].contains(&k.as_str()))
        {
            return Err(format!("arrange has no key {k}"));
        }
        let shape = match a.get("shape").map(Json::str) {
            None | Some(Some("grid")) => Shape::Grid,
            Some(Some("rows")) => Shape::Rows,
            Some(Some("line")) => Shape::Line,
            Some(Some("pairs")) => Shape::Pairs,
            _ => return Err("arrange.shape is grid, rows, line or pairs".into()),
        };
        let facing = match a.get("facing").map(Json::str) {
            None if shape == Shape::Pairs => Facing::Partner,
            None | Some(Some("front")) => Facing::Front,
            Some(Some("centre")) => Facing::Centre,
            Some(Some("partner")) if shape == Shape::Pairs => Facing::Partner,
            Some(Some("partner")) => return Err("arrange.facing partner is for pairs".into()),
            Some(Some(name)) => {
                let p = points
                    .and_then(|p| p.get(name))
                    .and_then(|p| p.get("at_mm"))
                    .and_then(Json::arr)
                    .and_then(|v| match v {
                        [Json::Int(x), Json::Int(y), Json::Int(z)] => Some(Vec3::new(
                            i64::try_from(*x).ok()?.checked_mul(1000)?,
                            i64::try_from(*y).ok()?.checked_mul(1000)?,
                            i64::try_from(*z).ok()?.checked_mul(1000)?,
                        )),
                        _ => None,
                    })
                    .ok_or_else(|| format!("arrange.facing {name} is no point of this entry"))?;
                Facing::Toward(point(p))
            }
            Some(None) => return Err("arrange.facing is a word".into()),
        };
        Ok(Arrange {
            shape,
            apart: mm(a.get("apart_mm"), "arrange.apart_mm")?.or(slot_apart),
            row: mm(a.get("row_mm"), "arrange.row_mm")?,
            facing,
        })
    }
}

/// Place `k` of `most` (0 is the first a body takes): its offset from the slot's point and its facing ([`places`]).
pub fn place(a: &Arrange, k: u64, most: u64, space: Space) -> Option<(Vec3, i64)> {
    places(a, most, space)
        .get(usize::try_from(k).ok()?)
        .copied()
}

/// The places of a slot that holds `most` bodies in `space`, in fill order: each one's offset from the slot's point in
/// the space's frame, µm (its height 0), and its facing, millidegrees. At most `most`; fewer when fewer fit. The first
/// place is always the slot's point (offset 0), as a seat's place 0 is; none when it does not fit (but for a grid's,
/// which is today's).
pub fn places(a: &Arrange, most: u64, space: Space) -> Vec<(Vec3, i64)> {
    let r = Size::Standard.radius_mm() * 1000;
    let pitch = a.apart.map_or(2 * r, |p| p.max(2 * r));
    let row = a.row.map_or(pitch, |p| p.max(2 * r));
    let take = usize::try_from(most).unwrap_or(usize::MAX);
    let [w, d] = space.size;
    let at = space.at;
    let fits = |o: Vec3| (at.x + o.x).abs() + r <= w / 2 && (at.z + o.z).abs() + r <= d / 2;
    // The way the shape is laid: the slot's own (its front, the way an entry turns it), whatever each place faces, so a
    // place's position never depends on where it looks.
    let lay = space.yaw;
    let Ok(q) = Quat::from_yaw_mdeg(lay.rem_euclid(TURN)) else {
        return Vec::new();
    };
    // A point `across` along a row and `ahead` toward the front, in the space's frame.
    let turned = |across: i64, ahead: i64| q.rotate(Vec3::new(across, 0, ahead)).ok();
    // (offset, whether it is the second of a pair).
    let laid: Vec<(Vec3, bool)> = match a.shape {
        Shape::Grid => grid(most, pitch, &fits)
            .into_iter()
            .map(|o| (o, false))
            .collect(),
        Shape::Rows => {
            let mut out = Vec::new();
            for n in 0i64.. {
                if out.len() >= take {
                    break;
                }
                let Some(across) = across_fit(pitch, &|u| turned(u, -n * row).filter(|o| fits(*o)))
                else {
                    break;
                };
                out.extend(
                    across
                        .into_iter()
                        .filter_map(|u| turned(u, -n * row))
                        .map(|o| (o, false)),
                );
            }
            out
        }
        Shape::Line => (0i64..)
            .map(|n| turned(0, -n * pitch))
            .take_while(|o| o.is_some_and(&fits))
            .flatten()
            .take(take)
            .map(|o| (o, false))
            .collect(),
        Shape::Pairs => {
            let both = |u: i64| {
                let (a, b) = (turned(u, 0)?, turned(u, -row)?);
                (fits(a) && fits(b)).then_some(a)
            };
            across_fit(pitch, &both)
                .unwrap_or_default()
                .into_iter()
                .filter_map(|u| Some([(turned(u, 0)?, false), (turned(u, -row)?, true)]))
                .flatten()
                .collect()
        }
    };
    laid.into_iter()
        .take(take)
        .map(|(o, second)| {
            let here = Vec3::new(at.x + o.x, 0, at.z + o.z);
            let yaw = match a.facing {
                Facing::Front => space.yaw,
                Facing::Toward([x, z]) => yaw_toward(x - here.x, z - here.z, r).unwrap_or(lay),
                Facing::Centre => yaw_toward(-here.x, -here.z, r).unwrap_or(lay),
                // The first of a pair faces back toward its partner behind it; the second faces ahead toward it.
                Facing::Partner if !second && a.shape == Shape::Pairs => lay + TURN / 2,
                Facing::Partner => lay,
            };
            (o, yaw.rem_euclid(TURN))
        })
        .collect()
}

/// A grid's places beyond its point (E16), offsets from it: the points of a triangular grid `pitch` apart, ring by ring
/// outward (in a ring by x, then z), each that `fits`, at most `most - 1`. Today's `more_places` (#5883), unchanged.
fn grid(most: u64, pitch: i64, fits: &dyn Fn(Vec3) -> bool) -> Vec<Vec3> {
    let row = pitch * 866_025 / 1_000_000;
    let rings = if most <= 37 { RINGS } else { RINGS_MOST };
    // Nearest first by ring (the grid's own distance, exact where rounded lengths are not), then by x and z.
    let mut grid: Vec<(i64, i64, i64)> = (-rings..=rings)
        .flat_map(|b| (-rings..=rings).map(move |a| (a, b)))
        .map(|(a, b)| {
            let ring = a.abs().max(b.abs()).max((a + b).abs());
            (ring, a * pitch + b * pitch / 2, b * row)
        })
        .filter(|&(ring, x, z)| ring > 0 && ring <= rings && fits(Vec3::new(x, 0, z)))
        .collect();
    grid.sort_unstable();
    let more = usize::try_from(most.saturating_sub(1)).unwrap_or(usize::MAX);
    std::iter::once(Vec3::ZERO)
        .chain(
            grid.into_iter()
                .take(more)
                .map(|(_, x, z)| Vec3::new(x, 0, z)),
        )
        .collect()
}

/// The places of one row `pitch` apart, as their distances along it from the slot's point's column, in fill order: that
/// column first (so a row's first place is on the line through the slot's point, and the first row's is the slot's point,
/// a seat's place 0), then the others from the row's middle outward, the far side (+) first on a tie. A row is as long
/// as its places `fit` on both sides of that column (the space is a box, so they are one run); `None` when that column
/// does not fit.
fn across_fit(pitch: i64, fit: &dyn Fn(i64) -> Option<Vec3>) -> Option<Vec<i64>> {
    // A box no wider than this many places either side, so the count is bounded.
    const MOST: i64 = 1_000;
    fit(0)?;
    let reach = |side: i64| {
        (1..=MOST)
            .take_while(|k| fit(side * k * pitch).is_some())
            .last()
            .unwrap_or(0)
    };
    let (lo, hi) = (-reach(-1), reach(1));
    let mut out: Vec<i64> = (lo..=hi).collect();
    out.sort_by_key(|&k| (k != 0, (2 * k - (lo + hi)).abs(), -k));
    Some(out.into_iter().map(|k| k * pitch).collect())
}

/// The yaw, millidegrees in `[0, 360000)`, that turns +z toward `(dx, dz)` (a slot's sense: its +z turned by its yaw),
/// to the millidegree; `None` within `near` of no distance. Found by halving on the turned +z's side of the line,
/// integers only.
pub fn yaw_toward(dx: i64, dz: i64, near: i64) -> Option<i64> {
    let (x, z) = (i128::from(dx), i128::from(dz));
    if x * x + z * z <= i128::from(near) * i128::from(near) {
        return None;
    }
    // (dot, cross) of the turned +z with the direction: cross > 0 while the direction is further round.
    let side = |mdeg: i64| -> Option<(i128, i128)> {
        let v = Quat::from_yaw_mdeg(mdeg.rem_euclid(TURN))
            .ok()?
            .rotate(Vec3::new(0, 0, 1 << 20))
            .ok()?;
        let (vx, vz) = (i128::from(v.x), i128::from(v.z));
        Some((vx * x + vz * z, vz * x - vx * z))
    };
    let mut best = (0, i128::MIN);
    for m in [0, 90_000, 180_000, 270_000] {
        let (dot, _) = side(m)?;
        if dot > best.1 {
            best = (m, dot);
        }
    }
    // Within 45 degrees of the nearest quarter the cross product changes sign once.
    let (mut lo, mut hi) = (best.0 - 45_000, best.0 + 45_000);
    while hi - lo > 1 {
        let mid = lo + (hi - lo) / 2;
        if side(mid)?.1 > 0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let lo_off = side(lo)?.1.abs();
    let hi_off = side(hi)?.1.abs();
    Some((if lo_off <= hi_off { lo } else { hi }).rem_euclid(TURN))
}

#[cfg(test)]
mod tests;
