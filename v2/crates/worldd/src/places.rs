//! The seats a served world registers at start-up (C17, #3453): each body slot its entries declare, placed on the floor
//! a body stands on, with a stand point a body can stand on. `worldd serve` and the C22 sweep both register them here.

use replica::ids::Id;
use replica::pose::{Quat, Vec3};
use replica::rules::json::Value as Json;
use sim::ground::scene::Solid;
use sim::slots::PlaceAt;
use sim::walk::town::Town;

/// The seats the world's entries `kinds` declare on its things ([`import_eden::body_slots`]), each placed on the floor a
/// body stands on: its point and facing there, and its stand point in the slot's frame. A stand point a body cannot
/// stand on (under a table, against a wall) is moved to the nearest place within a form's reach of it where a body
/// can (C15's rule, `skills::form_runner::REACH`), so a rise always sets the body down on clear ground; one in a
/// doorway's clearance is moved out of it ([`out_of_passage`]), so the gateway's walk to the seat ends at it. One with
/// no such place whose slot has a boarding reach (a boat afloat) is boarded from clear ground ([`board_from`]). Returns the
/// seats, the things they are on, the count of every body slot on those things, the seats that could not be placed (no
/// floor above the thing) and the stand points moved.
/// `thing`'s own boxes in `floor`'s frame (E11d): what a body climbing out of one of its seats may pass over.
pub fn footprint(tree: &replica::tree::Tree, thing: Id, floor: Id) -> sim::slots::Footprint {
    tree.handle(thing)
        .zip(tree.handle(floor))
        .and_then(|(h, f)| sim::ground::scene::solids_under(tree, h, f).ok())
        .unwrap_or_default()
        .into_iter()
        .map(|s| s.ring)
        .collect()
}

pub fn register(
    town: &mut Town,
    kinds: &[(String, Json)],
) -> (Vec<PlaceAt>, usize, usize, usize, usize) {
    register_on(town, kinds, sim::ground::START_THREADS)
}

/// [`register`] on at most `threads` threads: the same places, in the same order, on any number (#7618).
pub fn register_on(
    town: &mut Town,
    kinds: &[(String, Json)],
    threads: usize,
) -> (Vec<PlaceAt>, usize, usize, usize, usize) {
    let (mut found, mut all) = import_eden::body_slots(&town.tree, kinds);
    let own = creator_slots(&town.tree, kinds);
    if !own.is_empty() {
        all += own.len();
        found.extend(own);
        found.sort_by_key(|s| (s.thing, s.slot));
    }
    let (buildings, ground) = (town.buildings.clone(), town.ground);
    // Each place is judged on its own (the town is only read), so a start judges them on its threads, each with its own
    // view of the town (`Town::split`), a run of them in order, and keeps their order (#7618: one thread took 1.0 s of
    // every start for Eden's).
    let judged = {
        let threads = sim::ground::fan_out(threads, found.len());
        let run = found.len().div_ceil(threads).max(1);
        let split = town.split(threads);
        let (shared, buildings) = (split.shared, &buildings);
        std::thread::scope(|sc| {
            let jobs: Vec<_> = found
                .chunks(run)
                .zip(split.scratches.iter_mut())
                .map(|(part, scratch)| {
                    sc.spawn(move || {
                        let (mut lines, spent) = (Vec::new(), std::cell::Cell::default());
                        let view =
                            shared.view(scratch, sim::walk::town::Lines::All(&mut lines), &spent);
                        part.iter()
                            .filter_map(|s| judge_place(&view, buildings, ground, s))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            jobs.into_iter()
                .flat_map(|j| j.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
                .collect::<Vec<_>>()
        })
    };
    let (mut out, mut moved) = (Vec::new(), 0);
    // Seats whose stand point no body can stand on or near, but whose slot has a boarding reach: (index in `out`, the
    // slot, its stand point on the floor), boarded from clear ground below ([`board_from`]).
    let mut boarded = Vec::new();
    for (place, was_moved, board) in judged {
        moved += usize::from(was_moved);
        if let Some((board, stand)) = board {
            boarded.push((out.len(), board, stand));
        }
        out.push(place);
    }
    // Each boarded seat's solids, in its floor's frame: the thing's own, and every solid on its floor near enough to lie
    // across a boarding step (the floor's own, read once per floor).
    let mut on_floor: std::collections::BTreeMap<Id, Vec<Solid>> = Default::default();
    let solids: Vec<(Vec<Solid>, Vec<Solid>)> = boarded
        .iter()
        .map(|&(i, board, _)| {
            let tree = &town.tree;
            let (thing, floor, at) = (out[i].thing, out[i].floor, out[i].point);
            let under = |h| {
                tree.handle(h)
                    .zip(tree.handle(floor))
                    .and_then(|(h, f)| sim::ground::scene::solids_under(tree, h, f).ok())
                    .unwrap_or_default()
            };
            let all = on_floor.entry(floor).or_insert_with(|| under(floor));
            let far = board + BOARD_NEAR;
            let near = all
                .iter()
                .filter(|s| {
                    s.ring
                        .iter()
                        .any(|c| (c[0] - at.x).abs() <= far && (c[1] - at.z).abs() <= far)
                })
                .cloned()
                .collect();
            (under(thing), near)
        })
        .collect();
    let view = town.view();
    for (&(i, board, stand), (own, near)) in boarded.iter().zip(&solids) {
        let place = &mut out[i];
        let floor = place.floor;
        let [w, x, y, z] = place.facing.parts();
        // Its turn back; a half turn (w 0) is its own, with every sign changed (#5629).
        let Ok(back) = Quat::new(w, -x, -y, -z).or_else(|_| Quat::new(-w, x, y, z)) else {
            continue;
        };
        let slot = Vec3::new(place.point.x, stand.y, place.point.z);
        let passage = |p: Vec3| sim::walk::town::in_passage(&buildings, &[], ground, floor, p);
        if let Some(clear) = board_from(&view, floor, slot, stand, board, (own, near), &passage)
            && let Ok(d) = back.rotate(Vec3::new(clear.x - slot.x, 0, clear.z - slot.z))
        {
            place.place.stand = [d.x, d.z];
            moved += 1;
        }
    }
    let left = found.len() - out.len();
    let mut things: Vec<Id> = out.iter().map(|p| p.thing).collect();
    things.dedup();
    (out, things.len(), all, left, moved)
}

/// A place as [`judge_place`] judges it: the place, whether its stand point was stepped clear, and the boarding reach
/// and floor stand point of a seat boarded from below.
type Judged = (PlaceAt, bool, Option<(i64, Vec3)>);

/// One place found on a thing ([`import_eden::body_slots`]) as [`register`] judges it: where it is on its floor, its
/// stand point stepped clear when it must be (and whether it was), and, for a seat whose stand point no body can stand
/// on or near but whose slot has a boarding reach, that reach and its stand point on the floor. None off every floor.
fn judge_place(
    view: &sim::walk::town::View<'_>,
    buildings: &[sim::links::Building],
    ground: Id,
    s: &import_eden::BodySlot,
) -> Option<Judged> {
    let (floor, point, facing) = view.on_floor(s.thing, s.at)?;
    let mut place = PlaceAt {
        turns: s.turns.clone(),
        thing: s.thing,
        place: replica::moves::Place {
            slot: s.slot,
            height: s.at.y.max(0),
            stand: [s.stand.x - s.at.x, s.stand.z - s.at.z],
        },
        point,
        facing,
        floor,
        more: s.more.clone(),
    };
    // The stand point on the floor, at the floor's height under the seat.
    let stand = place.stand().map(|p| Vec3::new(p.x, point.y - s.at.y, p.z));
    if stand_clear(view, buildings, ground, &mut place, point.y - s.at.y) {
        return Some((place, true, None));
    }
    let board = match stand {
        Ok(stand) if s.board > 0 && view.stand_near(floor, stand, 1, None).is_none() => {
            Some((s.board, stand))
        }
        _ => None,
    };
    Some((place, false, board))
}

/// Each place's line of holds (#7373) on the things of `town` whose entries `kinds` (or a creator's kind) declare one, by
/// thing and slot: each hold's offset from the slot's point in the thing's axes, µm, as `sim::slots::Slots::set_holds`
/// takes them, and its grips (#7525) as `set_grips` takes them.
pub fn holds(town: &Town, kinds: &[(String, Json)]) -> Vec<(Id, u64, Vec<Vec3>, Vec<Vec3>)> {
    let (mut found, _) = import_eden::body_slots(&town.tree, kinds);
    found.extend(creator_slots(&town.tree, kinds));
    found
        .into_iter()
        .filter(|s| !s.holds.is_empty())
        .map(|s| (s.thing, s.slot, s.holds, s.grips))
        .collect()
}

/// The body slots of the things of a creator's kind (#6877): those whose entry is none of `kinds` and whose kind is
/// defined in `tree` (`souls:kind`), each read from its own revision's record, as a god edit's places are
/// (`edit_places::Projection::prepare`), so a god's chair has its seat again after a restart.
fn creator_slots(
    tree: &replica::tree::Tree,
    kinds: &[(String, Json)],
) -> Vec<import_eden::BodySlot> {
    use replica::world_model::plain;
    let boot: std::collections::BTreeSet<&str> = kinds.iter().map(|(k, _)| plain(k)).collect();
    let mut records: std::collections::BTreeMap<String, Option<Json>> = Default::default();
    let mut out = Vec::new();
    let mut next = vec![tree.root()];
    while let Some(h) = next.pop() {
        next.extend(tree.children(h).unwrap_or(&[]).iter().copied());
        let Some(n) = tree.node(h) else { continue };
        let kind = n.kind().as_str();
        if boot.contains(import_eden::entry_name(kind, n.fields())) {
            continue;
        }
        let record = records
            .entry(kind.to_owned())
            .or_insert_with(|| replica::kinds::defined::entry_named(tree, kind));
        if let Some(entry) = record {
            out.extend(import_eden::body_slots_of(
                n.id(),
                kind,
                n.fields(),
                &[(kind.to_owned(), entry.clone())],
            ));
        }
    }
    out
}

/// Moves `place`'s stand point, on its floor at height `floor_y`, where a body can stand, as [`register`] does at
/// start-up and a god edit's places do when installed (`edit_places::Projection::install`): one no body can stand on
/// (under a table, inside the thing's own box) to the nearest clear place within a form's reach of it ([`clear_near`]),
/// one in a doorway's clearance out of it ([`out_of_passage`]). By a doorway, one that finds no such place, or finds it
/// in a passage or past the doorway from its slot, goes to clear ground round the slot on its own side ([`OwnSide`]);
/// with none there, it is left as the first two gave it. Whether it moved.
pub fn stand_clear(
    view: &sim::walk::town::View<'_>,
    buildings: &[sim::links::Building],
    ground: Id,
    place: &mut PlaceAt,
    floor_y: i64,
) -> bool {
    let (floor, point) = (place.floor, place.point);
    let Ok(stand) = place.stand().map(|p| Vec3::new(p.x, floor_y, p.z)) else {
        return false;
    };
    let [w, x, y, z] = place.facing.parts();
    // Its turn back; a half turn (w 0) is its own, with every sign changed (#5629).
    let Ok(back) = Quat::new(w, -x, -y, -z).or_else(|_| Quat::new(-w, x, y, z)) else {
        return false;
    };
    // A stand point in a doorway's clearance is one the spot tables never give a walker (N9): a walk to it ends
    // a ring out, beyond the sit's reach, so it is moved out of the doorway as a blocked one is moved clear.
    let passage = |p: Vec3| sim::walk::town::in_passage(buildings, &[], ground, floor, p);
    let blocked = view.stand_near(floor, stand, 1, None).is_none() || view.sealed(floor, stand);
    let clear = if blocked {
        clear_near(view, floor, stand)
    } else if passage(stand) {
        out_of_passage(view, floor, stand, point, &passage)
    } else {
        None
    };
    // By a doorway, the point stays on its slot's side of it (#8754).
    let side = OwnSide::new(view, buildings, ground, place, floor_y);
    let lost = |p: Vec3| passage(p) || side.across(p);
    let clear = if side.reaches(stand) && clear.map_or_else(|| blocked || lost(stand), lost) {
        side.clear(view, stand, &passage).or(clear)
    } else {
        clear
    };
    let Some(d) = clear.and_then(|c| back.rotate(Vec3::new(c.x - point.x, 0, c.z - point.z)).ok())
    else {
        return false;
    };
    place.place.stand = [d.x, d.z];
    true
}

/// What there is to stand on where a place is taken from ([`ground_at`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ground {
    /// Somebody can stand there.
    Found,
    /// Nobody can: no body the world has a walk map for has ground there that a walk reaches.
    Nothing,
    /// It could not be looked at: no walk map holds the place's floor, or its stand point cannot be read. Never taken
    /// for [`Ground::Nothing`].
    Unknown,
}

/// Whether somebody can stand where `place` is taken from, as it is registered ([`stand_clear`] or a boarding has moved
/// its stand point where it could, #8794): for one of the sizes `town` has a walk map for, the walk before a sit ends
/// within that step's reach of it ([`sim::walk::town::View::walk_end`], the act's own rule). Ground sealed off from the
/// world's entry is ground: a body already in there can use a place there, so such a place stays offered, and whether
/// there is a way to it is the walk's to answer. Map lookups only, no route search; the first that can ends it, the
/// standard body first. The one rule for every place of every thing, at a start, after a move and after an edit.
pub fn ground_at(town: &mut Town, place: &PlaceAt) -> Ground {
    use sim::controller::Stance;
    let ends: Vec<Vec3> = (0..place.most())
        .filter_map(|k| place.walk_end_of(k, Stance::Stand).ok())
        .collect();
    if ends.is_empty() || !town.surfaces.contains_key(&place.floor) {
        return Ground::Unknown;
    }
    let standard = replica::kinds::sizes::Size::Standard;
    let rest = replica::kinds::sizes::Size::ALL
        .into_iter()
        .filter(|s| *s != standard);
    for size in std::iter::once(standard).chain(rest) {
        let Ok(view) = town.view_for_size(size) else {
            continue;
        };
        let reach = skills::form_runner::SIT_REACH + size.reach_more_mm() * 1000;
        let stands = |end: &Vec3| {
            view.walk_end(place.floor, *end, reach, None, None, None, None)
                .is_ok()
        };
        if ends.iter().any(stands) {
            return Ground::Found;
        }
    }
    Ground::Nothing
}

/// The doorways round a place, and which side of each it is on (#8754): the side of the doorway's middle, along the way
/// through it, where its slot stands on the floor. Not where its thing's own middle is: a long thing (a pitch, a table
/// astride a doorway) has slots on both sides, each used from its own. Read from poses and links alone, never from a
/// name, a kind or a door.
struct OwnSide<'a> {
    tree: &'a replica::tree::Tree,
    place: &'a PlaceAt,
    /// The slot's point at the floor's height.
    slot: Vec3,
    doorways: Vec<Doorway<'a>>,
}

/// One doorway near a place, in the place's floor's frame.
struct Doorway<'a> {
    building: &'a sim::links::Building,
    /// The middle of its line, and the way through it, µm.
    middle: Vec3,
    through: [i64; 2],
    width: i64,
    /// Whether both its ends are on the place's floor: a door between two rooms of it, a gate on the ground. Only then
    /// is a point of that floor past it; beyond any other lies another floor, where no stand point of this one is.
    between: bool,
    /// The node whose frame its line and its building's boxes are read in: the open ground, or the building for one of
    /// its own floors, which lies above them in the tree and shares their frame, as its links' lines do.
    frame: Id,
    /// Its building's boxes, read once and only when asked.
    solids: std::cell::OnceCell<Vec<Solid>>,
}

impl Doorway<'_> {
    /// How far `p` lies past the doorway's middle along the way through it: its sign is the side `p` is on.
    fn past(&self, p: Vec3) -> i128 {
        let [x, z] = self.through;
        i128::from(p.x - self.middle.x) * i128::from(x)
            + i128::from(p.z - self.middle.z) * i128::from(z)
    }

    fn solids(&self, tree: &replica::tree::Tree) -> &[Solid] {
        self.solids
            .get_or_init(|| solids_in(tree, self.building.thing, self.frame))
    }
}

/// The boxes of `thing` and all it holds, in the frame of `above`, itself or a node above it.
fn solids_in(tree: &replica::tree::Tree, thing: Id, above: Id) -> Vec<Solid> {
    tree.handle(thing)
        .zip(tree.handle(above))
        .and_then(|(h, f)| sim::ground::scene::solids_under(tree, h, f).ok())
        .unwrap_or_default()
}

impl<'a> OwnSide<'a> {
    fn new(
        view: &'a sim::walk::town::View<'_>,
        buildings: &'a [sim::links::Building],
        ground: Id,
        place: &'a PlaceAt,
        floor_y: i64,
    ) -> Self {
        let (floor, point) = (place.floor, place.point);
        let reach = skills::form_runner::REACH;
        let mut doorways = Vec::new();
        for b in buildings {
            // A link's line is in its building's frame: read on the open ground or the building's own floors.
            if floor != ground && !b.floors.contains_key(&floor) {
                continue;
            }
            let framed = |p: Vec3| {
                if floor == ground {
                    b.place.point(p).unwrap_or(p)
                } else {
                    p
                }
            };
            for l in &b.links {
                if l.kind != sim::links::Kind::Doorway
                    || !l.ends.iter().flatten().any(|e| e.floor == floor)
                {
                    continue;
                }
                let (Some(&a), Some(&c)) = (l.line.first(), l.line.last()) else {
                    continue;
                };
                let (a, c) = (framed(a), framed(c));
                let middle = Vec3::new((a.x + c.x) / 2, 0, (a.z + c.z) / 2);
                let through = [c.x - a.x, c.z - a.z];
                // A stand point and the place it moves to each lie within a reach of the slot or of each other.
                if through != [0, 0] && sim::spots::flat(middle, point) <= l.width / 2 + 3 * reach {
                    doorways.push(Doorway {
                        building: b,
                        middle,
                        through,
                        width: l.width,
                        between: l.ends.iter().flatten().filter(|e| e.floor == floor).count() == 2,
                        frame: if floor == ground { ground } else { b.thing },
                        solids: std::cell::OnceCell::new(),
                    });
                }
            }
        }
        OwnSide {
            tree: view.tree,
            place,
            slot: Vec3::new(point.x, floor_y, point.z),
            doorways,
        }
    }

    /// Whether a doorway is near and the stand point `stand` is within a form's reach of its slot: one authored farther
    /// out is no step from its seat, so ground round the seat does not stand in for it.
    fn reaches(&self, stand: Vec3) -> bool {
        !self.doorways.is_empty()
            && sim::spots::flat(stand, self.slot) <= skills::form_runner::REACH
    }

    /// Whether `p` lies past a doorway from the slot: the straight way between them goes through the doorway, or
    /// through the wall it is in within a form's reach of it. Round the end of that wall is no way past it.
    fn across(&self, p: Vec3) -> bool {
        self.doorways.iter().filter(|d| d.between).any(|d| {
            let from = self.slot;
            let (a, b) = (d.past(from), d.past(p));
            if a.signum() * b.signum() >= 0 {
                return false;
            }
            // Where the straight way meets the doorway's middle line.
            let part = |u: i64, v: i64| {
                u + i64::try_from(i128::from(v - u) * a.abs() / (a.abs() + b.abs())).unwrap_or(0)
            };
            let x = Vec3::new(part(from.x, p.x), self.slot.y, part(from.z, p.z));
            let off = sim::spots::flat(x, d.middle);
            off <= d.width / 2
                || (off <= d.width / 2 + skills::form_runner::REACH
                    && d.solids(self.tree).iter().any(|s| {
                        !s.loose && spans(s, self.slot.y) && within_solid(s, x, body_half())
                    }))
        })
    }

    /// The clear ground nearest the slot within a form's reach of it on its own side, from which the straight
    /// step onto the slot crosses nothing but the thing ([`board_from`]), that a walk reaches, and no nearer the slot
    /// than `stand` is (#8794, as [`out_of_passage`]: a bed's mattress is not a solid, and nobody stands in it); `None`
    /// when none is.
    fn clear(
        &self,
        view: &sim::walk::town::View<'_>,
        stand: Vec3,
        passage: &dyn Fn(Vec3) -> bool,
    ) -> Option<Vec3> {
        let floor = self.place.floor;
        let own = solids_in(self.tree, self.place.thing, floor);
        let mut near = Vec::new();
        let mut read = std::collections::BTreeSet::new();
        for d in &self.doorways {
            if read.insert(d.building.thing) {
                near.extend_from_slice(d.solids(self.tree));
            }
        }
        let least = sim::spots::flat(stand, self.slot);
        let shut = |p: Vec3| {
            sim::spots::flat(p, self.slot) < least
                || passage(p)
                || self.across(p)
                || view.sealed(floor, p)
        };
        board_from(
            view,
            floor,
            self.slot,
            stand,
            skills::form_runner::REACH,
            (&own, &near),
            &shut,
        )
    }
}

/// Whether solid `s` stands between a step and a body's height above ground at height `y`.
fn spans(s: &Solid, y: i64) -> bool {
    s.y1 > y + BODY_SPAN.0 && s.y0 < y + BODY_SPAN.1
}

/// Half a standard body's radius, µm, as today's sit slide grows a solid (`TRANSITION_BODY`).
fn body_half() -> i64 {
    replica::kinds::sizes::Size::Standard.radius_mm() * 1000 / 2
}

/// The runs of the registered seats `places` that move with their cabins (N14, `sim::courses::rides::seat_runs`): each
/// ride's seats, from its entry in `kinds` (the one the thing names), carried onto the floor its seats are on, over that
/// floor's height (its surface for the standard body), on the ride's own clock from world time 0. Each is the thing's id and its seat's run; a thing whose
/// entry has no ride of two stops has none.
pub fn runs(
    town: &Town,
    kinds: &[(String, Json)],
    places: &[PlaceAt],
) -> Vec<(Id, sim::courses::rides::SeatRun)> {
    use replica::pose::Frame;
    let mut by_thing: std::collections::BTreeMap<Id, std::collections::BTreeMap<u64, PlaceAt>> =
        Default::default();
    for p in places {
        by_thing
            .entry(p.thing)
            .or_default()
            .insert(p.place.slot, p.clone());
    }
    let mut out = Vec::new();
    for (thing, registered) in by_thing {
        let Some(node) = town.tree.handle(thing).and_then(|h| town.tree.node(h)) else {
            continue;
        };
        let name = import_eden::entry_name(node.kind().as_str(), node.fields());
        let Some((_, entry)) = kinds.iter().find(|(k, _)| k == name) else {
            continue;
        };
        if entry.get("ride").is_none() {
            continue;
        }
        let Some(floor) = registered.values().next().map(|p| p.floor) else {
            continue;
        };
        let surface = town.surfaces.get(&floor);
        let frame = Frame {
            node: floor,
            slot: None,
        };
        let ground = |x: i64, z: i64| {
            let b = surface?
                .place(floor, frame, Vec3::new(x, 0, z), Quat::IDENTITY)
                .ok()?;
            Some(b.pose.position.y)
        };
        let Some(x) = town
            .tree
            .handle(thing)
            .zip(town.tree.handle(floor))
            .and_then(|(h, f)| sim::ground::scene::xform_to(&town.tree, h, f).ok())
        else {
            continue;
        };
        let to_floor = |p: Vec3| x.point(p).ok();
        for r in sim::courses::rides::seat_runs(entry, &registered, &to_floor, &ground, 0) {
            out.push((thing, r));
        }
    }
    out
}

/// The rides on `town`'s ground that fly a loop from their stop (their entry in `kinds`, the one the thing names, has a
/// ride that [`sim::courses::rides::Ride::loops_aloft`]) and have no course in the tree: a world seeded before its
/// rides flew (soul.game's Eden, whose launch balloon then had neither seats nor a course). Each with the course
/// `worldd seed` would give it from where it stands, over the terrain beneath it, its lap starting at world time 0;
/// the world starts it at its first tick ([`sim::slots::Slots::give_course`]).
pub fn rides_given(town: &Town, kinds: &[(String, Json)]) -> Vec<(Id, sim::courses::Course)> {
    let tree = &town.tree;
    let Some(ground) = tree.handle(town.ground) else {
        return Vec::new();
    };
    let terrain = sim::ground::Terrain::of(tree, town.ground).ok().flatten();
    tree.children(ground)
        .unwrap_or(&[])
        .iter()
        .filter_map(|&h| {
            let n = tree.node(h)?;
            if n.fields().contains_key(&replica::schedule::F_COURSE) {
                return None;
            }
            let name = import_eden::entry_name(n.kind().as_str(), n.fields());
            let (_, entry) = kinds.iter().find(|(k, _)| k == name)?;
            let ride = sim::courses::rides::Ride::of(entry)?;
            let home = n.place()?.position;
            let c = sim::courses::rides::course(
                &ride,
                home,
                |x, z| terrain.as_ref().and_then(|g| g.height_at(x, z)),
                0,
            )?;
            Some((n.id(), c))
        })
        .collect()
}

/// What the trips of the rides that fly a loop from their stop set back when they end (a balloon's `under_way`,
/// `sim::courses::rides::trip_ends`): each thing of `places` on a course whose entry in `kinds` has a ride that
/// [`sim::courses::rides::Ride::loops_aloft`], with its ends. Its trip ends when it next stands at its home, so a balloon
/// set off once is boarded again.
pub fn ride_trips(
    town: &Town,
    kinds: &[(String, Json)],
    places: &[PlaceAt],
) -> Vec<(Id, Vec<(u64, replica::encode::Value)>)> {
    let things: std::collections::BTreeSet<Id> = places.iter().map(|p| p.thing).collect();
    things
        .into_iter()
        .filter_map(|thing| {
            let node = town.tree.handle(thing).and_then(|h| town.tree.node(h))?;
            node.fields().get(&replica::schedule::F_COURSE)?;
            let name = import_eden::entry_name(node.kind().as_str(), node.fields());
            let (_, entry) = kinds.iter().find(|(k, _)| k == name)?;
            sim::courses::rides::Ride::of(entry)?
                .loops_aloft()
                .then_some(())?;
            let ends = sim::courses::rides::trip_ends(entry);
            (!ends.is_empty()).then_some((thing, ends))
        })
        .collect()
}

/// The nearest place to `at` (µm, `floor`'s frame) within [`skills::form_runner::REACH`] where a body may stand and that
/// a walk from the main ground reaches ([`sim::walk::town::View::sealed`]): never a pocket sealed off between things
/// (a bench 950 mm from its table), where a seat's walk would end `no-way` and a body rising would be shut in. The
/// nearest place ([`sim::spots::within`]) when it is not sealed; else the nearest on a 50 mm grid round `at`.
pub(crate) fn clear_near(view: &sim::walk::town::View<'_>, floor: Id, at: Vec3) -> Option<Vec3> {
    let first = view.stand_near(floor, at, skills::form_runner::REACH, None)?;
    clear_near_from(view, floor, at, first)
}

/// [`clear_near`] with its first step already taken: `first`, the nearest place to `at` within the reach where a body
/// may stand (`View::stand_near`), so a caller that has asked for it does not ask again (#7618).
pub(crate) fn clear_near_from(
    view: &sim::walk::town::View<'_>,
    floor: Id,
    at: Vec3,
    first: Vec3,
) -> Option<Vec3> {
    const STEP: i64 = 50_000;
    let reach = skills::form_runner::REACH;
    if !view.sealed(floor, first) {
        return Some(first);
    }
    let n = reach / STEP;
    let mut grid: Vec<(i64, i64, i64)> = (-n..=n)
        .flat_map(|i| (-n..=n).map(move |j| (i * i + j * j, i, j)))
        .filter(|(d, ..)| *d * STEP * STEP <= reach * reach)
        .collect();
    grid.sort_unstable();
    grid.into_iter().find_map(|(_, i, j)| {
        let p = Vec3::new(at.x + i * STEP, at.y, at.z + j * STEP);
        view.stand_near(floor, p, 1, None)
            .filter(|q| !view.sealed(floor, *q))
    })
}

/// The nearest place to `at` (µm, `floor`'s frame) within [`skills::form_runner::REACH`] where a body may stand, that
/// is out of every doorway and stair (`passage`) and no nearer the slot's point `slot_at` than `at` is (so not into the
/// thing: a bed's mattress is not a solid), on [`sim::spots::within`]'s rings; `None` when none is.
fn out_of_passage(
    view: &sim::walk::town::View<'_>,
    floor: Id,
    at: Vec3,
    slot_at: Vec3,
    passage: &dyn Fn(Vec3) -> bool,
) -> Option<Vec3> {
    let pitch = sim::spots::REACH_PITCH;
    let mut best: Option<(i64, Vec3)> = None;
    for ring in 1..=skills::form_runner::REACH / pitch {
        let n = 6_283 * ring / 1_000;
        for k in 0..n {
            let Ok(off) = replica::pose::Quat::from_yaw_mdeg(k * 360_000 / n)
                .and_then(|q| q.rotate(Vec3::new(0, 0, ring * pitch)))
            else {
                continue;
            };
            let Some(p) =
                view.stand_near(floor, Vec3::new(at.x + off.x, at.y, at.z + off.z), 1, None)
            else {
                continue;
            };
            let gap = sim::spots::flat(p, at);
            let out = sim::spots::flat(p, slot_at) >= sim::spots::flat(at, slot_at);
            if out && !passage(p) && best.is_none_or(|b| gap < b.0) {
                best = Some((gap, p));
            }
        }
        if best.is_some() {
            break;
        }
    }
    best.map(|b| b.1)
}

/// Between the samples of a boarding step's straight line, µm.
const BOARD_STEP: i64 = 50_000;

/// How far past a seat's boarding reach a solid's corner may be and still be tested against a boarding step, µm: a
/// solid's half diagonal (a solid larger than this reaching across from afar is not one of a seat's neighbours).
const BOARD_NEAR: i64 = 10_000_000;

/// A standing body's span above its ground, µm (today's sit slide: its `STEP` and the standard height): a solid wholly
/// below the step or above the head is stepped over or passed under.
const BODY_SPAN: (i64, i64) = (220_000, 1_750_000);

/// Where a body gets onto a seat whose stand point `stand` no body can stand on or near (a boat's side afloat, #1960):
/// the nearest clear ground to the seat's slot `slot` (µm, `floor`'s frame, at the stand point's height) within the
/// slot's boarding reach `board`, on [`sim::spots::within`]'s rings round the slot; out of every doorway and stair
/// (`passage`); from which the straight step onto the slot crosses no solid of `near` (the floor's solids round it)
/// that is not the thing's own (`own`), each grown by half a standard body's radius, between a step and a body's height
/// above the stand point's ground, as today's sit slide does (`slotTransitionIssue`). On a ring, the place nearest the
/// entry's stand point wins, so a boat is boarded from the side its entry names; ties by place. `None` when none is.
fn board_from(
    view: &sim::walk::town::View<'_>,
    floor: Id,
    slot: Vec3,
    stand: Vec3,
    board: i64,
    (own, near): (&[Solid], &[Solid]),
    passage: &dyn Fn(Vec3) -> bool,
) -> Option<Vec3> {
    let pitch = sim::spots::REACH_PITCH;
    let grow = body_half();
    let crossed = |p: Vec3| {
        let n = (sim::spots::flat(p, slot) / BOARD_STEP).max(1);
        (0..=n).all(|k| {
            let at = Vec3::new(
                p.x + (slot.x - p.x) * k / n,
                p.y,
                p.z + (slot.z - p.z) * k / n,
            );
            !near
                .iter()
                .filter(|s| spans(s, slot.y))
                .any(|s| within_solid(s, at, grow))
                || own.iter().any(|s| within_solid(s, at, grow))
        })
    };
    for ring in 1..=board / pitch {
        let n = 6_283 * ring / 1_000;
        let mut best: Option<(i64, Vec3)> = None;
        for k in 0..n {
            let Ok(off) = Quat::from_yaw_mdeg(k * 360_000 / n)
                .and_then(|q| q.rotate(Vec3::new(0, 0, ring * pitch)))
            else {
                continue;
            };
            let Some(p) = view.stand_near(
                floor,
                Vec3::new(slot.x + off.x, slot.y, slot.z + off.z),
                1,
                None,
            ) else {
                continue;
            };
            let gap = sim::spots::flat(p, stand);
            if sim::spots::flat(p, slot) <= board
                && best.is_none_or(|b| gap < b.0)
                && !passage(p)
                && crossed(p)
            {
                best = Some((gap, p));
            }
        }
        if best.is_some() {
            return best.map(|b| b.1);
        }
    }
    None
}

/// Whether `at` (x and z, µm) lies within `grow` of the solid `s`'s box, its four corners in order round it.
fn within_solid(s: &Solid, at: Vec3, grow: i64) -> bool {
    let p = [at.x, at.z];
    let mut inside = true;
    let mut gap = i64::MAX;
    for i in 0..4 {
        let (a, b) = (s.ring[i], s.ring[(i + 1) % 4]);
        let cross = i128::from(b[0] - a[0]) * i128::from(p[1] - a[1])
            - i128::from(b[1] - a[1]) * i128::from(p[0] - a[0]);
        if (cross < 0) != (signed_area(s) < 0) && cross != 0 {
            inside = false;
        }
        gap = gap.min(sim::spots::to_segment(
            Vec3::new(p[0], 0, p[1]),
            Vec3::new(a[0], 0, a[1]),
            Vec3::new(b[0], 0, b[1]),
        ));
    }
    inside || gap <= grow
}

/// Twice the signed area of the solid's ring: its winding.
fn signed_area(s: &Solid) -> i128 {
    (0..4)
        .map(|i| {
            let (a, b) = (s.ring[i], s.ring[(i + 1) % 4]);
            i128::from(a[0]) * i128::from(b[1]) - i128::from(b[0]) * i128::from(a[1])
        })
        .sum()
}
