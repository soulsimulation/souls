//! Where the bodies of one slot of several places stand: the slot's arrangement (#6479).
//!
//! A body slot that holds several bodies (an entry's `most` above one) names how they stand with its `arrange` key:
//! `{"shape": "grid" | "rows" | "line" | "pairs", "apart_mm": n, "row_mm": n, "facing": "front" | "centre" | "partner"
//! | "<a point of the entry>"}`. Absent, it is today's `grid`. [`places`] is the one place every slot's places are worked
//! out: a pure function of the arrangement, the count, the space the places must fit in and the slot's point and
//! facing, integers only. Its order is the fill order, and the first place is the slot's point (a seat's place 0; a ring's are round it). The
//! world sends each walker to a standing slot of several places to its lowest free place (`worldd::acts`'s
//! `aim_places`), and hands a body into the place it walked to (`sim::slots`, #5883), so bodies fill in this order. A
//! body in its place is turned to its facing (#6774).
//!
//! - `grid`: the points of a triangular grid around the slot's point, ring by ring outward (E16, #5883).
//! - `rows`: rows across the slot's front (its `yaw_mdeg`), the front one first (its first place the slot's point), each filled from the slot's point's column, then from its middle outward, each further back by `row_mm`:
//!   an audience facing a stage. A row of an even count has its middle half a pitch from that column, so an entry
//!   that wants one centred puts its slot's point half a pitch off its space's middle.
//! - `line`: one behind another from the slot's point, its head, back from the slot's front: a queue at a counter.
//! - `pairs`: two lines `row_mm` apart across the slot's front, filled two by two as a row is, face to face.
//! - `ring` (#6481): a ring round the slot's point, its first place straight ahead of it on the slot's front, the rest a
//!   whole turn's even share apart, radius `max(apart * n / 2π, 600 mm)` for `n` places (wider when that puts two
//!   neighbours nearer than a body's clearance). Its places are round the point, none on it. An activity on open
//!   ground stands its members in one ([`around`]); a thing's slot names none ([`Arrange::of`]).
//!
//! A place's facing is a yaw in millidegrees in the same axes and sense as a slot's own `yaw_mdeg` (its +z turned by
//! it). `front` faces every place the slot's way; `centre` toward the middle of the space (a ring's, its middle); `partner` toward the other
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
    Ring,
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

/// A ring's least radius, µm (#6481).
const RING_LEAST: i64 = 600_000;
/// The most places one ring or one open-ground arrangement is worked out for, so the count is bounded.
const OPEN_MOST: u64 = 1_000;
/// The side of the space an open-ground ring or grid stands in, µm: a kilometre, as no thing's bounds are larger.
const OPEN: i64 = 1_000_000_000;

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
/// which is today's). A ring's `most` places all stand round the slot's point, `most` its count.
pub fn places(a: &Arrange, most: u64, space: Space) -> Vec<(Vec3, i64)> {
    places_sized(a, most, space, &[])
}

/// How much more than their room two places of bodies wider than standard ones keep, µm (#7081): a walk to a place
/// ends within 10 mm of its spot (`skills::route::ON_SPOT`), or up to 50 mm (`skills::route::AT_SPOT`) when held
/// short there, and a shape turned into its activity's frame rounds each place by a few
/// micrometres, so a member standing that far toward a co-member's place still leaves it its room. The spot tables
/// refuse a place even a micrometre short of its room, and wide bodies packed close have no room to be stepped aside.
const ROOM_SPARE: i64 = 50_000;

/// The room places of a body of `a` and one of `b` keep, µm: [`Size::room_mm`], and [`ROOM_SPARE`] more when that is
/// more than two standard bodies keep (two standard bodies keep theirs exactly, as shapes always have). A shape that
/// closes up keeps its places this far from bodies at rest that are not its members, too (#7111,
/// `sim::activity::places::clear_of`).
pub fn room_um(a: Size, b: Size) -> i64 {
    let room = a.room_mm(b) * 1000;
    if room > Size::Standard.room_mm(Size::Standard) * 1000 {
        room + ROOM_SPARE
    } else {
        room
    }
}

/// The least distance two places of bodies of `sizes` keep, µm: the most room any two of them keep
/// ([`room_um`]; a class with itself only when two are of it), and never less than two standard bodies keep.
/// Room does not grow with size alone (a small and a standard body keep more than two standard ones), so every pair
/// of the classes present is counted.
fn widest(sizes: &[Size]) -> i64 {
    let standard = Size::Standard.room_mm(Size::Standard) * 1000;
    let count = |c: Size| sizes.iter().filter(|s| **s == c).count();
    let mut most = standard;
    for (i, a) in Size::ALL.iter().enumerate() {
        for b in &Size::ALL[i..] {
            let present = if a == b {
                count(*a) >= 2
            } else {
                count(*a) >= 1 && count(*b) >= 1
            };
            if present {
                most = most.max(room_um(*a, *b));
            }
        }
    }
    most
}

/// [`places`] for bodies of `sizes`, in fill order (#7081; none given: standard bodies). Rows, a line, pairs and a grid
/// are spaced by the widest two bodies' room, at least; a ring gives each two neighbours their own room
/// ([`ring_sized`]).
fn places_sized(a: &Arrange, most: u64, space: Space, sizes: &[Size]) -> Vec<(Vec3, i64)> {
    let r = Size::Standard.radius_mm() * 1000;
    let wide = widest(sizes);
    let pitch = a.apart.map_or(wide, |p| p.max(wide));
    let row = a.row.map_or(pitch, |p| p.max(wide));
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
        Shape::Ring => ring_sized(
            a.apart.map_or(2 * r, |p| p.max(2 * r)),
            most.min(OPEN_MOST),
            sizes,
        )
        .into_iter()
        .filter_map(|(ahead, turn)| {
            let o = Quat::from_yaw_mdeg((lay + turn).rem_euclid(TURN))
                .ok()?
                .rotate(Vec3::new(0, 0, ahead))
                .ok()?;
            fits(o).then_some((o, false))
        })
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
                // A ring's middle is the slot's point.
                Facing::Centre if a.shape == Shape::Ring => {
                    yaw_toward(-o.x, -o.z, r).unwrap_or(lay)
                }
                Facing::Centre => yaw_toward(-here.x, -here.z, r).unwrap_or(lay),
                // The first of a pair faces back toward its partner behind it; the second faces ahead toward it.
                Facing::Partner if !second && a.shape == Shape::Pairs => lay + TURN / 2,
                Facing::Partner => lay,
            };
            (o, yaw.rem_euclid(TURN))
        })
        .collect()
}

/// A ring of `n` places `pitch` apart round its middle (#6481): each place's distance ahead of the middle and its turn
/// from the front, millidegrees, the first straight ahead. Its radius is `max(pitch * n / 2π, 600 mm)`, grown a
/// millimetre at a time while two neighbours (the first two) would stand nearer than a body's clearance `2 * r`.
fn ring(pitch: i64, n: u64, r: i64) -> Vec<(i64, i64)> {
    let Ok(n) = i64::try_from(n) else {
        return Vec::new();
    };
    if n == 0 {
        return Vec::new();
    }
    let step = TURN / n;
    let mut radius = (pitch * n * 1000 / 6283).max(RING_LEAST);
    let apart = |radius: i64| -> Option<i64> {
        let q = Quat::from_yaw_mdeg(step.rem_euclid(TURN)).ok()?;
        let b = q.rotate(Vec3::new(0, 0, radius)).ok()?;
        let (dx, dz) = (i128::from(b.x), i128::from(b.z - radius));
        i64::try_from((dx * dx + dz * dz).isqrt()).ok()
    };
    while n > 1 && apart(radius).is_some_and(|d| d < 2 * r) {
        radius += 1_000;
    }
    (0..n).map(|k| (radius, k * step)).collect()
}

/// A ring of `n` places for bodies of `sizes`, in the ring's order (#7081): [`ring`]'s when they are all of one size
/// (none given: standard), `pitch` or their room apart, whichever is more. Otherwise each two neighbours are given
/// `pitch` or their own room ([`room_um`]), whichever is more, as their share of the turn, and the radius is
/// grown a hundredth at a time from those shares' sum over 2π (at least a ring's least) until every two members (of up
/// to [`RING_PAIRS`]; of more, every two neighbours, as the ring is then nearly straight between them) stand their
/// room apart.
fn ring_sized(pitch: i64, n: u64, sizes: &[Size]) -> Vec<(i64, i64)> {
    let count = usize::try_from(n).unwrap_or(usize::MAX);
    let size = |k: usize| sizes.get(k).copied().unwrap_or(Size::Standard);
    let room = |i: usize, j: usize| room_um(size(i), size(j));
    if count < 2 || (1..count).all(|k| size(k) == size(0)) {
        let need = room(0, 0);
        return ring(pitch.max(need), n, need / 2);
    }
    let gaps: Vec<i64> = (0..count)
        .map(|k| pitch.max(room(k, (k + 1) % count)))
        .collect();
    let total: i128 = gaps.iter().map(|g| i128::from(*g)).sum();
    let mut turns = Vec::with_capacity(count);
    let mut so_far = 0i128;
    for g in &gaps {
        turns.push(i64::try_from(i128::from(TURN) * so_far / total).unwrap_or(0));
        so_far += i128::from(*g);
    }
    let at = |radius: i64, k: usize| -> Option<Vec3> {
        Quat::from_yaw_mdeg(turns[k].rem_euclid(TURN))
            .ok()?
            .rotate(Vec3::new(0, 0, radius))
            .ok()
    };
    let clear = |radius: i64| -> bool {
        let Some(pts) = (0..count)
            .map(|k| at(radius, k))
            .collect::<Option<Vec<_>>>()
        else {
            return true;
        };
        let apart = |i: usize, j: usize| {
            let (dx, dz) = (
                i128::from(pts[i].x - pts[j].x),
                i128::from(pts[i].z - pts[j].z),
            );
            (dx * dx + dz * dz).isqrt() >= i128::from(room(i, j))
        };
        if count <= RING_PAIRS {
            (0..count).all(|i| (i + 1..count).all(|j| apart(i, j)))
        } else {
            (0..count).all(|i| apart(i, (i + 1) % count))
        }
    };
    let mut radius = i64::try_from(total * 1000 / 6283)
        .unwrap_or(OPEN / 4)
        .max(RING_LEAST);
    while radius < OPEN / 4 && !clear(radius) {
        radius += radius / 100;
    }
    turns.into_iter().map(|t| (radius, t)).collect()
}

/// Up to how many members of a ring every two are checked for their room ([`ring_sized`]).
const RING_PAIRS: usize = 64;

/// Where `n` bodies of one arrangement stand on open ground (#6481), in a frame whose origin is the group's middle and
/// whose front is +z (an activity's own frame, `sim::activity::places`): each place's point, µm, and its facing,
/// millidegrees, in fill order. The space is sized by the count: a ring stands round the origin; rows are as many
/// places wide as the count's square root (rounded up), as many deep as they need; a line runs back from its head;
/// pairs stand across in two lines. Each is centred on the origin, so a group that grows or shrinks keeps its middle.
pub fn around(a: &Arrange, n: u64) -> Vec<(Vec3, i64)> {
    around_sized(a, n, &[])
}

/// [`around`] for bodies of `sizes`, in fill order (#7081): the shape is spaced by its members' rooms, the room the
/// world keeps between two bodies' places when it grants one ([`Size::room_mm`]), so every place can be granted. A
/// member no size is given for is a standard body; standard bodies stand as [`around`] has them.
pub fn around_sized(a: &Arrange, n: u64, sizes: &[Size]) -> Vec<(Vec3, i64)> {
    let n = n.min(OPEN_MOST);
    let Ok(count) = i64::try_from(n) else {
        return Vec::new();
    };
    if count == 0 {
        return Vec::new();
    }
    let r = Size::Standard.radius_mm() * 1000;
    let wide = widest(sizes);
    let pitch = a.apart.map_or(wide, |p| p.max(wide));
    let row = a.row.map_or(pitch, |p| p.max(wide));
    // A box `cols` places wide centred on the origin: an even count's places stand half a pitch either side of it.
    let across = |cols: i64| if cols % 2 == 0 { -pitch / 2 } else { 0 };
    // Two micrometres over, so a place exactly at the box's edge is in it after halving.
    let (size, at) = match a.shape {
        Shape::Grid | Shape::Ring => ([OPEN, OPEN], Vec3::ZERO),
        Shape::Rows => {
            let mut cols = count.isqrt();
            if cols * cols < count {
                cols += 1;
            }
            let rows = (count + cols - 1) / cols;
            (
                [cols * pitch + 2, rows * row + 2],
                Vec3::new(across(cols), 0, (rows - 1) * row / 2),
            )
        }
        Shape::Line => (
            [2 * r + 2, count * pitch + 2],
            Vec3::new(0, 0, (count - 1) * pitch / 2),
        ),
        Shape::Pairs => {
            let cols = (count + 1) / 2;
            (
                [cols * pitch + 2, 2 * row + 2],
                Vec3::new(across(cols), 0, row / 2),
            )
        }
    };
    places_sized(a, n, Space { size, at, yaw: 0 }, sizes)
        .into_iter()
        .map(|(o, yaw)| (Vec3::new(at.x + o.x, 0, at.z + o.z), yaw))
        .collect()
}

/// The two places of the `k`-th pair of an activity whose members stand in pairs on open ground (#6491), in the
/// activity's own frame (origin its middle, front +z), µm and millidegrees, its first then its second: the pair's
/// column is `apart` from the next, filled from the middle outward (the middle, then one to the right, one to the left,
/// and so on), and its two places stand across a row's distance, the first on the front side. Unlike [`around`]'s
/// pairs, a pair's places do not depend on how many pairs there are, so a pair keeps its place while others join and
/// leave, and a joiner walks to a free place beside one waiting.
pub fn pair_places(a: &Arrange, k: usize) -> [(Vec3, i64); 2] {
    let r = Size::Standard.radius_mm() * 1000;
    let pitch = a.apart.map_or(2 * r, |p| p.max(2 * r));
    let row = a.row.map_or(pitch, |p| p.max(2 * r));
    let k = i64::try_from(k).unwrap_or(i64::MAX / 2);
    let column = if k % 2 == 1 { (k + 1) / 2 } else { -(k / 2) };
    let x = column.saturating_mul(pitch);
    let at = [Vec3::new(x, 0, row / 2), Vec3::new(x, 0, -(row / 2))];
    let yaw = |first: bool, p: Vec3| match a.facing {
        // The first faces back toward its partner behind it; the second ahead toward it.
        Facing::Partner if first => TURN / 2,
        Facing::Partner | Facing::Front => 0,
        Facing::Centre => yaw_toward(-p.x, -p.z, r).unwrap_or(0),
        Facing::Toward([tx, tz]) => yaw_toward(tx - p.x, tz - p.z, r).unwrap_or(0),
    };
    [(at[0], yaw(true, at[0])), (at[1], yaw(false, at[1]))]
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
