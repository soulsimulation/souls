//! The walk points no body reaches (#7365): worked out once at start-up, as [`crate::places::register`] places the
//! seats, and published as a fact the client and the act both read.
//!
//! - **What is judged.** Each thing whose entry the world serves, each of its forms, each `walk_to` step of the form
//!   that names one of the entry's own points (`points.<name>`). Its point is carried up the tree to the floor a body
//!   stands on ([`sim::walk::town::View::on_floor`]), as the planner carries a form's walk. A step that walks to a
//!   thing argument or an area is not judged here: its place is known only when the act names it. A thing on a course
//!   (a ride) moves, and is not judged.
//! - **Seats** ([`NoReach::places_none_take`], #7681). A `walk_to` before a `sit` or `lie` goes to a seat's place as
//!   [`crate::places`] registered it. Which body classes can take each place is the place-classes fact's
//!   ([`crate::place_classes`], the planner's own rule for where such a walk ends); when it says no class can take any
//!   place of a thing (a boat moored out on open water, every landing on the water and no ground within its boarding
//!   reach), each form of the thing that walks to a seat and sits is listed here `no-place-to-stand`, its point the
//!   walk's (`seat`, an argument), proved for every class ([`Use::all_classes`]). The two facts agree by
//!   construction: this one reads that one. A god's edit that changes which things no class can take is told to the
//!   clock by the edit checker, which judged it ([`crate::answers`] `Event::PlacesNoneTake`), and the acts' listing of
//!   those things is made again ([`NoReach::thing_places`]); the served file stays as the start wrote it.
//! - **For a standard body.** The fact is judged on the standard class's ground and reach: a body of another class
//!   (a smaller one stands closer to a solid, a larger one reaches further) is never refused by it.
//! - **The reasons.** `no-place-to-stand`: no place a standard body may stand lies within the form's reach of the
//!   point ([`skills::form_runner::REACH`], `Host::stand_near`), or the point is on no floor a body walks.
//!   `not-reached`: there are such places, but every one is sealed off from the main ground (`View::sealed`: the walk
//!   map's `may_reach` from the world's entry, one lookup, no route search).
//! - **Who reads it.** `worldd serve` writes it beside the entries as [`FILE`] (`souls-no-reach/1`), which
//!   `gatewayd --entries` serves after them: a client leaves those offers out, or shows each with its reason. The
//!   world's act reads the same fact ([`crate::acts::Acts::no_reach`]): such a form on such a thing, asked by a
//!   standard body, is refused by the reason's name before any walk, never `souls:no-way` after one.
//! - **Once.** It is the world as it starts. A thing made since has no answer; a thing moved since (another parent
//!   or place than when it was judged) is not refused by it, though its served record stays until the next start.
//!   Solids moved round a thing that stays are not seen until then.
//! - **Not judged:** a form in stages (`stages`), which is safe (its walks end as they did).
//!
//! No kind is named here; what a kind's forms walk to, its entry says.

use std::collections::BTreeMap;

use replica::effects::Refusal;
use replica::ids::Id;
use replica::pose::Vec3;
use replica::rules::json::Value as Json;
use sim::walk::town::Town;

/// The fact's file in a world's folder, beside `activities.json`.
pub const FILE: &str = "no-reach.json";
/// The fact's format.
pub const FORMAT: &str = "souls-no-reach/1";
/// No place a body may stand lies within the form's reach of its point; places within reach, none joined to the main
/// ground. One source for both names: the planner's, which refuses a form's walk by them too (#8529).
pub use sim::planner::{NO_PLACE, NOT_REACHED};

/// One form of one thing whose walk point no body reaches: the point's name, why, and where the thing was when it was
/// judged (its parent and place).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub point: String,
    pub why: &'static str,
    pub parent: Option<Id>,
    pub place: Option<replica::tree::Place>,
    /// Proved for every body class, not the standard one alone: a listing read off the place-classes fact (#7681,
    /// [`NoReach::thing_places`]), which judges each class.
    pub all_classes: bool,
}

/// The forms of the world's things whose walk point no body reaches, by thing and form.
#[derive(Clone, Debug, Default)]
pub struct NoReach {
    uses: BTreeMap<(Id, String), Use>,
}

impl NoReach {
    /// Every thing of `town`'s tree whose entry is one of `kinds`, judged for a standard body (see the module doc), on
    /// the start's threads ([`sim::ground::START_THREADS`]).
    pub fn of(town: &mut Town, kinds: &[(String, Json)]) -> NoReach {
        NoReach::of_on(town, kinds, sim::ground::START_THREADS)
    }

    /// [`NoReach::of`] on at most `threads` threads: the same uses on any number (#7618).
    pub fn of_on(town: &mut Town, kinds: &[(String, Json)], threads: usize) -> NoReach {
        let by_name: BTreeMap<&str, &Json> = kinds.iter().map(|(k, e)| (k.as_str(), e)).collect();
        // Each thing's walks to its own points: the thing, the form, the point's name and where it is in the thing.
        let mut walks: Vec<(Id, String, String, Vec3)> = Vec::new();
        let tree = &town.tree;
        let mut next = vec![tree.root()];
        while let Some(h) = next.pop() {
            next.extend(tree.children(h).unwrap_or(&[]).iter().copied());
            let Some(n) = tree.node(h) else { continue };
            if n.fields().contains_key(&replica::schedule::F_COURSE) {
                continue;
            }
            let name = import_eden::entry_name(n.kind().as_str(), n.fields());
            let Some(entry) = by_name.get(name) else {
                continue;
            };
            for (form, point, at) in walk_points(entry) {
                walks.push((n.id(), form, point, at));
            }
        }
        let reach = skills::form_runner::REACH;
        let mut seen = std::collections::BTreeSet::new();
        walks.retain(|(thing, form, ..)| seen.insert((*thing, form.clone())));
        // Each walk is judged on its own (the town is only read), so a start judges them on its threads, each with its
        // own view of the town (`Town::split`), a run of them in order, and keeps the walks' order (#7618: on one
        // thread Eden's 11,700 took 2.7 s of every start).
        let judge = |view: &sim::walk::town::View<'_>,
                     (thing, form, point, at): &(Id, String, String, Vec3)| {
            let why = match view.on_floor(*thing, *at) {
                None => Some(NO_PLACE),
                Some((floor, p, _)) => match view.stand_near(floor, p, reach, None) {
                    None => Some(NO_PLACE),
                    Some(first)
                        if crate::places::clear_near_from(view, floor, p, first).is_none() =>
                    {
                        Some(NOT_REACHED)
                    }
                    Some(_) => None,
                },
            };
            why.map(|why| (*thing, form.clone(), point.clone(), why))
        };
        let threads = sim::ground::fan_out(threads, walks.len());
        let run = walks.len().div_ceil(threads).max(1);
        let split = town.split(threads);
        let shared = split.shared;
        let uses: Vec<_> = std::thread::scope(|s| {
            let jobs: Vec<_> = walks
                .chunks(run)
                .zip(split.scratches.iter_mut())
                .map(|(part, scratch)| {
                    let judge = &judge;
                    s.spawn(move || {
                        let (mut lines, spent) = (Vec::new(), std::cell::Cell::default());
                        let view =
                            shared.view(scratch, sim::walk::town::Lines::All(&mut lines), &spent);
                        part.iter()
                            .filter_map(|w| judge(&view, w))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            jobs.into_iter()
                .flat_map(|j| j.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .collect()
        });
        let mut out = NoReach::default();
        for (thing, form, point, why) in uses {
            out.insert(&town.tree, thing, &form, &point, why);
        }
        out
    }

    /// #7681: the forms that walk a body to a place of a thing and sit it there (see the module doc), for each thing
    /// of `places` (as [`crate::places::register`] placed them) whose every place no body class can take, as
    /// [`crate::place_classes::PlaceClasses`] judges each place: the planner's own rule for where a walk before a
    /// `sit` ends. No second check is made here.
    pub fn places_none_take(
        &mut self,
        tree: &replica::tree::Tree,
        kinds: &[(String, Json)],
        places: &[sim::slots::PlaceAt],
        classes: &crate::place_classes::PlaceClasses,
    ) {
        let by_name: BTreeMap<&str, &Json> = kinds.iter().map(|(k, e)| (k.as_str(), e)).collect();
        for (thing, none) in classes.none_take(places) {
            if !none {
                continue;
            }
            let Some(n) = tree.handle(thing).and_then(|h| tree.node(h)) else {
                continue;
            };
            let name = import_eden::entry_name(n.kind().as_str(), n.fields());
            if let Some(entry) = by_name.get(name) {
                self.thing_places(tree, entry, thing, true);
            }
        }
    }

    /// #7681: `thing`'s listing from the place-classes fact made again: its forms that walk to a place and sit
    /// (`entry`'s) listed `no-place-to-stand` for every class when `none` (no class can take any place of it), and
    /// any such listing of it lifted when not. A walk to an own point, judged for a standard body at the start, stays.
    /// A thing on a course (a boat afloat) is judged where it is moored, where it is boarded
    /// (`sim::slots::Slots::boardable`).
    pub fn thing_places(
        &mut self,
        tree: &replica::tree::Tree,
        entry: &Json,
        thing: Id,
        none: bool,
    ) {
        self.uses.retain(|(t, _), u| *t != thing || !u.all_classes);
        if !none {
            return;
        }
        for (form, point) in seat_walks(entry) {
            if self.get(thing, &form).is_none() {
                self.insert(tree, thing, &form, &point, NO_PLACE);
                if let Some(u) = self.uses.get_mut(&(thing, form)) {
                    u.all_classes = true;
                }
            }
        }
    }

    /// Whether form `form` of `thing` is listed for every body class (see [`Use::all_classes`]).
    pub fn all_classes(&self, thing: Id, form: &str) -> bool {
        self.get(thing, form).is_some_and(|u| u.all_classes)
    }

    /// Lists form `form` of `thing` as one whose walk point `point` no body reaches, for `why`, where `tree` has the
    /// thing now.
    pub fn insert(
        &mut self,
        tree: &replica::tree::Tree,
        thing: Id,
        form: &str,
        point: &str,
        why: &'static str,
    ) {
        let n = tree.handle(thing).and_then(|h| tree.node(h));
        self.uses.insert(
            (thing, form.to_owned()),
            Use {
                point: point.to_owned(),
                why,
                parent: n.as_ref().and_then(|n| n.parent()),
                place: n.as_ref().and_then(|n| n.place()),
                all_classes: false,
            },
        );
    }

    /// Why form `form` of `thing` is not reached, if it is one.
    pub fn get(&self, thing: Id, form: &str) -> Option<&Use> {
        self.uses.get(&(thing, form.to_owned()))
    }

    /// The refusal of form `form` on `thing` when its walk point is one no body reaches and the thing is where it was
    /// judged (`tree` as it is now): by the reason's name, with the point and the thing.
    pub fn refusal(&self, tree: &replica::tree::Tree, thing: Id, form: &str) -> Option<Refusal> {
        let u = self.get(thing, form)?;
        let n = tree.node(tree.handle(thing)?)?;
        if n.parent() != u.parent || n.place() != u.place {
            return None;
        }
        Some(Refusal {
            name: u.why,
            detail: format!(
                "{form} walks to {} of {}: {} (for {})",
                u.point,
                id_text(thing),
                match u.why {
                    NO_PLACE => "no place a body may stand is within reach of it",
                    _ => "no place within reach of it is joined to the main ground",
                },
                if u.all_classes {
                    "a body of any class"
                } else {
                    "a standard body"
                }
            ),
        })
    }

    /// How many forms of things, and how many by each reason.
    pub fn counts(&self) -> (usize, usize, usize) {
        let no_place = self.uses.values().filter(|u| u.why == NO_PLACE).count();
        (self.uses.len(), no_place, self.uses.len() - no_place)
    }

    /// The fact as served (`souls-no-reach/1`): each use with its thing's id as a client names it (`<scope hex>-<n>`),
    /// the form, the point and the reason, in thing and form order.
    pub fn to_json(&self) -> Json {
        let s = |v: &str| Json::Str(v.to_owned());
        Json::Obj(vec![
            ("format".into(), s(FORMAT)),
            ("body".into(), s("standard")),
            (
                "uses".into(),
                Json::Arr(
                    self.uses
                        .iter()
                        .map(|((thing, form), u)| {
                            Json::Obj(vec![
                                ("thing".into(), Json::Str(id_text(*thing))),
                                ("form".into(), s(form)),
                                ("point".into(), s(&u.point)),
                                ("why".into(), s(u.why)),
                            ])
                        })
                        .collect(),
                ),
            ),
        ])
    }
}

/// An id as a client names it: its scope in hex and its counter.
fn id_text(id: Id) -> String {
    format!(
        "{}-{}",
        replica::encode::to_hex(&id.scope().0),
        id.counter()
    )
}

/// Each form of `entry` that walks to a seat and sits or lies there (see the module doc): the form and its walk's point,
/// a point's or a slot's name or an argument's.
fn seat_walks(entry: &Json) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (form, f) in entry.get("forms").and_then(Json::obj).unwrap_or(&[]) {
        let steps = f.get("steps").and_then(Json::arr).unwrap_or(&[]);
        for (i, s) in steps.iter().enumerate() {
            let sits = steps
                .get(i + 1)
                .and_then(|n| n.get("step"))
                .and_then(Json::str)
                .is_some_and(|n| matches!(n, "sit" | "lie"));
            if s.get("step").and_then(Json::str) != Some("walk_to") || !sits {
                continue;
            }
            let point = s.get("point");
            let named = point
                .and_then(Json::str)
                .or_else(|| point.and_then(|p| p.get("arg")).and_then(Json::str));
            if let Some(p) = named {
                out.push((form.clone(), p.to_owned()));
                break;
            }
        }
    }
    out
}

/// Each walk of `entry`'s forms to one of its own points (see the module doc): the form, the point and where it is in
/// the kind's axes, µm.
fn walk_points(entry: &Json) -> Vec<(String, String, Vec3)> {
    let points = entry.get("points");
    let mut out = Vec::new();
    for (form, f) in entry.get("forms").and_then(Json::obj).unwrap_or(&[]) {
        let steps = f.get("steps").and_then(Json::arr).unwrap_or(&[]);
        for (i, s) in steps.iter().enumerate() {
            if s.get("step").and_then(Json::str) != Some("walk_to") {
                continue;
            }
            let sits = steps
                .get(i + 1)
                .and_then(|n| n.get("step"))
                .and_then(Json::str)
                .is_some_and(|n| matches!(n, "sit" | "lie"));
            let Some(p) = s.get("point").and_then(Json::str) else {
                continue;
            };
            let at = points
                .and_then(|ps| ps.get(p))
                .and_then(|d| d.get("at_mm"))
                .and_then(Json::arr)
                .and_then(|a| match a {
                    [Json::Int(x), Json::Int(y), Json::Int(z)] => Some(Vec3::new(
                        i64::try_from(*x).ok()?.checked_mul(1000)?,
                        i64::try_from(*y).ok()?.checked_mul(1000)?,
                        i64::try_from(*z).ok()?.checked_mul(1000)?,
                    )),
                    _ => None,
                });
            if let (false, Some(at)) = (sits, at) {
                out.push((form.clone(), p.to_owned(), at));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_walk_to_an_own_point_not_before_a_sit_is_judged() {
        let entry = replica::rules::json::parse(
            r#"{"points":{"stand":{"at_mm":[0,0,-600]},"front":{"at_mm":[0,0,500]}},
                "slots":{"place":{"at_mm":[0,450,0]}},
                "forms":{"open":{"steps":[{"step":"walk_to","point":"stand"},{"step":"move","move":"slide"}]},
                         "sit":{"steps":[{"step":"walk_to","point":"front"},{"step":"sit","slot":"place"}]},
                         "go":{"steps":[{"step":"walk_to","point":{"arg":"to"}}]},
                         "slot":{"steps":[{"step":"walk_to","point":"place"}]}}}"#,
        )
        .unwrap();
        assert_eq!(
            walk_points(&entry),
            vec![("open".into(), "stand".into(), Vec3::new(0, 0, -600_000))]
        );
    }

    #[test]
    fn the_fact_names_each_use_by_its_thing_form_point_and_reason() {
        let thing = Id::new(replica::ids::Scope([0xab; 16]), 7).unwrap();
        let mut n = NoReach::default();
        n.uses.insert(
            (thing, "open".into()),
            Use {
                point: "stand".into(),
                why: NO_PLACE,
                parent: None,
                place: None,
                all_classes: false,
            },
        );
        let text = n.to_json().to_json();
        assert!(
            text.contains(r#""format":"souls-no-reach/1","body":"standard""#),
            "{text}"
        );
        assert!(
            text.contains(&format!(
                r#"{{"thing":"{}-7","form":"open","point":"stand","why":"no-place-to-stand"}}"#,
                "ab".repeat(16)
            )),
            "{text}"
        );
        assert!(n.get(thing, "close").is_none());
        assert_eq!(n.counts(), (1, 1, 0));
    }
}
