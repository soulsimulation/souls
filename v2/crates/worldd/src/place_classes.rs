//! Which body classes cannot take each place to sit or lie (#7671): worked out once at start-up, after
//! [`crate::places::register`] registers the places, and published as a fact, so an agent knows before it walks which
//! seats its body cannot use.
//!
//! - **What is judged.** Each registered place ([`sim::slots::PlaceAt`]) at the point a walk to take it aims at
//!   ([`PlaceAt::walk_end_of`], the act's own), for each body class the world prepared a walk map for
//!   ([`Town::prepare_classes`]), by the planner's one rule for where a walk before a `sit` or `lie` ends
//!   ([`sim::walk::town::View::walk_end`], for any walker of the class), within that step's reach
//!   ([`skills::form_runner::SIT_REACH`] and the class's extra reach, `Size::reach_more_mm`). A class with no end
//!   there cannot take the place: whichever walker of it is sent, its walk is refused `souls:no-way`. A larger body
//!   keeps its radius from every solid, so a stand point between a table and a wall can have places for a medium body
//!   and none for a large one.
//! - **And let out again** (#8476). A class whose body the place would not let out cannot take it either: the world's
//!   own entry rule ([`sim::slots::rises_out`]) refuses its hand-in `place-no-stand-point`. It is asked as a hand-in
//!   asks it, on the class's own surfaces, in the stance a form takes the place in (standing for a standing slot,
//!   [`skills::form_runner::standing`]; else seated), with the place's line of holds and its thing's own boxes and
//!   places: so a standing place by a wall is listed for the classes too large to step out of it. Judged for the
//!   class's body at the standard height with no hover, in the seat's own place.
//! - **Every place of a seat** (#8492). A seat of several places (a bench's, a dance floor's) is unable for a class
//!   only when no place of it both walks and lets the class out: each place `k` judged by the walk to it
//!   ([`PlaceAt::walk_end_of`], the act's own: a standing place's own stand point, else the seat's) and by the entry
//!   rule for that place, in order, the first that takes the class ending the search. So a seat whose first place is
//!   in a wall's clearance and whose next is open is listed for no class. The world sends a body there by the same
//!   rule ([`sim::slots::Slots::takes`]): a walk is aimed at, and a hand-in takes, only a place that takes it.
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
//! - **After a god's edit or its undo** (#7688): when it commits, the clock hands the world's places and the things it
//!   touched to the edit checker's thread (`crate::answers`), which judges again, on its own copy of the town with the
//!   edit installed, the places of those things (made, moved, removed: `crate::edit_places`) and every place whose walk
//!   map changed near it (ground cut again within [`AGAIN_WITHIN`] of a walk end of any of its places, or within
//!   [`RISE_WITHIN`] of any of its places, where its rise searches, by each class's map's stamp,
//!   `sim::routes::Map::stamp`), and writes the file again when the fact changed ([`Served::edited`]); the gateway
//!   serves the new one at its next read. Never on the clock: a building moved cuts its ground whole, and every place
//!   on it is judged again. A panic or a failed write is counted as the fault [`FAULT`] and never stops the clock; a
//!   write that failed is tried again at the checker's next turn ([`Served::retry`]).
//! - **Limits.** A kind defined since has no slot names here: its slots are named by number. Where only a building is
//!   read again (its ground not cut whole), its floors take new versions but the open ground's doorway passages near
//!   it are judged by the stamps of the squares round them, which may not change. A Soul's set-down and an
//!   assembly's parts change the ground without a god's edit, and do not have the fact judged again until the next
//!   start or edit near them.
//!
//! No kind is named here; what a kind's slots are, its entry says.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use replica::ids::Id;
use replica::kinds::sizes::{Build, Size};
use replica::pose::Vec3;
use replica::rules::json::Value as Json;
use sim::controller::Stance;
use sim::mover::Floors;
use sim::slots::{Around, PlaceAt};
use sim::walk::town::Town;

/// The fact's file in a world's folder, beside `activities.json`.
pub const FILE: &str = "place-classes.json";
/// The fact's format.
pub const FORMAT: &str = "souls-place-classes/1";

/// How near a place's walk end an edit's change of the walk map has it judged again, µm (#7688): beyond any class's
/// sit reach and its body's radius, so ground that could hold or block its walk's end lies within it.
pub const AGAIN_WITHIN: i64 = 3_000_000;

/// How near a place's own point (each place of a seat of several) an edit's change of the walk map has it judged again,
/// µm (#8492): a climb out searches up to [`sim::slots::CLIMB_BOUND`] from the body's place, which can lie off the walk
/// end, and a landing there is clear by its body's radius, so the bound and twice the largest radius, as the edit
/// checker's own reach of a rise (`sim::edit::safety`). Today a re-cut gives every square of the open ground its new
/// version (`sim::routes::Map::replace_squares`) and a floor's stamp is its own whole, so neither radius narrows what
/// is judged again; they keep the stamps right by `Map::stamp`'s own rule should a re-cut stamp only its squares.
pub const RISE_WITHIN: i64 = sim::slots::CLIMB_BOUND + 2 * Size::Giant.radius_mm() * 1000;

/// The classes that cannot take each place, for the places some judged class cannot take, and each place's walk map
/// stamp when it was judged (#7688).
#[derive(Clone, Debug, Default)]
pub struct PlaceClasses {
    /// The classes judged: every class the town has a walk map for.
    classes: Vec<Size>,
    /// By place (thing, slot number): its slot's name and the judged classes that cannot take it, never empty.
    places: BTreeMap<(Id, u64), (String, Vec<Size>)>,
    /// By place: the newest walk map version near its walk ends and its places, of every class's map, when it was judged.
    stamps: BTreeMap<(Id, u64), u64>,
}

/// How the world hands a body into a place and lets it out (#8476): the stance a form takes it in, whether it is
/// reached by a line of holds, and what its thing gives its rise, as the running world's seats hold them.
struct HandIn {
    stance: Stance,
    holds: bool,
    around: Arc<Around>,
}

/// The [`HandIn`] of each place of `at`; `all` the world's places (a thing's other places are what its rise passes
/// over), `kinds` the entries that name the slots.
fn hand_ins(town: &Town, kinds: &[(String, Json)], at: &[PlaceAt], all: &[PlaceAt]) -> Vec<HandIn> {
    let by_name: BTreeMap<&str, &Json> = kinds.iter().map(|(k, e)| (k.as_str(), e)).collect();
    let held: BTreeSet<(Id, u64)> = crate::places::holds(town, kinds)
        .into_iter()
        .map(|(thing, slot, ..)| (thing, slot))
        .collect();
    let mut around: BTreeMap<(Id, Id), Arc<Around>> = BTreeMap::new();
    at.iter()
        .map(|p| {
            let around = around
                .entry((p.thing, p.floor))
                .or_insert_with(|| {
                    Arc::new(Around {
                        own: crate::places::footprint(&town.tree, p.thing, p.floor),
                        places: all.iter().filter(|o| o.thing == p.thing).cloned().collect(),
                    })
                })
                .clone();
            HandIn {
                stance: if stands_in(&town.tree, &by_name, p.thing, p.place.slot) {
                    Stance::Stand
                } else {
                    Stance::Sit
                },
                holds: held.contains(&(p.thing, p.place.slot)),
                around,
            }
        })
        .collect()
}

/// Whether a body of class `size` taken into place `spot` of seat `p` as `e` says is let out of it again, by the world's own entry
/// rule ([`sim::slots::rises_out`], the rule a hand-in is refused `place-no-stand-point` by), on `floors`: for the
/// class's body at the standard height, standing on its floor (no hover), in the seat's own place. A place on a floor
/// the class has no surface for is not judged here, as a hand-in there is not.
fn rises_out(floors: &dyn Floors, p: &PlaceAt, spot: u32, e: &HandIn, size: Size) -> bool {
    let build = Build {
        size,
        ..Build::STANDARD
    };
    let Some(floor) = floors.for_build(build).and_then(|f| f.get(&p.floor)) else {
        return true;
    };
    sim::slots::rises_out(
        floors,
        floor,
        p,
        spot,
        e.stance,
        p.thing,
        build,
        e.holds,
        Arc::clone(&e.around),
    )
    .unwrap_or(false)
}

/// Each class `town` has a walk map for, and for each place of `at` the classes of those that cannot take it, on at
/// most `threads` threads: a class for which no place of the seat has both a walk there that ends within reach and a
/// rise that lets its body out again ([`rises_out`]), its places tried in order; `all` the world's places, `kinds` the
/// entries that name the slots. The same answer on any number of threads: each seat is judged on its own.
fn judge(
    town: &mut Town,
    kinds: &[(String, Json)],
    at: &[PlaceAt],
    all: &[PlaceAt],
    threads: usize,
) -> (Vec<Size>, Vec<Vec<Size>>) {
    let mut classes = Vec::new();
    let mut cannot: Vec<Vec<Size>> = vec![Vec::new(); at.len()];
    let hand_ins = hand_ins(town, kinds, at, all);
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
                .zip(hand_ins.chunks(run))
                .zip(split.scratches.iter_mut())
                .map(|((part, hand_ins), scratch)| {
                    s.spawn(move || {
                        let (mut lines, spent) = (Vec::new(), std::cell::Cell::default());
                        let lines = sim::walk::town::Lines::All(&mut lines);
                        let Ok(view) = shared.view_for(size, scratch, lines, &spent) else {
                            return vec![false; part.len()];
                        };
                        part.iter()
                            .zip(hand_ins)
                            .map(|(p, e)| {
                                // A seated walk ends at the seat's stand point whichever place it takes: judged once.
                                let mut walked: Option<(Vec3, bool)> = None;
                                (0..p.most()).any(|k| {
                                    let Ok(end) = p.walk_end_of(k, e.stance) else {
                                        return false;
                                    };
                                    let walks = match walked {
                                        Some((at, walks)) if at == end => walks,
                                        _ => {
                                            let walks = view
                                                .walk_end(
                                                    p.floor, end, reach, None, None, None, None,
                                                )
                                                .is_ok();
                                            walked = Some((end, walks));
                                            walks
                                        }
                                    };
                                    walks && rises_out(&shared, p, k, e, size)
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
    (classes, cannot)
}

/// Each place's walk map stamp: the newest version of every class's map near the walk end of each of its places, in
/// either stance ([`AGAIN_WITHIN`]: a seated walk's is place 0's standing one), and near each of its places' own point,
/// where its rise and climb out search ([`RISE_WITHIN`]).
fn stamps(town: &mut Town, at: &[PlaceAt]) -> Vec<u64> {
    let mut out = vec![0; at.len()];
    for size in Size::ALL {
        let Ok(view) = town.view_for_size(size) else {
            continue;
        };
        for (i, p) in at.iter().enumerate() {
            for k in 0..p.most() {
                if let Ok(end) = p.walk_end_of(k, Stance::Stand) {
                    out[i] = out[i].max(view.map_stamp(p.floor, end, AGAIN_WITHIN));
                }
                if let Ok(d) = p.facing.rotate(p.spot(k)) {
                    let here = Vec3::new(p.point.x + d.x, p.point.y, p.point.z + d.z);
                    out[i] = out[i].max(view.map_stamp(p.floor, here, RISE_WITHIN));
                }
            }
        }
    }
    out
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
        let mut out = PlaceClasses::default();
        let (classes, cannot) = judge(town, kinds, at, at, threads);
        out.classes = classes;
        out.put(town, kinds, at, cannot);
        out
    }

    /// Writes the judged `cannot` of each place of `at`, with its stamp now.
    fn put(
        &mut self,
        town: &mut Town,
        kinds: &[(String, Json)],
        at: &[PlaceAt],
        cannot: Vec<Vec<Size>>,
    ) {
        let by_name: BTreeMap<&str, &Json> = kinds.iter().map(|(k, e)| (k.as_str(), e)).collect();
        let stamped = stamps(town, at);
        for ((p, cannot), stamp) in at.iter().zip(cannot).zip(stamped) {
            let key = (p.thing, p.place.slot);
            self.stamps.insert(key, stamp);
            if cannot.is_empty() {
                self.places.remove(&key);
                continue;
            }
            let slot = slot_name(&town.tree, &by_name, p.thing, p.place.slot)
                .unwrap_or_else(|| p.place.slot.to_string());
            self.places.insert(key, (slot, cannot));
        }
    }

    /// After a god's edit committed and its places were installed (#7688): `now` the world's places, `replaced` the
    /// things whose places the edit registered again (`crate::edit_places`). A place gone is dropped; a place new, of a
    /// replaced thing, or whose walk map stamp changed (the edit cut ground near its walks' ends or its places again,
    /// [`stamps`]) is judged again,
    /// as at the start. Every other place keeps its answer: no ground near it changed. Whether the fact changed.
    pub fn edited(
        &mut self,
        town: &mut Town,
        kinds: &[(String, Json)],
        now: &[PlaceAt],
        replaced: &std::collections::BTreeSet<Id>,
    ) -> bool {
        let before = self.places.clone();
        let here: std::collections::BTreeSet<(Id, u64)> =
            now.iter().map(|p| (p.thing, p.place.slot)).collect();
        self.stamps.retain(|k, _| here.contains(k));
        self.places.retain(|k, _| here.contains(k));
        let stamped = stamps(town, now);
        let again: Vec<PlaceAt> = now
            .iter()
            .zip(stamped)
            .filter(|(p, stamp)| {
                let key = (p.thing, p.place.slot);
                replaced.contains(&p.thing) || self.stamps.get(&key) != Some(stamp)
            })
            .map(|(p, _)| p.clone())
            .collect();
        if !again.is_empty() {
            let (_, cannot) = judge(town, kinds, &again, now, sim::ground::START_THREADS);
            self.put(town, kinds, &again, cannot);
        }
        self.places != before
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

    /// #7681: for each thing of `places`, whether no judged class can take any of its places
    /// ([`crate::no_reach::NoReach::places_none_take`]).
    pub fn none_take(&self, places: &[PlaceAt]) -> BTreeMap<Id, bool> {
        let mut out: BTreeMap<Id, bool> = BTreeMap::new();
        for p in places {
            let none = out.entry(p.thing).or_insert(true);
            *none = *none && self.none_can(p.thing, p.place.slot);
        }
        out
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

/// Whether a form takes `thing`'s slot number `slot` (1-based, in its entry's order) standing: a standing slot by the
/// form runner's own rule ([`skills::form_runner::standing`]). Its entry is among `by_name`, else its creator's kind's
/// own record (`replica::kinds::defined::entry_named`), as its places were registered (`crate::places`).
fn stands_in(
    tree: &replica::tree::Tree,
    by_name: &BTreeMap<&str, &Json>,
    thing: Id,
    slot: u64,
) -> bool {
    let Some(n) = tree.handle(thing).and_then(|h| tree.node(h)) else {
        return false;
    };
    let kind = n.kind().as_str();
    let named = |entry: &Json| {
        let i = usize::try_from(slot.checked_sub(1)?).ok()?;
        let (name, _) = entry.get("slots").and_then(Json::obj)?.get(i)?;
        Some(skills::form_runner::standing(entry, name))
    };
    match by_name.get(import_eden::entry_name(kind, n.fields())) {
        Some(entry) => named(entry),
        None => replica::kinds::defined::entry_named(tree, kind).and_then(|e| named(&e)),
    }
    .unwrap_or(false)
}

/// An id as a client names it: its scope in hex and its counter.
fn id_text(id: Id) -> String {
    format!(
        "{}-{}",
        replica::encode::to_hex(&id.scope().0),
        id.counter()
    )
}

/// The fault counted when judging the fact again after an edit fails (a panic, or its file not written).
pub const FAULT: &str = "place-classes.failed";

/// The fact as a running world keeps and serves it (#7688): where its file is, the entries that name its slots, and
/// whether the file still waits to be written.
pub struct Served {
    pub fact: PlaceClasses,
    pub path: std::path::PathBuf,
    pub kinds: Vec<(String, Json)>,
    /// The fact changed and its file was not written (a write failed): written at the next turn.
    pub dirty: bool,
}

impl Served {
    /// Writes the fact's file whole (a temporary file renamed over it): the gateway may read it at any moment.
    pub fn write(&self) -> std::io::Result<()> {
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, self.fact.to_json().to_json())?;
        std::fs::rename(&tmp, &self.path)
    }

    /// [`PlaceClasses::edited`], and the file written again when the fact changed or a write still waits. Whether it
    /// changed; a write that fails leaves it waiting ([`Served::dirty`]).
    pub fn edited(
        &mut self,
        town: &mut Town,
        now: &[PlaceAt],
        replaced: &std::collections::BTreeSet<Id>,
    ) -> std::io::Result<bool> {
        let changed = self.fact.edited(town, &self.kinds, now, replaced);
        self.dirty |= changed;
        self.retry().unwrap_or(Ok(()))?;
        Ok(changed)
    }

    /// The file written again when a write still waits: `None` when none does.
    pub fn retry(&mut self) -> Option<std::io::Result<()>> {
        if !self.dirty {
            return None;
        }
        let written = self.write();
        self.dirty = written.is_err();
        Some(written)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use replica::effects::{
        Actor, Body as EffectBody, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest,
    };
    use replica::encode::{Value, encode};
    use replica::ids::Scope;
    use replica::pose::{Frame, Pose, Quat, Vec3};
    use replica::world_model::Audience;

    /// `n` zero bytes in base64.
    fn zeros(n: usize) -> String {
        "A".repeat(n / 3 * 4)
            + match n % 3 {
                0 => "",
                1 => "AA==",
                _ => "AAA=",
            }
    }

    /// Flat ground and two walls, each 1 m by 6 m and 2 m high, along z: `a` at the origin, `b` 10 m east.
    fn world() -> import_eden::Import {
        let tiles: Vec<String> = [(-1, -1), (0, -1), (-1, 0), (0, 0)]
            .iter()
            .map(|(x, z)| {
                format!(
                    r#"{{"tx": {x}, "tz": {z}, "heights": "{}", "classes": "{}"}}"#,
                    zeros(17 * 17 * 4),
                    zeros(256)
                )
            })
            .collect();
        let wall = |id: &str, x: i64| {
            format!(
                r#"{{"id": "{id}", "def": "t@1", "ref": "t@1", "parent": null, "pose": [{x}, 0, 0, 0], "world": [{x}, 0, 0, 0], "scale_ppm": 1000000, "solids": [[0, 0, 500, 3000, 0, 0, 2000]]}}"#
            )
        };
        let text = format!(
            r#"{{"format": "souls/import-eden/1", "kinds": [{{"ref": "t@1", "hash": "aa", "name": "core:t", "form": "point"}}],
              "things": [{}, {}], "doors": [],
              "places": [{{"id": "park", "of": "area", "kind": "park", "name": "park", "polygon": [[-16000, -16000], [15999, -16000], [15999, 15999], [-16000, 15999]]}}],
              "bake": {{}}, "byRef": {{"t@1": 1}}, "ground": {{"tileM": 16, "tiles": [{}]}}}}"#,
            wall("a", 0),
            wall("b", 10_000),
            tiles.join(", ")
        );
        import_eden::load(&text).expect("the world loads")
    }

    /// Flat ground, a wall 1 m by 6 m and 2 m high along z at the origin (`a`), a mark with no solids 900 mm east of it
    /// (`s`, a place's own thing, 400 mm off the wall's east face at 500 mm), and 6 m east a platform 500 mm square
    /// and 470 mm high (`p`), whose entries are `eden:t`, `eden:s` and `eden:p`.
    fn by_a_wall() -> import_eden::Import {
        let tiles: Vec<String> = [(-1, -1), (0, -1), (-1, 0), (0, 0)]
            .iter()
            .map(|(x, z)| {
                format!(
                    r#"{{"tx": {x}, "tz": {z}, "heights": "{}", "classes": "{}"}}"#,
                    zeros(17 * 17 * 4),
                    zeros(256)
                )
            })
            .collect();
        let thing = |id: &str, def: &str, x: i64, solids: &str| {
            format!(
                r#"{{"id": "{id}", "def": "{def}", "ref": "{def}", "parent": null, "pose": [{x}, 0, 0, 0], "world": [{x}, 0, 0, 0], "scale_ppm": 1000000, "solids": [{solids}]}}"#
            )
        };
        let text = format!(
            r#"{{"format": "souls/import-eden/1", "kinds": [{{"ref": "t@1", "hash": "aa", "name": "core:t", "form": "point"}}, {{"ref": "s@1", "hash": "bb", "name": "core:s", "form": "point"}}, {{"ref": "p@1", "hash": "cc", "name": "core:p", "form": "point"}}],
              "things": [{}, {}, {}], "doors": [],
              "places": [{{"id": "park", "of": "area", "kind": "park", "name": "park", "polygon": [[-16000, -16000], [15999, -16000], [15999, 15999], [-16000, 15999]]}}],
              "bake": {{}}, "byRef": {{"t@1": 1, "s@1": 1, "p@1": 1}}, "ground": {{"tileM": 16, "tiles": [{}]}}}}"#,
            thing("a", "t@1", 0, "[0, 0, 500, 3000, 0, 0, 2000]"),
            thing("s", "s@1", 900, ""),
            thing("p", "p@1", 6_000, "[0, 0, 250, 250, 0, 0, 470]"),
            tiles.join(", ")
        );
        import_eden::load(&text).expect("the world loads")
    }

    /// The entries of `by_a_wall`'s marks and platforms: one body slot, standing (no posture) or a seat (`sit`).
    fn entries(posture: Option<&str>) -> Vec<(String, Json)> {
        let posture = posture.map_or(String::new(), |p| format!(r#", "posture": "{p}""#));
        ["eden:s", "eden:p"]
            .into_iter()
            .map(|kind| {
                let text = format!(
                    r#"{{"kind": "{kind}", "points": {{"out": {{"role": "stand", "at_mm": [300, 0, 0]}}}},
                       "slots": {{"spot": {{"admits": "body", "at_mm": [0, 0, 0], "stand": "out"{posture}}}}}}}"#
                );
                (
                    kind.to_owned(),
                    replica::rules::json::parse(&text).expect("an entry"),
                )
            })
            .collect()
    }

    /// #8476: a place's classes count only those its body would be let out of again, by the hand-in's own rule. A
    /// standing place by a wall (a band leader's), its slot 400 mm off the wall's face and its stand point 300 mm
    /// out from it, clear of the wall for every class: every class walks to its stand point (as a seat there, the
    /// fact lists none: a seated body's rise point on its exit is its way out), but only a class whose clearance
    /// (its radius and the ground's margin) fits in 400 mm (small, standard) steps out of it standing; a medium or large body would stand in the
    /// wall's clearance, with no way out along its step and no climb out, and its hand-in is refused
    /// `place-no-stand-point`. A raised standing place, on its platform's top, lets every class out (its step passes
    /// over its own box), so none is listed. Each class's answer is the walk's and the hand-in's rule together.
    #[test]
    fn a_standing_place_lists_the_classes_it_would_not_let_out() {
        let im = by_a_wall();
        let (ground, s, p) = (im.nodes["ground"], im.nodes["s"], im.nodes["p"]);
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let next = im.tree.to_state().next;
        let doors = sim::links::Doors::new(header, im.rules, next);
        let mut town = Town::new(im.tree, ground, doors).unwrap();
        town.prepare_classes([Size::Small, Size::Medium, Size::Large])
            .unwrap();
        let place = |thing: Id, point: Vec3, height: i64, stand: [i64; 2]| PlaceAt {
            thing,
            place: replica::moves::Place {
                slot: 1,
                height,
                stand,
            },
            point,
            facing: Quat::IDENTITY,
            floor: ground,
            more: Vec::new(),
            turns: Vec::new(),
        };
        let now = [
            place(s, Vec3::new(900_000, 0, 0), 0, [300_000, 0]),
            place(p, Vec3::new(6_000_000, 470_000, 0), 470_000, [0, 489_000]),
        ];
        // As seats: every class walks there and is let out on its exit, so this is the walk's answer alone.
        let seated = PlaceClasses::of(&mut town, &entries(Some("sit")), &now);
        assert_eq!(seated.counts().0, 0, "listed for no class taken seated");
        let standing = PlaceClasses::of(&mut town, &entries(None), &now);
        let by = |fact: &PlaceClasses, thing: Id| -> Vec<&str> {
            Size::ALL
                .into_iter()
                .filter(|&z| fact.cannot(thing, 1, z))
                .map(Size::name)
                .collect()
        };
        assert_eq!(
            by(&standing, s),
            ["medium", "large"],
            "too large to step out"
        );
        assert_eq!(
            by(&standing, p),
            Vec::<&str>::new(),
            "every class steps down"
        );
        // Each class's answer is the hand-in's own: walked to, and let out by `rises_out` in the place's stance.
        let kinds = entries(None);
        let fact = PlaceClasses::of(&mut town, &kinds, &now);
        let es = super::hand_ins(&town, &kinds, &now, &now);
        for (p, e) in now.iter().zip(&es) {
            assert_eq!(e.stance, Stance::Stand);
            for size in [Size::Standard, Size::Small, Size::Medium, Size::Large] {
                let out = super::rises_out(&town, p, 0, e, size);
                let walked = !seated.cannot(p.thing, 1, size);
                assert_eq!(
                    fact.cannot(p.thing, 1, size),
                    !(walked && out),
                    "{} at {:?}",
                    size.name(),
                    p.point
                );
            }
        }
    }

    /// The part a creator's move of `thing` by `dx` mm east commits.
    fn moved(t: &Town, thing: Id, dx: i64) -> Part {
        let n = t.tree.node(t.tree.handle(thing).unwrap()).unwrap();
        let place = n.place().unwrap();
        let from = Frame {
            node: n.parent().unwrap(),
            slot: n.slot(),
        };
        let pose = Pose {
            frame: from,
            position: Vec3::new(
                place.position.x + dx * 1000,
                place.position.y,
                place.position.z,
            ),
            orientation: place.orientation,
            support: place.support,
        };
        let id = |n: u64| Id::new(Scope([0x7a; 16]), n).unwrap();
        let effect = Effect {
            envelope: Envelope {
                sequence: t.doors.next,
                at: 0,
                cause: Cause::Intent(id(1)),
                actor: Actor::Creator(id(2)),
                audience: Audience::Everyone,
                node: thing,
            },
            body: EffectBody::Changes(vec![ChangeRec {
                change: Change::Reparent {
                    node: thing,
                    from,
                    pose,
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        };
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(t.doors.header.hash().to_bytes())),
            (2, Value::Array(vec![effect.to_value()])),
        ])))
        .unwrap();
        Part::read(&bytes).unwrap()
    }

    /// The edit cut where it touched and installed, as the running world does.
    fn edit(town: &mut Town, thing: Id, dx: i64) {
        let p = moved(town, thing, dx);
        let mut base = town.tree.frozen();
        let (header, versions, basis) = (
            town.doors.header.clone(),
            town.versions.clone(),
            town.basis(),
        );
        let r = Town::rebuild_on(&mut base, &header, town.ground, &versions, &basis, &p)
            .expect("rebuilt");
        town.install(r, &p)
            .unwrap_or_else(|e| panic!("{}: {}", e.name, e.detail));
    }

    /// #7688: a god's edit that moves a wall beside a place, leaving a gap a standard body stands in and a large one
    /// does not, lists the place as one a large body cannot take; the edit that moves it away unlists it. Neither
    /// edit touches the place's own thing: the place is judged again because the walk map near it was cut again.
    /// After each edit the fact is the one a start judging the world afresh would publish.
    #[test]
    fn an_edit_beside_a_place_lists_it_and_one_that_frees_it_unlists_it() {
        let im = world();
        let (ground, b) = (im.nodes["ground"], im.nodes["b"]);
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let next = im.tree.to_state().next;
        let doors = sim::links::Doors::new(header, im.rules, next);
        let mut town = Town::new(im.tree, ground, doors).unwrap();
        town.prepare_classes([Size::Large]).unwrap();
        // A place on the open ground 600 mm east of wall a's east face (x 500 mm): its stand point is its point. Clear
        // of the wall's clearance for every class judged (#8476: a seat in a large body's clearance of the wall lets
        // no large body out again, so it is listed whatever wall b does).
        let thing = Id::new(Scope([0x7b; 16]), 1).unwrap();
        let place = PlaceAt {
            thing,
            place: replica::moves::Place {
                slot: 1,
                height: 0,
                stand: [0, 0],
            },
            point: Vec3::new(1_100_000, 0, 0),
            facing: Quat::IDENTITY,
            floor: ground,
            more: Vec::new(),
            turns: Vec::new(),
        };
        let now = [place];
        let none = std::collections::BTreeSet::new();
        let mut fact = PlaceClasses::of(&mut town, &[], &now);
        assert!(
            !fact.cannot(thing, 1, Size::Large),
            "wall b is 10 m away: a large body stands by the place"
        );
        let fresh = |town: &mut Town| PlaceClasses::of(town, &[], &now).to_json().to_json();
        // Wall b moved to x 2000 mm: its west face at 1500 mm leaves a gap of 1000 mm, the place 400 mm from it.
        edit(&mut town, b, -8_000);
        assert!(fact.edited(&mut town, &[], &now, &none), "the fact changed");
        assert!(
            fact.cannot(thing, 1, Size::Large),
            "a large body cannot take the place in the gap"
        );
        assert!(
            !fact.cannot(thing, 1, Size::Standard),
            "a standard body stands in the gap"
        );
        assert_eq!(
            fact.to_json().to_json(),
            fresh(&mut town),
            "as a start would judge it"
        );
        // Moved back: the place is free again, and unlisted.
        edit(&mut town, b, 8_000);
        assert!(fact.edited(&mut town, &[], &now, &none), "the fact changed");
        assert!(
            !fact.cannot(thing, 1, Size::Large),
            "a large body stands by the place again"
        );
        assert_eq!(fact.counts().0, 0, "no place is listed");
        assert_eq!(
            fact.to_json().to_json(),
            fresh(&mut town),
            "as a start would judge it"
        );
        // An edit farther off (wall b another 4 m east) leaves the fact as it was.
        edit(&mut town, b, 4_000);
        assert!(!fact.edited(&mut town, &[], &now, &none), "nothing changed");
    }

    /// #8492: a seat of several places is unable for a class only when none of its places takes it. A standing seat
    /// of two places: place 0 by wall a, in a medium or large body's clearance of it (as in the test above), place 1
    /// 6.5 m along it, past the wall's end, open. Every class walks to place 1 and steps out of it, so no class is
    /// listed, though place 0 alone would list medium and large.
    #[test]
    fn a_seat_whose_first_place_is_boxed_in_and_next_open_lists_no_class() {
        let im = by_a_wall();
        let (ground, s) = (im.nodes["ground"], im.nodes["s"]);
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let next = im.tree.to_state().next;
        let doors = sim::links::Doors::new(header, im.rules, next);
        let mut town = Town::new(im.tree, ground, doors).unwrap();
        town.prepare_classes([Size::Small, Size::Medium, Size::Large])
            .unwrap();
        let place = |more: Vec<Vec3>| PlaceAt {
            thing: s,
            place: replica::moves::Place {
                slot: 1,
                height: 0,
                stand: [300_000, 0],
            },
            point: Vec3::new(900_000, 0, 0),
            facing: Quat::IDENTITY,
            floor: ground,
            more,
            turns: Vec::new(),
        };
        let kinds = entries(None);
        let one = [place(Vec::new())];
        let alone = PlaceClasses::of(&mut town, &kinds, &one);
        assert!(alone.cannot(s, 1, Size::Medium) && alone.cannot(s, 1, Size::Large));
        let two = [place(vec![Vec3::new(0, 0, 6_500_000)])];
        let fact = PlaceClasses::of(&mut town, &kinds, &two);
        assert_eq!(
            fact.counts().0,
            0,
            "listed for no class: place 1 takes every one"
        );
        // Each place by the hand-in's own rule: place 0 lets no medium body out, place 1 does.
        let e = &super::hand_ins(&town, &kinds, &two, &two)[0];
        assert!(!super::rises_out(&town, &two[0], 0, e, Size::Medium));
        assert!(super::rises_out(&town, &two[0], 1, e, Size::Medium));
        // The same on one thread as on many.
        let on_one = PlaceClasses::of_on(&mut town, &kinds, &two, 1);
        assert_eq!(on_one.to_json().to_json(), fact.to_json().to_json());
        // The world sends a body where the fact says (#8492 review): the hand-in's predicate (`Slots::takes`, which
        // picks its place) agrees with the fact's rule place by place, for every class, and a medium walker joining
        // the empty seat is aimed at place 1, not place 0, where its hand-in would be refused.
        let mut slots = sim::slots::Slots::new();
        slots.add(two[0].clone()).expect("a place");
        let body = Id::new(Scope([0x7c; 16]), 1).unwrap();
        for size in [Size::Small, Size::Medium, Size::Large] {
            let build = Build {
                size,
                ..Build::STANDARD
            };
            for k in 0..2 {
                assert_eq!(
                    slots.takes(&town, &two[0], k, Stance::Stand, body, build),
                    super::rises_out(&town, &two[0], k, e, size),
                    "{} at place {k}",
                    size.name()
                );
            }
        }
        let medium = Build {
            size: Size::Medium,
            ..Build::STANDARD
        };
        let skip =
            |k: u32, walker: Id| !slots.takes(&town, &two[0], k, Stance::Stand, walker, medium);
        let aimed = crate::acts::aim_places(
            &mut BTreeMap::new(),
            (s, 1),
            &[(body, 0)],
            &slots.free_places(s, 1),
            &skip,
        );
        assert_eq!(aimed, vec![((body, 0), 1)], "aimed at place 1");
    }

    /// Flat ground 32 m square, the mark `s` at (8 m, 8 m) and wall `a` 400 mm west of it (as in `by_a_wall`); wall
    /// `b`, 1 m by 4 m, at (23.1 m, 20 m).
    fn two_walls() -> import_eden::Import {
        let tiles: Vec<String> = [(0, 0), (1, 0), (0, 1), (1, 1)]
            .iter()
            .map(|(x, z)| {
                format!(
                    r#"{{"tx": {x}, "tz": {z}, "heights": "{}", "classes": "{}"}}"#,
                    zeros(17 * 17 * 4),
                    zeros(256)
                )
            })
            .collect();
        let thing = |id: &str, def: &str, x: i64, z: i64, solids: &str| {
            format!(
                r#"{{"id": "{id}", "def": "{def}", "ref": "{def}", "parent": null, "pose": [{x}, 0, {z}, 0], "world": [{x}, 0, {z}, 0], "scale_ppm": 1000000, "solids": [{solids}]}}"#
            )
        };
        let text = format!(
            r#"{{"format": "souls/import-eden/1", "kinds": [{{"ref": "t@1", "hash": "aa", "name": "core:t", "form": "point"}}, {{"ref": "s@1", "hash": "bb", "name": "core:s", "form": "point"}}],
              "things": [{}, {}, {}], "doors": [],
              "places": [{{"id": "park", "of": "area", "kind": "park", "name": "park", "polygon": [[0, 0], [31999, 0], [31999, 31999], [0, 31999]]}}],
              "bake": {{}}, "byRef": {{"t@1": 1, "s@1": 1}}, "ground": {{"tileM": 16, "tiles": [{}]}}}}"#,
            thing("a", "t@1", 7_100, 8_000, "[0, 0, 500, 3000, 0, 0, 2000]"),
            thing("s", "s@1", 8_000, 8_000, ""),
            thing("b", "t@1", 23_100, 20_000, "[0, 0, 500, 2000, 0, 0, 2000]"),
            tiles.join(", ")
        );
        import_eden::load(&text).expect("the world loads")
    }

    /// #8492: an edit far past 3 m of a seat's walk end that changes the rise of another of its places judges it again.
    /// The standing seat of `two_walls`: place 0 at `s`, boxed in by wall a for a medium or large body, and place 1
    /// 12 m north, open, so no class is listed. Wall b moved 16 m west boxes place 1 in as wall a boxes place 0, none
    /// of it within 3 m of the seat's walk end (place 0's stand point): the seat is judged again and lists medium and
    /// large, as a start would; moved back, it lists none.
    #[test]
    fn an_edit_far_from_the_walk_end_that_boxes_in_another_place_judges_the_seat_again() {
        let im = two_walls();
        let (ground, s, b) = (im.nodes["ground"], im.nodes["s"], im.nodes["b"]);
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let next = im.tree.to_state().next;
        let doors = sim::links::Doors::new(header, im.rules, next);
        let mut town = Town::new(im.tree, ground, doors).unwrap();
        town.prepare_classes([Size::Small, Size::Medium, Size::Large])
            .unwrap();
        let place = PlaceAt {
            thing: s,
            place: replica::moves::Place {
                slot: 1,
                height: 0,
                stand: [300_000, 0],
            },
            point: Vec3::new(8_000_000, 0, 8_000_000),
            facing: Quat::IDENTITY,
            floor: ground,
            more: vec![Vec3::new(0, 0, 12_000_000)],
            turns: Vec::new(),
        };
        let kinds = entries(None);
        let now = [place];
        let none = BTreeSet::new();
        let mut fact = PlaceClasses::of(&mut town, &kinds, &now);
        assert_eq!(fact.counts().0, 0, "place 1 takes every class");
        let fresh = |town: &mut Town| PlaceClasses::of(town, &kinds, &now).to_json().to_json();
        edit(&mut town, b, -16_000);
        assert!(fact.edited(&mut town, &kinds, &now, &none), "judged again");
        let unable: Vec<&str> = Size::ALL
            .into_iter()
            .filter(|&z| fact.cannot(s, 1, z))
            .map(Size::name)
            .collect();
        assert_eq!(unable, ["medium", "large"], "both places boxed in");
        assert_eq!(
            fact.to_json().to_json(),
            fresh(&mut town),
            "as a start would judge it"
        );
        edit(&mut town, b, 16_000);
        assert!(fact.edited(&mut town, &kinds, &now, &none), "judged again");
        assert_eq!(fact.counts().0, 0, "place 1 open again");
    }
}
