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
//! - **A thing with a grip is held by it** (#8567): a put or a take of a thing whose kind names `grip` points (a
//!   bicycle's handlebar, a kettle's handle) reaches it at its place or at any of its grips, carried to where the thing
//!   stands in the slot ([`Grips`]), whichever a point reaches: a bicycle is wheeled into a stand by its handlebar, not
//!   lifted by its feet. A thing whose grips the world cannot read is judged at its place.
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

/// The `grip` points of a thing's kind, µm in the thing's own frame (#8567); none when its kind names none or the
/// world cannot read it.
pub type Grips<'a> = &'a dyn Fn(Id) -> Vec<Vec3>;

/// The `grip` points of `entry` (a kind's entry), µm in the thing's own frame, in the entry's order.
pub fn grips_of(entry: &Json) -> Vec<Vec3> {
    entry
        .get("points")
        .and_then(Json::obj)
        .unwrap_or(&[])
        .iter()
        .filter(|(_, p)| p.get("role").and_then(Json::str) == Some("grip"))
        .filter_map(|(_, p)| um(p.get("at_mm")))
        .collect()
}

/// A hand place of a put or a take: its slot's name, the place, and where the thing's grips are about it (µm in the
/// thing's frame that holds the slot).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HandPlace {
    pub slot: String,
    pub place: Vec3,
    pub grips: Vec<Vec3>,
}

impl HandPlace {
    /// The place and each grip: where a hand may hold what is put or taken.
    fn holds(&self) -> impl Iterator<Item = Vec3> + '_ {
        std::iter::once(self.place).chain(self.grips.iter().copied())
    }

    /// How far the nearest hold is from the shoulder of a body of build `build` whose feet are at `at`.
    fn from(&self, at: Vec3, build: Build) -> i64 {
        self.holds()
            .map(|h| from_shoulder(at, h, build))
            .min()
            .unwrap_or(i64::MAX)
    }
}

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
    let hp = HandPlace {
        slot: slot.to_owned(),
        place,
        grips: Vec::new(),
    };
    check_held(thing, &hp, entry, build)
}

/// [`check_hand_place`] for hand place `hp`: reached at its place or at any of its grips.
fn check_held(thing: Id, hp: &HandPlace, entry: &Json, build: Build) -> R<()> {
    let (slot, place) = (&hp.slot, hp.place);
    let arm = scaled(build, ARM);
    let Some((name, d)) = work_points(entry)
        .into_iter()
        .map(|(n, at)| (n, hp.from(at, build)))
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
/// the world cannot read is left out (unknown is not no). Each carries the thing's grips ([`Grips`]) where they are
/// about the place: for a take as the thing is turned in the slot, for a put as the slot turns what it seats
/// (`turn_mdeg`), else unturned.
pub fn hand_places(
    tree: &Tree,
    node: Id,
    entry: &Json,
    effects: &[Effect],
    grips: Grips<'_>,
) -> Vec<HandPlace> {
    use crate::ground::scene::{F_SLOTS, slot_holders, slot_spot};
    let mut out = Vec::new();
    for e in effects {
        let (n, place, held, turn) = match e {
            Effect::Put {
                slot,
                on: None,
                what,
            } => {
                let Some(h) = tree.handle(node) else { continue };
                let taken = slot_holders(tree, h, *slot);
                let offset = tree
                    .node(h)
                    .and_then(|x| x.fields().get(&F_SLOTS).cloned())
                    .and_then(|v| slot_spot(&v, *slot, &taken))
                    .map(|(o, _)| o);
                let held = match what {
                    Of::Node(t) => grips(*t),
                    Of::This => Vec::new(),
                };
                let turn = slot_turn(entry, *slot);
                (
                    *slot,
                    place_at(tree, node, entry, *slot, offset),
                    held,
                    turn,
                )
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
                    grips(*t),
                    n.place().map(|p| p.orientation),
                )
            }
            _ => continue,
        };
        if let (Some(name), Some(place)) = (slot_name(entry, n), place) {
            let grips = held
                .into_iter()
                .filter_map(|g| {
                    let g = match turn {
                        Some(q) => q.rotate(g).ok()?,
                        None => g,
                    };
                    Some(Vec3::new(
                        place.x.checked_add(g.x)?,
                        place.y.checked_add(g.y)?,
                        place.z.checked_add(g.z)?,
                    ))
                })
                .collect();
            out.push(HandPlace {
                slot: name.to_owned(),
                place,
                grips,
            });
        }
    }
    out
}

/// How slot `n` of `entry` turns what a put seats in it (`turn_mdeg`), if it says.
fn slot_turn(entry: &Json, n: u64) -> Option<replica::pose::Quat> {
    let (_, s) = entry
        .get("slots")?
        .obj()?
        .get(usize::try_from(n.checked_sub(1)?).ok()?)?;
    match s.get("turn_mdeg")? {
        Json::Int(m) => replica::pose::Quat::from_yaw_mdeg(i64::try_from(*m).ok()?).ok(),
        _ => None,
    }
}

/// Whether every hand place a form's bound `effects` use at `node` ([`hand_places`]) is reached by a body of build
/// `build` ([`check_hand_place`]): the first that is not is refused.
pub fn check_hand_places(
    tree: &Tree,
    node: Id,
    entry: &Json,
    effects: &[Effect],
    grips: Grips<'_>,
    build: Build,
) -> R<()> {
    for hp in hand_places(tree, node, entry, effects, grips) {
        check_held(node, &hp, entry, build)?;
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
    let hp = HandPlace {
        slot: String::new(),
        place,
        grips: Vec::new(),
    };
    reaching_held(entry, &hp, build)
}

/// [`reaching_stand`] for hand place `hp`: by its nearest hold ([`HandPlace::from`]).
fn reaching_held(entry: &Json, hp: &HandPlace, build: Build) -> Option<(String, Vec3)> {
    let arm = scaled(build, ARM);
    stand_points(entry)
        .into_iter()
        .map(|(n, at)| (hp.from(at, build), n, at))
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
    grips: Grips<'_>,
    build: Build,
    steps: &mut [skills::form_runner::Step],
) -> R<()> {
    use skills::form_runner::Step;
    let Some(hp) = hand_places(tree, node, entry, effects, grips)
        .into_iter()
        .next()
    else {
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
    if hp.from(*walked, build) <= scaled(build, ARM) {
        return Ok(());
    }
    let Some((to, at)) = reaching_held(entry, &hp, build) else {
        return check_held(node, &hp, entry, build);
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

    /// #8567: a stand on the floor (a wheeled thing's foot) is out of reach from a point 1.25 m in front of it, clear of
    /// what stands in it; a thing put there by a grip 0.95 m up and 0.42 m out is reached at that grip, from that point.
    #[test]
    fn i8567_a_thing_with_a_grip_is_reached_by_it() {
        let entry = parse(
            r#"{"points": {"front_1": {"role": "stand", "at_mm": [-800, 0, 1250], "yaw_mdeg": 180000}},
                "slots": {"stand_1": {"admits": "thing", "most": 1, "at_mm": [-800, 0, 0], "stand": "front_1"}}}"#,
        )
        .unwrap();
        let build = super::super::STANDARD_BUILD;
        let place = places(&entry, "stand_1")[0];
        let bare = HandPlace {
            slot: "stand_1".into(),
            place,
            grips: Vec::new(),
        };
        let e = check_held(thing(), &bare, &entry, build).unwrap_err();
        assert_eq!(e.name, "place-out-of-reach", "{e:?}");
        assert_eq!(reaching_held(&entry, &bare, build), None);
        let grip = parse(r#"{"points": {"bar": {"role": "grip", "at_mm": [0, 950, 420]}, "side": {"role": "stand", "at_mm": [-600, 0, 0]}}}"#)
            .unwrap();
        let g = grips_of(&grip);
        assert_eq!(
            g,
            vec![Vec3::new(0, 950_000, 420_000)],
            "the grip, not the stand point"
        );
        let held = HandPlace {
            grips: g
                .iter()
                .map(|g| Vec3::new(place.x + g.x, place.y + g.y, place.z + g.z))
                .collect(),
            ..bare
        };
        assert_eq!(check_held(thing(), &held, &entry, build), Ok(()));
        assert_eq!(
            reaching_held(&entry, &held, build)
                .map(|(n, _)| n)
                .as_deref(),
            Some("front_1")
        );
    }
}
