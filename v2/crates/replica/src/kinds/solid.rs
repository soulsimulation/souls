//! Ordinary field-12 boxes projected at their composed reader pose. No stored held-box reader is enabled.

use std::collections::BTreeMap;

use crate::encode::Value;
use crate::pose::{PoseRefusal, Quat, UNIT, Vec3};

pub const F_SOLIDS: u64 = 12;
/// Centre and three half-axis vectors in the thing's frame, whole mm. Written when a held load comes to rest.
pub const F_HELD_BOX: u64 = 152;

/// An oriented plan rectangle and its vertical band, in the reader's frame, micrometres.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Solid {
    pub ring: [[i64; 2]; 4],
    pub y0: i64,
    pub y1: i64,
}

/// Whether the frame's up or +x is more than 1/1024 off level. `turn` is the actual composed world turn,
/// not the kind's intended carry turn. Exact yaw is level; the input quaternion is never rewritten.
pub fn tilted(turn: Quat) -> Result<bool, PoseRefusal> {
    let up = turn.rotate(Vec3::new(0, UNIT, 0))?;
    let x = turn.rotate(Vec3::new(UNIT, 0, 0))?;
    let square = |v: i64| i128::from(v) * i128::from(v);
    let off = square(up.x) + square(up.y - UNIT) + square(up.z);
    Ok(off > square(UNIT / 1024) || x.y.abs() > UNIT / 1024)
}

fn pose(e: PoseRefusal) -> String {
    format!("{e:?}")
}

fn wide_sum(a: i128, b: i128, c: i128, d: i128) -> Result<i128, String> {
    a.checked_mul(b)
        .and_then(|x| c.checked_mul(d).and_then(|y| x.checked_add(y)))
        .ok_or_else(|| "solid.out-of-range".into())
}

fn shifted(a: i64, b: i64) -> Result<i64, String> {
    a.checked_add(b).ok_or_else(|| "solid.out-of-range".into())
}

fn rows(v: &Value) -> &[Value] {
    match v {
        Value::Array(a) => a,
        _ => &[],
    }
}

fn um(v: &Value) -> Result<i64, String> {
    let n = match v {
        Value::Uint(n) => i64::try_from(*n).ok(),
        Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    };
    n.filter(|n| (-1_000_000_000..=1_000_000_000).contains(n))
        .map(|n| n * 1000)
        .ok_or_else(|| "a solid's numbers are whole mm within the world".into())
}

/// A row's numbers, µm: `[cx, cz, hx, hz, yaw, y0, y1]`.
fn numbers(r: &Value) -> Result<[i64; 7], String> {
    let n: Vec<i64> = rows(r).iter().take(7).map(um).collect::<Result<_, _>>()?;
    n.try_into()
        .map_err(|_| "a solid is [cx, cz, hx, hz, yaw, y0, y1, …]".into())
}

/// One row's collision box in the reader's frame and the row's composed turn.
fn collision(n: [i64; 7], at: Vec3, turn: Quat) -> Result<(Solid, Quat), String> {
    let [cx, cz, hx, hz, yaw, y0, y1] = n;
    let local = Quat::from_yaw_mdeg(yaw / 1000).map_err(pose)?;
    let origin = at
        .plus(turn.rotate(Vec3::new(cx, 0, cz)).map_err(pose)?)
        .map_err(pose)?;
    let rot = turn.then(local).map_err(pose)?;
    let [_, qx, _, qz] = rot.parts();
    if qx != 0 || qz != 0 {
        // Whole-mm heights have an exact micrometre midpoint, including an odd-mm span.
        let centre = Vec3::new(0, (y0 + y1) / 2, 0);
        let x = Vec3::new(hx, 0, 0);
        let y = Vec3::new(0, (y1 - y0) / 2, 0);
        let z = Vec3::new(0, 0, hz);
        return Ok((project(centre, [x, y, z], origin, rot)?, rot));
    }
    let p = |x, z| {
        origin
            .plus(rot.rotate(Vec3::new(x, 0, z)).map_err(pose)?)
            .map_err(pose)
            .map(|p| [p.x, p.z])
    };
    let b = Solid {
        ring: [p(-hx, -hz)?, p(hx, -hz)?, p(hx, hz)?, p(-hx, hz)?],
        y0: shifted(y0, origin.y)?,
        y1: shifted(y1, origin.y)?,
    };
    Ok((b, rot))
}

/// Whether `v` is within 1/1024 of level, the tolerance [`tilted`] allows a frame.
fn level(v: Vec3) -> bool {
    let square = |n: i64| i128::from(n) * i128::from(n);
    square(v.y) * square(1024) <= square(v.x) + square(v.z)
}

/// The tops of ordinary field-12 boxes that have a horizontal face (within 1/1024), returned as zero-height rings.
/// A collision envelope over a sloping box supplies no horizontal support. A top is its collision box's own ring at
/// its top ([`now`]), never a second ring worked out apart from it, so whether a box is stood on never depends on how
/// two calculations round.
pub fn tops(fields: &BTreeMap<u64, Value>, at: Vec3, turn: Quat) -> Result<Vec<Solid>, String> {
    let mut out = Vec::new();
    for r in fields.get(&F_SOLIDS).map(rows).unwrap_or_default() {
        let n = numbers(r)?;
        let [_, _, hx, hz, _, y0, y1] = n;
        let (b, rot) = collision(n, at, turn)?;
        let axes = [
            rot.rotate(Vec3::new(hx, 0, 0)).map_err(pose)?,
            rot.rotate(Vec3::new(0, (y1 - y0) / 2, 0)).map_err(pose)?,
            rot.rotate(Vec3::new(0, 0, hz)).map_err(pose)?,
        ];
        let face = (0..3).any(|k| {
            let (u, v) = (axes[(k + 1) % 3], axes[(k + 2) % 3]);
            let cross = i128::from(u.x) * i128::from(v.z) - i128::from(u.z) * i128::from(v.x);
            level(u) && level(v) && cross != 0 && axes[k].y != 0
        });
        if face {
            out.push(Solid {
                ring: b.ring,
                y0: b.y1,
                y1: b.y1,
            });
        }
    }
    Ok(out)
}

/// Ordinary field-12 boxes in the reader's frame. Off-level composed row rotations project all eight corners;
/// exact level boxes retain their planar arithmetic and vertical band.
pub fn now(fields: &BTreeMap<u64, Value>, at: Vec3, turn: Quat) -> Result<Vec<Solid>, String> {
    fields
        .get(&F_SOLIDS)
        .map(rows)
        .unwrap_or_default()
        .iter()
        .map(|r| collision(numbers(r)?, at, turn).map(|(b, _)| b))
        .collect()
}

/// Turn every corner about its real origin, then enclose its shadow along the rotated metre X or Z basis with
/// the longer plan projection (X on equality). The vertical band always comes from corners.
pub fn project(centre: Vec3, axes: [Vec3; 3], at: Vec3, turn: Quat) -> Result<Solid, String> {
    let mut points = [Vec3::ZERO; 8];
    for (i, p) in points.iter_mut().enumerate() {
        let mut q = centre;
        for (k, axis) in axes.iter().enumerate() {
            q = if i & (1 << k) == 0 {
                q.minus(*axis)
            } else {
                q.plus(*axis)
            }
            .map_err(pose)?;
        }
        *p = at.plus(turn.rotate(q).map_err(pose)?).map_err(pose)?;
    }
    let ax = turn.rotate(Vec3::new(1_000_000, 0, 0)).map_err(pose)?;
    let az = turn.rotate(Vec3::new(0, 0, 1_000_000)).map_err(pose)?;
    let plan = |v: Vec3| i128::from(v.x).pow(2) + i128::from(v.z).pow(2);
    let d = if plan(ax) >= plan(az) { ax } else { az };
    let (dx, dz) = (i128::from(d.x), i128::from(d.z));
    let den = dx * dx + dz * dz;
    // Work relative to a corner, so large world positions cannot enlarge products in the projection.
    let origin = points[0];
    let mut lo = [i128::MAX; 2];
    let mut hi = [i128::MIN; 2];
    for p in points {
        let (x, z) = (
            i128::from(p.x) - i128::from(origin.x),
            i128::from(p.z) - i128::from(origin.z),
        );
        let q = [wide_sum(x, dx, z, dz)?, wide_sum(-x, dz, z, dx)?];
        for k in 0..2 {
            lo[k] = lo[k].min(q[k]);
            hi[k] = hi[k].max(q[k]);
        }
    }
    let rounded = |n: i128| -> Result<i64, String> {
        let magnitude = n
            .checked_abs()
            .and_then(|n| n.checked_add(den / 2))
            .ok_or("solid.out-of-range")?
            / den;
        let n = if n >= 0 { magnitude } else { -magnitude };
        i64::try_from(n).map_err(|_| "solid.out-of-range".into())
    };
    let contains = |ring: &[[i64; 2]; 4]| {
        points.iter().all(|p| {
            (0..4).all(|i| {
                let (a, b) = (ring[i], ring[(i + 1) % 4]);
                wide_sum(
                    i128::from(b[0]) - i128::from(a[0]),
                    i128::from(p.z) - i128::from(a[1]),
                    -(i128::from(b[1]) - i128::from(a[1])),
                    i128::from(p.x) - i128::from(a[0]),
                )
                .is_ok_and(|cross| cross >= 0)
            })
        })
    };
    // Rounding a rational vertex to the µm lattice can put an edge inside a corner. First keep exact results;
    // only if containment fails, round the supporting lines outward by one then two lattice units. This bounds
    // arithmetic error (not clearance), and every returned rectangle is checked against all eight real corners.
    for lattice in 0..=2 {
        let pad = lattice * (dx.abs() + dz.abs());
        let low = [lo[0].checked_sub(pad), lo[1].checked_sub(pad)];
        let high = [hi[0].checked_add(pad), hi[1].checked_add(pad)];
        let (a, b, c, d) = (
            low[0].ok_or("solid.out-of-range")?,
            low[1].ok_or("solid.out-of-range")?,
            high[0].ok_or("solid.out-of-range")?,
            high[1].ok_or("solid.out-of-range")?,
        );
        let mut ring = [[0; 2]; 4];
        for (p, (s, t)) in ring.iter_mut().zip([(a, b), (c, b), (c, d), (a, d)]) {
            *p = [
                shifted(origin.x, rounded(wide_sum(dx, s, -dz, t)?)?)?,
                shifted(origin.z, rounded(wide_sum(dz, s, dx, t)?)?)?,
            ];
        }
        if contains(&ring) {
            return Ok(Solid {
                ring,
                y0: points.iter().map(|p| p.y).min().unwrap(),
                y1: points.iter().map(|p| p.y).max().unwrap(),
            });
        }
    }
    Err("solid.out-of-range: projected corners cannot be enclosed on the micrometre lattice".into())
}
