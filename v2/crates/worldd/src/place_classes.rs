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
//! - **After a god's edit or its undo** (#7688): when it commits, the clock hands the world's places and the things it
//!   touched to the edit checker's thread (`crate::answers`), which judges again, on its own copy of the town with the
//!   edit installed, the places of those things (made, moved, removed: `crate::edit_places`) and every place whose walk
//!   map changed near its walk end (ground within [`AGAIN_WITHIN`] of it cut again, by each class's map's stamp,
//!   `sim::routes::Map::stamp`), and writes the file again when the fact changed ([`Served::edited`]); the gateway
//!   serves the new one at its next read. Never on the clock: a building moved cuts its ground whole, and every place
//!   on it is judged again. A panic or a failed write is counted as the fault [`FAULT`] and never stops the clock; a
//!   write that failed is tried again at the checker's next turn ([`Served::retry`]).
//! - **Limits.** A kind defined since has no slot names here: its slots are named by number. Where only a building is
//!   read again (its ground not cut whole), its floors take new versions but the open ground's doorway passages near
//!   it are judged by the stamps of the squares round them, which may not change. A Soul's set-down and an
//!   assembly's parts change the ground without a god's edit, and do not have the fact judged again until the next
//!   start or edit near them.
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

/// How near a place's walk end an edit's change of the walk map has it judged again, µm (#7688): beyond any class's
/// sit reach and its body's radius, so ground that could hold or block its walk's end lies within it.
pub const AGAIN_WITHIN: i64 = 3_000_000;

/// The classes that cannot take each place, for the places some judged class cannot take, and each place's walk map
/// stamp when it was judged (#7688).
#[derive(Clone, Debug, Default)]
pub struct PlaceClasses {
    /// The classes judged: every class the town has a walk map for.
    classes: Vec<Size>,
    /// By place (thing, slot number): its slot's name and the judged classes that cannot take it, never empty.
    places: BTreeMap<(Id, u64), (String, Vec<Size>)>,
    /// By place: the newest walk map version near its walk end, of every class's map, when it was judged.
    stamps: BTreeMap<(Id, u64), u64>,
}

/// Each class `town` has a walk map for, and for each place of `at` the classes of those that cannot take it, on at
/// most `threads` threads.
fn judge(town: &mut Town, at: &[PlaceAt], threads: usize) -> (Vec<Size>, Vec<Vec<Size>>) {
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
    (classes, cannot)
}

/// Each place's walk map stamp: the newest version near its walk end ([`AGAIN_WITHIN`]) of every class's map.
fn stamps(town: &mut Town, at: &[PlaceAt]) -> Vec<u64> {
    let mut out = vec![0; at.len()];
    for size in Size::ALL {
        let Ok(view) = town.view_for_size(size) else {
            continue;
        };
        for (k, p) in at.iter().enumerate() {
            if let Ok(end) = p.walk_end() {
                out[k] = out[k].max(view.map_stamp(p.floor, end, AGAIN_WITHIN));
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
        let (classes, cannot) = judge(town, at, threads);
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
    /// replaced thing, or whose walk map stamp changed (the edit cut ground near its walk end again) is judged again,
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
            let (_, cannot) = judge(town, &again, sim::ground::START_THREADS);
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
        // A place on the open ground 400 mm east of wall a's east face (x 500 mm): its stand point is its point.
        let thing = Id::new(Scope([0x7b; 16]), 1).unwrap();
        let place = PlaceAt {
            thing,
            place: replica::moves::Place {
                slot: 1,
                height: 0,
                stand: [0, 0],
            },
            point: Vec3::new(900_000, 0, 0),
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
        // Wall b moved to x 1800 mm: its west face at 1300 mm leaves a gap of 800 mm, the place in its middle.
        edit(&mut town, b, -8_200);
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
        edit(&mut town, b, 8_200);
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
}
