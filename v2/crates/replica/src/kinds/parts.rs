//! A thing's moving parts (#8300): a door's leaf, a gate's, as its entry declares them in `geometry.parts`, and the
//! points that move with them (a point's `part`). The world reads them; the page's looks table draws the same turn, and
//! the entry check holds the two to one another (`tools/entry/format.mjs`). Pure: an entry and the values of its
//! fields in, places out, in whole micrometres.
//!
//! - **A part turns about the vertical** (`axis: "y"`, the only axis today) through `pivot_mm`, by the millidegrees
//!   its `field`'s value names (`turn_mdeg`, by the value's words: `"true"`, `"false"`, an enum's value); a value it
//!   does not name is no turn. `edge_mm` is the part's far edge at rest: how far it reaches from the pivot, and which
//!   way.
//! - **A point on a part** is written where it is at rest, and is where the part has carried it now ([`posed`]): a
//!   door's handle is on the open leaf, so a hand that closes it goes to the leaf where it stands.
//! - **What a change sweeps** ([`sweeps`]): the plan of the space between the part's turn now and its turn after, a
//!   wedge about its pivot out to its edge. A body stands in it when its centre is within its own radius of that wedge
//!   ([`Sweep::holds`]); [`Sweep::clear_of`] is the nearest place across x and z that it does not.

use super::super::pose::{Quat, Vec3};
use crate::rules::json::Value;

/// One moving part of a thing, read from its entry's `geometry.parts`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    /// The state field whose value turns it.
    pub field: String,
    /// The point it turns about, µm in the thing's frame.
    pub pivot: Vec3,
    /// Its far edge at rest, µm in the thing's frame.
    pub edge: Vec3,
    /// Each value's words and its turn, millidegrees about +y.
    pub turns: Vec<(String, i64)>,
}

impl Part {
    /// Its turn when its field's value has the words `value`: 0 for a value it does not name.
    pub fn turn(&self, value: Option<&str>) -> i64 {
        value
            .and_then(|v| self.turns.iter().find(|(k, _)| k == v))
            .map_or(0, |(_, t)| *t)
    }

    /// Point `p` of the thing's frame (at rest) carried by a turn of `mdeg` about the pivot.
    pub fn carry(&self, p: Vec3, mdeg: i64) -> Option<Vec3> {
        if mdeg == 0 {
            return Some(p);
        }
        let q = Quat::from_yaw_mdeg(mdeg).ok()?;
        q.rotate(p.minus(self.pivot).ok()?)
            .ok()?
            .plus(self.pivot)
            .ok()
    }
}

fn mm3(v: Option<&Value>) -> Option<Vec3> {
    let n = |v: &Value| match v {
        Value::Int(n) => i64::try_from(*n).ok()?.checked_mul(1000),
        _ => None,
    };
    match v?.arr()? {
        [x, y, z] => Some(Vec3::new(n(x)?, n(y)?, n(z)?)),
        _ => None,
    }
}

/// The moving parts entry `entry` declares (`geometry.parts`), in its order; one that is not whole is left out (the
/// entry check refuses it by name).
pub fn parts(entry: &Value) -> Vec<Part> {
    let Some(ps) = entry
        .get("geometry")
        .and_then(|g| g.get("parts"))
        .and_then(Value::obj)
    else {
        return Vec::new();
    };
    ps.iter()
        .filter_map(|(name, p)| {
            if p.get("axis").and_then(Value::str).unwrap_or("y") != "y" {
                return None;
            }
            let turns = p
                .get("turn_mdeg")?
                .obj()?
                .iter()
                .map(|(k, v)| match v {
                    Value::Int(t) => i64::try_from(*t).ok().map(|t| (k.clone(), t)),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()?;
            Some(Part {
                name: name.clone(),
                field: p.get("field")?.str()?.to_owned(),
                pivot: mm3(p.get("pivot_mm"))?,
                edge: mm3(p.get("edge_mm"))?,
                turns,
            })
        })
        .collect()
}

/// The words of a state value as a part's `turn_mdeg` names it: a bool as `true` or `false`, an enum's value by its
/// own name (its namespace left off), a whole number in decimal.
pub fn words(v: &Value) -> Option<String> {
    match v {
        Value::Bool(b) => Some(b.to_string()),
        Value::Int(n) => Some(n.to_string()),
        Value::Str(s) => Some(s.rsplit(':').next().unwrap_or(s).to_owned()),
        _ => None,
    }
}

/// The words of field `field`'s value `v` as the tree holds it ([`words`]): a bool as 0 or 1, an enum's value as its
/// name, a whole number as itself.
pub fn held_words(entry: &Value, field: &str, v: &crate::encode::Value) -> Option<String> {
    use crate::encode::Value as E;
    let ty = entry
        .get("state")?
        .get(field)?
        .get("type")
        .and_then(Value::str);
    match (ty, v) {
        (Some("bool"), E::Uint(b)) => Some((*b != 0).to_string()),
        (_, E::Text(n)) => Some(
            n.as_str()
                .rsplit(':')
                .next()
                .unwrap_or(n.as_str())
                .to_owned(),
        ),
        (_, E::Uint(n)) => Some(n.to_string()),
        (_, E::Nint(n)) => Some((-1 - i128::from(*n)).to_string()),
        _ => None,
    }
}

/// The words of each field of a node whose fields (by number) are `fields`, as [`posed`] and [`sweeps`] ask them.
pub fn held<'a>(
    entry: &'a Value,
    fields: &'a std::collections::BTreeMap<u64, crate::encode::Value>,
) -> impl Fn(&str) -> Option<String> + 'a {
    move |field: &str| {
        let n = match entry.get("state")?.get(field)?.get("n")? {
            Value::Int(n) => u64::try_from(*n).ok()?,
            _ => return None,
        };
        held_words(entry, field, fields.get(&n)?)
    }
}

/// The words of field `field`'s default in `entry` ([`words`]).
pub fn default_words(entry: &Value, field: &str) -> Option<String> {
    words(entry.get("state")?.get(field)?.get("default")?)
}

/// `entry` with each point on a moving part where that part has carried it, the field values' words given by `now`
/// (none: the field's default); `None` when no point moves (no part, no point on one, or every part at rest).
pub fn posed(entry: &Value, now: &dyn Fn(&str) -> Option<String>) -> Option<Value> {
    let parts = parts(entry);
    if parts.is_empty() {
        return None;
    }
    let turn = |p: &Part| {
        p.turn(
            now(&p.field)
                .or_else(|| default_words(entry, &p.field))
                .as_deref(),
        )
    };
    // At rest, nothing to carry: the entry as it is, uncopied.
    if parts.iter().all(|p| turn(p) == 0) {
        return None;
    }
    let mut moved = false;
    let mut out = entry.clone();
    let Value::Obj(sections) = &mut out else {
        return None;
    };
    let Some((_, Value::Obj(points))) = sections.iter_mut().find(|(k, _)| k == "points") else {
        return None;
    };
    for (_, point) in points.iter_mut() {
        let Some(part) = point
            .get("part")
            .and_then(Value::str)
            .and_then(|n| parts.iter().find(|p| p.name == n))
        else {
            continue;
        };
        let mdeg = turn(part);
        let (Some(at), true) = (mm3(point.get("at_mm")), mdeg != 0) else {
            continue;
        };
        let Some(now) = part.carry(at, mdeg) else {
            continue;
        };
        let mm = |um: i64| Value::Int(i128::from((um + 500 * um.signum()) / 1000));
        if let Value::Obj(fields) = point {
            for (k, v) in fields.iter_mut() {
                if k == "at_mm" {
                    *v = Value::Arr(vec![mm(now.x), mm(now.y), mm(now.z)]);
                    moved = true;
                }
            }
        }
    }
    moved.then_some(out)
}

/// The plan (x and z, µm, the thing's frame) of the space a part sweeps as it turns from one turn to another: the
/// wedge about `pivot` out to `reach`, from the edge's way at `from` round to its way at `to`, the way the part turns
/// and as far (`turn_mdeg`): a half turn sweeps a half disc, three quarters three quarters of one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sweep {
    pub pivot: [i64; 2],
    /// The part's edge at the turn it starts from and at the turn it ends at, from the pivot.
    pub from: [i64; 2],
    pub to: [i64; 2],
    /// How far it turns from `from` to `to`, signed, millidegrees about +y.
    pub turn_mdeg: i64,
}

/// Each part of `entry` whose field a change moves: its words before (`now`, none: the default) and after (`after`,
/// none: unchanged). A part whose turn stays sweeps nothing.
pub fn sweeps(
    entry: &Value,
    now: &dyn Fn(&str) -> Option<String>,
    after: &dyn Fn(&str) -> Option<String>,
) -> Vec<(Part, Sweep)> {
    parts(entry)
        .into_iter()
        .filter_map(|p| {
            let before = now(&p.field).or_else(|| default_words(entry, &p.field));
            let then = after(&p.field)?;
            let (a, b) = (p.turn(before.as_deref()), p.turn(Some(&then)));
            if a == b {
                return None;
            }
            let way = |mdeg: i64| {
                let e = p.carry(p.edge, mdeg)?;
                Some([e.x - p.pivot.x, e.z - p.pivot.z])
            };
            let s = Sweep {
                pivot: [p.pivot.x, p.pivot.z],
                from: way(a)?,
                to: way(b)?,
                turn_mdeg: b.checked_sub(a)?,
            };
            Some((p, s))
        })
        .collect()
}

fn cross(a: [i128; 2], b: [i128; 2]) -> i128 {
    a[0] * b[1] - a[1] * b[0]
}

fn wide(p: [i64; 2]) -> [i128; 2] {
    [i128::from(p[0]), i128::from(p[1])]
}

/// How far `q` is from the segment from the origin to `e`, across x and z.
fn to_segment(q: [i128; 2], e: [i128; 2]) -> i128 {
    let len = (e[0] * e[0] + e[1] * e[1]).max(1);
    let t = (q[0] * e[0] + q[1] * e[1]).clamp(0, len);
    let near = [e[0] * t / len, e[1] * t / len];
    ((q[0] - near[0]).pow(2) + (q[1] - near[1]).pow(2)).isqrt()
}

impl Sweep {
    /// How far the part reaches from its pivot, µm.
    pub fn reach(&self) -> i128 {
        let f = wide(self.from);
        (f[0] * f[0] + f[1] * f[1]).isqrt()
    }

    /// Which way the part turns, as the sign of a cross product: 1 when it turns +x onto +z (a turn of -90000 about
    /// +y, as the page draws it).
    fn side(&self) -> i128 {
        -i128::from(self.turn_mdeg.signum())
    }

    /// Whether the way `d` from the pivot lies within the angle the part turns through, from `from` the way it turns:
    /// for a turn under a half turn the short way, at a half turn the half plane, past one all but the angle it does
    /// not reach, and a whole turn or more all round.
    fn within_angle(&self, d: [i128; 2]) -> bool {
        let t = self.turn_mdeg.unsigned_abs();
        if t == 0 {
            return false;
        }
        if t >= 360_000 {
            return true;
        }
        let (a, b, s) = (wide(self.from), wide(self.to), self.side());
        let (past_from, before_to) = (s * cross(a, d) >= 0, s * cross(d, b) >= 0);
        match t.cmp(&180_000) {
            std::cmp::Ordering::Less => past_from && before_to,
            std::cmp::Ordering::Equal => past_from,
            std::cmp::Ordering::Greater => past_from || before_to,
        }
    }

    /// Whether a point `d` (x and z, from the pivot) lies within the wedge.
    fn within_wedge(&self, d: [i128; 2]) -> bool {
        self.within_angle(d) && (d[0] * d[0] + d[1] * d[1]).isqrt() <= self.reach()
    }

    /// How far point `q` (x and z, µm, the thing's frame) is from the wedge: 0 within.
    pub fn apart(&self, q: [i64; 2]) -> i128 {
        let d = [
            i128::from(q[0]) - i128::from(self.pivot[0]),
            i128::from(q[1]) - i128::from(self.pivot[1]),
        ];
        if self.within_wedge(d) {
            return 0;
        }
        // Outside: the nearer of the two straight sides, and of the arc when the point is within the turn's angle.
        let (a, b) = (wide(self.from), wide(self.to));
        let mut near = to_segment(d, a).min(to_segment(d, b));
        if self.within_angle(d) {
            let r = (d[0] * d[0] + d[1] * d[1]).isqrt();
            near = near.min((r - self.reach()).abs());
        }
        near
    }

    /// Whether a body whose centre is at `q` (x and z, µm, the thing's frame) and whose radius is `radius` µm stands
    /// where the part sweeps.
    pub fn holds(&self, q: [i64; 2], radius: i64) -> bool {
        self.apart(q) < i128::from(radius)
    }

    /// The place nearest `q` across x and z whose distance from the wedge is at least `clear` µm: `q` itself when it
    /// is so already. Out across the nearer of the wedge's two straight sides or its arc.
    pub fn clear_of(&self, q: [i64; 2], clear: i64) -> [i64; 2] {
        if !self.holds(q, clear) {
            return q;
        }
        let c = i128::from(clear);
        let d = [
            i128::from(q[0]) - i128::from(self.pivot[0]),
            i128::from(q[1]) - i128::from(self.pivot[1]),
        ];
        let back = |p: [i128; 2]| {
            [
                i64::try_from(p[0] + i128::from(self.pivot[0])).unwrap_or(q[0]),
                i64::try_from(p[1] + i128::from(self.pivot[1])).unwrap_or(q[1]),
            ]
        };
        let mut best: Option<(i128, [i128; 2])> = None;
        let mut offer = |p: [i128; 2]| {
            // A place across a side of a wedge past a half turn may lie in its other part: only a clear one is offered.
            if self.holds(back(p), clear) {
                return;
            }
            let gap = (p[0] - d[0]).pow(2) + (p[1] - d[1]).pow(2);
            if best.is_none_or(|(g, _)| gap < g) {
                best = Some((gap, p));
            }
        };
        // Out along the way from the pivot, beyond the arc.
        let r = (d[0] * d[0] + d[1] * d[1]).isqrt();
        let out = self.reach() + c + 1;
        if r > 0 {
            offer([d[0] * out / r, d[1] * out / r]);
        }
        // Out across each straight side, to its outer side (away from the other side).
        let s = self.side();
        for (side, sign) in [(wide(self.from), -s), (wide(self.to), s)] {
            let len = (side[0] * side[0] + side[1] * side[1]).isqrt().max(1);
            // The normal to the side that points away from the wedge.
            let n = [-side[1] * sign, side[0] * sign];
            let along = (d[0] * side[0] + d[1] * side[1]) / len;
            let foot = [side[0] * along / len, side[1] * along / len];
            offer([
                foot[0] + n[0] * (c + 1) / len,
                foot[1] + n[1] * (c + 1) / len,
            ]);
        }
        best.map_or(q, |(_, p)| back(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::json::parse;

    fn door() -> Value {
        parse(
            r#"{"kind":"t:door","state":{"open":{"n":6,"type":"bool","default":false}},
            "points":{"handle":{"role":"grip","at_mm":[380,1040,70],"part":"leaf"},"post":{"role":"contact","at_mm":[560,1000,0]}},
            "geometry":{"bounds_mm":[1160,2330,205],"parts":{"leaf":{"field":"open","axis":"y","pivot_mm":[-500,0,0],
              "edge_mm":[490,0,0],"turn_mdeg":{"true":-90000,"false":0}}}}}"#,
        )
        .unwrap()
    }

    fn at(e: &Value, p: &str) -> Vec<i128> {
        e.get("points")
            .unwrap()
            .get(p)
            .unwrap()
            .get("at_mm")
            .unwrap()
            .arr()
            .unwrap()
            .iter()
            .map(|v| match v {
                Value::Int(n) => *n,
                _ => unreachable!(),
            })
            .collect()
    }

    #[test]
    fn a_turn_about_y_is_the_pages_turn() {
        // three.js turns +x by -90 degrees about +y onto +z: the leaf of a door its looks open by -90000 swings to +z.
        let q = Quat::from_yaw_mdeg(-90_000).unwrap();
        let v = q.rotate(Vec3::new(1_000_000, 0, 0)).unwrap();
        assert!(v.x.abs() < 10 && (v.z - 1_000_000).abs() < 10, "{v:?}");
    }

    #[test]
    fn a_point_on_the_open_leaf_is_carried_with_it_and_one_off_it_stays() {
        let e = door();
        assert!(
            posed(&e, &|_| Some("false".into())).is_none(),
            "shut: nothing moves"
        );
        assert!(posed(&e, &|_| None).is_none(), "the default is shut");
        let open = posed(&e, &|_| Some("true".into())).expect("open: the handle moves");
        // The handle 880 mm along the leaf from the hinge and 70 mm before it: now 880 mm before the hinge, 70 mm west.
        assert_eq!(at(&open, "handle"), vec![-570, 1040, 880]);
        assert_eq!(at(&open, "post"), vec![560, 1000, 0]);
    }

    #[test]
    fn opening_sweeps_the_quarter_before_the_door_and_a_body_in_it_is_held() {
        let e = door();
        let s = sweeps(&e, &|_| Some("false".into()), &|_| Some("true".into()));
        assert_eq!(s.len(), 1);
        let w = s[0].1;
        assert_eq!(w.reach(), 990_000);
        let r = 280_000;
        // The opener of #8300: 0.89 m along the wall from the hinge and 0.58 m before it.
        assert!(w.holds([-500_000 + 891_000, 580_000], r), "in the swing");
        // Behind the door, on its other side: never.
        assert!(!w.holds([380_000, -600_000], r), "the push side");
        // Before the door beyond the leaf's reach and a body's.
        assert!(
            !w.holds([-500_000 + 1_300_000, 400_000], r),
            "beyond its reach"
        );
        // A body against the hinge's wall side, west of the hinge.
        assert!(
            !w.holds([-500_000 - 400_000, 400_000], r),
            "west of the hinge"
        );
        assert!(
            w.holds([-500_000 - 200_000, 400_000], r),
            "its edge in the swing"
        );
        let shut = sweeps(&e, &|_| Some("true".into()), &|_| Some("false".into()));
        assert_eq!(
            shut[0].1.apart([-500_000 + 500_000, 500_000]),
            0,
            "closing sweeps it too"
        );
        assert!(sweeps(&e, &|_| Some("true".into()), &|_| Some("true".into())).is_empty());
        assert!(sweeps(&e, &|_| Some("true".into()), &|_| None).is_empty());
    }

    #[test]
    fn the_place_clear_of_the_swing_is_the_nearest_out_of_it() {
        let w = sweeps(&door(), &|_| None, &|_| Some("true".into()))[0].1;
        let r = 280_000;
        for q in [
            [-500_000 + 891_000, 580_000],
            [-500_000 + 200_000, 300_000],
            [-500_000 + 700_000, 100_000],
            [-500_000 + 100_000, 900_000],
        ] {
            let c = w.clear_of(q, r);
            assert!(!w.holds(c, r), "{q:?} -> {c:?}");
            let moved =
                ((i128::from(c[0] - q[0])).pow(2) + (i128::from(c[1] - q[1])).pow(2)).isqrt();
            assert!(moved < 1_400_000, "{q:?} -> {c:?}: {moved}");
        }
        let out = [-500_000 + 1_400_000, 300_000];
        assert_eq!(w.clear_of(out, r), out, "already clear");
    }

    /// The wedge a turn sweeps is taken the way the part turns and as far: a half turn its half disc (none held
    /// before), three quarters all but the quarter it never reaches (not the short quarter between its two ends), a
    /// whole turn all round; and each place clear of it is clear.
    #[test]
    fn a_half_turn_or_more_sweeps_as_far_as_it_turns() {
        let leaf = |turn: i64| Sweep {
            pivot: [0, 0],
            from: [1_000_000, 0],
            to: {
                let v = Quat::from_yaw_mdeg(turn)
                    .unwrap()
                    .rotate(Vec3::new(1_000_000, 0, 0))
                    .unwrap();
                [v.x, v.z]
            },
            turn_mdeg: turn,
        };
        let r = 100_000;
        let (q_pp, q_mp, q_mm, q_pm) = (
            [500_000, 500_000],
            [-500_000, 500_000],
            [-500_000, -500_000],
            [500_000, -500_000],
        );
        let quarter = leaf(-90_000);
        assert!(quarter.holds(q_pp, r) && !quarter.holds(q_mp, r) && !quarter.holds(q_pm, r));
        let half = leaf(-180_000);
        assert!(
            half.holds(q_pp, r) && half.holds(q_mp, r),
            "the half it sweeps"
        );
        assert!(
            !half.holds(q_mm, r) && !half.holds(q_pm, r),
            "not the other half"
        );
        let back = leaf(180_000);
        assert!(
            back.holds(q_pm, r) && back.holds(q_mm, r),
            "the other way round"
        );
        assert!(!back.holds(q_pp, r), "not the half it does not sweep");
        let three = leaf(-270_000);
        assert!(three.holds(q_pp, r) && three.holds(q_mp, r) && three.holds(q_mm, r));
        assert!(!three.holds(q_pm, r), "the quarter it never reaches");
        let whole = leaf(-360_000);
        assert!([q_pp, q_mp, q_mm, q_pm].iter().all(|q| whole.holds(*q, r)));
        for w in [half, back, three, whole] {
            for q in [q_pp, q_mp, q_mm, q_pm] {
                let c = w.clear_of(q, r);
                assert!(!w.holds(c, r), "{:?}: {q:?} -> {c:?}", w.turn_mdeg);
            }
        }
    }
}
