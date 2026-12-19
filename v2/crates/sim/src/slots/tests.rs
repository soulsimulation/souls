//! B3's checks (#2682) on one chair: one body per seat whatever the order, the seat released when a sit is cancelled
//! before contact and when its holder rises, a body never stuck when a sit is cancelled after contact or a rise
//! before it, a seat above reach refused by name, and the nearest clear spot. The
//! 300-seat hall is the `seats` bench (`v2/tools/bench/src/seats.rs`).

use std::collections::BTreeMap;
use std::path::Path;

use replica::bodies::{Class, Family};
use replica::effects::fixture_bytes;
use replica::encode::{Name, Value, decode};
use replica::ids::{Id, Minter, Scope};
use replica::kinds::sizes::Size;
use replica::moves::{Effector, Move, Place};
use replica::pose::{Frame, Quat, Support, Vec3, fixture};
use replica::world_model::show;

use super::{
    PlaceAt, Request, STANDARD_BUILD, STANDARD_REACH, Slots, check_place_reach, clear_spot,
    seated_shape, standing_reach,
};
use crate::controller::{Controller, Part, Stance};
use crate::ground::Piece;
use crate::mover::Surface;
use crate::moves::{Moves, Reach, load};
use crate::timers::DueList;

const FAMILIES: &str = include_str!("../../../replica/fixtures/bodies/families.diag");
const CHAIR: &str = include_str!("../../../replica/fixtures/seats/chair.diag");

fn value(text: &str) -> Value {
    decode(&fixture_bytes(text).expect("bytes"))
        .expect("decodes")
        .value
}

fn mv(name: &str) -> Move {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../replica/fixtures/moves");
    load(&dir)
        .expect("the fixture moves")
        .into_iter()
        .find(|m| m.name.as_str() == name)
        .expect("in the fixtures")
}

fn family() -> Family {
    let Value::Array(fs) = value(FAMILIES) else {
        panic!("a list")
    };
    fs.iter()
        .map(|f| Family::from_value(f).expect("a family"))
        .find(|f| f.resources.iter().any(|r| r.class == Class::Manipulator))
        .expect("a family with legs and hands")
}

/// Each body's point (its feet, or its seat's point while it is in one) and each named point of the chair, µm.
struct Geo(BTreeMap<Id, Vec3>, BTreeMap<&'static str, Vec3>);

impl Reach for Geo {
    fn distance(
        &self,
        body: Id,
        _: &Effector,
        _: Option<&Name>,
        _: Id,
        point: &Name,
    ) -> Option<i64> {
        let (a, b) = (self.0.get(&body)?, self.1.get(point.as_str())?);
        let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
        i64::try_from((d(a.x, b.x) + d(a.y, b.y) + d(a.z, b.z)).isqrt()).ok()
    }
}

struct World {
    c: Controller,
    due: DueList,
    mint: Minter,
    moves: Moves,
    slots: Slots,
    floors: BTreeMap<Id, Surface>,
    chair: Id,
    bodies: Vec<Id>,
    /// Reach on the floor's plane, as the served world asks it (#3600): see [`World::geo`].
    flat: bool,
    /// Reach as `worldd::bodies` measures it (#6823): a sit's and a rise's both to the seat's stand point, a seated
    /// body's from that stand point, so a stand point metres from its seat (a boat's) is within reach.
    served: bool,
    /// Water on the floor (E11d), each `[x0, z0, x1, z1]` µm: what a climb out may pass over.
    water: Vec<[i64; 4]>,
    /// Floor sealed off from the main ground, each `[x0, z0, x1, z1]` µm: where a climb out never lands.
    sealed: Vec<[i64; 4]>,
    /// The floor serves every body class, not the standard one alone (#7469: a large body rising).
    every_class: bool,
}

const FLOOR: i64 = 5_000_000;

fn world(place: Place) -> World {
    let point = Vec3::new(0, place.height, 0);
    world_with(place, point, -5_000, 300_000)
}

/// A chair of `place` with its slot at `point` on a floor from z `front` mm to 5 m (the floor's walkable piece, as
/// clearance cut it), with the first body at z `at` µm, 100 mm west of the chair's line, and the second out of the
/// first's way to the seat (P4e R1): 300 mm east of the chair and 200 mm behind its slot, within a sit's reach of it,
/// or, where the floor does not reach behind the chair, 1.2 m east at z `at`.
fn world_with(place: Place, point: Vec3, front: i32, at: i64) -> World {
    let floor = fixture(1);
    let corners = vec![
        [-5_000, 0, front],
        [5_000, 0, front],
        [5_000, 0, 5_000],
        [-5_000, 0, 5_000],
    ];
    let surface = Surface::new(
        floor,
        vec![Piece {
            outline: vec![corners.clone()],
            vertices: corners,
            triangles: vec![[0, 2, 1], [0, 3, 2]],
            ground: crate::gaits::Ground::Dry,
        }],
    );
    let mut mint = Minter::new(Scope([0xb3; 16]));
    let chair = mint.mint().expect("id");
    let mut c = Controller::new();
    let mut bodies = Vec::new();
    // The first body by the chair's stand point, 100 mm west of its line; the second out of its way.
    let behind = point.z - 200_000;
    let second = if behind >= i64::from(front) * 1000 + 300_000 {
        Vec3::new(300_000, 0, behind)
    } else {
        Vec3::new(1_200_000, 0, at)
    };
    for p in [Vec3::new(-100_000, 0, at), second] {
        let id = mint.mint().expect("id");
        let frame = Frame {
            node: floor,
            slot: None,
        };
        let placed = surface.place(id, frame, p, Quat::IDENTITY).expect("placed");
        c.add(family(), placed).expect("added");
        bodies.push(id);
    }
    let mut slots = Slots::new();
    slots
        .add(PlaceAt {
            thing: chair,
            point,
            place,
            facing: Quat::IDENTITY,
            floor,
            more: Vec::new(),
            turns: Vec::new(),
        })
        .expect("a place");
    World {
        c,
        due: DueList::new(),
        mint,
        moves: Moves::new(),
        slots,
        floors: BTreeMap::from([(floor, surface)]),
        chair,
        bodies,
        flat: false,
        served: false,
        water: Vec::new(),
        sealed: Vec::new(),
        every_class: false,
    }
}

impl World {
    /// Each body's and named point's distance; with `flat`, on the floor's plane: the served world's reach is
    /// horizontal, from the body to the seat's stand point (`worldd::bodies` asks it at height 0), so a seat's height
    /// is the standing reach's alone (#3600).
    fn geo(&self) -> Geo {
        let Geo(mut bodies, mut points) = self.geo3();
        if self.served {
            let stand = points["souls:stand"];
            points.insert("souls:slot", stand);
            for (b, p) in bodies.iter_mut() {
                if self
                    .c
                    .body(*b)
                    .is_some_and(|x| x.pose.support == Support::Slot)
                {
                    *p = stand;
                }
            }
        }
        if !self.flat {
            return Geo(bodies, points);
        }
        let flat = |p: Vec3| Vec3::new(p.x, 0, p.z);
        Geo(
            bodies.into_iter().map(|(b, p)| (b, flat(p))).collect(),
            points.into_iter().map(|(n, p)| (n, flat(p))).collect(),
        )
    }

    fn geo3(&self) -> Geo {
        let at = self.slots.place(self.chair).expect("the chair");
        let stand = at.stand().expect("a stand point");
        let points = BTreeMap::from([("souls:slot", at.point), ("souls:stand", stand)]);
        let bodies = self
            .bodies
            .iter()
            .map(|&b| {
                let p = self.c.body(b).expect("a body").pose;
                (
                    b,
                    if p.support == Support::Slot {
                        at.point
                    } else {
                        p.position
                    },
                )
            })
            .collect();
        Geo(bodies, points)
    }

    /// Fires every timer due before `until`, each against the world as it stands.
    fn run(&mut self, until: i64) {
        while let Some(t) = self.due.fire(until) {
            let geo = self.geo();
            let w = &mut *self;
            w.slots
                .fire(
                    &mut w.c,
                    &mut w.due,
                    &mut w.mint,
                    &mut w.moves,
                    &geo,
                    &w.floors,
                    &t,
                )
                .expect("a move's timer");
        }
    }

    fn sit(
        &mut self,
        order: &[usize],
        m: &Move,
    ) -> Vec<(Id, Result<u64, replica::effects::Refusal>)> {
        let geo = self.geo();
        let reqs: Vec<Request> = order
            .iter()
            .map(|&i| Request {
                body: self.bodies[i],
                thing: self.chair,
                slot: None,
                mv: m,
                stance: Stance::Sit,
            })
            .collect();
        let w = &mut *self;
        w.slots.commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            &w.floors,
            &reqs,
            0,
        )
    }
}

fn chair() -> Place {
    Place::from_value(&value(CHAIR)).expect("the chair's place")
}

#[test]
fn edited_places_retire_only_when_unoccupied_and_preserve_hold_indexes() {
    let mut w = world(chair());
    let original = w.slots.place(w.chair).unwrap().clone();
    w.slots.replace(w.chair, Vec::new()).unwrap();
    assert!(w.slots.place(w.chair).is_none());
    w.slots.replace(w.chair, vec![original.clone()]).unwrap();
    w.sit(&[0], &mv("souls:sit"))[0].1.as_ref().unwrap();
    let body = w.bodies[0];
    assert_eq!(
        w.slots.replace(w.chair, Vec::new()).unwrap_err().name,
        "place-taken"
    );
    assert_eq!(
        w.slots.replace(w.chair, vec![original]).unwrap_err().name,
        "place-taken"
    );
    assert_eq!(w.slots.holder_in(w.chair, 1), Some(body));
    assert_eq!(w.slots.held_by(body), Some(w.chair));
    assert_eq!(w.slots.held_place(body).unwrap().place.slot, 1);
    assert_eq!(w.slots.places(), 1);
}

/// #8385: a thing moved by an ordinary act has its places where it rests now. `follow` changes only that thing's
/// places: an occupied one is never moved under its body, and other things' places, lines of holds and holds stay.
#[test]
fn i8385_a_moved_things_places_follow_it_unless_occupied() {
    let mut w = world(chair());
    let original = w.slots.place(w.chair).unwrap().clone();
    // A second thing with a place and a line of holds, which nobody moves.
    let other = w.mint.mint().expect("id");
    let unmoved = PlaceAt {
        thing: other,
        point: Vec3::new(3_000_000, original.point.y, 3_000_000),
        ..original.clone()
    };
    w.slots.add(unmoved.clone()).expect("a second place");
    let line = vec![Vec3::new(0, 100_000, 0)];
    w.slots.set_holds(other, unmoved.place.slot, line.clone());
    w.slots
        .set_holds(w.chair, original.place.slot, line.clone());

    // Moved 2 m east and turned a quarter: the place is there, at the same slot, and nothing else changed.
    let moved = PlaceAt {
        point: Vec3::new(2_000_000, original.point.y, 1_000_000),
        facing: Quat::from_yaw_mdeg(90_000).expect("a quarter turn"),
        ..original.clone()
    };
    assert!(w.slots.follow(w.chair, vec![moved.clone()]));
    assert_eq!(w.slots.place(w.chair), Some(&moved));
    assert_eq!(w.slots.place(other), Some(&unmoved), "an unmoved thing");
    assert_eq!(w.slots.holds_of(other, unmoved.place.slot), &line[..]);
    assert_eq!(w.slots.holds_of(w.chair, original.place.slot), &line[..]);
    assert_eq!(w.slots.places(), 2);

    // Nothing to follow, another thing's place, or one slot twice: refused whole, the places as they were.
    assert!(!w.slots.follow(w.chair, Vec::new()));
    assert!(!w.slots.follow(w.chair, vec![unmoved.clone()]));
    assert!(
        !w.slots
            .follow(w.chair, vec![original.clone(), original.clone()])
    );
    assert_eq!(w.slots.place(w.chair), Some(&moved));

    // Back where the bodies stand, and being taken: a place is never moved from before a body on its way into it.
    assert!(w.slots.follow(w.chair, vec![original.clone()]));
    w.sit(&[0], &mv("souls:sit"))[0].1.as_ref().unwrap();
    let body = w.bodies[0];
    assert!(
        !w.slots.follow(w.chair, vec![moved.clone()]),
        "while taking"
    );
    assert_eq!(w.slots.place(w.chair), Some(&original));
    w.run(i64::MAX);
    // #8726: settled in it, the body went with the thing: the place is where both are, its hold as it was.
    assert!(w.slots.follow(w.chair, vec![moved.clone()]), "while seated");
    assert_eq!(w.slots.place(w.chair), Some(&moved));
    assert_eq!(w.slots.holder_in(w.chair, original.place.slot), Some(body));
    assert_eq!(w.slots.held_by(body), Some(w.chair));
    // The unmoved thing's place may still be moved while the chair is held: holds are per thing.
    assert!(w.slots.follow(other, vec![unmoved.clone()]));
    assert_eq!(w.slots.holder(w.chair), Some(body));
}

/// #8726 case 1: a body in a thing that is moved rises where the thing now is. The chair goes 3.6 m with its sitter; the
/// rise hands the body to the floor at the moved seat's stand point, under 1 m from the seat. Before, its place stayed
/// where the chair had stood and the rise put the body back there, 3.6 m away at once.
#[test]
fn i8726_a_sitter_moved_with_its_thing_rises_where_the_thing_now_is() {
    let mut w = world(chair());
    let original = w.slots.place(w.chair).unwrap().clone();
    let moved = PlaceAt {
        point: Vec3::new(3_000_000, original.point.y, original.point.z + 2_000_000),
        ..original
    };
    let b = w.bodies[0];
    w.sit(&[0], &mv("souls:sit"))[0].1.as_ref().expect("a sit");
    w.run(i64::MAX);
    w.slots.follow(w.chair, vec![moved.clone()]);
    let geo = w.geo();
    let n = w
        .slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            b,
            &mv("souls:rise"),
            2_000_000,
        )
        .expect("rising");
    let contact = w.moves.record(n).expect("in progress").contact_at();
    w.run(contact + 1);
    let p = stepped_off(&mut w, b, contact).position;
    let off = (p.x - moved.point.x).abs().max((p.z - moved.point.z).abs());
    assert!(off < 1_000_000, "{off} µm from the thing it rose from");
    assert_eq!(w.slots.holder(w.chair), None);
}

/// #8725, #8726: a thing in use names its user while the body takes the place and while it is in it, and so does what it
/// rests on; a carried thing offers no place and lets nobody rise until it is set down; one moved while a body was on
/// its way into it is read again once the body is in it, and not before.
#[test]
fn i8726_a_thing_in_use_a_carried_thing_and_one_moved_while_being_taken() {
    let (sit, rise) = (mv("souls:sit"), mv("souls:rise"));
    let mut w = world(chair());
    let moved = PlaceAt {
        point: Vec3::new(2_000_000, 0, 1_000_000),
        ..w.slots.place(w.chair).unwrap().clone()
    };
    let b = w.bodies[0];

    w.slots.withhold(w.chair, true);
    let refused = w.sit(&[0], &sit);
    let why = refused[0].1.as_ref().expect_err("carried");
    assert_eq!(why.name, crate::slots::THING_NOT_AT_REST, "{}", why.detail);
    assert!(why.detail.contains("next: ask again"), "{}", why.detail);
    assert!(w.slots.in_use(&w.c).is_empty(), "nobody took it");
    w.slots.withhold(w.chair, false);

    w.sit(&[0], &sit)[0].1.as_ref().expect("a sit");
    assert_eq!(w.slots.in_use(&w.c), vec![(w.chair, b)], "while taking");
    assert!(!w.slots.follow(w.chair, vec![moved.clone()]));
    assert!(w.slots.to_read_again(&w.c).is_empty(), "still taking");
    w.run(i64::MAX);
    assert_eq!(w.slots.in_use(&w.c), vec![(w.chair, b)], "while seated");
    assert_eq!(w.slots.to_read_again(&w.c), vec![w.chair], "in it now");
    assert!(w.slots.follow(w.chair, vec![moved.clone()]));
    assert_eq!(w.slots.place(w.chair), Some(&moved));
    assert!(w.slots.to_read_again(&w.c).is_empty(), "read");

    let why = crate::slots::thing_in_use(Some(w.bodies[1]), w.chair, b).detail;
    assert!(why.contains("next: ask"), "another: {why}");
    let why = crate::slots::thing_in_use(Some(b), w.chair, b).detail;
    assert!(why.contains("next: leave it first"), "its own user: {why}");

    w.slots.withhold(w.chair, true);
    let geo = w.geo();
    let why = w
        .slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            b,
            &rise,
            2_000_000,
        )
        .expect_err("no rise out of a carried thing");
    assert_eq!(why.name, crate::slots::THING_NOT_AT_REST);
    assert_eq!(w.slots.holder(w.chair), Some(b), "still in it");
}

/// #8794: a place nobody can stand at to take it is not offered, not counted free and not chosen: the thing's other
/// place is, though it is farther; named, it is refused at once with the way out, and so is a thing with no other free.
/// It is offered again once somebody can stand there. A body in a place that loses its ground keeps it, over a restart
/// too, and leaves it as it leaves any.
#[test]
fn i8794_a_place_nobody_can_stand_at_is_not_offered_and_its_sitter_keeps_it() {
    let (sit, rise) = (mv("souls:sit"), mv("souls:rise"));
    let mut w = world(chair());
    let near = w.slots.place(w.chair).unwrap().clone();
    let far = PlaceAt {
        point: Vec3::new(near.point.x + 900_000, near.point.y, near.point.z),
        place: Place {
            slot: 2,
            ..near.place.clone()
        },
        ..near.clone()
    };
    w.slots.add(far).expect("a second place");
    let (thing, b) = (w.chair, w.bodies[0]);
    let named = |w: &mut World, slot: Option<u64>| {
        let geo = w.geo();
        let ask = Request {
            body: b,
            thing,
            slot,
            mv: &sit,
            stance: Stance::Sit,
        };
        let done = w.slots.commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            &w.floors,
            &[ask],
            0,
        );
        done.into_iter().next().expect("an answer").1
    };
    assert_eq!(w.slots.free(&w.c, b, thing), Some(1), "the nearest");
    w.slots.changes();

    assert!(w.slots.set_ground(thing, 1, false));
    assert!(!w.slots.set_ground(thing, 1, false), "no change");
    assert_eq!(w.slots.changes(), vec![thing], "who waits for it is told");
    assert_eq!(w.slots.free(&w.c, b, thing), Some(2), "passed over");
    assert!(w.slots.free_places(thing, 1).is_empty() && w.slots.full(thing, 1));
    assert_eq!(w.slots.free_places(thing, 2), vec![0], "the other stays");
    let refused = |r: Result<u64, replica::effects::Refusal>| {
        let why = r.expect_err("nobody can stand there");
        assert_eq!(why.name, crate::slots::PLACE_NO_GROUND, "{}", why.detail);
        assert!(
            why.detail.contains("slot 1") && why.detail.contains("next: move the thing away"),
            "{}",
            why.detail
        );
    };
    refused(named(&mut w, Some(1)));
    w.slots.set_ground(thing, 2, false);
    refused(named(&mut w, None));
    assert!(w.slots.in_use(&w.c).is_empty(), "nobody took one");

    w.slots.set_ground(thing, 1, true);
    assert_eq!(w.slots.free(&w.c, b, thing), Some(1), "offered again");
    named(&mut w, None).expect("a sit");
    w.run(i64::MAX);
    w.slots.set_ground(thing, 1, false);
    assert_eq!(w.slots.holder_in(thing, 1), Some(b), "its sitter keeps it");
    assert!(
        w.slots
            .ground_refused(w.bodies[1], thing, Some(1))
            .is_none(),
        "held: it is taken, whatever its ground"
    );
    let geo = w.geo();
    let n = w
        .slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            b,
            &rise,
            2_000_000,
        )
        .expect("it leaves");
    let contact = w.moves.record(n).expect("in progress").contact_at();
    w.run(contact + 1);
    assert_eq!(w.slots.holder(thing), None);

    // Opened again with the body in it: handed back, its place kept or not by the log.
    for was in [Some(Vec3::ZERO), None] {
        let mut w = world(chair());
        w.slots.set_ground(w.chair, 1, false);
        let (thing, b) = (w.chair, w.bodies[0]);
        w.slots
            .restore(&mut w.c, b, (thing, Some(1)), was, None, Stance::Sit, 0)
            .expect("its own place");
        assert_eq!(w.slots.holder_in(thing, 1), Some(b));
    }
}

/// #8794: ground cut again gives the places on it, by square and by floor, and none far from it; a place moved away is
/// no longer found where it was.
#[test]
fn i8794_changed_ground_gives_the_places_on_it() {
    use crate::walk::town::Recut;
    let mut w = world(chair());
    let at = w.slots.place(w.chair).unwrap().clone();
    let (key, floor) = ((w.chair, 1), at.floor);
    let squares = |of: &[(i32, i32)]| Recut {
        squares: of.iter().copied().collect(),
        ..Recut::default()
    };
    let on = |w: &World, cut: &Recut| {
        w.slots
            .on_ground(floor, cut)
            .into_iter()
            .collect::<Vec<_>>()
    };
    // Taken from near the origin: within reach of the four squares round it.
    for sq in [(0, 0), (-1, 0), (0, -1), (-1, -1)] {
        assert_eq!(on(&w, &squares(&[sq])), vec![key], "{sq:?}");
    }
    assert!(on(&w, &squares(&[(1, 0), (5, 5)])).is_empty());
    let read = Recut {
        floors: std::collections::BTreeSet::from([floor]),
        ..Recut::default()
    };
    assert_eq!(on(&w, &read), vec![key], "its floor read again");
    let whole = Recut {
        whole: true,
        ..Recut::default()
    };
    assert_eq!(on(&w, &whole), vec![key]);
    let moved = PlaceAt {
        point: Vec3::new(88_000_000, at.point.y, 88_000_000),
        ..at
    };
    assert!(w.slots.follow(w.chair, vec![moved]));
    assert!(on(&w, &squares(&[(0, 0)])).is_empty(), "left");
    assert_eq!(on(&w, &squares(&[(5, 5)])), vec![key], "where it is now");
}

/// #8385: a seat that runs with its cabin keeps its run and its places: only an edit registers a ride again.
#[test]
fn i8385_a_seat_that_runs_with_its_cabin_is_not_followed() {
    let mut w = world(chair());
    let original = w.slots.place(w.chair).unwrap().clone();
    cabin(&mut w);
    let moved = PlaceAt {
        point: Vec3::new(2_000_000, original.point.y, 1_000_000),
        ..original.clone()
    };
    assert!(!w.slots.follow(w.chair, vec![moved]));
    assert_eq!(w.slots.place(w.chair), Some(&original));
    assert!(w.slots.runs(w.chair, original.place.slot), "its run stays");
}

#[test]
fn a_seat_takes_one_body_whatever_the_order() {
    let sit = mv("souls:sit");
    for order in [[0, 1], [1, 0]] {
        let mut w = world(chair());
        let first = *w.bodies.iter().min().expect("bodies");
        let out = w.sit(&order, &sit);
        assert_eq!(out[0].0, first, "the stable key, not arrival");
        assert!(out[0].1.is_ok());
        let r = out[1].1.as_ref().expect_err("the second is refused");
        assert_eq!(r.name, "place-taken");
        assert!(r.detail.contains(&show(first)), "names the holder: {r}");
        w.run(i64::MAX);
        let p = w.c.body(first).expect("a body").pose;
        assert_eq!(p.support, Support::Slot);
        assert_eq!(
            p.frame,
            Frame {
                node: w.chair,
                slot: Some(1)
            }
        );
        assert_eq!(w.c.input(first).expect("a body").stance, Stance::Sit);
        let running = w.c.claims(first).expect("a body").running().clone();
        assert!(running.values().all(|i| i.shape == seated_shape()));
        assert!(w.due.is_empty() && w.moves.is_empty(), "no timer, no move");
        assert_eq!(w.slots.holder(w.chair), Some(first));
        assert!(w.c.step(&w.floors, 50_000, 2_000_000).refused.is_empty());
    }
}

#[test]
fn a_sit_cancelled_before_contact_frees_the_seat() {
    let sit = mv("souls:sit");
    let mut w = world(chair());
    let b = w.bodies[0];
    w.sit(&[0], &sit)[0].1.as_ref().expect("started");
    w.c.claim(b, &seated_shape())
        .expect("a later claim on the legs");
    w.run(i64::MAX);
    assert_eq!(w.slots.holder(w.chair), None, "released by the engine");
    assert_eq!(
        w.c.body(b).expect("a body").pose.support.clone(),
        Support::Surface {
            surface: fixture(1),
            height: 0
        }
    );
    assert!(w.sit(&[1], &sit)[0].1.is_ok(), "the place is free again");
}

#[test]
fn a_seat_above_standing_reach_is_refused_by_name() {
    let sit = mv("souls:sit");
    let mut w = world(Place {
        height: STANDARD_REACH + 1,
        ..chair()
    });
    let r = w.sit(&[0], &sit).remove(0).1.expect_err("refused");
    assert_eq!(r.name, "place-out-of-reach");
    assert!(w.moves.is_empty() && w.slots.is_empty());
}

#[test]
fn rising_hands_the_body_back_at_the_stand_point() {
    let (sit, rise) = (mv("souls:sit"), mv("souls:rise"));
    let mut w = world(chair());
    let b = *w.bodies.iter().min().expect("bodies");
    w.sit(&[0, 1], &sit);
    w.run(i64::MAX);
    let geo = w.geo();
    let n = w
        .slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            b,
            &rise,
            2_000_000,
        )
        .expect("rising");
    assert_eq!(
        w.c.input(b).expect("a body").stance,
        Stance::Sit,
        "seated until contact"
    );
    let contact = w.moves.record(n).expect("in progress").contact_at();
    w.run(contact + 1);
    assert!(
        w.c.carried(b) && w.slots.climbs().is_empty(),
        "a normal rise is a step, no climb out (E11d)"
    );
    let p = stepped_off(&mut w, b, contact);
    let stand = w
        .slots
        .place(w.chair)
        .expect("the chair")
        .stand()
        .expect("a point");
    assert_eq!(
        (p.position.x, p.position.z),
        (stand.x, stand.z),
        "on its feet at the stand point"
    );
    assert!(matches!(p.support, Support::Surface { .. }));
    assert_eq!(w.c.input(b).expect("a body").stance, Stance::Stand);
    assert_eq!(
        w.slots.holder(w.chair),
        None,
        "released when the holder left"
    );
    w.run(i64::MAX);
    assert!(w.c.claims(b).expect("a body").running().is_empty());
}

/// Steps the controller from `from` until the world's carry of `b` (a rise's step off its seat) has landed it, at most
/// two seconds: where it then stands.
fn stepped_off(w: &mut World, b: Id, from: i64) -> replica::pose::Pose {
    let mut t = from;
    while w.c.carried(b) && t < from + 2_000_000 {
        t += 50_000;
        assert!(w.c.step(&w.floors, 50_000, t).refused.is_empty());
    }
    assert!(!w.c.carried(b), "landed");
    w.c.body(b).expect("a body").pose
}

/// Standing up is a step off the seat, never a jump (PR #4790's finding: ~0.6 m off a mat in one tick): at contact
/// the body is on its feet where it sat, and the world glides it to the stand point over [`super::STEP_OFF`], eased
/// (P4d), no tick moving it farther than the eased curve's peak (1.5 times its mean) and 1 mm.
#[test]
fn rising_steps_off_the_seat_over_step_off() {
    steps_off(world(chair()));
    // a step whose length does not divide into whole ticks (500.005 mm) lands exactly at the stand point all the
    // same; the reach is the served world's, horizontal
    let mut place = chair();
    place.stand = [0, 500_000];
    let point = Vec3::new(2_237, place.height, 0);
    let mut w = world_with(place, point, -5_000, 300_000);
    w.flat = true;
    steps_off(w);
}

/// #6823: a stand point metres from its seat (a boat's oars and the quay it is boarded from, 4.5 m) is stepped off at
/// walking pace, over as long as a walk takes over the line ([`super::step_off_time`]), never slid there over
/// [`super::STEP_OFF`] (7.5 m/s): the body is handed onto the floor where it sat and carried until it lands.
#[test]
fn a_far_stand_point_is_stepped_off_at_walking_pace() {
    let mut place = chair();
    place.stand = [0, 3_500_000];
    let point = Vec3::new(0, place.height, 0);
    let mut w = world_with(place, point, -5_000, 3_300_000);
    (w.flat, w.served) = (true, true);
    steps_off(w);
    assert_eq!(super::step_off_time(0), super::STEP_OFF);
    assert_eq!(super::step_off_time(700_000), super::STEP_OFF);
    assert_eq!(super::step_off_time(3_500_000), 2_500_000);
}

fn steps_off(mut w: World) {
    let (sit, rise) = (mv("souls:sit"), mv("souls:rise"));
    let b = *w.bodies.iter().min().expect("bodies");
    w.sit(&[0, 1], &sit);
    w.run(i64::MAX);
    let geo = w.geo();
    let n = w
        .slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            b,
            &rise,
            2_000_000,
        )
        .expect("rising");
    let contact = w.moves.record(n).expect("in progress").contact_at();
    let at = w.slots.place(w.chair).expect("the chair").clone();
    let stand = at.stand().expect("a point");
    let len = (i128::from(stand.x - at.point.x).pow(2) + i128::from(stand.z - at.point.z).pow(2))
        .isqrt() as i64;
    // Over STEP_OFF, or as long as a walk takes over a longer step (#6823): never faster than a walk on the mean.
    let took = super::step_off_time(len);
    assert!(
        took >= super::STEP_OFF && len * 1_000_000 <= crate::gaits::WALK.speed * took,
        "{len} µm over {took} µs"
    );
    let end = contact + took;
    let bound = 3 * len * 50_000 / (2 * took) + 1_000;
    w.run(contact + 1);
    let p = w.c.body(b).expect("a body").pose;
    assert_eq!(
        (p.position.x, p.position.z),
        (at.point.x, at.point.z),
        "on its feet where it sat"
    );
    assert!(w.c.carried(b), "the world carries it off where it sat");
    assert!(
        w.slots.climbs().is_empty(),
        "a step, not a climb out (E11d)"
    );
    let (dt, mut t, mut last) = (50_000, contact, p.position);
    while t < end {
        t += dt;
        assert!(w.c.step(&w.floors, dt, t).refused.is_empty());
        let q = w.c.body(b).expect("a body").pose.position;
        let d = (i128::from(q.x - last.x).pow(2) + i128::from(q.z - last.z).pow(2)).isqrt() as i64;
        assert!(d <= bound, "{d} µm in one tick, over {bound}");
        assert_eq!(
            w.c.carried(b),
            t < end,
            "carried until it lands at {end}, at {t}"
        );
        last = q;
    }
    let p = w.c.body(b).expect("a body").pose;
    assert_eq!(
        (p.position.x, p.position.z),
        (stand.x, stand.z),
        "at the stand point by the step off's end"
    );
    assert_eq!(
        w.c.input(b).expect("a body").facing,
        at.sat_facing().expect("a facing"),
        "facing the way it sat"
    );
    assert!(!w.c.carried(b) && matches!(p.support, Support::Surface { .. }));
}

/// A later claim on the legs that nothing cancels: a walk.
fn walk_shape() -> replica::bodies::SkillShape {
    replica::bodies::SkillShape {
        name: Name::new("test:walk").expect("a name"),
        claims: vec![replica::bodies::Want::All(Class::Locomotion)],
        blocks: vec![],
        cancelled_by: vec![],
    }
}

/// Never stuck: the walk that took `b`'s legs (`driver`) walks it away from the seat, and the seat is free.
fn walks_away(w: &mut World, b: Id, driver: u64) {
    assert!(
        w.due.is_empty() && w.moves.is_empty(),
        "nothing left running"
    );
    let p = w.c.body(b).expect("a body").pose;
    assert!(matches!(p.support, Support::Surface { .. }), "on the floor");
    assert_eq!(
        (w.slots.held_by(b), w.slots.holder(w.chair)),
        (None, None),
        "the place is free"
    );
    let v = Vec3::new(0, 0, 1_000_000);
    w.c.set(b, driver, Part::Velocity(v, replica::pose::Mode::Surface))
        .expect("steered by the walk");
    assert!(w.c.step(&w.floors, 50_000, 9_000_000).refused.is_empty());
    let q = w.c.body(b).expect("a body").pose.position;
    assert_eq!(q.z - p.position.z, 50_000, "walked one tick at 1 m/s");
}

#[test]
fn a_sit_cancelled_after_contact_never_leaves_the_body_stuck() {
    let sit = mv("souls:sit");
    let mut w = world(chair());
    let b = w.bodies[0];
    let n = w.sit(&[0], &sit)[0].1.clone().expect("started");
    let contact = w.moves.record(n).expect("in progress").contact_at();
    w.run(contact + 1);
    assert_eq!(
        w.c.body(b).expect("a body").pose.support,
        Support::Slot,
        "in the slot"
    );
    let d = w.c.claim(b, &walk_shape()).expect("a walk takes the legs");
    w.run(i64::MAX);
    walks_away(&mut w, b, d);
}

#[test]
fn a_rise_cancelled_before_contact_never_leaves_the_body_stuck() {
    let (sit, rise) = (mv("souls:sit"), mv("souls:rise"));
    let mut w = world(chair());
    let b = w.bodies[0];
    w.sit(&[0], &sit)[0].1.clone().expect("started");
    w.run(i64::MAX);
    let geo = w.geo();
    w.slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            b,
            &rise,
            2_000_000,
        )
        .expect("rising");
    let d = w.c.claim(b, &walk_shape()).expect("a walk takes the legs");
    w.run(i64::MAX);
    walks_away(&mut w, b, d);
}

#[test]
fn the_nearest_clear_spot_is_clear_and_nearest() {
    let w = world(chair());
    let floor = &w.floors[&fixture(1)];
    assert_eq!(
        clear_spot(floor, [0, 300_000], &[], 560_000, 50_000, 3_000_000),
        Some([0, 300_000])
    );
    let taken = [[0, 300_000]];
    let p = clear_spot(floor, [0, 300_000], &taken, 560_000, 50_000, 3_000_000).expect("a spot");
    let d2 = |a: [i64; 2], b: [i64; 2]| (a[0] - b[0]).pow(2) + (a[1] - b[1]).pow(2);
    assert!(d2(p, taken[0]) >= 560_000i64.pow(2));
    assert!(
        d2(p, taken[0]) < 610_000i64.pow(2),
        "the nearest on the grid"
    );
    assert!(
        clear_spot(floor, [FLOOR + 1_000_000, 0], &[], 1, 50_000, 500_000).is_none(),
        "off the floor"
    );
}

/// Reach that every point is within: the test of which slot is taken, not of reach.
struct Near;

impl Reach for Near {
    fn distance(&self, _: Id, _: &Effector, _: Option<&Name>, _: Id, _: &Name) -> Option<i64> {
        Some(0)
    }
}

/// C19 (#3457) A2: a thing with three seats (the chair's slot 1 in the middle, slots 2 and 3 600 mm either side) and
/// four bodies asking for it in one tick, naming only the thing. Whatever the order they come in, each of the first
/// three in the stable order takes the free slot whose stand point is nearest it, and the fourth is refused
/// `place-taken`, naming the three holders. Each sits in its own slot.
#[test]
fn c19_three_bodies_share_a_thing_each_in_its_own_slot() {
    let sit = mv("souls:sit");
    for reversed in [false, true] {
        let mut w = world(chair());
        for (slot, x) in [(2, -600_000), (3, 600_000)] {
            let mut place = chair();
            place.slot = slot;
            w.slots
                .add(PlaceAt {
                    thing: w.chair,
                    point: Vec3::new(x, place.height, 0),
                    place,
                    facing: Quat::IDENTITY,
                    floor: fixture(1),
                    more: Vec::new(),
                    turns: Vec::new(),
                })
                .expect("a place");
        }
        // The world's two bodies (x -100 mm, 300 mm in front; x 300 mm, 200 mm behind), then one at slot 2's stand
        // point and one 1.2 m east, out of every sitter's way (P4e R1): minted in that order.
        for (x, z) in [(-600_000, 300_000), (1_200_000, 300_000)] {
            let id = w.mint.mint().expect("id");
            let frame = Frame {
                node: fixture(1),
                slot: None,
            };
            let placed = w.floors[&fixture(1)]
                .place(id, frame, Vec3::new(x, 0, z), Quat::IDENTITY)
                .expect("placed");
            w.c.add(family(), placed).expect("added");
            w.bodies.push(id);
        }
        let mut reqs: Vec<Request> = w
            .bodies
            .iter()
            .map(|&body| Request {
                body,
                thing: w.chair,
                slot: None,
                mv: &sit,
                stance: Stance::Sit,
            })
            .collect();
        if reversed {
            reqs.reverse();
        }
        let out = w.slots.commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            &w.floors,
            &reqs,
            0,
        );
        let b = w.bodies.clone();
        assert_eq!(
            out.iter().map(|o| o.0).collect::<Vec<_>>(),
            b,
            "the stable order"
        );
        let r = out[3].1.as_ref().expect_err("the fourth is refused");
        assert_eq!(r.name, "place-taken");
        for &h in &b[..3] {
            assert!(r.detail.contains(&show(h)), "names every holder: {r}");
        }
        while let Some(t) = w.due.fire(i64::MAX) {
            w.slots
                .fire(
                    &mut w.c,
                    &mut w.due,
                    &mut w.mint,
                    &mut w.moves,
                    &Near,
                    &w.floors,
                    &t,
                )
                .expect("a move's timer");
        }
        // -100 mm takes the middle; (300, -200) mm the nearest free, slot 3 (583 mm off); -600 mm the last, slot 2.
        for (&body, slot) in b.iter().zip([1, 3, 2]) {
            let p = w.c.body(body).expect("a body").pose;
            assert_eq!(p.support, Support::Slot);
            assert_eq!(
                p.frame,
                Frame {
                    node: w.chair,
                    slot: Some(slot)
                },
                "reversed {reversed}"
            );
            assert_eq!(w.slots.holder_in(w.chair, slot), Some(body));
        }
        assert_eq!(w.slots.holders(w.chair), vec![b[0], b[2], b[1]]);
        assert_eq!(w.slots.held_by(b[3]), None);
    }
}

#[test]
fn seat_ownership_changes_wake_once_for_take_and_release() {
    let mut w = world(chair());
    assert!(w.slots.changes().is_empty());
    let sit = mv("souls:sit");
    w.sit(&[0], &sit)[0].1.as_ref().expect("taken");
    assert_eq!(w.slots.changes(), vec![w.chair]);
    assert!(w.slots.changes().is_empty(), "taking events drains them");
    w.c.claim(w.bodies[0], &seated_shape())
        .expect("cancel before contact");
    w.run(i64::MAX);
    assert_eq!(
        w.slots.changes(),
        vec![w.chair],
        "phase release wakes the line"
    );
    assert!(w.slots.changes().is_empty());
    w.sit(&[1], &sit)[0].1.as_ref().expect("taken again");
    assert_eq!(w.slots.changes(), vec![w.chair]);
    w.slots
        .release_body(w.bodies[1])
        .expect("retirement releases slot");
    assert_eq!(w.slots.changes(), vec![w.chair]);
}

/// Eden's chair `e_3403bec8` (B7c, #3593): its slot [0, 470, 20] mm and its stand point [0, 0, 509] mm, which lies 19 mm
/// inside the clearance of the chair's own collider: the walkable floor starts at z 528 mm. Bodies wait at z `at` µm.
fn clearance_chair(front: i32, at: i64) -> World {
    let place = Place {
        height: 470_000,
        stand: [0, 489_000],
        ..chair()
    };
    world_with(place, Vec3::new(0, 470_000, 20_000), front, at)
}

/// #1960 (B7c's stuck Soul): a body seated in a chair whose stand point lies in the chair's own clearance rises onto
/// the first supported point out along the chair's exit, stands on the floor, frees the seat, and walks the next tick.
#[test]
fn a_body_rises_from_a_chair_whose_stand_point_is_in_its_own_clearance() {
    rises_from_clearance_chair(true);
}

/// The step off a seat is taken only along a way out: with no footprint for the chair, its seat point is a cut the
/// line may not pass, so the body stands at the rise point at once, as before the step (and is never stuck).
#[test]
fn a_rise_whose_step_is_no_way_out_stands_at_once() {
    rises_from_clearance_chair(false);
}

fn rises_from_clearance_chair(footprint: bool) {
    let (sit, rise) = (mv("souls:sit"), mv("souls:rise"));
    let mut w = clearance_chair(528, 700_000);
    // the chair's own box, as worldd registers a seat thing's footprint: what its step off may pass over
    if footprint {
        w.slots.footprint(
            w.chair,
            vec![[
                [-250_000, -250_000],
                [250_000, -250_000],
                [250_000, 228_000],
                [-250_000, 228_000],
            ]],
        );
    }
    let b = w.bodies[0];
    let stand = w.slots.place(w.chair).unwrap().stand().unwrap();
    assert_eq!(
        (stand.x, stand.z),
        (0, 509_000),
        "the chair's own stand point"
    );
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    assert!(
        w.floors[&fixture(1)]
            .place(b, frame, stand, Quat::IDENTITY)
            .is_err(),
        "the exact stand point is off the floor"
    );
    // Reach is not what this tests: every point is within it (the served world measures it to the stand point).
    let run = |w: &mut World, until: i64| {
        while let Some(t) = w.due.fire(until) {
            w.slots
                .fire(
                    &mut w.c,
                    &mut w.due,
                    &mut w.mint,
                    &mut w.moves,
                    &Near,
                    &w.floors,
                    &t,
                )
                .expect("a move's timer");
        }
    };
    let req = Request {
        body: b,
        thing: w.chair,
        slot: None,
        mv: &sit,
        stance: Stance::Sit,
    };
    let r = w
        .slots
        .commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            &w.floors,
            &[req],
            0,
        )
        .remove(0)
        .1;
    r.expect("the sit is admitted");
    run(&mut w, i64::MAX);
    assert_eq!(w.c.body(b).unwrap().pose.support, Support::Slot);
    let n = w
        .slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            b,
            &rise,
            2_000_000,
        )
        .expect("rising");
    let contact = w.moves.record(n).expect("in progress").contact_at();
    run(&mut w, contact + 1);
    assert_eq!(
        w.c.carried(b),
        footprint,
        "steps off along a way out, else stands at once"
    );
    if !footprint {
        // #6185: stood at once, it takes no step, and is among the near where it stands, not where #6995 marked it
        // held: a rise beside it keeps its landing room from it there (Eden's cafe: 145 mm from a body so stood).
        let p = w.c.body(b).unwrap().pose;
        assert_eq!(
            w.c.near().body(b),
            Some((p.frame.node, [p.position.x, p.position.z])),
            "a body stood at once is among the near where it stands"
        );
    }
    let p = stepped_off(&mut w, b, contact);
    assert!(
        matches!(p.support, Support::Surface { .. }),
        "on the floor: {p:?}"
    );
    assert_eq!(
        (p.position.x, p.position.z),
        (0, 529_000),
        "the first supported point out"
    );
    let off = (p.position.z - stand.z).abs() + (p.position.x - stand.x).abs();
    assert!(
        off <= super::rise_bound(replica::kinds::sizes::Build::STANDARD),
        "within the body's clearance radius of the stand point: {off} µm"
    );
    assert_eq!(w.c.input(b).unwrap().stance, Stance::Stand);
    assert_eq!(w.slots.holder(w.chair), None, "the slot is free");
    run(&mut w, i64::MAX);
    let d = w.c.claim(b, &walk_shape()).expect("a walk takes the legs");
    walks_away(&mut w, b, d);
}

/// #1960: a seat with no supported point within the body's clearance radius (280 mm, standard) of its stand point (the
/// floor starts 311 mm out from it) is refused up front by name, so no body sits where it cannot rise; nothing changes.
#[test]
fn a_sit_with_nowhere_to_rise_within_reach_is_refused_up_front() {
    let sit = mv("souls:sit");
    let mut w = clearance_chair(820, 900_000);
    let b = w.bodies[0];
    let before = w.c.body(b).unwrap().pose;
    let e = w.sit(&[0], &sit).remove(0).1.expect_err("refused");
    assert_eq!(e.name, "place-no-stand-point", "{e}");
    assert!(e.detail.contains("within 280000 µm"), "{e}");
    assert!(w.moves.is_empty() && w.slots.is_empty() && w.due.is_empty());
    assert_eq!(w.c.body(b).unwrap().pose, before);
}

/// #3600 A1: the standing reach is the admitted build's overhead reach (today's `seatReach`): 2.06 m for the standard
/// 1.75 m body, scaled by height, and unscaled for a hovering body.
#[test]
fn standing_reach_is_the_builds_overhead_reach() {
    assert_eq!(standing_reach(STANDARD_BUILD), 2_060_000);
    let of = |height_mm, hover_mm| {
        standing_reach(replica::kinds::sizes::Build {
            height_mm,
            hover_mm,
            ..STANDARD_BUILD
        })
    };
    assert_eq!(of(1_850, 0), 2_177_714);
    assert_eq!(of(1_000, 0), 1_177_142);
    assert_eq!(of(1_000, 300), STANDARD_REACH, "a hovering body, unscaled");
}

/// #3600 A1: a standard body takes ordinary seats above the sit move's 0.6 m contact reach and up to its standing
/// reach (C22's rows at 0.65 to 1.60 m: stool, guitar stool, hammock, wagon), and is seated in the slot.
#[test]
fn a_standard_body_takes_seats_up_to_its_standing_reach() {
    let sit = mv("souls:sit");
    for height in [650_000, 1_000_000, 1_600_000, STANDARD_REACH] {
        assert!(height > sit.reach || height == 650_000);
        let mut w = world(Place { height, ..chair() });
        let b = w.bodies[0];
        w.flat = true;
        let r = w.sit(&[0], &sit).remove(0).1;
        assert!(r.is_ok(), "a sit {height} µm up: {r:?}");
        w.run(i64::MAX);
        assert_eq!(w.c.body(b).expect("a body").pose.support, Support::Slot);
        assert_eq!(w.slots.holder(w.chair), Some(b));
    }
}

/// #3600 A2: a smaller body is refused a seat above its own standing reach by name, its body and the seat as they were;
/// at its reach it is seated. The cable car's cabins (19 m and 33.9 m above their stops) stay refused for every body.
#[test]
fn a_seat_above_the_bodys_own_standing_reach_is_refused_and_nothing_changes() {
    let sit = mv("souls:sit");
    let small = replica::kinds::sizes::Build {
        size: replica::kinds::sizes::Size::Small,
        height_mm: 1_000,
        hover_mm: 0,
        grip_mm: None,
    };
    let reach = standing_reach(small);
    for (height, admitted) in [(reach, true), (reach + 1, false), (1_600_000, false)] {
        let mut w = world(Place { height, ..chair() });
        let b = w.bodies[0];
        w.slots.admit(b, small);
        let before = w.c.body(b).expect("a body").pose;
        w.flat = true;
        let audited = check_place_reach(w.chair, height, &[], reach);
        let r = w.sit(&[0], &sit).remove(0).1;
        assert_eq!(
            audited.is_ok(),
            r.is_ok(),
            "audit and actual slot take agree"
        );
        if admitted {
            assert!(r.is_ok(), "at its reach: {r:?}");
            continue;
        }
        let e = r.expect_err("refused");
        let audited = audited.expect_err("the audit refuses the same height");
        assert_eq!((&audited.name, &audited.detail), (&e.name, &e.detail));
        assert_eq!(e.name, "place-out-of-reach");
        assert!(
            e.detail.contains(&format!("standing reach {reach} µm")),
            "{e}"
        );
        assert!(w.moves.is_empty() && w.slots.is_empty() && w.due.is_empty());
        assert_eq!(w.c.body(b).expect("a body").pose, before);
        assert_eq!(w.slots.holder(w.chair), None);
    }
    for height in [19_000_000, 33_900_000] {
        let mut w = world(Place { height, ..chair() });
        w.flat = true;
        let e = w.sit(&[0], &sit).remove(0).1.expect_err("refused");
        assert_eq!(e.name, "place-out-of-reach", "a cabin {height} µm up");
        assert!(w.slots.is_empty());
    }
}

/// #7427: a look's height is admitted as the body's build, so its standing reach follows it. A 1.50 m look is refused a
/// place 1.80 m up that the standard body takes; a 2.00 m look reaches 2.30 m.
#[test]
fn a_looks_height_sets_the_standing_reach_a_place_is_judged_by() {
    let sit = mv("souls:sit");
    let short = skills::wear::look_build(br#"{"hair":"bob","height":1.5}"#);
    let tall = skills::wear::look_build(br#"{"height":2.0}"#);
    assert_eq!((short.height_mm, tall.height_mm), (1_500, 2_000));
    let sit_at = |height: i64, build: Option<replica::kinds::sizes::Build>| {
        let mut w = world(Place { height, ..chair() });
        let b = w.bodies[0];
        if let Some(build) = build {
            w.slots.admit(b, build);
        }
        w.flat = true;
        w.sit(&[0], &sit).remove(0).1
    };
    assert!(sit_at(1_800_000, None).is_ok(), "the standard body");
    let e = sit_at(1_800_000, Some(short)).expect_err("out of the short look's reach");
    assert_eq!(e.name, "place-out-of-reach");
    assert!(
        e.detail
            .contains(&format!("standing reach {} µm", standing_reach(short))),
        "{e}"
    );
    assert!(standing_reach(tall) >= 2_300_000);
    assert!(
        sit_at(2_300_000, Some(tall)).is_ok(),
        "the tall look at 2.30 m"
    );
    assert_eq!(
        sit_at(2_300_000, None)
            .expect_err("above the standard reach")
            .name,
        "place-out-of-reach"
    );
}

/// #7427 review: a preset's own build is the reach its seats are judged by. A short preset that walks (hover 0, the
/// shape of a small animal's from bodies.json) is refused a place above its own reach and seated at it; the reach a
/// crew shares is the least of its members', and a retired body's build is forgotten.
#[test]
fn a_short_presets_seat_reach_is_its_own_and_a_crews_is_the_least() {
    let sit = mv("souls:sit");
    let short = replica::kinds::sizes::Build {
        size: replica::kinds::sizes::Size::Small,
        height_mm: 600,
        hover_mm: 0,
        grip_mm: None,
    };
    let reach = standing_reach(short);
    assert_eq!(reach, STANDARD_REACH * 600 / 1_750);
    for (height, seated) in [(reach, true), (reach + 1, false), (1_000_000, false)] {
        let mut w = world(Place { height, ..chair() });
        let b = w.bodies[0];
        w.slots.admit(b, short);
        w.flat = true;
        let r = w.sit(&[0], &sit).remove(0).1;
        match seated {
            true => assert!(r.is_ok(), "at its reach: {r:?}"),
            false => assert_eq!(r.expect_err("refused").name, "place-out-of-reach"),
        }
    }
    let mut w = world(chair());
    let (a, b) = (w.bodies[0], w.bodies[1]);
    w.slots.admit(b, short);
    assert_eq!(w.slots.shared_reach(&[a]), STANDARD_REACH);
    assert_eq!(w.slots.shared_reach(&[a, b]), reach);
    assert_eq!(w.slots.shared_reach(&[b, a]), reach);
    assert_eq!(w.slots.shared_reach(&[]), STANDARD_REACH);
    w.slots.forget_build(b);
    assert_eq!(w.slots.reach_of(b), STANDARD_REACH);
}

/// A floor of one piece from (x0, z0) to (x1, z1), mm: what is left of the chair's floor once it has changed under a
/// seated body (a boat moored the other way round, the floor cut back under a seat).
fn floor_only(x0: i32, z0: i32, x1: i32, z1: i32) -> Surface {
    let corners = vec![[x0, 0, z0], [x1, 0, z0], [x1, 0, z1], [x0, 0, z1]];
    Surface::new(
        fixture(1),
        vec![Piece {
            outline: vec![corners.clone()],
            vertices: corners,
            triangles: vec![[0, 2, 1], [0, 3, 2]],
            ground: crate::gaits::Ground::Dry,
        }],
    )
}

type Handed = Option<Result<replica::pose::HandOff, replica::effects::Refusal>>;

/// Fires every timer due before `until` with reach not in question ([`Near`]): the last hand-off the places made.
/// The world's floors with its water (E11d).
struct Wet<'a> {
    floors: &'a BTreeMap<Id, Surface>,
    water: &'a [[i64; 4]],
    sealed: &'a [[i64; 4]],
    every_class: bool,
}

fn in_rects(rects: &[[i64; 4]], at: Vec3) -> bool {
    rects
        .iter()
        .any(|r| at.x >= r[0] && at.z >= r[1] && at.x <= r[2] && at.z <= r[3])
}

impl crate::mover::Floors for Wet<'_> {
    fn for_build(&self, b: replica::kinds::sizes::Build) -> Option<&BTreeMap<Id, Surface>> {
        if self.every_class {
            return Some(self.floors);
        }
        self.floors.for_build(b)
    }

    fn wet(&self, _: Id, at: Vec3) -> bool {
        in_rects(self.water, at)
    }

    fn sealed(&self, _: Id, at: Vec3, _: replica::kinds::sizes::Build) -> bool {
        in_rects(self.sealed, at)
    }
}

fn run_near(w: &mut World, until: i64) -> Handed {
    let mut handed = None;
    while let Some(t) = w.due.fire(until) {
        let (_, h) = w
            .slots
            .fire(
                &mut w.c,
                &mut w.due,
                &mut w.mint,
                &mut w.moves,
                &Near,
                &Wet {
                    floors: &w.floors,
                    water: &w.water,
                    sealed: &w.sealed,
                    every_class: w.every_class,
                },
                &t,
            )
            .expect("a move's timer");
        handed = h.or(handed);
    }
    handed
}

/// Starts `b` rising at `now` and runs it to the rise's contact: the contact and the hand-off made there.
fn rise_to_contact(w: &mut World, b: Id, now: i64) -> (i64, Handed) {
    let n = w
        .slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            b,
            &mv("souls:rise"),
            now,
        )
        .expect("rising");
    let contact = w.moves.record(n).expect("in progress").contact_at();
    (contact, run_near(w, contact + 1))
}

/// E11d: body 0 seated in the chair (slot at the origin, stand point 300 mm in front, +z), then the floor becomes
/// `floor`, and the body rises to the rise's contact.
fn seated_then_rise(floor: Surface, water: &[[i64; 4]]) -> (World, Id, i64, Handed) {
    seated_then_rise_sealed(floor, water, &[])
}

/// As [`seated_then_rise`], with the floor in `sealed` sealed off from the main ground.
fn seated_then_rise_sealed(
    floor: Surface,
    water: &[[i64; 4]],
    sealed: &[[i64; 4]],
) -> (World, Id, i64, Handed) {
    let mut w = world(chair());
    w.water = water.to_vec();
    w.sealed = sealed.to_vec();
    let b = w.bodies[0];
    w.sit(&[0], &mv("souls:sit"))[0].1.clone().expect("started");
    w.run(i64::MAX);
    assert_eq!(w.c.body(b).unwrap().pose.support, Support::Slot);
    w.floors.insert(fixture(1), floor);
    let (contact, handed) = rise_to_contact(&mut w, b, 2_000_000);
    (w, b, contact, handed)
}

/// Steps `w` 50 ms at a time from `from` until `b` is no longer carried (at most 10 s), firing timers as they fall
/// due: each tick's position.
fn step_until_landed(w: &mut World, b: Id, from: i64) -> Vec<Vec3> {
    let mut at = from;
    let mut path = vec![w.c.body(b).unwrap().pose.position];
    while w.c.carried(b) {
        at += 50_000;
        assert!(at < from + 10_000_000, "landed within 10 s");
        run_near(w, at);
        assert!(w.c.step(&w.floors, 50_000, at).refused.is_empty());
        path.push(w.c.body(b).unwrap().pose.position);
    }
    run_near(w, i64::MAX);
    path
}

/// Water over the whole test floor's plan, µm (E11d): the floor's own pieces are still floor.
const LAKE: [i64; 4] = [-5_000_000, -5_000_000, 5_000_000, 5_000_000];

/// E11d: a seat whose stand point faces the water, the bank on its other side (the floor from 1 m behind the seat):
/// the stand point and every point out along its exit are off the floor, so the body climbs out to the nearest floor
/// by a straight line that leaves only the seat's own hole, carried at walking speed (never further in a tick than
/// that), and stands on the bank, its seat free, and walks on. Named once (`climb-out`); the same both runs.
#[test]
fn e11d_a_seat_facing_the_water_climbs_out_onto_the_bank_behind_it() {
    let mut paths = Vec::new();
    for _ in 0..2 {
        let (mut w, b, contact, handed) =
            seated_then_rise(floor_only(-5_000, -5_000, 5_000, -1_000), &[LAKE]);
        let h = handed
            .expect("a hand-off at contact")
            .expect("the stand is not refused");
        assert_eq!(
            (h.pose.position.x, h.pose.position.z),
            (0, 0),
            "handed onto the floor's frame at the slot's own point, never at the bank"
        );
        assert!(w.c.carried(b), "carried by the world from the slot");
        assert_eq!(w.slots.holder(w.chair), None, "the slot is free");
        let climbs = w.slots.climbs();
        let [cl] = climbs.as_slice() else {
            panic!("one climb out: {climbs:?}")
        };
        assert_eq!(super::CLIMB_OUT, "climb-out");
        assert_eq!((cl.body, cl.thing, cl.at), (b, w.chair, contact));
        assert_eq!((cl.to.x, cl.to.z), (0, -1_000_000), "the nearest floor");
        let path = step_until_landed(&mut w, b, contact);
        assert!(path.len() > 10, "a climb over time, not a jump: {path:?}");
        let most = crate::gaits::WALK.speed * 50_000 / 1_000_000 + 1;
        for s in path.windows(2) {
            let (dx, dz) = (s[1].x - s[0].x, s[1].z - s[0].z);
            let d = (i128::from(dx) * i128::from(dx) + i128::from(dz) * i128::from(dz)).isqrt();
            assert!(
                d <= i128::from(most),
                "no tick further than walking speed: {d} µm"
            );
            assert_eq!(s[1].x, 0, "a straight line");
        }
        let p = w.c.body(b).unwrap().pose;
        assert!(
            matches!(p.support, Support::Surface { .. }),
            "on the bank: {p:?}"
        );
        assert_eq!((p.position.x, p.position.z), (0, -1_000_000));
        assert_eq!(w.c.input(b).unwrap().stance, Stance::Stand);
        assert!(w.slots.climbs().is_empty(), "named once");
        assert!(
            w.due.is_empty() && w.moves.is_empty(),
            "nothing left running"
        );
        // It walks on, up the bank.
        let d = w.c.claim(b, &walk_shape()).expect("a walk takes the legs");
        let v = Vec3::new(0, 0, -1_000_000);
        w.c.set(b, d, Part::Velocity(v, replica::pose::Mode::Surface))
            .expect("steered by the walk");
        assert!(w.c.step(&w.floors, 50_000, 20_000_000).refused.is_empty());
        let q = w.c.body(b).unwrap().pose.position;
        assert_eq!(q.z, -1_050_000, "walked one tick at 1 m/s");
        paths.push(path);
    }
    assert_eq!(paths[0], paths[1], "the same for the same inputs");
}

/// E11d: a seat whose floor is now far from it (as if its thing were moved by its creator to where no floor is
/// within 3 m): the rise ends `off-surface` at contact, by name, and the body is not stuck. It stays seated, its seat
/// held, a seated driver on its legs (it does seated things), it leaves the world as a seated body does
/// (`release_body`), and with floor near again it rises as normal.
#[test]
fn e11d_a_seat_with_no_floor_nearby_stays_seated_and_is_not_stuck() {
    let (mut w, b, _, handed) = seated_then_rise(floor_only(4_000, -5_000, 5_000, 5_000), &[LAKE]);
    let e = handed
        .expect("a hand-off at contact")
        .expect_err("no floor within the bound");
    assert_eq!(e.name, "off-surface", "{e}");
    assert!(e.detail.contains("within 3000000 µm"), "{e}");
    run_near(&mut w, i64::MAX);
    assert_eq!(
        w.c.body(b).unwrap().pose.support,
        Support::Slot,
        "seated still"
    );
    assert_eq!(w.slots.holder(w.chair), Some(b), "its slot held");
    assert!(
        !w.c.carried(b) && w.slots.climbs().is_empty(),
        "no climb, nothing moved"
    );
    let running = w.c.claims(b).unwrap().running().clone();
    assert!(
        running.values().all(|i| i.shape == seated_shape()),
        "held seated"
    );
    assert!(
        w.due.is_empty() && w.moves.is_empty(),
        "nothing left running"
    );
    // Floor near again: it rises at the stand point, as any rise.
    w.floors
        .insert(fixture(1), floor_only(-5_000, -5_000, 5_000, 5_000));
    let (contact, handed) = rise_to_contact(&mut w, b, 9_000_000);
    assert!(matches!(handed, Some(Ok(_))), "{handed:?}");
    let p = stepped_off(&mut w, b, contact);
    assert_eq!(
        (p.position.x, p.position.z),
        (0, 300_000),
        "at the stand point"
    );
    // And a body left seated so leaves the world as a seated body does.
    let (mut w, b, _, _) = seated_then_rise(floor_only(4_000, -5_000, 5_000, 5_000), &[LAKE]);
    run_near(&mut w, i64::MAX);
    assert_eq!(w.slots.release_body(b), Some((w.chair, None)));
    assert_eq!(w.slots.holder(w.chair), None);
}

/// E11d: a thing's other stand points come before the nearest floor. A thing with two seats 2 m apart, the floor only
/// round the second's stand point: the body in the first climbs out to that stand point, not to the floor's nearer
/// corner.
#[test]
fn e11d_the_things_other_stand_point_comes_first() {
    let mut w = world(chair());
    w.water = vec![LAKE];
    let b = w.bodies[0];
    let at = w.slots.place(w.chair).unwrap().clone();
    w.slots
        .add(PlaceAt {
            turns: Vec::new(),
            point: Vec3::new(2_000_000, at.point.y, 0),
            place: Place {
                slot: 2,
                ..at.place.clone()
            },
            ..at.clone()
        })
        .unwrap();
    let req = Request {
        body: b,
        thing: w.chair,
        slot: Some(1),
        mv: &mv("souls:sit"),
        stance: Stance::Sit,
    };
    let r = w.slots.commit(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        &mut w.moves,
        &Near,
        &w.floors,
        &[req],
        0,
    );
    r[0].1.as_ref().expect("started");
    run_near(&mut w, i64::MAX);
    assert_eq!(w.slots.held_place(b).unwrap().place.slot, 1);
    // The floor: x 1.5 m to 2.5 m, z 0 to 1 m. Its nearest point to the seat is (1.5 m, 0); the other seat's stand
    // point (2 m, 0.3 m) comes first.
    w.floors
        .insert(fixture(1), floor_only(1_500, 0, 2_500, 1_000));
    let (contact, handed) = rise_to_contact(&mut w, b, 2_000_000);
    assert!(matches!(handed, Some(Ok(_))), "{handed:?}");
    let climbs = w.slots.climbs();
    let [cl] = climbs.as_slice() else {
        panic!("{climbs:?}")
    };
    assert_eq!(
        (cl.to.x, cl.to.z),
        (2_000_000, 300_000),
        "the other slot's stand point"
    );
    step_until_landed(&mut w, b, contact + 1);
    let p = w.c.body(b).unwrap().pose.position;
    assert_eq!((p.x, p.z), (2_000_000, 300_000));
}

/// The chair's own box (E11d review): 2 m wide, 1 m deep, round its slot at the origin, µm.
fn hull() -> super::Footprint {
    vec![[
        [-1_000_000, -500_000],
        [1_000_000, -500_000],
        [1_000_000, 500_000],
        [-1_000_000, 500_000],
    ]]
}

/// E11d review: the bank is 1.5 m behind the seat, water between, and a thin wall (200 mm, across the whole water)
/// stands in it. No line from the seat to the bank passes only over water, so the body does not climb through the
/// wall: the rise ends `off-surface` and it stays seated. With water where the wall was, it climbs out.
#[test]
fn e11d_a_seat_behind_a_thin_wall_does_not_climb_through_it() {
    let bank = || floor_only(-5_000, -5_000, 5_000, -1_500);
    let walled = [
        [-5_000_000, -800_000, 5_000_000, 5_000_000],
        [-5_000_000, -5_000_000, 5_000_000, -1_000_000],
    ];
    let (w, b, _, handed) = seated_then_rise(bank(), &walled);
    let e = handed.expect("a hand-off").expect_err("refused");
    assert_eq!(e.name, "off-surface", "{e}");
    assert_eq!(
        w.c.body(b).unwrap().pose.support,
        Support::Slot,
        "seated still"
    );
    assert_eq!(w.slots.holder(w.chair), Some(b));
    let (mut w, b, _, handed) = seated_then_rise(bank(), &[LAKE]);
    assert!(matches!(handed, Some(Ok(_))), "{handed:?}");
    let [cl] = w.slots.climbs()[..] else {
        panic!("one climb")
    };
    assert_eq!((cl.to.x, cl.to.z), (0, -1_500_000));
    assert!(w.c.carried(b));
}

/// Reviewer, PR #4848: a climb out never lands a body in ground sealed off from the main ground. Water round the seat,
/// a strip of floor 0.8 m in front of it and the bank 1 m behind it: the strip is the nearest landing, but sealed off
/// (a pocket no walk reaches), it is passed over for the nearest unsealed one, the bank.
#[test]
fn a_climb_out_passes_over_a_sealed_pocket_for_the_main_ground() {
    let floor = || {
        floor_of(&[
            [-5_000, -5_000, 5_000, -1_000, 0],
            [-5_000, 800, 5_000, 2_000, 0],
        ])
    };
    let (mut w, _, _, handed) = seated_then_rise(floor(), &[LAKE]);
    assert!(matches!(handed, Some(Ok(_))), "{handed:?}");
    let [cl] = w.slots.climbs()[..] else {
        panic!("one climb")
    };
    assert_eq!((cl.to.x, cl.to.z), (0, 800_000), "the strip is nearest");
    let pocket = [-5_000_000, 0, 5_000_000, 5_000_000];
    let (mut w, b, _, handed) = seated_then_rise_sealed(floor(), &[LAKE], &[pocket]);
    assert!(matches!(handed, Some(Ok(_))), "{handed:?}");
    let [cl] = w.slots.climbs()[..] else {
        panic!("one climb")
    };
    assert_eq!(
        (cl.to.x, cl.to.z),
        (0, -1_000_000),
        "the bank, on the main ground"
    );
    assert!(w.c.carried(b));
    // With every landing sealed the body still climbs out, to the nearest: never kept in its seat for good.
    let all = [-5_000_000, -5_000_000, 5_000_000, 5_000_000];
    let (mut w, b, _, handed) = seated_then_rise_sealed(floor(), &[LAKE], &[all]);
    assert!(matches!(handed, Some(Ok(_))), "{handed:?}");
    let [cl] = w.slots.climbs()[..] else {
        panic!("one climb")
    };
    assert_eq!((cl.to.x, cl.to.z), (0, 800_000), "the nearest, sealed");
    assert!(w.c.carried(b));
}

/// E11d review: the seat's thing (its own box, [`hull`]) is moored against another hull (z -1.3 m to -0.5 m, no
/// water), and the bank lies beyond it. The climb may pass over its own hull but not the other: refused, seated
/// still. With water where the other hull was, it climbs over its own hull and the water to the bank.
#[test]
fn e11d_a_seat_against_another_hull_does_not_climb_through_it() {
    let bank = || floor_only(-5_000, -5_000, 5_000, -1_500);
    let moored = [
        [-5_000_000, 500_000, 5_000_000, 5_000_000],
        [-5_000_000, -5_000_000, 5_000_000, -1_300_000],
    ];
    for (water, climbs) in [(&moored[..], false), (&[LAKE][..], true)] {
        let mut w = world(chair());
        w.water = water.to_vec();
        w.slots.footprint(w.chair, hull());
        let b = w.bodies[0];
        w.sit(&[0], &mv("souls:sit"))[0].1.clone().expect("started");
        w.run(i64::MAX);
        w.floors.insert(fixture(1), bank());
        let (_, handed) = rise_to_contact(&mut w, b, 2_000_000);
        if climbs {
            assert!(matches!(handed, Some(Ok(_))), "{handed:?}");
            assert_eq!(w.slots.climbs().len(), 1);
        } else {
            let e = handed.expect("a hand-off").expect_err("refused");
            assert_eq!(e.name, "off-surface", "{e}");
            assert_eq!(w.slots.holder(w.chair), Some(b), "seated still");
            assert!(w.slots.climbs().is_empty());
        }
    }
}

/// E11d review: a climb out never lands on a body. The seat faces the water (its stand point 300 mm behind it) and
/// the floor starts 300 mm in front, where another body stands once body 0 is seated (100 mm aside of the seat's
/// line; it comes after the sit, which it would be in the way of, P4e R1). The nearest floor points are within
/// [`crate::controller::LANDING_ROOM`] of it, so the body climbs out to the nearest one clear of it.
#[test]
fn e11d_a_climb_out_never_lands_on_another_body() {
    let mut w = world(Place {
        stand: [0, -300_000],
        ..chair()
    });
    w.water = vec![LAKE];
    let b = w.bodies[0];
    let req = Request {
        body: b,
        thing: w.chair,
        slot: None,
        mv: &mv("souls:sit"),
        stance: Stance::Sit,
    };
    let r = w.slots.commit(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        &mut w.moves,
        &Near,
        &w.floors,
        &[req],
        0,
    );
    r[0].1.as_ref().expect("started");
    run_near(&mut w, i64::MAX);
    w.floors
        .insert(fixture(1), floor_only(-5_000, 300, 5_000, 5_000));
    let other = w.mint.mint().expect("id");
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    let placed = w.floors[&fixture(1)]
        .place(other, frame, Vec3::new(100_000, 0, 300_000), Quat::IDENTITY)
        .expect("placed");
    w.c.add(family(), placed).expect("added");
    let o = w.c.body(other).unwrap().pose.position;
    assert_eq!((o.x, o.z), (100_000, 300_000), "body 1 on the floor's edge");
    let (contact, handed) = rise_to_contact(&mut w, b, 2_000_000);
    assert!(matches!(handed, Some(Ok(_))), "{handed:?}");
    let [cl] = w.slots.climbs()[..] else {
        panic!("one climb")
    };
    let apart =
        |p: Vec3| (i128::from(p.x - o.x).pow(2) + i128::from(p.z - o.z).pow(2)).isqrt() as i64;
    assert_ne!(
        (cl.to.x, cl.to.z),
        (0, 300_000),
        "not the nearest floor point: body 1 is there"
    );
    assert!(
        apart(cl.to) >= crate::controller::LANDING_ROOM,
        "clear of body 1: {} µm",
        apart(cl.to)
    );
    step_until_landed(&mut w, b, contact + 1);
    let p = w.c.body(b).unwrap().pose.position;
    assert!(
        apart(p) >= crate::controller::LANDING_ROOM,
        "landed clear of body 1"
    );
}

/// A floor of pieces, each `[x0, z0, x1, z1, y]` mm (E11d recheck).
fn floor_of(pieces: &[[i32; 5]]) -> Surface {
    Surface::new(
        fixture(1),
        pieces
            .iter()
            .map(|&[x0, z0, x1, z1, y]| {
                let corners = vec![[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]];
                Piece {
                    outline: vec![corners.clone()],
                    vertices: corners,
                    triangles: vec![[0, 2, 1], [0, 3, 2]],
                    ground: crate::gaits::Ground::Dry,
                }
            })
            .collect(),
    )
}

/// E11d recheck: a restart that finds a body killed early in a climb out, still over its own hull (the chair's box,
/// [`hull`]), with a bank 1.5 m away beyond another hull moored alongside (z -1.3 m to -0.5 m, no water) and a bank
/// 2 m away across open water: it climbs on to the far bank, as the live climb would, never through the other hull.
/// With no water at all it is left where the log had it (`resume-held`), never carried through a cut.
#[test]
fn e11d_a_restart_mid_climb_climbs_on_by_the_climbs_rule_not_through_another_hull() {
    let mut w = world(chair());
    w.slots.footprint(w.chair, hull());
    let floor = floor_of(&[
        [-5_000, -5_000, 5_000, -1_500, 0],
        [-5_000, 2_000, 5_000, 5_000, 0],
    ]);
    let water = [
        [-5_000_000, 500_000, 5_000_000, 2_000_000],
        [-5_000_000, -1_500_000, 5_000_000, -1_300_000],
    ];
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    let b = w.bodies[0];
    let at = Vec3::new(0, 0, -200_000);
    let wet = Wet {
        floors: &w.floors,
        water: &water,
        sealed: &[],
        every_class: false,
    };
    let build = replica::kinds::sizes::Build::STANDARD;
    let r = w
        .slots
        .resume(&wet, &floor, b, frame, at, Quat::IDENTITY, build);
    let super::Resumed::Climbs(to) = r else {
        panic!("climbs on: {r:?}")
    };
    assert_eq!(
        (to.x, to.z),
        (0, 2_000_000),
        "the far bank, across the water"
    );
    assert_eq!(r.name(), "climb-out");
    assert!(to.z > at.z, "away from the other hull, never across it");
    let nearest = crate::ground::exits::nearest(floor.pieces(), at).unwrap().1;
    assert!(
        nearest.z < 0,
        "the nearest legal point is the near bank, behind the other hull"
    );
    let dry = Wet {
        floors: &w.floors,
        water: &[],
        sealed: &[],
        every_class: false,
    };
    let r = w
        .slots
        .resume(&dry, &floor, b, frame, at, Quat::IDENTITY, build);
    assert_eq!(r, super::Resumed::Held, "no clean way: left where it is");
    assert_eq!(r.name(), "resume-held");
    let p = super::placed_off(&floor, b, frame, at, Quat::IDENTITY, build).unwrap();
    assert_eq!(p.pose.position, at, "placed where the log had it");
}

/// E11d recheck: a climb out lands within a step's height (220 mm) of the seat's own floor. The bank behind the seat
/// 1 m away is 300 mm up: refused, seated still. At 200 mm up it is climbed onto.
#[test]
fn e11d_a_climb_out_steps_up_no_more_than_a_step() {
    for (y, climbs) in [(300, false), (200, true)] {
        let (mut w, b, _, handed) =
            seated_then_rise(floor_of(&[[-5_000, -5_000, 5_000, -1_000, y]]), &[LAKE]);
        if climbs {
            assert!(matches!(handed, Some(Ok(_))), "{y} mm: {handed:?}");
            let [cl] = w.slots.climbs()[..] else {
                panic!("one climb")
            };
            assert_eq!(cl.to.y, i64::from(y) * 1000, "on the bank");
        } else {
            let e = handed.expect("a hand-off").expect_err("refused");
            assert_eq!(e.name, "off-surface", "{y} mm: {e}");
            assert_eq!(w.slots.holder(w.chair), Some(b), "seated still");
        }
    }
}

/// 0.135 E16: a slot that holds two bodies (a tent's `sleep`, `most: 2`) takes two, each at its own place in the slot,
/// the slot's point and the other place 560 mm off, and refuses a third `place-taken`, naming both holders. A rise
/// frees exactly that body's place: the other stays where it is, and the next body takes the freed place.
#[test]
fn e16_a_slot_of_two_holds_two_bodies_each_at_its_own_place() {
    let (sit, rise) = (mv("souls:sit"), mv("souls:rise"));
    let mut w = world(chair());
    let mut two = w.slots.place(w.chair).expect("the chair").clone();
    let other = Vec3::new(560_000, 0, 0);
    two.more = vec![other];
    assert_eq!(two.most(), 2);
    w.slots.replace(w.chair, vec![two]).expect("unoccupied");
    let id = w.mint.mint().expect("id");
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    // The third beside the slot, out of the others' ways to their places (P4e R1).
    let placed = w.floors[&fixture(1)]
        .place(id, frame, Vec3::new(-280_000, 0, -250_000), Quat::IDENTITY)
        .expect("placed");
    w.c.add(family(), placed).expect("added");
    w.bodies.push(id);
    let b = w.bodies.clone();
    let out = w.sit(&[0, 1, 2], &sit);
    assert!(out[0].1.is_ok() && out[1].1.is_ok(), "two fit: {out:?}");
    let r = out[2].1.as_ref().expect_err("the third is refused");
    assert_eq!(r.name, "place-taken");
    assert!(
        r.detail.contains(&show(b[0])) && r.detail.contains(&show(b[1])),
        "names both holders: {r}"
    );
    w.run(i64::MAX);
    let slot = Frame {
        node: w.chair,
        slot: Some(1),
    };
    let at = |w: &World, body| {
        let p = w.c.body(body).expect("a body").pose;
        assert_eq!((p.support, p.frame), (Support::Slot, slot));
        p.position
    };
    assert_eq!(at(&w, b[0]), Vec3::ZERO, "the first at the slot's point");
    assert_eq!(at(&w, b[1]), other, "the second at its own place");
    assert_eq!(w.slots.spot_of(b[1]), Some((w.chair, 1, 1)));
    assert_eq!(w.slots.holders_in(w.chair, 1), vec![b[0], b[1]]);
    let geo = w.geo();
    w.slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            b[0],
            &rise,
            2_000_000,
        )
        .expect("rising");
    w.run(i64::MAX);
    assert!(matches!(
        w.c.body(b[0]).expect("a body").pose.support,
        Support::Surface { .. }
    ));
    assert_eq!(
        w.slots.holders_in(w.chair, 1),
        vec![b[1]],
        "only b0's place"
    );
    assert_eq!(at(&w, b[1]), other, "b1 never moved");
    // b0, stood up at the stand point, is in the way of any sit into the slot's point (P4e R1): refused by name until
    // it has gone.
    stepped_off(&mut w, b[0], 2_000_000);
    let out = w.sit(&[2], &sit);
    let r = out[0].1.as_ref().expect_err("b0 in the way");
    assert_eq!(r.name, "place-way-taken");
    assert!(r.detail.contains(&show(b[0])), "names b0: {r}");
    assert!(w.c.remove(b[0]), "b0 leaves");
    w.bodies.remove(0);
    let out = w.sit(&[1], &sit);
    out[0].1.as_ref().expect("the freed place");
    w.run(i64::MAX);
    assert_eq!(
        at(&w, b[2]),
        Vec3::ZERO,
        "the freed place, the slot's point"
    );
    assert_eq!(w.slots.spot_of(b[2]), Some((w.chair, 1, 0)));
}

/// 0.135 E16, review of #4549: a restart seats each body again at the place the checkpoint had it, never another. A
/// at place 0 and B at place 1; A rises; the world restarts with B's logged position. B comes back at place 1, though
/// place 0 is free and lower; a body whose own place is taken takes the lowest free one.
#[test]
fn e16_a_restart_seats_a_body_at_its_own_place() {
    let (sit, rise) = (mv("souls:sit"), mv("souls:rise"));
    let other = Vec3::new(560_000, 0, 0);
    let two = |w: &mut World| {
        let mut p = w.slots.place(w.chair).expect("the chair").clone();
        p.more = vec![other];
        w.slots.replace(w.chair, vec![p]).expect("unoccupied");
    };
    let mut w = world(chair());
    two(&mut w);
    let (a, b) = (w.bodies[0], w.bodies[1]);
    let out = w.sit(&[0, 1], &sit);
    assert!(out.iter().all(|o| o.1.is_ok()), "{out:?}");
    w.run(i64::MAX);
    assert_eq!(w.slots.spot_of(b), Some((w.chair, 1, 1)));
    let geo = w.geo();
    w.slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            a,
            &rise,
            2_000_000,
        )
        .expect("rising");
    w.run(i64::MAX);
    let logged = w.c.body(b).expect("b").pose.position;
    assert_eq!(logged, other);
    // The restart: the same bodies standing again (the fixture's), the places registered anew, B restored.
    let mut w = world(chair());
    two(&mut w);
    w.slots
        .restore(
            &mut w.c,
            b,
            (w.chair, Some(1)),
            Some(logged),
            None,
            Stance::Sit,
            3_000_000,
        )
        .expect("restored");
    assert_eq!(w.slots.spot_of(b), Some((w.chair, 1, 1)), "its own place");
    assert_eq!(w.c.body(b).expect("b").pose.position, other, "not moved");
    assert_eq!(
        w.slots.holders_in(w.chair, 1),
        vec![b],
        "place 0 still free"
    );
    // A body whose kept place is taken falls back to the lowest free one.
    w.slots
        .restore(
            &mut w.c,
            a,
            (w.chair, Some(1)),
            Some(other),
            None,
            Stance::Sit,
            3_000_000,
        )
        .expect("restored");
    assert_eq!(w.slots.spot_of(a), Some((w.chair, 1, 0)));
}

/// N14: the chair as a cabin on a run along the floor, across and back between its own stop and one 3 m on (z), each
/// a stop of 10 s, at 1 m/s; the far stop's stand point is in front of the seat there as at its own.
fn cabin(w: &mut World) -> crate::courses::Table {
    use crate::courses::{Course, Shape, Station};
    let at = w.slots.place(w.chair).expect("the chair").clone();
    let far = Vec3::new(at.point.x, at.point.y, at.point.z + 3_000_000);
    let course = Course {
        stations: vec![
            Station {
                at: at.point,
                dwell: 10_000_000,
            },
            Station {
                at: far,
                dwell: 10_000_000,
            },
        ],
        shape: crate::courses::Shape::ThereAndBack,
        speed: 1_000_000,
        t0: 0,
        within: 30_000_000,
    };
    let _ = Shape::Loop;
    let there = PlaceAt {
        turns: Vec::new(),
        point: far,
        ..at.clone()
    };
    w.slots
        .run(
            w.chair,
            at.place.slot,
            &course,
            vec![(0, at), (1, there)],
            &std::collections::BTreeSet::from([0]),
        )
        .expect("a run");
    course.load().expect("loads")
}

fn rise_at(w: &mut World, b: Id, now: i64) -> Result<u64, replica::effects::Refusal> {
    let (rise, geo) = (mv("souls:rise"), w.geo());
    w.slots.rise(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        &mut w.moves,
        &geo,
        b,
        &rise,
        now,
    )
}

fn sit_at(w: &mut World, i: usize, now: i64) -> Result<u64, replica::effects::Refusal> {
    let (geo, m) = (w.geo(), mv("souls:sit"));
    let slot = w.slots.place(w.chair).expect("the chair").place.slot;
    let req = [Request {
        body: w.bodies[i],
        thing: w.chair,
        slot: Some(slot),
        mv: &m,
        stance: Stance::Sit,
    }];
    let w = &mut *w;
    w.slots
        .commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            &w.floors,
            &req,
            now,
        )
        .remove(0)
        .1
}

#[test]
fn n14_a_seat_that_moves_with_its_cabin_is_boarded_and_left_only_at_a_stop() {
    let mut w = world(chair());
    let table = cabin(&mut w);
    let slot = w.slots.place(w.chair).expect("the chair").place.slot;
    assert!(w.slots.runs(w.chair, slot));
    let b = w.bodies[0];
    // Not boarded while the cabin is between stops, nor with less than a crossing of its stop left.
    let name = |r: Result<u64, replica::effects::Refusal>| r.map(|_| ()).map_err(|e| e.name);
    assert_eq!(
        name(sit_at(&mut w, 0, 11_000_000)),
        Err("boarding-frame-away")
    );
    assert_eq!(
        name(sit_at(&mut w, 0, 9_000_000)),
        Err("boarding-frame-away")
    );
    // Nor at the far stop, 3 m from where a form walks its rider (its own stand point): it is left there, not boarded.
    assert_eq!(
        name(sit_at(&mut w, 0, 14_000_000)),
        Err("boarding-frame-away")
    );
    assert!(w.slots.is_empty(), "nothing held");
    // Boarded at its own stop.
    sit_at(&mut w, 0, 0).expect("boarded at its stop");
    w.run(8_000_000);
    let p = w.c.body(b).expect("a body").pose;
    assert_eq!(p.support, Support::Slot);
    let seated = p.position;
    // On its way the rider stays in its seat, carried: a rise is refused and nothing moves it.
    assert_eq!(
        name(rise_at(&mut w, b, 11_500_000)),
        Err("boarding-frame-away")
    );
    let p = w.c.body(b).expect("a body").pose;
    assert_eq!(
        (p.support, p.position),
        (Support::Slot, seated),
        "carried on"
    );
    assert_eq!(w.slots.held_by(b), Some(w.chair));
    // The seat moves by its course alone: never more than its speed allows between two ticks, so no jump.
    let mut last = table.at(0).expect("at").0;
    for t in (0..40_000_000).step_by(50_000) {
        let now = table.at(t).expect("at").0;
        let d = (now.z - last.z).abs() + (now.x - last.x).abs() + (now.y - last.y).abs();
        assert!(d <= 50_001, "{d} um in one tick at {t}");
        last = now;
    }
    // At the far stop it rises at that stop's stand point, 3 m on from where it got on.
    let now = 14_000_000;
    assert!(matches!(table.stopped(now), Ok(Some(s)) if s.station == 1));
    let n = rise_at(&mut w, b, now).expect("rises at the far stop");
    let contact = w.moves.record(n).expect("in progress").contact_at();
    w.run(contact + 1);
    let p = stepped_off(&mut w, b, contact);
    let stand = w
        .slots
        .place(w.chair)
        .expect("the chair")
        .stand()
        .expect("a point");
    assert!(matches!(p.support, Support::Surface { .. }));
    assert_eq!((p.position.x, p.position.z), (stand.x, stand.z + 3_000_000));
    assert_eq!(w.slots.holder(w.chair), None);
}

#[test]
fn n14_a_rider_whose_legs_another_claim_takes_is_never_set_down_between_stops() {
    let mut w = world(chair());
    cabin(&mut w);
    let b = w.bodies[0];
    let n = sit_at(&mut w, 0, 0).expect("started");
    let contact = w.moves.record(n).expect("in progress").contact_at();
    w.run(contact + 1);
    // Its sit is cancelled after contact while the cabin is under way: it keeps its seat and is carried on.
    let d = w.c.claim(b, &walk_shape()).expect("a walk takes the legs");
    let held = {
        let w = &mut w;
        w.slots.cancel(
            &mut w.c,
            &mut w.due,
            &mut w.moves,
            &w.floors,
            b,
            n,
            12_000_000,
            Name::new("test:left").expect("a name"),
        )
    };
    assert_eq!(held, Some(true), "still holds its place");
    assert_eq!(w.c.body(b).expect("a body").pose.support, Support::Slot);
    assert_eq!(w.slots.held_by(b), Some(w.chair));
    // Its walk ends; at the next stop it rises there.
    w.c.release(b, d).expect("the walk ends");
    rise_at(&mut w, b, 14_000_000).expect("rises at the next stop");
}

#[test]
fn n14_a_trip_ends_at_the_next_stop_and_a_board_waits_for_the_cabin() {
    use replica::encode::Value;
    let mut w = world(chair());
    cabin(&mut w);
    w.slots.trip_ends(w.chair, vec![(28, Value::Uint(0))]);
    // Asked at its stop first, as a start finds it: no trip ends.
    assert!(w.slots.trip_ended(0).is_empty());
    assert!(w.slots.trip_ended(11_000_000).is_empty(), "between stops");
    // It comes to the far stop: the trip ends there, once.
    assert_eq!(
        w.slots.trip_ended(14_000_000),
        vec![(w.chair, vec![(28, Value::Uint(0))])]
    );
    assert!(w.slots.trip_ended(15_000_000).is_empty());
    // A form that sits is let walk to it only while the cabin waits at its own stop with a crossing's time left; else
    // the refusal says when it is back (a lap of 26 s: 10 s there, 3 s on, 10 s at the far stop, 3 s back).
    assert!(w.slots.boardable_seat(w.chair, 0).is_ok());
    for t in [9_000_000, 11_000_000, 14_000_000] {
        let r = w.slots.boardable_seat(w.chair, t).expect_err("away");
        assert_eq!(r.name, "boarding-frame-away");
        assert!(r.detail.contains("26000000"), "{r}");
        // #8184: and in whole seconds, rounded up, the words a Soul waits by
        let in_s = (26_000_000 - t + 999_999) / 1_000_000;
        assert!(
            r.detail.ends_with(&format!("at 26000000 us, in {in_s} s")),
            "{r}"
        );
    }
    assert!(w.slots.boardable_seat(w.chair, 26_000_000).is_ok());
}

/// #8184: what a refusal says of a trip's end is when the world then ends it. One cabin: between its stops, just
/// arrived, and standing before the next trip. Then a second seat out of step, which comes to a stop and leaves it
/// before the first arrives: at every tick of two minutes, the time said is the tick the trip next ends at.
#[test]
fn n14_trip_ends_at_says_when_the_world_then_ends_the_trip() {
    use replica::encode::Value;
    const TICK: i64 = 50_000;
    let mut w = world(chair());
    cabin(&mut w);
    assert_eq!(w.slots.trip_ends_at(w.chair, 0), None, "no trip to end");
    w.slots.trip_ends(w.chair, vec![(28, Value::Uint(0))]);
    assert!(w.slots.trip_ended(0).is_empty());
    // It stands 10 s, crosses in 3 s and stands 10 s at the far stop.
    assert_eq!(w.slots.trip_ends_at(w.chair, 1_000_000), Some(13_000_000));
    assert!(w.slots.trip_ended(11_000_000).is_empty());
    assert_eq!(
        w.slots.trip_ends_at(w.chair, 11_000_000),
        Some(13_000_000),
        "between stops"
    );
    assert_eq!(
        w.slots.trip_ends_at(w.chair, 13_020_000),
        Some(13_020_000),
        "just arrived, its end not yet told"
    );
    assert_eq!(w.slots.trip_ended(13_050_000).len(), 1);
    assert_eq!(
        w.slots.trip_ends_at(w.chair, 13_050_000),
        Some(26_000_000),
        "ended: the next trip's end, back at its own stop"
    );

    let mut w = world(chair());
    cabin(&mut w);
    let at = w.slots.place(w.chair).expect("the chair").clone();
    let (_, _, course) = w.slots.slot_courses().next().expect("its run");
    let mut quick = course.clone();
    quick.stations.iter_mut().for_each(|s| s.dwell = 1_000_000);
    w.slots
        .run(
            w.chair,
            at.place.slot + 1,
            &quick,
            vec![(0, at.clone()), (1, at)],
            &std::collections::BTreeSet::from([0]),
        )
        .expect("a second run");
    w.slots.trip_ends(w.chair, vec![(28, Value::Uint(0))]);
    let (mut said, mut ended) = (Vec::new(), Vec::new());
    for now in (0..120_000_000).step_by(usize::try_from(TICK).unwrap()) {
        if !w.slots.trip_ended(now).is_empty() {
            ended.push(now);
        }
        said.push((now, w.slots.trip_ends_at(w.chair, now).expect("a time")));
    }
    assert!(ended.len() > 5, "{ended:?}");
    assert!(
        said.contains(&(10_500_000, 16_000_000)),
        "past 13 s, when only one stands"
    );
    for (now, at) in said {
        let Some(next) = ended.iter().find(|e| **e > now) else {
            continue;
        };
        assert!(
            (*next - at) >= 0 && next - at < TICK,
            "at {now}: said {at}, ended {next}"
        );
    }
}

/// N14 review: a big wheel's gondolas share one stand point, so the free-slot choice was always gondola 1, aloft 14
/// steps of 16. A request naming no slot takes a gondola that waits at the platform now, whichever it is.
#[test]
fn n14_a_big_wheel_is_boarded_at_whichever_gondola_waits_at_the_platform() {
    use replica::rules::json::{Value as Json, parse};
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/rides");
    let entry = parse(&std::fs::read_to_string(dir.join("big_wheel.json")).unwrap()).unwrap();
    let mut w = world(chair());
    let wheel = w.mint.mint().expect("id");
    let floor = fixture(1);
    let mm = |v: &Json| {
        let a = v.arr().unwrap();
        let n = |k: usize| match a[k] {
            Json::Int(n) => i64::try_from(n).unwrap() * 1000,
            _ => panic!("a whole mm"),
        };
        Vec3::new(n(0), n(1), n(2))
    };
    let mut registered = BTreeMap::new();
    for (n, (_, s)) in (1u64..).zip(entry.get("slots").unwrap().obj().unwrap()) {
        let at = mm(s.get("at_mm").unwrap());
        let stand_name = s.get("stand").unwrap().str().unwrap();
        let st = mm(entry
            .get("points")
            .unwrap()
            .get(stand_name)
            .unwrap()
            .get("at_mm")
            .unwrap());
        let p = PlaceAt {
            thing: wheel,
            place: Place {
                slot: n,
                height: at.y,
                stand: [st.x - at.x, st.z - at.z],
            },
            point: at,
            facing: Quat::IDENTITY,
            floor,
            more: Vec::new(),
            turns: Vec::new(),
        };
        w.slots.add(p.clone()).expect("a place");
        registered.insert(n, p);
    }
    let runs =
        crate::courses::rides::seat_runs(&entry, &registered, &|p| Some(p), &|_, _| Some(0), 0);
    assert_eq!(runs.len(), 16);
    for r in &runs {
        w.slots
            .run(wheel, r.slot, &r.course, r.stops.clone(), &r.own)
            .expect("a run");
    }
    // A step at which gondola 1 is up the wheel: its fifth stop.
    let table = runs[0].course.load().unwrap();
    let t = table
        .legs
        .iter()
        .filter(|l| l.stop.is_some())
        .nth(4)
        .unwrap()
        .start
        + 1;
    assert!(!w.slots.at_own_stop(wheel, 1, t), "gondola 1 is aloft");
    let waiting: Vec<u64> = (1..=16)
        .filter(|s| w.slots.at_own_stop(wheel, *s, t))
        .collect();
    assert_eq!(
        waiting.len(),
        2,
        "two gondolas wait at the platform: {waiting:?}"
    );
    assert!(w.slots.boardable_seat(wheel, t).is_ok());
    // A sit naming no gondola takes one of those two.
    let body = w.bodies[0];
    let sit = mv("souls:sit");
    let req = [Request {
        body,
        thing: wheel,
        slot: None,
        mv: &sit,
        stance: Stance::Sit,
    }];
    let w = &mut w;
    let out = w.slots.commit(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        &mut w.moves,
        &Near,
        &w.floors,
        &req,
        t,
    );
    assert!(out[0].1.is_ok(), "{:?}", out[0].1);
    let (_, slot, _) = w.slots.spot_of(body).expect("held");
    assert!(waiting.contains(&slot), "took gondola {slot}");
}

/// P4e R2: a rise never lands on a standing body. Body 0 seated, another body comes to stand on the chair's stand
/// point; the rise passes over the stand point and every point out from it within its bound (each within
/// LANDING_ROOM of that body) and climbs out: one `climb-out` for body 0, landing at least LANDING_ROOM from the
/// other. Before: handed onto the stand point, on the other.
#[test]
fn p4e_a_rise_climbs_out_past_a_body_standing_at_the_stand_point() {
    let sit = mv("souls:sit");
    let mut w = world(chair());
    let b = w.bodies[0];
    assert!(w.sit(&[0], &sit)[0].1.is_ok(), "seated");
    run_near(&mut w, i64::MAX);
    let other = w.mint.mint().expect("id");
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    let stand = w.slots.place(w.chair).unwrap().stand().unwrap();
    let placed = w.floors[&fixture(1)]
        .place(other, frame, stand, Quat::IDENTITY)
        .expect("placed");
    w.c.add(family(), placed).expect("added");
    let (contact, handed) = rise_to_contact(&mut w, b, 2_000_000);
    assert!(matches!(handed, Some(Ok(_))), "{handed:?}");
    let [cl] = w.slots.climbs()[..] else {
        panic!("one climb out")
    };
    assert_eq!(cl.body, b);
    let o = w.c.body(other).unwrap().pose.position;
    let apart =
        |p: Vec3| (i128::from(p.x - o.x).pow(2) + i128::from(p.z - o.z).pow(2)).isqrt() as i64;
    assert!(
        apart(cl.to) >= crate::controller::LANDING_ROOM,
        "lands clear of the other: {} µm",
        apart(cl.to)
    );
    step_until_landed(&mut w, b, contact + 1);
    let p = w.c.body(b).unwrap().pose.position;
    assert!(apart(p) >= crate::controller::LANDING_ROOM, "landed clear");
}

/// Where a body handed off its seat comes to stand: the end of its step off, or of its climb out, else where it is.
fn landing(w: &mut World, b: Id) -> Vec3 {
    let climbed = w
        .slots
        .climbs()
        .into_iter()
        .find(|cl| cl.body == b)
        .map(|cl| cl.to);
    w.c.gliding_to(b)
        .or(climbed)
        .unwrap_or_else(|| w.c.body(b).unwrap().pose.position)
}

/// #6718: another body standing 400 mm from the chair's stand point, past LANDING_ROOM but nearer than two standard
/// bodies keep apart ([`Size::apart_mm`]): the rise lands at least that far from it. Before: on the stand point,
/// 400 mm from it, two bodies at rest nearer than the crowd gate's 540 mm.
#[test]
fn a_rise_keeps_the_classes_distance_from_a_body_standing_near_the_stand_point() {
    let mut w = world(chair());
    let b = w.bodies[0];
    assert!(w.sit(&[0], &mv("souls:sit"))[0].1.is_ok(), "seated");
    run_near(&mut w, i64::MAX);
    let other = w.mint.mint().expect("id");
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    let stand = w.slots.place(w.chair).unwrap().stand().unwrap();
    let at = Vec3::new(stand.x + 400_000, stand.y, stand.z);
    let placed = w.floors[&fixture(1)]
        .place(other, frame, at, Quat::IDENTITY)
        .expect("placed");
    w.c.add(family(), placed).expect("added");
    let (_, handed) = rise_to_contact(&mut w, b, 2_000_000);
    assert!(matches!(handed, Some(Ok(_))), "{handed:?}");
    let o = w.c.body(other).unwrap().pose.position;
    let p = landing(&mut w, b);
    let apart = (i128::from(p.x - o.x).pow(2) + i128::from(p.z - o.z).pow(2)).isqrt() as i64;
    assert!(
        apart >= Size::Standard.apart_mm(Size::Standard) * 1000,
        "lands {apart} µm from the other"
    );
}

/// #7469: a large body seated, a crowd standing round the chair, every point of the floor within reach of it nearer
/// some body than the classes' distance apart ([`Size::apart_mm`], and than two standard bodies' 560 mm), none within
/// [`crate::controller::LANDING_ROOM`] of the stand point: the rise is not refused `off-surface` (the Soul kept seated
/// for good, as a large one was in the crowd gate's indoors scene), it lands on the floor clear of every body by
/// LANDING_ROOM, the slot is let go, and its legs are free for a walk.
#[test]
fn a_large_body_rising_in_a_crowd_keeps_landing_room_rather_than_stay_seated() {
    let chair = chair();
    let point = Vec3::new(0, chair.height, 0);
    // The world's first body stands 2 m out, clear of the crowd; the large one takes the chair.
    let mut w = world_with(chair, point, -5_000, 2_000_000);
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    let large = replica::kinds::sizes::Build {
        size: Size::Large,
        height_mm: 1_750,
        hover_mm: 0,
        grip_mm: None,
    };
    let b = w.mint.mint().expect("id");
    let placed = w.floors[&fixture(1)]
        .place(b, frame, Vec3::new(-100_000, 0, 300_000), Quat::IDENTITY)
        .expect("placed");
    w.c.add_built(family(), placed, large).expect("added");
    w.slots.admit(b, large);
    w.bodies.push(b);
    w.every_class = true;
    assert!(w.sit(&[2], &mv("souls:sit"))[0].1.is_ok(), "seated");
    run_near(&mut w, i64::MAX);
    assert_eq!(w.c.body(b).unwrap().pose.support, Support::Slot);
    // A grid 600 mm apart, its squares centred on the stand point (0, 300 mm): no point lies more than 424 mm from a
    // body, and the stand point is past LANDING_ROOM from each.
    let stand = w.slots.place(w.chair).unwrap().stand().unwrap();
    assert_eq!((stand.x, stand.z), (0, 300_000), "the chair's stand point");
    let mut crowd: Vec<Id> = w.bodies[..2].to_vec();
    let fixed: Vec<Vec3> = crowd
        .iter()
        .map(|o| w.c.body(*o).unwrap().pose.position)
        .collect();
    for i in -7..=6i64 {
        for j in -6..=7i64 {
            let at = Vec3::new(300_000 + 600_000 * i, stand.y, 600_000 * j);
            if fixed.iter().any(|q| {
                let (dx, dz) = (at.x - q.x, at.z - q.z);
                dx * dx + dz * dz < 300_000 * 300_000
            }) {
                continue;
            }
            let other = w.mint.mint().expect("id");
            let placed = w.floors[&fixture(1)]
                .place(other, frame, at, Quat::IDENTITY)
                .expect("placed");
            w.c.add(family(), placed).expect("added");
            crowd.push(other);
        }
    }
    let (_, handed) = rise_to_contact(&mut w, b, 2_000_000);
    assert!(matches!(handed, Some(Ok(_))), "it rises: {handed:?}");
    let p = landing(&mut w, b);
    run_near(&mut w, i64::MAX);
    let me = w.c.body(b).unwrap();
    assert_ne!(
        me.pose.support,
        Support::Slot,
        "out of its slot, on the floor"
    );
    assert_eq!(w.slots.holder(w.chair), None, "let go");
    assert!(w.c.claim(b, &walk_shape()).is_ok(), "a walk takes its legs");
    for o in crowd {
        let q = w.c.body(o).unwrap().pose.position;
        let d = (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt() as i64;
        assert!(
            d >= crate::controller::LANDING_ROOM,
            "lands {d} µm from {}",
            show(o)
        );
    }
}

/// #7647: a large body seated in a chair whose own point has no straight way out to the floor (the floor begins 200 mm
/// in front of it: as a seat over its own thing's cut), the sit admitted for the stand point on its exit. Another body
/// stands on that exit, so every point on it is taken: the rise is stood beside the exit point, where the floor reaches
/// from it, clear of that body. Before: refused `off-surface` and kept seated, though its sit was admitted.
#[test]
fn an_admitted_large_sit_rises_beside_its_exit_when_a_body_stands_on_it() {
    let chair = chair();
    let point = Vec3::new(0, chair.height, 0);
    let mut w = world_with(chair, point, 200, 2_000_000);
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    let large = replica::kinds::sizes::Build {
        size: Size::Large,
        height_mm: 1_750,
        hover_mm: 0,
        grip_mm: None,
    };
    let b = w.mint.mint().expect("id");
    let placed = w.floors[&fixture(1)]
        .place(b, frame, Vec3::new(-100_000, 0, 300_000), Quat::IDENTITY)
        .expect("placed");
    w.c.add_built(family(), placed, large).expect("added");
    w.slots.admit(b, large);
    w.bodies.push(b);
    w.every_class = true;
    assert!(w.sit(&[2], &mv("souls:sit"))[0].1.is_ok(), "seated");
    run_near(&mut w, i64::MAX);
    assert_eq!(w.c.body(b).unwrap().pose.support, Support::Slot);
    let stand = w.slots.place(w.chair).unwrap().stand().unwrap();
    assert_eq!((stand.x, stand.z), (0, 300_000), "the chair's stand point");
    let other = w.mint.mint().expect("id");
    let placed = w.floors[&fixture(1)]
        .place(
            other,
            frame,
            Vec3::new(0, stand.y, stand.z + 250_000),
            Quat::IDENTITY,
        )
        .expect("placed");
    w.c.add(family(), placed).expect("added");
    let (_, handed) = rise_to_contact(&mut w, b, 2_000_000);
    assert!(matches!(handed, Some(Ok(_))), "it rises: {handed:?}");
    let p = landing(&mut w, b);
    run_near(&mut w, i64::MAX);
    assert_ne!(w.c.body(b).unwrap().pose.support, Support::Slot);
    assert_eq!(w.slots.holder(w.chair), None, "let go");
    assert!(w.c.claim(b, &walk_shape()).is_ok(), "a walk takes its legs");
    assert!(p.z >= 200_000, "on the floor: {p:?}");
    let q = w.c.body(other).unwrap().pose.position;
    let d = (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt() as i64;
    assert!(
        d >= crate::controller::LANDING_ROOM,
        "lands {d} µm from the other"
    );
    let s = (i128::from(p.x - stand.x).pow(2) + i128::from(p.z - stand.z).pow(2)).isqrt() as i64;
    assert!(
        s <= super::rise_bound(large),
        "within its bound of the stand point: {s} µm"
    );
}

/// #7647, the other way: as [`an_admitted_large_sit_rises_beside_its_exit_when_a_body_stands_on_it`], but once seated
/// the floor beside the exit is cut off from it (a box's cut each side of a strip 200 mm wide along the exit, every point
/// of it within landing room of the other body): the points beside are free of bodies, but no floor reaches them from
/// the exit's point, so the body is never stood there.
/// Nothing else holds it: the rise is refused by name (`off-surface`) and it stays seated, its seat held.
#[test]
fn a_large_sit_is_not_stood_beside_its_exit_across_a_cut() {
    let chair = chair();
    let point = Vec3::new(0, chair.height, 0);
    let mut w = world_with(chair, point, 200, 2_000_000);
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    let large = replica::kinds::sizes::Build {
        size: Size::Large,
        height_mm: 1_750,
        hover_mm: 0,
        grip_mm: None,
    };
    let b = w.mint.mint().expect("id");
    let placed = w.floors[&fixture(1)]
        .place(b, frame, Vec3::new(-100_000, 0, 300_000), Quat::IDENTITY)
        .expect("placed");
    w.c.add_built(family(), placed, large).expect("added");
    w.slots.admit(b, large);
    w.bodies.push(b);
    w.every_class = true;
    assert!(w.sit(&[2], &mv("souls:sit"))[0].1.is_ok(), "seated");
    run_near(&mut w, i64::MAX);
    assert_eq!(w.c.body(b).unwrap().pose.support, Support::Slot);
    w.floors.insert(
        fixture(1),
        floor_of(&[
            [-100, 260, 100, 5_000, 0],
            [-5_000, 200, -400, 5_000, 0],
            [400, 200, 5_000, 5_000, 0],
        ]),
    );
    let stand = w.slots.place(w.chair).unwrap().stand().unwrap();
    let other = w.mint.mint().expect("id");
    let placed = w.floors[&fixture(1)]
        .place(
            other,
            frame,
            Vec3::new(0, stand.y, stand.z + 250_000),
            Quat::IDENTITY,
        )
        .expect("placed");
    w.c.add(family(), placed).expect("added");
    let (_, handed) = rise_to_contact(&mut w, b, 2_000_000);
    let e = handed.expect("a hand-off").expect_err("refused");
    assert_eq!(e.name, "off-surface", "{e}");
    assert_eq!(
        w.c.body(b).unwrap().pose.support,
        Support::Slot,
        "seated still"
    );
    assert_eq!(w.slots.holder(w.chair), Some(b), "its place held");
}

/// #6718: a body gliding to the chair's stand point (a step off another seat, begun this tick, still where it sat)
/// keeps it: the rise lands at least two standard bodies apart from where that one is going. Before: on the stand
/// point, where the other came to rest a moment later (two bodies at rest 50 mm apart in the crowd gate).
#[test]
fn a_rise_keeps_its_distance_from_where_another_body_is_gliding() {
    let mut w = world(chair());
    let b = w.bodies[0];
    assert!(w.sit(&[0], &mv("souls:sit"))[0].1.is_ok(), "seated");
    run_near(&mut w, i64::MAX);
    let other = w.mint.mint().expect("id");
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    let stand = w.slots.place(w.chair).unwrap().stand().unwrap();
    let placed = w.floors[&fixture(1)]
        .place(
            other,
            frame,
            Vec3::new(stand.x + 2_000_000, stand.y, stand.z),
            Quat::IDENTITY,
        )
        .expect("placed");
    w.c.add(family(), placed).expect("added");
    let glide = crate::controller::Glide {
        to: stand,
        from_at: 2_000_000,
        by: 3_000_000,
        land: Some(fixture(1)),
    };
    w.c.glide(other, glide).expect("gliding");
    let (_, handed) = rise_to_contact(&mut w, b, 2_000_000);
    assert!(matches!(handed, Some(Ok(_))), "{handed:?}");
    let p = landing(&mut w, b);
    let apart =
        (i128::from(p.x - stand.x).pow(2) + i128::from(p.z - stand.z).pow(2)).isqrt() as i64;
    assert!(
        apart >= Size::Standard.apart_mm(Size::Standard) * 1000,
        "lands {apart} µm from where the other is going"
    );
}

/// #6718: a rise lands clear of the next seat's way where it can: the chair's stand point lies 300 mm from the line
/// from a second chair's stand point to its seat, so a body standing there would refuse a sit into it (P4e R1); the
/// riser lands a landing room or more off that line instead.
#[test]
fn a_rise_lands_clear_of_the_next_places_way() {
    let mut w = world(chair());
    let b = w.bodies[0];
    let next = w.mint.mint().expect("id");
    let sit_at = Vec3::new(300_000, chair().height, 0);
    w.slots
        .add(PlaceAt {
            thing: next,
            point: sit_at,
            place: chair(),
            facing: Quat::IDENTITY,
            floor: fixture(1),
            more: Vec::new(),
            turns: Vec::new(),
        })
        .expect("a place");
    let way = (w.slots.place(next).unwrap().stand().unwrap(), sit_at);
    assert!(w.sit(&[0], &mv("souls:sit"))[0].1.is_ok(), "seated");
    run_near(&mut w, i64::MAX);
    let (_, handed) = rise_to_contact(&mut w, b, 2_000_000);
    assert!(matches!(handed, Some(Ok(_))), "{handed:?}");
    assert!(
        w.slots.climbs().into_iter().all(|cl| cl.body != b),
        "it rises beside its place, never climbs out for the way"
    );
    let p = landing(&mut w, b);
    // The line runs along z at the second chair's x, from its seat (z 0) to its stand point (z 300 mm).
    assert_eq!((way.0.x, way.1.x), (300_000, 300_000), "the way, along z");
    let off = if p.z < 0 {
        (i128::from(p.x - 300_000).pow(2) + i128::from(p.z).pow(2)).isqrt() as i64
    } else if p.z > way.0.z {
        (i128::from(p.x - 300_000).pow(2) + i128::from(p.z - way.0.z).pow(2)).isqrt() as i64
    } else {
        (p.x - 300_000).abs()
    };
    assert!(
        off >= crate::controller::LANDING_ROOM,
        "lands {off} µm from the next place's way, at {p:?}"
    );
}

/// Body 0 seated in the chair rises to its contact, with a second chair added first when `across` is set: turned a
/// quarter, its way into its place (from its stand point to its seat) runs through the chair's stand point, so every
/// point the rise may land on lies within a landing room of it. Whether the rise was handed off, whether the body
/// climbed out, and where it lands.
fn rise_across_a_way(across: bool) -> (bool, bool, Vec3) {
    let mut w = world(chair());
    let b = w.bodies[0];
    if across {
        let facing = Quat::from_yaw_mdeg(90_000).expect("a quarter turn");
        let [x, z] = chair().stand;
        let d = facing.rotate(Vec3::new(x, 0, z)).expect("turned");
        let mine = w.slots.place(w.chair).unwrap().stand().unwrap();
        let next = w.mint.mint().expect("id");
        w.slots
            .add(PlaceAt {
                thing: next,
                point: Vec3::new(mine.x - d.x / 2, chair().height, mine.z - d.z / 2),
                place: chair(),
                facing,
                floor: fixture(1),
                more: Vec::new(),
                turns: Vec::new(),
            })
            .expect("a place");
    }
    assert!(w.sit(&[0], &mv("souls:sit"))[0].1.is_ok(), "seated");
    run_near(&mut w, i64::MAX);
    let (_, handed) = rise_to_contact(&mut w, b, 2_000_000);
    let climbed = w.slots.climbs().into_iter().any(|cl| cl.body == b);
    (matches!(handed, Some(Ok(_))), climbed, landing(&mut w, b))
}

/// #6718 (review of #7355): with no point clear of another seat's way to land on, a rise lands as it did before: where
/// it lands with no such seat, never climbed out or refused for the way.
#[test]
fn a_rise_with_no_point_clear_of_a_way_lands_as_before() {
    // Every point a rise may land on lies within its bound of the stand point: under a landing room of the way.
    assert!(
        super::rise_bound(STANDARD_BUILD) < crate::controller::LANDING_ROOM,
        "no point clear of the way"
    );
    let (handed, climbed, alone) = rise_across_a_way(false);
    assert!(handed && !climbed, "alone, it rises beside its place");
    let (handed, climbed, across) = rise_across_a_way(true);
    assert!(handed, "the rise is handed off");
    assert!(!climbed, "never climbed out for the way");
    assert_eq!(
        (across.x, across.z),
        (alone.x, alone.z),
        "where it lands alone"
    );
}

/// #6995: a body is marked among the near where it is held, its place's point on the floor, whether it sat there or a
/// restart handed it back in: one path. Before, a restart handed it in with its mark left where it had been added
/// standing; added at the chair's stand point, it took the landing of the chair's own rise, which climbed out instead.
#[test]
fn a_restored_body_is_marked_where_it_is_held_as_one_that_sat() {
    let sit = mv("souls:sit");
    let mut w = world(chair());
    let b = w.bodies[0];
    assert!(w.sit(&[0], &sit)[0].1.is_ok(), "seated");
    run_near(&mut w, i64::MAX);
    let floor = w.slots.place(w.chair).unwrap().floor;
    let held = w.slots.place(w.chair).unwrap().point;
    assert_eq!(
        w.c.near().body(b),
        Some((floor, [held.x, held.z])),
        "a body that sat is marked where it is held"
    );
    let (other, bench) = (w.mint.mint().expect("id"), w.mint.mint().expect("id"));
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    let stand = w.slots.place(w.chair).unwrap().stand().unwrap();
    let placed = w.floors[&fixture(1)]
        .place(other, frame, stand, Quat::IDENTITY)
        .expect("placed");
    w.c.add(family(), placed)
        .expect("added standing at the chair's stand point");
    let mut second = w.slots.place(w.chair).unwrap().clone();
    second.thing = bench;
    second.point = Vec3::new(3_000_000, second.point.y, 0);
    w.slots.add(second).expect("a second place");
    w.slots
        .restore(
            &mut w.c,
            other,
            (bench, None),
            None,
            None,
            Stance::Sit,
            1_000_000,
        )
        .expect("restored into the second place");
    assert_eq!(
        w.c.near().body(other),
        Some((floor, [3_000_000, 0])),
        "a restored body is marked where it is held, not where it was added"
    );
    let (_, handed) = rise_to_contact(&mut w, b, 2_000_000);
    assert!(matches!(handed, Some(Ok(_))), "{handed:?}");
    assert!(w.slots.climbs().is_empty(), "rose at its stand point");
}

/// #6185: a walker near a seated body sees it where it sits, its place's point on the floor, not at the origin of
/// the walker's frame (the seated body's position is in its slot's frame). Before, walkers in Eden's rooms were held
/// at two radii from every seated body there, all read at the room's origin.
#[test]
fn a_seated_body_is_near_where_it_sits() {
    let sit = mv("souls:sit");
    let place = chair();
    let point = Vec3::new(0, place.height, 2_000_000);
    let mut w = world_with(place, point, -5_000, 2_300_000);
    let b = w.bodies[0];
    assert!(w.sit(&[0], &sit)[0].1.is_ok(), "seated");
    run_near(&mut w, i64::MAX);
    let floor = w.slots.place(w.chair).unwrap().floor;
    let held = w.slots.place(w.chair).unwrap().point;
    let other = w.mint.mint().expect("id");
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    let at = Vec3::new(held.x + 1_000_000, 0, held.z);
    let placed = w.floors[&fixture(1)]
        .place(other, frame, at, Quat::IDENTITY)
        .expect("placed");
    w.c.add(family(), placed)
        .expect("added standing beside the chair");
    let seen = crate::host::near_bodies(&w.c, other, floor, [at.x, at.z], 1_200_000);
    let it = seen
        .iter()
        .find(|n| n.id == b)
        .expect("the seated body is near");
    assert_eq!(
        (it.position.x, it.position.z),
        (held.x, held.z),
        "seen where it sits"
    );
}

/// Review of #5409: a sit beyond the move's reach is refused `out-of-reach` by the move, as before, whoever stands on
/// its long line to the seat; the way is judged only for a sit that would otherwise start.
#[test]
fn p4e_a_sit_out_of_reach_is_refused_out_of_reach_not_for_its_way() {
    let sit = mv("souls:sit");
    let mut w = world(chair());
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    for z in [3_000_000, 1_500_000] {
        let id = w.mint.mint().expect("id");
        let placed = w.floors[&fixture(1)]
            .place(id, frame, Vec3::new(0, 0, z), Quat::IDENTITY)
            .expect("placed");
        w.c.add(family(), placed).expect("added");
        w.bodies.push(id);
    }
    let out = w.sit(&[2], &sit);
    let r = out[0].1.as_ref().expect_err("refused");
    assert_eq!(r.name, "out-of-reach", "{r}");
    assert_eq!(w.slots.holder(w.chair), None);
}

/// Main's decision (28 Nov) on the review of #5409: only a body nearer the seat than the sitter is in its way, and
/// at the same distance the lower id, so two side by side in front of one seat never refuse each other for good. The
/// higher alone is refused `place-way-taken` naming the lower; asked together the lower sits and the higher is
/// refused `place-taken`, as before.
#[test]
fn p4e_two_side_by_side_never_refuse_each_other_for_good() {
    let sit = mv("souls:sit");
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    let pair = |w: &mut World| {
        for x in [-157_500, 157_500] {
            let id = w.mint.mint().expect("id");
            let placed = w.floors[&fixture(1)]
                .place(id, frame, Vec3::new(x, 0, 250_000), Quat::IDENTITY)
                .expect("placed");
            w.c.add(family(), placed).expect("added");
            w.bodies.push(id);
        }
    };
    let mut w = world(chair());
    pair(&mut w);
    let r = w.sit(&[3], &sit).remove(0).1.expect_err("the higher alone");
    assert_eq!(r.name, "place-way-taken");
    assert!(
        r.detail.contains(&show(w.bodies[2])),
        "names the lower: {r}"
    );
    let mut w = world(chair());
    pair(&mut w);
    let out = w.sit(&[2, 3], &sit);
    assert!(out[0].1.is_ok(), "the lower sits: {out:?}");
    assert_eq!(out[1].1.as_ref().expect_err("refused").name, "place-taken");
}

/// Main's decision (28 Nov): boarding a seat that moves with its cabin, at its stop, is never judged for the way:
/// riders board together. A body standing between the first and the seat refuses an ordinary sit, not this one.
#[test]
fn p4e_boarding_a_cabin_at_its_stop_is_not_judged_for_the_way() {
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    let between = |w: &mut World| {
        let id = w.mint.mint().expect("id");
        let placed = w.floors[&fixture(1)]
            .place(id, frame, Vec3::new(-40_000, 0, 150_000), Quat::IDENTITY)
            .expect("placed");
        w.c.add(family(), placed).expect("added");
        w.bodies.push(id);
    };
    let mut w = world(chair());
    between(&mut w);
    let r = sit_at(&mut w, 0, 0).expect_err("not a cabin");
    assert_eq!(r.name, "place-way-taken", "{r}");
    let mut w = world(chair());
    let _ = cabin(&mut w);
    between(&mut w);
    sit_at(&mut w, 0, 0).expect("boarded at its stop");
}

/// Puts the first body into the chair's slot standing (a standing slot, #5669: its point is where the feet are),
/// then starts its rise and runs to the rise's contact: the body, and the contact's time. Reach is not what these
/// tests are about: every point is within it ([`Near`]).
fn stood_then_rise(w: &mut World) -> (Id, i64) {
    let (sit, rise) = (mv("souls:sit"), mv("souls:rise"));
    let b = w.bodies[0];
    let req = Request {
        body: b,
        thing: w.chair,
        slot: None,
        mv: &sit,
        stance: Stance::Stand,
    };
    let r = w
        .slots
        .commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            &w.floors,
            &[req],
            0,
        )
        .remove(0)
        .1;
    r.expect("into the standing slot");
    run_near_until(w, i64::MAX);
    assert_eq!(w.c.body(b).expect("a body").pose.support, Support::Slot);
    let n = w
        .slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            b,
            &rise,
            2_000_000,
        )
        .expect("rising");
    let contact = w.moves.record(n).expect("in progress").contact_at();
    run_near_until(w, contact + 1);
    (b, contact)
}

/// Fires every timer due before `until`, every point within reach ([`Near`]).
fn run_near_until(w: &mut World, until: i64) {
    while let Some(t) = w.due.fire(until) {
        w.slots
            .fire(
                &mut w.c,
                &mut w.due,
                &mut w.mint,
                &mut w.moves,
                &Near,
                &w.floors,
                &t,
            )
            .expect("a move's timer");
    }
}

/// #5669: a body that stood in a raised standing slot (a lectern's 100 mm, a phone box's 120 mm, a stage's 940 mm) is
/// never set down at the floor's height at once: at the rise's contact it is on the floor's frame at the slot's point,
/// its height kept, and the world carries it to the stand point, no tick moving it more than a walk's 70 mm sideways
/// or a walk's 35 mm climb ([`super::CLIMB_RATE`]) up or down. A seat's rise is unchanged (the tests above).
#[test]
fn a_body_that_stood_in_a_raised_slot_steps_down_at_a_walk() {
    let walk = crate::gaits::WALK.speed * 50_000 / 1_000_000;
    // A walk up the steepest ground a body stands on (30°) climbs half its speed.
    let climb = crate::gaits::WALK.speed / 2 * 50_000 / 1_000_000;
    assert_eq!((walk, climb), (70_000, 35_000));
    for height in [100_000, 120_000, 940_000] {
        let mut w = world(Place { height, ..chair() });
        let (b, contact) = stood_then_rise(&mut w);
        let at = w.slots.place(w.chair).expect("the chair").clone();
        let stand = at.stand().expect("a stand point");
        let p = w.c.body(b).expect("a body").pose;
        assert_eq!(p.frame.node, at.floor, "on the floor's frame");
        assert_eq!(p.position, at.point, "at the slot's point, its height kept");
        assert!(w.c.carried(b), "carried by the world");
        let (mut t, mut last, mut ticks) = (contact, p.position, 0);
        while w.c.carried(b) {
            assert!(ticks < 200, "landed within 10 s");
            t += 50_000;
            ticks += 1;
            assert!(w.c.step(&w.floors, 50_000, t).refused.is_empty());
            let q = w.c.body(b).expect("a body").pose.position;
            let side = (i128::from(q.x - last.x).pow(2) + i128::from(q.z - last.z).pow(2)).isqrt();
            assert!(
                side <= i128::from(walk),
                "{height} µm: {side} µm sideways in a tick"
            );
            assert!(
                (q.y - last.y).abs() <= climb,
                "{height} µm: {} µm up or down in a tick",
                q.y - last.y
            );
            last = q;
        }
        let p = w.c.body(b).expect("a body").pose;
        assert_eq!(
            (p.position.x, p.position.y, p.position.z),
            (stand.x, 0, stand.z)
        );
        assert!(matches!(p.support, Support::Surface { .. }));
        assert!(ticks >= height / climb, "{ticks} ticks down {height} µm");
        assert_eq!(w.c.input(b).expect("a body").stance, Stance::Stand);
        assert_eq!(w.slots.holder(w.chair), None, "the slot is free");
    }
}

/// #5669: a body that stood in a raised slot over its thing's own box (the floor cut back under it: the chair's
/// footprint, as worldd registers a thing's solids) keeps the slot's height while it is over that cut, and comes down
/// only where it stands on the floor: it never sinks into its thing's own box. Each tick is within a walk's limits.
#[test]
fn a_body_that_stood_over_its_things_box_comes_down_only_off_it() {
    let height = 470_000;
    let place = Place {
        height,
        stand: [0, 489_000],
        ..chair()
    };
    let mut w = world_with(place, Vec3::new(0, height, 20_000), 528, 700_000);
    w.slots.footprint(
        w.chair,
        vec![[
            [-250_000, -250_000],
            [250_000, -250_000],
            [250_000, 228_000],
            [-250_000, 228_000],
        ]],
    );
    let (b, contact) = stood_then_rise(&mut w);
    let p = w.c.body(b).expect("a body").pose;
    assert_eq!(
        p.position,
        Vec3::new(0, height, 20_000),
        "at the slot's point"
    );
    let frame = Frame {
        node: fixture(1),
        slot: None,
    };
    let (mut t, mut last, mut over) = (contact, p.position, 0);
    while w.c.carried(b) {
        assert!(t < contact + 10_000_000, "landed within 10 s");
        t += 50_000;
        assert!(w.c.step(&w.floors, 50_000, t).refused.is_empty());
        let q = w.c.body(b).expect("a body").pose.position;
        let side = (i128::from(q.x - last.x).pow(2) + i128::from(q.z - last.z).pow(2)).isqrt();
        assert!(side <= 70_000, "{side} µm sideways in a tick");
        assert!(
            (q.y - last.y).abs() <= 35_000,
            "{} µm up or down",
            q.y - last.y
        );
        let flat = Vec3::new(q.x, 0, q.z);
        if w.floors[&fixture(1)]
            .place(b, frame, flat, Quat::IDENTITY)
            .is_err()
        {
            over += 1;
            assert_eq!(q.y, height, "over the cut at its slot's height: {q:?}");
        }
        last = q;
    }
    assert!(over > 0, "it crossed the cut");
    let p = w.c.body(b).expect("a body").pose;
    assert_eq!((p.position.x, p.position.y, p.position.z), (0, 0, 529_000));
    assert!(matches!(p.support, Support::Surface { .. }));
}

/// #5669, #8451: a raised standing slot whose step to its stand point is no way out (no footprint for the thing, the
/// floor cut back under its slot) and that has no climb out. A body is never handed in there: its hand-in is refused
/// `place-no-stand-point` before anything moves, the slot free, as a seat with nowhere to rise is (#1960). Before, it
/// was handed in on the seated rule (a rise point on the exit) and its rise then refused `off-surface` for good. A
/// body a restart hands back there is never put at the stand point at once, as a seat's sitter is: its rise is
/// refused `off-surface` and it stays in its slot, the slot held.
#[test]
fn a_body_that_stood_with_no_way_down_is_refused_never_put_down() {
    let place = Place {
        height: 470_000,
        stand: [0, 489_000],
        ..chair()
    };
    let mut w = world_with(place, Vec3::new(0, 470_000, 20_000), 528, 700_000);
    let b = w.bodies[0];
    let before = w.c.body(b).expect("a body").pose;
    let r = stand_in(&mut w, b);
    assert_eq!(r.expect_err("never handed in").name, "place-no-stand-point");
    assert_eq!(w.c.body(b).expect("a body").pose, before, "never moved");
    assert!(w.due.is_empty() && w.moves.is_empty(), "nothing started");
    assert_eq!(w.slots.holder(w.chair), None, "the slot free");
    restored_standing(&mut w, b);
    let (_, handed) = rise_to_contact(&mut w, b, 2_000_000);
    assert_eq!(
        handed.map(|h| h.map(|_| ()).map_err(|e| e.name)),
        Some(Err("off-surface"))
    );
    let p = w.c.body(b).expect("a body").pose;
    assert_eq!(p.support, Support::Slot, "still in its slot: {p:?}");
    assert!(!w.c.carried(b));
    assert_eq!(w.slots.holder(w.chair), Some(b), "its slot still held");
}

/// #8451 follow-up (#8470): a body an older build left standing in a place its rise cannot let it out of is handed back
/// there by a restart, as the log has it. The place: a lectern 470 mm up on its own box, its place's height saying
/// 100 mm (its floor cut down since: 370 mm below where the place stands, more than a step, so no climb out lands), the
/// floor from 1.2 m out (no rise point within the rise's bound of its stand point). Its hand-in is refused
/// `place-no-stand-point`. Restored, the restart's own last resort lets it out at once ([`Slots::let_out_restored`]):
/// handed onto the floor at its place, its place let go, carried along the straight way out over the box to the
/// floor's nearest point, at a walk's pace, never set down at once, never through another cut; it stands there and a
/// walk takes its legs. Never moved, held and refused by name (`place-no-way-out`): with no box of its own (the floor
/// cut back under it, no way out); with the floor past a climb out's bound ([`super::CLIMB_BOUND`]), never carried far
/// over its box; and when its carry is refused part way (a carry of its own already under way), handed back into its
/// place as the restore left it, the place still held.
#[test]
fn i8451_a_restart_lets_a_body_out_of_a_place_it_cannot_rise_from_by_a_straight_way_out() {
    let place = Place {
        height: 100_000,
        stand: [0, 489_000],
        ..chair()
    };
    let point = Vec3::new(0, 470_000, 20_000);
    let near_body = |w: &World, b: Id| {
        let others: Vec<Vec3> = w
            .bodies
            .iter()
            .filter(|&&o| o != b)
            .filter_map(|&o| w.c.body(o).map(|m| m.pose.position))
            .collect();
        move |p: Vec3| {
            others.iter().any(|q| {
                let (dx, dz) = (i128::from(p.x - q.x), i128::from(p.z - q.z));
                dx * dx + dz * dz < 600_000i128 * 600_000
            })
        }
    };
    for case in ["let out", "no box", "too far", "carry refused"] {
        let front = if case == "too far" { 3_800 } else { 1_200 };
        let mut w = world_with(
            place.clone(),
            point,
            front,
            i64::from(front) * 1000 + 800_000,
        );
        if case != "no box" {
            let to = i64::from(front) * 1000 - 100_000;
            w.slots.footprint(
                w.chair,
                vec![[
                    [-250_000, -250_000],
                    [250_000, -250_000],
                    [250_000, to],
                    [-250_000, to],
                ]],
            );
        }
        let b = w.bodies[0];
        assert_eq!(
            stand_in(&mut w, b)
                .expect_err("no hand-in admits it now")
                .name,
            "place-no-stand-point",
            "{case}"
        );
        if case == "carry refused" {
            let p = w.c.body(b).unwrap().pose.position;
            w.c.carry(
                b,
                super::climb_track(fixture(1), Vec3::new(p.x, 0, p.z + 100_000)),
            )
            .expect("a carry of its own");
        }
        restored_standing(&mut w, b);
        let restored = w.c.body(b).unwrap().pose;
        let taken = near_body(&w, b);
        let floors = w.floors.clone();
        let out = w
            .slots
            .let_out_restored(&mut w.c, &floors, b, &taken, 1_000_000)
            .expect("asked");
        println!("{case}: {out:?}");
        if case != "let out" {
            let super::LetOut::Held(r) = out else {
                panic!("{case}: held, {out:?}")
            };
            assert_eq!(r.name, super::NO_WAY_OUT, "{case}");
            assert_eq!(
                w.c.body(b).unwrap().pose,
                restored,
                "{case}: as the restore left it"
            );
            assert_eq!(w.slots.held_by(b), Some(w.chair), "{case}: held there");
            assert_eq!(w.slots.stance(b), Some(Stance::Stand), "{case}");
            continue;
        }
        let super::LetOut::SetDown(to) = out else {
            panic!("let out: {out:?}")
        };
        assert_eq!(w.slots.holder(w.chair), None, "its place let go at once");
        assert!(w.c.carried(b), "carried, never set down at once");
        let path = step_until_landed(&mut w, b, 1_000_000);
        for s in path.windows(2) {
            let (dx, dz) = (i128::from(s[1].x - s[0].x), i128::from(s[1].z - s[0].z));
            assert!(
                dx * dx + dz * dz <= 200_000i128 * 200_000,
                "at a walk's pace, a tick at a time: {s:?}"
            );
            assert!(s[1].x.abs() <= 250_000, "over the box: {s:?}");
        }
        let me = w.c.body(b).unwrap().pose;
        assert!(matches!(me.support, Support::Surface { .. }), "{me:?}");
        assert_eq!(
            (me.position.x, me.position.z),
            (to.x, to.z),
            "where it was let out to"
        );
        assert!(me.position.z >= 1_200_000, "on the floor: {me:?}");
        assert!(w.c.claim(b, &walk_shape()).is_ok(), "a walk takes its legs");
    }
}

/// `b`'s hand-in standing into the chair's slot at 0 µs (the sit move in the standing stance, as a form's standing
/// hand-off asks it), on the world's floors as [`run_near`] reads them: its answer.
fn stand_in(w: &mut World, b: Id) -> Result<crate::moves::Instance, replica::effects::Refusal> {
    let req = Request {
        body: b,
        thing: w.chair,
        slot: None,
        mv: &mv("souls:sit"),
        stance: Stance::Stand,
    };
    w.slots
        .commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            &Wet {
                floors: &w.floors,
                water: &w.water,
                sealed: &w.sealed,
                every_class: w.every_class,
            },
            &[req],
            0,
        )
        .remove(0)
        .1
}

/// `b` handed back standing into the chair's slot as a restart does from the log ([`Slots::restore`]): never judged
/// as a hand-in is, so a place no hand-in admits can still hold a body that stood there before.
fn restored_standing(w: &mut World, b: Id) {
    w.slots
        .restore(
            &mut w.c,
            b,
            (w.chair, None),
            None,
            None,
            Stance::Stand,
            1_000_000,
        )
        .expect("restored standing in its slot");
    assert_eq!(w.c.body(b).expect("a body").pose.support, Support::Slot);
}

/// Fires every timer due before `until`, every point within reach ([`Near`]): the names of the refusals the places
/// answered with.
fn refused_until(w: &mut World, until: i64) -> Vec<&'static str> {
    let mut out = Vec::new();
    while let Some(t) = w.due.fire(until) {
        let fired = w
            .slots
            .fire(
                &mut w.c,
                &mut w.due,
                &mut w.mint,
                &mut w.moves,
                &Near,
                &w.floors,
                &t,
            )
            .expect("a move's timer");
        if let (_, Some(Err(r))) = fired {
            out.push(r.name);
        }
    }
    out
}

/// #5695: a body boxed in a raised standing slot (no way to its stand point, no climb out; handed back there by a
/// restart, since no hand-in admits it, #8451) whose rise a walk cuts
/// short by taking its legs (`give_way`) is never left waiting: it is answered by name (`off-surface`), nothing is left
/// running, and it stays in its slot, the slot held. While the walk holds its legs a new rise is refused at once, by
/// name; once the walk ends a new rise is taken and answered by name again.
#[test]
fn a_boxed_in_body_that_stood_answers_by_name_and_takes_a_new_order() {
    let place = Place {
        height: 470_000,
        stand: [0, 489_000],
        ..chair()
    };
    let mut w = world_with(place, Vec3::new(0, 470_000, 20_000), 528, 700_000);
    let rise = mv("souls:rise");
    let b = w.bodies[0];
    // Never handed in there (#8451): only a restart hands a body back into such a place.
    assert!(stand_in(&mut w, b).is_err(), "no hand-in");
    restored_standing(&mut w, b);
    let rise_now = |w: &mut World, now: i64| {
        w.slots.rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            b,
            &rise,
            now,
        )
    };
    let in_slot = |w: &World| {
        assert!(
            w.due.is_empty() && w.moves.is_empty(),
            "nothing left running"
        );
        assert_eq!(w.c.body(b).expect("a body").pose.support, Support::Slot);
        assert!(!w.c.carried(b), "never moved");
        assert_eq!(w.slots.held_by(b), Some(w.chair), "its slot still held");
    };
    rise_now(&mut w, 2_000_000).expect("rising");
    let d = w.c.claim(b, &walk_shape()).expect("a walk takes the legs");
    assert_eq!(refused_until(&mut w, i64::MAX), vec!["off-surface"]);
    in_slot(&w);
    let r = rise_now(&mut w, 10_000_000).expect_err("its legs are the walk's");
    assert!(!r.name.is_empty(), "refused by name");
    in_slot(&w);
    w.c.release(b, d).expect("the walk ends");
    rise_now(&mut w, 20_000_000).expect("a new order is taken");
    assert_eq!(refused_until(&mut w, i64::MAX), vec!["off-surface"]);
    in_slot(&w);
}

/// #8451: a standing place admits only a body its rise lets out, for every class. Two places, each for a standard and
/// a medium body: one on the floor in a cut's clearance (a place to stand by a wall: its slot 60 mm off the floor's
/// edge, its stand point 100 mm out on the floor, no box of its own), and one raised over its thing's own box (a
/// platform's top: the slot 470 mm up, the floor cut back round the box, its stand point past it). A
/// hand-in either is refused `place-no-stand-point` before anything moves, or the body stands there and its rise then
/// lets it out: on the floor, its place free, its legs a walk's. Before, a body was handed in on the seated rule
/// (a rise point on the exit), its rise refused `off-surface` every time, the place held for good.
#[test]
fn i8451_a_standing_place_admits_only_a_body_its_rise_lets_out() {
    let by_a_cut = (
        Place {
            height: 0,
            stand: [0, 100_000],
            ..chair()
        },
        Vec3::new(0, 0, 0),
        60,
        false,
    );
    let raised = (
        Place {
            height: 470_000,
            stand: [0, 489_000],
            ..chair()
        },
        Vec3::new(0, 470_000, 20_000),
        528,
        true,
    );
    let mut seen = Vec::new();
    for (name, (place, point, front, own)) in [("by a cut", by_a_cut), ("raised", raised)] {
        for size in [Size::Standard, Size::Medium] {
            let mut w = world_with(place.clone(), point, front, 700_000);
            if own {
                w.slots.footprint(
                    w.chair,
                    vec![[
                        [-250_000, -250_000],
                        [250_000, -250_000],
                        [250_000, 228_000],
                        [-250_000, 228_000],
                    ]],
                );
            }
            let build = replica::kinds::sizes::Build {
                size,
                ..replica::kinds::sizes::Build::STANDARD
            };
            let b = w.mint.mint().expect("id");
            let frame = Frame {
                node: fixture(1),
                slot: None,
            };
            let placed = w.floors[&fixture(1)]
                .place(b, frame, Vec3::new(-1_500_000, 0, 600_000), Quat::IDENTITY)
                .expect("placed");
            // west of the place, clear of the world's own two bodies and of the line from them to it
            w.c.add_built(family(), placed, build).expect("added");
            w.slots.admit(b, build);
            w.every_class = true;
            let before = w.c.body(b).expect("a body").pose;
            let case = format!("{name}, {}", size.name());
            match stand_in(&mut w, b) {
                Err(r) => {
                    assert_eq!(r.name, "place-no-stand-point", "{case}: {r:?}");
                    assert_eq!(w.c.body(b).unwrap().pose, before, "{case}: never moved");
                    assert_eq!(w.slots.holder(w.chair), None, "{case}: the place free");
                    seen.push((case, false));
                }
                Ok(_) => {
                    run_near(&mut w, i64::MAX);
                    assert_eq!(w.c.body(b).unwrap().pose.support, Support::Slot, "{case}");
                    let (contact, handed) = rise_to_contact(&mut w, b, 2_000_000);
                    assert!(
                        matches!(handed, Some(Ok(_))),
                        "{case}: it rises: {handed:?}"
                    );
                    step_until_landed(&mut w, b, contact);
                    let me = w.c.body(b).unwrap().pose;
                    assert!(
                        matches!(me.support, Support::Surface { .. }),
                        "{case}: {me:?}"
                    );
                    assert!(
                        me.position.z >= i64::from(front) * 1000,
                        "{case}: on the floor {me:?}"
                    );
                    assert_eq!(w.slots.holder(w.chair), None, "{case}: let go");
                    assert!(
                        w.c.claim(b, &walk_shape()).is_ok(),
                        "{case}: a walk takes its legs"
                    );
                    seen.push((case, true));
                }
            }
        }
    }
    let seen: Vec<(&str, bool)> = seen.iter().map(|(c, a)| (c.as_str(), *a)).collect();
    assert_eq!(
        seen,
        vec![
            ("by a cut, standard", false),
            ("by a cut, medium", false),
            ("raised, standard", true),
            ("raised, medium", true),
        ],
        "which hand-ins are admitted"
    );
}

/// #8476: the entry rule a hand-in is refused `place-no-stand-point` by is [`super::rises_out`] itself, the rule worldd's
/// published place classes ask for each class: over #8451's two places (one by a cut, one raised over its thing's own
/// box), for a standard and a medium body, taken standing and seated, a hand-in is refused `place-no-stand-point`
/// exactly where `rises_out`, asked with the world's own holds and the thing's [`Slots::around`], says the body is
/// not let out again.
#[test]
fn i8476_the_hand_in_and_rises_out_agree_for_each_class_and_stance() {
    let by_a_cut = (
        Place {
            height: 0,
            stand: [0, 100_000],
            ..chair()
        },
        Vec3::new(0, 0, 0),
        60,
        false,
    );
    let raised = (
        Place {
            height: 470_000,
            stand: [0, 489_000],
            ..chair()
        },
        Vec3::new(0, 470_000, 20_000),
        528,
        true,
    );
    let mut seen = Vec::new();
    for (name, (place, point, front, own)) in [("by a cut", by_a_cut), ("raised", raised)] {
        for size in [Size::Standard, Size::Medium] {
            for stance in [Stance::Stand, Stance::Sit] {
                let mut w = world_with(place.clone(), point, front, 700_000);
                if own {
                    w.slots.footprint(
                        w.chair,
                        vec![[
                            [-250_000, -250_000],
                            [250_000, -250_000],
                            [250_000, 228_000],
                            [-250_000, 228_000],
                        ]],
                    );
                }
                let build = replica::kinds::sizes::Build {
                    size,
                    ..replica::kinds::sizes::Build::STANDARD
                };
                let b = w.mint.mint().expect("id");
                let frame = Frame {
                    node: fixture(1),
                    slot: None,
                };
                let placed = w.floors[&fixture(1)]
                    .place(b, frame, Vec3::new(-1_500_000, 0, 600_000), Quat::IDENTITY)
                    .expect("placed");
                w.c.add_built(family(), placed, build).expect("added");
                w.slots.admit(b, build);
                w.every_class = true;
                let case = format!("{name}, {}, {stance:?}", size.name());
                let at = w.slots.place(w.chair).expect("the place").clone();
                let rises = super::rises_out(
                    &Wet {
                        floors: &w.floors,
                        water: &w.water,
                        sealed: &w.sealed,
                        every_class: w.every_class,
                    },
                    &w.floors[&fixture(1)],
                    &at,
                    0,
                    stance,
                    b,
                    build,
                    !w.slots.holds_of(w.chair, at.place.slot).is_empty(),
                    std::sync::Arc::new(w.slots.around(w.chair)),
                )
                .expect("judged");
                let refused = hand_in_as(&mut w, b, stance)
                    .err()
                    .is_some_and(|r| r.name == "place-no-stand-point");
                assert_eq!(rises, !refused, "{case}");
                seen.push((case, rises));
            }
        }
    }
    let seen: Vec<(&str, bool)> = seen.iter().map(|(c, a)| (c.as_str(), *a)).collect();
    assert_eq!(
        seen,
        vec![
            ("by a cut, standard, Stand", false),
            ("by a cut, standard, Sit", true),
            ("by a cut, medium, Stand", false),
            ("by a cut, medium, Sit", true),
            ("raised, standard, Stand", true),
            ("raised, standard, Sit", true),
            ("raised, medium, Stand", true),
            ("raised, medium, Sit", true),
        ],
        "which bodies are let out"
    );
}

/// `b`'s hand-in into the chair's slot at 0 µs in `stance` (the sit move, as a form's sit or standing hand-off asks
/// it), on the world's floors as [`run_near`] reads them: its answer.
fn hand_in_as(
    w: &mut World,
    b: Id,
    stance: Stance,
) -> Result<crate::moves::Instance, replica::effects::Refusal> {
    let req = Request {
        body: b,
        thing: w.chair,
        slot: None,
        mv: &mv("souls:sit"),
        stance,
    };
    w.slots
        .commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            &Wet {
                floors: &w.floors,
                water: &w.water,
                sealed: &w.sealed,
                every_class: w.every_class,
            },
            &[req],
            0,
        )
        .remove(0)
        .1
}

/// #5883: a body handed standing into a slot of several places (E16: a dance floor's one slot for its dancers) takes
/// the free place nearest where it stands, the one its walk aimed at, not the lowest; a sit into the same slot keeps
/// the lowest free place, as before. A body already in the nearest place leaves it to the next nearest.
#[test]
fn i5883_a_standing_slot_of_several_places_is_taken_at_the_place_nearest_the_body() {
    let sit = mv("souls:sit");
    for (stance, before, want) in [
        (Stance::Stand, false, 2),
        (Stance::Sit, false, 0),
        (Stance::Stand, true, 1),
    ] {
        let mut w = world(chair());
        for b in std::mem::take(&mut w.bodies) {
            assert!(
                w.c.remove(b),
                "the fixture's bodies leave: nobody in the way"
            );
        }
        let mut many = w.slots.place(w.chair).expect("the chair").clone();
        many.more = vec![
            Vec3::new(900_000, 0, 0),
            Vec3::new(1_800_000, 0, 0),
            Vec3::new(-900_000, 0, 0),
        ];
        w.slots
            .replace(w.chair, vec![many.clone()])
            .expect("unoccupied");
        let floor = fixture(1);
        let frame = Frame {
            node: floor,
            slot: None,
        };
        // Bodies standing short of place 2 (the slot's frame turned onto the floor), 300 mm, and the next 900 mm: with
        // `before`, one handed in first takes place 2, so the next takes the next nearest, place 1.
        let d = many.facing.rotate(many.spot(2)).expect("turned");
        let near = Vec3::new(many.point.x + d.x, 0, many.point.z + d.z);
        let add = |w: &mut World, short: i64| {
            let id = w.mint.mint().expect("id");
            let p = Vec3::new(near.x, 0, near.z - short);
            let placed = w.floors[&floor]
                .place(id, frame, p, Quat::IDENTITY)
                .expect("placed");
            w.c.add(family(), placed).expect("added");
            id
        };
        let take = |w: &mut World, id: Id| {
            let req = Request {
                body: id,
                thing: w.chair,
                slot: None,
                mv: &sit,
                stance,
            };
            let w = &mut *w;
            w.slots
                .commit(
                    &mut w.c,
                    &mut w.due,
                    &mut w.mint,
                    &mut w.moves,
                    &Near,
                    &w.floors,
                    &[req],
                    0,
                )
                .remove(0)
                .1
                .expect("taken");
        };
        if before {
            let first = add(&mut w, 300_000);
            take(&mut w, first);
            assert_eq!(w.slots.spot_of(first), Some((w.chair, 1, 2)));
        }
        let id = add(&mut w, if before { 900_000 } else { 300_000 });
        take(&mut w, id);
        assert_eq!(
            w.slots.spot_of(id),
            Some((w.chair, 1, want)),
            "{stance:?}, one before: {before}"
        );
    }
}

/// #6774: a body handed into a place of an arrangement (rows toward a stage, pairs face to face) is held there turned
/// by its place's turn from the slot's front; a place with no turn holds its body unturned, the slot's front, as
/// before. Each takes the place it stands nearest, where its walk was sent (#5883), and one already placed keeps its
/// place and its turn.
#[test]
fn i6774_a_body_in_a_place_of_an_arrangement_is_turned_its_places_way() {
    let sit = mv("souls:sit");
    let mut w = world(chair());
    for b in std::mem::take(&mut w.bodies) {
        assert!(w.c.remove(b), "the fixture's bodies leave");
    }
    let mut rows = w.slots.place(w.chair).expect("the chair").clone();
    rows.more = vec![
        Vec3::new(900_000, 0, 0),
        Vec3::new(1_800_000, 0, 0),
        Vec3::new(-900_000, 0, 0),
    ];
    rows.turns = vec![90_000, 0, -45_000, 180_000];
    w.slots
        .replace(w.chair, vec![rows.clone()])
        .expect("unoccupied");
    let floor = fixture(1);
    let frame = Frame {
        node: floor,
        slot: None,
    };
    // A body standing 300 mm short of place `k` (the slot's frame turned onto the floor), taking it standing.
    let take = |w: &mut World, k: u32| {
        let d = rows.facing.rotate(rows.spot(k)).expect("turned");
        let id = w.mint.mint().expect("id");
        let p = Vec3::new(rows.point.x + d.x, 0, rows.point.z + d.z - 300_000);
        let placed = w.floors[&floor]
            .place(id, frame, p, Quat::IDENTITY)
            .expect("placed");
        w.c.add(family(), placed).expect("added");
        w.bodies.push(id);
        let req = Request {
            body: id,
            thing: w.chair,
            slot: None,
            mv: &sit,
            stance: Stance::Stand,
        };
        let w = &mut *w;
        w.slots
            .commit(
                &mut w.c,
                &mut w.due,
                &mut w.mint,
                &mut w.moves,
                &Near,
                &w.floors,
                &[req],
                0,
            )
            .remove(0)
            .1
            .expect("taken");
        assert_eq!(w.slots.spot_of(id), Some((w.chair, 1, k)), "place {k}");
        id
    };
    let held = |w: &World, b: Id| {
        let p = w.c.body(b).expect("a body").pose;
        assert_eq!(p.support, Support::Slot, "in the slot");
        (p.position, p.orientation)
    };
    let turned = |mdeg| Quat::from_yaw_mdeg(mdeg).expect("a turn");
    let first = take(&mut w, 0);
    let second = take(&mut w, 1);
    run_near(&mut w, i64::MAX);
    assert_eq!(
        held(&w, first),
        (Vec3::ZERO, turned(90_000)),
        "place 0, turned its way"
    );
    assert_eq!(
        held(&w, second),
        (rows.spot(1), Quat::IDENTITY),
        "place 1, the slot's front"
    );
    let third = take(&mut w, 2);
    run_near(&mut w, i64::MAX);
    assert_eq!(held(&w, third), (rows.spot(2), turned(-45_000)));
    assert_eq!(held(&w, first).1, turned(90_000), "kept");
}

/// #5883 review: a dancer standing on an outer place of a floor's one slot of several places (E16) rises from its own
/// place, within its own clearance of that place's stand point, never carried to the seat's stand point (the floor's
/// middle, place 0's), where another dancer stands held in the slot (a body the floor's index does not hold).
#[test]
fn i5883_an_outer_dancer_rises_within_its_own_clearance() {
    let (sit, rise) = (mv("souls:sit"), mv("souls:rise"));
    let mut w = world(Place {
        height: 0,
        ..chair()
    });
    for b in std::mem::take(&mut w.bodies) {
        assert!(w.c.remove(b), "the fixture's bodies leave");
    }
    let mut many = w.slots.place(w.chair).expect("the chair").clone();
    many.more = vec![
        Vec3::new(900_000, 0, 0),
        Vec3::new(1_800_000, 0, 0),
        Vec3::new(-900_000, 0, 0),
    ];
    w.slots
        .replace(w.chair, vec![many.clone()])
        .expect("unoccupied");
    let floor = fixture(1);
    let frame = Frame {
        node: floor,
        slot: None,
    };
    // one dancer at place 0's stand point (the middle), one at place 2's (the outer): each handed in standing there
    let mut stood = Vec::new();
    for k in [0, 2] {
        let s = super::spot_stand(&many, k).expect("a stand point");
        let id = w.mint.mint().expect("id");
        let placed = w.floors[&floor]
            .place(id, frame, Vec3::new(s.x, 0, s.z), Quat::IDENTITY)
            .expect("placed");
        w.c.add(family(), placed).expect("added");
        let req = Request {
            body: id,
            thing: w.chair,
            slot: None,
            mv: &sit,
            stance: Stance::Stand,
        };
        let r = w
            .slots
            .commit(
                &mut w.c,
                &mut w.due,
                &mut w.mint,
                &mut w.moves,
                &Near,
                &w.floors,
                &[req],
                0,
            )
            .remove(0)
            .1;
        r.expect("handed in standing");
        run_near_until(&mut w, i64::MAX);
        assert_eq!(w.slots.spot_of(id), Some((w.chair, 1, k)));
        stood.push(id);
    }
    let (middle, outer) = (stood[0], stood[1]);
    let n = w
        .slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            outer,
            &rise,
            2_000_000,
        )
        .expect("rising");
    let contact = w.moves.record(n).expect("in progress").contact_at();
    run_near_until(&mut w, contact + 1);
    let mut t = contact;
    while w.c.carried(outer) {
        assert!(t < contact + 10_000_000, "landed within 10 s");
        t += 50_000;
        assert!(w.c.step(&w.floors, 50_000, t).refused.is_empty());
    }
    let p = w.c.body(outer).expect("a body").pose.position;
    let own = super::spot_stand(&many, 2).expect("its stand point");
    let bound = super::rise_bound(w.c.build(outer).expect("a build"));
    let off = (i128::from(p.x - own.x).pow(2) + i128::from(p.z - own.z).pow(2)).isqrt();
    println!("outer dancer landed at {p:?}, {off} µm from its own stand point (bound {bound} µm)");
    assert!(off <= i128::from(bound), "{off} µm from its own place");
    let mid = super::spot_stand(&many, 0).expect("the middle");
    let apart = (i128::from(p.x - mid.x).pow(2) + i128::from(p.z - mid.z).pow(2)).isqrt();
    assert!(
        apart > 1_000_000,
        "not carried to the middle: {apart} µm from it"
    );
    assert_eq!(
        w.slots.spot_of(middle),
        Some((w.chair, 1, 0)),
        "the middle dancer stays"
    );
    assert_eq!(w.slots.spot_of(outer), None, "the outer place is free");
}

/// A floor of the pieces `rects`, each from (x0, z0) to (x1, z1), mm.
fn floor_rects(rects: &[[i32; 4]]) -> Surface {
    Surface::new(
        fixture(1),
        rects
            .iter()
            .map(|&[x0, z0, x1, z1]| {
                let corners = vec![[x0, 0, z0], [x1, 0, z0], [x1, 0, z1], [x0, 0, z1]];
                Piece {
                    outline: vec![corners.clone()],
                    vertices: corners,
                    triangles: vec![[0, 2, 1], [0, 3, 2]],
                    ground: crate::gaits::Ground::Dry,
                }
            })
            .collect(),
    )
}

/// The floor only east of x 200 mm: nothing along the chair's exit (the stand point, 300 mm in front, and out along
/// +z), a point beside the stand point 200 mm east (#6607).
const EAST: [i32; 4] = [200, -5_000, 5_000, 5_000];

/// #6607: a seated body whose rise point lies off the seat's exit, beside its stand point, with no way out to it (a
/// strip of no floor, neither water nor the chair's own boxes, between the slot and that point) is never set down
/// there at once: it climbs out, over the water west of the strip, to the bank behind the chair. Before the guard it
/// was stood 200 mm east of its stand point at once, across the strip.
#[test]
fn a_rise_point_off_the_exit_with_no_way_out_climbs_out_instead() {
    let water = [-5_000_000, -5_000_000, 100_000, 5_000_000];
    let (mut w, b, contact, handed) = seated_then_rise(
        floor_rects(&[EAST, [-5_000, -5_000, 100, -1_000]]),
        &[water],
    );
    let at = w.slots.place(w.chair).unwrap().clone();
    let floor = &w.floors[&fixture(1)];
    let (p, on_exit) = super::rise_point_by(
        floor,
        &at,
        b,
        replica::kinds::sizes::Build::STANDARD,
        &|_| false,
    )
    .unwrap()
    .expect("a rise point beside the stand point");
    assert!(!on_exit && p.x >= 200_000, "off the exit, east: {p:?}");
    handed
        .expect("a hand-off at contact")
        .expect("the stand is not refused");
    let climbs = w.slots.climbs();
    let [cl] = climbs.as_slice() else {
        panic!("one climb out, never a stand at the point beside: {climbs:?}")
    };
    assert_eq!((cl.body, cl.at), (b, contact));
    assert_eq!(
        (cl.to.x, cl.to.z),
        (0, -1_000_000),
        "the bank, over the water"
    );
    let path = step_until_landed(&mut w, b, contact);
    assert!(path.len() > 10, "a climb over time, not a jump: {path:?}");
    let pose = w.c.body(b).unwrap().pose;
    assert_eq!((pose.position.x, pose.position.z), (0, -1_000_000));
}

/// #6607: a sit whose only rise point lies off the exit is admitted only when the rise can reach it or climb out: with
/// no way out from the slot to it and no climb out (no water, none of the chair's own boxes to pass over), it is
/// refused up front (`place-no-stand-point`) and nothing changes; with the chair's own boxes registered, the line
/// from the slot passes over them to the floor, and the same sit is admitted.
#[test]
fn a_sit_whose_rise_point_is_off_the_exit_needs_a_way_out_or_a_climb() {
    let sit = mv("souls:sit");
    let mut w = world(chair());
    w.floors.insert(fixture(1), floor_rects(&[EAST]));
    let b = w.bodies[0];
    let before = w.c.body(b).unwrap().pose;
    let e = w.sit(&[0], &sit).remove(0).1.expect_err("refused");
    assert_eq!(e.name, "place-no-stand-point", "{e}");
    assert!(w.moves.is_empty() && w.slots.is_empty() && w.due.is_empty());
    assert_eq!(w.c.body(b).unwrap().pose, before);
    w.slots.footprint(
        w.chair,
        vec![[
            [-250_000, -250_000],
            [250_000, -250_000],
            [250_000, 228_000],
            [-250_000, 228_000],
        ]],
    );
    w.sit(&[0], &sit).remove(0).1.expect("admitted: a way out");
}

/// #6607 review: the way out a sit is checked for starts from the body's own place in the seat (a bench's second place,
/// 1 m east of the slot's point, on the floor), as the rise steps from it; from the slot's own point (off the floor,
/// no water, no boxes registered) there is none, so the check from there would refuse it.
#[test]
fn a_sit_in_a_second_place_is_checked_from_that_place() {
    let sit = mv("souls:sit");
    let mut w = world(chair());
    let mut at = w.slots.place(w.chair).unwrap().clone();
    at.more = vec![Vec3::new(1_000_000, 0, 0)];
    w.slots = super::Slots::new();
    w.slots.add(at).unwrap();
    // The first body takes place 0 on the whole floor; then the floor is cut back east of x 200 mm.
    w.sit(&[0], &sit).remove(0).1.expect("place 0");
    w.run(i64::MAX);
    w.floors.insert(fixture(1), floor_rects(&[EAST]));
    w.sit(&[1], &sit)
        .remove(0)
        .1
        .expect("place 1: a way out from it, along the floor");
    assert_eq!(w.slots.spot_of(w.bodies[1]), Some((w.chair, 1, 1)));
}

/// #5695: body 0 handed standing into the chair's slot by move `by` at 0 (a standing slot's hand-in, as a stage's
/// `step_up` makes it: worldd's served hand-in is the sit move, a form's own `souls:rise`): the move.
fn get_on(w: &mut World, by: &str) -> u64 {
    let m = mv(by);
    let req = Request {
        body: w.bodies[0],
        thing: w.chair,
        slot: None,
        mv: &m,
        stance: Stance::Stand,
    };
    w.slots
        .commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            &w.floors,
            &[req],
            0,
        )
        .remove(0)
        .1
        .expect("handed in standing")
}

/// One 50 ms tick from `t`: the timers due at its start fire, then the bodies step. Where `b` is after it on the
/// floor's frame (its slot's point while it is in the slot), and whether it is in the slot.
fn tick_on(w: &mut World, b: Id, t: i64) -> (Vec3, bool) {
    run_near_until(w, t + 1);
    assert!(w.c.step(&w.floors, 50_000, t + 50_000).refused.is_empty());
    let p = w.c.body(b).expect("a body").pose;
    if p.support == Support::Slot {
        (w.slots.place(w.chair).expect("the chair").point, true)
    } else {
        assert_eq!(p.frame.node, fixture(1), "on the floor's frame");
        (p.position, false)
    }
}

/// No step of `path` moves more than a walk's 70 mm sideways or a walk's 35 mm climb up or down
/// ([`super::RESUME_ABOVE`]).
fn within_a_walk(what: &str, path: &[Vec3]) {
    for (i, pair) in path.windows(2).enumerate() {
        let (a, q) = (pair[0], pair[1]);
        let side = (i128::from(q.x - a.x).pow(2) + i128::from(q.z - a.z).pow(2)).isqrt();
        assert!(side <= 70_000, "{what}, tick {i}: {side} µm sideways");
        assert!(
            (q.y - a.y).abs() <= super::RESUME_ABOVE,
            "{what}, tick {i}: {} µm up or down",
            q.y - a.y
        );
    }
}

/// Hands body 0 standing into a place `height` µm up at `point` (its x and z), the body at z `at` µm, and runs a
/// second past the move's contact: every tick within a walk, the body glided all the way up before contact and in
/// the slot from contact, never before, at its point.
fn rises_on(height: i64, point: Vec3, at: i64, by: &str) {
    let mut w = world_with(
        Place { height, ..chair() },
        Vec3::new(point.x, height, point.z),
        -5_000,
        at,
    );
    let b = w.bodies[0];
    let n = get_on(&mut w, by);
    let contact = w.moves.record(n).expect("in progress").contact_at();
    assert_eq!(
        contact,
        super::climb_glide(height).max(mv(by).phases[0].length),
        "{height} µm: the start-up waits for the climb"
    );
    let top = w.slots.place(w.chair).expect("the chair").point;
    let mut path = vec![w.c.body(b).expect("a body").pose.position];
    let mut t = 0;
    while t < contact + 1_000_000 {
        let (q, in_slot) = tick_on(&mut w, b, t);
        assert_eq!(in_slot, t >= contact, "{height} µm at {t} µs: in the slot");
        if t + 50_000 == contact {
            assert_eq!(q.y, top.y, "{height} µm: glided all the way up by contact");
        }
        path.push(q);
        t += 50_000;
    }
    within_a_walk(&format!("{height} µm up"), &path);
    assert_eq!(path.last(), Some(&top));
    assert_eq!(w.c.input(b).expect("a body").stance, Stance::Stand);
    assert_eq!(w.slots.holder(w.chair), Some(b));
    assert!(w.due.is_empty() && w.moves.is_empty(), "the move is done");
}

/// #5695 A1: a body handed standing into a place 940 mm above its floor (a stage's spots stand so) rises with its
/// glide onto it, no more than 35 mm and 70 mm sideways in any tick, over 2.05 s; it is handed in at the top, never
/// lifted 940 mm in one tick.
#[test]
fn i5695_a_body_gets_on_a_raised_standing_place_at_a_walks_climb() {
    assert_eq!(super::climb_glide(940_000), 2_050_000);
    rises_on(940_000, Vec3::ZERO, 300_000, "souls:sit");
    rises_on(940_000, Vec3::ZERO, 300_000, "souls:rise");
}

/// #5695 A3: the same rule on a place that is no stage, the test chair's slot taken standing 400 mm and 100 mm up
/// (a lectern's height, within the hand-in move's own start-up), and a body already under its place (nearer than
/// [`super::STEP_OFF_MIN`]: no glide on before #5695), which now glides up in height only.
#[test]
fn i5695_any_raised_standing_place_is_climbed_onto_at_a_walk() {
    assert_eq!(super::climb_glide(400_000), 900_000);
    assert_eq!(super::climb_glide(100_000), 250_000);
    assert_eq!(super::climb_glide(super::RESUME_ABOVE), 100_000);
    assert_eq!(super::climb_glide(0), 0);
    rises_on(400_000, Vec3::ZERO, 300_000, "souls:sit");
    rises_on(100_000, Vec3::ZERO, 300_000, "souls:sit");
    rises_on(100_000, Vec3::ZERO, 300_000, "souls:rise");
    rises_on(
        940_000,
        Vec3::new(-80_000, 0, 300_000),
        300_000,
        "souls:sit",
    );
}

/// #5695 A4: a hand-in cut part-way up (its form left) glides the body back to where it began, on its floor, no
/// faster than a walk's climb down even where it had glided up for less time than that takes; the slot is free.
#[test]
fn i5695_a_hand_in_cut_part_way_up_comes_back_down_at_a_walk() {
    for cut in [1_000_000, 1_600_000] {
        let mut w = world(Place {
            height: 940_000,
            ..chair()
        });
        let b = w.bodies[0];
        let start = w.c.body(b).expect("a body").pose.position;
        let n = get_on(&mut w, "souls:sit");
        let mut path = vec![start];
        let mut t = 0;
        while t < cut {
            path.push(tick_on(&mut w, b, t).0);
            t += 50_000;
        }
        let high = path.last().expect("a tick").y;
        assert!(high > 400_000, "{high} µm up at {cut} µs");
        let left = w.slots.cancel(
            &mut w.c,
            &mut w.due,
            &mut w.moves,
            &w.floors,
            b,
            n,
            t,
            Name::new("test:left").expect("a name"),
        );
        assert_eq!(left, Some(false), "the slot is given back");
        while w.c.carried(b) {
            assert!(t < cut + 5_000_000, "back down within 5 s");
            path.push(tick_on(&mut w, b, t).0);
            t += 50_000;
        }
        within_a_walk(&format!("cut at {cut} µs"), &path);
        let p = w.c.body(b).expect("a body").pose;
        assert_eq!(p.position, start, "back where it began");
        assert!(matches!(p.support, Support::Surface { .. }));
        assert_eq!(w.slots.holder(w.chair), None);
    }
}

/// #5695 A2: a restart while a body rises onto a raised standing place finds it on its floor's frame, not in the slot
/// (a checkpoint keeps no seat for it), above its floor: the restart carries it down at a walk's climb
/// ([`super::Resumed::Climbs`], as worldd carries it) to the floor under it, never leaving it between, nor in the slot.
#[test]
fn i5695_a_restart_mid_rise_carries_the_body_down_to_its_floor() {
    let mut w = world(Place {
        height: 940_000,
        ..chair()
    });
    let b = w.bodies[0];
    get_on(&mut w, "souls:sit");
    let mut t = 0;
    while t < 1_000_000 {
        tick_on(&mut w, b, t);
        t += 50_000;
    }
    let p = w.c.body(b).expect("a body").pose;
    assert!(p.position.y > 400_000 && p.support != Support::Slot);
    assert!(
        w.slots.seated().is_empty(),
        "nothing for a checkpoint to put back"
    );
    // The restart: the world's places again, and the body where the log had it.
    let place = w.slots.place(w.chair).expect("the chair").clone();
    let mut slots = Slots::new();
    slots.add(place).expect("a place");
    let (floor, frame) = (&w.floors[&fixture(1)], p.frame);
    let r = slots.resume(
        &w.floors,
        floor,
        b,
        frame,
        p.position,
        p.orientation,
        STANDARD_BUILD,
    );
    let to = Vec3::new(p.position.x, 0, p.position.z);
    assert_eq!(r, super::Resumed::Climbs(to));
    let mut m = super::placed_off(floor, b, frame, p.position, p.orientation, STANDARD_BUILD)
        .expect("placed");
    m.pose.position.y = p.position.y;
    let mut c = Controller::new();
    c.add(family(), m).expect("added");
    c.carry(
        b,
        super::step_down_track(frame.node, p.position, p.position, to),
    )
    .expect("carried down");
    let mut path = vec![p.position];
    while c.carried(b) {
        assert!(t < 10_000_000, "down within 9 s");
        t += 50_000;
        assert!(c.step(&w.floors, 50_000, t).refused.is_empty());
        path.push(c.body(b).expect("a body").pose.position);
    }
    within_a_walk("restarted mid-rise", &path);
    let q = c.body(b).expect("a body").pose;
    assert_eq!(q.position, to, "on its floor");
    assert!(matches!(q.support, Support::Surface { .. }));
    assert_eq!(slots.holder(w.chair), None);
}

/// #7265: a body seated in one place of a thing, asked to sit in another place of that same thing (a passenger taking
/// the helm of the boat it sits in), moves over to it from its seat: handed from slot to slot under the sit's driver,
/// never onto the floor, the place it left released at once and the new one held; the sit runs to its end there and
/// leaves it seated. A rise from there stands it up as from any seat. A walk that takes its legs mid-sit hands it onto
/// the floor and frees the seat, as after any sit's contact.
#[test]
fn i7265_a_body_seated_in_a_thing_moves_over_to_another_of_its_places() {
    let sit = mv("souls:sit");
    for cancelled in [false, true] {
        let mut w = world(chair());
        let mut place = chair();
        place.slot = 2;
        w.slots
            .add(PlaceAt {
                thing: w.chair,
                point: Vec3::new(-600_000, place.height, 0),
                place,
                facing: Quat::IDENTITY,
                floor: fixture(1),
                more: Vec::new(),
                turns: Vec::new(),
            })
            .expect("a place");
        let b = w.bodies[0];
        w.sit(&[0], &sit)[0].1.clone().expect("sat");
        w.run(i64::MAX);
        assert_eq!(w.slots.holder_in(w.chair, 1), Some(b), "seated in slot 1");
        // #8794: nobody could stand at the other place; one who never stands up needs no ground.
        w.slots.set_ground(w.chair, 2, false);
        let other = w.bodies[1];
        assert!(w.slots.ground_refused(b, w.chair, Some(2)).is_none());
        assert!(w.slots.ground_refused(other, w.chair, Some(2)).is_some());
        assert!(w.slots.full(w.chair, 2) && !w.slots.all_held(w.chair, 2));
        let geo = w.geo();
        let over = Request {
            body: b,
            thing: w.chair,
            slot: Some(2),
            mv: &sit,
            stance: Stance::Sit,
        };
        let out = w.slots.commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            &w.floors,
            &[over],
            2_000_000,
        );
        let n = *out[0].1.as_ref().expect("moves over");
        let in_slot = |w: &World, slot: u64| {
            let p = w.c.body(b).expect("a body").pose;
            assert_eq!(p.support, Support::Slot, "never on the floor");
            assert_eq!(
                p.frame,
                Frame {
                    node: w.chair,
                    slot: Some(slot)
                }
            );
            p.position
        };
        // Still in the frame of the place it sits in, as the world's tree has it, where it sat: never a jump. Both
        // places are its own until contact.
        assert_eq!(in_slot(&w, 1), Vec3::ZERO, "where it sat");
        assert_eq!(
            (w.slots.holder_in(w.chair, 1), w.slots.holder_in(w.chair, 2)),
            (Some(b), Some(b)),
            "the place it leaves is kept until contact"
        );
        if cancelled {
            // A walk that takes its legs before contact: back in the place it left, then handed onto the floor
            // with both places free, as any seated body whose legs a walk takes: never stuck in a slot.
            let d = w.c.claim(b, &walk_shape()).expect("a walk takes the legs");
            w.run(i64::MAX);
            walks_away(&mut w, b, d);
            continue;
        }
        // The world glides it there, in that frame, by the sit's contact; contact hands it over and frees the place
        // it left.
        let contact = w.moves.record(n).expect("in progress").contact_at();
        assert!(w.c.step(&w.floors, 50_000, 2_050_000).refused.is_empty());
        let x = in_slot(&w, 1).x;
        assert!(x < 0 && x > -600_000, "on its way: {x} µm");
        assert!(
            w.c.step(&w.floors, contact - 2_050_000, contact)
                .refused
                .is_empty()
        );
        assert_eq!(
            in_slot(&w, 1),
            Vec3::new(-600_000, 0, 0),
            "at the new place"
        );
        w.run(contact + 1);
        assert_eq!(in_slot(&w, 2), Vec3::ZERO, "handed over, at its place");
        assert_eq!(
            (w.slots.holder_in(w.chair, 1), w.slots.holder_in(w.chair, 2)),
            (None, Some(b)),
            "the place it left is free"
        );
        w.run(i64::MAX);
        assert!(
            w.due.is_empty() && w.moves.is_empty(),
            "nothing left running"
        );
        assert_eq!(w.slots.holder_in(w.chair, 2), Some(b), "seated in slot 2");
        assert_eq!(w.c.body(b).expect("a body").pose.support, Support::Slot);
        assert_eq!(w.slots.seated(), vec![(b, w.chair, Stance::Sit)]);
        let geo = w.geo();
        w.slots
            .rise(
                &mut w.c,
                &mut w.due,
                &mut w.mint,
                &mut w.moves,
                &geo,
                b,
                &mv("souls:rise"),
                9_000_000,
            )
            .expect("rises from its new place");
        w.run(i64::MAX);
        assert!(
            matches!(
                w.c.body(b).expect("a body").pose.support,
                Support::Surface { .. }
            ),
            "stood up"
        );
        assert_eq!(w.slots.held_by(b), None);
    }
}

/// #7265: a body seated in one thing asking for a place of another is refused as before (`place-already-held`), and
/// stays seated: moving over is within one thing only.
#[test]
fn i7265_a_body_seated_in_one_thing_is_refused_another_things_place() {
    let sit = mv("souls:sit");
    let mut w = world(chair());
    let other = w.mint.mint().expect("id");
    let mut place = chair();
    place.slot = 1;
    w.slots
        .add(PlaceAt {
            thing: other,
            point: Vec3::new(-600_000, place.height, 0),
            place,
            facing: Quat::IDENTITY,
            floor: fixture(1),
            more: Vec::new(),
            turns: Vec::new(),
        })
        .expect("a place");
    let b = w.bodies[0];
    w.sit(&[0], &sit)[0].1.clone().expect("sat");
    w.run(i64::MAX);
    let geo = w.geo();
    let r = Request {
        body: b,
        thing: other,
        slot: Some(1),
        mv: &sit,
        stance: Stance::Sit,
    };
    let out = w.slots.commit(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        &mut w.moves,
        &geo,
        &w.floors,
        &[r],
        2_000_000,
    );
    assert_eq!(
        out[0].1.as_ref().expect_err("refused").name,
        "place-already-held"
    );
    assert_eq!(w.slots.holder_in(w.chair, 1), Some(b), "still seated");
}

/// #7265: moving over is a step within the thing, never a walk: a place of the same thing farther than a climb out
/// reaches (`CLIMB_BOUND`) from the one the body sits in is refused `out-of-reach`, saying so, and it stays seated.
#[test]
fn i7265_a_place_of_the_thing_beyond_a_step_over_is_refused_and_the_body_stays_seated() {
    let sit = mv("souls:sit");
    let mut w = world(chair());
    let mut place = chair();
    place.slot = 2;
    w.slots
        .add(PlaceAt {
            thing: w.chair,
            point: Vec3::new(-(super::CLIMB_BOUND + 100_000), place.height, 0),
            place,
            facing: Quat::IDENTITY,
            floor: fixture(1),
            more: Vec::new(),
            turns: Vec::new(),
        })
        .expect("a place");
    let b = w.bodies[0];
    w.sit(&[0], &sit)[0].1.clone().expect("sat");
    w.run(i64::MAX);
    let geo = w.geo();
    let r = Request {
        body: b,
        thing: w.chair,
        slot: Some(2),
        mv: &sit,
        stance: Stance::Sit,
    };
    let out = w.slots.commit(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        &mut w.moves,
        &geo,
        &w.floors,
        &[r],
        2_000_000,
    );
    let e = out[0].1.as_ref().expect_err("refused");
    assert_eq!(e.name, "out-of-reach");
    assert!(e.detail.contains("step over"), "says why: {e}");
    assert_eq!(w.slots.holder_in(w.chair, 1), Some(b), "still seated");
    assert!(w.due.is_empty() && w.moves.is_empty(), "nothing started");
}

/// #7265: a move over passes through nobody and nothing but its own thing. A body standing between the two places,
/// or a cut in the floor between them that is neither water nor the thing's own boxes, refuses it `place-way-taken`,
/// saying so, and the body stays seated where it was.
#[test]
fn i7265_a_move_over_through_a_body_or_another_cut_is_refused_and_the_body_stays_seated() {
    let sit = mv("souls:sit");
    for blocked_by_body in [true, false] {
        let mut w = world(chair());
        let mut place = chair();
        place.slot = 2;
        w.slots
            .add(PlaceAt {
                thing: w.chair,
                point: Vec3::new(-600_000, place.height, 0),
                place,
                facing: Quat::IDENTITY,
                floor: fixture(1),
                more: Vec::new(),
                turns: Vec::new(),
            })
            .expect("a place");
        let b = w.bodies[0];
        w.sit(&[0], &sit)[0].1.clone().expect("sat");
        w.run(i64::MAX);
        if blocked_by_body {
            let id = w.mint.mint().expect("id");
            let frame = Frame {
                node: fixture(1),
                slot: None,
            };
            let placed = w.floors[&fixture(1)]
                .place(id, frame, Vec3::new(-300_000, 0, 0), Quat::IDENTITY)
                .expect("placed");
            w.c.add(family(), placed).expect("added");
        } else {
            // The floor is cut from 450 mm west of the seat it sits in to 100 mm east of it: its way west is over
            // that cut, not water, while both places' stand points stand on floor.
            let piece = |x0: i32, x1: i32| {
                let corners = vec![
                    [x0, 0, -5_000],
                    [x1, 0, -5_000],
                    [x1, 0, 5_000],
                    [x0, 0, 5_000],
                ];
                Piece {
                    outline: vec![corners.clone()],
                    vertices: corners,
                    triangles: vec![[0, 2, 1], [0, 3, 2]],
                    ground: crate::gaits::Ground::Dry,
                }
            };
            let cut = Surface::new(fixture(1), vec![piece(-5_000, -450), piece(100, 5_000)]);
            w.floors.insert(fixture(1), cut);
        }
        let geo = w.geo();
        let r = Request {
            body: b,
            thing: w.chair,
            slot: Some(2),
            mv: &sit,
            stance: Stance::Sit,
        };
        let out = w.slots.commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            &w.floors,
            &[r],
            2_000_000,
        );
        let e = out[0].1.as_ref().expect_err("refused");
        assert_eq!(e.name, "place-way-taken", "by body {blocked_by_body}: {e}");
        assert_eq!(w.slots.holder_in(w.chair, 1), Some(b), "still seated");
        assert_eq!(
            w.c.body(b).expect("a body").pose.frame,
            Frame {
                node: w.chair,
                slot: Some(1)
            },
            "where it sat"
        );
        assert!(w.due.is_empty() && w.moves.is_empty(), "nothing started");
    }
}

/// #7265: a world restarted while a body glides from one place of its thing to another comes back with the body in
/// one seat, the one it sat in (the world's tree has it there until contact, and its logged frame is that place's);
/// the place it was moving to is free. The restart hands back what the log had (`restore`, K18c): the pose's slot and
/// position. The body comes back where the log had it, mid-way, and glides to its place: never moved at once.
#[test]
fn i7265_a_restart_mid_move_over_seats_the_body_in_one_place_with_its_pose_agreeing() {
    let sit = mv("souls:sit");
    let with_second = |w: &mut World| {
        let mut place = chair();
        place.slot = 2;
        w.slots
            .add(PlaceAt {
                thing: w.chair,
                point: Vec3::new(-600_000, place.height, 0),
                place,
                facing: Quat::IDENTITY,
                floor: fixture(1),
                more: Vec::new(),
                turns: Vec::new(),
            })
            .expect("a place");
    };
    let mut w = world(chair());
    with_second(&mut w);
    let b = w.bodies[0];
    w.sit(&[0], &sit)[0].1.clone().expect("sat");
    w.run(i64::MAX);
    let geo = w.geo();
    let over = Request {
        body: b,
        thing: w.chair,
        slot: Some(2),
        mv: &sit,
        stance: Stance::Sit,
    };
    w.slots.commit(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        &mut w.moves,
        &geo,
        &w.floors,
        &[over],
        2_000_000,
    )[0]
    .1
    .as_ref()
    .expect("moves over");
    let mut t = 2_000_000;
    while w.c.body(b).expect("a body").pose.position.x > -200_000 {
        t += 50_000;
        assert!(w.c.step(&w.floors, 50_000, t).refused.is_empty());
    }
    // What the log has mid-glide: the body in slot 1's frame, between its old place and its new one.
    let logged = w.c.body(b).expect("a body").pose;
    assert!(
        logged.position.x <= -200_000 && logged.position.x > -600_000,
        "mid-glide: {logged:?}"
    );
    let stance = w.slots.stance(b);
    let from = w
        .slots
        .held_off_spot(b, w.c.body(b).expect("a body").pose.position);
    assert_eq!(
        from,
        Some(0),
        "the place it moves from, as the log keeps it"
    );
    // The restart: the bodies standing again, the places registered anew, the body restored as the log had it.
    let mut w = world(chair());
    with_second(&mut w);
    w.slots
        .restore(
            &mut w.c,
            b,
            (logged.frame.node, logged.frame.slot),
            Some(logged.position),
            from,
            stance.unwrap_or(Stance::Sit),
            3_000_000,
        )
        .expect("restored");
    assert_eq!(
        w.slots.spot_of(b),
        Some((w.chair, 1, 0)),
        "in one place: the one its logged frame names"
    );
    assert_eq!(
        w.slots.holder_in(w.chair, 2),
        None,
        "the place it was moving to is free"
    );
    let frame = Frame {
        node: w.chair,
        slot: Some(1),
    };
    let p = w.c.body(b).expect("a body").pose;
    assert_eq!(
        (p.support, p.frame, p.position),
        (Support::Slot, frame, logged.position),
        "restored where the log had it, never moved at once"
    );
    let mut last = p.position.x;
    for t in (3_050_000..=6_000_000).step_by(50_000) {
        assert!(w.c.step(&w.floors, 50_000, t).refused.is_empty());
        let x = w.c.body(b).expect("a body").pose.position.x;
        assert!(
            x >= last && x - last <= 100_000,
            "glides back a little each step: {last} -> {x}"
        );
        last = x;
    }
    let p = w.c.body(b).expect("a body").pose;
    assert_eq!(
        (p.support, p.frame, p.position),
        (Support::Slot, frame, Vec3::ZERO),
        "then at its place"
    );
    assert_eq!(w.slots.seated(), vec![(b, w.chair, Stance::Sit)]);
}

/// #7265 review: a world restarted while a body moves over from the first of three places in a row comes back with the
/// body in the place it held, cut past the middle one, and glides back to it from where the log had it: the place it
/// moved from is a fact the log keeps, never guessed from where it was. With a body standing in that way back, it
/// stays where the log had it, seated in that place, and the restart names why.
#[test]
fn i7265_a_restart_mid_move_over_returns_the_body_to_the_place_it_held() {
    let sit = mv("souls:sit");
    // Slot 1: places 0, 1 and 2 in a row, 200 mm apart going west; slot 2, 600 mm west.
    let places = |w: &World| {
        let mut second = chair();
        second.slot = 2;
        let at = |place: Place, x: i64, more: Vec<Vec3>| PlaceAt {
            thing: w.chair,
            point: Vec3::new(x, place.height, 0),
            place,
            facing: Quat::IDENTITY,
            floor: fixture(1),
            more,
            turns: Vec::new(),
        };
        vec![
            at(
                chair(),
                0,
                vec![Vec3::new(-200_000, 0, 0), Vec3::new(-400_000, 0, 0)],
            ),
            at(second, -600_000, Vec::new()),
        ]
    };
    for in_the_way in [false, true] {
        let mut w = world(chair());
        w.slots.replace(w.chair, places(&w)).expect("the places");
        let b = w.bodies[0];
        w.sit(&[0], &sit)[0].1.clone().expect("sat");
        w.run(i64::MAX);
        assert_eq!(w.slots.spot_of(b), Some((w.chair, 1, 0)), "in place 0");
        let geo = w.geo();
        let over = Request {
            body: b,
            thing: w.chair,
            slot: Some(2),
            mv: &sit,
            stance: Stance::Sit,
        };
        w.slots.commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &geo,
            &w.floors,
            &[over],
            2_000_000,
        )[0]
        .1
        .as_ref()
        .expect("moves over");
        let mut t = 2_000_000;
        while w.c.body(b).expect("a body").pose.position.x > -250_000 {
            t += 50_000;
            assert!(w.c.step(&w.floors, 50_000, t).refused.is_empty());
        }
        let logged = w.c.body(b).expect("a body").pose;
        assert!(
            logged.position.x < -200_000 && logged.position.x > -400_000,
            "cut past the middle place: {logged:?}"
        );
        let stance = w.slots.stance(b).unwrap_or(Stance::Sit);
        let from = w
            .slots
            .held_off_spot(b, w.c.body(b).expect("a body").pose.position);
        assert_eq!(
            from,
            Some(0),
            "the place it moves from, as the log keeps it"
        );
        // The restart.
        let mut w = world(chair());
        w.slots.replace(w.chair, places(&w)).expect("the places");
        if in_the_way {
            let id = w.mint.mint().expect("id");
            let frame = Frame {
                node: fixture(1),
                slot: None,
            };
            let placed = w.floors[&fixture(1)]
                .place(id, frame, Vec3::new(-150_000, 0, 0), Quat::IDENTITY)
                .expect("placed");
            w.c.add(family(), placed).expect("added");
        }
        let why = w
            .slots
            .restore(
                &mut w.c,
                b,
                (logged.frame.node, logged.frame.slot),
                Some(logged.position),
                from,
                stance,
                3_000_000,
            )
            .expect("restored");
        assert_eq!(
            w.slots.spot_of(b),
            Some((w.chair, 1, 0)),
            "in the place it held"
        );
        assert_eq!(w.slots.holder_in(w.chair, 2), None, "slot 2 is free");
        assert_eq!(
            w.c.body(b).expect("a body").pose.position,
            logged.position,
            "where the log had it"
        );
        let mut last = logged.position.x;
        for t in (3_050_000..=6_000_000).step_by(50_000) {
            assert!(w.c.step(&w.floors, 50_000, t).refused.is_empty());
            let x = w.c.body(b).expect("a body").pose.position.x;
            assert!(x >= last && x - last <= 100_000, "{last} -> {x}");
            last = x;
        }
        let p = w.c.body(b).expect("a body").pose;
        if in_the_way {
            assert_eq!(
                why.map(|r| r.name),
                Some("place-way-taken"),
                "the reason named"
            );
            assert_eq!(p.position, logged.position, "never moved");
        } else {
            assert_eq!(why, None);
            assert_eq!(p.position, Vec3::ZERO, "back at the place it held");
        }
        assert_eq!(p.support, Support::Slot);
        assert_eq!(w.slots.seated(), vec![(b, w.chair, Stance::Sit)]);
    }
}

/// #7265 review: a move over cut before its contact glides the body back to the place it left, seated there. A world
/// restarted during that glide back comes back with the body in that place, never another, from where the log had it:
/// the log keeps the place a seated body is held in while it is away from its spot. With no place kept (an older log),
/// a slot of several places is refused by name, never guessed.
#[test]
fn i7265_a_restart_during_the_glide_back_returns_the_body_to_the_place_it_held() {
    let sit = mv("souls:sit");
    // Slot 1: places 0, 1 and 2 in a row, 200 mm apart going west; slot 2, 600 mm west.
    let places = |w: &World| {
        let mut second = chair();
        second.slot = 2;
        let at = |place: Place, x: i64, more: Vec<Vec3>| PlaceAt {
            thing: w.chair,
            point: Vec3::new(x, place.height, 0),
            place,
            facing: Quat::IDENTITY,
            floor: fixture(1),
            more,
            turns: Vec::new(),
        };
        vec![
            at(
                chair(),
                0,
                vec![Vec3::new(-200_000, 0, 0), Vec3::new(-400_000, 0, 0)],
            ),
            at(second, -600_000, Vec::new()),
        ]
    };
    let mut w = world(chair());
    w.slots.replace(w.chair, places(&w)).expect("the places");
    let b = w.bodies[0];
    w.sit(&[0], &sit)[0].1.clone().expect("sat");
    w.run(i64::MAX);
    let geo = w.geo();
    let over = Request {
        body: b,
        thing: w.chair,
        slot: Some(2),
        mv: &sit,
        stance: Stance::Sit,
    };
    let n = *w.slots.commit(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        &mut w.moves,
        &geo,
        &w.floors,
        &[over],
        2_000_000,
    )[0]
    .1
    .as_ref()
    .expect("moves over");
    let mut t = 2_000_000;
    while w.c.body(b).expect("a body").pose.position.x > -450_000 {
        t += 50_000;
        assert!(w.c.step(&w.floors, 50_000, t).refused.is_empty());
    }
    // Cut before contact: back to the place it left, seated there, gliding.
    w.slots.cancel(
        &mut w.c,
        &mut w.due,
        &mut w.moves,
        &w.floors,
        b,
        n,
        t,
        Name::new("test:cut").expect("a name"),
    );
    assert_eq!(w.slots.spot_of(b), Some((w.chair, 1, 0)), "back in place 0");
    while w.c.body(b).expect("a body").pose.position.x < -300_000 {
        t += 50_000;
        assert!(w.c.step(&w.floors, 50_000, t).refused.is_empty());
    }
    let logged = w.c.body(b).expect("a body").pose;
    assert!(
        logged.position.x < -200_000 && logged.position.x > -400_000,
        "gliding back, past the middle place: {logged:?}"
    );
    let from = w.slots.held_off_spot(b, logged.position);
    assert_eq!(
        from,
        Some(0),
        "the place it is held in, as the log keeps it"
    );
    let stance = w.slots.stance(b).unwrap_or(Stance::Sit);
    for kept in [from, None] {
        let mut w = world(chair());
        w.slots.replace(w.chair, places(&w)).expect("the places");
        let r = w.slots.restore(
            &mut w.c,
            b,
            (logged.frame.node, logged.frame.slot),
            Some(logged.position),
            kept,
            stance,
            3_000_000,
        );
        if kept.is_none() {
            assert_eq!(r.map_err(|e| e.name), Err("place-unkept"), "never a guess");
            continue;
        }
        assert_eq!(r.expect("restored"), None);
        assert_eq!(
            w.slots.spot_of(b),
            Some((w.chair, 1, 0)),
            "in the place it held"
        );
        assert_eq!(
            w.c.body(b).expect("a body").pose.position,
            logged.position,
            "where the log had it"
        );
        w.c.step(&w.floors, 3_000_000, 6_000_000);
        assert_eq!(
            w.c.body(b).expect("a body").pose.position,
            Vec3::ZERO,
            "back at its place"
        );
        assert_eq!(w.slots.held_off_spot(b, Vec3::ZERO), None, "at its spot");
    }
}

/// #7292: while a body moves over between two places of its thing it holds both until contact, but it is one holder:
/// a sit asked of the thing then, with no place free, is refused `place-taken` naming it once, and the seats count it
/// once. The other body asks from the floor, gliding past nothing.
#[test]
fn i7292_a_body_moving_over_is_named_and_counted_once() {
    let sit = mv("souls:sit");
    let mut w = world(chair());
    let mut place = chair();
    place.slot = 2;
    w.slots
        .add(PlaceAt {
            thing: w.chair,
            point: Vec3::new(-600_000, place.height, 0),
            place,
            facing: Quat::IDENTITY,
            floor: fixture(1),
            more: Vec::new(),
            turns: Vec::new(),
        })
        .expect("a place");
    let (b, other) = (w.bodies[0], w.bodies[1]);
    w.sit(&[0], &sit)[0].1.clone().expect("sat");
    w.run(i64::MAX);
    let geo = w.geo();
    let over = Request {
        body: b,
        thing: w.chair,
        slot: Some(2),
        mv: &sit,
        stance: Stance::Sit,
    };
    w.slots.commit(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        &mut w.moves,
        &geo,
        &w.floors,
        &[over],
        2_000_000,
    )[0]
    .1
    .as_ref()
    .expect("moves over");
    assert!(w.c.step(&w.floors, 50_000, 2_050_000).refused.is_empty());
    let x = w.c.body(b).expect("a body").pose.position.x;
    assert!(x < 0 && x > -600_000, "gliding over: {x} µm");
    assert_eq!(
        (w.slots.holder_in(w.chair, 1), w.slots.holder_in(w.chair, 2)),
        (Some(b), Some(b)),
        "both places its own until contact"
    );
    assert_eq!(w.slots.holders(w.chair), vec![b], "one holder");
    assert_eq!(w.slots.len(), 1, "one body holds a place");
    let geo = w.geo();
    let ask = Request {
        body: other,
        thing: w.chair,
        slot: None,
        mv: &sit,
        stance: Stance::Sit,
    };
    let out = w.slots.commit(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        &mut w.moves,
        &geo,
        &w.floors,
        &[ask],
        2_050_000,
    );
    let e = out[0].1.as_ref().expect_err("no place free");
    println!("#7292 a sit during the glide: {e}");
    assert_eq!(e.name, "place-taken");
    assert_eq!(
        e.detail,
        format!("{}: held by {}", show(w.chair), show(b)),
        "the mover named once"
    );
}

/// #7292: a move over's way is measured from where another body moving over is, not from the place it goes to. A chair
/// of four places: body b moves over from its place (the chair's point) to one 1 m west; just after it sets off, body c,
/// seated 800 mm north of b's first place, asks to move over to the place 800 mm south, its way straight across where b
/// still is. It is refused, naming b, and stays seated: never glided through b, which was measured at the place west.
#[test]
fn i7292_a_way_over_is_measured_from_where_a_mover_is() {
    let sit = mv("souls:sit");
    let mut w = world(chair());
    for (slot, x, z) in [(2, -1_000_000, 0), (3, 0, 800_000), (4, 0, -800_000)] {
        let mut place = chair();
        place.slot = slot;
        w.slots
            .add(PlaceAt {
                thing: w.chair,
                point: Vec3::new(x, place.height, z),
                place,
                facing: Quat::IDENTITY,
                floor: fixture(1),
                more: Vec::new(),
                turns: Vec::new(),
            })
            .expect("a place");
    }
    let (b, c) = (w.bodies[0], w.bodies[1]);
    for (body, slot) in [(b, 1), (c, 3)] {
        w.slots
            .restore(
                &mut w.c,
                body,
                (w.chair, Some(slot)),
                Some(Vec3::ZERO),
                None,
                Stance::Sit,
                1_000_000,
            )
            .expect("seated");
    }
    let geo = w.geo();
    let over = |body: Id, slot: u64| Request {
        body,
        thing: w.chair,
        slot: Some(slot),
        mv: &sit,
        stance: Stance::Sit,
    };
    let (b_over, c_over) = (over(b, 2), over(c, 4));
    w.slots.commit(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        &mut w.moves,
        &geo,
        &w.floors,
        &[b_over],
        2_000_000,
    )[0]
    .1
    .as_ref()
    .expect("b moves over");
    assert!(w.c.step(&w.floors, 50_000, 2_050_000).refused.is_empty());
    let x = w.c.body(b).expect("a body").pose.position.x;
    assert!(x <= 0 && x > -300_000, "b has just set off: {x} µm");
    let geo = w.geo();
    let out = w.slots.commit(
        &mut w.c,
        &mut w.due,
        &mut w.mint,
        &mut w.moves,
        &geo,
        &w.floors,
        &[c_over],
        2_050_000,
    );
    let e = out[0].1.as_ref().expect_err("b is in the way");
    println!("#7292 c's move over across b: {e}");
    assert!(
        matches!(e.name, "place-way-taken" | "place-way-crossing"),
        "{e}"
    );
    assert!(e.detail.contains(&show(b)), "names b: {e}");
    assert_eq!(w.slots.holder_in(w.chair, 3), Some(c), "c stays seated");
}

/// #7373: places reached by a line of holds.
mod holds;

/// #8000: a body held in a place gives BUILDSAFE the rise its seat would give it ([`Slots::rise_of`]): the seat, its
/// body's own place in it, its thing's boxes and other seats, and whether it stood. A body held in no place has none.
/// One that stood in a place of several rises from its own place; one seated there, from the seat's stand point.
#[test]
fn i8000_a_held_body_s_rise_is_the_seat_s_own() {
    let other = Vec3::new(560_000, 0, 0);
    for (stance, more) in [
        (Stance::Sit, vec![]),
        (Stance::Stand, vec![]),
        (Stance::Sit, vec![other]),
        (Stance::Stand, vec![other]),
    ] {
        let mut w = world(chair());
        let mut own_at = w.slots.place(w.chair).expect("the chair").clone();
        own_at.more.clone_from(&more);
        w.slots
            .replace(w.chair, vec![own_at.clone()])
            .expect("unoccupied");
        w.slots.footprint(w.chair, hull());
        let b = w.bodies[0];
        let build = w.c.build(b).expect("a build");
        let mut around = BTreeMap::new();
        let none = w.slots.rise_of(b, build, Vec3::ZERO, &mut around);
        assert_eq!(none, None, "in no place yet");
        let spot = more.first().copied().unwrap_or(Vec3::ZERO);
        w.slots
            .restore(&mut w.c, b, (w.chair, Some(1)), Some(spot), None, stance, 0)
            .expect("into the place");
        let at = w.c.body(b).expect("held").pose.position;
        assert_eq!(at, spot);
        let rise = w
            .slots
            .rise_of(b, build, at, &mut around)
            .expect("held in a place");
        let moved = PlaceAt {
            point: Vec3::new(
                own_at.point.x + spot.x,
                own_at.point.y,
                own_at.point.z + spot.z,
            ),
            ..own_at.clone()
        };
        let stood = stance == Stance::Stand;
        assert_eq!(rise.here, moved, "{stance:?}: at its own place");
        assert_eq!(rise.from, if stood { moved } else { own_at.clone() });
        assert_eq!((rise.stood, rise.holds, rise.build), (stood, false, build));
        assert_eq!(*rise.around, w.slots.around(w.chair));
        assert_eq!(
            (&rise.around.own, &rise.around.places),
            (&hull(), &vec![own_at])
        );
    }
}

/// #8492: a seat of several places whose place 0 would not let a body out and whose place 1 would is taken at place 1,
/// and the body is let out of it: the hand-in picks among the places that take it ([`Slots::takes`], the rule the
/// published place classes judge by), never place 0, where it was refused `place-no-stand-point` though the fact
/// offered the seat. `floor` is the floor, `spot` place 1's offset, `at` where the body stands.
fn takes_the_next_place_and_lets_it_out(stance: Stance, floor: Surface, spot: Vec3, at: Vec3) {
    let (sit, rise) = (mv("souls:sit"), mv("souls:rise"));
    let mut w = world(Place {
        height: 0,
        stand: [0, 300_000],
        ..chair()
    });
    for b in std::mem::take(&mut w.bodies) {
        assert!(w.c.remove(b), "the fixture's bodies leave");
    }
    let id = fixture(1);
    w.floors.insert(id, floor);
    let mut two = w.slots.place(w.chair).expect("the chair").clone();
    two.more = vec![spot];
    w.slots
        .replace(w.chair, vec![two.clone()])
        .expect("unoccupied");
    let frame = Frame {
        node: id,
        slot: None,
    };
    let body = w.mint.mint().expect("id");
    let placed = w.floors[&id]
        .place(body, frame, at, Quat::IDENTITY)
        .expect("placed");
    w.c.add(family(), placed).expect("added");
    let build = w.c.build(body).expect("a build");
    let (first, next) = (
        w.slots.takes(&w.floors, &two, 0, stance, body, build),
        w.slots.takes(&w.floors, &two, 1, stance, body, build),
    );
    assert_eq!(
        (first, next),
        (false, true),
        "{stance:?}: place 0 lets no body out, place 1 does"
    );
    let req = Request {
        body,
        thing: w.chair,
        slot: None,
        mv: &sit,
        stance,
    };
    w.slots
        .commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            &w.floors,
            &[req],
            0,
        )
        .remove(0)
        .1
        .unwrap_or_else(|r| {
            panic!(
                "{stance:?}: handed in, not refused {}: {}",
                r.name, r.detail
            )
        });
    run_near_until(&mut w, i64::MAX);
    assert_eq!(
        w.slots.spot_of(body),
        Some((w.chair, 1, 1)),
        "{stance:?}: place 1"
    );
    let n = w
        .slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            body,
            &rise,
            2_000_000,
        )
        .unwrap_or_else(|r| panic!("{stance:?}: rising, not refused {}: {}", r.name, r.detail));
    let contact = w.moves.record(n).expect("in progress").contact_at();
    run_near_until(&mut w, contact + 1);
    let mut t = contact;
    while w.c.carried(body) {
        assert!(t < contact + 10_000_000, "landed within 10 s");
        t += 50_000;
        assert!(w.c.step(&w.floors, 50_000, t).refused.is_empty());
    }
    assert_eq!(w.slots.spot_of(body), None, "{stance:?}: let out");
    let p = w.c.body(body).expect("a body").pose;
    assert_eq!(p.frame.node, id, "{stance:?}: on its floor");
}

/// #8492, standing (a dance floor's places): the floor only east of x 1 m, so place 0 at the slot's point and its
/// stand point 300 mm out lie off it, no step out and no climb out; place 1, 3 m east, on it. The body stands 1.1 m
/// east of place 0's stand point, nearer it than place 1's: before, it was handed into place 0 and refused.
#[test]
fn i8492_a_standing_seat_is_taken_at_the_next_place_that_lets_the_body_out() {
    takes_the_next_place_and_lets_it_out(
        Stance::Stand,
        floor_rects(&[[1_000, -5_000, 5_000, 5_000]]),
        Vec3::new(3_000_000, 0, 0),
        Vec3::new(1_100_000, 0, 300_000),
    );
}

/// #8492, seated (a bench's places): the floor only east of x 200 mm ([`EAST`], #6607), so the seat's stand point is
/// off it and its rise point lies 200 mm east of it, off the exit: place 0, at the slot's point off the floor, has no
/// way out to it, place 1, 1 m east on the floor, has. The lowest free place was place 0, refused.
#[test]
fn i8492_a_seated_seat_is_taken_at_the_next_place_that_lets_the_body_out() {
    takes_the_next_place_and_lets_it_out(
        Stance::Sit,
        floor_rects(&[EAST]),
        Vec3::new(1_000_000, 0, 0),
        Vec3::new(500_000, 0, 600_000),
    );
}
