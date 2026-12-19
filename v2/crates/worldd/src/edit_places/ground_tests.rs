//! #8794: a place nobody can stand at to take it is not offered, not counted free and not chosen; asked for by name it
//! is refused at once, with the way out; it is offered again as soon as its thing, or what stood in the way, has moved.
//! Before, it was offered and the Soul was refused `souls:no-way` after it had chosen it.
//!
//! Flat ground with walls on it and one of the library's things among them (`content/kinds`, as they are): a card table
//! (four places, one on each side) and a bench (two places, both on its front). Moves are parts as an ordinary act or a
//! creator's edit commits them, cut and installed as the running world does (`Town::rebuild_on`, `Town::install`), then
//! followed and judged by the functions the clock calls (`edit_places::follow`, `edit_places::judge_ground`).

use std::collections::{BTreeMap, BTreeSet};

use super::{follow, judge_ground};
use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest};
use replica::encode::{Value, encode};
use replica::ids::{Id, Scope};
use replica::pose::{Frame, Pose, Quat, Vec3};
use replica::rules::json::{self, Value as Json};
use replica::world_model::Audience;
use sim::controller::Controller;
use sim::slots::{PLACE_NO_GROUND, PlaceAt, Slots};
use sim::walk::town::Town;

/// One thing of the world: its name, its kind (`wall`, or a file of `content/kinds`), its place on the ground, mm, its
/// turn, millidegrees, and its boxes.
#[derive(Clone)]
struct Thing(&'static str, &'static str, [i64; 2], i64, String);

/// A wall `w` by `d` mm (halves) and 2 m high.
fn wall(name: &'static str, at: [i64; 2], [w, d]: [i64; 2]) -> Thing {
    Thing(name, "wall", at, 0, format!("[0,0,{w},{d},0,0,2000]"))
}

/// The card table and its chairs, as one box.
fn table(at: [i64; 2], yaw: i64) -> Thing {
    Thing(
        "it",
        "games/card_table",
        at,
        yaw,
        "[0,0,840,840,0,0,940]".into(),
    )
}

fn bench(at: [i64; 2], yaw: i64) -> Thing {
    let solids = "[-720,0,20,235,0,15,425],[720,0,20,235,0,15,425],[0,-240,772,52,0,369,871]";
    Thing("it", "seating/bench", at, yaw, solids.into())
}

/// The world as the clock holds it.
struct World {
    town: Town,
    slots: Slots,
    c: Controller,
    entries: Json,
    kinds: Vec<(String, Json)>,
    ids: BTreeMap<String, Id>,
}

fn facts(things: &[Thing]) -> (import_eden::Import, Vec<(String, Json)>) {
    let zeros = |n: usize| "A".repeat(n / 3 * 4) + ["", "AA==", "AAA="][n % 3];
    let mut tiles = Vec::new();
    for (x, z) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
        tiles.push(format!(
            r#"{{"tx":{x},"tz":{z},"heights":"{}","classes":"{}"}}"#,
            zeros(17 * 17 * 4),
            zeros(256)
        ));
    }
    let named = |kind: &str| kind.rsplit('/').next().unwrap().to_owned();
    let mut defs = BTreeMap::new();
    let mut kinds = Vec::new();
    let mut out = Vec::new();
    for Thing(id, kind, [x, z], yaw, solids) in things {
        let name = named(kind);
        if defs.insert(name.clone(), ()).is_none() && *kind != "wall" {
            let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../content/kinds");
            let text = std::fs::read_to_string(format!("{root}/{kind}.json")).unwrap();
            kinds.push((format!("eden:{name}"), json::parse(&text).unwrap()));
        }
        out.push(format!(
            r#"{{"id":"{id}","def":"core-{name}@1","ref":"core-{name}@1","parent":null,"pose":[{x},0,{z},{yaw}],
                "world":[{x},0,{z},{yaw}],"scale_ppm":1000000,"name":"{id}","entry":"eden:{name}","solids":[{solids}]}}"#
        ));
    }
    let defs: Vec<_> = defs
        .keys()
        .enumerate()
        .map(|(k, name)| {
            format!(
                r#"{{"ref":"core-{name}@1","hash":"{}","name":"eden:{name}","form":"point"}}"#,
                format!("{:02x}", 0x10 + k).repeat(32)
            )
        })
        .collect();
    let text = format!(
        r#"{{"format":"souls/import-eden/1","kinds":[{}],"things":[{}],"doors":[],
            "places":[{{"id":"park","of":"area","kind":"park","name":"park","polygon":[[-16000,-16000],[15999,-16000],[15999,15999],[-16000,15999]]}}],
            "bake":{{}},"byRef":{{}},"ground":{{"tileM":16,"tiles":[{}]}}}}"#,
        defs.join(","),
        out.join(","),
        tiles.join(",")
    );
    let im = import_eden::load(&text).expect("the world loads");
    // The entry's stand points clear of its own boxes, as a world is seeded.
    import_eden::clear_stand_points(&im, &mut kinds);
    (im, kinds)
}

impl World {
    fn new(things: &[Thing]) -> World {
        let (im, kinds) = facts(things);
        let ids = im.nodes.iter().map(|(n, i)| (n.clone(), *i)).collect();
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let next = im.tree.to_state().next;
        let doors = sim::links::Doors::new(header, im.rules, next);
        let town = Town::new(im.tree, im.nodes["ground"], doors).unwrap();
        World::open(town, kinds, ids)
    }

    /// The world opened on `town`'s tree: its places registered as a start does, and judged as its first tick does.
    fn open(mut town: Town, kinds: Vec<(String, Json)>, ids: BTreeMap<String, Id>) -> World {
        town.set_entry(Vec3::new(-14_000_000, 0, -14_000_000));
        let mut slots = Slots::new();
        for p in crate::places::register(&mut town, &kinds).0 {
            slots.add(p).unwrap();
        }
        let mut w = World {
            town,
            slots,
            c: Controller::new(),
            entries: Json::Obj(kinds.clone()),
            kinds,
            ids,
        };
        w.judge(&BTreeSet::new(), true);
        w
    }

    /// The same world opened again from its tree, as after a restart or a replay of its log.
    fn opened_again(&self) -> World {
        let d = &self.town.doors;
        let doors = sim::links::Doors::new(d.header.clone(), d.rules.clone(), d.next);
        let town = Town::new(self.town.tree.frozen(), self.town.ground, doors).unwrap();
        World::open(town, self.kinds.clone(), self.ids.clone())
    }

    fn id(&self, name: &str) -> Id {
        self.ids[name]
    }

    fn judge(&mut self, things: &BTreeSet<Id>, every: bool) -> BTreeSet<Id> {
        let tree = self.town.tree.frozen();
        judge_ground(
            &mut self.slots,
            &mut self.town,
            &self.c,
            &tree,
            &self.entries,
            things,
            every,
        )
    }

    /// Thing `name` put at `to` on the ground, mm, by one part; then what the clock does in that tick.
    fn put(&mut self, name: &str, to: [i64; 2]) -> BTreeSet<Id> {
        self.install(name, to);
        self.follow(name)
    }

    /// The part alone: committed and its ground installed.
    fn install(&mut self, name: &str, [x, z]: [i64; 2]) {
        let (thing, t) = (self.id(name), &mut self.town);
        let n = t.tree.node(t.tree.handle(thing).unwrap()).unwrap();
        let place = n.place().unwrap();
        let from = Frame {
            node: n.parent().unwrap(),
            slot: n.slot(),
        };
        let pose = Pose {
            frame: from,
            position: Vec3::new(x * 1000, place.position.y, z * 1000),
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
            body: Body::Changes(vec![ChangeRec {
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
        let part = Part::read(&bytes).unwrap();
        let mut base = t.tree.frozen();
        let (header, versions, basis) = (t.doors.header.clone(), t.versions.clone(), t.basis());
        let cut = Town::rebuild_on(&mut base, &header, t.ground, &versions, &basis, &part).unwrap();
        t.install(cut, &part)
            .unwrap_or_else(|e| panic!("{}: {}", e.name, e.detail));
    }

    /// What the clock does after a tick that moved `name`, and the things it files again: those registered again and
    /// those whose places are judged otherwise.
    fn follow(&mut self, name: &str) -> BTreeSet<Id> {
        let moved = BTreeSet::from([self.id(name)]);
        let tree = self.town.tree.frozen();
        let mut again = follow(
            &mut self.slots,
            &mut self.town,
            &self.c,
            &tree,
            &self.entries,
            &moved,
        );
        let judged = self.judge(&again, false);
        again.extend(judged);
        again
    }

    /// `it`'s slots that are offered: those with a free place.
    fn offered(&self) -> Vec<u64> {
        let it = self.id("it");
        let of = self.slots.places_of(it).map(|p| p.place.slot);
        of.filter(|s| !self.slots.free_places(it, *s).is_empty())
            .collect()
    }
}

/// #8794, from the read of #8787: a creator sets a seat by a door between two rooms of one floor, its stand point just
/// past the door. The edit is accepted, and the place it installs is taken from the seat's own side of the door, out of
/// its passage, where somebody can stand and no nearer the seat than its own stand point was; from either side of the
/// door.
#[test]
fn a_creators_seat_by_a_door_between_two_rooms_is_taken_from_its_own_side() {
    use replica::edit::Ref;
    let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
    let (ground, floor) = (im.nodes["ground"], im.nodes["building/floor-0"]);
    let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
    let next = im.tree.to_state().next;
    let doors = sim::links::Doors::new(header, im.rules, next);
    let mut town = Town::new(im.tree, ground, doors).unwrap();
    town.set_entry(Vec3::ZERO);
    let buildings = town.buildings.clone();
    let between = |l: &&sim::links::Link| {
        l.kind == sim::links::Kind::Doorway
            && l.ends.iter().flatten().filter(|e| e.floor == floor).count() == 2
    };
    let links = buildings.iter().flat_map(|b| &b.links);
    let doorways: Vec<_> = links.filter(between).cloned().collect();
    assert!(!doorways.is_empty(), "a door between two rooms");
    let reach = super::seat_reach(&[]).min(skills::form_runner::SIT_REACH);
    for l in &doorways {
        for turned in [false, true] {
            let (mut a, mut b) = (l.line[0], *l.line.last().unwrap());
            if turned {
                std::mem::swap(&mut a, &mut b);
            }
            let middle = Vec3::new((a.x + b.x) / 2, a.y, (a.z + b.z) / 2);
            let long = sim::spots::flat(a, b);
            // `mm` from the door's middle toward `a`'s side, along the way through it.
            let off = |mm: i64| {
                let along = |u: i64, v: i64| (u - v) * mm * 1000 / long;
                Vec3::new(middle.x + along(a.x, b.x), a.y, middle.z + along(a.z, b.z))
            };
            let (slot, stand) = (off(800), off(-200));
            let thing = Id::new(Scope([0x79; 16]), 1).unwrap();
            let at = PlaceAt {
                thing,
                place: replica::moves::Place {
                    slot: 1,
                    height: 0,
                    stand: [stand.x - slot.x, stand.z - slot.z],
                },
                point: slot,
                facing: Quat::IDENTITY,
                floor,
                more: Vec::new(),
                turns: Vec::new(),
            };
            let mut edit = super::Projection(
                vec![(
                    Ref::Node(thing),
                    vec![(at, Ref::Node(floor))],
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                    Vec::new(),
                )],
                Vec::new(),
                None,
            );
            edit.passages(&town.view(), &buildings, ground, reach)
                .unwrap_or_else(|r| panic!("accepted: {}: {}", r.name, r.detail));
            let mut slots = Slots::new();
            edit.install(&mut slots, &BTreeMap::new(), Some(&mut town))
                .unwrap();
            let now = slots.place(thing).expect("installed");
            let end = now.walk_end().unwrap();
            let side = |p: Vec3| {
                i128::from(p.x - middle.x) * i128::from(a.x - b.x)
                    + i128::from(p.z - middle.z) * i128::from(a.z - b.z)
            };
            assert!(side(end) > 0, "past the door: {end:?} from {slot:?}");
            // No nearer the slot than its own stand point: nobody stands in what the body lies or sits on.
            assert!(
                sim::spots::flat(end, slot) >= sim::spots::flat(stand, slot),
                "{end:?} from {slot:?}, before {stand:?}"
            );
            let view = town.view();
            assert!(view.stand_near(floor, end, 1, None).is_some() && !view.sealed(floor, end));
            assert!(
                !sim::walk::town::in_passage(&buildings, &[], ground, floor, end),
                "in the doorway: {end:?}"
            );
            let found = crate::places::ground_at(&mut town, now);
            assert_eq!(found, crate::places::Ground::Found);
        }
    }
}

/// #8794, from the read of #8787: no slot of the library with a boarding reach has its stand point within the reach in
/// which a doorway's own side is looked at (`places::stand_clear`), so boarding from clear ground is tried for each as
/// it was before #8754.
#[test]
fn no_boarded_slot_of_the_library_is_moved_to_a_doorways_own_side() {
    fn read(dir: &std::path::Path, out: &mut Vec<(String, Json)>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                read(&p, out);
            } else if p.extension().is_some_and(|e| e == "json") {
                let v = json::parse(&std::fs::read_to_string(&p).unwrap()).unwrap();
                if let Some(kind) = v.get("kind").and_then(Json::str) {
                    out.push((kind.to_owned(), v.clone()));
                }
            }
        }
    }
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../content/kinds");
    let mut kinds = Vec::new();
    read(std::path::Path::new(root), &mut kinds);
    let thing = Id::new(Scope([0x79; 16]), 1).unwrap();
    let mut boarded = 0;
    for (kind, entry) in &kinds {
        let of = [(kind.clone(), entry.clone())];
        for s in import_eden::body_slots_of(thing, kind, &BTreeMap::new(), &of) {
            if s.board > 0 {
                boarded += 1;
                let far = sim::spots::flat(s.stand, s.at);
                let reach = skills::form_runner::REACH;
                assert!(far > reach, "{kind} slot {}: {far} um", s.slot);
            }
        }
    }
    assert!(boarded > 0, "the library has boarded slots");
}

/// An alcove in front of the origin, `half` mm to each side of its middle line and 4 m deep, in a block so thick that
/// the ground past it is no step from a place in the alcove.
fn alcove(half: i64) -> Vec<Thing> {
    vec![
        wall("behind", [0, -1_400], [6_000, 1_500]),
        wall("left", [-half - 1_500, 2_000], [1_500, 2_000]),
        wall("right", [half + 1_500, 2_000], [1_500, 2_000]),
    ]
}

/// A body that holds no place.
fn nobody() -> Id {
    Id::new(Scope([1; 16]), 1).unwrap()
}

/// The place of `it` in `slot` is refused by name with the way out.
fn refused(w: &World, slot: u64) {
    let why = w.slots.ground_refused(nobody(), w.id("it"), Some(slot));
    let why = why.expect("nobody can stand there");
    assert_eq!(why.name, PLACE_NO_GROUND);
    assert!(
        why.detail.contains(&format!("slot {slot} of")) && why.detail.contains("next: move the"),
        "{}",
        why.detail
    );
}

/// Every place of `it` stands where a start would register it, and is offered as a start would offer it.
fn as_a_start_reads(w: &World) {
    let (it, again) = (w.id("it"), w.opened_again());
    assert_eq!(w.offered(), again.offered(), "offered the same");
    let of = |w: &World| w.slots.places_of(it).cloned().collect::<Vec<_>>();
    assert_eq!(of(w), of(&again), "taken from the same ground");
}

/// A card table pushed against the back of an alcove: its place on the wall's side is not offered, not counted and not
/// chosen; its three others stay. Out on the open ground it offers all four; pushed back, three again. Opened again at
/// each step, the world offers the same.
#[test]
fn a_tables_side_against_a_wall_is_not_offered_until_it_is_moved_away() {
    let mut things = alcove(940);
    things.push(table([0, 990], 0));
    let mut w = World::new(&things);
    let it = w.id("it");
    assert_eq!(w.offered(), [2, 3, 4], "the wall's side is not");
    assert!(w.slots.full(it, 1) && w.slots.holders(it).is_empty());
    refused(&w, 1);
    assert!(w.slots.ground_refused(nobody(), it, Some(2)).is_none());
    // A body nearest the wall's side is given another.
    assert_ne!(
        w.slots.free(&w.c, Id::new(Scope([1; 16]), 1).unwrap(), it),
        Some(1)
    );
    as_a_start_reads(&w);

    assert!(w.put("it", [0, 8_000]).contains(&it));
    assert_eq!(w.offered(), [1, 2, 3, 4], "moved away");
    assert!(w.slots.ground_refused(nobody(), it, None).is_none());
    as_a_start_reads(&w);

    w.put("it", [0, 990]);
    assert_eq!(w.offered(), [2, 3, 4], "pushed back");
    as_a_start_reads(&w);
}

/// The same for a bench, which nobody moves: something wide set down close before it takes the ground both its places
/// are taken from; taken away, both are offered again. What is set down out of the way changes nothing, and the one
/// place left when only the other's ground is taken stays.
#[test]
fn a_bench_shut_in_by_another_thing_is_offered_again_when_that_moves() {
    let mut things = alcove(900);
    things.push(bench([0, 450], 0));
    things.push(wall("crate", [0, 9_000], [800, 900]));
    let mut w = World::new(&things);
    let it = w.id("it");
    assert_eq!(w.offered(), [1, 2]);
    assert!(
        w.put("crate", [0, 12_000]).is_empty(),
        "far: nothing changed"
    );

    assert_eq!(w.put("crate", [0, 1_700]), BTreeSet::from([it]));
    assert_eq!(w.offered(), [0_u64; 0], "nobody can stand before it");
    refused(&w, 1);
    refused(&w, 2);
    as_a_start_reads(&w);

    assert_eq!(w.put("crate", [0, 9_000]), BTreeSet::from([it]));
    assert_eq!(w.offered(), [1, 2], "what stood in the way has moved");
    as_a_start_reads(&w);
}

/// A look that fails never takes a place back: with no walk map for its floor, it is not known to have no ground, and it
/// stays offered.
#[test]
fn a_place_that_could_not_be_looked_at_stays_offered() {
    use crate::places::{Ground, ground_at};
    let mut things = alcove(940);
    things.push(table([0, 990], 0));
    let mut w = World::new(&things);
    let it = w.id("it");
    let at = w.slots.place_in(it, 1).unwrap().clone();
    assert_eq!(ground_at(&mut w.town, &at), Ground::Nothing);
    let off = PlaceAt {
        floor: w.id("behind"),
        ..at
    };
    assert_eq!(ground_at(&mut w.town, &off), Ground::Unknown);
    let mut slots = Slots::new();
    slots.add(off).unwrap();
    w.slots = slots;
    w.judge(&BTreeSet::new(), true);
    assert_eq!(w.offered(), [1]);
}

/// What it costs on the clock's thread, with every place of the world counted: a tick that cut no ground asks one
/// question; a move looks only at the thing moved and the places taken from the ground it changed.
#[test]
fn only_the_places_by_changed_ground_are_looked_at() {
    let mut things = vec![table([-10_000, -10_000], 0)];
    things.push(wall("crate", [10_000, 10_000], [400, 400]));
    let mut w = World::new(&things);
    assert!(!w.town.was_recut());
    w.install("crate", [10_000, 12_000]);
    let cut = w.town.take_recut();
    assert!(!cut.whole && !cut.squares.is_empty(), "{cut:?}");
    let ground = w.town.ground;
    assert!(w.slots.on_ground(ground, &cut).is_empty(), "{cut:?}");
    w.install("crate", [-10_000, -7_000]);
    let cut = w.town.take_recut();
    assert_eq!(w.slots.on_ground(ground, &cut).len(), 4, "{cut:?}");
}
