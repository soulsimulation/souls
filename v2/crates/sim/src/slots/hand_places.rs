//! Hand places (#8375): a place of a thing's slot where a hand puts a thing or takes one (a sawhorse's top, a shelf, a
//! hook) is reachable only when some point a body works from at the thing brings it within an arm of the body's
//! shoulder, in 3-D: across the floor and in height. Otherwise a put there or a take from there is refused
//! `place-out-of-reach`, naming the place and the distance, before any walk.
//!
//! - **Where a body works from** ([`work_points`]): the entry's stand points (`role: stand`, and each slot's `stand`)
//!   and its seats (a slot that admits a body: a diner takes bread from the table at its seat). A thing whose entry
//!   names none is walked to the place itself, and is not judged here (unknown is not no).
//! - **The shoulder** stands over the body's feet at the point, from [`SHOULDER_LOW`] (crouched, to a low shelf or a
//!   box on the floor) to [`SHOULDER_HIGH`] (standing) above them; a hand reaches [`ARM`] from it. A place above the
//!   body's standing reach ([`super::standing_reach`]) is out of reach from that point however near it is across.
//!   All three are the standard 1.75 m body's, scaled by its build's height, as its standing reach is.
//! - **Seats and beds are not judged here**: SEATDEF's rule stays (a seat is refused only above the body's standing
//!   reach, [`super::check_place_reach`]), and a place reached by a line of holds keeps its lowest hold's rule.
//!
//! No kind is named here; where a body stands and what a slot holds, its entry says.

use replica::effects::Refusal;
use replica::ids::Id;
use replica::kinds::sizes::Build;
use replica::pose::Vec3;
use replica::rules::json::Value as Json;
use replica::tree::Tree;
use replica::world_model::show;
use skills::form_runner::{Effect, Of};

use crate::reach::{flat, um, with_height};

type R<T> = Result<T, Refusal>;

/// How far a hand reaches from the shoulder, µm, for the standard body: an arm (a move's longest reach,
/// `replica::moves::REACH_MOST`, 0.7 m) and the lean of a body bending to a table, 0.25 m.
pub const ARM: i64 = 950_000;

/// How high above its feet a standing standard body's shoulder is, µm.
pub const SHOULDER_HIGH: i64 = 1_450_000;

/// How low above its feet a crouching standard body's shoulder comes, µm: to a box on the floor or a low shelf.
pub const SHOULDER_LOW: i64 = 700_000;

/// `v` µm for the standard 1.75 m body, scaled by `build`'s height; a hovering body's is the standard one, as its
/// standing reach is ([`super::standing_reach`]).
fn scaled(build: Build, v: i64) -> i64 {
    if build.hover_mm > 0 {
        return v;
    }
    let h = i128::from(build.height_mm.max(0));
    i64::try_from(i128::from(v) * h / i128::from(super::STANDARD_BUILD.height_mm))
        .unwrap_or(i64::MAX)
}

/// The points a body works from at a thing whose entry is `entry`, µm in the thing's frame, each with its name: its
/// stand points (`points.<name>` with `role: stand`, and each slot's `stand`), then its seats' points (slots that
/// admit a body), in the entry's order.
pub fn work_points(entry: &Json) -> Vec<(String, Vec3)> {
    let points = entry.get("points").and_then(Json::obj).unwrap_or(&[]);
    let slots = entry.get("slots").and_then(Json::obj).unwrap_or(&[]);
    let mut out: Vec<(String, Vec3)> = Vec::new();
    let mut add = |name: &str, at: Option<Vec3>| {
        if let Some(at) = at
            && !out.iter().any(|(n, _)| n == name)
        {
            out.push((name.to_owned(), at));
        }
    };
    for (name, p) in points {
        if p.get("role").and_then(Json::str) == Some("stand") {
            add(name, um(p.get("at_mm")));
        }
    }
    for (_, s) in slots {
        if let Some(stand) = s.get("stand").and_then(Json::str) {
            let at = points
                .iter()
                .find(|(n, _)| n == stand)
                .and_then(|(_, p)| um(p.get("at_mm")));
            add(stand, at);
        }
    }
    for (name, s) in slots {
        if s.get("admits").and_then(Json::str) == Some("body") {
            add(name, um(s.get("at_mm")));
        }
    }
    out
}

/// How far place `place` is from the shoulder of a body of build `build` whose feet are at `at` (both µm in one
/// frame): across the floor, and in height how far the place lies outside the shoulder's span, from crouched to
/// standing ([`SHOULDER_LOW`], [`SHOULDER_HIGH`]). A place above the body's standing reach is farther than an arm
/// by as much as it is above that reach.
pub fn from_shoulder(at: Vec3, place: Vec3, build: Build) -> i64 {
    let (lo, hi) = (
        at.y + scaled(build, SHOULDER_LOW),
        at.y + scaled(build, SHOULDER_HIGH),
    );
    let d = with_height(
        flat([at.x, at.z], [place.x, place.z]),
        (place.y - hi).max(lo - place.y).max(0),
    );
    let over = place.y - at.y - super::standing_reach(build);
    if over > 0 {
        d.max(scaled(build, ARM).saturating_add(over))
    } else {
        d
    }
}

/// Whether a hand of a body of build `build` reaches place `place` (µm in the thing's frame) of slot `slot` of
/// `thing`, whose entry is `entry`, from some point the body works from there ([`work_points`]): else
/// `place-out-of-reach`, naming the place, the nearest such point and how far the place is from the shoulder there.
/// A thing whose entry names no such point is not judged.
pub fn check_hand_place(thing: Id, slot: &str, place: Vec3, entry: &Json, build: Build) -> R<()> {
    let arm = scaled(build, ARM);
    let Some((name, d)) = work_points(entry)
        .into_iter()
        .map(|(n, at)| (n, from_shoulder(at, place, build)))
        .min_by_key(|(_, d)| *d)
    else {
        return Ok(());
    };
    if d <= arm {
        return Ok(());
    }
    Err(Refusal {
        name: "place-out-of-reach",
        detail: format!(
            "{}: slot {slot}'s place at [{}, {}, {}] mm is {d} µm from the shoulder at its nearest stand point {name}; \
             a hand reaches {arm} µm",
            show(thing),
            place.x / 1000,
            place.y / 1000,
            place.z / 1000,
        ),
    })
}

/// The name of slot `n` (numbered from 1 in the entry's order) of `entry`.
fn slot_name(entry: &Json, n: u64) -> Option<&str> {
    let (name, _) = entry
        .get("slots")?
        .obj()?
        .get(usize::try_from(n.checked_sub(1)?).ok()?)?;
    Some(name.as_str())
}

/// The place of slot `n` of `node` (whose entry is `entry`) that offset `offset` from the slot's point (µm, as
/// `crate::ground::scene::slot_spots` gives them) is, µm in the thing's frame: one of the slot's `places_mm`, else
/// its point.
fn place_at(tree: &Tree, node: Id, entry: &Json, n: u64, offset: Option<Vec3>) -> Option<Vec3> {
    use crate::ground::scene::{F_SLOTS, same_spot, slot_spots};
    let places = replica::kinds::defined::slot_places(entry, n)?;
    let k = match offset {
        Some(o) => {
            let v = tree
                .node(tree.handle(node)?)?
                .fields()
                .get(&F_SLOTS)?
                .clone();
            let (spots, _) = slot_spots(&v, n)?;
            spots.iter().position(|s| same_spot(*s, o))?
        }
        None => 0,
    };
    let [x, y, z] = *places.get(k)?;
    Some(Vec3::new(x * 1000, y * 1000, z * 1000))
}

/// The hand places a form's bound `effects` at `node` (whose entry is `entry`) put a thing at or take one from, as
/// `tree` is now, each with its slot's name: a put into a slot of `node`, at the place it would take now (its first
/// free one, `crate::ground::scene::slot_spot`); a take of a thing in a slot of `node`, at the place it is at. A place
/// the world cannot read is left out (unknown is not no).
pub fn hand_places(tree: &Tree, node: Id, entry: &Json, effects: &[Effect]) -> Vec<(String, Vec3)> {
    use crate::ground::scene::{F_SLOTS, slot_holders, slot_spot};
    let mut out = Vec::new();
    for e in effects {
        let (n, place) = match e {
            Effect::Put { slot, on: None, .. } => {
                let Some(h) = tree.handle(node) else { continue };
                let taken = slot_holders(tree, h, *slot);
                let offset = tree
                    .node(h)
                    .and_then(|x| x.fields().get(&F_SLOTS).cloned())
                    .and_then(|v| slot_spot(&v, *slot, &taken))
                    .map(|(o, _)| o);
                (*slot, place_at(tree, node, entry, *slot, offset))
            }
            Effect::Take { what: Of::Node(t) } => {
                let Some(n) = tree.handle(*t).and_then(|h| tree.node(h)) else {
                    continue;
                };
                let (Some(slot), true) = (n.slot(), n.parent() == Some(node)) else {
                    continue;
                };
                (
                    slot,
                    place_at(tree, node, entry, slot, n.place().map(|p| p.position)),
                )
            }
            _ => continue,
        };
        if let (Some(name), Some(place)) = (slot_name(entry, n), place) {
            out.push((name.to_owned(), place));
        }
    }
    out
}

/// Whether every hand place a form's bound `effects` use at `node` ([`hand_places`]) is reached by a body of build
/// `build` ([`check_hand_place`]): the first that is not is refused.
pub fn check_hand_places(
    tree: &Tree,
    node: Id,
    entry: &Json,
    effects: &[Effect],
    build: Build,
) -> R<()> {
    for (slot, place) in hand_places(tree, node, entry, effects) {
        check_hand_place(node, &slot, place, entry, build)?;
    }
    Ok(())
}

/// The thing's stand points a body walks to (`points.<name>` with `role: stand`, and each slot's `stand`), as
/// [`work_points`] lists them, without its seats.
fn stand_points(entry: &Json) -> Vec<(String, Vec3)> {
    let body_places: Vec<&str> = entry
        .get("slots")
        .and_then(Json::obj)
        .unwrap_or(&[])
        .iter()
        .filter(|(_, s)| s.get("admits").and_then(Json::str) == Some("body"))
        .map(|(n, _)| n.as_str())
        .collect();
    work_points(entry)
        .into_iter()
        .filter(|(n, _)| !body_places.contains(&n.as_str()))
        .collect()
}

/// The stand point of `entry` from which a body of build `build` reaches place `place` (µm in the thing's frame):
/// of those within an arm of the shoulder ([`from_shoulder`]), the nearest the place, ties by name. `None` when none.
pub fn reaching_stand(entry: &Json, place: Vec3, build: Build) -> Option<(String, Vec3)> {
    let arm = scaled(build, ARM);
    stand_points(entry)
        .into_iter()
        .map(|(n, at)| (from_shoulder(at, place, build), n, at))
        .filter(|(d, _, _)| *d <= arm)
        .min_by(|a, b| (a.0, &a.1).cmp(&(b.0, &b.1)))
        .map(|(_, n, at)| (n, at))
}

/// #8375: the form's walk goes to the stand point its hand place is reached from, so the check and the move use one
/// point. The form's last walk to one of the thing's own stand points (by name, or a slot's name for its stand) is
/// aimed, when that point does not reach the place its `effects` put at or take from now ([`hand_places`]), at the
/// stand point that does ([`reaching_stand`]), facing as that point says. With none, `place-out-of-reach`. A form with
/// no such walk (a diner's take from its seat) is left as it is: [`check_hand_places`] judges it.
pub fn aim_walk(
    tree: &Tree,
    node: Id,
    entry: &Json,
    effects: &[Effect],
    build: Build,
    steps: &mut [skills::form_runner::Step],
) -> R<()> {
    use skills::form_runner::Step;
    let Some((slot, place)) = hand_places(tree, node, entry, effects).into_iter().next() else {
        return Ok(());
    };
    let Some(k) = steps.iter().rposition(|s| {
        matches!(
            s,
            Step::WalkTo {
                on: None,
                approach: false,
                ..
            }
        )
    }) else {
        return Ok(());
    };
    let Step::WalkTo { point, .. } = &steps[k] else {
        return Ok(());
    };
    let named = point.as_str();
    // A slot's name walks to its stand point.
    let stand = entry
        .get("slots")
        .and_then(|s| s.get(named))
        .and_then(|s| s.get("stand"))
        .and_then(Json::str)
        .unwrap_or(named);
    let stands = stand_points(entry);
    let Some((_, walked)) = stands.iter().find(|(n, _)| n == stand) else {
        return Ok(());
    };
    if from_shoulder(*walked, place, build) <= scaled(build, ARM) {
        return Ok(());
    }
    let Some((to, at)) = reaching_stand(entry, place, build) else {
        return check_hand_place(node, &slot, place, entry, build);
    };
    let face = entry
        .get("points")
        .and_then(|p| p.get(&to))
        .and_then(|p| p.get("yaw_mdeg"))
        .and_then(|y| match y {
            Json::Int(m) => i64::try_from(*m).ok(),
            _ => None,
        })
        .and_then(|m| replica::pose::Quat::from_yaw_mdeg(m).ok())
        .and_then(|q| q.rotate(Vec3::new(0, 0, 1_000_000)).ok());
    let Some(name) = replica::encode::Name::new(&to) else {
        return Ok(());
    };
    steps[k] = Step::WalkTo {
        point: name,
        at,
        on: None,
        approach: false,
        face,
    };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use replica::rules::json::parse;

    const SAWHORSE: &str = include_str!("../../../../../content/kinds/furniture/sawhorse.json");

    fn thing() -> Id {
        Id::new(replica::ids::Scope([7; 16]), 1).unwrap()
    }

    fn places(entry: &Json, slot: &str) -> Vec<Vec3> {
        let n = (1u64..)
            .zip(entry.get("slots").and_then(Json::obj).unwrap())
            .find(|(_, (k, _))| k == slot)
            .map(|(n, _)| n)
            .unwrap();
        replica::kinds::defined::slot_places(entry, n)
            .unwrap()
            .into_iter()
            .map(|[x, y, z]| Vec3::new(x * 1000, y * 1000, z * 1000))
            .collect()
    }

    /// #8375: every place of the sawhorse's top is reached from one of its stand points: its outer places, 0.625 m to
    /// either side of the middle, from the stand points beside them.
    #[test]
    fn i8375_every_place_of_the_sawhorse_is_reached() {
        let entry = parse(SAWHORSE).unwrap();
        let build = super::super::STANDARD_BUILD;
        for p in places(&entry, "top") {
            assert_eq!(
                check_hand_place(thing(), "top", p, &entry, build),
                Ok(()),
                "{p:?}"
            );
        }
    }

    /// #8375: with only its middle stand point (the entry before), the sawhorse's outer places are refused
    /// `place-out-of-reach`, naming the place and the distance; its middle place is reached.
    #[test]
    fn i8375_an_outer_place_with_no_stand_point_beside_it_is_refused() {
        let entry = parse(
            r#"{"points": {"side": {"role": "stand", "at_mm": [0, 0, 750], "yaw_mdeg": 180000}},
                "slots": {"top": {"admits": "thing", "most": 3, "at_mm": [0, 871, 0],
                  "places_mm": [[-625, 871, 0], [0, 871, 0], [625, 871, 0]], "stand": "side"}}}"#,
        )
        .unwrap();
        let build = super::super::STANDARD_BUILD;
        let [left, middle, right] = places(&entry, "top")[..] else {
            panic!("three places")
        };
        assert_eq!(
            check_hand_place(thing(), "top", middle, &entry, build),
            Ok(())
        );
        for p in [left, right] {
            let e = check_hand_place(thing(), "top", p, &entry, build).unwrap_err();
            assert_eq!(e.name, "place-out-of-reach");
            assert!(
                e.detail.contains(&format!("[{}, 871, 0] mm", p.x / 1000)),
                "{}",
                e.detail
            );
            assert!(
                e.detail.contains("976"),
                "the distance, from the shoulder: {}",
                e.detail
            );
            assert!(e.detail.contains("stand point side"), "{}", e.detail);
        }
    }

    /// #8375: a box on the floor beside the stand point is reached crouching, a shelf above the body's standing reach
    /// is not, however near across; a seat (a body's place) at the sawhorse's height is still taken by SEATDEF's rule
    /// alone, as is one at the body's standing reach.
    #[test]
    fn i8375_low_high_and_seats() {
        let entry = parse(
            r#"{"points": {"front": {"role": "stand", "at_mm": [0, 0, 500]}},
                "slots": {"box": {"admits": "thing", "at_mm": [0, 50, 200]},
                          "shelf": {"admits": "thing", "at_mm": [0, 2200, 300]}}}"#,
        )
        .unwrap();
        let build = super::super::STANDARD_BUILD;
        assert_eq!(
            check_hand_place(thing(), "box", places(&entry, "box")[0], &entry, build),
            Ok(())
        );
        let e = check_hand_place(thing(), "shelf", places(&entry, "shelf")[0], &entry, build)
            .unwrap_err();
        assert_eq!(e.name, "place-out-of-reach");
        let reach = super::super::standing_reach(build);
        assert_eq!(
            super::super::check_place_reach(thing(), 871_000, &[], reach),
            Ok(())
        );
        assert_eq!(
            super::super::check_place_reach(thing(), reach, &[], reach),
            Ok(())
        );
    }

    /// #8375: the sawhorse's outer places are reached from the stand points beside them, its middle from `side`.
    #[test]
    fn i8375_each_place_has_its_own_reaching_stand_point() {
        let entry = parse(SAWHORSE).unwrap();
        let build = super::super::STANDARD_BUILD;
        let names: Vec<String> = places(&entry, "top")
            .into_iter()
            .map(|p| reaching_stand(&entry, p, build).expect("reached").0)
            .collect();
        assert_eq!(names, ["side_left", "side", "side_right"]);
    }

    /// #8375: a thing whose entry names no point a body works from is not judged (it is walked to itself).
    #[test]
    fn i8375_no_stand_point_is_not_judged() {
        let entry =
            parse(r#"{"slots": {"top": {"admits": "thing", "at_mm": [3000, 900, 0]}}}"#).unwrap();
        let p = places(&entry, "top")[0];
        assert_eq!(
            check_hand_place(thing(), "top", p, &entry, super::super::STANDARD_BUILD),
            Ok(())
        );
    }
}
