//! Which body classes cannot take each place to sit or lie (#7671): worked out once at start-up, after
//! [`crate::places::register`] registers the places, and published as a fact, so an agent knows before it walks which
//! seats its body cannot use.
//!
//! - **What is judged.** Each registered place ([`sim::slots::PlaceAt`]) at the point a walk to take it aims at
//!   ([`PlaceAt::walk_end`], the act's own), for each body class the world prepared a walk map for
//!   ([`Town::prepare_classes`]), by the planner's one rule for where a walk before a `sit` or `lie` ends
//!   ([`sim::walk::town::View::walk_end`], for any walker of the class), within that step's reach
//!   ([`skills::form_runner::SIT_REACH`] and the class's extra reach, `Size::reach_more_mm`). A class with no end
//!   there cannot take the place: whichever walker of it is sent, its walk is refused `souls:no-way`. A larger body
//!   keeps its radius from every solid, so a stand point between a table and a wall can have places for a medium body
//!   and none for a large one.
//! - **Unusable is certain; usable is not proved.** No route is searched (it needs a walker, and Eden has thousands of
//!   places), so a class not named as unable may still find no way there from where it stands (a place sealed off, a
//!   doorway shut). The fact says so itself: `"proves": "cannot"`.
//! - **What is published.** `worldd serve` writes [`FILE`] (`souls-place-classes/1`) beside the entries, which
//!   `gatewayd --entries` serves after them: the classes judged, then each place some judged class cannot take, with
//!   its thing, its slot's name and the classes that cannot (`cannot`). A place not listed is one every judged class
//!   can use, as far as the fact proves (none is known unable). A class not judged (one the world does not admit) is
//!   never named.
//! - **Who reads it.** A client leaves out, for its body's class, the places that name it; a scene that sends bodies to
//!   seats picks from the others (the crowd gate).
//! - **Once.** It is the world as it starts. A place made, moved or walled in since (a god's edit) is not judged
//!   again until the next start.
//! - **Not judged:** the other places of a seat of several (each walker aims at its own, `aim_places`); only the seat's
//!   own stand point.
//!
//! No kind is named here; what a kind's slots are, its entry says.

use std::collections::BTreeMap;

use replica::ids::Id;
use replica::kinds::sizes::Size;
use replica::rules::json::Value as Json;
use sim::slots::PlaceAt;
use sim::walk::town::Town;

/// The fact's file in a world's folder, beside `activities.json`.
pub const FILE: &str = "place-classes.json";
/// The fact's format.
pub const FORMAT: &str = "souls-place-classes/1";

/// The classes that cannot take each place, for the places some judged class cannot take.
#[derive(Clone, Debug, Default)]
pub struct PlaceClasses {
    /// The classes judged: every class the town has a walk map for.
    classes: Vec<Size>,
    /// By place (thing, slot number): its slot's name and the judged classes that cannot take it, never empty.
    places: BTreeMap<(Id, u64), (String, Vec<Size>)>,
}

impl PlaceClasses {
    /// Every place of `at` judged for each class `town` has a walk map for (see the module doc), on the start's threads
    /// ([`sim::ground::START_THREADS`]); `kinds` names the slots.
    pub fn of(town: &mut Town, kinds: &[(String, Json)], at: &[PlaceAt]) -> PlaceClasses {
        PlaceClasses::of_on(town, kinds, at, sim::ground::START_THREADS)
    }

    /// [`PlaceClasses::of`] on at most `threads` threads: the same answer on any number. Each place is judged on its
    /// own (the town is only read), a run of them on each thread with its own view of the town (`Town::split`), as
    /// `crate::no_reach` judges its walks (#7618: Eden's 2700 places took 372 ms of the start on one thread).
    pub fn of_on(
        town: &mut Town,
        kinds: &[(String, Json)],
        at: &[PlaceAt],
        threads: usize,
    ) -> PlaceClasses {
        let mut classes = Vec::new();
        let mut cannot: Vec<Vec<Size>> = vec![Vec::new(); at.len()];
        let threads = sim::ground::fan_out(threads, at.len());
        let run = at.len().div_ceil(threads).max(1);
        for size in Size::ALL {
            if town.view_for_size(size).is_err() {
                continue;
            }
            classes.push(size);
            let reach = skills::form_runner::SIT_REACH + size.reach_more_mm() * 1000;
            let split = town.split(threads);
            let shared = split.shared;
            let ends: Vec<bool> = std::thread::scope(|s| {
                let jobs: Vec<_> = at
                    .chunks(run)
                    .zip(split.scratches.iter_mut())
                    .map(|(part, scratch)| {
                        s.spawn(move || {
                            let (mut lines, spent) = (Vec::new(), std::cell::Cell::default());
                            let lines = sim::walk::town::Lines::All(&mut lines);
                            let Ok(view) = shared.view_for(size, scratch, lines, &spent) else {
                                return vec![false; part.len()];
                            };
                            part.iter()
                                .map(|p| {
                                    p.walk_end().is_ok_and(|end| {
                                        view.walk_end(p.floor, end, reach, None, None, None, None)
                                            .is_ok()
                                    })
                                })
                                .collect::<Vec<_>>()
                        })
                    })
                    .collect();
                jobs.into_iter()
                    .flat_map(|j| j.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                    .collect()
            });
            for (k, ends) in ends.into_iter().enumerate() {
                if !ends {
                    cannot[k].push(size);
                }
            }
        }
        let by_name: BTreeMap<&str, &Json> = kinds.iter().map(|(k, e)| (k.as_str(), e)).collect();
        let mut out = BTreeMap::new();
        for (p, cannot) in at.iter().zip(cannot) {
            if cannot.is_empty() {
                continue;
            }
            let slot = slot_name(&town.tree, &by_name, p.thing, p.place.slot)
                .unwrap_or_else(|| p.place.slot.to_string());
            out.insert((p.thing, p.place.slot), (slot, cannot));
        }
        PlaceClasses {
            classes,
            places: out,
        }
    }

    /// Whether the place of `thing` in `slot` is known unable to take a body of class `size`.
    pub fn cannot(&self, thing: Id, slot: u64, size: Size) -> bool {
        self.places
            .get(&(thing, slot))
            .is_some_and(|(_, cannot)| cannot.contains(&size))
    }

    /// Whether no judged class can take the place of `thing` in `slot` (#7681: `crate::no_reach::NoReach::places_none_take`).
    pub fn none_can(&self, thing: Id, slot: u64) -> bool {
        !self.classes.is_empty()
            && self
                .places
                .get(&(thing, slot))
                .is_some_and(|(_, cannot)| self.classes.iter().all(|c| cannot.contains(c)))
    }

    /// How many places some judged class cannot take, and for each class judged how many places it cannot take.
    pub fn counts(&self) -> (usize, Vec<(Size, usize)>) {
        let unable = |size: &Size| {
            self.places
                .values()
                .filter(|(_, c)| c.contains(size))
                .count()
        };
        (
            self.places.len(),
            self.classes.iter().map(|s| (*s, unable(s))).collect(),
        )
    }

    /// The fact as served (`souls-place-classes/1`).
    pub fn to_json(&self) -> Json {
        let s = |v: &str| Json::Str(v.to_owned());
        let names = |sizes: &[Size]| Json::Arr(sizes.iter().map(|z| s(z.name())).collect());
        Json::Obj(vec![
            ("format".into(), s(FORMAT)),
            ("proves".into(), s("cannot")),
            ("classes".into(), names(&self.classes)),
            (
                "places".into(),
                Json::Arr(
                    self.places
                        .iter()
                        .map(|((thing, _), (slot, cannot))| {
                            Json::Obj(vec![
                                ("thing".into(), Json::Str(id_text(*thing))),
                                ("slot".into(), s(slot)),
                                ("cannot".into(), names(cannot)),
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
