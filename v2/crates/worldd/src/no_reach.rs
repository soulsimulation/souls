//! The walk points no body reaches (#7365): worked out once at start-up, as [`crate::places::register`] places the
//! seats, and published as a fact the client and the act both read.
//!
//! - **What is judged.** Each thing whose entry the world serves, each of its forms, each `walk_to` step of the form
//!   that names one of the entry's own points (`points.<name>`). Its point is carried up the tree to the floor a body
//!   stands on ([`sim::walk::town::View::on_floor`]), as the planner carries a form's walk. A step that walks to a
//!   thing argument, a slot or an area, or one before a `sit` or `lie`, is not judged here: its place is the seat's
//!   ([`crate::places`]) or is known only when the act names it. A thing on a course (a ride) moves, and is not judged.
//! - **The reasons.** `no-place-to-stand`: no place a standard body may stand lies within the form's reach of the
//!   point ([`skills::form_runner::REACH`], `Host::stand_near`), or the point is on no floor a body walks.
//!   `not-reached`: there are such places, but every one is sealed off from the main ground (`View::sealed`: the walk
//!   map's `may_reach` from the world's entry, one lookup, no route search).
//! - **Who reads it.** `worldd serve` writes it beside the entries as [`FILE`] (`souls-no-reach/1`), which
//!   `gatewayd --entries` serves after them: a client leaves those offers out, or shows each with its reason. The
//!   world's act reads the same fact ([`crate::acts::Acts::no_reach`]): such a form on such a thing is refused by the
//!   reason's name before any walk, never `souls:no-way` after one.
//! - **Once.** It is the world as it starts: a thing moved or made since keeps the start's answer, or has none.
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
/// No place a body may stand lies within the form's reach of its point.
pub const NO_PLACE: &str = "no-place-to-stand";
/// Places within reach, none joined to the main ground.
pub const NOT_REACHED: &str = "not-reached";

/// One form of one thing whose walk point no body reaches: the point's name and why.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub point: String,
    pub why: &'static str,
}

/// The forms of the world's things whose walk point no body reaches, by thing and form.
#[derive(Clone, Debug, Default)]
pub struct NoReach {
    uses: BTreeMap<(Id, String), Use>,
}

impl NoReach {
    /// Every thing of `town`'s tree whose entry is one of `kinds`, judged for a standard body (see the module doc).
    pub fn of(town: &mut Town, kinds: &[(String, Json)]) -> NoReach {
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
        let view = town.view();
        let reach = skills::form_runner::REACH;
        let mut uses = BTreeMap::new();
        for (thing, form, point, at) in walks {
            if uses.contains_key(&(thing, form.clone())) {
                continue;
            }
            let why = match view.on_floor(thing, at) {
                None => Some(NO_PLACE),
                Some((floor, p, _)) => match view.stand_near(floor, p, reach, None) {
                    None => Some(NO_PLACE),
                    Some(_) if crate::places::clear_near(&view, floor, p).is_none() => {
                        Some(NOT_REACHED)
                    }
                    Some(_) => None,
                },
            };
            if let Some(why) = why {
                uses.insert((thing, form), Use { point, why });
            }
        }
        NoReach { uses }
    }

    /// Why form `form` of `thing` is not reached, if it is one.
    pub fn get(&self, thing: Id, form: &str) -> Option<&Use> {
        self.uses.get(&(thing, form.to_owned()))
    }

    /// The refusal of form `form` on `thing` when its walk point is one no body reaches: by the reason's name, with
    /// the point and the thing.
    pub fn refusal(&self, thing: Id, form: &str) -> Option<Refusal> {
        let u = self.get(thing, form)?;
        Some(Refusal {
            name: u.why,
            detail: format!(
                "{form} walks to {} of {}: {}",
                u.point,
                id_text(thing),
                match u.why {
                    NO_PLACE => "no place a body may stand is within reach of it",
                    _ => "no place within reach of it is joined to the main ground",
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
            let seats = steps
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
            if let (false, Some(at)) = (seats, at) {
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
    fn only_a_walk_to_an_own_point_not_before_a_seat_is_judged() {
        let entry = replica::rules::json::parse(
            r#"{"points":{"stand":{"at_mm":[0,0,-600]},"seat_front":{"at_mm":[0,0,500]}},
                "slots":{"seat":{"at_mm":[0,450,0]}},
                "forms":{"open":{"steps":[{"step":"walk_to","point":"stand"},{"step":"move","move":"slide"}]},
                         "sit":{"steps":[{"step":"walk_to","point":"seat_front"},{"step":"sit","slot":"seat"}]},
                         "go":{"steps":[{"step":"walk_to","point":{"arg":"to"}}]},
                         "slot":{"steps":[{"step":"walk_to","point":"seat"}]}}}"#,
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
            },
        );
        let text = n.to_json().to_json();
        assert!(text.contains(r#""format":"souls-no-reach/1""#), "{text}");
        assert!(
            text.contains(&format!(
                r#"{{"thing":"{}-7","form":"open","point":"stand","why":"no-place-to-stand"}}"#,
                "ab".repeat(16)
            )),
            "{text}"
        );
        let r = n.refusal(thing, "open").unwrap();
        assert_eq!(r.name, NO_PLACE);
        assert!(n.refusal(thing, "close").is_none());
        assert_eq!(n.counts(), (1, 1, 0));
    }
}
