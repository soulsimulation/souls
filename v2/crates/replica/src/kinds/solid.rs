//! A thing's blocking boxes at its actual composed pose. Every geometric reader makes the same choice here.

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

/// The same held-box choice used for floors and stair ways: they are usable only while this is false.
pub fn uses_held(fields: &BTreeMap<u64, Value>, turn: Quat) -> Result<bool, PoseRefusal> {
    Ok(fields.contains_key(&F_HELD_BOX) && tilted(turn)?)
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

fn held(v: &Value) -> Result<[Vec3; 4], String> {
    let a = rows(v);
    if a.len() != 12 {
        return Err(
            "held-box.invalid: expected a centre and three half-axis vectors (12 whole mm)".into(),
        );
    }
    let n: Vec<i64> = a
        .iter()
        .map(um)
        .collect::<Result<_, _>>()
        .map_err(|e| format!("held-box.invalid: {e}"))?;
    Ok(std::array::from_fn(|k| {
        Vec3::new(n[3 * k], n[3 * k + 1], n[3 * k + 2])
    }))
}

/// Check stored geometry even when a level reader retains its legacy shape.
pub fn validate(fields: &BTreeMap<u64, Value>) -> Result<(), String> {
    fields.get(&F_HELD_BOX).map(held).transpose().map(|_| ())
}

/// Actual horizontal top faces of the selected boxes, not the top of their collision envelopes.
/// Faces are returned as zero-height rings; a sloping box with no horizontal face supplies no support.
pub fn tops(fields: &BTreeMap<u64, Value>, at: Vec3, turn: Quat) -> Result<Vec<Solid>, String> {
    let stored = fields.get(&F_HELD_BOX).map(held).transpose()?;
    let mut boxes = Vec::new();
    if uses_held(fields, turn).map_err(pose)? {
        if let Some([centre, u, v, w]) = stored {
            boxes.push((centre, [u, v, w], turn));
        }
    } else {
        for r in fields.get(&F_SOLIDS).map(rows).unwrap_or_default() {
            let n: Vec<i64> = rows(r).iter().take(7).map(um).collect::<Result<_, _>>()?;
            let [cx, cz, hx, hz, yaw, y0, y1, ..] = n[..] else {
                return Err("a solid is [cx, cz, hx, hz, yaw, y0, y1, …]".into());
            };
            let local = Quat::from_yaw_mdeg(yaw / 1000).map_err(pose)?;
            let centre = turn
                .rotate(Vec3::new(cx, (y0 + y1) / 2, cz))
                .map_err(pose)?;
            // Centre has already been turned; axes compose the row's own yaw with the actual turn.
            let rot = turn.then(local).map_err(pose)?;
            let axes = [
                Vec3::new(hx, 0, 0),
                Vec3::new(0, (y1 - y0) / 2, 0),
                Vec3::new(0, 0, hz),
            ];
            let axes = [
                rot.rotate(axes[0]).map_err(pose)?,
                rot.rotate(axes[1]).map_err(pose)?,
                rot.rotate(axes[2]).map_err(pose)?,
            ];
            boxes.push((centre, axes, Quat::IDENTITY));
        }
    }
    let mut out = Vec::new();
    for (centre, axes, rot) in boxes {
        let centre = at.plus(rot.rotate(centre).map_err(pose)?).map_err(pose)?;
        let axes = [
            rot.rotate(axes[0]).map_err(pose)?,
            rot.rotate(axes[1]).map_err(pose)?,
            rot.rotate(axes[2]).map_err(pose)?,
        ];
        for k in 0..3 {
            let (u, v) = (axes[(k + 1) % 3], axes[(k + 2) % 3]);
            let cross = i128::from(u.x) * i128::from(v.z) - i128::from(u.z) * i128::from(v.x);
            if u.y != 0 || v.y != 0 || cross == 0 || axes[k].y == 0 {
                continue;
            }
            let top = if axes[k].y > 0 {
                centre.plus(axes[k])
            } else {
                centre.minus(axes[k])
            }
            .map_err(pose)?;
            let mut ring = [[0; 2]; 4];
            for (p, (su, sv)) in ring.iter_mut().zip([(-1, -1), (1, -1), (1, 1), (-1, 1)]) {
                let p0 = if su > 0 { top.plus(u) } else { top.minus(u) }.map_err(pose)?;
                let p0 = if sv > 0 { p0.plus(v) } else { p0.minus(v) }.map_err(pose)?;
                *p = [p0.x, p0.z];
            }
            if cross < 0 {
                ring.reverse();
            }
            out.push(Solid {
                ring,
                y0: top.y,
                y1: top.y,
            });
            break;
        }
    }
    Ok(out)
}

/// The selected boxes in the reader's frame. A level thing keeps field 12's arithmetic and bytes; otherwise a
/// stored held box wins, even without field 12, or each standing box is turned through all eight corners.
/// Malformed held data is rejected even at a level pose, before an edit can store an unreadable future obstacle.
pub fn now(fields: &BTreeMap<u64, Value>, at: Vec3, turn: Quat) -> Result<Vec<Solid>, String> {
    in_frame(fields, at, turn, turn)
}

/// Select at the actual world turn, then project into the reader frame. A tilted ancestor must still select
/// the held box when a reader asks for geometry in that ancestor's own frame.
pub fn in_frame(
    fields: &BTreeMap<u64, Value>,
    at: Vec3,
    turn: Quat,
    world_turn: Quat,
) -> Result<Vec<Solid>, String> {
    let held = fields.get(&F_HELD_BOX).map(held).transpose()?;
    let tipped = tilted(turn).map_err(pose)?;
    if uses_held(fields, world_turn).map_err(pose)?
        && let Some([centre, u, v, w]) = held
    {
        return Ok(vec![project(centre, [u, v, w], at, turn)?]);
    }
    let mut out = Vec::new();
    for r in fields.get(&F_SOLIDS).map(rows).unwrap_or_default() {
        let n: Vec<i64> = rows(r).iter().take(7).map(um).collect::<Result<_, _>>()?;
        let [cx, cz, hx, hz, yaw, y0, y1, ..] = n[..] else {
            return Err("a solid is [cx, cz, hx, hz, yaw, y0, y1, …]".into());
        };
        let local = Quat::from_yaw_mdeg(yaw / 1000).map_err(pose)?;
        let origin = at
            .plus(turn.rotate(Vec3::new(cx, 0, cz)).map_err(pose)?)
            .map_err(pose)?;
        let rot = turn.then(local).map_err(pose)?;
        if !tipped {
            let p = |x, z| {
                origin
                    .plus(rot.rotate(Vec3::new(x, 0, z)).map_err(pose)?)
                    .map_err(pose)
                    .map(|p| [p.x, p.z])
            };
            out.push(Solid {
                ring: [p(-hx, -hz)?, p(hx, -hz)?, p(hx, hz)?, p(-hx, hz)?],
                y0: shifted(y0, origin.y)?,
                y1: shifted(y1, origin.y)?,
            });
        } else {
            // Integer-mm heights have an exact µm midpoint, including an odd-mm span.
            let centre = Vec3::new(0, (y0 + y1) / 2, 0);
            let x = Vec3::new(hx, 0, 0);
            let y = Vec3::new(0, (y1 - y0) / 2, 0);
            let z = Vec3::new(0, 0, hz);
            let axes = if hx >= hz { [x, y, z] } else { [z, y, x] };
            out.push(project(centre, axes, origin, rot)?);
        }
    }
    Ok(out)
}

/// Turn every corner about its real origin, then enclose its shadow along the first half-axis. If that axis is
/// vertical, use the other axis with the longest plan projection. The vertical band always comes from corners.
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
    let mut directions = [Vec3::ZERO; 3];
    for (d, axis) in directions.iter_mut().zip(axes) {
        *d = turn.rotate(axis).map_err(pose)?;
    }
    let plan = |v: Vec3| i128::from(v.x).pow(2) + i128::from(v.z).pow(2);
    let mut d = directions[0];
    if plan(d) == 0 {
        d = *directions.iter().max_by_key(|d| plan(**d)).unwrap();
    }
    if plan(d) == 0 {
        d = Vec3::new(1, 0, 0);
    }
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
