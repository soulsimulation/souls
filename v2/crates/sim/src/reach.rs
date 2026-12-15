//! A move's reach to a thing, the measure the served world answers its Reach question with (`worldd`'s `Sight`):
//! the pure part, which reads only a thing's entry, a body's build and points already carried into one frame, so the
//! run gate's world (`tools/entry/v2`) measures reach with the same code (0.135 E19). Moved here unchanged from
//! `worldd`'s acts; `worldd` reads the tree and the town to carry the points, the run gate its open ground.

use replica::effects::Refusal;
use replica::ids::Id;
use replica::kinds::sizes::Build;
use replica::pose::{Pose, Support, Vec3};
use replica::rules::json::Value as Json;
use skills::form_runner::{Arg, Args, Step};

/// `[x, z]` µm across x and z from `a` to `b`.
pub fn flat(a: [i64; 2], b: [i64; 2]) -> i64 {
    let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
    i64::try_from((d(a[0], b[0]) + d(a[1], b[1])).isqrt()).unwrap_or(i64::MAX)
}

/// How far point `q` is from the closed quadrilateral `ring` (convex, its corners in order), across x and z: 0 inside.
pub fn to_ring(q: [i64; 2], ring: &[[i64; 2]; 4]) -> i64 {
    let edge = |a: [i64; 2], b: [i64; 2]| {
        let (d, w) = (
            [i128::from(b[0] - a[0]), i128::from(b[1] - a[1])],
            [i128::from(q[0] - a[0]), i128::from(q[1] - a[1])],
        );
        (d[0] * w[1] - d[1] * w[0], d, w)
    };
    let sides: Vec<i128> = (0..4).map(|i| edge(ring[i], ring[(i + 1) % 4]).0).collect();
    if sides.iter().all(|&c| c >= 0) || sides.iter().all(|&c| c <= 0) {
        return 0;
    }
    (0..4)
        .map(|i| {
            let (a, (_, d, w)) = (ring[i], edge(ring[i], ring[(i + 1) % 4]));
            let len = (d[0] * d[0] + d[1] * d[1]).max(1);
            let t = (d[0] * w[0] + d[1] * w[1]).clamp(0, len);
            let near = |k: usize| a[k] + i64::try_from(d[k] * t / len).unwrap_or(0);
            flat(q, [near(0), near(1)])
        })
        .min()
        .unwrap_or(i64::MAX)
}

/// Whole millimetres `[x, y, z]` in µm.
pub fn um(v: Option<&Json>) -> Option<Vec3> {
    let n = |v: &Json| match v {
        Json::Int(n) => i64::try_from(*n).ok()?.checked_mul(1000),
        _ => None,
    };
    match v?.arr()? {
        [x, y, z] => Some(Vec3::new(n(x)?, n(y)?, n(z)?)),
        _ => None,
    }
}

/// How far below its feet a body reaches, µm: today's contact check (`contact-actuator.ts`, a hand reaches a thing
/// within 1.2 m of the feet's height).
pub const BELOW_FEET: i64 = 1_200_000;

/// How far a span of heights `[lo, hi]` (µm) lies outside what a body with feet at `feet` and standing reach `reach`
/// gets a hand to: from [`BELOW_FEET`] under its feet to its standing reach above them (`crate::slots::standing_reach`,
/// today's overhead reach); 0 within.
pub fn off_height(feet: i64, reach: i64, lo: i64, hi: i64) -> i64 {
    (feet - BELOW_FEET - hi).max(lo - feet - reach).max(0)
}

/// `[x, z]` gap `h` and height gap `v` (µm) as one distance.
pub fn with_height(h: i64, v: i64) -> i64 {
    let (h, v) = (i128::from(h), i128::from(v));
    i64::try_from((h * h + v * v).isqrt()).unwrap_or(i64::MAX)
}

/// How far a body of build `build` with feet at `from` is from the thing whose entry is `entry`, µm: across x and z
/// from the body's edge (its class's radius from its feet: a hand reaches from the shoulder, not the feet; #6521 grows
/// no move's reach for it) to the nearer of the thing's point `point` its entry names and its nearest surface,
/// the box its entry's `geometry.bounds_mm` gives (centred on its place); and in height, how far the point or the box
/// lies outside the body's reach above and below its feet ([`off_height`]). `on` carries a point of the thing's frame
/// into the body's; `None` when the entry gives neither or `on` carries none.
pub fn to_thing(
    entry: &Json,
    build: Build,
    from: Vec3,
    point: &str,
    on: impl Fn(Vec3) -> Option<Vec3>,
) -> Option<i64> {
    let q = [from.x, from.z];
    let named = um(entry
        .get("points")
        .and_then(|ps| ps.get(point))
        .and_then(|p| p.get("at_mm")))
    .and_then(&on);
    let surface = crate::spots::footprint(entry).and_then(|(corners, height)| {
        let [a, b, c, d] = corners;
        let corners = [on(a)?, on(b)?, on(c)?, on(d)?];
        let ring = corners.map(|p| [p.x, p.z]);
        let lo = corners.iter().map(|p| p.y).min()?;
        let hi = corners.iter().map(|p| p.y).max()? + height.max(0);
        Some((to_ring(q, &ring), lo, hi))
    });
    to_named_or_surface(build, from, named, surface)
}

/// The nearer, from a body of build `build` with feet at `from`, of the point `named` (on the body's floor, µm) and a
/// surface `(gap, lo, hi)`: `gap` across x and z from the body's feet, over the heights `lo` to `hi`; each measured as
/// [`to_thing`] measures, from the body's edge and in height by [`off_height`]. A caller that knows a thing's surface
/// better than its entry's box does (a thing drawn over its own shape, #8187) measures to it so.
pub fn to_named_or_surface(
    build: Build,
    from: Vec3,
    named: Option<Vec3>,
    surface: Option<(i64, i64, i64)>,
) -> Option<i64> {
    let reach = crate::slots::standing_reach(build);
    let radius = build.size.radius_mm() * 1000;
    let gap = |h: i64, lo: i64, hi: i64| {
        with_height(
            h.saturating_sub(radius).max(0),
            off_height(from.y, reach, lo, hi),
        )
    };
    let named = named.map(|p| gap(flat([from.x, from.z], [p.x, p.z]), p.y, p.y));
    let surface = surface.map(|(h, lo, hi)| gap(h, lo, hi));
    match (named, surface) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

/// How far a body of build `build` in slot `slot` of the thing whose entry is `entry` (numbered from 1 in its entry's
/// order, as the places register them) is from the thing's point `point`, µm: from the body's edge at the seat to the
/// point across x and z, and in height how far the point lies outside the body's reach above and below its feet, at
/// the seat's stand point's height (the floor it took the seat from), both in the thing's own frame, so where the
/// thing is placed and how it is turned change nothing. A point the entry does not declare is the thing itself, which
/// the body is in: 0.
pub fn in_slot(entry: &Json, build: Build, slot: u64, point: &str) -> Option<i64> {
    let points = entry.get("points");
    let (_, slot_def) = entry
        .get("slots")?
        .obj()?
        .get(usize::try_from(slot).ok()?.checked_sub(1)?)?;
    let at = um(slot_def.get("at_mm"))?;
    let feet = slot_def
        .get("stand")
        .and_then(Json::str)
        .and_then(|s| um(points?.get(s)?.get("at_mm")))
        .map_or(at.y, |p| p.y);
    let Some(to) = um(points
        .and_then(|ps| ps.get(point))
        .and_then(|p| p.get("at_mm")))
    else {
        return Some(0);
    };
    let radius = build.size.radius_mm() * 1000;
    let h = flat([at.x, at.z], [to.x, to.z])
        .saturating_sub(radius)
        .max(0);
    let reach = crate::slots::standing_reach(build);
    Some(with_height(h, off_height(feet, reach, to.y, to.y)))
}

/// Where the body with pose `pose` is, on a floor (0.135 E21): a body on a surface at its pose, on that surface; a
/// seated, lying or riding body (`Support::Slot`, its controller pose the slot's frame at the slot's point,
/// `Controller::slot_in`) at its slot's point of the thing it is in, the slot its pose names (`slots.<slot>.at_mm`,
/// numbered from 1 in the entry's order, as the places register them) with its pose's position added, carried by `on`
/// from that thing's frame onto a floor, wherever the thing stands and however it is turned. `within` is the entry of
/// the thing a seated body is in; `None` when it or `on` gives no point. The served world and the run gate's world
/// both measure reach to and from a body by this (`worldd`'s `Sight`, `tools/entry/v2`).
pub fn body_at(
    pose: &Pose,
    within: Option<&Json>,
    on: impl Fn(Id, Vec3) -> Option<(Id, Vec3)>,
) -> Option<(Id, Vec3)> {
    match pose.support {
        Support::Surface { surface, .. } => Some((surface, pose.position)),
        Support::Slot => {
            let (_, slot_def) = within?
                .get("slots")?
                .obj()?
                .get(usize::try_from(pose.frame.slot?).ok()?.checked_sub(1)?)?;
            let at = um(slot_def.get("at_mm"))?.plus(pose.position).ok()?;
            on(pose.frame.node, at)
        }
        _ => Some((pose.frame.node, pose.position)),
    }
}

/// The point a move with no `at` and no `toward` reaches (C23, #3494): the body itself, always in reach (a wave, a
/// stretch, a bow where it stands). The binder's own (#5873: a move there is made where the body stands).
pub use skills::form_runner::AT_SELF;

/// The point a move whose `at` or `toward` is a thing argument reaches (C23): that thing's nearest surface, else its
/// place, measured as a move at the form's own thing is ([`to_thing`]).
pub const AT_ARG: &str = "souls:argument";

/// The member `key` of object `v`, to change.
pub fn obj_mut<'a>(v: &'a mut Json, key: &str) -> Option<&'a mut Json> {
    match v {
        Json::Obj(o) => o.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
        _ => None,
    }
}

fn refusal(name: &'static str, detail: impl Into<String>) -> Refusal {
    Refusal {
        name,
        detail: detail.into(),
    }
}

/// A move step's target resolved from the form's arguments (C23, #3494), in a copy of `entry` the binder then reads:
/// a move with no `at` and no `toward` is at [`AT_SELF`]; one whose `at`, or with no `at` whose `toward`, is a thing
/// argument is at [`AT_ARG`], that thing (returned). A point of this thing named by `at` stays as it is. An argument
/// not given as a thing is refused `arg-missing`. The two points are added to the copy's points, at its origin, so the
/// binder knows them; the world's reach measures them (`worldd`'s `Sight`, the run gate's world).
pub fn targets(entry: &Json, form: &str, args: &Args) -> Result<(Json, Option<Id>), Refusal> {
    let mut e = entry.clone();
    let mut thing = None;
    let steps = obj_mut(&mut e, "forms")
        .and_then(|fs| obj_mut(fs, form))
        .and_then(|f| obj_mut(f, "steps"));
    let Some(Json::Arr(steps)) = steps else {
        return Ok((e, None));
    };
    for s in steps.iter_mut() {
        let kind = s.get("step").and_then(Json::str);
        if !matches!(kind, Some("move" | "take" | "put")) || s.get("move").is_none() {
            continue;
        }
        let arg = |k: &str| s.get(k).and_then(|v| v.get("arg")).and_then(Json::str);
        let at = match (s.get("at"), arg("at"), arg("toward")) {
            (Some(Json::Str(_)), ..) => continue,
            (None, None, None) => AT_SELF,
            (_, Some(a), _) | (None, None, Some(a)) => {
                match args.get(a) {
                    Some(Arg::Name(_)) => continue,
                    Some(Arg::Node(id)) => {
                        if thing.is_some_and(|old| old != *id) {
                            return Err(refusal("arg-ambiguous", a));
                        }
                        thing = Some(*id);
                    }
                    Some(_) => return Err(refusal("step-malformed", a)),
                    None => return Err(refusal("arg-missing", a)),
                }
                AT_ARG
            }
            _ => continue,
        };
        if let Json::Obj(o) = s {
            o.retain(|(k, _)| k != "at");
            o.push(("at".into(), Json::s(at)));
        }
    }
    let origin = || Json::object([("at_mm", Json::Arr(vec![Json::Int(0); 3]))]);
    if let Json::Obj(o) = &mut e
        && !o.iter().any(|(k, _)| k == "points")
    {
        o.push(("points".into(), Json::Obj(Vec::new())));
    }
    if let Some(Json::Obj(ps)) = obj_mut(&mut e, "points") {
        ps.push((AT_SELF.into(), origin()));
        ps.push((AT_ARG.into(), origin()));
    }
    Ok((e, thing))
}

/// The approach the binding puts before a first move at [`AT_ARG`] (`form_runner::approach`, #3688) walks to that
/// thing argument, `thing` as [`targets`] returns it, not to the form's own thing (#6980): it is aimed at the argument's
/// place, read when the walk starts, and ends within the move's reach of it, as a `walk_to` a thing argument does
/// (F14). The move then judges its reach from there. A body the move already reaches from where it stands does not
/// walk (sim's `forms`, #5796); one with no way to the argument makes the move from where it stands, which judges its
/// own reach.
pub fn approach_argument(steps: &mut [Step], thing: Id) {
    for k in 1..steps.len() {
        let at_arg =
            matches!(&steps[k], Step::Move { at: Some(p), on: None, .. } if p.as_str() == AT_ARG);
        if let Step::WalkTo {
            point,
            at,
            on: on @ None,
            approach: true,
            ..
        } = &mut steps[k - 1]
            && at_arg
            && point.as_str() == AT_ARG
        {
            *at = Vec3::ZERO;
            *on = Some(thing);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #6980: a form whose first move is toward a thing argument is bound with its approach aimed at that thing, not at
    /// the form's own: `targets` returns the argument, and the walk the binder puts before the move is on it.
    #[test]
    fn i6980_the_approach_to_a_move_toward_an_argument_is_on_that_argument() {
        use skills::form_runner::bind_with;
        let entry = replica::rules::json::parse(
            r#"{ "format": "souls-entry/1", "kind": "test:post", "owner": "thing",
              "forms": { "push": { "who": "anyone", "takes": { "who": { "type": "thing" } },
                "steps": [{ "step": "move", "move": "press", "toward": { "arg": "who" } }] } } }"#,
        )
        .expect("JSON");
        let other = Id::new(replica::ids::Scope([7; 16]), 9).expect("an id");
        let args = Args::from([("who".to_owned(), Arg::Node(other))]);
        let (e, thing) = targets(&entry, "push", &args).expect("targets");
        assert_eq!(thing, Some(other));
        let mut steps = bind_with(&e, "push", &args).expect("binds");
        approach_argument(&mut steps, other);
        println!("#6980 bound: {steps:?}");
        assert!(
            matches!(
                &steps[..],
                [Step::WalkTo { on: Some(t), approach: true, .. }, Step::Move { at: Some(p), .. }]
                    if *t == other && p.as_str() == AT_ARG
            ),
            "an approach on the argument, then the move at it"
        );
    }
    use replica::pose::{Frame, Quat};

    /// 0.135 E21: a seated body is at its slot's point of the thing it is in, carried onto the floor, not at its slot
    /// frame's zero: a Soul on the end of a 3.6 m bench, the bench placed far off and turned a quarter, is 1.8 m from
    /// the bench's origin; a rider of a vehicle is at its seat, wherever the vehicle has gone. A body on a surface is
    /// where its pose says.
    #[test]
    fn e21_a_seated_body_is_at_its_seat() {
        let bench = replica::rules::json::parse(
            r#"{"kind":"t:bench","slots":{"middle":{"at_mm":[0,450,0]},"end":{"at_mm":[1800,450,0]}}}"#,
        )
        .expect("JSON");
        let id = |n: u64| Id::new(replica::ids::Scope([7; 16]), n).expect("an id");
        let (thing, floor) = (id(1), id(2));
        let seated = |slot: u64| Pose {
            frame: Frame {
                node: thing,
                slot: Some(slot),
            },
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        };
        // The bench (or the vehicle) at x 40 m, z -25 m, turned a quarter about y.
        let (origin, turn) = (
            Vec3::new(40_000_000, 0, -25_000_000),
            Quat::from_yaw_mdeg(90_000).expect("a turn"),
        );
        let carry = |n: Id, p: Vec3| {
            assert_eq!(n, thing, "carried from the thing it is in");
            Some((floor, origin.plus(turn.rotate(p).ok()?).ok()?))
        };
        let (on, end) = body_at(&seated(2), Some(&bench), carry).expect("the end slot");
        assert_eq!(on, floor);
        let from_origin = flat([end.x, end.z], [origin.x, origin.z]);
        assert!(
            (from_origin - 1_800_000).abs() <= 1_000,
            "the end slot is 1.8 m from the bench's origin: {from_origin} µm"
        );
        assert_eq!(end.y, 450_000, "at the slot's height");
        let (_, middle) = body_at(&seated(1), Some(&bench), carry).expect("the middle slot");
        assert!(flat([middle.x, middle.z], [origin.x, origin.z]) <= 1_000);
        // Its frame's zero, as before, would have put both at the floor's origin, 47 m off.
        assert!(flat([end.x, end.z], [0, 0]) > 40_000_000);
        // A slot the entry does not have, or no entry: no place.
        assert!(body_at(&seated(3), Some(&bench), carry).is_none());
        assert!(body_at(&seated(1), None, carry).is_none());
        // A body on its feet is where its pose says, on its surface.
        let standing = Pose {
            frame: Frame {
                node: floor,
                slot: None,
            },
            position: Vec3::new(1, 2, 3),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: floor,
                height: 0,
            },
        };
        assert_eq!(
            body_at(&standing, None, |_, _| None),
            Some((floor, Vec3::new(1, 2, 3)))
        );
    }

    /// 0.135 E20: a steer whose `at` names the thing's control point keeps it, so the seat's reach to that point
    /// decides ([`in_slot`]) and `toward` is only the heading; a move `toward` a thing argument with no `at` (a swing's
    /// push toward the swinger) still reaches that thing ([`AT_ARG`]).
    #[test]
    fn e20_a_steer_at_its_control_keeps_the_point_and_a_push_toward_reaches_the_thing() {
        let entry = replica::rules::json::parse(
            r#"{"kind":"t:x","points":{"tiller":{"at_mm":[0,900,-1500]}},"forms":{
              "push":{"steps":[{"step":"move","move":"press","toward":{"arg":"who"}}]},
              "steer":{"steps":[{"step":"move","move":"steer","at":"tiller","toward":{"arg":"who"}}]}}}"#,
        )
        .expect("JSON");
        let thing = Id::new(replica::ids::Scope([7; 16]), 9).expect("an id");
        let args = Args::from([("who".to_owned(), Arg::Node(thing))]);
        let at = |form: &str| {
            let (e, t) = targets(&entry, form, &args).expect("resolves");
            let at = e
                .get("forms")
                .and_then(|f| f.get(form))
                .and_then(|f| f.get("steps"))
                .and_then(Json::arr)
                .and_then(|s| s.first()?.get("at"))
                .and_then(Json::str)
                .map(str::to_owned);
            (at, t)
        };
        assert_eq!(at("push"), (Some(AT_ARG.to_owned()), Some(thing)));
        assert_eq!(at("steer"), (Some("tiller".to_owned()), None));
    }
}
