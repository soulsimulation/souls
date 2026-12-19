//! G1f: declared places prepared on the edit checker's copy. The clock only remaps minted ids and applies deltas.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use replica::apply::Replica;
use replica::edit::{Op, Ref, Refused};
use replica::ids::{Id, Minter};
use replica::pose::{Quat, Vec3};
use replica::rules::json::Value as Json;
use replica::tree::Tree;
use replica::world_model::plain;
use sim::edit::Planned;
use sim::ground::scene::FLOOR;
use sim::slots::{PlaceAt, Slots};

/// #7820 A4: a god edit that places or moves a seat whose stand point lies in a doorway's or a stair's clearance and
/// has no legal walk endpoint within reach of its final installed stand point.
pub const PLACE_IN_PASSAGE: &str = "edit.place-in-passage";

/// #8544: a god edit that covers a free place's stand point, or cuts it off from the open ground, so no Soul could walk
/// there to take the place (a notice on a game table's second player's stand point left that side to nobody).
pub const FREE_PLACE_BLOCKED: &str = "edit.free-place-blocked";

/// The shortest reach of a move that reaches a seat with the body ([`replica::moves::Effector::Body`]) in `library`, µm:
/// the actor-to-stand distance [`Projection::passages`] permits; the largest allowed reach when none does.
pub fn seat_reach(library: &[replica::moves::Move]) -> i64 {
    library
        .iter()
        .filter(|m| m.effector == replica::moves::Effector::Body)
        .map(|m| m.reach)
        .min()
        .unwrap_or(replica::moves::REACH_MOST)
}

/// Micrometres as metres to the centimetre.
fn metres(v: i64) -> String {
    let sign = if v < 0 { "-" } else { "" };
    let a = v.unsigned_abs();
    format!("{sign}{}.{:02}", a / 1_000_000, a % 1_000_000 / 10_000)
}

/// One affected thing: its places, each with its floor, its own boxes (E11d), the runs of those that move with
/// their cabins (N14), and what its trip's end sets back when it is a ride that flies a loop from its stop (a balloon:
/// its seats do not move, the thing does), and each of its places' line of holds (#7373) and that line's grips (#7525).
type Delta = (
    Ref,
    Vec<(PlaceAt, Ref)>,
    sim::slots::Footprint,
    Vec<sim::courses::rides::SeatRun>,
    Vec<(u64, replica::encode::Value)>,
    Vec<(u64, Vec<Vec3>, Vec<Vec3>)>,
);

/// Each affected thing's places, boxes and runs (N14: a god edit that moves a ride, or what it stands on, registers its
/// runs again and the world writes its courses again), and the refreshed boxes of each thing above an edited one (E11d:
/// a box placed, moved or removed under a seat's thing changes what a climb out of it may pass over).
///
/// And the free places near the edit (#8544): the planned guard, and each thing near the boxes it newly stands that the
/// edit does not itself register again, with its kind's plain name; [`Projection::check`] judges their stand points.
pub struct Projection(Vec<Delta>, Vec<(Id, sim::slots::Footprint)>, Option<Near>);

/// The planned guard, and each thing near the edit with its kind in words (#8544).
type Near = (Arc<sim::edit::safety::Guard>, Vec<(Id, String)>);

fn subtree(tree: &Tree, id: Id, out: &mut BTreeSet<Id>) {
    let mut next: Vec<_> = tree.handle(id).into_iter().collect();
    while let Some(h) = next.pop() {
        if let Some(n) = tree.node(h) {
            out.insert(n.id());
        }
        next.extend(tree.children(h).unwrap_or(&[]).iter().copied());
    }
}

fn on_floor(
    tree: &Tree,
    ground: Option<Id>,
    mut node: Id,
    mut at: Vec3,
) -> Option<(Id, Vec3, Quat)> {
    let mut turn = Quat::IDENTITY;
    for _ in 0..64 {
        let n = tree.node(tree.handle(node)?)?;
        if Some(node) == ground || plain(n.kind().as_str()) == FLOOR {
            return Some((node, at, turn));
        }
        let p = n.place()?;
        at = p.position.plus(p.orientation.rotate(at).ok()?).ok()?;
        turn = p.orientation.then(turn).ok()?;
        node = n.parent()?;
    }
    None
}

/// The entry a thing of `kind` with `fields` reads its places from: the one it names in field 27 (a Mars seat borrows
/// `eden:chair`), else its kind's, so a moved seat keeps its places as start-up gave them, at its own slots. A
/// creator's kind (#6877), defined in `tree`, gives its record's, as start-up reads it ([`crate::places::register`]).
fn entry_of<'a>(
    tree: &Tree,
    entries: &'a Json,
    kind: &str,
    fields: &BTreeMap<u64, replica::encode::Value>,
) -> Option<std::borrow::Cow<'a, Json>> {
    use std::borrow::Cow;
    match entries.get(import_eden::entry_name(kind, fields)) {
        Some(entry) => Some(Cow::Borrowed(entry)),
        None => replica::kinds::defined::entry_named(tree, kind).map(Cow::Owned),
    }
}

/// Slot `slot` of `thing` in the thing's own axes, as the entry it reads its places from gives it: the point a body is
/// held at there, whether or not the thing itself lists one (#8827), and the one it gets on and off at. None for a slot
/// that holds no body.
pub fn point_of(tree: &Tree, entries: &Json, thing: Id, slot: u64) -> Option<sim::setdown::Given> {
    let n = tree.node(tree.handle(thing)?)?;
    let (kind, fields) = (n.kind().as_str(), n.fields());
    let entry = entry_of(tree, entries, kind, fields)?.into_owned();
    let name = import_eden::entry_name(kind, fields).to_owned();
    import_eden::body_slots_of(thing, kind, fields, &[(name, entry)])
        .into_iter()
        .find(|s| s.slot == slot)
        .map(|s| sim::setdown::Given {
            at: s.at,
            stand: s.stand,
        })
}

/// Each place's slot with its line of holds and its grips ([`declared`]).
type Lines = Vec<(u64, Vec<Vec3>, Vec<Vec3>)>;

/// The places `thing` (of `kind`, with `fields`) declares by `entry`, each where it is now on the floor above the
/// thing in `tree` (its point, its facing and that floor), with the thing's own boxes on that floor (E11d) and each
/// place's line of holds and grips. A place under no floor is left out. The one reading of a thing's pose into its
/// places: a creator's edit ([`Projection::prepare`]) and an ordinary move ([`follow`]) both ask it.
fn declared(
    tree: &Tree,
    ground: Option<Id>,
    thing: Id,
    kind: &str,
    fields: &BTreeMap<u64, replica::encode::Value>,
    entry: &Json,
) -> (Vec<PlaceAt>, sim::slots::Footprint, Lines) {
    let entry_kind = import_eden::entry_name(kind, fields);
    let slots = import_eden::body_slots_of(
        thing,
        kind,
        fields,
        &[(entry_kind.to_owned(), entry.clone())],
    );
    let (mut places, mut own, mut holds) = (Vec::new(), Vec::new(), Vec::new());
    for slot in slots {
        let Some((floor, point, facing)) = on_floor(tree, ground, thing, slot.at) else {
            continue;
        };
        if own.is_empty() {
            own = crate::places::footprint(tree, thing, floor);
        }
        holds.push((slot.slot, slot.holds.clone(), slot.grips.clone()));
        places.push(PlaceAt {
            turns: slot.turns,
            thing,
            place: replica::moves::Place {
                slot: slot.slot,
                height: slot.at.y.max(0),
                stand: [slot.stand.x - slot.at.x, slot.stand.z - slot.at.z],
            },
            point,
            facing,
            floor,
            more: slot.more,
        });
    }
    (places, own, holds)
}

/// Whether `thing` rests under a floor in `tree` (`true`) or is carried (`false`): it, or a node between it and the floor
/// it is over, is in a slot with no point (`sim::ground::scene::carried`: a hand's, a crew's frame's). A thing in a slot
/// that has a point (on a shelf, parked in a stand, seated in an assembly) rests there with what holds it (#8726), as
/// start-up and a creator's edit read it. `None` under no floor.
fn rests(tree: &Tree, ground: Id, mut node: Id) -> Option<bool> {
    for _ in 0..64 {
        let h = tree.handle(node)?;
        let n = tree.node(h)?;
        if node == ground || plain(n.kind().as_str()) == FLOOR {
            return Some(true);
        }
        if sim::ground::scene::carried(tree, h) {
            return Some(false);
        }
        n.place()?;
        node = n.parent()?;
    }
    None
}

/// #8726: takes back the places of every thing carried in `tree` as the world opens, as the move that took it up did
/// while the world ran, so a world opened again offers the same places.
pub fn withhold_carried(slots: &mut Slots, tree: &Tree, ground: Id) {
    let things: BTreeSet<Id> = slots.every_place().map(|p| p.thing).collect();
    for thing in things {
        slots.withhold(thing, rests(tree, ground, thing) == Some(false));
    }
}

/// The places of things moved by ordinary acts follow them (#8385): each of `moved` that has places registered and
/// now rests under a floor in `tree` (the live tree, after the commit that set it down) has them registered again
/// from its pose there, read and installed as a creator's move of it is ([`Projection::prepare`] and
/// [`Projection::install`]: [`declared`], then each stand point moved where a body can stand,
/// `places::stand_clear`), with its own boxes and its lines of holds. So a sit, a rise, a join and a walk to it use
/// the floor, point and facing it has now, never where it stood before.
///
/// What rests on a moved thing moved with it, so each node under one of `moved` is asked too.
///
/// #8726: a thing carried (in a hand, on a crew's frame) offers no place until it is set down ([`Slots::withhold`]).
/// One a body is on its way into or out of, or climbs down, is left as it is and read again by a later call, moved
/// again or not ([`Slots::read_again`]). Left as they are too: one that moves on a course or whose seats run with
/// their cabin (a creator's edit registers its runs; [`Slots::follow`] passes both over), and one whose entry now
/// places none of its slots under a floor. Returns the things registered again.
pub fn follow(
    slots: &mut Slots,
    town: &mut sim::walk::town::Town,
    c: &sim::controller::Controller,
    tree: &Tree,
    entries: &Json,
    moved: &BTreeSet<Id>,
) -> BTreeSet<Id> {
    // What rests on a moved thing moved with it: every node under each, with its own places.
    let mut all: BTreeSet<Id> = slots.read_again(c).into_iter().collect();
    for &node in moved {
        subtree(tree, node, &mut all);
    }
    read_where_they_rest(slots, town, c, tree, entries, all)
}

/// Each of `things` that has places and rests under a floor has them registered again where it rests ([`follow`]).
/// Returns those registered again.
fn read_where_they_rest(
    slots: &mut Slots,
    town: &mut sim::walk::town::Town,
    c: &sim::controller::Controller,
    tree: &Tree,
    entries: &Json,
    things: BTreeSet<Id>,
) -> BTreeSet<Id> {
    let ground = Some(town.ground);
    let mut done = BTreeSet::new();
    let mut buildings = None;
    for thing in things {
        if slots.place(thing).is_none() {
            continue;
        }
        let rests = rests(tree, town.ground, thing);
        slots.withhold(thing, rests == Some(false));
        if rests != Some(true) {
            continue;
        }
        if slots.climbing_on(c, thing).is_some() {
            slots.moved_in_use(thing);
            continue;
        }
        let Some(n) = tree.handle(thing).and_then(|h| tree.node(h)) else {
            continue;
        };
        let (kind, fields) = (n.kind().as_str(), n.fields());
        let Some(entry) = entry_of(tree, entries, kind, fields) else {
            continue;
        };
        let (mut places, own, holds) = declared(tree, ground, thing, kind, fields, entry.as_ref());
        if places.is_empty() {
            continue;
        }
        let buildings = buildings.get_or_insert_with(|| town.buildings.clone());
        let on = town.ground;
        let view = town.view();
        for p in &mut places {
            let floor_y = p.point.y - p.place.height;
            crate::places::stand_clear(&view, buildings, on, p, floor_y);
        }
        if !slots.follow(thing, places) {
            continue;
        }
        slots.footprint(thing, own);
        for (slot, line, grips) in holds {
            slots.set_holds(thing, slot, line);
            slots.set_grips(thing, slot, grips);
        }
        done.insert(thing);
    }
    done
}

/// #8794: which places somebody can stand at to take them ([`crate::places::ground_at`]), told to `slots`
/// ([`Slots::set_ground`]): of every thing with `every` (the world's first tick), else of `things` (moved or edited
/// since) and of the places by ground the town cut again since the last call (`Town::take_recut`: where an obstacle
/// left and where it came to, whatever moved it), found by that ground ([`Slots::on_ground`]).
///
/// A place by changed ground that nobody can stand at, or could not before, has its thing's places read again first, as
/// a start reads them, so it is taken from wherever it now can be; one that still has its ground costs its lookups
/// alone. Clear ground to board a place from is looked for at a start only ([`crate::places::register`]), so one with a
/// boarding reach keeps its stand point and is offered or not as it was, until somebody can stand there. Nothing here is
/// stored: a start works the same out from the same ground. Returns the things registered again or no longer offered as
/// they were.
pub fn judge_ground(
    slots: &mut Slots,
    town: &mut sim::walk::town::Town,
    c: &sim::controller::Controller,
    tree: &Tree,
    entries: &Json,
    things: &BTreeSet<Id>,
    every: bool,
) -> BTreeSet<Id> {
    use crate::places::{Ground, ground_at};
    let cut = town.take_recut();
    let mut judge: BTreeSet<(Id, u64)> = BTreeSet::new();
    let mut out = BTreeSet::new();
    if every {
        judge.extend(slots.every_place().map(|p| (p.thing, p.place.slot)));
    } else {
        let of = |t: &Id| {
            let t = *t;
            slots.places_of(t).map(move |p| (t, p.place.slot))
        };
        judge.extend(things.iter().flat_map(of));
        let mut again = BTreeSet::new();
        for key in slots.on_ground(town.ground, &cut) {
            let (thing, slot) = key;
            judge.insert(key);
            if things.contains(&thing) || slots.withheld(thing) || slots.moves(thing) {
                continue;
            }
            let Some(at) = slots.place_in(thing, slot).cloned() else {
                continue;
            };
            if (slots.no_ground(thing, slot) || ground_at(town, &at) == Ground::Nothing)
                && !boards(tree, entries, thing, None)
            {
                again.insert(thing);
            }
        }
        out = read_where_they_rest(slots, town, c, tree, entries, again);
        judge.extend(out.iter().flat_map(|t| {
            let t = *t;
            slots.places_of(t).map(move |p| (t, p.place.slot))
        }));
    }
    for (thing, slot) in judge {
        let Some(at) = slots.place_in(thing, slot).cloned() else {
            continue;
        };
        let some = match ground_at(town, &at) {
            Ground::Found | Ground::Unknown => true,
            // Not looked at for a boarding: it stays as it was.
            Ground::Nothing if !every && boards(tree, entries, thing, Some(slot)) => continue,
            Ground::Nothing => false,
        };
        if slots.set_ground(thing, slot, some) {
            out.insert(thing);
        }
    }
    out
}

/// Whether `thing`'s place in `slot` (with none, any place of it) has a boarding reach by its entry (#8794).
fn boards(tree: &Tree, entries: &Json, thing: Id, slot: Option<u64>) -> bool {
    let Some(n) = tree.handle(thing).and_then(|h| tree.node(h)) else {
        return false;
    };
    let (kind, fields) = (n.kind().as_str(), n.fields());
    entry_of(tree, entries, kind, fields).is_some_and(|entry| {
        let named = import_eden::entry_name(kind, fields).to_owned();
        import_eden::body_slots_of(thing, kind, fields, &[(named, entry.into_owned())])
            .iter()
            .any(|s| s.board > 0 && slot.is_none_or(|n| n == s.slot))
    })
}

impl Projection {
    /// Only changed subtrees are visited. Canonical slot parsing sees one affected thing, never the whole world.
    pub fn prepare(
        copy: &Replica,
        plan: &Planned,
        entries: &Json,
        mut minter: Minter,
    ) -> Result<(Self, Arc<replica::effects::Part>), Refused> {
        sim::commit::off_clock();
        let mut preview = copy.frozen();
        let committed = sim::edit::commit(&mut preview, &mut minter, plan, &[], 0)?;
        let named = |id| {
            committed
                .names
                .iter()
                .find(|(_, v)| **v == id)
                .map_or(Ref::Node(id), |(n, _)| Ref::New(*n))
        };
        let mut affected = BTreeSet::new();
        let mut edited = Vec::new();
        for op in &plan.checked.edit.ops {
            let id = match op {
                Op::Place { name, .. } => committed.names[name],
                Op::Move { node, .. } | Op::Remove { node } => match node {
                    Ref::Node(id) => *id,
                    Ref::New(n) => committed.names[n],
                },
                // These do not change immutable declared slots or ancestor poses.
                Op::Set { .. } | Op::Rows { .. } | Op::Doorway { .. } | Op::Link { .. } => continue,
            };
            subtree(copy.tree(), id, &mut affected);
            subtree(preview.tree(), id, &mut affected);
            edited.push(id);
        }
        let ground = crate::buildsafe::open_ground(&preview);
        let mut above = BTreeSet::new();
        for id in edited {
            for tree in [copy.tree(), preview.tree()] {
                let mut at = tree
                    .handle(id)
                    .and_then(|h| tree.node(h))
                    .and_then(|n| n.parent());
                while let Some(a) = at.filter(|a| Some(*a) != ground) {
                    above.insert(a);
                    at = tree
                        .handle(a)
                        .and_then(|h| tree.node(h))
                        .and_then(|n| n.parent());
                }
            }
        }
        let refresh = above
            .into_iter()
            .filter(|a| !affected.contains(a))
            .filter_map(|a| {
                let (floor, ..) = on_floor(preview.tree(), ground, a, Vec3::ZERO)?;
                (floor != a).then(|| (a, crate::places::footprint(preview.tree(), a, floor)))
            })
            .collect();
        // #8544: the things near what the edit newly stands, whose free places' stand points the commit tick judges.
        let guard = plan.guard();
        let near: Vec<(Id, String)> = guard
            .near()
            .filter(|t| !affected.contains(t))
            .filter_map(|t| {
                let n = copy.tree().handle(t).and_then(|h| copy.tree().node(h))?;
                // Its kind in words: `eden:chess_table@3` as `chess table`.
                let kind = plain(n.kind().as_str());
                let kind = kind.rsplit(':').next().unwrap_or(kind).replace('_', " ");
                Some((t, kind))
            })
            .collect();
        let near = (!near.is_empty()).then_some((guard, near));
        // The open ground's heights, read once and only for an edit that touches a ride (N14).
        let mut terrain: Option<Option<sim::ground::Terrain>> = None;
        let mut deltas = Vec::new();
        for thing in affected {
            let mut places = Vec::new();
            let mut own = Vec::new();
            let mut runs = Vec::new();
            let mut trips = Vec::new();
            let mut holds = Vec::new();
            if let Some(n) = preview
                .tree()
                .handle(thing)
                .and_then(|h| preview.tree().node(h))
            {
                let (kind, fields) = (n.kind().as_str(), n.fields());
                if let Some(entry) = entry_of(preview.tree(), entries, kind, fields) {
                    let entry = entry.as_ref();
                    let found = declared(preview.tree(), ground, thing, kind, fields, entry);
                    own = found.1;
                    holds = found.2;
                    places = found
                        .0
                        .into_iter()
                        .map(|p| {
                            let floor = named(p.floor);
                            (p, floor)
                        })
                        .collect();
                    // A balloon on its course ends its trips at home again (`places::ride_trips`, as at start-up).
                    if !places.is_empty()
                        && n.fields().contains_key(&replica::schedule::F_COURSE)
                        && sim::courses::rides::Ride::of(entry).is_some_and(|r| r.loops_aloft())
                    {
                        trips = sim::courses::rides::trip_ends(entry);
                    }
                    // A ride's slots run again from where it now stands, over the ground's heights there.
                    if entry.get("ride").is_some() && !places.is_empty() {
                        let tree = preview.tree();
                        let heights = terrain.get_or_insert_with(|| {
                            ground
                                .and_then(|g| sim::ground::Terrain::of(tree, g).ok())
                                .flatten()
                        });
                        let floor = places[0].0.floor;
                        let registered = places
                            .iter()
                            .map(|(p, _)| (p.place.slot, p.clone()))
                            .collect();
                        let to_floor = |p: Vec3| {
                            on_floor(tree, ground, thing, p)
                                .filter(|(f, ..)| *f == floor)
                                .map(|(_, p, _)| p)
                        };
                        let on_ground = Some(floor) == ground;
                        let height = |x: i64, z: i64| {
                            heights.as_ref().filter(|_| on_ground)?.height_at(x, z)
                        };
                        runs = sim::courses::rides::seat_runs(
                            entry,
                            &registered,
                            &to_floor,
                            &height,
                            0,
                        );
                    }
                }
            }
            deltas.push((named(thing), places, own, runs, trips, holds));
        }
        Ok((Self(deltas, refresh, near), committed.part))
    }

    /// Rechecked on the commit tick, before any replica or slot mutation. A thing a body is in, or climbs down the
    /// line of holds of (#7373: `c`'s carry not yet landed), is in use.
    pub fn check(&self, slots: &Slots, c: &sim::controller::Controller) -> Result<(), Refused> {
        for (thing, ..) in &self.0 {
            if let Ref::Node(id) = thing
                && slots
                    .holder(*id)
                    .or_else(|| slots.climbing_on(c, *id))
                    .is_some()
            {
                return Err(Refused {
                    op: None,
                    name: replica::edit::IN_USE,
                    detail: "an edited place is occupied".into(),
                });
            }
        }
        self.free_places(slots)
    }

    /// #8544: each free place of a thing near the edit, its stand point judged as a body standing there: refused
    /// [`FREE_PLACE_BLOCKED`] when the edit covers it or cuts it off from the open ground. A place a body holds is its
    /// body's to judge (`sim::edit::safety`). Lookups only, on the guard's ground, for the few things near the edit.
    fn free_places(&self, slots: &Slots) -> Result<(), Refused> {
        let Some((guard, near)) = &self.2 else {
            return Ok(());
        };
        for (thing, kind) in near {
            for p in slots.places_of(*thing) {
                if slots.free_places(*thing, p.place.slot).is_empty() {
                    continue;
                }
                let Ok(at) = p.walk_end() else { continue };
                let Some(why) = guard.stand_blocked(p.floor, at, sim::walk::water::WALKER) else {
                    continue;
                };
                let (done, off, fix) = if why == replica::edit::BURIES {
                    ("cover", "", "clear of that stand point by a body's width")
                } else {
                    (
                        "cut",
                        " off from the open ground",
                        "leave a way open to that stand point",
                    )
                };
                return Err(Refused {
                    op: None,
                    name: FREE_PLACE_BLOCKED,
                    detail: format!(
                        "slot {} of the {kind} {} is free, and this edit would {done} its stand point ({}, {}) m on \
                         {}{off}: a Soul of the standard size could not walk there to take that place; fix: place it \
                         elsewhere, {fix}",
                        p.place.slot,
                        replica::world_model::show(*thing),
                        metres(at.x),
                        metres(at.z),
                        replica::world_model::show(p.floor),
                    ),
                });
            }
        }
        Ok(())
    }

    /// Judge on the same post-edit geometry that installation uses. A private town shares the prepared geometry;
    /// it never advances the checker's committed town. With no map worker, build this preview off the clock.
    pub fn passages_after(
        &mut self,
        before: &sim::walk::town::Town,
        part: &replica::effects::Part,
        maps: Option<&sim::walk::town::Rebuilt>,
        reach: i64,
    ) -> Result<(), Refused> {
        if self.0.iter().all(|d| d.1.is_empty()) {
            return Ok(());
        }
        let bad = |detail| Refused {
            op: None,
            name: "edit.map-unchecked",
            detail,
        };
        let maps = match maps {
            Some(m) => m.copy(),
            None => sim::walk::town::Town::rebuild(
                before.tree.frozen(),
                &before.doors.header,
                before.ground,
                &before.versions,
                &before.basis(),
                part,
            )
            .map_err(bad)?,
        };
        let mut after = before.duplicate();
        after.install(maps, part).map_err(|r| bad(r.detail))?;
        let buildings = after.buildings.clone();
        let ground = after.ground;
        self.passages(&after.view(), &buildings, ground, reach)
    }

    /// A passage may displace a declared stand point. First apply the same adjustment as installation, then ask
    /// the movement rule for a legal endpoint within reach of that final stand. Seat admission measures actor to
    /// stand across x/z, never actor to seat center; long declared stand offsets have no special exemption.
    pub fn passages(
        &mut self,
        view: &sim::walk::town::View<'_>,
        buildings: &[sim::links::Building],
        ground: Id,
        reach: i64,
    ) -> Result<(), Refused> {
        for (thing, places, ..) in &mut self.0 {
            for (p, _) in places {
                let Ok(s) = p.stand() else { continue };
                let floor_y = p.point.y - p.place.height;
                let at = Vec3::new(s.x, floor_y, s.z);
                if !sim::walk::town::in_passage(buildings, &[], ground, p.floor, at) {
                    continue;
                }
                let mut installed = p.clone();
                crate::places::stand_clear(view, buildings, ground, &mut installed, floor_y);
                let stand = installed.stand().ok().map(|s| Vec3::new(s.x, floor_y, s.z));
                let endpoint = stand.and_then(|s| {
                    view.stand_near_shape(p.floor, s, None, reach, None, None, false)
                });
                if endpoint.is_some_and(|to| !view.sealed(p.floor, to)) {
                    *p = installed;
                    continue;
                }
                let thing = match thing {
                    Ref::Node(id) => replica::world_model::show(*id),
                    Ref::New(n) => format!("the thing this edit places as {n}"),
                };
                return Err(Refused {
                    op: None,
                    name: PLACE_IN_PASSAGE,
                    detail: format!(
                        "slot {} of {thing}: its stand point ({}, {}) m on {} lies in a doorway's or a stair's \
                         clearance, and no legal walk endpoint lies within {} m of its installed stand point; \
                         fix: place it farther from the doorway",
                        p.place.slot,
                        metres(at.x),
                        metres(at.z),
                        replica::world_model::show(p.floor),
                        metres(reach),
                    ),
                });
            }
        }
        Ok(())
    }

    /// `town`: the walkers' town with this edit installed. Each place's stand point is moved where a body can stand
    /// on it, as start-up's are (`places::stand_clear`): a god-placed table's seat whose stand point lies in its own
    /// box is walked to and risen from, as the same table's is in a world seeded with it.
    /// The things whose places this edit registers again (made, moved or removed), as the commit names them (#7688).
    pub fn things(&self, names: &BTreeMap<u64, Id>) -> BTreeSet<Id> {
        self.0
            .iter()
            .filter_map(|d| match d.0 {
                Ref::Node(id) => Some(id),
                Ref::New(n) => names.get(&n).copied(),
            })
            .collect()
    }

    pub fn install(
        self,
        slots: &mut Slots,
        names: &BTreeMap<u64, Id>,
        mut town: Option<&mut sim::walk::town::Town>,
    ) -> Result<(), replica::effects::Refusal> {
        // Canonical slots have unique numbers, names come from this exact commit, and check() just confirmed
        // occupancy on this tick. No body step interleaves commit and install, so legal prepared input cannot
        // fail replacement after the replica has committed.
        let id = |r| match r {
            Ref::Node(id) => id,
            Ref::New(n) => names[&n],
        };
        let buildings = match &town {
            Some(t) if self.0.iter().any(|d| !d.1.is_empty()) => t.buildings.clone(),
            _ => Vec::new(),
        };
        for (thing, own) in self.1 {
            if slots.place(thing).is_some() {
                slots.footprint(thing, own);
            }
        }
        for (thing, places, own, runs, trips, holds) in self.0 {
            let thing = id(thing);
            slots.footprint(thing, own);
            let floor = places.first().map(|(_, f)| id(*f));
            let mut places: Vec<PlaceAt> = places
                .into_iter()
                .map(|(mut p, floor)| {
                    p.thing = thing;
                    p.floor = id(floor);
                    p
                })
                .collect();
            if let Some(t) = town.as_deref_mut()
                && !places.is_empty()
            {
                let ground = t.ground;
                let view = t.view();
                for p in &mut places {
                    let floor_y = p.point.y - p.place.height;
                    crate::places::stand_clear(&view, &buildings, ground, p, floor_y);
                }
            }
            slots.replace(thing, places)?;
            for (slot, line, grips) in holds {
                slots.set_holds(thing, slot, line);
                slots.set_grips(thing, slot, grips);
            }
            if !trips.is_empty() {
                slots.trip_ends(thing, trips);
            }
            // N14: its runs again (`replace` retired them), and its trips' ends; the world writes its courses again.
            for r in runs {
                slots.trip_ends(thing, r.ends.clone());
                let stops = r
                    .stops
                    .into_iter()
                    .map(|(i, mut p)| {
                        p.thing = thing;
                        if let Some(f) = floor {
                            p.floor = f;
                        }
                        (i, p)
                    })
                    .collect();
                slots.run(thing, r.slot, &r.course, stops, &r.own)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod ground_tests;

#[cfg(test)]
mod tests {
    use super::*;

    /// #3826: a seat in a room is placed on the room's floor. Rooms are not map patches: a seat placed on the room
    /// had no standing place round it, and an ordinary walk to it was refused `spot-none-near`.
    #[test]
    fn a_seat_in_a_room_stands_on_the_rooms_floor() {
        let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let (room, floor) = (im.nodes["building/r0a"], im.nodes["building/floor-0"]);
        let kind = |id| {
            plain(
                im.tree
                    .node(im.tree.handle(id).unwrap())
                    .unwrap()
                    .kind()
                    .as_str(),
            )
            .to_owned()
        };
        assert_eq!(
            (kind(room).as_str(), kind(floor).as_str()),
            (sim::ground::scene::ROOM, FLOOR)
        );
        let (on, ..) = on_floor(&im.tree, Some(im.nodes["ground"]), room, Vec3::ZERO)
            .expect("a floor under the room");
        assert_eq!(on, floor);
    }

    /// #6266 (S10): a god-placed seat whose stand point no body can stand on (a party table's host place inside its
    /// own table) is moved to clear ground within a form's reach when its places are installed on the walkers' town,
    /// as start-up's `places::register` moves it; before, it stayed blocked and every walk to it ended `souls:no-way`.
    #[test]
    fn s10_a_placed_seats_blocked_stand_point_is_moved_clear_as_at_start_up() {
        let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let (ground, root) = (im.nodes["ground"], im.nodes["world"]);
        // The test world's building, on the open ground: by its walls the ground is blocked, clear a step out.
        let house = im.tree.node(im.tree.handle(im.nodes["building"]).unwrap());
        let house = house.and_then(|n| n.place()).unwrap().position;
        let header = import_eden::header(root, &im.rules).unwrap();
        let next = im.tree.to_state().next;
        let doors = sim::links::Doors::new(header, im.rules, next);
        let mut town = sim::walk::town::Town::new(im.tree, ground, doors).unwrap();
        let reach = skills::form_runner::REACH;
        // A point of the open ground no body stands on, with clear ground within a form's reach (by a wall).
        let blocked = {
            let view = town.view();
            (-300..300)
                .flat_map(|i| {
                    (-300..300)
                        .map(move |j| Vec3::new(house.x + i * 50_000, 0, house.z + j * 50_000))
                })
                .find(|&p| {
                    view.stand_near(ground, p, 1, None).is_none()
                        && view
                            .stand_near(ground, p, reach, None)
                            .is_some_and(|q| !view.sealed(ground, q))
                })
                .expect("a blocked point beside clear ground")
        };
        let thing = Id::new(replica::ids::Scope([0x66; 16]), 1).unwrap();
        let place = PlaceAt {
            thing,
            place: replica::moves::Place {
                slot: 1,
                height: 0,
                stand: [0, 0],
            },
            point: blocked,
            facing: Quat::IDENTITY,
            floor: ground,
            more: Vec::new(),
            turns: Vec::new(),
        };
        let projected = || {
            Projection(
                vec![(
                    Ref::Node(thing),
                    vec![(place.clone(), Ref::Node(ground))],
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                )],
                Vec::new(),
                None,
            )
        };
        // With no town (a world without walkers) the stand point is kept as the entry gives it.
        let mut slots = Slots::new();
        projected()
            .install(&mut slots, &BTreeMap::new(), None)
            .unwrap();
        assert_eq!(slots.places_of(thing).next().unwrap().place.stand, [0, 0]);
        // On the walkers' town it is moved where a body stands and a walk from the main ground reaches.
        let mut slots = Slots::new();
        projected()
            .install(&mut slots, &BTreeMap::new(), Some(&mut town))
            .unwrap();
        let at = slots.places_of(thing).next().unwrap().stand().unwrap();
        let at = Vec3::new(at.x, blocked.y, at.z);
        assert_ne!(at, blocked, "the stand point moved");
        let view = town.view();
        assert!(
            view.stand_near(ground, at, 1, None).is_some(),
            "a body stands at {at:?}"
        );
        assert!(!view.sealed(ground, at), "reached from the main ground");
        assert!(
            sim::spots::flat(at, blocked) <= reach,
            "within a form's reach"
        );
    }

    /// Admission uses the final stand rather than the seat center, for ordinary and long authored offsets.
    #[test]
    fn i7820_a_displaced_stand_is_judged_from_the_stand_not_the_seat_center() {
        let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let (ground, root) = (im.nodes["ground"], im.nodes["world"]);
        let house = im.tree.node(im.tree.handle(im.nodes["building"]).unwrap());
        let house = house.and_then(|n| n.place()).unwrap().position;
        let header = import_eden::header(root, &im.rules).unwrap();
        let next = im.tree.to_state().next;
        let doors = sim::links::Doors::new(header, im.rules, next);
        let mut town = sim::walk::town::Town::new(im.tree, ground, doors).unwrap();
        let buildings = town.buildings.clone();
        let view = town.view();
        let passage = |p: Vec3| sim::walk::town::in_passage(&buildings, &[], ground, ground, p);
        let near: Vec<Vec3> = (-200..200)
            .flat_map(|i| {
                (-200..200).map(move |j| Vec3::new(house.x + i * 50_000, 0, house.z + j * 50_000))
            })
            .collect();
        // A point a body stands on in a doorway's clearance, and one clear of every doorway.
        let inside = *near
            .iter()
            .find(|&&p| {
                passage(p)
                    && view.stand_near(ground, p, 1, None).is_some()
                    && !view.sealed(ground, p)
            })
            .expect("a standing point in a doorway's clearance");
        let clear = *near
            .iter()
            .find(|&&p| !passage(p))
            .expect("a point clear of every doorway");
        let thing = Id::new(replica::ids::Scope([0x67; 16]), 1).unwrap();
        // A seat whose stand point is its own point (stand [0, 0]).
        let placed = |at: Vec3| {
            Projection(
                vec![(
                    Ref::Node(thing),
                    vec![(
                        PlaceAt {
                            thing,
                            place: replica::moves::Place {
                                slot: 3,
                                height: 0,
                                stand: [0, 0],
                            },
                            point: at,
                            facing: Quat::IDENTITY,
                            floor: ground,
                            more: Vec::new(),
                            turns: Vec::new(),
                        },
                        Ref::Node(ground),
                    )],
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                )],
                Vec::new(),
                None,
            )
        };
        let reach = seat_reach(&crate::moves::library().unwrap());
        assert!(
            reach > 0 && reach <= replica::moves::REACH_MOST,
            "a place's reach: {reach}"
        );
        // A valid shifted stand is admitted even when its center is beyond this tiny reach.
        let mut near = placed(inside);
        near.passages(&view, &buildings, ground, 1).unwrap();
        let installed = near.0[0].1[0].0.stand().unwrap();
        assert_ne!(installed, inside);
        assert!(!passage(installed));
        assert!(sim::spots::flat(installed, inside) > 1);
        // An authored long offset is judged by the same rule, without a distance exemption.
        let mut far = placed(inside);
        far.0[0].1[0].0.point.x -= 5_000_000;
        far.0[0].1[0].0.place.stand[0] += 5_000_000;
        far.passages(&view, &buildings, ground, reach).unwrap();
        assert!(!passage(far.0[0].1[0].0.stand().unwrap()));
        placed(clear)
            .passages(&view, &buildings, ground, 1)
            .expect("a place clear of every doorway is kept");
    }

    /// A doorway and a place arrive in one part. Checking the old town sees no passage; checking the prepared
    /// part moves the stand clear, and installation preserves that exact checked point. Removing the doorway in
    /// the same part instead keeps the authored stand. Both the prepared-map and no-worker paths agree.
    #[test]
    fn i7820_same_batch_doorway_and_place_use_the_post_edit_map() {
        use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Rest};
        use replica::encode::Value;
        use replica::ids::Scope;
        use replica::pose::{Frame, Pose, Support};
        use replica::world_model::{Audience, End};
        use sim::ground::scene::{F_DOORWAYS, F_OPEN_DOOR_LINK};
        use sim::links::Doors;
        use sim::walk::town::Town;

        let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let ground = im.nodes["ground"];
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let next = im.tree.to_state().next;
        let mut copy = Replica::restored(header.clone(), im.tree.frozen(), next);
        let mut original = Town::new(
            im.tree,
            ground,
            Doors::new(header.clone(), im.rules.clone(), next),
        )
        .unwrap();
        let id = |n| Id::new(Scope([0x78; 16]), n).unwrap();
        let (thing, new_link) = (id(1), id(2));
        let building = original
            .buildings
            .iter()
            .find(|b| b.thing == im.nodes["building"])
            .unwrap()
            .clone();
        let link = building
            .links
            .iter()
            .find(|l| l.kind == sim::links::Kind::Doorway && l.nodes.contains(&ground))
            .unwrap();
        let door = link.door.unwrap();
        let leaf = copy.tree().node(copy.tree().handle(door).unwrap()).unwrap();
        let kind = leaf.kind().clone();
        let (ty, ends, _, audience) = copy.tree().link(link.id).unwrap();
        let (ty, ends, audience) = (ty.clone(), ends, audience);
        let owner = ends[0];
        let fields = copy
            .tree()
            .node(copy.tree().handle(owner).unwrap())
            .unwrap()
            .fields();
        let Value::Array(rows) = fields[&F_DOORWAYS].clone() else {
            panic!("door rows")
        };
        let (row, rest): (Vec<_>, Vec<_>) = rows
            .into_iter()
            .partition(|r| matches!(r, Value::Array(r) if r.first() == Some(&link.id.to_value())));
        assert_eq!(row.len(), 1);
        let Value::Array(mut row) = row[0].clone() else {
            unreachable!()
        };
        row[0] = new_link.to_value();
        let mut restored = rest.clone();
        restored.push(Value::Array(row));
        let at = {
            let view = original.view();
            let end = link
                .ends
                .iter()
                .flatten()
                .find(|e| e.floor == ground)
                .unwrap()
                .middle();
            (-30..=30)
                .flat_map(|x| {
                    (-30..=30)
                        .map(move |z| Vec3::new(end.x + x * 50_000, end.y, end.z + z * 50_000))
                })
                .find(|&p| {
                    sim::walk::town::in_passage(
                        std::slice::from_ref(&building),
                        &[],
                        ground,
                        ground,
                        p,
                    ) && view.stand_near(ground, p, 1, None).is_some()
                        && !view.sealed(ground, p)
                })
                .expect("a clear map point inside the doorway clearance")
        };
        let apply = |copy: &mut Replica, changes: Vec<Change>| {
            let effects: Vec<_> = changes
                .into_iter()
                .enumerate()
                .map(|(index, change)| {
                    let writer = match &change {
                        Change::Create { pose, .. } => pose.frame.node,
                        Change::Set { node, .. } | Change::Rows { node, .. } => *node,
                        Change::Link { ends, owner, .. } => {
                            ends[usize::from(*owner == End::Second)]
                        }
                        Change::Unlink { link } => {
                            let (_, ends, owner, _) = copy.tree().link(*link).unwrap();
                            ends[usize::from(owner == End::Second)]
                        }
                        _ => unreachable!("fixture changes"),
                    };
                    Effect {
                        envelope: Envelope {
                            sequence: copy.version() + index as u64,
                            at: 0,
                            cause: Cause::Intent(id(3)),
                            actor: Actor::Creator(id(4)),
                            audience: Audience::Everyone,
                            node: writer,
                        },
                        body: Body::Changes(vec![ChangeRec {
                            change,
                            rest: Rest::new(),
                        }]),
                        events: None,
                        rest: Rest::new(),
                    }
                })
                .collect();
            sim::commit::write(copy, &effects).unwrap()
        };
        let set = |node, field, to| Change::Set {
            node,
            field,
            to,
            by: None,
        };
        apply(
            &mut copy,
            vec![
                Change::Unlink { link: link.id },
                set(owner, F_DOORWAYS, Value::Array(rest.clone())),
            ],
        );
        let mut before = Town::new(
            copy.tree().frozen(),
            ground,
            Doors::new(header, im.rules, copy.version()),
        )
        .unwrap();
        assert!(!sim::walk::town::in_passage(
            &before.buildings,
            &[],
            ground,
            ground,
            at
        ));
        let make_place = || {
            Projection(
                vec![(
                    Ref::New(1),
                    vec![(
                        PlaceAt {
                            thing,
                            place: replica::moves::Place {
                                slot: 1,
                                height: 0,
                                stand: [0, 0],
                            },
                            point: at,
                            facing: Quat::IDENTITY,
                            floor: ground,
                            more: Vec::new(),
                            turns: Vec::new(),
                        },
                        Ref::Node(ground),
                    )],
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                )],
                Vec::new(),
                None,
            )
        };
        let part = apply(
            &mut copy,
            vec![
                Change::Create {
                    node: thing,
                    kind,
                    pose: Pose {
                        frame: Frame {
                            node: ground,
                            slot: None,
                        },
                        position: at,
                        orientation: Quat::IDENTITY,
                        support: Support::Surface {
                            surface: ground,
                            height: at.y,
                        },
                    },
                    audience: Audience::Everyone,
                    fields: BTreeMap::new(),
                },
                Change::Link {
                    link: new_link,
                    ty,
                    ends,
                    owner: End::First,
                    audience,
                },
                set(owner, F_DOORWAYS, Value::Array(restored)),
                set(door, F_OPEN_DOOR_LINK, new_link.to_value()),
            ],
        );
        let rebuilt = Town::rebuild(
            before.tree.frozen(),
            &before.doors.header,
            ground,
            &before.versions,
            &before.basis(),
            &part,
        )
        .unwrap();
        let reach = seat_reach(&crate::moves::library().unwrap());
        for maps in [None, Some(&rebuilt)] {
            let mut projected = make_place();
            projected
                .passages_after(&before, &part, maps, reach)
                .unwrap();
            let checked = projected.0[0].1[0].0.stand().unwrap();
            assert_ne!(checked, at, "new doorway changed the stand before commit");
            let mut after = before.duplicate();
            after.install(rebuilt.copy(), &part).unwrap();
            assert!(!sim::walk::town::in_passage(
                &after.buildings,
                &[],
                ground,
                ground,
                checked
            ));
            let mut slots = Slots::new();
            projected
                .install(&mut slots, &BTreeMap::from([(1, thing)]), Some(&mut after))
                .unwrap();
            assert_eq!(
                slots.places_of(thing).next().unwrap().stand().unwrap(),
                checked,
                "installation keeps the checked stand"
            );
        }
        before.install(rebuilt, &part).unwrap();
        let removed = apply(
            &mut copy,
            vec![
                Change::Unlink { link: new_link },
                set(owner, F_DOORWAYS, Value::Array(rest)),
            ],
        );
        let mut projected = make_place();
        projected
            .passages_after(&before, &removed, None, reach)
            .unwrap();
        assert_eq!(
            projected.0[0].1[0].0.stand().unwrap(),
            at,
            "removed doorway keeps the authored stand"
        );
        // A wide passage with no nearby legal endpoint must still refuse a place whose authored stand is many
        // metres from its seat center. Such an offset is not evidence of a ladder or any alternative admission.
        let cut = Town::rebuild(
            before.tree.frozen(),
            &before.doors.header,
            ground,
            &before.versions,
            &before.basis(),
            &removed,
        )
        .unwrap();
        before.install(cut, &removed).unwrap();
        let stairs = before
            .buildings
            .iter()
            .flat_map(|b| &b.links)
            .find(|l| l.kind == sim::links::Kind::Stairs)
            .unwrap()
            .clone();
        let stair_owner = stairs.owner;
        let Value::Array(mut rows) = copy
            .tree()
            .node(copy.tree().handle(stair_owner).unwrap())
            .unwrap()
            .fields()[&sim::links::F_STAIRS]
            .clone()
        else {
            panic!("stair rows")
        };
        for row in &mut rows {
            if let Value::Array(r) = row {
                r[3] = Value::Uint(100_000);
            }
        }
        let wide = apply(
            &mut copy,
            vec![set(stair_owner, sim::links::F_STAIRS, Value::Array(rows))],
        );
        let cut = Town::rebuild(
            before.tree.frozen(),
            &before.doors.header,
            ground,
            &before.versions,
            &before.basis(),
            &wide,
        )
        .unwrap();
        before.install(cut, &wide).unwrap();
        let floor = stairs
            .ends
            .iter()
            .flatten()
            .find(|e| e.floor != ground)
            .unwrap()
            .floor;
        let floor_y = stairs
            .ends
            .iter()
            .flatten()
            .find(|e| e.floor == floor)
            .unwrap()
            .middle()
            .y;
        let buildings = before.buildings.clone();
        let view = before.view();
        let mut refused = None;
        'scan: for x in -24..=24 {
            for z in -24..=24 {
                let at = Vec3::new(x * 250_000, floor_y, z * 250_000);
                if !sim::walk::town::in_passage(&buildings, &[], ground, floor, at) {
                    continue;
                }
                let mut p = make_place();
                p.0[0].1[0].0.floor = floor;
                p.0[0].1[0].0.point = Vec3::new(at.x - 10_000_000, at.y, at.z);
                p.0[0].1[0].0.place.stand = [10_000_000, 0];
                if let Err(r) = p.passages(&view, &buildings, ground, reach) {
                    refused = Some(r);
                    break 'scan;
                }
            }
        }
        let r = refused.expect("a passage with no reachable standing endpoint");
        assert_eq!(r.name, PLACE_IN_PASSAGE);
        assert!(r.detail.contains("slot 1") && r.detail.contains("installed stand point"));
    }

    /// N14 review: a god edit that moves a ride registers its places again (`replace` retires its runs) and with them
    /// its runs and its trips' ends, from where it now stands; the world is told to write its courses again.
    #[test]
    fn n14_a_moved_ride_runs_again_from_where_it_now_stands() {
        use replica::rules::json::parse;
        // The cable car's own entry (content, read as data).
        let entry = parse(include_str!(
            "../../../../content/kinds/rides/cable_car.json"
        ))
        .unwrap();
        let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let ground = im.nodes["ground"];
        let lift = Id::new(replica::ids::Scope([0x14; 16]), 1).unwrap();
        // The lift as a god edit leaves it, standing at `at` on the open ground: its place and its run, as prepared.
        let projected = |at: Vec3| {
            let place = PlaceAt {
                thing: lift,
                place: replica::moves::Place {
                    slot: 1,
                    height: 450_000,
                    stand: [1_793_000, 1_300_000],
                },
                point: Vec3::new(at.x - 6_793_000, 450_000, at.z + 58_500_000),
                facing: Quat::IDENTITY,
                floor: ground,
                more: Vec::new(),
                turns: Vec::new(),
            };
            let registered = BTreeMap::from([(1, place.clone())]);
            let runs = sim::courses::rides::seat_runs(
                &entry,
                &registered,
                &|p: Vec3| p.plus(at).ok(),
                &|_, _| Some(0),
                0,
            );
            let runs: Vec<_> = runs.into_iter().filter(|r| r.slot == 1).collect();
            assert_eq!(runs.len(), 1);
            Projection(
                vec![(
                    Ref::Node(lift),
                    vec![(place, Ref::Node(ground))],
                    Vec::new(),
                    runs,
                    Vec::new(),
                    Vec::new(),
                )],
                Vec::new(),
                None,
            )
        };
        let mut slots = Slots::new();
        projected(Vec3::ZERO)
            .install(&mut slots, &BTreeMap::new(), None)
            .unwrap();
        assert_eq!(slots.runs_changed(), BTreeSet::from([lift]));
        assert!(slots.runs(lift, 1));
        // Moved 10 m east: the run is registered again from there, its trip's end with it; the world is told.
        projected(Vec3::new(10_000_000, 0, 0))
            .install(&mut slots, &BTreeMap::new(), None)
            .unwrap();
        assert_eq!(slots.runs_changed(), BTreeSet::from([lift]));
        assert!(slots.runs(lift, 1), "it still moves after the move");
        assert!(slots.at_own_stop(lift, 1, 0), "boarded at its stop");
        let away = sim::courses::rides::SEAT_STOP + 1_000_000;
        assert!(!slots.at_own_stop(lift, 1, away), "not between stops");
        assert!(slots.boardable_seat(lift, away).is_err());
        // Its trip still ends at the next stop: never stuck under way.
        assert!(slots.trip_ended(away).is_empty());
        let far = sim::courses::rides::SEAT_STOP + 25_000_000;
        assert_eq!(
            slots.trip_ended(far).len(),
            1,
            "the trip ends at the far stop"
        );
    }

    /// #8544: a crate a god places on a free place's stand point (the rehearsal's notice on a game table's second
    /// player's side) is refused by name, the slot and its thing named, with a way out; the same crate placed beside
    /// the stand point, judged the same way, is accepted.
    #[test]
    fn i8544_a_crate_on_a_free_places_stand_point_is_refused_and_beside_it_accepted() {
        use replica::edit::{Edit, Spot, World};
        use replica::effects::Actor;
        use replica::encode::Value;
        use replica::ids::Scope;
        use replica::pose::Support;
        use replica::world_model::Audience;
        use sim::links::Doors;
        use sim::walk::town::Town;

        let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
        let (ground, root) = (im.nodes["ground"], im.nodes["world"]);
        let header = import_eden::header(root, &im.rules).unwrap();
        let next = im.tree.to_state().next;
        let copy = Replica::restored(header.clone(), im.tree.frozen(), next);
        let kinds = im.rules.kinds.clone();
        let mut town = Town::new(im.tree, ground, Doors::new(header, im.rules, next)).unwrap();
        let tree = &town.tree;
        let gh = tree.handle(ground).unwrap();
        let things: Vec<_> = tree
            .children(gh)
            .unwrap_or_default()
            .iter()
            .filter_map(|&c| tree.node(c))
            .filter(|n| n.fields().contains_key(&import_eden::F_SOLIDS))
            .filter_map(|n| Some((n.id(), n.kind().clone(), n.place()?.position)))
            .collect();
        let crate_kind = things[0].1.clone();
        // A thing on the open ground with clear ground a metre from it: its free place's stand point, and clear ground
        // 1.2 m on, where the crate goes beside it.
        const BESIDE: i64 = 1_200_000;
        let (thing, stand) = {
            let view = town.view();
            let clear =
                |p: Vec3| view.stand_near(ground, p, 1, None).is_some() && !view.sealed(ground, p);
            things
                .iter()
                .find_map(|(t, _, o)| {
                    (-6..=6)
                        .flat_map(|i| (-6..=6).map(move |j| (i, j)))
                        .map(|(i, j)| Vec3::new(o.x + i * 200_000, 0, o.z + j * 200_000))
                        .find(|&p| clear(p) && clear(Vec3::new(p.x + BESIDE, 0, p.z)))
                        .map(|p| (*t, p))
                })
                .expect("a thing with clear ground beside it")
        };
        let mut slots = Slots::new();
        slots
            .add(PlaceAt {
                thing,
                place: replica::moves::Place {
                    slot: 2,
                    height: 0,
                    stand: [0, 0],
                },
                point: stand,
                facing: Quat::IDENTITY,
                floor: ground,
                more: Vec::new(),
                turns: Vec::new(),
            })
            .unwrap();
        let creator = Id::new(Scope([0x85; 16]), 1).unwrap();
        // A 0.4 m crate, 1 m tall, at `x` m east of the stand point.
        let judge = |x: i64| {
            let int = |n: i64| {
                u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
            };
            let solid = Value::Array([0, 0, 200, 200, 0, 0, 1_000, 5, 0].map(int).to_vec());
            let op = Op::Place {
                name: 1,
                kind: crate_kind.clone(),
                parent: Ref::Node(ground),
                at: Spot {
                    slot: None,
                    position: Vec3::new(stand.x + x, 0, stand.z),
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: ground,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::from([(import_eden::F_SOLIDS, Value::Array(vec![solid]))]),
            };
            let checked = replica::edit::check(
                Edit {
                    claim: None,
                    intent: Id::new(Scope([0x85; 16]), 2).unwrap(),
                    actor: Actor::Creator(creator),
                    planned: copy.version(),
                    ops: vec![op],
                },
                &copy,
                &World {
                    creator,
                    kinds: kinds.clone(),
                },
            )
            .expect("checked");
            let known = sim::edit::safety::Known::of(&town);
            let planned = sim::edit::plan_on(checked, &copy, &known).expect("planned");
            let near = planned.guard().near().any(|t| t == thing);
            let (places, _) = Projection::prepare(
                &copy,
                &planned,
                &Json::Obj(Vec::new()),
                Minter::new(Scope([0x86; 16])),
            )
            .expect("prepared");
            (
                near,
                places.check(&slots, &sim::controller::Controller::new()),
            )
        };
        let (near, on) = judge(0);
        assert!(near, "the place's thing is near the crate");
        let why = on.expect_err("a crate on the free place's stand point is refused");
        assert_eq!(why.name, FREE_PLACE_BLOCKED, "{}", why.detail);
        assert!(
            why.detail.contains("slot 2 of the ")
                && why.detail.contains("is free")
                && why.detail.contains("would cover")
                && why
                    .detail
                    .contains("fix: place it elsewhere, clear of that stand point"),
            "{}",
            why.detail
        );
        let (near, beside) = judge(BESIDE);
        assert!(
            near,
            "the place's thing is near the crate beside it, so it was judged"
        );
        assert_eq!(beside, Ok(()), "a crate beside the stand point is accepted");
    }

    /// #8385: a thing moved by ordinary acts has its places where it rests now. A chair that stands in the hall while
    /// its place is still registered on the open ground (where it stood before it was carried in) is registered again
    /// on the hall's floor, at its point and facing there, exactly as a start registers it (`places::register`, so a
    /// world opened again agrees). A chair still in a slot of another thing (held, not yet set down) keeps the places
    /// it had, and so does a chair nobody moved.
    #[test]
    fn i8385_a_moved_things_places_are_where_it_rests_now_and_a_held_things_stay() {
        use replica::rules::json;
        let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
        let Json::Obj(top) = &mut f else {
            panic!("facts")
        };
        let kind = |name: &str, n: u8| {
            json::parse(&format!(
                r#"{{"ref":"core-{name}@1","hash":"{}","name":"core:{name}","form":"point"}}"#,
                format!("{n:02x}").repeat(32)
            ))
            .unwrap()
        };
        let on_ground = |id: &str, kind: &str, [x, z]: [i64; 2], more: &str| {
            json::parse(&format!(
                r#"{{"id":"{id}","def":"core-{kind}@1","ref":"core-{kind}@1","parent":null,"pose":[{x},0,{z},0],
                    "world":[{x},0,{z},0],"scale_ppm":1000000,"name":"{id}"{more}}}"#
            ))
            .unwrap()
        };
        for (k, v) in top.iter_mut() {
            match (k.as_str(), v) {
                ("kinds", Json::Arr(a)) => {
                    a.push(kind("chair", 0x85));
                    a.push(kind("table", 0x86));
                }
                ("things", Json::Arr(a)) => {
                    // In the hall's foyer, turned a quarter: where it was carried and set down.
                    a.push(
                        json::parse(
                            r#"{"id":"chair-moved","def":"core-chair@1","ref":"core-chair@1","parent":"hall",
                                "slot":{"room":"hall"},"pose":[5000,0,-14000,90000],"scale_ppm":1000000,
                                "name":"chair-moved"}"#,
                        )
                        .unwrap(),
                    );
                    a.push(on_ground("chair-still", "chair", [-10_000, 10_000], ""));
                    // Its kind admits a thing in the slot (the other table's row says so), and it gives the slot no
                    // point, as a hand and a crew's frame give none.
                    a.push(on_ground("table", "table", [10_000, 10_000], ""));
                    a.push(on_ground(
                        "table-other",
                        "table",
                        [14_000, 10_000],
                        r#","slots":[{"n":1,"id":"top","kind":"surface","at":[0,750,0],"yaw":0,"capacity":4}]"#,
                    ));
                    a.push(
                        json::parse(
                            r#"{"id":"chair-held","def":"core-chair@1","ref":"core-chair@1","parent":"table",
                                "slot":{"n":1,"id":"top"},"pose":[0,750,0,0],"world":[10000,750,10000,0],
                                "scale_ppm":1000000,"name":"chair-held"}"#,
                        )
                        .unwrap(),
                    );
                }
                _ => {}
            }
        }
        let im = import_eden::load(&f.to_json()).expect("the world loads");
        let (ground, hall) = (im.nodes["ground"], im.nodes["hall/floor-0"]);
        let (moved, still, held) = (
            im.nodes["chair-moved"],
            im.nodes["chair-still"],
            im.nodes["chair-held"],
        );
        let live = im.tree.frozen();
        assert_eq!(rests(&live, ground, moved), Some(true));
        assert_eq!(rests(&live, ground, still), Some(true));
        assert_eq!(rests(&live, ground, held), Some(false), "no point: carried");
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let next = im.tree.to_state().next;
        let doors = sim::links::Doors::new(header, im.rules, next);
        let mut town = sim::walk::town::Town::new(im.tree, ground, doors).unwrap();
        let entry =
            json::parse(include_str!("../../../../content/kinds/seating/chair.json")).unwrap();
        let kinds = [("eden:chair".to_owned(), entry.clone())];
        // What a start registers: each chair where it stands in the tree.
        let (fresh, ..) = crate::places::register(&mut town, &kinds);
        let fresh = |thing: Id| {
            fresh
                .iter()
                .find(|p| p.thing == thing)
                .unwrap_or_else(|| panic!("a start registers a place"))
                .clone()
        };
        assert_eq!(fresh(moved).floor, hall, "the hall's floor");
        assert_eq!(fresh(still).floor, ground);
        // The table as it was before the carry: the moved chair and the held one each still registered on the open
        // ground, 30 m and 40 m from the chair nobody moved.
        let stale = |thing: Id, east: i64| {
            let was = fresh(still);
            PlaceAt {
                thing,
                point: Vec3::new(was.point.x + east, was.point.y, was.point.z),
                ..was
            }
        };
        let (moved_was, held_was) = (stale(moved, 30_000_000), stale(held, 40_000_000));
        let mut slots = Slots::new();
        for p in [fresh(still), moved_was.clone(), held_was.clone()] {
            slots.add(p).expect("a place");
        }
        let c = sim::controller::Controller::new();
        let entries = Json::Obj(kinds.to_vec());
        let asked = BTreeSet::from([moved, held]);
        let again = follow(&mut slots, &mut town, &c, &live, &entries, &asked);
        assert_eq!(again, BTreeSet::from([moved]), "the one set down");
        let now = slots.place(moved).expect("its place").clone();
        assert_eq!(now.floor, hall, "on the floor it rests on now");
        assert_ne!(now.point, moved_was.point);
        assert_eq!(now, fresh(moved), "as a start registers it where it stands");
        assert_eq!(slots.place(held), Some(&held_was), "held: as it was");
        assert!(
            slots.withheld(held) && !slots.withheld(moved),
            "#8726: a held thing's places are not offered"
        );
        // Moved while in use, then taken up: read once, not again each tick; setting it down asks again.
        slots.moved_in_use(held);
        follow(&mut slots, &mut town, &c, &live, &entries, &BTreeSet::new());
        assert!(slots.to_read_again(&c).is_empty() && slots.withheld(held));
        // Opened again with the chair still held, the world offers the same places.
        let mut opened = Slots::new();
        for thing in [moved, still] {
            opened.add(fresh(thing)).expect("a place");
        }
        opened.add(held_was.clone()).expect("a place");
        withhold_carried(&mut opened, &live, ground);
        assert!(opened.withheld(held) && !opened.withheld(moved) && !opened.withheld(still));
        assert_eq!(slots.place(still), Some(&fresh(still)), "not moved");
        assert_eq!(slots.places(), 3);
        // Asked again, nothing changes: the places already follow the tree.
        let again = follow(&mut slots, &mut town, &c, &live, &entries, &asked);
        assert_eq!(again, BTreeSet::from([moved]));
        assert_eq!(slots.place(moved), Some(&now));
    }

    /// #8726 case 4: a chair put into a slot that has a point, of a thing at rest, has its place there, as a start
    /// registers it.
    #[test]
    fn i8726_places_follow_into_a_resting_slot() {
        follows_as_a_start_reads(false);
    }

    /// #8726 case 5: a chair moved while a body was in it has its place where it now rests once the body has left, though
    /// nothing moves it again.
    #[test]
    fn i8726_a_place_that_could_not_follow_is_read_again_once_free() {
        follows_as_a_start_reads(true);
    }

    /// Two chairs, each registered 20 m from where it now rests: one in a resting thing's slot, one on the ground with a
    /// body in it. Both are moved; the body leaves; a tick passes in which nothing moves. Asserts the place of the one in
    /// use (`used`), or of the one in the slot, is the one a start registers.
    fn follows_as_a_start_reads(used: bool) {
        use replica::ids::Scope;
        use replica::rules::json;
        let leg = |n: &str| replica::bodies::Resource {
            name: replica::encode::Name::new(n).expect("a fixed name"),
            class: replica::bodies::Class::Locomotion,
            slot: None,
        };
        let family = replica::bodies::Family {
            name: replica::encode::Name::new("souls:humanoid").expect("a fixed name"),
            resources: vec![leg("souls:leg-left"), leg("souls:leg-right")],
        };
        let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
        let Json::Obj(top) = &mut f else {
            panic!("facts")
        };
        for (k, v) in top.iter_mut() {
            let (name, Json::Arr(a)) = (k.as_str(), v) else {
                continue;
            };
            let rows: &[&str] = match name {
                "kinds" => &[
                    r#"{"ref":"core-chair@1","hash":"8787878787878787878787878787878787878787878787878787878787878787","name":"core:chair","form":"point"}"#,
                    r#"{"ref":"core-table@1","hash":"8888888888888888888888888888888888888888888888888888888888888888","name":"core:table","form":"point"}"#,
                ],
                "things" => &[
                    r#"{"id":"stand","def":"core-table@1","ref":"core-table@1","parent":null,"pose":[10000,0,10000,0],"world":[10000,0,10000,0],"scale_ppm":1000000,"name":"stand","slots":[{"n":1,"id":"top","kind":"surface","at":[0,100,0],"yaw":0,"capacity":4}]}"#,
                    r#"{"id":"put","def":"core-chair@1","ref":"core-chair@1","parent":"stand","slot":{"n":1,"id":"top"},"pose":[0,100,0,0],"world":[10000,100,10000,0],"scale_ppm":1000000,"name":"put"}"#,
                    r#"{"id":"sat","def":"core-chair@1","ref":"core-chair@1","parent":null,"pose":[-10000,0,10000,0],"world":[-10000,0,10000,0],"scale_ppm":1000000,"name":"sat"}"#,
                ],
                _ => &[],
            };
            a.extend(rows.iter().map(|r| json::parse(r).unwrap()));
        }
        let im = import_eden::load(&f.to_json()).expect("the world loads");
        let (ground, put, sat) = (im.nodes["ground"], im.nodes["put"], im.nodes["sat"]);
        let live = im.tree.frozen();
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let next = im.tree.to_state().next;
        let doors = sim::links::Doors::new(header, im.rules, next);
        let mut town = sim::walk::town::Town::new(im.tree, ground, doors).unwrap();
        let entry =
            json::parse(include_str!("../../../../content/kinds/seating/chair.json")).unwrap();
        let kinds = [("eden:chair".to_owned(), entry)];
        let (fresh, ..) = crate::places::register(&mut town, &kinds);
        let entries = Json::Obj(kinds.to_vec());
        // Each was registered 20 m east of where it now rests.
        let mut slots = Slots::new();
        for p in &fresh {
            let mut was = p.clone();
            was.point.x += 20_000_000;
            slots.add(was).expect("a place");
        }
        let now = |thing: Id| fresh.iter().find(|p| p.thing == thing).expect("a start's");

        // A body in the chair as it was moved.
        let body = Id::new(Scope([0x87; 16]), 1).unwrap();
        let mut c = sim::controller::Controller::new();
        let at = now(sat).stand().expect("a stand point");
        let on = town
            .view()
            .surfaces()
            .get(&ground)
            .expect("the ground")
            .place(
                body,
                replica::pose::Frame {
                    node: ground,
                    slot: None,
                },
                at,
                Quat::IDENTITY,
            )
            .expect("placed");
        c.add(family, on).expect("added");
        slots
            .restore(
                &mut c,
                body,
                (sat, None),
                None,
                None,
                sim::controller::Stance::Sit,
                0,
            )
            .expect("seated");

        follow(
            &mut slots,
            &mut town,
            &c,
            &live,
            &entries,
            &BTreeSet::from([put, sat]),
        );
        if !used {
            assert_eq!(
                slots.place(put),
                Some(now(put)),
                "in a resting slot: as a start reads it"
            );
            return;
        }
        assert_eq!(slots.holder(sat), Some(body), "still in it");
        slots.release_body(body);
        // The next tick: nothing moved.
        follow(&mut slots, &mut town, &c, &live, &entries, &BTreeSet::new());
        assert_eq!(
            slots.place(sat),
            Some(now(sat)),
            "the sitter left: as a start reads it"
        );
    }
}
