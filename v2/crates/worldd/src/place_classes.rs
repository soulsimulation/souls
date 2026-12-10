//! Which body classes each seat takes (#7671): worked out once at start-up, after [`crate::places::register`] places
//! the seats, and published as a fact, so an agent knows before it walks which seats its body can use.
//!
//! - **What is judged.** Each registered seat ([`sim::slots::PlaceAt`]): the point a walk to sit there aims at, its
//!   stand point on its floor at the seat's floor height (as the act's walk aims, `crate::acts`). For each body class
//!   the world prepared a walk map for ([`Town::prepare_classes`]), the planner's own question for a walk before a
//!   `sit` or `lie` (`sim::planner`): a place that class may stand within the step's reach of that point
//!   ([`skills::form_runner::SIT_REACH`] and the class's extra reach, `Size::reach_more_mm`; `View::stand_near`), or,
//!   failing one, dry ground at the point itself on the class's walk map ([`sim::walk::town::View::on_map`]). A class
//!   with neither cannot be walked there: its walk is refused `destination-gone` and its sit `souls:no-way`. A larger
//!   body keeps its radius from every solid, so a stand point between a table and a wall can have places for a medium
//!   body and none for a large one.
//! - **What is published.** `worldd serve` writes [`FILE`] (`souls-place-classes/1`) beside the entries, which
//!   `gatewayd --entries` serves after them: the classes judged, then each seat some judged class cannot take (its
//!   thing, its slot's name and the classes that take it). A seat not listed is taken by every judged class; a class
//!   not judged (one the world does not admit) is not answered.
//! - **Who reads it.** A client leaves out, for its body's class, the seats not listed for it; a scene that sends
//!   bodies to seats picks from the ones their class takes (the crowd gate).
//! - **Once.** It is the world as it starts. A seat made or moved since has no answer until the next start.
//! - **Not judged:** the other places of a seat of several (each walker aims at its own, `aim_places`); only the seat's
//!   own stand point.
//!
//! No kind is named here; what a kind's slots are, its entry says.

use std::collections::BTreeMap;

use replica::ids::Id;
use replica::kinds::sizes::Size;
use replica::pose::Vec3;
use replica::rules::json::Value as Json;
use sim::slots::PlaceAt;
use sim::walk::town::Town;

/// The fact's file in a world's folder, beside `activities.json`.
pub const FILE: &str = "place-classes.json";
/// The fact's format.
pub const FORMAT: &str = "souls-place-classes/1";

/// The classes each seat takes, for the seats some judged class cannot take.
#[derive(Clone, Debug, Default)]
pub struct PlaceClasses {
    /// The classes judged: every class the town has a walk map for.
    classes: Vec<Size>,
    /// By seat (thing, slot number): its slot's name and the judged classes that take it, for a seat not taken by all.
    places: BTreeMap<(Id, u64), (String, Vec<Size>)>,
}

impl PlaceClasses {
    /// Every seat of `seats` judged for each class `town` has a walk map for (see the module doc); `kinds` names the
    /// slots.
    pub fn of(town: &mut Town, kinds: &[(String, Json)], at: &[PlaceAt]) -> PlaceClasses {
        // Each seat's walk end: its floor and its stand point at the floor's height under the seat.
        let ends: Vec<Option<(Id, Vec3)>> = at
            .iter()
            .map(|p| {
                let stand = p.stand().ok()?;
                Some((
                    p.floor,
                    Vec3::new(stand.x, p.point.y - p.place.height, stand.z),
                ))
            })
            .collect();
        let mut classes = Vec::new();
        let mut takes: Vec<Vec<Size>> = vec![Vec::new(); at.len()];
        for size in Size::ALL {
            let Ok(view) = town.view_for_size(size) else {
                continue;
            };
            classes.push(size);
            let reach = skills::form_runner::SIT_REACH + size.reach_more_mm() * 1000;
            for (k, end) in ends.iter().enumerate() {
                if end.is_some_and(|(floor, at)| {
                    view.stand_near(floor, at, reach, None).is_some() || view.on_map(floor, at)
                }) {
                    takes[k].push(size);
                }
            }
        }
        let by_name: BTreeMap<&str, &Json> = kinds.iter().map(|(k, e)| (k.as_str(), e)).collect();
        let mut out = BTreeMap::new();
        for (p, takes) in at.iter().zip(takes) {
            if takes.len() == classes.len() {
                continue;
            }
            let slot = slot_name(&town.tree, &by_name, p.thing, p.place.slot)
                .unwrap_or_else(|| p.place.slot.to_string());
            out.insert((p.thing, p.place.slot), (slot, takes));
        }
        PlaceClasses {
            classes,
            places: out,
        }
    }

    /// Whether the seat of `thing` in `slot` takes a body of class `size`: a seat not listed takes every class, and a
    /// class not judged is not answered (true).
    pub fn takes(&self, thing: Id, slot: u64, size: Size) -> bool {
        !self.classes.contains(&size)
            || self
                .places
                .get(&(thing, slot))
                .is_none_or(|(_, takes)| takes.contains(&size))
    }

    /// How many seats some judged class cannot take, and for each class judged how many seats it cannot take.
    pub fn counts(&self) -> (usize, Vec<(Size, usize)>) {
        let not = |size: &Size| {
            self.places
                .values()
                .filter(|(_, t)| !t.contains(size))
                .count()
        };
        (
            self.places.len(),
            self.classes.iter().map(|s| (*s, not(s))).collect(),
        )
    }

    /// The fact as served (`souls-place-classes/1`).
    pub fn to_json(&self) -> Json {
        let s = |v: &str| Json::Str(v.to_owned());
        let names = |sizes: &[Size]| Json::Arr(sizes.iter().map(|z| s(z.name())).collect());
        Json::Obj(vec![
            ("format".into(), s(FORMAT)),
            ("classes".into(), names(&self.classes)),
            (
                "places".into(),
                Json::Arr(
                    self.places
                        .iter()
                        .map(|((thing, _), (slot, takes))| {
                            Json::Obj(vec![
                                ("thing".into(), Json::Str(id_text(*thing))),
                                ("slot".into(), s(slot)),
                                ("takes".into(), names(takes)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }
}

/// The name of `thing`'s slot number `slot` (1-based, in its entry's order).
fn slot_name(
    tree: &replica::tree::Tree,
    by_name: &BTreeMap<&str, &Json>,
    thing: Id,
    slot: u64,
) -> Option<String> {
    let n = tree.node(tree.handle(thing)?)?;
    let entry = by_name.get(import_eden::entry_name(n.kind().as_str(), n.fields()))?;
    let slots = entry.get("slots").and_then(Json::obj)?;
    let i = usize::try_from(slot.checked_sub(1)?).ok()?;
    slots.get(i).map(|(name, _)| name.clone())
}

/// An id as a client names it: its scope in hex and its counter.
fn id_text(id: Id) -> String {
    format!(
        "{}-{}",
        replica::encode::to_hex(&id.scope().0),
        id.counter()
    )
}
